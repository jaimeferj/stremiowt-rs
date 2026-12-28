use std::time::Duration;

use iroh::SecretKey;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, timeout};
use wt_ports::BoxStream;
use wt_protocol::Msg;

use crate::endpoint::{addresses, open};
use crate::stream::{DirectStream, becomes_direct, while_direct};
use crate::ticket::{Target, Ticket};
use crate::{ALPN, PATIENCE, Settings};

const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);

/// A connection that lasted this long was a good one.
const GOOD: Duration = Duration::from_secs(60);

/// Tries to reach the host with the ticket of its [`Door`](crate::Door). Each stream that comes out is direct and
/// open. When it ends, or when there was none, it tries again after a while, until the receiver is dropped.
///
/// `None` when the settings do not allow what the ticket asks for. Call it from within the runtime.
pub fn reach(ticket: &Msg, settings: &Settings) -> Option<UnboundedReceiver<BoxStream>> {
    let target = Ticket::read(ticket, settings)?;
    let settings = settings.clone();
    let (found, streams) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut wait = FIRST_WAIT;
        while !found.is_closed() {
            let lasted = attempt(&target, &settings, &found).await;
            if lasted.is_some_and(|time| time >= GOOD) {
                wait = FIRST_WAIT;
            }
            tokio::select! {
                () = sleep(wait) => wait = (wait * 2).min(LONGEST_WAIT),
                () = found.closed() => {}
            }
        }
    });
    Some(streams)
}

/// How long the stream lasted, if there was one.
async fn attempt(
    target: &Target,
    settings: &Settings,
    found: &UnboundedSender<BoxStream>,
) -> Option<Duration> {
    // A new endpoint each time: the computer may have changed network, and between two attempts nothing is open.
    let here = addresses(settings);
    let endpoint = open(
        settings,
        target.meeting.as_ref(),
        SecretKey::generate(),
        &here,
    )
    .await
    .inspect_err(|error| tracing::debug!("{error}"))
    .ok()?;
    let connect = async {
        let connection = endpoint.connect(target.host.clone(), ALPN).await.ok()?;
        if !becomes_direct(&connection).await {
            return None;
        }
        let streams = connection.open_bi().await.ok()?;
        Some((connection, streams))
    };
    let connected = tokio::select! {
        connected = timeout(PATIENCE, connect) => connected.ok().flatten(),
        () = found.closed() => None,
    };
    let lasted = match connected {
        Some((connection, streams)) => {
            let started = Instant::now();
            tracing::info!("connected directly to the host");
            // If nobody wants it any more it is dropped here, and that closes it.
            let _ = found.send(Box::new(DirectStream::new(connection.clone(), streams)));
            while_direct(&connection).await;
            Some(started.elapsed())
        }
        None => {
            tracing::info!("no direct connection to the host");
            None
        }
    };
    endpoint.close().await;
    lasted
}

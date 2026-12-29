use std::time::Duration;

use iroh::SecretKey;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, timeout};
use wt_ports::BoxStream;
use wt_protocol::Msg;

use crate::endpoint::{addresses, open};
use crate::stream::{DirectStream, becomes_direct, while_direct};
use crate::ticket::Ticket;
use crate::{ALPN, PATIENCE, Settings};

const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);
/// When someone is waiting for it.
const LONGEST_WAIT_ALONE: Duration = Duration::from_secs(15);

/// A connection that lasted this long was a good one.
const GOOD: Duration = Duration::from_secs(60);

/// Tries to reach a [`Door`](crate::Door) with its ticket. Each stream that comes out is direct and
/// open. When it ends, or when there was none, it tries again after a while, until the receiver is dropped.
///
/// `only_way`: there is no other one into the room, so it does not wait as long between tries.
///
/// `None` when the settings do not allow what the ticket asks for. Call it from within the runtime.
pub fn reach(
    ticket: &Msg,
    settings: &Settings,
    only_way: bool,
) -> Option<UnboundedReceiver<BoxStream>> {
    Ticket::read(ticket, settings)?;
    let (ticket, settings) = (ticket.clone(), settings.clone());
    let longest = match only_way {
        true => LONGEST_WAIT_ALONE,
        false => LONGEST_WAIT,
    };
    let (found, streams) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut wait = FIRST_WAIT;
        while !found.is_closed() {
            let lasted = attempt(&ticket, &settings, &found).await;
            if lasted.is_some_and(|time| time >= GOOD) {
                wait = FIRST_WAIT;
            }
            tokio::select! {
                () = sleep(wait) => wait = (wait * 2).min(longest),
                () = found.closed() => {}
            }
        }
    });
    Some(streams)
}

/// How long the stream lasted, if there was one.
async fn attempt(
    ticket: &Msg,
    settings: &Settings,
    found: &UnboundedSender<BoxStream>,
) -> Option<Duration> {
    // The computer may have changed network. So the ticket is checked again, as an address in it may be our own by now,
    // and the endpoint is a new one. It also means that between two attempts nothing is open.
    let target = Ticket::read(ticket, settings)?;
    let here = addresses(settings);
    let endpoint = open(
        settings,
        target.meeting.as_slice(),
        SecretKey::generate(),
        &here,
    )
    .await
    .inspect_err(|error| tracing::debug!("{error}"))
    .ok()?;
    let connect = async {
        let connection = endpoint.connect(target.door, ALPN).await.ok()?;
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
            tracing::info!("connected directly");
            // If nobody wants it any more it is dropped here, and that closes it.
            let _ = found.send(Box::new(DirectStream::new(connection.clone(), streams)));
            while_direct(&connection).await;
            Some(started.elapsed())
        }
        None => {
            tracing::info!("no direct connection");
            None
        }
    };
    endpoint.close().await;
    lasted
}

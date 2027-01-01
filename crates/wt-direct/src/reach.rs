use std::time::Duration;

use iroh::SecretKey;
use iroh::endpoint::{ConnectOptions, Connection};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};
use wt_ports::BoxStream;
use wt_protocol::Msg;

use crate::endpoint::{addresses, open};
use crate::stream::{DirectStream, becomes_direct, beside, while_direct};
use crate::ticket::Ticket;
use crate::{ALPN, ONE_STREAM, PATIENCE, Settings};

const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);
/// When someone is waiting for it.
const LONGEST_WAIT_ALONE: Duration = Duration::from_secs(15);

/// A connection that lasted this long was a good one.
const GOOD: Duration = Duration::from_secs(60);

pub struct Reached {
    /// Each one is direct and open.
    pub streams: UnboundedReceiver<BoxStream>,
    pub beside: Beside,
}

/// Opens more streams on the connection of the moment.
#[derive(Clone)]
pub struct Beside(watch::Receiver<Option<Connection>>);

impl Beside {
    /// Waits until there is a connection, as long as it takes. The other side hears of the stream with the first thing
    /// written on it. `None` when nobody tries to connect any more.
    pub async fn open(&self) -> Option<BoxStream> {
        let mut now = self.0.clone();
        loop {
            let connection = now.wait_for(Option::is_some).await.ok()?.clone()?;
            if let Ok(streams) = connection.open_bi().await {
                return Some(beside(streams));
            }
            // It has just ended, and we are about to be told.
            now.changed().await.ok()?;
        }
    }
}

/// Tries to reach a [`Door`](crate::Door) with its ticket. When a connection ends, or when there was none, it tries again
/// after a while, until the receiver of the streams is dropped.
///
/// `only_way`: there is no other one into the room, so it does not wait as long between tries.
///
/// `None` when the settings do not allow what the ticket asks for. Call it from within the runtime.
pub fn reach(ticket: &Msg, settings: &Settings, only_way: bool) -> Option<Reached> {
    Ticket::read(ticket, settings)?;
    let (ticket, settings) = (ticket.clone(), settings.clone());
    let longest = match only_way {
        true => LONGEST_WAIT_ALONE,
        false => LONGEST_WAIT,
    };
    let (found, streams) = mpsc::unbounded_channel();
    let (current, now) = watch::channel(None);
    tokio::spawn(async move {
        let mut wait = FIRST_WAIT;
        while !found.is_closed() {
            let lasted = attempt(&ticket, &settings, &found, &current).await;
            if lasted.is_some_and(|time| time >= GOOD) {
                wait = FIRST_WAIT;
            }
            tokio::select! {
                () = sleep(wait) => wait = (wait * 2).min(longest),
                () = found.closed() => {}
            }
        }
    });
    Some(Reached {
        streams,
        beside: Beside(now),
    })
}

/// How long the stream lasted, if there was one.
async fn attempt(
    ticket: &Msg,
    settings: &Settings,
    found: &UnboundedSender<BoxStream>,
    current: &watch::Sender<Option<Connection>>,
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
        let older = ConnectOptions::new().with_additional_alpns(vec![ONE_STREAM.to_vec()]);
        let connecting = endpoint.connect_with_opts(target.door, ALPN, older).await;
        let connection = connecting.ok()?.await.ok()?;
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
            if connection.alpn() == ALPN {
                current.send_replace(Some(connection.clone()));
            }
            while_direct(&connection).await;
            current.send_replace(None);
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

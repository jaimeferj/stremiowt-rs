use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Endpoint, Incoming};
use iroh::{SecretKey, Watcher};
use tokio::sync::{Semaphore, oneshot};
use tokio::time::{sleep, timeout};
use wt_ports::BoxStream;
use wt_protocol::Msg;

use crate::endpoint::{addresses, have_moved, open};
use crate::stream::{DirectStream, becomes_direct, beside, while_direct};
use crate::ticket::Ticket;
use crate::{DirectError, MeetingServer, PATIENCE, Settings};

/// A room has 20 people, and someone may come back before their old connection is given up.
const MAX_CONNECTIONS: usize = 40;

/// How long the meeting servers have to show which one is the nearest. iroh compares them for 3 seconds when one of them
/// doesn't answer, and says so a little later.
const NEAREST: Duration = Duration::from_secs(6);

/// How long the home router may take to open a port.
const ROUTER: Duration = Duration::from_secs(3);

/// How often we look whether this computer has changed network.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

type Take = Box<dyn Fn(BoxStream) + Send + Sync>;
/// Who gets the streams that come in.
pub(crate) struct Serve {
    /// The first one of each connection.
    pub first: Take,
    pub beside: Take,
}

/// This computer's addresses as they are now.
type Look = Box<dyn Fn() -> Vec<IpAddr> + Send + Sync>;

/// Where people come in directly. Dropping it closes it and every connection that came through it.
pub struct Door {
    ticket: Msg,
    can_be_found: bool,
    _open: oneshot::Sender<()>,
}

impl Door {
    /// `serve` gets the stream of each one who comes in, and `beside` those that they open later on the same connection.
    /// Whoever reads them must check who it is: this only says that they came directly.
    pub async fn open(
        settings: &Settings,
        serve: impl Fn(BoxStream) + Send + Sync + 'static,
        beside: impl Fn(BoxStream) + Send + Sync + 'static,
    ) -> Result<Door, DirectError> {
        let look = settings.clone();
        let serve = Serve {
            first: Box::new(serve),
            beside: Box::new(beside),
        };
        Self::open_where(settings, Box::new(move || addresses(&look)), serve).await
    }

    pub(crate) async fn open_where(
        settings: &Settings,
        look: Look,
        serve: Serve,
    ) -> Result<Door, DirectError> {
        let (key, listening) = (SecretKey::generate(), look());
        let endpoint = open(settings, &settings.meeting_servers, key.clone(), &listening).await?;
        let nearest = nearest(&endpoint, &settings.meeting_servers).await;
        let can_be_found = nearest.as_ref().is_none_or(|nearest| nearest.answers);
        let door = Hinge {
            settings: settings.clone(),
            meeting: nearest.map(|nearest| nearest.server),
            key,
            look,
            serve: Arc::new(serve),
        };
        let ticket = Ticket {
            door: endpoint.id(),
            meeting: door.meeting.as_ref().map(|server| server.url.clone()),
            // Someone at the meeting server gets them from us, and nobody else needs to see them in the invite.
            addresses: match door.meeting {
                Some(_) => Vec::new(),
                None => own_addresses(&endpoint, settings.open_port).await,
            },
        };
        let (_open, closed) = oneshot::channel();
        tokio::spawn(door.keep_open(endpoint, listening, closed));
        Ok(Door {
            ticket: ticket.write(),
            can_be_found,
            _open,
        })
    }

    /// What it takes to find this door. It goes in the invite and stays the same when this computer changes network;
    /// without a meeting server it only leads to where this computer was.
    pub fn ticket(&self) -> Msg {
        self.ticket.clone()
    }

    /// Whether the meeting server in the ticket answered when the door was opened. If not, this computer has no Internet,
    /// or something on the way blocks UDP, and nobody would get in now. Without meeting servers there is nobody to ask,
    /// and it is true.
    pub fn can_be_found(&self) -> bool {
        self.can_be_found
    }
}

/// What the door hangs on: the same ticket leads to it on whatever network this computer is.
struct Hinge {
    settings: Settings,
    /// The one in the ticket.
    meeting: Option<MeetingServer>,
    key: SecretKey,
    look: Look,
    serve: Arc<Serve>,
}

impl Hinge {
    async fn keep_open(
        self,
        mut endpoint: Endpoint,
        mut listening: Vec<IpAddr>,
        mut closed: oneshot::Receiver<()>,
    ) {
        loop {
            let now = tokio::select! {
                () = let_in(&endpoint, &self.serve) => None,
                now = another_network(&self.look, &listening) => Some(now),
                _ = &mut closed => {
                    endpoint.close().await;
                    return;
                }
            };
            endpoint.close().await;
            listening = now.unwrap_or_else(|| (self.look)());
            tracing::info!("listening again for direct connections");
            endpoint = loop {
                match open(
                    &self.settings,
                    self.meeting.as_slice(),
                    self.key.clone(),
                    &listening,
                )
                .await
                {
                    Ok(endpoint) => break endpoint,
                    Err(error) => tracing::warn!("{error}"),
                }
                tokio::select! {
                    () = sleep(LOOK_AGAIN) => listening = (self.look)(),
                    _ = &mut closed => return,
                }
            };
        }
    }
}

pub(crate) struct Nearest {
    pub server: MeetingServer,
    pub answers: bool,
}

/// Stays with the server that answers first and leaves the others. iroh would change to another when that one is faster,
/// and then the ticket would lead nowhere.
pub(crate) async fn nearest(endpoint: &Endpoint, servers: &[MeetingServer]) -> Option<Nearest> {
    let first = servers.first()?;
    let mut watch = endpoint.home_relay_status();
    let connected = async {
        while !watch.get().iter().any(|server| server.is_connected()) {
            watch.updated().await.ok()?;
        }
        Some(())
    };
    let answers = timeout(NEAREST, connected).await.ok().flatten().is_some();
    // If none answers, one of them may still do it later.
    let chosen = watch.get().first().map(|server| server.url().clone());
    let nearest = servers
        .iter()
        .find(|server| Some(&server.url) == chosen.as_ref())
        .unwrap_or(first);
    for other in servers.iter().filter(|other| other.url != nearest.url) {
        endpoint.remove_relay(&other.url).await;
    }
    Some(Nearest {
        server: nearest.clone(),
        answers,
    })
}

async fn another_network(look: &Look, old: &[IpAddr]) -> Vec<IpAddr> {
    loop {
        sleep(LOOK_AGAIN).await;
        let now = look();
        if have_moved(old, &now) {
            return now;
        }
    }
}

/// Returns when the endpoint is closed.
async fn let_in(endpoint: &Endpoint, serve: &Arc<Serve>) {
    let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    while let Some(incoming) = endpoint.accept().await {
        let Ok(place) = places.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        let serve = serve.clone();
        tokio::spawn(async move {
            let Ok(Some(stream)) = timeout(PATIENCE, first_stream(incoming)).await else {
                tracing::debug!("someone knocked and did not come in");
                return;
            };
            let connection = stream.connection().clone();
            tracing::info!("someone came in directly");
            (serve.first)(Box::new(stream));
            let more = async {
                while let Ok(streams) = connection.accept_bi().await {
                    (serve.beside)(beside(streams));
                }
            };
            tokio::join!(while_direct(&connection), more);
            drop(place);
        });
    }
}

/// `None` if they go away before they have said something over a direct path.
async fn first_stream(incoming: Incoming) -> Option<DirectStream> {
    let connection = incoming.await.ok()?;
    let streams = connection.accept_bi().await.ok()?;
    becomes_direct(&connection)
        .await
        .then(|| DirectStream::new(connection, streams))
}

/// The addresses where someone could reach us without a meeting server.
async fn own_addresses(endpoint: &Endpoint, ask_the_router: bool) -> Vec<SocketAddr> {
    let here = endpoint.bound_sockets();
    let mut watch = endpoint.watch_addr();
    if ask_the_router {
        let opened = async {
            while watch.get().ip_addrs().all(|address| here.contains(address)) {
                if watch.updated().await.is_err() {
                    return;
                }
            }
        };
        if timeout(ROUTER, opened).await.is_err() {
            tracing::info!("the router did not open a port");
        }
    }
    watch.get().ip_addrs().copied().collect()
}

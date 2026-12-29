//! The relay's side of the fast protocol over a stream, however that was opened.

use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{Instant, sleep_until, timeout};
use wt_fast::frames::{Answer, FromGuest, GuestReader, GuestWriter, Hello, Refused, relay_side};
use wt_protocol::{PROTOCOL_VERSION, json};

use crate::Shared;
use crate::http::{is_id, is_room, name};
use crate::rooms::{Claim, Heard, Held};

pub(crate) const MAX_STRANGERS: usize = 16;
pub(crate) const MAX_STREAMS: usize = 64;
/// For the hello, and for a refusal to leave.
const PATIENCE: Duration = Duration::from_secs(10);
/// A guest says something every 15 s. After this long without a word the stream is taken for dead, and from then on
/// its person has as long to come back as after a poll of 3.6, which is held this long.
const SILENCE: Duration = Duration::from_secs(25);
/// Frames read from one guest in a second. More have to wait in the network.
const PACE: u32 = 100;
/// While a guest does not read, no more than this is written for it, in bytes, and nothing more read from it.
const MAX_WAITING: usize = 64 * 1024;

pub(crate) async fn serve<S: AsyncRead + AsyncWrite>(stream: S, shared: &Shared) {
    let Ok(stranger) = shared.strangers.try_acquire() else {
        tracing::debug!("too many streams that do not say who they are");
        return;
    };
    let (mut read, mut write) = relay_side(stream);
    let Ok(Ok(hello)) = timeout(PATIENCE, read.hello()).await else {
        return;
    };
    drop(stranger);
    let Ok(_seat) = shared.seats.try_acquire() else {
        return refuse(write, Refused::Busy).await;
    };
    let guest = match Guest::enter(hello, shared) {
        Ok(Some(guest)) => guest,
        Ok(None) => return,
        Err(why) => return refuse(write, why).await,
    };
    let Held { visit, got, .. } = guest.held;
    let time = shared.clock.now();
    write.answer(&Answer::Welcome { visit, got, time });
    if let Err(error) = guest.talk(&mut read, &mut write).await {
        tracing::debug!(%error, "a stream ended");
    }
}

async fn refuse<S: AsyncWrite>(mut write: GuestWriter<S>, why: Refused) {
    write.answer(&Answer::Refused(why));
    let _ = timeout(PATIENCE, write.finish()).await;
}

/// Someone with a place in a room. Gives it back when dropped, also when the relay stops in the middle.
struct Guest<'a> {
    shared: &'a Shared,
    room: String,
    id: String,
    held: Held,
}

impl<'a> Guest<'a> {
    /// The same questions as for a poll, in the same order. `None` for what our app never says.
    fn enter(hello: Hello, shared: &'a Shared) -> Result<Option<Self>, Refused> {
        let room = hello.room.to_ascii_uppercase();
        if !is_room(&room) || !is_id(&hello.id) {
            return Ok(None);
        }
        if hello.protocol != PROTOCOL_VERSION {
            return Err(Refused::Version(PROTOCOL_VERSION.to_owned()));
        }
        let (id, name, now) = (hello.id, name(Some(hello.name)), shared.now());
        let claim = shared.rooms().claim(&room, &id, &name, hello.place, now);
        match claim {
            Claim::Full => Err(Refused::Full),
            Claim::Late => Err(Refused::Late),
            Claim::Yours(held) => Ok(Some(Self {
                shared,
                room,
                id,
                held,
            })),
        }
    }

    /// Until either side ends it, or a newer poll or stream has taken the place.
    async fn talk<S: AsyncRead + AsyncWrite>(
        &self,
        read: &mut GuestReader<S>,
        write: &mut GuestWriter<S>,
    ) -> io::Result<()> {
        let (room, id, waiter) = (&self.room, &self.id, &self.held.waiter);
        let (mut told, mut got) = (self.held.seen, self.held.got);
        let mut silent = Instant::now() + SILENCE;
        let mut pace = Pace::new();
        loop {
            if write.is_idle() {
                let Some((messages, last)) = self.shared.rooms().after(room, id, waiter, told)
                else {
                    return Ok(());
                };
                for message in messages {
                    write.tell(message.said, &message.text);
                }
                told = last;
            } else if !self.shared.rooms().holds(room, id, waiter) {
                // Whoever does not read what is being written must not stay beside the newer one.
                return Ok(());
            }
            let next = tokio::select! {
                pushed = write.push(), if !write.is_idle() => {
                    pushed?;
                    continue;
                }
                () = waiter.notified() => continue,
                () = sleep_until(silent) => return Err(io::ErrorKind::TimedOut.into()),
                next = pace.next(read), if write.waiting() < MAX_WAITING => next?,
            };
            silent = Instant::now() + SILENCE;
            match next {
                FromGuest::Beat { seen, clock } => {
                    self.shared.rooms().confirm(room, id, waiter, seen);
                    write.beat(got, clock, self.shared.clock.now());
                }
                FromGuest::Message { said, body } => {
                    got += 1;
                    let msg = json::parse_msg(&String::from_utf8_lossy(&body));
                    let (number, now) = (Some((self.held.visit, got)), self.shared.now());
                    let mut rooms = self.shared.rooms();
                    if !rooms.holds(room, id, waiter) {
                        return Ok(());
                    }
                    let heard = rooms.hear(room, id, number, said, msg, now);
                    if matches!(heard, Heard::NotHere) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

impl Drop for Guest<'_> {
    fn drop(&mut self) {
        let now = self.shared.now();
        let mut rooms = self.shared.rooms();
        rooms.hang_up(&self.room, &self.id, &self.held.waiter, now);
    }
}

/// Lets [`PACE`] frames through in a second.
struct Pace {
    since: Instant,
    frames: u32,
}

impl Pace {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
        }
    }

    /// Can be dropped halfway, like the reading itself.
    async fn next<S: AsyncRead>(&mut self, read: &mut GuestReader<S>) -> io::Result<FromGuest> {
        let second = self.since + Duration::from_secs(1);
        if self.frames >= PACE {
            sleep_until(second).await;
        }
        let next = read.next().await?;
        if Instant::now() >= second {
            *self = Self::new();
        }
        self.frames += 1;
        Ok(next)
    }
}

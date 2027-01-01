//! A room whose relay runs here, with every way into it.

use std::sync::{Arc, OnceLock, Weak};

use wt_direct::Door;
use wt_invite::{HostedRoom, InviteError};
use wt_ports::BoxStream;
use wt_relay::Relay;

/// Dropping it closes the room for everybody.
pub struct Opened {
    pub room: HostedRoom,
    /// For those who connect directly, if anybody can.
    pub door: Option<Door>,
}

/// Opens the door while `room` opens, so that neither waits for the other. If there is no tunnel but a door, the room is
/// for those who can use it. `port` is for the relay of that one.
pub async fn open(
    room: impl Future<Output = Result<HostedRoom, InviteError>>,
    direct: Option<wt_direct::Settings>,
    port: u16,
) -> Result<Opened, InviteError> {
    let Some(direct) = direct else {
        let room = room.await?;
        return Ok(Opened { room, door: None });
    };
    // Nobody can come before the invite is out, and by then the relay is known. The door must not keep it running.
    let relay = Arc::new(OnceLock::<Weak<Relay>>::new());
    let to = |serve: fn(&Relay, BoxStream)| {
        let known = relay.clone();
        move |stream| {
            if let Some(relay) = known.get().and_then(Weak::upgrade) {
                serve(&relay, stream);
            }
        }
    };
    let door = Door::open(&direct, to(Relay::serve), to(Relay::serve_call));
    let (room, door) = tokio::join!(room, door);
    let door = match door {
        Ok(door) if door.can_be_found() => Some(door),
        Ok(_) => {
            tracing::warn!("no direct connections: no meeting server answers");
            None
        }
        Err(e) => {
            tracing::warn!("no direct connections: {e}");
            None
        }
    };
    let mut room = match room {
        Err(InviteError::Tunnel(why)) if door.is_some() => {
            tracing::warn!("no tunnel, so only direct connections: {why}");
            wt_invite::host_without_tunnel(port).await?
        }
        room => room?,
    };
    let _ = relay.set(Arc::downgrade(&room.relay));
    room.invite.direct = door.as_ref().map(Door::ticket);
    Ok(Opened { room, door })
}

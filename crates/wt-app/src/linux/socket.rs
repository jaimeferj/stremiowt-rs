//! What the commands go through. It is in a folder that only the user can open, so whoever can connect may give orders.

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use tokio::net::{UnixListener, UnixStream};

use super::Places;

pub struct Listener {
    socket: UnixListener,
    path: PathBuf,
}

impl Listener {
    /// What one that was killed left. Only for whoever has the lock: then it is nobody's.
    pub fn clear(places: &Places) -> io::Result<()> {
        match fs::remove_file(&places.socket) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Only for whoever has the lock.
    pub fn open(places: &Places) -> io::Result<Listener> {
        Listener::clear(places)?;
        let path = places.socket.clone();
        let socket = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        Ok(Listener { socket, path })
    }

    pub async fn accept(&mut self) -> io::Result<UnixStream> {
        Ok(self.socket.accept().await?.0)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub async fn connect(places: &Places) -> io::Result<UnixStream> {
    UnixStream::connect(&places.socket).await
}

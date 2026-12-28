//! The room server a host runs: long polling over HTTP/1.1, byte for byte what `Relay.cs` answers.

use std::io;
use std::time::Duration;

use wt_ports::RelayControl;

#[derive(Clone, Debug)]
pub struct RelayConfig {
    /// Taken over by a free port if it is in use.
    pub port: u16,
    /// Listen on every address instead of only this machine.
    pub lan: bool,
    pub timings: Timings,
}

/// Shorter ones are for tests.
#[derive(Clone, Debug)]
pub struct Timings {
    /// How long a poll with nothing to say is held.
    pub hold: Duration,
    /// Silence after which someone is considered gone.
    pub gone: Duration,
    /// How often that is checked.
    pub reap: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            hold: Duration::from_secs(25),
            gone: Duration::from_secs(45),
            reap: Duration::from_secs(5),
        }
    }
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            port: 8787,
            lan: false,
            timings: Timings::default(),
        }
    }
}

/// A running relay. Dropping it closes the rooms.
pub struct Relay {
    port: u16,
}

impl Relay {
    pub async fn start(config: RelayConfig) -> io::Result<Relay> {
        let _ = config;
        todo!()
    }

    /// The port really in use.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl RelayControl for Relay {
    fn set_host_id(&self, _id: &str) {
        todo!()
    }

    fn set_admin(&self, _on: bool) {
        todo!()
    }
}

/// Whether a StremioWT relay answers on this port of this machine (3 s at most).
pub async fn answers(port: u16) -> bool {
    let _ = port;
    todo!()
}

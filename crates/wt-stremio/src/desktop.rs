//! The person's desktop, over the session bus.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::timeout;
use zbus::Connection;
use zbus::connection::Builder;

const BUS_WITHIN: Duration = Duration::from_secs(5);

/// The session bus: this one's address, or the one of the environment.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bus(pub Option<String>);

impl Bus {
    pub async fn connect(&self) -> zbus::Result<Connection> {
        let bus = match &self.0 {
            Some(address) => Builder::address(address.as_str()),
            None => Builder::session(),
        };
        timeout(BUS_WITHIN, bus.method_timeout(BUS_WITHIN).build())
            .await
            .unwrap_or_else(|_| {
                let late = io::ErrorKind::TimedOut.into();
                Err(zbus::Error::InputOutput(Arc::new(late)))
            })
    }
}

//! The person's desktop: another Stremio on its session bus, and what the app cannot ask it for because we start it without
//! that bus.

use std::ffi::OsString;
use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::timeout;
use tracing::{info, warn};
use zbus::Connection;
use zbus::connection::Builder;

const BUS_WITHIN: Duration = Duration::from_secs(5);
const NAME: &str = "stremiowt-rs";
/// GNOME and KDE answer to it. A desktop that does not lets the screen go dark, and the log says so.
const SAVER: &str = "org.freedesktop.ScreenSaver";
const SAVER_PATH: &str = "/org/freedesktop/ScreenSaver";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Film {
    Plays,
    /// Paused, loading, at its end, or none.
    Stands,
    /// Stremio itself is gone.
    Closed,
}

pub(crate) struct Desktop {
    pub bus: Bus,
    /// Opens an address in the person's browser.
    pub opener: OsString,
    /// How long the screen stays on after a film stands. In a room it is often somebody else who pauses, or everybody waits for
    /// one who loads. Nobody has touched this computer for long then, and its screen would go dark at that very moment.
    pub on_after: Duration,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            bus: Bus::default(),
            opener: "xdg-open".into(),
            on_after: Duration::from_secs(60),
        }
    }
}

impl Desktop {
    /// Keeps the screen on while a film plays. If this ends in the middle, so does the connection, and the desktop
    /// forgets the wish by itself: the same if the program is killed.
    pub async fn keep_screen_on(&self, mut film: watch::Receiver<Film>) {
        while film.wait_for(|film| *film == Film::Plays).await.is_ok() {
            let wish = self.wish().await;
            match &wish {
                Ok(_) => info!("the screen stays on"),
                Err(e) => warn!("the desktop does not keep the screen on: {e}"),
            }
            self.until_it_stands(&mut film).await;
            if let Ok((bus, cookie)) = wish {
                let arguments = &(cookie,);
                let done = bus
                    .call_method(Some(SAVER), SAVER_PATH, Some(SAVER), "UnInhibit", arguments)
                    .await;
                match done {
                    Ok(_) => info!("the screen may go off"),
                    Err(e) => warn!("the desktop did not take the wish back: {e}"),
                }
            }
        }
    }

    async fn wish(&self) -> zbus::Result<(Connection, u32)> {
        let bus = self.bus.connect().await?;
        let arguments = &(NAME, "A film is playing");
        let answer = bus
            .call_method(Some(SAVER), SAVER_PATH, Some(SAVER), "Inhibit", arguments)
            .await?;
        let cookie = answer.body().deserialize()?;
        Ok((bus, cookie))
    }

    async fn until_it_stands(&self, film: &mut watch::Receiver<Film>) {
        loop {
            match film.wait_for(|film| *film != Film::Plays).await.as_deref() {
                Ok(Film::Stands) => {}
                _ => return,
            }
            let goes_on = film.wait_for(|film| *film != Film::Stands);
            match timeout(self.on_after, goes_on).await {
                Ok(Ok(now)) if *now == Film::Plays => {}
                _ => return,
            }
        }
    }

    /// `address` comes from the page, which has it from addons, so from anybody.
    pub fn open_in_browser(&self, address: &str) {
        let scheme = ["https://", "http://"]
            .iter()
            .any(|s| address.starts_with(s));
        if !scheme || address.len() > 8192 || !address.bytes().all(|b| b.is_ascii_graphic()) {
            return warn!("a link that is not for a browser was not opened");
        }
        let started = Command::new(&self.opener)
            .arg(address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        match started {
            Ok(mut opener) => drop(tokio::spawn(async move {
                match opener.wait().await {
                    Ok(status) if status.success() => {}
                    ended => warn!("the browser was not opened: {ended:?}"),
                }
            })),
            Err(e) => warn!("the browser was not opened: {e}"),
        }
    }
}

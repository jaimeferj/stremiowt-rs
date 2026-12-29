//! Finding the Stremio app, and starting one of our own, next to whatever is open already.

use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::time::timeout;
use tracing::{info, warn};
use wt_protocol::Msg;
use zbus::fdo::DBusProxy;

use crate::Link;
use crate::desktop::Bus;
use crate::hook;

/// Its name for Flatpak and on the session bus.
const APP: &str = "com.stremio.Stremio";
const PAGE: &str = "http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/";
/// Before the mark that `hook.mjs` looks for.
const MARK: &str = "?wt=";
const FLATPAK_WITHIN: Duration = Duration::from_secs(10);

/// The Stremio app installed on this computer.
#[derive(Clone, Debug)]
pub struct Stremio {
    system: System,
}

/// What the rest of the computer is, except in tests.
#[derive(Clone, Debug)]
pub(crate) struct System {
    pub flatpak: OsString,
    pub bus: Bus,
    pub ends_within: Duration,
    /// The variables that matter here; `None` for the real ones.
    pub vars: Option<HashMap<&'static str, String>>,
}

impl Default for System {
    fn default() -> Self {
        Self {
            flatpak: "flatpak".into(),
            bus: Bus::default(),
            ends_within: Duration::from_secs(10),
            vars: None,
        }
    }
}

impl System {
    fn var(&self, name: &str) -> Option<String> {
        match &self.vars {
            Some(vars) => vars.get(name).cloned(),
            None => env::var(name).ok(),
        }
    }
}

/// Is a Stremio open that is not ours?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Closed,
    /// Ours opens next to it, and both share one profile. While both are open, changes can be lost: each writes its whole
    /// library or settings from memory, also over what the other one saved minutes before.
    Open,
}

#[derive(Debug, thiserror::Error)]
pub enum StremioError {
    #[error("flatpak is not installed")]
    NoFlatpak,
    #[error("com.stremio.Stremio is not installed")]
    NotInstalled,
    #[error("Stremio did not start: {0}")]
    Start(#[from] io::Error),
}

impl StremioError {
    /// What to tell the person: a key of `wt-i18n`, without arguments.
    pub fn text(&self) -> &'static str {
        match self {
            Self::NoFlatpak => {
                "Flatpak n'est pas installé : stremiowt-rs utilise l'appli Stremio de Flathub."
            }
            Self::NotInstalled => {
                "L'appli Stremio de Flathub n'est pas installée. Pour l'installer : flatpak install flathub com.stremio.Stremio"
            }
            Self::Start(_) => "Stremio n'a pas pu démarrer.",
        }
    }
}

/// Is a Stremio open that this program, or an earlier run of it, has started? It stays open when the program ends, and it
/// is not on the session bus, so [`Stremio::presence`] does not see it.
///
/// For before the first `start`, and for removing the program: two of ours would delete each other's films. After a
/// `start` it also says yes for the one of this program.
pub fn ours_is_open() -> io::Result<bool> {
    let us = fs::metadata("/proc/self")?.uid();
    is_one_ours(Path::new("/proc"), us)
}

pub(crate) fn is_one_ours(processes: &Path, user: u32) -> io::Result<bool> {
    // One that cannot be read does not hide ours, which may come later.
    let mut answer = Ok(false);
    for file in fs::read_dir(processes)? {
        let file = file?;
        if file.file_name().as_encoded_bytes()[0].is_ascii_digit() {
            match is_ours(&file.path(), user) {
                Ok(true) => return Ok(true),
                Ok(false) => {}
                error => answer = error,
            }
        }
    }
    answer
}

/// By the address of the page, with our mark: that is on its command line, and nobody else has it.
pub(crate) fn is_ours(process: &Path, user: u32) -> io::Result<bool> {
    let marked = format!("{PAGE}{MARK}");
    let look = || {
        Ok(fs::metadata(process)?.uid() == user
            && fs::read(process.join("cmdline"))?
                .split(|byte| *byte == 0)
                .any(|arg| arg.starts_with(marked.as_bytes())))
    };
    // Most of what cannot be read here has just ended.
    look().or_else(|e: io::Error| match process.try_exists() {
        Ok(false) => Ok(false),
        _ => Err(e),
    })
}

impl Stremio {
    /// Looks for the Flatpak, in the user's and in the system's installation.
    pub async fn find() -> Result<Stremio, StremioError> {
        Self::find_in(System::default()).await
    }

    pub(crate) async fn find_in(system: System) -> Result<Stremio, StremioError> {
        let info = Command::new(&system.flatpak)
            .args(["info", "--show-ref", APP])
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let info = timeout(FLATPAK_WITHIN, info)
            .await
            .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()));
        match info {
            Ok(output) if output.status.success() => Ok(Stremio { system }),
            Ok(output) => {
                let why = String::from_utf8_lossy(&output.stderr);
                info!("flatpak: {}", why.trim());
                Err(StremioError::NotInstalled)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(StremioError::NoFlatpak),
            Err(e) => Err(e.into()),
        }
    }

    /// Nothing depends on this to start. The one we started does not count: it is not on the session bus.
    pub async fn presence(&self) -> Presence {
        let is_open = async {
            let bus = self.system.bus.connect().await?;
            let name = APP.try_into().expect("a valid name");
            Ok::<_, zbus::Error>(DBusProxy::new(&bus).await?.name_has_owner(name).await?)
        };
        match is_open.await {
            Ok(true) => Presence::Open,
            Ok(false) => Presence::Closed,
            Err(e) => {
                warn!("cannot tell whether Stremio is open: {e}");
                Presence::Closed
            }
        }
    }

    /// Starts a Stremio with our script in its page, also after the one before was closed, with the same `link`. Another
    /// Stremio that is open is left alone. Does nothing if the one of this `link` is still open.
    ///
    /// Returns once the app is started, which is before the page is there: `Attached` says that. The app does not
    /// end with this program.
    pub async fn start(&self, link: &Link) -> Result<(), StremioError> {
        let shared = link.shared().clone();
        if !shared.opening(self.system.ends_within).await {
            return Ok(());
        }
        let (mut app, proxy) = self
            .run(&shared.extras.script_address)
            .inspect_err(|_| shared.did_not_open())?;
        shared.extras.opened(proxy);
        tokio::spawn(async move {
            // `flatpak run` ends with the app.
            match app.wait().await {
                Ok(status) => info!("Stremio has ended: {status}"),
                Err(e) => warn!("Stremio cannot be watched: {e}"),
            }
            shared.closed();
        });
        Ok(())
    }

    /// The app, and the port that its proxy will have.
    fn run(&self, script_address: &str) -> io::Result<(Child, u16)> {
        // Free now, and nobody else is told about it, so it is still free when Stremio's server is there to take it.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port();
        let proxy = format!("http://127.0.0.1:{port}");
        let mut theirs = Msg::new();
        for name in hook::PROXY_SETTINGS {
            if let Some(value) = self.system.var(name) {
                theirs.set(name, value);
            }
        }
        let https_proxy = if theirs.is_empty() {
            "direct://"
        } else {
            &proxy
        };
        let hook = hook::hook(script_address, port, &theirs);
        // In the environment and not on the command line, which other users of the computer can read.
        let mut node_options = self.system.var("NODE_OPTIONS").unwrap_or_default();
        node_options.push(' ');
        node_options.push_str(&hook.option);

        let mut app = Command::new(&self.system.flatpak);
        // On the session bus there can only be one Stremio: a second one would bring the first to the front and end.
        app.args(["run", "--no-session-bus"])
            .args(["--env=DBUS_SESSION_BUS_ADDRESS=disabled:", APP])
            .args(["--url", &format!("{PAGE}{MARK}{}", hook.mark)]);
        for name in hook::PROXY_SETTINGS {
            app.env_remove(name);
        }
        let app = app
            .env("NODE_OPTIONS", node_options)
            .env("GIO_USE_PROXY_RESOLVER", "libproxy")
            .env("http_proxy", &proxy)
            .env("https_proxy", https_proxy)
            // Stremio has to go on without us: no pipe that could break, and Ctrl+C in our terminal is not for it.
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        Ok((app, port))
    }
}

//! Finding the Stremio app, asking it to close, and starting it with our hook in its server.

use std::env;
use std::ffi::OsString;
use std::io;
use std::net::Ipv4Addr;
use std::process::{Output, Stdio};
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::{Instant, sleep, timeout};
use tracing::{info, warn};

use crate::Link;

/// Its name for Flatpak and on the session bus.
const APP: &str = "com.stremio.Stremio";
const PAGE: &str = "http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/";
const TOOL_WITHIN: Duration = Duration::from_secs(10);
const PORT_WITHIN: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(100);

/// The Stremio app installed on this computer.
#[derive(Clone, Debug)]
pub struct Stremio {
    system: System,
}

/// What the rest of the computer is, except in tests.
#[derive(Clone, Debug)]
pub(crate) struct System {
    pub flatpak: OsString,
    pub gdbus: OsString,
    pub busctl: OsString,
    pub port: u16,
    pub quits_within: Duration,
}

impl Default for System {
    fn default() -> Self {
        Self {
            flatpak: "flatpak".into(),
            gdbus: "gdbus".into(),
            busctl: "busctl".into(),
            port: 11470,
            quits_within: Duration::from_secs(10),
        }
    }
}

/// Is Stremio running?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Closed,
    /// The app is open. [`Stremio::ask_to_quit`] can close it.
    Open,
    /// Something else has the port of its streaming server (11470): another edition of Stremio, or its server alone.
    /// The app cannot work with us until that is closed, and we have no way to ask for it.
    PortTaken,
}

#[derive(Debug, thiserror::Error)]
pub enum StremioError {
    #[error("flatpak is not installed")]
    NoFlatpak,
    #[error("com.stremio.Stremio is not installed")]
    NotInstalled,
    /// See [`Presence::Open`].
    #[error("Stremio is already open")]
    AlreadyOpen,
    /// See [`Presence::PortTaken`].
    #[error("another program uses port 11470")]
    PortTaken,
    #[error("Stremio did not close")]
    StillOpen,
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
            Self::AlreadyOpen => "Stremio est déjà ouvert : il faut le redémarrer.",
            Self::PortTaken => {
                "Un autre Stremio, ou son serveur, est déjà ouvert (port 11470). Ferme-le d'abord."
            }
            Self::StillOpen => "Stremio ne s'est pas fermé. Ferme-le toi-même, puis réessaie.",
            Self::Start(_) => "Stremio n'a pas pu démarrer.",
        }
    }
}

impl Stremio {
    /// Looks for the Flatpak, in the user's and in the system's installation.
    pub async fn find() -> Result<Stremio, StremioError> {
        Self::find_in(System::default()).await
    }

    pub(crate) async fn find_in(system: System) -> Result<Stremio, StremioError> {
        let info = run(&system.flatpak, &["info", "--show-ref", APP]).await;
        match info {
            Ok(output) if output.status.success() => Ok(Stremio { system }),
            Ok(output) => {
                info!(
                    "flatpak: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                );
                Err(StremioError::NotInstalled)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(StremioError::NoFlatpak),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn presence(&self) -> Presence {
        // A server without its app may be one that is just closing.
        for _ in 0..10 {
            if self.is_on_the_bus().await {
                return Presence::Open;
            }
            if !self.port_answers().await {
                return Presence::Closed;
            }
            sleep(POLL).await;
        }
        Presence::PortTaken
    }

    /// Asks the app to close through its own `quit` action, and waits until it has. **Only after the person agreed**:
    /// they may be watching something. Never kills anything: [`StremioError::StillOpen`] if it does not close.
    pub async fn ask_to_quit(&self) -> Result<(), StremioError> {
        match self.presence().await {
            Presence::Closed => return Ok(()),
            Presence::PortTaken => return Err(StremioError::PortTaken),
            Presence::Open => {}
        }
        // Its answer says nothing: the app may be gone before it can give one.
        let _ = self
            .call(
                APP,
                "/com/stremio/Stremio",
                "org.gtk.Actions",
                "Activate",
                Args::Quit,
            )
            .await;
        let start = Instant::now();
        while start.elapsed() < self.system.quits_within {
            if !self.is_on_the_bus().await && !self.port_answers().await {
                return Ok(());
            }
            sleep(POLL).await;
        }
        Err(StremioError::StillOpen)
    }

    /// Starts the app with our script in its page. Also after it was closed, with the same `link`.
    ///
    /// Returns once the app is started, which is before the page is there: `Attached` says that. The app does not
    /// end with this program.
    pub async fn start(&self, link: &Link) -> Result<(), StremioError> {
        match self.presence().await {
            // It would only come to the front, without us in it.
            Presence::Open => return Err(StremioError::AlreadyOpen),
            Presence::PortTaken => return Err(StremioError::PortTaken),
            Presence::Closed => {}
        }
        let shared = link.shared().clone();
        if !shared.opening(self.system.quits_within).await {
            return Err(StremioError::AlreadyOpen);
        }
        // Not on the command line, which other users of the computer can read.
        let mut node_options = env::var_os("NODE_OPTIONS").unwrap_or_default();
        node_options.push(" ");
        node_options.push(&shared.hook.option);
        let mut app = Command::new(&self.system.flatpak)
            .args(["run", APP, "--url"])
            .arg(format!("{PAGE}?wt={}", shared.hook.mark))
            .env("NODE_OPTIONS", node_options)
            // Stremio has to go on without us: no pipe that could break, and Ctrl+C in our terminal is not for it.
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .inspect_err(|_| shared.did_not_open())?;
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

    async fn port_answers(&self) -> bool {
        let connect = TcpStream::connect((Ipv4Addr::LOCALHOST, self.system.port));
        matches!(timeout(PORT_WITHIN, connect).await, Ok(Ok(_)))
    }

    async fn is_on_the_bus(&self) -> bool {
        let answer = self
            .call(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Args::Name,
            )
            .await;
        answer.is_some_and(|text| text.contains("true"))
    }

    /// One call on the session bus, with whichever tool is there. No answer if it failed.
    async fn call(
        &self,
        name: &str,
        path: &str,
        interface: &str,
        method: &str,
        args: Args,
    ) -> Option<String> {
        let full_method = format!("{interface}.{method}");
        let mut gdbus = vec!["call", "--session", "--timeout", "5", "--dest", name];
        gdbus.extend(["--object-path", path, "--method", &full_method]);
        let mut busctl = vec![
            "--user",
            "--timeout=5",
            "call",
            name,
            path,
            interface,
            method,
        ];
        match args {
            Args::Name => {
                gdbus.push(APP);
                busctl.extend(["s", APP]);
            }
            // The action, no parameter, no data about the platform.
            Args::Quit => {
                gdbus.extend(["quit", "[]", "{}"]);
                busctl.extend(["sava{sv}", "quit", "0", "0"]);
            }
        }
        for (tool, args) in [(&self.system.gdbus, &gdbus), (&self.system.busctl, &busctl)] {
            match run(tool, args).await {
                Ok(output) if output.status.success() => {
                    return Some(String::from_utf8_lossy(&output.stdout).into_owned());
                }
                Ok(output) => {
                    let why = String::from_utf8_lossy(&output.stderr);
                    info!("session bus, {method}: {}", why.trim());
                    return None;
                }
                Err(e) => info!("cannot run {}: {e}", tool.to_string_lossy()),
            }
        }
        warn!("no gdbus and no busctl: cannot tell whether Stremio is open");
        None
    }
}

enum Args {
    Name,
    Quit,
}

async fn run(program: &OsString, args: &[&str]) -> io::Result<Output> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    timeout(TOOL_WITHIN, output)
        .await
        .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
}

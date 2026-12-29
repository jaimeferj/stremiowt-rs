//! Finding Stremio 5 for Windows, and starting it with a debugging port in its browser: `docs/adr/windows-debugging-port.md`.
//!
//! Windows has one Stremio per person: starting a second one brings the first to the front. Nothing here ever closes one.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::time::sleep;
use tracing::{info, warn};

use crate::Link;
use crate::devtools::{self, PORT_FILE, Script};

/// The browser reads it, and adds it to what Stremio asks for.
const ARGUMENTS: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
/// One that is free. A fixed one could be somebody else's: the original has 9333.
const ANY_PORT: &str = "--remote-debugging-port=0";
/// In the browser's profile for as long as the browser runs.
const RUNS_FILE: &str = "lockfile";
/// So often in a row a browser that runs does not answer: it is not ours. The original closes our Stremio and opens its own, and
/// both have the same profile.
const SILENT_TIMES: u32 = 5;
/// The Stremio before may have gone a moment ago.
const ENDS_WITHIN: Duration = Duration::from_secs(2);

/// Stremio 5, installed on this computer.
#[derive(Clone, Debug)]
pub struct Stremio {
    exe: PathBuf,
    /// The folder of the browser in it.
    profile: PathBuf,
    pub(crate) answers_within: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum StremioError {
    #[error("Stremio 5 is not installed")]
    NotInstalled,
    /// There can be only one, and our script is not let into it.
    #[error("Stremio is open already, without us")]
    AlreadyOpen,
    #[error("Stremio's browser has not opened its debugging port")]
    NoAnswer,
    #[error("Stremio did not start: {0}")]
    Start(#[from] io::Error),
}

impl StremioError {
    /// What to tell the person: a key of `wt-i18n`, without arguments.
    pub fn text(&self) -> &'static str {
        match self {
            Self::NotInstalled => {
                "Stremio est introuvable. Installe Stremio pour Windows depuis https://www.stremio.com/downloads puis relance."
            }
            Self::AlreadyOpen => {
                "Stremio est déjà ouvert. Ferme-le complètement (aussi l'icône près de l'horloge), puis réessaie."
            }
            Self::NoAnswer => {
                "Stremio ne répond pas. Ferme Stremio complètement (aussi l'icône près de l'horloge), puis réessaie."
            }
            Self::Start(_) => "Stremio n'a pas pu démarrer.",
        }
    }
}

impl Stremio {
    pub(crate) fn at(exe: PathBuf) -> Stremio {
        // Where the browser of a program keeps its files, unless told otherwise.
        let folder = env::var_os("WEBVIEW2_USER_DATA_FOLDER").unwrap_or_else(|| {
            let mut folder = OsString::from(&exe);
            folder.push(".WebView2");
            folder
        });
        Stremio {
            profile: PathBuf::from(folder).join("EBWebView"),
            exe,
            answers_within: Duration::from_secs(60),
        }
    }

    /// As [`Stremio::start`], with the script for the page.
    pub(crate) async fn start_with(
        &self,
        link: &Link,
        script: Arc<Script>,
    ) -> Result<(), StremioError> {
        let shared = link.shared().clone();
        if !shared.opening(ENDS_WITHIN).await {
            // It may be only an icon near the clock.
            self.run()?;
            return Ok(());
        }
        // Everything in one task: whoever has called this may give up, and Stremio is there all the same.
        let (tell, told) = oneshot::channel();
        let stremio = self.clone();
        link.keep(async move {
            let app = match stremio.open().await {
                Ok(app) => app,
                Err(e) => {
                    shared.did_not_open();
                    let _ = tell.send(Err(e));
                    return;
                }
            };
            let _ = tell.send(Ok(()));
            tokio::select! {
                () = devtools::follow(&shared, &script, &stremio.profile) => {}
                () = stremio.ended(app) => info!("Stremio has ended"),
            }
            shared.closed();
        });
        // There is no answer if the link is gone, and nobody who wants one.
        told.await.unwrap_or(Ok(()))
    }

    /// Until Stremio's browser answers. No `Child` if it was open already and lets us in: an earlier run of this program has
    /// left it so.
    async fn open(&self) -> Result<Option<Child>, StremioError> {
        if !self.answers().await {
            let _ = fs::remove_file(self.profile.join(PORT_FILE));
        }
        #[cfg(windows)]
        let _policy = crate::registry::Policy::set(&self.exe, &arguments());
        let mut app = self.run()?;
        let started = Instant::now();
        loop {
            let ended = app.try_wait()?;
            match (self.answers().await, ended) {
                (true, None) => return Ok(Some(app)),
                (true, Some(_)) => return Ok(None),
                (false, Some(status)) if status.success() => return Err(StremioError::AlreadyOpen),
                (false, Some(status)) => return Err(io::Error::other(status.to_string()).into()),
                (false, None) if started.elapsed() > self.answers_within => {
                    return Err(StremioError::NoAnswer);
                }
                (false, None) => sleep(Duration::from_millis(200)).await,
            }
        }
    }

    async fn answers(&self) -> bool {
        devtools::knock(&self.profile).await.is_some()
    }

    fn run(&self) -> io::Result<Child> {
        let mut app = Command::new(&self.exe);
        if let Some(folder) = self.exe.parent() {
            app.current_dir(folder);
        }
        // Stremio goes on without us, and Ctrl+C in our terminal is not for it.
        #[cfg(windows)]
        app.creation_flags(crate::windows::DETACHED | crate::windows::NEW_GROUP);
        app.env(ARGUMENTS, arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }

    /// Returns when Stremio is no more. Closing its window may only hide it: that is a setting of Stremio's.
    async fn ended(&self, app: Option<Child>) {
        if let Some(mut app) = app
            && let Err(e) = app.wait().await
        {
            warn!("Stremio cannot be watched: {e}");
        }
        // The one that is open may not be the one we have started, and the browser ends a moment later.
        let mut silent = 0;
        while silent < SILENT_TIMES {
            silent = match self.answers().await {
                true => 0,
                false if self.profile.join(RUNS_FILE).exists() => silent + 1,
                false => return,
            };
            sleep(Duration::from_millis(500)).await;
        }
        info!("another program has opened Stremio in the place of ours");
    }
}

/// With what the person has set for all programs of this kind.
fn arguments() -> String {
    let theirs = env::var(ARGUMENTS).unwrap_or_default();
    format!("{theirs} {ANY_PORT}").trim_start().to_owned()
}

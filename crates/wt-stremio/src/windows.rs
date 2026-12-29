//! What only Windows itself can answer, and what a link needs there beside the page.

use std::env;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc;
use wt_i18n::Texts;
use wt_ports::PageEvent;

use crate::devtools::Script;
use crate::launch::{Stremio, StremioError};
use crate::{Link, registry};

/// `DETACHED_PROCESS`: without our terminal.
pub const DETACHED: u32 = 0x8;
/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C there is not for it.
pub const NEW_GROUP: u32 = 0x200;
const EXE: &str = "stremio-shell-ng.exe";

impl Stremio {
    /// Looks where Stremio's installer puts it, and where Windows says that it is.
    pub async fn find() -> Result<Stremio, StremioError> {
        let usual = [
            ("LOCALAPPDATA", r"Programs\Stremio"),
            ("ProgramFiles", "Stremio"),
            ("ProgramFiles(x86)", "Stremio"),
        ];
        let usual = usual.into_iter().filter_map(|(name, folder)| {
            let above = env::var_os(name).filter(|above| !above.is_empty())?;
            Some(PathBuf::from(above).join(folder))
        });
        usual
            .chain(registry::folders_of("Stremio"))
            .map(|folder| folder.join(EXE))
            .find(|exe| exe.is_file())
            .map(Stremio::at)
            .ok_or(StremioError::NotInstalled)
    }

    /// Starts Stremio with our script in its page, also after the one before was closed, with the same `link`. If the one
    /// of this `link` is still open, its window comes to the front.
    ///
    /// Returns once Stremio answers, which takes some seconds and at most a minute: `Attached` comes about then.
    /// Stremio does not end with this program. One that an earlier run has left open is taken over.
    pub async fn start(&self, link: &Link) -> Result<(), StremioError> {
        let script = link.shared().extras.script.clone();
        self.start_with(link, script).await
    }
}

pub async fn open(texts: &Texts) -> io::Result<(Link, mpsc::UnboundedReceiver<PageEvent>)> {
    let script = Arc::new(Script::new(texts));
    Ok(Link::new(Extras { script }))
}

/// The app does everything else by itself here.
pub struct Extras {
    script: Arc<Script>,
}

impl Extras {
    pub fn page_came(&self) {}
    pub fn page_left(&self) {}
    pub fn closed(&self) {}
    pub fn heard(&self, _kind: &str, _rest: &str) -> bool {
        false
    }
    pub fn streaming_server(&self) -> String {
        "http://127.0.0.1:11470".to_owned()
    }
}

//! Notifications, messages and the browser.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use async_trait::async_trait;
use tokio::runtime::Handle;
use tokio::sync::{SetOnce, oneshot};
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};
use winsafe::prelude::Handle as _;
use winsafe::{CoInitializeEx, HWND, co};
use wt_i18n::Texts;

use super::window::{self, Tray};
use crate::app::Remote;
use crate::clipboard::Clipboard;
use crate::desktop::{Answer, Desktop};
use crate::menu;

/// Nobody waits longer than this for something that should take no time.
const PATIENCE: Duration = Duration::from_secs(5);
/// The same when we are about to end.
const LAST_PATIENCE: Duration = Duration::from_secs(1);
/// The taskbar can crash and start again without our icon.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct SystemDesktop {
    /// Set once it is known whether there can be one.
    tray: SetOnce<Option<Arc<Tray>>>,
    clipboard: Clipboard,
}

impl SystemDesktop {
    /// The icon near the clock, until the program ends.
    pub async fn show_icon(self: Arc<Self>, texts: Texts, remote: Remote) {
        let mut views = remote.view.clone();
        let tray = window::open(texts.clone(), remote).await.ok();
        let _ = self.tray.set(tray.clone());
        let Some(tray) = tray else {
            return tracing::info!("no tray: there can be no windows here");
        };
        let mut was_shown = true;
        loop {
            let text = menu::status(&views.borrow_and_update(), &texts);
            let is_shown = with(&tray, move |tray| tray.say(&text)).await == Some(true);
            if was_shown && !is_shown {
                tracing::info!("no tray: Windows does not show our icon");
            }
            was_shown = is_shown;
            tokio::select! {
                changed = views.changed() => if changed.is_err() { break },
                () = sleep(LOOK_AGAIN) => {}
            }
        }
        with(&tray, Tray::take_away).await;
    }

    /// To somebody who has just started us, has no terminal, and may see nothing else of us. Returns once they have
    /// read it.
    pub async fn tell(&self, text: &str) {
        let text = text.to_owned();
        let _ = spawn_blocking(move || window::tell(&text)).await;
    }

    async fn tray(&self) -> Option<Arc<Tray>> {
        timeout(PATIENCE, self.tray.wait()).await.ok()?.clone()
    }

    /// Waits for what is still on its way out.
    pub async fn finish(&self) {
        let _ = timeout(LAST_PATIENCE, self.clipboard.finish()).await;
    }
}

/// The taskbar may take its time.
async fn with<T: Send + 'static>(
    tray: &Arc<Tray>,
    act: impl FnOnce(&Tray) -> T + Send + 'static,
) -> Option<T> {
    let tray = tray.clone();
    spawn_blocking(move || act(&tray)).await.ok()
}

#[async_trait]
impl Desktop for SystemDesktop {
    async fn notify(&self, text: &str) {
        if let Some(tray) = self.tray().await {
            let text = text.to_owned();
            with(&tray, move |tray| tray.notify(&text)).await;
        }
    }

    /// These notifications have no buttons. A click on it is the first one, so that one is written in it.
    async fn ask(&self, text: &str, buttons: &[&str]) -> Answer {
        let (Some(tray), Some(button)) = (self.tray().await, buttons.first()) else {
            return Answer::Nobody;
        };
        let text = format!("{text}\n→ {button}");
        let (answer, answered) = oneshot::channel();
        let mut shown = Shown {
            tray: tray.clone(),
            answered,
        };
        with(&tray, move |tray| tray.ask(&text, answer)).await;
        (&mut shown.answered).await.unwrap_or(Answer::Nobody)
    }

    async fn copy(&self, text: &str) -> bool {
        self.clipboard.copy(text).await
    }
}

/// A question that can be seen. Taken away when nobody waits for its answer any more.
struct Shown {
    tray: Arc<Tray>,
    answered: oneshot::Receiver<Answer>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.answered.close();
        if let Ok(runtime) = Handle::try_current() {
            let tray = self.tray.clone();
            runtime.spawn_blocking(move || tray.forget());
        }
    }
}

/// In the person's browser. For the pages the roulette links to.
pub fn open_url(url: &str) {
    if !is_a_page(url) {
        return tracing::warn!("not opened, because it is no https address");
    }
    let url = url.to_owned();
    // On its own thread: what Windows asks for the browser may want one set up like this, and may take its time.
    thread::spawn(move || {
        let _com = CoInitializeEx(co::COINIT::APARTMENTTHREADED | co::COINIT::DISABLE_OLE1DDE);
        let opened = HWND::NULL.ShellExecute("open", &url, None, None, co::SW::SHOWNORMAL);
        if let Err(e) = opened {
            tracing::warn!("the browser did not open: {e}");
        }
    });
}

/// Windows gives it to the browser as a part of a command line.
fn is_a_page(url: &str) -> bool {
    url.starts_with("https://") && url.chars().all(|c| c.is_ascii_graphic() && c != '"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_go_to_the_browser() {
        assert!(is_a_page("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        for other in [
            "http://a.example",
            "file:///C:/Windows/System32/calc.exe",
            r"C:\Windows\System32\calc.exe",
            "https://a.example/\" --other",
            "https://a.example/\n",
            "",
        ] {
            assert!(!is_a_page(other), "{other}");
        }
    }
}

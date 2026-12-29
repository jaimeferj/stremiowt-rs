//! Notifications and the browser.

use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use tokio::runtime::Handle;
use tokio::sync::OnceCell;
use tokio::task::JoinSet;
use tokio::time::timeout;
use wt_i18n::Texts;
use zbus::Variant;

use super::tray;
use crate::app::Remote;
use crate::clipboard::Clipboard;
use crate::desktop::{Answer, Desktop};

/// Nobody waits longer than this for something that should take no time.
const PATIENCE: Duration = Duration::from_secs(5);
/// The same when we are about to end.
const LAST_PATIENCE: Duration = Duration::from_secs(1);

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    fn get_capabilities(&self) -> zbus::Result<Vec<String>>;

    #[expect(clippy::too_many_arguments, reason = "the interface is like that")]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Variant<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;
}

/// Connects when it is first needed. Most evenings do without.
#[derive(Default)]
pub struct SystemDesktop {
    notifications: OnceCell<Option<Notifications>>,
    clipboard: Clipboard,
    /// Notifications that are being taken away.
    leaving: Mutex<JoinSet<()>>,
}

struct Notifications {
    server: NotificationsProxy<'static>,
    has_buttons: bool,
    /// The text is read as HTML.
    has_markup: bool,
}

impl Notifications {
    async fn connect() -> zbus::Result<Notifications> {
        let bus = zbus::connection::Builder::session()
            .method_timeout(PATIENCE)
            .build();
        let bus = timeout(PATIENCE, bus)
            .await
            .map_err(|_| zbus::Error::Failure("the bus does not answer".to_owned()))??;
        let server = NotificationsProxy::new(&bus).await?;
        let can = server.get_capabilities().await?;
        let can = |what: &str| can.iter().any(|c| c == what);
        Ok(Notifications {
            has_buttons: can("actions"),
            has_markup: can("body-markup"),
            server,
        })
    }

    async fn show(&self, text: &str, buttons: &[&str]) -> zbus::Result<u32> {
        let text = match self.has_markup {
            true => (text.replace('&', "&amp;"))
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
            false => text.to_owned(),
        };
        let keys: Vec<String> = (0..buttons.len()).map(|i| i.to_string()).collect();
        let actions: Vec<&str> = (keys.iter().zip(buttons))
            .flat_map(|(key, label)| [key.as_str(), label])
            .collect();
        // A question stays until it is answered.
        let (urgency, expires) = if buttons.is_empty() {
            (1u8, -1)
        } else {
            (2, 0)
        };
        let hints = HashMap::from([
            ("urgency", Variant::from(urgency)),
            ("desktop-entry", Variant::from("stremiowt-rs")),
        ]);
        let title = "Watch Together";
        self.server
            .notify(
                title,
                0,
                "stremiowt-rs",
                title,
                &text,
                &actions,
                hints,
                expires,
            )
            .await
    }
}

impl SystemDesktop {
    /// The icon near the clock, until the program ends.
    pub async fn show_icon(self: Arc<Self>, texts: Texts, remote: Remote) {
        tray::show(texts, remote).await;
    }

    /// To somebody who has just started us, has no terminal, and may see nothing else of us.
    pub async fn tell(&self, text: &str) {
        self.notify(text).await;
    }

    async fn notifications(&self) -> Option<&Notifications> {
        let connect = async || {
            (Notifications::connect().await)
                .inspect_err(|e| tracing::info!("no notifications: {e}"))
                .ok()
        };
        self.notifications.get_or_init(connect).await.as_ref()
    }

    async fn ask_with(
        &self,
        notifications: &Notifications,
        text: &str,
        buttons: &[&str],
    ) -> zbus::Result<Answer> {
        // One stream for both signals, because pressing a button sends first the one and then the other.
        let mut signals = notifications.server.inner().receive_all_signals().await?;
        let id = notifications.show(text, buttons).await?;
        let mut shown = Shown {
            server: Some(notifications.server.clone()),
            id,
            desktop: self,
        };
        while let Some(signal) = signals.next().await {
            let (header, body) = (signal.header(), signal.body());
            let answer = match header.member().map(|name| name.as_str()) {
                Some("ActionInvoked") => match body.deserialize::<(u32, &str)>()? {
                    (about, key) if about == id => match key.parse() {
                        Ok(button) => Answer::Button(button),
                        Err(_) => continue,
                    },
                    _ => continue,
                },
                Some("NotificationClosed") => match body.deserialize::<(u32, u32)>()? {
                    (about, _) if about == id => {
                        shown.server = None;
                        Answer::Dismissed
                    }
                    _ => continue,
                },
                _ => continue,
            };
            return Ok(answer);
        }
        Ok(Answer::Nobody)
    }

    /// Waits for what is still on its way out.
    pub async fn finish(&self) {
        let mut leaving = std::mem::take(&mut *self.leaving.lock().unwrap());
        let rest = async {
            while leaving.join_next().await.is_some() {}
            self.clipboard.finish().await;
        };
        let _ = timeout(LAST_PATIENCE, rest).await;
    }
}

#[async_trait]
impl Desktop for SystemDesktop {
    async fn notify(&self, text: &str) {
        if let Some(notifications) = self.notifications().await
            && let Err(e) = notifications.show(text, &[]).await
        {
            tracing::warn!("a notification was not shown: {e}");
        }
    }

    async fn ask(&self, text: &str, buttons: &[&str]) -> Answer {
        let Some(notifications) = self.notifications().await else {
            return Answer::Nobody;
        };
        if !notifications.has_buttons {
            self.notify(text).await;
            return Answer::Nobody;
        }
        (self.ask_with(notifications, text, buttons).await).unwrap_or_else(|e| {
            tracing::warn!("a question was not shown: {e}");
            Answer::Nobody
        })
    }

    async fn copy(&self, text: &str) -> bool {
        self.clipboard.copy(text).await
    }
}

/// A question that can be seen. Taken away when nobody waits for its answer any more.
struct Shown<'a> {
    /// `None` once it is gone.
    server: Option<NotificationsProxy<'static>>,
    id: u32,
    desktop: &'a SystemDesktop,
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        let (Some(server), Ok(runtime)) = (self.server.take(), Handle::try_current()) else {
            return;
        };
        let id = self.id;
        let close = async move {
            // It says no if the person was faster.
            let _ = server.close_notification(id).await;
        };
        let mut leaving = self.desktop.leaving.lock().unwrap();
        leaving.spawn_on(close, &runtime);
    }
}

/// In the person's browser. For the pages the roulette links to.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return tracing::warn!("not opened, because it is no https address");
    }
    let mut command = std::process::Command::new("xdg-open");
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Ctrl+C is for us, not for a browser that was started by it.
        .process_group(0);
    match tokio::process::Command::from(command).spawn() {
        // The runtime takes care of its end.
        Ok(child) => drop(child),
        Err(e) => tracing::warn!("xdg-open: {e}"),
    }
}

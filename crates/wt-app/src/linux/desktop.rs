//! Notifications and the browser.

use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use tokio::sync::{OnceCell, oneshot};
use tokio::task::JoinSet;
use tokio::time::timeout;
use wt_i18n::Texts;
use zbus::Variant;
use zbus::proxy::SignalStream;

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
    /// Each stays until its notification is gone, also when nobody waits for the answer any more.
    questions: Mutex<JoinSet<()>>,
}

#[derive(Clone)]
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

    /// Waits for what is still on its way out.
    pub async fn finish(&self) {
        let mut questions = std::mem::take(&mut *self.questions.lock().unwrap());
        let all_gone = async { while questions.join_next().await.is_some() {} };
        let rest = async { tokio::join!(all_gone, self.clipboard.finish()) };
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
        let (answer, answered) = oneshot::channel();
        let question = question(
            notifications.clone(),
            text.to_owned(),
            buttons.iter().map(|&button| button.to_owned()).collect(),
            answer,
        );
        self.questions.lock().unwrap().spawn(async {
            if let Err(e) = question.await {
                tracing::warn!("a question was not shown: {e}");
            }
        });
        answered.await.unwrap_or(Answer::Nobody)
    }

    async fn copy(&self, text: &str) -> bool {
        self.clipboard.copy(text).await
    }
}

/// Shows a question until it is answered or nobody waits for its answer any more, and takes it away. A task of its own,
/// because until the desktop has said which number the notification has, it can be seen but not taken away.
async fn question(
    notifications: Notifications,
    text: String,
    buttons: Vec<String>,
    mut to: oneshot::Sender<Answer>,
) -> zbus::Result<()> {
    let server = &notifications.server;
    // One stream for both signals, because pressing a button sends first the one and then the other.
    let mut signals = server.inner().receive_all_signals().await?;
    if to.is_closed() {
        return Ok(());
    }
    let buttons: Vec<&str> = buttons.iter().map(String::as_str).collect();
    let id = notifications.show(&text, &buttons).await?;
    let answer = tokio::select! {
        answer = answer_to(id, &mut signals) => answer,
        () = to.closed() => Ok(Answer::Nobody),
    };
    let is_gone = matches!(answer, Ok(Answer::Dismissed));
    let shown = answer.map(|answer| {
        let _ = to.send(answer);
    });
    if !is_gone {
        // It says no if the person was faster.
        let _ = server.close_notification(id).await;
    }
    shown
}

async fn answer_to(id: u32, signals: &mut SignalStream<'_>) -> zbus::Result<Answer> {
    while let Some(signal) = signals.next().await {
        let (header, body) = (signal.header(), signal.body());
        match header.member().map(|name| name.as_str()) {
            Some("ActionInvoked") => {
                let (about, key) = body.deserialize::<(u32, &str)>()?;
                if about == id
                    && let Ok(button) = key.parse()
                {
                    return Ok(Answer::Button(button));
                }
            }
            Some("NotificationClosed") => {
                let (about, _) = body.deserialize::<(u32, u32)>()?;
                if about == id {
                    return Ok(Answer::Dismissed);
                }
            }
            _ => {}
        }
    }
    Ok(Answer::Nobody)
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

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;

    use tokio::sync::watch;
    use zbus::{Connection, connection, interface};

    use super::*;

    /// Shows notifications to nobody.
    struct Server {
        shown: watch::Sender<Vec<u32>>,
        answers: watch::Receiver<bool>,
    }

    #[interface(name = "org.freedesktop.Notifications")]
    impl Server {
        fn get_capabilities(&self) -> Vec<String> {
            vec!["actions".to_owned()]
        }

        #[expect(clippy::too_many_arguments, reason = "the interface is like that")]
        async fn notify(
            &self,
            _app: String,
            _replaces: u32,
            _icon: String,
            _title: String,
            _text: String,
            _buttons: Vec<String>,
            _hints: HashMap<String, zbus::OwnedVariant>,
            _expires: i32,
        ) -> u32 {
            self.shown.send_modify(|all| all.push(1));
            self.answers.clone().wait_for(|&now| now).await.unwrap();
            1
        }

        fn close_notification(&self, id: u32) {
            self.shown.send_modify(|all| all.retain(|one| *one != id));
        }
    }

    /// With a question that can be seen. The connection is the server's.
    async fn asking(
        answers: watch::Receiver<bool>,
    ) -> (
        Arc<SystemDesktop>,
        tokio::task::JoinHandle<Answer>,
        watch::Receiver<Vec<u32>>,
        Connection,
    ) {
        let (sender, mut shown) = watch::channel(Vec::new());
        let server = Server {
            shown: sender,
            answers: answers.clone(),
        };
        let (ours, theirs) = UnixStream::pair().unwrap();
        let theirs = connection::Builder::unix_stream(theirs)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at("/org/freedesktop/Notifications", server)
            .build();
        let ours = connection::Builder::unix_stream(ours).p2p().build();
        let (ours, theirs) = tokio::try_join!(ours, theirs).unwrap();
        let server = NotificationsProxy::new(&ours).await.unwrap();
        let notifications = Notifications {
            server: server.clone(),
            has_buttons: true,
            has_markup: false,
        };
        let desktop = Arc::new(SystemDesktop {
            notifications: OnceCell::new_with(Some(Some(notifications))),
            ..SystemDesktop::default()
        });
        let question = tokio::spawn({
            let desktop = desktop.clone();
            async move { desktop.ask("Again?", &["Yes"]).await }
        });
        shown.wait_for(|all| !all.is_empty()).await.unwrap();
        if *answers.borrow() {
            // Comes after the number of the question, so that one is known by then.
            server.get_capabilities().await.unwrap();
            tokio::task::yield_now().await;
        }
        (desktop, question, shown, theirs)
    }

    /// `abort` does not wait, so the task still has the question when `finish` starts. There is only one thread here:
    /// it cannot be faster by chance.
    #[tokio::test]
    async fn waits_for_a_question_whose_task_is_still_ending() {
        let (_answer, answers) = watch::channel(true);
        let (desktop, question, shown, _server) = asking(answers).await;
        question.abort();
        desktop.finish().await;
        assert!(shown.borrow().is_empty());
    }

    #[tokio::test]
    async fn takes_away_a_question_that_gets_its_number_while_we_end() {
        let (answer, answers) = watch::channel(false);
        let (desktop, question, shown, _server) = asking(answers).await;
        question.abort();
        tokio::join!(desktop.finish(), async { answer.send_replace(true) });
        assert!(shown.borrow().is_empty());
    }

    #[tokio::test]
    async fn a_desktop_that_does_not_answer_does_not_keep_us() {
        let (_answer, answers) = watch::channel(false);
        let (desktop, question, _shown, _server) = asking(answers).await;
        question.abort();
        let soon = LAST_PATIENCE + Duration::from_secs(1);
        assert!(timeout(soon, desktop.finish()).await.is_ok());
    }
}

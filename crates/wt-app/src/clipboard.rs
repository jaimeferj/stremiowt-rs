use std::sync::Mutex;
use std::sync::mpsc as threads;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::timeout;

/// Nobody waits longer than this for something that should take no time.
const PATIENCE: Duration = Duration::from_secs(5);

/// Opened when something is copied for the first time.
#[derive(Default)]
pub struct Clipboard(Mutex<Option<Keeper>>);

/// On Linux what was copied is only there for as long as somebody can be asked for it, so one thread keeps it until the
/// end.
struct Keeper {
    requests: threads::Sender<(String, oneshot::Sender<bool>)>,
    /// Ends with the thread.
    ended: oneshot::Receiver<()>,
}

impl Clipboard {
    pub async fn copy(&self, text: &str) -> bool {
        let (done, is_done) = oneshot::channel();
        let sent = self
            .0
            .lock()
            .unwrap()
            .get_or_insert_with(Keeper::start)
            .requests
            .send((text.to_owned(), done))
            .is_ok();
        sent && matches!(timeout(PATIENCE, is_done).await, Ok(Ok(true)))
    }

    pub async fn finish(&self) {
        let keeper = self.0.lock().unwrap().take();
        if let Some(Keeper { requests, ended }) = keeper {
            drop(requests);
            let _ = ended.await;
        }
    }
}

impl Keeper {
    fn start() -> Keeper {
        let (requests, texts) = threads::channel::<(String, oneshot::Sender<bool>)>();
        let (end, ended) = oneshot::channel();
        std::thread::spawn(move || {
            let _end: oneshot::Sender<()> = end;
            let mut clipboard = None;
            for (text, done) in texts {
                let copied = match &mut clipboard {
                    Some(clipboard) => arboard::Clipboard::set_text(clipboard, text),
                    None => arboard::Clipboard::new()
                        .and_then(|new| clipboard.insert(new).set_text(text)),
                };
                if let Err(e) = &copied {
                    tracing::warn!("nothing was copied: {e}");
                    // Perhaps only the connection is gone.
                    clipboard = None;
                }
                let _ = done.send(copied.is_ok());
            }
        });
        Keeper { requests, ended }
    }
}

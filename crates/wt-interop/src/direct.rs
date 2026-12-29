//! The fake page as our own session gets it: `wt_ports::Page` and its events.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;
use wt_ports::{Page, PageError, PageEvent};
use wt_protocol::{Value, json};

use crate::page::FakePage;

pub struct DirectPage {
    page: Arc<FakePage>,
    attached: AtomicBool,
}

impl DirectPage {
    /// Attaches at once, and again whenever the page is back.
    pub fn start(page: Arc<FakePage>) -> (Arc<Self>, mpsc::UnboundedReceiver<PageEvent>) {
        let (events, received) = mpsc::unbounded_channel();
        let direct = Arc::new(Self {
            page,
            attached: AtomicBool::new(false),
        });
        let link = Arc::downgrade(&direct);
        let mut presence = direct.page.presence();
        tokio::spawn(async move {
            loop {
                let now = *presence.borrow_and_update();
                {
                    let Some(direct) = link.upgrade() else { return };
                    let was = direct.attached.swap(now.open, Ordering::SeqCst);
                    if was {
                        let _ = events.send(PageEvent::Detached { closed: !now.open });
                    }
                    if now.open {
                        direct.attach(&events);
                    }
                }
                if presence.changed().await.is_err() {
                    return;
                }
                // Finding the page again takes the real link a moment too.
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
        (direct, received)
    }

    fn attach(&self, events: &mpsc::UnboundedSender<PageEvent>) {
        self.page.script(|s| {
            s.install_plain("wt-interop");
            s.stays_close = true;
        });
        let _ = events.send(PageEvent::Attached);
        let events = events.clone();
        self.page.link(Box::new(move |text| {
            if let Ok(Some(msg)) = json::parse_msg(text) {
                let _ = events.send(PageEvent::Message(msg));
            }
        }));
    }
}

#[async_trait]
impl Page for DirectPage {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        if !self.attached.load(Ordering::SeqCst) || !self.page.presence().borrow().open {
            return Err(PageError::Detached);
        }
        // `said` is only between our program and our own script, which this page does not have. What is on record is compared
        // with what the original says to its page.
        let is_number = |end: &str| {
            end.strip_suffix("})")
                .is_some_and(|n| n.parse::<i64>().is_ok())
        };
        match js.rsplit_once(r#","said":"#) {
            Some((msg, end)) if is_number(end) => Ok(self.page.eval(&format!("{msg}}})")).into()),
            _ => Ok(self.page.eval(js).into()),
        }
    }
}

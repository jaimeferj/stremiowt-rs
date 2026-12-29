//! The pictures of a call, on Stremio's page. `cameras.js` shows them there, and says whether they can be seen.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use futures_util::stream::{FuturesUnordered, StreamExt as _};
use wt_ports::{Page, PageError};
use wt_protocol::{Msg, Value, json};

type Asked = Option<(i64, Result<Value, PageError>)>;

pub struct Pictures {
    page: Arc<dyn Page>,
    /// What the page has not answered yet. It hears them in this order: each is sent when it is polled first.
    underway: FuturesUnordered<BoxFuture<'static, Asked>>,
    is_used: bool,
    /// What went wrong last. It is logged once, not for each picture.
    wrong: Option<String>,
}

impl Pictures {
    pub fn new(page: Arc<dyn Page>) -> Self {
        Pictures {
            page,
            underway: FuturesUnordered::new(),
            is_used: false,
            wrong: None,
        }
    }

    /// A picture of the call, as our end of it says. Without one our camera is on, but we do not want to see ourselves.
    pub fn show(&mut self, msg: &Msg) {
        let (Some(&Value::Int(id)), Some(&Value::Int(of))) = (msg.get("id"), msg.get("of")) else {
            return;
        };
        let text = |key| json::write(&msg.str(key).unwrap_or_default().into());
        let what = match (msg.str("jpeg"), text("name"), text("jpeg")) {
            (None, ..) => "hidden()".to_owned(),
            (_, Ok(name), Ok(jpeg)) => format!("draw({of},{name},{jpeg})"),
            _ => return,
        };
        self.ask(Some(id), &what);
    }

    /// That one has no picture any more.
    pub fn hide(&mut self, msg: &Msg) {
        if let Some(Value::Int(of)) = msg.get("of") {
            self.ask(None, &format!("off({of})"));
        }
    }

    /// There is no call any more.
    pub fn end(&mut self) {
        self.underway = FuturesUnordered::new();
        if std::mem::take(&mut self.is_used) {
            let page = self.page.clone();
            // If this is lost, the page takes them away by itself when no more come.
            tokio::spawn(async move { page.eval(&on_page("off()")).await });
        }
    }

    fn ask(&mut self, id: Option<i64>, what: &str) {
        self.is_used = true;
        let (page, js) = (self.page.clone(), on_page(what));
        self.underway.push(Box::pin(async move {
            let answer = page.eval(&js).await;
            id.map(|id| (id, answer))
        }));
    }

    /// What our end of the call has to hear about the next picture: how wide it is shown, or 0 if it cannot be seen.
    pub async fn answer(&mut self) -> Msg {
        loop {
            match self.underway.next().await {
                Some(Some((id, answer))) => {
                    let width = self.width(answer);
                    let drawn = Msg::new().with("do", "drawn").with("id", id);
                    return drawn.with("width", width);
                }
                Some(None) => {}
                None => std::future::pending().await,
            }
        }
    }

    fn width(&mut self, answer: Result<Value, PageError>) -> i64 {
        let wrong = match answer {
            // Our end of the call would not understand another one, and wait for ever.
            Ok(Value::Int(width)) if u32::try_from(width).is_ok() => {
                self.wrong = None;
                return width;
            }
            Ok(_) => "no width".to_owned(),
            Err(e) => e.to_string(),
        };
        if self.wrong.as_ref() != Some(&wrong) {
            tracing::warn!("a picture of the call is not shown: {wrong}");
            self.wrong = Some(wrong);
        }
        0
    }
}

/// Also when the room is left with a call in it.
impl Drop for Pictures {
    fn drop(&mut self) {
        self.end();
    }
}

/// 0 on a page that is still loading.
fn on_page(what: &str) -> String {
    format!("window.__wt && window.__wt.cameras ? window.__wt.cameras.{what} : 0")
}

//! The fake page as our whole program finds it: Stremio's side of the link that `wt-stremio` has with its page.
//! The real one is `crates/wt-stremio/page/bridge.js`.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, interval};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

use crate::http::exchange;
use crate::log::Outcome;
use crate::page::FakePage;
use crate::script::{Answer, dec};

const ORIGIN: &str = "http://127.0.0.1:11470";

/// An expression that the program had the page evaluate.
pub struct Heard {
    pub at: Instant,
    pub js: String,
}

/// Dropping it closes the page.
pub struct NativePage {
    link: JoinHandle<()>,
}

impl Drop for NativePage {
    fn drop(&mut self) {
        self.link.abort();
    }
}

/// Where the page finds our script, from the `NODE_OPTIONS` that the program starts Stremio with.
pub fn script_address(node_options: &str) -> Option<String> {
    let hook = dec(node_options);
    let end = hook.find("/page.js")? + "/page.js".len();
    let start = hook[..end].rfind("http://127.0.0.1:")?;
    Some(hook[start..end].to_owned())
}

impl NativePage {
    /// Loads the script and connects. What the program then asks for is told to the receiver too.
    pub async fn open(
        page: Arc<FakePage>,
        script: &str,
    ) -> Outcome<(Self, mpsc::UnboundedReceiver<Heard>)> {
        let port_and_path = script.strip_prefix("http://127.0.0.1:");
        let (port, path) = port_and_path
            .and_then(|rest| rest.split_once('/'))
            .ok_or("not the address of a script")?;
        let get =
            format!("GET /{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {ORIGIN}\r\n\r\n");
        let port = port.parse().map_err(|e| format!("{port}: {e}"))?;
        let answer = exchange(port, get.as_bytes(), false).await;
        let answer = answer.map_err(|e| e.to_string())?;
        if !answer.starts_with("HTTP/1.1 200 ") {
            return Err("the program does not give its script".to_owned());
        }
        page.script(|s| {
            s.install_plain("native");
            s.stays_close = true;
        });

        let link = script
            .replace("http://", "ws://")
            .replace("page.js", "link");
        let mut request = link.into_client_request().map_err(|e| e.to_string())?;
        let headers = request.headers_mut();
        headers.insert("Origin", HeaderValue::from_static(ORIGIN));
        let socket = connect_async_with_config(request, None, true).await;
        let (socket, _) = socket.map_err(|e| e.to_string())?;
        let (tell, heard) = mpsc::unbounded_channel();
        let (queue, queued) = mpsc::unbounded_channel();
        page.link(Box::new({
            let queue = queue.clone();
            move |text| drop(queue.send(format!("send {text}")))
        }));
        let link = tokio::spawn(talk(socket, page, queue, queued, tell));
        Ok((Self { link }, heard))
    }
}

async fn talk(
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    page: Arc<FakePage>,
    queue: mpsc::UnboundedSender<String>,
    mut queued: mpsc::UnboundedReceiver<String>,
    tell: mpsc::UnboundedSender<Heard>,
) {
    let (mut out, mut orders) = socket.split();
    let mut second = interval(Duration::from_secs(1));
    let (mut clock, mut told) = (None, None);
    loop {
        tokio::select! {
            Some(text) = queued.recv() => {
                if out.send(Message::text(text)).await.is_err() {
                    return;
                }
            }
            order = orders.next() => {
                let at = Instant::now();
                let text = match order {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(_)) => continue,
                    _ => return,
                };
                // Loading again takes the page away as well, and whoever wants it back opens another.
                let Some(order) = text.strip_prefix("eval ") else { return };
                let Some((number, js)) = order.split_once(' ') else { return };
                let value = match page.eval(js) {
                    Answer::Undefined => "null".to_owned(),
                    Answer::Value(json) => json,
                };
                let _ = queue.send(format!("value {number} {value}"));
                let _ = tell.send(Heard { at, js: js.to_owned() });
            }
            _ = second.tick() => {
                let time = page.script(|s| (s.is_playing_something() && !s.paused()).then(|| s.time()));
                let plays = time.is_some() && clock.is_some() && time != clock;
                clock = time;
                if told != Some(plays) {
                    told = Some(plays);
                    let _ = queue.send(format!("playing {}", u8::from(plays)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_script_in_the_hook() {
        let options = "--max-old-space-size=9 --import=data:text/javascript,\
            const%20a%20%3D%20'http%3A%2F%2F127.0.0.1%3A41'%2C%20b%20%3D%20'http%3A%2F%2F127.0.0.1%3A42%2Fabc%2Fpage.js'%3B";
        let address = Some("http://127.0.0.1:42/abc/page.js".to_owned());
        assert_eq!(script_address(options), address);
        assert_eq!(script_address(""), None);
    }
}

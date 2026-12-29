//! The fake page as the original finds it: a DevTools server, with only the calls `StremioApp.Prepare` and `Cdp.cs` make.
//!
//! The original looks for it at 127.0.0.1:9333. Several people share one sandbox, so each gets a port of their own and
//! `interop/dotnet/session` sends 9333 there; the WebSocket's address comes from us, in `/json`.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use wt_protocol::{Msg, Value, json};

use crate::log::Outcome;
use crate::page::FakePage;
use crate::text::js;

pub struct DevTools {
    pub port: u16,
    server: JoinHandle<()>,
}

impl Drop for DevTools {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl DevTools {
    /// Port 0 takes a free one.
    pub async fn start(page: Arc<FakePage>, port: u16) -> Outcome<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await;
        let listener = listener.map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let server = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let _ = stream.set_nodelay(true);
                // Stremio closed: nobody listens. Hanging up is as near as a server that must keep its port gets.
                if page.presence().borrow().open {
                    tokio::spawn(answer(stream, page.clone(), port));
                }
            }
        });
        Ok(Self { port, server })
    }
}

async fn answer(mut stream: TcpStream, page: Arc<FakePage>, port: u16) {
    let mut head = [0; 2048];
    let Ok(n) = stream.peek(&mut head).await else {
        return;
    };
    if !head[..n].starts_with(b"GET /json") {
        return devtools(stream, page).await;
    }
    let _ = stream.read(&mut head).await;
    let url = page.script(|s| s.shell.url().to_owned() + s.location());
    // A page that is not Stremio's comes first, as with a browser's own pages.
    let body = format!(
        r#"[{{"type":"page","url":"devtools://devtools/bundled/inspector.html","webSocketDebuggerUrl":"ws://127.0.0.1:1/"}},{{"id":"1","title":"Stremio","type":"page","url":{},"webSocketDebuggerUrl":"ws://127.0.0.1:{port}/devtools/page/1"}}]"#,
        js(&url.into())
    );
    let answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes()).await;
}

async fn devtools(stream: TcpStream, page: Arc<FakePage>) {
    let Ok(socket) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    let (mut out, mut calls) = socket.split();
    // One queue for answers and events: what the script sends during a call arrives before the call's answer.
    let (queue, mut queued) = mpsc::unbounded_channel::<String>();
    let mut presence = page.presence();
    presence.mark_unchanged();
    loop {
        tokio::select! {
            _ = presence.changed() => break,
            text = queued.recv() => {
                let Some(text) = text else { break };
                if out.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
            call = calls.next() => match call {
                Some(Ok(Message::Text(text))) => {
                    let _ = queue.send(reply(&text, &page, &queue));
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }
}

fn reply(call: &str, page: &FakePage, queue: &mpsc::UnboundedSender<String>) -> String {
    let call = json::parse_msg(call).ok().flatten().unwrap_or_default();
    let id = call.get("id").cloned().unwrap_or(Value::Null);
    let none = Msg::new();
    let params = call.obj("params").unwrap_or(&none);
    let result = match call.str("method").unwrap_or_default() {
        "Runtime.evaluate" => {
            let js = params.str("expression").unwrap_or_default();
            format!(r#"{{"result":{}}}"#, page.remote_object(js))
        }
        "Runtime.addBinding" => {
            let queue = queue.clone();
            page.link(Box::new(move |text| {
                let params = Msg::new()
                    .with("name", "__wtSend")
                    .with("payload", text)
                    .with("executionContextId", 1);
                let event = Msg::new()
                    .with("method", "Runtime.bindingCalled")
                    .with("params", params);
                let _ = queue.send(js(&event.into()));
            }));
            "{}".to_owned()
        }
        "Page.addScriptToEvaluateOnNewDocument" => {
            page.evaluate_on_new_document(params.str("source").unwrap_or_default());
            r#"{"identifier":"1"}"#.to_owned()
        }
        "Page.reload" => {
            page.reload();
            "{}".to_owned()
        }
        "Runtime.enable"
        | "Page.enable"
        | "Emulation.setDefaultBackgroundColorOverride"
        | "Browser.close" => "{}".to_owned(),
        other => {
            page.script(|s| s.unknown.push(other.to_owned()));
            return format!(
                r#"{{"id":{},"error":{{"code":-32601,"message":"'{other}' wasn't found"}}}}"#,
                js(&id)
            );
        }
    };
    format!(r#"{{"id":{},"result":{result}}}"#, js(&id))
}

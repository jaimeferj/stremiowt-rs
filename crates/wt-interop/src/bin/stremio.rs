//! A stand-in for Stremio 5 for Windows, where only who may open it matters: `interop/windows/beside.sh`.
//!
//! As the real one it is there once per person, keeps a browser's profile next to itself, and opens the debugging port
//! that whoever starts it asks for. Its page agrees with everything and plays nothing. What happens to it is in `stremio.txt`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::future::pending;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use wt_interop::http::{self, Request};
use wt_protocol::{Msg, Value, json};

type Outcome<T> = Result<T, Box<dyn Error>>;

#[tokio::main]
async fn main() -> Outcome<()> {
    let exe = env::current_exe()?;
    let notes = exe.with_file_name("stremio.txt");
    let one = File::create(exe.with_file_name("stremio.one"))?;
    if one.try_lock().is_err() {
        return note(&notes, "is open already");
    }
    let mut profile = OsString::from(&exe);
    profile.push(".WebView2");
    let profile = PathBuf::from(profile).join("EBWebView");
    fs::create_dir_all(&profile)?;
    let _runs = as_long_as_it_runs(&profile.join("lockfile"))?;

    let arguments = env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    let wanted = arguments
        .split_whitespace()
        .find_map(|one| one.strip_prefix("--remote-debugging-port="));
    let Some(wanted) = wanted else {
        note(&notes, "opened without a port")?;
        return pending().await;
    };
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, wanted.parse()?)).await?;
    let port = server.local_addr()?.port();
    // The browser says which one it took, and nothing when it was told.
    if wanted == "0" {
        let found = format!("{port}\n/devtools/browser/1");
        fs::write(profile.join("DevToolsActivePort"), found)?;
    }
    note(&notes, &format!("opened with port {wanted}"))?;
    loop {
        let (stream, _) = server.accept().await?;
        let notes = notes.clone();
        tokio::spawn(async move { answer(stream, port, &notes).await });
    }
}

fn note(notes: &Path, what: &str) -> Outcome<()> {
    let mut notes = OpenOptions::new().create(true).append(true).open(notes)?;
    // In one piece: two of us can write at the same time.
    let line = format!("{} {what}\n", std::process::id());
    Ok(notes.write_all(line.as_bytes())?)
}

/// Windows takes the file away when we end, however that is.
fn as_long_as_it_runs(file: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        options.custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    options.open(file)
}

async fn answer(mut stream: TcpStream, port: u16, notes: &Path) -> Option<()> {
    let mut start = [0; 256];
    let n = stream.peek(&mut start).await.ok()?;
    let start = String::from_utf8_lossy(&start[..n]).into_owned();
    let path = start.split(' ').nth(1)?;
    if !path.starts_with("/devtools/") {
        Request::read(&mut stream).await?;
        let page = format!(
            r#"[{{"type":"page","title":"Stremio","url":"https://web.stremio.com/#/","webSocketDebuggerUrl":"ws://127.0.0.1:{port}/devtools/page/1"}}]"#
        );
        http::respond(&mut stream, "200 OK", &page).await;
        return Some(());
    }
    note(notes, &format!("somebody at {path}")).ok()?;
    let mut socket = accept_async(stream).await.ok()?;
    let mut version = String::new();
    while let Some(Ok(message)) = socket.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let call = json::parse_msg(text.as_str()).ok()??;
        for message in replies(&call, &mut version) {
            let message = json::write_msg(&message).ok()?;
            socket.send(Message::text(message)).await.ok()?;
        }
    }
    Some(())
}

/// What the page says to one call, for both programs.
fn replies(call: &Msg, version: &mut String) -> Vec<Msg> {
    let none = Msg::new();
    let params = call.obj("params").unwrap_or(&none);
    let mut event = None;
    let result = match call.str("method").unwrap_or_default() {
        "Target.setDiscoverTargets" => {
            let page = Msg::new().with("targetId", "1").with("type", "page");
            let params = Msg::new().with("targetInfo", page);
            event = Some(("Target.targetCreated", params));
            Msg::new()
        }
        "Target.attachToTarget" => Msg::new().with("sessionId", "1"),
        // Our script would say hello now. The original's is asked for its version instead.
        "Runtime.addBinding" if call.get("sessionId").is_some() => {
            let params = Msg::new()
                .with("name", params.str("name").unwrap_or_default())
                .with("payload", "hello")
                .with("executionContextId", 1);
            event = Some(("Runtime.bindingCalled", params));
            Msg::new()
        }
        "Runtime.evaluate" => {
            let code = params.str("expression").unwrap_or_default();
            if let Some((_, rest)) = code.split_once("VERSION = '") {
                *version = rest.split('\'').next().unwrap_or_default().to_owned();
            }
            let value = if code.ends_with("window.__wt.version") {
                Value::from(version.clone())
            } else if code.contains("needsReload") {
                false.into()
            } else if code.starts_with("location.origin") {
                true.into()
            } else {
                Value::Null
            };
            let value = Msg::new().with("type", "object").with("value", value);
            Msg::new().with("result", value)
        }
        _ => Msg::new(),
    };
    let id = call.get("id").cloned().unwrap_or(Value::Null);
    let mut replies = vec![Msg::new().with("id", id).with("result", result)];
    replies.extend(event.map(|(name, params)| {
        let mut event = Msg::new().with("method", name).with("params", params);
        if let Some(session) = call.get("sessionId") {
            event.set("sessionId", session.clone());
        }
        event
    }));
    replies
}

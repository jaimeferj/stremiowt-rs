//! In place of Stremio 5 in the recording of the program for Windows: its browser lets the program in, and never has a page.
//! It ends by itself once nobody is there any more.

use std::fs;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_tungstenite::accept_async;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let mut profile = std::env::current_exe().unwrap().into_os_string();
    profile.push(".WebView2");
    let profile = std::path::Path::new(&profile).join("EBWebView");
    fs::create_dir_all(&profile).unwrap();
    let port = listener.local_addr().unwrap().port();
    // As the browser says it.
    fs::write(
        profile.join("DevToolsActivePort"),
        format!("{port}\n/devtools/browser/fake"),
    )
    .unwrap();
    while let Ok(caller) = timeout(Duration::from_secs(10), listener.accept()).await {
        let (stream, _) = caller.unwrap();
        // The first caller only knocks.
        if let Ok(mut socket) = accept_async(stream).await {
            while let Some(Ok(_)) = socket.next().await {}
        }
    }
}

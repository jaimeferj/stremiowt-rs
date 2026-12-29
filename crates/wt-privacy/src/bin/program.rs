//! `stremiowt-rs` as `wt-app` ships it, for `tests/program.rs`. Only what Stremio's page says does not come from Stremio,
//! which cannot be there: each line on the standard input is a message of it.

#[cfg(any(target_os = "linux", windows))]
fn main() -> std::process::ExitCode {
    use tokio::io::{AsyncBufReadExt, BufReader, stdin};
    use tokio::sync::mpsc::unbounded_channel;
    use wt_app::{connect, ours_is_open, run};
    use wt_ports::PageEvent;
    use wt_protocol::json;

    assert!(
        wt_privacy::is_recorded(),
        "refusing: only for tests/program.rs, or it could talk to the program of whoever runs it"
    );
    let connect = async |texts| {
        let mut connected = connect(texts).await?;
        let (page, events) = unbounded_channel();
        let mut link = std::mem::replace(&mut connected.page_events, events);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdin()).lines();
            loop {
                tokio::select! {
                    Some(event) = link.recv() => {
                        let _ = page.send(event);
                    }
                    Ok(Some(line)) = lines.next_line() => {
                        let msg = json::parse_msg(&line).unwrap().unwrap();
                        // Nobody listens to a page that is not there.
                        let _ = page.send(PageEvent::Attached);
                        let _ = page.send(PageEvent::Message(msg));
                    }
                    else => break,
                }
            }
        });
        Ok(connected)
    };
    run(connect, ours_is_open, |_| {})
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {}

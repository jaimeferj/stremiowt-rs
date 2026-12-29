//! The whole program with a Stremio that is not real, for `tests/program`. It says in lines on its standard input what
//! happens there: `close`, `stuck`, or a message of the page.
//!
//! Its rooms are safe to open anywhere: `--lan` ones are on this computer only, and the others need a `cloudflared` in
//! the data folder, so nothing is downloaded.
//!
//! With `REAL_INTERNET=1` they go through a real tunnel and real meeting servers instead. That is for trying by hand
//! what `docs/DIRECT.md` says, with an `XDG_DATA_HOME` and an `XDG_RUNTIME_DIR` for each person.
//!
//! For `uninstall` on Linux, a file `stremio-is-open` in `$XDG_RUNTIME_DIR` is an open Stremio.

#[cfg(any(target_os = "linux", windows))]
#[path = "../tests/app/fake.rs"]
#[allow(dead_code)]
mod fake;

#[cfg(any(target_os = "linux", windows))]
fn main() -> std::process::ExitCode {
    use std::net::Ipv4Addr;
    use std::sync::Arc;

    use tokio::io::{AsyncBufReadExt, BufReader, stdin};
    use wt_app::{Connected, Options, run};
    use wt_invite::InviteError;

    use fake::FakeStremio;

    const ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 1);

    async fn listen(stremio: FakeStremio) {
        let mut lines = BufReader::new(stdin()).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            match line.as_str() {
                "close" => stremio.close(),
                "stuck" => {
                    stremio.change(|now| now.stuck = true);
                    println!("Stremio is stuck");
                }
                msg => stremio.says(msg),
            }
        }
    }

    fn adjust(options: &mut Options) {
        options.port = 0;
        options.catalog = "http://127.0.0.1:1".to_owned();
        options.open_url = Arc::new(|url| panic!("no browser here: {url}"));
        if std::env::var_os("REAL_INTERNET").is_some() {
            return;
        }
        // There are no servers for them here, and nobody outside may hear of this.
        options.direct = Arc::new(|_| None);
        options.lookup = "http://127.0.0.1:1/pkarr".to_owned();
        options.reach = |address| address.replace(&ADDRESS.to_string(), "127.0.0.1");
        options.open_room = Arc::new(|options, on_step| {
            Box::pin(async move {
                if options.lan {
                    return wt_invite::host_at(ADDRESS, 0).await;
                }
                let cloudflared = format!("cloudflared{}", std::env::consts::EXE_SUFFIX);
                if !options.data_dir.join(cloudflared).exists() {
                    return Err(InviteError::Tunnel("no cloudflared for this test".into()));
                }
                wt_invite::host_early(options, on_step).await
            })
        });
    }

    let connect = async |_| {
        let (stremio, events) = FakeStremio::new();
        tokio::spawn(listen(stremio.clone()));
        Ok(Connected {
            stremio: Arc::new(stremio),
            page_events: events,
            // Nobody listens there.
            streaming_server: "http://127.0.0.1:1".to_owned(),
        })
    };
    let ours_is_open = || match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) if cfg!(target_os = "linux") => std::path::Path::new(&dir)
            .join("stremio-is-open")
            .try_exists(),
        _ => Ok(false),
    };
    run(connect, ours_is_open, adjust)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {}

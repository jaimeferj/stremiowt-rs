//! `cloudflared`: downloaded once, run for one room, gone with it.

use std::error::Error;
use std::fs::{self, File, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use regex::Regex;
use reqwest::Client;
use tokio::sync::{oneshot, watch};
use tokio::time::{sleep, timeout};

use crate::{InviteError, Step, is_allowed};

// Keys of `wt-i18n`.
pub const STOPPED: &str = "cloudflared s'est arrêté";
pub const SILENT: &str = "le tunnel ne répond pas";

/// The original's values, except in tests.
pub struct Settings {
    pub download: Option<String>,
    /// From `util-linux`: starts a program that the kernel kills when we die.
    pub setpriv: &'static str,
    /// How long `cloudflared` has to say its address.
    pub address_within: Duration,
    /// How long [`Tunnel::open`] waits for the address to work.
    pub works_within: Duration,
    pub try_for: Duration,
    pub pause: Duration,
    /// Tried instead of the address.
    pub probe: Option<String>,
    pub on_step: Box<dyn Fn(Step) + Send + Sync>,
}

impl Default for Settings {
    fn default() -> Self {
        let build = match std::env::consts::ARCH {
            "x86_64" => Some("amd64"),
            "aarch64" => Some("arm64"),
            _ => None,
        };
        Self {
            download: build.map(|build| {
                format!("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-{build}")
            }),
            setpriv: "setpriv",
            address_within: Duration::from_secs(45),
            works_within: Duration::from_secs(30),
            try_for: Duration::from_secs(4),
            pause: Duration::from_secs(1),
            probe: None,
            on_step: Box::new(|_| {}),
        }
    }
}

/// An open tunnel. Dropping it closes it.
pub struct Tunnel {
    pub address: String,
    /// Becomes true once the address has answered. Usually it already is when the tunnel opens, but Cloudflare
    /// can need minutes before a new name exists: <https://github.com/cloudflare/cloudflared/issues/1835>.
    pub reachable: watch::Receiver<bool>,
    _process: Cloudflared,
}

impl Tunnel {
    pub async fn open(
        port: u16,
        data_dir: &Path,
        settings: &Settings,
    ) -> Result<Tunnel, InviteError> {
        Self::try_open(port, data_dir, settings)
            .await
            .map_err(|e| InviteError::Tunnel(explain(&*e)))
    }

    async fn try_open(
        port: u16,
        data_dir: &Path,
        settings: &Settings,
    ) -> Result<Tunnel, Box<dyn Error + Send + Sync>> {
        // Absolute, so that it is never looked for in `PATH`.
        let program = std::path::absolute(data_dir)?.join("cloudflared");
        if !program.exists() {
            let from = settings
                .download
                .as_ref()
                .ok_or("no cloudflared for this processor")?;
            download(from, &program, &settings.on_step).await?;
        }
        (settings.on_step)(Step::OpeningTunnel);
        let Started {
            process,
            mut address,
            ended,
        } = Cloudflared::start(program, port, settings.setpriv).await?;
        let address = match timeout(settings.address_within, &mut address).await {
            Ok(address) => address.map_err(|_| STOPPED)?,
            Err(_) => return Err(SILENT.into()),
        };
        let mut reachable = watch_address(&address, ended, settings)?;
        match timeout(settings.works_within, reachable.wait_for(|yes| *yes)).await {
            Ok(Ok(_)) => {}
            Ok(Err(_)) => return Err(STOPPED.into()),
            // As in the original: friends keep trying, and get in when it starts to work.
            Err(_) => tracing::warn!("the tunnel is open but its address does not answer yet"),
        }
        Ok(Tunnel {
            address,
            reachable,
            _process: process,
        })
    }
}

/// The message with its causes: on its own, "error sending request" helps nobody.
fn explain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(e) = cause {
        text = format!("{text}: {e}");
        cause = e.source();
    }
    text
}

async fn download(
    from: &str,
    program: &Path,
    on_step: impl Fn(Step),
) -> Result<(), Box<dyn Error + Send + Sync>> {
    tracing::info!("first room: downloading cloudflared (official Cloudflare tool, ~60 MB)");
    on_step(Step::Downloading(None));
    if let Some(dir) = program.parent() {
        fs::create_dir_all(dir)?;
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(30))
        .build()?;
    let mut answer = client.get(from).send().await?.error_for_status()?;
    // Only a complete download gets the real name.
    let part = program.with_extension("part");
    let mut file = File::create(&part)?;
    let size = answer.content_length().filter(|size| *size > 0);
    let (mut got, mut said) = (0, None);
    while let Some(chunk) = answer.chunk().await? {
        file.write_all(&chunk)?;
        got += chunk.len() as u64;
        let percent = size.map(|size| (got * 100 / size).min(100) as u8);
        if percent != said {
            said = percent;
            on_step(Step::Downloading(percent));
        }
    }
    file.set_permissions(Permissions::from_mode(0o700))?;
    file.sync_all()?;
    drop(file);
    fs::rename(part, program)?;
    Ok(())
}

/// Tries the address until it answers. The channel closes without a `true` if `cloudflared` ends before that.
fn watch_address(
    address: &str,
    ended: oneshot::Receiver<()>,
    settings: &Settings,
) -> reqwest::Result<watch::Receiver<bool>> {
    let client = Client::builder().timeout(settings.try_for).build()?;
    let probe = settings.probe.as_deref().unwrap_or(address).to_owned();
    let pause = settings.pause;
    let (answered, reachable) = watch::channel(false);
    tokio::spawn(async move {
        let answers = async {
            while !matches!(client.get(&probe).send().await, Ok(a) if a.status().is_success()) {
                sleep(pause).await;
            }
        };
        tokio::select! {
            () = answers => {
                tracing::info!("the address of the tunnel works");
                answered.send_replace(true);
            }
            _ = ended => {}
        }
    });
    Ok(reachable)
}

/// The process we started, and only that one. Dropping this kills it.
struct Cloudflared {
    child: Arc<Mutex<Child>>,
}

struct Started {
    process: Cloudflared,
    address: oneshot::Receiver<String>,
    /// Never gets a value: it closes when the process has ended.
    ended: oneshot::Receiver<()>,
}

impl Cloudflared {
    /// If this app is killed, the kernel kills `cloudflared`. It does so when the *thread* that started it ends,
    /// so that thread is one of our own, which stays to read what `cloudflared` says until it stops.
    async fn start(program: PathBuf, port: u16, setpriv: &'static str) -> io::Result<Started> {
        let (started, starting) = oneshot::channel();
        thread::Builder::new()
            .name("cloudflared".into())
            .spawn(move || {
                let (child, output) = match launch(&program, port, setpriv) {
                    Ok((child, output)) => (Arc::new(Mutex::new(child)), output),
                    Err(e) => {
                        let _ = started.send(Err(e));
                        return;
                    }
                };
                let (found, address) = oneshot::channel();
                let (_running, ended) = oneshot::channel();
                // If nobody waits for it any more, this drops it, which kills it.
                let _ = started.send(Ok(Started {
                    process: Cloudflared {
                        child: child.clone(),
                    },
                    address,
                    ended,
                }));
                listen(output, found);
                stop(&child);
                tracing::info!("cloudflared stopped");
            })?;
        starting
            .await
            .map_err(|_| io::Error::other("the cloudflared thread stopped"))?
    }
}

impl Drop for Cloudflared {
    fn drop(&mut self) {
        stop(&self.child);
    }
}

/// Does nothing to a process that was already waited for, so it never reaches another one with the same number.
fn stop(child: &Mutex<Child>) {
    let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
    if let Err(e) = child.kill().and_then(|()| child.wait()) {
        tracing::warn!("cannot stop cloudflared: {e}");
    }
}

fn launch(program: &Path, port: u16, setpriv: &str) -> io::Result<(Child, io::PipeReader)> {
    let guard = ["--pdeathsig", "KILL", "--"];
    let has_guard = Command::new(setpriv)
        .args(guard)
        .arg("true")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let mut command = if has_guard {
        let mut command = Command::new(setpriv);
        command.args(guard).arg(program);
        command
    } else {
        tracing::warn!("no setpriv here: cloudflared will go on running if this app is killed");
        Command::new(program)
    };
    let (output, input) = io::pipe()?;
    let child = command
        .args(["tunnel", "--no-autoupdate", "--url"])
        .arg(format!("http://localhost:{port}"))
        .stdin(Stdio::null())
        .stdout(input.try_clone()?)
        .stderr(input)
        .spawn()?;
    // `command` goes away here with our copies of `input`, so that `output` ends when the process does.
    Ok((child, output))
}

/// Reads until the end, even once the address is known: a full pipe would block `cloudflared`.
fn listen(output: impl Read, found: oneshot::Sender<String>) {
    let mut found = Some(found);
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    let mut last = String::new();
    while output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        if text.contains(" ERR ") || text.contains(" WRN ") {
            tracing::warn!("cloudflared: {text}");
        } else if text.contains("Registered tunnel connection") {
            tracing::info!("cloudflared: tunnel ready");
        }
        if let Some(address) = address_in(text)
            && let Some(found) = found.take()
        {
            let _ = found.send(address.to_owned());
        }
        if !text.is_empty() {
            last = text.to_owned();
        }
        line.clear();
    }
    // Why it could not open a tunnel is its last line, and that one has no `ERR`.
    if found.is_some() {
        tracing::warn!("cloudflared gave no address: {last}");
    }
}

/// `api.trycloudflare.com` is where `cloudflared` asks for a tunnel. It names it when that fails, and the
/// original then takes it for the address of the room.
fn address_in(line: &str) -> Option<&str> {
    static ADDRESS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"https://[a-z0-9-]+\.trycloudflare\.com").unwrap());
    ADDRESS
        .find_iter(line)
        .map(|found| found.as_str())
        .find(|address| *address != "https://api.trycloudflare.com" && is_allowed(address))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::testing::{
        self, ADDRESS, GOOD, Server, data_dir, is_running, pid, reply, settings, wait_until,
    };

    async fn working_site() -> Server {
        Server::start(|_| reply(200, "")).await
    }

    fn reason(result: Result<Tunnel, InviteError>) -> String {
        match result {
            Err(InviteError::Tunnel(reason)) => reason,
            Err(e) => panic!("{e:?}"),
            Ok(tunnel) => panic!("opened {}", tunnel.address),
        }
    }

    #[test]
    fn finds_the_address() {
        let line = "2026-01-01T00:00:00Z INF |  https://quiet-fake-name.trycloudflare.com   |";
        assert_eq!(address_in(line), Some(ADDRESS));
        for line in [
            "",
            "2026-01-01T00:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...",
            r#"failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": dial tcp: no such host"#,
            "https://developers.cloudflare.com/cloudflare-one/connections/connect-apps",
            "https://ab.trycloudflare.com",
        ] {
            assert_eq!(address_in(line), None, "{line}");
        }
    }

    #[tokio::test]
    async fn runs_until_it_is_dropped() {
        let (data, site) = (data_dir(GOOD), working_site().await);
        let tunnel = Tunnel::open(4321, data.path(), &settings(&site.url))
            .await
            .unwrap();
        assert_eq!(tunnel.address, ADDRESS);
        let args = fs::read_to_string(data.path().join("args")).unwrap();
        assert_eq!(args, "tunnel --no-autoupdate --url http://localhost:4321\n");
        let pid = pid(&data);
        assert!(is_running(pid));
        drop(tunnel);
        assert!(!is_running(pid));
    }

    #[tokio::test]
    async fn works_without_setpriv() {
        let (data, site) = (data_dir(GOOD), working_site().await);
        let settings = Settings {
            setpriv: "wt-no-such-setpriv",
            ..settings(&site.url)
        };
        let tunnel = Tunnel::open(4321, data.path(), &settings).await.unwrap();
        let pid = pid(&data);
        assert!(is_running(pid));
        drop(tunnel);
        assert!(!is_running(pid));
    }

    #[tokio::test]
    async fn reads_both_outputs_and_never_stops_reading() {
        let data = data_dir(&format!(
            "echo {ADDRESS}
             i=0; while [ $i -lt 4000 ]; do echo 'a line long enough to fill the pipe' >&2; i=$((i + 1)); done
             touch \"$here/done\"; exec sleep 30"
        ));
        let site = working_site().await;
        let _tunnel = Tunnel::open(1, data.path(), &settings(&site.url))
            .await
            .unwrap();
        wait_until("cloudflared is not blocked", || {
            data.path().join("done").exists()
        });
    }

    #[tokio::test]
    async fn says_when_cloudflared_stops() {
        let site = working_site().await;
        let failed = data_dir(
            r#"echo 'failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": no such host' >&2; exit 1"#,
        );
        let result = Tunnel::open(1, failed.path(), &settings(&site.url)).await;
        assert_eq!(reason(result), STOPPED);
        assert_eq!(site.requests().len(), 0);

        // After giving its address, before anyone could use it.
        let site = Server::start(|_| reply(530, "")).await;
        let settings = settings(&site.url);
        let short = data_dir(&format!("echo {ADDRESS}; sleep 0.2; exit 0"));
        let result = Tunnel::open(1, short.path(), &settings).await;
        assert_eq!(reason(result), STOPPED);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_on_a_silent_cloudflared_after_45_seconds() {
        let data = data_dir("exec sleep 30");
        let start = tokio::time::Instant::now();
        let settings = Settings {
            download: None,
            ..Settings::default()
        };
        let result = Tunnel::open(1, data.path(), &settings).await;
        assert_eq!(reason(result), SILENT);
        assert_eq!(start.elapsed().as_secs(), 45);
    }

    #[tokio::test]
    async fn waits_for_the_address_to_work() {
        let count = AtomicU32::new(0);
        let site = Server::start(move |_| {
            let ready = count.fetch_add(1, Ordering::Relaxed) >= 2;
            reply(if ready { 200 } else { 530 }, "")
        })
        .await;
        let data = data_dir(GOOD);
        let tunnel = Tunnel::open(1, data.path(), &settings(&site.url))
            .await
            .unwrap();
        assert!(*tunnel.reachable.borrow());
        assert_eq!(site.requests().len(), 3);
    }

    #[tokio::test]
    async fn opens_before_the_address_works_and_says_when_it_does() {
        let ready = Arc::new(AtomicBool::new(false));
        let site = Server::start({
            let ready = ready.clone();
            move |_| {
                let status = if ready.load(Ordering::Relaxed) {
                    200
                } else {
                    530
                };
                reply(status, "")
            }
        })
        .await;
        let settings = Settings {
            works_within: Duration::from_millis(50),
            ..settings(&site.url)
        };
        let data = data_dir(GOOD);
        let mut tunnel = Tunnel::open(1, data.path(), &settings).await.unwrap();
        assert_eq!(tunnel.address, ADDRESS);
        assert!(!*tunnel.reachable.borrow());
        ready.store(true, Ordering::Relaxed);
        tunnel.reachable.wait_for(|yes| *yes).await.unwrap();

        // Closed before it ever worked: nobody asks for it any more, and who still waits is told.
        ready.store(false, Ordering::Relaxed);
        let tunnel = Tunnel::open(1, data.path(), &settings).await.unwrap();
        let mut reachable = tunnel.reachable.clone();
        drop(tunnel);
        assert!(reachable.wait_for(|yes| *yes).await.is_err());
        // The site may still be reading the last request.
        sleep(Duration::from_millis(100)).await;
        let requests = site.requests().len();
        sleep(Duration::from_millis(100)).await;
        assert_eq!(site.requests().len(), requests);
    }

    #[tokio::test]
    async fn giving_up_on_the_room_stops_it() {
        let data = data_dir(GOOD);
        let site = Server::start(|_| None).await;
        let settings = settings(&site.url);
        let opening = Tunnel::open(1, data.path(), &settings);
        assert!(
            timeout(Duration::from_secs(1), opening).await.is_err(),
            "the site never answers"
        );
        assert!(!is_running(pid(&data)));
    }

    #[test]
    fn outlives_the_runtime_that_opened_it() {
        let data = data_dir(GOOD);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let tunnel = runtime.block_on(async {
            let site = working_site().await;
            let settings = settings(&site.url);
            tokio::spawn({
                let data = data.path().to_owned();
                async move { Tunnel::open(1, &data, &settings).await.unwrap() }
            })
            .await
            .unwrap()
        });
        drop(runtime);
        thread::sleep(Duration::from_millis(200));
        assert!(is_running(pid(&data)));
        drop(tunnel);
        assert!(!is_running(pid(&data)));
    }

    #[test]
    fn dies_with_the_app_even_when_that_is_killed() {
        let data = data_dir(GOOD);
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tunnel::tests::app_that_gets_killed"])
            .args(["--ignored", "--nocapture"])
            .env("WT_INVITE_TEST_DATA", data.path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        wait_until("the app has a tunnel", || data.path().join("open").exists());
        let pid = pid(&data);
        assert!(is_running(pid));
        app.kill().unwrap();
        app.wait().unwrap();
        wait_until("cloudflared is gone", || !is_running(pid));
    }

    #[tokio::test]
    #[ignore = "the app of dies_with_the_app_even_when_that_is_killed"]
    async fn app_that_gets_killed() {
        let Some(data) = std::env::var_os("WT_INVITE_TEST_DATA").map(PathBuf::from) else {
            return;
        };
        let site = working_site().await;
        let _tunnel = Tunnel::open(1, &data, &settings(&site.url)).await.unwrap();
        fs::write(data.join("open"), "").unwrap();
        sleep(Duration::from_secs(30)).await;
    }

    #[tokio::test]
    async fn downloads_cloudflared_once() {
        let site = Server::start(|_| reply(200, "#!/bin/sh\nexit 3\n")).await;
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("new/data/cloudflared");
        let steps = Mutex::new(Vec::new());
        download(&format!("{}/cloudflared", site.url), &program, |step| {
            steps.lock().unwrap().push(step);
        })
        .await
        .unwrap();
        assert_eq!(
            steps.into_inner().unwrap(),
            [Step::Downloading(None), Step::Downloading(Some(100))]
        );
        assert_eq!(fs::read(&program).unwrap(), b"#!/bin/sh\nexit 3\n");
        assert_eq!(
            fs::metadata(&program).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(fs::read_dir(program.parent().unwrap()).unwrap().count(), 1);

        // Already there: the fake one is run as it is.
        let data = data_dir(GOOD);
        let settings = Settings {
            download: Some(format!("{}/cloudflared", site.url)),
            ..settings(&site.url)
        };
        Tunnel::open(1, data.path(), &settings).await.unwrap();
        let paths: Vec<_> = site.requests().into_iter().map(|r| r.path).collect();
        assert_eq!(paths, ["/cloudflared", "/"]);
    }

    #[tokio::test]
    async fn a_failed_download_leaves_no_cloudflared() {
        let missing = Server::start(|_| reply(404, "Not Found")).await;
        let cut = Server::start(|_| {
            Some("HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n#!/bin/sh".into())
        })
        .await;
        for site in [&missing, &cut] {
            let dir = tempfile::tempdir().unwrap();
            let settings = Settings {
                download: Some(site.url.clone()),
                ..settings(&site.url)
            };
            let before = Instant::now();
            let reason = reason(Tunnel::open(1, dir.path(), &settings).await);
            assert!(!reason.is_empty() && reason != STOPPED && reason != SILENT);
            assert!(before.elapsed() < Duration::from_secs(10));
            assert!(!dir.path().join("cloudflared").exists());
        }
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            download: None,
            ..testing::settings("")
        };
        let reason = reason(Tunnel::open(1, dir.path(), &settings).await);
        assert_eq!(reason, "no cloudflared for this processor");
    }

    #[tokio::test]
    async fn a_cloudflared_that_cannot_run_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("cloudflared"), "not a program").unwrap();
        for setpriv in ["setpriv", "wt-no-such-setpriv"] {
            let settings = Settings {
                setpriv,
                ..settings("")
            };
            reason(Tunnel::open(1, dir.path(), &settings).await);
        }
    }
}

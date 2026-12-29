//! Our whole program, for people who each have a computer of their own: a home, a copy of the program, and a Stremio that is not
//! real. Start whatever uses this in `interop/home-network.sh`.

use std::fs;
use std::io::BufRead;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};
use wt_protocol::{Msg, json};

use crate::log::{Book, Outcome};
use crate::native::{Heard, NativePage, script_address};
use crate::page::FakePage;
use crate::script::{Shell, message_in};

/// How long anything may take. The computer may be busy, and nothing here is about speed.
pub const PATIENCE: Duration = Duration::from_secs(60);

pub const FILM: &str =
    "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/addon/meta/movie/tt0111161/tt0111161";

/// `info` finds the app and `run` stays until it is killed. It says when it was started, and with which options.
const FLATPAK: &str = r#"#!/bin/sh
case $1 in
  info) echo app/com.stremio.Stremio/x86_64/stable ;;
  run)
    printf '%s\n%s' $$ "$NODE_OPTIONS" > "$HOME/stremio.part"
    mv "$HOME/stremio.part" "$HOME/stremio"
    exec sleep infinity ;;
esac
"#;

pub struct Person {
    name: &'static str,
    dir: PathBuf,
    bus: String,
    book: Arc<Book>,
}

impl Person {
    pub fn new(
        name: &'static str,
        all: &Path,
        program: &Path,
        bus: &str,
        book: &Arc<Book>,
    ) -> Outcome<Person> {
        let dir = all.join(name);
        let person = Person {
            name,
            dir,
            bus: bus.to_owned(),
            book: book.clone(),
        };
        person
            .move_in(program)
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(person)
    }

    fn move_in(&self, program: &Path) -> std::io::Result<()> {
        for dir in ["home", "run", "bin"] {
            fs::create_dir_all(self.dir.join(dir))?;
        }
        // Each has a file of their own: the same one would be in memory once for all of them, and count for a fifth.
        fs::copy(program, self.program())?;
        let account = format!(
            "#!/bin/sh\necho '1:*:1:1:{} Example,,,:/:/bin/sh'\n",
            self.name
        );
        for (name, script) in [
            ("flatpak", FLATPAK),
            ("getent", &account),
            ("xdg-open", "#!/bin/sh\n"),
        ] {
            let file = self.dir.join("bin").join(name);
            fs::write(&file, script)?;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }

    fn program(&self) -> PathBuf {
        self.dir.join("bin/stremiowt-rs")
    }

    fn command(&self, args: &str) -> Command {
        let mut command = Command::new(self.program());
        command
            .args(args.split_whitespace())
            .env_clear()
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.dir.display()))
            .env("HOME", self.dir.join("home"))
            .env("XDG_RUNTIME_DIR", self.dir.join("run"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus)
            .env("USER", self.name)
            .env("LANG", "en_US.UTF-8")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    /// Tells the running program something, and gives its answer.
    pub async fn tells(&self, args: &str) -> Outcome<String> {
        // If the program is gone, `host` would become one that stays.
        let output = timeout(PATIENCE, self.command(args).output()).await;
        let output = output.map_err(|_| format!("{} {args}: no answer", self.name))?;
        let output = output.map_err(|e| e.to_string())?;
        if !output.status.success() {
            let why = String::from_utf8_lossy(&output.stderr);
            return Err(format!("{} {args}: {why}", self.name));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Waits until the running program says this about itself.
    pub async fn says(&self, what: &str, is_it: impl Fn(&Msg) -> bool) -> Outcome {
        let until = Instant::now() + PATIENCE;
        loop {
            let status = self.tells("status --json").await?;
            let msg = json::parse_msg(&status).ok().flatten();
            let msg = msg.ok_or(format!("{} gave no status: {status}", self.name))?;
            if is_it(&msg) {
                return Ok(());
            }
            if Instant::now() > until {
                return Err(format!("{} never said {what}: {status}", self.name));
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    /// Starts the program, and opens a page as soon as it asks for Stremio.
    pub async fn starts(&self, args: &str) -> Outcome<Running> {
        let sign = self.dir.join("home/stremio");
        let _ = fs::remove_file(&sign);
        let errors = fs::File::create(self.dir.join("errors.txt")).map_err(|e| e.to_string())?;
        let mut command = self.command(args);
        command.stdout(Stdio::piped()).stderr(errors);
        let began = Instant::now();
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().ok_or("no output")?;
        let (print, lines) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = print.send((Instant::now(), line));
            }
        });

        let started = async {
            loop {
                if let Ok(text) = fs::read_to_string(&sign) {
                    return text;
                }
                sleep(Duration::from_millis(1)).await;
            }
        };
        let started = timeout(PATIENCE, started).await;
        let started = started.map_err(|_| self.complains("never started Stremio"))?;
        let asked = began.elapsed();
        let (stremio, options) = started.split_once('\n').ok_or("no options")?;
        let stremio = stremio.parse().map_err(|e| format!("{stremio}: {e}"))?;
        let script = script_address(options).ok_or("no script in NODE_OPTIONS")?;
        let page = FakePage::new(&self.book, self.name, Shell::Five);
        let opened = timeout(PATIENCE, NativePage::open(page.clone(), &script)).await;
        let (front, heard) = opened.map_err(|_| self.complains("never let the page in"))??;
        Ok(Running {
            name: self.name,
            child,
            stremio: Pid::from_raw(stremio),
            page,
            front: Some(front),
            heard,
            lines,
            began,
            asked,
        })
    }

    fn complains(&self, what: &str) -> String {
        format!("{} {what}. {}", self.name, self.wrote())
    }

    /// What the program wrote for people who look for a fault.
    pub fn wrote(&self) -> String {
        let log = "home/.local/share/stremiowt-rs/stremiowt-rs.log";
        let files = ["errors.txt", log].map(|file| fs::read_to_string(self.dir.join(file)));
        let text = files.map(Result::unwrap_or_default).concat();
        format!("The program of {} wrote:\n{}", self.name, text.trim_end())
    }
}

/// The program of one person, with the page it has.
pub struct Running {
    name: &'static str,
    child: Child,
    stremio: Pid,
    pub page: Arc<FakePage>,
    front: Option<NativePage>,
    heard: mpsc::UnboundedReceiver<Heard>,
    lines: mpsc::UnboundedReceiver<(Instant, String)>,
    began: Instant,
    /// From the start until it asked for Stremio.
    pub asked: Duration,
}

impl Running {
    pub fn pid(&self) -> Outcome<i32> {
        let pid = self.child.id().and_then(|pid| pid.try_into().ok());
        pid.ok_or(format!("the program of {} ended", self.name))
    }

    /// From the start until the page was told what the panel shows.
    pub async fn panel(&mut self) -> Outcome<Duration> {
        let at = self.hears("a panel", |js| js.contains(".panel(")).await?;
        Ok(at - self.began)
    }

    /// From the start until it said the invite.
    pub async fn invite(&mut self) -> Outcome<Duration> {
        let line = async {
            while let Some((at, line)) = self.lines.recv().await {
                if line.contains("WT-") {
                    return Some(at);
                }
            }
            None
        };
        let at = timeout(PATIENCE, line).await.ok().flatten();
        let at = at.ok_or(format!("{} never got an invite", self.name))?;
        Ok(at - self.began)
    }

    /// When the page was told a `pause` or a `play` that somebody did at `since`.
    pub async fn is_told(&mut self, kind: &str, since: Instant) -> Outcome<Duration> {
        let is_it = |js: &str| {
            let msg = message_in(js).and_then(|text| json::parse_msg(text).ok().flatten());
            msg.is_some_and(|msg| msg.str("type") == Some(kind))
        };
        loop {
            let at = self.hears(kind, is_it).await?;
            if let Some(time) = at.checked_duration_since(since) {
                return Ok(time);
            }
        }
    }

    async fn hears(&mut self, what: &str, is_it: impl Fn(&str) -> bool) -> Outcome<Instant> {
        let heard = async {
            while let Some(Heard { at, js }) = self.heard.recv().await {
                if is_it(&js) {
                    return Some(at);
                }
            }
            None
        };
        let at = timeout(PATIENCE, heard).await.ok().flatten();
        at.ok_or(format!("the page of {} never heard {what}", self.name))
    }

    /// Ends the program as its user would, and then the Stremio that is not real.
    pub async fn ends(self) -> Outcome {
        kill(Pid::from_raw(self.pid()?), Signal::SIGTERM).map_err(|e| e.to_string())?;
        self.finishes().await
    }

    /// Its user closes Stremio. Without a room, the program has nothing left to do.
    pub async fn closes_stremio(mut self) -> Outcome {
        self.front.take();
        kill(self.stremio, Signal::SIGKILL).map_err(|e| e.to_string())?;
        self.finishes().await
    }

    async fn finishes(mut self) -> Outcome {
        let end = timeout(PATIENCE, self.child.wait()).await;
        let _ = kill(self.stremio, Signal::SIGKILL);
        let how = match end {
            Ok(Ok(status)) if status.success() => return Ok(()),
            Ok(Ok(status)) => format!("ended with {status}"),
            Ok(Err(e)) => format!("got lost: {e}"),
            Err(_) => format!("still runs after {PATIENCE:?}"),
        };
        Err(format!("the program of {} {how}", self.name))
    }
}

/// The program looks for its own address, and whatever it sends must not leave this machine.
pub fn only_made_up_network() -> Outcome {
    let devices = fs::read_to_string("/proc/net/dev").map_err(|e| e.to_string())?;
    let names = devices.lines().filter_map(|line| line.split_once(':'));
    let mut names: Vec<_> = names.map(|(name, _)| name.trim()).collect();
    names.sort_unstable();
    match names == ["home0", "lo"] {
        true => Ok(()),
        false => Err("start this in interop/home-network.sh, which takes the network away".into()),
    }
}

/// A session bus with nothing on it. The usual one also starts programs of the person when somebody asks for them.
pub struct Bus {
    daemon: std::process::Child,
    pub address: String,
}

impl Bus {
    pub fn start(dir: &Path) -> Outcome<Bus> {
        let config = dir.join("bus.conf");
        let text = format!(
            r#"<busconfig>
                <type>session</type>
                <listen>unix:path={}/bus</listen>
                <auth>EXTERNAL</auth>
                <policy context="default">
                    <allow send_destination="*"/>
                    <allow receive_sender="*"/>
                    <allow own="*"/>
                </policy>
            </busconfig>"#,
            dir.display()
        );
        fs::write(&config, text).map_err(|e| e.to_string())?;
        let mut daemon = std::process::Command::new("dbus-daemon")
            .args(["--nofork", "--print-address"])
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("dbus-daemon: {e}"))?;
        let mut address = String::new();
        let stdout = daemon.stdout.take().ok_or("no output")?;
        let read = std::io::BufReader::new(stdout).read_line(&mut address);
        read.map_err(|e| e.to_string())?;
        Ok(Bus {
            daemon,
            address: address.trim().to_owned(),
        })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

//! Somebody at a computer of their own: a home, the program, and a Stremio that is not real.

use std::fs;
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
use wt_interop::log::{Book, Outcome};
use wt_interop::native::{Heard, NativePage, script_address};
use wt_interop::page::FakePage;
use wt_interop::script::{Shell, message_in};
use wt_protocol::json;

const PATIENCE: Duration = Duration::from_secs(20);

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
}

impl Person {
    pub fn new(name: &'static str, all: &Path, program: &Path, bus: &str) -> Outcome<Person> {
        let dir = all.join(name);
        let person = Person {
            name,
            dir,
            bus: bus.to_owned(),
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
        let page = FakePage::new(&Arc::new(Book::new()), self.name, Shell::Five);
        let opened = timeout(PATIENCE, NativePage::open(page.clone(), &script)).await;
        let (front, heard) = opened.map_err(|_| self.complains("never let the page in"))??;
        Ok(Running {
            name: self.name,
            child,
            stremio: Pid::from_raw(stremio),
            page,
            _front: front,
            heard,
            lines,
            began,
            asked,
        })
    }

    fn complains(&self, what: &str) -> String {
        let errors = fs::read_to_string(self.dir.join("errors.txt")).unwrap_or_default();
        format!("{} {what}\n{errors}", self.name)
    }
}

/// The program of one person, with the page it has.
pub struct Running {
    name: &'static str,
    child: Child,
    stremio: Pid,
    pub page: Arc<FakePage>,
    _front: NativePage,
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
    pub async fn ends(mut self) -> Outcome {
        kill(Pid::from_raw(self.pid()?), Signal::SIGTERM).map_err(|e| e.to_string())?;
        let end = timeout(PATIENCE, self.child.wait()).await;
        let _ = kill(self.stremio, Signal::SIGKILL);
        match end {
            Ok(Ok(status)) if status.success() => Ok(()),
            end => Err(format!(
                "the program of {} did not end well: {end:?}",
                self.name
            )),
        }
    }
}

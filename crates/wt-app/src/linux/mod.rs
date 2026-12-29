//! What is particular to Linux: where things are, one copy at a time, the terminal, the tray and the desktop.

mod desktop;
mod flathub;
mod installing;
mod log;
mod paths;
mod socket;
mod terminal;
mod tray;

use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::UnixStream;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use wt_i18n::Texts;
use wt_ports::PageEvent;
use wt_protocol::{Msg, PROTOCOL_VERSION, json};

use crate::app::{App, Options, Remote};
use crate::command::{Command, HELP, Talk, Typed};
use crate::desktop::Desktop;
use crate::settings::Settings;
use crate::stremio::Stremio;
use desktop::LinuxDesktop;
pub use flathub::connect;
use paths::Places;
use socket::{Door, Role};
use terminal::{Reader, complain, say};

/// StremioWT uses the same one, and people may have opened it in their router or firewall.
const PORT: u16 = 8787;

/// Stremio and what its page says.
pub struct Connected {
    pub stremio: Arc<dyn Stremio>,
    pub page_events: UnboundedReceiver<PageEvent>,
    /// For [`Options::streaming_server`]: the one of this Stremio and of no other.
    pub streaming_server: String,
}

/// It, or why it cannot be had.
pub type Connection = Result<Connected, String>;

/// The whole program, from its arguments to its exit code: 0 if it worked, 1 if not, 2 if it was not understood.
/// `connect` gives the Stremio, `ours_is_open` tells whether there is still one from before (`wt_stremio` has both), and
/// `adjust` changes the options, for tests.
pub fn run(
    connect: impl AsyncFnOnce(Texts) -> Connection,
    ours_is_open: fn() -> io::Result<bool>,
    adjust: fn(&mut Options),
) -> ExitCode {
    let args: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let typed = match Command::parse(&args) {
        Ok(typed) => typed,
        Err(why) => {
            complain(&format!("{why}\nSee stremiowt-rs --help"));
            return ExitCode::from(2);
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(e) => {
            complain(&e.to_string());
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(async {
        let done = match typed {
            Typed::Command(command) => {
                let start = Start {
                    reader: Reader::of(&command),
                    desktop: Arc::default(),
                    command,
                    args,
                };
                return start.run(connect, adjust).await;
            }
            Typed::Install => installing::install().await,
            Typed::Uninstall { yes, everything } => {
                installing::uninstall(ours_is_open, yes, everything).await
            }
            Typed::Help => {
                say(HELP.trim_end());
                Ok(())
            }
            Typed::Version => {
                say(&format!(
                    "stremiowt-rs {} (StremioWT {PROTOCOL_VERSION})",
                    env!("CARGO_PKG_VERSION")
                ));
                Ok(())
            }
        };
        done.map_err(|why| complain(&why))
    });
    // Nothing that still hangs somewhere may keep us.
    runtime.shutdown_background();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(()) => ExitCode::FAILURE,
    }
}

struct Start {
    command: Command,
    args: Vec<String>,
    reader: Reader,
    desktop: Arc<LinuxDesktop>,
}

impl Start {
    async fn run(
        self,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), ()> {
        let result = self.take_a_role(connect, adjust).await;
        if let Err(why) = &result
            && !why.is_empty()
        {
            self.tell(why).await;
        }
        self.desktop.finish().await;
        result.map_err(drop)
    }

    /// To whoever started this, wherever they are looking.
    async fn tell(&self, text: &str) {
        match self.reader {
            Reader::Terminal => complain(text),
            Reader::Desktop => self.desktop.notify(text).await,
        }
    }

    /// The error is what is left to say about it, if anything.
    async fn take_a_role(
        &self,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), String> {
        let places = Places::of_the_user()?;
        let role = socket::role(&places, self.command.starts_the_program()).await;
        match role.map_err(|e| e.to_string())? {
            Role::Program(door) => self.be_the_program(places, door, connect, adjust).await,
            Role::Client(stream) => self.be_a_client(stream, &texts(&places)).await,
            Role::Nothing(_) if self.command == Command::Status { json: true } => {
                let answer = Msg::new().with("running", false);
                say(&json::write_msg(&answer).map_err(|e| e.to_string())?);
                Err(String::new())
            }
            Role::Nothing(_) => Err(texts(&places).t("stremiowt-rs n'est pas lancé.")),
        }
    }

    async fn be_a_client(&self, stream: UnixStream, texts: &Texts) -> Result<(), String> {
        let mut last = String::new();
        let answer = socket::hand_over(stream, &self.args, |text| {
            self.reader.say(text);
            text.clone_into(&mut last);
        })
        .await;
        match answer {
            Some(Ok(())) => {
                // A second click on the icon. The other commands show in the panel what they did.
                if self.reader == Reader::Desktop && self.command == Command::Open {
                    self.desktop.notify(&last).await;
                }
                Ok(())
            }
            Some(Err(why)) => Err(why),
            None if self.command == Command::Quit => Ok(()),
            None => Err(texts.t("stremiowt-rs s'est arrêté.")),
        }
    }

    async fn be_the_program(
        &self,
        places: Places,
        door: Door,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), String> {
        (places.make_data_dir()).map_err(|e| format!("{}: {e}", places.data.display()))?;
        if let Err(e) = log::start(&places.data.join("stremiowt-rs.log")) {
            // The evening can go on without one.
            complain(&format!("no log: {e}"));
        }
        tracing::info!("stremiowt-rs {}", env!("CARGO_PKG_VERSION"));
        let settings = Settings::load(&places.data.join("settings.json"));
        let texts = Texts::for_user(settings.language());
        let Connected {
            stremio,
            page_events,
            streaming_server,
        } = connect(texts.clone()).await?;
        let mut options = Options {
            settings,
            texts: texts.clone(),
            user_name: paths::user_name().await,
            data_dir: places.data,
            port: PORT,
            streaming_server,
            catalog: wt_roulette::CATALOG.to_owned(),
            open_url: Arc::new(desktop::open_url),
            open_room: Arc::new(|options, on_step| {
                Box::pin(wt_invite::host_early(options, on_step))
            }),
            direct: Arc::new(Settings::direct),
            reach: str::to_owned,
            call_program: crate::call::beside_us(),
            patience: Duration::from_secs(20),
        };
        adjust(&mut options);

        let (home, lines) = Talk::home();
        let print = tokio::spawn(terminal::print(lines, self.reader));
        let (app, remote) = App::new(options, stremio, page_events, self.desktop.clone(), home);
        end_on_signals(remote.clone()).map_err(|e| e.to_string())?;
        let tray = tokio::spawn(tray::show(texts, remote.clone()));
        let server = door.serve(remote);

        let result = app.run(self.command.clone()).await;

        tracing::info!("over: {result:?}");
        // Whoever starts the program from here on waits until the lock is free, at the end of this function.
        let _lock = server.close().await;
        let _ = timeout(Duration::from_secs(1), async { tokio::join!(tray, print) }).await;
        result
    }
}

/// For a command that is not the program itself: that one says what is wrong with the folder.
fn texts(places: &Places) -> Texts {
    let settings =
        (places.is_ours().ok()).map(|()| Settings::load(&places.data.join("settings.json")));
    Texts::for_user(settings.as_ref().and_then(Settings::language))
}

/// Ctrl+C, the end of the session, and a terminal that is closed end the program in order. A second one does not wait
/// for that. `cloudflared` ends with us in any case.
fn end_on_signals(remote: Remote) -> std::io::Result<()> {
    let mut signals = [
        signal(SignalKind::interrupt())?,
        signal(SignalKind::terminate())?,
        signal(SignalKind::hangup())?,
    ];
    tokio::spawn(async move {
        for is_first in [true, false] {
            let [int, term, hup] = &mut signals;
            tokio::select! {
                _ = int.recv() => {}
                _ = term.recv() => {}
                _ = hup.recv() => {}
            }
            if is_first {
                remote.tell(Command::Quit);
            }
        }
        std::process::exit(130);
    });
    Ok(())
}

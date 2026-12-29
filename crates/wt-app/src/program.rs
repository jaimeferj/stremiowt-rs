//! The program around the [`App`]: its arguments, which copy of it answers them, and how it ends.

use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, sleep, timeout};
use wt_i18n::Texts;
use wt_ports::PageEvent;
use wt_protocol::{Msg, PROTOCOL_VERSION, json};

use crate::app::{App, Options, Remote};
use crate::command::{Command, Talk, Typed, help};
use crate::only_one::{self, Door, Role, Stream};
use crate::settings::Settings;
use crate::stremio::Stremio;
use crate::system::{self, Places, Signals, SystemDesktop};
use crate::terminal::{self, Reader, complain, say};
use crate::{installing, log, name};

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
/// `connect` gives the Stremio, `ours_is_open` tells whether there is still one from before, and `adjust` changes the
/// options, for tests.
pub fn run(
    connect: impl AsyncFnOnce(Texts) -> Connection,
    ours_is_open: fn() -> io::Result<bool>,
    adjust: fn(&mut Options),
) -> ExitCode {
    let mut args: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // First of all: on Windows it is also what makes the black window go.
    let is_read = system::is_read(&mut args);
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
    let desktop: Arc<SystemDesktop> = Arc::default();
    let result = runtime.block_on(async {
        let done = match typed {
            Typed::Command(command) => {
                let start = Start {
                    reader: Reader::of(&command, is_read),
                    desktop,
                    command,
                    args,
                };
                return start.run(connect, adjust).await;
            }
            Typed::Logs => Places::data_dir().map(|data| {
                let [current, previous] = log::paths(&data);
                say(&format!("Current:  {}", current.display()));
                say(&format!("Previous: {}", previous.display()));
            }),
            Typed::Install => installing::install().await,
            Typed::Uninstall { yes, everything } => {
                installing::uninstall(ours_is_open, yes, everything, is_read).await
            }
            Typed::Help => {
                say(&help(crate::call::beside_us().is_ok()));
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
        if let Err(why) = &done {
            complain(why);
            if !is_read {
                desktop.tell(why).await;
            }
        }
        done.map_err(drop)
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
    desktop: Arc<SystemDesktop>,
}

impl Start {
    async fn run(
        self,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), ()> {
        let result = match Places::of_the_user() {
            Ok(places) => self.take_a_role(places, connect, adjust).await,
            Err(why) => Err(why),
        };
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
            Reader::Desktop => self.desktop.tell(text).await,
        }
    }

    /// The error is what is left to say about it, if anything.
    async fn take_a_role(
        &self,
        places: Places,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), String> {
        let starts_the_program = self.command.starts_the_program();
        let begin = Instant::now();
        loop {
            let role = only_one::role(&places, starts_the_program).await;
            match role.map_err(|e| e.to_string())? {
                Role::Program(door) => {
                    return self.be_the_program(places, door, connect, adjust).await;
                }
                Role::Client(stream) => {
                    let texts = texts(&places);
                    if let Some(result) = self.be_a_client(stream, &texts, begin).await {
                        return result;
                    }
                }
                Role::Nothing(_) if self.command == Command::Status { json: true } => {
                    let answer = Msg::new().with("running", false);
                    say(&json::write_msg(&answer).map_err(|e| e.to_string())?);
                    return Err(String::new());
                }
                Role::Nothing(_) => {
                    return Err(texts(&places).t("stremiowt-rs n'est pas lancé."));
                }
            }
            sleep(only_one::AGAIN).await;
        }
    }

    /// `None`: the program was ending and did nothing with the command. Soon this one can take its place. Only
    /// in the first seconds since `begin` (`WITHIN`): then it asks again, and what `role` waits comes on top.
    async fn be_a_client(
        &self,
        stream: impl Stream,
        texts: &Texts,
        begin: Instant,
    ) -> Option<Result<(), String>> {
        let mut last = String::new();
        let answer = only_one::hand_over(stream, &self.args, |text| {
            self.reader.say(text);
            text.clone_into(&mut last);
        })
        .await;
        Some(match answer {
            Some(Ok(())) => {
                // A second click on the icon. The other commands show in the panel what they did.
                if self.reader == Reader::Desktop && self.command == Command::Open {
                    self.desktop.tell(&last).await;
                }
                Ok(())
            }
            Some(Err(why)) => Err(why),
            None if self.command == Command::Quit => Ok(()),
            None if self.command.starts_the_program()
                && last.is_empty()
                && begin.elapsed() < only_one::WITHIN =>
            {
                return None;
            }
            None => Err(texts.t("stremiowt-rs s'est arrêté.")),
        })
    }

    async fn be_the_program(
        &self,
        places: Places,
        door: Door,
        connect: impl AsyncFnOnce(Texts) -> Connection,
        adjust: fn(&mut Options),
    ) -> Result<(), String> {
        (places.make_data_dir()).map_err(|e| format!("{}: {e}", places.data.display()))?;
        if let Err(e) = log::start(&places.data) {
            // The evening can go on without one.
            complain(&format!("no log: {e}"));
        }
        tracing::info!(
            protocol = %PROTOCOL_VERSION,
            os = %env::consts::OS,
            arch = %env::consts::ARCH,
            "stremiowt-rs {}", env!("CARGO_PKG_VERSION")
        );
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
            user_name: name::of_the_user().await,
            data_dir: places.data,
            port: PORT,
            streaming_server,
            catalog: wt_roulette::CATALOG.to_owned(),
            open_url: Arc::new(system::open_url),
            open_room: Arc::new(|options, on_step| {
                Box::pin(wt_invite::host_early(options, on_step))
            }),
            direct: Arc::new(Settings::direct),
            lookup: wt_invite::lookup::LOOKUP.to_owned(),
            reach: str::to_owned,
            call_program: crate::call::beside_us(),
            patience: Duration::from_secs(20),
        };
        adjust(&mut options);

        let (home, lines) = Talk::home();
        let print = tokio::spawn(terminal::print(lines, self.reader));
        let (app, remote) = App::new(options, stremio, page_events, self.desktop.clone(), home);
        end_on_signals(remote.clone()).map_err(|e| e.to_string())?;
        let tray = tokio::spawn(self.desktop.clone().show_icon(texts, remote.clone()));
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
fn end_on_signals(remote: Remote) -> io::Result<()> {
    let mut signals = Signals::new()?;
    tokio::spawn(async move {
        signals.next().await;
        remote.tell(Command::Quit);
        signals.next().await;
        std::process::exit(130);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn start(command: &str) -> Start {
        let args: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        let Ok(Typed::Command(command)) = Command::parse(&args) else {
            panic!("{args:?}");
        };
        Start {
            command,
            args,
            reader: Reader::Terminal,
            desktop: Arc::default(),
        }
    }

    async fn types(
        places: Places,
        command: &str,
        connect: impl AsyncFnOnce(Texts) -> Connection,
    ) -> Result<(), String> {
        start(command).take_a_role(places, connect, |_| {}).await
    }

    async fn old(places: &Places) -> Door {
        places.make_lock_dir().unwrap();
        match only_one::role(places, true).await.unwrap() {
            Role::Program(door) => door,
            _ => panic!("somebody is there"),
        }
    }

    /// `quit` has its answer a moment before the door closes. Who quits and starts it again at once can come in between.
    #[tokio::test]
    async fn who_meets_one_that_is_ending_takes_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = old(&Places::in_folder(dir.path())).await;
        let is_taken = Cell::new(false);
        let opens = || {
            types(Places::in_folder(dir.path()), "", async |_| {
                assert!(!is_taken.replace(true), "two programs at once");
                sleep(Duration::from_millis(100)).await;
                is_taken.set(false);
                Err("this is the program".to_owned())
            })
        };
        let ends = async {
            old.hangs_up().await;
            old.hangs_up().await;
            drop(old);
        };
        let (one, other, ()) = tokio::join!(opens(), opens(), ends);
        assert_eq!(one.unwrap_err(), "this is the program");
        assert_eq!(other.unwrap_err(), "this is the program");
    }

    #[tokio::test]
    async fn the_other_commands_say_that_it_has_ended() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::in_folder(dir.path());
        let ended = texts(&places).t("stremiowt-rs s'est arrêté.");
        let mut old = old(&places).await;
        let asks = types(places, "status", async |_| unreachable!());
        let (answer, ()) = tokio::join!(asks, old.hangs_up());
        assert_eq!(answer.unwrap_err(), ended);
    }

    /// The time is what it is when it hung up, and not when we asked.
    #[tokio::test]
    async fn who_waited_long_for_nothing_does_not_ask_again() {
        let texts = Texts::new("en");
        let almost_all = only_one::WITHIN - Duration::from_millis(50);
        for (waited, asks_again) in [(Duration::ZERO, true), (almost_all, false)] {
            let (ours, theirs) = tokio::io::duplex(1024);
            let start = start("");
            let begin = Instant::now() - waited;
            let hangs_up = async {
                sleep(Duration::from_millis(100)).await;
                drop(theirs);
            };
            let (result, ()) = tokio::join!(start.be_a_client(ours, &texts, begin), hangs_up);
            assert_eq!(result.is_none(), asks_again, "{result:?}");
        }
    }
}

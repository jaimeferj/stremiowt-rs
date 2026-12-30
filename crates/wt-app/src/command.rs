//! What the program can be asked to do, wherever it comes from, and the way back for the answer.

use tokio::sync::mpsc;

use crate::call::LOUDEST;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Start, or open Stremio again.
    Open,
    Host {
        name: Option<String>,
        lan: bool,
    },
    Join {
        /// The invite is somewhere in it.
        text: String,
        name: Option<String>,
    },
    /// A link that was clicked, whoever made it. Asks before anything else happens.
    Link(String),
    /// "No" to that.
    Dismiss,
    /// "Host controls".
    Controls(bool),
    /// Whether we are in the room's call.
    Call(bool),
    /// Whether the others in the call can hear us.
    Mic(bool),
    Microphones,
    /// No name means the system default.
    UseMic(Option<String>),
    /// Whether they can see us.
    Camera(bool),
    /// Show the other pictures again.
    Cameras,
    /// Whether we see ourselves. Never turns the camera on.
    Preview(bool),
    /// How loud we hear somebody in the call, in percent.
    Volume {
        who: String,
        volume: u8,
    },
    /// Only in the panel: download Cisco's codec for the cameras, or do without it.
    Codec(bool),
    /// Asks someone to be the host instead of us, or takes the question back.
    PassHost(Option<String>),
    /// Yes or no, when we are asked.
    AnswerHost(bool),
    Status {
        json: bool,
    },
    Leave,
    Quit,
    /// Only in the tray's menu, like the next two.
    CopyInvite,
    /// No direct connections, from the next room on.
    AlwaysTunnel(bool),
    /// Whether the room waits for someone who is loading.
    WaitFor {
        who: String,
        on: bool,
    },
}

const ABOUT_CALLS: &str = "\
stremiowt-rs call on|off               join or leave the room's voice call; microphone and camera start off
stremiowt-rs mic on|off                whether the others in the call hear you
stremiowt-rs mic list                  list the microphones in a call; * marks your choice
stremiowt-rs mic use [name]            choose one for this and future calls; no name: system default
stremiowt-rs volume <0-100> <name>     how loud you hear somebody in the call; only you, and 100 is as they come
stremiowt-rs camera on|off|show        whether they see you; show: bring the other pictures back
stremiowt-rs camera preview on|off     whether you see yourself
";

/// `40 Ana` or `40% Ana`.
fn read_volume(words: &[&str]) -> Option<Command> {
    let (percent, name) = words.split_first().filter(|(_, name)| !name.is_empty())?;
    let volume = percent.strip_suffix('%').unwrap_or(percent).parse().ok()?;
    (volume <= LOUDEST).then(|| Command::Volume {
        who: name.join(" "),
        volume,
    })
}

/// Speaks of calls only where they can be made, like the panel and the menu.
pub fn help(has_calls: bool) -> String {
    let calls = if has_calls { ABOUT_CALLS } else { "" };
    format!(
        "\
Watch together with the Stremio app: rooms that work with StremioWT.

stremiowt-rs                           start; if it is already running, open Stremio again
stremiowt-rs host [--name N] [--lan]   open a room (--lan: for the local network, without a tunnel)
stremiowt-rs join <invite> [--name N]  join a room: a short code, or a text with a link or a long code in it
stremiowt-rs controls on|off           \"Host controls\": only the host can play, pause and seek
{calls}stremiowt-rs pass [name]               ask someone to be the host; without a name, take the question back
stremiowt-rs accept|decline            the answer, when you are asked
stremiowt-rs status [--json]           the room, who is in it, the invite
stremiowt-rs leave                     leave the room, or give up opening it
stremiowt-rs quit                      end the program; Stremio stays open

The first one stays in the foreground, and the others talk to it. All of it is also in the panel inside Stremio.

stremiowt-rs logs                      show the paths of this run's log and the previous one
stremiowt-rs install                   put this program in your home and in the menu, also over an older version
stremiowt-rs uninstall [--yes] [--everything]
                                       show what would go, ask, and take it away (--yes: without asking;
                                       --everything: settings and kept films too, not on Windows)"
    )
}

/// What was typed in the terminal.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Command(Command),
    Logs,
    Install,
    Uninstall {
        /// Without asking.
        yes: bool,
        /// Also what the person made.
        everything: bool,
    },
    Help,
    Version,
}

impl Command {
    /// The arguments, without the program's name. The error is for the terminal, in English like the help.
    pub fn parse(args: &[String]) -> Result<Typed, String> {
        let mut words = Vec::new();
        let (mut name, mut lan, mut json) = (None, false, false);
        let (mut yes, mut everything) = (false, false);
        let mut args = args.iter().map(String::as_str);
        while let Some(arg) = args.next() {
            match arg {
                "-h" | "--help" => return Ok(Typed::Help),
                "-V" | "--version" => return Ok(Typed::Version),
                "--lan" => lan = true,
                "--json" => json = true,
                "--yes" => yes = true,
                "--everything" => everything = true,
                "--name" => name = Some(args.next().ok_or("--name needs a name")?.to_owned()),
                _ => match arg.strip_prefix("--name=") {
                    Some(given) => name = Some(given.to_owned()),
                    None if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
                    None => words.push(arg),
                },
            }
        }
        let typed = match words.as_slice() {
            [] => Typed::Command(Command::Open),
            ["help"] => return Ok(Typed::Help),
            ["logs"] => Typed::Logs,
            ["install"] => Typed::Install,
            ["uninstall"] => Typed::Uninstall {
                yes: std::mem::take(&mut yes),
                everything: std::mem::take(&mut everything),
            },
            ["host"] => Typed::Command(Command::Host {
                name: name.take(),
                lan: std::mem::take(&mut lan),
            }),
            // Nothing goes with it: a link must not be able to bring options.
            [link] if is_link(link) => Typed::Command(Command::Link((*link).to_owned())),
            ["join"] => return Err("join needs an invite".to_owned()),
            ["join", text @ ..] => Typed::Command(Command::Join {
                text: text.join(" "),
                name: name.take(),
            }),
            ["controls", "on"] => Typed::Command(Command::Controls(true)),
            ["controls", "off"] => Typed::Command(Command::Controls(false)),
            ["controls", ..] => return Err("controls needs on or off".to_owned()),
            ["call", "on"] => Typed::Command(Command::Call(true)),
            ["call", "off"] => Typed::Command(Command::Call(false)),
            ["call", ..] => return Err("call needs on or off".to_owned()),
            ["mic", "on"] => Typed::Command(Command::Mic(true)),
            ["mic", "off"] => Typed::Command(Command::Mic(false)),
            ["mic", "list"] => Typed::Command(Command::Microphones),
            ["mic", "use"] => Typed::Command(Command::UseMic(None)),
            ["mic", "use", name @ ..] => Typed::Command(Command::UseMic(Some(name.join(" ")))),
            ["mic", ..] => return Err("mic needs on, off, list or use".to_owned()),
            ["camera", "on"] => Typed::Command(Command::Camera(true)),
            ["camera", "off"] => Typed::Command(Command::Camera(false)),
            ["camera", "show"] => Typed::Command(Command::Cameras),
            ["camera", "preview", "on"] => Typed::Command(Command::Preview(true)),
            ["camera", "preview", "off"] => Typed::Command(Command::Preview(false)),
            ["camera", ..] => return Err("camera needs on, off, show or preview on|off".to_owned()),
            ["volume", rest @ ..] => Typed::Command(
                read_volume(rest).ok_or("volume needs a number from 0 to 100 and a name")?,
            ),
            ["pass"] => Typed::Command(Command::PassHost(None)),
            ["pass", name @ ..] => Typed::Command(Command::PassHost(Some(name.join(" ")))),
            ["accept"] => Typed::Command(Command::AnswerHost(true)),
            ["decline"] => Typed::Command(Command::AnswerHost(false)),
            ["status"] => Typed::Command(Command::Status {
                json: std::mem::take(&mut json),
            }),
            ["leave"] => Typed::Command(Command::Leave),
            ["quit"] => Typed::Command(Command::Quit),
            [first, ..] => return Err(format!("unknown command {first}")),
        };
        // Those that were meant for it have been taken.
        for (given, option) in [
            (name.is_some(), "--name"),
            (lan, "--lan"),
            (json, "--json"),
            (yes, "--yes"),
            (everything, "--everything"),
        ] {
            if given {
                return Err(format!("{option} does not go with this command"));
            }
        }
        Ok(typed)
    }

    /// Whether it makes sense to start the program for it.
    pub fn starts_the_program(&self) -> bool {
        matches!(
            self,
            Command::Open | Command::Host { .. } | Command::Join { .. } | Command::Link(_)
        )
    }
}

/// What the system starts us with when a link is clicked.
fn is_link(arg: &str) -> bool {
    let scheme = arg.split(':').next().unwrap_or("");
    scheme.len() < arg.len() && scheme.eq_ignore_ascii_case("stremiowt-rs")
}

/// One step of the answer to a command.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Say(String),
    Done(Result<(), String>),
}

/// Whoever waits for the answer to a command.
#[derive(Clone, Debug)]
pub struct Talk {
    lines: Option<mpsc::UnboundedSender<Line>>,
    /// The terminal the program runs in, which is told everything anyway.
    is_home: bool,
}

impl Talk {
    /// For what comes from the panel, the tray or a notification: they are redrawn instead.
    pub fn nobody() -> Talk {
        Talk {
            lines: None,
            is_home: false,
        }
    }

    pub fn client() -> (Talk, mpsc::UnboundedReceiver<Line>) {
        let (lines, out) = mpsc::unbounded_channel();
        let talk = Talk {
            lines: Some(lines),
            is_home: false,
        };
        (talk, out)
    }

    /// For the terminal the program runs in.
    pub fn home() -> (Talk, mpsc::UnboundedReceiver<Line>) {
        let (talk, out) = Talk::client();
        (
            Talk {
                is_home: true,
                ..talk
            },
            out,
        )
    }

    pub fn is_nobody(&self) -> bool {
        self.lines.is_none()
    }

    pub fn is_home(&self) -> bool {
        self.is_home
    }

    pub fn say(&self, text: impl Into<String>) {
        self.send(Line::Say(text.into()));
    }

    /// The last thing it hears.
    pub fn done(&self, result: Result<(), String>) {
        self.send(Line::Done(result));
    }

    fn send(&self, line: Line) {
        if let Some(lines) = &self.lines {
            let _ = lines.send(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Typed, String> {
        let args: Vec<String> = line.split(' ').map(str::to_owned).collect();
        Command::parse(if line.is_empty() { &[] } else { &args })
    }

    #[test]
    fn reads_every_command() {
        let host = |name: Option<&str>, lan| Command::Host {
            name: name.map(str::to_owned),
            lan,
        };
        let join = |text: &str, name: Option<&str>| Command::Join {
            text: text.to_owned(),
            name: name.map(str::to_owned),
        };
        let volume = |who: &str, volume| Command::Volume {
            who: who.to_owned(),
            volume,
        };
        for (line, command) in [
            ("", Command::Open),
            ("host", host(None, false)),
            ("host --lan --name Ana", host(Some("Ana"), true)),
            ("--name=Ana host", host(Some("Ana"), false)),
            ("join WT-abc", join("WT-abc", None)),
            ("join --name Bea WT-abc", join("WT-abc", Some("Bea"))),
            (
                "join come and see: WT-abc",
                join("come and see: WT-abc", None),
            ),
            (
                "stremiowt-rs://join/WT-abc",
                Command::Link("stremiowt-rs://join/WT-abc".to_owned()),
            ),
            (
                "Stremiowt-RS:quit",
                Command::Link("Stremiowt-RS:quit".to_owned()),
            ),
            ("controls on", Command::Controls(true)),
            ("controls off", Command::Controls(false)),
            ("call on", Command::Call(true)),
            ("call off", Command::Call(false)),
            ("mic on", Command::Mic(true)),
            ("mic off", Command::Mic(false)),
            ("mic list", Command::Microphones),
            ("mic use", Command::UseMic(None)),
            ("mic use Desk Mic", Command::UseMic(Some("Desk Mic".into()))),
            ("camera on", Command::Camera(true)),
            ("camera off", Command::Camera(false)),
            ("camera show", Command::Cameras),
            ("camera preview on", Command::Preview(true)),
            ("camera preview off", Command::Preview(false)),
            ("volume 0 Ana", volume("Ana", 0)),
            ("volume 40% Ana B", volume("Ana B", 40)),
            ("volume 100 7", volume("7", 100)),
            ("pass", Command::PassHost(None)),
            ("pass Bea B", Command::PassHost(Some("Bea B".to_owned()))),
            ("accept", Command::AnswerHost(true)),
            ("decline", Command::AnswerHost(false)),
            ("status", Command::Status { json: false }),
            ("status --json", Command::Status { json: true }),
            ("leave", Command::Leave),
            ("quit", Command::Quit),
        ] {
            assert_eq!(parse(line), Ok(Typed::Command(command)), "{line}");
        }
        for (line, yes, everything) in [
            ("uninstall", false, false),
            ("uninstall --yes", true, false),
            ("--everything uninstall --yes", true, true),
        ] {
            assert_eq!(parse(line), Ok(Typed::Uninstall { yes, everything }));
        }
        assert_eq!(parse("install"), Ok(Typed::Install));
        assert_eq!(parse("logs"), Ok(Typed::Logs));
        assert_eq!(parse("host --help"), Ok(Typed::Help));
        assert!(help(true).contains("mic on|off") && !help(false).contains("voice call"));
        assert_eq!(parse("-V"), Ok(Typed::Version));
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for line in [
            "party",
            "logs --json",
            "host now",
            "join",
            "controls",
            "controls maybe",
            "call",
            "call Bea",
            "mic",
            "camera",
            "volume",
            "volume 40",
            "volume Ana 40",
            "volume 101 Ana",
            "volume -1 Ana",
            "accept it",
            "leave --lan",
            "quit --json",
            "--name Ana",
            "host --name",
            "host --port=1",
            "install --yes",
            "install here",
            "quit --everything",
            // A link brings nothing else with it.
            "stremiowt-rs:x quit",
            "stremiowt-rs:x --name Zoe",
            "stremiowt://join/WT-abc",
            "stremiowt-rs",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}

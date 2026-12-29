//! Our session and relay in a room with the original's real Windows program, each of the two as the host once.
//! `interop/windows/room.sh ours` starts it, in a container.
//!
//! Both have a [`FakePage`] for Stremio. The original finds its own on port 9333, as a real one.

use std::process::{ExitCode, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::sleep;
use wt_interop::devtools::DevTools;
use wt_interop::log::{Book, Log, Outcome};
use wt_interop::mocks::Mocks;
use wt_interop::page::FakePage;
use wt_interop::person::{Person, Place, Side, Tools, Who};
use wt_interop::script::Shell;
use wt_interop::text::js;
use wt_invite::Invite;
use wt_protocol::{Value, json};

/// Letters that Windows and a browser write in different ways, in a name too.
const OURS: &str = "Zoé";
const CHAT: &str = "C'est parti, <b>\"ça\"</b> marche & l'œuvre commence 🎬";

const FILM: &str =
    "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/addon/meta/movie/tt0111161/tt0111161";
const OTHER_FILM: &str =
    "#/player/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/addon/meta/movie/tt0068646/tt0068646";

/// Wine starting a .NET program on a busy machine.
const PATIENCE: Duration = Duration::from_secs(120);

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(why) = alone() {
        eprintln!("refused: {why}. Start me with interop/windows/room.sh");
        return ExitCode::from(2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [address, program] = &args[..] else {
        eprintln!("usage: windows ADDRESS StremioWT.exe   (this machine's address on the network)");
        return ExitCode::from(2);
    };
    let mut verdicts = Vec::new();
    for original_hosts in [true, false] {
        let started = Instant::now();
        let book = Arc::new(Book::new());
        let outcome = evening(&book, address, program, original_hosts).await;
        print!("{}", book.text());
        let host = if original_hosts {
            "the original"
        } else {
            "ours"
        };
        let verdict = if outcome.is_ok() { "ok  " } else { "FAIL" };
        let why = outcome
            .err()
            .map_or(String::new(), |e| format!("\n    {e}"));
        let took = started.elapsed().as_secs_f64();
        verdicts.push((
            why.is_empty(),
            format!("{verdict} {host} hosts {took:5.1} s{why}"),
        ));
    }
    println!();
    for (_, verdict) in &verdicts {
        println!("{verdict}");
    }
    ExitCode::from(u8::from(!verdicts.iter().all(|(ok, _)| *ok)))
}

/// The original reports to its author's servers, and port 9333 may be somebody's Stremio. Neither where nothing leads out.
/// Wine shows this file too; Windows has none.
fn alone() -> Result<(), String> {
    let file = "/proc/net/route";
    let table = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let router = table.lines().skip(1).any(|line| {
        let mut columns = line.split_whitespace().skip(1);
        columns.next() == Some("00000000") || columns.next() != Some("00000000")
    });
    if router {
        return Err("there is a router".to_owned());
    }
    Ok(())
}

/// The original's program in one of its test modes, which has no window and says who comes in and what they write.
struct Original {
    name: &'static str,
    page: Arc<FakePage>,
    said: Arc<Log>,
    child: Child,
    _front: DevTools,
}

impl Original {
    async fn start(book: &Arc<Book>, program: &str, args: &[&str]) -> Outcome<Self> {
        let host = args[0] == "--test-host";
        let name = if host { "Hote-Windows" } else { "Ami-Windows" };
        let page = FakePage::new(book, name, Shell::Five);
        let front = DevTools::start(page.clone(), 9333).await?;
        let mut command = if cfg!(windows) {
            Command::new(program)
        } else {
            let mut wine = Command::new("wine");
            wine.arg(program);
            wine
        };
        let mut child = command
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let said = Arc::new(Log::new(book, format!("{name} says")));
        let mut stderr = BufReader::new(child.stderr.take().ok_or("no stderr")?).split(b'\n');
        let log = said.clone();
        tokio::spawn(async move {
            // In whatever letters its console has. Should this stop, the next thing it says is its last.
            while let Ok(Some(line)) = stderr.next_segment().await {
                log.add(String::from_utf8_lossy(&line).trim_end());
            }
        });
        Ok(Self {
            name,
            page,
            said,
            child,
            _front: front,
        })
    }
}

/// The invite the original shows when it hosts. Without a router it names this machine, which no program accepts from
/// an invite, so [`Invite::parse`] cannot be used; but ours must write the same code for the same room.
fn invite_in(line: &str) -> Outcome<Invite> {
    let code = line.trim_start_matches("INVITE ");
    let json = BASE64_URL_SAFE_NO_PAD.decode(code.trim_start_matches("WT-"));
    let json = String::from_utf8(json.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let msg = json::parse_msg(&json).ok().flatten().unwrap_or_default();
    let field = |name| msg.str(name).unwrap_or_default().to_owned();
    let invite = Invite {
        server: Some(field("s")),
        room: field("r"),
        direct: None,
    };
    if invite.code() != code {
        return Err(format!(
            "ours writes {} for {json}, not {code}",
            invite.code()
        ));
    }
    Ok(invite)
}

async fn evening(book: &Arc<Book>, address: &str, program: &str, original_hosts: bool) -> Outcome {
    let mocks = Mocks::start(book).await?;
    let nowhere = Tools {
        dotnet: Default::default(),
        program: Default::default(),
        bin: Default::default(),
        dir: Default::default(),
    };
    let mut place = Place {
        book: book.clone(),
        room: "A1B2C3".to_owned(),
        dir: std::env::temp_dir().join(format!("windows-{original_hosts}")),
        mocks: mocks.port,
        tools: nowhere,
    };
    let me = || Who::new(OURS).on(Shell::Five);
    let (ours, mut original);
    if original_hosts {
        original = Original::start(book, program, &["--test-host", "--lan"]).await?;
        original.said.gets_within(PATIENCE, "INVITE …").await?;
        let invite = invite_in(&original.said.ever("INVITE …")[0])?;
        let port = (invite.server.as_deref())
            .and_then(|server| server.rsplit(':').next())
            .and_then(|p| p.parse().ok());
        // It shows the invite before it is in the room itself.
        let inside = format!(
            r#"{{"type":"status","room":"{}","connected":true,"members":["{}"],…"#,
            invite.room, original.name
        );
        let heard = original.page.heard();
        heard.gets_within(PATIENCE, &inside).await?;
        place.room = invite.room;
        let host = (Side::Cs, port.ok_or("no port")?);
        ours = Person::start(&place, me(), Side::Rs, Some(host)).await?;
        ours.join(&place);
    } else {
        ours = Person::start(&place, me(), Side::Rs, None).await?;
        ours.join(&place);
        let invite = Invite {
            server: Some(format!("http://{address}:{}", ours.relay)),
            room: place.room.clone(),
            direct: None,
        };
        original = Original::start(book, program, &["--test-join", &invite.code()]).await?;
    }
    let outcome = together(&place, &ours, &original, original_hosts).await;
    ours.leave().await;
    let _ = original.child.kill().await;
    // Not `Person::faults`: it also wants JSON as .NET writes it, and .NET Framework has a way of its own.
    let asked = |page: &FakePage| page.script(|s| s.unknown.clone());
    let faults = [asked(&ours.page), asked(&original.page)].concat();
    match outcome {
        Ok(()) if faults.is_empty() => Ok(()),
        outcome => Err([outcome.err().into_iter().collect(), faults]
            .concat()
            .join("\n    ")),
    }
}

async fn together(
    place: &Place,
    ours: &Person,
    original: &Original,
    original_hosts: bool,
) -> Outcome {
    let (book, room, name) = (&place.book, &place.room, original.name);
    let (host, guest) = if original_hosts {
        (name, OURS)
    } else {
        (OURS, name)
    };
    for (page, is_host) in [
        (&ours.page, !original_hosts),
        (&original.page, original_hosts),
    ] {
        page.heard()
            .gets_within(PATIENCE, &format!(
                r#"{{"type":"status","room":"{room}","connected":true,"members":["{host}","{guest}"],"admin":false,"host":{is_host}}}"#
            ))
            .await?;
    }
    // Whoever comes in is greeted by the original.
    let hears = |page: &Arc<FakePage>, from: &str, text: &str| {
        let text = js(&Value::from(text));
        let line =
            format!(r#"{{"type":"chat","from":"{from}","mine":false,"text":{text},"gif":null}}"#);
        let page = page.clone();
        async move { page.heard().gets(&line).await.map(|_| ()) }
    };
    hears(&ours.page, name, "hello from Windows").await?;
    ours.shows(&format!(
        r#"{{"ev":"state","connected":true,"admin":false,"down":false,"members":["{host}","{guest}"],"loading":[],"notWaited":[],"shells":{{"{name}":"5","{OURS}":"5"}}}}"#
    ))
    .await?;

    book.step("both write in the chat");
    ours.page.chat(CHAT);
    hears(&original.page, OURS, CHAT).await?;
    // The original drops a line written within 700 ms of its last one, here its greeting.
    sleep(Duration::from_millis(800)).await;
    original.page.chat(CHAT);
    hears(&ours.page, name, CHAT).await?;

    let both = [&ours.page, &original.page];
    for (who, leads, follows) in [
        (name, &original.page, &ours.page),
        (OURS, &ours.page, &original.page),
    ] {
        for film in [FILM, OTHER_FILM] {
            book.step(&format!("{who} opens a film"));
            leads.go(film);
            for page in both {
                page.is("playing the film", |s| {
                    s.location() == film && s.is_playing_something() && !s.paused()
                })
                .await?;
            }
            // The last `go`, and answers to whoever asked for the state.
            sleep(Duration::from_millis(1500)).await;
            level(both).await?;
        }
        book.step(&format!("{who} pauses, moves and plays"));
        leads.pause();
        follows.is("paused", |s| s.paused()).await?;
        level(both).await?;
        leads.seek(1_200_000.0);
        follows
            .is("at 20 min", |s| s.paused() && s.time() == 1_200_000.0)
            .await?;
        leads.play();
        follows
            .is("playing again", |s| !s.paused() && s.time() > 1_200_000.0)
            .await?;
        sleep(Duration::from_millis(1000)).await;
        level(both).await?;
        // Whoever follows must not send it back.
        for kind in ["open", "pause", "seek", "play"] {
            let echo = format!(r#"{{"type":"{kind}",…"#);
            if who == OURS {
                ours.tap.told().never(&echo)?;
            } else {
                ours.tap.posts().never(&echo)?;
            }
        }
    }
    Ok(())
}

/// Both players do the same at about the same point. The host's `sync` can stop a guest right after a `go`, until the
/// next one 5 s later: see docs/INTEROP.md.
async fn level(pages: [&Arc<FakePage>; 2]) -> Outcome {
    let mut now = pages.map(|page| page.script(|s| (s.paused(), s.time())));
    for _ in 0..500 {
        let [(a_paused, a), (b_paused, b)] = now;
        if a_paused == b_paused && (a - b).abs() <= 1100.0 {
            return Ok(());
        }
        sleep(Duration::from_millis(20)).await;
        now = pages.map(|page| page.script(|s| (s.paused(), s.time())));
    }
    Err(format!(
        "ours and the original never were level: (paused, ms) {now:?}"
    ))
}

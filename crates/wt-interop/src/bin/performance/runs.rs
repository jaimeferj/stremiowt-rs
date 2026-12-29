//! What is measured, and in which order.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::Duration;

use tokio::time::{Instant, sleep};
use wt_interop::log::Outcome;
use wt_protocol::json;

use crate::measure::{Table, Used, load, used};
use crate::people::{Person, Running};

const NAMES: [&str; 5] = ["Ana", "Bea", "Carla", "Dani", "Eva"];
const FILM: &str =
    "#/player/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/addon/meta/movie/tt0111161/tt0111161";
/// What just happened is over by then, such as an answer that is still on its way.
const SETTLE: Duration = Duration::from_secs(5);
const PANEL: &str = "start: until the page has the panel";
/// Above this, others get in the way of the measured program.
const QUIET: f64 = 4.0;

struct Args {
    program: PathBuf,
    dir: PathBuf,
    runs: u32,
    seconds: u64,
    starts: u32,
    pauses: u32,
    /// How long the real `flatpak info` takes here, in milliseconds, if there is one. Ours answers at once.
    flatpak: Option<f64>,
}

fn args() -> Outcome<Args> {
    let mut args = Args {
        program: PathBuf::new(),
        dir: PathBuf::new(),
        runs: 5,
        seconds: 20,
        starts: 20,
        pauses: 10,
        flatpak: None,
    };
    let mut given = std::env::args().skip(1);
    while let Some(name) = given.next() {
        let value = given.next().ok_or(format!("{name} needs a value"))?;
        let number = || {
            value
                .parse::<u32>()
                .map_err(|e| format!("{name} {value}: {e}"))
        };
        match name.as_str() {
            "--program" => args.program = value.into(),
            "--dir" => args.dir = value.into(),
            "--runs" => args.runs = number()?,
            "--seconds" => args.seconds = number()?.into(),
            "--starts" => args.starts = number()?,
            "--pauses" => args.pauses = number()?,
            "--flatpak" => {
                let time = value.parse().map_err(|e| format!("{name} {value}: {e}"))?;
                args.flatpak = Some(time);
            }
            _ => return Err(format!("what is {name}?")),
        }
    }
    Ok(args)
}

pub fn main() -> ExitCode {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let result = runtime.block_on(async {
        tokio::select! {
            result = measure() => result,
            // The first process of a sandbox is not ended by this on its own.
            _ = tokio::signal::ctrl_c() => Err("stopped".to_owned()),
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

async fn measure() -> Outcome {
    let args = args()?;
    only_made_up_network()?;
    let bus = Bus::start(&args.dir)?;
    let person = |name| Person::new(name, &args.dir, &args.program, &bus.address);
    let people = NAMES.map(person).into_iter().collect::<Outcome<Vec<_>>>()?;

    let mut table = Table::default();
    let before = load();
    for number in 1..=args.starts {
        eprint!("\rstart {number} of {}   ", args.starts);
        start(&people[0], &mut table).await?;
    }
    for number in 1..=args.runs {
        eprint!("\rrun {number} of {}     ", args.runs);
        evening(&people, &args, &mut table).await?;
    }
    eprintln!();
    let after = load();
    table.print();
    println!();
    let mut aims = vec![
        ("host in a room: memory, RSS", 0.0, 40.0),
        ("host during a film: processor", 0.0, 0.1),
        ("pause by the host: until everybody is told", 0.0, 50.0),
        ("pause by a guest: until everybody is told", 0.0, 50.0),
    ];
    // Without it the start would look faster than it is.
    aims.extend(args.flatpak.map(|flatpak| (PANEL, flatpak, 200.0)));
    table.print_aims(&aims);
    println!("\nLoad of the machine: {before} at the beginning, {after} at the end.");
    if before.max(after) > QUIET {
        println!("**Too much for numbers that mean something: below {QUIET} is quiet.**");
    }
    Ok(())
}

/// The program looks for its own address, and whatever it sends must not leave this machine.
fn only_made_up_network() -> Outcome {
    let devices = fs::read_to_string("/proc/net/dev").map_err(|e| e.to_string())?;
    let names = devices.lines().filter_map(|line| line.split_once(':'));
    let mut names: Vec<_> = names.map(|(name, _)| name.trim()).collect();
    names.sort_unstable();
    match names == ["home0", "lo"] {
        true => Ok(()),
        false => Err("start this with interop/performance.sh, which takes the network away".into()),
    }
}

async fn start(person: &Person, table: &mut Table) -> Outcome {
    let mut running = person.starts("host --lan").await?;
    table.add_time("start: until it asks for Stremio", running.asked);
    table.add_time(PANEL, running.panel().await?);
    table.add_time(
        "start: until a room has its invite",
        running.invite().await?,
    );
    running.ends().await
}

/// From sitting down until everybody has gone home.
async fn evening(people: &[Person], args: &Args, table: &mut Table) -> Outcome {
    let (host, guests) = people.split_first().ok_or("nobody")?;
    let window = Duration::from_secs(args.seconds);

    let mut all = vec![host.starts("").await?];
    all[0].panel().await?;
    watch(&all, "alone", window, table).await?;

    let said = host.tells("host --lan").await?;
    let invite = said.split_whitespace().find(|word| word.starts_with("WT-"));
    let invite = invite.ok_or(format!("no invite in: {said}"))?;
    for guest in guests {
        all.push(guest.starts(&format!("join {invite}")).await?);
    }
    everybody_is_there(host, people.len()).await?;
    watch(&all, "in a room", window, table).await?;

    all[0].page.go(FILM);
    everybody_watches(&all).await?;
    watch(&all, "during a film", window * 2, table).await?;
    everybody_watches(&all).await?;

    for _ in 0..args.pauses {
        for (who, name) in [(0, "the host"), (1, "a guest")] {
            for kind in ["pause", "play"] {
                let name = format!("{kind} by {name}: until everybody is told");
                pause(&mut all, who, kind, &name, table).await?;
                sleep(Duration::from_millis(400)).await;
            }
        }
    }

    // Guests first: without its host a room is over, and they would look for it.
    while let Some(running) = all.pop() {
        running.ends().await?;
    }
    Ok(())
}

/// Leaves everybody in peace, and writes down what their programs did meanwhile.
async fn watch(all: &[Running], when: &str, window: Duration, table: &mut Table) -> Outcome {
    sleep(SETTLE).await;
    let pids = all.iter().map(Running::pid).collect::<Outcome<Vec<_>>>()?;
    let before = pids.iter().map(|&pid| used(pid));
    let before = before.collect::<Outcome<Vec<Used>>>()?;
    sleep(window).await;
    for (number, (pid, before)) in pids.into_iter().zip(&before).enumerate() {
        let who = match (all.len(), number) {
            (1, _) => "",
            (_, 0) => "host ",
            _ => "guest ",
        };
        table.add_process(&format!("{who}{when}"), pid, before)?;
    }
    Ok(())
}

async fn everybody_is_there(host: &Person, count: usize) -> Outcome {
    for _ in 0..100 {
        let status = host.tells("status --json").await?;
        let status = json::parse_msg(&status).ok().flatten().unwrap_or_default();
        if status
            .arr("people")
            .is_some_and(|people| people.len() == count)
        {
            return Ok(());
        }
        sleep(Duration::from_millis(100)).await;
    }
    Err("not everybody got into the room".to_owned())
}

async fn everybody_watches(all: &[Running]) -> Outcome {
    for running in all {
        let plays = running
            .page
            .is("playing", |s| s.is_playing_something() && !s.paused());
        plays.await?;
    }
    Ok(())
}

async fn pause(
    all: &mut [Running],
    who: usize,
    kind: &str,
    name: &str,
    table: &mut Table,
) -> Outcome {
    let since = Instant::now();
    match kind {
        "pause" => all[who].page.pause(),
        _ => all[who].page.play(),
    }
    let mut slowest = Duration::ZERO;
    for (number, running) in all.iter_mut().enumerate() {
        if number != who {
            slowest = slowest.max(running.is_told(kind, since).await?);
        }
    }
    table.add_time(name, slowest);
    Ok(())
}

/// A session bus with nothing on it. The usual one also starts programs of the person when somebody asks for them.
struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start(dir: &Path) -> Outcome<Bus> {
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
        let mut daemon = Command::new("dbus-daemon")
            .args(["--nofork", "--print-address"])
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("dbus-daemon: {e}"))?;
        let mut address = String::new();
        let stdout = daemon.stdout.take().ok_or("no output")?;
        let read = BufReader::new(stdout).read_line(&mut address);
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

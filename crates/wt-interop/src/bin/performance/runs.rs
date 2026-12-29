//! What is measured, and in which order.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep};
use wt_interop::log::{Book, Outcome};
use wt_interop::whole::{Bus, FILM, Person, Running, only_made_up_network};
use wt_protocol::Msg;

use crate::measure::{Table, Used, load, used};

const NAMES: [&str; 5] = ["Ana", "Bea", "Carla", "Dani", "Eva"];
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
    let book = Arc::new(Book::new());
    let person = |name| Person::new(name, &args.dir, &args.program, &bus.address, &book);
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
    let all_here = |status: &Msg| {
        let here = status.arr("people");
        here.is_some_and(|here| here.len() == people.len())
    };
    host.says("that everybody is there", all_here).await?;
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

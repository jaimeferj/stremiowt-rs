//! Runs the scenarios with the original's program and ours in the same room. Start it with `interop/rooms.sh`.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout};
use wt_interop::made_up;
use wt_interop::person::{Side, Tools};
use wt_interop::room::Room;
use wt_interop::scenarios::{self, Scenario};

const USAGE: &str = "\
usage: rooms [--list] [--only TEXT]... [--jobs N] [--real-time] [MIX[/NAME]]...

MIX   whose program each person runs, host first: cs (the original), rs (ours) or rp (ours, where
      no WebSocket gets through), as in `cs,rs`. The last one stands for everyone after. Default: cs
/NAME  only this scenario of that mix
--only TEXT   only scenarios with this in their name
--jobs N      how many rooms at once, 4 if not said
--real-time   Without an original in any mix, time is made up: the rooms go one after the other, and nobody
              waits for a clock. With this they take the time they take, on several threads.

More than one room that takes its time is refused outside interop/slot.sh: they keep the whole computer
busy, so on one that somebody uses, one heavy job runs at a time.";

/// The longest scenario waits for someone to be taken for gone, which takes up to 75 s.
const LIMIT: Duration = Duration::from_secs(240);

struct Options {
    mixes: Vec<Mix>,
    only: Vec<String>,
    jobs: usize,
    list: bool,
    real_time: bool,
}

struct Mix {
    sides: Vec<Side>,
    /// If not every scenario.
    only: Option<String>,
}

impl Mix {
    fn parse(text: &str) -> Result<Mix, String> {
        let (sides, only) = match text.split_once('/') {
            Some((sides, only)) => (sides, Some(only.to_owned())),
            None => (text, None),
        };
        if let Some(only) = &only
            && !scenarios::all().any(|s| s.name == only)
        {
            return Err(format!("{only}: not a scenario; --list says their names"));
        }
        let sides = sides.split(',').map(|side| match side {
            "cs" => Ok(Side::Cs),
            "rs" => Ok(Side::Rs),
            "rp" => Ok(Side::Rp),
            _ => Err(format!("{text}: not a mix")),
        });
        Ok(Mix {
            sides: sides.collect::<Result<_, _>>()?,
            only,
        })
    }

    fn plays(&self, scenario: &Scenario) -> bool {
        self.only.as_ref().is_none_or(|only| only == scenario.name)
    }
}

fn main() -> ExitCode {
    if let Err(why) = alone() {
        eprintln!("refused: {why}");
        return ExitCode::from(2);
    }
    let options = match options() {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let every = if options.list {
        scenarios::all().collect()
    } else {
        scenarios::longest_first()
    };
    let chosen: Vec<&Scenario> = every
        .into_iter()
        .filter(|s| options.only.is_empty() || options.only.iter().any(|o| s.name.contains(o)))
        .collect();
    if chosen.is_empty() {
        eprintln!("no scenario is called that; --list says their names");
        return ExitCode::from(2);
    }
    if options.list {
        for scenario in chosen {
            println!("{:<34}{}", scenario.name, scenario.about.trim());
        }
        return ExitCode::SUCCESS;
    }
    match run(&options, &chosen) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// Outside the sandbox there is a real Stremio, and a real Internet.
fn alone() -> Result<(), String> {
    // A file socket, which needs no network, and systemd-resolved looks up names outside for whoever asks there.
    if std::path::Path::new("/run/systemd/resolve").exists() {
        return Err("names can be looked up outside; start me with interop/rooms.sh".to_owned());
    }
    let table = fs::read_to_string("/proc/net/dev").map_err(|e| format!("/proc/net/dev: {e}"))?;
    let names = table.lines().filter_map(|l| l.split_once(':'));
    match names.map(|(name, _)| name.trim()).find(|n| *n != "lo") {
        None => Ok(()),
        Some(name) => Err(format!(
            "this machine's network is in reach ({name}); start me with interop/rooms.sh"
        )),
    }
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        mixes: Vec::new(),
        only: Vec::new(),
        jobs: 4,
        list: false,
        real_time: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || {
            let value = args.next().filter(|value| !value.is_empty());
            value.ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--list" => options.list = true,
            "--real-time" => options.real_time = true,
            "--only" => options.only.push(value()?),
            "--jobs" => {
                options.jobs = value()?
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or("--jobs needs a number")?
            }
            mix => options.mixes.push(Mix::parse(mix)?),
        }
    }
    if options.mixes.is_empty() {
        options.mixes.push(Mix::parse("cs")?);
    }
    Ok(options)
}

fn mix_name(mix: &[Side]) -> String {
    mix.iter().map(|s| s.name()).collect::<Vec<_>>().join(",")
}

fn run(options: &Options, chosen: &[&Scenario]) -> Result<bool, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../interop/out");
    let root = root
        .canonicalize()
        .map_err(|e| format!("interop/out: {e}"))?;
    let bin = root.join("bin");
    Tools::xdg_open(&bin).map_err(|e| format!("{}: {e}", bin.display()))?;
    let mut sides = options.mixes.iter().flat_map(|mix| &mix.sides);
    let original = sides.any(|s| *s == Side::Cs);
    let dotnet = std::env::var_os("DOTNET").unwrap_or_default();
    if original && dotnet.is_empty() {
        return Err("DOTNET is not set".to_owned());
    }
    let mut rooms = Vec::new();
    for &&scenario in chosen {
        for mix in options.mixes.iter().filter(|mix| mix.plays(&scenario)) {
            let name = mix_name(&mix.sides);
            rooms.push(Planned {
                tools: Tools {
                    dotnet: dotnet.clone().into(),
                    program: root.join("session/session.dll"),
                    bin: bin.clone(),
                    dir: root.join("people").join(&name),
                },
                mix: mix.sides.clone(),
                scenario,
                notes: root.join("rooms").join(&name).join(scenario.name),
            });
        }
    }
    let count = rooms.len();
    if count == 0 {
        return Err("none of these mixes plays a scenario called that".to_owned());
    }
    let real_time = original || options.real_time;
    if real_time && count > 1 && std::env::var_os("STREMIOWT_SLOT").is_none() {
        return Err(format!(
            "refused: {count} rooms in real time keep the whole computer busy, and something else may be doing that. \
             Let them wait for their turn: interop/slot.sh interop/rooms.sh ..."
        ));
    }
    let failed = if real_time {
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        runtime.block_on(several_at_once(rooms, options.jobs))?
    } else {
        rooms
            .into_iter()
            .map(|room| made_up::run(room.play()))
            .filter(|passed| !passed)
            .count()
    };
    println!("\n{} passed, {failed} failed", count - failed);
    Ok(failed == 0)
}

/// How many failed.
async fn several_at_once(rooms: Vec<Planned>, jobs: usize) -> Result<usize, String> {
    let seats = Arc::new(Semaphore::new(jobs));
    let mut running = JoinSet::new();
    for room in rooms {
        let seat = seats.clone().acquire_owned().await.unwrap();
        running.spawn(async move {
            let _seat = seat;
            room.play().await
        });
    }
    let mut failed = 0;
    while let Some(passed) = running.join_next().await {
        failed += usize::from(!passed.map_err(|e| e.to_string())?);
    }
    Ok(failed)
}

struct Planned {
    tools: Tools,
    mix: Vec<Side>,
    scenario: Scenario,
    /// Where the transcript goes.
    notes: PathBuf,
}

impl Planned {
    /// Says how it went, and returns whether it passed.
    async fn play(self) -> bool {
        let (mix, name) = (mix_name(&self.mix), self.scenario.name);
        let started = Instant::now();
        let played = tokio::spawn(play(self.tools, self.mix, self.scenario, self.notes)).await;
        let outcome = played.unwrap_or_else(|panic| Err(why_it_panicked(panic)));
        let verdict = if outcome.is_ok() { "ok  " } else { "FAIL" };
        let took = started.elapsed().as_secs_f64();
        // `./check` reads how many people there were.
        let people = outcome.as_ref().map_or(0, |people| *people);
        println!("{verdict} {mix:<8} {name:<36} {people} people {took:5.1} s");
        if let Err(why) = &outcome {
            println!("    {why}");
            println!("    interop/out/rooms/{mix}/{name}/transcript.txt");
            println!("    again: interop/rooms.sh --only {name} {mix}");
        }
        outcome.is_ok()
    }
}

/// Returns how many people came in. `notes`: where the transcript goes. What people keep goes to `tools.dir`, which `rooms.sh` puts in memory: a busy disk
/// can hold a write up for seconds, and the room with it.
async fn play(
    tools: Tools,
    mix: Vec<Side>,
    scenario: Scenario,
    notes: PathBuf,
) -> Result<usize, String> {
    for dir in [&tools.dir.join(scenario.name), &notes] {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let room = Room::new(&tools, scenario.name, &mix).await?;
    // Its own task, because what is not written yet panics.
    let mut task = tokio::spawn((scenario.run)(room.clone()));
    let outcome = match timeout(LIMIT, &mut task).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(panic)) => Err(why_it_panicked(panic)),
        Err(_) => {
            task.abort();
            Err(format!("not done after {LIMIT:?}"))
        }
    };
    let outcome = match (outcome, room.check()) {
        (Err(why), Err(also)) => Err(format!("{why}\n    Also:\n    {also}")),
        (outcome, check) => outcome.and(check),
    };
    let people = room.people().len();
    room.empty().await;
    if let Err(why) = &outcome {
        room.place.book.write(&format!("FAILED: {why}"));
    }
    fs::write(notes.join("transcript.txt"), room.place.book.text()).map_err(|e| e.to_string())?;
    outcome.map(|()| people)
}

fn why_it_panicked(e: tokio::task::JoinError) -> String {
    let Ok(panic) = e.try_into_panic() else {
        return "cancelled".to_owned();
    };
    let text = panic.downcast_ref::<String>().cloned();
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
    format!("panicked: {}", text.unwrap_or_default())
}

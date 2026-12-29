//! Runs the scenarios with the original's program and ours in the same room. Start it with `interop/rooms.sh`.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout};
use wt_interop::person::{Side, Tools};
use wt_interop::room::Room;
use wt_interop::scenarios::{self, Scenario};

const USAGE: &str = "\
usage: rooms [--list] [--only TEXT]... [--jobs N] [MIX]...

MIX   whose program each person runs, host first: cs (the original), rs (ours) or rp (ours, where
      no WebSocket gets through), as in `cs,rs`. The last one stands for everyone after. Default: cs
--only TEXT   only scenarios with this in their name";

/// The longest scenario waits for someone to be taken for gone, which takes up to 75 s.
const LIMIT: Duration = Duration::from_secs(240);

struct Options {
    mixes: Vec<Vec<Side>>,
    only: Vec<String>,
    jobs: usize,
    list: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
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
    let chosen: Vec<&Scenario> = scenarios::all()
        .filter(|s| options.only.is_empty() || options.only.iter().any(|o| s.name.contains(o)))
        .collect();
    if options.list {
        for scenario in chosen {
            println!("{:<34}{}", scenario.name, scenario.about.trim());
        }
        return ExitCode::SUCCESS;
    }
    match run(&options, &chosen).await {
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
        jobs: 6,
        list: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--list" => options.list = true,
            "--only" => options.only.push(value()?),
            "--jobs" => {
                options.jobs = value()?
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or("--jobs needs a number")?
            }
            mix => options.mixes.push(
                mix.split(',')
                    .map(|side| match side {
                        "cs" => Ok(Side::Cs),
                        "rs" => Ok(Side::Rs),
                        "rp" => Ok(Side::Rp),
                        _ => Err(format!("{mix}: not a mix")),
                    })
                    .collect::<Result<_, _>>()?,
            ),
        }
    }
    if options.mixes.is_empty() {
        options.mixes.push(vec![Side::Cs]);
    }
    Ok(options)
}

fn mix_name(mix: &[Side]) -> String {
    mix.iter().map(|s| s.name()).collect::<Vec<_>>().join(",")
}

async fn run(options: &Options, chosen: &[&'static Scenario]) -> Result<bool, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../interop/out");
    let root = root
        .canonicalize()
        .map_err(|e| format!("interop/out: {e}"))?;
    let bin = root.join("bin");
    xdg_open(&bin).map_err(|e| format!("{}: {e}", bin.display()))?;
    let dotnet = std::env::var_os("DOTNET").ok_or("DOTNET is not set")?;
    let seats = Arc::new(Semaphore::new(options.jobs));
    let mut running = JoinSet::new();
    for mix in &options.mixes {
        let tools = Tools {
            dotnet: dotnet.clone().into(),
            program: root.join("session/session.dll"),
            bin: bin.clone(),
            dir: root.join("people").join(mix_name(mix)),
        };
        let notes = root.join("rooms").join(mix_name(mix));
        for scenario in chosen {
            let (seats, tools, mix, scenario) =
                (seats.clone(), tools.clone(), mix.clone(), **scenario);
            let notes = notes.join(scenario.name);
            running.spawn(async move {
                let _seat = seats.acquire().await;
                let started = Instant::now();
                let name = mix_name(&mix);
                let played = tokio::spawn(play(tools, mix, scenario, notes)).await;
                let outcome = played.unwrap_or_else(|panic| Err(why_it_panicked(panic)));
                (name, scenario.name, started.elapsed(), outcome.err())
            });
        }
    }
    let (mut passed, mut failed) = (0, 0);
    while let Some(done) = running.join_next().await {
        let (mix, name, took, failure) = done.map_err(|e| e.to_string())?;
        let verdict = if failure.is_none() { "ok  " } else { "FAIL" };
        println!("{verdict} {mix:<8} {name:<34}{:5.1} s", took.as_secs_f64());
        if let Some(why) = &failure {
            println!("    {why}");
            println!("    interop/out/rooms/{mix}/{name}/transcript.txt");
        }
        *if failure.is_none() {
            &mut passed
        } else {
            &mut failed
        } += 1;
    }
    println!("\n{passed} passed, {failed} failed");
    Ok(failed == 0)
}

/// `notes`: where the transcript goes. What people keep goes to `tools.dir`, which `rooms.sh` puts in memory: a busy disk
/// can hold a write up for seconds, and the room with it.
async fn play(
    tools: Tools,
    mix: Vec<Side>,
    scenario: Scenario,
    notes: PathBuf,
) -> Result<(), String> {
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
    room.empty().await;
    if let Err(why) = &outcome {
        room.place.book.write(&format!("FAILED: {why}"));
    }
    fs::write(notes.join("transcript.txt"), room.place.book.text()).map_err(|e| e.to_string())?;
    outcome
}

fn why_it_panicked(e: tokio::task::JoinError) -> String {
    let Ok(panic) = e.try_into_panic() else {
        return "cancelled".to_owned();
    };
    let text = panic.downcast_ref::<String>().cloned();
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
    format!("panicked: {}", text.unwrap_or_default())
}

/// The original opens trailers in a browser. In a room it only writes down which.
fn xdg_open(bin: &std::path::Path) -> std::io::Result<()> {
    fs::create_dir_all(bin)?;
    let path = bin.join("xdg-open");
    fs::write(&path, "#!/bin/sh\necho \"$1\" >> \"$HOME/opened\"\n")?;
    #[cfg(unix)]
    fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

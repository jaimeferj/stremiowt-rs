//! What a room costs on the network and how fast it reacts, and what each message costs. See `docs/BENCH.md`.

mod clock;
#[cfg(target_os = "linux")]
mod messages;
mod report;
mod room;
mod situations;
#[cfg(target_os = "linux")]
mod turns;
mod wire;

use std::process::ExitCode;

use report::{Numbers, compare};
use room::Protocol;
use situations::{Case, Situation, measure};

const HELP: &str = "wt-bench run [PROTOCOL] [SITUATION…]      measure, and print the numbers as JSON
wt-bench limits NUMBERS                   print limits a little above these numbers
wt-bench report NUMBERS LIMITS [BEFORE]   print a table; fails when something is over its limit or missing
wt-bench messages                         print how big each message is, and its processor time (on Linux)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["run", ref only @ ..] => run(only).map(|numbers| print!("{}", numbers.write())),
        ["limits", numbers] => read(numbers).map(|n| print!("{}", n.limits().write())),
        ["report", numbers, limits] => report(numbers, limits, None),
        ["report", numbers, limits, before] => report(numbers, limits, Some(before)),
        #[cfg(target_os = "linux")]
        ["messages"] => messages::table().map(|table| println!("{table}")),
        _ => Err(HELP.to_owned()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<Numbers, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Numbers::read(&text).map_err(|e| format!("{path}: {e}"))
}

fn report(numbers: &str, limits: &str, before: Option<&str>) -> Result<(), String> {
    let before = before.map(read).transpose()?;
    let (table, wrong) = compare(&read(numbers)?, &read(limits)?, before.as_ref());
    println!("{table}");
    if wrong.is_empty() {
        return Ok(());
    }
    println!("Over the limit or missing:\n");
    for line in &wrong {
        println!("- {line}");
    }
    Err(format!("{} over the limit or missing", wrong.len()))
}

fn run(only: &[&str]) -> Result<Numbers, String> {
    let protocols = Protocol::ALL.map(Protocol::id);
    let situations = Situation::ALL.map(Situation::id);
    if let Some(unknown) = only
        .iter()
        .find(|o| !protocols.contains(o) && !situations.contains(o))
    {
        return Err(format!(
            "there is no protocol or situation called {unknown}"
        ));
    }
    let chosen = |names: &[&str], name: &str| {
        !names.iter().any(|n| only.contains(n)) || only.contains(&name)
    };
    let mut costs = Vec::new();
    for case in Case::all() {
        if !chosen(&protocols, case.protocol.id()) || !chosen(&situations, case.situation.id()) {
            continue;
        }
        // A new one each time: nothing of the last room is left, and its clock starts again.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .map_err(|e| e.to_string())?;
        let cost = runtime
            .block_on(measure(case))
            .map_err(|e| format!("{}: {e}", case.id()))?;
        eprintln!("{}: {cost:?}", case.id());
        costs.push((case, cost));
    }
    Ok(Numbers::of(&costs))
}

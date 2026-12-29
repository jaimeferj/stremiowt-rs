//! Questions relays that run as programs. Called by `interop/relay.sh`, inside its sandbox:
//!   conformance record COMMAND...            prints the transcript of one relay
//!   conformance fuzz ROUNDS SEED ONE OTHER   sends both the same random requests; each program without arguments,
//!                                            or a path to a .dll

use std::process::ExitCode;

#[path = "../tests/script/mod.rs"]
mod script;

use script::{Pace, Peer, fuzz, run, write_up};

#[tokio::main]
async fn main() -> ExitCode {
    let devices = std::fs::read_to_string("/proc/net/dev").unwrap();
    let others = devices
        .lines()
        .skip(2)
        .filter(|l| !l.trim().starts_with("lo:"));
    // Without a network, systemd-resolved still looks up names outside for whoever asks on its file socket.
    if others.count() > 0 || std::path::Path::new("/run/systemd/resolve").exists() {
        eprintln!("There is a network here. Run this through interop/relay.sh.");
        return ExitCode::from(2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "record" => {
            let command = &args[1..];
            let fast = Peer::spawn(command, &[]).await;
            let slow = Peer::spawn(command, &[]).await;
            let mut cases = run(fast, slow, Pace::REAL).await;
            cases.push(script::start::all(command).await);
            print!("{}", write_up(&cases));
            ExitCode::SUCCESS
        }
        "fuzz" => {
            let (rounds, seed) = (args[1].parse().unwrap(), args[2].parse().unwrap());
            let command = |program: &String| match program.ends_with(".dll") {
                true => vec![std::env::var("DOTNET").unwrap(), program.clone()],
                false => vec![program.clone()],
            };
            let one = Peer::spawn(&command(&args[3]), &[]).await;
            let other = Peer::spawn(&command(&args[4]), &[]).await;
            let outcome = fuzz::compare(one.port(), other.port(), rounds, seed).await;
            for difference in &outcome.different {
                println!("{difference}");
            }
            println!(
                "{rounds} random requests, seed {seed}, answered {:?}",
                outcome.sorts
            );
            println!(
                "answered differently: {} ({} more were asked again, because one relay was late)",
                outcome.different.len(),
                outcome.late
            );
            ExitCode::from(u8::from(!outcome.different.is_empty()))
        }
        other => panic!("unknown: {other}"),
    }
}

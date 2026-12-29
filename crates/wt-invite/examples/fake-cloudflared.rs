//! Stands in for `cloudflared` in the tests. They put it in a data directory, where `behave` says what it does.

use std::fs::{self, File};
use std::path::Path;
use std::process::exit;
use std::thread::sleep;
use std::time::Duration;

const ADDRESS: &str = "https://quiet-fake-name.trycloudflare.com";

fn main() {
    let mut args = std::env::args();
    // Not `current_exe`, which follows links.
    let program = args.next().unwrap();
    let here = Path::new(&program).parent().unwrap();
    // The system lets go of the lock when this process ends, however it ends. Shared: two of us can run at once.
    let running = File::create(here.join("running")).unwrap();
    running.lock_shared().unwrap();
    fs::write(here.join("args"), args.collect::<Vec<_>>().join(" ")).unwrap();

    match fs::read_to_string(here.join("behave")).unwrap().as_str() {
        behaviour @ ("good" | "all night") => {
            eprintln!(
                "2026-01-01T00:00:00Z INF Requesting new quick Tunnel on trycloudflare.com..."
            );
            eprintln!("2026-01-01T00:00:00Z INF |  {ADDRESS}  |");
            eprintln!("2026-01-01T00:00:00Z INF Registered tunnel connection connIndex=0");
            if behaviour == "all night" {
                sleep(Duration::from_secs(24 * 60 * 60));
            }
        }
        "talkative" => {
            println!("{ADDRESS}");
            for _ in 0..4000 {
                eprintln!("a line long enough to fill the pipe");
            }
            File::create(here.join("done")).unwrap();
        }
        "refused" => {
            eprintln!(
                r#"failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": no such host"#
            );
            exit(1);
        }
        "short" => {
            println!("{ADDRESS}");
            sleep(Duration::from_millis(200));
            exit(0);
        }
        "silent" => {}
        other => panic!("cannot behave like {other:?}"),
    }
    sleep(Duration::from_secs(30));
}

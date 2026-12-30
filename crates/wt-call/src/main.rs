//! A call between the people in a room. `stremiowt-rs` starts it when its user joins the call, tells it on its input
//! who else is there, and closes that input to end it. If this program fails, the film goes on.
//!
//! It is also the relay that the host's program runs for calls where two people can't connect directly.

mod call;
mod camera;
mod codec;
mod controls;
mod layout;
#[cfg(test)]
mod line;
mod memory;
mod microphones;
mod own;
mod person;
mod pictures;
mod quality;
mod relay;
mod show;
mod sound;
mod stats;
mod way;
mod window;
mod wire;

use std::error::Error;
use std::process::ExitCode;
use std::time::Duration;

use tracing_subscriber::EnvFilter;

use crate::pictures::Pictures;

const USAGE: &str = "This is a part of stremiowt-rs, which starts it when you join a call.";

/// How long the end may take. Sound systems, windows and networks can hang, and nobody waits for us any more.
const GOODBYE: Duration = Duration::from_secs(3);

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let relay = match (args.next().as_deref(), args.next()) {
        (Some("relay"), None) => true,
        (Some("call"), None) => false,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    #[cfg(target_os = "linux")]
    if !relay {
        microphones::linux::prepare();
    }
    // Below a warning, iroh writes people's addresses.
    let filter = EnvFilter::try_from_env("STREMIOWT_CALL_LOG").unwrap_or_else(|_| "error".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(error) => {
            ends(&Err(error.into()));
            return ExitCode::FAILURE;
        }
    };
    let pictures = Pictures::default();
    let work = runtime.spawn({
        let pictures = pictures.clone();
        async move {
            // On its own, so that even a bug in it comes back here.
            let result = match relay {
                true => tokio::spawn(relay::run()).await,
                false => tokio::spawn(call::run(pictures.clone())).await,
            };
            let result = result.unwrap_or_else(|error| Err(error.into()));
            ends(&result);
            pictures.end();
            result.is_ok()
        }
    });
    window::follow(&runtime, &pictures);
    let is_well = runtime.block_on(work).unwrap_or(false);
    runtime.shutdown_timeout(GOODBYE / 2);
    ExitCode::from(u8::from(!is_well))
}

/// Says why, and makes sure that it really ends.
fn ends(result: &Result<(), Box<dyn Error + Send + Sync>>) {
    if let Err(error) = result {
        wire::say(&wire::Is::Error {
            what: error.to_string(),
        });
    }
    #[cfg(target_os = "linux")]
    microphones::linux::finish();
    std::thread::spawn(|| {
        std::thread::sleep(GOODBYE);
        std::process::exit(1);
    });
}

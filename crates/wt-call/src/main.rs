//! A call between the people in a room. `stremiowt-rs` starts it when its user joins the call, tells it on its input
//! who else is there, and closes that input to end it. If this program fails, the film goes on.
//!
//! It is also the relay that the host's program runs for calls where two people can't connect directly.

mod call;
mod person;
mod relay;
mod sound;
mod way;
mod wire;

use std::process::ExitCode;
use std::time::Duration;

use tracing_subscriber::EnvFilter;

const USAGE: &str = "This is a part of stremiowt-rs, which starts it when you join a call.";

/// How long the end may take. Sound systems and networks can hang, and nobody waits for us any more.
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
    let result = match &runtime {
        Ok(runtime) => runtime.block_on(async {
            match relay {
                true => relay::run().await,
                false => call::run().await,
            }
        }),
        Err(error) => Err(error.to_string().into()),
    };
    if let Err(error) = &result {
        wire::say(&wire::Is::Error {
            what: error.to_string(),
        });
    }
    std::thread::spawn(|| {
        std::thread::sleep(GOODBYE);
        std::process::exit(1);
    });
    if let Ok(runtime) = runtime {
        runtime.shutdown_timeout(GOODBYE / 2);
    }
    ExitCode::from(u8::from(result.is_err()))
}

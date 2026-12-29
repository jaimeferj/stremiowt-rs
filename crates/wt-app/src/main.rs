//! `stremiowt-rs`. What it does is in `docs/APP.md`.

use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    wt_app::linux::run(wt_app::linux::connect, wt_stremio::ours_is_open, |_| {})
}

#[cfg(not(target_os = "linux"))]
fn main() -> ExitCode {
    eprintln!("stremiowt-rs only runs on Linux for now.");
    ExitCode::FAILURE
}

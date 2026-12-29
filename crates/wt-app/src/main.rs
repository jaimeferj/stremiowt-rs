//! `stremiowt-rs`. What it does is in `docs/APP.md`.

use std::process::ExitCode;

fn main() -> ExitCode {
    wt_app::run(wt_app::connect, wt_app::ours_is_open, |_| {})
}

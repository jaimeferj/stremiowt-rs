//! The smoke test: whether the whole program works, from sitting down until going home. Start it with `interop/evening.sh`.

#[cfg(target_os = "linux")]
mod story;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    story::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("only for Linux");
}

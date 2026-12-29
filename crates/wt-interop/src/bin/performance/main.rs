//! Measures the whole program, as it is released. Start it with `interop/performance.sh`; `docs/PERFORMANCE.md` says what the
//! numbers mean.

#[cfg(target_os = "linux")]
mod measure;
#[cfg(target_os = "linux")]
mod people;
#[cfg(target_os = "linux")]
mod runs;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    runs::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("only for Linux");
}

//! Our program in `interop/side-by-side.sh` until `wt-app` has these two commands: it can only be installed and removed.
#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use std::io::{IsTerminal, stdin, stdout};
    use wt_install::{Consent, Places, Program, install, uninstall};

    let words: Vec<String> = std::env::args().skip(1).collect();
    let has = |word: &str| words.iter().any(|w| w == word);
    match words.first().map(String::as_str) {
        Some("install") => {
            let program = Program {
                file: "/proc/self/exe".as_ref(),
                icon: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            };
            install(&Places::of_the_user()?, &program, &mut stdout())
        }
        Some("uninstall") => {
            let mut answers = stdin().lock();
            let consent = if has("--yes") {
                Consent::Given
            } else if answers.is_terminal() {
                Consent::Ask(&mut answers)
            } else {
                Consent::NobodyThere
            };
            uninstall(
                &Places::of_the_user()?,
                has("--everything"),
                consent,
                &mut stdout(),
            )
        }
        _ => {
            println!("stremiowt-rs, a stand-in");
            Ok(())
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}

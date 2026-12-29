//! `install` and `uninstall`. `wt-install` does the work; here is what it gets, and when it may.
//! In English, like the help.

use std::env;
use std::io::{self, IsTerminal, stdin, stdout};

use wt_i18n::Texts;
use wt_install::{CALL, Consent, Program};

use super::paths::Places;
use super::socket::{self, Role};
use super::terminal::say;

pub async fn install() -> Result<(), String> {
    let call = env::current_exe()
        .map(|us| us.with_file_name(CALL))
        .ok()
        .filter(|call| call.is_file());
    let program = Program {
        file: "/proc/self/exe".as_ref(),
        call: call.as_deref(),
        icon: include_str!("../../linux/stremiowt-rs.svg"),
        menu: include_str!("../../linux/stremiowt-rs.desktop"),
    };
    let places = wt_install::Places::of_the_user()?;
    wt_install::install(&places, &program, &mut stdout())?;
    if let Err(e) = wt_stremio::Stremio::find().await {
        say(&format!("\n{}", Texts::new("en").t(e.text())));
    }
    Ok(())
}

pub async fn uninstall(
    ours_is_open: fn() -> io::Result<bool>,
    yes: bool,
    everything: bool,
) -> Result<(), String> {
    // Before the lock, which would be the administrator's.
    let places = wt_install::Places::of_the_user()?;
    let refused = |why: &str| format!("Nothing was removed: {why}");
    // Nobody can start the program from here on, not even while the question waits for its answer.
    let _lock = match socket::role(&Places::of_the_user()?, false).await {
        Ok(Role::Nothing(lock)) => lock,
        Ok(_) => {
            return Err(refused(
                "stremiowt-rs is running. This ends it: stremiowt-rs quit",
            ));
        }
        Err(e) => return Err(refused(&e.to_string())),
    };
    // With --everything, the folder goes in which its server writes.
    match ours_is_open() {
        Ok(false) => {}
        Ok(true) => {
            return Err(refused(
                "the Stremio that stremiowt-rs opened is still open. Close it first.",
            ));
        }
        Err(e) => {
            return Err(refused(&format!(
                "cannot tell whether our Stremio is open: {e}"
            )));
        }
    }

    let mut answers = stdin().lock();
    let consent = if yes {
        Consent::Given
    } else if answers.is_terminal() {
        Consent::Ask(&mut answers)
    } else {
        Consent::NobodyThere
    };
    wt_install::uninstall(&places, everything, consent, &mut stdout())
}

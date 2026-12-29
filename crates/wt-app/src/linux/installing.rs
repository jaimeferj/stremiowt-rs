//! `install` and `uninstall`. `wt-install` does the work; here is what it gets, and when it may.
//! In English, like the help.

use std::io::{self, IsTerminal, stdin, stdout};

use wt_i18n::Texts;
use wt_install::{Consent, Program};

use super::paths::Places;
use super::socket::{self, Role};
use super::terminal::say;

pub async fn install() -> Result<(), String> {
    let program = Program {
        file: "/proc/self/exe".as_ref(),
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
    let door = match socket::role(&Places::of_the_user()?, true).await {
        Ok(Role::Program(door)) => door,
        Ok(_) => {
            return Err(refused(
                "stremiowt-rs is running. This ends it: stremiowt-rs quit",
            ));
        }
        Err(e) => return Err(refused(&e.to_string())),
    };
    // Its server would go on writing in the folder that goes.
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
    let result = wt_install::uninstall(&places, everything, consent, &mut stdout());
    door.close();
    result
}

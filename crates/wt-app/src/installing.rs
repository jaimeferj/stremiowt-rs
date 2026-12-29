//! `install` and `uninstall`. `wt-install` does the work; here is what it gets, and when it may.
//! In English, like the help.

use std::io::{self, IsTerminal, stdin, stdout};

use wt_i18n::Texts;
use wt_install::{Consent, yes_in};

use crate::only_one::{self, Role};
use crate::system::{self, Places};
use crate::terminal::say;

pub async fn install() -> Result<(), String> {
    let program = system::this_program().map_err(|e| e.to_string())?;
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
    is_read: bool,
) -> Result<(), String> {
    // Before the lock, which would be the administrator's.
    let installed = wt_install::Places::of_the_user()?;
    let places = Places::of_the_user()?;
    let refused = |why: &str| format!("Nothing was removed: {why}");
    // Nobody can start the program from here on, not even while the question waits for its answer.
    let lock = match only_one::role(&places, false).await {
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

    let mut in_the_terminal = |_: &str| yes_in(&mut stdin().lock(), &mut stdout());
    let mut in_a_window;
    let consent = if yes {
        Consent::Given
    } else if stdin().is_terminal() {
        Consent::Ask(&mut in_the_terminal)
    } else if let (Some(ask), false) = (system::ASK, is_read) {
        in_a_window = move |text: &str| ask(&format!("{text}\nRemove it?"));
        Consent::Ask(&mut in_a_window)
    } else {
        Consent::NobodyThere
    };
    let result = wt_install::uninstall(&installed, everything, consent, &mut stdout());
    system::leave(&places, lock);
    result
}

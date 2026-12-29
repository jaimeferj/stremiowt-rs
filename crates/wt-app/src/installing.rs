//! `install` and `uninstall`. `wt-install` does the work; here is what it gets, and when it may.
//! In English, like the help.

use std::fs::File;
use std::io::{self, IsTerminal, stdin, stdout};

use wt_i18n::Texts;
use wt_install::{Consent, yes_in};

use crate::only_one::{self, Role};
use crate::system::{self, Places};
use crate::terminal::say;

pub async fn install() -> Result<(), String> {
    let program = system::this_program().map_err(|e| e.to_string())?;
    let installed = wt_install::Places::of_the_user()?;
    let _alone = alone(&installed)?;
    wt_install::install(&installed, &program, &mut stdout())?;
    system::menu_changed(&installed).await;
    if let Err(e) = wt_stremio::Stremio::find().await {
        say(&format!("\n{}", Texts::new("en").t(e.text())));
    }
    Ok(())
}

/// Nobody else installs or removes it until this is dropped. It is not the program's lock: a newer version can come while
/// the old one runs.
fn alone(places: &wt_install::Places) -> Result<File, String> {
    (places.alone().map_err(|e| e.to_string())?)
        .ok_or_else(|| "it is being installed or removed already, try again after that".to_owned())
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
    let _alone = alone(&installed).map_err(|why| refused(&why))?;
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
    wt_install::uninstall(&installed, everything, consent, &mut stdout())?;
    system::menu_changed(&installed).await;
    system::leave(&places, lock);
    Ok(())
}

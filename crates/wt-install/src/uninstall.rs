use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::files::{at, failed, remove, say, size, space};
use crate::system::{self, Places};

/// In our data folder, what the program makes or downloads again by itself, on either system. The person made the rest, or
/// we don't know it.
const MADE_AGAIN: [&str; 5] = [
    "stremiowt-rs.log",
    "cloudflared",
    "cloudflared.exe",
    "cloudflared.part",
    "genres.json",
];

/// Whether the person agrees to what goes.
pub enum Consent<'a> {
    /// They said so when they typed the command.
    Given,
    /// Gets what goes and what stays, and tells whether that is fine. In a terminal the person has just read it:
    /// [`yes_in`].
    Ask(&'a mut dyn FnMut(&str) -> io::Result<bool>),
    /// A script, for instance.
    NobodyThere,
}

/// Asks in a terminal.
pub fn yes_in(answers: &mut dyn BufRead, out: &mut dyn Write) -> io::Result<bool> {
    write!(out, "Remove it? [y/N] ")?;
    out.flush()?;
    let mut answer = String::new();
    answers.read_line(&mut answer)?;
    Ok(["y", "yes"].contains(&answer.trim().to_lowercase().as_str()))
}

/// One thing of ours, and how it goes.
pub(crate) struct Thing {
    pub text: String,
    pub remove: Box<dyn FnOnce() -> Result<(), String>>,
}

impl Thing {
    /// A file or a folder. `what` says more about it, if its name is not enough.
    pub fn at(path: PathBuf, what: &str) -> Option<Thing> {
        Thing::new(path, what, remove)
    }

    /// `None` if it is not there.
    pub fn new(
        path: PathBuf,
        what: &str,
        remove: impl FnOnce(&Path) -> io::Result<()> + 'static,
    ) -> Option<Thing> {
        path.symlink_metadata().ok()?;
        let more = if what.is_empty() { "" } else { ": " };
        Some(Thing {
            text: format!("{} ({}{more}{what})", path.display(), size(space(&path))),
            remove: Box::new(move || remove(&path).map_err(at(&path))),
        })
    }
}

/// `everything`: also the settings and what else the person made. The error is what to tell the person: something is still
/// there that they wanted to remove.
pub fn uninstall(
    places: &Places,
    everything: bool,
    consent: Consent,
    out: &mut dyn Write,
) -> Result<(), String> {
    let Plan { goes, stays } = Plan::of(places, everything)?;
    let mut text = String::new();
    for (title, things) in [
        ("This goes:\n", &goes),
        ("This stays, and --everything removes it too:\n", &stays),
    ] {
        if !things.is_empty() {
            text += title;
            text.extend(things.iter().map(|thing| format!("  {}\n", thing.text)));
        }
    }
    if goes.is_empty() {
        remove_empty_folders(places);
        return say(out, &(text + "There is nothing to remove.\n"));
    }
    say(out, &text)?;
    match consent {
        Consent::Given => {}
        Consent::Ask(is_fine) => {
            if !is_fine(&text).map_err(|e| e.to_string())? {
                return Err("Nothing was removed.".into());
            }
        }
        Consent::NobodyThere => {
            return Err(
                "Nothing was removed: nobody can answer here. With --yes it does not ask.".into(),
            );
        }
    }

    let left: Vec<String> = (goes.into_iter())
        .filter_map(|thing| (thing.remove)().err())
        .collect();
    remove_empty_folders(places);
    if left.is_empty() {
        say(out, "Removed.\n")
    } else {
        Err(format!(
            "Not everything could be removed:\n{}",
            left.join("\n")
        ))
    }
}

struct Plan {
    goes: Vec<Thing>,
    stays: Vec<Thing>,
}

impl Plan {
    /// Only what is there.
    fn of(places: &Places, everything: bool) -> Result<Plan, String> {
        let mut goes = places.things();
        let mut stays = Vec::new();
        let data = places.data();
        let files = inside(data)?;
        if everything {
            // The folder of somebody who has it on another disk is a link.
            if data.is_symlink() || !files.is_empty() {
                goes.extend(Thing::new(data.to_owned(), "", |data| {
                    if data.is_symlink() {
                        return remove(data);
                    }
                    for file in inside(data).map_err(io::Error::other)? {
                        remove(&file)?;
                    }
                    Ok(())
                }));
            }
            return Ok(Plan { goes, stays });
        }
        for file in files {
            let name = file.file_name().unwrap_or_default();
            let to = match MADE_AGAIN.iter().any(|made| name == *made) {
                true => &mut goes,
                false => &mut stays,
            };
            to.extend(Thing::at(file, ""));
        }
        Ok(Plan { goes, stays })
    }
}

/// What is in our data folder.
fn inside(data: &Path) -> Result<Vec<PathBuf>, String> {
    let files = match fs::read_dir(data) {
        Ok(files) => files,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(data, e)),
    };
    let mut inside = Vec::new();
    for file in files {
        let file = file.map_err(at(data))?;
        // Whoever called us has them open, and takes them away.
        if !system::IN_USE.iter().any(|name| file.file_name() == *name) {
            inside.push(file.path());
        }
    }
    inside.sort();
    Ok(inside)
}

/// Ours, but only those with nothing in them any more.
fn remove_empty_folders(places: &Places) {
    for folder in places.folders() {
        // Windows would remove a link to a folder whatever is in there.
        if !folder.is_symlink() {
            let _ = fs::remove_dir(folder);
        }
    }
}

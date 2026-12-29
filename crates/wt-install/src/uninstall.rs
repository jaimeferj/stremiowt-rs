use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::files::{about, at, failed, is_file, is_nothing, remove, say, size, walk};
use crate::system::{self, Places, Which};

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
    /// Its path, if it is a file or a folder.
    pub name: String,
    /// More for the person who reads it.
    pub about: String,
    /// All that is in it: other files can take their names, or come in.
    pub which: BTreeSet<Which>,
    /// Whether that is all, or where we could not look.
    pub seen: Result<(), String>,
    pub remove: Box<dyn FnOnce() -> Result<(), String>>,
}

impl PartialEq for Thing {
    fn eq(&self, other: &Thing) -> bool {
        self.name == other.name && self.which == other.which
    }
}

impl Thing {
    /// Those of them that are there.
    pub fn files<const N: usize>(paths: [PathBuf; N]) -> Result<Vec<Thing>, String> {
        let mut files = Vec::new();
        for path in paths {
            if is_file(&path)? {
                files.push(Thing::at(path, "", remove));
            }
        }
        Ok(files)
    }

    /// `what` says more about it, if its name is not enough.
    fn at(
        path: PathBuf,
        what: &str,
        remove: impl FnOnce(&Path) -> io::Result<()> + 'static,
    ) -> Thing {
        let (mut bytes, mut which) = (0, BTreeSet::new());
        let seen = walk(&path, &mut |file, about| {
            bytes += system::on_the_disk(about);
            which.insert(system::which(file, about));
        });
        Thing {
            name: path.display().to_string(),
            about: format!(" ({}{what})", size(bytes)),
            which,
            seen,
            remove: Box::new(move || remove(&path).map_err(at(&path))),
        }
    }
}

/// `everything`: also the settings and what else the person made, and what our Stremio's server keeps, its settings with it.
/// The error is what to tell the person: something is still there that they wanted to remove.
pub fn uninstall(
    places: &Places,
    everything: bool,
    consent: Consent,
    out: &mut dyn Write,
) -> Result<(), String> {
    if let (true, Some(why)) = (everything, system::NOT_EVERYTHING) {
        return Err(format!("Nothing was removed: {why}"));
    }
    let plan = Plan::of(places, everything)?;
    let mut text = String::new();
    for (title, things) in [
        ("This goes:\n", &plan.goes),
        (system::THIS_STAYS, &plan.stays),
    ] {
        if !things.is_empty() {
            text += title;
            text.extend((things.iter()).map(|thing| format!("  {}{}\n", thing.name, thing.about)));
        }
    }
    if plan.goes.is_empty() {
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
    // The question can wait for hours.
    if Plan::of(places, everything)? != plan {
        return Err("Nothing was removed: the files changed meanwhile. Try again.".into());
    }

    let left: Vec<String> = (plan.goes.into_iter())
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

#[derive(PartialEq)]
struct Plan {
    goes: Vec<Thing>,
    stays: Vec<Thing>,
}

impl Plan {
    /// Only what is there.
    fn of(places: &Places, everything: bool) -> Result<Plan, String> {
        let data = places.data();
        let films = places.films();
        // The folders from which something goes.
        let mut folders = vec![data];
        folders.extend(films.filter(|_| everything));
        if let Some((link, folder)) = link_into(places, &folders)? {
            return Err(format!(
                "Nothing was removed: {} is a link into {}, so what is there may not be ours. Remove that link first.",
                link.display(),
                folder.display()
            ));
        }
        let mut goes = places.things()?;
        let mut stays = Vec::new();
        if data.is_symlink() {
            // What it leads to may be somebody else's.
            let link = Thing::at(data.to_owned(), "", remove);
            if everything { &mut goes } else { &mut stays }.push(link);
        } else {
            let files = inside(data)?;
            if !everything {
                for file in files {
                    let name = file.file_name().unwrap_or_default();
                    let is_known = MADE_AGAIN.iter().any(|made| name == *made) && is_file(&file)?;
                    if is_known { &mut goes } else { &mut stays }.push(Thing::at(file, "", remove));
                }
            } else if !files.is_empty() {
                goes.push(Thing::at(data.to_owned(), "", |data| {
                    for file in inside(data).map_err(io::Error::other)? {
                        remove(&file)?;
                    }
                    Ok(())
                }));
            }
        }
        if let Some(films) = films
            && about(films)?.is_some()
        {
            let what = ": films that our Stremio kept to play them, and its server's settings";
            let films = Thing::at(films.to_owned(), what, remove);
            if everything { &mut goes } else { &mut stays }.push(films);
        }
        // Of something that stays, it does not matter.
        for thing in &goes {
            thing.seen.clone()?;
        }
        Ok(Plan { goes, stays })
    }
}

/// A link into one of these folders of ours, where others have theirs, and that folder. Whoever made it, the original for
/// instance, has files there. It can be in place of their whole folder, or of one file in it.
fn link_into(places: &Places, folders: &[&Path]) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let mut real = Vec::new();
    for folder in folders {
        // Where one of ours is itself a link, nothing behind it goes.
        if about(folder)?.is_some_and(|about| !about.is_symlink()) {
            real.push(folder.canonicalize().map_err(at(folder))?);
        }
    }
    let shared = places.shared();
    for dir in shared.iter().chain(places.theirs()) {
        let files = match fs::read_dir(dir) {
            Err(e) if is_nothing(&e) => continue,
            files => files.map_err(at(dir))?,
        };
        for file in files {
            let path = file.map_err(at(dir))?.path();
            let is_ours = path == places.data() || Some(path.as_path()) == places.films();
            if !about(&path)?.is_some_and(|about| about.is_symlink()) || is_ours {
                continue;
            }
            let to = match path.canonicalize() {
                Ok(to) => to,
                // It leads to nothing, or it is anything of the person's, to a disk of somebody else for instance.
                Err(e) if is_nothing(&e) || shared.contains(dir) => continue,
                Err(e) => return Err(failed(&path, e)),
            };
            if let Some(folder) = real.iter().find(|folder| to.starts_with(folder)) {
                return Ok(Some((path, folder.clone())));
            }
        }
    }
    Ok(None)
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
    let films = places.films().and_then(|dir| dir.canonicalize().ok());
    for folder in places.folders() {
        // An unusual `XDG_DATA_HOME` can make it the server's, which stays.
        let is_films = films.is_some() && folder.canonicalize().ok() == films;
        // Windows would remove a link to a folder whatever is in there.
        if !is_films && !folder.is_symlink() {
            let _ = fs::remove_dir(folder);
        }
    }
}

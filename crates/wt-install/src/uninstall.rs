use std::collections::BTreeSet;
use std::fs::{self, Metadata};
use std::io::{self, BufRead, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::install::say;
use crate::{Places, at, failed, unfinished};

/// In our data folder, what the program makes or downloads again by itself. The person made the rest, or we don't know it.
const MADE_AGAIN: [&str; 4] = [
    "stremiowt-rs.log",
    "cloudflared",
    "cloudflared.part",
    "genres.json",
];
/// Also there, and the person's.
const SETTINGS: [&str; 3] = ["settings.json", "roulette.json", "roulette-list.json"];

/// Whether the person agrees to what goes.
pub enum Consent<'a> {
    /// They said so when they typed the command.
    Given,
    /// Their terminal.
    Ask(&'a mut dyn BufRead),
    /// A script, for instance.
    NobodyThere,
}

/// `everything`: also the settings and what else the person made. The error is what to tell the person: something is still
/// there that they wanted to remove.
pub fn uninstall(
    places: &Places,
    everything: bool,
    consent: Consent,
    out: &mut dyn Write,
) -> Result<(), String> {
    let plan = Plan::of(places, everything)?;
    let Plan { goes, stays, .. } = &plan;
    if !goes.is_empty() {
        say(out, "This goes:\n")?;
        for path in goes {
            say(out, &line(path, path == &places.server))?;
        }
    }
    if !stays.is_empty() {
        say(out, "This stays, and --everything removes it too:\n")?;
        for path in stays {
            say(out, &line(path, false))?;
        }
    }
    if goes.is_empty() {
        return say(out, "There is nothing to remove.\n");
    }
    match consent {
        Consent::Given => {}
        Consent::Ask(answers) => {
            say(out, "Remove it? [y/N] ")?;
            let mut answer = String::new();
            answers.read_line(&mut answer).map_err(|e| e.to_string())?;
            if !["y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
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

    let left: Vec<String> = goes.iter().filter_map(|path| remove(path).err()).collect();
    // Ours, but only when nothing of the person is in it any more.
    if stays.is_empty() {
        let _ = fs::remove_dir(&places.data);
    }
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
    goes: Vec<PathBuf>,
    /// Device, number and last change of each file that goes, also in the folders: another one can take its name, or come in.
    which: BTreeSet<(u64, u64, i64, i64)>,
    stays: Vec<PathBuf>,
}

impl Plan {
    /// Only what is there.
    fn of(places: &Places, everything: bool) -> Result<Plan, String> {
        if !everything && has_settings(places) {
            return Err(format!(
                "Nothing was removed: your settings are in the folder with the films, {}. --everything removes both.",
                places.server.display()
            ));
        }
        if let Some((link, folder)) = link_into(places)? {
            return Err(format!(
                "Nothing was removed: {} is a link into {}, so what is there may not be ours. Remove that link first.",
                link.display(),
                folder.display()
            ));
        }
        // The menu entry first: if something fails later, no entry leads to nothing.
        let mut goes = Vec::new();
        for file in [&places.menu, &places.icon, &places.program()] {
            goes.extend([file.clone(), unfinished(file)]);
        }
        goes.retain(|path| is_file(path));
        let mut folders = vec![places.server.clone()];
        let mut stays = Vec::new();
        if everything {
            folders.push(places.data.clone());
        } else if places.data.is_symlink() {
            // What it leads to may be somebody else's.
            stays.push(places.data.clone());
        } else {
            match fs::read_dir(&places.data) {
                Ok(files) => {
                    for file in files {
                        let file = file.map_err(at(&places.data))?;
                        let is_known = MADE_AGAIN.iter().any(|name| file.file_name() == *name);
                        if is_known && is_file(&file.path()) {
                            goes.push(file.path());
                        } else {
                            stays.push(file.path());
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(failed(&places.data, e)),
            }
            stays.sort();
        }
        folders.retain(|path| path.symlink_metadata().is_ok());
        goes.extend(folders);
        let mut which = BTreeSet::new();
        for path in &goes {
            walk(path, &mut |about| {
                which.insert((about.dev(), about.ino(), about.ctime(), about.ctime_nsec()));
            });
        }
        Ok(Plan { goes, which, stays })
    }
}

/// Whether the settings would go with the films: `XDG_DATA_HOME` leads there, or did when the program ran.
fn has_settings(places: &Places) -> bool {
    let Ok(server) = places.server.canonicalize() else {
        return false;
    };
    let data = places.data.canonicalize();
    data.is_ok_and(|data| data.starts_with(&server))
        || SETTINGS.iter().any(|name| is_file(&server.join(name)))
}

/// A link into one of our folders, where others have theirs, and that folder. Whoever made it, the original for instance, has
/// files there.
fn link_into(places: &Places) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let ours = [&places.data, &places.server];
    // Where one of ours is itself a link, nothing behind it goes.
    let real = ours.iter().filter(|folder| !folder.is_symlink());
    let real: Vec<PathBuf> = real
        .filter_map(|folder| folder.canonicalize().ok())
        .collect();
    for dir in &places.others {
        let files = match fs::read_dir(dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            files => files.map_err(at(dir))?,
        };
        for file in files {
            let path = file.map_err(at(dir))?.path();
            if !path.is_symlink() || ours.contains(&&path) {
                continue;
            }
            let Ok(to) = path.canonicalize() else {
                continue;
            };
            if let Some(folder) = real.iter().find(|folder| to.starts_with(folder)) {
                return Ok(Some((path, folder.clone())));
            }
        }
    }
    Ok(None)
}

/// We only put files at these places: a folder there is somebody else's.
fn is_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|about| !about.is_dir())
}

/// A link goes, and what it leads to stays.
fn remove(path: &Path) -> Result<(), String> {
    let removed = path.symlink_metadata().and_then(|about| {
        if about.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    });
    match removed {
        // It went with another one.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed.map_err(at(path)),
    }
}

fn line(path: &Path, is_server: bool) -> String {
    let what = if is_server {
        ": films that our Stremio kept to play them"
    } else {
        ""
    };
    format!("  {} ({}{what})\n", path.display(), size(space(path)))
}

/// What it takes on the disk. A film that is only half there has the size of a whole one.
fn space(path: &Path) -> u64 {
    let mut blocks = 0;
    walk(path, &mut |about| blocks += about.blocks());
    blocks * 512
}

/// This one, and all that is in it. What cannot be read is left out.
fn walk(path: &Path, see: &mut dyn FnMut(&Metadata)) {
    let Ok(about) = path.symlink_metadata() else {
        return;
    };
    see(&about);
    if about.is_dir() {
        for file in fs::read_dir(path).into_iter().flatten().flatten() {
            walk(&file.path(), see);
        }
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} kB", bytes.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{} MB", bytes.div_ceil(1_000_000)),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        for (bytes, text) in [
            (0, "0 kB"),
            (4096, "5 kB"),
            (999_999, "1000 kB"),
            (38_200_000, "39 MB"),
            (2_147_483_648, "2.1 GB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }
}

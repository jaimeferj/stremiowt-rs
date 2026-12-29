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

/// Whether the person agrees to what goes.
pub enum Consent<'a> {
    /// They said so when they typed the command.
    Given,
    /// Their terminal.
    Ask(&'a mut dyn BufRead),
    /// A script, for instance.
    NobodyThere,
}

/// `everything`: also the settings and what else the person made, and what our Stremio's server keeps, its settings with it.
/// The error is what to tell the person: something is still there that they wanted to remove.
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
            say(out, &line(path, path == &places.server))?;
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
    // Ours, but it only goes when nothing is in it any more. An unusual `XDG_DATA_HOME` can make it the server's, which stays.
    if places.data.canonicalize().ok() != places.server.canonicalize().ok() {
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
        // The folders from which something goes.
        let folders = [&places.data, &places.server];
        let folders = &folders[..if everything { 2 } else { 1 }];
        if let Some((link, folder)) = link_into(places, folders)? {
            return Err(format!(
                "Nothing was removed: {} is a link into {}, so what is there may not be ours. Remove that link first.",
                link.display(),
                folder.display()
            ));
        }
        // The menu entry first: if something fails later, no entry leads to nothing.
        let mut goes = Vec::new();
        for file in [
            &places.menu,
            &places.icon,
            &places.program(),
            &places.call(),
        ] {
            for file in [file.clone(), unfinished(file)] {
                if is_file(&file)? {
                    goes.push(file);
                }
            }
        }
        let mut stays = Vec::new();
        if everything {
            for folder in folders {
                if about(folder)?.is_some() {
                    goes.push(folder.to_path_buf());
                }
            }
        } else if places.data.is_symlink() {
            // What it leads to may be somebody else's.
            stays.push(places.data.clone());
        } else {
            match fs::read_dir(&places.data) {
                Ok(files) => {
                    for file in files {
                        let file = file.map_err(at(&places.data))?;
                        let is_known = MADE_AGAIN.iter().any(|name| file.file_name() == *name);
                        if is_known && is_file(&file.path())? {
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
        if !everything && about(&places.server)?.is_some() {
            stays.push(places.server.clone());
        }
        let mut which = BTreeSet::new();
        for path in &goes {
            walk(path, &mut |about| {
                which.insert((about.dev(), about.ino(), about.ctime(), about.ctime_nsec()));
            })?;
        }
        Ok(Plan { goes, which, stays })
    }
}

/// A link into one of these folders of ours, where others have theirs, and that folder. Whoever made it, the original for
/// instance, has files there. It can be in place of their whole folder, or of one file in it.
fn link_into(places: &Places, folders: &[&PathBuf]) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let mut real = Vec::new();
    for folder in folders {
        // Where one of ours is itself a link, nothing behind it goes.
        if about(folder)?.is_some_and(|about| !about.is_symlink()) {
            real.push(folder.canonicalize().map_err(at(folder))?);
        }
    }
    for dir in places.shared.iter().chain(&places.theirs) {
        let files = match fs::read_dir(dir) {
            Err(e) if is_nothing(&e) => continue,
            files => files.map_err(at(dir))?,
        };
        for file in files {
            let path = file.map_err(at(dir))?.path();
            if !about(&path)?.is_some_and(|about| about.is_symlink())
                || [&places.data, &places.server].contains(&&path)
            {
                continue;
            }
            let to = match path.canonicalize() {
                Ok(to) => to,
                // It leads to nothing, or it is anything of the person's, to a disk of somebody else for instance.
                Err(e) if is_nothing(&e) || places.shared.contains(dir) => continue,
                Err(e) => return Err(failed(&path, e)),
            };
            if let Some(folder) = real.iter().find(|folder| to.starts_with(folder)) {
                return Ok(Some((path, folder.clone())));
            }
        }
    }
    Ok(None)
}

/// We only put files at these places: a folder there is somebody else's.
fn is_file(path: &Path) -> Result<bool, String> {
    Ok(about(path)?.is_some_and(|about| !about.is_dir()))
}

/// Nothing if it is not there. Where we cannot look, it may be there.
fn about(path: &Path) -> Result<Option<Metadata>, String> {
    match path.symlink_metadata() {
        Ok(about) => Ok(Some(about)),
        Err(e) if is_nothing(&e) => Ok(None),
        Err(e) => Err(failed(path, e)),
    }
}

fn is_nothing(e: &io::Error) -> bool {
    [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory].contains(&e.kind())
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
        ": films that our Stremio kept to play them, and its server's settings"
    } else {
        ""
    };
    format!("  {} ({}{what})\n", path.display(), size(space(path)))
}

/// What it takes on the disk. A film that is only half there has the size of a whole one.
fn space(path: &Path) -> u64 {
    let mut blocks = 0;
    // Of something that stays, what cannot be read is left out.
    let _ = walk(path, &mut |about| blocks += about.blocks());
    blocks * 512
}

/// This one, and all that is in it. It goes on after an error, and the first one is the answer.
fn walk(path: &Path, see: &mut dyn FnMut(&Metadata)) -> Result<(), String> {
    let Some(about) = about(path)? else {
        return Ok(());
    };
    see(&about);
    let mut result = Ok(());
    if about.is_dir() {
        for file in fs::read_dir(path).map_err(at(path))? {
            let file = file
                .map_err(at(path))
                .and_then(|file| walk(&file.path(), see));
            result = result.and(file);
        }
    }
    result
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

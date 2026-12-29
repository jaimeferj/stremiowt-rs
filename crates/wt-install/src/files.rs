//! Writing and removing a file, and saying which one it was.

use std::fmt::Display;
use std::fs::{self, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::{CALL, system};

/// A file being written, next to where it will be.
pub fn unfinished(file: &Path) -> PathBuf {
    with(file, ".new")
}

pub fn with(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// All of it or nothing: it is written next to its place and takes the name in one step. A program that is running keeps
/// the file it was started from. `mode` is only for Linux.
pub fn put(file: &Path, mut content: impl Read, mode: u32) -> Result<(), String> {
    let dir = file.parent().expect("a folder of the person");
    fs::create_dir_all(dir).map_err(at(dir))?;
    let new = unfinished(file);
    let written = (|| {
        remove_if_there(&new)?;
        let mut out = system::create(&new, mode)?;
        io::copy(&mut content, &mut out)?;
        out.sync_all()?;
        // Windows gives no other name to a file that somebody has open.
        drop(out);
        system::take_the_place(&new, file)
    })();
    written.map_err(|e| {
        let _ = fs::remove_file(&new);
        failed(file, e)
    })
}

/// A link goes, and what it leads to stays.
pub fn remove(path: &Path) -> io::Result<()> {
    let removed = path.symlink_metadata().and_then(|about| {
        if about.is_dir() {
            fs::remove_dir_all(path)
        } else {
            system::remove_file_or_link(path)
        }
    });
    match removed {
        // It went with another one.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

pub fn remove_if_there(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// We only put files at these places: a folder there is somebody else's.
pub fn is_file(path: &Path) -> Result<bool, String> {
    Ok(about(path)?.is_some_and(|about| !about.is_dir()))
}

/// Nothing if it is not there. Where we cannot look, it may be there.
pub fn about(path: &Path) -> Result<Option<Metadata>, String> {
    match path.symlink_metadata() {
        Ok(about) => Ok(Some(about)),
        Err(e) if is_nothing(&e) => Ok(None),
        Err(e) => Err(failed(path, e)),
    }
}

pub fn is_nothing(e: &io::Error) -> bool {
    [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory].contains(&e.kind())
}

/// This one, and all that is in it. It goes on after an error, and the first one is the answer.
pub fn walk(path: &Path, see: &mut dyn FnMut(&Path, &Metadata)) -> Result<(), String> {
    let Some(about) = about(path)? else {
        return Ok(());
    };
    see(path, &about);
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

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} kB", bytes.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{} MB", bytes.div_ceil(1_000_000)),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

pub fn say(out: &mut dyn Write, text: &str) -> Result<(), String> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())
}

/// For the person, when only the rest was installed. `call` is where the program for calls would be.
pub fn without_calls(call: &Path) -> String {
    let what = if call.symlink_metadata().is_ok() {
        "Still the old"
    } else {
        "Not"
    };
    format!(
        "{what} {CALL}, the program for calls: it was not next to this one. The README says how to build it.\n"
    )
}

pub fn at(file: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e: io::Error| failed(file, e)
}

pub fn failed(file: &Path, why: impl Display) -> String {
    format!("{}: {why}", file.display())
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

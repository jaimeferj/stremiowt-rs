use std::env;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::{CALL, NAME, Places, at, failed, unfinished};

/// What gets installed.
pub struct Program<'a> {
    /// `/proc/self/exe` for the one that is running, which is there even when its file has been replaced or deleted.
    pub file: &'a Path,
    /// The one for calls. It is built apart, and without it all the rest works.
    pub call: Option<&'a Path>,
    /// An SVG.
    pub icon: &'a str,
    /// Its menu entry, with the bare name of the program and of the icon.
    pub menu: &'a str,
}

/// Also puts a newer version in the place of an older one.
pub fn install(places: &Places, program: &Program, out: &mut dyn Write) -> Result<(), String> {
    let target = places.program();
    let update = target.symlink_metadata().is_ok();
    let menu = menu_entry(program.menu, &target, &places.icon)?;

    let open = |file| File::open(file).map_err(at(file));
    let file = open(program.file)?;
    if let Some(call) = program.call {
        put(&places.call(), open(call)?, 0o755)?;
    }
    put(&target, file, 0o755)?;
    put(&places.icon, program.icon.as_bytes(), 0o644)?;
    // Last: a menu entry never leads to something that is not there yet.
    put(&places.menu, menu.as_bytes(), 0o644)?;

    let in_path = env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir == places.bin));
    say(
        out,
        &report(places, update, program.call.is_some(), in_path),
    )
}

fn report(places: &Places, update: bool, with_calls: bool, in_path: bool) -> String {
    let program = places.program();
    let mut text = if update {
        "Installed again. If it is running, that is still the old one: quit it and start it again.\n"
            .to_owned()
    } else {
        String::from(
            "Installed. It is in your applications menu, as \"Watch Together (stremiowt-rs)\".\n",
        )
    };
    text += "These are its files:\n";
    let call = places.call();
    for file in [&program, &places.menu, &places.icon]
        .into_iter()
        .chain(with_calls.then_some(&call))
    {
        text += &format!("  {}\n", file.display());
    }
    if !with_calls {
        let what = if call.symlink_metadata().is_ok() {
            "Still the old"
        } else {
            "Not"
        };
        text += &format!(
            "{what} {CALL}, the program for calls: it was not next to this one. The README says how to build it.\n"
        );
    }
    let command = if in_path {
        NAME.to_owned()
    } else {
        program.display().to_string()
    };
    text += &format!("In a terminal: {command} --help\n");
    if !in_path {
        text += &format!(
            "To type only {NAME}, {} has to be in your PATH. On many systems it is there the next time you log in.\n",
            places.bin.display()
        );
    }
    text + &format!("To remove it: {command} uninstall\n")
}

pub(crate) fn say(out: &mut dyn Write, text: &str) -> Result<(), String> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())
}

/// All of it or nothing: it is written next to its place and takes the name in one step. A program that is running keeps
/// the file it was started from.
fn put(file: &Path, mut content: impl Read, mode: u32) -> Result<(), String> {
    let dir = file.parent().expect("a folder of the person");
    fs::create_dir_all(dir).map_err(at(dir))?;
    let new = unfinished(file);
    let written = (|| {
        match fs::remove_file(&new) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut out = OpenOptions::new()
            .write(true)
            // Never through a link that somebody left there.
            .create_new(true)
            .mode(mode)
            .open(&new)?;
        io::copy(&mut content, &mut out)?;
        // The mode above went through the person's umask.
        out.set_permissions(Permissions::from_mode(mode))?;
        out.sync_all()?;
        fs::rename(&new, file)
    })();
    written.map_err(|e| {
        let _ = fs::remove_file(&new);
        failed(file, e)
    })
}

/// Whole paths in the place of the names: menus often look for programs in a PATH without `~/.local/bin`.
/// <https://specifications.freedesktop.org/desktop-entry-spec/latest/>
fn menu_entry(entry: &str, program: &Path, icon: &Path) -> Result<String, String> {
    let command = escaped(&quoted(text(program)?));
    let (program, icon) = (escaped(text(program)?), escaped(text(icon)?));
    let line = |line: &str| match line.split_once('=') {
        Some(("Exec", words)) => match words.strip_prefix(NAME) {
            Some(rest) => format!("Exec={command}{rest}\n"),
            None => format!("{line}\n"),
        },
        Some(("TryExec", _)) => format!("TryExec={program}\n"),
        Some(("Icon", _)) => format!("Icon={icon}\n"),
        _ => format!("{line}\n"),
    };
    Ok(entry.lines().map(line).collect())
}

fn text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .filter(|path| !path.contains(char::is_control))
        .ok_or_else(|| failed(path, "the menu cannot start a program with such a path"))
}

/// One word of a command line.
fn quoted(word: &str) -> String {
    let mut quoted = String::from("\"");
    for c in word.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted + "\""
}

/// Any value in the file.
fn escaped(value: &str) -> String {
    value.replace('\\', r"\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_odd_characters_can_be_started() {
        let line = |path: &str| {
            let entry = menu_entry("Exec=stremiowt-rs", Path::new(path), Path::new("/i.svg"));
            entry.unwrap().trim_end().to_owned()
        };
        assert_eq!(line("/home/ana/x"), r#"Exec="/home/ana/x""#);
        assert_eq!(line("/home/ana b/x"), r#"Exec="/home/ana b/x""#);
        assert_eq!(line("/100%/x"), r#"Exec="/100%%/x""#);
        assert_eq!(line("/a$b/x"), r#"Exec="/a\\$b/x""#);
        assert_eq!(line(r"/a\b/x"), r#"Exec="/a\\\\b/x""#);
        assert!(menu_entry("", Path::new("/a\nExec=b"), Path::new("/i.svg")).is_err());
    }
}

//! Where things are on Linux.

use std::env;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

pub struct Places {
    /// Settings, log, `cloudflared` and the roulette's files.
    pub data: PathBuf,
    /// Whoever holds the lock on this file is the program. The others are its clients.
    pub lock: PathBuf,
    pub socket: PathBuf,
}

impl Places {
    /// The error is for the person, in English like everything about a system that is not as it should be.
    pub fn of_the_user() -> Result<Places, String> {
        let dir = |name| {
            // The rule for these variables: a path that is not absolute does not count.
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let data = dir("XDG_DATA_HOME")
            .or_else(|| Some(dir("HOME")?.join(".local/share")))
            .ok_or("HOME is not set")?;
        let runtime = dir("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
        Ok(Places {
            data: data.join("stremiowt-rs"),
            lock: runtime.join("stremiowt-rs.lock"),
            socket: runtime.join("stremiowt-rs.sock"),
        })
    }

    /// Only for the user: the log says who watched what with whom.
    ///
    /// It can be a link, to a bigger disk for example, and so can what is in it.
    pub fn make_data_dir(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.data)?;
        self.is_ours()
    }

    /// The original StremioWT has files with the same names, and they are not ours to read or to write. So nothing here may
    /// be a link that leads into one of its folders. A second name of one of its files cannot be told from a file of ours, but
    /// does no harm: whatever we write is a new file in the place of the old one.
    pub fn is_ours(&self) -> io::Result<()> {
        self.refuse_theirs(env::var_os("HOME").map(PathBuf::from).as_deref())
    }

    /// Theirs are where ours would be, and in the usual place whatever `XDG_DATA_HOME` says to us.
    fn refuse_theirs(&self, home: Option<&Path>) -> io::Result<()> {
        let usual = home.map(|home| home.join(".local/share"));
        let theirs: Vec<PathBuf> = (self.data.parent().into_iter())
            .chain(usual.as_deref())
            .flat_map(|dir| ["StremioWT", "stremiowt"].map(|name| dir.join(name)))
            // Not everybody has the original.
            .filter_map(|theirs| theirs.canonicalize().ok())
            .collect();
        let check = |ours: &Path| {
            let real = leads_to(ours).unwrap_or_default();
            match theirs.iter().find(|theirs| real.starts_with(theirs)) {
                Some(theirs) => {
                    let [ours, theirs] = [ours, theirs].map(Path::display);
                    let why = format!("{ours} leads into {theirs}");
                    Err(io::Error::other(why))
                }
                None => Ok(()),
            }
        };
        // First the folder itself, and what is in it only then.
        check(&self.data)?;
        let inside = match fs::read_dir(&self.data) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            inside => inside?,
        };
        for entry in inside {
            check(&entry?.path())?;
        }
        Ok(())
    }
}

/// Writing to a link makes the file it names, so that counts before there is one, however many links are on the way.
fn leads_to(path: &Path) -> Option<PathBuf> {
    let mut at = path.to_owned();
    // The system follows no more than 40 either.
    for _ in 0..=40 {
        if let Ok(real) = at.canonicalize() {
            return Some(real);
        }
        let dir = at.parent()?;
        match fs::read_link(&at) {
            Ok(to) => at = dir.join(to),
            Err(_) => return Some(dir.canonicalize().ok()?.join(at.file_name()?)),
        }
    }
    None
}

/// For someone who has not chosen a name. Without one the program takes a word from the texts.
pub async fn user_name() -> Option<String> {
    let login = ["USER", "LOGNAME"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|login| !login.is_empty()));
    short_name(account().await.as_deref(), login.as_deref())
}

/// Our line of the list of accounts. The system is asked, because `/etc/passwd` does not have those of a company.
async fn account() -> Option<String> {
    let us = fs::metadata("/proc/self").ok()?.uid();
    let getent = Command::new("getent")
        .args(["passwd", &us.to_string()])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    // A company's server may have to be asked, and may not be there. The evening does not wait for that.
    let output = timeout(Duration::from_secs(2), getent).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The first name in the account, else the login. In a company the login can be a number, which tells friends nothing.
fn short_name(account: Option<&str>, login: Option<&str>) -> Option<String> {
    // After the full name there can be a room and telephones: `Ana Example,12,555-0100`.
    let first = account
        .and_then(|line| line.split(':').nth(4)?.split(',').next())
        .and_then(|full| full.split_whitespace().next());
    [first, login]
        .into_iter()
        .flatten()
        .map(without_domain)
        .find(|name| name.chars().any(char::is_alphabetic))
        .map(str::to_owned)
}

/// On a computer of a company the login can be `ana@corp.example` or `CORP\ana`, and where somebody works is not for the room.
fn without_domain(login: &str) -> &str {
    let login = login.rsplit('\\').next().unwrap_or_default();
    login.split('@').next().unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn the_data_folder_is_never_one_of_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let places = Places {
            data: at("share/stremiowt-rs"),
            lock: at("lock"),
            socket: at("socket"),
        };
        places.make_data_dir().unwrap();
        assert_eq!(places.data.metadata().unwrap().mode() & 0o777, 0o700);
        places.make_data_dir().unwrap();

        let (disk, beside, usual) = ("disk", "share/StremioWT/in", "home/.local/share/stremiowt");
        for dir in [disk, beside, usual] {
            fs::create_dir_all(at(dir)).unwrap();
            fs::write(at(dir).join("settings.json"), "{}").unwrap();
        }
        let is_fine = || places.refuse_theirs(Some(&at("home"))).is_ok();
        // The second name is of a file that is not there yet.
        for name in ["settings.json", "roulette.json"] {
            for dir in [disk, beside, usual] {
                let link = places.data.join(name);
                symlink(at(dir).join(name), &link).unwrap();
                assert_eq!(is_fine(), dir == disk, "{name} in {dir}");
                fs::remove_file(&link).unwrap();
            }
        }
        assert!(is_fine());

        // Through a folder where somebody keeps the settings of all their programs.
        fs::create_dir(at("dotfiles")).unwrap();
        for (dir, way) in [(disk, "../disk"), (beside, "../share/StremioWT/in")] {
            let [link, second] = [&places.data, &at("dotfiles")].map(|p| p.join("roulette.json"));
            symlink("../../dotfiles/roulette.json", &link).unwrap();
            symlink(Path::new(way).join("roulette.json"), &second).unwrap();
            assert_eq!(is_fine(), dir == disk, "through another link to {dir}");
            fs::remove_file(&link).unwrap();
            fs::remove_file(&second).unwrap();
        }
        // What cannot be looked at is not fine.
        let set_mode = |mode| fs::set_permissions(&places.data, Permissions::from_mode(mode));
        set_mode(0o300).unwrap();
        assert!(!is_fine() || fs::read_dir(&places.data).is_ok());
        set_mode(0o700).unwrap();

        fs::remove_dir(&places.data).unwrap();
        assert!(is_fine());
        for dir in [disk, beside, "share/StremioWT", usual] {
            symlink(at(dir), &places.data).unwrap();
            assert_eq!(is_fine(), dir == disk, "{dir}");
            fs::remove_file(&places.data).unwrap();
        }
    }

    #[test]
    fn the_default_name_does_not_say_where_somebody_works() {
        for login in ["ana", "ana@corp.example", r"CORP\ana", " ana "] {
            assert_eq!(without_domain(login), "ana", "{login}");
        }
        assert_eq!(without_domain("@corp.example"), "");
    }

    #[test]
    fn the_default_name_is_one_that_friends_know() {
        let with = |full: &str, login| {
            short_name(
                Some(&format!("12345:*:1000:1000:{full}:/home/12345:/bin/sh\n")),
                Some(login),
            )
        };
        for full in ["Zoé Example Example", "Zoé", " Zoé  Example ", "Zoé,12,,"] {
            assert_eq!(with(full, "12345@corp.example").unwrap(), "Zoé", "{full}");
        }
        // Without a full name, or with one that is only the login once more.
        for full in ["", ",,,", "12345", "12345@corp.example"] {
            assert_eq!(with(full, "ana@corp.example").unwrap(), "ana", "{full}");
            assert_eq!(with(full, "12345@corp.example"), None, "{full}");
        }
        assert_eq!(with("zoé@corp.example", "12345").unwrap(), "zoé");
        for nothing in [None, Some(""), Some("not a line of it\n")] {
            assert_eq!(short_name(nothing, Some("ana")).unwrap(), "ana");
            assert_eq!(short_name(nothing, None), None);
        }
    }
}

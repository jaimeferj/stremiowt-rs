//! In the person's own part of Windows, which needs no administrator.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use windows_registry::CURRENT_USER;
use winsafe::prelude::*;
use winsafe::{CoCreateInstance, CoInitializeEx, IPersistFile, IShellLink, IUnknown, co};

use crate::files::{about, at, failed, put, remove_if_there, say, unfinished, with, without_calls};
use crate::uninstall::Thing;
use crate::{CALL, NAME, THEIRS};

pub const CLOUDFLARED: &str = "cloudflared.exe";

/// Of the files in the data folder: who the program is, and how to talk to it.
pub const IN_USE: [&str; 2] = ["stremiowt-rs.lock", "stremiowt-rs.pipe"];

/// A link in the wrong place could make it remove files of others. Whether we would see every kind that Windows has, Wine
/// cannot show.
pub const NOT_EVERYTHING: Option<&str> = Some(
    "--everything is not for Windows. Without it, your settings stay, and it says where they are.",
);
pub const THIS_STAYS: &str = "This stays. If you don't want it either, remove it yourself:\n";

const TITLE: &str = "Watch Together (stremiowt-rs)";
/// What Windows can uninstall, for this person only.
const INSTALLED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// What opens `stremiowt-rs://`, for this person only. `stremiowt://` is the original's.
const LINKS: &str = r"Software\Classes\stremiowt-rs";
const OPENS: &str = r"shell\open\command";
/// What the registry says about a key or a value that does not exist: `ERROR_FILE_NOT_FOUND`.
const NOT_THERE: i32 = 0x8007_0002_u32.cast_signed();

/// Where our things are.
#[derive(Clone, Debug)]
pub struct Places {
    program: PathBuf,
    /// Next to it, the one for calls.
    call: PathBuf,
    /// Settings, log, `cloudflared` and the roulette's files.
    data: PathBuf,
    menu: PathBuf,
    /// Our entry in Windows' list of installed apps.
    entry: String,
    links: String,
    /// The folders of the original and of the streaming server.
    theirs: BTreeSet<PathBuf>,
    /// Where those are, and what else a person has.
    shared: BTreeSet<PathBuf>,
}

impl Places {
    pub fn of_the_user() -> Result<Places, String> {
        let dir = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .ok_or_else(|| format!("{name} is not set"))
        };
        Ok(Places::at(
            &dir("LOCALAPPDATA")?,
            &dir("APPDATA")?,
            INSTALLED,
            LINKS,
        ))
    }

    /// Below `HKEY_CURRENT_USER`, `installed` is the list of installed apps, and `links` what opens ours.
    pub fn at(local: &Path, roaming: &Path, installed: &str, links: &str) -> Places {
        let stremio = roaming.join("stremio");
        // The original's two names are one for Windows.
        let theirs = [local.join(THEIRS[0]), stremio.join("stremio-server")];
        let programs = local.join("Programs").join(NAME);
        Places {
            program: programs.join(format!("{NAME}.exe")),
            call: programs.join(format!("{CALL}.exe")),
            data: local.join(NAME),
            menu: roaming
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(format!("{TITLE}.lnk")),
            entry: format!(r"{installed}\{NAME}"),
            links: links.to_owned(),
            theirs: BTreeSet::from(theirs),
            shared: BTreeSet::from([
                local.into(),
                local.join(r"Programs\Stremio"),
                roaming.into(),
                stremio,
            ]),
        }
    }

    /// Until it is dropped, nobody else installs or removes. None: another one is at work.
    pub fn alone(&self) -> io::Result<Option<File>> {
        let denied = Some(co::ERROR::ACCESS_DENIED.raw() as i32);
        let mut result = self.try_alone();
        for _ in 0..8 {
            if !matches!(&result, Err(error) if error.raw_os_error() == denied) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
            result = self.try_alone();
        }
        result
    }

    fn try_alone(&self) -> io::Result<Option<File>> {
        let ours = self.data.with_extension("installing");
        let made = File::options()
            .create_new(true)
            .write(true)
            .share_mode(0)
            // It goes when we end, however that is: after `uninstall`, nobody would take it away.
            .custom_flags(
                (co::FILE_FLAG::DELETE_ON_CLOSE | co::FILE_FLAG::OPEN_REPARSE_POINT).raw(),
            )
            .open(&ours);
        let file = match made {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => match from_before(&ours) {
                // The other one has ended since.
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                there => there,
            },
            made => made,
        };
        match file {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.raw_os_error() == Some(co::ERROR::SHARING_VIOLATION.raw() as i32) => {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    /// Stremio 5 keeps them in its own folder, for whoever started it.
    pub(crate) fn films(&self) -> Option<&Path> {
        None
    }

    /// The folders of others. A link there is one of their files.
    pub(crate) fn theirs(&self) -> &BTreeSet<PathBuf> {
        &self.theirs
    }

    /// Where the folders of others are. A link there can be one of them, or anything else.
    pub(crate) fn shared(&self) -> &BTreeSet<PathBuf> {
        &self.shared
    }

    /// Only ours: the others have been there before.
    pub(crate) fn folders(&self) -> [&Path; 2] {
        [&self.data, folder_of(&self.program)]
    }

    /// Before anything is written or removed there: a link may lead to a folder of somebody else.
    fn program_folder_is_ours(&self) -> Result<(), String> {
        let folder = folder_of(&self.program);
        match about(folder)? {
            Some(about) if about.is_symlink() => Err(failed(
                folder,
                "this is a link to another folder, so what is there may not be ours. Remove that link first.",
            )),
            _ => Ok(()),
        }
    }

    /// The same for what opens our links: only what starts our program is ours, and what was never finished.
    fn links_are_ours(&self) -> Result<(), String> {
        let command = CURRENT_USER.open(format!(r"{}\{OPENS}", self.links));
        let found = match command.and_then(|command| command.get_string("")) {
            Ok(command) if command.starts_with(&format!("\"{}\" ", self.program.display())) => {
                return Ok(());
            }
            Err(e) if e.code().0 == NOT_THERE => return Ok(()),
            Ok(other) => other,
            Err(e) => e.message(),
        };
        Err(format!(
            r"HKEY_CURRENT_USER\{}: this does not open stremiowt-rs:// links with our program ({found}). Remove that key first.",
            self.links
        ))
    }

    /// What we have outside the data folder. The menu entry first: if something fails later, no entry leads to nothing.
    pub(crate) fn things(&self) -> Result<Vec<Thing>, String> {
        self.program_folder_is_ours()?;
        let mut things = Thing::files([
            unfinished(&self.menu),
            self.menu.clone(),
            old(&self.call),
            unfinished(&self.call),
            self.call.clone(),
            old(&self.program),
            unfinished(&self.program),
            self.program.clone(),
        ])?;
        things.extend(self.links());
        things.extend(self.entry());
        Ok(things)
    }

    fn links(&self) -> Option<Thing> {
        self.links_are_ours().ok()?;
        let links = self.links.clone();
        CURRENT_USER.open(&links).ok()?;
        Some(Thing {
            name: "what opens stremiowt-rs:// links".to_owned(),
            about: String::new(),
            which: BTreeSet::new(),
            seen: Ok(()),
            remove: Box::new(move || remove_key(&links)),
        })
    }

    fn entry(&self) -> Option<Thing> {
        let (entry, program) = (self.entry.clone(), self.program.clone());
        CURRENT_USER.open(&entry).ok()?;
        Some(Thing {
            name: "its entry in Windows' list of installed apps".to_owned(),
            about: String::new(),
            which: BTreeSet::new(),
            seen: Ok(()),
            remove: Box::new(move || {
                if program.is_file() {
                    // That one could not be removed, and the person can try again from here.
                    return Ok(());
                }
                remove_key(&entry)
            }),
        })
    }
}

fn remove_key(key: &str) -> Result<(), String> {
    (CURRENT_USER.remove_tree(key)).map_err(|e| format!("{key}: {}", e.message()))
}

/// The lock of one that a power cut ended: it is empty, and serves as it is. We did not make it, so it stays, whatever
/// it is. Only what we have open counts: the name can be another file's a moment later.
fn from_before(ours: &Path) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .share_mode(0)
        .custom_flags(co::FILE_FLAG::OPEN_REPARSE_POINT.raw())
        .open(ours)?;
    let about = file.metadata()?;
    if about.is_file() && about.len() == 0 {
        return Ok(file);
    }
    let why = format!("{} is not ours. Move it away first.", ours.display());
    Err(io::Error::other(why))
}

fn folder_of(file: &Path) -> &Path {
    file.parent().expect("a folder of the person")
}

/// What gets installed.
pub struct Program {
    pub file: PathBuf,
    /// The one for calls. It is built apart, and without it all the rest works.
    pub call: Option<PathBuf>,
}

/// Also puts a newer version in the place of an older one.
pub fn install(places: &Places, program: &Program, out: &mut dyn Write) -> Result<(), String> {
    places.program_folder_is_ours()?;
    places.links_are_ours()?;
    let target = &places.program;
    let update = target.symlink_metadata().is_ok();
    if let Some(call) = &program.call {
        put_program(call, &places.call)?;
    }
    put_program(&program.file, target)?;
    add_to_the_list(places).map_err(|e| format!("{}: {}", places.entry, e.message()))?;
    open_links(places).map_err(|e| format!("{}: {}", places.links, e.message()))?;
    // Last: a menu entry never leads to something that is not there yet.
    put_shortcut(&places.menu, target)?;
    say(out, &report(places, update, program.call.is_some()))
}

fn put_program(file: &Path, target: &Path) -> Result<(), String> {
    // From the last time. One that still runs stays.
    let _ = remove_if_there(&old(target));
    if !is_the_same(file, target) {
        put(target, File::open(file).map_err(at(file))?, 0)?;
        let _ = remove_if_there(&old(target));
    }
    Ok(())
}

/// A link to a file is another file.
fn is_the_same(one: &Path, other: &Path) -> bool {
    !other.is_symlink()
        && matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

fn report(places: &Places, update: bool, with_calls: bool) -> String {
    let program = places.program.display();
    let mut text = if update {
        "Installed again. If it is running, that is still the old one: quit it and start it again.\n"
            .to_owned()
    } else {
        format!("Installed. It is in the Start menu, as \"{TITLE}\".\n")
    };
    text += "These are its files:\n";
    for file in [&places.program, &places.menu]
        .into_iter()
        .chain(with_calls.then_some(&places.call))
    {
        text += &format!("  {}\n", file.display());
    }
    if !with_calls {
        text += &without_calls(&places.call);
    }
    text += &format!("In a terminal: & \"{program}\" --help\n");
    text + "To remove it: the list of installed apps in Windows' settings, or the same command with uninstall\n"
}

fn add_to_the_list(places: &Places) -> windows_registry::Result<()> {
    let program = places.program.display();
    let entry = CURRENT_USER.create(&places.entry)?;
    entry.set_string("DisplayName", TITLE)?;
    entry.set_string("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    entry.set_string("DisplayIcon", program.to_string())?;
    entry.set_string(
        "InstallLocation",
        folder_of(&places.program).display().to_string(),
    )?;
    // It asks in a window of its own.
    let uninstall = format!("\"{program}\" uninstall");
    entry.set_string("UninstallString", format!("{uninstall} --no-terminal"))?;
    entry.set_string("QuietUninstallString", format!("{uninstall} --yes"))?;
    entry.set_u32("NoModify", 1)?;
    entry.set_u32("NoRepair", 1)?;
    let size = |program: &Path| program.metadata().map_or(0, |about| about.len());
    let size = size(&places.program) + size(&places.call);
    entry.set_u32(
        "EstimatedSize",
        size.div_ceil(1024).try_into().unwrap_or(u32::MAX),
    )
}

/// <https://learn.microsoft.com/en-us/previous-versions/windows/internet-explorer/ie-developer/platform-apis/aa767914(v=vs.85)>
fn open_links(places: &Places) -> windows_registry::Result<()> {
    let links = CURRENT_USER.create(&places.links)?;
    links.set_string("", format!("URL:{TITLE}"))?;
    links.set_string("URL Protocol", "")?;
    // Any page can write the link, quotes too. So it is first: whatever it adds makes a command that we refuse.
    let open = format!("\"{}\" \"%1\" --no-terminal", places.program.display());
    (links.create(OPENS)?).set_string("", open)
}

/// Windows writes the file itself.
fn put_shortcut(file: &Path, program: &Path) -> Result<(), String> {
    let folder = folder_of(file);
    fs::create_dir_all(folder).map_err(at(folder))?;
    let new = unfinished(file);
    remove_if_there(&new).map_err(at(&new))?;
    let text = |path: &Path| match path.to_str() {
        Some(path) => Ok(path.to_owned()),
        None => Err(failed(path, "Windows makes no shortcut with such a path")),
    };
    let write = |program: &str, to: &str| {
        let _com = CoInitializeEx(co::COINIT::APARTMENTTHREADED | co::COINIT::DISABLE_OLE1DDE)?;
        let link = CoCreateInstance::<IShellLink>(
            &co::CLSID::ShellLink,
            None::<&IUnknown>,
            co::CLSCTX::INPROC_SERVER,
        )?;
        link.SetPath(program)?;
        link.SetArguments("--no-terminal")?;
        // Not ours: a Stremio that stays open would keep our folder from being removed.
        link.SetWorkingDirectory("%USERPROFILE%")?;
        link.SetDescription("Watch Stremio in sync with friends")?;
        // For the black window that older versions of Windows open first.
        link.SetShowCmd(co::SW::SHOWMINNOACTIVE)?;
        link.QueryInterface::<IPersistFile>()?.Save(Some(to), true)
    };
    let written: winsafe::HrResult<()> = write(&text(program)?, &text(&new)?);
    (written.map_err(io::Error::other))
        .and_then(|()| fs::rename(&new, file))
        .map_err(|e| {
            let _ = fs::remove_file(&new);
            failed(file, e)
        })
}

/// The name of a program that was replaced while it was running.
fn old(program: &Path) -> PathBuf {
    with(program, ".old")
}

pub fn create(file: &Path, _mode: u32) -> io::Result<File> {
    // Never through a link that somebody left there.
    OpenOptions::new().write(true).create_new(true).open(file)
}

/// Windows lets nobody replace the file of a running program, but it can get another name.
pub fn take_the_place(new: &Path, of: &Path) -> io::Result<()> {
    let why = match fs::rename(new, of) {
        Ok(()) => return Ok(()),
        Err(why) => why,
    };
    if !of.symlink_metadata().is_ok_and(|there| there.is_file()) {
        return Err(why);
    }
    let old = old(of);
    fs::rename(of, &old).map_err(|_| {
        io::Error::other("the old one is still running, and so is the one before. Quit it first.")
    })?;
    fs::rename(new, of).inspect_err(|_| {
        let _ = fs::rename(&old, of);
    })
}

/// Links to a folder are folders here. And the file may be the program that is running: this one.
pub fn remove_file_or_link(file: &Path) -> io::Result<()> {
    if env::current_exe().is_ok_and(|us| is_the_same(&us, file)) {
        // It is gone from its folder at once, also when `%TEMP%` is on another disk, and from the disk when we have ended.
        return self_replace::self_delete_outside_path(folder_of(file));
    }
    fs::remove_file(file).or_else(|e| fs::remove_dir(file).map_err(|_| e))
}

/// A path, and what Windows says about the file there: another one can take its name. Its number is not to be had without
/// opening it.
pub type Which = (PathBuf, u64, u64, u64);

pub fn which(file: &Path, about: &Metadata) -> Which {
    (
        file.to_owned(),
        about.creation_time(),
        about.last_write_time(),
        about.file_size(),
    )
}

pub fn on_the_disk(about: &Metadata) -> u64 {
    about.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `alone` found the name taken, and by now it is another file's.
    #[test]
    fn what_comes_before_we_open_the_lock_stays() {
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("stremiowt-rs.installing");
        assert_eq!(
            from_before(&ours).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        fs::write(&ours, "theirs").unwrap();
        let why = from_before(&ours).unwrap_err().to_string();
        assert!(why.contains("is not ours"), "{why}");
        assert_eq!(fs::read(&ours).unwrap(), b"theirs");
    }
}

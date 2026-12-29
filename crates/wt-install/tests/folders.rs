//! On Windows (or Wine), in made-up folders and with a list of installed apps of our own.
#![cfg(windows)]

use std::collections::BTreeSet;
use std::fs;
use std::os::windows::fs::symlink_file;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;

use tempfile::TempDir;
use windows_registry::CURRENT_USER;
use winsafe::prelude::*;
use winsafe::{CoCreateInstance, CoInitializeEx, IPersistFile, IShellLink, IUnknown, co};
use wt_install::{Consent, Places, Program, install, uninstall};

const PROGRAM: &str = r"Local\Programs\stremiowt-rs\stremiowt-rs.exe";
const CALL: &str = r"Local\Programs\stremiowt-rs\stremiowt-rs-call.exe";
const MENU: &str =
    r"Roaming\Microsoft\Windows\Start Menu\Programs\Watch Together (stremiowt-rs).lnk";
const DATA: &str = r"Local\stremiowt-rs";
/// The original's, Stremio's, and some that begin like ours.
const NOT_OURS: &[&str] = &[
    r"Local\StremioWT\config.json",
    r"Local\StremioWT\cloudflared.exe",
    r"Local\StremioWT\StremioWT.exe",
    r"Local\Programs\Stremio\stremio-shell-ng.exe",
    r"Local\Programs\stremiowt-rs 2\stremiowt-rs.exe",
    r"Local\stremiowt-rs.old\settings.json",
    r"Roaming\Microsoft\Windows\Start Menu\Programs\Stremio.lnk",
    r"Roaming\Microsoft\Windows\Start Menu\Programs\StremioWT.lnk",
];

struct Home {
    dir: TempDir,
    /// The list of installed apps, below `HKEY_CURRENT_USER`.
    list: String,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let name = dir.path().file_name().unwrap().to_str().unwrap();
        let home = Home {
            list: format!(r"Software\stremiowt-rs-test-{name}"),
            dir,
        };
        for file in NOT_OURS {
            home.write(file, file);
        }
        let other = CURRENT_USER.create(format!(r"{}\Stremio", home.list));
        other.unwrap().set_string("DisplayName", "Stremio").unwrap();
        home
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir.path().join(file)
    }

    /// What opens our links, below `HKEY_CURRENT_USER`.
    fn links(&self) -> String {
        format!("{}-links", self.list)
    }

    fn lock(&self) -> PathBuf {
        self.path(DATA).with_extension("installing")
    }

    fn write(&self, file: &str, content: impl AsRef<[u8]>) {
        let file = self.path(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    fn places(&self) -> Places {
        Places::at(
            &self.path("Local"),
            &self.path("Roaming"),
            &self.list,
            &self.links(),
        )
    }

    fn install(&self, content: impl AsRef<[u8]>) -> Result<String, String> {
        self.install_with(content, None)
    }

    fn install_with(
        &self,
        content: impl AsRef<[u8]>,
        call: Option<&[u8]>,
    ) -> Result<String, String> {
        let (file, call_file) = (self.path("downloaded.exe"), self.path("call.exe"));
        fs::write(&file, content).unwrap();
        fs::write(&call_file, call.unwrap_or_default()).unwrap();
        let said = self.install_from(&file, call.map(|_| call_file.as_path()));
        fs::remove_file(file).unwrap();
        fs::remove_file(call_file).unwrap();
        said
    }

    fn install_from(&self, file: &Path, call: Option<&Path>) -> Result<String, String> {
        let program = Program {
            file: file.to_owned(),
            call: call.map(Path::to_owned),
        };
        let mut out = Vec::new();
        install(&self.places(), &program, &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    fn uninstall(&self, everything: bool, consent: Consent) -> (Result<(), String>, String) {
        let mut out = Vec::new();
        let result = uninstall(&self.places(), everything, consent, &mut out);
        (result, String::from_utf8(out).unwrap())
    }

    /// Every file, without those that are not ours: these have to be there.
    fn ours(&self) -> BTreeSet<String> {
        let mut files = BTreeSet::new();
        self.add(self.dir.path(), &mut files);
        for file in NOT_OURS {
            assert!(files.remove(*file), "{file} is gone");
            assert_eq!(fs::read_to_string(self.path(file)).unwrap(), *file);
        }
        files
    }

    fn add(&self, dir: &Path, files: &mut BTreeSet<String>) {
        for file in fs::read_dir(dir).unwrap() {
            let file = file.unwrap().path();
            if file.is_dir() && !file.is_symlink() {
                self.add(&file, files);
            } else {
                let file = file.strip_prefix(self.dir.path()).unwrap();
                files.insert(file.to_str().unwrap().to_owned());
            }
        }
    }

    fn listed(&self) -> Vec<String> {
        let list = CURRENT_USER.open(&self.list).unwrap();
        list.keys().unwrap().collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = CURRENT_USER.remove_tree(&self.list);
        let _ = CURRENT_USER.remove_tree(self.links());
    }
}

fn set(files: &[&str]) -> BTreeSet<String> {
    files.iter().map(|&file| file.to_owned()).collect()
}

/// Where a shortcut leads, and with which arguments.
fn shortcut(file: &Path) -> (String, String) {
    let _com = CoInitializeEx(co::COINIT::APARTMENTTHREADED).unwrap();
    let link = CoCreateInstance::<IShellLink>(
        &co::CLSID::ShellLink,
        None::<&IUnknown>,
        co::CLSCTX::INPROC_SERVER,
    )
    .unwrap();
    let on_disk = link.QueryInterface::<IPersistFile>().unwrap();
    (on_disk.Load(file.to_str().unwrap(), co::STGM::READ)).unwrap();
    let target = link.GetPath(None, co::SLGP::RAWPATH).unwrap();
    (target, link.GetArguments().unwrap())
}

#[test]
fn it_comes_and_goes_without_a_trace() {
    let home = Home::new();
    let said = home.install("the program").unwrap();
    assert!(said.contains("Start menu"), "{said}");
    assert_eq!(home.ours(), set(&[PROGRAM, MENU]));
    assert_eq!(fs::read(home.path(PROGRAM)).unwrap(), b"the program");
    let (target, arguments) = shortcut(&home.path(MENU));
    assert_eq!(
        fs::canonicalize(target).unwrap(),
        home.path(PROGRAM).canonicalize().unwrap()
    );
    assert_eq!(arguments, "--no-terminal");

    assert_eq!(home.listed(), ["Stremio", "stremiowt-rs"]);
    let entry = CURRENT_USER.open(format!(r"{}\stremiowt-rs", home.list));
    let entry = entry.unwrap();
    let program = home.path(PROGRAM).to_str().unwrap().to_owned();
    assert_eq!(
        entry.get_string("UninstallString").unwrap(),
        format!("\"{program}\" uninstall --no-terminal")
    );
    assert_eq!(
        entry.get_string("QuietUninstallString").unwrap(),
        format!("\"{program}\" uninstall --yes")
    );
    assert_eq!(entry.get_string("DisplayIcon").unwrap(), program);
    assert_eq!(entry.get_u32("EstimatedSize").unwrap(), 1);

    let links = CURRENT_USER.open(home.links()).unwrap();
    assert_eq!(links.get_string("URL Protocol").unwrap(), "");
    let open = links.open(r"shell\open\command").unwrap();
    assert_eq!(
        open.get_string("").unwrap(),
        format!("\"{program}\" \"%1\" --no-terminal")
    );

    let (result, said) = home.uninstall(false, Consent::Given);
    assert_eq!(result, Ok(()));
    assert!(said.contains("list of installed apps"), "{said}");
    assert_eq!(home.ours(), set(&[]));
    assert_eq!(home.listed(), ["Stremio"]);
    assert!(CURRENT_USER.open(home.links()).is_err());
    assert!(!home.path(PROGRAM).parent().unwrap().exists());
    assert!(home.path("Local").join("Programs").exists());

    let (result, said) = home.uninstall(false, Consent::NobodyThere);
    assert_eq!(result, Ok(()));
    assert!(said.contains("nothing to remove"), "{said}");
}

#[test]
fn a_newer_one_takes_its_place() {
    let home = Home::new();
    home.install("old").unwrap();
    let said = home.install("the newer one").unwrap();
    assert!(said.contains("again"), "{said}");
    assert_eq!(home.ours(), set(&[PROGRAM, MENU]));
    assert_eq!(fs::read(home.path(PROGRAM)).unwrap(), b"the newer one");

    // From where it is, which mends the rest.
    fs::remove_file(home.path(MENU)).unwrap();
    home.install_from(&home.path(PROGRAM), None).unwrap();
    assert_eq!(home.ours(), set(&[PROGRAM, MENU]));
    assert_eq!(fs::read(home.path(PROGRAM)).unwrap(), b"the newer one");
}

#[test]
fn the_program_for_calls_comes_and_goes_with_it() {
    let home = Home::new();
    let said = home.install("the program").unwrap();
    assert!(said.contains("Not stremiowt-rs-call"), "{said}");

    let said = home.install_with("the program", Some(&[0; 5000])).unwrap();
    assert!(
        said.contains(home.path(CALL).to_str().unwrap()) && !said.contains("The README"),
        "{said}"
    );
    assert_eq!(home.ours(), set(&[PROGRAM, CALL, MENU]));
    let entry = CURRENT_USER.open(format!(r"{}\stremiowt-rs", home.list));
    assert_eq!(entry.unwrap().get_u32("EstimatedSize").unwrap(), 5);

    // From where they are.
    let (program, call) = (home.path(PROGRAM), home.path(CALL));
    home.install_from(&program, Some(&call)).unwrap();
    assert_eq!(fs::read(&call).unwrap(), [0; 5000]);

    let said = home.install("newer").unwrap();
    assert!(said.contains("Still the old stremiowt-rs-call"), "{said}");
    home.uninstall(false, Consent::Given).0.unwrap();
    assert_eq!(home.ours(), set(&[]));
}

/// Windows does not let anybody write or remove the file of a program that is running.
#[test]
fn also_of_one_that_is_running() {
    let home = Home::new();
    // It waits until somebody presses a key.
    let waiter = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
    home.install(fs::read(waiter).unwrap()).unwrap();
    let start = || {
        Command::new(home.path(PROGRAM))
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut running = start();
    home.install("newer").unwrap();
    assert_eq!(fs::read(home.path(PROGRAM)).unwrap(), b"newer");
    assert!(running.try_wait().unwrap().is_none());
    running.kill().unwrap();
    running.wait().unwrap();

    home.install("newer still").unwrap();
    assert_eq!(home.ours(), set(&[PROGRAM, MENU]));
    home.uninstall(false, Consent::Given).0.unwrap();
    assert_eq!(home.ours(), set(&[]));
}

#[test]
fn what_the_person_made_stays_unless_they_say_so() {
    let home = Home::new();
    home.install("the program").unwrap();
    let theirs = ["settings.json", "roulette.json", "something else"];
    let ours = [
        "stremiowt-rs.log",
        "stremiowt-rs.previous.log",
        "cloudflared.exe",
        "cloudflared.part",
        "genres.json",
    ];
    let in_use = ["stremiowt-rs.lock", "stremiowt-rs.pipe"];
    let in_data = |name: &str| format!(r"{DATA}\{name}");
    for name in theirs.iter().chain(&ours).chain(&in_use) {
        home.write(&in_data(name), name);
    }

    let mut asked = String::new();
    let mut no = |text: &str| {
        text.clone_into(&mut asked);
        Ok(false)
    };
    let before = home.ours();
    let (result, _) = home.uninstall(false, Consent::Ask(&mut no));
    assert_eq!(result, Err("Nothing was removed.".to_owned()));
    assert_eq!(home.ours(), before);
    let (goes, stays) = asked.split_once("This stays").unwrap();
    assert!(goes.contains("cloudflared.exe") && stays.contains("settings.json"));
    assert!(!asked.contains("stremiowt-rs.lock"), "{asked}");

    home.uninstall(false, Consent::Given).0.unwrap();
    let left: BTreeSet<String> = (theirs.iter().chain(&in_use))
        .map(|name| in_data(name))
        .collect();
    assert_eq!(home.ours(), left);

    // Nobody could show that this never removes files of others.
    let (result, _) = home.uninstall(true, Consent::Given);
    assert!(result.unwrap_err().starts_with("Nothing was removed"));
    assert_eq!(home.ours(), left);
}

/// The person may be reading the question while something else writes.
#[test]
fn what_changes_while_it_asks_stays() {
    let home = Home::new();
    home.install("the program").unwrap();
    let log = format!(r"{DATA}\stremiowt-rs.log");
    home.write(&log, "one");
    let mut meanwhile = |_: &str| {
        home.write(&log, "one, two");
        Ok(true)
    };
    let (result, _) = home.uninstall(false, Consent::Ask(&mut meanwhile));
    assert!(result.unwrap_err().contains("changed meanwhile"));
    assert_eq!(home.ours(), set(&[PROGRAM, MENU, &log]));
}

#[test]
fn a_folder_with_the_name_of_our_file_stays() {
    let home = Home::new();
    home.install("the program").unwrap();
    let inside = format!(r"{DATA}\cloudflared.exe\theirs.txt");
    home.write(&inside, "");
    home.uninstall(false, Consent::Given).0.unwrap();
    assert_eq!(home.ours(), set(&[&inside]));
}

#[test]
fn a_file_of_theirs_with_the_name_of_our_lock_stays() {
    let home = Home::new();
    let lock = home.lock();
    fs::write(&lock, "theirs").unwrap();
    assert!(home.places().alone().is_err());
    assert_eq!(fs::read(&lock).unwrap(), b"theirs");
}

#[test]
fn a_folder_in_the_way_is_an_error_not_another_installer() {
    let home = Home::new();
    let lock = home.lock();
    fs::create_dir(&lock).unwrap();
    let error = home.places().alone().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(lock.is_dir());
}

#[test]
fn a_new_lock_excludes_another_installer_until_it_goes() {
    let home = Home::new();
    let places = home.places();
    let alone = places.alone().unwrap().unwrap();
    assert!(places.alone().unwrap().is_none());
    drop(alone);
    assert!(!home.lock().exists());
}

#[test]
fn the_lock_of_one_that_a_power_cut_ended_serves_again() {
    let home = Home::new();
    let lock = home.lock();
    fs::write(&lock, "").unwrap();
    for _ in 0..2 {
        let alone = home.places().alone().unwrap().unwrap();
        assert!(home.places().alone().unwrap().is_none());
        drop(alone);
        assert!(lock.exists());
    }
}

#[test]
fn of_many_at_the_same_moment_one_is_alone() {
    let home = Home::new();
    let (places, lock) = (home.places(), home.lock());
    let (is_held, start) = (AtomicBool::new(false), Barrier::new(8));
    for _ in 0..50 {
        let took_it = || {
            start.wait();
            // Never an error: the file of another one of ours is not a strange one.
            let alone = places.alone().unwrap();
            if alone.is_some() {
                assert!(!is_held.swap(true, SeqCst), "two at once");
                thread::yield_now();
                is_held.store(false, SeqCst);
            }
            alone.is_some()
        };
        let one_was = thread::scope(|threads| {
            let all: Vec<_> = (0..8).map(|_| threads.spawn(took_it)).collect();
            let took_it = all.into_iter().map(|one| one.join().unwrap());
            took_it.filter(|took_it| *took_it).count() > 0
        });
        assert!(one_was);
        assert!(!lock.exists());
    }
}

#[test]
#[ignore = "Wine 10 makes no links, and Windows makes this kind only for administrators and developers"]
fn a_link_with_the_name_of_our_file_goes_and_not_what_it_leads_to() {
    let home = Home::new();
    // The program that runs, which `uninstall` removes in another way.
    let us = std::env::current_exe().unwrap();
    let program = home.path(PROGRAM);
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    symlink_file(&us, &program).unwrap();
    home.uninstall(false, Consent::Given).0.unwrap();
    assert!(us.exists() && !program.is_symlink());
}

#[test]
#[ignore = "Wine 10 makes no links, and Windows makes this kind only for administrators and developers"]
fn a_link_with_the_name_of_our_lock_stays() {
    let home = Home::new();
    let theirs = home.path("theirs.txt");
    fs::write(&theirs, "").unwrap();
    symlink_file(&theirs, home.lock()).unwrap();
    assert!(home.places().alone().is_err());
    assert!(theirs.exists() && home.lock().is_symlink());
}

/// With the kind of link that needs no administrator.
#[test]
fn what_opens_our_links_with_another_program_stays() {
    let home = Home::new();
    home.install("ours").unwrap();
    let other = r#""C:\Other\other.exe" "%1""#;
    let links = CURRENT_USER.create(home.links()).unwrap();
    let command = links.create(r"shell\open\command").unwrap();
    command.set_string("", other).unwrap();
    let refused = home.install("newer").unwrap_err();
    assert!(refused.contains("other.exe"), "{refused}");
    assert_eq!(fs::read(home.path(PROGRAM)).unwrap(), b"ours");
    assert_eq!(home.uninstall(false, Consent::Given).0, Ok(()));
    assert_eq!(command.get_string("").unwrap(), other);
    assert_eq!(home.ours(), set(&[]));
    // Neither do we take over what we cannot read.
    command.set_u32("", 1).unwrap();
    home.install("newer").unwrap_err();
}

#[test]
#[ignore = "Wine 10 makes no links to folders"]
fn links_between_our_folder_and_theirs() {
    let junction = |from: &Path, to: &Path| {
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([from, to])
            .status();
        assert!(made.unwrap().success());
    };
    // Our folder is the original's.
    let home = Home::new();
    home.install("the program").unwrap();
    junction(&home.path(DATA), &home.path(r"Local\StremioWT"));
    home.uninstall(false, Consent::Given).0.unwrap();
    assert!(home.path(DATA).is_symlink());
    assert!(home.path(r"Local\StremioWT\cloudflared.exe").exists());

    // And the other way round.
    let home = Home::new();
    home.install("the program").unwrap();
    let ours = format!(r"{DATA}\cloudflared.exe");
    home.write(&ours, "");
    junction(&home.path(r"Local\StremioWT\bin"), &home.path(DATA));
    let (result, _) = home.uninstall(false, Consent::Given);
    assert!(result.unwrap_err().contains("is a link into"));
    assert!(home.path(&ours).exists() && home.path(PROGRAM).exists());

    // The program's folder is somebody else's.
    let home = Home::new();
    let theirs = home.path(r"Local\Theirs");
    fs::create_dir_all(&theirs).unwrap();
    fs::write(theirs.join("stremiowt-rs.exe"), "theirs").unwrap();
    let folder = home.path(PROGRAM).parent().unwrap().to_owned();
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    junction(&folder, &theirs);
    let (removed, _) = home.uninstall(false, Consent::Given);
    for result in [home.install("the program").map(drop), removed] {
        assert!(result.unwrap_err().contains("is a link"));
    }
    assert_eq!(
        fs::read(theirs.join("stremiowt-rs.exe")).unwrap(),
        b"theirs"
    );
}

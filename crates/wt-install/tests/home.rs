//! In made-up homes, with the files of the original StremioWT and of Stremio in them.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use wt_install::{Consent, Places, Program, install, uninstall, yes_in};

/// The original's own files (`linux/install.sh` and `src/`), the settings both could reach, and Stremio's.
const NOT_OURS: &[&str] = &[
    ".local/bin/stremiowt",
    ".local/bin/stremiowt-launch",
    ".local/bin/stremio",
    ".local/share/applications/stremiowt.desktop",
    ".local/share/applications/mimeinfo.cache",
    ".config/mimeapps.list",
    ".config/systemd/user/stremiowt-server.service",
    ".config/systemd/user/default.target.wants/stremiowt-server.service",
    ".local/share/StremioWT/config.json",
    ".local/share/StremioWT/log.txt",
    ".local/share/StremioWT/instance.lock",
    ".local/share/StremioWT/cloudflared",
    ".local/share/StremioWT/roulette.json",
    ".local/share/StremioWT/genres.json",
    ".local/share/StremioWT/server/server.js",
    ".local/share/StremioWT/browser/Default/Preferences",
    ".stremio-server/server-settings.json",
    ".stremio-server/stremio-cache/abc/0",
    ".var/app/com.stremio.Stremio/data/stremio/localstorage",
    ".var/app/com.stremio.Stremio/.stremio-server/server-settings.json",
    ".var/app/com.stremio.Stremio/config/settings",
    // Not from anybody, but they begin like ours.
    ".local/bin/stremiowt-rs-2",
    ".local/share/stremiowt-rs.old/settings.json",
];
const OURS: [&str; 4] = [
    ".local/bin/stremiowt-rs",
    ".local/share/applications/stremiowt-rs.desktop",
    ".local/share/icons/hicolor/scalable/apps/stremiowt-rs.svg",
    ".local/bin/stremiowt-rs-call",
];
/// The real one.
const MENU: &str = include_str!("../../wt-app/linux/stremiowt-rs.desktop");
const DATA: &str = ".local/share/stremiowt-rs";
const SERVER: &str = ".var/app/com.stremio.Stremio/data/stremiowt-rs";
/// The person made them.
const THEIRS: [&str; 4] = [
    "settings.json",
    "roulette.json",
    "roulette-list.json",
    "something else",
];
const MADE_AGAIN: [&str; 5] = [
    "stremiowt-rs.log",
    "stremiowt-rs.previous.log",
    "cloudflared",
    "genres.json",
    "libopenh264-2.7.0-linux64.8.so",
];

struct Home(TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    fn with_the_original() -> Home {
        let home = Home::new();
        for file in NOT_OURS {
            home.write(file, file);
        }
        home
    }

    fn path(&self, file: &str) -> PathBuf {
        self.0.path().join(file)
    }

    fn write(&self, file: &str, content: &str) {
        let file = self.path(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.path(file)).unwrap()
    }

    fn has(&self, file: &str) -> bool {
        self.path(file).symlink_metadata().is_ok()
    }

    fn places(&self) -> Places {
        Places::at(self.0.path(), &self.path(".local/share"))
    }

    fn install(&self, program: &str) -> Result<String, String> {
        self.install_with(program, Some("for calls"))
    }

    fn install_with(&self, program: &str, call: Option<&str>) -> Result<String, String> {
        let download = |content: &str| {
            let file = tempfile::NamedTempFile::new().unwrap();
            fs::write(&file, content).unwrap();
            file
        };
        let (program, call) = (download(program), call.map(download));
        let program = Program {
            file: program.path(),
            call: call.as_ref().map(|call| call.path().to_owned()),
            icon: "<svg/>",
            menu: MENU,
        };
        let mut out = Vec::new();
        install(&self.places(), &program, &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    /// As it is after an evening: with settings, and films in the server's folder.
    fn use_it(&self) {
        for name in THEIRS.iter().chain(&MADE_AGAIN) {
            self.write(&format!("{DATA}/{name}"), name);
        }
        self.write(&format!("{SERVER}/server-settings.json"), "{}");
        self.write(&format!("{SERVER}/stremio-cache/abc/0"), "a film");
    }

    fn uninstall(&self, everything: bool, consent: Consent) -> (Result<(), String>, String) {
        let mut out = Vec::new();
        let result = uninstall(&self.places(), everything, consent, &mut out);
        (result, String::from_utf8(out).unwrap())
    }

    /// Every file that is not ours: which one it is, its mode, when it was written, and what is in it.
    fn not_ours(&self) -> BTreeMap<PathBuf, (u64, u32, i64, i64, Vec<u8>)> {
        let mut files = BTreeMap::new();
        for file in NOT_OURS {
            let about = self.path(file).symlink_metadata().unwrap();
            files.insert(
                file.into(),
                (
                    about.ino(),
                    about.mode(),
                    about.mtime(),
                    about.mtime_nsec(),
                    fs::read(self.path(file)).unwrap(),
                ),
            );
        }
        files
    }

    /// Relative to the home, folders left out.
    fn files(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
            for file in fs::read_dir(dir).unwrap() {
                let file = file.unwrap();
                if file.file_type().unwrap().is_dir() {
                    walk(&file.path(), files);
                } else {
                    files.push(file.path());
                }
            }
        }
        let mut files = Vec::new();
        walk(self.0.path(), &mut files);
        let mut files: Vec<_> = files
            .iter()
            .map(|file| file.strip_prefix(self.0.path()).unwrap().to_owned())
            .collect();
        files.sort();
        files
    }
}

fn sorted<'a>(files: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    let mut files: Vec<_> = files.into_iter().map(PathBuf::from).collect();
    files.sort();
    files
}

#[test]
fn it_writes_its_own_files_and_nothing_of_anybody_else() {
    let home = Home::with_the_original();
    let before = home.not_ours();
    let said = home.install("the program").unwrap();
    assert_eq!(home.not_ours(), before);
    assert_eq!(home.files(), sorted(NOT_OURS.iter().chain(&OURS).copied()));

    let mode = |file| home.path(file).metadata().unwrap().mode() & 0o777;
    assert_eq!(home.read(OURS[0]), "the program");
    assert_eq!(home.read(OURS[3]), "for calls");
    assert_eq!(OURS.map(mode), [0o755, 0o644, 0o644, 0o755]);
    for file in OURS {
        assert!(said.contains(home.path(file).to_str().unwrap()), "{said}");
    }
}

#[test]
fn it_can_be_installed_without_calls() {
    let home = Home::new();
    let said = home.install_with("old", None).unwrap();
    assert!(said.contains("Not stremiowt-rs-call"), "{said}");
    assert_eq!(home.files(), sorted(OURS[..3].iter().copied()));
    // One that is there goes with the rest.
    home.install("new").unwrap();
    let said = home.install_with("newer", None).unwrap();
    assert!(said.contains("Still the old stremiowt-rs-call"), "{said}");
    assert_eq!(home.read(OURS[3]), "for calls");
    home.uninstall(false, Consent::Given).0.unwrap();
    assert!(home.files().is_empty());
}

#[test]
fn the_menu_entry_starts_it_and_opens_only_our_links() {
    let home = Home::new();
    home.install("the program").unwrap();
    let entry = home.read(OURS[1]);
    let program = home.path(OURS[0]);
    assert!(entry.contains(&format!("\nExec=\"{}\" %u\n", program.display())));
    assert!(entry.contains(&format!("\nExec=\"{}\" host\n", program.display())));
    assert!(entry.contains(&format!("\nTryExec={}\n", program.display())));
    assert!(entry.contains(&format!("\nIcon={}\n", home.path(OURS[2]).display())));
    // Nothing else is changed.
    let others = |entry: &str| -> Vec<String> {
        (entry.lines())
            .filter(|line| !["Exec", "TryExec", "Icon"].contains(&line.split('=').next().unwrap()))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(others(&entry), others(MENU));
    let opens: Vec<_> = (entry.lines())
        .filter_map(|line| line.strip_prefix("MimeType="))
        .collect();
    assert_eq!(opens, ["x-scheme-handler/stremiowt-rs;"]);
    // The original's entry is "Stremio Watch Together".
    assert!(entry.contains("\nName=Watch Together (stremiowt-rs)\n"));
}

#[test]
fn a_newer_version_leaves_the_running_one_alone() {
    let home = Home::new();
    home.install("old").unwrap();
    home.use_it();
    let running = fs::File::open(home.path(OURS[0])).unwrap();
    let said = home.install("new").unwrap();
    assert!(said.contains("quit it and start it again"), "{said}");
    assert_eq!(home.read(OURS[0]), "new");
    assert_eq!(io::read_to_string(running).unwrap(), "old");
    assert_eq!(home.read(&format!("{DATA}/settings.json")), "settings.json");
}

#[test]
fn a_program_can_be_installed_over_itself() {
    let home = Home::new();
    home.install("the program").unwrap();
    let (file, call) = (home.path(OURS[0]), home.path(OURS[3]));
    let program = Program {
        file: &file,
        call: Some(call.clone()),
        icon: "<svg/>",
        menu: MENU,
    };
    install(&home.places(), &program, &mut Vec::new()).unwrap();
    assert_eq!(home.read(OURS[0]), "the program");
    assert_eq!(home.read(OURS[3]), "for calls");
}

#[test]
fn it_writes_through_nobodys_link() {
    let home = Home::new();
    home.write("precious", "mine");
    fs::create_dir_all(home.path(".local/bin")).unwrap();
    for name in ["stremiowt-rs", "stremiowt-rs.new"] {
        symlink(home.path("precious"), home.path(".local/bin").join(name)).unwrap();
    }
    home.install("the program").unwrap();
    assert_eq!(home.read("precious"), "mine");
    assert_eq!(home.read(OURS[0]), "the program");
    assert!(!home.has(".local/bin/stremiowt-rs.new"));
}

#[test]
fn what_cannot_be_written_is_said() {
    let home = Home::new();
    // Somebody has a folder with that name.
    fs::create_dir_all(home.path(".local/bin/stremiowt-rs/x")).unwrap();
    let why = home.install("the program").unwrap_err();
    assert!(why.contains(".local/bin/stremiowt-rs: "), "{why}");
    assert!(!home.has(".local/bin/stremiowt-rs.new"));
    assert!(!home.has(OURS[1]), "a menu entry that leads to nothing");
}

#[test]
fn removing_keeps_what_the_person_made() {
    let home = Home::with_the_original();
    let before = home.not_ours();
    home.install("the program").unwrap();
    home.use_it();
    let (result, said) = home.uninstall(false, Consent::Given);
    assert_eq!(result, Ok(()), "{said}");
    let server = ["server-settings.json", "stremio-cache/abc/0"].map(|f| format!("{SERVER}/{f}"));
    let theirs = THEIRS.map(|name| format!("{DATA}/{name}"));
    let theirs = theirs.iter().chain(&server).map(String::as_str);
    assert_eq!(home.files(), sorted(NOT_OURS.iter().copied().chain(theirs)));
    assert_eq!(home.not_ours(), before);
}

#[test]
fn removing_everything_leaves_nothing_of_ours() {
    let home = Home::with_the_original();
    let before = home.not_ours();
    home.install("the program").unwrap();
    home.use_it();
    let (result, said) = home.uninstall(true, Consent::Given);
    assert_eq!(result, Ok(()), "{said}");
    assert_eq!(home.files(), sorted(NOT_OURS.iter().copied()));
    assert_eq!(home.not_ours(), before);
    assert!(!home.has(DATA) && !home.has(SERVER));

    let (result, said) = home.uninstall(true, Consent::Given);
    assert_eq!(result, Ok(()));
    assert_eq!(said, "There is nothing to remove.\n");
}

#[test]
fn without_settings_not_even_the_folder_stays() {
    let home = Home::new();
    home.install("the program").unwrap();
    home.write(&format!("{DATA}/stremiowt-rs.log"), "a log");
    let film = format!("{SERVER}/stremio-cache/abc/0");
    home.write(&film, "a film");
    home.uninstall(false, Consent::Given).0.unwrap();
    assert_eq!(home.files(), sorted([film.as_str()]));
    assert!(!home.has(DATA));
}

#[test]
fn it_says_what_goes_and_waits_for_a_yes() {
    let home = Home::new();
    home.install("the program").unwrap();
    home.use_it();
    let all = home.files();
    for answer in ["", "\n", "n\n", "no\n", "yeah no\n", "stremiowt-rs\n"] {
        let mut ask = |_: &str| yes_in(&mut answer.as_bytes(), &mut Vec::new());
        let (result, said) = home.uninstall(false, Consent::Ask(&mut ask));
        assert_eq!(result, Err("Nothing was removed.".to_owned()), "{answer:?}");
        assert_eq!(home.files(), all, "{answer:?}");
        let (goes, stays) = said.split_once("This stays").unwrap();
        let has =
            |list: &str, file: &str| list.contains(&format!("\n  {} (", home.path(file).display()));
        for file in OURS {
            assert!(has(goes, file) && !has(stays, file), "{said}");
        }
        for file in [&format!("{DATA}/settings.json"), SERVER] {
            assert!(has(stays, file) && !has(goes, file), "{said}");
        }
        assert!(stays.contains("films") && stays.contains("server's settings"));
    }
    let (_, said) = home.uninstall(true, Consent::Ask(&mut |_| Ok(false)));
    assert!(said.contains("films") && said.contains("server's settings"));
    assert!(!said.contains("This stays"), "{said}");
    let (result, _) = home.uninstall(false, Consent::NobodyThere);
    assert!(result.unwrap_err().contains("--yes"));
    assert_eq!(home.files(), all);

    let mut ask = |_: &str| yes_in(&mut "Y\n".as_bytes(), &mut Vec::new());
    let (result, _) = home.uninstall(false, Consent::Ask(&mut ask));
    assert_eq!(result, Ok(()));
    assert!(!home.has(OURS[0]));
}

#[test]
fn a_link_goes_and_what_it_leads_to_stays() {
    let home = Home::new();
    home.install("the program").unwrap();
    home.write("big disk/films/a", "a film");
    home.write("big disk/data/settings.json", "{}");
    fs::create_dir_all(home.path(SERVER).parent().unwrap()).unwrap();
    symlink(home.path("big disk/films"), home.path(SERVER)).unwrap();
    symlink(home.path("big disk/data"), home.path(DATA)).unwrap();
    home.uninstall(true, Consent::Given).0.unwrap();
    assert_eq!(
        home.files(),
        sorted(["big disk/films/a", "big disk/data/settings.json"])
    );
}

#[test]
fn a_link_to_the_data_of_the_original_is_not_followed() {
    let home = Home::with_the_original();
    let before = home.not_ours();
    home.install("the program").unwrap();
    symlink(home.path(".local/share/StremioWT"), home.path(DATA)).unwrap();
    let (result, said) = home.uninstall(false, Consent::Given);
    assert_eq!(result, Ok(()), "{said}");
    assert_eq!(home.not_ours(), before);
    assert!(home.has(DATA) && !home.has(OURS[0]));
}

#[test]
fn a_folder_with_the_name_of_our_file_stays() {
    let home = Home::new();
    let theirs = OURS.map(|file| format!("{file}/precious"));
    let theirs = [theirs.as_slice(), &[format!("{DATA}/cloudflared/precious")]].concat();
    for file in &theirs {
        home.write(file, "mine");
    }
    for everything in [false, true] {
        let left = if everything {
            &theirs[..OURS.len()]
        } else {
            &theirs
        };
        home.uninstall(everything, Consent::Given).0.unwrap();
        assert_eq!(home.files(), sorted(left.iter().map(String::as_str)));
    }
}

#[test]
fn settings_next_to_the_films_stay() {
    let home = Home::new();
    // The same folder by another name, as with `XDG_DATA_HOME` in the Stremio app's data.
    fs::create_dir_all(home.path(".local")).unwrap();
    fs::create_dir_all(home.path(SERVER)).unwrap();
    symlink(
        home.path(SERVER).parent().unwrap(),
        home.path(".local/share"),
    )
    .unwrap();
    home.install("the program").unwrap();
    home.use_it();
    let both = ["settings.json", "stremio-cache/abc/0"].map(|file| format!("{SERVER}/{file}"));
    home.uninstall(false, Consent::Given).0.unwrap();
    assert!(both.iter().all(|file| home.has(file)) && !home.has(OURS[0]));
    // Also from a terminal that knows nothing of that any more.
    fs::remove_file(home.path(".local/share")).unwrap();
    home.install("the program").unwrap();
    home.uninstall(false, Consent::Given).0.unwrap();
    assert!(both.iter().all(|file| home.has(file)) && !home.has(OURS[0]));
    home.install("the program").unwrap();
    home.uninstall(true, Consent::Given).0.unwrap();
    assert!(!home.has(SERVER) && !home.has(OURS[0]));
}

#[test]
fn the_folder_of_the_server_stays_even_when_empty() {
    let home = Home::new();
    let data = home.path(SERVER).parent().unwrap().to_owned();
    home.write(&format!("{SERVER}/stremiowt-rs.log"), "a log");
    let places = Places::at(home.0.path(), &data);
    uninstall(&places, false, Consent::Given, &mut Vec::new()).unwrap();
    assert!(home.files().is_empty() && home.has(SERVER));
}

#[test]
fn a_link_to_one_file_of_ours_stops_it() {
    let settings = "server-settings.json";
    for (link, file, always) in [
        (
            ".local/share/StremioWT/cloudflared",
            format!("{DATA}/cloudflared"),
            true,
        ),
        (
            ".stremio-server/server-settings.json",
            format!("{SERVER}/{settings}"),
            false,
        ),
        (
            ".var/app/com.stremio.Stremio/.stremio-server/server-settings.json",
            format!("{SERVER}/{settings}"),
            false,
        ),
    ] {
        let home = Home::new();
        home.install("the program").unwrap();
        home.use_it();
        fs::create_dir_all(home.path(link).parent().unwrap()).unwrap();
        symlink(home.path(&file), home.path(link)).unwrap();
        let before = home.files();
        for everything in [true, false] {
            let (result, _) = home.uninstall(everything, Consent::Given);
            if everything || always {
                let why = result.unwrap_err();
                assert!(why.contains(&format!("{link} is a link")), "{why}");
                assert_eq!(home.files(), before);
            } else {
                result.unwrap();
            }
            assert!(!home.read(link).is_empty());
        }
    }
}

#[test]
fn a_link_to_one_file_of_ours_is_found_in_a_folder_that_was_moved() {
    for server in [
        ".stremio-server",
        ".var/app/com.stremio.Stremio/.stremio-server",
    ] {
        let home = Home::new();
        home.install("the program").unwrap();
        home.use_it();
        home.write("big disk/stremio-cache/a", "a film");
        let settings = "big disk/server-settings.json";
        symlink(
            home.path(&format!("{SERVER}/server-settings.json")),
            home.path(settings),
        )
        .unwrap();
        fs::create_dir_all(home.path(server).parent().unwrap()).unwrap();
        symlink(home.path("big disk"), home.path(server)).unwrap();
        let before = home.files();
        let why = home.uninstall(true, Consent::Given).0.unwrap_err();
        assert!(why.contains("server-settings.json is a link"), "{why}");
        assert_eq!(home.files(), before);
        // Here nothing goes of what it leads to.
        home.uninstall(false, Consent::Given).0.unwrap();
        assert!(!home.read(settings).is_empty());
    }
}

#[test]
fn a_link_of_the_original_to_our_data_stops_it() {
    // The second is with `XDG_DATA_HOME`, which the original may not have.
    for data in [".local/share", "elsewhere"] {
        let home = Home::new();
        home.write(&format!("{data}/stremiowt-rs/cloudflared"), "for both");
        home.write(".local/share/something", "");
        let ours = home.path(data).join("stremiowt-rs");
        symlink(ours, home.path(".local/share/StremioWT")).unwrap();
        let before = home.files();
        let places = Places::at(home.0.path(), &home.path(data));
        for everything in [false, true] {
            let result = uninstall(&places, everything, Consent::Given, &mut Vec::new());
            let why = result.unwrap_err();
            assert!(why.contains("share/StremioWT is a link"), "{why}");
            assert_eq!(home.files(), before);
        }
    }
}

#[test]
fn a_link_of_stremio_to_our_films_stops_it() {
    for link in [
        ".stremio-server",
        ".var/app/com.stremio.Stremio/.stremio-server",
    ] {
        let home = Home::new();
        home.install("the program").unwrap();
        home.use_it();
        symlink(home.path(SERVER), home.path(link)).unwrap();
        let before = home.files();
        let why = home.uninstall(true, Consent::Given).0.unwrap_err();
        assert!(why.contains(".stremio-server is a link"), "{why}");
        assert_eq!(home.files(), before);
        // Nothing of the server goes.
        home.uninstall(false, Consent::Given).0.unwrap();
        assert!(home.has(&format!("{link}/stremio-cache/abc/0")));
    }
}

/// Somebody who does something else before they answer yes.
fn after(meanwhile: impl Fn()) -> impl FnMut(&str) -> io::Result<bool> {
    move |_| {
        meanwhile();
        Ok(true)
    }
}

#[test]
fn what_changes_while_it_asks_stays() {
    let home = Home::with_the_original();
    let before = home.not_ours();
    home.install("the program").unwrap();
    home.use_it();
    let mut answer = after(|| {
        fs::rename(home.path(DATA), home.path("moved")).unwrap();
        symlink(home.path(".local/share/StremioWT"), home.path(DATA)).unwrap();
    });
    let (result, _) = home.uninstall(false, Consent::Ask(&mut answer));
    assert!(result.unwrap_err().contains("changed meanwhile"));
    assert_eq!(home.not_ours(), before);
    assert!(home.has(OURS[0]));

    // The same name, and another folder.
    let mut answer = after(|| {
        fs::remove_file(home.path(DATA)).unwrap();
        fs::rename(home.path("moved"), home.path(DATA)).unwrap();
    });
    let (result, _) = home.uninstall(true, Consent::Ask(&mut answer));
    assert!(result.unwrap_err().contains("changed meanwhile"));
    assert!(home.has(&format!("{DATA}/settings.json")));

    // One more, deep in a folder that goes.
    let film = format!("{SERVER}/stremio-cache/abc/1");
    let mut answer = after(|| home.write(&film, "another film"));
    let (result, _) = home.uninstall(true, Consent::Ask(&mut answer));
    assert!(result.unwrap_err().contains("changed meanwhile"));
    assert!(home.has(&film));
}

#[test]
fn a_folder_that_cannot_be_read_is_not_empty() {
    // An administrator can read anything.
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        return;
    }
    let home = Home::new();
    home.install("the program").unwrap();
    let bin = home.path(".local/bin");
    for everything in [false, true] {
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o000)).unwrap();
        let (result, _) = home.uninstall(everything, Consent::Given);
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.unwrap_err().contains(".local/bin/stremiowt-rs"));
        assert!(OURS.iter().all(|file| home.has(file)));
    }

    // Deep in a folder that goes.
    home.use_it();
    let cache = home.path(&format!("{SERVER}/stremio-cache"));
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o000)).unwrap();
    let (result, said) = home.uninstall(true, Consent::Given);
    assert!(result.unwrap_err().contains("stremio-cache"));
    assert!(OURS.iter().all(|file| home.has(file)) && said.is_empty());

    // That one stays now, and the other is nobody's that we know.
    let backup = home.path("old-stremio-backup");
    fs::create_dir(&backup).unwrap();
    fs::set_permissions(&backup, fs::Permissions::from_mode(0o000)).unwrap();
    let (result, _) = home.uninstall(false, Consent::Given);
    for dir in [cache, backup] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    result.unwrap();
}

#[test]
fn a_link_that_cannot_be_followed_stops_it_only_in_a_folder_of_the_others() {
    // An administrator can follow anything.
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        return;
    }
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let home = Home::new();
    home.install("the program").unwrap();
    home.use_it();
    let settings = home.path(&format!("{SERVER}/server-settings.json"));
    let (disk, closed) = (home.path("big disk"), home.path("closed"));
    for dir in [&disk, &closed] {
        fs::create_dir(dir).unwrap();
    }
    symlink(&settings, disk.join("server-settings.json")).unwrap();
    symlink(home.path(SERVER), closed.join("ours")).unwrap();
    symlink(&disk, home.path(".stremio-server")).unwrap();
    let refuses = || {
        let why = home.uninstall(true, Consent::Given).0.unwrap_err();
        assert!(settings.exists() && OURS.iter().all(|file| home.has(file)));
        why
    };

    // The names in it can be read, and nothing else.
    mode(&disk, 0o600);
    let why = refuses();
    mode(&disk, 0o700);
    assert!(why.contains("server-settings.json: Permission denied"));

    // It leads on through a folder that is closed.
    fs::remove_file(disk.join("server-settings.json")).unwrap();
    symlink(closed.join("ours/a"), disk.join("a")).unwrap();
    mode(&closed, 0o000);
    let why = refuses();
    fs::remove_file(disk.join("a")).unwrap();
    // This one is only the person's.
    symlink(closed.join("photos"), home.path("photos")).unwrap();
    let (result, _) = home.uninstall(false, Consent::Given);
    mode(&closed, 0o700);
    assert!(why.contains("/a: Permission denied"), "{why}");
    result.unwrap();
}

#[test]
fn what_could_not_be_removed_is_said() {
    // An administrator can remove anything.
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        return;
    }
    let home = Home::new();
    home.install("the program").unwrap();
    let bin = home.path(".local/bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o500)).unwrap();
    let (result, said) = home.uninstall(false, Consent::Given);
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let why = result.unwrap_err();
    assert!(why.contains(bin.join("stremiowt-rs").to_str().unwrap()));
    assert!(!said.contains("Removed"), "{said}");
    // The rest is gone, and the menu entry with it.
    assert_eq!(home.files(), sorted([OURS[0], OURS[3]]));
}

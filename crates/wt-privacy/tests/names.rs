//! Ours is installed next to the original, so it uses none of the original's names.
//! `docs/SIDE-BY-SIDE.md` says what each of them is, and what happens where both want the same thing.
// The result is the same on every system, and the container for Windows has no git.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};

use wt_privacy::source::{files, is_rust, read, read_rust, shipped};

/// Files, folders, links, services and locks, without regard to capitals. Nothing of ours may contain one.
const THEIRS: &[&str] = &[
    "stremiowt.desktop",
    "stremiowt.exe",
    "stremiowt-launch",
    "stremiowt-profile",
    "stremiowt-server",
    "stremiowt://",
    "stremiowatchtogether",
    "instance.lock",
    ".stremio-server",
    r"software\classes",
    "additionalbrowserarguments",
];
/// Their program and their data folder. Our texts speak of StremioWT too, so only a whole name in a path counts.
const THEIR_FOLDER: &str = "stremiowt";
/// The browser they drive, and the streaming server for other devices. 8787 is for whoever comes first.
const THEIR_PORTS: &[&str] = &["9333", "12470"];

/// What is wrong with a text in our code, if anything.
fn theirs(text: &str) -> Option<&'static str> {
    // In Rust `\` is written twice.
    let text = text.to_lowercase().replace(r"\\", r"\");
    let folder = text
        .split(['/', '\\', '=', '"', '\''])
        .any(|part| part.trim() == THEIR_FOLDER);
    THEIRS
        .iter()
        .chain(THEIR_PORTS)
        .find(|name| text.contains(*name))
        .copied()
        .or(folder.then_some(THEIR_FOLDER))
}

/// The name of the original's own notices in the chat, and nothing on the disk.
fn is_the_chat(file: &Path, text: &str) -> bool {
    file == Path::new("crates/wt-session/src/chat.rs") && text == "StremioWT"
}

/// The program looks where these are, only to refuse: a data folder of ours that leads there, or removing ours while a link
/// there leads to it.
fn is_the_refusal(file: &Path, text: &str) -> bool {
    let names: &[&str] = if file == Path::new("crates/wt-app/src/settings.rs")
        || file == Path::new("crates/wt-install/src/lib.rs")
    {
        &["StremioWT", "stremiowt"]
    } else if file == Path::new("crates/wt-install/src/linux.rs") {
        &[".stremio-server"]
    } else {
        &[]
    };
    names.contains(&text)
}

/// The first time, our streaming server copies its settings from the person's own Stremio, so theirs still count. It reads
/// that one file, and nothing of ours writes in that folder.
fn is_the_copy_of_the_settings(file: &Path, text: &str) -> bool {
    file == Path::new("crates/wt-stremio/page/hook.mjs")
        && text.contains("readFileSync(inside(homedir(), '.stremio-server/server-settings.json')")
        && text.matches(".stremio-server").count() == 1
}

/// Microsoft's own name for the setting that both need as administrator. Ours never replaces a value that is there.
fn is_the_browsers_setting(file: &Path, text: &str) -> bool {
    file == Path::new("crates/wt-stremio/src/registry.rs")
        && text == r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
}

/// Where Windows keeps what opens a link, for every program. Only the one of ours.
fn is_our_link(file: &Path, text: &str) -> bool {
    file == Path::new("crates/wt-install/src/windows.rs")
        && text == r"Software\Classes\stremiowt-rs"
}

fn shipped_files() -> Vec<PathBuf> {
    let files = files();
    let ours: Vec<_> = files
        .iter()
        .filter(|file| file.ends_with("Cargo.toml") && file.starts_with("crates"))
        .filter_map(|file| file.parent()?.file_name()?.to_str())
        // The first two are only for tests, and `sources.rs` keeps them out of the program. The third has the original's
        // texts, which name its port and its files, and opens nothing.
        .filter(|name| !["wt-interop", "wt-privacy", "wt-i18n"].contains(name))
        .flat_map(|name| {
            let mut ours = shipped(&files, name);
            // The program's own name is there.
            ours.push(Path::new("crates").join(name).join("Cargo.toml"));
            ours
        })
        .collect();
    // So that a mistake in the search does not pass for a clean result. All but the first are only for Windows: no other test
    // here reads them.
    for file in [
        "crates/wt-session/src/chat.rs",
        "crates/wt-app/src/windows/desktop.rs",
        "crates/wt-app/src/windows/paths.rs",
        "crates/wt-app/src/windows/pipe.rs",
        "crates/wt-install/src/windows.rs",
        "crates/wt-stremio/src/registry.rs",
        "crates/wt-stremio/src/windows.rs",
    ] {
        assert!(ours.contains(&file.into()), "{file} was not read");
    }
    ours
}

#[test]
fn ours_uses_no_name_and_no_port_of_the_originals() {
    let mut found = Vec::new();
    for file in shipped_files() {
        let text = read(&file);
        let texts = if is_rust(&file) {
            let code = read_rust(&text);
            [code.strings, code.numbers].concat()
        } else {
            let lines = text.lines().map(str::to_owned);
            lines.enumerate().map(|(i, line)| (i + 1, line)).collect()
        };
        for (line, text) in texts {
            if let Some(name) = theirs(&text)
                && !is_the_chat(&file, &text)
                && !is_the_refusal(&file, &text)
                && !is_the_copy_of_the_settings(&file, &text)
                && !is_the_browsers_setting(&file, &text)
                && !is_our_link(&file, &text)
            {
                found.push(format!("{}:{line}: {name}", file.display()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the original's, see docs/SIDE-BY-SIDE.md:\n  {}\n",
        found.join("\n  ")
    );
}

#[test]
fn the_page_says_what_each_one_is() {
    let page = read(Path::new("docs/SIDE-BY-SIDE.md")).to_lowercase();
    for name in THEIRS.iter().chain(THEIR_PORTS).chain([&THEIR_FOLDER]) {
        assert!(page.contains(name), "docs/SIDE-BY-SIDE.md without {name}");
    }
}

#[test]
fn the_search_finds_what_it_should() {
    for text in [
        "StremioWT",
        "/home/ana/.local/share/StremioWT/config.json",
        ".local/bin/stremiowt",
        r"%LOCALAPPDATA%\\StremioWT",
        r"HKCU\Software\Classes\stremiowt",
        "Exec=stremiowt",
        "name = \"stremiowt\"",
        "stremiowt-server.service",
        "x-scheme-handler/stremiowt",
        r"Local\StremioWatchTogether",
        "--remote-debugging-port=9333",
    ] {
        assert!(theirs(text).is_some(), "{text}");
    }
    for text in [
        "stremiowt-rs",
        ".local/share/applications/stremiowt-rs.desktop",
        "stremiowt-rs.lock",
        "rooms that work with StremioWT.",
        "http://192.168.1.10:8787",
        "com.stremio.Stremio",
    ] {
        assert_eq!(theirs(text), None, "{text}");
    }
    let code = read_rust("const PORT: u16 = 9_333; const NAME: &str = \"9\";");
    assert_eq!(code.numbers, [(1, "9333".to_owned())]);
}

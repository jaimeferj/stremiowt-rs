//! The program: it starts Stremio, opens or joins a room, and connects the other crates. See `docs/APP.md`.
//!
//! [`App`] is one loop that takes one thing at a time: what the page says, what the room says, what somebody asks for
//! (panel, tray, terminal, notification) and how its own slow work went. Everything shown anywhere is drawn from the
//! [`View`] it publishes, so no two places can disagree. What is different on each system is in `linux` and
//! `windows`, which have the same names; the rest calls it `system`.

mod app;
mod call;
mod call_way;
mod clipboard;
mod codec;
pub mod command;
pub mod desktop;
mod installing;
#[cfg(target_os = "linux")]
mod linux;
mod log;
mod menu;
mod name;
mod numbers;
mod only_one;
mod opened;
mod page;
mod pictures;
mod program;
mod real;
pub mod settings;
pub mod stremio;
mod terminal;
pub mod view;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(windows)]
use windows as system;

pub use app::{App, OpenRoom, Options, Remote, Request};
pub use call::{CallProgram, Part, Program};
pub use codec::Codec;
pub use command::{Command, Line, Talk};
pub use desktop::{Answer, Desktop};
pub use program::{Connected, Connection, run};
pub use real::{connect, ours_is_open};
pub use settings::Settings;
pub use stremio::{Problem, Stremio};
pub use view::View;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use wt_i18n::Texts;

    /// The strings between the brackets of the call that `code` starts with, without its name.
    fn strings(code: &str) -> Vec<String> {
        let (mut found, mut depth) = (Vec::new(), 0);
        let mut chars = code.chars();
        while let Some(c) = chars.next() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '"' => found.push(chars.by_ref().take_while(|c| *c != '"').collect()),
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        found
    }

    fn texts_in(dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                texts_in(&path, found);
                continue;
            }
            let code = fs::read_to_string(&path).unwrap();
            let code = code.split("#[cfg(test)]").next().unwrap();
            for call in [".t(", ".f("] {
                let calls = code.match_indices(call);
                found.extend(calls.flat_map(|(at, _)| strings(&code[at + 2..])));
            }
            // The others are given a name first.
            let named = code.lines().filter(|line| line.contains("const "));
            found.extend(
                named
                    .filter_map(|line| line.split('"').nth(1))
                    .filter(|text| text.contains(' '))
                    .map(str::to_owned),
            );
        }
    }

    #[test]
    fn every_text_is_translated() {
        let mut found = Vec::new();
        texts_in(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.len() > 40, "only {} texts", found.len());
        // Nothing is written the same in French and in Russian.
        let russian = Texts::new("ru");
        found.retain(|text| text.contains(char::is_alphabetic) && russian.t(text) == *text);
        assert!(found.is_empty(), "not in wt-i18n: {found:#?}");
    }
}

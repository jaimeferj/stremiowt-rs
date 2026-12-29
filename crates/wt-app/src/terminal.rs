//! What is printed, and whether anybody reads it.

use std::io::{Write, stderr, stdout};

use tokio::sync::mpsc::UnboundedReceiver;

use crate::command::{Command, Line};

/// Where the answers to a command go.
#[derive(Clone, Copy, PartialEq)]
pub enum Reader {
    /// A person at a terminal, or another program.
    Terminal,
    /// Started from the desktop, where nobody sees what is printed.
    Desktop,
}

impl Reader {
    pub fn of(command: &Command, is_read: bool) -> Reader {
        // Nobody asks for this without wanting to read it, into a file for example.
        match is_read || matches!(command, Command::Status { .. }) {
            true => Reader::Terminal,
            false => Reader::Desktop,
        }
    }

    pub fn say(self, text: &str) {
        if self == Reader::Terminal {
            say(text);
        }
    }

    pub fn complain(self, text: &str) {
        if self == Reader::Terminal {
            complain(text);
        }
    }
}

/// Not `println!`: that ends the program when the terminal is gone.
pub fn say(text: &str) {
    let _ = writeln!(stdout(), "{}", harmless(text));
}

pub fn complain(text: &str) {
    let _ = writeln!(stderr(), "{}", harmless(text));
}

/// Names come from other people, and a terminal does what some characters tell it.
fn harmless(text: &str) -> String {
    text.replace(|c: char| c.is_control() && c != '\n', "\u{FFFD}")
}

/// Prints what the program says to its own terminal, until it says no more.
pub async fn print(mut lines: UnboundedReceiver<Line>, reader: Reader) {
    while let Some(line) = lines.recv().await {
        match line {
            Line::Say(text) => reader.say(&text),
            Line::Done(Err(text)) => reader.complain(&text),
            Line::Done(Ok(())) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_change_the_terminal() {
        let name = "Bea\u{1b}]0;x\u{7}\u{9b}2J\r";
        assert_eq!(harmless(name), "Bea\u{FFFD}]0;x\u{FFFD}\u{FFFD}2J\u{FFFD}");
        assert_eq!(harmless("één 🎬\ntwo"), "één 🎬\ntwo");
    }
}

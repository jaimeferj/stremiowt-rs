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
    let _ = writeln!(stdout(), "{text}");
}

pub fn complain(text: &str) {
    let _ = writeln!(stderr(), "{text}");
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

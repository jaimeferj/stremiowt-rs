//! What the program needs from the desktop.

use async_trait::async_trait;

#[async_trait]
pub trait Desktop: Send + Sync {
    /// Shows a notification, if there is a way to. Returns once it is on its way.
    async fn notify(&self, text: &str);

    /// Shows one with buttons that stays until it is answered. Dropping the future takes it away.
    async fn ask(&self, text: &str, buttons: &[&str]) -> Answer;

    /// Puts a text on the clipboard. False if that did not work.
    async fn copy(&self, text: &str) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Which one was pressed.
    Button(usize),
    /// Closed without an answer.
    Dismissed,
    /// The question could not be shown.
    Nobody,
}

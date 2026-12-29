//! What we send: the microphone and the camera. Each is off until the person turns it on, and off means closed: the
//! system's own sign for it goes out too.

use iroh_live::media::{LocalBroadcast, PublishStatus, SlotState};
use tokio::sync::watch;

pub trait Own {
    /// Opens it and waits until it ends: with an error, or `None` if the person does not want it any more.
    fn run(&mut self) -> impl Future<Output = Option<String>> + Send;
    fn close(&mut self);
    fn say(on: bool, error: Option<String>);
}

/// Follows `on` until its other end is gone.
pub async fn follow<T: Own>(mut own: T, mut on: watch::Receiver<Option<u64>>) {
    while on.wait_for(Option::is_some).await.is_ok() {
        let ended = tokio::select! {
            _ = on.wait_for(Option::is_none) => None,
            error = own.run() => Some(error),
        };
        own.close();
        let by_itself = ended.is_some();
        T::say(false, ended.flatten());
        // Then it stays off until the person tries again.
        if by_itself && on.changed().await.is_err() {
            return;
        }
    }
}

/// Waits until one of the two fails, and says why.
pub async fn failed(broadcast: &LocalBroadcast, slot: fn(&PublishStatus) -> &SlotState) -> String {
    let mut status = broadcast.status();
    loop {
        match slot(&status.borrow_and_update()) {
            SlotState::Failed(error) => return error.to_string(),
            SlotState::Ended => return "it is gone".into(),
            _ => {}
        }
        if status.changed().await.is_err() {
            return "the call is over".into();
        }
    }
}

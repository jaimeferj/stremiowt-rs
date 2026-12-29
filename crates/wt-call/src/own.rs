//! What we send: the microphone and the camera. Each is off until the person turns it on, and off means closed: the
//! system's own sign for it goes out too.

use iroh_live::media::{Error, LocalBroadcast, PublishStatus, SlotState};
use tokio::sync::watch;

pub trait Own {
    /// Opens it and waits until it ends: with an error, or `None` if the person does not want it any more.
    fn run(&mut self, id: Option<&str>) -> impl Future<Output = Option<String>> + Send;
    fn close(&mut self);
    fn say(on: bool, id: Option<&str>, error: Option<String>);
}

/// Even a retry of the same device has a new number.
pub type Request = (u64, Option<String>);

/// Follows `on` until its other end is gone.
pub async fn follow<T: Own>(mut own: T, mut on: watch::Receiver<Option<Request>>) {
    while on.wait_for(Option::is_some).await.is_ok() {
        let Some((_, id)) = on.borrow_and_update().clone() else {
            continue;
        };
        let ended = tokio::select! {
            biased;
            _ = on.changed() => None,
            error = own.run(id.as_deref()) => Some(error),
        };
        own.close();
        let by_itself = ended.is_some();
        if on.has_changed().is_err() {
            return;
        }
        if !by_itself && on.borrow().is_some() {
            continue;
        }
        T::say(false, id.as_deref(), ended.flatten());
        // Then it stays off until the person tries again.
        if by_itself && on.changed().await.is_err() {
            return;
        }
    }
}

/// Waits until one of the two fails, and says why.
pub async fn failed(
    broadcast: &LocalBroadcast,
    slot: fn(&PublishStatus) -> &SlotState,
    running: impl FnOnce(),
) -> String {
    let mut status = broadcast.status();
    let mut started = Some(running);
    loop {
        match slot(&status.borrow_and_update()) {
            SlotState::Running => {
                if let Some(report) = started.take() {
                    report();
                }
            }
            SlotState::Failed(error) => return why(error),
            SlotState::Ended => return "it is gone".into(),
            _ => {}
        }
        if status.changed().await.is_err() {
            return "the call is over".into();
        }
    }
}

/// What stands for each reason in every language: numbers of Linux and of Windows, and the libraries' own words.
/// Windows has no text for some numbers. Then they come alone, without brackets.
const REASONS: [(&str, &[&str]); 3] = [
    (
        "busy",
        &[
            "(os error 16)",
            "(os error -2004287478)", // AUDCLNT_E_DEVICE_IN_USE
            "0xC00D3704", // MF_E_HW_MFT_FAILED_START_STREAMING, for a camera that another program has
            "0xC00D3EA3", // MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED
        ],
    ),
    (
        "missing",
        &[
            "(os error 2)",
            "(os error 19)",
            "no default input device",
            "(0 found)",
            "0xC00D3EA2", // MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED: pulled out
        ],
    ),
    // E_ACCESSDENIED, twice: the privacy settings of Windows.
    ("blocked", &["(os error -2147024891)", "0x80070005"]),
];

/// A reason the program can translate, or what the system says.
pub fn why(error: &Error) -> String {
    tracing::error!("{}", for_our_output(error));
    if matches!(error, Error::NoEncoder { .. }) {
        return "no-encoder".into();
    }
    // By itself the error only says "device failed". What it comes from is more use.
    reason(format!("{error:#}"))
}

/// What an encoder says is ours to show. The words of the others may name a microphone or a camera.
fn for_our_output(error: &Error) -> String {
    match error {
        Error::NoEncoder { .. } | Error::Encoder { .. } => format!("{error:#}"),
        Error::InvalidConfig { .. } => "invalid configuration".into(),
        _ => error.to_string(),
    }
}

fn reason(whole: String) -> String {
    let known = REASONS
        .iter()
        .find(|(_, signs)| signs.iter().any(|sign| whole.contains(sign)));
    known.map_or(whole, |(word, _)| (*word).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_known_in_every_language() {
        for (whole, word) in [
            ("device failed: Ger\u{e4}t belegt (os error 16)", "busy"),
            (
                "audio capture: Acceso denegado. (os error -2147024891)",
                "blocked",
            ),
            ("activate camera: Acceso denegado. (0x80070005)", "blocked"),
            ("read camera sample: 0xC00D3704", "busy"),
            ("camera index 0 out of range (0 found)", "missing"),
            ("Broken pipe (os error 32)", "Broken pipe (os error 32)"),
        ] {
            assert_eq!(reason(whole.into()), word);
        }
    }

    #[test]
    fn our_output_does_not_name_a_device() {
        for (error, shown) in [
            (Error::encoder_msg("no driver"), "encoder failed: no driver"),
            (Error::device_msg("Desk Cam"), "device failed"),
            (Error::invalid("Desk Cam"), "invalid configuration"),
        ] {
            assert_eq!(for_our_output(&error), shown);
        }
    }
}

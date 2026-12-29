//! Passing the host, which version 2 adds. `docs/FAST.md`, section 8.
//!
//! These are room messages like those in `wt_protocol::room`, but between one person and the relay, and only the fast
//! protocol has them.

use wt_protocol::{Msg, Value};

/// The first version that has these messages.
pub const SINCE: u32 = 2;

const ASK: &str = "host-ask";
const ANSWER: &str = "host-answer";
const PASS: &str = "host-pass";
/// What the relay says.
pub const IS: &str = "host-is";

/// The relay passes none of these on.
#[derive(Clone, Debug, PartialEq)]
pub enum ToRelay {
    /// The host would like this person to take the role. `None` takes the question back.
    Ask(Option<String>),
    /// Whoever is asked would, or not.
    Answer(bool),
    /// To the person with this name, if they said yes. `None`: home.
    Pass { to: Option<String>, kept: Kept },
}

/// What only the last host knew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// Names of those the room does not wait for.
    pub not_waited: Vec<String>,
    /// Ids of the films that were refused or vetoed tonight.
    pub refused: Vec<String>,
}

/// How things are now, for the one who reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostIs {
    /// The host's name.
    pub who: String,
    /// It is the one who reads this.
    pub you: bool,
    /// Host controls are on.
    pub admin: bool,
    /// The one who reads this is asked to take the role.
    pub asks: bool,
    /// Whoever is asked said yes. Only they and the host are told.
    pub yes: bool,
    /// For the host: the names of those who can be asked, and of the one who is.
    pub can: Vec<String>,
    pub asked: Option<String>,
    /// For a new host, once.
    pub kept: Option<Kept>,
}

impl ToRelay {
    /// None for any other message.
    pub fn read(msg: &Msg) -> Option<Self> {
        let to = || msg.str("to").map(str::to_owned);
        Some(match msg.kind()? {
            ASK => Self::Ask(to()),
            ANSWER => Self::Answer(msg.flag("yes")),
            PASS => Self::Pass {
                to: to(),
                kept: msg.obj("kept").map(Kept::read).unwrap_or_default(),
            },
            _ => return None,
        })
    }

    pub fn into_msg(self) -> Msg {
        match self {
            Self::Ask(to) => Msg::typed(ASK).with("to", to),
            Self::Answer(yes) => Msg::typed(ANSWER).with("yes", yes),
            Self::Pass { to, kept } => Msg::typed(PASS)
                .with("to", to)
                .with("kept", kept.into_msg()),
        }
    }
}

impl Kept {
    fn read(msg: &Msg) -> Self {
        Self {
            not_waited: strings(msg, "notWaited"),
            refused: strings(msg, "refused"),
        }
    }

    fn into_msg(self) -> Msg {
        Msg::new()
            .with("notWaited", self.not_waited)
            .with("refused", self.refused)
    }
}

impl HostIs {
    /// None for any other message, and for one that someone in the room sent: the relay writes `from` on those.
    pub fn read(msg: &Msg) -> Option<Self> {
        if msg.kind() != Some(IS) || msg.contains("from") {
            return None;
        }
        Some(Self {
            who: msg.str("who")?.to_owned(),
            you: msg.flag("you"),
            admin: msg.flag("admin"),
            asks: msg.flag("asks"),
            yes: msg.flag("yes"),
            can: strings(msg, "can"),
            asked: msg.str("asked").map(str::to_owned),
            kept: msg.obj("kept").map(Kept::read),
        })
    }

    pub fn into_msg(self) -> Msg {
        let mut msg = Msg::typed(IS)
            .with("who", self.who)
            .with("you", self.you)
            .with("admin", self.admin);
        if self.asks {
            msg.set("asks", true);
        }
        if self.you {
            msg.set("can", self.can);
            msg.set("asked", self.asked.clone());
        }
        if self.asks || self.asked.is_some() {
            msg.set("yes", self.yes);
        }
        if let Some(kept) = self.kept {
            msg.set("kept", kept.into_msg());
        }
        msg
    }
}

fn strings(msg: &Msg, key: &str) -> Vec<String> {
    let all = msg.arr(key).unwrap_or_default().iter();
    all.filter_map(Value::as_str).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use wt_protocol::json;

    use super::*;

    fn kept() -> Kept {
        Kept {
            not_waited: vec!["Cleo".into()],
            refused: vec!["tt1".into(), "tt2".into()],
        }
    }

    #[test]
    fn what_is_written_reads_back() {
        let bea = || Some("Bea".to_owned());
        for said in [
            ToRelay::Ask(bea()),
            ToRelay::Ask(None),
            ToRelay::Answer(true),
            ToRelay::Answer(false),
            ToRelay::Pass {
                to: bea(),
                kept: kept(),
            },
            ToRelay::Pass {
                to: None,
                kept: Kept::default(),
            },
        ] {
            assert_eq!(ToRelay::read(&said.clone().into_msg()), Some(said));
        }
        let guest = HostIs {
            who: "Ana".into(),
            admin: true,
            ..HostIs::default()
        };
        let asked = HostIs {
            asks: true,
            yes: true,
            ..guest.clone()
        };
        let host = HostIs {
            you: true,
            can: vec!["Bea".into(), "Cleo".into()],
            asked: bea(),
            kept: Some(kept()),
            ..guest.clone()
        };
        for (is, text) in [
            (
                guest,
                r#"{"type":"host-is","who":"Ana","you":false,"admin":true}"#,
            ),
            (
                asked,
                r#"{"type":"host-is","who":"Ana","you":false,"admin":true,"asks":true,"yes":true}"#,
            ),
            (
                host,
                r#"{"type":"host-is","who":"Ana","you":true,"admin":true,"can":["Bea","Cleo"],"asked":"Bea","yes":false,"kept":{"notWaited":["Cleo"],"refused":["tt1","tt2"]}}"#,
            ),
        ] {
            let msg = is.clone().into_msg();
            assert_eq!(json::write_msg(&msg).unwrap(), text);
            assert_eq!(HostIs::read(&msg), Some(is));
        }
    }

    #[test]
    fn nobody_in_the_room_can_say_who_the_host_is() {
        let said = r#"{"type":"host-is","who":"Bea","you":true,"from":"Bea"}"#;
        assert_eq!(HostIs::read(&json::parse_msg(said).unwrap().unwrap()), None);
    }

    #[test]
    fn strange_ones_are_read_as_the_least_they_can_mean() {
        let read = |text| ToRelay::read(&json::parse_msg(text).unwrap().unwrap());
        assert_eq!(read(r#"{"type":"chat","to":"Bea"}"#), None);
        assert_eq!(read(r#"{"to":"Bea"}"#), None);
        assert_eq!(
            read(r#"{"type":"host-ask","to":7}"#),
            Some(ToRelay::Ask(None))
        );
        assert_eq!(
            read(r#"{"type":"host-answer","yes":"true"}"#),
            Some(ToRelay::Answer(false))
        );
        assert_eq!(
            read(r#"{"type":"host-pass","kept":{"refused":[1,"tt1",null],"notWaited":{}}}"#),
            Some(ToRelay::Pass {
                to: None,
                kept: Kept {
                    refused: vec!["tt1".into()],
                    ..Kept::default()
                }
            })
        );
    }
}

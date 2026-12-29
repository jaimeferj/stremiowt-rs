//! Short codes: 8 characters that are easy to say, kept with the room they stand for on a small server.

use std::io;
use std::sync::LazyLock;
use std::time::Duration;

use rand::Rng;
use regex::Regex;
use reqwest::{Client, Response, StatusCode, header};
use wt_protocol::{Msg, json};

use crate::{Invite, InviteError};

/// Without I, L, O and U.
pub(crate) const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// An answer has under 200 bytes.
const LONGEST_ANSWER: usize = 16 * 1024;

/// The server that turns 8 characters into an invite. Only for somebody who runs one of their own: without it there are
/// no short codes.
pub struct ShortCodes {
    /// Without the final `/room`.
    pub server: String,
}

impl ShortCodes {
    /// A short code in a text; `anywhere` also looks inside a longer one.
    ///
    /// Inside a text it needs its `WT-`. Alone in it (copied from the host's app) it does not, but then it must
    /// mix digits and letters, so that a word is not taken for a code.
    pub fn find(text: &str, anywhere: bool) -> Option<String> {
        // .NET also takes the Kelvin sign for a `k` when it ignores case. That never makes a code, but it can
        // hide one that comes later.
        static INSIDE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?x) (?: ^ | [^0-9A-Za-z\u{212A}_-] )
                  [Ww][Tt] -? ([0-9A-Za-z\u{212A}]{4}) -? ([0-9A-Za-z\u{212A}]{4})
                  (?: $ | [^0-9A-Za-z\u{212A}_-] )",
            )
            .unwrap()
        });
        static ALONE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^\s*([0-9A-Za-z]{4})([0-9A-Za-z]{4})\s*$").unwrap());
        static TYPED: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\s*(?:[Ww][Tt]-?)?([0-9A-Za-z]{4})[-\s]?([0-9A-Za-z]{4})\s*$").unwrap()
        });

        let raw = |found: regex::Captures| format!("{}{}", &found[1], &found[2]);
        let raw = if !anywhere {
            raw(TYPED.captures(text)?)
        } else if let Some(found) = INSIDE.captures(text) {
            raw(found)
        } else {
            Some(raw(ALONE.captures(text)?)).filter(|raw| is_mixed(raw))?
        };
        // What people mix up when they read or say it.
        let code = raw
            .to_ascii_uppercase()
            .replace('O', "0")
            .replace(['I', 'L'], "1");
        code.bytes().all(|b| ALPHABET.contains(&b)).then_some(code)
    }

    /// Reserves a code for this room. The server only keeps its address, so whoever comes with the code does not learn
    /// how to connect directly, and a room without an address gets no code.
    pub async fn register(&self, invite: &Invite) -> Result<String, InviteError> {
        let Some(server) = &invite.server else {
            return Err(io::Error::other("a room without an address has no short code").into());
        };
        let client = Client::new();
        let mut attempts = 1;
        loop {
            let code = new_code();
            let body = Msg::new()
                .with("code", code.as_str())
                .with("s", server.as_str())
                .with("r", invite.room.as_str());
            let answer = client
                .post(self.url())
                .timeout(Duration::from_secs(6))
                .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                .body(json::write_msg(&body).expect("strings can always be written"))
                .send()
                .await?;
            if answer.status() == StatusCode::CONFLICT && attempts < 3 {
                attempts += 1;
                continue;
            }
            // A server that does not know short codes answers 200 with something else.
            return if read(answer).await?.flag("ok") {
                Ok(code)
            } else {
                Err(unusable())
            };
        }
    }

    pub async fn resolve(&self, code: &str) -> Result<Invite, InviteError> {
        // Also keeps anything that is not a code out of the address.
        let code = Self::find(code, false).ok_or(InviteError::Unknown)?;
        let answer = Client::new()
            .get(format!("{}/{code}", self.url()))
            .timeout(Duration::from_secs(8))
            .send()
            .await?;
        if answer.status() == StatusCode::NOT_FOUND {
            return Err(InviteError::Unknown);
        }
        let answer = read(answer).await?;
        answer
            .str("s")
            .zip(answer.str("r"))
            .and_then(|(server, room)| Invite::checked(server, room))
            .ok_or_else(unusable)
    }

    fn url(&self) -> String {
        format!("{}/room", self.server.trim_end_matches('/'))
    }
}

/// Always digits and letters, so that [`ShortCodes::find`] knows it when it is alone.
fn new_code() -> String {
    let mut rng = rand::rng();
    loop {
        let code: String = (0..8)
            .map(|_| char::from(ALPHABET[rng.random_range(0..ALPHABET.len())]))
            .collect();
        if is_mixed(&code) {
            return code;
        }
    }
}

fn is_mixed(code: &str) -> bool {
    code.contains(|c: char| c.is_ascii_digit()) && code.contains(|c: char| c.is_ascii_alphabetic())
}

async fn read(answer: Response) -> Result<Msg, InviteError> {
    let mut answer = answer.error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > LONGEST_ANSWER {
            return Err(unusable());
        }
    }
    json::parse_msg(&String::from_utf8_lossy(&body))
        .ok()
        .flatten()
        .ok_or_else(unusable)
}

fn unusable() -> InviteError {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the short code server gave an unusable answer",
    )
    .into()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use tokio::time::Instant;

    use super::*;
    use crate::testing::{Request, Server, reply};

    fn invite() -> Invite {
        Invite {
            server: Some("https://abc-def.trycloudflare.com".into()),
            room: "A1B2C3".into(),
            direct: None,
        }
    }

    fn codes(server: &Server) -> ShortCodes {
        ShortCodes {
            server: server.url.clone(),
        }
    }

    /// The `/room` part of the original's `telemetry/worker.js`.
    async fn worker() -> Server {
        let rooms = Mutex::new(HashMap::new());
        let code = Regex::new("^[0-9A-HJKMNP-TV-Z]{8}$").unwrap();
        Server::start(move |request: &Request| {
            let mut rooms = rooms.lock().unwrap();
            if request.method == "POST" && request.path == "/room" {
                let Ok(Some(body)) = json::parse_msg(&request.body) else {
                    return reply(400, "");
                };
                let (Some(c), Some(s), Some(r)) = (body.str("code"), body.str("s"), body.str("r"))
                else {
                    return reply(400, "");
                };
                if request.body.len() > 400 || !code.is_match(c) || Invite::checked(s, r).is_none()
                {
                    return reply(400, "");
                }
                if rooms.contains_key(c) {
                    return reply(409, r#"{"error":"code pris"}"#);
                }
                let room = json::write_msg(&Msg::new().with("s", s).with("r", r)).unwrap();
                rooms.insert(c.to_owned(), room);
                return reply(200, r#"{"ok":true}"#);
            }
            let found = request
                .path
                .strip_prefix("/room/")
                .and_then(|c| rooms.get(c));
            match found {
                Some(room) if request.method == "GET" => reply(200, room),
                _ => reply(404, r#"{"error":"inconnu"}"#),
            }
        })
        .await
    }

    #[tokio::test]
    async fn a_registered_code_leads_to_the_room() {
        let server = worker().await;
        let codes = ShortCodes {
            server: format!("{}/", server.url),
        };
        let with_a_ticket = Invite {
            direct: Some(Msg::new().with("i", "abc")),
            ..invite()
        };
        let code = codes.register(&with_a_ticket).await.unwrap();
        assert_eq!(ShortCodes::find(&code, true).as_ref(), Some(&code));
        assert_eq!(codes.resolve(&code).await.unwrap(), invite());
        let typed = format!(" wt-{}-{} ", &code[..4], &code[4..]).to_lowercase();
        assert_eq!(codes.resolve(&typed).await.unwrap(), invite());

        let requests = server.requests();
        assert_eq!(
            requests[0].body,
            format!(r#"{{"code":"{code}","s":"https://abc-def.trycloudflare.com","r":"A1B2C3"}}"#)
        );
        assert!(
            requests[0]
                .head
                .contains("content-type: application/json; charset=utf-8")
        );
        assert_eq!(requests[1].path, format!("/room/{code}"));
        assert_eq!(requests[2].path, format!("/room/{code}"));
    }

    #[tokio::test]
    async fn a_room_without_an_address_gets_no_code() {
        let server = worker().await;
        let room = Invite {
            server: None,
            direct: Some(Msg::new().with("i", "abc")),
            ..invite()
        };
        let result = codes(&server).register(&room).await;
        assert!(matches!(result, Err(InviteError::Io(_))));
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn tries_again_only_when_the_code_is_taken() {
        let taken = Mutex::new(2);
        let server = Server::start(move |_| {
            let mut left = taken.lock().unwrap();
            if *left == 0 {
                return reply(200, r#"{"ok":true}"#);
            }
            *left -= 1;
            reply(409, r#"{"error":"code pris"}"#)
        })
        .await;
        let code = codes(&server).register(&invite()).await.unwrap();
        let sent: Vec<_> = server.requests().into_iter().map(|r| r.body).collect();
        assert_eq!(sent.len(), 3);
        assert!(sent[2].contains(&code) && !sent[0].contains(&code) && !sent[1].contains(&code));

        for (status, body, requests) in [
            (409, r#"{"error":"code pris"}"#, 3),
            (400, "", 1),
            (429, "", 1),
            (500, "", 1),
            (200, "StremioWT", 1),
            (200, "", 1),
            (200, "null", 1),
            (200, r#"{"ok":"true"}"#, 1),
            (200, r#"{"ok":false}"#, 1),
            (500, r#"{"ok":true}"#, 1),
        ] {
            let server = Server::start(move |_| reply(status, body)).await;
            let result = codes(&server).register(&invite()).await;
            assert!(
                matches!(result, Err(InviteError::Http(_) | InviteError::Io(_))),
                "{status} {body}"
            );
            assert_eq!(server.requests().len(), requests, "{status} {body}");
        }
    }

    #[tokio::test]
    async fn an_unknown_code_is_not_a_failure_of_the_server() {
        let server = worker().await;
        let unknown = codes(&server).resolve("K7MQ2X9F").await;
        assert!(matches!(unknown, Err(InviteError::Unknown)));
        assert_eq!(server.requests().len(), 1);
        for not_a_code in [
            "",
            "K7MQ",
            "../stats",
            "K7MQ2X9F/..",
            "K7MQ2X9F?x",
            "UUUU2X9F",
        ] {
            let result = codes(&server).resolve(not_a_code).await;
            assert!(matches!(result, Err(InviteError::Unknown)), "{not_a_code}");
        }
        assert_eq!(server.requests().len(), 1, "sent something that is no code");
    }

    #[tokio::test]
    async fn the_answer_must_be_a_room_an_invite_could_name() {
        for (body, good) in [
            (r#"{"s":"http://192.168.1.10:8787","r":"a1b2c3"}"#, true),
            (r#"{"s":"https://evil.com","r":"A1B2C3"}"#, false),
            (
                r#"{"s":"https://abc.trycloudflare.com@evil.com","r":"A1B2C3"}"#,
                false,
            ),
            (
                r#"{"s":"https://abc.trycloudflare.com/","r":"A1B2C3"}"#,
                false,
            ),
            (
                r#"{"s":"https://abc.trycloudflare.com\n","r":"A1B2C3"}"#,
                false,
            ),
            (r#"{"s":"http://8.8.8.8:80","r":"A1B2C3"}"#, false),
            (
                r#"{"s":"https://abc.trycloudflare.com","r":"A1B2C3/.."}"#,
                false,
            ),
            (r#"{"s":"https://abc.trycloudflare.com"}"#, false),
            (r#"["https://abc.trycloudflare.com","A1B2C3"]"#, false),
            ("<html>", false),
        ] {
            let server = Server::start(move |_| reply(200, body)).await;
            match codes(&server).resolve("K7MQ2X9F").await {
                Ok(invite) => {
                    assert!(good, "{body}");
                    assert_eq!(invite.room, "A1B2C3");
                }
                Err(e) => assert!(!good && matches!(e, InviteError::Io(_)), "{body}: {e}"),
            }
        }
        let long = format!(
            r#"{{"x":"{}","s":"http://10.0.0.1:80","r":"A1B2C3"}}"#,
            "x".repeat(LONGEST_ANSWER)
        );
        let server = Server::start(move |_| reply(200, &long)).await;
        let result = codes(&server).resolve("K7MQ2X9F").await;
        assert!(matches!(result, Err(InviteError::Io(_))));
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_that_says_nothing_is_given_up() {
        let server = Server::start(|_| None).await;
        let start = Instant::now();
        let result = codes(&server).resolve("K7MQ2X9F").await;
        assert!(matches!(result, Err(InviteError::Http(e)) if e.is_timeout()));
        assert_eq!(start.elapsed().as_secs(), 8);
        let result = codes(&server).register(&invite()).await;
        assert!(matches!(result, Err(InviteError::Http(e)) if e.is_timeout()));
        assert_eq!(start.elapsed().as_secs(), 14);
    }
}

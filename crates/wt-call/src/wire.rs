//! What the program and this one tell each other: a line of JSON for each thing, on our input and output.

use std::io::{BufRead, Write};
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Mic,
}

/// What we are told to do.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Do {
    /// Always the first.
    Join(Box<Join>),
    /// Where the host's relay is now.
    Relay(Relay),
    /// Everybody else in the call. Nobody else is let in.
    People {
        list: Vec<String>,
        #[serde(default)]
        names: Vec<String>,
        /// How loud we want to hear each of them, up to 100. An older program does not say.
        #[serde(default)]
        volumes: Vec<u8>,
    },
    Mic {
        on: bool,
    },
    /// Turn on this device only. An older program must not mistake it for a request for the default.
    Use {
        what: Kind,
        id: String,
    },
    Camera {
        on: bool,
    },
    Quality(Quality),
    Preview {
        shown: bool,
    },
    /// Show the pictures that were closed again.
    Pictures,
    /// Do not show this one any more.
    Close {
        of: u64,
    },
    /// The answer to each `Picture`: how many pixels wide it is shown, or 0 if it cannot be seen.
    Drawn {
        id: u64,
        width: u32,
    },
    /// Whoever could not be shown can be asked for again: there is a codec now, or its offer was turned down.
    Codec,
    /// Say what is measured now, once.
    Numbers,
    /// The same as closing our input.
    Leave,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Join {
    #[serde(default)]
    pub quality: Quality,
    pub relay: Option<Relay>,
    /// Servers that only tell us our public address.
    #[serde(default)]
    pub finders: Vec<Finder>,
    /// Without it everything goes through the host's relay, and nobody learns our address but the host.
    pub direct: bool,
    /// For tests: listen here instead of on the address that leads to the Internet.
    pub listen_on: Option<IpAddr>,
    /// What is written on our own picture.
    #[serde(default)]
    pub name: String,
    /// Whether we see ourselves when our camera is on.
    #[serde(default)]
    pub preview: bool,
    /// Shows the pictures in windows of our own, and then there is no `Picture`.
    pub windows: Option<Windows>,
    /// Where Cisco's codec is, or will be once the person has downloaded it. Without it there are no pictures.
    #[cfg(target_os = "linux")]
    pub codec: Option<std::path::PathBuf>,
    /// For tests: a made-up sound instead of the microphone.
    pub sound: Option<String>,
    /// For tests: a made-up picture instead of the camera.
    pub picture: Option<String>,
}

/// What they are called, what is written in them, and the file that keeps their places.
#[derive(Clone, Debug, Deserialize)]
pub struct Windows {
    pub title: String,
    pub filming: String,
    pub hide: String,
    pub places: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Quality {
    pub upload: u32,
    pub download: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub hevc: bool,
    pub adaptive: bool,
    pub receive: bool,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            upload: 256,
            download: 256,
            height: 240,
            fps: 15,
            bitrate: 0,
            hevc: false,
            adaptive: true,
            receive: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Relay {
    pub url: String,
    pub token: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Finder {
    pub url: String,
    pub udp_port: u16,
    /// Accepted besides those that every browser accepts: DER in base64.
    pub certificate: Option<String>,
}

/// What we say.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum Is {
    /// The relay listens here.
    Relay {
        port: u16,
    },
    /// Our name in this call. The others need it to call us.
    Ready {
        id: String,
        quality: bool,
        /// We take `volumes`.
        volumes: bool,
        /// We answer `numbers`.
        numbers: bool,
    },
    Person {
        id: String,
        way: Way,
        talks: bool,
        camera: bool,
        paused: bool,
    },
    Devices {
        what: Kind,
        list: Vec<crate::microphones::Device>,
    },
    Mic {
        on: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        error: Option<String>,
    },
    Camera {
        on: bool,
        /// Closed because Stremio does not show our picture, and open again when it does. With the error `full` it is
        /// still open, and waits until the connection is free enough to send it.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        paused: bool,
        error: Option<String>,
    },
    Sending {
        profile: String,
    },
    Preview {
        shown: bool,
    },
    /// Whether all the other cameras are visible.
    Pictures {
        shown: bool,
        error: Option<String>,
    },
    /// A picture to show: a JPEG in base64. `of` is 0 for our own, and the others count from 1. Without a picture, our
    /// camera is on but we do not want to see ourselves, and only its sign is shown. The next one waits for the answer.
    Picture {
        id: u64,
        of: u64,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        jpeg: Option<String>,
    },
    /// Nothing is shown of that one any more.
    NoPicture {
        of: u64,
    },
    Speaker {
        on: bool,
        error: Option<String>,
    },
    Numbers(Numbers),
    /// The call can't go on.
    Error {
        what: String,
    },
}

/// What is measured now. What nobody has measured is `None`, never 0.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Numbers {
    /// All that goes to the others in the call, in kbit/s, and all that comes from them.
    pub up: Option<u64>,
    pub down: Option<u64>,
    /// Each size of our own picture that somebody gets.
    pub camera: Vec<Measured>,
    pub people: Vec<Theirs>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Theirs {
    pub id: String,
    /// All that comes from them, in kbit/s.
    pub down: Option<u64>,
    /// There and back, in milliseconds.
    pub rtt: Option<u64>,
    /// Theirs, as we show it.
    pub picture: Option<Measured>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measured {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub hevc: bool,
    /// Of the picture alone. Only for our own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kbps: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// Not connected, but trying.
    #[default]
    None,
    Direct,
    Relay,
}

pub fn say(what: &Is) {
    let mut line = serde_json::to_string(what).expect("plain data");
    line.push('\n');
    let mut out = std::io::stdout().lock();
    // If nobody reads it, our input is closed too, and that ends us.
    let _ = out.write_all(line.as_bytes()).and_then(|()| out.flush());
}

/// Each line of our input. It ends when the program that started us closes it, or is gone.
pub fn lines() -> mpsc::UnboundedReceiver<String> {
    let (send, lines) = mpsc::unbounded_channel();
    // Not one of tokio's threads: it waits for the whole call.
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// The next thing to do. `None` at the end.
pub async fn next(lines: &mut mpsc::UnboundedReceiver<String>) -> Option<Do> {
    loop {
        match serde_json::from_str(&lines.recv().await?) {
            Ok(Do::Leave) => return None,
            Ok(what) => return Some(what),
            // Not the line itself: it can hold the relay's token.
            Err(error) => tracing::warn!(%error, "a line that says nothing to us"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_program_writes() {
        let join = r#"{"do":"join","relay":null,"finders":[{"url":"https://a.test","udp_port":7842}],"direct":true}"#;
        let Ok(Do::Join(join)) = serde_json::from_str(join) else {
            panic!("not read");
        };
        assert!(join.direct && join.relay.is_none() && join.sound.is_none());
        assert_eq!(join.quality, Quality::default());
        let quality = r#"{"do":"quality","upload":64,"download":128,"height":144,"receive":false}"#;
        assert!(matches!(
            serde_json::from_str(quality),
            Ok(Do::Quality(Quality {
                upload: 64,
                download: 128,
                height: 144,
                receive: false,
                fps: 15,
                bitrate: 0,
                hevc: false,
                adaptive: true,
            }))
        ));
        assert_eq!(join.finders[0].udp_port, 7842);
        let relay = r#"{"do":"relay","url":"http://127.0.0.1:8787/call/","token":"t"}"#;
        assert!(matches!(serde_json::from_str(relay), Ok(Do::Relay(relay)) if relay.token == "t"));
        assert!(
            matches!(serde_json::from_str(r#"{"do":"use","what":"mic","id":"usb"}"#), Ok(Do::Use { what: Kind::Mic, id }) if id == "usb")
        );
        let people = r#"{"do":"people","list":["ab"],"names":["Ana"]}"#;
        assert!(
            matches!(serde_json::from_str(people), Ok(Do::People { list, names, volumes }) if list == ["ab"] && names == ["Ana"] && volumes.is_empty())
        );
        let people = r#"{"do":"people","list":["ab"],"names":["Ana"],"volumes":[40]}"#;
        assert!(
            matches!(serde_json::from_str(people), Ok(Do::People { volumes, .. }) if volumes == [40])
        );
        let old = r#"{"do":"people","list":["ab"]}"#;
        assert!(matches!(serde_json::from_str(old), Ok(Do::People { list, .. }) if list == ["ab"]));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"mic","on":true}"#),
            Ok(Do::Mic { on: true })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"camera","on":false}"#),
            Ok(Do::Camera { on: false })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"pictures"}"#),
            Ok(Do::Pictures)
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"close","of":1}"#),
            Ok(Do::Close { of: 1 })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"drawn","id":7,"width":426}"#),
            Ok(Do::Drawn { id: 7, width: 426 })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"do":"numbers"}"#),
            Ok(Do::Numbers)
        ));
    }

    #[test]
    fn writes_what_the_program_reads() {
        let text = |what| serde_json::to_string(&what).unwrap();
        assert_eq!(text(Is::Relay { port: 5 }), r#"{"is":"relay","port":5}"#);
        let person = Is::Person {
            id: "ab".into(),
            way: Way::Direct,
            talks: false,
            camera: true,
            paused: false,
        };
        assert_eq!(
            text(person),
            r#"{"is":"person","id":"ab","way":"direct","talks":false,"camera":true,"paused":false}"#
        );
        let ready = Is::Ready {
            id: "ab".into(),
            quality: true,
            volumes: true,
            numbers: true,
        };
        assert_eq!(
            text(ready),
            r#"{"is":"ready","id":"ab","quality":true,"volumes":true,"numbers":true}"#
        );
        let mic = Is::Mic {
            id: None,
            on: false,
            error: Some("no microphone".into()),
        };
        assert_eq!(
            text(mic),
            r#"{"is":"mic","on":false,"error":"no microphone"}"#
        );
        let sign = Is::Picture {
            id: 7,
            of: 0,
            name: "Bea".into(),
            jpeg: None,
        };
        assert_eq!(text(sign), r#"{"is":"picture","id":7,"of":0,"name":"Bea"}"#);
        assert_eq!(
            text(Is::NoPicture { of: 1 }),
            r#"{"is":"no-picture","of":1}"#
        );
        let numbers = Numbers {
            up: Some(118),
            ..Numbers::default()
        };
        assert_eq!(
            text(Is::Numbers(numbers)),
            r#"{"is":"numbers","up":118,"down":null,"camera":[],"people":[]}"#
        );
    }
}

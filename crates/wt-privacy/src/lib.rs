//! Whom the app may contact, and what the tests need to prove that it contacts nobody else.
//!
//! - `tests/sources.rs` reads the code we ship: no address outside [`SERVICES`], nothing of the original author's.
//! - `tests/network.rs` runs a host and a guest without a network and lists what they tried to reach.
//! - `tests/program.rs` does it with the program itself, from its installation to its removal. Also with
//!   the one for Windows, under Wine.
//! - `tests/rooms.rs` does the same with every room of `wt-interop`.
//! - `tests/original.rs` checks how we run the original's own code.

mod recorder;
pub mod source;

use std::path::Path;

pub use recorder::{is_recorded, is_sealed, record, record_windows};

/// Who makes the connection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    /// Our own process. The tests see every one of these happen.
    App,
    /// Our own process, sent there by an answer of another service. Nothing answers in the tests, so they never see it.
    Redirect,
    /// `cloudflared`, which we start. The tests run a stand-in, so its connections are only documented.
    Cloudflared,
    /// Stremio's page, when it shows an image.
    Page,
    /// The Stremio app, as it does without us.
    Stremio,
    /// The browser, when the user asks for it.
    Browser,
}

pub struct Service {
    /// `*.` stands for the name itself and everything below it.
    pub host: &'static str,
    /// What the path must start with.
    pub path: &'static str,
    pub by: By,
    pub why: &'static str,
}

/// Every outside service. One that is not here fails the tests; one that is must also be in the README, which says
/// when it is contacted and what it learns. The original author's servers have no place here, whatever the reason.
pub const SERVICES: &[Service] = &[
    Service {
        host: "github.com",
        path: "/cloudflare/cloudflared/releases/",
        by: By::App,
        why: "Cloudflare's own tunnel program, downloaded once by a host",
    },
    Service {
        host: "release-assets.githubusercontent.com",
        path: "",
        by: By::Redirect,
        why: "where GitHub keeps that download",
    },
    Service {
        host: "*.trycloudflare.com",
        path: "",
        by: By::App,
        why: "the room itself: the address of the host's tunnel",
    },
    Service {
        host: "*.relay.n0.iroh.link",
        path: "",
        by: By::App,
        why: "iroh's free servers, where two of our programs find each other",
    },
    Service {
        host: "dns.iroh.link",
        path: "/pkarr",
        by: By::App,
        why: "iroh's free address lookup, where a room's invite is kept, encrypted, under its short code",
    },
    Service {
        host: "ciscobinary.openh264.org",
        path: "/libopenh264-2.7.0-linux64.8.so.bz2",
        by: By::App,
        why: "Cisco's video codec, downloaded once by whoever presses the button for it",
    },
    Service {
        host: "v3-cinemeta.strem.io",
        path: "",
        by: By::App,
        why: "Stremio's catalogue of films and series, for the roulette. The page asks it too, for the room's list",
    },
    Service {
        host: "cinemeta-catalogs.strem.io",
        path: "",
        by: By::Redirect,
        why: "where that catalogue keeps its lists of films",
    },
    Service {
        host: "*.metahub.space",
        path: "",
        by: By::Page,
        why: "posters, in the roulette and the room's list",
    },
    Service {
        host: "*.argotunnel.com",
        path: "",
        by: By::Cloudflared,
        why: "the other end of the tunnel",
    },
    Service {
        host: "sentry.io",
        path: "",
        by: By::Cloudflared,
        why: "cloudflared's own error reports to Cloudflare, which it cannot turn off",
    },
    Service {
        host: "*.giphy.com",
        path: "",
        by: By::Page,
        why: "GIFs in the chat",
    },
    Service {
        host: "*.tenor.com",
        path: "",
        by: By::Page,
        why: "GIFs in the chat",
    },
    Service {
        host: "www.youtube.com",
        path: "/watch",
        by: By::Browser,
        why: "a film's trailer",
    },
    Service {
        host: "web.stremio.com",
        path: "/",
        by: By::Stremio,
        why: "the page its app always shows. We only add a mark to its address, for the app's own server",
    },
    Service {
        host: "*.stremio.com",
        path: "/downloads",
        by: By::Browser,
        why: "named in the message for people without Stremio",
    },
];

/// Only the original author uses these. The updater of the original asks GitHub about the last one.
pub const AUTHOR: &[&str] = &["workers.dev", "stremiowt-stats", "ilysay"];

impl Service {
    pub fn covers_host(&self, host: &str) -> bool {
        match self.host.strip_prefix("*.") {
            Some(domain) => host
                .strip_suffix(domain)
                .is_some_and(|below| below.is_empty() || below.ends_with('.')),
            None => host == self.host,
        }
    }
}

/// The root of the repository.
pub fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

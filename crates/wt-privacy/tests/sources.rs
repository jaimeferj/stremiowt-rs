//! Reads the code we ship. New crates and new files are covered as soon as they exist.
// The result is the same on every system, and the container for Windows has no git.
#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;
use wt_privacy::source::{files, is_rust, read, read_rust, shipped, strangers, texts};
use wt_privacy::{AUTHOR, By, SERVICES};

#[derive(PartialEq)]
enum Role {
    /// `network.rs` runs it and sees whom it contacts.
    Recorded,
    /// Has nothing that could reach a network.
    Quiet,
    /// A program of its own, with its own packages. It contacts whom the app tells it to, and `docs/CALLS.md` says how
    /// that was tested.
    Apart,
    /// Only for tests: no other crate depends on it.
    NotShipped,
}
use Role::*;

const CRATES: &[(&str, Role)] = &[
    ("wt-app", Recorded),
    ("wt-bench", NotShipped),
    ("wt-call", Apart),
    ("wt-direct", Recorded),
    ("wt-fast", Recorded),
    ("wt-i18n", Quiet),
    ("wt-install", Quiet),
    ("wt-interop", NotShipped),
    ("wt-invite", Recorded),
    ("wt-ports", Quiet),
    ("wt-privacy", NotShipped),
    ("wt-protocol", Quiet),
    ("wt-relay", Recorded),
    ("wt-roulette", Recorded),
    ("wt-session", Recorded),
    ("wt-stremio", Recorded),
];

fn none(what: &str, found: Vec<String>) {
    assert!(found.is_empty(), "{what}:\n  {}\n", found.join("\n  "));
}

fn shipped_crates() -> impl Iterator<Item = &'static str> {
    CRATES
        .iter()
        .filter(|(_, role)| *role != NotShipped)
        .map(|(name, _)| *name)
}

fn shipped_files() -> Vec<PathBuf> {
    let files = files();
    let shipped: Vec<_> = shipped_crates()
        .flat_map(|name| shipped(&files, name))
        .collect();
    // So that a mistake in the search does not pass for a clean result.
    assert!(shipped.contains(&"crates/wt-invite/src/tunnel.rs".into()));
    assert!(!shipped.contains(&"crates/wt-invite/src/testing.rs".into()));
    shipped
}

#[test]
fn nothing_names_the_original_authors_servers() {
    // The rest of the repository runs the original's code or writes about it.
    let elsewhere = [
        "interop",
        "docs",
        "README.md",
        "NOTICE",
        "LICENSE",
        "crates/wt-privacy",
        // Checks that the page gets none of them.
        "crates/wt-stremio/src/tests/page.rs",
    ];
    let mut found = Vec::new();
    for file in files() {
        if elsewhere.iter().any(|skip| file.starts_with(skip)) {
            continue;
        }
        for (i, line) in read(&file).to_lowercase().lines().enumerate() {
            if AUTHOR.iter().any(|name| line.contains(name)) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    none("addresses of the original author", found);
}

#[test]
fn every_address_is_on_the_list() {
    let mut found = Vec::new();
    for file in shipped_files() {
        for (line, text) in texts(&file) {
            for address in strangers(&text) {
                found.push(format!("{}:{line}: {address}", file.display()));
            }
        }
    }
    none("not in SERVICES (crates/wt-privacy/src/lib.rs)", found);
}

#[test]
fn only_the_link_to_stremio_knows_its_usual_port() {
    // Whoever has it may be the Stremio, or the original's service, of somebody who is watching something else. Our
    // own Stremio answers for this address without taking the port: docs/STREMIO.md.
    let names_it = |text: &str| {
        text.replace('_', "")
            .split(|c: char| !c.is_ascii_digit())
            .any(|number| number == "11470")
    };
    let mut found = Vec::new();
    let mut in_the_link = 0;
    for file in shipped_files() {
        let places: Vec<_> = if is_rust(&file) {
            let code = read_rust(&read(&file));
            code.strings.into_iter().chain(code.numbers).collect()
        } else {
            read(&file)
                .lines()
                .enumerate()
                .map(|(i, line)| (i + 1, line.trim().to_owned()))
                .collect()
        };
        for (line, text) in places.iter().filter(|(_, text)| names_it(text)) {
            if file.starts_with("crates/wt-stremio") {
                in_the_link += 1;
            } else {
                found.push(format!("{}:{line}: {text}", file.display()));
            }
        }
    }
    none("port 11470 outside crates/wt-stremio", found);
    assert!(in_the_link > 0, "the search finds nothing at all");
}

#[test]
fn nothing_of_the_originals_reporting_is_there() {
    // Its parts, whatever address they would use.
    let names = [
        "telemetry",
        "analytics",
        "optout",
        "opt_out",
        "installid",
        "install_id",
        "bugreport",
        "bug_report",
        "updater",
        "self_update",
        "selfupdate",
    ];
    let strings = ["/ping", "/report", "optout", "installId", "telemetry"];
    let mut found = Vec::new();
    for file in shipped_files() {
        let mut seen = |line: usize, text: &str| {
            found.push(format!("{}:{line}: {text}", file.display()));
        };
        if is_rust(&file) {
            let code = read_rust(&read(&file));
            for (line, name) in &code.names {
                if names.iter().any(|bad| name.to_lowercase().contains(bad)) {
                    seen(*line, name);
                }
            }
            for (line, text) in &code.strings {
                if strings
                    .iter()
                    .any(|bad| text == bad || (bad.starts_with('/') && text.ends_with(bad)))
                {
                    seen(*line, text);
                }
            }
        } else {
            for (i, line) in read(&file).lines().enumerate() {
                if names.iter().any(|bad| line.to_lowercase().contains(bad)) {
                    seen(i + 1, line.trim());
                }
            }
        }
    }
    none(
        "looks like telemetry, an install id, bug reports or an updater",
        found,
    );

    let packages = [
        "sentry",
        "posthog",
        "opentelemetry",
        "telemetry",
        "mixpanel",
        "amplitude",
        "bugsnag",
        "minidump",
        "self_update",
        "updater",
    ];
    let locks = ["Cargo.lock", "crates/wt-call/Cargo.lock"].map(|lock| read(Path::new(lock)));
    let found = locks
        .iter()
        .flat_map(|lock| lock.lines())
        .filter_map(|line| line.strip_prefix("name = "))
        .filter(|name| packages.iter().any(|bad| name.contains(bad)))
        .map(str::to_owned)
        .collect();
    none("packages that report or update", found);

    // Updaters use this one. On Windows a program also needs it to remove itself, and only the installer may, which can
    // reach no network.
    let uses_it = |file: &PathBuf| {
        file.ends_with("Cargo.toml")
            && file.starts_with("crates")
            && read(file).contains("self-replace")
    };
    let users: Vec<_> = files().into_iter().filter(uses_it).collect();
    assert_eq!(users, [Path::new("crates/wt-install/Cargo.toml")]);
    assert!(
        CRATES
            .iter()
            .any(|(name, role)| *name == "wt-install" && *role == Quiet)
    );
}

#[test]
fn every_crate_has_a_role() {
    let files = files();
    let manifests: BTreeSet<_> = files
        .iter()
        .filter(|file| file.ends_with("Cargo.toml") && file.starts_with("crates"))
        .map(|file| {
            file.parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
        })
        .collect();
    let known: BTreeSet<_> = CRATES.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        manifests, known,
        "give new crates a role in CRATES; those that can reach a network belong in network.rs"
    );

    let recorded = include_str!("network.rs");
    for (name, role) in CRATES {
        match role {
            Recorded => assert!(
                recorded.contains(&format!("{}::", name.replace('-', "_"))),
                "network.rs does not run {name}"
            ),
            Quiet => {
                let reach = [
                    "reqwest",
                    "hyper",
                    "tungstenite",
                    "tokio_tungstenite",
                    "TcpStream",
                    "TcpListener",
                    "UdpSocket",
                    "UnixStream",
                    "Command",
                ];
                let mut found = Vec::new();
                for file in shipped(&files, name).iter().filter(|file| is_rust(file)) {
                    for (line, name) in read_rust(&read(file)).names {
                        if reach.contains(&name.as_str()) {
                            found.push(format!("{}:{line}: {name}", file.display()));
                        }
                    }
                }
                none(&format!("{name} is not quiet"), found);
            }
            Apart => assert!(
                read(&Path::new("crates").join(name).join("Cargo.toml"))
                    .contains("\n[workspace]\n"),
                "{name} is not apart"
            ),
            NotShipped => {
                for other in shipped_crates() {
                    let manifest = read(&Path::new("crates").join(other).join("Cargo.toml"));
                    let shipped = manifest
                        .split("\n[")
                        .filter(|section| {
                            let title = section.split(']').next().unwrap();
                            title.contains("dependencies") && !title.contains("dev-dependencies")
                        })
                        .any(|section| section.contains(name));
                    assert!(!shipped, "{other} ships {name}, which is only for tests");
                }
            }
        }
    }
}

#[test]
fn the_readme_names_every_service() {
    let readme = read(Path::new("README.md"));
    let missing = SERVICES
        .iter()
        .filter(|service| !readme.contains(&format!("`{}`", service.host)))
        .map(|service| service.host.to_owned())
        .collect();
    none("services the README does not mention", missing);
    assert!(SERVICES.iter().any(|service| service.by == By::App));
}

#[test]
fn pictures_only_come_from_the_list() {
    let script = read(Path::new("crates/wt-stremio/page/inject.js"));
    let rule = |name: &str| {
        let start = format!("const {name} = /");
        let line = script.lines().find_map(|l| l.trim().strip_prefix(&start));
        let rule = line.unwrap().strip_suffix("/i;").unwrap();
        Regex::new(&format!("(?i){rule}")).unwrap()
    };
    let (gif, poster) = (rule("ALLOWED_GIF"), rule("ALLOWED_POSTER"));
    assert!(gif.is_match("https://media1.giphy.com/media/a/giphy.gif"));
    assert!(gif.is_match("https://media.tenor.com/a/b.gif"));
    assert!(poster.is_match("https://images.metahub.space/poster/small/tt0133093/img"));
    assert!(poster.is_match("https://live.metahub.space/poster/small/tt0133093/img"));
    for host in ["media.giphy.com", "images.metahub.space"] {
        for address in [
            format!("http://{host}/x"),
            format!("https://{host}.example.net/x"),
            format!("https://{host}@example.net/x"),
            format!("https://{host}:x@example.net/x"),
            format!("https://example.net/{host}/x"),
            format!("https://example.net#{host}/x"),
            format!("https://example.net\\.{host}/x"),
            format!("https://{host}/x\"), url(\"https://example.net/x"),
            format!(" https://{host}/x"),
            "https://example.net/x".to_owned(),
        ] {
            assert!(!gif.is_match(&address), "{address}");
            assert!(!poster.is_match(&address), "{address}");
        }
    }
}

#[test]
fn the_page_has_no_other_way_out() {
    // How a script contacts somebody, and the places we know. A new one needs a step in `interop/native/page.mjs`.
    let ways = [
        r#"fetch\(|XMLHttpRequest|sendBeacon|EventSource|new (Image|Audio|WebSocket|Worker)\b|import\("#,
        r#"\.(src|href)\s*=([^=]|$)|setAttribute|\b(src|href)=|srcset|srcdoc|url\(|image-set|@import"#,
        r#"(innerHTML|outerHTML)\s*\+?=|insertAdjacentHTML|document\.write"#,
        r#"window\.open|location\s*=[^=]|location\.(assign|replace)\(|(make|createElement)\(['"](a|iframe|embed|object|video|audio|link|script|form)['"]"#,
    ];
    let ways = Regex::new(&ways.join("|")).unwrap();
    // Our own drawings contact nobody, however many there are.
    let drawings = [".innerHTML = icon(", "url(#${p}"];
    // How often each is there: one more is one that no step knows.
    let known = [
        (1, "fetch(CINEMETA + path)"),
        (1, "img.src = gif;"),
        (1, "img.src = g.preview;"),
        (5, "= 'url(\"' + posterUrl("),
        (1, "img.src = posterUrl(w);"),
        // The own list of subtitles, our own program, and Stremio's server asking our program for this script.
        (
            1,
            "await fetch(url, { signal: AbortSignal.timeout(FETCH_MS) })",
        ),
        (1, "new WebSocket(address + (again ? '?again' : ''))"),
        (1, "fetch(SCRIPT, { headers:"),
        (1, "<script crossorigin src=\"${SCRIPT}\">"),
        // Other sites, which Stremio opens: ours opens none.
        (1, "const open = window.open;"),
        (1, "window.open = function (address)"),
        // The same page again.
        (1, "location.replace(location.pathname + location.hash)"),
        // Our own drawings.
        (1, "fab.innerHTML = '<span class=\"wt-fab-ic\">' + icon("),
        (
            1,
            "e.innerHTML = '<svg width=\"' + size + '\" height=\"' + size + '\" viewBox=\"0 0 64 64\">' + ART[name](",
        ),
        (1, "b.innerHTML = old;"),
        (1, "tile.x.innerHTML = tile.n || badge ? CROSS : EYE;"),
        // Not an address.
        (1, "t.dataset.src = id;"),
    ];
    let mut found = Vec::new();
    let mut seen = vec![0; known.len()];
    for file in shipped(&files(), "wt-stremio") {
        if !file.starts_with("crates/wt-stremio/page") {
            continue;
        }
        for (i, line) in read(&file).lines().enumerate() {
            let mut rest = line.to_owned();
            for ((_, place), times) in known.iter().zip(&mut seen) {
                *times += rest.matches(place).count();
                rest = rest.replace(place, "");
            }
            for drawing in drawings {
                rest = rest.replace(drawing, "");
            }
            if ways.is_match(&rest) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    none("ways out of the page that no recording knows", found);
    let changed = (known.iter().zip(seen))
        .filter(|((times, _), seen)| times != seen)
        .map(|((times, place), seen)| format!("{place}: {seen} times, not {times}"))
        .collect();
    none("known ways out of the page, but not as often", changed);
}

#[test]
fn the_search_finds_what_it_should() {
    for text in [
        "https://example.com/x",
        "http://8.8.8.8:80",
        "8.8.8.8",
        "stats.example.dev",
        "wss://user@example.test",
        "https://github.com/ilysay/stremio-watch-together/releases",
        "https://trycloudflare.com.example.com",
        r"https://evil\.example\.com/[a-z]+",
        "/proxy/d=https%3A%2F%2Fexample.com/",
        "http://www.w3.org/2000/svg/x",
        "/proxy/d=https%3A%2F%2Fweb.example.com/",
    ] {
        assert_eq!(strangers(text).len(), 1, "{text}");
    }
    for text in [
        "genres.json",
        "window.__wt.duration()",
        "http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/",
        r#"<svg xmlns="http://www.w3.org/2000/svg">"#,
        "http://localhost:{port}",
        "/proxy/d=https%3A%2F%2Fweb.stremio.com/",
        "https://github.com/cloudflare/cloudflared/releases/latest/x",
        r"https://[a-z0-9-]+\.trycloudflare\.com",
        r"^https://(media\d?\.giphy\.com|c\.tenor\.com)/[^\s]+$",
    ] {
        assert_eq!(strangers(text), Vec::<String>::new(), "{text}");
    }

    let code = read_rust(
        r##"
        //! https://a.example.com
        /// https://b.example.com
        const A: &str = "one"; // "two"
        #[cfg(test)] mod checks;
        #[cfg(test)] mod tests { const B: &str = "three"; }
        #[cfg(any(test, windows))] const C: &str = r#"four"#;
        fn f() { say!(concat!("five", 'x')) }
        "##,
    );
    let strings: Vec<_> = code.strings.iter().map(|(_, s)| s.as_str()).collect();
    assert_eq!(strings, ["one", "four", "five"]);
    assert_eq!(code.test_modules, ["checks"]);
}

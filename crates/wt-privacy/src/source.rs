//! Finds the addresses and names in source files, tests and comments left out.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use regex::Regex;

use crate::{SERVICES, root};

/// Tracked files and new ones, relative to the root. Ignored ones are nobody's code.
pub fn files() -> Vec<PathBuf> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root())
        .output()
        .expect("git lists the files");
    assert!(output.status.success(), "git ls-files failed");
    let mut files: Vec<PathBuf> = String::from_utf8(output.stdout)
        .unwrap()
        .split_terminator('\0')
        .map(PathBuf::from)
        // Deleted but not committed yet.
        .filter(|file| root().join(file).is_file())
        .collect();
    files.sort();
    files.dedup();
    files
}

#[derive(Default)]
pub struct Rust {
    /// Line and content, without the quotes.
    pub strings: Vec<(usize, String)>,
    pub names: Vec<(usize, String)>,
    /// As they are written, without the underscores.
    pub numbers: Vec<(usize, String)>,
    /// `mod x;` that only the tests have.
    pub test_modules: Vec<String>,
}

pub fn read_rust(text: &str) -> Rust {
    let tokens: TokenStream = text.parse().expect("Rust code");
    let mut code = Rust::default();
    walk(tokens, &mut code);
    code
}

fn walk(tokens: TokenStream, code: &mut Rust) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let line = token.span().start().line;
        match token {
            TokenTree::Punct(p) if p.as_char() == '#' => {
                // `#![…]`
                tokens.next_if(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == '!'));
                let Some(TokenTree::Group(attribute)) =
                    tokens.next_if(|t| matches!(t, TokenTree::Group(_)))
                else {
                    continue;
                };
                let text = attribute.stream().to_string().replace(' ', "");
                if text == "cfg(test)" {
                    // The whole item: up to its body, its semicolon, or a comma after a field.
                    let mut item = Vec::new();
                    for token in tokens.by_ref() {
                        match &token {
                            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => break,
                            TokenTree::Punct(p) if matches!(p.as_char(), ';' | ',') => {
                                if let [.., TokenTree::Ident(m), TokenTree::Ident(name)] = &item[..]
                                    && m == "mod"
                                {
                                    code.test_modules.push(name.to_string());
                                }
                                break;
                            }
                            _ => item.push(token),
                        }
                    }
                } else if !text.starts_with("doc=") {
                    walk(attribute.stream(), code);
                }
            }
            TokenTree::Group(group) => walk(group.stream(), code),
            TokenTree::Ident(name) => code.names.push((line, name.to_string())),
            TokenTree::Literal(literal) => {
                let text = literal.to_string();
                // Not the character '"', which has only one.
                if let (Some(start), Some(end)) = (text.find('"'), text.rfind('"'))
                    && start < end
                {
                    code.strings.push((line, text[start + 1..end].to_owned()));
                } else if text.starts_with(|c: char| c.is_ascii_digit()) {
                    code.numbers.push((line, text.replace('_', "")));
                }
            }
            TokenTree::Punct(_) => {}
        }
    }
}

/// The files of a crate that end up in the app: neither its tests nor its examples.
pub fn shipped(files: &[PathBuf], krate: &str) -> Vec<PathBuf> {
    let base = Path::new("crates").join(krate);
    let ours: Vec<_> = files
        .iter()
        .filter(|file| {
            file.strip_prefix(&base).is_ok_and(|inside| {
                // The files for cargo say what goes into the build. `sources.rs` looks through them by itself.
                !["Cargo.toml", "Cargo.lock", "tests", "examples", "benches"]
                    .iter()
                    .any(|skip| inside.starts_with(skip))
            })
        })
        .cloned()
        .collect();
    let mut tests = Vec::new();
    for file in ours.iter().filter(|file| is_rust(file)) {
        let stem = file.file_stem().unwrap();
        let inside = if ["lib", "main", "mod"].iter().any(|top| stem == *top) {
            file.parent().unwrap().to_owned()
        } else {
            file.with_extension("")
        };
        let modules = read_rust(&read(file)).test_modules;
        tests.extend(modules.iter().map(|module| inside.join(module)));
    }
    ours.into_iter()
        .filter(|file| {
            !tests
                .iter()
                .any(|test| file.starts_with(test) || *file == test.with_extension("rs"))
        })
        .collect()
}

pub fn is_rust(file: &Path) -> bool {
    file.extension().is_some_and(|e| e == "rs")
}

pub fn read(file: &Path) -> String {
    let bytes = std::fs::read(root().join(file)).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Line and text of everything in a file that can hold an address.
pub fn texts(file: &Path) -> Vec<(usize, String)> {
    let text = read(file);
    if is_rust(file) {
        return read_rust(&text).strings;
    }
    // Page scripts and the like. Outside quotes only whole addresses count: `a.me` is code.
    static QUOTED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"]*"|'[^']*'|`[^`]*`|\S*://\S*"#).unwrap());
    text.lines()
        .enumerate()
        .flat_map(|(i, line)| {
            QUOTED
                .find_iter(line)
                .map(move |m| (i + 1, m.as_str().to_owned()))
        })
        .collect()
}

/// The addresses in `text` that are not in [`SERVICES`]. Understands the patterns we write to recognise addresses.
pub fn strangers(text: &str) -> Vec<String> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?xi)
            (?<scheme> [a-z][a-z0-9+.-]* :// (?: [^/\s@]* @ )? )?
            (?<host> (?: [a-z0-9_-]+ \. )+ [a-z0-9-]+ | (?-x:localhost) )
            (?<path> [^\s'<>\x22]* )",
        )
        .unwrap()
    });
    // Without a scheme, `genres.json` looks the same as an address.
    const ENDINGS: [&str; 14] = [
        "com", "net", "org", "io", "dev", "app", "me", "tv", "cc", "co", "space", "xyz", "cloud",
        "ai",
    ];
    // Names of formats and the version of a Windows library, which nobody opens.
    const NAMES: [&str; 4] = [
        "http://www.w3.org/2000/svg",
        "http://schemas.microsoft.com/SMI/2005/WindowsSettings",
        "http://schemas.microsoft.com/SMI/2024/WindowsSettings",
        "6.0.0.0",
    ];
    let text = text
        .replace(r"\d?", "")
        .replace('\\', "")
        // An address inside another one.
        .replace("%3A", ":")
        .replace("%2F", "/");
    ADDRESS
        .captures_iter(&text)
        .filter_map(|found| {
            let host = found["host"].to_lowercase();
            let path = found.name("path").map_or("", |p| p.as_str());
            let ending = host.rsplit('.').next().unwrap();
            let is_number = host.split('.').count() == 4
                && host.split('.').all(|part| part.parse::<u8>().is_ok());
            if !(found.name("scheme").is_some() || is_number || ENDINGS.contains(&ending)) {
                return None;
            }
            let local = ["localhost", "127.0.0.1", "0.0.0.0"].contains(&host.as_str());
            let known = SERVICES
                .iter()
                .any(|s| s.covers_host(&host) && path.starts_with(s.path));
            (!local && !known && !NAMES.contains(&&found[0])).then(|| found[0].to_owned())
        })
        .collect()
}

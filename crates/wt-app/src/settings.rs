//! The settings file. The program itself only ever writes the name.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use wt_protocol::{MAX_NAME, Msg, json, text};

/// A JSON object: `name`, `language`, `shortCodeServer`, `gifServer`, `invitePage`. Keys we do not know are kept.
///
/// The three addresses are for somebody who runs a server of their own. They are only there if the person wrote them,
/// and what depends on a missing one is off and not offered.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    file: Option<PathBuf>,
    all: Msg,
}

impl Settings {
    /// A file that cannot be read counts as empty, and is then left as it is.
    pub fn load(file: &Path) -> Settings {
        let read = match fs::read_to_string(file) {
            Ok(text) => json::parse_msg(&text)
                .map_err(|e| e.to_string())
                .and_then(|all| all.ok_or_else(|| "not a JSON object".to_owned())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Msg::new()),
            Err(e) => Err(e.to_string()),
        };
        match read {
            Ok(all) => Settings {
                file: Some(file.to_owned()),
                all,
            },
            Err(e) => {
                tracing::warn!("the settings cannot be read, going on without them: {e}");
                Settings::default()
            }
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.text("name")
    }

    pub fn language(&self) -> Option<&str> {
        self.text("language")
    }

    pub fn short_code_server(&self) -> Option<&str> {
        self.address("shortCodeServer")
    }

    pub fn gif_server(&self) -> Option<&str> {
        self.address("gifServer")
    }

    pub fn invite_page(&self) -> Option<&str> {
        self.address("invitePage")
    }

    /// Kept for the next time. An empty name changes nothing.
    pub fn set_name(&mut self, name: &str) {
        let name = text::cut_utf16(name.trim(), MAX_NAME);
        let name = name.trim_end();
        if name.is_empty() || self.name() == Some(name) {
            return;
        }
        self.all.set("name", name);
        if let Err(e) = self.save() {
            tracing::warn!("the settings cannot be saved: {e}");
        }
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.all.str(key).map(str::trim).filter(|s| !s.is_empty())
    }

    fn address(&self, key: &str) -> Option<&str> {
        let address = self.text(key)?.trim_end_matches('/');
        let is_one = ["https://", "http://"]
            .iter()
            .any(|scheme| address.starts_with(scheme));
        if !is_one {
            tracing::warn!("{key} in the settings is not an address, ignored");
        }
        is_one.then_some(address)
    }

    /// One key per line, because people edit this by hand.
    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut lines = Vec::new();
        for (key, value) in self.all.iter() {
            let pair = json::write_msg(&Msg::new().with(key, value.clone()))
                .map_err(|e| io::Error::other(e.to_string()))?;
            lines.push(format!("  {}", &pair[1..pair.len() - 1]));
        }
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        // Whole or not at all: a full disk must not cost the settings.
        let part = file.with_extension("part");
        write!(new_file(&part)?, "{{\n{}\n}}\n", lines.join(",\n"))?;
        fs::rename(part, file)
    }
}

/// Our folder can be a link, to a bigger disk for example, and so can what is in it. But the original StremioWT has files
/// with the same names, and they are not ours to read or to write: nothing may lead into one of its folders, which are
/// next to ours or in `usual`.
pub fn not_the_originals(data: &Path, usual: Option<&Path>) -> io::Result<()> {
    let inside = fs::read_dir(data).into_iter().flatten().flatten();
    let ours: Vec<PathBuf> = [data.to_owned()]
        .into_iter()
        .chain(inside.map(|entry| entry.path()))
        .collect();
    for dir in data.parent().into_iter().chain(usual) {
        for theirs in ["StremioWT", "stremiowt"].map(|name| dir.join(name)) {
            // Not everybody has the original.
            let Ok(real) = theirs.canonicalize() else {
                continue;
            };
            for ours in &ours {
                if leads_to(ours).is_some_and(|p| p.starts_with(&real)) {
                    let [ours, theirs] = [ours, &theirs].map(|p| p.display());
                    let why = format!("{ours} leads into {theirs}");
                    return Err(io::Error::other(why));
                }
            }
        }
    }
    Ok(())
}

/// Writing to a link makes the file it names, so that counts before there is one.
fn leads_to(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().or_else(|| {
        let named = path.parent()?.join(fs::read_link(path).ok()?);
        named.parent()?.canonicalize().ok()
    })
}

/// In the place of whatever is there. If that is a link, the file it leads to stays as it is.
pub fn new_file(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => File::create_new(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_configured_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut settings = Settings::load(&file);
        assert_eq!(settings.name(), None);
        for _ in 0..2 {
            assert_eq!(settings.short_code_server(), None);
            assert_eq!(settings.gif_server(), None);
            assert_eq!(settings.invite_page(), None);
            // Nor is any of them written down along with the name.
            settings.set_name("Ana");
        }
        let written = fs::read_to_string(&file).unwrap();
        assert_eq!(written, "{\n  \"name\":\"Ana\"\n}\n");
    }

    #[test]
    fn a_name_is_saved_and_everything_else_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new").join("settings.json");
        fs::create_dir(file.parent().unwrap()).unwrap();
        fs::write(
            &file,
            r#"{"language":"es","mine":[1,{"a":null}],"gifServer":"https://gifs.example/"}"#,
        )
        .unwrap();
        let mut settings = Settings::load(&file);
        assert_eq!(settings.gif_server(), Some("https://gifs.example"));
        settings.set_name("  Zoé  ");
        settings.set_name("   ");

        let settings = Settings::load(&file);
        assert_eq!(settings.name(), Some("Zoé"));
        assert_eq!(settings.language(), Some("es"));
        assert_eq!(settings.all.arr("mine").unwrap().len(), 2);
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 6);
    }

    #[test]
    fn a_long_name_is_cut_where_the_page_and_the_relay_cut_it() {
        let mut settings = Settings::default();
        settings.set_name(&"é".repeat(40));
        assert_eq!(settings.name(), Some("é".repeat(32).as_str()));
        // They count as JavaScript does: two for each of these.
        settings.set_name(&"🎬".repeat(40));
        assert_eq!(settings.name(), Some("🎬".repeat(16).as_str()));
    }

    /// Nor the one of the program that this one is not, if the folder is shared by mistake.
    #[cfg(unix)]
    #[test]
    fn a_file_behind_a_link_stays_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let theirs = dir.path().join("theirs");
        fs::write(&theirs, "theirs").unwrap();
        let file = dir.path().join("settings.json");
        for link in [&file, &file.with_extension("part")] {
            std::os::unix::fs::symlink(&theirs, link).unwrap();
            Settings {
                file: Some(file.clone()),
                ..Settings::default()
            }
            .set_name("Ana");
            assert_eq!(fs::read_to_string(&theirs).unwrap(), "theirs");
            assert_eq!(Settings::load(&file).name(), Some("Ana"));
            fs::remove_file(&file).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn our_folder_never_leads_into_the_originals() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let data = at("share/stremiowt-rs");
        fs::create_dir_all(&data).unwrap();
        let (disk, beside, usual) = ("disk", "share/StremioWT/in", "home/stremiowt");
        for dir in [disk, beside, usual] {
            fs::create_dir_all(at(dir)).unwrap();
            fs::write(at(dir).join("settings.json"), "{}").unwrap();
        }
        let is_fine = || not_the_originals(&data, Some(&at("home"))).is_ok();
        // The second name is of a file that is not there yet.
        for name in ["settings.json", "roulette.json"] {
            for dir in [disk, beside, usual] {
                let link = data.join(name);
                symlink(at(dir).join(name), &link).unwrap();
                assert_eq!(is_fine(), dir == disk, "{name} in {dir}");
                fs::remove_file(&link).unwrap();
            }
        }
        assert!(is_fine());
        fs::remove_dir(&data).unwrap();
        for dir in [disk, beside, "share/StremioWT", usual] {
            symlink(at(dir), &data).unwrap();
            assert_eq!(is_fine(), dir == disk, "{dir}");
            fs::remove_file(&data).unwrap();
        }
    }

    #[test]
    fn a_broken_file_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        for broken in ["{\"name\":\"Ana\",}", "[1]", "null"] {
            fs::write(&file, broken).unwrap();
            let mut settings = Settings::load(&file);
            assert_eq!(settings.name(), None);
            settings.set_name("Bea");
            assert_eq!(settings.name(), Some("Bea"));
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
        }
    }

    #[test]
    fn only_addresses_are_addresses() {
        let mut settings = Settings::default();
        for (text, address) in [
            ("https://a.example/", Some("https://a.example")),
            ("http://127.0.0.1:1", Some("http://127.0.0.1:1")),
            ("a.example", None),
            ("file:///etc/passwd", None),
            ("", None),
        ] {
            settings.all.set("shortCodeServer", text);
            assert_eq!(settings.short_code_server(), address, "{text}");
        }
    }
}

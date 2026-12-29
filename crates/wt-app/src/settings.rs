//! The settings file. The program itself only ever writes the name and `alwaysTunnel`.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use wt_direct::MeetingServer;
use wt_protocol::{MAX_NAME, Msg, Value, json, text};

/// A JSON object: `name`, `language`, `shortCodeServer`, `gifServer`, `invitePage`, `alwaysTunnel`, `meetingServers`,
/// `openPort`. Keys we do not know are kept.
///
/// The three addresses are for somebody who runs a server of their own. They are only there if the person wrote them,
/// and what depends on a missing one is off and not offered. The last three are about direct connections, which are on
/// without any of them.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    file: Option<PathBuf>,
    all: Msg,
}

impl Settings {
    /// A file that cannot be read counts as empty, and is then left as it is. It may have said that friends must not
    /// see the person's IP address, so there are no direct connections.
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
                Settings {
                    file: None,
                    all: Msg::new().with("alwaysTunnel", true),
                }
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

    /// Whether friends only come through the tunnel, so that they don't see this computer's IP address. The tunnel tells it theirs.
    pub fn always_tunnel(&self) -> bool {
        // Someone who wrote "yes" did not want direct connections.
        !matches!(
            self.all.get("alwaysTunnel"),
            None | Some(Value::Null | Value::Bool(false))
        )
    }

    /// Kept for the next time.
    pub fn set_always_tunnel(&mut self, on: bool) {
        self.all.set("alwaysTunnel", on);
        self.keep();
    }

    /// How to connect directly, or `None` if the person does not want that.
    pub fn direct(&self) -> Option<wt_direct::Settings> {
        if self.always_tunnel() {
            return None;
        }
        let meeting_servers = match self.all.get("meetingServers") {
            None | Some(Value::Null) => wt_direct::Settings::default().meeting_servers,
            Some(Value::Arr(list)) => {
                let servers: Vec<MeetingServer> = list
                    .iter()
                    .filter_map(|server| MeetingServer::new(server.as_str()?))
                    .collect();
                if servers.len() < list.len() {
                    tracing::warn!("meetingServers in the settings: only https:// addresses count");
                }
                // Without any server the invite carries this computer's addresses. That must be meant, not a typo.
                if servers.is_empty() && !list.is_empty() {
                    return None;
                }
                servers
            }
            Some(_) => {
                tracing::warn!(
                    "meetingServers in the settings is not a list, no direct connections"
                );
                return None;
            }
        };
        Some(wt_direct::Settings {
            meeting_servers,
            open_port: self.all.flag("openPort"),
            listen_on: None,
        })
    }

    /// Kept for the next time. An empty name changes nothing.
    pub fn set_name(&mut self, name: &str) {
        let name = text::cut_utf16(name.trim(), MAX_NAME);
        let name = name.trim_end();
        if name.is_empty() || self.name() == Some(name) {
            return;
        }
        self.all.set("name", name);
        self.keep();
    }

    fn keep(&self) {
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
            assert!(settings.always_tunnel() && settings.direct().is_none());
            settings.set_always_tunnel(false);
            assert!(settings.direct().is_some());
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
        }
    }

    #[test]
    fn direct_connections_can_be_switched_off_and_that_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut settings = Settings::load(&file);
        let direct = settings.direct().unwrap();
        assert_eq!(
            direct.meeting_servers,
            wt_direct::Settings::default().meeting_servers
        );
        assert!(!direct.open_port);
        for on in [true, false] {
            settings.set_always_tunnel(on);
            settings = Settings::load(&file);
            assert_eq!(settings.always_tunnel(), on);
            assert_eq!(settings.direct().is_none(), on);
        }
        settings.all.set("alwaysTunnel", "yes");
        assert!(settings.direct().is_none());
    }

    #[test]
    fn meeting_servers_replace_the_free_ones() {
        let direct = |text: &str| {
            let all = json::parse_msg(text).unwrap().unwrap();
            Settings { file: None, all }.direct()
        };
        let mine = MeetingServer::new("https://meet.example").unwrap();
        let read = direct(
            r#"{"meetingServers":["https://meet.example",7,"meet.example"],"openPort":true}"#,
        );
        let read = read.unwrap();
        assert_eq!(read.meeting_servers, [mine]);
        assert!(read.open_port);
        assert!(
            direct(r#"{"meetingServers":[]}"#)
                .unwrap()
                .meeting_servers
                .is_empty()
        );
        // Neither may end in the free ones, nor in an invite with this computer's addresses.
        for typo in [r#"["http://meet.example"]"#, r#""https://meet.example""#] {
            assert!(
                direct(&format!(r#"{{"meetingServers":{typo}}}"#)).is_none(),
                "{typo}"
            );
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

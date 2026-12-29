//! The settings file. The program itself writes the name, `microphone`, `preview`, `alwaysTunnel` and `callQuality`.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::view::Input;
use wt_direct::MeetingServer;
use wt_protocol::{MAX_NAME, Msg, Value, json, text};

const BUDGETS: [u32; 10] = [64, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048];
const HEIGHTS: [u32; 6] = [0, 144, 180, 240, 360, 480];
const FPS: [u32; 3] = [10, 15, 30];
const VIDEO_RATES: [u32; 15] = [
    0, 48, 60, 75, 100, 125, 150, 175, 200, 225, 250, 275, 300, 400, 500,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CallLimits {
    upload: u32,
    download: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
    hevc: bool,
    adaptive: bool,
    receive: bool,
}

impl Default for CallLimits {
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

impl CallLimits {
    fn change(&mut self, key: &str, value: &Value) -> Option<()> {
        let choice = |allowed: &[u32]| {
            let Value::Int(number) = value else {
                return None;
            };
            u32::try_from(*number)
                .ok()
                .filter(|number| allowed.contains(number))
        };
        match (key, value) {
            ("upload", _) => self.upload = choice(&BUDGETS)?,
            ("download", _) => self.download = choice(&BUDGETS)?,
            ("height", _) => self.height = choice(&HEIGHTS)?,
            ("fps", _) => self.fps = choice(&FPS)?,
            ("bitrate", _) => self.bitrate = choice(&VIDEO_RATES)?,
            ("hevc", Value::Bool(hevc)) => self.hevc = *hevc,
            ("adaptive", Value::Bool(adaptive)) => self.adaptive = *adaptive,
            ("receive", Value::Bool(receive)) => self.receive = *receive,
            _ => return None,
        }
        Some(())
    }

    pub fn message(self) -> Msg {
        Msg::new()
            .with("upload", self.upload)
            .with("download", self.download)
            .with("height", self.height)
            .with("fps", self.fps)
            .with("bitrate", self.bitrate)
            .with("hevc", self.hevc)
            .with("adaptive", self.adaptive)
            .with("receive", self.receive)
    }

    pub fn panel(self, people: usize, paused: bool) -> Msg {
        let voice = people.saturating_mul(64);
        self.message()
            .with("budgets", BUDGETS.to_vec())
            .with("heights", HEIGHTS.to_vec())
            .with("frameRates", FPS.to_vec())
            .with("videoRates", VIDEO_RATES.to_vec())
            .with("voiceOver", voice > self.upload.min(self.download) as usize)
            .with("paused", paused)
    }
}

/// A JSON object: `name`, `microphone`, `preview`, `cameraWindows`, `language`, `shortCodeServer`, `gifServer`, `invitePage`,
/// `alwaysTunnel`, `meetingServers`, `openPort`, `shortCodes`, `callQuality`. Keys we do not know are kept.
///
/// The three addresses are for somebody who runs a server of their own. They are only there if the person wrote them,
/// and what depends on a missing one is off and not offered. The next three are about direct connections, which are on
/// without any of them, and so are the short codes that need no server of one's own.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    file: Option<PathBuf>,
    all: Msg,
}

impl Settings {
    pub(crate) fn camera_limits(&self) -> CallLimits {
        let mut limits = CallLimits::default();
        if let Some(saved) = self.all.obj("callQuality") {
            for (key, value) in saved.iter() {
                let _ = limits.change(key, value);
            }
        }
        limits
    }

    pub(crate) fn set_camera_limits(&mut self, msg: &Msg) -> Option<CallLimits> {
        let key = msg.str("key")?;
        let value = msg.get("value")?;
        let mut limits = self.camera_limits();
        let mut saved = self.all.obj("callQuality").cloned().unwrap_or_default();
        if key == "reset" && value == &Value::Bool(true) {
            limits = CallLimits::default();
            for (name, default) in limits.message().iter() {
                saved.set(name, default.clone());
            }
        } else {
            limits.change(key, value)?;
            saved.set(key, value.clone());
        }
        self.keep("callQuality", saved.into());
        Some(limits)
    }

    /// A file that cannot be read counts as empty, and is then left as it is. It may have said that friends must not
    /// see the person's IP address, or that no server may hear of the room: no direct connections, no short codes.
    pub fn load(file: &Path) -> Settings {
        match read(file) {
            Ok(all) => Settings {
                file: Some(file.to_owned()),
                all,
            },
            Err(e) => {
                tracing::warn!("the settings cannot be read, going on without them: {e}");
                Settings {
                    file: None,
                    all: Msg::new()
                        .with("alwaysTunnel", true)
                        .with("shortCodes", false),
                }
            }
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.text("name")
    }

    pub(crate) fn microphone(&self) -> Option<Input> {
        Input::read(self.all.obj("microphone")?)
    }

    pub(crate) fn set_microphone(&mut self, mic: Option<&Input>) {
        let mic = mic.map(|d| Msg::new().with("id", &d.id).with("name", &d.name));
        self.keep("microphone", mic.into());
    }

    /// Whether we see ourselves in a call when our camera is on.
    pub(crate) fn preview(&self) -> bool {
        self.all.get("preview") != Some(&Value::Bool(false))
    }

    pub(crate) fn set_preview(&mut self, on: bool) {
        self.keep("preview", on.into());
    }

    /// The cameras in windows of their own instead of on Stremio's page: the way back if that does not work for somebody.
    pub(crate) fn camera_windows(&self) -> bool {
        self.all.flag("cameraWindows")
    }

    pub fn language(&self) -> Option<&str> {
        self.text("language")
    }

    pub fn short_code_server(&self) -> Option<&str> {
        self.address("shortCodeServer")
    }

    /// Whether iroh's lookup may keep the invite of a room, and be asked for one.
    pub fn short_codes(&self) -> bool {
        // Someone who wrote "no" did not want them.
        matches!(
            self.all.get("shortCodes"),
            None | Some(Value::Null | Value::Bool(true))
        )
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
        self.keep("alwaysTunnel", on.into());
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
        let name = name.to_owned();
        self.keep("name", name.into());
    }

    fn keep(&mut self, key: &str, value: Value) {
        self.all.set(key, value.clone());
        if let Err(e) = self.save(key, value) {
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

    /// One key per line, because people edit this by hand. Maybe they have since we started, so the rest is what is
    /// there now.
    fn save(&self, key: &str, value: Value) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut all = read(file).map_err(io::Error::other)?;
        all.set(key, value);
        let mut lines = Vec::new();
        for (key, value) in all.iter() {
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

fn read(file: &Path) -> Result<Msg, String> {
    match fs::read_to_string(file) {
        Ok(text) => json::parse_msg(&text)
            .map_err(|e| e.to_string())
            .and_then(|all| all.ok_or_else(|| "not a JSON object".to_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Msg::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Our folder can be a link, to a bigger disk for example, and so can what is in it. But the original StremioWT has files
/// with the same names, and they are not ours to read or to write: nothing may lead into one of its folders, which are
/// next to ours or in `usual`. A second name of one of its files cannot be told from a file of ours, but does no harm:
/// whatever we write is a new file in the place of the old one.
pub fn not_the_originals(data: &Path, usual: Option<&Path>) -> io::Result<()> {
    let theirs: Vec<PathBuf> = (data.parent().into_iter())
        .chain(usual)
        .flat_map(|dir| ["StremioWT", "stremiowt"].map(|name| dir.join(name)))
        // Not everybody has the original.
        .filter_map(|theirs| theirs.canonicalize().ok())
        .collect();
    let check = |ours: &Path| {
        let real = leads_to(ours).unwrap_or_default();
        match theirs.iter().find(|theirs| real.starts_with(theirs)) {
            Some(theirs) => {
                let [ours, theirs] = [ours, theirs].map(Path::display);
                let why = format!("{ours} leads into {theirs}");
                Err(io::Error::other(why))
            }
            None => Ok(()),
        }
    };
    // First the folder itself, and what is in it only then.
    check(data)?;
    let inside = match fs::read_dir(data) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        inside => inside?,
    };
    for entry in inside {
        check(&entry?.path())?;
    }
    Ok(())
}

/// Writing to a link makes the file it names, so that counts before there is one, however many links are on the way.
fn leads_to(path: &Path) -> Option<PathBuf> {
    let mut at = path.to_owned();
    // The system follows no more than 40 either.
    for _ in 0..=40 {
        if let Ok(real) = at.canonicalize() {
            return Some(real);
        }
        let dir = at.parent()?;
        match fs::read_link(&at) {
            Ok(to) => at = dir.join(to),
            Err(_) => return Some(dir.canonicalize().ok()?.join(at.file_name()?)),
        }
    }
    None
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
            assert!(settings.short_codes(), "they need no server of ours");
            // Nor is any of them written down along with the name.
            settings.set_name("Ana");
        }
        let written = fs::read_to_string(&file).unwrap();
        assert_eq!(written, "{\n  \"name\":\"Ana\"\n}\n");
    }

    #[test]
    fn call_limits_survive_restart_and_ignore_bad_fields_independently() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        assert_eq!(Settings::load(&file).camera_limits(), CallLimits::default());
        fs::write(&file, r#"{"name":"Ana","callQuality":{"height":720,"upload":128,"receive":"yes","future":1}}"#).unwrap();
        let mut saved = Settings::load(&file);
        assert_eq!(
            saved.camera_limits(),
            CallLimits {
                upload: 128,
                ..CallLimits::default()
            }
        );
        let update = |key: &str, value: Value| Msg::new().with("key", key).with("value", value);
        for bad in [
            Value::Int(-1),
            Value::Int(257),
            Value::Int(i64::MAX),
            Value::Double(128.0),
            Value::Bool(true),
            Value::from("128"),
        ] {
            assert!(saved.set_camera_limits(&update("download", bad)).is_none());
        }
        for (key, value) in [
            ("height", 144.into()),
            ("download", 64.into()),
            ("receive", false.into()),
            ("bitrate", 150.into()),
            ("fps", 10.into()),
            ("hevc", true.into()),
            ("adaptive", false.into()),
        ] {
            saved.set_camera_limits(&update(key, value)).unwrap();
        }
        let mut saved = Settings::load(&file);
        assert_eq!(
            saved.camera_limits(),
            CallLimits {
                upload: 128,
                download: 64,
                height: 144,
                receive: false,
                bitrate: 150,
                fps: 10,
                hevc: true,
                adaptive: false,
            }
        );
        assert_eq!(saved.name(), Some("Ana"));
        assert!(
            saved
                .all
                .obj("callQuality")
                .unwrap()
                .get("future")
                .is_some()
        );
        assert!(saved.camera_limits().panel(2, false).flag("voiceOver"));
        for (key, value) in [
            ("fps", 0),
            ("fps", 60),
            ("bitrate", 1),
            ("hevc", 1),
            ("reset", 1),
        ] {
            assert!(
                saved
                    .set_camera_limits(&update(key, value.into()))
                    .is_none()
            );
        }
        assert_eq!(saved.camera_limits().fps, 10);
        saved
            .set_camera_limits(&update("reset", true.into()))
            .unwrap();
        let saved = Settings::load(&file);
        assert_eq!(saved.camera_limits(), CallLimits::default());
        assert!(saved.all.obj("callQuality").unwrap().contains("future"));
    }

    #[test]
    fn a_microphone_is_remembered_until_the_system_default_is_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut settings = Settings::load(&file);
        assert_eq!(settings.microphone(), None);
        settings.set_name("Ana");
        let input = Input {
            id: "input-1".into(),
            name: "Desk Mic".into(),
        };
        // By hand, while we run.
        fs::write(&file, r#"{"name":"Ana","shortCodes":false}"#).unwrap();
        settings.set_microphone(Some(&input));
        settings.set_always_tunnel(true);
        let mut settings = Settings::load(&file);
        assert_eq!(settings.microphone(), Some(input));
        assert!(!settings.short_codes() && settings.always_tunnel());
        settings.set_microphone(None);
        assert!(settings.preview());
        settings.set_preview(false);
        let settings = Settings::load(&file);
        assert_eq!(settings.microphone(), None);
        assert!(!settings.preview());
        assert_eq!(settings.name(), Some("Ana"));
        assert!(!settings.short_codes() && settings.always_tunnel());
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

        // By hand, while we run.
        let mut old = settings;
        fs::write(&file, r#"{"name":"Zoé","shortCodes":false}"#).unwrap();
        old.set_name("Ana");
        let settings = Settings::load(&file);
        assert_eq!(settings.name(), Some("Ana"));
        assert!(!settings.short_codes());
        assert_eq!(settings.language(), None);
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
        fs::write(&theirs, "{}").unwrap();
        let file = dir.path().join("settings.json");
        for link in [&file, &file.with_extension("part")] {
            std::os::unix::fs::symlink(&theirs, link).unwrap();
            Settings {
                file: Some(file.clone()),
                ..Settings::default()
            }
            .set_name("Ana");
            assert_eq!(fs::read_to_string(&theirs).unwrap(), "{}");
            assert_eq!(Settings::load(&file).name(), Some("Ana"));
            fs::remove_file(&file).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn our_folder_never_leads_into_the_originals() {
        use std::fs::Permissions;
        use std::os::unix::fs::{PermissionsExt, symlink};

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

        // Through a folder where somebody keeps the settings of all their programs.
        fs::create_dir(at("dotfiles")).unwrap();
        for (dir, way) in [(disk, "../disk"), (beside, "../share/StremioWT/in")] {
            let [link, second] = [&data, &at("dotfiles")].map(|p| p.join("roulette.json"));
            symlink("../../dotfiles/roulette.json", &link).unwrap();
            symlink(Path::new(way).join("roulette.json"), &second).unwrap();
            assert_eq!(is_fine(), dir == disk, "through another link to {dir}");
            fs::remove_file(&link).unwrap();
            fs::remove_file(&second).unwrap();
        }
        // What cannot be looked at is not fine.
        let set_mode = |mode| fs::set_permissions(&data, Permissions::from_mode(mode));
        set_mode(0o300).unwrap();
        assert!(!is_fine() || fs::read_dir(&data).is_ok());
        set_mode(0o700).unwrap();

        fs::remove_dir(&data).unwrap();
        assert!(is_fine());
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
            assert!(settings.always_tunnel() && settings.direct().is_none());
            assert!(!settings.short_codes());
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

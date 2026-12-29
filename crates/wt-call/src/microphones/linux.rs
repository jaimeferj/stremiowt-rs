//! PipeWire gives us names through its PulseAudio service, and short blocks of sound through ALSA.

use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use pulseaudio::{Client, protocol::port_info::PortAvailable};

use super::Device;

const OURS: &str = "STREMIOWT_CALL_ALSA";
const SYSTEM: &str = "/usr/share/alsa/alsa.conf";

fn file() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    Some(dir.join(format!("stremiowt-rs-call-{}.conf", std::process::id())))
}

/// Start again with one extra configuration file, for this process only. ALSA has to see it even before the
/// loudspeaker opens. Leave a person's own PipeWire overrides alone: then we cannot promise to pin a source.
pub fn prepare() {
    let Some(path) = file() else { return };
    if env::var_os(OURS).is_some()
        || env::var_os("PIPEWIRE_ALSA").is_some()
        || env::var_os("PIPEWIRE_NODE").is_some()
        // A serial only identifies a source within one server.
        || env::var_os("PIPEWIRE_REMOTE").is_some()
        || env::var_os("PIPEWIRE_RUNTIME_DIR").is_some()
        || env::var_os("PULSE_SERVER").is_some()
        || env::var_os("PULSE_RUNTIME_PATH").is_some()
    {
        return;
    }
    let system = env::var_os("ALSA_CONFIG_PATH").unwrap_or_else(|| SYSTEM.into());
    if system.is_empty() || (system == SYSTEM && !Path::new(SYSTEM).is_file()) {
        return;
    }
    let Ok(paths) = env::join_paths(env::split_paths(&system).chain([path.clone()])) else {
        return;
    };
    if File::create_new(&path).is_err() {
        return;
    }
    // Without dont-move WirePlumber can discard an explicit target that happens to be the default today.
    let _ = Command::new("/proc/self/exe")
        .arg("call")
        .env(OURS, &path)
        .env("ALSA_CONFIG_PATH", paths)
        .env(
            "PIPEWIRE_ALSA",
            "{ node.dont-fallback = true node.dont-move = true }",
        )
        .exec();
    let _ = fs::remove_file(path);
}

fn config() -> Option<PathBuf> {
    file().filter(|path| env::var_os(OURS).as_deref() == Some(path.as_os_str()))
}

pub fn finish() {
    if let Some(path) = config() {
        let _ = fs::remove_file(path);
    }
}

/// Only a number from the sound server ever goes into ALSA's language. With a name of its own for each device
/// even a delayed open of an earlier one cannot pick up a different device. A new inode makes ALSA read it again.
pub fn input(serial: u64) -> io::Result<String> {
    let path = config().ok_or(io::ErrorKind::NotFound)?;
    let part = path.with_extension("part");
    let name = format!("stremiowt_mic_{serial}");
    let mut file = File::create_new(&part)?;
    let result = writeln!(file, "pcm.{name} {{ type pipewire capture_node \"{serial}\" hint {{ show on description \"Microphone\" }} }}")
        .and_then(|()| fs::rename(&part, path));
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result.map(|()| format!("alsa:{name}"))
}

#[derive(Default)]
pub struct Server(Option<Client>);

impl Server {
    pub async fn list(&mut self) -> Option<Vec<Device>> {
        config()?;
        let server = match self.0.take() {
            Some(server) => server,
            None => tokio::task::spawn_blocking(|| Client::from_env(c"Watch Together"))
                .await
                .ok()?
                .ok()?,
        };
        let info = server.server_info().await.ok()?;
        // Plain PulseAudio moves the stream to another source on unplug. Keep only the default there.
        if !info.server_name?.to_string_lossy().contains("PipeWire") {
            self.0 = Some(server);
            return Some(Vec::new());
        }
        let sources = server.list_sources().await.ok()?;
        self.0 = Some(server);
        Some(
            sources
                .into_iter()
                .filter_map(|source| {
                    if source.monitor_of_sink_index.is_some() {
                        return None;
                    }
                    // PipeWire pins a source, not a jack. With several ports it can switch to the internal
                    // microphone before we even hear of an unplug.
                    let mut id = source.name.into_string().ok()?;
                    match source.ports.as_slice() {
                        [] => {}
                        [port] if port.available != PortAvailable::No => {
                            id.push('/');
                            id.push_str(port.name.to_str().ok()?);
                        }
                        _ => return None,
                    }
                    let name = source.description?.to_string_lossy().into_owned();
                    let serial = std::str::from_utf8(source.props.get_bytes(c"object.serial")?)
                        .ok()?
                        .trim_end_matches('\0')
                        .parse()
                        .ok()?;
                    Some(Device { id, name, serial })
                })
                .collect(),
        )
    }
}

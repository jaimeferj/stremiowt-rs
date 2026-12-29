//! What the registry of Windows is needed for.

use std::path::{Path, PathBuf};

use tracing::warn;
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

use crate::launch::ANY_PORT;

/// What Windows can uninstall. Programs of 32 bits have a list of their own.
const INSTALLED: [&str; 2] = [
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
];
const POLICY: &str = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments";

/// The folders of the installed programs whose name starts with `name`.
pub fn folders_of(name: &str) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for of_whom in [CURRENT_USER, LOCAL_MACHINE] {
        for list in INSTALLED {
            let Ok(list) = of_whom.open(list) else {
                continue;
            };
            let programs = list.keys().into_iter().flatten();
            folders.extend(programs.filter_map(|program| {
                let program = list.open(program).ok()?;
                let is_it = program.get_string("DisplayName").ok()?.starts_with(name);
                let folder = program.get_string("InstallLocation").ok()?;
                (is_it && !folder.is_empty()).then(|| folder.into())
            }));
        }
    }
    folders
}

/// In a program that runs as administrator, the browser listens to nothing but a policy for the whole computer. It is there
/// only while Stremio starts: until this is dropped.
pub struct Policy {
    key: Key,
    program: String,
}

impl Policy {
    /// `None` for everybody else, who does not need it, and if somebody else has a policy for Stremio.
    pub fn set(exe: &Path, arguments: &str) -> Option<Policy> {
        let program = exe.file_name()?.to_str()?.to_owned();
        let key = LOCAL_MACHINE.create(POLICY).ok()?;
        // One of ours can be left if the program was killed.
        if key
            .get_string(&program)
            .is_ok_and(|theirs| !theirs.ends_with(ANY_PORT))
        {
            warn!("somebody else's policy for Stremio's browser is left as it is");
            return None;
        }
        if let Err(e) = key.set_string(&program, arguments) {
            warn!("no policy for Stremio's browser: {e}");
            return None;
        }
        Some(Policy { key, program })
    }
}

impl Drop for Policy {
    fn drop(&mut self) {
        if let Err(e) = self.key.remove_value(&self.program) {
            warn!("the policy for Stremio's browser stays: {e}");
        }
    }
}

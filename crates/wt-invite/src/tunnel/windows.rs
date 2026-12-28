//! What the tunnel needs from Windows.

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::LazyLock;

use win32job::{ExtendedLimitInfo, Job, JobError};

pub const PROGRAM: &str = "cloudflared.exe";

/// The only 64-bit one there is. Windows on ARM runs it too.
pub const BUILD: Option<&str> = Some("windows-amd64.exe");

/// Nothing to do: what makes a program is its name, and the data directory is already the person's own.
pub fn make_runnable(_: &File) -> io::Result<()> {
    Ok(())
}

/// A job object: Windows ends what is in it when its last handle closes. Ours is never closed, so that happens when we
/// die, whatever the way.
#[derive(Clone, Copy)]
pub struct Guard;

impl Guard {
    pub const USUAL: Self = Self;

    pub fn spawn(self, program: &Path, set_up: impl FnOnce(&mut Command)) -> io::Result<Child> {
        static JOB: LazyLock<Result<Job, JobError>> = LazyLock::new(|| {
            Job::create_with_limit_info(ExtendedLimitInfo::new().limit_kill_on_job_close())
        });
        /// `cloudflared` is a console program: without this, a console opens next to our window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let mut command = Command::new(program);
        command.creation_flags(CREATE_NO_WINDOW);
        set_up(&mut command);
        let child = command.spawn()?;
        let held = JOB.as_ref().map_err(ToString::to_string).and_then(|job| {
            job.assign_process(child.as_raw_handle() as isize)
                .map_err(|e| e.to_string())
        });
        if let Err(e) = held {
            tracing::warn!("cloudflared will go on running if this app is killed: {e}");
        }
        Ok(child)
    }
}

//! The app is one program, which Windows lets be renamed while it runs.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sysbeat_plugins::rename;

use super::{UPDATED, answers, stays};
use crate::Release;

/// How long a new app has to run before the old one gives up its place.
const SETTLE: Duration = Duration::from_secs(2);

pub fn target() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// Only macOS has disk images.
pub fn detach_left(_work: &Path) -> io::Result<()> {
    Ok(())
}

/// Windows has no one step for it.
pub fn exchange(_target: &Path, _new: &Path) -> io::Result<bool> {
    Ok(false)
}

/// The download is the program itself, and its hash was checked. It is taken if it starts.
pub fn prepare(
    file: &Path,
    work: &Path,
    (release, _certificate): (&Release, &[u8]),
) -> Result<PathBuf, String> {
    // Windows only runs what is named as a program.
    let program = work.join("new.exe");
    rename(file, &program).map_err(|error| format!("The download: {error}"))?;
    answers(&program, &release.version)?;
    Ok(program)
}

pub fn start(app: &Path) -> Result<(), String> {
    let failed = |error: io::Error| format!("Can't start the new version: {error}");
    let mut new = Command::new(app)
        .args([UPDATED, &std::process::id().to_string()])
        .spawn()
        .map_err(failed)?;
    if !stays(&mut new, SETTLE).map_err(failed)? {
        return Err("The new version ended at once".into());
    }
    Ok(())
}

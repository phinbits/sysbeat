//! The folder beside the app that an install works in, and who may use it.

use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::Path;

use sha2::{Digest, Sha256};
use sysbeat_plugins::when_free;

use crate::system;

/// In the folder the app is in, so that all moves stay on one disk.
pub(crate) const WORK: &str = ".sysbeat-update";

/// One install or tidy at a time for the app at `target`, also across copies of it, which macOS can
/// start. `None` while another has it. It ends when the file is dropped.
pub(crate) fn lock(target: &Path) -> Option<File> {
    let hash = Sha256::digest(target.as_os_str().as_encoded_bytes());
    let id: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    let path = std::env::temp_dir().join(format!("sysbeat-update-{id}.lock"));
    let mut open = File::options();
    let opened = open.create(true).truncate(false).write(true).open(&path);
    let locked = opened.and_then(|file| {
        file.try_lock()?;
        Ok(file)
    });
    locked
        .inspect_err(|error| eprintln!("sysbeat: update: {}: {error}", path.display()))
        .ok()
}

/// Removes the folder with all in it, after closing a disk image that was left open there.
pub(crate) fn clear(folder: &Path) -> io::Result<()> {
    system::detach_left(folder)?;
    match when_free(|| fs::remove_dir_all(folder)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

//! The folder beside the app that an install works in, and who may use it.

use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sysbeat_plugins::when_free;

use crate::system;

/// In the folder the app is in, so that all moves stay on one disk.
pub(crate) const WORK: &str = ".sysbeat-update";

/// Ends when it is dropped.
pub(crate) struct Lock(File);

impl Drop for Lock {
    /// Closing the file isn't enough: a process that another thread is just starting has it open too.
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            eprintln!("sysbeat: update: {error}");
        }
    }
}

/// One install or tidy at a time for the app at `target`, also across copies of it, which macOS can
/// start. `None` while another has it.
pub(crate) fn lock(target: &Path) -> Option<Lock> {
    let path = lock_file(target);
    let mut open = File::options();
    let opened = open.create(true).truncate(false).write(true).open(&path);
    let locked = opened.and_then(|file| {
        file.try_lock()?;
        Ok(Lock(file))
    });
    locked
        .inspect_err(|error| eprintln!("sysbeat: update: {}: {error}", path.display()))
        .ok()
}

fn lock_file(target: &Path) -> PathBuf {
    let hash = Sha256::digest(target.as_os_str().as_encoded_bytes());
    let id: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir().join(format!("sysbeat-update-{id}.lock"))
}

/// Removes the folder with all in it, after closing a disk image that was left open there.
pub(crate) fn clear(folder: &Path) -> io::Result<()> {
    system::detach_left(folder)?;
    match when_free(|| fs::remove_dir_all(folder)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As a process that another thread is just starting has it.
    #[test]
    fn a_lock_ends_even_if_its_file_is_still_open_elsewhere() {
        let app = std::env::temp_dir().join(format!("sysbeat-lock-test-{}", std::process::id()));
        let held = lock(&app).unwrap();
        let elsewhere = held.0.try_clone().unwrap();
        assert!(lock(&app).is_none());
        drop(held);
        assert!(lock(&app).is_some());
        drop(elsewhere);
        fs::remove_file(lock_file(&app)).unwrap();
    }
}

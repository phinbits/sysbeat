//! Downloads a release and puts it in place of the running app, with a way back at every step.

use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use sysbeat_plugins::{Curl, rename, when_free};

use crate::work::{WORK, clear, lock};
use crate::{Download, REPO, Release, certificate, system};

const DOWNLOAD_TIME: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq)]
pub enum Failed {
    /// The app is somewhere it can't replace itself.
    Elsewhere,
    /// Why, for the log. The old app is as it was.
    Broken(String),
    /// The new app is in place, didn't start, and the old one couldn't go back: it stays in the
    /// work folder.
    Stranded(String),
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self::Broken(why)
    }
}

/// What differs from system to system, which tests replace.
pub(crate) struct Steps<'a> {
    pub net: &'a dyn Download,
    /// Makes of the downloaded file what takes the app's place, in the work folder.
    pub prepare: &'a dyn Fn(&Path, &Path) -> Result<PathBuf, String>,
    pub start: &'a dyn Fn(&Path) -> Result<(), String>,
}

/// Installs `release` and starts it. The caller quits after this went well.
pub fn install(release: &Release) -> Result<(), Failed> {
    let certificate = certificate().ok_or_else(|| "This build has no updates".to_owned())?;
    let target = system::target().ok_or(Failed::Elsewhere)?;
    let prepare = |file: &Path, work: &Path| system::prepare(file, work, (release, certificate));
    let steps = Steps {
        net: &Curl,
        prepare: &prepare,
        start: &system::start,
    };
    replace(release, &target, &steps)
}

pub(crate) fn replace(release: &Release, target: &Path, steps: &Steps) -> Result<(), Failed> {
    let work = target.parent().ok_or(Failed::Elsewhere)?.join(WORK);
    let lock = lock(target).ok_or_else(|| "Another install is running".to_owned())?;
    clear(&work)
        .and_then(|()| fs::create_dir(&work))
        .map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Failed::Elsewhere,
            _ => Failed::Broken(format!("No folder to download into: {error}")),
        })?;
    let done = put(release, (target, &work), steps);
    // Without an app at its path, or without the way back, the old one is only in there.
    let needed = matches!(done, Err(Failed::Stranded(_))) || !target.exists();
    if done.is_err() {
        if needed {
            // For as long as this process runs, so that no other try or tidy of it removes the old
            // one. A later start does, and only once all of it has started.
            std::mem::forget(lock);
        } else if let Err(error) = clear(&work) {
            eprintln!("sysbeat: update: {error}");
        }
    }
    done
}

fn put(release: &Release, (target, work): (&Path, &Path), steps: &Steps) -> Result<(), Failed> {
    let version = &release.version;
    let url = format!("{REPO}/releases/download/v{version}/{}", Release::file());
    let limits = (DOWNLOAD_TIME, release.size);
    steps.net.download(&[url], work, limits)?;
    let file = work.join("0");
    check(&file, release)?;
    let new = (steps.prepare)(&file, work)?;
    // Else a power cut could leave an empty app, after the old one is gone.
    flush(&new).map_err(|error| format!("Can't write the new app: {error}"))?;
    // With the app's ending, so that it can be started by hand.
    let mut old = work.join("old");
    old.set_extension(target.extension().unwrap_or_default());
    let kept =
        swap(target, &new, &old).map_err(|error| format!("Can't replace the app: {error}"))?;
    if let Err(why) = (steps.start)(target) {
        let back = swap(target, &kept, &new);
        back.map_err(|error| Failed::Stranded(format!("{why}. Can't go back: {error}")))?;
        return Err(why.into());
    }
    Ok(())
}

/// Has the disk hold the file, or all of the folder.
fn flush(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if !entry.file_type()?.is_symlink() {
                flush(&entry.path())?;
            }
        }
        // Windows can't open a folder like this, and only installs a single file.
        if cfg!(windows) {
            return Ok(());
        }
    }
    let mut open = fs::File::options();
    // Windows only writes out what was opened for writing.
    open.read(true).write(cfg!(windows));
    when_free(|| open.open(path))?.sync_all()
}

/// Whether `file` has the size and hash that were signed.
fn check(file: &Path, release: &Release) -> Result<(), String> {
    let failed = |error: io::Error| format!("The download: {error}");
    let mut file = fs::File::open(file).map_err(failed)?;
    if file.metadata().map_err(failed)?.len() != release.size {
        return Err("The download has the wrong size".into());
    }
    let (mut hash, mut part) = (Sha256::new(), [0; 64 * 1024]);
    loop {
        match file.read(&mut part).map_err(failed)? {
            0 => break,
            count => hash.update(&part[..count]),
        }
    }
    let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hash != release.sha256 {
        return Err("The download has the wrong checksum".into());
    }
    Ok(())
}

/// Puts `new` where `target` is, and returns where the old one is now. If that fails, `target` is as
/// before. On macOS the two change places in one step, so that there is always an app at `target`.
/// Elsewhere, and on a disk that can't, the old one goes to `spare` first.
fn swap(target: &Path, new: &Path, spare: &Path) -> io::Result<PathBuf> {
    if system::exchange(target, new)? {
        return Ok(new.to_owned());
    }
    rename(target, spare)?;
    rename(new, target).inspect_err(|_| {
        if let Err(error) = rename(spare, target) {
            eprintln!(
                "sysbeat: update: the app stays at {}: {error}",
                spare.display()
            );
        }
    })?;
    Ok(spare.to_owned())
}

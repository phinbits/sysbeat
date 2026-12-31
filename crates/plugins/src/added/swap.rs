//! Replaces the files of a plugin one by one, in a way that can be undone.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Added;
use super::files::is_inside;
use super::github::SHOWN;
use super::paths::folders;
use super::place::cant_update;
use crate::text::shown;

/// What was done, in that order, to undo it.
#[derive(Default)]
pub struct Moves(Vec<Step>);

enum Step {
    Made(PathBuf),
    Moved { from: PathBuf, to: PathBuf },
}

impl Moves {
    /// Has the files of `added` take the place of those of `old`, which go `aside`.
    pub fn swap(
        &mut self,
        (new, added): (&Path, &Added),
        (place, old): (&Path, &Added),
        aside: &Path,
    ) -> Result<(), String> {
        for path in old.files.paths().filter(|path| is_inside(place, path)) {
            let file = place.join(path);
            // A folder in its place is somebody else's.
            if file.symlink_metadata().is_ok_and(|about| !about.is_dir()) {
                self.go(file, aside.join(path)).map_err(cant_update)?;
            }
        }
        remove_empty(place, old);
        for path in added.files.paths() {
            let file = place.join(path);
            if !is_free(place, path) {
                let path = shown(path, SHOWN);
                return Err(format!("Your own {path} is in the way of a new file"));
            }
            self.go(new.join(path), file).map_err(cant_update)?;
        }
        Ok(())
    }

    fn go(&mut self, from: PathBuf, to: PathBuf) -> io::Result<()> {
        if let Some(folder) = to.parent() {
            let missing = folder
                .ancestors()
                .take_while(|f| f.symlink_metadata().is_err());
            let missing: Vec<PathBuf> = missing.map(Path::to_owned).collect();
            fs::create_dir_all(folder)?;
            self.0.extend(missing.into_iter().rev().map(Step::Made));
        }
        rename(&from, &to)?;
        self.0.push(Step::Moved { from, to });
        Ok(())
    }

    /// The last step first, so that a folder made for new files is gone before an old file takes its
    /// place again. Goes on after a failure, and returns the first.
    pub fn undo(self) -> io::Result<()> {
        let mut undone = Ok(());
        for step in self.0.into_iter().rev() {
            match step {
                // Fails for one that something else was put into, which is meant to stay.
                Step::Made(folder) => {
                    let _ = fs::remove_dir(folder);
                }
                Step::Moved { from, to } => undone = undone.and(back(&to, &from)),
            }
        }
        undone
    }
}

/// Moves a file back to where it was, whose folder may be gone.
fn back(file: &Path, place: &Path) -> io::Result<()> {
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder)?;
    }
    rename(file, place)
}

/// Whether nothing is at `path`, and no file or link where a folder on the way has to be.
fn is_free(place: &Path, path: &str) -> bool {
    let is_missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let mut on_the_way = folders(path).map(|folder| place.join(folder));
    let passable = on_the_way.all(|folder| match folder.symlink_metadata() {
        Ok(about) => about.is_dir(),
        Err(error) => is_missing(&error),
    });
    let there = place.join(path).symlink_metadata();
    passable && there.is_err_and(|error| is_missing(&error))
}

/// The folders that only had files of `old`, the inner ones first.
fn remove_empty(place: &Path, old: &Added) {
    let all: BTreeSet<&str> = old.files.paths().flat_map(folders).collect();
    for folder in all.into_iter().rev() {
        // Fails for one that has something else, which is meant to stay.
        if is_inside(place, folder) {
            let _ = fs::remove_dir(place.join(folder));
        }
    }
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    when_free(|| fs::rename(from, to))
}

/// Tries again while another program is in the way. On Windows a command that was just stopped may
/// hold its folder for a moment longer, and a virus scanner a file that was just made.
pub fn when_free<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = if cfg!(windows) { 40 } else { 0 };
    loop {
        match act() {
            Err(error) if tries > 0 && is_held(&error) => {
                tries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Whether another program is in the way, on Windows.
fn is_held(error: &io::Error) -> bool {
    /// `ERROR_SHARING_VIOLATION`, which has no kind of its own.
    const SHARED: i32 = 32;
    error.kind() == io::ErrorKind::PermissionDenied
        || cfg!(windows) && error.raw_os_error() == Some(SHARED)
}

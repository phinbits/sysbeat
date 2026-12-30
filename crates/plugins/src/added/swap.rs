//! Replaces the files of a plugin one by one, in a way that can be undone.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Added;
use super::files::is_inside;
use super::place::cant_update;
use crate::text::shown;

/// Files that were moved and folders that were made for them, to undo it.
#[derive(Default)]
pub struct Moves {
    moved: Vec<(PathBuf, PathBuf)>,
    made: Vec<PathBuf>,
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
                let path = shown(path, 60);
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
            self.made.extend(missing.into_iter().rev());
        }
        rename(&from, &to)?;
        self.moved.push((from, to));
        Ok(())
    }

    pub fn undo(&mut self) -> io::Result<()> {
        for (from, to) in std::mem::take(&mut self.moved).into_iter().rev() {
            if let Some(folder) = from.parent() {
                fs::create_dir_all(folder)?;
            }
            rename(&to, &from)?;
        }
        for folder in self.made.iter().rev() {
            // Fails for one that an old file needs too.
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }
}

/// Whether nothing is at `path`, and no file or link where a folder on the way has to be.
fn is_free(place: &Path, path: &str) -> bool {
    let is_missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let mut on_the_way = path
        .match_indices('/')
        .map(|(at, _)| place.join(&path[..at]));
    let passable = on_the_way.all(|folder| match folder.symlink_metadata() {
        Ok(about) => about.is_dir(),
        Err(error) => is_missing(&error),
    });
    let there = place.join(path).symlink_metadata();
    passable && there.is_err_and(|error| is_missing(&error))
}

/// The folders that only had files of `old`, the inner ones first.
fn remove_empty(place: &Path, old: &Added) {
    let paths = old.files.paths();
    let folders = paths.flat_map(|path| path.match_indices('/').map(|(at, _)| &path[..at]));
    let folders: BTreeSet<&str> = folders.collect();
    for folder in folders.into_iter().rev() {
        // Fails for one that has something else, which is meant to stay.
        if is_inside(place, folder) {
            let _ = fs::remove_dir(place.join(folder));
        }
    }
}

/// On Windows a command that was just stopped may hold its folder for a moment longer.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = if cfg!(windows) { 40 } else { 0 };
    loop {
        match fs::rename(from, to) {
            Err(error) if tries > 0 && error.kind() == io::ErrorKind::PermissionDenied => {
                tries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

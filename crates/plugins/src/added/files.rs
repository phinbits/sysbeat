//! The downloaded files of a plugin by their hashes, and what became of them.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::Path;
use std::time::UNIX_EPOCH;

use rune_json::Value;
use sha2::{Digest, Sha256};

use super::github::{LARGEST, LARGEST_SUM};
use super::object;
use super::paths::{folders, is_safe};

/// The SHA-256 of each, by its path from the plugin's folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files(pub BTreeMap<String, String>);

/// What a file is now.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Hash(String),
    /// It, or all files together, grew past what a download can be. When it changed stands for what
    /// is in it, so that looking at it stays cheap.
    Large(u64, u128),
    /// Also when something else is in its place.
    Missing,
}

impl State {
    pub fn spelled(&self) -> String {
        match self {
            Self::Hash(hash) => hash.clone(),
            Self::Large(size, at) => format!("{size} bytes at {at}"),
            Self::Missing => "missing".to_owned(),
        }
    }

    /// Never follows a link, neither at the end nor on the way. It is read only if `left` has room
    /// for it, in bytes.
    fn of(folder: &Path, path: &str, left: &mut u64) -> Self {
        if !is_inside(folder, path) {
            return Self::Missing;
        }
        let file = folder.join(path);
        let Ok(about) = file.symlink_metadata() else {
            return Self::Missing;
        };
        if !about.is_file() {
            return Self::Missing;
        }
        let room = left.checked_sub(about.len());
        let Some(room) = room.filter(|_| about.len() <= LARGEST) else {
            let at = about.modified().ok();
            let at = at.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
            return Self::Large(about.len(), at.map_or(0, |at| at.as_nanos()));
        };
        *left = room;
        hash_file(&file).map_or(Self::Missing, Self::Hash)
    }
}

/// Whether `folder` and every folder on the way to `path` are folders and no links.
pub fn is_inside(folder: &Path, path: &str) -> bool {
    is_folder(folder) && no_link_to(folder, path)
}

/// The same, but `folder` itself may be a link.
pub fn no_link_to(folder: &Path, path: &str) -> bool {
    folders(path).all(|inner| is_folder(&folder.join(inner)))
}

fn is_folder(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|about| about.is_dir())
}

impl Files {
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub fn states(&self, folder: &Path) -> Vec<(&str, State)> {
        let mut left = LARGEST_SUM;
        let paths = self.paths();
        paths
            .map(|path| (path, State::of(folder, path, &mut left)))
            .collect()
    }

    /// Whether those are the downloaded ones.
    pub fn are(&self, states: &[(&str, State)]) -> bool {
        let same = |(path, state): &(&str, State)| match state {
            State::Hash(hash) => self.0.get(*path) == Some(hash),
            _ => false,
        };
        states.iter().all(same)
    }

    pub fn read(value: &Value) -> Option<Self> {
        let files = value.as_object()?.iter().map(|(path, hash)| {
            let path = Some(path.clone()).filter(|path| is_safe(path))?;
            Some((path, hash.as_str()?.to_owned()))
        });
        files.collect::<Option<_>>().map(Self)
    }

    pub fn write(&self) -> Value {
        let files = self.0.iter();
        object(files.map(|(path, hash)| (path.clone(), hash.as_str().into())))
    }
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Of no more than a download can be.
pub fn hash_file(file: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)?
        .take(LARGEST + 1)
        .read_to_end(&mut bytes)?;
    Ok(hash(&bytes))
}

//! The list of a release's files, `update.txt`. Its signature was checked, and still only this exact
//! form is taken.

use crate::version::{number, numbers};

const HEADER: &str = "phinbits-update 1";
const APP: &str = "app sysbeat";
/// In the order the list has them.
const FILES: [&str; 2] = ["Sysbeat.dmg", "Sysbeat.exe"];
/// Which of them is for this system.
const OWN: usize = if cfg!(windows) { 1 } else { 0 };
/// Of a file, in bytes.
const LARGEST: u64 = 200 * 1024 * 1024;

/// A release, and its file for this system.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// As in "0.2.0".
    pub version: String,
    pub size: u64,
    pub sha256: String,
}

impl Release {
    pub fn file() -> &'static str {
        FILES[OWN]
    }

    pub(crate) fn parse(list: &[u8]) -> Result<Self, String> {
        Self::read(list).ok_or_else(|| "The list of files isn't one this version knows".into())
    }

    fn read(list: &[u8]) -> Option<Self> {
        let mut lines = std::str::from_utf8(list)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if lines.next()? != HEADER || lines.next()? != APP {
            return None;
        }
        let version = lines.next()?.strip_prefix("version ")?;
        numbers(version)?;
        let mut files = Vec::new();
        for name in FILES {
            files.push(file(lines.next()?, name)?);
        }
        let (size, sha256) = files.swap_remove(OWN);
        lines.next().is_none().then(|| Self {
            version: version.to_owned(),
            size,
            sha256,
        })
    }

    pub(crate) fn is_newer_than(&self, running: &str) -> bool {
        is_newer(&self.version, running)
    }
}

pub(crate) fn is_newer(version: &str, running: &str) -> bool {
    numbers(version) > numbers(running)
}

/// The size and hash in the line of the file `name`.
fn file(line: &str, name: &str) -> Option<(u64, String)> {
    let mut words = line.strip_prefix("file ")?.split(' ');
    if words.next()? != name {
        return None;
    }
    let size = number(words.next()?)?;
    let hash = words.next()?;
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    let fits = (1..=LARGEST).contains(&size) && hash.len() == 64 && hash.bytes().all(hex);
    (fits && words.next().is_none()).then(|| (size, hash.to_owned()))
}

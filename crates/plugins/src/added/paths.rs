//! Which paths of a repo may become files on this computer, on macOS as on Windows.

use std::collections::HashMap;
use std::fmt::Write;

const LONGEST: usize = 200;
/// Devices on Windows, with any ending.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Whether `path` stays inside its folder and is a plain name on every system.
pub fn is_safe(path: &str) -> bool {
    path.len() <= LONGEST && path.split('/').all(is_safe_name)
}

/// Endings of files that Explorer reads to draw a folder, and that can have it contact a server.
const ACTING: [&str; 7] = [
    ".url",
    ".website",
    ".scf",
    ".lnk",
    ".theme",
    ".library-ms",
    ".searchconnector-ms",
];
const ACTING_NAMES: [&str; 2] = ["desktop.ini", "autorun.inf"];

/// Whether the file at `path` can do something on Windows once its folder is looked at.
pub fn acts_when_seen(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = name.to_ascii_lowercase();
    ACTING.iter().any(|ending| name.ends_with(ending)) || ACTING_NAMES.contains(&name.as_str())
}

/// The folders on the way to `path`, the outer ones first.
pub fn folders(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(at, _)| &path[..at])
}

fn is_safe_name(name: &str) -> bool {
    let plain = |c: char| (c.is_ascii_graphic() || c == ' ') && !"<>:\"|?*\\/".contains(c);
    // Windows drops a dot or space at the end, so that another name would mean the same file.
    let ends_well = !name.ends_with(['.', ' ']) && !name.starts_with(' ');
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end().to_ascii_lowercase();
    let port = ["com", "lpt"].iter().any(|device| {
        let number = stem.strip_prefix(device);
        number.is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
    });
    !name.is_empty()
        && ends_well
        && name.chars().all(plain)
        && !port
        && !DEVICES.contains(&stem.as_str())
        && !name.eq_ignore_ascii_case(".git")
}

/// The first of `files` whose name, or that of a folder on its way, is taken by another one where
/// upper and lower case are the same.
pub fn clash<'a>(files: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut taken: HashMap<String, (&str, bool)> = HashMap::new();
    files.into_iter().find(|path| {
        let on_the_way = folders(path).map(|folder| (folder, false));
        let mut entries = on_the_way.chain([(*path, true)]);
        entries.any(|entry| {
            let (start, is_file) = entry;
            let before = taken.insert(start.to_ascii_lowercase(), entry);
            before.is_some_and(|before| before != entry || is_file)
        })
    })
}

/// For a URL. Slashes stay.
pub fn encoded(path: &str) -> String {
    let mut all = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~/".contains(&byte) {
            all.push(byte.into());
        } else {
            // Writing to a text can't fail.
            let _ = write!(all, "%{byte:02X}");
        }
    }
    all
}

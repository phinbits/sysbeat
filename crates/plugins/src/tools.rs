//! Where programs are. An app started from Finder or at login has a bare `PATH`, without the folders
//! that Homebrew and the CLIs' own installers use.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

/// The program word that stands for this app's own executable.
pub const SELF: &str = "sysbeat";

/// Looked in after `PATH`. The one list of such folders.
fn usual() -> Vec<PathBuf> {
    let home = env::home_dir().unwrap_or_default();
    let in_home = |folder: &str| home.join(folder);
    if cfg!(windows) {
        let from = |name: &str, folder: &str| {
            let base = env::var_os(name).map(PathBuf::from)?;
            Some(base.join(folder))
        };
        // npm, the native installers of Claude Code and others, winget, Bun.
        let folders = [
            from("APPDATA", "npm"),
            Some(in_home(".local\\bin")),
            from("LOCALAPPDATA", "Microsoft\\WinGet\\Links"),
            Some(in_home(".bun\\bin")),
        ];
        return folders.into_iter().flatten().collect();
    }
    // Homebrew, the native installers, Claude Code's older one, Bun, npm without root.
    vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        in_home(".local/bin"),
        in_home(".claude/local"),
        in_home(".bun/bin"),
        in_home(".npm-global/bin"),
    ]
}

fn folders() -> Vec<PathBuf> {
    let own = env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = env::split_paths(&own).collect();
    for folder in usual() {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The `PATH` for what this app starts.
pub fn path() -> OsString {
    // Fails only for a folder with the separator in its name, which the own `PATH` can't have.
    env::join_paths(folders()).unwrap_or_else(|_| env::var_os("PATH").unwrap_or_default())
}

/// The `curl` that comes with the system, and no other.
pub fn curl() -> Option<PathBuf> {
    let program = if cfg!(windows) {
        let system = env::var_os("SystemRoot").map(PathBuf::from)?;
        system.join("System32\\curl.exe")
    } else {
        PathBuf::from("/usr/bin/curl")
    };
    Some(program).filter(|program| program.is_file())
}

/// The file that running `name` would start.
pub fn find(name: &str) -> Option<PathBuf> {
    find_in(&folders(), name)
}

fn find_in(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    // On Windows npm installs a `.cmd`, which only runs when named in full.
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd"]
    } else {
        &[""]
    };
    let files = folders.iter().flat_map(|folder| {
        let names = endings.iter().map(move |end| format!("{name}{end}"));
        names.map(move |name| folder.join(name))
    });
    files.into_iter().find(|file| file.is_file())
}

/// With a leading `~/` read as the home folder.
pub fn home_path(path: &str) -> PathBuf {
    let rest = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\"));
    match (rest, env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_in_the_first_folder_that_has_it() {
        let root = env::temp_dir().join(format!("sysbeat-tools-{}", std::process::id()));
        let folders = [root.join("empty"), root.join("first"), root.join("second")];
        let name = if cfg!(windows) { "tool.cmd" } else { "tool" };
        for folder in &folders[1..] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), "").unwrap();
        }
        assert_eq!(find_in(&folders, "tool"), Some(folders[1].join(name)));
        assert_eq!(find_in(&folders, "other"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_a_leading_tilde_is_the_home_folder() {
        assert_eq!(home_path("/a/~/b"), PathBuf::from("/a/~/b"));
        let home = env::home_dir().unwrap();
        assert_eq!(home_path("~/.claude-work"), home.join(".claude-work"));
    }
}

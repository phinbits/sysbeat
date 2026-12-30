//! Brings a plugin into the user's folder. All of it is put together and checked beside that folder,
//! where nothing takes it for a plugin, and is then moved into place at once or not at all.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::files::{Files, hash_file, is_inside};
use super::github::{self, Entry, Fetch, SHOWN};
use super::swap::{Moves, rename};
use super::{Added, Link, Records};
use crate::manifest::{ID, is_id_char};
use crate::text::shown;
use crate::{bundled, contents};

/// What to download.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub link: Link,
    /// Of the plugin's folder.
    pub name: String,
    /// What is there already, for an update.
    pub known: Option<Added>,
}

pub enum Answer {
    UpToDate,
    Ready(Box<Ready>),
}

/// A checked plugin that waits to be moved into place. Dropping it leaves nothing.
pub struct Ready {
    name: String,
    added: Added,
    incoming: Incoming,
}

/// A new folder for what isn't in place.
struct Incoming(PathBuf);

impl Incoming {
    fn new(plugins: &Path) -> io::Result<Self> {
        let all = all_incoming(plugins);
        fs::create_dir_all(&all)?;
        // Not one name for all, as what a plugin left there may refuse to be deleted.
        let folder = all.join(now().to_string());
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }

    fn folder(&self, name: &str) -> io::Result<PathBuf> {
        let folder = self.0.join(name);
        fs::create_dir(&folder)?;
        Ok(folder)
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        discard(&self.0);
        // Fails while there is another.
        let _ = self.0.parent().map(fs::remove_dir);
    }
}

fn all_incoming(plugins: &Path) -> PathBuf {
    plugins.with_file_name("incoming")
}

/// In nanoseconds, so no two are the same.
fn now() -> u128 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_nanos())
}

fn discard(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            eprintln!("sysbeat: {}: {error}", folder.display());
        }
        _ => {}
    }
}

/// Removes what a download left that was cut off with the app.
pub fn tidy(plugins: &Path) {
    discard(&all_incoming(plugins));
}

/// What the plugin's folder is called: the owner, the repo and the folder in it. Never like a
/// bundled plugin, whose place it would take, nor like one that is there.
pub fn folder_name(plugins: &Path, link: &Link, records: &Records) -> Result<String, String> {
    let taken: BTreeSet<String> = match fs::read_dir(plugins) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
        Err(error) => return Err(format!("Plugins folder: {error}")),
    };
    let is_free = |name: &str| {
        let name = name.to_lowercase();
        let known = records.keys().any(|known| known.to_lowercase() == name);
        !known && !taken.contains(&name) && bundled::names().all(|bundled| bundled != name)
    };
    let whole = [&link.owner, &link.repo, &link.folder];
    let whole = whole.map(String::as_str).join("-");
    let whole = whole.trim_end_matches('-');
    let plain = |c: char| if is_id_char(c) { c } else { '-' };
    let whole: String = whole.chars().map(plain).take(ID).collect();
    if is_free(&whole) {
        return Ok(whole);
    }
    let numbered = (2..100).map(|number| {
        let end = format!("-{number}");
        let start: String = whole.chars().take(ID - end.len()).collect();
        start + &end
    });
    let mut free = numbered.into_iter().filter(|name| is_free(name));
    free.next()
        .ok_or_else(|| "Too many plugins of that name".into())
}

/// Downloads what `request` says and checks it as the app reads it. Runs nothing of it.
pub fn download(fetch: &dyn Fetch, plugins: &Path, request: &Request) -> Result<Answer, String> {
    let link = &request.link;
    let (version, tree) = github::version(fetch, link)?;
    let known = request.known.as_ref();
    if known.is_some_and(|known| known.version.commit == version.commit) {
        return Ok(Answer::UpToDate);
    }
    let repo_id = github::repo_id(fetch, link)?;
    // A record from before the id was kept has none.
    if known
        .and_then(|known| known.repo_id)
        .is_some_and(|known| known != repo_id)
    {
        return Err(ANOTHER_REPO.into());
    }
    let entries = github::files(fetch, link, &tree)?;
    let on_disk = |error: io::Error| format!("Can't save the download: {error}");
    let incoming = Incoming::new(plugins).map_err(on_disk)?;
    let parts = incoming.folder("parts").map_err(on_disk)?;
    let new = incoming.folder("new").map_err(on_disk)?.join(&request.name);
    let urls: Vec<String> = entries
        .iter()
        .map(|entry| link.raw(&version.commit, &entry.path))
        .collect();
    fetch.download(&urls, &parts)?;
    let mut files = Files::default();
    for (number, entry) in entries.into_iter().enumerate() {
        let hash = take(&parts.join(number.to_string()), &new, &entry)?;
        files.0.insert(entry.path, hash);
    }
    contents::read(&new)?;
    Ok(Answer::Ready(Box::new(Ready {
        name: request.name.clone(),
        added: Added {
            link: link.clone(),
            repo_id: Some(repo_id),
            version,
            nonce: now().to_string(),
            files,
        },
        incoming,
    })))
}

const ANOTHER_REPO: &str = "Another repo has that name now, maybe somebody else's. If you trust it, \
                            remove the plugin and add it again";

/// Moves a downloaded file to where it belongs in `folder`, and returns its hash.
fn take(part: &Path, folder: &Path, entry: &Entry) -> Result<String, String> {
    let path = shown(&entry.path, SHOWN);
    let about = part.symlink_metadata();
    if !about.is_ok_and(|a| a.is_file() && a.len() == entry.size) {
        return Err(format!("GitHub didn't send all of {path}"));
    }
    let moved = || {
        let hash = hash_file(part)?;
        let file = folder.join(&entry.path);
        fs::create_dir_all(file.parent().unwrap_or(folder))?;
        if file.symlink_metadata().is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(part, &file)?;
        #[cfg(unix)]
        if entry.runs {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
        }
        Ok(hash)
    };
    moved().map_err(|error: io::Error| format!("Can't save {path}: {error}"))
}

impl Ready {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn added(&self) -> &Added {
        &self.added
    }

    fn new_folder(&self) -> PathBuf {
        self.incoming.0.join("new").join(&self.name)
    }

    /// Moves a new plugin into place.
    pub fn add_to(self, plugins: &Path) -> Result<(), String> {
        let place = plugins.join(&self.name);
        if place.symlink_metadata().is_ok() {
            return Err(format!("There is a folder {} already", self.name));
        }
        let moved = fs::create_dir_all(plugins).and_then(|()| rename(&self.new_folder(), &place));
        moved.map_err(|error| format!("Can't add the plugin: {error}"))
    }

    /// Replaces the files of `old`, whose command must have ended, and keeps all others. After a
    /// failure the old ones are back.
    pub fn replace(&self, plugins: &Path, old: &Added) -> Result<(), String> {
        let place = plugins.join(&self.name);
        if !is_inside(&place, "") {
            return Err("The plugin's folder is gone".into());
        }
        let aside = aside(plugins, &self.name).map_err(cant_update)?;
        let mut moves = Moves::default();
        let swapped = moves.swap((&self.new_folder(), &self.added), (&place, old), &aside);
        swapped.map_err(|why| take_back(moves, why, &aside))?;
        discard(&aside);
        Ok(())
    }
}

/// A new folder for the old files. It isn't in `incoming`, which is cleared at the next start: they
/// are the only copy if this is cut off or can't be undone.
fn aside(plugins: &Path, name: &str) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let folder = plugins.with_file_name(format!("{name}-old-{number}"));
        match fs::create_dir(&folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            made => return made.map(|()| folder),
        }
    }
}

/// Undoes an update that failed, and returns what to say. What can't go back stays `aside`.
pub(super) fn take_back(moves: Moves, why: String, aside: &Path) -> String {
    let Err(error) = moves.undo() else {
        discard(aside);
        return why;
    };
    // Works only if nothing is left in it.
    if fs::remove_dir(aside).is_ok() {
        return format!("{why}. Some new files couldn't be removed: {error}");
    }
    let name = aside.file_name().unwrap_or_default().to_string_lossy();
    format!(
        "{why}. Some old files couldn't be put back: {error}. They are in the folder {name}, beside \
         the plugins folder"
    )
}

pub fn cant_update(error: io::Error) -> String {
    format!("Can't update the plugin: {error}")
}

/// Deletes the plugin's folder with all in it. If that fails halfway, nothing takes what is left
/// for a plugin.
pub fn remove(plugins: &Path, name: &str) -> Result<(), String> {
    let place = plugins.join(name);
    if place.symlink_metadata().is_err() {
        return Ok(());
    }
    let removed = Incoming::new(plugins).and_then(|gone| rename(&place, &gone.0.join("old")));
    removed.map_err(|error| format!("Can't remove the plugin: {error}"))
}

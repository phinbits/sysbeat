//! Looks for a newer release of the app on GitHub and puts it in place of the running one.
//!
//! A release has a list of its files with their hashes, signed with the certificate in
//! `release/certificate.pem`. Only a release build has that file in it, and so has updates.

mod install;
mod list;
mod signature;
mod system;
mod version;
mod work;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use sysbeat_plugins::Curl;

pub use install::{Failed, install};
pub use list::Release;
pub use system::{PRINT_VERSION, UPDATED, tidy, wait_for};

pub const VERSION: &str = env!("SYSBEAT_VERSION");
/// Where the user can get a release by hand.
pub const RELEASES: &str = "https://github.com/phinbits/sysbeat/releases/latest";
const REPO: &str = "https://github.com/phinbits/sysbeat";
/// Of the list and of its signature, in bytes.
const LARGEST_LIST: u64 = 64 * 1024;
const LIST_TIME: Duration = Duration::from_secs(20);

/// `None` in a build that isn't a release, which has no updates.
pub fn certificate() -> Option<&'static [u8]> {
    const DER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/certificate.der"));
    (!DER.is_empty()).then_some(DER)
}

/// The network, which tests replace.
pub trait Download {
    /// Puts each address into `folder`, as a file named by its number from 0 on.
    fn download(
        &self,
        urls: &[String],
        folder: &Path,
        limits: (Duration, u64),
    ) -> Result<(), String>;
}

impl Download for Curl {
    fn download(
        &self,
        urls: &[String],
        folder: &Path,
        limits: (Duration, u64),
    ) -> Result<(), String> {
        sysbeat_plugins::download_files(urls, folder, limits)
    }
}

/// Whether `version` is one, and higher than this build's.
pub fn is_newer(version: &str) -> bool {
    list::is_newer(version, VERSION)
}

/// The release that is newer than this build, if there is one.
pub fn check() -> Result<Option<Release>, String> {
    let certificate = certificate().ok_or("This build has no updates")?;
    newer(&Curl, certificate, VERSION)
}

fn newer(net: &dyn Download, certificate: &[u8], running: &str) -> Result<Option<Release>, String> {
    let folder = Scratch::new()?;
    let urls = ["update.txt", "update.txt.sig"];
    let urls = urls.map(|name| format!("{REPO}/releases/latest/download/{name}"));
    net.download(&urls, &folder.0, (LIST_TIME, LARGEST_LIST))?;
    let [list, signature] = ["0", "1"].map(|name| read(&folder.0.join(name)));
    let (list, signature) = (list?, signature?);
    if !signature::fits(certificate, &list, &signature) {
        return Err("The list of files has a wrong signature".into());
    }
    let release = Release::parse(&list)?;
    Ok(release.is_newer_than(running).then_some(release))
}

/// One of the list's two files, whatever downloaded it.
fn read(file: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(file)
        .and_then(|file| file.take(LARGEST_LIST + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("The list of files: {error}"))?;
    if bytes.len() as u64 > LARGEST_LIST {
        return Err("The list of files is too large".into());
    }
    Ok(bytes)
}

/// A new folder for a moment, removed with all in it.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sysbeat-update-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        // A leftover of an earlier process with this id.
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).map_err(|error| format!("No folder to download into: {error}"))?;
        Ok(Self(folder))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("sysbeat: update: {error}");
        }
    }
}

#[cfg(test)]
mod tests;

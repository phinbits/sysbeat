//! The app is the bundle, and the download a disk image that has it.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{UPDATED, answers, run};
use crate::Release;
use crate::signature::fingerprint;

/// As in the bundle's `Info.plist`.
const BUNDLE_ID: &str = "com.phinbits.sysbeat";
const BUNDLE: &str = "Sysbeat.app";
/// Where the disk image is mounted, in the work folder.
const IMAGE: &str = "image";

/// The bundle that runs. `None` for a bare program, and for one that macOS runs from a copy of its
/// own, as it does with a download that wasn't moved.
pub fn target() -> Option<PathBuf> {
    bundle_of(&std::env::current_exe().ok()?.canonicalize().ok()?)
}

fn bundle_of(program: &Path) -> Option<PathBuf> {
    let contents = program
        .parent()
        .filter(|f| f.ends_with("MacOS"))?
        .parent()?;
    let bundle = contents
        .parent()
        .filter(|_| contents.ends_with("Contents"))?;
    let translocated = bundle.iter().any(|part| part == "AppTranslocation");
    let is_app = bundle.extension().is_some_and(|e| e == "app");
    (is_app && !translocated).then(|| bundle.to_owned())
}

/// Copies the app out of the image, and takes it only if it is this release of Sysbeat.
pub fn prepare(
    image: &Path,
    work: &Path,
    (release, certificate): (&Release, &[u8]),
) -> Result<PathBuf, String> {
    let (mount, app) = (work.join(IMAGE), work.join(BUNDLE));
    let mut attach = Command::new("/usr/bin/hdiutil");
    attach.args(["attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen"]);
    run(attach.arg("-mountpoint").arg(&mount).arg(image))?;
    let copied = copy(&mount.join(BUNDLE), &app);
    if let Err(why) = detach(&mount) {
        eprintln!("sysbeat: update: {why}");
    }
    copied?;
    check(&app, &release.version, certificate)?;
    Ok(app)
}

fn detach(mount: &Path) -> Result<(), String> {
    let mut detach = Command::new("/usr/bin/hdiutil");
    detach.args(["detach", "-quiet", "-force"]).arg(mount);
    run(&mut detach).map(drop)
}

/// Closes the image that an install left open in its work folder, as one does that was quit.
pub fn detach_left(work: &Path) -> io::Result<()> {
    let mount = work.join(IMAGE);
    let device = |folder: &Path| fs::symlink_metadata(folder).map(|about| about.dev());
    match (device(work), device(&mount)) {
        // Something is mounted on a folder that is on another disk than the one around it.
        (Ok(around), Ok(inside)) if around != inside => detach(&mount).map_err(io::Error::other),
        _ => Ok(()),
    }
}

/// Has the two change places in one step. `false` on a disk that can't.
pub fn exchange(target: &Path, new: &Path) -> io::Result<bool> {
    let name = |path: &Path| CString::new(path.as_os_str().as_bytes());
    let (target, new) = (name(target)?, name(new)?);
    // SAFETY: both are C strings that live through the call.
    if unsafe { libc::renamex_np(new.as_ptr(), target.as_ptr(), libc::RENAME_SWAP) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    // A FAT disk says that a folder isn't empty.
    if matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::ENOTEMPTY)) {
        return Ok(false);
    }
    Err(error)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let is_folder = fs::symlink_metadata(from).is_ok_and(|about| about.is_dir());
    if !is_folder {
        return Err("The disk image has no app".into());
    }
    run(Command::new("/usr/bin/ditto").arg(from).arg(to)).map(drop)
}

/// Its bundle id, its version, and that it is signed with the certificate.
fn check(app: &Path, version: &str, certificate: &[u8]) -> Result<(), String> {
    let has = |key: &str, value: &str| {
        let mut plutil = Command::new("/usr/bin/plutil");
        plutil.args(["-extract", key, "raw", "-o", "-"]);
        let found = run(plutil.arg(app.join("Contents/Info.plist")))?;
        if found.trim_end() != value {
            return Err(format!("The app's {key} isn't {value}"));
        }
        Ok(())
    };
    has("CFBundleIdentifier", BUNDLE_ID)?;
    has("CFBundleShortVersionString", version)?;
    let requirement = format!(
        "-R=identifier \"{BUNDLE_ID}\" and certificate leaf = H\"{}\"",
        fingerprint(certificate)
    );
    let mut codesign = Command::new("/usr/bin/codesign");
    codesign.args(["--verify", "--deep", "--strict", &requirement]);
    run(codesign.arg(app))?;
    // Only now that it is known to be ours is it run.
    runs_here(app, version)
}

/// That this macOS is new enough for it, and that its program starts.
fn runs_here(app: &Path, version: &str) -> Result<(), String> {
    let mut plutil = Command::new("/usr/bin/plutil");
    plutil.args(["-extract", "LSMinimumSystemVersion", "raw", "-o", "-"]);
    let needed = run(plutil.arg(app.join("Contents/Info.plist")))?;
    let mut sw_vers = Command::new("/usr/bin/sw_vers");
    let own = run(sw_vers.arg("-productVersion"))?;
    if numbers(&needed)? > numbers(&own)? {
        return Err(format!("The new app needs macOS {}", needed.trim()));
    }
    answers(&app.join("Contents/MacOS/sysbeat"), version)
}

/// Of a version of macOS, as in "13.0" or "15.8.2".
fn numbers(version: &str) -> Result<[u64; 3], String> {
    let mut numbers = [0; 3];
    for (number, part) in numbers.iter_mut().zip(version.trim().split('.')) {
        *number = part
            .parse()
            .map_err(|_| format!("Not a version of macOS: {version}"))?;
    }
    Ok(numbers)
}

/// Through Launch Services, as if the user opened it.
pub fn start(app: &Path) -> Result<(), String> {
    let mut open = Command::new("/usr/bin/open");
    open.arg("-n").arg(app);
    open.args(["--args", UPDATED, &std::process::id().to_string()]);
    run(&mut open).map(drop)
}

#[cfg(test)]
mod tests;

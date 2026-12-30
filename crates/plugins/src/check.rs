//! The app's other helper mode, `sysbeat check <folder>`: for whoever writes a plugin, to see whether
//! it works without opening the app. It reads the folder's `plugin.json` as the app does, runs each
//! module's command once and says what the app would make of it. It reads and changes no settings.

mod keys;
mod once;
mod reading;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sysbeat_core::Picked;

use crate::manifest::Manifest;
use crate::text::shown;
use crate::uses::drop_loops;
use crate::{FILE, declared, find, module, said};

/// The argument that asks the app for this mode.
pub const MODE: &str = "check";

/// A command that says nothing for this long is given up.
const PATIENCE: Duration = Duration::from_secs(30);
/// Of a line that is shown as it came, in characters.
const LINE: usize = 200;

/// Where it all goes, and how much is wrong.
struct Report<'a> {
    out: &'a mut dyn Write,
    problems: usize,
}

impl Report<'_> {
    /// Nobody is there to tell if this fails.
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }

    fn warn(&mut self, warning: &str) {
        self.say(&format!("warning: {warning}"));
    }

    fn problem(&mut self, problem: &str) {
        self.problems += 1;
        self.say(&format!("problem: {problem}"));
    }
}

/// Checks the folder that `args`, which follow [`MODE`], name. Returns whether all is well.
pub fn run(args: &[OsString]) -> bool {
    let out = &mut io::stdout();
    let [folder] = args else {
        let _ = writeln!(out, "Usage: sysbeat {MODE} <folder of a plugin>");
        return false;
    };
    // A caller's time limit ends this process, and must not leave the command running.
    #[cfg(unix)]
    crate::process::stop_on_signals();
    check(Path::new(folder), PATIENCE, out)
}

fn check(folder: &Path, patience: Duration, out: &mut dyn Write) -> bool {
    let mut report = Report { out, problems: 0 };
    match full(folder) {
        Ok(folder) => check_folder(&folder, patience, &mut report),
        Err(error) => report.problem(&shown(&error.to_string(), LINE)),
    }
    let problems = report.problems;
    match problems {
        0 => report.say("\nOK"),
        1 => report.say("\nNot OK: 1 problem"),
        _ => report.say(&format!("\nNot OK: {problems} problems")),
    }
    problems == 0
}

/// As the app has it, from the root and ending in the folder's name.
fn full(folder: &Path) -> io::Result<PathBuf> {
    let full = std::path::absolute(folder)?;
    match full.file_name() {
        Some(_) => Ok(full),
        None => full.canonicalize(),
    }
}

fn check_folder(folder: &Path, patience: Duration, report: &mut Report) {
    if !folder.join(FILE).is_file() {
        return report.problem(&format!("there is no {FILE} in that folder"));
    }
    keys::warn(folder, report);
    match Manifest::read(folder, FILE) {
        Ok(manifests) if !loops(folder, &manifests, report) => {
            for manifest in manifests {
                check_module(manifest, patience, report);
            }
            report.say(
                "\nThe commands had the environment variables that this check had. An app started \
                 from the Finder or at login may lack some of them.",
            );
        }
        Ok(_) => {}
        Err(problem) => report.problem(&said(folder, &problem)),
    }
}

/// Whether the app would leave it out for what it `uses`, which depends on its neighbours.
fn loops(folder: &Path, manifests: &[Manifest], report: &mut Report) -> bool {
    let Some(parent) = folder.parent() else {
        return false;
    };
    if manifests.iter().all(|m| m.uses.is_empty()) {
        return false;
    }
    let mut found = find(parent);
    found.problems.clear();
    drop_loops(&mut found);
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let own = [format!("Plugin {name}:"), format!("Plugin {name}.")];
    let before = report.problems;
    for problem in found.problems {
        if own.iter().any(|start| problem.starts_with(start)) {
            report.problem(&problem);
        }
    }
    report.problems > before
}

fn check_module(manifest: Manifest, patience: Duration, report: &mut Report) {
    let folder = manifest.folder.clone();
    let variables = declared::variables(&manifest.options, defaults(&manifest));
    let module = module(manifest.clone());
    report.say(&format!("\n{}", module.name));
    report.say(&format!("  key: {}", module.key));
    report.say(&format!(
        "  command: {}",
        module.command.unwrap_or_default()
    ));
    let seconds = manifest.interval.as_secs();
    report.say(&format!("  interval: {seconds} s"));
    for (name, value) in &variables {
        report.say(&format!("  option: {name}={value}"));
    }
    let input = (!manifest.uses.is_empty()).then(|| reading::made_up(&folder, &manifest.uses));
    if let Some(input) = &input {
        report.say(&format!("  input (made up): {}", shown(input, 2000)));
    }
    let ran = once::run(&manifest, &variables, (input, patience));
    for line in &ran.errors {
        report.say(&format!("  stderr: {line}"));
    }
    match ran.line {
        Ok(line) => reading::say(&manifest, module, (&line, report)),
        Err(why) => report.problem(&shown(&why, LINE)),
    }
}

/// What a command gets until the user chooses.
fn defaults(manifest: &Manifest) -> Picked {
    let mut picked = Picked::default();
    for (slot, option) in picked.iter_mut().zip(&manifest.options) {
        *slot = option.default;
    }
    picked
}

#[cfg(test)]
mod tests;

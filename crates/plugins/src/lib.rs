//! Outside plugins: modules that a command of the user's own measures. README.md has the format.
//!
//! Nothing here runs a command until something needs its module, and the app leaves outside modules
//! off until the user turns them on.

mod manifest;
mod output;
mod process;
mod runner;

use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use sysbeat_core::Module;

use manifest::Manifest;

const FILE: &str = "plugin.json";

/// What a folder of plugins has.
#[derive(Debug, Default)]
pub struct Found {
    pub modules: Vec<Module>,
    /// Why others can't be used.
    pub problems: Vec<String>,
}

/// Reads the `plugin.json` of every folder in `folder`, which need not exist.
pub fn find(folder: &Path) -> Found {
    let mut found = Found::default();
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return found,
        Err(error) => {
            found.problems.push(format!("Plugins folder: {error}"));
            return found;
        }
    };
    let mut folders: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    folders.retain(|path| path.join(FILE).is_file());
    folders.sort();
    for folder in folders {
        match Manifest::read(&folder, FILE) {
            Ok(manifest) => found.modules.push(module(manifest)),
            Err(problem) => {
                let name = folder.file_name().unwrap_or_default().to_string_lossy();
                found.problems.push(format!("Plugin {name}: {problem}"));
            }
        }
    }
    found
}

/// The same module for the same manifest, so that looking again changes nothing. A description
/// lives as long as the app: there is one more only after the user edited a manifest.
fn module(manifest: Manifest) -> Module {
    static KNOWN: Mutex<Vec<(Manifest, Module)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, module)) = known.iter().find(|(m, _)| *m == manifest) {
        return *module;
    }
    let module = Module::new(Box::leak(Box::new(manifest.describe())));
    known.push((manifest, module));
    module
}

#[cfg(test)]
mod tests;

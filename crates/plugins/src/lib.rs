//! Plugins: modules that a command measures, the user's own and the ones that come with the app.
//! `skills/sysbeat-plugin/references/format.md` has the format.
//!
//! Nothing here runs a command until something needs its module, and the app leaves outside modules
//! off until the user turns them on.

mod based_on;
mod bundled;
pub mod check;
mod colors;
mod declared;
mod instances;
mod manifest;
mod output;
mod process;
mod recent;
mod runner;
mod text;
mod tools;
pub mod usage;
mod uses;

pub use bundled::customize;

use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use sysbeat_core::Module;

pub use colors::{colors, colors_json};
use manifest::Manifest;
use text::shown;

/// Of a folder's name and of what is wrong with it, in characters.
const FOLDER: usize = 32;
const PROBLEM: usize = 200;
const FILE: &str = "plugin.json";

/// What a folder of plugins has.
#[derive(Debug, Default)]
pub struct Found {
    pub modules: Vec<Module>,
    /// Why others can't be used.
    pub problems: Vec<String>,
}

/// The bundled plugins and those in `folder`, which need not exist.
pub fn all(folder: &Path) -> Found {
    let mut found = bundled::bundled(folder);
    let own = find(folder);
    found.modules.extend(own.modules);
    found.problems.extend(own.problems);
    uses::drop_loops(&mut found);
    found
}

/// Reads the `plugin.json` of every folder in `folder`.
fn find(folder: &Path) -> Found {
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
            Ok(manifests) => found.modules.extend(manifests.into_iter().map(module)),
            Err(problem) => found.problems.push(said(&folder, &problem)),
        }
    }
    found
}

/// What is wrong with the plugin in `folder`, as the user gets to read it.
fn said(folder: &Path, problem: &str) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let (name, problem) = (shown(&name, FOLDER), shown(problem, PROBLEM));
    format!("Plugin {name}: {problem}")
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

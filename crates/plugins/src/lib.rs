//! Plugins: modules that a command measures, the user's own and the ones that come with the app.
//! `skills/sysbeat-plugin/references/format.md` has the format.
//!
//! Nothing here runs a command until something needs its module, and the app leaves outside modules
//! off until the user turns them on.

mod added;
mod based_on;
mod bundled;
pub mod check;
mod colors;
mod contents;
mod declared;
mod icon;
mod instances;
mod manifest;
mod output;
mod process;
mod recent;
mod runner;
mod styles;
mod text;
mod tools;
pub mod usage;
mod uses;

pub use added::{
    Added, Answer, Curl, Fetch, Link, Ready, Records, Request, Version, download, folder_name,
    records, records_json, remove, tidy,
};
pub use bundled::customize;
pub use icon::drawing;

use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use sysbeat_core::Module;

pub use colors::{colors, colors_json};
use contents::Contents;
use manifest::Manifest;
pub use styles::{SharedStyle, StyleValues};
use text::shown;

/// Of a folder's name and of what is wrong with it, in characters.
const FOLDER: usize = 32;
const PROBLEM: usize = 200;
const FILE: &str = "sysbeat.json";
/// What it was called before the format was public.
const OLD_FILE: &str = "plugin.json";

/// What a folder of plugins has.
#[derive(Debug, Default)]
pub struct Found {
    pub modules: Vec<Module>,
    /// Those in the user's folder, one for each folder there.
    pub plugins: Vec<Plugin>,
    /// Why others can't be used.
    pub problems: Vec<String>,
}

/// A folder with a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    /// The folder's name.
    pub id: &'static str,
    /// What it calls itself, or the folder's name if it can't be read.
    pub name: String,
    /// Whether its file has lists.
    pub list: bool,
    pub styles: Vec<SharedStyle>,
    /// The drawing of its own, for its page's row.
    pub icon: Option<String>,
    /// Where it is from, if it was added by link.
    pub added: Option<Added>,
    /// Whether its files aren't the downloaded ones any more.
    pub changed: bool,
}

impl Plugin {
    /// Whether `module` is one of its modules.
    pub fn has(&self, module: Module) -> bool {
        plugin_of(module.key) == Some(self.id)
    }
}

/// The folder of the plugin that the module with this key is part of. A folder's name has no dot.
pub fn plugin_of(key: &str) -> Option<&str> {
    key.strip_prefix(KEY)?.split('.').next()
}

/// Before a plugin's folder in the key of a module.
const KEY: &str = "plugin.";

/// The bundled plugins and those in `folder`, which need not exist. `records` has those of them that
/// were added by link.
pub fn all(folder: &Path, records: &Records) -> Found {
    let mut found = bundled::bundled(folder);
    let own = find(folder, records);
    found.modules.extend(own.modules);
    found.plugins = own.plugins;
    found.problems.extend(own.problems);
    uses::drop_loops(&mut found);
    found
}

/// Reads the `sysbeat.json` of every folder in `folder`, and the files of those added by link.
fn find(folder: &Path, records: &Records) -> Found {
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
    folders.sort();
    for folder in folders {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let added = records.get(name.as_ref());
        if added.is_some() || folder.join(FILE).is_file() || contents::is_old(&folder) {
            look_into(&folder, (&name, added), &mut found);
        }
    }
    found
}

fn look_into(folder: &Path, (id, added): (&str, Option<&Added>), found: &mut Found) {
    let stamp = added.map(|added| added.stamp(folder));
    let contents = contents::read(folder);
    // One that was added stays in the list, where it can be updated or removed.
    if contents.is_ok() || added.is_some() {
        found.plugins.push(Plugin {
            id: kept(id),
            name: contents.as_ref().map_or(id, |c| &c.name).to_owned(),
            list: contents.as_ref().is_ok_and(|c| c.list),
            styles: contents.as_ref().map_or(Vec::new(), |c| c.styles.clone()),
            icon: contents.as_ref().ok().and_then(Contents::drawing),
            added: added.cloned(),
            changed: stamp.as_ref().is_some_and(|(_, changed)| *changed),
        });
    }
    match contents {
        Ok(contents) => {
            let stamp = stamp.map(|(stamp, _)| stamp);
            for mut manifest in contents.modules {
                manifest.stamp.clone_from(&stamp);
                found.modules.push(module(manifest));
            }
        }
        Err(problem) => found.problems.push(said(folder, &problem)),
    }
}

/// The same text for as long as the app lives. There are only as many as folders.
fn kept(id: &str) -> &'static str {
    static KNOWN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(same) = known.iter().find(|known| **known == id) {
        return same;
    }
    let id = &*String::leak(id.to_owned());
    known.push(id);
    id
}

/// What is wrong with the plugin in `folder`, as the user gets to read it.
fn said(folder: &Path, problem: &str) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let (name, problem) = (shown(&name, FOLDER), shown(problem, PROBLEM));
    format!("Plugin {name}: {problem}")
}

/// The same module for the same manifest, so that looking again changes nothing. A description
/// lives as long as the app: there is one more only after a manifest changed, or the version or a
/// file of a plugin that was added by link.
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

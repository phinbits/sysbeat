//! The modules there are: those that come with the app, and plugins. And what the settings keep of
//! plugins that is about no profile: where one is from, and what of it the user allowed.

use std::path::PathBuf;

use rune::prefs::{Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::Module;
use sysbeat_plugins::{Found, Records, plugin_of};

use crate::saved::{Values, keep};

/// Where the plugins that were added by link are from.
const ADDED: &str = "added_plugins";
/// What the user allowed last of each module that is an outside plugin's.
const ALLOWED: &str = "allowed_plugins";

/// `None` without a settings file, as in snapshots. Not in the folder of that file: its name ends in
/// ".app", and with a folder inside macOS takes it for an app and lets nobody change it, this app's
/// settings included.
pub fn plugin_folder(prefs: &Prefs) -> Option<PathBuf> {
    let settings = prefs.path()?.parent()?;
    Some(settings.with_file_name("Sysbeat").join("plugins"))
}

pub fn find(prefs: &Prefs) -> Found {
    let mut found = plugin_folder(prefs)
        .map(|folder| sysbeat_plugins::all(&folder, &records(prefs)))
        .unwrap_or_default();
    found.modules.splice(..0, Module::here());
    found
}

pub fn records(prefs: &Prefs) -> Records {
    let saved = prefs.get::<Value>(ADDED).unwrap_or_default();
    sysbeat_plugins::records(&saved)
}

pub fn keep_records(prefs: &mut Prefs, records: &Records) -> Result<(), PrefsError> {
    let value = if records.is_empty() {
        Value::Null
    } else {
        sysbeat_plugins::records_json(records)
    };
    keep(prefs, (ADDED, value), Value::Null)
}

fn allowed(prefs: &Prefs) -> Values {
    let saved = prefs.get::<Value>(ALLOWED).unwrap_or_default();
    let entries = saved.as_object().unwrap_or_default();
    entries.iter().cloned().collect()
}

fn keep_allowed(prefs: &mut Prefs, allowed: Values) -> Result<(), PrefsError> {
    let value = if allowed.is_empty() {
        Value::Null
    } else {
        Value::Object(allowed.into_iter().collect())
    };
    keep(prefs, (ALLOWED, value), Value::Null)
}

/// Whether `module` runs what comes from somebody else, and so needs the user's word.
pub fn is_outside(module: Module) -> bool {
    module.command.is_some() && module.customize.is_none()
}

/// Whether it may be turned on without asking.
pub fn is_allowed(prefs: &Prefs, module: Module) -> bool {
    let known = allowed(prefs);
    let known = known.get(module.key).and_then(Value::as_str);
    !is_outside(module) || known.is_some() && known == module.allowed()
}

/// Notes that the user allowed it as it is now.
pub fn allow(prefs: &mut Prefs, module: Module) -> Result<(), PrefsError> {
    let mut all = allowed(prefs);
    if let Some(now) = module.allowed().filter(|_| is_outside(module)) {
        all.insert(module.key.to_owned(), now.into());
    }
    keep_allowed(prefs, all)
}

/// Whether the module with this key is of the plugin in the folder `id`.
pub fn is_of(key: &str, id: &str) -> bool {
    plugin_of(key) == Some(id)
}

/// Forgets where the plugin is from and what of it was allowed.
pub fn forget(prefs: &mut Prefs, id: &str) -> Result<(), PrefsError> {
    let mut all = allowed(prefs);
    // Also of modules that only an older version had.
    all.retain(|key, _| !is_of(key, id));
    keep_allowed(prefs, all)?;
    let mut records = records(prefs);
    records.remove(id);
    keep_records(prefs, &records)
}

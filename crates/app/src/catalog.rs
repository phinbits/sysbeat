//! The modules there are: those that come with the app, and the user's plugins.

use std::path::PathBuf;

use rune::prefs::Prefs;
use sysbeat_core::Module;
use sysbeat_plugins::Found;

/// `None` without a settings file, as in snapshots. Not in the folder of that file: its name ends in
/// ".app", and with a folder inside macOS takes it for an app and lets nobody change it, this app's
/// settings included.
pub fn plugin_folder(prefs: &Prefs) -> Option<PathBuf> {
    let settings = prefs.path()?.parent()?;
    Some(settings.with_file_name("Sysbeat").join("plugins"))
}

pub fn find(prefs: &Prefs) -> Found {
    let mut found = plugin_folder(prefs)
        .map(|folder| sysbeat_plugins::find(&folder))
        .unwrap_or_default();
    found.modules.splice(..0, Module::here());
    found
}

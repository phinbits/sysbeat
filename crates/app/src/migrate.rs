//! Turns a file from before the default style into one with it, so that every gauge looks as it
//! did. Then what is absent follows the default, where it used to be the module's own default.
//!
//! The conversion itself writes nothing. `Profiles` saves it, between `begin` and `end`: what the
//! file had stays under one key until all of it is saved, so that one that was cut short starts
//! again from the same values.

use rune::prefs::{Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::Module;

use crate::profiles::LIST;
use crate::saved::{CURRENT, VERSION, Values, choice, keep, present};
use crate::settings::Settings;

mod old;
mod profile;

use old::{Defaults, converted, legacy_keys};
use profile::{changed_profile, has_change};

const BACKUP: &str = "before_styles";

/// An old file as it is to be used and saved.
pub struct Converted {
    pub settings: Settings,
    pub profiles: Vec<Value>,
    /// What it was converted from.
    pub backup: Value,
}

/// What the file has for these modules, old values too.
pub fn file(prefs: &Prefs, modules: &[Module]) -> Values {
    let names = Settings::new(modules).values().into_keys();
    let names = names.chain(modules.iter().flat_map(|m| legacy_keys(*m)));
    present(
        prefs,
        names.chain([LIST, VERSION, BACKUP].map(str::to_owned)),
    )
}

/// What `file` will have once these settings and profiles are saved.
pub fn once_saved(mut file: Values, settings: &Settings, profiles: Value) -> Values {
    let modules: Vec<Module> = settings.modules.iter().map(|c| c.module).collect();
    file.retain(|name, _| name != BACKUP && !replaced(&modules).any(|old| old == *name));
    file.extend(settings.values());
    file.extend([(LIST, profiles), (VERSION, CURRENT.into())].map(|(n, v)| (n.to_owned(), v)));
    file.retain(|_, value| *value != Value::Null);
    file
}

/// `None` when there is nothing to convert.
pub fn run(file: &Values, modules: &[Module]) -> Option<Converted> {
    let source = source(file, modules)?;
    let old_file = !source.contains_key(VERSION);
    let targets: Vec<Module> = modules
        .iter()
        .copied()
        .filter(|m| {
            let left = legacy_keys(*m).any(|key| source.contains_key(&key));
            old_file || !m.bars.is_empty() && left
        })
        .collect();
    let defaults = if old_file {
        Defaults::Derive
    } else {
        Defaults::Keep
    };
    let settings = converted(&source, (modules, &targets), defaults);
    let of_profiles = if old_file {
        Defaults::Of(settings.style)
    } else {
        Defaults::Keep
    };
    let list = source.get(LIST).and_then(Value::as_array);
    let profiles = list
        .into_iter()
        .flatten()
        .map(|profile| changed_profile(profile, (&source, &settings), (&targets, of_profiles)))
        .collect();
    Some(Converted {
        settings,
        profiles,
        backup: Value::Object(source.into_iter().collect()),
    })
}

/// Before any of the converted values is saved.
pub fn begin(prefs: &mut Prefs, backup: &Value) -> Result<(), PrefsError> {
    keep(prefs, (BACKUP, backup.clone()), Value::Null)
}

/// Once all of them are.
pub fn end(prefs: &mut Prefs, modules: &[Module]) -> Result<(), PrefsError> {
    for name in replaced(modules) {
        keep(prefs, (&name, Value::Null), Value::Null)?;
    }
    keep(prefs, (BACKUP, Value::Null), Value::Null)
}

/// The old values that each bar of a module now has its own of.
fn replaced(modules: &[Module]) -> impl Iterator<Item = String> {
    let with_bars = modules.iter().filter(|m| !m.bars.is_empty());
    with_bars.flat_map(|m| legacy_keys(*m))
}

/// What to convert from: what a conversion that was cut short started with, or an old file. `None`
/// when there is nothing to do.
fn source(file: &Values, modules: &[Module]) -> Option<Values> {
    if let Some(backup) = file.get(BACKUP) {
        let mut source: Values = backup.as_object()?.iter().cloned().collect();
        add_returned(&mut source, file, modules);
        return Some(source);
    }
    let old_file = !file.is_empty() && !file.contains_key(VERSION);
    // A plugin that wasn't there when the file was converted still has its old values.
    let left_over =
        |m: &Module| legacy_keys(*m).any(|key| file.contains_key(&key) || has_change(file, &key));
    let left = modules.iter().any(|m| !m.bars.is_empty() && left_over(m));
    (old_file || left).then(|| file.clone())
}

/// A plugin that wasn't there when the backup was made is in the file only.
fn add_returned(source: &mut Values, file: &Values, modules: &[Module]) {
    for module in modules.iter().filter(|m| m.command.is_some()) {
        let names = choice::names(*module).chain(legacy_keys(*module));
        let mut own = file.clone();
        let names: Vec<String> = names.collect();
        own.retain(|name, _| names.contains(name));
        if names.iter().all(|name| !source.contains_key(name)) {
            source.extend(own);
        }
    }
}

#[cfg(test)]
mod tests;

//! What a profile of a file from before the default style says of the converted settings.

use rune::rune_json::Value;
use sysbeat_core::Module;

use super::old::{Defaults, Old, apply, has_limits, legacy_keys};
use crate::profiles::{CHANGES, LIST};
use crate::saved::choice::{BARS, key};
use crate::saved::{Values, WIDGET};
use crate::settings::Settings;

/// Whether any of the file's profiles changes `name`.
pub fn has_change(values: &Values, name: &str) -> bool {
    let list = values.get(LIST).and_then(Value::as_array);
    let mut profiles = list.into_iter().flatten();
    profiles.any(|p| p.get(CHANGES).and_then(|c| c.get(name)).is_some())
}

/// The profile with changes that say the same of the converted settings.
pub fn changed_profile(
    profile: &Value,
    (source, normal): (&Values, &Settings),
    (targets, defaults): (&[Module], Defaults),
) -> Value {
    let Some(fields) = profile.as_object() else {
        return profile.clone();
    };
    let Some(changes) = profile.get(CHANGES).and_then(Value::as_object) else {
        return profile.clone();
    };
    let changes: Values = changes.iter().cloned().collect();
    let new = new_changes(&changes, (source, normal), (targets, defaults));
    let new = Value::Object(new.into_iter().collect());
    let fields = fields.iter().cloned().map(|(name, value)| {
        let value = if name == CHANGES { new.clone() } else { value };
        (name, value)
    });
    Value::Object(fields.collect())
}

fn new_changes(
    changes: &Values,
    (source, normal): (&Values, &Settings),
    (targets, defaults): (&[Module], Defaults),
) -> Values {
    let modules: Vec<Module> = normal.modules.iter().map(|c| c.module).collect();
    let values = settings_of(changes, (source, normal), (targets, defaults)).values();
    let normal = normal.values();
    let old: Vec<String> = modules.iter().flat_map(|m| legacy_keys(*m)).collect();
    // Those of modules that aren't there stay as they are.
    let mut new: Values = changes
        .clone()
        .into_iter()
        .filter(|(name, _)| !normal.contains_key(name) && !old.contains(name))
        .collect();
    let differs =
        |(name, value): &(String, Value)| name != WIDGET && normal.get(name) != Some(value);
    new.extend(values.into_iter().filter(differs));
    new
}

/// The settings with the profile on. A module converted with the normal settings is converted from
/// both files' old values. Any other starts from what the normal settings now have.
fn settings_of(
    changes: &Values,
    (source, normal): (&Values, &Settings),
    (targets, defaults): (&[Module], Defaults),
) -> Settings {
    let modules: Vec<Module> = normal.modules.iter().map(|c| c.module).collect();
    let whole: Vec<Module> = targets
        .iter()
        .copied()
        .filter(|m| !has_limits(source, *m))
        .collect();
    let partial: Vec<Module> = modules
        .iter()
        .copied()
        .filter(|m| !m.bars.is_empty() && !whole.contains(m))
        .collect();
    // What the conversion of a module reads itself, so it isn't laid over the result.
    let converted: Vec<String> = whole
        .iter()
        .flat_map(|m| legacy_keys(*m).chain([key(*m, BARS)]))
        .collect();
    let mut own = changes.clone();
    own.retain(|name, _| !converted.contains(name));
    let mut settings = Settings::new(&modules).with(source).with(changes);
    for module in &partial {
        settings.set(*module, |choice| *choice = normal.choice(*module));
    }
    settings = settings.with(&own);
    let of_both = |m: &Module| (Old::read(*m, changes).over(Old::read(*m, source)), true);
    let olds = whole.iter().map(of_both);
    let olds = olds.chain(partial.iter().map(|m| (Old::read(*m, changes), false)));
    apply(&mut settings, olds.collect(), defaults);
    settings.with(&own)
}

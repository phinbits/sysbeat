//! Keys that the format doesn't have. The app ignores them without a word, and most are typos.

use std::path::Path;

use rune_json::Value;

use super::Report;
use crate::contents::{self, MODULES, OF_A_MODULE, PROFILES, STYLES};
use crate::icon;
use crate::styles;
use crate::text::shown;

const STYLE: [&str; 9] = [
    "id",
    "name",
    styles::PARTS,
    styles::LABEL_AT,
    styles::WIDTH,
    styles::BOX,
    styles::CORNERS,
    styles::LIMITS,
    styles::COLORS,
];
const BAR: [&str; 5] = ["id", "name", "label", "on", "text"];
const OPTION: [&str; 4] = ["id", "name", "default", "choices"];
const CHOICE: [&str; 2] = ["id", "name"];
const INSTANCE: [&str; 4] = ["id", "name", "label", "args"];
/// Of a line of output.
pub const OUTPUT: [&str; 5] = ["value", "percent", "detail", "lines", "bars"];

/// Of the `sysbeat.json` in `folder`. One that can't be read is a problem said elsewhere.
pub(super) fn warn(folder: &Path, report: &mut Report) {
    let text = contents::text(folder);
    let Ok(json) = text.and_then(|text| contents::object(&text)) else {
        return;
    };
    if json.get(PROFILES).is_some() {
        report.warn("profiles in a plugin aren't supported yet, so they are ignored");
    }
    if !contents::is_list(&json) {
        return module(&json, ("", &["name", PROFILES, icon::KEY]), report);
    }
    // One of a module is a problem said elsewhere.
    let known = ["name", MODULES, STYLES, PROFILES, icon::KEY];
    unknown(&json, &[&known[..], &OF_A_MODULE].concat(), ("", report));
    for entry in entries(&json, MODULES) {
        module(entry, (" in modules", &["id", "name", icon::KEY]), report);
    }
    for entry in entries(&json, STYLES) {
        unknown(entry, &STYLE, (" in styles", report));
    }
}

fn module(json: &Value, (place, more): (&str, &[&str]), report: &mut Report) {
    unknown(json, &[more, &OF_A_MODULE].concat(), (place, report));
    for (key, known) in [
        ("bars", &BAR[..]),
        ("options", &OPTION[..]),
        ("instances", &INSTANCE[..]),
    ] {
        for entry in entries(json, key) {
            unknown(entry, known, (&format!(" in {key}"), report));
            for choice in entries(entry, "choices") {
                unknown(choice, &CHOICE, (" in choices", report));
            }
        }
    }
}

pub(super) fn unknown(json: &Value, known: &[&str], (place, report): (&str, &mut Report)) {
    for (key, _) in json.as_object().unwrap_or_default() {
        if !known.contains(&key.as_str()) {
            let key = shown(key, 32);
            report.warn(&format!("the unknown key \"{key}\"{place} is ignored"));
        }
    }
}

fn entries<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key).and_then(Value::as_array).unwrap_or_default()
}

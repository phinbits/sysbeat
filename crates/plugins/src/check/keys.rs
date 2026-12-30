//! Keys that the format doesn't have. The app ignores them without a word, and most are typos.

use std::io::Read;
use std::path::Path;

use rune_json::Value;

use super::Report;
use crate::FILE;
use crate::manifest::SIZE;
use crate::text::shown;

const PLUGIN: [&str; 12] = [
    "name",
    "command",
    "label",
    "interval",
    "percent",
    "chars",
    "colors",
    "bars",
    "options",
    "instances",
    "uses",
    crate::based_on::KEY,
];
const BAR: [&str; 5] = ["id", "name", "label", "on", "text"];
const OPTION: [&str; 4] = ["id", "name", "default", "choices"];
const CHOICE: [&str; 2] = ["id", "name"];
const INSTANCE: [&str; 4] = ["id", "name", "label", "args"];
/// Of a line of output.
pub const OUTPUT: [&str; 5] = ["value", "percent", "detail", "lines", "bars"];

/// Of the `plugin.json` in `folder`. One that can't be read is a problem said elsewhere.
pub(super) fn warn(folder: &Path, report: &mut Report) {
    let mut text = String::new();
    let file = std::fs::File::open(folder.join(FILE));
    if file
        .and_then(|f| f.take(SIZE).read_to_string(&mut text))
        .is_err()
    {
        return;
    }
    let Ok(json) = rune_json::parse_owned(&text) else {
        return;
    };
    unknown(&json, &PLUGIN, ("", report));
    for (key, known) in [
        ("bars", &BAR[..]),
        ("options", &OPTION[..]),
        ("instances", &INSTANCE[..]),
    ] {
        for entry in entries(&json, key) {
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

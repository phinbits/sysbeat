//! The optional `uses` key: the modules whose readings a command gets on its input.

use rune_json::Value;
use sysbeat_core::{DASH, Module, Reading, Used};

use crate::declared::{entries, unique};
use crate::{Found, KEY};

const MOST: usize = 8;

/// Empty without the key.
pub fn uses(json: &Value) -> Result<Vec<String>, String> {
    let Some(list) = json.get("uses") else {
        return Ok(Vec::new());
    };
    let keys = entries(list, ("uses", MOST), key)?;
    unique("uses", "key", keys.iter().map(String::as_str))?;
    Ok(keys)
}

fn key(json: &Value) -> Result<String, String> {
    let key = json.as_str().filter(|key| !key.is_empty());
    let key = key.ok_or("uses has an entry that isn't a module key")?;
    Ok(key.to_owned())
}

/// Leaves out the plugins that could feed each other: those that use themselves, or one that uses
/// modules too.
pub fn drop_loops(found: &mut Found) {
    let users: Vec<&str> = found
        .modules
        .iter()
        .filter(|m| !m.uses.is_empty())
        .map(|m| m.key)
        .collect();
    let problems = &mut found.problems;
    found.modules.retain(|module| {
        let Some(used) = module.uses.iter().find(|key| users.contains(key)) else {
            return true;
        };
        let id = module.key.strip_prefix(KEY).unwrap_or(module.key);
        let why = if *used == module.key {
            "it uses itself".to_owned()
        } else {
            format!("it can't use {used}, which has \"uses\" too")
        };
        problems.push(format!("Plugin {id}: {why}"));
        false
    });
}

/// The line for a command's input, with every key of `used`.
pub fn line(used: &[Used]) -> String {
    let entry = |(key, known): &Used| {
        let value = known
            .as_ref()
            .map(|(module, reading)| value(*module, reading));
        ((*key).to_owned(), value.unwrap_or(Value::Null))
    };
    let object = Value::Object(used.iter().map(entry).collect());
    // Only a number that isn't finite can't be written, and there is none.
    let mut line = rune_json::to_string(&object).unwrap_or_else(|_| "{}".to_owned());
    line.push('\n');
    line
}

fn value(module: Module, reading: &Reading) -> Value {
    let text = module.text(reading);
    let mut value = Vec::new();
    if text != DASH {
        value.push(("value".to_owned(), Value::from(text)));
        if let Some(percent) = module.percent(reading) {
            value.push(("percent".to_owned(), whole(percent)));
        }
        if let Some(detail) = &reading.detail {
            value.push(("detail".to_owned(), detail.as_str().into()));
        }
    }
    // Every reported one, whichever of them have a gauge.
    let bars = module.bars.iter().zip(&reading.bars);
    let bars: Vec<_> = bars
        .filter_map(|(bar, percent)| Some((bar.id.to_owned(), whole((*percent)?))))
        .collect();
    if !bars.is_empty() {
        value.push(("bars".to_owned(), Value::Object(bars)));
    }
    if value.is_empty() {
        return Value::Null;
    }
    Value::Object(value)
}

/// As shown: a command that stays isn't told of changes nobody sees.
fn whole(percent: f32) -> Value {
    (percent.round() as u64).into()
}

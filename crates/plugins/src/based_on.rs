//! The optional `based_on` key: the `sysbeat.json` keeps all that it doesn't say from a bundled plugin,
//! and so gets that one's later changes. Each top-level key it has replaces the bundled one as a
//! whole. Only bundled plugins can be named, so there are no chains and no loops.

use rune_json::Value;

use crate::bundled;
use crate::text::shown;

pub const KEY: &str = "based_on";

/// What `json` says, completed by the plugin it is based on, if it names one.
pub fn resolve(json: Value) -> Result<Value, String> {
    let Some(name) = json.get(KEY) else {
        return Ok(json);
    };
    let base = name.as_str().and_then(bundled::json).ok_or_else(|| {
        let name = shown(name.as_str().unwrap_or_default(), 32);
        let names = bundled::names().collect::<Vec<_>>().join(", ");
        format!("{KEY} \"{name}\" isn't one of {names}")
    })?;
    let base = rune_json::parse_owned(base).map_err(|e| e.to_string())?;
    let kept = base.as_object().unwrap_or_default().iter();
    let kept = kept.filter(|(key, _)| json.get(key).is_none());
    let own = json.as_object().unwrap_or_default().iter();
    let own = own.filter(|(key, _)| key != KEY);
    Ok(Value::Object(kept.chain(own).cloned().collect()))
}

#[cfg(test)]
mod tests;

//! The optional `instances` key: several modules from one `sysbeat.json`, such as one per account.

use rune_json::Value;

use crate::declared::{entries, id, name, unique};
use crate::manifest::{LABEL, NAME};
use crate::text::shown_text;

/// More would fill the settings page.
const MOST: usize = 8;

/// One entry of `instances`.
pub struct Instance {
    pub id: String,
    pub name: String,
    pub label: Option<String>,
    /// Appended to the command.
    pub args: Vec<String>,
}

/// `None` without the key.
pub fn instances(json: &Value) -> Result<Option<Vec<Instance>>, String> {
    let Some(list) = json.get("instances") else {
        return Ok(None);
    };
    let list = entries(list, ("instances", MOST), instance)?;
    unique("instances", "id", list.iter().map(|one| one.id.as_str()))?;
    Ok(Some(list))
}

fn instance(json: &Value) -> Result<Instance, String> {
    let args = match json.get("args") {
        None => &[],
        Some(args) => args.as_array().ok_or("args isn't a list of texts")?,
    };
    let args: Option<Vec<String>> = args
        .iter()
        .map(|arg| Some(arg.as_str()?.to_owned()))
        .collect();
    Ok(Instance {
        id: id(json, "an instance")?,
        name: name(json, "an instance", NAME)?,
        label: shown_text(json, "label", LABEL)?,
        args: args.ok_or("args isn't a list of texts")?,
    })
}

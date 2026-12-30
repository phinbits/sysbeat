//! The optional `bars` and `options` keys: what a plugin can report bars of, and what the user can
//! choose for it.

use std::collections::HashSet;

use rune_json::Value;
use sysbeat_core::{BarInfo, MOST_BARS, MOST_OPTIONS, OptionInfo, Picked};

use crate::manifest::is_id;
use crate::text::{shown, shown_text, text};

/// Of the names, in characters, to fit the popup.
const BAR_NAME: usize = 12;
/// Of a bar's label in its gauge.
pub const BAR_LABEL: usize = 4;
const OPTION_NAME: usize = 24;
const CHOICE_NAME: usize = 10;
/// Of the names of one option's choices in all, which share a row.
const CHOICE_NAMES: usize = 24;
const MOST_CHOICES: usize = 5;
/// Before an option's id, in the command's environment.
pub const VARIABLE: &str = "SYSBEAT_OPTION_";

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub label: Option<String>,
    /// Whether it suggests a label and a value for its gauge.
    pub text: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub id: String,
    pub name: String,
    /// The id and name of each choice. A switch has none.
    pub choices: Vec<(String, String)>,
    /// As `sysbeat_core::Picked` spells it.
    pub default: u8,
}

/// Empty without the key.
pub fn bars(json: &Value, percent: bool) -> Result<Vec<Bar>, String> {
    let Some(list) = json.get("bars") else {
        return Ok(Vec::new());
    };
    if !percent {
        return Err("bars need percent".into());
    }
    let bars = entries(list, ("bars", MOST_BARS), bar)?;
    unique("bars", "id", bars.iter().map(|b| b.id.as_str()))?;
    unique("bars", "name", bars.iter().map(|b| b.name.as_str()))?;
    if !bars.iter().any(|b| b.on) {
        return Err("bars needs one that is on".into());
    }
    Ok(bars)
}

/// Empty without the key.
pub fn options(json: &Value) -> Result<Vec<Setting>, String> {
    let Some(list) = json.get("options") else {
        return Ok(Vec::new());
    };
    let options = entries(list, ("options", MOST_OPTIONS), option)?;
    // Windows doesn't tell the cases of a variable apart.
    let ids: Vec<String> = options.iter().map(|o| o.id.to_uppercase()).collect();
    unique("options", "id", ids.iter().map(String::as_str))?;
    Ok(options)
}

/// Of the `list` under `key`, which has 1 to `most` of them.
pub fn entries<T>(
    list: &Value,
    (key, most): (&str, usize),
    entry: impl Fn(&Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let list = list.as_array().filter(|l| (1..=most).contains(&l.len()));
    let list = list.ok_or_else(|| format!("{key} isn't a list of 1 to {most} entries"))?;
    list.iter().map(entry).collect()
}

/// Fails when two entries of `key` have the same `part`.
pub fn unique<'a>(key: &str, part: &str, all: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = HashSet::new();
    for one in all {
        if !seen.insert(one) {
            return Err(format!("{key} has the {part} {one} twice"));
        }
    }
    Ok(())
}

pub fn name(json: &Value, what: &str, length: usize) -> Result<String, String> {
    shown_text(json, "name", length)?.ok_or_else(|| format!("{what} has no name"))
}

pub fn id(json: &Value, what: &str) -> Result<String, String> {
    let id = text(json, "id")?.filter(|id| is_id(id));
    id.ok_or_else(|| format!("{what} needs an id of letters, digits, - and _"))
}

fn flag(json: &Value, key: &str) -> Result<bool, String> {
    let Some(flag) = json.get(key) else {
        return Ok(true);
    };
    flag.as_bool()
        .ok_or_else(|| format!("{key} isn't true or false"))
}

fn bar(json: &Value) -> Result<Bar, String> {
    let id = id(json, "a bar")?;
    // A - before an id marks its gauge as hidden in the settings file.
    if id.starts_with('-') {
        return Err("a bar needs an id that doesn't start with -".into());
    }
    Ok(Bar {
        id,
        name: name(json, "a bar", BAR_NAME)?,
        on: flag(json, "on")?,
        label: shown_text(json, "label", BAR_LABEL)?,
        text: flag(json, "text")?,
    })
}

fn option(json: &Value) -> Result<Setting, String> {
    // A shell can't read a variable with a - in its name.
    let id = id(json, "an option")?;
    if id.contains('-') {
        return Err("an option needs an id of letters, digits and _".into());
    }
    let name = name(json, "an option", OPTION_NAME)?;
    let choices = match json.get("choices") {
        None => Vec::new(),
        Some(list) => choices(list, &id)?,
    };
    let default = default(json.get("default"), &choices)
        .ok_or_else(|| format!("the default of {id} isn't one it can be"))?;
    Ok(Setting {
        id,
        name,
        choices,
        default,
    })
}

fn choices(list: &Value, option: &str) -> Result<Vec<(String, String)>, String> {
    let choice = |json: &Value| Ok((id(json, "a choice")?, name(json, "a choice", CHOICE_NAME)?));
    let choices = entries(list, ("choices", MOST_CHOICES), choice)?;
    unique("choices", "id", choices.iter().map(|c| c.0.as_str()))?;
    unique("choices", "name", choices.iter().map(|c| c.1.as_str()))?;
    let letters: usize = choices.iter().map(|c| c.1.chars().count()).sum();
    if letters > CHOICE_NAMES {
        return Err(format!(
            "the names of the choices of {option} have more than {CHOICE_NAMES} letters in all"
        ));
    }
    Ok(choices)
}

/// `true` or `false` for a switch, the id of a choice for a list.
fn default(json: Option<&Value>, choices: &[(String, String)]) -> Option<u8> {
    let json = json?;
    if choices.is_empty() {
        return json.as_bool().map(u8::from);
    }
    let chosen = json.as_str()?;
    let at = choices.iter().position(|c| c.0 == chosen)?;
    u8::try_from(at).ok()
}

impl Bar {
    /// As the core has it, which keeps it for good. Without a label of its own, the first is
    /// labelled like the plugin and the others after their names.
    pub fn info(&self, first: Option<&str>) -> BarInfo {
        let named = || shown(&self.name.to_uppercase(), BAR_LABEL);
        let label = self.label.clone().or_else(|| first.map(str::to_owned));
        BarInfo {
            id: leak(&self.id),
            name: leak(&self.name),
            on: self.on,
            label: leak(&label.unwrap_or_else(named)),
            text: self.text,
        }
    }
}

impl Setting {
    pub fn info(&self) -> OptionInfo {
        let choices = self.choices.iter();
        let choices = choices.map(|(id, name)| (leak(id), leak(name)));
        OptionInfo {
            id: leak(&self.id),
            name: leak(&self.name),
            choices: Vec::leak(choices.collect()),
            default: self.default,
        }
    }
}

fn leak(text: &str) -> &'static str {
    String::leak(text.to_owned())
}

/// The variables a command gets for what is `picked`. Only declared values are ever passed.
pub fn variables(options: &[Setting], picked: Picked) -> Vec<(String, String)> {
    let variable = |(option, picked): (&Setting, u8)| {
        let value = if option.choices.is_empty() {
            u8::from(picked == 1).to_string()
        } else {
            let chosen = option.choices.get(usize::from(picked));
            let chosen = chosen.or_else(|| option.choices.get(usize::from(option.default)));
            chosen.map(|c| c.0.clone()).unwrap_or_default()
        };
        (format!("{VARIABLE}{}", option.id.to_uppercase()), value)
    };
    options.iter().zip(picked).map(variable).collect()
}

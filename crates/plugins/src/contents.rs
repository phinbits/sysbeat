//! What a `sysbeat.json` holds: one module, or lists of modules and of styles.

use std::io::Read;
use std::path::Path;

use rune_json::Value;

use crate::declared::{entries, unique};
use crate::icon::{self, Icon};
use crate::manifest::{Manifest, NAME, folder_id};
use crate::styles::SharedStyle;
use crate::text::shown_text;
use crate::{FILE, OLD_FILE, based_on};

pub const MODULES: &str = "modules";
pub const STYLES: &str = "styles";
/// Reserved. The app ignores it, and `check` says so.
pub const PROFILES: &str = "profiles";
/// More would fill the plugin's page. As many as there can be `instances`.
const MOST: usize = 8;
/// Of the file, in bytes.
pub const SIZE: u64 = 64 * 1024;
/// The keys of a module, but for `name`, which a list file has too.
pub const OF_A_MODULE: [&str; 11] = [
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
    based_on::KEY,
];

#[derive(Debug, Default)]
pub struct Contents {
    pub name: String,
    /// Whether it has lists, instead of being a module itself.
    pub list: bool,
    pub modules: Vec<Manifest>,
    pub styles: Vec<SharedStyle>,
    /// The plugin's own: the list file's, or that of its one module.
    pub icon: Option<Icon>,
}

impl Contents {
    pub fn drawing(&self) -> Option<String> {
        self.icon.as_ref().map(|icon| icon.drawing.clone())
    }
}

/// What the plugin in `folder` holds.
pub fn read(folder: &Path) -> Result<Contents, String> {
    if is_old(folder) {
        return Err(format!("rename its {OLD_FILE} to {FILE}"));
    }
    parse(folder, &text(folder)?)
}

/// Whether it only has the file by its old name.
pub fn is_old(folder: &Path) -> bool {
    !folder.join(FILE).is_file() && folder.join(OLD_FILE).is_file()
}

/// The whole file, which is refused when it is too large.
pub fn text(folder: &Path) -> Result<String, String> {
    let file = folder.join(FILE);
    // Before it is opened, as a pipe would then wait for good.
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("{FILE} isn't a file"));
    }
    let mut json = String::new();
    std::fs::File::open(file)
        .and_then(|file| file.take(SIZE + 1).read_to_string(&mut json))
        .map_err(|e| e.to_string())?;
    if json.len() as u64 > SIZE {
        return Err(format!("{FILE} is too large"));
    }
    Ok(json)
}

pub fn object(json: &str) -> Result<Value, String> {
    let json = rune_json::parse_owned(json).map_err(|e| e.to_string())?;
    if json.as_object().is_none() {
        return Err(format!("{FILE} isn't an object"));
    }
    Ok(json)
}

pub fn is_list(json: &Value) -> bool {
    [MODULES, STYLES].iter().any(|key| json.get(key).is_some())
}

pub fn parse(folder: &Path, json: &str) -> Result<Contents, String> {
    folder_id(folder)?;
    let json = object(json)?;
    if is_list(&json) {
        return lists(folder, &json);
    }
    let icon = icon::of(folder, &json)?;
    let json = based_on::resolve(json)?;
    Ok(Contents {
        modules: Manifest::whole(folder, &json, icon.clone())?,
        icon,
        name: shown_text(&json, "name", NAME)?.unwrap_or_default(),
        ..Contents::default()
    })
}

fn lists(folder: &Path, json: &Value) -> Result<Contents, String> {
    if let Some(key) = OF_A_MODULE.iter().find(|key| json.get(key).is_some()) {
        return Err(format!("{key} belongs in an entry of {MODULES}"));
    }
    let name = shown_text(json, "name", NAME)?.ok_or("name is missing")?;
    let icon = icon::own(folder, json)?;
    let mut modules = match json.get(MODULES) {
        None => Vec::new(),
        Some(list) => {
            let all = entries(list, (MODULES, MOST), |entry| {
                Manifest::entry(folder, entry)
            })?;
            unique(MODULES, "id", ids(list))?;
            all
        }
    };
    for module in &mut modules {
        module.icon = module.icon.take().or_else(|| icon.clone());
    }
    let styles = match json.get(STYLES) {
        None => Vec::new(),
        Some(list) => {
            let all = entries(list, (STYLES, MOST), SharedStyle::read)?;
            unique(STYLES, "id", ids(list))?;
            unique(STYLES, "name", all.iter().map(|s| s.name.as_str()))?;
            all
        }
    };
    Ok(Contents {
        name,
        list: true,
        modules,
        styles,
        icon,
    })
}

fn ids(list: &Value) -> impl Iterator<Item = &str> {
    let list = list.as_array().unwrap_or_default().iter();
    list.filter_map(|entry| entry.get("id")?.as_str().map(str::trim))
}

//! The plugins that come with the app, written in the same format as anyone's. A folder of the same
//! name in the user's plugins folder takes the place of one.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::icon::{self, Icon};
use crate::manifest::Manifest;
use crate::{FILE, Found, contents, module, tools, usage};

struct Bundled {
    name: &'static str,
    json: &'static str,
    /// What its `icon.svg` has, as there is no folder to read it from.
    icon: &'static str,
    /// Whether this machine has what it measures.
    here: fn() -> bool,
}

macro_rules! bundled {
    ($name:literal, $here:expr) => {
        Bundled {
            name: $name,
            json: include_str!(concat!("../../../plugins/", $name, "/sysbeat.json")),
            icon: include_str!(concat!("../../../plugins/", $name, "/icon.svg")),
            here: $here,
        }
    };
}

const ALL: [Bundled; 4] = [
    bundled!("claude", || tools::find("claude").is_some()),
    bundled!("agy", || tools::find("agy").is_some()),
    bundled!("codex", || tools::find("codex").is_some()),
    bundled!("opencode-go", usage::opencode_key_known),
];

/// Those of them for this machine that the user's `folder` has no plugin of the same name for.
pub fn bundled(folder: &Path) -> Found {
    let mut found = Found::default();
    let own = |plugin: &&Bundled| !folder.join(plugin.name).join(FILE).is_file();
    for plugin in ALL.iter().filter(own).filter(|p| (p.here)()) {
        match plugin.manifests() {
            Ok(manifests) => found.modules.extend(manifests.into_iter().map(module)),
            Err(problem) => found
                .problems
                .push(format!("Plugin {}: {problem}", plugin.name)),
        }
    }
    found
}

impl Bundled {
    fn manifests(&self) -> Result<Vec<Manifest>, String> {
        let json = contents::object(self.json)?;
        let mut manifests = Manifest::whole(Path::new(self.name), &json, Some(self.icon()?))?;
        for manifest in &mut manifests {
            // It has no folder of its own.
            manifest.folder = std::env::temp_dir();
            manifest.bundled = Some(self.name);
        }
        Ok(manifests)
    }

    fn icon(&self) -> Result<Icon, String> {
        let drawing = icon::drawing(self.icon).map_err(|why| format!("its icon {why}"))?;
        Ok(Icon {
            from: format!("the one of {}", self.name),
            drawing,
        })
    }
}

/// The modules of all of them, on this machine or not.
pub fn all_manifests() -> impl Iterator<Item = Manifest> {
    ALL.iter()
        .filter_map(|plugin| plugin.manifests().ok())
        .flatten()
}

/// The icon of the one of that name, which those based on it get.
pub fn icon(name: &str) -> Result<Option<Icon>, String> {
    let plugin = ALL.iter().find(|p| p.name == name);
    plugin.map(Bundled::icon).transpose()
}

/// The names of all of them, on this machine or not.
pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|plugin| plugin.name)
}

/// The `sysbeat.json` of the one of that name.
pub fn json(name: &str) -> Option<&'static str> {
    ALL.iter()
        .find(|p| p.name == name)
        .map(|plugin| plugin.json)
}

/// Makes a plugin of the user's own, based on a bundled one, in `folder` to be changed there, and
/// returns where it is. What is there already stays as it is.
pub fn customize(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let name = names().find(|known| *known == name);
    let name = name.ok_or(io::ErrorKind::NotFound)?;
    let own = folder.join(name);
    // Its file by the old name is what the user wants, and only has to be renamed.
    if contents::is_old(&own) {
        return Ok(own);
    }
    std::fs::create_dir_all(&own)?;
    match std::fs::File::create_new(own.join(FILE)) {
        // Only what differs has to be added, and the rest follows the bundled one.
        Ok(mut file) => writeln!(file, "{{\n  \"based_on\": \"{name}\"\n}}")?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    Ok(own)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_bundled_plugins_are_off_and_run_this_app() {
        for plugin in ALL {
            let [manifest] = &plugin.manifests().unwrap()[..] else {
                panic!("{}: one module", plugin.name);
            };
            let info = manifest.describe();
            let command = format!("sysbeat usage {}", plugin.name);
            assert_eq!(info.command, Some(command.as_str()));
            assert!(!info.enabled && info.alert.is_some());
            assert_eq!(info.customize, Some(plugin.name));
            assert!(manifest.interval >= Duration::from_secs(300));
        }
    }

    #[test]
    fn customizing_keeps_only_the_name_of_the_bundled_one() {
        let folder = std::env::temp_dir().join(format!("sysbeat-based-{}", std::process::id()));
        for name in names() {
            let own = customize(&folder, name).unwrap();
            let json = std::fs::read_to_string(own.join(FILE)).unwrap();
            assert_eq!(json, format!("{{\n  \"based_on\": \"{name}\"\n}}\n"));
            let manifest = &crate::contents::read(&own).unwrap().modules[0];
            let bundled = &ALL.iter().find(|p| p.name == name).unwrap();
            let bundled = &bundled.manifests().unwrap()[0];
            assert_eq!(manifest.command, bundled.command);
            assert_eq!(manifest.bars, bundled.bars);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_by_its_old_name_is_left_alone() {
        let folder = std::env::temp_dir().join(format!("sysbeat-older-{}", std::process::id()));
        let own = folder.join("claude");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join(crate::OLD_FILE), "mine").unwrap();
        assert_eq!(customize(&folder, "claude").unwrap(), own);
        assert!(contents::is_old(&own));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_copy_replaces_the_bundled_one_and_is_never_overwritten() {
        let folder = std::env::temp_dir().join(format!("sysbeat-copy-{}", std::process::id()));
        let own = customize(&folder, "claude").unwrap();
        std::fs::write(own.join(FILE), "mine").unwrap();
        assert_eq!(customize(&folder, "claude").unwrap(), own);
        assert_eq!(std::fs::read_to_string(own.join(FILE)).unwrap(), "mine");
        let keys: Vec<_> = bundled(&folder).modules.iter().map(|m| m.key).collect();
        assert!(!keys.contains(&"plugin.claude"));
        assert!(customize(&folder, "../x").is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

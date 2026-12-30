//! The plugins that come with the app, written in the same format as anyone's. A folder of the same
//! name in the user's plugins folder takes the place of one.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::manifest::Manifest;
use crate::{FILE, Found, module, tools, usage};

struct Bundled {
    name: &'static str,
    json: &'static str,
    /// Whether this machine has what it measures.
    here: fn() -> bool,
}

macro_rules! bundled {
    ($name:literal, $here:expr) => {
        Bundled {
            name: $name,
            json: include_str!(concat!("../../../plugins/", $name, "/plugin.json")),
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
        let mut manifests = Manifest::parse(Path::new(self.name), self.json)?;
        for manifest in &mut manifests {
            // It has no folder of its own.
            manifest.folder = std::env::temp_dir();
            manifest.bundled = Some(self.name);
        }
        Ok(manifests)
    }
}

/// Copies a bundled plugin into the user's `folder` to be changed there, and returns where it is.
/// What is there already stays as it is.
pub fn customize(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let plugin = ALL.iter().find(|p| p.name == name);
    let plugin = plugin.ok_or(io::ErrorKind::NotFound)?;
    let own = folder.join(plugin.name);
    std::fs::create_dir_all(&own)?;
    match std::fs::File::create_new(own.join(FILE)) {
        Ok(mut file) => file.write_all(plugin.json.as_bytes())?,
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

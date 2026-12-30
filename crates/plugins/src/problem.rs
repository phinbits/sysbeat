//! Why something in the plugins folder can't be used, as the user gets to read it.

use std::fmt;

use sysbeat_core::Module;

use crate::text::shown;
use crate::{KEY, plugin_of};

/// Of a folder's name and of what is wrong with it, in characters.
const NAME: usize = 32;
const WHY: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The folder of the plugin that it is about, unless it is about the folder of all.
    pub plugin: Option<String>,
    about: String,
    pub why: String,
}

impl Problem {
    pub fn of_all(why: &str) -> Self {
        Self {
            plugin: None,
            about: "Plugins folder".to_owned(),
            why: shown(why, WHY),
        }
    }

    /// Of the plugin in the folder of this name.
    pub fn of_plugin(name: &str, why: &str) -> Self {
        Self {
            plugin: Some(name.to_owned()),
            about: format!("Plugin {}", shown(name, NAME)),
            why: shown(why, WHY),
        }
    }

    pub fn of_module(module: Module, why: &str) -> Self {
        let id = module.key.strip_prefix(KEY).unwrap_or(module.key);
        Self {
            plugin: plugin_of(module.key).map(str::to_owned),
            about: format!("Plugin {id}"),
            why: shown(why, WHY),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.about, self.why)
    }
}

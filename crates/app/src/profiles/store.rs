//! Loading and saving all of it, also from a file of before the default style.

use rune::prefs::{Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::Module;

use super::{LIST, PICK, Pick, Profile, Profiles};
use crate::migrate;
use crate::saved::{get, keep};
use crate::settings::Settings;

impl Profiles {
    pub fn load(prefs: Prefs, modules: &[Module]) -> Self {
        let mut profiles = Self {
            prefs,
            normal: Settings::new(modules),
            list: Vec::new(),
            pick: Pick::Automatic,
            unsaved: None,
        };
        profiles.read(modules);
        profiles.pick = match profiles.prefs.get::<Value>(PICK) {
            Some(value) if value.as_str() == Some("normal") => Pick::Always(None),
            Some(value) => {
                let known = |id: &u64| profiles.list.iter().any(|p| p.id == *id);
                let id = value.as_u64().filter(known);
                id.map_or(Pick::Automatic, |id| Pick::Always(Some(id)))
            }
            None => Pick::Automatic,
        };
        profiles.save_converted();
        profiles
    }

    /// Reads the settings and profiles for these modules anew, after converting an old file.
    pub fn reload(&mut self, modules: &[Module]) {
        self.read(modules);
        self.save_converted();
    }

    fn read(&mut self, modules: &[Module]) {
        let mut file = migrate::file(&self.prefs, modules);
        if self.unsaved.is_some() {
            file = migrate::once_saved(file, &self.normal, self.written());
        }
        let profiles = match migrate::run(&file, modules) {
            Some(converted) => {
                self.unsaved.get_or_insert(converted.backup);
                self.normal = converted.settings;
                converted.profiles
            }
            None => {
                self.normal = Settings::new(modules).with(&file);
                get(&file, LIST).unwrap_or_default()
            }
        };
        self.list.clear();
        for profile in profiles.iter().filter_map(Profile::read) {
            if self.list.iter().all(|p| p.id != profile.id) {
                self.list.push(profile);
            }
        }
    }

    /// When that fails, the app goes on with what it has, and the next `save` has all of it.
    fn save_converted(&mut self) {
        if self.unsaved.is_none() {
            return;
        }
        if let Err(error) = self.save() {
            eprintln!("sysbeat: old settings: {error}");
        }
    }

    fn written(&self) -> Value {
        Value::Array(self.list.iter().map(Profile::write).collect())
    }

    pub fn save(&mut self) -> Result<(), PrefsError> {
        if let Some(backup) = &self.unsaved {
            migrate::begin(&mut self.prefs, backup)?;
        }
        self.write()?;
        if self.unsaved.is_some() {
            let modules: Vec<Module> = self.normal.modules.iter().map(|c| c.module).collect();
            migrate::end(&mut self.prefs, &modules)?;
            self.unsaved = None;
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), PrefsError> {
        self.normal.save(&mut self.prefs)?;
        let list = self.written();
        keep(&mut self.prefs, (LIST, list), Value::Array(Vec::new()))?;
        let pick = match self.pick {
            Pick::Automatic => "automatic".into(),
            Pick::Always(None) => "normal".into(),
            Pick::Always(Some(id)) => id.into(),
        };
        keep(&mut self.prefs, (PICK, pick), "automatic".into())
    }
}

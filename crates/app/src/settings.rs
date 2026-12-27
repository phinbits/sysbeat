use std::time::Duration;

use rune::prefs::{Prefs, PrefsError};
use sysbeat_core::Module;

/// How much history the popup charts.
pub const HISTORY_WINDOW: Duration = Duration::from_secs(120);

/// Seconds between samples to choose from.
pub const INTERVALS: [u64; 3] = [1, 2, 5];

const SHOWN: &str = "shown";
const INTERVAL: &str = "interval_seconds";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The modules in the menu bar or taskbar. The popup always has them all.
    pub shown: Vec<Module>,
    pub interval: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shown: vec![Module::Cpu, Module::Memory, Module::Network],
            interval: Duration::from_secs(2),
        }
    }
}

impl Settings {
    /// Missing or unusable values, such as those of another version, become the defaults.
    pub fn load(prefs: &Prefs) -> Self {
        let default = Self::default();
        let keys: Vec<String> = prefs.get(SHOWN).unwrap_or_default();
        let is_shown = |m: &Module| keys.iter().any(|key| key == m.key());
        let shown: Vec<Module> = Module::ALL.into_iter().filter(is_shown).collect();
        let interval = prefs.get(INTERVAL).filter(|s| INTERVALS.contains(s));
        Self {
            shown: if shown.is_empty() {
                default.shown
            } else {
                shown
            },
            interval: interval.map_or(default.interval, Duration::from_secs),
        }
    }

    pub fn save(&self, prefs: &mut Prefs) -> Result<(), PrefsError> {
        let keys: Vec<&str> = self.shown.iter().map(|m| m.key()).collect();
        prefs.set(SHOWN, &keys)?;
        prefs.set(INTERVAL, &self.interval.as_secs())
    }

    pub fn toggle(&mut self, module: Module) {
        if self.shown.contains(&module) {
            self.shown.retain(|m| *m != module);
        } else {
            self.shown.push(module);
        }
    }

    pub fn history_len(&self) -> usize {
        (HISTORY_WINDOW.as_secs_f64() / self.interval.as_secs_f64()).ceil() as usize + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_choice_loads_back() {
        let mut prefs = Prefs::memory();
        assert_eq!(Settings::load(&prefs), Settings::default());
        let chosen = Settings {
            shown: vec![Module::Gpu, Module::Battery],
            interval: Duration::from_secs(5),
        };
        chosen.save(&mut prefs).unwrap();
        assert_eq!(Settings::load(&prefs), chosen);
    }

    #[test]
    fn unusable_values_fall_back() {
        let mut prefs = Prefs::memory();
        prefs.set(SHOWN, &["fan"]).unwrap();
        prefs.set(INTERVAL, &0u64).unwrap();
        assert_eq!(Settings::load(&prefs), Settings::default());
    }
}

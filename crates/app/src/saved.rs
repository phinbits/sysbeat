//! Settings as named values: how the file keeps them, and how a profile says what it changes.

use std::collections::BTreeMap;
use std::time::Duration;

use rune::prefs::{FromPrefsValue, Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::{Backing, BarWidth, Corners, Flags, Module, Part};

use crate::settings::{Choice, INTERVALS, Place, Settings};

pub type Values = BTreeMap<String, Value>;

const ORDER: &str = "order";
const INTERVAL: &str = "interval_seconds";
const PLACE: &str = "gauges_in";
const BAR_WIDTH: &str = "bar_width";
const BAR_BOX: &str = "bar_box";
const BAR_CORNERS: &str = "bar_corners";
pub const WIDGET: &str = "widget_position";

// Of one module, after its key.
const ENABLED: &str = "enabled";
const GAUGE: &str = "gauge";
const OVERVIEW: &str = "overview";
const PANEL: &str = "panel";
const ALWAYS: &str = "always_read";
const PARTS: &str = "gauge_parts";
/// 0 is off.
const LIMIT: &str = "alert_percent";

impl Settings {
    /// Every setting by its name in the file.
    pub fn values(&self) -> Values {
        let order = self.modules.iter().map(|c| c.module.key);
        let [width, backing] = [self.bars.width.key(), self.bars.backing.key()];
        let widget = self.widget.map(|(x, y)| texts([x, y]));
        let mut values = Values::from([
            (ORDER.to_owned(), texts(order)),
            (INTERVAL.to_owned(), self.interval.as_secs().into()),
            (PLACE.to_owned(), self.place.key().into()),
            (BAR_WIDTH.to_owned(), width.into()),
            (BAR_BOX.to_owned(), backing.into()),
            (BAR_CORNERS.to_owned(), self.bars.corners.key().into()),
            (WIDGET.to_owned(), widget.unwrap_or_default()),
        ]);
        self.modules.iter().for_each(|c| c.write(&mut values));
        values
    }

    /// These settings with some of them changed. Unusable values, such as those of another version,
    /// change nothing.
    pub fn with(mut self, values: &Values) -> Self {
        if let Some(order) = get::<Vec<String>>(values, ORDER) {
            let position = |m: Module| order.iter().position(|key| key == m.key);
            self.modules
                .sort_by_key(|c| position(c.module).unwrap_or(usize::MAX));
        }
        self.modules.iter_mut().for_each(|c| c.read(values));
        if let Some(seconds) = get(values, INTERVAL).filter(|s| INTERVALS.contains(s)) {
            self.interval = Duration::from_secs(seconds);
        }
        let named = |name, key: &str| get::<String>(values, name).as_deref() == Some(key);
        let place = Place::ALL.into_iter().find(|p| named(PLACE, p.key()));
        self.place = place.unwrap_or(self.place);
        let width = BarWidth::ALL
            .into_iter()
            .find(|w| named(BAR_WIDTH, w.key()));
        self.bars.width = width.unwrap_or(self.bars.width);
        let backing = Backing::ALL.into_iter().find(|b| named(BAR_BOX, b.key()));
        self.bars.backing = backing.unwrap_or(self.bars.backing);
        let mut corners = Corners::ALL.into_iter();
        let corners = corners.find(|c| named(BAR_CORNERS, c.key()));
        self.bars.corners = corners.unwrap_or(self.bars.corners);
        let widget = get::<[i32; 2]>(values, WIDGET).map(Into::into);
        self.widget = widget.or(self.widget);
        self
    }

    pub fn load(prefs: &Prefs, modules: &[Module]) -> Self {
        let default = Self::new(modules);
        let names = default.values().into_keys();
        let saved = names.filter_map(|name| {
            let value = prefs.get(&name)?;
            Some((name, value))
        });
        let saved = saved.collect();
        default.with(&saved)
    }

    pub fn save(&self, prefs: &mut Prefs) -> Result<(), PrefsError> {
        let modules: Vec<Module> = self.modules.iter().map(|c| c.module).collect();
        let mut default = Self::new(&modules).values();
        // Plugins come and go, so there is no order that goes without saying.
        default.insert(ORDER.to_owned(), Value::Null);
        for (name, value) in self.values() {
            let default = default.remove(&name).unwrap_or_default();
            keep(prefs, (&name, value), default)?;
        }
        Ok(())
    }
}

impl Choice {
    fn write(&self, values: &mut Values) {
        let module = self.module;
        let mut put = |name: &str, value: Value| {
            values.insert(key(module, name), value);
        };
        // Turning a plugin on allows this one command, and not what the plugin may run later.
        let allowed = module.command.filter(|_| self.enabled);
        put(ENABLED, allowed.map_or(self.enabled.into(), Value::from));
        put(GAUGE, self.gauge.into());
        put(OVERVIEW, self.overview.into());
        put(PANEL, self.panel.into());
        put(ALWAYS, self.always.into());
        for (i, toggle) in module.toggles.iter().enumerate() {
            put(toggle.key, self.toggles.has(i).into());
        }
        let parts = module.parts.iter().filter(|p| self.parts.has(**p));
        put(PARTS, texts(parts.map(|p| p.key())));
        put(LIMIT, u64::from(self.limit.unwrap_or(0)).into());
    }

    fn read(&mut self, values: &Values) {
        let module = self.module;
        let on = |name: &str, now: bool| get(values, &key(module, name)).unwrap_or(now);
        self.enabled = match (module.command, values.get(&key(module, ENABLED))) {
            (Some(command), Some(allowed)) => allowed.as_str() == Some(command),
            _ => on(ENABLED, self.enabled),
        };
        self.gauge = on(GAUGE, self.gauge);
        self.overview = on(OVERVIEW, self.overview);
        self.panel = on(PANEL, self.panel);
        self.always = on(ALWAYS, self.always);
        for (i, toggle) in module.toggles.iter().enumerate() {
            self.toggles.set(i, on(toggle.key, self.toggles.has(i)));
        }
        let saved: Vec<String> = get(values, &key(module, PARTS)).unwrap_or_default();
        let parts = module.parts.iter().copied();
        let parts: Flags = parts
            .filter(|p| saved.iter().any(|s| s == p.key()))
            .collect();
        let shows = |part: &Part| *part != Part::Label && parts.has(*part);
        if module.parts.iter().any(shows) {
            self.parts = parts;
        }
        let limits = module.alert.as_ref().map_or(&[][..], |alert| alert.limits);
        match get::<u64>(values, &key(module, LIMIT)) {
            Some(0) => self.limit = None,
            Some(limit) => {
                let mut limits = limits.iter().copied();
                self.limit = limits.find(|l| u64::from(*l) == limit).or(self.limit);
            }
            None => {}
        }
    }
}

fn key(module: Module, name: &str) -> String {
    format!("{}_{name}", module.key)
}

pub fn get<T: FromPrefsValue>(values: &Values, name: &str) -> Option<T> {
    T::from_prefs_value(values.get(name)?)
}

fn texts<T: Into<Value>>(items: impl IntoIterator<Item = T>) -> Value {
    Value::Array(items.into_iter().map(Into::into).collect())
}

/// Writes only what changed: every write replaces the whole file. After one that failed, `prefs` has
/// what the file doesn't, so then nothing counts as unchanged.
pub fn keep(
    prefs: &mut Prefs,
    (name, value): (&str, Value),
    default: Value,
) -> Result<(), PrefsError> {
    if prefs.last_save_ok() && prefs.get(name).unwrap_or(default) == value {
        return Ok(());
    }
    prefs.set(name, &value)
}

#[cfg(test)]
mod tests {
    use sysbeat_core::{Bars, Info};

    use super::*;

    #[test]
    fn a_saved_choice_loads_back() {
        let mut prefs = Prefs::memory();
        let load = |prefs: &Prefs| Settings::load(prefs, &Module::BUILT_IN);
        let default = Settings::new(&Module::BUILT_IN);
        assert_eq!(load(&prefs), default);
        let mut chosen = Settings {
            interval: Duration::from_secs(5),
            place: Place::Floating,
            bars: Bars {
                width: BarWidth::Thin,
                backing: Backing::Shared,
                corners: Corners::Square,
            },
            widget: Some((-1200, 40)),
            ..default.clone()
        };
        chosen.move_to(Module::NETWORK, Module::CPU);
        chosen.set(Module::GPU, |c| (c.enabled, c.overview) = (false, false));
        chosen.set(Module::MEMORY, |c| (c.gauge, c.always) = (false, true));
        chosen.set(Module::NETWORK, |c| c.toggles.set(0usize, true));
        chosen.set(Module::CPU, |c| {
            c.parts = [Part::Chart].into_iter().collect();
            (c.limit, c.panel) = (Some(90), false);
        });
        chosen.save(&mut prefs).unwrap();
        assert_eq!(load(&prefs), chosen);
        chosen.modules = default.modules;
        chosen.save(&mut prefs).unwrap();
        assert_eq!(load(&prefs), chosen, "back to the defaults");
    }

    #[test]
    fn a_plugin_stays_on_only_with_the_command_it_was_turned_on_with() {
        static SAFE: Info = Info {
            key: "plugin.x",
            command: Some("./x.sh"),
            enabled: false,
            ..Info::PERCENT
        };
        static CHANGED: Info = Info {
            key: "plugin.x",
            command: Some("./y.sh"),
            enabled: false,
            ..Info::PERCENT
        };
        let [safe, changed] = [Module::new(&SAFE), Module::new(&CHANGED)];
        let mut prefs = Prefs::memory();
        let mut settings = Settings::new(&[safe]);
        settings.set(safe, |c| c.enabled = true);
        settings.save(&mut prefs).unwrap();
        let enabled = |prefs: &Prefs, module| Settings::load(prefs, &[module]).modules[0].enabled;
        assert!(enabled(&prefs, safe) && !enabled(&prefs, changed));
        prefs.set("plugin.x_enabled", &true).unwrap();
        assert!(!enabled(&prefs, safe), "nobody saw what it runs");
    }

    #[test]
    fn a_change_that_could_not_be_saved_is_tried_again() {
        let folder = std::env::temp_dir().join(format!("sysbeat-save-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // With a file where its folder should be, nothing can be saved.
        let blocked = folder.join("settings");
        std::fs::write(&blocked, "").unwrap();
        let mut prefs = Prefs::at(blocked.join("prefs.json"));
        let mut settings = Settings::new(&Module::BUILT_IN);
        settings.set(Module::GPU, |c| c.enabled = false);
        assert!(settings.save(&mut prefs).is_err());
        assert!(settings.save(&mut prefs).is_err(), "it isn't forgotten");
        std::fs::remove_file(&blocked).unwrap();
        settings.save(&mut prefs).unwrap();
        let saved = Prefs::at(blocked.join("prefs.json"));
        assert_eq!(Settings::load(&saved, &Module::BUILT_IN), settings);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn unusable_values_fall_back() {
        let mut prefs = Prefs::memory();
        prefs.set(ORDER, &["fan"]).unwrap();
        prefs.set(INTERVAL, &0u64).unwrap();
        prefs.set(PLACE, "dock").unwrap();
        prefs.set(BAR_WIDTH, &7u64).unwrap();
        prefs.set(WIDGET, "left").unwrap();
        prefs.set("cpu_enabled", "no").unwrap();
        prefs.set("cpu_alert_percent", &91u64).unwrap();
        prefs.set("cpu_gauge_parts", &["label"]).unwrap();
        prefs.set("network_gauge_parts", &["bar"]).unwrap();
        let loaded = Settings::load(&prefs, &Module::BUILT_IN);
        assert_eq!(loaded, Settings::new(&Module::BUILT_IN));
    }
}

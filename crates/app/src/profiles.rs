//! Profiles: named changes to the normal settings, each for when its condition holds.

use rune::prefs::{Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::Module;

use crate::facts::{Facts, Watch};
use crate::saved::{Values, WIDGET, keep};
use crate::settings::Settings;

const LIST: &str = "profiles";
const PICK: &str = "profile";
const NAME_LENGTH: usize = 24;

/// A profile, or the normal settings.
pub type Who = Option<u64>;

/// When a profile applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    OnBattery,
    /// On battery with less than this percentage left.
    BatteryBelow(u8),
    ExternalDisplay,
    /// Only when the user picks it.
    Picked,
}

impl When {
    pub const LEVELS: [u8; 4] = [10, 20, 30, 50];
    pub const ALL: [Self; 4] = [
        Self::OnBattery,
        Self::BatteryBelow(20),
        Self::ExternalDisplay,
        Self::Picked,
    ];

    /// Names it in the settings file, so it must not change.
    pub fn key(self) -> &'static str {
        match self {
            Self::OnBattery => "on_battery",
            Self::BatteryBelow(_) => "battery_below",
            Self::ExternalDisplay => "external_display",
            Self::Picked => "picked",
        }
    }

    pub fn text(self) -> String {
        match self {
            Self::OnBattery => "On battery".to_owned(),
            Self::BatteryBelow(percent) => format!("On battery, below {percent}%"),
            Self::ExternalDisplay => "With an external display".to_owned(),
            Self::Picked => "Only when I pick it".to_owned(),
        }
    }

    /// What a profile for it is called until the user names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::OnBattery => "On battery",
            Self::BatteryBelow(_) => "Low battery",
            Self::ExternalDisplay => "External display",
            Self::Picked => "My profile",
        }
    }

    fn holds(self, facts: Facts) -> bool {
        match self {
            Self::OnBattery => facts.on_battery.is_some(),
            Self::BatteryBelow(limit) => facts.on_battery.is_some_and(|percent| percent < limit),
            Self::ExternalDisplay => facts.external_display,
            Self::Picked => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// Tells profiles apart for good, as names and places in the list don't.
    pub id: u64,
    pub name: String,
    pub when: When,
    /// Only what differs from the normal settings.
    changes: Values,
}

impl Profile {
    /// How many settings it changes.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    fn read(value: &Value) -> Option<Self> {
        let name = value.get("name")?.as_str()?;
        let percent = value.get("percent").and_then(Value::as_u64);
        let key = value.get("when")?.as_str()?;
        let when = When::ALL.into_iter().find(|w| w.key() == key)?;
        let changes = value.get("changes")?.as_object()?.iter().cloned();
        Some(Self {
            id: value.get("id")?.as_u64()?,
            name: name.chars().take(NAME_LENGTH).collect(),
            when: match when {
                When::BatteryBelow(default) => {
                    let mut levels = When::LEVELS.into_iter();
                    let level = levels.find(|l| Some(u64::from(*l)) == percent);
                    When::BatteryBelow(level.unwrap_or(default))
                }
                when => when,
            },
            changes: changes.collect(),
        })
    }

    fn write(&self) -> Value {
        let mut fields = vec![
            ("id", self.id.into()),
            ("name", self.name.as_str().into()),
            ("when", self.when.key().into()),
        ];
        if let When::BatteryBelow(percent) = self.when {
            fields.push(("percent", percent.into()));
        }
        fields.push((
            "changes",
            Value::Object(self.changes.clone().into_iter().collect()),
        ));
        let fields = fields.into_iter().map(|(name, v)| (name.to_owned(), v));
        Value::Object(fields.collect())
    }
}

/// Which profile the user wants.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pick {
    /// The first whose condition holds, or else the normal settings.
    #[default]
    Automatic,
    Always(Who),
}

/// Everything the settings file holds.
pub struct Profiles {
    pub prefs: Prefs,
    pub normal: Settings,
    /// In the order they are tried.
    pub list: Vec<Profile>,
    pub pick: Pick,
}

impl Profiles {
    pub fn load(prefs: Prefs, modules: &[Module]) -> Self {
        let saved: Vec<Value> = prefs.get(LIST).unwrap_or_default();
        let mut list: Vec<Profile> = Vec::new();
        for profile in saved.iter().filter_map(Profile::read) {
            if list.iter().all(|p| p.id != profile.id) {
                list.push(profile);
            }
        }
        let pick = match prefs.get::<Value>(PICK) {
            Some(value) if value.as_str() == Some("normal") => Pick::Always(None),
            Some(value) => {
                let known = |id: &u64| list.iter().any(|p| p.id == *id);
                let id = value.as_u64().filter(known);
                id.map_or(Pick::Automatic, |id| Pick::Always(Some(id)))
            }
            None => Pick::Automatic,
        };
        Self {
            normal: Settings::load(&prefs, modules),
            prefs,
            list,
            pick,
        }
    }

    pub fn save(&mut self) -> Result<(), PrefsError> {
        self.normal.save(&mut self.prefs)?;
        let list = Value::Array(self.list.iter().map(Profile::write).collect());
        keep(&mut self.prefs, (LIST, list), Value::Array(Vec::new()))?;
        let pick = match self.pick {
            Pick::Automatic => "automatic".into(),
            Pick::Always(None) => "normal".into(),
            Pick::Always(Some(id)) => id.into(),
        };
        keep(&mut self.prefs, (PICK, pick), "automatic".into())
    }

    pub fn get(&self, who: Who) -> Option<&Profile> {
        self.list.iter().find(|p| Some(p.id) == who)
    }

    pub fn get_mut(&mut self, who: Who) -> Option<&mut Profile> {
        self.list.iter_mut().find(|p| Some(p.id) == who)
    }

    pub fn name(&self, who: Who) -> &str {
        self.get(who).map_or("Normal", |p| &p.name)
    }

    /// Whose settings are in use.
    pub fn active(&self, facts: Facts) -> Who {
        match self.pick {
            Pick::Automatic => Some(self.list.iter().find(|p| p.when.holds(facts))?.id),
            Pick::Always(who) => who,
        }
    }

    /// What must be known to tell which one is active.
    pub fn watch(&self) -> Watch {
        let automatic = self.pick == Pick::Automatic;
        let any = |test: fn(When) -> bool| automatic && self.list.iter().any(|p| test(p.when));
        Watch {
            battery: any(|w| matches!(w, When::OnBattery | When::BatteryBelow(_))),
            displays: any(|w| w == When::ExternalDisplay),
        }
    }

    pub fn settings(&self, who: Who) -> Settings {
        let normal = self.normal.clone();
        match self.get(who) {
            Some(profile) => normal.with(&profile.changes),
            None => normal,
        }
    }

    /// Changes the settings of one. A profile notes only what then differs from the normal ones.
    pub fn change(&mut self, who: Who, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings(who);
        let before = settings.values();
        let normal = self.normal.values();
        if who.is_none() {
            return change(&mut self.normal);
        }
        let Some(profile) = self.get_mut(who) else {
            return;
        };
        change(&mut settings);
        for (name, value) in settings.values() {
            // Where the widget is isn't a choice for some occasion.
            if name == WIDGET || before.get(&name) == Some(&value) {
                continue;
            }
            if normal.get(&name) == Some(&value) {
                profile.changes.remove(&name);
            } else {
                profile.changes.insert(name, value);
            }
        }
    }

    pub fn reset(&mut self, who: Who) {
        if let Some(profile) = self.get_mut(who) {
            profile.changes.clear();
        }
    }

    /// A new one, for the first condition that has none yet.
    pub fn add(&mut self) -> u64 {
        let id = self.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let used = |when: &When| self.list.iter().any(|p| p.when.key() == when.key());
        let mut free = When::ALL.into_iter().filter(|when| !used(when));
        let when = free.next().unwrap_or(When::Picked);
        self.list.push(Profile {
            id,
            name: when.name().to_owned(),
            when,
            changes: Values::new(),
        });
        id
    }

    pub fn remove(&mut self, who: Who) {
        self.list.retain(|p| Some(p.id) != who);
        if self.pick == Pick::Always(who) {
            self.pick = Pick::Automatic;
        }
    }

    pub fn set_when(&mut self, who: Who, when: When) {
        if let Some(profile) = self.get_mut(who) {
            if profile.name == profile.when.name() {
                profile.name = when.name().to_owned();
            }
            profile.when = when;
        }
    }

    pub fn rename(&mut self, who: Who, name: &str) {
        if let Some(profile) = self.get_mut(who) {
            let name: String = name.trim().chars().take(NAME_LENGTH).collect();
            profile.name = if name.is_empty() {
                profile.when.name().to_owned()
            } else {
                name
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn profiles() -> Profiles {
        Profiles::load(Prefs::memory(), &Module::BUILT_IN)
    }

    const PLUGGED_IN: Facts = Facts {
        on_battery: None,
        external_display: false,
    };

    fn on_battery(percent: u8) -> Facts {
        Facts {
            on_battery: Some(percent),
            ..PLUGGED_IN
        }
    }

    #[test]
    fn the_first_whose_condition_holds_is_active() {
        let mut profiles = profiles();
        assert_eq!(profiles.watch(), Watch::default());
        let [power, low, display] = [(); 3].map(|()| Some(profiles.add()));
        assert_eq!(profiles.active(PLUGGED_IN), None);
        assert_eq!(profiles.active(on_battery(10)), power);
        let profile = profiles.list.remove(0);
        profiles.list.push(profile);
        assert_eq!(profiles.active(on_battery(10)), low);
        assert_eq!(profiles.active(on_battery(20)), power, "not below 20%");
        let docked = Facts {
            external_display: true,
            ..on_battery(80)
        };
        assert_eq!(profiles.active(docked), display);
        profiles.pick = Pick::Always(None);
        assert_eq!(profiles.active(docked), None);
        assert_eq!(profiles.watch(), Watch::default(), "nothing to find out");
        profiles.pick = Pick::Always(low);
        profiles.remove(low);
        assert_eq!(profiles.active(docked), display);
    }

    #[test]
    fn a_profile_follows_the_normal_settings_in_all_else() {
        let mut profiles = profiles();
        let who = Some(profiles.add());
        let seconds = Duration::from_secs;
        profiles.change(who, |s| {
            s.interval = seconds(5);
            s.set(Module::GPU, |c| c.enabled = false);
            s.widget = Some((1, 2));
        });
        assert_eq!(profiles.get(who).unwrap().len(), 2);
        assert_eq!(profiles.normal, Settings::new(&Module::BUILT_IN));
        profiles.change(None, |s| {
            s.set(Module::CPU, |c| c.limit = Some(90));
            s.move_to(Module::DISK, Module::CPU);
        });
        let settings = profiles.settings(who);
        assert_eq!(settings.interval, seconds(5));
        assert_eq!(settings.choice(Module::CPU).limit, Some(90));
        assert_eq!(settings.modules[0].module, Module::DISK);
        assert!(!settings.choice(Module::GPU).enabled);
        profiles.change(who, |s| s.set(Module::CPU, |c| c.limit = None));
        assert_eq!(profiles.settings(who).choice(Module::CPU).limit, None);
        profiles.change(who, |s| s.interval = seconds(2));
        assert_eq!(profiles.get(who).unwrap().len(), 2, "as the normal ones");
        profiles.reset(who);
        assert_eq!(profiles.settings(who), profiles.normal);
    }

    #[test]
    fn profiles_load_back() {
        let mut saved = profiles();
        let [first, second] = [(); 2].map(|()| Some(saved.add()));
        saved.change(first, |s| s.set(Module::CPU, |c| c.gauge = false));
        saved.set_when(second, When::BatteryBelow(30));
        saved.rename(second, "  Nearly out, and with too long a name ");
        saved.pick = Pick::Always(second);
        saved.save().unwrap();
        let (list, pick) = (saved.list.clone(), saved.pick);
        let loaded = Profiles::load(saved.prefs, &Module::BUILT_IN);
        assert_eq!((&loaded.list, loaded.pick), (&list, pick));
        assert_eq!(loaded.name(second), "Nearly out, and with too");
        assert!(!loaded.settings(first).choice(Module::CPU).gauge);
    }

    #[test]
    fn unusable_profiles_are_left_out() {
        let mut prefs = Prefs::memory();
        let list = r#"[7, {"id": 1}, {"id": 2, "name": "A", "when": "at_night", "changes": {}},
            {"id": 3, "name": "B", "when": "battery_below", "percent": 200, "changes": {"x": 1}},
            {"id": 3, "name": "C", "when": "picked", "changes": {}}]"#;
        let list = rune::rune_json::parse_owned(list).unwrap();
        prefs.set(LIST, &list).unwrap();
        prefs.set(PICK, &9u64).unwrap();
        let profiles = Profiles::load(prefs, &Module::BUILT_IN);
        assert_eq!(profiles.pick, Pick::Automatic);
        let [profile] = &profiles.list[..] else {
            panic!("{:?}", profiles.list);
        };
        assert_eq!(profile.when, When::BatteryBelow(20));
        assert_eq!(profiles.settings(Some(3)), profiles.normal);
    }

    #[test]
    fn a_name_the_user_did_not_choose_follows_the_condition() {
        let mut profiles = profiles();
        let who = Some(profiles.add());
        profiles.set_when(who, When::ExternalDisplay);
        assert_eq!(profiles.name(who), "External display");
        profiles.rename(who, "Desk");
        profiles.set_when(who, When::OnBattery);
        assert_eq!(profiles.name(who), "Desk");
        profiles.rename(who, " ");
        assert_eq!(profiles.name(who), "On battery");
    }
}

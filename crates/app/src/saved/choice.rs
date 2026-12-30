//! The values of one module and of its gauges.

use std::time::Duration;

use rune::rune_json::Value;
use sysbeat_core::{AlertAt, BarWidth, Corners, Label, LabelAt, Module, Own, Parts};

use super::{Values, get, named, texts};
use crate::faces::Face;
use crate::settings::Choice;

// Of one module, after its key.
const ENABLED: &str = "enabled";
const OVERVIEW: &str = "overview";
const PANEL: &str = "panel";
const ALWAYS: &str = "always_read";
const EVERY: &str = "check_seconds";
/// The ids of the module's bars in the order of their gauges, those without one marked.
pub const BARS: &str = "bars";
const HIDDEN: char = '-';

// Of one gauge, after its prefix.
pub const GAUGE: &str = "gauge";
pub const LABEL: &str = "label";
pub const PARTS: &str = "gauge_parts";
/// 0 is none, a number is one, a list is several.
pub const LIMIT: &str = "alert_percent";
pub const COLOR: &str = "color";
const LABEL_AT: &str = "label_position";
const WIDTH: &str = "bar_width";
const CORNERS: &str = "bar_corners";

pub fn key(module: Module, name: &str) -> String {
    format!("{}_{name}", module.key)
}

/// The name of what turns a module on.
pub fn enabled_key(module: Module) -> String {
    key(module, ENABLED)
}

/// What names a gauge: the module, or one of its bars after a colon.
pub fn gauge_key(module: Module, slot: usize) -> String {
    match module.bars.get(slot) {
        Some(bar) => format!("{}:{}", module.key, bar.id),
        None => module.key.to_owned(),
    }
}

/// The name of an option's value. Its own form, with two colons, keeps a plugin from choosing ids
/// that make it the name of another value, such as the one that turns a module on.
fn option_key(module: Module, id: &str) -> String {
    format!("{}:option:{id}", module.key)
}

/// Whether `name` is of one of the module's bars, whether it still has that bar or not.
pub fn is_of_bar(module: Module, name: &str) -> bool {
    let rest = name.strip_prefix(module.key);
    let rest = rest.and_then(|rest| rest.strip_prefix(':'));
    rest.is_some_and(|rest| !rest.contains(':'))
}

/// The names of everything saved for a module.
pub fn names(module: Module) -> impl Iterator<Item = String> {
    let mut values = Values::new();
    Choice::new(module).write(&mut values);
    values.into_keys()
}

impl Choice {
    pub(super) fn write(&self, values: &mut Values) {
        let module = self.module;
        let mut put = |name: &str, value: Value| {
            values.insert(key(module, name), value);
        };
        // Turning a plugin on allows this one command, and for one added by link this version and
        // these files, and not what the plugin may run later.
        let allowed = module.allowed().filter(|_| self.enabled);
        put(ENABLED, allowed.map_or(self.enabled.into(), Value::from));
        put(OVERVIEW, self.overview.into());
        put(PANEL, self.panel.into());
        put(ALWAYS, self.always.into());
        for (i, toggle) in module.toggles.iter().enumerate() {
            put(toggle.key, self.toggles.has(i).into());
        }
        if module.every.is_some() {
            let every = self.every.map(|every| every.as_secs().into());
            put(EVERY, every.unwrap_or_default());
        }
        if !module.bars.is_empty() {
            put(BARS, texts(self.slots().map(|slot| self.spelled(slot))));
        }
        self.write_options(values);
        for slot in 0..module.bars.len().max(1) {
            self.write_face(slot, values);
        }
    }

    fn write_options(&self, values: &mut Values) {
        for (option, picked) in self.module.options.iter().zip(self.options) {
            let value = match option.choices.get(usize::from(picked)) {
                Some((id, _)) => (*id).into(),
                None => (picked == 1).into(),
            };
            values.insert(option_key(self.module, option.id), value);
        }
    }

    fn spelled(&self, slot: usize) -> String {
        let id = self.module.bars[slot].id;
        if self.faces[slot].gauge {
            id.to_owned()
        } else {
            format!("{HIDDEN}{id}")
        }
    }

    fn write_face(&self, slot: usize, values: &mut Values) {
        let (module, face) = (self.module, self.faces[slot]);
        let prefix = gauge_key(module, slot);
        let mut put = |name: &str, value: Value| {
            values.insert(format!("{prefix}_{name}"), value);
        };
        if module.bars.is_empty() {
            put(GAUGE, face.gauge.into());
        }
        put(LABEL, face.label.text().into());
        put(LIMIT, spelled_alerts(face.alerts));
        let own = face.own;
        let parts = own.parts.map(|parts| texts(parts.spelled(module)));
        put(PARTS, parts.unwrap_or_default());
        let color = own.color.map(sysbeat_plugins::colors_json);
        put(COLOR, color.unwrap_or_default());
        let at = own.label.map(|at| at.key().into());
        put(LABEL_AT, at.unwrap_or_default());
        let width = own.width.map(|width| width.key().into());
        put(WIDTH, width.unwrap_or_default());
        let corners = own.corners.map(|corners| corners.key().into());
        put(CORNERS, corners.unwrap_or_default());
    }

    pub(super) fn read(&mut self, values: &Values) {
        let module = self.module;
        let on = |name: &str, now: bool| get(values, &key(module, name)).unwrap_or(now);
        self.enabled = match (module.allowed(), values.get(&enabled_key(module))) {
            (Some(now), Some(saved)) => saved.as_str() == Some(now),
            _ => on(ENABLED, self.enabled),
        };
        self.overview = on(OVERVIEW, self.overview);
        self.panel = on(PANEL, self.panel);
        self.always = on(ALWAYS, self.always);
        for (i, toggle) in module.toggles.iter().enumerate() {
            self.toggles.set(i, on(toggle.key, self.toggles.has(i)));
        }
        self.read_options(values);
        self.every = own(values, &key(module, EVERY), self.every, |saved| {
            let saved = Duration::from_secs(saved.as_u64()?);
            self.every_range()?.contains(&saved).then_some(saved)
        });
        // As often as the plugin says goes without saying.
        self.every = self.every.filter(|every| Some(*every) != module.every);
        self.read_bars(values);
        let faces = self.faces.iter_mut().take(module.bars.len().max(1));
        for (slot, face) in faces.enumerate() {
            face.read(values, (module, &gauge_key(module, slot)));
        }
    }

    /// Ids that the module no longer has are ignored, and so is a list of none of its bars.
    fn read_bars(&mut self, values: &Values) {
        let Some(saved) = get::<Vec<String>>(values, &key(self.module, BARS)) else {
            return;
        };
        let bars = self.module.bars;
        let mut listed: Vec<(usize, bool)> = Vec::new();
        for entry in &saved {
            let id = entry.trim_start_matches(HIDDEN);
            let slot = bars.iter().position(|bar| bar.id == id);
            if let Some(slot) = slot.filter(|slot| listed.iter().all(|l| l.0 != *slot)) {
                listed.push((slot, !entry.starts_with(HIDDEN)));
            }
        }
        if listed.is_empty() {
            return;
        }
        let rest = (0..bars.len()).filter(|slot| listed.iter().all(|l| l.0 != *slot));
        let rest: Vec<_> = rest.map(|slot| (slot, false)).collect();
        listed.extend(rest);
        for (at, (slot, shown)) in listed.into_iter().enumerate() {
            self.order[at] = slot as u8;
            self.faces[slot].gauge = shown;
        }
    }

    fn read_options(&mut self, values: &Values) {
        let module = self.module;
        for (option, picked) in module.options.iter().zip(&mut self.options) {
            let name = option_key(module, option.id);
            let saved = if option.choices.is_empty() {
                get::<bool>(values, &name).map(u8::from)
            } else {
                let saved = get::<String>(values, &name);
                let mut ids = option.choices.iter().map(|(id, _)| *id);
                let chosen = saved.and_then(|saved| ids.position(|id| id == saved));
                chosen.and_then(|i| u8::try_from(i).ok())
            };
            *picked = saved.unwrap_or(*picked);
        }
    }
}

impl Face {
    fn read(&mut self, values: &Values, (module, prefix): (Module, &str)) {
        let name = |name: &str| format!("{prefix}_{name}");
        if module.bars.is_empty() {
            self.gauge = get(values, &name(GAUGE)).unwrap_or(self.gauge);
        }
        if let Some(label) = get::<String>(values, &name(LABEL)) {
            self.label = Label::new(&label);
        }
        let saved = values.get(&name(LIMIT));
        let saved = saved.and_then(|saved| alerts(module, saved));
        self.alerts = saved.unwrap_or(self.alerts);
        let old = self.own;
        self.own = Own {
            parts: own(values, &name(PARTS), old.parts, |v| parts(module, v)),
            color: own(values, &name(COLOR), old.color, sysbeat_plugins::colors),
            label: own(values, &name(LABEL_AT), old.label, |_| {
                named(values, &name(LABEL_AT), &LabelAt::ALL, LabelAt::key)
            }),
            width: own(values, &name(WIDTH), old.width, |_| {
                named(values, &name(WIDTH), &BarWidth::ALL, BarWidth::key)
            }),
            corners: own(values, &name(CORNERS), old.corners, |_| {
                named(values, &name(CORNERS), &Corners::ALL, Corners::key)
            }),
        };
    }
}

/// How many levels of the user's own a gauge can have, so that all chips fit in their row.
pub const OWN_LEVELS: usize = 2;

fn spelled_alerts(at: AlertAt) -> Value {
    let mut levels = at.iter().map(u64::from);
    match (levels.next(), levels.next()) {
        (None, _) => 0u64.into(),
        (Some(one), None) => one.into(),
        _ => texts(at.iter().map(u64::from)),
    }
}

/// The alert levels saved as `saved`, without the entries that are unusable and those there is no
/// chip for. `None` when nothing of it is usable.
pub fn alerts(module: Module, saved: &Value) -> Option<AlertAt> {
    let offered = module.alert.as_ref()?.limits;
    let entries = match saved.as_array() {
        Some(entries) => entries.iter().collect(),
        None if saved.as_u64() == Some(0) => Vec::new(),
        None => vec![saved],
    };
    let mut at = AlertAt::default();
    let mut own = 0;
    for entry in &entries {
        let level = entry.as_u64().and_then(|level| u8::try_from(level).ok());
        let Some(level) = level.filter(|l| (1..=99).contains(l) && !at.has(*l)) else {
            continue;
        };
        if !offered.contains(&level) {
            if own == OWN_LEVELS {
                continue;
            }
            own += 1;
        }
        at.set(level, true);
    }
    (entries.is_empty() || !at.is_empty()).then_some(at)
}

/// Keys of parts as the file has them.
pub fn parts(module: Module, value: &Value) -> Option<Parts> {
    let keys = value.as_array()?.iter();
    let keys: Vec<&str> = keys.filter_map(Value::as_str).collect();
    Parts::parse(module, keys.iter().copied())
}

/// A value a gauge may have of its own: `null` follows the default, and what is unusable or absent
/// changes nothing.
fn own<T>(
    values: &Values,
    name: &str,
    now: Option<T>,
    parse: impl FnOnce(&Value) -> Option<T>,
) -> Option<T> {
    match values.get(name) {
        None => now,
        Some(Value::Null) => None,
        Some(value) => parse(value).or(now),
    }
}

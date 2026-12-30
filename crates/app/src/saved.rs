//! Settings as named values: how the file keeps them, and how a profile says what it changes.

use std::collections::BTreeMap;
use std::time::Duration;

use rune::prefs::{FromPrefsValue, Prefs, PrefsError};
use rune::rune_json::Value;
use sysbeat_core::{
    Backing, BarWidth, Corners, Flags, LabelAt, Limits, Module, Order, Part, shows_something,
};

use crate::settings::{INTERVALS, Place, Settings};

pub mod choice;

pub type Values = BTreeMap<String, Value>;

const ORDER: &str = "order";
const INTERVAL: &str = "interval_seconds";
const PLACE: &str = "gauges_in";
const BAR_WIDTH: &str = "bar_width";
const BAR_BOX: &str = "bar_box";
const BAR_CORNERS: &str = "bar_corners";
const LABEL_AT: &str = "label_position";
const PART_ORDER: &str = "part_order";
const DEFAULT_PARTS: &str = "default_parts";
const DEFAULT_COLOR: &str = "default_color";
const LIMITS: &str = "limits";
pub const WIDGET: &str = "widget_position";
/// Tells a file in which what is absent follows the default style from an older one.
pub const VERSION: &str = "style_version";
pub const CURRENT: u64 = 2;

impl Settings {
    /// Every setting by its name in the file. `null` is a gauge that follows the default.
    pub fn values(&self) -> Values {
        let order = self.modules.iter().map(|c| c.module.key);
        let bars = self.style.bars;
        let widget = self.widget.map(|(x, y)| texts([x, y]));
        let parts = Part::ALL.into_iter().filter(|p| self.style.parts.has(*p));
        let values = [
            (ORDER, texts(order)),
            (INTERVAL, self.interval.as_secs().into()),
            (PLACE, self.place.key().into()),
            (BAR_WIDTH, bars.width.key().into()),
            (BAR_BOX, bars.backing.key().into()),
            (BAR_CORNERS, bars.corners.key().into()),
            (WIDGET, widget.unwrap_or_default()),
            (LABEL_AT, bars.label.key().into()),
            (PART_ORDER, texts(bars.order.parts().map(Part::key))),
            (DEFAULT_PARTS, texts(parts.map(Part::key))),
            (
                DEFAULT_COLOR,
                sysbeat_plugins::colors_json(self.style.color),
            ),
            (LIMITS, bars.limits.key().into()),
        ];
        let values = values.map(|(name, value)| (name.to_owned(), value));
        let mut values = Values::from(values);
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
        let place = named(values, PLACE, &Place::ALL, Place::key);
        self.place = place.unwrap_or(self.place);
        self.read_style(values);
        let widget = get::<[i32; 2]>(values, WIDGET).map(Into::into);
        self.widget = widget.or(self.widget);
        self
    }

    fn read_style(&mut self, values: &Values) {
        let style = &mut self.style;
        let bars = &mut style.bars;
        let width = named(values, BAR_WIDTH, &BarWidth::ALL, BarWidth::key);
        bars.width = width.unwrap_or(bars.width);
        let backing = named(values, BAR_BOX, &Backing::ALL, Backing::key);
        bars.backing = backing.unwrap_or(bars.backing);
        let corners = named(values, BAR_CORNERS, &Corners::ALL, Corners::key);
        bars.corners = corners.unwrap_or(bars.corners);
        let at = named(values, LABEL_AT, &LabelAt::ALL, LabelAt::key);
        bars.label = at.unwrap_or(bars.label);
        let limits = named(values, LIMITS, &Limits::ALL, Limits::key);
        bars.limits = limits.unwrap_or(bars.limits);
        if let Some(order) = get::<Vec<String>>(values, PART_ORDER) {
            bars.order = Order::new(order.iter().map(String::as_str));
        }
        if let Some(saved) = get::<Vec<String>>(values, DEFAULT_PARTS) {
            let listed = |part: &Part| saved.iter().any(|s| s == part.key());
            let parts: Flags = Part::ALL.into_iter().filter(listed).collect();
            if shows_something(parts) {
                style.parts = parts;
            }
        }
        let color = values.get(DEFAULT_COLOR);
        let color = color.and_then(sysbeat_plugins::colors);
        style.color = color.unwrap_or(style.color);
    }

    /// What the file has. The app itself asks `Profiles`, which also converts an old one.
    #[cfg(test)]
    pub fn load(prefs: &Prefs, modules: &[Module]) -> Self {
        let default = Self::new(modules);
        let saved = present(prefs, default.values().into_keys());
        default.with(&saved)
    }

    pub fn save(&self, prefs: &mut Prefs) -> Result<(), PrefsError> {
        keep(prefs, (VERSION, CURRENT.into()), Value::Null)?;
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

/// Those of `names` that the file has.
pub fn present(prefs: &Prefs, names: impl IntoIterator<Item = String>) -> Values {
    let saved = names.into_iter().filter_map(|name| {
        let value = prefs.get(&name)?;
        Some((name, value))
    });
    saved.collect()
}

pub fn get<T: FromPrefsValue>(values: &Values, name: &str) -> Option<T> {
    T::from_prefs_value(values.get(name)?)
}

/// The one of `all` whose key is saved under `name`.
fn named<T: Copy>(values: &Values, name: &str, all: &[T], key: fn(T) -> &'static str) -> Option<T> {
    let saved = get::<String>(values, name)?;
    all.iter().copied().find(|one| key(*one) == saved)
}

fn texts<T: Into<Value>>(items: impl IntoIterator<Item = T>) -> Value {
    Value::Array(items.into_iter().map(Into::into).collect())
}

/// Writes only what changed: every write replaces the whole file. After one that failed, `prefs` has
/// what the file doesn't, so then nothing counts as unchanged. `null` is taken out of the file.
pub fn keep(
    prefs: &mut Prefs,
    (name, value): (&str, Value),
    default: Value,
) -> Result<(), PrefsError> {
    let gone = value == Value::Null && !prefs.contains(name);
    if prefs.last_save_ok() && (gone || prefs.get(name).unwrap_or(default) == value) {
        return Ok(());
    }
    if value == Value::Null {
        return prefs.remove(name);
    }
    prefs.set(name, &value)
}

#[cfg(test)]
mod tests;

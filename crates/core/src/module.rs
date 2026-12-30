//! What a module is. One describes itself in an `Info`, and measures through a `Meter` that only
//! exists while something needs it. Everything else in the app works from these two, so adding a
//! module changes nothing outside its own file and the list in `modules.rs`.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::io;
use std::ops::Deref;
use std::time::{Duration, Instant};

use crate::{BarInfo, Color, Coloring, OptionInfo, Picked, format};

pub const DASH: &str = "–";

/// Two are equal when they are the same description.
#[derive(Clone, Copy)]
pub struct Module(&'static Info);

impl Module {
    pub const fn new(info: &'static Info) -> Self {
        Self(info)
    }

    /// What its bar, chart and alert go by.
    pub fn percent(self, reading: &Reading) -> Option<f32> {
        reading.levels[0].filter(|_| self.unit == Unit::Percent)
    }

    /// What the user allows by turning it on. `None` for what comes with the app and is no plugin.
    pub fn allowed(self) -> Option<&'static str> {
        self.approval.or(self.command)
    }

    /// Whether it matters when it falls, not when it rises.
    pub fn falls(self) -> bool {
        self.alert.as_ref().is_some_and(|alert| alert.below)
    }

    /// The color `coloring` gives this reading.
    pub fn tint(self, coloring: Coloring, reading: &Reading) -> Option<Color> {
        coloring.color(self.percent(reading), self.falls())
    }

    /// The reading as one line.
    pub fn text(self, reading: &Reading) -> String {
        match (self.unit, reading.levels) {
            (Unit::Percent, [percent, _]) => {
                let own = reading.text.clone();
                own.or_else(|| Some(format!("{:.0}%", percent?)))
                    .unwrap_or_else(|| DASH.to_owned())
            }
            (Unit::Rate, [Some(down), Some(up)]) => {
                let [up, down] = [up, down].map(|v| format::rate(v.into()));
                format!("↑ {up}  ↓ {down}")
            }
            (Unit::Rate, _) => DASH.to_owned(),
        }
    }
}

impl Deref for Module {
    type Target = Info;

    fn deref(&self) -> &Info {
        self.0
    }
}

impl PartialEq for Module {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Module {}

impl Hash for Module {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::from_ref(self.0).hash(state);
    }
}

impl fmt::Debug for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key)
    }
}

pub struct Info {
    /// Names the module in the settings file, so it must not change.
    pub key: &'static str,
    pub name: &'static str,
    /// Short enough for a gauge.
    pub label: &'static str,
    /// What an SVG image of 16 by 16 consists of, or a whole `<svg>` with its own `viewBox`. It is
    /// drawn in one colour.
    pub icon: &'static str,
    pub unit: Unit,
    pub graph: Graph,
    /// What its gauge can consist of.
    pub parts: &'static [Part],
    /// What it consists of while the default style has none of its parts.
    pub default_parts: &'static [Part],
    /// Room for the value in a gauge, in points.
    pub width: f32,
    /// Its own options.
    pub toggles: &'static [Toggle],
    /// Those a plugin can report, of which the user chooses.
    pub bars: &'static [BarInfo],
    /// A plugin's own options.
    pub options: &'static [OptionInfo],
    pub alert: Option<Alert>,
    /// Its color until the user chooses. A plugin may suggest one.
    pub colors: Coloring,
    /// Reading it more often than this shows nothing new.
    pub pace: Duration,
    /// How often a plugin's command runs, unless the user chooses otherwise.
    pub every: Option<Duration>,
    /// How often the user can make it run at the most. Zero is no more often than `every`.
    pub shortest: Duration,
    /// The panel's lines before anything is read, so that it opens at its full height.
    pub outline: fn(Flags) -> Vec<Line>,
    /// Whether it is on until the user decides.
    pub enabled: bool,
    /// Keys of the modules whose readings its meter is handed.
    pub uses: &'static [&'static str],
    /// What an outside plugin runs.
    pub command: Option<&'static str>,
    /// What is saved once the user allowed it, where that is more than `command`.
    pub approval: Option<&'static str>,
    /// The name of a plugin that comes with the app, which the user can base an own one on.
    pub customize: Option<&'static str>,
    pub start: &'static (dyn Fn() -> io::Result<Box<dyn Meter>> + Sync),
}

impl Info {
    /// A percentage that changes all the time. The base to describe others from.
    pub const PERCENT: Self = Self {
        key: "",
        name: "",
        label: "",
        // A plug, which all outside plugins share.
        icon: r#"<path d="M5.75 1.75v3M10.25 1.75v3M3.5 4.75h9v2.5a4.5 4.5 0 0 1-9 0ZM8 11.75v2.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        unit: Unit::Percent,
        graph: Graph::Line,
        parts: &Part::ALL,
        default_parts: &[Part::Label, Part::Value, Part::Bar],
        width: 25.0,
        toggles: &[],
        bars: &[],
        options: &[],
        alert: None,
        colors: Coloring::Plain,
        pace: Duration::ZERO,
        every: None,
        shortest: Duration::ZERO,
        outline: |_| Vec::new(),
        enabled: true,
        uses: &[],
        command: None,
        approval: None,
        customize: None,
        start: &|| Err(io::ErrorKind::Unsupported.into()),
    };
}

/// What `Reading::levels` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// The first is a percentage.
    Percent,
    /// Download and upload, in bytes per second.
    Rate,
}

/// What the overview draws below the module's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graph {
    Nothing,
    Line,
    /// Both rates, on one scale.
    Rates,
    /// A single bar, for what changes slowly.
    Level,
    /// The same with `Reading::note` below it.
    LevelAndNote,
}

/// What a gauge can consist of. The keys name them in the settings file, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Label,
    Value,
    Bar,
    Pie,
    Chart,
}

impl Part {
    pub const ALL: [Self; 5] = [Self::Label, Self::Value, Self::Bar, Self::Pie, Self::Chart];

    pub fn key(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Value => "value",
            Self::Bar => "bar",
            Self::Pie => "pie",
            Self::Chart => "chart",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::Value => "Value",
            Self::Bar => "Bar",
            Self::Pie => "Pie",
            Self::Chart => "Chart",
        }
    }
}

impl From<Part> for usize {
    fn from(part: Part) -> Self {
        part as Self
    }
}

/// An option only one module has.
#[derive(Clone, Copy, Debug)]
pub struct Toggle {
    /// Names it in the settings file, after the module's key, so it must not change.
    pub key: &'static str,
    pub name: &'static str,
    pub on: bool,
    pub place: Place,
}

/// What a toggle changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Gauge,
    Panel,
}

/// The first two toggles of a module that counts in `Unit::Rate`.
pub const ARROWS: usize = 0;
pub const PER_SECOND: usize = 1;

/// Which of up to 32 things are on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags(u32);

impl Flags {
    pub fn has(self, flag: impl Into<usize>) -> bool {
        self.0 >> flag.into() & 1 == 1
    }

    pub fn set(&mut self, flag: impl Into<usize>, on: bool) {
        let bit = 1 << flag.into();
        self.0 = if on { self.0 | bit } else { self.0 & !bit };
    }
}

impl<T: Into<usize>> FromIterator<T> for Flags {
    fn from_iter<I: IntoIterator<Item = T>>(on: I) -> Self {
        let mut flags = Self::default();
        on.into_iter().for_each(|flag| flags.set(flag, true));
        flags
    }
}

pub struct Alert {
    /// The percentages to choose from.
    pub limits: &'static [u8],
    /// Whether it is for a level that fell, not one that rose.
    pub below: bool,
    pub title: &'static str,
    /// With "{}" where the percentage goes.
    pub text: &'static str,
}

/// Measures one module. Started when something first needs it, and dropped soon after nothing does.
pub trait Meter: Send {
    fn read(&mut self, ask: Ask) -> io::Result<Reading>;

    /// What only the module's panel shows. Only read while that is open, as it may cost far more.
    fn details(&mut self, _ask: Ask) -> Details {
        Details::default()
    }

    /// Gets the readings of `Info::uses`, in that order, before `read`. Must not block.
    fn hand(&mut self, _used: &[Used]) {}

    /// Gets what is chosen for `Info::options`, and the chosen interval if `Info::every` is one,
    /// before `read`, every time. Must not block.
    fn configure(&mut self, _picked: Picked, _every: Option<Duration>) {}

    /// Nothing needs the module any more. Unless it is read again soon, the meter is dropped.
    fn rest(&mut self) {}
}

/// A module's key and its newest reading. `None` while it is off, unknown or not read.
pub type Used = (&'static str, Option<(Module, Reading)>);

/// What a reading is for.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    pub now: Instant,
    pub toggles: Flags,
    /// The popup shows it, so `detail` and `note` count too.
    pub full: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// `None` when unreadable. `Unit` says what they are.
    pub levels: [Option<f32>; 2],
    /// One for each of `Info::bars`, or none when none of them is known.
    pub bars: Vec<Option<f32>>,
    /// Stands in for the percentage as text.
    pub text: Option<String>,
    /// Stands beside the name in the overview.
    pub detail: Option<String>,
    pub note: Option<String>,
    /// It needs another reading shortly after to compare with.
    pub pending: bool,
    /// It left out what only the popup shows.
    pub brief: bool,
    /// Nothing to alert about, whatever the level: a battery that is charging.
    pub calm: bool,
}

impl Reading {
    pub fn percent(percent: Option<f32>) -> Self {
        Self {
            levels: [percent, None],
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub lines: Vec<Line>,
    /// As in `Reading`.
    pub pending: bool,
}

/// One line of a panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Caption(String),
    /// `None` shows as a dash.
    Fact(String, Option<String>),
    /// Upright bars side by side, in percent.
    Bars(Vec<f32>),
    Level {
        name: String,
        text: String,
        percent: Option<f32>,
    },
}

impl Line {
    pub fn fact(name: impl Into<String>, value: Option<String>) -> Self {
        Self::Fact(name.into(), value)
    }

    /// Keeps the room of a line that isn't known yet.
    pub fn blank() -> Self {
        Self::Fact(String::new(), Some(String::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_independent() {
        let mut parts: Flags = [Part::Label, Part::Bar].into_iter().collect();
        parts.set(Part::Label, false);
        parts.set(Part::Chart, true);
        let on = Part::ALL.map(|p| parts.has(p));
        assert_eq!(on, [false, false, true, false, true]);
    }
}

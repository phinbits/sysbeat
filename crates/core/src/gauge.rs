use crate::{ARROWS, DASH, Flags, History, Module, PER_SECOND, Part, Reading, Unit, format};

// Widths in points.
const LABEL_WIDTH: f32 = 20.0;
pub(crate) const ARROW_WIDTH: f32 = 9.0;
const PER_SECOND_WIDTH: f32 = 8.0;
const LOOK_GAP: f32 = 3.0;
pub(crate) const COLUMN_WIDTH: f32 = 2.0;
const GAUGE_GAP: f32 = 7.0;
/// Between bars without text, which belong together.
const LONE_BAR_GAP: f32 = 3.0;
const SHARED_GAP: f32 = 2.0;
/// Around the bars in a shared box.
pub(crate) const BOX_INSET: f32 = 2.0;
pub(crate) const EDGE: f32 = 1.0;
/// Readings in a gauge's chart.
pub(crate) const COLUMNS: usize = 14;
/// How finely bars are drawn. A change too small to see isn't worth a redraw.
pub(crate) const STEPS: u8 = 32;

/// A gauge as displayed, so two that look the same are equal.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub module: Module,
    pub(crate) label: bool,
    pub(crate) text: Text,
    pub(crate) bar: Option<Bars>,
    pub(crate) corners: Corners,
    /// In `STEPS`. `None` when unknown, and always for rates.
    pub(crate) level: Option<u8>,
    /// Column heights in `STEPS`, oldest first.
    pub(crate) chart: Option<[u8; COLUMNS]>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Text {
    Nothing,
    Value(String),
    /// Upload over download.
    Rates {
        rows: [String; 2],
        arrows: bool,
        per_second: bool,
    },
}

/// What the user chose for a gauge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub parts: Flags,
    pub toggles: Flags,
    pub bars: Bars,
}

/// How the bars of all gauges look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bars {
    pub width: BarWidth,
    pub backing: Backing,
    pub corners: Corners,
}

/// Of the boxes. The keys name them in the settings file, so they must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corners {
    Square,
    #[default]
    Rounded,
}

impl Corners {
    pub const ALL: [Self; 2] = [Self::Square, Self::Rounded];

    pub fn key(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Rounded => "rounded",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Rounded => "Rounded",
        }
    }

    /// The radius for a box this wide. A thin one gets less, or it would look like a pill.
    pub(crate) fn radius(self, width: f32) -> f32 {
        match self {
            Self::Square => 0.0,
            Self::Rounded => (width / 3.0).min(3.0),
        }
    }
}

/// The keys name them in the settings file, so they must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarWidth {
    Thin,
    #[default]
    Medium,
    Wide,
}

impl BarWidth {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Medium, Self::Wide];

    pub fn key(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Thin => "Thin",
            Self::Medium => "Medium",
            Self::Wide => "Wide",
        }
    }

    fn points(self) -> f32 {
        match self {
            Self::Thin => 3.0,
            Self::Medium => 5.0,
            Self::Wide => 8.0,
        }
    }
}

/// What is behind the bars. The keys name them in the settings file, so they must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backing {
    Nothing,
    /// Each bar has its own box.
    #[default]
    Each,
    /// Neighbouring bars without text are close together in one box.
    Shared,
}

impl Backing {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Each, Self::Shared];

    pub fn key(self) -> &'static str {
        match self {
            Self::Nothing => "none",
            Self::Each => "each",
            Self::Shared => "shared",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Nothing => "None",
            Self::Each => "Each",
            Self::Shared => "Shared",
        }
    }
}

impl Gauge {
    pub fn new(module: Module, look: Look, (reading, history): (&Reading, &History)) -> Self {
        let Look {
            parts,
            toggles,
            bars,
        } = look;
        let text = match module.unit {
            _ if !parts.has(Part::Value) => Text::Nothing,
            Unit::Percent => Text::Value(module.text(reading)),
            Unit::Rate => rates(reading.levels, toggles),
        };
        Self {
            module,
            label: parts.has(Part::Label),
            text,
            bar: parts.has(Part::Bar).then_some(bars),
            level: module.percent(reading).map(steps),
            corners: bars.corners,
            chart: parts.has(Part::Chart).then(|| columns(module, history)),
        }
    }

    /// Its name, and its value where it shows one.
    pub fn describe(&self) -> String {
        let label = self.module.label;
        match &self.text {
            Text::Nothing => label.to_owned(),
            Text::Value(value) => format!("{label} {value}"),
            Text::Rates {
                rows: [up, down], ..
            } => format!("{label} ↑ {up}  ↓ {down}"),
        }
    }

    pub(crate) fn text_width(&self) -> f32 {
        match self.text {
            Text::Nothing if self.label => LABEL_WIDTH,
            Text::Nothing => 0.0,
            Text::Value(_) => self.module.width,
            Text::Rates {
                arrows, per_second, ..
            } => {
                let extra = |on: bool, width: f32| if on { width } else { 0.0 };
                self.module.width + extra(arrows, ARROW_WIDTH) + extra(per_second, PER_SECOND_WIDTH)
            }
        }
    }

    fn is_lone_bar(&self) -> bool {
        self.bar.is_some() && self.chart.is_none() && self.text_width() == 0.0
    }

    /// Whether its bar is in a box with its neighbours.
    pub(crate) fn is_boxed(&self) -> bool {
        self.is_lone_bar() && self.bar.is_some_and(|b| b.backing == Backing::Shared)
    }

    /// Where its bar and its chart start and end, side by side after the text, and its whole width.
    pub(crate) fn columns(&self) -> ([[f32; 2]; 2], f32) {
        let mut end = self.text_width();
        let mut place = |width: f32| {
            if width > 0.0 {
                let left = if end > 0.0 { end + LOOK_GAP } else { end };
                end = left + width;
            }
            [end - width, end]
        };
        let bar = place(self.bar.map_or(0.0, |bars| bars.width.points()));
        let chart = place(self.chart.map_or(0.0, |c| COLUMN_WIDTH * c.len() as f32));
        ([bar, chart], end)
    }
}

fn rates([down, up]: [Option<f32>; 2], toggles: Flags) -> Text {
    let per_second = toggles.has(PER_SECOND);
    let row = |rate: Option<f32>| {
        let mut text = rate.map_or_else(|| DASH.to_owned(), |rate| format::rate(rate.into()));
        if !per_second && text.ends_with("/s") {
            text.truncate(text.len() - 2);
        }
        text
    };
    Text::Rates {
        rows: [row(up), row(down)],
        arrows: toggles.has(ARROWS),
        per_second,
    }
}

/// The chart ends with the newest reading, at the right.
fn columns(module: Module, history: &History) -> [u8; COLUMNS] {
    let mut columns = [0; COLUMNS];
    for (column, level) in columns.iter_mut().rev().zip(history.newest(module)) {
        *column = level.map_or(0, steps);
    }
    columns
}

fn steps(percent: f32) -> u8 {
    (percent.clamp(0.0, 100.0) / 100.0 * f32::from(STEPS)).round() as u8
}

/// Where each gauge starts and how wide it is, then the width of them all. In points. They depend
/// only on which gauges there are, so the menu bar doesn't shift as values change.
pub(crate) fn layout(gauges: &[Gauge]) -> (Vec<[f32; 2]>, f32) {
    let mut end = EDGE;
    let mut spans = Vec::with_capacity(gauges.len());
    let mut before: Option<&Gauge> = None;
    for gauge in gauges {
        let gap = match before {
            None => 0.0,
            Some(before) if before.is_boxed() && gauge.is_boxed() => SHARED_GAP,
            Some(before) if before.is_lone_bar() && gauge.is_lone_bar() => LONE_BAR_GAP,
            Some(_) => GAUGE_GAP,
        };
        let was_boxed = before.is_some_and(Gauge::is_boxed);
        let inset = if was_boxed != gauge.is_boxed() {
            BOX_INSET
        } else {
            0.0
        };
        let (_, width) = gauge.columns();
        let left = end + gap + inset;
        spans.push([left, width]);
        end = left + width;
        before = Some(gauge);
    }
    if before.is_some_and(Gauge::is_boxed) {
        end += BOX_INSET;
    }
    (spans, end + EDGE)
}

/// The width of the gauges side by side, in points.
pub fn strip_width(gauges: &[Gauge]) -> f32 {
    layout(gauges).1
}

/// `[x, y, width, height]` in physical desktop pixels.
pub type ScreenRect = [i32; 4];

/// A click on the gauges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// The gauge's own part of the screen, or all of them when `module` is `None`.
    pub anchor: ScreenRect,
    pub module: Option<Module>,
}

impl Click {
    /// On no gauge in particular.
    pub fn on_all(bounds: ScreenRect) -> Self {
        Self {
            anchor: bounds,
            module: None,
        }
    }

    /// Which of `gauges`, drawn in the middle of `bounds`, was clicked at `x`. A click between
    /// two goes to the nearer one.
    pub fn at(x: i32, bounds: ScreenRect, (gauges, scale): (&[Gauge], f32)) -> Self {
        let (spans, total) = layout(gauges);
        let [left, top, width, height] = bounds;
        let origin = left as f32 + (width as f32 - total * scale) / 2.0;
        let at = (x as f32 - origin) / scale;
        let distance = |[left, width]: [f32; 2]| (left - at).max(at - left - width).max(0.0);
        let nearest = gauges
            .iter()
            .zip(spans)
            .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)));
        let Some((gauge, [start, width])) = nearest else {
            return Self::on_all(bounds);
        };
        let x = (origin + start * scale).round() as i32;
        Self {
            anchor: [x, top, (width * scale).round() as i32, height],
            module: Some(gauge.module),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(parts: &[Part], bars: Bars) -> Look {
        Look {
            parts: parts.iter().copied().collect(),
            toggles: Flags::default(),
            bars,
        }
    }

    fn gauge(module: Module, parts: &[Part]) -> Gauge {
        let look = look(parts, Bars::default());
        Gauge::new(module, look, (&Reading::default(), &History::new(1)))
    }

    #[test]
    fn a_click_finds_its_gauge() {
        let gauges = [
            gauge(Module::CPU, &[Part::Label, Part::Value, Part::Bar]),
            gauge(Module::MEMORY, &[Part::Label, Part::Value]),
        ];
        // Points: the CPU from 1 to 34, memory from 41 to 66, 67 in all. Drawn at 2x, 33 px in.
        let bounds = [1000, 0, 200, 48];
        let click = |x| Click::at(x, bounds, (&gauges, 2.0));
        assert_eq!(click(1050).module, Some(Module::CPU));
        assert_eq!(click(1050).anchor, [1035, 0, 66, 48]);
        assert_eq!(click(1150).anchor, [1115, 0, 50, 48]);
        assert_eq!(click(1105).module, Some(Module::CPU));
        assert_eq!(click(1115).module, Some(Module::MEMORY));
        assert_eq!(click(1000).module, Some(Module::CPU));
        assert_eq!(click(1199).module, Some(Module::MEMORY));
    }

    #[test]
    fn a_click_without_gauges_has_no_module() {
        let click = Click::at(5, [0, 0, 10, 10], (&[], 1.0));
        assert_eq!((click.module, click.anchor), (None, [0, 0, 10, 10]));
    }

    #[test]
    fn only_the_chosen_parts_take_room() {
        let width = |parts: &[Part]| gauge(Module::CPU, parts).columns().1;
        assert_eq!(width(&[Part::Bar]), 5.0);
        assert_eq!(width(&[Part::Label, Part::Bar]), LABEL_WIDTH + 8.0);
        assert_eq!(width(&[Part::Chart]), 28.0);
        assert_eq!(width(&Part::ALL), 25.0 + 3.0 + 5.0 + 3.0 + 28.0);
    }

    #[test]
    fn bars_share_a_box_without_text_between_them() {
        let bars = Bars {
            corners: Corners::Square,
            width: BarWidth::Thin,
            backing: Backing::Shared,
        };
        let gauge = |module, parts: &[Part]| {
            let data = (&Reading::default(), &History::new(1));
            Gauge::new(module, look(parts, bars), data)
        };
        let (bar, text) = (&[Part::Bar][..], &[Part::Value, Part::Bar][..]);
        let three = [Module::CPU, Module::GPU, Module::MEMORY].map(|m| gauge(m, bar));
        // Two edges, two insets, three bars and two gaps.
        assert_eq!(strip_width(&three), 2.0 + 4.0 + 9.0 + 4.0);
        let mixed = [gauge(Module::CPU, text), gauge(Module::GPU, bar)];
        let (spans, width) = layout(&mixed);
        assert_eq!(spans, [[1.0, 31.0], [32.0 + 7.0 + 2.0, 3.0]]);
        assert_eq!(width, 44.0 + 2.0 + 1.0);
    }

    #[test]
    fn a_change_nobody_would_see_changes_nothing() {
        let show = |percent, parts: &[Part]| {
            let look = look(parts, Bars::default());
            let reading = Reading::percent(Some(percent));
            Gauge::new(Module::CPU, look, (&reading, &History::new(1)))
        };
        assert_eq!(show(50.0, &[Part::Bar]), show(51.0, &[Part::Bar]));
        assert_ne!(show(50.0, &[Part::Bar]), show(54.0, &[Part::Bar]));
        assert_ne!(show(50.0, &[Part::Value]), show(51.0, &[Part::Value]));
    }

    #[test]
    fn a_chart_ends_with_the_newest_reading() {
        let mut history = History::new(40);
        for i in 0..20u8 {
            history.push(&Reading::percent(Some(f32::from(i) * 100.0 / 32.0)));
        }
        let columns = columns(Module::CPU, &history);
        assert_eq!((columns[0], columns[COLUMNS - 1]), (6, 19));
    }
}

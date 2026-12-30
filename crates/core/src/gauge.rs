use crate::render::{LABEL_SIZE, LONE_LABEL_SIZE};
use crate::{
    ARROWS, Bars, Color, DASH, Flags, History, LabelAt, Module, PER_SECOND, Part, Reading, Style,
    Unit, format,
};

/// The longest label that can stand beside: more upright letters can't be read at this height.
const UPRIGHT: usize = 3;

// Widths in points.
const LABEL_WIDTH: f32 = 20.0;
pub(crate) const ARROW_WIDTH: f32 = 9.0;
const PER_SECOND_WIDTH: f32 = 8.0;
pub(crate) const COLUMN_WIDTH: f32 = 2.0;
/// Between the bars of one plugin's gauges that stand close.
pub(crate) const BAR_GAP: f32 = 1.0;
/// Around the bars in a shared box.
pub(crate) const BOX_INSET: f32 = 2.0;
/// Readings in a gauge's chart.
pub(crate) const COLUMNS: usize = 14;
/// How finely bars are drawn. A change too small to see isn't worth a redraw.
pub(crate) const STEPS: u8 = 32;

/// A gauge as displayed, so two that look the same are equal.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub module: Module,
    pub(crate) label: bool,
    /// What it is labelled, drawn or not.
    pub(crate) name: String,
    /// What it says. Not drawn without `value`, but always in `describe`.
    pub(crate) text: Text,
    pub(crate) value: bool,
    pub(crate) bar: bool,
    pub(crate) pie: bool,
    pub(crate) style: Bars,
    /// In `STEPS`. `None` when unknown, and always for rates.
    pub(crate) level: Option<u8>,
    /// Column heights in `STEPS`, oldest first.
    pub(crate) chart: Option<[u8; COLUMNS]>,
    /// What the value, bar and chart are drawn in. `None` is the bar's own ink.
    pub(crate) tint: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Text {
    Value(String),
    /// Upload over download.
    Rates {
        rows: [String; 2],
        arrows: bool,
        per_second: bool,
    },
}

/// What a gauge is drawn by, besides what was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub style: Style,
    pub toggles: Flags,
    pub label: String,
}

impl Gauge {
    /// `reading` and `history` are of this gauge alone, as `Module::limit` has them.
    pub fn new(module: Module, look: Look, (reading, history): (&Reading, &History)) -> Self {
        let Look {
            style: Style { parts, color, bars },
            toggles,
            label,
        } = look;
        let text = match module.unit {
            Unit::Percent => Text::Value(module.text(reading)),
            Unit::Rate => rates(reading.levels, toggles),
        };
        Self {
            module,
            label: parts.has(Part::Label),
            name: label,
            text,
            value: parts.has(Part::Value),
            bar: parts.has(Part::Bar),
            pie: parts.has(Part::Pie),
            style: bars,
            level: module.percent(reading).map(steps),
            chart: parts.has(Part::Chart).then(|| columns(module, history)),
            tint: module.tint(color, reading),
        }
    }

    /// Whether any of it is drawn in a color of its own.
    pub fn is_colored(&self) -> bool {
        self.tint.is_some()
    }

    /// Its name and its value, for where the gauge can't be seen.
    pub fn describe(&self) -> String {
        let label = &self.name;
        match &self.text {
            Text::Value(value) => format!("{label} {value}"),
            Text::Rates {
                rows: [up, down], ..
            } => format!("{label} ↑ {up}  ↓ {down}"),
        }
    }

    /// Whether its label is drawn in a column of its own.
    pub(crate) fn is_beside(&self) -> bool {
        let fits = (1..=UPRIGHT).contains(&self.name.chars().count());
        self.label && fits && self.style.label == LabelAt::Beside
    }

    /// Whether its label is drawn with the rest of the text.
    pub(crate) fn is_above(&self) -> bool {
        self.label && !self.is_beside()
    }

    pub(crate) fn text_width(&self) -> f32 {
        match self.text {
            _ if !self.value && self.is_above() => self.widened(LABEL_WIDTH, LONE_LABEL_SIZE),
            _ if !self.value => 0.0,
            Text::Value(_) if self.is_above() => self.widened(self.module.width, LABEL_SIZE),
            Text::Value(_) => self.module.width,
            Text::Rates {
                arrows, per_second, ..
            } => {
                let extra = |on: bool, width: f32| if on { width } else { 0.0 };
                self.module.width + extra(arrows, ARROW_WIDTH) + extra(per_second, PER_SECOND_WIDTH)
            }
        }
    }

    /// `usual`, or more for a label of the user's own that needs it. The module's own stays.
    fn widened(&self, usual: f32, size: f32) -> f32 {
        if self.name == self.module.label {
            return usual;
        }
        usual.max(label_width(&self.name, size))
    }

    pub(crate) fn bars_width(&self) -> f32 {
        if !self.bar {
            return 0.0;
        }
        self.style.width.points()
    }
}

/// Close enough to the width of `text` in the gauge's font, which the layout can't ask: a label a
/// little wider shrinks to fit.
fn label_width(text: &str, size: f32) -> f32 {
    let em = |c: char| match c {
        'i' | 'j' | 'l' | 'I' | ' ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' => 0.32,
        'f' | 'r' | 't' | '-' | '(' | ')' | '[' | ']' | '/' => 0.45,
        'M' | 'W' | 'm' | '@' | '%' => 0.95,
        'A'..='Z' | 'w' => 0.72,
        c if c.is_ascii() => 0.6,
        _ => 1.0,
    };
    (text.chars().map(em).sum::<f32>() * size).ceil()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Coloring;
    use crate::layout::layout;
    use crate::{Backing, BarWidth, Click, Corners, Info, Limits, Order, strip_width};

    fn look(parts: &[Part], bars: Bars) -> Look {
        Look {
            style: Style {
                parts: parts.iter().copied().collect(),
                color: Coloring::Plain,
                bars,
            },
            toggles: Flags::default(),
            label: "CPU".into(),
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
        let width = |parts: &[Part]| gauge(Module::CPU, parts).spans().width;
        assert_eq!(width(&[Part::Bar]), 5.0);
        assert_eq!(width(&[Part::Label, Part::Bar]), LABEL_WIDTH + 8.0);
        assert_eq!(width(&[Part::Chart]), 28.0);
        assert_eq!(width(&[Part::Pie]), 16.0);
        assert_eq!(
            width(&Part::ALL),
            25.0 + 3.0 + 5.0 + 3.0 + 16.0 + 3.0 + 28.0
        );
    }

    #[test]
    fn bars_share_a_box_without_text_between_them() {
        let bars = Bars {
            corners: Corners::Square,
            width: BarWidth::Thin,
            backing: Backing::Shared,
            ..Bars::default()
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
        for parts in [&[Part::Bar][..], &[Part::Value]] {
            assert_eq!(show(50.0, parts), show(50.4, parts));
            assert_ne!(show(50.0, parts), show(51.0, parts), "the tooltip says it");
        }
    }

    #[test]
    fn the_value_is_said_also_when_it_isn_t_drawn() {
        let say = |module, parts: &[Part], reading| {
            let look = look(parts, Bars::default());
            Gauge::new(module, look, (&reading, &History::new(1))).describe()
        };
        let half = || Reading::percent(Some(50.0));
        assert_eq!(say(Module::CPU, &[Part::Bar], half()), "CPU 50%");
        assert_eq!(
            say(Module::CPU, &[Part::Value], half()),
            "CPU 50%",
            "once with it drawn"
        );
        let unknown = say(Module::CPU, &[Part::Pie], Reading::default());
        assert_eq!(unknown, format!("CPU {DASH}"));
        let rates = Reading {
            levels: [Some(2048.0), None],
            ..Reading::default()
        };
        let chart = say(Module::NETWORK, &[Part::Chart], rates);
        assert!(chart.contains('↑') && chart.contains(DASH), "{chart}");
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

    #[test]
    fn a_short_label_beside_has_a_column_and_the_parts_their_order() {
        use Part::{Bar, Chart, Label, Value};
        let beside = |label| Bars {
            label,
            order: Order::new(["value", "label"]),
            ..Bars::default()
        };
        let cpu = |parts: &[Part], at| {
            let data = (&Reading::default(), &History::new(1));
            Gauge::new(Module::CPU, look(parts, beside(at)), data)
        };
        let all = [Label, Value, Bar, Chart];
        let spans = cpu(&all, LabelAt::Beside).spans();
        let shown = [Value, Label, Bar, Chart].map(|part| spans.of(part));
        assert_eq!(
            shown,
            [[0.0, 25.0], [27.0, 34.0], [36.0, 41.0], [44.0, 72.0]]
        );
        // Above, the order of the two doesn't matter to their one block.
        assert_eq!(cpu(&all, LabelAt::Above).spans().width, 25.0 + 8.0 + 31.0);
        let bar = cpu(&[Label, Bar], LabelAt::Beside);
        assert_eq!(bar.spans().width, 7.0 + 2.0 + 5.0);
        assert!(!bar.is_boxed());
        let data = (&Reading::default(), &History::new(1));
        let long = Look {
            label: "Chip".into(),
            ..look(&[Label, Value], beside(LabelAt::Beside))
        };
        let long = Gauge::new(Module::CPU, long, data);
        assert!(!long.is_beside());
        assert_eq!(long.spans().width, 25.0);
    }

    static PLUGIN: Info = Info {
        key: "plugin.x",
        ..Info::PERCENT
    };

    #[test]
    fn the_gauges_of_one_plugin_stand_close_unless_apart() {
        let plugin = Module::new(&PLUGIN);
        let width = |limits, second: &[Part]| {
            let bars = Bars {
                limits,
                ..Bars::default()
            };
            let data = (&Reading::default(), &History::new(1));
            let first = Gauge::new(
                plugin,
                look(&[Part::Label, Part::Value, Part::Bar], bars),
                data,
            );
            strip_width(&[first, Gauge::new(plugin, look(second, bars), data)])
        };
        // Edges, the first gauge's 33, the gap and the bar.
        assert_eq!(width(Limits::Joined, &[Part::Bar]), 2.0 + 33.0 + 1.0 + 5.0);
        assert_eq!(width(Limits::Apart, &[Part::Bar]), 2.0 + 33.0 + 7.0 + 5.0);
        assert_eq!(width(Limits::Joined, &[Part::Pie]), 2.0 + 33.0 + 2.0 + 16.0);
        assert_eq!(
            width(Limits::Joined, &[Part::Value]),
            2.0 + 33.0 + 3.0 + 25.0
        );
    }
}

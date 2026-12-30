//! Where gauges and their parts are, in points. All of it depends only on which gauges there are
//! and how they look, never on what was read, so the menu bar doesn't shift as values change.

use crate::gauge::{BAR_GAP, BOX_INSET, COLUMN_WIDTH, COLUMNS, Gauge};
use crate::{Backing, LabelAt, Limits, Module, Part};

const LOOK_GAP: f32 = 3.0;
/// Around a label that stands beside, which belongs to what is next to it.
const SIDE_GAP: f32 = 2.0;
/// Of a label's column of upright letters.
const SIDE_WIDTH: f32 = 7.0;
pub(crate) const PIE_WIDTH: f32 = 16.0;
/// Between the pies of one plugin's gauges that stand close.
const PIE_GAP: f32 = 2.0;
const GAUGE_GAP: f32 = 7.0;
/// Between bars without text, which belong together.
const LONE_BAR_GAP: f32 = 3.0;
const SHARED_GAP: f32 = 2.0;
pub(crate) const EDGE: f32 = 1.0;

/// Where each part of one gauge starts and ends, from its left, and its whole width. The value's
/// place is that of all the text: with a label above it, both are there.
pub(crate) struct Spans {
    parts: [[f32; 2]; Part::ALL.len()],
    pub width: f32,
}

impl Spans {
    pub fn of(&self, part: Part) -> [f32; 2] {
        self.parts[usize::from(part)]
    }
}

impl Gauge {
    pub(crate) fn spans(&self) -> Spans {
        let mut parts = [[0.0; 2]; Part::ALL.len()];
        let mut end = 0.0;
        let mut beside_last = false;
        // Without a column of its own the label is in the value's block, also for one too long to
        // stand beside.
        let order = if self.is_beside() {
            self.style.order.parts().to_vec()
        } else {
            let parts = self.style.order.shown(LabelAt::Above).into_iter();
            let text = |p| if p == Part::Label { Part::Value } else { p };
            let mut parts: Vec<Part> = parts.map(text).collect();
            parts.dedup();
            parts
        };
        for part in order {
            let width = self.part_width(part);
            if width > 0.0 {
                let beside = part == Part::Label;
                let gap = match end > 0.0 {
                    false => 0.0,
                    true if beside || beside_last => SIDE_GAP,
                    true => LOOK_GAP,
                };
                parts[usize::from(part)] = [end + gap, end + gap + width];
                end += gap + width;
                beside_last = beside;
            }
        }
        Spans { parts, width: end }
    }

    fn part_width(&self, part: Part) -> f32 {
        match part {
            Part::Label if self.is_beside() => SIDE_WIDTH,
            Part::Label => 0.0,
            Part::Value => self.text_width(),
            Part::Bar => self.bars_width(),
            Part::Pie => self.pies_width(),
            Part::Chart => self.chart.map_or(0.0, |_| COLUMN_WIDTH * COLUMNS as f32),
        }
    }

    fn pies_width(&self) -> f32 {
        if !self.pie {
            return 0.0;
        }
        PIE_WIDTH
    }

    fn is_lone_bar(&self) -> bool {
        let alone = !self.pie && self.chart.is_none() && !self.is_beside();
        self.bar && alone && matches!(self.text_width(), 0.0)
    }

    /// Whether its bar is in a box with its neighbours.
    pub(crate) fn is_boxed(&self) -> bool {
        self.is_lone_bar() && self.style.backing == Backing::Shared
    }
}

/// Between two neighbours. The gauges of one plugin's limits may stand closer.
fn gap(before: &Gauge, gauge: &Gauge) -> f32 {
    let joined = before.module == gauge.module && gauge.style.limits == Limits::Joined;
    if before.is_boxed() && gauge.is_boxed() {
        SHARED_GAP
    } else if joined && gauge.is_lone_bar() {
        BAR_GAP
    } else if joined && gauge.text_width() == 0.0 && !gauge.is_beside() {
        PIE_GAP
    } else if joined || before.is_lone_bar() && gauge.is_lone_bar() {
        LONE_BAR_GAP
    } else {
        GAUGE_GAP
    }
}

/// Where each gauge starts and how wide it is, then the width of them all. In points. They depend
/// only on which gauges there are, so the menu bar doesn't shift as values change.
pub(crate) fn layout(gauges: &[Gauge]) -> (Vec<[f32; 2]>, f32) {
    let mut end = EDGE;
    let mut spans = Vec::with_capacity(gauges.len());
    let mut before: Option<&Gauge> = None;
    for gauge in gauges {
        let gap = before.map_or(0.0, |before| gap(before, gauge));
        let was_boxed = before.is_some_and(Gauge::is_boxed);
        let inset = if was_boxed != gauge.is_boxed() {
            BOX_INSET
        } else {
            0.0
        };
        let width = gauge.spans().width;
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

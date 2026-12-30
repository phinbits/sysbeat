//! What a gauge looks like.

use crate::{Coloring, Flags, Part};

/// The look of a gauge: the default one of all, or the one a gauge ends up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub parts: Flags,
    pub color: Coloring,
    pub bars: Bars,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            parts: [Part::Label, Part::Value, Part::Bar].into_iter().collect(),
            color: Coloring::Plain,
            bars: Bars::default(),
        }
    }
}

/// How a gauge's parts are drawn and laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bars {
    pub width: BarWidth,
    /// This and `limits` are about neighbours, so they are the same for all gauges.
    pub backing: Backing,
    pub corners: Corners,
    pub label: LabelAt,
    pub order: Order,
    pub limits: Limits,
}

/// Whether the gauges of one plugin's limits stand close together. The keys name them in the
/// settings file, so they must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Limits {
    #[default]
    Joined,
    Apart,
}

impl Limits {
    pub const ALL: [Self; 2] = [Self::Joined, Self::Apart];

    pub fn key(self) -> &'static str {
        match self {
            Self::Joined => "joined",
            Self::Apart => "apart",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Joined => "Joined",
            Self::Apart => "Apart",
        }
    }
}

/// Where a gauge's label is. The keys name them in the settings file, so they must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelAt {
    #[default]
    Above,
    /// Upright letters in a column of their own, for a label short enough.
    Beside,
}

impl LabelAt {
    pub const ALL: [Self; 2] = [Self::Above, Self::Beside];

    pub fn key(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Beside => "beside",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Above => "Above",
            Self::Beside => "Beside",
        }
    }
}

/// The parts of every gauge from left to right. Above the value, the label and the value are one
/// block, which stands where the first of them does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order([Part; Part::ALL.len()]);

impl Default for Order {
    fn default() -> Self {
        Self(Part::ALL)
    }
}

impl Order {
    /// From the keys of parts. Unknown ones are ignored, and a missing one goes after the one it
    /// usually follows.
    pub fn new<'a>(keys: impl IntoIterator<Item = &'a str>) -> Self {
        let mut order: Vec<Part> = Vec::new();
        for key in keys {
            let part = Part::ALL.into_iter().find(|p| p.key() == key);
            order.extend(part.filter(|p| !order.contains(p)));
        }
        for (usual, part) in Part::ALL.into_iter().enumerate() {
            if !order.contains(&part) {
                // After the last of those it usually follows.
                let before = &Part::ALL[..usual];
                let after = order.iter().rposition(|p| before.contains(p));
                order.insert(after.map_or(0, |at| at + 1), part);
            }
        }
        Self::of(&order)
    }

    fn of(parts: &[Part]) -> Self {
        let mut order = Part::ALL;
        order
            .iter_mut()
            .zip(parts)
            .for_each(|(to, from)| *to = *from);
        Self(order)
    }

    pub fn parts(self) -> [Part; Part::ALL.len()] {
        self.0
    }

    /// The parts as they show: above the value, the label and the value are next to each other.
    pub fn shown(self, label: LabelAt) -> Vec<Part> {
        self.units(label).concat()
    }

    /// What moves as one.
    fn units(self, label: LabelAt) -> Vec<Vec<Part>> {
        let in_block = |p: &Part| label == LabelAt::Above && matches!(p, Part::Label | Part::Value);
        let mut units: Vec<Vec<Part>> = Vec::new();
        for part in self.0 {
            let block = units.iter_mut().find(|unit| unit.iter().any(in_block));
            match block.filter(|_| in_block(&part)) {
                Some(unit) => unit.push(part),
                None => units.push(vec![part]),
            }
        }
        units
    }

    /// With the part at `from` of those `shown` moved to where the one at `to` is.
    pub fn moved(self, from: usize, to: usize, label: LabelAt) -> Self {
        let mut units = self.units(label);
        let unit_of = |at: usize| {
            let part = self.shown(label).get(at).copied()?;
            units.iter().position(|unit| unit.contains(&part))
        };
        let (Some(start), Some(mut end)) = (unit_of(from), unit_of(to)) else {
            return self;
        };
        // A step inside the block takes all of it past its neighbour.
        if start == end && from < to {
            end = (end + 1).min(units.len() - 1);
        } else if start == end && to < from {
            end = end.saturating_sub(1);
        }
        let unit = units.remove(start);
        units.insert(end, unit);
        Self::of(&units.concat())
    }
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

    pub(crate) fn points(self) -> f32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_order_tolerates_what_is_unknown_or_missing() {
        use Part::{Bar, Chart, Label, Pie, Value};
        let order = |keys: &[&str]| Order::new(keys.iter().copied()).parts();
        assert_eq!(order(&[]), Part::ALL);
        assert_eq!(
            order(&["gone", "chart", "chart"]),
            [Label, Value, Bar, Pie, Chart]
        );
        let without_pie = ["value", "label", "bar", "chart"];
        assert_eq!(order(&without_pie), [Value, Label, Bar, Pie, Chart]);
        assert_eq!(order(&["chart", "bar"]), [Label, Value, Chart, Bar, Pie]);
    }

    #[test]
    fn a_row_moves_and_above_the_value_the_label_goes_along() {
        use Part::{Bar, Chart, Label, Pie, Value};
        let order = Order::default();
        assert_eq!(order.shown(LabelAt::Above), Part::ALL);
        let moved = |from, to| order.moved(from, to, LabelAt::Above).parts();
        let bar_first = [Bar, Label, Value, Pie, Chart];
        assert_eq!(moved(0, 2), bar_first, "the label takes the value along");
        assert_eq!(moved(0, 1), bar_first, "also one step down");
        assert_eq!(moved(1, 2), bar_first);
        assert_eq!(moved(2, 1), bar_first, "nothing lands between them");
        let beside = order.moved(1, 0, LabelAt::Beside);
        assert_eq!(beside.parts(), [Value, Label, Bar, Pie, Chart]);
        let apart = Order::new(["label", "bar", "value"]);
        assert_eq!(apart.shown(LabelAt::Above), [Label, Value, Bar, Pie, Chart]);
        assert_eq!(order.moved(9, 0, LabelAt::Above), order);
    }
}

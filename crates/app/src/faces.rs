//! The gauges of a module: one, or one for each bar a plugin reports.

use std::borrow::Cow;
use std::ops::RangeInclusive;
use std::time::Duration;

use sysbeat_core::{
    AlertAt, History, Label, Module, Own, Part, Parts, Reading, Style, shows_something,
};

use crate::monitor::Data;
use crate::settings::{Choice, Settings};

/// A day, the longest a command waits.
pub const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

/// What the user chose for one gauge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// Whether it is shown.
    pub gauge: bool,
    /// Its label, if not the usual one.
    pub label: Label,
    pub own: Own,
    /// The percentages to alert at.
    pub alerts: AlertAt,
}

impl Face {
    pub fn new(gauge: bool) -> Self {
        Self {
            gauge,
            label: Label::default(),
            own: Own::default(),
            alerts: AlertAt::default(),
        }
    }
}

/// Whose look a settings page changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Default,
    /// The gauge of a module, or of one of its bars.
    Gauge(Module, usize),
}

impl Choice {
    /// The module's gauges, in their order.
    pub fn slots(&self) -> impl Iterator<Item = usize> + use<> {
        let count = self.module.bars.len().max(1);
        let order = self.order.into_iter().map(usize::from);
        order.take(count)
    }

    /// Those that show while the module is on.
    pub fn shown(&self) -> impl Iterator<Item = usize> {
        self.slots().filter(|slot| self.faces[*slot].gauge)
    }

    pub fn has_gauge(&self) -> bool {
        self.enabled && self.shown().next().is_some()
    }

    /// The one that stands for the plugin while none of its bars is known.
    fn first(&self) -> usize {
        let first = self.shown().next().or_else(|| self.slots().next());
        first.unwrap_or(0)
    }

    pub fn style(&self, default: Style, slot: usize) -> Style {
        let own = self.faces[slot].own;
        own.over(default.inherited(self.module, slot))
    }

    pub fn label(&self, slot: usize) -> String {
        let usual = self.module.usual_label(slot);
        self.faces[slot].label.or(usual)
    }

    pub fn reading<'a>(&self, reading: &'a Reading, slot: usize) -> Cow<'a, Reading> {
        self.module.limit(reading, (slot, slot == self.first()))
    }

    /// A copy for one of several gauges, so only for what draws it.
    pub fn history<'a>(&self, history: &'a History, slot: usize) -> Cow<'a, History> {
        if self.module.bars.is_empty() {
            return Cow::Borrowed(history);
        }
        Cow::Owned(history.limit((slot, slot == self.first())))
    }

    /// What is known of the module, as the gauge of `slot` has it.
    pub fn data<'a>(&self, data: &'a Data, slot: usize) -> Cow<'a, Data> {
        if self.module.bars.is_empty() {
            return Cow::Borrowed(data);
        }
        Cow::Owned(Data {
            reading: self.reading(&data.reading, slot).into_owned(),
            history: self.history(&data.history, slot).into_owned(),
            details: data.details.clone(),
        })
    }

    /// The gauge that the overview and the panel go by: the first shown one that is known, or else
    /// the first known one.
    pub fn lead(&self, reading: &Reading) -> usize {
        let known = |slot: &usize| reading.bars.get(*slot).copied().flatten().is_some();
        let lead = self.shown().find(known);
        let lead = lead.or_else(|| self.slots().find(known));
        lead.unwrap_or_else(|| self.first())
    }

    pub fn move_limit(&mut self, from: usize, to: usize) {
        let mut order: Vec<u8> = self.order.to_vec();
        let count = self.module.bars.len();
        if from < count && to < count {
            let slot = order.remove(from);
            order.insert(to, slot);
            self.order.copy_from_slice(&order);
        }
    }

    /// The least and the most time there can be between two runs of the command, the most being a
    /// day.
    pub fn every_range(&self) -> Option<RangeInclusive<Duration>> {
        let usual = self.module.every?;
        let shortest = Some(self.module.shortest).filter(|s| !s.is_zero());
        Some(shortest.unwrap_or(usual).min(usual)..=LONGEST.max(usual))
    }

    /// Those offered: the shortest where the usual is longer, the usual and some times that.
    pub fn intervals(&self) -> Vec<Duration> {
        let (Some(usual), Some(range)) = (self.module.every, self.every_range()) else {
            return Vec::new();
        };
        let shortest = *range.start();
        let all = if shortest < usual {
            [shortest, usual, usual * 2, usual * 4]
        } else {
            [usual, usual * 2, usual * 4, usual * 8]
        };
        all.into_iter()
            .filter(|every| range.contains(every))
            .collect()
    }
}

impl Settings {
    /// What a gauge, or the default, looks like.
    pub fn style_of(&self, target: Target) -> Style {
        match target {
            Target::Default => self.style,
            Target::Gauge(module, slot) => self.choice(module).style(self.style, slot),
        }
    }

    /// Changes a look. A gauge keeps of its own only what then differs from what it would follow.
    pub fn restyle(&mut self, target: Target, change: impl FnOnce(&mut Style)) {
        let before = self.style_of(target);
        let mut after = before;
        change(&mut after);
        let Target::Gauge(module, slot) = target else {
            self.style = after;
            return;
        };
        let inherited = self.style.inherited(module, slot);
        self.set(module, |choice| {
            keep_changes(
                &mut choice.faces[slot].own,
                (module, inherited),
                (before, after),
            );
        });
    }

    /// Whether turning `part` on or off leaves something besides a label.
    pub fn can_change(&self, target: Target, part: Part) -> bool {
        let mut parts = self.style_of(target).parts;
        parts.set(part, !parts.has(part));
        if let Target::Gauge(module, _) = target {
            let others = Part::ALL.into_iter().filter(|p| !module.parts.contains(p));
            others.for_each(|p| parts.set(p, false));
        }
        shows_something(parts)
    }
}

fn keep_changes(
    own: &mut Own,
    (module, inherited): (Module, Style),
    (before, after): (Style, Style),
) {
    let parts = |style: Style| Parts {
        on: style.parts,
        order: style.bars.order,
    };
    if parts(after) != parts(before) {
        let changed = !parts(after).same(parts(inherited), module);
        own.parts = changed.then(|| parts(after));
    }
    if after.color != before.color {
        own.color = (after.color != inherited.color).then_some(after.color);
    }
    if after.bars.label != before.bars.label {
        own.label = (after.bars.label != inherited.bars.label).then_some(after.bars.label);
    }
    if after.bars.width != before.bars.width {
        own.width = (after.bars.width != inherited.bars.width).then_some(after.bars.width);
    }
    if after.bars.corners != before.bars.corners {
        own.corners = (after.bars.corners != inherited.bars.corners).then_some(after.bars.corners);
    }
}

#[cfg(test)]
mod tests;

//! What the old values meant, and the same in the new ones.

use sysbeat_core::{Coloring, Flags, Label, Module, Parts, Style, Unit, without_text};

use crate::faces::Face;
use crate::saved::choice::{BARS, COLOR, GAUGE, LABEL, LIMIT, PARTS, is_of_bar, key, parts};
use crate::saved::{Values, get};
use crate::settings::{Choice, Settings};

/// The keys a module had its gauge under.
pub fn legacy_keys(module: Module) -> impl Iterator<Item = String> {
    [GAUGE, PARTS, LIMIT, COLOR, LABEL]
        .into_iter()
        .map(move |name| key(module, name))
}

/// Where the default parts and color come from.
#[derive(Clone, Copy)]
pub enum Defaults {
    /// Those most of the app's own modules have.
    Derive,
    Of(Style),
    Keep,
}

/// Whether the file already has values of a module's gauges of their own.
pub fn has_limits(values: &Values, module: Module) -> bool {
    values.keys().any(|name| is_of_bar(module, name))
}

/// One module's gauge as the old file had it. `None` is what it didn't say, or nothing usable.
#[derive(Clone, Copy)]
pub struct Old {
    module: Module,
    parts: Option<Flags>,
    color: Option<Coloring>,
    label: Option<Label>,
    alert: Option<Option<u8>>,
    gauge: Option<bool>,
}

/// Settings from old values, with `targets` of `modules` converted. Old values of a module whose
/// gauges have their own already only fill what those leave unset.
pub fn converted(
    values: &Values,
    (modules, targets): (&[Module], &[Module]),
    defaults: Defaults,
) -> Settings {
    let mut settings = Settings::new(modules).with(values);
    let read = |m: &Module| (Old::read(*m, values), !has_limits(values, *m));
    apply(&mut settings, targets.iter().map(read).collect(), defaults);
    let mut set = values.clone();
    set.retain(|name, _| {
        targets
            .iter()
            .any(|m| has_limits(values, *m) && (*name == key(*m, BARS) || is_of_bar(*m, name)))
    });
    settings.with(&set)
}

/// Puts the old gauges into `settings`. A `true` one replaces the module's gauges, another only
/// changes what it says.
pub fn apply(settings: &mut Settings, olds: Vec<(Old, bool)>, defaults: Defaults) {
    match defaults {
        Defaults::Derive => derive(settings, &olds),
        Defaults::Of(style) => {
            (settings.style.parts, settings.style.color) = (style.parts, style.color);
        }
        Defaults::Keep => {}
    }
    let style = settings.style;
    for (old, whole) in olds {
        settings.set(old.module, |choice| {
            if whole {
                old.complete().replace(choice, style);
            } else {
                old.fill_in(choice, style);
            }
        });
    }
}

fn derive(settings: &mut Settings, olds: &[(Old, bool)]) {
    let built_in: Vec<Old> = olds
        .iter()
        .map(|(old, _)| old.complete())
        .filter(|o| o.module.command.is_none() && o.module.unit == Unit::Percent)
        .filter(|o| settings.choice(o.module).enabled)
        .collect();
    let usual = Style::default();
    let parts = most(built_in.iter().filter_map(|o| o.parts), usual.parts);
    let color = most(built_in.iter().filter_map(rising), usual.color);
    settings.style.parts = parts.unwrap_or(usual.parts);
    settings.style.color = color.unwrap_or(usual.color);
}

/// The one there is most of. Of equally many, `usual`, or else the first.
fn most<T: Copy + PartialEq>(all: impl Iterator<Item = T>, usual: T) -> Option<T> {
    let all: Vec<T> = all.collect();
    let count = |one: T| all.iter().filter(|other| **other == one).count();
    let top = all.iter().map(|one| count(*one)).max()?;
    let mut best = all.iter().copied().filter(|one| count(*one) == top);
    let first = best.clone().next();
    best.find(|one| *one == usual).or(first)
}

/// The color as a default one would say it, whose levels go up.
fn rising(old: &Old) -> Option<Coloring> {
    let color = old.color?;
    Some(if old.module.falls() {
        color.mirrored()
    } else {
        color
    })
}

/// The alert limit saved as `saved`, if the module offers it. The old app had no others.
fn offered(module: Module, saved: u64) -> Option<u8> {
    let limits = module.alert.as_ref().map_or(&[][..], |alert| alert.limits);
    limits.iter().copied().find(|l| u64::from(*l) == saved)
}

impl Old {
    pub fn read(module: Module, values: &Values) -> Self {
        let name = |name| key(module, name);
        let saved = values.get(&name(PARTS)).and_then(|v| parts(module, v));
        let alert = get::<u64>(values, &name(LIMIT)).and_then(|saved| match saved {
            0 => Some(None),
            saved => offered(module, saved).map(Some),
        });
        Self {
            module,
            parts: saved.map(|parts| parts.on),
            color: values.get(&name(COLOR)).and_then(sysbeat_plugins::colors),
            label: get::<String>(values, &name(LABEL)).map(|l| Label::new(&l)),
            alert,
            gauge: get(values, &name(GAUGE)),
        }
    }

    /// What this one says, and `base` in the rest.
    pub fn over(self, base: Self) -> Self {
        Self {
            module: self.module,
            parts: self.parts.or(base.parts),
            color: self.color.or(base.color),
            label: self.label.or(base.label),
            alert: self.alert.or(base.alert),
            gauge: self.gauge.or(base.gauge),
        }
    }

    /// With what the old app showed for all it didn't save. A plugin's parts aren't among that:
    /// without saved ones its gauges follow the default.
    fn complete(self) -> Self {
        let module = self.module;
        let default = || module.default_parts.iter().copied().collect();
        Self {
            module,
            parts: self
                .parts
                .or_else(|| module.command.is_none().then(default)),
            color: self.color.or(Some(module.colors)),
            label: self.label.or(Some(Label::default())),
            alert: self.alert.or(Some(None)),
            gauge: self.gauge.or(Some(true)),
        }
    }

    /// The first chosen bar gets the module's text and label. The others stand beside it without.
    fn replace(self, choice: &mut Choice, style: Style) {
        let chosen = self.chosen(choice);
        let count = self.module.bars.len().max(1);
        for (slot, old) in choice.faces.iter_mut().take(count).enumerate() {
            let is_chosen = chosen.contains(&slot);
            let mut face = Face::new(is_chosen && self.gauge != Some(false));
            if is_chosen {
                let first = chosen.first() == Some(&slot);
                self.fill(&mut face, (slot, first), style);
            }
            *old = face;
        }
    }

    fn fill_in(self, choice: &mut Choice, style: Style) {
        let chosen = self.chosen(choice);
        for (at, slot) in chosen.into_iter().enumerate() {
            let face = &mut choice.faces[slot];
            face.gauge = self.gauge.unwrap_or(face.gauge);
            self.fill(face, (slot, at == 0), style);
        }
    }

    fn chosen(&self, choice: &Choice) -> Vec<usize> {
        if self.module.bars.is_empty() {
            vec![0]
        } else {
            choice.shown().collect()
        }
    }

    fn fill(&self, face: &mut Face, (slot, first): (usize, bool), style: Style) {
        let module = self.module;
        let inherited = style.inherited(module, slot);
        if let Some(on) = self.parts {
            let parts = |on| Parts {
                on,
                order: style.bars.order,
            };
            let wanted = parts(if first { on } else { without_text(on) });
            face.own.parts = (!wanted.same(parts(inherited.parts), module)).then_some(wanted);
        }
        if let Some(color) = self.color {
            let differs = module.seen(color) != module.seen(inherited.color);
            face.own.color = differs.then_some(color);
        }
        face.alerts = self
            .alert
            .map_or(face.alerts, |level| level.into_iter().collect());
        if let (true, Some(label)) = (first, self.label) {
            face.label = label;
            // The gauge was labelled after the plugin, whichever bar comes first now.
            if label == Label::default() && module.usual_label(slot) != module.label {
                face.label = Label::new(module.label);
            }
        }
    }
}

//! The popup's page of the default style of all gauges. Every change applies and saves at once.

use rune::{El, col};
use sysbeat_core::{Backing, Limits, Part, Preset, Style};
use sysbeat_plugins::StyleValues;

use crate::chips::{Chip, chip_rows, wrapped_chips};
use crate::controls::{Choices, ROW, choice_row};
use crate::faces::Target;
use crate::popup::{Paint, Popup};
use crate::settings_page::{HINT, hint, notes};
use crate::{color_row, style_rows};

/// The page in a word.
pub fn summary(popup: &Popup) -> String {
    let style = popup.edited().style;
    let fitting = looks(popup).into_iter().filter(|(_, look)| look.is(&style));
    // A shared one can fit beside a preset, and then says more, unless an untouched style has it too.
    let says_less = |look: &Look| match look {
        Look::Preset(_) => true,
        Look::Shared(values) => values.are_in(&Style::default()),
    };
    let look = fitting.min_by_key(|(_, look)| says_less(look));
    look.map_or_else(|| "Custom".to_owned(), |(name, _)| name)
}

/// A ready-made style: the app's own, or one that a plugin shares.
#[derive(Clone, Copy)]
enum Look {
    Preset(Preset),
    Shared(StyleValues),
}

impl Look {
    /// Copies what it sets. Nothing leads back to where it is from.
    fn apply(&self, style: &mut Style) {
        match self {
            Self::Preset(preset) => preset.apply(style),
            Self::Shared(values) => values.apply(style),
        }
    }

    fn is(&self, style: &Style) -> bool {
        match self {
            Self::Preset(preset) => Preset::of(style) == Some(*preset),
            Self::Shared(values) => values.are_in(style),
        }
    }
}

/// All of them by their names, of which the later one of two that are the same gets a number.
fn looks(popup: &Popup) -> Vec<(String, Look)> {
    let own = Preset::ALL.map(|preset| (preset.name(), Look::Preset(preset)));
    let shared = popup.plugins.iter().flat_map(|plugin| &plugin.styles);
    let shared = shared.map(|style| (style.name.as_str(), Look::Shared(style.values)));
    let mut looks: Vec<(String, Look)> = Vec::new();
    for (name, look) in own.into_iter().chain(shared) {
        let is_free = |name: &String| {
            let name = name.to_lowercase();
            looks.iter().all(|(taken, _)| taken.to_lowercase() != name)
        };
        let numbered = (2..).map(|number| format!("{name} {number}"));
        let mut names = [name.to_owned()].into_iter().chain(numbered);
        let name = names.find(is_free).unwrap_or_default();
        looks.push((name, look));
    }
    looks
}

pub fn height(popup: &Popup) -> f32 {
    let style = popup.edited().style;
    let looks = looks(popup);
    let looks = chip_rows(looks.iter().map(|(name, _)| name.as_str()));
    // Label, width, corners, box and limits.
    let rows = looks.len() + 5 + Part::ALL.len();
    ROW * rows as f32 + color_row::height(style.color) + 2.0 * HINT
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let settings = popup.edited();
    let style = settings.style;
    let bars = style.bars;
    let target = Target::Default;
    let backing = Choices {
        label: "Box",
        options: Backing::ALL.map(|b| (b.name().to_owned(), b)).to_vec(),
        selected: bars.backing,
    };
    let limits = Choices {
        label: "Limits",
        options: Limits::ALL.map(|l| (l.name().to_owned(), l)).to_vec(),
        selected: bars.limits,
    };
    col()
        .key("default-style")
        .w_full()
        .children(look_rows(popup, &style, paint))
        .child(hint("Parts, from left to right", paint))
        .children(style_rows::part_rows(popup, (&settings, target), paint))
        .child(style_rows::label_row(target, (bars.label, false), paint))
        .children(color_row::rows(popup, target, (style.color, false), paint))
        .child(style_rows::width_row(target, (bars.width, false), paint))
        .child(style_rows::corners_row(
            target,
            (bars.corners, false),
            paint,
        ))
        .child(hint("Between gauges", paint))
        .child(choice_row(backing, paint, move |popup, backing| {
            popup.restyle(target, |style| style.bars.backing = backing);
        }))
        .child(choice_row(limits, paint, move |popup, limits| {
            popup.restyle(target, |style| style.bars.limits = limits);
        }))
        .children(notes([&popup.save_error], paint))
}

/// Ready-made styles, of which those that the current one is are on.
fn look_rows(popup: &Popup, current: &Style, paint: Paint) -> Vec<El> {
    let chips = looks(popup).into_iter().map(|(label, look)| Chip {
        label,
        on: look.is(current),
        press: Box::new(move |popup| {
            popup.restyle(Target::Default, |style| look.apply(style));
        }),
    });
    wrapped_chips("Look", chips.collect(), paint)
}

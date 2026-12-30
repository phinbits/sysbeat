//! The popup's page of the default style of all gauges. Every change applies and saves at once.

use rune::{El, col};
use sysbeat_core::{Backing, Limits, Part, Preset};

use crate::chips::{Chip, chip_row};
use crate::controls::{Choices, ROW, choice_row};
use crate::faces::Target;
use crate::popup::{Paint, Popup};
use crate::settings::Settings;
use crate::settings_page::{HINT, hint, notes};
use crate::{color_row, style_rows};

/// The page in a word.
pub fn summary(settings: &Settings) -> String {
    let preset = Preset::of(&settings.style);
    preset.map_or("Custom", Preset::name).to_owned()
}

pub fn height(popup: &Popup) -> f32 {
    let style = popup.edited().style;
    // Look, label, width, corners, box and limits.
    let rows = 6 + Part::ALL.len();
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
        .child(looks(&settings, paint))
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

/// Ready-made styles, of which the one that is in use is on.
fn looks(settings: &Settings, paint: Paint) -> El {
    let current = Preset::of(&settings.style);
    let chips = Preset::ALL.map(|preset| Chip {
        label: preset.name().to_owned(),
        on: current == Some(preset),
        press: Box::new(move |popup| {
            popup.restyle(Target::Default, |style| preset.apply(style));
        }),
    });
    chip_row("Look", chips.into(), paint)
}

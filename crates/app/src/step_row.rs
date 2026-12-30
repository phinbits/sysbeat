//! The second row of "By level": from where each color is.

use rune::tok::{radius, type_};
use rune::{El, row, spacer, text};
use sysbeat_core::{Color, Coloring, Levels};

use crate::color_row::falls;
use crate::controls::{ROW, segment};
use crate::faces::Target;
use crate::popup::{Paint, Popup};
use crate::typed::{self, Field};

/// Two steps have a field for each of their numbers. Another number of them, which only a file or
/// a plugin brings, is spelled out.
pub fn steps(popup: &Popup, (target, levels): (Target, Levels), paint: Paint) -> El {
    if levels.steps().len() == 2 {
        return typed_steps(popup, (target, levels), paint);
    }
    spelled_steps(falls(target), levels, paint)
}

fn preposition(below: bool) -> &'static str {
    if below { "at" } else { "from" }
}

/// The steps in the order they are reached, each with its place from the lowest, where it is and the
/// name of its color.
fn reached(levels: Levels, below: bool) -> impl Iterator<Item = (usize, u8, String)> {
    let mut steps: Vec<_> = levels.steps().iter().copied().enumerate().collect();
    if below {
        steps.reverse();
    }
    let steps = steps.into_iter().enumerate();
    steps.map(|(i, (place, (at, color)))| {
        let name = match color {
            // Only the first starts the line.
            Color::Named(swatch) if i == 0 => swatch.name().to_owned(),
            own => own.spelled(),
        };
        (place, at, name)
    })
}

fn typed_steps(popup: &Popup, (target, levels): (Target, Levels), paint: Paint) -> El {
    let below = falls(target);
    let preposition = preposition(below);
    let line = |text: String| {
        rune::text(text)
            .font(type_::LABEL)
            .color(paint.theme.text_secondary)
    };
    let mut row = row().w_full().h(ROW).center_y().child(spacer());
    for (i, (step, at, name)) in reached(levels, below).enumerate() {
        let before = if i == 0 { "" } else { "%, " };
        let field = Field::Step(target, step);
        let number = segment(at.to_string(), false, paint)
            .key(format!("step-{step}"))
            .role("button")
            .label(format!("{name} {preposition} {at}%, change"))
            .min_w(24.0)
            .fill(paint.theme.control_track)
            .on_press(move |popup: &mut Popup| popup.type_into(field, Some(at.into())));
        let said = if i == 0 {
            "First level, in percent"
        } else {
            "Second level, in percent"
        };
        row = row
            .child(line(format!("{before}{name} {preposition} ")))
            .child(typed::or_field(popup, (field, said, "%"), paint, number));
    }
    row.child(line(" %".to_owned()))
}

/// Puts a step where it was typed, or as near as the other one lets it.
pub fn set_step(popup: &mut Popup, (target, step): (Target, usize), typed: u64) {
    popup.restyle(target, |style| {
        let Coloring::Levels(levels) = style.color else {
            return;
        };
        let mut steps = levels.steps().to_vec();
        let above = |other: &(u8, _)| u64::from(other.0) + 1;
        let under = |other: &(u8, _)| u64::from(other.0).saturating_sub(1);
        let min = step
            .checked_sub(1)
            .and_then(|i| steps.get(i))
            .map_or(0, above);
        let max = steps.get(step + 1).map_or(100, under);
        let Some(own) = steps.get_mut(step) else {
            return;
        };
        own.0 = typed.clamp(min, max) as u8;
        style.color = Levels::new(&steps).map_or(style.color, Coloring::Levels);
    });
}

fn spelled_steps(below: bool, levels: Levels, paint: Paint) -> El {
    let preposition = preposition(below);
    let steps = reached(levels, below).map(|(_, at, name)| format!("{name} {preposition} {at}%"));
    let line = text(steps.collect::<Vec<_>>().join(", "))
        .font(type_::LABEL)
        .color(paint.theme.text_secondary);
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .radius(radius::SM)
        .child(spacer())
        .child(line.truncate().shrink())
}

//! The color of a look, on the style pages.

use rune::tok::{radius, space, type_};
use rune::{Color, El, el, row, spacer, text};
use sysbeat_core::{Coloring, Levels, Module, Part, Swatch, Unit};

use crate::controls::{Choices, ROW, marked_choice_row};
use crate::faces::Target;
use crate::popup::{Paint, Popup};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Plain,
    One,
    Levels,
}

fn mode(coloring: Coloring) -> Mode {
    match coloring {
        Coloring::Plain => Mode::Plain,
        Coloring::One(_) => Mode::One,
        Coloring::Levels(_) => Mode::Levels,
    }
}

/// With a color there is a second row: which one, or from what level.
pub fn height(color: Coloring) -> f32 {
    let rows = if color == Coloring::Plain { 1.0 } else { 2.0 };
    rows * ROW
}

/// The module of the gauge whose look it is, if it is one's.
fn module(target: Target) -> Option<Module> {
    match target {
        Target::Default => None,
        Target::Gauge(module, _) => Some(module),
    }
}

fn falls(target: Target) -> bool {
    module(target).is_some_and(Module::falls)
}

pub fn rows(target: Target, (color, changed): (Coloring, bool), paint: Paint) -> Vec<El> {
    let second = match color {
        Coloring::Plain => None,
        Coloring::One(color) => Some(swatches(target, color, paint)),
        Coloring::Levels(levels) => Some(steps(falls(target), levels, paint)),
    };
    [mode_row(target, (color, changed), paint)]
        .into_iter()
        .chain(second)
        .collect()
}

fn mode_row(target: Target, (color, changed): (Coloring, bool), paint: Paint) -> El {
    let mut options = vec![
        ("None".to_owned(), Mode::Plain),
        ("One".to_owned(), Mode::One),
    ];
    // Only a percentage has levels.
    let leveled = |m: Module| m.unit == Unit::Percent && m.parts.contains(&Part::Bar);
    if module(target).is_none_or(leveled) {
        options.push(("By level".to_owned(), Mode::Levels));
    }
    let colors = Choices {
        label: "Color",
        options,
        selected: mode(color),
    };
    marked_choice_row(colors, changed, paint, move |popup, mode| {
        popup.restyle(target, |style| {
            style.color = switched(style.color, mode, target)
        });
    })
}

/// What another mode starts as: the module's own suggestion, where it has one of that kind.
fn switched(now: Coloring, to: Mode, target: Target) -> Coloring {
    if mode(now) == to {
        return now;
    }
    let suggested = module(target).map(|module| module.colors);
    if let Some(suggested) = suggested.filter(|color| mode(*color) == to) {
        return suggested;
    }
    let below = falls(target);
    match to {
        Mode::Plain => Coloring::Plain,
        Mode::One => Coloring::One(sysbeat_core::Color::Named(Swatch::Blue)),
        Mode::Levels => Coloring::Levels(Levels::preset(below)),
    }
}

fn swatches(target: Target, selected: sysbeat_core::Color, paint: Paint) -> El {
    let dots = Swatch::ALL.map(|swatch| {
        let color = sysbeat_core::Color::Named(swatch);
        let on = color == selected;
        let ring = if on {
            paint.theme.text
        } else {
            Color::TRANSPARENT
        };
        let dot = el().size(14.0, 14.0).radius(7.0).fill(paint.color(color));
        row()
            .key(swatch.key())
            .role("radio")
            .label(format!("Color: {}", swatch.name()))
            .checked(on)
            .focusable(true)
            .size(20.0, 20.0)
            .center()
            .radius(10.0)
            .border(1.5, ring)
            .on_press(move |popup: &mut Popup| {
                popup.restyle(target, |style| style.color = Coloring::One(color));
            })
            .child(dot.a11y_hidden())
    });
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .child(spacer())
        .child(row().gap(space::S1).children(dots))
}

/// Spelled out, as only the file and plugins can change them.
fn steps(below: bool, levels: Levels, paint: Paint) -> El {
    let preposition = if below { "at" } else { "from" };
    let mut steps: Vec<_> = levels.steps().to_vec();
    if below {
        steps.reverse();
    }
    let steps = steps.into_iter().enumerate().map(|(i, (at, color))| {
        let name = match color {
            // Only the first starts the line.
            sysbeat_core::Color::Named(swatch) if i == 0 => swatch.name().to_owned(),
            own => own.spelled(),
        };
        format!("{name} {preposition} {at}%")
    });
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

#[cfg(test)]
mod tests {
    use sysbeat_core::{Color, Info};

    use super::*;

    const TEAL: Coloring = Coloring::One(Color::Named(Swatch::Teal));
    static SUGGESTS: Info = Info {
        colors: TEAL,
        ..Info::PERCENT
    };

    #[test]
    fn another_mode_starts_with_the_suggestion_or_the_usual_colors() {
        let plugin = Target::Gauge(Module::new(&SUGGESTS), 0);
        let [cpu, battery] = [Module::CPU, Module::BATTERY].map(|m| Target::Gauge(m, 0));
        let levels = |below| Coloring::Levels(Levels::preset(below));
        let blue = Coloring::One(Color::Named(Swatch::Blue));
        let from_plain = |to, target| switched(Coloring::Plain, to, target);
        assert_eq!(from_plain(Mode::One, plugin), TEAL);
        assert_eq!(from_plain(Mode::Levels, plugin), levels(false), "no such");
        for target in [Target::Default, cpu, battery] {
            assert_eq!(from_plain(Mode::One, target), blue);
            let by_level = from_plain(Mode::Levels, target);
            assert_eq!(by_level, levels(target == battery), "{target:?}");
            assert_eq!(switched(TEAL, Mode::Plain, target), Coloring::Plain);
        }
        assert_eq!(switched(blue, Mode::One, plugin), blue, "it is one already");
    }
}

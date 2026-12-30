//! The popup's page about one module: its graph, and the details behind it.

use rune::tok::{radius, space, type_};
use rune::{El, canvas_with, col, el, row, spacer, text};
use sysbeat_core::{DASH, Line, Module};

use crate::popup::{BODY, Paint, Popup};
use crate::{chart, stats};

const GAP: f32 = 6.0;
const FACT: f32 = 18.0;
const CAPTION: f32 = 24.0;
const BARS: f32 = 34.0;
const LEVEL: f32 = 28.0;

pub fn height(popup: &Popup, module: Module) -> f32 {
    let lines = lines(popup, module);
    let gap = if lines.is_empty() { 0.0 } else { GAP };
    stats::height(module) + gap + lines.iter().map(line_height).sum::<f32>()
}

pub fn view(popup: &Popup, module: Module, paint: Paint) -> El {
    let lines = lines(popup, module);
    let gap = (!lines.is_empty()).then(|| el().h(GAP));
    col()
        .w_full()
        .child(stats::section(
            module,
            &popup.shown(module),
            stats::tinted(popup, module, paint),
        ))
        .children(gap)
        .children(lines.into_iter().map(|line| line_view(line, paint)))
}

/// Lines still being read keep their room, so nothing moves.
fn lines(popup: &Popup, module: Module) -> Vec<Line> {
    let known = popup.data(module).details.clone();
    known.unwrap_or_else(|| (module.outline)(popup.settings.choice(module).toggles))
}

fn line_height(line: &Line) -> f32 {
    match line {
        Line::Caption(_) => CAPTION,
        Line::Fact(..) => FACT,
        Line::Bars(_) => BARS,
        Line::Level { .. } => LEVEL,
    }
}

fn line_view(line: Line, paint: Paint) -> El {
    let theme = paint.theme;
    let row = row().w_full().h(line_height(&line)).gap(space::S2);
    let quiet = |s: String| text(s).font(BODY).color(theme.text_secondary);
    let plain = |s: String| text(s).font(BODY).color(theme.text);
    match line {
        Line::Caption(caption) => row
            .items_end()
            .pb(space::S1)
            .child(text(caption).font(type_::LABEL).color(theme.text)),
        Line::Fact(name, value) => row
            .center_y()
            .child(quiet(name).truncate().shrink())
            .child(spacer())
            .child(plain(value.unwrap_or_else(|| DASH.to_owned()))),
        Line::Bars(levels) => row.items_start().child(bars(levels, paint)),
        Line::Level {
            name,
            text,
            percent,
        } => {
            let heading = rune::row().w_full().h(FACT).center_y().gap(space::S2);
            let heading = heading
                .child(quiet(name).truncate().shrink())
                .child(spacer())
                .child(plain(text));
            row.child(
                col()
                    .w_full()
                    .radius(radius::SM)
                    .child(heading)
                    .child(stats::level(percent, paint)),
            )
        }
    }
}

fn bars(levels: Vec<f32>, paint: Paint) -> El {
    let label = format!("{} cores", levels.len());
    let canvas = canvas_with(move |size, _| chart::bars(&levels, size, paint));
    el().w_full()
        .h(BARS - space::S2)
        .role("img")
        .label(label)
        .child(canvas.w_full().h(BARS - space::S2))
}

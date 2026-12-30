//! A module's heading and graph, and the popup's page with all of them.

use rune::tok::{Theme, radius, space, type_};
use rune::{Color, El, canvas_with, col, el, row, spacer, text};
use sysbeat_core::{DASH, Graph, History, Module, Reading, Unit, format};

use crate::chart::{self, Series};
use crate::controls::ROW;
use crate::icons;
use crate::monitor::Data;
use crate::popup::{BODY, CONTENT_WIDTH, Paint, Popup};
use crate::settings_page::{WARNING, warning};

const HEADING: f32 = 18.0;
const CHART: f32 = 40.0;
const SECTION_GAP: f32 = 10.0;
const LEVEL: f32 = 5.0;
const GAP: f32 = 4.0;

fn modules(popup: &Popup) -> impl Iterator<Item = Module> {
    let choices = popup.settings.modules.iter();
    choices
        .filter(|c| c.enabled && c.overview)
        .map(|c| c.module)
}

pub fn page_height(popup: &Popup) -> f32 {
    let heights = modules(popup).map(|module| SECTION_GAP + height(module));
    let sum: f32 = heights.sum();
    let sections = if sum > 0.0 { sum - SECTION_GAP } else { ROW };
    let warning = popup.room_warning().map(|_| SECTION_GAP + WARNING);
    sections + warning.unwrap_or(0.0)
}

/// Every module the overview has. One with a panel opens it.
pub fn page(popup: &Popup, paint: Paint) -> El {
    let theme = paint.theme;
    let sections: Vec<El> = modules(popup)
        .map(|module| {
            let paint = tinted(popup, module, paint);
            let section = section(module, &popup.shown(module), paint);
            if !popup.settings.choice(module).panel {
                return section;
            }
            section
                .role("button")
                .focusable(true)
                .radius(radius::SM)
                .hover(theme.hover)
                .press(theme.press)
                .on_press(move |popup: &mut Popup| popup.go(popup.page_of(Some(module))))
        })
        .collect();
    if sections.is_empty() {
        let hint = "Nothing here. Turn modules on in Settings.";
        let hint = text(hint).font(BODY).color(theme.text_secondary);
        return row().w_full().h(ROW).center_y().child(hint);
    }
    let warning = popup.room_warning().map(|lines| warning(lines, paint));
    col()
        .w_full()
        .gap(SECTION_GAP)
        .children(sections)
        .children(warning)
}

/// The paint of a module's section: its gauge's color, if it has one, for its graph.
pub fn tinted(popup: &Popup, module: Module, paint: Paint) -> Paint {
    let choice = popup.settings.choice(module);
    let reading = &popup.data(module).reading;
    let slot = choice.lead(reading);
    let coloring = choice.style(popup.settings.style, slot).color;
    // The rates keep their two colors, which tell them apart.
    let tint = module
        .tint(coloring, &choice.reading(reading, slot))
        .filter(|_| module.unit == Unit::Percent);
    let accent = tint.map_or(paint.accent, |color| paint.color(color));
    Paint { accent, ..paint }
}

pub fn height(module: Module) -> f32 {
    match module.graph {
        Graph::Nothing => HEADING,
        Graph::Line | Graph::Rates => HEADING + GAP + CHART,
        Graph::Level => HEADING + GAP + LEVEL,
        Graph::LevelAndNote => HEADING + GAP + LEVEL + GAP + HEADING,
    }
}

pub fn section(module: Module, data: &Data, paint: Paint) -> El {
    let reading = &data.reading;
    let value = match module.unit {
        Unit::Rate => rates(reading.levels, paint),
        Unit::Percent => text(module.text(reading))
            .font(type_::TITLE)
            .color(paint.theme.text),
    };
    let label = [
        Some(module.name.to_owned()),
        Some(module.text(reading)),
        reading.detail.clone(),
    ];
    col()
        .key(module.key)
        .label(label.into_iter().flatten().collect::<Vec<_>>().join(", "))
        .w_full()
        .gap(GAP)
        .child(heading(module, reading, paint).child(value))
        .children(graph(module, data, paint))
}

fn graph(module: Module, data: &Data, paint: Paint) -> Vec<El> {
    let percent = module.percent(&data.reading);
    match module.graph {
        Graph::Nothing => Vec::new(),
        Graph::Line => {
            let points = chart::points(&data.history, |levels| levels[0]);
            vec![chart_box(vec![filled(points, paint.accent)], paint.theme)]
        }
        Graph::Rates => vec![rates_chart(&data.history, paint)],
        Graph::Level => vec![level(percent, paint)],
        Graph::LevelAndNote => {
            let note = data.reading.note.clone().unwrap_or_default();
            let note = row().h(HEADING).center_y().child(quiet(note, paint.theme));
            vec![level(percent, paint), note]
        }
    }
}

fn heading(module: Module, reading: &Reading, paint: Paint) -> El {
    let theme = paint.theme;
    let detail = reading.detail.clone();
    let name = row()
        .gap(space::S1)
        .center_y()
        .child(icons::of(module, paint))
        .child(text(module.name).font(type_::TITLE).color(theme.text));
    row()
        .w_full()
        .h(HEADING)
        .gap(space::S2)
        .center_y()
        .child(name)
        .children(detail.map(|detail| quiet(detail, theme).truncate().shrink()))
        .child(spacer())
}

fn quiet(s: String, theme: Theme) -> El {
    text(s).font(BODY).color(theme.text_secondary)
}

fn filled(points: chart::Points, color: Color) -> Series {
    Series {
        points,
        color,
        filled: true,
    }
}

fn chart_box(series: Vec<Series>, theme: Theme) -> El {
    let canvas = canvas_with(move |size, _| chart::shape(&series, size));
    el().w_full()
        .radius(radius::SM)
        .fill(theme.control_track)
        .child(canvas.w_full().h(CHART))
}

/// The rates, each in the colour of its line in the chart.
fn rates([down, up]: [Option<f32>; 2], paint: Paint) -> El {
    let rate = |arrow: &str, rate: Option<f32>| {
        let rate = rate.map_or_else(|| DASH.to_owned(), |rate| format::rate(rate.into()));
        text(format!("{arrow} {rate}")).font(type_::TITLE)
    };
    row()
        .gap(space::S3)
        .child(rate("↑", up).color(paint.upload))
        .child(rate("↓", down).color(paint.accent))
}

/// Both directions on one scale: the busiest moment shown.
fn rates_chart(history: &History, paint: Paint) -> El {
    let peak = history.peak();
    let points = |i: usize| chart::points(history, |levels| Some(levels[i]? / peak * 100.0));
    let up = Series {
        points: points(1),
        color: paint.upload,
        filled: false,
    };
    chart_box(vec![filled(points(0), paint.accent), up], paint.theme)
}

pub fn level(percent: Option<f32>, paint: Paint) -> El {
    let width = CONTENT_WIDTH * percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    el().w_full()
        .h(LEVEL)
        .radius(LEVEL / 2.0)
        .fill(paint.theme.control_track)
        .child(
            el().size(width, LEVEL)
                .radius(LEVEL / 2.0)
                .fill(paint.accent),
        )
}

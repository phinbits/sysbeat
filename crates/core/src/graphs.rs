//! Drawing the parts of a gauge that aren't text: bars, pies and the chart.

use crate::gauge::{BOX_INSET, COLUMN_WIDTH, Gauge, STEPS};
use crate::image::{Disk, Frame, Image, ink};
use crate::layout::{PIE_WIDTH, Spans};
use crate::render::{BAR_INSET, BOX_ALPHA, CONTENT_HEIGHT, Canvas};
use crate::{Backing, Corners, Part};

/// The bars, pies and chart.
pub(crate) fn draw_graphs(canvas: &mut Canvas, gauge: &Gauge, spans: &Spans) {
    let bottom = CONTENT_HEIGHT - BAR_INSET;
    if gauge.bar {
        draw_bars(canvas, gauge, spans.of(Part::Bar));
    }
    if gauge.pie {
        draw_pie(canvas, gauge, spans.of(Part::Pie));
    }
    if let Some(levels) = &gauge.chart {
        let chart = spans.of(Part::Chart);
        let shape = draw_box(canvas, chart, gauge.style.corners);
        for (i, level) in levels.iter().enumerate() {
            let left = chart[0] + COLUMN_WIDTH * i as f32;
            let column = canvas.pixels([left, BAR_INSET, left + COLUMN_WIDTH, bottom]);
            let column = column.map(|v| v.round() as i32);
            draw_bar(canvas.image, shape, (column, Some(*level), canvas.tint));
        }
    }
}

fn draw_bars(canvas: &mut Canvas, gauge: &Gauge, bar: [f32; 2]) {
    let boxed = gauge.is_boxed();
    let rgb = canvas.tint;
    let bottom = CONTENT_HEIGHT - BAR_INSET;
    if boxed || gauge.style.backing == Backing::Nothing {
        let inset = if boxed { BOX_INSET } else { 0.0 };
        let bounds = canvas.pixels([bar[0], BAR_INSET + inset, bar[1], bottom - inset]);
        draw_bare_bar(canvas.image, bounds, ((gauge.level, canvas.scale), rgb));
    } else {
        let shape = draw_box(canvas, bar, gauge.style.corners);
        draw_bar(canvas.image, shape, (shape.bounds, gauge.level, rgb));
    }
}

/// In the middle of its room.
fn draw_pie(canvas: &mut Canvas, gauge: &Gauge, [left, right]: [f32; 2]) {
    let x = (left + right) / 2.0;
    let middle = CONTENT_HEIGHT / 2.0;
    let [x, y, ..] = canvas.pixels([x, middle, x, middle]);
    let disk = Disk {
        center: [x, y],
        radius: PIE_WIDTH / 2.0 * canvas.scale,
    };
    let part = f32::from(gauge.level.unwrap_or(0)) / f32::from(STEPS);
    let inks = [ink(canvas.plain, BOX_ALPHA), ink(canvas.tint, 255)];
    canvas.image.pie(disk, part, inks);
}

fn draw_box(canvas: &mut Canvas, [left, right]: [f32; 2], corners: Corners) -> Frame {
    let bounds = canvas.pixels([left, BAR_INSET, right, CONTENT_HEIGHT - BAR_INSET]);
    let shape = Frame {
        bounds: bounds.map(|v| v.round() as i32),
        radius: corners.radius(right - left) * canvas.scale,
    };
    canvas
        .image
        .fill_box(shape, shape.bounds, ink(canvas.plain, BOX_ALPHA));
    shape
}

/// Never less than a point high, as nothing else shows where the bar is.
fn draw_bare_bar(
    image: &mut Image,
    bounds: [f32; 4],
    ((level, scale), rgb): ((Option<u8>, f32), [u8; 3]),
) {
    let [left, top, right, bottom] = bounds;
    let height = (bottom - top) * f32::from(level.unwrap_or(0)) / f32::from(STEPS);
    let bar = [left, bottom - height.max(scale), right, bottom];
    image.fill(bar.map(|v| v.round() as i32), ink(rgb, 255));
}

/// Fills a column of the box up to the level.
pub(crate) fn draw_bar(
    image: &mut Image,
    shape: Frame,
    (column, level, rgb): ([i32; 4], Option<u8>, [u8; 3]),
) {
    let [left, top, right, bottom] = column;
    let filled = (bottom - top) as f32 * f32::from(level.unwrap_or(0)) / f32::from(STEPS);
    let clip = [left, bottom - filled.round() as i32, right, bottom];
    image.fill_box(shape, clip, ink(rgb, 255));
}

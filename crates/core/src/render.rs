use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

use crate::font::{FontError, system_font};
use crate::gauge::{ARROW_WIDTH, BOX_INSET, COLUMN_WIDTH, Gauge, STEPS, Text, layout};
use crate::{Backing, Corners, Unit};

// Layout in points, for a 22 pt tall content box (the macOS menu bar height).
const CONTENT_HEIGHT: f32 = 22.0;
const BAR_INSET: f32 = 3.0;
const LABEL_SIZE: f32 = 7.5;
const LABEL_BASELINE: f32 = 8.0;
const VALUE_SIZE: f32 = 12.0;
const VALUE_BASELINE: f32 = 18.5;
/// For a label or a value without the other.
const LONE_LABEL_SIZE: f32 = 8.5;
const LONE_LABEL_BASELINE: f32 = 14.0;
const LONE_VALUE_BASELINE: f32 = 15.3;
const RATE_SIZE: f32 = 9.0;
const RATE_BASELINES: [f32; 2] = [9.0, 18.5];
const ARROWS: [&str; 2] = ["↑", "↓"];
/// Behind the bars. Faint, so that they stand out.
const BOX_ALPHA: u8 = 46;
/// The same in an icon, where often nothing else shows.
const ICON_BOX_ALPHA: u8 = 80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaugeStyle {
    /// Image height in pixels; the gauges are centred in it.
    pub height: u32,
    /// Pixels per point.
    pub scale: f32,
    pub ink: [u8; 3],
}

/// Straight-alpha RGBA rows, top down.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    fn new(width: u32, height: u32, ink: [u8; 3]) -> Self {
        let rgba = [ink[0], ink[1], ink[2], 0].repeat((width * height) as usize);
        Self {
            width,
            height,
            rgba,
        }
    }

    fn cover(&mut self, x: i32, y: i32, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4 + 3;
        self.rgba[at] = self.rgba[at].max(alpha);
    }

    /// The part of a box with rounded corners that is in `clip`.
    fn fill_box(&mut self, shape: Frame, clip: [i32; 4], alpha: u8) {
        let [left, top, right, bottom] = clip;
        for y in top..bottom {
            for x in left..right {
                let covered = shape.coverage(x, y) * f32::from(alpha);
                self.cover(x, y, covered.round() as u8);
            }
        }
    }

    fn fill(&mut self, [left, top, right, bottom]: [i32; 4], alpha: u8) {
        for y in top..bottom {
            for x in left..right {
                self.cover(x, y, alpha);
            }
        }
    }
}

/// What is behind a bar or a chart, in pixels.
#[derive(Clone, Copy)]
struct Frame {
    bounds: [i32; 4],
    radius: f32,
}

impl Frame {
    /// How much of a pixel is inside, from 0 to 1.
    fn coverage(self, x: i32, y: i32) -> f32 {
        let [left, top, right, bottom] = self.bounds.map(|v| v as f32);
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let r = self.radius;
        // How far into a corner's square the pixel is, seen from the middle of its circle.
        let dx = (left + r - x).max(x - (right - r)).max(0.0);
        let dy = (top + r - y).max(y - (bottom - r)).max(0.0);
        if dx > 0.0 && dy > 0.0 {
            (r + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

pub struct GaugeRenderer {
    font: FontVec,
}

/// One gauge's part of an image. Drawing on it is in points, from its top left.
struct Canvas<'a> {
    image: &'a mut Image,
    scale: f32,
    origin: [f32; 2],
}

impl Canvas<'_> {
    fn pixels(&self, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
        let [left, top] = self.origin;
        [left + x0, top + y0, left + x1, top + y1].map(|points| points * self.scale)
    }
}

impl GaugeRenderer {
    pub fn new() -> Result<Self, FontError> {
        Ok(Self {
            font: system_font()?,
        })
    }

    /// The gauges side by side.
    pub fn strip(&self, gauges: &[Gauge], style: GaugeStyle) -> Image {
        let (spans, points) = layout(gauges);
        let width = (points * style.scale).ceil() as u32;
        let mut image = Image::new(width, style.height, style.ink);
        let top = (style.height as f32 / style.scale - CONTENT_HEIGHT) / 2.0;
        for ([left, right], corners) in boxes(gauges, &spans) {
            let bounds = [
                left,
                top + BAR_INSET,
                right,
                top + CONTENT_HEIGHT - BAR_INSET,
            ];
            let bounds = bounds.map(|v| (v * style.scale).round() as i32);
            let radius = corners.radius(right - left) * style.scale;
            image.fill_box(Frame { bounds, radius }, bounds, BOX_ALPHA);
        }
        for (gauge, [left, _]) in gauges.iter().zip(spans) {
            let mut canvas = Canvas {
                image: &mut image,
                scale: style.scale,
                origin: [left, top],
            };
            self.draw_text(&mut canvas, gauge);
            draw_graphs(&mut canvas, gauge);
        }
        image
    }

    /// Label over value, or either alone in the middle.
    fn draw_text(&self, canvas: &mut Canvas, gauge: &Gauge) {
        let width = gauge.text_width();
        let line = |canvas: &mut Canvas, (text, size): (&str, f32), baseline: f32| {
            let size = self.fitting(text, size, width);
            self.text_right(canvas, (text, size), [width, baseline]);
        };
        let label = gauge.module.label;
        match (&gauge.text, gauge.label) {
            (Text::Nothing, false) => {}
            (Text::Nothing, true) => line(canvas, (label, LONE_LABEL_SIZE), LONE_LABEL_BASELINE),
            (Text::Value(value), false) => line(canvas, (value, VALUE_SIZE), LONE_VALUE_BASELINE),
            (Text::Value(value), true) => {
                line(canvas, (label, LABEL_SIZE), LABEL_BASELINE);
                line(canvas, (value, VALUE_SIZE), VALUE_BASELINE);
            }
            (Text::Rates { rows, arrows, .. }, _) => {
                self.draw_rates(canvas, (rows, *arrows), width)
            }
        }
    }

    /// Upload over download.
    fn draw_rates(&self, canvas: &mut Canvas, (rows, arrows): (&[String; 2], bool), width: f32) {
        let right = if arrows { width - ARROW_WIDTH } else { width };
        for (i, baseline) in RATE_BASELINES.into_iter().enumerate() {
            if arrows {
                self.text_right(canvas, (ARROWS[i], RATE_SIZE), [width, baseline]);
            }
            let size = self.fitting(&rows[i], RATE_SIZE, right);
            self.text_right(canvas, (&rows[i], size), [right, baseline]);
        }
    }

    /// Bars only, in a square: for tray icons too small for text. Rates have no bar.
    pub fn icon(&self, gauges: &[Gauge], size: u32, ink: [u8; 3]) -> Image {
        let mut bars: Vec<Option<u8>> = gauges
            .iter()
            .filter(|gauge| gauge.module.unit == Unit::Percent)
            .map(|gauge| gauge.level)
            .collect();
        if bars.is_empty() {
            // An empty bar, so there is still something to click.
            bars.push(None);
        }
        let mut image = Image::new(size, size, ink);
        let slot = size as f32 / bars.len() as f32;
        for (i, level) in bars.into_iter().enumerate() {
            let left = slot * i as f32;
            let bounds = [left + slot * 0.15, 0.0, left + slot * 0.85, size as f32];
            let bounds = bounds.map(|v| v.round() as i32);
            let square = Frame {
                bounds,
                radius: 0.0,
            };
            image.fill(bounds, ICON_BOX_ALPHA);
            draw_bar(&mut image, square, (bounds, level));
        }
        image
    }

    /// `size`, or less where `text` would be wider than `width`. The columns are as wide as usual
    /// values need, so that a rare "100%" doesn't leave a hole beside all others.
    fn fitting(&self, text: &str, size: f32, width: f32) -> f32 {
        size * (width / self.text_width(text, size)).min(1.0)
    }

    /// The font's own scale for a type size: it counts line height, not the em.
    fn scale(&self, size: f32) -> PxScale {
        let em = self
            .font
            .units_per_em()
            .unwrap_or(self.font.height_unscaled());
        PxScale::from(size * self.font.height_unscaled() / em)
    }

    fn text_width(&self, text: &str, size: f32) -> f32 {
        let font = self.font.as_scaled(self.scale(size));
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    /// Text and its size, ending at `right`. All in points.
    fn text_right(&self, canvas: &mut Canvas, (text, size): (&str, f32), at: [f32; 2]) {
        let [right, baseline, ..] = canvas.pixels([at[0], at[1], 0.0, 0.0]);
        let size = size * canvas.scale;
        let scale = self.scale(size);
        let font = self.font.as_scaled(scale);
        let image = &mut *canvas.image;
        let mut x = right - self.text_width(text, size);
        for c in text.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, point(x, baseline));
            if let Some(outline) = self.font.outline_glyph(glyph) {
                let min = outline.px_bounds().min;
                outline.draw(|gx, gy, coverage| {
                    let alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                    image.cover(min.x as i32 + gx as i32, min.y as i32 + gy as i32, alpha);
                });
            }
            x += font.h_advance(id);
        }
    }
}

/// Where the boxes that bars share start and end, in points.
fn boxes(gauges: &[Gauge], spans: &[[f32; 2]]) -> Vec<([f32; 2], Corners)> {
    let mut boxes: Vec<([f32; 2], Corners)> = Vec::new();
    let mut open = false;
    for (gauge, [left, width]) in gauges.iter().zip(spans) {
        if gauge.is_boxed() {
            let right = left + width + BOX_INSET;
            match boxes.last_mut().filter(|_| open) {
                Some((last, _)) => last[1] = right,
                None => boxes.push(([left - BOX_INSET, right], gauge.corners)),
            }
        }
        open = gauge.is_boxed();
    }
    boxes
}

/// The bar and the chart, right of the text.
fn draw_graphs(canvas: &mut Canvas, gauge: &Gauge) {
    let bottom = CONTENT_HEIGHT - BAR_INSET;
    let ([bar, chart], _) = gauge.columns();
    if let Some(bars) = gauge.bar {
        let boxed = gauge.is_boxed();
        if boxed || bars.backing == Backing::Nothing {
            let inset = if boxed { BOX_INSET } else { 0.0 };
            let bounds = canvas.pixels([bar[0], BAR_INSET + inset, bar[1], bottom - inset]);
            draw_bare_bar(canvas.image, bounds, (gauge.level, canvas.scale));
        } else {
            let shape = draw_box(canvas, bar, gauge.corners);
            draw_bar(canvas.image, shape, (shape.bounds, gauge.level));
        }
    }
    if let Some(levels) = &gauge.chart {
        let shape = draw_box(canvas, chart, gauge.corners);
        for (i, level) in levels.iter().enumerate() {
            let left = chart[0] + COLUMN_WIDTH * i as f32;
            let column = canvas.pixels([left, BAR_INSET, left + COLUMN_WIDTH, bottom]);
            let column = column.map(|v| v.round() as i32);
            draw_bar(canvas.image, shape, (column, Some(*level)));
        }
    }
}

fn draw_box(canvas: &mut Canvas, [left, right]: [f32; 2], corners: Corners) -> Frame {
    let bounds = canvas.pixels([left, BAR_INSET, right, CONTENT_HEIGHT - BAR_INSET]);
    let shape = Frame {
        bounds: bounds.map(|v| v.round() as i32),
        radius: corners.radius(right - left) * canvas.scale,
    };
    canvas.image.fill_box(shape, shape.bounds, BOX_ALPHA);
    shape
}

/// Never less than a point high, as nothing else shows where the bar is.
fn draw_bare_bar(image: &mut Image, bounds: [f32; 4], (level, scale): (Option<u8>, f32)) {
    let [left, top, right, bottom] = bounds;
    let height = (bottom - top) * f32::from(level.unwrap_or(0)) / f32::from(STEPS);
    let bar = [left, bottom - height.max(scale), right, bottom];
    image.fill(bar.map(|v| v.round() as i32), 255);
}

/// Fills a column of the box up to the level.
fn draw_bar(image: &mut Image, shape: Frame, (column, level): ([i32; 4], Option<u8>)) {
    let [left, top, right, bottom] = column;
    let filled = (bottom - top) as f32 * f32::from(level.unwrap_or(0)) / f32::from(STEPS);
    let clip = [left, bottom - filled.round() as i32, right, bottom];
    image.fill_box(shape, clip, 255);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bars, Flags, History, Look, Module, Part, Reading};

    const STYLE: GaugeStyle = GaugeStyle {
        height: 44,
        scale: 2.0,
        ink: [255, 255, 255],
    };

    fn gauge(module: Module, parts: &[Part], levels: &[Option<f32>]) -> [Gauge; 1] {
        let look = Look {
            parts: parts.iter().copied().collect(),
            toggles: Flags::default(),
            bars: Bars {
                corners: Corners::Square,
                ..Bars::default()
            },
        };
        let mut history = History::new(3);
        let mut latest = Reading::default();
        for level in levels {
            latest = Reading::percent(*level);
            history.push(&latest);
        }
        [Gauge::new(module, look, (&latest, &history))]
    }

    fn cpu(percent: Option<f32>) -> [Gauge; 1] {
        gauge(Module::CPU, Module::CPU.default_parts, &[percent])
    }

    fn opaque(image: &Image) -> usize {
        image.rgba.chunks(4).filter(|p| p[3] == 255).count()
    }

    #[test]
    fn rates_fit_their_column() {
        let renderer = GaugeRenderer::new().unwrap();
        for rate in ["999 KB", "99.9 MB", "888 MB"] {
            let size = renderer.fitting(rate, RATE_SIZE, Module::NETWORK.width);
            assert!(size > 0.9 * RATE_SIZE, "{rate} shrinks to {size}");
        }
        for arrow in ARROWS {
            assert!(renderer.text_width(arrow, RATE_SIZE) <= ARROW_WIDTH);
            let glyph = renderer.font.glyph_id(arrow.chars().next().unwrap());
            assert_ne!(glyph.0, 0, "the font has no {arrow}");
        }
    }

    #[test]
    fn an_icon_without_percentages_is_not_blank() {
        let renderer = GaugeRenderer::new().unwrap();
        let rates = gauge(Module::NETWORK, &[Part::Value], &[]);
        for gauges in [&rates[..], &[]] {
            let icon = renderer.icon(gauges, 16, [0; 3]);
            assert!(icon.rgba.chunks(4).any(|p| p[3] > 0));
        }
    }

    #[test]
    fn strip_width_does_not_depend_on_values() {
        let renderer = GaugeRenderer::new().unwrap();
        let width = |p| renderer.strip(&cpu(p), STYLE).width;
        assert_eq!(width(None), width(Some(5.0)));
        assert_eq!(width(Some(5.0)), width(Some(100.0)));
    }

    #[test]
    fn strip_text_stays_inside_its_column_at_full_load() {
        let renderer = GaugeRenderer::new().unwrap();
        for parts in [
            &[Part::Label, Part::Value][..],
            &[Part::Value],
            &[Part::Label],
        ] {
            for module in [Module::CPU, Module::DISK] {
                let image = renderer.strip(&gauge(module, parts, &[Some(100.0)]), STYLE);
                let edge = (crate::gauge::EDGE * STYLE.scale) as u32 - 1;
                let spilled = (0..image.height)
                    .flat_map(|y| (0..edge).map(move |x| (y * image.width + x) as usize * 4 + 3))
                    .any(|at| image.rgba[at] > 0);
                assert!(!spilled, "{module:?} {parts:?}");
            }
        }
    }

    #[test]
    fn a_chart_draws_its_columns() {
        let renderer = GaugeRenderer::new().unwrap();
        let levels = [0.0, 50.0, 100.0].map(Some);
        let chart = gauge(Module::CPU, &[Part::Chart], &levels);
        // Half and full columns of 4 x 32 px.
        assert_eq!(opaque(&renderer.strip(&chart, STYLE)), 4 * 16 + 4 * 32);
    }

    #[test]
    fn rounded_corners_cut_the_box_and_a_full_bar() {
        let shape = Frame {
            bounds: [0, 0, 20, 32],
            radius: 6.0,
        };
        for (x, y) in [(0, 0), (19, 0), (0, 31), (19, 31)] {
            assert_eq!(shape.coverage(x, y), 0.0);
        }
        for (x, y) in [(10, 0), (0, 16), (3, 3), (19, 25)] {
            assert_eq!(shape.coverage(x, y), 1.0);
        }
        assert!(Corners::Rounded.radius(3.0) <= 1.0, "no pills");
        assert_eq!(Corners::Square.radius(20.0), 0.0);
    }

    #[test]
    fn a_bar_without_a_box_of_its_own_never_vanishes() {
        let renderer = GaugeRenderer::new().unwrap();
        for backing in [Backing::Nothing, Backing::Shared] {
            let bars = Bars {
                backing,
                ..Bars::default()
            };
            let look = Look {
                parts: [Part::Bar].into_iter().collect(),
                toggles: Flags::default(),
                bars,
            };
            let gauge = |percent| {
                let reading = Reading::percent(percent);
                [Gauge::new(Module::CPU, look, (&reading, &History::new(1)))]
            };
            let filled = |percent| opaque(&renderer.strip(&gauge(percent), STYLE));
            // A point of the five wide bar.
            assert_eq!(filled(None), 10 * 2, "{backing:?}");
            assert_eq!(filled(Some(100.0)) % 10, 0);
            assert!(filled(Some(100.0)) >= 10 * 24);
        }
    }

    #[test]
    fn icon_bar_fills_with_the_value() {
        let renderer = GaugeRenderer::new().unwrap();
        let filled = |p| opaque(&renderer.icon(&cpu(p), 20, [0; 3]));
        assert_eq!(filled(None), 0);
        assert_eq!(filled(Some(50.0)) * 2, filled(Some(100.0)));
    }
}

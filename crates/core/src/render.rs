use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, point};

use crate::font::{FontError, system_font};
use crate::gauge::{ARROW_WIDTH, BOX_INSET, Gauge, Text};
use crate::graphs::{draw_bar, draw_graphs};
use crate::image::{Frame, Image, ink};
use crate::layout::layout;
use crate::{Corners, Part, Unit};

// Layout in points, for a 22 pt tall content box (the macOS menu bar height).
pub(crate) const CONTENT_HEIGHT: f32 = 22.0;
pub(crate) const BAR_INSET: f32 = 3.0;
pub(crate) const LABEL_SIZE: f32 = 7.5;
const LABEL_BASELINE: f32 = 8.0;
const VALUE_SIZE: f32 = 12.0;
const VALUE_BASELINE: f32 = 18.5;
/// For a label or a value without the other.
pub(crate) const LONE_LABEL_SIZE: f32 = 8.5;
const LONE_LABEL_BASELINE: f32 = 14.0;
const LONE_VALUE_BASELINE: f32 = 15.3;
/// Of the upright letters of a label beside, their height each, and where the first may start.
const UPRIGHT_SIZE: f32 = 7.0;
const UPRIGHT_STEP: f32 = 6.0;
const UPRIGHT_BASELINE: f32 = 5.4;
const RATE_SIZE: f32 = 9.0;
const RATE_BASELINES: [f32; 2] = [9.0, 18.5];
const ARROWS: [&str; 2] = ["↑", "↓"];
/// Behind the bars. Faint, so that they stand out.
pub(crate) const BOX_ALPHA: u8 = 46;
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

/// Text, its size and its color.
type Run<'a> = (&'a str, f32, [u8; 3]);

pub struct GaugeRenderer {
    font: FontVec,
}

/// One gauge's part of an image. Drawing on it is in points, from its top left.
pub(crate) struct Canvas<'a> {
    pub image: &'a mut Image,
    pub scale: f32,
    origin: [f32; 2],
    /// For what stays plain: labels and boxes.
    pub plain: [u8; 3],
    /// For what shows the reading.
    pub tint: [u8; 3],
}

impl Canvas<'_> {
    pub fn pixels(&self, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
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
        // Light ink is what goes on a dark bar.
        let dark = style.ink[0] >= 128;
        for ([left, right], corners) in boxes(gauges, &spans) {
            let bounds = [
                left,
                top + BAR_INSET,
                right,
                top + CONTENT_HEIGHT - BAR_INSET,
            ];
            let bounds = bounds.map(|v| (v * style.scale).round() as i32);
            let radius = corners.radius(right - left) * style.scale;
            image.fill_box(Frame { bounds, radius }, bounds, ink(style.ink, BOX_ALPHA));
        }
        for (gauge, [left, _]) in gauges.iter().zip(spans) {
            let mut canvas = Canvas {
                image: &mut image,
                scale: style.scale,
                origin: [left, top],
                plain: style.ink,
                tint: gauge.tint.map_or(style.ink, |color| color.rgb(dark)),
            };
            let spans = gauge.spans();
            self.draw_text(&mut canvas, gauge, spans.of(Part::Value));
            self.draw_side(&mut canvas, gauge, spans.of(Part::Label));
            draw_graphs(&mut canvas, gauge, &spans);
        }
        image
    }

    /// A label beside: upright letters, one below the other, in the middle of their column.
    fn draw_side(&self, canvas: &mut Canvas, gauge: &Gauge, [left, right]: [f32; 2]) {
        if !gauge.is_beside() {
            return;
        }
        let letters = gauge.name.chars().filter(|c| self.glyph(*c).is_some());
        let count = letters.clone().count() as f32;
        let top = (CONTENT_HEIGHT - count * UPRIGHT_STEP) / 2.0;
        for (i, letter) in letters.enumerate() {
            let text = letter.to_string();
            let size = self.fitting(&text, UPRIGHT_SIZE, right - left);
            let middle = (left + right + self.text_width(&text, size)) / 2.0;
            let baseline = top + i as f32 * UPRIGHT_STEP + UPRIGHT_BASELINE;
            self.text_right(canvas, (&text, size, canvas.plain), [middle, baseline]);
        }
    }

    /// Label over value, or either alone in the middle.
    fn draw_text(&self, canvas: &mut Canvas, gauge: &Gauge, [left, end]: [f32; 2]) {
        let width = gauge.text_width();
        let line = |canvas: &mut Canvas, (text, size, rgb): Run, baseline: f32| {
            let size = self.fitting(text, size, width);
            self.text_right(canvas, (text, size, rgb), [end, baseline]);
        };
        let (label, plain, tint) = (gauge.name.as_str(), canvas.plain, canvas.tint);
        match (&gauge.text, gauge.is_above()) {
            _ if !gauge.value && !gauge.is_above() => {}
            _ if !gauge.value => {
                line(canvas, (label, LONE_LABEL_SIZE, plain), LONE_LABEL_BASELINE);
            }
            (Text::Value(value), false) => {
                line(canvas, (value, VALUE_SIZE, tint), LONE_VALUE_BASELINE);
            }
            (Text::Value(value), true) => {
                line(canvas, (label, LABEL_SIZE, plain), LABEL_BASELINE);
                line(canvas, (value, VALUE_SIZE, tint), VALUE_BASELINE);
            }
            (Text::Rates { rows, arrows, .. }, _) => {
                self.draw_rates(canvas, (rows, *arrows), [left, end])
            }
        }
    }

    /// Upload over download.
    fn draw_rates(
        &self,
        canvas: &mut Canvas,
        (rows, arrows): (&[String; 2], bool),
        [left, end]: [f32; 2],
    ) {
        let right = if arrows { end - ARROW_WIDTH } else { end };
        let tint = canvas.tint;
        for (i, baseline) in RATE_BASELINES.into_iter().enumerate() {
            if arrows {
                self.text_right(canvas, (ARROWS[i], RATE_SIZE, tint), [end, baseline]);
            }
            let size = self.fitting(&rows[i], RATE_SIZE, right - left);
            self.text_right(canvas, (&rows[i], size, tint), [right, baseline]);
        }
    }

    /// Bars only, in a square: for tray icons too small for text. Rates have no bar.
    pub fn icon(&self, gauges: &[Gauge], size: u32, rgb: [u8; 3]) -> Image {
        let mut bars: Vec<Option<u8>> = gauges
            .iter()
            .filter(|gauge| gauge.module.unit == Unit::Percent)
            .map(|gauge| gauge.level)
            .collect();
        if bars.is_empty() {
            // An empty bar, so there is still something to click.
            bars.push(None);
        }
        let mut image = Image::new(size, size, rgb);
        let slot = size as f32 / bars.len() as f32;
        for (i, level) in bars.into_iter().enumerate() {
            let left = slot * i as f32;
            let bounds = [left + slot * 0.15, 0.0, left + slot * 0.85, size as f32];
            let bounds = bounds.map(|v| v.round() as i32);
            let square = Frame {
                bounds,
                radius: 0.0,
            };
            image.fill(bounds, ink(rgb, ICON_BOX_ALPHA));
            draw_bar(&mut image, square, (bounds, level, rgb));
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

    /// `None` for a character the font lacks, such as an emoji: its glyph is an empty box.
    fn glyph(&self, c: char) -> Option<GlyphId> {
        Some(self.font.glyph_id(c)).filter(|id| id.0 != 0)
    }

    fn text_width(&self, text: &str, size: f32) -> f32 {
        let font = self.font.as_scaled(self.scale(size));
        let glyphs = text.chars().filter_map(|c| self.glyph(c));
        glyphs.map(|id| font.h_advance(id)).sum()
    }

    /// A run of text, ending at `right`. All in points.
    fn text_right(&self, canvas: &mut Canvas, (text, size, rgb): Run, at: [f32; 2]) {
        let [right, baseline, ..] = canvas.pixels([at[0], at[1], 0.0, 0.0]);
        let size = size * canvas.scale;
        let scale = self.scale(size);
        let font = self.font.as_scaled(scale);
        let image = &mut *canvas.image;
        let mut x = right - self.text_width(text, size);
        for id in text.chars().filter_map(|c| self.glyph(c)) {
            let glyph = id.with_scale_and_position(scale, point(x, baseline));
            if let Some(outline) = self.font.outline_glyph(glyph) {
                let min = outline.px_bounds().min;
                outline.draw(|gx, gy, coverage| {
                    let alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                    let (x, y) = (min.x as i32 + gx as i32, min.y as i32 + gy as i32);
                    image.cover(x, y, ink(rgb, alpha));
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
                None => boxes.push(([left - BOX_INSET, right], gauge.style.corners)),
            }
        }
        open = gauge.is_boxed();
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strip_width;
    use crate::{
        Backing, BarInfo, Bars, Color, Coloring, Flags, History, Info, LabelAt, Look, Module, Part,
        Reading, Style, Swatch,
    };

    const STYLE: GaugeStyle = GaugeStyle {
        height: 44,
        scale: 2.0,
        ink: [255, 255, 255],
    };

    fn look(parts: &[Part], color: Coloring, bars: Bars) -> Look {
        Look {
            style: Style {
                parts: parts.iter().copied().collect(),
                color,
                bars,
            },
            toggles: Flags::default(),
            label: "CPU".into(),
        }
    }

    fn gauge(module: Module, parts: &[Part], levels: &[Option<f32>]) -> [Gauge; 1] {
        let square = Bars {
            corners: Corners::Square,
            ..Bars::default()
        };
        let look = look(parts, Coloring::Plain, square);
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
                let edge = (crate::layout::EDGE * STYLE.scale) as u32 - 1;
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
            let look = look(&[Part::Bar], Coloring::Plain, bars);
            let gauge = |percent| {
                let reading = Reading::percent(percent);
                let data = (&reading, &History::new(1));
                [Gauge::new(Module::CPU, look.clone(), data)]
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

    fn colored(parts: &[Part], coloring: Coloring, percent: f32) -> [Gauge; 1] {
        let look = look(parts, coloring, Bars::default());
        let reading = Reading::percent(Some(percent));
        let mut history = History::new(1);
        history.push(&reading);
        [Gauge::new(Module::CPU, look, (&reading, &history))]
    }

    /// The colors of the pixels that show.
    fn colors(image: &Image) -> std::collections::BTreeSet<[u8; 3]> {
        let shown = image.rgba.chunks(4).filter(|p| p[3] > 0);
        shown.map(|p| [p[0], p[1], p[2]]).collect()
    }

    #[test]
    fn a_character_the_font_lacks_is_left_out() {
        let renderer = GaugeRenderer::new().unwrap();
        assert_eq!(renderer.font.glyph_id('🔥').0, 0, "the font has it");
        for at in [LabelAt::Above, LabelAt::Beside] {
            let strip = |label: &str| {
                let bars = Bars {
                    label: at,
                    ..Bars::default()
                };
                let look = Look {
                    label: label.into(),
                    ..look(&[Part::Label, Part::Value], Coloring::Plain, bars)
                };
                let data = (&Reading::percent(Some(5.0)), &History::new(1));
                renderer.strip(&[Gauge::new(Module::CPU, look, data)], STYLE)
            };
            assert!(strip("A🔥").rgba == strip("A").rgba, "{at:?}");
        }
        let widths = ["A🔥", "A"].map(|label| renderer.text_width(label, LABEL_SIZE));
        assert_eq!(widths[0], widths[1]);
    }

    #[test]
    fn a_color_tints_the_reading_and_not_the_label() {
        let renderer = GaugeRenderer::new().unwrap();
        let red = Color::Named(Swatch::Red);
        let parts = [Part::Label, Part::Value, Part::Bar, Part::Chart];
        let plain = renderer.strip(&colored(&parts, Coloring::Plain, 50.0), STYLE);
        let image = renderer.strip(&colored(&parts, Coloring::One(red), 50.0), STYLE);
        assert_eq!(colors(&plain), [STYLE.ink].into());
        assert_eq!(colors(&image), [STYLE.ink, red.rgb(true)].into());
        // The same shapes, only in other colors.
        let alphas = |i: &Image| i.rgba.chunks(4).map(|p| p[3]).collect::<Vec<_>>();
        assert_eq!(alphas(&image), alphas(&plain));
        let light = GaugeStyle {
            ink: [0; 3],
            ..STYLE
        };
        let image = renderer.strip(&colored(&parts, Coloring::One(red), 50.0), light);
        assert_eq!(colors(&image), [[0; 3], red.rgb(false)].into());
    }

    #[test]
    fn a_gauge_is_new_only_when_its_color_is() {
        let levels = Coloring::Levels(crate::Levels::preset(false));
        let bar = |percent| colored(&[Part::Bar], levels, percent);
        assert_eq!(bar(79.0), bar(79.4));
        assert_ne!(bar(79.4), bar(79.6));
        assert!(!bar(50.0)[0].is_colored() && bar(85.0)[0].is_colored());
    }

    static LIMITS: Info = Info {
        bars: &[
            BarInfo::new("session", "Session"),
            BarInfo::new("week", "Week"),
        ],
        ..Info::PERCENT
    };

    fn limit(slot: usize, label: &str) -> [Gauge; 1] {
        let levels = Coloring::Levels(crate::Levels::preset(false));
        let look = Look {
            label: label.into(),
            ..look(
                &[Part::Label, Part::Value, Part::Bar],
                levels,
                Bars::default(),
            )
        };
        let reading = Reading {
            bars: vec![Some(20.0), Some(85.0)],
            ..Reading::percent(Some(95.0))
        };
        let module = Module::new(&LIMITS);
        let reading = module.limit(&reading, (slot, slot == 0));
        [Gauge::new(module, look, (&reading, &History::new(1)))]
    }

    #[test]
    fn each_limit_is_drawn_with_its_own_level_and_color() {
        let renderer = GaugeRenderer::new().unwrap();
        let week = limit(1, "WK");
        assert_eq!(week[0].describe(), "WK 85%");
        let orange = Color::Named(Swatch::Orange).rgb(true);
        assert!(colors(&renderer.strip(&week, STYLE)).contains(&orange));
        let session = limit(0, "CLD");
        assert_eq!(colors(&renderer.strip(&session, STYLE)), [STYLE.ink].into());
        assert_eq!(strip_width(&week), strip_width(&session));
    }

    #[test]
    fn a_label_of_one_s_own_widens_the_gauge_only_as_needed() {
        let renderer = GaugeRenderer::new().unwrap();
        let width = |label: &str| limit(0, label)[0].text_width();
        assert_eq!((width(""), width("CC")), (25.0, 25.0));
        assert!(width("Claude") >= 25.0 && width("WWWWWW") > width("Claude"));
        for label in ["Claude", "CLAUDE", "WWWWWW", "Fable!", "iiiiii", "Wk 100"] {
            let need = renderer.text_width(label, LABEL_SIZE);
            assert!(need * 0.9 <= width(label), "{label} needs {need}");
            assert!(width(label) <= need.max(25.0) * 1.4, "{label} has a hole");
        }
    }

    fn pies(percent: Option<f32>, coloring: Coloring) -> [Gauge; 1] {
        colored_by(&[Part::Pie], coloring, percent)
    }

    fn colored_by(parts: &[Part], coloring: Coloring, percent: Option<f32>) -> [Gauge; 1] {
        let [mut gauge] = colored(parts, coloring, percent.unwrap_or(0.0));
        if percent.is_none() {
            (gauge.level, gauge.tint) = (None, None);
        }
        [gauge]
    }

    #[test]
    fn a_pie_fills_clockwise_from_the_top() {
        let renderer = GaugeRenderer::new().unwrap();
        let strip = |percent| renderer.strip(&pies(percent, Coloring::Plain), STYLE);
        let [none, quarter, half, full] = [None, Some(25.0), Some(50.0), Some(100.0)].map(strip);
        assert_eq!(none.width, full.width, "the width stays");
        assert_eq!(opaque(&none), 0, "unknown is empty");
        let count = |image: &Image| opaque(image) as f32;
        assert!((count(&quarter) / count(&full) - 0.25).abs() < 0.05);
        assert!((count(&half) / count(&full) - 0.5).abs() < 0.05);
        // The first quarter is the one at the top right.
        let at = |x: u32, y: u32| quarter.rgba[((y * quarter.width + x) * 4 + 3) as usize];
        let [x, y] = [quarter.width / 2, quarter.height / 2];
        assert_eq!(
            (at(x + 6, y - 6), at(x - 6, y - 6), at(x + 6, y + 6)),
            (255, 46, 46)
        );
    }

    #[test]
    fn a_label_beside_is_drawn_in_its_column() {
        let renderer = GaugeRenderer::new().unwrap();
        let beside = Bars {
            label: LabelAt::Beside,
            ..Bars::default()
        };
        let look = look(&[Part::Label], Coloring::Plain, beside);
        let gauge = Gauge::new(Module::CPU, look, (&Reading::default(), &History::new(1)));
        let image = renderer.strip(&[gauge], STYLE);
        assert_eq!(image.width, ((7.0 + 2.0) * STYLE.scale) as u32);
        let rows = |from: u32, to: u32| {
            let pixels = (from * image.width..to * image.width).map(|i| i as usize * 4 + 3);
            pixels.filter(|at| image.rgba[*at] > 0).count()
        };
        for third in [(2, 16), (16, 28), (28, 42)] {
            assert!(rows(third.0, third.1) > 0, "a letter in each of {third:?}");
        }
    }
}

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

use crate::font::{FontError, system_font};
use crate::{Traffic, format};

// Layout in points, for a 22 pt tall content box (the macOS menu bar height).
const CONTENT_HEIGHT: f32 = 22.0;
const TEXT_WIDTH: f32 = 30.0;
const TEXT_GAP: f32 = 4.0;
const BAR_WIDTH: f32 = 5.0;
const BAR_INSET: f32 = 3.0;
const GAUGE_GAP: f32 = 9.0;
const EDGE: f32 = 3.0;
const LABEL_SIZE: f32 = 9.0;
const LABEL_BASELINE: f32 = 9.5;
const VALUE_SIZE: f32 = 12.0;
const VALUE_BASELINE: f32 = 19.0;
const RATE_WIDTH: f32 = 60.0;
const RATE_SIZE: f32 = 10.0;
const RATE_BASELINES: [f32; 2] = [9.5, 19.5];
const ARROWS: [&str; 2] = ["↑", "↓"];
const TRACK_ALPHA: u8 = 80;
const DASH: &str = "–";

#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub label: &'static str,
    pub reading: Reading,
}

/// A value as displayed, so two that look the same are equal. `None` shows as a dash.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Percent(Option<u8>),
    /// Upload, download.
    Traffic(Option<[String; 2]>),
}

impl Gauge {
    pub fn percent(label: &'static str, percent: Option<f32>) -> Self {
        let percent = percent.map(|p| p.round().clamp(0.0, 100.0) as u8);
        Self {
            label,
            reading: Reading::Percent(percent),
        }
    }

    pub fn traffic(label: &'static str, traffic: Option<Traffic>) -> Self {
        let rates = traffic.map(|t| [t.up, t.down].map(format::rate));
        Self {
            label,
            reading: Reading::Traffic(rates),
        }
    }

    pub fn value_text(&self) -> String {
        match &self.reading {
            Reading::Percent(Some(percent)) => format!("{percent}%"),
            Reading::Traffic(Some([up, down])) => format!("↑ {up}  ↓ {down}"),
            Reading::Percent(None) | Reading::Traffic(None) => DASH.to_owned(),
        }
    }

    /// In points.
    fn width(&self) -> f32 {
        match self.reading {
            Reading::Percent(_) => TEXT_WIDTH + TEXT_GAP + BAR_WIDTH,
            Reading::Traffic(_) => RATE_WIDTH,
        }
    }
}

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

    fn fill(&mut self, [left, top, right, bottom]: [i32; 4], alpha: u8) {
        for y in top..bottom {
            for x in left..right {
                self.cover(x, y, alpha);
            }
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

    /// The gauges side by side. The width depends only on which gauges there are, so the menu bar
    /// doesn't shift as values change.
    pub fn strip(&self, gauges: &[Gauge], style: GaugeStyle) -> Image {
        let gaps = GAUGE_GAP * gauges.len().saturating_sub(1) as f32;
        let points = 2.0 * EDGE + gaps + gauges.iter().map(Gauge::width).sum::<f32>();
        let width = (points * style.scale).ceil() as u32;
        let mut image = Image::new(width, style.height, style.ink);
        let top = (style.height as f32 / style.scale - CONTENT_HEIGHT) / 2.0;
        let mut left = EDGE;
        for gauge in gauges {
            let mut canvas = Canvas {
                image: &mut image,
                scale: style.scale,
                origin: [left, top],
            };
            match &gauge.reading {
                Reading::Percent(percent) => self.draw_percent(&mut canvas, gauge, *percent),
                Reading::Traffic(rates) => self.draw_traffic(&mut canvas, rates.as_ref()),
            }
            left += gauge.width() + GAUGE_GAP;
        }
        image
    }

    /// Label over value, with a vertical bar beside them.
    fn draw_percent(&self, canvas: &mut Canvas, gauge: &Gauge, percent: Option<u8>) {
        self.text_right(
            canvas,
            (gauge.label, LABEL_SIZE),
            [TEXT_WIDTH, LABEL_BASELINE],
        );
        let value = gauge.value_text();
        self.text_right(canvas, (&value, VALUE_SIZE), [TEXT_WIDTH, VALUE_BASELINE]);
        let left = TEXT_WIDTH + TEXT_GAP;
        let bottom = CONTENT_HEIGHT - BAR_INSET;
        let bounds = canvas.pixels([left, BAR_INSET, left + BAR_WIDTH, bottom]);
        draw_bar(canvas.image, bounds, percent);
    }

    /// Upload over download.
    fn draw_traffic(&self, canvas: &mut Canvas, rates: Option<&[String; 2]>) {
        for (i, baseline) in RATE_BASELINES.into_iter().enumerate() {
            let arrow = self.text_width(ARROWS[i], RATE_SIZE);
            self.text_right(canvas, (ARROWS[i], RATE_SIZE), [arrow, baseline]);
            let rate = rates.map_or(DASH, |rates| &rates[i]);
            self.text_right(canvas, (rate, RATE_SIZE), [RATE_WIDTH, baseline]);
        }
    }

    /// Bars only, in a square: for tray icons too small for text. Traffic has no bar.
    pub fn icon(&self, gauges: &[Gauge], size: u32, ink: [u8; 3]) -> Image {
        let mut bars: Vec<Option<u8>> = gauges
            .iter()
            .filter_map(|gauge| match gauge.reading {
                Reading::Percent(percent) => Some(percent),
                Reading::Traffic(_) => None,
            })
            .collect();
        if bars.is_empty() {
            // An empty bar, so there is still something to click.
            bars.push(None);
        }
        let mut image = Image::new(size, size, ink);
        let slot = size as f32 / bars.len() as f32;
        for (i, percent) in bars.into_iter().enumerate() {
            let left = slot * i as f32;
            let bounds = [left + slot * 0.15, 0.0, left + slot * 0.85, size as f32];
            draw_bar(&mut image, bounds, percent);
        }
        image
    }

    fn text_width(&self, text: &str, size: f32) -> f32 {
        let font = self.font.as_scaled(PxScale::from(size));
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    /// Text and its size, ending at `right`. All in points.
    fn text_right(&self, canvas: &mut Canvas, (text, size): (&str, f32), at: [f32; 2]) {
        let [right, baseline, ..] = canvas.pixels([at[0], at[1], 0.0, 0.0]);
        let size = size * canvas.scale;
        let scale = PxScale::from(size);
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

fn draw_bar(image: &mut Image, bounds: [f32; 4], percent: Option<u8>) {
    let [left, top, right, bottom] = bounds.map(|v| v.round() as i32);
    image.fill([left, top, right, bottom], TRACK_ALPHA);
    let filled = (bottom - top) as f32 * f32::from(percent.unwrap_or(0)) / 100.0;
    image.fill([left, bottom - filled.round() as i32, right, bottom], 255);
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: GaugeStyle = GaugeStyle {
        height: 44,
        scale: 2.0,
        ink: [255, 255, 255],
    };

    fn opaque(image: &Image) -> usize {
        image.rgba.chunks(4).filter(|p| p[3] == 255).count()
    }

    #[test]
    fn traffic_text_fits_its_column() {
        let renderer = GaugeRenderer::new().unwrap();
        let widest = ["999 KB/s", "99.9 MB/s", "888 MB/s"];
        for (arrow, rate) in ARROWS.iter().flat_map(|a| widest.map(|r| (a, r))) {
            let width =
                renderer.text_width(arrow, RATE_SIZE) + renderer.text_width(rate, RATE_SIZE);
            assert!(width < RATE_WIDTH, "{arrow} {rate} is {width} wide");
        }
        for arrow in ARROWS {
            let glyph = renderer.font.glyph_id(arrow.chars().next().unwrap());
            assert_ne!(glyph.0, 0, "the font has no {arrow}");
        }
    }

    #[test]
    fn an_icon_without_percentages_is_not_blank() {
        let renderer = GaugeRenderer::new().unwrap();
        let icon = renderer.icon(&[Gauge::traffic("NET", None)], 16, [0; 3]);
        assert!(icon.rgba.chunks(4).any(|p| p[3] > 0));
    }

    #[test]
    fn strip_width_does_not_depend_on_values() {
        let renderer = GaugeRenderer::new().unwrap();
        let width = |p| renderer.strip(&[Gauge::percent("CPU", p)], STYLE).width;
        assert_eq!(width(None), width(Some(5.0)));
        assert_eq!(width(Some(5.0)), width(Some(100.0)));
    }

    #[test]
    fn strip_text_stays_inside_its_column_at_full_load() {
        let renderer = GaugeRenderer::new().unwrap();
        let image = renderer.strip(&[Gauge::percent("CPU", Some(100.0))], STYLE);
        let edge = (EDGE * STYLE.scale) as u32 - 1;
        let spilled = (0..image.height)
            .flat_map(|y| (0..edge).map(move |x| (y * image.width + x) as usize * 4 + 3))
            .any(|at| image.rgba[at] > 0);
        assert!(!spilled);
    }

    #[test]
    fn icon_bar_fills_with_the_value() {
        let renderer = GaugeRenderer::new().unwrap();
        let filled = |p| opaque(&renderer.icon(&[Gauge::percent("CPU", p)], 20, [0; 3]));
        assert_eq!(filled(None), 0);
        assert_eq!(filled(Some(50.0)) * 2, filled(Some(100.0)));
    }
}

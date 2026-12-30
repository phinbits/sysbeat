//! The pixels gauges are drawn into.

/// Straight-alpha RGBA rows, top down.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A color and how much of it, as drawn into one pixel.
pub(crate) type Ink = [u8; 4];

pub(crate) fn ink([r, g, b]: [u8; 3], alpha: u8) -> Ink {
    [r, g, b, alpha]
}

impl Image {
    pub(crate) fn new(width: u32, height: u32, rgb: [u8; 3]) -> Self {
        let rgba = ink(rgb, 0).repeat((width * height) as usize);
        Self {
            width,
            height,
            rgba,
        }
    }

    /// The stronger of what is there and `ink` stays.
    pub(crate) fn cover(&mut self, x: i32, y: i32, ink: Ink) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        if ink[3] > self.rgba[at + 3] {
            self.rgba[at..at + 4].copy_from_slice(&ink);
        }
    }

    /// The part of a box with rounded corners that is in `clip`.
    pub(crate) fn fill_box(&mut self, shape: Frame, clip: [i32; 4], [r, g, b, alpha]: Ink) {
        let [left, top, right, bottom] = clip;
        for y in top..bottom {
            for x in left..right {
                let covered = shape.coverage(x, y) * f32::from(alpha);
                self.cover(x, y, [r, g, b, covered.round() as u8]);
            }
        }
    }

    pub(crate) fn fill(&mut self, [left, top, right, bottom]: [i32; 4], ink: Ink) {
        for y in top..bottom {
            for x in left..right {
                self.cover(x, y, ink);
            }
        }
    }

    /// A disk in `back`, of which `part`, clockwise from the top, is in `front`.
    pub(crate) fn pie(&mut self, disk: Disk, part: f32, [back, front]: [Ink; 2]) {
        let Disk { center, radius } = disk;
        let [left, top] = center.map(|c| (c - radius).floor() as i32);
        let [right, bottom] = center.map(|c| (c + radius).ceil() as i32);
        for y in top..bottom {
            for x in left..right {
                let [empty, full] = disk.samples((x, y), part);
                let weight = |ink: Ink, count: u32| u32::from(ink[3]) * count;
                let [a, b] = [weight(back, empty), weight(front, full)];
                if a + b == 0 {
                    continue;
                }
                // A pixel on the edge of the filled part has some of both colors.
                let mix = |i: usize| {
                    let both = u32::from(back[i]) * a + u32::from(front[i]) * b;
                    (both / (a + b)) as u8
                };
                let alpha = ((a + b) / (SAMPLES * SAMPLES)) as u8;
                self.cover(x, y, [mix(0), mix(1), mix(2), alpha]);
            }
        }
    }
}

/// Points a side that a pixel is looked at, to smooth a round edge.
const SAMPLES: u32 = 4;

/// Where a pie is, in pixels.
#[derive(Clone, Copy)]
pub(crate) struct Disk {
    pub center: [f32; 2],
    pub radius: f32,
}

impl Disk {
    /// How many of a pixel's samples are in the empty and in the filled part.
    fn samples(self, (x, y): (i32, i32), part: f32) -> [u32; 2] {
        let mut counts = [0; 2];
        for i in 0..SAMPLES * SAMPLES {
            let at = |step: u32| (step as f32 + 0.5) / SAMPLES as f32;
            let dx = x as f32 + at(i % SAMPLES) - self.center[0];
            let dy = y as f32 + at(i / SAMPLES) - self.center[1];
            if dx.hypot(dy) > self.radius {
                continue;
            }
            // In turns, from 0 at the top.
            let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
            counts[usize::from(turn < part)] += 1;
        }
        counts
    }
}

/// What is behind a bar or a chart, in pixels.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub bounds: [i32; 4],
    pub radius: f32,
}

impl Frame {
    /// How much of a pixel is inside, from 0 to 1.
    pub(crate) fn coverage(self, x: i32, y: i32) -> f32 {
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

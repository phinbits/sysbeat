use rune::{Color, LineCap, Shape};
use sysbeat_core::History;

use crate::popup::Paint;

const INSET: f32 = 2.0;
const STROKE: f32 = 1.5;

/// `[age, value]`, both 0 to 1: age 1 is now, so a short history fills in from the right.
pub type Points = Vec<[f32; 2]>;

pub struct Series {
    pub points: Points,
    pub color: Color,
    /// Shades the area below the line.
    pub filled: bool,
}

/// A point per reading in `history` whose `level`, from its two, is known. In percent.
pub fn points(history: &History, level: impl Fn([Option<f32>; 2]) -> Option<f32>) -> Points {
    let slots = (history.capacity().max(2) - 1) as f32;
    let missing = history.capacity() - history.iter().len();
    let levels = history.iter().enumerate();
    levels
        .filter_map(|(i, levels)| {
            let value = (level(levels)? / 100.0).clamp(0.0, 1.0);
            Some([(missing + i) as f32 / slots, value])
        })
        .collect()
}

/// Upright bars side by side, for values in percent.
pub fn bars(levels: &[f32], [w, h]: [f32; 2], paint: Paint) -> Shape {
    const GAP: f32 = 3.0;
    let count = levels.len().max(1) as f32;
    let width = ((w + GAP) / count - GAP).max(1.0);
    let bar = |shape: Shape, i: usize, (height, color): (f32, Color)| {
        let left = i as f32 * (w + GAP) / count;
        let (right, top) = (left + width, h - height);
        shape.fill(
            vec![[left, top], [right, top], [right, h], [left, h]],
            color,
        )
    };
    levels
        .iter()
        .enumerate()
        .fold(Shape::new(), |shape, (i, level)| {
            let shape = bar(shape, i, (h, paint.theme.control_track));
            let height = h * (level / 100.0).clamp(0.0, 1.0);
            bar(shape, i, (height, paint.accent))
        })
}

pub fn shape(series: &[Series], [w, h]: [f32; 2]) -> Shape {
    let mut shape = Shape::new();
    for Series {
        points,
        color,
        filled,
    } in series
    {
        let line: Points = points
            .iter()
            .map(|[x, y]| [x * w, h - INSET - y * (h - 2.0 * INSET)])
            .collect();
        let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else {
            continue;
        };
        if line.len() == 1 {
            let start = [last[0] - 1.0, last[1]];
            shape = shape.line(start, last, STROKE, LineCap::Round, *color);
            continue;
        }
        if *filled {
            let mut area = line.clone();
            area.extend([[last[0], h], [first[0], h]]);
            shape = shape.fill(area, Color { a: 0.22, ..*color });
        }
        shape = shape.stroke(line, STROKE, *color);
    }
    shape
}

#[cfg(test)]
mod tests {
    use sysbeat_core::Reading;

    use super::*;

    #[test]
    fn a_short_history_is_drawn_against_the_right_edge() {
        let mut history = History::new(5);
        for percent in [None, Some(50.0)] {
            history.push(&Reading::percent(percent));
        }
        assert_eq!(points(&history, |levels| levels[0]), [[1.0, 0.5]]);
    }
}

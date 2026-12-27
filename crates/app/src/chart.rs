use rune::{Color, LineCap, Shape};
use sysbeat_core::{History, Sample};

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

pub fn points(history: &History, value: impl Fn(&Sample) -> Option<f32>) -> Points {
    let slots = (history.capacity().max(2) - 1) as f32;
    let missing = history.capacity() - history.iter().count();
    history
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some([(missing + i) as f32 / slots, value(s)?.clamp(0.0, 1.0)]))
        .collect()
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
    use super::*;

    #[test]
    fn a_short_history_is_drawn_against_the_right_edge() {
        let mut history = History::new(5);
        for cpu_percent in [None, Some(50.0)] {
            history.push(Sample {
                cpu_percent,
                ..Sample::default()
            });
        }
        let points = points(&history, |s| Some(s.cpu_percent? / 100.0));
        assert_eq!(points, [[1.0, 0.5]]);
    }
}

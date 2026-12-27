use std::collections::VecDeque;

use crate::{Module, Reading, Unit};

/// Bytes per second a chart of rates spans at least, so that idle chatter stays flat.
const QUIET: f32 = 10.0 * 1024.0;

/// The newest levels of one module, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    levels: VecDeque<[Option<f32>; 2]>,
    capacity: usize,
}

impl History {
    /// Takes room only as it fills up.
    pub fn new(capacity: usize) -> Self {
        Self {
            levels: VecDeque::new(),
            capacity,
        }
    }

    pub fn push(&mut self, reading: &Reading) {
        if self.levels.len() == self.capacity {
            self.levels.pop_front();
        }
        self.levels.push_back(reading.levels);
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = [Option<f32>; 2]> + ExactSizeIterator {
        self.levels.iter().copied()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The highest of either rate.
    pub fn peak(&self) -> f32 {
        self.iter().flatten().flatten().fold(QUIET, f32::max)
    }

    /// A percentage per reading, the newest first. Rates are in percent of the busiest moment.
    pub fn newest(&self, module: Module) -> impl Iterator<Item = Option<f32>> {
        let peak = match module.unit {
            Unit::Percent => 100.0,
            Unit::Rate => self.peak(),
        };
        self.iter().rev().map(move |levels| {
            let level = match module.unit {
                Unit::Percent => levels[0],
                Unit::Rate => levels.into_iter().flatten().reduce(f32::max),
            };
            Some(level? / peak * 100.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_when_full() {
        let mut history = History::new(2);
        for percent in [1.0, 2.0, 3.0] {
            history.push(&Reading::percent(Some(percent)));
        }
        let newest: Vec<_> = history.newest(Module::CPU).collect();
        assert_eq!(newest, [Some(3.0), Some(2.0)]);
    }

    #[test]
    fn rates_are_measured_against_the_busiest_moment() {
        let mut history = History::new(3);
        for levels in [[Some(5e4), Some(1e5)], [Some(2e4), Some(0.0)]] {
            history.push(&Reading {
                levels,
                ..Reading::default()
            });
        }
        let newest: Vec<_> = history.newest(Module::NETWORK).collect();
        assert_eq!(newest, [Some(20.0), Some(100.0)]);
    }
}

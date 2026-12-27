use std::collections::VecDeque;

use crate::Sample;

/// The newest samples, oldest first.
#[derive(Clone, Debug)]
pub struct History {
    samples: VecDeque<Sample>,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn push(&mut self, sample: Sample) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn latest(&self) -> Option<&Sample> {
        self.samples.back()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Sample> {
        self.samples.iter()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_when_full() {
        let mut history = History::new(2);
        for used in 1..=3 {
            history.push(Sample {
                memory_used: used,
                ..Sample::default()
            });
        }
        let used: Vec<u64> = history.iter().map(|s| s.memory_used).collect();
        assert_eq!(used, [2, 3]);
        assert_eq!(history.latest().map(|s| s.memory_used), Some(3));
    }
}

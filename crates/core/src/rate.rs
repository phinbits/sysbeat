use std::collections::HashMap;
use std::hash::Hash;
use std::time::Instant;

/// Turns pairs of ever-growing byte counters, one pair per device, into bytes per second.
pub struct RateMeter<K> {
    last: Option<(Instant, HashMap<K, [u64; 2]>)>,
}

impl<K: Eq + Hash> RateMeter<K> {
    pub fn new() -> Self {
        Self { last: None }
    }

    /// The summed rates since the previous call. `None` the first time. A device that is new, or
    /// whose counter went backwards, adds nothing until the next call.
    pub fn update(
        &mut self,
        now: Instant,
        counters: impl IntoIterator<Item = (K, [u64; 2])>,
    ) -> Option<[f64; 2]> {
        let counters: HashMap<K, [u64; 2]> = counters.into_iter().collect();
        let mut sums = [0u64; 2];
        let Some((before, old)) = self.last.take() else {
            self.last = Some((now, counters));
            return None;
        };
        let seconds = now.duration_since(before).as_secs_f64();
        for (device, new) in &counters {
            if let Some(old) = old.get(device) {
                for i in 0..2 {
                    sums[i] += new[i].saturating_sub(old[i]);
                }
            }
        }
        self.last = Some((now, counters));
        (seconds > 0.0).then(|| sums.map(|bytes| bytes as f64 / seconds))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn sums_devices_seen_twice() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut meter = RateMeter::new();
        assert_eq!(meter.update(at(0), [("a", [100, 10])]), None);
        let next = [("a", [300, 30]), ("b", [9999, 9999])];
        assert_eq!(meter.update(at(2), next), Some([100.0, 10.0]));
        let reset = [("a", [0, 0]), ("b", [10001, 9999])];
        assert_eq!(meter.update(at(4), reset), Some([1.0, 0.0]));
    }
}

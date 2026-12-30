use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::{Module, Reading};

/// How long a reading must stay past its limit, so that a short spike says nothing.
const HOLD: Duration = Duration::from_secs(10);
/// How many points a reading must retreat before the same alert can come again.
const RETREAT: f32 = 5.0;

/// One gauge's readings: a module, or one of the bars a plugin reports.
pub type Gauged = (Module, usize);

/// Decides when a reading past its limit is worth telling the user, once each time.
#[derive(Default)]
pub struct Alerts {
    states: HashMap<Gauged, State>,
}

enum State {
    Past {
        since: Instant,
    },
    /// About being past this limit.
    Told(u8),
}

impl Alerts {
    /// The gauges to tell about now, of these with their limits in percent. One whose level isn't
    /// known now, as while the user is away, isn't told about again once it is.
    pub fn check<'a>(
        &mut self,
        readings: impl IntoIterator<Item = (Gauged, u8, Option<&'a Reading>)>,
        now: Instant,
    ) -> Vec<Gauged> {
        let mut old = std::mem::take(&mut self.states);
        let mut due = Vec::new();
        for (gauge, limit, reading) in readings {
            let module = gauge.0;
            let Some(reading) = reading.filter(|r| module.percent(r).is_some()) else {
                if let Some(State::Told(limit)) = old.remove(&gauge) {
                    self.states.insert(gauge, State::Told(limit));
                }
                continue;
            };
            let excess = excess(module, limit, reading);
            let state = match (old.remove(&gauge), excess) {
                (Some(State::Told(told)), Some(excess))
                    if excess >= 0.0 || told == limit && excess > -RETREAT =>
                {
                    State::Told(limit)
                }
                (Some(State::Past { since }), Some(excess)) if excess >= 0.0 => {
                    if now.duration_since(since) >= HOLD {
                        due.push(gauge);
                        State::Told(limit)
                    } else {
                        State::Past { since }
                    }
                }
                (None, Some(excess)) if excess >= 0.0 => State::Past { since: now },
                _ => continue,
            };
            self.states.insert(gauge, state);
        }
        due
    }
}

/// How far the reading is past the limit.
fn excess(module: Module, limit: u8, reading: &Reading) -> Option<f32> {
    let excess = module.percent(reading)? - f32::from(limit);
    let below = module.alert.as_ref()?.below;
    (!reading.calm).then_some(if below { -excess } else { excess })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(percent: f32) -> Reading {
        Reading::percent(Some(percent))
    }

    #[test]
    fn tells_once_after_a_while_and_again_after_a_retreat() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, percent| {
            let now = start + Duration::from_secs(seconds);
            alerts.check([((Module::CPU, 0), 90, Some(&cpu(percent)))], now)
        };
        assert!(at(0, 95.0).is_empty());
        assert!(at(9, 95.0).is_empty());
        assert_eq!(at(10, 95.0), [(Module::CPU, 0)]);
        assert!(at(30, 95.0).is_empty());
        assert!(at(32, 87.0).is_empty());
        assert!(at(60, 95.0).is_empty());
        assert!(at(62, 80.0).is_empty());
        assert!(at(64, 95.0).is_empty());
        assert_eq!(at(74, 95.0), [(Module::CPU, 0)]);
    }

    #[test]
    fn a_new_limit_is_told_about_too() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, limit, percent| {
            let now = start + Duration::from_secs(seconds);
            alerts.check([((Module::CPU, 0), limit, Some(&cpu(percent)))], now)
        };
        at(0, 80, 88.0);
        assert_eq!(at(10, 80, 88.0), [(Module::CPU, 0)]);
        assert!(at(12, 90, 88.0).is_empty());
        assert!(at(14, 90, 95.0).is_empty());
        assert_eq!(at(24, 90, 95.0), [(Module::CPU, 0)]);
        assert!(at(40, 80, 95.0).is_empty(), "told already");
    }

    #[test]
    fn a_dip_starts_the_wait_over() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        for (seconds, percent) in [(0, 95.0), (8, 50.0), (9, 95.0), (18, 95.0)] {
            let now = start + Duration::from_secs(seconds);
            assert!(
                alerts
                    .check([((Module::CPU, 0), 90, Some(&cpu(percent)))], now)
                    .is_empty()
            );
        }
    }

    #[test]
    fn a_gap_starts_the_wait_over_but_tells_nothing_twice() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, reading: Option<Reading>| {
            let now = start + Duration::from_secs(seconds);
            alerts.check([((Module::CPU, 0), 90, reading.as_ref())], now)
        };
        assert!(at(0, Some(cpu(95.0))).is_empty());
        assert!(at(2, None).is_empty());
        assert!(at(60, Some(cpu(95.0))).is_empty());
        assert_eq!(at(70, Some(cpu(95.0))), [(Module::CPU, 0)]);
        assert!(at(72, None).is_empty());
        assert!(at(90, Some(Reading::percent(None))).is_empty());
        assert!(at(92, Some(cpu(95.0))).is_empty());
        assert!(at(110, Some(cpu(95.0))).is_empty());
    }

    #[test]
    fn a_low_battery_only_matters_in_use() {
        let past = |calm| {
            let reading = Reading {
                calm,
                ..Reading::percent(Some(15.0))
            };
            excess(Module::BATTERY, 20, &reading)
        };
        assert_eq!(past(false), Some(5.0));
        assert_eq!(past(true), None);
    }
    #[test]
    fn each_gauge_of_a_module_is_told_about_once() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, levels: [f32; 2]| {
            let now = start + Duration::from_secs(seconds);
            let readings = levels.map(cpu);
            let gauges = readings.iter().enumerate();
            alerts.check(gauges.map(|(i, r)| ((Module::CPU, i), 90, Some(r))), now)
        };
        at(0, [95.0, 10.0]);
        assert_eq!(at(10, [95.0, 10.0]), [(Module::CPU, 0)]);
        at(12, [95.0, 95.0]);
        assert_eq!(at(22, [95.0, 95.0]), [(Module::CPU, 1)]);
    }
}

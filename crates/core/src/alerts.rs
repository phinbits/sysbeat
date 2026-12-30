use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::{Module, Reading};

/// How long a reading must stay past its limit, so that a short spike says nothing.
const HOLD: Duration = Duration::from_secs(10);
/// How many points a reading must retreat before the same alert can come again.
const RETREAT: f32 = 5.0;

/// One gauge's readings: a module, or one of the bars a plugin reports.
pub type Gauged = (Module, usize);

/// The percentages one gauge alerts at, any number of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlertAt(u128);

impl AlertAt {
    pub fn has(self, level: u8) -> bool {
        level < 128 && self.0 >> level & 1 == 1
    }

    /// Only from 1 to 99 is a level.
    pub fn set(&mut self, level: u8, on: bool) {
        if (1..=99).contains(&level) {
            let bit = 1 << level;
            self.0 = if on { self.0 | bit } else { self.0 & !bit };
        }
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Lowest first.
    pub fn iter(self) -> impl Iterator<Item = u8> + Clone {
        (1..=99).filter(move |level| self.has(*level))
    }
}

impl FromIterator<u8> for AlertAt {
    fn from_iter<I: IntoIterator<Item = u8>>(levels: I) -> Self {
        let mut at = Self::default();
        levels.into_iter().for_each(|level| at.set(level, true));
        at
    }
}

/// Decides when a reading past a level is worth telling the user, once each time and level.
#[derive(Default)]
pub struct Alerts {
    states: HashMap<Gauged, Vec<(u8, State)>>,
}

#[derive(Clone, Copy)]
enum State {
    Past { since: Instant },
    Told,
}

impl Alerts {
    /// The gauges to tell about now, of these with their levels in percent, each once however many
    /// of its levels are due. One whose reading isn't known now, as while the user is away, isn't
    /// told about again once it is. Nor is one whose level was turned off and on again, unless it
    /// wasn't read without one: what it did then isn't known.
    pub fn check<'a>(
        &mut self,
        readings: impl IntoIterator<Item = (Gauged, AlertAt, Option<&'a Reading>)>,
        now: Instant,
    ) -> Vec<Gauged> {
        let mut old = std::mem::take(&mut self.states);
        let mut due = Vec::new();
        for (gauge, at, reading) in readings {
            let mut states = old.remove(&gauge).unwrap_or_default();
            let module = gauge.0;
            match reading.filter(|r| module.percent(r).is_some()) {
                Some(reading) => {
                    let (next, tell) = advance(&states, (module, at, reading), now);
                    states = next;
                    due.extend(tell.then_some(gauge));
                }
                // One that only failed was read all the same.
                None if reading.is_none() && at.is_empty() => states.clear(),
                None => states.retain(|(_, state)| matches!(state, State::Told)),
            }
            if !states.is_empty() {
                self.states.insert(gauge, states);
            }
        }
        due
    }

    /// Whether anything of the gauge is kept for the next `check`, also without any level on.
    pub fn remembers(&self, gauge: Gauged) -> bool {
        self.states.contains_key(&gauge)
    }
}

/// What each level of one gauge is at with this reading, and whether to tell about the gauge.
fn advance(
    old: &[(u8, State)],
    (module, at, reading): (Module, AlertAt, &Reading),
    now: Instant,
) -> (Vec<(u8, State)>, bool) {
    let below = module.alert.as_ref().is_some_and(|alert| alert.below);
    let was = |level: u8| old.iter().find(|(l, _)| *l == level).map(|(_, s)| *s);
    let mut levels: Vec<u8> = (1..=99)
        .filter(|level| at.has(*level) || was(*level).is_some())
        .collect();
    // The most serious first, as telling about it says the others too.
    if !below {
        levels.reverse();
    }
    let mut states = Vec::new();
    let mut tell = false;
    for level in &levels {
        let Some(excess) = excess(module, *level, reading) else {
            continue;
        };
        let state = match was(*level) {
            Some(State::Told) if excess > -RETREAT => State::Told,
            Some(State::Told) => continue,
            _ if !at.has(*level) || excess < 0.0 => continue,
            past => {
                let since = match past {
                    Some(State::Past { since }) => since,
                    _ => now,
                };
                // Only more serious ones are in `states` yet.
                if states.iter().any(|(_, s)| matches!(s, State::Told)) {
                    State::Told
                } else if now.duration_since(since) >= HOLD {
                    tell = true;
                    State::Told
                } else {
                    State::Past { since }
                }
            }
        };
        states.push((*level, state));
    }
    (states, tell)
}

/// How far the reading is past the level.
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

    fn at_90() -> AlertAt {
        AlertAt::from_iter([90])
    }

    #[test]
    fn tells_once_after_a_while_and_again_after_a_retreat() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, percent| {
            let now = start + Duration::from_secs(seconds);
            alerts.check([((Module::CPU, 0), at_90(), Some(&cpu(percent)))], now)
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
            let levels = AlertAt::from_iter([limit]);
            alerts.check([((Module::CPU, 0), levels, Some(&cpu(percent)))], now)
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
                    .check([((Module::CPU, 0), at_90(), Some(&cpu(percent)))], now)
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
            alerts.check([((Module::CPU, 0), at_90(), reading.as_ref())], now)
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
            alerts.check(
                gauges.map(|(i, r)| ((Module::CPU, i), at_90(), Some(r))),
                now,
            )
        };
        at(0, [95.0, 10.0]);
        assert_eq!(at(10, [95.0, 10.0]), [(Module::CPU, 0)]);
        at(12, [95.0, 95.0]);
        assert_eq!(at(22, [95.0, 95.0]), [(Module::CPU, 1)]);
    }

    /// What is told at each of these seconds, with these levels on and this reading.
    fn told(module: Module, steps: &[(u64, &[u8], f32)]) -> Vec<u64> {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut told = Vec::new();
        for (seconds, levels, percent) in steps {
            let at = AlertAt::from_iter(levels.iter().copied());
            let now = start + Duration::from_secs(*seconds);
            let due = alerts.check([((module, 0), at, Some(&cpu(*percent)))], now);
            assert!(due.len() <= 1);
            told.extend(due.first().map(|_| *seconds));
        }
        told
    }

    #[test]
    fn each_level_is_told_about_once_and_again_after_its_own_retreat() {
        let all: &[u8] = &[80, 90];
        let steps = [
            (0, all, 85.0),
            (10, all, 85.0),
            (12, all, 95.0),
            (22, all, 95.0),
            (30, all, 83.0),
            (40, all, 83.0),
            // 90 retreated, 80 didn't.
            (42, all, 95.0),
            (52, all, 95.0),
        ];
        assert_eq!(told(Module::CPU, &steps), [10, 22, 52]);
    }

    #[test]
    fn levels_passed_at_once_give_one_message() {
        let all: &[u8] = &[80, 90, 95];
        let steps = [(0, all, 99.0), (10, all, 99.0), (30, all, 99.0)];
        assert_eq!(told(Module::CPU, &steps), [10]);
        let low: &[u8] = &[10, 20, 30];
        let steps = [(0, low, 5.0), (10, low, 5.0), (30, low, 5.0)];
        assert_eq!(told(Module::BATTERY, &steps), [10]);
    }

    #[test]
    fn turning_a_level_on_or_off_repeats_nothing() {
        let steps: [(u64, &[u8], f32); 9] = [
            (0, &[90], 92.0),
            (10, &[90], 92.0),
            // A less serious one says nothing new.
            (20, &[80, 90], 92.0),
            (40, &[80], 92.0),
            (60, &[], 92.0),
            (80, &[90], 92.0),
            (100, &[90], 92.0),
            // A more serious one does.
            (102, &[90, 91], 92.0),
            (112, &[90, 91], 92.0),
        ];
        assert_eq!(told(Module::CPU, &steps), [10, 112]);
        // A falling level: told at 10, so 20 says nothing new.
        let steps: [(u64, &[u8], f32); 3] =
            [(0, &[10], 8.0), (10, &[10], 8.0), (30, &[10, 20], 8.0)];
        assert_eq!(told(Module::BATTERY, &steps), [10]);
    }

    #[test]
    fn a_level_turned_off_is_forgotten_once_its_gauge_is_not_read() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, levels: AlertAt, reading: Option<Reading>| {
            let now = start + Duration::from_secs(seconds);
            let due = alerts.check([((Module::CPU, 0), levels, reading.as_ref())], now);
            (due.len(), alerts.remembers((Module::CPU, 0)))
        };
        at(0, at_90(), Some(cpu(95.0)));
        assert_eq!(at(10, at_90(), Some(cpu(95.0))), (1, true));
        assert_eq!(at(12, AlertAt::default(), None), (0, false));
        at(60, at_90(), Some(cpu(95.0)));
        assert_eq!(at(70, at_90(), Some(cpu(95.0))), (1, true));
    }

    #[test]
    fn a_level_turned_off_is_kept_in_mind_through_a_failed_reading() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        let mut at = |seconds, levels: AlertAt, reading: Reading| {
            let now = start + Duration::from_secs(seconds);
            alerts
                .check([((Module::CPU, 0), levels, Some(&reading))], now)
                .len()
        };
        at(0, at_90(), cpu(95.0));
        assert_eq!(at(10, at_90(), cpu(95.0)), 1);
        assert_eq!(at(12, AlertAt::default(), Reading::percent(None)), 0);
        at(14, at_90(), cpu(95.0));
        assert_eq!(at(60, at_90(), cpu(95.0)), 0);
    }

    #[test]
    fn a_level_is_from_1_to_99() {
        let at = AlertAt::from_iter([0, 100, 200, 99, 1]);
        assert_eq!(at.iter().collect::<Vec<_>>(), [1, 99]);
        assert!(!at.has(200));
    }
}

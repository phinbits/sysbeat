use std::error::Error;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use sysbeat_core::{Gauge, History, Module, Sample, Sampler};

use crate::settings::Settings;

/// What the sampler thread writes, and the popup reads and configures.
#[derive(Clone)]
pub struct Monitor(Arc<Shared>);

struct Shared {
    state: Mutex<State>,
    /// Signalled when `settings` change.
    changed: Condvar,
}

struct State {
    history: History,
    settings: Settings,
}

impl Monitor {
    pub fn new(settings: Settings) -> Self {
        let state = Mutex::new(State {
            history: History::new(settings.history_len()),
            settings,
        });
        Self(Arc::new(Shared {
            state,
            changed: Condvar::new(),
        }))
    }

    pub fn history(&self) -> History {
        self.lock().history.clone()
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// Takes effect at once. A new interval starts a new history, whose samples it spaces.
    pub fn apply(&self, settings: Settings) {
        let mut state = self.lock();
        if settings.interval != state.settings.interval {
            state.history = History::new(settings.history_len());
        }
        state.settings = settings;
        self.0.changed.notify_all();
    }

    pub fn gauges(&self) -> Vec<Gauge> {
        let state = self.lock();
        let sample = state.history.latest().copied().unwrap_or_default();
        gauges(&state.settings, &sample)
    }

    /// Samples for as long as the process lives, calling `on_change` with the gauges to show.
    pub fn start(
        self,
        on_change: impl Fn(Vec<Gauge>) + Send + 'static,
    ) -> Result<(), Box<dyn Error>> {
        let mut sampler = Sampler::new()?;
        std::thread::Builder::new()
            .name("sampler".into())
            .spawn(move || {
                loop {
                    let sample = sampler.read();
                    self.lock().history.push(sample);
                    on_change(self.gauges());
                    self.wait(Instant::now(), &sample, &on_change);
                }
            })?;
        Ok(())
    }

    /// Returns when the next sample is due, showing `last` again if the settings change first.
    fn wait(&self, sampled_at: Instant, last: &Sample, on_change: &impl Fn(Vec<Gauge>)) {
        let mut state = self.lock();
        let mut shown = state.settings.shown.clone();
        loop {
            let due = sampled_at + state.settings.interval;
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let waited = self.0.changed.wait_timeout(state, left);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
            if state.settings.shown != shown {
                shown = state.settings.shown.clone();
                let gauges = gauges(&state.settings, last);
                drop(state);
                on_change(gauges);
                state = self.lock();
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Never empty, or there would be nothing left to click.
fn gauges(settings: &Settings, sample: &Sample) -> Vec<Gauge> {
    let is_shown = |m: &Module| settings.shown.contains(m) && m.exists(sample);
    let mut shown: Vec<Module> = Module::ALL.into_iter().filter(is_shown).collect();
    if shown.is_empty() {
        shown.push(Module::Cpu);
    }
    shown.into_iter().map(|m| m.gauge(sample)).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn labels(shown: &[Module]) -> Vec<&'static str> {
        let settings = Settings {
            shown: shown.to_vec(),
            ..Settings::default()
        };
        let gauges = gauges(&settings, &Sample::default());
        gauges.into_iter().map(|g| g.label).collect()
    }

    #[test]
    fn gauges_keep_display_order_and_are_never_empty() {
        assert_eq!(labels(&[Module::Network, Module::Gpu]), ["GPU", "NET"]);
        assert_eq!(labels(&[Module::Battery]), ["CPU"]);
    }

    #[test]
    fn only_a_new_interval_restarts_the_history() {
        let monitor = Monitor::new(Settings::default());
        monitor.lock().history.push(Sample::default());
        let mut settings = monitor.settings();
        settings.toggle(Module::Gpu);
        monitor.apply(settings.clone());
        assert_eq!(monitor.history().iter().count(), 1);
        settings.interval = Duration::from_secs(1);
        monitor.apply(settings);
        assert_eq!(monitor.history().iter().count(), 0);
        assert_eq!(monitor.history().capacity(), 121);
    }
}

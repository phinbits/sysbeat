//! Passes readings on to the meters of modules that use others.

use std::time::{Duration, Instant};

use sysbeat_core::{Module, Used};

use super::{Round, Worker};
use crate::settings::Choice;

/// How long the first readings are waited for. A usage module may take most of it.
pub(super) const FIRST_WAIT: Duration = Duration::from_secs(30);

impl Worker {
    pub(super) fn hand(&mut self, module: Module, round: &Round) {
        if module.uses.is_empty() {
            return;
        }
        let on = |key: &str| {
            let mut choices = round.settings.modules.iter();
            let choice = choices.find(|c| c.module.key == key)?;
            choice.enabled.then_some(choice)
        };
        let used = module.uses.iter().filter_map(|k| Some(on(k)?.module));
        if !self.may_hand(module, round.now, used) {
            return;
        }
        let used: Vec<Used> = {
            let state = self.monitor.lock();
            // As the module reported it, whatever shows of it.
            let reading = |choice: &Choice| {
                let module = choice.module;
                Some((module, state.data.get(&module)?.reading.clone()))
            };
            let used = module.uses.iter();
            used.map(|key| (*key, on(key).and_then(reading))).collect()
        };
        let Some(running) = self.running.get_mut(&module) else {
            return;
        };
        if let Some(meter) = &mut running.meter {
            meter.hand(&used);
            running.handed = true;
        }
    }

    /// Not before every used module that is on was read, so that a command that runs seldom doesn't
    /// start with nothing.
    fn may_hand(&self, module: Module, now: Instant, mut on: impl Iterator<Item = Module>) -> bool {
        let Some(user) = self.running.get(&module) else {
            return false;
        };
        user.handed
            || now.saturating_duration_since(user.started_at) >= FIRST_WAIT
            || on.all(|used| self.has_read(used))
    }

    /// One that can't be started has nothing to wait for.
    fn has_read(&self, module: Module) -> bool {
        let Some(running) = self.running.get(&module) else {
            return false;
        };
        let state = self.monitor.lock();
        let pending = state.data.get(&module).is_none_or(|d| d.reading.pending);
        running.meter.is_none() || running.read_at.is_some() && !pending
    }
}

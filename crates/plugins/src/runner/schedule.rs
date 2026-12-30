//! When the command runs next: the chosen interval after it ended, sooner after a failure
//! (`recent::wait`), or at once when its options change. A change of the
//! interval alone runs nothing that isn't due by the new one.

use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use sysbeat_core::Picked;

use super::{Shared, State};
use crate::declared;
use crate::manifest::Manifest;
use crate::recent::{self, Variables};

impl Shared {
    /// Takes what is chosen for the options and the interval. A first run waits for this.
    pub(super) fn configure(&self, manifest: &Manifest, (picked, every): (Picked, Duration)) {
        let options = declared::variables(&manifest.options, picked);
        let mut state = self.lock();
        let repaced = std::mem::replace(&mut state.every, every) != every;
        if state.options.as_ref() == Some(&options) {
            if repaced {
                // The patience changed with it, so it counts from now.
                state.heard_at = std::time::Instant::now();
                state.repace(manifest);
                self.stop.notify_all();
            }
            return;
        }
        if state.options.is_none() {
            state.resume(manifest, &options);
        } else {
            state.rerun(manifest);
        }
        state.options = Some(options);
        self.stop.notify_all();
    }

    /// Waits until it is time for a run. `None` once the meter is gone.
    pub(super) fn await_due(&self, manifest: &Manifest) -> Option<MutexGuard<'_, State>> {
        let mut state = self.lock();
        while !state.stopped {
            if !state.may_start(manifest) {
                let waited = self.stop.wait(state);
                state = waited.unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            let left = state.left(SystemTime::now());
            if left.is_zero() {
                return Some(state);
            }
            let waited = self.stop.wait_timeout(state, left.min(LONGEST_WAIT));
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        None
    }

    pub(super) fn schedule_next(&self, manifest: &Manifest) {
        let now = SystemTime::now();
        let mut state = self.lock();
        state.ended_at = Some(now);
        match state.ran_at.filter(|_| state.changed) {
            Some(ran_at) => state.due = ran_at.min(now) + manifest.floor(),
            None => state.pace(manifest, now),
        }
        state.changed = false;
    }
}

/// The clock is looked at this often, as it goes on while the computer sleeps.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

impl State {
    /// Whether a run that is due can start: something needs it, and all it gets is known.
    fn may_start(&self, manifest: &Manifest) -> bool {
        let fed = manifest.uses.is_empty() || self.input.is_some();
        !self.resting && self.options.is_some() && fed
    }

    /// Until the next run is due. A clock that was set back to before the last one counts as due.
    fn left(&self, now: SystemTime) -> Duration {
        match self.ended_at {
            Some(ended_at) if ended_at <= now => self.due.duration_since(now).unwrap_or_default(),
            _ => Duration::ZERO,
        }
    }

    /// Due after the run that ended then, as soon as what it said asks for.
    fn pace(&mut self, manifest: &Manifest, ended_at: SystemTime) {
        let wait = |last| recent::wait(manifest, last, self.every);
        self.due = ended_at + self.last.as_ref().map_or(self.every, wait);
    }

    /// Carries on where an earlier meter of the same command left off.
    pub(super) fn resume(&mut self, manifest: &Manifest, options: &Variables) {
        if let Some((news, left, ran_at)) = recent::recall(manifest, (options, self.every)) {
            self.last = Some(news.clone());
            self.news = Some(news);
            self.ran_at = Some(ran_at);
            self.ended_at = Some(ran_at);
            self.due = SystemTime::now() + left;
        }
    }

    /// Due by the new interval, unless a run is going or waits for other options.
    fn repace(&mut self, manifest: &Manifest) {
        if let Some(ended_at) = self
            .ended_at
            .filter(|_| self.child.is_none() && !self.changed)
        {
            self.pace(manifest, ended_at);
        }
    }

    /// Other options: now, or as soon as the least time between two runs has passed. A run that
    /// has such a time is let finish, so that what it asked for isn't asked for again.
    fn rerun(&mut self, manifest: &Manifest) {
        let floor = manifest.floor();
        self.changed = true;
        self.heard_at = std::time::Instant::now();
        if floor.is_zero() {
            self.news = None;
            self.kill();
            self.due = SystemTime::now();
        } else if self.child.is_none() {
            let soonest = self.ran_at.map_or_else(SystemTime::now, |at| at + floor);
            self.due = self.due.min(soonest);
        }
    }

    /// Whether what the run says is of options that were changed since.
    pub(super) fn is_stale(&self, manifest: &Manifest) -> bool {
        self.changed && manifest.floor().is_zero()
    }
}

#[cfg(test)]
mod tests;

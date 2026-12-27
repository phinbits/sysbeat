//! What the sampler thread writes, and the popup reads and configures.

use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sysbeat_core::{Gauge, History, Line, Look, Module, Reading};

use crate::facts::{Facts, Watch};
use crate::settings::{Choice, Settings};
use crate::worker::Worker;

#[derive(Clone)]
pub struct Monitor(Arc<Shared>);

struct Shared {
    state: Mutex<State>,
    /// Signalled when `requests` grows, and when the thread has stopped.
    changed: Condvar,
}

pub struct State {
    pub settings: Settings,
    pub view: View,
    /// The screen is locked or the displays are off.
    pub away: bool,
    /// What the profiles need to know, and what is known of it.
    pub facts: (Watch, Facts),
    /// Only of the modules that something needs, or did a moment ago.
    pub data: HashMap<Module, Data>,
    /// Counts the changes the sampler thread should act on at once.
    pub requests: u64,
    pub run: Run,
}

/// What the open popup shows of the modules.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    Nothing,
    Overview,
    Panel(Module),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    On,
    Stopping,
    Stopped,
}

/// What is known about one module.
#[derive(Clone, Debug, PartialEq)]
pub struct Data {
    pub reading: Reading,
    pub history: History,
    /// The lines of its open panel. `None` until read.
    pub details: Option<Vec<Line>>,
}

impl Data {
    pub fn new(capacity: usize) -> Self {
        Self {
            reading: Reading::default(),
            history: History::new(capacity),
            details: None,
        }
    }
}

/// Shows the gauges, and returns whether anyone can see them.
type ShowGauges = Box<dyn Fn(Vec<Gauge>, &Settings) -> bool + Send>;

/// What the sampler thread reports to.
pub struct Listener {
    pub on_gauges: ShowGauges,
    pub read_facts: Box<dyn Fn(Watch) -> Facts + Send>,
    /// Gets the facts that profiles depend on when they changed.
    pub on_facts: Box<dyn Fn(Facts) + Send>,
    /// The open popup has something new to show.
    pub on_view: Box<dyn Fn() + Send>,
    /// Gets a module past its limit, and its percentage.
    pub on_alert: Box<dyn Fn(Module, f32) + Send>,
}

impl Monitor {
    pub fn new(settings: Settings) -> Self {
        let state = Mutex::new(State {
            settings,
            view: View::Nothing,
            away: false,
            facts: Default::default(),
            data: HashMap::new(),
            requests: 0,
            run: Run::On,
        });
        Self(Arc::new(Shared {
            state,
            changed: Condvar::new(),
        }))
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// What the popup shows now, as far as it is known.
    pub fn viewed(&self) -> Vec<(Module, Data)> {
        let state = self.lock();
        let choices = state.settings.modules.iter();
        let viewed = choices.filter(|c| Need::for_view(c, state.view) > Need::Nothing);
        viewed
            .filter_map(|c| Some((c.module, state.data.get(&c.module)?.clone())))
            .collect()
    }

    /// Takes effect at once. A new interval starts new histories, whose readings it spaces.
    pub fn apply(&self, settings: Settings) {
        self.ask(|state| {
            if settings.interval != state.settings.interval {
                let capacity = settings.history_len();
                for data in state.data.values_mut() {
                    data.history = History::new(capacity);
                }
            }
            state.settings = settings;
        });
    }

    /// Reads what `view` shows, from now until the next call.
    pub fn look(&self, view: View) {
        if self.lock().view == view {
            return;
        }
        self.ask(|state| {
            state.view = view;
            for data in state.data.values_mut() {
                data.details = None;
            }
        });
    }

    pub fn watch(&self, facts: (Watch, Facts)) {
        if self.lock().facts != facts {
            self.ask(|state| state.facts = facts);
        }
    }

    /// While the user is away, only what is always read is.
    pub fn set_away(&self, away: bool) {
        self.ask(|state| state.away = away);
    }

    pub fn gauges(&self) -> Vec<Gauge> {
        let state = self.lock();
        let unknown = Data::new(0);
        let shown = state.settings.modules.iter().filter(|c| c.has_gauge());
        shown
            .map(|choice| {
                let data = state.data.get(&choice.module).unwrap_or(&unknown);
                let look = Look {
                    parts: choice.parts,
                    toggles: choice.toggles,
                    bars: state.settings.bars,
                };
                Gauge::new(choice.module, look, (&data.reading, &data.history))
            })
            .collect()
    }

    /// Samples until `stop`.
    pub fn start(self, listener: Listener) -> Result<(), Box<dyn Error>> {
        let worker = Worker::new(self, listener);
        std::thread::Builder::new()
            .name("sampler".into())
            .spawn(move || worker.run())?;
        Ok(())
    }

    /// Ends the thread, and with it the commands of plugins, which would outlive the app.
    pub fn stop(&self) {
        const PATIENCE: Duration = Duration::from_secs(1);
        self.ask(|state| state.run = Run::Stopping);
        let running = |state: &mut State| state.run != Run::Stopped;
        let state = self.lock();
        drop(self.0.changed.wait_timeout_while(state, PATIENCE, running));
    }

    pub fn stopped(&self) {
        self.lock().run = Run::Stopped;
        self.0.changed.notify_all();
    }

    fn ask(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.lock();
        change(&mut state);
        state.requests += 1;
        self.0.changed.notify_all();
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sleeps until there is a request after `answered`, or `timeout` passed.
    pub fn wait(&self, answered: u64, timeout: Option<Duration>) {
        let same = |state: &mut State| state.requests == answered;
        let state = self.lock();
        let changed = &self.0.changed;
        match timeout {
            Some(timeout) => drop(changed.wait_timeout_while(state, timeout, same)),
            None => drop(changed.wait_while(state, same)),
        }
    }
}

/// How much of a module something needs right now. Each includes those before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Nothing,
    /// Its level, for a gauge, an alert or the history.
    Level,
    /// Also what the overview says beside it.
    Full,
    /// Also its panel.
    Panel,
}

impl Need {
    /// `seen` is whether anyone can see the gauges.
    pub fn of(choice: &Choice, view: View, seen: bool) -> Self {
        let level = if choice.enabled && (choice.limit.is_some() || choice.gauge && seen) {
            Self::Level
        } else {
            Self::while_away(choice)
        };
        level.max(Self::for_view(choice, view))
    }

    pub fn while_away(choice: &Choice) -> Self {
        if choice.enabled && choice.always {
            Self::Level
        } else {
            Self::Nothing
        }
    }

    fn for_view(choice: &Choice, view: View) -> Self {
        match view {
            View::Overview if choice.enabled && choice.overview => Self::Full,
            View::Panel(module) if choice.enabled && module == choice.module => Self::Panel,
            _ => Self::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_on_and_seen_is_needed() {
        let mut choice = Settings::new(&[Module::CPU]).modules[0];
        assert_eq!(Need::of(&choice, View::Nothing, true), Need::Level);
        assert_eq!(Need::of(&choice, View::Nothing, false), Need::Nothing);
        assert_eq!(Need::of(&choice, View::Overview, false), Need::Full);
        assert_eq!(
            Need::of(&choice, View::Panel(Module::CPU), true),
            Need::Panel
        );
        let other = View::Panel(Module::GPU);
        assert_eq!(Need::of(&choice, other, false), Need::Nothing);
        choice.overview = false;
        assert_eq!(Need::of(&choice, View::Overview, false), Need::Nothing);
        choice.limit = Some(90);
        assert_eq!(Need::of(&choice, View::Nothing, false), Need::Level);
        (choice.limit, choice.always) = (None, true);
        assert_eq!(Need::of(&choice, View::Nothing, false), Need::Level);
        choice.enabled = false;
        for view in [View::Overview, View::Panel(Module::CPU)] {
            assert_eq!(Need::of(&choice, view, true), Need::Nothing);
        }
    }

    #[test]
    fn gauges_keep_the_chosen_order_and_may_be_none() {
        let shown = |settings: &Settings| {
            let gauges = Monitor::new(settings.clone()).gauges().into_iter();
            gauges.map(|g| g.module).collect::<Vec<_>>()
        };
        let mut settings = Settings::new(&Module::BUILT_IN);
        settings.move_to(Module::NETWORK, Module::CPU);
        let first = [Module::NETWORK, Module::CPU, Module::GPU];
        assert_eq!(shown(&settings)[..3], first);
        settings.set(Module::CPU, |c| c.enabled = false);
        assert_eq!(shown(&settings)[..2], [Module::NETWORK, Module::GPU]);
        for module in Module::BUILT_IN {
            settings.set(module, |c| c.gauge = false);
        }
        assert_eq!(shown(&settings), []);
    }

    #[test]
    fn only_a_new_interval_restarts_the_history() {
        let monitor = Monitor::new(Settings::new(&Module::BUILT_IN));
        let mut data = Data::new(5);
        data.history.push(&Reading::percent(Some(1.0)));
        monitor.lock().data.insert(Module::CPU, data);
        let length = || monitor.lock().data[&Module::CPU].history.iter().len();
        let mut settings = monitor.settings();
        settings.set(Module::GPU, |c| c.gauge = true);
        monitor.apply(settings.clone());
        assert_eq!(length(), 1);
        settings.interval = Duration::from_secs(1);
        monitor.apply(settings);
        assert_eq!(length(), 0);
    }
}

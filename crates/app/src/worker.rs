//! The sampler thread. It reads only the modules something needs, and sleeps for good while
//! nothing does.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sysbeat_core::{Alerts, Ask, Gauged, Meter, Module, Reading};

use crate::monitor::{Data, Listener, Monitor, Need, Run, View};
use crate::settings::{Choice, Settings};

mod hand;

/// Between two readings of a meter that needs both to know anything.
const SETTLE: Duration = Duration::from_millis(500);
/// How long a meter nothing needs is kept: starting one costs more than a reading, and the popup
/// is often opened again soon. A plugin's run that is going has this long to end. On macOS a disk's
/// free space may not be asked for more often.
const LINGER: Duration = Duration::from_secs(30);
/// How often to look whether another profile applies. The systems would also tell, each fact in
/// its own way, but a look costs next to nothing and only happens while a profile asks for it.
const LOOK: Duration = Duration::from_secs(5);

pub struct Worker {
    monitor: Monitor,
    listener: Listener,
    alerts: Alerts,
    running: HashMap<Module, Running>,
    next_tick: Instant,
    /// `None` while no profile has a condition to check.
    next_look: Option<Instant>,
    /// Whether anyone can see the gauges.
    seen: bool,
}

/// A module something needs, or did a moment ago.
struct Running {
    /// `None` when it can't be started, which isn't tried again until it was dropped.
    meter: Option<Box<dyn Meter>>,
    read_at: Option<Instant>,
    settling: Settling,
    unneeded_since: Option<Instant>,
    started_at: Instant,
    /// Whether its meter got the readings it uses.
    handed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Settling {
    /// Has nothing to compare the next reading with.
    Fresh,
    ReadAgainAt(Instant),
    Done,
}

/// The settings and circumstances of one round.
struct Round {
    settings: Settings,
    view: View,
    away: bool,
    now: Instant,
    /// The interval has passed, not just something changed.
    tick: bool,
}

impl Worker {
    pub fn new(monitor: Monitor, listener: Listener) -> Self {
        Self {
            monitor,
            listener,
            alerts: Alerts::default(),
            running: HashMap::new(),
            next_tick: Instant::now(),
            next_look: None,
            seen: true,
        }
    }

    pub fn run(mut self) {
        loop {
            let (run, answered) = {
                let state = self.monitor.lock();
                (state.run, state.requests)
            };
            if run != Run::On {
                break;
            }
            let next = self.round(Instant::now());
            self.monitor.answer(answered);
            let timeout = next.map(|at| at.duration_since(Instant::now()));
            self.monitor.wait(answered, timeout);
        }
        self.running.clear();
        self.monitor.stopped();
    }

    /// Does what is due, and returns when to come back if nobody asks before.
    fn round(&mut self, now: Instant) -> Option<Instant> {
        let round = {
            let state = self.monitor.lock();
            Round {
                settings: state.settings.clone(),
                view: state.view,
                away: state.away,
                now,
                tick: now >= self.next_tick,
            }
        };
        if round.tick {
            self.next_tick = now + round.settings.interval;
        }
        self.look(&round);
        self.read(&round);
        self.report(&round);
        self.next(&round)
    }

    /// Tells when what the profiles depend on has changed.
    fn look(&mut self, round: &Round) {
        let (watch, known) = self.monitor.lock().facts;
        if round.away || !watch.any() {
            self.next_look = None;
            return;
        }
        if self.next_look.is_some_and(|at| round.now < at) {
            return;
        }
        self.next_look = Some(round.now + LOOK);
        let facts = (self.listener.read_facts)(watch);
        if facts == known {
            return;
        }
        {
            let mut state = self.monitor.lock();
            if state.facts.0 != watch {
                // The profiles changed meanwhile, and what they need to know with them.
                return;
            }
            state.facts.1 = facts;
        }
        (self.listener.on_facts)(facts);
    }

    fn read(&mut self, round: &Round) {
        let choices = &round.settings.modules;
        self.running
            .retain(|module, _| choices.iter().any(|c| c.module == *module));
        let needs = Need::all(choices, |choice| {
            if round.away {
                Need::while_away(choice)
            } else {
                Need::of(choice, round.view, self.seen)
            }
        });
        let mut order: Vec<_> = choices.iter().zip(needs).collect();
        // Those that use others come last, to get what was read in this round.
        order.sort_by_key(|(choice, _)| !choice.module.uses.is_empty());
        for (choice, need) in order {
            match need {
                Need::Nothing => self.rest(choice.module, round.now),
                need => self.serve(choice, need, round),
            }
        }
        let mut state = self.monitor.lock();
        state
            .data
            .retain(|module, _| self.running.contains_key(module));
    }

    fn rest(&mut self, module: Module, now: Instant) {
        let Some(running) = self.running.get_mut(&module) else {
            return;
        };
        if running.unneeded_since.is_none()
            && let Some(meter) = &mut running.meter
        {
            meter.rest();
        }
        let since = *running.unneeded_since.get_or_insert(now);
        if now - since >= LINGER {
            self.running.remove(&module);
        }
    }

    fn serve(&mut self, choice: &Choice, need: Need, round: &Round) {
        let module = choice.module;
        self.running
            .entry(module)
            .or_insert_with(|| Running::start(module, round.now));
        if let Some(running) = self.running.get_mut(&module)
            && let Some(meter) = &mut running.meter
        {
            meter.configure(choice.options, choice.every);
        }
        self.hand(module, round);
        let Some(running) = self.running.get_mut(&module) else {
            return;
        };
        let (brief, has_details) = {
            let mut state = self.monitor.lock();
            let capacity = round.settings.history_len();
            let data = state.data.entry(module);
            let data = data.or_insert_with(|| Data::new(capacity));
            (data.reading.brief, data.details.is_some())
        };
        let ask = Ask {
            now: round.now,
            toggles: choice.toggles,
            full: need >= Need::Full,
        };
        let due = running.is_due(module.pace, round);
        let more = !due && ask.full && brief;
        let opened = need == Need::Panel && !has_details;
        if more || opened {
            // What is new may need another reading to compare with.
            running.settling = Settling::Fresh;
        }
        let Some(meter) = &mut running.meter else {
            return;
        };
        let reading = (due || more).then(|| logged(module, meter.read(ask)).unwrap_or_default());
        let details = need == Need::Panel && (due || opened);
        let details = details.then(|| meter.details(ask));
        if reading.is_none() && details.is_none() {
            return;
        }
        let pending = reading.as_ref().is_some_and(|r| r.pending)
            || details.as_ref().is_some_and(|d| d.pending);
        running.read(pending, round.now);
        let mut state = self.monitor.lock();
        // Another page may have opened meanwhile.
        let details = details.filter(|_| state.view == round.view);
        let Some(data) = state.data.get_mut(&module) else {
            return;
        };
        if let Some(reading) = reading {
            if due {
                data.history.push(&reading);
            }
            data.reading = reading;
        }
        if let Some(details) = details {
            data.details = Some(details.lines);
        }
    }

    fn report(&mut self, round: &Round) {
        self.alert(round);
        if round.away {
            return;
        }
        let gauges = self.monitor.gauges();
        let seen = (self.listener.on_gauges)(gauges, &round.settings);
        if seen && !self.seen {
            // Whatever they show is old.
            self.next_tick = round.now;
        }
        self.seen = seen;
        if round.view != View::Nothing {
            (self.listener.on_view)();
        }
    }

    fn alert(&mut self, round: &Round) {
        let due: Vec<(Gauged, Reading)> = {
            let state = self.monitor.lock();
            let needed = |module| {
                let running = self.running.get(&module);
                !round.away && running.is_some_and(|r| r.unneeded_since.is_none())
            };
            // As their gauges have them.
            let mut current = Vec::new();
            for choice in round.settings.modules.iter().filter(|c| c.enabled) {
                let module = choice.module;
                let data = state.data.get(&module).filter(|_| needed(module));
                for slot in choice.slots() {
                    let at = choice.faces[slot].alerts;
                    // Also without a level on, so that what was told isn't forgotten.
                    if at.is_empty() && !self.alerts.remembers((module, slot)) {
                        continue;
                    }
                    let reading = data.map(|d| choice.reading(&d.reading, slot));
                    current.push(((module, slot), at, reading));
                }
            }
            let readings = current.iter();
            let readings = readings.map(|(gauge, at, r)| (*gauge, *at, r.as_deref()));
            let due = self.alerts.check(readings, round.now);
            let read = |gauge: Gauged| {
                let mut current = current.iter();
                let (_, _, reading) = current.find(|(g, ..)| *g == gauge)?;
                Some(reading.as_deref()?.clone())
            };
            due.into_iter()
                .filter_map(|gauge| Some((gauge, read(gauge)?)))
                .collect()
        };
        for (gauge, reading) in due {
            (self.listener.on_alert)(gauge, &reading);
        }
    }

    /// When to look again if nobody asks. `None` while there is nothing to do.
    fn next(&self, round: &Round) -> Option<Instant> {
        let running = self.running.values();
        let events = running.filter_map(|r| match (r.unneeded_since, r.settling) {
            (Some(since), _) => Some(since + LINGER),
            (None, Settling::ReadAgainAt(at)) => Some(at),
            _ => None,
        });
        let needed = self.running.values().any(|r| r.unneeded_since.is_none());
        // Gauges nobody sees aren't read, but may come back into sight.
        let gauges = || round.settings.modules.iter().any(Choice::has_gauge);
        let ticks = needed || !round.away && gauges();
        let regular = [ticks.then_some(self.next_tick), self.next_look];
        events.chain(regular.into_iter().flatten()).min()
    }
}

impl Running {
    fn start(module: Module, now: Instant) -> Self {
        Self {
            meter: logged(module, (module.start)()),
            read_at: None,
            settling: Settling::Fresh,
            unneeded_since: None,
            started_at: now,
            handed: false,
        }
    }

    fn is_due(&mut self, pace: Duration, round: &Round) -> bool {
        if self.unneeded_since.take().is_some() {
            self.settling = Settling::Fresh;
            return true;
        }
        let Some(read_at) = self.read_at else {
            return true;
        };
        if let Settling::ReadAgainAt(at) = self.settling {
            return round.now >= at;
        }
        // A tick may come slightly early.
        let slack = round.settings.interval / 2;
        round.tick && round.now - read_at + slack >= pace
    }

    fn read(&mut self, pending: bool, now: Instant) {
        self.read_at = Some(now);
        self.settling = match self.settling {
            Settling::Fresh if pending => Settling::ReadAgainAt(now + SETTLE),
            _ => Settling::Done,
        };
    }
}

fn logged<T>(module: Module, result: std::io::Result<T>) -> Option<T> {
    result
        .inspect_err(|error| eprintln!("sysbeat: {}: {error}", module.name))
        .ok()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod uses_tests;

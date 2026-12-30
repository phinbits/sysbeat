use std::cell::RefCell;

use sysbeat_core::{Info, Reading, Used};

use super::hand::FIRST_WAIT;
use super::*;
use crate::facts::Facts;

thread_local! {
    /// What the meters of the test modules did, in order. A round runs on the test's own thread.
    static LOG: RefCell<Vec<(&'static str, Event)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, PartialEq)]
enum Event {
    Read,
    /// The percentage it was handed, if there was a value.
    Handed(Option<f32>),
    Rested,
}

/// Reads `first` as pending that often.
struct Logged {
    name: &'static str,
    pending: usize,
}

impl Meter for Logged {
    fn read(&mut self, _: Ask) -> std::io::Result<Reading> {
        log(self.name, Event::Read);
        let pending = self.pending > 0;
        self.pending = self.pending.saturating_sub(1);
        Ok(Reading {
            pending,
            ..Reading::percent((!pending).then_some(50.0))
        })
    }

    fn hand(&mut self, used: &[Used]) {
        let percent = used[0].1.as_ref().and_then(|(m, r)| m.percent(r));
        log(self.name, Event::Handed(percent));
    }

    fn rest(&mut self) {
        log(self.name, Event::Rested);
    }
}

fn log(name: &'static str, event: Event) {
    LOG.with_borrow_mut(|log| log.push((name, event)));
}

fn start(name: &'static str, pending: usize) -> std::io::Result<Box<dyn Meter>> {
    Ok(Box::new(Logged { name, pending }))
}

static SOURCE: Info = Info {
    key: "source",
    start: &|| start("source", 0),
    ..Info::PERCENT
};
static SLOW: Info = Info {
    key: "source",
    start: &|| start("source", usize::MAX),
    ..Info::PERCENT
};
static USER: Info = Info {
    key: "user",
    uses: &["source"],
    start: &|| start("user", 0),
    ..Info::PERCENT
};

struct Test {
    worker: Worker,
    begin: Instant,
}

/// The user comes first in the settings, and its source has no gauge of its own.
fn test(source: &'static Info, change: impl Fn(&mut Settings, Module)) -> Test {
    let (user, source) = (Module::new(&USER), Module::new(source));
    let mut settings = Settings::new(&[user, source]);
    settings.set(source, |c| c.faces[0].gauge = false);
    change(&mut settings, source);
    let listener = Listener {
        on_gauges: Box::new(|gauges, _| !gauges.is_empty()),
        read_facts: Box::new(|_| Facts::default()),
        on_facts: Box::new(|_| {}),
        on_view: Box::new(|| {}),
        on_alert: Box::new(|_, _| {}),
    };
    Test {
        worker: Worker::new(Monitor::new(settings), listener),
        begin: Instant::now(),
    }
}

impl Test {
    fn round(&mut self, after: Duration) -> Vec<(&'static str, Event)> {
        self.worker.round(self.begin + after);
        LOG.take()
    }
}

#[test]
fn a_used_module_is_read_first_and_only_while_its_user_is_needed() {
    let mut test = test(&SOURCE, |_, _| {});
    let events = test.round(Duration::ZERO);
    let handed = ("user", Event::Handed(Some(50.0)));
    assert_eq!(
        events,
        [("source", Event::Read), handed, ("user", Event::Read)]
    );
    let mut settings = test.worker.monitor.settings();
    settings.set(Module::new(&USER), |c| c.faces[0].gauge = false);
    test.worker.monitor.apply(settings);
    let rested = [("source", Event::Rested), ("user", Event::Rested)];
    assert_eq!(test.round(Duration::from_secs(2)), rested, "told once");
    assert_eq!(test.round(Duration::from_secs(4)), []);
    assert_eq!(test.round(Duration::from_secs(2) + LINGER), []);
    assert!(test.worker.running.is_empty());
}

#[test]
fn a_used_module_that_is_off_is_not_started_and_has_no_value() {
    let mut test = test(&SOURCE, |settings, source| {
        settings.set(source, |c| c.enabled = false);
    });
    let events = test.round(Duration::ZERO);
    assert_eq!(
        events,
        [("user", Event::Handed(None)), ("user", Event::Read)]
    );
    assert_eq!(test.worker.running.len(), 1);
}

#[test]
fn while_away_it_is_read_only_for_a_user_that_is_always_read() {
    for always in [false, true] {
        let mut test = test(&SOURCE, |settings, _| {
            settings.set(Module::new(&USER), |c| c.always = always);
        });
        test.worker.monitor.set_away(true);
        let read = test.round(Duration::ZERO);
        assert_eq!(read.contains(&("source", Event::Read)), always, "{read:?}");
    }
}

#[test]
fn nothing_is_handed_before_the_first_reading_or_the_wait_is_over() {
    let mut test = test(&SLOW, |_, _| {});
    let handed =
        |events: Vec<(&str, Event)>| events.iter().any(|(_, e)| matches!(e, Event::Handed(_)));
    assert!(!handed(test.round(Duration::ZERO)));
    assert!(!handed(test.round(FIRST_WAIT - Duration::from_secs(2))));
    assert!(handed(test.round(FIRST_WAIT)));
    assert!(handed(test.round(FIRST_WAIT + Duration::from_secs(2))));
}

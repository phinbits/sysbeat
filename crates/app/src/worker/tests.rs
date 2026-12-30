use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use sysbeat_core::{Alert, AlertAt, BarInfo, Details, Info, Line, Reading};

use super::*;
use crate::facts::{Facts, Watch};

/// A module that counts how often it is started, read and asked for details, and is dropped.
macro_rules! counted {
    () => {{
        static COUNTS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
        static INFO: Info = Info {
            key: "counted",
            start: &|| {
                COUNTS[0].fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Counted(&COUNTS)))
            },
            ..Info::PERCENT
        };
        (Module::new(&INFO), &COUNTS)
    }};
}

struct Counted(&'static [AtomicUsize; 4]);

impl Meter for Counted {
    fn read(&mut self, ask: Ask) -> std::io::Result<Reading> {
        self.0[1].fetch_add(1, Ordering::SeqCst);
        Ok(Reading {
            brief: !ask.full,
            ..Reading::percent(Some(95.0))
        })
    }

    fn details(&mut self, _: Ask) -> Details {
        self.0[2].fetch_add(1, Ordering::SeqCst);
        Details {
            lines: vec![Line::blank()],
            pending: false,
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0[3].fetch_add(1, Ordering::SeqCst);
    }
}

fn counts(counts: &[AtomicUsize; 4]) -> [usize; 4] {
    [0, 1, 2, 3].map(|i| counts[i].load(Ordering::SeqCst))
}

/// A worker to run round by round, on a clock of the test's own.
fn worker(module: Module, change: impl FnOnce(&mut Choice)) -> (Worker, Receiver<Gauged>) {
    let mut settings = Settings::new(&[module]);
    settings.set(module, change);
    let (sender, alerts) = channel();
    let listener = Listener {
        on_gauges: Box::new(|gauges, _| !gauges.is_empty()),
        read_facts: Box::new(|_| Facts::default()),
        on_facts: Box::new(|_| {}),
        on_view: Box::new(|| {}),
        on_alert: Box::new(move |gauge, _| sender.send(gauge).unwrap()),
    };
    (Worker::new(Monitor::new(settings), listener), alerts)
}

fn round(worker: &mut Worker, view: View, now: Instant) -> Option<Instant> {
    worker.monitor.look(view);
    worker.round(now)
}

#[test]
fn a_module_that_is_off_or_out_of_sight_costs_nothing() {
    let (module, counted) = counted!();
    let now = Instant::now();
    for change in [
        |c: &mut Choice| c.enabled = false,
        |c: &mut Choice| c.faces[0].gauge = false,
    ] {
        let (mut worker, _alerts) = worker(module, change);
        for seconds in 0..10 {
            let at = now + Duration::from_secs(seconds * 2);
            assert_eq!(
                round(&mut worker, View::Nothing, at),
                None,
                "sleeps for good"
            );
        }
    }
    assert_eq!(counts(counted), [0; 4]);
}

#[test]
fn a_meter_lives_while_the_popup_shows_it_and_a_little_longer() {
    let (module, counted) = counted!();
    let (mut worker, _alerts) = worker(module, |c| c.faces[0].gauge = false);
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    round(&mut worker, View::Overview, at(0));
    assert_eq!(counts(counted), [1, 1, 0, 0]);
    round(&mut worker, View::Panel(module), at(1));
    assert_eq!(counts(counted), [1, 1, 1, 0], "the reading is fresh enough");
    assert!(worker.monitor.viewed()[0].1.details.is_some());
    let next = round(&mut worker, View::Nothing, at(2));
    assert_eq!(next, Some(at(2) + LINGER));
    assert_eq!(counts(counted), [1, 1, 1, 0]);
    assert_eq!(round(&mut worker, View::Nothing, at(2) + LINGER), None);
    assert_eq!(counts(counted), [1, 1, 1, 1]);
    assert!(worker.monitor.lock().data.is_empty());
}

#[test]
fn a_gauge_is_read_every_interval_while_seen() {
    let (module, counted) = counted!();
    let (mut worker, _alerts) = worker(module, |_| {});
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    assert_eq!(round(&mut worker, View::Nothing, at(0)), Some(at(2)));
    round(&mut worker, View::Nothing, at(1));
    assert_eq!(counts(counted)[1], 1, "nothing was due");
    round(&mut worker, View::Overview, at(1));
    assert_eq!(counts(counted)[1], 2, "the popup shows more");
    worker.listener.on_gauges = Box::new(|_, _| false);
    round(&mut worker, View::Nothing, at(2));
    assert_eq!(counts(counted)[1], 3);
    round(&mut worker, View::Nothing, at(4));
    assert_eq!(counts(counted)[1], 3, "nobody sees it");
    worker.listener.on_gauges = Box::new(|_, _| true);
    assert_eq!(round(&mut worker, View::Nothing, at(6)), Some(at(6)));
    round(&mut worker, View::Nothing, at(6));
    assert_eq!(counts(counted)[1], 4, "it is in sight again");
}

#[test]
fn an_alert_keeps_reading_without_a_gauge() {
    let (module, counted) = counted!();
    let (mut worker, alerts) = worker(module, |c| {
        (c.faces[0].gauge, c.faces[0].alerts) = (false, AlertAt::from_iter([90]))
    });
    let now = Instant::now();
    for seconds in [0, 2, 4, 6, 8, 10, 12] {
        round(
            &mut worker,
            View::Nothing,
            now + Duration::from_secs(seconds),
        );
    }
    assert_eq!(counts(counted)[1], 7);
    // Without a description of its alert, a module has none.
    assert!(alerts.try_recv().is_err());
}

#[test]
fn an_alert_reaches_the_user_unless_they_are_away() {
    static INFO: Info = Info {
        key: "alarming",
        alert: Some(sysbeat_core::Alert {
            limits: &[90],
            below: false,
            title: "",
            text: "",
        }),
        start: &|| Ok(Box::new(Counted(&IGNORED))),
        ..Info::PERCENT
    };
    static IGNORED: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    let module = Module::new(&INFO);
    let (mut worker, alerts) = worker(module, |c| {
        (c.faces[0].alerts, c.always) = (AlertAt::from_iter([90]), true)
    });
    let now = Instant::now();
    let pass = |worker: &mut Worker, seconds: std::ops::Range<u64>| {
        for second in seconds.step_by(2) {
            round(worker, View::Nothing, now + Duration::from_secs(second));
        }
        alerts.try_iter().count()
    };
    worker.monitor.set_away(true);
    assert_eq!(pass(&mut worker, 0..30), 0);
    worker.monitor.set_away(false);
    assert_eq!(pass(&mut worker, 30..60), 1);
}

#[test]
fn a_limit_alerts_with_its_gauge_hidden_and_only_for_itself() {
    static INFO: Info = Info {
        key: "limits",
        alert: Some(sysbeat_core::Alert {
            limits: &[90],
            below: false,
            title: "",
            text: "",
        }),
        bars: &[BarInfo::new("a", "A"), BarInfo::new("b", "B")],
        start: &|| Ok(Box::new(Full)),
        ..Info::PERCENT
    };
    struct Full;
    impl Meter for Full {
        fn read(&mut self, _: Ask) -> std::io::Result<Reading> {
            Ok(Reading {
                bars: vec![Some(10.0), Some(95.0)],
                ..Reading::percent(Some(95.0))
            })
        }
    }
    let (mut worker, alerts) = worker(Module::new(&INFO), |c| {
        c.faces.iter_mut().for_each(|face| face.gauge = false);
        (c.faces[0].alerts, c.faces[1].alerts) =
            (AlertAt::from_iter([90]), AlertAt::from_iter([90]));
    });
    let now = Instant::now();
    for second in (0..30).step_by(2) {
        round(
            &mut worker,
            View::Nothing,
            now + Duration::from_secs(second),
        );
    }
    assert_eq!(
        alerts.try_iter().collect::<Vec<_>>(),
        [(Module::new(&INFO), 1)]
    );
}

#[test]
fn a_level_turned_off_and_on_again_is_not_told_about_twice() {
    static INFO: Info = Info {
        key: "full",
        alert: Some(Alert {
            limits: &[90],
            below: false,
            title: "",
            text: "",
        }),
        start: &|| Ok(Box::new(Full)),
        ..Info::PERCENT
    };
    struct Full;
    impl Meter for Full {
        fn read(&mut self, _: Ask) -> std::io::Result<Reading> {
            Ok(Reading::percent(Some(95.0)))
        }
    }
    let module = Module::new(&INFO);
    let (mut worker, alerts) = worker(module, |c| {
        (c.faces[0].alerts, c.always) = (AlertAt::from_iter([90]), true)
    });
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    let mut run = |from: u64, on: bool| {
        let mut settings = worker.monitor.settings();
        settings.set(module, |c| c.faces[0].alerts.set(90, on));
        worker.monitor.apply(settings);
        for second in (from..from + 20).step_by(2) {
            round(&mut worker, View::Nothing, at(second));
        }
        alerts.try_iter().count()
    };
    assert_eq!([run(0, true), run(20, false), run(40, true)], [1, 0, 0]);
}

#[test]
fn only_what_is_always_read_goes_on_while_the_user_is_away() {
    let (module, counted) = counted!();
    let (mut worker, _alerts) = worker(module, |c| c.faces[0].alerts.set(90, true));
    let now = Instant::now();
    let at = |seconds| now + Duration::from_secs(seconds);
    round(&mut worker, View::Overview, at(0));
    worker.monitor.set_away(true);
    let next = round(&mut worker, View::Overview, at(2));
    assert_eq!(next, Some(at(2) + LINGER));
    let next = round(&mut worker, View::Overview, at(2) + LINGER);
    assert_eq!(next, None, "sleeps for good");
    assert_eq!(counts(counted), [1, 1, 0, 1]);
    worker.monitor.set_away(false);
    round(&mut worker, View::Overview, at(60));
    assert_eq!(counts(counted), [2, 2, 0, 1], "read at once");
    let mut settings = worker.monitor.settings();
    settings.set(module, |c| c.always = true);
    worker.monitor.apply(settings);
    worker.monitor.set_away(true);
    round(&mut worker, View::Nothing, at(62));
    assert_eq!(counts(counted), [2, 3, 0, 1]);
}

#[test]
fn what_profiles_depend_on_is_looked_up_only_for_them() {
    let (module, _) = counted!();
    let (mut worker, _alerts) = worker(module, |c| c.enabled = false);
    let (sender, learned) = channel();
    let on_battery = Facts {
        on_battery: Some(50),
        external_display: false,
    };
    worker.listener.read_facts = Box::new(move |_| on_battery);
    worker.listener.on_facts = Box::new(move |facts| sender.send(facts).unwrap());
    let now = Instant::now();
    assert_eq!(round(&mut worker, View::Nothing, now), None);
    let watch = Watch {
        battery: true,
        displays: false,
    };
    worker.monitor.watch((watch, Facts::default()));
    assert_eq!(round(&mut worker, View::Nothing, now), Some(now + LOOK));
    round(&mut worker, View::Nothing, now + LOOK);
    assert_eq!(learned.try_iter().collect::<Vec<_>>(), [on_battery]);
    worker.monitor.set_away(true);
    assert_eq!(round(&mut worker, View::Nothing, now + LOOK), None);
}

#[test]
fn the_thread_reads_and_ends() {
    let monitor = Monitor::new(Settings::new(&Module::BUILT_IN));
    let (sender, changes) = channel();
    let listener = Listener {
        // The receiver is gone once the test ends.
        on_gauges: Box::new(move |gauges, _| {
            sender.send(()).ok();
            !gauges.is_empty()
        }),
        read_facts: Box::new(|_| Facts::default()),
        on_facts: Box::new(|_| {}),
        on_view: Box::new(|| {}),
        on_alert: Box::new(|_, _| {}),
    };
    monitor.clone().start(listener).unwrap();
    monitor.look(View::Panel(Module::CPU));
    let known = |monitor: &Monitor| {
        let viewed = monitor.viewed();
        let cpu = viewed.first().map(|(_, data)| data);
        cpu.is_some_and(|d| d.details.is_some() && d.reading.levels[0].is_some())
    };
    while !known(&monitor) {
        changes.recv_timeout(Duration::from_secs(30)).unwrap();
    }
    monitor.stop();
    assert_eq!(monitor.lock().run, Run::Stopped);
}

#[test]
fn a_module_that_was_taken_away_has_ended() {
    let (module, counted) = counted!();
    let settings = Settings::new(&[module]);
    let monitor = Monitor::new(settings.clone());
    assert!(monitor.take_away(|m| m == module), "nothing runs yet");
    monitor.apply(settings);
    let (sender, read) = channel();
    let listener = Listener {
        on_gauges: Box::new(move |gauges, _| {
            let _ = sender.send(gauges.len());
            true
        }),
        read_facts: Box::new(|_| Facts::default()),
        on_facts: Box::new(|_| {}),
        on_view: Box::new(|| {}),
        on_alert: Box::new(|_, _| {}),
    };
    monitor.clone().start(listener).unwrap();
    read.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(counts(counted)[3], 0);
    assert!(monitor.take_away(|m| m == module));
    assert_eq!(counts(counted)[3], 1);
    monitor.stop();
}

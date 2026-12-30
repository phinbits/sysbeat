use std::time::Instant;

use sysbeat_core::{Ask, Flags, Meter, Reading};

use super::super::Runner;
use super::*;

const HOUR: Duration = Duration::from_secs(3600);

/// Runs `command` every hour. The `test` names its folder, so no other test's run is recalled.
fn started(test: &str, command: &str) -> (Manifest, Runner) {
    let json = format!(r#"{{"name": "A", "command": {command}, "interval": 3600}}"#);
    let folder = std::env::temp_dir().join(test);
    let mut manifest = Manifest::parse(&folder, &json).unwrap().remove(0);
    manifest.folder = std::env::temp_dir();
    let mut runner = Runner::start(&manifest);
    runner.configure(Picked::default(), None);
    (manifest, runner)
}

fn eventually(runner: &Runner, so: impl Fn(&State) -> bool) {
    let start = Instant::now();
    while !so(&runner.shared.lock()) {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// When the first run ended, once it has.
fn first_end(runner: &Runner) -> SystemTime {
    eventually(runner, |state| state.ended_at.is_some());
    runner.shared.lock().ended_at.unwrap()
}

fn read(runner: &mut Runner, now: Instant) -> Reading {
    let ask = Ask {
        now,
        toggles: Flags::default(),
        full: true,
    };
    runner.read(ask).unwrap()
}

#[test]
fn a_failure_is_tried_again_after_15_minutes_at_most() {
    // There is no such program.
    let command = r#"["./sysbeat-failure-test"]"#;
    let (_, mut runner) = started("failing", command);
    let ended_at = first_end(&runner);
    let wait = |runner: &Runner| runner.shared.lock().due.duration_since(ended_at).unwrap();
    assert_eq!(wait(&runner), HOUR / 4);
    runner.configure(Picked::default(), Some(HOUR * 2));
    assert_eq!(wait(&runner), HOUR / 4, "a longer interval changes nothing");
    let (_, next) = started("failing", command);
    assert!(wait(&next) < HOUR / 4 + Duration::from_secs(5));
}

/// The wait after a failure can be longer than the patience of the chosen interval.
#[test]
fn nobody_owes_an_answer_between_two_runs() {
    let (_, mut runner) = started("between", r#"["./sysbeat-between-test"]"#);
    first_end(&runner);
    let said = read(&mut runner, Instant::now()).detail;
    assert!(said.is_some());
    let later = Instant::now() + HOUR * 10;
    assert_eq!(read(&mut runner, later).detail, said);
}

#[cfg(unix)]
#[test]
fn a_command_that_hangs_is_given_up_counted_from_its_start() {
    let json = r#"{"name": "A", "command": ["sleep", "1000"], "interval": 1}"#;
    let mut manifest = Manifest::parse(&std::env::temp_dir().join("stuck"), json)
        .unwrap()
        .remove(0);
    manifest.folder = std::env::temp_dir();
    let mut runner = Runner::start(&manifest);
    let before = Instant::now();
    runner.configure(Picked::default(), None);
    eventually(&runner, |state| state.child.is_some());
    let started = runner.shared.lock().heard_at;
    assert!(started >= before);
    let patience = runner.patience;
    assert_eq!(read(&mut runner, started + patience).detail, None);
    let late = started + patience + Duration::from_millis(1);
    assert_eq!(read(&mut runner, late).detail.as_deref(), Some("No answer"));
}

#[test]
fn a_clock_that_is_set_back_does_not_stop_the_runs() {
    let (_, runner) = started("set-back", r#"["./sysbeat-clock-test"]"#);
    let ended_at = first_end(&runner);
    {
        // As if the clock had been two hours ahead until now.
        let mut state = runner.shared.lock();
        state.ended_at = Some(ended_at + HOUR * 2);
        state.due = ended_at + HOUR * 3;
    }
    runner.shared.stop.notify_all();
    eventually(&runner, |state| {
        state.ended_at.is_some_and(|at| at < ended_at + HOUR)
    });
}

#[test]
fn a_resting_runner_starts_nothing_until_it_is_read_again() {
    let (_, mut runner) = started("resting", r#"["./sysbeat-rest-test"]"#);
    let ended_at = first_end(&runner);
    runner.rest();
    runner.shared.lock().due = ended_at;
    runner.shared.stop.notify_all();
    // Enough for a run that would start.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(runner.shared.lock().ended_at, Some(ended_at));
    // The failure itself is the first thing it reads, and is no news the second time.
    runner.shared.lock().news = None;
    let reading = read(&mut runner, Instant::now() + HOUR * 10);
    assert_ne!(reading.detail.as_deref(), Some("No answer"));
    eventually(&runner, |state| state.ended_at > Some(ended_at));
}

#[cfg(unix)]
#[test]
fn a_run_that_is_going_may_finish_while_nothing_needs_it() {
    let go = std::env::temp_dir().join(format!("sysbeat-go-{}", std::process::id()));
    let script = format!(
        "until [ -e {} ]; do sleep 0.01; done; echo '{{}}'",
        go.display()
    );
    let (manifest, mut runner) = started("finishing", &format!(r#"["sh", "-c", {script:?}]"#));
    eventually(&runner, |state| state.child.is_some());
    runner.rest();
    std::fs::write(&go, "").unwrap();
    first_end(&runner);
    drop(runner);
    std::fs::remove_file(&go).unwrap();
    assert!(recent::recall(&manifest, (&Vec::new(), HOUR)).is_some());
}

#[test]
fn options_never_ask_for_usage_sooner() {
    let json = r#"{"name": "A", "command": ["sysbeat", "usage", "codex", "options-test"],
        "options": [{"id": "x", "name": "X", "default": false}]}"#;
    let folder = std::env::temp_dir().join("paced");
    let manifest = Manifest::parse(&folder, json).unwrap().remove(0);
    let floor = manifest.floor();
    let before = declared::variables(&manifest.options, [0; 6]);
    recent::remember(&manifest, &before, Ok("{}".into()));
    let ran = SystemTime::now();
    let mut runner = Runner::start(&manifest);
    for picked in [[1, 0, 0, 0, 0, 0], [0; 6], [1, 0, 0, 0, 0, 0]] {
        runner.configure(picked, None);
        let state = runner.shared.lock();
        let wait = state.due.duration_since(ran).unwrap();
        let slack = Duration::from_secs(5);
        assert!(state.child.is_none());
        assert!(wait > floor - slack, "{wait:?}");
        assert!(wait <= manifest.interval + slack, "{wait:?}");
    }
}

#[test]
fn a_new_interval_runs_nothing_before_it_is_due_by_it() {
    let json = r#"{"name": "A", "command": ["false", "pace-test"], "interval": 600}"#;
    let manifest = Manifest::parse(&std::env::temp_dir().join("chosen"), json)
        .unwrap()
        .remove(0);
    recent::remember(&manifest, &Vec::new(), Ok("{}".into()));
    let ran = SystemTime::now();
    let mut runner = Runner::start(&manifest);
    let hour = Duration::from_secs(3600);
    for (chosen, expected) in [
        (Some(hour), hour),
        (None, manifest.interval),
        (Some(Duration::from_secs(1)), manifest.interval),
        (Some(hour * 2), hour * 2),
    ] {
        runner.configure(Picked::default(), chosen);
        let state = runner.shared.lock();
        let wait = state.due.duration_since(ran).unwrap();
        let slack = Duration::from_secs(5);
        assert!(
            wait > expected - slack && wait < expected + slack,
            "{wait:?}"
        );
        assert!(state.child.is_none());
        assert_eq!(runner.patience, expected * 3 + slack);
    }
}

/// The last answer is as old as the old interval, and the new patience is shorter.
#[test]
fn a_shorter_interval_waits_from_now() {
    let json = r#"{"name": "A", "command": ["false", "patience-test"], "interval": 600}"#;
    let manifest = Manifest::parse(&std::env::temp_dir().join("patient"), json)
        .unwrap()
        .remove(0);
    recent::remember(&manifest, &Vec::new(), Ok("{}".into()));
    let mut runner = Runner::start(&manifest);
    runner.configure(Picked::default(), Some(manifest.interval * 4));
    let changed = std::time::Instant::now();
    runner.configure(Picked::default(), None);
    assert!(runner.shared.lock().heard_at >= changed);
}

#[test]
fn no_choice_makes_it_run_more_often_than_it_may() {
    let minutes = |m: u64| Duration::from_secs(m * 60);
    for (command, shortest) in [
        (r#"["sysbeat", "usage", "claude"]"#, minutes(5)),
        (r#"["./sysbeat-pace-test"]"#, minutes(15)),
    ] {
        let json = format!(r#"{{"name": "A", "command": {command}, "interval": 900}}"#);
        let manifest = Manifest::parse(&std::env::temp_dir().join("paced"), &json)
            .unwrap()
            .remove(0);
        let mut runner = Runner::start(&manifest);
        // So that nothing runs.
        runner.rest();
        let mut chosen = |every| {
            runner.configure(Picked::default(), every);
            runner.shared.lock().every
        };
        assert_eq!(chosen(None), minutes(15));
        assert_eq!(chosen(Some(minutes(1))), shortest, "{command}");
        assert_eq!(chosen(Some(minutes(45))), minutes(45));
    }
}

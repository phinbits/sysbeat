use std::sync::Arc;
use std::time::{Duration, Instant};

use sysbeat_core::{Ask, Flags, Meter, Module, Reading, Used};

use crate::manifest::Manifest;
use crate::runner::Runner;

fn manifest(script: &str, interval: u64) -> Manifest {
    let folder = std::env::temp_dir();
    let json = format!(
        r#"{{"name": "T", "command": ["sh", "-c", {script:?}], "interval": {interval}, "uses": ["a"]}}"#
    );
    let mut manifest = Manifest::parse(&folder.join("test"), &json)
        .unwrap()
        .remove(0);
    manifest.folder = folder;
    manifest
}

fn start(manifest: &Manifest) -> Runner {
    let mut runner = Runner::start(manifest);
    runner.configure(Default::default(), None);
    runner
}

fn used(value: &str) -> [Used; 1] {
    let reading = Reading {
        text: Some(value.into()),
        ..Reading::default()
    };
    [("a", Some((Module::CPU, reading)))]
}

fn read(runner: &mut Runner, later: Duration) -> Reading {
    let ask = Ask {
        now: Instant::now() + later,
        toggles: Flags::default(),
        full: true,
    };
    runner.read(ask).unwrap()
}

fn read_until(runner: &mut Runner, done: impl Fn(&Reading) -> bool) -> Reading {
    let start = Instant::now();
    loop {
        let reading = read(runner, Duration::ZERO);
        if done(&reading) {
            return reading;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{reading:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Says how many lines it got, and what the last one had for a value.
const COUNTS: &str = r#"n=0
while read -r line; do
    n=$((n+1)); value=${line#*value???}; value=${value%%[!a-z]*}
    echo "{\"value\": \"$n $value\"}"
done"#;

fn said(runner: &mut Runner, what: &str) {
    read_until(runner, |r| r.text.as_deref() == Some(what));
}

#[test]
fn a_command_that_stays_gets_a_line_only_on_a_change() {
    let mut runner = start(&manifest(COUNTS, 60));
    runner.hand(&used("x"));
    said(&mut runner, "1 x");
    runner.hand(&used("x"));
    runner.hand(&used("y"));
    said(&mut runner, "2 y");
}

#[test]
fn a_command_that_answered_may_wait_for_something_new() {
    let mut runner = start(&manifest(COUNTS, 1));
    runner.hand(&used("x"));
    said(&mut runner, "1 x");
    let hour = Duration::from_secs(3600);
    assert_eq!(read(&mut runner, hour).text.as_deref(), Some("1 x"));
    let mut stuck = start(&manifest("sleep 1000", 1));
    stuck.hand(&used("x"));
    let start = Instant::now();
    let why = loop {
        // Nothing before it runs.
        if let Some(why) = read(&mut stuck, hour).detail {
            break why;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(why, "No answer");
}

#[test]
fn every_start_gets_one_line() {
    let script = r#"read -r line && echo "{\"value\": \"$$\"}""#;
    let mut runner = start(&manifest(script, 1));
    runner.hand(&used("x"));
    let first = read_until(&mut runner, |r| r.text.is_some());
    read_until(&mut runner, |r| r.text != first.text);
}

#[test]
fn a_command_waits_for_its_input_without_running_out_of_patience() {
    let marker = std::env::temp_dir().join(format!("sysbeat-early-{}", std::process::id()));
    let script = format!("touch {marker:?}");
    let mut runner = start(&manifest(&script, 1));
    let reading = read(&mut runner, Duration::from_secs(3600));
    assert!(reading.pending && reading.detail.is_none(), "{reading:?}");
    ends(runner);
    assert!(!marker.exists(), "it was never started");
}

/// Drops the runner, and waits for its threads to end.
fn ends(runner: Runner) {
    let shared = Arc::downgrade(&runner.shared);
    drop(runner);
    let start = Instant::now();
    while shared.strong_count() > 0 {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "a thread is left"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_command_that_never_reads_neither_blocks_nor_keeps_a_thread() {
    let mut runner = start(&manifest(r#"echo '{"value": "up"}'; sleep 1000"#, 60));
    // Each more than a pipe holds.
    for filler in ["x", "y", "z"] {
        runner.hand(&used(&filler.repeat(1 << 20)));
    }
    said(&mut runner, "up");
    runner.hand(&used("last"));
    ends(runner);
}

#[test]
fn a_command_may_close_its_input() {
    let script = r#"exec 0<&-; echo '{"value": "shut"}'; sleep 1000"#;
    let mut runner = start(&manifest(script, 60));
    runner.hand(&used(&"x".repeat(1 << 20)));
    said(&mut runner, "shut");
    runner.hand(&used("y"));
    assert_eq!(
        read(&mut runner, Duration::ZERO).text.as_deref(),
        Some("shut")
    );
    ends(runner);
}

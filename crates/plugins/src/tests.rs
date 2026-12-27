use std::path::PathBuf;
use std::time::Duration;

use sysbeat_core::{Graph, Line};

use super::{FILE, find};
use crate::manifest::Manifest;
use crate::output::Output;

fn parse(json: &str) -> Result<Manifest, String> {
    Manifest::parse(&PathBuf::from("/plugins/weather"), json)
}

#[test]
fn a_manifest_describes_a_module_that_starts_off() {
    let info = parse(r#"{"name": "Weather", "command": ["./run.sh", "-v"], "chars": 5}"#)
        .unwrap()
        .describe();
    assert_eq!((info.key, info.label), ("plugin.weather", "WEAT"));
    assert_eq!((info.enabled, info.graph), (false, Graph::Nothing));
    assert_eq!(info.command, Some("./run.sh -v"));
    assert!(info.alert.is_none());
    let percent = parse(r#"{"name": "Fan", "command": ["fan"], "percent": true}"#).unwrap();
    assert_eq!(percent.interval, Duration::from_secs(10));
    assert!(percent.describe().alert.is_some());
}

#[test]
fn a_bad_manifest_says_what_is_wrong() {
    let problem = |json| parse(json).unwrap_err();
    assert_eq!(problem(r#"{"command": ["a"]}"#), "name is missing");
    let no_command = "command isn't a list of texts";
    assert_eq!(problem(r#"{"name": "A"}"#), no_command);
    assert_eq!(problem(r#"{"name": "A", "command": "rm -r"}"#), no_command);
    assert_eq!(problem(r#"{"name": "A", "command": []}"#), no_command);
    let never = r#"{"name": "A", "command": ["a"], "interval": 0}"#;
    assert_eq!(problem(never), "interval isn't from 1 to 86400");
    assert!(parse("[]").is_err() && parse("{").is_err());
    assert!(Manifest::parse(&PathBuf::from("/plugins/a b"), "{}").is_err());
}

#[test]
fn the_command_shown_hides_nothing() {
    let shown = |words: &str| {
        let json = format!(r#"{{"name": "A", "command": {words}}}"#);
        parse(&json).map(|m| m.describe().command.unwrap())
    };
    let sneaky = r#"["sh", "-c", "a \u202eb\n\"c\"", ""]"#;
    assert_eq!(shown(sneaky).unwrap(), r#"sh -c "a \u{202e}b\n\"c\"" """#);
    let long = format!(r#"["sh", "{}"]"#, " ".repeat(300));
    assert!(shown(&long).unwrap_err().contains("too long"));
}

#[test]
fn a_folder_is_searched_and_says_what_is_wrong() {
    let folder = std::env::temp_dir().join(format!("sysbeat-find-{}", std::process::id()));
    assert!(find(&folder).problems.is_empty(), "it need not exist");
    let plugin = |name: &str, json: &str| {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join(FILE), json).unwrap();
    };
    plugin("good", r#"{"name": "Good", "command": ["a"]}"#);
    plugin("bad", "{}");
    plugin("large", &" ".repeat(100_000));
    let found = find(&folder);
    assert_eq!(found.modules.len(), 1);
    assert_eq!(found.problems.len(), 2, "{:?}", found.problems);
    assert!(
        find(&folder).modules == found.modules,
        "looking again changes nothing"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_output_is_checked_and_cut() {
    let output = Output::parse(
        r#"{"value": 21.5, "percent": 140, "detail": "Hanoi\u0007", "lines": [["Wind", "3 m/s"], ["More"]]}"#,
    )
    .unwrap();
    assert_eq!(output.reading.text.as_deref(), Some("21.5"));
    assert_eq!(output.reading.levels[0], Some(100.0));
    assert_eq!(output.reading.detail.as_deref(), Some("Hanoi"));
    let wind = Line::fact("Wind", Some("3 m/s".into()));
    assert_eq!(output.lines, [wind, Line::Caption("More".into())]);
    let huge = Output::parse(r#"{"value": 1e300, "percent": 4}"#).unwrap();
    assert_eq!(huge.reading.text.unwrap().len(), 80);
    let empty = Output::parse(r#"{"value": ""}"#).unwrap();
    assert_eq!(empty.reading.text, None);
    for bad in [
        "",
        "21",
        r#"{"percent": "x"}"#,
        r#"{"lines": [1]}"#,
        r#"{"value": []}"#,
    ] {
        assert!(Output::parse(bad).is_err(), "{bad}");
    }
}

#[cfg(unix)]
mod running {
    use std::time::Instant;

    use sysbeat_core::{Ask, Flags, Meter, Reading};

    use super::*;
    use crate::runner::Runner;

    fn runner(script: &str, interval: u64) -> Runner {
        let folder = std::env::temp_dir();
        let json = format!(
            r#"{{"name": "T", "command": ["sh", "-c", {script:?}], "interval": {interval}}}"#
        );
        let mut manifest = Manifest::parse(&folder.join("test"), &json).unwrap();
        manifest.folder = folder;
        Runner::start(&manifest)
    }

    fn read_until(runner: &mut Runner, done: impl Fn(&Reading) -> bool) -> Reading {
        let start = Instant::now();
        loop {
            let ask = Ask {
                now: Instant::now(),
                toggles: Flags::default(),
                full: true,
            };
            let reading = runner.read(ask).unwrap();
            if done(&reading) {
                return reading;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{reading:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn alive(pid: &str) -> bool {
        let pid: libc::pid_t = pid.parse().unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[test]
    fn a_command_that_ends_runs_again() {
        let mut runner = runner(r#"echo '{"value": "'$$'"}'"#, 1);
        let first = read_until(&mut runner, |r| r.text.is_some());
        read_until(&mut runner, |r| r.text != first.text);
    }

    #[test]
    fn a_command_that_stays_is_stopped_with_what_it_started() {
        let script = r#"sleep 1000 & echo "{\"value\": \"$!\"}"; wait"#;
        let mut runner = runner(script, 60);
        let sleep = read_until(&mut runner, |r| r.text.is_some()).text.unwrap();
        assert!(alive(&sleep));
        drop(runner);
        wait_for_end(&sleep);
    }

    fn wait_for_end(pid: &str) {
        let start = Instant::now();
        while alive(pid) {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn what_a_finished_command_leaves_behind_is_stopped() {
        let script = r#"sleep 1000 >/dev/null & echo "{\"value\": \"$!\"}""#;
        let mut runner = runner(script, 60);
        let sleep = read_until(&mut runner, |r| r.text.is_some()).text.unwrap();
        wait_for_end(&sleep);
    }

    #[test]
    fn a_failure_is_shown() {
        let mut silent = runner("exit 3", 60);
        let reading = read_until(&mut silent, |r| r.detail.is_some());
        assert_eq!(
            reading.detail.as_deref(),
            Some("said nothing, exit status: 3")
        );
        let mut chatty = runner("yes | tr -d '\\n'", 60);
        let reading = read_until(&mut chatty, |r| r.detail.is_some());
        assert_eq!(reading.detail.as_deref(), Some("its line is too long"));
    }

    #[test]
    fn a_command_that_hangs_is_given_up() {
        let mut stuck = runner("sleep 1000", 1);
        let ask = Ask {
            now: Instant::now() + Duration::from_secs(9),
            toggles: Flags::default(),
            full: true,
        };
        let reading = stuck.read(ask).unwrap();
        assert_eq!(reading.detail.as_deref(), Some("No answer"));
    }
}

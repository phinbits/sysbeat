use std::path::PathBuf;
use std::time::Duration;

use sysbeat_core::{Color, Coloring, Graph, Line, Module, Reading, Swatch};

use super::{FILE, Found, Records};
use crate::manifest::Manifest;
use crate::output::Output;
use crate::uses::{drop_loops, line};

fn find(folder: &std::path::Path) -> Found {
    super::find(folder, &Records::new())
}

fn all(json: &str) -> Result<Vec<Manifest>, String> {
    Manifest::parse(&PathBuf::from("/plugins/weather"), json)
}

fn parse(json: &str) -> Result<Manifest, String> {
    all(json).map(|mut manifests| manifests.remove(0))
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
fn a_manifest_may_suggest_colors() {
    let colors = |colors: &str| {
        let json = format!(r#"{{"name": "A", "command": ["a"], "percent": true{colors}}}"#);
        parse(&json).map(|m| m.describe().colors)
    };
    assert_eq!(colors(""), Ok(Coloring::Plain));
    let blue = Coloring::One(Color::Named(Swatch::Blue));
    assert_eq!(colors(r#", "colors": "blue""#), Ok(blue));
    let steps = r#", "colors": [[0, "green"], [80, "orange"], [95, "red"]]"#;
    assert!(matches!(colors(steps), Ok(Coloring::Levels(l)) if l.steps().len() == 3));
    assert!(colors(r#", "colors": "mauve""#).is_err());
}

#[test]
fn names_and_labels_hide_nothing() {
    let hidden = "\u{202e}\u{200b}";
    let named = |name: &str| {
        let entry = format!(r#""id": "a", "name": "{hidden}{name}{hidden}""#);
        let plugin =
            format!(r#"{{{entry}, "label": "{hidden}", "command": ["a"], "percent": true"#);
        let bars = parse(&format!(
            r#"{plugin}, "bars": [{{{entry}, "label": "{hidden}"}}]}}"#
        ));
        let instances = format!(r#""instances": [{{{entry}, "label": "{hidden}L"}}]"#);
        let instances = all(&format!(
            r#"{{"name": "A", "command": ["a"], {instances}}}"#
        ));
        (bars, instances.map(|mut all| all.remove(0)))
    };
    let (own, instance) = named("Wind");
    let (own, instance) = (own.unwrap().describe(), instance.unwrap().describe());
    assert_eq!((own.name, own.label), ("Wind", "WIND"));
    assert_eq!((own.bars[0].name, own.bars[0].label), ("Wind", "WIND"));
    assert_eq!((instance.name, instance.label), ("Wind", "L"));
    let (own, instance) = named("");
    assert_eq!(own.unwrap_err(), "name is missing");
    assert_eq!(instance.unwrap_err(), "an instance has no name");
    let line = format!(r#"{{"detail": "a{hidden}b", "lines": [["{hidden}c"]]}}"#);
    let output = Output::parse(&line, &[]).unwrap();
    assert_eq!(output.reading.detail.as_deref(), Some("ab"));
    assert_eq!(output.lines, [Line::Caption("c".into())]);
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
fn instances_are_modules_of_their_own() {
    let json = r#"{"name": "Claude", "command": ["sysbeat", "usage", "claude"], "percent": true,
        "instances": [{"id": "home", "name": "Claude"},
            {"id": "work", "name": "Claude work", "label": "WORK", "args": ["~/.claude-work"]}]}"#;
    let modules: Vec<_> = all(json).unwrap().iter().map(Manifest::describe).collect();
    let shown: Vec<_> = modules
        .iter()
        .map(|m| (m.key, m.label, m.command.unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            ("plugin.weather.home", "CLAU", "sysbeat usage claude"),
            (
                "plugin.weather.work",
                "WORK",
                "sysbeat usage claude ~/.claude-work"
            ),
        ]
    );
}

#[test]
fn bad_instances_say_what_is_wrong() {
    let problem = |instances: &str| {
        let json = format!(r#"{{"name": "A", "command": ["a"], "instances": {instances}}}"#);
        all(&json).unwrap_err()
    };
    for bad in ["{}", "[]"] {
        assert_eq!(problem(bad), "instances isn't a list of 1 to 8 entries");
    }
    let one = r#"{"id": "x", "name": "X"}"#;
    assert_eq!(
        problem(&format!("[{one}, {one}]")),
        "instances has the id x twice"
    );
    assert!(problem(r#"[{"id": "a.b", "name": "X"}]"#).contains("id"));
    assert_eq!(problem(r#"[{"id": "x"}]"#), "an instance has no name");
    let args = r#"[{"id": "x", "name": "X", "args": [1]}]"#;
    assert_eq!(problem(args), "args isn't a list of texts");
    let long = format!(
        r#"[{{"id": "x", "name": "X", "args": ["{}"]}}]"#,
        "a".repeat(300)
    );
    assert!(problem(&long).contains("too long"));
}

#[test]
fn the_app_s_usage_is_not_asked_too_often() {
    let every = |command: &str| {
        let json = format!(r#"{{"name": "A", "command": {command}, "interval": 1}}"#);
        parse(&json).unwrap().interval.as_secs()
    };
    assert_eq!(every(r#"["sysbeat", "usage", "claude"]"#), 300);
    assert_eq!(every(r#"["sysbeat", "usage", "codex", "x"]"#), 300);
    assert_eq!(every(r#"["./usage.sh"]"#), 1);
}

#[test]
fn a_module_says_how_often_it_can_run_at_the_most() {
    let minutes = |m: u64| Duration::from_secs(m * 60);
    let of = |command: &str| {
        let json = format!(r#"{{"name": "A", "command": {command}, "interval": 900}}"#);
        let info = parse(&json).unwrap().describe();
        (info.every, info.shortest)
    };
    let claude = of(r#"["sysbeat", "usage", "claude"]"#);
    assert_eq!(claude, (Some(minutes(15)), minutes(5)));
    assert_eq!(of(r#"["./usage.sh"]"#), (Some(minutes(15)), minutes(15)));
}

#[test]
fn a_line_with_a_percentage_is_a_bar() {
    let output = Output::parse(r#"{"lines": [["A", "x", 140], ["B", "y", null]]}"#, &[]).unwrap();
    let bar = |name: &str, text: &str, percent| Line::Level {
        name: name.into(),
        text: text.into(),
        percent,
    };
    assert_eq!(
        output.lines,
        [bar("A", "x", Some(100.0)), bar("B", "y", None)]
    );
    for bad in [
        r#"{"lines": [["A", "x", "4"]]}"#,
        r#"{"lines": [["A", "x", 1, 2]]}"#,
    ] {
        assert!(Output::parse(bad, &[]).is_err(), "{bad}");
    }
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
    plugin("turned\u{202e}", "{}");
    let found = find(&folder);
    assert_eq!(found.modules.len(), 1);
    assert_eq!(found.problems.len(), 3, "{:?}", found.problems);
    assert!(!found.problems.concat().contains('\u{202e}'));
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
        &[],
    )
    .unwrap();
    assert_eq!(output.reading.text.as_deref(), Some("21.5"));
    assert_eq!(output.reading.levels[0], Some(100.0));
    assert_eq!(output.reading.detail.as_deref(), Some("Hanoi"));
    let wind = Line::fact("Wind", Some("3 m/s".into()));
    assert_eq!(output.lines, [wind, Line::Caption("More".into())]);
    let huge = Output::parse(r#"{"value": 1e300, "percent": 4}"#, &[]).unwrap();
    assert_eq!(huge.reading.text.unwrap().len(), 80);
    let empty = Output::parse(r#"{"value": ""}"#, &[]).unwrap();
    assert_eq!(empty.reading.text, None);
    for bad in [
        "",
        "21",
        r#"{"percent": "x"}"#,
        r#"{"lines": [1]}"#,
        r#"{"value": []}"#,
    ] {
        assert!(Output::parse(bad, &[]).is_err(), "{bad}");
    }
}

mod declared;
#[cfg(unix)]
mod feeding;
mod lists;
#[cfg(unix)]
mod options;

#[test]
fn uses_is_a_short_list_of_keys_for_every_instance() {
    let with = |uses: &str| all(&format!(r#"{{"name": "A", "command": ["a"]{uses}}}"#));
    assert!(with("").unwrap()[0].uses.is_empty());
    let both = with(
        r#", "uses": ["battery", "plugin.x"], "instances": [{"id": "a", "name": "A"}, {"id": "b", "name": "B"}]"#,
    );
    for manifest in both.unwrap() {
        assert_eq!(manifest.describe().uses, ["battery", "plugin.x"]);
    }
    let nine: Vec<String> = (0..9).map(|i| format!("\"{i}\"")).collect();
    let nine = format!("[{}]", nine.join(","));
    let error = |uses: &str| with(&format!(r#", "uses": {uses}"#)).unwrap_err();
    for bad in ["[]", "\"cpu\"", "null", &nine] {
        assert_eq!(error(bad), "uses isn't a list of 1 to 8 entries", "{bad}");
    }
    for bad in ["[1]", "[\"\"]"] {
        assert_eq!(error(bad), "uses has an entry that isn't a module key");
    }
    let twice = with(r#", "uses": ["cpu", "cpu"]"#).unwrap_err();
    assert_eq!(twice, "uses has the key cpu twice");
}

#[test]
fn plugins_that_could_feed_each_other_are_left_out() {
    let folder = std::env::temp_dir().join(format!("sysbeat-loops-{}", std::process::id()));
    let plugin = |name: &str, uses: &str| {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        let json = format!(r#"{{"name": "{name}", "command": ["a"]{uses}}}"#);
        std::fs::write(folder.join(name).join(FILE), json).unwrap();
    };
    plugin("plain", "");
    plugin(
        "fine",
        r#", "uses": ["plugin.plain", "plugin.gone", "cpu"]"#,
    );
    plugin("own", r#", "uses": ["plugin.own"]"#);
    plugin("second", r#", "uses": ["plugin.fine"]"#);
    let mut found = find(&folder);
    drop_loops(&mut found);
    let keys: Vec<_> = found.modules.iter().map(|m| m.key).collect();
    assert_eq!(keys, ["plugin.fine", "plugin.plain"]);
    assert_eq!(
        found.problems,
        [
            "Plugin own: it uses itself",
            "Plugin second: it can't use plugin.fine, which has \"uses\" too",
        ]
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_input_line_has_every_key_and_null_for_no_value() {
    let module = |json: &str| {
        let info = parse(json).unwrap().describe();
        Module::new(Box::leak(Box::new(info)))
    };
    let share = module(r#"{"name": "A", "command": ["a"], "percent": true}"#);
    let full = Reading {
        detail: Some("Week \"2\"".into()),
        ..Reading::percent(Some(41.6))
    };
    let text = Reading {
        text: Some("21°".into()),
        ..Reading::default()
    };
    let used = [
        ("a", Some((share, full))),
        ("b", Some((share, text))),
        ("c", Some((share, Reading::default()))),
        ("d", None),
    ];
    assert_eq!(
        line(&used),
        concat!(
            r#"{"a":{"value":"42%","percent":42,"detail":"Week \"2\""},"#,
            r#""b":{"value":"21°"},"c":null,"d":null}"#,
            "\n"
        )
    );
}

#[cfg(unix)]
mod running {
    use std::time::Instant;

    use sysbeat_core::{Ask, Flags, Meter};

    use super::*;
    use crate::recent::{self, News};
    use crate::runner::Runner;

    fn manifest(script: &str, interval: u64) -> Manifest {
        let folder = std::env::temp_dir();
        let json = format!(
            r#"{{"name": "T", "command": ["sh", "-c", {script:?}], "interval": {interval}}}"#
        );
        let mut manifest = Manifest::parse(&folder.join("test"), &json)
            .unwrap()
            .remove(0);
        manifest.folder = folder;
        manifest
    }

    fn started(manifest: &Manifest) -> Runner {
        let mut runner = Runner::start(manifest);
        runner.configure(Default::default(), None);
        runner
    }

    fn runner(script: &str, interval: u64) -> Runner {
        started(&manifest(script, interval))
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
    fn a_new_runner_keeps_to_the_interval_of_the_last() {
        let script = r#"echo '{"value": "once '$$'"}'"#;
        let manifest = manifest(script, 600);
        let mut first = started(&manifest);
        let said = read_until(&mut first, |r| r.text.is_some()).text;
        drop_once_remembered(first, &manifest);
        let mut next = started(&manifest);
        assert_eq!(read_until(&mut next, |_| true).text, said);
        let mut changed = manifest.clone();
        changed.command.push("x".into());
        assert!(recalled(&changed).is_none());
    }

    fn recalled(manifest: &Manifest) -> Option<News> {
        let own = (&Vec::new(), manifest.interval);
        recent::recall(manifest, own).map(|(news, ..)| news)
    }

    /// A run is remembered once its process is collected.
    fn drop_once_remembered(runner: Runner, manifest: &Manifest) {
        let start = Instant::now();
        while recalled(manifest).is_none() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(runner);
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

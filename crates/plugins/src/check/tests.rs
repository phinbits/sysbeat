use std::path::PathBuf;
use std::time::Duration;

use super::*;

/// A folder of its own for one test, which holds the plugin's folder and its neighbours.
struct Plugins(PathBuf);

impl Plugins {
    fn new(test: &str) -> Self {
        let id = std::process::id();
        Self(std::env::temp_dir().join(format!("sysbeat-check-{test}-{id}")))
    }

    fn write(&self, name: &str, file: &str, text: &str) -> PathBuf {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(file), text).unwrap();
        folder
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn checked(folder: &Path, patience: Duration) -> (bool, String) {
    let mut out = Vec::new();
    let ok = check(folder, patience, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

fn has(out: &str, line: &str) {
    assert!(out.lines().any(|l| l.trim() == line), "{line}\n---\n{out}");
}

#[test]
fn the_icon_is_said_and_a_bad_one_is_a_problem() {
    let plugins = Plugins::new("icon");
    let svg = r#"<svg viewBox="0 0 16 16"><path d="M1 1h2"/></svg>"#;
    plugins.write("a", "a.svg", svg);
    let list = r#"{"name": "All", "icon": "a.svg", "modules": [
        {"id": "a", "name": "A", "command": ["sysbeat-none"]},
        {"id": "b", "based_on": "claude", "command": ["sysbeat-none"]}]}"#;
    let (_, out) = checked(&plugins.write("a", FILE, list), PATIENCE);
    assert_eq!(out.matches("  icon: a.svg").count(), 2, "{out}");
    has(&out, "icon: the one of claude");
    assert!(!out.contains("unknown key"), "{out}");
    let bad = r#"{"name": "A", "command": ["a"], "icon": "no.svg"}"#;
    let (ok, out) = checked(&plugins.write("a", FILE, bad), PATIENCE);
    assert!(!ok && !out.contains("unknown key"), "{out}");
    assert!(out.contains("problem: Plugin a: no.svg: "), "{out}");
}

#[test]
fn a_folder_without_a_plugin_is_a_problem() {
    let plugins = Plugins::new("none");
    let folder = plugins.write("a", "notes.txt", "");
    let (ok, out) = checked(&folder, PATIENCE);
    assert!(!ok);
    has(&out, "problem: there is no sysbeat.json in that folder");
    has(&out, "Not OK: 1 problem");
}

#[test]
fn the_skill_looks_for_words_that_the_program_has() {
    let skill = include_str!("../../../../skills/sysbeat-plugin/SKILL.md");
    let words = skill.split("grep -aq \"").nth(1).unwrap();
    let words = words.split('"').next().unwrap();
    assert!(USAGE.contains(words), "{words}");
    assert_eq!(skill.matches(words).count(), 2, "also for Windows");
}

#[test]
fn a_folder_goes_by_its_name_on_the_disk() {
    let plugins = Plugins::new("case");
    let json = r#"{"name": "A", "command": ["a"], "uses": ["plugin.weather"]}"#;
    plugins.write("weather", FILE, json);
    let typed = plugins.0.join("Weather");
    // Only a disk that ignores case has it by that name too.
    if typed.exists() {
        let (ok, out) = checked(&typed, PATIENCE);
        assert!(!ok);
        has(&out, "problem: Plugin weather: it uses itself");
    }
}

#[test]
fn a_failed_check_of_usage_has_only_known_keys() {
    let said = |command: &str| {
        let json = format!(r#"{{"name": "A", "command": {command}, "percent": true}}"#);
        let manifest = Manifest::parse(Path::new("/own/a"), &json)
            .unwrap()
            .remove(0);
        let line = crate::usage::failure("Sign in".into());
        let line = rune_json::to_string(&line).unwrap();
        let mut out = Vec::new();
        let mut report = Report {
            out: &mut out,
            problems: 0,
        };
        reading::say(&manifest, module(manifest.clone()), (&line, &mut report));
        assert_eq!(report.problems, 1);
        String::from_utf8(out).unwrap()
    };
    assert!(!said(r#"["sysbeat", "usage", "codex"]"#).contains("warning"));
    let other = said(r#"["./run.sh"]"#);
    has(
        &other,
        "warning: the unknown key \"failed\" in the output is ignored",
    );
}

#[test]
fn a_bad_manifest_is_said_as_the_app_says_it() {
    let plugins = Plugins::new("bad");
    let json = r#"{"name": "A", "comand": ["a"],
        "options": [{"id": "x", "name": "X", "defualt": true}]}"#;
    let folder = plugins.write("a", FILE, json);
    let (ok, out) = checked(&folder, PATIENCE);
    assert!(!ok);
    for problem in find(&plugins.0, &Records::new()).problems {
        has(&out, &format!("problem: {problem}"));
    }
    has(&out, "warning: the unknown key \"comand\" is ignored");
    has(
        &out,
        "warning: the unknown key \"defualt\" in options is ignored",
    );
}

#[test]
fn the_bundled_plugins_and_the_examples_have_only_known_keys() {
    let format = include_str!("../../../../skills/sysbeat-plugin/references/format.md");
    let examples = format.split("```json\n").skip(1);
    let examples = examples.filter_map(|rest| rest.split("```").next());
    let manifests = examples.filter(|json| {
        let json = rune_json::parse_owned(json);
        json.is_ok_and(|json| json.get("name").or_else(|| json.get("based_on")).is_some())
    });
    let bundled = crate::bundled::names().filter_map(crate::bundled::json);
    let all: Vec<&str> = bundled.chain(manifests).collect();
    assert!(all.len() > 8, "{}", all.len());
    let plugins = Plugins::new("keys");
    for json in all {
        plugins.write(
            "a",
            "icon.svg",
            include_str!("../../../../plugins/claude/icon.svg"),
        );
        let folder = plugins.write("a", FILE, json);
        contents::read(&folder).unwrap_or_else(|why| panic!("{why}: {json}"));
        let mut out = Vec::new();
        let mut report = Report {
            out: &mut out,
            problems: 0,
        };
        keys::warn(&folder, &mut report);
        assert_eq!(String::from_utf8(out).unwrap(), "", "{json}");
    }
}

#[test]
fn a_file_by_its_old_name_is_one_problem() {
    let plugins = Plugins::new("old");
    let folder = plugins.write("a", "plugin.json", r#"{"name": "A", "comand": ["a"]}"#);
    let (ok, out) = checked(&folder, PATIENCE);
    assert!(!ok);
    has(
        &out,
        "problem: Plugin a: rename its plugin.json to sysbeat.json",
    );
    has(&out, "Not OK: 1 problem");
}

#[test]
fn styles_are_said_and_profiles_are_no_failure() {
    let plugins = Plugins::new("styles");
    let json = r#"{"name": "Looks", "profiles": [{"id": "x"}], "colour": 1, "styles": [
        {"id": "neon", "name": "Neon", "parts": ["bar", "label"], "colors": "teal", "width": 1}]}"#;
    let (ok, out) = checked(&plugins.write("a", FILE, json), PATIENCE);
    assert!(ok, "{out}");
    for line in [
        "warning: profiles in a plugin aren't supported yet, so they are ignored",
        "warning: the unknown key \"colour\" is ignored",
        "warning: the unknown key \"width\" in styles is ignored",
        "Looks: 0 modules, 1 style",
        "Style Neon",
        "parts: bar, label",
        "colors: \"teal\"",
        "OK",
    ] {
        has(&out, line);
    }
    assert!(!out.contains("environment"), "nothing was run: {out}");
}

#[cfg(unix)]
mod running {
    use std::time::Instant;

    use super::*;

    /// A plugin that runs `script` with `sh`, with `more` keys.
    fn plugin(plugins: &Plugins, more: &str, script: &str) -> PathBuf {
        let json = format!(r#"{{"name": "Disk", "command": ["sh", "run.sh"]{more}}}"#);
        plugins.write("disk", "run.sh", script);
        plugins.write("disk", FILE, &json)
    }

    #[test]
    fn a_good_plugin_shows_what_the_app_would() {
        let plugins = Plugins::new("good");
        let more = r#", "percent": true, "interval": 60,
            "bars": [{"id": "a", "name": "A"}, {"id": "b", "name": "B", "on": false}],
            "options": [{"id": "unit", "name": "Unit", "default": "f",
                "choices": [{"id": "c", "name": "C"}, {"id": "f", "name": "F"}]}]"#;
        let script = r#"echo oops >&2
printf '{"percent": 7, "detail": "%s", "bars": {"a": 12.4, "b": null}, "lines": [["W", "3", 3]]}\n' "$SYSBEAT_OPTION_UNIT"
"#;
        let (ok, out) = checked(&plugin(&plugins, more, script), PATIENCE);
        assert!(ok, "{out}");
        for line in [
            "key: plugin.disk",
            "command: sh run.sh",
            "interval: 60 s",
            "option: SYSBEAT_OPTION_UNIT=f",
            "stderr: oops",
            "value: 7%",
            "detail: f",
            "limit A: 12%",
            "limit B: unknown (hidden at first)",
            "panel: W: 3 (bar 3%)",
            "OK",
        ] {
            has(&out, line);
        }
        assert!(!out.contains("warning"), "{out}");
    }

    #[test]
    fn limits_and_keys_on_one_side_only_are_warnings() {
        let plugins = Plugins::new("limits");
        let more = r#", "percent": true, "bars": [{"id": "a", "name": "A"}]"#;
        let script = r#"echo '{"percent": 7, "bars": {"x": 1}, "detial": "d"}'"#;
        let (ok, out) = checked(&plugin(&plugins, more, script), PATIENCE);
        assert!(ok, "{out}");
        has(
            &out,
            "warning: the limit a is declared but not in the output",
        );
        has(
            &out,
            "warning: the output has the limit x, which isn't declared",
        );
        has(
            &out,
            "warning: the unknown key \"detial\" in the output is ignored",
        );
    }

    #[test]
    fn a_percentage_that_never_comes_is_a_warning() {
        let plugins = Plugins::new("bare");
        let warning = "warning: percent is true, but the output has no percent";
        for (more, line, warned) in [
            (r#", "percent": true"#, r#"{"value": "42%"}"#, true),
            (
                r#", "percent": true"#,
                r#"{"value": "x", "percent": 42}"#,
                false,
            ),
            ("", r#"{"value": "42%"}"#, false),
        ] {
            let script = format!("echo '{line}'");
            let (ok, out) = checked(&plugin(&plugins, more, &script), PATIENCE);
            assert!(ok && out.contains(warning) == warned, "{line}: {out}");
        }
    }

    #[test]
    fn output_the_app_can_t_use_is_a_problem() {
        let plugins = Plugins::new("output");
        for (script, problem) in [
            ("echo '{'", "problem: not JSON"),
            ("echo '[1]'", "problem: its output isn't an object"),
            (
                r#"echo '{"detail": "Not signed in"}'"#,
                "problem: the gauge would show no value",
            ),
            ("exit 3", "problem: said nothing, exit status: 3"),
            ("yes | tr -d '\\n'", "problem: its line is too long"),
        ] {
            let (ok, out) = checked(&plugin(&plugins, "", script), PATIENCE);
            assert!(!ok && out.contains(problem), "{script}: {out}");
        }
    }

    #[test]
    fn a_silent_command_is_given_up_and_stopped_with_what_it_started() {
        let plugins = Plugins::new("silent");
        let folder = plugin(&plugins, "", "sleep 1000 & echo $! > pid; wait");
        let start = Instant::now();
        let (ok, out) = checked(&folder, Duration::from_secs(2));
        assert!(!ok);
        has(&out, "problem: no line within 2 seconds");
        let pid = std::fs::read_to_string(folder.join("pid")).unwrap();
        let pid: libc::pid_t = pid.trim().parse().unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        while unsafe { libc::kill(pid, 0) == 0 } {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_command_that_stays_is_done_after_its_first_line() {
        let plugins = Plugins::new("stays");
        let script = r#"echo '{"value": "up"}'; sleep 1000"#;
        let (ok, out) = checked(&plugin(&plugins, "", script), PATIENCE);
        assert!(ok, "{out}");
        has(&out, "value: up");
    }

    #[test]
    fn only_the_end_of_standard_error_is_shown() {
        let plugins = Plugins::new("errors");
        let script = r#"i=0; while [ $i -lt 2000 ]; do echo "line $i" >&2; i=$((i+1)); done
printf 'a\033[31mb %0500d\n' 0 >&2; echo '{"value": 1}'"#;
        let (_, out) = checked(&plugin(&plugins, "", script), PATIENCE);
        let errors: Vec<&str> = out.lines().filter(|l| l.contains("stderr: ")).collect();
        assert_eq!(errors.len(), 20, "{out}");
        assert!(errors[0].ends_with("line 1981"), "{out}");
        assert!(
            errors[19].contains("a[31mb") && errors[19].len() < 220,
            "{out}"
        );
    }

    #[test]
    fn each_instance_is_run() {
        let plugins = Plugins::new("instances");
        let more = r#", "instances": [{"id": "a", "name": "A", "args": ["one"]},
            {"id": "b", "name": "B", "args": ["two"]}]"#;
        let script = r#"printf '{"value": "%s"}\n' "$1""#;
        let (ok, out) = checked(&plugin(&plugins, more, script), PATIENCE);
        assert!(ok, "{out}");
        for line in [
            "key: plugin.disk.a",
            "value: one",
            "key: plugin.disk.b",
            "value: two",
        ] {
            has(&out, line);
        }
    }

    #[test]
    fn each_module_of_a_list_is_run_and_its_keys_are_known() {
        let plugins = Plugins::new("lists");
        plugins.write("all", "run.sh", r#"printf '{"value": "%s"}\n' "$1""#);
        let json = r#"{"name": "All", "modules": [
            {"id": "a", "name": "A", "command": ["sh", "run.sh", "one"], "lable": "X"},
            {"id": "b", "name": "B", "command": ["sh", "run.sh", "two"], "interval": 60}]}"#;
        let (ok, out) = checked(&plugins.write("all", FILE, json), PATIENCE);
        assert!(ok, "{out}");
        for line in [
            "warning: the unknown key \"lable\" in modules is ignored",
            "All: 2 modules, 0 styles",
            "key: plugin.all.a",
            "value: one",
            "key: plugin.all.b",
            "value: two",
        ] {
            has(&out, line);
        }
        assert_eq!(out.matches("warning").count(), 1, "{out}");
    }

    #[test]
    fn a_command_that_uses_modules_gets_a_made_up_line() {
        let plugins = Plugins::new("uses");
        let more = r#", "uses": ["cpu", "plugin.codex"]"#;
        let script = r#"read -r line; printf '{"value": "%s"}\n' "${#line}"; echo "$line" >&2"#;
        let (ok, out) = checked(&plugin(&plugins, more, script), PATIENCE);
        assert!(ok, "{out}");
        let line = concat!(
            r#"{"cpu":{"value":"42%","percent":42},"#,
            r#""plugin.codex":{"value":"42%","percent":42,"bars":{"session":42,"week":42}}}"#
        );
        has(&out, &format!("input (made up): {line}"));
        has(&out, &format!("stderr: {line}"));
    }

    #[test]
    fn a_plugin_that_could_feed_itself_is_not_run() {
        let plugins = Plugins::new("loop");
        let folder = plugin(&plugins, r#", "uses": ["plugin.disk"]"#, "echo ran > ran");
        let (ok, out) = checked(&folder, PATIENCE);
        assert!(!ok && !folder.join("ran").exists());
        has(&out, "problem: Plugin disk: it uses itself");
    }
}

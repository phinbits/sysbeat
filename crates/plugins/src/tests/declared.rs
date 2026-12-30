use sysbeat_core::{Module, Reading};

use super::{all, parse};
use crate::output::Output;
use crate::uses::line;

const BARS: &str = r#""percent": true, "bars": [{"id": "session", "name": "Session"},
    {"id": "week", "name": "Week"}, {"id": "fable", "name": "Fable", "on": false}]"#;

const OPTIONS: &str = r#""options": [{"id": "compact", "name": "Compact", "default": true},
    {"id": "unit", "name": "Unit", "default": "f",
     "choices": [{"id": "c", "name": "C"}, {"id": "f", "name": "F"}]}]"#;

fn with(keys: &str) -> String {
    format!(r#"{{"name": "A", "command": ["a"], {keys}}}"#)
}

#[test]
fn bars_and_options_are_described_for_every_instance() {
    let instances = r#""instances": [{"id": "a", "name": "A"}, {"id": "b", "name": "B"}]"#;
    let manifests = all(&with(&format!("{BARS}, {OPTIONS}, {instances}"))).unwrap();
    assert_eq!(manifests.len(), 2);
    for info in manifests.iter().map(|m| m.describe()) {
        let bars: Vec<_> = info.bars.iter().map(|b| (b.id, b.name, b.on)).collect();
        assert_eq!(
            bars,
            [
                ("session", "Session", true),
                ("week", "Week", true),
                ("fable", "Fable", false)
            ]
        );
        let options: Vec<_> = info.options.iter().map(|o| (o.id, o.default)).collect();
        assert_eq!(options, [("compact", 1), ("unit", 1)]);
        assert_eq!(
            info.command,
            Some("a"),
            "options don't change what was allowed"
        );
    }
}

#[test]
fn bad_bars_and_options_say_what_is_wrong() {
    let problem = |keys: &str| parse(&with(keys)).unwrap_err();
    let bars = |list: &str| problem(&format!(r#""percent": true, "bars": {list}"#));
    let one = r#"{"id": "a", "name": "A"}"#;
    let seven = [one; 7].join(",");
    let list = "bars isn't a list of 1 to 6 entries";
    for bad in ["{}", "[]", "null", &format!("[{seven}]")] {
        assert_eq!(bars(bad), list, "{bad}");
    }
    assert_eq!(problem(&format!(r#""bars": [{one}]"#)), "bars need percent");
    assert_eq!(bars(&format!("[{one},{one}]")), "bars has the id a twice");
    let spaced = "a bar needs an id of letters, digits, - and _";
    assert_eq!(bars(r#"[{"id": "a b", "name": "A"}]"#), spaced);
    assert_eq!(bars(r#"[{"id": "a"}]"#), "a bar has no name");
    let dashed = "a bar needs an id that doesn't start with -";
    assert_eq!(bars(r#"[{"id": "-a", "name": "A"}]"#), dashed);
    let off = r#"[{"id": "a", "name": "A", "on": false}]"#;
    assert_eq!(bars(off), "bars needs one that is on");
}

#[test]
fn bad_options_say_what_is_wrong() {
    let options = |list: &str| parse(&with(&format!(r#""options": {list}"#))).unwrap_err();
    assert_eq!(options("[]"), "options isn't a list of 1 to 6 entries");
    let dashed = r#"[{"id": "a-b", "name": "A", "default": true}]"#;
    let expected = "an option needs an id of letters, digits and _";
    assert_eq!(options(dashed), expected);
    let cases = r#"[{"id": "a", "name": "A", "default": true},
        {"id": "A", "name": "B", "default": true}]"#;
    assert_eq!(options(cases), "options has the id A twice");
    let wrong = "the default of a isn't one it can be";
    assert_eq!(options(r#"[{"id": "a", "name": "A"}]"#), wrong);
    assert_eq!(
        options(r#"[{"id": "a", "name": "A", "default": "x"}]"#),
        wrong
    );
    let gone = r#"[{"id": "a", "name": "A", "default": "y",
        "choices": [{"id": "x", "name": "X"}]}]"#;
    assert_eq!(options(gone), wrong);
    let long = r#"[{"id": "a", "name": "A", "default": "1", "choices": [
        {"id": "1", "name": "aaaaaaaaaa"}, {"id": "2", "name": "bbbbbbbbbb"},
        {"id": "3", "name": "cccccccccc"}]}]"#;
    assert!(options(long).contains("more than 24 letters"));
}

#[test]
fn an_output_has_the_declared_bars_that_are_known() {
    let manifest = parse(&with(BARS)).unwrap();
    let bars = |json: &str| Output::parse(json, &manifest.bars).map(|o| o.reading.bars);
    let some = r#"{"bars": {"week": 148, "fable": null, "other": "x"}}"#;
    assert_eq!(bars(some).unwrap(), [None, Some(100.0), None]);
    for none in [
        "{}",
        r#"{"bars": null}"#,
        r#"{"bars": {"other": 1}}"#,
        r#"{"bars": {"week": null}}"#,
    ] {
        assert!(bars(none).unwrap().is_empty(), "{none}");
    }
    let listed = "bars isn't an object of percentages";
    assert_eq!(bars(r#"{"bars": [1]}"#).unwrap_err(), listed);
    let text = r#"{"bars": {"week": "4"}}"#;
    assert_eq!(bars(text).unwrap_err(), "the bar week isn't a number");
    let without = Output::parse(r#"{"bars": "anything"}"#, &[]).unwrap();
    assert!(without.reading.bars.is_empty(), "as before there were bars");
}

#[test]
fn a_bar_has_a_label_and_may_suggest_no_text() {
    let keys = r#""label": "CLD", "percent": true, "bars": [
        {"id": "a", "name": "Session"},
        {"id": "b", "name": "Weekly", "text": false},
        {"id": "c", "name": "Fable", "label": "F\tBL-TOO-LONG"}]"#;
    let info = parse(&with(keys)).unwrap().describe();
    let bars: Vec<_> = info.bars.iter().map(|b| (b.label, b.text)).collect();
    assert_eq!(bars, [("CLD", true), ("WEEK", false), ("FBL-", true)]);
    let wrong = r#""percent": true, "bars": [{"id": "a", "name": "A", "text": 1}]"#;
    assert_eq!(parse(&with(wrong)).unwrap_err(), "text isn't true or false");
}

#[test]
fn every_reported_bar_is_handed_on_with_what_the_plugin_said() {
    let info = parse(&with(BARS)).unwrap().describe();
    let module = Module::new(Box::leak(Box::new(info)));
    let reading = Reading {
        detail: Some("Week".into()),
        bars: vec![Some(22.6), Some(48.0), None],
        ..Reading::percent(Some(48.0))
    };
    let used = [("a", Some((module, reading)))];
    assert_eq!(
        line(&used),
        concat!(
            r#"{"a":{"value":"48%","percent":48,"detail":"Week","#,
            r#""bars":{"session":23,"week":48}}}"#,
            "\n"
        )
    );
}

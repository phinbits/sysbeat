use std::path::Path;
use std::time::Duration;

use crate::manifest::Manifest;

fn parse(folder: &str, json: &str) -> Result<Vec<Manifest>, String> {
    Manifest::parse(&Path::new("/plugins").join(folder), json)
}

#[test]
fn what_it_lacks_is_the_bundled_one_s() {
    let mut bundled = crate::bundled::all_manifests();
    let bundled = bundled.find(|m| m.bundled == Some("claude")).unwrap();
    let bundled = bundled.describe();
    let own = parse("claude", r#"{"based_on": "claude"}"#)
        .unwrap()
        .remove(0);
    assert_eq!(own.folder, Path::new("/plugins/claude"));
    let own = own.describe();
    // The same command as before, so a module that was on stays on.
    assert_eq!(own.command, bundled.command);
    assert_eq!(own.command, Some("sysbeat usage claude"));
    assert_eq!(
        (own.key, own.name, own.label),
        (bundled.key, "Claude", "CLD")
    );
    assert_eq!((own.every, own.bars.len()), (bundled.every, 3));
    // It is an outside one: its page shows the command, and it is off at first.
    assert_eq!((own.customize, own.enabled), (None, false));
}

#[test]
fn a_key_of_its_own_replaces_the_bundled_one_as_a_whole() {
    let json = r#"{"based_on": "claude", "command": ["./my-usage.sh"], "interval": 60,
        "bars": [{"id": "session", "name": "Mine"}]}"#;
    let own = parse("mine", json).unwrap().remove(0);
    assert_eq!(own.command, ["./my-usage.sh"]);
    // Not the app's own usage command any more, so its least interval is gone.
    assert_eq!(own.interval, Duration::from_secs(60));
    assert_eq!(own.bars.len(), 1);
    assert_eq!(own.describe().key, "plugin.mine");
}

#[test]
fn only_instances_is_enough() {
    let json = r#"{"based_on": "codex", "instances": [
        {"id": "home", "name": "Codex"},
        {"id": "work", "name": "Codex work", "args": ["~/.codex-work"]}]}"#;
    let all = parse("codex", json).unwrap();
    let commands: Vec<_> = all.iter().map(|m| m.command.join(" ")).collect();
    assert_eq!(
        commands,
        ["sysbeat usage codex", "sysbeat usage codex ~/.codex-work"]
    );
}

#[test]
fn an_unknown_name_says_the_possible_ones() {
    for (name, said) in [(r#""clade""#, "clade"), ("7", ""), (r#""../x""#, "../x")] {
        let problem = parse("a", &format!(r#"{{"based_on": {name}}}"#)).unwrap_err();
        let names = "claude, agy, codex, opencode-go";
        assert_eq!(problem, format!("based_on \"{said}\" isn't one of {names}"));
    }
}

#[test]
fn what_it_says_is_checked_as_for_any_plugin() {
    let problem = |json| parse("a", json).unwrap_err();
    assert_eq!(
        problem(r#"{"based_on": "claude", "percent": false}"#),
        "bars need percent"
    );
    assert_eq!(
        problem(r#"{"based_on": "claude", "command": []}"#),
        "command isn't a list of texts"
    );
}

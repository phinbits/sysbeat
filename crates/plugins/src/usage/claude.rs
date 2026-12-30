//! Claude Code, through its own `/usage` command. Its login token is never read.

use std::process::Command;

use rune_json::Value;

use super::Limit;
use super::cli::{self, Session};
use crate::tools;

/// `/usage` is answered by Claude Code itself. A version that doesn't know it would send it as a
/// prompt: with a model that doesn't exist, the service refuses that, and nothing is used.
const ARGS: [&str; 12] = [
    "-p",
    "/usage",
    "--output-format",
    "json",
    "--settings",
    r#"{"remoteControlAtStartup":false,"disableAllHooks":true}"#,
    "--strict-mcp-config",
    "--no-session-persistence",
    "--tools",
    "",
    "--model",
    "sysbeat-no-model",
];

/// `folder` is the account's config folder, for another one than the usual.
pub fn measure(folder: Option<&str>) -> Result<Vec<Limit>, String> {
    let output = run(command(folder)?)?;
    parse(&output)
}

fn command(folder: Option<&str>) -> Result<Command, String> {
    let program = tools::find("claude").ok_or("Claude Code isn't installed")?;
    let mut command = cli::command(&program).map_err(|_| "Can't run Claude Code")?;
    command.args(ARGS);
    cli::use_account(&mut command, "CLAUDE_CONFIG_DIR", folder)?;
    Ok(command)
}

fn run(command: Command) -> Result<String, String> {
    let mut session = Session::start(command).map_err(|_| "Can't run Claude Code")?;
    session
        .rest()
        .map_err(|_| "Claude Code didn't answer".into())
}

fn parse(output: &str) -> Result<Vec<Limit>, String> {
    let json = rune_json::parse_owned(output.trim()).map_err(|_| "Claude Code gave no usage")?;
    let result = result(&json).ok_or("Claude Code gave no usage")?;
    // Anything else than 0 means a model was asked.
    if result.get("num_turns").and_then(Value::as_u64) != Some(0) {
        return Err("Update Claude Code to see its usage".into());
    }
    let text = result
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let limits: Vec<Limit> = text.lines().filter_map(limit).collect();
    if !limits.is_empty() {
        return Ok(limits);
    }
    // Without a subscription signed in, it only tells what the session cost.
    if text.contains("/login") || text.starts_with("Estimated cost") {
        return Err("Sign in to Claude Code with a subscription".into());
    }
    Err("Claude Code showed no limits".into())
}

/// With `"verbose": true` in the user's own settings it prints a list of messages, and the result is
/// one of them. Otherwise it is all there is.
fn result(json: &Value) -> Option<&Value> {
    let Some(messages) = json.as_array() else {
        return Some(json);
    };
    let kind = |message: &Value| message.get("type").and_then(Value::as_str) == Some("result");
    messages.iter().find(|message| kind(message))
}

/// "Current session: 15% used · 2h 33m of 5h · resets Dec 30 at 6:10am (Asia/Saigon)". Other lines
/// have percentages too, but of something else.
fn limit(line: &str) -> Option<Limit> {
    let (name, rest) = line.trim().strip_prefix("Current ")?.split_once(": ")?;
    let (used, rest) = rest.split_once("% used")?;
    let used: f32 = used.trim().parse().ok()?;
    let mut name = name.chars();
    let first = name.next()?.to_uppercase();
    let resets = rest.split('·').map(str::trim);
    let name: String = first.chain(name).collect();
    Some(Limit {
        id: id(&name),
        name,
        used: Some(used.clamp(0.0, 100.0)),
        resets: resets
            .filter(|part| part.starts_with("resets "))
            .map(short)
            .next(),
    })
}

/// Of the session, the week of all models, and the week of Fable. The wording around may change.
fn id(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    if name.starts_with("session") {
        return Some("session");
    }
    let rest = name.strip_prefix("week")?;
    if rest.contains("fable") {
        return Some("fable");
    }
    (!rest.contains('(') || rest.contains("all models")).then_some("week")
}

/// Without the time zone and the year, which leave no room in the panel.
fn short(resets: &str) -> String {
    let resets = resets.split(" (").next().unwrap_or(resets);
    match resets.split_once(", ") {
        Some((date, rest)) if rest.starts_with("20") => {
            let time = rest.split_once(' ').map_or("", |(_, time)| time);
            format!("{date} {time}")
        }
        _ => resets.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = r#"{"num_turns": 0, "result": "You are currently using your subscription to power your Claude Code usage\n\nCurrent session: 15% used · 2h 33m of 5h · resets Dec 30 at 6:10am (Asia/Saigon)\nCurrent week (all models): 46% used · day 4 of 7 · resets Jan 3, 2027 at 1am (Asia/Saigon)\nCurrent week (Fable): 2% used · resets Jan 3, 2027 at 1am (Asia/Saigon)\n\nWhat's contributing to your usage?\n  62%  Review sessions active over many hours"}"#;

    #[test]
    fn only_the_limits_are_taken() {
        let limits = parse(OUTPUT).unwrap();
        let shown: Vec<_> = limits
            .iter()
            .map(|l| {
                (
                    l.name.as_str(),
                    l.used.unwrap(),
                    l.resets.as_deref().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("Session", 15.0, "resets Dec 30 at 6:10am"),
                ("Week (all models)", 46.0, "resets Jan 3 at 1am"),
                ("Week (Fable)", 2.0, "resets Jan 3 at 1am"),
            ]
        );
    }

    #[test]
    fn a_verbose_answer_is_read_too() {
        let init = r#"{"type": "system", "subtype": "init", "tools": []}"#;
        let result = OUTPUT.replacen('{', r#"{"type": "result", "#, 1);
        let verbose = format!("[{init}, {result}]");
        assert_eq!(parse(&verbose), parse(OUTPUT));
        assert_eq!(parse(&result), parse(OUTPUT));
        for nothing in ["[]", &format!("[{init}]")] {
            assert_eq!(parse(nothing).unwrap_err(), "Claude Code gave no usage");
        }
    }

    #[test]
    fn a_limit_keeps_its_id_when_its_wording_changes() {
        for (name, expected) in [
            ("Session", Some("session")),
            ("Session (5h)", Some("session")),
            ("Week", Some("week")),
            ("Week (all models)", Some("week")),
            ("Week (Fable only)", Some("fable")),
            ("Week (Sonnet)", None),
            ("Month", None),
        ] {
            assert_eq!(id(name), expected, "{name}");
        }
    }

    #[test]
    fn without_limits_there_is_a_reason_and_no_zero() {
        let problem = |json| parse(json).unwrap_err();
        let signed_out = r#"{"num_turns": 0, "result": "Please run /login"}"#;
        let expected = "Sign in to Claude Code with a subscription";
        assert_eq!(problem(signed_out), expected);
        let cost_only = r#"{"num_turns": 0, "result": "Estimated cost: $0.00"}"#;
        assert_eq!(problem(cost_only), expected);
        let changed = r#"{"num_turns": 0, "result": "Session 15%"}"#;
        assert_eq!(problem(changed), "Claude Code showed no limits");
        let prompted = r#"{"num_turns": 1, "result": "Current session: 1% used"}"#;
        assert_eq!(problem(prompted), "Update Claude Code to see its usage");
        assert_eq!(problem("Loading"), "Claude Code gave no usage");
    }
}

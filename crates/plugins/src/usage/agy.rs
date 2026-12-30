//! Antigravity, through `agy usage`. It has one account.

use rune_json::Value;

use super::cli::{self, Session};
use super::{Limit, time};
use crate::tools;

pub fn measure() -> Result<Vec<Limit>, String> {
    let program = tools::find("agy").ok_or("agy isn't installed")?;
    let mut command = cli::command(&program).map_err(|_| "Can't run agy")?;
    command
        .args(["usage", "--json"])
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    let mut session = Session::start(command).map_err(|_| "Can't run agy")?;
    let output = session.rest().map_err(|_| "agy didn't answer")?;
    parse(&output)
}

fn parse(output: &str) -> Result<Vec<Limit>, String> {
    let json = rune_json::parse_owned(output.trim()).map_err(|_| "No usage. Sign in to agy?")?;
    if json.get("status").and_then(Value::as_str) != Some("SUCCESS") {
        return Err("agy couldn't show usage. Sign in?".into());
    }
    let data = json.get("command").and_then(|c| c.get("data"));
    let groups = data.and_then(|d| d.get("groups")).and_then(Value::as_array);
    let limits: Vec<Limit> = groups.unwrap_or_default().iter().flat_map(group).collect();
    if limits.is_empty() {
        return Err("agy showed no limits".into());
    }
    Ok(limits)
}

fn group(group: &Value) -> Vec<Limit> {
    let name = group
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = name.trim_end_matches(" Models").trim_end_matches(" models");
    let buckets = group.get("buckets").and_then(Value::as_array);
    let buckets = buckets.unwrap_or_default().iter();
    buckets.filter_map(|bucket| limit(name, bucket)).collect()
}

fn limit(group: &str, bucket: &Value) -> Option<Limit> {
    let window = bucket.get("window").and_then(Value::as_str)?;
    let window = if window == "weekly" { "week" } else { window };
    let left = bucket.get("remaining_fraction").and_then(Value::as_f64);
    let reset = bucket.get("reset_time").and_then(Value::as_str);
    Some(Limit {
        id: id(group, window),
        name: format!("{group} {window}"),
        used: left.map(|left| ((1.0 - left) * 100.0).clamp(0.0, 100.0) as f32),
        resets: reset.and_then(time::parse).map(time::resets),
    })
}

/// Of Gemini's limits and of those Claude shares with others, each for 5 hours and for a week.
fn id(group: &str, window: &str) -> Option<&'static str> {
    let group = group.to_lowercase();
    match (group.contains("gemini"), group.contains("claude"), window) {
        (true, false, "5h") => Some("gemini-5h"),
        (true, false, "week") => Some("gemini-week"),
        (false, true, "5h") => Some("claude-5h"),
        (false, true, "week") => Some("claude-week"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_used_is_what_does_not_remain() {
        let output = r#"{"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini Models", "buckets": [
                {"window": "weekly", "remaining_fraction": 0.75, "reset_time": "2020-01-01T00:00:00Z"},
                {"window": "5h"}]},
            {"name": "Claude and GPT models", "buckets": [{"window": "weekly", "remaining_fraction": 1}]}
        ]}}}"#;
        let limits = parse(output).unwrap();
        let shown: Vec<_> = limits.iter().map(|l| (l.name.as_str(), l.used)).collect();
        assert_eq!(
            shown,
            [
                ("Gemini week", Some(25.0)),
                ("Gemini 5h", None),
                ("Claude and GPT week", Some(0.0)),
            ]
        );
        let ids: Vec<_> = limits.iter().map(|l| l.id).collect();
        assert_eq!(
            ids,
            [Some("gemini-week"), Some("gemini-5h"), Some("claude-week")]
        );
        assert_eq!(limits[0].resets.as_deref(), Some("resets now"));
        assert_eq!(limits[1].resets, None);
        for bad in [
            "",
            "[]",
            r#"{"status": "ERROR"}"#,
            r#"{"status": "SUCCESS"}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}

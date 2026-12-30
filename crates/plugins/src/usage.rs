//! The app's helper mode, `sysbeat usage <tool> [account]`: asks one AI tool how much of its limits
//! is used, and prints that as one line of the plugin format. It runs as the command of a bundled
//! plugin, so whatever it starts is stopped with it.
//!
//! It never sends a model prompt and never prints a key.

mod agy;
mod claude;
mod cli;
mod codex;
mod opencode;
mod time;

use std::io::Write;
use std::time::Duration;

use rune_json::Value;

pub use opencode::key_known as opencode_key_known;

/// The argument that asks the app for this mode.
pub const MODE: &str = "usage";
/// The key that is `true` in the line of a check that failed. It is between this mode and the app, and
/// no part of the plugin format.
pub const FAILED: &str = "failed";

/// How often one account of a tool may be asked.
pub fn shortest() -> Duration {
    Duration::from_secs(5 * 60)
}

/// How long after a failed check of a tool the next one is at the earliest.
pub fn retry_after(tool: &str) -> Duration {
    // Claude's service refuses frequent requests, and more of them don't end that sooner.
    let minutes = if tool == "claude" { 15 } else { 0 };
    Duration::from_secs(minutes * 60)
}

/// Whether `line`, which one of the commands of this mode printed, says that the check failed.
pub fn has_failed(line: &str) -> bool {
    let json = rune_json::parse_owned(line).ok();
    json.and_then(|json| json.get(FAILED)?.as_bool()) == Some(true)
}

/// One limit of an account.
#[derive(Debug, PartialEq)]
struct Limit {
    /// Names its bar. One without stays in the panel only.
    id: Option<&'static str>,
    name: String,
    /// In percent.
    used: Option<f32>,
    /// When it starts over.
    resets: Option<String>,
}

/// Prints the line for `args`, which are what follows [`MODE`].
pub fn run(args: &[String]) {
    let tool = args.first().map(String::as_str).unwrap_or_default();
    let account = args.get(1).map(String::as_str);
    let line = line(measure(tool, account));
    // Nobody is there to tell if this fails.
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn measure(tool: &str, account: Option<&str>) -> Result<Vec<Limit>, String> {
    match tool {
        "claude" => claude::measure(account),
        "codex" => codex::measure(account),
        "agy" if account.is_none() => agy::measure(),
        "agy" => Err("agy has only one account".into()),
        "opencode-go" => opencode::measure(account),
        _ => Err("Usage is for claude, agy, codex or opencode-go".into()),
    }
}

/// The fullest limit is the plugin's own percentage, and each goes in the panel.
fn line(limits: Result<Vec<Limit>, String>) -> String {
    let json = match limits {
        Err(why) => failure(why),
        Ok(limits) => {
            let known = limits.iter().filter_map(|l| Some((l.used?, &l.name)));
            let fullest = known.max_by(|a, b| a.0.total_cmp(&b.0));
            let (used, name) = fullest.unzip();
            let mut entries = vec![
                ("percent", used.map(f64::from).into()),
                ("detail", name.cloned().into()),
                ("lines", Value::Array(limits.iter().map(bar).collect())),
            ];
            let bars: Vec<(&str, Value)> = limits
                .iter()
                .filter_map(|l| Some((l.id?, l.used.map(f64::from).into())))
                .collect();
            if !bars.is_empty() {
                entries.push(("bars", object(bars)));
            }
            object(entries)
        }
    };
    // Only a number that isn't finite can't be written.
    let failed = || r#"{"failed": true, "detail": "Can't write usage"}"#.to_owned();
    rune_json::to_string(&json).unwrap_or_else(|_| failed())
}

pub(crate) fn failure(why: String) -> Value {
    object(vec![(FAILED, true.into()), ("detail", why.into())])
}

fn object(entries: Vec<(&str, Value)>) -> Value {
    let entries = entries.into_iter().map(|(k, v)| (k.to_owned(), v));
    Value::Object(entries.collect())
}

fn bar(limit: &Limit) -> Value {
    let used = limit
        .used
        .map_or_else(|| "unknown".to_owned(), |used| format!("{used:.0}%"));
    let text = match &limit.resets {
        Some(resets) => format!("{used}, {resets}"),
        None => used,
    };
    Value::Array(vec![
        limit.name.clone().into(),
        text.into(),
        limit.used.map(f64::from).into(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declared::Bar;
    use crate::output::Output;

    #[test]
    fn the_line_is_in_the_plugin_format() {
        let limit = |name: &str, used| Limit {
            id: (name == "Week").then_some("week"),
            name: name.into(),
            used,
            resets: Some("resets in 2 h".into()),
        };
        let limits = vec![limit("Session", Some(15.0)), limit("Week", Some(46.0))];
        let week = [Bar {
            id: "week".into(),
            name: "Week".into(),
            on: true,
            label: None,
            text: true,
        }];
        let output = Output::parse(&line(Ok(limits)), &week).unwrap();
        assert_eq!(output.reading.bars, [Some(46.0)]);
        assert_eq!(output.reading.levels[0], Some(46.0));
        assert_eq!(output.reading.detail.as_deref(), Some("Week"));
        assert_eq!(output.lines.len(), 2);
        let unknown = Output::parse(&line(Ok(vec![limit("Week", None)])), &week).unwrap();
        assert_eq!(unknown.reading.levels[0], None);
        let failed = Output::parse(&line(Err("Sign in to Codex".into())), &week).unwrap();
        assert_eq!(failed.reading.detail.as_deref(), Some("Sign in to Codex"));
        assert!(has_failed(&line(Err("Sign in to Codex".into()))));
        assert!(!has_failed(&line(Ok(vec![limit("Week", None)]))));
    }

    #[test]
    fn a_tool_that_is_asked_wrongly_says_so() {
        assert!(measure("vim", None).is_err());
        assert!(measure("agy", Some("x")).is_err());
    }
}

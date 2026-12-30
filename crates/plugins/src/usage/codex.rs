//! Codex, through its app server, which speaks JSON-RPC, one message to a line.

use std::process::Stdio;

use rune_json::Value;
use sysbeat_core::format;

use super::cli::{self, Session};
use super::{Limit, time};
use crate::tools;

const HELLO: [&str; 3] = [
    r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"sysbeat","version":"1"}}}"#,
    r#"{"method":"initialized"}"#,
    r#"{"id":2,"method":"account/rateLimits/read"}"#,
];
/// The id of the last of them.
const ASKED: u64 = 2;

/// `folder` is the account's home folder of Codex, for another one than the usual.
pub fn measure(folder: Option<&str>) -> Result<Vec<Limit>, String> {
    let program = tools::find("codex").ok_or("Codex isn't installed")?;
    let mut command = cli::command(&program).map_err(|_| "Can't run Codex")?;
    command
        .args(["-s", "read-only", "-a", "never", "app-server"])
        .stdin(Stdio::piped());
    cli::use_account(&mut command, "CODEX_HOME", folder)?;
    let session = Session::start(command).map_err(|_| "Can't run Codex")?;
    parse(&ask(session)?)
}

/// The answer to the question, among whatever else the server says.
fn ask(mut session: Session) -> Result<Value, String> {
    for message in HELLO {
        session.send(message).map_err(|_| "Codex ended too soon")?;
    }
    loop {
        let line = session.line().map_err(|_| "Codex didn't answer")?;
        let line = line.ok_or("Codex ended without an answer")?;
        let Ok(message) = rune_json::parse_owned(line.trim()) else {
            continue;
        };
        let id = message.get("id").and_then(Value::as_u64);
        // An error may also answer the greeting.
        if id == Some(ASKED) || id.is_some() && message.get("error").is_some() {
            return Ok(message);
        }
    }
}

fn parse(message: &Value) -> Result<Vec<Limit>, String> {
    if let Some(error) = message.get("error") {
        return Err(reason(error));
    }
    let result = message.get("result").ok_or("Codex gave no usage")?;
    let buckets = result.get("rateLimitsByLimitId").and_then(Value::as_object);
    let limits: Vec<Limit> = match buckets.filter(|b| !b.is_empty()) {
        Some(buckets) => {
            let several = buckets.len() > 1;
            let buckets = buckets.iter();
            let named = buckets.map(|(id, one)| Bucket {
                name: name_of(id, one).filter(|_| several),
                // Of several, only Codex's own has bars.
                main: !several || id == "codex",
                snapshot: one,
            });
            named.flat_map(snapshot).collect()
        }
        None => result
            .get("rateLimits")
            .map(|one| {
                snapshot(Bucket {
                    name: None,
                    main: true,
                    snapshot: one,
                })
            })
            .unwrap_or_default(),
    };
    if limits.is_empty() {
        return Err("Codex showed no limits".into());
    }
    Ok(limits)
}

fn reason(error: &Value) -> String {
    let message = error.get("message").and_then(Value::as_str);
    let message = message.unwrap_or_default().to_ascii_lowercase();
    let signed_out = ["401", "unauthorized", "auth", "log in", "login"];
    if signed_out.iter().any(|sign| message.contains(sign)) {
        "Sign in to Codex".into()
    } else {
        "Codex couldn't read its limits".into()
    }
}

fn name_of<'a>(id: &'a str, snapshot: &'a Value) -> Option<&'a str> {
    let name = snapshot.get("limitName").and_then(Value::as_str);
    Some(name.unwrap_or(id))
}

/// One set of rate limits.
#[derive(Clone, Copy)]
struct Bucket<'a> {
    name: Option<&'a str>,
    main: bool,
    snapshot: &'a Value,
}

fn snapshot(bucket: Bucket) -> Vec<Limit> {
    let windows = ["primary", "secondary"].iter();
    let windows = windows.filter_map(|key| bucket.snapshot.get(key));
    windows.filter_map(|one| window(bucket, one)).collect()
}

/// `None` for a `null` one.
fn window(bucket: Bucket, window: &Value) -> Option<Limit> {
    let used = window.get("usedPercent")?.as_f64()?;
    let minutes = window.get("windowDurationMins").and_then(Value::as_u64);
    let span = match minutes {
        Some(10080) => "Week".to_owned(),
        Some(minutes @ 1440..) => format::uptime(minutes.saturating_mul(60)),
        Some(minutes) => format::minutes(u32::try_from(minutes).unwrap_or(0)),
        None => "Limit".to_owned(),
    };
    let id = match minutes {
        Some(10080) => Some("week"),
        Some(1..1440) => Some("session"),
        _ => None,
    };
    let name = match bucket.name {
        Some(bucket) => format!("{bucket} {span}"),
        None => span,
    };
    let reset = window.get("resetsAt").and_then(Value::as_i64);
    Some(Limit {
        id: id.filter(|_| bucket.main),
        name,
        used: Some(used.clamp(0.0, 100.0) as f32),
        resets: reset.map(time::resets),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(json: &str) -> Result<Vec<Limit>, String> {
        parse(&rune_json::parse_owned(json).unwrap())
    }

    /// Shaped as `codex app-server generate-json-schema` says, not as a real account answered.
    #[test]
    fn windows_that_are_there_are_listed() {
        let one = r#"{"id": 2, "result": {"rateLimits": {
            "primary": {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1},
            "secondary": null}}}"#;
        let limits = parsed(one).unwrap();
        assert_eq!(
            (limits[0].name.as_str(), limits[0].used),
            ("5 h", Some(12.0))
        );
        assert_eq!(limits[0].resets.as_deref(), Some("resets now"));
        assert_eq!((limits.len(), limits[0].id), (1, Some("session")));
        let two = r#"{"id": 2, "result": {"rateLimits": {}, "rateLimitsByLimitId": {
            "codex": {"limitName": null, "secondary": {"usedPercent": 40, "windowDurationMins": 10080}},
            "other": {"limitName": "Extra", "primary": {"usedPercent": 5}}}}}"#;
        let names: Vec<_> = parsed(two).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["codex Week", "Extra Limit"]);
        let ids: Vec<_> = parsed(two).unwrap().into_iter().map(|l| l.id).collect();
        assert_eq!(ids, [Some("week"), None]);
    }

    #[test]
    fn an_error_says_what_to_do() {
        let signed_out = r#"{"id": 2, "error": {"code": -1, "message": "401 Unauthorized"}}"#;
        assert_eq!(parsed(signed_out).unwrap_err(), "Sign in to Codex");
        let other = r#"{"id": 2, "error": {"code": -1, "message": "boom"}}"#;
        assert_eq!(parsed(other).unwrap_err(), "Codex couldn't read its limits");
        let empty = r#"{"id": 2, "result": {"rateLimits": {"primary": null}}}"#;
        assert!(parsed(empty).is_err() && parsed(r#"{"id": 2}"#).is_err());
    }
}

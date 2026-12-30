//! OpenCode Go, through its usage endpoint, asked with the system's `curl`. The key goes to `curl`
//! on its input, so it is in no command line, and nothing here prints it.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use rune_json::Value;

use super::cli::{self, Session};
use super::{Limit, time};
use crate::tools;

const URL: &str = "https://opencode.ai/inference/go/v1/usage";
const VARIABLE: &str = "OPENCODE_API_KEY";
/// The entry of OpenCode's own `auth.json`.
const ENTRY: &str = "opencode-go";

/// Whether there is a key without being told where.
pub fn key_known() -> bool {
    key(None).is_ok()
}

pub fn measure(source: Option<&str>) -> Result<Vec<Limit>, String> {
    let (status, body) = request(&key(source)?)?;
    match status.as_str() {
        "200" => parse(&body),
        "401" => Err("OpenCode Go refused the key".into()),
        "403" => Err("No OpenCode Go subscription".into()),
        "000" => Err("Can't reach opencode.ai".into()),
        _ => Err("opencode.ai gave an error".into()),
    }
}

/// `source` is `env:NAME`, or a file that holds the key alone or is an `auth.json` of OpenCode.
/// Without one: the usual variable, then OpenCode's own file.
fn key(source: Option<&str>) -> Result<String, String> {
    let variable = |name: &str| env::var(name).ok().filter(|key| !key.is_empty());
    let key = match source {
        None => variable(VARIABLE).or_else(|| from_file(&own_file()?)),
        Some(source) => match source.strip_prefix("env:") {
            Some(name) => variable(name),
            None => from_file(&tools::home_path(source)),
        },
    };
    // It goes into a file for curl, between quotes.
    let plain = |c: char| c.is_ascii_graphic() && c != '"' && c != '\\';
    let key = key.filter(|key| key.chars().all(plain));
    key.ok_or_else(|| "No OpenCode Go key found".into())
}

/// Where OpenCode keeps it, on every system.
fn own_file() -> Option<PathBuf> {
    let data = env::var_os("XDG_DATA_HOME").filter(|folder| !folder.is_empty());
    let data = data.map(PathBuf::from);
    let data = data.or_else(|| Some(env::home_dir()?.join(".local/share")));
    Some(data?.join("opencode/auth.json"))
}

fn from_file(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim();
    if !text.starts_with('{') {
        return Some(text.to_owned()).filter(|key| !key.is_empty());
    }
    let json = rune_json::parse_owned(text).ok()?;
    let key = json.get(ENTRY)?.get("key")?.as_str()?;
    Some(key.to_owned()).filter(|key| !key.is_empty())
}

/// The status and the body.
fn request(key: &str) -> Result<(String, String), String> {
    let program = if cfg!(windows) {
        let system = env::var_os("SystemRoot").map(PathBuf::from);
        system.map(|root| root.join("System32\\curl.exe"))
    } else {
        Some(PathBuf::from("/usr/bin/curl"))
    };
    let program = program.filter(|p| p.is_file()).ok_or("curl is missing")?;
    let mut command = cli::command(&program).map_err(|_| "Can't run curl")?;
    // `-q` first: no settings of the user's own.
    command
        .args(["-q", "--silent", "--max-time", "20", "--config", "-"])
        .stdin(Stdio::piped());
    let mut session = Session::start(command).map_err(|_| "Can't run curl")?;
    let config = format!(
        "url = \"{URL}\"\nheader = \"Authorization: Bearer {key}\"\nwrite-out = \"\\n%{{http_code}}\""
    );
    session.send(&config).map_err(|_| "Can't run curl")?;
    session.close_input();
    let output = session.rest().map_err(|_| "opencode.ai didn't answer")?;
    let (body, status) = output.rsplit_once('\n').ok_or("Can't reach opencode.ai")?;
    Ok((status.trim().to_owned(), body.to_owned()))
}

fn parse(body: &str) -> Result<Vec<Limit>, String> {
    let json = rune_json::parse_owned(body).map_err(|_| "opencode.ai gave no usage")?;
    let usage = json.get("usage").ok_or("opencode.ai gave no usage")?;
    let windows = [
        ("rolling", "session", "Rolling"),
        ("weekly", "week", "Week"),
        ("monthly", "month", "Month"),
    ];
    let limits: Vec<Limit> = windows
        .iter()
        .filter_map(|(key, id, name)| limit((id, name), usage.get(key)?))
        .collect();
    if limits.is_empty() {
        return Err("OpenCode Go showed no limits".into());
    }
    Ok(limits)
}

fn limit((id, name): (&'static str, &str), window: &Value) -> Option<Limit> {
    let used = window.get("percent")?.as_f64()?;
    let reset = window.get("resetsAt").and_then(Value::as_str);
    Some(Limit {
        id: Some(id),
        name: name.to_owned(),
        used: Some(used.clamp(0.0, 100.0) as f32),
        resets: reset.and_then(time::parse).map(time::resets),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_file_holds_the_key_or_is_opencode_s_own() {
        let folder = env::temp_dir().join(format!("sysbeat-key-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let read = |text: &str| {
            let file = folder.join("key");
            std::fs::write(&file, text).unwrap();
            key(file.to_str())
        };
        assert_eq!(read(" sk-fake \n").unwrap(), "sk-fake");
        let own = r#"{"opencode-go": {"type": "api", "key": "sk-fake"}}"#;
        assert_eq!(read(own).unwrap(), "sk-fake");
        for bad in ["", "{}", "two words", "a\"b", r#"{"other": {"key": "x"}}"#] {
            assert_eq!(read(bad).unwrap_err(), "No OpenCode Go key found", "{bad}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn each_window_is_a_limit() {
        let body = r#"{"usage": {
            "rolling": {"status": "ok", "percent": 30, "resetsAt": "2020-01-01T00:00:00.000Z"},
            "weekly": {"percent": 120}, "monthly": {}}}"#;
        let limits = parse(body).unwrap();
        let shown: Vec<_> = limits.iter().map(|l| (l.name.as_str(), l.used)).collect();
        assert_eq!(shown, [("Rolling", Some(30.0)), ("Week", Some(100.0))]);
        assert!(parse("<html>").is_err() && parse(r#"{"usage": {}}"#).is_err());
    }
}

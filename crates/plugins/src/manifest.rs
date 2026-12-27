use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rune_json::Value;
use sysbeat_core::{Alert, Graph, Info, Part};

use crate::runner::Runner;

const INTERVAL: u64 = 10;
const LONGEST_INTERVAL: u64 = 24 * 60 * 60;
const NAME: usize = 24;
const LABEL: usize = 4;
/// More belongs in a script.
const COMMAND: usize = 300;
/// Of the file, in bytes.
const SIZE: u64 = 64 * 1024;
/// Room in the gauge, in characters.
const CHARS: std::ops::RangeInclusive<u64> = 3..=10;
const CHAR_WIDTH: f32 = 6.5;

/// A checked `plugin.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub folder: PathBuf,
    /// The folder's name, which tells plugins apart.
    id: String,
    name: String,
    label: String,
    pub command: Vec<String>,
    pub interval: Duration,
    /// Whether it reports a percentage, for bars, charts and alerts.
    percent: bool,
    chars: u64,
}

impl Manifest {
    pub fn read(folder: &Path, file: &str) -> Result<Self, String> {
        let mut json = String::new();
        std::fs::File::open(folder.join(file))
            .and_then(|file| file.take(SIZE + 1).read_to_string(&mut json))
            .map_err(|e| e.to_string())?;
        if json.len() as u64 > SIZE {
            return Err("plugin.json is too large".into());
        }
        Self::parse(folder, &json)
    }

    pub fn parse(folder: &Path, json: &str) -> Result<Self, String> {
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if id.is_empty() || id.len() > 32 || !id.chars().all(plain) {
            return Err("name its folder with letters, digits, - and _".into());
        }
        let json = rune_json::parse_owned(json).map_err(|e| e.to_string())?;
        if json.as_object().is_none() {
            return Err("plugin.json isn't an object".into());
        }
        let name = text(&json, "name")?.ok_or("name is missing")?;
        let label = text(&json, "label")?.unwrap_or_else(|| name.to_uppercase());
        let interval = number(&json, "interval", 1..=LONGEST_INTERVAL)?.unwrap_or(INTERVAL);
        Ok(Self {
            folder: folder.to_owned(),
            id: id.into_owned(),
            name: name.chars().take(NAME).collect(),
            label: label.chars().take(LABEL).collect(),
            command: command(&json)?,
            interval: Duration::from_secs(interval),
            percent: match json.get("percent") {
                None => false,
                Some(percent) => percent.as_bool().ok_or("percent isn't true or false")?,
            },
            chars: number(&json, "chars", CHARS)?.unwrap_or(LABEL as u64),
        })
    }

    pub fn describe(&self) -> Info {
        let leak = |text: String| &*Box::leak(text.into_boxed_str());
        let manifest = self.clone();
        let start = move || Runner::start(&manifest);
        let described = Info {
            key: leak(format!("plugin.{}", self.id)),
            name: leak(self.name.clone()),
            label: leak(self.label.clone()),
            width: self.chars as f32 * CHAR_WIDTH,
            enabled: false,
            command: Some(leak(display(&self.command))),
            start: Box::leak(Box::new(move || Ok(Box::new(start()) as _))),
            ..Info::PERCENT
        };
        if self.percent {
            return Info {
                alert: Some(Alert {
                    limits: &[80, 90, 95],
                    below: false,
                    title: leak(format!("{} is high", self.name)),
                    text: "At {}.",
                }),
                ..described
            };
        }
        Info {
            graph: Graph::Nothing,
            parts: &[Part::Label, Part::Value],
            default_parts: &[Part::Label, Part::Value],
            ..described
        }
    }
}

fn text(json: &Value, key: &str) -> Result<Option<String>, String> {
    let Some(value) = json.get(key) else {
        return Ok(None);
    };
    let text = value.as_str().map(str::trim).filter(|t| !t.is_empty());
    let text = text.ok_or_else(|| format!("{key} isn't a text"))?;
    Ok(Some(text.to_owned()))
}

fn number(
    json: &Value,
    key: &str,
    range: std::ops::RangeInclusive<u64>,
) -> Result<Option<u64>, String> {
    let Some(value) = json.get(key) else {
        return Ok(None);
    };
    let number = value.as_u64().filter(|n| range.contains(n));
    let expected = || format!("{key} isn't from {} to {}", range.start(), range.end());
    number.ok_or_else(expected).map(Some)
}

/// The command as the user gets to see it before turning the plugin on, so it must not hide
/// anything: each word stands apart, and whatever isn't plain is spelled out.
fn display(command: &[String]) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./\\:=,@%+~".contains(c);
    let words = command.iter().map(|word| {
        if !word.is_empty() && word.chars().all(plain) {
            return word.clone();
        }
        let spelled = word.chars().map(|c| match c {
            '"' | '\\' => format!("\\{c}"),
            ' '..='~' => c.to_string(),
            c => c.escape_default().to_string(),
        });
        format!("\"{}\"", spelled.collect::<String>())
    });
    words.collect::<Vec<_>>().join(" ")
}

fn command(json: &Value) -> Result<Vec<String>, String> {
    let words = json.get("command").and_then(Value::as_array);
    let text = |word: &Value| Some(word.as_str()?.to_owned());
    let words: Option<Option<Vec<String>>> = words.map(|words| words.iter().map(text).collect());
    match words {
        Some(Some(words)) if display(&words).len() > COMMAND => {
            Err("command is too long, put it in a script".into())
        }
        Some(Some(words)) if !words.is_empty() => Ok(words),
        _ => Err("command isn't a list of texts".into()),
    }
}

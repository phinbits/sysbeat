use rune_json::Value;
use sysbeat_core::{Line, Reading};

const LINES: usize = 20;
const LONGEST: usize = 80;

/// What a plugin said last. Its output is untrusted: too much is cut, and what isn't as expected is
/// an error to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub reading: Reading,
    pub lines: Vec<Line>,
}

impl Output {
    pub fn parse(json: &str) -> Result<Self, String> {
        let json = rune_json::parse_owned(json).map_err(|e| format!("not JSON: {e}"))?;
        if json.as_object().is_none() {
            return Err("its output isn't an object".into());
        }
        let percent = match json.get("percent") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_f64().ok_or("percent isn't a number")?),
        };
        let reading = Reading {
            text: field(&json, "value")?.filter(|text| !text.is_empty()),
            detail: field(&json, "detail")?,
            ..Reading::percent(percent.map(|p| p.clamp(0.0, 100.0) as f32))
        };
        let lines = match json.get("lines") {
            None | Some(Value::Null) => &[],
            Some(lines) => lines.as_array().ok_or("lines isn't a list")?,
        };
        let lines: Result<_, String> = lines.iter().take(LINES).map(line).collect();
        Ok(Self {
            reading,
            lines: lines?,
        })
    }

    /// Stands in for a reading, and says why there is none.
    pub fn failed(why: &str) -> Self {
        Self {
            reading: Reading {
                detail: Some(tidy(why)),
                ..Reading::default()
            },
            lines: Vec::new(),
        }
    }
}

/// `["Name", "value"]`, or `["Caption"]`.
fn line(line: &Value) -> Result<Line, String> {
    const EXPECTED: &str = "a line isn't a name and a value";
    let parts = line.as_array().ok_or(EXPECTED)?;
    let parts: Option<Vec<String>> = parts.iter().map(plain).collect();
    match parts.ok_or(EXPECTED)?.as_mut_slice() {
        [caption] => Ok(Line::Caption(std::mem::take(caption))),
        [name, value] => Ok(Line::fact(
            std::mem::take(name),
            Some(std::mem::take(value)),
        )),
        _ => Err(EXPECTED.into()),
    }
}

fn field(json: &Value, key: &str) -> Result<Option<String>, String> {
    match json.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => plain(value)
            .map(Some)
            .ok_or_else(|| format!("{key} isn't a text or a number")),
    }
}

fn plain(value: &Value) -> Option<String> {
    let number = || Some(value.as_f64()?.to_string());
    let text = value.as_str().map(str::to_owned).or_else(number)?;
    Some(tidy(&text))
}

fn tidy(text: &str) -> String {
    let text = text.trim().chars().filter(|c| !c.is_control());
    text.take(LONGEST).collect()
}

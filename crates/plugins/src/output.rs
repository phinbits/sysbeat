use rune_json::Value;
use sysbeat_core::{Line, Reading};

use crate::declared::Bar;
use crate::text::shown;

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
    /// `declared` are the bars the plugin can report.
    pub fn parse(json: &str, declared: &[Bar]) -> Result<Self, String> {
        let json = rune_json::parse_owned(json).map_err(|e| format!("not JSON: {e}"))?;
        if json.as_object().is_none() {
            return Err("its output isn't an object".into());
        }
        let percent = json.get("percent").map_or(Ok(None), percent)?;
        let reading = Reading {
            text: field(&json, "value")?.filter(|text| !text.is_empty()),
            detail: field(&json, "detail")?,
            bars: bars(&json, declared)?,
            ..Reading::percent(percent)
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
                detail: Some(shown(why, LONGEST)),
                ..Reading::default()
            },
            lines: Vec::new(),
        }
    }
}

/// One for each declared one, or none when none of them is known. Others are ignored.
fn bars(json: &Value, declared: &[Bar]) -> Result<Vec<Option<f32>>, String> {
    let bars = match json.get("bars") {
        Some(bars) if !declared.is_empty() && !matches!(bars, Value::Null) => bars,
        _ => return Ok(Vec::new()),
    };
    if bars.as_object().is_none() {
        return Err("bars isn't an object of percentages".into());
    }
    let level = |bar: &Bar| {
        let level = bars.get(&bar.id).map_or(Ok(None), percent);
        level.map_err(|_| format!("the bar {} isn't a number", bar.id))
    };
    let levels: Vec<_> = declared.iter().map(level).collect::<Result<_, _>>()?;
    let known = levels.iter().any(Option::is_some);
    Ok(if known { levels } else { Vec::new() })
}

/// `["Name", "value"]`, `["Caption"]`, or `["Name", "text", percent]` for a bar.
fn line(line: &Value) -> Result<Line, String> {
    const EXPECTED: &str = "a line isn't a name and a value";
    let parts = line.as_array().ok_or(EXPECTED)?;
    if let [name, text, level] = parts {
        return Ok(Line::Level {
            name: plain(name).ok_or(EXPECTED)?,
            text: plain(text).ok_or(EXPECTED)?,
            percent: percent(level)?,
        });
    }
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

/// `null` is an unknown one.
fn percent(value: &Value) -> Result<Option<f32>, String> {
    if matches!(value, Value::Null) {
        return Ok(None);
    }
    let number = value.as_f64().ok_or("percent isn't a number")?;
    Ok(Some(number.clamp(0.0, 100.0) as f32))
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
    Some(shown(&text, LONGEST))
}

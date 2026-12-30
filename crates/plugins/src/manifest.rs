use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rune_json::Value;
use sysbeat_core::{Alert, BarInfo, Coloring, Graph, Info, Part};

use crate::colors;
use crate::declared::{self, Bar, Setting};
use crate::instances::{Instance, instances};
use crate::runner::Runner;
use crate::text::{shown, shown_text};
use crate::uses::uses;
use crate::{based_on, tools, usage};

const INTERVAL: u64 = 10;
const LONGEST_INTERVAL: u64 = 24 * 60 * 60;
pub const NAME: usize = 24;
pub const LABEL: usize = 4;
/// More belongs in a script.
const COMMAND: usize = 300;
/// Of the file, in bytes.
pub const SIZE: u64 = 64 * 1024;
/// Room in the gauge, in characters.
const CHARS: std::ops::RangeInclusive<u64> = 3..=10;
const CHAR_WIDTH: f32 = 6.5;

/// One module of a checked `plugin.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub folder: PathBuf,
    /// The folder's name, which tells plugins apart, then the instance's id if there are any.
    id: String,
    name: String,
    label: String,
    pub command: Vec<String>,
    pub interval: Duration,
    /// Whether it reports a percentage, for bars, charts and alerts.
    percent: bool,
    chars: u64,
    colors: Coloring,
    /// Those it can report.
    pub bars: Vec<Bar>,
    /// Its own options.
    pub options: Vec<Setting>,
    /// Keys of the modules whose readings the command gets.
    pub uses: Vec<String>,
    /// The plugin's name if it comes with the app.
    pub bundled: Option<&'static str>,
}

impl Manifest {
    pub fn read(folder: &Path, file: &str) -> Result<Vec<Self>, String> {
        let mut json = String::new();
        std::fs::File::open(folder.join(file))
            .and_then(|file| file.take(SIZE + 1).read_to_string(&mut json))
            .map_err(|e| e.to_string())?;
        if json.len() as u64 > SIZE {
            return Err("plugin.json is too large".into());
        }
        Self::parse(folder, &json)
    }

    /// One manifest, or one for each entry of `instances`.
    pub fn parse(folder: &Path, json: &str) -> Result<Vec<Self>, String> {
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        if !is_id(&id) {
            return Err("name its folder with letters, digits, - and _".into());
        }
        let json = rune_json::parse_owned(json).map_err(|e| e.to_string())?;
        if json.as_object().is_none() {
            return Err("plugin.json isn't an object".into());
        }
        let json = based_on::resolve(json)?;
        let name = shown_text(&json, "name", NAME)?.ok_or("name is missing")?;
        let label = shown_text(&json, "label", LABEL)?;
        let interval = number(&json, "interval", 1..=LONGEST_INTERVAL)?.unwrap_or(INTERVAL);
        let percent = match json.get("percent") {
            None => false,
            Some(percent) => percent.as_bool().ok_or("percent isn't true or false")?,
        };
        let base = Self {
            folder: folder.to_owned(),
            id: id.into_owned(),
            label: label.unwrap_or_else(|| label_of(&name)),
            name,
            command: command(&json)?,
            interval: Duration::from_secs(interval),
            percent,
            chars: number(&json, "chars", CHARS)?.unwrap_or(LABEL as u64),
            colors: colors::suggested(&json, percent)?,
            bars: declared::bars(&json, percent)?,
            options: declared::options(&json)?,
            uses: uses(&json)?,
            bundled: None,
        };
        let all = match instances(&json)? {
            None => vec![base],
            Some(list) => {
                let all = list.into_iter().map(|one| base.instance(one));
                all.collect::<Result<_, _>>()?
            }
        };
        Ok(all.into_iter().map(Self::paced).collect())
    }

    fn instance(&self, instance: Instance) -> Result<Self, String> {
        let command = [self.command.clone(), instance.args].concat();
        Ok(Self {
            id: format!("{}.{}", self.id, instance.id),
            label: instance.label.unwrap_or_else(|| label_of(&instance.name)),
            name: instance.name,
            command: checked(command)?,
            ..self.clone()
        })
    }

    /// The app's own usage measuring asks a service, so it isn't run as often as one may like.
    fn paced(self) -> Self {
        let interval = self.interval.max(self.floor());
        Self { interval, ..self }
    }

    /// The least time between two runs, whatever asks for another.
    pub fn floor(&self) -> Duration {
        self.usage_tool()
            .map_or(Duration::ZERO, |_| usage::shortest())
    }

    /// How often the user can make it run at the most. Only the app's own usage commands go below
    /// the interval their `plugin.json` says.
    pub fn shortest(&self) -> Duration {
        match self.usage_tool() {
            Some(_) => self.floor(),
            None => self.interval,
        }
    }

    /// How long after a failed run the next one is at the earliest.
    pub fn retry_after(&self) -> Duration {
        self.usage_tool().map_or(Duration::ZERO, usage::retry_after)
    }

    /// The tool that the app's own usage command asks.
    fn usage_tool(&self) -> Option<&str> {
        match &self.command[..] {
            [own, mode, tool, ..] if own == tools::SELF && mode == usage::MODE => Some(tool),
            _ => None,
        }
    }

    fn bar_infos(&self) -> Vec<BarInfo> {
        let bars = self.bars.iter().enumerate();
        bars.map(|(i, bar)| bar.info((i == 0).then_some(&self.label)))
            .collect()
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
            colors: self.colors,
            bars: Vec::leak(self.bar_infos()),
            every: Some(self.interval),
            shortest: self.shortest(),
            options: Vec::leak(self.options.iter().map(Setting::info).collect()),
            uses: Box::leak(self.uses.iter().cloned().map(leak).collect()),
            command: Some(leak(display(&self.command))),
            customize: self.bundled,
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

fn label_of(name: &str) -> String {
    shown(&name.to_uppercase(), LABEL)
}

/// What may name a folder or an instance.
pub fn is_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.len() <= 32 && id.chars().all(plain)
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
        Some(Some(words)) if !words.is_empty() => checked(words),
        _ => Err("command isn't a list of texts".into()),
    }
}

/// Short enough to be shown in full.
fn checked(words: Vec<String>) -> Result<Vec<String>, String> {
    if display(&words).len() > COMMAND {
        return Err("command is too long, put it in a script".into());
    }
    Ok(words)
}

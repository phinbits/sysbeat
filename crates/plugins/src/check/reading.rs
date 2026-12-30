//! What the app would make of a command's line, and what a command that `uses` modules is given.

use std::path::Path;

use rune_json::Value;
use sysbeat_core::{DASH, Info, Line, Module, Reading};

use super::{LINE, Report, keys};
use crate::added::Records;
use crate::manifest::Manifest;
use crate::output::Output;
use crate::text::shown;
use crate::{bundled, find, module, usage, uses};

/// Stands in for every level.
const MADE_UP: f32 = 42.0;

pub(super) fn say(manifest: &Manifest, module: Module, (line, report): (&str, &mut Report)) {
    let output = match Output::parse(line, &manifest.bars) {
        Ok(output) => output,
        Err(why) => {
            report.say(&format!("  said: {}", shown(line, LINE)));
            return report.problem(&shown(&why, LINE));
        }
    };
    if let Ok(json) = rune_json::parse_owned(line) {
        let own: &[&str] = if manifest.is_usage() {
            &[usage::FAILED]
        } else {
            &[]
        };
        let known = [&keys::OUTPUT, own].concat();
        keys::unknown(&json, &known, (" in the output", report));
        limits(manifest, &json, report);
    }
    values(module, &output.reading, report);
    for line in &output.lines {
        report.say(&format!("  panel: {}", panel(line)));
    }
}

/// Limits that are only on one side.
fn limits(manifest: &Manifest, json: &Value, report: &mut Report) {
    let given = json
        .get("bars")
        .and_then(Value::as_object)
        .unwrap_or_default();
    for bar in &manifest.bars {
        if !given.iter().any(|(id, _)| *id == bar.id) {
            let id = &bar.id;
            report.warn(&format!("the limit {id} is declared but not in the output"));
        }
    }
    for (id, _) in given {
        if !manifest.bars.iter().any(|bar| bar.id == *id) {
            let id = shown(id, 32);
            report.warn(&format!(
                "the output has the limit {id}, which isn't declared"
            ));
        }
    }
}

fn values(module: Module, reading: &Reading, report: &mut Report) {
    let text = module.text(reading);
    let known = !reading.bars.is_empty();
    if text != DASH {
        report.say(&format!("  value: {text}"));
    }
    if let Some(detail) = &reading.detail {
        report.say(&format!("  detail: {detail}"));
    }
    for (slot, bar) in module.bars.iter().enumerate() {
        let level = reading.bars.get(slot).copied().flatten();
        let level = level.map_or_else(|| "unknown".to_owned(), |level| format!("{level:.0}%"));
        let hidden = if bar.on { "" } else { " (hidden at first)" };
        report.say(&format!("  limit {}: {level}{hidden}", bar.name));
    }
    if text == DASH && !known {
        report.problem("the gauge would show no value");
    }
    // Only a module with a percentage has alerts.
    let bare = module.alert.is_some() && module.percent(reading).is_none();
    if bare && text != DASH && !known {
        report.warn(
            "percent is true, but the output has no percent, so the bar, chart and alerts have nothing to show",
        );
    }
}

fn panel(line: &Line) -> String {
    match line {
        Line::Caption(caption) => caption.clone(),
        Line::Fact(name, value) => format!("{name}: {}", value.as_deref().unwrap_or(DASH)),
        Line::Level {
            name,
            text,
            percent,
        } => {
            let bar = percent.map_or_else(|| "empty".to_owned(), |p| format!("{p:.0}%"));
            format!("{name}: {text} (bar {bar})")
        }
        Line::Bars(_) => String::new(),
    }
}

fn neighbours(folder: &Path) -> Vec<Module> {
    find(folder, &Records::new()).modules
}

/// A line of input with a level for every module of `keys`, and for every limit of those that are
/// plugins, bundled ones or neighbours of the one in `folder`.
pub(super) fn made_up(folder: &Path, keys: &[String]) -> String {
    const PLAIN: Module = Module::new(&Info::PERCENT);
    let mut known = folder.parent().map(neighbours).unwrap_or_default();
    let bundled = bundled::names()
        .filter_map(bundled::json)
        .zip(bundled::names());
    let bundled = bundled.filter_map(|(json, name)| Manifest::parse(Path::new(name), json).ok());
    known.extend(bundled.flatten().map(module));
    let used = keys.iter().map(|key| {
        let found = known.iter().find(|m| m.key == key).copied();
        let found = found.unwrap_or(PLAIN);
        let reading = Reading {
            bars: vec![Some(MADE_UP); found.bars.len()],
            ..Reading::percent(Some(MADE_UP))
        };
        let key: &'static str = String::leak(key.clone());
        (key, Some((found, reading)))
    });
    uses::line(&used.collect::<Vec<_>>()).trim_end().to_owned() + "\n"
}

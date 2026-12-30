//! The rows that depend on what a module declares: a gauge's label, a plugin's own options and
//! how often its command runs.

use std::time::Duration;

use rune::tok::space;
use rune::{El, col, row, spacer, text, text_input};
use sysbeat_core::{LABEL_CHARS, Module, OptionInfo};

use crate::chips::chip_width;
use crate::controls::{
    Choices, NARROW, ROW, Switch, choice_row, field_box, named_row, narrow_segments, segments,
    switch_row,
};
use crate::faces::LONGEST;
use crate::popup::{BODY, CONTENT_WIDTH, Paint, Popup};
use crate::settings::Choice;
use crate::typed::{self, Field, OwnNumber};

pub fn label_row(popup: &Popup, (module, slot): (Module, usize), paint: Paint) -> El {
    let theme = paint.theme;
    let field = text_input(&popup.label, BODY)
        .key("label-field")
        .label("Label text")
        .single_line()
        .max_len(LABEL_CHARS)
        .placeholder(module.usual_label(slot), theme.text_secondary)
        .w_full()
        .color(theme.text)
        .on_edit(|popup: &mut Popup| &mut popup.label)
        .on_input_change(move |popup: &mut Popup, _| popup.relabel(module, slot));
    let field = field_box(field, paint).w(90.0);
    named_row(text("Label").font(BODY).color(theme.text), field)
}

/// Whether the choices don't fit beside the option's name.
fn stacked(option: &OptionInfo) -> bool {
    let choices = option.choices.iter().map(|(_, name)| chip_width(name));
    let choices: f32 = choices.sum();
    !option.choices.is_empty()
        && chip_width(option.name) + choices + 2.0 * space::S2 > CONTENT_WIDTH
}

pub fn option_rows(choice: &Choice, paint: Paint) -> Vec<El> {
    let options = choice.module.options.iter().enumerate();
    let rows = options.map(|(i, option)| option_row(choice, (i, option), paint));
    rows.collect()
}

fn option_row(choice: &Choice, (i, option): (usize, &'static OptionInfo), paint: Paint) -> El {
    let (module, picked) = (choice.module, choice.options[i]);
    let pick = move |popup: &mut Popup, value: u8| {
        popup.change(|settings| settings.set(module, |c| c.options[i] = value));
    };
    let key = format!("option-{}", option.id);
    if option.choices.is_empty() {
        let switch = Switch {
            key,
            label: option.name.to_owned(),
            on: picked == 1,
            enabled: true,
        };
        return switch_row(switch, paint, move |popup| {
            pick(popup, u8::from(picked != 1))
        });
    }
    let names = option.choices.iter().map(|(_, name)| (*name).to_owned());
    let choices = Choices {
        label: option.name,
        options: names.zip(0u8..).collect(),
        selected: picked,
    };
    let rows = col().key(key).w_full();
    if !stacked(option) {
        return rows.child(choice_row(choices, paint, pick));
    }
    let name = text(option.name).font(BODY).color(paint.theme.text);
    let line = || row().w_full().h(ROW).center_y();
    let segments = segments(choices, paint, pick);
    rows.child(line().child(name))
        .child(line().child(spacer()).child(segments))
}

/// How often the command runs, for a module that runs one: one of those offered, or typed.
pub fn check_row(popup: &Popup, choice: &Choice, paint: Paint) -> Option<El> {
    let (module, usual) = (choice.module, choice.module.every?);
    let now = choice.every.unwrap_or(usual);
    let offered = fitting(choice.intervals(), now);
    let own = (!offered.contains(&now)).then_some(now);
    let every = Choices {
        label: "Check every",
        options: offered.into_iter().map(|e| (short(e), e)).collect(),
        selected: now,
    };
    let offered = narrow_segments(every, paint, move |popup, every| {
        pick_every(popup, module, every);
    });
    // Only a time in whole minutes can stand in the field, which else would change it.
    let seconds = own.map(|every| every.as_secs());
    let minutes = seconds.filter(|s| *s >= 60 && s % 60 == 0).map(|s| s / 60);
    let other = OwnNumber {
        field: Field::Every(module),
        name: "Minutes between two checks",
        unit: "min",
        shown: own.map(short),
        now: minutes,
        narrowest: NARROW,
    };
    let other = typed::own_number(popup, other, paint);
    let name = text("Check every").font(BODY).color(paint.theme.text);
    Some(named_row(name, offered.child(other)))
}

/// Of the check row, what its name and the frame of the segments leave for them.
const SEGMENTS: f32 = CONTENT_WIDTH - 76.0;
/// The widest a typed time is.
const WIDEST: &str = "1439m";

/// As many of the first of `all` as leave room for the time beside them.
fn fitting(all: Vec<Duration>, now: Duration) -> Vec<Duration> {
    // A time that was offered before, or only a file has, may be wider than a typed one.
    let other = (!all.contains(&now)).then(|| segment_width(&short(now)));
    let mut taken = other.unwrap_or(0.0).max(segment_width(WIDEST));
    let fits = |every: &Duration| {
        taken += segment_width(&short(*every));
        taken <= SEGMENTS
    };
    all.into_iter().take_while(fits).collect()
}

/// About what a narrow segment with this time takes. Its digits are wider than a chip's estimate.
fn segment_width(label: &str) -> f32 {
    let width = |c: char| if c == 'm' { 10.0 } else { 7.5 };
    (label.chars().map(width).sum::<f32>() + 8.0).max(NARROW)
}

/// Takes the minutes typed, or the nearest there can be.
pub fn set_every(popup: &mut Popup, module: Module, minutes: u64) {
    let Some(range) = popup.edited().choice(module).every_range() else {
        return;
    };
    let least = range.start().as_secs().div_ceil(60).max(1);
    let most = LONGEST.as_secs() / 60;
    let minutes = minutes.clamp(least, most.max(least));
    pick_every(popup, module, Duration::from_secs(minutes * 60));
}

fn pick_every(popup: &mut Popup, module: Module, every: Duration) {
    let every = (Some(every) != module.every).then_some(every);
    popup.change(|settings| settings.set(module, |c| c.every = every));
}

/// In the largest unit that says it in whole numbers. Short, as all choices share a row with
/// their name.
fn short(every: Duration) -> String {
    let seconds = every.as_secs();
    match seconds {
        s if s % 3600 == 0 => format!("{}h", s / 3600),
        s if s % 60 == 0 => format!("{}m", s / 60),
        s => format!("{s}s"),
    }
}

/// Of the rows that the module's options add to its page.
pub fn options_height(module: Module) -> f32 {
    let options = module.options.iter();
    let options: usize = options.map(|o| 1 + usize::from(stacked(o))).sum();
    ROW * options as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interval_is_spelled_in_whole_units() {
        let short = |seconds| short(Duration::from_secs(seconds));
        let all = [10, 90, 180, 900, 3600, 5400, 86400].map(short);
        assert_eq!(all, ["10s", "90s", "3m", "15m", "1h", "90m", "24h"]);
    }
}

//! The rows that depend on what a module declares: a gauge's label, a plugin's own options and
//! how often its command runs.

use std::time::Duration;

use rune::tok::{radius, space};
use rune::{El, col, row, spacer, text, text_input};
use sysbeat_core::{LABEL_CHARS, Module, OptionInfo};

use crate::chips::chip_width;
use crate::controls::{Choices, ROW, Switch, choice_row, segments, switch_row};
use crate::popup::{BODY, CONTENT_WIDTH, Paint, Popup};
use crate::settings::Choice;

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
    let field = row()
        .w(90.0)
        .h(22.0)
        .px(space::S2)
        .center_y()
        .radius(radius::SM)
        .fill(theme.control_track)
        .child(field);
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .child(text("Label").font(BODY).color(theme.text))
        .child(spacer())
        .child(field)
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

/// How often the command runs, for a module that runs one.
pub fn check_row(choice: &Choice, paint: Paint) -> Option<El> {
    let (module, own) = (choice.module, choice.module.every?);
    let options = choice.intervals().into_iter();
    let every = Choices {
        label: "Check every",
        options: options.map(|every| (spelled(every), every)).collect(),
        selected: choice.every.unwrap_or(own),
    };
    Some(choice_row(every, paint, move |popup, every| {
        let every = (every != own).then_some(every);
        popup.change(|settings| settings.set(module, |c| c.every = every));
    }))
}

/// In the largest unit that says it in whole numbers.
fn spelled(every: Duration) -> String {
    let seconds = every.as_secs();
    match seconds {
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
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
        let spelled = |seconds| spelled(Duration::from_secs(seconds));
        let all = [10, 90, 180, 900, 3600, 5400, 86400].map(spelled);
        assert_eq!(
            all,
            ["10 s", "90 s", "3 min", "15 min", "1 h", "90 min", "24 h"]
        );
    }
}

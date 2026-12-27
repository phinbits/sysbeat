//! The popup's page of one module's options. Every change applies and saves at once.

use rune::{El, TextStyle, col, row, text};
use sysbeat_core::{Module, Place};

use crate::alerts;
use crate::controls::{Chip, Choices, ROW, Switch, chip_row, choice_row, switch_row};
use crate::popup::{BODY, Paint, Popup};
use crate::settings::Choice;
use crate::settings_page::notes;

/// A switch of every module: its label, whether it is on, and how to change it.
type Common = (&'static str, fn(&Choice) -> bool, fn(&mut Choice));

const ENABLED: Common = ("Enabled", |c| c.enabled, |c| c.enabled = !c.enabled);
const GAUGE: Common = ("Show gauge", |c| c.gauge, |c| c.gauge = !c.gauge);
const OVERVIEW: Common = (
    "Show in overview",
    |c| c.overview,
    |c| c.overview = !c.overview,
);
const COMMAND_LINE: f32 = 16.0;
const PANEL: Common = ("Open its own panel", |c| c.panel, |c| c.panel = !c.panel);

pub fn height(module: Module) -> f32 {
    let panel = module.toggles.iter().any(|t| t.place == Place::Panel);
    let optional = [panel, module.alert.is_some(), module.command.is_some()];
    let command = module.command.map_or(0, |command| lines(command).count());
    ROW * (6 + optional.into_iter().filter(|on| *on).count()) as f32 + COMMAND_LINE * command as f32
}

/// The command in lines that fit. It has only ASCII characters, each as wide as any other.
fn lines(command: &str) -> impl Iterator<Item = &str> {
    const LENGTH: usize = 38;
    command
        .as_bytes()
        .chunks(LENGTH)
        .filter_map(|line| std::str::from_utf8(line).ok())
}

pub fn view(popup: &Popup, module: Module, paint: Paint) -> El {
    let choice = popup.edited().choice(module);
    let common = |common| common_row(common, choice, paint);
    let gauge: Vec<Chip> = part_chips(&choice)
        .chain(toggle_chips(&choice, Place::Gauge))
        .collect();
    let panel: Vec<Chip> = toggle_chips(&choice, Place::Panel).collect();
    let panel = (!panel.is_empty()).then(|| chip_row("Panel", panel, paint));
    col()
        .key("options")
        .w_full()
        .child(common(ENABLED))
        .child(common(GAUGE))
        .child(chip_row("Gauge", gauge, paint))
        .child(common(OVERVIEW))
        .child(common(PANEL))
        .children(panel)
        .child(reading_row(choice, paint))
        .children(alert_row(choice, paint))
        .children(module.command.map(|command| command_row(command, paint)))
        .children(notes([&popup.alert_note, &popup.save_error], paint))
}

fn common_row((label, is_on, flip): Common, choice: Choice, paint: Paint) -> El {
    let module = choice.module;
    let switch = Switch {
        key: label.to_owned(),
        label: label.to_owned(),
        on: is_on(&choice),
        enabled: true,
    };
    switch_row(switch, paint, move |popup| {
        popup.change(|settings| settings.set(module, flip));
    })
}

fn part_chips(choice: &Choice) -> impl Iterator<Item = Chip> {
    let (module, choice) = (choice.module, *choice);
    module.parts.iter().map(move |part| {
        let (part, on) = (*part, choice.parts.has(*part));
        Chip {
            label: part.name(),
            on,
            enabled: choice.can_change(part),
            press: Box::new(move |popup| {
                popup.change(|settings| settings.set(module, |c| c.parts.set(part, !on)));
            }),
        }
    })
}

fn toggle_chips(choice: &Choice, place: Place) -> impl Iterator<Item = Chip> {
    let (module, toggles) = (choice.module, choice.toggles);
    let all = module.toggles.iter().enumerate();
    all.filter(move |(_, t)| t.place == place)
        .map(move |(i, toggle)| {
            let on = toggles.has(i);
            Chip {
                label: toggle.name,
                on,
                enabled: true,
                press: Box::new(move |popup| {
                    popup.change(|settings| settings.set(module, |c| c.toggles.set(i, !on)));
                }),
            }
        })
}

fn reading_row(choice: Choice, paint: Paint) -> El {
    let module = choice.module;
    let reading = Choices {
        label: "Read",
        options: vec![
            ("When shown".to_owned(), false),
            ("Always".to_owned(), true),
        ],
        selected: choice.always,
    };
    choice_row(reading, paint, move |popup, always| {
        popup.change(|settings| settings.set(module, |c| c.always = always));
    })
}

fn alert_row(choice: Choice, paint: Paint) -> Option<El> {
    let module = choice.module;
    let limits = module.alert.as_ref()?.limits.iter();
    let limits = limits.map(|limit| (format!("{limit}%"), Some(*limit)));
    let alert = Choices {
        label: "Alert at",
        options: [("Off".to_owned(), None)]
            .into_iter()
            .chain(limits)
            .collect(),
        selected: choice.limit,
    };
    Some(choice_row(alert, paint, move |popup, limit| {
        popup.change(|settings| settings.set(module, |c| c.limit = limit));
        popup.alert_note = None;
        if limit.is_some() {
            alerts::ask(&popup.handle);
        }
    }))
}

/// All of what turning a plugin on lets run.
fn command_row(command: &'static str, paint: Paint) -> El {
    const CODE: TextStyle = TextStyle::new(11.0, 400.0);
    let theme = paint.theme;
    let line = |line| {
        let line = text(line).font(CODE.mono()).color(theme.text_secondary);
        row().h(COMMAND_LINE).center_y().child(line)
    };
    let heading = text("Turned on, it runs").font(BODY).color(theme.text);
    col()
        .w_full()
        .child(row().h(ROW).center_y().child(heading))
        .children(lines(command).map(line))
}

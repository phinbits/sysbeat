//! The popup's page of one module's options. Every change applies and saves at once.

use rune::tok::space;
use rune::{El, TextStyle, col, row, spacer, text};
use sysbeat_core::{Module, Part, Place};

use crate::chips::{Chip, chip_row, chip_rows, wrapped_chips};
use crate::controls::{Choices, ROW, Switch, button, choice_row, link_row, switch_row};
use crate::popup::{BODY, Page, Paint, Popup};
use crate::settings::Choice;
use crate::settings_page::{HINT, hint, notes};
use crate::{alerts, limit_page, own_rows};

/// A switch of every module: its label, whether it is on, and how to change it.
type Common = (&'static str, fn(&Choice) -> bool, fn(&mut Choice));

const ENABLED: Common = ("Enabled", |c| c.enabled, |c| c.enabled = !c.enabled);
const GAUGE: Common = (
    "Show gauge",
    |c| c.faces[0].gauge,
    |c| c.faces[0].gauge = !c.faces[0].gauge,
);
const OVERVIEW: Common = (
    "Show in overview",
    |c| c.overview,
    |c| c.overview = !c.overview,
);
const COMMAND_LINE: f32 = 16.0;
const PANEL: Common = ("Open its own panel", |c| c.panel, |c| c.panel = !c.panel);

pub fn height(module: Module) -> f32 {
    let optional = [
        module.toggles.iter().any(|t| t.place == Place::Panel),
        module.every.is_some(),
        shown_command(module).is_some(),
        module.customize.is_some(),
    ];
    let command = shown_command(module).map_or(0, |command| lines(command).count());
    // Enabled, overview, panel and read.
    let rows = 4 + optional.into_iter().filter(|on| *on).count();
    let gauges = if module.bars.is_empty() {
        ROW * own_gauge_rows(module) as f32
    } else {
        HINT + ROW * module.bars.len() as f32
    };
    let own = own_rows::options_height(module);
    ROW * rows as f32 + gauges + own + COMMAND_LINE * command as f32
}

/// Of the rows about the one gauge of a module without bars.
fn own_gauge_rows(module: Module) -> usize {
    let toggles = module.toggles.iter().filter(|t| t.place == Place::Gauge);
    let chips = chip_rows(toggles.map(|toggle| toggle.name)).len();
    // Show gauge and style.
    2 + usize::from(has_label(module)) + chips + usize::from(module.alert.is_some())
}

/// The network's gauge has none.
fn has_label(module: Module) -> bool {
    module.parts.contains(&Part::Label)
}

/// The command that turning a plugin on allows. A bundled one runs the app itself, which needs no
/// decision.
pub fn shown_command(module: Module) -> Option<&'static str> {
    module.command.filter(|_| module.customize.is_none())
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
    let panel: Vec<Chip> = toggle_chips(&choice, Place::Panel).collect();
    let panel = (!panel.is_empty()).then(|| chip_row("Panel", panel, paint));
    col()
        .key("options")
        .w_full()
        .child(common(ENABLED))
        // Beside the switch, as the rest may go past the screen's edge.
        .children(shown_command(module).map(|command| command_row(command, paint)))
        .children(gauge_rows(popup, &choice, paint))
        .children(own_rows::option_rows(&choice, paint))
        .children(own_rows::check_row(&choice, paint))
        .child(common(OVERVIEW))
        .child(common(PANEL))
        .children(panel)
        .child(reading_row(choice, paint))
        .children(module.customize.map(|name| customize_row(name, paint)))
        .children(notes([&popup.alert_note, &popup.save_error], paint))
}

/// The module's one gauge, or the list of its limits.
fn gauge_rows(popup: &Popup, choice: &Choice, paint: Paint) -> Vec<El> {
    let module = choice.module;
    if !module.bars.is_empty() {
        let heading = hint("Gauges", paint);
        let limits = limit_page::rows(popup, choice, paint);
        return [heading].into_iter().chain(limits).collect();
    }
    let label = has_label(module).then(|| own_rows::label_row(popup, (module, 0), paint));
    let toggles = toggle_chips(choice, Place::Gauge).collect();
    [common_row(GAUGE, *choice, paint)]
        .into_iter()
        .chain(label)
        .chain(wrapped_chips("Gauge", toggles, paint))
        .chain([style_row(choice, 0, paint)])
        .chain(alert_row(choice, 0, paint))
        .collect()
}

/// Whether the gauge has a style of its own, which leads to it.
pub fn style_row(choice: &Choice, slot: usize, paint: Paint) -> El {
    let module = choice.module;
    let state = if choice.faces[slot].own.any() {
        "Custom"
    } else {
        "Default"
    };
    link_row(("Style", state.to_owned()), paint, move |popup| {
        popup.go(Page::Style(module, slot, popup.who()));
    })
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

fn toggle_chips(choice: &Choice, place: Place) -> impl Iterator<Item = Chip> {
    let (module, toggles) = (choice.module, choice.toggles);
    let all = module.toggles.iter().enumerate();
    all.filter(move |(_, t)| t.place == place)
        .map(move |(i, toggle)| {
            let on = toggles.has(i);
            Chip {
                label: toggle.name,
                on,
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

pub fn alert_row(choice: &Choice, slot: usize, paint: Paint) -> Option<El> {
    let module = choice.module;
    let limits = module.alert.as_ref()?.limits.iter();
    let limits = limits.map(|limit| (format!("{limit}%"), Some(*limit)));
    let alert = Choices {
        label: "Alert at",
        options: [("Off".to_owned(), None)]
            .into_iter()
            .chain(limits)
            .collect(),
        selected: choice.faces[slot].limit,
    };
    Some(choice_row(alert, paint, move |popup, limit| {
        popup.change(|settings| settings.set(module, |c| c.faces[slot].limit = limit));
        popup.alert_note = None;
        if limit.is_some() {
            alerts::ask(&popup.handle);
        }
    }))
}

/// For another account or interval.
fn customize_row(name: &'static str, paint: Paint) -> El {
    let press = move |popup: &mut Popup| popup.customize(name);
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .child(text("Accounts and more").font(BODY).color(paint.theme.text))
        .child(spacer())
        .child(button("Customize", paint, press).mr(-space::S2))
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
        .key("command")
        .w_full()
        .child(row().h(ROW).center_y().child(heading))
        .children(lines(command).map(line))
}

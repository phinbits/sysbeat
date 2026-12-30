//! The popup's page of one module's options. Every change applies and saves at once.

use rune::tok::space;
use rune::{El, col, row, spacer, text};
use sysbeat_core::{Module, Part, Place};

use crate::alert_row::alert_row;
use crate::chips::{Chip, chip_row, chip_rows, wrapped_chips};
use crate::controls::{Choices, ROW, Switch, button, choice_row, link_row, switch_row};
use crate::popup::{BODY, Page, Paint, Popup};
use crate::settings::Choice;
use crate::settings_page::{HINT, hint, notes};
use crate::{limit_page, own_rows};

/// A switch of every module: its label, whether it is on, and how to change it.
type Common = (&'static str, fn(&Choice) -> bool, fn(&mut Choice));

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
const PANEL: Common = ("Open its own panel", |c| c.panel, |c| c.panel = !c.panel);

pub fn height(module: Module) -> f32 {
    let optional = [
        module.toggles.iter().any(|t| t.place == Place::Panel),
        module.every.is_some(),
        module.customize.is_some(),
    ];
    // Enabled, overview, panel and read.
    let rows = 4 + optional.into_iter().filter(|on| *on).count();
    let gauges = if module.bars.is_empty() {
        ROW * own_gauge_rows(module) as f32
    } else {
        HINT + ROW * module.bars.len() as f32
    };
    let own = own_rows::options_height(module);
    ROW * rows as f32 + gauges + own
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

pub fn view(popup: &Popup, module: Module, paint: Paint) -> El {
    let choice = popup.edited().choice(module);
    let common = |common| common_row(common, choice, paint);
    let panel: Vec<Chip> = toggle_chips(&choice, Place::Panel).collect();
    let panel = (!panel.is_empty()).then(|| chip_row("Panel", panel, paint));
    col()
        .key("options")
        .w_full()
        .child(enabled_row(choice, paint))
        .children(gauge_rows(popup, &choice, paint))
        .children(own_rows::option_rows(&choice, paint))
        .children(own_rows::check_row(popup, &choice, paint))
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
        .chain(alert_row(popup, (choice, 0), paint))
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

fn enabled_row(choice: Choice, paint: Paint) -> El {
    let switch = Switch {
        key: "Enabled".to_owned(),
        label: "Enabled".to_owned(),
        on: choice.enabled,
        enabled: true,
    };
    switch_row(switch, paint, move |popup| popup.flip(choice.module))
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
                label: toggle.name.to_owned(),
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

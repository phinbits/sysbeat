//! The gauges of a plugin's limits: their rows on the plugin's page, and the page of one.

use rune::{El, col, row, spacer};
use sysbeat_core::Module;

use crate::alert_row::alert_row;
use crate::controls::{ROW, Switch, switch, switch_row};
use crate::popup::{Page, Paint, Popup};
use crate::reorder::{self, Item};
use crate::settings::Choice;
use crate::settings_page::{notes, options_button};
use crate::{options_page, own_rows};

pub fn height(module: Module) -> f32 {
    let alert = usize::from(module.alert.is_some());
    ROW * (3 + alert) as f32
}

pub fn view(popup: &Popup, (module, slot): (Module, usize), paint: Paint) -> El {
    let choice = popup.edited().choice(module);
    let face = choice.faces[slot];
    let shown = Switch {
        key: "Show gauge".into(),
        label: "Show gauge".into(),
        on: face.gauge,
        enabled: true,
    };
    let shown = switch_row(shown, paint, move |popup| {
        popup.change(|settings| {
            settings.set(module, |c| c.faces[slot].gauge = !face.gauge);
        });
    });
    col()
        .key("limit")
        .w_full()
        .child(shown)
        .child(own_rows::label_row(popup, (module, slot), paint))
        .child(options_page::style_row(&choice, slot, paint))
        .children(alert_row(popup, (&choice, slot), paint))
        .children(notes([&popup.alert_note, &popup.save_error], paint))
}

/// A handle to drag, the name and the switch of every limit.
pub fn rows(popup: &Popup, choice: &Choice, paint: Paint) -> Vec<El> {
    let count = choice.module.bars.len();
    let slots = choice.slots().take(count).enumerate();
    let line = |(index, slot)| limit_row(popup, choice, (index, slot), paint);
    slots.map(line).collect()
}

fn moved(popup: &mut Popup, from: usize, to: usize) {
    if let Page::Options(module, _) = popup.page() {
        popup.change(|settings| settings.set(module, |c| c.move_limit(from, to)));
    }
}

fn limit_row(popup: &Popup, choice: &Choice, (index, slot): (usize, usize), paint: Paint) -> El {
    let module = choice.module;
    let bar = &module.bars[slot];
    let on = choice.faces[slot].gauge;
    let item = Item {
        key: bar.id,
        name: bar.name,
        index,
        count: module.bars.len(),
        moved,
    };
    let shown = Switch {
        key: format!("gauge-{}", bar.id),
        label: format!("Show {}", bar.name),
        on,
        enabled: true,
    };
    let shown = switch(shown, paint, move |popup| {
        popup.change(|settings| settings.set(module, |c| c.faces[slot].gauge = !on));
    });
    let name = options_button((bar.id, bar.name, None), paint, move |popup| {
        popup.go(Page::Limit(module, slot, popup.who()));
    });
    let line = row()
        .key(format!("row-{}", bar.id))
        .w_full()
        .h(ROW)
        .center_y()
        .child(reorder::handle(item, paint))
        .child(name)
        .child(spacer())
        .child(shown);
    reorder::place(line, (item, popup.lifted), paint)
}

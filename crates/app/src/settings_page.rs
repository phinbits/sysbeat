//! The popup's settings page. Every change applies and saves at once.

use std::time::Duration;

use rune::tok::{radius, space, type_};
use rune::{El, col, row, spacer, text};
use sysbeat_core::Module;

use crate::controls::{ROW, Switch, segment, switch_row};
use crate::popup::{Paint, Popup};
use crate::settings::INTERVALS;
use crate::{login, stats};

const TITLE: f32 = 18.0;
const SECTION: f32 = 24.0;
const BAR: &str = if cfg!(windows) { "taskbar" } else { "menu bar" };

pub fn height(popup: &Popup) -> f32 {
    TITLE + SECTION + ROW * (stats::modules(&popup.history).count() + 2) as f32
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let theme = paint.theme;
    let quiet = |s: String| text(s).font(type_::LABEL).color(theme.text_secondary);
    let mut page = col()
        .key("settings")
        .w_full()
        .child(
            row()
                .h(TITLE)
                .center_y()
                .child(text("Settings").font(type_::TITLE).color(theme.text)),
        )
        .child(
            row()
                .h(SECTION)
                .center_y()
                .child(quiet(format!("Show in the {BAR} (at least one)"))),
        );
    let available: Vec<Module> = stats::modules(&popup.history).collect();
    let is_on = |m: &Module| popup.settings.shown.contains(m);
    let on_count = available.iter().filter(|m| is_on(m)).count();
    for module in available {
        let on = is_on(&module);
        let switch = Switch {
            key: module.key(),
            label: module.name(),
            on,
            enabled: !on || on_count > 1,
        };
        page = page.child(switch_row(switch, paint, move |popup| {
            popup.change(|settings| settings.toggle(module));
        }));
    }
    page = page
        .child(interval_row(popup, paint))
        .child(login_row(popup, paint));
    let notes = [&popup.login.note, &popup.save_error];
    for (i, note) in notes.into_iter().enumerate() {
        if let Some(note) = note {
            page = page.child(quiet(note.clone()).key(format!("note{i}")).w_full().wrap());
        }
    }
    page
}

fn interval_row(popup: &Popup, paint: Paint) -> El {
    let theme = paint.theme;
    let mut choices = row()
        .role("segmented")
        .label("Update every")
        .padding(2.0)
        .radius(radius::MD)
        .fill(theme.control_track);
    for seconds in INTERVALS {
        let interval = Duration::from_secs(seconds);
        let selected = popup.settings.interval == interval;
        let choice = segment(format!("{seconds} s"), selected, paint);
        choices = choices.child(choice.on_press(move |popup: &mut Popup| {
            popup.change(|settings| settings.interval = interval);
        }));
    }
    row()
        .w_full()
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .child(text("Update every").font(type_::BODY).color(theme.text))
        .child(spacer())
        .child(choices)
}

fn login_row(popup: &Popup, paint: Paint) -> El {
    let switch = Switch {
        key: "login",
        label: "Launch at login",
        on: popup.login.on,
        enabled: true,
    };
    switch_row(switch, paint, |popup| {
        let on = !popup.login.on;
        login::set(&mut popup.login, &popup.handle, on);
    })
}

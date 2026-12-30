//! The popup's settings page. Every change applies and saves at once.

use std::time::Duration;

use rune::tok::{radius, space, type_};
use rune::{El, col, row, spacer, text};
use sysbeat_core::Module;

use crate::controls::{
    Choices, ROW, Switch, button, choice_row, link_row, narrow_segments, switch, switch_row,
};
use crate::options_page::shown_command;
use crate::popup::{BODY, Page, Paint, Popup};
use crate::reorder::{self, Item};
use crate::settings::{Choice, INTERVALS, Place};
use crate::{default_style_page, icons, login, plugins_page};

/// A line that explains what is below it.
pub const HINT: f32 = 24.0;
pub const WARNING: f32 = 32.0;

pub fn height(popup: &Popup) -> f32 {
    let warning = if popup.room_warning().is_some() {
        WARNING
    } else {
        0.0
    };
    HINT + ROW * (popup.edited().listed().len() + 7) as f32 + warning
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let settings = popup.edited();
    let choices = settings.listed();
    let mut page = col()
        .key("settings")
        .w_full()
        .child(profile_row(popup, paint))
        .child(link_row(
            ("Default style", default_style_page::summary(&settings)),
            paint,
            |popup| popup.go(Page::DefaultStyle(popup.who())),
        ))
        .child(hint(
            "Only what is on is ever read. Drag to reorder.",
            paint,
        ));
    for i in 0..choices.len() {
        page = page.child(module_row(popup, (&choices, i), paint));
    }
    let intervals = Choices {
        label: "Update every",
        options: INTERVALS
            .map(|s| (format!("{s} s"), Duration::from_secs(s)))
            .to_vec(),
        selected: settings.interval,
    };
    let places = Choices {
        label: "Show gauges",
        options: Place::ALL.map(|p| (p.name().to_owned(), p)).to_vec(),
        selected: settings.place,
    };
    page.child(choice_row(places, paint, |popup, place| {
        popup.change(|settings| settings.place = place);
    }))
    .children(popup.room_warning().map(|lines| warning(lines, paint)))
    .child(interval_row(intervals, paint))
    .child(login_row(popup, paint))
    .child(link_row(
        ("Plugins", plugins_page::summary(&settings)),
        paint,
        |popup| popup.go(Page::Plugins(popup.who())),
    ))
    .child(
        row()
            .h(ROW)
            .center_y()
            .child(button("Quit Sysbeat", paint, Popup::quit).ml(-space::S2)),
    )
    .children(notes([&popup.login.note, &popup.save_error], paint))
}

/// Narrow, so that all of them fit beside the name.
fn interval_row(intervals: Choices<Duration>, paint: Paint) -> El {
    let label = intervals.label;
    let segments = narrow_segments(intervals, paint, |popup, interval| {
        popup.change(|settings| settings.interval = interval);
    });
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .child(text(label).font(BODY).color(paint.theme.text))
        .child(spacer())
        .child(segments)
}

/// Whose settings these are, which leads to the other ones.
fn profile_row(popup: &Popup, paint: Paint) -> El {
    let who = popup.who();
    let name = popup.profiles.name(who);
    let state = if who == popup.active {
        name.to_owned()
    } else {
        format!("{name} (not in use)")
    };
    link_row(("Profile", state), paint, |popup| popup.go(Page::Profiles))
}

pub fn hint(hint: &'static str, paint: Paint) -> El {
    let hint = text(hint).font(type_::LABEL);
    let hint = hint.color(paint.theme.text_secondary);
    row().h(HINT).center_y().child(hint)
}

/// Two lines of a fixed height, as the popup is placed by what it will show.
pub fn warning(lines: [&'static str; 2], paint: Paint) -> El {
    let lines = lines.map(|line| {
        let line = text(line).font(type_::LABEL.lh(WARNING / 2.0));
        line.color(paint.theme.text_secondary)
    });
    col().key("warning").w_full().h(WARNING).children(lines)
}

/// What went wrong, if anything.
pub fn notes<'a>(
    notes: impl IntoIterator<Item = &'a Option<String>>,
    paint: Paint,
) -> impl Iterator<Item = El> {
    let color = paint.theme.text_secondary;
    let notes = notes.into_iter().flatten().cloned().enumerate();
    let notes: Vec<El> = notes
        .map(|(i, note)| {
            let note = text(note).font(type_::LABEL).color(color);
            note.key(format!("note{i}")).w_full().wrap()
        })
        .collect();
    notes.into_iter()
}

/// A handle to drag, the name, and the switch.
fn module_row(popup: &Popup, (choices, i): (&[Choice], usize), paint: Paint) -> El {
    let choice = choices[i];
    let module = choice.module;
    let item = Item {
        key: module.key,
        name: module.name,
        index: i,
        count: choices.len(),
        moved: |popup, from, to| {
            popup.change(|settings| {
                let listed = settings.listed();
                settings.move_to(listed[from].module, listed[to].module);
            });
        },
    };
    let line = row()
        .key(format!("row-{}", module.key))
        .w_full()
        .h(ROW)
        .center_y()
        .child(reorder::handle(item, paint))
        .child(name_button(module, paint))
        .child(enabled_switch(choice, paint));
    reorder::place(line, (item, popup.lifted), paint)
}

/// The module's icon and name, which open its options.
pub fn name_button(module: Module, paint: Paint) -> El {
    let icon = Some(icons::of(module, paint));
    options_button((module.key, module.name, icon), paint, move |popup| {
        popup.go(Page::Options(module, popup.who()));
    })
}

/// The name of something in a list, which opens its page. Its key, its name and its icon, if any.
pub fn options_button(
    (key, name, icon): (&'static str, &'static str, Option<El>),
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let theme = paint.theme;
    row()
        .key(key)
        .role("button")
        .label(format!("{name} options"))
        .focusable(true)
        .h(ROW)
        .grow(1.0)
        .center_y()
        .gap(space::S1)
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(press)
        .children(icon)
        .child(text(name).font(BODY).color(theme.text))
        .child(text("›").font(BODY).color(theme.text_secondary))
}

pub fn enabled_switch(choice: Choice, paint: Paint) -> El {
    let module = choice.module;
    let enabled = Switch {
        key: format!("enable-{}", module.key),
        label: module.name.to_owned(),
        on: choice.enabled,
        enabled: true,
    };
    switch(enabled, paint, move |popup| {
        if shown_command(module).is_some() && !choice.enabled {
            // Its page has the same switch, beside what turning it on lets run.
            return popup.go(Page::Options(module, popup.who()));
        }
        popup.change(|settings| settings.set(module, |c| c.enabled = !c.enabled));
    })
}

fn login_row(popup: &Popup, paint: Paint) -> El {
    let switch = Switch {
        key: "login".into(),
        label: "Launch at login".into(),
        on: popup.login.on,
        enabled: true,
    };
    switch_row(switch, paint, |popup| {
        let on = !popup.login.on;
        login::set(&mut popup.login, &popup.handle, on);
    })
}

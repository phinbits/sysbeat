//! The popup's top line: the way back, the page's title, and the way to the settings.

use std::borrow::Cow;

use rune::tok::{radius, space, type_};
use rune::{El, el, row, spacer, text};

use crate::icons;
use crate::popup::{BODY, Page, Paint, Popup};
use crate::profiles::Who;
use crate::settings::HISTORY_WINDOW;

pub const HEIGHT: f32 = 24.0;
/// A plugin may have a name that would leave no room for the title.
const LONGEST_BACK: f32 = 130.0;

pub fn view(popup: &Popup, paint: Paint) -> El {
    let line = row().key("top").w_full().h(HEIGHT).center_y();
    let quiet = |s: String| text(s).font(BODY).color(paint.theme.text_secondary);
    match popup.page() {
        Page::Overview => line
            .child(quiet(caption(popup)).truncate().shrink())
            .child(spacer())
            .child(gear("Settings", paint, |popup| {
                popup.go(Page::Settings(popup.active));
            })),
        // Its name stands right below, with its value.
        Page::Module(module) => line.child(back(popup, paint)).child(spacer()).child(gear(
            "Options",
            paint,
            move |popup| {
                popup.go(Page::Options(module, popup.active));
            },
        )),
        page => {
            let profile = popup.profiles.get(whose(page));
            let profile = profile.map(|p| quiet(format!("for {}", p.name)).truncate().shrink());
            let title = row()
                .key("title")
                .gap(space::S2)
                .center_y()
                .shrink()
                .child(title(popup, paint))
                .children(profile);
            // Both sides take the same room, which centers the title until it needs more.
            let side = || row().grow(1.0);
            line.child(side().child(back(popup, paint)))
                .child(title)
                .child(side())
        }
    }
}

fn title(popup: &Popup, paint: Paint) -> El {
    let title = match (popup.page(), popup.previous()) {
        // The way back has the module's name already.
        (Page::Options(..), Page::Module(_)) => Cow::Borrowed("Settings"),
        (page, _) => name(popup, page),
    };
    text(title.into_owned())
        .font(type_::TITLE)
        .color(paint.theme.text)
        .truncate()
        .shrink()
}

fn name(popup: &Popup, page: Page) -> Cow<'_, str> {
    let name = match page {
        Page::Overview => "Overview",
        Page::Module(module) | Page::Options(module, _) | Page::Consent(module, _) => module.name,
        Page::Limit(module, slot, _) => return module.gauge_name(slot).into(),
        Page::Style(module, slot, _) => return format!("{} style", module.gauge_name(slot)).into(),
        Page::Settings(_) => "Settings",
        Page::DefaultStyle(_) => "Default style",
        Page::Plugins(_) => "Plugins",
        Page::Plugin(id, _) => {
            let plugin = popup.plugins.iter().find(|p| p.id == id);
            plugin.map_or(id, |plugin| &plugin.name)
        }
        Page::Profiles => "Profiles",
        Page::Profile(_) => "Profile",
    };
    name.into()
}

/// Whose settings the title has to tell. The settings page has a row for that.
fn whose(page: Page) -> Who {
    match page {
        Page::Options(_, who)
        | Page::Limit(_, _, who)
        | Page::Style(_, _, who)
        | Page::DefaultStyle(who)
        | Page::Plugins(who)
        | Page::Plugin(_, who)
        | Page::Consent(_, who) => who,
        _ => None,
    }
}

fn back(popup: &Popup, paint: Paint) -> El {
    let name = name(popup, popup.previous());
    let label = text(format!("‹ {name}"))
        .font(type_::LABEL)
        .color(paint.theme.text_secondary)
        .truncate()
        .shrink()
        .a11y_hidden();
    // Lines the text up with the content below, not the hover shape.
    target("back", paint, Popup::back)
        .label(format!("Back to {name}"))
        .max_w(LONGEST_BACK)
        .ml(-space::S2)
        .mr(space::S1)
        .child(label)
}

fn gear(
    label: &'static str,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    target(label, paint, press)
        .label(label)
        .mr(-space::S2)
        .child(icons::gear(paint))
}

fn target(
    key: &'static str,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    el().key(key)
        .role("button")
        .focusable(true)
        .h(HEIGHT)
        .px(space::S2)
        .center()
        .radius(radius::SM)
        .hover(paint.theme.hover)
        .press(paint.theme.press)
        .on_press(press)
}

/// What the charts span, and the profile in use.
fn caption(popup: &Popup) -> String {
    let span = format!("Last {} minutes", HISTORY_WINDOW.as_secs() / 60);
    match popup.profiles.get(popup.active) {
        Some(profile) => format!("{span} · {}", profile.name),
        None => span,
    }
}

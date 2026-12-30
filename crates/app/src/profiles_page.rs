//! The popup's pages of all profiles, and of one.

use rune::tok::{radius, space};
use rune::{El, col, el, row, spacer, text, text_input};

use crate::controls::{Choices, ROW, Radio, button, link_row, radio, segment, segments};
use crate::popup::{BODY, Page, Paint, Popup};
use crate::profiles::{Pick, Profile, When, Who};
use crate::reorder::{self, Item};
use crate::settings_page::{HINT, hint, notes};
use crate::typed::{self, Field};

/// As wide as the handles of the rows that have one.
const INDENT: f32 = 14.5;

pub fn list_height(popup: &Popup) -> f32 {
    HINT + ROW * (popup.profiles.list.len() + 3) as f32
}

pub fn list(popup: &Popup, paint: Paint) -> El {
    let profiles = &popup.profiles;
    let active = profiles.name(popup.active);
    let automatic = Radio {
        key: "automatic".into(),
        label: if profiles.pick == Pick::Automatic {
            format!("Automatic, now {active}")
        } else {
            "Automatic".to_owned()
        },
        on: profiles.pick == Pick::Automatic,
    };
    let automatic = radio(automatic, paint, |popup| popup.pick(Pick::Automatic));
    let rows = (0..profiles.list.len()).map(|i| profile_row(popup, i, paint));
    col()
        .key("profiles")
        .w_full()
        .child(hint("Automatic uses the first one that applies.", paint))
        .child(indented().child(automatic))
        .children(rows.collect::<Vec<_>>())
        .child(
            indented().child(pick(popup, None, paint)).child(
                button("Edit", paint, |popup| popup.go(Page::Settings(None))).mr(-space::S2),
            ),
        )
        .child(
            row()
                .h(ROW)
                .center_y()
                .child(button("Add profile", paint, Popup::add_profile).ml(-space::S2)),
        )
        .children(notes([&popup.save_error], paint))
}

fn indented() -> El {
    let space = el().size(INDENT, ROW);
    row().w_full().h(ROW).center_y().child(space)
}

fn pick(popup: &Popup, who: Who, paint: Paint) -> El {
    let choice = Radio {
        key: who.map_or("pick-normal".to_owned(), |id| format!("pick-{id}")),
        label: popup.profiles.name(who).to_owned(),
        on: popup.profiles.pick == Pick::Always(who),
    };
    radio(choice, paint, move |popup| popup.pick(Pick::Always(who)))
}

fn profile_row(popup: &Popup, i: usize, paint: Paint) -> El {
    let profile = &popup.profiles.list[i];
    let id = profile.id;
    let key = format!("profile-{id}");
    let item = Item {
        key: &key,
        name: &profile.name,
        index: i,
        count: popup.profiles.list.len(),
        moved: Popup::move_profile,
    };
    let edit = button("Edit", paint, move |popup| popup.go(Page::Profile(id)));
    let line = row()
        .key(key.clone())
        .w_full()
        .h(ROW)
        .center_y()
        .child(reorder::handle(item, paint))
        .child(pick(popup, Some(id), paint))
        .child(edit.key(format!("edit-{id}")).mr(-space::S2));
    reorder::place(line, (item, popup.lifted), paint)
}

pub fn height(popup: &Popup, id: u64) -> f32 {
    let profile = popup.profiles.get(Some(id));
    let level = profile.is_some_and(|p| matches!(p.when, When::BatteryBelow(_)));
    let reset = profile.is_some_and(|p| p.len() > 0);
    HINT + ROW * (3 + When::ALL.len() + usize::from(level) + usize::from(reset)) as f32
}

pub fn one(popup: &Popup, id: u64, paint: Paint) -> El {
    let page = col().key("profile").w_full();
    let who = Some(id);
    let Some(profile) = popup.profiles.get(who) else {
        return page;
    };
    let changes = match profile.len() {
        0 => "Same as Normal".to_owned(),
        1 => "1 change".to_owned(),
        n => format!("{n} changes"),
    };
    let settings = link_row(("Its settings", changes), paint, move |popup| {
        popup.go(Page::Settings(who));
    });
    let reset = (profile.len() > 0).then(|| {
        ending_row(
            ("Reset to Normal", "Reset? Press again"),
            popup.confirming == Some(Ending::Reset),
            (paint, move |popup: &mut Popup| popup.reset_profile(id)),
        )
    });
    page.child(name_row(popup, who, paint))
        .child(hint("Use it", paint))
        .children(conditions(popup, profile, paint))
        .child(settings)
        .children(reset)
        .child(ending_row(
            ("Delete profile", "Delete? Press again"),
            popup.confirming == Some(Ending::Delete),
            (paint, move |popup: &mut Popup| popup.delete_profile(id)),
        ))
        .children(notes([&popup.save_error], paint))
}

/// What can't be undone, and so takes a second press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    Reset,
    Delete,
    /// Of a plugin.
    Remove,
}

fn ending_row(
    (label, again): (&'static str, &'static str),
    confirming: bool,
    (paint, press): (Paint, impl Fn(&mut Popup) + Send + Sync + 'static),
) -> El {
    let label = if confirming { again } else { label };
    let button = button(label, paint, press).ml(-space::S2);
    row().h(ROW).center_y().child(button)
}

fn name_row(popup: &Popup, who: Who, paint: Paint) -> El {
    let theme = paint.theme;
    let field = text_input(&popup.name, BODY)
        .key("name")
        .label("Name")
        .single_line()
        .w_full()
        .color(theme.text)
        .on_edit(|popup: &mut Popup| &mut popup.name)
        .on_input_change(move |popup: &mut Popup, _| popup.rename(who));
    let field = row()
        .w(170.0)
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
        .child(text("Name").font(BODY).color(theme.text))
        .child(spacer())
        .child(field)
}

fn conditions(popup: &Popup, profile: &Profile, paint: Paint) -> Vec<El> {
    let (who, current) = (Some(profile.id), profile.when);
    let mut rows = Vec::new();
    for when in When::ALL {
        let on = when.key() == current.key();
        // The one chosen says its own percentage.
        let when = if on { current } else { when };
        let choice = Radio {
            key: when.key().to_owned(),
            label: when.text(),
            on,
        };
        let choice = radio(choice, paint, move |popup| popup.set_when(who, when));
        rows.push(row().w_full().h(ROW).child(choice));
        if let (true, When::BatteryBelow(level)) = (on, when) {
            rows.push(below_row(popup, (profile.id, level), paint));
        }
    }
    rows
}

/// The levels to choose from, and one of the user's own.
fn below_row(popup: &Popup, (id, level): (u64, u8), paint: Paint) -> El {
    let levels = Choices {
        label: "Below",
        options: When::LEVELS.map(|l| (format!("{l}%"), l)).to_vec(),
        selected: level,
    };
    let offered = segments(levels, paint, move |popup, level| {
        popup.set_when(Some(id), When::BatteryBelow(level));
    });
    let own = (!When::LEVELS.contains(&level)).then_some(level);
    let field = Field::Below(id);
    let shown = own.map_or_else(|| "Other".to_owned(), |level| format!("{level}%"));
    let other = segment(shown, own.is_some(), paint)
        .on_press(move |popup: &mut Popup| popup.type_into(field, own.map(u64::from)));
    let name = "Battery level, in percent";
    let other = typed::or_field(popup, (field, name, "%"), paint, other);
    row()
        .w_full()
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .child(text("Below").font(BODY).color(paint.theme.text))
        .child(spacer())
        .child(offered.child(other))
}

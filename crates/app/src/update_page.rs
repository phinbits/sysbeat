//! The page about updates, and the row that offers a newer version.

use std::time::SystemTime;

use rune::tok::space;
use rune::{El, Tx, col, row, spacer, text};

use crate::controls::{ROW, Switch, button, inert_button, switch_row};
use crate::popup::{BODY, Page, Paint, Popup};
use crate::settings_page::{HINT, hint, notes};
use crate::updates::{Phase, Updates};

/// Of the offer's row below a page, with the gap above it.
const OFFER: f32 = ROW + space::S2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Install,
    Releases,
}

/// What to say of the newer version, and what helps.
fn offer(updates: &Updates) -> Option<(String, Option<Action>)> {
    let version = updates.newer.as_ref()?;
    Some(match updates.phase {
        Phase::Installing => (format!("Downloading {version}…"), None),
        Phase::NotInstalled => (
            format!("Couldn't install {version}"),
            Some(Action::Releases),
        ),
        Phase::Elsewhere => ("Update Sysbeat by hand".into(), Some(Action::Releases)),
        _ => (format!("Sysbeat {version} is out"), Some(Action::Install)),
    })
}

/// The same, or else how the last look went.
fn state(updates: &Updates) -> (String, Option<Action>) {
    let said = match (updates.phase, offer(updates)) {
        (Phase::Looking, _) => "Looking…",
        (_, Some(offer)) => return offer,
        (Phase::Unchecked, None) => "Couldn't check",
        (Phase::UpToDate, None) => "Up to date",
        (_, None) => "",
    };
    (said.into(), None)
}

pub fn height() -> f32 {
    3.0 * ROW + HINT
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let page = col().key("updates").w_full();
    let Some(updates) = &popup.updates else {
        return page;
    };
    let automatic = Switch {
        key: "check-updates".into(),
        label: "Check for updates".into(),
        on: popup.checks_for_updates(),
        enabled: true,
    };
    let version = format!("Version {}", sysbeat_update::VERSION);
    let version = text(version).font(BODY).color(paint.theme.text);
    let check = button("Check now", paint, |popup| {
        popup.look_for_update(SystemTime::now());
    });
    let version = row().w_full().h(ROW).center_y().child(version);
    page.child(switch_row(automatic, paint, Popup::flip_update_checks))
        .child(hint("At most once a day, as you open Sysbeat.", paint))
        .child(version.child(spacer()).child(check.mr(-space::S2)))
        .child(state_row(state(updates), paint))
        .children(notes([&popup.save_error], paint))
}

/// Keeps its height whatever it says, so that nothing moves.
fn state_row((said, action): (String, Option<Action>), paint: Paint) -> El {
    let said = text(said).font(BODY).color(paint.theme.text_secondary);
    let action = action.map(|action| action_button(action, paint).mr(-space::S2));
    row()
        .key("update-state")
        .w_full()
        .h(ROW)
        .center_y()
        .child(said.truncate().shrink())
        .child(spacer())
        .children(action)
}

fn action_button(action: Action, paint: Paint) -> El {
    match action {
        Action::Install => button("Update", paint, Popup::install_update),
        Action::Releases => inert_button(("Releases page", "Releases page ›"), paint)
            .on_press(|popup: &mut Popup, tx: &mut Tx| popup.open_releases(tx)),
    }
}

/// What leads to the page, at the end of the settings.
pub fn entry(popup: &Popup, paint: Paint) -> Option<El> {
    popup.updates.as_ref()?;
    let open = inert_button(("Updates", "Updates ›"), paint);
    Some(open.on_press(|popup: &mut Popup| popup.go(Page::Updates)))
}

/// Only the overview and the settings offer it, below all else, so that nothing above moves.
fn offered(popup: &Popup) -> Option<(String, Option<Action>)> {
    let here = matches!(popup.page(), Page::Overview | Page::Settings(_));
    offer(popup.updates.as_ref().filter(|_| here)?)
}

pub fn offer_height(popup: &Popup) -> f32 {
    offered(popup).map_or(0.0, |_| OFFER)
}

pub fn offer_row(popup: &Popup, paint: Paint) -> Option<El> {
    let row = state_row(offered(popup)?, paint);
    Some(col().w_full().pt(space::S2).child(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_look_still_offers_what_was_found() {
        let mut updates = Updates::new(|_| {});
        updates.phase = Phase::Unchecked;
        assert_eq!(state(&updates), ("Couldn't check".to_owned(), None));
        updates.newer = Some("9.0.0".into());
        assert_eq!(state(&updates).1, Some(Action::Install));
        updates.phase = Phase::Looking;
        assert_eq!(state(&updates).1, None);
    }
}

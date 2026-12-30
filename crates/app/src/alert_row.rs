//! "Alert at": a gauge's levels, on its own page or its module's.

use rune::El;
use sysbeat_core::Gauged;

use crate::alerts;
use crate::chips::{Chip, chip_row_with};
use crate::controls::segment;
use crate::popup::{Paint, Popup};
use crate::saved::choice::OWN_LEVELS;
use crate::settings::Choice;
use crate::typed::{self, Field};

/// The levels to alert at: those the module offers and the user's own, of which any number can be
/// on.
pub fn alert_row(popup: &Popup, (choice, slot): (&Choice, usize), paint: Paint) -> Option<El> {
    let module = choice.module;
    let offered = module.alert.as_ref()?.limits;
    let at = choice.faces[slot].alerts;
    let mut levels = offered.to_vec();
    let own = at.iter().filter(|level| !offered.contains(level));
    let own_count = own.clone().count();
    levels.extend(own);
    levels.sort_unstable();
    let chips = levels.into_iter().map(|level| {
        let on = at.has(level);
        Chip {
            label: format!("{level}%"),
            on,
            press: Box::new(move |popup| set_level(popup, (module, slot), (level, !on))),
        }
    });
    let chips = chips.collect();
    let add = (own_count < OWN_LEVELS).then(|| add_level_chip(popup, (module, slot), paint));
    Some(chip_row_with("Alert at", chips, add, paint))
}

fn add_level_chip(popup: &Popup, (module, slot): Gauged, paint: Paint) -> El {
    let field = Field::Level(module, slot);
    let plus = segment("+".to_owned(), false, paint)
        .role("button")
        .label("Add an alert level")
        .fill(paint.theme.control_track)
        .on_press(move |popup: &mut Popup| popup.type_into(field, None));
    let name = "Another alert level, in percent";
    typed::or_field(popup, (field, name, "%"), paint, plus)
}

/// Turns on the level typed, or the nearest there can be.
pub fn add_level(popup: &mut Popup, gauge: Gauged, typed: u64) {
    set_level(popup, gauge, (typed.clamp(1, 99) as u8, true));
}

fn set_level(popup: &mut Popup, (module, slot): Gauged, (level, on): (u8, bool)) {
    let offered = module.alert.as_ref().map_or(&[][..], |alert| alert.limits);
    popup.change(|settings| {
        settings.set(module, |c| {
            let mut at = c.faces[slot].alerts;
            let own = at.iter().filter(|level| !offered.contains(level)).count();
            // There is no chip for it.
            if on && !at.has(level) && !offered.contains(&level) && own >= OWN_LEVELS {
                return;
            }
            at.set(level, on);
            c.faces[slot].alerts = at;
        });
    });
    popup.alert_note = None;
    if on {
        alerts::ask(&popup.handle);
    }
}

//! The states of looking for a newer version, without any network.

use crate::popup::{Page, Popup};
use crate::updates::{Phase, Updates};

/// In this state, with a newer version found or not. Whatever is asked of it does nothing.
pub fn add(popup: &mut Popup, phase: Phase, newer: bool) {
    let mut updates = Updates::new(|_| {});
    updates.phase = phase;
    updates.newer = newer.then(|| "0.2.0".to_owned());
    popup.updates = Some(updates);
}

/// Its page, as the settings lead to it.
pub fn page(popup: &mut Popup, phase: Phase, newer: bool) {
    add(popup, phase, newer);
    popup.show(Page::Settings(None));
    popup.go(Page::Updates);
}

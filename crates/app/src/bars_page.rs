//! The popup's page of how the bars of all gauges look. Every change applies and saves at once.

use rune::tok::space;
use rune::{El, col, row};
use sysbeat_core::{Backing, BarWidth, Corners, Part};

use crate::controls::{Choices, ROW, button, choice_row};
use crate::popup::{Paint, Popup};
use crate::settings::Settings;
use crate::settings_page::notes;

/// The page in a few words.
pub fn summary(settings: &Settings) -> String {
    let bars = settings.bars;
    let backing = match bars.backing {
        Backing::Nothing => "no box",
        Backing::Each => "own box",
        Backing::Shared => "shared box",
    };
    format!("{}, {backing}", bars.width.name())
}

pub fn height(popup: &Popup) -> f32 {
    let boxed = popup.edited().bars.backing != Backing::Nothing;
    ROW * (3 + usize::from(boxed)) as f32
}

pub fn view(popup: &Popup, paint: Paint) -> El {
    let settings = popup.edited();
    let bars = settings.bars;
    let backing = Choices {
        label: "Box",
        options: Backing::ALL.map(|b| (b.name().to_owned(), b)).to_vec(),
        selected: bars.backing,
    };
    let corners = Choices {
        label: "Corners",
        options: Corners::ALL.map(|c| (c.name().to_owned(), c)).to_vec(),
        selected: bars.corners,
    };
    let corners = (bars.backing != Backing::Nothing).then(|| {
        choice_row(corners, paint, |popup, corners| {
            popup.change(|settings| settings.bars.corners = corners);
        })
    });
    let width = Choices {
        label: "Width",
        options: BarWidth::ALL.map(|w| (w.name().to_owned(), w)).to_vec(),
        selected: bars.width,
    };
    col()
        .key("bars")
        .w_full()
        .child(choice_row(backing, paint, |popup, backing| {
            popup.change(|settings| settings.bars.backing = backing);
        }))
        .children(corners)
        .child(choice_row(width, paint, |popup, width| {
            popup.change(|settings| settings.bars.width = width);
        }))
        .child(only_bars_row(&settings, paint))
        .children(notes([&popup.save_error], paint))
}

/// Turns the text off everywhere at once, and on again. Modules without a bar keep theirs.
fn only_bars_row(settings: &Settings, paint: Paint) -> El {
    let only = settings.shows_only_bars();
    let label = if only {
        "Show labels and numbers too"
    } else {
        "Show only bars"
    };
    let button = button(label, paint, move |popup| {
        popup.change(|settings| settings.show_only_bars(!only));
    });
    row().h(ROW).center_y().child(button.ml(-space::S2))
}

impl Settings {
    pub fn shows_only_bars(&self) -> bool {
        let mut barred = self.modules.iter().filter(|c| c.can_have_bar());
        barred.all(|c| {
            Part::ALL
                .iter()
                .all(|p| c.parts.has(*p) == (*p == Part::Bar))
        })
    }

    pub fn show_only_bars(&mut self, only: bool) {
        for choice in self.modules.iter_mut().filter(|c| c.can_have_bar()) {
            choice.parts = if only {
                [Part::Bar].into_iter().collect()
            } else {
                choice.module.default_parts.iter().copied().collect()
            };
        }
    }
}

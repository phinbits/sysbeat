//! The rows of a look, which the default style and a gauge's own style share.

use rune::{El, row, spacer, text};
use sysbeat_core::{BarWidth, Corners, LabelAt, Module, Part, Style};

use crate::controls::{Choices, ROW, Switch, marked_choice_row, switch};
use crate::faces::Target;
use crate::popup::{BODY, Page, Paint, Popup};
use crate::reorder::{self, Item};
use crate::settings::Settings;

impl Popup {
    /// What the style page shown is about.
    fn target(&self) -> Target {
        match self.page() {
            Page::Style(module, slot, _) => Target::Gauge(module, slot),
            _ => Target::Default,
        }
    }

    pub fn restyle(&mut self, target: Target, change: impl FnOnce(&mut Style)) {
        self.change(|settings| settings.restyle(target, change));
    }
}

/// The parts as they show, without those the module can't have.
fn parts(style: Style, target: Target) -> Vec<Part> {
    let mut parts = style.bars.order.shown(style.bars.label);
    if let Target::Gauge(module, _) = target {
        parts.retain(|part| module.parts.contains(part));
    }
    parts
}

fn moved(popup: &mut Popup, from: usize, to: usize) {
    let target = popup.target();
    let style = popup.edited().style_of(target);
    let (listed, all) = (
        parts(style, target),
        style.bars.order.shown(style.bars.label),
    );
    let in_all = |at: usize| {
        let part = listed.get(at)?;
        all.iter().position(|p| p == part)
    };
    if let (Some(from), Some(to)) = (in_all(from), in_all(to)) {
        popup.restyle(target, |style| {
            style.bars.order = style.bars.order.moved(from, to, style.bars.label);
        });
    }
}

/// A handle to drag, the name and the switch of every part.
pub fn part_rows(popup: &Popup, (settings, target): (&Settings, Target), paint: Paint) -> Vec<El> {
    let style = settings.style_of(target);
    let parts = parts(style, target);
    let count = parts.len();
    let line = |(index, part): (usize, Part)| {
        let key = format!("order-{}", part.key());
        let item = Item {
            key: &key,
            name: part.name(),
            index,
            count,
            moved,
        };
        let on = style.parts.has(part);
        let shown = Switch {
            key: format!("part-{}", part.key()),
            label: part.name().to_owned(),
            on,
            enabled: settings.can_change(target, part),
        };
        let shown = switch(shown, paint, move |popup| {
            popup.restyle(target, |style| style.parts.set(part, !on));
        });
        let line = row()
            .key(key.clone())
            .w_full()
            .h(ROW)
            .center_y()
            .child(reorder::handle(item, paint))
            .child(text(part.name()).font(BODY).color(paint.theme.text))
            .child(spacer())
            .child(shown);
        reorder::place(line, (item, popup.lifted), paint)
    };
    parts.iter().copied().enumerate().map(line).collect()
}

pub fn label_row(target: Target, (at, changed): (LabelAt, bool), paint: Paint) -> El {
    let choices = Choices {
        label: "Label",
        options: LabelAt::ALL.map(|a| (a.name().to_owned(), a)).to_vec(),
        selected: at,
    };
    marked_choice_row(choices, changed, paint, move |popup, at| {
        popup.restyle(target, |style| style.bars.label = at);
    })
}

pub fn width_row(target: Target, (width, changed): (BarWidth, bool), paint: Paint) -> El {
    let choices = Choices {
        label: "Width",
        options: BarWidth::ALL.map(|w| (w.name().to_owned(), w)).to_vec(),
        selected: width,
    };
    marked_choice_row(choices, changed, paint, move |popup, width| {
        popup.restyle(target, |style| style.bars.width = width);
    })
}

pub fn corners_row(target: Target, (corners, changed): (Corners, bool), paint: Paint) -> El {
    let choices = Choices {
        label: "Corners",
        options: Corners::ALL.map(|c| (c.name().to_owned(), c)).to_vec(),
        selected: corners,
    };
    marked_choice_row(choices, changed, paint, move |popup, corners| {
        popup.restyle(target, |style| style.bars.corners = corners);
    })
}

/// Which of the width and the corners a module's gauge has a use for.
pub fn has_width(module: Module) -> bool {
    module.parts.contains(&Part::Bar)
}

pub fn has_corners(module: Module) -> bool {
    has_width(module) || module.parts.contains(&Part::Chart)
}

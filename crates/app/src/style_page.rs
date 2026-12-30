//! The popup's page of one gauge's own style. A dot marks what differs from the default.

use rune::tok::space;
use rune::{El, col, row};
use sysbeat_core::{Module, Part};

use crate::controls::{ROW, button, marked};
use crate::faces::Target;
use crate::popup::{Paint, Popup};
use crate::settings_page::{HINT, notes};
use crate::{color_row, style_rows};

pub fn height(popup: &Popup, (module, slot): (Module, usize)) -> f32 {
    let settings = popup.edited();
    let own = settings.choice(module).faces[slot].own;
    let color = settings.style_of(Target::Gauge(module, slot)).color;
    let optional = [
        module.parts.contains(&Part::Label),
        style_rows::has_width(module),
        style_rows::has_corners(module),
        own.any(),
    ];
    let rows = module.parts.len() + optional.into_iter().filter(|on| *on).count();
    HINT + ROW * rows as f32 + color_row::height(color)
}

pub fn view(popup: &Popup, (module, slot): (Module, usize), paint: Paint) -> El {
    let settings = popup.edited();
    let target = Target::Gauge(module, slot);
    let own = settings.choice(module).faces[slot].own;
    let style = settings.style_of(target);
    let bars = style.bars;
    let heading = marked(
        "Parts, from left to right",
        own.parts.is_some(),
        paint.theme.text_secondary,
    );
    let label = module
        .parts
        .contains(&Part::Label)
        .then(|| style_rows::label_row(target, (bars.label, own.label.is_some()), paint));
    let width = style_rows::has_width(module)
        .then(|| style_rows::width_row(target, (bars.width, own.width.is_some()), paint));
    let corners = style_rows::has_corners(module)
        .then(|| style_rows::corners_row(target, (bars.corners, own.corners.is_some()), paint));
    col()
        .key("style")
        .w_full()
        .child(row().h(HINT).center_y().child(heading))
        .children(style_rows::part_rows(popup, (&settings, target), paint))
        .children(label)
        .children(color_row::rows(
            popup,
            target,
            (style.color, own.color.is_some()),
            paint,
        ))
        .children(width)
        .children(corners)
        .children(own.any().then(|| reset_row((module, slot), paint)))
        .children(notes([&popup.save_error], paint))
}

fn reset_row((module, slot): (Module, usize), paint: Paint) -> El {
    let reset = button("Reset to default", paint, move |popup| {
        popup.change(|settings| {
            settings.set(module, |c| c.faces[slot].own = Default::default());
        });
    });
    row().h(ROW).center_y().child(reset.ml(-space::S2))
}

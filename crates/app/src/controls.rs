//! A button, a switch row and a segmented control, after Rune's settings example.

use rune::tok::{motion, radius, space, type_};
use rune::{Color, El, el, row, spacer, text};

use crate::popup::{Paint, Popup};

pub const ROW: f32 = 30.0;

pub fn button(label: &'static str, paint: Paint, press: fn(&mut Popup)) -> El {
    let theme = paint.theme;
    el().key(label)
        .role("button")
        .label(label)
        .focusable(true)
        .h(24.0)
        .px(space::S2)
        // Lines the text up with the content above, not the hover shape.
        .mr(-space::S2)
        .center()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(press)
        .child(
            text(label)
                .font(type_::LABEL)
                .color(theme.text)
                .a11y_hidden(),
        )
}

pub struct Switch {
    pub key: &'static str,
    pub label: &'static str,
    pub on: bool,
    /// Off means it shows its state but can't be changed.
    pub enabled: bool,
}

/// The whole row is the target.
pub fn switch_row(
    switch: Switch,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let theme = paint.theme;
    let row = row()
        .key(switch.key)
        .role("switch")
        .label(switch.label)
        .checked(switch.on)
        .w_full()
        .h(ROW)
        .center_y()
        .radius(radius::SM)
        .child(
            text(switch.label)
                .font(type_::BODY)
                .color(theme.text)
                .a11y_hidden(),
        )
        .child(spacer())
        .child(track(switch.on, paint).opacity(if switch.enabled { 1.0 } else { 0.4 }));
    if !switch.enabled {
        return row.disabled(true);
    }
    row.focusable(true).on_press(press)
}

fn track(on: bool, paint: Paint) -> El {
    const SIZE: [f32; 2] = [32.0, 18.0];
    const KNOB: f32 = 14.0;
    const INSET: f32 = (SIZE[1] - KNOB) / 2.0;
    let left = if on { SIZE[0] - KNOB - INSET } else { INSET };
    let theme = paint.theme;
    el().size(SIZE[0], SIZE[1])
        .radius(SIZE[1] / 2.0)
        .fill(if on { paint.accent } else { theme.control_off })
        .motion(motion::SNAPPY)
        .a11y_hidden()
        .child(
            el().key("knob")
                .size(KNOB, KNOB)
                .absolute(left, INSET)
                .radius(KNOB / 2.0)
                .fill(theme.knob),
        )
}

/// One choice of several, side by side.
pub fn segment(label: String, selected: bool, paint: Paint) -> El {
    let theme = paint.theme;
    let ink = if selected {
        theme.text
    } else {
        theme.text_secondary
    };
    el().key(label.clone())
        .role("segment")
        .label(label.clone())
        .checked(selected)
        .focusable(true)
        .size(40.0, 22.0)
        .center()
        .radius(radius::SM)
        .fill(if selected {
            theme.indicator
        } else {
            Color::TRANSPARENT
        })
        .child(text(label).font(type_::LABEL).color(ink).a11y_hidden())
}

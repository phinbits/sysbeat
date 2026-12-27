//! Buttons, switches and segmented controls, after Rune's settings example.

use rune::tok::{motion, radius, space, type_};
use rune::{Color, El, el, row, spacer, text};

use crate::popup::{BODY, Paint, Popup};

pub const ROW: f32 = 28.0;

pub fn button(
    label: &'static str,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let theme = paint.theme;
    el().key(label)
        .role("button")
        .label(label)
        .focusable(true)
        .h(24.0)
        .px(space::S2)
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

/// A label, what it stands at, and the page it leads to.
pub fn link_row(
    (label, value): (&'static str, String),
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let theme = paint.theme;
    let quiet = |s: String| text(s).font(BODY).color(theme.text_secondary);
    row()
        .key(label)
        .role("button")
        .label(format!("{label}: {value}"))
        .focusable(true)
        .w_full()
        .h(ROW)
        .gap(space::S1)
        .center_y()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(press)
        .child(text(label).font(BODY).color(theme.text))
        .child(spacer())
        .child(quiet(value).truncate().shrink())
        .child(quiet("›".to_owned()))
}

/// One of several values that need a row each.
pub struct Radio {
    pub key: String,
    pub label: String,
    pub on: bool,
}

pub fn radio(radio: Radio, paint: Paint, press: impl Fn(&mut Popup) + Send + Sync + 'static) -> El {
    const SIZE: f32 = 14.0;
    const DOT: f32 = 6.0;
    let theme = paint.theme;
    let (fill, dot) = if radio.on {
        (paint.accent, theme.knob)
    } else {
        (theme.control_off, Color::TRANSPARENT)
    };
    let dot = el().size(DOT, DOT).radius(DOT / 2.0).fill(dot);
    let mark = row()
        .size(SIZE, SIZE)
        .center()
        .radius(SIZE / 2.0)
        .fill(fill)
        .border(if radio.on { 0.0 } else { 1.0 }, theme.text_secondary);
    row()
        .key(radio.key)
        .role("radio")
        .label(radio.label.clone())
        .checked(radio.on)
        .focusable(true)
        .grow(1.0)
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(press)
        .child(mark.child(dot).a11y_hidden())
        .child(
            text(radio.label)
                .font(BODY)
                .color(theme.text)
                .truncate()
                .shrink()
                .a11y_hidden(),
        )
}

pub struct Switch {
    pub key: String,
    pub label: String,
    pub on: bool,
    /// Off means it shows its state but can't be changed.
    pub enabled: bool,
}

/// A label and its switch. The whole row is the target.
pub fn switch_row(
    switch: Switch,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let label = text(switch.label.clone())
        .font(BODY)
        .color(paint.theme.text)
        .a11y_hidden();
    let track = track(&switch, paint);
    let row = row().w_full().h(ROW).center_y().radius(radius::SM);
    behave(row.child(label).child(spacer()).child(track), switch, press)
}

/// The switch alone, for a row that does something else too.
pub fn switch(
    switch: Switch,
    paint: Paint,
    press: impl Fn(&mut Popup) + Send + Sync + 'static,
) -> El {
    let track = track(&switch, paint);
    let target = row().h(ROW).pl(space::S2).center_y().radius(radius::SM);
    behave(target.child(track), switch, press)
}

fn behave(target: El, switch: Switch, press: impl Fn(&mut Popup) + Send + Sync + 'static) -> El {
    let target = target
        .key(switch.key)
        .role("switch")
        .label(switch.label)
        .checked(switch.on);
    if !switch.enabled {
        return target.disabled(true);
    }
    target.focusable(true).on_press(press)
}

fn track(switch: &Switch, paint: Paint) -> El {
    const SIZE: [f32; 2] = [32.0, 18.0];
    const KNOB: f32 = 14.0;
    const INSET: f32 = (SIZE[1] - KNOB) / 2.0;
    let theme = paint.theme;
    let (left, fill) = if switch.on {
        (SIZE[0] - KNOB - INSET, paint.accent)
    } else {
        (INSET, theme.control_off)
    };
    el().size(SIZE[0], SIZE[1])
        .radius(SIZE[1] / 2.0)
        .fill(fill)
        .opacity(if switch.enabled { 1.0 } else { 0.4 })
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

/// One of several values, side by side.
pub struct Choices<T> {
    pub label: &'static str,
    pub options: Vec<(String, T)>,
    pub selected: T,
}

pub fn choice_row<T: Copy + PartialEq + Send + Sync + 'static>(
    choices: Choices<T>,
    paint: Paint,
    choose: impl Fn(&mut Popup, T) + Clone + Send + Sync + 'static,
) -> El {
    let theme = paint.theme;
    let mut segments = row()
        .role("segmented")
        .label(choices.label)
        .padding(2.0)
        .radius(radius::MD)
        .fill(theme.control_track);
    for (label, value) in choices.options {
        let choose = choose.clone();
        let segment = segment(label, value == choices.selected, paint);
        segments = segments.child(segment.on_press(move |popup: &mut Popup| choose(popup, value)));
    }
    row()
        .w_full()
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .child(text(choices.label).font(BODY).color(theme.text))
        .child(spacer())
        .child(segments)
}

/// One of several switches in a row.
pub struct Chip {
    pub label: &'static str,
    pub on: bool,
    pub enabled: bool,
    pub press: Box<dyn Fn(&mut Popup) + Send + Sync>,
}

/// Any number of them can be on, so unlike the segments of a `choice_row` they stand apart.
pub fn chip_row(label: &'static str, chips: Vec<Chip>, paint: Paint) -> El {
    let chips = chips.into_iter().map(|chip| {
        let shape = segment(chip.label.to_owned(), chip.on, paint)
            .role("switch")
            .label(format!("{label}: {}", chip.label));
        let shape = if chip.on {
            // Its fill alone doesn't show on a light card.
            shape.border(1.0, paint.theme.card_border)
        } else {
            shape.fill(paint.theme.control_track)
        };
        let press = chip.press;
        if chip.enabled {
            shape.on_press(move |popup: &mut Popup| press(popup))
        } else {
            shape.disabled(true)
        }
    });
    row()
        .w_full()
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .child(text(label).font(BODY).color(paint.theme.text))
        .child(spacer())
        .child(row().gap(space::S1).children(chips))
}

fn segment(label: String, selected: bool, paint: Paint) -> El {
    let theme = paint.theme;
    let (ink, fill) = if selected {
        (theme.text, theme.indicator)
    } else {
        (theme.text_secondary, Color::TRANSPARENT)
    };
    el().key(label.clone())
        .role("segment")
        .label(label.clone())
        .checked(selected)
        .focusable(true)
        .min_w(40.0)
        .h(22.0)
        .px(space::S1)
        .center()
        .radius(radius::SM)
        .fill(fill)
        .child(text(label).font(type_::LABEL).color(ink).a11y_hidden())
}

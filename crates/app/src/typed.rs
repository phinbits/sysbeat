//! The one small number field. It takes the place of the segment, chip or number that it sets, so
//! that no page gets longer.

use rune::tok::{space, type_};
use rune::{El, Key, KeyEvent, TextEdit, Tx, text_input};
use sysbeat_core::Module;

use crate::controls::{field_box, segment};
use crate::faces::Target;
use crate::popup::{Paint, Popup};
use crate::profiles::When;
use crate::{alert_row, own_rows, step_row};

/// What a typed number sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    /// Another alert level of one gauge.
    Level(Module, usize),
    /// Where one step of "By level" starts, by its place from the lowest.
    Step(Target, usize),
    /// The battery level of a profile's condition.
    Below(u64),
    /// The minutes between two runs of a plugin.
    Every(Module),
}

impl Popup {
    /// Opens the field, with what it stands at selected.
    pub fn type_into(&mut self, field: Field, now: Option<u64>) {
        self.take_typed();
        let text = now.map_or_else(String::new, |n| n.to_string());
        let end = text.len();
        self.typed = TextEdit::new(text);
        (self.typed.anchor, self.typed.focus) = (0, end);
        self.typed.focused = true;
        self.typing = Some(field);
    }

    /// Takes the number typed, as near as what is allowed. Without a whole number all stays.
    pub fn take_typed(&mut self) {
        let Some(field) = self.typing.take() else {
            return;
        };
        let Ok(number) = self.typed.text.trim().parse::<u64>() else {
            return;
        };
        match field {
            Field::Level(module, slot) => alert_row::add_level(self, (module, slot), number),
            Field::Step(target, step) => step_row::set_step(self, (target, step), number),
            Field::Below(id) => {
                let level = number.clamp(1, 99) as u8;
                self.set_when(Some(id), When::BatteryBelow(level));
            }
            Field::Every(module) => own_rows::set_every(self, module, number),
        }
    }
}

/// A number beside those offered, for one of the user's own.
pub struct OwnNumber {
    pub field: Field,
    /// What the field says its number is for.
    pub name: &'static str,
    pub unit: &'static str,
    /// The one in use, unless one of those offered is.
    pub shown: Option<String>,
    /// What the field opens with.
    pub now: Option<u64>,
    pub narrowest: f32,
}

/// The segment that shows it, or says "Other", and opens the field.
pub fn own_number(popup: &Popup, own: OwnNumber, paint: Paint) -> El {
    let (field, now) = (own.field, own.now);
    let on = own.shown.is_some();
    let shown = own.shown.unwrap_or_else(|| "Other".to_owned());
    let closed = segment(shown, on, paint)
        .min_w(own.narrowest)
        .on_press(move |popup: &mut Popup| popup.type_into(field, now));
    or_field(popup, (field, own.name, own.unit), paint, closed)
}

/// `closed`, or the field in its place while `field` is typed into.
pub fn or_field(
    popup: &Popup,
    (field, name, unit): (Field, &'static str, &'static str),
    paint: Paint,
    closed: El,
) -> El {
    if popup.typing != Some(field) {
        return closed;
    }
    let theme = paint.theme;
    let input = text_input(&popup.typed, type_::LABEL)
        .key("typed")
        .label(name)
        .single_line()
        .max_len(4)
        .placeholder(unit, theme.text_secondary)
        .w_full()
        .color(theme.text)
        .on_edit(|popup: &mut Popup| &mut popup.typed)
        .on_submit(|popup: &mut Popup, _| popup.take_typed())
        .on_focus_change(move |popup: &mut Popup, focused, _| {
            // Not the one that was opened from here.
            if !focused && popup.typing == Some(field) {
                popup.take_typed();
            }
        });
    field_box(input, paint)
        .key("typed-box")
        .w(40.0)
        .px(space::S1)
        .border(1.0, paint.accent)
        // Before the field, which would only leave on Escape, and so take what is typed.
        .on_key_preview(|popup: &mut Popup, event: &KeyEvent, _: &mut Tx| {
            let escape = matches!(event.key, Key::Escape);
            if escape {
                popup.typing = None;
            }
            escape
        })
}

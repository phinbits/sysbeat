//! Rows of switches side by side, of which any number can be on.

use rune::tok::space;
use rune::{El, row, spacer, text};

use crate::controls::{ROW, segment};
use crate::popup::{BODY, CONTENT_WIDTH, Paint, Popup};

/// One of several switches in a row.
pub struct Chip {
    pub label: String,
    pub on: bool,
    pub press: Box<dyn Fn(&mut Popup) + Send + Sync>,
}

/// Any number of them can be on, so unlike the segments of a `choice_row` they stand apart.
pub fn chip_row(label: &'static str, chips: Vec<Chip>, paint: Paint) -> El {
    chip_line((label, label), (chips, None), paint)
}

/// The same with something else after the chips.
pub fn chip_row_with(label: &'static str, chips: Vec<Chip>, last: Option<El>, paint: Paint) -> El {
    chip_line((label, label), (chips, last), paint)
}

/// How many of the chips each row takes, so that all of them fit.
pub fn chip_rows<'a>(labels: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut taken = 0.0;
    for label in labels {
        let width = chip_width(label) + space::S1;
        match rows.last_mut() {
            Some(chips) if taken + width - space::S1 <= CHIPS => {
                *chips += 1;
                taken += width;
            }
            _ => {
                rows.push(1);
                taken = width;
            }
        }
    }
    rows
}

/// The narrowest a chip is.
const CHIP: f32 = 36.0;

/// Beside a row's label.
const CHIPS: f32 = CONTENT_WIDTH - 44.0;

/// About what a chip or a segment with this text takes.
pub fn chip_width(label: &str) -> f32 {
    let width = |c: char| match c {
        'M' | 'W' | 'm' | 'w' => 11.0,
        'A'..='Z' => 8.0,
        c if !c.is_ascii() => 11.0,
        _ => 6.0,
    };
    (label.chars().map(width).sum::<f32>() + 10.0).max(CHIP)
}

/// Chips that may need several rows, of which the first says what they are.
pub fn wrapped_chips(label: &'static str, chips: Vec<Chip>, paint: Paint) -> Vec<El> {
    let rows = chip_rows(chips.iter().map(|chip| chip.label.as_str()));
    let mut chips = chips.into_iter();
    let rows = rows.into_iter().enumerate().map(|(i, count)| {
        let shown = if i == 0 { label } else { "" };
        let row = chips.by_ref().take(count).collect();
        chip_line((shown, label), (row, None), paint).key(format!("{label}-{i}"))
    });
    rows.collect()
}

fn chip_line(
    (shown, label): (&'static str, &'static str),
    (chips, last): (Vec<Chip>, Option<El>),
    paint: Paint,
) -> El {
    let chips = chips.into_iter().map(|chip| {
        let shape = segment(chip.label.clone(), chip.on, paint)
            .role("switch")
            .label(format!("{label}: {}", chip.label))
            // Five of them share a row with their label.
            .min_w(CHIP);
        let shape = if chip.on {
            // Its fill alone doesn't show on a light card.
            shape.border(1.0, paint.theme.card_border)
        } else {
            shape.fill(paint.theme.control_track)
        };
        let press = chip.press;
        shape.on_press(move |popup: &mut Popup| press(popup))
    });
    row()
        .w_full()
        .h(ROW)
        .gap(space::S2)
        .center_y()
        .child(text(shown).font(BODY).color(paint.theme.text))
        .child(spacer())
        .child(row().gap(space::S1).children(chips).children(last))
}

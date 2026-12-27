//! Rows that can be dragged to another place in their list.

use rune::tok::{motion, radius};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Tx, col, el};

use crate::controls::ROW;
use crate::popup::{Paint, Popup};

/// A row that is being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifted {
    from: usize,
    /// How far, in points.
    by: f32,
}

/// One row of a list whose rows are all `ROW` high.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub index: usize,
    pub count: usize,
    /// Moves the first row to the place of the second.
    pub moved: fn(&mut Popup, usize, usize),
}

/// Drags the row, or moves it with the arrow keys.
pub fn handle(item: Item, paint: Paint) -> El {
    let Item {
        index,
        count,
        moved,
        ..
    } = item;
    let line = || el().size(9.0, 1.5).fill(paint.theme.text_secondary);
    col()
        .key(format!("move-{}", item.key))
        .role("button")
        .label(format!(
            "Move {}. Use the up and down arrow keys.",
            item.name
        ))
        .focusable(true)
        .cursor(Cursor::Grab)
        .size(20.0, ROW)
        // Lines the grip up with the labels below, not its target.
        .ml(-5.5)
        .center()
        .gap(2.0)
        .radius(radius::SM)
        .on_key(move |popup: &mut Popup, event: &KeyEvent, _: &mut Tx| {
            let target = match event.key {
                Key::Up => index.checked_sub(1),
                Key::Down => Some(index + 1).filter(|to| *to < count),
                _ => return false,
            };
            if let Some(target) = target {
                moved(popup, index, target);
            }
            true
        })
        .on_drag(move |popup: &mut Popup, drag: &mut Drag, tx: &mut Tx| {
            let lifted = Lifted {
                from: index,
                by: drag.dy,
            };
            popup.lifted = (drag.phase != Phase::Up).then_some(lifted);
            tx.instant();
            if drag.phase == Phase::Up && !drag.cancelled() {
                let target = landing(index, count, drag.dy);
                if target != index {
                    moved(popup, index, target);
                }
            }
        })
        .child(line())
        .child(line())
        .child(line())
}

/// The row where it is while one of its list is dragged.
pub fn place(row: El, (item, lifted): (Item, Option<Lifted>), paint: Paint) -> El {
    let Some(lifted) = lifted else {
        return row;
    };
    if lifted.from == item.index {
        let row = row.offset(0.0, lifted.by).paint_order(1);
        return row.radius(radius::SM).fill(paint.theme.card);
    }
    let shift = shift(item.index, item.count, lifted);
    row.offset(0.0, shift).offset_motion(motion::SNAPPY)
}

/// The place a row from `from` lands at.
fn landing(from: usize, count: usize, by: f32) -> usize {
    let place = from as f32 + (by / ROW).round();
    place.clamp(0.0, (count - 1) as f32) as usize
}

/// How far row `index` makes room for the lifted one.
fn shift(index: usize, count: usize, lifted: Lifted) -> f32 {
    let from = lifted.from;
    let to = landing(from, count, lifted.by);
    if from < index && index <= to {
        -ROW
    } else if to <= index && index < from {
        ROW
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_lands_where_most_of_it_is() {
        assert_eq!(landing(1, 6, 0.4 * ROW), 1);
        assert_eq!(landing(1, 6, 1.6 * ROW), 3);
        assert_eq!(landing(1, 6, -9.0 * ROW), 0);
        assert_eq!(landing(1, 6, 9.0 * ROW), 5);
    }
}

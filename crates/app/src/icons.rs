//! The few icons the popup has: one per module, and the way to the settings.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use rune::{El, Icon, icon};
use sysbeat_core::Module;

use crate::popup::Paint;

const SIZE: f32 = 14.0;
/// What the drawings are made for.
const VIEW: f32 = 16.0;

static GEAR: Icon = Icon {
    name: "settings",
    view: VIEW,
    body: concat!(
        r#"<path d="M6.69 3.28L6.9 1.59L9.1 1.59L9.31 3.28L10.42 3.74L11.75 2.69L13.31 4.25L12.26 5.58L12.72 6.69L14.41 6.9L14.41 9.1L12.72 9.31L12.26 10.42L13.31 11.75L11.75 13.31L10.42 12.26L9.31 12.72L9.1 14.41L6.9 14.41L6.69 12.72L5.58 12.26L4.25 13.31L2.69 11.75L3.74 10.42L3.28 9.31L1.59 9.1L1.59 6.9L3.28 6.69L3.74 5.58L2.69 4.25L4.25 2.69L5.58 3.74Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#,
        r#"<circle cx="8" cy="8" r="2" stroke="currentColor" stroke-width="1.3" fill="none"/>"#,
    ),
};

pub fn gear(paint: Paint) -> El {
    icon(&GEAR, SIZE).color(paint.theme.text).a11y_hidden()
}

pub fn of(module: Module, paint: Paint) -> El {
    icon(drawing(module), SIZE)
        .color(paint.theme.text_secondary)
        .a11y_hidden()
}

/// Rune wants icons that live forever. Modules do, so each gets one, once.
fn drawing(module: Module) -> &'static Icon {
    static DRAWN: LazyLock<Mutex<HashMap<&str, &Icon>>> = LazyLock::new(Mutex::default);
    let mut drawn = DRAWN.lock().unwrap_or_else(PoisonError::into_inner);
    drawn.entry(module.key).or_insert_with(|| {
        Box::leak(Box::new(Icon {
            name: module.key,
            view: VIEW,
            body: module.icon,
        }))
    })
}

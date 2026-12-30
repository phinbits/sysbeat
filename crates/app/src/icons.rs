//! The few icons the popup has: those of modules and plugins, and the way to the settings.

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
    drawn(module.icon, paint)
}

/// The icon that `body`, as in [`sysbeat_core::Info::icon`], draws.
pub fn drawn(body: &str, paint: Paint) -> El {
    icon(drawing(body), SIZE)
        .color(paint.theme.text_secondary)
        .a11y_hidden()
}

/// Rune wants icons that live forever, so each drawing gets one, once. Not each module: a plugin's
/// icon can change while the app runs.
fn drawing(body: &str) -> &'static Icon {
    static DRAWN: LazyLock<Mutex<HashMap<&str, &Icon>>> = LazyLock::new(Mutex::default);
    let mut drawn = DRAWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = drawn.get(body) {
        return known;
    }
    let body: &'static str = String::leak(body.to_owned());
    let icon: &'static Icon = Box::leak(Box::new(Icon {
        name: "module",
        view: VIEW,
        body,
    }));
    drawn.insert(body, icon);
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_kept_by_what_it_draws() {
        let (old, new) = (
            drawing("<path d=\"M1 1h2\"/>"),
            drawing("<path d=\"M1 1h3\"/>"),
        );
        assert!(!std::ptr::eq(old, new));
        assert_eq!(new.body, "<path d=\"M1 1h3\"/>");
        let same = String::from(old.body);
        assert!(std::ptr::eq(old, drawing(&same)));
    }
}

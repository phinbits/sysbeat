use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};

type Window = CFDictionary<CFString, CFType>;
type Windows = CFRetained<CFArray<Window>>;

/// For windows that are new since, as those of another display.
const LISTED_AGAIN: Duration = Duration::from_secs(30);

const ALL_WINDOWS: u32 = 0;
/// Window levels of the menu bar and of the items in it (CGWindowLevel.h).
const MENU_BAR: i64 = 24;
const MENU_BAR_ITEM: i64 = 25;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C-unwind" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Option<NonNull<CFArray>>;
    fn CGWindowListCreateDescriptionFromArray(ids: &CFArray) -> Option<NonNull<CFArray>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBar {
    /// It shows this app's item.
    Shown,
    /// It is there without the item. macOS hides one that doesn't fit beside the notch, and tells
    /// nobody.
    NoRoom,
    /// No display shows a menu bar: an app fills the screen, or the screen is locked.
    Hidden,
}

/// The windows that tell: the menu bars', and those of this app's item. Describing a few by their
/// numbers costs a fraction of listing all.
struct Known {
    ids: Vec<u32>,
    listed_at: Instant,
}

/// `None` when there is no telling, as before this app has an item.
pub fn menu_bar() -> Option<MenuBar> {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let recent = known
        .take()
        .filter(|k| k.listed_at.elapsed() < LISTED_AGAIN);
    let described = recent.and_then(|k| Some((describe(&k.ids)?, k)));
    let windows = match described {
        Some((windows, recent)) => {
            *known = Some(recent);
            windows
        }
        None => list()?,
    };
    let own = i64::from(std::process::id());
    let mut ids = Vec::new();
    let (mut bar, mut item) = (false, None);
    for window in windows.iter() {
        match level(&window) {
            Some(MENU_BAR) => bar |= is_on_screen(&window),
            Some(MENU_BAR_ITEM) if number(&window, "kCGWindowOwnerPID") == Some(own) => {
                // One per display.
                item = Some(item == Some(true) || is_on_screen(&window));
            }
            _ => continue,
        }
        ids.extend(number(&window, "kCGWindowNumber").and_then(|id| u32::try_from(id).ok()));
    }
    let item = item?;
    known.get_or_insert_with(|| Known {
        ids,
        listed_at: Instant::now(),
    });
    Some(match (bar, item) {
        (false, _) => MenuBar::Hidden,
        (true, true) => MenuBar::Shown,
        (true, false) => MenuBar::NoRoom,
    })
}

fn list() -> Option<Windows> {
    // SAFETY: takes plain numbers. It returns an array to release, or null.
    let windows = unsafe { CGWindowListCopyWindowInfo(ALL_WINDOWS, 0) }?;
    // SAFETY: the array is owned here, and holds a dictionary with string keys per window.
    Some(unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(windows)) })
}

/// `None` when one of them is gone.
fn describe(ids: &[u32]) -> Option<Windows> {
    let mut values: Vec<*const c_void> = ids.iter().map(|id| *id as usize as _).collect();
    let count = isize::try_from(values.len()).ok()?;
    // SAFETY: without callbacks the array only copies the `count` values, which here are the window
    // numbers themselves, as the call below wants them.
    let windows = unsafe {
        let ids = CFArray::new(None, values.as_mut_ptr(), count, null())?;
        CGWindowListCreateDescriptionFromArray(&ids)?
    };
    // SAFETY: as in `list`.
    let windows: Windows = unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(windows)) };
    (windows.len() == ids.len()).then_some(windows)
}

fn level(window: &Window) -> Option<i64> {
    number(window, "kCGWindowLayer")
}

/// The key is missing from windows that aren't.
fn is_on_screen(window: &Window) -> bool {
    let value = window.get(&CFString::from_static_str("kCGWindowIsOnscreen"));
    value
        .and_then(|v| Some(v.downcast_ref::<CFBoolean>()?.as_bool()))
        .unwrap_or(false)
}

fn number(window: &Window, key: &'static str) -> Option<i64> {
    let value = window.get(&CFString::from_static_str(key))?;
    value.downcast_ref::<CFNumber>()?.as_i64()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_without_an_item_cannot_tell() {
        assert_eq!(super::menu_bar(), None);
    }
}

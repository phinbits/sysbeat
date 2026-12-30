use rune_objc::app_kit::{NSApplication, NSWindow};
use rune_objc::autoreleasepool;
use rune_objc::foundation::NSThread;

/// The window level of an item in the menu bar (CGWindowLevel.h).
const MENU_BAR_ITEM: isize = 25;

/// Whether the menu bar under this app's item is dark. That depends on the wallpaper too, not only
/// on dark mode, so the item's own window is asked. `None` without an item, and off the main thread.
pub fn menu_bar_dark() -> Option<bool> {
    if !NSThread::is_main_thread() {
        return None;
    }
    autoreleasepool(|| {
        // SAFETY: this is the main thread.
        let app = unsafe { NSApplication::shared_application() };
        app.windows().to_vec().into_iter().find_map(|window| {
            // SAFETY: the application's windows are all windows.
            let window = unsafe { window.cast::<NSWindow>() };
            let item = window.level() == MENU_BAR_ITEM;
            item.then(|| {
                let name = window.effective_appearance().name().to_string();
                name.contains("Dark")
            })
        })
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_main_thread_can_tell() {
        let asked = std::thread::spawn(super::menu_bar_dark);
        assert_eq!(asked.join().unwrap(), None);
    }
}

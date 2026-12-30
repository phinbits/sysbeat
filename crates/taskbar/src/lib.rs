//! The part of the system's own bar that Sysbeat uses.
//!
//! On Windows, a strip of gauges embedded in the taskbar, left of the notification area. Windows
//! has no supported API for this: the strip is a layered child window of the taskbar, re-embedded
//! when Explorer restarts. On macOS, whether the menu bar shows this app's item. On both, where
//! the pointer is, whether the user is away, and whether there is an external display. Other platforms have none of it.

#[cfg(target_os = "macos")]
mod appearance;
#[cfg(any(windows, target_os = "macos"))]
mod away;
#[cfg(any(windows, target_os = "macos"))]
mod displays;
#[cfg(target_os = "macos")]
mod menu_bar;
mod pointer;
#[cfg(windows)]
mod strip;
#[cfg(windows)]
mod surface;
#[cfg(windows)]
mod taskbar;

#[cfg(target_os = "macos")]
pub use appearance::menu_bar_dark;
#[cfg(target_os = "macos")]
pub use away::watch as watch_away;
#[cfg(any(windows, target_os = "macos"))]
pub use displays::external_display;
#[cfg(target_os = "macos")]
pub use menu_bar::{MenuBar, menu_bar};
pub use pointer::pointer;
#[cfg(windows)]
pub use strip::Strip;
#[cfg(windows)]
pub use taskbar::full_screen_app;

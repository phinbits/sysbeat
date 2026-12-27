//! A strip of gauges embedded in the Windows taskbar, left of the notification area.
//!
//! Windows has no supported API for this. The strip is a layered child window of the taskbar,
//! re-embedded when Explorer restarts. Everything here compiles to nothing on other platforms.
#![cfg(windows)]

mod strip;
mod surface;
mod taskbar;

pub use strip::{ScreenRect, Strip};

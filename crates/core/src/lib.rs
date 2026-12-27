//! What modules are and the ones that come with the app, and gauge drawing. No UI framework and no
//! window code.

mod alerts;
mod battery;
mod connection;
mod disk;
mod font;
pub mod format;
mod gauge;
mod gpu;
mod health;
mod history;
mod latency;
mod memory;
mod module;
mod modules;
mod network;
mod process;
mod public_address;
mod rate;
mod render;

pub use alerts::Alerts;
pub use battery::percent_on_battery;
pub use font::FontError;
pub use gauge::{Backing, BarWidth, Bars, Click, Corners, Gauge, Look, ScreenRect, strip_width};
pub use history::History;
pub use module::{
    ARROWS, Alert, Ask, DASH, Details, Flags, Graph, Info, Line, Meter, Module, PER_SECOND, Part,
    Place, Reading, Toggle, Unit,
};
pub use render::{GaugeRenderer, GaugeStyle, Image};

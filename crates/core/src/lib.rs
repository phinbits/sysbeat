//! What modules are and the ones that come with the app, and gauge drawing. No UI framework and no
//! window code.

mod alerts;
mod battery;
mod color;
mod connection;
mod custom;
mod disk;
mod font;
pub mod format;
mod gauge;
mod gpu;
mod graphs;
mod health;
mod history;
mod image;
mod latency;
mod layout;
mod memory;
mod module;
mod modules;
mod network;
mod own;
mod preset;
mod process;
mod public_address;
mod rate;
mod render;
mod style;

pub use alerts::{AlertAt, Alerts, Gauged};
pub use battery::percent_on_battery;
pub use color::{Color, Coloring, Levels, Swatch};
pub use custom::{BarInfo, LABEL_CHARS, Label, MOST_BARS, MOST_OPTIONS, OptionInfo, Picked};
pub use font::FontError;
pub use gauge::{Gauge, Look};
pub use history::History;
pub use image::Image;
pub use layout::{Click, ScreenRect, strip_width};
pub use module::{
    ARROWS, Alert, Ask, DASH, Details, Flags, Graph, Info, Line, Meter, Module, PER_SECOND, Part,
    Place, Reading, Toggle, Unit, Used,
};
pub use own::{Own, Parts, shows_something, without_text};
pub use preset::Preset;
pub use render::{GaugeRenderer, GaugeStyle};
pub use style::{Backing, BarWidth, Bars, Corners, LabelAt, Limits, Order, Style};

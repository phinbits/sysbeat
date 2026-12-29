//! The part of the system's own bar that isn't the tray icon: the Windows taskbar strip, and on
//! macOS whether the menu bar has room for the item.

use std::error::Error;
use std::sync::Arc;

use sysbeat_core::{Click, Gauge, GaugeRenderer, ScreenRect};

/// How the gauges are doing in the menu bar or on the taskbar. `None` where there is no telling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Shown,
    NoRoom,
    /// It is out of sight itself, as behind an app that fills the screen.
    Hidden,
}

#[cfg(windows)]
#[derive(Clone, Default)]
pub struct Taskbar(std::sync::Arc<std::sync::Mutex<Option<sysbeat_taskbar::Strip>>>);

#[cfg(windows)]
impl Taskbar {
    /// Also tells when the user leaves and comes back.
    pub fn start(
        &self,
        renderer: Arc<GaugeRenderer>,
        (on_click, on_away): (
            impl Fn(Click) + Send + 'static,
            impl Fn(bool) + Send + Sync + 'static,
        ),
    ) -> Result<(), Box<dyn Error>> {
        *self.lock() = Some(sysbeat_taskbar::Strip::new(renderer, on_click, on_away)?);
        Ok(())
    }

    /// Without gauges the strip leaves the taskbar.
    pub fn set(&self, gauges: Vec<Gauge>) {
        if let Some(strip) = &*self.lock() {
            strip.set(gauges);
        }
    }

    pub fn state(&self) -> Option<Bar> {
        if self.is_covered() {
            return Some(Bar::Hidden);
        }
        let placed = self.lock().as_ref()?.is_placed();
        Some(if placed { Bar::Shown } else { Bar::NoRoom })
    }

    /// Whether the strip is on the taskbar, also while an app covers both.
    pub fn has_strip(&self) -> bool {
        let strip = self.lock();
        strip
            .as_ref()
            .is_some_and(sysbeat_taskbar::Strip::is_placed)
    }

    /// The strip's part of the screen, while the taskbar has it.
    pub fn rect(&self) -> Option<ScreenRect> {
        self.lock().as_ref()?.rect()
    }

    /// Whether an app covers the taskbar, and so shouldn't have a widget on top either.
    pub fn is_covered(&self) -> bool {
        sysbeat_taskbar::full_screen_app()
    }

    /// Removes the strip and gives the task buttons their room back.
    pub fn stop(&self) {
        drop(self.lock().take());
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<sysbeat_taskbar::Strip>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(not(windows))]
#[derive(Clone, Default)]
pub struct Taskbar {}

#[cfg(not(windows))]
impl Taskbar {
    /// Only tells when the user leaves and comes back.
    pub fn start(
        &self,
        _renderer: Arc<GaugeRenderer>,
        (_on_click, _on_away): (
            impl Fn(Click) + Send + 'static,
            impl Fn(bool) + Send + Sync + 'static,
        ),
    ) -> Result<(), Box<dyn Error>> {
        #[cfg(target_os = "macos")]
        sysbeat_taskbar::watch_away(_on_away);
        Ok(())
    }

    pub fn set(&self, _gauges: Vec<Gauge>) {}

    pub fn has_strip(&self) -> bool {
        false
    }

    /// There is no strip.
    pub fn rect(&self) -> Option<ScreenRect> {
        None
    }

    #[cfg(target_os = "macos")]
    pub fn state(&self) -> Option<Bar> {
        use sysbeat_taskbar::MenuBar;
        Some(match sysbeat_taskbar::menu_bar()? {
            MenuBar::Shown => Bar::Shown,
            MenuBar::NoRoom => Bar::NoRoom,
            MenuBar::Hidden => Bar::Hidden,
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn state(&self) -> Option<Bar> {
        None
    }

    /// macOS keeps the widget off full-screen apps itself.
    pub fn is_covered(&self) -> bool {
        false
    }

    pub fn stop(&self) {}
}

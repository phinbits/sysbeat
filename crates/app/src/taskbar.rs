//! The Windows taskbar strip, and a stand-in that does nothing on other platforms.

use std::error::Error;

use sysbeat_core::Gauge;

use crate::placement::ScreenRect;

#[cfg(windows)]
#[derive(Clone, Default)]
pub struct Taskbar(std::sync::Arc<std::sync::Mutex<Option<sysbeat_taskbar::Strip>>>);

#[cfg(windows)]
impl Taskbar {
    pub fn start(
        &self,
        on_click: impl Fn(ScreenRect) + Send + 'static,
    ) -> Result<(), Box<dyn Error>> {
        let renderer = sysbeat_core::GaugeRenderer::new()?;
        *self.lock() = Some(sysbeat_taskbar::Strip::new(renderer, on_click)?);
        Ok(())
    }

    pub fn set(&self, gauges: Vec<Gauge>) {
        if let Some(strip) = &*self.lock() {
            strip.set(gauges);
        }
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
    pub fn start(
        &self,
        _on_click: impl Fn(ScreenRect) + Send + 'static,
    ) -> Result<(), Box<dyn Error>> {
        Ok(())
    }

    pub fn set(&self, _gauges: Vec<Gauge>) {}

    pub fn stop(&self) {}
}

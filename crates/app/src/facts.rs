//! What the conditions of profiles depend on.

/// What some condition asks for. Nothing else is looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub battery: bool,
    pub displays: bool,
}

impl Watch {
    pub fn any(self) -> bool {
        self.battery || self.displays
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    /// The percentage left while running on battery.
    pub on_battery: Option<u8>,
    pub external_display: bool,
}

impl Facts {
    pub fn read(watch: Watch) -> Self {
        let percent = watch.battery.then(sysbeat_core::percent_on_battery);
        Self {
            on_battery: percent.flatten().map(|p| p.round() as u8),
            external_display: watch.displays && external_display(),
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn external_display() -> bool {
    sysbeat_taskbar::external_display()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn external_display() -> bool {
    false
}

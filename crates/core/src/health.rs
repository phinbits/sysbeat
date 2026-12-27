/// What a battery's panel shows beyond its level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    /// Full charge now against when new. Windows only tells through each battery's driver, which
    /// this doesn't ask.
    pub percent: Option<f32>,
    /// As above.
    pub cycles: Option<u32>,
    /// Into the battery when positive, out of it when negative.
    pub watts: Option<f32>,
}

/// `None` on a machine without a battery.
pub fn read() -> Option<Health> {
    source::read()
}

#[cfg(target_os = "macos")]
mod source {
    use objc2_core_foundation::{CFNumber, CFRetained, CFString};
    use objc2_io_kit::{
        IOObjectRelease, IORegistryEntryCreateCFProperty, IOServiceGetMatchingService,
        IOServiceMatching, io_service_t, kIOMainPortDefault,
    };

    use super::Health;

    struct Service(io_service_t);

    impl Service {
        fn battery() -> Option<Self> {
            // SAFETY: a valid class name, and a matching dictionary made from it.
            let service = unsafe {
                let matching = IOServiceMatching(c"AppleSmartBattery".as_ptr())?;
                let matching = CFRetained::cast_unchecked(matching);
                IOServiceGetMatchingService(kIOMainPortDefault, Some(matching))
            };
            (service != 0).then_some(Self(service))
        }

        fn number(&self, key: &str) -> Option<i64> {
            let key = CFString::from_str(key);
            // SAFETY: the service is held until `self` drops, and the default allocator is `None`.
            let value = unsafe { IORegistryEntryCreateCFProperty(self.0, Some(&key), None, 0) }?;
            value.downcast_ref::<CFNumber>()?.as_i64()
        }
    }

    impl Drop for Service {
        fn drop(&mut self) {
            IOObjectRelease(self.0);
        }
    }

    pub fn read() -> Option<Health> {
        let battery = Service::battery()?;
        let design = battery.number("DesignCapacity").filter(|c| *c > 0);
        // Older Macs only have the second.
        let full = ["NominalChargeCapacity", "AppleRawMaxCapacity"];
        let full = full.iter().find_map(|key| battery.number(key));
        let milliwatts = battery
            .number("Amperage")
            .zip(battery.number("Voltage"))
            .map(|(milliamps, millivolts)| milliamps as f32 * millivolts as f32 / 1e3);
        Some(Health {
            percent: full
                .zip(design)
                .map(|(full, design)| (full as f32 / design as f32 * 100.0).clamp(0.0, 100.0)),
            cycles: battery
                .number("CycleCount")
                .and_then(|c| u32::try_from(c).ok()),
            watts: milliwatts.map(|mw| mw / 1e3),
        })
    }
}

#[cfg(windows)]
mod source {
    use std::ptr::null;

    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState,
    };

    use super::Health;

    /// What Windows reports for a rate it doesn't know.
    const UNKNOWN: u32 = 0x8000_0000;

    pub fn read() -> Option<Health> {
        let mut state = SYSTEM_BATTERY_STATE::default();
        let size = size_of::<SYSTEM_BATTERY_STATE>() as u32;
        // SAFETY: takes no input, and `state` is a valid out pointer of `size` bytes.
        let status = unsafe {
            CallNtPowerInformation(SystemBatteryState, null(), 0, (&raw mut state).cast(), size)
        };
        if status != 0 || !state.BatteryPresent {
            return None;
        }
        // Milliwatts, negative while discharging.
        let watts = (state.Rate != UNKNOWN).then_some(state.Rate as i32 as f32 / 1e3);
        Some(Health {
            percent: None,
            cycles: None,
            watts,
        })
    }
}

/// Linux isn't supported yet.
#[cfg(not(any(windows, target_os = "macos")))]
mod source {
    pub fn read() -> Option<super::Health> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_battery_has_plausible_health() {
        let Some(health) = super::read() else { return };
        assert!(health.watts.is_none_or(|w| w.abs() < 300.0), "{health:?}");
        assert!(health.percent.is_none_or(|p| p > 0.0), "{health:?}");
    }
}

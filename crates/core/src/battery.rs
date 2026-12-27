#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percent: f32,
    pub power: Power,
}

/// Minutes are `None` while the system is still working them out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Charging {
        minutes_to_full: Option<u32>,
    },
    OnBattery {
        minutes_left: Option<u32>,
    },
    /// On mains power without charging: full, or held at a limit.
    PluggedIn,
}

/// `None` on a machine without a battery.
pub fn read() -> Option<Battery> {
    source::read()
}

/// The percentage left while running on battery.
pub fn percent_on_battery() -> Option<f32> {
    read()
        .filter(|b| matches!(b.power, Power::OnBattery { .. }))
        .map(|b| b.percent)
}

#[cfg(target_os = "macos")]
mod source {
    use objc2_core_foundation::{
        CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
    };
    use objc2_io_kit::{
        IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription,
    };

    use super::{Battery, Power};

    type Description = CFDictionary<CFString, CFType>;

    pub fn read() -> Option<Battery> {
        let info = IOPSCopyPowerSourcesInfo()?;
        // SAFETY: `info` came from the call above, the list holds the handles it describes, and
        // IOPSKeys.h documents every description as a dictionary with string keys.
        unsafe {
            let sources = IOPSCopyPowerSourcesList(Some(&info))?;
            let sources = CFRetained::cast_unchecked::<CFArray<CFType>>(sources);
            sources.iter().find_map(|source| {
                let source = IOPSGetPowerSourceDescription(Some(&info), Some(&source))?;
                battery(&CFRetained::cast_unchecked::<Description>(source))
            })
        }
    }

    fn battery(source: &Description) -> Option<Battery> {
        if text(source, "Type")? != "InternalBattery" {
            return None;
        }
        let (current, max) = (
            number(source, "Current Capacity")?,
            number(source, "Max Capacity")?,
        );
        let charging = value(source, "Is Charging")
            .and_then(|v| Some(v.downcast_ref::<CFBoolean>()?.as_bool()))
            .unwrap_or(false);
        // -1 while macOS is still estimating.
        let minutes = |key| number(source, key).and_then(|m| u32::try_from(m).ok());
        let power = if charging {
            Power::Charging {
                minutes_to_full: minutes("Time to Full Charge").filter(|m| *m > 0),
            }
        } else if text(source, "Power Source State")? == "Battery Power" {
            Power::OnBattery {
                minutes_left: minutes("Time to Empty").filter(|m| *m > 0),
            }
        } else {
            Power::PluggedIn
        };
        (max > 0).then(|| Battery {
            percent: (current as f32 / max as f32 * 100.0).clamp(0.0, 100.0),
            power,
        })
    }

    fn value(source: &Description, key: &str) -> Option<CFRetained<CFType>> {
        source.get(&CFString::from_str(key))
    }

    fn text(source: &Description, key: &str) -> Option<String> {
        Some(value(source, key)?.downcast_ref::<CFString>()?.to_string())
    }

    fn number(source: &Description, key: &str) -> Option<i64> {
        value(source, key)?.downcast_ref::<CFNumber>()?.as_i64()
    }
}

#[cfg(windows)]
mod source {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    use super::{Battery, Power};

    // SYSTEM_POWER_STATUS values (winbase.h).
    const CHARGING: u8 = 8;
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    const ON_BATTERY: u8 = 0;

    pub fn read() -> Option<Battery> {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid out pointer.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return None;
        }
        battery(&status)
    }

    fn battery(status: &SYSTEM_POWER_STATUS) -> Option<Battery> {
        let flag = status.BatteryFlag;
        if flag == UNKNOWN || flag & NO_BATTERY != 0 || status.BatteryLifePercent > 100 {
            return None;
        }
        let power = if flag & CHARGING != 0 {
            // Windows doesn't estimate this.
            Power::Charging {
                minutes_to_full: None,
            }
        } else if status.ACLineStatus == ON_BATTERY {
            let seconds = Some(status.BatteryLifeTime).filter(|s| *s != u32::MAX);
            Power::OnBattery {
                minutes_left: seconds.map(|s| s / 60),
            }
        } else {
            Power::PluggedIn
        };
        Some(Battery {
            percent: f32::from(status.BatteryLifePercent),
            power,
        })
    }
}

/// Linux isn't supported yet.
#[cfg(not(any(windows, target_os = "macos")))]
mod source {
    pub fn read() -> Option<super::Battery> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_battery_reads_as_a_percentage() {
        if let Some(battery) = super::read() {
            assert!((0.0..=100.0).contains(&battery.percent));
        }
    }
}

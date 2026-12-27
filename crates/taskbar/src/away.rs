//! Whether the user is away: the screen is locked, or the displays are off.

use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    Locked,
    DisplaysOff,
}

/// Tells when the first cause begins and the last one ends.
pub(crate) struct Away {
    causes: Mutex<[bool; 2]>,
    on_change: Box<dyn Fn(bool) + Send + Sync>,
}

impl Away {
    pub fn new(on_change: impl Fn(bool) + Send + Sync + 'static) -> Self {
        Self {
            causes: Mutex::default(),
            on_change: Box::new(on_change),
        }
    }

    #[cfg(windows)]
    pub fn is_on(&self) -> bool {
        let causes = self.causes.lock().unwrap_or_else(PoisonError::into_inner);
        causes.contains(&true)
    }

    /// Returns whether the user is away now.
    pub fn set(&self, cause: Cause, on: bool) -> bool {
        let mut causes = self.causes.lock().unwrap_or_else(PoisonError::into_inner);
        let before = causes.contains(&true);
        causes[cause as usize] = on;
        let now = causes.contains(&true);
        if now != before {
            (self.on_change)(now);
        }
        now
    }
}

#[cfg(target_os = "macos")]
pub use macos::watch;

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::ptr::{NonNull, from_ref, null};

    use objc2_core_foundation::{
        CFDictionary, CFNotificationCenter, CFNotificationSuspensionBehavior, CFString,
    };
    use rune_objc::app_kit::NSWorkspace;
    use rune_objc::foundation::NSNotification;
    use rune_objc::{NSString, RcBlock, autoreleasepool};

    use super::{Away, Cause};

    // Not documented, but the only news of the lock there is.
    const LOCKED: &str = "com.apple.screenIsLocked";
    const UNLOCKED: &str = "com.apple.screenIsUnlocked";

    /// Calls `on_change` when the user leaves and comes back, until the process ends. To be called
    /// on the main thread, whose run loop delivers the news.
    pub fn watch(on_change: impl Fn(bool) + Send + Sync + 'static) {
        let away: &'static Away = Box::leak(Box::new(Away::new(on_change)));
        watch_lock(away);
        autoreleasepool(|| {
            watch_displays(away, "NSWorkspaceScreensDidSleepNotification", true);
            watch_displays(away, "NSWorkspaceScreensDidWakeNotification", false);
        });
    }

    fn watch_lock(away: &'static Away) {
        let Some(center) = CFNotificationCenter::distributed_center() else {
            eprintln!("sysbeat: no telling when the screen is locked");
            return;
        };
        for name in [LOCKED, UNLOCKED] {
            // SAFETY: the callback has the right signature, and the observer it gets back lives as
            // long as the process.
            unsafe {
                center.add_observer(
                    from_ref(away).cast(),
                    Some(on_lock),
                    Some(&CFString::from_static_str(name)),
                    null(),
                    // An app that isn't active would get it late otherwise.
                    CFNotificationSuspensionBehavior::DeliverImmediately,
                );
            }
        }
    }

    unsafe extern "C-unwind" fn on_lock(
        _: *mut CFNotificationCenter,
        observer: *mut c_void,
        name: *const CFString,
        _: *const c_void,
        _: *const CFDictionary,
    ) {
        // SAFETY: `observer` is the `&'static Away` given to `add_observer`, and `name` is null or
        // a string that lives during the call.
        let (away, name) = unsafe { (&*observer.cast::<Away>(), name.as_ref()) };
        if let Some(name) = name {
            away.set(Cause::Locked, name.to_string() == LOCKED);
        }
    }

    fn watch_displays(away: &'static Away, name: &str, off: bool) {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            away.set(Cause::DisplaysOff, off);
        });
        let center = NSWorkspace::shared_workspace().notification_center();
        // SAFETY: the block captures only a `&'static Away`, which is `Sync`. The center keeps the
        // observer, which is never removed.
        unsafe {
            center.add_observer_for_name(Some(&NSString::from_str(name)), None, None, &block)
        };
    }
}

#[cfg(windows)]
pub(crate) use windows::{cause, register};

#[cfg(windows)]
mod windows {
    use std::io;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows_sys::Win32::System::Power::{
        POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    };
    use windows_sys::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    use windows_sys::Win32::System::SystemServices::GUID_SESSION_DISPLAY_STATUS;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_WINDOW_HANDLE, PBT_POWERSETTINGCHANGE, WM_POWERBROADCAST,
        WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };

    use super::Cause;

    /// Has the system send `hwnd` the messages that `cause` reads.
    pub(crate) fn register(hwnd: HWND) -> io::Result<()> {
        // SAFETY: `hwnd` is a window of this thread, and the GUID is static.
        let registered = unsafe {
            WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0
                && RegisterPowerSettingNotification(
                    hwnd,
                    &GUID_SESSION_DISPLAY_STATUS,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                ) != 0
        };
        registered
            .then_some(())
            .ok_or_else(io::Error::last_os_error)
    }

    /// What a message says about the user being away, if anything.
    ///
    /// # Safety
    /// The arguments must be those of a message the system sent.
    pub(crate) unsafe fn cause(message: u32, w: WPARAM, l: LPARAM) -> Option<(Cause, bool)> {
        match (message, w as u32) {
            (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some((Cause::Locked, true)),
            (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => Some((Cause::Locked, false)),
            // The displays' status is the only setting asked for. 0 is off, 1 on and 2 dimmed.
            (WM_POWERBROADCAST, PBT_POWERSETTINGCHANGE) => {
                // SAFETY: with this event `l` points to the setting, whose value is a DWORD in
                // little-endian order, so its first byte tells.
                let status = unsafe { (*(l as *const POWERBROADCAST_SETTING)).Data[0] };
                Some((Cause::DisplaysOff, status == 0))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn it_ends_with_the_last_cause() {
        let (sender, changes) = channel();
        let away = Away::new(move |away| sender.send(away).unwrap());
        assert!(!away.set(Cause::DisplaysOff, false));
        assert!(away.set(Cause::DisplaysOff, true));
        assert!(away.set(Cause::Locked, true));
        assert!(away.set(Cause::DisplaysOff, false));
        assert!(!away.set(Cause::Locked, false));
        assert_eq!(changes.try_iter().collect::<Vec<_>>(), [true, false]);
    }
}

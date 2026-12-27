/// Where the pointer is on the desktop, in pixels of a display with `scale`.
#[cfg(target_os = "macos")]
pub fn pointer(scale: f64) -> Option<(i32, i32)> {
    use std::ptr::{NonNull, null};

    use objc2_core_foundation::{CFRetained, CFType, CGPoint};

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C-unwind" {
        fn CGEventCreate(source: *const CFType) -> Option<NonNull<CFType>>;
        fn CGEventGetLocation(event: *const CFType) -> CGPoint;
    }

    // SAFETY: a null source is allowed. It returns an event to release, or null.
    let event = unsafe { CFRetained::from_raw(CGEventCreate(null())?) };
    // SAFETY: `event` is a live event.
    let at = unsafe { CGEventGetLocation(&*event) };
    Some(
        [at.x, at.y]
            .map(|points| (points * scale).round() as i32)
            .into(),
    )
}

/// Where the pointer is on the desktop, in pixels. Windows counts all displays in the same ones.
#[cfg(windows)]
pub fn pointer(_scale: f64) -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut at = POINT::default();
    // SAFETY: `at` is a valid out pointer.
    let found = unsafe { GetCursorPos(&mut at) } != 0;
    found.then_some((at.x, at.y))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn pointer(_scale: f64) -> Option<(i32, i32)> {
    None
}

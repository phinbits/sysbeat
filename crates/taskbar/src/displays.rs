/// Whether a display is connected that isn't built in.
#[cfg(target_os = "macos")]
pub fn external_display() -> bool {
    /// More than any Mac drives.
    const MOST: usize = 16;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C-unwind" {
        fn CGGetOnlineDisplayList(most: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayIsBuiltin(display: u32) -> u32;
    }

    let mut displays = [0; MOST];
    let mut count = 0;
    // SAFETY: there is room for `MOST` displays, and `count` is a valid out pointer.
    let status = unsafe { CGGetOnlineDisplayList(MOST as u32, displays.as_mut_ptr(), &mut count) };
    let mut connected = displays.iter().take(count as usize);
    // SAFETY: takes any number.
    status == 0 && connected.any(|display| unsafe { CGDisplayIsBuiltin(*display) } == 0)
}

/// Whether a display is in use that isn't built in.
#[cfg(windows)]
pub fn external_display() -> bool {
    use std::ptr::null_mut;

    use windows_sys::Win32::Devices::Display::{
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED, GetDisplayConfigBufferSizes,
        QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    };

    const BUILT_IN: [i32; 4] = [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
    ];
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: both are valid out pointers.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) } != 0 {
        return false;
    }
    let mut path_list = vec![Default::default(); paths as usize];
    let mut mode_list = vec![Default::default(); modes as usize];
    // SAFETY: the lists have the lengths given, and the last pointer must be null with this flag.
    let status = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_list.as_mut_ptr(),
            &mut modes,
            mode_list.as_mut_ptr(),
            null_mut(),
        )
    };
    let mut used = path_list.iter().take(paths as usize);
    status == 0 && used.any(|path| !BUILT_IN.contains(&path.targetInfo.outputTechnology))
}

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::MapWindowPoints;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClientRect, GetWindowRect, IsWindowVisible, MoveWindow,
};
use windows_sys::core::{PCWSTR, w};

/// The primary taskbar. Child rects are in its client coordinates.
#[derive(Clone, Copy)]
pub(crate) struct Taskbar {
    pub hwnd: HWND,
    pub client: RECT,
    /// Tray icons and clock.
    pub notify: RECT,
    /// Task buttons, on Windows 10 only.
    pub buttons: Option<(HWND, RECT)>,
}

impl Taskbar {
    /// `None` while Explorer isn't running, or when the taskbar is docked left or right.
    pub fn find() -> Option<Self> {
        let hwnd = child(null_mut(), w!("Shell_TrayWnd"))?;
        let notify = child(hwnd, w!("TrayNotifyWnd"))?;
        let mut client = RECT::default();
        // SAFETY: `client` is a valid out pointer.
        unsafe { GetClientRect(hwnd, &mut client) };
        if width(&client) <= height(&client) {
            return None;
        }
        let buttons = child(hwnd, w!("ReBarWindow32"))
            // SAFETY: takes any handle.
            .filter(|&bar| unsafe { IsWindowVisible(bar) } != 0)
            .map(|bar| (bar, rect_in(hwnd, bar)));
        Some(Self {
            hwnd,
            client,
            notify: rect_in(hwnd, notify),
            buttons,
        })
    }

    /// Moves the right edge of the task buttons, to make or give back room.
    pub fn resize_buttons(&self, right: i32) {
        if let Some((hwnd, rect)) = self.buttons {
            let width = (right - rect.left).max(0);
            // SAFETY: takes any handle.
            unsafe { MoveWindow(hwnd, rect.left, rect.top, width, height(&rect), 1) };
        }
    }
}

/// Whether an app fills the screen, such as a game, a video or a presentation.
pub fn full_screen_app() -> bool {
    let mut state = 0;
    // SAFETY: `state` is a valid out pointer.
    let status = unsafe { SHQueryUserNotificationState(&mut state) };
    status >= 0
        && matches!(
            state,
            QUNS_BUSY | QUNS_PRESENTATION_MODE | QUNS_RUNNING_D3D_FULL_SCREEN
        )
}

/// Whether the taskbar is light. A missing value means dark, as on older builds.
pub(crate) fn is_light() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` is a DWORD and `size` holds its length.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    status == 0 && value == 1
}

pub(crate) fn width(r: &RECT) -> i32 {
    r.right - r.left
}

pub(crate) fn height(r: &RECT) -> i32 {
    r.bottom - r.top
}

pub(crate) fn child(parent: HWND, class: PCWSTR) -> Option<HWND> {
    // SAFETY: `class` is a static wide string.
    let hwnd = unsafe { FindWindowExW(parent, null_mut(), class, null()) };
    (!hwnd.is_null()).then_some(hwnd)
}

fn rect_in(parent: HWND, hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: RECT is two POINTs in layout, which MapWindowPoints documents as valid input.
    unsafe {
        GetWindowRect(hwnd, &mut r);
        MapWindowPoints(null_mut(), parent, (&raw mut r).cast::<POINT>(), 2);
    }
    r
}

use std::io;
use std::ptr::{null, null_mut};

use sysbeat_core::Image;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

/// Shows `image` in a layered window. Allocates a bitmap per call, which is fine at one frame
/// every few seconds; keep the bitmap if the strip ever animates.
pub(crate) fn present(hwnd: HWND, image: &Image) -> io::Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: image.width as i32,
            biHeight: -(image.height as i32), // top down
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let pixels = premultiplied_bgra(&image.rgba);
    let size = SIZE {
        cx: image.width as i32,
        cy: image.height as i32,
    };
    let origin = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the bitmap holds width × height × 4 bytes, the length of `pixels`, and every
    // handle created here is released before returning.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            let error = io::Error::last_os_error();
            DeleteDC(dc);
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
        let previous = SelectObject(dc, bitmap);
        let shown = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            null(),
            &size,
            dc,
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        );
        let result = if shown == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        result
    }
}

/// Transparent pixels keep alpha 1, so clicks between the glyphs still hit the strip.
fn premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let alpha = p[3].max(1);
            let scale = |c: u8| (u16::from(c) * u16::from(alpha) / 255) as u8;
            [scale(p[2]), scale(p[1]), scale(p[0]), alpha]
        })
        .collect()
}

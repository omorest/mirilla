//! Shows a premultiplied RGBA image with per-pixel transparency in a window, by making it a
//! layered window and updating it with `UpdateLayeredWindow`. Used for the drawing layer and
//! the border.

use windows::Win32::Foundation::{HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

use super::window_fx;

pub struct LayeredSurface {
    hwnd: HWND,
}

impl LayeredSurface {
    /// Main thread only.
    pub fn attach(hwnd: HWND) -> Option<Self> {
        window_fx::make_layered(hwnd);
        Some(Self { hwnd })
    }

    /// Display `rgba` (premultiplied, `width * height * 4` bytes). Main thread only.
    pub fn show(&self, width: u32, height: u32, rgba: &[u8]) {
        let len = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba.len() < len {
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: rows go top to bottom, like `rgba`.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: GDI objects are created, used and released within this block; `bits`
        // points to `len` bytes owned by the bitmap while it exists.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return;
            }
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return;
            };
            let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), len);
            // GDI wants BGRA. Fully transparent pixels of a layered window let clicks
            // through even when it should take them (drawing), so none is fully transparent.
            let (src, _) = rgba[..len].as_chunks::<4>();
            for (d, &[r, g, b, a]) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                *d = [b, g, r, a.max(1)];
            }
            let old = SelectObject(dc, bitmap.into());
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let size = SIZE {
                cx: width as i32,
                cy: height as i32,
            };
            let origin = POINT::default();
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&size),
                Some(dc),
                Some(&origin),
                Default::default(),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
        }
    }
}

use std::ffi::c_void;

use tiny_skia::Pixmap;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::render::rgba_to_bgra;

/// Dynamic Windows 1ms multimedia timer guard: enabled ONLY while the cat is awake & animating at 60 FPS!
pub(super) struct HighResTimer {
    active: bool,
}

impl HighResTimer {
    pub fn new() -> Self {
        Self { active: false }
    }

    pub fn set_active(&mut self, want: bool) {
        if want && !self.active {
            unsafe {
                timeBeginPeriod(1);
            }
            self.active = true;
        } else if !want && self.active {
            unsafe {
                timeEndPeriod(1);
            }
            self.active = false;
        }
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

/// Premultiplied 32-bit BGRA Win32 DIB surface for per-pixel alpha layered windows.
pub(super) struct LayeredSurface {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u8,
    pub width: u32,
    pub height: u32,
}

impl LayeredSurface {
    pub unsafe fn new(width: u32, height: u32) -> Self {
        let mem_dc = CreateCompatibleDC(HDC::default());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            .expect("Failed to create DIBSection");
        assert!(!bits_ptr.is_null(), "CreateDIBSection returned null pixel buffer");
        let old_bitmap = SelectObject(mem_dc, bitmap);

        Self {
            mem_dc,
            bitmap,
            old_bitmap,
            bits: bits_ptr as *mut u8,
            width,
            height,
        }
    }

    pub unsafe fn present(&mut self, hwnd: HWND, pixmap: &Pixmap, dst_x: i32, dst_y: i32) {
        let byte_len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|n| n.checked_mul(4))
            .expect("Surface dimensions overflow");
        assert_eq!(pixmap.data().len(), byte_len, "Pixmap size mismatch");
        let dst = std::slice::from_raw_parts_mut(self.bits, byte_len);
        rgba_to_bgra(pixmap.data(), dst);

        let dst_pt = POINT { x: dst_x, y: dst_y };
        let src_pt = POINT { x: 0, y: 0 };
        let win_size = SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = UpdateLayeredWindow(
            hwnd,
            HDC::default(),
            Some(&dst_pt),
            Some(&win_size),
            self.mem_dc,
            Some(&src_pt),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_bitmap);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

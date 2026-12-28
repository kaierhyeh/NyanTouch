use std::ffi::c_void;

use tiny_skia::Pixmap;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC, TRANSPARENT,
};

#[derive(Clone, Copy)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub(super) enum FontFamily {
    SegoeUi,
    JhengHei,
    YuGothic,
}

/// Renders silky-smooth anti-aliased Windows UI text onto a premultiplied tiny-skia Pixmap
/// using **3x supersampled ClearType luminance downsampling** (27 subpixel samples per pixel!).
/// Eliminates legacy 1x GDI stair-stepping on CJK, Japanese kana (`にゃんタッチ`), and English!
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_text(
    pm: &mut Pixmap,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px_size: i32,
    bold: bool,
    align: Align,
    color: (u8, u8, u8, u8),
    font: FontFamily,
) {
    if w <= 0 || h <= 0 || text.is_empty() {
        return;
    }

    const SS: i32 = 3;
    let sw = w.saturating_mul(SS);
    let sh = h.saturating_mul(SS);
    if sw <= 0 || sh <= 0 {
        return;
    }

    unsafe {
        let dc = CreateCompatibleDC(HDC::default());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sw,
                biHeight: -sh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) else {
            let _ = DeleteDC(dc);
            return;
        };
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(dc);
            return;
        }
        let old_bmp = SelectObject(dc, hbmp);
        let byte_len = (sw as usize) * (sh as usize) * 4;
        std::ptr::write_bytes(bits_ptr as *mut u8, 0, byte_len);

        let face_name: Vec<u16> = match font {
            FontFamily::JhengHei => "Microsoft JhengHei UI\0",
            FontFamily::SegoeUi => "Segoe UI\0",
            FontFamily::YuGothic => "Yu Gothic UI\0",
        }
        .encode_utf16()
        .collect();

        // Medium/Semibold (600) for bold UI headings looks far cleaner than heavy 700 on CJK!
        let weight = if bold { 600 } else { 400 };
        let hfont = CreateFontW(
            -(px_size * SS),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0, // OUT_DEFAULT_PRECIS
            0, // CLIP_DEFAULT_PRECIS
            5, // CLEARTYPE_QUALITY at 3x supersampling -> smooth luminance box filter!
            0,
            PCWSTR(face_name.as_ptr()),
        );
        let old_font = SelectObject(dc, hfont);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: sw,
            bottom: sh,
        };
        let align_flag = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        DrawTextW(
            dc,
            &mut wide,
            &mut rc,
            align_flag | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );

        let mask_bytes = std::slice::from_raw_parts(bits_ptr as *const u8, byte_len);
        let pm_w = pm.width() as i32;
        let pm_h = pm.height() as i32;
        let dst = pm.data_mut();

        let (tr, tg, tb, ta) = (
            color.0 as f32,
            color.1 as f32,
            color.2 as f32,
            color.3 as f32 / 255.0,
        );
        let sw_u = sw as usize;

        for row in 0..h {
            let dy = y + row;
            if dy < 0 || dy >= pm_h {
                continue;
            }
            let sy0 = (row * SS) as usize;
            for col in 0..w {
                let dx = x + col;
                if dx < 0 || dx >= pm_w {
                    continue;
                }
                let sx0 = (col * SS) as usize;

                // 3x3 luminance average across ClearType RGB subpixels (zero color fringe!)
                let mut sum = 0.0_f32;
                for oy in 0..3usize {
                    let row_base = (sy0 + oy) * sw_u + sx0;
                    for ox in 0..3usize {
                        let si = (row_base + ox) * 4;
                        let b = mask_bytes[si] as f32;
                        let g = mask_bytes[si + 1] as f32;
                        let r = mask_bytes[si + 2] as f32;
                        sum += 0.299 * r + 0.587 * g + 0.114 * b;
                    }
                }
                if sum <= 0.5 {
                    continue;
                }

                // Gentle perceptual gamma lift (~0.88) keeps thin CJK strokes crisp & silky on white cards
                let cov = (sum / (9.0 * 255.0)).clamp(0.0, 1.0).powf(0.88);
                let sa = cov * ta;
                let inv = 1.0 - sa;
                let di = ((dy * pm_w + dx) * 4) as usize;
                dst[di] = (tr * sa + dst[di] as f32 * inv).min(255.0) as u8;
                dst[di + 1] = (tg * sa + dst[di + 1] as f32 * inv).min(255.0) as u8;
                dst[di + 2] = (tb * sa + dst[di + 2] as f32 * inv).min(255.0) as u8;
                dst[di + 3] = (255.0 * sa + dst[di + 3] as f32 * inv).min(255.0) as u8;
            }
        }

        SelectObject(dc, old_font);
        let _ = DeleteObject(hfont);
        SelectObject(dc, old_bmp);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(dc);
    }
}

use tiny_skia::Pixmap;

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub(crate) enum FontFamily {
    SegoeUi,
    JhengHei,
    YuGothic,
}

/// Renders silky-smooth anti-aliased Windows UI text onto a premultiplied tiny-skia Pixmap
/// using **3x supersampled ClearType luminance downsampling** (27 subpixel samples per pixel!).
/// Eliminates legacy 1x GDI stair-stepping on CJK, Japanese kana (`にゃんタッチ`), and English!
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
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
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
        SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC,
        TRANSPARENT,
    };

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

/// Native macOS CoreText + CoreGraphics text renderer for crisp Retina CJK, Japanese (`にゃんタッチ`), and Latin UI text.
#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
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
    use std::ffi::c_void;

    if w <= 0 || h <= 0 || text.is_empty() {
        return;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: u8,
        ) -> *const c_void;
        fn CFDictionaryCreate(
            alloc: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFAttributedStringCreate(
            alloc: *const c_void,
            string: *const c_void,
            attributes: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGColorCreate(space: *mut c_void, components: *const f64) -> *mut c_void;
        fn CGColorRelease(color: *mut c_void);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *mut c_void,
            bitmap_info: u32,
        ) -> *mut c_void;
        fn CGContextRelease(ctx: *mut c_void);
        fn CGContextSetAllowsAntialiasing(ctx: *mut c_void, allows: bool);
        fn CGContextSetShouldAntialias(ctx: *mut c_void, should: bool);
        fn CGContextSetAllowsFontSmoothing(ctx: *mut c_void, allows: bool);
        fn CGContextSetShouldSmoothFonts(ctx: *mut c_void, should: bool);
        fn CGContextSetTextPosition(ctx: *mut c_void, x: f64, y: f64);
    }

    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        static kCTFontAttributeName: *const c_void;
        static kCTForegroundColorAttributeName: *const c_void;
        fn CTFontCreateWithName(
            name: *const c_void,
            size: f64,
            matrix: *const c_void,
        ) -> *const c_void;
        fn CTLineCreateWithAttributedString(attr_str: *const c_void) -> *const c_void;
        fn CTLineGetTypographicBounds(
            line: *const c_void,
            ascent: *mut f64,
            descent: *mut f64,
            leading: *mut f64,
        ) -> f64;
        fn CTLineDraw(line: *const c_void, ctx: *mut c_void);
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12) -> RGBA8 premultiplied
    const RGBA8_PREMUL: u32 = 1 | (4 << 12);

    let bw = w as usize;
    let bh = h as usize;
    let mut buf = vec![0u8; bw * bh * 4];

    unsafe {
        let space = CGColorSpaceCreateDeviceRGB();
        if space.is_null() {
            return;
        }
        let ctx = CGBitmapContextCreate(
            buf.as_mut_ptr() as *mut c_void,
            bw,
            bh,
            8,
            bw * 4,
            space,
            RGBA8_PREMUL,
        );
        if ctx.is_null() {
            CGColorSpaceRelease(space);
            return;
        }
        CGContextSetAllowsAntialiasing(ctx, true);
        CGContextSetShouldAntialias(ctx, true);
        CGContextSetAllowsFontSmoothing(ctx, true);
        CGContextSetShouldSmoothFonts(ctx, true);

        let font_name = match (font, bold) {
            (FontFamily::JhengHei, true) => "PingFangTC-Semibold",
            (FontFamily::JhengHei, false) => "PingFangTC-Regular",
            (FontFamily::YuGothic, true) => "HiraginoSans-W6",
            (FontFamily::YuGothic, false) => "HiraginoSans-W3",
            (FontFamily::SegoeUi, true) => "HelveticaNeue-Medium",
            (FontFamily::SegoeUi, false) => "HelveticaNeue",
        };
        let cf_font_name = CFStringCreateWithBytes(
            std::ptr::null(),
            font_name.as_ptr(),
            font_name.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        );
        // CoreText point size runs slightly taller than GDI negative height; 0.84x matches exact visual size!
        let ct_font = CTFontCreateWithName(
            cf_font_name,
            (px_size as f64 * 0.84).max(8.0),
            std::ptr::null(),
        );
        if !cf_font_name.is_null() {
            CFRelease(cf_font_name);
        }

        let comps: [f64; 4] = [
            color.0 as f64 / 255.0,
            color.1 as f64 / 255.0,
            color.2 as f64 / 255.0,
            color.3 as f64 / 255.0,
        ];
        let cg_color = CGColorCreate(space, comps.as_ptr());

        let keys = [kCTFontAttributeName, kCTForegroundColorAttributeName];
        let vals = [ct_font, cg_color as *const c_void];
        let attrs = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            vals.as_ptr(),
            2,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        let cf_text = CFStringCreateWithBytes(
            std::ptr::null(),
            text.as_ptr(),
            text.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        );
        let attr_str = CFAttributedStringCreate(std::ptr::null(), cf_text, attrs);
        let line = CTLineCreateWithAttributedString(attr_str);

        if !line.is_null() {
            let mut ascent = 0.0_f64;
            let mut descent = 0.0_f64;
            let mut leading = 0.0_f64;
            let line_w = CTLineGetTypographicBounds(line, &mut ascent, &mut descent, &mut leading);
            let tx = match align {
                Align::Left => 0.0,
                Align::Center => ((w as f64) - line_w) * 0.5,
                Align::Right => (w as f64) - line_w,
            };
            let ty = ((h as f64) - (ascent + descent)) * 0.5 + descent;
            CGContextSetTextPosition(ctx, tx, ty);
            CTLineDraw(line, ctx);
            CFRelease(line);
        }

        if !attr_str.is_null() {
            CFRelease(attr_str);
        }
        if !cf_text.is_null() {
            CFRelease(cf_text);
        }
        if !attrs.is_null() {
            CFRelease(attrs);
        }
        if !cg_color.is_null() {
            CGColorRelease(cg_color);
        }
        if !ct_font.is_null() {
            CFRelease(ct_font);
        }
        CGContextRelease(ctx);
        CGColorSpaceRelease(space);
    }

    // Premultiplied RGBA8 alpha-composite onto destination tiny-skia Pixmap
    let pm_w = pm.width() as i32;
    let pm_h = pm.height() as i32;
    let dst = pm.data_mut();
    for row in 0..h {
        let dy = y + row;
        if dy < 0 || dy >= pm_h {
            continue;
        }
        for col in 0..w {
            let dx = x + col;
            if dx < 0 || dx >= pm_w {
                continue;
            }
            let si = ((row as usize) * bw + (col as usize)) * 4;
            let sa_u8 = buf[si + 3];
            if sa_u8 == 0 {
                continue;
            }
            let sa = sa_u8 as f32 / 255.0;
            let inv = 1.0 - sa;
            let di = ((dy * pm_w + dx) * 4) as usize;
            dst[di] = (buf[si] as f32 + dst[di] as f32 * inv).min(255.0) as u8;
            dst[di + 1] = (buf[si + 1] as f32 + dst[di + 1] as f32 * inv).min(255.0) as u8;
            dst[di + 2] = (buf[si + 2] as f32 + dst[di + 2] as f32 * inv).min(255.0) as u8;
            dst[di + 3] = (sa_u8 as f32 + dst[di + 3] as f32 * inv).min(255.0) as u8;
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(
    _pm: &mut Pixmap,
    _text: &str,
    _x: i32,
    _y: i32,
    _w: i32,
    _h: i32,
    _px_size: i32,
    _bold: bool,
    _align: Align,
    _color: (u8, u8, u8, u8),
    _font: FontFamily,
) {
}

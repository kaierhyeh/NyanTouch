use std::ffi::c_void;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    DT_CENTER, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC, TRANSPARENT,
};

use crate::cat::{Coat, SCALE_LARGE};

pub const PANEL_W: u32 = 304;
pub const PANEL_H: u32 = 412;

pub const SCALE_MIN: f32 = 0.60;
pub const SCALE_MAX: f32 = 1.70;

const CARD_X: f32 = 12.0;
const CARD_Y: f32 = 10.0;
const CARD_W: f32 = 280.0;
const CARD_H: f32 = 388.0;
const CARD_R: f32 = 16.0;

const SLIDER_X0: f32 = CARD_X + 22.0;
const SLIDER_X1: f32 = CARD_X + CARD_W - 22.0;
const SLIDER_Y: f32 = CARD_Y + 158.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhTw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelTarget {
    None,
    LangBtn,
    Coat(Coat),
    SizeReset,
    SizeSlider,
    ToggleDot,
    ToggleLoad,
    ToggleBones,
    PauseBtn,
    ExitBtn,
}

#[derive(Clone, Copy, Debug)]
pub struct PanelState {
    pub lang: Lang,
    pub coat: Coat,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub manual_load: bool,
    pub show_bones: bool,
    pub hover: PanelTarget,
    pub dragging_slider: bool,
}

pub const ALL_COATS: [Coat; 5] = [
    Coat::Black,
    Coat::Orange,
    Coat::White,
    Coat::Calico,
    Coat::MaineCoon,
];

fn coat_center(idx: usize) -> (f32, f32) {
    let spacing = (CARD_W - 68.0) / 4.0;
    (CARD_X + 34.0 + spacing * idx as f32, CARD_Y + 96.0)
}

fn rect_contains(rx: f32, ry: f32, rw: f32, rh: f32, x: f32, y: f32) -> bool {
    x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
}

pub fn slider_scale_from_x(x: f32) -> f32 {
    let t = ((x - SLIDER_X0) / (SLIDER_X1 - SLIDER_X0)).clamp(0.0, 1.0);
    SCALE_MIN + t * (SCALE_MAX - SCALE_MIN)
}

pub fn hit_test(x: f32, y: f32) -> PanelTarget {
    // Language pill in header
    if rect_contains(CARD_X + CARD_W - 86.0, CARD_Y + 14.0, 70.0, 26.0, x, y) {
        return PanelTarget::LangBtn;
    }

    // 5 circular coat preview swatches
    for (idx, &coat) in ALL_COATS.iter().enumerate() {
        let (cx, cy) = coat_center(idx);
        if (x - cx).hypot(y - cy) <= 22.0 {
            return PanelTarget::Coat(coat);
        }
    }

    // Size % reset pill (clicks back to default Large 128%)
    if rect_contains(CARD_X + CARD_W - 76.0, CARD_Y + 126.0, 60.0, 22.0, x, y) {
        return PanelTarget::SizeReset;
    }

    // Continuous size slider track hit zone
    if rect_contains(SLIDER_X0 - 12.0, SLIDER_Y - 16.0, (SLIDER_X1 - SLIDER_X0) + 24.0, 32.0, x, y) {
        return PanelTarget::SizeSlider;
    }

    // 3 Toggle rows
    if rect_contains(CARD_X + 12.0, CARD_Y + 190.0, CARD_W - 24.0, 40.0, x, y) {
        return PanelTarget::ToggleDot;
    }
    if rect_contains(CARD_X + 12.0, CARD_Y + 234.0, CARD_W - 24.0, 40.0, x, y) {
        return PanelTarget::ToggleLoad;
    }
    if rect_contains(CARD_X + 12.0, CARD_Y + 278.0, CARD_W - 24.0, 40.0, x, y) {
        return PanelTarget::ToggleBones;
    }

    // Footer buttons: Pause/Resume & Exit
    let btn_y = CARD_Y + 332.0;
    let btn_w = (CARD_W - 42.0) * 0.5;
    if rect_contains(CARD_X + 16.0, btn_y, btn_w, 38.0, x, y) {
        return PanelTarget::PauseBtn;
    }
    if rect_contains(CARD_X + 26.0 + btn_w, btn_y, btn_w, 38.0, x, y) {
        return PanelTarget::ExitBtn;
    }

    PanelTarget::None
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = r * 0.5522848;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_rrect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Color) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color, mask: Option<&Mask>) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), mask);
    }
}

fn stroke_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn stroke_line(
    pm: &mut Pixmap,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    color: Color,
    mask: Option<&Mask>,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), mask);
    }
}

/// Draws a cute mini cat-head swatch icon inside each circular coat button!
fn draw_coat_swatch(pm: &mut Pixmap, cx: f32, cy: f32, coat: Coat, selected: bool, hovered: bool) {
    let r = 18.0_f32;

    // Soft hover halo & warm gold active selection ring
    if selected {
        fill_circle(pm, cx, cy, r + 4.0, Color::from_rgba8(236, 168, 42, 46), None);
        stroke_circle(pm, cx, cy, r + 2.6, 2.4, Color::from_rgba8(232, 158, 32, 255));
    } else if hovered {
        fill_circle(pm, cx, cy, r + 3.0, Color::from_rgba8(140, 150, 170, 38), None);
    }

    // Subtle backing circle
    let bg = match coat {
        Coat::Black => Color::from_rgba8(242, 244, 248, 255),
        Coat::Orange => Color::from_rgba8(255, 245, 232, 255),
        Coat::White => Color::from_rgba8(236, 240, 247, 255),
        Coat::Calico => Color::from_rgba8(248, 243, 236, 255),
        Coat::MaineCoon => Color::from_rgba8(236, 240, 245, 255),
    };
    fill_circle(pm, cx, cy, r, bg, None);
    stroke_circle(pm, cx, cy, r, 1.0, Color::from_rgba8(214, 218, 226, 255));

    let (fur, border, eye_fill, eye_ring, is_ring) = match coat {
        Coat::Black => (
            Color::from_rgba8(14, 14, 18, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(14, 14, 18, 255),
            Color::from_rgba8(242, 192, 54, 255),
            true,
        ),
        Coat::Orange => (
            Color::from_rgba8(238, 142, 53, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(255, 255, 255, 255),
            Color::from_rgba8(22, 20, 20, 255),
            false,
        ),
        Coat::White => (
            Color::from_rgba8(250, 250, 252, 255),
            Color::from_rgba8(48, 50, 58, 255),
            Color::from_rgba8(92, 178, 240, 255),
            Color::from_rgba8(20, 24, 32, 255),
            false,
        ),
        Coat::Calico => (
            Color::from_rgba8(248, 244, 236, 255),
            Color::from_rgba8(48, 48, 54, 255),
            Color::from_rgba8(236, 184, 58, 255),
            Color::from_rgba8(20, 20, 22, 255),
            false,
        ),
        Coat::MaineCoon => (
            Color::from_rgba8(158, 163, 171, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(176, 192, 110, 255),
            Color::from_rgba8(32, 34, 38, 255),
            false,
        ),
    };

    let ear_top = if coat == Coat::MaineCoon { cy - 13.5 } else { cy - 11.2 };
    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.4, cy - 4.0);
            pb.line_to(cx + side * 8.6, ear_top - pad * 0.4);
            pb.line_to(cx + side * 9.5, cy + 1.5);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(col);
                paint.anti_alias = true;
                if pad > 0.0 {
                    let st = Stroke {
                        width: pad * 2.0,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
                }
                pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    };

    // Mini sticker outline + head silhouette
    draw_ears(pm, 1.35, border);
    fill_circle(pm, cx, cy + 2.4, 10.6, border, None);

    draw_ears(pm, 0.0, fur);
    fill_circle(pm, cx, cy + 2.4, 9.3, fur, None);

    // Coat-specific mini markings clipped inside head circle
    if let Some(head_path) = PathBuilder::from_circle(cx, cy + 2.4, 9.3) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&head_path, FillRule::Winding, true, Transform::identity());
            match coat {
                Coat::Orange => {
                    let st = Color::from_rgba8(186, 90, 24, 255);
                    for dx in [-2.6_f32, 0.0, 2.6] {
                        stroke_line(pm, cx + dx, cy - 6.8, cx + dx * 0.7, cy - 2.4, 1.3, st, Some(&mask));
                    }
                }
                Coat::Calico => {
                    fill_circle(pm, cx - 5.4, cy - 3.0, 5.2, Color::from_rgba8(32, 30, 34, 255), Some(&mask));
                    fill_circle(pm, cx + 5.6, cy - 2.5, 4.8, Color::from_rgba8(234, 134, 48, 255), Some(&mask));
                }
                Coat::MaineCoon => {
                    let st = Color::from_rgba8(68, 72, 82, 255);
                    let fluff = Color::from_rgba8(238, 240, 244, 255);
                    fill_circle(pm, cx, cy + 9.2, 6.2, fluff, Some(&mask));
                    for dx in [-2.6_f32, 0.0, 2.6] {
                        stroke_line(pm, cx + dx, cy - 6.8, cx + dx * 0.7, cy - 2.4, 1.3, st, Some(&mask));
                    }
                    // Dark lynx tips
                    for side in [-1.0_f32, 1.0] {
                        stroke_line(pm, cx + side * 7.8, ear_top + 2.4, cx + side * 8.6, ear_top, 1.8, st, None);
                    }
                }
                _ => {}
            }
        }
    }

    // Mini cute eyes
    for side in [-1.0_f32, 1.0] {
        let ex = cx + side * 3.6;
        let ey = cy + 2.6;
        if is_ring {
            fill_circle(pm, ex, ey, 2.1, eye_fill, None);
            stroke_circle(pm, ex, ey, 2.1, 1.15, eye_ring);
        } else {
            fill_circle(pm, ex, ey, 2.1, eye_fill, None);
            fill_circle(pm, ex, ey, 1.15, eye_ring, None);
            if coat == Coat::MaineCoon {
                stroke_circle(pm, ex, ey, 2.1, 0.75, eye_ring);
            }
        }
    }
}

fn draw_toggle_switch(pm: &mut Pixmap, x: f32, y: f32, on: bool, hovered: bool) {
    let w = 38.0;
    let h = 21.0;
    let track = if on {
        if hovered {
            Color::from_rgba8(224, 148, 26, 255)
        } else {
            Color::from_rgba8(236, 162, 36, 255)
        }
    } else if hovered {
        Color::from_rgba8(192, 198, 208, 255)
    } else {
        Color::from_rgba8(208, 213, 222, 255)
    };
    fill_rrect(pm, x, y, w, h, h * 0.5, track);
    let kx = if on { x + w - 10.5 } else { x + 10.5 };
    let ky = y + h * 0.5;
    fill_circle(pm, kx, ky + 0.8, 8.2, Color::from_rgba8(0, 0, 0, 28), None);
    fill_circle(pm, kx, ky, 7.8, Color::WHITE, None);
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

/// Renders crisp anti-aliased Windows ClearType/UI text onto a premultiplied tiny-skia Pixmap
/// via an offscreen grayscale mask DIB (zero font crates, crisp Traditional Chinese + English!).
fn draw_text(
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
    lang: Lang,
) {
    if w <= 0 || h <= 0 || text.is_empty() {
        return;
    }
    unsafe {
        let dc = CreateCompatibleDC(HDC::default());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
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
        let byte_len = (w as usize) * (h as usize) * 4;
        std::ptr::write_bytes(bits_ptr as *mut u8, 0, byte_len);

        let face_name: Vec<u16> = match lang {
            Lang::ZhTw => "Microsoft JhengHei UI\0",
            Lang::En => "Segoe UI\0",
        }
        .encode_utf16()
        .collect();

        let weight = if bold { 700 } else { 400 };
        let hfont = CreateFontW(
            -px_size,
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
            4, // ANTIALIASED_QUALITY (clean grayscale coverage, zero RGB fringing on layered windows!)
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
            right: w,
            bottom: h,
        };
        let align_flag = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        DrawTextW(dc, &mut wide, &mut rc, align_flag | DT_SINGLELINE | DT_VCENTER);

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
                let si = ((row * w + col) * 4) as usize;
                let cov = mask_bytes[si + 1]; // green channel of grayscale anti-aliased text
                if cov == 0 {
                    continue;
                }
                let sa = (cov as f32 / 255.0) * ta;
                let inv = 1.0 - sa;
                let di = ((dy * pm_w + dx) * 4) as usize;
                // tiny-skia stores premultiplied RGBA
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

fn coat_label(coat: Coat, lang: Lang) -> &'static str {
    match (coat, lang) {
        (Coat::Black, Lang::ZhTw) => "黑貓",
        (Coat::Orange, Lang::ZhTw) => "橘貓",
        (Coat::White, Lang::ZhTw) => "白貓",
        (Coat::Calico, Lang::ZhTw) => "三花貓",
        (Coat::MaineCoon, Lang::ZhTw) => "銀虎斑緬因貓",
        (Coat::Black, Lang::En) => "Black",
        (Coat::Orange, Lang::En) => "Orange Tabby",
        (Coat::White, Lang::En) => "White",
        (Coat::Calico, Lang::En) => "Calico",
        (Coat::MaineCoon, Lang::En) => "Maine Coon",
    }
}

pub fn render_panel(pm: &mut Pixmap, state: &PanelState) {
    pm.fill(Color::TRANSPARENT);

    // 1. Soft multi-layered modern flyout drop shadow
    for i in 0..8 {
        let t = i as f32 / 7.0;
        let pad = 1.5 + t * 8.5;
        let alpha = ((1.0 - t) * 18.0 + 3.0) as u8;
        fill_rrect(
            pm,
            CARD_X - pad * 0.5,
            CARD_Y + 2.0 - pad * 0.25,
            CARD_W + pad,
            CARD_H + pad,
            CARD_R + pad * 0.4,
            Color::from_rgba8(16, 20, 32, alpha),
        );
    }

    // 2. Main frosted white rounded card + subtle crisp border
    fill_rrect(pm, CARD_X, CARD_Y, CARD_W, CARD_H, CARD_R, Color::from_rgba8(251, 252, 254, 248));
    stroke_rrect(pm, CARD_X + 0.5, CARD_Y + 0.5, CARD_W - 1.0, CARD_H - 1.0, CARD_R, 1.0, Color::from_rgba8(218, 223, 232, 255));

    let ink_title = (24, 28, 36, 255);
    let ink_sub = (116, 124, 138, 255);
    let ink_body = (42, 46, 56, 255);

    // 3. Header: Title + Language toggle pill
    draw_text(pm, "Neko", CARD_X as i32 + 18, CARD_Y as i32 + 11, 72, 28, 19, true, Align::Left, ink_title, Lang::En);
    let sub = match state.lang {
        Lang::ZhTw => "桌面貓咪",
        Lang::En => "Desktop Cat",
    };
    draw_text(pm, sub, CARD_X as i32 + 76, CARD_Y as i32 + 15, 110, 22, 12, false, Align::Left, ink_sub, state.lang);

    let lang_bg = if state.hover == PanelTarget::LangBtn {
        Color::from_rgba8(232, 236, 244, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, CARD_X + CARD_W - 86.0, CARD_Y + 14.0, 70.0, 26.0, 13.0, lang_bg);
    stroke_rrect(pm, CARD_X + CARD_W - 86.0, CARD_Y + 14.0, 70.0, 26.0, 13.0, 1.0, Color::from_rgba8(220, 224, 234, 255));
    let lang_btn_txt = match state.lang {
        Lang::ZhTw => "EN",
        Lang::En => "繁中",
    };
    draw_text(
        pm,
        lang_btn_txt,
        (CARD_X + CARD_W - 86.0) as i32,
        CARD_Y as i32 + 14,
        70,
        26,
        12,
        true,
        Align::Center,
        (68, 76, 92, 255),
        Lang::ZhTw,
    );

    // Subtle divider
    stroke_line(pm, CARD_X + 16.0, CARD_Y + 48.0, CARD_X + CARD_W - 16.0, CARD_Y + 48.0, 1.0, Color::from_rgba8(234, 237, 243, 255), None);

    // 4. Section 1: 5 Coat Swatches
    let coat_hdr = match state.lang {
        Lang::ZhTw => "毛色",
        Lang::En => "Coat",
    };
    draw_text(pm, coat_hdr, CARD_X as i32 + 18, CARD_Y as i32 + 54, 80, 20, 12, true, Align::Left, ink_sub, state.lang);
    draw_text(
        pm,
        coat_label(state.coat, state.lang),
        CARD_X as i32 + 95,
        CARD_Y as i32 + 54,
        (CARD_W as i32) - 113,
        20,
        12,
        true,
        Align::Right,
        (196, 126, 18, 255),
        state.lang,
    );

    for (idx, &coat) in ALL_COATS.iter().enumerate() {
        let (cx, cy) = coat_center(idx);
        draw_coat_swatch(
            pm,
            cx,
            cy,
            coat,
            state.coat == coat,
            state.hover == PanelTarget::Coat(coat),
        );
    }

    // 5. Section 2: Continuous Size Slider (60% - 170%)
    let size_hdr = match state.lang {
        Lang::ZhTw => "大小",
        Lang::En => "Size",
    };
    draw_text(pm, size_hdr, CARD_X as i32 + 18, CARD_Y as i32 + 127, 80, 20, 12, true, Align::Left, ink_sub, state.lang);

    let pct = (state.scale * 100.0).round() as i32;
    let is_default = (state.scale - SCALE_LARGE).abs() < 0.025;
    let pct_str = format!("{pct}%");
    let reset_bg = if state.hover == PanelTarget::SizeReset {
        Color::from_rgba8(252, 240, 214, 255)
    } else {
        Color::from_rgba8(242, 244, 248, 255)
    };
    fill_rrect(pm, CARD_X + CARD_W - 72.0, CARD_Y + 127.0, 56.0, 20.0, 10.0, reset_bg);
    draw_text(
        pm,
        &pct_str,
        (CARD_X + CARD_W - 72.0) as i32,
        CARD_Y as i32 + 127,
        56,
        20,
        12,
        true,
        Align::Center,
        if is_default { (90, 98, 114, 255) } else { (196, 126, 18, 255) },
        Lang::En,
    );

    let t = ((state.scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0);
    let knob_x = SLIDER_X0 + t * (SLIDER_X1 - SLIDER_X0);

    // Track background & warm gold filled portion
    stroke_line(pm, SLIDER_X0, SLIDER_Y, SLIDER_X1, SLIDER_Y, 6.0, Color::from_rgba8(226, 230, 238, 255), None);
    stroke_line(pm, SLIDER_X0, SLIDER_Y, knob_x, SLIDER_Y, 6.0, Color::from_rgba8(236, 162, 36, 255), None);

    // Subtle default-size tick mark (128%)
    let def_t = (SCALE_LARGE - SCALE_MIN) / (SCALE_MAX - SCALE_MIN);
    let def_x = SLIDER_X0 + def_t * (SLIDER_X1 - SLIDER_X0);
    fill_circle(pm, def_x, SLIDER_Y + 10.5, 1.8, Color::from_rgba8(190, 196, 208, 255), None);

    // Draggable slider thumb with crisp shadow & gold ring
    let thumb_r = if state.dragging_slider || state.hover == PanelTarget::SizeSlider {
        9.2
    } else {
        8.4
    };
    fill_circle(pm, knob_x, SLIDER_Y + 1.4, thumb_r + 1.0, Color::from_rgba8(0, 0, 0, 34), None);
    fill_circle(pm, knob_x, SLIDER_Y, thumb_r, Color::WHITE, None);
    stroke_circle(pm, knob_x, SLIDER_Y, thumb_r, 2.0, Color::from_rgba8(232, 158, 32, 255));

    // Subtle divider before toggles
    stroke_line(pm, CARD_X + 16.0, CARD_Y + 184.0, CARD_X + CARD_W - 16.0, CARD_Y + 184.0, 1.0, Color::from_rgba8(234, 237, 243, 255), None);

    // 6. Section 3: 3 Clean Toggle Rows
    let rows = [
        (
            PanelTarget::ToggleDot,
            CARD_Y + 190.0,
            state.show_dot,
            match state.lang {
                Lang::ZhTw => "游標貼紙定位點",
                Lang::En => "Sticker Cursor Dot",
            },
        ),
        (
            PanelTarget::ToggleLoad,
            CARD_Y + 234.0,
            state.manual_load,
            match state.lang {
                Lang::ZhTw => "常駐載入動畫",
                Lang::En => "Preview Loading",
            },
        ),
        (
            PanelTarget::ToggleBones,
            CARD_Y + 278.0,
            state.show_bones,
            match state.lang {
                Lang::ZhTw => "顯示骨架 (Show bones)",
                Lang::En => "Show Bones",
            },
        ),
    ];

    for (target, ry, val, label) in rows {
        let hovered = state.hover == target;
        if hovered {
            fill_rrect(pm, CARD_X + 10.0, ry, CARD_W - 20.0, 40.0, 10.0, Color::from_rgba8(242, 244, 249, 255));
        }
        draw_text(pm, label, CARD_X as i32 + 18, ry as i32, 195, 40, 13, false, Align::Left, ink_body, state.lang);
        draw_toggle_switch(pm, CARD_X + CARD_W - 56.0, ry + 9.5, val, hovered);
    }

    // 7. Footer: Pause / Resume & Exit Buttons
    let btn_y = CARD_Y + 332.0;
    let btn_w = (CARD_W - 42.0) * 0.5;
    let btn_h = 38.0;

    let pause_bg = if state.paused {
        if state.hover == PanelTarget::PauseBtn {
            Color::from_rgba8(224, 150, 26, 255)
        } else {
            Color::from_rgba8(236, 162, 36, 255)
        }
    } else if state.hover == PanelTarget::PauseBtn {
        Color::from_rgba8(232, 236, 244, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, CARD_X + 16.0, btn_y, btn_w, btn_h, 11.0, pause_bg);
    let pause_txt = match (state.paused, state.lang) {
        (false, Lang::ZhTw) => "暫停貓咪",
        (true, Lang::ZhTw) => "繼續顯示",
        (false, Lang::En) => "Pause Cat",
        (true, Lang::En) => "Resume Cat",
    };
    let pause_fg = if state.paused { (255, 255, 255, 255) } else { (42, 46, 56, 255) };
    draw_text(pm, pause_txt, (CARD_X + 16.0) as i32, btn_y as i32, btn_w as i32, btn_h as i32, 13, true, Align::Center, pause_fg, state.lang);

    let exit_x = CARD_X + 26.0 + btn_w;
    let exit_bg = if state.hover == PanelTarget::ExitBtn {
        Color::from_rgba8(249, 220, 220, 255)
    } else {
        Color::from_rgba8(252, 234, 234, 255)
    };
    fill_rrect(pm, exit_x, btn_y, btn_w, btn_h, 11.0, exit_bg);
    let exit_txt = match state.lang {
        Lang::ZhTw => "結束程式",
        Lang::En => "Exit",
    };
    draw_text(pm, exit_txt, exit_x as i32, btn_y as i32, btn_w as i32, btn_h as i32, 13, true, Align::Center, (196, 56, 56, 255), state.lang);
}

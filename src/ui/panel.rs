use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::species::cat::{Coat, SCALE_LARGE};

use super::text::{draw_text, Align, FontFamily};

/// Base logical dimensions (at 96 DPI / 100% scaling).
/// Multiplied automatically by `dpi_scale` on 125% / 150% / 200% displays!
pub const PANEL_W: u32 = 340;
pub const PANEL_H: u32 = 464;

pub const SCALE_MIN: f32 = 0.60;
pub const SCALE_MAX: f32 = 1.70;

const CARD_X: f32 = 12.0;
const CARD_Y: f32 = 10.0;
const CARD_W: f32 = 316.0;
const CARD_H: f32 = 440.0;
const CARD_R: f32 = 18.0;

const SLIDER_X0: f32 = CARD_X + 24.0;
const SLIDER_X1: f32 = CARD_X + CARD_W - 24.0;
const SLIDER_Y: f32 = CARD_Y + 186.0;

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

pub const ALL_COATS: [Coat; 6] = [
    Coat::Black,
    Coat::Orange,
    Coat::White,
    Coat::Calico,
    Coat::MaineCoon,
    Coat::MaineCoonRed,
];

fn coat_center(idx: usize) -> (f32, f32) {
    let spacing = (CARD_W - 72.0) / 5.0;
    (CARD_X + 36.0 + spacing * idx as f32, CARD_Y + 114.0)
}

fn rect_contains(rx: f32, ry: f32, rw: f32, rh: f32, x: f32, y: f32) -> bool {
    x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
}

pub fn slider_scale_from_x(logical_x: f32) -> f32 {
    let t = ((logical_x - SLIDER_X0) / (SLIDER_X1 - SLIDER_X0)).clamp(0.0, 1.0);
    SCALE_MIN + t * (SCALE_MAX - SCALE_MIN)
}

pub fn hit_test(logical_x: f32, logical_y: f32) -> PanelTarget {
    let (x, y) = (logical_x, logical_y);

    // Language toggle pill in header
    if rect_contains(CARD_X + CARD_W - 92.0, CARD_Y + 16.0, 74.0, 30.0, x, y) {
        return PanelTarget::LangBtn;
    }

    // 6 circular coat preview swatches
    for (idx, &coat) in ALL_COATS.iter().enumerate() {
        let (cx, cy) = coat_center(idx);
        if (x - cx).hypot(y - cy) <= 22.0 {
            return PanelTarget::Coat(coat);
        }
    }

    // Size % reset pill (clicks back to default Large 128%)
    if rect_contains(CARD_X + CARD_W - 84.0, CARD_Y + 148.0, 66.0, 26.0, x, y) {
        return PanelTarget::SizeReset;
    }

    // Continuous size slider track hit zone
    if rect_contains(SLIDER_X0 - 14.0, SLIDER_Y - 18.0, (SLIDER_X1 - SLIDER_X0) + 28.0, 36.0, x, y) {
        return PanelTarget::SizeSlider;
    }

    // 3 spacious toggle rows
    if rect_contains(CARD_X + 12.0, CARD_Y + 220.0, CARD_W - 24.0, 44.0, x, y) {
        return PanelTarget::ToggleDot;
    }
    if rect_contains(CARD_X + 12.0, CARD_Y + 268.0, CARD_W - 24.0, 44.0, x, y) {
        return PanelTarget::ToggleLoad;
    }
    if rect_contains(CARD_X + 12.0, CARD_Y + 316.0, CARD_W - 24.0, 44.0, x, y) {
        return PanelTarget::ToggleBones;
    }

    // Footer buttons: Pause/Resume & Exit
    let btn_y = CARD_Y + 376.0;
    let btn_w = (CARD_W - 44.0) * 0.5;
    if rect_contains(CARD_X + 16.0, btn_y, btn_w, 44.0, x, y) {
        return PanelTarget::PauseBtn;
    }
    if rect_contains(CARD_X + 28.0 + btn_w, btn_y, btn_w, 44.0, x, y) {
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

/// Draws a cute mini cat-head swatch icon inside each circular coat button (DPI-scaled!).
fn draw_coat_swatch(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    coat: Coat,
    selected: bool,
    hovered: bool,
    d: f32,
) {
    let r = 18.5 * d;

    if selected {
        fill_circle(pm, cx, cy, r + 4.0 * d, Color::from_rgba8(236, 168, 42, 48), None);
        stroke_circle(pm, cx, cy, r + 2.5 * d, 2.4 * d, Color::from_rgba8(232, 158, 32, 255));
    } else if hovered {
        fill_circle(pm, cx, cy, r + 3.0 * d, Color::from_rgba8(140, 150, 170, 38), None);
    }

    let bg = match coat {
        Coat::Black => Color::from_rgba8(242, 244, 248, 255),
        Coat::Orange => Color::from_rgba8(255, 245, 232, 255),
        Coat::White => Color::from_rgba8(236, 240, 247, 255),
        Coat::Calico => Color::from_rgba8(248, 243, 236, 255),
        Coat::MaineCoon => Color::from_rgba8(236, 240, 245, 255),
        Coat::MaineCoonRed => Color::from_rgba8(253, 241, 230, 255),
    };
    fill_circle(pm, cx, cy, r, bg, None);
    stroke_circle(pm, cx, cy, r, 1.0 * d, Color::from_rgba8(214, 218, 226, 255));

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
            Color::from_rgba8(126, 132, 142, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(170, 198, 92, 255),
            Color::from_rgba8(24, 26, 32, 255),
            false,
        ),
        Coat::MaineCoonRed => (
            Color::from_rgba8(208, 114, 58, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(240, 178, 56, 255),
            Color::from_rgba8(38, 22, 16, 255),
            false,
        ),
    };

    let s = d * 1.10;
    let ear_top = if coat.is_maine_coon() { cy - 12.6 * s } else { cy - 10.4 * s };
    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.2 * s, cy - 3.6 * s);
            pb.line_to(cx + side * 8.0 * s, ear_top - pad * 0.4);
            pb.line_to(cx + side * 8.8 * s, cy + 1.4 * s);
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

    draw_ears(pm, 1.25 * s, border);
    fill_circle(pm, cx, cy + 2.2 * s, 9.8 * s, border, None);

    draw_ears(pm, 0.0, fur);
    fill_circle(pm, cx, cy + 2.2 * s, 8.6 * s, fur, None);

    if let Some(head_path) = PathBuilder::from_circle(cx, cy + 2.2 * s, 8.6 * s) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&head_path, FillRule::Winding, true, Transform::identity());
            match coat {
                Coat::Orange => {
                    let st = Color::from_rgba8(186, 90, 24, 255);
                    for dx in [-2.4_f32, 0.0, 2.4] {
                        stroke_line(pm, cx + dx * s, cy - 6.2 * s, cx + dx * 0.7 * s, cy - 2.2 * s, 1.2 * s, st, Some(&mask));
                    }
                }
                Coat::Calico => {
                    fill_circle(pm, cx - 5.0 * s, cy - 2.8 * s, 4.8 * s, Color::from_rgba8(32, 30, 34, 255), Some(&mask));
                    fill_circle(pm, cx + 5.2 * s, cy - 2.4 * s, 4.4 * s, Color::from_rgba8(234, 134, 48, 255), Some(&mask));
                }
                Coat::MaineCoon | Coat::MaineCoonRed => {
                    let (st, fluff) = if coat == Coat::MaineCoonRed {
                        (Color::from_rgba8(62, 34, 24, 255), Color::from_rgba8(250, 236, 212, 255))
                    } else {
                        (Color::from_rgba8(44, 48, 58, 255), Color::from_rgba8(244, 246, 250, 255))
                    };
                    fill_circle(pm, cx, cy + 8.6 * s, 5.8 * s, fluff, Some(&mask));
                    for dx in [-2.4_f32, 0.0, 2.4] {
                        stroke_line(pm, cx + dx * s, cy - 6.2 * s, cx + dx * 0.7 * s, cy - 2.2 * s, 1.2 * s, st, Some(&mask));
                    }
                    for side in [-1.0_f32, 1.0] {
                        stroke_line(pm, cx + side * 7.2 * s, ear_top + 2.2 * s, cx + side * 8.2 * s, ear_top - 0.5 * s, 1.6 * s, st, None);
                    }
                }
                _ => {}
            }
        }
    }

    for side in [-1.0_f32, 1.0] {
        let ex = cx + side * 3.3 * s;
        let ey = cy + 2.4 * s;
        if is_ring {
            fill_circle(pm, ex, ey, 1.95 * s, eye_fill, None);
            stroke_circle(pm, ex, ey, 1.95 * s, 1.1 * s, eye_ring);
        } else {
            fill_circle(pm, ex, ey, 1.95 * s, eye_fill, None);
            fill_circle(pm, ex, ey, 1.05 * s, eye_ring, None);
            if coat.is_maine_coon() {
                stroke_circle(pm, ex, ey, 1.95 * s, 0.7 * s, eye_ring);
            }
        }
    }
}

fn draw_toggle_switch(pm: &mut Pixmap, x: f32, y: f32, on: bool, hovered: bool, d: f32) {
    let w = 42.0 * d;
    let h = 23.0 * d;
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
    let kx = if on { x + w - 11.5 * d } else { x + 11.5 * d };
    let ky = y + h * 0.5;
    fill_circle(pm, kx, ky + 0.9 * d, 9.0 * d, Color::from_rgba8(0, 0, 0, 28), None);
    fill_circle(pm, kx, ky, 8.6 * d, Color::WHITE, None);
}

fn coat_label(coat: Coat, lang: Lang) -> &'static str {
    match (coat, lang) {
        (Coat::Black, Lang::ZhTw) => "黑貓",
        (Coat::Orange, Lang::ZhTw) => "橘貓",
        (Coat::White, Lang::ZhTw) => "白貓",
        (Coat::Calico, Lang::ZhTw) => "三花貓",
        (Coat::MaineCoon, Lang::ZhTw) => "銀虎斑緬因貓",
        (Coat::MaineCoonRed, Lang::ZhTw) => "紅棕緬因貓",
        (Coat::Black, Lang::En) => "Black",
        (Coat::Orange, Lang::En) => "Orange Tabby",
        (Coat::White, Lang::En) => "White",
        (Coat::Calico, Lang::En) => "Calico",
        (Coat::MaineCoon, Lang::En) => "Silver Maine Coon",
        (Coat::MaineCoonRed, Lang::En) => "Autumn Maine Coon",
    }
}

/// Renders the modern rounded **にゃんタッチ (NyanTouch)** settings popover panel
/// with large readable typography and full HiDPI scaling (`dpi_scale`: 1.0 = 96 DPI, 1.5 = 144 DPI, etc.).
pub fn render_panel(pm: &mut Pixmap, state: &PanelState, dpi_scale: f32) {
    pm.fill(Color::TRANSPARENT);
    let d = dpi_scale.clamp(1.0, 2.5);
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    let ui_font = match state.lang {
        Lang::ZhTw => FontFamily::JhengHei,
        Lang::En => FontFamily::SegoeUi,
    };

    // 1. Soft multi-layered modern flyout drop shadow
    for i in 0..8 {
        let t = i as f32 / 7.0;
        let pad = 1.5 + t * 8.5;
        let alpha = ((1.0 - t) * 18.0 + 3.0) as u8;
        fill_rrect(
            pm,
            sc(CARD_X - pad * 0.5),
            sc(CARD_Y + 2.0 - pad * 0.25),
            sc(CARD_W + pad),
            sc(CARD_H + pad),
            sc(CARD_R + pad * 0.4),
            Color::from_rgba8(16, 20, 32, alpha),
        );
    }

    // 2. Main 100% solid crisp white rounded card + subtle border (zero background text bleed-through!)
    fill_rrect(pm, sc(CARD_X), sc(CARD_Y), sc(CARD_W), sc(CARD_H), sc(CARD_R), Color::from_rgba8(252, 253, 255, 255));
    stroke_rrect(
        pm,
        sc(CARD_X + 0.5),
        sc(CARD_Y + 0.5),
        sc(CARD_W - 1.0),
        sc(CARD_H - 1.0),
        sc(CARD_R),
        sc(1.0),
        Color::from_rgba8(216, 222, 232, 255),
    );

    let ink_title = (22, 26, 34, 255);
    let ink_sub = (110, 118, 134, 255);
    let ink_body = (36, 40, 50, 255);

    // 3. Header: Bold にゃんタッチ brand title + NyanTouch subtitle + Language toggle pill
    draw_text(
        pm,
        "にゃんタッチ",
        si(CARD_X + 18.0),
        si(CARD_Y + 10.0),
        si(160.0),
        si(28.0),
        si(22.0),
        true,
        Align::Left,
        ink_title,
        FontFamily::JhengHei,
    );
    draw_text(
        pm,
        "NyanTouch",
        si(CARD_X + 20.0),
        si(CARD_Y + 37.0),
        si(120.0),
        si(18.0),
        si(13.0),
        false,
        Align::Left,
        ink_sub,
        FontFamily::SegoeUi,
    );

    let lang_bg = if state.hover == PanelTarget::LangBtn {
        Color::from_rgba8(230, 235, 244, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, sc(CARD_X + CARD_W - 92.0), sc(CARD_Y + 16.0), sc(74.0), sc(30.0), sc(15.0), lang_bg);
    stroke_rrect(
        pm,
        sc(CARD_X + CARD_W - 92.0),
        sc(CARD_Y + 16.0),
        sc(74.0),
        sc(30.0),
        sc(15.0),
        sc(1.0),
        Color::from_rgba8(218, 223, 234, 255),
    );
    let lang_btn_txt = match state.lang {
        Lang::ZhTw => "EN",
        Lang::En => "繁中",
    };
    draw_text(
        pm,
        lang_btn_txt,
        si(CARD_X + CARD_W - 92.0),
        si(CARD_Y + 16.0),
        si(74.0),
        si(30.0),
        si(14.0),
        true,
        Align::Center,
        (60, 68, 84, 255),
        FontFamily::JhengHei,
    );

    // Subtle header divider
    stroke_line(
        pm,
        sc(CARD_X + 16.0),
        sc(CARD_Y + 60.0),
        sc(CARD_X + CARD_W - 16.0),
        sc(CARD_Y + 60.0),
        sc(1.0),
        Color::from_rgba8(234, 237, 243, 255),
        None,
    );

    // 4. Section 1: 6 Visual Cat-Head Coat Swatches
    let coat_hdr = match state.lang {
        Lang::ZhTw => "毛色",
        Lang::En => "Coat",
    };
    draw_text(pm, coat_hdr, si(CARD_X + 18.0), si(CARD_Y + 68.0), si(86.0), si(22.0), si(14.0), true, Align::Left, ink_sub, ui_font);
    draw_text(
        pm,
        coat_label(state.coat, state.lang),
        si(CARD_X + 100.0),
        si(CARD_Y + 68.0),
        si(CARD_W - 118.0),
        si(22.0),
        si(14.0),
        true,
        Align::Right,
        (194, 122, 16, 255),
        ui_font,
    );

    for (idx, &coat) in ALL_COATS.iter().enumerate() {
        let (cx, cy) = coat_center(idx);
        draw_coat_swatch(
            pm,
            sc(cx),
            sc(cy),
            coat,
            state.coat == coat,
            state.hover == PanelTarget::Coat(coat),
            d,
        );
    }

    // 5. Section 2: Continuous Size Slider (60% - 170%)
    let size_hdr = match state.lang {
        Lang::ZhTw => "大小",
        Lang::En => "Size",
    };
    draw_text(pm, size_hdr, si(CARD_X + 18.0), si(CARD_Y + 150.0), si(86.0), si(24.0), si(14.0), true, Align::Left, ink_sub, ui_font);

    let pct = (state.scale * 100.0).round() as i32;
    let is_default = (state.scale - SCALE_LARGE).abs() < 0.025;
    let pct_str = format!("{pct}%");
    let reset_bg = if state.hover == PanelTarget::SizeReset {
        Color::from_rgba8(252, 240, 214, 255)
    } else {
        Color::from_rgba8(242, 244, 248, 255)
    };
    fill_rrect(pm, sc(CARD_X + CARD_W - 84.0), sc(CARD_Y + 149.0), sc(66.0), sc(24.0), sc(12.0), reset_bg);
    draw_text(
        pm,
        &pct_str,
        si(CARD_X + CARD_W - 84.0),
        si(CARD_Y + 149.0),
        si(66.0),
        si(24.0),
        si(14.0),
        true,
        Align::Center,
        if is_default { (82, 90, 108, 255) } else { (194, 122, 16, 255) },
        FontFamily::SegoeUi,
    );

    let t = ((state.scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0);
    let knob_x = SLIDER_X0 + t * (SLIDER_X1 - SLIDER_X0);

    stroke_line(pm, sc(SLIDER_X0), sc(SLIDER_Y), sc(SLIDER_X1), sc(SLIDER_Y), sc(6.5), Color::from_rgba8(226, 230, 238, 255), None);
    stroke_line(pm, sc(SLIDER_X0), sc(SLIDER_Y), sc(knob_x), sc(SLIDER_Y), sc(6.5), Color::from_rgba8(236, 162, 36, 255), None);

    let def_t = (SCALE_LARGE - SCALE_MIN) / (SCALE_MAX - SCALE_MIN);
    let def_x = SLIDER_X0 + def_t * (SLIDER_X1 - SLIDER_X0);
    fill_circle(pm, sc(def_x), sc(SLIDER_Y + 12.0), sc(2.0), Color::from_rgba8(186, 192, 206, 255), None);

    let thumb_r = if state.dragging_slider || state.hover == PanelTarget::SizeSlider {
        10.2
    } else {
        9.4
    };
    fill_circle(pm, sc(knob_x), sc(SLIDER_Y + 1.5), sc(thumb_r + 1.1), Color::from_rgba8(0, 0, 0, 34), None);
    fill_circle(pm, sc(knob_x), sc(SLIDER_Y), sc(thumb_r), Color::WHITE, None);
    stroke_circle(pm, sc(knob_x), sc(SLIDER_Y), sc(thumb_r), sc(2.2), Color::from_rgba8(232, 158, 32, 255));

    stroke_line(
        pm,
        sc(CARD_X + 16.0),
        sc(CARD_Y + 212.0),
        sc(CARD_X + CARD_W - 16.0),
        sc(CARD_Y + 212.0),
        sc(1.0),
        Color::from_rgba8(234, 237, 243, 255),
        None,
    );

    // 6. Section 3: 3 Spacious Toggle Rows (large 16px readable text!)
    let rows = [
        (
            PanelTarget::ToggleDot,
            CARD_Y + 220.0,
            state.show_dot,
            match state.lang {
                Lang::ZhTw => "游標貼紙定位點",
                Lang::En => "Sticker Cursor Dot",
            },
        ),
        (
            PanelTarget::ToggleLoad,
            CARD_Y + 268.0,
            state.manual_load,
            match state.lang {
                Lang::ZhTw => "常駐載入動畫",
                Lang::En => "Preview Loading",
            },
        ),
        (
            PanelTarget::ToggleBones,
            CARD_Y + 316.0,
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
            fill_rrect(pm, sc(CARD_X + 10.0), sc(ry), sc(CARD_W - 20.0), sc(44.0), sc(11.0), Color::from_rgba8(242, 244, 249, 255));
        }
        draw_text(
            pm,
            label,
            si(CARD_X + 18.0),
            si(ry),
            si(224.0),
            si(44.0),
            si(16.0),
            false,
            Align::Left,
            ink_body,
            ui_font,
        );
        draw_toggle_switch(pm, sc(CARD_X + CARD_W - 60.0), sc(ry + 10.5), val, hovered, d);
    }

    // 7. Footer: Bold 15px Pause / Resume & Exit Buttons
    let btn_y = CARD_Y + 376.0;
    let btn_w = (CARD_W - 44.0) * 0.5;
    let btn_h = 44.0;

    let pause_bg = if state.paused {
        if state.hover == PanelTarget::PauseBtn {
            Color::from_rgba8(224, 150, 26, 255)
        } else {
            Color::from_rgba8(236, 162, 36, 255)
        }
    } else if state.hover == PanelTarget::PauseBtn {
        Color::from_rgba8(230, 235, 244, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, sc(CARD_X + 16.0), sc(btn_y), sc(btn_w), sc(btn_h), sc(12.0), pause_bg);
    let pause_txt = match (state.paused, state.lang) {
        (false, Lang::ZhTw) => "暫停貓咪",
        (true, Lang::ZhTw) => "繼續顯示",
        (false, Lang::En) => "Pause Cat",
        (true, Lang::En) => "Resume Cat",
    };
    let pause_fg = if state.paused { (255, 255, 255, 255) } else { (38, 42, 52, 255) };
    draw_text(
        pm,
        pause_txt,
        si(CARD_X + 16.0),
        si(btn_y),
        si(btn_w),
        si(btn_h),
        si(15.0),
        true,
        Align::Center,
        pause_fg,
        ui_font,
    );

    let exit_x = CARD_X + 28.0 + btn_w;
    let exit_bg = if state.hover == PanelTarget::ExitBtn {
        Color::from_rgba8(249, 218, 218, 255)
    } else {
        Color::from_rgba8(252, 234, 234, 255)
    };
    fill_rrect(pm, sc(exit_x), sc(btn_y), sc(btn_w), sc(btn_h), sc(12.0), exit_bg);
    let exit_txt = match state.lang {
        Lang::ZhTw => "結束程式",
        Lang::En => "Exit",
    };
    draw_text(
        pm,
        exit_txt,
        si(exit_x),
        si(btn_y),
        si(btn_w),
        si(btn_h),
        si(15.0),
        true,
        Align::Center,
        (194, 52, 52, 255),
        ui_font,
    );
}

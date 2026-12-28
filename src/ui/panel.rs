use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::render::default_slot_rgb;
use crate::species::appearance::{
    hsv_to_rgb, rgb_to_hsv, AppearanceConfig, ColorSlot, EyeStyle,
};
use crate::species::cat::{Coat, DragStyle, SCALE_LARGE};
use crate::species::{SpeciesKind, ALL_SPECIES};

use super::text::{draw_text, Align, FontFamily};

/// Base logical dimensions (at 96 DPI / 100% scaling), auto-scaled by `dpi_scale` on HiDPI displays.
pub const PANEL_W: u32 = 352;
pub const PANEL_H: u32 = 656;

pub const SCALE_MIN: f32 = 0.60;
pub const SCALE_MAX: f32 = 1.70;

const CARD_X: f32 = 12.0;
const CARD_Y: f32 = 10.0;
const CARD_W: f32 = 328.0;
const CARD_H: f32 = 632.0;
const CARD_R: f32 = 18.0;

// Tab switcher bar
const TAB_Y: f32 = CARD_Y + 62.0;
const TAB_H: f32 = 34.0;

// General tab layout
const SPECIES_ROW_Y: f32 = CARD_Y + 124.0;
const SPECIES_ROW_H: f32 = 46.0;
const SLIDER_X0: f32 = CARD_X + 24.0;
const SLIDER_X1: f32 = CARD_X + CARD_W - 24.0;
const SLIDER_Y: f32 = CARD_Y + 280.0;
const DRAG_ROW_Y: f32 = CARD_Y + 306.0;

// Style tab layout (HSV sliders)
const HSV_X0: f32 = CARD_X + 46.0;
const HSV_X1: f32 = CARD_X + CARD_W - 24.0;
const HSV_H_Y: f32 = CARD_Y + 336.0;
const HSV_S_Y: f32 = CARD_Y + 372.0;
const HSV_V_Y: f32 = CARD_Y + 408.0;

const FOOTER_Y: f32 = CARD_Y + 570.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    ZhTw,
    En,
    Ja,
}

impl Lang {
    pub fn next(self) -> Self {
        match self {
            Lang::ZhTw => Lang::En,
            Lang::En => Lang::Ja,
            Lang::Ja => Lang::ZhTw,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelTab {
    General,
    Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragMode {
    None,
    Size,
    Hue,
    Sat,
    Val,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelTarget {
    None,
    LangBtn,
    Tab(PanelTab),
    // General tab
    Species(SpeciesKind),
    Coat(Coat),
    SizeReset,
    SizeSlider,
    DragStyleBtn(DragStyle),
    ToggleDot,
    ToggleSound,
    ToggleRemember,
    ToggleLoad,
    ToggleBones,
    // Style tab
    EyeStyleBtn(EyeStyle),
    ColorSlotBtn(ColorSlot),
    Swatch(usize),
    HueSlider,
    SatSlider,
    ValSlider,
    SavePresetBtn,
    ApplyPresetBtn,
    ResetColorsBtn,
    // Shared footer
    PauseBtn,
    ExitBtn,
}

#[derive(Clone, Copy, Debug)]
pub struct PanelState {
    pub lang: Lang,
    pub tab: PanelTab,
    pub species: SpeciesKind,
    pub coat: Coat,
    pub drag_style: DragStyle,
    pub appearance: AppearanceConfig,
    pub active_slot: ColorSlot,
    pub hsv: (f32, f32, f32),
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub sound_enabled: bool,
    pub remember_settings: bool,
    pub manual_load: bool,
    pub show_bones: bool,
    pub hover: PanelTarget,
    pub drag: DragMode,
}

impl PanelState {
    pub fn sync_hsv_from_active(&mut self) {
        let rgb = self
            .appearance
            .colors
            .get(self.active_slot)
            .unwrap_or_else(|| default_slot_rgb(self.coat, self.active_slot));
        self.hsv = rgb_to_hsv(rgb);
    }
}

pub const ALL_COATS: [Coat; 6] = [
    Coat::Black,
    Coat::Orange,
    Coat::White,
    Coat::Calico,
    Coat::MaineCoon,
    Coat::MaineCoonRed,
];

pub const ALL_EYE_STYLES: [EyeStyle; 3] = [EyeStyle::Oval, EyeStyle::RoundRing, EyeStyle::SolidDot];

pub const ALL_COLOR_SLOTS: [ColorSlot; 4] = [
    ColorSlot::Fur,
    ColorSlot::Stripe,
    ColorSlot::Bib,
    ColorSlot::Eye,
];

/// 12 curated quick-pick swatches for fast fur & eye customization.
pub const QUICK_SWATCHES: [[u8; 3]; 12] = [
    [16, 18, 22],    // Jet Black
    [96, 104, 118],  // Pewter Grey
    [238, 142, 53],  // Ginger Orange
    [244, 212, 132], // Cream Blonde
    [248, 248, 250], // Snow White
    [142, 78, 44],   // Cocoa Brown
    [242, 144, 178], // Sakura Pink
    [92, 178, 240],  // Sky Blue
    [110, 206, 162], // Mint Leaf
    [176, 138, 244], // Lavender
    [244, 194, 54],  // Golden Amber
    [146, 204, 72],  // Emerald Olive
];

fn coat_center(idx: usize) -> (f32, f32) {
    let spacing = (CARD_W - 72.0) / 5.0;
    (CARD_X + 36.0 + spacing * idx as f32, CARD_Y + 216.0)
}

fn swatch_center(idx: usize) -> (f32, f32) {
    let col = idx % 6;
    let row = idx / 6;
    let spacing = (CARD_W - 64.0) / 5.0;
    (
        CARD_X + 32.0 + spacing * col as f32,
        CARD_Y + 254.0 + row as f32 * 40.0,
    )
}

fn rect_contains(rx: f32, ry: f32, rw: f32, rh: f32, x: f32, y: f32) -> bool {
    x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
}

pub fn slider_scale_from_x(logical_x: f32) -> f32 {
    let t = ((logical_x - SLIDER_X0) / (SLIDER_X1 - SLIDER_X0)).clamp(0.0, 1.0);
    SCALE_MIN + t * (SCALE_MAX - SCALE_MIN)
}

pub fn hsv_t_from_x(logical_x: f32) -> f32 {
    ((logical_x - HSV_X0) / (HSV_X1 - HSV_X0)).clamp(0.0, 1.0)
}

pub fn hit_test(logical_x: f32, logical_y: f32, tab: PanelTab) -> PanelTarget {
    let (x, y) = (logical_x, logical_y);

    // Header language pill
    if rect_contains(CARD_X + CARD_W - 96.0, CARD_Y + 15.0, 78.0, 30.0, x, y) {
        return PanelTarget::LangBtn;
    }

    // Segmented 2-Tab bar
    let half_tab = (CARD_W - 36.0) * 0.5;
    if rect_contains(CARD_X + 16.0, TAB_Y, half_tab, TAB_H, x, y) {
        return PanelTarget::Tab(PanelTab::General);
    }
    if rect_contains(CARD_X + 20.0 + half_tab, TAB_Y, half_tab, TAB_H, x, y) {
        return PanelTarget::Tab(PanelTab::Style);
    }

    // Shared footer buttons
    let btn_w = (CARD_W - 44.0) * 0.5;
    if rect_contains(CARD_X + 16.0, FOOTER_Y, btn_w, 44.0, x, y) {
        return PanelTarget::PauseBtn;
    }
    if rect_contains(CARD_X + 28.0 + btn_w, FOOTER_Y, btn_w, 44.0, x, y) {
        return PanelTarget::ExitBtn;
    }

    match tab {
        PanelTab::General => {
            let sp_w = (CARD_W - 50.0) / 4.0;
            for (idx, &sp) in ALL_SPECIES.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sp_w + 6.0);
                if rect_contains(sx, SPECIES_ROW_Y, sp_w, SPECIES_ROW_H, x, y) {
                    return PanelTarget::Species(sp);
                }
            }
            for (idx, &coat) in ALL_COATS.iter().enumerate() {
                let (cx, cy) = coat_center(idx);
                if (x - cx).hypot(y - cy) <= 22.0 {
                    return PanelTarget::Coat(coat);
                }
            }
            if rect_contains(CARD_X + CARD_W - 84.0, CARD_Y + 246.0, 66.0, 24.0, x, y) {
                return PanelTarget::SizeReset;
            }
            if rect_contains(SLIDER_X0 - 14.0, SLIDER_Y - 16.0, (SLIDER_X1 - SLIDER_X0) + 28.0, 32.0, x, y) {
                return PanelTarget::SizeSlider;
            }
            // Segmented Drag Style pill (YarnBall / Cardboard)
            let pill_x = CARD_X + CARD_W - 182.0;
            let pill_w = 80.0;
            if rect_contains(pill_x, DRAG_ROW_Y + 2.0, pill_w, 28.0, x, y) {
                return PanelTarget::DragStyleBtn(DragStyle::YarnBall);
            }
            if rect_contains(pill_x + pill_w + 4.0, DRAG_ROW_Y + 2.0, pill_w, 28.0, x, y) {
                return PanelTarget::DragStyleBtn(DragStyle::Cardboard);
            }
            let toggles = [
                (PanelTarget::ToggleDot, CARD_Y + 348.0),
                (PanelTarget::ToggleSound, CARD_Y + 391.0),
                (PanelTarget::ToggleRemember, CARD_Y + 434.0),
                (PanelTarget::ToggleLoad, CARD_Y + 477.0),
                (PanelTarget::ToggleBones, CARD_Y + 520.0),
            ];
            for (target, ry) in toggles {
                if rect_contains(CARD_X + 12.0, ry, CARD_W - 24.0, 42.0, x, y) {
                    return target;
                }
            }
        }
        PanelTab::Style => {
            // 3 Eye Style cards
            let ew = (CARD_W - 48.0) / 3.0;
            for (idx, &es) in ALL_EYE_STYLES.iter().enumerate() {
                let ex = CARD_X + 16.0 + idx as f32 * (ew + 8.0);
                if rect_contains(ex, CARD_Y + 128.0, ew, 48.0, x, y) {
                    return PanelTarget::EyeStyleBtn(es);
                }
            }
            // 4 Color Slot pills
            let sw = (CARD_W - 50.0) / 4.0;
            for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sw + 6.0);
                if rect_contains(sx, CARD_Y + 194.0, sw, 30.0, x, y) {
                    return PanelTarget::ColorSlotBtn(slot);
                }
            }
            // 12 Quick Color Swatches
            for idx in 0..QUICK_SWATCHES.len() {
                let (cx, cy) = swatch_center(idx);
                if (x - cx).hypot(y - cy) <= 15.0 {
                    return PanelTarget::Swatch(idx);
                }
            }
            // HSV sliders
            let track_w = (HSV_X1 - HSV_X0) + 24.0;
            if rect_contains(HSV_X0 - 12.0, HSV_H_Y - 14.0, track_w, 28.0, x, y) {
                return PanelTarget::HueSlider;
            }
            if rect_contains(HSV_X0 - 12.0, HSV_S_Y - 14.0, track_w, 28.0, x, y) {
                return PanelTarget::SatSlider;
            }
            if rect_contains(HSV_X0 - 12.0, HSV_V_Y - 14.0, track_w, 28.0, x, y) {
                return PanelTarget::ValSlider;
            }
            // Preset action row (Save / Apply / Reset)
            let pw = (CARD_W - 48.0) / 3.0;
            let py = CARD_Y + 442.0;
            if rect_contains(CARD_X + 16.0, py, pw, 36.0, x, y) {
                return PanelTarget::SavePresetBtn;
            }
            if rect_contains(CARD_X + 24.0 + pw, py, pw, 36.0, x, y) {
                return PanelTarget::ApplyPresetBtn;
            }
            if rect_contains(CARD_X + 32.0 + pw * 2.0, py, pw, 36.0, x, y) {
                return PanelTarget::ResetColorsBtn;
            }
        }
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
        Coat::MaineCoon => Color::from_rgba8(246, 241, 232, 255),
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
            Color::from_rgba8(84, 98, 118, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(154, 212, 74, 255),
            Color::from_rgba8(22, 26, 34, 255),
            false,
        ),
        Coat::MaineCoonRed => (
            Color::from_rgba8(214, 112, 48, 255),
            Color::from_rgba8(250, 250, 248, 255),
            Color::from_rgba8(246, 188, 52, 255),
            Color::from_rgba8(38, 20, 12, 255),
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
                        (Color::from_rgba8(112, 48, 22, 255), Color::from_rgba8(252, 226, 184, 255))
                    } else {
                        (Color::from_rgba8(36, 44, 58, 255), Color::from_rgba8(184, 194, 210, 255))
                    };
                    fill_circle(pm, cx, cy + 8.6 * s, 5.4 * s, fluff, Some(&mask));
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

    // Crisp head rim on Silver Maine Coon profile avatar so the silver bib never blends into white border/bg!
    if coat == Coat::MaineCoon {
        stroke_circle(pm, cx, cy + 2.2 * s, 8.6 * s, 1.0 * s, Color::from_rgba8(44, 52, 66, 255));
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

fn draw_gradient_bar(
    pm: &mut Pixmap,
    x0: f32,
    x1: f32,
    y: f32,
    thickness: f32,
    color_at: impl Fn(f32) -> [u8; 3],
) {
    let steps = 28usize;
    let seg_w = (x1 - x0) / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let [r, g, b] = color_at(t);
        let sx0 = x0 + i as f32 * seg_w;
        let sx1 = sx0 + seg_w + 0.6;
        stroke_line(pm, sx0, y, sx1, y, thickness, Color::from_rgba8(r, g, b, 255), None);
    }
}

fn species_label(sp: SpeciesKind, lang: Lang) -> &'static str {
    match (sp, lang) {
        (SpeciesKind::Cat, Lang::ZhTw) => "貓咪",
        (SpeciesKind::Shark, Lang::ZhTw) => "鯊魚",
        (SpeciesKind::RedPanda, Lang::ZhTw) => "小熊貓",
        (SpeciesKind::Sparrow, Lang::ZhTw) => "球雀",
        (SpeciesKind::Cat, Lang::En) => "Cat",
        (SpeciesKind::Shark, Lang::En) => "Shark",
        (SpeciesKind::RedPanda, Lang::En) => "Red Panda",
        (SpeciesKind::Sparrow, Lang::En) => "Sparrow",
        (SpeciesKind::Cat, Lang::Ja) => "ねこ",
        (SpeciesKind::Shark, Lang::Ja) => "サメ",
        (SpeciesKind::RedPanda, Lang::Ja) => "レッサー",
        (SpeciesKind::Sparrow, Lang::Ja) => "すずめ",
    }
}

fn draw_species_mini_icon(pm: &mut Pixmap, cx: f32, cy: f32, sp: SpeciesKind, d: f32) {
    let s = d * 0.92;
    match sp {
        SpeciesKind::Cat => {
            let fur = Color::from_rgba8(20, 22, 28, 255);
            for side in [-1.0_f32, 1.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(cx + side * 2.0 * s, cy - 2.5 * s);
                pb.line_to(cx + side * 7.2 * s, cy - 9.4 * s);
                pb.line_to(cx + side * 7.8 * s, cy + 0.8 * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    let mut pt = Paint::default();
                    pt.set_color(fur);
                    pt.anti_alias = true;
                    pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                }
            }
            fill_circle(pm, cx, cy + 1.5 * s, 7.6 * s, fur, None);
            for side in [-1.0_f32, 1.0] {
                stroke_circle(pm, cx + side * 2.8 * s, cy + 1.6 * s, 1.6 * s, 1.0 * s, Color::from_rgba8(242, 192, 54, 255));
            }
        }
        SpeciesKind::Shark => {
            let blue = Color::from_rgba8(82, 128, 168, 255);
            let belly = Color::from_rgba8(242, 246, 252, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 4.0 * s, cy - 1.5 * s);
            pb.quad_to(cx - 1.5 * s, cy - 10.5 * s, cx + 4.5 * s, cy - 8.2 * s);
            pb.quad_to(cx + 2.0 * s, cy - 4.5 * s, cx + 4.0 * s, cy - 1.2 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            fill_circle(pm, cx, cy + 1.4 * s, 7.8 * s, blue, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.4 * s, 7.8 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 6.8 * s, 6.2 * s, belly, Some(&mask));
                }
            }
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 3.1 * s, cy + 0.8 * s, 1.45 * s, Color::from_rgba8(20, 24, 34, 255), None);
            }
        }
        SpeciesKind::RedPanda => {
            let fur = Color::from_rgba8(212, 86, 36, 255);
            let cream = Color::from_rgba8(252, 244, 232, 255);
            let dark = Color::from_rgba8(42, 22, 16, 255);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 6.2 * s, cy - 5.2 * s, 3.6 * s, cream, None);
                fill_circle(pm, cx + side * 6.0 * s, cy - 4.8 * s, 2.3 * s, fur, None);
            }
            fill_circle(pm, cx, cy + 1.4 * s, 7.8 * s, fur, None);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.0 * s, cy + 3.2 * s, 3.1 * s, cream, None);
                fill_circle(pm, cx + side * 2.7 * s, cy + 0.6 * s, 1.45 * s, dark, None);
            }
            fill_circle(pm, cx, cy + 3.4 * s, 1.3 * s, dark, None);
        }
        SpeciesKind::Sparrow => {
            let cap = Color::from_rgba8(118, 78, 48, 255);
            let cream = Color::from_rgba8(248, 242, 230, 255);
            let dark = Color::from_rgba8(32, 26, 24, 255);
            let beak = Color::from_rgba8(236, 168, 44, 255);
            fill_circle(pm, cx, cy + 1.2 * s, 8.2 * s, cream, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, 8.2 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy - 5.6 * s, 8.6 * s, cap, Some(&mask));
                }
            }
            stroke_circle(pm, cx, cy + 1.2 * s, 8.2 * s, 1.0 * s, Color::from_rgba8(102, 74, 52, 255));
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.5 * s, cy + 2.4 * s, 1.65 * s, dark, None);
                fill_circle(pm, cx + side * 2.5 * s, cy + 0.2 * s, 1.35 * s, dark, None);
            }
            fill_circle(pm, cx, cy + 2.0 * s, 1.5 * s, beak, None);
        }
    }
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

        (Coat::Black, Lang::Ja) => "黒ねこ",
        (Coat::Orange, Lang::Ja) => "茶トラ",
        (Coat::White, Lang::Ja) => "白ねこ",
        (Coat::Calico, Lang::Ja) => "三毛ねこ",
        (Coat::MaineCoon, Lang::Ja) => "銀メインクーン",
        (Coat::MaineCoonRed, Lang::Ja) => "赤茶メインクーン",
    }
}

fn eye_style_label(es: EyeStyle, lang: Lang) -> &'static str {
    match (es, lang) {
        (EyeStyle::Oval, Lang::ZhTw) => "橢圓眼",
        (EyeStyle::RoundRing, Lang::ZhTw) => "圓環眼",
        (EyeStyle::SolidDot, Lang::ZhTw) => "實心圓",
        (EyeStyle::Oval, Lang::En) => "Oval",
        (EyeStyle::RoundRing, Lang::En) => "Round ○",
        (EyeStyle::SolidDot, Lang::En) => "Solid ●",
        (EyeStyle::Oval, Lang::Ja) => "だ円目",
        (EyeStyle::RoundRing, Lang::Ja) => "丸リング",
        (EyeStyle::SolidDot, Lang::Ja) => "黒目 ●",
    }
}

fn color_slot_label(slot: ColorSlot, lang: Lang) -> &'static str {
    match (slot, lang) {
        (ColorSlot::Fur, Lang::ZhTw) => "主毛色",
        (ColorSlot::Stripe, Lang::ZhTw) => "斑紋",
        (ColorSlot::Bib, Lang::ZhTw) => "胸毛",
        (ColorSlot::Eye, Lang::ZhTw) => "眼睛",
        (ColorSlot::Fur, Lang::En) => "Fur",
        (ColorSlot::Stripe, Lang::En) => "Stripe",
        (ColorSlot::Bib, Lang::En) => "Bib",
        (ColorSlot::Eye, Lang::En) => "Eyes",
        (ColorSlot::Fur, Lang::Ja) => "毛色",
        (ColorSlot::Stripe, Lang::Ja) => "模様",
        (ColorSlot::Bib, Lang::Ja) => "胸毛",
        (ColorSlot::Eye, Lang::Ja) => "目",
    }
}

/// Renders the modern 2-tab HiDPI **にゃんタッチ (NyanTouch)** settings popover panel
/// with trilingual support (`繁中` / `EN` / `日本語`) and live Appearance customization!
pub fn render_panel(pm: &mut Pixmap, state: &PanelState, dpi_scale: f32) {
    pm.fill(Color::TRANSPARENT);
    let d = dpi_scale.clamp(1.0, 2.5);
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    let ui_font = match state.lang {
        Lang::ZhTw => FontFamily::JhengHei,
        Lang::En => FontFamily::SegoeUi,
        Lang::Ja => FontFamily::YuGothic,
    };

    // 1. Soft multi-layered drop shadow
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

    // 2. 100% solid white rounded card + subtle border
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
    let ink_sub = (106, 114, 130, 255);
    let ink_body = (34, 38, 48, 255);

    // 3. Header: にゃんタッチ title + NyanTouch subtitle + Trilingual cycle button
    draw_text(
        pm,
        "にゃんタッチ",
        si(CARD_X + 18.0),
        si(CARD_Y + 8.0),
        si(166.0),
        si(28.0),
        si(22.0),
        true,
        Align::Left,
        ink_title,
        FontFamily::YuGothic,
    );
    draw_text(
        pm,
        "NyanTouch",
        si(CARD_X + 20.0),
        si(CARD_Y + 35.0),
        si(120.0),
        si(18.0),
        si(13.0),
        false,
        Align::Left,
        ink_sub,
        FontFamily::SegoeUi,
    );

    let lang_bg = if state.hover == PanelTarget::LangBtn {
        Color::from_rgba8(228, 233, 243, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, sc(CARD_X + CARD_W - 96.0), sc(CARD_Y + 15.0), sc(78.0), sc(30.0), sc(15.0), lang_bg);
    stroke_rrect(
        pm,
        sc(CARD_X + CARD_W - 96.0),
        sc(CARD_Y + 15.0),
        sc(78.0),
        sc(30.0),
        sc(15.0),
        sc(1.0),
        Color::from_rgba8(218, 223, 234, 255),
    );
    let (lang_txt, lang_font) = match state.lang {
        Lang::ZhTw => ("繁中", FontFamily::JhengHei),
        Lang::En => ("EN", FontFamily::SegoeUi),
        Lang::Ja => ("日本語", FontFamily::YuGothic),
    };
    draw_text(
        pm,
        lang_txt,
        si(CARD_X + CARD_W - 96.0),
        si(CARD_Y + 15.0),
        si(78.0),
        si(30.0),
        si(13.5),
        true,
        Align::Center,
        (54, 62, 78, 255),
        lang_font,
    );

    // 4. Segmented 2-Tab Bar (基本 / 外觀)
    fill_rrect(pm, sc(CARD_X + 14.0), sc(TAB_Y - 2.0), sc(CARD_W - 28.0), sc(TAB_H + 4.0), sc(12.0), Color::from_rgba8(238, 241, 247, 255));
    let half_tab = (CARD_W - 36.0) * 0.5;
    for (tab_kind, tx, label) in [
        (
            PanelTab::General,
            CARD_X + 16.0,
            match state.lang {
                Lang::ZhTw => "基本設定",
                Lang::En => "General",
                Lang::Ja => "基本設定",
            },
        ),
        (
            PanelTab::Style,
            CARD_X + 20.0 + half_tab,
            match state.lang {
                Lang::ZhTw => "外觀調色",
                Lang::En => "Appearance",
                Lang::Ja => "カスタム",
            },
        ),
    ] {
        let active = state.tab == tab_kind;
        let hovered = state.hover == PanelTarget::Tab(tab_kind);
        if active {
            fill_rrect(pm, sc(tx), sc(TAB_Y), sc(half_tab), sc(TAB_H), sc(10.0), Color::WHITE);
            stroke_rrect(pm, sc(tx), sc(TAB_Y), sc(half_tab), sc(TAB_H), sc(10.0), sc(1.0), Color::from_rgba8(222, 227, 236, 255));
        } else if hovered {
            fill_rrect(pm, sc(tx), sc(TAB_Y), sc(half_tab), sc(TAB_H), sc(10.0), Color::from_rgba8(245, 247, 251, 255));
        }
        draw_text(
            pm,
            label,
            si(tx),
            si(TAB_Y),
            si(half_tab),
            si(TAB_H),
            si(14.5),
            active,
            Align::Center,
            if active { (28, 32, 42, 255) } else { (102, 110, 126, 255) },
            ui_font,
        );
    }

    // 5. Tab Content
    match state.tab {
        PanelTab::General => {
            // Section 0: 4-Species Companion Switcher
            let sp_hdr = match state.lang {
                Lang::ZhTw => "動物夥伴",
                Lang::En => "Companion",
                Lang::Ja => "パートナー",
            };
            draw_text(pm, sp_hdr, si(CARD_X + 18.0), si(CARD_Y + 102.0), si(120.0), si(20.0), si(13.5), true, Align::Left, ink_sub, ui_font);
            draw_text(
                pm,
                species_label(state.species, state.lang),
                si(CARD_X + 140.0),
                si(CARD_Y + 102.0),
                si(CARD_W - 158.0),
                si(20.0),
                si(13.5),
                true,
                Align::Right,
                (194, 122, 16, 255),
                ui_font,
            );

            let sp_w = (CARD_W - 50.0) / 4.0;
            for (idx, &sp) in ALL_SPECIES.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sp_w + 6.0);
                let selected = state.species == sp;
                let hovered = state.hover == PanelTarget::Species(sp);
                let bg = if selected {
                    Color::from_rgba8(254, 246, 228, 255)
                } else if hovered {
                    Color::from_rgba8(241, 244, 250, 255)
                } else {
                    Color::from_rgba8(246, 248, 252, 255)
                };
                fill_rrect(pm, sc(sx), sc(SPECIES_ROW_Y), sc(sp_w), sc(SPECIES_ROW_H), sc(11.0), bg);
                stroke_rrect(
                    pm,
                    sc(sx),
                    sc(SPECIES_ROW_Y),
                    sc(sp_w),
                    sc(SPECIES_ROW_H),
                    sc(11.0),
                    sc(if selected { 2.0 } else { 1.0 }),
                    if selected {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(222, 227, 236, 255)
                    },
                );
                draw_species_mini_icon(pm, sc(sx + sp_w * 0.5), sc(SPECIES_ROW_Y + 15.5), sp, d);
                draw_text(
                    pm,
                    species_label(sp, state.lang),
                    si(sx),
                    si(SPECIES_ROW_Y + 26.0),
                    si(sp_w),
                    si(18.0),
                    si(11.5),
                    selected,
                    Align::Center,
                    if selected { (172, 106, 12, 255) } else { (68, 76, 92, 255) },
                    ui_font,
                );
            }

            // Section 1: Cat Coat Swatches (clicking any swatch automatically switches to Cat!)
            let coat_hdr = match state.lang {
                Lang::ZhTw => "貓咪毛色",
                Lang::En => "Cat Coat",
                Lang::Ja => "ねこの毛色",
            };
            draw_text(pm, coat_hdr, si(CARD_X + 18.0), si(CARD_Y + 178.0), si(100.0), si(22.0), si(13.5), true, Align::Left, ink_sub, ui_font);
            let active_coat_txt = if state.species != SpeciesKind::Cat {
                match state.lang {
                    Lang::ZhTw => "點選即可切回貓咪".to_string(),
                    Lang::En => "Click to switch to Cat".to_string(),
                    Lang::Ja => "クリックでねこへ".to_string(),
                }
            } else if !state.appearance.colors.is_empty() {
                match state.lang {
                    Lang::ZhTw => format!("{} (自訂)", coat_label(state.coat, state.lang)),
                    Lang::En => format!("{} (Custom)", coat_label(state.coat, state.lang)),
                    Lang::Ja => format!("{} (カスタム)", coat_label(state.coat, state.lang)),
                }
            } else {
                coat_label(state.coat, state.lang).to_string()
            };
            draw_text(
                pm,
                &active_coat_txt,
                si(CARD_X + 112.0),
                si(CARD_Y + 178.0),
                si(CARD_W - 130.0),
                si(22.0),
                si(12.5),
                state.species == SpeciesKind::Cat,
                Align::Right,
                if state.species == SpeciesKind::Cat { (194, 122, 16, 255) } else { ink_sub },
                ui_font,
            );

            for (idx, &coat) in ALL_COATS.iter().enumerate() {
                let (cx, cy) = coat_center(idx);
                draw_coat_swatch(
                    pm,
                    sc(cx),
                    sc(cy),
                    coat,
                    state.species == SpeciesKind::Cat && state.coat == coat,
                    state.hover == PanelTarget::Coat(coat),
                    d,
                );
            }

            // Continuous Size Slider
            let size_hdr = match state.lang {
                Lang::ZhTw => "大小",
                Lang::En => "Size",
                Lang::Ja => "サイズ",
            };
            draw_text(pm, size_hdr, si(CARD_X + 18.0), si(CARD_Y + 246.0), si(86.0), si(24.0), si(14.0), true, Align::Left, ink_sub, ui_font);

            let pct = (state.scale * 100.0).round() as i32;
            let is_default = (state.scale - SCALE_LARGE).abs() < 0.025;
            let pct_str = format!("{pct}%");
            let reset_bg = if state.hover == PanelTarget::SizeReset {
                Color::from_rgba8(252, 240, 214, 255)
            } else {
                Color::from_rgba8(242, 244, 248, 255)
            };
            fill_rrect(pm, sc(CARD_X + CARD_W - 84.0), sc(CARD_Y + 246.0), sc(66.0), sc(24.0), sc(12.0), reset_bg);
            draw_text(
                pm,
                &pct_str,
                si(CARD_X + CARD_W - 84.0),
                si(CARD_Y + 246.0),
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
            fill_circle(pm, sc(def_x), sc(SLIDER_Y + 11.5), sc(2.0), Color::from_rgba8(186, 192, 206, 255), None);

            let thumb_r = if state.drag == DragMode::Size || state.hover == PanelTarget::SizeSlider {
                10.0
            } else {
                9.2
            };
            fill_circle(pm, sc(knob_x), sc(SLIDER_Y + 1.5), sc(thumb_r + 1.0), Color::from_rgba8(0, 0, 0, 34), None);
            fill_circle(pm, sc(knob_x), sc(SLIDER_Y), sc(thumb_r), Color::WHITE, None);
            stroke_circle(pm, sc(knob_x), sc(SLIDER_Y), sc(thumb_r), sc(2.2), Color::from_rgba8(232, 158, 32, 255));

            // Drag Style Segmented Row (Yarn Ball / Cardboard Scratch)
            let drag_hdr = match state.lang {
                Lang::ZhTw => "拖曳互動",
                Lang::En => "Drag Action",
                Lang::Ja => "ドラッグ",
            };
            draw_text(
                pm,
                drag_hdr,
                si(CARD_X + 18.0),
                si(DRAG_ROW_Y),
                si(120.0),
                si(32.0),
                si(14.5),
                false,
                Align::Left,
                ink_body,
                ui_font,
            );
            let pill_x = CARD_X + CARD_W - 182.0;
            let pill_w = 80.0;
            fill_rrect(
                pm,
                sc(pill_x - 2.0),
                sc(DRAG_ROW_Y),
                sc(pill_w * 2.0 + 8.0),
                sc(32.0),
                sc(11.0),
                Color::from_rgba8(238, 241, 247, 255),
            );
            for (ds, bx, lbl) in [
                (
                    DragStyle::YarnBall,
                    pill_x,
                    match state.lang {
                        Lang::ZhTw => "毛線球",
                        Lang::En => "Yarn",
                        Lang::Ja => "毛糸玉",
                    },
                ),
                (
                    DragStyle::Cardboard,
                    pill_x + pill_w + 4.0,
                    match state.lang {
                        Lang::ZhTw => "厚紙板",
                        Lang::En => "Cardboard",
                        Lang::Ja => "段ボール",
                    },
                ),
            ] {
                let active = state.drag_style == ds;
                let hovered = state.hover == PanelTarget::DragStyleBtn(ds);
                if active {
                    fill_rrect(pm, sc(bx), sc(DRAG_ROW_Y + 2.0), sc(pill_w), sc(28.0), sc(9.0), Color::from_rgba8(254, 246, 228, 255));
                    stroke_rrect(pm, sc(bx), sc(DRAG_ROW_Y + 2.0), sc(pill_w), sc(28.0), sc(9.0), sc(1.6), Color::from_rgba8(232, 158, 32, 255));
                } else if hovered {
                    fill_rrect(pm, sc(bx), sc(DRAG_ROW_Y + 2.0), sc(pill_w), sc(28.0), sc(9.0), Color::from_rgba8(245, 247, 251, 255));
                }
                draw_text(
                    pm,
                    lbl,
                    si(bx),
                    si(DRAG_ROW_Y + 2.0),
                    si(pill_w),
                    si(28.0),
                    si(12.5),
                    active,
                    Align::Center,
                    if active { (172, 106, 12, 255) } else { (88, 96, 112, 255) },
                    ui_font,
                );
            }

            stroke_line(
                pm,
                sc(CARD_X + 16.0),
                sc(CARD_Y + 342.0),
                sc(CARD_X + CARD_W - 16.0),
                sc(CARD_Y + 342.0),
                sc(1.0),
                Color::from_rgba8(234, 237, 243, 255),
                None,
            );

            // 5 Clean Toggle Rows
            let rows = [
                (
                    PanelTarget::ToggleDot,
                    CARD_Y + 348.0,
                    state.show_dot,
                    match state.lang {
                        Lang::ZhTw => "游標貼紙定位點",
                        Lang::En => "Sticker Cursor Dot",
                        Lang::Ja => "カーソル目印点",
                    },
                ),
                (
                    PanelTarget::ToggleSound,
                    CARD_Y + 391.0,
                    state.sound_enabled,
                    match state.lang {
                        Lang::ZhTw => "可愛互動音效",
                        Lang::En => "Cute Sound Effects",
                        Lang::Ja => "かわいい効果音",
                    },
                ),
                (
                    PanelTarget::ToggleRemember,
                    CARD_Y + 434.0,
                    state.remember_settings,
                    match state.lang {
                        Lang::ZhTw => "記住我的設定",
                        Lang::En => "Remember Settings",
                        Lang::Ja => "設定を保存",
                    },
                ),
                (
                    PanelTarget::ToggleLoad,
                    CARD_Y + 477.0,
                    state.manual_load,
                    match state.lang {
                        Lang::ZhTw => "常駐載入動畫",
                        Lang::En => "Preview Loading",
                        Lang::Ja => "ローディング表示",
                    },
                ),
                (
                    PanelTarget::ToggleBones,
                    CARD_Y + 520.0,
                    state.show_bones,
                    match state.lang {
                        Lang::ZhTw => "顯示骨架 (Show bones)",
                        Lang::En => "Show Bones",
                        Lang::Ja => "ボーン表示",
                    },
                ),
            ];

            for (target, ry, val, label) in rows {
                let hovered = state.hover == target;
                if hovered {
                    fill_rrect(pm, sc(CARD_X + 10.0), sc(ry), sc(CARD_W - 20.0), sc(42.0), sc(10.0), Color::from_rgba8(242, 244, 249, 255));
                }
                draw_text(
                    pm,
                    label,
                    si(CARD_X + 18.0),
                    si(ry),
                    si(236.0),
                    si(42.0),
                    si(15.5),
                    false,
                    Align::Left,
                    ink_body,
                    ui_font,
                );
                draw_toggle_switch(pm, sc(CARD_X + CARD_W - 60.0), sc(ry + 9.5), val, hovered, d);
            }
        }
        PanelTab::Style => {
            // Section A: 3 Visual Eye Style Cards
            let eye_hdr = match state.lang {
                Lang::ZhTw => "眼睛樣式",
                Lang::En => "Eye Style",
                Lang::Ja => "目のスタイル",
            };
            draw_text(pm, eye_hdr, si(CARD_X + 18.0), si(CARD_Y + 104.0), si(160.0), si(20.0), si(13.5), true, Align::Left, ink_sub, ui_font);

            let ew = (CARD_W - 48.0) / 3.0;
            for (idx, &es) in ALL_EYE_STYLES.iter().enumerate() {
                let ex = CARD_X + 16.0 + idx as f32 * (ew + 8.0);
                let ey = CARD_Y + 128.0;
                let selected = state.appearance.eye_style == es;
                let hovered = state.hover == PanelTarget::EyeStyleBtn(es);
                let bg = if selected {
                    Color::from_rgba8(254, 246, 228, 255)
                } else if hovered {
                    Color::from_rgba8(241, 244, 250, 255)
                } else {
                    Color::from_rgba8(246, 248, 252, 255)
                };
                fill_rrect(pm, sc(ex), sc(ey), sc(ew), sc(48.0), sc(11.0), bg);
                stroke_rrect(
                    pm,
                    sc(ex),
                    sc(ey),
                    sc(ew),
                    sc(48.0),
                    sc(11.0),
                    sc(if selected { 2.0 } else { 1.0 }),
                    if selected {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(222, 227, 236, 255)
                    },
                );

                // Mini live pair-of-eyes preview icon inside each card!
                let ecx = ex + ew * 0.5;
                let ecy = ey + 17.0;
                for side in [-1.0_f32, 1.0] {
                    let px = sc(ecx + side * 9.0);
                    let py = sc(ecy);
                    match es {
                        EyeStyle::Oval => {
                            if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
                                let xf = Transform::from_scale(sc(4.4), sc(6.0)).post_translate(px, py);
                                let mut pt = Paint::default();
                                pt.set_color(Color::from_rgba8(22, 24, 30, 255));
                                pt.anti_alias = true;
                                pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                                let mut sp = Paint::default();
                                sp.set_color(Color::from_rgba8(236, 174, 38, 255));
                                sp.anti_alias = true;
                                let st = Stroke { width: sc(1.7) / sc(6.0), ..Stroke::default() };
                                pm.stroke_path(&p, &sp, &st, xf, None);
                            }
                        }
                        EyeStyle::RoundRing => {
                            fill_circle(pm, px, py, sc(5.4), Color::from_rgba8(22, 24, 30, 255), None);
                            stroke_circle(pm, px, py, sc(5.4), sc(1.9), Color::from_rgba8(236, 174, 38, 255));
                        }
                        EyeStyle::SolidDot => {
                            fill_circle(pm, px, py, sc(5.4), Color::from_rgba8(24, 26, 32, 255), None);
                        }
                    }
                }
                draw_text(
                    pm,
                    eye_style_label(es, state.lang),
                    si(ex),
                    si(ey + 27.0),
                    si(ew),
                    si(20.0),
                    si(12.5),
                    selected,
                    Align::Center,
                    if selected { (172, 106, 12, 255) } else { (68, 76, 92, 255) },
                    ui_font,
                );
            }

            // Section B: 4 Color Slot Selector Pills + Live Current Color Preview Dot
            let sw = (CARD_W - 50.0) / 4.0;
            for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sw + 6.0);
                let sy = CARD_Y + 194.0;
                let active = state.active_slot == slot;
                let hovered = state.hover == PanelTarget::ColorSlotBtn(slot);
                let bg = if active {
                    Color::from_rgba8(32, 36, 46, 255)
                } else if hovered {
                    Color::from_rgba8(232, 236, 244, 255)
                } else {
                    Color::from_rgba8(241, 243, 248, 255)
                };
                fill_rrect(pm, sc(sx), sc(sy), sc(sw), sc(30.0), sc(10.0), bg);
                let slot_rgb = state
                    .appearance
                    .colors
                    .get(slot)
                    .unwrap_or_else(|| default_slot_rgb(state.coat, slot));
                fill_circle(
                    pm,
                    sc(sx + 13.0),
                    sc(sy + 15.0),
                    sc(5.4),
                    Color::from_rgba8(slot_rgb[0], slot_rgb[1], slot_rgb[2], 255),
                    None,
                );
                stroke_circle(
                    pm,
                    sc(sx + 13.0),
                    sc(sy + 15.0),
                    sc(5.4),
                    sc(1.0),
                    if active { Color::WHITE } else { Color::from_rgba8(180, 186, 198, 255) },
                );
                draw_text(
                    pm,
                    color_slot_label(slot, state.lang),
                    si(sx + 20.0),
                    si(sy),
                    si(sw - 22.0),
                    si(30.0),
                    si(12.5),
                    active,
                    Align::Center,
                    if active { (255, 255, 255, 255) } else { (56, 62, 76, 255) },
                    ui_font,
                );
            }

            // Section C: 12 Quick Color Swatches (2 rows x 6)
            let active_rgb = hsv_to_rgb(state.hsv.0, state.hsv.1, state.hsv.2);
            for (idx, &rgb) in QUICK_SWATCHES.iter().enumerate() {
                let (cx, cy) = swatch_center(idx);
                let hovered = state.hover == PanelTarget::Swatch(idx);
                let close_match = (rgb[0] as i32 - active_rgb[0] as i32).abs()
                    + (rgb[1] as i32 - active_rgb[1] as i32).abs()
                    + (rgb[2] as i32 - active_rgb[2] as i32).abs()
                    < 18;
                if close_match {
                    stroke_circle(pm, sc(cx), sc(cy), sc(15.0), sc(2.2), Color::from_rgba8(232, 158, 32, 255));
                } else if hovered {
                    fill_circle(pm, sc(cx), sc(cy), sc(15.2), Color::from_rgba8(140, 150, 170, 40), None);
                }
                fill_circle(pm, sc(cx), sc(cy), sc(12.2), Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255), None);
                stroke_circle(pm, sc(cx), sc(cy), sc(12.2), sc(1.1), Color::from_rgba8(196, 202, 214, 255));
            }

            // Section D: Smooth Live HSV Sliders (H rainbow / S sat / V bright)
            let (h, s_val, v_val) = state.hsv;
            let slider_specs = [
                ("H", HSV_H_Y, h / 360.0, PanelTarget::HueSlider, DragMode::Hue),
                ("S", HSV_S_Y, s_val, PanelTarget::SatSlider, DragMode::Sat),
                ("V", HSV_V_Y, v_val, PanelTarget::ValSlider, DragMode::Val),
            ];
            for (lbl, sy, t_norm, target, dmode) in slider_specs {
                draw_text(pm, lbl, si(CARD_X + 16.0), si(sy - 10.0), si(22.0), si(20.0), si(13.0), true, Align::Center, ink_sub, FontFamily::SegoeUi);
                match dmode {
                    DragMode::Hue => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(7.5), |t| hsv_to_rgb(t * 360.0, 0.90, 0.96)),
                    DragMode::Sat => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(7.5), |t| hsv_to_rgb(h, t, v_val.max(0.25))),
                    _ => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(7.5), |t| hsv_to_rgb(h, s_val, t)),
                }
                let kx = HSV_X0 + t_norm.clamp(0.0, 1.0) * (HSV_X1 - HSV_X0);
                let kr = if state.drag == dmode || state.hover == target { 9.2 } else { 8.4 };
                fill_circle(pm, sc(kx), sc(sy + 1.2), sc(kr + 1.0), Color::from_rgba8(0, 0, 0, 38), None);
                fill_circle(pm, sc(kx), sc(sy), sc(kr), Color::from_rgba8(active_rgb[0], active_rgb[1], active_rgb[2], 255), None);
                stroke_circle(pm, sc(kx), sc(sy), sc(kr), sc(2.2), Color::WHITE);
                stroke_circle(pm, sc(kx), sc(sy), sc(kr + 0.9), sc(0.9), Color::from_rgba8(150, 158, 174, 255));
            }

            // Section E: Preset Action Buttons (Save / Apply / Reset)
            let pw = (CARD_W - 48.0) / 3.0;
            let py = CARD_Y + 442.0;
            let has_preset = state.appearance.saved_preset.is_some();

            let save_bg = if state.hover == PanelTarget::SavePresetBtn {
                Color::from_rgba8(224, 150, 26, 255)
            } else {
                Color::from_rgba8(236, 162, 36, 255)
            };
            fill_rrect(pm, sc(CARD_X + 16.0), sc(py), sc(pw), sc(36.0), sc(10.0), save_bg);
            draw_text(
                pm,
                match state.lang {
                    Lang::ZhTw => "儲存預設",
                    Lang::En => "Save",
                    Lang::Ja => "保存",
                },
                si(CARD_X + 16.0),
                si(py),
                si(pw),
                si(36.0),
                si(13.5),
                true,
                Align::Center,
                (255, 255, 255, 255),
                ui_font,
            );

            let apply_x = CARD_X + 24.0 + pw;
            let apply_bg = if !has_preset {
                Color::from_rgba8(243, 245, 249, 255)
            } else if state.hover == PanelTarget::ApplyPresetBtn {
                Color::from_rgba8(228, 236, 248, 255)
            } else {
                Color::from_rgba8(236, 242, 252, 255)
            };
            fill_rrect(pm, sc(apply_x), sc(py), sc(pw), sc(36.0), sc(10.0), apply_bg);
            draw_text(
                pm,
                match state.lang {
                    Lang::ZhTw => "套用預設",
                    Lang::En => "Apply",
                    Lang::Ja => "適用",
                },
                si(apply_x),
                si(py),
                si(pw),
                si(36.0),
                si(13.5),
                true,
                Align::Center,
                if has_preset { (42, 92, 178, 255) } else { (168, 174, 188, 255) },
                ui_font,
            );

            let reset_x = CARD_X + 32.0 + pw * 2.0;
            let reset_bg = if state.hover == PanelTarget::ResetColorsBtn {
                Color::from_rgba8(232, 236, 244, 255)
            } else {
                Color::from_rgba8(242, 244, 248, 255)
            };
            fill_rrect(pm, sc(reset_x), sc(py), sc(pw), sc(36.0), sc(10.0), reset_bg);
            draw_text(
                pm,
                match state.lang {
                    Lang::ZhTw => "還原顏色",
                    Lang::En => "Reset",
                    Lang::Ja => "戻す",
                },
                si(reset_x),
                si(py),
                si(pw),
                si(36.0),
                si(13.5),
                true,
                Align::Center,
                (72, 78, 92, 255),
                ui_font,
            );

            if state.species != SpeciesKind::Cat {
                let hint = match state.lang {
                    Lang::ZhTw => "＊ 調整樣式與顏色時會自動切回貓咪預覽",
                    Lang::En => "* Custom appearance previews on Cat",
                    Lang::Ja => "※ カスタム設定時は自動でねこに切り替わります",
                };
                draw_text(
                    pm,
                    hint,
                    si(CARD_X + 16.0),
                    si(CARD_Y + 490.0),
                    si(CARD_W - 32.0),
                    si(22.0),
                    si(11.5),
                    false,
                    Align::Center,
                    ink_sub,
                    ui_font,
                );
            }
        }
    }

    // 6. Shared Footer: Pause / Resume & Exit Buttons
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
    fill_rrect(pm, sc(CARD_X + 16.0), sc(FOOTER_Y), sc(btn_w), sc(btn_h), sc(12.0), pause_bg);
    let pause_txt = match (state.paused, state.lang) {
        (false, Lang::ZhTw) => "暫停貓咪",
        (true, Lang::ZhTw) => "繼續顯示",
        (false, Lang::En) => "Pause Cat",
        (true, Lang::En) => "Resume Cat",
        (false, Lang::Ja) => "一時停止",
        (true, Lang::Ja) => "再開する",
    };
    let pause_fg = if state.paused { (255, 255, 255, 255) } else { (38, 42, 52, 255) };
    draw_text(
        pm,
        pause_txt,
        si(CARD_X + 16.0),
        si(FOOTER_Y),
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
    fill_rrect(pm, sc(exit_x), sc(FOOTER_Y), sc(btn_w), sc(btn_h), sc(12.0), exit_bg);
    let exit_txt = match state.lang {
        Lang::ZhTw => "結束程式",
        Lang::En => "Exit",
        Lang::Ja => "終了する",
    };
    draw_text(
        pm,
        exit_txt,
        si(exit_x),
        si(FOOTER_Y),
        si(btn_w),
        si(btn_h),
        si(15.0),
        true,
        Align::Center,
        (194, 52, 52, 255),
        ui_font,
    );
}

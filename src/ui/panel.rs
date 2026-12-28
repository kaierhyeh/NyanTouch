use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::render::default_slot_rgb;
use crate::species::appearance::{
    hsv_to_rgb, rgb_to_hsv, AppearanceConfig, ColorSlot, EyeFill, EyeShape,
};
use crate::species::cat::{Coat, DragStyle, SCALE_LARGE};
use crate::species::shark::{SharkVariant, ALL_SHARK_VARIANTS};
use crate::species::sparrow::{SparrowVariant, ALL_SPARROW_VARIANTS};
use crate::species::{SpeciesKind, ALL_SPECIES};

use super::text::{draw_text, Align, FontFamily};

/// Base logical dimensions (at 96 DPI / 100% scaling), auto-scaled by `dpi_scale` on HiDPI displays.
/// Includes generous left/right transparent margins (`CARD_X = 82`) so overflowing radial style wheels
/// can expand freely beyond the visible white card borders with zero clipping!
pub const PANEL_W: u32 = 492;
pub const PANEL_H: u32 = 496;

pub const SCALE_MIN: f32 = 0.60;
pub const SCALE_MAX: f32 = 1.70;
/// Typed custom scale range when clicking the `%` badge (20% tiny up to 1500% full-screen giant!).
pub const SCALE_CUSTOM_MIN: f32 = 0.20;
pub const SCALE_CUSTOM_MAX: f32 = 15.0;

pub const CARD_X: f32 = 82.0;
pub const CARD_Y: f32 = 10.0;
pub const CARD_W: f32 = 328.0;
const CARD_H_GENERAL: f32 = 406.0;
const CARD_H_STYLE: f32 = 472.0;
const CARD_R: f32 = 18.0;

pub fn card_height_for(tab: PanelTab) -> f32 {
    match tab {
        PanelTab::General => CARD_H_GENERAL,
        PanelTab::Style => CARD_H_STYLE,
    }
}

fn footer_y_for(tab: PanelTab) -> f32 {
    match tab {
        PanelTab::General => CARD_Y + 340.0,
        PanelTab::Style => CARD_Y + 404.0,
    }
}

// Tab switcher bar
const TAB_Y: f32 = CARD_Y + 58.0;
const TAB_H: f32 = 32.0;

// Compact General tab layout (unified across all 4 species — zero height jumping!)
const SPECIES_ROW_Y: f32 = CARD_Y + 118.0;
const SPECIES_ROW_H: f32 = 46.0;
const SIZE_HDR_Y: f32 = CARD_Y + 176.0;
const SLIDER_X0: f32 = CARD_X + 24.0;
const SLIDER_X1: f32 = CARD_X + CARD_W - 24.0;
const SLIDER_Y_GEN: f32 = CARD_Y + 208.0;
const DRAG_ROW_Y: f32 = CARD_Y + 230.0;
const TOGGLE_BAR_Y: f32 = CARD_Y + 276.0;
const TOGGLE_BAR_H: f32 = 48.0;

// Style tab layout (HSV sliders)
const HSV_X0: f32 = CARD_X + 46.0;
const HSV_X1: f32 = CARD_X + CARD_W - 24.0;
const HSV_H_Y: f32 = CARD_Y + 308.0;
const HSV_S_Y: f32 = CARD_Y + 330.0;
const HSV_V_Y: f32 = CARD_Y + 352.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    ZhTw,
    En,
    Ja,
}

impl Lang {
    #[allow(dead_code)]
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
    MovePanel,
    Radial,
    Size,
    Hue,
    Sat,
    Val,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelTarget {
    None,
    OutsideCard,
    HeaderDrag,
    LangBtn,
    LangOption(Lang),
    Tab(PanelTab),
    // General tab & overflowing radial wheel
    Species(SpeciesKind),
    RadialHub,
    RadialDismiss,
    Coat(Coat),
    SharkVariantBtn(SharkVariant),
    SparrowVariantBtn(SparrowVariant),
    SizeInput,
    SizeReset,
    SizeSlider,
    DragStyleBtn(DragStyle),
    ToggleDot,
    ToggleSound,
    ToggleLoad,
    ToggleBones,
    // Style tab
    SyncEyesBtn,
    EyeShapeBtn(EyeShape),
    EyeFillBtn(EyeFill),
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
    pub lang_menu_open: bool,
    pub radial_species: Option<SpeciesKind>,
    pub tab: PanelTab,
    pub species: SpeciesKind,
    pub coat: Coat,
    pub shark_variant: SharkVariant,
    pub sparrow_variant: SparrowVariant,
    pub drag_style: DragStyle,
    pub appearance: AppearanceConfig,
    pub active_slot: ColorSlot,
    pub hsv: (f32, f32, f32),
    pub scale: f32,
    pub editing_size: bool,
    pub size_input_buf: [u8; 4],
    pub size_input_len: usize,
    pub paused: bool,
    pub show_dot: bool,
    pub sound_enabled: bool,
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

    pub fn start_size_edit(&mut self) {
        self.editing_size = true;
        self.size_input_len = 0;
        let pct = (self.scale * 100.0).round() as i32;
        let s = format!("{pct}");
        for b in s.bytes().take(4) {
            self.size_input_buf[self.size_input_len] = b;
            self.size_input_len += 1;
        }
    }

    pub fn push_size_digit(&mut self, ch: u8) {
        if ch.is_ascii_digit() && self.size_input_len < 4 {
            self.size_input_buf[self.size_input_len] = ch;
            self.size_input_len += 1;
        }
    }

    pub fn pop_size_digit(&mut self) {
        if self.size_input_len > 0 {
            self.size_input_len -= 1;
        }
    }

    pub fn size_input_str(&self) -> &str {
        std::str::from_utf8(&self.size_input_buf[..self.size_input_len]).unwrap_or("")
    }

    pub fn commit_size_edit(&mut self) -> Option<f32> {
        if !self.editing_size {
            return None;
        }
        self.editing_size = false;
        let parsed = self.size_input_str().parse::<f32>().ok()?;
        let new_scale = (parsed / 100.0).clamp(SCALE_CUSTOM_MIN, SCALE_CUSTOM_MAX);
        self.scale = new_scale;
        Some(new_scale)
    }

    pub fn cancel_size_edit(&mut self) {
        self.editing_size = false;
    }
}

pub const ALL_LANGS: [Lang; 3] = [Lang::ZhTw, Lang::En, Lang::Ja];

const LANG_BTN_W: f32 = 88.0;
const LANG_BTN_X: f32 = CARD_X + CARD_W - 106.0;
const LANG_BTN_Y: f32 = CARD_Y + 15.0;
const LANG_BTN_H: f32 = 30.0;
const LANG_MENU_W: f32 = 108.0;
const LANG_MENU_X: f32 = CARD_X + CARD_W - 126.0;
const LANG_MENU_Y: f32 = LANG_BTN_Y + LANG_BTN_H + 5.0;
const LANG_OPT_H: f32 = 30.0;

pub const ALL_COATS: [Coat; 6] = [
    Coat::Black,
    Coat::Orange,
    Coat::White,
    Coat::Calico,
    Coat::MaineCoon,
    Coat::MaineCoonRed,
];

pub const ALL_EYE_SHAPES: [EyeShape; 2] = [EyeShape::Elliptic, EyeShape::Circle];
pub const ALL_EYE_FILLS: [EyeFill; 2] = [EyeFill::Hollow, EyeFill::Filled];

pub const ALL_COLOR_SLOTS: [ColorSlot; 5] = [
    ColorSlot::Fur,
    ColorSlot::Stripe,
    ColorSlot::Bib,
    ColorSlot::EyeL,
    ColorSlot::EyeR,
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

fn species_button_center(sp: SpeciesKind) -> (f32, f32) {
    let sp_w = (CARD_W - 50.0) / 4.0;
    let idx = match sp {
        SpeciesKind::Cat => 0,
        SpeciesKind::Shark => 1,
        SpeciesKind::RedPanda => 2,
        SpeciesKind::Sparrow => 3,
    };
    (
        CARD_X + 16.0 + idx as f32 * (sp_w + 6.0) + sp_w * 0.5,
        SPECIES_ROW_Y + SPECIES_ROW_H * 0.5,
    )
}

/// Returns `(cx, cy, outer_r, orbit_r, hub_r)` for the overflowing pie-wedge radial style wheel.
fn radial_wheel_geom(sp: SpeciesKind) -> (f32, f32, f32, f32, f32) {
    let (wx, wy) = species_button_center(sp);
    match sp {
        SpeciesKind::Cat => (wx, wy, 94.0, 64.0, 34.0),
        SpeciesKind::Shark => (wx, wy, 86.0, 57.0, 31.0),
        SpeciesKind::Sparrow => (wx, wy, 100.0, 69.0, 36.0),
        SpeciesKind::RedPanda => (wx, wy, 78.0, 52.0, 28.0),
    }
}

pub fn species_style_count(sp: SpeciesKind) -> usize {
    match sp {
        SpeciesKind::Cat => ALL_COATS.len(),
        SpeciesKind::Shark => ALL_SHARK_VARIANTS.len(),
        SpeciesKind::Sparrow => ALL_SPARROW_VARIANTS.len(),
        SpeciesKind::RedPanda => 1,
    }
}

fn swatch_center(idx: usize) -> (f32, f32) {
    let col = idx % 6;
    let row = idx / 6;
    let spacing = (CARD_W - 64.0) / 5.0;
    (
        CARD_X + 32.0 + spacing * col as f32,
        CARD_Y + 256.0 + row as f32 * 27.0,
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

pub fn hit_test(
    logical_x: f32,
    logical_y: f32,
    tab: PanelTab,
    species: SpeciesKind,
    lang_menu_open: bool,
    radial_species: Option<SpeciesKind>,
) -> PanelTarget {
    use std::f32::consts::PI;
    let (x, y) = (logical_x, logical_y);

    // 1. Floating language dropdown menu takes top priority when open
    if lang_menu_open {
        for (idx, &lang) in ALL_LANGS.iter().enumerate() {
            let oy = LANG_MENU_Y + 4.0 + idx as f32 * LANG_OPT_H;
            if rect_contains(LANG_MENU_X + 4.0, oy, LANG_MENU_W - 8.0, LANG_OPT_H, x, y) {
                return PanelTarget::LangOption(lang);
            }
        }
        if rect_contains(LANG_BTN_X, LANG_BTN_Y, LANG_BTN_W, LANG_BTN_H, x, y) {
            return PanelTarget::LangBtn;
        }
        return PanelTarget::None;
    }

    // 2. Overflowing pie-wedge radial style wheel takes priority over the underlying card when open!
    if let Some(wheel_sp) = radial_species {
        let (wx, wy, outer_r, _orbit_r, hub_r) = radial_wheel_geom(wheel_sp);
        let dx = x - wx;
        let dy = y - wy;
        let dist = dx.hypot(dy);
        if dist <= hub_r {
            return PanelTarget::RadialHub;
        }
        if dist <= outer_r + 8.0 {
            let count = species_style_count(wheel_sp);
            if count > 1 {
                let sector = (2.0 * PI) / count as f32;
                let ang = (dy.atan2(dx) + PI * 0.5 + sector * 0.5).rem_euclid(2.0 * PI);
                let idx = ((ang / sector).floor() as usize) % count;
                return match wheel_sp {
                    SpeciesKind::Cat => PanelTarget::Coat(ALL_COATS[idx]),
                    SpeciesKind::Shark => PanelTarget::SharkVariantBtn(ALL_SHARK_VARIANTS[idx]),
                    SpeciesKind::Sparrow => PanelTarget::SparrowVariantBtn(ALL_SPARROW_VARIANTS[idx]),
                    SpeciesKind::RedPanda => PanelTarget::RadialHub,
                };
            }
        }
        return PanelTarget::RadialDismiss;
    }

    // 3. Clicks in the transparent overflow margin outside the visible white card dismiss the panel!
    let card_h = card_height_for(tab);
    if !rect_contains(CARD_X, CARD_Y, CARD_W, card_h, x, y) {
        return PanelTarget::OutsideCard;
    }

    // Header language dropdown trigger pill
    if rect_contains(LANG_BTN_X, LANG_BTN_Y, LANG_BTN_W, LANG_BTN_H, x, y) {
        return PanelTarget::LangBtn;
    }

    // Draggable header bar (left of language pill, above segmented tab bar)
    if rect_contains(CARD_X + 6.0, CARD_Y + 2.0, LANG_BTN_X - CARD_X - 10.0, TAB_Y - CARD_Y - 6.0, x, y) {
        return PanelTarget::HeaderDrag;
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
    let footer_y = footer_y_for(tab);
    let btn_w = (CARD_W - 44.0) * 0.5;
    if rect_contains(CARD_X + 16.0, footer_y, btn_w, 44.0, x, y) {
        return PanelTarget::PauseBtn;
    }
    if rect_contains(CARD_X + 28.0 + btn_w, footer_y, btn_w, 44.0, x, y) {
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
            if rect_contains(CARD_X + CARD_W - 114.0, SIZE_HDR_Y, 24.0, 22.0, x, y) {
                return PanelTarget::SizeReset;
            }
            if rect_contains(CARD_X + CARD_W - 86.0, SIZE_HDR_Y, 68.0, 22.0, x, y) {
                return PanelTarget::SizeInput;
            }
            if rect_contains(SLIDER_X0 - 14.0, SLIDER_Y_GEN - 16.0, (SLIDER_X1 - SLIDER_X0) + 28.0, 32.0, x, y) {
                return PanelTarget::SizeSlider;
            }
            if species == SpeciesKind::Cat {
                let pill_x = CARD_X + CARD_W - 182.0;
                let pill_w = 80.0;
                if rect_contains(pill_x, DRAG_ROW_Y + 2.0, pill_w, 28.0, x, y) {
                    return PanelTarget::DragStyleBtn(DragStyle::YarnBall);
                }
                if rect_contains(pill_x + pill_w + 4.0, DRAG_ROW_Y + 2.0, pill_w, 28.0, x, y) {
                    return PanelTarget::DragStyleBtn(DragStyle::Cardboard);
                }
            }
            // Ultra-compact 1x4 Icon Toggle Buttons ("游標" | "音效" | "常駐載入" | "骨架")
            let tb_w = (CARD_W - 50.0) / 4.0;
            for (idx, target) in [
                PanelTarget::ToggleDot,
                PanelTarget::ToggleSound,
                PanelTarget::ToggleLoad,
                PanelTarget::ToggleBones,
            ]
            .iter()
            .enumerate()
            {
                let bx = CARD_X + 16.0 + idx as f32 * (tb_w + 6.0);
                if rect_contains(bx, TOGGLE_BAR_Y, tb_w, TOGGLE_BAR_H, x, y) {
                    return *target;
                }
            }
        }
        PanelTab::Style => {
            // "Sync Eyes" compact button inside top Live Preview banner
            if rect_contains(CARD_X + CARD_W - 96.0, CARD_Y + 126.0, 72.0, 22.0, x, y) {
                return PanelTarget::SyncEyesBtn;
            }
            // 2-Parameter Eye Style controls: Shape (Elliptic | Circle) + Fill (Hollow | Filled)
            let grp_w = (CARD_W - 40.0) * 0.5; // 144.0 each, 8.0 gap
            let btn_w = (grp_w - 8.0) * 0.5;   // 68.0 each
            for (idx, &sh) in ALL_EYE_SHAPES.iter().enumerate() {
                let bx = CARD_X + 16.0 + 3.0 + idx as f32 * (btn_w + 2.0);
                if rect_contains(bx, CARD_Y + 168.0, btn_w, 36.0, x, y) {
                    return PanelTarget::EyeShapeBtn(sh);
                }
            }
            let fill_gx = CARD_X + 16.0 + grp_w + 8.0;
            for (idx, &fl) in ALL_EYE_FILLS.iter().enumerate() {
                let bx = fill_gx + 3.0 + idx as f32 * (btn_w + 2.0);
                if rect_contains(bx, CARD_Y + 168.0, btn_w, 36.0, x, y) {
                    return PanelTarget::EyeFillBtn(fl);
                }
            }
            // 5 Color Slot pills (Fur / Stripe / Bib / L Eye / R Eye)
            let sw = (CARD_W - 52.0) / 5.0;
            for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sw + 5.0);
                if rect_contains(sx, CARD_Y + 212.0, sw, 26.0, x, y) {
                    return PanelTarget::ColorSlotBtn(slot);
                }
            }
            // 12 Quick Color Swatches
            for idx in 0..QUICK_SWATCHES.len() {
                let (cx, cy) = swatch_center(idx);
                if (x - cx).hypot(y - cy) <= 12.5 {
                    return PanelTarget::Swatch(idx);
                }
            }
            // HSV sliders
            let track_w = (HSV_X1 - HSV_X0) + 24.0;
            if rect_contains(HSV_X0 - 12.0, HSV_H_Y - 10.0, track_w, 20.0, x, y) {
                return PanelTarget::HueSlider;
            }
            if rect_contains(HSV_X0 - 12.0, HSV_S_Y - 10.0, track_w, 20.0, x, y) {
                return PanelTarget::SatSlider;
            }
            if rect_contains(HSV_X0 - 12.0, HSV_V_Y - 10.0, track_w, 20.0, x, y) {
                return PanelTarget::ValSlider;
            }
            // Preset action row (Save / Apply / Reset)
            let pw = (CARD_W - 48.0) / 3.0;
            let py = CARD_Y + 366.0;
            if rect_contains(CARD_X + 16.0, py, pw, 30.0, x, y) {
                return PanelTarget::SavePresetBtn;
            }
            if rect_contains(CARD_X + 24.0 + pw, py, pw, 30.0, x, y) {
                return PanelTarget::ApplyPresetBtn;
            }
            if rect_contains(CARD_X + 32.0 + pw * 2.0, py, pw, 30.0, x, y) {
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

fn fill_annular_sector(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    color: Color,
) {
    let steps = 18usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
        let x = cx + a.cos() * r_out;
        let y = cy + a.sin() * r_out;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    for i in (0..=steps).rev() {
        let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
        pb.line_to(cx + a.cos() * r_in, cy + a.sin() * r_in);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_arc(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    a0: f32,
    a1: f32,
    width: f32,
    color: Color,
) {
    let steps = 18usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

/// Draws a bare floating vector cat-head avatar (no circular button frame) for pie-wedge radial slices.
fn draw_coat_avatar(pm: &mut Pixmap, cx: f32, cy: f32, coat: Coat, d: f32) {
    // All 6 cat coats share the Black Cat's iconic dark-center + golden-yellow ring eyes!
    let eye_fill = Color::from_rgba8(14, 14, 18, 255);
    let eye_ring = Color::from_rgba8(242, 192, 54, 255);
    let is_ring = true;
    let (fur, border) = match coat {
        Coat::Black => (
            Color::from_rgba8(14, 14, 18, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::Orange => (
            Color::from_rgba8(238, 142, 53, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::White => (
            Color::from_rgba8(250, 250, 252, 255),
            Color::from_rgba8(48, 50, 58, 255),
        ),
        Coat::Calico => (
            Color::from_rgba8(248, 244, 236, 255),
            Color::from_rgba8(48, 48, 54, 255),
        ),
        Coat::MaineCoon => (
            Color::from_rgba8(84, 98, 118, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::MaineCoonRed => (
            Color::from_rgba8(214, 112, 48, 255),
            Color::from_rgba8(250, 250, 248, 255),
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

fn shark_variant_label(v: SharkVariant, lang: Lang) -> &'static str {
    match (v, lang) {
        (SharkVariant::Classic, Lang::ZhTw) => "經典藍鯊",
        (SharkVariant::Hammerhead, Lang::ZhTw) => "雙髻鯊",
        (SharkVariant::WhaleShark, Lang::ZhTw) => "鯨鯊",
        (SharkVariant::Orca, Lang::ZhTw) => "殺人鯨",
        (SharkVariant::Classic, Lang::En) => "Classic Shark",
        (SharkVariant::Hammerhead, Lang::En) => "Hammerhead",
        (SharkVariant::WhaleShark, Lang::En) => "Whale Shark",
        (SharkVariant::Orca, Lang::En) => "Orca",
        (SharkVariant::Classic, Lang::Ja) => "クラシックサメ",
        (SharkVariant::Hammerhead, Lang::Ja) => "シュモクザメ",
        (SharkVariant::WhaleShark, Lang::Ja) => "ジンベエザメ",
        (SharkVariant::Orca, Lang::Ja) => "シャチ",
    }
}

fn sparrow_variant_label(v: SparrowVariant, lang: Lang) -> &'static str {
    match (v, lang) {
        (SparrowVariant::TreeSparrow, Lang::ZhTw) => "樹麻雀",
        (SparrowVariant::LongTailedTit, Lang::ZhTw) => "北長尾山雀",
        (SparrowVariant::BlackThroatedTit, Lang::ZhTw) => "紅頭長尾山雀",
        (SparrowVariant::AzureTit, Lang::ZhTw) => "灰藍山雀",
        (SparrowVariant::RedWhiskeredBulbul, Lang::ZhTw) => "紅耳鵯",
        (SparrowVariant::BarnSwallow, Lang::ZhTw) => "家燕",
        (SparrowVariant::GreatTit, Lang::ZhTw) => "大山雀",
        (SparrowVariant::LongTailedShrike, Lang::ZhTw) => "棕背伯勞",
        (SparrowVariant::TreeSparrow, Lang::En) => "Tree Sparrow",
        (SparrowVariant::LongTailedTit, Lang::En) => "Long-tailed Tit",
        (SparrowVariant::BlackThroatedTit, Lang::En) => "Red-headed Tit",
        (SparrowVariant::AzureTit, Lang::En) => "Azure Tit",
        (SparrowVariant::RedWhiskeredBulbul, Lang::En) => "Red-whiskered Bulbul",
        (SparrowVariant::BarnSwallow, Lang::En) => "Barn Swallow",
        (SparrowVariant::GreatTit, Lang::En) => "Great Tit",
        (SparrowVariant::LongTailedShrike, Lang::En) => "Long-tailed Shrike",
        (SparrowVariant::TreeSparrow, Lang::Ja) => "スズメ",
        (SparrowVariant::LongTailedTit, Lang::Ja) => "シマエナガ",
        (SparrowVariant::BlackThroatedTit, Lang::Ja) => "ズアカエナガ",
        (SparrowVariant::AzureTit, Lang::Ja) => "ルリガラ",
        (SparrowVariant::RedWhiskeredBulbul, Lang::Ja) => "コウラウン",
        (SparrowVariant::BarnSwallow, Lang::Ja) => "ツバメ",
        (SparrowVariant::GreatTit, Lang::Ja) => "シジュウカラ",
        (SparrowVariant::LongTailedShrike, Lang::Ja) => "タカサゴモズ",
    }
}

/// Draws a bare floating vector shark avatar (no circular button frame) for pie-wedge radial slices.
fn draw_shark_variant_avatar(pm: &mut Pixmap, cx: f32, cy: f32, variant: SharkVariant, d: f32) {
    let s = d * 1.16;
    let ink = Color::from_rgba8(26, 36, 48, 255);
    let belly = Color::from_rgba8(248, 250, 253, 255);

    match variant {
        SharkVariant::Classic => {
            let blue = Color::from_rgba8(78, 120, 156, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 3.5 * s, cy - 3.0 * s);
            pb.quad_to(cx - 1.0 * s, cy - 12.0 * s, cx + 4.5 * s, cy - 9.0 * s);
            pb.line_to(cx + 3.5 * s, cy - 2.5 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            let mut bp = PathBuilder::new();
            bp.move_to(cx + 11.2 * s, cy + 2.2 * s);
            bp.quad_to(cx + 2.0 * s, cy - 5.2 * s, cx - 9.5 * s, cy + 1.5 * s);
            bp.quad_to(cx + 0.5 * s, cy + 9.2 * s, cx + 11.2 * s, cy + 2.2 * s);
            bp.close();
            if let Some(p) = bp.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx + 1.0 * s, cy + 9.5 * s, 7.6 * s, belly, Some(&mask));
                }
                let mut ip = Paint::default();
                ip.set_color(ink);
                ip.anti_alias = true;
                pm.stroke_path(&p, &ip, &Stroke { width: 1.0 * s, ..Stroke::default() }, Transform::identity(), None);
            }
            fill_circle(pm, cx + 5.2 * s, cy + 1.4 * s, 1.35 * s, ink, None);
        }
        SharkVariant::Hammerhead => {
            let teal = Color::from_rgba8(90, 124, 142, 255);
            fill_rrect(pm, cx - 11.8 * s, cy - 5.8 * s, 23.6 * s, 6.2 * s, 3.0 * s, teal);
            stroke_rrect(pm, cx - 11.8 * s, cy - 5.8 * s, 23.6 * s, 6.2 * s, 3.0 * s, 1.0 * s, ink);
            fill_rrect(pm, cx - 4.4 * s, cy - 1.0 * s, 8.8 * s, 11.0 * s, 4.2 * s, teal);
            stroke_rrect(pm, cx - 4.4 * s, cy - 1.0 * s, 8.8 * s, 11.0 * s, 4.2 * s, 1.0 * s, ink);
            fill_circle(pm, cx, cy + 5.4 * s, 3.4 * s, belly, None);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 10.4 * s, cy - 2.7 * s, 1.7 * s, ink, None);
                fill_circle(pm, cx + side * 10.7 * s, cy - 3.1 * s, 0.55 * s, Color::WHITE, None);
            }
        }
        SharkVariant::WhaleShark => {
            let navy = Color::from_rgba8(58, 91, 124, 255);
            fill_circle(pm, cx, cy + 1.2 * s, 9.4 * s, navy, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, 9.4 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 9.0 * s, 7.4 * s, belly, Some(&mask));
                    for (dx, dy) in [(-4.2, -3.5), (0.0, -4.6), (4.2, -3.5), (-5.4, 0.0), (0.0, -0.8), (5.4, 0.0)] {
                        fill_circle(pm, cx + dx * s, cy + dy * s, 1.15 * s, belly, Some(&mask));
                    }
                }
            }
            stroke_circle(pm, cx, cy + 1.2 * s, 9.4 * s, 1.0 * s, ink);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.2 * s, cy + 2.4 * s, 1.3 * s, ink, None);
            }
        }
        SharkVariant::Orca => {
            let jet = Color::from_rgba8(28, 33, 42, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 2.8 * s, cy - 3.5 * s);
            pb.line_to(cx + 0.6 * s, cy - 12.8 * s);
            pb.line_to(cx + 3.4 * s, cy - 3.5 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(jet);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            fill_circle(pm, cx, cy + 1.6 * s, 9.0 * s, jet, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.6 * s, 9.0 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 9.0 * s, 7.0 * s, belly, Some(&mask));
                }
            }
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.5 * s, cy - 0.6 * s, 2.2 * s, Color::WHITE, None);
                fill_circle(pm, cx + side * 3.0 * s, cy + 1.4 * s, 1.05 * s, Color::WHITE, None);
            }
        }
    }
}

/// Draws a bare floating vector round sparrow avatar (no circular button frame) for pie-wedge radial slices.
fn draw_sparrow_variant_avatar(pm: &mut Pixmap, cx: f32, cy: f32, variant: SparrowVariant, d: f32) {
    let s = d * 1.24;
    let ink = Color::from_rgba8(30, 28, 26, 255);
    let br = 9.0 * s;

    if variant == SparrowVariant::RedWhiskeredBulbul {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 3.6 * s, cy - 5.8 * s);
        pb.line_to(cx - 1.2 * s, cy - 13.4 * s);
        pb.line_to(cx + 3.4 * s, cy - 6.0 * s);
        pb.close();
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(ink);
            pt.anti_alias = true;
            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
        }
    }

    let (belly, cap) = match variant {
        SparrowVariant::TreeSparrow => (Color::from_rgba8(237, 215, 190, 255), Some(Color::from_rgba8(139, 86, 56, 255))),
        SparrowVariant::LongTailedTit => (Color::from_rgba8(250, 251, 253, 255), None),
        SparrowVariant::BlackThroatedTit => (Color::from_rgba8(250, 247, 242, 255), Some(Color::from_rgba8(200, 90, 50, 255))),
        SparrowVariant::AzureTit => (Color::from_rgba8(247, 250, 253, 255), Some(Color::from_rgba8(96, 146, 204, 255))),
        SparrowVariant::RedWhiskeredBulbul => (Color::from_rgba8(245, 229, 218, 255), Some(Color::from_rgba8(54, 42, 38, 255))),
        SparrowVariant::BarnSwallow => (Color::from_rgba8(248, 250, 253, 255), Some(Color::from_rgba8(38, 59, 94, 255))),
        SparrowVariant::GreatTit => (Color::from_rgba8(250, 240, 166, 255), Some(Color::from_rgba8(34, 37, 42, 255))),
        SparrowVariant::LongTailedShrike => (Color::from_rgba8(248, 242, 232, 255), Some(Color::from_rgba8(166, 176, 186, 255))),
    };

    fill_circle(pm, cx, cy + 1.2 * s, br, belly, None);
    if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, br) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
            if let Some(cap_col) = cap {
                if variant == SparrowVariant::AzureTit {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.8 * s, cx + 9.0 * s, cy - 0.8 * s, 2.2 * s, cap_col, Some(&mask));
                } else {
                    fill_circle(pm, cx, cy - 6.0 * s, 9.2 * s, cap_col, Some(&mask));
                }
            }
            match variant {
                SparrowVariant::BlackThroatedTit => {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.5 * s, cx + 9.0 * s, cy - 0.5 * s, 2.9 * s, ink, Some(&mask));
                    stroke_line(pm, cx - 9.0 * s, cy + 3.5 * s, cx + 9.0 * s, cy + 3.5 * s, 2.9 * s, Color::from_rgba8(200, 90, 50, 255), Some(&mask));
                }
                SparrowVariant::BarnSwallow => {
                    fill_circle(pm, cx, cy + 0.8 * s, 5.0 * s, Color::from_rgba8(217, 90, 43, 255), Some(&mask));
                    stroke_line(pm, cx - 8.5 * s, cy + 5.0 * s, cx + 8.5 * s, cy + 5.0 * s, 2.3 * s, Color::from_rgba8(92, 98, 108, 255), Some(&mask));
                }
                SparrowVariant::GreatTit => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.5 * s, cy + 0.6 * s, 2.7 * s, Color::WHITE, Some(&mask));
                    }
                    stroke_line(pm, cx, cy + 1.5 * s, cx, cy + 11.0 * s, 2.3 * s, ink, Some(&mask));
                }
                SparrowVariant::RedWhiskeredBulbul => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.1 * s, cy + 1.8 * s, 2.4 * s, Color::WHITE, Some(&mask));
                        fill_circle(pm, cx + side * 4.9 * s, cy + 0.5 * s, 1.2 * s, Color::from_rgba8(217, 56, 50, 255), Some(&mask));
                    }
                }
                SparrowVariant::LongTailedShrike => {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.4 * s, cx + 9.0 * s, cy - 0.4 * s, 2.7 * s, ink, Some(&mask));
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 8.0 * s, cy + 3.2 * s, 3.3 * s, Color::from_rgba8(214, 128, 82, 255), Some(&mask));
                    }
                }
                SparrowVariant::TreeSparrow => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.6 * s, cy + 2.0 * s, 1.3 * s, ink, Some(&mask));
                    }
                }
                _ => {}
            }
        }
    }
    stroke_circle(pm, cx, cy + 1.2 * s, br, 1.45 * s, ink);

    for side in [-1.0_f32, 1.0] {
        fill_circle(pm, cx + side * 2.8 * s, cy - 0.5 * s, 1.1 * s, ink, None);
    }
    fill_circle(pm, cx, cy + 1.1 * s, 1.1 * s, Color::from_rgba8(72, 68, 66, 255), None);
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

fn eye_shape_label(sh: EyeShape, lang: Lang) -> &'static str {
    match (sh, lang) {
        (EyeShape::Elliptic, Lang::ZhTw) => "橢圓",
        (EyeShape::Circle, Lang::ZhTw) => "正圓",
        (EyeShape::Elliptic, Lang::En) => "Oval",
        (EyeShape::Circle, Lang::En) => "Circle",
        (EyeShape::Elliptic, Lang::Ja) => "だ円",
        (EyeShape::Circle, Lang::Ja) => "正円",
    }
}

fn eye_fill_label(fl: EyeFill, lang: Lang) -> &'static str {
    match (fl, lang) {
        (EyeFill::Hollow, Lang::ZhTw) => "空心",
        (EyeFill::Filled, Lang::ZhTw) => "實心",
        (EyeFill::Hollow, Lang::En) => "Hollow",
        (EyeFill::Filled, Lang::En) => "Filled",
        (EyeFill::Hollow, Lang::Ja) => "中抜き",
        (EyeFill::Filled, Lang::Ja) => "塗り",
    }
}

fn color_slot_label(slot: ColorSlot, lang: Lang) -> &'static str {
    match (slot, lang) {
        (ColorSlot::Fur, Lang::ZhTw) => "毛色",
        (ColorSlot::Stripe, Lang::ZhTw) => "斑紋",
        (ColorSlot::Bib, Lang::ZhTw) => "胸毛",
        (ColorSlot::EyeL, Lang::ZhTw) => "左眼",
        (ColorSlot::EyeR, Lang::ZhTw) => "右眼",
        (ColorSlot::Fur, Lang::En) => "Fur",
        (ColorSlot::Stripe, Lang::En) => "Mark",
        (ColorSlot::Bib, Lang::En) => "Bib",
        (ColorSlot::EyeL, Lang::En) => "L Eye",
        (ColorSlot::EyeR, Lang::En) => "R Eye",
        (ColorSlot::Fur, Lang::Ja) => "毛色",
        (ColorSlot::Stripe, Lang::Ja) => "模様",
        (ColorSlot::Bib, Lang::Ja) => "胸毛",
        (ColorSlot::EyeL, Lang::Ja) => "左目",
        (ColorSlot::EyeR, Lang::Ja) => "右目",
    }
}

#[allow(dead_code)]
fn companion_guide_text(sp: SpeciesKind, lang: Lang) -> (&'static str, [&'static str; 3]) {
    match (sp, lang) {
        (SpeciesKind::Shark, Lang::ZhTw) => (
            "鯊魚夥伴互動指南",
            [
                "• 移動滑鼠：尾鰭推進、桌面平滑巡游",
                "• 左鍵／右鍵：探頭咬一口、翻身撒嬌",
                "• 滾輪／音量：波浪轉身與氣泡互動",
            ],
        ),
        (SpeciesKind::Shark, Lang::En) => (
            "Shark Companion Guide",
            [
                "• Move mouse: smooth swimming & tail propulsion",
                "• Left / Right click: playful chomp & barrel roll",
                "• Scroll / Volume: wave turn & splash reaction",
            ],
        ),
        (SpeciesKind::Shark, Lang::Ja) => (
            "サメちゃんの遊び方",
            [
                "• マウス移動：尾びれを振ってすいすい泳ぐ",
                "• 左／右クリック：ガブッとかじってごろん",
                "• スクロール／音量：波ターン＆泡リアクション",
            ],
        ),
        (SpeciesKind::RedPanda, Lang::ZhTw) => (
            "小熊貓夥伴互動指南",
            [
                "• 移動滑鼠：蓬鬆大尾巴搖擺小跑跟隨",
                "• 左鍵／右鍵：站立舉雙手威嚇（超萌！）",
                "• 滾輪／靜止：捲起條紋尾巴安穩小憩",
            ],
        ),
        (SpeciesKind::RedPanda, Lang::En) => (
            "Red Panda Guide",
            [
                "• Move mouse: fluffy ringed tail trot & follow",
                "• Left / Right click: adorable stand-up pose!",
                "• Scroll / Idle: curl striped tail for a cozy nap",
            ],
        ),
        (SpeciesKind::RedPanda, Lang::Ja) => (
            "レッサーパンダの遊び方",
            [
                "• マウス移動：ふわふわ尻尾でとことこ追従",
                "• 左／右クリック：両手を上げて威嚇ポーズ！",
                "• スクロール／待機：縞尻尾を巻いてうとうと",
            ],
        ),
        (SpeciesKind::Sparrow, Lang::ZhTw) => (
            "球雀夥伴互動指南",
            [
                "• 移動滑鼠：圓滾滾雙腳彈跳與拍翅飛撲",
                "• 左鍵／右鍵：啾啾啄地板、蓬鬆抖毛",
                "• 靜止休息：縮成超肥麻雀球閉眼打盹",
            ],
        ),
        (SpeciesKind::Sparrow, Lang::En) => (
            "Plump Sparrow Guide",
            [
                "• Move mouse: bouncy hops & quick wing flutter",
                "• Left / Right click: cheerful peck & fluff shake",
                "• Idle rest: puffs into a round sleepy borb",
            ],
        ),
        (SpeciesKind::Sparrow, Lang::Ja) => (
            "ふっくらすずめの遊び方",
            [
                "• マウス移動：ぴょんぴょん跳ねてパタパタ飛行",
                "• 左／右クリック：ちゅんちゅんつついて羽ばたき",
                "• 待機時：まんまるふくら雀になってお昼寝",
            ],
        ),
        _ => ("", ["", "", ""]),
    }
}

/// Live cat-head avatar reflecting the active base coat, custom 4-channel colors, and eye style.
fn draw_live_appearance_avatar(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    coat: Coat,
    appearance: &AppearanceConfig,
    d: f32,
) {
    let r = 22.5 * d;
    fill_circle(pm, cx, cy, r, Color::WHITE, None);
    stroke_circle(pm, cx, cy, r, 1.35 * d, Color::from_rgba8(226, 214, 188, 255));

    let fur_rgb = appearance
        .colors
        .fur
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Fur));
    let stripe_rgb = appearance
        .colors
        .stripe
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Stripe));
    let bib_rgb = appearance
        .colors
        .bib
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Bib));
    let eye_l_rgb = appearance
        .colors
        .eye_l
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::EyeL));
    let eye_r_rgb = appearance
        .colors
        .eye_r
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::EyeR));

    let fur = Color::from_rgba8(fur_rgb[0], fur_rgb[1], fur_rgb[2], 255);
    let stripe = Color::from_rgba8(stripe_rgb[0], stripe_rgb[1], stripe_rgb[2], 255);
    let bib = Color::from_rgba8(bib_rgb[0], bib_rgb[1], bib_rgb[2], 255);
    let eye_l = Color::from_rgba8(eye_l_rgb[0], eye_l_rgb[1], eye_l_rgb[2], 255);
    let eye_r = Color::from_rgba8(eye_r_rgb[0], eye_r_rgb[1], eye_r_rgb[2], 255);
    let luma = 0.299 * fur_rgb[0] as f32 + 0.587 * fur_rgb[1] as f32 + 0.114 * fur_rgb[2] as f32;
    let rim = if luma > 210.0 {
        Color::from_rgba8(64, 68, 78, 255)
    } else {
        Color::from_rgba8(248, 248, 250, 255)
    };

    let s = d * 1.32;
    let ear_top = if coat.is_maine_coon() { cy - 12.2 * s } else { cy - 10.2 * s };
    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.2 * s, cy - 3.6 * s);
            pb.line_to(cx + side * 7.8 * s, ear_top - pad * 0.35);
            pb.line_to(cx + side * 8.6 * s, cy + 1.4 * s);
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

    draw_ears(pm, 1.15 * s, rim);
    fill_circle(pm, cx, cy + 2.0 * s, 9.5 * s, rim, None);
    draw_ears(pm, 0.0, fur);
    fill_circle(pm, cx, cy + 2.0 * s, 8.4 * s, fur, None);

    if let Some(head_path) = PathBuilder::from_circle(cx, cy + 2.0 * s, 8.4 * s) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&head_path, FillRule::Winding, true, Transform::identity());
            // Show subtle custom bib chin if customized or Maine Coon
            if appearance.colors.bib.is_some() || coat.is_maine_coon() {
                fill_circle(pm, cx, cy + 8.4 * s, 5.2 * s, bib, Some(&mask));
            }
            // Show forehead stripes if customized or tabby/Maine Coon
            if appearance.colors.stripe.is_some() || coat == Coat::Orange || coat.is_maine_coon() {
                for dx in [-2.4_f32, 0.0, 2.4] {
                    stroke_line(
                        pm,
                        cx + dx * s,
                        cy - 6.0 * s,
                        cx + dx * 0.7 * s,
                        cy - 2.2 * s,
                        1.15 * s,
                        stripe,
                        Some(&mask),
                    );
                }
            } else if coat == Coat::Calico {
                fill_circle(pm, cx - 5.0 * s, cy - 2.6 * s, 4.6 * s, Color::from_rgba8(32, 30, 34, 255), Some(&mask));
                fill_circle(pm, cx + 5.0 * s, cy - 2.2 * s, 4.2 * s, Color::from_rgba8(234, 134, 48, 255), Some(&mask));
            }
        }
    }
    if luma > 180.0 || coat == Coat::MaineCoon {
        stroke_circle(pm, cx, cy + 2.0 * s, 8.4 * s, 0.85 * s, Color::from_rgba8(56, 62, 74, 210));
    }

    // Live Eye Style preview with independent Left & Right eye colors (Heterochromia)
    // and 2-parameter Shape (Elliptic/Circle) × Fill (Hollow/Filled)!
    let dark_pupil = Color::from_rgba8(20, 22, 28, 255);
    let (erx, ery) = match appearance.eye_style.shape {
        EyeShape::Elliptic => (1.85 * s, 2.55 * s),
        EyeShape::Circle => (2.20 * s, 2.20 * s),
    };
    for side in [-1.0_f32, 1.0] {
        let ex = cx + side * 3.3 * s;
        let ey = cy + 2.2 * s;
        let eye = if side < 0.0 { eye_l } else { eye_r };
        if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
            let xf = Transform::from_scale(erx, ery).post_translate(ex, ey);
            match appearance.eye_style.fill {
                EyeFill::Hollow => {
                    let mut pt = Paint::default();
                    pt.set_color(dark_pupil);
                    pt.anti_alias = true;
                    pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                    let mut sp = Paint::default();
                    sp.set_color(eye);
                    sp.anti_alias = true;
                    let st = Stroke { width: (0.95 * s) / ery, ..Stroke::default() };
                    pm.stroke_path(&p, &sp, &st, xf, None);
                }
                EyeFill::Filled => {
                    let mut pt = Paint::default();
                    pt.set_color(eye);
                    pt.anti_alias = true;
                    pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                }
            }
        }
    }
}

/// Renders the modern 2-tab HiDPI **にゃんタッチ (NyanTouch)** settings popover panel
/// with trilingual support (`繁中` / `EN` / `日本語`), context-aware layout, and live Appearance customization!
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

    // 1. Soft multi-layered drop shadow (context-aware compact height on General tab!)
    let card_h = card_height_for(state.tab);
    for i in 0..8 {
        let t = i as f32 / 7.0;
        let pad = 1.5 + t * 8.5;
        let alpha = ((1.0 - t) * 18.0 + 3.0) as u8;
        fill_rrect(
            pm,
            sc(CARD_X - pad * 0.5),
            sc(CARD_Y + 2.0 - pad * 0.25),
            sc(CARD_W + pad),
            sc(card_h + pad),
            sc(CARD_R + pad * 0.4),
            Color::from_rgba8(16, 20, 32, alpha),
        );
    }

    // 2. 100% solid white rounded card + subtle border
    fill_rrect(pm, sc(CARD_X), sc(CARD_Y), sc(CARD_W), sc(card_h), sc(CARD_R), Color::from_rgba8(252, 253, 255, 255));
    stroke_rrect(
        pm,
        sc(CARD_X + 0.5),
        sc(CARD_Y + 0.5),
        sc(CARD_W - 1.0),
        sc(card_h - 1.0),
        sc(CARD_R),
        sc(1.0),
        Color::from_rgba8(216, 222, 232, 255),
    );

    let ink_title = (22, 26, 34, 255);
    let ink_sub = (106, 114, 130, 255);
    let ink_body = (34, 38, 48, 255);

    // 3. Header: subtle top drag grip + にゃんタッチ title + NyanTouch · F9 subtitle + Language Dropdown pill
    let grip_col = if state.drag == DragMode::MovePanel || state.hover == PanelTarget::HeaderDrag {
        Color::from_rgba8(178, 186, 202, 255)
    } else {
        Color::from_rgba8(218, 223, 234, 255)
    };
    fill_rrect(
        pm,
        sc(CARD_X + CARD_W * 0.5 - 16.0),
        sc(CARD_Y + 4.5),
        sc(32.0),
        sc(3.2),
        sc(1.6),
        grip_col,
    );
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
        "NyanTouch · F9",
        si(CARD_X + 20.0),
        si(CARD_Y + 35.0),
        si(150.0),
        si(18.0),
        si(12.5),
        false,
        Align::Left,
        ink_sub,
        FontFamily::SegoeUi,
    );

    let lang_bg = if state.lang_menu_open {
        Color::from_rgba8(254, 246, 228, 255)
    } else if state.hover == PanelTarget::LangBtn {
        Color::from_rgba8(228, 233, 243, 255)
    } else {
        Color::from_rgba8(241, 243, 248, 255)
    };
    fill_rrect(pm, sc(LANG_BTN_X), sc(LANG_BTN_Y), sc(LANG_BTN_W), sc(LANG_BTN_H), sc(15.0), lang_bg);
    stroke_rrect(
        pm,
        sc(LANG_BTN_X),
        sc(LANG_BTN_Y),
        sc(LANG_BTN_W),
        sc(LANG_BTN_H),
        sc(15.0),
        sc(if state.lang_menu_open { 1.6 } else { 1.0 }),
        if state.lang_menu_open {
            Color::from_rgba8(232, 158, 32, 255)
        } else {
            Color::from_rgba8(218, 223, 234, 255)
        },
    );
    let (lang_txt, lang_font) = match state.lang {
        Lang::ZhTw => ("繁中", FontFamily::JhengHei),
        Lang::En => ("EN", FontFamily::SegoeUi),
        Lang::Ja => ("日本語", FontFamily::YuGothic),
    };
    draw_text(
        pm,
        lang_txt,
        si(LANG_BTN_X + 4.0),
        si(LANG_BTN_Y),
        si(LANG_BTN_W - 22.0),
        si(LANG_BTN_H),
        si(13.0),
        true,
        Align::Center,
        if state.lang_menu_open { (172, 106, 12, 255) } else { (54, 62, 78, 255) },
        lang_font,
    );
    // Crisp vector chevron indicator (▾ closed / ▴ open)
    let chev_cx = LANG_BTN_X + LANG_BTN_W - 15.0;
    let chev_cy = LANG_BTN_Y + LANG_BTN_H * 0.5;
    let chev_col = if state.lang_menu_open {
        Color::from_rgba8(194, 122, 16, 255)
    } else {
        Color::from_rgba8(102, 110, 128, 255)
    };
    let chev_dir = if state.lang_menu_open { -1.0_f32 } else { 1.0_f32 };
    stroke_line(
        pm,
        sc(chev_cx - 3.6),
        sc(chev_cy - 1.6 * chev_dir),
        sc(chev_cx),
        sc(chev_cy + 2.2 * chev_dir),
        sc(1.6),
        chev_col,
        None,
    );
    stroke_line(
        pm,
        sc(chev_cx),
        sc(chev_cy + 2.2 * chev_dir),
        sc(chev_cx + 3.6),
        sc(chev_cy - 1.6 * chev_dir),
        sc(1.6),
        chev_col,
        None,
    );

    // 4. Segmented 2-Tab Bar (基本設定 / 外觀調色)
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
            draw_text(pm, sp_hdr, si(CARD_X + 18.0), si(CARD_Y + 96.0), si(100.0), si(18.0), si(13.0), true, Align::Left, ink_sub, ui_font);
            let active_summary = match state.species {
                SpeciesKind::Cat => {
                    let cname = coat_label(state.coat, state.lang);
                    if !state.appearance.colors.is_empty() {
                        match state.lang {
                            Lang::ZhTw => format!("{} · {} (自訂)", species_label(state.species, state.lang), cname),
                            Lang::En => format!("{} · {} (Custom)", species_label(state.species, state.lang), cname),
                            Lang::Ja => format!("{} · {} (カスタム)", species_label(state.species, state.lang), cname),
                        }
                    } else {
                        format!("{} · {}", species_label(state.species, state.lang), cname)
                    }
                }
                SpeciesKind::Shark => format!(
                    "{} · {}",
                    species_label(state.species, state.lang),
                    shark_variant_label(state.shark_variant, state.lang)
                ),
                SpeciesKind::Sparrow => format!(
                    "{} · {}",
                    species_label(state.species, state.lang),
                    sparrow_variant_label(state.sparrow_variant, state.lang)
                ),
                SpeciesKind::RedPanda => species_label(state.species, state.lang).to_string(),
            };
            draw_text(
                pm,
                &active_summary,
                si(CARD_X + 96.0),
                si(CARD_Y + 96.0),
                si(CARD_W - 114.0),
                si(18.0),
                si(12.5),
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
                draw_species_mini_icon(pm, sc(sx + sp_w * 0.5), sc(SPECIES_ROW_Y + 16.5), sp, d);
                draw_text(
                    pm,
                    species_label(sp, state.lang),
                    si(sx),
                    si(SPECIES_ROW_Y + 27.5),
                    si(sp_w),
                    si(18.0),
                    si(11.5),
                    selected,
                    Align::Center,
                    if selected { (172, 106, 12, 255) } else { (68, 76, 92, 255) },
                    ui_font,
                );

                // Crisp corner variant-count badge (`6` / `4` / `8`) indicating radial wheel!
                let count = species_style_count(sp);
                if count > 1 {
                    let badge_x = sx + sp_w - 9.5;
                    let badge_y = SPECIES_ROW_Y + 9.0;
                    fill_circle(
                        pm,
                        sc(badge_x),
                        sc(badge_y),
                        sc(7.2),
                        if selected {
                            Color::from_rgba8(232, 158, 32, 255)
                        } else {
                            Color::from_rgba8(226, 231, 241, 255)
                        },
                        None,
                    );
                    let num_s = format!("{count}");
                    draw_text(
                        pm,
                        &num_s,
                        si(badge_x - 7.5),
                        si(badge_y - 7.5),
                        si(15.0),
                        si(15.0),
                        si(10.0),
                        true,
                        Align::Center,
                        if selected { (255, 255, 255, 255) } else { (92, 100, 118, 255) },
                        FontFamily::SegoeUi,
                    );
                }
            }

            // Continuous Size Slider (unified compact Y across all 4 species — zero jumping!)
            let size_hdr = match state.lang {
                Lang::ZhTw => "大小",
                Lang::En => "Size",
                Lang::Ja => "サイズ",
            };
            draw_text(pm, size_hdr, si(CARD_X + 18.0), si(SIZE_HDR_Y), si(86.0), si(22.0), si(13.5), true, Align::Left, ink_sub, ui_font);

            let pct = (state.scale * 100.0).round() as i32;
            let is_default = (state.scale - SCALE_LARGE).abs() < 0.025;
            if !is_default {
                let r_bg = if state.hover == PanelTarget::SizeReset {
                    Color::from_rgba8(252, 240, 214, 255)
                } else {
                    Color::from_rgba8(242, 244, 248, 255)
                };
                fill_rrect(pm, sc(CARD_X + CARD_W - 114.0), sc(SIZE_HDR_Y), sc(24.0), sc(22.0), sc(11.0), r_bg);
                draw_text(
                    pm,
                    "↺",
                    si(CARD_X + CARD_W - 114.0),
                    si(SIZE_HDR_Y),
                    si(24.0),
                    si(22.0),
                    si(13.0),
                    true,
                    Align::Center,
                    (148, 108, 42, 255),
                    FontFamily::SegoeUi,
                );
            }

            let pct_str = if state.editing_size {
                format!("{}|%", state.size_input_str())
            } else {
                format!("{pct}%")
            };
            let input_bg = if state.editing_size {
                Color::WHITE
            } else if state.hover == PanelTarget::SizeInput {
                Color::from_rgba8(254, 246, 228, 255)
            } else {
                Color::from_rgba8(242, 244, 248, 255)
            };
            fill_rrect(pm, sc(CARD_X + CARD_W - 86.0), sc(SIZE_HDR_Y), sc(68.0), sc(22.0), sc(11.0), input_bg);
            if state.editing_size || state.hover == PanelTarget::SizeInput {
                stroke_rrect(
                    pm,
                    sc(CARD_X + CARD_W - 86.0),
                    sc(SIZE_HDR_Y),
                    sc(68.0),
                    sc(22.0),
                    sc(11.0),
                    sc(if state.editing_size { 1.7 } else { 1.0 }),
                    Color::from_rgba8(232, 158, 32, 255),
                );
            }
            draw_text(
                pm,
                &pct_str,
                si(CARD_X + CARD_W - 86.0),
                si(SIZE_HDR_Y),
                si(68.0),
                si(22.0),
                si(13.0),
                true,
                Align::Center,
                if state.editing_size || !is_default { (186, 114, 12, 255) } else { (82, 90, 108, 255) },
                FontFamily::SegoeUi,
            );

            let t = ((state.scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0);
            let knob_x = SLIDER_X0 + t * (SLIDER_X1 - SLIDER_X0);
            stroke_line(pm, sc(SLIDER_X0), sc(SLIDER_Y_GEN), sc(SLIDER_X1), sc(SLIDER_Y_GEN), sc(6.5), Color::from_rgba8(226, 230, 238, 255), None);
            stroke_line(pm, sc(SLIDER_X0), sc(SLIDER_Y_GEN), sc(knob_x), sc(SLIDER_Y_GEN), sc(6.5), Color::from_rgba8(236, 162, 36, 255), None);

            let def_t = (SCALE_LARGE - SCALE_MIN) / (SCALE_MAX - SCALE_MIN);
            let def_x = SLIDER_X0 + def_t * (SLIDER_X1 - SLIDER_X0);
            fill_circle(pm, sc(def_x), sc(SLIDER_Y_GEN + 11.0), sc(2.0), Color::from_rgba8(186, 192, 206, 255), None);

            let thumb_r = if state.drag == DragMode::Size || state.hover == PanelTarget::SizeSlider {
                9.8
            } else {
                9.0
            };
            fill_circle(pm, sc(knob_x), sc(SLIDER_Y_GEN + 1.5), sc(thumb_r + 1.0), Color::from_rgba8(0, 0, 0, 34), None);
            fill_circle(pm, sc(knob_x), sc(SLIDER_Y_GEN), sc(thumb_r), Color::WHITE, None);
            stroke_circle(pm, sc(knob_x), sc(SLIDER_Y_GEN), sc(thumb_r), sc(2.2), Color::from_rgba8(232, 158, 32, 255));

            // Drag Action Row (Cat) OR compact 1-line Companion Tip Pill (Shark / RedPanda / Sparrow)
            if state.species == SpeciesKind::Cat {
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
                    si(14.0),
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
            } else {
                let (tip_bg, tip_border, tip_fg, tip_txt) = match (state.species, state.lang) {
                    (SpeciesKind::Shark, Lang::ZhTw) => (
                        Color::from_rgba8(236, 246, 254, 255),
                        Color::from_rgba8(192, 222, 246, 255),
                        (42, 102, 158, 255),
                        "點擊咬一口 · 滾輪桶滾 · 待機背鰭水波巡航",
                    ),
                    (SpeciesKind::Shark, Lang::En) => (
                        Color::from_rgba8(236, 246, 254, 255),
                        Color::from_rgba8(192, 222, 246, 255),
                        (42, 102, 158, 255),
                        "Click: Bite · Wheel: Barrel Roll · Idle: Fin Cruise",
                    ),
                    (SpeciesKind::Shark, Lang::Ja) => (
                        Color::from_rgba8(236, 246, 254, 255),
                        Color::from_rgba8(192, 222, 246, 255),
                        (42, 102, 158, 255),
                        "クリック: 噛む · ホイール: バレルロール · 待機: 巡航",
                    ),
                    (SpeciesKind::RedPanda, Lang::ZhTw) => (
                        Color::from_rgba8(254, 244, 234, 255),
                        Color::from_rgba8(244, 212, 184, 255),
                        (176, 86, 28, 255),
                        "點擊站立舉手威嚇 · 滾輪翻滾 · 捲尾安睡",
                    ),
                    (SpeciesKind::RedPanda, Lang::En) => (
                        Color::from_rgba8(254, 244, 234, 255),
                        Color::from_rgba8(244, 212, 184, 255),
                        (176, 86, 28, 255),
                        "Click: Stand & Threaten · Wheel: Spin · Curl Sleep",
                    ),
                    (SpeciesKind::RedPanda, Lang::Ja) => (
                        Color::from_rgba8(254, 244, 234, 255),
                        Color::from_rgba8(244, 212, 184, 255),
                        (176, 86, 28, 255),
                        "クリック: 威嚇ポーズ · ホイール: 回転 · 丸まり睡眠",
                    ),
                    (_, Lang::ZhTw) => (
                        Color::from_rgba8(248, 244, 236, 255),
                        Color::from_rgba8(226, 214, 194, 255),
                        (118, 82, 46, 255),
                        "蹦跳/振翅 · 點擊連啄 · 滾輪滾球 · 麻糬球睡",
                    ),
                    (_, Lang::En) => (
                        Color::from_rgba8(248, 244, 236, 255),
                        Color::from_rgba8(226, 214, 194, 255),
                        (118, 82, 46, 255),
                        "Hop/Flap · Click: Peck · Wheel: Roll · Puff Sleep",
                    ),
                    (_, Lang::Ja) => (
                        Color::from_rgba8(248, 244, 236, 255),
                        Color::from_rgba8(226, 214, 194, 255),
                        (118, 82, 46, 255),
                        "跳ぶ/羽ばたく · クリック: つつく · 待機: ふくら雀",
                    ),
                };
                fill_rrect(pm, sc(CARD_X + 16.0), sc(DRAG_ROW_Y + 1.0), sc(CARD_W - 32.0), sc(30.0), sc(10.0), tip_bg);
                stroke_rrect(pm, sc(CARD_X + 16.0), sc(DRAG_ROW_Y + 1.0), sc(CARD_W - 32.0), sc(30.0), sc(10.0), sc(1.0), tip_border);
                draw_text(
                    pm,
                    tip_txt,
                    si(CARD_X + 20.0),
                    si(DRAG_ROW_Y + 1.0),
                    si(CARD_W - 40.0),
                    si(30.0),
                    si(11.5),
                    true,
                    Align::Center,
                    tip_fg,
                    ui_font,
                );
            }

            stroke_line(
                pm,
                sc(CARD_X + 16.0),
                sc(CARD_Y + 268.0),
                sc(CARD_X + CARD_W - 16.0),
                sc(CARD_Y + 268.0),
                sc(1.0),
                Color::from_rgba8(234, 237, 243, 255),
                None,
            );

            // Ultra-compact 1x4 Lit/Unlit Icon Toggle Buttons ("游標" | "音效" | "常駐載入" | "骨架")
            let tb_w = (CARD_W - 50.0) / 4.0;
            let toggle_items = [
                (
                    PanelTarget::ToggleDot,
                    state.show_dot,
                    match state.lang {
                        Lang::ZhTw => "游標",
                        Lang::En => "Cursor",
                        Lang::Ja => "カーソル",
                    },
                ),
                (
                    PanelTarget::ToggleSound,
                    state.sound_enabled,
                    match state.lang {
                        Lang::ZhTw => "音效",
                        Lang::En => "Sound",
                        Lang::Ja => "効果音",
                    },
                ),
                (
                    PanelTarget::ToggleLoad,
                    state.manual_load,
                    match state.lang {
                        Lang::ZhTw => "常駐載入",
                        Lang::En => "Loading",
                        Lang::Ja => "常時読込",
                    },
                ),
                (
                    PanelTarget::ToggleBones,
                    state.show_bones,
                    match state.lang {
                        Lang::ZhTw => "骨架",
                        Lang::En => "Bones",
                        Lang::Ja => "ボーン",
                    },
                ),
            ];
            for (bi, (target, active, lbl)) in toggle_items.iter().enumerate() {
                let bx = CARD_X + 16.0 + bi as f32 * (tb_w + 6.0);
                let hovered = state.hover == *target;
                let bg = if *active {
                    if hovered {
                        Color::from_rgba8(253, 236, 198, 255)
                    } else {
                        Color::from_rgba8(254, 243, 216, 255)
                    }
                } else if hovered {
                    Color::from_rgba8(236, 240, 248, 255)
                } else {
                    Color::from_rgba8(244, 246, 251, 255)
                };
                fill_rrect(pm, sc(bx), sc(TOGGLE_BAR_Y), sc(tb_w), sc(TOGGLE_BAR_H), sc(11.0), bg);
                stroke_rrect(
                    pm,
                    sc(bx),
                    sc(TOGGLE_BAR_Y),
                    sc(tb_w),
                    sc(TOGGLE_BAR_H),
                    sc(11.0),
                    sc(if *active { 1.8 } else { 1.0 }),
                    if *active {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(224, 229, 238, 255)
                    },
                );

                let icx = sc(bx + tb_w * 0.5);
                let icy = sc(TOGGLE_BAR_Y + 16.5);
                let icol = if *active {
                    Color::from_rgba8(216, 134, 14, 255)
                } else {
                    Color::from_rgba8(146, 154, 170, 255)
                };
                match bi {
                    0 => {
                        // Cursor target dot icon
                        stroke_circle(pm, icx, icy, sc(5.8), sc(1.6), icol);
                        fill_circle(pm, icx, icy, sc(2.5), icol, None);
                    }
                    1 => {
                        // Speaker icon (with crisp soundwave when lit, muted slash when unlit)
                        fill_rrect(pm, icx - sc(6.2), icy - sc(2.8), sc(4.0), sc(5.6), sc(1.0), icol);
                        let mut pb = PathBuilder::new();
                        pb.move_to(icx - sc(2.4), icy - sc(2.8));
                        pb.line_to(icx + sc(2.0), icy - sc(6.0));
                        pb.line_to(icx + sc(2.0), icy + sc(6.0));
                        pb.line_to(icx - sc(2.4), icy + sc(2.8));
                        pb.close();
                        if let Some(p) = pb.finish() {
                            let mut pt = Paint::default();
                            pt.set_color(icol);
                            pt.anti_alias = true;
                            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                        }
                        if *active {
                            stroke_line(pm, icx + sc(4.5), icy - sc(2.6), icx + sc(5.6), icy, sc(1.5), icol, None);
                            stroke_line(pm, icx + sc(5.6), icy, icx + sc(4.5), icy + sc(2.6), sc(1.5), icol, None);
                        } else {
                            stroke_line(pm, icx + sc(4.2), icy - sc(2.4), icx + sc(7.4), icy + sc(2.4), sc(1.4), icol, None);
                            stroke_line(pm, icx + sc(7.4), icy - sc(2.4), icx + sc(4.2), icy + sc(2.4), sc(1.4), icol, None);
                        }
                    }
                    2 => {
                        // 6-spoke mini loading spinner icon
                        for k in 0..6 {
                            let a = k as f32 * (std::f32::consts::PI / 3.0);
                            stroke_line(
                                pm,
                                icx + a.cos() * sc(2.7),
                                icy + a.sin() * sc(2.7),
                                icx + a.cos() * sc(5.9),
                                icy + a.sin() * sc(5.9),
                                sc(1.5),
                                icol,
                                None,
                            );
                        }
                    }
                    _ => {
                        // Mini bone icon
                        stroke_line(pm, icx - sc(4.5), icy + sc(3.5), icx + sc(4.5), icy - sc(3.5), sc(2.0), icol, None);
                        fill_circle(pm, icx - sc(5.0), icy + sc(3.8), sc(2.0), icol, None);
                        fill_circle(pm, icx + sc(5.0), icy - sc(3.8), sc(2.0), icol, None);
                    }
                }
                draw_text(
                    pm,
                    lbl,
                    si(bx + 1.0),
                    si(TOGGLE_BAR_Y + 27.0),
                    si(tb_w - 2.0),
                    si(19.0),
                    si(11.5),
                    *active,
                    Align::Center,
                    if *active { (168, 102, 10, 255) } else { (92, 100, 116, 255) },
                    ui_font,
                );
            }
        }
        PanelTab::Style => {
            // Section 0: Clean Live Cat-Head Preview Banner (shows heterochromia L/R eyes + active slot hex + Sync Eyes)
            let pv_y = CARD_Y + 96.0;
            fill_rrect(
                pm,
                sc(CARD_X + 16.0),
                sc(pv_y),
                sc(CARD_W - 32.0),
                sc(64.0),
                sc(12.0),
                Color::from_rgba8(250, 248, 242, 255),
            );
            stroke_rrect(
                pm,
                sc(CARD_X + 16.0),
                sc(pv_y),
                sc(CARD_W - 32.0),
                sc(64.0),
                sc(12.0),
                sc(1.0),
                Color::from_rgba8(236, 224, 200, 255),
            );
            draw_live_appearance_avatar(
                pm,
                sc(CARD_X + 52.0),
                sc(pv_y + 32.0),
                state.coat,
                &state.appearance,
                d,
            );
            let pv_hdr = match state.lang {
                Lang::ZhTw => format!("即時預覽 · {}", coat_label(state.coat, state.lang)),
                Lang::En => format!("Preview · {}", coat_label(state.coat, state.lang)),
                Lang::Ja => format!("プレビュー · {}", coat_label(state.coat, state.lang)),
            };
            draw_text(
                pm,
                &pv_hdr,
                si(CARD_X + 86.0),
                si(pv_y + 8.0),
                si(CARD_W - 110.0),
                si(18.0),
                si(12.0),
                true,
                Align::Left,
                (148, 108, 42, 255),
                ui_font,
            );
            let cur_slot_rgb = hsv_to_rgb(state.hsv.0, state.hsv.1, state.hsv.2);
            let slot_hex = format!(
                "{} #{:02X}{:02X}{:02X}",
                color_slot_label(state.active_slot, state.lang),
                cur_slot_rgb[0],
                cur_slot_rgb[1],
                cur_slot_rgb[2]
            );
            fill_circle(
                pm,
                sc(CARD_X + 93.0),
                sc(pv_y + 41.0),
                sc(5.2),
                Color::from_rgba8(cur_slot_rgb[0], cur_slot_rgb[1], cur_slot_rgb[2], 255),
                None,
            );
            stroke_circle(
                pm,
                sc(CARD_X + 93.0),
                sc(pv_y + 41.0),
                sc(5.2),
                sc(1.0),
                Color::from_rgba8(170, 166, 158, 255),
            );
            draw_text(
                pm,
                &slot_hex,
                si(CARD_X + 103.0),
                si(pv_y + 31.0),
                si(126.0),
                si(20.0),
                si(11.5),
                false,
                Align::Left,
                (76, 82, 96, 255),
                ui_font,
            );
            // Compact 1-click "Sync Eyes" button (matches both eyes to current eye color!)
            let sync_x = CARD_X + CARD_W - 96.0;
            let sync_y = CARD_Y + 126.0;
            let sync_bg = if state.hover == PanelTarget::SyncEyesBtn {
                Color::from_rgba8(254, 240, 208, 255)
            } else {
                Color::WHITE
            };
            fill_rrect(pm, sc(sync_x), sc(sync_y), sc(72.0), sc(22.0), sc(11.0), sync_bg);
            stroke_rrect(
                pm,
                sc(sync_x),
                sc(sync_y),
                sc(72.0),
                sc(22.0),
                sc(11.0),
                sc(1.0),
                Color::from_rgba8(226, 206, 170, 255),
            );
            draw_text(
                pm,
                match state.lang {
                    Lang::ZhTw => "雙眼同色",
                    Lang::En => "Sync Eyes",
                    Lang::Ja => "両目統一",
                },
                si(sync_x),
                si(sync_y),
                si(72.0),
                si(22.0),
                si(11.0),
                true,
                Align::Center,
                (162, 102, 16, 255),
                ui_font,
            );

            // Section A: 2-Parameter Eye Style Controls (Shape: Oval | Circle  +  Fill: Hollow | Filled)
            let grp_w = (CARD_W - 40.0) * 0.5; // 144.0 each
            let btn_w = (grp_w - 8.0) * 0.5;   // 68.0 each
            let ey = CARD_Y + 166.0;
            let draw_eye_glyph = |pm: &mut Pixmap, px: f32, py: f32, sh: EyeShape, fl: EyeFill, active: bool| {
                let (rx, ry) = match sh {
                    EyeShape::Elliptic => (sc(3.4), sc(4.9)),
                    EyeShape::Circle => (sc(4.3), sc(4.3)),
                };
                let ring_col = if active {
                    Color::from_rgba8(224, 152, 24, 255)
                } else {
                    Color::from_rgba8(122, 130, 146, 255)
                };
                let fill_col = if active {
                    Color::from_rgba8(28, 32, 42, 255)
                } else {
                    Color::from_rgba8(110, 118, 134, 255)
                };
                if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
                    let xf = Transform::from_scale(rx, ry).post_translate(px, py);
                    match fl {
                        EyeFill::Hollow => {
                            let mut pt = Paint::default();
                            pt.set_color(Color::from_rgba8(24, 26, 32, if active { 235 } else { 145 }));
                            pt.anti_alias = true;
                            pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                            let mut sp = Paint::default();
                            sp.set_color(ring_col);
                            sp.anti_alias = true;
                            let st = Stroke { width: sc(1.6) / ry, ..Stroke::default() };
                            pm.stroke_path(&p, &sp, &st, xf, None);
                        }
                        EyeFill::Filled => {
                            let mut pt = Paint::default();
                            pt.set_color(fill_col);
                            pt.anti_alias = true;
                            pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                        }
                    }
                }
            };

            // Group 1 (Left): Eye Shape — Elliptic | Circle
            let sh_gx = CARD_X + 16.0;
            fill_rrect(pm, sc(sh_gx), sc(ey), sc(grp_w), sc(40.0), sc(11.0), Color::from_rgba8(239, 242, 248, 255));
            for (idx, &sh) in ALL_EYE_SHAPES.iter().enumerate() {
                let bx = sh_gx + 3.0 + idx as f32 * (btn_w + 2.0);
                let by = ey + 2.5;
                let selected = state.appearance.eye_style.shape == sh;
                let hovered = state.hover == PanelTarget::EyeShapeBtn(sh);
                if selected {
                    fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), Color::from_rgba8(255, 252, 244, 255));
                    stroke_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), sc(1.7), Color::from_rgba8(232, 158, 32, 255));
                } else if hovered {
                    fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), Color::from_rgba8(248, 250, 254, 255));
                }
                let ecx = sc(bx + btn_w * 0.5);
                let ecy = sc(by + 11.5);
                draw_eye_glyph(pm, ecx, ecy, sh, state.appearance.eye_style.fill, selected);
                draw_text(
                    pm,
                    eye_shape_label(sh, state.lang),
                    si(bx),
                    si(by + 18.0),
                    si(btn_w),
                    si(16.0),
                    si(11.5),
                    selected,
                    Align::Center,
                    if selected { (172, 106, 12, 255) } else { (78, 86, 102, 255) },
                    ui_font,
                );
            }

            // Group 2 (Right): Eye Fill — Hollow | Filled
            let fl_gx = CARD_X + 16.0 + grp_w + 8.0;
            fill_rrect(pm, sc(fl_gx), sc(ey), sc(grp_w), sc(40.0), sc(11.0), Color::from_rgba8(239, 242, 248, 255));
            for (idx, &fl) in ALL_EYE_FILLS.iter().enumerate() {
                let bx = fl_gx + 3.0 + idx as f32 * (btn_w + 2.0);
                let by = ey + 2.5;
                let selected = state.appearance.eye_style.fill == fl;
                let hovered = state.hover == PanelTarget::EyeFillBtn(fl);
                if selected {
                    fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), Color::from_rgba8(255, 252, 244, 255));
                    stroke_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), sc(1.7), Color::from_rgba8(232, 158, 32, 255));
                } else if hovered {
                    fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(35.0), sc(9.0), Color::from_rgba8(248, 250, 254, 255));
                }
                let ecx = sc(bx + btn_w * 0.5);
                let ecy = sc(by + 11.5);
                draw_eye_glyph(pm, ecx, ecy, state.appearance.eye_style.shape, fl, selected);
                draw_text(
                    pm,
                    eye_fill_label(fl, state.lang),
                    si(bx),
                    si(by + 18.0),
                    si(btn_w),
                    si(16.0),
                    si(11.5),
                    selected,
                    Align::Center,
                    if selected { (172, 106, 12, 255) } else { (78, 86, 102, 255) },
                    ui_font,
                );
            }

            // Section B: 5 Color Slot Selector Pills (Fur / Stripe / Bib / L Eye / R Eye)
            let sw = (CARD_W - 52.0) / 5.0;
            for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sw + 5.0);
                let sy = CARD_Y + 212.0;
                let active = state.active_slot == slot;
                let hovered = state.hover == PanelTarget::ColorSlotBtn(slot);
                let bg = if active {
                    Color::from_rgba8(32, 36, 46, 255)
                } else if hovered {
                    Color::from_rgba8(232, 236, 244, 255)
                } else {
                    Color::from_rgba8(241, 243, 248, 255)
                };
                fill_rrect(pm, sc(sx), sc(sy), sc(sw), sc(26.0), sc(8.5), bg);
                let slot_rgb = state
                    .appearance
                    .colors
                    .get(slot)
                    .unwrap_or_else(|| default_slot_rgb(state.coat, slot));
                fill_circle(
                    pm,
                    sc(sx + 10.0),
                    sc(sy + 13.0),
                    sc(4.0),
                    Color::from_rgba8(slot_rgb[0], slot_rgb[1], slot_rgb[2], 255),
                    None,
                );
                stroke_circle(
                    pm,
                    sc(sx + 10.0),
                    sc(sy + 13.0),
                    sc(4.0),
                    sc(0.95),
                    if active { Color::WHITE } else { Color::from_rgba8(180, 186, 198, 255) },
                );
                draw_text(
                    pm,
                    color_slot_label(slot, state.lang),
                    si(sx + 15.0),
                    si(sy),
                    si(sw - 17.0),
                    si(26.0),
                    si(11.0),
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
                    stroke_circle(pm, sc(cx), sc(cy), sc(11.8), sc(2.0), Color::from_rgba8(232, 158, 32, 255));
                } else if hovered {
                    fill_circle(pm, sc(cx), sc(cy), sc(12.0), Color::from_rgba8(140, 150, 170, 40), None);
                }
                fill_circle(pm, sc(cx), sc(cy), sc(9.6), Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255), None);
                stroke_circle(pm, sc(cx), sc(cy), sc(9.6), sc(1.0), Color::from_rgba8(196, 202, 214, 255));
            }

            // Section D: Smooth Live HSV Sliders (H rainbow / S sat / V bright)
            let (h, s_val, v_val) = state.hsv;
            let slider_specs = [
                ("H", HSV_H_Y, h / 360.0, PanelTarget::HueSlider, DragMode::Hue),
                ("S", HSV_S_Y, s_val, PanelTarget::SatSlider, DragMode::Sat),
                ("V", HSV_V_Y, v_val, PanelTarget::ValSlider, DragMode::Val),
            ];
            for (lbl, sy, t_norm, target, dmode) in slider_specs {
                draw_text(pm, lbl, si(CARD_X + 16.0), si(sy - 9.0), si(22.0), si(18.0), si(12.0), true, Align::Center, ink_sub, FontFamily::SegoeUi);
                match dmode {
                    DragMode::Hue => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.5), |t| hsv_to_rgb(t * 360.0, 0.90, 0.96)),
                    DragMode::Sat => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.5), |t| hsv_to_rgb(h, t, v_val.max(0.25))),
                    _ => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.5), |t| hsv_to_rgb(h, s_val, t)),
                }
                let kx = HSV_X0 + t_norm.clamp(0.0, 1.0) * (HSV_X1 - HSV_X0);
                let kr = if state.drag == dmode || state.hover == target { 7.8 } else { 7.2 };
                fill_circle(pm, sc(kx), sc(sy + 1.0), sc(kr + 0.9), Color::from_rgba8(0, 0, 0, 38), None);
                fill_circle(pm, sc(kx), sc(sy), sc(kr), Color::from_rgba8(active_rgb[0], active_rgb[1], active_rgb[2], 255), None);
                stroke_circle(pm, sc(kx), sc(sy), sc(kr), sc(1.9), Color::WHITE);
                stroke_circle(pm, sc(kx), sc(sy), sc(kr + 0.8), sc(0.85), Color::from_rgba8(150, 158, 174, 255));
            }

            // Section E: Preset Action Buttons (Save / Apply / Reset)
            let pw = (CARD_W - 48.0) / 3.0;
            let py = CARD_Y + 366.0;
            let has_preset = state.appearance.saved_preset.is_some();

            let save_bg = if state.hover == PanelTarget::SavePresetBtn {
                Color::from_rgba8(224, 150, 26, 255)
            } else {
                Color::from_rgba8(236, 162, 36, 255)
            };
            fill_rrect(pm, sc(CARD_X + 16.0), sc(py), sc(pw), sc(30.0), sc(9.0), save_bg);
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
                si(30.0),
                si(12.5),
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
            fill_rrect(pm, sc(apply_x), sc(py), sc(pw), sc(30.0), sc(9.0), apply_bg);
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
                si(30.0),
                si(12.5),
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
            fill_rrect(pm, sc(reset_x), sc(py), sc(pw), sc(30.0), sc(9.0), reset_bg);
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
                si(30.0),
                si(12.5),
                true,
                Align::Center,
                (72, 78, 92, 255),
                ui_font,
            );
        }
    }

    // 6. Shared Footer: Pause / Resume & Exit Buttons
    let footer_y = footer_y_for(state.tab);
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
    fill_rrect(pm, sc(CARD_X + 16.0), sc(footer_y), sc(btn_w), sc(btn_h), sc(12.0), pause_bg);
    let pause_txt = match (state.paused, state.lang) {
        (false, Lang::ZhTw) => "暫停夥伴",
        (true, Lang::ZhTw) => "繼續顯示",
        (false, Lang::En) => "Pause",
        (true, Lang::En) => "Resume",
        (false, Lang::Ja) => "一時停止",
        (true, Lang::Ja) => "再開する",
    };
    let pause_fg = if state.paused { (255, 255, 255, 255) } else { (38, 42, 52, 255) };
    draw_text(
        pm,
        pause_txt,
        si(CARD_X + 16.0),
        si(footer_y),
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
    fill_rrect(pm, sc(exit_x), sc(footer_y), sc(btn_w), sc(btn_h), sc(12.0), exit_bg);
    let exit_txt = match state.lang {
        Lang::ZhTw => "結束程式",
        Lang::En => "Exit",
        Lang::Ja => "終了する",
    };
    draw_text(
        pm,
        exit_txt,
        si(exit_x),
        si(footer_y),
        si(btn_w),
        si(btn_h),
        si(15.0),
        true,
        Align::Center,
        (194, 52, 52, 255),
        ui_font,
    );

    // 7. Overflowing Pie-Wedge Radial Style Wheel (separated cleanly into sections by lines — NO circle buttons!)
    if let Some(wheel_sp) = state.radial_species {
        use std::f32::consts::PI;
        let count = species_style_count(wheel_sp);
        if count > 1 {
            let (wx, wy, outer_r, orbit_r, hub_r) = radial_wheel_geom(wheel_sp);
            let sector = (2.0 * PI) / count as f32;
            let start_ang = -PI * 0.5;

            // Multi-layer soft floating elevation shadow (casts cleanly outside the card!)
            for i in 0..8 {
                let t = i as f32 / 7.0;
                let a = ((1.0 - t) * 20.0 + 3.0) as u8;
                fill_circle(
                    pm,
                    sc(wx),
                    sc(wy + 3.0),
                    sc(outer_r + 1.5 + t * 10.5),
                    Color::from_rgba8(14, 18, 30, a),
                    None,
                );
            }

            // Solid frosted white wheel base
            fill_circle(pm, sc(wx), sc(wy), sc(outer_r), Color::from_rgba8(252, 253, 255, 252), None);

            // Highlight selected & hovered pie-wedge sections cleanly!
            let mut hub_label = match wheel_sp {
                SpeciesKind::Cat => coat_label(state.coat, state.lang),
                SpeciesKind::Shark => shark_variant_label(state.shark_variant, state.lang),
                SpeciesKind::Sparrow => sparrow_variant_label(state.sparrow_variant, state.lang),
                SpeciesKind::RedPanda => species_label(wheel_sp, state.lang),
            };

            for k in 0..count {
                let mid_ang = start_ang + k as f32 * sector;
                let a0 = mid_ang - sector * 0.5;
                let a1 = mid_ang + sector * 0.5;
                let (is_sel, is_hov, lbl) = match wheel_sp {
                    SpeciesKind::Cat => {
                        let c = ALL_COATS[k];
                        (state.coat == c, state.hover == PanelTarget::Coat(c), coat_label(c, state.lang))
                    }
                    SpeciesKind::Shark => {
                        let sv = ALL_SHARK_VARIANTS[k];
                        (
                            state.shark_variant == sv,
                            state.hover == PanelTarget::SharkVariantBtn(sv),
                            shark_variant_label(sv, state.lang),
                        )
                    }
                    SpeciesKind::Sparrow => {
                        let bv = ALL_SPARROW_VARIANTS[k];
                        (
                            state.sparrow_variant == bv,
                            state.hover == PanelTarget::SparrowVariantBtn(bv),
                            sparrow_variant_label(bv, state.lang),
                        )
                    }
                    SpeciesKind::RedPanda => (false, false, ""),
                };
                if is_hov {
                    hub_label = lbl;
                }
                if is_hov {
                    fill_annular_sector(
                        pm,
                        sc(wx),
                        sc(wy),
                        sc(hub_r),
                        sc(outer_r - 0.5),
                        a0,
                        a1,
                        Color::from_rgba8(254, 236, 198, 255),
                    );
                    stroke_arc(
                        pm,
                        sc(wx),
                        sc(wy),
                        sc(outer_r - 1.4),
                        a0 + 0.04,
                        a1 - 0.04,
                        sc(2.8),
                        Color::from_rgba8(232, 158, 32, 255),
                    );
                } else if is_sel {
                    fill_annular_sector(
                        pm,
                        sc(wx),
                        sc(wy),
                        sc(hub_r),
                        sc(outer_r - 0.5),
                        a0,
                        a1,
                        Color::from_rgba8(254, 246, 228, 255),
                    );
                    stroke_arc(
                        pm,
                        sc(wx),
                        sc(wy),
                        sc(outer_r - 1.4),
                        a0 + 0.05,
                        a1 - 0.05,
                        sc(2.2),
                        Color::from_rgba8(236, 174, 58, 235),
                    );
                }
            }

            // Outer wheel border + crisp radial divider lines separating every section!
            stroke_circle(pm, sc(wx), sc(wy), sc(outer_r), sc(1.4), Color::from_rgba8(210, 218, 232, 255));
            for k in 0..count {
                let sep_ang = start_ang + (k as f32 + 0.5) * sector;
                stroke_line(
                    pm,
                    sc(wx + sep_ang.cos() * hub_r),
                    sc(wy + sep_ang.sin() * hub_r),
                    sc(wx + sep_ang.cos() * outer_r),
                    sc(wy + sep_ang.sin() * outer_r),
                    sc(1.15),
                    Color::from_rgba8(218, 224, 236, 255),
                    None,
                );
            }

            // Draw bare floating vector avatars centered cleanly in each pie wedge (subtle pop on hover!)
            for k in 0..count {
                let mid_ang = start_ang + k as f32 * sector;
                let ix = wx + mid_ang.cos() * orbit_r;
                let iy = wy + mid_ang.sin() * orbit_r;
                match wheel_sp {
                    SpeciesKind::Cat => {
                        let c = ALL_COATS[k];
                        let pop = if state.hover == PanelTarget::Coat(c) { 1.14 } else { 1.04 };
                        draw_coat_avatar(pm, sc(ix), sc(iy), c, d * pop);
                    }
                    SpeciesKind::Shark => {
                        let sv = ALL_SHARK_VARIANTS[k];
                        let pop = if state.hover == PanelTarget::SharkVariantBtn(sv) { 1.14 } else { 1.04 };
                        draw_shark_variant_avatar(pm, sc(ix), sc(iy), sv, d * pop);
                    }
                    SpeciesKind::Sparrow => {
                        let bv = ALL_SPARROW_VARIANTS[k];
                        let pop = if state.hover == PanelTarget::SparrowVariantBtn(bv) { 1.16 } else { 1.04 };
                        draw_sparrow_variant_avatar(pm, sc(ix), sc(iy), bv, d * pop);
                    }
                    SpeciesKind::RedPanda => {}
                }
            }

            // Center Hub: species mini-icon + hovered/active variant name!
            let hub_bg = if state.hover == PanelTarget::RadialHub {
                Color::from_rgba8(254, 240, 208, 255)
            } else {
                Color::from_rgba8(255, 251, 242, 255)
            };
            fill_circle(pm, sc(wx), sc(wy), sc(hub_r), hub_bg, None);
            stroke_circle(pm, sc(wx), sc(wy), sc(hub_r), sc(1.6), Color::from_rgba8(232, 158, 32, 255));
            draw_species_mini_icon(pm, sc(wx), sc(wy - 8.5), wheel_sp, d * 0.90);
            let hub_font_px = if hub_label.chars().count() >= 6 {
                8.4
            } else if hub_label.chars().count() >= 5 {
                9.0
            } else {
                10.0
            };
            draw_text(
                pm,
                hub_label,
                si(wx - hub_r + 3.0),
                si(wy + 2.5),
                si((hub_r - 3.0) * 2.0),
                si(18.0),
                si(hub_font_px),
                true,
                Align::Center,
                (162, 98, 12, 255),
                ui_font,
            );
        }
    }

    // 8. Floating Language Dropdown Popover (drawn LAST so it sits cleanly above all panel elements)
    if state.lang_menu_open {
        let menu_h = ALL_LANGS.len() as f32 * LANG_OPT_H + 8.0;
        for i in 0..5 {
            let t = i as f32 / 4.0;
            let pad = 1.0 + t * 5.5;
            let a = ((1.0 - t) * 20.0 + 3.0) as u8;
            fill_rrect(
                pm,
                sc(LANG_MENU_X - pad * 0.4),
                sc(LANG_MENU_Y + 2.0 - pad * 0.2),
                sc(LANG_MENU_W + pad * 0.8),
                sc(menu_h + pad * 0.8),
                sc(12.0 + pad * 0.3),
                Color::from_rgba8(16, 20, 32, a),
            );
        }
        fill_rrect(
            pm,
            sc(LANG_MENU_X),
            sc(LANG_MENU_Y),
            sc(LANG_MENU_W),
            sc(menu_h),
            sc(12.0),
            Color::from_rgba8(255, 255, 255, 255),
        );
        stroke_rrect(
            pm,
            sc(LANG_MENU_X),
            sc(LANG_MENU_Y),
            sc(LANG_MENU_W),
            sc(menu_h),
            sc(12.0),
            sc(1.1),
            Color::from_rgba8(210, 216, 228, 255),
        );

        for (idx, &lang) in ALL_LANGS.iter().enumerate() {
            let oy = LANG_MENU_Y + 4.0 + idx as f32 * LANG_OPT_H;
            let active = state.lang == lang;
            let hovered = state.hover == PanelTarget::LangOption(lang);
            if active {
                fill_rrect(
                    pm,
                    sc(LANG_MENU_X + 4.0),
                    sc(oy + 1.0),
                    sc(LANG_MENU_W - 8.0),
                    sc(LANG_OPT_H - 2.0),
                    sc(8.0),
                    Color::from_rgba8(254, 246, 228, 255),
                );
            } else if hovered {
                fill_rrect(
                    pm,
                    sc(LANG_MENU_X + 4.0),
                    sc(oy + 1.0),
                    sc(LANG_MENU_W - 8.0),
                    sc(LANG_OPT_H - 2.0),
                    sc(8.0),
                    Color::from_rgba8(242, 245, 250, 255),
                );
            }
            if active {
                fill_circle(
                    pm,
                    sc(LANG_MENU_X + 14.0),
                    sc(oy + LANG_OPT_H * 0.5),
                    sc(3.2),
                    Color::from_rgba8(232, 158, 32, 255),
                    None,
                );
            }
            let (opt_lbl, opt_font) = match lang {
                Lang::ZhTw => ("繁體中文", FontFamily::JhengHei),
                Lang::En => ("English", FontFamily::SegoeUi),
                Lang::Ja => ("日本語", FontFamily::YuGothic),
            };
            draw_text(
                pm,
                opt_lbl,
                si(LANG_MENU_X + 22.0),
                si(oy),
                si(LANG_MENU_W - 28.0),
                si(LANG_OPT_H),
                si(13.0),
                active,
                Align::Left,
                if active { (172, 106, 12, 255) } else { (44, 50, 64, 255) },
                opt_font,
            );
        }
    }
}


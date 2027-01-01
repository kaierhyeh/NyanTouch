use crate::render::default_slot_rgb;
use crate::species::appearance::{
    rgb_to_hsv, AppearanceConfig, ColorSlot, EyeFill, EyeShape,
};
use crate::species::cat::{Coat, DragStyle};
use crate::species::shark::{SharkVariant, ALL_SHARK_VARIANTS};
use crate::species::sparrow::{SparrowVariant, ALL_SPARROW_VARIANTS};
use crate::species::{SpeciesKind, ALL_SPECIES};

mod avatars;
mod draw;
mod i18n;
mod overlays;
mod render;
mod render_style;

pub use render::render_panel;

/// Base logical dimensions (at 96 DPI / 100% scaling), auto-scaled by `dpi_scale` on HiDPI displays.
/// Includes generous left/right transparent margins (`CARD_X = 82`) so overflowing radial style wheels
/// can expand freely beyond the visible white card borders with zero clipping!
pub const PANEL_W: u32 = 492;
pub const PANEL_H: u32 = 496;

pub const SCALE_MIN: f32 = 0.60;
pub const SCALE_MAX: f32 = 1.70;
/// Typed custom scale range when clicking the `%` badge (exact 20% tiny up to 1500% full-screen giant!).
pub const SCALE_CUSTOM_MIN: f32 = 0.20 * crate::species::cat::SCALE_LARGE;
pub const SCALE_CUSTOM_MAX: f32 = 15.0 * crate::species::cat::SCALE_LARGE;

pub const CARD_X: f32 = 82.0;
pub const CARD_Y: f32 = 10.0;
pub const CARD_W: f32 = 328.0;
pub(super) const CARD_H_GENERAL: f32 = 406.0;
pub(super) const CARD_H_STYLE: f32 = 472.0;
pub(super) const CARD_R: f32 = 18.0;

pub fn card_height_for(tab: PanelTab) -> f32 {
    match tab {
        PanelTab::General => CARD_H_GENERAL,
        PanelTab::Style => CARD_H_STYLE,
    }
}

pub(super) fn footer_y_for(tab: PanelTab) -> f32 {
    match tab {
        PanelTab::General => CARD_Y + 340.0,
        PanelTab::Style => CARD_Y + 404.0,
    }
}

// Tab switcher bar
pub(super) const TAB_Y: f32 = CARD_Y + 58.0;
pub(super) const TAB_H: f32 = 32.0;

// Compact General tab layout (unified across all 4 species — zero height jumping!)
pub(super) const SPECIES_ROW_Y: f32 = CARD_Y + 118.0;
pub(super) const SPECIES_ROW_H: f32 = 46.0;
pub(super) const SIZE_HDR_Y: f32 = CARD_Y + 176.0;
pub(super) const SLIDER_X0: f32 = CARD_X + 24.0;
pub(super) const SLIDER_X1: f32 = CARD_X + CARD_W - 24.0;
pub(super) const SLIDER_Y_GEN: f32 = CARD_Y + 208.0;
pub(super) const DRAG_ROW_Y: f32 = CARD_Y + 230.0;
pub(super) const TOGGLE_BAR_Y: f32 = CARD_Y + 276.0;
pub(super) const TOGGLE_BAR_H: f32 = 48.0;

// Style tab layout (HSV sliders)
pub(super) const HSV_X0: f32 = CARD_X + 46.0;
pub(super) const HSV_X1: f32 = CARD_X + CARD_W - 24.0;
pub(super) const HSV_H_Y: f32 = CARD_Y + 314.0;
pub(super) const HSV_S_Y: f32 = CARD_Y + 334.0;
pub(super) const HSV_V_Y: f32 = CARD_Y + 354.0;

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
    FeedbackBtn,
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
    ToggleSticker,
    ToggleVelvet,
    ToggleFelt,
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
    /// Pop-out spring animation progress (`0.0` at center -> `1.0` full open with overshoot).
    pub radial_anim: f32,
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
        let pct = ((self.scale / crate::species::cat::SCALE_LARGE) * 100.0).round() as i32;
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
        let new_scale = ((parsed / 100.0) * crate::species::cat::SCALE_LARGE).clamp(SCALE_CUSTOM_MIN, SCALE_CUSTOM_MAX);
        self.scale = new_scale;
        Some(new_scale)
    }

    pub fn cancel_size_edit(&mut self) {
        self.editing_size = false;
    }
}

pub const ALL_LANGS: [Lang; 3] = [Lang::ZhTw, Lang::En, Lang::Ja];

pub(super) const LANG_BTN_W: f32 = 76.0;
pub(super) const LANG_BTN_X: f32 = CARD_X + CARD_W - 92.0;
pub(super) const LANG_BTN_Y: f32 = CARD_Y + 15.0;
pub(super) const LANG_BTN_H: f32 = 30.0;
pub(super) const FEEDBACK_BTN_W: f32 = 66.0;
pub(super) const FEEDBACK_BTN_X: f32 = LANG_BTN_X - FEEDBACK_BTN_W - 6.0;
pub(super) const FEEDBACK_BTN_Y: f32 = LANG_BTN_Y;
pub(super) const FEEDBACK_BTN_H: f32 = LANG_BTN_H;
pub(super) const LANG_MENU_W: f32 = 108.0;
pub(super) const LANG_MENU_X: f32 = CARD_X + CARD_W - 124.0;
pub(super) const LANG_MENU_Y: f32 = LANG_BTN_Y + LANG_BTN_H + 5.0;
pub(super) const LANG_OPT_H: f32 = 30.0;

pub const ALL_COATS: [Coat; 6] = [
    Coat::Black,
    Coat::Orange,
    Coat::Bengal,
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
pub(super) fn radial_wheel_geom(sp: SpeciesKind) -> (f32, f32, f32, f32, f32) {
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

pub(super) fn swatch_center(idx: usize) -> (f32, f32) {
    let col = idx % 6;
    let row = idx / 6;
    let spacing = (CARD_W - 64.0) / 5.0;
    (
        CARD_X + 32.0 + spacing * col as f32,
        CARD_Y + 266.0 + row as f32 * 24.0,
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

    // Header feedback & language dropdown trigger pills
    if rect_contains(FEEDBACK_BTN_X, FEEDBACK_BTN_Y, FEEDBACK_BTN_W, FEEDBACK_BTN_H, x, y) {
        return PanelTarget::FeedbackBtn;
    }
    if rect_contains(LANG_BTN_X, LANG_BTN_Y, LANG_BTN_W, LANG_BTN_H, x, y) {
        return PanelTarget::LangBtn;
    }

    // Draggable header bar (left of feedback pill, above segmented tab bar)
    if rect_contains(CARD_X + 6.0, CARD_Y + 2.0, FEEDBACK_BTN_X - CARD_X - 10.0, TAB_Y - CARD_Y - 6.0, x, y) {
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
            if rect_contains(CARD_X + CARD_W - 96.0, CARD_Y + 120.0, 72.0, 22.0, x, y) {
                return PanelTarget::SyncEyesBtn;
            }
            let tw = (CARD_W - 44.0) / 3.0;
            for (idx, target) in [
                PanelTarget::ToggleSticker,
                PanelTarget::ToggleVelvet,
                PanelTarget::ToggleFelt,
            ]
            .iter()
            .enumerate()
            {
                let tx = CARD_X + 16.0 + idx as f32 * (tw + 6.0);
                if rect_contains(tx, CARD_Y + 154.0, tw, 25.0, x, y) {
                    return *target;
                }
            }
            let grp_w = (CARD_W - 40.0) * 0.5;
            let btn_w = (grp_w - 8.0) * 0.5;
            for (idx, &sh) in ALL_EYE_SHAPES.iter().enumerate() {
                let bx = CARD_X + 16.0 + 3.0 + idx as f32 * (btn_w + 2.0);
                if rect_contains(bx, CARD_Y + 185.0, btn_w, 34.0, x, y) {
                    return PanelTarget::EyeShapeBtn(sh);
                }
            }
            let fill_gx = CARD_X + 16.0 + grp_w + 8.0;
            for (idx, &fl) in ALL_EYE_FILLS.iter().enumerate() {
                let bx = fill_gx + 3.0 + idx as f32 * (btn_w + 2.0);
                if rect_contains(bx, CARD_Y + 185.0, btn_w, 34.0, x, y) {
                    return PanelTarget::EyeFillBtn(fl);
                }
            }
            let sw = (CARD_W - 52.0) / 5.0;
            for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
                let sx = CARD_X + 16.0 + idx as f32 * (sw + 5.0);
                if rect_contains(sx, CARD_Y + 225.0, sw, 25.0, x, y) {
                    return PanelTarget::ColorSlotBtn(slot);
                }
            }
            for idx in 0..QUICK_SWATCHES.len() {
                let (cx, cy) = swatch_center(idx);
                if (x - cx).hypot(y - cy) <= 11.5 {
                    return PanelTarget::Swatch(idx);
                }
            }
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
            let pw = (CARD_W - 48.0) / 3.0;
            let py = CARD_Y + 368.0;
            if rect_contains(CARD_X + 16.0, py, pw, 28.0, x, y) {
                return PanelTarget::SavePresetBtn;
            }
            if rect_contains(CARD_X + 24.0 + pw, py, pw, 28.0, x, y) {
                return PanelTarget::ApplyPresetBtn;
            }
            if rect_contains(CARD_X + 32.0 + pw * 2.0, py, pw, 28.0, x, y) {
                return PanelTarget::ResetColorsBtn;
            }
        }
    }

    PanelTarget::None
}


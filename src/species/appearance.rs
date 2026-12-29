/// Eye shape parameter: vertical elliptic/oval vs round circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EyeShape {
    #[default]
    Elliptic,
    Circle,
}

/// Eye fill parameter: hollow colored ring vs solid filled eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EyeFill {
    #[default]
    Hollow,
    Filled,
}

/// Selectable eye rendering style composed of two independent parameters (`shape` × `fill`),
/// offering 4 freely combinable styles (`Hollow/Filled` × `Elliptic/Circle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EyeStyle {
    pub shape: EyeShape,
    pub fill: EyeFill,
}

impl EyeStyle {
    pub const HOLLOW_OVAL: Self = Self { shape: EyeShape::Elliptic, fill: EyeFill::Hollow };
    pub const FILLED_OVAL: Self = Self { shape: EyeShape::Elliptic, fill: EyeFill::Filled };
    pub const HOLLOW_CIRCLE: Self = Self { shape: EyeShape::Circle, fill: EyeFill::Hollow };
    pub const FILLED_CIRCLE: Self = Self { shape: EyeShape::Circle, fill: EyeFill::Filled };
}

/// Editable color channels in the Appearance customizer (including independent Left & Right eyes!).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSlot {
    Fur,
    Stripe,
    Bib,
    EyeL,
    EyeR,
}

/// Optional RGB overrides for fur, markings/stripes, chest bib, and independent left/right eyes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomColors {
    pub fur: Option<[u8; 3]>,
    pub stripe: Option<[u8; 3]>,
    pub bib: Option<[u8; 3]>,
    pub eye_l: Option<[u8; 3]>,
    pub eye_r: Option<[u8; 3]>,
}

impl CustomColors {
    pub fn get(&self, slot: ColorSlot) -> Option<[u8; 3]> {
        match slot {
            ColorSlot::Fur => self.fur,
            ColorSlot::Stripe => self.stripe,
            ColorSlot::Bib => self.bib,
            ColorSlot::EyeL => self.eye_l,
            ColorSlot::EyeR => self.eye_r,
        }
    }

    pub fn set(&mut self, slot: ColorSlot, rgb: Option<[u8; 3]>) {
        match slot {
            ColorSlot::Fur => self.fur = rgb,
            ColorSlot::Stripe => self.stripe = rgb,
            ColorSlot::Bib => self.bib = rgb,
            ColorSlot::EyeL => self.eye_l = rgb,
            ColorSlot::EyeR => self.eye_r = rgb,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.fur.is_none()
            && self.stripe.is_none()
            && self.bib.is_none()
            && self.eye_l.is_none()
            && self.eye_r.is_none()
    }
}

/// User-saved custom appearance snapshot (persisted optionally in local settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedCustomPreset {
    pub eye_style: EyeStyle,
    pub colors: CustomColors,
    pub sticker_border: bool,
    pub velvet_shading: bool,
    pub wool_felt: bool,
}

/// Active appearance customization state attached to a companion.
/// Texture layers (`sticker_border`, `velvet_shading`, `wool_felt`) are independently combinable!
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppearanceConfig {
    pub eye_style: EyeStyle,
    pub colors: CustomColors,
    /// Die-cut outer sticker border (default `true`).
    pub sticker_border: bool,
    /// Smooth 3D volumetric Gaussian velvet light/rim shading (default `true`).
    pub velvet_shading: bool,
    /// Subtle cat-local-anchored wool-felt micro-fur texture (default `false`).
    pub wool_felt: bool,
    pub saved_preset: Option<SavedCustomPreset>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            eye_style: EyeStyle::default(),
            colors: CustomColors::default(),
            sticker_border: true,
            velvet_shading: true,
            wool_felt: false,
            saved_preset: None,
        }
    }
}

impl AppearanceConfig {
    pub fn reset_colors(&mut self) {
        self.colors = CustomColors::default();
    }

    pub fn save_current_as_preset(&mut self) {
        self.saved_preset = Some(SavedCustomPreset {
            eye_style: self.eye_style,
            colors: self.colors,
            sticker_border: self.sticker_border,
            velvet_shading: self.velvet_shading,
            wool_felt: self.wool_felt,
        });
    }

    pub fn apply_saved_preset(&mut self) -> bool {
        if let Some(p) = self.saved_preset {
            self.eye_style = p.eye_style;
            self.colors = p.colors;
            self.sticker_border = p.sticker_border;
            self.velvet_shading = p.velvet_shading;
            self.wool_felt = p.wool_felt;
            true
        } else {
            false
        }
    }
}

/// Converts HSV (`h` in `0..=360`, `s` in `0..=1`, `v` in `0..=1`) to 8-bit sRGB.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Converts 8-bit sRGB to HSV (`h` in `0..360`, `s` in `0..=1`, `v` in `0..=1`).
pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;

    let h = if d < 1e-5 {
        0.0
    } else if (max - r).abs() < 1e-5 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-5 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if max < 1e-5 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

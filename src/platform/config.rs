use std::fs;
use std::path::PathBuf;

use crate::species::appearance::{
    AppearanceConfig, CustomColors, EyeFill, EyeShape, EyeStyle, SavedCustomPreset,
};
use crate::species::cat::{Coat, DragStyle, SCALE_LARGE};
use crate::species::shark::SharkVariant;
use crate::species::sparrow::SparrowVariant;
use crate::species::SpeciesKind;
use crate::ui::{Lang, SCALE_CUSTOM_MAX, SCALE_CUSTOM_MIN};

/// Opt-in local user preferences persisted to `%APPDATA%\NyanTouch\settings.ini` ONLY when enabled.
#[derive(Clone, Debug)]
pub(super) struct SavedSettings {
    pub lang: Lang,
    pub species: SpeciesKind,
    pub coat: Coat,
    pub shark_variant: SharkVariant,
    pub sparrow_variant: SparrowVariant,
    pub drag_style: DragStyle,
    pub scale: f32,
    pub show_dot: bool,
    pub sound_enabled: bool,
    pub appearance: AppearanceConfig,
}

pub(super) fn config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("NyanTouch").join("settings.ini"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|dir| {
            PathBuf::from(dir)
                .join("Library")
                .join("Application Support")
                .join("NyanTouch")
                .join("settings.ini")
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("HOME").map(|dir| {
            PathBuf::from(dir)
                .join(".config")
                .join("nyantouch")
                .join("settings.ini")
        })
    }
}

fn fmt_rgb(rgb: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn parse_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

fn eye_style_to_str(e: EyeStyle) -> &'static str {
    match (e.shape, e.fill) {
        (EyeShape::Elliptic, EyeFill::Hollow) => "hollow_oval",
        (EyeShape::Elliptic, EyeFill::Filled) => "filled_oval",
        (EyeShape::Circle, EyeFill::Hollow) => "hollow_circle",
        (EyeShape::Circle, EyeFill::Filled) => "filled_circle",
    }
}

fn parse_eye_style(s: &str) -> Option<EyeStyle> {
    match s.trim() {
        "hollow_oval" | "oval" => Some(EyeStyle::HOLLOW_OVAL),
        "filled_oval" => Some(EyeStyle::FILLED_OVAL),
        "hollow_circle" | "round" => Some(EyeStyle::HOLLOW_CIRCLE),
        "filled_circle" | "solid" => Some(EyeStyle::FILLED_CIRCLE),
        _ => None,
    }
}

fn species_to_str(s: SpeciesKind) -> &'static str {
    match s {
        SpeciesKind::Cat => "cat",
        SpeciesKind::Shark => "shark",
        SpeciesKind::RedPanda => "red_panda",
        SpeciesKind::Sparrow => "sparrow",
    }
}

fn parse_species(s: &str) -> Option<SpeciesKind> {
    match s.trim() {
        "cat" => Some(SpeciesKind::Cat),
        "shark" => Some(SpeciesKind::Shark),
        "red_panda" => Some(SpeciesKind::RedPanda),
        "sparrow" => Some(SpeciesKind::Sparrow),
        _ => None,
    }
}

fn drag_style_to_str(d: DragStyle) -> &'static str {
    match d {
        DragStyle::YarnBall => "yarn",
        DragStyle::Cardboard => "cardboard",
    }
}

fn parse_drag_style(s: &str) -> Option<DragStyle> {
    match s.trim() {
        "yarn" => Some(DragStyle::YarnBall),
        "cardboard" => Some(DragStyle::Cardboard),
        _ => None,
    }
}

fn coat_to_str(c: Coat) -> &'static str {
    match c {
        Coat::Black => "black",
        Coat::Orange => "orange",
        Coat::Bengal => "bengal",
        Coat::Calico => "calico",
        Coat::MaineCoon => "maine_coon",
        Coat::MaineCoonRed => "maine_coon_red",
    }
}

fn parse_coat(s: &str) -> Option<Coat> {
    match s.trim() {
        "black" => Some(Coat::Black),
        "orange" => Some(Coat::Orange),
        "bengal" | "white" => Some(Coat::Bengal),
        "calico" => Some(Coat::Calico),
        "maine_coon" => Some(Coat::MaineCoon),
        "maine_coon_red" => Some(Coat::MaineCoonRed),
        _ => None,
    }
}

fn shark_variant_to_str(v: SharkVariant) -> &'static str {
    match v {
        SharkVariant::Classic => "classic",
        SharkVariant::Hammerhead => "hammerhead",
        SharkVariant::WhaleShark => "whale_shark",
        SharkVariant::Orca => "orca",
    }
}

fn parse_shark_variant(s: &str) -> Option<SharkVariant> {
    match s.trim() {
        "classic" => Some(SharkVariant::Classic),
        "hammerhead" => Some(SharkVariant::Hammerhead),
        "whale_shark" => Some(SharkVariant::WhaleShark),
        "orca" => Some(SharkVariant::Orca),
        _ => None,
    }
}

fn sparrow_variant_to_str(v: SparrowVariant) -> &'static str {
    match v {
        SparrowVariant::TreeSparrow => "tree_sparrow",
        SparrowVariant::LongTailedTit => "long_tailed_tit",
        SparrowVariant::BlackThroatedTit => "black_throated_tit",
        SparrowVariant::AzureTit => "azure_tit",
        SparrowVariant::RedWhiskeredBulbul => "red_whiskered_bulbul",
        SparrowVariant::BarnSwallow => "barn_swallow",
        SparrowVariant::GreatTit => "great_tit",
        SparrowVariant::LongTailedShrike => "long_tailed_shrike",
    }
}

fn parse_sparrow_variant(s: &str) -> Option<SparrowVariant> {
    match s.trim() {
        "tree_sparrow" => Some(SparrowVariant::TreeSparrow),
        "long_tailed_tit" => Some(SparrowVariant::LongTailedTit),
        "black_throated_tit" => Some(SparrowVariant::BlackThroatedTit),
        "azure_tit" => Some(SparrowVariant::AzureTit),
        "red_whiskered_bulbul" => Some(SparrowVariant::RedWhiskeredBulbul),
        "barn_swallow" => Some(SparrowVariant::BarnSwallow),
        "great_tit" => Some(SparrowVariant::GreatTit),
        "long_tailed_shrike" => Some(SparrowVariant::LongTailedShrike),
        _ => None,
    }
}

fn lang_to_str(l: Lang) -> &'static str {
    match l {
        Lang::En => "en",
        Lang::ZhTw => "zh_tw",
        Lang::Ja => "ja",
    }
}

fn parse_lang(s: &str) -> Option<Lang> {
    match s.trim() {
        "en" => Some(Lang::En),
        "zh_tw" => Some(Lang::ZhTw),
        "ja" => Some(Lang::Ja),
        _ => None,
    }
}

pub(super) fn load_settings(default_lang: Lang) -> Option<SavedSettings> {
    let path = config_path()?;
    let text = fs::read_to_string(path).ok()?;
    let mut cfg = SavedSettings {
        lang: default_lang,
        species: SpeciesKind::Cat,
        coat: Coat::Black,
        shark_variant: SharkVariant::Classic,
        sparrow_variant: SparrowVariant::TreeSparrow,
        drag_style: DragStyle::YarnBall,
        scale: SCALE_LARGE,
        show_dot: true,
        sound_enabled: false,
        appearance: AppearanceConfig::default(),
    };
    let mut preset_eye: Option<EyeStyle> = None;
    let mut preset_colors = CustomColors::default();
    let mut preset_sticker = true;
    let mut preset_velvet = true;
    let mut preset_felt = false;
    let mut has_preset = false;

    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        match k {
            "lang" => {
                if let Some(l) = parse_lang(v) {
                    cfg.lang = l;
                }
            }
            "species" => {
                if let Some(sp) = parse_species(v) {
                    cfg.species = sp;
                }
            }
            "coat" => {
                if let Some(c) = parse_coat(v) {
                    cfg.coat = c;
                }
            }
            "shark_variant" => {
                if let Some(sv) = parse_shark_variant(v) {
                    cfg.shark_variant = sv;
                }
            }
            "sparrow_variant" => {
                if let Some(bv) = parse_sparrow_variant(v) {
                    cfg.sparrow_variant = bv;
                }
            }
            "drag_style" => {
                if let Some(ds) = parse_drag_style(v) {
                    cfg.drag_style = ds;
                }
            }
            "scale" => {
                if let Ok(sc) = v.parse::<f32>() {
                    if sc.is_finite() {
                        cfg.scale = sc.clamp(SCALE_CUSTOM_MIN, SCALE_CUSTOM_MAX);
                    }
                }
            }
            "show_dot" => cfg.show_dot = v == "1" || v.eq_ignore_ascii_case("true"),
            "sound_enabled" => cfg.sound_enabled = v == "1" || v.eq_ignore_ascii_case("true"),
            "eye_style" => {
                if let Some(e) = parse_eye_style(v) {
                    cfg.appearance.eye_style = e;
                }
            }
            "sticker_border" => cfg.appearance.sticker_border = v == "1" || v.eq_ignore_ascii_case("true"),
            "velvet_shading" => cfg.appearance.velvet_shading = v == "1" || v.eq_ignore_ascii_case("true"),
            "wool_felt" => cfg.appearance.wool_felt = v == "1" || v.eq_ignore_ascii_case("true"),
            "color_fur" => cfg.appearance.colors.fur = parse_rgb(v),
            "color_stripe" => cfg.appearance.colors.stripe = parse_rgb(v),
            "color_bib" => cfg.appearance.colors.bib = parse_rgb(v),
            "color_eye" => {
                let c = parse_rgb(v);
                cfg.appearance.colors.eye_l = c;
                cfg.appearance.colors.eye_r = c;
            }
            "color_eye_l" => cfg.appearance.colors.eye_l = parse_rgb(v),
            "color_eye_r" => cfg.appearance.colors.eye_r = parse_rgb(v),
            "preset_saved" => has_preset = v == "1" || v.eq_ignore_ascii_case("true"),
            "preset_eye_style" => preset_eye = parse_eye_style(v),
            "preset_fur" => preset_colors.fur = parse_rgb(v),
            "preset_stripe" => preset_colors.stripe = parse_rgb(v),
            "preset_bib" => preset_colors.bib = parse_rgb(v),
            "preset_eye" => {
                let c = parse_rgb(v);
                preset_colors.eye_l = c;
                preset_colors.eye_r = c;
            }
            "preset_eye_l" => preset_colors.eye_l = parse_rgb(v),
            "preset_eye_r" => preset_colors.eye_r = parse_rgb(v),
            "preset_sticker_border" => preset_sticker = v == "1" || v.eq_ignore_ascii_case("true"),
            "preset_velvet_shading" => preset_velvet = v == "1" || v.eq_ignore_ascii_case("true"),
            "preset_wool_felt" => preset_felt = v == "1" || v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if has_preset {
        cfg.appearance.saved_preset = Some(SavedCustomPreset {
            eye_style: preset_eye.unwrap_or(EyeStyle::HOLLOW_OVAL),
            colors: preset_colors,
            sticker_border: preset_sticker,
            velvet_shading: preset_velvet,
            wool_felt: preset_felt,
        });
    }

    Some(cfg)
}

pub(super) fn save_settings(cfg: &SavedSettings) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::with_capacity(384);
    out.push_str("# NyanTouch (にゃんタッチ) opt-in user preferences\n");
    out.push_str(&format!("lang={}\n", lang_to_str(cfg.lang)));
    out.push_str(&format!("species={}\n", species_to_str(cfg.species)));
    out.push_str(&format!("coat={}\n", coat_to_str(cfg.coat)));
    out.push_str(&format!("shark_variant={}\n", shark_variant_to_str(cfg.shark_variant)));
    out.push_str(&format!("sparrow_variant={}\n", sparrow_variant_to_str(cfg.sparrow_variant)));
    out.push_str(&format!("drag_style={}\n", drag_style_to_str(cfg.drag_style)));
    out.push_str(&format!("scale={:.3}\n", cfg.scale.clamp(SCALE_CUSTOM_MIN, SCALE_CUSTOM_MAX)));
    out.push_str(&format!("show_dot={}\n", if cfg.show_dot { 1 } else { 0 }));
    out.push_str(&format!("sound_enabled={}\n", if cfg.sound_enabled { 1 } else { 0 }));
    out.push_str(&format!("eye_style={}\n", eye_style_to_str(cfg.appearance.eye_style)));
    out.push_str(&format!("sticker_border={}\n", if cfg.appearance.sticker_border { 1 } else { 0 }));
    out.push_str(&format!("velvet_shading={}\n", if cfg.appearance.velvet_shading { 1 } else { 0 }));
    out.push_str(&format!("wool_felt={}\n", if cfg.appearance.wool_felt { 1 } else { 0 }));
    if let Some(c) = cfg.appearance.colors.fur {
        out.push_str(&format!("color_fur={}\n", fmt_rgb(c)));
    }
    if let Some(c) = cfg.appearance.colors.stripe {
        out.push_str(&format!("color_stripe={}\n", fmt_rgb(c)));
    }
    if let Some(c) = cfg.appearance.colors.bib {
        out.push_str(&format!("color_bib={}\n", fmt_rgb(c)));
    }
    if let Some(c) = cfg.appearance.colors.eye_l {
        out.push_str(&format!("color_eye_l={}\n", fmt_rgb(c)));
    }
    if let Some(c) = cfg.appearance.colors.eye_r {
        out.push_str(&format!("color_eye_r={}\n", fmt_rgb(c)));
    }
    if let Some(p) = cfg.appearance.saved_preset {
        out.push_str("preset_saved=1\n");
        out.push_str(&format!("preset_eye_style={}\n", eye_style_to_str(p.eye_style)));
        if let Some(c) = p.colors.fur {
            out.push_str(&format!("preset_fur={}\n", fmt_rgb(c)));
        }
        if let Some(c) = p.colors.stripe {
            out.push_str(&format!("preset_stripe={}\n", fmt_rgb(c)));
        }
        if let Some(c) = p.colors.bib {
            out.push_str(&format!("preset_bib={}\n", fmt_rgb(c)));
        }
        if let Some(c) = p.colors.eye_l {
            out.push_str(&format!("preset_eye_l={}\n", fmt_rgb(c)));
        }
        if let Some(c) = p.colors.eye_r {
            out.push_str(&format!("preset_eye_r={}\n", fmt_rgb(c)));
        }
        out.push_str(&format!("preset_sticker_border={}\n", if p.sticker_border { 1 } else { 0 }));
        out.push_str(&format!("preset_velvet_shading={}\n", if p.velvet_shading { 1 } else { 0 }));
        out.push_str(&format!("preset_wool_felt={}\n", if p.wool_felt { 1 } else { 0 }));
    }
    let _ = fs::write(path, out);
}

#[allow(dead_code)]
pub(super) fn delete_settings() {
    if let Some(path) = config_path() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::smoothstep;

    #[test]
    fn parse_rgb_handles_malformed_utf8_and_valid_hex() {
        assert_eq!(parse_rgb("#FF8020"), Some([0xFF, 0x80, 0x20]));
        assert_eq!(parse_rgb("00aabb"), Some([0x00, 0xAA, 0xBB]));
        // 6-byte UTF-8 CJK string must return None instead of panicking on slice boundary!
        assert_eq!(parse_rgb("貓咪"), None);
        assert_eq!(parse_rgb("#貓咪"), None);
        assert_eq!(parse_rgb("ZZZZZZ"), None);
        // smoothstep with identical edges must never yield NaN
        assert_eq!(smoothstep(1.0, 1.0, 1.0), 1.0);
        assert_eq!(smoothstep(1.0, 1.0, 0.5), 0.0);
        assert!(smoothstep(0.0, 0.0, 0.0).is_finite());
    }
}

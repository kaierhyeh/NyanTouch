use tiny_skia::{Color, Pixmap};

use crate::species::shark::ALL_SHARK_VARIANTS;
use crate::species::sparrow::ALL_SPARROW_VARIANTS;
use crate::species::SpeciesKind;
use crate::ui::text::{draw_text, Align, FontFamily};

use super::avatars::{
    draw_coat_avatar, draw_shark_variant_avatar, draw_sparrow_variant_avatar,
    draw_species_mini_icon,
};
use super::draw::{
    fill_annular_sector, fill_circle, fill_rrect, stroke_arc, stroke_circle, stroke_line,
    stroke_rrect,
};
use super::i18n::{coat_label, shark_variant_label, sparrow_variant_label, species_label};
use super::{
    radial_wheel_geom, species_style_count, Lang, PanelState, PanelTarget, ALL_COATS, ALL_LANGS,
    LANG_MENU_W, LANG_MENU_X, LANG_MENU_Y, LANG_OPT_H,
};

pub(super) fn render_overlays(
    pm: &mut Pixmap,
    state: &PanelState,
    d: f32,
    ui_font: FontFamily,
) {
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    // 7. Overflowing Pie-Wedge Radial Style Wheel (spring ease-out-back pop-out!)
    if let Some(wheel_sp) = state.radial_species {
        use std::f32::consts::PI;
        let count = species_style_count(wheel_sp);
        if count > 1 {
            let (wx, wy, base_outer_r, base_orbit_r, base_hub_r) = radial_wheel_geom(wheel_sp);
            let t = state.radial_anim.clamp(0.0, 1.0);
            let c1 = 1.95_f32;
            let c3 = c1 + 1.0;
            let u = t - 1.0;
            let pop = (1.0 + c3 * u * u * u + c1 * u * u).max(0.18);
            let alpha_k = (t * 2.5).clamp(0.15, 1.0);
            let outer_r = base_outer_r * pop;
            let orbit_r = base_orbit_r * pop;
            let hub_r = base_hub_r * (0.45 + 0.55 * pop).min(1.06);
            let sector = (2.0 * PI) / count as f32;
            let start_ang = -PI * 0.5;

            for i in 0..8 {
                let st = i as f32 / 7.0;
                let a = (((1.0 - st) * 20.0 + 3.0) * alpha_k) as u8;
                fill_circle(
                    pm,
                    sc(wx),
                    sc(wy + 3.0 * pop),
                    sc(outer_r + 1.5 + st * 10.5 * pop),
                    Color::from_rgba8(14, 18, 30, a),
                    None,
                );
            }

            fill_circle(
                pm,
                sc(wx),
                sc(wy),
                sc(outer_r),
                Color::from_rgba8(252, 253, 255, (252.0 * alpha_k) as u8),
                None,
            );

            let mut hub_label = match wheel_sp {
                SpeciesKind::Cat => coat_label(state.coat, state.lang),
                SpeciesKind::Shark => shark_variant_label(state.shark_variant, state.lang),
                SpeciesKind::Sparrow => sparrow_variant_label(state.sparrow_variant, state.lang),
                SpeciesKind::RedPanda => species_label(wheel_sp, state.lang),
            };

            if pop > 0.42 {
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
                            sc((outer_r - 0.5).max(hub_r + 1.0)),
                            a0,
                            a1,
                            Color::from_rgba8(254, 236, 198, (255.0 * alpha_k) as u8),
                        );
                        stroke_arc(
                            pm,
                            sc(wx),
                            sc(wy),
                            sc(outer_r - 1.4),
                            a0 + 0.04,
                            a1 - 0.04,
                            sc(2.8),
                            Color::from_rgba8(232, 158, 32, (255.0 * alpha_k) as u8),
                        );
                    } else if is_sel {
                        fill_annular_sector(
                            pm,
                            sc(wx),
                            sc(wy),
                            sc(hub_r),
                            sc((outer_r - 0.5).max(hub_r + 1.0)),
                            a0,
                            a1,
                            Color::from_rgba8(254, 246, 228, (255.0 * alpha_k) as u8),
                        );
                        stroke_arc(
                            pm,
                            sc(wx),
                            sc(wy),
                            sc(outer_r - 1.4),
                            a0 + 0.05,
                            a1 - 0.05,
                            sc(2.2),
                            Color::from_rgba8(236, 174, 58, (235.0 * alpha_k) as u8),
                        );
                    }
                }

                stroke_circle(
                    pm,
                    sc(wx),
                    sc(wy),
                    sc(outer_r),
                    sc(1.4),
                    Color::from_rgba8(210, 218, 232, (255.0 * alpha_k) as u8),
                );
                for k in 0..count {
                    let sep_ang = start_ang + (k as f32 + 0.5) * sector;
                    stroke_line(
                        pm,
                        sc(wx + sep_ang.cos() * hub_r),
                        sc(wy + sep_ang.sin() * hub_r),
                        sc(wx + sep_ang.cos() * outer_r),
                        sc(wy + sep_ang.sin() * outer_r),
                        sc(1.15),
                        Color::from_rgba8(218, 224, 236, (255.0 * alpha_k) as u8),
                        None,
                    );
                }

                let av_pop = pop.clamp(0.35, 1.12);
                for k in 0..count {
                    let mid_ang = start_ang + k as f32 * sector;
                    let ix = wx + mid_ang.cos() * orbit_r;
                    let iy = wy + mid_ang.sin() * orbit_r;
                    match wheel_sp {
                        SpeciesKind::Cat => {
                            let c = ALL_COATS[k];
                            let hover_k = if state.hover == PanelTarget::Coat(c) { 1.14 } else { 1.04 };
                            draw_coat_avatar(pm, sc(ix), sc(iy), c, d * hover_k * av_pop);
                        }
                        SpeciesKind::Shark => {
                            let sv = ALL_SHARK_VARIANTS[k];
                            let hover_k = if state.hover == PanelTarget::SharkVariantBtn(sv) { 1.14 } else { 1.04 };
                            draw_shark_variant_avatar(pm, sc(ix), sc(iy), sv, d * hover_k * av_pop);
                        }
                        SpeciesKind::Sparrow => {
                            let bv = ALL_SPARROW_VARIANTS[k];
                            let hover_k = if state.hover == PanelTarget::SparrowVariantBtn(bv) { 1.16 } else { 1.04 };
                            draw_sparrow_variant_avatar(pm, sc(ix), sc(iy), bv, d * hover_k * av_pop);
                        }
                        SpeciesKind::RedPanda => {}
                    }
                }
            }

            let hub_bg = if state.hover == PanelTarget::RadialHub {
                Color::from_rgba8(254, 240, 208, 255)
            } else {
                Color::from_rgba8(255, 251, 242, 255)
            };
            fill_circle(pm, sc(wx), sc(wy), sc(hub_r), hub_bg, None);
            stroke_circle(pm, sc(wx), sc(wy), sc(hub_r), sc(1.6), Color::from_rgba8(232, 158, 32, 255));
            draw_species_mini_icon(pm, sc(wx), sc(wy - 8.5 * (hub_r / base_hub_r)), wheel_sp, d * 0.90 * (hub_r / base_hub_r));
            if t > 0.30 {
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
                    (162, 98, 12, (255.0 * alpha_k) as u8),
                    ui_font,
                );
            }
        }
    }

    // 8. Floating Language Dropdown Popover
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

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::render::default_slot_rgb;
use crate::species::appearance::{hsv_to_rgb, EyeFill, EyeShape};
use crate::ui::text::{draw_text, Align, FontFamily};

use super::avatars::draw_live_appearance_avatar;
use super::draw::{draw_gradient_bar, fill_circle, fill_rrect, stroke_circle, stroke_rrect};
use super::i18n::{coat_label, color_slot_label, eye_fill_label, eye_shape_label};
use super::{
    swatch_center, DragMode, Lang, PanelState, PanelTarget, ALL_COLOR_SLOTS, ALL_EYE_FILLS,
    ALL_EYE_SHAPES, CARD_W, CARD_X, CARD_Y, HSV_H_Y, HSV_S_Y, HSV_V_Y, HSV_X0, HSV_X1,
    QUICK_SWATCHES,
};

pub(super) fn render_style_tab(
    pm: &mut Pixmap,
    state: &PanelState,
    d: f32,
    ui_font: FontFamily,
    ink_sub: (u8, u8, u8, u8),
) {
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    // Section 0: Compact Live Cat-Head Preview Banner
    let pv_y = CARD_Y + 94.0;
    fill_rrect(
        pm,
        sc(CARD_X + 16.0),
        sc(pv_y),
        sc(CARD_W - 32.0),
        sc(54.0),
        sc(12.0),
        Color::from_rgba8(250, 248, 242, 255),
    );
    stroke_rrect(
        pm,
        sc(CARD_X + 16.0),
        sc(pv_y),
        sc(CARD_W - 32.0),
        sc(54.0),
        sc(12.0),
        sc(1.0),
        Color::from_rgba8(236, 224, 200, 255),
    );
    draw_live_appearance_avatar(
        pm,
        sc(CARD_X + 50.0),
        sc(pv_y + 27.0),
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
        si(CARD_X + 82.0),
        si(pv_y + 5.0),
        si(CARD_W - 104.0),
        si(17.0),
        si(11.8),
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
        sc(CARD_X + 89.0),
        sc(pv_y + 36.0),
        sc(4.8),
        Color::from_rgba8(cur_slot_rgb[0], cur_slot_rgb[1], cur_slot_rgb[2], 255),
        None,
    );
    stroke_circle(
        pm,
        sc(CARD_X + 89.0),
        sc(pv_y + 36.0),
        sc(4.8),
        sc(1.0),
        Color::from_rgba8(170, 166, 158, 255),
    );
    draw_text(
        pm,
        &slot_hex,
        si(CARD_X + 98.0),
        si(pv_y + 26.0),
        si(126.0),
        si(20.0),
        si(11.2),
        false,
        Align::Left,
        (76, 82, 96, 255),
        ui_font,
    );
    let sync_x = CARD_X + CARD_W - 96.0;
    let sync_y = CARD_Y + 120.0;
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

    // Section 0b: 3 Independently Combinable Surface Texture Toggles (Sticker | Velvet | Wool Felt)
    let tw = (CARD_W - 44.0) / 3.0;
    let ty = CARD_Y + 154.0;
    let tex_items = [
        (
            PanelTarget::ToggleSticker,
            state.appearance.sticker_border,
            match state.lang {
                Lang::ZhTw => "貼紙外框",
                Lang::En => "Sticker",
                Lang::Ja => "縁取り",
            },
        ),
        (
            PanelTarget::ToggleVelvet,
            state.appearance.velvet_shading,
            match state.lang {
                Lang::ZhTw => "絲絨柔光",
                Lang::En => "Velvet",
                Lang::Ja => "ベルベット",
            },
        ),
        (
            PanelTarget::ToggleFelt,
            state.appearance.wool_felt,
            match state.lang {
                Lang::ZhTw => "羊毛氈",
                Lang::En => "Wool Felt",
                Lang::Ja => "フェルト",
            },
        ),
    ];
    for (ti, (target, active, lbl)) in tex_items.iter().enumerate() {
        let tx = CARD_X + 16.0 + ti as f32 * (tw + 6.0);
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
            Color::from_rgba8(242, 244, 249, 255)
        };
        fill_rrect(pm, sc(tx), sc(ty), sc(tw), sc(25.0), sc(8.5), bg);
        stroke_rrect(
            pm,
            sc(tx),
            sc(ty),
            sc(tw),
            sc(25.0),
            sc(8.5),
            sc(if *active { 1.6 } else { 1.0 }),
            if *active {
                Color::from_rgba8(232, 158, 32, 255)
            } else {
                Color::from_rgba8(222, 227, 236, 255)
            },
        );
        let dot_col = if *active {
            Color::from_rgba8(224, 146, 22, 255)
        } else {
            Color::from_rgba8(188, 194, 208, 255)
        };
        fill_circle(pm, sc(tx + 12.0), sc(ty + 12.5), sc(3.3), dot_col, None);
        draw_text(
            pm,
            lbl,
            si(tx + 16.0),
            si(ty),
            si(tw - 19.0),
            si(25.0),
            si(11.3),
            *active,
            Align::Center,
            if *active { (166, 100, 10, 255) } else { (92, 100, 116, 255) },
            ui_font,
        );
    }

    // Section A: 2-Parameter Eye Style Controls (Shape: Oval | Circle  +  Fill: Hollow | Filled)
    let grp_w = (CARD_W - 40.0) * 0.5;
    let btn_w = (grp_w - 8.0) * 0.5;
    let ey = CARD_Y + 184.0;
    let draw_eye_glyph = |pm: &mut Pixmap, px: f32, py: f32, sh: EyeShape, fl: EyeFill, active: bool| {
        let (rx, ry) = match sh {
            EyeShape::Elliptic => (sc(3.2), sc(4.6)),
            EyeShape::Circle => (sc(4.1), sc(4.1)),
        };
        let ring_col = if active {
            Color::from_rgba8(224, 152, 24, 255)
        } else {
            Color::from_rgba8(122, 130, 146, 255)
        };
        let fill_col = if active {
            Color::from_rgba8(224, 152, 24, 255)
        } else {
            Color::from_rgba8(110, 118, 134, 255)
        };
        if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
            let xf = Transform::from_scale(rx, ry).post_translate(px, py);
            match fl {
                EyeFill::Hollow => {
                    let mut sp = Paint::default();
                    sp.set_color(ring_col);
                    sp.anti_alias = true;
                    let st = Stroke { width: sc(1.7) / ry, ..Stroke::default() };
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

    let sh_gx = CARD_X + 16.0;
    fill_rrect(pm, sc(sh_gx), sc(ey), sc(grp_w), sc(36.0), sc(10.5), Color::from_rgba8(239, 242, 248, 255));
    for (idx, &sh) in ALL_EYE_SHAPES.iter().enumerate() {
        let bx = sh_gx + 3.0 + idx as f32 * (btn_w + 2.0);
        let by = ey + 2.0;
        let selected = state.appearance.eye_style.shape == sh;
        let hovered = state.hover == PanelTarget::EyeShapeBtn(sh);
        if selected {
            fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), Color::from_rgba8(255, 252, 244, 255));
            stroke_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), sc(1.6), Color::from_rgba8(232, 158, 32, 255));
        } else if hovered {
            fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), Color::from_rgba8(248, 250, 254, 255));
        }
        draw_eye_glyph(pm, sc(bx + btn_w * 0.5), sc(by + 10.2), sh, state.appearance.eye_style.fill, selected);
        draw_text(
            pm,
            eye_shape_label(sh, state.lang),
            si(bx),
            si(by + 16.5),
            si(btn_w),
            si(15.0),
            si(11.0),
            selected,
            Align::Center,
            if selected { (172, 106, 12, 255) } else { (78, 86, 102, 255) },
            ui_font,
        );
    }

    let fl_gx = CARD_X + 16.0 + grp_w + 8.0;
    fill_rrect(pm, sc(fl_gx), sc(ey), sc(grp_w), sc(36.0), sc(10.5), Color::from_rgba8(239, 242, 248, 255));
    for (idx, &fl) in ALL_EYE_FILLS.iter().enumerate() {
        let bx = fl_gx + 3.0 + idx as f32 * (btn_w + 2.0);
        let by = ey + 2.0;
        let selected = state.appearance.eye_style.fill == fl;
        let hovered = state.hover == PanelTarget::EyeFillBtn(fl);
        if selected {
            fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), Color::from_rgba8(255, 252, 244, 255));
            stroke_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), sc(1.6), Color::from_rgba8(232, 158, 32, 255));
        } else if hovered {
            fill_rrect(pm, sc(bx), sc(by), sc(btn_w), sc(32.0), sc(8.5), Color::from_rgba8(248, 250, 254, 255));
        }
        draw_eye_glyph(pm, sc(bx + btn_w * 0.5), sc(by + 10.2), state.appearance.eye_style.shape, fl, selected);
        draw_text(
            pm,
            eye_fill_label(fl, state.lang),
            si(bx),
            si(by + 16.5),
            si(btn_w),
            si(15.0),
            si(11.0),
            selected,
            Align::Center,
            if selected { (172, 106, 12, 255) } else { (78, 86, 102, 255) },
            ui_font,
        );
    }

    // Section B: 5 Color Slot Selector Pills
    let sw = (CARD_W - 52.0) / 5.0;
    for (idx, &slot) in ALL_COLOR_SLOTS.iter().enumerate() {
        let sx = CARD_X + 16.0 + idx as f32 * (sw + 5.0);
        let sy = CARD_Y + 225.0;
        let active = state.active_slot == slot;
        let hovered = state.hover == PanelTarget::ColorSlotBtn(slot);
        let bg = if active {
            Color::from_rgba8(32, 36, 46, 255)
        } else if hovered {
            Color::from_rgba8(232, 236, 244, 255)
        } else {
            Color::from_rgba8(241, 243, 248, 255)
        };
        fill_rrect(pm, sc(sx), sc(sy), sc(sw), sc(25.0), sc(8.5), bg);
        let slot_rgb = state
            .appearance
            .colors
            .get(slot)
            .unwrap_or_else(|| default_slot_rgb(state.coat, slot));
        fill_circle(
            pm,
            sc(sx + 10.0),
            sc(sy + 12.5),
            sc(3.8),
            Color::from_rgba8(slot_rgb[0], slot_rgb[1], slot_rgb[2], 255),
            None,
        );
        stroke_circle(
            pm,
            sc(sx + 10.0),
            sc(sy + 12.5),
            sc(3.8),
            sc(0.95),
            if active { Color::WHITE } else { Color::from_rgba8(180, 186, 198, 255) },
        );
        draw_text(
            pm,
            color_slot_label(slot, state.lang),
            si(sx + 15.0),
            si(sy),
            si(sw - 17.0),
            si(25.0),
            si(10.8),
            active,
            Align::Center,
            if active { (255, 255, 255, 255) } else { (56, 62, 76, 255) },
            ui_font,
        );
    }

    // Section C: 12 Quick Color Swatches
    let active_rgb = hsv_to_rgb(state.hsv.0, state.hsv.1, state.hsv.2);
    for (idx, &rgb) in QUICK_SWATCHES.iter().enumerate() {
        let (cx, cy) = swatch_center(idx);
        let hovered = state.hover == PanelTarget::Swatch(idx);
        let close_match = (rgb[0] as i32 - active_rgb[0] as i32).abs()
            + (rgb[1] as i32 - active_rgb[1] as i32).abs()
            + (rgb[2] as i32 - active_rgb[2] as i32).abs()
            < 18;
        if close_match {
            stroke_circle(pm, sc(cx), sc(cy), sc(10.8), sc(1.9), Color::from_rgba8(232, 158, 32, 255));
        } else if hovered {
            fill_circle(pm, sc(cx), sc(cy), sc(11.0), Color::from_rgba8(140, 150, 170, 40), None);
        }
        fill_circle(pm, sc(cx), sc(cy), sc(8.8), Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255), None);
        stroke_circle(pm, sc(cx), sc(cy), sc(8.8), sc(1.0), Color::from_rgba8(196, 202, 214, 255));
    }

    // Section D: Smooth Live HSV Sliders
    let (h, s_val, v_val) = state.hsv;
    let slider_specs = [
        ("H", HSV_H_Y, h / 360.0, PanelTarget::HueSlider, DragMode::Hue),
        ("S", HSV_S_Y, s_val, PanelTarget::SatSlider, DragMode::Sat),
        ("V", HSV_V_Y, v_val, PanelTarget::ValSlider, DragMode::Val),
    ];
    for (lbl, sy, t_norm, target, dmode) in slider_specs {
        draw_text(pm, lbl, si(CARD_X + 16.0), si(sy - 9.0), si(22.0), si(18.0), si(11.8), true, Align::Center, ink_sub, FontFamily::SegoeUi);
        match dmode {
            DragMode::Hue => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.2), |t| hsv_to_rgb(t * 360.0, 0.90, 0.96)),
            DragMode::Sat => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.2), |t| hsv_to_rgb(h, t, v_val.max(0.25))),
            _ => draw_gradient_bar(pm, sc(HSV_X0), sc(HSV_X1), sc(sy), sc(6.2), |t| hsv_to_rgb(h, s_val, t)),
        }
        let kx = HSV_X0 + t_norm.clamp(0.0, 1.0) * (HSV_X1 - HSV_X0);
        let kr = if state.drag == dmode || state.hover == target { 7.4 } else { 6.8 };
        fill_circle(pm, sc(kx), sc(sy + 1.0), sc(kr + 0.8), Color::from_rgba8(0, 0, 0, 38), None);
        fill_circle(pm, sc(kx), sc(sy), sc(kr), Color::from_rgba8(active_rgb[0], active_rgb[1], active_rgb[2], 255), None);
        stroke_circle(pm, sc(kx), sc(sy), sc(kr), sc(1.8), Color::WHITE);
        stroke_circle(pm, sc(kx), sc(sy), sc(kr + 0.8), sc(0.85), Color::from_rgba8(150, 158, 174, 255));
    }

    // Section E: Preset Action Buttons (Save / Apply / Reset)
    let pw = (CARD_W - 48.0) / 3.0;
    let py = CARD_Y + 368.0;
    let has_preset = state.appearance.saved_preset.is_some();

    let save_bg = if state.hover == PanelTarget::SavePresetBtn {
        Color::from_rgba8(224, 150, 26, 255)
    } else {
        Color::from_rgba8(236, 162, 36, 255)
    };
    fill_rrect(pm, sc(CARD_X + 16.0), sc(py), sc(pw), sc(28.0), sc(8.5), save_bg);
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
        si(28.0),
        si(12.2),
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
    fill_rrect(pm, sc(apply_x), sc(py), sc(pw), sc(28.0), sc(8.5), apply_bg);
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
        si(28.0),
        si(12.2),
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
    fill_rrect(pm, sc(reset_x), sc(py), sc(pw), sc(28.0), sc(8.5), reset_bg);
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
        si(28.0),
        si(12.2),
        true,
        Align::Center,
        (72, 78, 92, 255),
        ui_font,
    );
}

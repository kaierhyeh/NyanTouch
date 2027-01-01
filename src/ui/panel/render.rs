use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::species::cat::{DragStyle, SCALE_LARGE};
use crate::species::{SpeciesKind, ALL_SPECIES};
use crate::ui::text::{draw_text, Align, FontFamily};

use super::avatars::draw_species_mini_icon;
use super::draw::{fill_circle, fill_rrect, stroke_circle, stroke_line, stroke_rrect};
use super::i18n::{coat_label, shark_variant_label, sparrow_variant_label, species_label};
use super::overlays::render_overlays;
use super::render_style::render_style_tab;
use super::{
    card_height_for, footer_y_for, species_style_count, DragMode, Lang, PanelState, PanelTab,
    PanelTarget, CARD_R, CARD_W, CARD_X, CARD_Y, DRAG_ROW_Y, FEEDBACK_BTN_H, FEEDBACK_BTN_W,
    FEEDBACK_BTN_X, FEEDBACK_BTN_Y, LANG_BTN_H, LANG_BTN_W, LANG_BTN_X, LANG_BTN_Y, SCALE_MAX,
    SCALE_MIN, SIZE_HDR_Y, SLIDER_X0, SLIDER_X1, SLIDER_Y_GEN, SPECIES_ROW_H, SPECIES_ROW_Y,
    TAB_H, TAB_Y, TOGGLE_BAR_H, TOGGLE_BAR_Y,
};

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

    // Compact Feedback link pill right beside the Language selector (opens user's Google Form!)
    let fb_hovered = state.hover == PanelTarget::FeedbackBtn;
    let fb_bg = if fb_hovered {
        Color::from_rgba8(254, 246, 228, 255)
    } else {
        Color::from_rgba8(245, 247, 251, 255)
    };
    fill_rrect(
        pm,
        sc(FEEDBACK_BTN_X),
        sc(FEEDBACK_BTN_Y),
        sc(FEEDBACK_BTN_W),
        sc(FEEDBACK_BTN_H),
        sc(15.0),
        fb_bg,
    );
    stroke_rrect(
        pm,
        sc(FEEDBACK_BTN_X),
        sc(FEEDBACK_BTN_Y),
        sc(FEEDBACK_BTN_W),
        sc(FEEDBACK_BTN_H),
        sc(15.0),
        sc(1.0),
        if fb_hovered {
            Color::from_rgba8(232, 158, 32, 255)
        } else {
            Color::from_rgba8(218, 223, 234, 255)
        },
    );
    let fb_txt = match state.lang {
        Lang::ZhTw => "意見回饋",
        Lang::En => "Feedback",
        Lang::Ja => "ご意見",
    };
    draw_text(
        pm,
        fb_txt,
        si(FEEDBACK_BTN_X + 2.0),
        si(FEEDBACK_BTN_Y),
        si(FEEDBACK_BTN_W - 4.0),
        si(FEEDBACK_BTN_H),
        si(11.5),
        true,
        Align::Center,
        if fb_hovered { (172, 106, 12, 255) } else { (78, 86, 104, 255) },
        ui_font,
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

            let pct = ((state.scale / SCALE_LARGE) * 100.0).round() as i32;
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
        PanelTab::Style => render_style_tab(pm, state, d, ui_font, ink_sub),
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

    render_overlays(pm, state, d, ui_font);
}

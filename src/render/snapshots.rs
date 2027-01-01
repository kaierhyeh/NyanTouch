//! Visual snapshot, README banner, icon, and interactive design demo generators.
//! Marked `#[ignore]` so `cargo test` stays ultra-fast (< 1s).
//! Run on demand with: `cargo test --release --offline -- --ignored`

use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use super::{encode_ico, render_cat, render_cat_with_appearance, render_paw_icon};
use crate::math::Vec2;
use crate::species::appearance::{AppearanceConfig, ColorSlot, EyeStyle};
use crate::species::cat::{CatController, CatState, Coat, DragStyle, SCALE_LARGE, SCALE_XL};
use crate::species::shark::SharkVariant;
use crate::species::sparrow::SparrowVariant;
use crate::species::{PawSide, SpeciesKind};
use crate::ui::{
    render_panel, DragMode, Lang, PanelState, PanelTab, PanelTarget, PANEL_H, PANEL_W,
};

const SIZE: u32 = 320;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn snap(ctrl: &CatController, name: &str) {
    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    let pose = ctrl.evaluate_pose();
    render_cat(&mut pm, &pose, ctrl.coat, ctrl.scale, ctrl.show_bones);
    let mut bg = Pixmap::new(SIZE, SIZE).unwrap();
    bg.fill(Color::from_rgba8(210, 214, 222, 255));
    bg.draw_pixmap(
        0,
        0,
        pm.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    let opaque = pm.data().chunks_exact(4).filter(|p| p[3] > 0).count();
    assert!(opaque > 500, "{name}: almost nothing rendered ({opaque} px)");
    bg.save_png(out_dir().join(format!("{name}.png"))).unwrap();
}

fn step(ctrl: &mut CatController, secs: f32) {
    let n = (secs / 0.016).ceil() as usize;
    for _ in 0..n {
        ctrl.update(0.016);
    }
}

#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn generate_nyantouch_ico_and_hidpi_panel_showcase() {
    let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();

    // Multi-size monochrome B&W/Grey cat paw icon:
    // 16 & 32 px: transparent sticker paw for razor-sharp small icons
    // 48 & 256 px: rounded light-grey tile + crisp 4-point sparkles for Desktop / Explorer!
    let ico_16 = render_paw_icon(16, false);
    let ico_32 = render_paw_icon(32, false);
    let ico_48 = render_paw_icon(48, true);
    let ico_256 = render_paw_icon(256, true);

    let ico_bytes = encode_ico(&[ico_16, ico_32, ico_48, ico_256]);
    assert!(ico_bytes.len() > 2000, "Generated .ico unexpectedly tiny");
    std::fs::write(assets_dir.join("nyantouch.ico"), &ico_bytes).unwrap();

    // Also save 256px PNG icon for README branding
    let icon_png = render_paw_icon(256, true);
    icon_png.save_png(assets_dir.join("nyantouch_icon.png")).unwrap();

    // Showcase sheet:
    // 3 live HiDPI 1.25x panels side-by-side:
    //   1. Cat General (ZhTw, 6 cat-head avatars, "音效", 2-column compact chips, "NyanTouch · F9")
    //   2. Red Panda Context-Aware General (ZhTw, Companion Interaction Guide Card)
    //   3. Style Tab (Ja, Live Preview Cat Avatar + 4 One-Click Themes + Open Language Dropdown)
    // Plus right column: B&W/Grey Paw Icon preview on Light & Dark backgrounds!
    let dpi = 1.25_f32;
    let pw = ((PANEL_W as f32) * dpi).round() as u32;
    let ph = ((PANEL_H as f32) * dpi).round() as u32;
    let total_w = pw * 3 + 332;
    let total_h = ph + 36;

    let mut sheet = Pixmap::new(total_w, total_h).unwrap();
    sheet.fill(Color::from_rgba8(224, 229, 238, 255));

    for (idx, (lang, tab, species, coat, scale, open_lang)) in [
        (Lang::ZhTw, PanelTab::General, SpeciesKind::Cat, Coat::MaineCoon, 3.50_f32, false),
        (Lang::ZhTw, PanelTab::General, SpeciesKind::RedPanda, Coat::Black, 1.28_f32, false),
        (Lang::ZhTw, PanelTab::Style, SpeciesKind::Cat, Coat::Black, 1.15_f32, false),
    ]
    .iter()
    .enumerate()
    {
        let mut ppm = Pixmap::new(pw, ph).unwrap();
        let mut app = AppearanceConfig::default();
        if *tab == PanelTab::Style {
            app.eye_style = EyeStyle::HOLLOW_CIRCLE;
            app.colors.fur = Some([242, 144, 178]);
            app.colors.stripe = Some([186, 78, 120]);
            app.colors.bib = Some([255, 240, 246]);
            app.colors.eye_l = Some([82, 162, 238]);
            app.colors.eye_r = Some([244, 194, 54]);
            app.save_current_as_preset();
        }
        let mut pst = PanelState {
            lang: *lang,
            lang_menu_open: *open_lang,
            radial_species: None,
            radial_anim: 1.0,
            tab: *tab,
            species: *species,
            coat: *coat,
            shark_variant: SharkVariant::Hammerhead,
            sparrow_variant: SparrowVariant::RedWhiskeredBulbul,
            drag_style: DragStyle::Cardboard,
            appearance: app,
            active_slot: if *tab == PanelTab::Style { ColorSlot::EyeL } else { ColorSlot::Fur },
            hsv: (340.0, 0.40, 0.95),
            scale: *scale,
            editing_size: idx == 1,
            size_input_buf: *b"420\0",
            size_input_len: if idx == 1 { 3 } else { 0 },
            paused: false,
            show_dot: true,
            sound_enabled: true,
            manual_load: idx == 1,
            show_bones: false,
            hover: PanelTarget::SizeSlider,
            drag: DragMode::None,
        };
        pst.sync_hsv_from_active();
        render_panel(&mut ppm, &pst, dpi);
        sheet.draw_pixmap(
            12 + (idx as i32) * (pw as i32 + 8),
            18,
            ppm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Right column: Light background card (top) + Dark taskbar background card (bottom)
    let rx = (pw * 3 + 36) as f32;
    if let Some(r_light) = tiny_skia::Rect::from_xywh(rx, 24.0, 286.0, 268.0) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(246, 248, 251, 255));
        sheet.fill_rect(r_light, &p, Transform::identity(), None);
    }
    if let Some(r_dark) = tiny_skia::Rect::from_xywh(rx, 304.0, 286.0, 268.0) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(26, 29, 36, 255));
        sheet.fill_rect(r_dark, &p, Transform::identity(), None);
    }

    let app_preview = render_paw_icon(180, true);
    let tray_32 = render_paw_icon(32, false);
    let tray_64 = render_paw_icon(64, false);

    // Light bg: App icon + 64px & 32px tray icon
    sheet.draw_pixmap(rx as i32 + 16, 68, app_preview.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    sheet.draw_pixmap(rx as i32 + 206, 98, tray_64.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    sheet.draw_pixmap(rx as i32 + 222, 184, tray_32.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    // Dark bg: App icon + 64px & 32px tray icon
    sheet.draw_pixmap(rx as i32 + 16, 348, app_preview.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    sheet.draw_pixmap(rx as i32 + 206, 378, tray_64.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    sheet.draw_pixmap(rx as i32 + 222, 464, tray_32.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    sheet.save_png(out_dir().join("v27_paw_icon_and_hidpi_panel.png")).unwrap();

    // Dedicated Shark & Sparrow Style-section showcase sheet (4 Shark & 8 Sparrow variant swatches!)
    let mut sp_sheet = Pixmap::new(pw * 2 + 40, ph + 36).unwrap();
    sp_sheet.fill(Color::from_rgba8(224, 229, 238, 255));
    for (idx, (sp, sv, bv)) in [
        (SpeciesKind::Shark, SharkVariant::Hammerhead, SparrowVariant::TreeSparrow),
        (SpeciesKind::Sparrow, SharkVariant::Orca, SparrowVariant::RedWhiskeredBulbul),
    ]
    .iter()
    .enumerate()
    {
        let mut ppm = Pixmap::new(pw, ph).unwrap();
        let pst = PanelState {
            lang: Lang::ZhTw,
            lang_menu_open: false,
            radial_species: Some(*sp),
            radial_anim: 1.0,
            tab: PanelTab::General,
            species: *sp,
            coat: Coat::Black,
            shark_variant: *sv,
            sparrow_variant: *bv,
            drag_style: DragStyle::YarnBall,
            appearance: AppearanceConfig::default(),
            active_slot: ColorSlot::Fur,
            hsv: (0.0, 0.0, 0.0),
            scale: SCALE_LARGE,
            editing_size: false,
            size_input_buf: [0; 4],
            size_input_len: 0,
            paused: false,
            show_dot: true,
            sound_enabled: false,
            manual_load: false,
            show_bones: false,
            hover: PanelTarget::None,
            drag: DragMode::None,
        };
        render_panel(&mut ppm, &pst, dpi);
        sp_sheet.draw_pixmap(
            14 + (idx as i32) * (pw as i32 + 12),
            18,
            ppm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    sp_sheet.save_png(out_dir().join("v33_panel_shark_sparrow_styles.png")).unwrap();
}

#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_all_states_and_readme_banner() {
    let start = Vec2::new(500.0, 500.0);

    // Quick core states verification across Black & Orange
    for coat in [Coat::Black, Coat::Orange] {
        let tag = format!("{coat:?}").to_lowercase();
        let mut c = CatController::new(start);
        c.coat = coat;
        c.scale = SCALE_LARGE;

        step(&mut c, 0.7);
        snap(&c, &format!("v4_{tag}_01_idle"));

        c.on_click(PawSide::Left);
        step(&mut c, 0.17);
        snap(&c, &format!("v4_{tag}_02_paw_left"));
        step(&mut c, 0.4);

        c.on_left_down();
        for _ in 1..=12 {
            c.on_mouse_move(c.cursor.add(Vec2::new(6.0, 1.5)));
            step(&mut c, 0.016);
        }
        snap(&c, &format!("v4_{tag}_04_drag_yarn"));
        c.on_left_up();
        step(&mut c, 0.5);

        c.set_system_loading(true);
        step(&mut c, 0.5);
        snap(&c, &format!("v4_{tag}_05_loading"));
        c.set_system_loading(false);
        step(&mut c, 0.3);

        c.on_volume_key(true);
        step(&mut c, 0.45);
        snap(&c, &format!("v4_{tag}_06_meow"));
        step(&mut c, 0.9);

        c.scale = SCALE_XL;
        step(&mut c, 0.5);
        snap(&c, &format!("v4_{tag}_09_xl"));
    }

    // Motionless sleeping tail check + real 1.2px mouse wake -> WakeStretch check
    let mut sc = CatController::new(start);
    sc.coat = Coat::Black;
    sc.scale = SCALE_LARGE;
    sc.yaw = 2.35;
    sc.pos = start;
    sc.cursor = start.add(Vec2::new(sc.yaw.cos() * 44.0, sc.yaw.sin() * 44.0));
    step(&mut sc, 5.0);
    let sleep_a = sc.evaluate_pose();
    step(&mut sc, 2.5);
    let sleep_b = sc.evaluate_pose();
    let max_tail_drift = sleep_a
        .tail
        .iter()
        .zip(sleep_b.tail.iter())
        .map(|(a, b)| a.sub(*b).len())
        .fold(0.0_f32, f32::max);
    assert!(
        max_tail_drift < 0.05,
        "Sleeping tail drifted by {max_tail_drift:.3}"
    );

    for _ in 0..15 {
        sc.on_mouse_move(sc.cursor.add(Vec2::new(1.2, 0.0)));
        sc.update(0.008);
    }
    assert!(
        matches!(sc.state, CatState::WakeStretch { .. }),
        "Real 1.2px mouse moves failed to trigger WakeStretch! state = {:?}",
        sc.state
    );

    // Regenerate 6-coat showcase banner for README (assets/preview.png)
    let mut banner = Pixmap::new(1380, 320).unwrap();
    banner.fill(Color::from_rgba8(240, 242, 246, 255));
    let card_configs: [(Coat, &str); 6] = [
        (Coat::Black, "yarn"),
        (Coat::Orange, "run"),
        (Coat::Bengal, "meow"),
        (Coat::Calico, "sleep"),
        (Coat::MaineCoon, "idle34"),
        (Coat::MaineCoonRed, "sit"),
    ];
    for (idx, &(coat, mode)) in card_configs.iter().enumerate() {
        let mut cc = CatController::new(start);
        cc.coat = coat;
        cc.scale = SCALE_LARGE;
        match mode {
            "yarn" => {
                cc.yaw = 0.62;
                cc.pos = start;
                cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                cc.on_left_down();
                for _ in 0..14 {
                    cc.on_mouse_move(cc.cursor.add(Vec2::new(cc.yaw.cos() * 5.0, cc.yaw.sin() * 5.0)));
                    step(&mut cc, 0.016);
                }
            }
            "run" => {
                cc.yaw = 0.0;
                for _ in 0..26 {
                    cc.on_mouse_move(cc.cursor.add(Vec2::new(12.0, 0.0)));
                    step(&mut cc, 0.016);
                }
            }
            "meow" => {
                cc.yaw = PI * 0.5;
                cc.on_volume_key(true);
                step(&mut cc, 0.42);
            }
            "sleep" => {
                cc.yaw = 0.55;
                cc.pos = start;
                cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                step(&mut cc, 5.2);
            }
            "idle34" => {
                cc.yaw = 0.68;
                cc.pos = start;
                cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                step(&mut cc, 0.4);
            }
            "sit" => {
                cc.yaw = 2.42;
                cc.pos = start;
                cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                step(&mut cc, 1.8);
            }
            _ => {}
        }
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = cc.evaluate_pose();
        render_cat(&mut tile, &pose, cc.coat, cc.scale, false);
        let x_off = (idx as i32) * 222 - 22;
        banner.draw_pixmap(
            x_off,
            0,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    banner.save_png(assets_dir.join("preview.png")).unwrap();
}

/// Visual verification sheets for v0.5.1:
/// 1. 3-Layer Cat Occlusion + 3D Wrapped Stripes + Bengal + Image #3 Calico + Transparent Hollow Eyes + Composable Texture Matrix
/// 2. Upgraded Sharks (Hammerhead long tail, Whale Shark blunt broad snout, Boat-Wake Bow Splash, Head-First BarrelRoll)
///    + 3 Classic Blue Shark Cartoon Adaptations (based on Image #4) for user selection
/// 3. Updated Settings Panel (Appearance Tab with 3 Composable Texture Toggles + Cat Radial Menu with Bengal & Calico)
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v051_visual_verification_sheets() {
    use crate::render::sdf::fill_circle;
    use crate::species::appearance::AppearanceConfig;
    use crate::species::cat::DragStyle;
    use crate::species::shark::{render_shark, SharkController, SharkVariant};
    use crate::species::sparrow::SparrowVariant;
    use crate::species::SpeciesKind;
    use crate::ui::text::{draw_text, Align, FontFamily};
    use crate::ui::{render_panel, DragMode, Lang, PanelState, PanelTab, PanelTarget, PANEL_H, PANEL_W};
    use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Stroke};

    let start = Vec2::new(600.0, 500.0);

    // =========================================================================
    // Sheet 1: Cats 3-Layer Occlusion + 3D Stripes + Bengal + Calico + Texture Matrix
    // =========================================================================
    let cols = 6u32;
    let cw = 216u32;
    let ch = 228u32;
    let mut cat_sheet = Pixmap::new(cols * cw, 64 + 3 * ch).unwrap();
    cat_sheet.fill(Color::from_rgba8(244, 246, 250, 255));
    draw_text(
        &mut cat_sheet,
        "にゃんタッチ v0.5.1 貓咪升級實機驗收：豹貓 / 新三花 / 3D 曲面條紋 / 透明空心眼 / 可疊加三質地",
        0,
        14,
        (cols * cw) as i32,
        36,
        20,
        true,
        Align::Center,
        (26, 32, 44, 255),
        FontFamily::JhengHei,
    );

    let default_app = AppearanceConfig::default(); // sticker=true, velvet=true, felt=false
    let row1_specs: [(Coat, f32, &str); 6] = [
        (Coat::Bengal, 1.48, "豹貓 · 正面"),
        (Coat::Bengal, 0.25, "豹貓 · 側面玫瑰紋"),
        (Coat::Bengal, -1.52, "豹貓 · 背面（零透視）"),
        (Coat::Calico, 1.48, "新三花 · 八字白臉"),
        (Coat::Calico, 0.28, "新三花 · 側面橘黑鞍"),
        (Coat::Calico, -1.52, "新三花 · 背面（尾遮背）"),
    ];
    let row2_specs: [(Coat, f32, &str); 6] = [
        (Coat::Orange, 1.48, "橘貓 · 正面透明眼"),
        (Coat::Orange, 0.22, "橘貓 · 側身 3D 曲面紋"),
        (Coat::Orange, -1.52, "橘貓 · 背面（無木條感）"),
        (Coat::Black, 1.42, "黑貓 · 絲絨柔光"),
        (Coat::MaineCoon, 0.42, "銀緬因 · 3D 曲面紋"),
        (Coat::MaineCoonRed, 0.42, "紅棕緬因 · 絲絨柔光"),
    ];
    let row3_specs: [(Coat, AppearanceConfig, &str); 6] = [
        (
            Coat::Bengal,
            AppearanceConfig { sticker_border: true, velvet_shading: false, wool_felt: false, ..default_app },
            "① 僅貼紙外框",
        ),
        (
            Coat::Bengal,
            AppearanceConfig { sticker_border: true, velvet_shading: true, wool_felt: false, ..default_app },
            "② 預設（貼紙＋絲絨）",
        ),
        (
            Coat::Bengal,
            AppearanceConfig { sticker_border: false, velvet_shading: true, wool_felt: false, ..default_app },
            "③ 無外框絲絨柔光",
        ),
        (
            Coat::Bengal,
            AppearanceConfig { sticker_border: true, velvet_shading: true, wool_felt: true, ..default_app },
            "④ 貼紙＋絲絨＋羊毛氈",
        ),
        (
            Coat::Orange,
            AppearanceConfig { sticker_border: false, velvet_shading: false, wool_felt: true, ..default_app },
            "⑤ 橘貓 · 僅羊毛氈",
        ),
        (
            Coat::Calico,
            AppearanceConfig { sticker_border: true, velvet_shading: true, wool_felt: true, ..default_app },
            "⑥ 三花 · 全開疊加",
        ),
    ];

    let draw_cat_cell = |sheet: &mut Pixmap, col: u32, row: u32, coat: Coat, yaw: f32, app: &AppearanceConfig, title: &str| {
        let x0 = (col * cw) as i32;
        let y0 = (64 + row * ch) as i32;
        let mut c = CatController::new(start);
        c.coat = coat;
        c.appearance = *app;
        c.scale = SCALE_LARGE * 1.05;
        c.reset_stance(yaw);
        c.pos = start;
        c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
        step(&mut c, 0.35);
        let pose = c.evaluate_pose();
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_cat_with_appearance(&mut tile, &pose, coat, app, c.scale, false);
        sheet.draw_pixmap(x0 - 52, y0 - 44, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(sheet, title, x0, y0 + ch as i32 - 30, cw as i32, 24, 13, true, Align::Center, (44, 52, 68, 255), FontFamily::JhengHei);
    };

    for (ci, &(coat, yaw, lbl)) in row1_specs.iter().enumerate() {
        draw_cat_cell(&mut cat_sheet, ci as u32, 0, coat, yaw, &default_app, lbl);
    }
    for (ci, &(coat, yaw, lbl)) in row2_specs.iter().enumerate() {
        draw_cat_cell(&mut cat_sheet, ci as u32, 1, coat, yaw, &default_app, lbl);
    }
    for (ci, &(coat, app, lbl)) in row3_specs.iter().enumerate() {
        draw_cat_cell(&mut cat_sheet, ci as u32, 2, coat, 0.44, &app, lbl);
    }
    cat_sheet.save_png(out_dir().join("v051_cats_3layer_bengal_calico_velvet.png")).unwrap();

    // =========================================================================
    // Sheet 2: Upgraded Sharks + 3 Classic Blue Shark Cartoon Adaptations (Image #4)
    // =========================================================================
    let scw = 270u32;
    let sch = 264u32;
    let mut shark_sheet = Pixmap::new(scw * 4, 66 + sch * 2).unwrap();
    shark_sheet.fill(Color::from_rgba8(236, 243, 250, 255));
    draw_text(
        &mut shark_sheet,
        "鯊魚升級實機驗收（上排） ＋ 經典藍鯊卡通造型三選一 Demo（下排，參考圖 4）",
        0,
        14,
        (scw * 4) as i32,
        36,
        20,
        true,
        Align::Center,
        (22, 38, 56, 255),
        FontFamily::JhengHei,
    );

    let step_shark = |sc: &mut SharkController, secs: f32| {
        let n = (secs / 0.016).round() as usize;
        for _ in 0..n {
            sc.update(0.016);
        }
    };

    // Top row: 4 live upgraded shark captures
    for idx in 0..4usize {
        let mut sc = SharkController::new(start);
        sc.pos = start;
        sc.scale = 1.24;
        let title = match idx {
            0 => {
                sc.set_variant(SharkVariant::Hammerhead);
                sc.yaw = 0.25;
                sc.cursor = start.add(Vec2::new(sc.yaw.cos() * 140.0, sc.yaw.sin() * 140.0));
                step_shark(&mut sc, 0.45);
                "雙髻鯊 · 超長上尾鰭＋圓潤雙髻頭"
            }
            1 => {
                sc.set_variant(SharkVariant::WhaleShark);
                sc.yaw = 0.55;
                sc.cursor = start.add(Vec2::new(sc.yaw.cos() * 140.0, sc.yaw.sin() * 140.0));
                step_shark(&mut sc, 0.45);
                "鯨鯊 · 寬扁方正大頭＋寬展胸鰭"
            }
            2 => {
                sc.set_variant(SharkVariant::Classic);
                sc.cursor = start;
                step_shark(&mut sc, 3.8); // settle into DorsalCruise with live V-wake bow splash!
                "閒置破浪水花（移動才生成 V 字白浪）"
            }
            _ => {
                sc.set_variant(SharkVariant::Classic);
                sc.yaw = 0.12;
                sc.cursor = start.add(Vec2::new(80.0, 10.0));
                sc.on_wheel(-120);
                step_shark(&mut sc, 0.22); // mid head-first corkscrew roll!
                "滾輪翻身 · 頭部率先扭轉波浪跟進"
            }
        };
        let pose = sc.evaluate_pose();
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_shark(&mut tile, &pose, sc.scale, false);
        let x0 = (idx as u32 * scw) as i32;
        let y0 = 66i32;
        shark_sheet.draw_pixmap(x0 - 25, y0 - 38, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut shark_sheet, title, x0, y0 + sch as i32 - 32, scw as i32, 26, 13, true, Align::Center, (26, 44, 64, 255), FontFamily::JhengHei);
    }

    // Divider line between live row and Classic Blue Shark 3-Option Demo row
    let mut div_pb = PathBuilder::new();
    div_pb.move_to(24.0, (66 + sch) as f32);
    div_pb.line_to((scw * 4 - 24) as f32, (66 + sch) as f32);
    if let Some(p) = div_pb.finish() {
        let mut pt = Paint::default();
        pt.set_color(Color::from_rgba8(186, 204, 222, 255));
        shark_sheet.stroke_path(&p, &pt, &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None);
    }

    // Bottom row: Current Classic vs 3 Cartoon Adaptations of Image #4 (Great White / Mako Blue Shark!)
    let draw_classic_concept = |pm: &mut Pixmap, cx: f32, cy: f32, style_idx: usize| {
        let (dorsal_col, hi_col, belly_col, ink_col, body_len, body_thick, snout_sharp, eye_r, smile_teeth, outline_w) =
            match style_idx {
                1 => (
                    // Option A: Sleek Great White (忠實圖 4 流線比例、鋼藍灰背＋俐落純白腹、高挺背鰭、小露齒微笑)
                    Color::from_rgba8(102, 138, 166, 255),
                    Color::from_rgba8(142, 176, 202, 255),
                    Color::from_rgba8(248, 250, 252, 255),
                    Color::from_rgba8(28, 42, 56, 255),
                    1.08_f32,
                    0.92_f32,
                    1.15_f32,
                    4.2_f32,
                    true,
                    2.1_f32,
                ),
                2 => (
                    // Option B: Bold Anime Sticker Mako (短身 Q 版動漫貼紙風、亮海藍、大圓亮眼、粗墨線)
                    Color::from_rgba8(64, 134, 198, 255),
                    Color::from_rgba8(116, 184, 238, 255),
                    Color::from_rgba8(252, 253, 255, 255),
                    Color::from_rgba8(18, 30, 46, 255),
                    0.90_f32,
                    1.08_f32,
                    1.00_f32,
                    5.6_f32,
                    true,
                    3.0_f32,
                ),
                _ => (
                    // Option C: Plump Plushie Blue Shark (保留圖 4 尖吻新月尾，整體更圓潤布偶療癒、柔和淡藍灰)
                    Color::from_rgba8(112, 152, 184, 255),
                    Color::from_rgba8(158, 194, 222, 255),
                    Color::from_rgba8(250, 251, 253, 255),
                    Color::from_rgba8(38, 54, 72, 255),
                    0.86_f32,
                    1.24_f32,
                    0.86_f32,
                    5.0_f32,
                    false,
                    2.2_f32,
                ),
            };

        let lx = |x: f32| cx + x * body_len;
        let ly = |y: f32| cy + y * body_thick;

        // Build clean side-3/4 silhouette path matching Image #4!
        let mut pb = PathBuilder::new();
        // Snout tip (left-facing like Image #4!)
        let snout_x = cx - 86.0 * body_len * snout_sharp;
        let snout_y = cy - 10.0;
        pb.move_to(snout_x, snout_y);
        // Forehead -> tall swept triangular dorsal fin
        pb.quad_to(lx(-44.0), ly(-26.0), lx(-12.0), ly(-26.0));
        pb.quad_to(lx(4.0), ly(-52.0), lx(14.0), ly(-68.0)); // tall swept dorsal tip!
        pb.quad_to(lx(10.0), ly(-42.0), lx(16.0), ly(-20.0));
        // Sleek back -> tiny 2nd dorsal -> upper crescent caudal fin with notch!
        pb.quad_to(lx(42.0), ly(-14.0), lx(60.0), ly(-6.0));
        pb.quad_to(lx(76.0), ly(-28.0), lx(92.0), ly(-44.0)); // upper crescent tail tip!
        pb.quad_to(lx(80.0), ly(-16.0), lx(72.0), ly(-2.0));  // tail notch
        pb.quad_to(lx(78.0), ly(16.0), lx(84.0), ly(34.0));   // lower crescent tail lobe!
        pb.quad_to(lx(68.0), ly(18.0), lx(56.0), ly(8.0));
        // Belly -> swept pectoral fin -> ventral jaw -> snout
        pb.quad_to(lx(34.0), ly(18.0), lx(10.0), ly(20.0));
        pb.quad_to(lx(-16.0), ly(26.0), lx(-44.0), ly(18.0));
        pb.quad_to(lx(-68.0), ly(12.0), snout_x, snout_y);
        pb.close();

        if let Some(body_p) = pb.finish() {
            // Die-cut white sticker halo
            let mut st_p = Paint::default();
            st_p.set_color(Color::WHITE);
            st_p.anti_alias = true;
            pm.stroke_path(
                &body_p,
                &st_p,
                &Stroke { width: 8.5, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Stroke::default() },
                Transform::identity(),
                None,
            );
            pm.fill_path(&body_p, &st_p, FillRule::Winding, Transform::identity(), None);

            // Dorsal blue-grey fill
            let mut dp = Paint::default();
            dp.set_color(dorsal_col);
            dp.anti_alias = true;
            pm.fill_path(&body_p, &dp, FillRule::Winding, Transform::identity(), None);

            // Clipped belly countershading + top sheen + gills + mouth + pectoral fin
            if let Some(mut mask) = tiny_skia::Mask::new(pm.width(), pm.height()) {
                mask.fill_path(&body_p, FillRule::Winding, true, Transform::identity());
                // Soft top dorsal specular highlight
                let mut hp = PathBuilder::new();
                hp.move_to(snout_x + 14.0, ly(-14.0));
                hp.quad_to(lx(-26.0), ly(-22.0), lx(42.0), ly(-10.0));
                if let Some(hpath) = hp.finish() {
                    let mut hpt = Paint::default();
                    hpt.set_color(hi_col);
                    hpt.anti_alias = true;
                    pm.stroke_path(&hpath, &hpt, &Stroke { width: 5.0, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), Some(&mask));
                }
                // Crisp white countershaded belly (Image #4 wave line!)
                let mut bp = PathBuilder::new();
                bp.move_to(snout_x, snout_y + 2.0);
                bp.quad_to(lx(-54.0), ly(-4.0), lx(-22.0), ly(2.0));
                bp.quad_to(lx(14.0), ly(6.0), lx(60.0), ly(2.0));
                bp.line_to(lx(90.0), ly(46.0));
                bp.line_to(lx(-96.0), ly(46.0));
                bp.close();
                if let Some(bpath) = bp.finish() {
                    let mut bpt = Paint::default();
                    bpt.set_color(belly_col);
                    bpt.anti_alias = true;
                    pm.fill_path(&bpath, &bpt, FillRule::Winding, Transform::identity(), Some(&mask));
                }
                // 3 curved gill slits
                let mut gpt = Paint::default();
                gpt.set_color(ink_col);
                gpt.anti_alias = true;
                for g in 0..3 {
                    let gx = lx(-30.0 + g as f32 * 6.0);
                    let mut gp = PathBuilder::new();
                    gp.move_to(gx, ly(-7.0));
                    gp.quad_to(gx - 2.2, ly(0.0), gx + 0.5, ly(7.0));
                    if let Some(gpath) = gp.finish() {
                        pm.stroke_path(&gpath, &gpt, &Stroke { width: 1.7, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), Some(&mask));
                    }
                }
            }

            // Swept foreground pectoral fin
            let mut pec_pb = PathBuilder::new();
            pec_pb.move_to(lx(-18.0), ly(8.0));
            pec_pb.quad_to(lx(-6.0), ly(34.0), lx(14.0), ly(44.0));
            pec_pb.quad_to(lx(10.0), ly(22.0), lx(2.0), ly(8.0));
            pec_pb.close();
            if let Some(pp) = pec_pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(dorsal_col);
                pt.anti_alias = true;
                pm.fill_path(&pp, &pt, FillRule::Winding, Transform::identity(), None);
                let mut ip = Paint::default();
                ip.set_color(ink_col);
                ip.anti_alias = true;
                pm.stroke_path(&pp, &ip, &Stroke { width: outline_w, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None);
            }

            // Outer contour ink
            let mut ip = Paint::default();
            ip.set_color(ink_col);
            ip.anti_alias = true;
            pm.stroke_path(&body_p, &ip, &Stroke { width: outline_w, line_join: LineJoin::Round, ..Stroke::default() }, Transform::identity(), None);

            // Cute expressive eye + smile/teeth
            let ex = lx(-56.0);
            let ey = ly(-9.0);
            fill_circle(pm, ex, ey, eye_r, ink_col);
            fill_circle(pm, ex - eye_r * 0.30, ey - eye_r * 0.30, eye_r * 0.36, Color::WHITE);

            let mut mpb = PathBuilder::new();
            mpb.move_to(lx(-72.0), ly(4.0));
            mpb.quad_to(lx(-58.0), ly(9.5), lx(-44.0), ly(6.0));
            if let Some(mp) = mpb.finish() {
                if smile_teeth {
                    let mut rpt = Paint::default();
                    rpt.set_color(Color::from_rgba8(156, 46, 66, 255));
                    rpt.anti_alias = true;
                    pm.stroke_path(&mp, &rpt, &Stroke { width: 4.4, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None);
                    for ti in 0..3 {
                        let tx = lx(-64.0 + ti as f32 * 6.5);
                        let ty = ly(5.5 + if ti == 1 { 1.4 } else { 0.4 });
                        fill_circle(pm, tx, ty, 1.8, Color::WHITE);
                    }
                }
                pm.stroke_path(&mp, &ip, &Stroke { width: 1.9, line_cap: LineCap::Round, ..Stroke::default() }, Transform::identity(), None);
            }
        }
    };

    // Cell (0,1): Current Classic Shark for reference
    {
        let mut sc = SharkController::new(start);
        sc.set_variant(SharkVariant::Classic);
        sc.pos = start;
        sc.scale = 1.24;
        sc.yaw = 0.08;
        sc.cursor = start.add(Vec2::new(140.0, 10.0));
        step_shark(&mut sc, 0.40);
        let pose = sc.evaluate_pose();
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_shark(&mut tile, &pose, sc.scale, false);
        shark_sheet.draw_pixmap(-25, (66 + sch) as i32 - 38, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut shark_sheet, "現行版：經典藍鯊", 0, (66 + sch * 2) as i32 - 32, scw as i32, 26, 13, true, Align::Center, (64, 76, 92, 255), FontFamily::JhengHei);
    }

    let option_titles = [
        "方案 A：流線精悍大白鯊（最貼圖 4）",
        "方案 B：動漫 Q 版貼紙鯖鯊（亮眼鮮明）",
        "方案 C：圓潤布偶海藍鯊（軟萌療癒）",
    ];
    for i in 0..3usize {
        let x0 = ((i + 1) as u32 * scw) as i32;
        let y0 = (66 + sch) as i32;
        draw_classic_concept(&mut shark_sheet, x0 as f32 + scw as f32 * 0.5, y0 as f32 + sch as f32 * 0.48, i + 1);
        draw_text(&mut shark_sheet, option_titles[i], x0, y0 + sch as i32 - 32, scw as i32, 26, 13, true, Align::Center, (22, 48, 82, 255), FontFamily::JhengHei);
    }
    shark_sheet.save_png(out_dir().join("v051_sharks_upgraded_and_classic_demo.png")).unwrap();

    // =========================================================================
    // Sheet 3: Updated Panel (Cat Radial Wheel w/ Bengal & Calico + Appearance Tab w/ 3 Texture Chips)
    // =========================================================================
    let mut panel_sheet = Pixmap::new(PANEL_W * 2 + 24, PANEL_H + 44).unwrap();
    panel_sheet.fill(Color::from_rgba8(232, 236, 244, 255));
    draw_text(
        &mut panel_sheet,
        "左：新豹貓／三花圓盤造型選單　｜　右：外觀調色分頁（三組可自由疊加質地開關＋透明空心眼）",
        0,
        10,
        (PANEL_W * 2 + 24) as i32,
        28,
        15,
        true,
        Align::Center,
        (30, 38, 52, 255),
        FontFamily::JhengHei,
    );

    let mut st_radial = PanelState {
        lang: Lang::ZhTw,
        lang_menu_open: false,
        radial_species: Some(SpeciesKind::Cat),
        radial_anim: 1.0,
        tab: PanelTab::General,
        species: SpeciesKind::Cat,
        coat: Coat::Bengal,
        shark_variant: SharkVariant::Classic,
        sparrow_variant: SparrowVariant::TreeSparrow,
        drag_style: DragStyle::Cardboard,
        appearance: default_app,
        active_slot: crate::species::appearance::ColorSlot::Fur,
        hsv: (36.0, 0.67, 0.89),
        scale: SCALE_LARGE,
        editing_size: false,
        size_input_buf: [0; 4],
        size_input_len: 0,
        paused: false,
        show_dot: true,
        sound_enabled: false,
        manual_load: false,
        show_bones: false,
        hover: PanelTarget::Coat(Coat::Bengal),
        drag: DragMode::None,
    };
    let mut pm_left = Pixmap::new(PANEL_W, PANEL_H).unwrap();
    render_panel(&mut pm_left, &st_radial, 1.0);
    panel_sheet.draw_pixmap(8, 38, pm_left.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    st_radial.radial_species = None;
    st_radial.tab = PanelTab::Style;
    st_radial.hover = PanelTarget::ToggleVelvet;
    st_radial.appearance.wool_felt = true;
    let mut pm_right = Pixmap::new(PANEL_W, PANEL_H).unwrap();
    render_panel(&mut pm_right, &st_radial, 1.0);
    panel_sheet.draw_pixmap(PANEL_W as i32 + 16, 38, pm_right.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    panel_sheet.save_png(out_dir().join("v051_panel_textures_and_radial.png")).unwrap();
}

/// Visual verification & design demos for v0.5.2:
/// 1. `v052_sparrow_wings_and_shark_bite.png`: Live Sparrow 8.5-10.5 Hz wingbeat cycle + Shark 4-beat Dash & Bite cursor!
/// 2. `v052_classic_shark_shape_survey.png`: Current Classic vs 3 Image-#4 shape directions rendered in REAL 2.5D SDF style!
/// 3. `v052_maine_coon_reference_demo.png`: Ultra-fidelity feathery watercolor-fur Maine Coon demo matching Reference Image #1!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v052_sparrow_shark_and_demos() {
    use crate::math::{lerp, project, Projected, Vec3};
    use crate::render::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};
    use crate::species::cat::CatRigPose;
    use crate::species::shark::{render_shark, render_shark_cursor_dot_for_variant, SharkController, SharkVariant};
    use crate::species::sparrow::{render_sparrow, SparrowController, SparrowVariant};
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(600.0, 500.0);

    // =========================================================================
    // Sheet 1: Live Sparrow Smooth Wingbeat (5 frames) + Live Shark Dash & Bite (4 beats)
    // =========================================================================
    let cw1 = 230u32;
    let ch1 = 240u32;
    let mut live_sheet = Pixmap::new(cw1 * 5, 62 + ch1 * 2).unwrap();
    live_sheet.fill(Color::from_rgba8(242, 246, 252, 255));
    draw_text(
        &mut live_sheet,
        "實機驗證：上排 球雀 8.5–10.5 Hz 彈性折肘拍翅＋羽影殘影　｜　下排 鯊魚點擊衝刺撲咬游標（Dash & Bite）",
        0,
        14,
        (cw1 * 5) as i32,
        34,
        18,
        true,
        Align::Center,
        (24, 34, 48, 255),
        FontFamily::JhengHei,
    );

    // Row 1: Sparrow smooth wingbeat 5-frame sequence during FlapGlide!
    let mut sp = SparrowController::new(start);
    sp.set_variant(SparrowVariant::TreeSparrow);
    sp.scale = 1.28;
    sp.pos = start;
    // Drive into steady FlapGlide by moving cursor briskly
    for k in 0..22 {
        sp.on_mouse_move(start.add(Vec2::new(160.0 + k as f32 * 18.0, 14.0)));
        sp.update(0.016);
    }
    let sp_labels = [
        "① 下撲起點（全展）",
        "② 下撲中段（羽影殘影）",
        "③ 下撲末段（45°羽尖跟隨）",
        "④ 上揮收肘（減阻 28%）",
        "⑤ 回升準備（絲滑銜接）",
    ];
    for fi in 0..5usize {
        if fi > 0 {
            for _ in 0..2 {
                sp.on_mouse_move(sp.cursor.add(Vec2::new(16.0, 0.0)));
                sp.update(0.016);
            }
        }
        let pose = sp.evaluate_pose();
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_sparrow(&mut tile, &pose, sp.scale, false);
        let x0 = (fi as u32 * cw1) as i32;
        let y0 = 62i32;
        live_sheet.draw_pixmap(x0 - 45, y0 - 44, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut live_sheet, sp_labels[fi], x0, y0 + ch1 as i32 - 30, cw1 as i32, 24, 12, true, Align::Center, (42, 52, 68, 255), FontFamily::JhengHei);
    }

    // Row 2: Shark 4-beat Dash & Bite cursor (drawing the actual cursor dot in world-relative screen space!)
    let mut sk = SharkController::new(start);
    sk.set_variant(SharkVariant::Classic);
    sk.scale = 1.18;
    sk.pos = start;
    sk.yaw = 0.05;
    let cursor_target = start.add(Vec2::new(112.0, 6.0));
    sk.cursor = cursor_target;
    for _ in 0..8 {
        sk.update(0.016);
    }
    sk.pos = start;
    sk.cursor = cursor_target;
    sk.on_click(PawSide::Left);

    let bite_frames: [(usize, &str); 5] = [
        (4, "① 蓄力微退（瞄準游標）"),
        (10, "② 高速衝刺（大張鯊口）"),
        (17, "③ 咬合瞬間（正中游標！）"),
        (21, "④ 水花爆開（笑眼喀嚓）"),
        (30, "⑤ 滿意腮紅回彈巡航"),
    ];
    let dot_pm = render_shark_cursor_dot_for_variant(24, SharkVariant::Classic);
    let mut step_done = 0usize;
    for (fi, &(target_step, lbl)) in bite_frames.iter().enumerate() {
        while step_done < target_step {
            sk.update(0.016);
            step_done += 1;
        }
        let pose = sk.evaluate_pose();
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_shark(&mut tile, &pose, sk.scale, false);

        // Anchor camera on midpoint between start and cursor so you visibly SEE the shark dash onto the dot!
        let cam_world = start.lerp(cursor_target, 0.45);
        let x0 = (fi as u32 * cw1) as i32;
        let y0 = (62 + ch1) as i32;
        let shark_dx = (sk.pos.x - cam_world.x) * 0.72;
        let shark_dy = (sk.pos.y - cam_world.y) * 0.72;
        let dot_dx = (cursor_target.x - cam_world.x) * 0.72;
        let dot_dy = (cursor_target.y - cam_world.y) * 0.72;
        let cell_cx = x0 as f32 + cw1 as f32 * 0.5;
        let cell_cy = y0 as f32 + ch1 as f32 * 0.50;

        // Draw target cursor dot first so shark chomps visibly onto it!
        live_sheet.draw_pixmap(
            (cell_cx + dot_dx - 12.0).round() as i32,
            (cell_cy + dot_dy - 12.0).round() as i32,
            dot_pm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        live_sheet.draw_pixmap(
            (cell_cx + shark_dx - SIZE as f32 * 0.5).round() as i32,
            (cell_cy + shark_dy - SIZE as f32 * 0.64).round() as i32,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        draw_text(&mut live_sheet, lbl, x0, y0 + ch1 as i32 - 30, cw1 as i32, 24, 12, true, Align::Center, (22, 46, 72, 255), FontFamily::JhengHei);
    }
    live_sheet.save_png(out_dir().join("v052_sparrow_wings_and_shark_bite.png")).unwrap();

    // =========================================================================
    // Sheet 2: Classic Blue Shark Shape-Match Survey (100% REAL 2.5D SDF Sticker Style!)
    // =========================================================================
    let scw = 276u32;
    let sch = 250u32;
    let mut survey_sheet = Pixmap::new(scw * 4, 66 + sch * 2).unwrap();
    survey_sheet.fill(Color::from_rgba8(236, 243, 250, 255));
    draw_text(
        &mut survey_sheet,
        "經典藍鯊「維持現行 2.5D 貼紙畫風 ＋ 還原參考圖 4 身形」三方向實機對照（上排側面 / 下排 3/4 視角）",
        0,
        14,
        (scw * 4) as i32,
        36,
        18,
        true,
        Align::Center,
        (20, 38, 58, 255),
        FontFamily::JhengHei,
    );

    // Helper: morph a real `SharkRigPose` into our 3 Image-#4 shape directions using the EXACT live SDF engine!
    let build_shaped_shark_pose = |yaw: f32, dir_mode: usize| -> crate::species::shark::SharkRigPose {
        let mut sc = SharkController::new(start);
        sc.set_variant(SharkVariant::Classic);
        sc.pos = start;
        sc.yaw = yaw;
        sc.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
        for _ in 0..16 {
            sc.update(0.016);
        }
        sc.yaw = yaw;
        let mut pose = sc.evaluate_pose();
        if dir_mode == 0 {
            return pose; // Current Classic unmodified!
        }

        // Local-to-world transform matching pose.yaw / base_y
        let base_y = 18.2_f32;
        let tw = |p: Vec3| -> Vec3 {
            let r = p.rotate_y(pose.yaw);
            Vec3::new(r.x, r.y + base_y, r.z)
        };

        // Shape parameters per direction (matching Image #4 Great White / Mako!)
        let (sx, sr, d_h, d_sweep, pec_span, pec_back, tail_ux, tail_uy, tail_lx, tail_ly, mouth_grin) =
            match dir_mode {
                1 => (
                    // 方向 A：高還原流線大白鯊（最貼圖 4！長尖吻、修長流線身、超高銳利背鰭、長鐮刀胸鰭、大深叉新月尾）
                    [38.5_f32, 23.0, 10.2, -1.0, -11.5, -20.5, -28.0, -34.5],
                    [1.55_f32, 7.6, 11.4, 10.6, 8.2, 5.5, 3.4, 2.2],
                    30.5_f32, -8.5_f32, 29.5_f32, -14.5_f32, -19.5_f32, 23.5_f32, -13.5_f32, -16.0_f32, 0.0_f32,
                ),
                2 => (
                    // 方向 B：桌面黃金平衡比例（推薦！85% 圖 4 尖吻＋高背鰭＋大新月尾，同時保留桌寵圓潤份量感）
                    [35.2_f32, 21.0, 9.4, -1.2, -11.0, -19.4, -26.6, -32.6],
                    [1.85_f32, 8.4, 12.2, 11.4, 8.9, 6.1, 3.9, 2.5],
                    28.2_f32, -7.2_f32, 26.8_f32, -12.6_f32, -17.4_f32, 20.5_f32, -12.2_f32, -13.8_f32, 0.0_f32,
                ),
                _ => (
                    // 方向 C：帥氣微露齒獵手版（方向 B 黃金流線比例 ＋ 圖 4 招牌微張露白牙微笑！）
                    [35.6_f32, 21.2, 9.5, -1.2, -11.0, -19.5, -26.8, -32.8],
                    [1.80_f32, 8.3, 12.1, 11.3, 8.8, 6.0, 3.8, 2.45],
                    29.2_f32, -7.8_f32, 27.6_f32, -13.2_f32, -18.0_f32, 21.4_f32, -12.6_f32, -14.4_f32, 0.34_f32,
                ),
            };

        let sy = [1.8_f32, 0.7, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0];
        let mut lsp = [Vec3::default(); 8];
        for i in 0..8 {
            let z = pose.spine_wave_z[i] * 0.75;
            lsp[i] = Vec3::new(sx[i], sy[i], z);
            pose.spine[i] = tw(lsp[i]);
        }
        pose.spine_radii = sr;

        // Tall swept triangular dorsal fin (Image #4 signature!)
        let s3 = lsp[3];
        let d_loc = [
            Vec3::new(s3.x + 7.2, s3.y + 9.0, s3.z),
            Vec3::new(s3.x + 0.8, s3.y + d_h * 0.66, s3.z),
            Vec3::new(s3.x + d_sweep, s3.y + d_h, s3.z),
            Vec3::new(s3.x - 3.6, s3.y + d_h * 0.58, s3.z),
            Vec3::new(s3.x - 5.2, s3.y + 8.6, s3.z),
        ];
        for i in 0..5 {
            pose.dorsal[i] = tw(d_loc[i]);
        }
        pose.dorsal_radii = [4.4, 3.2, 1.45, 2.4, 3.8];

        // Long sleek swept scythe pectoral fins
        let s2 = lsp[2];
        for (pec, side) in [(&mut pose.pec_l, -1.0_f32), (&mut pose.pec_r, 1.0_f32)] {
            pec[0] = tw(Vec3::new(s2.x + 2.4, s2.y - 3.6, s2.z + side * 8.4));
            pec[1] = tw(Vec3::new(s2.x + pec_back * 0.45, s2.y - 6.6, s2.z + side * (pec_span * 0.68)));
            pec[2] = tw(Vec3::new(s2.x + pec_back, s2.y - 9.2, s2.z + side * pec_span));
            pec[3] = tw(Vec3::new(s2.x - 5.6, s2.y - 4.2, s2.z + side * 8.0));
        }
        pose.pec_radii = [4.0, 3.0, 1.45, 3.0];

        // Big dramatic deep-forked lunate crescent tail (Image #4!)
        let s7 = lsp[7];
        let c_loc = [
            s7,
            Vec3::new(s7.x + tail_ux * 0.44, s7.y + tail_uy * 0.48, s7.z),
            Vec3::new(s7.x + tail_ux, s7.y + tail_uy, s7.z),
            Vec3::new(s7.x + tail_lx * 0.46, s7.y + tail_ly * 0.48, s7.z),
            Vec3::new(s7.x + tail_lx, s7.y + tail_ly, s7.z),
            Vec3::new(s7.x - 5.2, s7.y + 1.0, s7.z),
        ];
        for i in 0..6 {
            pose.caudal[i] = tw(c_loc[i]);
        }
        pose.caudal_radii = [2.6, 2.9, 1.25, 2.4, 1.25, 2.0];
        pose.mouth_open = mouth_grin;
        pose.head_yaw = pose.yaw;
        pose
    };

    let survey_titles = [
        "現行版經典藍鯊（基準對照）",
        "方向 A：高還原流線大白鯊",
        "方向 B：桌面黃金平衡比例（推薦）",
        "方向 C：微露齒帥氣獵手版",
    ];
    for row in 0..2usize {
        let yaw = if row == 0 { 0.08_f32 } else { 0.62_f32 };
        for col in 0..4usize {
            let pose = build_shaped_shark_pose(yaw, col);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            render_shark(&mut tile, &pose, 1.18, false);
            let x0 = (col as u32 * scw) as i32;
            let y0 = (66 + row as u32 * sch) as i32;
            survey_sheet.draw_pixmap(x0 - 22, y0 - 40, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            if row == 1 {
                draw_text(&mut survey_sheet, survey_titles[col], x0, y0 + sch as i32 - 32, scw as i32, 26, 13, true, Align::Center, (22, 44, 68, 255), FontFamily::JhengHei);
            } else {
                let tag = if col == 0 { "側面 · 現行版" } else { "側面 · 還原圖 4 輪廓" };
                draw_text(&mut survey_sheet, tag, x0, y0 + sch as i32 - 28, scw as i32, 22, 12, false, Align::Center, (76, 92, 112, 255), FontFamily::JhengHei);
            }
        }
    }
    survey_sheet.save_png(out_dir().join("v052_classic_shark_shape_survey.png")).unwrap();

    // =========================================================================
    // Sheet 3: Silky Painterly Watercolor-Plush Maine Coon Demo (Matching Reference Image #1!)
    // Built on our smooth 2.5D SDF silhouette + 3D Gaussian Velvet base + soft flowing
    // watercolor fur washes, cascading cream chest mane, espresso shoulder plumes w/ fine white
    // hair highlights, soft lynx tufts, coral nose, and fiery-to-espresso brushed plume tail!
    // =========================================================================
    let mw = 310u32;
    let mh = 340u32;
    let mut mc_sheet = Pixmap::new(mw * 3, 66 + mh).unwrap();
    mc_sheet.fill(Color::from_rgba8(252, 250, 246, 255));
    draw_text(
        &mut mc_sheet,
        "緬因貓「水彩絲絨毛流」重製 Demo（還原圖 1：柔順奶油胸毛瀑布＋深咖啡肩羽白絲＋柔光耳尖簇＋火紅黑尖蓬尾）",
        0,
        14,
        (mw * 3) as i32,
        36,
        14,
        true,
        Align::Center,
        (46, 32, 26, 255),
        FontFamily::JhengHei,
    );

    let draw_silky_strand = |pm: &mut Pixmap,
                             x0: f32,
                             y0: f32,
                             cx: f32,
                             cy: f32,
                             x1: f32,
                             y1: f32,
                             w: f32,
                             col: Color,
                             mask: Option<&tiny_skia::Mask>| {
        stroke_quad_masked(pm, (x0, y0), (cx, cy), (x1, y1), w, col, mask);
    };

    let render_watercolor_maine_coon = |pose: &CatRigPose, scale: f32| -> Pixmap {
        use crate::species::appearance::AppearanceConfig;
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        let mut base_app = AppearanceConfig::default();
        base_app.sticker_border = true;
        base_app.velvet_shading = true;
        base_app.wool_felt = false;
        base_app.colors.fur = Some([224, 146, 86]);
        base_app.colors.stripe = Some([198, 108, 56]);
        base_app.colors.bib = Some([252, 236, 210]);
        render_cat_with_appearance(&mut tile, pose, Coat::Black, &base_app, scale, false);

        let tw = tile.width() as usize;
        let th = tile.height() as usize;
        let mut body_mask = tiny_skia::Mask::new(tile.width(), tile.height()).unwrap();
        {
            let pixels = tile.pixels();
            let mdata = body_mask.data_mut();
            for i in 0..tw * th {
                let p = pixels[i];
                if p.alpha() > 160 && !(p.red() >= 238 && p.green() >= 238 && p.blue() >= 234) {
                    mdata[i] = p.alpha();
                }
            }
        }

        let s = scale * 1.15;
        let origin = Vec2::new(SIZE as f32 * 0.5, SIZE as f32 * 0.64);
        let proj = |p: Vec3| project(p, origin, s);
        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
        let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
        let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();
        let vdir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
        let mask_ref = Some(&body_mask);

        let w_auburn = Color::from_rgba8(196, 86, 44, 155);
        let w_auburn_deep = Color::from_rgba8(168, 66, 36, 170);
        let w_espresso = Color::from_rgba8(54, 30, 22, 225);
        let w_espresso_dark = Color::from_rgba8(32, 18, 14, 235);
        let w_cream = Color::from_rgba8(252, 238, 214, 235);
        let w_ivory = Color::from_rgba8(255, 248, 236, 230);
        let w_white_wisp = Color::from_rgba8(255, 252, 246, 215);
        let w_cheek = Color::from_rgba8(212, 88, 56, 155);
        let w_nose = Color::from_rgba8(192, 68, 66, 255);
        let w_ink = Color::from_rgba8(42, 26, 20, 235);

        // 1. Soft painterly auburn flank & back washes
        for i in 0..spine_p.len() - 1 {
            let a = spine_p[i];
            let b = spine_p[i + 1];
            stroke_line_masked(&mut tile, a.x, a.y - 4.0 * s, b.x, b.y - 4.0 * s, 9.5 * s, w_auburn, mask_ref);
        }

        // 2. Signature Reference Image #1 deep-espresso shoulder/forearm plumes with silky white hair wisps
        for (li, leg) in pose.legs.iter().enumerate() {
            let sh = proj(leg.shoulder);
            let kn = proj(leg.knee);
            let pt = proj(leg.paw_tip);
            let r = leg.radius * 1.15 * s;

            if li < 2 {
                let side = if sh.x < spine_p[3].x { -1.0_f32 } else { 1.0_f32 };
                fill_ellipse_rot(&mut tile, sh.x + side * 2.0 * s, lerp(sh.y, kn.y, 0.45), 6.2 * s, 9.2 * s, side * 0.25, w_espresso, mask_ref);
                fill_ellipse_rot(&mut tile, sh.x + side * 3.0 * s, lerp(sh.y, kn.y, 0.55), 4.2 * s, 7.6 * s, side * 0.30, w_espresso_dark, mask_ref);
                for k in 0..4 {
                    let fk = k as f32 / 3.0;
                    let sx = sh.x + side * (0.5 + fk * 3.4) * s;
                    let sy = sh.y - 3.5 * s + fk * 2.2 * s;
                    draw_silky_strand(
                        &mut tile,
                        sx,
                        sy,
                        sx + side * 1.8 * s,
                        sy + 5.8 * s,
                        sx + side * 1.2 * s,
                        sy + 11.2 * s,
                        0.95 * s,
                        w_white_wisp,
                        mask_ref,
                    );
                }
            } else {
                fill_ellipse_rot(&mut tile, sh.x, lerp(sh.y, kn.y, 0.40), 5.6 * s, 7.2 * s, 0.0, w_auburn_deep, mask_ref);
            }

            fill_ellipse_rot(&mut tile, pt.x, pt.y + 0.5 * s, r * 0.92, r * 0.68, 0.0, w_cream, mask_ref);
            stroke_line_masked(&mut tile, pt.x - r * 0.26, pt.y - r * 0.05, pt.x - r * 0.26, pt.y + r * 0.62, 0.75 * s, w_espresso, mask_ref);
            stroke_line_masked(&mut tile, pt.x + r * 0.26, pt.y - r * 0.05, pt.x + r * 0.26, pt.y + r * 0.62, 0.75 * s, w_espresso, mask_ref);
        }

        // 3. Cascading luminous cream-ivory chest mane waterfall
        let fwd_body = pose.spine[4].sub(pose.spine[0]).normalized();
        let chest_vis = fwd_body.dot(vdir);
        if chest_vis > -0.10 {
            let chest_top = proj(pose.spine[4].add(fwd_body.scale(pose.spine_radii[4] * 0.48)));
            let sq = (0.48 + 0.52 * chest_vis.max(0.0)).clamp(0.48, 1.0);
            fill_ellipse_rot(&mut tile, chest_top.x, chest_top.y + 6.5 * s, 9.6 * s * sq, 12.8 * s, 0.0, w_cream, mask_ref);
            for k in -4i32..=4 {
                let f = k as f32 / 4.0;
                let x0 = chest_top.x + f * 7.8 * s * sq;
                let y0 = chest_top.y - 3.5 * s + f.abs() * 2.0 * s;
                let len = (17.5 - f.abs() * 6.5) * s;
                draw_silky_strand(
                    &mut tile,
                    x0,
                    y0,
                    x0 + f * 1.4 * s * sq,
                    y0 + len * 0.55,
                    chest_top.x + f * 3.2 * s * sq,
                    y0 + len,
                    (2.8 - f.abs() * 0.8) * s,
                    w_ivory,
                    mask_ref,
                );
            }
            for &fx in &[-0.45_f32, 0.0, 0.45] {
                let x0 = chest_top.x + fx * 6.0 * s * sq;
                let y0 = chest_top.y + 1.5 * s;
                draw_silky_strand(
                    &mut tile,
                    x0,
                    y0,
                    x0 + fx * 0.8 * s,
                    y0 + 7.5 * s,
                    x0 + fx * 0.3 * s,
                    y0 + 13.0 * s,
                    0.85 * s,
                    Color::from_rgba8(198, 136, 86, 140),
                    mask_ref,
                );
            }
        }

        // 4. Fiery-auburn -> deep-espresso brushed plume tail (smooth tangent highlights, zero cactus spikes!)
        let tail_n = tail_p.len();
        for i in 0..tail_n - 1 {
            let f = i as f32 / (tail_n - 1) as f32;
            let a = tail_p[i];
            let b = tail_p[i + 1];
            let col = if f < 0.32 {
                w_auburn_deep
            } else if f < 0.62 {
                w_espresso
            } else {
                w_espresso_dark
            };
            stroke_line_masked(&mut tile, a.x, a.y, b.x, b.y, (8.6 + (f * PI).sin() * 3.8) * s, col, mask_ref);
            if f > 0.35 {
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let len = dx.hypot(dy).max(1.0);
                let nx = -dy / len;
                let ny = dx / len;
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let ox = nx * side * 2.2 * s;
                let oy = ny * side * 2.2 * s;
                stroke_line_masked(&mut tile, a.x + ox, a.y + oy, b.x + ox * 1.15, b.y + oy * 1.15, 0.90 * s, w_white_wisp, mask_ref);
            }
        }

        // 5. Soft Head Watercolor Details: Inner Ear Peach + White Furnishings + Delicate Lynx Tufts + Auburn Cheeks + Coral Nose + Fine Whiskers!
        let head_fwd = Vec3::new(1.0, 0.0, 0.0).rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);
        let front_ear = head_fwd.dot(vdir) > 0.08;
        for ear in [ear_l_p.as_slice(), ear_r_p.as_slice()] {
            if front_ear {
                stroke_line_masked(&mut tile, ear[1].x, ear[1].y + 1.0 * s, ear[2].x, ear[2].y, 3.8 * s, Color::from_rgba8(248, 198, 174, 225), mask_ref);
                stroke_line_masked(&mut tile, ear[1].x, ear[1].y + 1.2 * s, ear[2].x, ear[2].y + 0.5 * s, 1.3 * s, w_ivory, mask_ref);
            }
            stroke_line_masked(&mut tile, ear[2].x, ear[2].y, ear[3].x, ear[3].y, 3.4 * s, w_espresso, mask_ref);
            let dx = ear[3].x - ear[1].x;
            let dy = ear[3].y - ear[1].y;
            let len = dx.hypot(dy).max(1.0);
            let ux = dx / len;
            let uy = dy / len;
            draw_silky_strand(
                &mut tile,
                ear[3].x,
                ear[3].y,
                ear[3].x + ux * 3.0 * s,
                ear[3].y + uy * 3.2 * s - 1.5 * s,
                ear[3].x + ux * 6.0 * s,
                ear[3].y + uy * 5.2 * s - 2.2 * s,
                1.35 * s,
                w_espresso_dark,
                None,
            );
        }

        let project_head = |az: f32, el: f32| -> Option<(Projected, f32)> {
            let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
            let wd = local.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);
            let d = wd.dot(vdir);
            if d < 0.08 {
                return None;
            }
            let wp = pose.head.add(Vec3::new(wd.x * pose.head_rx * 0.96, wd.y * pose.head_ry * 0.96, wd.z * pose.head_rx * 0.96));
            Some((proj(wp), d))
        };

        for side in [-1.0_f32, 1.0] {
            if let Some((cp, f)) = project_head(side * 0.72, -0.02) {
                fill_ellipse_rot(&mut tile, cp.x, cp.y, 6.2 * s * f.clamp(0.45, 1.0), 3.8 * s, side * 0.14, w_cheek, mask_ref);
            }
        }
        if let Some((mp, f)) = project_head(0.0, -0.34) {
            fill_ellipse_rot(&mut tile, mp.x, mp.y + 0.6 * s, 6.4 * s * f.clamp(0.5, 1.0), 4.2 * s, 0.0, w_ivory, mask_ref);
        }
        for az in [-0.22_f32, 0.0, 0.22] {
            if let (Some((a, _)), Some((b, _))) = (project_head(az, 0.86), project_head(az * 0.82, 0.44)) {
                stroke_line_masked(&mut tile, a.x, a.y, b.x, b.y, 1.25 * s, w_auburn_deep, mask_ref);
            }
        }
        if let Some((np, f)) = project_head(0.0, -0.17) {
            let fw = f.clamp(0.5, 1.0);
            fill_ellipse_rot(&mut tile, np.x, np.y, 2.2 * s * fw, 1.45 * s, 0.0, w_nose, mask_ref);
            if f > 0.35 {
                let mw = 3.8 * s * fw;
                stroke_quad_masked(&mut tile, (np.x, np.y + 1.3 * s), (np.x - mw * 0.5, np.y + 3.6 * s), (np.x - mw, np.y + 2.1 * s), 1.0 * s, w_ink, mask_ref);
                stroke_quad_masked(&mut tile, (np.x, np.y + 1.3 * s), (np.x + mw * 0.5, np.y + 3.6 * s), (np.x + mw, np.y + 2.1 * s), 1.0 * s, w_ink, mask_ref);
            }
            for side in [-1.0_f32, 1.0] {
                if let Some((wp, wf)) = project_head(side * 0.48, -0.22) {
                    if wf > 0.25 {
                        for wj in -1..=1 {
                            let dy = wj as f32 * 1.9 * s;
                            stroke_line_masked(
                                &mut tile,
                                wp.x,
                                wp.y + dy * 0.35,
                                wp.x + side * 11.5 * s * wf.clamp(0.5, 1.0),
                                wp.y + dy * 1.15 - 0.8 * s,
                                0.72 * s,
                                Color::from_rgba8(142, 94, 68, 175),
                                None,
                            );
                        }
                    }
                }
            }
        }
        for side in [-1.0_f32, 1.0] {
            if let Some((ep, f)) = project_head(side * 0.50, 0.05) {
                let rx = 3.55 * s * f.clamp(0.38, 1.0);
                let ry = 4.65 * s;
                crate::render::sdf::stroke_ellipse_rot(&mut tile, ep.x, ep.y, rx, ry, 0.0, 1.75 * s, Color::from_rgba8(244, 196, 56, 255));
            }
        }
        tile
    };

    let mc_views: [(f32, bool, &str); 3] = [
        (1.52, true, "正面坐姿（奶油胸毛瀑布＋深咖啡肩羽白絲）"),
        (0.58, false, "3/4 站姿（水彩漸層柔光＋細膩耳尖簇）"),
        (0.12, false, "側面視角（火紅漸層深黑蓬尾＋白高光）"),
    ];
    for (idx, &(yaw, sit, lbl)) in mc_views.iter().enumerate() {
        let mut c = CatController::new(start);
        c.coat = Coat::MaineCoonRed;
        c.scale = SCALE_LARGE * 1.18;
        c.reset_stance(yaw);
        c.pos = start;
        c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
        if sit {
            step(&mut c, 3.0);
        } else {
            step(&mut c, 0.35);
        }
        let pose = c.evaluate_pose();
        let tile = render_watercolor_maine_coon(&pose, c.scale);
        let x0 = (idx as u32 * mw) as i32;
        let y0 = 66i32;
        mc_sheet.draw_pixmap(x0 - 5, y0 - 14, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut mc_sheet, lbl, x0, y0 + mh as i32 - 34, mw as i32, 26, 12, true, Align::Center, (62, 40, 32, 255), FontFamily::JhengHei);
    }
    mc_sheet.save_png(out_dir().join("v052_maine_coon_reference_demo.png")).unwrap();
}

/// Visual prototypes & design forks for v0.5.3 (`poteto-mode: prototype + visual-parity`):
/// 1. `v053_classic_shark_hammerhead_base_demo.png`: Classic Blue Shark rebuilt on Hammerhead's sleek body model (3 variants vs Hammerhead reference)
/// 2. `v053_cat_3d_surface_patterns_demo.png`: True 3D Per-Pixel Surface Shader for Orange Tabby, Bengal (hollow rosettes), and Calico (current vs Style A vs Style B)
/// 3. `v053_maine_coon_3d_watercolor_demo.png`: Rewritten 3D Fur-Flow Anisotropic Watercolor Shader for Maine Coon (Style A Soft Storybook vs Style B Rich Watercolor Brushstrokes + Silver Maine Coon)
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v053_shark_and_3d_cat_demos() {
    use crate::math::{lerp, project, smoothstep, Projected, Vec3, ELEVATION_RAD};
    use crate::render::sdf::{fill_circle, marching_squares_path, smin, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule};
    use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};
    use crate::render::texture::apply_surface_textures;
    use crate::species::cat::CatRigPose;
    use crate::species::shark::{render_shark, SharkCap, SharkController};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};
    use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, Stroke};

    let start = Vec2::new(500.0, 500.0);

    // =========================================================================
    // DEMO 1: Classic Blue Shark built on Hammerhead's sleek body model!
    // =========================================================================
    let build_hammerhead_blue_shark = |yaw: f32, variant_mode: usize| -> Pixmap {
        let mut sh = SharkController::new(start);
        sh.set_variant(SharkVariant::Hammerhead);
        sh.set_scale(SCALE_LARGE * 1.12);
        sh.pos = start;
        sh.yaw = yaw;
        sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
        for _ in 0..14 {
            sh.update(0.016);
        }
        let mut pose = sh.evaluate_pose();

        if variant_mode > 0 {
            // Inherit Hammerhead's sleek streamlined torso, tall sickle dorsal, & long sweeping tail,
            // switch palette/markings to Classic Ocean-Blue Shark, strip T-bar cephalofoil,
            // and sculpt Reference Image #4's sharp conical predatory snout!
            pose.variant = SharkVariant::Classic;
            pose.head_caps.clear();

            // Forward unit vector along current head orientation
            let fwd = pose.spine[0].sub(pose.spine[2]).normalized();
            let up = Vec3::new(0.0, 1.0, 0.0);
            let s1 = pose.spine[1];
            let s2 = pose.spine[2];

            // Sleek tapered Great White / Blue Shark conical snout (Image #4)
            let snout_ext = match variant_mode {
                1 => 12.2_f32,
                2 => 12.8_f32,
                _ => 13.4_f32,
            };
            pose.spine[0] = s1.add(fwd.scale(snout_ext)).add(up.scale(1.85));
            pose.spine[1] = s2.add(fwd.scale(11.4)).add(up.scale(0.95));
            pose.spine_radii[0] = 1.35;
            pose.spine_radii[1] = 7.1;
            pose.spine_radii[2] = 11.9;
            pose.spine_radii[3] = 11.2;
            pose.spine_radii[4] = 8.6;
            pose.spine_radii[5] = 5.9;
            pose.spine_radii[6] = 3.7;
            pose.spine_radii[7] = 2.35;

            // Balanced sweeping lunate crescent lower caudal lobe matching Image #4
            let s7 = pose.spine[7];
            let tail_back = pose.spine[7].sub(pose.spine[6]).normalized();
            let upper_scale = if variant_mode == 3 { 1.06 } else { 0.96 };
            pose.caudal[1] = s7.add(pose.caudal[1].sub(s7).scale(upper_scale));
            pose.caudal[2] = s7.add(pose.caudal[2].sub(s7).scale(upper_scale));
            let lower_drop = if variant_mode == 3 { -14.2 } else { -12.6 };
            let lower_back = if variant_mode == 3 { 13.0 } else { 11.4 };
            pose.caudal[3] = s7.add(tail_back.scale(lower_back * 0.48)).add(up.scale(lower_drop * 0.48));
            pose.caudal[4] = s7.add(tail_back.scale(lower_back)).add(up.scale(lower_drop));
            pose.caudal_radii = [2.6, 2.85, 1.25, 2.45, 1.25, 1.9];

            // Option 2: subtle predatory toothy grin (Image #4 mouth!)
            if variant_mode == 2 {
                pose.mouth_open = 0.28;
            }

            // Option 3: taller predatory dorsal + iconic Image #4 small second rear dorsal fin!
            if variant_mode == 3 {
                pose.dorsal[2] = pose.dorsal[2].add(up.scale(2.8));
                pose.dorsal_radii = [4.5, 3.4, 1.55, 2.45, 3.8];
                // Add second small rear dorsal fin via head_caps (blended cleanly into torso SDF!)
                let s5 = pose.spine[5];
                let s6 = pose.spine[6];
                let d2_base = s5.lerp(s6, 0.42).add(up.scale(3.6));
                let d2_tip = d2_base.add(tail_back.scale(4.6)).add(up.scale(5.4));
                pose.head_caps.push(SharkCap {
                    a: d2_base,
                    ra: 2.3,
                    b: d2_tip,
                    rb: 0.95,
                });
            }
        }

        let mut pm = Pixmap::new(340, 260).unwrap();
        render_shark(&mut pm, &pose, sh.scale(), false);
        pm
    };

    let sw = 340u32;
    let sh_h = 248u32;
    let shark_sheet_w = sw * 2 + 24;
    let shark_sheet_h = 68 + sh_h * 4 + 16;
    let mut shark_sheet = Pixmap::new(shark_sheet_w, shark_sheet_h).unwrap();
    shark_sheet.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut shark_sheet,
        "經典藍鯊新提案：沿用「雙髻鯊修長流線模型」＋ 參考圖 #4 銳利長吻與塗裝",
        0, 14, shark_sheet_w as i32, 30, 17, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut shark_sheet,
        "左欄：標準側面輪廓（檢視吻部／背鰭／月牙尾比例）   ·   右欄：3/4 游動立體視角",
        0, 42, shark_sheet_w as i32, 20, 12, false, Align::Center, (82, 100, 122, 255), FontFamily::JhengHei,
    );

    let shark_rows: [(usize, &str); 4] = [
        (0, "基準對照：現行雙髻鯊模型（修長軀幹＋高鐮刀背鰭＋飄逸長尾）"),
        (1, "方案 1：雙髻鯊基底 ＋ 參考圖 #4 銳利錐形長吻 ＋ 平衡月牙尾（平常閉口微笑）"),
        (2, "方案 2：雙髻鯊基底 ＋ 參考圖 #4 銳利長吻 ＋ 常駐微露小尖牙（帥氣獵手版）"),
        (3, "方案 3：雙髻鯊基底 ＋ 參考圖 #4 銳利長吻 ＋ 第二小背鰭與大開張月牙尾"),
    ];
    for (r_idx, &(mode, label)) in shark_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * sh_h;
        let bg = if r_idx == 0 {
            Color::from_rgba8(232, 238, 246, 255)
        } else {
            Color::from_rgba8(255, 255, 255, 255)
        };
        let mut p = Paint::default();
        p.set_color(bg);
        shark_sheet.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (shark_sheet_w - 24) as f32, (sh_h - 10) as f32).unwrap(),
            &p,
            Transform::identity(),
            None,
        );
        draw_text(
            &mut shark_sheet,
            label,
            24, ry as i32 + 10, (shark_sheet_w - 48) as i32, 22, 13, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei,
        );
        for (c_idx, yaw) in [0.08_f32, 0.56_f32].iter().enumerate() {
            let tile = build_hammerhead_blue_shark(*yaw, mode);
            let tx = 12 + c_idx as i32 * sw as i32;
            shark_sheet.draw_pixmap(
                tx,
                ry as i32 + 14,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    shark_sheet.save_png(out_dir().join("v053_classic_shark_hammerhead_base_demo.png")).unwrap();

    // =========================================================================
    // DEMO 2 & 3: TRUE 3D PER-PIXEL CAT SURFACE SHADER (Z-Buffered Head/Torso/Legs/Tail!)
    // + Dedicated Anisotropic Fur-Flow Watercolor Shader for Maine Coon!
    // =========================================================================

    #[inline]
    fn hash3(x: i32, y: i32, z: i32) -> f32 {
        let mut h = (x.wrapping_mul(374761393))
            .wrapping_add(y.wrapping_mul(668265263))
            .wrapping_add(z.wrapping_mul(2147483647));
        h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        ((h ^ (h >> 16)) as u32 & 0x00FF_FFFF) as f32 / 16777215.0
    }

    #[inline]
    fn vnoise3(p: Vec3) -> f32 {
        let ix = p.x.floor() as i32;
        let iy = p.y.floor() as i32;
        let iz = p.z.floor() as i32;
        let fx = p.x - ix as f32;
        let fy = p.y - iy as f32;
        let fz = p.z - iz as f32;
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uy = fy * fy * (3.0 - 2.0 * fy);
        let uz = fz * fz * (3.0 - 2.0 * fz);
        let n000 = hash3(ix, iy, iz);
        let n100 = hash3(ix + 1, iy, iz);
        let n010 = hash3(ix, iy + 1, iz);
        let n110 = hash3(ix + 1, iy + 1, iz);
        let n001 = hash3(ix, iy, iz + 1);
        let n101 = hash3(ix + 1, iy, iz + 1);
        let n011 = hash3(ix, iy + 1, iz + 1);
        let n111 = hash3(ix + 1, iy + 1, iz + 1);
        let nx00 = lerp(n000, n100, ux);
        let nx10 = lerp(n010, n110, ux);
        let nx01 = lerp(n001, n101, ux);
        let nx11 = lerp(n011, n111, ux);
        lerp(lerp(nx00, nx10, uy), lerp(nx01, nx11, uy), uz)
    }

    #[inline]
    fn fbm3(p: Vec3) -> f32 {
        0.55 * vnoise3(p)
            + 0.30 * vnoise3(p.scale(2.03).add(Vec3::new(11.3, 5.7, 3.1)))
            + 0.15 * vnoise3(p.scale(4.11).add(Vec3::new(23.1, 17.4, 9.2)))
    }

    /// 2D Worley (cellular) noise returning `(d1, d2, cell_id)` for authentic Bengal hollow rosettes!
    #[inline]
    fn worley2(u: f32, v: f32) -> (f32, f32, f32) {
        let ix = u.floor() as i32;
        let iy = v.floor() as i32;
        let mut d1 = 99.0_f32;
        let mut d2 = 99.0_f32;
        let mut cid = 0.0_f32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = ix + dx;
                let cy = iy + dy;
                let rx = cx as f32 + 0.16 + 0.68 * hash3(cx, cy, 17);
                let ry = cy as f32 + 0.16 + 0.68 * hash3(cx, cy, 53);
                let ddx = u - rx;
                let ddy = v - ry;
                let d = (ddx * ddx + ddy * ddy).sqrt();
                if d < d1 {
                    d2 = d1;
                    d1 = d;
                    cid = hash3(cx, cy, 97);
                } else if d < d2 {
                    d2 = d;
                }
            }
        }
        (d1, d2, cid)
    }

    #[inline]
    fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
        let t = t.clamp(0.0, 1.0);
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum CatShaderPart {
        Head,
        Ear(u8),
        Torso,
        Leg(u8),
        Tail,
    }

    #[derive(Clone, Copy)]
    struct Seg3D {
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        pa: Vec2,
        pb: Vec2,
        u0: f32,
        u1: f32,
        part: CatShaderPart,
        up: Vec3,
        right: Vec3,
    }

    /// Evaluates true 3D surface-mapped coat color!
    /// `style_b`: false = clean storybook illustration; true = rich directional fur-flow & painterly detail.
    fn eval_cat_coat_3d(
        coat: Coat,
        part: CatShaderPart,
        u: f32,
        phi: f32,
        h_dir: Vec3,
        normal: Vec3,
        style_b: bool,
    ) -> [f32; 3] {
        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        // Top-front-left studio key light + subtle sky bounce
        let key_dir = Vec3::new(-0.32, 0.78, 0.54).normalized();
        let ndl = normal.dot(key_dir).clamp(-1.0, 1.0);
        let shade = if style_b {
            0.84 + 0.22 * (ndl * 0.5 + 0.5)
        } else {
            0.90 + 0.14 * (ndl * 0.5 + 0.5)
        };
        let cam_f = Vec3::new(0.0, sin_e, cos_e);
        let rim = (1.0 - normal.dot(cam_f).clamp(0.0, 1.0)).powf(2.4);

        let base_rgb = match coat {
            Coat::Orange => {
                // Warm rich ginger base, deep marmalade stripes, creamy-apricot belly & chin
                let fur = [235.0, 140.0, 62.0];
                let fur_hi = [248.0, 174.0, 98.0];
                let stripe = [174.0, 74.0, 22.0];
                let cream = [252.0, 232.0, 196.0];
                let mut col = mix3(fur, fur_hi, smoothstep(-0.2, 0.7, -phi.cos() * 0.35 + 0.4));

                match part {
                    CatShaderPart::Head => {
                        // Cream muzzle & chin (`+x` front, `-y` lower jaw)
                        let muzzle = smoothstep(0.45, 0.80, h_dir.x) * smoothstep(0.18, -0.35, h_dir.y);
                        col = mix3(col, cream, muzzle * 0.92);
                        // Crisp forehead "M" tabby markings locked in 3D head-space!
                        let m_zone = smoothstep(0.15, 0.52, h_dir.y) * smoothstep(0.18, 0.60, h_dir.x);
                        let z_abs = h_dir.z.abs();
                        let center_bar = smoothstep(0.11, 0.03, z_abs);
                        let side_bar = smoothstep(0.10, 0.03, (z_abs - 0.28 - (h_dir.y - 0.25) * 0.18).abs());
                        let m_mask = m_zone * center_bar.max(side_bar);
                        col = mix3(col, stripe, m_mask * 0.88);
                        // Cheek whisker stripes fanning backward cleanly along ±Z
                        let cheek_zone = smoothstep(0.28, 0.65, z_abs) * smoothstep(0.25, -0.05, h_dir.y) * smoothstep(-0.15, 0.40, h_dir.x);
                        let c_wave = ((h_dir.y * 22.0 + h_dir.x * 4.0).sin() * 0.5 + 0.5).powf(2.6);
                        col = mix3(col, stripe, cheek_zone * c_wave * 0.72);
                        // Crown tabby bars
                        let crown_zone = smoothstep(0.55, 0.82, h_dir.y) * smoothstep(0.55, -0.25, h_dir.x);
                        let cw = ((h_dir.x * 16.0).cos() * 0.5 + 0.5).powf(3.0);
                        col = mix3(col, stripe, crown_zone * cw * 0.68);
                    }
                    CatShaderPart::Ear(_) => {
                        let ear_dark = mix3(fur, stripe, 0.35 + u * 0.30);
                        col = ear_dark;
                    }
                    CatShaderPart::Torso => {
                        // Organic 3D Mackerel Tabby wrapped around the true cylinder!
                        let n = fbm3(Vec3::new(u * 4.5, phi.sin() * 1.8, phi.cos() * 1.8)) - 0.5;
                        // Continuous dark dorsal spine ridge (`|phi| < 0.34`)
                        let dorsal = smoothstep(0.42, 0.12, phi.abs() + n * 0.16);
                        // Curved rib-cage bands sweeping down and slightly backward from the spine!
                        let rib_phase = (u * 5.6 + phi.abs() * 0.42 + n * 0.55) * std::f32::consts::TAU;
                        let rib = smoothstep(0.32, 0.82, rib_phase.sin());
                        let flank_mask = smoothstep(2.15, 1.35, phi.abs());
                        let stripe_a = dorsal.max(rib * flank_mask * 0.90);
                        col = mix3(col, stripe, stripe_a);
                        // Soft creamy-apricot belly (`|phi| > 2.05`) + warm chest bib
                        let belly = smoothstep(1.92, 2.55, phi.abs());
                        let chest = smoothstep(0.76, 0.96, u) * smoothstep(1.15, 2.05, phi.abs());
                        col = mix3(col, cream, belly.max(chest) * 0.90);
                        if style_b {
                            let grain = (vnoise3(Vec3::new(u * 38.0, phi * 12.0, 2.0)) - 0.5) * 14.0;
                            col = [col[0] + grain, col[1] + grain * 0.8, col[2] + grain * 0.5];
                        }
                    }
                    CatShaderPart::Leg(_) => {
                        // Horizontal tabby bracelets + cream mittens at paws!
                        let ring = smoothstep(0.35, 0.82, (u * 14.0 + phi.cos() * 0.25).sin());
                        let upper = smoothstep(0.84, 0.55, u);
                        col = mix3(col, stripe, ring * upper * 0.78);
                        let mitten = smoothstep(0.78, 0.94, u);
                        col = mix3(col, cream, mitten * 0.92);
                    }
                    CatShaderPart::Tail => {
                        let ring = smoothstep(0.28, 0.78, (u * 18.0).sin());
                        let tip = smoothstep(0.82, 0.96, u);
                        col = mix3(col, stripe, ring.max(tip) * 0.90);
                    }
                }
                col
            }
            Coat::Bengal => {
                // Reference Image #2: Golden-buff fur, TRUE two-tone hollow rosettes (dark espresso rim + warm amber core),
                // ivory-cream belly with subtle spots, horizontal leg bars, and dark-tipped ringed tail!
                let base_gold = [234.0, 178.0, 102.0];
                let warm_top = [218.0, 150.0, 74.0];
                let core_amber = [158.0, 88.0, 34.0];
                let rim_dark = [58.0, 34.0, 18.0];
                let cream = [248.0, 232.0, 198.0];

                let mut col = mix3(base_gold, warm_top, smoothstep(1.5, 0.2, phi.abs()));
                match part {
                    CatShaderPart::Head => {
                        let muzzle = smoothstep(0.42, 0.78, h_dir.x) * smoothstep(0.16, -0.35, h_dir.y);
                        let chin = smoothstep(0.05, 0.55, h_dir.x) * smoothstep(-0.22, -0.58, h_dir.y);
                        col = mix3(col, cream, muzzle.max(chin) * 0.94);
                        // Bold dark Bengal forehead "M" & mascara cheek streaks (Image #2)
                        let z_abs = h_dir.z.abs();
                        let m_zone = smoothstep(0.16, 0.50, h_dir.y) * smoothstep(0.18, 0.62, h_dir.x);
                        let m1 = smoothstep(0.09, 0.025, z_abs);
                        let m2 = smoothstep(0.09, 0.025, (z_abs - 0.26).abs());
                        col = mix3(col, rim_dark, m_zone * m1.max(m2) * 0.94);
                        let cheek = smoothstep(0.24, 0.62, z_abs) * smoothstep(0.20, -0.18, h_dir.y) * smoothstep(-0.20, 0.45, h_dir.x);
                        let c_stripe = smoothstep(0.55, 0.88, (h_dir.y * 24.0 + h_dir.x * 5.0).sin());
                        col = mix3(col, rim_dark, cheek * c_stripe * 0.88);
                        // Warm nose bridge
                        let nose_b = smoothstep(0.16, 0.04, z_abs) * smoothstep(0.35, 0.75, h_dir.x) * smoothstep(0.25, -0.05, h_dir.y);
                        col = mix3(col, core_amber, nose_b * 0.55);
                    }
                    CatShaderPart::Ear(_) => {
                        col = mix3(warm_top, rim_dark, 0.22 + u * 0.55);
                    }
                    CatShaderPart::Torso => {
                        // Authentic 3D Worley TWO-TONE HOLLOW ROSETTES in (u, phi) surface coordinates!
                        let n = (fbm3(Vec3::new(u * 6.0, phi.sin() * 2.5, phi.cos() * 2.5)) - 0.5) * 0.24;
                        let wu = u * 4.4 + n;
                        let wv = phi * 1.42 + n * 0.8;
                        let (d1, _d2, cid) = worley2(wu, wv);

                        // Vary rosette size slightly per cell for organic leopard look
                        let r_outer = 0.34 + cid * 0.11;
                        let r_inner = r_outer * 0.56;
                        let flank_weight = smoothstep(2.15, 1.30, phi.abs()) * smoothstep(0.02, 0.12, u) * smoothstep(0.98, 0.84, u);
                        // Warm amber-bronze inner rosette fill
                        let inner_fill = smoothstep(r_outer, r_outer - 0.07, d1) * flank_weight;
                        col = mix3(col, core_amber, inner_fill * 0.90);
                        // Dark espresso horseshoe outer ring (open slightly toward front/top like real Bengals!)
                        let ring_band = smoothstep(r_outer + 0.03, r_outer - 0.03, d1)
                            * smoothstep(r_inner - 0.03, r_inner + 0.05, d1);
                        let horseshoe_break = smoothstep(0.18, 0.55, vnoise3(Vec3::new(wu * 2.4, wv * 2.4, 7.1)));
                        let solid_spot = if cid > 0.72 { smoothstep(0.24, 0.14, d1) } else { 0.0 };
                        let rim_a = (ring_band * (0.55 + 0.45 * horseshoe_break)).max(solid_spot) * flank_weight;
                        col = mix3(col, rim_dark, rim_a * 0.95);

                        // Dorsal spine dark broken-bar line
                        let dorsal = smoothstep(0.24, 0.07, phi.abs() + n * 0.15)
                            * smoothstep(0.15, 0.65, (u * 20.0).cos() * 0.5 + 0.5);
                        col = mix3(col, rim_dark, dorsal * 0.86);

                        // Creamy ivory underbelly with crisp dark belly dots
                        let belly = smoothstep(1.90, 2.48, phi.abs());
                        col = mix3(col, cream, belly * 0.92);
                        let (bd1, _, _) = worley2(u * 5.8, phi * 2.2);
                        let belly_dot = smoothstep(0.22, 0.12, bd1) * smoothstep(2.00, 2.45, phi.abs());
                        col = mix3(col, rim_dark, belly_dot * 0.78);

                        if style_b {
                            let silk = (vnoise3(Vec3::new(u * 46.0, phi * 14.0, 5.0)) - 0.5) * 14.0;
                            col = [col[0] + silk, col[1] + silk * 0.85, col[2] + silk * 0.6];
                        }
                    }
                    CatShaderPart::Leg(_) => {
                        // Horizontal dark Bengal leg bars (Image #2!)
                        let bar = smoothstep(0.32, 0.80, (u * 16.5 + phi.cos() * 0.35).sin());
                        let upper = smoothstep(0.86, 0.48, u);
                        col = mix3(col, rim_dark, bar * upper * 0.88);
                        if u > 0.78 {
                            col = mix3(col, base_gold, 0.35);
                        }
                    }
                    CatShaderPart::Tail => {
                        // Bold dark Bengal tail rings + solid espresso tip!
                        let ring = smoothstep(0.24, 0.76, (u * 22.0).sin());
                        let tip = smoothstep(0.84, 0.96, u);
                        col = mix3(col, rim_dark, ring.max(tip) * 0.94);
                    }
                }
                col
            }
            Coat::Calico => {
                // Reference Image #3: Clean milky-white base + crisp organic ginger-orange & charcoal-black 3D patches!
                // 100% locked in 3D head/body/tail coordinates so patches wrap smoothly around curves and NEVER float!
                let white = [250.0, 248.0, 244.0];
                let ginger = [238.0, 152.0, 64.0];
                let black = [44.0, 44.0, 50.0];
                let mut col = white;
                let edge_w = if style_b { 0.06 } else { 0.025 };

                match part {
                    CatShaderPart::Head => {
                        // Image #3 exact facial mask: inverted-V white blaze up nose bridge,
                        // warm ginger cap over right ear & both cheeks, bold charcoal-black patch on left ear/temple!
                        let nw = (fbm3(h_dir.scale(3.6)) - 0.5) * 0.08;
                        // Keep chin/cheeks cleanly white below blaze
                        let cap_mask = smoothstep(-0.22 - edge_w, -0.22 + edge_w, h_dir.y + nw)
                            * (1.0 - smoothstep(0.28 - edge_w, 0.28 + edge_w, (0.34 - (h_dir.y + 0.12) * 0.46) - h_dir.z.abs()) * smoothstep(0.10, 0.38, h_dir.x));
                        col = mix3(col, ginger, cap_mask);
                        // Charcoal-black patch over left ear & upper-left forehead (`z < -0.12, y > 0.15`)
                        let blk_field = (-h_dir.z - 0.08) + (h_dir.y - 0.12) * 0.65 + nw;
                        let blk_mask = smoothstep(0.14 - edge_w, 0.14 + edge_w, blk_field);
                        col = mix3(col, black, blk_mask);
                    }
                    CatShaderPart::Ear(ear_idx) => {
                        // Left ear = charcoal-black (Image #3), Right ear = warm ginger!
                        col = if ear_idx == 0 { black } else { ginger };
                    }
                    CatShaderPart::Torso => {
                        // Image #3 exact body layout: snowy white chest & belly;
                        // large warm ginger saddle wrapping over mid-back & right flank;
                        // bold organic charcoal-black patches nested on haunch & left shoulder!
                        let n = (fbm3(Vec3::new(u * 3.2, phi.sin() * 1.6, phi.cos() * 1.6)) - 0.5) * 0.22;
                        let d_ginger = ((u - 0.48) / 0.38).powi(2) + ((phi - 0.25) / 1.45).powi(2) + n;
                        let g_mask = smoothstep(1.0 + edge_w * 3.0, 1.0 - edge_w * 3.0, d_ginger);
                        col = mix3(col, ginger, g_mask);

                        let d_blk_rump = ((u - 0.22) / 0.24).powi(2) + ((phi + 0.38) / 1.15).powi(2) + n;
                        let d_blk_shld = ((u - 0.68) / 0.18).powi(2) + ((phi + 0.72) / 0.85).powi(2) + n;
                        let b_mask = smoothstep(1.0 + edge_w * 3.0, 1.0 - edge_w * 3.0, d_blk_rump.min(d_blk_shld));
                        col = mix3(col, black, b_mask);

                        // Pure crisp white chest & underbelly (`|phi| > 1.85` or front chest `u > 0.80`)
                        let white_belly = smoothstep(1.75, 2.05, phi.abs() + n * 0.3);
                        col = mix3(col, white, white_belly);
                        if style_b {
                            let grain = (vnoise3(Vec3::new(u * 40.0, phi * 12.0, 3.0)) - 0.5) * 8.0;
                            col = [col[0] + grain, col[1] + grain, col[2] + grain];
                        }
                    }
                    CatShaderPart::Leg(leg_id) => {
                        // Snowy white legs with Image #3's cute charcoal spot on upper left foreleg / hind hip
                        let patch = if (leg_id == 0 || leg_id == 2) && u < 0.42 {
                            smoothstep(0.45, 0.32, u + phi.sin() * 0.08)
                        } else {
                            0.0
                        };
                        col = mix3(white, black, patch);
                    }
                    CatShaderPart::Tail => {
                        // Image #3 white tail with crisp ginger & charcoal bands near tip!
                        let g1 = smoothstep(0.32, 0.38, u) * smoothstep(0.62, 0.56, u);
                        let b1 = smoothstep(0.64, 0.70, u) * smoothstep(0.86, 0.80, u);
                        let g2 = smoothstep(0.86, 0.92, u);
                        col = mix3(col, ginger, g1.max(g2));
                        col = mix3(col, black, b1);
                    }
                }
                col
            }
            Coat::MaineCoonRed | Coat::MaineCoon => {
                // REWRITTEN 3D ANISOTROPIC FUR-FLOW WATERCOLOR SHADER matching Reference Image #1!
                let is_silver = coat == Coat::MaineCoon;
                let (c_cream, c_peach, c_cinnamon, c_terracotta, c_espresso, c_charcoal) = if is_silver {
                    (
                        [244.0, 246.0, 248.0], // snowy silver chest mane
                        [196.0, 204.0, 214.0], // soft mist-silver midtone
                        [142.0, 152.0, 166.0], // cool slate-silver tabby fur
                        [108.0, 118.0, 134.0], // steel-blue cheek & saddle wash
                        [62.0, 68.0, 80.0],    // charcoal shoulder plumes
                        [34.0, 38.0, 48.0],    // deep ink plume tips
                    )
                } else {
                    (
                        [252.0, 240.0, 220.0], // luminous cream chest mane & chin (Image #1!)
                        [240.0, 198.0, 152.0], // warm sunlit apricot-honey transition
                        [214.0, 134.0, 74.0],  // autumn cinnamon-ginger body wash
                        [188.0, 82.0, 46.0],   // warm terracotta-russet cheek blush & tail glow
                        [74.0, 46.0, 34.0],    // rich espresso-chocolate shoulder & leg plumes
                        [42.0, 28.0, 24.0],    // deep charcoal-espresso plume shadow
                    )
                };

                // Directional SILKY hair-strand coordinates:
                // VERY LOW frequency along growth axis (long continuous streaks!) & high frequency across!
                let (s_along, s_across) = match part {
                    CatShaderPart::Head => (h_dir.y * 1.1 + h_dir.x * 0.7, h_dir.z * 16.0 + h_dir.y * 4.0),
                    CatShaderPart::Ear(_) => (u * 1.2, phi * 10.0),
                    CatShaderPart::Torso => (u * 1.3, phi * 13.0),
                    CatShaderPart::Leg(_) => (u * 1.4, phi * 11.0),
                    CatShaderPart::Tail => (u * 1.1, phi * 12.0),
                };
                // Long continuous silky brushstrokes (ZERO dotty noise!):
                let flow_noise = fbm3(Vec3::new(s_along * 1.6, s_across * 0.35, 1.7));
                let streak_wave = ((s_across + (flow_noise - 0.5) * 4.2) * 1.45).sin();
                let strand_fine = 0.5 + 0.5 * streak_wave;
                // Continuous ridged silky highlight filaments (long flowing cream hair locks!)
                let ridge_arg = s_across * 1.15 + (flow_noise - 0.5) * 3.6 + s_along * 0.45;
                let ridge_raw = (1.0 - ridge_arg.sin().abs()).powf(5.5);
                let ridge_gate = smoothstep(0.38, 0.78, vnoise3(Vec3::new(s_along * 0.9, s_across * 0.28, 19.7)));
                let wisp_hi = ridge_raw * ridge_gate;
                // Gentle watercolor wash paper grain (subtle, never speckled)
                let paper_tooth = (vnoise3(Vec3::new(normal.x * 16.0 + u * 18.0, normal.y * 16.0 + phi * 8.0, 31.0)) - 0.5) * if style_b { 8.0 } else { 3.5 };

                let flow_warp = (flow_noise - 0.5) * if style_b { 0.36 } else { 0.22 };
                let strand_mod = (strand_fine - 0.5) * if style_b { 0.26 } else { 0.14 };

                let col = match part {
                    CatShaderPart::Head => {
                        // Image #1: luminous cream muzzle/chin, rosy-terracotta cheek blush radiating outward,
                        // warm ginger crown with soft tabby forehead streaks, espresso under-cheek ruff shadow!
                        let mut c = mix3(c_peach, c_cinnamon, smoothstep(-0.2, 0.65, h_dir.y + flow_warp * 0.4));
                        // Rosy terracotta watercolor blush across upper cheeks (Image #1 signature!)
                        let cheek_blush = smoothstep(0.18, 0.68, h_dir.z.abs())
                            * smoothstep(-0.35, 0.12, h_dir.y + flow_warp * 0.25)
                            * smoothstep(0.55, 0.05, h_dir.y)
                            * smoothstep(-0.15, 0.45, h_dir.x);
                        c = mix3(c, c_terracotta, cheek_blush * 0.85);
                        // Deep espresso under-cheek ruff framing the cream chin!
                        let under_cheek = smoothstep(0.32, 0.78, h_dir.z.abs())
                            * smoothstep(-0.08, -0.52, h_dir.y + flow_warp * 0.28);
                        c = mix3(c, c_espresso, under_cheek * 0.82);
                        // Luminous cream chin & muzzle pads
                        let muzzle = smoothstep(0.35, 0.76, h_dir.x)
                            * smoothstep(0.14, -0.34, h_dir.y - flow_warp * 0.18)
                            * smoothstep(0.62, 0.22, h_dir.z.abs());
                        c = mix3(c, c_cream, muzzle * 0.96);
                        // Delicate warm forehead crown tabby streaks
                        let crown = smoothstep(0.24, 0.68, h_dir.y) * smoothstep(0.10, 0.58, h_dir.x);
                        let m_streak = smoothstep(0.45, 0.88, (h_dir.z * 26.0 + flow_warp * 4.0).cos());
                        c = mix3(c, c_terracotta, crown * m_streak * 0.62);
                        c
                    }
                    CatShaderPart::Ear(_) => {
                        // Warm rosy-peach inner ear gradient -> espresso-dark lynx ear tips!
                        let inner_peach = mix3(c_cream, c_terracotta, 0.42 + u * 0.35);
                        let tip_dark = smoothstep(0.58, 0.94, u + flow_warp * 0.18);
                        mix3(inner_peach, c_charcoal, tip_dark * 0.88)
                    }
                    CatShaderPart::Torso => {
                        // Image #1 Anatomy:
                        // 1. Cascading luminous CREAM-WHITE chest mane waterfall at front chest & throat (`u > 0.55`, `|phi| > 0.85`)
                        // 2. Warm honey-peach → burnt cinnamon mid-body wash with soft painterly streaks
                        // 3. Dramatic DEEP ESPRESSO-CHOCOLATE shoulder & lower-flank plumes (`u` 0.28..0.72, sides `|phi|` 0.55..1.95)
                        //    shot through with delicate crisp cream-white guard hairs!
                        let mut c = mix3(c_cinnamon, c_terracotta, smoothstep(1.2, 0.15, phi.abs() + flow_warp));
                        // Soft dorsal autumn tabby warmth
                        let back_wash = smoothstep(0.75, 0.15, phi.abs()) * smoothstep(0.30, 0.85, (u * 14.0 + flow_warp * 3.0).sin() * 0.5 + 0.5);
                        c = mix3(c, c_espresso, back_wash * 0.48);

                        // Dramatic Image #1 deep-espresso shoulder & haunch feather plumes!
                        let plume_zone_front = smoothstep(0.42, 0.68, u + flow_warp * 0.25)
                            * smoothstep(0.92, 0.66, u - flow_warp * 0.22)
                            * smoothstep(0.42, 1.05, phi.abs())
                            * smoothstep(2.25, 1.55, phi.abs());
                        let plume_zone_side = smoothstep(0.10, 0.42, u + flow_warp * 0.25)
                            * smoothstep(0.65, 0.35, u)
                            * smoothstep(0.65, 1.35, phi.abs())
                            * smoothstep(2.20, 1.65, phi.abs());
                        let plume = plume_zone_front.max(plume_zone_side * 0.78);
                        // Watercolor wet-edge pooling: slightly richer terracotta halo right outside espresso plumes
                        let wet_halo = smoothstep(0.08, 0.35, plume) * (1.0 - smoothstep(0.35, 0.72, plume));
                        c = mix3(c, c_terracotta, wet_halo * 0.55);
                        c = mix3(c, mix3(c_espresso, c_charcoal, strand_fine), smoothstep(0.22, 0.78, plume + strand_mod * 0.45));

                        // Cascading luminous cream-white chest mane waterfall!
                        let mane_u = smoothstep(0.46, 0.86, u + flow_warp * 0.30);
                        let mane_phi = smoothstep(1.05, 1.95, phi.abs() + flow_warp * 0.25);
                        let mane_core = mane_u * mane_phi;
                        // Warm peach transition rim around the cream waterfall
                        let mane_rim = smoothstep(0.05, 0.45, mane_core) * (1.0 - smoothstep(0.45, 0.85, mane_core));
                        c = mix3(c, c_peach, mane_rim * 0.75);
                        c = mix3(c, c_cream, smoothstep(0.28, 0.82, mane_core + strand_mod * 0.35));

                        // Crisp painterly white guard-hair wisps over dark espresso shoulder plumes (iconic Image #1 detail!)
                        let wisp_boost = wisp_hi * (0.28 + 0.72 * plume) * if style_b { 0.78 } else { 0.38 };
                        c = mix3(c, c_cream, wisp_boost);
                        c
                    }
                    CatShaderPart::Leg(leg_id) => {
                        // Image #1: deep espresso upper-shoulder feathering cascading down into warm tan-cinnamon lower legs + cream paws!
                        let upper_plume = smoothstep(0.56, 0.14, u + flow_warp * 0.24)
                            * if leg_id < 2 { 0.95 } else { 0.70 };
                        let mut c = mix3(c_cinnamon, c_peach, smoothstep(0.45, 0.85, u));
                        c = mix3(c, mix3(c_espresso, c_charcoal, 0.35), upper_plume);
                        let paw_cream = smoothstep(0.76, 0.95, u);
                        c = mix3(c, c_cream, paw_cream * 0.92);
                        c = mix3(c, c_cream, wisp_hi * upper_plume * if style_b { 0.68 } else { 0.32 });
                        c
                    }
                    CatShaderPart::Tail => {
                        // Image #1 plumed brush tail: fiery copper-terracotta base glowing into deep espresso/charcoal tips + sunlit cream wisps!
                        let mut c = mix3(c_terracotta, c_cinnamon, smoothstep(0.0, 0.35, u));
                        let dark_sweep = smoothstep(0.24, 0.82, u + flow_warp * 0.28 + (phi.cos() * 0.18));
                        c = mix3(c, mix3(c_espresso, c_charcoal, 0.55), dark_sweep * 0.94);
                        // Sunlit cream-white silky hair strokes streaking along the dark plume tail
                        c = mix3(c, c_cream, wisp_hi * (0.32 + 0.62 * dark_sweep) * if style_b { 0.72 } else { 0.34 });
                        c
                    }
                };

                // Apply directional silky hair-strand luminance modulation + gentle watercolor tooth
                let lum_shift = strand_mod * if style_b { 34.0 } else { 18.0 } + paper_tooth;
                [col[0] + lum_shift, col[1] + lum_shift * 0.90, col[2] + lum_shift * 0.78]
            }
            Coat::Black => [18.0, 18.0, 22.0],
        };

        // True 3D sculptural shading + soft velvety rim glow!
        let rim_boost = if coat.is_maine_coon() { rim * 18.0 } else { rim * 10.0 };
        [
            (base_rgb[0] * shade + rim_boost).clamp(0.0, 255.0),
            (base_rgb[1] * shade + rim_boost * 0.95).clamp(0.0, 255.0),
            (base_rgb[2] * shade + rim_boost * 0.88).clamp(0.0, 255.0),
        ]
    }

    /// Full 3D Per-Pixel Z-Buffered Cat Renderer Prototype!
    fn render_cat_3d_surface_prototype(pose: &CatRigPose, coat: Coat, scale: f32, style_b: bool) -> Pixmap {
        let mut pm = Pixmap::new(320, 320).unwrap();
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        let s = scale * 1.15;
        let origin = Vec2::new(w * 0.5, h * 0.64);
        let proj = |p: Vec3| project(p, origin, s);
        let is_mc = coat.is_maine_coon();

        // Ground shadow
        {
            let mut scaps: Vec<TaperCapsule> = Vec::with_capacity(28);
            for i in 0..pose.spine.len() - 1 {
                let (ax, az, ha) = project_to_floor(pose.spine[i]);
                let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
                scaps.push(TaperCapsule {
                    ax, ay: az, ra: pose.spine_radii[i] * 0.88 / (1.0 + ha * 0.015),
                    bx, by: bz, rb: pose.spine_radii[i + 1] * 0.88 / (1.0 + hb * 0.015),
                });
            }
            let (hx, hz, hh) = project_to_floor(pose.head);
            scaps.push(TaperCapsule {
                ax: hx, ay: hz, ra: pose.head_rx * 0.78 / (1.0 + hh * 0.015),
                bx: hx + 0.01, by: hz, rb: pose.head_rx * 0.78 / (1.0 + hh * 0.015),
            });
            draw_dynamic_planar_shadow(&mut pm, &scaps, &[], origin, pose.shadow_scale, s);
        }

        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let head_p = proj(pose.head);
        let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
        let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
        let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();

        // Build SDF primitives + matching 3D skeleton segments for exact per-pixel surface lookup!
        let mut sdf_caps: Vec<TaperCapsule> = Vec::with_capacity(42);
        let mut segs: Vec<Seg3D> = Vec::with_capacity(42);

        let make_frame = |a: Vec3, b: Vec3| -> (Vec3, Vec3, Vec3) {
            let fwd = b.sub(a).normalized();
            let mut up = Vec3::new(0.0, 1.0, 0.0).sub(fwd.scale(fwd.y));
            if up.len() < 1e-4 {
                up = Vec3::new(0.0, 0.0, 1.0).sub(fwd.scale(fwd.z));
            }
            let up = up.normalized();
            let right = Vec3::new(
                fwd.y * up.z - fwd.z * up.y,
                fwd.z * up.x - fwd.x * up.z,
                fwd.x * up.y - fwd.y * up.x,
            )
            .normalized();
            (fwd, up, right)
        };

        // Torso spine capsules (`u`: 0.0 = rump -> 1.0 = chest/neck)
        let mc_spine_fluff = [1.08_f32, 1.08, 1.12, 1.24, 1.22];
        for i in 0..pose.spine.len() - 1 {
            let ra = pose.spine_radii[i] * if is_mc { mc_spine_fluff[i] } else { 1.0 };
            let rb = pose.spine_radii[i + 1] * if is_mc { mc_spine_fluff[i + 1] } else { 1.0 };
            sdf_caps.push(TaperCapsule {
                ax: spine_p[i].x, ay: spine_p[i].y, ra: ra * s,
                bx: spine_p[i + 1].x, by: spine_p[i + 1].y, rb: rb * s,
            });
            let (_fwd, up, right) = make_frame(pose.spine[i], pose.spine[i + 1]);
            segs.push(Seg3D {
                a: pose.spine[i], b: pose.spine[i + 1], ra, rb,
                pa: Vec2::new(spine_p[i].x, spine_p[i].y), pb: Vec2::new(spine_p[i + 1].x, spine_p[i + 1].y),
                u0: i as f32 / 4.0, u1: (i + 1) as f32 / 4.0,
                part: CatShaderPart::Torso, up, right,
            });
        }

        // Head ellipsoid
        let hrx = pose.head_rx * if is_mc { 1.14 } else { 1.0 };
        let hry = pose.head_ry * if is_mc { 1.05 } else { 1.0 };
        let head_ell = EllipsePrim { cx: head_p.x, cy: head_p.y, rx: hrx * s, ry: hry * s };

        // Ears (extend tip slightly for Maine Coon lynx tufts!)
        for (ear_idx, (ear3, earp)) in [(&pose.ear_l, &ear_l_p), (&pose.ear_r, &ear_r_p)].iter().enumerate() {
            for i in 0..ear3.len() - 1 {
                let mut b3 = ear3[i + 1];
                let mut rb = pose.ear_radii[i + 1];
                if is_mc && i + 1 == ear3.len() - 1 {
                    let dir = b3.sub(ear3[i]).normalized();
                    b3 = b3.add(dir.scale(3.6));
                    rb *= 0.72;
                }
                let pb = proj(b3);
                sdf_caps.push(TaperCapsule {
                    ax: earp[i].x, ay: earp[i].y, ra: pose.ear_radii[i] * s,
                    bx: pb.x, by: pb.y, rb: rb * s,
                });
                let (_fwd, up, right) = make_frame(ear3[i], b3);
                segs.push(Seg3D {
                    a: ear3[i], b: b3, ra: pose.ear_radii[i], rb,
                    pa: Vec2::new(earp[i].x, earp[i].y), pb: Vec2::new(pb.x, pb.y),
                    u0: i as f32 / 3.0, u1: (i + 1) as f32 / 3.0,
                    part: CatShaderPart::Ear(ear_idx as u8), up, right,
                });
            }
        }

        // Legs
        for (li, leg) in pose.legs.iter().enumerate() {
            let r = leg.radius * if is_mc { 1.18 } else { 1.0 };
            let pts: Vec<(Vec3, f32, f32)> = if let Some(hk) = leg.hock {
                vec![
                    (leg.shoulder, r * 1.24, 0.0),
                    (leg.knee, r * 1.04, 0.35),
                    (hk, r * 0.80, 0.65),
                    (leg.paw, r * 0.88, 0.86),
                    (leg.paw_tip, r * 0.86, 1.0),
                ]
            } else {
                vec![
                    (leg.shoulder, r * 1.08, 0.0),
                    (leg.knee, r * 0.94, 0.42),
                    (leg.paw, r * 0.88, 0.82),
                    (leg.paw_tip, r * 0.86, 1.0),
                ]
            };
            for k in 0..pts.len() - 1 {
                let pa = proj(pts[k].0);
                let pb = proj(pts[k + 1].0);
                sdf_caps.push(TaperCapsule {
                    ax: pa.x, ay: pa.y, ra: pts[k].1 * s,
                    bx: pb.x, by: pb.y, rb: pts[k + 1].1 * s,
                });
                let (_fwd, up, right) = make_frame(pts[k].0, pts[k + 1].0);
                segs.push(Seg3D {
                    a: pts[k].0, b: pts[k + 1].0, ra: pts[k].1, rb: pts[k + 1].1,
                    pa: Vec2::new(pa.x, pa.y), pb: Vec2::new(pb.x, pb.y),
                    u0: pts[k].2, u1: pts[k + 1].2,
                    part: CatShaderPart::Leg(li as u8), up, right,
                });
            }
        }

        // Tail
        let tail_n = (pose.tail.len() - 1) as f32;
        let tail_r = |f: f32| -> f32 {
            if is_mc {
                5.4 + (f * PI).sin() * 3.1 - f * 1.15
            } else {
                4.35 - f * 2.25 + (f * PI).sin() * 0.25
            }
        };
        for i in 0..pose.tail.len() - 1 {
            let f0 = i as f32 / tail_n;
            let f1 = (i + 1) as f32 / tail_n;
            let ra = tail_r(f0);
            let rb = tail_r(f1);
            sdf_caps.push(TaperCapsule {
                ax: tail_p[i].x, ay: tail_p[i].y, ra: ra * s,
                bx: tail_p[i + 1].x, by: tail_p[i + 1].y, rb: rb * s,
            });
            let (_fwd, up, right) = make_frame(pose.tail[i], pose.tail[i + 1]);
            segs.push(Seg3D {
                a: pose.tail[i], b: pose.tail[i + 1], ra, rb,
                pa: Vec2::new(tail_p[i].x, tail_p[i].y), pb: Vec2::new(tail_p[i + 1].x, tail_p[i + 1].y),
                u0: f0, u1: f1,
                part: CatShaderPart::Tail, up, right,
            });
        }

        // Bounding box + Marching Squares SDF (with subtle organic tangent fur-lock edge for Maine Coon!)
        let mut min_x = head_ell.cx - head_ell.rx;
        let mut max_x = head_ell.cx + head_ell.rx;
        let mut min_y = head_ell.cy - head_ell.ry;
        let mut max_y = head_ell.cy + head_ell.ry;
        for c in &sdf_caps {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }
        let border = 1.45 * s;
        let pad = border + 10.0 * s;
        let bx0 = (min_x - pad).max(0.0).floor();
        let by0 = (min_y - pad).max(0.0).floor();
        let bx1 = (max_x + pad).min(w).ceil();
        let by1 = (max_y + pad).min(h).ceil();
        let step_g = 2.0_f32;
        let gw = (((bx1 - bx0) / step_g).ceil() as usize + 2).max(4);
        let gh = (((by1 - by0) / step_g).ceil() as usize + 2).max(4);

        let mut field = vec![1000.0_f32; gw * gh];
        for gy in 0..gh {
            let py = by0 + gy as f32 * step_g;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step_g;
                let mut d = head_ell.dist(px, py);
                for (ci, c) in sdf_caps.iter().enumerate() {
                    let k = if ci < 4 { 3.2 * s } else if ci < 10 { 2.0 * s } else { 2.6 * s };
                    d = smin(d, c.dist(px, py), k);
                }
                // Subtle soft painterly fur-lock wave along Maine Coon outer contour (NO cactus spikes!)
                if is_mc && d.abs() < 6.0 * s {
                    let ang = (py - head_p.y).atan2(px - head_p.x);
                    let lock = (vnoise3(Vec3::new(px * 0.14 / s, py * 0.14 / s, 4.2)) - 0.5) * 2.1 * s
                        + (ang * 14.0).sin() * 0.45 * s;
                    d += lock * if style_b { 1.0 } else { 0.48 };
                }
                field[row + gx] = d;
            }
        }

        // Optional clean die-cut sticker border
        if let Some(sp) = marching_squares_path(&field, gw, gh, bx0, by0, step_g, border) {
            let mut pt = Paint::default();
            pt.set_color(Color::from_rgba8(255, 255, 255, 255));
            pt.anti_alias = true;
            pm.fill_path(&sp, &pt, FillRule::Winding, Transform::identity(), None);
        }

        let body_path: Option<Path> = marching_squares_path(&field, gw, gh, bx0, by0, step_g, 0.0);
        let mut body_mask = Mask::new(pm.width(), pm.height()).unwrap();
        if let Some(ref bp) = body_path {
            body_mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }

        // TRUE PER-PIXEL 3D Z-BUFFERED SURFACE SHADER PASS!
        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        let cam_r = Vec3::new(1.0, 0.0, 0.0);
        let cam_u = Vec3::new(0.0, cos_e, -sin_e);
        let cam_f = Vec3::new(0.0, sin_e, cos_e);
        let inv_s = 1.0 / s.max(1e-4);

        // Precompute head inverse-rotation basis
        let h_to_local = |v: Vec3| -> Vec3 {
            v.rotate_y(-pose.head_yaw)
                .rotate_z(-pose.head_pitch)
                .rotate_x(-pose.head_roll)
        };
        let hr_b = h_to_local(cam_r);
        let hu_b = h_to_local(cam_u);
        let hf_b = h_to_local(cam_f);
        let inv_hrx = 1.0 / hrx.max(1.0);
        let inv_hry = 1.0 / hry.max(1.0);
        let h_sd = Vec3::new(hf_b.x * inv_hrx, hf_b.y * inv_hry, hf_b.z * inv_hrx);
        let h_a = h_sd.dot(h_sd);
        let h_inv_a = 1.0 / h_a.max(1e-6);

        let pw = pm.width() as usize;
        let ph = pm.height() as usize;
        let x0 = (bx0 as isize).clamp(0, pw as isize) as usize;
        let y0 = (by0 as isize).clamp(0, ph as isize) as usize;
        let x1 = (bx1 as isize).clamp(0, pw as isize) as usize;
        let y1 = (by1 as isize).clamp(0, ph as isize) as usize;

        let mask_data = body_mask.data();
        let pixels = pm.data_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let row_idx = py * pw;
            let hv = -(fy - head_p.y) * inv_s;

            for px in x0..x1 {
                let idx = row_idx + px;
                let ma = mask_data[idx];
                if ma == 0 {
                    continue;
                }
                let fx = px as f32 + 0.5;

                // Evaluate front-most 3D surface hit across 5 logical anatomical groups:
                // (Head, Ears, Torso, Legs, Tail) — with SEAM-FREE continuous blending within each chain
                // AND soft depth-weight blending across connected joints (while preserving sharp occlusion
                // when foreground parts sit well in front of background parts!).
                struct GroupHit {
                    valid: bool,
                    z: f32,
                    edge_dist: f32,
                    part: CatShaderPart,
                    u: f32,
                    phi: f32,
                    hdir: Vec3,
                    norm: Vec3,
                }
                let empty_hit = || GroupHit {
                    valid: false,
                    z: f32::NEG_INFINITY,
                    edge_dist: f32::INFINITY,
                    part: CatShaderPart::Torso,
                    u: 0.5,
                    phi: 0.0,
                    hdir: Vec3::new(1.0, 0.0, 0.0),
                    norm: cam_f,
                };
                // 0=Head, 1=EarL, 2=EarR, 3=Torso, 4..8=Legs 0..3, 8=Tail
                let mut g_hits = [
                    empty_hit(), empty_hit(), empty_hit(), empty_hit(),
                    empty_hit(), empty_hit(), empty_hit(), empty_hit(), empty_hit(),
                ];

                // 1. Head ellipsoid exact ray intersection
                let hu = (fx - head_p.x) * inv_s;
                let h_ro = Vec3::new(
                    hr_b.x * hu + hu_b.x * hv,
                    hr_b.y * hu + hu_b.y * hv,
                    hr_b.z * hu + hu_b.z * hv,
                );
                let h_so = Vec3::new(h_ro.x * inv_hrx, h_ro.y * inv_hry, h_ro.z * inv_hrx);
                let hb = h_so.dot(h_sd);
                let hc = h_so.dot(h_so) - 1.0;
                let h_disc = hb * hb - h_a * hc;
                if h_disc >= 0.0 {
                    let t = (-hb + h_disc.sqrt()) * h_inv_a;
                    let hp_l = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hp_l.x * inv_hrx, hp_l.y * inv_hry, hp_l.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    g_hits[0] = GroupHit {
                        valid: true,
                        z: head_p.depth + t + 1.2,
                        edge_dist: -t.max(0.0) / hrx.max(1.0),
                        part: CatShaderPart::Head,
                        u: 0.5,
                        phi: 0.0,
                        hdir: hd,
                        norm: nw,
                    };
                } else {
                    let d_h = ((hu * inv_hrx).powi(2) + (hv * inv_hry).powi(2)).sqrt() - 1.0;
                    let t = -hb * h_inv_a;
                    let hp_l = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hp_l.x * inv_hrx, hp_l.y * inv_hry, hp_l.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    g_hits[0].edge_dist = d_h;
                    g_hits[0].part = CatShaderPart::Head;
                    g_hits[0].hdir = hd;
                    g_hits[0].norm = nw;
                }

                // 2. Smoothly sample each capsule chain by CLOSEST 2D normalized distance (eliminates ALL internal segment-joint seams!)
                let mut best_chain_d = [f32::INFINITY; 9];
                for seg in &segs {
                    let gi = match seg.part {
                        CatShaderPart::Head => 0,
                        CatShaderPart::Ear(ei) => 1 + (ei as usize).min(1),
                        CatShaderPart::Torso => 3,
                        CatShaderPart::Leg(li) => 4 + (li as usize).min(3),
                        CatShaderPart::Tail => 8,
                    };
                    let abx = seg.pb.x - seg.pa.x;
                    let aby = seg.pb.y - seg.pa.y;
                    let len2 = abx * abx + aby * aby;
                    let t_seg = if len2 > 1e-4 {
                        (((fx - seg.pa.x) * abx + (fy - seg.pa.y) * aby) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cx = seg.pa.x + abx * t_seg;
                    let cy = seg.pa.y + aby * t_seg;
                    let r = lerp(seg.ra, seg.rb, t_seg);
                    let du = (fx - cx) * inv_s;
                    let dv = -(fy - cy) * inv_s;
                    let r_perp = (du * du + dv * dv).sqrt();
                    let norm_d = (r_perp - r) / r.max(1.0);
                    let c3 = seg.a.lerp(seg.b, t_seg);

                    if r_perp <= r {
                        let dz = (r * r - r_perp * r_perp).max(0.0).sqrt();
                        let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv)).add(cam_f.scale(dz));
                        let z = p3.dot(cam_f);
                        // Within the SAME chain (e.g. Torso segments 0..3): pick closest centerline (norm_d)
                        // unless another segment of the chain genuinely overlaps far in front (e.g. curled tail)!
                        let prefer = !g_hits[gi].valid
                            || (gi == 8 && z > g_hits[gi].z + 3.5)
                            || (norm_d < best_chain_d[gi] && z > g_hits[gi].z - 3.5);
                        if prefer {
                            best_chain_d[gi] = norm_d;
                            let n3 = p3.sub(c3).normalized();
                            g_hits[gi] = GroupHit {
                                valid: true,
                                z,
                                edge_dist: norm_d,
                                part: seg.part,
                                u: lerp(seg.u0, seg.u1, t_seg),
                                phi: n3.dot(seg.right).atan2(n3.dot(seg.up)),
                                hdir: Vec3::new(1.0, 0.0, 0.0),
                                norm: n3,
                            };
                        }
                    } else if !g_hits[gi].valid && norm_d < g_hits[gi].edge_dist {
                        let n3 = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                        g_hits[gi].edge_dist = norm_d;
                        g_hits[gi].part = seg.part;
                        g_hits[gi].u = lerp(seg.u0, seg.u1, t_seg);
                        g_hits[gi].phi = n3.dot(seg.right).atan2(n3.dot(seg.up));
                        g_hits[gi].norm = n3;
                    }
                }

                // 3. Soft-Z compositing across valid overlapping parts:
                // Sharp occlusion when depth gap > 5.5 units; buttery seam-free blend right at connected joints!
                let mut max_z = f32::NEG_INFINITY;
                for gh in &g_hits {
                    if gh.valid && gh.z > max_z {
                        max_z = gh.z;
                    }
                }
                let rgb = if max_z > f32::NEG_INFINITY {
                    let mut sum_w = 0.0_f32;
                    let mut acc = [0.0_f32; 3];
                    for gh in &g_hits {
                        if !gh.valid {
                            continue;
                        }
                        let dz = max_z - gh.z;
                        if dz > 5.8 {
                            continue;
                        }
                        // Weight falls off smoothly with depth difference AND near silhouette boundary of each part!
                        let w_z = (-dz * 0.95).exp();
                        let w_cov = smoothstep(0.02, -0.18, gh.edge_dist).max(0.08);
                        let w = w_z * w_cov;
                        let c = eval_cat_coat_3d(coat, gh.part, gh.u, gh.phi, gh.hdir, gh.norm, style_b);
                        acc[0] += c[0] * w;
                        acc[1] += c[1] * w;
                        acc[2] += c[2] * w;
                        sum_w += w;
                    }
                    if sum_w > 1e-5 {
                        [acc[0] / sum_w, acc[1] / sum_w, acc[2] / sum_w]
                    } else {
                        [200.0, 200.0, 200.0]
                    }
                } else {
                    // Fallback inside SDF smin fillet bridge: pick nearest group
                    let mut best_i = 3usize;
                    let mut best_d = f32::INFINITY;
                    for (i, gh) in g_hits.iter().enumerate() {
                        if gh.edge_dist < best_d {
                            best_d = gh.edge_dist;
                            best_i = i;
                        }
                    }
                    let gh = &g_hits[best_i];
                    eval_cat_coat_3d(coat, gh.part, gh.u, gh.phi, gh.hdir, gh.norm, style_b)
                };
                let p4 = idx * 4;
                if ma == 255 {
                    pixels[p4] = rgb[0].round() as u8;
                    pixels[p4 + 1] = rgb[1].round() as u8;
                    pixels[p4 + 2] = rgb[2].round() as u8;
                    pixels[p4 + 3] = 255;
                } else {
                    let a = ma as f32 / 255.0;
                    let ia = 1.0 - a;
                    pixels[p4] = (rgb[0] * a + pixels[p4] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 1] = (rgb[1] * a + pixels[p4 + 1] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 2] = (rgb[2] * a + pixels[p4 + 2] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 3] = (255.0 * a + pixels[p4 + 3] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        // Gentle optional velvet touch on top (preserves crispness!)
        apply_surface_textures(&mut pm, &body_mask, bx0, by0, bx1, by1, spine_p[2], s, true, false);

        // Crisp subtle ink contour tailored per coat (Calico keeps bold comic ink like Image #3;
        // Orange/Bengal/MaineCoon use soft harmonious coat-tinted outlines so they feel plush & natural!)
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(match coat {
                Coat::Calico => Color::from_rgba8(32, 32, 38, 255),
                Coat::Orange => Color::from_rgba8(152, 74, 24, 155),
                Coat::Bengal => Color::from_rgba8(74, 46, 26, 175),
                Coat::MaineCoonRed => Color::from_rgba8(116, 68, 44, if style_b { 115 } else { 165 }),
                Coat::MaineCoon => Color::from_rgba8(64, 74, 88, if style_b { 125 } else { 175 }),
                _ => Color::from_rgba8(56, 36, 22, 200),
            });
            ink.anti_alias = true;
            let st = Stroke {
                width: (match coat {
                    Coat::Calico => 1.55,
                    Coat::MaineCoonRed | Coat::MaineCoon if style_b => 0.95,
                    _ => 1.20,
                }) * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pm.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }

        // Draw crisp 3D-locked eyes, coral nose & delicate whiskers on top!
        let view_d = Vec3::new(0.0, sin_e, cos_e);
        let project_head = |az: f32, el: f32| -> Option<(Projected, f32)> {
            let ldir = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
            let lp = Vec3::new(ldir.x * hrx, ldir.y * hry, ldir.z * hrx);
            let wp = pose.head.add(lp.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw));
            let wn = ldir.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);
            let f = wn.dot(view_d);
            if f > 0.08 { Some((proj(wp), f)) } else { None }
        };

        // Nose & mouth
        if let Some((np, nf)) = project_head(0.0, -0.22) {
            let nose_col = match coat {
                Coat::Calico => Color::from_rgba8(236, 154, 160, 255),
                Coat::MaineCoonRed => Color::from_rgba8(204, 86, 82, 255),
                Coat::Bengal => Color::from_rgba8(188, 96, 78, 255),
                _ => Color::from_rgba8(216, 120, 114, 255),
            };
            let nr = 1.9 * s * nf.clamp(0.45, 1.0);
            fill_circle(&mut pm, np.x, np.y, nr, nose_col);
            if nf > 0.30 {
                let m_col = Color::from_rgba8(68, 42, 34, 215);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x - 2.2 * s * nf, np.y + 3.8 * s), (np.x - 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x + 2.2 * s * nf, np.y + 3.8 * s), (np.x + 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
            }
            if is_mc {
                for side in [-1.0_f32, 1.0] {
                    if let Some((wp, wf)) = project_head(side * 0.50, -0.26) {
                        for k in 0..3 {
                            let dy = (k as f32 - 1.0) * 1.9 * s;
                            stroke_line_masked(
                                &mut pm, wp.x, wp.y + dy * 0.3,
                                wp.x + side * 11.0 * s * wf.clamp(0.45, 1.0), wp.y + dy * 1.15 - 0.6 * s,
                                0.7 * s, Color::from_rgba8(120, 82, 62, 175), None,
                            );
                        }
                    }
                }
            }
        }
        // Transparent hollow golden-amber ring eyes (keeping user's preferred transparent eyes!)
        for side in [-1.0_f32, 1.0] {
            if let Some((ep, f)) = project_head(side * 0.50, 0.05) {
                let rx = 3.55 * s * f.clamp(0.38, 1.0);
                let ry = 4.65 * s;
                stroke_ellipse_rot(&mut pm, ep.x, ep.y, rx, ry, 0.0, 1.75 * s, Color::from_rgba8(244, 196, 56, 255));
            }
        }

        pm
    }

    // --- Render DEMO 2: 3D Per-Pixel Surface Patterns Sheet (Orange, Bengal, Calico) ---
    let cw = 260u32;
    let ch = 250u32;
    let cat_sheet_w = cw * 4 + 24;
    let cat_sheet_h = 68 + ch * 3 + 16;
    let mut cat_sheet = Pixmap::new(cat_sheet_w, cat_sheet_h).unwrap();
    cat_sheet.fill(Color::from_rgba8(244, 246, 250, 255));
    draw_text(
        &mut cat_sheet,
        "貓咪花紋 3D 逐像素曲面著色器 Demo（橘貓虎斑 · 豹貓雙色空心玫瑰斑 · 三花貓 3D 曲面鎖定）",
        0, 14, cat_sheet_w as i32, 28, 16, true, Align::Center, (26, 32, 46, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut cat_sheet,
        "欄 1：現行 2D 貼片版（對照） · 欄 2：3D 曲面新版 A（乾淨繪本風・側面） · 欄 3：3D 曲面新版 B（細膩毛紋・側面） · 欄 4：3D 曲面新版（正面坐姿驗證）",
        0, 42, cat_sheet_w as i32, 20, 11, false, Align::Center, (82, 92, 110, 255), FontFamily::JhengHei,
    );

    let coat_rows: [(Coat, &str); 3] = [
        (Coat::Orange, "橘貓（3D 環繞魚骨虎斑 ＋ 額頭 M 字 ＋ 奶油肚）"),
        (Coat::Bengal, "豹貓（對照圖 #2：3D 雙色空心玫瑰斑 ＋ 橫紋四肢）"),
        (Coat::Calico, "三花貓（對照圖 #3：鼻樑白面具 ＋ 橘黑耳／背／尾 3D 包覆）"),
    ];
    for (r_idx, &(coat, rlabel)) in coat_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * ch;
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(255, 255, 255, 255));
        cat_sheet.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (cat_sheet_w - 24) as f32, (ch - 10) as f32).unwrap(),
            &p,
            Transform::identity(),
            None,
        );
        draw_text(&mut cat_sheet, rlabel, 22, ry as i32 + 10, (cat_sheet_w - 44) as i32, 22, 13, true, Align::Left, (34, 46, 68, 255), FontFamily::JhengHei);

        let make_pose = |yaw: f32, sit: bool| -> (CatRigPose, f32) {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE * 1.10;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 52.0, yaw.sin() * 52.0));
            step(&mut c, if sit { 3.0 } else { 0.30 });
            (c.evaluate_pose(), c.scale)
        };
        let (pose_side, sc) = make_pose(0.22, false);
        let (pose_front, _) = make_pose(1.52, true);

        // Col 0: Current production 2D stamped renderer
        let mut cur_pm = Pixmap::new(320, 320).unwrap();
        render_cat_with_appearance(&mut cur_pm, &pose_side, coat, &AppearanceConfig::default(), sc, false);
        // Col 1: New 3D Per-Pixel Surface Shader (Style A: clean storybook)
        let new_a = render_cat_3d_surface_prototype(&pose_side, coat, sc, false);
        // Col 2: New 3D Per-Pixel Surface Shader (Style B: fine fur texture + sculptural light)
        let new_b = render_cat_3d_surface_prototype(&pose_side, coat, sc, true);
        // Col 3: New 3D Per-Pixel Surface Shader (Front sit verification)
        let new_front = render_cat_3d_surface_prototype(&pose_front, coat, sc, false);

        for (ci, (tile, cap)) in [
            (&cur_pm, "現行 2D 貼片版"),
            (&new_a, "3D 曲面 A：乾淨繪本風"),
            (&new_b, "3D 曲面 B：細膩毛紋立體"),
            (&new_front, "3D 曲面：正面坐姿驗證"),
        ].iter().enumerate() {
            let tx = 12 + ci as i32 * cw as i32;
            cat_sheet.draw_pixmap(tx - 30, ry as i32 - 30, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut cat_sheet, cap, tx, ry as i32 + ch as i32 - 28, cw as i32, 20, 11, true, Align::Center, (62, 72, 90, 255), FontFamily::JhengHei);
        }
    }
    cat_sheet.save_png(out_dir().join("v053_cat_3d_surface_patterns_demo.png")).unwrap();

    // --- Render DEMO 3: Rewritten 3D Fur-Flow Watercolor Maine Coon Sheet ---
    let mw = 310u32;
    let mh = 278u32;
    let mc_w = mw * 3 + 24;
    let mc_h = 68 + mh * 3 + 16;
    let mut mc3_sheet = Pixmap::new(mc_w, mc_h).unwrap();
    mc3_sheet.fill(Color::from_rgba8(250, 246, 241, 255));
    draw_text(
        &mut mc3_sheet,
        "緬因貓重寫提案：3D 各向異性毛流 × 水彩濕染逐像素著色器（對照參考圖 #1）",
        0, 14, mc_w as i32, 28, 17, true, Align::Center, (52, 34, 26, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut mc3_sheet,
        "左：正面坐姿（奶油胸毛瀑布＋深咖啡肩羽白絲） · 中：3/4 站姿（水彩漸層柔光） · 右：側面（火紅漸層深黑羽尾）",
        0, 42, mc_w as i32, 20, 12, false, Align::Center, (112, 82, 68, 255), FontFamily::JhengHei,
    );

    let mc_rows: [(Coat, bool, &str); 3] = [
        (Coat::MaineCoonRed, false, "風格 A：繪本柔彩水彩毛流（柔和毛絲＋清晰輪廓，最貼合 2.5D 桌面貼紙風格）"),
        (Coat::MaineCoonRed, true, "風格 B：高還原寫實水彩筆觸（強烈毛流羽化、白毛高光絲、水彩紙紋，極致貼近圖 #1）"),
        (Coat::MaineCoon, true, "銀虎斑緬因貓（同套 3D 水彩毛流著色器驗證：雪白胸毛＋冷銀深灰肩羽）"),
    ];
    for (r_idx, &(coat, style_b, rlabel)) in mc_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * mh;
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(255, 253, 250, 255));
        mc3_sheet.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (mc_w - 24) as f32, (mh - 10) as f32).unwrap(),
            &p,
            Transform::identity(),
            None,
        );
        draw_text(&mut mc3_sheet, rlabel, 22, ry as i32 + 10, (mc_w - 44) as i32, 22, 13, true, Align::Left, (68, 42, 30, 255), FontFamily::JhengHei);

        for (c_idx, &(yaw, sit, vcap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE * 1.16;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let tile = render_cat_3d_surface_prototype(&pose, coat, c.scale, style_b);
            let tx = 12 + c_idx as i32 * mw as i32;
            mc3_sheet.draw_pixmap(tx - 5, ry as i32 - 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut mc3_sheet, vcap, tx, ry as i32 + mh as i32 - 28, mw as i32, 20, 12, true, Align::Center, (92, 64, 52, 255), FontFamily::JhengHei);
        }
    }
    mc3_sheet.save_png(out_dir().join("v053_maine_coon_3d_watercolor_demo.png")).unwrap();
}

/// Visual verification demos for v0.5.4 (`poteto-mode: prototype + visual-parity`):
/// 1. `v054_bezier_fins_all_sharks_and_blue_shark_demo.png`:
///    - Analytic Swept Bezier Blade Fin SDF fixing crooked capsule fins across ALL 4 sharks!
///    - Classic Blue Shark v2 (all 7 Reference Image #4 traits: overhanging conical snout, +18% torpedo body,
///      long dark-tipped sickle pectorals, razor dorsal + 2nd dorsal + anal fin, wide lunate tail,
///      high 45% countershading belly + 5 long gills, sleek vs cute eyes & closed vs subtle-teeth smile)
/// 2. `v054_rock_and_red_maine_coon_demo.png`:
///    - Silver Maine Coon rebuilt directly from Rock's 9 real photos (pale platinum-silver coat, mossy olive-green
///      eyes + black eyeliner, snow-white inner ear tufts/chest mane/ventral tail plume, brick-rose black-rimmed nose,
///      charcoal tabby bracelets & silver mittens)
///    - Autumn Red Maine Coon comparing Forest Olive-Green eyes vs Warm Amber-Copper eyes (with smoothed neck blend!)
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v054_bezier_sharks_and_rock_demos() {
    use crate::math::{lerp, project, smoothstep, Projected, Vec3, ELEVATION_RAD};
    use crate::render::sdf::{
        fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
        stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule,
    };
    use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};
    use crate::render::texture::apply_surface_textures;
    use crate::species::cat::CatRigPose;
    use crate::species::shark::{SharkController, SharkRigPose};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};
    use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Stroke};

    let start = Vec2::new(500.0, 500.0);

    // =========================================================================
    // ANALYTIC SWEPT BEZIER BLADE FIN SDF (Zero elbow kinks, razor-sharp tips!)
    // =========================================================================
    struct BezierBladeFin {
        pts: Vec<Vec2>,
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        tip_r: f32,
    }

    impl BezierBladeFin {
        fn new(r0: Vec2, c_lead: Vec2, tip: Vec2, c_trail: Vec2, r1: Vec2, tip_r: f32) -> Self {
            let quad = |a: Vec2, c: Vec2, b: Vec2, t: f32| -> Vec2 {
                let mt = 1.0 - t;
                Vec2::new(
                    mt * mt * a.x + 2.0 * mt * t * c.x + t * t * b.x,
                    mt * mt * a.y + 2.0 * mt * t * c.y + t * t * b.y,
                )
            };
            let steps = 7usize;
            let mut pts = Vec::with_capacity(steps * 2 + 1);
            // Smooth convex leading edge: r0 -> tip
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                pts.push(quad(r0, c_lead, tip, t));
            }
            // Smooth concave trailing edge: tip -> r1
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                pts.push(quad(tip, c_trail, r1, t));
            }
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for p in &pts {
                min_x = min_x.min(p.x);
                max_x = max_x.max(p.x);
                min_y = min_y.min(p.y);
                max_y = max_y.max(p.y);
            }
            Self {
                pts,
                min_x,
                max_x,
                min_y,
                max_y,
                tip_r,
            }
        }

        #[inline]
        fn dist(&self, px: f32, py: f32) -> f32 {
            let pad = self.tip_r + 14.0;
            if px < self.min_x - pad
                || px > self.max_x + pad
                || py < self.min_y - pad
                || py > self.max_y + pad
            {
                return 1000.0;
            }
            let n = self.pts.len();
            let mut d2 = f32::INFINITY;
            let mut inside = false;
            let mut j = n - 1;
            for i in 0..n {
                let a = self.pts[j];
                let b = self.pts[i];
                let ex = b.x - a.x;
                let ey = b.y - a.y;
                let wx = px - a.x;
                let wy = py - a.y;
                let elen2 = ex * ex + ey * ey;
                let t = if elen2 > 1e-6 {
                    ((wx * ex + wy * ey) / elen2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = wx - ex * t;
                let dy = wy - ey * t;
                let cand = dx * dx + dy * dy;
                if cand < d2 {
                    d2 = cand;
                }
                if (a.y > py) != (b.y > py) {
                    let x_int = a.x + (py - a.y) * (b.x - a.x) / (b.y - a.y);
                    if px < x_int {
                        inside = !inside;
                    }
                }
                j = i;
            }
            let sd = if inside { -d2.sqrt() } else { d2.sqrt() };
            sd - self.tip_r
        }
    }

    // Renders any shark variant using our NEW Analytic Swept Bezier Blade Fin SDF!
    // `blue_v2_mode`:
    //   0 = normal variant with Bezier Blade Fins (for Hammerhead / WhaleShark / Orca)
    //   1 = Blue Shark v2 A (7 Image #4 traits, sleek medium eye, closed smile)
    //   2 = Blue Shark v2 B (7 Image #4 traits, sleek medium eye, subtle toothy grin)
    //   3 = Blue Shark v2 C (7 Image #4 traits, larger cute eye, closed smile)
    let render_bezier_shark = |variant: SharkVariant, yaw: f32, blue_v2_mode: usize| -> Pixmap {
        let mut sh = SharkController::new(start);
        sh.set_variant(if blue_v2_mode > 0 { SharkVariant::Hammerhead } else { variant });
        sh.set_scale(SCALE_LARGE * 1.08);
        sh.pos = start;
        sh.yaw = yaw;
        sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
        for _ in 0..14 {
            sh.update(0.016);
        }
        let mut pose: SharkRigPose = sh.evaluate_pose();
        let is_v2 = blue_v2_mode > 0;
        let up = Vec3::new(0.0, 1.0, 0.0);

        // Build clean horizontal forward/right basis from spine
        let mut fwd = pose.spine[0].sub(pose.spine[5]);
        fwd.y = 0.0;
        let fwd = fwd.normalized();
        let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalized();

        // Extra secondary fins (2nd dorsal & anal fin for Blue Shark v2 matching Reference Image #4!)
        let mut extra_fins_3d: Vec<(Vec3, Vec3, Vec3, Vec3, Vec3, f32)> = Vec::new();

        if is_v2 {
            pose.variant = SharkVariant::Classic;
            pose.head_caps.clear();
            // Trait 1 & 2: +18% sleek torpedo elongation + sharp overhanging conical snout + ultra-slim caudal peduncle!
            let mid = pose.spine[3];
            let xs = [42.0_f32, 27.5, 13.0, -0.5, -13.0, -24.5, -34.0, -42.0];
            let ys = [2.6_f32, 1.2, 0.2, 0.0, -0.3, -0.4, -0.2, 0.0];
            let rs = [1.15_f32, 6.2, 11.4, 11.2, 8.2, 5.1, 3.0, 1.95];
            let z_sway = [0.6_f32, 0.3, -0.2, -0.4, 0.2, 1.1, 2.2, 3.8];
            for i in 0..8 {
                pose.spine[i] = mid
                    .add(fwd.scale(xs[i]))
                    .add(up.scale(ys[i]))
                    .add(right.scale(z_sway[i]));
                pose.spine_radii[i] = rs[i];
            }

            // Trait 4: Tall razor-sharp Great White first dorsal fin (convex leading, sweeping concave trailing!)
            let s3 = pose.spine[3];
            pose.dorsal[0] = s3.add(fwd.scale(8.8)).add(up.scale(9.2));
            pose.dorsal[1] = s3.add(fwd.scale(1.6)).add(up.scale(21.5));
            pose.dorsal[2] = s3.add(fwd.scale(-7.5)).add(up.scale(33.5));
            pose.dorsal[3] = s3.add(fwd.scale(-3.8)).add(up.scale(17.2));
            pose.dorsal[4] = s3.add(fwd.scale(-7.2)).add(up.scale(8.2));

            // Trait 3: Long sweeping sickle pectoral fins (+35% wing span matching Image #4!)
            let s2 = pose.spine[2];
            for (is_r, pec) in [(false, &mut pose.pec_l), (true, &mut pose.pec_r)] {
                let side = if is_r { 1.0_f32 } else { -1.0 };
                pec[0] = s2.add(fwd.scale(4.5)).add(up.scale(-4.2)).add(right.scale(side * 8.2));
                pec[1] = s2.add(fwd.scale(-3.5)).add(up.scale(-12.5)).add(right.scale(side * 22.0));
                pec[2] = s2.add(fwd.scale(-16.5)).add(up.scale(-20.5)).add(right.scale(side * 33.5));
                pec[3] = s2.add(fwd.scale(-7.8)).add(up.scale(-4.8)).add(right.scale(side * 7.8));
            }

            // Trait 5: Wide, high-symmetry sharp lunate crescent tail (lower lobe ~82% of upper lobe!)
            let s7 = pose.spine[7];
            let tb = pose.spine[7].sub(pose.spine[6]).normalized();
            pose.caudal[0] = s7;
            pose.caudal[1] = s7.add(tb.scale(10.5)).add(up.scale(13.0));
            pose.caudal[2] = s7.add(tb.scale(24.0)).add(up.scale(27.5));
            pose.caudal[3] = s7.add(tb.scale(7.5)).add(up.scale(-10.5));
            pose.caudal[4] = s7.add(tb.scale(17.5)).add(up.scale(-22.5));
            pose.caudal[5] = s7.add(tb.scale(6.8)).add(up.scale(0.8));

            // Trait 4b: Crisp 2nd small rear dorsal fin + small ventral anal fin right before caudal peduncle!
            let s5 = pose.spine[5];
            let s6 = pose.spine[6];
            let d2_root_f = s5.lerp(s6, 0.28).add(up.scale(3.6));
            let d2_root_b = s5.lerp(s6, 0.78).add(up.scale(2.8));
            let d2_tip = d2_root_b.add(tb.scale(3.5)).add(up.scale(6.6));
            let d2_cl = d2_root_f.lerp(d2_tip, 0.55).add(up.scale(0.8));
            let d2_ct = d2_tip.lerp(d2_root_b, 0.55).add(fwd.scale(1.1));
            extra_fins_3d.push((d2_root_f, d2_cl, d2_tip, d2_ct, d2_root_b, 0.35));

            let an_root_f = s5.lerp(s6, 0.35).add(up.scale(-3.2));
            let an_root_b = s5.lerp(s6, 0.80).add(up.scale(-2.6));
            let an_tip = an_root_b.add(tb.scale(3.2)).add(up.scale(-5.6));
            let an_cl = an_root_f.lerp(an_tip, 0.55).add(up.scale(-0.6));
            let an_ct = an_tip.lerp(an_root_b, 0.55).add(fwd.scale(1.0));
            extra_fins_3d.push((an_root_f, an_cl, an_tip, an_ct, an_root_b, 0.32));
        }

        let mut pm = Pixmap::new(340, 250).unwrap();
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        let s = sh.scale * 1.12;
        let origin = Vec2::new(w * 0.5, h * 0.62);
        let proj = |p: Vec3| project(p, origin, s);
        let pv2 = |p: Vec3| -> Vec2 {
            let pr = proj(p);
            Vec2::new(pr.x, pr.y)
        };

        // Dynamic ground shadow
        {
            let mut scaps: Vec<TaperCapsule> = Vec::with_capacity(14);
            for i in 0..pose.spine.len() - 1 {
                let (ax, az, ha) = project_to_floor(pose.spine[i]);
                let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
                scaps.push(TaperCapsule {
                    ax, ay: az, ra: pose.spine_radii[i] * 0.90 / (1.0 + ha * 0.012),
                    bx, by: bz, rb: pose.spine_radii[i + 1] * 0.90 / (1.0 + hb * 0.012),
                });
            }
            draw_dynamic_planar_shadow(&mut pm, &scaps, &[], origin, 1.0, s);
        }

        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(12);
        for i in 0..spine_p.len() - 1 {
            torso_caps.push(TaperCapsule {
                ax: spine_p[i].x, ay: spine_p[i].y, ra: pose.spine_radii[i] * s,
                bx: spine_p[i + 1].x, by: spine_p[i + 1].y, rb: pose.spine_radii[i + 1] * s,
            });
        }
        let mut head_caps: Vec<TaperCapsule> = Vec::new();
        for hc in &pose.head_caps {
            let pa = proj(hc.a);
            let pb = proj(hc.b);
            head_caps.push(TaperCapsule {
                ax: pa.x, ay: pa.y, ra: hc.ra * s,
                bx: pb.x, by: pb.y, rb: hc.rb * s,
            });
        }

        // Build ALL FINS as razor-sharp Analytic Swept Bezier Blade SDFs!
        let mut blade_fins: Vec<BezierBladeFin> = Vec::with_capacity(10);
        let tip_r = if pose.variant == SharkVariant::Orca { 1.05 * s } else { 0.42 * s };

        // 1. Primary Dorsal Fin (smooth convex lead -> razor tip -> smooth concave trail!)
        let d0 = pv2(pose.dorsal[0]);
        let d_tip = pv2(pose.dorsal[2]);
        let d4 = pv2(pose.dorsal[4]);
        let d_lead_ctrl = d0.lerp(d_tip, 0.52).add(d0.sub(d4).normalized().scale(3.6 * s));
        let d_trail_ctrl = d_tip.lerp(d4, 0.54).add(d0.sub(d4).normalized().scale(3.8 * s));
        blade_fins.push(BezierBladeFin::new(d0, d_lead_ctrl, d_tip, d_trail_ctrl, d4, tip_r));

        // 2. Left & Right Pectoral Fins (sleek swept sickle wings!)
        for pec in [&pose.pec_l, &pose.pec_r] {
            let p0 = pv2(pec[0]);
            let p1 = pv2(pec[1]);
            let p2 = pv2(pec[2]);
            let p3 = pv2(pec[3]);
            // Concave trailing control tucked cleanly inward toward p0..p1
            let p_trail = p2.lerp(p3, 0.52).lerp(p1, 0.24);
            let pec_r = if pose.variant == SharkVariant::Orca { 2.4 * s } else { 0.45 * s };
            blade_fins.push(BezierBladeFin::new(p0, p1, p2, p_trail, p3, pec_r));
        }

        // 3. Left & Right Pelvic Fins
        if pose.variant != SharkVariant::Orca {
            for pel in [&pose.pelvic_l, &pose.pelvic_r] {
                let p0 = pv2(pel[0]);
                let p1 = pv2(pel[1]);
                let dir = p1.sub(p0);
                let base_b = p0.add(dir.scale(0.45)).add(Vec2::new(0.0, -1.6 * s));
                let cl = p0.lerp(p1, 0.52);
                let ct = p1.lerp(base_b, 0.52);
                blade_fins.push(BezierBladeFin::new(p0, cl, p1, ct, base_b, 0.38 * s));
            }
        }

        // 4. Asymmetric/Symmetric Lunate Caudal Tail (Upper & Lower swept crescent blades!)
        let c0 = pv2(pose.caudal[0]);
        let c1 = pv2(pose.caudal[1]);
        let c2 = pv2(pose.caudal[2]);
        let c3 = pv2(pose.caudal[3]);
        let c4 = pv2(pose.caudal[4]);
        let c5 = pv2(pose.caudal[5]);
        let cu_lead = c0.lerp(c2, 0.50).lerp(c1, 0.65);
        let cu_trail = c2.lerp(c5, 0.55).lerp(c1, 0.22);
        blade_fins.push(BezierBladeFin::new(c0, cu_lead, c2, cu_trail, c5, 0.38 * s));
        let cl_lead = c0.lerp(c4, 0.50).lerp(c3, 0.65);
        let cl_trail = c4.lerp(c5, 0.55).lerp(c3, 0.22);
        blade_fins.push(BezierBladeFin::new(c0, cl_lead, c4, cl_trail, c5, 0.38 * s));

        // 5. Extra secondary dorsal + anal fins (for Blue Shark v2!)
        for &(rf, cl, tp, ct, rb, tr) in &extra_fins_3d {
            blade_fins.push(BezierBladeFin::new(pv2(rf), pv2(cl), pv2(tp), pv2(ct), pv2(rb), tr * s));
        }

        // Bounding box + Fine step=1.25 Marching Squares (zero jaggedness on sharp tips!)
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for c in torso_caps.iter().chain(head_caps.iter()) {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }
        for f in &blade_fins {
            min_x = min_x.min(f.min_x - f.tip_r);
            max_x = max_x.max(f.max_x + f.tip_r);
            min_y = min_y.min(f.min_y - f.tip_r);
            max_y = max_y.max(f.max_y + f.tip_r);
        }
        let border = 2.15 * s;
        let pad = border + 8.0 * s;
        let bx0 = (min_x - pad).max(0.0).floor();
        let by0 = (min_y - pad).max(0.0).floor();
        let bx1 = (max_x + pad).min(w).ceil();
        let by1 = (max_y + pad).min(h).ceil();
        let step_g = 1.25_f32;
        let gw = (((bx1 - bx0) / step_g).ceil() as usize + 2).max(4);
        let gh = (((by1 - by0) / step_g).ceil() as usize + 2).max(4);

        let k_fin = 1.05 * s;
        let k_head = if pose.variant == SharkVariant::Hammerhead { 1.45 * s } else { 2.0 * s };
        let mut field = vec![1000.0_f32; gw * gh];
        for gy in 0..gh {
            let py = by0 + gy as f32 * step_g;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step_g;
                let mut d_body = 1000.0_f32;
                for c in &torso_caps {
                    d_body = d_body.min(c.dist(px, py));
                }
                if !head_caps.is_empty() {
                    let mut d_h = 1000.0_f32;
                    for c in &head_caps {
                        d_h = d_h.min(c.dist(px, py));
                    }
                    d_body = smin(d_body, d_h, k_head);
                }
                let mut d_fins = 1000.0_f32;
                for f in &blade_fins {
                    d_fins = d_fins.min(f.dist(px, py));
                }
                field[row + gx] = smin(d_body, d_fins, k_fin);
            }
        }

        // Palette (for Blue Shark v2: refine to cool silvery ocean blue matching Reference Image #4!)
        let (dorsal_col, dorsal_deep, dorsal_hi, belly_col, ink_col) = match pose.variant {
            SharkVariant::Classic if is_v2 => (
                Color::from_rgba8(102, 134, 162, 255), // cool silvery steel-blue (Image #4!)
                Color::from_rgba8(68, 96, 126, 255),   // deep fin/dorsal shadow
                Color::from_rgba8(146, 178, 204, 255), // sunlit top specular ridge
                Color::from_rgba8(248, 250, 252, 255), // crisp snow-white belly
                Color::from_rgba8(28, 42, 58, 255),
            ),
            SharkVariant::Classic => (
                Color::from_rgba8(78, 120, 156, 255),
                Color::from_rgba8(60, 96, 130, 255),
                Color::from_rgba8(99, 146, 184, 255),
                Color::from_rgba8(244, 247, 250, 255),
                Color::from_rgba8(28, 42, 58, 255),
            ),
            SharkVariant::Hammerhead => (
                Color::from_rgba8(108, 128, 144, 255),
                Color::from_rgba8(82, 102, 118, 255),
                Color::from_rgba8(136, 158, 174, 255),
                Color::from_rgba8(248, 250, 252, 255),
                Color::from_rgba8(32, 44, 54, 255),
            ),
            SharkVariant::WhaleShark => (
                Color::from_rgba8(44, 66, 90, 255),
                Color::from_rgba8(30, 48, 68, 255),
                Color::from_rgba8(64, 92, 122, 255),
                Color::from_rgba8(245, 248, 251, 255),
                Color::from_rgba8(20, 33, 48, 255),
            ),
            SharkVariant::Orca => (
                Color::from_rgba8(28, 33, 42, 255),
                Color::from_rgba8(18, 22, 30, 255),
                Color::from_rgba8(58, 70, 90, 255),
                Color::from_rgba8(250, 252, 255, 255),
                Color::from_rgba8(14, 18, 24, 255),
            ),
        };

        // Pass 1: White die-cut sticker border
        if let Some(sp) = marching_squares_path(&field, gw, gh, bx0, by0, step_g, border) {
            let mut pt = Paint::default();
            pt.set_color(Color::from_rgba8(252, 253, 254, 255));
            pt.anti_alias = true;
            pm.fill_path(&sp, &pt, FillRule::Winding, Transform::identity(), None);
        }

        // Pass 2: Body fill + clip mask
        let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step_g, 0.0);
        let mut body_mask = Mask::new(pm.width(), pm.height()).unwrap();
        if let Some(ref bp) = body_path {
            let mut pt = Paint::default();
            pt.set_color(dorsal_col);
            pt.anti_alias = true;
            pm.fill_path(bp, &pt, FillRule::Winding, Transform::identity(), None);
            body_mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
        let mask_ref = Some(&body_mask);

        // Pass 3: High-contrast Countershading Belly (Trait 6: ~45% height on Blue Shark v2!) + Specular Dorsal Highlight + Dark Pectoral Fin Tips!
        let mut belly_pb = PathBuilder::new();
        let belly_height_frac = if is_v2 { 0.06_f32 } else { -0.22_f32 }; // higher up the flank for Image #4 half-blue/half-white!
        let mut top_pts: Vec<Vec2> = Vec::with_capacity(8);
        let mut bot_pts: Vec<Vec2> = Vec::with_capacity(8);
        for i in 0..8 {
            let r = pose.spine_radii[i];
            let p_top = proj(pose.spine[i].add(up.scale(r * belly_height_frac)));
            let p_bot = proj(pose.spine[i].add(up.scale(-r * 1.45)));
            top_pts.push(Vec2::new(p_top.x, p_top.y));
            bot_pts.push(Vec2::new(p_bot.x, p_bot.y));
        }
        belly_pb.move_to(top_pts[0].x, top_pts[0].y);
        for pt in &top_pts[1..] {
            belly_pb.line_to(pt.x, pt.y);
        }
        for pt in bot_pts.iter().rev() {
            belly_pb.line_to(pt.x, pt.y);
        }
        belly_pb.close();
        if let Some(bp_fill) = belly_pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(belly_col);
            pt.anti_alias = true;
            pm.fill_path(&bp_fill, &pt, FillRule::Winding, Transform::identity(), mask_ref);
        }

        // Subtle dorsal highlight band along upper back
        let mut hi_pb = PathBuilder::new();
        for i in 0..7 {
            let p = proj(pose.spine[i].add(up.scale(pose.spine_radii[i] * 0.56)));
            if i == 0 { hi_pb.move_to(p.x, p.y); } else { hi_pb.line_to(p.x, p.y); }
        }
        if let Some(hp) = hi_pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(dorsal_hi);
            pt.anti_alias = true;
            let st = Stroke { width: 3.0 * s, line_cap: LineCap::Round, ..Stroke::default() };
            pm.stroke_path(&hp, &pt, &st, Transform::identity(), mask_ref);
        }

        // Trait 3b: Dark-ink pectoral fin tip shading & underside contrast (Reference Image #4 signature!)
        if is_v2 {
            for pec in [&pose.pec_l, &pose.pec_r] {
                let pt = pv2(pec[2]);
                let pm_p = pv2(pec[1]).lerp(pt, 0.65);
                let ang = (pt.y - pm_p.y).atan2(pt.x - pm_p.x);
                fill_ellipse_rot(&mut pm, pt.x, pt.y, 7.5 * s, 3.0 * s, ang, dorsal_deep, mask_ref);
            }
            // Subtle darker shade along dorsal fin rear edge & caudal tips
            let dt = pv2(pose.dorsal[2]);
            let d_mid = pv2(pose.dorsal[3]).lerp(dt, 0.5);
            stroke_line_masked(&mut pm, d_mid.x, d_mid.y, dt.x, dt.y, 2.6 * s, dorsal_deep, mask_ref);
        }

        // Whale Shark starry spots (so Whale Shark stays recognizable!)
        if pose.variant == SharkVariant::WhaleShark {
            for i in 1..6 {
                for j in -1..=1 {
                    let sp = proj(pose.spine[i].add(up.scale(pose.spine_radii[i] * 0.55)).add(right.scale(j as f32 * 4.2)));
                    fill_ellipse_rot(&mut pm, sp.x, sp.y, 1.45 * s, 1.25 * s, 0.0, Color::from_rgba8(232, 240, 248, 235), mask_ref);
                }
            }
        }
        // Orca eye patch & saddle
        if pose.variant == SharkVariant::Orca {
            let ep = proj(pose.spine[1].add(up.scale(3.6)).add(right.scale(7.5)));
            fill_ellipse_rot(&mut pm, ep.x, ep.y, 4.8 * s, 2.1 * s, -0.18, belly_col, mask_ref);
            let sd = proj(pose.spine[4].add(up.scale(6.8)));
            fill_ellipse_rot(&mut pm, sd.x, sd.y, 6.2 * s, 2.8 * s, -0.25, Color::from_rgba8(148, 160, 178, 180), mask_ref);
        }

        // Pass 4: Crisp 5 Gill Slits (Trait 6: 5 longer gills right before pectoral fin on Blue Shark v2!)
        let view_d = Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos());
        let side_vis = right.dot(view_d);
        let vis_sign = if side_vis >= 0.0 { 1.0_f32 } else { -1.0 };
        if pose.variant != SharkVariant::Orca {
            let g_count = if is_v2 { 5 } else { 3 };
            for gi in 0..g_count {
                let frac = gi as f32 / (g_count - 1).max(1) as f32;
                let base = pose.spine[1].lerp(pose.spine[2], 0.42 + frac * 0.52);
                let r_g = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.42 + frac * 0.52);
                let p_top = proj(base.add(up.scale(r_g * 0.34)).add(right.scale(vis_sign * r_g * 0.88)));
                let p_mid = proj(base.add(fwd.scale(-1.2)).add(right.scale(vis_sign * r_g * 0.92)));
                let p_bot = proj(base.add(up.scale(-r_g * 0.32)).add(right.scale(vis_sign * r_g * 0.86)));
                stroke_quad_masked(&mut pm, (p_top.x, p_top.y), (p_mid.x, p_mid.y), (p_bot.x, p_bot.y), 1.05 * s, Color::from_rgba8(38, 62, 86, 215), mask_ref);
            }
        }

        // Pass 5: Eye & Mouth (Trait 1 & 7: set back ~40% from overhanging snout tip; sleek medium eye vs cute eye; closed vs subtle teeth!)
        let eye_anchor = if is_v2 {
            pose.spine[0].lerp(pose.spine[1], 0.72)
                .add(up.scale(2.4))
                .add(right.scale(vis_sign * 5.2))
        } else if pose.variant == SharkVariant::Hammerhead {
            pose.spine[0].add(right.scale(vis_sign * 13.5)).add(up.scale(0.8))
        } else {
            pose.spine[0].lerp(pose.spine[1], 0.55)
                .add(up.scale(1.6))
                .add(right.scale(vis_sign * 6.2))
        };
        let ep = proj(eye_anchor);
        let er = if is_v2 && blue_v2_mode != 3 { 2.45 * s } else { 3.35 * s };
        // Subtle cool grey iris halo on Blue Shark v2 (Image #4)
        if is_v2 {
            fill_circle(&mut pm, ep.x, ep.y, er + 0.95 * s, Color::from_rgba8(226, 236, 244, 210));
        }
        fill_circle(&mut pm, ep.x, ep.y, er, Color::from_rgba8(18, 26, 38, 255));
        fill_circle(&mut pm, ep.x - er * 0.28, ep.y - er * 0.28, er * 0.34, Color::WHITE);

        // Mouth tucked cleanly UNDER the overhanging snout (Image #4!)
        if is_v2 {
            let m_front = proj(pose.spine[0].lerp(pose.spine[1], 0.48).add(up.scale(-2.6)).add(right.scale(vis_sign * 3.8)));
            let m_back = proj(pose.spine[1].lerp(pose.spine[2], 0.16).add(up.scale(-4.8)).add(right.scale(vis_sign * 6.5)));
            let m_ctrl = Vec2::new(lerp(m_front.x, m_back.x, 0.50), lerp(m_front.y, m_back.y, 0.40) - 0.8 * s);
            if blue_v2_mode == 2 {
                // Subtle predatory grin with crisp mini white teeth (Image #4!)
                let mut mpb = PathBuilder::new();
                mpb.move_to(m_front.x, m_front.y);
                mpb.quad_to(m_ctrl.x, m_ctrl.y, m_back.x, m_back.y);
                mpb.quad_to(m_ctrl.x, m_ctrl.y + 3.4 * s, m_front.x, m_front.y);
                mpb.close();
                if let Some(mp) = mpb.finish() {
                    let mut pt = Paint::default();
                    pt.set_color(Color::from_rgba8(138, 42, 58, 255));
                    pt.anti_alias = true;
                    pm.fill_path(&mp, &pt, FillRule::Winding, Transform::identity(), mask_ref);
                }
                for ti in 0..4 {
                    let tf = 0.18 + ti as f32 * 0.20;
                    let tx = lerp(m_front.x, m_back.x, tf);
                    let ty = lerp(m_front.y, m_back.y, tf) - 0.2 * s;
                    fill_circle(&mut pm, tx, ty + 0.9 * s, 0.85 * s, Color::WHITE);
                }
            }
            stroke_quad_masked(&mut pm, (m_front.x, m_front.y), (m_ctrl.x, m_ctrl.y), (m_back.x, m_back.y), 1.25 * s, ink_col, mask_ref);
        }

        // Pass 6: Crisp outer marine-ink contour
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(ink_col);
            ink.anti_alias = true;
            let st = Stroke {
                width: 1.45 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pm.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }

        // Subtle internal pectoral root depth crease
        let p_root_a = pv2(pose.pec_l[0]);
        let p_root_b = pv2(pose.pec_l[3]);
        if is_v2 {
            let (ra, rb) = if vis_sign > 0.0 {
                (pv2(pose.pec_r[0]), pv2(pose.pec_r[3]))
            } else {
                (p_root_a, p_root_b)
            };
            stroke_line_masked(&mut pm, ra.x, ra.y, rb.x, rb.y, 1.05 * s, Color::from_rgba8(28, 42, 58, 120), mask_ref);
        }

        pm
    };

    // Compose DEMO 1 Sheet: Top 2 rows = ALL 4 SHARKS with Bezier Blade Fins; Bottom 3 rows = Blue Shark v2 A/B/C!
    let sw = 340u32;
    let sh_h = 228u32;
    let s1_w = sw * 2 + 24;
    let s1_h = 68 + sh_h * 5 + 16;
    let mut s1 = Pixmap::new(s1_w, s1_h).unwrap();
    s1.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut s1,
        "v0.5.4 鯊魚銳利彎刀貝茲鰭片（全品種根治歪曲）＋ 經典藍鯊 7 項對照改版 Demo",
        0, 14, s1_w as i32, 28, 16, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s1,
        "前 2 列：雙髻鯊／鯨鯊／殺人鯨換上貝茲銳利鰭片驗收   ·   後 3 列：新版經典藍鯊（7 項還原參考圖 #4）三選一",
        0, 42, s1_w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    // Row 0: Hammerhead (left) & WhaleShark (right) side profile with Bezier Blade Fins
    // Row 1: Orca (left) & Hammerhead 3/4 (right) with Bezier Blade Fins
    // Row 2..4: Blue Shark v2 A / B / C (Side + 3/4)
    let draw_card = |sheet: &mut Pixmap, ry: u32, tint: bool, title: &str| {
        let mut p = Paint::default();
        p.set_color(if tint { Color::from_rgba8(234, 240, 248, 255) } else { Color::WHITE });
        sheet.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s1_w - 24) as f32, (sh_h - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(sheet, title, 22, ry as i32 + 9, (s1_w - 44) as i32, 20, 12, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
    };

    // Row 0
    draw_card(&mut s1, 68, true, "全品種銳利鰭驗收 1：雙髻鯊（左・鐮刀背鰭＋銳利長鞭尾） · 鯨鯊（右・流線翼胸鰭＋俐落月牙尾）");
    let t_hh = render_bezier_shark(SharkVariant::Hammerhead, 0.08, 0);
    let t_ws = render_bezier_shark(SharkVariant::WhaleShark, 0.08, 0);
    s1.draw_pixmap(12, 68 + 6, t_hh.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    s1.draw_pixmap(12 + sw as i32, 68 + 6, t_ws.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    // Row 1
    draw_card(&mut s1, 68 + sh_h, true, "全品種銳利鰭驗收 2：殺人鯨（左・流線高背鰭＋平滑尾葉） · 雙髻鯊 3/4 游動視角（右）");
    let t_oc = render_bezier_shark(SharkVariant::Orca, 0.08, 0);
    let t_hh34 = render_bezier_shark(SharkVariant::Hammerhead, 0.56, 0);
    s1.draw_pixmap(12, (68 + sh_h) as i32 + 6, t_oc.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    s1.draw_pixmap(12 + sw as i32, (68 + sh_h) as i32 + 6, t_hh34.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    // Rows 2..4: Blue Shark v2 A / B / C
    let v2_rows: [(usize, &str); 3] = [
        (1, "藍鯊 v2 方案 A：7 項對照全改（懸突長吻＋大鐮刀黑尖胸鰭＋雙背鰭＋大月牙尾＋半白腹＋精悍中眼・閉口微笑）"),
        (2, "藍鯊 v2 方案 B：同方案 A 銳利流線身形 ＋ 參考圖 #4 標誌微露小尖牙（帥氣掠食微笑）"),
        (3, "藍鯊 v2 方案 C：同方案 A 銳利流線身形 ＋ 保留Ｑ版萌系大眼（閉口微笑）"),
    ];
    for (idx, &(mode, title)) in v2_rows.iter().enumerate() {
        let ry = 68 + (2 + idx as u32) * sh_h;
        draw_card(&mut s1, ry, false, title);
        for (ci, yaw) in [0.08_f32, 0.54_f32].iter().enumerate() {
            let tile = render_bezier_shark(SharkVariant::Classic, *yaw, mode);
            s1.draw_pixmap(12 + ci as i32 * sw as i32, ry as i32 + 6, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    s1.save_png(out_dir().join("v054_bezier_fins_all_sharks_and_blue_shark_demo.png")).unwrap();

    // =========================================================================
    // DEMO 2: REAL-PHOTO ROCK SILVER MAINE COON + RED MAINE COON EYE COMPARISON!
    // =========================================================================
    #[inline]
    fn hash3_r(x: i32, y: i32, z: i32) -> f32 {
        let mut h = (x.wrapping_mul(374761393))
            .wrapping_add(y.wrapping_mul(668265263))
            .wrapping_add(z.wrapping_mul(2147483647));
        h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        ((h ^ (h >> 16)) as u32 & 0x00FF_FFFF) as f32 / 16777215.0
    }
    #[inline]
    fn vnoise3_r(p: Vec3) -> f32 {
        let ix = p.x.floor() as i32;
        let iy = p.y.floor() as i32;
        let iz = p.z.floor() as i32;
        let fx = p.x - ix as f32;
        let fy = p.y - iy as f32;
        let fz = p.z - iz as f32;
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uy = fy * fy * (3.0 - 2.0 * fy);
        let uz = fz * fz * (3.0 - 2.0 * fz);
        let n000 = hash3_r(ix, iy, iz);
        let n100 = hash3_r(ix + 1, iy, iz);
        let n010 = hash3_r(ix, iy + 1, iz);
        let n110 = hash3_r(ix + 1, iy + 1, iz);
        let n001 = hash3_r(ix, iy, iz + 1);
        let n101 = hash3_r(ix + 1, iy, iz + 1);
        let n011 = hash3_r(ix, iy + 1, iz + 1);
        let n111 = hash3_r(ix + 1, iy + 1, iz + 1);
        lerp(
            lerp(lerp(n000, n100, ux), lerp(n010, n110, ux), uy),
            lerp(lerp(n001, n101, ux), lerp(n011, n111, ux), uy),
            uz,
        )
    }
    #[inline]
    fn fbm3_r(p: Vec3) -> f32 {
        0.58 * vnoise3_r(p)
            + 0.28 * vnoise3_r(p.scale(2.05).add(Vec3::new(11.3, 5.7, 3.1)))
            + 0.14 * vnoise3_r(p.scale(4.10).add(Vec3::new(23.1, 17.4, 9.2)))
    }
    #[inline]
    fn mix3_r(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
        let t = t.clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum McPart {
        Head,
        Ear(u8),
        Torso,
        Leg(u8),
        Tail,
    }
    #[derive(Clone, Copy)]
    struct McSeg {
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        pa: Vec2,
        pb: Vec2,
        u0: f32,
        u1: f32,
        part: McPart,
        up: Vec3,
        right: Vec3,
    }

    /// Evaluates either **Real-Photo Rock Silver Maine Coon** (`is_rock = true`)
    /// or **Autumn Red Maine Coon** (`is_rock = false`) in continuous 3D surface space!
    fn eval_mc_3d(is_rock: bool, part: McPart, u: f32, phi: f32, h_dir: Vec3, normal: Vec3) -> [f32; 3] {
        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        let key_dir = Vec3::new(-0.30, 0.78, 0.55).normalized();
        let ndl = normal.dot(key_dir).clamp(-1.0, 1.0);
        let shade = 0.87 + 0.18 * (ndl * 0.5 + 0.5);
        let rim = (1.0 - normal.dot(Vec3::new(0.0, sin_e, cos_e)).clamp(0.0, 1.0)).powf(2.4);

        let (s_along, s_across) = match part {
            McPart::Head => (h_dir.y * 1.1 + h_dir.x * 0.7, h_dir.z * 15.0 + h_dir.y * 3.5),
            McPart::Ear(_) => (u * 1.2, phi * 9.0),
            McPart::Torso => (u * 1.25, phi * 12.5),
            McPart::Leg(_) => (u * 1.35, phi * 10.5),
            McPart::Tail => (u * 1.05, phi * 11.5),
        };
        let flow = fbm3_r(Vec3::new(s_along * 1.5, s_across * 0.35, 1.7));
        let streak = 0.5 + 0.5 * ((s_across + (flow - 0.5) * 4.0) * 1.4).sin();
        let ridge = (1.0 - (s_across * 1.1 + (flow - 0.5) * 3.4 + s_along * 0.4).sin().abs()).powf(5.5)
            * smoothstep(0.38, 0.78, vnoise3_r(Vec3::new(s_along * 0.85, s_across * 0.25, 19.7)));
        let flow_warp = (flow - 0.5) * 0.30;
        let strand_mod = (streak - 0.5) * 0.20;

        let base = if is_rock {
            // === REAL ROCK (Black Silver Classic Tabby Maine Coon from 9 real photos!) ===
            let snow = [246.0, 247.0, 249.0];       // pure snow-white ruff, inner ear, ventral tail plume & muzzle
            let platinum = [214.0, 218.0, 222.0];   // luminous pale platinum-silver undercoat
            let ash_silver = [166.0, 171.0, 178.0]; // soft silver-grey mid-fur
            let charcoal = [54.0, 57.0, 64.0];      // bold black-silver tabby stripes & lynx ear tips
            let jet = [32.0, 34.0, 40.0];           // deep charcoal dorsal ridge & toe accents

            match part {
                McPart::Head => {
                    let mut c = mix3_r(platinum, ash_silver, smoothstep(-0.25, 0.65, h_dir.y + flow_warp * 0.3));
                    let z_abs = h_dir.z.abs();
                    // Bright snow-white chin, muzzle pads & pale eye spectacles (crown & cat-tree photos!)
                    let muzzle = smoothstep(0.34, 0.74, h_dir.x) * smoothstep(0.16, -0.35, h_dir.y) * smoothstep(0.62, 0.22, z_abs);
                    let spectacles = smoothstep(0.38, 0.74, h_dir.x) * smoothstep(0.45, 0.16, (z_abs - 0.44).abs()) * smoothstep(0.28, 0.02, (h_dir.y - 0.06).abs());
                    c = mix3_r(c, snow, muzzle.max(spectacles * 0.72) * 0.94);
                    // Crisp black-silver forehead "M" & crown stripes!
                    let m_zone = smoothstep(0.16, 0.56, h_dir.y) * smoothstep(0.12, 0.60, h_dir.x);
                    let m_c = smoothstep(0.10, 0.03, z_abs);
                    let m_s = smoothstep(0.10, 0.03, (z_abs - 0.28 - (h_dir.y - 0.24) * 0.18).abs());
                    c = mix3_r(c, charcoal, m_zone * m_c.max(m_s) * 0.92);
                    // Sweeping charcoal cheek mascara streaks framing snow-white cheek fluff
                    let cheek = smoothstep(0.30, 0.72, z_abs) * smoothstep(0.22, -0.14, h_dir.y) * smoothstep(-0.18, 0.42, h_dir.x);
                    let c_bar = smoothstep(0.48, 0.88, (h_dir.y * 22.0 + h_dir.x * 4.5 + flow_warp * 3.0).sin());
                    c = mix3_r(c, charcoal, cheek * c_bar * 0.82);
                    // Fluffy snow-white lower cheek ruff
                    let ruff = smoothstep(0.36, 0.78, z_abs) * smoothstep(-0.18, -0.58, h_dir.y + flow_warp * 0.2);
                    c = mix3_r(c, snow, ruff * 0.88);
                    c
                }
                McPart::Ear(_) => {
                    // Iconic Rock ears: pure SNOW-WHITE inner furnishings + silver-grey outer + dark charcoal lynx tips!
                    let inner_white = smoothstep(0.4, -0.6, phi.cos()); // front-facing inner ear
                    let mut c = mix3_r(ash_silver, snow, inner_white * 0.90);
                    let lynx_tip = smoothstep(0.62, 0.94, u + flow_warp * 0.14);
                    c = mix3_r(c, jet, lynx_tip * 0.92);
                    c
                }
                McPart::Torso => {
                    // Luminous platinum-silver coat with black-silver marbled tabby stripes + HUGE SNOW-WHITE CHEST MANE & BELLY!
                    let mut c = mix3_r(platinum, ash_silver, smoothstep(1.65, 0.15, phi.abs() + flow_warp * 0.5));
                    // Dark charcoal dorsal spine band
                    let dorsal = smoothstep(0.38, 0.10, phi.abs() + flow_warp * 0.22);
                    // Classic silver tabby rippling flank bands (bright silver gleams cleanly between stripes!)
                    let n_tab = fbm3_r(Vec3::new(u * 4.2, phi.sin() * 1.9, phi.cos() * 1.9)) - 0.5;
                    let flank_wave = ((u * 4.8 + phi.abs() * 0.52 + n_tab * 0.65) * std::f32::consts::TAU).sin();
                    let stripes = smoothstep(0.30, 0.82, flank_wave) * smoothstep(1.85, 1.05, phi.abs());
                    c = mix3_r(c, charcoal, dorsal.max(stripes * 0.85) * 0.88);
                    // Silky platinum guard-hair highlights over dark back stripes
                    c = mix3_r(c, snow, ridge * 0.45);
                    // Enormous cloud-like SNOW-WHITE chest mane & fluffy white underbelly (Rock's signature!)
                    let chest_mane = smoothstep(0.46, 0.86, u + flow_warp * 0.28) * smoothstep(0.95, 1.80, phi.abs() + flow_warp * 0.25);
                    let belly_white = smoothstep(1.68, 2.30, phi.abs() + flow_warp * 0.25);
                    c = mix3_r(c, snow, chest_mane.max(belly_white) * 0.96);
                    c
                }
                McPart::Leg(_) => {
                    // Bold dark charcoal tabby bracelets on pale silver legs -> big fluffy SNOW-WHITE mittens!
                    let mut c = mix3_r(platinum, ash_silver, smoothstep(0.82, 0.25, u));
                    let ring = smoothstep(0.28, 0.80, (u * 15.0 + phi.cos() * 0.28 + flow_warp * 2.5).sin());
                    let upper = smoothstep(0.82, 0.42, u);
                    c = mix3_r(c, charcoal, ring * upper * 0.88);
                    let mittens = smoothstep(0.70, 0.90, u);
                    c = mix3_r(c, snow, mittens * 0.94);
                    // Tiny charcoal toe-tip shadow just like Rock's crown photo!
                    let toe_tip = smoothstep(0.92, 1.0, u) * smoothstep(0.2, 0.8, phi.cos());
                    c = mix3_r(c, charcoal, toe_tip * 0.45);
                    c
                }
                McPart::Tail => {
                    // RED SOFA PHOTO MATCH: Silver-grey tabby on dorsal top, PURE SNOW-WHITE fluffy plume underneath!
                    let ventral_white = smoothstep(0.15, 1.45, phi.abs() + flow_warp * 0.35);
                    let dorsal_ring = smoothstep(0.25, 0.78, (u * 16.0 + flow_warp * 2.0).sin()) * (1.0 - ventral_white);
                    let mut c = mix3_r(ash_silver, charcoal, dorsal_ring * 0.78);
                    c = mix3_r(c, snow, ventral_white * 0.96);
                    c = mix3_r(c, snow, ridge * 0.45);
                    c
                }
            }
        } else {
            // === AUTUMN RED MAINE COON (Watercolor Reference Image #1, silky brushstrokes!) ===
            let c_cream = [252.0, 240.0, 220.0];
            let c_peach = [240.0, 198.0, 152.0];
            let c_cinnamon = [214.0, 134.0, 74.0];
            let c_terracotta = [188.0, 82.0, 46.0];
            let c_espresso = [74.0, 46.0, 34.0];
            let c_charcoal = [42.0, 28.0, 24.0];

            match part {
                McPart::Head => {
                    let mut c = mix3_r(c_peach, c_cinnamon, smoothstep(-0.2, 0.65, h_dir.y + flow_warp * 0.4));
                    let cheek_blush = smoothstep(0.18, 0.68, h_dir.z.abs())
                        * smoothstep(-0.35, 0.12, h_dir.y + flow_warp * 0.25)
                        * smoothstep(0.55, 0.05, h_dir.y)
                        * smoothstep(-0.15, 0.45, h_dir.x);
                    c = mix3_r(c, c_terracotta, cheek_blush * 0.85);
                    let under_cheek = smoothstep(0.32, 0.78, h_dir.z.abs()) * smoothstep(-0.08, -0.52, h_dir.y + flow_warp * 0.28);
                    c = mix3_r(c, c_espresso, under_cheek * 0.82);
                    let muzzle = smoothstep(0.35, 0.76, h_dir.x) * smoothstep(0.14, -0.34, h_dir.y - flow_warp * 0.18) * smoothstep(0.62, 0.22, h_dir.z.abs());
                    c = mix3_r(c, c_cream, muzzle * 0.96);
                    let crown = smoothstep(0.24, 0.68, h_dir.y) * smoothstep(0.10, 0.58, h_dir.x);
                    let m_streak = smoothstep(0.45, 0.88, (h_dir.z * 26.0 + flow_warp * 4.0).cos());
                    c = mix3_r(c, c_terracotta, crown * m_streak * 0.62);
                    c
                }
                McPart::Ear(_) => {
                    let inner_peach = mix3_r(c_cream, c_terracotta, 0.40 + u * 0.35);
                    mix3_r(inner_peach, c_charcoal, smoothstep(0.58, 0.94, u + flow_warp * 0.18) * 0.88)
                }
                McPart::Torso => {
                    let mut c = mix3_r(c_cinnamon, c_terracotta, smoothstep(1.2, 0.15, phi.abs() + flow_warp));
                    let back_wash = smoothstep(0.75, 0.15, phi.abs()) * smoothstep(0.30, 0.85, (u * 14.0 + flow_warp * 3.0).sin() * 0.5 + 0.5);
                    c = mix3_r(c, c_espresso, back_wash * 0.46);
                    let plume_f = smoothstep(0.42, 0.68, u + flow_warp * 0.25) * smoothstep(0.92, 0.66, u - flow_warp * 0.22)
                        * smoothstep(0.42, 1.05, phi.abs()) * smoothstep(2.25, 1.55, phi.abs());
                    let plume_s = smoothstep(0.10, 0.42, u + flow_warp * 0.25) * smoothstep(0.65, 0.35, u)
                        * smoothstep(0.65, 1.35, phi.abs()) * smoothstep(2.20, 1.65, phi.abs());
                    let plume = plume_f.max(plume_s * 0.78);
                    c = mix3_r(c, mix3_r(c_espresso, c_charcoal, streak), smoothstep(0.22, 0.78, plume + strand_mod * 0.45));
                    let mane = smoothstep(0.46, 0.86, u + flow_warp * 0.30) * smoothstep(1.05, 1.95, phi.abs() + flow_warp * 0.25);
                    c = mix3_r(c, c_cream, smoothstep(0.26, 0.82, mane + strand_mod * 0.35));
                    c = mix3_r(c, c_cream, ridge * (0.30 + 0.70 * plume) * 0.65);
                    c
                }
                McPart::Leg(leg_id) => {
                    let upper_plume = smoothstep(0.56, 0.14, u + flow_warp * 0.24) * if leg_id < 2 { 0.95 } else { 0.70 };
                    let mut c = mix3_r(c_cinnamon, c_peach, smoothstep(0.45, 0.85, u));
                    c = mix3_r(c, mix3_r(c_espresso, c_charcoal, 0.35), upper_plume);
                    c = mix3_r(c, c_cream, smoothstep(0.76, 0.95, u) * 0.92);
                    c = mix3_r(c, c_cream, ridge * upper_plume * 0.58);
                    c
                }
                McPart::Tail => {
                    let mut c = mix3_r(c_terracotta, c_cinnamon, smoothstep(0.0, 0.35, u));
                    let dark_sweep = smoothstep(0.24, 0.82, u + flow_warp * 0.28 + phi.cos() * 0.18);
                    c = mix3_r(c, mix3_r(c_espresso, c_charcoal, 0.55), dark_sweep * 0.94);
                    c = mix3_r(c, c_cream, ridge * (0.32 + 0.62 * dark_sweep) * 0.65);
                    c
                }
            }
        };

        let lum = strand_mod * 24.0;
        [
            ((base[0] + lum) * shade + rim * 16.0).clamp(0.0, 255.0),
            ((base[1] + lum * 0.95) * shade + rim * 15.0).clamp(0.0, 255.0),
            ((base[2] + lum * 0.90) * shade + rim * 14.0).clamp(0.0, 255.0),
        ]
    }

    let render_mc_tile = |pose: &CatRigPose, is_rock: bool, eye_color: Color, scale: f32| -> Pixmap {
        let mut pm = Pixmap::new(320, 320).unwrap();
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        let s = scale * 1.15;
        let origin = Vec2::new(w * 0.5, h * 0.64);
        let proj = |p: Vec3| project(p, origin, s);

        // Ground shadow
        {
            let mut scaps: Vec<TaperCapsule> = Vec::with_capacity(8);
            for i in 0..pose.spine.len() - 1 {
                let (ax, az, ha) = project_to_floor(pose.spine[i]);
                let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
                scaps.push(TaperCapsule {
                    ax, ay: az, ra: pose.spine_radii[i] * 0.90 / (1.0 + ha * 0.015),
                    bx, by: bz, rb: pose.spine_radii[i + 1] * 0.90 / (1.0 + hb * 0.015),
                });
            }
            draw_dynamic_planar_shadow(&mut pm, &scaps, &[], origin, pose.shadow_scale, s);
        }

        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let head_p = proj(pose.head);
        let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
        let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
        let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();

        let make_frame = |a: Vec3, b: Vec3| -> (Vec3, Vec3) {
            let fwd = b.sub(a).normalized();
            let mut up = Vec3::new(0.0, 1.0, 0.0).sub(fwd.scale(fwd.y));
            if up.len() < 1e-4 {
                up = Vec3::new(0.0, 0.0, 1.0).sub(fwd.scale(fwd.z));
            }
            let up = up.normalized();
            let right = Vec3::new(
                fwd.y * up.z - fwd.z * up.y,
                fwd.z * up.x - fwd.x * up.z,
                fwd.x * up.y - fwd.y * up.x,
            )
            .normalized();
            (up, right)
        };

        let mut sdf_caps: Vec<TaperCapsule> = Vec::with_capacity(40);
        let mut segs: Vec<McSeg> = Vec::with_capacity(40);
        let fluff = [1.08_f32, 1.08, 1.12, 1.26, 1.24];
        for i in 0..pose.spine.len() - 1 {
            let ra = pose.spine_radii[i] * fluff[i];
            let rb = pose.spine_radii[i + 1] * fluff[i + 1];
            sdf_caps.push(TaperCapsule {
                ax: spine_p[i].x, ay: spine_p[i].y, ra: ra * s,
                bx: spine_p[i + 1].x, by: spine_p[i + 1].y, rb: rb * s,
            });
            let (up, right) = make_frame(pose.spine[i], pose.spine[i + 1]);
            segs.push(McSeg {
                a: pose.spine[i], b: pose.spine[i + 1], ra, rb,
                pa: Vec2::new(spine_p[i].x, spine_p[i].y), pb: Vec2::new(spine_p[i + 1].x, spine_p[i + 1].y),
                u0: i as f32 / 4.0, u1: (i + 1) as f32 / 4.0,
                part: McPart::Torso, up, right,
            });
        }

        let hrx = pose.head_rx * 1.14;
        let hry = pose.head_ry * 1.05;
        let head_ell = EllipsePrim { cx: head_p.x, cy: head_p.y, rx: hrx * s, ry: hry * s };

        for (ei, (ear3, earp)) in [(&pose.ear_l, &ear_l_p), (&pose.ear_r, &ear_r_p)].iter().enumerate() {
            for i in 0..ear3.len() - 1 {
                let mut b3 = ear3[i + 1];
                let mut rb = pose.ear_radii[i + 1];
                if i + 1 == ear3.len() - 1 {
                    let dir = b3.sub(ear3[i]).normalized();
                    b3 = b3.add(dir.scale(4.0));
                    rb *= 0.68;
                }
                let pb = proj(b3);
                sdf_caps.push(TaperCapsule {
                    ax: earp[i].x, ay: earp[i].y, ra: pose.ear_radii[i] * s,
                    bx: pb.x, by: pb.y, rb: rb * s,
                });
                let (up, right) = make_frame(ear3[i], b3);
                segs.push(McSeg {
                    a: ear3[i], b: b3, ra: pose.ear_radii[i], rb,
                    pa: Vec2::new(earp[i].x, earp[i].y), pb: Vec2::new(pb.x, pb.y),
                    u0: i as f32 / 3.0, u1: (i + 1) as f32 / 3.0,
                    part: McPart::Ear(ei as u8), up, right,
                });
            }
        }
        for (li, leg) in pose.legs.iter().enumerate() {
            let r = leg.radius * 1.18;
            let pts: Vec<(Vec3, f32, f32)> = if let Some(hk) = leg.hock {
                vec![(leg.shoulder, r * 1.24, 0.0), (leg.knee, r * 1.04, 0.35), (hk, r * 0.80, 0.65), (leg.paw, r * 0.90, 0.86), (leg.paw_tip, r * 0.88, 1.0)]
            } else {
                vec![(leg.shoulder, r * 1.08, 0.0), (leg.knee, r * 0.94, 0.42), (leg.paw, r * 0.90, 0.82), (leg.paw_tip, r * 0.88, 1.0)]
            };
            for k in 0..pts.len() - 1 {
                let pa = proj(pts[k].0);
                let pb = proj(pts[k + 1].0);
                sdf_caps.push(TaperCapsule { ax: pa.x, ay: pa.y, ra: pts[k].1 * s, bx: pb.x, by: pb.y, rb: pts[k + 1].1 * s });
                let (up, right) = make_frame(pts[k].0, pts[k + 1].0);
                segs.push(McSeg {
                    a: pts[k].0, b: pts[k + 1].0, ra: pts[k].1, rb: pts[k + 1].1,
                    pa: Vec2::new(pa.x, pa.y), pb: Vec2::new(pb.x, pb.y),
                    u0: pts[k].2, u1: pts[k + 1].2,
                    part: McPart::Leg(li as u8), up, right,
                });
            }
        }
        let tail_n = (pose.tail.len() - 1) as f32;
        for i in 0..pose.tail.len() - 1 {
            let f0 = i as f32 / tail_n;
            let f1 = (i + 1) as f32 / tail_n;
            let ra = 5.6 + (f0 * PI).sin() * 3.4 - f0 * 1.1;
            let rb = 5.6 + (f1 * PI).sin() * 3.4 - f1 * 1.1;
            sdf_caps.push(TaperCapsule { ax: tail_p[i].x, ay: tail_p[i].y, ra: ra * s, bx: tail_p[i + 1].x, by: tail_p[i + 1].y, rb: rb * s });
            let (up, right) = make_frame(pose.tail[i], pose.tail[i + 1]);
            segs.push(McSeg {
                a: pose.tail[i], b: pose.tail[i + 1], ra, rb,
                pa: Vec2::new(tail_p[i].x, tail_p[i].y), pb: Vec2::new(tail_p[i + 1].x, tail_p[i + 1].y),
                u0: f0, u1: f1, part: McPart::Tail, up, right,
            });
        }

        let mut min_x = head_ell.cx - head_ell.rx;
        let mut max_x = head_ell.cx + head_ell.rx;
        let mut min_y = head_ell.cy - head_ell.ry;
        let mut max_y = head_ell.cy + head_ell.ry;
        for c in &sdf_caps {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }
        let border = 1.45 * s;
        let pad = border + 10.0 * s;
        let bx0 = (min_x - pad).max(0.0).floor();
        let by0 = (min_y - pad).max(0.0).floor();
        let bx1 = (max_x + pad).min(w).ceil();
        let by1 = (max_y + pad).min(h).ceil();
        let step_g = 2.0_f32;
        let gw = (((bx1 - bx0) / step_g).ceil() as usize + 2).max(4);
        let gh = (((by1 - by0) / step_g).ceil() as usize + 2).max(4);
        let mut field = vec![1000.0_f32; gw * gh];
        for gy in 0..gh {
            let py = by0 + gy as f32 * step_g;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step_g;
                let mut d = head_ell.dist(px, py);
                for (ci, c) in sdf_caps.iter().enumerate() {
                    let k = if ci < 4 { 3.2 * s } else if ci < 10 { 2.0 * s } else { 2.6 * s };
                    d = smin(d, c.dist(px, py), k);
                }
                if d.abs() < 5.5 * s {
                    d += (vnoise3_r(Vec3::new(px * 0.14 / s, py * 0.14 / s, 4.2)) - 0.5) * 1.4 * s;
                }
                field[row + gx] = d;
            }
        }

        if let Some(sp) = marching_squares_path(&field, gw, gh, bx0, by0, step_g, border) {
            let mut pt = Paint::default();
            pt.set_color(Color::WHITE);
            pt.anti_alias = true;
            pm.fill_path(&sp, &pt, FillRule::Winding, Transform::identity(), None);
        }
        let body_path: Option<Path> = marching_squares_path(&field, gw, gh, bx0, by0, step_g, 0.0);
        let mut body_mask = Mask::new(pm.width(), pm.height()).unwrap();
        if let Some(ref bp) = body_path {
            body_mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }

        // Smooth Soft-Z 3D Per-Pixel Surface Shader (extra-wide soft feather at Head-Neck boundary!)
        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        let cam_r = Vec3::new(1.0, 0.0, 0.0);
        let cam_u = Vec3::new(0.0, cos_e, -sin_e);
        let cam_f = Vec3::new(0.0, sin_e, cos_e);
        let inv_s = 1.0 / s.max(1e-4);
        let h_to_local = |v: Vec3| v.rotate_y(-pose.head_yaw).rotate_z(-pose.head_pitch).rotate_x(-pose.head_roll);
        let hr_b = h_to_local(cam_r);
        let hu_b = h_to_local(cam_u);
        let hf_b = h_to_local(cam_f);
        let inv_hrx = 1.0 / hrx.max(1.0);
        let inv_hry = 1.0 / hry.max(1.0);
        let h_sd = Vec3::new(hf_b.x * inv_hrx, hf_b.y * inv_hry, hf_b.z * inv_hrx);
        let h_a = h_sd.dot(h_sd);
        let h_inv_a = 1.0 / h_a.max(1e-6);

        let pw = pm.width() as usize;
        let ph = pm.height() as usize;
        let x0 = (bx0 as isize).clamp(0, pw as isize) as usize;
        let y0 = (by0 as isize).clamp(0, ph as isize) as usize;
        let x1 = (bx1 as isize).clamp(0, pw as isize) as usize;
        let y1 = (by1 as isize).clamp(0, ph as isize) as usize;
        let mask_data = body_mask.data();
        let pixels = pm.data_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let row_idx = py * pw;
            let hv = -(fy - head_p.y) * inv_s;
            for px in x0..x1 {
                let idx = row_idx + px;
                let ma = mask_data[idx];
                if ma == 0 { continue; }
                let fx = px as f32 + 0.5;

                struct GHit { valid: bool, z: f32, ed: f32, part: McPart, u: f32, phi: f32, hd: Vec3, n: Vec3 }
                let mk = || GHit { valid: false, z: f32::NEG_INFINITY, ed: f32::INFINITY, part: McPart::Torso, u: 0.5, phi: 0.0, hd: Vec3::new(1.0, 0.0, 0.0), n: cam_f };
                let mut ghits = [mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk()];

                let hu = (fx - head_p.x) * inv_s;
                let h_ro = Vec3::new(hr_b.x * hu + hu_b.x * hv, hr_b.y * hu + hu_b.y * hv, hr_b.z * hu + hu_b.z * hv);
                let h_so = Vec3::new(h_ro.x * inv_hrx, h_ro.y * inv_hry, h_ro.z * inv_hrx);
                let hb = h_so.dot(h_sd);
                let hc = h_so.dot(h_so) - 1.0;
                let disc = hb * hb - h_a * hc;
                if disc >= 0.0 {
                    let t = (-hb + disc.sqrt()) * h_inv_a;
                    let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    ghits[0] = GHit { valid: true, z: head_p.depth + t + 0.6, ed: -t.max(0.0) / hrx.max(1.0), part: McPart::Head, u: 0.5, phi: 0.0, hd, n: nw };
                } else {
                    let dh = ((hu * inv_hrx).powi(2) + (hv * inv_hry).powi(2)).sqrt() - 1.0;
                    let t = -hb * h_inv_a;
                    let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    ghits[0].ed = dh; ghits[0].part = McPart::Head; ghits[0].hd = hd; ghits[0].n = nw;
                }

                let mut best_cd = [f32::INFINITY; 9];
                for seg in &segs {
                    let gi = match seg.part {
                        McPart::Head => 0,
                        McPart::Ear(ei) => 1 + (ei as usize).min(1),
                        McPart::Torso => 3,
                        McPart::Leg(li) => 4 + (li as usize).min(3),
                        McPart::Tail => 8,
                    };
                    let abx = seg.pb.x - seg.pa.x;
                    let aby = seg.pb.y - seg.pa.y;
                    let len2 = abx * abx + aby * aby;
                    let t_seg = if len2 > 1e-4 { (((fx - seg.pa.x) * abx + (fy - seg.pa.y) * aby) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    let cx = seg.pa.x + abx * t_seg;
                    let cy = seg.pa.y + aby * t_seg;
                    let r = lerp(seg.ra, seg.rb, t_seg);
                    let du = (fx - cx) * inv_s;
                    let dv = -(fy - cy) * inv_s;
                    let r_perp = (du * du + dv * dv).sqrt();
                    let norm_d = (r_perp - r) / r.max(1.0);
                    let c3 = seg.a.lerp(seg.b, t_seg);
                    if r_perp <= r {
                        let dz = (r * r - r_perp * r_perp).max(0.0).sqrt();
                        let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv)).add(cam_f.scale(dz));
                        let z = p3.dot(cam_f);
                        let prefer = !ghits[gi].valid || (gi == 8 && z > ghits[gi].z + 3.5) || (norm_d < best_cd[gi] && z > ghits[gi].z - 3.5);
                        if prefer {
                            best_cd[gi] = norm_d;
                            let n3 = p3.sub(c3).normalized();
                            ghits[gi] = GHit { valid: true, z, ed: norm_d, part: seg.part, u: lerp(seg.u0, seg.u1, t_seg), phi: n3.dot(seg.right).atan2(n3.dot(seg.up)), hd: Vec3::new(1.0, 0.0, 0.0), n: n3 };
                        }
                    } else if !ghits[gi].valid && norm_d < ghits[gi].ed {
                        let n3 = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                        ghits[gi].ed = norm_d; ghits[gi].part = seg.part; ghits[gi].u = lerp(seg.u0, seg.u1, t_seg); ghits[gi].phi = n3.dot(seg.right).atan2(n3.dot(seg.up)); ghits[gi].n = n3;
                    }
                }

                let mut max_z = f32::NEG_INFINITY;
                for gh in &ghits { if gh.valid && gh.z > max_z { max_z = gh.z; } }
                let rgb = if max_z > f32::NEG_INFINITY {
                    let mut sw_acc = 0.0_f32;
                    let mut acc = [0.0_f32; 3];
                    for gh in &ghits {
                        if !gh.valid { continue; }
                        let dz = max_z - gh.z;
                        if dz > 7.5 { continue; }
                        let w_z = (-dz * 0.65).exp();
                        let w_cov = smoothstep(0.02, -0.28, gh.ed).max(0.06);
                        let w = w_z * w_cov;
                        let c = eval_mc_3d(is_rock, gh.part, gh.u, gh.phi, gh.hd, gh.n);
                        acc[0] += c[0] * w; acc[1] += c[1] * w; acc[2] += c[2] * w;
                        sw_acc += w;
                    }
                    if sw_acc > 1e-5 { [acc[0] / sw_acc, acc[1] / sw_acc, acc[2] / sw_acc] } else { [210.0, 210.0, 210.0] }
                } else {
                    let mut bi = 3usize;
                    let mut bd = f32::INFINITY;
                    for (i, gh) in ghits.iter().enumerate() { if gh.ed < bd { bd = gh.ed; bi = i; } }
                    let gh = &ghits[bi];
                    eval_mc_3d(is_rock, gh.part, gh.u, gh.phi, gh.hd, gh.n)
                };

                let p4 = idx * 4;
                if ma == 255 {
                    pixels[p4] = rgb[0].round() as u8;
                    pixels[p4 + 1] = rgb[1].round() as u8;
                    pixels[p4 + 2] = rgb[2].round() as u8;
                    pixels[p4 + 3] = 255;
                } else {
                    let a = ma as f32 / 255.0;
                    let ia = 1.0 - a;
                    pixels[p4] = (rgb[0] * a + pixels[p4] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 1] = (rgb[1] * a + pixels[p4 + 1] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 2] = (rgb[2] * a + pixels[p4 + 2] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 3] = (255.0 * a + pixels[p4 + 3] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        apply_surface_textures(&mut pm, &body_mask, bx0, by0, bx1, by1, spine_p[2], s, true, false);

        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(if is_rock { Color::from_rgba8(64, 70, 80, 170) } else { Color::from_rgba8(108, 64, 42, 145) });
            ink.anti_alias = true;
            let st = Stroke { width: 1.15 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            pm.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }

        // Face: Brick-rose black-rimmed nose (Rock!) + Delicate white whiskers + Recommended Eye Colors with crisp black eyeliner!
        let view_d = Vec3::new(0.0, sin_e, cos_e);
        let project_head = |az: f32, el: f32| -> Option<(Projected, f32)> {
            let ldir = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
            let lp = Vec3::new(ldir.x * hrx, ldir.y * hry, ldir.z * hrx);
            let wp = pose.head.add(lp.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw));
            let wn = ldir.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);
            let f = wn.dot(view_d);
            if f > 0.08 { Some((proj(wp), f)) } else { None }
        };
        if let Some((np, nf)) = project_head(0.0, -0.22) {
            let nr = 1.95 * s * nf.clamp(0.45, 1.0);
            if is_rock {
                // Rock's real brick-rose nose with crisp dark outline!
                fill_circle(&mut pm, np.x, np.y, nr + 0.55 * s, Color::from_rgba8(42, 36, 38, 230));
                fill_circle(&mut pm, np.x, np.y, nr, Color::from_rgba8(186, 108, 104, 255));
            } else {
                fill_circle(&mut pm, np.x, np.y, nr, Color::from_rgba8(204, 86, 82, 255));
            }
            if nf > 0.30 {
                let m_col = Color::from_rgba8(52, 42, 40, 215);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x - 2.2 * s * nf, np.y + 3.8 * s), (np.x - 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x + 2.2 * s * nf, np.y + 3.8 * s), (np.x + 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
            }
            for side in [-1.0_f32, 1.0] {
                if let Some((wp, wf)) = project_head(side * 0.50, -0.26) {
                    for k in 0..3 {
                        let dy = (k as f32 - 1.0) * 1.9 * s;
                        stroke_line_masked(
                            &mut pm, wp.x, wp.y + dy * 0.3,
                            wp.x + side * 12.0 * s * wf.clamp(0.45, 1.0), wp.y + dy * 1.15 - 0.5 * s,
                            0.72 * s,
                            if is_rock { Color::from_rgba8(236, 240, 244, 215) } else { Color::from_rgba8(126, 86, 66, 180) },
                            None,
                        );
                    }
                }
            }
        }
        // Recommended transparent-hollow eyes + subtle jet-black outer eyeliner ring (matches Rock's real eyes!)
        for side in [-1.0_f32, 1.0] {
            if let Some((ep, f)) = project_head(side * 0.50, 0.05) {
                let rx = 3.55 * s * f.clamp(0.38, 1.0);
                let ry = 4.65 * s;
                stroke_ellipse_rot(&mut pm, ep.x, ep.y, rx + 0.55 * s, ry + 0.55 * s, 0.0, 0.85 * s, Color::from_rgba8(32, 34, 40, 220));
                stroke_ellipse_rot(&mut pm, ep.x, ep.y, rx, ry, 0.0, 1.75 * s, eye_color);
            }
        }

        pm
    };

    let mw = 310u32;
    let mh = 278u32;
    let s2_w = mw * 3 + 24;
    let s2_h = 68 + mh * 3 + 16;
    let mut s2 = Pixmap::new(s2_w, s2_h).unwrap();
    s2.fill(Color::from_rgba8(248, 247, 245, 255));
    draw_text(
        &mut s2,
        "v0.5.4 緬因貓實拍還原 Demo：Rock 銀虎斑（依 9 張原圖重製）＋ 紅棕緬因貓眼色挑選",
        0, 14, s2_w as i32, 28, 16, true, Align::Center, (34, 38, 48, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s2,
        "左：正面坐姿（檢視眼色／鼻頭／雪白圍脖） · 中：3/4 站姿（檢視毛流與虎斑） · 右：側面（檢視 Rock 雪白下蓬尾）",
        0, 42, s2_w as i32, 20, 11, false, Align::Center, (94, 96, 108, 255), FontFamily::JhengHei,
    );

    let mc_rows: [(bool, Color, &str); 3] = [
        (true, Color::from_rgba8(134, 168, 86, 255), "Row 1：銀虎斑 Rock 實拍還原版（亮鉑銀底＋雪白耳內／胸圍脖／腹側雪白蓬尾＋實拍橄欖苔綠眼 #86A856）"),
        (false, Color::from_rgba8(90, 156, 88, 255), "Row 2：紅棕緬因貓 — 推薦眼色 A「深森林橄欖綠 #5A9C58 ＋ 細黑眼線」（與暖橘頰高級互補）"),
        (false, Color::from_rgba8(164, 96, 44, 255), "Row 3：紅棕緬因貓 — 推薦眼色 B「深琥珀銅色 #A4602C ＋ 細黑眼線」（溫潤大地同色系）"),
    ];
    for (r_idx, &(is_rock, eye_col, title)) in mc_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * mh;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s2.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s2_w - 24) as f32, (mh - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s2, title, 22, ry as i32 + 10, (s2_w - 44) as i32, 22, 12, true, Align::Left, (44, 48, 58, 255), FontFamily::JhengHei);

        for (c_idx, &(yaw, sit, cap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = if is_rock { Coat::MaineCoon } else { Coat::MaineCoonRed };
            c.scale = SCALE_LARGE * 1.16;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let tile = render_mc_tile(&pose, is_rock, eye_col, c.scale);
            let tx = 12 + c_idx as i32 * mw as i32;
            s2.draw_pixmap(tx - 5, ry as i32 - 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut s2, cap, tx, ry as i32 + mh as i32 - 28, mw as i32, 20, 12, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    s2.save_png(out_dir().join("v054_rock_and_red_maine_coon_demo.png")).unwrap();
}

/// Visual verification demos for v0.5.5 (`poteto-mode: prototype + visual-parity`):
/// 1. `v055_smooth_capsule_sharks_and_new_heads.png`:
///    - Keeps the beloved old-style soft die-cut sticker shark look (NO BezierBladeFin!)
///    - Subdivides dorsal & caudal fin curves into 5 smooth small TaperCapsules (eliminates crooked kinks!)
///    - Sculpted NEW Blue Shark head model (flat-arched upper brow + overhanging snout + underslung lower jaw)
///    - Sculpted NEW Orca head model (bold rounded melon dome forehead + blunt rounded white chin, zero dolphin beak!)
/// 2. `v055_organic_maine_coon_black_eyes.png`:
///    - Rewritten non-periodic, domain-warped random marbled/broken fur patterns on BOTH Rock Silver & Autumn Red Maine Coons
///    - Sleek Charcoal-Black default eyes (`#1E2026`)!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v055_sharks_and_organic_mc_demo() {
    use crate::math::{lerp, project, smoothstep, Projected, Vec3, ELEVATION_RAD};
    use crate::render::sdf::{
        fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
        stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule,
    };
    use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};
    use crate::render::texture::apply_surface_textures;
    use crate::species::cat::CatRigPose;
    use crate::species::shark::{SharkCap, SharkController, SharkRigPose};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};
    use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Stroke};

    let start = Vec2::new(500.0, 500.0);

    // =========================================================================
    // DEMO 1: Old-Style Soft Sticker Sharks + Smooth Multi-Capsule Fins
    //         + Sculpted NEW Blue Shark Head & NEW Orca Melon Head!
    // =========================================================================
    let push_smooth_curve_caps = |out: &mut Vec<TaperCapsule>,
                                  p0: Vec2,
                                  pc: Vec2,
                                  p1: Vec2,
                                  r0: f32,
                                  rc: f32,
                                  r1: f32,
                                  segs: usize| {
        let eval_p = |t: f32| -> Vec2 {
            let mt = 1.0 - t;
            Vec2::new(
                mt * mt * p0.x + 2.0 * mt * t * pc.x + t * t * p1.x,
                mt * mt * p0.y + 2.0 * mt * t * pc.y + t * t * p1.y,
            )
        };
        let eval_r = |t: f32| -> f32 {
            let mt = 1.0 - t;
            mt * mt * r0 + 2.0 * mt * t * rc + t * t * r1
        };
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let a = eval_p(t0);
            let b = eval_p(t1);
            out.push(TaperCapsule {
                ax: a.x,
                ay: a.y,
                ra: eval_r(t0),
                bx: b.x,
                by: b.y,
                rb: eval_r(t1),
            });
        }
    };

    // Renders old-style sticker shark with smooth multi-capsule dorsal/caudal fins & new Blue/Orca head models!
    let render_smooth_old_shark = |variant: SharkVariant, yaw: f32, new_head: bool| -> Pixmap {
        let mut sh = SharkController::new(start);
        sh.set_variant(variant);
        sh.set_scale(SCALE_LARGE * 1.10);
        sh.pos = start;
        sh.yaw = yaw;
        sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
        for _ in 0..14 {
            sh.update(0.016);
        }
        let mut pose: SharkRigPose = sh.evaluate_pose();
        let up = Vec3::new(0.0, 1.0, 0.0);
        let mut fwd = pose.spine[0].sub(pose.spine[4]);
        fwd.y = 0.0;
        let fwd = fwd.normalized();
        let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalized();

        if new_head {
            match variant {
                SharkVariant::Classic => {
                    // NEW GREAT WHITE / BLUE SHARK HEAD MODEL (Reference Image #4 — ZERO tuna look!):
                    // 1. Gently arched upper dorsal brow running straight out to an overhanging conical snout tip
                    // 2. Dedicated RECESSED UNDERSLUNG lower jaw / chin capsule underneath!
                    // 3. Keep classic balanced shark torso & asymmetric shark tail (longer upper lobe, shorter lower lobe)!
                    let s2 = pose.spine[2];
                    pose.spine[1] = s2.add(fwd.scale(11.4)).add(up.scale(1.6));
                    pose.spine[0] = s2.add(fwd.scale(24.8)).add(up.scale(3.4)); // overhanging upper snout!
                    pose.spine_radii[0] = 1.95;
                    pose.spine_radii[1] = 8.4;
                    pose.spine_radii[2] = 12.6;
                    pose.spine_radii[3] = 11.8;
                    pose.spine_radii[4] = 9.0;
                    pose.spine_radii[5] = 6.1;
                    pose.spine_radii[6] = 3.9;
                    pose.spine_radii[7] = 2.6;

                    pose.head_caps.clear();
                    // Upper brow ridge fairing smoothly from dorsal shoulder into conical snout
                    pose.head_caps.push(SharkCap {
                        a: s2.add(fwd.scale(6.0)).add(up.scale(3.6)),
                        ra: 8.6,
                        b: pose.spine[0].add(fwd.scale(-2.2)).add(up.scale(-0.3)),
                        rb: 2.35,
                    });
                    // Recessed underslung lower jaw / white chin tucked cleanly BELOW the overhanging snout!
                    pose.head_caps.push(SharkCap {
                        a: s2.add(fwd.scale(3.2)).add(up.scale(-3.8)),
                        ra: 7.4,
                        b: s2.add(fwd.scale(15.2)).add(up.scale(-3.4)),
                        rb: 3.1,
                    });

                    // Taller graceful sickle dorsal fin (smooth multi-capsule!)
                    let s3 = pose.spine[3];
                    pose.dorsal[0] = s3.add(fwd.scale(7.4)).add(up.scale(9.4));
                    pose.dorsal[1] = s3.add(fwd.scale(2.2)).add(up.scale(19.8));
                    pose.dorsal[2] = s3.add(fwd.scale(-5.4)).add(up.scale(28.0));
                    pose.dorsal[3] = s3.add(fwd.scale(-2.6)).add(up.scale(16.6));
                    pose.dorsal[4] = s3.add(fwd.scale(-5.6)).add(up.scale(9.0));
                    pose.dorsal_radii = [4.6, 3.3, 1.55, 2.5, 4.0];

                    // Graceful asymmetric shark tail (longer upper lobe, slightly stronger lower lobe)
                    let s7 = pose.spine[7];
                    let tb = pose.spine[7].sub(pose.spine[6]).normalized();
                    pose.caudal[1] = s7.add(tb.scale(7.4)).add(up.scale(9.8));
                    pose.caudal[2] = s7.add(tb.scale(18.6)).add(up.scale(20.6));
                    pose.caudal[3] = s7.add(tb.scale(5.4)).add(up.scale(-6.2));
                    pose.caudal[4] = s7.add(tb.scale(11.6)).add(up.scale(-12.2));
                    pose.caudal_radii = [2.8, 2.8, 1.35, 2.4, 1.30, 2.0];
                }
                SharkVariant::Orca => {
                    // NEW REALISTIC-CUTE ORCA HEAD MODEL (NO pointy dolphin beak!):
                    // 1. Bold, smoothly rounded bulbous jet-black MELON forehead dome
                    // 2. Smooth blunt rounded snout/chin curving gently into snowy-white throat!
                    let s2 = pose.spine[2];
                    pose.spine[1] = s2.add(fwd.scale(10.2)).add(up.scale(1.6));
                    pose.spine[0] = s2.add(fwd.scale(19.8)).add(up.scale(0.8)); // blunt rounded front, NOT pointy beak!
                    pose.spine_radii[0] = 6.2; // bold rounded Orca melon!
                    pose.spine_radii[1] = 11.4;
                    pose.spine_radii[2] = 13.4;

                    pose.head_caps.clear();
                    // Smooth bulbous upper melon forehead dome
                    pose.head_caps.push(SharkCap {
                        a: s2.add(fwd.scale(5.5)).add(up.scale(3.6)),
                        ra: 9.8,
                        b: s2.add(fwd.scale(17.8)).add(up.scale(3.4)),
                        rb: 6.4,
                    });
                    // Rounded lower jaw / white chin meeting the melon cleanly at a gentle blunt rostrum
                    pose.head_caps.push(SharkCap {
                        a: s2.add(fwd.scale(5.5)).add(up.scale(-3.2)),
                        ra: 9.0,
                        b: s2.add(fwd.scale(21.4)).add(up.scale(-2.0)),
                        rb: 4.3,
                    });
                }
                _ => {}
            }
        }

        let mut pm = Pixmap::new(340, 240).unwrap();
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        let s = sh.scale * 1.15;
        let origin = Vec2::new(w * 0.5, h * 0.64);
        let proj = |p: Vec3| project(p, origin, s);
        let pv2 = |p: Vec3| -> Vec2 {
            let pr = proj(p);
            Vec2::new(pr.x, pr.y)
        };

        // Ground shadow
        {
            let mut scaps: Vec<TaperCapsule> = Vec::with_capacity(14);
            for i in 0..pose.spine.len() - 1 {
                let (ax, az, ha) = project_to_floor(pose.spine[i]);
                let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
                scaps.push(TaperCapsule {
                    ax, ay: az, ra: pose.spine_radii[i] * 0.90 / (1.0 + ha * 0.012),
                    bx, by: bz, rb: pose.spine_radii[i + 1] * 0.90 / (1.0 + hb * 0.012),
                });
            }
            draw_dynamic_planar_shadow(&mut pm, &scaps, &[], origin, 1.0, s);
        }

        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(7);
        for i in 0..spine_p.len() - 1 {
            torso_caps.push(TaperCapsule {
                ax: spine_p[i].x, ay: spine_p[i].y, ra: pose.spine_radii[i] * s,
                bx: spine_p[i + 1].x, by: spine_p[i + 1].y, rb: pose.spine_radii[i + 1] * s,
            });
        }
        let mut head_caps: Vec<TaperCapsule> = Vec::new();
        for hc in &pose.head_caps {
            let pa = proj(hc.a);
            let pb = proj(hc.b);
            head_caps.push(TaperCapsule {
                ax: pa.x, ay: pa.y, ra: hc.ra * s,
                bx: pb.x, by: pb.y, rb: hc.rb * s,
            });
        }

        // SMOOTH MULTI-CAPSULE DORSAL FIN (5 small subdivided capsules along each smooth Bezier edge -> ZERO crookedness!)
        let mut dorsal_caps: Vec<TaperCapsule> = Vec::with_capacity(14);
        let d0 = pv2(pose.dorsal[0]);
        let d1 = pv2(pose.dorsal[1]);
        let d2 = pv2(pose.dorsal[2]);
        let d3 = pv2(pose.dorsal[3]);
        let d4 = pv2(pose.dorsal[4]);
        // Smooth control points derived cleanly without mid-fin twist kink
        let d_lead_c = d0.lerp(d2, 0.50).lerp(d1, 0.72);
        let d_trail_c = d4.lerp(d2, 0.50).lerp(d3, 0.72);
        push_smooth_curve_caps(&mut dorsal_caps, d0, d_lead_c, d2, pose.dorsal_radii[0] * s, pose.dorsal_radii[1] * s, pose.dorsal_radii[2] * s, 5);
        push_smooth_curve_caps(&mut dorsal_caps, d4, d_trail_c, d2, pose.dorsal_radii[4] * s, pose.dorsal_radii[3] * s, pose.dorsal_radii[2] * s, 5);
        // Solid interior filler ribs so dorsal fin has zero hollow center
        dorsal_caps.push(TaperCapsule { ax: d0.x, ay: d0.y, ra: pose.dorsal_radii[0] * s, bx: d4.x, by: d4.y, rb: pose.dorsal_radii[4] * s });
        dorsal_caps.push(TaperCapsule { ax: d_lead_c.x, ay: d_lead_c.y, ra: pose.dorsal_radii[1] * 0.92 * s, bx: d_trail_c.x, by: d_trail_c.y, rb: pose.dorsal_radii[3] * 0.92 * s });

        // SMOOTH MULTI-CAPSULE PECTORAL & PELVIC FINS
        let mut fin_caps: Vec<TaperCapsule> = Vec::with_capacity(20);
        for pec in [&pose.pec_l, &pose.pec_r] {
            let p0 = pv2(pec[0]);
            let p1 = pv2(pec[1]);
            let p2 = pv2(pec[2]);
            let p3 = pv2(pec[3]);
            push_smooth_curve_caps(&mut fin_caps, p0, p1, p2, pose.pec_radii[0] * s, pose.pec_radii[1] * s, pose.pec_radii[2] * s, 4);
            let p_trail = p3.lerp(p2, 0.50).lerp(p1, 0.35);
            push_smooth_curve_caps(&mut fin_caps, p3, p_trail, p2, pose.pec_radii[3] * s, pose.pec_radii[1] * 0.85 * s, pose.pec_radii[2] * s, 4);
            fin_caps.push(TaperCapsule { ax: p0.x, ay: p0.y, ra: pose.pec_radii[0] * 0.92 * s, bx: p3.x, by: p3.y, rb: pose.pec_radii[3] * 0.92 * s });
        }
        for pel in [&pose.pelvic_l, &pose.pelvic_r] {
            let p0 = pv2(pel[0]);
            let p1 = pv2(pel[1]);
            fin_caps.push(TaperCapsule { ax: p0.x, ay: p0.y, ra: pose.pelvic_radii[0] * s, bx: p1.x, by: p1.y, rb: pose.pelvic_radii[1] * s });
        }

        // SMOOTH MULTI-CAPSULE CAUDAL TAIL (5 small smooth capsules along upper & lower lobes!)
        let mut caudal_caps: Vec<TaperCapsule> = Vec::with_capacity(18);
        let c0 = pv2(pose.caudal[0]);
        let c1 = pv2(pose.caudal[1]);
        let c2 = pv2(pose.caudal[2]);
        let c3 = pv2(pose.caudal[3]);
        let c4 = pv2(pose.caudal[4]);
        let c5 = pv2(pose.caudal[5]);
        let cu_c = c0.lerp(c2, 0.50).lerp(c1, 0.72);
        let cl_c = c0.lerp(c4, 0.50).lerp(c3, 0.72);
        push_smooth_curve_caps(&mut caudal_caps, c0, cu_c, c2, pose.caudal_radii[0] * s, pose.caudal_radii[1] * s, pose.caudal_radii[2] * s, 5);
        push_smooth_curve_caps(&mut caudal_caps, c0, cl_c, c4, pose.caudal_radii[0] * s, pose.caudal_radii[3] * s, pose.caudal_radii[4] * s, 5);
        caudal_caps.push(TaperCapsule { ax: c0.x, ay: c0.y, ra: pose.caudal_radii[0] * s, bx: c5.x, by: c5.y, rb: pose.caudal_radii[5] * s });
        caudal_caps.push(TaperCapsule { ax: c5.x, ay: c5.y, ra: pose.caudal_radii[5] * s, bx: cu_c.x, by: cu_c.y, rb: pose.caudal_radii[1] * 0.88 * s });
        caudal_caps.push(TaperCapsule { ax: c5.x, ay: c5.y, ra: pose.caudal_radii[5] * s, bx: cl_c.x, by: cl_c.y, rb: pose.caudal_radii[3] * 0.88 * s });

        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for c in torso_caps.iter().chain(head_caps.iter()).chain(dorsal_caps.iter()).chain(fin_caps.iter()).chain(caudal_caps.iter()) {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }

        let border = 2.4 * s;
        let pad = border + 10.0 * s;
        let bx0 = (min_x - pad).max(0.0).floor();
        let by0 = (min_y - pad).max(0.0).floor();
        let bx1 = (max_x + pad).min(w).ceil();
        let by1 = (max_y + pad).min(h).ceil();
        let step_g = 1.5_f32;
        let gw = (((bx1 - bx0) / step_g).ceil() as usize + 2).max(4);
        let gh = (((by1 - by0) / step_g).ceil() as usize + 2).max(4);

        let k_head = if variant == SharkVariant::Hammerhead { 1.7 * s } else { 2.4 * s };
        let k_dorsal = 2.1 * s;
        let k_fin = 2.2 * s;
        let k_caudal = 1.9 * s;

        let mut field = vec![1000.0_f32; gw * gh];
        for gy in 0..gh {
            let py = by0 + gy as f32 * step_g;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step_g;
                let mut d_body = 1000.0_f32;
                for c in &torso_caps { d_body = d_body.min(c.dist(px, py)); }
                if !head_caps.is_empty() {
                    let mut d_h = 1000.0_f32;
                    for c in &head_caps { d_h = d_h.min(c.dist(px, py)); }
                    d_body = smin(d_body, d_h, k_head);
                }
                let mut d_d = 1000.0_f32;
                for c in &dorsal_caps { d_d = d_d.min(c.dist(px, py)); }
                let mut d = smin(d_body, d_d, k_dorsal);
                let mut d_f = 1000.0_f32;
                for c in &fin_caps { d_f = d_f.min(c.dist(px, py)); }
                d = smin(d, d_f, k_fin);
                let mut d_c = 1000.0_f32;
                for c in &caudal_caps { d_c = d_c.min(c.dist(px, py)); }
                field[row + gx] = smin(d, d_c, k_caudal);
            }
        }

        let (dorsal_col, dorsal_hi, belly_col, ink_col, gill_col) = match variant {
            SharkVariant::Classic => (
                Color::from_rgba8(78, 120, 156, 255),
                Color::from_rgba8(108, 154, 192, 255),
                Color::from_rgba8(246, 249, 252, 255),
                Color::from_rgba8(28, 42, 58, 255),
                Color::from_rgba8(42, 68, 94, 220),
            ),
            SharkVariant::Hammerhead => (
                Color::from_rgba8(108, 128, 144, 255),
                Color::from_rgba8(136, 158, 174, 255),
                Color::from_rgba8(248, 250, 252, 255),
                Color::from_rgba8(32, 44, 54, 255),
                Color::from_rgba8(54, 72, 86, 220),
            ),
            SharkVariant::WhaleShark => (
                Color::from_rgba8(44, 66, 90, 255),
                Color::from_rgba8(64, 92, 122, 255),
                Color::from_rgba8(245, 248, 251, 255),
                Color::from_rgba8(20, 33, 48, 255),
                Color::from_rgba8(28, 48, 70, 220),
            ),
            SharkVariant::Orca => (
                Color::from_rgba8(28, 33, 42, 255),
                Color::from_rgba8(58, 70, 90, 255),
                Color::from_rgba8(250, 252, 255, 255),
                Color::from_rgba8(14, 18, 24, 255),
                Color::TRANSPARENT,
            ),
        };

        // Pass 1: Classic white die-cut sticker border
        if let Some(sp) = marching_squares_path(&field, gw, gh, bx0, by0, step_g, border) {
            let mut pt = Paint::default();
            pt.set_color(Color::from_rgba8(250, 251, 252, 255));
            pt.anti_alias = true;
            pm.fill_path(&sp, &pt, FillRule::Winding, Transform::identity(), None);
        }
        let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step_g, 0.0);
        let mut body_mask = Mask::new(pm.width(), pm.height()).unwrap();
        if let Some(ref bp) = body_path {
            let mut pt = Paint::default();
            pt.set_color(dorsal_col);
            pt.anti_alias = true;
            pm.fill_path(bp, &pt, FillRule::Winding, Transform::identity(), None);
            body_mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
        let mask_ref = Some(&body_mask);

        // Belly countershading (matches old-style clean shark belly; for Classic new head, runs cleanly along recessed jaw!)
        let mut belly_pb = PathBuilder::new();
        let mut top_pts: Vec<Vec2> = Vec::with_capacity(8);
        let mut bot_pts: Vec<Vec2> = Vec::with_capacity(8);
        for i in 0..8 {
            let r = pose.spine_radii[i];
            let frac = match variant {
                SharkVariant::Classic if new_head => if i == 0 { -0.55 } else if i == 1 { -0.18 } else { -0.12 },
                SharkVariant::Orca if new_head => if i == 0 { -0.28 } else if i == 1 { -0.25 } else { -0.35 },
                _ => -0.24,
            };
            let p_top = proj(pose.spine[i].add(up.scale(r * frac)));
            let p_bot = proj(pose.spine[i].add(up.scale(-r * 1.55)));
            top_pts.push(Vec2::new(p_top.x, p_top.y));
            bot_pts.push(Vec2::new(p_bot.x, p_bot.y));
        }
        belly_pb.move_to(top_pts[0].x, top_pts[0].y);
        for pt in &top_pts[1..] { belly_pb.line_to(pt.x, pt.y); }
        for pt in bot_pts.iter().rev() { belly_pb.line_to(pt.x, pt.y); }
        belly_pb.close();
        if let Some(bf) = belly_pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(belly_col);
            pt.anti_alias = true;
            pm.fill_path(&bf, &pt, FillRule::Winding, Transform::identity(), mask_ref);
        }

        // Subtle dorsal highlight
        let mut hi_pb = PathBuilder::new();
        for i in 0..7 {
            let p = proj(pose.spine[i].add(up.scale(pose.spine_radii[i] * 0.56)));
            if i == 0 { hi_pb.move_to(p.x, p.y); } else { hi_pb.line_to(p.x, p.y); }
        }
        if let Some(hp) = hi_pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(dorsal_hi);
            pt.anti_alias = true;
            let st = Stroke { width: 2.8 * s, line_cap: LineCap::Round, ..Stroke::default() };
            pm.stroke_path(&hp, &pt, &st, Transform::identity(), mask_ref);
        }

        let view_d = Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos());
        let vis_sign = if right.dot(view_d) >= 0.0 { 1.0_f32 } else { -1.0 };

        // Variant markings (Orca white eye-patch behind & above eye + flank blaze + saddle; Whale Shark spots)
        if variant == SharkVariant::Orca {
            // Iconic Orca crisp white oval eye-patch positioned cleanly BEHIND & ABOVE the eye!
            let patch_c = proj(pose.spine[1].lerp(pose.spine[2], 0.44).add(up.scale(3.6)).add(right.scale(vis_sign * 9.8)));
            fill_ellipse_rot(&mut pm, patch_c.x, patch_c.y, 5.4 * s, 2.35 * s, -0.14, belly_col, mask_ref);
            // Rear flank white blaze sweeping up
            let flank_c = proj(pose.spine[4].lerp(pose.spine[5], 0.35).add(up.scale(-1.2)).add(right.scale(vis_sign * 7.2)));
            fill_ellipse_rot(&mut pm, flank_c.x, flank_c.y, 6.8 * s, 2.55 * s, -0.34, belly_col, mask_ref);
            // Soft silver-grey saddle behind dorsal fin
            let sad_c = proj(pose.spine[4].add(up.scale(7.2)));
            fill_ellipse_rot(&mut pm, sad_c.x, sad_c.y, 6.0 * s, 2.5 * s, -0.22, Color::from_rgba8(146, 158, 174, 210), mask_ref);
        } else if variant == SharkVariant::WhaleShark {
            for i in 1..6 {
                for j in -1..=1 {
                    let sp = proj(pose.spine[i].add(up.scale(pose.spine_radii[i] * 0.56)).add(right.scale(j as f32 * 4.4)));
                    fill_ellipse_rot(&mut pm, sp.x, sp.y, 1.45 * s, 1.25 * s, 0.0, Color::from_rgba8(232, 240, 248, 235), mask_ref);
                }
            }
        }

        // Gills
        if variant != SharkVariant::Orca {
            let g_cnt = if variant == SharkVariant::Classic && new_head { 4 } else { 3 };
            for gi in 0..g_cnt {
                let frac = gi as f32 / (g_cnt - 1).max(1) as f32;
                let base = pose.spine[1].lerp(pose.spine[2], 0.48 + frac * 0.44);
                let rg = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.48 + frac * 0.44);
                let pt_t = proj(base.add(up.scale(rg * 0.28)).add(right.scale(vis_sign * rg * 0.88)));
                let pt_m = proj(base.add(fwd.scale(-1.0)).add(right.scale(vis_sign * rg * 0.92)));
                let pt_b = proj(base.add(up.scale(-rg * 0.24)).add(right.scale(vis_sign * rg * 0.86)));
                stroke_quad_masked(&mut pm, (pt_t.x, pt_t.y), (pt_m.x, pt_m.y), (pt_b.x, pt_b.y), 1.05 * s, gill_col, mask_ref);
            }
        }

        // Cute old-style NyanTouch sticker eyes (anatomically placed on the NEW Blue Shark & Orca heads!)
        let (eye_3d, er_x, er_y) = match variant {
            SharkVariant::Classic if new_head => (
                // High on upper-mid blue cheek, cleanly behind the overhanging snout & above recessed jaw (Image #4!)
                pose.spine[1].lerp(pose.spine[0], 0.36).add(up.scale(2.8)).add(right.scale(vis_sign * 5.6)),
                2.75 * s,
                3.10 * s,
            ),
            SharkVariant::Orca if new_head => (
                // Tucked right below the rounded black melon dome, cleanly in front of the white eye patch!
                pose.spine[1].lerp(pose.spine[0], 0.44).add(up.scale(0.8)).add(right.scale(vis_sign * 7.8)),
                2.80 * s,
                3.15 * s,
            ),
            SharkVariant::Hammerhead => (
                pose.spine[0].add(right.scale(vis_sign * 13.5)).add(up.scale(0.8)),
                2.55 * s,
                2.95 * s,
            ),
            _ => (
                pose.spine[1].lerp(pose.spine[0], 0.48).add(up.scale(1.6)).add(right.scale(vis_sign * 7.2)),
                2.75 * s,
                3.05 * s,
            ),
        };
        let ep = proj(eye_3d);
        if variant == SharkVariant::Orca {
            fill_ellipse_rot(&mut pm, ep.x, ep.y, er_x + 0.6 * s, er_y + 0.6 * s, 0.0, Color::from_rgba8(74, 86, 106, 215), mask_ref);
        }
        fill_ellipse_rot(&mut pm, ep.x, ep.y, er_x, er_y, 0.0, Color::from_rgba8(18, 26, 38, 255), mask_ref);
        fill_ellipse_rot(&mut pm, ep.x - er_x * 0.28, ep.y - er_y * 0.28, 1.12 * s, 1.12 * s, 0.0, Color::WHITE, mask_ref);
        fill_ellipse_rot(&mut pm, ep.x + er_x * 0.24, ep.y + er_y * 0.26, 0.55 * s, 0.55 * s, 0.0, Color::from_rgba8(255, 255, 255, 210), mask_ref);

        // Clean underslung shark smile on Classic new head & gentle Orca mouth line!
        if variant == SharkVariant::Classic && new_head {
            let mf = proj(pose.spine[1].lerp(pose.spine[0], 0.34).add(up.scale(-3.2)).add(right.scale(vis_sign * 4.5)));
            let mb = proj(pose.spine[1].lerp(pose.spine[2], 0.24).add(up.scale(-5.0)).add(right.scale(vis_sign * 7.2)));
            let mc = Vec2::new(lerp(mf.x, mb.x, 0.50), lerp(mf.y, mb.y, 0.44) - 0.8 * s);
            stroke_quad_masked(&mut pm, (mf.x, mf.y), (mc.x, mc.y), (mb.x, mb.y), 1.25 * s, ink_col, mask_ref);
        } else if variant == SharkVariant::Orca && new_head {
            let mf = proj(pose.spine[0].add(fwd.scale(1.2)).add(up.scale(-2.6)).add(right.scale(vis_sign * 4.2)));
            let mb = proj(pose.spine[1].add(up.scale(-3.4)).add(right.scale(vis_sign * 8.6)));
            let mc = Vec2::new(lerp(mf.x, mb.x, 0.52), lerp(mf.y, mb.y, 0.52) + 1.0 * s);
            stroke_quad_masked(&mut pm, (mf.x, mf.y), (mc.x, mc.y), (mb.x, mb.y), 1.20 * s, Color::from_rgba8(78, 90, 108, 220), mask_ref);
        }

        // Pass 6: Crisp solid dark outer ink contour (classic old-style sticker pop!)
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(ink_col);
            ink.anti_alias = true;
            let st = Stroke { width: 1.55 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            pm.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }

        pm
    };

    // Compose DEMO 1 Sheet: Smooth Multi-Capsule Old-Style Sharks + New Blue Shark & Orca Heads!
    let sw = 340u32;
    let sh_h = 232u32;
    let s1_w = sw * 2 + 24;
    let s1_h = 68 + sh_h * 4 + 16;
    let mut s1 = Pixmap::new(s1_w, s1_h).unwrap();
    s1.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut s1,
        "v0.5.5 舊版貼紙鯊魚平滑升級：細分多段小膠囊滑順鰭片 ＋ 全新經典藍鯊／殺人鯨頭部模型",
        0, 14, s1_w as i32, 28, 16, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s1,
        "已捨棄貝茲尖鰭、100% 保留原有軟萌貼紙風格；以 5 段細小 TaperCapsule 撫平背鰭與尾鰭折角（左：側面 · 右：3/4）",
        0, 42, s1_w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    let shark_rows: [(SharkVariant, bool, &str); 4] = [
        (SharkVariant::Classic, true, "1. 經典藍鯊（全新頭部模型：平順額背＋懸突尖吻＋下縮下顎，配滑順多段小膠囊背鰭與不對稱鯊魚尾）"),
        (SharkVariant::Orca, true, "2. 殺人鯨（全新頭部模型：圓潤飽滿黑額隆 Melon＋鈍圓白下巴，去除海豚尖嘴＋眼後經典白眼斑）"),
        (SharkVariant::Hammerhead, false, "3. 雙髻鯊（保留原本造型，背鰭與超長上尾葉升級 5 段細小膠囊撫平折角）"),
        (SharkVariant::WhaleShark, false, "4. 鯨鯊（保留方正寬吻造型，背鰭與尾鰭升級 5 段細小膠囊更流暢）"),
    ];
    for (r_idx, &(var, nh, title)) in shark_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * sh_h;
        let mut p = Paint::default();
        p.set_color(if r_idx < 2 { Color::WHITE } else { Color::from_rgba8(236, 241, 248, 255) });
        s1.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s1_w - 24) as f32, (sh_h - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s1, title, 22, ry as i32 + 10, (s1_w - 44) as i32, 20, 12, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
        for (ci, yaw) in [0.08_f32, 0.56_f32].iter().enumerate() {
            let tile = render_smooth_old_shark(var, *yaw, nh);
            s1.draw_pixmap(12 + ci as i32 * sw as i32, ry as i32 + 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    s1.save_png(out_dir().join("v055_smooth_capsule_sharks_and_new_heads.png")).unwrap();

    // =========================================================================
    // DEMO 2: ORGANIC RANDOM-PATTERN MAINE COONS + SLEEK BLACK DEFAULT EYES!
    // =========================================================================
    #[inline]
    fn hash3_o(x: i32, y: i32, z: i32) -> f32 {
        let mut h = (x.wrapping_mul(374761393))
            .wrapping_add(y.wrapping_mul(668265263))
            .wrapping_add(z.wrapping_mul(2147483647));
        h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        ((h ^ (h >> 16)) as u32 & 0x00FF_FFFF) as f32 / 16777215.0
    }
    #[inline]
    fn vnoise3_o(p: Vec3) -> f32 {
        let ix = p.x.floor() as i32;
        let iy = p.y.floor() as i32;
        let iz = p.z.floor() as i32;
        let fx = p.x - ix as f32;
        let fy = p.y - iy as f32;
        let fz = p.z - iz as f32;
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uy = fy * fy * (3.0 - 2.0 * fy);
        let uz = fz * fz * (3.0 - 2.0 * fz);
        lerp(
            lerp(
                lerp(hash3_o(ix, iy, iz), hash3_o(ix + 1, iy, iz), ux),
                lerp(hash3_o(ix, iy + 1, iz), hash3_o(ix + 1, iy + 1, iz), ux),
                uy,
            ),
            lerp(
                lerp(hash3_o(ix, iy, iz + 1), hash3_o(ix + 1, iy, iz + 1), ux),
                lerp(hash3_o(ix, iy + 1, iz + 1), hash3_o(ix + 1, iy + 1, iz + 1), ux),
                uy,
            ),
            uz,
        )
    }
    #[inline]
    fn fbm3_o(p: Vec3) -> f32 {
        0.54 * vnoise3_o(p)
            + 0.30 * vnoise3_o(p.scale(2.07).add(Vec3::new(13.7, 7.1, 4.3)))
            + 0.16 * vnoise3_o(p.scale(4.19).add(Vec3::new(29.3, 19.8, 11.7)))
    }
    #[inline]
    fn mix3_o(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
        let t = t.clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum OPart { Head, Ear(u8), Torso, Leg(u8), Tail }
    #[derive(Clone, Copy)]
    struct OSeg { a: Vec3, b: Vec3, ra: f32, rb: f32, pa: Vec2, pb: Vec2, u0: f32, u1: f32, part: OPart, up: Vec3, right: Vec3 }

    /// Evaluates organic, non-periodic, domain-warped asymmetric Maine Coon coats!
    fn eval_organic_mc(is_rock: bool, part: OPart, u: f32, phi: f32, h_dir: Vec3, normal: Vec3) -> [f32; 3] {
        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        let key_dir = Vec3::new(-0.30, 0.78, 0.55).normalized();
        let ndl = normal.dot(key_dir).clamp(-1.0, 1.0);
        let shade = 0.87 + 0.18 * (ndl * 0.5 + 0.5);
        let rim = (1.0 - normal.dot(Vec3::new(0.0, sin_e, cos_e)).clamp(0.0, 1.0)).powf(2.4);

        // True 3D surface position in body-local marble space (signed phi -> asymmetric left vs right!)
        let sx = u * 3.8;
        let sy = phi.sin() * 2.1 + 0.37; // asymmetric offset so L/R flanks are genuinely unique!
        let sz = phi.cos() * 2.1 - 0.21;
        // Two-stage domain warping produces organic marbled blotches & broken natural fur swirls (ZERO zebra regularity!)
        let w1 = Vec3::new(
            fbm3_o(Vec3::new(sx, sy, sz)) - 0.5,
            fbm3_o(Vec3::new(sx + 5.2, sy + 1.3, sz + 8.7)) - 0.5,
            fbm3_o(Vec3::new(sx + 9.4, sy + 6.8, sz + 2.1)) - 0.5,
        );
        let marble_p = Vec3::new(sx, sy, sz).add(w1.scale(1.65));
        let marble_val = fbm3_o(marble_p.scale(1.35));
        let blotch_val = fbm3_o(marble_p.scale(0.85).add(Vec3::new(17.1, 3.4, 9.2)));

        // Silky anisotropic fur-flow texture along growth direction
        let (s_along, s_across) = match part {
            OPart::Head => (h_dir.y * 1.1 + h_dir.x * 0.7, h_dir.z * 14.5 + h_dir.y * 3.5),
            OPart::Ear(_) => (u * 1.2, phi * 9.0),
            OPart::Torso => (u * 1.25, phi * 12.0),
            OPart::Leg(_) => (u * 1.35, phi * 10.5),
            OPart::Tail => (u * 1.05, phi * 11.5),
        };
        let flow = fbm3_o(Vec3::new(s_along * 1.5, s_across * 0.35, 1.7));
        let streak = 0.5 + 0.5 * ((s_across + (flow - 0.5) * 4.4) * 1.4).sin();
        let ridge = (1.0 - (s_across * 1.1 + (flow - 0.5) * 3.8 + s_along * 0.4).sin().abs()).powf(5.5)
            * smoothstep(0.40, 0.80, vnoise3_o(Vec3::new(s_along * 0.85, s_across * 0.25, 19.7)));
        let flow_warp = (flow - 0.5) * 0.34;
        let strand_mod = (streak - 0.5) * 0.22;

        let base = if is_rock {
            let snow = [246.0, 247.0, 249.0];
            let platinum = [214.0, 218.0, 223.0];
            let ash_silver = [164.0, 170.0, 178.0];
            let charcoal = [52.0, 56.0, 63.0];
            let jet = [30.0, 33.0, 39.0];

            match part {
                OPart::Head => {
                    let hw = (fbm3_o(h_dir.scale(4.2).add(Vec3::new(3.1, 1.7, 5.4))) - 0.5) * 0.22;
                    let mut c = mix3_o(platinum, ash_silver, smoothstep(-0.25, 0.65, h_dir.y + hw));
                    let z_abs = h_dir.z.abs();
                    let muzzle = smoothstep(0.34, 0.74, h_dir.x) * smoothstep(0.16, -0.35, h_dir.y) * smoothstep(0.62, 0.22, z_abs);
                    let spectacles = smoothstep(0.38, 0.74, h_dir.x) * smoothstep(0.44, 0.16, (z_abs - 0.44).abs()) * smoothstep(0.28, 0.02, (h_dir.y - 0.06).abs());
                    c = mix3_o(c, snow, muzzle.max(spectacles * 0.72) * 0.94);
                    // Organic broken forehead M + asymmetrical silver-tabby crown wisps
                    let m_zone = smoothstep(0.16, 0.58, h_dir.y) * smoothstep(0.10, 0.62, h_dir.x);
                    let m_c = smoothstep(0.10, 0.025, (h_dir.z + hw * 0.18).abs());
                    let m_s = smoothstep(0.10, 0.025, (z_abs - 0.27 - (h_dir.y - 0.24) * 0.18 + hw * 0.22).abs());
                    let crown_var = smoothstep(0.40, 0.72, fbm3_o(h_dir.scale(6.0).add(Vec3::new(8.0, 2.0, 1.0))));
                    c = mix3_o(c, charcoal, (m_zone * m_c.max(m_s)).max(smoothstep(0.45, 0.85, h_dir.y) * crown_var * 0.65) * 0.90);
                    // Broken organic cheek streaks
                    let cheek = smoothstep(0.28, 0.72, z_abs) * smoothstep(0.20, -0.16, h_dir.y) * smoothstep(-0.18, 0.44, h_dir.x);
                    let c_noise = smoothstep(0.48, 0.76, fbm3_o(Vec3::new(h_dir.x * 5.0, h_dir.y * 12.0 + hw * 4.0, h_dir.z * 3.5)));
                    c = mix3_o(c, charcoal, cheek * c_noise * 0.82);
                    let ruff = smoothstep(0.36, 0.78, z_abs) * smoothstep(-0.18, -0.58, h_dir.y + flow_warp * 0.2);
                    c = mix3_o(c, snow, ruff * 0.88);
                    c
                }
                OPart::Ear(_) => {
                    let inner_white = smoothstep(0.4, -0.6, phi.cos());
                    let mut c = mix3_o(ash_silver, snow, inner_white * 0.90);
                    c = mix3_o(c, jet, smoothstep(0.62, 0.94, u + flow_warp * 0.16) * 0.92);
                    c
                }
                OPart::Torso => {
                    // ORGANIC ASYMMETRIC CLASSIC SILVER TABBY MARBLING (ZERO uniform stripes!)
                    let mut c = mix3_o(platinum, ash_silver, smoothstep(1.65, 0.10, phi.abs() + flow_warp * 0.6));
                    // Organic wandering charcoal dorsal spine
                    let dorsal = smoothstep(0.36, 0.08, (phi + w1.y * 0.35).abs()) * smoothstep(0.25, 0.65, marble_val + 0.15);
                    // Domain-warped marbled tabby swirls & broken clouds (genuinely random across flanks!)
                    let swirl_band = ((marble_val * 2.4 + blotch_val * 1.1) * PI).sin().abs();
                    let marbled = smoothstep(0.62, 0.88, swirl_band) * smoothstep(0.38, 0.68, blotch_val);
                    let broken_cloud = smoothstep(0.58, 0.76, marble_val) * smoothstep(0.42, 0.72, blotch_val);
                    let flank_mask = smoothstep(1.88, 0.92, phi.abs() + w1.z * 0.32);
                    let tab_a = dorsal.max(marbled.max(broken_cloud) * flank_mask * 0.92);
                    c = mix3_o(c, charcoal, tab_a * 0.90);
                    c = mix3_o(c, snow, ridge * 0.48);
                    // Cloud-like SNOW-WHITE chest mane & belly with organic feathered border
                    let chest_mane = smoothstep(0.44, 0.86, u + flow_warp * 0.34 + w1.x * 0.14)
                        * smoothstep(0.95, 1.78, phi.abs() + flow_warp * 0.28);
                    let belly_white = smoothstep(1.65, 2.28, phi.abs() + w1.y * 0.28);
                    c = mix3_o(c, snow, chest_mane.max(belly_white) * 0.96);
                    c
                }
                OPart::Leg(leg_id) => {
                    // Irregular broken charcoal tabby flecks/bracelets (different per leg!) -> fluffy snow-white mittens
                    let seed = leg_id as f32 * 4.7;
                    let lw = fbm3_o(Vec3::new(u * 6.5 + seed, phi.sin() * 2.2, phi.cos() * 2.2));
                    let mut c = mix3_o(platinum, ash_silver, smoothstep(0.82, 0.22, u));
                    let broken_bar = smoothstep(0.52, 0.76, lw + (u * 9.0 + lw * 3.5).sin() * 0.18) * smoothstep(0.80, 0.38, u);
                    c = mix3_o(c, charcoal, broken_bar * 0.90);
                    c = mix3_o(c, snow, smoothstep(0.68, 0.90, u + (lw - 0.5) * 0.16) * 0.94);
                    c
                }
                OPart::Tail => {
                    // Real Rock red-sofa tail: mottled silver-charcoal dorsal plume + pure SNOW-WHITE fluffy underside!
                    let tw = fbm3_o(Vec3::new(u * 5.2 + 3.0, phi.sin() * 2.0, phi.cos() * 2.0));
                    let ventral_white = smoothstep(0.10, 1.40, phi.abs() + (tw - 0.5) * 0.55);
                    let dorsal_mottle = smoothstep(0.46, 0.74, tw) * (1.0 - ventral_white);
                    let mut c = mix3_o(ash_silver, charcoal, dorsal_mottle * 0.85);
                    c = mix3_o(c, snow, ventral_white * 0.96);
                    c = mix3_o(c, snow, ridge * 0.45);
                    c
                }
            }
        } else {
            // ORGANIC RANDOM WATERCOLOR AUTUMN RED MAINE COON (asymmetric watercolor pigment blooms!)
            let c_cream = [252.0, 240.0, 220.0];
            let c_peach = [240.0, 198.0, 152.0];
            let c_cinnamon = [214.0, 134.0, 74.0];
            let c_terracotta = [188.0, 82.0, 46.0];
            let c_espresso = [74.0, 46.0, 34.0];
            let c_charcoal = [42.0, 28.0, 24.0];

            match part {
                OPart::Head => {
                    let hw = (fbm3_o(h_dir.scale(4.0).add(Vec3::new(2.1, 4.3, 1.9))) - 0.5) * 0.25;
                    let mut c = mix3_o(c_peach, c_cinnamon, smoothstep(-0.2, 0.65, h_dir.y + hw));
                    let cheek_blush = smoothstep(0.18, 0.68, h_dir.z.abs()) * smoothstep(-0.35, 0.14, h_dir.y + hw)
                        * smoothstep(0.55, 0.05, h_dir.y) * smoothstep(-0.15, 0.45, h_dir.x);
                    c = mix3_o(c, c_terracotta, cheek_blush * 0.84);
                    let under_cheek = smoothstep(0.32, 0.78, h_dir.z.abs()) * smoothstep(-0.08, -0.52, h_dir.y + hw);
                    c = mix3_o(c, c_espresso, under_cheek * 0.78);
                    let muzzle = smoothstep(0.35, 0.76, h_dir.x) * smoothstep(0.14, -0.34, h_dir.y - hw * 0.5) * smoothstep(0.62, 0.22, h_dir.z.abs());
                    c = mix3_o(c, c_cream, muzzle * 0.96);
                    let crown_var = smoothstep(0.46, 0.76, fbm3_o(h_dir.scale(5.8).add(Vec3::new(1.0, 7.0, 3.0))));
                    c = mix3_o(c, c_terracotta, smoothstep(0.24, 0.72, h_dir.y) * crown_var * 0.72);
                    c
                }
                OPart::Ear(_) => {
                    let inner_peach = mix3_o(c_cream, c_terracotta, 0.40 + u * 0.35);
                    mix3_o(inner_peach, c_charcoal, smoothstep(0.58, 0.94, u + flow_warp * 0.18) * 0.88)
                }
                OPart::Torso => {
                    // Organic asymmetric watercolor washes + irregular dark-espresso shoulder/flank plumes (ZERO repeating bars!)
                    let mut c = mix3_o(c_cinnamon, c_terracotta, smoothstep(0.32, 0.72, marble_val) * smoothstep(1.5, 0.15, phi.abs()));
                    let organic_plume = smoothstep(0.52, 0.78, blotch_val) * smoothstep(0.38, 0.72, marble_val + 0.12)
                        * smoothstep(2.15, 0.70, phi.abs() + w1.y * 0.35);
                    let shld_bias = smoothstep(0.36, 0.72, u + w1.x * 0.22) * smoothstep(0.95, 0.62, u) * smoothstep(0.55, 1.35, phi.abs());
                    let dark_a = organic_plume.max(shld_bias * smoothstep(0.36, 0.66, marble_val) * 0.95);
                    c = mix3_o(c, mix3_o(c_espresso, c_charcoal, streak), smoothstep(0.22, 0.76, dark_a + strand_mod * 0.35));
                    // Organic feathered cream chest mane waterfall
                    let mane = smoothstep(0.44, 0.86, u + flow_warp * 0.32 + w1.x * 0.16)
                        * smoothstep(1.02, 1.92, phi.abs() + w1.y * 0.28);
                    c = mix3_o(c, c_cream, smoothstep(0.24, 0.82, mane + strand_mod * 0.30));
                    c = mix3_o(c, c_cream, ridge * (0.28 + 0.72 * dark_a) * 0.62);
                    c
                }
                OPart::Leg(leg_id) => {
                    let seed = leg_id as f32 * 5.3;
                    let lw = fbm3_o(Vec3::new(u * 4.8 + seed, phi.sin() * 2.0, phi.cos() * 2.0));
                    let upper_plume = smoothstep(0.58, 0.12, u + (lw - 0.5) * 0.32) * if leg_id < 2 { 0.92 } else { 0.68 };
                    let mut c = mix3_o(c_cinnamon, c_peach, smoothstep(0.45, 0.85, u));
                    c = mix3_o(c, mix3_o(c_espresso, c_charcoal, 0.35), upper_plume);
                    c = mix3_o(c, c_cream, smoothstep(0.76, 0.95, u) * 0.92);
                    c = mix3_o(c, c_cream, ridge * upper_plume * 0.55);
                    c
                }
                OPart::Tail => {
                    let tw = fbm3_o(Vec3::new(u * 4.2 + 6.0, phi.sin() * 2.0, phi.cos() * 2.0));
                    let mut c = mix3_o(c_terracotta, c_cinnamon, smoothstep(0.0, 0.42, u + (tw - 0.5) * 0.25));
                    let dark_sweep = smoothstep(0.22, 0.82, u + (tw - 0.5) * 0.42 + phi.cos() * 0.16);
                    c = mix3_o(c, mix3_o(c_espresso, c_charcoal, 0.55), dark_sweep * 0.94);
                    c = mix3_o(c, c_cream, ridge * (0.30 + 0.62 * dark_sweep) * 0.62);
                    c
                }
            }
        };

        let lum = strand_mod * 24.0;
        [
            ((base[0] + lum) * shade + rim * 16.0).clamp(0.0, 255.0),
            ((base[1] + lum * 0.95) * shade + rim * 15.0).clamp(0.0, 255.0),
            ((base[2] + lum * 0.90) * shade + rim * 14.0).clamp(0.0, 255.0),
        ]
    }

    let render_organic_mc_tile = |pose: &CatRigPose, is_rock: bool, filled_eye: bool, scale: f32| -> Pixmap {
        let mut pm = Pixmap::new(320, 320).unwrap();
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        let s = scale * 1.15;
        let origin = Vec2::new(w * 0.5, h * 0.64);
        let proj = |p: Vec3| project(p, origin, s);

        {
            let mut scaps: Vec<TaperCapsule> = Vec::with_capacity(8);
            for i in 0..pose.spine.len() - 1 {
                let (ax, az, ha) = project_to_floor(pose.spine[i]);
                let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
                scaps.push(TaperCapsule { ax, ay: az, ra: pose.spine_radii[i] * 0.90 / (1.0 + ha * 0.015), bx, by: bz, rb: pose.spine_radii[i + 1] * 0.90 / (1.0 + hb * 0.015) });
            }
            draw_dynamic_planar_shadow(&mut pm, &scaps, &[], origin, pose.shadow_scale, s);
        }

        let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
        let head_p = proj(pose.head);
        let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
        let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
        let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();
        let make_frame = |a: Vec3, b: Vec3| -> (Vec3, Vec3) {
            let fwd = b.sub(a).normalized();
            let mut up = Vec3::new(0.0, 1.0, 0.0).sub(fwd.scale(fwd.y));
            if up.len() < 1e-4 { up = Vec3::new(0.0, 0.0, 1.0).sub(fwd.scale(fwd.z)); }
            let up = up.normalized();
            let right = Vec3::new(fwd.y * up.z - fwd.z * up.y, fwd.z * up.x - fwd.x * up.z, fwd.x * up.y - fwd.y * up.x).normalized();
            (up, right)
        };

        let mut sdf_caps: Vec<TaperCapsule> = Vec::with_capacity(40);
        let mut segs: Vec<OSeg> = Vec::with_capacity(40);
        let fluff = [1.08_f32, 1.08, 1.12, 1.26, 1.24];
        for i in 0..pose.spine.len() - 1 {
            let ra = pose.spine_radii[i] * fluff[i];
            let rb = pose.spine_radii[i + 1] * fluff[i + 1];
            sdf_caps.push(TaperCapsule { ax: spine_p[i].x, ay: spine_p[i].y, ra: ra * s, bx: spine_p[i + 1].x, by: spine_p[i + 1].y, rb: rb * s });
            let (up, right) = make_frame(pose.spine[i], pose.spine[i + 1]);
            segs.push(OSeg { a: pose.spine[i], b: pose.spine[i + 1], ra, rb, pa: Vec2::new(spine_p[i].x, spine_p[i].y), pb: Vec2::new(spine_p[i + 1].x, spine_p[i + 1].y), u0: i as f32 / 4.0, u1: (i + 1) as f32 / 4.0, part: OPart::Torso, up, right });
        }
        let hrx = pose.head_rx * 1.14;
        let hry = pose.head_ry * 1.05;
        let head_ell = EllipsePrim { cx: head_p.x, cy: head_p.y, rx: hrx * s, ry: hry * s };
        for (ei, (ear3, earp)) in [(&pose.ear_l, &ear_l_p), (&pose.ear_r, &ear_r_p)].iter().enumerate() {
            for i in 0..ear3.len() - 1 {
                let mut b3 = ear3[i + 1];
                let mut rb = pose.ear_radii[i + 1];
                if i + 1 == ear3.len() - 1 { b3 = b3.add(b3.sub(ear3[i]).normalized().scale(4.0)); rb *= 0.68; }
                let pb = proj(b3);
                sdf_caps.push(TaperCapsule { ax: earp[i].x, ay: earp[i].y, ra: pose.ear_radii[i] * s, bx: pb.x, by: pb.y, rb: rb * s });
                let (up, right) = make_frame(ear3[i], b3);
                segs.push(OSeg { a: ear3[i], b: b3, ra: pose.ear_radii[i], rb, pa: Vec2::new(earp[i].x, earp[i].y), pb: Vec2::new(pb.x, pb.y), u0: i as f32 / 3.0, u1: (i + 1) as f32 / 3.0, part: OPart::Ear(ei as u8), up, right });
            }
        }
        for (li, leg) in pose.legs.iter().enumerate() {
            let r = leg.radius * 1.18;
            let pts: Vec<(Vec3, f32, f32)> = if let Some(hk) = leg.hock {
                vec![(leg.shoulder, r * 1.24, 0.0), (leg.knee, r * 1.04, 0.35), (hk, r * 0.80, 0.65), (leg.paw, r * 0.90, 0.86), (leg.paw_tip, r * 0.88, 1.0)]
            } else {
                vec![(leg.shoulder, r * 1.08, 0.0), (leg.knee, r * 0.94, 0.42), (leg.paw, r * 0.90, 0.82), (leg.paw_tip, r * 0.88, 1.0)]
            };
            for k in 0..pts.len() - 1 {
                let pa = proj(pts[k].0);
                let pb = proj(pts[k + 1].0);
                sdf_caps.push(TaperCapsule { ax: pa.x, ay: pa.y, ra: pts[k].1 * s, bx: pb.x, by: pb.y, rb: pts[k + 1].1 * s });
                let (up, right) = make_frame(pts[k].0, pts[k + 1].0);
                segs.push(OSeg { a: pts[k].0, b: pts[k + 1].0, ra: pts[k].1, rb: pts[k + 1].1, pa: Vec2::new(pa.x, pa.y), pb: Vec2::new(pb.x, pb.y), u0: pts[k].2, u1: pts[k + 1].2, part: OPart::Leg(li as u8), up, right });
            }
        }
        let tail_n = (pose.tail.len() - 1) as f32;
        for i in 0..pose.tail.len() - 1 {
            let f0 = i as f32 / tail_n;
            let f1 = (i + 1) as f32 / tail_n;
            let ra = 5.6 + (f0 * PI).sin() * 3.4 - f0 * 1.1;
            let rb = 5.6 + (f1 * PI).sin() * 3.4 - f1 * 1.1;
            sdf_caps.push(TaperCapsule { ax: tail_p[i].x, ay: tail_p[i].y, ra: ra * s, bx: tail_p[i + 1].x, by: tail_p[i + 1].y, rb: rb * s });
            let (up, right) = make_frame(pose.tail[i], pose.tail[i + 1]);
            segs.push(OSeg { a: pose.tail[i], b: pose.tail[i + 1], ra, rb, pa: Vec2::new(tail_p[i].x, tail_p[i].y), pb: Vec2::new(tail_p[i + 1].x, tail_p[i + 1].y), u0: f0, u1: f1, part: OPart::Tail, up, right });
        }

        let mut min_x = head_ell.cx - head_ell.rx;
        let mut max_x = head_ell.cx + head_ell.rx;
        let mut min_y = head_ell.cy - head_ell.ry;
        let mut max_y = head_ell.cy + head_ell.ry;
        for c in &sdf_caps {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }
        let border = 1.45 * s;
        let pad = border + 10.0 * s;
        let bx0 = (min_x - pad).max(0.0).floor();
        let by0 = (min_y - pad).max(0.0).floor();
        let bx1 = (max_x + pad).min(w).ceil();
        let by1 = (max_y + pad).min(h).ceil();
        let step_g = 2.0_f32;
        let gw = (((bx1 - bx0) / step_g).ceil() as usize + 2).max(4);
        let gh = (((by1 - by0) / step_g).ceil() as usize + 2).max(4);
        let mut field = vec![1000.0_f32; gw * gh];
        for gy in 0..gh {
            let py = by0 + gy as f32 * step_g;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step_g;
                let mut d = head_ell.dist(px, py);
                for (ci, c) in sdf_caps.iter().enumerate() {
                    let k = if ci < 4 { 3.2 * s } else if ci < 10 { 2.0 * s } else { 2.6 * s };
                    d = smin(d, c.dist(px, py), k);
                }
                if d.abs() < 5.5 * s {
                    d += (vnoise3_o(Vec3::new(px * 0.14 / s, py * 0.14 / s, 4.2)) - 0.5) * 1.4 * s;
                }
                field[row + gx] = d;
            }
        }
        if let Some(sp) = marching_squares_path(&field, gw, gh, bx0, by0, step_g, border) {
            let mut pt = Paint::default(); pt.set_color(Color::WHITE); pt.anti_alias = true;
            pm.fill_path(&sp, &pt, FillRule::Winding, Transform::identity(), None);
        }
        let body_path: Option<Path> = marching_squares_path(&field, gw, gh, bx0, by0, step_g, 0.0);
        let mut body_mask = Mask::new(pm.width(), pm.height()).unwrap();
        if let Some(ref bp) = body_path { body_mask.fill_path(bp, FillRule::Winding, true, Transform::identity()); }

        let sin_e = ELEVATION_RAD.sin();
        let cos_e = ELEVATION_RAD.cos();
        let cam_r = Vec3::new(1.0, 0.0, 0.0);
        let cam_u = Vec3::new(0.0, cos_e, -sin_e);
        let cam_f = Vec3::new(0.0, sin_e, cos_e);
        let inv_s = 1.0 / s.max(1e-4);
        let h_to_local = |v: Vec3| v.rotate_y(-pose.head_yaw).rotate_z(-pose.head_pitch).rotate_x(-pose.head_roll);
        let hr_b = h_to_local(cam_r);
        let hu_b = h_to_local(cam_u);
        let hf_b = h_to_local(cam_f);
        let inv_hrx = 1.0 / hrx.max(1.0);
        let inv_hry = 1.0 / hry.max(1.0);
        let h_sd = Vec3::new(hf_b.x * inv_hrx, hf_b.y * inv_hry, hf_b.z * inv_hrx);
        let h_a = h_sd.dot(h_sd);
        let h_inv_a = 1.0 / h_a.max(1e-6);

        let pw = pm.width() as usize;
        let ph = pm.height() as usize;
        let x0 = (bx0 as isize).clamp(0, pw as isize) as usize;
        let y0 = (by0 as isize).clamp(0, ph as isize) as usize;
        let x1 = (bx1 as isize).clamp(0, pw as isize) as usize;
        let y1 = (by1 as isize).clamp(0, ph as isize) as usize;
        let mask_data = body_mask.data();
        let pixels = pm.data_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let row_idx = py * pw;
            let hv = -(fy - head_p.y) * inv_s;
            for px in x0..x1 {
                let idx = row_idx + px;
                let ma = mask_data[idx];
                if ma == 0 { continue; }
                let fx = px as f32 + 0.5;

                struct OHit { valid: bool, z: f32, ed: f32, part: OPart, u: f32, phi: f32, hd: Vec3, n: Vec3 }
                let mk = || OHit { valid: false, z: f32::NEG_INFINITY, ed: f32::INFINITY, part: OPart::Torso, u: 0.5, phi: 0.0, hd: Vec3::new(1.0, 0.0, 0.0), n: cam_f };
                let mut ghits = [mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk()];

                let hu = (fx - head_p.x) * inv_s;
                let h_ro = Vec3::new(hr_b.x * hu + hu_b.x * hv, hr_b.y * hu + hu_b.y * hv, hr_b.z * hu + hu_b.z * hv);
                let h_so = Vec3::new(h_ro.x * inv_hrx, h_ro.y * inv_hry, h_ro.z * inv_hrx);
                let hb = h_so.dot(h_sd);
                let hc = h_so.dot(h_so) - 1.0;
                let disc = hb * hb - h_a * hc;
                if disc >= 0.0 {
                    let t = (-hb + disc.sqrt()) * h_inv_a;
                    let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    ghits[0] = OHit { valid: true, z: head_p.depth + t + 0.6, ed: -t.max(0.0) / hrx.max(1.0), part: OPart::Head, u: 0.5, phi: 0.0, hd, n: nw };
                } else {
                    let dh = ((hu * inv_hrx).powi(2) + (hv * inv_hry).powi(2)).sqrt() - 1.0;
                    let t = -hb * h_inv_a;
                    let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                    let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                    let nw = hd.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw).normalized();
                    ghits[0].ed = dh; ghits[0].part = OPart::Head; ghits[0].hd = hd; ghits[0].n = nw;
                }

                let mut best_cd = [f32::INFINITY; 9];
                for seg in &segs {
                    let gi = match seg.part { OPart::Head => 0, OPart::Ear(ei) => 1 + (ei as usize).min(1), OPart::Torso => 3, OPart::Leg(li) => 4 + (li as usize).min(3), OPart::Tail => 8 };
                    let abx = seg.pb.x - seg.pa.x;
                    let aby = seg.pb.y - seg.pa.y;
                    let len2 = abx * abx + aby * aby;
                    let t_seg = if len2 > 1e-4 { (((fx - seg.pa.x) * abx + (fy - seg.pa.y) * aby) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    let cx = seg.pa.x + abx * t_seg;
                    let cy = seg.pa.y + aby * t_seg;
                    let r = lerp(seg.ra, seg.rb, t_seg);
                    let du = (fx - cx) * inv_s;
                    let dv = -(fy - cy) * inv_s;
                    let r_perp = (du * du + dv * dv).sqrt();
                    let norm_d = (r_perp - r) / r.max(1.0);
                    let c3 = seg.a.lerp(seg.b, t_seg);
                    if r_perp <= r {
                        let dz = (r * r - r_perp * r_perp).max(0.0).sqrt();
                        let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv)).add(cam_f.scale(dz));
                        let z = p3.dot(cam_f);
                        let prefer = !ghits[gi].valid || (gi == 8 && z > ghits[gi].z + 3.5) || (norm_d < best_cd[gi] && z > ghits[gi].z - 3.5);
                        if prefer {
                            best_cd[gi] = norm_d;
                            let n3 = p3.sub(c3).normalized();
                            ghits[gi] = OHit { valid: true, z, ed: norm_d, part: seg.part, u: lerp(seg.u0, seg.u1, t_seg), phi: n3.dot(seg.right).atan2(n3.dot(seg.up)), hd: Vec3::new(1.0, 0.0, 0.0), n: n3 };
                        }
                    } else if !ghits[gi].valid && norm_d < ghits[gi].ed {
                        let n3 = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                        ghits[gi].ed = norm_d; ghits[gi].part = seg.part; ghits[gi].u = lerp(seg.u0, seg.u1, t_seg); ghits[gi].phi = n3.dot(seg.right).atan2(n3.dot(seg.up)); ghits[gi].n = n3;
                    }
                }

                let mut max_z = f32::NEG_INFINITY;
                for gh in &ghits { if gh.valid && gh.z > max_z { max_z = gh.z; } }
                let rgb = if max_z > f32::NEG_INFINITY {
                    let mut sw_acc = 0.0_f32;
                    let mut acc = [0.0_f32; 3];
                    for gh in &ghits {
                        if !gh.valid { continue; }
                        let dz = max_z - gh.z;
                        if dz > 7.5 { continue; }
                        let w_z = (-dz * 0.65).exp();
                        let w_cov = smoothstep(0.02, -0.28, gh.ed).max(0.06);
                        let w = w_z * w_cov;
                        let c = eval_organic_mc(is_rock, gh.part, gh.u, gh.phi, gh.hd, gh.n);
                        acc[0] += c[0] * w; acc[1] += c[1] * w; acc[2] += c[2] * w;
                        sw_acc += w;
                    }
                    if sw_acc > 1e-5 { [acc[0] / sw_acc, acc[1] / sw_acc, acc[2] / sw_acc] } else { [210.0, 210.0, 210.0] }
                } else {
                    let mut bi = 3usize;
                    let mut bd = f32::INFINITY;
                    for (i, gh) in ghits.iter().enumerate() { if gh.ed < bd { bd = gh.ed; bi = i; } }
                    let gh = &ghits[bi];
                    eval_organic_mc(is_rock, gh.part, gh.u, gh.phi, gh.hd, gh.n)
                };

                let p4 = idx * 4;
                if ma == 255 {
                    pixels[p4] = rgb[0].round() as u8;
                    pixels[p4 + 1] = rgb[1].round() as u8;
                    pixels[p4 + 2] = rgb[2].round() as u8;
                    pixels[p4 + 3] = 255;
                } else {
                    let a = ma as f32 / 255.0;
                    let ia = 1.0 - a;
                    pixels[p4] = (rgb[0] * a + pixels[p4] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 1] = (rgb[1] * a + pixels[p4 + 1] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 2] = (rgb[2] * a + pixels[p4 + 2] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    pixels[p4 + 3] = (255.0 * a + pixels[p4 + 3] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        apply_surface_textures(&mut pm, &body_mask, bx0, by0, bx1, by1, spine_p[2], s, true, false);
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(if is_rock { Color::from_rgba8(64, 70, 80, 170) } else { Color::from_rgba8(108, 64, 42, 145) });
            ink.anti_alias = true;
            let st = Stroke { width: 1.15 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            pm.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }

        // Face + SLEEK BLACK DEFAULT EYES (#1E2026)!
        let view_d = Vec3::new(0.0, sin_e, cos_e);
        let project_head = |az: f32, el: f32| -> Option<(Projected, f32)> {
            let ldir = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
            let lp = Vec3::new(ldir.x * hrx, ldir.y * hry, ldir.z * hrx);
            let wp = pose.head.add(lp.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw));
            let wn = ldir.rotate_x(pose.head_roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);
            let f = wn.dot(view_d);
            if f > 0.08 { Some((proj(wp), f)) } else { None }
        };
        if let Some((np, nf)) = project_head(0.0, -0.22) {
            let nr = 1.95 * s * nf.clamp(0.45, 1.0);
            if is_rock {
                fill_circle(&mut pm, np.x, np.y, nr + 0.55 * s, Color::from_rgba8(42, 36, 38, 230));
                fill_circle(&mut pm, np.x, np.y, nr, Color::from_rgba8(186, 108, 104, 255));
            } else {
                fill_circle(&mut pm, np.x, np.y, nr, Color::from_rgba8(204, 86, 82, 255));
            }
            if nf > 0.30 {
                let m_col = Color::from_rgba8(52, 42, 40, 215);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x - 2.2 * s * nf, np.y + 3.8 * s), (np.x - 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
                stroke_quad_masked(&mut pm, (np.x, np.y + nr * 0.7), (np.x + 2.2 * s * nf, np.y + 3.8 * s), (np.x + 4.2 * s * nf, np.y + 2.6 * s), 0.9 * s, m_col, None);
            }
            for side in [-1.0_f32, 1.0] {
                if let Some((wp, wf)) = project_head(side * 0.50, -0.26) {
                    for k in 0..3 {
                        let dy = (k as f32 - 1.0) * 1.9 * s;
                        stroke_line_masked(
                            &mut pm, wp.x, wp.y + dy * 0.3,
                            wp.x + side * 12.0 * s * wf.clamp(0.45, 1.0), wp.y + dy * 1.15 - 0.5 * s,
                            0.72 * s,
                            if is_rock { Color::from_rgba8(236, 240, 244, 215) } else { Color::from_rgba8(126, 86, 66, 180) },
                            None,
                        );
                    }
                }
            }
        }
        let eye_black = Color::from_rgba8(28, 30, 36, 255);
        for side in [-1.0_f32, 1.0] {
            if let Some((ep, f)) = project_head(side * 0.50, 0.05) {
                let rx = 3.50 * s * f.clamp(0.38, 1.0);
                let ry = 4.60 * s;
                if filled_eye {
                    fill_ellipse_rot(&mut pm, ep.x, ep.y, rx, ry, 0.0, eye_black, None);
                } else {
                    stroke_ellipse_rot(&mut pm, ep.x, ep.y, rx, ry, 0.0, 1.85 * s, eye_black);
                }
            }
        }

        pm
    };

    let mw = 310u32;
    let mh = 278u32;
    let s2_w = mw * 3 + 24;
    let s2_h = 68 + mh * 3 + 16;
    let mut s2 = Pixmap::new(s2_w, s2_h).unwrap();
    s2.fill(Color::from_rgba8(248, 247, 245, 255));
    draw_text(
        &mut s2,
        "v0.5.5 緬因貓升級：自然隨機大理石毛紋（告別規律條紋）＋ 預設純黑眼框對照",
        0, 14, s2_w as i32, 28, 16, true, Align::Center, (34, 38, 48, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s2,
        "使用雙層 3D 域扭曲（Domain Warping）打造左右不對稱隨機花紋；同步比較空心黑框 vs 實心黑眼效果",
        0, 42, s2_w as i32, 20, 11, false, Align::Center, (94, 96, 108, 255), FontFamily::JhengHei,
    );

    let mc_rows: [(bool, bool, &str); 3] = [
        (true, false, "Row 1：銀虎斑 Rock（自然隨機大理石紋 ＋ 預設純黑空心眼框 #1C1E24）"),
        (false, false, "Row 2：紅棕緬因貓（自然隨機水彩毛紋 ＋ 預設純黑空心眼框 #1C1E24）"),
        (true, true, "Row 3：對照參考 — 若改為「實心純黑眼（不加反光）」在 Rock 上的效果（設定面板可隨時切換空心／實心）"),
    ];
    for (r_idx, &(is_rock, filled, title)) in mc_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * mh;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s2.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s2_w - 24) as f32, (mh - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s2, title, 22, ry as i32 + 10, (s2_w - 44) as i32, 22, 12, true, Align::Left, (44, 48, 58, 255), FontFamily::JhengHei);

        for (c_idx, &(yaw, sit, cap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = if is_rock { Coat::MaineCoon } else { Coat::MaineCoonRed };
            c.scale = SCALE_LARGE * 1.16;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let tile = render_organic_mc_tile(&pose, is_rock, filled, c.scale);
            let tx = 12 + c_idx as i32 * mw as i32;
            s2.draw_pixmap(tx - 5, ry as i32 - 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut s2, cap, tx, ry as i32 + mh as i32 - 28, mw as i32, 20, 12, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    s2.save_png(out_dir().join("v055_organic_maine_coon_black_eyes.png")).unwrap();
}

/// Live PRODUCTION visual verification showcase for v0.5.6!
/// Renders directly through the real production `render_shark()` and `render_cat_with_appearance()` engines:
/// 1. `v056_production_sharks_showcase.png`: All 4 Sharks (Side + 3/4) with 3.3–3.6:1 streamlined torso,
///    Spline-Swept Thin-Plate SDF fins, tight muscular `smin`, exaggerated heterocercal tails,
///    5-slit SDF groove AO + normal-bumped gills, and Whale Shark Poisson-Disk `(u, phi)` spots!
/// 2. `v056_production_cats_and_maine_coon_showcase.png`: Maine Coon (Rock + Autumn Red) with Square Muzzle
///    (`RoundedBox` whisker pads), Lynx Ear Tips, Lion Ruff Mane, 1.5x Plume Tail, SDF Silhouette Fur Displacement,
///    Almond Eyes + Socket Shading + Triangular Pink Nose Bridge, PLUS Bengal & Calico 3D Surface A & Orange 2D!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v056_production_showcase() {
    use crate::species::shark::{render_shark, SharkController};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);

    // --- SHEET 1: Live Production All-4-Sharks Showcase ---
    let sw = 340u32;
    let sh_h = 232u32;
    let s1_w = sw * 2 + 24;
    let s1_h = 68 + sh_h * 4 + 16;
    let mut s1 = Pixmap::new(s1_w, s1_h).unwrap();
    s1.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut s1,
        "v0.5.6 實機生產渲染驗收：4 款鯊魚（3.4:1 流線軀幹 · 樣條薄板銳利鰭 · 緊緻 smin · 鰓裂 AO 浮雕 · 鯨鯊 Poisson 斑點）",
        0, 14, s1_w as i32, 28, 13, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s1,
        "直接呼叫正式版 render_shark() 渲染（左欄：側面檢視體型比例與不對稱尾鰭 · 右欄：3/4 立體視角）",
        0, 42, s1_w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    let shark_specs: [(SharkVariant, &str); 4] = [
        (SharkVariant::Classic, "1. 經典藍鯊（3.5:1 流線魚雷＋懸突尖吻下縮顎＋誇張不對稱上尾葉＋5 道 AO 立體鰓裂）"),
        (SharkVariant::Orca, "2. 殺人鯨（圓潤飽滿黑額隆 Melon＋鈍圓白下巴＋樣條薄板高背鰭與寬胸鰭）"),
        (SharkVariant::Hammerhead, "3. 雙髻鯊（3.4:1 流線軀幹＋緊緻鰭根 smin＋樣條薄板鐮刀背鰭與超長鞭尾）"),
        (SharkVariant::WhaleShark, "4. 鯨鯊（寬扁方頭＋誇張不對稱尾鰭＋3D Poisson-Disk 隨機大小全身星斑）"),
    ];
    for (r_idx, &(var, title)) in shark_specs.iter().enumerate() {
        let ry = 68 + r_idx as u32 * sh_h;
        let mut p = Paint::default();
        p.set_color(if r_idx % 2 == 0 { Color::WHITE } else { Color::from_rgba8(236, 241, 248, 255) });
        s1.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s1_w - 24) as f32, (sh_h - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s1, title, 22, ry as i32 + 10, (s1_w - 44) as i32, 20, 12, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
        for (ci, &yaw) in [0.08_f32, 0.56_f32].iter().enumerate() {
            let mut sh = SharkController::new(start);
            sh.set_variant(var);
            sh.set_scale(SCALE_LARGE * 1.05);
            sh.pos = start;
            sh.yaw = yaw;
            sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
            for _ in 0..14 { sh.update(0.016); }
            let pose = sh.evaluate_pose();
            let mut tile = Pixmap::new(340, 240).unwrap();
            render_shark(&mut tile, &pose, sh.scale, false);
            s1.draw_pixmap(12 + ci as i32 * sw as i32, ry as i32 + 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    s1.save_png(out_dir().join("v056_production_sharks_showcase.png")).unwrap();

    // --- SHEET 2: Live Production Maine Coon (4 Traits + Fur Warp + Almond Eyes) + Bengal/Calico/Orange ---
    let cw = 300u32;
    let ch = 266u32;
    let s2_w = cw * 3 + 24;
    let s2_h = 68 + ch * 4 + 16;
    let mut s2 = Pixmap::new(s2_w, s2_h).unwrap();
    s2.fill(Color::from_rgba8(248, 247, 245, 255));
    draw_text(
        &mut s2,
        "v0.5.6 實機生產渲染驗收：緬因貓 4 大解剖特徵 × 毛流外框位移 × 杏仁眼鼻樑 ＋ 豹貓／三花 3D 曲面 A",
        0, 14, s2_w as i32, 28, 14, true, Align::Center, (34, 38, 48, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s2,
        "直接呼叫正式版 render_cat_with_appearance()（左：正面坐姿 · 中：3/4 站姿 · 右：側面）",
        0, 42, s2_w as i32, 20, 11, false, Align::Center, (94, 96, 108, 255), FontFamily::JhengHei,
    );

    let cat_rows: [(Coat, &str); 4] = [
        (Coat::MaineCoon, "1. 銀虎斑緬因貓 Rock（方吻嘴套＋猞猁雙耳簇＋獅子圍脖＋1.5x羽尾＋毛邊位移＋微斜杏仁眼＆三角粉鼻樑）"),
        (Coat::MaineCoonRed, "2. 紅棕緬因貓（同套 4 大解剖輪廓＋毛流外框位移＋自然隨機水彩毛紋＋微斜杏仁眼與內眼角高光）"),
        (Coat::Bengal, "3. 豹貓（正式版 3D 逐像素曲面著色 A：雙色空心玫瑰斑＋四肢橫紋＋黑尾尖）"),
        (Coat::Calico, "4. 三花貓（正式版 3D 逐像素曲面著色 A：倒 V 白面具＋左右不對稱耳與 3D 包覆鞍背）"),
    ];
    let app = AppearanceConfig::default();
    for (r_idx, &(coat, title)) in cat_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * ch;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s2.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s2_w - 24) as f32, (ch - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s2, title, 22, ry as i32 + 10, (s2_w - 44) as i32, 20, 11, true, Align::Left, (44, 48, 58, 255), FontFamily::JhengHei);
        for (ci, &(yaw, sit, cap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE * 1.12;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let mut tile = Pixmap::new(320, 320).unwrap();
            render_cat_with_appearance(&mut tile, &pose, coat, &app, c.scale, false);
            let tx = 12 + ci as i32 * cw as i32;
            s2.draw_pixmap(tx - 10, ry as i32 - 22, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut s2, cap, tx, ry as i32 + ch as i32 - 26, cw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    s2.save_png(out_dir().join("v056_production_cats_and_maine_coon_showcase.png")).unwrap();
}

/// Live PRODUCTION visual verification showcase for v0.5.7 structural fixes!
/// 1. `v057_sharks_structural_showcase.png`: Classic Blue Shark with slimmed bullet-like snout + 16% smaller
///    forward/upward eye alongside Orca, Hammerhead, and Whale Shark.
/// 2. `v057_maine_coon_structural_showcase.png`: Silver & Red Maine Coon with +16% elongated torso, +18% taller legs,
///    larger ears, explicit directional conical fur-lock SDF capsules (cheek ruffs, chest mane, hind breeches,
///    plume tail tip — zero high-freq outline jitter!), and structural AO creases (jawline, chest mane seam, nose bridge),
///    plus Bengal & Calico reference rows for immediate proportion comparison!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v057_structural_showcase() {
    use crate::species::shark::{render_shark, SharkController};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);

    // --- SHEET 1: Sharks Showcase (focus on Classic Blue Shark slimmed bullet snout + smaller forward/upward eye) ---
    let sw = 340u32;
    let sh_h = 232u32;
    let s1_w = sw * 2 + 24;
    let s1_h = 68 + sh_h * 4 + 16;
    let mut s1 = Pixmap::new(s1_w, s1_h).unwrap();
    s1.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut s1,
        "v0.5.7 結構修復實機驗收：經典藍鯊流線子彈吻部＆前移縮小雙眼（含 4 款鯊魚對照）",
        0, 14, s1_w as i32, 28, 14, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s1,
        "左欄：標準側面輪廓（檢視上背平直度與尖細子彈吻）   ·   右欄：3/4 游動立體視角",
        0, 42, s1_w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    let shark_specs: [(SharkVariant, &str); 4] = [
        (SharkVariant::Classic, "1. 經典藍鯊（拉長平直背線子彈吻 x=[43.8,28,12.2] r=[1.25,5.2,9.4] ＋ 縮小 16% 前上移眼）"),
        (SharkVariant::Orca, "2. 殺人鯨（對照：圓潤額隆 Melon ＋ 樣條薄板高背鰭）"),
        (SharkVariant::Hammerhead, "3. 雙髻鯊（對照：流線軀幹 ＋ 鐮刀背鰭與超長鞭尾）"),
        (SharkVariant::WhaleShark, "4. 鯨鯊（對照：寬扁方頭 ＋ 3D Poisson-Disk 全身星斑）"),
    ];
    for (r_idx, &(var, title)) in shark_specs.iter().enumerate() {
        let ry = 68 + r_idx as u32 * sh_h;
        let mut p = Paint::default();
        p.set_color(if r_idx % 2 == 0 { Color::WHITE } else { Color::from_rgba8(236, 241, 248, 255) });
        s1.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s1_w - 24) as f32, (sh_h - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s1, title, 22, ry as i32 + 10, (s1_w - 44) as i32, 20, 11, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
        for (ci, &yaw) in [0.08_f32, 0.56_f32].iter().enumerate() {
            let mut sh = SharkController::new(start);
            sh.set_variant(var);
            sh.set_scale(SCALE_LARGE * 1.05);
            sh.pos = start;
            sh.yaw = yaw;
            sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
            for _ in 0..14 { sh.update(0.016); }
            let pose = sh.evaluate_pose();
            let mut tile = Pixmap::new(340, 240).unwrap();
            render_shark(&mut tile, &pose, sh.scale, false);
            s1.draw_pixmap(12 + ci as i32 * sw as i32, ry as i32 + 8, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    s1.save_png(out_dir().join("v057_sharks_structural_showcase.png")).unwrap();

    // --- SHEET 2: Maine Coon Structural Fixes vs Standard Cat Proportions ---
    let cw = 300u32;
    let ch = 276u32;
    let s2_w = cw * 3 + 24;
    let s2_h = 68 + ch * 4 + 16;
    let mut s2 = Pixmap::new(s2_w, s2_h).unwrap();
    s2.fill(Color::from_rgba8(248, 247, 245, 255));
    draw_text(
        &mut s2,
        "v0.5.7 結構修復實機驗收：緬因貓專屬長身／長腿骨架 × 4 區定向毛束膠囊 × 3 處結構 AO 溝槽（零抖動外框）",
        0, 14, s2_w as i32, 28, 13, true, Align::Center, (34, 38, 48, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s2,
        "左：正面坐姿（檢視下顎線＆鼻樑 AO、腮毛與胸鬃） · 中：3/4 站姿（檢視修長體態與後腿褲毛） · 右：側面（對比標準短毛貓比例）",
        0, 42, s2_w as i32, 20, 11, false, Align::Center, (94, 96, 108, 255), FontFamily::JhengHei,
    );

    let cat_rows: [(Coat, &str); 4] = [
        (Coat::MaineCoon, "1. 銀虎斑緬因貓 Rock（軀幹+16% · 腿長+18% · 21 束定向毛鎖膠囊 · 下顎/胸鬃/鼻樑 AO 陰影）"),
        (Coat::MaineCoonRed, "2. 紅棕緬因貓（同套專屬修長大型貓骨架 × 4 區定向毛束 × 結構 AO 立體切分）"),
        (Coat::Bengal, "3. 豹貓（標準體型對照：可直接對比緬因貓拉長的軀幹、修長四肢與降低的頭身比）"),
        (Coat::Calico, "4. 三花貓（標準體型對照：平滑短毛外框 vs 緬因貓定向長毛束外框）"),
    ];
    let app = AppearanceConfig::default();
    for (r_idx, &(coat, title)) in cat_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * ch;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s2.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s2_w - 24) as f32, (ch - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s2, title, 22, ry as i32 + 10, (s2_w - 44) as i32, 20, 11, true, Align::Left, (44, 48, 58, 255), FontFamily::JhengHei);
        for (ci, &(yaw, sit, cap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE * 1.10;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let mut tile = Pixmap::new(320, 320).unwrap();
            render_cat_with_appearance(&mut tile, &pose, coat, &app, c.scale, false);
            let tx = 12 + ci as i32 * cw as i32;
            s2.draw_pixmap(tx - 10, ry as i32 - 14, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut s2, cap, tx, ry as i32 + ch as i32 - 24, cw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    s2.save_png(out_dir().join("v057_maine_coon_structural_showcase.png")).unwrap();
}

/// Live PRODUCTION visual verification showcase for v0.5.8!
/// 1. `v058_classic_shark_refinement.png`: Classic Blue Shark asymmetric snout (flat top, steep ventral slope,
///    snout tip at ~68% height), underslung `smax` mouth recess + crisp white lower-jaw countershading, and
///    ~30% backward-repositioned eye (Side + 3/4 + Close-Up Zoom + Orca/Hammerhead/WhaleShark untouched check!).
/// 2. `v058_maine_coon_refinement.png`: Silver Rock & Autumn Red Maine Coon with massive 1.18x-head-width
///    lion chest mane, 1.5x outward-flicking lynx tips, broad square/trapezoid muzzle (no fox chin), and
///    soft downward anisotropic fur-flow gradients across Front Sit, 3/4 Stand, and Side Profile!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v058_refinement_showcase() {
    use crate::species::shark::{render_shark, SharkController};
    use crate::species::CompanionSpecies;
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);

    // --- SHEET 1: Classic Blue Shark Head Refinement (Side + 3/4 + Large Zoom) ---
    let sw = 340u32;
    let sh_h = 248u32;
    let s1_w = sw * 2 + 24;
    let s1_h = 68 + sh_h * 2 + 16;
    let mut s1 = Pixmap::new(s1_w, s1_h).unwrap();
    s1.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut s1,
        "v0.5.8 經典藍鯊頭部精修實機驗收：非對稱平頂斜腹吻 × 下縮鯊魚口凹槽 × 後移雙眼",
        0, 14, s1_w as i32, 28, 14, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s1,
        "上排：標準側面與 3/4 視角（檢視平直背線、68% 高吻尖、下縮口與白色下顎反蔭） · 下排：放大特寫（1.35x）與咬合狀態",
        0, 42, s1_w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    let rows: [(&str, f32, [(f32, bool); 2]); 2] = [
        ("Row 1：標準比例側面（左）與 3/4 立體視角（右）", SCALE_LARGE * 1.08, [(0.06, false), (0.52, false)]),
        ("Row 2：1.35x 放大檢視頭部細節（左：側面閉口下縮口 · 右：張口撲咬對照）", SCALE_LARGE * 1.38, [(0.04, false), (0.14, true)]),
    ];
    for (r_idx, &(title, sc, specs)) in rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * sh_h;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s1.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s1_w - 24) as f32, (sh_h - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s1, title, 22, ry as i32 + 10, (s1_w - 44) as i32, 20, 11, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
        for (ci, &(yaw, open_mouth)) in specs.iter().enumerate() {
            let mut sh = SharkController::new(start);
            sh.set_variant(SharkVariant::Classic);
            sh.set_scale(sc);
            sh.pos = start;
            sh.yaw = yaw;
            sh.cursor = start.add(Vec2::new(yaw.cos() * 140.0, yaw.sin() * 140.0));
            for _ in 0..14 { sh.update(0.016); }
            let mut pose = sh.evaluate_pose();
            if open_mouth {
                pose.mouth_open = 0.72;
            }
            let mut tile = Pixmap::new(340, 240).unwrap();
            render_shark(&mut tile, &pose, sh.scale, false);
            s1.draw_pixmap(12 + ci as i32 * sw as i32, ry as i32 + 14, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    s1.save_png(out_dir().join("v058_classic_shark_refinement.png")).unwrap();

    // --- SHEET 2: Maine Coon Refinement (Rock + Autumn Red across Front Sit, 3/4 Stand, Side Profile) ---
    let cw = 300u32;
    let ch = 286u32;
    let s2_w = cw * 3 + 24;
    let s2_h = 68 + ch * 2 + 16;
    let mut s2 = Pixmap::new(s2_w, s2_h).unwrap();
    s2.fill(Color::from_rgba8(248, 247, 245, 255));
    draw_text(
        &mut s2,
        "v0.5.8 緬因貓精修實機驗收：1.18x 寬獅子胸鬃 × 1.5x 外翹猞猁耳簇 × 寬厚方正嘴套 × 垂墜毛流漸層",
        0, 14, s2_w as i32, 28, 13, true, Align::Center, (34, 38, 48, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut s2,
        "左：正面坐姿（檢視寬厚梯形嘴套、寬闊獅子圍脖與外翹耳簇） · 中：3/4 站姿 · 右：側面視角",
        0, 42, s2_w as i32, 20, 11, false, Align::Center, (94, 96, 108, 255), FontFamily::JhengHei,
    );

    let mc_rows: [(Coat, &str); 2] = [
        (Coat::MaineCoon, "1. 銀虎斑緬因貓 Rock（寬闊雪白獅子胸鬃 · 1.5x 外翹雙耳簇 · 寬厚方正嘴套 · 垂墜銀白漸層）"),
        (Coat::MaineCoonRed, "2. 紅棕緬因貓（對標水彩參考圖：澎湃暖金→奶油白垂墜胸鬃 · 外翹猞猁耳簇 · 紮實方吻無尖下巴）"),
    ];
    let app = AppearanceConfig::default();
    for (r_idx, &(coat, title)) in mc_rows.iter().enumerate() {
        let ry = 68 + r_idx as u32 * ch;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s2.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (s2_w - 24) as f32, (ch - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut s2, title, 22, ry as i32 + 10, (s2_w - 44) as i32, 20, 11, true, Align::Left, (44, 48, 58, 255), FontFamily::JhengHei);
        for (ci, &(yaw, sit, cap)) in [
            (1.52_f32, true, "正面坐姿"),
            (0.58_f32, false, "3/4 站姿"),
            (0.14_f32, false, "側面視角"),
        ].iter().enumerate() {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE * 1.15;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, if sit { 3.0 } else { 0.35 });
            let pose = c.evaluate_pose();
            let mut tile = Pixmap::new(320, 320).unwrap();
            render_cat_with_appearance(&mut tile, &pose, coat, &app, c.scale, false);
            let tx = 12 + ci as i32 * cw as i32;
            s2.draw_pixmap(tx - 10, ry as i32 - 12, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut s2, cap, tx, ry as i32 + ch as i32 - 24, cw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    s2.save_png(out_dir().join("v058_maine_coon_refinement.png")).unwrap();
}

/// Visual Demo for Dual Shark Click-Bite Modes:
/// - Row 1: Plan A (75% probability) — Seamless 3D Upward Lunge & Gaping Chomp
/// - Row 2: Plan B (25% probability) — Iconic *Jaws* Vertical Poster Breach from underneath cursor!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v059_jaws_bite_demo() {
    use crate::species::shark::{render_shark, BiteStyle, SharkController, SharkState};
    use crate::species::{CompanionSpecies, PawSide};
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);
    let tw = 260u32;
    let th = 236u32;
    let w = tw * 3 + 24;
    let h = 68 + th * 2 + 16;
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut sheet,
        "v0.5.9 鯊魚點擊雙模式撲咬實機分鏡（75% 方案 A 仰衝撲咬 · 25% 方案 B《大白鯊》破水特寫）",
        0, 14, w as i32, 28, 13, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );
    draw_text(
        &mut sheet,
        "左：蓄力／下潛階段   ·   中：仰衝大張口峰值（雙排鋸齒尖牙＋深喉牙齦）   ·   右：喀嚓咬合＋水花星芒",
        0, 42, w as i32, 20, 11, false, Align::Center, (80, 98, 120, 255), FontFamily::JhengHei,
    );

    let specs: [(BiteStyle, f32, &str, [(f32, &str); 3]); 2] = [
        (
            BiteStyle::UpwardLunge,
            0.66,
            "方案 A（75% 機率）：3D 骨架無縫仰衝撲咬 — 下壓蓄力 → 仰頭大張口衝刺 → 喀嚓咬合",
            [(0.12, "1. 下壓蓄力"), (0.42, "2. 仰衝大張口"), (0.56, "3. 喀嚓咬合＋星芒")],
        ),
        (
            BiteStyle::JawsBreach,
            0.86,
            "方案 B（25% 機率彩蛋）：《大白鯊》海報破水特寫 — 潛入游標下 → 垂直破水仰頭大張口 → 咬合水花",
            [(0.14, "1. 潛入游標下方"), (0.48, "2. 垂直破水大張口"), (0.62, "3. 喀嚓咬合＋水花")],
        ),
    ];

    for (ri, (style, dur, title, frames)) in specs.iter().enumerate() {
        let ry = 68 + ri as u32 * th;
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        sheet.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (w - 24) as f32, (th - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(&mut sheet, title, 22, ry as i32 + 10, (w - 44) as i32, 20, 11, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);

        for (ci, &(u_frac, cap)) in frames.iter().enumerate() {
            let mut sh = SharkController::new(start);
            sh.set_variant(SharkVariant::Classic);
            sh.set_scale(SCALE_LARGE * 0.92);
            sh.pos = start;
            sh.yaw = 0.28;
            sh.cursor = start.add(Vec2::new(68.0, 12.0));
            sh.state = SharkState::Bite {
                timer: dur * u_frac,
                duration: *dur,
                side: PawSide::Left,
                start_pos: start,
                bite_pos: start.add(Vec2::new(40.0, 8.0)),
                aim_yaw: 0.28,
                style: *style,
            };
            let pose = sh.evaluate_pose();
            let mut tile = Pixmap::new(280, 240).unwrap();
            render_shark(&mut tile, &pose, sh.scale, false);
            let tx = 12 + ci as i32 * tw as i32;
            sheet.draw_pixmap(tx - 10, ry as i32 + 2, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            draw_text(&mut sheet, cap, tx, ry as i32 + th as i32 - 24, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
        }
    }
    sheet.save_png(out_dir().join("v059_jaws_bite_demo.png")).unwrap();
}

/// Visual Verification Showcase for v0.6.0 Shark Physics & Visual Fixes (#2, #3, #4, #6, #7, #9)!
#[test]
#[ignore = "visual snapshot/demo generator; run with --ignored"]
fn render_v060_shark_fixes_showcase() {
    use crate::species::shark::{render_shark, BiteStyle, SharkController, SharkState};
    use crate::species::{CompanionSpecies, PawSide};
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);
    let tw = 260u32;
    let th = 228u32;
    let w = tw * 3 + 24;
    let h = 68 + th * 4 + 16;
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(Color::from_rgba8(244, 247, 252, 255));
    draw_text(
        &mut sheet,
        "v0.6.0 鯊魚動態與視覺修復實機驗收：柔韌轉彎 · 頭→身→尾滾轉 · 貓咪金星貫穿撲咬 · 無白V對齊水花 · 鯨鯊側視鰭",
        0, 14, w as i32, 28, 12, true, Align::Center, (22, 36, 54, 255), FontFamily::JhengHei,
    );

    let draw_row_bg = |s: &mut Pixmap, ry: u32, title: &str| {
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s.fill_rect(
            tiny_skia::Rect::from_xywh(12.0, ry as f32 + 4.0, (w - 24) as f32, (th - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(s, title, 22, ry as i32 + 10, (w - 44) as i32, 20, 11, true, Align::Left, (28, 52, 82, 255), FontFamily::JhengHei);
    };

    // Row 1: Flexible Articulated Shark Turning (#2)
    let ry0 = 68u32;
    draw_row_bg(&mut sheet, ry0, "Row 1 (#2)：柔韌 C 形急轉彎（頭主動帶轉、中段拱弧、尾部大弧度甩尾）");
    for (ci, &(bend, yaw, cap)) in [(-1.20_f32, 0.25_f32, "向左急轉彎"), (0.0, 0.12, "直線巡航對照"), (1.20, 0.25, "向右急轉彎")].iter().enumerate() {
        let mut sh = SharkController::new(start);
        sh.set_variant(SharkVariant::Classic);
        sh.set_scale(SCALE_LARGE * 0.90);
        sh.yaw = yaw;
        sh.turn_bend = bend;
        sh.speed_norm = 0.85;
        let pose = sh.evaluate_pose();
        let mut tile = Pixmap::new(280, 228).unwrap();
        render_shark(&mut tile, &pose, sh.scale, false);
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 10, ry0 as i32 + 4, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry0 as i32 + th as i32 - 22, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
    }

    // Row 2: Progressive Head -> Body -> Tail Corkscrew Barrel Roll (#6)
    let ry1 = 68 + th;
    draw_row_bg(&mut sheet, ry1, "Row 2 (#6)：滾輪頭→身→尾波浪螺旋滾轉（非僵硬旋轉長條！）");
    for (ci, &(turns, cap)) in [(0.22_f32, "1. 頭部先轉、尾仍直立"), (0.48, "2. 軀幹螺旋反轉"), (0.78, "3. 頭已回正、尾最後甩回")].iter().enumerate() {
        let mut sh = SharkController::new(start);
        sh.set_variant(SharkVariant::Classic);
        sh.set_scale(SCALE_LARGE * 0.90);
        sh.yaw = 0.22;
        sh.state = SharkState::BarrelRoll { turns, target_turns: 1.0, speed: 1.8 };
        let pose = sh.evaluate_pose();
        let mut tile = Pixmap::new(280, 228).unwrap();
        render_shark(&mut tile, &pose, sh.scale, false);
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 10, ry1 as i32 + 4, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry1 as i32 + th as i32 - 22, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
    }

    // Row 3: Bite Cat Golden Impact FX (#4) + No-White-V Dorsal Cruise & Tail Puddle Alignment (#3 & #9)
    let ry2 = 68 + th * 2;
    draw_row_bg(&mut sheet, ry2, "Row 3 (#3, #4, #9)：貓咪金色咬合星芒（左） · 去白V水花與精準對齊尾尖水窪（中／右）");
    {
        // Col 0: Cat golden burst on bite snap
        let mut sh = SharkController::new(start);
        sh.set_variant(SharkVariant::Classic);
        sh.set_scale(SCALE_LARGE * 0.90);
        sh.yaw = 0.16;
        sh.state = SharkState::Bite {
            timer: 0.66 * 0.56,
            duration: 0.66,
            side: PawSide::Left,
            start_pos: start,
            bite_pos: start.add(Vec2::new(40.0, 6.0)),
            aim_yaw: 0.16,
            style: BiteStyle::UpwardLunge,
        };
        let pose = sh.evaluate_pose();
        let mut tile = Pixmap::new(280, 228).unwrap();
        render_shark(&mut tile, &pose, sh.scale, false);
        sheet.draw_pixmap(2, ry2 as i32 + 4, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, "貓咪金色咬合星芒", 12, ry2 as i32 + th as i32 - 22, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
    }
    for (ci, &(var, yaw, cap)) in [(SharkVariant::Classic, 0.10_f32, "藍鯊巡航（無白V＋對齊尾窪）"), (SharkVariant::Hammerhead, 0.42, "雙髻鯊巡航（精準水面切點）")].iter().enumerate() {
        let mut sh = SharkController::new(start);
        sh.set_variant(var);
        sh.set_scale(SCALE_LARGE * 0.90);
        sh.pos = start;
        sh.cursor = start;
        sh.state = SharkState::DorsalCruise;
        sh.submerge_blend = 1.0;
        sh.yaw = yaw;
        sh.cruise_angle = yaw - std::f32::consts::FRAC_PI_2;
        for _ in 0..40 { sh.update(0.016); }
        let pose = sh.evaluate_pose();
        let mut tile = Pixmap::new(280, 228).unwrap();
        render_shark(&mut tile, &pose, sh.scale, false);
        let tx = 12 + (ci as i32 + 1) * tw as i32;
        sheet.draw_pixmap(tx - 10, ry2 as i32 + 4, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry2 as i32 + th as i32 - 22, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
    }

    // Row 4: Whale Shark Left / Right / 3/4 Views (#7: No Far-Side Fin Poking Out!)
    let ry3 = 68 + th * 3;
    draw_row_bg(&mut sheet, ry3, "Row 4 (#7)：鯨鯊左右側面與 3/4 視角（左側視角不再透出右側胸鰭與白點！）");
    for (ci, &(yaw, cap)) in [(0.02_f32, "左側視角（朝右游）"), (std::f32::consts::PI - 0.02, "右側視角（朝左游）"), (0.55, "3/4 立體視角")].iter().enumerate() {
        let mut sh = SharkController::new(start);
        sh.set_variant(SharkVariant::WhaleShark);
        sh.set_scale(SCALE_LARGE * 0.72);
        sh.yaw = yaw;
        let pose = sh.evaluate_pose();
        let mut tile = Pixmap::new(280, 228).unwrap();
        render_shark(&mut tile, &pose, sh.scale, false);
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 10, ry3 as i32 + 4, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry3 as i32 + th as i32 - 22, tw as i32, 18, 11, true, Align::Center, (76, 80, 92, 255), FontFamily::JhengHei);
    }

    sheet.save_png(out_dir().join("v060_shark_fixes_showcase.png")).unwrap();
}

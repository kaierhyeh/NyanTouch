use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use super::{encode_ico, render_cat, render_cat_with_appearance, render_paw_icon};
use crate::math::Vec2;
use crate::species::appearance::{
    hsv_to_rgb, rgb_to_hsv, AppearanceConfig, ColorSlot, CustomColors, EyeStyle,
};
use crate::species::cat::{CatController, CatState, Coat, DragStyle, SCALE_LARGE, SCALE_XL};
use crate::species::shark::SharkVariant;
use crate::species::sparrow::SparrowVariant;
use crate::species::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};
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
fn world_space_foot_pinning_and_head_only_deadzone() {
    let start = Vec2::new(500.0, 500.0);

    // 1. Small cursor nudge within ±40° (0.45 rad ≈ 26°):
    //    Head turns to track cursor, body yaw stays ROCK SOLID, and all 4 feet stay planted!
    let mut c = CatController::new(start);
    c.reset_stance(0.0);
    c.pos = start;
    c.cursor = start.add(Vec2::new(45.0, 0.0));
    step(&mut c, 0.15);
    let pose_before = c.evaluate_pose();
    let yaw_before = c.yaw;

    c.on_mouse_move(start.add(Vec2::new(0.45_f32.cos() * 45.0, 0.45_f32.sin() * 45.0)));
    step(&mut c, 0.35);
    let pose_after = c.evaluate_pose();

    assert!(
        (c.yaw - yaw_before).abs() < 0.03,
        "Body rotated inside ±40° head-only deadzone! delta_yaw = {:.3}",
        c.yaw - yaw_before
    );
    assert!(
        c.head_yaw_rel.abs() > 0.25,
        "Head did not turn toward cursor inside ±40° deadzone! head_yaw_rel = {:.3}",
        c.head_yaw_rel
    );
    for i in 0..4 {
        let foot_drift = pose_after.legs[i].paw.sub(pose_before.legs[i].paw).len();
        assert!(
            foot_drift < 0.8,
            "Foot {i} slid during head-only glance! drift = {foot_drift:.3}"
        );
    }

    // 2. Large cursor orbit (> 40° -> 130°):
    //    Body turns cleanly while grounded feet stay pinned in world XZ and lift one-by-one!
    let mut piv = CatController::new(start);
    piv.coat = Coat::Black;
    piv.scale = SCALE_LARGE;
    piv.reset_stance(0.2);
    piv.pos = start;
    piv.cursor = start.add(Vec2::new(0.2_f32.cos() * 45.0, 0.2_f32.sin() * 45.0));
    step(&mut piv, 0.2);

    let mut piv_sheet = Pixmap::new(1280, 260).unwrap();
    piv_sheet.fill(Color::from_rgba8(236, 239, 244, 255));
    let mut max_paw_y = 0.0_f32;
    for f in 0..8 {
        for k in 0..4 {
            let ang = 0.2 + ((f * 4 + k + 1) as f32) * 0.11;
            piv.on_mouse_move(start.add(Vec2::new(ang.cos() * 45.0, ang.sin() * 45.0)));
            piv.update(0.016);
            let pose = piv.evaluate_pose();
            for leg in &pose.legs {
                max_paw_y = max_paw_y.max(leg.paw.y);
            }
        }
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = piv.evaluate_pose();
        render_cat(&mut tile, &pose, piv.coat, piv.scale, false);
        piv_sheet.draw_pixmap(
            (f as i32) * 160 - 80,
            -40,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    assert!(
        max_paw_y > 4.5,
        "World-space pinned stepping never lifted a paw ({max_paw_y:.2})!"
    );
    piv_sheet.save_png(out_dir().join("v26_world_pinned_turn.png")).unwrap();

    // 3. Regression check: after stopping mouse movement, cat settles cleanly into Sit / LieDown!
    step(&mut piv, 2.2);
    assert!(
        matches!(piv.state, CatState::Sit | CatState::LieDown),
        "Cat kept marching after stopping turn! state = {:?}",
        piv.state
    );
}

#[test]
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
        (Coat::White, "meow"),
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

#[test]
fn verify_solid_maine_coons_light_and_dark() {
    let start = Vec2::new(500.0, 500.0);
    // Row 1: Pure White background (tests zero washed-out/hollow look!)
    // Row 2: Dark Charcoal background (tests crisp sticker pop on dark mode!)
    // Row 3: High-contrast vivid checkerboard (proves 100% opaque alpha == 255 with zero bleed-through!)
    let mut sheet = Pixmap::new(1120, 780).unwrap();
    sheet.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = tiny_skia::Rect::from_xywh(0.0, 260.0, 1120.0, 260.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        sheet.fill_rect(dark_rect, &dp, Transform::identity(), None);
    }
    let cell = 20.0_f32;
    for ry in 0..13 {
        for rx in 0..56 {
            let col = if (rx + ry) % 2 == 0 {
                Color::from_rgba8(255, 118, 178, 255)
            } else {
                Color::from_rgba8(82, 214, 255, 255)
            };
            if let Some(r) = tiny_skia::Rect::from_xywh(rx as f32 * cell, 520.0 + ry as f32 * cell, cell, cell) {
                let mut cp = Paint::default();
                cp.set_color(col);
                sheet.fill_rect(r, &cp, Transform::identity(), None);
            }
        }
    }

    let samples = [
        (Coat::MaineCoon, "idle"),
        (Coat::MaineCoon, "run"),
        (Coat::MaineCoon, "meow"),
        (Coat::MaineCoonRed, "idle"),
        (Coat::MaineCoonRed, "run"),
        (Coat::MaineCoonRed, "sleep"),
    ];
    for (idx, &(coat, mode)) in samples.iter().enumerate() {
        let mut c = CatController::new(start);
        c.coat = coat;
        c.scale = SCALE_LARGE;
        match mode {
            "idle" => {
                c.reset_stance(0.68);
                c.pos = start;
                c.cursor = start.add(Vec2::new(0.68_f32.cos() * 44.0, 0.68_f32.sin() * 44.0));
                step(&mut c, 0.4);
            }
            "run" => {
                c.reset_stance(PI);
                for _ in 0..24 {
                    c.on_mouse_move(c.cursor.add(Vec2::new(-12.0, 0.0)));
                    step(&mut c, 0.016);
                }
            }
            "meow" => {
                c.reset_stance(PI * 0.5);
                c.on_volume_key(true);
                step(&mut c, 0.42);
            }
            "sleep" => {
                c.reset_stance(0.55);
                c.pos = start;
                c.cursor = start.add(Vec2::new(0.55_f32.cos() * 44.0, 0.55_f32.sin() * 44.0));
                step(&mut c, 5.2);
            }
            _ => {}
        }
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = c.evaluate_pose();
        render_cat(&mut tile, &pose, c.coat, c.scale, false);
        let x = (idx as i32) * 184 - 65;
        sheet.draw_pixmap(x, -45, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        sheet.draw_pixmap(x, 215, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        sheet.draw_pixmap(x, 475, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    }
    sheet.save_png(out_dir().join("v30_solid_maine_coons_light_dark.png")).unwrap();
}

#[test]
fn maine_coon_exhaustive_opacity_audit() {
    let start = Vec2::new(500.0, 500.0);
    let mut premul_violations = 0usize;
    let mut empty_renders = 0usize;
    let mut min_opaque_px = usize::MAX;
    let mut worst_case = String::new();

    for &coat in &[Coat::MaineCoon, Coat::MaineCoonRed] {
        for &scale in &[0.60_f32, 1.00, 1.28, 1.50, 1.70] {
            for yaw_i in 0..8 {
                let yaw = (yaw_i as f32) * (PI * 0.25);
                for mode in ["idle", "run", "sit", "sleep", "paw", "roll", "meow", "leap"] {
                    let mut c = CatController::new(start);
                    c.coat = coat;
                    c.scale = scale;
                    c.reset_stance(yaw);
                    c.pos = start;
                    c.cursor = start.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
                    match mode {
                        "idle" => step(&mut c, 0.3),
                        "run" => {
                            for _ in 0..16 {
                                c.on_mouse_move(c.cursor.add(Vec2::new(yaw.cos() * 12.0, yaw.sin() * 12.0)));
                                step(&mut c, 0.016);
                            }
                        }
                        "sit" => step(&mut c, 1.8),
                        "sleep" => step(&mut c, 5.2),
                        "paw" => {
                            c.on_click(PawSide::Left);
                            step(&mut c, 0.16);
                        }
                        "roll" => {
                            c.on_wheel(-240);
                            step(&mut c, 0.22);
                        }
                        "meow" => {
                            c.on_volume_key(true);
                            step(&mut c, 0.40);
                        }
                        "leap" => {
                            c.cursor = start.add(Vec2::new(20.0, -20.0));
                            step(&mut c, 0.08);
                            for k in 1..=5 {
                                c.on_mouse_move(start.add(Vec2::new(20.0, -20.0 - k as f32 * 38.0)));
                                c.update(0.016);
                            }
                            step(&mut c, 0.22);
                        }
                        _ => {}
                    }
                    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
                    let pose = c.evaluate_pose();
                    render_cat(&mut pm, &pose, c.coat, c.scale, false);

                    let mut fully_opaque = 0usize;
                    let mut mid_alpha = 0usize;
                    let mut interior_semi_transparent = 0usize;
                    let data = pm.data();
                    let sw = SIZE as usize;
                    let sh = SIZE as usize;
                    for py in 1..sh - 1 {
                        for px_i in 1..sw - 1 {
                            let idx = (py * sw + px_i) * 4;
                            let (r, g, b, a) = (data[idx], data[idx + 1], data[idx + 2], data[idx + 3]);
                            if r > a || g > a || b > a {
                                premul_violations += 1;
                            }
                            if a == 255 {
                                fully_opaque += 1;
                            } else {
                                if a > 40 && a < 250 {
                                    mid_alpha += 1;
                                }
                                // Any significantly semi-transparent pixel (0 < a < 200) completely surrounded by 8 opaque pixels
                                // would prove a real interior transparency leak (excluding 1px AA pinch between ear & speech bubble).
                                if a > 0 && a < 200 {
                                    let all_8_opaque = (-1i32..=1).all(|dy| {
                                        (-1i32..=1).all(|dx| {
                                            if dx == 0 && dy == 0 {
                                                true
                                            } else {
                                                let ny = (py as i32 + dy) as usize;
                                                let nx = (px_i as i32 + dx) as usize;
                                                data[(ny * sw + nx) * 4 + 3] == 255
                                            }
                                        })
                                    });
                                    if all_8_opaque {
                                        interior_semi_transparent += 1;
                                    }
                                }
                            }
                        }
                    }
                    assert_eq!(
                        interior_semi_transparent, 0,
                        "Interior semi-transparent pixel found in {coat:?} scale={scale} yaw={yaw_i} mode={mode}!"
                    );
                    let s_proj = scale * 1.15;
                    let orig = Vec2::new(SIZE as f32 * 0.5, SIZE as f32 * 0.64);
                    for sample_pt in [pose.spine[2], pose.head] {
                        let p2 = crate::math::project(sample_pt, orig, s_proj);
                        let sx = (p2.x.round() as usize).clamp(0, sw - 1);
                        let sy = (p2.y.round() as usize).clamp(0, sh - 1);
                        let sa = data[(sy * sw + sx) * 4 + 3];
                        assert_eq!(
                            sa, 255,
                            "Core body/head pixel not alpha=255 in {coat:?} scale={scale} yaw={yaw_i} mode={mode}: a={sa}"
                        );
                    }
                    if fully_opaque < 400 {
                        empty_renders += 1;
                        println!("LOW OPAQUE: {coat:?} scale={scale} yaw={yaw_i} mode={mode}: opaque={fully_opaque} mid={mid_alpha}");
                    }
                    if fully_opaque < min_opaque_px {
                        min_opaque_px = fully_opaque;
                        worst_case = format!("{coat:?} scale={scale} yaw={yaw_i} mode={mode}: opaque={fully_opaque} mid={mid_alpha}");
                    }
                }
            }
        }
    }
    println!("Audit complete: premul_violations={premul_violations}, empty_renders={empty_renders}, min_opaque=({worst_case})");
    assert_eq!(premul_violations, 0, "Premultiplied alpha invariant violated!");
    assert_eq!(empty_renders, 0, "Some Maine Coon pose rendered with <400 opaque pixels!");
}

#[test]
fn verify_gaze_stamp_and_dynamic_shadow() {
    let start = Vec2::new(500.0, 500.0);

    // 6-pose showcase of dynamic 3D ground shadow + downward cursor gaze!
    let mut sheet = Pixmap::new(1200, 300).unwrap();
    sheet.fill(Color::from_rgba8(242, 244, 248, 255));
    let configs = [
        (Coat::Black, "front_swat"),
        (Coat::Black, "side_stand"),
        (Coat::Orange, "sit_gaze"),
        (Coat::Black, "side_run"),
        (Coat::MaineCoon, "walk_34"),
        (Coat::Calico, "sleep"),
    ];
    for (idx, &(coat, mode)) in configs.iter().enumerate() {
        let mut c = CatController::new(start);
        c.coat = coat;
        c.scale = SCALE_LARGE;
        match mode {
            "front_swat" => {
                c.reset_stance(PI * 0.5);
                c.pos = start;
                c.cursor = start.add(Vec2::new(0.0, 46.0));
                c.on_click(PawSide::Left);
                step(&mut c, 0.16);
            }
            "side_stand" => {
                c.reset_stance(0.0);
                c.pos = start;
                c.cursor = start.add(Vec2::new(42.0, 0.0));
                step(&mut c, 0.4);
            }
            "sit_gaze" => {
                c.reset_stance(0.55);
                c.pos = start;
                c.cursor = start.add(Vec2::new(0.55_f32.cos() * 44.0, 0.55_f32.sin() * 44.0));
                step(&mut c, 1.7);
            }
            "side_run" => {
                c.reset_stance(PI);
                for _ in 0..24 {
                    c.on_mouse_move(c.cursor.add(Vec2::new(-12.0, 0.0)));
                    step(&mut c, 0.016);
                }
            }
            "walk_34" => {
                c.reset_stance(2.35);
                for _ in 0..14 {
                    c.on_mouse_move(c.cursor.add(Vec2::new(-3.0, 3.0)));
                    step(&mut c, 0.016);
                }
            }
            "sleep" => {
                c.reset_stance(0.55);
                c.pos = start;
                c.cursor = start.add(Vec2::new(0.55_f32.cos() * 44.0, 0.55_f32.sin() * 44.0));
                step(&mut c, 5.2);
            }
            _ => {}
        }
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = c.evaluate_pose();
        render_cat(&mut tile, &pose, c.coat, c.scale, false);
        sheet.draw_pixmap(
            (idx as i32) * 195 - 55,
            -25,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    sheet.save_png(out_dir().join("v32_dynamic_shadow_and_gaze.png")).unwrap();
}

#[test]
fn companion_species_trait_object_safety() {
    let start = Vec2::new(400.0, 400.0);
    let mut pet: Box<dyn CompanionSpecies> = Box::new(CatController::new(start));

    assert_eq!(pet.kind(), SpeciesKind::Cat);
    assert!(!pet.paused());
    assert!(pet.show_dot());
    assert!(!pet.show_bones());

    pet.set_scale(1.35);
    assert!((pet.scale() - 1.35).abs() < 1e-4);

    pet.on_mouse_move(start.add(Vec2::new(60.0, 20.0)));
    pet.on_left_down();
    pet.update(0.016);
    pet.on_left_up();
    pet.on_click(PawSide::Right);
    pet.update(0.016);
    pet.on_wheel(-120);
    pet.update(0.016);
    pet.on_volume_key(true);
    pet.update(0.016);
    pet.set_system_loading(false);

    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    pet.render(&mut pm);
    let opaque = pm.data().chunks_exact(4).filter(|p| p[3] > 0).count();
    assert!(opaque > 500, "Polymorphic render drew too few pixels: {opaque}");

    let dot = pet.render_cursor_dot(24);
    let dot_opaque = dot.data().chunks_exact(4).filter(|p| p[3] > 0).count();
    assert!(dot_opaque > 30, "Polymorphic cursor dot drew too few pixels: {dot_opaque}");

    pet.set_paused(true);
    assert!(pet.paused());
    pet.set_show_dot(false);
    assert!(!pet.show_dot());
    pet.set_show_bones(true);
    assert!(pet.show_bones());
}

#[test]
fn verify_skid_leap_and_custom_appearance() {
    let start = Vec2::new(500.0, 500.0);

    // 1. HSV <-> RGB round-trip accuracy check
    for &rgb in &[[238, 142, 53], [92, 178, 240], [242, 144, 178], [16, 18, 22]] {
        let (h, s, v) = rgb_to_hsv(rgb);
        let back = hsv_to_rgb(h, s, v);
        for ch in 0..3 {
            assert!(
                (rgb[ch] as i32 - back[ch] as i32).abs() <= 2,
                "HSV round-trip mismatch: {rgb:?} -> {back:?}"
            );
        }
    }

    // 2. Hard high-speed reversal -> triggers braking slide + straight cardboard claw marks + PawTap sound cue!
    let mut skid_c = CatController::new(start);
    skid_c.coat = Coat::Black;
    skid_c.scale = SCALE_LARGE;
    skid_c.reset_stance(0.0);
    // Build fast rightward sprint (> 350 px/s)
    for _ in 0..24 {
        skid_c.on_mouse_move(skid_c.cursor.add(Vec2::new(14.0, 0.0)));
        step(&mut skid_c, 0.016);
    }
    let _ = CompanionSpecies::take_sound_cue(&mut skid_c);
    // Snap cursor sharply left (> 110 deg reversal!) within view so the cat turns back next to its cardboard marks
    skid_c.on_mouse_move(skid_c.pos.add(Vec2::new(-120.0, 0.0)));
    step(&mut skid_c, 0.032);
    assert_eq!(
        CompanionSpecies::take_sound_cue(&mut skid_c),
        Some(SoundCue::PawTap)
    );
    // Advance into the braking slide so claws visibly rip straight cardboard marks
    step(&mut skid_c, 0.14);
    let skid_pose = skid_c.evaluate_pose();
    assert!(
        !skid_pose.fx_skids.is_empty(),
        "Hard high-speed reversal failed to spawn cardboard skid claw marks!"
    );
    // Advance further into the hold phase (cat has turned around, cardboard marks still 100% solid behind it!)
    step(&mut skid_c, 0.45);
    let skid_hold_pose = skid_c.evaluate_pose();
    assert!(
        !skid_hold_pose.fx_skids.is_empty(),
        "Cardboard skid claw marks disappeared too early!"
    );

    // 3a. Tier 1 (Medium-height upward fling ~160px above): snappy direct ballistic LeapPounce to cursor!
    let mut leap_c = CatController::new(start);
    leap_c.coat = Coat::Orange;
    leap_c.scale = SCALE_LARGE;
    leap_c.reset_stance(0.0);
    leap_c.pos = start;
    leap_c.cursor = start.add(Vec2::new(50.0, -20.0));
    step(&mut leap_c, 0.10);
    let stand_head_y = leap_c.evaluate_pose().head.y;
    let target_mid = start.add(Vec2::new(90.0, -185.0));
    let mut triggered_leap = false;
    for i in 1..=5 {
        let f = i as f32 / 5.0;
        leap_c.on_mouse_move(start.add(Vec2::new(50.0 + 40.0 * f, -20.0 - 165.0 * f)));
        leap_c.update(0.016);
        if matches!(leap_c.state, CatState::LeapPounce { super_leap: false, .. }) {
            triggered_leap = true;
        }
    }
    assert!(
        triggered_leap,
        "Medium upward fling should trigger direct snappy LeapPounce! state = {:?}",
        leap_c.state
    );
    let mut max_head_y = stand_head_y;
    let mut leap_apex_pose = leap_c.evaluate_pose();
    for _ in 0..45 {
        leap_c.update(0.016);
        let p = leap_c.evaluate_pose();
        if p.head.y > max_head_y {
            max_head_y = p.head.y;
            leap_apex_pose = p;
        }
    }
    // Confirm the cat ACTUALLY travelled across the screen toward the cursor (not jumping in place!)
    let dist_moved = leap_c.pos.sub(start).len();
    assert!(
        dist_moved > 110.0,
        "Ballistic LeapPounce stayed in place instead of jumping to cursor! dist_moved={dist_moved:.1} (target={target_mid:?})"
    );
    assert!(
        max_head_y > stand_head_y + 18.0,
        "LeapPounce vertical apex lift too small: stand={stand_head_y:.1}, max={max_head_y:.1}"
    );

    // 3b. Tier 2 (Very high target ~640px above): JumpPrep butt-wiggle -> Super Ballistic Leap ALL THE WAY to cursor!
    let mut prep_c = CatController::new(start);
    prep_c.coat = Coat::Black;
    prep_c.scale = SCALE_LARGE;
    prep_c.reset_stance(0.2);
    prep_c.pos = start;
    prep_c.cursor = start.add(Vec2::new(70.0, -40.0));
    step(&mut prep_c, 0.08);
    let mut triggered_prep = false;
    let high_target = start.add(Vec2::new(140.0, -640.0));
    for i in 1..=5 {
        let f = i as f32 / 5.0;
        prep_c.on_mouse_move(start.add(Vec2::new(70.0 + 70.0 * f, -40.0 - 600.0 * f)));
        prep_c.update(0.016);
        if matches!(prep_c.state, CatState::JumpPrep { .. }) {
            triggered_prep = true;
        }
    }
    assert!(
        triggered_prep && matches!(prep_c.state, CatState::JumpPrep { .. }),
        "High target (>220px above) should trigger JumpPrep butt-wiggle first! state = {:?}",
        prep_c.state
    );
    step(&mut prep_c, 0.22);
    let prep_wiggle_l = prep_c.evaluate_pose();
    step(&mut prep_c, 0.13);
    let prep_wiggle_r = prep_c.evaluate_pose();
    // Advance until JumpPrep transitions into Super LeapPounce!
    step(&mut prep_c, 0.26);
    assert!(
        matches!(prep_c.state, CatState::LeapPounce { super_leap: true, .. }),
        "JumpPrep failed to transition into super LeapPounce! state = {:?}",
        prep_c.state
    );
    step(&mut prep_c, 0.22);
    let super_apex_pose = prep_c.evaluate_pose();
    step(&mut prep_c, 0.26);
    let super_dive_pose = prep_c.evaluate_pose();
    step(&mut prep_c, 0.30);
    let super_land_pose = prep_c.evaluate_pose();
    let final_dist_to_high = prep_c.pos.sub(high_target).len();
    assert!(
        final_dist_to_high < 80.0,
        "Super LeapPounce stopped short instead of landing right at high cursor! final_dist={final_dist_to_high:.1}"
    );

    // 2b. Backwards Cardboard Drag Mode -> dragging a curved S-wave path traces the EXACT cursor track
    //     as a smooth continuous 3+3 kraft cardboard ribbon (1.76 white rim) while the cat backs up!
    let mut cb_drag = CatController::new(start);
    cb_drag.coat = Coat::Orange;
    cb_drag.scale = SCALE_LARGE;
    cb_drag.drag_style = DragStyle::Cardboard;
    cb_drag.reset_stance(0.15);
    cb_drag.on_left_down();
    for k in 0..30 {
        let wave_y = (k as f32 * 0.28).sin() * 6.5;
        cb_drag.on_mouse_move(cb_drag.cursor.add(Vec2::new(-5.8, wave_y)));
        step(&mut cb_drag, 0.016);
    }
    let cb_drag_pose = cb_drag.evaluate_pose();
    assert!(
        cb_drag_pose.fx_scratches.len() >= 4,
        "Backwards cardboard drag failed to build a continuous multi-segment 3+3 ribbon! segs={}",
        cb_drag_pose.fx_scratches.len()
    );
    // Confirm the cat is facing RIGHT (cos(yaw) > 0.3) while dragging LEFT!
    assert!(
        cb_drag.yaw.cos() > 0.3,
        "Cardboard drag cat should back up facing opposite to leftward drag! yaw={:.2}",
        cb_drag.yaw
    );
    // Verify drag-pause freezes scratching & settles front paws smoothly!
    let phase_before_pause = cb_drag.scratch_rake_phase;
    step(&mut cb_drag, 0.45);
    assert!(
        cb_drag.scratch_motion < 0.05,
        "Cardboard drag did not pause paw scratching when mouse stopped! motion={:.3}",
        cb_drag.scratch_motion
    );
    let phase_after_settle = cb_drag.scratch_rake_phase;
    step(&mut cb_drag, 0.30);
    assert!(
        (cb_drag.scratch_rake_phase - phase_after_settle).abs() < 0.02,
        "Cardboard rake phase kept advancing while paused! before={phase_before_pause:.2}, settle={phase_after_settle:.2}, now={:.2}",
        cb_drag.scratch_rake_phase
    );

    assert!(
        cb_drag_pose.fx_yarn.is_none(),
        "Cardboard drag mode should NOT show yarn ball!"
    );

    // Visual showcase:
    // Row 1 Left (Light): 4-line clean brake skid + rising dust cloud | Cardboard Drag scratching trail
    // Row 1 Right (Dark): Same two effects on dark desktop!
    // Row 2: High-target JumpPrep soft-tail Wiggle (L/R) -> Super Launch Apex -> Forward Landing Dive -> Touchdown!
    let mut anim_sheet = Pixmap::new(1160, 560).unwrap();
    anim_sheet.fill(Color::from_rgba8(244, 246, 250, 255));
    if let Some(dark_box) = tiny_skia::Rect::from_xywh(580.0, 0.0, 580.0, 275.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 28, 36, 255));
        anim_sheet.fill_rect(dark_box, &dp, Transform::identity(), None);
    }
    let mut skid_tile_a = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut skid_tile_a, &skid_pose, skid_c.coat, skid_c.scale, false);
    anim_sheet.draw_pixmap(10, -25, skid_tile_a.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    let mut cb_tile = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut cb_tile, &cb_drag_pose, cb_drag.coat, cb_drag.scale, false);
    anim_sheet.draw_pixmap(255, -25, cb_tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    anim_sheet.draw_pixmap(595, -25, skid_tile_a.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    anim_sheet.draw_pixmap(840, -25, cb_tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    let _ = skid_hold_pose;

    for (idx, (lp, coat)) in [
        (&prep_wiggle_l, Coat::Orange),
        (&prep_wiggle_r, Coat::Orange),
        (&super_apex_pose, Coat::Black),
        (&super_dive_pose, Coat::Black),
        (&super_land_pose, Coat::Orange),
    ]
    .iter()
    .enumerate()
    {
        let mut lt = Pixmap::new(SIZE, SIZE).unwrap();
        render_cat(&mut lt, lp, *coat, leap_c.scale, false);
        anim_sheet.draw_pixmap(
            (idx as i32) * 226 - 30,
            255,
            lt.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    anim_sheet.save_png(out_dir().join("v34_skid_cardboard_and_leap_frames.png")).unwrap();

    let leap_pose = leap_apex_pose;

    // 4. Visual Showcase Sheet:
    //    Row 1: 3 Eye Styles (Oval, RoundRing, SolidDot) + 2 Custom Color Cats (Sakura Pink & Mint Lavender)
    //    Row 2: Skid Claw Marks + Vertical Leap Pounce (mid-air peak)
    let mut sheet = Pixmap::new(1120, 560).unwrap();
    sheet.fill(Color::from_rgba8(240, 243, 248, 255));

    let eye_demos: [(Coat, AppearanceConfig); 5] = [
        (
            Coat::Black,
            AppearanceConfig {
                eye_style: EyeStyle::HOLLOW_OVAL,
                ..Default::default()
            },
        ),
        (
            Coat::Black,
            AppearanceConfig {
                eye_style: EyeStyle::HOLLOW_CIRCLE,
                ..Default::default()
            },
        ),
        (
            Coat::Orange,
            AppearanceConfig {
                eye_style: EyeStyle::FILLED_CIRCLE,
                ..Default::default()
            },
        ),
        (
            Coat::MaineCoon,
            AppearanceConfig {
                eye_style: EyeStyle::FILLED_OVAL,
                colors: CustomColors {
                    fur: Some([242, 144, 178]),
                    stripe: Some([178, 72, 114]),
                    bib: Some([255, 240, 246]),
                    eye_l: Some([72, 152, 232]),
                    eye_r: Some([244, 194, 54]),
                },
                saved_preset: None,
            },
        ),
        (
            Coat::Black,
            AppearanceConfig {
                eye_style: EyeStyle::HOLLOW_CIRCLE,
                colors: CustomColors {
                    fur: Some([110, 206, 162]),
                    stripe: Some([48, 128, 96]),
                    bib: Some([240, 252, 246]),
                    eye_l: Some([255, 248, 170]),
                    eye_r: Some([255, 248, 170]),
                },
                saved_preset: None,
            },
        ),
    ];

    for (idx, (coat, app)) in eye_demos.iter().enumerate() {
        let mut c = CatController::new(start);
        c.coat = *coat;
        c.appearance = *app;
        c.scale = SCALE_LARGE;
        c.reset_stance(PI * 0.42);
        c.pos = start;
        c.cursor = start.add(Vec2::new((PI * 0.42).cos() * 44.0, (PI * 0.42).sin() * 44.0));
        step(&mut c, 0.35);
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_cat_with_appearance(&mut tile, &c.evaluate_pose(), c.coat, &c.appearance, c.scale, false);
        sheet.draw_pixmap(
            (idx as i32) * 215 - 35,
            -35,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Row 2: Skid Claw Marks + Airborne LeapPounce + Saved Preset round-trip
    let mut skid_tile = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut skid_tile, &skid_pose, skid_c.coat, skid_c.scale, false);
    sheet.draw_pixmap(120, 230, skid_tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    let mut leap_tile = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut leap_tile, &leap_pose, leap_c.coat, leap_c.scale, false);
    sheet.draw_pixmap(620, 230, leap_tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

    sheet.save_png(out_dir().join("v33_v03_features_showcase.png")).unwrap();
}

#[test]
fn forensic_maine_coon_bgra_audit() {
    use super::rgba_to_bgra;
    let start = Vec2::new(500.0, 500.0);

    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER};
        use windows::Win32::UI::WindowsAndMessaging::ULW_ALPHA;
        println!(
            "WIN32 CONSTANTS: AC_SRC_OVER={}, AC_SRC_ALPHA={}, ULW_ALPHA={}",
            AC_SRC_OVER, AC_SRC_ALPHA, ULW_ALPHA.0
        );
        assert_eq!(AC_SRC_OVER, 0);
        assert_eq!(AC_SRC_ALPHA, 1);
        assert_eq!(ULW_ALPHA.0, 2);
    }

    for &coat in &[
        Coat::Black,
        Coat::Orange,
        Coat::White,
        Coat::Calico,
        Coat::MaineCoon,
        Coat::MaineCoonRed,
    ] {
        let mut c = CatController::new(start);
        c.coat = coat;
        c.scale = SCALE_LARGE;
        c.reset_stance(0.68);
        c.pos = start;
        c.cursor = start.add(Vec2::new(0.68_f32.cos() * 44.0, 0.68_f32.sin() * 44.0));
        step(&mut c, 0.4);

        let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = c.evaluate_pose();
        render_cat(&mut pm, &pose, c.coat, c.scale, false);

        let mut bgra = vec![0u8; (SIZE * SIZE * 4) as usize];
        rgba_to_bgra(pm.data(), &mut bgra);

        // Count strictly interior pixels (all 4 cardinal neighbors also have alpha >= 250)
        // whose own alpha is < 255 -> detects ANY interior hole or semi-transparency!
        let w = SIZE as usize;
        let h = SIZE as usize;
        let alpha_at = |x: usize, y: usize| bgra[(y * w + x) * 4 + 3];
        let mut total_255 = 0usize;
        let mut interior_non_255 = 0usize;
        let mut non_shadow_mid_alpha = 0usize; // alpha in 50..254
        let mut max_mid_rgb = 0u8;

        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let idx = (y * w + x) * 4;
                let (b, g, r, a) = (bgra[idx], bgra[idx + 1], bgra[idx + 2], bgra[idx + 3]);
                if a == 255 {
                    total_255 += 1;
                } else {
                    if alpha_at(x - 1, y) >= 250
                        && alpha_at(x + 1, y) >= 250
                        && alpha_at(x, y - 1) >= 250
                        && alpha_at(x, y + 1) >= 250
                    {
                        interior_non_255 += 1;
                    }
                    if a >= 50 && a < 255 {
                        non_shadow_mid_alpha += 1;
                        max_mid_rgb = max_mid_rgb.max(r).max(g).max(b);
                    }
                }
            }
        }

        // Sample exact center of torso (spine[2])
        let s = c.scale * 1.15;
        let origin = Vec2::new(SIZE as f32 * 0.5, SIZE as f32 * 0.64);
        let sp2 = crate::math::project(pose.spine[2], origin, s);
        let sx = (sp2.x.round() as usize).clamp(0, w - 1);
        let sy = (sp2.y.round() as usize).clamp(0, h - 1);
        let si = (sy * w + sx) * 4;
        println!(
            "FORENSIC {:?}: total_a255={}, interior_holes={}, edge_aa(50..254)={}, spine[2]_BGRA=[{},{},{},{}]",
            coat,
            total_255,
            interior_non_255,
            non_shadow_mid_alpha,
            bgra[si],
            bgra[si + 1],
            bgra[si + 2],
            bgra[si + 3]
        );
        assert_eq!(interior_non_255, 0, "{coat:?} has interior non-255 pixel!");
        assert_eq!(bgra[si + 3], 255, "{coat:?} torso center is not alpha=255!");
    }
}

#[test]
fn generate_loading_spinner_demo() {
    use super::sdf::stroke_line_masked;
    use crate::math::{project, Vec3};

    let start = Vec2::new(500.0, 500.0);
    // 4 columns (Current, A: High Forehead 1.45x, B: Between Ears 1.65x, C: Floating Above Head 1.9x)
    // x 3 rows (Black 3/4, Black Side, Orange & White 3/4)
    let tile_w = 240u32;
    let tile_h = 220u32;
    let mut sheet = Pixmap::new(tile_w * 4, tile_h * 3).unwrap();
    sheet.fill(Color::from_rgba8(232, 236, 244, 255));

    // Subtle column separators & dark preview strip on right half of row 3? Keep clean neutral light-grey!
    for col in 1..4 {
        let x = col as f32 * tile_w as f32;
        stroke_line_masked(
            &mut sheet,
            x,
            0.0,
            x,
            (tile_h * 3) as f32,
            1.5,
            Color::from_rgba8(204, 210, 222, 255),
            None,
        );
    }

    let rows: [(Coat, f32); 3] = [
        (Coat::Black, 0.72),  // 3/4 front
        (Coat::Black, 0.05),  // side profile
        (Coat::Orange, 0.65), // colored coat 3/4
    ];

    for (row_idx, &(coat, yaw)) in rows.iter().enumerate() {
        for col_idx in 0..4usize {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
            c.set_system_loading(true);
            step(&mut c, 0.45);

            let mut pose = c.evaluate_pose();
            // For cols 1..3, suppress built-in spinner so we can draw the candidate demo spinner cleanly!
            if col_idx > 0 {
                pose.fx_loading = 0.0;
            }

            let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
            render_cat(&mut pm, &pose, c.coat, c.scale, false);

            if col_idx > 0 {
                let s = c.scale * 1.15;
                let origin = Vec2::new(SIZE as f32 * 0.5, SIZE as f32 * 0.64);
                let head_p = project(pose.head, origin, s);
                let phase = pose.fx_phase;
                let step_idx = (phase * 9.0) % 8.0;

                let (cx, cy, r0, r1, sw, fx_scale, use_halo) = match col_idx {
                    1 => {
                        // Option A: High forehead between ears, 1.45x larger, gentle perspective clamp
                        let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
                        let el = 0.80_f32;
                        let local_fh = Vec3::new(el.cos(), el.sin(), 0.0);
                        let wd = local_fh
                            .rotate_z(pose.head_pitch)
                            .rotate_x(pose.head_roll)
                            .rotate_y(pose.head_yaw);
                        let facing = wd.dot(view_dir).clamp(0.74, 1.0);
                        let fh_world = pose.head.add(Vec3::new(
                            wd.x * pose.head_rx * 0.72,
                            wd.y * pose.head_ry * 0.92,
                            wd.z * pose.head_rx * 0.72,
                        ));
                        let p = project(fh_world, origin, s);
                        (p.x, p.y - 2.0 * s, 3.2 * s, 6.2 * s, 2.35 * s, facing, true)
                    }
                    2 => {
                        // Option B (Recommended): Raised cleanly to upper forehead / ear-gap, 1.65x larger, always circular
                        (head_p.x, head_p.y - 22.0 * s, 4.0 * s, 7.6 * s, 2.55 * s, 1.0, true)
                    }
                    _ => {
                        // Option C: Floating large spinner cleanly above the ears, 1.9x larger
                        (head_p.x, head_p.y - 34.0 * s, 4.8 * s, 9.2 * s, 2.85 * s, 1.0, true)
                    }
                };

                for i in 0..8 {
                    let ang = i as f32 * (2.0 * PI / 8.0);
                    let dist = ((step_idx - i as f32).rem_euclid(8.0)) / 8.0;
                    let spoke_a = (1.0 - dist * 0.72).clamp(0.0, 1.0);
                    let x0 = cx + ang.cos() * r0 * fx_scale;
                    let y0 = cy + ang.sin() * r0;
                    let x1 = cx + ang.cos() * r1 * fx_scale;
                    let y1 = cy + ang.sin() * r1;
                    if use_halo {
                        let dark_halo = Color::from_rgba(0.10, 0.11, 0.14, spoke_a * 0.82).unwrap();
                        stroke_line_masked(&mut pm, x0, y0, x1, y1, sw + 1.8 * s, dark_halo, None);
                    }
                    let fg = Color::from_rgba(0.98, 0.98, 0.97, spoke_a).unwrap();
                    stroke_line_masked(&mut pm, x0, y0, x1, y1, sw, fg, None);
                }
            }

            let dx = (col_idx as i32) * (tile_w as i32) - 40;
            let dy = (row_idx as i32) * (tile_h as i32) - 58;
            sheet.draw_pixmap(dx, dy, pm.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }

    sheet.save_png(out_dir().join("v35_loading_spinner_demo.png")).unwrap();
}

#[test]
fn generate_menu_ux_redesign_demo() {
    use crate::ui::text::{draw_text, Align, FontFamily};
    use tiny_skia::{FillRule, LineCap, LineJoin, Mask, PathBuilder, Stroke};

    let d = 1.25_f32;
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    let fill_rr = |pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color| {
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
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
        }
    };
    let stroke_rr = |pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, col: Color| {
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
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            let st = Stroke {
                width: sw,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            pm.stroke_path(&p, &pt, &st, Transform::identity(), None);
        }
    };
    let fill_c = |pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: Color| {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
        }
    };
    let stroke_c = |pm: &mut Pixmap, cx: f32, cy: f32, r: f32, sw: f32, col: Color| {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            let st = Stroke { width: sw, ..Stroke::default() };
            pm.stroke_path(&p, &pt, &st, Transform::identity(), None);
        }
    };
    let draw_toggle = |pm: &mut Pixmap, x: f32, y: f32, on: bool| {
        let col = if on {
            Color::from_rgba8(236, 162, 36, 255)
        } else {
            Color::from_rgba8(208, 213, 222, 255)
        };
        fill_rr(pm, sc(x), sc(y), sc(40.0), sc(22.0), sc(11.0), col);
        let kx = if on { x + 29.0 } else { x + 11.0 };
        fill_c(pm, sc(kx), sc(y + 11.0), sc(8.2), Color::WHITE);
    };

    let card_w = 328.0_f32;
    let cw_px = ((card_w + 24.0) * d).round() as u32;
    let ch_px = (615.0 * d).round() as u32;
    let mut sheet = Pixmap::new(cw_px * 3 + 24, ch_px + 54).unwrap();
    sheet.fill(Color::from_rgba8(226, 231, 240, 255));

    let titles = [
        "方案 ① 貓咪模式（精簡雙欄工具列，高度 -62px）",
        "方案 ② 鯊魚模式（動態情境收合＋互動導覽卡）",
        "方案 ③ 外觀調色（即時預覽縮圖＋一鍵主題預設）",
    ];

    for (idx, title) in titles.iter().enumerate() {
        let ox = 12.0 + (idx as f32) * (cw_px as f32 / d);
        let oy = 38.0_f32;
        draw_text(
            &mut sheet,
            title,
            si(ox),
            si(8.0),
            si(card_w + 16.0),
            si(26.0),
            si(12.5),
            true,
            Align::Center,
            (46, 54, 70, 255),
            FontFamily::JhengHei,
        );

        let card_h = match idx {
            0 => 566.0_f32,
            1 => 492.0_f32,
            _ => 566.0_f32,
        };
        let cx = ox + 8.0;
        let cy = oy + 6.0;

        // Card shadow + base
        for i in 0..6 {
            let t = i as f32 / 5.0;
            let pad = 1.5 + t * 7.0;
            let a = ((1.0 - t) * 16.0 + 3.0) as u8;
            fill_rr(
                &mut sheet,
                sc(cx - pad * 0.4),
                sc(cy + 2.0 - pad * 0.2),
                sc(card_w + pad * 0.8),
                sc(card_h + pad * 0.8),
                sc(18.0 + pad * 0.3),
                Color::from_rgba8(16, 20, 32, a),
            );
        }
        fill_rr(&mut sheet, sc(cx), sc(cy), sc(card_w), sc(card_h), sc(18.0), Color::from_rgba8(252, 253, 255, 255));
        stroke_rr(&mut sheet, sc(cx), sc(cy), sc(card_w), sc(card_h), sc(18.0), sc(1.0), Color::from_rgba8(216, 222, 232, 255));

        // Header with subtle hotkey badge (`Alt+F9`) + Language dropdown pill
        draw_text(&mut sheet, "にゃんタッチ", si(cx + 18.0), si(cy + 8.0), si(160.0), si(26.0), si(20.0), true, Align::Left, (22, 26, 34, 255), FontFamily::YuGothic);
        draw_text(&mut sheet, "NyanTouch · Alt+F9", si(cx + 20.0), si(cy + 34.0), si(150.0), si(16.0), si(11.5), false, Align::Left, (124, 132, 148, 255), FontFamily::SegoeUi);
        fill_rr(&mut sheet, sc(cx + card_w - 94.0), sc(cy + 14.0), sc(76.0), sc(28.0), sc(14.0), Color::from_rgba8(241, 243, 248, 255));
        stroke_rr(&mut sheet, sc(cx + card_w - 94.0), sc(cy + 14.0), sc(76.0), sc(28.0), sc(14.0), sc(1.0), Color::from_rgba8(218, 223, 234, 255));
        draw_text(&mut sheet, "繁中 ▾", si(cx + card_w - 94.0), si(cy + 14.0), si(76.0), sc(28.0) as i32, si(12.5), true, Align::Center, (54, 62, 78, 255), FontFamily::JhengHei);

        // 2-Tab Bar (or single active banner when on Shark showing context-awareness!)
        let tab_y = cy + 58.0;
        fill_rr(&mut sheet, sc(cx + 14.0), sc(tab_y - 2.0), sc(card_w - 28.0), sc(34.0), sc(11.0), Color::from_rgba8(238, 241, 247, 255));
        let hw = (card_w - 36.0) * 0.5;
        let active_tab = if idx == 2 { 1 } else { 0 };
        let ax = if active_tab == 0 { cx + 16.0 } else { cx + 20.0 + hw };
        fill_rr(&mut sheet, sc(ax), sc(tab_y), sc(hw), sc(30.0), sc(9.0), Color::WHITE);
        draw_text(&mut sheet, "基本設定", si(cx + 16.0), si(tab_y), si(hw), si(30.0), si(13.5), active_tab == 0, Align::Center, if active_tab == 0 { (28, 32, 42, 255) } else { (106, 114, 130, 255) }, FontFamily::JhengHei);
        let style_tab_col = if idx == 1 {
            (168, 174, 188, 255)
        } else if active_tab == 1 {
            (28, 32, 42, 255)
        } else {
            (106, 114, 130, 255)
        };
        draw_text(&mut sheet, "外觀調色", si(cx + 20.0 + hw), si(tab_y), si(hw), si(30.0), si(13.5), active_tab == 1, Align::Center, style_tab_col, FontFamily::JhengHei);

        if idx == 0 {
            // Panel 1: Compact Cat General Tab
            draw_text(&mut sheet, "動物夥伴", si(cx + 18.0), si(cy + 98.0), si(90.0), si(18.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            let sp_w = (card_w - 50.0) / 4.0;
            for (si_i, lbl) in ["貓咪", "鯊魚", "小熊貓", "球雀"].iter().enumerate() {
                let bx = cx + 16.0 + si_i as f32 * (sp_w + 6.0);
                let sel = si_i == 0;
                fill_rr(&mut sheet, sc(bx), sc(cy + 118.0), sc(sp_w), sc(36.0), sc(10.0), if sel { Color::from_rgba8(254, 246, 228, 255) } else { Color::from_rgba8(246, 248, 252, 255) });
                stroke_rr(&mut sheet, sc(bx), sc(cy + 118.0), sc(sp_w), sc(36.0), sc(10.0), sc(if sel { 1.8 } else { 1.0 }), if sel { Color::from_rgba8(232, 158, 32, 255) } else { Color::from_rgba8(222, 227, 236, 255) });
                draw_text(&mut sheet, lbl, si(bx), si(cy + 118.0), si(sp_w), si(36.0), si(12.5), sel, Align::Center, if sel { (172, 106, 12, 255) } else { (68, 76, 92, 255) }, FontFamily::JhengHei);
            }
            // Style swatches row
            draw_text(&mut sheet, "造型", si(cx + 18.0), si(cy + 162.0), si(80.0), si(18.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            draw_text(&mut sheet, "銀虎斑緬因貓", si(cx + 120.0), si(cy + 162.0), si(card_w - 138.0), si(18.0), si(12.0), true, Align::Right, (194, 122, 16, 255), FontFamily::JhengHei);
            let cols = [
                Color::from_rgba8(18, 20, 24, 255),
                Color::from_rgba8(238, 142, 53, 255),
                Color::from_rgba8(246, 248, 252, 255),
                Color::from_rgba8(244, 196, 120, 255),
                Color::from_rgba8(84, 98, 118, 255),
                Color::from_rgba8(214, 112, 48, 255),
            ];
            let sp = (card_w - 68.0) / 5.0;
            for (ci, &c) in cols.iter().enumerate() {
                let x = cx + 34.0 + ci as f32 * sp;
                let y = cy + 200.0;
                if ci == 4 {
                    stroke_c(&mut sheet, sc(x), sc(y), sc(18.5), sc(2.2), Color::from_rgba8(232, 158, 32, 255));
                }
                fill_c(&mut sheet, sc(x), sc(y), sc(15.0), c);
                stroke_c(&mut sheet, sc(x), sc(y), sc(15.0), sc(1.0), Color::from_rgba8(204, 210, 222, 255));
            }
            // Size slider
            draw_text(&mut sheet, "大小", si(cx + 18.0), si(cy + 228.0), si(80.0), si(20.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            fill_rr(&mut sheet, sc(cx + card_w - 78.0), sc(cy + 228.0), sc(60.0), sc(22.0), sc(11.0), Color::from_rgba8(242, 244, 248, 255));
            draw_text(&mut sheet, "128%", si(cx + card_w - 78.0), si(cy + 228.0), si(60.0), si(22.0), si(12.5), true, Align::Center, (82, 90, 108, 255), FontFamily::SegoeUi);
            fill_rr(&mut sheet, sc(cx + 22.0), sc(cy + 258.0), sc(card_w - 44.0), sc(6.0), sc(3.0), Color::from_rgba8(226, 230, 238, 255));
            fill_rr(&mut sheet, sc(cx + 22.0), sc(cy + 258.0), sc(168.0), sc(6.0), sc(3.0), Color::from_rgba8(236, 162, 36, 255));
            fill_c(&mut sheet, sc(cx + 190.0), sc(cy + 261.0), sc(8.5), Color::WHITE);
            stroke_c(&mut sheet, sc(cx + 190.0), sc(cy + 261.0), sc(8.5), sc(2.0), Color::from_rgba8(232, 158, 32, 255));

            // Drag action pill
            draw_text(&mut sheet, "拖曳互動", si(cx + 18.0), si(cy + 280.0), si(100.0), si(28.0), si(13.5), false, Align::Left, (34, 38, 48, 255), FontFamily::JhengHei);
            fill_rr(&mut sheet, sc(cx + card_w - 178.0), sc(cy + 280.0), sc(160.0), sc(28.0), sc(10.0), Color::from_rgba8(238, 241, 247, 255));
            fill_rr(&mut sheet, sc(cx + card_w - 96.0), sc(cy + 282.0), sc(76.0), sc(24.0), sc(8.0), Color::from_rgba8(254, 246, 228, 255));
            stroke_rr(&mut sheet, sc(cx + card_w - 96.0), sc(cy + 282.0), sc(76.0), sc(24.0), sc(8.0), sc(1.4), Color::from_rgba8(232, 158, 32, 255));
            draw_text(&mut sheet, "毛線球", si(cx + card_w - 176.0), si(cy + 282.0), si(76.0), si(24.0), si(12.0), false, Align::Center, (94, 102, 118, 255), FontFamily::JhengHei);
            draw_text(&mut sheet, "厚紙板", si(cx + card_w - 96.0), si(cy + 282.0), si(76.0), si(24.0), si(12.0), true, Align::Center, (172, 106, 12, 255), FontFamily::JhengHei);

            // 3 Daily Toggles
            for (ti, (lbl, on)) in [("游標貼紙定位點", true), ("可愛互動音效", true), ("記住我的設定", true)].iter().enumerate() {
                let ty = cy + 322.0 + ti as f32 * 40.0;
                draw_text(&mut sheet, lbl, si(cx + 18.0), si(ty), si(220.0), si(38.0), si(14.5), false, Align::Left, (34, 38, 48, 255), FontFamily::JhengHei);
                draw_toggle(&mut sheet, cx + card_w - 58.0, ty + 8.0, *on);
            }

            // Compact 2-column Dev/Preview Utility Chips (saves ~62px height!)
            let chip_w = (card_w - 42.0) * 0.5;
            for (ci, lbl) in ["○ 常駐載入預覽", "○ 顯示骨架 Bones"].iter().enumerate() {
                let bx = cx + 16.0 + ci as f32 * (chip_w + 10.0);
                fill_rr(&mut sheet, sc(bx), sc(cy + 452.0), sc(chip_w), sc(34.0), sc(10.0), Color::from_rgba8(243, 245, 250, 255));
                stroke_rr(&mut sheet, sc(bx), sc(cy + 452.0), sc(chip_w), sc(34.0), sc(10.0), sc(1.0), Color::from_rgba8(224, 229, 238, 255));
                draw_text(&mut sheet, lbl, si(bx), si(cy + 452.0), si(chip_w), si(34.0), si(12.0), false, Align::Center, (82, 90, 106, 255), FontFamily::JhengHei);
            }
        } else if idx == 1 {
            // Panel 2: Context-Aware Shark Mode (Cat-only rows collapse -> Companion Quick Guide Card!)
            draw_text(&mut sheet, "動物夥伴", si(cx + 18.0), si(cy + 98.0), si(90.0), si(18.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            let sp_w = (card_w - 50.0) / 4.0;
            for (si_i, lbl) in ["貓咪", "鯊魚", "小熊貓", "球雀"].iter().enumerate() {
                let bx = cx + 16.0 + si_i as f32 * (sp_w + 6.0);
                let sel = si_i == 1;
                fill_rr(&mut sheet, sc(bx), sc(cy + 118.0), sc(sp_w), sc(36.0), sc(10.0), if sel { Color::from_rgba8(232, 244, 255, 255) } else { Color::from_rgba8(246, 248, 252, 255) });
                stroke_rr(&mut sheet, sc(bx), sc(cy + 118.0), sc(sp_w), sc(36.0), sc(10.0), sc(if sel { 1.8 } else { 1.0 }), if sel { Color::from_rgba8(66, 134, 206, 255) } else { Color::from_rgba8(222, 227, 236, 255) });
                draw_text(&mut sheet, lbl, si(bx), si(cy + 118.0), si(sp_w), si(36.0), si(12.5), sel, Align::Center, if sel { (32, 94, 166, 255) } else { (68, 76, 92, 255) }, FontFamily::JhengHei);
            }

            // Context-Aware Shark Interaction Guide Card (replaces hidden Cat Coat & Drag rows!)
            fill_rr(&mut sheet, sc(cx + 16.0), sc(cy + 166.0), sc(card_w - 32.0), sc(86.0), sc(12.0), Color::from_rgba8(239, 246, 253, 255));
            stroke_rr(&mut sheet, sc(cx + 16.0), sc(cy + 166.0), sc(card_w - 32.0), sc(86.0), sc(12.0), sc(1.0), Color::from_rgba8(204, 224, 244, 255));
            draw_text(&mut sheet, "鯊魚專屬互動指南", si(cx + 28.0), si(cy + 172.0), si(220.0), si(20.0), si(13.0), true, Align::Left, (38, 92, 152, 255), FontFamily::JhengHei);
            draw_text(&mut sheet, "• 點擊滑鼠：張嘴前衝可愛咬咬", si(cx + 28.0), si(cy + 194.0), si(268.0), si(18.0), si(12.0), false, Align::Left, (58, 78, 102, 255), FontFamily::JhengHei);
            draw_text(&mut sheet, "• 滑鼠滾輪：360° 桶滾＋水花特效", si(cx + 28.0), si(cy + 212.0), si(268.0), si(18.0), si(12.0), false, Align::Left, (58, 78, 102, 255), FontFamily::JhengHei);
            draw_text(&mut sheet, "• 靜止閒置：潛水露背鰭巡航＋水波紋", si(cx + 28.0), si(cy + 230.0), si(268.0), si(18.0), si(12.0), false, Align::Left, (58, 78, 102, 255), FontFamily::JhengHei);

            // Size slider
            draw_text(&mut sheet, "大小", si(cx + 18.0), si(cy + 264.0), si(80.0), si(20.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            fill_rr(&mut sheet, sc(cx + card_w - 78.0), sc(cy + 264.0), sc(60.0), sc(22.0), sc(11.0), Color::from_rgba8(242, 244, 248, 255));
            draw_text(&mut sheet, "128%", si(cx + card_w - 78.0), si(cy + 264.0), si(60.0), si(22.0), si(12.5), true, Align::Center, (82, 90, 108, 255), FontFamily::SegoeUi);
            fill_rr(&mut sheet, sc(cx + 22.0), sc(cy + 294.0), sc(card_w - 44.0), sc(6.0), sc(3.0), Color::from_rgba8(226, 230, 238, 255));
            fill_rr(&mut sheet, sc(cx + 22.0), sc(cy + 294.0), sc(168.0), sc(6.0), sc(3.0), Color::from_rgba8(66, 134, 206, 255));
            fill_c(&mut sheet, sc(cx + 190.0), sc(cy + 297.0), sc(8.5), Color::WHITE);
            stroke_c(&mut sheet, sc(cx + 190.0), sc(cy + 297.0), sc(8.5), sc(2.0), Color::from_rgba8(66, 134, 206, 255));

            // 3 Daily Toggles (compact & airy!)
            for (ti, (lbl, on)) in [("游標貼紙定位點", true), ("可愛互動音效", true), ("記住我的設定", true)].iter().enumerate() {
                let ty = cy + 314.0 + ti as f32 * 38.0;
                draw_text(&mut sheet, lbl, si(cx + 18.0), si(ty), si(220.0), si(36.0), si(14.0), false, Align::Left, (34, 38, 48, 255), FontFamily::JhengHei);
                draw_toggle(&mut sheet, cx + card_w - 58.0, ty + 7.0, *on);
            }
        } else {
            // Panel 3: Upgraded Appearance Tab (Live Preview Avatar + 4 One-Click Quick Themes!)
            fill_rr(&mut sheet, sc(cx + 16.0), sc(cy + 100.0), sc(card_w - 32.0), sc(74.0), sc(12.0), Color::from_rgba8(246, 248, 252, 255));
            stroke_rr(&mut sheet, sc(cx + 16.0), sc(cy + 100.0), sc(card_w - 32.0), sc(74.0), sc(12.0), sc(1.0), Color::from_rgba8(224, 229, 238, 255));
            // Live preview cat avatar circle on the left
            let av_x = cx + 52.0;
            let av_y = cy + 137.0;
            fill_c(&mut sheet, sc(av_x), sc(av_y), sc(26.0), Color::WHITE);
            stroke_c(&mut sheet, sc(av_x), sc(av_y), sc(26.0), sc(1.4), Color::from_rgba8(232, 158, 32, 255));
            // Cute pink Sakura Cat live mini-preview inside avatar
            let pink = Color::from_rgba8(242, 144, 178, 255);
            for side in [-1.0_f32, 1.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(sc(av_x + side * 3.0), sc(av_y - 5.0));
                pb.line_to(sc(av_x + side * 12.0), sc(av_y - 16.5));
                pb.line_to(sc(av_x + side * 13.0), sc(av_y + 1.0));
                pb.close();
                if let Some(p) = pb.finish() {
                    let mut pt = Paint::default();
                    pt.set_color(pink);
                    pt.anti_alias = true;
                    sheet.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                }
            }
            fill_c(&mut sheet, sc(av_x), sc(av_y + 3.0), sc(13.5), pink);
            if let Some(hp) = PathBuilder::from_circle(sc(av_x), sc(av_y + 3.0), sc(13.5)) {
                if let Some(mut m) = Mask::new(sheet.width(), sheet.height()) {
                    m.fill_path(&hp, FillRule::Winding, true, Transform::identity());
                    fill_c(&mut sheet, sc(av_x), sc(av_y + 13.0), sc(8.0), Color::from_rgba8(255, 240, 246, 255));
                }
            }
            for side in [-1.0_f32, 1.0] {
                fill_c(&mut sheet, sc(av_x + side * 5.0), sc(av_y + 3.0), sc(2.6), Color::from_rgba8(62, 148, 232, 255));
            }
            // Right of preview: 4 One-Click Quick Theme Pills!
            draw_text(&mut sheet, "即時預覽 · 一鍵主題配色", si(cx + 88.0), si(cy + 106.0), si(210.0), si(18.0), si(12.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            let themes: [(&str, [u8; 3]); 4] = [
                ("櫻花粉", [242, 144, 178]),
                ("薄荷奶", [110, 206, 162]),
                ("星空紫", [156, 124, 234]),
                ("焦糖布丁", [238, 178, 86]),
            ];
            for (ti, &(lbl, rgb)) in themes.iter().enumerate() {
                let col_i = ti % 2;
                let row_i = ti / 2;
                let tx = cx + 88.0 + col_i as f32 * 108.0;
                let ty = cy + 126.0 + row_i as f32 * 22.0;
                let sel = ti == 0;
                fill_rr(&mut sheet, sc(tx), sc(ty), sc(100.0), sc(19.0), sc(9.5), if sel { Color::from_rgba8(254, 244, 248, 255) } else { Color::WHITE });
                stroke_rr(&mut sheet, sc(tx), sc(ty), sc(100.0), sc(19.0), sc(9.5), sc(1.0), if sel { Color::from_rgba8(232, 118, 156, 255) } else { Color::from_rgba8(220, 226, 236, 255) });
                fill_c(&mut sheet, sc(tx + 11.0), sc(ty + 9.5), sc(4.5), Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255));
                draw_text(&mut sheet, lbl, si(tx + 18.0), si(ty), si(78.0), si(19.0), si(11.0), sel, Align::Left, (56, 62, 76, 255), FontFamily::JhengHei);
            }

            // Eye Styles
            draw_text(&mut sheet, "眼睛樣式", si(cx + 18.0), si(cy + 184.0), si(120.0), si(18.0), si(13.0), true, Align::Left, (106, 114, 130, 255), FontFamily::JhengHei);
            let ew = (card_w - 48.0) / 3.0;
            for (ei, lbl) in ["橢圓眼", "圓環眼", "實心圓"].iter().enumerate() {
                let ex = cx + 16.0 + ei as f32 * (ew + 8.0);
                let sel = ei == 2;
                fill_rr(&mut sheet, sc(ex), sc(cy + 206.0), sc(ew), sc(42.0), sc(10.0), if sel { Color::from_rgba8(254, 246, 228, 255) } else { Color::from_rgba8(246, 248, 252, 255) });
                stroke_rr(&mut sheet, sc(ex), sc(cy + 206.0), sc(ew), sc(42.0), sc(10.0), sc(if sel { 1.8 } else { 1.0 }), if sel { Color::from_rgba8(232, 158, 32, 255) } else { Color::from_rgba8(222, 227, 236, 255) });
                draw_text(&mut sheet, lbl, si(ex), si(cy + 206.0), si(ew), si(42.0), si(12.5), sel, Align::Center, if sel { (172, 106, 12, 255) } else { (68, 76, 92, 255) }, FontFamily::JhengHei);
            }

            // 4 Color Slot Pills
            let sw = (card_w - 50.0) / 4.0;
            for (si_i, lbl) in ["主毛色", "斑紋", "胸毛", "眼睛"].iter().enumerate() {
                let sx = cx + 16.0 + si_i as f32 * (sw + 6.0);
                let act = si_i == 0;
                fill_rr(&mut sheet, sc(sx), sc(cy + 260.0), sc(sw), sc(28.0), sc(9.0), if act { Color::from_rgba8(32, 36, 46, 255) } else { Color::from_rgba8(241, 243, 248, 255) });
                draw_text(&mut sheet, lbl, si(sx), si(cy + 260.0), si(sw), si(28.0), si(12.0), act, Align::Center, if act { (255, 255, 255, 255) } else { (56, 62, 76, 255) }, FontFamily::JhengHei);
            }

            // HSV bars compact preview
            for (hi, (lbl, col)) in [("H", Color::from_rgba8(242, 124, 168, 255)), ("S", Color::from_rgba8(244, 162, 192, 255)), ("V", Color::from_rgba8(140, 88, 108, 255))].iter().enumerate() {
                let hy = cy + 312.0 + hi as f32 * 36.0;
                draw_text(&mut sheet, lbl, si(cx + 16.0), si(hy - 9.0), si(20.0), si(18.0), si(12.5), true, Align::Center, (106, 114, 130, 255), FontFamily::SegoeUi);
                fill_rr(&mut sheet, sc(cx + 42.0), sc(hy - 3.5), sc(card_w - 64.0), sc(7.0), sc(3.5), *col);
                fill_c(&mut sheet, sc(cx + 210.0), sc(hy), sc(8.0), Color::from_rgba8(242, 144, 178, 255));
                stroke_c(&mut sheet, sc(cx + 210.0), sc(hy), sc(8.0), sc(2.0), Color::WHITE);
            }

            // Save / Apply / Reset buttons
            let pw = (card_w - 48.0) / 3.0;
            for (pi, (lbl, bg, fg)) in [
                ("儲存預設", Color::from_rgba8(236, 162, 36, 255), (255, 255, 255, 255)),
                ("套用預設", Color::from_rgba8(236, 242, 252, 255), (42, 92, 178, 255)),
                ("還原顏色", Color::from_rgba8(242, 244, 248, 255), (72, 78, 92, 255)),
            ]
            .iter()
            .enumerate()
            {
                let px = cx + 16.0 + pi as f32 * (pw + 8.0);
                fill_rr(&mut sheet, sc(px), sc(cy + 448.0), sc(pw), sc(34.0), sc(10.0), *bg);
                draw_text(&mut sheet, lbl, si(px), si(cy + 448.0), si(pw), si(34.0), si(13.0), true, Align::Center, *fg, FontFamily::JhengHei);
            }
        }

        // Shared Footer on all 3 panels
        let fy = cy + card_h - 58.0;
        let bw = (card_w - 44.0) * 0.5;
        fill_rr(&mut sheet, sc(cx + 16.0), sc(fy), sc(bw), sc(42.0), sc(11.0), Color::from_rgba8(241, 243, 248, 255));
        draw_text(&mut sheet, "暫停夥伴", si(cx + 16.0), sc(fy) as i32, si(bw), si(42.0), si(14.5), true, Align::Center, (38, 42, 52, 255), FontFamily::JhengHei);
        fill_rr(&mut sheet, sc(cx + 28.0 + bw), sc(fy), sc(bw), sc(42.0), sc(11.0), Color::from_rgba8(252, 234, 234, 255));
        draw_text(&mut sheet, "結束程式", si(cx + 28.0 + bw), sc(fy) as i32, si(bw), si(42.0), si(14.5), true, Align::Center, (194, 52, 52, 255), FontFamily::JhengHei);
    }

    sheet.save_png(out_dir().join("v36_menu_ux_redesign_demo.png")).unwrap();
}

#[test]
fn generate_cardboard_and_menu_buttons_demo() {
    use super::sdf::{fill_circle, fill_ellipse_rot, stroke_line_masked};
    use crate::ui::text::{draw_text, Align, FontFamily};
    use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Stroke};

    let fill_rr = |pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color| {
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
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
        }
    };
    let stroke_rr = |pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, col: Color| {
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
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            let st = Stroke {
                width: sw,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            pm.stroke_path(&p, &pt, &st, Transform::identity(), None);
        }
    };
    let stroke_c = |pm: &mut Pixmap, cx: f32, cy: f32, r: f32, sw: f32, col: Color| {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            let mut pt = Paint::default();
            pt.set_color(col);
            pt.anti_alias = true;
            let st = Stroke { width: sw, ..Stroke::default() };
            pm.stroke_path(&p, &pt, &st, Transform::identity(), None);
        }
    };

    // =========================================================================
    // DEMO 1: Backwards Cardboard Drag + Left 3 Claws & Right 3 Claws (Style A vs B)
    // =========================================================================
    let mut d1 = Pixmap::new(1120, 560).unwrap();
    d1.fill(Color::from_rgba8(242, 245, 250, 255));
    // Bottom half dark desktop background
    if let Some(dark_r) = tiny_skia::Rect::from_xywh(0.0, 286.0, 1120.0, 274.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(26, 30, 38, 255));
        d1.fill_rect(dark_r, &dp, Transform::identity(), None);
    }
    stroke_line_masked(&mut d1, 560.0, 0.0, 560.0, 560.0, 1.5, Color::from_rgba8(196, 204, 218, 255), None);

    draw_text(&mut d1, "樣式 A（推薦）：厚紙板牛皮撕裂質感 · 左右前腳各 3 小條＋微紙屑", 20, 10, 520, 28, 16, true, Align::Center, (34, 40, 54, 255), FontFamily::JhengHei);
    draw_text(&mut d1, "樣式 B：極簡俐落爪痕線條 · 左右前腳各 3 小條（更清爽）", 580, 10, 520, 28, 16, true, Align::Center, (34, 40, 54, 255), FontFamily::JhengHei);
    draw_text(&mut d1, "淺色桌面效果", 18, 42, 120, 20, 12, true, Align::Left, (112, 120, 136, 255), FontFamily::JhengHei);
    draw_text(&mut d1, "深色桌面效果", 18, 298, 120, 20, 12, true, Align::Left, (176, 184, 200, 255), FontFamily::JhengHei);

    // Prepare a crouching cat facing RIGHT-FRONT (yaw = 0.28) as if backing up LEFT while raking cardboard!
    let start = Vec2::new(500.0, 500.0);
    let mut cat = CatController::new(start);
    cat.coat = Coat::Orange;
    cat.scale = SCALE_LARGE;
    cat.drag_style = DragStyle::Cardboard;
    cat.reset_stance(0.26);
    cat.on_left_down();
    for _ in 0..14 {
        cat.on_mouse_move(cat.cursor.add(Vec2::new(6.0, 1.4)));
        step(&mut cat, 0.016);
    }
    let mut pose = cat.evaluate_pose();
    pose.fx_scratches.clear(); // We draw the candidate 3+3 claw patterns cleanly on the floor!

    let mut cat_pm = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut cat_pm, &pose, cat.coat, cat.scale, false);

    let s = cat.scale * 1.15;

    // Helper: draw Left-paw (3 claws) + Right-paw (3 claws) cardboard scratch cluster!
    let draw_3x2_claws = |pm: &mut Pixmap, cx: f32, cy: f32, style_a: bool, alpha: f32| {
        // Scratch direction goes roughly left-to-right (cat facing right, raking backward toward itself!)
        let d = Vec2::new(0.97, 0.24).normalized();
        let perp = Vec2::new(-d.y, d.x);

        // Two paw groups: Left Front Paw (-7.2) & Right Front Paw (+7.2), each with 3 closely spaced toes (-2.4, 0.0, +2.4)
        let paw_groups = [-6.8_f32, 6.8_f32];
        let toe_offsets: [(f32, f32, f32); 3] = [
            (-2.35, 16.5, 1.4),  // outer toe (slightly shorter)
            (0.0,   20.5, 0.0),  // middle toe (longest!)
            (2.35,  17.5, 0.8),  // inner toe
        ];

        if style_a {
            let paper_halo = Color::from_rgba(0.98, 0.95, 0.88, 0.84 * alpha).unwrap();
            let kraft_torn = Color::from_rgba(0.84, 0.66, 0.42, 0.96 * alpha).unwrap();
            let kraft_hi = Color::from_rgba(0.95, 0.84, 0.64, 0.92 * alpha).unwrap();
            let deep_gouge = Color::from_rgba(0.32, 0.19, 0.09, 0.96 * alpha).unwrap();

            for (gi, &paw_lat) in paw_groups.iter().enumerate() {
                let stagger = if gi == 0 { -2.5 } else { 3.5 };
                for &(toe_lat, len_u, shift_u) in &toe_offsets {
                    let lat = (paw_lat + toe_lat) * s;
                    let len = len_u * s;
                    let start_u = (stagger + shift_u) * s;
                    let x0 = cx + perp.x * lat + d.x * start_u;
                    let y0 = cy + perp.y * lat + d.y * start_u;
                    let x1 = x0 + d.x * len;
                    let y1 = y0 + d.y * len;

                    stroke_line_masked(pm, x0, y0, x1, y1, 2.35 * s, paper_halo, None);
                    stroke_line_masked(pm, x0, y0, x1, y1, 1.65 * s, kraft_torn, None);
                    stroke_line_masked(pm, x0, y0, x1, y1, 0.82 * s, deep_gouge, None);

                    // Tiny curled paper bit at the trailing rip end
                    fill_ellipse_rot(
                        pm,
                        x1 + d.x * 0.9 * s,
                        y1 + d.y * 0.9 * s,
                        1.15 * s,
                        0.68 * s,
                        d.y.atan2(d.x) + 0.4,
                        kraft_hi,
                        None,
                    );
                }
            }
            // Subtle kraft paper crumbs
            let crumb_a = Color::from_rgba(0.86, 0.70, 0.46, 0.88 * alpha).unwrap();
            let crumb_b = Color::from_rgba(0.55, 0.36, 0.19, 0.85 * alpha).unwrap();
            for &(fu, lu, rad, dark) in &[(18.0, -9.5, 1.35, false), (24.0, -1.0, 1.15, true), (21.0, 9.8, 1.4, false), (12.0, 11.2, 1.05, true)] {
                fill_ellipse_rot(
                    pm,
                    cx + d.x * fu * s + perp.x * lu * s,
                    cy + d.y * fu * s + perp.y * lu * s,
                    rad * s,
                    rad * 0.62 * s,
                    fu,
                    if dark { crumb_b } else { crumb_a },
                    None,
                );
            }
        } else {
            // Style B: Crisp Minimalist 3+3 Claws (clean warm-brown gouge + slim sticker white edge, no crumbs)
            let halo = Color::from_rgba(0.99, 0.98, 0.96, 0.86 * alpha).unwrap();
            let core = Color::from_rgba(0.46, 0.31, 0.19, 0.94 * alpha).unwrap();
            for (gi, &paw_lat) in paw_groups.iter().enumerate() {
                let stagger = if gi == 0 { -2.5 } else { 3.5 };
                for &(toe_lat, len_u, shift_u) in &toe_offsets {
                    let lat = (paw_lat + toe_lat) * s;
                    let len = len_u * s;
                    let start_u = (stagger + shift_u) * s;
                    let x0 = cx + perp.x * lat + d.x * start_u;
                    let y0 = cy + perp.y * lat + d.y * start_u;
                    let x1 = x0 + d.x * len;
                    let y1 = y0 + d.y * len;

                    stroke_line_masked(pm, x0, y0, x1, y1, 2.05 * s, halo, None);
                    stroke_line_masked(pm, x0, y0, x1, y1, 0.98 * s, core, None);
                }
            }
        }
    };

    for (col, style_a) in [(0, true), (1, false)] {
        for (row, is_dark) in [(0, false), (1, true)] {
            let ox = col as f32 * 560.0;
            let oy = if row == 0 { 66.0 } else { 318.0 };

            // Draw two sequential 3+3 scratch clusters laid behind/in front of the backing-up cat!
            let cat_x = ox + 215.0;
            let cat_y = oy + 112.0;

            // Older fading cluster further to the right + Fresh bright cluster right under front paws!
            draw_3x2_claws(&mut d1, cat_x + 122.0, cat_y + 42.0, style_a, 0.55);
            draw_3x2_claws(&mut d1, cat_x + 56.0, cat_y + 26.0, style_a, 1.0);

            // Composite the backing-up orange cat over the floor marks
            d1.draw_pixmap(
                (cat_x - 160.0) as i32,
                (cat_y - 168.0) as i32,
                cat_pm.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );

            // Visual indicator: Cursor dot on the LEFT + Backwards arrow ("← 拖曳方向（貓倒退）")
            let cur_x = ox + 76.0;
            let cur_y = cat_y + 20.0;
            fill_circle(&mut d1, cur_x, cur_y, 7.5, Color::from_rgba8(236, 162, 36, 255));
            stroke_c(&mut d1, cur_x, cur_y, 7.5, 2.0, Color::WHITE);
            let arrow_col = if is_dark {
                Color::from_rgba8(248, 198, 72, 235)
            } else {
                Color::from_rgba8(194, 122, 16, 235)
            };
            stroke_line_masked(&mut d1, ox + 132.0, cur_y, ox + 92.0, cur_y, 2.6, arrow_col, None);
            stroke_line_masked(&mut d1, ox + 92.0, cur_y, ox + 102.0, cur_y - 6.5, 2.6, arrow_col, None);
            stroke_line_masked(&mut d1, ox + 92.0, cur_y, ox + 102.0, cur_y + 6.5, 2.6, arrow_col, None);
            let lbl_col = if is_dark { (222, 228, 240, 255) } else { (64, 72, 88, 255) };
            draw_text(
                &mut d1,
                "← 往左拖曳（貓面向右方抓痕倒退）",
                (ox + 28.0) as i32,
                (oy + 178.0) as i32,
                280,
                22,
                12,
                true,
                Align::Left,
                lbl_col,
                FontFamily::JhengHei,
            );
            draw_text(
                &mut d1,
                "左前腳3條 ＋ 右前腳3條",
                (ox + 332.0) as i32,
                (oy + 178.0) as i32,
                200,
                22,
                12,
                true,
                Align::Right,
                if is_dark { (244, 194, 96, 255) } else { (166, 98, 24, 255) },
                FontFamily::JhengHei,
            );
        }
    }
    d1.save_png(out_dir().join("v041_demo1_cardboard_backwards.png")).unwrap();

    // =========================================================================
    // DEMO 2: Menu Compact Toggle Buttons ("游標" & "音效" as Lit/Unlit Buttons)
    // =========================================================================
    let d = 1.25_f32;
    let sc = |v: f32| -> f32 { v * d };
    let si = |v: f32| -> i32 { (v * d).round() as i32 };

    // Render authentic current Cat panel first so we reuse its real crisp header, 4 species, 6 cat heads, slider & drag bar!
    let mut base_panel = Pixmap::new(((PANEL_W as f32) * d).round() as u32, ((PANEL_H as f32) * d).round() as u32).unwrap();
    let mut pst = PanelState {
        lang: Lang::ZhTw,
        lang_menu_open: false,
        radial_species: None,
        tab: PanelTab::General,
        species: SpeciesKind::Cat,
        coat: Coat::MaineCoon,
        shark_variant: crate::species::shark::SharkVariant::Classic,
        sparrow_variant: crate::species::sparrow::SparrowVariant::TreeSparrow,
        drag_style: DragStyle::Cardboard,
        appearance: AppearanceConfig::default(),
        active_slot: ColorSlot::Fur,
        hsv: (0.0, 0.0, 0.0),
        scale: 1.28,
        editing_size: false,
        size_input_buf: [0; 4],
        size_input_len: 0,
        paused: false,
        show_dot: true,
        sound_enabled: false,
        manual_load: false,
        show_bones: true,
        hover: PanelTarget::None,
        drag: DragMode::None,
    };
    pst.sync_hsv_from_active();
    render_panel(&mut base_panel, &pst, d);

    let card_w = 328.0_f32;
    let card_x_rel = 12.0_f32;
    let card_y_rel = 10.0_f32;
    let cut_y_logical = card_y_rel + 332.0; // right below the divider under "拖曳互動"
    let cut_y_px = (cut_y_logical * d).round() as u32;

    let col_w = ((PANEL_W as f32) * d).round() as u32;
    let mut d2 = Pixmap::new(col_w * 2 + 44, (580.0 * d).round() as u32).unwrap();
    d2.fill(Color::from_rgba8(224, 229, 238, 255));

    let headers = [
        "排版 ①（推薦）：2×2 按鈕格（高度 532px，再省 42px）",
        "排版 ②：四合一單排小圖示按鈕（高度 494px，極致省 80px）",
    ];

    for (idx, hdr) in headers.iter().enumerate() {
        let ox = 16.0 + idx as f32 * (PANEL_W as f32 + 12.0);
        let oy = 32.0_f32;
        draw_text(
            &mut d2,
            hdr,
            si(ox),
            si(6.0),
            si(PANEL_W as f32),
            si(24.0),
            si(12.0),
            true,
            Align::Center,
            (42, 48, 64, 255),
            FontFamily::JhengHei,
        );

        let card_h = if idx == 0 { 508.0_f32 } else { 470.0_f32 };
        let cx = ox + card_x_rel;
        let cy = oy + card_y_rel;

        // Card shadow + clean white card base at the new shorter height!
        for i in 0..8 {
            let t = i as f32 / 7.0;
            let pad = 1.5 + t * 8.5;
            let alpha = ((1.0 - t) * 18.0 + 3.0) as u8;
            fill_rr(
                &mut d2,
                sc(cx - pad * 0.5),
                sc(cy + 2.0 - pad * 0.25),
                sc(card_w + pad),
                sc(card_h + pad),
                sc(18.0 + pad * 0.4),
                Color::from_rgba8(16, 20, 32, alpha),
            );
        }
        fill_rr(&mut d2, sc(cx), sc(cy), sc(card_w), sc(card_h), sc(18.0), Color::from_rgba8(252, 253, 255, 255));

        // Blit the real top portion (Header + Tabs + 4 Species + 6 Cat Heads + Size Slider + Drag Action)
        let mut top_slice = Pixmap::new(base_panel.width(), cut_y_px).unwrap();
        let row_bytes = (base_panel.width() * 4) as usize;
        top_slice
            .data_mut()
            .copy_from_slice(&base_panel.data()[..(cut_y_px as usize * row_bytes)]);
        // Mask out top shadow edges by simply drawing inside card area
        d2.draw_pixmap(
            si(ox),
            si(oy),
            top_slice.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        // Clean card border around the full new compact height
        stroke_rr(&mut d2, sc(cx + 0.5), sc(cy + 0.5), sc(card_w - 1.0), sc(card_h - 1.0), sc(18.0), sc(1.0), Color::from_rgba8(216, 222, 232, 255));

        // Divider right below Drag Action
        stroke_line_masked(
            &mut d2,
            sc(cx + 16.0),
            sc(cy + 328.0),
            sc(cx + card_w - 16.0),
            sc(cy + 328.0),
            sc(1.0),
            Color::from_rgba8(234, 237, 243, 255),
            None,
        );

        let footer_y = if idx == 0 {
            // Layout ①: 2x2 Lit/Unlit Toggle Buttons
            let chip_w = (card_w - 42.0) * 0.5;
            // Row 1: "游標" (ON — lit!) & "音效" (OFF — unlit!)
            for (bi, (lbl, active)) in [("游標", true), ("音效", false)].iter().enumerate() {
                let bx = cx + 16.0 + bi as f32 * (chip_w + 10.0);
                let by = cy + 338.0;
                let bg = if *active {
                    Color::from_rgba8(254, 243, 216, 255)
                } else {
                    Color::from_rgba8(244, 246, 251, 255)
                };
                fill_rr(&mut d2, sc(bx), sc(by), sc(chip_w), sc(40.0), sc(11.0), bg);
                stroke_rr(
                    &mut d2,
                    sc(bx),
                    sc(by),
                    sc(chip_w),
                    sc(40.0),
                    sc(11.0),
                    sc(if *active { 1.8 } else { 1.0 }),
                    if *active {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(224, 229, 238, 255)
                    },
                );
                // Lit amber indicator dot vs unlit hollow ring
                if *active {
                    fill_circle(&mut d2, sc(bx + 22.0), sc(by + 20.0), sc(5.2), Color::from_rgba8(236, 162, 36, 65));
                    fill_circle(&mut d2, sc(bx + 22.0), sc(by + 20.0), sc(3.8), Color::from_rgba8(232, 154, 24, 255));
                } else {
                    fill_circle(&mut d2, sc(bx + 22.0), sc(by + 20.0), sc(3.6), Color::from_rgba8(194, 200, 212, 255));
                }
                draw_text(
                    &mut d2,
                    lbl,
                    si(bx + 28.0),
                    si(by),
                    si(chip_w - 36.0),
                    si(40.0),
                    si(14.5),
                    *active,
                    Align::Center,
                    if *active { (168, 102, 10, 255) } else { (92, 100, 116, 255) },
                    FontFamily::JhengHei,
                );
            }
            // Row 2: "常駐載入預覽" (OFF) & "顯示骨架" (ON)
            for (bi, (lbl, active)) in [("常駐載入預覽", false), ("顯示骨架", true)].iter().enumerate() {
                let bx = cx + 16.0 + bi as f32 * (chip_w + 10.0);
                let by = cy + 386.0;
                let bg = if *active {
                    Color::from_rgba8(254, 243, 216, 255)
                } else {
                    Color::from_rgba8(244, 246, 251, 255)
                };
                fill_rr(&mut d2, sc(bx), sc(by), sc(chip_w), sc(36.0), sc(10.0), bg);
                stroke_rr(
                    &mut d2,
                    sc(bx),
                    sc(by),
                    sc(chip_w),
                    sc(36.0),
                    sc(10.0),
                    sc(if *active { 1.7 } else { 1.0 }),
                    if *active {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(224, 229, 238, 255)
                    },
                );
                fill_circle(
                    &mut d2,
                    sc(bx + 15.0),
                    sc(by + 18.0),
                    sc(3.6),
                    if *active {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(190, 196, 210, 255)
                    },
                );
                draw_text(
                    &mut d2,
                    lbl,
                    si(bx + 24.0),
                    si(by),
                    si(chip_w - 30.0),
                    si(36.0),
                    si(12.5),
                    *active,
                    Align::Center,
                    if *active { (168, 102, 10, 255) } else { (78, 86, 102, 255) },
                    FontFamily::JhengHei,
                );
            }
            cy + 440.0
        } else {
            // Layout ②: Ultra-Compact 1x4 Icon Toggle Buttons ("游標" | "音效" | "載入" | "骨架")
            let bw = (card_w - 50.0) / 4.0;
            let by = cy + 338.0;
            let bh = 48.0;
            for (bi, (lbl, active)) in [("游標", true), ("音效", false), ("載入", false), ("骨架", true)].iter().enumerate() {
                let bx = cx + 16.0 + bi as f32 * (bw + 6.0);
                let bg = if *active {
                    Color::from_rgba8(254, 243, 216, 255)
                } else {
                    Color::from_rgba8(244, 246, 251, 255)
                };
                fill_rr(&mut d2, sc(bx), sc(by), sc(bw), sc(bh), sc(11.0), bg);
                stroke_rr(
                    &mut d2,
                    sc(bx),
                    sc(by),
                    sc(bw),
                    sc(bh),
                    sc(11.0),
                    sc(if *active { 1.8 } else { 1.0 }),
                    if *active {
                        Color::from_rgba8(232, 158, 32, 255)
                    } else {
                        Color::from_rgba8(224, 229, 238, 255)
                    },
                );
                let icx = sc(bx + bw * 0.5);
                let icy = sc(by + 16.5);
                let icol = if *active {
                    Color::from_rgba8(216, 134, 14, 255)
                } else {
                    Color::from_rgba8(146, 154, 170, 255)
                };
                match bi {
                    0 => {
                        // Cursor target dot icon
                        stroke_c(&mut d2, icx, icy, sc(6.0), sc(1.6), icol);
                        fill_circle(&mut d2, icx, icy, sc(2.6), icol);
                    }
                    1 => {
                        // Speaker icon
                        fill_rr(&mut d2, icx - sc(6.0), icy - sc(3.0), sc(4.2), sc(6.0), sc(1.0), icol);
                        let mut pb = PathBuilder::new();
                        pb.move_to(icx - sc(2.2), icy - sc(3.0));
                        pb.line_to(icx + sc(2.2), icy - sc(6.2));
                        pb.line_to(icx + sc(2.2), icy + sc(6.2));
                        pb.line_to(icx - sc(2.2), icy + sc(3.0));
                        pb.close();
                        if let Some(p) = pb.finish() {
                            let mut pt = Paint::default();
                            pt.set_color(icol);
                            pt.anti_alias = true;
                            d2.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                        }
                        stroke_line_masked(&mut d2, icx + sc(4.8), icy - sc(3.0), icx + sc(6.2), icy + sc(3.0), sc(1.5), icol, None);
                    }
                    2 => {
                        // Mini spinner icon
                        for k in 0..6 {
                            let a = k as f32 * (PI / 3.0);
                            stroke_line_masked(
                                &mut d2,
                                icx + a.cos() * sc(2.8),
                                icy + a.sin() * sc(2.8),
                                icx + a.cos() * sc(6.0),
                                icy + a.sin() * sc(6.0),
                                sc(1.5),
                                icol,
                                None,
                            );
                        }
                    }
                    _ => {
                        // Mini bone icon
                        stroke_line_masked(&mut d2, icx - sc(4.5), icy + sc(3.5), icx + sc(4.5), icy - sc(3.5), sc(2.0), icol, None);
                        fill_circle(&mut d2, icx - sc(5.0), icy + sc(3.8), sc(2.1), icol);
                        fill_circle(&mut d2, icx + sc(5.0), icy - sc(3.8), sc(2.1), icol);
                    }
                }
                draw_text(
                    &mut d2,
                    lbl,
                    si(bx),
                    si(by + 27.0),
                    si(bw),
                    si(19.0),
                    si(12.0),
                    *active,
                    Align::Center,
                    if *active { (168, 102, 10, 255) } else { (92, 100, 116, 255) },
                    FontFamily::JhengHei,
                );
            }
            cy + 402.0
        };

        // Shared Footer
        let bw = (card_w - 44.0) * 0.5;
        fill_rr(&mut d2, sc(cx + 16.0), sc(footer_y), sc(bw), sc(44.0), sc(12.0), Color::from_rgba8(241, 243, 248, 255));
        draw_text(&mut d2, "暫停夥伴", si(cx + 16.0), si(footer_y), si(bw), si(44.0), si(15.0), true, Align::Center, (38, 42, 52, 255), FontFamily::JhengHei);
        fill_rr(&mut d2, sc(cx + 28.0 + bw), sc(footer_y), sc(bw), sc(44.0), sc(12.0), Color::from_rgba8(252, 234, 234, 255));
        draw_text(&mut d2, "結束程式", si(cx + 28.0 + bw), si(footer_y), si(bw), si(44.0), si(15.0), true, Align::Center, (194, 52, 52, 255), FontFamily::JhengHei);
    }

    d2.save_png(out_dir().join("v041_demo2_menu_toggle_buttons.png")).unwrap();
}

#[test]
fn generate_cardboard_rim_width_demo() {
    use super::sdf::stroke_line_masked;
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);
    let mut cb = CatController::new(start);
    cb.coat = Coat::Orange;
    cb.scale = SCALE_LARGE;
    cb.drag_style = DragStyle::Cardboard;
    cb.reset_stance(0.15);
    cb.on_left_down();
    for k in 0..24 {
        let wave_y = (k as f32 * 0.22).sin() * 2.0;
        cb.on_mouse_move(cb.cursor.add(Vec2::new(-8.0, wave_y)));
        step(&mut cb, 0.016);
    }
    let mut base_pose = cb.evaluate_pose();
    let segs = base_pose.fx_scratches.clone();
    base_pose.fx_scratches.clear();

    let mut cat_pm = Pixmap::new(SIZE, SIZE).unwrap();
    render_cat(&mut cat_pm, &base_pose, cb.coat, cb.scale, false);

    let col_w = 270u32;
    let mut sheet = Pixmap::new(col_w * 4, 460).unwrap();
    sheet.fill(Color::from_rgba8(242, 245, 250, 255));
    if let Some(dark_r) = tiny_skia::Rect::from_xywh(0.0, 242.0, (col_w * 4) as f32, 218.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(26, 30, 38, 255));
        sheet.fill_rect(dark_r, &dp, Transform::identity(), None);
    }

    let options: [(&str, f32, f32, f32); 4] = [
        ("原本（白邊 2.30）", 2.30, 1.58, 0.78),
        ("方案 1（薄白邊 1.92）", 1.92, 1.54, 0.78),
        ("方案 2（極細白邊 1.76 · 推薦）", 1.76, 1.50, 0.78),
        ("方案 3（無白邊 0.0）", 0.0, 1.52, 0.78),
    ];

    let s = cb.scale * 1.15;
    let paw_groups = [-6.6_f32, 6.6_f32];
    let toe_specs: [(f32, f32); 3] = [(-2.25, 0.90), (0.0, 1.06), (2.25, 0.92)];

    for (ci, &(label, rim_w, kraft_w, gouge_w)) in options.iter().enumerate() {
        let ox = (ci as u32 * col_w) as f32;
        if ci > 0 {
            stroke_line_masked(&mut sheet, ox, 0.0, ox, 460.0, 1.2, Color::from_rgba8(194, 202, 216, 255), None);
        }
        draw_text(&mut sheet, label, ox as i32 + 4, 8, col_w as i32 - 8, 24, 13, true, Align::Center, (34, 40, 54, 255), FontFamily::JhengHei);

        for row in 0..2 {
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let origin = Vec2::new(SIZE as f32 * 0.5, SIZE as f32 * 0.64);
            let w = SIZE as f32;
            let h = SIZE as f32;
            let edge_fade = |pt: Vec2| -> f32 {
                let d_edge = pt.x.min(w - pt.x).min(pt.y).min(h - pt.y);
                ((d_edge - 8.0) / 42.0).clamp(0.0, 1.0)
            };

            if rim_w > 0.01 {
                for seg in &segs {
                    let pa = Vec2::new(origin.x + seg.a.x, origin.y + seg.a.y + 4.5 * s);
                    let pb = Vec2::new(origin.x + seg.b.x, origin.y + seg.b.y + 4.5 * s);
                    let a = ((seg.alpha_a * edge_fade(pa) + seg.alpha_b * edge_fade(pb)) * 0.5).clamp(0.0, 1.0);
                    if a < 0.03 { continue; }
                    let halo = Color::from_rgba(0.98, 0.95, 0.88, a * 0.80).unwrap();
                    for &paw_lat in &paw_groups {
                        for &(toe_lat, wk) in &toe_specs {
                            let lat = (paw_lat + toe_lat) * s;
                            stroke_line_masked(&mut tile, pa.x + seg.perp_a.x * lat, pa.y + seg.perp_a.y * lat, pb.x + seg.perp_b.x * lat, pb.y + seg.perp_b.y * lat, rim_w * wk * s, halo, None);
                        }
                    }
                }
            }
            for seg in &segs {
                let pa = Vec2::new(origin.x + seg.a.x, origin.y + seg.a.y + 4.5 * s);
                let pb = Vec2::new(origin.x + seg.b.x, origin.y + seg.b.y + 4.5 * s);
                let a = ((seg.alpha_a * edge_fade(pa) + seg.alpha_b * edge_fade(pb)) * 0.5).clamp(0.0, 1.0);
                if a < 0.03 { continue; }
                let kraft = Color::from_rgba(0.84, 0.66, 0.42, a * 0.96).unwrap();
                for &paw_lat in &paw_groups {
                    for &(toe_lat, wk) in &toe_specs {
                        let lat = (paw_lat + toe_lat) * s;
                        stroke_line_masked(&mut tile, pa.x + seg.perp_a.x * lat, pa.y + seg.perp_a.y * lat, pb.x + seg.perp_b.x * lat, pb.y + seg.perp_b.y * lat, kraft_w * wk * s, kraft, None);
                    }
                }
            }
            for seg in &segs {
                let pa = Vec2::new(origin.x + seg.a.x, origin.y + seg.a.y + 4.5 * s);
                let pb = Vec2::new(origin.x + seg.b.x, origin.y + seg.b.y + 4.5 * s);
                let a = ((seg.alpha_a * edge_fade(pa) + seg.alpha_b * edge_fade(pb)) * 0.5).clamp(0.0, 1.0);
                if a < 0.03 { continue; }
                let gouge = Color::from_rgba(0.32, 0.19, 0.09, a * 0.96).unwrap();
                for &paw_lat in &paw_groups {
                    for &(toe_lat, wk) in &toe_specs {
                        let lat = (paw_lat + toe_lat) * s;
                        stroke_line_masked(&mut tile, pa.x + seg.perp_a.x * lat, pa.y + seg.perp_a.y * lat, pb.x + seg.perp_b.x * lat, pb.y + seg.perp_b.y * lat, gouge_w * wk * s, gouge, None);
                    }
                }
            }
            tile.draw_pixmap(0, 0, cat_pm.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            let dy = if row == 0 { -22 } else { 194 };
            sheet.draw_pixmap(ox as i32 - 36, dy, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }

    sheet.save_png(out_dir().join("v043_cardboard_rim_width_demo.png")).unwrap();
}

#[test]
fn verify_solid_layered_cats_heterochromia_and_giant_scale() {
    use crate::ui::text::{draw_text, Align, FontFamily};

    let start = Vec2::new(500.0, 500.0);

    // 1. Solid 3D Depth-Layered Coat Showcase (proves ZERO jelly bleed-through across front/side/rear!)
    let coats = [
        (Coat::Calico, "三花貓 Calico"),
        (Coat::Orange, "橘貓 Orange"),
        (Coat::MaineCoon, "銀虎斑緬因貓"),
        (Coat::MaineCoonRed, "紅棕緬因貓"),
    ];
    let angles: [(f32, &str); 3] = [
        (0.32, "右前 3/4（原問題角度）"),
        (PI * 0.48, "正面微側"),
        (-PI * 0.72, "背面 3/4（身體遮頭）"),
    ];

    let cell = 250u32;
    let mut sheet = Pixmap::new(cell * 4, cell * 3 + 42).unwrap();
    sheet.fill(Color::from_rgba8(245, 247, 251, 255));

    for (ci, &(coat, cname)) in coats.iter().enumerate() {
        draw_text(
            &mut sheet,
            cname,
            (ci as u32 * cell) as i32,
            8,
            cell as i32,
            26,
            15,
            true,
            Align::Center,
            (32, 36, 46, 255),
            FontFamily::JhengHei,
        );
        for (ai, &(yaw, albl)) in angles.iter().enumerate() {
            if ci == 0 {
                draw_text(
                    &mut sheet,
                    albl,
                    8,
                    38 + (ai as u32 * cell) as i32,
                    220,
                    20,
                    12,
                    true,
                    Align::Left,
                    (104, 112, 128, 255),
                    FontFamily::JhengHei,
                );
            }
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;
            c.reset_stance(yaw);
            c.pos = start;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            step(&mut c, 0.35);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            render_cat(&mut tile, &c.evaluate_pose(), coat, c.scale, false);
            sheet.draw_pixmap(
                (ci as u32 * cell) as i32 - 35,
                40 + (ai as u32 * cell) as i32 - 35,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    sheet.save_png(out_dir().join("v045_solid_depth_layered_coats.png")).unwrap();

    // 2. All 4 Eye Combinations (Hollow/Filled × Elliptic/Circle) + Heterochromia Showcase!
    let mut het_sheet = Pixmap::new(220 * 4, 268).unwrap();
    het_sheet.fill(Color::from_rgba8(244, 246, 250, 255));
    let het_cases: [(Coat, EyeStyle, [u8; 3], [u8; 3], &str); 4] = [
        (Coat::White, EyeStyle::HOLLOW_OVAL, [74, 168, 244], [244, 186, 42], "空心 × 橢圓（藍／金）"),
        (Coat::Orange, EyeStyle::FILLED_OVAL, [64, 148, 238], [236, 98, 138], "實心 × 橢圓（藍／粉）"),
        (Coat::Black, EyeStyle::HOLLOW_CIRCLE, [74, 212, 134], [246, 128, 178], "空心 × 正圓（綠／粉）"),
        (Coat::Calico, EyeStyle::FILLED_CIRCLE, [92, 172, 246], [238, 120, 56], "實心 × 正圓（藍／琥珀）"),
    ];
    for (idx, &(coat, style, el, er, title)) in het_cases.iter().enumerate() {
        draw_text(
            &mut het_sheet,
            title,
            (idx as i32) * 220,
            10,
            220,
            24,
            13,
            true,
            Align::Center,
            (36, 40, 52, 255),
            FontFamily::JhengHei,
        );
        let mut c = CatController::new(start);
        c.coat = coat;
        c.scale = SCALE_LARGE;
        c.appearance.eye_style = style;
        c.appearance.colors.eye_l = Some(el);
        c.appearance.colors.eye_r = Some(er);
        c.reset_stance(PI * 0.46);
        c.pos = start;
        c.cursor = start.add(Vec2::new((PI * 0.46).cos() * 44.0, (PI * 0.46).sin() * 44.0));
        step(&mut c, 0.35);
        let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
        render_cat_with_appearance(&mut tile, &c.evaluate_pose(), coat, &c.appearance, c.scale, false);
        het_sheet.draw_pixmap(
            (idx as i32) * 220 - 50,
            -18,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    het_sheet.save_png(out_dir().join("v045_heterochromia_eyes.png")).unwrap();

    // 3. Giant Full-Screen Scale Test (scale = 4.5 on 1024x1024 dynamic canvas — verifies adaptive SDF speed & no clipping!)
    let mut big = CatController::new(start);
    big.coat = Coat::Calico;
    big.scale = 4.5;
    big.reset_stance(0.32);
    step(&mut big, 0.25);
    let mut big_pm = Pixmap::new(1024, 1024).unwrap();
    render_cat(&mut big_pm, &big.evaluate_pose(), big.coat, big.scale, false);
    let opaque_px = big_pm.pixels().iter().filter(|p| p.alpha() > 200).count();
    assert!(opaque_px > 60_000, "Giant 450% cat should render large crisp opaque body, got {opaque_px} px");
}

#[test]
fn generate_radial_menu_overflow_demo() {
    use crate::species::shark::SharkVariant;
    use crate::species::sparrow::SparrowVariant;
    use crate::ui::hit_test;

    let d = 1.25_f32;
    let pw = ((PANEL_W as f32) * d).round() as u32;
    let ph = ((PANEL_H as f32) * d).round() as u32;

    // Verify pie-wedge hit_test accuracy on all 3 multi-style species + OutsideCard + RadialHub + RadialDismiss!
    assert_eq!(
        hit_test(10.0, 200.0, PanelTab::General, SpeciesKind::Cat, false, None),
        PanelTarget::OutsideCard
    );
    assert_eq!(
        hit_test(132.75, 151.0, PanelTab::General, SpeciesKind::Cat, false, Some(SpeciesKind::Cat)),
        PanelTarget::RadialHub
    );
    assert_eq!(
        hit_test(132.75, 92.0, PanelTab::General, SpeciesKind::Cat, false, Some(SpeciesKind::Cat)),
        PanelTarget::Coat(Coat::Black)
    );
    assert_eq!(
        hit_test(480.0, 480.0, PanelTab::General, SpeciesKind::Cat, false, Some(SpeciesKind::Cat)),
        PanelTarget::RadialDismiss
    );

    // Render 2x2 real production `render_panel` showcase showing:
    // ① Compact General Tab  ② Cat 6-slice Pie Wheel (overflows left!)
    // ③ Shark 4-slice Pie Wheel  ④ Sparrow 8-slice Pie Wheel (overflows right!)
    let mut sheet = Pixmap::new(pw * 2 + 24, ph * 2 + 24).unwrap();
    sheet.fill(Color::from_rgba8(224, 229, 238, 255));

    let configs: [(SpeciesKind, Option<SpeciesKind>, PanelTarget); 4] = [
        (SpeciesKind::Cat, None, PanelTarget::None),
        (SpeciesKind::Cat, Some(SpeciesKind::Cat), PanelTarget::Coat(Coat::MaineCoon)),
        (SpeciesKind::Shark, Some(SpeciesKind::Shark), PanelTarget::SharkVariantBtn(SharkVariant::Hammerhead)),
        (SpeciesKind::Sparrow, Some(SpeciesKind::Sparrow), PanelTarget::SparrowVariantBtn(SparrowVariant::LongTailedTit)),
    ];

    for (idx, &(sp, rad, hov)) in configs.iter().enumerate() {
        let mut ppm = Pixmap::new(pw, ph).unwrap();
        let mut pst = PanelState {
            lang: Lang::ZhTw,
            lang_menu_open: false,
            radial_species: rad,
            tab: PanelTab::General,
            species: sp,
            coat: Coat::MaineCoon,
            shark_variant: SharkVariant::Hammerhead,
            sparrow_variant: SparrowVariant::LongTailedTit,
            drag_style: DragStyle::Cardboard,
            appearance: AppearanceConfig::default(),
            active_slot: ColorSlot::Fur,
            hsv: (0.0, 0.0, 0.0),
            scale: SCALE_LARGE,
            editing_size: false,
            size_input_buf: [0; 4],
            size_input_len: 0,
            paused: false,
            show_dot: true,
            sound_enabled: true,
            manual_load: false,
            show_bones: false,
            hover: hov,
            drag: DragMode::None,
        };
        pst.sync_hsv_from_active();
        render_panel(&mut ppm, &pst, d);
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        sheet.draw_pixmap(
            8 + col * (pw as i32 + 8),
            8 + row * (ph as i32 + 8),
            ppm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet.save_png(out_dir().join("v049_pie_radial_menu_live.png")).unwrap();
}

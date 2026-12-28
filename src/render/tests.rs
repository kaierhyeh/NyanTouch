use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use super::{encode_ico, render_cat, render_cat_with_appearance, render_paw_icon};
use crate::math::Vec2;
use crate::species::appearance::{
    hsv_to_rgb, rgb_to_hsv, AppearanceConfig, ColorSlot, CustomColors, EyeStyle,
};
use crate::species::cat::{CatController, CatState, Coat, DragStyle, SCALE_LARGE, SCALE_XL};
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
    // Left: HiDPI 1.25x にゃんタッチ (ZhTw) & NyanTouch (En) settings panels
    // Right: B&W/Grey Paw Icon preview on BOTH Light & Dark backgrounds (256px app tile + 32px tray)!
    let dpi = 1.25_f32;
    let pw = ((PANEL_W as f32) * dpi).round() as u32;
    let ph = ((PANEL_H as f32) * dpi).round() as u32;
    let total_w = pw * 2 + 340;
    let total_h = ph + 36;

    let mut sheet = Pixmap::new(total_w, total_h).unwrap();
    sheet.fill(Color::from_rgba8(224, 229, 238, 255));

    for (idx, (lang, tab, coat, scale)) in [
        (Lang::ZhTw, PanelTab::General, Coat::MaineCoon, 1.28_f32),
        (Lang::Ja, PanelTab::Style, Coat::Black, 1.15_f32),
    ]
    .iter()
    .enumerate()
    {
        let mut ppm = Pixmap::new(pw, ph).unwrap();
        let mut app = AppearanceConfig::default();
        if *tab == PanelTab::Style {
            app.eye_style = EyeStyle::RoundRing;
            app.colors.fur = Some([242, 144, 178]);
            app.colors.eye = Some([92, 178, 240]);
            app.save_current_as_preset();
        }
        let mut pst = PanelState {
            lang: *lang,
            tab: *tab,
            species: if idx == 0 { SpeciesKind::Cat } else { SpeciesKind::RedPanda },
            coat: *coat,
            drag_style: DragStyle::Cardboard,
            appearance: app,
            active_slot: ColorSlot::Fur,
            hsv: (340.0, 0.40, 0.95),
            scale: *scale,
            paused: false,
            show_dot: true,
            sound_enabled: true,
            remember_settings: true,
            manual_load: false,
            show_bones: false,
            hover: PanelTarget::SizeSlider,
            drag: DragMode::None,
        };
        pst.sync_hsv_from_active();
        render_panel(&mut ppm, &pst, dpi);
        sheet.draw_pixmap(
            14 + (idx as i32) * (pw as i32 + 10),
            18,
            ppm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    // Right column: Light background card (top) + Dark taskbar background card (bottom)
    let rx = (pw * 2 + 36) as f32;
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

    // 2b. Cardboard Drag Mode -> dragging rips straight corrugated-cardboard claw tracks!
    let mut cb_drag = CatController::new(start);
    cb_drag.coat = Coat::Orange;
    cb_drag.scale = SCALE_LARGE;
    cb_drag.drag_style = DragStyle::Cardboard;
    cb_drag.reset_stance(0.0);
    cb_drag.on_left_down();
    for _ in 0..18 {
        cb_drag.on_mouse_move(cb_drag.cursor.add(Vec2::new(8.5, 1.0)));
        step(&mut cb_drag, 0.016);
    }
    let cb_drag_pose = cb_drag.evaluate_pose();
    assert!(
        !cb_drag_pose.fx_scratches.is_empty(),
        "Cardboard drag mode failed to spawn cardboard claw scratches!"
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
                eye_style: EyeStyle::Oval,
                ..Default::default()
            },
        ),
        (
            Coat::Black,
            AppearanceConfig {
                eye_style: EyeStyle::RoundRing,
                ..Default::default()
            },
        ),
        (
            Coat::Orange,
            AppearanceConfig {
                eye_style: EyeStyle::SolidDot,
                ..Default::default()
            },
        ),
        (
            Coat::MaineCoon,
            AppearanceConfig {
                eye_style: EyeStyle::SolidDot,
                colors: CustomColors {
                    fur: Some([242, 144, 178]),
                    stripe: Some([178, 72, 114]),
                    bib: Some([255, 240, 246]),
                    eye: Some([72, 152, 232]),
                },
                saved_preset: None,
            },
        ),
        (
            Coat::Black,
            AppearanceConfig {
                eye_style: EyeStyle::RoundRing,
                colors: CustomColors {
                    fur: Some([110, 206, 162]),
                    stripe: Some([48, 128, 96]),
                    bib: Some([240, 252, 246]),
                    eye: Some([255, 248, 170]),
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

    for &coat in &[Coat::Black, Coat::Orange, Coat::MaineCoon, Coat::MaineCoonRed] {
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

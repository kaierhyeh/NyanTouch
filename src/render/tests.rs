use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use super::{encode_ico, render_cat, render_paw_icon};
use crate::math::Vec2;
use crate::species::cat::{CatController, CatState, Coat, SCALE_LARGE, SCALE_XL};
use crate::species::{CompanionSpecies, PawSide, SpeciesKind};
use crate::ui::{render_panel, Lang, PanelState, PanelTarget, PANEL_H, PANEL_W};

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

    for (idx, (lang, coat, scale)) in [
        (Lang::ZhTw, Coat::MaineCoon, 1.28_f32),
        (Lang::En, Coat::MaineCoonRed, 1.12_f32),
    ]
    .iter()
    .enumerate()
    {
        let mut ppm = Pixmap::new(pw, ph).unwrap();
        let pst = PanelState {
            lang: *lang,
            coat: *coat,
            scale: *scale,
            paused: false,
            show_dot: true,
            manual_load: false,
            show_bones: false,
            hover: PanelTarget::SizeSlider,
            dragging_slider: false,
        };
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
    // Row 1: Pure White background (tests zero transparency/hollow look!)
    // Row 2: Dark Charcoal background (tests crisp sticker pop on dark mode!)
    let mut sheet = Pixmap::new(1120, 520).unwrap();
    sheet.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = tiny_skia::Rect::from_xywh(0.0, 260.0, 1120.0, 260.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        sheet.fill_rect(dark_rect, &dp, Transform::identity(), None);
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
    }
    sheet.save_png(out_dir().join("v30_solid_maine_coons_light_dark.png")).unwrap();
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

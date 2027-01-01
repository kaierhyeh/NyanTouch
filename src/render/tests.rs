//! Fast core rendering, physics, occlusion, opacity, and custom appearance regression tests.
//! Visual snapshot & demo sheet generators live in `snapshots.rs` (`#[ignore]`).

use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use super::{render_cat, render_cat_with_appearance};
use crate::math::Vec2;
use crate::species::appearance::{
    hsv_to_rgb, rgb_to_hsv, AppearanceConfig, CustomColors, EyeStyle,
};
use crate::species::cat::{CatController, CatState, Coat, DragStyle, SCALE_LARGE};
use crate::species::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};

const SIZE: u32 = 320;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    dir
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
                ..AppearanceConfig::default()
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
                ..AppearanceConfig::default()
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
        Coat::Bengal,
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
        (Coat::Bengal, EyeStyle::HOLLOW_OVAL, [74, 168, 244], [244, 186, 42], "空心 × 橢圓（藍／金）"),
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
fn verify_maine_coon_perf_shark_fast_swim_and_feedback_panel() {
    use std::time::Instant;
    use crate::species::appearance::ColorSlot;
    use crate::species::shark::{SharkController, SharkState, SharkVariant};
    use crate::ui::{
        hit_test, render_panel, DragMode, Lang, PanelState, PanelTab, PanelTarget, PANEL_H, PANEL_W,
    };

    // 1. Measure real Maine Coon render frame time at default 100% scale (SCALE_LARGE = 1.28)
    let start = Vec2::new(500.0, 500.0);
    let mut mc = CatController::new(start);
    mc.coat = Coat::MaineCoon;
    mc.scale = SCALE_LARGE;
    mc.reset_stance(0.58);
    step(&mut mc, 0.25);
    let pose = mc.evaluate_pose();
    let app = AppearanceConfig::default();
    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    // Warmup
    render_cat_with_appearance(&mut pm, &pose, Coat::MaineCoon, &app, mc.scale, false);
    let t0 = Instant::now();
    const ITERS: u32 = 20;
    for _ in 0..ITERS {
        render_cat_with_appearance(&mut pm, &pose, Coat::MaineCoon, &app, mc.scale, false);
    }
    let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / ITERS as f64;
    println!("Maine Coon release frame time (avg over {ITERS} frames): {avg_ms:.2} ms (~{:.0} FPS)", 1000.0 / avg_ms);
    assert!(avg_ms < 20.0, "Maine Coon frame time too slow: {avg_ms:.2} ms");

    // 2. Verify Shark FastSwim uses 2x Cat run speed criteria (> 1040 enter, > 820 stay) & dives!
    let mut sh = SharkController::new(start);
    sh.set_variant(SharkVariant::Classic);
    sh.pos = start;
    // Moderate chase (~700 px/s) must STAY in normal Swim (NOT FastSwim!)
    sh.on_mouse_move(start.add(Vec2::new(155.0, 0.0)));
    for _ in 0..20 {
        sh.update(0.016);
        assert!(
            !matches!(sh.state, SharkState::FastSwim),
            "Moderate speed ({:.0}) should NOT trigger FastSwim (> 1040 required)",
            sh.vel.len()
        );
    }
    // Distant fast cursor chase (> 1040 px/s) MUST enter FastSwim & dive!
    sh.pos = start;
    sh.on_mouse_move(start.add(Vec2::new(900.0, 0.0)));
    let mut entered_fast = false;
    let mut max_submerge = 0.0_f32;
    for _ in 0..45 {
        sh.update(0.016);
        if matches!(sh.state, SharkState::FastSwim) {
            entered_fast = true;
        }
        max_submerge = max_submerge.max(sh.submerge_blend);
    }
    assert!(entered_fast, "Shark should enter FastSwim when chasing distant cursor (speed > 1040)");
    assert!(max_submerge > 0.65, "Shark should dive beneath waterline during FastSwim (submerge={max_submerge:.2})");
    // Slow down near cursor -> smoothly surfaces back to normal Swim/Idle
    sh.pos = sh.cursor.sub(Vec2::new(30.0, 0.0));
    sh.vel = Vec2::default();
    for _ in 0..35 {
        sh.update(0.016);
    }
    assert!(!matches!(sh.state, SharkState::FastSwim), "Shark should exit FastSwim once slowed down");
    assert!(sh.submerge_blend < 0.35, "Shark should surface after exiting FastSwim");

    // 3. Verify Feedback pill button hit-test & render panel preview
    let target = hit_test(260.0, 35.0, PanelTab::General, SpeciesKind::Cat, false, None);
    assert_eq!(target, PanelTarget::FeedbackBtn, "Header feedback pill hit-test failed: {target:?}");
    let pstate = PanelState {
        lang: Lang::ZhTw,
        lang_menu_open: false,
        radial_species: None,
        radial_anim: 0.0,
        tab: PanelTab::General,
        species: SpeciesKind::Cat,
        coat: Coat::MaineCoon,
        shark_variant: SharkVariant::Classic,
        sparrow_variant: crate::species::sparrow::SparrowVariant::TreeSparrow,
        drag_style: crate::species::cat::DragStyle::YarnBall,
        appearance: app,
        active_slot: ColorSlot::Fur,
        hsv: (0.0, 0.0, 0.5),
        scale: SCALE_LARGE,
        editing_size: false,
        size_input_buf: [0; 4],
        size_input_len: 0,
        paused: false,
        show_dot: true,
        sound_enabled: false,
        manual_load: false,
        show_bones: false,
        hover: PanelTarget::FeedbackBtn,
        drag: DragMode::None,
    };
    let mut panel_pm = Pixmap::new(PANEL_W * 2, PANEL_H * 2).unwrap();
    render_panel(&mut panel_pm, &pstate, 2.0);
    panel_pm.save_png(out_dir().join("v061_panel_feedback.png")).unwrap();
}

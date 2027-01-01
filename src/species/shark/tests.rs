use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, PixmapPaint, Rect, Transform};

use crate::math::Vec2;
use crate::species::{CompanionSpecies, PawSide, SpeciesKind};

use super::{
    render_shark, render_shark_cursor_dot, render_shark_cursor_dot_for_variant, SharkController,
    SharkState, SharkVariant, ALL_SHARK_VARIANTS, SHARK_SCALE_DEFAULT,
};

const SIZE: u32 = 320;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn step(ctrl: &mut SharkController, secs: f32) {
    let n = (secs / 0.016).ceil() as usize;
    for _ in 0..n {
        ctrl.update(0.016);
    }
}

fn render_tile(ctrl: &SharkController) -> Pixmap {
    let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
    let pose = ctrl.evaluate_pose();
    render_shark(&mut tile, &pose, ctrl.scale, ctrl.show_bones);
    let opaque = tile.data().chunks_exact(4).filter(|p| p[3] > 200).count();
    assert!(opaque > 450, "Shark rendered too few opaque pixels: {opaque}");
    tile
}

#[test]
fn shark_trait_object_safety_and_controls() {
    let start = Vec2::new(400.0, 400.0);
    let mut pet: Box<dyn CompanionSpecies> = Box::new(SharkController::new(start));

    assert_eq!(pet.kind(), SpeciesKind::Shark);
    assert!(!pet.paused());
    assert!(pet.show_dot());
    assert!(!pet.show_bones());
    assert!(!pet.is_sleeping());

    pet.set_scale(1.40);
    assert!((pet.scale() - 1.40).abs() < 1e-4);

    pet.on_mouse_move(start.add(Vec2::new(80.0, 15.0)));
    pet.update(0.016);
    pet.on_left_down();
    pet.update(0.016);
    pet.on_left_up();
    pet.on_click(PawSide::Right);
    pet.update(0.016);
    assert!(pet.take_sound_cue().is_some());

    pet.on_wheel(-120);
    pet.update(0.016);
    pet.on_volume_key(true);
    pet.update(0.016);
    pet.set_system_loading(true);
    pet.update(0.016);
    pet.set_system_loading(false);

    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    pet.render(&mut pm);
    let opaque = pm.data().chunks_exact(4).filter(|p| p[3] > 200).count();
    assert!(opaque > 800, "Polymorphic shark render drew too few opaque pixels: {opaque}");

    let dot = pet.render_cursor_dot(24);
    let dot_opaque = dot.data().chunks_exact(4).filter(|p| p[3] > 200).count();
    assert!(dot_opaque > 30, "Shark cursor dot drew too few pixels: {dot_opaque}");

    pet.set_paused(true);
    assert!(pet.paused());
    pet.set_show_dot(false);
    assert!(!pet.show_dot());
    pet.set_show_bones(true);
    assert!(pet.show_bones());
}

#[test]
fn shark_behaviors_swave_bite_barrel_roll_and_dorsal_idle() {
    let start = Vec2::new(500.0, 500.0);

    // 1. S-wave lateral deflection increases tail amplitude vs head and oscillates smoothly
    let mut sw = SharkController::new(start);
    sw.yaw = 0.0;
    let mut min_tail_z = f32::INFINITY;
    let mut max_tail_z = f32::NEG_INFINITY;
    for _ in 0..45 {
        sw.on_mouse_move(sw.cursor.add(Vec2::new(11.0, 0.0)));
        sw.update(0.016);
        let p = sw.evaluate_pose();
        min_tail_z = min_tail_z.min(p.spine_wave_z[7]);
        max_tail_z = max_tail_z.max(p.spine_wave_z[7]);
    }
    assert!(
        max_tail_z - min_tail_z > 6.5,
        "S-wave tail deflection too small: min={min_tail_z:.2}, max={max_tail_z:.2}"
    );

    // 2. Click -> swift continuous Dash & Bite straight through cursor (NO jump, NO pause!)
    let mut bite = SharkController::new(start);
    bite.on_click(PawSide::Left);
    step(&mut bite, 0.12);
    let bp_dash = bite.evaluate_pose();
    assert!(
        matches!(bite.state, SharkState::Bite { .. }),
        "Expected Bite state after click, got {:?}",
        bite.state
    );
    assert!(
        bp_dash.mouth_open > 0.70,
        "Expected wide open mouth during swift Dash & Bite, got {:.2}",
        bp_dash.mouth_open
    );
    // Advance to the chomp snap right as jaws cross the cursor at peak speed (`u = 0.38`)!
    step(&mut bite, 0.05);
    let bp_snap = bite.evaluate_pose();
    let (spark_world, _) = bp_snap
        .fx_bite_spark
        .expect("Expected chomp impact spark FX at bite snap");
    let s_eff = bite.scale * 1.15 * bp_snap.breach_scale;
    let spark_proj = crate::math::project(spark_world, Vec2::default(), s_eff);
    let mouth_screen = bite.pos.add(Vec2::new(spark_proj.x, spark_proj.y));
    let mouth_err = mouth_screen.sub(bite.cursor).len();
    assert!(
        mouth_err < 14.0,
        "Expected shark jaws to bite directly on cursor (< 14px error), got {mouth_err:.1}px (mouth={mouth_screen:?}, cursor={:?})",
        bite.cursor
    );

    // 3. Scroll wheel -> 360° barrel roll progression
    let mut br = SharkController::new(start);
    br.on_wheel(-120);
    assert!(matches!(br.state, SharkState::BarrelRoll { .. }));
    let mut max_roll_abs = 0.0_f32;
    let mut saw_splash = false;
    for _ in 0..45 {
        br.update(0.016);
        let p = br.evaluate_pose();
        max_roll_abs = max_roll_abs.max(p.roll.abs());
        if p.fx_roll_splash > 0.4 {
            saw_splash = true;
        }
    }
    assert!(
        max_roll_abs > 2.6,
        "Barrel roll never reached inverted angle: max_roll_abs={max_roll_abs:.2}"
    );
    assert!(saw_splash, "Barrel roll never emitted water splash arcs");
    // Completes cleanly back to Idle
    step(&mut br, 0.8);
    assert!(
        !matches!(br.state, SharkState::BarrelRoll { .. }),
        "Barrel roll failed to finish cleanly"
    );

    // 4. Idle -> Dorsal-fin circling cruise at silky 60 FPS (never throttled to 20 FPS sleep!) + movement ripples
    let mut idle = SharkController::new(start);
    idle.pos = start;
    idle.cursor = start.add(Vec2::new(40.0, 0.0));
    step(&mut idle, 4.6);
    assert!(
        matches!(idle.state, SharkState::DorsalCruise),
        "Expected DorsalCruise when idle, got {:?}",
        idle.state
    );
    assert!(
        !idle.is_sleeping(),
        "Shark DorsalCruise must stay at 60 FPS (is_sleeping == false) so ripples never lag!"
    );
    let ip0 = idle.evaluate_pose();
    let pos0 = idle.pos;
    assert!(ip0.submerge > 0.85, "Expected submerged dorsal cruise pose, got {:.2}", ip0.submerge);
    assert!(!ip0.ripples.is_empty(), "Expected movement-triggered water ripples during DorsalCruise");
    // Step 12 seconds of idle patrol: must meander organically (BOTH left & right turns + varying speed +
    // active tail swimming undulation!) AND stay strictly bounded within ~2 body lengths!
    let mut max_excursion = 0.0_f32;
    let mut moved_after_1s = 0.0_f32;
    let mut saw_left_turn = false;
    let mut saw_right_turn = false;
    let mut min_spd = f32::INFINITY;
    let mut max_spd = 0.0_f32;
    let mut min_tail_z = f32::INFINITY;
    let mut max_tail_z = f32::NEG_INFINITY;
    for i in 0..750 {
        idle.update(0.016);
        let d = idle.pos.sub(start).len();
        max_excursion = max_excursion.max(d);
        if i == 50 {
            moved_after_1s = idle.pos.sub(pos0).len();
        }
        if idle.yaw_vel > 0.35 {
            saw_right_turn = true;
        }
        if idle.yaw_vel < -0.35 {
            saw_left_turn = true;
        }
        let spd = idle.vel.len();
        min_spd = min_spd.min(spd);
        max_spd = max_spd.max(spd);
        if i % 4 == 0 {
            let p = idle.evaluate_pose();
            let rel = p.spine[7].sub(p.spine[3]).rotate_y(-p.yaw);
            min_tail_z = min_tail_z.min(rel.z);
            max_tail_z = max_tail_z.max(rel.z);
        }
    }
    assert!(
        moved_after_1s > 30.0,
        "Expected shark to roam during DorsalCruise, moved only {moved_after_1s:.1} px in 0.8s"
    );
    assert!(
        saw_left_turn && saw_right_turn,
        "DorsalCruise should meander randomly left AND right (not a fixed clockwise circle): left={saw_left_turn}, right={saw_right_turn}"
    );
    assert!(
        (max_spd - min_spd) > 25.0,
        "DorsalCruise speed should pulse organically (Burst-and-Glide), got [{min_spd:.1}, {max_spd:.1}]"
    );
    assert!(
        (max_tail_z - min_tail_z) > 8.0,
        "DorsalCruise tail must actively undulate (not slide stiffly), got tail Z swing {:.2}",
        max_tail_z - min_tail_z
    );
    assert!(
        max_excursion <= 170.0,
        "DorsalCruise wandered too far off-screen! max_excursion={max_excursion:.1} px (expected ~1 body length radius / 2 body length diameter)"
    );
}

#[test]
fn shark_all_variants_render_and_cursor_dots() {
    let start = Vec2::new(500.0, 500.0);
    assert_eq!(ALL_SHARK_VARIANTS.len(), 4);
    assert_eq!(SharkVariant::default(), SharkVariant::Classic);

    let mut rendered: Vec<Vec<u8>> = Vec::with_capacity(4);
    for &variant in &ALL_SHARK_VARIANTS {
        let mut c = SharkController::new(start);
        c.set_variant(variant);
        assert_eq!(c.variant, variant);
        c.pos = start;
        c.yaw = 0.85;
        c.cursor = start.add(Vec2::new(40.0, 35.0));
        c.swim_phase = 0.8;
        c.speed_norm = 0.35;

        let pose = c.evaluate_pose();
        assert_eq!(pose.variant, variant);
        if variant == SharkVariant::Hammerhead {
            assert!(pose.hammer.is_some(), "Hammerhead pose must include cephalofoil");
            assert!(!pose.head_caps.is_empty(), "Hammerhead must include head_caps for SDF & shadow");
        }
        if variant == SharkVariant::WhaleShark {
            assert!(!pose.head_caps.is_empty(), "WhaleShark must include broad snout head_caps");
        }

        let tile = render_tile(&c);
        rendered.push(tile.data().to_vec());

        // Cursor dot per variant
        let dot = render_shark_cursor_dot_for_variant(24, variant);
        let dot_opaque = dot.data().chunks_exact(4).filter(|p| p[3] > 200).count();
        assert!(dot_opaque > 30, "Cursor dot for {variant:?} drew too few pixels: {dot_opaque}");

        // CompanionSpecies::render_cursor_dot delegates to self.variant
        let trait_dot = CompanionSpecies::render_cursor_dot(&c, 24);
        assert_eq!(dot.data(), trait_dot.data());
    }

    // Backward-compatible render_shark_cursor_dot matches Classic
    assert_eq!(
        render_shark_cursor_dot(24).data(),
        render_shark_cursor_dot_for_variant(24, SharkVariant::Classic).data()
    );

    // Every pair of variants must produce unmistakably distinct pixels
    for i in 0..rendered.len() {
        for j in (i + 1)..rendered.len() {
            let diff_px = rendered[i]
                .chunks_exact(4)
                .zip(rendered[j].chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            assert!(
                diff_px > 400,
                "Variants {:?} and {:?} look too similar (only {diff_px} differing pixels)",
                ALL_SHARK_VARIANTS[i],
                ALL_SHARK_VARIANTS[j]
            );
        }
    }
}

#[test]
fn generate_shark_snapshot_01_multi_angle() {
    let start = Vec2::new(500.0, 500.0);
    // 6-panel strip: front, 3/4 front, side right, side left, 3/4 back, dorsal-circling idle
    let panel_w = 220_i32;
    let mut sheet = Pixmap::new((panel_w * 6) as u32, SIZE).unwrap();
    sheet.fill(Color::from_rgba8(236, 240, 246, 255));

    let angles: [(&str, f32); 6] = [
        ("front", PI * 0.5),
        ("front_34", 0.92),
        ("side_right", 0.0),
        ("side_left", PI),
        ("back_34", -2.35),
        ("dorsal_idle", 0.15),
    ];

    for (idx, &(label, yaw)) in angles.iter().enumerate() {
        let mut c = SharkController::new(start);
        c.scale = SHARK_SCALE_DEFAULT;
        c.pos = start;
        c.yaw = yaw;
        c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));

        if label == "dorsal_idle" {
            step(&mut c, 4.6);
            c.yaw = 0.25;
            c.cruise_angle = 0.25 - PI * 0.5;
        } else {
            c.swim_phase = 0.85;
            c.speed_norm = 0.25;
        }

        let tile = render_tile(&c);
        let x_off = idx as i32 * panel_w - (SIZE as i32 - panel_w) / 2;
        sheet.draw_pixmap(
            x_off,
            0,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet
        .save_png(out_dir().join("shark_01_multi_angle.png"))
        .unwrap();
}

#[test]
fn generate_shark_snapshot_02_actions() {
    let start = Vec2::new(500.0, 500.0);
    // 6-panel strip:
    // 1) S-wave swim left
    // 2) S-wave swim right
    // 3) Open-mouth bite chomp (3/4 front so teeth + pink mouth + spark shine!)
    // 4) Barrel roll 90° (creamy belly facing camera + splash arcs)
    // 5) Barrel roll 180° belly-up (creamy belly up + splash arcs)
    // 6) Dorsal fin circling with concentric water ripples
    let panel_w = 220_i32;
    let mut sheet = Pixmap::new((panel_w * 6) as u32, SIZE).unwrap();
    sheet.fill(Color::from_rgba8(236, 240, 246, 255));

    for idx in 0..6 {
        let mut c = SharkController::new(start);
        c.scale = SHARK_SCALE_DEFAULT;
        c.pos = start;

        match idx {
            0 => {
                // S-wave swim left
                c.yaw = PI;
                c.cursor = start.add(Vec2::new(-55.0, 0.0));
                c.speed_norm = 0.95;
                c.swim_phase = 1.45;
                c.turn_bend = -0.22;
                c.bank_roll = -0.18;
            }
            1 => {
                // S-wave swim right
                c.yaw = 0.0;
                c.cursor = start.add(Vec2::new(55.0, 0.0));
                c.speed_norm = 0.95;
                c.swim_phase = 4.60;
                c.turn_bend = 0.24;
                c.bank_roll = 0.20;
            }
            2 => {
                // Open-mouth bite chomp (Plan A: UpwardLunge)
                c.yaw = 0.82;
                c.cursor = start.add(Vec2::new(0.82_f32.cos() * 48.0, 0.82_f32.sin() * 48.0));
                c.state = SharkState::Bite {
                    timer: 0.28,
                    duration: 0.66,
                    side: PawSide::Left,
                    start_pos: c.pos,
                    bite_pos: c.cursor,
                    aim_yaw: 0.82,
                    style: super::BiteStyle::UpwardLunge,
                };
            }
            3 => {
                // Dramatic *Jaws* vertical breach chomp (Plan B: JawsBreach)
                c.yaw = 0.0;
                c.cursor = start.add(Vec2::new(55.0, 0.0));
                c.state = SharkState::Bite {
                    timer: 0.42,
                    duration: 0.86,
                    side: PawSide::Right,
                    start_pos: c.pos,
                    bite_pos: c.cursor,
                    aim_yaw: 0.0,
                    style: super::BiteStyle::JawsBreach,
                };
            }
            4 => {
                // Barrel roll 180° belly-up (turns = 0.50)
                c.yaw = 0.12;
                c.cursor = start.add(Vec2::new(55.0, 8.0));
                c.state = SharkState::BarrelRoll {
                    turns: 0.50,
                    target_turns: 1.0,
                    speed: 1.8,
                };
            }
            5 => {
                // Dorsal fin circling with water ripples
                c.yaw = 0.35;
                c.cursor = start.add(Vec2::new(40.0, 0.0));
                step(&mut c, 4.8);
                c.yaw = 0.18;
                c.cruise_angle = 0.18 - PI * 0.5;
            }
            _ => {}
        }

        let tile = render_tile(&c);
        let x_off = idx as i32 * panel_w - (SIZE as i32 - panel_w) / 2;
        sheet.draw_pixmap(
            x_off,
            0,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet
        .save_png(out_dir().join("shark_02_actions.png"))
        .unwrap();
}

#[test]
fn generate_shark_snapshot_03_light_dark() {
    let start = Vec2::new(500.0, 500.0);
    // Pure white top half + dark charcoal bottom half across ALL 4 shark variants!
    let panel_w = 240_i32;
    let half_h = 280_u32;
    let mut sheet = Pixmap::new((panel_w * 4) as u32, half_h * 2).unwrap();
    sheet.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = Rect::from_xywh(0.0, half_h as f32, (panel_w * 4) as f32, half_h as f32) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        sheet.fill_rect(dark_rect, &dp, Transform::identity(), None);
    }

    for (idx, &variant) in ALL_SHARK_VARIANTS.iter().enumerate() {
        let mut c = SharkController::new(start);
        c.set_variant(variant);
        c.scale = SHARK_SCALE_DEFAULT;
        c.pos = start;
        c.yaw = 0.72;
        c.cursor = start.add(Vec2::new(0.72_f32.cos() * 48.0, 0.72_f32.sin() * 48.0));
        c.speed_norm = 0.55;
        c.swim_phase = 1.05;

        let tile = render_tile(&c);
        let x_off = idx as i32 * panel_w - (SIZE as i32 - panel_w) / 2;
        let y_shift = -24;
        sheet.draw_pixmap(
            x_off,
            y_shift,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        sheet.draw_pixmap(
            x_off,
            half_h as i32 + y_shift,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    sheet
        .save_png(out_dir().join("shark_03_light_dark.png"))
        .unwrap();
}

#[test]
fn generate_shark_snapshot_04_variants() {
    let start = Vec2::new(500.0, 500.0);
    // 8-panel showcase (4 columns x 2 rows):
    // Columns: Classic, Hammerhead, WhaleShark, Orca
    // Top row: 3/4 front view; Bottom row: crisp side view
    let panel_w = 240_i32;
    let row_h = 280_u32;
    let mut sheet = Pixmap::new((panel_w * 4) as u32, row_h * 2).unwrap();
    sheet.fill(Color::from_rgba8(236, 240, 246, 255));

    let views: [(f32, f32); 2] = [
        (0.92, 0.95), // 3/4 front view
        (0.00, 0.85), // clean side-right profile
    ];

    for (row, &(yaw, swim_phase)) in views.iter().enumerate() {
        for (col, &variant) in ALL_SHARK_VARIANTS.iter().enumerate() {
            let mut c = SharkController::new(start);
            c.set_variant(variant);
            c.scale = SHARK_SCALE_DEFAULT;
            c.pos = start;
            c.yaw = yaw;
            c.cursor = start.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
            c.speed_norm = 0.30;
            c.swim_phase = swim_phase;

            let tile = render_tile(&c);
            let x_off = col as i32 * panel_w - (SIZE as i32 - panel_w) / 2;
            let y_off = row as i32 * row_h as i32 - 24;
            sheet.draw_pixmap(
                x_off,
                y_off,
                tile.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }

    sheet
        .save_png(out_dir().join("shark_04_variants.png"))
        .unwrap();
}

#[test]
fn verify_v062_shark_occlusion_and_bite_targeting() {
    use crate::render::sdf::{stroke_ellipse_rot, stroke_line_masked};

    let start = Vec2::new(500.0, 500.0);

    // 1. Flat horizontal Dash & Bite (NO jumping!): assert mouth hits cursor (< 10 px) & breach_scale == 1.0!
    let run_flat_bite_to_apex = |variant: SharkVariant,
                                 start_pos: Vec2,
                                 cursor: Vec2,
                                 init_yaw: f32|
     -> (SharkController, f32) {
        let mut c = SharkController::new(cursor);
        c.set_variant(variant);
        c.pos = start_pos;
        c.cursor = cursor;
        c.yaw = init_yaw;
        c.on_click(PawSide::Left);
        let dur = match c.state {
            SharkState::Bite { duration, .. } => duration,
            _ => panic!("Expected Bite state"),
        };
        step(&mut c, dur * 0.38);
        let pose = c.evaluate_pose();
        assert!(
            (pose.breach_scale - 1.0).abs() < 1e-4,
            "Flat Dash & Bite must NOT jump/zoom vertically (breach_scale={:.3})",
            pose.breach_scale
        );
        let variant_scale = if variant == SharkVariant::WhaleShark {
            1.70 / 1.28
        } else {
            1.0
        };
        let s_eff = c.scale * 1.15 * variant_scale;
        let (spark_w, _) = pose
            .fx_bite_spark
            .expect("Missing bite spark at chomp apex");
        let proj_off = crate::math::project(spark_w, Vec2::default(), s_eff);
        let mouth_screen = c.pos.add(Vec2::new(proj_off.x, proj_off.y));
        let err = mouth_screen.sub(c.cursor).len();
        println!("Flat Dash & Bite check: {variant:?} -> mouth_err = {err:.2} px");
        assert!(
            err < 10.0,
            "{variant:?} flat Dash & Bite missed cursor by {err:.1}px! mouth={mouth_screen:?}, cursor={cursor:?}, pos={:?}",
            c.pos
        );
        (c, err)
    };

    // 2. Measure flexible 15-joint turning curvature during Walking (Swim) vs Running (FastSwim)!
    let measure_turn_curve = |fast: bool| -> (SharkController, f32) {
        let mut c = SharkController::new(start);
        c.set_variant(SharkVariant::Classic);
        c.pos = start;
        c.yaw = 0.0;
        let lead_dist = if fast { 980.0 } else { 130.0 };
        // Straight approach (smooth cursor moves so cursor_vel stays realistic!)
        for _ in 0..22 {
            c.cursor = c.pos.add(Vec2::new(lead_dist, 0.0));
            c.cursor_vel = Vec2::default();
            c.update(0.016);
        }
        // Sharp 115-deg turn downward-left so full cartilaginous body-to-tail arc develops cleanly!
        let mut best_angle = 0.0_f32;
        for _ in 0..16 {
            c.cursor = c.pos.add(Vec2::new(-lead_dist * 0.35, lead_dist * 0.94));
            c.cursor_vel = Vec2::default();
            c.update(0.016);
            let p = c.evaluate_pose();
            let head_v = p.spine_smooth[0].sub(p.spine_smooth[3]);
            let tail_v = p.spine_smooth[11].sub(p.spine_smooth[14]);
            let h2 = Vec2::new(head_v.x, head_v.z).normalized();
            let t2 = Vec2::new(tail_v.x, tail_v.z).normalized();
            let deg = (h2.x * t2.x + h2.y * t2.y).clamp(-1.0, 1.0).acos().to_degrees();
            if deg > best_angle {
                best_angle = deg;
            }
        }
        println!(
            "Turn curvature ({}): max head-to-tail bend = {best_angle:.1} deg, state={:?}",
            if fast { "FastSwim" } else { "Swim" },
            c.state
        );
        (c, best_angle)
    };
    let (walk_turn, walk_deg) = measure_turn_curve(false);
    let (run_turn, run_deg) = measure_turn_curve(true);
    assert!(matches!(walk_turn.state, SharkState::Swim), "Expected Swim state for walk test, got {:?}", walk_turn.state);
    assert!(matches!(run_turn.state, SharkState::FastSwim), "Expected FastSwim state for run test, got {:?}", run_turn.state);
    assert!(walk_deg > 40.0 && walk_deg < 115.0, "Walking shark turn bend out of realistic flexible range: {walk_deg:.1} deg");
    assert!(run_deg > 55.0, "Running shark turn too stiff: run={run_deg:.1} deg (walk={walk_deg:.1} deg)");

    // Render labeled v0.6.3 Interactive Choice Demo Sheet (for user approval BEFORE rebuild!)
    use crate::ui::text::{draw_text, Align, FontFamily};
    let tw = 240_u32;
    let th = 260_u32;
    let w = tw * 4 + 24;
    let h = 64 + th * 3 + 16;
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(Color::from_rgba8(242, 246, 252, 255));
    draw_text(
        &mut sheet,
        "v0.6.3 鯊魚升級選擇 Demo（確認後才重編 NyanTouch.exe）",
        0, 14, w as i32, 28, 15, true, Align::Center, (22, 36, 56, 255), FontFamily::JhengHei,
    );

    let draw_row = |s: &mut Pixmap, ry: u32, title: &str| {
        let mut p = Paint::default();
        p.set_color(Color::WHITE);
        s.fill_rect(
            Rect::from_xywh(12.0, ry as f32 + 4.0, (w - 24) as f32, (th - 8) as f32).unwrap(),
            &p, Transform::identity(), None,
        );
        draw_text(s, title, 22, ry as i32 + 10, (w - 44) as i32, 20, 12, true, Align::Left, (28, 54, 88, 255), FontFamily::JhengHei);
    };

    // ROW 1: 15-Bone Flexible Turning (Walk vs Run, plus A1 Gentle vs A2 Deep Cartilage Flex!)
    let ry0 = 64_u32;
    draw_row(&mut sheet, ry0, "Row 1：15 節軟骨脊椎柔韌轉彎（跑步門檻已加倍：>1040 衝刺 / >820 維持）");
    let mut walk_a1 = SharkController::new(start);
    walk_a1.pos = start; walk_a1.yaw = 0.25; walk_a1.turn_bend = 0.72; walk_a1.speed_norm = 0.65;
    let mut walk_bones = SharkController::new(start);
    walk_bones.pos = start; walk_bones.yaw = 0.25; walk_bones.turn_bend = 1.15; walk_bones.speed_norm = 0.80; walk_bones.show_bones = true;
    let r1_tiles = [
        (render_tile(&walk_a1), "A1 自然優雅（走路 ~60°）"),
        (render_tile(&walk_turn), "A2 15節柔韌走路實測（推薦）"),
        (render_tile(&walk_bones), "A2 新增 7 節關節骨架檢視"),
        (render_tile(&run_turn), "A2 跑步急轉甩尾（>100°）"),
    ];
    for (ci, (tile, cap)) in r1_tiles.iter().enumerate() {
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 40, ry0 as i32 - 22, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry0 as i32 + th as i32 - 26, tw as i32, 18, 11, true, Align::Center, (66, 74, 88, 255), FontFamily::JhengHei);
    }

    // ROW 2: Splash Comparison (Idle Splash vs B1 Crisp Dynamic Run Splash vs B2 Lively Spray Run Splash)
    let ry1 = 64 + th;
    draw_row(&mut sheet, ry1, "Row 2：跑步水花（改用待機水花美學＋更動感）對照挑選");
    let mut idle_sp = SharkController::new(start);
    idle_sp.pos = start;
    idle_sp.cursor = start.add(Vec2::new(40.0, 0.0));
    step(&mut idle_sp, 4.8);

    let mut run_b1 = SharkController::new(start);
    run_b1.pos = start;
    run_b1.yaw = 0.06;
    for _ in 0..32 {
        run_b1.cursor = run_b1.pos.add(Vec2::new(980.0, 45.0));
        run_b1.cursor_vel = Vec2::default();
        run_b1.update(0.016);
    }
    // B1 (current dynamic idle-style splash)
    let t_b1 = render_tile(&run_b1);
    // B1 turning in FastSwim (flex + dynamic splash together!)
    let t_b1_turn = render_tile(&run_turn);
    // B2 preview: boost extra droplets & wider ripples on a cloned pose for visual comparison!
    let mut b2_pose = run_b1.evaluate_pose();
    let extra_rips: Vec<super::SharkRipple> = b2_pose.ripples.iter().take(6).map(|r| super::SharkRipple {
        world_xz: r.world_xz.add(Vec2::new(-10.0, 4.0)),
        dir_xz: r.dir_xz,
        progress: (r.progress + 0.18).min(0.95),
        alpha: r.alpha * 0.95,
        seed: r.seed ^ 0x4242_1337,
        turn_bias: r.turn_bias,
    }).collect();
    b2_pose.ripples.extend(extra_rips);
    let mut t_b2 = Pixmap::new(SIZE, SIZE).unwrap();
    render_shark(&mut t_b2, &b2_pose, run_b1.scale, false);

    let r2_tiles = [
        (render_tile(&idle_sp), "對照：現行待機水花"),
        (t_b1, "B1 清脆動感跑步水花（推薦）"),
        (t_b1_turn, "B1 跑步急轉＋動態水花"),
        (t_b2, "B2 更密更澎湃雙軌漣漪"),
    ];
    for (ci, (tile, cap)) in r2_tiles.iter().enumerate() {
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 40, ry1 as i32 - 22, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry1 as i32 + th as i32 - 26, tw as i32, 18, 11, true, Align::Center, (66, 74, 88, 255), FontFamily::JhengHei);
    }

    // ROW 3: Flat Horizontal Dash & Bite (NO Jumping!) C1 Flat Straight vs C2 Slight Side-Roll Snap
    let ry2 = 64 + th * 2;
    draw_row(&mut sheet, ry2, "Row 3：無跳躍水平直衝撲咬（紅心＝游標實際位置，jump_y = 0）");
    let draw_crosshair = |tile: &mut Pixmap, c: &SharkController| {
        let cx = SIZE as f32 * 0.5 + (c.cursor.x - c.pos.x);
        let cy = SIZE as f32 * 0.64 + (c.cursor.y - c.pos.y);
        let red = Color::from_rgba8(232, 34, 48, 255);
        stroke_ellipse_rot(tile, cx, cy, 8.0, 8.0, 0.0, 2.0, red);
        stroke_line_masked(tile, cx - 14.0, cy, cx + 14.0, cy, 2.0, red, None);
        stroke_line_masked(tile, cx, cy - 14.0, cx, cy + 14.0, 2.0, red, None);
    };

    let (c1_r, e1) = run_flat_bite_to_apex(SharkVariant::Classic, Vec2::new(410.0, 500.0), start, 0.0);
    let mut t_c1_r = render_tile(&c1_r);
    draw_crosshair(&mut t_c1_r, &c1_r);

    let (c1_l, e2) = run_flat_bite_to_apex(SharkVariant::Classic, Vec2::new(595.0, 495.0), start, PI);
    let mut t_c1_l = render_tile(&c1_l);
    draw_crosshair(&mut t_c1_l, &c1_l);

    let (c1_ws, e3) = run_flat_bite_to_apex(SharkVariant::WhaleShark, Vec2::new(400.0, 500.0), start, 0.0);
    let mut t_c1_ws = render_tile(&c1_ws);
    draw_crosshair(&mut t_c1_ws, &c1_ws);

    // C2: Same flat zero-jump dash, with expressive ±0.36 rad side roll showing teeth toward viewer!
    let mut c2_pose = c1_r.evaluate_pose();
    c2_pose.roll += 0.36;
    for r in &mut c2_pose.spine_rolls {
        *r += 0.36;
    }
    let mut t_c2 = Pixmap::new(SIZE, SIZE).unwrap();
    render_shark(&mut t_c2, &c2_pose, c1_r.scale, false);
    draw_crosshair(&mut t_c2, &c1_r);

    let r3_tiles = [
        (t_c1_r, format!("C1 平衝直咬右向（誤差 {e1:.1}px）")),
        (t_c1_l, format!("C1 平衝直咬左向（誤差 {e2:.1}px）")),
        (t_c1_ws, format!("C1 鯨鯊平衝直咬（誤差 {e3:.1}px）")),
        (t_c2, "C2 無跳躍＋側傾展齒撲咬".to_string()),
    ];
    for (ci, (tile, cap)) in r3_tiles.iter().enumerate() {
        let tx = 12 + ci as i32 * tw as i32;
        sheet.draw_pixmap(tx - 40, ry2 as i32 - 22, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        draw_text(&mut sheet, cap, tx, ry2 as i32 + th as i32 - 26, tw as i32, 18, 11, true, Align::Center, (66, 74, 88, 255), FontFamily::JhengHei);
    }

    sheet
        .save_png(out_dir().join("v063_shark_demo_choices.png"))
        .unwrap();
}

#[test]
fn orca_has_symmetric_horizontal_flukes_and_vertical_swim_wave() {
    let start = Vec2::new(500.0, 500.0);
    let mut orca = SharkController::new(start);
    orca.set_variant(SharkVariant::Orca);
    orca.yaw = 0.0;
    orca.bank_roll = 0.0;

    // Verify 90-degree horizontal left/right fluke symmetry in upright straight pose (yaw = 0)
    let pose0 = orca.evaluate_pose();
    let root = pose0.caudal[0];
    let left_tip = pose0.caudal[2];
    let right_tip = pose0.caudal[4];
    let left_mid = pose0.caudal[1];
    let right_mid = pose0.caudal[3];
    assert!(
        (left_tip.y - right_tip.y).abs() < 0.05 && (left_mid.y - right_mid.y).abs() < 0.05,
        "Orca flukes should lie horizontally (equal Y): left={left_tip:?}, right={right_tip:?}"
    );
    assert!(
        ((left_tip.z - root.z) + (right_tip.z - root.z)).abs() < 0.05,
        "Orca left and right flukes must be symmetric about center: left_dz={}, right_dz={}",
        left_tip.z - root.z,
        right_tip.z - root.z
    );
    assert!(
        (right_tip.z - left_tip.z).abs() > 36.0,
        "Orca horizontal fluke span too narrow: {:.2}",
        (right_tip.z - left_tip.z).abs()
    );

    // Verify dorsoventral (up-down Y) whale swimming motion dominates over lateral sway
    orca.pos = Vec2::new(start.x - 100.0, start.y);
    orca.cursor = start;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for step_i in 0..80 {
        orca.on_mouse_move(orca.cursor.add(Vec2::new(9.0, 0.0)));
        orca.update(0.016);
        if step_i < 25 {
            continue;
        }
        let p = orca.evaluate_pose();
        let rel = p.spine[7].sub(p.spine[3]).rotate_y(-p.yaw);
        min_y = min_y.min(rel.y);
        max_y = max_y.max(rel.y);
        min_z = min_z.min(rel.z);
        max_z = max_z.max(rel.z);
    }
    let y_range = max_y - min_y;
    let z_range = max_z - min_z;
    assert!(
        y_range > 6.0,
        "Orca tail should undulate vertically (dorsoventral whale stroke), got Y range {y_range:.2}"
    );
    assert!(
        y_range > z_range * 3.0,
        "Orca swimming should be predominantly vertical (not lateral fish wiggle): Y={y_range:.2}, Z={z_range:.2}"
    );
}

#[test]
fn shark_fast_swim_diagonal_and_uturn_align_with_25d_projection() {
    let start = Vec2::new(200.0, 200.0);
    let mut s = SharkController::new(start);
    s.pos = start;

    // 1. Diagonal 45° sprint: projected 3D nose tangent must match screen travel vector (zero 24° crab-slide!)
    let mut cur = start;
    for _ in 0..45 {
        cur = cur.add(Vec2::new(24.0, 24.0));
        s.on_mouse_move(cur);
        s.update(0.016);
    }
    assert!(
        matches!(s.state, SharkState::FastSwim),
        "Expected FastSwim during diagonal sprint, got {:?} (vel={:?})",
        s.state,
        s.vel
    );
    let vel_ang = s.vel.y.atan2(s.vel.x);
    let pose = s.evaluate_pose();
    let p_head = crate::math::project(pose.spine[0], Vec2::default(), 1.0);
    let p_mid = crate::math::project(pose.spine[3], Vec2::default(), 1.0);
    let proj_ang = (p_head.y - p_mid.y).atan2(p_head.x - p_mid.x);
    let slip_deg = crate::math::wrap_angle(proj_ang - vel_ang).abs().to_degrees();
    assert!(
        slip_deg < 11.0,
        "Expected perspective-aligned diagonal swim (< 11° slip, was ~24.5° crab-slide), got {slip_deg:.1}°"
    );

    // 2. Sharp 180° U-turn during FastSwim: decelerates into apex while staying submerged & banking cleanly
    let pre_turn_spd = s.vel.len();
    let reverse_target = s.pos.add(Vec2::new(-520.0, -520.0));
    s.on_mouse_move(reverse_target);
    let mut min_turn_spd = f32::INFINITY;
    let mut max_bank = 0.0_f32;
    let mut stayed_fast = false;
    for _ in 0..22 {
        s.update(0.016);
        min_turn_spd = min_turn_spd.min(s.vel.len());
        max_bank = max_bank.max(s.bank_roll.abs());
        if matches!(s.state, SharkState::FastSwim) && s.yaw_vel.abs() > 2.5 {
            stayed_fast = true;
        }
    }
    assert!(stayed_fast, "Shark should stay in FastSwim while carving a sharp apex turn");
    assert!(
        min_turn_spd < pre_turn_spd * 0.85,
        "Expected smooth cornering deceleration into U-turn apex (pre={pre_turn_spd:.0}, min={min_turn_spd:.0})"
    );
    assert!(
        max_bank > 0.45,
        "Expected visible hydrofoil banking roll during FastSwim U-turn, got {max_bank:.2} rad"
    );
}

#[test]
#[ignore = "performance benchmark; run with --ignored --nocapture"]
fn bench_shark_turning_perf() {
    use std::time::Instant;
    let start = Vec2::new(500.0, 500.0);

    let bench = |label: &str, variant: SharkVariant, fast: bool, turn: bool| {
        let mut c = SharkController::new(start);
        c.set_variant(variant);
        c.pos = start;
        c.yaw = 0.0;
        let lead = if fast { 980.0 } else { 150.0 };
        for _ in 0..24 {
            c.cursor = c.pos.add(Vec2::new(lead, 0.0));
            c.cursor_vel = Vec2::default();
            c.update(0.016);
        }
        if turn {
            for _ in 0..10 {
                c.cursor = c.pos.add(Vec2::new(-lead * 0.35, lead * 0.94));
                c.cursor_vel = Vec2::default();
                c.update(0.016);
            }
        }
        let pose = c.evaluate_pose();
        let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
        // Warmup
        for _ in 0..5 {
            render_shark(&mut pm, &pose, c.scale, false);
        }
        let iters = 80;
        let t0 = Instant::now();
        for _ in 0..iters {
            render_shark(&mut pm, &pose, c.scale, false);
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / iters as f64;
        println!("PERF [{label}]: {avg_ms:.3} ms/frame (submerge={:.2})", pose.submerge);
    };

    bench("Classic Straight Swim", SharkVariant::Classic, false, false);
    bench("Classic Sharp Turn   ", SharkVariant::Classic, false, true);
    bench("Classic FastSwim Turn", SharkVariant::Classic, true, true);
    bench("WhaleShark Sharp Turn", SharkVariant::WhaleShark, false, true);
}

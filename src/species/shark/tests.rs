use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, PixmapPaint, Rect, Transform};

use crate::math::Vec2;
use crate::species::{CompanionSpecies, PawSide, SpeciesKind};

use super::{render_shark, SharkController, SharkState, SHARK_SCALE_DEFAULT};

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

    // 2. Click -> playful open-mouth bite state & bite spark
    let mut bite = SharkController::new(start);
    bite.on_click(PawSide::Left);
    step(&mut bite, 0.18);
    let bp = bite.evaluate_pose();
    assert!(
        matches!(bite.state, SharkState::Bite { .. }),
        "Expected Bite state after click, got {:?}",
        bite.state
    );
    assert!(
        bp.mouth_open > 0.75,
        "Expected wide open mouth during Bite peak, got {:.2}",
        bp.mouth_open
    );
    assert!(bp.fx_bite_spark.is_some(), "Expected bite comic spark FX at chomp peak");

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

    // 4. Idle -> Dorsal-fin circling cruise & low-power sleeping flag
    let mut idle = SharkController::new(start);
    idle.pos = start;
    idle.cursor = start.add(Vec2::new(40.0, 0.0));
    step(&mut idle, 4.6);
    assert!(
        matches!(idle.state, SharkState::DorsalCruise),
        "Expected DorsalCruise when idle, got {:?}",
        idle.state
    );
    assert!(idle.is_sleeping(), "Expected low-power is_sleeping() in settled DorsalCruise");
    let ip0 = idle.evaluate_pose();
    assert!(ip0.submerge > 0.85, "Expected submerged dorsal cruise pose, got {:.2}", ip0.submerge);
    step(&mut idle, 0.6);
    let ip1 = idle.evaluate_pose();
    let orbit_move = ip1.spine[3].sub(ip0.spine[3]).len();
    assert!(orbit_move > 1.5, "Expected shark to cruise in a circle during DorsalCruise");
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
                // Open-mouth bite chomp
                c.yaw = 0.82;
                c.cursor = start.add(Vec2::new(0.82_f32.cos() * 48.0, 0.82_f32.sin() * 48.0));
                c.state = SharkState::Bite {
                    timer: 0.24,
                    duration: 0.54,
                    side: PawSide::Left,
                };
            }
            3 => {
                // Barrel roll 90° (belly rotated toward camera: roll = -PI/2 -> turns = -0.25)
                c.yaw = 0.0;
                c.cursor = start.add(Vec2::new(55.0, 0.0));
                c.state = SharkState::BarrelRoll {
                    turns: -0.25,
                    target_turns: -1.0,
                    speed: -1.8,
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
    // Pure white top half + dark charcoal bottom half (4 poses each)
    let panel_w = 240_i32;
    let half_h = 280_u32;
    let mut sheet = Pixmap::new((panel_w * 4) as u32, half_h * 2).unwrap();
    sheet.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = Rect::from_xywh(0.0, half_h as f32, (panel_w * 4) as f32, half_h as f32) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        sheet.fill_rect(dark_rect, &dp, Transform::identity(), None);
    }

    for idx in 0..4 {
        let mut c = SharkController::new(start);
        c.scale = SHARK_SCALE_DEFAULT;
        c.pos = start;

        match idx {
            0 => {
                // 3/4 front swimming
                c.yaw = 0.85;
                c.cursor = start.add(Vec2::new(0.85_f32.cos() * 48.0, 0.85_f32.sin() * 48.0));
                c.speed_norm = 0.65;
                c.swim_phase = 1.1;
            }
            1 => {
                // Playful open-mouth bite chomp (side-3/4 angle)
                c.yaw = 0.55;
                c.cursor = start.add(Vec2::new(0.55_f32.cos() * 48.0, 0.55_f32.sin() * 48.0));
                c.state = SharkState::Bite {
                    timer: 0.24,
                    duration: 0.54,
                    side: PawSide::Left,
                };
            }
            2 => {
                // Barrel roll 180° belly-up (proves 100%-opaque creamy belly + crisp dark ink on pure white!)
                c.yaw = 0.08;
                c.cursor = start.add(Vec2::new(50.0, 4.0));
                c.state = SharkState::BarrelRoll {
                    turns: 0.50,
                    target_turns: 1.0,
                    speed: 1.8,
                };
            }
            3 => {
                // Dorsal fin circling over water ripples
                c.yaw = 0.20;
                c.cursor = start.add(Vec2::new(40.0, 0.0));
                step(&mut c, 4.8);
                c.yaw = 0.15;
                c.cruise_angle = 0.15 - PI * 0.5;
            }
            _ => {}
        }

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

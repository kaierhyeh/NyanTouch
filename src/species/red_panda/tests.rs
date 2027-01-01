use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, Transform};

use crate::math::Vec2;
use crate::species::{CompanionSpecies, PawSide, SpeciesKind};

use super::render::render_red_panda;
use super::{RedPandaController, RedPandaState, SCALE_DEFAULT};

const SIZE: u32 = 320;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn step(ctrl: &mut RedPandaController, secs: f32) {
    let n = (secs / 0.016).ceil() as usize;
    for _ in 0..n {
        ctrl.update(0.016);
    }
}

fn render_tile(ctrl: &RedPandaController) -> Pixmap {
    let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
    let pose = ctrl.evaluate_pose();
    render_red_panda(&mut tile, &pose, ctrl.scale, ctrl.show_bones);
    let opaque = tile.data().chunks_exact(4).filter(|p| p[3] > 200).count();
    assert!(
        opaque > 1500,
        "Red Panda tile rendered unexpectedly few opaque pixels ({opaque})"
    );
    tile
}

#[test]
fn red_panda_trait_object_safety_and_behaviors() {
    let start = Vec2::new(500.0, 500.0);
    let mut pet: Box<dyn CompanionSpecies> = Box::new(RedPandaController::new(start));

    assert_eq!(pet.kind(), SpeciesKind::RedPanda);
    assert!(!pet.paused());
    assert!(pet.show_dot());
    assert!(!pet.show_bones());

    pet.set_scale(1.30);
    assert!((pet.scale() - 1.30).abs() < 1e-4);

    pet.on_mouse_move(start.add(Vec2::new(60.0, 20.0)));
    pet.on_left_down();
    assert_eq!(pet.take_sound_cue(), Some(crate::species::SoundCue::PawTap));
    pet.update(0.016);
    pet.on_left_up();
    pet.on_click(PawSide::Left);
    pet.update(0.016);
    pet.on_wheel(120);
    pet.update(0.016);
    // Muted volume change must not emit sound; unmuted emits Chirp
    let _ = pet.take_sound_cue();
    pet.on_volume_key(false);
    assert_eq!(pet.take_sound_cue(), None);
    pet.on_volume_key(true);
    assert_eq!(pet.take_sound_cue(), Some(crate::species::SoundCue::Chirp));
    pet.update(0.016);
    pet.set_system_loading(true);
    pet.update(0.016);
    pet.set_system_loading(false);

    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    pet.render(&mut pm);
    let opaque = pm.data().chunks_exact(4).filter(|p| p[3] > 200).count();
    assert!(opaque > 1500, "Polymorphic render drew too few opaque pixels: {opaque}");

    let dot = pet.render_cursor_dot(24);
    let dot_opaque = dot.data().chunks_exact(4).filter(|p| p[3] > 0).count();
    assert!(dot_opaque > 30, "Cursor dot drew too few pixels: {dot_opaque}");

    pet.set_paused(true);
    assert!(pet.paused());
    pet.set_show_dot(false);
    assert!(!pet.show_dot());
    pet.set_show_bones(true);
    assert!(pet.show_bones());

    // Verify middle-click Standing Threat Pose + raised front paw height > head/chest level
    let mut rp = RedPandaController::new(start);
    rp.reset_stance(PI * 0.5);
    rp.pos = start;
    rp.cursor = start.add(Vec2::new(0.0, 60.0));
    rp.on_click(PawSide::Both);
    assert!(matches!(
        rp.state,
        RedPandaState::StandingThreat {
            from_shake: false,
            ..
        }
    ));
    step(&mut rp, 0.55);
    let threat_pose = rp.evaluate_pose();
    assert!(
        threat_pose.threat_blend > 0.85,
        "Standing threat blend did not reach full height: {:.2}",
        threat_pose.threat_blend
    );
    assert!(
        threat_pose.legs[0].paw.y > threat_pose.head.y && threat_pose.legs[1].paw.y > threat_pose.head.y,
        "Raised front paws must be above head level! fl={:.1}, fr={:.1}, head={:.1}",
        threat_pose.legs[0].paw.y,
        threat_pose.legs[1].paw.y,
        threat_pose.head.y
    );
    assert!(
        threat_pose.legs[0].paw.y > threat_pose.spine[4].y + 12.0,
        "Raised front paws must be well above chest level! fl={:.1}, chest={:.1}",
        threat_pose.legs[0].paw.y,
        threat_pose.spine[4].y
    );

    // Verify mouse-shake triggered Standing Threat Pose
    let mut shaker = RedPandaController::new(start);
    shaker.reset_stance(PI * 0.5);
    shaker.pos = start;
    shaker.cursor = start.add(Vec2::new(0.0, 50.0));
    let mut cur_x = start.x;
    for i in 0..10 {
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        for _ in 0..4 {
            cur_x += dir * 24.0;
            shaker.update(0.016);
            shaker.on_mouse_move(Vec2::new(cur_x, start.y + 50.0));
        }
    }
    assert!(
        matches!(
            shaker.state,
            RedPandaState::StandingThreat {
                from_shake: true,
                ..
            }
        ),
        "Rapid mouse shake failed to trigger StandingThreat! state = {:?}",
        shaker.state
    );

    // Verify curled sleep state
    let mut sleeper = RedPandaController::new(start);
    sleeper.reset_stance(0.65);
    sleeper.pos = start;
    sleeper.cursor = start.add(Vec2::new(30.0, 20.0));
    step(&mut sleeper, 5.2);
    assert!(
        sleeper.is_sleeping(),
        "Red Panda failed to enter sleeping state after idle! state = {:?}, sleep_blend = {:.2}",
        sleeper.state,
        sleeper.sleep_blend
    );
}

#[test]
fn red_panda_snapshots_all_views_actions_and_contrast() {
    let start = Vec2::new(500.0, 500.0);

    // --- 1. red_panda_01_multi_angle.png ---
    // 6-panel strip: front, 3/4 front, side right, side left, 3/4 back (ringed tail), sitting
    let mut multi = Pixmap::new(1320, 300).unwrap();
    multi.fill(Color::from_rgba8(236, 240, 246, 255));
    let angles: [(&str, f32, bool); 6] = [
        ("front", PI * 0.5, false),
        ("front34", 0.72, false),
        ("side_right", 0.0, false),
        ("side_left", PI, false),
        ("back34", -0.88, false),
        ("sit", 0.78, true),
    ];
    for (idx, &(_, yaw, is_sit)) in angles.iter().enumerate() {
        let mut rp = RedPandaController::new(start);
        rp.scale = SCALE_DEFAULT;
        rp.reset_stance(yaw);
        rp.pos = start;
        rp.cursor = start.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
        if is_sit {
            step(&mut rp, 2.0);
        } else {
            step(&mut rp, 0.25);
        }
        let tile = render_tile(&rp);
        multi.draw_pixmap(
            (idx as i32) * 214 - 38,
            -16,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    multi
        .save_png(out_dir().join("red_panda_01_multi_angle.png"))
        .unwrap();

    // --- 2. red_panda_02_actions.png ---
    // 6-panel strip: walk gait, standing threat front, standing threat 3/4, shake-triggered threat, single-paw swipe, curled ringed-tail sleep
    let mut actions = Pixmap::new(1320, 300).unwrap();
    actions.fill(Color::from_rgba8(236, 240, 246, 255));
    let action_modes = [
        "walk",
        "threat_front",
        "threat_34",
        "shake_threat",
        "paw_swipe",
        "sleep",
    ];
    for (idx, &mode) in action_modes.iter().enumerate() {
        let mut rp = RedPandaController::new(start);
        rp.scale = SCALE_DEFAULT;
        match mode {
            "walk" => {
                rp.reset_stance(0.25);
                rp.pos = start;
                for _ in 0..18 {
                    rp.on_mouse_move(rp.cursor.add(Vec2::new(9.0, 2.2)));
                    step(&mut rp, 0.016);
                }
            }
            "threat_front" => {
                rp.reset_stance(PI * 0.5);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(0.0, 60.0));
                rp.on_click(PawSide::Both);
                step(&mut rp, 0.55);
            }
            "threat_34" => {
                rp.reset_stance(0.85);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(0.85_f32.cos() * 60.0, 0.85_f32.sin() * 60.0));
                rp.on_click(PawSide::Both);
                step(&mut rp, 0.62);
            }
            "shake_threat" => {
                rp.reset_stance(2.15);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(2.15_f32.cos() * 55.0, 2.15_f32.sin() * 55.0));
                let mut cur_x = rp.cursor.x;
                for i in 0..10 {
                    let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
                    for _ in 0..4 {
                        cur_x += dir * 24.0;
                        rp.update(0.016);
                        rp.on_mouse_move(Vec2::new(cur_x, rp.cursor.y));
                    }
                }
                step(&mut rp, 0.48);
            }
            "paw_swipe" => {
                rp.reset_stance(0.75);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(0.75_f32.cos() * 48.0, 0.75_f32.sin() * 48.0));
                rp.on_click(PawSide::Right);
                step(&mut rp, 0.24);
            }
            "sleep" => {
                rp.reset_stance(0.75);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(30.0, 20.0));
                step(&mut rp, 5.2);
            }
            _ => {}
        }
        let tile = render_tile(&rp);
        actions.draw_pixmap(
            (idx as i32) * 214 - 38,
            -16,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    actions
        .save_png(out_dir().join("red_panda_02_actions.png"))
        .unwrap();

    // --- 3. red_panda_03_light_dark.png ---
    // Pure white top half + dark charcoal bottom half (4 poses each)
    let mut ld = Pixmap::new(920, 560).unwrap();
    ld.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = tiny_skia::Rect::from_xywh(0.0, 280.0, 920.0, 280.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        ld.fill_rect(dark_rect, &dp, Transform::identity(), None);
    }

    let contrast_modes = ["front34", "threat", "back34", "sleep"];
    for (idx, &mode) in contrast_modes.iter().enumerate() {
        let mut rp = RedPandaController::new(start);
        rp.scale = SCALE_DEFAULT;
        match mode {
            "front34" => {
                rp.reset_stance(0.75);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(32.0, 30.0));
                step(&mut rp, 0.25);
            }
            "threat" => {
                rp.reset_stance(PI * 0.5);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(0.0, 60.0));
                rp.on_click(PawSide::Both);
                step(&mut rp, 0.55);
            }
            "back34" => {
                let y = -0.88_f32;
                rp.reset_stance(y);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(y.cos() * 44.0, y.sin() * 44.0));
                step(&mut rp, 0.25);
            }
            "sleep" => {
                rp.reset_stance(0.75);
                rp.pos = start;
                rp.cursor = start.add(Vec2::new(30.0, 20.0));
                step(&mut rp, 5.2);
            }
            _ => {}
        }
        let tile = render_tile(&rp);
        let x = (idx as i32) * 224 - 36;
        ld.draw_pixmap(
            x,
            -26,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        ld.draw_pixmap(
            x,
            254,
            tile.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    ld.save_png(out_dir().join("red_panda_03_light_dark.png"))
        .unwrap();
}

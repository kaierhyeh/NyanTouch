use std::f32::consts::PI;

use tiny_skia::{Color, Paint, Pixmap, PixmapPaint, Transform};

use crate::math::Vec2;
use crate::species::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};

use super::{render_sparrow, SparrowController, SparrowState, SCALE_DEFAULT};

const SIZE: u32 = 320;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn step(ctrl: &mut SparrowController, secs: f32) {
    let n = (secs / 0.016).ceil() as usize;
    for _ in 0..n {
        ctrl.update(0.016);
    }
}

fn render_tile(ctrl: &SparrowController) -> Pixmap {
    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    let pose = ctrl.evaluate_pose();
    render_sparrow(&mut pm, &pose, ctrl.scale, ctrl.show_bones);
    pm
}

fn count_opaque(pm: &Pixmap) -> usize {
    pm.data().chunks_exact(4).filter(|p| p[3] > 200).count()
}

#[test]
fn sparrow_trait_object_safety_and_behaviors() {
    let start = Vec2::new(500.0, 500.0);

    // 1. Object safety through Box<dyn CompanionSpecies>
    let mut pet: Box<dyn CompanionSpecies> = Box::new(SparrowController::new(start));
    assert_eq!(pet.kind(), SpeciesKind::Sparrow);
    assert!(!pet.paused());
    assert!(pet.show_dot());
    assert!(!pet.show_bones());
    assert!(!pet.is_sleeping());

    pet.set_scale(1.35);
    assert!((pet.scale() - 1.35).abs() < 1e-4);
    pet.set_paused(true);
    assert!(pet.paused());
    pet.set_paused(false);
    pet.set_show_dot(false);
    assert!(!pet.show_dot());
    pet.set_show_bones(true);
    assert!(pet.show_bones());

    let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
    pet.render(&mut pm);
    assert!(
        count_opaque(&pm) > 2500,
        "Sparrow polymorphic render drew too few solid pixels: {}",
        count_opaque(&pm)
    );

    let dot = pet.render_cursor_dot(24);
    assert!(
        dot.data().chunks_exact(4).filter(|p| p[3] > 0).count() > 40,
        "Sparrow cursor dot drew too few pixels"
    );

    // Volume key triggers Chirp + SoundCue::Chirp
    pet.on_volume_key(true);
    assert_eq!(pet.take_sound_cue(), Some(SoundCue::Chirp));
    pet.update(0.12);

    // Loading state
    pet.set_system_loading(true);
    pet.update(0.12);
    pet.set_system_loading(false);

    // 2. Slow movement -> Both-feet Hopping (airborne height > 0)
    let mut hop_c = SparrowController::new(start);
    hop_c.set_facing(0.0);
    let mut max_hop_y = 0.0_f32;
    let mut saw_hop_state = false;
    for _ in 0..36 {
        hop_c.on_mouse_move(hop_c.cursor.add(Vec2::new(3.2, 0.0)));
        hop_c.update(0.016);
        if matches!(hop_c.state, SparrowState::Hop) {
            saw_hop_state = true;
        }
        max_hop_y = max_hop_y.max(hop_c.evaluate_pose().airborne_y);
    }
    assert!(saw_hop_state, "Slow movement did not enter SparrowState::Hop!");
    assert!(
        max_hop_y > 12.0,
        "Both-feet hopping airborne height too low: {max_hop_y:.2}"
    );

    // 3. High-speed cursor movement -> Rapid Wing-Flap Low Glide
    let mut flap_c = SparrowController::new(start);
    flap_c.set_facing(0.0);
    let mut saw_flap = false;
    let mut min_flap_ang = 0.0_f32;
    let mut max_flap_ang = 0.0_f32;
    for _ in 0..32 {
        flap_c.on_mouse_move(flap_c.cursor.add(Vec2::new(22.0, 0.0)));
        flap_c.update(0.016);
        if matches!(flap_c.state, SparrowState::FlapGlide) {
            saw_flap = true;
        }
        let pose = flap_c.evaluate_pose();
        min_flap_ang = min_flap_ang.min(pose.wings[0].flap_angle);
        max_flap_ang = max_flap_ang.max(pose.wings[0].flap_angle);
    }
    assert!(
        saw_flap,
        "Fast cursor chase did not enter SparrowState::FlapGlide! state={:?}",
        flap_c.state
    );
    assert!(
        max_flap_ang > 0.55 && min_flap_ang < -0.50,
        "Rapid wing flapping range too weak: [{min_flap_ang:.2}, {max_flap_ang:.2}]"
    );

    // 4. Clicks -> Head-tilt Rapid Ground Peck (chains on repeated clicks)
    let mut peck_c = SparrowController::new(start);
    peck_c.set_facing(0.35);
    peck_c.on_left_down();
    step(&mut peck_c, 0.14);
    let p1 = peck_c.evaluate_pose();
    assert!(
        p1.body_pitch < -0.35 && p1.head_pitch_rel < -0.35,
        "Peck did not dip beak downward! body_pitch={:.2}, head_pitch={:.2}",
        p1.body_pitch,
        p1.head_pitch_rel
    );
    peck_c.on_click(PawSide::Right);
    step(&mut peck_c, 0.04);
    match peck_c.state {
        SparrowState::Peck { combo, .. } => assert!(combo >= 2, "Repeated clicks did not chain pecks!"),
        other => panic!("Expected chained SparrowState::Peck, got {other:?}"),
    }

    // 5. Scroll wheel -> Whole-ball Rolling
    let mut roll_c = SparrowController::new(start);
    roll_c.set_facing(0.2);
    roll_c.on_wheel(-120);
    let mut max_abs_pitch = 0.0_f32;
    let mut min_feet_vis = 1.0_f32;
    for _ in 0..45 {
        roll_c.update(0.016);
        let p = roll_c.evaluate_pose();
        max_abs_pitch = max_abs_pitch.max(p.body_pitch.abs());
        min_feet_vis = min_feet_vis.min(p.feet[0].visibility);
    }
    assert!(
        max_abs_pitch > PI,
        "Whole-ball wheel roll did not spin over half a revolution! max_pitch={max_abs_pitch:.2}"
    );
    assert!(
        min_feet_vis < 0.15,
        "Whole-ball roll did not tuck feet away! min_feet_vis={min_feet_vis:.2}"
    );

    // 6. Idle timeout -> Ultra-round Mochi Puff-ball Sleep (hidden feet + expanded radii + is_sleeping)
    let mut sleep_c = SparrowController::new(start);
    sleep_c.set_facing(0.65);
    let perched = sleep_c.evaluate_pose();
    step(&mut sleep_c, 5.2);
    assert!(
        sleep_c.is_sleeping(),
        "Sparrow failed to enter mochi puff-ball sleep! state={:?}, puff={:.2}",
        sleep_c.state,
        sleep_c.puff_blend
    );
    let sleeping = sleep_c.evaluate_pose();
    assert!(
        sleeping.chest_r > perched.chest_r + 2.5,
        "Mochi sleep did not puff body outward! perched={:.2}, sleep={:.2}",
        perched.chest_r,
        sleeping.chest_r
    );
    assert!(
        sleeping.feet[0].visibility < 0.02 && sleeping.feet[1].visibility < 0.02,
        "Mochi sleep did not tuck both feet completely away! vis={:.3}, {:.3}",
        sleeping.feet[0].visibility,
        sleeping.feet[1].visibility
    );
    assert!(sleeping.fx_zzz > 0.85, "Mochi sleep missing floating Zzz FX");
}

#[test]
fn generate_sparrow_snapshots() {
    let start = Vec2::new(500.0, 500.0);

    // -------------------------------------------------------------------------
    // Snapshot 1: sparrow_01_multi_angle.png (6-panel strip)
    // Front, 3/4 front, side right, side left, 3/4 back (perky tail), perched idle
    // -------------------------------------------------------------------------
    let mut s1 = Pixmap::new(1260, 290).unwrap();
    s1.fill(Color::from_rgba8(236, 240, 246, 255));
    let angles: [f32; 6] = [
        PI * 0.5,   // Front
        0.72,       // 3/4 Front
        0.0,        // Side Right
        PI,         // Side Left
        -2.38,      // 3/4 Back (perky tail, zero clipped eyes!)
        2.32,       // Perched Idle 3/4 Left-Front
    ];
    for (idx, &yaw) in angles.iter().enumerate() {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(yaw);
        step(&mut c, 0.25);
        let tile = render_tile(&c);
        assert!(count_opaque(&tile) > 2200, "Multi-angle panel {idx} too sparse");
        s1.draw_pixmap(
            (idx as i32) * 206 - 48,
            -28,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    s1.save_png(out_dir().join("sparrow_01_multi_angle.png"))
        .unwrap();

    // -------------------------------------------------------------------------
    // Snapshot 2: sparrow_02_actions.png (6-panel strip)
    // 1. Mid-air both-feet hop
    // 2. Fast wing-flap upstroke
    // 3. Fast wing-flap downstroke
    // 4. Head-tilt rapid ground peck
    // 5. Rolling ball tumble
    // 6. Ultra-round mochi puff-ball sleep
    // -------------------------------------------------------------------------
    let mut s2 = Pixmap::new(1260, 290).unwrap();
    s2.fill(Color::from_rgba8(236, 240, 246, 255));

    // Panel 0: Mid-air both-feet hop apex
    let tile_hop = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.28);
        c.state = SparrowState::Hop;
        c.hop_blend = 1.0;
        c.hop_phase = 0.46; // Peak airborne arc with tucked feet
        render_tile(&c)
    };

    // Panel 1: Fast wing-flap UPSTROKE
    let tile_flap_up = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.78);
        c.state = SparrowState::FlapGlide;
        c.flap_blend = 1.0;
        c.hover_height = 16.5;
        c.flap_phase = 0.25; // sin(PI/2) = +1.0 -> full upstroke!
        render_tile(&c)
    };

    // Panel 2: Fast wing-flap DOWNSTROKE
    let tile_flap_down = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.78);
        c.state = SparrowState::FlapGlide;
        c.flap_blend = 1.0;
        c.hover_height = 16.5;
        c.flap_phase = 0.75; // sin(3*PI/2) = -1.0 -> full downstroke!
        render_tile(&c)
    };

    // Panel 3: Head-tilt rapid ground peck with comic tap/crumb sparks
    let tile_peck = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.22);
        c.on_click(PawSide::Right);
        step(&mut c, 0.145);
        render_tile(&c)
    };

    // Panel 4: Whole-ball rolling tumble
    let tile_roll = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.20);
        c.on_wheel(-120);
        step(&mut c, 0.26);
        render_tile(&c)
    };

    // Panel 5: Ultra-round mochi puff-ball sleep
    let tile_sleep = {
        let mut c = SparrowController::new(start);
        c.scale = SCALE_DEFAULT;
        c.set_facing(0.72);
        step(&mut c, 5.4);
        assert!(c.is_sleeping());
        render_tile(&c)
    };

    for (idx, tile) in [
        tile_hop,
        tile_flap_up,
        tile_flap_down,
        tile_peck,
        tile_roll,
        tile_sleep,
    ]
    .iter()
    .enumerate()
    {
        assert!(count_opaque(tile) > 2200, "Action panel {idx} too sparse");
        s2.draw_pixmap(
            (idx as i32) * 206 - 48,
            -26,
            tile.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    s2.save_png(out_dir().join("sparrow_02_actions.png"))
        .unwrap();

    // -------------------------------------------------------------------------
    // Snapshot 3: sparrow_03_light_dark.png
    // Pure white top half + dark charcoal bottom half (4 poses each)
    // -------------------------------------------------------------------------
    let mut s3 = Pixmap::new(920, 520).unwrap();
    s3.fill(Color::from_rgba8(255, 255, 255, 255));
    if let Some(dark_rect) = tiny_skia::Rect::from_xywh(0.0, 260.0, 920.0, 260.0) {
        let mut dp = Paint::default();
        dp.set_color(Color::from_rgba8(24, 27, 34, 255));
        s3.fill_rect(dark_rect, &dp, Transform::identity(), None);
    }

    let ld_tiles = [
        // 1. Perched 3/4 front
        {
            let mut c = SparrowController::new(start);
            c.scale = SCALE_DEFAULT;
            c.set_facing(0.72);
            step(&mut c, 0.25);
            render_tile(&c)
        },
        // 2. Rapid wing-flap glide upstroke
        {
            let mut c = SparrowController::new(start);
            c.scale = SCALE_DEFAULT;
            c.set_facing(0.75);
            c.state = SparrowState::FlapGlide;
            c.flap_blend = 1.0;
            c.hover_height = 16.5;
            c.flap_phase = 0.25;
            render_tile(&c)
        },
        // 3. Happy chirp hop with CHIRP! bubble
        {
            let mut c = SparrowController::new(start);
            c.scale = SCALE_DEFAULT;
            c.set_facing(0.85);
            c.on_volume_key(true);
            step(&mut c, 0.24);
            render_tile(&c)
        },
        // 4. Ultra-round mochi puff-ball sleep
        {
            let mut c = SparrowController::new(start);
            c.scale = SCALE_DEFAULT;
            c.set_facing(0.72);
            step(&mut c, 5.4);
            render_tile(&c)
        },
    ];

    for (idx, tile) in ld_tiles.iter().enumerate() {
        let x = (idx as i32) * 222 - 42;
        s3.draw_pixmap(x, -42, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        s3.draw_pixmap(x, 218, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    s3.save_png(out_dir().join("sparrow_03_light_dark.png"))
        .unwrap();
}

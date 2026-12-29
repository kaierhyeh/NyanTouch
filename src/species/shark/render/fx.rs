use std::f32::consts::TAU;

use tiny_skia::{Color, Pixmap};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked,
};

use super::rgba_clamped;
use crate::species::shark::SharkRigPose;

/// Draws frothy V-shaped speedboat bow-wave splash & trailing ocean wake plumes (Image #8!)
/// spawning ONLY as the dorsal fin glides through the water!
pub(super) fn draw_water_ripples(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.ripples.is_empty() {
        return;
    }

    // 1. Expanding left & right V-wake foam plumes trailing behind each movement sample
    for (idx, rip) in pose.ripples.iter().enumerate() {
        let a = (rip.alpha * 0.88).clamp(0.0, 1.0);
        if a <= 0.02 {
            continue;
        }
        let fwd = rip.dir_xz.normalized();
        let right = Vec2::new(-fwd.y, fwd.x);
        let spread = lerp(5.0, 28.5, rip.progress.powf(0.82));
        let trail_back = lerp(2.0, 16.5, rip.progress);

        let aqua = rgba_clamped(0.18, 0.56, 0.82, a * 0.82);
        let foam = rgba_clamped(0.98, 0.995, 1.0, a * 0.96);

        for side in [-1.0_f32, 1.0_f32] {
            let p_in_xz = rip
                .world_xz
                .sub(fwd.scale(trail_back * 0.40))
                .add(right.scale(side * spread * 0.45));
            let p_out_xz = rip
                .world_xz
                .sub(fwd.scale(trail_back))
                .add(right.scale(side * spread));
            let p_mid_xz = p_in_xz
                .lerp(p_out_xz, 0.5)
                .add(right.scale(side * 2.4));

            let p0 = project(Vec3::new(p_in_xz.x, pose.water_y, p_in_xz.y), origin, s);
            let pm = project(Vec3::new(p_mid_xz.x, pose.water_y + 1.0, p_mid_xz.y), origin, s);
            let p1 = project(Vec3::new(p_out_xz.x, pose.water_y, p_out_xz.y), origin, s);

            let base_w = lerp(4.6, 1.8, rip.progress) * s;
            stroke_quad_masked(pixmap, (p0.x, p0.y), (pm.x, pm.y), (p1.x, p1.y), base_w * 1.60, aqua, None);
            stroke_quad_masked(pixmap, (p0.x, p0.y), (pm.x, pm.y), (p1.x, p1.y), base_w * 0.92, foam, None);

            // Frothy bubbly sea-spray droplets kicking off the outer V-wake crest!
            let jitter = ((idx as f32 * 2.17 + side) * 3.1).sin() * 3.2;
            let drop_xz = p_out_xz.add(right.scale(side * (3.2 + jitter.abs()))).sub(fwd.scale(1.6));
            let dp = project(
                Vec3::new(drop_xz.x, pose.water_y + (1.0 - rip.progress) * 3.2, drop_xz.y),
                origin,
                s,
            );
            let dr = lerp(2.6, 1.0, rip.progress) * s;
            fill_circle(pixmap, dp.x, dp.y, dr + 0.85 * s, aqua);
            fill_circle(pixmap, dp.x, dp.y, dr, foam);
        }

        // Turbulent central whitewater wash right behind the fin
        let wash_xz = rip.world_xz.sub(fwd.scale(trail_back * 0.85));
        let wp = project(Vec3::new(wash_xz.x, pose.water_y, wash_xz.y), origin, s);
        let wr = lerp(3.4, 5.2, rip.progress) * s;
        fill_ellipse_rot(
            pixmap,
            wp.x,
            wp.y,
            wr,
            wr * 0.48,
            0.0,
            rgba_clamped(0.92, 0.98, 1.0, a * 0.45),
            None,
        );
    }

    // 2. Continuous crisp V-shaped bow-wave ribbons connecting recent wake crests
    if pose.ripples.len() >= 2 {
        for side in [-1.0_f32, 1.0_f32] {
            for i in 0..pose.ripples.len() - 1 {
                let r0 = pose.ripples[i];
                let r1 = pose.ripples[i + 1];
                let a = (r0.alpha.min(r1.alpha) * 0.78).clamp(0.0, 1.0);
                if a <= 0.04 {
                    continue;
                }
                let f0 = r0.dir_xz.normalized();
                let rt0 = Vec2::new(-f0.y, f0.x);
                let sp0 = lerp(4.0, 21.0, r0.progress.powf(0.85));
                let xz0 = r0.world_xz.sub(f0.scale(lerp(1.0, 9.0, r0.progress))).add(rt0.scale(side * sp0));

                let f1 = r1.dir_xz.normalized();
                let rt1 = Vec2::new(-f1.y, f1.x);
                let sp1 = lerp(4.0, 21.0, r1.progress.powf(0.85));
                let xz1 = r1.world_xz.sub(f1.scale(lerp(1.0, 9.0, r1.progress))).add(rt1.scale(side * sp1));

                let p0 = project(Vec3::new(xz0.x, pose.water_y, xz0.y), origin, s);
                let p1 = project(Vec3::new(xz1.x, pose.water_y, xz1.y), origin, s);
                let w = lerp(3.2, 1.3, 0.5 * (r0.progress + r1.progress)) * s;
                stroke_line_masked(pixmap, p0.x, p0.y, p1.x, p1.y, w * 1.45, rgba_clamped(0.32, 0.68, 0.88, a * 0.65), None);
                stroke_line_masked(pixmap, p0.x, p0.y, p1.x, p1.y, w * 0.78, rgba_clamped(0.97, 0.99, 1.0, a * 0.92), None);
            }
        }
    }
}

/// Draws crisp frothy white bow-wave splash arcs kicking up right at the slicing dorsal fin & tail tip!
pub(super) fn draw_waterline_foam(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.submerge < 0.30 {
        return;
    }
    let a = ((pose.submerge - 0.30) / 0.70).clamp(0.0, 1.0);
    let fwd_3d = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
    let right_3d = Vec3::new(-pose.yaw.sin(), 0.0, pose.yaw.cos());
    let fin_base = Vec3::new(pose.spine[3].x, pose.water_y, pose.spine[3].z);
    let foam_white = rgba_clamped(0.98, 0.995, 1.0, 0.96 * a);
    let foam_aqua = rgba_clamped(0.28, 0.66, 0.88, 0.82 * a);

    // Energetic twin bow-wave spray wings bursting forward-and-outward from the slicing dorsal fin!
    let bow_tip = fin_base.add(fwd_3d.scale(6.8));
    let bt_p = project(bow_tip, origin, s);
    for side in [-1.0_f32, 1.0_f32] {
        let crest_mid = fin_base
            .add(fwd_3d.scale(0.6))
            .add(right_3d.scale(side * 7.8))
            .add(Vec3::new(0.0, 3.8 + (pose.fx_phase * 7.5 + side).sin() * 1.1, 0.0));
        let crest_tail = fin_base
            .add(fwd_3d.scale(-11.5))
            .add(right_3d.scale(side * 12.8))
            .add(Vec3::new(0.0, 0.6, 0.0));
        let pm = project(crest_mid, origin, s);
        let pt = project(crest_tail, origin, s);

        stroke_quad_masked(pixmap, (bt_p.x, bt_p.y), (pm.x, pm.y), (pt.x, pt.y), 4.4 * s, foam_aqua, None);
        stroke_quad_masked(pixmap, (bt_p.x, bt_p.y), (pm.x, pm.y), (pt.x, pt.y), 2.5 * s, foam_white, None);

        // Two flying spray droplets arching off the bow-wave crest
        for k in 0..2 {
            let phase = (pose.fx_phase * 4.2 + k as f32 * 0.5 + if side > 0.0 { 0.25 } else { 0.0 }).fract();
            let drop_w = fin_base
                .add(fwd_3d.scale(lerp(3.5, -5.0, phase)))
                .add(right_3d.scale(side * lerp(4.5, 12.5, phase)))
                .add(Vec3::new(0.0, (phase * std::f32::consts::PI).sin() * 6.5 + 1.2, 0.0));
            let dp = project(drop_w, origin, s);
            let dr = (2.1 - phase * 1.0) * s;
            let da = (1.0 - phase) * a;
            fill_circle(pixmap, dp.x, dp.y, dr + 0.7 * s, rgba_clamped(0.32, 0.68, 0.88, da * 0.75));
            fill_circle(pixmap, dp.x, dp.y, dr, rgba_clamped(0.98, 0.995, 1.0, da * 0.95));
        }
    }

    // Frothy base collar + slicing tail tip splash
    let dp = project(fin_base, origin, s);
    let wave = (pose.fx_phase * 5.0).sin() * 0.9 * s;
    stroke_quad_masked(
        pixmap,
        (dp.x - 12.5 * s, dp.y + 1.4 * s),
        (dp.x, dp.y + 3.4 * s + wave),
        (dp.x + 12.5 * s, dp.y + 1.4 * s),
        2.6 * s,
        foam_white,
        None,
    );

    let tp = project(
        Vec3::new(pose.caudal[2].x, pose.water_y, pose.caudal[2].z),
        origin,
        s,
    );
    stroke_quad_masked(
        pixmap,
        (tp.x - 6.8 * s, tp.y + 1.2 * s),
        (tp.x, tp.y + 2.6 * s - wave * 0.6),
        (tp.x + 6.8 * s, tp.y + 1.2 * s),
        2.3 * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (tp.x - 5.4 * s, tp.y + 1.0 * s),
        (tp.x, tp.y + 2.0 * s - wave * 0.6),
        (tp.x + 5.4 * s, tp.y + 1.0 * s),
        1.3 * s,
        foam_white,
        None,
    );
}

/// Draws comic bite spark burst, barrel-roll water splash arcs, volume bubble, and loading dots.
pub(super) fn draw_shark_fx(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);

    // 1. Dash & Bite Snap Impact FX: crisp expanding aqua water-burst ring + bubbly splash droplets
    // right where the snapping jaws clamp over the cursor (replaces old yelling rays!).
    if let Some((spark_world, alpha)) = pose.fx_bite_spark {
        let a = alpha.clamp(0.0, 1.0);
        let sp = proj(spark_world);
        let progress = (1.0 - a).clamp(0.0, 1.0);
        let white = rgba_clamped(0.98, 0.995, 1.0, a * 0.94);
        let aqua = rgba_clamped(0.24, 0.72, 0.94, a * 0.90);
        let ring_r = (5.0 + progress * 12.0) * s;

        // Crisp concentric chomp splash ring right at bite point
        stroke_ellipse_rot(pixmap, sp.x, sp.y, ring_r, ring_r * 0.78, 0.0, 3.0 * s, white);
        stroke_ellipse_rot(pixmap, sp.x, sp.y, ring_r, ring_r * 0.78, 0.0, 1.5 * s, aqua);

        // 6 lively water-splash droplets bursting outward from the chomp snap!
        for i in 0..6 {
            let ang = i as f32 * (TAU / 6.0) + 0.35;
            let dist = (6.0 + progress * 15.0 + (i % 2) as f32 * 2.5) * s;
            let dx = sp.x + ang.cos() * dist;
            let dy = sp.y + ang.sin() * dist * 0.80;
            let dr = (2.1 - progress * 0.9) * s;
            fill_circle(pixmap, dx, dy, dr + 0.8 * s, white);
            fill_circle(pixmap, dx, dy, dr, aqua);
        }
    }

    // 2. Barrel Roll Water Splash Arcs swirling around the torso!
    if pose.fx_roll_splash > 0.04 {
        let a = pose.fx_roll_splash.clamp(0.0, 1.0);
        let center = spine_p[2];
        let aqua = rgba_clamped(0.34, 0.76, 0.95, 0.88 * a);
        let white = rgba_clamped(0.97, 0.99, 1.0, 0.92 * a);

        for k in 0..3 {
            let base_a = pose.roll * pose.fx_roll_dir + k as f32 * (TAU / 3.0);
            let r_arc = (24.0 + k as f32 * 4.5) * s;
            let a0 = base_a;
            let a1 = base_a + 0.55 * pose.fx_roll_dir;
            let a2 = base_a + 1.10 * pose.fx_roll_dir;

            let p0 = (center.x + a0.cos() * r_arc, center.y + a0.sin() * r_arc * 0.72);
            let p1 = (center.x + a1.cos() * r_arc * 1.12, center.y + a1.sin() * r_arc * 0.80);
            let p2 = (center.x + a2.cos() * r_arc * 0.96, center.y + a2.sin() * r_arc * 0.70);

            stroke_quad_masked(pixmap, p0, p1, p2, 3.3 * s, white, None);
            stroke_quad_masked(pixmap, p0, p1, p2, 1.85 * s, aqua, None);

            // Trailing splash droplet
            let da = a2 + 0.25 * pose.fx_roll_dir;
            let dx = center.x + da.cos() * (r_arc + 3.5 * s);
            let dy = center.y + da.sin() * (r_arc * 0.74 + 2.5 * s);
            fill_circle(pixmap, dx, dy, 2.3 * s, white);
            fill_circle(pixmap, dx, dy, 1.45 * s, aqua);
        }
    }

    // 3. Volume key comic speech bubble ("CHOMP!" / "...")
    if let Some((alpha, loud)) = pose.fx_volume_bubble {
        let a = alpha.clamp(0.0, 1.0);
        if a > 0.05 {
            let head_p = spine_p[1];
            let bx = head_p.x + 14.0 * s;
            let by = head_p.y - 42.0 * s;
            let brx = (if loud { 24.0 } else { 16.5 }) * s;
            let bry = (if loud { 10.8 } else { 8.8 }) * s;
            let white = rgba_clamped(0.98, 0.99, 1.0, a);
            let ink = rgba_clamped(0.11, 0.16, 0.23, a);

            fill_circle(pixmap, head_p.x + 6.0 * s, head_p.y - 26.0 * s, 2.0 * s, white);
            stroke_ellipse_rot(pixmap, head_p.x + 6.0 * s, head_p.y - 26.0 * s, 2.0 * s, 2.0 * s, 0.0, 1.2 * s, ink);
            fill_circle(pixmap, head_p.x + 10.0 * s, head_p.y - 31.5 * s, 2.9 * s, white);
            stroke_ellipse_rot(pixmap, head_p.x + 10.0 * s, head_p.y - 31.5 * s, 2.9 * s, 2.9 * s, 0.0, 1.25 * s, ink);

            fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, white, None);
            stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, 1.55 * s, ink);

            if loud {
                // Cute stylized "!" + shark fin wave icon inside bubble
                let w = 1.65 * s;
                stroke_quad_masked(
                    pixmap,
                    (bx - 12.0 * s, by + 3.0 * s),
                    (bx - 5.5 * s, by - 5.5 * s),
                    (bx - 1.0 * s, by + 3.0 * s),
                    w,
                    ink,
                    None,
                );
                stroke_line_masked(pixmap, bx + 5.0 * s, by - 4.5 * s, bx + 5.0 * s, by + 1.0 * s, w, ink, None);
                fill_circle(pixmap, bx + 5.0 * s, by + 3.5 * s, 1.05 * s, ink);
                stroke_line_masked(pixmap, bx + 10.0 * s, by - 4.5 * s, bx + 10.0 * s, by + 1.0 * s, w, ink, None);
                fill_circle(pixmap, bx + 10.0 * s, by + 3.5 * s, 1.05 * s, ink);
            } else {
                for i in -1..=1 {
                    fill_circle(pixmap, bx + i as f32 * 4.8 * s, by, 1.5 * s, ink);
                }
            }
        }
    }

    // 4. System loading animated rising ocean bubbles
    if pose.fx_loading > 0.05 {
        let a = pose.fx_loading.clamp(0.0, 1.0);
        let top = spine_p[3];
        for i in 0..3 {
            let cyc = (pose.fx_phase * 1.4 + i as f32 * 0.33).fract();
            let bx = top.x + (i as f32 - 1.0) * 8.5 * s + (cyc * TAU).sin() * 2.0 * s;
            let by = top.y - (26.0 + cyc * 18.0) * s;
            let r = (2.1 + (1.0 - cyc) * 1.3) * s;
            let fa = (1.0 - cyc) * a;
            fill_circle(pixmap, bx, by, r + 0.8 * s, rgba_clamped(0.96, 0.99, 1.0, fa * 0.85));
            fill_circle(pixmap, bx, by, r, rgba_clamped(0.36, 0.72, 0.92, fa * 0.90));
        }
    }
}

/// Renders the colorful 3D skeletal debug overlay when `show_bones` is enabled.
pub(super) fn draw_shark_bones_overlay(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let bw = 1.6 * s;
    let jr = 2.0 * s;
    let dot = |pm: &mut Pixmap, p: Projected, col: Color| {
        fill_circle(pm, p.x, p.y, jr + 0.7 * s, Color::WHITE);
        fill_circle(pm, p.x, p.y, jr * 0.78, col);
    };

    let c_yellow = Color::from_rgba8(244, 198, 68, 255);
    let c_green = Color::from_rgba8(94, 212, 130, 255);
    let c_red = Color::from_rgba8(242, 102, 118, 255);
    let c_cyan = Color::from_rgba8(82, 198, 242, 255);
    let c_purple = Color::from_rgba8(178, 122, 245, 255);

    // Pectoral & pelvic fins
    for (pec, pel, col) in [
        (&pose.pec_l, &pose.pelvic_l, c_red),
        (&pose.pec_r, &pose.pelvic_r, c_cyan),
    ] {
        let pp: Vec<Projected> = pec.iter().map(|&p| proj(p)).collect();
        stroke_line_masked(pixmap, spine_p[2].x, spine_p[2].y, pp[0].x, pp[0].y, bw, col, None);
        stroke_line_masked(pixmap, pp[0].x, pp[0].y, pp[1].x, pp[1].y, bw, col, None);
        stroke_line_masked(pixmap, pp[1].x, pp[1].y, pp[2].x, pp[2].y, bw, col, None);
        stroke_line_masked(pixmap, pp[3].x, pp[3].y, pp[1].x, pp[1].y, bw, col, None);
        for &p in &pp {
            dot(pixmap, p, col);
        }

        let pl0 = proj(pel[0]);
        let pl1 = proj(pel[1]);
        stroke_line_masked(pixmap, spine_p[5].x, spine_p[5].y, pl0.x, pl0.y, bw, col, None);
        stroke_line_masked(pixmap, pl0.x, pl0.y, pl1.x, pl1.y, bw, col, None);
        dot(pixmap, pl0, col);
        dot(pixmap, pl1, col);
    }

    // Caudal fin
    let cp: Vec<Projected> = pose.caudal.iter().map(|&p| proj(p)).collect();
    stroke_line_masked(pixmap, cp[0].x, cp[0].y, cp[1].x, cp[1].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[1].x, cp[1].y, cp[2].x, cp[2].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[0].x, cp[0].y, cp[3].x, cp[3].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[3].x, cp[3].y, cp[4].x, cp[4].y, bw, c_purple, None);
    for &p in &cp[1..5] {
        dot(pixmap, p, c_purple);
    }

    // Dorsal fin
    let dp: Vec<Projected> = pose.dorsal.iter().map(|&p| proj(p)).collect();
    stroke_line_masked(pixmap, dp[0].x, dp[0].y, dp[1].x, dp[1].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[1].x, dp[1].y, dp[2].x, dp[2].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[4].x, dp[4].y, dp[3].x, dp[3].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[3].x, dp[3].y, dp[2].x, dp[2].y, bw, c_green, None);
    for &p in &dp {
        dot(pixmap, p, c_green);
    }

    // 8-node spine
    for i in 0..spine_p.len() - 1 {
        stroke_line_masked(
            pixmap,
            spine_p[i].x,
            spine_p[i].y,
            spine_p[i + 1].x,
            spine_p[i + 1].y,
            bw,
            c_yellow,
            None,
        );
    }
    for &sp in spine_p {
        dot(pixmap, sp, c_yellow);
    }
}

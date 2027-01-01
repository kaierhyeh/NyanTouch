use std::f32::consts::TAU;

use tiny_skia::{Color, Pixmap};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked,
};

use super::rgba_clamped;
use crate::species::shark::SharkRigPose;

/// Draws subtle organic water ripples & turbulent wake foam behind the gliding dorsal fin
/// (white V-wake ribbons removed for a cleaner minimal sticker silhouette!).
pub(super) fn draw_water_ripples(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.ripples.is_empty() {
        return;
    }

    let dyn_mul = if pose.is_fast_swim { 1.24 } else { 1.0 };

    for (idx, rip) in pose.ripples.iter().enumerate() {
        let a = (rip.alpha * if pose.is_fast_swim { 0.94 } else { 0.84 }).clamp(0.0, 1.0);
        if a <= 0.02 {
            continue;
        }
        let fwd = rip.dir_xz.normalized();
        let right = Vec2::new(-fwd.y, fwd.x);
        let spread = lerp(4.0, 22.0 * dyn_mul, rip.progress.powf(0.84));
        let trail_back = lerp(1.5, 13.0 * dyn_mul, rip.progress);

        let aqua = rgba_clamped(0.22, 0.60, 0.84, a * if pose.is_fast_swim { 0.72 } else { 0.62 });
        let foam = rgba_clamped(0.96, 0.99, 1.0, a * if pose.is_fast_swim { 0.92 } else { 0.82 });

        // Idle (`DorsalCruise`): expanding elliptical aqua ripple ring + sea-spray droplets.
        // Running (`FastSwim`): circular ripple ring REMOVED — crisp dynamic sea-spray droplets only!
        if !pose.is_fast_swim {
            let wash_xz = rip.world_xz.sub(fwd.scale(trail_back * 0.65));
            let wp = project(Vec3::new(wash_xz.x, pose.water_y, wash_xz.y), origin, s);
            let wr = lerp(4.0, 11.5, rip.progress) * s;
            stroke_ellipse_rot(
                pixmap,
                wp.x,
                wp.y,
                wr,
                wr * 0.44,
                0.0,
                lerp(1.7, 0.85, rip.progress) * s,
                aqua,
            );
        }

        let drop_arc = if pose.is_fast_swim { 4.2 } else { 2.4 };
        for side in [-1.0_f32, 1.0_f32] {
            let jitter = ((idx as f32 * 2.17 + side) * 3.1).sin() * 2.6 * dyn_mul;
            let drop_xz = rip
                .world_xz
                .sub(fwd.scale(trail_back * 0.85))
                .add(right.scale(side * (spread * 0.72 + jitter.abs())));
            let dp = project(
                Vec3::new(drop_xz.x, pose.water_y + (1.0 - rip.progress) * drop_arc, drop_xz.y),
                origin,
                s,
            );
            let dr = lerp(2.1 * dyn_mul, 0.85, rip.progress) * s;
            fill_circle(pixmap, dp.x, dp.y, dr + 0.65 * s, aqua);
            fill_circle(pixmap, dp.x, dp.y, dr, foam);
        }
    }
}

/// Computes the exact 3D point where segment `a -> b` crosses horizontal plane `y = water_y`.
fn intersect_waterline(a: Vec3, b: Vec3, water_y: f32) -> Option<Vec3> {
    let dy = b.y - a.y;
    if dy.abs() < 1e-4 {
        return None;
    }
    let t = (water_y - a.y) / dy;
    if (0.0..=1.0).contains(&t) {
        Some(a.lerp(b, t))
    } else {
        None
    }
}

/// Draws crisp frothy waterline collars & spray droplets anchored EXACTLY where the dorsal fin
/// and caudal tail fin intersect `y = pose.water_y` (white V-wings removed!).
pub(super) fn draw_waterline_foam(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.submerge < 0.30 {
        return;
    }
    let a = ((pose.submerge - 0.30) / 0.70).clamp(0.0, 1.0);
    let fwd_3d = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
    let right_3d = Vec3::new(-pose.yaw.sin(), 0.0, pose.yaw.cos());
    let fast = pose.is_fast_swim;
    let foam_white = rgba_clamped(0.98, 0.995, 1.0, (if fast { 0.98 } else { 0.94 }) * a);
    let foam_aqua = rgba_clamped(0.28, 0.66, 0.88, (if fast { 0.88 } else { 0.78 }) * a);
    let wave = (pose.fx_phase * if fast { 9.5 } else { 5.0 }).sin() * (if fast { 1.35 } else { 0.9 }) * s;

    // 1. Exact dorsal fin waterline intersection (midpoint of leading & trailing edge crossings)
    let d_lead = intersect_waterline(pose.dorsal[0], pose.dorsal[1], pose.water_y)
        .or_else(|| intersect_waterline(pose.dorsal[1], pose.dorsal[2], pose.water_y));
    let d_trail = intersect_waterline(pose.dorsal[4], pose.dorsal[3], pose.water_y)
        .or_else(|| intersect_waterline(pose.dorsal[3], pose.dorsal[2], pose.water_y));
    let fin_hit = match (d_lead, d_trail) {
        (Some(l), Some(t)) => l.lerp(t, 0.5),
        (Some(l), None) => l,
        (None, Some(t)) => t,
        (None, None) => Vec3::new(pose.spine[3].x, pose.water_y, pose.spine[3].z),
    };

    // Lively droplets kicking off the slicing dorsal fin (idle splash aesthetic, livelier & higher arcs during FastSwim!)
    let drop_count = if fast { 3 } else { 2 };
    let drop_rate = if fast { 6.6 } else { 4.2 };
    let drop_h = if fast { 8.4 } else { 5.5 };
    let drop_spread_max = if fast { 13.8 } else { 10.5 };
    for side in [-1.0_f32, 1.0_f32] {
        for k in 0..drop_count {
            let phase = (pose.fx_phase * drop_rate
                + k as f32 / drop_count as f32
                + if side > 0.0 { 0.25 } else { 0.0 })
            .fract();
            let drop_w = fin_hit
                .add(fwd_3d.scale(lerp(2.5, if fast { -7.5 } else { -5.0 }, phase)))
                .add(right_3d.scale(side * lerp(3.5, drop_spread_max, phase)))
                .add(Vec3::new(0.0, (phase * std::f32::consts::PI).sin() * drop_h + 1.0, 0.0));
            let dp = project(drop_w, origin, s);
            let dr = ((if fast { 2.25 } else { 1.9 }) - phase * 0.95) * s;
            let da = (1.0 - phase) * a;
            fill_circle(pixmap, dp.x, dp.y, dr + 0.65 * s, rgba_clamped(0.32, 0.68, 0.88, da * 0.76));
            fill_circle(pixmap, dp.x, dp.y, dr, rgba_clamped(0.98, 0.995, 1.0, da * 0.96));
        }
    }

    let dp = project(fin_hit, origin, s);
    let col_w = if fast { 13.6 } else { 11.5 };
    stroke_quad_masked(
        pixmap,
        (dp.x - col_w * s, dp.y + 1.2 * s),
        (dp.x, dp.y + (if fast { 3.6 } else { 3.0 }) * s + wave),
        (dp.x + col_w * s, dp.y + 1.2 * s),
        (if fast { 3.7 } else { 3.2 }) * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (dp.x - (col_w - 1.3) * s, dp.y + 1.0 * s),
        (dp.x, dp.y + (if fast { 3.0 } else { 2.5 }) * s + wave),
        (dp.x + (col_w - 1.3) * s, dp.y + 1.0 * s),
        (if fast { 2.15 } else { 1.8 }) * s,
        foam_white,
        None,
    );

    // 2. Exact caudal tail fin waterline intersection! (Plus crisp tail spray droplets during FastSwim!)
    let tail_hit = intersect_waterline(pose.caudal[0], pose.caudal[1], pose.water_y)
        .or_else(|| intersect_waterline(pose.caudal[1], pose.caudal[2], pose.water_y));
    if let Some(th) = tail_hit {
        if fast {
            for side in [-1.0_f32, 1.0_f32] {
                let phase = (pose.fx_phase * 7.2 + if side > 0.0 { 0.48 } else { 0.0 }).fract();
                let drop_w = th
                    .add(fwd_3d.scale(lerp(0.5, -6.2, phase)))
                    .add(right_3d.scale(side * lerp(2.2, 8.8, phase)))
                    .add(Vec3::new(0.0, (phase * std::f32::consts::PI).sin() * 5.6 + 0.8, 0.0));
                let dp_t = project(drop_w, origin, s);
                let dr = (1.75 - phase * 0.75) * s;
                let da = (1.0 - phase) * a;
                fill_circle(pixmap, dp_t.x, dp_t.y, dr + 0.55 * s, rgba_clamped(0.32, 0.68, 0.88, da * 0.72));
                fill_circle(pixmap, dp_t.x, dp_t.y, dr, rgba_clamped(0.98, 0.995, 1.0, da * 0.94));
            }
        }
        let tp = project(th, origin, s);
        let tw = if fast { 8.2 } else { 6.8 };
        stroke_quad_masked(
            pixmap,
            (tp.x - tw * s, tp.y + 1.0 * s),
            (tp.x, tp.y + (if fast { 2.8 } else { 2.4 }) * s - wave * 0.6),
            (tp.x + tw * s, tp.y + 1.0 * s),
            (if fast { 2.8 } else { 2.4 }) * s,
            foam_aqua,
            None,
        );
        stroke_quad_masked(
            pixmap,
            (tp.x - (tw - 1.4) * s, tp.y + 0.8 * s),
            (tp.x, tp.y + (if fast { 2.2 } else { 1.9 }) * s - wave * 0.6),
            (tp.x + (tw - 1.4) * s, tp.y + 0.8 * s),
            (if fast { 1.65 } else { 1.35 }) * s,
            foam_white,
            None,
        );
    }
}

/// Draws comic bite spark burst (matching the Cat golden-ray impact burst!), barrel-roll splash arcs,
/// volume bubble, and loading dots.
pub(super) fn draw_shark_fx(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);

    // 1. Dash & Bite Snap Impact FX: identical crisp white-bordered golden-yellow 3-ray impact burst used by the Cats!
    if let Some((spark_world, alpha)) = pose.fx_bite_spark {
        let a = alpha.clamp(0.0, 1.0);
        let ip = proj(spark_world);
        let center = spine_p[1];
        let outline = rgba_clamped(0.96, 0.96, 0.95, a);
        let gold = rgba_clamped(0.96, 0.78, 0.22, a);

        let dx = ip.x - center.x;
        let dy = ip.y - center.y;
        let base_ang = dy.atan2(dx);

        for i in 0..3 {
            let ang = base_ang + (i as f32 - 1.0) * 0.92;
            let r0 = (11.5 + (1.0 - a) * 5.2) * s;
            let r1 = r0 + 5.2 * s;
            let x0 = ip.x + ang.cos() * r0;
            let y0 = ip.y + ang.sin() * r0;
            let x1 = ip.x + ang.cos() * r1;
            let y1 = ip.y + ang.sin() * r1;
            stroke_line_masked(pixmap, x0, y0, x1, y1, 2.7 * s, outline, None);
            stroke_line_masked(pixmap, x0, y0, x1, y1, 1.95 * s, gold, None);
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

    // 15-joint articulated flexible spine
    let smooth_p: Vec<Projected> = pose.spine_smooth.iter().map(|&p| proj(p)).collect();
    for i in 0..smooth_p.len() - 1 {
        stroke_line_masked(
            pixmap,
            smooth_p[i].x,
            smooth_p[i].y,
            smooth_p[i + 1].x,
            smooth_p[i + 1].y,
            bw,
            c_yellow,
            None,
        );
    }
    for &sp in &smooth_p {
        dot(pixmap, sp, c_yellow);
    }
}

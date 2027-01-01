use std::f32::consts::TAU;

use tiny_skia::{Color, Pixmap};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked,
};

use super::rgba_clamped;
use crate::species::shark::SharkRigPose;

/// Deterministic splitmix32-style hash returning `[0.0, 1.0]` for stable per-droplet variation.
fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// Draws a single spray bead: cute round pearl in idle, or velocity-aligned teardrop in `FastSwim`.
fn draw_spray_bead(
    pixmap: &mut Pixmap,
    pos: Projected,
    r: f32,
    rim: f32,
    aqua: Color,
    foam: Color,
    fast_angle: Option<f32>,
) {
    if let Some(ang) = fast_angle {
        let rx = r * 1.46;
        let ry = r * 0.84;
        fill_ellipse_rot(pixmap, pos.x, pos.y, rx + rim, ry + rim * 0.85, ang, aqua, None);
        fill_ellipse_rot(pixmap, pos.x, pos.y, rx, ry, ang, foam, None);
    } else {
        fill_circle(pixmap, pos.x, pos.y, r + rim, aqua);
        fill_circle(pixmap, pos.x, pos.y, r, foam);
    }
}

/// Draws asymmetric, non-paired ballistic wake spray droplets pinned in desktop world space
/// behind the gliding dorsal fin (no idle blue ring, no symmetrical left/right mirror rails).
pub(super) fn draw_water_ripples(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.ripples.is_empty() {
        return;
    }

    let fast = pose.is_fast_swim;
    let dyn_mul = if fast { 1.24 } else { 1.0 };
    let half_min = (pixmap.width().min(pixmap.height()) as f32) * 0.5;
    let edge_fade_start = half_min * 0.62;
    let edge_fade_end = half_min * 0.90;

    for rip in &pose.ripples {
        let rp_ref = project(Vec3::new(rip.world_xz.x, pose.water_y, rip.world_xz.y), origin, s);
        let dist_edge = (rp_ref.x - origin.x).hypot(rp_ref.y - origin.y);
        let edge_fade = 1.0
            - ((dist_edge - edge_fade_start) / (edge_fade_end - edge_fade_start).max(1.0))
                .clamp(0.0, 1.0);
        let base_a = (rip.alpha * edge_fade * if fast { 0.94 } else { 0.86 }).clamp(0.0, 1.0);
        if base_a <= 0.02 {
            continue;
        }

        let fwd = rip.dir_xz.normalized();
        let right = Vec2::new(-fwd.y, fwd.x);
        let base_dist = if fast { 24.5 } else { 18.5 };
        let base_peak = if fast { 7.8 } else { 4.4 };

        // Break mirror-pair symmetry: each wake node fires mostly on ONE side (biased toward outer
        // side on turns), and only occasionally fires a staggered unequal pair (16% idle / 24% FastSwim).
        let mode_roll = hash_u32(rip.seed ^ 0x1B87_3593);
        let pair_thresh = if fast { 0.76 } else { 0.84 };
        // Probability of picking `side = -1.0` (which is the outer side when `turn_bias > 0`)
        let left_prob = (0.50 + rip.turn_bias * 0.24).clamp(0.24, 0.76);
        let (emit_left, emit_right, secondary_side) = if mode_roll >= pair_thresh {
            let sec = if hash_u32(rip.seed ^ 0x4CF5_AD43) < left_prob { 1.0_f32 } else { -1.0_f32 };
            (true, true, Some(sec))
        } else if mode_roll / pair_thresh < left_prob {
            (true, false, None)
        } else {
            (false, true, None)
        };

        for (side_idx, side) in [-1.0_f32, 1.0_f32].into_iter().enumerate() {
            if (side_idx == 0 && !emit_left) || (side_idx == 1 && !emit_right) {
                continue;
            }
            let is_secondary = secondary_side == Some(side);
            let side_salt = if side_idx == 0 { 0xA511_E9B3_u32 } else { 0x63D8_3595_u32 };
            let s0 = rip.seed ^ side_salt;
            let r_ang = (hash_u32(s0) * 2.0 - 1.0) * 0.44; // ±25° horizontal fan angle
            let r_spd = lerp(0.66, 1.38, hash_u32(s0.wrapping_add(1))) * if is_secondary { 0.76 } else { 1.0 };
            let r_peak = lerp(0.62, 1.42, hash_u32(s0.wrapping_add(2))) * if is_secondary { 0.72 } else { 1.0 };
            let r_size = lerp(0.62, 1.30, hash_u32(s0.wrapping_add(3))) * if is_secondary { 0.68 } else { 1.0 };
            let r_lag = if is_secondary {
                lerp(0.16, 0.34, hash_u32(s0.wrapping_add(4)))
            } else {
                hash_u32(s0.wrapping_add(4)) * 0.12
            };
            let r_start = lerp(1.6, 4.8, hash_u32(s0.wrapping_add(5)));

            if rip.progress < r_lag {
                continue;
            }
            let u = ((rip.progress - r_lag) / (1.0 - r_lag).max(0.1)).clamp(0.0, 1.0);

            // Centrifugal bias: turning toward `+right` slings water harder toward `-right` (outer side)
            let outer = (-side * rip.turn_bias).clamp(-1.0, 1.0);
            let outer_spread = 1.0 + outer * 0.34;
            let outer_height = 1.0 + outer * 0.28;
            let outer_size = 1.0 + outer * 0.18;

            let base_dir = right.scale(side * 0.80).sub(fwd.scale(0.60)).normalized();
            let (sa, ca) = r_ang.sin_cos();
            let launch_xz = Vec2::new(
                base_dir.x * ca - base_dir.y * sa,
                base_dir.x * sa + base_dir.y * ca,
            );

            let travel = 1.0 - (1.0 - u).powf(1.85);
            let reach = r_start + base_dist * r_spd * outer_spread * travel;
            let peak_h = base_peak * r_peak * outer_height;
            let arc_y = 4.0 * peak_h * u * (1.0 - u);

            let drop_xz = rip.world_xz.add(launch_xz.scale(reach));
            let dp = project(Vec3::new(drop_xz.x, pose.water_y + arc_y, drop_xz.y), origin, s);

            let fast_angle = if fast {
                let u2 = (u + 0.04).min(1.0);
                let tr2 = 1.0 - (1.0 - u2).powf(1.85);
                let r2 = r_start + base_dist * r_spd * outer_spread * tr2;
                let y2 = 4.0 * peak_h * u2 * (1.0 - u2);
                let p2 = project(
                    Vec3::new(
                        rip.world_xz.x + launch_xz.x * r2,
                        pose.water_y + y2,
                        rip.world_xz.y + launch_xz.y * r2,
                    ),
                    origin,
                    s,
                );
                let vx = p2.x - dp.x;
                let vy = p2.y - dp.y;
                if vx * vx + vy * vy > 1e-4 {
                    Some(vy.atan2(vx))
                } else {
                    None
                }
            } else {
                None
            };

            let drop_fade = (u / 0.12).min(1.0) * (1.0 - u).powf(1.15);
            let a = (base_a * (0.45 + 0.55 * drop_fade)).clamp(0.0, 1.0);
            let aqua = rgba_clamped(0.22, 0.60, 0.84, a * if fast { 0.74 } else { 0.64 });
            let foam = rgba_clamped(0.96, 0.99, 1.0, a * if fast { 0.94 } else { 0.86 });

            let dr = lerp(2.1 * dyn_mul, 0.82, u) * r_size * outer_size * s;
            draw_spray_bead(pixmap, dp, dr, 0.62 * s, aqua, foam, fast_angle);

            // Occasional companion micro-mist bead for organic cluster breakup (never mirrored)
            if (fast || outer > 0.30 || hash_u32(s0 ^ 0x55AA_1337) > 0.62)
                && hash_u32(s0 ^ 0x71D4_9C2B) > 0.45
            {
                let m_ang = (hash_u32(s0.wrapping_add(11)) * 2.0 - 1.0) * 0.55;
                let (ms, mc) = m_ang.sin_cos();
                let m_dir = Vec2::new(
                    launch_xz.x * mc - launch_xz.y * ms,
                    launch_xz.x * ms + launch_xz.y * mc,
                );
                let m_reach = reach * lerp(0.55, 1.32, hash_u32(s0.wrapping_add(12)));
                let m_arc = arc_y * lerp(0.70, 1.42, hash_u32(s0.wrapping_add(13)));
                let mp = project(
                    Vec3::new(
                        rip.world_xz.x + m_dir.x * m_reach,
                        pose.water_y + m_arc,
                        rip.world_xz.y + m_dir.y * m_reach,
                    ),
                    origin,
                    s,
                );
                let mr = (dr * 0.48).max(0.52 * s);
                fill_circle(pixmap, mp.x, mp.y, mr + 0.40 * s, aqua);
                fill_circle(pixmap, mp.x, mp.y, mr, foam);
            }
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

/// Projects a horizontal 3D bow-wave horseshoe collar wrapping the leading edge & sides of a fin.
fn draw_3d_bow_wave_collar(
    pixmap: &mut Pixmap,
    center: Vec3,
    fwd: Vec3,
    right: Vec3,
    origin: Vec2,
    s: f32,
    front_ext: f32,
    wing_w: f32,
    back_ext: f32,
    wave_bob: f32,
    aqua_w: f32,
    foam_w: f32,
    foam_aqua: Color,
    foam_white: Color,
    draw_surface_wings: bool,
    a: f32,
    fast: bool,
) {
    let p_nose = project(center.add(fwd.scale(front_ext + wave_bob)), origin, s);
    let p_mid_l = project(
        center
            .add(fwd.scale(front_ext * 0.34))
            .sub(right.scale(wing_w * 0.70)),
        origin,
        s,
    );
    let p_mid_r = project(
        center
            .add(fwd.scale(front_ext * 0.34))
            .add(right.scale(wing_w * 0.70)),
        origin,
        s,
    );
    let p_back_l = project(
        center
            .sub(fwd.scale(back_ext))
            .sub(right.scale(wing_w + wave_bob * 0.35)),
        origin,
        s,
    );
    let p_back_r = project(
        center
            .sub(fwd.scale(back_ext))
            .add(right.scale(wing_w + wave_bob * 0.35)),
        origin,
        s,
    );

    // Subtle delicate 3D surface wake arcs trailing outward behind the dorsal bow wave
    if draw_surface_wings {
        let wake_len = if fast { 20.5 } else { 15.0 };
        let wake_spread = if fast { 18.8 } else { 14.2 };
        let wake_col = rgba_clamped(0.30, 0.70, 0.90, (if fast { 0.48 } else { 0.36 }) * a);
        let wake_hi = rgba_clamped(0.95, 0.99, 1.0, (if fast { 0.46 } else { 0.32 }) * a);
        for side in [-1.0_f32, 1.0_f32] {
            let w0 = project(
                center
                    .add(fwd.scale(front_ext * 0.55))
                    .add(right.scale(side * (wing_w * 0.36))),
                origin,
                s,
            );
            let w1 = project(
                center
                    .sub(fwd.scale(wake_len * 0.38))
                    .add(right.scale(side * (wake_spread * 0.68))),
                origin,
                s,
            );
            let w2 = project(
                center
                    .sub(fwd.scale(wake_len))
                    .add(right.scale(side * wake_spread)),
                origin,
                s,
            );
            stroke_quad_masked(
                pixmap,
                (w0.x, w0.y),
                (w1.x, w1.y),
                (w2.x, w2.y),
                (if fast { 1.65 } else { 1.30 }) * s,
                wake_col,
                None,
            );
            stroke_quad_masked(
                pixmap,
                (w0.x, w0.y),
                (w1.x, w1.y),
                (w2.x, w2.y),
                (if fast { 0.85 } else { 0.68 }) * s,
                wake_hi,
                None,
            );
        }
    }

    // Crisp 3D horseshoe bow-wave front hugging the fin's leading edge & flanks
    stroke_quad_masked(
        pixmap,
        (p_back_l.x, p_back_l.y),
        (p_mid_l.x, p_mid_l.y),
        (p_nose.x, p_nose.y),
        aqua_w * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (p_nose.x, p_nose.y),
        (p_mid_r.x, p_mid_r.y),
        (p_back_r.x, p_back_r.y),
        aqua_w * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (p_back_l.x, p_back_l.y),
        (p_mid_l.x, p_mid_l.y),
        (p_nose.x, p_nose.y),
        foam_w * s,
        foam_white,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (p_nose.x, p_nose.y),
        (p_mid_r.x, p_mid_r.y),
        (p_back_r.x, p_back_r.y),
        foam_w * s,
        foam_white,
        None,
    );

    // Lively stagnation foam crest right where the fin's leading edge piles up water
    let crest_r = (if fast { 2.45 } else { 1.85 } + wave_bob * 0.28) * s;
    fill_circle(pixmap, p_nose.x, p_nose.y, crest_r + 0.72 * s, foam_aqua);
    fill_circle(pixmap, p_nose.x, p_nose.y, crest_r, foam_white);
    if draw_surface_wings {
        let p_c1 = project(
            center
                .add(fwd.scale(front_ext * 0.78))
                .sub(right.scale(wing_w * 0.34)),
            origin,
            s,
        );
        let p_c2 = project(
            center
                .add(fwd.scale(front_ext * 0.64))
                .add(right.scale(wing_w * 0.40)),
            origin,
            s,
        );
        let r1 = (if fast { 1.65 } else { 1.25 }) * s;
        let r2 = (if fast { 1.45 } else { 1.10 }) * s;
        fill_circle(pixmap, p_c1.x, p_c1.y, r1 + 0.55 * s, foam_aqua);
        fill_circle(pixmap, p_c1.x, p_c1.y, r1, foam_white);
        fill_circle(pixmap, p_c2.x, p_c2.y, r2 + 0.55 * s, foam_aqua);
        fill_circle(pixmap, p_c2.x, p_c2.y, r2, foam_white);
    }
}

/// Draws 3D heading-aligned bow-wave fronts & non-symmetric burst spray droplets anchored
/// where the dorsal fin and caudal tail fin slice `y = pose.water_y`.
pub(super) fn draw_waterline_foam(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.submerge < 0.30 {
        return;
    }
    let a = ((pose.submerge - 0.30) / 0.70).clamp(0.0, 1.0);
    let fast = pose.is_fast_swim;
    let foam_white = rgba_clamped(0.98, 0.995, 1.0, (if fast { 0.98 } else { 0.94 }) * a);
    let foam_aqua = rgba_clamped(0.28, 0.66, 0.88, (if fast { 0.88 } else { 0.78 }) * a);
    let wave_bob = (pose.fx_phase * if fast { 10.5 } else { 5.2 }).sin() * if fast { 1.35 } else { 0.75 };

    // 1. Exact dorsal fin waterline intersection & true 3D heading aligned with flexed dorsal fin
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

    let d_dir_raw = Vec3::new(
        pose.dorsal[0].x - pose.dorsal[4].x,
        0.0,
        pose.dorsal[0].z - pose.dorsal[4].z,
    );
    let fwd_3d = if d_dir_raw.len() > 0.5 {
        d_dir_raw.normalized()
    } else {
        Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin())
    };
    let right_3d = Vec3::new(-fwd_3d.z, 0.0, fwd_3d.x);

    // 3D heading-aligned dorsal bow-wave front + stagnation foam crest + subtle surface wake arcs
    draw_3d_bow_wave_collar(
        pixmap,
        fin_hit,
        fwd_3d,
        right_3d,
        origin,
        s,
        if fast { 9.2 } else { 7.4 },
        if fast { 10.6 } else { 8.8 },
        if fast { 7.6 } else { 6.2 },
        wave_bob,
        if fast { 3.4 } else { 2.85 },
        if fast { 1.95 } else { 1.65 },
        foam_aqua,
        foam_white,
        true,
        a,
        fast,
    );

    // Non-symmetric burst-and-pause spray droplets (incommensurate L/R rates + random cycle skips!)
    let live_turn = (pose.roll / 0.55).clamp(-1.0, 1.0);
    let drop_count = if fast { 3 } else { 2 };
    let base_rate = if fast { 6.4 } else { 4.0 };
    let drop_h = if fast { 8.8 } else { 5.4 };
    let drop_spread_max = if fast { 14.8 } else { 11.0 };
    let skip_prob = if fast { 0.28 } else { 0.42 };

    for (side_idx, side) in [-1.0_f32, 1.0_f32].into_iter().enumerate() {
        let outer = (-side * live_turn).clamp(-1.0, 1.0);
        // Slightly different irrational-ratio cadence for left vs right breaks phase-lock forever
        let side_rate = base_rate * if side_idx == 0 { 1.0 } else { 1.19 };
        let side_salt = if side_idx == 0 { 0x3C6E_F372_u32 } else { 0xBB67_AE85_u32 };
        for k in 0..drop_count {
            let cyc_f = pose.fx_phase * side_rate
                + k as f32 * (0.47 + side_idx as f32 * 0.14)
                + if side > 0.0 { 0.31 } else { 0.0 };
            let cyc_id = cyc_f.floor().max(0.0) as u32;
            let phase = cyc_f.fract();
            let hseed = cyc_id
                .wrapping_mul(0x9E37_79B1)
                ^ side_salt
                ^ ((k as u32).wrapping_mul(0x85EB_CA6B));

            // Random burst-and-pause silence (biased slightly less silent on outer turning side!)
            let eff_skip = (skip_prob - outer * 0.14).clamp(0.12, 0.58);
            if hash_u32(hseed ^ 0xDEAD_BEEF) < eff_skip {
                continue;
            }

            let h_ang = (hash_u32(hseed) * 2.0 - 1.0) * 0.46;
            let h_spd = lerp(0.70, 1.36, hash_u32(hseed.wrapping_add(1))) * (1.0 + outer * 0.28);
            let h_arc = lerp(0.66, 1.38, hash_u32(hseed.wrapping_add(2))) * (1.0 + outer * 0.24);
            let h_rad = lerp(0.68, 1.28, hash_u32(hseed.wrapping_add(3))) * (1.0 + outer * 0.16);
            let fwd_start = lerp(0.8, 3.6, hash_u32(hseed.wrapping_add(4)));
            let fwd_end = lerp(
                if fast { -9.5 } else { -6.6 },
                if fast { -4.2 } else { -2.8 },
                hash_u32(hseed.wrapping_add(5)),
            );

            let travel = 1.0 - (1.0 - phase).powf(1.8);
            let (sa, ca) = h_ang.sin_cos();
            let local_f = lerp(fwd_start, fwd_end, travel) * h_spd;
            let local_r = side * lerp(2.8, drop_spread_max, travel) * h_spd;
            let rot_f = local_f * ca - local_r * sa;
            let rot_r = local_f * sa + local_r * ca;
            let arc_y = 4.0 * (drop_h * h_arc) * phase * (1.0 - phase) + 0.8;

            let drop_w = fin_hit
                .add(fwd_3d.scale(rot_f))
                .add(right_3d.scale(rot_r))
                .add(Vec3::new(0.0, arc_y, 0.0));
            let dp = project(drop_w, origin, s);

            let fast_angle = if fast {
                let p2_u = (phase + 0.05).min(1.0);
                let tr2 = 1.0 - (1.0 - p2_u).powf(1.8);
                let lf2 = lerp(fwd_start, fwd_end, tr2) * h_spd;
                let lr2 = side * lerp(2.8, drop_spread_max, tr2) * h_spd;
                let y2 = 4.0 * (drop_h * h_arc) * p2_u * (1.0 - p2_u) + 0.8;
                let w2 = fin_hit
                    .add(fwd_3d.scale(lf2 * ca - lr2 * sa))
                    .add(right_3d.scale(lf2 * sa + lr2 * ca))
                    .add(Vec3::new(0.0, y2, 0.0));
                let dp2 = project(w2, origin, s);
                let vx = dp2.x - dp.x;
                let vy = dp2.y - dp.y;
                if vx * vx + vy * vy > 1e-4 {
                    Some(vy.atan2(vx))
                } else {
                    None
                }
            } else {
                None
            };

            let dr = ((if fast { 2.25 } else { 1.85 }) - phase * 0.90) * h_rad * s;
            let da = (1.0 - phase).powf(0.95) * a;
            let d_aqua = rgba_clamped(0.32, 0.68, 0.88, da * 0.76);
            let d_foam = rgba_clamped(0.98, 0.995, 1.0, da * 0.96);
            draw_spray_bead(pixmap, dp, dr, 0.62 * s, d_aqua, d_foam, fast_angle);

            // Occasional companion mist bead on energetic bursts
            if fast && hash_u32(hseed ^ 0x3141_5926) > 0.64 {
                let m_w = drop_w
                    .add(fwd_3d.scale(lerp(-3.2, 1.2, hash_u32(hseed.wrapping_add(17)))))
                    .add(right_3d.scale(side * lerp(1.6, 4.4, hash_u32(hseed.wrapping_add(18)))))
                    .add(Vec3::new(0.0, lerp(0.5, 2.6, hash_u32(hseed.wrapping_add(19))), 0.0));
                let mp = project(m_w, origin, s);
                let mr = (dr * 0.50).max(0.52 * s);
                fill_circle(pixmap, mp.x, mp.y, mr + 0.42 * s, d_aqua);
                fill_circle(pixmap, mp.x, mp.y, mr, d_foam);
            }
        }
    }

    // 2. Exact caudal tail fin waterline intersection + 3D flexed-tail bow wave!
    let tail_hit = intersect_waterline(pose.caudal[0], pose.caudal[1], pose.water_y)
        .or_else(|| intersect_waterline(pose.caudal[1], pose.caudal[2], pose.water_y));
    if let Some(th) = tail_hit {
        let t_dir_raw = Vec3::new(
            pose.spine[6].x - pose.spine[7].x,
            0.0,
            pose.spine[6].z - pose.spine[7].z,
        );
        let tail_fwd = if t_dir_raw.len() > 0.5 {
            t_dir_raw.normalized()
        } else {
            fwd_3d
        };
        let tail_right = Vec3::new(-tail_fwd.z, 0.0, tail_fwd.x);

        draw_3d_bow_wave_collar(
            pixmap,
            th,
            tail_fwd,
            tail_right,
            origin,
            s,
            if fast { 5.4 } else { 4.4 },
            if fast { 6.2 } else { 5.2 },
            if fast { 4.8 } else { 3.8 },
            -wave_bob * 0.55,
            if fast { 2.55 } else { 2.15 },
            if fast { 1.48 } else { 1.25 },
            foam_aqua,
            foam_white,
            false,
            a,
            fast,
        );

        if fast {
            for (side_idx, side) in [-1.0_f32, 1.0_f32].into_iter().enumerate() {
                let outer = (-side * live_turn).clamp(-1.0, 1.0);
                let side_rate = if side_idx == 0 { 6.9 } else { 8.1 };
                let cyc_f = pose.fx_phase * side_rate + if side > 0.0 { 0.43 } else { 0.0 };
                let cyc_id = cyc_f.floor().max(0.0) as u32;
                let phase = cyc_f.fract();
                let hseed = cyc_id
                    .wrapping_mul(0xC2B2_AE35)
                    ^ if side_idx == 0 { 0x510E_527F } else { 0x9B05_688C };
                if hash_u32(hseed ^ 0xCAFE_BABE) < 0.36 {
                    continue;
                }
                let h_spd = lerp(0.74, 1.32, hash_u32(hseed)) * (1.0 + outer * 0.25);
                let h_arc = lerp(0.70, 1.36, hash_u32(hseed.wrapping_add(1))) * (1.0 + outer * 0.22);
                let h_rad = lerp(0.70, 1.24, hash_u32(hseed.wrapping_add(2)));
                let travel = 1.0 - (1.0 - phase).powf(1.8);
                let drop_w = th
                    .add(tail_fwd.scale(lerp(0.5, -6.8, travel) * h_spd))
                    .add(tail_right.scale(side * lerp(2.0, 9.6, travel) * h_spd))
                    .add(Vec3::new(0.0, 4.0 * (5.8 * h_arc) * phase * (1.0 - phase) + 0.6, 0.0));
                let dp_t = project(drop_w, origin, s);
                let p2_u = (phase + 0.06).min(1.0);
                let tr2 = 1.0 - (1.0 - p2_u).powf(1.8);
                let w2 = th
                    .add(tail_fwd.scale(lerp(0.5, -6.8, tr2) * h_spd))
                    .add(tail_right.scale(side * lerp(2.0, 9.6, tr2) * h_spd))
                    .add(Vec3::new(0.0, 4.0 * (5.8 * h_arc) * p2_u * (1.0 - p2_u) + 0.6, 0.0));
                let dp_t2 = project(w2, origin, s);
                let vx = dp_t2.x - dp_t.x;
                let vy = dp_t2.y - dp_t.y;
                let ang = if vx * vx + vy * vy > 1e-4 { Some(vy.atan2(vx)) } else { None };
                let dr = (1.72 - phase * 0.72) * h_rad * s;
                let da = (1.0 - phase) * a;
                draw_spray_bead(
                    pixmap,
                    dp_t,
                    dr,
                    0.52 * s,
                    rgba_clamped(0.32, 0.68, 0.88, da * 0.72),
                    rgba_clamped(0.98, 0.995, 1.0, da * 0.94),
                    ang,
                );
            }
        }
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

use tiny_skia::{Color, FillRule, Mask, Paint, PathBuilder, Pixmap, Transform};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::render::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};

use super::{sample_spine, sample_spine_roll, view_dir, SharkPalette};
use crate::species::shark::{SharkRigPose, SharkVariant};

/// Draws Whale Shark's iconic starry creamy-white spots using Poisson-Disk / Jittered-Grid
/// `(u, phi)` 3D surface parameterization wrapping organically across ALL dorsal and lateral surfaces!
fn draw_whale_shark_markings(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));

    let striation_col = Color::from_rgba8(186, 214, 236, 86);
    let dot_col = Color::from_rgba8(248, 246, 236, 245);
    let dot_soft = Color::from_rgba8(232, 238, 245, 215);

    #[inline]
    fn h2(a: u32, b: u32, salt: u32) -> f32 {
        let mut x = a.wrapping_mul(374761393)
            ^ b.wrapping_mul(668265263)
            ^ salt.wrapping_mul(1442695041);
        x = (x ^ (x >> 13)).wrapping_mul(1274126177);
        ((x ^ (x >> 16)) & 0xFFFF) as f32 / 65535.0
    }

    // 1. Subtle pale transverse pale bars along the upper back (organic Whale Shark signature!)
    for ti in 0..8usize {
        let ts = 0.75 + ti as f32 * 0.72;
        let (center, rad, s_roll) = sample_spine_roll(pose, ts);
        let up_s = Vec3::new(0.0, 1.0, 0.0).rotate_x(s_roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
        let right_s = Vec3::new(0.0, 0.0, 1.0).rotate_x(s_roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
        let mut prev: Option<(f32, f32)> = None;
        for ai in 0..=8 {
            let phi = -1.28 + (ai as f32 / 8.0) * 2.56;
            let (sp, cp) = phi.sin_cos();
            let n_w = up_s.scale(cp).add(right_s.scale(sp)).normalized();
            if n_w.dot(vdir) > 0.12 {
                let p = proj(center.add(n_w.scale(rad * 0.93)));
                if let Some((ax, ay)) = prev {
                    stroke_line_masked(pixmap, ax, ay, p.x, p.y, 0.68 * s, striation_col, body_mask);
                }
                prev = Some((p.x, p.y));
            } else {
                prev = None;
            }
        }
    }

    // 2. Blue-noise / Jittered-Grid Poisson-Disk spot distribution in `(u, phi)` 3D surface space!
    // Wraps organically across the ENTIRE dorsal & lateral flank (`phi` in `-1.52..=1.52`, `u` in `0.06..0.90`).
    const NU: usize = 13;
    const NPHI: usize = 9;
    let du = 5.95 / NU as f32;
    let dphi = 3.04 / NPHI as f32;
    for iu in 0..NU {
        for ip in 0..NPHI {
            // Deterministic stratified jitter (Poisson-like minimum spacing, zero grid regularity!)
            let ju = (h2(iu as u32, ip as u32, 11) - 0.5) * 0.66;
            let jp = (h2(iu as u32, ip as u32, 29) - 0.5) * 0.68;
            let ts = (0.38 + (iu as f32 + 0.5 + ju) * du).clamp(0.15, 6.55);
            let phi = -1.52 + (ip as f32 + 0.5 + jp) * dphi;
            // Slightly sparser near extreme tail tip & lower lateral transition
            let keep_roll = h2(iu as u32, ip as u32, 47);
            if phi.abs() > 1.30 && keep_roll < 0.28 {
                continue;
            }
            if ts > 5.4 && keep_roll < 0.35 {
                continue;
            }

            let (center, rad, s_roll) = sample_spine_roll(pose, ts);
            let up_s = Vec3::new(0.0, 1.0, 0.0).rotate_x(s_roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
            let right_s = Vec3::new(0.0, 0.0, 1.0).rotate_x(s_roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
            let (sp, cp) = phi.sin_cos();
            let n_w = up_s.scale(cp).add(right_s.scale(sp)).normalized();
            let facing = n_w.dot(vdir);
            if facing <= 0.14 {
                continue;
            }
            let wp = center.add(n_w.scale(rad * 0.93));
            let pt = proj(wp);

            // Varied organic spot size (slightly larger along mid-back, smaller toward snout/flank/tail)
            let size_var = 0.62 + 0.72 * h2(iu as u32, ip as u32, 73);
            let body_taper = (0.58 + (rad / 12.4).clamp(0.25, 1.0) * 0.55) * (1.0 - 0.22 * (phi.abs() / 1.52));
            let r = (1.18 * size_var * body_taper) * s;
            let ry = (r * (0.48 + 0.52 * facing)).max(0.45 * s);
            let col = if size_var > 0.92 { dot_col } else { dot_soft };
            fill_ellipse_rot(pixmap, pt.x, pt.y, r, ry, 0.0, col, body_mask);
        }
    }

    // 3. Organic scattered spots on dorsal fin, pectoral fins & wide squared snout!
    for (idx, &(fu, fv, rm)) in [
        (0.28_f32, 0.35_f32, 1.05_f32),
        (0.54, 0.42, 0.92),
        (0.44, 0.66, 0.78),
        (0.72, 0.28, 0.86),
        (0.20, 0.72, 0.74),
    ]
    .iter()
    .enumerate()
    {
        let p_a = pose.dorsal[0].lerp(pose.dorsal[2], fu);
        let p_b = pose.dorsal[4].lerp(pose.dorsal[2], fu);
        let sp = proj(p_a.lerp(p_b, fv));
        let r = rm * s * (0.85 + 0.25 * (idx % 2) as f32);
        fill_ellipse_rot(pixmap, sp.x, sp.y, r, r, 0.0, dot_col, body_mask);
    }

    if up_w.dot(vdir) > -0.10 {
        let body_depth = proj(pose.spine[2]).depth;
        for pec in [&pose.pec_l, &pose.pec_r] {
            // Skip far-side pectoral fin spots when hidden behind the body in broadside left/right views!
            if proj(pec[1]).depth < body_depth - 2.0 {
                continue;
            }
            for &(u, v, r_mul) in &[
                (0.26_f32, 0.24_f32, 1.08_f32),
                (0.48, 0.34, 0.96),
                (0.68, 0.20, 0.86),
                (0.36, 0.62, 0.90),
                (0.62, 0.50, 0.78),
                (0.82, 0.26, 0.70),
            ] {
                let p_edge = pec[0].lerp(pec[2], u);
                let wp = p_edge.lerp(pec[3], v);
                let sp = proj(wp);
                fill_ellipse_rot(pixmap, sp.x, sp.y, r_mul * s, r_mul * 0.84 * s, 0.0, dot_col, body_mask);
            }
        }
        for &(lx, lz, rm) in &[
            (0.4_f32, -7.8_f32, 0.85_f32),
            (-0.6, -4.1, 1.02),
            (0.2, 0.2, 0.96),
            (-0.8, 4.4, 1.04),
            (0.5, 7.6, 0.84),
            (-3.4, -6.2, 0.94),
            (-2.8, -1.8, 0.88),
            (-3.2, 2.4, 0.92),
            (-3.5, 6.4, 0.96),
        ] {
            let wp = pose.spine[0].add(rot(Vec3::new(lx, 5.0, lz)));
            let sp = proj(wp);
            fill_ellipse_rot(pixmap, sp.x, sp.y, rm * s, rm * 0.84 * s, 0.0, dot_col, body_mask);
        }
    }
}

/// Draws Orca's iconic soft pale silver-grey saddle patch behind the dorsal fin across the upper back.
fn draw_orca_saddle_patch(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));
    let right_w = rot(Vec3::new(0.0, 0.0, 1.0));

    let saddle_col = Color::from_rgba8(146, 158, 174, 215);
    let saddle_hi = Color::from_rgba8(178, 188, 202, 155);

    // Smooth teardrop-shaped saddle wrapping gently behind the dorsal fin (`t = 3.3 .. 4.9`)
    let stations: [(f32, f32); 5] = [
        (3.30, 0.42),
        (3.68, 0.78),
        (4.10, 0.86),
        (4.52, 0.62),
        (4.92, 0.28),
    ];
    let mut left_pts: Vec<(f32, f32)> = Vec::with_capacity(5);
    let mut right_pts: Vec<(f32, f32)> = Vec::with_capacity(5);
    for &(ts, span) in &stations {
        let (center, rad) = sample_spine(pose, ts);
        let mut ring_vis: Vec<(f32, f32)> = Vec::with_capacity(7);
        for k in 0..7 {
            let frac = (k as f32 / 6.0) * 2.0 - 1.0;
            let ang = frac * span;
            let (sa, ca) = ang.sin_cos();
            let n_w = up_w.scale(ca).add(right_w.scale(sa)).normalized();
            if n_w.dot(vdir) > -0.05 {
                let sp = proj(center.add(n_w.scale(rad * 0.94)));
                ring_vis.push((sp.x, sp.y));
            }
        }
        if ring_vis.len() >= 2 {
            left_pts.push(ring_vis[0]);
            right_pts.push(*ring_vis.last().unwrap());
        }
    }

    if left_pts.len() >= 2 {
        let mut pb = PathBuilder::new();
        pb.move_to(left_pts[0].0, left_pts[0].1);
        for i in 1..left_pts.len() {
            let prev = left_pts[i - 1];
            let curr = left_pts[i];
            pb.quad_to(prev.0, prev.1, 0.5 * (prev.0 + curr.0), 0.5 * (prev.1 + curr.1));
        }
        let lt = *left_pts.last().unwrap();
        let rb = *right_pts.last().unwrap();
        pb.line_to(lt.0, lt.1);
        pb.line_to(rb.0, rb.1);
        for i in (0..right_pts.len() - 1).rev() {
            let prev = right_pts[i + 1];
            let curr = right_pts[i];
            pb.quad_to(prev.0, prev.1, 0.5 * (prev.0 + curr.0), 0.5 * (prev.1 + curr.1));
        }
        pb.line_to(right_pts[0].0, right_pts[0].1);
        pb.close();

        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(saddle_col);
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
        }
    }

    if up_w.dot(vdir) > 0.12 {
        let (c_a, r_a) = sample_spine(pose, 3.85);
        let (c_b, r_b) = sample_spine(pose, 4.45);
        let p_a = proj(c_a.add(up_w.scale(r_a * 0.88)));
        let p_b = proj(c_b.add(up_w.scale(r_b * 0.88)));
        stroke_line_masked(pixmap, p_a.x, p_a.y, p_b.x, p_b.y, 2.1 * s, saddle_hi, body_mask);
    }
}

/// Draws Orca's iconic crisp pure-white oval eye patch behind & slightly above each eye,
/// plus the bold snowy-white rear flank blaze sweeping up onto the sides behind the pectoral fins!
fn draw_orca_eye_patches_and_flank_blaze(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot_body = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let rot_head = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);

    // 1. Sweeping pure-white rear flank blaze (`spine[3.8]` -> `spine[5.2]` curving smoothly upward-back)
    let fwd_b = rot_body(Vec3::new(1.0, 0.0, 0.0));
    let up_b = rot_body(Vec3::new(0.0, 1.0, 0.0));
    let (flank_c, flank_r) = sample_spine(pose, 4.45);
    for side in [-1.0_f32, 1.0_f32] {
        let n_w = rot_body(Vec3::new(-0.08, -0.06, side)).normalized();
        let facing = n_w.dot(vdir);
        if facing <= 0.22 {
            continue;
        }
        let center_w = flank_c.add(n_w.scale(flank_r * 0.88));
        let cp = proj(center_w);
        // Swoop backward and upward toward the dorsal tail side
        let axis_w = fwd_b.scale(-1.0).add(up_b.scale(0.42)).normalized();
        let ap = proj(center_w.add(axis_w.scale(6.0)));
        let tilt = (ap.y - cp.y).atan2(ap.x - cp.x);
        let axis_len = ((ap.x - cp.x).hypot(ap.y - cp.y) / (6.0 * s)).clamp(0.30, 1.0);
        let rx = 7.4 * s * axis_len;
        let ry = 2.75 * s * (0.45 + 0.55 * facing);
        fill_ellipse_rot(pixmap, cp.x, cp.y, rx, ry, tilt, pal.belly, body_mask);
    }

    if pose.submerge > 0.55 {
        return;
    }

    // 2. Iconic crisp pure-white oval eye patch behind & slightly above each eye!
    let patch_anchor = pose.spine[1].lerp(pose.spine[2], 0.42);
    let patch_r = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.42);
    let fwd_h = rot_head(Vec3::new(1.0, 0.0, 0.0));
    let up_h = rot_head(Vec3::new(0.0, 1.0, 0.0));

    for side in [-1.0_f32, 1.0_f32] {
        let local_n = Vec3::new(0.08, 0.36, side * 0.93).normalized();
        let world_n = rot_head(local_n).normalized();
        let facing = world_n.dot(vdir);
        if facing <= 0.18 {
            continue;
        }
        let center_w = patch_anchor.add(world_n.scale(patch_r * 0.88));
        let cp = proj(center_w);
        let axis_w = fwd_h.scale(-1.0).add(up_h.scale(0.16)).normalized();
        let ap = proj(center_w.add(axis_w.scale(5.0)));
        let tilt = (ap.y - cp.y).atan2(ap.x - cp.x);
        let axis_len = ((ap.x - cp.x).hypot(ap.y - cp.y) / (5.0 * s)).clamp(0.28, 1.0);
        let rx = 5.4 * s * axis_len;
        let ry = 2.35 * s * (0.48 + 0.52 * facing);
        fill_ellipse_rot(pixmap, cp.x, cp.y, rx, ry, tilt, pal.belly, body_mask);
    }
}

/// Draws the 100%-opaque creamy-white belly countershading + variant dorsal markings clipped inside the SDF mask,
/// accurately transforming in 3D across all yaws AND full 360° barrel rolls (`rotate_x`).
pub(super) fn draw_belly_and_shading(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);

    // Local body basis vectors rotated into world space
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));
    let belly_w = up_w.scale(-1.0);

    // 1. Subtle deeper dorsal ridge shading & glossy highlight on upper back
    let dorsal_facing = up_w.dot(vdir);
    if dorsal_facing > -0.45 {
        for i in 0..pose.spine.len() - 1 {
            let r0 = pose.spine_radii[i];
            let r1 = pose.spine_radii[i + 1];
            let p0 = proj(pose.spine[i].add(up_w.scale(r0 * 0.62)));
            let p1 = proj(pose.spine[i + 1].add(up_w.scale(r1 * 0.62)));
            stroke_line_masked(
                pixmap,
                p0.x,
                p0.y,
                p1.x,
                p1.y,
                (r0 + r1) * 0.28 * s,
                pal.dorsal_deep,
                body_mask,
            );
        }
        // Soft curved specular sheen high along the rounded upper flank
        let h0 = proj(pose.spine[1].add(up_w.scale(pose.spine_radii[1] * 0.44)));
        let h1 = proj(pose.spine[3].add(up_w.scale(pose.spine_radii[3] * 0.46)));
        let h2 = proj(pose.spine[5].add(up_w.scale(pose.spine_radii[5] * 0.36)));
        let hi_w = if pose.variant == SharkVariant::Orca {
            2.9 * s
        } else {
            2.4 * s
        };
        stroke_quad_masked(
            pixmap,
            (h0.x, h0.y),
            (h1.x, h1.y),
            (h2.x, h2.y),
            hi_w,
            pal.dorsal_hi,
            body_mask,
        );

        // Classic Blue Shark Reference Image #3: painterly dorsal fin rear-edge shade & leading highlight
        if pose.variant == SharkVariant::Classic {
            let dt0 = proj(pose.dorsal[2]);
            let dt1 = proj(pose.dorsal[3]);
            let dt2 = proj(pose.dorsal[4]);
            stroke_quad_masked(pixmap, (dt0.x, dt0.y), (dt1.x, dt1.y), (dt2.x, dt2.y), 3.2 * s, pal.dorsal_deep, body_mask);
            let dl0 = proj(pose.dorsal[0].lerp(pose.dorsal[1], 0.35));
            let dl1 = proj(pose.dorsal[1].lerp(pose.dorsal[2], 0.60));
            stroke_line_masked(pixmap, dl0.x, dl0.y, dl1.x, dl1.y, 1.5 * s, pal.dorsal_hi, body_mask);
        }

        // Orca glossy sheen on the tall dramatic black dorsal fin
        if pose.variant == SharkVariant::Orca {
            let d0 = proj(pose.dorsal[0].lerp(pose.dorsal[1], 0.45));
            let d1 = proj(pose.dorsal[1].lerp(pose.dorsal[2], 0.55));
            stroke_line_masked(pixmap, d0.x, d0.y, d1.x, d1.y, 1.9 * s, pal.dorsal_hi, body_mask);
        }

        // Hammerhead dorsal sheen along the top of the T-shaped cephalofoil
        if let Some((h_pts, h_r)) = pose.hammer {
            let hl = proj(h_pts[0].add(up_w.scale(h_r[0] * 0.36)));
            let hc = proj(h_pts[2].add(up_w.scale(h_r[2] * 0.42)));
            let hr = proj(h_pts[4].add(up_w.scale(h_r[4] * 0.36)));
            stroke_quad_masked(pixmap, (hl.x, hl.y), (hc.x, hc.y), (hr.x, hr.y), 2.0 * s, pal.dorsal_hi, body_mask);
        }
    }

    // 1b. Variant dorsal coat markings (drawn BEFORE the white belly so they stay strictly on the dorsal coat!)
    match pose.variant {
        SharkVariant::WhaleShark => draw_whale_shark_markings(pixmap, pose, origin, s, body_mask),
        SharkVariant::Orca => draw_orca_saddle_patch(pixmap, pose, origin, s, body_mask),
        SharkVariant::Classic | SharkVariant::Hammerhead => {}
    }

    // 2. When barrel-rolled belly-up (belly facing viewer), tint underside of pectoral fins creamy-white!
    let belly_view = belly_w.dot(vdir);
    if belly_view > 0.18 && pose.variant != SharkVariant::Orca {
        for pec in [&pose.pec_l, &pose.pec_r] {
            let p0 = proj(pec[0]);
            let p1 = proj(pec[1]);
            let p2 = proj(pec[2]);
            let p3 = proj(pec[3]);
            let mut pb = PathBuilder::new();
            pb.move_to(p0.x, p0.y);
            pb.line_to(p1.x, p1.y);
            pb.line_to(p2.x, p2.y);
            pb.line_to(p3.x, p3.y);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(pal.belly_shade);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
            }
        }
    }

    // 2b. Hammerhead smooth ventral countershading across the lower underside of the T-shaped cephalofoil!
    if let Some((h_pts, h_r)) = pose.hammer {
        if belly_view > 0.02 {
            let mut hb_top: Vec<(f32, f32)> = Vec::with_capacity(5);
            let mut hb_bot: Vec<(f32, f32)> = Vec::with_capacity(5);
            for i in 0..5 {
                let p_u = proj(h_pts[i].add(belly_w.scale(h_r[i] * 0.52)));
                let p_b = proj(h_pts[i].add(belly_w.scale(h_r[i] * 1.18)));
                hb_top.push((p_u.x, p_u.y));
                hb_bot.push((p_b.x, p_b.y));
            }
            let mut pb = PathBuilder::new();
            pb.move_to(hb_top[0].0, hb_top[0].1);
            for p in &hb_top[1..] {
                pb.line_to(p.0, p.1);
            }
            for p in hb_bot.iter().rev() {
                pb.line_to(p.0, p.1);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(pal.belly);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
            }
        }
    }

    // 3. Seamless single-polygon 100%-opaque creamy-white belly silhouette (ZERO internal grid seams!)
    // Strictly 3D front-hemisphere culled (`dir_w.dot(vdir) > 0.01`) so the underside belly NEVER
    // bleeds over the dorsal back from back-above or over the snout/forehead from front-above!
    let head_fwd_view = rot(Vec3::new(1.0, 0.0, 0.0)).dot(vdir);
    let back_above_occluded = head_fwd_view < -0.52 && belly_view < 0.02;
    let front_upright = head_fwd_view > 0.72 && belly_view < 0.05;
    let max_belly_ring = if back_above_occluded {
        0
    } else if front_upright {
        2
    } else {
        8
    };

    const N_ANG: usize = 9;
    let mut top_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut bot_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut snout_cap_pts: Vec<(f32, f32)> = Vec::new();
    let mut tail_cap_pts: Vec<(f32, f32)> = Vec::new();

    for i in 0..max_belly_ring {
        let r = pose.spine_radii[i];
        let base_ang = match pose.variant {
            // Orca: crisp snowy chin/throat/belly swooping dramatically UP onto the rear flanks (`i = 4..5`)!
            SharkVariant::Orca => match i {
                0 => 0.72,
                1 => 1.04,
                2 => 1.02,
                3 => 1.06,
                4 => 1.40, // iconic white rear flank blaze!
                5 => 1.46,
                6 => 0.68,
                _ => 0.45,
            },
            SharkVariant::WhaleShark => match i {
                0 => 0.90,
                1 => 1.08,
                2..=3 => 1.12,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Hammerhead => match i {
                0 => 0.80,
                1 => 1.04,
                2..=3 => 1.14,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Classic => match i {
                0 => 0.92, // sleek pointed nose tip stays blue on top, clean white countershading along lower snout
                1 => 1.24, // sweeps cleanly across the lower cheek/jaw right below the eye
                2..=3 => 1.10, // stays cleanly BELOW the near pectoral fin root so zero white sliver traps above the wing!
                4..=5 => 1.04,
                _ => 0.78,
            },
        };

        let mut vis_pts: Vec<(f32, f32)> = Vec::with_capacity(N_ANG);
        let node_roll = pose.spine_rolls[i];
        let belly_i = Vec3::new(0.0, -1.0, 0.0)
            .rotate_x(node_roll)
            .rotate_z(pose.pitch)
            .rotate_y(pose.yaw);
        let right_i = Vec3::new(0.0, 0.0, 1.0)
            .rotate_x(node_roll)
            .rotate_z(pose.pitch)
            .rotate_y(pose.yaw);
        for k in 0..N_ANG {
            let frac = (k as f32 / (N_ANG - 1) as f32) * 2.0 - 1.0; // -1.0 .. +1.0
            let eff_ang = frac * base_ang;
            let (sa, ca) = eff_ang.sin_cos();
            // Push ventral bottom slightly outward so it fills cleanly to the SDF mask edge with zero blue fringe!
            // For Classic Blue Shark at `i = 1..=3`, reach cleanly down across the deeper ventral belly keel capsules!
            let ventral_extra = if pose.variant == SharkVariant::Classic && (1..=3).contains(&i) {
                1.72
            } else if pose.variant == SharkVariant::Classic && i == 4 {
                1.48
            } else {
                1.24
            };
            let boost = lerp(ventral_extra, 1.02, frac.abs().powf(1.4));
            let dir_w = belly_i.scale(ca).add(right_i.scale(sa)).normalized();
            let ndotv = dir_w.dot(vdir);
            if ndotv > 0.01 {
                // In side/3-4 upright views, gently push the bottom silhouette horizon outward along `belly_i`
                // so the creamy white belly kisses the SDF bottom edge with zero blue fringe, while still
                // staying 100% hidden whenever `ndotv <= 0.01` (front-above & back-above views)!
                let horizon_push = if belly_view < 0.0 && ndotv < 0.24 && head_fwd_view.abs() < 0.68 {
                    let h = 1.0 - (ndotv / 0.24).clamp(0.0, 1.0);
                    belly_i.scale(r * 0.28 * h)
                } else {
                    Vec3::default()
                };
                let wp = pose.spine[i].add(dir_w.scale(r * boost)).add(horizon_push);
                let sp = proj(wp);
                vis_pts.push((sp.x, sp.y));
            }
        }

        if vis_pts.len() >= 2 {
            top_edge.push(vis_pts[0]);
            bot_edge.push(*vis_pts.last().unwrap());
            if i == 0 {
                snout_cap_pts = vis_pts;
            } else if i + 1 == max_belly_ring {
                tail_cap_pts = vis_pts;
            }
        }
    }

    if top_edge.len() >= 2 {
        let mut pb = PathBuilder::new();
        if snout_cap_pts.len() >= 2 {
            pb.move_to(snout_cap_pts[0].0, snout_cap_pts[0].1);
        } else {
            pb.move_to(top_edge[0].0, top_edge[0].1);
        }

        for idx in 1..top_edge.len() {
            let prev = top_edge[idx - 1];
            let curr = top_edge[idx];
            let mx = 0.5 * (prev.0 + curr.0);
            let my = 0.5 * (prev.1 + curr.1);
            pb.quad_to(prev.0, prev.1, mx, my);
        }
        let last_top = *top_edge.last().unwrap();
        pb.line_to(last_top.0, last_top.1);

        for p in tail_cap_pts.iter().skip(1) {
            pb.line_to(p.0, p.1);
        }

        let last_bot = *bot_edge.last().unwrap();
        pb.line_to(last_bot.0, last_bot.1);
        for idx in (0..bot_edge.len() - 1).rev() {
            let prev = bot_edge[idx + 1];
            let curr = bot_edge[idx];
            let mx = 0.5 * (prev.0 + curr.0);
            let my = 0.5 * (prev.1 + curr.1);
            pb.quad_to(prev.0, prev.1, mx, my);
        }
        pb.line_to(bot_edge[0].0, bot_edge[0].1);

        for p in snout_cap_pts.iter().rev().skip(1) {
            pb.line_to(p.0, p.1);
        }
        pb.close();

        if let Some(belly_path) = pb.finish() {
            let mut belly_paint = Paint::default();
            belly_paint.set_color(pal.belly);
            belly_paint.anti_alias = true;
            pixmap.fill_path(&belly_path, &belly_paint, FillRule::Winding, Transform::identity(), body_mask);
        }
    }

    // Soft creamy lower-jaw / chin cap: strictly occluded under the overhanging snout when viewed
    // upright from above (`chin_view <= 0.04`), and revealed cleanly during pitched-up Bites & BarrelRolls!
    let chin_n = rot(Vec3::new(0.32, -0.95, 0.0)).normalized();
    let chin_view = chin_n.dot(vdir);
    if chin_view > 0.04 || (pose.variant == SharkVariant::WhaleShark && chin_view > -0.02 && belly_view > -0.04) {
        let chin_anchor = pose.spine[0].lerp(pose.spine[1], 0.45);
        let chin_r = lerp(pose.spine_radii[0], pose.spine_radii[1], 0.45);
        let chin_p = proj(chin_anchor.add(belly_w.scale(chin_r * 0.74)));
        let rx_mul = if pose.variant == SharkVariant::WhaleShark { 1.25 } else { 0.96 };
        fill_ellipse_rot(
            pixmap,
            chin_p.x,
            chin_p.y,
            chin_r * rx_mul * s,
            chin_r * 0.62 * s,
            0.0,
            pal.belly,
            body_mask,
        );
    }

    // Classic Blue Shark Reference Image #3: crisp foreground pectoral wing shading (leading highlight + deeper navy tip)
    // Note: Do NOT overpaint the far pectoral fin (`p1.depth < body_depth`) since 22° camera elevation projects its root
    // upward across the mid-flank behind the gills!
    if pose.variant == SharkVariant::Classic {
        let body_depth = spine_p[2].depth;
        for pec in [&pose.pec_l, &pose.pec_r] {
            let p0 = proj(pec[0]);
            let p1 = proj(pec[1]);
            let p2 = proj(pec[2]);
            let p3 = proj(pec[3]);
            if p1.depth > body_depth + 2.0 {
                let mut pb = PathBuilder::new();
                pb.move_to(p0.x, p0.y - 0.8 * s);
                pb.line_to(p1.x, p1.y);
                pb.line_to(p2.x, p2.y);
                pb.line_to(p3.x, p3.y - 0.6 * s);
                pb.close();
                if let Some(path) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(pal.dorsal);
                    paint.anti_alias = true;
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
                }
                stroke_quad_masked(pixmap, (p0.x, p0.y), (p1.x, p1.y), (p2.x, p2.y), 1.5 * s, pal.dorsal_hi, body_mask);
                let tip_a = (lerp(p1.x, p2.x, 0.56), lerp(p1.y, p2.y, 0.56));
                stroke_line_masked(pixmap, tip_a.0, tip_a.1, p2.x, p2.y, 2.5 * s, pal.dorsal_deep, body_mask);
            }
        }
    }

    // Orca iconic pure-white oval eye patch + sweeping rear flank blaze (drawn cleanly over black & belly!)
    if pose.variant == SharkVariant::Orca {
        draw_orca_eye_patches_and_flank_blaze(pixmap, pose, pal, origin, s, body_mask);
    }

    // Subtle plump tummy center contour accent on belly-up barrel roll
    if belly_view > 0.42 {
        stroke_quad_masked(
            pixmap,
            (spine_p[1].x, spine_p[1].y),
            (spine_p[3].x, spine_p[3].y),
            (spine_p[5].x, spine_p[5].y),
            1.1 * s,
            pal.belly_shade,
            body_mask,
        );
    }
}

/// Draws subtle internal depth rims separating foreground pectoral fins & dorsal fin from torso.
pub(super) fn draw_fin_depth_rims(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let body_depth = spine_p[2].depth;
    let rim_w = 1.05 * s;

    for pec in [&pose.pec_l, &pose.pec_r] {
        let p0 = proj(pec[0]);
        let p1 = proj(pec[1]);
        let p3 = proj(pec[3]);
        // Only accent the foreground pectoral fin crease
        if p1.depth > body_depth + 3.0 {
            stroke_quad_masked(
                pixmap,
                (p0.x, p0.y),
                ((p0.x + p3.x) * 0.5, (p0.y + p3.y) * 0.5 + 1.2 * s),
                (p3.x, p3.y),
                rim_w,
                pal.ink,
                body_mask,
            );
        }
    }
}


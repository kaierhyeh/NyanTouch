use tiny_skia::{Color, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::species::cat::{CatRigPose, Coat};

use super::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};
use super::Palette;

#[inline]
fn view_dir() -> Vec3 {
    Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos())
}

/// Samples interpolated 3D position, radius, and orthonormal local frame `(center, r, fwd, up, right)`
/// along the 5-node cat spine (`t` in `0.0..=4.0`, where `0` = rump and `4` = neck/chest).
fn sample_spine_frame(pose: &CatRigPose, t: f32) -> (Vec3, f32, Vec3, Vec3, Vec3) {
    let clamped = t.clamp(0.0, 4.0);
    let idx = (clamped.floor() as usize).min(3);
    let frac = clamped - idx as f32;
    let center = pose.spine[idx].lerp(pose.spine[idx + 1], frac);
    let r = lerp(pose.spine_radii[idx], pose.spine_radii[idx + 1], frac);

    let tangent = pose.spine[idx + 1].sub(pose.spine[idx]);
    let fwd = if tangent.len() > 1e-4 {
        tangent.normalized()
    } else {
        pose.spine[4].sub(pose.spine[0]).normalized()
    };

    // During somersault roll, orient "up" radially outward from the curl wheel center so stripes wrap outside!
    let up_hint = if pose.roll_blend > 0.25 {
        let wheel_c = pose.spine[2].lerp(pose.head, 0.35);
        let out = center.sub(wheel_c);
        if out.len() > 1e-3 {
            out.normalized()
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        }
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };

    let raw_right = Vec3::new(
        fwd.y * up_hint.z - fwd.z * up_hint.y,
        fwd.z * up_hint.x - fwd.x * up_hint.z,
        fwd.x * up_hint.y - fwd.y * up_hint.x,
    );
    let right = if raw_right.len() > 1e-4 {
        raw_right.normalized()
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let up = Vec3::new(
        right.y * fwd.z - right.z * fwd.y,
        right.z * fwd.x - right.x * fwd.z,
        right.x * fwd.y - right.y * fwd.x,
    )
    .normalized();

    (center, r, fwd, up, right)
}

/// Draws true 3D cylindrical surface-wrapped tabby stripes around the rounded torso back!
/// Replaces flat 2D spine-perpendicular lines so rear views curve organically over the dome of the back
/// and NEVER collapse into rigid wooden-bar `#` lines!
fn draw_3d_wrapped_back_stripes(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    col: Color,
    origin: Vec2,
    s: f32,
    width_mul: f32,
    torso_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let stations = [0.65_f32, 1.48, 2.32, 3.12];
    const SAMPLES: usize = 9;

    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;

    for (si, &ts) in stations.iter().enumerate() {
        let (center, rad, fwd, up, right) = sample_spine_frame(pose, ts);
        let max_theta = if si == 0 || si == 3 { 1.10_f32 } else { 1.24_f32 }; // ~63°..71° down each flank

        // Collect contiguous front-facing arc segments
        let mut seg: Vec<(f32, f32)> = Vec::with_capacity(SAMPLES);
        let flush_seg = |pm: &mut Pixmap, pts: &[(f32, f32)], w: f32| {
            if pts.len() < 2 {
                return;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0, pts[0].1);
            if pts.len() == 2 {
                pb.line_to(pts[1].0, pts[1].1);
            } else {
                for i in 1..pts.len() - 1 {
                    let mx = 0.5 * (pts[i].0 + pts[i + 1].0);
                    let my = 0.5 * (pts[i].1 + pts[i + 1].1);
                    pb.quad_to(pts[i].0, pts[i].1, mx, my);
                }
                let last = *pts.last().unwrap();
                pb.line_to(last.0, last.1);
            }
            if let Some(path) = pb.finish() {
                let st = Stroke {
                    width: w,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &paint, &st, Transform::identity(), torso_mask);
            }
        };

        for k in 0..SAMPLES {
            let u = (k as f32 / (SAMPLES - 1) as f32) * 2.0 - 1.0; // -1..+1
            let theta = u * max_theta;
            let (st, ct) = theta.sin_cos();
            let n = up.scale(ct).add(right.scale(st)).normalized();
            if n.dot(vdir) > -0.06 {
                // Slight natural chevron backward sweep down the flanks
                let sweep_back = -u.abs() * 1.35;
                let wp = center.add(n.scale(rad * 0.94)).add(fwd.scale(sweep_back));
                let sp = project(wp, origin, s);
                seg.push((sp.x, sp.y));
            } else if seg.len() >= 2 {
                flush_seg(pixmap, &seg, width_mul * s);
                seg.clear();
            } else {
                seg.clear();
            }
        }
        flush_seg(pixmap, &seg, width_mul * s);
    }
}

/// Projects a 3D cylindrical surface patch `(t_s, theta_rad)` on the torso, returning
/// `(screen_pos, facing_dot, local_radius, spine_screen_tilt)` if front-facing.
fn torso_surface_spot(
    pose: &CatRigPose,
    t_s: f32,
    theta: f32,
    min_dot: f32,
    origin: Vec2,
    s: f32,
) -> Option<(Projected, f32, f32, f32)> {
    let vdir = view_dir();
    let (center, rad, fwd, up, right) = sample_spine_frame(pose, t_s);
    let (st, ct) = theta.sin_cos();
    let n = up.scale(ct).add(right.scale(st)).normalized();
    let facing = n.dot(vdir);
    if facing <= min_dot {
        return None;
    }
    let wp = center.add(n.scale(rad * 0.92));
    let sp = project(wp, origin, s);
    let fp = project(wp.add(fwd.scale(4.0)), origin, s);
    let tilt = (fp.y - sp.y).atan2(fp.x - sp.x);
    Some((sp, facing, rad, tilt))
}

/// Layer A: Coat markings belonging strictly to the **torso and legs**, clipped to `torso_mask`!
/// Separated completely from Head AND Tail so foreground limbs/head/tail occlude with 100% solidity!
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_torso_markings(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    leg_proj: &[(Projected, Projected, Projected, f32)],
    origin: Vec2,
    s: f32,
    torso_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let roll = pose.roll_blend;

    match coat {
        Coat::Orange => {
            let Some(st) = pal.stripe else { return };
            draw_3d_wrapped_back_stripes(pixmap, pose, st, origin, s, 2.35, torso_mask);
        }
        Coat::Bengal => {
            // Bengal Cat (Image #2): warm golden-amber coat, creamy belly/chest,
            // 3D surface-wrapped two-tone espresso rosettes, and crisp dark leg bands!
            let Some(espresso) = pal.stripe else { return };
            let cream = pal.patch.unwrap_or(Color::from_rgba8(248, 232, 198, 255));
            let cocoa_inner = Color::from_rgba(
                (pal.fur.red() * 0.68 + espresso.red() * 0.32).clamp(0.0, 1.0),
                (pal.fur.green() * 0.64 + espresso.green() * 0.36).clamp(0.0, 1.0),
                (pal.fur.blue() * 0.60 + espresso.blue() * 0.40).clamp(0.0, 1.0),
                1.0,
            )
            .unwrap_or(espresso);

            // 1. Creamy chest & underside belly (3D front/ventral anchored!)
            let fwd_body = pose.spine[4].sub(pose.spine[0]).normalized();
            let chest_vis = fwd_body.dot(vdir);
            if roll < 0.45 && chest_vis > -0.08 {
                let chest_w = pose.spine[4].add(fwd_body.scale(pose.spine_radii[4] * 0.46));
                let chest = project(chest_w, origin, s);
                let sq = (0.45 + 0.55 * chest_vis.max(0.0)).clamp(0.45, 1.0);
                fill_ellipse_rot(pixmap, chest.x, chest.y + 3.4 * s, 6.2 * s * sq, 5.8 * s, 0.0, cream, torso_mask);
            }
            for &ts in &[1.2_f32, 2.2, 3.1] {
                if let Some((sp, facing, rad, tilt)) = torso_surface_spot(pose, ts, std::f32::consts::PI, -0.05, origin, s) {
                    let sq = (0.45 + 0.55 * facing.max(0.0)).clamp(0.45, 1.0);
                    fill_ellipse_rot(pixmap, sp.x, sp.y, rad * 0.62 * s, rad * 0.34 * s * sq, tilt, cream, torso_mask);
                }
            }

            // 2. Subtle dark dorsal spine chain line along center back
            for &ts in &[0.65_f32, 1.40, 2.15, 2.90, 3.50] {
                if let Some((sp, facing, _, tilt)) = torso_surface_spot(pose, ts, 0.0, 0.05, origin, s) {
                    let sq = (0.48 + 0.52 * facing).clamp(0.48, 1.0);
                    fill_ellipse_rot(pixmap, sp.x, sp.y, 2.8 * s, 1.35 * s * sq, tilt, espresso, torso_mask);
                }
            }

            // 3. Signature Bengal two-tone rosettes wrapped cleanly in 3D across both flanks (well-spaced, zero clumping!)
            const ROSETTES: [(f32, f32, f32, f32); 10] = [
                (2.75, 0.72, 3.25, 2.55),
                (2.75, -0.72, 3.25, 2.55),
                (1.85, 0.96, 3.65, 2.85),
                (1.85, -0.96, 3.65, 2.85),
                (0.92, 0.74, 3.15, 2.45),
                (0.92, -0.74, 3.15, 2.45),
                (2.35, 1.52, 2.70, 2.15),
                (2.35, -1.52, 2.70, 2.15),
                (1.25, 1.48, 2.60, 2.05),
                (1.25, -1.48, 2.60, 2.05),
            ];
            for &(ts, theta, rx, ry) in &ROSETTES {
                if let Some((sp, facing, _, tilt)) = torso_surface_spot(pose, ts, theta, 0.06, origin, s) {
                    let foreshorten = (0.46 + 0.54 * facing).clamp(0.46, 1.0);
                    // Outer espresso rosette crescent/ring
                    fill_ellipse_rot(
                        pixmap,
                        sp.x,
                        sp.y,
                        rx * s,
                        ry * s * foreshorten,
                        tilt,
                        espresso,
                        torso_mask,
                    );
                    // Warm cocoa rosette center (offset slightly so outer espresso reads as authentic Bengal open ring!)
                    fill_ellipse_rot(
                        pixmap,
                        sp.x + 0.35 * s,
                        sp.y + 0.25 * s,
                        rx * 0.56 * s,
                        ry * 0.54 * s * foreshorten,
                        tilt,
                        cocoa_inner,
                        torso_mask,
                    );
                }
            }

            // 4. Crisp dark espresso Bengal leg bands across thighs & forearms
            if roll < 0.35 && pose.sleep_blend < 0.55 {
                for &(sh, kn, pw, r) in leg_proj.iter() {
                    for &(a, b, t_lerp) in &[(sh, kn, 0.48_f32), (kn, pw, 0.36_f32)] {
                        let mx = lerp(a.x, b.x, t_lerp);
                        let my = lerp(a.y, b.y, t_lerp);
                        let dx = b.x - a.x;
                        let dy = b.y - a.y;
                        let len = dx.hypot(dy).max(1.0);
                        let nx = -dy / len;
                        let ny = dx / len;
                        stroke_line_masked(
                            pixmap,
                            mx - nx * r * 0.95,
                            my - ny * r * 0.95,
                            mx + nx * r * 0.95,
                            my + ny * r * 0.95,
                            1.55 * s,
                            espresso,
                            torso_mask,
                        );
                    }
                }
            }
        }
        Coat::Calico => {
            // Image #3 Calico (三花貓): pure white chest/belly, sweeping warm orange back/flank saddle,
            // accented by organic charcoal-black shoulder, side-back, and lower-hip blotches!
            let orange = pal.stripe;
            let charcoal = pal.patch;

            // 1. Sweeping warm orange back & flank saddle (drawn first so charcoal blotches accent cleanly on top!)
            if let Some(org) = orange {
                const ORANGE_PATCHES: [(f32, f32, f32, f32); 5] = [
                    (2.35, 0.42, 8.6, 6.8),   // mid-back right sweep
                    (1.55, 0.72, 8.2, 6.4),   // lower-flank warm orange
                    (1.10, -0.35, 7.6, 6.2),  // rear back-left orange saddle
                    (2.85, 0.78, 6.6, 5.4),   // upper right shoulder orange sweep
                    (1.90, -0.82, 6.4, 5.2),  // left mid-flank orange sweep
                ];
                for &(ts, theta, rx, ry) in &ORANGE_PATCHES {
                    if let Some((sp, facing, _, tilt)) = torso_surface_spot(pose, ts, theta, -0.14, origin, s) {
                        let sq = (0.48 + 0.52 * facing.max(0.0)).clamp(0.48, 1.0);
                        fill_ellipse_rot(pixmap, sp.x, sp.y, rx * s, ry * s * sq, tilt, org, torso_mask);
                    }
                }
            }

            // 2. Crisp organic charcoal-black blotches matching Image #3 (shoulder spot, mid-back blotch, hip spot)
            if let Some(blk) = charcoal {
                const CHARCOAL_SPOTS: [(f32, f32, f32, f32); 4] = [
                    (2.95, 1.10, 4.4, 3.2),   // upper right shoulder charcoal spot
                    (1.65, 0.30, 6.8, 5.4),   // bold mid-back dark charcoal blotch
                    (0.85, 0.92, 4.2, 3.0),   // lower right hip charcoal spot
                    (1.20, -0.78, 5.6, 4.4),  // left rear charcoal saddle balance
                ];
                for &(ts, theta, rx, ry) in &CHARCOAL_SPOTS {
                    if let Some((sp, facing, _, tilt)) = torso_surface_spot(pose, ts, theta, -0.12, origin, s) {
                        let sq = (0.48 + 0.52 * facing.max(0.0)).clamp(0.48, 1.0);
                        fill_ellipse_rot(pixmap, sp.x, sp.y, rx * s, ry * s * sq, tilt, blk, torso_mask);
                    }
                }
            }
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            let Some(st) = pal.stripe else { return };
            let Some(bib) = pal.patch else { return };

            // 1. True 3D cylindrical surface-wrapped tabby stripes along the back (no wood bars!)
            draw_3d_wrapped_back_stripes(pixmap, pose, st, origin, s, 2.45, torso_mask);

            // 2. Plush lion chest bib (3D front-chest anchored — cleanly disappears from behind!)
            let fwd = pose.spine[4].sub(pose.spine[0]).normalized();
            let chest_vis = fwd.dot(vdir);
            if roll < 0.45 && chest_vis > -0.05 {
                let chest_w = pose.spine[4].add(fwd.scale(pose.spine_radii[4] * 0.42));
                let chest = project(chest_w, origin, s);
                let sq = (0.45 + 0.55 * chest_vis.max(0.0)).clamp(0.45, 1.0);
                fill_ellipse_rot(pixmap, chest.x, chest.y + 3.6 * s, 6.8 * s * sq, 6.2 * s, 0.0, bib, torso_mask);
            }

            // 3. Cute subtle light paw mittens
            if roll < 0.35 && pose.sleep_blend < 0.55 {
                for &(_sh, _kn, pw, r) in leg_proj.iter() {
                    fill_ellipse_rot(pixmap, pw.x, pw.y + 0.5 * s, r * 0.52, r * 0.50, 0.0, bib, torso_mask);
                }
            }
        }
        Coat::Black => {
            if let Some(bib) = pal.patch {
                let fwd = pose.spine[4].sub(pose.spine[0]).normalized();
                let chest_vis = fwd.dot(vdir);
                if roll < 0.45 && chest_vis > -0.05 {
                    let chest_w = pose.spine[4].add(fwd.scale(pose.spine_radii[4] * 0.42));
                    let chest = project(chest_w, origin, s);
                    let sq = (0.45 + 0.55 * chest_vis.max(0.0)).clamp(0.45, 1.0);
                    fill_ellipse_rot(pixmap, chest.x, chest.y + 3.8 * s, 7.8 * s * sq, 7.0 * s, 0.0, bib, torso_mask);
                }
            }
            if let Some(st) = pal.stripe {
                draw_3d_wrapped_back_stripes(pixmap, pose, st, origin, s, 2.2, torso_mask);
            }
        }
    }
}

/// Layer B: Coat markings belonging strictly to the **tail**, clipped to `tail_mask`!
/// Drawn on its own depth-sorted solid layer so the tail cleanly occludes back stripes/patches in rear views
/// and NEVER bleeds through the torso in front views!
pub(super) fn draw_tail_markings(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    tail_p: &[Projected],
    s: f32,
    tail_mask: Option<&Mask>,
) {
    let roll = pose.roll_blend;
    if tail_p.len() < 3 {
        return;
    }

    match coat {
        Coat::Orange => {
            let Some(st) = pal.stripe else { return };
            if roll < 0.45 {
                for i in (1..tail_p.len() - 1).step_by(2) {
                    let p = tail_p[i];
                    let prev = tail_p[i - 1];
                    let dx = p.x - prev.x;
                    let dy = p.y - prev.y;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let nx = -dy / len;
                    let ny = dx / len;
                    stroke_line_masked(
                        pixmap,
                        p.x - nx * 4.8 * s,
                        p.y - ny * 4.8 * s,
                        p.x + nx * 4.8 * s,
                        p.y + ny * 4.8 * s,
                        2.05 * s,
                        st,
                        tail_mask,
                    );
                }
            }
        }
        Coat::Bengal => {
            // Iconic Bengal alternating espresso tail rings + solid espresso tip (Image #2)!
            let Some(espresso) = pal.stripe else { return };
            if roll < 0.45 {
                for i in 9..tail_p.len() {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i - 1].x,
                        tail_p[i - 1].y,
                        tail_p[i].x,
                        tail_p[i].y,
                        5.2 * s,
                        espresso,
                        tail_mask,
                    );
                }
                for i in (1..9).step_by(2) {
                    let p = tail_p[i];
                    let prev = tail_p[i - 1];
                    let dx = p.x - prev.x;
                    let dy = p.y - prev.y;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let nx = -dy / len;
                    let ny = dx / len;
                    stroke_line_masked(
                        pixmap,
                        p.x - nx * 5.0 * s,
                        p.y - ny * 5.0 * s,
                        p.x + nx * 5.0 * s,
                        p.y + ny * 5.0 * s,
                        2.15 * s,
                        espresso,
                        tail_mask,
                    );
                }
            }
        }
        Coat::Calico => {
            // Image #3 Calico tail: crisp white base with bold warm orange & charcoal-black bands + orange tip!
            if let Some(org) = pal.stripe {
                for i in 1..4.min(tail_p.len()) {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i - 1].x,
                        tail_p[i - 1].y,
                        tail_p[i].x,
                        tail_p[i].y,
                        7.4 * s,
                        org,
                        tail_mask,
                    );
                }
                for i in 8..tail_p.len() {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i - 1].x,
                        tail_p[i - 1].y,
                        tail_p[i].x,
                        tail_p[i].y,
                        6.8 * s,
                        org,
                        tail_mask,
                    );
                }
            }
            if let Some(blk) = pal.patch {
                for i in 4..7.min(tail_p.len()) {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i - 1].x,
                        tail_p[i - 1].y,
                        tail_p[i].x,
                        tail_p[i].y,
                        7.2 * s,
                        blk,
                        tail_mask,
                    );
                }
                if tail_p.len() >= 11 {
                    stroke_line_masked(
                        pixmap,
                        tail_p[8].x,
                        tail_p[8].y,
                        tail_p[9].x,
                        tail_p[9].y,
                        5.2 * s,
                        blk,
                        tail_mask,
                    );
                }
            }
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            let Some(st) = pal.stripe else { return };
            if roll < 0.45 && pose.sleep_blend < 0.55 {
                for i in 8..tail_p.len() {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i - 1].x,
                        tail_p[i - 1].y,
                        tail_p[i].x,
                        tail_p[i].y,
                        5.8 * s,
                        st,
                        tail_mask,
                    );
                }
                for i in (2..8).step_by(2) {
                    let p = tail_p[i];
                    let prev = tail_p[i - 1];
                    let dx = p.x - prev.x;
                    let dy = p.y - prev.y;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let nx = -dy / len;
                    let ny = dx / len;
                    stroke_line_masked(
                        pixmap,
                        p.x - nx * 5.6 * s,
                        p.y - ny * 5.6 * s,
                        p.x + nx * 5.6 * s,
                        p.y + ny * 5.6 * s,
                        2.1 * s,
                        st,
                        tail_mask,
                    );
                }
            } else if pose.sleep_blend >= 0.55 {
                stroke_quad_masked(
                    pixmap,
                    (tail_p[5].x, tail_p[5].y + 0.6 * s),
                    (tail_p[8].x, tail_p[8].y + 0.6 * s),
                    (tail_p[10].x, tail_p[10].y + 0.6 * s),
                    4.4 * s,
                    st,
                    tail_mask,
                );
            }
        }
        Coat::Black => {}
    }
}

/// Layer C: Coat markings belonging strictly to the **head and ears**, clipped strictly to `head_mask`!
/// Drawn AFTER the solid opaque head volume fill so facial/ear markings stay razor-clean on the skull.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_head_markings(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    ear_l_p: &[Projected],
    ear_r_p: &[Projected],
    origin: Vec2,
    s: f32,
    head_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let head_pt_vis = |az: f32, el: f32, min_dot: f32| -> Option<(Projected, f32)> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let wd = local
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let d = wd.dot(vdir);
        if d < min_dot {
            return None;
        }
        let wp = pose.head.add(Vec3::new(
            wd.x * pose.head_rx * 0.96,
            wd.y * pose.head_ry * 0.96,
            wd.z * pose.head_rx * 0.96,
        ));
        Some((project(wp, origin, s), d))
    };

    match coat {
        Coat::Orange => {
            let Some(st) = pal.stripe else { return };
            for az in [-0.24_f32, 0.0, 0.24] {
                if let (Some((a, _)), Some((b, _))) =
                    (head_pt_vis(az, 0.85, 0.05), head_pt_vis(az * 0.85, 0.42, 0.05))
                {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.85 * s, st, head_mask);
                }
            }
            for side in [-1.0_f32, 1.0] {
                for row in [-0.14_f32, -0.28] {
                    if let (Some((a, _)), Some((b, _))) = (
                        head_pt_vis(side * 0.62, row, 0.05),
                        head_pt_vis(side * 0.96, row + 0.04, 0.05),
                    ) {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.75 * s, st, head_mask);
                    }
                }
            }
        }
        Coat::Bengal => {
            let Some(espresso) = pal.stripe else { return };
            let cream = pal.patch.unwrap_or(Color::from_rgba8(248, 232, 198, 255));
            let inner_ear = Color::from_rgba8(236, 188, 168, 255);

            let head_fwd = Vec3::new(1.0, 0.0, 0.0)
                .rotate_z(pose.head_pitch)
                .rotate_x(pose.head_roll)
                .rotate_y(pose.head_yaw);
            if head_fwd.dot(vdir) > 0.08 {
                for ear in [ear_l_p, ear_r_p] {
                    stroke_line_masked(pixmap, ear[1].x, ear[1].y, ear[2].x, ear[2].y, 2.2 * s, inner_ear, head_mask);
                }
            }
            // Dark ear rims
            for ear in [ear_l_p, ear_r_p] {
                stroke_line_masked(pixmap, ear[2].x, ear[2].y, ear[3].x, ear[3].y, 2.6 * s, espresso, head_mask);
            }
            // Creamy Bengal muzzle cushion
            if let Some((muzzle, _)) = head_pt_vis(0.0, -0.34, 0.08) {
                fill_ellipse_rot(pixmap, muzzle.x, muzzle.y + 0.3 * s, 5.2 * s, 3.3 * s, 0.0, cream, head_mask);
            }
            // Crisp dark espresso forehead M-stripes
            for az in [-0.26_f32, 0.0, 0.26] {
                if let (Some((a, _)), Some((b, _))) =
                    (head_pt_vis(az, 0.88, 0.04), head_pt_vis(az * 0.82, 0.36, 0.04))
                {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.75 * s, espresso, head_mask);
                }
            }
            // Iconic Bengal bold cheek streaks & temple spots
            for side in [-1.0_f32, 1.0] {
                for row in [-0.10_f32, -0.26] {
                    if let (Some((a, _)), Some((b, _))) = (
                        head_pt_vis(side * 0.56, row, 0.04),
                        head_pt_vis(side * 1.02, row + 0.06, 0.04),
                    ) {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.65 * s, espresso, head_mask);
                    }
                }
                if let Some((spot, d)) = head_pt_vis(side * 0.96, 0.16, 0.12) {
                    fill_ellipse_rot(pixmap, spot.x, spot.y, 1.45 * s * d.clamp(0.5, 1.0), 1.15 * s, 0.0, espresso, head_mask);
                }
            }
        }
        Coat::Calico => {
            // Image #3 Hachiware Calico Head:
            // - Crisp white V-blaze down center forehead & muzzle
            // - Warm orange left ear + left cheek hood (`az > 0` = screen-left when facing viewer, `ear_r_p`)
            // - Warm orange lower right cheek hood + bold charcoal-black right ear & upper right crown (`az < 0`, `ear_l_p`)
            if let Some(orange) = pal.stripe {
                // Screen-left (cat's right side `az > 0`): warm orange ear + cheek hood leaving center forehead white!
                stroke_line_masked(pixmap, ear_r_p[0].x, ear_r_p[0].y, ear_r_p[3].x, ear_r_p[3].y, 7.2 * s, orange, head_mask);
                if let Some((p, d)) = head_pt_vis(0.92, 0.32, -0.25) {
                    let sq = (0.50 + 0.50 * d.max(0.0)).clamp(0.50, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 8.2 * s * sq, 7.6 * s, 0.18, orange, head_mask);
                }
                // Screen-right (`az < 0`): warm orange lower cheek & temple hood beneath the dark right ear
                if let Some((p, d)) = head_pt_vis(-0.96, 0.12, -0.25) {
                    let sq = (0.50 + 0.50 * d.max(0.0)).clamp(0.50, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 7.6 * s * sq, 6.8 * s, -0.18, orange, head_mask);
                }
                // Back-of-head orange hood continuation so rear view looks cohesive!
                if let Some((p, d)) = head_pt_vis(2.65, 0.35, 0.02) {
                    let sq = (0.50 + 0.50 * d.max(0.0)).clamp(0.50, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 8.8 * s * sq, 7.8 * s, 0.0, orange, head_mask);
                }
            }
            if let Some(charcoal) = pal.patch {
                // Screen-right (`az < 0`, `ear_l_p`): signature charcoal-black ear & upper crown patch!
                stroke_line_masked(pixmap, ear_l_p[0].x, ear_l_p[0].y, ear_l_p[3].x, ear_l_p[3].y, 7.4 * s, charcoal, head_mask);
                if let Some((p, d)) = head_pt_vis(-0.82, 0.68, -0.28) {
                    let sq = (0.50 + 0.50 * d.max(0.0)).clamp(0.50, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 6.8 * s * sq, 5.8 * s, -0.25, charcoal, head_mask);
                }
                if let Some((p, d)) = head_pt_vis(-2.35, 0.55, 0.02) {
                    let sq = (0.50 + 0.50 * d.max(0.0)).clamp(0.50, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 7.2 * s * sq, 6.0 * s, 0.15, charcoal, head_mask);
                }
            }
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            let Some(st) = pal.stripe else { return };
            let Some(bib) = pal.patch else { return };
            let is_red = coat == Coat::MaineCoonRed;
            let deep_tip = st;
            let inner_ear_col = Color::from_rgba(
                (pal.fur.red() * 0.45 + 0.55 * if is_red { 0.96 } else { 0.86 }).clamp(0.0, 1.0),
                (pal.fur.green() * 0.45 + 0.55 * if is_red { 0.68 } else { 0.64 }).clamp(0.0, 1.0),
                (pal.fur.blue() * 0.45 + 0.55 * if is_red { 0.56 } else { 0.68 }).clamp(0.0, 1.0),
                1.0,
            )
            .unwrap_or(bib);

            let head_fwd = Vec3::new(1.0, 0.0, 0.0)
                .rotate_z(pose.head_pitch)
                .rotate_x(pose.head_roll)
                .rotate_y(pose.head_yaw);
            let show_inner_ear = head_fwd.dot(vdir) > 0.08;

            for ear in [ear_l_p, ear_r_p] {
                if show_inner_ear {
                    stroke_line_masked(pixmap, ear[1].x, ear[1].y, ear[2].x, ear[2].y, 2.5 * s, inner_ear_col, head_mask);
                }
                stroke_line_masked(pixmap, ear[2].x, ear[2].y, ear[3].x, ear[3].y, 4.0 * s, deep_tip, head_mask);
            }

            if let Some((muzzle, _)) = head_pt_vis(0.0, -0.34, 0.08) {
                fill_ellipse_rot(pixmap, muzzle.x, muzzle.y + 0.4 * s, 5.4 * s, 3.6 * s, 0.0, bib, head_mask);
            }
            for az in [-0.24_f32, 0.0, 0.24] {
                if let (Some((a, _)), Some((b, _))) =
                    (head_pt_vis(az, 0.85, 0.05), head_pt_vis(az * 0.82, 0.40, 0.05))
                {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.8 * s, st, head_mask);
                }
            }
            for side in [-1.0_f32, 1.0] {
                for row in [-0.14_f32, -0.28] {
                    if let (Some((a, _)), Some((b, _))) = (
                        head_pt_vis(side * 0.62, row, 0.05),
                        head_pt_vis(side * 0.96, row + 0.04, 0.05),
                    ) {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.65 * s, st, head_mask);
                    }
                }
            }
        }
        Coat::Black => {}
    }
}

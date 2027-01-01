use tiny_skia::{Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::math::{lerp, project, Vec2, Vec3};
use crate::render::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};

use super::{rgba_clamped, view_dir, SharkPalette};
use crate::species::shark::{SharkEyeMode, SharkRigPose, SharkVariant};

/// Draws subtle curved gill slits on visible cheeks, cute expressive sticker eyes (strictly hidden on back views
/// and clipped to `body_mask`), and the wide playful open-mouth bite with pink interior & tidy white teeth!
pub(super) fn draw_shark_face_and_gills(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    // If deeply submerged in dorsal-fin circling idle, head is underwater — do not draw face!
    if pose.submerge > 0.55 {
        return;
    }

    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot_body = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let rot_head = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);

    // 1. 5 Gill Slits rendered via TRUE Per-Pixel SDF Groove Ambient Occlusion (AO) + Normal-Bumped Lighting!
    // Directly perturbs cheek surface normals & modulates underlying pixel luminance inside `body_mask` (no flat strokes!).
    // Skipped for Orca (marine mammal without gills).
    let up_w = rot_body(Vec3::new(0.0, 1.0, 0.0));
    let fwd_w = rot_body(Vec3::new(1.0, 0.0, 0.0));
    if pose.variant != SharkVariant::Orca {
        let light_2d = Vec2::new(-0.55, -0.83).normalized(); // top-left studio key light in screen space
        for side in [-1.0_f32, 1.0_f32] {
            let cheek_n = rot_body(Vec3::new(0.14, 0.08, side)).normalized();
            let facing = cheek_n.dot(vdir);
            if facing <= 0.24 {
                continue;
            }
            let anchor = if pose.variant == SharkVariant::Classic {
                pose.spine[1].lerp(pose.spine[2], 0.72)
            } else {
                pose.spine[1].lerp(pose.spine[2], 0.56)
            };
            let r_cheek = lerp(
                pose.spine_radii[1],
                pose.spine_radii[2],
                if pose.variant == SharkVariant::Classic { 0.72 } else { 0.56 },
            ) * 0.88;
            let fs = facing.clamp(0.55, 1.0);
            let is_classic = pose.variant == SharkVariant::Classic;
            let gill_spacing = if is_classic { 1.85 } else { 2.05 };
            let gill_h_scale = if is_classic { 1.28 } else { 1.0 };

            // Sample each of the 5 curved gill slits into 4 screen-space polyline segments
            let mut gill_segs: Vec<((f32, f32), (f32, f32))> = Vec::with_capacity(20);
            let mut g_min_x = f32::INFINITY;
            let mut g_max_x = f32::NEG_INFINITY;
            let mut g_min_y = f32::INFINITY;
            let mut g_max_y = f32::NEG_INFINITY;
            for g in 0..5 {
                let offset_x = (2.0 - g as f32) * gill_spacing;
                let h_mul = (1.08 - (g as f32 - 1.5).abs() * 0.09) * gill_h_scale;
                let center = anchor
                    .add(fwd_w.scale(offset_x))
                    .add(cheek_n.scale(r_cheek))
                    .add(up_w.scale(if is_classic { 0.15 } else { 0.30 }));
                let p0 = proj(center.add(up_w.scale(2.85 * h_mul)));
                let pc = proj(center.add(fwd_w.scale(-1.10)));
                let p1 = proj(center.add(up_w.scale(-2.60 * h_mul)));
                let quad = |t: f32| -> (f32, f32) {
                    let mt = 1.0 - t;
                    (
                        mt * mt * p0.x + 2.0 * mt * t * pc.x + t * t * p1.x,
                        mt * mt * p0.y + 2.0 * mt * t * pc.y + t * t * p1.y,
                    )
                };
                for k in 0..4 {
                    let a = quad(k as f32 / 4.0);
                    let b = quad((k + 1) as f32 / 4.0);
                    g_min_x = g_min_x.min(a.0).min(b.0);
                    g_max_x = g_max_x.max(a.0).max(b.0);
                    g_min_y = g_min_y.min(a.1).min(b.1);
                    g_max_y = g_max_y.max(a.1).max(b.1);
                    gill_segs.push((a, b));
                }
            }

            let influence_r = 2.6 * s;
            let pw = pixmap.width() as usize;
            let ph = pixmap.height() as usize;
            let x0 = ((g_min_x - influence_r).floor() as isize).clamp(0, pw as isize) as usize;
            let y0 = ((g_min_y - influence_r).floor() as isize).clamp(0, ph as isize) as usize;
            let x1 = ((g_max_x + influence_r).ceil() as isize).clamp(0, pw as isize) as usize;
            let y1 = ((g_max_y + influence_r).ceil() as isize).clamp(0, ph as isize) as usize;

            // Screen-space gill-flap normal direction (pointing rearward toward the raised trailing lip)
            let fwd_2d_raw = Vec2::new(
                proj(anchor.add(fwd_w.scale(4.0))).x - proj(anchor).x,
                proj(anchor.add(fwd_w.scale(4.0))).y - proj(anchor).y,
            );
            let rear_2d = fwd_2d_raw.scale(-1.0).normalized();
            let sigma = (if is_classic { 0.54 } else { 0.72 } * s).max(0.52);
            let ao_strength = if is_classic { 0.28 } else { 0.58 };
            let bump_strength = if is_classic { 0.22 } else { 0.38 };
            let rim_strength = if is_classic { 14.0 } else { 26.0 };
            let inv_2s2 = 0.5 / (sigma * sigma);

            let mask_data = body_mask.map(|m| m.data());
            let pixels = pixmap.data_mut();
            for py in y0..y1 {
                let fy = py as f32 + 0.5;
                let row = py * pw;
                for px in x0..x1 {
                    let idx = row + px;
                    if let Some(md) = mask_data {
                        if md[idx] < 16 {
                            continue;
                        }
                    }
                    let p4 = idx * 4;
                    let alpha = pixels[p4 + 3];
                    if alpha < 32 {
                        continue;
                    }
                    let fx = px as f32 + 0.5;
                    // Closest point & signed gradient vector across all 5 gill SDF splines
                    let mut best_d2 = f32::INFINITY;
                    let mut best_dx = 0.0_f32;
                    let mut best_dy = 0.0_f32;
                    for &((ax, ay), (bx, by)) in &gill_segs {
                        let ex = bx - ax;
                        let ey = by - ay;
                        let el2 = ex * ex + ey * ey;
                        let t = if el2 > 1e-6 {
                            (((fx - ax) * ex + (fy - ay) * ey) / el2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let dx = fx - (ax + ex * t);
                        let dy = fy - (ay + ey * t);
                        let d2 = dx * dx + dy * dy;
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_dx = dx;
                            best_dy = dy;
                        }
                    }
                    if best_d2 > influence_r * influence_r {
                        continue;
                    }
                    let d = best_d2.sqrt();
                    // Smooth SDF groove depth & analytical normal-bump derivative:
                    // `groove(d) = -exp(-d^2 / (2 * sigma^2))`, `d(groove)/dd = (d / sigma^2) * exp(...)`
                    let exp_g = (-best_d2 * inv_2s2).exp();
                    let ao = 1.0 - ao_strength * fs * exp_g;
                    // Analytical 2D normal perturbation perpendicular to the gill slit
                    let inv_d = if d > 1e-4 { 1.0 / d } else { 0.0 };
                    let nx = best_dx * inv_d;
                    let ny = best_dy * inv_d;
                    let slope = (d / (sigma * sigma)) * exp_g * sigma * 1.45;
                    // Asymmetric gill flap: trailing edge catches rim light, leading edge deepens into AO recess
                    let side_sign = (nx * rear_2d.x + ny * rear_2d.y).clamp(-1.0, 1.0);
                    let light_bump = (nx * light_2d.x + ny * light_2d.y) * 0.5 + side_sign * 0.5;
                    let shade_mul = (ao + light_bump * slope * bump_strength * fs).clamp(0.32, 1.24);
                    let rim_add = (side_sign.max(0.0) * slope * rim_strength * fs).min(28.0);

                    let a_f = alpha as f32 / 255.0;
                    for c in 0..3 {
                        let unpremul = (pixels[p4 + c] as f32 / a_f).clamp(0.0, 255.0);
                        let lit = (unpremul * shade_mul + rim_add).clamp(0.0, 255.0);
                        pixels[p4 + c] = (lit * a_f).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }

    // 2. Cute expressive NyanTouch sticker eyes (variant-specific anatomical placement!)
    // Strict head-forward + surface-normal facing checks guarantee eyes NEVER show on back/3/4-back views!
    let head_center = pose.spine[1];
    let snout_fwd = rot_head(Vec3::new(1.0, 0.0, 0.0));
    let head_fwd_facing = snout_fwd.dot(vdir);

    if head_fwd_facing > -0.22 {
        for side in [-1.0_f32, 1.0_f32] {
            let (eye_world, world_n, base_rx, base_ry) = match (pose.variant, pose.hammer) {
                (SharkVariant::Hammerhead, Some((h_pts, h_r))) => {
                    // Perched cleanly on the olive-slate outer left & right tips of the T-shaped hammer!
                    let tip_idx = if side < 0.0 { 0 } else { 4 };
                    let local_n = Vec3::new(0.58, 0.42, side * 0.70).normalized();
                    let wn = rot_head(local_n).normalized();
                    let ew = h_pts[tip_idx].add(wn.scale(h_r[tip_idx] * 0.22));
                    (ew, wn, 2.55, 2.95)
                }
                (SharkVariant::WhaleShark, _) => {
                    // Wide-set on the outer corners of the broad squared-off Whale Shark head (Image #9!)
                    let eye_anchor = pose.spine[1].lerp(pose.spine[0], 0.62);
                    let local_n = Vec3::new(0.32, 0.24, side * 0.92).normalized();
                    let wn = rot_head(local_n).normalized();
                    let ew = eye_anchor.add(rot_head(Vec3::new(1.2, 1.8, side * 10.6)));
                    (ew, wn, 2.75, 3.05)
                }
                (SharkVariant::Orca, _) => {
                    // Tucked neatly below the bold rounded black melon dome, cleanly in front of the white eye patch!
                    let eye_anchor = pose.spine[1].lerp(pose.spine[0], 0.34);
                    let r_anchor = lerp(pose.spine_radii[1], pose.spine_radii[0], 0.34);
                    let local_n = Vec3::new(0.32, 0.14, side * 0.94).normalized();
                    let wn = rot_head(local_n).normalized();
                    let ew = eye_anchor.add(wn.scale(r_anchor * 0.86));
                    (ew, wn, 2.80, 3.15)
                }
                _ => {
                    // Classic Blue Shark (Ref #3): sleek eye perched neatly on the upper conical head,
                    // clearly behind the pointed snout tip and above the recessed jaw line!
                    let eye_anchor = pose.spine[1].lerp(pose.spine[0], 0.16);
                    let r_anchor = lerp(pose.spine_radii[1], pose.spine_radii[0], 0.16);
                    let eye_el = 0.34_f32;
                    let eye_az = 1.04_f32;
                    let local_n = Vec3::new(
                        eye_el.cos() * eye_az.cos(),
                        eye_el.sin(),
                        side * eye_el.cos() * eye_az.sin(),
                    );
                    let wn = rot_head(local_n).normalized();
                    let ew = eye_anchor.add(wn.scale(r_anchor * 0.86));
                    (ew, wn, 2.25, 2.48)
                }
            };

            let facing = world_n.dot(vdir);
            let min_facing = if pose.variant == SharkVariant::Hammerhead { 0.16 } else { 0.22 };
            if facing <= min_facing {
                continue;
            }

            let ep = proj(eye_world);
            let foreshorten = facing.clamp(0.48, 1.0);
            let rx = base_rx * s * foreshorten;
            let ry = base_ry * s;

            // Screen-space tilt tracks shark's up vector so eyes roll naturally during barrel rolls
            let up_pt = proj(eye_world.add(rot_head(Vec3::new(0.0, 4.0, 0.0))));
            let screen_up_x = up_pt.x - ep.x;
            let screen_up_y = up_pt.y - ep.y;
            let eye_tilt = screen_up_x.atan2(-screen_up_y);

            match pose.eye_mode {
                SharkEyeMode::Open => {
                    // On glossy jet-black Orca, give a subtle slate-silver outer rim so the eye reads crisply!
                    if pose.variant == SharkVariant::Orca {
                        fill_ellipse_rot(
                            pixmap,
                            ep.x,
                            ep.y,
                            rx + 0.55 * s,
                            ry + 0.55 * s,
                            eye_tilt,
                            Color::from_rgba8(72, 84, 102, 210),
                            body_mask,
                        );
                    }
                    fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_dark, body_mask);
                    let (st, ct) = eye_tilt.sin_cos();
                    let lx = -rx * 0.26 + pose.eye_look.x * 0.30 * s * foreshorten;
                    let ly = -ry * 0.28 + pose.eye_look.y * 0.20 * s;
                    let hx = ep.x + lx * ct - ly * st;
                    let hy = ep.y + lx * st + ly * ct;
                    let hi_scale = if pose.variant == SharkVariant::Orca { 1.28 } else { 1.16 };
                    fill_ellipse_rot(
                        pixmap,
                        hx,
                        hy,
                        (hi_scale * s * foreshorten.sqrt()).max(0.75 * s),
                        hi_scale * s,
                        eye_tilt,
                        Color::from_rgba8(255, 255, 255, 250),
                        body_mask,
                    );
                    let sx = ep.x + (rx * 0.24) * ct - (ry * 0.28) * st;
                    let sy = ep.y + (rx * 0.24) * st + (ry * 0.28) * ct;
                    fill_ellipse_rot(
                        pixmap,
                        sx,
                        sy,
                        0.58 * s,
                        0.58 * s,
                        eye_tilt,
                        Color::from_rgba8(255, 255, 255, 215),
                        body_mask,
                    );
                }
                SharkEyeMode::Blink | SharkEyeMode::Sleep => {
                    let (st, ct) = eye_tilt.sin_cos();
                    let rot2 = |x: f32, y: f32| (ep.x + x * ct - y * st, ep.y + x * st + y * ct);
                    stroke_quad_masked(
                        pixmap,
                        rot2(-rx * 0.95, -0.2 * s),
                        rot2(0.0, 1.9 * s),
                        rot2(rx * 0.95, -0.2 * s),
                        1.75 * s,
                        pal.eye_stroke,
                        body_mask,
                    );
                }
                SharkEyeMode::Happy => {
                    let (st, ct) = eye_tilt.sin_cos();
                    let rot2 = |x: f32, y: f32| (ep.x + x * ct - y * st, ep.y + x * st + y * ct);
                    stroke_quad_masked(
                        pixmap,
                        rot2(-rx * 1.05, 1.1 * s),
                        rot2(0.0, -3.1 * s),
                        rot2(rx * 1.05, 1.1 * s),
                        2.05 * s,
                        pal.eye_stroke,
                        body_mask,
                    );
                }
                SharkEyeMode::Dizzy => {
                    let a = pose.fx_phase * 8.5;
                    let r = 2.8 * s * foreshorten.max(0.55);
                    let (sa, ca) = a.sin_cos();
                    stroke_line_masked(
                        pixmap,
                        ep.x - ca * r,
                        ep.y - sa * r,
                        ep.x + ca * r,
                        ep.y + sa * r,
                        1.65 * s,
                        pal.eye_stroke,
                        body_mask,
                    );
                    stroke_line_masked(
                        pixmap,
                        ep.x + sa * r,
                        ep.y - ca * r,
                        ep.x - sa * r,
                        ep.y + ca * r,
                        1.65 * s,
                        pal.eye_stroke,
                        body_mask,
                    );
                }
            }

            // Cute soft cheek blush just below eye when happy / biting / barrel-rolling
            if pose.blush > 0.08 && facing > 0.30 {
                let blush_world = eye_world.add(rot_head(Vec3::new(-0.3, -2.5, 0.0)));
                let bp = proj(blush_world);
                let col = rgba_clamped(
                    pal.blush.red(),
                    pal.blush.green(),
                    pal.blush.blue(),
                    pal.blush.alpha() * pose.blush,
                );
                fill_ellipse_rot(
                    pixmap,
                    bp.x,
                    bp.y,
                    2.5 * s * foreshorten,
                    1.35 * s,
                    eye_tilt,
                    col,
                    body_mask,
                );
            }
        }
    }

    // 3. Mouth: anchored cleanly in 3D on the ventral recess of the snout (`spine[0]`..`spine[1]`),
    // forward of the gills and cleanly tucked beneath the overhanging pointed nose!
    // Strictly 3D occluded: hidden on back views AND hidden beneath the overhanging snout when viewed
    // upright from above (`ventral_vis <= 0.04` in front-above view), while revealed cleanly on side
    // profiles, pitched-up Bites, and belly-up BarrelRolls!
    let mouth_facing = head_fwd_facing;
    let mouth_ventral_n = rot_head(Vec3::new(0.32, -0.95, 0.0)).normalized();
    let ventral_vis = mouth_ventral_n.dot(vdir);

    if mouth_facing > -0.20 {
        // Head-relative screen-down direction so smile bows & teeth stay accurate even during 180° barrel rolls!
        let hc_p = proj(head_center);
        let hd_p = proj(head_center.add(rot_head(Vec3::new(0.0, -4.0, 0.0))));
        let ddx = hd_p.x - hc_p.x;
        let ddy = hd_p.y - hc_p.y;
        let dlen = ddx.hypot(ddy).max(1e-4);
        let down_2d = (ddx / dlen, ddy / dlen);

        let open = pose.mouth_open;
        if open <= 0.08 {
            // Variant-tuned wide 3D ventral shark mouth anchors (sweeping across lower head width like real sharks!)
            let (m_tip_3d, m_l_3d, m_r_3d) = match pose.variant {
                SharkVariant::WhaleShark => (
                    // Iconic cavernous wide terminal front-facing Whale Shark mouth!
                    pose.spine[0].add(rot_head(Vec3::new(3.3, -2.1, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(-0.8, -2.4, -10.4))),
                    pose.spine[0].add(rot_head(Vec3::new(-0.8, -2.4, 10.4))),
                ),
                SharkVariant::Hammerhead => (
                    // Broad sweeping ventral crescent mouth beneath the hammer head
                    head_center.add(rot_head(Vec3::new(7.2, -2.5, 0.0))),
                    head_center.add(rot_head(Vec3::new(0.6, -3.3, -6.8))),
                    head_center.add(rot_head(Vec3::new(0.6, -3.3, 6.8))),
                ),
                SharkVariant::Classic => (
                    // Wide sweeping predatory shark jaw line reaching back beneath the eye & cheek!
                    head_center.add(rot_head(Vec3::new(7.4, -3.2, 0.0))),
                    head_center.add(rot_head(Vec3::new(-3.4, -4.9, -8.4))),
                    head_center.add(rot_head(Vec3::new(-3.4, -4.9, 8.4))),
                ),
                SharkVariant::Orca => (
                    // Broad sweeping killer-whale grin curving back beneath the rounded melon dome!
                    head_center.add(rot_head(Vec3::new(7.8, -2.0, 0.0))),
                    head_center.add(rot_head(Vec3::new(-0.8, -3.2, -7.0))),
                    head_center.add(rot_head(Vec3::new(-0.8, -3.2, 7.0))),
                ),
            };

            let m_mid = proj(m_tip_3d);
            let m_l = proj(m_l_3d);
            let m_r = proj(m_r_3d);

            if mouth_facing > 0.34 && ventral_vis > 0.04 {
                // Underside is exposed to camera (pitched upward or belly-up roll): draw full cute grin!
                let bow = 1.25 * s;
                stroke_quad_masked(
                    pixmap,
                    (m_l.x, m_l.y),
                    (m_mid.x + down_2d.0 * bow, m_mid.y + down_2d.1 * bow),
                    (m_r.x, m_r.y),
                    1.25 * s,
                    pal.ink,
                    body_mask,
                );
            } else if mouth_facing <= 0.54 {
                // Side / mild 3/4 profile: clean tucked jaw seam along the visible lower cheek,
                // fading smoothly out as the shark turns straight toward front-above (`0.40..0.54`)!
                let side_fade = if ventral_vis > 0.04 {
                    1.0
                } else {
                    1.0 - ((mouth_facing - 0.40) / 0.14).clamp(0.0, 1.0)
                };
                if side_fade > 0.05 {
                    let near_corner = if m_r.depth >= m_l.depth { m_r } else { m_l };
                    let bow = if pose.variant == SharkVariant::Classic { -0.55 * s } else { 1.05 * s };
                    if pose.variant == SharkVariant::Classic {
                        let groove_col = rgba_clamped(32.0 / 255.0, 52.0 / 255.0, 74.0 / 255.0, (88.0 / 255.0) * side_fade);
                        stroke_quad_masked(
                            pixmap,
                            (near_corner.x, near_corner.y + 0.35 * s),
                            (
                                (near_corner.x + m_mid.x) * 0.5 + down_2d.0 * (bow + 0.45 * s),
                                (near_corner.y + m_mid.y) * 0.5 + down_2d.1 * (bow + 0.45 * s),
                            ),
                            (m_mid.x, m_mid.y + 0.35 * s),
                            2.35 * s,
                            groove_col,
                            body_mask,
                        );
                    }
                    let ink_faded = rgba_clamped(
                        pal.ink.red(),
                        pal.ink.green(),
                        pal.ink.blue(),
                        pal.ink.alpha() * side_fade,
                    );
                    stroke_quad_masked(
                        pixmap,
                        (near_corner.x, near_corner.y),
                        (
                            (near_corner.x + m_mid.x) * 0.5 + down_2d.0 * bow,
                            (near_corner.y + m_mid.y) * 0.5 + down_2d.1 * bow,
                        ),
                        (m_mid.x, m_mid.y),
                        1.25 * s,
                        ink_faded,
                        body_mask,
                    );
                }
            }
        } else if ventral_vis > -0.18 || open > 0.20 {
            // WIDE REAL-SHARK OPEN-MOUTH BITE CHOMP (broad sweeping lateral gape & deep horseshoe arch!)
            let is_jaws_maw = pose.bite_style.is_some();
            let maw_boost = if is_jaws_maw { 1.38 } else { 1.0 };
            let (u_front_3d, l_front_3d, m_left_3d, m_right_3d) = match pose.variant {
                SharkVariant::WhaleShark => (
                    pose.spine[0].add(rot_head(Vec3::new(3.6, -0.3 + open * 2.1 * maw_boost, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(1.0, -4.0 - open * 6.4 * maw_boost, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(-2.2, -2.5, -11.6))),
                    pose.spine[0].add(rot_head(Vec3::new(-2.2, -2.5, 11.6))),
                ),
                SharkVariant::Hammerhead => (
                    head_center.add(rot_head(Vec3::new(7.8, -0.8 + open * 2.0 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(3.8, -4.6 - open * 6.5 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(-1.0, -3.4, -8.6))),
                    head_center.add(rot_head(Vec3::new(-1.0, -3.4, 8.6))),
                ),
                SharkVariant::Classic => (
                    head_center.add(rot_head(Vec3::new(8.0, -1.7 + open * 1.8 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(2.2, -5.6 - open * 7.1 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(-4.4, -4.6, -9.8))),
                    head_center.add(rot_head(Vec3::new(-4.4, -4.6, 9.8))),
                ),
                SharkVariant::Orca => (
                    head_center.add(rot_head(Vec3::new(8.4, -1.7 + open * 1.5 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(3.8, -5.0 - open * 6.2 * maw_boost, 0.0))),
                    head_center.add(rot_head(Vec3::new(-1.4, -3.8, -8.4))),
                    head_center.add(rot_head(Vec3::new(-1.4, -3.8, 8.4))),
                ),
            };

            let uf = proj(u_front_3d);
            let lf = proj(l_front_3d);
            let ml = proj(m_left_3d);
            let mr = proj(m_right_3d);

            let is_frontish = mouth_facing > 0.24 || is_jaws_maw && pose.pitch > 0.55;
            let (p_left, p_right) = if is_frontish {
                (ml, mr)
            } else {
                let hinge = if mr.depth >= ml.depth { mr } else { ml };
                (hinge, uf)
            };

            // Broad real-shark cubic horseshoe arch for front views (avoids pinched lemon corners!)
            let span_x = p_right.x - p_left.x;
            let span_y = p_right.y - p_left.y;
            let u_c1 = (
                p_left.x + span_x * 0.22 + (uf.x - (p_left.x + p_right.x) * 0.5) * 0.65 - down_2d.0 * (1.8 * s),
                p_left.y + span_y * 0.22 + (uf.y - (p_left.y + p_right.y) * 0.5) * 0.85 - down_2d.1 * (1.8 * s),
            );
            let u_c2 = (
                p_left.x + span_x * 0.78 + (uf.x - (p_left.x + p_right.x) * 0.5) * 0.65 - down_2d.0 * (1.8 * s),
                p_left.y + span_y * 0.78 + (uf.y - (p_left.y + p_right.y) * 0.5) * 0.85 - down_2d.1 * (1.8 * s),
            );
            let l_c1 = (
                p_left.x + span_x * 0.76 + (lf.x - (p_left.x + p_right.x) * 0.5) * 0.65 + down_2d.0 * (2.2 * s),
                p_left.y + span_y * 0.76 + (lf.y - (p_left.y + p_right.y) * 0.5) * 0.90 + down_2d.1 * (2.2 * s),
            );
            let l_c2 = (
                p_left.x + span_x * 0.24 + (lf.x - (p_left.x + p_right.x) * 0.5) * 0.65 + down_2d.0 * (2.2 * s),
                p_left.y + span_y * 0.24 + (lf.y - (p_left.y + p_right.y) * 0.5) * 0.90 + down_2d.1 * (2.2 * s),
            );
            let mid_u_side = (
                (p_left.x + uf.x) * 0.5 - down_2d.0 * 1.65 * s,
                (p_left.y + uf.y) * 0.5 - down_2d.1 * 1.65 * s,
            );
            let mid_l_side = (
                (p_left.x + lf.x) * 0.5 + down_2d.0 * 1.65 * s,
                (p_left.y + lf.y) * 0.5 + down_2d.1 * 1.65 * s,
            );

            let mut mpb = PathBuilder::new();
            if is_frontish {
                mpb.move_to(p_left.x, p_left.y);
                mpb.cubic_to(u_c1.0, u_c1.1, u_c2.0, u_c2.1, p_right.x, p_right.y);
                mpb.cubic_to(l_c1.0, l_c1.1, l_c2.0, l_c2.1, p_left.x, p_left.y);
            } else {
                // Wide side-profile shark chomp wedge sweeping cleanly back beneath the eye & overhanging snout
                mpb.move_to(p_left.x, p_left.y);
                mpb.quad_to(mid_u_side.0, mid_u_side.1, uf.x, uf.y);
                mpb.quad_to(
                    (uf.x + lf.x) * 0.5 + (uf.x - p_left.x) * 0.14,
                    (uf.y + lf.y) * 0.5,
                    lf.x,
                    lf.y,
                );
                mpb.quad_to(mid_l_side.0, mid_l_side.1, p_left.x, p_left.y);
            }
            mpb.close();

            if let Some(mouth_path) = mpb.finish() {
                // Deep abyssal crimson-to-black-purple mouth interior during *Jaws* gaping maw!
                let mut mp = Paint::default();
                mp.set_color(if is_jaws_maw {
                    Color::from_rgba8(64, 18, 32, 255)
                } else {
                    pal.mouth_dark
                });
                mp.anti_alias = true;
                pixmap.fill_path(&mouth_path, &mp, FillRule::Winding, Transform::identity(), body_mask);

                // Subtle fleshy pink gum rim around the gaping *Jaws* arch!
                if is_jaws_maw && open > 0.25 {
                    let mut gum_p = Paint::default();
                    gum_p.set_color(Color::from_rgba8(224, 126, 140, 215));
                    gum_p.anti_alias = true;
                    let gum_st = Stroke {
                        width: 1.65 * s,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&mouth_path, &gum_p, &gum_st, Transform::identity(), body_mask);
                }

                // Intersect mouth_mask with body_mask so tongue & tidy teeth stay 100% inside the mouth
                if let Some(mut mouth_mask) = Mask::new(pixmap.width(), pixmap.height()) {
                    mouth_mask.fill_path(&mouth_path, FillRule::Winding, true, Transform::identity());
                    if let Some(bm) = body_mask {
                        for (m, &b) in mouth_mask.data_mut().iter_mut().zip(bm.data().iter()) {
                            *m = ((*m as u16 * b as u16) / 255) as u8;
                        }
                    }

                    // Cute pink tongue nestled at the lower jaw
                    let tongue_cx = if is_frontish {
                        lf.x
                    } else {
                        lerp(p_left.x, lf.x, 0.52)
                    };
                    let tongue_cy = if is_frontish {
                        lerp(uf.y, lf.y, 0.72)
                    } else {
                        lerp(p_left.y, lf.y, 0.65)
                    };
                    let tongue_rx = if is_frontish {
                        (p_right.x - p_left.x).abs().max(6.0 * s) * 0.36
                    } else {
                        (uf.x - p_left.x).abs().max(5.0 * s) * 0.40
                    };
                    let tongue_ry = (lf.y - uf.y).abs().max(3.5 * s) * 0.36;
                    fill_ellipse_rot(
                        pixmap,
                        tongue_cx,
                        tongue_cy,
                        tongue_rx,
                        tongue_ry,
                        0.0,
                        pal.tongue,
                        Some(&mouth_mask),
                    );

                    // Tidy white triangular shark teeth along upper & lower jaw (oriented along down_2d!)
                    let mut tooth_paint = Paint::default();
                    tooth_paint.set_color(pal.teeth);
                    tooth_paint.anti_alias = true;

                    let eval_quad = |a: (f32, f32), c: (f32, f32), b: (f32, f32), t: f32| -> (f32, f32) {
                        let it = 1.0 - t;
                        (
                            it * it * a.0 + 2.0 * it * t * c.0 + t * t * b.0,
                            it * it * a.1 + 2.0 * it * t * c.1 + t * t * b.1,
                        )
                    };
                    let eval_cubic = |a: (f32, f32), c1: (f32, f32), c2: (f32, f32), b: (f32, f32), t: f32| -> (f32, f32) {
                        let it = 1.0 - t;
                        let it2 = it * it;
                        let t2 = t * t;
                        (
                            it2 * it * a.0 + 3.0 * it2 * t * c1.0 + 3.0 * it * t2 * c2.0 + t2 * t * b.0,
                            it2 * it * a.1 + 3.0 * it2 * t * c1.1 + 3.0 * it * t2 * c2.1 + t2 * t * b.1,
                        )
                    };

                    // Perpendicular tangent to down_2d for tooth base width
                    let side_2d = (-down_2d.1, down_2d.0);
                    let tooth_scale = if pose.variant == SharkVariant::WhaleShark { 0.68 } else { 1.0 };
                    let tooth_h = (2.65 * s * open * tooth_scale).clamp(1.1 * s, 3.1 * s);
                    let tooth_hw = 1.32 * s * tooth_scale;

                    let emit_tooth = |pm: &mut Pixmap, base: (f32, f32), dir_sign: f32, h_mul: f32, w_mul: f32| {
                        let hw = tooth_hw * w_mul;
                        let h = tooth_h * h_mul * dir_sign;
                        let inset = -0.65 * s * dir_sign;
                        let bx = base.0 + down_2d.0 * inset;
                        let by = base.1 + down_2d.1 * inset;
                        let mut tpb = PathBuilder::new();
                        tpb.move_to(bx - side_2d.0 * hw, by - side_2d.1 * hw);
                        tpb.line_to(bx + side_2d.0 * hw, by + side_2d.1 * hw);
                        tpb.line_to(base.0 + down_2d.0 * h, base.1 + down_2d.1 * h);
                        tpb.close();
                        if let Some(tp) = tpb.finish() {
                            pm.fill_path(&tp, &tooth_paint, FillRule::Winding, Transform::identity(), Some(&mouth_mask));
                        }
                    };

                    if pose.variant == SharkVariant::WhaleShark && is_jaws_maw {
                        // Whale Shark: adorable toothless giant filter-feeding cavernous mouth!
                    } else if is_frontish {
                        let n_upper = if is_jaws_maw { 9 } else { 5 };
                        let n_lower = if is_jaws_maw { 7 } else { 4 };
                        for idx in 0..n_upper {
                            let frac = if n_upper > 1 { idx as f32 / (n_upper - 1) as f32 } else { 0.5 };
                            let t = lerp(0.11, 0.89, frac);
                            let base = eval_cubic((p_left.x, p_left.y), u_c1, u_c2, (p_right.x, p_right.y), t);
                            let center_boost = 1.0 + 0.25 * (1.0 - (frac * 2.0 - 1.0).abs());
                            emit_tooth(pixmap, base, 1.0, center_boost * if is_jaws_maw { 1.15 } else { 1.0 }, if is_jaws_maw { 0.84 } else { 0.96 });
                        }
                        for idx in 0..n_lower {
                            let frac = if n_lower > 1 { idx as f32 / (n_lower - 1) as f32 } else { 0.5 };
                            let t = lerp(0.15, 0.85, frac);
                            let base = eval_cubic((p_right.x, p_right.y), l_c1, l_c2, (p_left.x, p_left.y), t);
                            emit_tooth(pixmap, base, -1.0, if is_jaws_maw { 0.92 } else { 0.82 }, if is_jaws_maw { 0.78 } else { 0.88 });
                        }
                    } else {
                        let n_upper = if is_jaws_maw { 6 } else { 4 };
                        let n_lower = if is_jaws_maw { 5 } else { 3 };
                        for idx in 0..n_upper {
                            let frac = if n_upper > 1 { idx as f32 / (n_upper - 1) as f32 } else { 0.5 };
                            let t = lerp(0.14, 0.88, frac);
                            let base = eval_quad((p_left.x, p_left.y), mid_u_side, (uf.x, uf.y), t);
                            emit_tooth(pixmap, base, 1.0, if is_jaws_maw { 1.08 } else { 0.92 }, if is_jaws_maw { 0.78 } else { 0.85 });
                        }
                        for idx in 0..n_lower {
                            let frac = if n_lower > 1 { idx as f32 / (n_lower - 1) as f32 } else { 0.5 };
                            let t = lerp(0.20, 0.86, frac);
                            let base = eval_quad((p_left.x, p_left.y), mid_l_side, (lf.x, lf.y), t);
                            emit_tooth(pixmap, base, -1.0, if is_jaws_maw { 0.88 } else { 0.78 }, if is_jaws_maw { 0.74 } else { 0.80 });
                        }
                    }
                }

                // Crisp ink lip outline around the open mouth
                let mut lip_paint = Paint::default();
                lip_paint.set_color(pal.ink);
                lip_paint.anti_alias = true;
                let lip_stroke = Stroke {
                    width: 1.25 * s,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&mouth_path, &lip_paint, &lip_stroke, Transform::identity(), body_mask);
            }
        }
    }
}

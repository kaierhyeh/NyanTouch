use std::f32::consts::PI;

use tiny_skia::{Color, FillRule, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::appearance::{EyeFill, EyeShape, EyeStyle};
use crate::species::cat::{CatRigPose, Coat, EyeMode};

use super::sdf::{fill_ellipse_rot, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked};
use super::Palette;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_subtle_rims(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    pal: &Palette,
    spine_p: &[Projected],
    head_p: Projected,
    tail_p: &[Projected],
    leg_proj: &[(Projected, Projected, Projected, f32)],
    s: f32,
    mask: Option<&Mask>,
) {
    let rim_w = 0.90 * s;

    let chest_p = spine_p[3];
    if head_p.depth > chest_p.depth + 2.5 && pose.roll_blend < 0.35 && pose.sleep_blend < 0.65 {
        let dir_x = (chest_p.x - head_p.x).signum();
        let rx = pose.head_rx * s * 0.92;
        let ry = pose.head_ry * s * 0.92;
        let a0 = if dir_x >= 0.0 { 0.05 } else { PI - 0.05 };
        let a1 = if dir_x >= 0.0 { 0.62 } else { PI - 0.62 };
        let a2 = if dir_x >= 0.0 { 1.15 } else { PI - 1.15 };
        let pt = |a: f32| (head_p.x + a.cos() * rx, head_p.y + a.sin() * ry);
        stroke_quad_masked(pixmap, pt(a0), pt(a1), pt(a2), rim_w, pal.rim, mask);
    }

    // Subtle sleeping loaf depth rim: softly outlines the tucked wrapped tail against the body
    if pose.sleep_blend > 0.35 && pose.roll_blend < 0.25 {
        let mid_depth = spine_p[2].depth;
        if tail_p[6].depth > mid_depth - 2.0 {
            let inset_y = -2.2 * s;
            stroke_quad_masked(
                pixmap,
                (tail_p[3].x, tail_p[3].y + inset_y),
                (tail_p[6].x, tail_p[6].y + inset_y),
                (tail_p[10].x, tail_p[10].y + inset_y),
                rim_w * 0.85,
                pal.rim,
                mask,
            );
        }
    }

    // Subtle rear-view foreground tail outline when viewing the cat from behind
    if pose.sleep_blend < 0.35 && pose.roll_blend < 0.25 {
        let back_depth = spine_p[1].depth;
        let tail_n = (tail_p.len() - 1) as f32;
        for i in 1..tail_p.len() - 1 {
            let p_prev = tail_p[i - 1];
            let p_curr = tail_p[i];
            let p_next = tail_p[i + 1];
            if p_curr.depth > back_depth + 1.4 {
                let near_body = ((p_curr.x - spine_p[1].x).hypot(p_curr.y - spine_p[1].y) < 26.0 * s)
                    || ((p_curr.x - spine_p[2].x).hypot(p_curr.y - spine_p[2].y) < 26.0 * s)
                    || ((p_curr.x - head_p.x).hypot(p_curr.y - head_p.y) < 24.0 * s);
                if near_body {
                    let tx = p_next.x - p_prev.x;
                    let ty = p_next.y - p_prev.y;
                    let tlen = tx.hypot(ty).max(1.0);
                    let nx = -ty / tlen;
                    let ny = tx / tlen;
                    let f = i as f32 / tail_n;
                    let tr = (4.35 - f * 2.25 + (f * PI).sin() * 0.25) * s * 0.92;
                    for side in [-1.0_f32, 1.0] {
                        let ox = nx * tr * side;
                        let oy = ny * tr * side;
                        stroke_line_masked(
                            pixmap,
                            p_prev.x + ox,
                            p_prev.y + oy,
                            p_curr.x + ox,
                            p_curr.y + oy,
                            rim_w * 0.78,
                            pal.rim,
                            mask,
                        );
                    }
                }
            }
        }
    }

    let mid_depth = spine_p[2].depth;
    for &(sh, kn, pw, r) in leg_proj {
        if pw.depth > mid_depth + 6.0 && pose.sleep_blend < 0.45 && pose.roll_blend < 0.35 {
            let side_dir = (pw.x - sh.x).signum();
            let offset_x = -side_dir * r * 0.7;
            stroke_quad_masked(
                pixmap,
                (sh.x + offset_x * 0.5, sh.y + r * 0.4),
                (kn.x + offset_x, kn.y),
                (pw.x + offset_x * 0.85, pw.y - r * 0.15),
                rim_w * 0.85,
                pal.rim,
                mask,
            );
        }
    }

    if pose.roll_blend > 0.35 {
        let p0 = spine_p[0];
        let p2 = spine_p[2];
        let p4 = spine_p[4];
        let cx = (p0.x + p2.x + p4.x + head_p.x) * 0.25;
        let cy = (p0.y + p2.y + p4.y + head_p.y) * 0.25;
        let a0 = (head_p.y - cy).atan2(head_p.x - cx) + 0.65;
        let a1 = a0 + 0.95;
        let a2 = a0 + 1.85;
        let r_arc = 7.4 * s;
        stroke_quad_masked(
            pixmap,
            (cx + a0.cos() * r_arc, cy + a0.sin() * r_arc),
            (cx + a1.cos() * r_arc * 1.08, cy + a1.sin() * r_arc * 1.08),
            (cx + a2.cos() * r_arc * 0.92, cy + a2.sin() * r_arc * 0.92),
            rim_w * 0.95,
            pal.rim,
            mask,
        );
    }
}

/// Paints subtle, crisp structural Ambient Occlusion (AO) crease darkening on Maine Coons AFTER
/// Gaussian velvet shading so the boxy muzzle, cheek ruffs, and chest mane separate clearly from the
/// cranium and barrel torso instead of blending into a smooth "lightbulb" sphere:
/// 1. Under the cheek / jawline (separating head & square muzzle from chest mane)
/// 2. Between the chest mane / bib and front torso / shoulders
/// 3. Along both sides of the nose bridge (sculpting the square muzzle out of the cranium)
#[allow(dead_code)]
pub(super) fn draw_maine_coon_structural_ao(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    if pose.roll_blend > 0.35 {
        return;
    }
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
    let proj = |p: Vec3| project(p, origin, s);
    let rot_h = |v: Vec3| v.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);

    let (ao_r, ao_g, ao_b) = if coat == Coat::MaineCoon {
        (38u8, 44u8, 56u8)
    } else {
        (68u8, 36u8, 22u8)
    };
    let ao_col = |alpha: f32| -> Color {
        Color::from_rgba8(ao_r, ao_g, ao_b, (alpha * 255.0).round().clamp(0.0, 255.0) as u8)
    };

    let head_pt = |az: f32, el: f32, rad_scale: f32| -> (Projected, f32) {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let world_dir = rot_h(local).normalized();
        let facing = world_dir.dot(view_dir);
        let world_pos = pose.head.add(Vec3::new(
            world_dir.x * pose.head_rx * rad_scale,
            world_dir.y * pose.head_ry * rad_scale,
            world_dir.z * pose.head_rx * rad_scale,
        ));
        (proj(world_pos), facing)
    };

    // 1. Clean Soft Jawline Shadow (tucks neatly beneath the broad square chin to separate muzzle from glowing chest mane)
    let jaw_samples: [(f32, f32, f32); 5] = [
        (-1.04, -0.48, 1.10),
        (-0.56, -0.68, 1.16),
        (0.00, -0.80, 1.20),
        (0.56, -0.68, 1.16),
        (1.04, -0.48, 1.10),
    ];
    let mut jaw_pts = [(0.0_f32, 0.0_f32, 0.0_f32); 5];
    for (i, &(az, el, rs)) in jaw_samples.iter().enumerate() {
        let (p, f) = head_pt(az, el, rs);
        jaw_pts[i] = (p.x, p.y, f);
    }
    for i in 0..4 {
        let a = jaw_pts[i];
        let b = jaw_pts[i + 1];
        let vis = ((a.2 + b.2) * 0.5 + 0.14).clamp(0.0, 1.0);
        if vis > 0.10 {
            let strength = vis.min(1.0) * (1.0 - pose.sleep_blend * 0.45);
            stroke_line_masked(pixmap, a.0, a.1, b.0, b.1, 4.2 * s, ao_col(0.11 * strength), body_mask);
            stroke_line_masked(pixmap, a.0, a.1, b.0, b.1, 1.45 * s, ao_col(0.20 * strength), body_mask);
        }
    }

    // 2. Ultra-subtle Nose Bridge Framing (sculpts the broad muzzle softly without cluttered small creases in the mane!)
    for side in [-1.0_f32, 1.0] {
        let (p_brow, f0) = head_pt(side * 0.24, 0.24, 0.96);
        let (p_mid, f1) = head_pt(side * 0.17, 0.02, 0.98);
        let (p_nose, f2) = head_pt(side * 0.15, -0.19, 1.02);
        let vis = ((f0 + f1 + f2) / 3.0).clamp(0.0, 1.0);
        if vis > 0.24 {
            let strength = ((vis - 0.18) / 0.82).clamp(0.0, 1.0);
            stroke_quad_masked(
                pixmap,
                (p_brow.x, p_brow.y),
                (p_mid.x, p_mid.y),
                (p_nose.x, p_nose.y),
                2.4 * s,
                ao_col(0.08 * strength),
                body_mask,
            );
            stroke_quad_masked(
                pixmap,
                (p_brow.x, p_brow.y),
                (p_mid.x, p_mid.y),
                (p_nose.x, p_nose.y),
                0.95 * s,
                ao_col(0.16 * strength),
                body_mask,
            );
        }
    }
}

pub(super) fn draw_face(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    eye_style: EyeStyle,
    pal: &Palette,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());

    let project_on_head = |az: f32, el: f32| -> Option<(Projected, f32)> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let world_dir = local
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let facing = world_dir.dot(view_dir);
        if facing < 0.06 {
            return None;
        }
        let world_pos = pose.head.add(Vec3::new(
            world_dir.x * pose.head_rx * 0.93,
            world_dir.y * pose.head_ry * 0.93,
            world_dir.z * pose.head_rx * 0.93,
        ));
        Some((project(world_pos, origin, s), facing))
    };

    let eye_el = if pose.mouth_open > 0.25 { 0.10 } else { 0.03 };
    for side in [-1.0_f32, 1.0_f32] {
        if let Some((ep, facing)) = project_on_head(side * 0.50, eye_el) {
            let foreshorten = facing.clamp(0.36, 1.0);
            let (rx, ry) = match eye_style.shape {
                EyeShape::Elliptic => (3.65 * s * foreshorten, 4.75 * s),
                EyeShape::Circle => (4.15 * s * foreshorten, 4.20 * s),
            };
            let eye_tilt = if pose.roll_blend > 0.2 {
                -pose.head_pitch * pose.head_yaw.cos() * pose.roll_blend
            } else {
                pose.head_roll * 0.4
            };

            // Independent Left/Right eye colors (heterochromia support!):
            // When facing the viewer (head_yaw = +PI/2), side > 0 projects to screen-LEFT (`eye_l`),
            // and side < 0 projects to screen-RIGHT (`eye_r`), matching the live preview avatar 1:1!
            let (eye_ring, custom_eye) = if side > 0.0 {
                (pal.eye_ring_l, pal.custom_eye_l)
            } else {
                (pal.eye_ring_r, pal.custom_eye_r)
            };
            let ring_stroke_col = custom_eye
                .unwrap_or(if pal.is_ring_eye { eye_ring } else { pal.eye_fill });
            let solid_dot_col = custom_eye.unwrap_or_else(|| {
                if pal.is_ring_eye {
                    eye_ring
                } else {
                    pal.eye_pupil
                }
            });
            let ring_w = match eye_style.shape {
                EyeShape::Elliptic => 1.75 * s,
                EyeShape::Circle => 1.88 * s,
            };

            match pose.eye_mode {
                EyeMode::Open => match eye_style.fill {
                    EyeFill::Hollow => {
                        // Iconic NyanTouch ring-eye (default for all cats including Maine Coons — zero muddy sockets!)
                        stroke_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, ring_w, ring_stroke_col);
                    }
                    EyeFill::Filled => {
                        fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, solid_dot_col, None);
                    }
                },
                EyeMode::Drowsy(closeness) => {
                    // Squish eye vertically without painting a `pal.fur` rectangle over face markings
                    // (fixes white bar slicing across Calico/Bengal cheek spots during drowsy blink!).
                    let c = closeness.clamp(0.0, 1.0);
                    let lid_col = match eye_style.fill {
                        EyeFill::Hollow => ring_stroke_col,
                        EyeFill::Filled => solid_dot_col,
                    };
                    let open_frac = (1.0 - c * 0.78).max(0.18);
                    let ry_d = ry * open_frac;
                    let cy_d = ep.y + (ry - ry_d) * 0.55;
                    if c < 0.88 {
                        match eye_style.fill {
                            EyeFill::Hollow => {
                                stroke_ellipse_rot(pixmap, ep.x, cy_d, rx, ry_d, eye_tilt, ring_w * 0.94, ring_stroke_col);
                            }
                            EyeFill::Filled => {
                                fill_ellipse_rot(pixmap, ep.x, cy_d, rx, ry_d, eye_tilt, solid_dot_col, None);
                            }
                        }
                    }
                    let lid_y = cy_d - ry_d * 0.85;
                    let half_w = rx * (1.04 - (c - 0.5).abs() * 0.16).clamp(0.84, 1.06);
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - half_w, lid_y),
                        (ep.x, lid_y + c * 1.1 * s),
                        (ep.x + half_w, lid_y),
                        1.75 * s,
                        lid_col,
                        body_mask,
                    );
                }
                EyeMode::Blink | EyeMode::Sleep => {
                    let arc_col = if pal.is_ring_eye { eye_ring } else { pal.eye_pupil };
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 0.95, ep.y - 0.3 * s),
                        (ep.x, ep.y + 1.8 * s),
                        (ep.x + rx * 0.95, ep.y - 0.3 * s),
                        1.75 * s,
                        arc_col,
                        None,
                    );
                }
                EyeMode::Happy => {
                    let arc_col = if pal.is_ring_eye { eye_ring } else { pal.eye_pupil };
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 1.05, ep.y + 1.2 * s),
                        (ep.x, ep.y - 3.6 * s),
                        (ep.x + rx * 1.05, ep.y + 1.2 * s),
                        2.15 * s,
                        arc_col,
                        None,
                    );
                }
                EyeMode::Dizzy => {
                    let a = pose.fx_phase * 9.0;
                    let r = 3.2 * s * foreshorten.max(0.55);
                    let (sa, ca) = a.sin_cos();
                    let col = if pal.is_ring_eye { eye_ring } else { pal.eye_pupil };
                    stroke_line_masked(
                        pixmap,
                        ep.x - ca * r,
                        ep.y - sa * r,
                        ep.x + ca * r,
                        ep.y + sa * r,
                        1.7 * s,
                        col,
                        None,
                    );
                    stroke_line_masked(
                        pixmap,
                        ep.x + sa * r,
                        ep.y - ca * r,
                        ep.x - sa * r,
                        ep.y + ca * r,
                        1.7 * s,
                        col,
                        None,
                    );
                }
            }
        }
    }

    // Clean dainty triangular pink/terracotta nose, confident `w` smile & fine whiskers on Maine Coons!
    if coat.is_maine_coon() && pose.mouth_open <= 0.12 {
        if let Some((np, facing)) = project_on_head(0.0, -0.22) {
            let f = facing.clamp(0.42, 1.0);
            // Defined inverted triangular pink/brick-rose nose with crisp dark feline rim
            let nw = 2.25 * s * f;
            let nh = 1.75 * s;
            let mut npb = PathBuilder::new();
            npb.move_to(np.x - nw, np.y - nh * 0.45);
            npb.quad_to(np.x, np.y - nh * 0.72, np.x + nw, np.y - nh * 0.45);
            npb.quad_to(np.x + nw * 0.45, np.y + nh * 0.55, np.x, np.y + nh * 0.78);
            npb.quad_to(np.x - nw * 0.45, np.y + nh * 0.55, np.x - nw, np.y - nh * 0.45);
            npb.close();
            if let Some(nose_path) = npb.finish() {
                let mut rim_p = Paint::default();
                rim_p.set_color(Color::from_rgba8(52, 40, 42, 225));
                rim_p.anti_alias = true;
                let rst = Stroke { width: 1.05 * s, line_join: LineJoin::Round, ..Stroke::default() };
                pixmap.stroke_path(&nose_path, &rim_p, &rst, Transform::identity(), body_mask);

                let mut fill_p = Paint::default();
                fill_p.set_color(if coat == Coat::MaineCoonRed {
                    Color::from_rgba8(218, 114, 112, 255)
                } else {
                    Color::from_rgba8(212, 128, 130, 255)
                });
                fill_p.anti_alias = true;
                pixmap.fill_path(&nose_path, &fill_p, FillRule::Winding, Transform::identity(), body_mask);
            }
            if facing > 0.42 {
                let sc = Color::from_rgba8(52, 40, 38, 225);
                stroke_line_masked(pixmap, np.x, np.y + nh * 0.70, np.x, np.y + nh * 1.15, 0.85 * s, sc, body_mask);
                stroke_quad_masked(
                    pixmap,
                    (np.x - 3.0 * s * f, np.y + 2.4 * s),
                    (np.x - 1.3 * s * f, np.y + 3.4 * s),
                    (np.x, np.y + 2.1 * s),
                    0.85 * s,
                    sc,
                    body_mask,
                );
                stroke_quad_masked(
                    pixmap,
                    (np.x, np.y + 2.1 * s),
                    (np.x + 1.3 * s * f, np.y + 3.4 * s),
                    (np.x + 3.0 * s * f, np.y + 2.4 * s),
                    0.85 * s,
                    sc,
                    body_mask,
                );
            }
            // Delicate Maine Coon whiskers fanning out cleanly from the whisker pads
            for side in [-1.0_f32, 1.0] {
                if let Some((wp, wf)) = project_on_head(side * 0.46, -0.28) {
                    let wcol = if coat == Coat::MaineCoon {
                        Color::from_rgba8(102, 110, 124, 150)
                    } else {
                        Color::from_rgba8(96, 62, 46, 160)
                    };
                    for k in 0..3 {
                        let dy = (k as f32 - 1.0) * 1.65 * s;
                        stroke_line_masked(
                            pixmap,
                            wp.x,
                            wp.y + dy * 0.28,
                            wp.x + side * 9.5 * s * wf.clamp(0.45, 1.0),
                            wp.y + dy * 1.05 - 0.35 * s,
                            0.68 * s,
                            wcol,
                            None,
                        );
                    }
                }
            }
        }
    }

    // Expressive D-shaped MEOW! mouth with crimson interior, pink tongue, and clipped fangs
    if pose.mouth_open > 0.12 {
        if let Some((mp, facing)) = project_on_head(0.0, -0.34) {
            let f = facing.clamp(0.38, 1.0);
            let mrx = (3.6 + pose.mouth_open * 2.2) * s * f;
            let top_y = mp.y - (1.2 + pose.mouth_open * 1.4) * s;
            let bot_y = mp.y + (1.8 + pose.mouth_open * 3.8) * s;

            let mut mpb = PathBuilder::new();
            mpb.move_to(mp.x - mrx, top_y);
            mpb.quad_to(mp.x, top_y - 0.8 * s, mp.x + mrx, top_y);
            mpb.cubic_to(
                mp.x + mrx * 1.02,
                bot_y + 0.4 * s,
                mp.x - mrx * 1.02,
                bot_y + 0.4 * s,
                mp.x - mrx,
                top_y,
            );
            mpb.close();

            if let Some(mouth_path) = mpb.finish() {
                let mut mp_paint = Paint::default();
                mp_paint.set_color(Color::from_rgba8(146, 36, 52, 255));
                mp_paint.anti_alias = true;
                pixmap.fill_path(&mouth_path, &mp_paint, FillRule::Winding, Transform::identity(), body_mask);

                if let Some(mut mouth_mask) = Mask::new(pixmap.width(), pixmap.height()) {
                    mouth_mask.fill_path(&mouth_path, FillRule::Winding, true, Transform::identity());
                    if let Some(bm) = body_mask {
                        for (m, &b) in mouth_mask.data_mut().iter_mut().zip(bm.data().iter()) {
                            *m = ((*m as u16 * b as u16) / 255) as u8;
                        }
                    }

                    fill_ellipse_rot(
                        pixmap,
                        mp.x,
                        bot_y - 0.2 * s,
                        mrx * 0.72,
                        (bot_y - top_y) * 0.40,
                        0.0,
                        Color::from_rgba8(236, 134, 142, 255),
                        Some(&mouth_mask),
                    );

                    if pose.mouth_open > 0.30 {
                        let fang_w = (1.35 * s * f).max(0.75 * s);
                        let fang_h = ((bot_y - top_y) * 0.42).min(3.2 * s);
                        for side in [-1.0_f32, 1.0] {
                            let fx = mp.x + side * mrx * 0.48;
                            let mut fpb = PathBuilder::new();
                            fpb.move_to(fx - fang_w, top_y - 0.6 * s);
                            fpb.line_to(fx + fang_w, top_y - 0.6 * s);
                            fpb.line_to(fx - side * fang_w * 0.15, top_y + fang_h);
                            fpb.close();
                            if let Some(fp) = fpb.finish() {
                                let mut fp_paint = Paint::default();
                                fp_paint.set_color(Color::from_rgba8(252, 252, 250, 255));
                                fp_paint.anti_alias = true;
                                pixmap.fill_path(
                                    &fp,
                                    &fp_paint,
                                    FillRule::Winding,
                                    Transform::identity(),
                                    Some(&mouth_mask),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

use tiny_skia::{Color, Mask, Pixmap};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::cat::{CatRigPose, Coat};

use super::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};
use super::Palette;

/// Layer 1: Draws coat markings belonging strictly to the **torso, legs, and tail**.
/// Drawn BEFORE the solid opaque head pass (when head is in front) so body stripes, calico patches,
/// and chest bibs can NEVER bleed through the cat's head or create a translucent "jelly" illusion!
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_body_markings(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    spine_p: &[Projected],
    head_p: Projected,
    tail_p: &[Projected],
    leg_proj: &[(Projected, Projected, Projected, f32)],
    origin: Vec2,
    s: f32,
    mask: Option<&Mask>,
) {
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
    let roll = pose.roll_blend;

    match coat {
        Coat::Orange => {
            let Some(st) = pal.stripe else { return };
            let back_indices = [(0, 1), (1, 2), (2, 3)];
            for &(i0, i1) in &back_indices {
                let p0 = spine_p[i0];
                let p1 = spine_p[i1];
                let mx = 0.5 * (p0.x + p1.x);
                let my = 0.5 * (p0.y + p1.y);
                let tx = p1.x - p0.x;
                let ty = p1.y - p0.y;
                let tlen = (tx * tx + ty * ty).sqrt().max(1.0);
                let mut nx = ty / tlen;
                let mut ny = -tx / tlen;
                if roll > 0.25 {
                    let wheel_c = spine_p[2];
                    let to_out_x = mx - (wheel_c.x + head_p.x) * 0.5;
                    let to_out_y = my - (wheel_c.y + head_p.y) * 0.5;
                    if nx * to_out_x + ny * to_out_y < 0.0 {
                        nx = -nx;
                        ny = -ny;
                    }
                } else if ny > 0.0 {
                    nx = -nx;
                    ny = -ny;
                }
                let outer = if roll > 0.25 { 11.0 } else { 11.8 };
                let inner = if roll > 0.25 { 2.0 } else { -3.5 };
                let ax = mx + nx * outer * s;
                let ay = my + ny * outer * s;
                let cx = mx + nx * ((outer + inner) * 0.55) * s + (tx / tlen) * 1.4 * s;
                let cy = my + ny * ((outer + inner) * 0.55) * s + (ty / tlen) * 1.4 * s;
                let bx = mx + nx * inner * s;
                let by = my + ny * inner * s;
                stroke_quad_masked(pixmap, (ax, ay), (cx, cy), (bx, by), 2.5 * s, st, mask);
            }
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
                        2.1 * s,
                        st,
                        mask,
                    );
                }
            }
        }
        Coat::Calico => {
            // True 3D surface-anchored torso patches with front-facing normal visibility!
            // Patches rotate naturally around the 3D back and NEVER float inside the body like jelly.
            let fwd = pose.spine[4].sub(pose.spine[0]).normalized();
            let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalized();
            let up = Vec3::new(0.0, 1.0, 0.0);

            if let Some(patch) = pal.patch {
                // Rear-left dorsal black saddle patch anchored on 3D torso surface at spine[1]
                let n_blk = right.scale(-0.56).add(up.scale(0.83)).normalized();
                let face_blk = n_blk.dot(view_dir);
                if face_blk > -0.18 {
                    let wpos = pose.spine[1].add(n_blk.scale(pose.spine_radii[1] * 0.52));
                    let p = project(wpos, origin, s);
                    let squash = (0.45 + 0.55 * face_blk.max(0.0)).clamp(0.45, 1.0);
                    fill_ellipse_rot(
                        pixmap,
                        p.x,
                        p.y,
                        9.4 * s * squash,
                        7.8 * s,
                        -0.2,
                        patch,
                        mask,
                    );
                }
                // Classic dark calico tail tip
                for i in 5..tail_p.len() - 1 {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i].x,
                        tail_p[i].y,
                        tail_p[i + 1].x,
                        tail_p[i + 1].y,
                        7.8 * s,
                        patch,
                        mask,
                    );
                }
            }
            if let Some(orange) = pal.stripe {
                // Mid-right dorsal orange patch anchored on 3D torso surface at spine[2] (well behind neck!)
                let n_org = right.scale(0.58).add(up.scale(0.81)).normalized();
                let face_org = n_org.dot(view_dir);
                if face_org > -0.18 {
                    let mid_back = pose.spine[2].lerp(pose.spine[3], 0.35);
                    let wpos = mid_back.add(n_org.scale(pose.spine_radii[2] * 0.52));
                    let p = project(wpos, origin, s);
                    let squash = (0.45 + 0.55 * face_org.max(0.0)).clamp(0.45, 1.0);
                    fill_ellipse_rot(
                        pixmap,
                        p.x,
                        p.y,
                        8.8 * s * squash,
                        7.4 * s,
                        0.22,
                        orange,
                        mask,
                    );
                }
            }
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            let Some(st) = pal.stripe else { return };
            let Some(bib) = pal.patch else { return };
            let deep_tip = st;

            // 1. Classic curved tabby stripes strictly along the back
            for &(i0, i1) in &[(0usize, 1usize), (1, 2), (2, 3)] {
                let p0 = spine_p[i0];
                let p1 = spine_p[i1];
                let mx = 0.5 * (p0.x + p1.x);
                let my = 0.5 * (p0.y + p1.y);
                let tx = p1.x - p0.x;
                let ty = p1.y - p0.y;
                let tlen = (tx * tx + ty * ty).sqrt().max(1.0);
                let mut nx = ty / tlen;
                let mut ny = -tx / tlen;
                if roll > 0.25 {
                    let wheel_c = spine_p[2];
                    let to_out_x = mx - (wheel_c.x + head_p.x) * 0.5;
                    let to_out_y = my - (wheel_c.y + head_p.y) * 0.5;
                    if nx * to_out_x + ny * to_out_y < 0.0 {
                        nx = -nx;
                        ny = -ny;
                    }
                } else if ny > 0.0 {
                    nx = -nx;
                    ny = -ny;
                }
                let outer = if roll > 0.25 { 11.2 } else { 12.0 };
                let inner = if roll > 0.25 { 2.0 } else { -3.0 };
                let ax = mx + nx * outer * s;
                let ay = my + ny * outer * s;
                let cx = mx + nx * ((outer + inner) * 0.55) * s + (tx / tlen) * 1.4 * s;
                let cy = my + ny * ((outer + inner) * 0.55) * s + (ty / tlen) * 1.4 * s;
                let bx = mx + nx * inner * s;
                let by = my + ny * inner * s;
                stroke_quad_masked(pixmap, (ax, ay), (cx, cy), (bx, by), 2.5 * s, st, mask);
            }

            // 2. Plush lion chest bib (3D front-chest anchored — cleanly disappears when viewed from behind!)
            let fwd = pose.spine[4].sub(pose.spine[0]).normalized();
            let chest_vis = fwd.dot(view_dir);
            if roll < 0.45 && chest_vis > -0.05 {
                let chest_w = pose.spine[4].add(fwd.scale(pose.spine_radii[4] * 0.42));
                let chest = project(chest_w, origin, s);
                let sq = (0.45 + 0.55 * chest_vis.max(0.0)).clamp(0.45, 1.0);
                fill_ellipse_rot(
                    pixmap,
                    chest.x,
                    chest.y + 3.6 * s,
                    6.8 * s * sq,
                    6.2 * s,
                    0.0,
                    bib,
                    mask,
                );
            }

            // 3. Cute subtle light paw mittens
            if roll < 0.35 && pose.sleep_blend < 0.55 {
                for &(_sh, _kn, pw, r) in leg_proj.iter() {
                    fill_ellipse_rot(pixmap, pw.x, pw.y + 0.5 * s, r * 0.52, r * 0.50, 0.0, bib, mask);
                }
            }

            // 4. Lush banded plume tail with solid dark tip
            if roll < 0.45 && pose.sleep_blend < 0.55 {
                for i in 8..tail_p.len() {
                    let p0 = tail_p[i - 1];
                    let p1 = tail_p[i];
                    stroke_line_masked(pixmap, p0.x, p0.y, p1.x, p1.y, 5.8 * s, deep_tip, mask);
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
                        mask,
                    );
                }
            } else if pose.sleep_blend >= 0.55 {
                stroke_quad_masked(
                    pixmap,
                    (tail_p[5].x, tail_p[5].y + 0.6 * s),
                    (tail_p[8].x, tail_p[8].y + 0.6 * s),
                    (tail_p[10].x, tail_p[10].y + 0.6 * s),
                    4.4 * s,
                    deep_tip,
                    mask,
                );
            }
        }
        _ => {
            if let Some(bib) = pal.patch {
                let fwd = pose.spine[4].sub(pose.spine[0]).normalized();
                let chest_vis = fwd.dot(view_dir);
                if roll < 0.45 && chest_vis > -0.05 {
                    let chest_w = pose.spine[4].add(fwd.scale(pose.spine_radii[4] * 0.42));
                    let chest = project(chest_w, origin, s);
                    let sq = (0.45 + 0.55 * chest_vis.max(0.0)).clamp(0.45, 1.0);
                    fill_ellipse_rot(
                        pixmap,
                        chest.x,
                        chest.y + 3.8 * s,
                        7.8 * s * sq,
                        7.0 * s,
                        0.0,
                        bib,
                        mask,
                    );
                }
            }
            if let Some(st) = pal.stripe {
                for &(i0, i1) in &[(0usize, 1usize), (1, 2), (2, 3)] {
                    let p0 = spine_p[i0];
                    let p1 = spine_p[i1];
                    let mx = 0.5 * (p0.x + p1.x);
                    let my = 0.5 * (p0.y + p1.y);
                    let tx = p1.x - p0.x;
                    let ty = p1.y - p0.y;
                    let tlen = (tx * tx + ty * ty).sqrt().max(1.0);
                    let mut nx = ty / tlen;
                    let mut ny = -tx / tlen;
                    if ny > 0.0 {
                        nx = -nx;
                        ny = -ny;
                    }
                    stroke_quad_masked(
                        pixmap,
                        (mx + nx * 11.5 * s, my + ny * 11.5 * s),
                        (mx + nx * 4.0 * s, my + ny * 4.0 * s),
                        (mx - nx * 3.5 * s, my - ny * 3.5 * s),
                        2.3 * s,
                        st,
                        mask,
                    );
                }
            }
        }
    }
}

/// Layer 2: Draws coat markings belonging strictly to the **head and ears**, clipped strictly to `head_mask`!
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
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
    let head_pt_vis = |az: f32, el: f32, min_dot: f32| -> Option<(Projected, f32)> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let wd = local
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let d = wd.dot(view_dir);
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
        Coat::Calico => {
            // 3D skull-surface anchored Calico ear/crown patches clipped strictly to `head_mask`!
            // Note: `ear_r_p` corresponds to `az > 0` (screen-left when facing viewer) and `ear_l_p` to `az < 0` (screen-right).
            if let Some(patch) = pal.patch {
                if let Some((p, d)) = head_pt_vis(0.76, 0.62, -0.22) {
                    let sq = (0.48 + 0.52 * d.max(0.0)).clamp(0.48, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 9.2 * s * sq, 7.8 * s, 0.22, patch, head_mask);
                }
                stroke_line_masked(pixmap, ear_r_p[0].x, ear_r_p[0].y, ear_r_p[3].x, ear_r_p[3].y, 7.2 * s, patch, head_mask);
            }
            if let Some(orange) = pal.stripe {
                if let Some((p, d)) = head_pt_vis(-0.76, 0.58, -0.22) {
                    let sq = (0.48 + 0.52 * d.max(0.0)).clamp(0.48, 1.0);
                    fill_ellipse_rot(pixmap, p.x, p.y, 8.6 * s * sq, 7.4 * s, -0.22, orange, head_mask);
                }
                stroke_line_masked(pixmap, ear_l_p[0].x, ear_l_p[0].y, ear_l_p[3].x, ear_l_p[3].y, 6.8 * s, orange, head_mask);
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

            // Front-facing check for inner ear fur (never bleeds through the back of ears!)
            let head_fwd = Vec3::new(1.0, 0.0, 0.0)
                .rotate_z(pose.head_pitch)
                .rotate_x(pose.head_roll)
                .rotate_y(pose.head_yaw);
            let show_inner_ear = head_fwd.dot(view_dir) > 0.08;

            // Inner ears (front view only) + iconic 3D lynx ear tips (all angles)
            for ear in [ear_l_p, ear_r_p] {
                if show_inner_ear {
                    stroke_line_masked(pixmap, ear[1].x, ear[1].y, ear[2].x, ear[2].y, 2.5 * s, inner_ear_col, head_mask);
                }
                stroke_line_masked(pixmap, ear[2].x, ear[2].y, ear[3].x, ear[3].y, 4.0 * s, deep_tip, head_mask);
            }

            // Soft muzzle cushion + forehead M tabby stripes + cheek whiskers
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
        _ => {}
    }
}

use tiny_skia::{Color, Mask, Pixmap};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::cat::{CatRigPose, Coat};

use super::sdf::{fill_ellipse_rot, stroke_line_masked, stroke_quad_masked};
use super::Palette;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_coat_markings(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    spine_p: &[Projected],
    head_p: Projected,
    ear_l_p: &[Projected],
    ear_r_p: &[Projected],
    tail_p: &[Projected],
    leg_proj: &[(Projected, Projected, Projected, f32)],
    origin: Vec2,
    s: f32,
    mask: Option<&Mask>,
) {
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
    let head_pt = |az: f32, el: f32| -> Option<Projected> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let wd = local
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        if wd.dot(view_dir) < 0.05 {
            return None;
        }
        let wp = pose.head.add(Vec3::new(
            wd.x * pose.head_rx * 0.96,
            wd.y * pose.head_ry * 0.96,
            wd.z * pose.head_rx * 0.96,
        ));
        Some(project(wp, origin, s))
    };

    match coat {
        Coat::Orange => {
            let Some(st) = pal.stripe else { return };
            let back_indices = [(0, 1), (1, 2), (2, 3), (3, 4)];
            let roll = pose.roll_blend;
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
                let outer = if roll > 0.25 { 11.0 } else { 12.0 };
                let inner = if roll > 0.25 { 2.0 } else { -5.0 };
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
            for az in [-0.24_f32, 0.0, 0.24] {
                if let (Some(a), Some(b)) = (head_pt(az, 0.85), head_pt(az * 0.85, 0.42)) {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.85 * s, st, mask);
                }
            }
            for side in [-1.0_f32, 1.0] {
                for row in [-0.14_f32, -0.28] {
                    if let (Some(a), Some(b)) =
                        (head_pt(side * 0.62, row), head_pt(side * 0.96, row + 0.04))
                    {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.75 * s, st, mask);
                    }
                }
            }
        }
        Coat::Calico => {
            if let Some(patch) = pal.patch {
                fill_ellipse_rot(
                    pixmap,
                    spine_p[1].x - 2.0 * s,
                    spine_p[1].y - 3.0 * s,
                    10.5 * s,
                    9.0 * s,
                    -0.2,
                    patch,
                    mask,
                );
                fill_ellipse_rot(
                    pixmap,
                    head_p.x - 8.0 * s,
                    head_p.y - 9.0 * s,
                    9.5 * s,
                    8.5 * s,
                    0.3,
                    patch,
                    mask,
                );
                for i in 5..tail_p.len() - 1 {
                    stroke_line_masked(
                        pixmap,
                        tail_p[i].x,
                        tail_p[i].y,
                        tail_p[i + 1].x,
                        tail_p[i + 1].y,
                        8.0 * s,
                        patch,
                        mask,
                    );
                }
            }
            if let Some(orange) = pal.stripe {
                fill_ellipse_rot(
                    pixmap,
                    spine_p[3].x + 2.0 * s,
                    spine_p[3].y - 2.0 * s,
                    9.5 * s,
                    8.5 * s,
                    0.25,
                    orange,
                    mask,
                );
                fill_ellipse_rot(
                    pixmap,
                    head_p.x + 8.5 * s,
                    head_p.y - 8.0 * s,
                    8.5 * s,
                    8.0 * s,
                    -0.25,
                    orange,
                    mask,
                );
            }
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            // 100% solid, plush, clean sticker art style (NO hollow white holes, NO scratchy wireframe lines!)
            let Some(st) = pal.stripe else { return };
            let Some(bib) = pal.patch else { return };
            let is_red = coat == Coat::MaineCoonRed;
            let roll = pose.roll_blend;

            let dorsal_shade = if is_red {
                Color::from_rgba8(162, 72, 34, 255)
            } else {
                Color::from_rgba8(78, 84, 96, 255)
            };
            let bib_edge = if is_red {
                Color::from_rgba8(236, 192, 144, 255)
            } else {
                Color::from_rgba8(180, 188, 200, 255)
            };
            let deep_tip = if is_red {
                Color::from_rgba8(62, 32, 20, 255)
            } else {
                Color::from_rgba8(38, 42, 52, 255)
            };

            // 1. Rich dorsal saddle + graceful curved tabby stripes (same organic elegance as Orange Tabby!)
            if roll < 0.45 {
                for i in 0..3 {
                    stroke_line_masked(
                        pixmap,
                        spine_p[i].x,
                        spine_p[i].y - 3.0 * s,
                        spine_p[i + 1].x,
                        spine_p[i + 1].y - 3.0 * s,
                        8.2 * s,
                        dorsal_shade,
                        mask,
                    );
                }
            }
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
                let outer = if roll > 0.25 { 11.2 } else { 12.2 };
                let inner = if roll > 0.25 { 2.0 } else { -3.5 };
                let ax = mx + nx * outer * s;
                let ay = my + ny * outer * s;
                let cx = mx + nx * ((outer + inner) * 0.55) * s + (tx / tlen) * 1.4 * s;
                let cy = my + ny * ((outer + inner) * 0.55) * s + (ty / tlen) * 1.4 * s;
                let bx = mx + nx * inner * s;
                let by = my + ny * inner * s;
                stroke_quad_masked(pixmap, (ax, ay), (cx, cy), (bx, by), 2.4 * s, st, mask);
            }

            // 2. Plush warm-tinted lion chest bib (NOT pure white -> never looks like a hole on white screens!)
            if roll < 0.45 {
                let chest = spine_p[4];
                fill_ellipse_rot(pixmap, chest.x, chest.y + 4.4 * s, 10.6 * s, 9.4 * s, 0.0, bib_edge, mask);
                fill_ellipse_rot(pixmap, chest.x, chest.y + 4.8 * s, 7.6 * s, 7.6 * s, 0.0, bib, mask);
                fill_ellipse_rot(pixmap, spine_p[2].x, spine_p[2].y + 6.2 * s, 7.4 * s, 3.6 * s, 0.0, bib_edge, mask);
            }

            // 3. Subtle dark upper-arm fur shading + cute warm-tinted paw tips
            if roll < 0.35 && pose.sleep_blend < 0.55 {
                for (li, &(sh, kn, pw, r)) in leg_proj.iter().enumerate() {
                    if li < 2 {
                        stroke_line_masked(
                            pixmap,
                            sh.x,
                            sh.y + 1.4 * s,
                            kn.x,
                            kn.y + 0.8 * s,
                            r * 1.15,
                            deep_tip,
                            mask,
                        );
                    }
                    fill_ellipse_rot(pixmap, pw.x, pw.y + 0.4 * s, r * 0.56, r * 0.56, 0.0, bib, mask);
                }
            }

            // 4. Lush banded plume tail with rich solid dark tip
            if roll < 0.45 && pose.sleep_blend < 0.55 {
                for i in 7..tail_p.len() {
                    let p0 = tail_p[i - 1];
                    let p1 = tail_p[i];
                    stroke_line_masked(pixmap, p0.x, p0.y, p1.x, p1.y, 6.2 * s, deep_tip, mask);
                }
                for i in (2..7).step_by(2) {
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
                    (tail_p[4].x, tail_p[4].y + 0.6 * s),
                    (tail_p[7].x, tail_p[7].y + 0.6 * s),
                    (tail_p[10].x, tail_p[10].y + 0.6 * s),
                    4.6 * s,
                    deep_tip,
                    mask,
                );
            }

            // 5. Crisp dark lynx ear tips + soft tinted inner ear (strictly clipped inside ear!)
            let inner_ear_col = if is_red {
                Color::from_rgba8(236, 174, 138, 255)
            } else {
                Color::from_rgba8(186, 192, 204, 255)
            };
            for ear in [ear_l_p, ear_r_p] {
                stroke_line_masked(pixmap, ear[0].x, ear[0].y, ear[2].x, ear[2].y, 2.8 * s, inner_ear_col, mask);
                stroke_line_masked(pixmap, ear[2].x, ear[2].y, ear[3].x, ear[3].y, 4.4 * s, deep_tip, mask);
            }

            // 6. Clean solid face: soft muzzle bib + forehead M tabby stripes + subtle cheek stripes (no white slashes!)
            if let Some(muzzle) = head_pt(0.0, -0.34) {
                fill_ellipse_rot(pixmap, muzzle.x, muzzle.y + 0.4 * s, 6.2 * s, 4.0 * s, 0.0, bib, mask);
            }
            for az in [-0.24_f32, 0.0, 0.24] {
                if let (Some(a), Some(b)) = (head_pt(az, 0.85), head_pt(az * 0.82, 0.40)) {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.8 * s, st, mask);
                }
            }
            for side in [-1.0_f32, 1.0] {
                for row in [-0.14_f32, -0.28] {
                    if let (Some(a), Some(b)) =
                        (head_pt(side * 0.62, row), head_pt(side * 0.96, row + 0.04))
                    {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.65 * s, st, mask);
                    }
                }
            }
        }
        _ => {}
    }
}

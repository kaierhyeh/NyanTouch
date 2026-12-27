mod coats;
mod face_fx;
mod sdf;
#[cfg(test)]
mod tests;

use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::cat::{CatRigPose, Coat};
use crate::math::{project, Projected, Vec2, Vec3};

use self::coats::draw_coat_markings;
use self::face_fx::{draw_bones_overlay, draw_face, draw_fx, draw_subtle_rims, draw_yarn_ball};
use self::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_quad_masked, EllipsePrim,
    TaperCapsule,
};

pub(super) struct Palette {
    pub fur: Color,
    pub rim: Color,
    pub stripe: Option<Color>,
    pub patch: Option<Color>,
    pub eye_ring: Color,
    pub eye_fill: Color,
    pub eye_pupil: Color,
    pub sticker: Color,
    pub is_ring_eye: bool,
}

pub(super) fn palette_for(coat: Coat) -> Palette {
    match coat {
        Coat::Black => Palette {
            fur: Color::from_rgba8(10, 10, 12, 255),
            rim: Color::from_rgba8(64, 64, 70, 255),
            stripe: None,
            patch: None,
            eye_ring: Color::from_rgba8(242, 192, 54, 255),
            eye_fill: Color::from_rgba8(10, 10, 12, 255),
            eye_pupil: Color::from_rgba8(10, 10, 12, 255),
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: true,
        },
        Coat::Orange => Palette {
            fur: Color::from_rgba8(238, 142, 53, 255),
            rim: Color::from_rgba8(186, 92, 26, 255),
            stripe: Some(Color::from_rgba8(188, 90, 24, 255)),
            patch: None,
            eye_ring: Color::from_rgba8(255, 255, 255, 255),
            eye_fill: Color::from_rgba8(255, 255, 255, 255),
            eye_pupil: Color::from_rgba8(20, 18, 18, 255),
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: false,
        },
        Coat::White => Palette {
            fur: Color::from_rgba8(248, 248, 250, 255),
            rim: Color::from_rgba8(188, 192, 204, 255),
            stripe: None,
            patch: None,
            eye_ring: Color::from_rgba8(92, 178, 240, 255),
            eye_fill: Color::from_rgba8(92, 178, 240, 255),
            eye_pupil: Color::from_rgba8(20, 24, 32, 255),
            sticker: Color::from_rgba8(44, 46, 54, 255),
            is_ring_eye: false,
        },
        Coat::Calico => Palette {
            fur: Color::from_rgba8(248, 244, 236, 255),
            rim: Color::from_rgba8(178, 164, 150, 255),
            stripe: Some(Color::from_rgba8(234, 134, 48, 255)),
            patch: Some(Color::from_rgba8(32, 30, 34, 255)),
            eye_ring: Color::from_rgba8(236, 184, 58, 255),
            eye_fill: Color::from_rgba8(236, 184, 58, 255),
            eye_pupil: Color::from_rgba8(18, 18, 20, 255),
            sticker: Color::from_rgba8(44, 44, 50, 255),
            is_ring_eye: false,
        },
        Coat::MaineCoon => Palette {
            // 100% solid rich steel-silver tabby Maine Coon (zero transparent/hollow look on ANY background!)
            fur: Color::from_rgba8(116, 124, 138, 255),
            rim: Color::from_rgba8(42, 46, 56, 255),
            stripe: Some(Color::from_rgba8(40, 44, 54, 255)),
            patch: Some(Color::from_rgba8(216, 222, 232, 255)),
            eye_ring: Color::from_rgba8(22, 24, 30, 255),
            eye_fill: Color::from_rgba8(168, 206, 84, 255),
            eye_pupil: Color::from_rgba8(16, 18, 22, 255),
            sticker: Color::from_rgba8(248, 248, 246, 255),
            is_ring_eye: false,
        },
        Coat::MaineCoonRed => Palette {
            // 100% solid rich warm terracotta-chestnut Maine Coon (zero transparent/hollow look on ANY background!)
            fur: Color::from_rgba8(206, 108, 52, 255),
            rim: Color::from_rgba8(68, 34, 22, 255),
            stripe: Some(Color::from_rgba8(62, 30, 20, 255)),
            patch: Some(Color::from_rgba8(246, 222, 184, 255)),
            eye_ring: Color::from_rgba8(34, 18, 12, 255),
            eye_fill: Color::from_rgba8(244, 186, 56, 255),
            eye_pupil: Color::from_rgba8(24, 14, 10, 255),
            sticker: Color::from_rgba8(248, 248, 246, 255),
            is_ring_eye: false,
        },
    }
}

pub fn render_cat(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    scale: f32,
    show_bones: bool,
) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let s = scale * 1.15;
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let pal = palette_for(coat);

    let proj = |p: Vec3| project(p, origin, s);

    // 1. Multi-layered ambient ground shadow
    let shadow_cx = origin.x + pose.spine[2].x * s;
    let shadow_cy = origin.y + pose.spine[2].z * s * 0.3746 + 4.5 * s;
    let base_rx = 26.0 * pose.shadow_scale * pose.body_stretch * s;
    let base_ry = 10.5 * pose.shadow_scale * s;
    for i in 0..12 {
        let t = i as f32 / 11.0;
        let k = 0.78 + t * 0.62;
        let alpha = (1.0 - t) * 0.024 + 0.005;
        fill_ellipse_rot(
            pixmap,
            shadow_cx,
            shadow_cy,
            base_rx * k,
            base_ry * k,
            0.0,
            Color::from_rgba(0.0, 0.0, 0.0, alpha).unwrap(),
            None,
        );
    }

    let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
    let head_p = proj(pose.head);
    let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
    let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
    let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();

    let is_mc = coat.is_maine_coon();
    let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(4);
    for i in 0..spine_p.len() - 1 {
        let fluff_a = if is_mc {
            match i {
                0 => 1.06,
                1 => 1.05,
                2 => 1.06,
                3 => 1.15,
                _ => 1.16,
            }
        } else {
            1.0
        };
        let fluff_b = if is_mc {
            match i + 1 {
                1 => 1.05,
                2 => 1.06,
                3 => 1.15,
                _ => 1.16,
            }
        } else {
            1.0
        };
        torso_caps.push(TaperCapsule {
            ax: spine_p[i].x,
            ay: spine_p[i].y,
            ra: pose.spine_radii[i] * fluff_a * s,
            bx: spine_p[i + 1].x,
            by: spine_p[i + 1].y,
            rb: pose.spine_radii[i + 1] * fluff_b * s,
        });
    }

    let head_ell = EllipsePrim {
        cx: head_p.x,
        cy: head_p.y,
        rx: pose.head_rx * if is_mc { 1.12 } else { 1.0 } * s,
        ry: pose.head_ry * if is_mc { 1.04 } else { 1.0 } * s,
    };

    let mut ear_caps: Vec<TaperCapsule> = Vec::with_capacity(6);
    for ear in [&ear_l_p, &ear_r_p] {
        for i in 0..ear.len() - 1 {
            ear_caps.push(TaperCapsule {
                ax: ear[i].x,
                ay: ear[i].y,
                ra: pose.ear_radii[i] * s,
                bx: ear[i + 1].x,
                by: ear[i + 1].y,
                rb: pose.ear_radii[i + 1] * s,
            });
        }
    }

    let mut leg_caps: Vec<TaperCapsule> = Vec::with_capacity(16);
    let mut leg_proj: Vec<(Projected, Projected, Projected, f32)> = Vec::with_capacity(4);
    for leg in &pose.legs {
        let sh = proj(leg.shoulder);
        let kn = proj(leg.knee);
        let pw = proj(leg.paw);
        let pt = proj(leg.paw_tip);
        let r = leg.radius * if is_mc { 1.14 } else { 1.0 } * s;
        leg_proj.push((sh, kn, pt, r));
        if let Some(hock_3d) = leg.hock {
            let hk = proj(hock_3d);
            leg_caps.push(TaperCapsule { ax: sh.x, ay: sh.y, ra: r * 1.24, bx: kn.x, by: kn.y, rb: r * 1.04 });
            leg_caps.push(TaperCapsule { ax: kn.x, ay: kn.y, ra: r * 0.96, bx: hk.x, by: hk.y, rb: r * 0.80 });
            leg_caps.push(TaperCapsule { ax: hk.x, ay: hk.y, ra: r * 0.80, bx: pw.x, by: pw.y, rb: r * 0.88 });
            leg_caps.push(TaperCapsule { ax: pw.x, ay: pw.y, ra: r * 0.90, bx: pt.x, by: pt.y, rb: r * 0.86 });
        } else {
            leg_caps.push(TaperCapsule { ax: sh.x, ay: sh.y, ra: r * 1.06, bx: kn.x, by: kn.y, rb: r * 0.94 });
            leg_caps.push(TaperCapsule { ax: kn.x, ay: kn.y, ra: r * 0.94, bx: pw.x, by: pw.y, rb: r * 0.88 });
            leg_caps.push(TaperCapsule { ax: pw.x, ay: pw.y, ra: r * 0.90, bx: pt.x, by: pt.y, rb: r * 0.86 });
        }
    }

    let mut tail_caps: Vec<TaperCapsule> = Vec::with_capacity(11);
    let tail_n = (tail_p.len() - 1) as f32;
    let tail_r = |f: f32| -> f32 {
        if is_mc {
            (5.1 + (f * PI).sin() * 2.5 - f * 1.15) * s
        } else {
            (4.35 - f * 2.25 + (f * PI).sin() * 0.25) * s
        }
    };
    for i in 0..tail_p.len() - 1 {
        let f0 = i as f32 / tail_n;
        let f1 = (i + 1) as f32 / tail_n;
        tail_caps.push(TaperCapsule {
            ax: tail_p[i].x,
            ay: tail_p[i].y,
            ra: tail_r(f0),
            bx: tail_p[i + 1].x,
            by: tail_p[i + 1].y,
            rb: tail_r(f1),
        });
    }

    let mut min_x = head_ell.cx - head_ell.rx;
    let mut max_x = head_ell.cx + head_ell.rx;
    let mut min_y = head_ell.cy - head_ell.ry;
    let mut max_y = head_ell.cy + head_ell.ry;
    for cap in torso_caps
        .iter()
        .chain(ear_caps.iter())
        .chain(leg_caps.iter())
        .chain(tail_caps.iter())
    {
        min_x = min_x.min(cap.ax - cap.ra).min(cap.bx - cap.rb);
        max_x = max_x.max(cap.ax + cap.ra).max(cap.bx + cap.rb);
        min_y = min_y.min(cap.ay - cap.ra).min(cap.by - cap.rb);
        max_y = max_y.max(cap.ay + cap.ra).max(cap.by + cap.rb);
    }

    let border = 1.425 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    let step = 2.0_f32;
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_head = 3.4 * s;
    let k_ear = 2.1 * s;
    let k_leg = 2.2 * s;
    let k_tail = 4.0 * s;

    let mut field = vec![1000.0_f32; gw * gh];
    for gy in 0..gh {
        let py = by0 + gy as f32 * step;
        let row = gy * gw;
        for gx in 0..gw {
            let px = bx0 + gx as f32 * step;

            let mut d_torso = 1000.0_f32;
            for c in &torso_caps {
                d_torso = d_torso.min(c.dist(px, py));
            }

            let mut d_head = head_ell.dist(px, py);
            let mut d_ears = 1000.0_f32;
            for c in &ear_caps {
                d_ears = d_ears.min(c.dist(px, py));
            }
            d_head = smin(d_head, d_ears, k_ear);

            let mut d = smin(d_torso, d_head, k_head);

            let mut d_legs = 1000.0_f32;
            for c in &leg_caps {
                d_legs = d_legs.min(c.dist(px, py));
            }
            d = smin(d, d_legs, k_leg);

            let mut d_tail = 1000.0_f32;
            for c in &tail_caps {
                d_tail = d_tail.min(c.dist(px, py));
            }
            d = smin(d, d_tail, k_tail);

            field[row + gx] = d;
        }
    }

    let yarn_behind = pose
        .fx_yarn
        .map(|(yw, _, _, _)| proj(yw).depth < spine_p[2].depth)
        .unwrap_or(false);
    if yarn_behind {
        if let Some((yw, angle, alpha, cat_yaw)) = pose.fx_yarn {
            draw_yarn_ball(pixmap, yw, angle, alpha, cat_yaw, origin, s);
        }
    }

    // Pass 1: Clean die-cut sticker border (smooth organic SDF silhouette — zero jagged wireframe seams!)
    let sticker_iso = if is_mc { border + 1.05 * s } else { border };
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, sticker_iso) {
        let mut paint = Paint::default();
        paint.set_color(pal.sticker);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);

    // Pass 2: 100% solid fur silhouette + clip mask
    let mut body_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref bp) = body_path {
        let mut paint = Paint::default();
        paint.set_color(pal.fur);
        paint.anti_alias = true;
        pixmap.fill_path(bp, &paint, FillRule::Winding, Transform::identity(), None);

        if let Some(ref mut mask) = body_mask {
            mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
    }

    let mask_ref = body_mask.as_ref();

    // Pass 3: Clipped coat markings
    draw_coat_markings(
        pixmap,
        pose,
        coat,
        &pal,
        &spine_p,
        head_p,
        &ear_l_p,
        &ear_r_p,
        &tail_p,
        &leg_proj,
        origin,
        s,
        mask_ref,
    );

    // Pass 3b: Crisp solid dark outer ink contour around Maine Coons (drawn AFTER markings so it NEVER
    // gets eaten away — gives 100% solid sticker pop on pure white, grey, AND pure dark desktops!)
    if is_mc {
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(pal.rim);
            ink.anti_alias = true;
            let ink_st = Stroke {
                width: 1.55 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(bp, &ink, &ink_st, Transform::identity(), None);
        }
    }

    // Pass 4: Internal depth rims
    draw_subtle_rims(pixmap, pose, &pal, &spine_p, head_p, &tail_p, &leg_proj, s, mask_ref);

    // Pass 5: Eyes & mouth
    draw_face(pixmap, pose, coat, &pal, origin, s, mask_ref);

    // Pass 6: Effects
    draw_fx(pixmap, pose, &spine_p, origin, s, mask_ref);

    if !yarn_behind {
        if let Some((yw, angle, alpha, cat_yaw)) = pose.fx_yarn {
            draw_yarn_ball(pixmap, yw, angle, alpha, cat_yaw, origin, s);
        }
    }

    if show_bones {
        draw_bones_overlay(pixmap, pose, &spine_p, head_p, &ear_l_p, &ear_r_p, &tail_p, origin, s);
    }
}

/// Renders the precision cursor indicator dot in the same 2.5D die-cut sticker style as the cat.
pub fn render_cursor_dot(size: u32, coat: Coat) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;
    let pal = palette_for(coat);

    for i in 0..8 {
        let t = i as f32 / 7.0;
        let rx = (4.2 + t * 3.2) * s;
        let ry = (2.4 + t * 1.9) * s;
        let alpha = (1.0 - t) * 0.036 + 0.005;
        fill_ellipse_rot(
            &mut pm,
            c,
            c + 2.2 * s,
            rx,
            ry,
            0.0,
            Color::from_rgba(0.0, 0.0, 0.0, alpha).unwrap(),
            None,
        );
    }

    let r_core = 4.0 * s;
    let r_border = r_core + 1.45 * s;
    fill_circle(&mut pm, c, c, r_border, pal.sticker);
    fill_circle(&mut pm, c, c, r_core, pal.fur);

    if let Some(core_path) = PathBuilder::from_circle(c, c, r_core) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&core_path, FillRule::Winding, true, Transform::identity());
            match coat {
                Coat::Orange => {
                    if let Some(st) = pal.stripe {
                        stroke_quad_masked(
                            &mut pm,
                            (c - 2.6 * s, c - 3.6 * s),
                            (c - 1.4 * s, c - 1.2 * s),
                            (c - 2.0 * s, c + 1.0 * s),
                            1.15 * s,
                            st,
                            Some(&mask),
                        );
                        stroke_quad_masked(
                            &mut pm,
                            (c + 1.2 * s, c - 3.8 * s),
                            (c + 2.0 * s, c - 1.0 * s),
                            (c + 1.0 * s, c + 1.6 * s),
                            1.15 * s,
                            st,
                            Some(&mask),
                        );
                    }
                }
                Coat::Calico => {
                    if let Some(patch) = pal.patch {
                        fill_ellipse_rot(&mut pm, c - 2.1 * s, c - 1.8 * s, 2.5 * s, 2.1 * s, -0.3, patch, Some(&mask));
                    }
                    if let Some(orange) = pal.stripe {
                        fill_ellipse_rot(&mut pm, c + 2.1 * s, c + 1.6 * s, 2.5 * s, 2.1 * s, 0.3, orange, Some(&mask));
                    }
                }
                Coat::MaineCoon | Coat::MaineCoonRed => {
                    if let Some(fluff) = pal.patch {
                        fill_ellipse_rot(&mut pm, c, c + 2.4 * s, 3.6 * s, 2.2 * s, 0.0, fluff, Some(&mask));
                    }
                    if let Some(st) = pal.stripe {
                        stroke_quad_masked(
                            &mut pm,
                            (c - 2.3 * s, c - 3.6 * s),
                            (c - 1.3 * s, c - 1.4 * s),
                            (c - 1.8 * s, c + 0.5 * s),
                            1.1 * s,
                            st,
                            Some(&mask),
                        );
                        stroke_quad_masked(
                            &mut pm,
                            (c + 1.3 * s, c - 3.6 * s),
                            (c + 1.9 * s, c - 1.2 * s),
                            (c + 1.1 * s, c + 0.8 * s),
                            1.1 * s,
                            st,
                            Some(&mask),
                        );
                    }
                }
                Coat::Black | Coat::White => {
                    stroke_quad_masked(
                        &mut pm,
                        (c - 2.6 * s, c - 1.6 * s),
                        (c - 1.2 * s, c - 3.1 * s),
                        (c + 1.2 * s, c - 2.9 * s),
                        0.63 * s,
                        pal.rim,
                        Some(&mask),
                    );
                }
            }
        }
    }
    pm
}

fn rounded_square_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let k = r * 0.5522848;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn draw_sparkle_4pt(pm: &mut Pixmap, cx: f32, cy: f32, rx: f32, ry: f32, stroke_w: f32, fill: Color, ink: Color, mask: Option<&Mask>) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - ry);
    pb.quad_to(cx + rx * 0.14, cy - ry * 0.14, cx + rx, cy);
    pb.quad_to(cx + rx * 0.14, cy + ry * 0.14, cx, cy + ry);
    pb.quad_to(cx - rx * 0.14, cy + ry * 0.14, cx - rx, cy);
    pb.quad_to(cx - rx * 0.14, cy - ry * 0.14, cx, cy - ry);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut fp = Paint::default();
        fp.set_color(fill);
        fp.anti_alias = true;
        pm.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), mask);

        let mut sp = Paint::default();
        sp.set_color(ink);
        sp.anti_alias = true;
        let st = Stroke {
            width: stroke_w,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &sp, &st, Transform::identity(), mask);
    }
}

/// Renders the original monochrome B&W/Grey minimalist vector cat paw icon for **にゃんタッチ (NyanTouch)**.
/// - `with_card_bg = true`: rounded light-silver app tile with crisp 4-point sparkles (for `.exe` / 48-256px).
/// - `with_card_bg = false`: transparent-background sticker paw with thin white halo (for crisp 16-32px tray icon on both dark & light taskbars!).
pub fn render_paw_icon(size: u32, with_card_bg: bool) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let sz = size as f32;
    let s = sz / 256.0;

    let ink = Color::from_rgba8(28, 30, 36, 255);
    let paw_white = Color::from_rgba8(255, 255, 255, 255);
    let pad_grey = Color::from_rgba8(194, 200, 210, 255);
    let pad_hi = Color::from_rgba8(232, 236, 242, 255);
    let card_bg = Color::from_rgba8(238, 240, 244, 255);
    let card_rim = Color::from_rgba8(202, 208, 218, 255);

    // Optional rounded app tile background + clip mask
    let mut card_mask = if with_card_bg {
        Mask::new(size, size)
    } else {
        None
    };

    if with_card_bg {
        let pad = 8.0 * s;
        let w = sz - pad * 2.0;
        let r = 54.0 * s;
        if let Some(card_path) = rounded_square_path(pad, pad, w, w, r) {
            let mut p = Paint::default();
            p.set_color(card_bg);
            p.anti_alias = true;
            pm.fill_path(&card_path, &p, FillRule::Winding, Transform::identity(), None);

            if let Some(ref mut m) = card_mask {
                m.fill_path(&card_path, FillRule::Winding, true, Transform::identity());
            }

            // Crisp 3 monochrome sparkles floating above the paw!
            draw_sparkle_4pt(&mut pm, 54.0 * s, 88.0 * s, 14.5 * s, 21.0 * s, 4.4 * s, paw_white, ink, Some(card_mask.as_ref().unwrap()));
            draw_sparkle_4pt(&mut pm, 77.0 * s, 60.0 * s, 9.5 * s, 14.0 * s, 3.8 * s, paw_white, ink, Some(card_mask.as_ref().unwrap()));
            draw_sparkle_4pt(&mut pm, 204.0 * s, 102.0 * s, 13.5 * s, 20.0 * s, 4.4 * s, paw_white, ink, Some(card_mask.as_ref().unwrap()));
        }
    }

    let mask_ref = card_mask.as_ref();

    // Scale paw cleanly for app tile vs. FULL-BLEED >2x-larger taskbar tray icon!
    let (cx, base_y, k, line_w) = if with_card_bg {
        (128.0 * s, 148.0 * s, 1.0 * s, 7.2 * s)
    } else {
        // Edge-to-edge fill (~96% of full icon box!) so the tray thumbnail is >2x larger in area!
        (128.0 * s, 92.0 * s, 2.00 * s, 14.5 * s)
    };

    // Exact symmetric 4-scalloped upward-reaching vector cat paw path (razor-sharp at all sizes!)
    let mut pb = PathBuilder::new();
    let x = |lx: f32| cx + lx * k;
    let y = |ly: f32| base_y + ly * k;

    if with_card_bg {
        pb.move_to(x(-52.0), y(118.0));
        pb.cubic_to(x(-54.0), y(76.0), x(-57.0), y(42.0), x(-56.5), y(16.0));
    } else {
        // Closed plump rounded wrist for transparent tray icons
        pb.move_to(x(-48.0), y(58.0));
        pb.cubic_to(x(-54.0), y(44.0), x(-57.0), y(30.0), x(-56.5), y(16.0));
    }
    // Outer-left scalloped toe arch
    pb.cubic_to(x(-56.5), y(-10.0), x(-37.0), y(-22.0), x(-25.5), y(-15.5));
    // Inner-left scalloped toe arch
    pb.cubic_to(x(-24.0), y(-36.5), x(-4.5), y(-40.5), x(0.0), y(-29.5));
    // Inner-right scalloped toe arch
    pb.cubic_to(x(4.5), y(-40.5), x(24.0), y(-36.5), x(25.5), y(-15.5));
    // Outer-right scalloped toe arch
    pb.cubic_to(x(37.0), y(-22.0), x(56.5), y(-10.0), x(56.5), y(16.0));

    if with_card_bg {
        pb.cubic_to(x(57.0), y(42.0), x(54.0), y(76.0), x(52.0), y(118.0));
        pb.close();
    } else {
        pb.cubic_to(x(57.0), y(30.0), x(54.0), y(44.0), x(48.0), y(58.0));
        pb.cubic_to(x(34.0), y(74.0), x(-34.0), y(74.0), x(-48.0), y(58.0));
        pb.close();
    }

    if let Some(paw_path) = pb.finish() {
        // For transparent tray icons, draw a crisp white sticker halo around the black outline
        // so the monochrome paw pops unmistakably on pure-black Windows dark taskbars!
        if !with_card_bg {
            let mut hp = Paint::default();
            hp.set_color(Color::from_rgba8(248, 249, 252, 255));
            hp.anti_alias = true;
            let hst = Stroke {
                width: line_w * 1.85,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            pm.stroke_path(&paw_path, &hp, &hst, Transform::identity(), None);
            pm.fill_path(&paw_path, &hp, FillRule::Winding, Transform::identity(), None);
        }

        let mut fp = Paint::default();
        fp.set_color(paw_white);
        fp.anti_alias = true;
        pm.fill_path(&paw_path, &fp, FillRule::Winding, Transform::identity(), mask_ref);

        let mut sp = Paint::default();
        sp.set_color(ink);
        sp.anti_alias = true;
        let st = Stroke {
            width: line_w,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&paw_path, &sp, &st, Transform::identity(), mask_ref);
    }

    // 4 cute silver-grey oval toe beans with charcoal outline & subtle glossy highlight!
    let beans = [
        (-37.0_f32, 5.0_f32, 9.0_f32, 13.0_f32, -0.20_f32),
        (-13.8, -13.0, 9.6, 13.8, -0.06),
        (13.8, -13.0, 9.6, 13.8, 0.06),
        (37.0, 5.0, 9.0, 13.0, 0.20),
    ];
    let pad_stroke = line_w * 0.76;
    for &(bx, by, rx, ry, ang) in &beans {
        let px = cx + bx * k;
        let py = base_y + by * k;
        fill_ellipse_rot(&mut pm, px, py, rx * k, ry * k, ang, pad_grey, mask_ref);
        if size >= 48 {
            fill_ellipse_rot(
                &mut pm,
                px - rx * 0.12 * k,
                py - ry * 0.24 * k,
                rx * 0.56 * k,
                ry * 0.44 * k,
                ang,
                pad_hi,
                mask_ref,
            );
        }
        if let Some(bean_path) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
            let mut sp = Paint::default();
            sp.set_color(ink);
            sp.anti_alias = true;
            let st = Stroke {
                width: pad_stroke / (rx.max(ry) * k).max(0.01),
                ..Stroke::default()
            };
            let xf = Transform::from_scale(rx * k, ry * k)
                .post_rotate(ang.to_degrees())
                .post_translate(px, py);
            pm.stroke_path(&bean_path, &sp, &st, xf, mask_ref);
        }
    }

    // Plump 3-lobed cloud-shaped main metacarpal paw pad (smooth closed SDF strictly inside grid!)
    let grid = if size <= 48 { 64usize } else { 96usize };
    let step = sz / (grid as f32 - 1.0);
    let pad_sdf = |px: f32, py: f32| -> f32 {
        let lx = (px - cx) / k;
        let ly = (py - (base_y + 33.5 * k)) / k;
        let top = lx.hypot(ly + 6.5) - 18.0;
        let left = (lx + 19.0).hypot(ly - 4.0) - 13.0;
        let right = (lx - 19.0).hypot(ly - 4.0) - 13.0;
        let bot = lx.hypot(ly - 5.5) - 16.0;
        let d = smin(smin(top, left, 6.5), smin(right, bot, 6.5), 6.5);
        d * k
    };
    let mut pad_field = vec![0.0_f32; grid * grid];
    for gy in 0..grid {
        let py = gy as f32 * step;
        let row = gy * grid;
        for gx in 0..grid {
            pad_field[row + gx] = pad_sdf(gx as f32 * step, py);
        }
    }
    if let Some(pad_path) = marching_squares_path(&pad_field, grid, grid, 0.0, 0.0, step, 0.0) {
        let mut fp = Paint::default();
        fp.set_color(pad_grey);
        fp.anti_alias = true;
        pm.fill_path(&pad_path, &fp, FillRule::Winding, Transform::identity(), mask_ref);

        if size >= 48 {
            fill_ellipse_rot(
                &mut pm,
                cx,
                base_y + 26.0 * k,
                12.0 * k,
                9.0 * k,
                0.0,
                pad_hi,
                mask_ref,
            );
        }

        let mut sp = Paint::default();
        sp.set_color(ink);
        sp.anti_alias = true;
        let st = Stroke {
            width: pad_stroke,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&pad_path, &sp, &st, Transform::identity(), mask_ref);
    }

    // Crisp outer rim stroke on the app tile card so it looks sharp on both white & dark wallpapers
    if with_card_bg {
        let pad = 8.0 * s;
        let w = sz - pad * 2.0;
        let r = 54.0 * s;
        if let Some(card_path) = rounded_square_path(pad, pad, w, w, r) {
            let mut sp = Paint::default();
            sp.set_color(card_rim);
            sp.anti_alias = true;
            let st = Stroke {
                width: 3.0 * s,
                ..Stroke::default()
            };
            pm.stroke_path(&card_path, &sp, &st, Transform::identity(), None);
        }
    }

    pm
}

/// Encodes a set of square Pixmaps into a standard Windows multi-resolution `.ico` binary.
/// Uses uncompressed 32-bit BGRA DIB entries for sizes < 256 (100% compatible with all Windows APIs)
/// and PNG compression for 256x256 (compact Vista+ standard).
#[allow(dead_code)]
pub fn encode_ico(icons: &[Pixmap]) -> Vec<u8> {
    let mut payloads: Vec<(u8, u8, Vec<u8>)> = Vec::with_capacity(icons.len());
    for pm in icons {
        let w = pm.width();
        let h = pm.height();
        let wb = if w >= 256 { 0u8 } else { w as u8 };
        let hb = if h >= 256 { 0u8 } else { h as u8 };

        if w >= 256 || h >= 256 {
            let png = pm.encode_png().expect("encode icon png");
            payloads.push((wb, hb, png));
        } else {
            // Standard 32-bit BGRA ICO DIB (BITMAPINFOHEADER + bottom-up straight BGRA + 1-bit AND mask)
            let and_stride = ((w as usize + 31) / 32) * 4;
            let xor_size = (w as usize) * (h as usize) * 4;
            let and_size = and_stride * (h as usize);
            let mut dib = Vec::with_capacity(40 + xor_size + and_size);

            // BITMAPINFOHEADER (40 bytes)
            dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
            dib.extend_from_slice(&(w as i32).to_le_bytes()); // biWidth
            dib.extend_from_slice(&((h * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
            dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
            dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
            dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
            dib.extend_from_slice(&((xor_size + and_size) as u32).to_le_bytes()); // biSizeImage
            dib.extend_from_slice(&0i32.to_le_bytes());
            dib.extend_from_slice(&0i32.to_le_bytes());
            dib.extend_from_slice(&0u32.to_le_bytes());
            dib.extend_from_slice(&0u32.to_le_bytes());

            // Bottom-up un-premultiplied BGRA pixels
            let src = pm.data();
            for row in (0..h as usize).rev() {
                for col in 0..w as usize {
                    let i = (row * w as usize + col) * 4;
                    let a = src[i + 3];
                    let (r, g, b) = if a == 0 {
                        (0, 0, 0)
                    } else if a == 255 {
                        (src[i], src[i + 1], src[i + 2])
                    } else {
                        let af = a as f32 / 255.0;
                        (
                            (src[i] as f32 / af).min(255.0) as u8,
                            (src[i + 1] as f32 / af).min(255.0) as u8,
                            (src[i + 2] as f32 / af).min(255.0) as u8,
                        )
                    };
                    dib.extend_from_slice(&[b, g, r, a]);
                }
            }

            // Bottom-up 1-bit AND mask (bit=1 where fully transparent)
            for row in (0..h as usize).rev() {
                let mut mask_row = vec![0u8; and_stride];
                for col in 0..w as usize {
                    let i = (row * w as usize + col) * 4;
                    if src[i + 3] == 0 {
                        mask_row[col / 8] |= 1 << (7 - (col % 8));
                    }
                }
                dib.extend_from_slice(&mask_row);
            }

            payloads.push((wb, hb, dib));
        }
    }

    let count = payloads.len() as u16;
    let header_size = 6 + 16 * payloads.len();
    let total_size = header_size + payloads.iter().map(|(_, _, p)| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_size);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_size as u32;
    for (wb, hb, data) in &payloads {
        out.push(*wb);
        out.push(*hb);
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bit count
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }

    for (_, _, data) in &payloads {
        out.extend_from_slice(data);
    }

    out
}

pub fn rgba_to_bgra(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
}

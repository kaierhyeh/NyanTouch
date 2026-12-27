use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::cat::{CatRigPose, Coat, EyeMode};
use crate::math::{project, Projected, Vec2, Vec3};

struct Palette {
    fur: Color,
    rim: Color,
    stripe: Option<Color>,
    patch: Option<Color>,
    eye_ring: Color,
    eye_fill: Color,
    eye_pupil: Color,
    sticker: Color,
    is_ring_eye: bool,
}

fn palette_for(coat: Coat) -> Palette {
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
            // Silver-ash tabby Maine Coon based on real reference photos:
            // cool silver-grey coat, velvety charcoal-slate tabby stripes, snowy silver-white ruff & plume,
            // olive-gold eyes with dark charcoal eyeliner!
            fur: Color::from_rgba8(158, 163, 171, 255),
            rim: Color::from_rgba8(106, 112, 122, 255),
            stripe: Some(Color::from_rgba8(72, 76, 86, 255)),
            patch: Some(Color::from_rgba8(238, 240, 244, 255)),
            eye_ring: Color::from_rgba8(34, 36, 42, 255),
            eye_fill: Color::from_rgba8(176, 192, 110, 255),
            eye_pupil: Color::from_rgba8(20, 22, 24, 255),
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: false,
        },
    }
}

#[derive(Clone, Copy)]
struct TaperCapsule {
    ax: f32,
    ay: f32,
    ra: f32,
    bx: f32,
    by: f32,
    rb: f32,
}

impl TaperCapsule {
    #[inline]
    fn dist(&self, px: f32, py: f32) -> f32 {
        let pax = px - self.ax;
        let pay = py - self.ay;
        let bax = self.bx - self.ax;
        let bay = self.by - self.ay;
        let ba2 = bax * bax + bay * bay;
        let h = if ba2 > 1e-6 {
            ((pax * bax + pay * bay) / ba2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = pax - bax * h;
        let dy = pay - bay * h;
        let r = self.ra + (self.rb - self.ra) * h;
        (dx * dx + dy * dy).sqrt() - r
    }
}

#[derive(Clone, Copy)]
struct EllipsePrim {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
}

impl EllipsePrim {
    #[inline]
    fn dist(&self, px: f32, py: f32) -> f32 {
        let dx = (px - self.cx) / self.rx;
        let dy = (py - self.cy) / self.ry;
        let k0 = (dx * dx + dy * dy).sqrt();
        if k0 < 1e-5 {
            return -self.rx.min(self.ry);
        }
        let gx = dx / self.rx;
        let gy = dy / self.ry;
        let k1 = (gx * gx + gy * gy).sqrt();
        k0 * (k0 - 1.0) / k1
    }
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-4 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn marching_squares_path(
    field: &[f32],
    gw: usize,
    gh: usize,
    x0: f32,
    y0: f32,
    step: f32,
    iso: f32,
) -> Option<Path> {
    let mut segs: Vec<((f32, f32), (f32, f32))> = Vec::with_capacity(512);

    let interp = |v0: f32, v1: f32| -> f32 {
        let d = v1 - v0;
        if d.abs() < 1e-6 {
            0.5
        } else {
            ((iso - v0) / d).clamp(0.0, 1.0)
        }
    };

    for gy in 0..gh - 1 {
        let row0 = gy * gw;
        let row1 = (gy + 1) * gw;
        let fy = y0 + gy as f32 * step;
        for gx in 0..gw - 1 {
            let v0 = field[row0 + gx];
            let v1 = field[row0 + gx + 1];
            let v2 = field[row1 + gx + 1];
            let v3 = field[row1 + gx];

            let mut mask = 0u8;
            if v0 < iso { mask |= 1; }
            if v1 < iso { mask |= 2; }
            if v2 < iso { mask |= 4; }
            if v3 < iso { mask |= 8; }
            if mask == 0 || mask == 15 {
                continue;
            }

            let fx = x0 + gx as f32 * step;
            let e0 = (fx + interp(v0, v1) * step, fy);
            let e1 = (fx + step, fy + interp(v1, v2) * step);
            let e2 = (fx + interp(v3, v2) * step, fy + step);
            let e3 = (fx, fy + interp(v0, v3) * step);

            let center = 0.25 * (v0 + v1 + v2 + v3);
            match mask {
                1 => segs.push((e3, e0)),
                2 => segs.push((e0, e1)),
                3 => segs.push((e3, e1)),
                4 => segs.push((e1, e2)),
                5 => {
                    if center < iso {
                        segs.push((e3, e2));
                        segs.push((e1, e0));
                    } else {
                        segs.push((e3, e0));
                        segs.push((e1, e2));
                    }
                }
                6 => segs.push((e0, e2)),
                7 => segs.push((e3, e2)),
                8 => segs.push((e2, e3)),
                9 => segs.push((e2, e0)),
                10 => {
                    if center < iso {
                        segs.push((e0, e3));
                        segs.push((e2, e1));
                    } else {
                        segs.push((e0, e1));
                        segs.push((e2, e3));
                    }
                }
                11 => segs.push((e2, e1)),
                12 => segs.push((e1, e3)),
                13 => segs.push((e1, e0)),
                14 => segs.push((e0, e3)),
                _ => {}
            }
        }
    }

    if segs.is_empty() {
        return None;
    }

    use std::collections::HashMap;
    let quant = |p: (f32, f32)| -> (i32, i32) {
        ((p.0 * 16.0).round() as i32, (p.1 * 16.0).round() as i32)
    };

    let mut next_map: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(segs.len());
    for (idx, &(a, _)) in segs.iter().enumerate() {
        next_map.entry(quant(a)).or_default().push(idx);
    }

    let mut used = vec![false; segs.len()];
    let mut pb = PathBuilder::new();
    let mut any_loop = false;

    for start_idx in 0..segs.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (p_start, mut cur) = segs[start_idx];
        let mut poly = vec![p_start, cur];

        loop {
            let key = quant(cur);
            let mut found = None;
            if let Some(list) = next_map.get(&key) {
                for &cand in list {
                    if !used[cand] {
                        found = Some(cand);
                        break;
                    }
                }
            }
            if let Some(nxt) = found {
                used[nxt] = true;
                cur = segs[nxt].1;
                if (cur.0 - p_start.0).hypot(cur.1 - p_start.1) < 0.25 {
                    break;
                }
                poly.push(cur);
            } else {
                break;
            }
        }

        if poly.len() < 4 {
            continue;
        }

        for _ in 0..2 {
            let n = poly.len();
            let mut next_poly = Vec::with_capacity(n);
            for i in 0..n {
                let prev = poly[(i + n - 1) % n];
                let curr = poly[i];
                let next = poly[(i + 1) % n];
                next_poly.push((
                    0.25 * prev.0 + 0.5 * curr.0 + 0.25 * next.0,
                    0.25 * prev.1 + 0.5 * curr.1 + 0.25 * next.1,
                ));
            }
            poly = next_poly;
        }

        let n = poly.len();
        let m_last = (
            0.5 * (poly[n - 1].0 + poly[0].0),
            0.5 * (poly[n - 1].1 + poly[0].1),
        );
        pb.move_to(m_last.0, m_last.1);
        for i in 0..n {
            let p = poly[i];
            let next = poly[(i + 1) % n];
            let m = (0.5 * (p.0 + next.0), 0.5 * (p.1 + next.1));
            pb.quad_to(p.0, p.1, m.0, m.1);
        }
        pb.close();
        any_loop = true;
    }

    if any_loop {
        pb.finish()
    } else {
        None
    }
}

fn fill_circle(pm: &mut Pixmap, x: f32, y: f32, r: f32, color: Color) {
    if r <= 0.2 {
        return;
    }
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_ellipse_rot(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    angle: f32,
    color: Color,
    mask: Option<&Mask>,
) {
    if rx <= 0.2 || ry <= 0.2 {
        return;
    }
    if let Some(path) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let xform = Transform::from_scale(rx, ry)
            .post_rotate(angle.to_degrees())
            .post_translate(cx, cy);
        pm.fill_path(&path, &paint, FillRule::Winding, xform, mask);
    }
}

fn stroke_ellipse_rot(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    angle: f32,
    width: f32,
    color: Color,
) {
    if rx <= 0.2 || ry <= 0.2 {
        return;
    }
    let mut pb = PathBuilder::new();
    let steps = 28;
    let (sa, ca) = angle.sin_cos();
    for i in 0..=steps {
        let th = (i as f32 / steps as f32) * 2.0 * PI;
        let lx = th.cos() * rx;
        let ly = th.sin() * ry;
        let x = cx + lx * ca - ly * sa;
        let y = cy + lx * sa + ly * ca;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn stroke_line_masked(
    pm: &mut Pixmap,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    color: Color,
    mask: Option<&Mask>,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), mask);
    }
}

fn stroke_quad_masked(
    pm: &mut Pixmap,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    width: f32,
    color: Color,
    mask: Option<&Mask>,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(p0.0, p0.1);
    pb.quad_to(p1.0, p1.1, p2.0, p2.1);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), mask);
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

    // 1. Butter-smooth multi-layered ambient ground shadow (tracks circle orbit accurately!)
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

    let is_mc = coat == Coat::MaineCoon;
    let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(4);
    for i in 0..spine_p.len() - 1 {
        // Maine Coon gets a plush fluffy lion ruff/chest mane (spine[3..4] fuller!)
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
        rx: pose.head_rx * if is_mc { 1.05 } else { 1.0 } * s,
        ry: pose.head_ry * s,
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
            // Real feline 4-node hind leg: hip -> stifle -> backward hock -> ankle -> forward paw tip!
            let hk = proj(hock_3d);
            leg_caps.push(TaperCapsule {
                ax: sh.x,
                ay: sh.y,
                ra: r * 1.24,
                bx: kn.x,
                by: kn.y,
                rb: r * 1.04,
            });
            leg_caps.push(TaperCapsule {
                ax: kn.x,
                ay: kn.y,
                ra: r * 0.96,
                bx: hk.x,
                by: hk.y,
                rb: r * 0.80,
            });
            leg_caps.push(TaperCapsule {
                ax: hk.x,
                ay: hk.y,
                ra: r * 0.80,
                bx: pw.x,
                by: pw.y,
                rb: r * 0.88,
            });
            leg_caps.push(TaperCapsule {
                ax: pw.x,
                ay: pw.y,
                ra: r * 0.90,
                bx: pt.x,
                by: pt.y,
                rb: r * 0.86,
            });
        } else {
            // Real feline 4-node front leg: shoulder -> elbow -> wrist -> forward paw tip!
            leg_caps.push(TaperCapsule {
                ax: sh.x,
                ay: sh.y,
                ra: r * 1.06,
                bx: kn.x,
                by: kn.y,
                rb: r * 0.94,
            });
            leg_caps.push(TaperCapsule {
                ax: kn.x,
                ay: kn.y,
                ra: r * 0.94,
                bx: pw.x,
                by: pw.y,
                rb: r * 0.88,
            });
            leg_caps.push(TaperCapsule {
                ax: pw.x,
                ay: pw.y,
                ra: r * 0.90,
                bx: pt.x,
                by: pt.y,
                rb: r * 0.86,
            });
        }
    }

    // Sleek, graceful 12-point feline S-curve tail matching the purple bone chain!
    // Maine Coon gets a huge, ultra-plush bottle-brush plume tail!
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

    // Tight AABB for fast SDF evaluation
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

    // Ultra-crisp fine die-cut sticker border (halved thickness!)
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

    // 2. Pass 1: Slimmer Die-Cut White Sticker Border (iso = +border)
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, border) {
        let mut paint = Paint::default();
        paint.set_color(pal.sticker);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    // 3. Pass 2: Smooth Fur Silhouette (iso = 0.0) + Clip Mask
    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);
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

    // 4. Pass 3: Clipped Coat Markings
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

    // 5. Pass 4: Delicate Depth-Aware Internal Rim Curves
    draw_subtle_rims(
        pixmap,
        pose,
        &pal,
        &spine_p,
        head_p,
        &tail_p,
        &leg_proj,
        s,
        mask_ref,
    );

    // 6. Pass 5: 3D-Foreshortened Eyes & Clean Clipped Meow Mouth
    draw_face(pixmap, pose, coat, &pal, origin, s, mask_ref);

    // 7. Pass 6: Drag Yarn Ball + Thread, Loading Spinner, MEOW! Bubble, Purr Arcs, Zzz, Hearts, Stars, Impacts
    draw_fx(pixmap, pose, &spine_p, &leg_proj, origin, s, mask_ref);

    // 8. Optional 5-color Skeletal Bone Debug Overlay (Green head/ears, Yellow spine, Red left, Cyan right, Purple tail)
    if show_bones {
        draw_bones_overlay(pixmap, pose, &spine_p, head_p, &ear_l_p, &ear_r_p, &tail_p, origin, s);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bones_overlay(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    spine_p: &[Projected],
    head_p: Projected,
    ear_l_p: &[Projected],
    ear_r_p: &[Projected],
    tail_p: &[Projected],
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

    for (i, leg) in pose.legs.iter().enumerate() {
        let col = if i % 2 == 0 { c_red } else { c_cyan };
        let sh = proj(leg.shoulder);
        let kn = proj(leg.knee);
        let pw = proj(leg.paw);
        let pt = proj(leg.paw_tip);
        stroke_line_masked(pixmap, sh.x, sh.y, kn.x, kn.y, bw, col, None);
        if let Some(hk3) = leg.hock {
            let hk = proj(hk3);
            stroke_line_masked(pixmap, kn.x, kn.y, hk.x, hk.y, bw, col, None);
            stroke_line_masked(pixmap, hk.x, hk.y, pw.x, pw.y, bw, col, None);
            stroke_line_masked(pixmap, pw.x, pw.y, pt.x, pt.y, bw, col, None);
            dot(pixmap, hk, col);
        } else {
            stroke_line_masked(pixmap, kn.x, kn.y, pw.x, pw.y, bw, col, None);
            stroke_line_masked(pixmap, pw.x, pw.y, pt.x, pt.y, bw, col, None);
        }
        dot(pixmap, sh, col);
        dot(pixmap, kn, col);
        dot(pixmap, pw, col);
        dot(pixmap, pt, col);
    }

    for i in 0..tail_p.len() - 1 {
        stroke_line_masked(pixmap, tail_p[i].x, tail_p[i].y, tail_p[i + 1].x, tail_p[i + 1].y, bw, c_purple, None);
    }
    for &tp in tail_p {
        dot(pixmap, tp, c_purple);
    }

    for i in 0..spine_p.len() - 1 {
        stroke_line_masked(pixmap, spine_p[i].x, spine_p[i].y, spine_p[i + 1].x, spine_p[i + 1].y, bw, c_yellow, None);
    }
    stroke_line_masked(pixmap, spine_p[4].x, spine_p[4].y, head_p.x, head_p.y, bw, c_yellow, None);
    for &sp in spine_p {
        dot(pixmap, sp, c_yellow);
    }

    for ear in [ear_l_p, ear_r_p] {
        stroke_line_masked(pixmap, head_p.x, head_p.y, ear[1].x, ear[1].y, bw, c_green, None);
        stroke_line_masked(pixmap, ear[1].x, ear[1].y, ear[3].x, ear[3].y, bw, c_green, None);
        dot(pixmap, ear[1], c_green);
        dot(pixmap, ear[3], c_green);
    }
    dot(pixmap, head_p, c_green);
}

#[allow(clippy::too_many_arguments)]
fn draw_coat_markings(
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
        Coat::MaineCoon => {
            let Some(st) = pal.stripe else { return };
            let Some(fluff) = pal.patch else { return };
            let roll = pose.roll_blend;

            // 1. Classic charcoal silver-tabby stripes along the back/flanks (drawn BEFORE white lion ruff!)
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
                let outer = if roll > 0.25 { 11.5 } else { 12.2 };
                let inner = if roll > 0.25 { 2.0 } else { -3.5 };
                let ax = mx + nx * outer * s;
                let ay = my + ny * outer * s;
                let cx = mx + nx * ((outer + inner) * 0.55) * s + (tx / tlen) * 1.4 * s;
                let cy = my + ny * ((outer + inner) * 0.55) * s + (ty / tlen) * 1.4 * s;
                let bx = mx + nx * inner * s;
                let by = my + ny * inner * s;
                stroke_quad_masked(pixmap, (ax, ay), (cx, cy), (bx, by), 2.15 * s, st, mask);
            }

            // 2. Lush snowy silver-white lion ruff / chest mane & soft underbelly (cleanly layered ON TOP!)
            if roll < 0.45 {
                let chest = spine_p[4];
                fill_ellipse_rot(
                    pixmap,
                    chest.x,
                    chest.y + 3.4 * s,
                    10.6 * s,
                    8.8 * s,
                    0.0,
                    fluff,
                    mask,
                );
                fill_ellipse_rot(
                    pixmap,
                    spine_p[2].x,
                    spine_p[2].y + 5.8 * s,
                    9.0 * s,
                    4.4 * s,
                    0.0,
                    Color::from_rgba8(224, 228, 234, 210),
                    mask,
                );
            }

            // 3. Plush snowy-white feathering along the giant bottle-brush tail + tidy charcoal tabby rings
            if roll < 0.45 && pose.sleep_blend < 0.55 {
                for i in 2..tail_p.len() - 1 {
                    let p0 = tail_p[i - 1];
                    let p1 = tail_p[i];
                    stroke_line_masked(
                        pixmap,
                        p0.x,
                        p0.y + 1.8 * s,
                        p1.x,
                        p1.y + 1.8 * s,
                        5.2 * s,
                        Color::from_rgba8(234, 238, 242, 225),
                        mask,
                    );
                }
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
                        p.x - nx * 5.2 * s,
                        p.y - ny * 5.2 * s,
                        p.x + nx * 3.6 * s,
                        p.y + ny * 3.6 * s,
                        1.9 * s,
                        st,
                        mask,
                    );
                }
            } else if pose.sleep_blend >= 0.55 {
                // Peaceful snowy-white plume highlight along the tucked sleeping tail (zero clutter!)
                stroke_quad_masked(
                    pixmap,
                    (tail_p[3].x, tail_p[3].y + 0.8 * s),
                    (tail_p[6].x, tail_p[6].y + 0.8 * s),
                    (tail_p[10].x, tail_p[10].y + 0.8 * s),
                    4.2 * s,
                    Color::from_rgba8(234, 238, 242, 220),
                    mask,
                );
            }

            // 4. Neat charcoal tabby wrist/leg bands on the fluffy snowshoe paws
            if roll < 0.35 && pose.sleep_blend < 0.55 {
                for &(sh, kn, pw, r) in leg_proj {
                    let mx = 0.5 * (kn.x + pw.x);
                    let my = 0.5 * (kn.y + pw.y);
                    let dx = pw.x - sh.x;
                    let dy = pw.y - sh.y;
                    let len = dx.hypot(dy).max(1.0);
                    let nx = -dy / len;
                    let ny = dx / len;
                    stroke_line_masked(
                        pixmap,
                        mx - nx * r * 0.65,
                        my - ny * r * 0.65,
                        mx + nx * r * 0.65,
                        my + ny * r * 0.65,
                        1.55 * s,
                        st,
                        mask,
                    );
                }
            }

            // 5. Tall dark lynx ear tips + fluffy white inner ear furnishings
            for ear in [ear_l_p, ear_r_p] {
                stroke_line_masked(
                    pixmap,
                    ear[2].x,
                    ear[2].y,
                    ear[3].x,
                    ear[3].y,
                    2.5 * s,
                    Color::from_rgba8(56, 60, 68, 255),
                    mask,
                );
                stroke_line_masked(
                    pixmap,
                    ear[0].x,
                    ear[0].y,
                    ear[2].x,
                    ear[2].y,
                    2.0 * s,
                    Color::from_rgba8(238, 240, 244, 215),
                    mask,
                );
            }

            // 6. Signature silver-tabby face: snowy muzzle/chin, classic charcoal "M" forehead, cheek stripes
            if let Some(muzzle) = head_pt(0.0, -0.34) {
                fill_ellipse_rot(pixmap, muzzle.x, muzzle.y + 0.6 * s, 6.2 * s, 4.4 * s, 0.0, fluff, mask);
            }
            for az in [-0.26_f32, 0.0, 0.26] {
                if let (Some(a), Some(b)) = (head_pt(az, 0.88), head_pt(az * 0.80, 0.36)) {
                    stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.75 * s, st, mask);
                }
            }
            for side in [-1.0_f32, 1.0] {
                for row in [-0.10_f32, -0.26] {
                    if let (Some(a), Some(b)) =
                        (head_pt(side * 0.58, row), head_pt(side * 0.98, row + 0.05))
                    {
                        stroke_line_masked(pixmap, a.x, a.y, b.x, b.y, 1.65 * s, st, mask);
                    }
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_subtle_rims(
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
    // from any viewing angle where the wrapped tail sits in front of or beside the curled torso!
    if pose.sleep_blend > 0.35 && pose.roll_blend < 0.25 {
        // Subtle rear-view foreground tail outline: when viewing the cat from behind and the tail
    // passes in front of the dark back/rump, trace delicate rim edges along the tail silhouette!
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

    // Subtle rear-view foreground tail outline: when viewing the cat from behind and the tail
    // passes in front of the dark back/rump, trace delicate rim edges along the tail silhouette!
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

fn draw_face(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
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

    // Raise eyes slightly during Meow so there is clean cute room for the wide fanged mouth below!
    let eye_el = if pose.mouth_open > 0.25 { 0.10 } else { 0.03 };
    for side in [-1.0_f32, 1.0_f32] {
        if let Some((ep, facing)) = project_on_head(side * 0.50, eye_el) {
            let foreshorten = facing.clamp(0.36, 1.0);
            let rx = 3.65 * s * foreshorten;
            let ry = 4.75 * s;
            let eye_tilt = if pose.roll_blend > 0.2 {
                -pose.head_pitch * pose.head_yaw.cos() * pose.roll_blend
            } else {
                pose.head_roll * 0.4
            };

            match pose.eye_mode {
                EyeMode::Open => {
                    if pal.is_ring_eye {
                        fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_fill, None);
                        stroke_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, 1.75 * s, pal.eye_ring);
                    } else {
                        fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_fill, None);
                        let px = ep.x + pose.eye_look.x * 1.15 * s * foreshorten;
                        let py = ep.y + pose.eye_look.y * 0.85 * s;
                        fill_ellipse_rot(
                            pixmap,
                            px,
                            py,
                            rx * 0.62,
                            ry * 0.72,
                            eye_tilt,
                            pal.eye_pupil,
                            None,
                        );
                        if coat == Coat::MaineCoon {
                            // Subtle dark charcoal eyeliner around olive-gold Maine Coon eyes!
                            stroke_ellipse_rot(
                                pixmap,
                                ep.x,
                                ep.y,
                                rx,
                                ry,
                                eye_tilt,
                                1.1 * s,
                                pal.eye_ring,
                            );
                        }
                    }
                }
                EyeMode::Drowsy(closeness) => {
                    let c = closeness.clamp(0.0, 1.0);
                    let lid_col = if pal.is_ring_eye { pal.eye_ring } else { pal.eye_pupil };
                    if pal.is_ring_eye {
                        fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_fill, None);
                        stroke_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, 1.75 * s, pal.eye_ring);
                    } else {
                        fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_fill, None);
                        fill_ellipse_rot(
                            pixmap,
                            ep.x,
                            ep.y + 0.3 * s,
                            rx * 0.62,
                            ry * 0.72,
                            eye_tilt,
                            pal.eye_pupil,
                            None,
                        );
                    }
                    // Heavy drooping upper eyelid covering top portion of the eye
                    let lid_y = ep.y - ry + (ry * 1.62) * c;
                    let pad = 2.6 * s;
                    let mut pb = PathBuilder::new();
                    pb.move_to(ep.x - rx - pad, ep.y - ry - pad);
                    pb.line_to(ep.x + rx + pad, ep.y - ry - pad);
                    pb.line_to(ep.x + rx + pad, lid_y);
                    pb.line_to(ep.x - rx - pad, lid_y);
                    pb.close();
                    if let Some(lid_path) = pb.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(pal.fur);
                        paint.anti_alias = true;
                        pixmap.fill_path(&lid_path, &paint, FillRule::Winding, Transform::identity(), body_mask);
                    }
                    let half_w = rx * (1.02 - (c - 0.5).abs() * 0.22).clamp(0.76, 1.04);
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - half_w, lid_y),
                        (ep.x, lid_y + c * 0.85 * s),
                        (ep.x + half_w, lid_y),
                        1.75 * s,
                        lid_col,
                        body_mask,
                    );
                }
                EyeMode::Blink | EyeMode::Sleep => {
                    let arc_col = if pal.is_ring_eye { pal.eye_ring } else { pal.eye_pupil };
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
                    // Plump, joyful curved golden "∩" dome arc matching the reference MEOW! screenshot!
                    let arc_col = if pal.is_ring_eye { pal.eye_ring } else { pal.eye_pupil };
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
                    let col = if pal.is_ring_eye { pal.eye_ring } else { pal.eye_pupil };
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

    // Cute tiny dark-outlined brick-rose nose on Maine Coon when mouth is closed
    if coat == Coat::MaineCoon && pose.mouth_open <= 0.12 {
        if let Some((np, facing)) = project_on_head(0.0, -0.22) {
            let f = facing.clamp(0.45, 1.0);
            fill_ellipse_rot(
                pixmap,
                np.x,
                np.y,
                2.0 * s * f,
                1.45 * s,
                0.0,
                Color::from_rgba8(78, 48, 46, 255),
                body_mask,
            );
        }
    }

    // Expressive D-shaped MEOW! mouth centered cleanly below & between the two eyes,
    // with deep crimson interior, pink tongue, and TWO sharp white triangular fangs
    // strictly clipped inside the mouth opening & head silhouette (ZERO glitches at any angle!)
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

                    // Soft salmon-pink tongue nestled at the bottom of the open mouth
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

                    // Two crisp, pointy white triangular fangs hanging cleanly from the upper lip!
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

fn draw_impact_burst(pixmap: &mut Pixmap, ip: Projected, cat_center: Projected, alpha: f32, s: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let outline = Color::from_rgba(0.96, 0.96, 0.95, a).unwrap();
    let gold = Color::from_rgba(0.96, 0.78, 0.22, a).unwrap();

    // Always fan radially AWAY from the cat's body!
    let dx = ip.x - cat_center.x;
    let dy = ip.y - cat_center.y;
    let base_ang = dy.atan2(dx);

    // 3 widely spaced, crisp short yellow impact dashes placed further outward away from the cat!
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

/// Draws a boiled hand-drawn `MEOW!` speech bubble above the cat's head.
fn draw_meow_bubble(pixmap: &mut Pixmap, head_p: Projected, alpha: f32, loud: bool, phase: f32, s: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a < 0.05 {
        return;
    }
    // 6fps hand-drawn "boil" jitter
    let boil_step = (phase * 6.0).floor();
    let jx = (boil_step * 12.7).sin() * 0.9 * s;
    let jy = (boil_step * 7.3).cos() * 0.9 * s;

    let bx = head_p.x + 15.0 * s + jx;
    let by = head_p.y - 46.0 * s + jy;
    let brx = (if loud { 24.0 } else { 18.0 }) * s;
    let bry = (if loud { 11.5 } else { 9.5 }) * s;

    let white = Color::from_rgba(0.98, 0.98, 0.97, a).unwrap();
    let ink = Color::from_rgba(0.10, 0.10, 0.12, a).unwrap();

    // Thought/speech tail bubbles cleanly above the ear tips
    fill_circle(pixmap, head_p.x + 6.0 * s, head_p.y - 29.0 * s, 2.1 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 6.0 * s, head_p.y - 29.0 * s, 2.1 * s, 2.1 * s, 0.0, 1.3 * s, ink);
    fill_circle(pixmap, head_p.x + 10.5 * s, head_p.y - 34.5 * s, 3.1 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 10.5 * s, head_p.y - 34.5 * s, 3.1 * s, 3.1 * s, 0.0, 1.35 * s, ink);

    // Main bubble
    fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.05, white, None);
    stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.05, 1.6 * s, ink);

    // Crisp vector letters: "MEOW!" (or "..." when muted/quiet)
    let w = 1.65 * s;
    if loud {
        let h = 4.6 * s;
        let top = by - h;
        let bot = by + h;
        let mid = by;
        let mut x = bx - 16.5 * s;

        // M
        stroke_line_masked(pixmap, x, bot, x, top, w, ink, None);
        stroke_line_masked(pixmap, x, top, x + 3.2 * s, mid + 0.8 * s, w, ink, None);
        stroke_line_masked(pixmap, x + 3.2 * s, mid + 0.8 * s, x + 6.4 * s, top, w, ink, None);
        stroke_line_masked(pixmap, x + 6.4 * s, top, x + 6.4 * s, bot, w, ink, None);
        x += 9.2 * s;

        // E
        stroke_line_masked(pixmap, x, top, x, bot, w, ink, None);
        stroke_line_masked(pixmap, x, top, x + 4.6 * s, top, w, ink, None);
        stroke_line_masked(pixmap, x, mid, x + 3.8 * s, mid, w, ink, None);
        stroke_line_masked(pixmap, x, bot, x + 4.6 * s, bot, w, ink, None);
        x += 7.5 * s;

        // O
        stroke_ellipse_rot(pixmap, x + 2.5 * s, mid, 2.7 * s, h * 0.92, 0.0, w, ink);
        x += 7.6 * s;

        // W
        stroke_line_masked(pixmap, x, top, x + 1.6 * s, bot, w, ink, None);
        stroke_line_masked(pixmap, x + 1.6 * s, bot, x + 3.4 * s, mid - 0.5 * s, w, ink, None);
        stroke_line_masked(pixmap, x + 3.4 * s, mid - 0.5 * s, x + 5.2 * s, bot, w, ink, None);
        stroke_line_masked(pixmap, x + 5.2 * s, bot, x + 6.8 * s, top, w, ink, None);
        x += 9.5 * s;

        // !
        stroke_line_masked(pixmap, x, top, x, bot - 2.6 * s, w, ink, None);
        fill_circle(pixmap, x, bot - 0.5 * s, 1.0 * s, ink);
    } else {
        // Soft muted "..."
        for i in -1..=1 {
            fill_circle(pixmap, bx + i as f32 * 5.2 * s, by, 1.6 * s, ink);
        }
    }
}

fn draw_fx(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    spine_p: &[Projected],
    leg_proj: &[(Projected, Projected, Projected, f32)],
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let head_p = project(pose.head, origin, s);

    // 1. Drag Yarn: curved red Bezier yarn thread + rotating red yarn ball!
    if let Some((offset, angle, alpha)) = pose.fx_yarn {
        let a = alpha.clamp(0.0, 1.0);
        let ball_x = origin.x + offset.x;
        let ball_y = origin.y + offset.y;
        let paw = leg_proj[0].2; // Front-left paw reaching toward yarn

        // Soft shadow under yarn ball
        let br = 11.5 * s;
        fill_ellipse_rot(
            pixmap,
            ball_x,
            ball_y + br * 0.72,
            br * 0.95,
            br * 0.36,
            0.0,
            Color::from_rgba(0.0, 0.0, 0.0, 0.14 * a).unwrap(),
            None,
        );

        // Dynamic curved red yarn thread connecting cat's paw to yarn ball
        let mid_x = (paw.x + ball_x) * 0.5;
        let mid_y = (paw.y + ball_y) * 0.5 + 10.0 * s;
        let thread_outline = Color::from_rgba(0.96, 0.96, 0.95, a * 0.9).unwrap();
        let thread_red = Color::from_rgba(0.86, 0.22, 0.22, a).unwrap();
        stroke_quad_masked(pixmap, (paw.x, paw.y), (mid_x, mid_y), (ball_x, ball_y), 3.15 * s, thread_outline, None);
        stroke_quad_masked(pixmap, (paw.x, paw.y), (mid_x, mid_y), (ball_x, ball_y), 2.1 * s, thread_red, None);

        // Yarn ball with fine white sticker border + rotating woven yarn strands
        let white = Color::from_rgba(0.96, 0.96, 0.95, a).unwrap();
        let red_main = Color::from_rgba(0.86, 0.23, 0.24, a).unwrap();
        let red_dark = Color::from_rgba(0.60, 0.11, 0.14, a).unwrap();
        let red_hi = Color::from_rgba(0.96, 0.46, 0.42, a * 0.8).unwrap();

        fill_circle(pixmap, ball_x, ball_y, br + 1.2 * s, white);
        fill_circle(pixmap, ball_x, ball_y, br, red_main);

        if let Some(ball_path) = PathBuilder::from_circle(ball_x, ball_y, br) {
            if let Some(mut ball_mask) = Mask::new(pixmap.width(), pixmap.height()) {
                ball_mask.fill_path(&ball_path, FillRule::Winding, true, Transform::identity());
                for k in 0..3 {
                    let th = angle + k as f32 * (PI / 3.0);
                    let (st, ct) = th.sin_cos();
                    let p0 = (ball_x - ct * br * 1.1, ball_y - st * br * 1.1);
                    let p2 = (ball_x + ct * br * 1.1, ball_y + st * br * 1.1);
                    let ctrl = (ball_x - st * br * 0.55, ball_y + ct * br * 0.55);
                    stroke_quad_masked(pixmap, p0, ctrl, p2, 1.65 * s, red_dark, Some(&ball_mask));

                    let ctrl2 = (ball_x + st * br * 0.45, ball_y - ct * br * 0.45);
                    stroke_quad_masked(pixmap, p0, ctrl2, p2, 1.2 * s, red_hi, Some(&ball_mask));
                }
            }
        }
    }

    // 2. Crisp Loading 8-Spoke Spinner squarely on the cat's 3D forehead (clipped cleanly inside head!)
    if pose.fx_loading > 0.05 {
        let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
        let el = 0.56_f32;
        let local_fh = Vec3::new(el.cos(), el.sin(), 0.0);
        let wd = local_fh
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let facing = wd.dot(view_dir);
        if facing > 0.08 {
            let fh_world = pose.head.add(Vec3::new(
                wd.x * pose.head_rx * 0.80,
                wd.y * pose.head_ry * 0.80,
                wd.z * pose.head_rx * 0.80,
            ));
            let fh_p = project(fh_world, origin, s);
            let cx = fh_p.x;
            let cy = fh_p.y;
            let fx_scale = facing.clamp(0.45, 1.0);
            let r0 = 2.2 * s;
            let r1 = 4.1 * s;
            let step_idx = (pose.fx_phase * 9.0) % 8.0;
            for i in 0..8 {
                let ang = i as f32 * (2.0 * PI / 8.0);
                let dist = ((step_idx - i as f32).rem_euclid(8.0)) / 8.0;
                let spoke_a = (1.0 - dist * 0.72) * pose.fx_loading;
                let x0 = cx + ang.cos() * r0 * fx_scale;
                let y0 = cy + ang.sin() * r0;
                let x1 = cx + ang.cos() * r1 * fx_scale;
                let y1 = cy + ang.sin() * r1;
                let fg = Color::from_rgba(0.97, 0.97, 0.96, spoke_a).unwrap();
                stroke_line_masked(pixmap, x0, y0, x1, y1, 1.95 * s, fg, body_mask);
            }
        }
    }

    // 3. Boiled Hand-Drawn MEOW! Bubble (Volume keys)
    if let Some((alpha, loud)) = pose.fx_meow {
        draw_meow_bubble(pixmap, head_p, alpha, loud, pose.fx_phase, s);
    }

    // 4. Radiating Purr Vibration Arcs (( )) when petted / gently shaken
    if pose.fx_purr > 0.05 {
        let pulse = 0.75 + 0.25 * (pose.fx_phase * 14.0).sin();
        let a = pose.fx_purr * pulse;
        let col = Color::from_rgba(0.32, 0.34, 0.40, a * 0.75).unwrap();
        let center_y = head_p.y + 8.0 * s;
        for side in [-1.0_f32, 1.0] {
            for ring in 0..2 {
                let dx = side * (25.0 + ring as f32 * 5.2 + (pose.fx_phase * 10.0).sin() * 1.2) * s;
                let h_arc = (6.5 + ring as f32 * 2.2) * s;
                stroke_quad_masked(
                    pixmap,
                    (head_p.x + dx - side * 1.8 * s, center_y - h_arc),
                    (head_p.x + dx + side * 2.4 * s, center_y),
                    (head_p.x + dx - side * 1.8 * s, center_y + h_arc),
                    1.65 * s,
                    col,
                    None,
                );
            }
        }
    }

    // 5. Floating Zzz when sleeping
    if pose.fx_zzz > 0.05 {
        for i in 0..3 {
            let cycle = (pose.fx_phase * 0.45 + i as f32 * 0.33) % 1.0;
            let alpha = (cycle * PI).sin() * pose.fx_zzz;
            if alpha < 0.05 {
                continue;
            }
            let zx = head_p.x + (14.0 + cycle * 20.0 + (cycle * 6.0).sin() * 3.0) * s;
            let zy = head_p.y - (18.0 + cycle * 28.0) * s;
            let sz = (4.5 + cycle * 3.2) * s;
            let c = Color::from_rgba(0.24, 0.30, 0.46, alpha).unwrap();
            let w = 2.0 * s;
            stroke_line_masked(pixmap, zx - sz * 0.5, zy - sz * 0.5, zx + sz * 0.5, zy - sz * 0.5, w, c, None);
            stroke_line_masked(pixmap, zx + sz * 0.5, zy - sz * 0.5, zx - sz * 0.5, zy + sz * 0.5, w, c, None);
            stroke_line_masked(pixmap, zx - sz * 0.5, zy + sz * 0.5, zx + sz * 0.5, zy + sz * 0.5, w, c, None);
        }
    }

    // 6. Floating Pink Hearts when purring
    if pose.fx_hearts > 0.05 {
        for i in 0..3 {
            let cycle = (pose.fx_phase * 0.85 + i as f32 * 0.33) % 1.0;
            let alpha = (cycle * PI).sin() * pose.fx_hearts;
            let hx = head_p.x + ((i as f32 - 1.0) * 16.0 + (cycle * 5.0).sin() * 4.0) * s;
            let hy = head_p.y - (24.0 + cycle * 24.0) * s;
            let hs = (3.8 + cycle * 1.4) * s;
            let hc = Color::from_rgba(0.95, 0.36, 0.54, alpha).unwrap();
            fill_circle(pixmap, hx - hs * 0.45, hy - hs * 0.2, hs * 0.55, hc);
            fill_circle(pixmap, hx + hs * 0.45, hy - hs * 0.2, hs * 0.55, hc);
            let mut pb = PathBuilder::new();
            pb.move_to(hx - hs * 0.95, hy - hs * 0.05);
            pb.line_to(hx + hs * 0.95, hy - hs * 0.05);
            pb.line_to(hx, hy + hs * 1.1);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(hc);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    // 7. Orbiting Golden Stars when dizzy
    if pose.fx_stars > 0.05 {
        for i in 0..3 {
            let ang = pose.fx_phase * 5.2 + i as f32 * (2.0 * PI / 3.0);
            let sx = head_p.x + ang.cos() * 21.0 * s;
            let sy = head_p.y - 20.0 * s + ang.sin() * 6.0 * s;
            let sr = 3.6 * s;
            let sc = Color::from_rgba(0.98, 0.80, 0.22, pose.fx_stars).unwrap();
            stroke_line_masked(pixmap, sx - sr, sy, sx + sr, sy, 2.0 * s, sc, None);
            stroke_line_masked(pixmap, sx, sy - sr, sx, sy + sr, 2.0 * s, sc, None);
            stroke_line_masked(pixmap, sx - sr * 0.65, sy - sr * 0.65, sx + sr * 0.65, sy + sr * 0.65, 1.5 * s, sc, None);
            stroke_line_masked(pixmap, sx - sr * 0.65, sy + sr * 0.65, sx + sr * 0.65, sy - sr * 0.65, 1.5 * s, sc, None);
        }
    }

    // 8. Pill-Shaped Golden Impact Dashes fanning strictly AWAY from the cat!
    let cat_center = spine_p[2];
    if let Some((imp_world, alpha)) = pose.fx_impact_l {
        draw_impact_burst(pixmap, project(imp_world, origin, s), cat_center, alpha, s);
    }
    if let Some((imp_world, alpha)) = pose.fx_impact_r {
        draw_impact_burst(pixmap, project(imp_world, origin, s), cat_center, alpha, s);
    }
}

/// Renders the precision cursor indicator dot in the exact same 2.5D die-cut sticker style
/// as the cat (soft ground shadow + fine coat-matched sticker border + coat fur & markings).
pub fn render_cursor_dot(size: u32, coat: Coat) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;
    let pal = palette_for(coat);

    // 1. Soft multi-layered ambient ground shadow underneath the dot (matches the cat's shadow)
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

    // 2. Fine die-cut sticker outline (matches the cat's crisp halved sticker border!)
    let r_core = 4.0 * s;
    let r_border = r_core + 1.45 * s;
    fill_circle(&mut pm, c, c, r_border, pal.sticker);

    // 3. Solid coat-colored core + clipped markings/rim matching the selected cat coat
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
                        fill_ellipse_rot(
                            &mut pm,
                            c - 2.1 * s,
                            c - 1.8 * s,
                            2.5 * s,
                            2.1 * s,
                            -0.3,
                            patch,
                            Some(&mask),
                        );
                    }
                    if let Some(orange) = pal.stripe {
                        fill_ellipse_rot(
                            &mut pm,
                            c + 2.1 * s,
                            c + 1.6 * s,
                            2.5 * s,
                            2.1 * s,
                            0.3,
                            orange,
                            Some(&mask),
                        );
                    }
                }
                Coat::MaineCoon => {
                    if let Some(fluff) = pal.patch {
                        fill_ellipse_rot(
                            &mut pm,
                            c,
                            c + 2.4 * s,
                            3.6 * s,
                            2.2 * s,
                            0.0,
                            fluff,
                            Some(&mask),
                        );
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
                    // Subtle curved inner depth rim just like the cat silhouette (1/3 thinner)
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

/// Renders a crisp 32x32 procedural black-cat head icon for the Windows system tray.
pub fn render_tray_icon(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let s = size as f32 / 32.0;

    let white = Color::from_rgba8(246, 246, 243, 255);
    let black = Color::from_rgba8(14, 14, 18, 255);
    let gold = Color::from_rgba8(244, 194, 56, 255);

    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(16.0 * s + side * 3.0 * s, 12.0 * s);
            pb.line_to(16.0 * s + side * 11.2 * s, 3.0 * s - pad * 0.4);
            pb.line_to(16.0 * s + side * 11.8 * s, 16.5 * s);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(col);
                paint.anti_alias = true;
                if pad > 0.0 {
                    let st = Stroke {
                        width: pad * 2.0,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
                }
                pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    };

    draw_ears(&mut pm, 2.0 * s, white);
    fill_ellipse_rot(&mut pm, 16.0 * s, 19.0 * s, 13.5 * s, 11.2 * s, 0.0, white, None);

    draw_ears(&mut pm, 0.0, black);
    fill_ellipse_rot(&mut pm, 16.0 * s, 19.0 * s, 11.5 * s, 9.4 * s, 0.0, black, None);

    stroke_ellipse_rot(&mut pm, 11.5 * s, 19.2 * s, 2.5 * s, 3.1 * s, 0.0, 1.45 * s, gold);
    stroke_ellipse_rot(&mut pm, 20.5 * s, 19.2 * s, 2.5 * s, 3.1 * s, 0.0, 1.45 * s, gold);

    pm
}

pub fn rgba_to_bgra(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::cat::{CatController, PawSide, SCALE_LARGE, SCALE_XL};

    const SIZE: u32 = 320;

    fn out_dir() -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snap(ctrl: &CatController, name: &str) {
        let mut pm = Pixmap::new(SIZE, SIZE).unwrap();
        let pose = ctrl.evaluate_pose();
        render_cat(&mut pm, &pose, ctrl.coat, ctrl.scale, ctrl.show_bones);
        let mut bg = Pixmap::new(SIZE, SIZE).unwrap();
        bg.fill(Color::from_rgba8(210, 214, 222, 255));
        bg.draw_pixmap(
            0,
            0,
            pm.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let opaque = pm.data().chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(opaque > 500, "{name}: almost nothing rendered ({opaque} px)");
        bg.save_png(out_dir().join(format!("{name}.png"))).unwrap();
    }

    fn step(ctrl: &mut CatController, secs: f32) {
        let n = (secs / 0.016).ceil() as usize;
        for _ in 0..n {
            ctrl.update(0.016);
        }
    }

    #[test]
    fn render_all_states() {
        let start = Vec2::new(500.0, 500.0);
        for coat in [Coat::Black, Coat::Orange] {
            let tag = format!("{coat:?}").to_lowercase();
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;

            step(&mut c, 0.7);
            snap(&c, &format!("v4_{tag}_01_idle"));

            // Big Left Paw Swat at peak strike
            c.on_click(PawSide::Left);
            step(&mut c, 0.17);
            snap(&c, &format!("v4_{tag}_02_paw_left"));
            step(&mut c, 0.4);

            // Big Both Paws Swat at peak strike
            c.on_click(PawSide::Both);
            step(&mut c, 0.21);
            snap(&c, &format!("v4_{tag}_03_paw_both"));
            step(&mut c, 0.5);

            // Drag Yarn
            c.on_left_down();
            for i in 1..=12 {
                c.on_mouse_move(c.cursor.add(Vec2::new(6.0, 1.5)));
                step(&mut c, 0.016);
                let _ = i;
            }
            snap(&c, &format!("v4_{tag}_04_drag_yarn"));
            c.on_left_up();
            step(&mut c, 0.5);

            // Loading Spinner
            c.set_system_loading(true);
            step(&mut c, 0.5);
            snap(&c, &format!("v4_{tag}_05_loading"));
            c.set_system_loading(false);
            step(&mut c, 0.3);

            // Volume Key -> Meow + MEOW! bubble
            c.on_volume_key(true);
            step(&mut c, 0.45);
            snap(&c, &format!("v4_{tag}_06_meow"));
            step(&mut c, 0.9);

            // Shake Gently -> Purr + hearts + purr arcs (circular trot!)
            c.state = crate::cat::CatState::Purr { timer: 0.0, duration: 2.6, base_yaw: c.yaw };
            step(&mut c, 0.9);
            snap(&c, &format!("v4_{tag}_07_purr"));
            step(&mut c, 1.9);

            // Shake Hard -> Dizzy + stars (circular tail-chase -> flop!)
            c.state = crate::cat::CatState::Dizzy { timer: 0.0, duration: 3.4, base_yaw: c.yaw };
            step(&mut c, 2.0);
            snap(&c, &format!("v4_{tag}_08_dizzy"));
            step(&mut c, 1.6);

            // XL Size Idle check (verify zero clipping!)
            c.scale = SCALE_XL;
            step(&mut c, 0.5);
            snap(&c, &format!("v4_{tag}_09_xl"));
        }

        // Verification Strip A: 8-frame side-profile Walk cycle (inspect rear feet & wider/shorter ears)
        for coat in [Coat::Orange, Coat::Black] {
            let tag = format!("{coat:?}").to_lowercase();
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;
            c.yaw = 0.0;
            for f in 0..8 {
                c.on_mouse_move(c.cursor.add(Vec2::new(14.0, 0.0)));
                step(&mut c, 0.08);
                snap(&c, &format!("v5_walk_{tag}_{f:02}"));
            }
        }

        // Verification Strip B: 8-frame Roll entry/spin/exit (clean + Show bones to verify in-plane belly curl!)
        for &bones in &[false, true] {
            let tag = if bones { "bones" } else { "black" };
            let mut c = CatController::new(start);
            c.coat = Coat::Black;
            c.scale = SCALE_LARGE;
            c.show_bones = bones;
            c.yaw = PI;
            c.head_yaw_rel = 0.0;
            c.on_wheel(-120);
            for f in 0..8 {
                step(&mut c, 0.105);
                snap(&c, &format!("v5_roll_{tag}_{f:02}"));
            }
        }

        // Verification Strip C: Purr circular trot (4 angles) + Meow mouth (2 angles) + Faint shadow dot
        let mut c = CatController::new(start);
        c.coat = Coat::Black;
        c.scale = SCALE_LARGE;
        c.state = crate::cat::CatState::Purr { timer: 0.0, duration: 2.6, base_yaw: 0.4 };
        for f in 0..4 {
            step(&mut c, 0.55);
            snap(&c, &format!("v5_purr_circle_{f:02}"));
        }
        // Cat-styled sticker cursor dot check for all 4 coats on BOTH light & dark backgrounds!
        let mut bg = Pixmap::new(256, 128).unwrap();
        bg.fill(Color::from_rgba8(240, 242, 245, 255));
        if let Some(dark_rect) = tiny_skia::Rect::from_xywh(0.0, 64.0, 256.0, 64.0) {
            let mut dp = Paint::default();
            dp.set_color(Color::from_rgba8(24, 26, 32, 255));
            bg.fill_rect(dark_rect, &dp, Transform::identity(), None);
        }
        for (i, coat) in [Coat::Black, Coat::Orange, Coat::White, Coat::Calico]
            .iter()
            .enumerate()
        {
            let dot_pm = render_cursor_dot(24, *coat);
            let x = (i as i32) * 64 + 20;
            bg.draw_pixmap(x, 20, dot_pm.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            bg.draw_pixmap(x, 84, dot_pm.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
        bg.save_png(out_dir().join("v18_dot_coats.png")).unwrap();
        // Verification Strip D: 8-frame side-profile Brisk Trot (快走) & softer plush tail
        for coat in [Coat::Orange, Coat::Black] {
            let tag = format!("{coat:?}").to_lowercase();
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;
            c.yaw = 0.0;
            // Drive steadily at ~320 px/s (squarely in the new Trot band: 210..520 px/s!)
            for _ in 0..16 {
                c.on_mouse_move(c.cursor.add(Vec2::new(5.5, 0.0)));
                step(&mut c, 0.016);
            }
            for f in 0..8 {
                for _ in 0..4 {
                    c.on_mouse_move(c.cursor.add(Vec2::new(5.5, 0.0)));
                    step(&mut c, 0.016);
                }
                snap(&c, &format!("v6_trot_{tag}_{f:02}"));
            }
        }

        // Verification Strip E: Big Wide-Slap Paw Swats (front view like user's screenshot + side view!)
        for &(side, yaw, coat, prefix) in &[
            (PawSide::Left, PI * 0.5, Coat::Black, "v10_paw_front_l"),
            (PawSide::Both, PI * 0.5, Coat::Black, "v10_paw_front_b"),
            (PawSide::Left, 0.0_f32, Coat::Orange, "v10_paw_side_l"),
        ] {
            let mut c = CatController::new(start);
            c.coat = coat;
            c.scale = SCALE_LARGE;
            c.yaw = yaw;
            c.cursor = c.pos.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
            c.on_click(side);
            for f in 0..6 {
                step(&mut c, 0.095);
                snap(&c, &format!("{prefix}_{f:02}"));
            }
        }

        // Verification Strip F: 3/4-view Black Cat Walk (exact angle of user's screenshot!) with & without Show Bones!
        for &bones in &[false, true] {
            let prefix = if bones { "v11_34_bones" } else { "v11_34_clean" };
            let mut c = CatController::new(start);
            c.coat = Coat::Black;
            c.scale = SCALE_LARGE;
            c.show_bones = bones;
            c.yaw = 2.35;
            for _ in 0..8 {
                c.on_mouse_move(c.cursor.add(Vec2::new(-3.0, 3.0)));
                step(&mut c, 0.016);
            }
            for f in 0..6 {
                for _ in 0..4 {
                    c.on_mouse_move(c.cursor.add(Vec2::new(-3.0, 3.0)));
                    step(&mut c, 0.016);
                }
                snap(&c, &format!("{prefix}_{f:02}"));
            }
        }

        // Verification Strip G: 12-frame side-profile Run (facing LEFT, matching user's uploaded Run strip!)
        for &bones in &[false, true] {
            let prefix = if bones { "v14_run_bones" } else { "v14_run_clean" };
            let mut c = CatController::new(start);
            c.coat = Coat::Black;
            c.scale = SCALE_LARGE;
            c.show_bones = bones;
            c.yaw = PI;
            // Ramp cleanly into Run (> 550 px/s) facing left
            for _ in 0..22 {
                c.on_mouse_move(c.cursor.add(Vec2::new(-12.0, 0.0)));
                step(&mut c, 0.016);
            }
            for f in 0..12 {
                c.on_mouse_move(c.cursor.add(Vec2::new(-12.0, 0.0)));
                step(&mut c, 0.018);
                snap(&c, &format!("{prefix}_{f:02}"));
            }
        }

        // Verification Strip H: MEOW! (front, 3/4, side) + Lazy Free-Swaying Tail over 6 seconds!
        for &(yaw, name) in &[
            (PI * 0.5, "v16_meow_front"),
            (PI * 0.32, "v16_meow_34"),
            (0.0_f32, "v16_meow_side"),
        ] {
            let mut c = CatController::new(start);
            c.coat = Coat::Black;
            c.scale = SCALE_LARGE;
            c.yaw = yaw;
            c.on_volume_key(true);
            step(&mut c, 0.45);
            snap(&c, name);
        }

        let mut tc = CatController::new(start);
        tc.coat = Coat::Black;
        tc.scale = SCALE_LARGE;
        tc.yaw = 0.0;
        for f in 0..6 {
            tc.on_mouse_move(tc.cursor.add(Vec2::new(if f % 2 == 0 { 6.0 } else { -6.0 }, 0.0)));
            step(&mut tc, 0.95);
            snap(&tc, &format!("v16_lazy_tail_{f:02}"));
        }

        // Verification Strip I: Full Going-to-Sleep Sequence (Sit -> Sphinx LieDown -> Drowsy -> Curled Sleep)
        let mut seq_sheet = Pixmap::new(1280, 260).unwrap();
        seq_sheet.fill(Color::from_rgba8(232, 235, 240, 255));
        let mut sc = CatController::new(start);
        sc.coat = Coat::Black;
        sc.scale = SCALE_LARGE;
        sc.yaw = 2.35; // Front-left 3/4 matching video!
        sc.pos = start;
        sc.cursor = start.add(Vec2::new(sc.yaw.cos() * 44.0, sc.yaw.sin() * 44.0));
        let sample_times = [0.6_f32, 1.8, 2.22, 2.85, 3.25, 3.55, 3.85, 4.8];
        let mut prev_t = 0.0_f32;
        for (idx, &target_t) in sample_times.iter().enumerate() {
            step(&mut sc, target_t - prev_t);
            prev_t = target_t;
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = sc.evaluate_pose();
            render_cat(&mut tile, &pose, sc.coat, sc.scale, false);
            seq_sheet.draw_pixmap(
                (idx as i32) * 160 - 80,
                -40,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        seq_sheet.save_png(out_dir().join("v19_sleep_sequence.png")).unwrap();

        // Motionless sleeping tail check (2 timestamps 2.5s apart)
        let sleep_pose_a = sc.evaluate_pose();
        step(&mut sc, 2.5);
        let sleep_pose_b = sc.evaluate_pose();
        let max_tail_drift = sleep_pose_a
            .tail
            .iter()
            .zip(sleep_pose_b.tail.iter())
            .map(|(a, b)| a.sub(*b).len())
            .fold(0.0_f32, f32::max);
        assert!(
            max_tail_drift < 0.05,
            "Sleeping tail should stay still, but drifted by {max_tail_drift:.3}"
        );

        // Verification Strip J: 8-Angle 360° Sleeping Showcase (0°, 45°, 90°, 135°, 180°, 225°, 270°, 315°)
        let mut ang_sheet = Pixmap::new(1280, 260).unwrap();
        ang_sheet.fill(Color::from_rgba8(232, 235, 240, 255));
        for i in 0..8 {
            let yaw = i as f32 * (PI * 0.25);
            let mut ac = CatController::new(start);
            ac.coat = Coat::Black;
            ac.scale = SCALE_LARGE;
            ac.yaw = yaw;
            ac.pos = start;
            ac.cursor = start.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
            step(&mut ac, 5.2);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = ac.evaluate_pose();
            render_cat(&mut tile, &pose, ac.coat, ac.scale, false);
            ang_sheet.draw_pixmap(
                (i as i32) * 160 - 80,
                -40,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        ang_sheet.save_png(out_dir().join("v19_sleep_8angles.png")).unwrap();

        // Combined Demo Verification Sheet:
        // Row 1: Sleep transition sequence (8 beats)
        // Row 2: 8 angles of sleeping cat (0°..315°)
        // Row 3: 4 coats closeup (showing the 1/3 thinner grey shadow rim + cat-styled cursor dots)
        let mut demo = Pixmap::new(1280, 760).unwrap();
        demo.fill(Color::from_rgba8(236, 239, 244, 255));
        demo.draw_pixmap(0, 0, seq_sheet.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        demo.draw_pixmap(0, 250, ang_sheet.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);

        // Row 3: Large closeup of Black Walk, Black Sit, White Meow, Calico Sleep + 4 dots
        let row3_configs: [(Coat, &str); 4] = [
            (Coat::Black, "walk"),
            (Coat::Black, "sit"),
            (Coat::Orange, "run"),
            (Coat::Black, "sleep_big"),
        ];
        for (idx, &(coat, kind)) in row3_configs.iter().enumerate() {
            let mut rc = CatController::new(start);
            rc.coat = coat;
            rc.scale = SCALE_XL;
            match kind {
                "walk" => {
                    rc.yaw = 2.35;
                    for _ in 0..14 {
                        rc.on_mouse_move(rc.cursor.add(Vec2::new(-3.0, 3.0)));
                        step(&mut rc, 0.016);
                    }
                }
                "sit" => {
                    rc.yaw = 0.65;
                    rc.pos = start;
                    rc.cursor = start.add(Vec2::new(rc.yaw.cos() * 44.0, rc.yaw.sin() * 44.0));
                    step(&mut rc, 1.8);
                }
                "run" => {
                    rc.yaw = 0.0;
                    for _ in 0..24 {
                        rc.on_mouse_move(rc.cursor.add(Vec2::new(12.0, 0.0)));
                        step(&mut rc, 0.016);
                    }
                }
                "sleep_big" => {
                    rc.yaw = 0.55;
                    rc.pos = start;
                    rc.cursor = start.add(Vec2::new(rc.yaw.cos() * 44.0, rc.yaw.sin() * 44.0));
                    step(&mut rc, 5.2);
                }
                _ => {}
            }
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = rc.evaluate_pose();
            render_cat(&mut tile, &pose, rc.coat, rc.scale, false);
            demo.draw_pixmap(
                (idx as i32) * 255 - 10,
                475,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        // Place the 4 cat-styled cursor dots (light + dark strip) on the right side of Row 3
        demo.draw_pixmap(1015, 570, bg.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        demo.save_png(out_dir().join("v20_demo_verify.png")).unwrap();

        // Verification Strip K: WakeStretch (groggy wake -> bowing cat stretch -> stand) + Smooth Roll + Rear Tail Rim!
        let mut upg = Pixmap::new(1280, 520).unwrap();
        upg.fill(Color::from_rgba8(234, 237, 242, 255));
        // Row 1: WakeUp & Stretch sequence (6 frames) + Rear-view standing & walking (2 frames)
        let mut wc = CatController::new(start);
        wc.coat = Coat::Black;
        wc.scale = SCALE_LARGE;
        wc.yaw = 2.35;
        wc.pos = start;
        wc.cursor = start.add(Vec2::new(wc.yaw.cos() * 44.0, wc.yaw.sin() * 44.0));
        step(&mut wc, 5.0);
        // Trigger gentle wake-up stretch!
        wc.on_mouse_move(wc.cursor.add(Vec2::new(14.0, 0.0)));
        let wake_dts = [0.15_f32, 0.30, 0.25, 0.25, 0.25, 0.30];
        for (idx, &dt_step) in wake_dts.iter().enumerate() {
            step(&mut wc, dt_step);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = wc.evaluate_pose();
            render_cat(&mut tile, &pose, wc.coat, wc.scale, false);
            upg.draw_pixmap((idx as i32) * 160 - 80, -40, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
        // Rear-view check (yaw = -PI/2 facing straight away + -2.2 back-left) to inspect foreground tail rim!
        for (k, &yaw) in [-PI * 0.5, -2.2].iter().enumerate() {
            let mut bc = CatController::new(start);
            bc.coat = Coat::Black;
            bc.scale = SCALE_LARGE;
            bc.yaw = yaw;
            bc.pos = start;
            bc.cursor = start.add(Vec2::new(yaw.cos() * 44.0, yaw.sin() * 44.0));
            step(&mut bc, 0.5);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = bc.evaluate_pose();
            render_cat(&mut tile, &pose, bc.coat, bc.scale, false);
            upg.draw_pixmap(((6 + k) as i32) * 160 - 80, -40, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
        // Row 2: Smooth Scroll Roll (8 tightly spaced frames showing pre-curl -> roll -> smooth unfurl!)
        let mut rc = CatController::new(start);
        rc.coat = Coat::Black;
        rc.scale = SCALE_LARGE;
        rc.yaw = PI;
        rc.pos = start;
        rc.cursor = start.add(Vec2::new(-44.0, 0.0));
        rc.on_wheel(-120);
        for f in 0..8 {
            step(&mut rc, 0.115);
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = rc.evaluate_pose();
            render_cat(&mut tile, &pose, rc.coat, rc.scale, false);
            upg.draw_pixmap((f as i32) * 160 - 80, 210, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
        upg.save_png(out_dir().join("v21_upgrades_verify.png")).unwrap();

        // Verification Strip L: Real high-Hz 1.2px mouse wake -> WakeStretch + Real orbiting cursor -> Pivot Steps!
        let mut real_wake = CatController::new(start);
        real_wake.coat = Coat::Black;
        real_wake.scale = SCALE_LARGE;
        real_wake.yaw = 2.35;
        real_wake.pos = start;
        real_wake.cursor = start.add(Vec2::new(real_wake.yaw.cos() * 44.0, real_wake.yaw.sin() * 44.0));
        step(&mut real_wake, 5.2);
        // Simulate 15 tiny 1.2px Windows WH_MOUSE_LL events (just like a real mouse!)
        for _ in 0..15 {
            real_wake.on_mouse_move(real_wake.cursor.add(Vec2::new(1.2, 0.0)));
            real_wake.update(0.008);
        }
        assert!(
            matches!(real_wake.state, crate::cat::CatState::WakeStretch { .. }),
            "Real 1.2px mouse moves failed to trigger WakeStretch! state = {:?}",
            real_wake.state
        );

        let mut piv = CatController::new(start);
        piv.coat = Coat::Black;
        piv.scale = SCALE_LARGE;
        piv.yaw = 0.2;
        piv.pos = start;
        piv.cursor = start.add(Vec2::new(0.2_f32.cos() * 45.0, 0.2_f32.sin() * 45.0));
        step(&mut piv, 0.2);
        let mut piv_sheet = Pixmap::new(960, 260).unwrap();
        piv_sheet.fill(Color::from_rgba8(234, 237, 242, 255));
        let mut max_paw_y = 0.0_f32;
        for f in 0..6 {
            for k in 0..4 {
                let ang = 0.2 + ((f * 4 + k + 1) as f32) * 0.14;
                piv.on_mouse_move(start.add(Vec2::new(ang.cos() * 45.0, ang.sin() * 45.0)));
                piv.update(0.016);
                let pose = piv.evaluate_pose();
                for leg in &pose.legs {
                    max_paw_y = max_paw_y.max(leg.paw.y);
                }
            }
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = piv.evaluate_pose();
            render_cat(&mut tile, &pose, piv.coat, piv.scale, false);
            piv_sheet.draw_pixmap((f as i32) * 160 - 80, -40, tile.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
        assert!(
            max_paw_y > 7.5,
            "Pivot stepping paw lift too small ({max_paw_y:.2}), paws looked frozen!"
        );
        piv_sheet.save_png(out_dir().join("v22_pivot_steps.png")).unwrap();

        // Regression Test: micro mouse move -> cat MUST stop pivoting and transition cleanly to Sit!
        let mut micro = CatController::new(start);
        micro.yaw = 0.2;
        micro.pos = start;
        micro.cursor = start.add(Vec2::new(0.2_f32.cos() * 45.0, 0.2_f32.sin() * 45.0));
        step(&mut micro, 0.2);
        // Tiny nudge off-axis so cat turns slightly then stops
        micro.on_mouse_move(start.add(Vec2::new(0.55_f32.cos() * 45.0, 0.55_f32.sin() * 45.0)));
        step(&mut micro, 2.0);
        assert!(
            matches!(micro.state, crate::cat::CatState::Sit | crate::cat::CatState::LieDown),
            "Cat marched in place endlessly after micro mouse move! state = {:?}",
            micro.state
        );

        // Visual Verification N: Modern Rounded Popover Settings Panel (ZhTw & En side-by-side!)
        let mut panel_demo = Pixmap::new(crate::panel::PANEL_W * 2 + 40, crate::panel::PANEL_H + 32).unwrap();
        panel_demo.fill(Color::from_rgba8(226, 232, 240, 255));
        for (idx, (lang, coat, scale)) in [
            (crate::panel::Lang::ZhTw, Coat::MaineCoon, 1.28_f32),
            (crate::panel::Lang::En, Coat::Black, 1.05_f32),
        ]
        .iter()
        .enumerate()
        {
            let mut ppm = Pixmap::new(crate::panel::PANEL_W, crate::panel::PANEL_H).unwrap();
            let pst = crate::panel::PanelState {
                lang: *lang,
                coat: *coat,
                scale: *scale,
                paused: false,
                show_dot: true,
                manual_load: false,
                show_bones: false,
                hover: crate::panel::PanelTarget::SizeSlider,
                dragging_slider: false,
            };
            crate::panel::render_panel(&mut ppm, &pst);
            panel_demo.draw_pixmap(
                14 + (idx as i32) * (crate::panel::PANEL_W as i32 + 12),
                16,
                ppm.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        panel_demo.save_png(out_dir().join("v24_panel_ui.png")).unwrap();

        // Verification Strip M: Maine Coon (Silver Tabby) Showcase — 5 poses + matching cursor dot!
        let mut mc_sheet = Pixmap::new(1120, 320).unwrap();
        mc_sheet.fill(Color::from_rgba8(236, 239, 244, 255));
        let mc_modes = ["idle34", "walk", "run", "meow", "sleep"];
        for (idx, &mode) in mc_modes.iter().enumerate() {
            let mut mc = CatController::new(start);
            mc.coat = Coat::MaineCoon;
            mc.scale = SCALE_LARGE;
            match mode {
                "idle34" => {
                    mc.yaw = 0.68;
                    mc.pos = start;
                    mc.cursor = start.add(Vec2::new(mc.yaw.cos() * 44.0, mc.yaw.sin() * 44.0));
                    step(&mut mc, 0.4);
                }
                "walk" => {
                    mc.yaw = 0.0;
                    for _ in 0..14 {
                        mc.on_mouse_move(mc.cursor.add(Vec2::new(5.0, 0.0)));
                        step(&mut mc, 0.016);
                    }
                }
                "run" => {
                    mc.yaw = PI;
                    for _ in 0..24 {
                        mc.on_mouse_move(mc.cursor.add(Vec2::new(-12.0, 0.0)));
                        step(&mut mc, 0.016);
                    }
                }
                "meow" => {
                    mc.yaw = PI * 0.5;
                    mc.pos = start;
                    mc.cursor = start.add(Vec2::new(0.0, 44.0));
                    mc.on_volume_key(true);
                    step(&mut mc, 0.42);
                }
                "sleep" => {
                    mc.yaw = 0.55;
                    mc.pos = start;
                    mc.cursor = start.add(Vec2::new(mc.yaw.cos() * 44.0, mc.yaw.sin() * 44.0));
                    step(&mut mc, 5.2);
                }
                _ => {}
            }
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = mc.evaluate_pose();
            render_cat(&mut tile, &pose, mc.coat, mc.scale, false);
            mc_sheet.draw_pixmap(
                (idx as i32) * 210 - 20,
                0,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        // Add Maine Coon cursor dot on light & dark swatch in bottom-right corner
        let mc_dot = render_cursor_dot(24, Coat::MaineCoon);
        if let Some(dr) = tiny_skia::Rect::from_xywh(1040.0, 260.0, 64.0, 48.0) {
            let mut dp = Paint::default();
            dp.set_color(Color::from_rgba8(24, 26, 32, 255));
            mc_sheet.fill_rect(dr, &dp, Transform::identity(), None);
        }
        mc_sheet.draw_pixmap(1060, 212, mc_dot.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        mc_sheet.draw_pixmap(1060, 272, mc_dot.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        mc_sheet.save_png(out_dir().join("v23_maine_coon_showcase.png")).unwrap();

        // Generate clean 5-coat showcase banner for README (assets/preview.png)
        let mut banner = Pixmap::new(1240, 320).unwrap();
        banner.fill(Color::from_rgba8(240, 242, 246, 255));
        let card_configs: [(Coat, &str); 5] = [
            (Coat::Black, "swat"),
            (Coat::Orange, "run"),
            (Coat::White, "meow"),
            (Coat::Calico, "sleep"),
            (Coat::MaineCoon, "idle34"),
        ];
        for (idx, &(coat, mode)) in card_configs.iter().enumerate() {
            let mut cc = CatController::new(start);
            cc.coat = coat;
            cc.scale = SCALE_LARGE;
            match mode {
                "swat" => {
                    cc.yaw = PI * 0.42;
                    cc.cursor = cc.pos.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                    cc.on_click(PawSide::Left);
                    step(&mut cc, 0.30);
                }
                "run" => {
                    cc.yaw = 0.0;
                    for _ in 0..26 {
                        cc.on_mouse_move(cc.cursor.add(Vec2::new(12.0, 0.0)));
                        step(&mut cc, 0.016);
                    }
                }
                "meow" => {
                    cc.yaw = PI * 0.5;
                    cc.on_volume_key(true);
                    step(&mut cc, 0.42);
                }
                "sleep" => {
                    cc.yaw = 0.55;
                    cc.pos = start;
                    cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                    step(&mut cc, 5.2);
                }
                "idle34" => {
                    cc.yaw = 0.68;
                    cc.pos = start;
                    cc.cursor = start.add(Vec2::new(cc.yaw.cos() * 44.0, cc.yaw.sin() * 44.0));
                    step(&mut cc, 0.4);
                }
                _ => {}
            }
            let mut tile = Pixmap::new(SIZE, SIZE).unwrap();
            let pose = cc.evaluate_pose();
            render_cat(&mut tile, &pose, cc.coat, cc.scale, false);
            let x_off = (idx as i32) * 235 - 15;
            banner.draw_pixmap(
                x_off,
                0,
                tile.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        std::fs::create_dir_all(&assets_dir).unwrap();
        banner.save_png(assets_dir.join("preview.png")).unwrap();
    }
}

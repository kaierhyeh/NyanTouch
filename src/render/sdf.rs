use std::collections::HashMap;
use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Clone, Copy)]
pub(super) struct TaperCapsule {
    pub ax: f32,
    pub ay: f32,
    pub ra: f32,
    pub bx: f32,
    pub by: f32,
    pub rb: f32,
}

impl TaperCapsule {
    #[inline]
    pub fn dist(&self, px: f32, py: f32) -> f32 {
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
pub(super) struct EllipsePrim {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
}

impl EllipsePrim {
    #[inline]
    pub fn dist(&self, px: f32, py: f32) -> f32 {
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
pub(super) fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-4 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

pub(super) fn marching_squares_path(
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

pub(super) fn fill_circle(pm: &mut Pixmap, x: f32, y: f32, r: f32, color: Color) {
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

pub(super) fn fill_ellipse_rot(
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

pub(super) fn stroke_ellipse_rot(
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

pub(super) fn stroke_line_masked(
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

pub(super) fn stroke_quad_masked(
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

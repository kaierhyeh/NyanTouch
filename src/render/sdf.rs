use std::collections::HashMap;
use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Clone, Copy)]
pub(crate) struct TaperCapsule {
    pub ax: f32,
    pub ay: f32,
    pub ra: f32,
    pub bx: f32,
    pub by: f32,
    pub rb: f32,
}

impl TaperCapsule {
    /// Ultra-fast exact lower bound (`<= self.dist(px, py)`) using L∞ box distance (zero `sqrt`).
    #[inline]
    pub fn dist_lb(&self, px: f32, py: f32) -> f32 {
        let min_x = self.ax.min(self.bx);
        let max_x = self.ax.max(self.bx);
        let min_y = self.ay.min(self.by);
        let max_y = self.ay.max(self.by);
        let dx = (min_x - px).max(px - max_x).max(0.0);
        let dy = (min_y - py).max(py - max_y).max(0.0);
        dx.max(dy) - self.ra.max(self.rb)
    }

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
pub(crate) struct EllipsePrim {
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

/// Oriented 2D rounded-box SDF (used for Maine Coon's boxy square whisker pads & broad chin).
#[derive(Clone, Copy)]
pub(crate) struct RoundedBoxPrim {
    pub cx: f32,
    pub cy: f32,
    pub hx: f32,
    pub hy: f32,
    pub r: f32,
    pub cos_a: f32,
    pub sin_a: f32,
}

impl RoundedBoxPrim {
    pub fn new(cx: f32, cy: f32, hx: f32, hy: f32, r: f32, angle: f32) -> Self {
        let (sin_a, cos_a) = angle.sin_cos();
        Self {
            cx,
            cy,
            hx,
            hy,
            r: r.min(hx.min(hy)),
            cos_a,
            sin_a,
        }
    }

    #[inline]
    pub fn dist(&self, px: f32, py: f32) -> f32 {
        let dx = px - self.cx;
        let dy = py - self.cy;
        let lx = dx * self.cos_a + dy * self.sin_a;
        let ly = -dx * self.sin_a + dy * self.cos_a;
        let bx = (self.hx - self.r).max(0.0);
        let by = (self.hy - self.r).max(0.0);
        let qx = lx.abs() - bx;
        let qy = ly.abs() - by;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - self.r
    }
}

/// 2D Quadratic-Bezier Spline-Swept Thin-Plate SDF with smoothly tapered blade thickness.
/// Produces continuous, crisp hydrodynamic fin edges (dorsal, pectoral, caudal) with zero capsule kinks.
#[derive(Clone, Copy)]
pub(crate) struct SplineFinPrim {
    pts: [(f32, f32); 14],
    root_mid: (f32, f32),
    axis: (f32, f32),
    inv_span2: f32,
    root_r: f32,
    tip_r: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
}

impl SplineFinPrim {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        r0: (f32, f32),
        c_lead: (f32, f32),
        tip: (f32, f32),
        c_trail: (f32, f32),
        r1: (f32, f32),
        root_r: f32,
        tip_r: f32,
    ) -> Self {
        let quad = |a: (f32, f32), c: (f32, f32), b: (f32, f32), t: f32| -> (f32, f32) {
            let mt = 1.0 - t;
            (
                mt * mt * a.0 + 2.0 * mt * t * c.0 + t * t * b.0,
                mt * mt * a.1 + 2.0 * mt * t * c.1 + t * t * b.1,
            )
        };
        let mut pts = [(0.0_f32, 0.0_f32); 14];
        // Leading edge: 7 vertices (r0 -> tip)
        for i in 0..=6 {
            pts[i] = quad(r0, c_lead, tip, i as f32 / 6.0);
        }
        // Trailing edge: 7 vertices (tip -> r1, skipping duplicate tip)
        for i in 1..=7 {
            pts[6 + i] = quad(tip, c_trail, r1, i as f32 / 7.0);
        }
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(x, y) in &pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let root_mid = (0.5 * (r0.0 + r1.0), 0.5 * (r0.1 + r1.1));
        let axis = (tip.0 - root_mid.0, tip.1 - root_mid.1);
        let span2 = (axis.0 * axis.0 + axis.1 * axis.1).max(1.0);
        Self {
            pts,
            root_mid,
            axis,
            inv_span2: 1.0 / span2,
            root_r,
            tip_r,
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    #[inline]
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let pad = self.root_r.max(self.tip_r);
        (self.min_x - pad, self.max_x + pad, self.min_y - pad, self.max_y + pad)
    }

    #[inline]
    pub fn dist_bounded(&self, px: f32, py: f32, limit: f32) -> f32 {
        let max_r = self.root_r.max(self.tip_r);
        let dx = (self.min_x - px).max(px - self.max_x).max(0.0);
        let dy = (self.min_y - py).max(py - self.max_y).max(0.0);
        if dx.max(dy) - max_r >= limit {
            return 1000.0;
        }
        self.dist(px, py)
    }

    #[inline]
    pub fn dist(&self, px: f32, py: f32) -> f32 {
        let pad = self.root_r.max(self.tip_r) + 12.0;
        if px < self.min_x - pad
            || px > self.max_x + pad
            || py < self.min_y - pad
            || py > self.max_y + pad
        {
            return 1000.0;
        }
        let n = self.pts.len();
        let mut d2 = f32::INFINITY;
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let a = self.pts[j];
            let b = self.pts[i];
            let ex = b.0 - a.0;
            let ey = b.1 - a.1;
            let wx = px - a.0;
            let wy = py - a.1;
            let elen2 = ex * ex + ey * ey;
            let t = if elen2 > 1e-6 {
                ((wx * ex + wy * ey) / elen2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = wx - ex * t;
            let dy = wy - ey * t;
            let cand = dx * dx + dy * dy;
            if cand < d2 {
                d2 = cand;
            }
            if (a.1 > py) != (b.1 > py) {
                let x_int = a.0 + (py - a.1) * (b.0 - a.0) / (b.1 - a.1);
                if px < x_int {
                    inside = !inside;
                }
            }
            j = i;
        }
        // Taper thickness smoothly from muscular root_r down to crisp blade-like tip_r!
        let span_t = (((px - self.root_mid.0) * self.axis.0 + (py - self.root_mid.1) * self.axis.1)
            * self.inv_span2)
            .clamp(0.0, 1.0);
        let bevel = self.root_r + (self.tip_r - self.root_r) * span_t;
        let sd = if inside { -d2.sqrt() } else { d2.sqrt() };
        sd - bevel
    }
}

#[inline]
pub(crate) fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-4 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

pub(crate) fn marching_squares_path(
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

    // Inline 4-slot adjacency table eliminates hundreds of per-segment heap `Vec<usize>` allocations
    // while cleanly handling 3-way & 4-way quantized vertex coincidences at razor-sharp fin tips!
    let mut next_map: HashMap<(i32, i32), [u32; 4]> = HashMap::with_capacity(segs.len());
    for (idx, &(a, _)) in segs.iter().enumerate() {
        let entry = next_map.entry(quant(a)).or_insert([u32::MAX; 4]);
        for slot in entry.iter_mut() {
            if *slot == u32::MAX {
                *slot = idx as u32;
                break;
            }
        }
    }

    let mut used = vec![false; segs.len()];
    let mut poly: Vec<(f32, f32)> = Vec::with_capacity(256);
    let mut next_poly: Vec<(f32, f32)> = Vec::with_capacity(256);
    let mut pb = PathBuilder::new();
    let mut any_loop = false;

    for start_idx in 0..segs.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (p_start, mut cur) = segs[start_idx];
        poly.clear();
        poly.push(p_start);
        poly.push(cur);

        loop {
            let key = quant(cur);
            let mut found = None;
            if let Some(&slots) = next_map.get(&key) {
                for &s_idx in &slots {
                    if s_idx != u32::MAX && !used[s_idx as usize] {
                        found = Some(s_idx as usize);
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

        // Compute signed shoelace area (in Y-down screen coords: outer filled contours < 0, inner holes > 0).
        // Skip microscopic inner pinholes (< 10 px^2, ~3x3 px) that otherwise punch 1px AA transparency leaks
        // through the die-cut sticker border or fur-lock clefts at small scales, while preserving real gaps!
        let mut area2 = 0.0_f32;
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            area2 += a.0 * b.1 - b.0 * a.1;
        }
        let signed_area = area2 * 0.5;
        if signed_area > 0.0 && signed_area < 10.0 {
            continue;
        }

        for _ in 0..2 {
            let n = poly.len();
            next_poly.clear();
            for i in 0..n {
                let prev = poly[(i + n - 1) % n];
                let curr = poly[i];
                let next = poly[(i + 1) % n];
                next_poly.push((
                    0.25 * prev.0 + 0.5 * curr.0 + 0.25 * next.0,
                    0.25 * prev.1 + 0.5 * curr.1 + 0.25 * next.1,
                ));
            }
            std::mem::swap(&mut poly, &mut next_poly);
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

pub(crate) fn fill_circle(pm: &mut Pixmap, x: f32, y: f32, r: f32, color: Color) {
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

pub(crate) fn fill_ellipse_rot(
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

pub(crate) fn stroke_ellipse_rot(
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

pub(crate) fn stroke_line_masked(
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

pub(crate) fn stroke_quad_masked(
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

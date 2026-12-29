use std::f32::consts::PI;

use tiny_skia::{Color, FillRule, Mask, Paint, PathBuilder, Pixmap, Transform};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::cat::{CatRigPose, CrumbRender, ScratchSeg};

use super::sdf::{
    fill_circle, fill_ellipse_rot, stroke_ellipse_rot, stroke_line_masked, stroke_quad_masked,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_bones_overlay(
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
        stroke_line_masked(
            pixmap,
            tail_p[i].x,
            tail_p[i].y,
            tail_p[i + 1].x,
            tail_p[i + 1].y,
            bw,
            c_purple,
            None,
        );
    }
    for &tp in tail_p {
        dot(pixmap, tp, c_purple);
    }

    for i in 0..spine_p.len() - 1 {
        stroke_line_masked(
            pixmap,
            spine_p[i].x,
            spine_p[i].y,
            spine_p[i + 1].x,
            spine_p[i + 1].y,
            bw,
            c_yellow,
            None,
        );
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

#[inline]
fn rgba_clamped(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::from_rgba(
        r.clamp(0.0, 1.0),
        g.clamp(0.0, 1.0),
        b.clamp(0.0, 1.0),
        a.clamp(0.0, 1.0),
    )
    .unwrap_or(Color::TRANSPARENT)
}

fn draw_impact_burst(pixmap: &mut Pixmap, ip: Projected, cat_center: Projected, alpha: f32, s: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let outline = rgba_clamped(0.96, 0.96, 0.95, a);
    let gold = rgba_clamped(0.96, 0.78, 0.22, a);

    let dx = ip.x - cat_center.x;
    let dy = ip.y - cat_center.y;
    let base_ang = dy.atan2(dx);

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

fn draw_meow_bubble(pixmap: &mut Pixmap, head_p: Projected, alpha: f32, loud: bool, phase: f32, s: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a < 0.05 {
        return;
    }
    let boil_step = (phase * 6.0).floor();
    let jx = (boil_step * 12.7).sin() * 0.9 * s;
    let jy = (boil_step * 7.3).cos() * 0.9 * s;

    let bx = head_p.x + 15.0 * s + jx;
    let by = head_p.y - 46.0 * s + jy;
    let brx = (if loud { 24.0 } else { 18.0 }) * s;
    let bry = (if loud { 11.5 } else { 9.5 }) * s;

    let white = rgba_clamped(0.98, 0.98, 0.97, a);
    let ink = rgba_clamped(0.10, 0.10, 0.12, a);

    fill_circle(pixmap, head_p.x + 6.0 * s, head_p.y - 29.0 * s, 2.1 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 6.0 * s, head_p.y - 29.0 * s, 2.1 * s, 2.1 * s, 0.0, 1.3 * s, ink);
    fill_circle(pixmap, head_p.x + 10.5 * s, head_p.y - 34.5 * s, 3.1 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 10.5 * s, head_p.y - 34.5 * s, 3.1 * s, 3.1 * s, 0.0, 1.35 * s, ink);

    fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.05, white, None);
    stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.05, 1.6 * s, ink);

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
        for i in -1..=1 {
            fill_circle(pixmap, bx + i as f32 * 5.2 * s, by, 1.6 * s, ink);
        }
    }
}

/// Renders the rolling golden-mustard yarn ball + short playful trailing yarn tail on the ground
/// in true 3D projected coordinates (depth-sorted cleanly behind or in front of the cat!).
pub(super) fn draw_yarn_ball(
    pixmap: &mut Pixmap,
    yarn_world: Vec3,
    angle: f32,
    alpha: f32,
    cat_yaw: f32,
    origin: Vec2,
    s: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a < 0.02 {
        return;
    }
    let yp = project(yarn_world, origin, s);
    let br = 11.2 * s;

    let ground_p = project(Vec3::new(yarn_world.x, 0.0, yarn_world.z), origin, s);
    for i in 0..6 {
        let t = i as f32 / 5.0;
        let rx = br * (0.85 + t * 0.45);
        let ry = br * (0.32 + t * 0.20);
        let sa = ((1.0 - t) * 0.030 + 0.005) * a;
        fill_ellipse_rot(
            pixmap,
            ground_p.x,
            ground_p.y + 3.0 * s,
            rx,
            ry,
            0.0,
            rgba_clamped(0.0, 0.0, 0.0, sa),
            None,
        );
    }

    let tail_dir = Vec3::new(-cat_yaw.cos(), 0.0, -cat_yaw.sin());
    let side_dir = Vec3::new(-tail_dir.z, 0.0, tail_dir.x);
    let wig = (angle * 1.6).sin();
    let t0 = project(
        Vec3::new(yarn_world.x + tail_dir.x * 6.0, 2.2, yarn_world.z + tail_dir.z * 6.0),
        origin,
        s,
    );
    let t1 = project(
        Vec3::new(
            yarn_world.x + tail_dir.x * 16.0 + side_dir.x * (4.5 + wig * 2.5),
            1.6,
            yarn_world.z + tail_dir.z * 16.0 + side_dir.z * (4.5 + wig * 2.5),
        ),
        origin,
        s,
    );
    let t2 = project(
        Vec3::new(
            yarn_world.x + tail_dir.x * 26.0 - side_dir.x * (3.2 - wig * 2.8),
            1.2,
            yarn_world.z + tail_dir.z * 26.0 - side_dir.z * (3.2 - wig * 2.8),
        ),
        origin,
        s,
    );
    let white = rgba_clamped(0.96, 0.96, 0.95, a);
    let gold_main = rgba_clamped(0.89, 0.69, 0.17, a);
    let gold_dark = rgba_clamped(0.66, 0.46, 0.08, a);
    let gold_hi = rgba_clamped(0.98, 0.85, 0.44, a * 0.85);

    stroke_quad_masked(pixmap, (t0.x, t0.y), (t1.x, t1.y), (t2.x, t2.y), 3.0 * s, white, None);
    stroke_quad_masked(pixmap, (t0.x, t0.y), (t1.x, t1.y), (t2.x, t2.y), 1.6 * s, gold_main, None);

    fill_circle(pixmap, yp.x, yp.y, br + 1.35 * s, white);
    fill_circle(pixmap, yp.x, yp.y, br, gold_main);

    if let Some(ball_path) = PathBuilder::from_circle(yp.x, yp.y, br) {
        if let Some(mut ball_mask) = Mask::new(pixmap.width(), pixmap.height()) {
            ball_mask.fill_path(&ball_path, FillRule::Winding, true, Transform::identity());
            for k in 0..3 {
                let th = angle + k as f32 * (PI / 3.0);
                let (st, ct) = th.sin_cos();
                let p0 = (yp.x - ct * br * 1.15, yp.y - st * br * 1.15);
                let p2 = (yp.x + ct * br * 1.15, yp.y + st * br * 1.15);
                let ctrl = (yp.x - st * br * 0.56, yp.y + ct * br * 0.56);
                stroke_quad_masked(pixmap, p0, ctrl, p2, 1.45 * s, gold_dark, Some(&ball_mask));

                let ctrl2 = (yp.x + st * br * 0.44, yp.y - ct * br * 0.44);
                stroke_quad_masked(pixmap, p0, ctrl2, p2, 1.1 * s, gold_hi, Some(&ball_mask));
            }
        }
    }
}

/// Renders 4 clean, simple parallel brake lines on the floor (one per paw: 2 front + 2 rear)
/// paired with an animated rising billowing dust cloud on high-speed reversals!
pub(super) fn draw_skid_marks(
    pixmap: &mut Pixmap,
    skids: &[(Vec2, Vec2, f32, f32)],
    origin: Vec2,
    s: f32,
) {
    for &(offset, dir, progress, alpha) in skids {
        let a = alpha.clamp(0.0, 1.0);
        if a < 0.03 {
            continue;
        }
        let cx = origin.x + offset.x;
        let cy = origin.y + offset.y + 4.5 * s;
        let d = dir.normalized();
        let perp = Vec2::new(-d.y, d.x);

        let rip = (progress / 0.16).clamp(0.18, 1.0);
        let halo = rgba_clamped(0.98, 0.98, 0.99, a * 0.85);
        let line_col = rgba_clamped(0.24, 0.27, 0.34, a * 0.88);

        // 4 clean straight brake tracks on the floor (FL, FR forward pair + BL, BR rear pair)
        let paw_tracks: [(f32, f32, f32); 4] = [
            (-6.8, -12.0, 17.0), // back-left paw
            (6.8, -13.5, 16.5),  // back-right paw
            (-3.4, -4.0, 19.5),  // front-left paw
            (3.4, -5.2, 18.5),   // front-right paw
        ];
        for &(lat_u, start_u, len_u) in &paw_tracks {
            let lat = lat_u * s;
            let len = len_u * rip * s;
            let x0 = cx + perp.x * lat + d.x * start_u * s;
            let y0 = cy + perp.y * lat + d.y * start_u * s;
            let x1 = x0 + d.x * len;
            let y1 = y0 + d.y * len;
            stroke_line_masked(pixmap, x0, y0, x1, y1, 2.75 * s, halo, None);
            stroke_line_masked(pixmap, x0, y0, x1, y1, 1.35 * s, line_col, None);
        }

        // Animated rising billowing dust cloud curling up behind the braking paws!
        let rise_t = (progress * 1.45).clamp(0.0, 1.0);
        let dust_env = (rise_t * PI).sin().powf(0.55) * a;
        if dust_env > 0.04 {
            let dust_rim = rgba_clamped(0.74, 0.78, 0.86, dust_env * 0.72);
            let dust_fill = rgba_clamped(0.96, 0.97, 0.99, dust_env * 0.88);
            let puffs: [(f32, f32, f32, f32); 4] = [
                (11.0, -7.0, 4.4, 1.05),
                (14.5, 0.5, 5.2, 1.30),
                (10.5, 7.2, 4.0, 0.95),
                (18.0, -2.5, 3.6, 1.55),
            ];
            for &(fwd_u, lat_u, base_r, lift_k) in &puffs {
                let drift = rise_t * 11.5 * lift_k * s;
                let lift_y = rise_t * 14.0 * lift_k * s;
                let px = cx + d.x * (fwd_u * s + drift) + perp.x * (lat_u * s * (1.0 + rise_t * 0.35));
                let py = cy + d.y * (fwd_u * s + drift) + perp.y * (lat_u * s * (1.0 + rise_t * 0.35)) - lift_y;
                let rad = (base_r * (0.55 + rise_t * 0.85)) * s;
                fill_circle(pixmap, px, py, rad + 0.9 * s, dust_rim);
                fill_circle(pixmap, px, py, rad, dust_fill);
            }
        }
    }
}

/// Renders a continuous Style-A corrugated-cardboard 3+3 claw ribbon (3 left-paw claws + 3 right-paw claws)
/// with kraft-paper tearing texture, flying crumbs at the active paw tip, and smooth radial fadeout before the canvas border!
pub(super) fn draw_cardboard_scratches(
    pixmap: &mut Pixmap,
    scratches: &[ScratchSeg],
    origin: Vec2,
    s: f32,
) {
    if scratches.is_empty() {
        return;
    }

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let edge_fade = |pt: Vec2| -> f32 {
        let d_edge = pt.x.min(w - pt.x).min(pt.y).min(h - pt.y);
        ((d_edge - 8.0) / 42.0).clamp(0.0, 1.0)
    };

    // 2 front-paw groups (left -6.6, right +6.6) x 3 toes (-2.25, 0.0, +2.25) with natural middle-claw emphasis
    let paw_groups = [-6.6_f32, 6.6_f32];
    let toe_specs: [(f32, f32); 3] = [
        (-2.25, 0.90), // outer toe
        (0.0,   1.06), // middle toe
        (2.25,  0.92), // inner toe
    ];

    // Precompute screen-space endpoints + blended edge-faded alpha for clean 3-pass layering.
    // Note: `origin + seg.a` aligns 1:1 with the exact screen coordinates of the cursor track!
    let mut visible: Vec<(Vec2, Vec2, Vec2, Vec2, f32, u32)> = Vec::with_capacity(scratches.len());
    for seg in scratches {
        let pa = Vec2::new(origin.x + seg.a.x, origin.y + seg.a.y);
        let pb = Vec2::new(origin.x + seg.b.x, origin.y + seg.b.y);
        let fa = seg.alpha_a * edge_fade(pa);
        let fb = seg.alpha_b * edge_fade(pb);
        let a = ((fa + fb) * 0.5).clamp(0.0, 1.0);
        if a < 0.025 {
            continue;
        }
        visible.push((pa, pb, seg.perp_a, seg.perp_b, a, seg.node_id));
    }
    if visible.is_empty() {
        return;
    }

    // Pass 1: Slim pale paper tear rim beneath all 6 continuous claw strands (Option B default: 1.76x)
    for &(pa, pb, perp_a, perp_b, a, _) in &visible {
        let paper_halo = rgba_clamped(0.98, 0.95, 0.88, a * 0.78);
        for &paw_lat in &paw_groups {
            for &(toe_lat, w_k) in &toe_specs {
                let lat = (paw_lat + toe_lat) * s;
                stroke_line_masked(
                    pixmap,
                    pa.x + perp_a.x * lat,
                    pa.y + perp_a.y * lat,
                    pb.x + perp_b.x * lat,
                    pb.y + perp_b.y * lat,
                    1.76 * w_k * s,
                    paper_halo,
                    None,
                );
            }
        }
    }

    // Pass 2: Warm kraft-brown torn corrugated cardboard edge
    for &(pa, pb, perp_a, perp_b, a, _) in &visible {
        let kraft_torn = rgba_clamped(0.84, 0.66, 0.42, a * 0.96);
        for &paw_lat in &paw_groups {
            for &(toe_lat, w_k) in &toe_specs {
                let lat = (paw_lat + toe_lat) * s;
                stroke_line_masked(
                    pixmap,
                    pa.x + perp_a.x * lat,
                    pa.y + perp_a.y * lat,
                    pb.x + perp_b.x * lat,
                    pb.y + perp_b.y * lat,
                    1.50 * w_k * s,
                    kraft_torn,
                    None,
                );
            }
        }
    }

    // Pass 3: Crisp deep-brown gouge core + world-locked corrugated paper crumbs (keyed strictly by permanent `node_id`!)
    for &(pa, pb, perp_a, perp_b, a, node_id) in &visible {
        let deep_gouge = rgba_clamped(0.32, 0.19, 0.09, a * 0.96);
        let crumb_light = rgba_clamped(0.92, 0.79, 0.56, a * 0.92);
        let crumb_dark = rgba_clamped(0.56, 0.37, 0.20, a * 0.88);
        for &paw_lat in &paw_groups {
            for &(toe_lat, w_k) in &toe_specs {
                let lat = (paw_lat + toe_lat) * s;
                let x0 = pa.x + perp_a.x * lat;
                let y0 = pa.y + perp_a.y * lat;
                let x1 = pb.x + perp_b.x * lat;
                let y1 = pb.y + perp_b.y * lat;
                stroke_line_masked(pixmap, x0, y0, x1, y1, 0.78 * w_k * s, deep_gouge, None);
            }
        }

        // World-space anchored kraft paper crumbs along the ribbon edges:
        // Deterministic from permanent `node_id` (NEVER from array index or moving tip!),
        // so every single crumb stays 100% nailed to its exact desktop pixel until it fades out!
        if node_id % 2 == 0 {
            let h = node_id.wrapping_mul(2654435761);
            let side = if (node_id / 2) % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
            let jitter_lat = 10.4 + ((h >> 8) & 0xF) as f32 * 0.16;
            let rad = 1.05 + ((h >> 16) & 0x7) as f32 * 0.06;
            let angle = ((h >> 24) & 0xFF) as f32 * 0.025;
            let dark = (h & 4) != 0;
            let mid_x = (pa.x + pb.x) * 0.5 + ((perp_a.x + perp_b.x) * 0.5) * side * jitter_lat * s;
            let mid_y = (pa.y + pb.y) * 0.5 + ((perp_a.y + perp_b.y) * 0.5) * side * jitter_lat * s;
            fill_ellipse_rot(
                pixmap,
                mid_x,
                mid_y,
                rad * s,
                rad * 0.60 * s,
                angle,
                if dark { crumb_dark } else { crumb_light },
                None,
            );
        }
    }
}

/// Renders physical world-locked cardboard paper shreds spraying out from the scratching claws.
/// Called twice: first with `airborne = false` (settled floor crumbs behind the cat),
/// then with `airborne = true` (flying mid-air paper shreds popping out in front of the paws!).
pub(super) fn draw_cardboard_crumbs(
    pixmap: &mut Pixmap,
    crumbs: &[CrumbRender],
    airborne: bool,
    origin: Vec2,
    s: f32,
) {
    if crumbs.is_empty() {
        return;
    }
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;

    for c in crumbs {
        let is_air = c.z > 0.6;
        if is_air != airborne {
            continue;
        }
        let gx = origin.x + c.off.x;
        let gy = origin.y + c.off.y;
        let px = gx;
        let py = gy - c.z;
        let d_edge = px.min(w - px).min(py).min(h - py);
        let edge_a = ((d_edge - 6.0) / 30.0).clamp(0.0, 1.0);
        let a = (c.alpha * edge_a).clamp(0.0, 1.0);
        if a < 0.03 {
            continue;
        }

        let rx = c.size * s;
        let ry = c.size * 0.58 * s;

        // Subtle floor speck shadow underneath airborne crumbs so the upward spray height pops!
        if is_air {
            let sh_scale = (1.0 / (1.0 + c.z * 0.025)).clamp(0.45, 1.0);
            let sh_col = rgba_clamped(0.10, 0.11, 0.15, a * 0.24 * sh_scale);
            fill_ellipse_rot(pixmap, gx, gy + 1.5 * s, rx * 0.9 * sh_scale, ry * 0.65 * sh_scale, 0.0, sh_col, None);
        }

        // Crisp pale paper rim so crumbs read vividly on both dark and light desktops
        let rim_col = rgba_clamped(0.98, 0.95, 0.88, a * 0.72);
        fill_ellipse_rot(pixmap, px, py, rx + 0.55 * s, ry + 0.55 * s, c.angle, rim_col, None);

        let fill_col = match c.color_kind {
            0 => rgba_clamped(0.95, 0.85, 0.64, a * 0.96), // pale torn paper fiber
            1 => rgba_clamped(0.84, 0.64, 0.38, a * 0.96), // warm kraft cardboard
            _ => rgba_clamped(0.52, 0.34, 0.18, a * 0.94), // deep corrugated core chip
        };
        fill_ellipse_rot(pixmap, px, py, rx, ry, c.angle, fill_col, None);
    }
}

/// Renders crisp cartoon upward takeoff puff & speed-lines on the floor when the cat launches into a LeapPounce!
pub(super) fn draw_leap_takeoff_fx(pixmap: &mut Pixmap, strength: f32, origin: Vec2, s: f32) {
    let a = strength.clamp(0.0, 1.0);
    if a < 0.04 {
        return;
    }
    let white_puff = rgba_clamped(0.97, 0.97, 0.99, a * 0.85);
    let outline = rgba_clamped(0.74, 0.78, 0.86, a * 0.65);
    let gold = rgba_clamped(0.96, 0.78, 0.24, a * 0.92);

    // 2 small floor takeoff dust puffs expanding outward from launch spot
    let spread = (1.0 - a) * 10.0 * s;
    for side in [-1.0_f32, 1.0] {
        let px = origin.x + side * (14.0 * s + spread);
        let py = origin.y + 5.0 * s;
        fill_circle(pixmap, px, py, (4.8 * a + 1.5) * s, outline);
        fill_circle(pixmap, px, py, (3.6 * a + 1.0) * s, white_puff);
    }

    // 3 crisp vertical golden launch speed-lines flanking the leaping cat
    for &(dx, dy0, len) in &[(-24.0_f32, -6.0_f32, 16.0_f32), (-16.0, -14.0, 12.0), (24.0, -6.0, 16.0), (16.0, -14.0, 12.0)] {
        let lx = origin.x + dx * s;
        let ly0 = origin.y + dy0 * s;
        let ly1 = ly0 - len * s;
        stroke_line_masked(pixmap, lx, ly0, lx, ly1, 2.8 * s, white_puff, None);
        stroke_line_masked(pixmap, lx, ly0, lx, ly1, 1.65 * s, gold, None);
    }
}

pub(super) fn draw_fx(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
    _body_mask: Option<&Mask>,
) {
    let head_p = project(pose.head, origin, s);

    // 1. Crisp Loading 8-Spoke Spinner raised onto upper forehead (Option A: 1.45x larger + contrast halo)
    if pose.fx_loading > 0.05 {
        let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
        let el = 0.80_f32;
        let local_fh = Vec3::new(el.cos(), el.sin(), 0.0);
        let wd = local_fh
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let facing = wd.dot(view_dir);
        if facing > 0.04 {
            let fh_world = pose.head.add(Vec3::new(
                wd.x * pose.head_rx * 0.72,
                wd.y * pose.head_ry * 0.92,
                wd.z * pose.head_rx * 0.72,
            ));
            let fh_p = project(fh_world, origin, s);
            let cx = fh_p.x;
            let cy = fh_p.y - 2.0 * s;
            let fx_scale = facing.clamp(0.74, 1.0);
            let r0 = 3.2 * s;
            let r1 = 6.2 * s;
            let sw = 2.35 * s;
            let step_idx = (pose.fx_phase * 9.0) % 8.0;
            for i in 0..8 {
                let ang = i as f32 * (2.0 * PI / 8.0);
                let dist = ((step_idx - i as f32).rem_euclid(8.0)) / 8.0;
                let spoke_a = (1.0 - dist * 0.72) * pose.fx_loading;
                let x0 = cx + ang.cos() * r0 * fx_scale;
                let y0 = cy + ang.sin() * r0;
                let x1 = cx + ang.cos() * r1 * fx_scale;
                let y1 = cy + ang.sin() * r1;
                let dark_halo = rgba_clamped(0.10, 0.11, 0.14, spoke_a * 0.82);
                stroke_line_masked(pixmap, x0, y0, x1, y1, sw + 1.8 * s, dark_halo, None);
                let fg = rgba_clamped(0.98, 0.98, 0.97, spoke_a);
                stroke_line_masked(pixmap, x0, y0, x1, y1, sw, fg, None);
            }
        }
    }

    // 2. Boiled Hand-Drawn MEOW! Bubble
    if let Some((alpha, loud)) = pose.fx_meow {
        draw_meow_bubble(pixmap, head_p, alpha, loud, pose.fx_phase, s);
    }

    // 3. Radiating Purr Vibration Arcs
    if pose.fx_purr > 0.05 {
        let pulse = 0.75 + 0.25 * (pose.fx_phase * 14.0).sin();
        let a = pose.fx_purr * pulse;
        let col = rgba_clamped(0.32, 0.34, 0.40, a * 0.75);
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

    // 4. Floating Zzz when sleeping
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
            let c = rgba_clamped(0.24, 0.30, 0.46, alpha);
            let w = 2.0 * s;
            stroke_line_masked(pixmap, zx - sz * 0.5, zy - sz * 0.5, zx + sz * 0.5, zy - sz * 0.5, w, c, None);
            stroke_line_masked(pixmap, zx + sz * 0.5, zy - sz * 0.5, zx - sz * 0.5, zy + sz * 0.5, w, c, None);
            stroke_line_masked(pixmap, zx - sz * 0.5, zy + sz * 0.5, zx + sz * 0.5, zy + sz * 0.5, w, c, None);
        }
    }

    // 5. Floating Pink Hearts when purring
    if pose.fx_hearts > 0.05 {
        for i in 0..3 {
            let cycle = (pose.fx_phase * 0.85 + i as f32 * 0.33) % 1.0;
            let alpha = (cycle * PI).sin() * pose.fx_hearts;
            let hx = head_p.x + ((i as f32 - 1.0) * 16.0 + (cycle * 5.0).sin() * 4.0) * s;
            let hy = head_p.y - (24.0 + cycle * 24.0) * s;
            let hs = (3.8 + cycle * 1.4) * s;
            let hc = rgba_clamped(0.95, 0.36, 0.54, alpha);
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

    // 6. Orbiting Golden Stars when dizzy
    if pose.fx_stars > 0.05 {
        for i in 0..3 {
            let ang = pose.fx_phase * 5.2 + i as f32 * (2.0 * PI / 3.0);
            let sx = head_p.x + ang.cos() * 21.0 * s;
            let sy = head_p.y - 20.0 * s + ang.sin() * 6.0 * s;
            let sr = 3.6 * s;
            let sc = rgba_clamped(0.98, 0.80, 0.22, pose.fx_stars);
            stroke_line_masked(pixmap, sx - sr, sy, sx + sr, sy, 2.0 * s, sc, None);
            stroke_line_masked(pixmap, sx, sy - sr, sx, sy + sr, 2.0 * s, sc, None);
            stroke_line_masked(pixmap, sx - sr * 0.65, sy - sr * 0.65, sx + sr * 0.65, sy + sr * 0.65, 1.5 * s, sc, None);
            stroke_line_masked(pixmap, sx - sr * 0.65, sy + sr * 0.65, sx + sr * 0.65, sy - sr * 0.65, 1.5 * s, sc, None);
        }
    }

    // 7. Pill-Shaped Golden Impact Dashes fanning strictly AWAY from the cat
    let cat_center = spine_p[2];
    if let Some((imp_world, alpha)) = pose.fx_impact_l {
        draw_impact_burst(pixmap, project(imp_world, origin, s), cat_center, alpha, s);
    }
    if let Some((imp_world, alpha)) = pose.fx_impact_r {
        draw_impact_burst(pixmap, project(imp_world, origin, s), cat_center, alpha, s);
    }
}

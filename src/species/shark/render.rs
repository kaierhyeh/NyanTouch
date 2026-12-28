use std::f32::consts::TAU;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{lerp, project, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
    stroke_line_masked, stroke_quad_masked, TaperCapsule,
};
use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};

use super::{SharkEyeMode, SharkRigPose, SharkVariant};

/// Shark signature color palette: crisp die-cut sticker contrast on BOTH white & dark desktops.
struct SharkPalette {
    dorsal: Color,
    dorsal_deep: Color,
    dorsal_hi: Color,
    belly: Color,
    belly_shade: Color,
    ink: Color,
    sticker: Color,
    gill: Color,
    eye_dark: Color,
    eye_stroke: Color,
    blush: Color,
    mouth_dark: Color,
    tongue: Color,
    teeth: Color,
}

impl SharkPalette {
    fn for_variant(variant: SharkVariant) -> Self {
        match variant {
            SharkVariant::Classic => Self {
                // Slate ocean-blue / blue-grey dorsal coat (#4E789C)
                dorsal: Color::from_rgba8(78, 120, 156, 255),
                dorsal_deep: Color::from_rgba8(60, 96, 130, 255),
                dorsal_hi: Color::from_rgba8(99, 146, 184, 255),
                // Crisp 100%-opaque creamy-white belly (#F4F7FA)
                belly: Color::from_rgba8(244, 247, 250, 255),
                belly_shade: Color::from_rgba8(220, 229, 239, 255),
                // Crisp dark marine-ink contour so the sticker pops on pure white AND dark charcoal
                ink: Color::from_rgba8(28, 42, 58, 255),
                sticker: Color::from_rgba8(250, 251, 252, 255),
                gill: Color::from_rgba8(42, 68, 94, 220),
                eye_dark: Color::from_rgba8(20, 28, 40, 255),
                eye_stroke: Color::from_rgba8(20, 28, 40, 255),
                blush: Color::from_rgba8(244, 142, 158, 165),
                mouth_dark: Color::from_rgba8(152, 38, 60, 255),
                tongue: Color::from_rgba8(242, 132, 152, 255),
                teeth: Color::from_rgba8(255, 255, 255, 255),
            },
            SharkVariant::Hammerhead => Self {
                // Warm olive-slate blue-grey dorsal coat (#5A7C8E)
                dorsal: Color::from_rgba8(90, 124, 142, 255),
                dorsal_deep: Color::from_rgba8(69, 100, 116, 255),
                dorsal_hi: Color::from_rgba8(116, 152, 170, 255),
                // Creamy belly (#F5F6F2)
                belly: Color::from_rgba8(245, 246, 242, 255),
                belly_shade: Color::from_rgba8(223, 227, 221, 255),
                ink: Color::from_rgba8(33, 50, 60, 255),
                sticker: Color::from_rgba8(250, 251, 252, 255),
                gill: Color::from_rgba8(50, 78, 92, 220),
                eye_dark: Color::from_rgba8(20, 28, 36, 255),
                eye_stroke: Color::from_rgba8(20, 28, 36, 255),
                blush: Color::from_rgba8(244, 148, 158, 165),
                mouth_dark: Color::from_rgba8(152, 38, 60, 255),
                tongue: Color::from_rgba8(242, 132, 152, 255),
                teeth: Color::from_rgba8(255, 255, 255, 255),
            },
            SharkVariant::WhaleShark => Self {
                // Deep oceanic indigo-slate dorsal coat (#3A5B7C)
                dorsal: Color::from_rgba8(58, 91, 124, 255),
                dorsal_deep: Color::from_rgba8(42, 69, 98, 255),
                dorsal_hi: Color::from_rgba8(78, 116, 154, 255),
                // Snowy belly (#F5F8FB)
                belly: Color::from_rgba8(245, 248, 251, 255),
                belly_shade: Color::from_rgba8(221, 230, 240, 255),
                ink: Color::from_rgba8(24, 39, 56, 255),
                sticker: Color::from_rgba8(250, 251, 252, 255),
                gill: Color::from_rgba8(34, 60, 86, 215),
                eye_dark: Color::from_rgba8(18, 26, 38, 255),
                eye_stroke: Color::from_rgba8(18, 26, 38, 255),
                blush: Color::from_rgba8(242, 142, 160, 165),
                mouth_dark: Color::from_rgba8(142, 40, 66, 255),
                tongue: Color::from_rgba8(236, 130, 154, 255),
                teeth: Color::from_rgba8(255, 255, 255, 255),
            },
            SharkVariant::Orca => Self {
                // Glossy jet-black body (#1C212A)
                dorsal: Color::from_rgba8(28, 33, 42, 255),
                dorsal_deep: Color::from_rgba8(18, 22, 30, 255),
                dorsal_hi: Color::from_rgba8(58, 70, 90, 255),
                // Pure snowy-white chin/throat/belly (#FAFCFF)
                belly: Color::from_rgba8(250, 252, 255, 255),
                belly_shade: Color::from_rgba8(224, 230, 238, 255),
                ink: Color::from_rgba8(14, 18, 24, 255),
                sticker: Color::from_rgba8(255, 255, 255, 255),
                gill: Color::from_rgba8(28, 33, 42, 0),
                eye_dark: Color::from_rgba8(10, 13, 18, 255),
                // Pale silver-white eye stroke so Blink/Happy/Sleep/Dizzy shine clearly on jet-black!
                eye_stroke: Color::from_rgba8(238, 243, 250, 255),
                blush: Color::from_rgba8(244, 134, 154, 175),
                mouth_dark: Color::from_rgba8(150, 36, 60, 255),
                tongue: Color::from_rgba8(240, 130, 152, 255),
                teeth: Color::from_rgba8(255, 255, 255, 255),
            },
        }
    }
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

#[inline]
fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

fn view_dir() -> Vec3 {
    Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos())
}

/// Projects the 3D shark skeleton onto floor XZ capsules and draws the shared dynamic planar shadow.
fn draw_shark_dynamic_shadow(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(26);

    for i in 0..pose.spine.len() - 1 {
        let (ax, az, ha) = project_to_floor(pose.spine[i]);
        let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
        let att_a = 1.0 / (1.0 + ha * 0.012);
        let att_b = 1.0 / (1.0 + hb * 0.012);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: pose.spine_radii[i] * 0.98 * att_a,
            bx,
            by: bz,
            rb: pose.spine_radii[i + 1] * 0.98 * att_b,
        });
    }

    // Variant head anatomy (Hammerhead T-shaped cephalofoil, WhaleShark broad snout) casts its own shadow!
    for hc in &pose.head_caps {
        let (ax, az, ha) = project_to_floor(hc.a);
        let (bx, bz, hb) = project_to_floor(hc.b);
        let att_a = 1.0 / (1.0 + ha * 0.013);
        let att_b = 1.0 / (1.0 + hb * 0.013);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: hc.ra * 0.96 * att_a,
            bx,
            by: bz,
            rb: hc.rb * 0.96 * att_b,
        });
    }

    for pec in [&pose.pec_l, &pose.pec_r] {
        let (ax, az, ha) = project_to_floor(pec[0]);
        let (bx, bz, hb) = project_to_floor(pec[1]);
        let (cx, cz, hc) = project_to_floor(pec[2]);
        let att = |h: f32| 1.0 / (1.0 + h * 0.016);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: pose.pec_radii[0] * 0.95 * att(ha),
            bx,
            by: bz,
            rb: pose.pec_radii[1] * 0.95 * att(hb),
        });
        caps.push(TaperCapsule {
            ax: bx,
            ay: bz,
            ra: pose.pec_radii[1] * 0.95 * att(hb),
            bx: cx,
            by: cz,
            rb: pose.pec_radii[2] * 0.95 * att(hc),
        });
    }

    // Tail fin shadow
    let (r0x, r0z, h0) = project_to_floor(pose.caudal[0]);
    let (u2x, u2z, h2) = project_to_floor(pose.caudal[2]);
    let (l2x, l2z, h4) = project_to_floor(pose.caudal[4]);
    let att_t = |h: f32| 1.0 / (1.0 + h * 0.018);
    caps.push(TaperCapsule {
        ax: r0x,
        ay: r0z,
        ra: 3.0 * att_t(h0),
        bx: u2x,
        by: u2z,
        rb: 2.0 * att_t(h2),
    });
    caps.push(TaperCapsule {
        ax: r0x,
        ay: r0z,
        ra: 2.8 * att_t(h0),
        bx: l2x,
        by: l2z,
        rb: 1.8 * att_t(h4),
    });

    draw_dynamic_planar_shadow(pixmap, &caps, &[], origin, s, pose.shadow_scale);
}

/// Draws smooth 60 FPS movement-triggered water ripple rings anchored where the cruising dorsal fin moved.
fn draw_water_ripples(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.ripples.is_empty() {
        return;
    }
    let sin_e = ELEVATION_RAD.sin();

    for rip in &pose.ripples {
        let alpha = (rip.alpha * 0.62).clamp(0.0, 1.0);
        if alpha <= 0.02 {
            continue;
        }
        let p = project(
            Vec3::new(rip.world_xz.x, pose.water_y, rip.world_xz.y),
            origin,
            s,
        );
        let rx = lerp(9.0, 44.0, rip.progress) * s;
        let ry = rx * sin_e * 1.18;

        // Soft ocean-blue outer ripple ring (visible on pure white)
        stroke_ellipse_rot(
            pixmap,
            p.x,
            p.y + 1.5 * s,
            rx,
            ry,
            0.0,
            (2.1 - rip.progress * 0.9) * s,
            rgba_clamped(0.34, 0.66, 0.86, alpha * 0.95),
        );
        // Crisp white foam glint slightly inside (visible on dark charcoal)
        stroke_ellipse_rot(
            pixmap,
            p.x,
            p.y + 1.0 * s,
            (rx - 1.3 * s).max(2.0),
            (ry - 0.6 * s).max(1.0),
            0.0,
            (1.1 - rip.progress * 0.4) * s,
            rgba_clamped(0.95, 0.98, 1.0, alpha * 0.85),
        );
    }
}

/// Draws crisp foreground waterline foam ribbons right at the base of the slicing dorsal fin & tail tip.
fn draw_waterline_foam(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.submerge < 0.30 {
        return;
    }
    let a = ((pose.submerge - 0.30) / 0.70).clamp(0.0, 1.0);
    let dp = project(
        Vec3::new(pose.spine[3].x, pose.water_y, pose.spine[3].z),
        origin,
        s,
    );
    let foam_white = rgba_clamped(0.96, 0.99, 1.0, 0.92 * a);
    let foam_aqua = rgba_clamped(0.36, 0.68, 0.88, 0.75 * a);
    let wave = (pose.fx_phase * 4.5).sin() * 1.1 * s;

    // Gentle foam crest hugging the dorsal waterline
    stroke_quad_masked(
        pixmap,
        (dp.x - 16.0 * s, dp.y + 1.8 * s),
        (dp.x, dp.y + 4.4 * s + wave),
        (dp.x + 16.0 * s, dp.y + 1.8 * s),
        3.2 * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (dp.x - 13.5 * s, dp.y + 1.4 * s),
        (dp.x, dp.y + 3.6 * s + wave),
        (dp.x + 13.5 * s, dp.y + 1.4 * s),
        1.7 * s,
        foam_white,
        None,
    );

    // Small foam glint at the slicing tail tip
    let tp = project(
        Vec3::new(pose.caudal[2].x, pose.water_y, pose.caudal[2].z),
        origin,
        s,
    );
    stroke_quad_masked(
        pixmap,
        (tp.x - 6.5 * s, tp.y + 1.2 * s),
        (tp.x, tp.y + 2.6 * s - wave * 0.6),
        (tp.x + 6.5 * s, tp.y + 1.2 * s),
        2.0 * s,
        foam_aqua,
        None,
    );
    stroke_quad_masked(
        pixmap,
        (tp.x - 5.2 * s, tp.y + 1.0 * s),
        (tp.x, tp.y + 2.1 * s - wave * 0.6),
        (tp.x + 5.2 * s, tp.y + 1.0 * s),
        1.1 * s,
        foam_white,
        None,
    );
}

/// Samples an interpolated 3D position and radius along the 8-node spine (`t` in `0.0..=7.0`).
fn sample_spine(pose: &SharkRigPose, t: f32) -> (Vec3, f32) {
    let clamped = t.clamp(0.0, 7.0);
    let idx = (clamped.floor() as usize).min(6);
    let frac = clamped - idx as f32;
    let p = pose.spine[idx].lerp(pose.spine[idx + 1], frac);
    let r = lerp(pose.spine_radii[idx], pose.spine_radii[idx + 1], frac);
    (p, r)
}

/// Draws Whale Shark's iconic crisp creamy-white polka dots & subtle pale grid lines in 3D surface space
/// across the back, flanks, dorsal fin, and pectoral fins (clipped cleanly to `body_mask`).
fn draw_whale_shark_markings(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));
    let right_w = rot(Vec3::new(0.0, 0.0, 1.0));

    let grid_col = Color::from_rgba8(186, 214, 236, 128);
    let dot_col = Color::from_rgba8(248, 246, 236, 245);

    // 7 cleanly spaced longitudinal stations from brow to tail x 5 dorsal angular rows
    const T_STATIONS: [f32; 7] = [0.55, 1.35, 2.20, 3.05, 3.90, 4.80, 5.70];
    const ANGS: [f32; 5] = [-0.92, -0.46, 0.0, 0.46, 0.92];

    let mut grid_pts: [[Option<(f32, f32, f32, f32)>; 5]; 7] = [[None; 5]; 7];
    for (ti, &ts) in T_STATIONS.iter().enumerate() {
        let (center, rad) = sample_spine(pose, ts);
        for (ai, &ang) in ANGS.iter().enumerate() {
            let (sa, ca) = ang.sin_cos();
            let n_w = up_w.scale(ca).add(right_w.scale(sa)).normalized();
            let facing = n_w.dot(vdir);
            if facing > 0.14 {
                let wp = center.add(n_w.scale(rad * 0.92));
                let sp = proj(wp);
                grid_pts[ti][ai] = Some((sp.x, sp.y, facing, rad));
            }
        }
    }

    // 1. Subtle pale checkerboard grid lines (transverse ribs + longitudinal stripes)
    let grid_w = 0.80 * s;
    for ti in 0..7 {
        for ai in 0..4 {
            if let (Some(a), Some(b)) = (grid_pts[ti][ai], grid_pts[ti][ai + 1]) {
                stroke_line_masked(pixmap, a.0, a.1, b.0, b.1, grid_w, grid_col, body_mask);
            }
        }
    }
    for ti in 0..6 {
        for ai in 0..5 {
            if let (Some(a), Some(b)) = (grid_pts[ti][ai], grid_pts[ti + 1][ai]) {
                stroke_line_masked(pixmap, a.0, a.1, b.0, b.1, grid_w, grid_col, body_mask);
            }
        }
    }

    // 2. Crisp, well-spaced creamy-white polka dots at grid intersections (zero overlapping clutter!)
    for ti in 0..7 {
        for ai in 0..5 {
            if let Some((px, py, facing, rad)) = grid_pts[ti][ai] {
                let base_r = (0.72 + rad * 0.044) * s * if (ti + ai) % 2 == 0 { 1.08 } else { 0.84 };
                let rx = base_r;
                let ry = (base_r * (0.52 + 0.48 * facing)).max(0.55 * s);
                fill_ellipse_rot(pixmap, px, py, rx, ry, 0.0, dot_col, body_mask);
            }
        }
    }

    // Subtle smaller accent dots centered in alternating cells
    for ti in 0..6 {
        let ts = 0.5 * (T_STATIONS[ti] + T_STATIONS[ti + 1]);
        let (center, rad) = sample_spine(pose, ts);
        let row_angs: &[f32] = if ti % 2 == 0 {
            &[-0.69, 0.0, 0.69]
        } else {
            &[-0.24, 0.24]
        };
        for &ang in row_angs {
            let (sa, ca) = ang.sin_cos();
            let n_w = up_w.scale(ca).add(right_w.scale(sa)).normalized();
            let facing = n_w.dot(vdir);
            if facing > 0.24 {
                let sp = proj(center.add(n_w.scale(rad * 0.92)));
                let r = (0.58 + rad * 0.032) * s;
                fill_ellipse_rot(
                    pixmap,
                    sp.x,
                    sp.y,
                    r,
                    (r * (0.54 + 0.46 * facing)).max(0.48 * s),
                    0.0,
                    dot_col,
                    body_mask,
                );
            }
        }
    }

    // 3. Crisp creamy polka dots on the dorsal fin!
    let dorsal_spots = [
        pose.dorsal[0].lerp(pose.dorsal[1], 0.52).lerp(pose.dorsal[4], 0.28),
        pose.dorsal[1].lerp(pose.dorsal[3], 0.45),
        pose.dorsal[1].lerp(pose.dorsal[2], 0.48).lerp(pose.dorsal[3], 0.24),
        pose.dorsal[3].lerp(pose.dorsal[4], 0.44),
    ];
    for (idx, &wp) in dorsal_spots.iter().enumerate() {
        let sp = proj(wp);
        let r = if idx == 2 { 0.95 * s } else { 1.15 * s };
        fill_ellipse_rot(pixmap, sp.x, sp.y, r, r, 0.0, dot_col, body_mask);
    }

    // 4. Tiny crisp creamy dots on upper surface of pectoral fins when dorsal side is visible
    if up_w.dot(vdir) > -0.10 {
        for pec in [&pose.pec_l, &pose.pec_r] {
            for &(u, v, r_mul) in &[(0.45_f32, 0.25_f32, 1.05_f32), (0.72, 0.15, 0.85), (0.28, 0.55, 0.95)] {
                let p_edge = pec[0].lerp(pec[2], u);
                let wp = p_edge.lerp(pec[3], v);
                let sp = proj(wp);
                fill_ellipse_rot(pixmap, sp.x, sp.y, r_mul * s, r_mul * 0.85 * s, 0.0, dot_col, body_mask);
            }
        }
    }
}

/// Draws Orca's iconic soft pale silver-grey saddle patch behind the dorsal fin across the upper back.
fn draw_orca_saddle_patch(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));
    let right_w = rot(Vec3::new(0.0, 0.0, 1.0));

    let saddle_col = Color::from_rgba8(146, 158, 174, 215);
    let saddle_hi = Color::from_rgba8(178, 188, 202, 155);

    // Smooth teardrop-shaped saddle wrapping gently behind the dorsal fin (`t = 3.3 .. 4.9`)
    let stations: [(f32, f32); 5] = [
        (3.30, 0.42),
        (3.68, 0.78),
        (4.10, 0.86),
        (4.52, 0.62),
        (4.92, 0.28),
    ];
    let mut left_pts: Vec<(f32, f32)> = Vec::with_capacity(5);
    let mut right_pts: Vec<(f32, f32)> = Vec::with_capacity(5);
    for &(ts, span) in &stations {
        let (center, rad) = sample_spine(pose, ts);
        let mut ring_vis: Vec<(f32, f32)> = Vec::with_capacity(7);
        for k in 0..7 {
            let frac = (k as f32 / 6.0) * 2.0 - 1.0;
            let ang = frac * span;
            let (sa, ca) = ang.sin_cos();
            let n_w = up_w.scale(ca).add(right_w.scale(sa)).normalized();
            if n_w.dot(vdir) > -0.05 {
                let sp = proj(center.add(n_w.scale(rad * 0.94)));
                ring_vis.push((sp.x, sp.y));
            }
        }
        if ring_vis.len() >= 2 {
            left_pts.push(ring_vis[0]);
            right_pts.push(*ring_vis.last().unwrap());
        }
    }

    if left_pts.len() >= 2 {
        let mut pb = PathBuilder::new();
        pb.move_to(left_pts[0].0, left_pts[0].1);
        for i in 1..left_pts.len() {
            let prev = left_pts[i - 1];
            let curr = left_pts[i];
            pb.quad_to(prev.0, prev.1, 0.5 * (prev.0 + curr.0), 0.5 * (prev.1 + curr.1));
        }
        let lt = *left_pts.last().unwrap();
        let rb = *right_pts.last().unwrap();
        pb.line_to(lt.0, lt.1);
        pb.line_to(rb.0, rb.1);
        for i in (0..right_pts.len() - 1).rev() {
            let prev = right_pts[i + 1];
            let curr = right_pts[i];
            pb.quad_to(prev.0, prev.1, 0.5 * (prev.0 + curr.0), 0.5 * (prev.1 + curr.1));
        }
        pb.line_to(right_pts[0].0, right_pts[0].1);
        pb.close();

        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(saddle_col);
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
        }
    }

    if up_w.dot(vdir) > 0.12 {
        let (c_a, r_a) = sample_spine(pose, 3.85);
        let (c_b, r_b) = sample_spine(pose, 4.45);
        let p_a = proj(c_a.add(up_w.scale(r_a * 0.88)));
        let p_b = proj(c_b.add(up_w.scale(r_b * 0.88)));
        stroke_line_masked(pixmap, p_a.x, p_a.y, p_b.x, p_b.y, 2.1 * s, saddle_hi, body_mask);
    }
}

/// Draws Orca's iconic crisp pure-white oval eye patch behind & slightly above each eye,
/// plus the bold snowy-white rear flank blaze sweeping up onto the sides behind the pectoral fins!
fn draw_orca_eye_patches_and_flank_blaze(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);
    let rot_body = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let rot_head = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.head_pitch).rotate_y(pose.head_yaw);

    // 1. Sweeping pure-white rear flank blaze (`spine[3.8]` -> `spine[5.2]` curving smoothly upward-back)
    let fwd_b = rot_body(Vec3::new(1.0, 0.0, 0.0));
    let up_b = rot_body(Vec3::new(0.0, 1.0, 0.0));
    let (flank_c, flank_r) = sample_spine(pose, 4.45);
    for side in [-1.0_f32, 1.0_f32] {
        let n_w = rot_body(Vec3::new(-0.08, -0.06, side)).normalized();
        let facing = n_w.dot(vdir);
        if facing <= 0.22 {
            continue;
        }
        let center_w = flank_c.add(n_w.scale(flank_r * 0.88));
        let cp = proj(center_w);
        // Swoop backward and upward toward the dorsal tail side
        let axis_w = fwd_b.scale(-1.0).add(up_b.scale(0.42)).normalized();
        let ap = proj(center_w.add(axis_w.scale(6.0)));
        let tilt = (ap.y - cp.y).atan2(ap.x - cp.x);
        let axis_len = ((ap.x - cp.x).hypot(ap.y - cp.y) / (6.0 * s)).clamp(0.30, 1.0);
        let rx = 7.4 * s * axis_len;
        let ry = 2.75 * s * (0.45 + 0.55 * facing);
        fill_ellipse_rot(pixmap, cp.x, cp.y, rx, ry, tilt, pal.belly, body_mask);
    }

    if pose.submerge > 0.55 {
        return;
    }

    // 2. Iconic crisp pure-white oval eye patch behind & slightly above each eye!
    let patch_anchor = pose.spine[1].lerp(pose.spine[2], 0.42);
    let patch_r = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.42);
    let fwd_h = rot_head(Vec3::new(1.0, 0.0, 0.0));
    let up_h = rot_head(Vec3::new(0.0, 1.0, 0.0));

    for side in [-1.0_f32, 1.0_f32] {
        let local_n = Vec3::new(0.08, 0.36, side * 0.93).normalized();
        let world_n = rot_head(local_n).normalized();
        let facing = world_n.dot(vdir);
        if facing <= 0.18 {
            continue;
        }
        let center_w = patch_anchor.add(world_n.scale(patch_r * 0.88));
        let cp = proj(center_w);
        let axis_w = fwd_h.scale(-1.0).add(up_h.scale(0.16)).normalized();
        let ap = proj(center_w.add(axis_w.scale(5.0)));
        let tilt = (ap.y - cp.y).atan2(ap.x - cp.x);
        let axis_len = ((ap.x - cp.x).hypot(ap.y - cp.y) / (5.0 * s)).clamp(0.28, 1.0);
        let rx = 5.4 * s * axis_len;
        let ry = 2.35 * s * (0.48 + 0.52 * facing);
        fill_ellipse_rot(pixmap, cp.x, cp.y, rx, ry, tilt, pal.belly, body_mask);
    }
}

/// Draws the 100%-opaque creamy-white belly countershading + variant dorsal markings clipped inside the SDF mask,
/// accurately transforming in 3D across all yaws AND full 360° barrel rolls (`rotate_x`).
fn draw_belly_and_shading(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vdir = view_dir();
    let proj = |p: Vec3| project(p, origin, s);

    // Local body basis vectors rotated into world space
    let rot = |v: Vec3| v.rotate_x(pose.roll).rotate_z(pose.pitch).rotate_y(pose.yaw);
    let up_w = rot(Vec3::new(0.0, 1.0, 0.0));
    let right_w = rot(Vec3::new(0.0, 0.0, 1.0));
    let belly_w = up_w.scale(-1.0);

    // 1. Subtle deeper dorsal ridge shading & glossy highlight on upper back
    let dorsal_facing = up_w.dot(vdir);
    if dorsal_facing > -0.45 {
        for i in 0..pose.spine.len() - 1 {
            let r0 = pose.spine_radii[i];
            let r1 = pose.spine_radii[i + 1];
            let p0 = proj(pose.spine[i].add(up_w.scale(r0 * 0.62)));
            let p1 = proj(pose.spine[i + 1].add(up_w.scale(r1 * 0.62)));
            stroke_line_masked(
                pixmap,
                p0.x,
                p0.y,
                p1.x,
                p1.y,
                (r0 + r1) * 0.28 * s,
                pal.dorsal_deep,
                body_mask,
            );
        }
        // Soft curved specular sheen high along the rounded upper flank
        let h0 = proj(pose.spine[1].add(up_w.scale(pose.spine_radii[1] * 0.44)));
        let h1 = proj(pose.spine[3].add(up_w.scale(pose.spine_radii[3] * 0.46)));
        let h2 = proj(pose.spine[5].add(up_w.scale(pose.spine_radii[5] * 0.36)));
        let hi_w = if pose.variant == SharkVariant::Orca {
            2.9 * s
        } else {
            2.4 * s
        };
        stroke_quad_masked(
            pixmap,
            (h0.x, h0.y),
            (h1.x, h1.y),
            (h2.x, h2.y),
            hi_w,
            pal.dorsal_hi,
            body_mask,
        );

        // Orca glossy sheen on the tall dramatic black dorsal fin
        if pose.variant == SharkVariant::Orca {
            let d0 = proj(pose.dorsal[0].lerp(pose.dorsal[1], 0.45));
            let d1 = proj(pose.dorsal[1].lerp(pose.dorsal[2], 0.55));
            stroke_line_masked(pixmap, d0.x, d0.y, d1.x, d1.y, 1.9 * s, pal.dorsal_hi, body_mask);
        }

        // Hammerhead dorsal sheen along the top of the T-shaped cephalofoil
        if let Some((h_pts, h_r)) = pose.hammer {
            let hl = proj(h_pts[0].add(up_w.scale(h_r[0] * 0.36)));
            let hc = proj(h_pts[2].add(up_w.scale(h_r[2] * 0.42)));
            let hr = proj(h_pts[4].add(up_w.scale(h_r[4] * 0.36)));
            stroke_quad_masked(pixmap, (hl.x, hl.y), (hc.x, hc.y), (hr.x, hr.y), 2.0 * s, pal.dorsal_hi, body_mask);
        }
    }

    // 1b. Variant dorsal coat markings (drawn BEFORE the white belly so they stay strictly on the dorsal coat!)
    match pose.variant {
        SharkVariant::WhaleShark => draw_whale_shark_markings(pixmap, pose, origin, s, body_mask),
        SharkVariant::Orca => draw_orca_saddle_patch(pixmap, pose, origin, s, body_mask),
        SharkVariant::Classic | SharkVariant::Hammerhead => {}
    }

    // 2. When barrel-rolled belly-up (belly facing viewer), tint underside of pectoral fins creamy-white!
    let belly_view = belly_w.dot(vdir);
    if belly_view > 0.18 && pose.variant != SharkVariant::Orca {
        for pec in [&pose.pec_l, &pose.pec_r] {
            let p0 = proj(pec[0]);
            let p1 = proj(pec[1]);
            let p2 = proj(pec[2]);
            let p3 = proj(pec[3]);
            let mut pb = PathBuilder::new();
            pb.move_to(p0.x, p0.y);
            pb.line_to(p1.x, p1.y);
            pb.line_to(p2.x, p2.y);
            pb.line_to(p3.x, p3.y);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(pal.belly_shade);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
            }
        }
    }

    // 2b. Hammerhead smooth ventral countershading across the lower underside of the T-shaped cephalofoil!
    if let Some((h_pts, h_r)) = pose.hammer {
        if belly_view > -0.25 {
            let mut hb_top: Vec<(f32, f32)> = Vec::with_capacity(5);
            let mut hb_bot: Vec<(f32, f32)> = Vec::with_capacity(5);
            for i in 0..5 {
                let p_u = proj(h_pts[i].add(belly_w.scale(h_r[i] * 0.52)));
                let p_b = proj(h_pts[i].add(belly_w.scale(h_r[i] * 1.18)));
                hb_top.push((p_u.x, p_u.y));
                hb_bot.push((p_b.x, p_b.y));
            }
            let mut pb = PathBuilder::new();
            pb.move_to(hb_top[0].0, hb_top[0].1);
            for p in &hb_top[1..] {
                pb.line_to(p.0, p.1);
            }
            for p in hb_bot.iter().rev() {
                pb.line_to(p.0, p.1);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(pal.belly);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), body_mask);
            }
        }
    }

    // 3. Seamless single-polygon 100%-opaque creamy-white belly silhouette (ZERO internal grid seams!)
    // In straight-ahead front upright view (`head_fwd_view > 0.78`), cap to front rings so rear belly
    // never paints over the forehead — without any harsh forehead cover ellipse!
    let head_fwd_view = rot(Vec3::new(1.0, 0.0, 0.0)).dot(vdir);
    let front_upright = head_fwd_view > 0.78 && belly_view < 0.20;
    let max_belly_ring = if front_upright { 2 } else { 8 };

    const N_ANG: usize = 9;
    let mut top_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut bot_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut snout_cap_pts: Vec<(f32, f32)> = Vec::new();
    let mut tail_cap_pts: Vec<(f32, f32)> = Vec::new();

    for i in 0..max_belly_ring {
        let r = pose.spine_radii[i];
        let base_ang = match pose.variant {
            // Orca: crisp snowy chin/throat/belly swooping dramatically UP onto the rear flanks (`i = 4..5`)!
            SharkVariant::Orca => match i {
                0 => 0.72,
                1 => 1.04,
                2 => 1.02,
                3 => 1.06,
                4 => 1.40, // iconic white rear flank blaze!
                5 => 1.46,
                6 => 0.68,
                _ => 0.45,
            },
            SharkVariant::WhaleShark => match i {
                0 => 0.90,
                1 => 1.08,
                2..=3 => 1.12,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Hammerhead => match i {
                0 => 0.80,
                1 => 1.04,
                2..=3 => 1.14,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Classic => match i {
                0 => 0.70, // sleek pointed nose tip stays blue on top, creamy underneath
                1 => 1.04, // cleanly below eye & gills
                2..=3 => 1.15,
                4..=5 => 1.04,
                _ => 0.78,
            },
        };

        let mut vis_pts: Vec<(f32, f32)> = Vec::with_capacity(N_ANG);
        for k in 0..N_ANG {
            let frac = (k as f32 / (N_ANG - 1) as f32) * 2.0 - 1.0; // -1.0 .. +1.0
            let eff_ang = frac * base_ang;
            let (sa, ca) = eff_ang.sin_cos();
            // Push ventral bottom slightly outward so it fills cleanly to the SDF mask edge with zero blue fringe!
            let boost = lerp(1.24, 1.02, frac.abs().powf(1.4));
            let dir_w = belly_w.scale(ca).add(right_w.scale(sa)).normalized();
            if dir_w.dot(vdir) > -0.18 {
                let wp = pose.spine[i].add(dir_w.scale(r * boost));
                let sp = proj(wp);
                vis_pts.push((sp.x, sp.y));
            }
        }

        if vis_pts.len() >= 2 {
            top_edge.push(vis_pts[0]);
            bot_edge.push(*vis_pts.last().unwrap());
            if i == 0 {
                snout_cap_pts = vis_pts;
            } else if i + 1 == max_belly_ring {
                tail_cap_pts = vis_pts;
            }
        }
    }

    if top_edge.len() >= 2 {
        let mut pb = PathBuilder::new();
        if snout_cap_pts.len() >= 2 {
            pb.move_to(snout_cap_pts[0].0, snout_cap_pts[0].1);
        } else {
            pb.move_to(top_edge[0].0, top_edge[0].1);
        }

        for idx in 1..top_edge.len() {
            let prev = top_edge[idx - 1];
            let curr = top_edge[idx];
            let mx = 0.5 * (prev.0 + curr.0);
            let my = 0.5 * (prev.1 + curr.1);
            pb.quad_to(prev.0, prev.1, mx, my);
        }
        let last_top = *top_edge.last().unwrap();
        pb.line_to(last_top.0, last_top.1);

        for p in tail_cap_pts.iter().skip(1) {
            pb.line_to(p.0, p.1);
        }

        let last_bot = *bot_edge.last().unwrap();
        pb.line_to(last_bot.0, last_bot.1);
        for idx in (0..bot_edge.len() - 1).rev() {
            let prev = bot_edge[idx + 1];
            let curr = bot_edge[idx];
            let mx = 0.5 * (prev.0 + curr.0);
            let my = 0.5 * (prev.1 + curr.1);
            pb.quad_to(prev.0, prev.1, mx, my);
        }
        pb.line_to(bot_edge[0].0, bot_edge[0].1);

        for p in snout_cap_pts.iter().rev().skip(1) {
            pb.line_to(p.0, p.1);
        }
        pb.close();

        if let Some(belly_path) = pb.finish() {
            let mut belly_paint = Paint::default();
            belly_paint.set_color(pal.belly);
            belly_paint.anti_alias = true;
            pixmap.fill_path(&belly_path, &belly_paint, FillRule::Winding, Transform::identity(), body_mask);
        }
    }

    // Soft creamy lower-jaw / chin cap tucked cleanly beneath the snout (never bulging over the pointed nose!)
    let snout_dir = rot(Vec3::new(1.0, -0.35, 0.0)).normalized();
    if snout_dir.dot(vdir) > -0.10 || belly_view > 0.05 {
        let chin_anchor = pose.spine[0].lerp(pose.spine[1], 0.40);
        let chin_r = lerp(pose.spine_radii[0], pose.spine_radii[1], 0.40);
        let chin_p = proj(chin_anchor.add(belly_w.scale(chin_r * 0.78)));
        let rx_mul = if pose.variant == SharkVariant::WhaleShark { 1.25 } else { 0.85 };
        fill_ellipse_rot(
            pixmap,
            chin_p.x,
            chin_p.y,
            chin_r * rx_mul * s,
            chin_r * 0.56 * s,
            0.0,
            pal.belly,
            body_mask,
        );
    }

    // Orca iconic pure-white oval eye patch + sweeping rear flank blaze (drawn cleanly over black & belly!)
    if pose.variant == SharkVariant::Orca {
        draw_orca_eye_patches_and_flank_blaze(pixmap, pose, pal, origin, s, body_mask);
    }

    // Subtle plump tummy center contour accent on belly-up barrel roll
    if belly_view > 0.42 {
        stroke_quad_masked(
            pixmap,
            (spine_p[1].x, spine_p[1].y),
            (spine_p[3].x, spine_p[3].y),
            (spine_p[5].x, spine_p[5].y),
            1.1 * s,
            pal.belly_shade,
            body_mask,
        );
    }
}

/// Draws subtle internal depth rims separating foreground pectoral fins & dorsal fin from torso.
fn draw_fin_depth_rims(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let body_depth = spine_p[2].depth;
    let rim_w = 1.05 * s;

    for pec in [&pose.pec_l, &pose.pec_r] {
        let p0 = proj(pec[0]);
        let p1 = proj(pec[1]);
        let p3 = proj(pec[3]);
        // Only accent the foreground pectoral fin crease
        if p1.depth > body_depth + 3.0 {
            stroke_quad_masked(
                pixmap,
                (p0.x, p0.y),
                ((p0.x + p3.x) * 0.5, (p0.y + p3.y) * 0.5 + 1.2 * s),
                (p3.x, p3.y),
                rim_w,
                pal.ink,
                body_mask,
            );
        }
    }
}

/// Draws subtle curved gill slits on visible cheeks, cute expressive sticker eyes (strictly hidden on back views
/// and clipped to `body_mask`), and the wide playful open-mouth bite with pink interior & tidy white teeth!
fn draw_shark_face_and_gills(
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

    // 1. Subtle 3 curved gill slits on visible cheek (between spine[1] and spine[2], behind mouth!)
    // Skipped for Orca (marine mammal without gills).
    let up_w = rot_body(Vec3::new(0.0, 1.0, 0.0));
    let fwd_w = rot_body(Vec3::new(1.0, 0.0, 0.0));
    if pose.variant != SharkVariant::Orca {
        for side in [-1.0_f32, 1.0_f32] {
            let cheek_n = rot_body(Vec3::new(0.14, 0.08, side)).normalized();
            let facing = cheek_n.dot(vdir);
            if facing > 0.24 {
                let anchor = pose.spine[1].lerp(pose.spine[2], 0.64);
                let r_cheek = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.64) * 0.88;
                for g in 0..3 {
                    let offset_x = (1.0 - g as f32) * 2.45;
                    let center = anchor
                        .add(fwd_w.scale(offset_x))
                        .add(cheek_n.scale(r_cheek))
                        .add(up_w.scale(0.55));
                    let top = proj(center.add(up_w.scale(2.45)));
                    let mid = proj(center.add(fwd_w.scale(-0.90)));
                    let bot = proj(center.add(up_w.scale(-2.15)));
                    stroke_quad_masked(
                        pixmap,
                        (top.x, top.y),
                        (mid.x, mid.y),
                        (bot.x, bot.y),
                        1.10 * s * facing.clamp(0.65, 1.0),
                        pal.gill,
                        body_mask,
                    );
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
                    // Wide-set on the outer corners of the broad gently-flattened snout!
                    let eye_anchor = pose.spine[1].lerp(pose.spine[0], 0.56);
                    let local_n = Vec3::new(0.38, 0.26, side * 0.89).normalized();
                    let wn = rot_head(local_n).normalized();
                    let ew = eye_anchor.add(rot_head(Vec3::new(0.8, 1.9, side * 7.8)));
                    (ew, wn, 2.80, 3.15)
                }
                _ => {
                    // Classic & Orca: tucked cleanly on upper-mid cheek behind the sleek pointed snout,
                    // well above the white belly boundary!
                    let eye_anchor = pose.spine[1].lerp(pose.spine[0], 0.22);
                    let r_anchor = lerp(pose.spine_radii[1], pose.spine_radii[0], 0.22);
                    let eye_el = 0.36_f32;
                    let eye_az = 1.06_f32;
                    let local_n = Vec3::new(
                        eye_el.cos() * eye_az.cos(),
                        eye_el.sin(),
                        side * eye_el.cos() * eye_az.sin(),
                    );
                    let wn = rot_head(local_n).normalized();
                    let ew = eye_anchor.add(wn.scale(r_anchor * 0.84));
                    (ew, wn, 2.95, 3.40)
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
    // Strictly front-hemisphere culled so it NEVER appears on back views.
    let mouth_facing = head_fwd_facing;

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
            // Variant-tuned 3D ventral snout recess mouth anchors (cleanly ahead of gills!)
            let (m_tip_3d, m_l_3d, m_r_3d) = match pose.variant {
                SharkVariant::WhaleShark => (
                    // Iconic wide terminal front-facing gentle Whale Shark smile!
                    pose.spine[0].add(rot_head(Vec3::new(3.1, -2.1, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(-0.6, -2.3, -7.2))),
                    pose.spine[0].add(rot_head(Vec3::new(-0.6, -2.3, 7.2))),
                ),
                SharkVariant::Hammerhead => (
                    // Tucked cleanly on the ventral snout recess just behind the hammer bridge
                    head_center.add(rot_head(Vec3::new(6.8, -2.5, 0.0))),
                    head_center.add(rot_head(Vec3::new(2.4, -3.1, -4.3))),
                    head_center.add(rot_head(Vec3::new(2.4, -3.1, 4.3))),
                ),
                SharkVariant::Classic | SharkVariant::Orca => (
                    // Tucked cleanly beneath the sleek overhanging pointed snout, well forward of the gills!
                    head_center.add(rot_head(Vec3::new(7.4, -2.0, 0.0))),
                    head_center.add(rot_head(Vec3::new(2.2, -3.0, -4.4))),
                    head_center.add(rot_head(Vec3::new(2.2, -3.0, 4.4))),
                ),
            };

            let m_mid = proj(m_tip_3d);
            let m_l = proj(m_l_3d);
            let m_r = proj(m_r_3d);

            if mouth_facing > 0.34 {
                // Front / 3/4 view cute grin curving naturally along head-down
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
            } else {
                // Side view clean tucked grin from near mouth corner forward to ventral snout tip
                let near_corner = if m_r.depth >= m_l.depth { m_r } else { m_l };
                let bow = 1.05 * s;
                stroke_quad_masked(
                    pixmap,
                    (near_corner.x, near_corner.y),
                    (
                        (near_corner.x + m_mid.x) * 0.5 + down_2d.0 * bow,
                        (near_corner.y + m_mid.y) * 0.5 + down_2d.1 * bow,
                    ),
                    (m_mid.x, m_mid.y),
                    1.25 * s,
                    pal.ink,
                    body_mask,
                );
            }
        } else {
            // WIDE PLAYFUL OPEN-MOUTH BITE CHOMP!
            let (u_front_3d, l_front_3d, m_left_3d, m_right_3d) = match pose.variant {
                SharkVariant::WhaleShark => (
                    pose.spine[0].add(rot_head(Vec3::new(3.3, -0.8 + open * 1.4, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(1.2, -3.8 - open * 4.8, 0.0))),
                    pose.spine[0].add(rot_head(Vec3::new(-1.4, -2.4, -7.8))),
                    pose.spine[0].add(rot_head(Vec3::new(-1.4, -2.4, 7.8))),
                ),
                SharkVariant::Hammerhead => (
                    head_center.add(rot_head(Vec3::new(7.4, -1.2 + open * 1.4, 0.0))),
                    head_center.add(rot_head(Vec3::new(4.6, -4.2 - open * 4.8, 0.0))),
                    head_center.add(rot_head(Vec3::new(1.6, -3.0, -5.0))),
                    head_center.add(rot_head(Vec3::new(1.6, -3.0, 5.0))),
                ),
                SharkVariant::Classic | SharkVariant::Orca => (
                    head_center.add(rot_head(Vec3::new(7.8, -2.3 + open * 0.35, 0.0))),
                    head_center.add(rot_head(Vec3::new(4.8, -4.7 - open * 4.5, 0.0))),
                    head_center.add(rot_head(Vec3::new(1.8, -3.7, -5.0))),
                    head_center.add(rot_head(Vec3::new(1.8, -3.7, 5.0))),
                ),
            };

            let uf = proj(u_front_3d);
            let lf = proj(l_front_3d);
            let ml = proj(m_left_3d);
            let mr = proj(m_right_3d);

            let is_frontish = mouth_facing > 0.28;
            let (p_left, p_right) = if is_frontish {
                (ml, mr)
            } else {
                let hinge = if mr.depth >= ml.depth { mr } else { ml };
                (hinge, uf)
            };

            let u_ctrl_front = (uf.x - down_2d.0 * 1.1 * s, uf.y - down_2d.1 * 1.1 * s);
            let l_ctrl_front = (lf.x + down_2d.0 * 1.6 * s, lf.y + down_2d.1 * 1.6 * s);
            let mid_u_side = (
                (p_left.x + uf.x) * 0.5 - down_2d.0 * 1.3 * s,
                (p_left.y + uf.y) * 0.5 - down_2d.1 * 1.3 * s,
            );
            let mid_l_side = (
                (p_left.x + lf.x) * 0.5 + down_2d.0 * 1.3 * s,
                (p_left.y + lf.y) * 0.5 + down_2d.1 * 1.3 * s,
            );

            let mut mpb = PathBuilder::new();
            if is_frontish {
                mpb.move_to(p_left.x, p_left.y);
                mpb.quad_to(u_ctrl_front.0, u_ctrl_front.1, p_right.x, p_right.y);
                mpb.quad_to(l_ctrl_front.0, l_ctrl_front.1, p_left.x, p_left.y);
            } else {
                // Clean side-profile shark chomp wedge tucked neatly beneath the overhanging snout
                mpb.move_to(p_left.x, p_left.y);
                mpb.quad_to(mid_u_side.0, mid_u_side.1, uf.x, uf.y);
                mpb.quad_to(
                    (uf.x + lf.x) * 0.5 + (uf.x - p_left.x) * 0.12,
                    (uf.y + lf.y) * 0.5,
                    lf.x,
                    lf.y,
                );
                mpb.quad_to(mid_l_side.0, mid_l_side.1, p_left.x, p_left.y);
            }
            mpb.close();

            if let Some(mouth_path) = mpb.finish() {
                // Deep crimson-rose mouth interior clipped cleanly to body silhouette
                let mut mp = Paint::default();
                mp.set_color(pal.mouth_dark);
                mp.anti_alias = true;
                pixmap.fill_path(&mouth_path, &mp, FillRule::Winding, Transform::identity(), body_mask);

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

                    // Perpendicular tangent to down_2d for tooth base width
                    let side_2d = (-down_2d.1, down_2d.0);
                    let tooth_scale = if pose.variant == SharkVariant::WhaleShark { 0.68 } else { 1.0 };
                    let tooth_h = (2.55 * s * open * tooth_scale).clamp(1.1 * s, 3.0 * s);
                    let tooth_hw = 1.30 * s * tooth_scale;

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

                    if is_frontish {
                        for idx in 0..4 {
                            let t = 0.20 + idx as f32 * 0.20;
                            let base = eval_quad((p_left.x, p_left.y), u_ctrl_front, (p_right.x, p_right.y), t);
                            emit_tooth(pixmap, base, 1.0, 1.0, 1.0);
                        }
                        for idx in 0..3 {
                            let t = 0.28 + idx as f32 * 0.22;
                            let base = eval_quad((p_left.x, p_left.y), l_ctrl_front, (p_right.x, p_right.y), t);
                            emit_tooth(pixmap, base, -1.0, 0.82, 0.90);
                        }
                    } else {
                        for idx in 0..3 {
                            let t = 0.26 + idx as f32 * 0.25;
                            let base = eval_quad((p_left.x, p_left.y), mid_u_side, (uf.x, uf.y), t);
                            emit_tooth(pixmap, base, 1.0, 0.92, 0.85);
                        }
                        for idx in 0..2 {
                            let t = 0.34 + idx as f32 * 0.30;
                            let base = eval_quad((p_left.x, p_left.y), mid_l_side, (lf.x, lf.y), t);
                            emit_tooth(pixmap, base, -1.0, 0.78, 0.80);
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

/// Draws comic bite spark burst, barrel-roll water splash arcs, volume bubble, and loading dots.
fn draw_shark_fx(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    spine_p: &[Projected],
    origin: Vec2,
    s: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);

    // 1. Playful Bite Comic Spark FX
    if let Some((spark_world, alpha)) = pose.fx_bite_spark {
        let a = alpha.clamp(0.0, 1.0);
        let sp = proj(spark_world);
        let head_p = spine_p[1];
        let base_ang = (sp.y - head_p.y).atan2(sp.x - head_p.x);
        let halo = rgba_clamped(0.99, 0.99, 0.99, a);
        let gold = rgba_clamped(0.98, 0.78, 0.22, a);
        let aqua = rgba_clamped(0.32, 0.78, 0.96, a);

        // 4 crisp comic chomp rays
        for i in 0..4 {
            let ang = base_ang + (i as f32 - 1.5) * 0.62;
            let r0 = (4.5 + (1.0 - a) * 4.5) * s;
            let r1 = r0 + (7.0 + (i % 2) as f32 * 2.4) * s;
            let x0 = sp.x + ang.cos() * r0;
            let y0 = sp.y + ang.sin() * r0;
            let x1 = sp.x + ang.cos() * r1;
            let y1 = sp.y + ang.sin() * r1;
            let col = if i % 2 == 0 { gold } else { aqua };
            stroke_line_masked(pixmap, x0, y0, x1, y1, 3.2 * s, halo, None);
            stroke_line_masked(pixmap, x0, y0, x1, y1, 1.75 * s, col, None);
        }
        // Little 4-point snap star in center
        let sr = 3.2 * s * a;
        fill_circle(pixmap, sp.x, sp.y, sr + 1.0 * s, halo);
        fill_circle(pixmap, sp.x, sp.y, sr, gold);
    }

    // 2. Barrel Roll Water Splash Arcs swirling around the torso!
    if pose.fx_roll_splash > 0.04 {
        let a = pose.fx_roll_splash.clamp(0.0, 1.0);
        let center = spine_p[2];
        let aqua = rgba_clamped(0.34, 0.76, 0.95, 0.88 * a);
        let white = rgba_clamped(0.97, 0.99, 1.0, 0.92 * a);

        for k in 0..3 {
            let base_a = pose.roll * pose.fx_roll_dir + k as f32 * (TAU / 3.0);
            let r_arc = (24.0 + k as f32 * 4.5) * s;
            let a0 = base_a;
            let a1 = base_a + 0.55 * pose.fx_roll_dir;
            let a2 = base_a + 1.10 * pose.fx_roll_dir;

            let p0 = (center.x + a0.cos() * r_arc, center.y + a0.sin() * r_arc * 0.72);
            let p1 = (center.x + a1.cos() * r_arc * 1.12, center.y + a1.sin() * r_arc * 0.80);
            let p2 = (center.x + a2.cos() * r_arc * 0.96, center.y + a2.sin() * r_arc * 0.70);

            stroke_quad_masked(pixmap, p0, p1, p2, 3.3 * s, white, None);
            stroke_quad_masked(pixmap, p0, p1, p2, 1.85 * s, aqua, None);

            // Trailing splash droplet
            let da = a2 + 0.25 * pose.fx_roll_dir;
            let dx = center.x + da.cos() * (r_arc + 3.5 * s);
            let dy = center.y + da.sin() * (r_arc * 0.74 + 2.5 * s);
            fill_circle(pixmap, dx, dy, 2.3 * s, white);
            fill_circle(pixmap, dx, dy, 1.45 * s, aqua);
        }
    }

    // 3. Volume key comic speech bubble ("CHOMP!" / "...")
    if let Some((alpha, loud)) = pose.fx_volume_bubble {
        let a = alpha.clamp(0.0, 1.0);
        if a > 0.05 {
            let head_p = spine_p[1];
            let bx = head_p.x + 14.0 * s;
            let by = head_p.y - 42.0 * s;
            let brx = (if loud { 24.0 } else { 16.5 }) * s;
            let bry = (if loud { 10.8 } else { 8.8 }) * s;
            let white = rgba_clamped(0.98, 0.99, 1.0, a);
            let ink = rgba_clamped(0.11, 0.16, 0.23, a);

            fill_circle(pixmap, head_p.x + 6.0 * s, head_p.y - 26.0 * s, 2.0 * s, white);
            stroke_ellipse_rot(pixmap, head_p.x + 6.0 * s, head_p.y - 26.0 * s, 2.0 * s, 2.0 * s, 0.0, 1.2 * s, ink);
            fill_circle(pixmap, head_p.x + 10.0 * s, head_p.y - 31.5 * s, 2.9 * s, white);
            stroke_ellipse_rot(pixmap, head_p.x + 10.0 * s, head_p.y - 31.5 * s, 2.9 * s, 2.9 * s, 0.0, 1.25 * s, ink);

            fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, white, None);
            stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, 1.55 * s, ink);

            if loud {
                // Cute stylized "!" + shark fin wave icon inside bubble
                let w = 1.65 * s;
                stroke_quad_masked(
                    pixmap,
                    (bx - 12.0 * s, by + 3.0 * s),
                    (bx - 5.5 * s, by - 5.5 * s),
                    (bx - 1.0 * s, by + 3.0 * s),
                    w,
                    ink,
                    None,
                );
                stroke_line_masked(pixmap, bx + 5.0 * s, by - 4.5 * s, bx + 5.0 * s, by + 1.0 * s, w, ink, None);
                fill_circle(pixmap, bx + 5.0 * s, by + 3.5 * s, 1.05 * s, ink);
                stroke_line_masked(pixmap, bx + 10.0 * s, by - 4.5 * s, bx + 10.0 * s, by + 1.0 * s, w, ink, None);
                fill_circle(pixmap, bx + 10.0 * s, by + 3.5 * s, 1.05 * s, ink);
            } else {
                for i in -1..=1 {
                    fill_circle(pixmap, bx + i as f32 * 4.8 * s, by, 1.5 * s, ink);
                }
            }
        }
    }

    // 4. System loading animated rising ocean bubbles
    if pose.fx_loading > 0.05 {
        let a = pose.fx_loading.clamp(0.0, 1.0);
        let top = spine_p[3];
        for i in 0..3 {
            let cyc = (pose.fx_phase * 1.4 + i as f32 * 0.33).fract();
            let bx = top.x + (i as f32 - 1.0) * 8.5 * s + (cyc * TAU).sin() * 2.0 * s;
            let by = top.y - (26.0 + cyc * 18.0) * s;
            let r = (2.1 + (1.0 - cyc) * 1.3) * s;
            let fa = (1.0 - cyc) * a;
            fill_circle(pixmap, bx, by, r + 0.8 * s, rgba_clamped(0.96, 0.99, 1.0, fa * 0.85));
            fill_circle(pixmap, bx, by, r, rgba_clamped(0.36, 0.72, 0.92, fa * 0.90));
        }
    }
}

/// Renders the colorful 3D skeletal debug overlay when `show_bones` is enabled.
fn draw_shark_bones_overlay(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    spine_p: &[Projected],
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

    // Pectoral & pelvic fins
    for (pec, pel, col) in [
        (&pose.pec_l, &pose.pelvic_l, c_red),
        (&pose.pec_r, &pose.pelvic_r, c_cyan),
    ] {
        let pp: Vec<Projected> = pec.iter().map(|&p| proj(p)).collect();
        stroke_line_masked(pixmap, spine_p[2].x, spine_p[2].y, pp[0].x, pp[0].y, bw, col, None);
        stroke_line_masked(pixmap, pp[0].x, pp[0].y, pp[1].x, pp[1].y, bw, col, None);
        stroke_line_masked(pixmap, pp[1].x, pp[1].y, pp[2].x, pp[2].y, bw, col, None);
        stroke_line_masked(pixmap, pp[3].x, pp[3].y, pp[1].x, pp[1].y, bw, col, None);
        for &p in &pp {
            dot(pixmap, p, col);
        }

        let pl0 = proj(pel[0]);
        let pl1 = proj(pel[1]);
        stroke_line_masked(pixmap, spine_p[5].x, spine_p[5].y, pl0.x, pl0.y, bw, col, None);
        stroke_line_masked(pixmap, pl0.x, pl0.y, pl1.x, pl1.y, bw, col, None);
        dot(pixmap, pl0, col);
        dot(pixmap, pl1, col);
    }

    // Caudal fin
    let cp: Vec<Projected> = pose.caudal.iter().map(|&p| proj(p)).collect();
    stroke_line_masked(pixmap, cp[0].x, cp[0].y, cp[1].x, cp[1].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[1].x, cp[1].y, cp[2].x, cp[2].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[0].x, cp[0].y, cp[3].x, cp[3].y, bw, c_purple, None);
    stroke_line_masked(pixmap, cp[3].x, cp[3].y, cp[4].x, cp[4].y, bw, c_purple, None);
    for &p in &cp[1..5] {
        dot(pixmap, p, c_purple);
    }

    // Dorsal fin
    let dp: Vec<Projected> = pose.dorsal.iter().map(|&p| proj(p)).collect();
    stroke_line_masked(pixmap, dp[0].x, dp[0].y, dp[1].x, dp[1].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[1].x, dp[1].y, dp[2].x, dp[2].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[4].x, dp[4].y, dp[3].x, dp[3].y, bw, c_green, None);
    stroke_line_masked(pixmap, dp[3].x, dp[3].y, dp[2].x, dp[2].y, bw, c_green, None);
    for &p in &dp {
        dot(pixmap, p, c_green);
    }

    // 8-node spine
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
    for &sp in spine_p {
        dot(pixmap, sp, c_yellow);
    }
}

/// Renders the 2.5D die-cut sticker Shark onto `pixmap` (320×320 canvas convention).
pub fn render_shark(pixmap: &mut Pixmap, pose: &SharkRigPose, scale: f32, show_bones: bool) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let s = scale * 1.15;
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let pal = SharkPalette::for_variant(pose.variant);

    let proj = |p: Vec3| project(p, origin, s);

    // 1. Dynamic 3D planar ground shadow + concentric water ripple rings when dorsal-cruising!
    draw_shark_dynamic_shadow(pixmap, pose, origin, s);
    draw_water_ripples(pixmap, pose, origin, s);

    // 2. Project 3D skeleton into screen-space SDF primitives
    let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
    let dorsal_p: Vec<Projected> = pose.dorsal.iter().map(|&p| proj(p)).collect();
    let pec_l_p: Vec<Projected> = pose.pec_l.iter().map(|&p| proj(p)).collect();
    let pec_r_p: Vec<Projected> = pose.pec_r.iter().map(|&p| proj(p)).collect();
    let pel_l_p: Vec<Projected> = pose.pelvic_l.iter().map(|&p| proj(p)).collect();
    let pel_r_p: Vec<Projected> = pose.pelvic_r.iter().map(|&p| proj(p)).collect();
    let caudal_p: Vec<Projected> = pose.caudal.iter().map(|&p| proj(p)).collect();

    let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(7);
    for i in 0..spine_p.len() - 1 {
        torso_caps.push(TaperCapsule {
            ax: spine_p[i].x,
            ay: spine_p[i].y,
            ra: pose.spine_radii[i] * s,
            bx: spine_p[i + 1].x,
            by: spine_p[i + 1].y,
            rb: pose.spine_radii[i + 1] * s,
        });
    }

    // Variant head anatomy capsules (Hammerhead T-cephalofoil, WhaleShark broad snout, bite lower jaw)
    let mut head_sdf_caps: Vec<TaperCapsule> = Vec::with_capacity(pose.head_caps.len());
    for hc in &pose.head_caps {
        let pa = proj(hc.a);
        let pb = proj(hc.b);
        head_sdf_caps.push(TaperCapsule {
            ax: pa.x,
            ay: pa.y,
            ra: hc.ra * s,
            bx: pb.x,
            by: pb.y,
            rb: hc.rb * s,
        });
    }

    // Curved filled dorsal fin capsules
    let dorsal_caps = [
        TaperCapsule {
            ax: dorsal_p[0].x,
            ay: dorsal_p[0].y,
            ra: pose.dorsal_radii[0] * s,
            bx: dorsal_p[1].x,
            by: dorsal_p[1].y,
            rb: pose.dorsal_radii[1] * s,
        },
        TaperCapsule {
            ax: dorsal_p[1].x,
            ay: dorsal_p[1].y,
            ra: pose.dorsal_radii[1] * s,
            bx: dorsal_p[2].x,
            by: dorsal_p[2].y,
            rb: pose.dorsal_radii[2] * s,
        },
        TaperCapsule {
            ax: dorsal_p[4].x,
            ay: dorsal_p[4].y,
            ra: pose.dorsal_radii[4] * s,
            bx: dorsal_p[3].x,
            by: dorsal_p[3].y,
            rb: pose.dorsal_radii[3] * s,
        },
        TaperCapsule {
            ax: dorsal_p[3].x,
            ay: dorsal_p[3].y,
            ra: pose.dorsal_radii[3] * s,
            bx: dorsal_p[2].x,
            by: dorsal_p[2].y,
            rb: pose.dorsal_radii[2] * s,
        },
        TaperCapsule {
            ax: dorsal_p[0].x,
            ay: dorsal_p[0].y,
            ra: pose.dorsal_radii[0] * s,
            bx: dorsal_p[4].x,
            by: dorsal_p[4].y,
            rb: pose.dorsal_radii[4] * s,
        },
        TaperCapsule {
            ax: dorsal_p[1].x,
            ay: dorsal_p[1].y,
            ra: pose.dorsal_radii[1] * 0.9 * s,
            bx: dorsal_p[3].x,
            by: dorsal_p[3].y,
            rb: pose.dorsal_radii[3] * 0.9 * s,
        },
    ];

    // Swept pectoral & pelvic fin capsules
    let mut fin_caps: Vec<TaperCapsule> = Vec::with_capacity(12);
    for pec in [&pec_l_p, &pec_r_p] {
        fin_caps.push(TaperCapsule {
            ax: pec[0].x,
            ay: pec[0].y,
            ra: pose.pec_radii[0] * s,
            bx: pec[1].x,
            by: pec[1].y,
            rb: pose.pec_radii[1] * s,
        });
        fin_caps.push(TaperCapsule {
            ax: pec[1].x,
            ay: pec[1].y,
            ra: pose.pec_radii[1] * s,
            bx: pec[2].x,
            by: pec[2].y,
            rb: pose.pec_radii[2] * s,
        });
        fin_caps.push(TaperCapsule {
            ax: pec[3].x,
            ay: pec[3].y,
            ra: pose.pec_radii[3] * s,
            bx: pec[1].x,
            by: pec[1].y,
            rb: pose.pec_radii[1] * 0.92 * s,
        });
        fin_caps.push(TaperCapsule {
            ax: pec[0].x,
            ay: pec[0].y,
            ra: pose.pec_radii[0] * 0.9 * s,
            bx: pec[3].x,
            by: pec[3].y,
            rb: pose.pec_radii[3] * 0.9 * s,
        });
    }
    for pel in [&pel_l_p, &pel_r_p] {
        fin_caps.push(TaperCapsule {
            ax: pel[0].x,
            ay: pel[0].y,
            ra: pose.pelvic_radii[0] * s,
            bx: pel[1].x,
            by: pel[1].y,
            rb: pose.pelvic_radii[1] * s,
        });
    }

    // Asymmetric lunate crescent caudal fin capsules
    let caudal_caps = [
        TaperCapsule {
            ax: caudal_p[0].x,
            ay: caudal_p[0].y,
            ra: pose.caudal_radii[0] * s,
            bx: caudal_p[1].x,
            by: caudal_p[1].y,
            rb: pose.caudal_radii[1] * s,
        },
        TaperCapsule {
            ax: caudal_p[1].x,
            ay: caudal_p[1].y,
            ra: pose.caudal_radii[1] * s,
            bx: caudal_p[2].x,
            by: caudal_p[2].y,
            rb: pose.caudal_radii[2] * s,
        },
        TaperCapsule {
            ax: caudal_p[0].x,
            ay: caudal_p[0].y,
            ra: pose.caudal_radii[0] * s,
            bx: caudal_p[3].x,
            by: caudal_p[3].y,
            rb: pose.caudal_radii[3] * s,
        },
        TaperCapsule {
            ax: caudal_p[3].x,
            ay: caudal_p[3].y,
            ra: pose.caudal_radii[3] * s,
            bx: caudal_p[4].x,
            by: caudal_p[4].y,
            rb: pose.caudal_radii[4] * s,
        },
        TaperCapsule {
            ax: caudal_p[0].x,
            ay: caudal_p[0].y,
            ra: pose.caudal_radii[0] * s,
            bx: caudal_p[5].x,
            by: caudal_p[5].y,
            rb: pose.caudal_radii[5] * s,
        },
        TaperCapsule {
            ax: caudal_p[5].x,
            ay: caudal_p[5].y,
            ra: pose.caudal_radii[5] * s,
            bx: caudal_p[1].x,
            by: caudal_p[1].y,
            rb: pose.caudal_radii[1] * 0.9 * s,
        },
        TaperCapsule {
            ax: caudal_p[5].x,
            ay: caudal_p[5].y,
            ra: pose.caudal_radii[5] * s,
            bx: caudal_p[3].x,
            by: caudal_p[3].y,
            rb: pose.caudal_radii[3] * 0.9 * s,
        },
    ];

    // Bounding box across all primitives
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for cap in torso_caps
        .iter()
        .chain(head_sdf_caps.iter())
        .chain(dorsal_caps.iter())
        .chain(fin_caps.iter())
        .chain(caudal_caps.iter())
    {
        min_x = min_x.min(cap.ax - cap.ra).min(cap.bx - cap.rb);
        max_x = max_x.max(cap.ax + cap.ra).max(cap.bx + cap.rb);
        min_y = min_y.min(cap.ay - cap.ra).min(cap.by - cap.rb);
        max_y = max_y.max(cap.ay + cap.ra).max(cap.by + cap.rb);
    }

    let border = 2.45 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    let step = 2.0_f32;
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_head = if pose.variant == SharkVariant::Hammerhead { 1.7 * s } else { 2.6 * s };
    let k_dorsal = 2.4 * s;
    let k_fin = 2.6 * s;
    let k_caudal = 2.2 * s;

    // Waterline half-plane SDF cut when dorsal-fin cruising (`submerge > 0.08`)
    let use_water_clip = pose.submerge > 0.08;
    let water_screen_y = project(
        Vec3::new(pose.spine[3].x, pose.water_y, pose.spine[3].z),
        origin,
        s,
    )
    .y;
    // Ease the clip plane smoothly upward from below the shark to `water_screen_y` as submerge -> 1.0
    let clip_y = lerp(max_y + 18.0 * s, water_screen_y, pose.submerge.powf(0.75));
    let k_water = 1.6 * s;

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

            if !head_sdf_caps.is_empty() {
                let mut d_head = 1000.0_f32;
                for c in &head_sdf_caps {
                    d_head = d_head.min(c.dist(px, py));
                }
                d_torso = smin(d_torso, d_head, k_head);
            }

            let mut d_dorsal = 1000.0_f32;
            for c in &dorsal_caps {
                d_dorsal = d_dorsal.min(c.dist(px, py));
            }
            let mut d = smin(d_torso, d_dorsal, k_dorsal);

            let mut d_fins = 1000.0_f32;
            for c in &fin_caps {
                d_fins = d_fins.min(c.dist(px, py));
            }
            d = smin(d, d_fins, k_fin);

            let mut d_caudal = 1000.0_f32;
            for c in &caudal_caps {
                d_caudal = d_caudal.min(c.dist(px, py));
            }
            d = smin(d, d_caudal, k_caudal);

            if use_water_clip {
                // Gentle water ripple wave along the waterline cut
                let wave = ((px - origin.x) * 0.11 + pose.fx_phase * 3.2).sin() * 1.1 * s;
                let d_water = py - (clip_y + wave);
                d = smax(d, d_water, k_water);
            }

            field[row + gx] = d;
        }
    }

    // Pass 1: Crisp pure-white die-cut sticker border (`iso = border`)
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, border) {
        let mut paint = Paint::default();
        paint.set_color(pal.sticker);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);

    // Pass 2: 100%-opaque slate ocean-blue dorsal silhouette + SDF clip mask
    let mut body_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref bp) = body_path {
        let mut paint = Paint::default();
        paint.set_color(pal.dorsal);
        paint.anti_alias = true;
        pixmap.fill_path(bp, &paint, FillRule::Winding, Transform::identity(), None);

        if let Some(ref mut mask) = body_mask {
            mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
    }
    let mask_ref = body_mask.as_ref();

    // Pass 3: Clipped 100%-opaque creamy-white belly & subtle dorsal volume shading
    draw_belly_and_shading(pixmap, pose, &pal, &spine_p, origin, s, mask_ref);

    // Pass 4: Internal fin depth crease rims
    draw_fin_depth_rims(pixmap, pose, &pal, &spine_p, origin, s, mask_ref);

    // Pass 5: Gill slits, cute sticker eyes (strict back-view guard), and open-mouth bite with teeth
    draw_shark_face_and_gills(pixmap, pose, &pal, origin, s, mask_ref);

    // Pass 6: Crisp solid dark outer ink contour drawn AFTER clipped markings (~1.55 * s)
    // Guarantees zero hollow/transparent edges and vibrant die-cut sticker pop on BOTH white & dark!
    if let Some(ref bp) = body_path {
        let mut ink = Paint::default();
        ink.set_color(pal.ink);
        ink.anti_alias = true;
        let st = Stroke {
            width: 1.55 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(bp, &ink, &st, Transform::identity(), None);
    }

    // Pass 7: Foreground waterline foam crest when slicing through water
    draw_waterline_foam(pixmap, pose, origin, s);

    // Pass 8: Comic bite spark FX, barrel-roll splash arcs, volume bubble, loading bubbles
    draw_shark_fx(pixmap, pose, &spine_p, origin, s);

    // Pass 9: Optional debug skeleton overlay
    if show_bones {
        draw_shark_bones_overlay(pixmap, pose, &spine_p, origin, s);
    }
}

/// Renders the ocean-blue Classic Shark precision cursor indicator dot (backward-compatible entry point).
pub fn render_shark_cursor_dot(size: u32) -> Pixmap {
    render_shark_cursor_dot_for_variant(size, SharkVariant::Classic)
}

/// Renders a variant-matched Shark precision cursor indicator dot in NyanTouch's 2.5D die-cut sticker style.
pub fn render_shark_cursor_dot_for_variant(size: u32, variant: SharkVariant) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;
    let pal = SharkPalette::for_variant(variant);

    // Soft planar ground shadow underneath dot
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
            rgba_clamped(0.0, 0.0, 0.0, alpha),
            None,
        );
    }

    let r_core = 4.1 * s;
    let r_border = r_core + 1.55 * s;
    // Die-cut white outer sticker border
    fill_circle(&mut pm, c, c, r_border, pal.sticker);
    // Solid dorsal core
    fill_circle(&mut pm, c, c, r_core, pal.dorsal);

    // Creamy-white lower belly crescent & variant accents clipped inside core
    if let Some(core_path) = PathBuilder::from_circle(c, c, r_core) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&core_path, FillRule::Winding, true, Transform::identity());
            fill_ellipse_rot(
                &mut pm,
                c,
                c + 2.6 * s,
                4.2 * s,
                2.6 * s,
                0.0,
                pal.belly,
                Some(&mask),
            );
            match variant {
                SharkVariant::WhaleShark => {
                    let dot = Color::from_rgba8(248, 246, 236, 245);
                    fill_ellipse_rot(&mut pm, c - 1.4 * s, c - 1.5 * s, 0.65 * s, 0.65 * s, 0.0, dot, Some(&mask));
                    fill_ellipse_rot(&mut pm, c + 0.9 * s, c - 2.0 * s, 0.60 * s, 0.60 * s, 0.0, dot, Some(&mask));
                    fill_ellipse_rot(&mut pm, c + 1.8 * s, c - 0.5 * s, 0.55 * s, 0.55 * s, 0.0, dot, Some(&mask));
                }
                SharkVariant::Orca => {
                    fill_ellipse_rot(
                        &mut pm,
                        c + 1.3 * s,
                        c - 1.1 * s,
                        1.35 * s,
                        0.68 * s,
                        -0.25,
                        pal.belly,
                        Some(&mask),
                    );
                }
                _ => {
                    stroke_quad_masked(
                        &mut pm,
                        (c - 2.3 * s, c - 1.5 * s),
                        (c - 0.6 * s, c - 2.9 * s),
                        (c + 1.6 * s, c - 2.2 * s),
                        0.75 * s,
                        pal.dorsal_hi,
                        Some(&mask),
                    );
                }
            }
        }
    }

    // Crisp dark marine-ink rim around core so it pops on white AND dark backgrounds
    stroke_ellipse_rot(&mut pm, c, c, r_core, r_core, 0.0, 0.85 * s, pal.ink);
    pm
}

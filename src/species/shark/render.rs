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

use super::{SharkEyeMode, SharkRigPose};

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
    blush: Color,
    mouth_dark: Color,
    tongue: Color,
    teeth: Color,
}

impl Default for SharkPalette {
    fn default() -> Self {
        Self {
            // Slate ocean-blue / blue-grey dorsal coat (#4E789C)
            dorsal: Color::from_rgba8(78, 120, 156, 255),
            dorsal_deep: Color::from_rgba8(60, 96, 130, 255),
            dorsal_hi: Color::from_rgba8(94, 138, 174, 255),
            // Crisp 100%-opaque creamy-white belly (#F4F7FA)
            belly: Color::from_rgba8(244, 247, 250, 255),
            belly_shade: Color::from_rgba8(224, 232, 240, 255),
            // Crisp dark marine-ink contour so the sticker pops on pure white AND dark charcoal
            ink: Color::from_rgba8(28, 42, 58, 255),
            // Pure die-cut white sticker border
            sticker: Color::from_rgba8(250, 251, 252, 255),
            gill: Color::from_rgba8(42, 68, 94, 225),
            eye_dark: Color::from_rgba8(20, 28, 40, 255),
            blush: Color::from_rgba8(244, 142, 158, 165),
            mouth_dark: Color::from_rgba8(152, 38, 60, 255),
            tongue: Color::from_rgba8(242, 132, 152, 255),
            teeth: Color::from_rgba8(255, 255, 255, 255),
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
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(20);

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

/// Draws soft concentric water ripple rings layered over the dynamic planar shadow during dorsal-fin cruising.
fn draw_water_ripples(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    if pose.submerge < 0.05 {
        return;
    }
    let a_master = ((pose.submerge - 0.05) / 0.95).clamp(0.0, 1.0);
    let sin_e = ELEVATION_RAD.sin();

    // Water surface center tracks the submerged shark's dorsal region (blended with orbit ripple center)
    let dorsal_water_p = project(
        Vec3::new(
            lerp(pose.ripple_center.x, pose.spine[3].x, 0.85),
            pose.water_y,
            lerp(pose.ripple_center.z, pose.spine[3].z, 0.85),
        ),
        origin,
        s,
    );

    // Subtle cool ocean-teal water reflection pool under the circling fin
    fill_ellipse_rot(
        pixmap,
        dorsal_water_p.x,
        dorsal_water_p.y + 1.5 * s,
        36.0 * s,
        36.0 * s * sin_e * 1.15,
        0.0,
        rgba_clamped(0.32, 0.64, 0.82, 0.16 * a_master),
        None,
    );
    fill_ellipse_rot(
        pixmap,
        dorsal_water_p.x,
        dorsal_water_p.y + 1.2 * s,
        22.0 * s,
        22.0 * s * sin_e * 1.15,
        0.0,
        rgba_clamped(0.42, 0.75, 0.92, 0.18 * a_master),
        None,
    );

    // 4 expanding concentric elliptical water ripple rings (outer aqua + inner crisp foam glint)
    let phase_base = pose.fx_phase * 0.55;
    for i in 0..4 {
        let cycle = (phase_base + i as f32 * 0.25).fract();
        let rx = lerp(12.0, 56.0, cycle) * s;
        let ry = rx * sin_e * 1.18;
        let fade = (cycle / 0.18).min(1.0) * (1.0 - cycle).powf(1.25);
        let alpha = fade * 0.56 * a_master;
        if alpha > 0.02 {
            // Soft ocean-blue outer ripple ring (visible on pure white)
            stroke_ellipse_rot(
                pixmap,
                dorsal_water_p.x,
                dorsal_water_p.y + 1.5 * s,
                rx,
                ry,
                0.0,
                (2.2 - cycle * 0.9) * s,
                rgba_clamped(0.34, 0.66, 0.86, alpha * 0.95),
            );
            // Crisp white foam glint slightly inside (visible on dark charcoal)
            stroke_ellipse_rot(
                pixmap,
                dorsal_water_p.x,
                dorsal_water_p.y + 1.0 * s,
                (rx - 1.3 * s).max(2.0),
                (ry - 0.6 * s).max(1.0),
                0.0,
                (1.15 - cycle * 0.4) * s,
                rgba_clamped(0.95, 0.98, 1.0, alpha * 0.85),
            );
        }
    }

    // Secondary smaller concentric ripple around the slicing upper tail fin tip
    let tail_water_p = project(
        Vec3::new(pose.caudal[2].x, pose.water_y, pose.caudal[2].z),
        origin,
        s,
    );
    for i in 0..2 {
        let cycle = (phase_base + 0.15 + i as f32 * 0.5).fract();
        let rx = lerp(5.5, 22.0, cycle) * s;
        let ry = rx * sin_e * 1.18;
        let fade = (cycle / 0.2).min(1.0) * (1.0 - cycle);
        let alpha = fade * 0.45 * a_master;
        if alpha > 0.02 {
            stroke_ellipse_rot(
                pixmap,
                tail_water_p.x,
                tail_water_p.y + 1.2 * s,
                rx,
                ry,
                0.0,
                1.45 * s,
                rgba_clamped(0.38, 0.70, 0.88, alpha),
            );
        }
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

/// Draws the 100%-opaque creamy-white belly countershading clipped inside the SDF mask,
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

    // 1. Subtle deeper ocean-blue dorsal ridge shading on upper back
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
        let h0 = proj(pose.spine[1].add(up_w.scale(pose.spine_radii[1] * 0.42)));
        let h1 = proj(pose.spine[3].add(up_w.scale(pose.spine_radii[3] * 0.44)));
        let h2 = proj(pose.spine[5].add(up_w.scale(pose.spine_radii[5] * 0.36)));
        stroke_quad_masked(
            pixmap,
            (h0.x, h0.y),
            (h1.x, h1.y),
            (h2.x, h2.y),
            2.4 * s,
            pal.dorsal_hi,
            body_mask,
        );
    }

    // 2. When barrel-rolled belly-up (belly facing viewer), tint underside of pectoral fins creamy-white!
    let belly_view = belly_w.dot(vdir);
    if belly_view > 0.18 {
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

    // 3. Seamless single-polygon 100%-opaque creamy-white belly silhouette (ZERO internal grid seams!)
    // Sample 9 angular stations across the ventral hemisphere [-1.38..+1.38 rad] for each spine ring,
    // determine the visible ventral boundary arc, and emit ONE single closed smooth Path clipped to body_mask.
    // In front-facing upright views, rear spine rings lie behind the head in 3D depth, so cap to front rings
    // so rear belly NEVER paints over the blue forehead!
    let head_fwd_view = rot(Vec3::new(1.0, 0.0, 0.0)).dot(vdir);
    let front_upright = head_fwd_view > 0.55 && belly_view < 0.20;
    let max_belly_ring = if front_upright { 2 } else { 8 };

    const N_ANG: usize = 9;
    let mut top_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut bot_edge: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut snout_cap_pts: Vec<(f32, f32)> = Vec::new();
    let mut tail_cap_pts: Vec<(f32, f32)> = Vec::new();

    for i in 0..max_belly_ring {
        let r = pose.spine_radii[i];
        let lateral_scale = if i == 0 {
            0.90
        } else if i <= 3 {
            1.02
        } else if i <= 5 {
            0.92
        } else {
            0.74
        };

        let mut vis_pts: Vec<(f32, f32)> = Vec::with_capacity(N_ANG);
        for k in 0..N_ANG {
            let frac = (k as f32 / (N_ANG - 1) as f32) * 2.0 - 1.0; // -1.0 .. +1.0
            let eff_ang = frac * 1.38 * lateral_scale;
            let (sa, ca) = eff_ang.sin_cos();
            // Push ventral bottom slightly outward (1.22x at bottom, 1.02x at lateral flanks) so it fills
            // cleanly to the SDF mask edge with zero blue fringe!
            let boost = lerp(1.22, 1.02, frac.abs().powf(1.4));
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
        // Start along snout cap (if present) or first top_edge point
        if snout_cap_pts.len() >= 2 {
            pb.move_to(snout_cap_pts[0].0, snout_cap_pts[0].1);
        } else {
            pb.move_to(top_edge[0].0, top_edge[0].1);
        }

        // Trace left/upper ventral edge smoothly from snout -> tail
        for idx in 1..top_edge.len() {
            let prev = top_edge[idx - 1];
            let curr = top_edge[idx];
            let mx = 0.5 * (prev.0 + curr.0);
            let my = 0.5 * (prev.1 + curr.1);
            pb.quad_to(prev.0, prev.1, mx, my);
        }
        let last_top = *top_edge.last().unwrap();
        pb.line_to(last_top.0, last_top.1);

        // Bridge smoothly across tail ventral arc
        for p in tail_cap_pts.iter().skip(1) {
            pb.line_to(p.0, p.1);
        }

        // Trace right/lower ventral edge smoothly from tail -> snout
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

        // Bridge smoothly across snout chin arc back to start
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

    // Soft rounded creamy chin cap under snout (spine[0]) when snout/belly is visible
    let snout_dir = rot(Vec3::new(1.0, -0.35, 0.0)).normalized();
    if snout_dir.dot(vdir) > -0.10 || belly_view > 0.05 {
        let chin_p = proj(pose.spine[0].add(belly_w.scale(pose.spine_radii[0] * 0.62)));
        fill_ellipse_rot(
            pixmap,
            chin_p.x,
            chin_p.y,
            pose.spine_radii[0] * 1.12 * s,
            pose.spine_radii[0] * 0.82 * s,
            0.0,
            pal.belly,
            body_mask,
        );
    }

    // In front-facing upright views, ensure the rounded slate-blue upper snout/forehead sits cleanly
    // in front of any rear ventral geometry!
    if front_upright {
        let brow_p = proj(pose.spine[1].add(up_w.scale(pose.spine_radii[1] * 0.36)));
        fill_ellipse_rot(
            pixmap,
            brow_p.x,
            brow_p.y,
            pose.spine_radii[1] * 0.96 * s,
            pose.spine_radii[1] * 0.72 * s,
            0.0,
            pal.dorsal,
            body_mask,
        );
        let crown_p = proj(pose.spine[1].add(up_w.scale(pose.spine_radii[1] * 0.56)));
        fill_ellipse_rot(
            pixmap,
            crown_p.x,
            crown_p.y,
            pose.spine_radii[1] * 0.72 * s,
            pose.spine_radii[1] * 0.42 * s,
            0.0,
            pal.dorsal_deep,
            body_mask,
        );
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

    // 1. Subtle 3 curved gill slits on visible cheek (between spine[1] and spine[2])
    let up_w = rot_body(Vec3::new(0.0, 1.0, 0.0));
    let fwd_w = rot_body(Vec3::new(1.0, 0.0, 0.0));
    for side in [-1.0_f32, 1.0_f32] {
        let cheek_n = rot_body(Vec3::new(0.18, 0.05, side)).normalized();
        let facing = cheek_n.dot(vdir);
        if facing > 0.24 {
            let anchor = pose.spine[1].lerp(pose.spine[2], 0.52);
            let r_cheek = lerp(pose.spine_radii[1], pose.spine_radii[2], 0.52) * 0.90;
            for g in 0..3 {
                let offset_x = (1.0 - g as f32) * 2.55;
                let center = anchor
                    .add(fwd_w.scale(offset_x))
                    .add(cheek_n.scale(r_cheek))
                    .add(up_w.scale(0.3));
                let top = proj(center.add(up_w.scale(2.55)));
                let mid = proj(center.add(fwd_w.scale(-0.95)));
                let bot = proj(center.add(up_w.scale(-2.35)));
                stroke_quad_masked(
                    pixmap,
                    (top.x, top.y),
                    (mid.x, mid.y),
                    (bot.x, bot.y),
                    1.15 * s * facing.clamp(0.65, 1.0),
                    pal.gill,
                    body_mask,
                );
            }
        }
    }

    // 2. Cute expressive NyanTouch sticker eyes on head (spine[1])
    // Placed back on the plump blue cheek behind the snout (eye_az = 1.00, eye_el = 0.24).
    // Strict head-forward + surface-normal facing checks guarantee eyes NEVER show on back/3/4-back views!
    let head_center = pose.spine[1];
    let head_r = pose.spine_radii[1];
    let snout_fwd = rot_head(Vec3::new(1.0, 0.0, 0.0));
    let head_fwd_facing = snout_fwd.dot(vdir);
    let eye_el = 0.24_f32;
    let eye_az = 1.00_f32;

    if head_fwd_facing > -0.22 {
        for side in [-1.0_f32, 1.0_f32] {
            let local_n = Vec3::new(
                eye_el.cos() * eye_az.cos(),
                eye_el.sin(),
                side * eye_el.cos() * eye_az.sin(),
            );
            let world_n = rot_head(local_n).normalized();
            let facing = world_n.dot(vdir);
            if facing <= 0.22 {
                continue;
            }

            let eye_world = head_center.add(world_n.scale(head_r * 0.80));
            let ep = proj(eye_world);
            let foreshorten = facing.clamp(0.45, 1.0);
            let rx = 3.10 * s * foreshorten;
            let ry = 3.55 * s;

            // Screen-space tilt tracks shark's up vector so eyes roll naturally during barrel rolls
            let up_pt = proj(eye_world.add(rot_head(Vec3::new(0.0, 4.0, 0.0))));
            let screen_up_x = up_pt.x - ep.x;
            let screen_up_y = up_pt.y - ep.y;
            let eye_tilt = screen_up_x.atan2(-screen_up_y);

            match pose.eye_mode {
                SharkEyeMode::Open => {
                    fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, eye_tilt, pal.eye_dark, body_mask);
                    let (st, ct) = eye_tilt.sin_cos();
                    let lx = -rx * 0.26 + pose.eye_look.x * 0.32 * s * foreshorten;
                    let ly = -ry * 0.28 + pose.eye_look.y * 0.22 * s;
                    let hx = ep.x + lx * ct - ly * st;
                    let hy = ep.y + lx * st + ly * ct;
                    fill_ellipse_rot(
                        pixmap,
                        hx,
                        hy,
                        (1.18 * s * foreshorten.sqrt()).max(0.75 * s),
                        1.18 * s,
                        eye_tilt,
                        Color::from_rgba8(255, 255, 255, 245),
                        body_mask,
                    );
                    let sx = ep.x + (rx * 0.24) * ct - (ry * 0.28) * st;
                    let sy = ep.y + (rx * 0.24) * st + (ry * 0.28) * ct;
                    fill_ellipse_rot(
                        pixmap,
                        sx,
                        sy,
                        0.55 * s,
                        0.55 * s,
                        eye_tilt,
                        Color::from_rgba8(255, 255, 255, 200),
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
                        pal.eye_dark,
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
                        pal.eye_dark,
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
                        pal.eye_dark,
                        body_mask,
                    );
                    stroke_line_masked(
                        pixmap,
                        ep.x + sa * r,
                        ep.y - ca * r,
                        ep.x - sa * r,
                        ep.y + ca * r,
                        1.65 * s,
                        pal.eye_dark,
                        body_mask,
                    );
                }
            }

            // Cute soft cheek blush below eye when happy / biting / barrel-rolling
            if pose.blush > 0.08 && facing > 0.30 {
                let blush_world = head_center.add(
                    rot_head(Vec3::new(0.28, -0.10, side * 0.92))
                        .normalized()
                        .scale(head_r * 0.82),
                );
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
                    2.7 * s * foreshorten,
                    1.5 * s,
                    eye_tilt,
                    col,
                    body_mask,
                );
            }
        }
    }

    // 3. Mouth: either subtle cute shark smile (closed) OR wide playful open-mouth bite with pink interior & tidy teeth!
    let mouth_facing = head_fwd_facing;

    // Visible from front, 3/4 front, and side views; hidden on back/3/4-back views!
    if mouth_facing > -0.26 {
        let open = pose.mouth_open;
        if open <= 0.08 {
            // Subtle playful shark grin curve underneath snout
            let m_center = head_center.add(rot_head(Vec3::new(4.2, -4.0, 0.0)));
            let m_l = proj(head_center.add(rot_head(Vec3::new(1.2, -3.5, -5.8))));
            let m_mid = proj(m_center);
            let m_r = proj(head_center.add(rot_head(Vec3::new(1.2, -3.5, 5.8))));

            if mouth_facing > 0.35 {
                // Front / 3/4 view cute grin
                stroke_quad_masked(
                    pixmap,
                    (m_l.x, m_l.y),
                    (m_mid.x, m_mid.y + 1.3 * s),
                    (m_r.x, m_r.y),
                    1.25 * s,
                    pal.ink,
                    body_mask,
                );
            } else {
                // Side view subtle grin from visible cheek corner toward snout tip
                let near_corner = if m_r.depth >= m_l.depth { m_r } else { m_l };
                stroke_quad_masked(
                    pixmap,
                    (near_corner.x, near_corner.y),
                    ((near_corner.x + m_mid.x) * 0.5, (near_corner.y + m_mid.y) * 0.5 + 1.2 * s),
                    (m_mid.x, m_mid.y),
                    1.25 * s,
                    pal.ink,
                    body_mask,
                );
            }
        } else {
            // WIDE PLAYFUL OPEN-MOUTH BITE CHOMP!
            let u_front_3d = head_center.add(rot_head(Vec3::new(7.4, -1.2 + open * 1.6, 0.0)));
            let l_front_3d = head_center.add(rot_head(Vec3::new(4.8, -5.6 - open * 6.8, 0.0)));
            let m_left_3d = head_center.add(rot_head(Vec3::new(-0.4, -3.4, -8.2)));
            let m_right_3d = head_center.add(rot_head(Vec3::new(-0.4, -3.4, 8.2)));

            let uf = proj(u_front_3d);
            let lf = proj(l_front_3d);
            let ml = proj(m_left_3d);
            let mr = proj(m_right_3d);

            // In pure side profile, anchor the mouth hinge at the near cheek corner;
            // in front/3/4 views, span full width between left & right mouth corners.
            let is_frontish = mouth_facing > 0.28;
            let (p_left, p_right) = if is_frontish {
                (ml, mr)
            } else {
                let hinge = if mr.depth >= ml.depth { mr } else { ml };
                (hinge, uf)
            };

            let mut mpb = PathBuilder::new();
            if is_frontish {
                mpb.move_to(p_left.x, p_left.y);
                mpb.quad_to(uf.x, uf.y - 1.2 * s, p_right.x, p_right.y);
                mpb.quad_to(lf.x, lf.y + 1.8 * s, p_left.x, p_left.y);
            } else {
                // Iconic side-profile shark chomp wedge (hinge -> upper lip -> lower jaw -> hinge)
                let mid_u_x = (p_left.x + uf.x) * 0.5;
                let mid_u_y = (p_left.y + uf.y) * 0.5 - 1.5 * s;
                let mid_l_x = (p_left.x + lf.x) * 0.5;
                let mid_l_y = (p_left.y + lf.y) * 0.5 + 1.5 * s;
                mpb.move_to(p_left.x, p_left.y);
                mpb.quad_to(mid_u_x, mid_u_y, uf.x, uf.y);
                mpb.quad_to((uf.x + lf.x) * 0.5 + (uf.x - p_left.x) * 0.14, (uf.y + lf.y) * 0.5, lf.x, lf.y);
                mpb.quad_to(mid_l_x, mid_l_y, p_left.x, p_left.y);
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
                        (uf.x - p_left.x).abs().max(5.0 * s) * 0.42
                    };
                    let tongue_ry = (lf.y - uf.y).abs().max(3.5 * s) * 0.38;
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

                    // Tidy white triangular shark teeth along upper & lower jaw!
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

                    let tooth_h = (2.7 * s * open).clamp(1.2 * s, 3.2 * s);
                    let tooth_hw = 1.35 * s;

                    if is_frontish {
                        let u_ctrl = (uf.x, uf.y - 1.2 * s);
                        let l_ctrl = (lf.x, lf.y + 1.8 * s);
                        // 4 tidy upper teeth pointing down
                        for idx in 0..4 {
                            let t = 0.20 + idx as f32 * 0.20;
                            let base = eval_quad((p_left.x, p_left.y), u_ctrl, (p_right.x, p_right.y), t);
                            let mut tpb = PathBuilder::new();
                            tpb.move_to(base.0 - tooth_hw, base.1 - 0.8 * s);
                            tpb.line_to(base.0 + tooth_hw, base.1 - 0.8 * s);
                            tpb.line_to(base.0, base.1 + tooth_h);
                            tpb.close();
                            if let Some(tp) = tpb.finish() {
                                pixmap.fill_path(&tp, &tooth_paint, FillRule::Winding, Transform::identity(), Some(&mouth_mask));
                            }
                        }
                        // 3 tidy lower teeth pointing up
                        for idx in 0..3 {
                            let t = 0.28 + idx as f32 * 0.22;
                            let base = eval_quad((p_left.x, p_left.y), l_ctrl, (p_right.x, p_right.y), t);
                            let mut tpb = PathBuilder::new();
                            tpb.move_to(base.0 - tooth_hw * 0.9, base.1 + 0.8 * s);
                            tpb.line_to(base.0 + tooth_hw * 0.9, base.1 + 0.8 * s);
                            tpb.line_to(base.0, base.1 - tooth_h * 0.82);
                            tpb.close();
                            if let Some(tp) = tpb.finish() {
                                pixmap.fill_path(&tp, &tooth_paint, FillRule::Winding, Transform::identity(), Some(&mouth_mask));
                            }
                        }
                    } else {
                        let mid_u = ((p_left.x + uf.x) * 0.5, (p_left.y + uf.y) * 0.5 - 1.5 * s);
                        let mid_l = ((p_left.x + lf.x) * 0.5, (p_left.y + lf.y) * 0.5 + 1.5 * s);
                        // 3 upper side teeth pointing down
                        for idx in 0..3 {
                            let t = 0.28 + idx as f32 * 0.25;
                            let base = eval_quad((p_left.x, p_left.y), mid_u, (uf.x, uf.y), t);
                            let mut tpb = PathBuilder::new();
                            tpb.move_to(base.0 - tooth_hw * 0.85, base.1 - 0.6 * s);
                            tpb.line_to(base.0 + tooth_hw * 0.85, base.1 - 0.6 * s);
                            tpb.line_to(base.0, base.1 + tooth_h * 0.92);
                            tpb.close();
                            if let Some(tp) = tpb.finish() {
                                pixmap.fill_path(&tp, &tooth_paint, FillRule::Winding, Transform::identity(), Some(&mouth_mask));
                            }
                        }
                        // 2 lower side teeth pointing up
                        for idx in 0..2 {
                            let t = 0.36 + idx as f32 * 0.30;
                            let base = eval_quad((p_left.x, p_left.y), mid_l, (lf.x, lf.y), t);
                            let mut tpb = PathBuilder::new();
                            tpb.move_to(base.0 - tooth_hw * 0.8, base.1 + 0.6 * s);
                            tpb.line_to(base.0 + tooth_hw * 0.8, base.1 + 0.6 * s);
                            tpb.line_to(base.0, base.1 - tooth_h * 0.78);
                            tpb.close();
                            if let Some(tp) = tpb.finish() {
                                pixmap.fill_path(&tp, &tooth_paint, FillRule::Winding, Transform::identity(), Some(&mouth_mask));
                            }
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
    let pal = SharkPalette::default();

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

/// Renders the ocean-blue Shark precision cursor indicator dot in NyanTouch's 2.5D die-cut sticker style.
pub fn render_shark_cursor_dot(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;
    let pal = SharkPalette::default();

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
    // Solid slate ocean-blue core
    fill_circle(&mut pm, c, c, r_core, pal.dorsal);

    // Creamy-white lower belly crescent & upper gloss arc clipped inside core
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

    // Crisp dark marine-ink rim around core so it pops on white AND dark backgrounds
    stroke_ellipse_rot(&mut pm, c, c, r_core, r_core, 0.0, 0.85 * s, pal.ink);
    pm
}

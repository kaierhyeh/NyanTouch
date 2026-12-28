use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{lerp, project, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
    stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule,
};
use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};

use super::{FootPose, SparrowEyeMode, SparrowPose, WingPose};

#[inline]
fn c8(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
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
fn view_dir() -> Vec3 {
    Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos())
}

#[inline]
fn body_dir_to_world(pose: &SparrowPose, local_dir: Vec3) -> Vec3 {
    local_dir
        .rotate_z(pose.body_pitch)
        .rotate_x(pose.body_roll)
        .rotate_y(pose.body_yaw)
}

#[inline]
fn body_pt_to_world(pose: &SparrowPose, local_pt: Vec3) -> Vec3 {
    let scaled = Vec3::new(
        local_pt.x * pose.squash.x,
        local_pt.y * pose.squash.y,
        local_pt.z * pose.squash.z,
    );
    scaled
        .rotate_z(pose.body_pitch)
        .rotate_x(pose.body_roll)
        .rotate_y(pose.body_yaw)
        .add(pose.body_center)
}

#[inline]
fn head_dir_to_world(pose: &SparrowPose, local_dir: Vec3) -> Vec3 {
    local_dir
        .rotate_z(pose.head_pitch_rel)
        .rotate_x(pose.head_roll_rel)
        .rotate_y(pose.head_yaw_rel)
        .rotate_z(pose.body_pitch)
        .rotate_x(pose.body_roll)
        .rotate_y(pose.body_yaw)
}

/// Projects the 3D sparrow skeleton onto floor XZ capsules and delegates to NyanTouch's shared
/// 2.5D multi-layered soft planar shadow engine (`draw_dynamic_planar_shadow`).
fn draw_sparrow_shadow(pixmap: &mut Pixmap, pose: &SparrowPose, origin: Vec2, s: f32) {
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(12);

    let (rx, rz, rh) = project_to_floor(pose.rump_pos);
    let (cx, cz, ch) = project_to_floor(pose.chest_pos);
    let att_r = 1.0 / (1.0 + rh * 0.014);
    let att_c = 1.0 / (1.0 + ch * 0.014);
    caps.push(TaperCapsule {
        ax: rx,
        ay: rz,
        ra: pose.rump_r * 0.96 * att_r,
        bx: cx,
        by: cz,
        rb: pose.chest_r * 0.96 * att_c,
    });

    let (hx, hz, hh) = project_to_floor(pose.head_pos);
    let hr = pose.head_rx * 0.80 / (1.0 + hh * 0.016);
    caps.push(TaperCapsule {
        ax: hx,
        ay: hz,
        ra: hr,
        bx: hx,
        by: hz,
        rb: hr,
    });

    // Tail shadow (when not completely tucked into a rolling ball)
    if pose.roll_blend < 0.65 {
        let (tbx, tbz, tbh) = project_to_floor(pose.tail_base);
        let (ttx, ttz, tth) = project_to_floor(pose.tail_tips[1]);
        caps.push(TaperCapsule {
            ax: tbx,
            ay: tbz,
            ra: 5.5 / (1.0 + tbh * 0.022),
            bx: ttx,
            by: ttz,
            rb: 3.4 / (1.0 + tth * 0.024),
        });
    }

    // Spread wing shadows during rapid low-altitude glide (gently widens the soft hovering oval)
    for w in &pose.wings {
        if w.spread > 0.25 {
            let mid_tip = w.shoulder.lerp(w.tip, 0.38);
            let (sx, sz, sh) = project_to_floor(w.shoulder);
            let (tx, tz, th) = project_to_floor(mid_tip);
            let k = w.spread;
            caps.push(TaperCapsule {
                ax: sx,
                ay: sz,
                ra: 3.6 * k / (1.0 + sh * 0.06),
                bx: tx,
                by: tz,
                rb: 2.0 * k / (1.0 + th * 0.065),
            });
        }
    }

    let mut contacts: Vec<(Vec3, f32)> = Vec::with_capacity(2);
    for f in &pose.feet {
        if f.contact > 0.05 {
            contacts.push((f.foot, f.contact * 0.85));
        }
    }

    draw_dynamic_planar_shadow(pixmap, &caps, &contacts, origin, s, pose.shadow_fade);
}

/// Renders the Round Sparrow onto a transparent 320x320 `Pixmap` in NyanTouch's 2.5D die-cut sticker style.
pub fn render_sparrow(pixmap: &mut Pixmap, pose: &SparrowPose, scale: f32, show_bones: bool) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let s = scale * 1.15;
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let proj = |p: Vec3| project(p, origin, s);

    let sticker_white = c8(248, 248, 245, 255);
    let outline_ink = c8(54, 34, 24, 255);
    let belly_cream = c8(245, 239, 228, 255);

    // 1. Dynamic 3D planar ground shadow
    draw_sparrow_shadow(pixmap, pose, origin, s);

    // Project core SDF primitives
    let rump_p = proj(pose.rump_pos);
    let chest_p = proj(pose.chest_pos);
    let head_p = proj(pose.head_pos);
    let center_p = proj(pose.body_center);

    let tail_base_p = proj(pose.tail_base);
    let tail_mid_p = proj(pose.tail_mid);
    let tail_tip_p = [
        proj(pose.tail_tips[0]),
        proj(pose.tail_tips[1]),
        proj(pose.tail_tips[2]),
    ];

    // Effective screen-space body radii (preserving squash/stretch volume cleanly)
    let sxz = 0.5 * (pose.squash.x + pose.squash.z);
    let rump_ell = EllipsePrim {
        cx: rump_p.x,
        cy: rump_p.y,
        rx: pose.rump_r * sxz * s,
        ry: pose.rump_r * pose.squash.y * s,
    };
    let chest_ell = EllipsePrim {
        cx: chest_p.x,
        cy: chest_p.y,
        rx: pose.chest_r * sxz * s,
        ry: pose.chest_r * pose.squash.y * s,
    };
    let head_ell = EllipsePrim {
        cx: head_p.x,
        cy: head_p.y,
        rx: pose.head_rx * (0.65 + 0.35 * sxz) * s,
        ry: pose.head_ry * (0.65 + 0.35 * pose.squash.y) * s,
    };

    // Tail SDF capsules
    let tail_caps = [
        TaperCapsule {
            ax: tail_base_p.x,
            ay: tail_base_p.y,
            ra: 7.2 * s,
            bx: tail_mid_p.x,
            by: tail_mid_p.y,
            rb: 5.8 * s,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 5.4 * s,
            bx: tail_tip_p[0].x,
            by: tail_tip_p[0].y,
            rb: 2.7 * s,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 5.8 * s,
            bx: tail_tip_p[1].x,
            by: tail_tip_p[1].y,
            rb: 3.1 * s,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 5.4 * s,
            bx: tail_tip_p[2].x,
            by: tail_tip_p[2].y,
            rb: 2.7 * s,
        },
    ];

    // Compute tight bounding box for SDF marching squares (body + head + perky tail)
    let mut min_x = rump_ell
        .cx
        .min(chest_ell.cx)
        .min(head_ell.cx)
        - pose.chest_r * 1.4 * s;
    let mut max_x = rump_ell
        .cx
        .max(chest_ell.cx)
        .max(head_ell.cx)
        + pose.chest_r * 1.4 * s;
    let mut min_y = rump_ell
        .cy
        .min(chest_ell.cy)
        .min(head_ell.cy)
        - pose.chest_r * 1.4 * s;
    let mut max_y = rump_ell
        .cy
        .max(chest_ell.cy)
        .max(head_ell.cy)
        + pose.chest_r * 1.4 * s;

    for c in &tail_caps {
        min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
        max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
        min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
        max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
    }

    let border = 2.35 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    let step = 2.0_f32;
    let k_torso = 12.5 * s;
    let k_head = lerp(11.8, 15.0, pose.puff_blend) * s;
    let k_tail = 3.2 * s;
    let k_fluff = 5.2 * s;

    // Fluffy crown ahoge tuft (2 cute soft rounded downy feathers leaning playfully back on top!)
    let head_up = head_dir_to_world(pose, Vec3::new(0.0, 1.0, 0.0)).normalized();
    let head_back = head_dir_to_world(pose, Vec3::new(-1.0, 0.0, 0.0)).normalized();
    let head_side = head_dir_to_world(pose, Vec3::new(0.0, 0.0, 1.0)).normalized();
    let tuft_scale = (1.0 - pose.roll_blend * 0.92).clamp(0.0, 1.0);
    let tuft_root = pose.head_pos.add(Vec3::new(
        head_up.x * pose.head_ry * 0.90 + head_back.x * 1.4,
        head_up.y * pose.head_ry * 0.90 + head_back.y * 1.4,
        head_up.z * pose.head_rx * 0.90 + head_back.z * 1.4,
    ));
    let tuft_tip_a = tuft_root
        .add(head_up.scale(4.6 * tuft_scale))
        .add(head_back.scale(4.4 * tuft_scale))
        .add(head_side.scale(2.2 * tuft_scale));
    let tuft_tip_b = tuft_root
        .add(head_up.scale(3.4 * tuft_scale))
        .add(head_back.scale(6.8 * tuft_scale))
        .add(head_side.scale(-1.8 * tuft_scale));
    let tr_p = proj(tuft_root);
    let ta_p = proj(tuft_tip_a);
    let tb_p = proj(tuft_tip_b);
    let tuft_caps = [
        TaperCapsule {
            ax: tr_p.x,
            ay: tr_p.y,
            ra: 3.4 * tuft_scale * s,
            bx: ta_p.x,
            by: ta_p.y,
            rb: 1.75 * tuft_scale * s,
        },
        TaperCapsule {
            ax: tr_p.x,
            ay: tr_p.y,
            ra: 2.9 * tuft_scale * s,
            bx: tb_p.x,
            by: tb_p.y,
            rb: 1.50 * tuft_scale * s,
        },
    ];

    // Plush side cheek & lower-belly fluff puffs (velvety smooth rounded orbs blended with large smin!)
    let mut fluff_puffs: [EllipsePrim; 4] = [EllipsePrim {
        cx: 0.0,
        cy: 0.0,
        rx: 1.0,
        ry: 1.0,
    }; 4];
    let cheek_puff_r = lerp(12.2, 14.5, pose.puff_blend) * s;
    let chest_puff_r = lerp(15.4, 17.6, pose.puff_blend) * s;
    for (idx, side) in [-1.0_f32, 1.0].iter().enumerate() {
        let wp = body_pt_to_world(pose, Vec3::new(3.2, 2.2, side * 15.8));
        let p = proj(wp);
        fluff_puffs[idx] = EllipsePrim {
            cx: p.x,
            cy: p.y,
            rx: cheek_puff_r,
            ry: cheek_puff_r * 0.92,
        };
    }
    let breast_p = proj(body_pt_to_world(pose, Vec3::new(10.8, -5.0, 0.0)));
    fluff_puffs[2] = EllipsePrim {
        cx: breast_p.x,
        cy: breast_p.y,
        rx: chest_puff_r,
        ry: chest_puff_r * 0.90,
    };
    let lower_rump_p = proj(body_pt_to_world(pose, Vec3::new(-9.0, -6.5, 0.0)));
    fluff_puffs[3] = EllipsePrim {
        cx: lower_rump_p.x,
        cy: lower_rump_p.y,
        rx: chest_puff_r * 0.94,
        ry: chest_puff_r * 0.88,
    };

    // Expand SDF bounds slightly to encompass crown fluff tuft & cheek puffs cleanly
    let mut bx0 = bx0;
    let mut by0 = by0;
    let mut bx1 = bx1;
    let mut by1 = by1;
    for c in &tuft_caps {
        bx0 = bx0.min((c.ax - c.ra - pad).max(0.0).floor());
        by0 = by0.min((c.ay - c.ra - pad).max(0.0).floor());
        bx1 = bx1.max((c.ax + c.ra + pad).min(w).ceil());
        by1 = by1.max((c.ay + c.ra + pad).min(h).ceil());
        bx0 = bx0.min((c.bx - c.rb - pad).max(0.0).floor());
        by0 = by0.min((c.by - c.rb - pad).max(0.0).floor());
        bx1 = bx1.max((c.bx + c.rb + pad).min(w).ceil());
        by1 = by1.max((c.by + c.rb + pad).min(h).ceil());
    }
    for fp in &fluff_puffs {
        bx0 = bx0.min((fp.cx - fp.rx - pad).max(0.0).floor());
        by0 = by0.min((fp.cy - fp.ry - pad).max(0.0).floor());
        bx1 = bx1.max((fp.cx + fp.rx + pad).min(w).ceil());
        by1 = by1.max((fp.cy + fp.ry + pad).min(h).ceil());
    }
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    // Very gentle cloud-soft pillowy puff contour (zero polygonal edges, extra plush & round!)
    let fluff_amp = lerp(0.42, 0.68, pose.puff_blend) * s * (1.0 - pose.roll_blend * 0.85);
    let fluff_phase = pose.body_yaw * 1.5 + pose.body_pitch * 2.0;

    let mut field = vec![1000.0_f32; gw * gh];
    let mut body_only_field = vec![1000.0_f32; gw * gh];
    for gy in 0..gh {
        let py = by0 + gy as f32 * step;
        let row = gy * gw;
        for gx in 0..gw {
            let px = bx0 + gx as f32 * step;
            let d_torso = smin(rump_ell.dist(px, py), chest_ell.dist(px, py), k_torso);
            let mut d_body = smin(d_torso, head_ell.dist(px, py), k_head);

            // Blend fluffy cheek & breast puffs smoothly into the round orb
            for fp in &fluff_puffs {
                d_body = smin(d_body, fp.dist(px, py), k_fluff);
            }

            // Ultra-soft cloud-like downy contour modulation (smooth sine, never polygonal!)
            let ang = (py - center_p.y).atan2(px - center_p.x);
            let lower_bias = (0.50 + 0.50 * ang.sin()).clamp(0.25, 1.0);
            let scallop = 0.5 + 0.5 * (ang * 7.0 + fluff_phase).cos();
            d_body -= fluff_amp * lower_bias * scallop;

            // Blend tiny soft crown head-tuft feathers onto top of chestnut cap
            if tuft_scale > 0.08 {
                let d_tuft = tuft_caps[0].dist(px, py).min(tuft_caps[1].dist(px, py));
                d_body = smin(d_body, d_tuft, 2.2 * s);
            }

            let mut d_tail = 1000.0_f32;
            for c in &tail_caps {
                d_tail = d_tail.min(c.dist(px, py));
            }
            let d_all = smin(d_body, d_tail, k_tail);

            body_only_field[row + gx] = d_body;
            field[row + gx] = d_all;
        }
    }

    // Pass 1: White die-cut sticker border around legs/toes, beak, exact spread wings, and body+tail SDF
    for foot in &pose.feet {
        draw_foot(pixmap, foot, origin, s, true);
    }
    draw_beak_sticker_halo(pixmap, pose, origin, s, sticker_white);
    for wing in &pose.wings {
        if wing.spread >= 0.22 {
            if let Some(wpath) = build_spread_wing_path(wing, origin, s) {
                let mut sp = Paint::default();
                sp.set_color(sticker_white);
                sp.anti_alias = true;
                let st = Stroke {
                    width: border * 2.15,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.fill_path(&wpath, &sp, FillRule::Winding, Transform::identity(), None);
                pixmap.stroke_path(&wpath, &sp, &st, Transform::identity(), None);
            }
        }
    }
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, border) {
        let mut paint = Paint::default();
        paint.set_color(sticker_white);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    // Sort legs back-to-front and draw dainty orange-ochre stick legs BEFORE the fluffy belly fill
    // so the round fluffy belly naturally overlaps the top of the thighs!
    let mut foot_order = [0usize, 1usize];
    if proj(pose.feet[0].foot).depth > proj(pose.feet[1].foot).depth {
        foot_order.swap(0, 1);
    }
    for &idx in &foot_order {
        draw_foot(pixmap, &pose.feet[idx], origin, s, false);
    }

    // Determine beak front/back sorting
    let beak_facing = head_dir_to_world(pose, Vec3::new(1.0, -0.08, 0.0)).dot(view_dir());
    let beak_in_front = beak_facing > -0.10;
    if !beak_in_front && beak_facing > -0.58 {
        // Partially peeking beak in 3/4 back views drawn behind the head!
        draw_beak(pixmap, pose, origin, s);
    }

    // Determine far vs near wings by projected depth relative to torso center
    let w0_depth = proj(pose.wings[0].elbow).depth;
    let w1_depth = proj(pose.wings[1].elbow).depth;
    let wing_is_near = [w0_depth >= center_p.depth - 2.0, w1_depth >= center_p.depth - 2.0];

    // Draw FAR wing(s) behind the main puff-ball body
    for i in 0..2 {
        if !wing_is_near[i] {
            draw_wing(pixmap, &pose.wings[i], origin, s, false);
        }
    }

    // Draw tail feathers behind body if tail is behind torso (front / 3/4 front / side views)
    let tail_in_front = tail_tip_p[1].depth > center_p.depth + 1.5;
    if !tail_in_front {
        draw_tail_feathers(pixmap, tail_base_p, tail_mid_p, &tail_tip_p, s);
    }

    // Pass 2: 100% solid opaque puff-ball body fill + clip mask
    let body_path = marching_squares_path(&body_only_field, gw, gh, bx0, by0, step, 0.0);
    let mut body_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref bp) = body_path {
        let mut paint = Paint::default();
        paint.set_color(belly_cream);
        paint.anti_alias = true;
        pixmap.fill_path(bp, &paint, FillRule::Winding, Transform::identity(), None);

        if let Some(ref mut mask) = body_mask {
            mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
    }
    let mask_ref = body_mask.as_ref();

    // Pass 3: 3D depth-sorted Eurasian tree sparrow plumage markings (clipped cleanly to body_mask!)
    draw_sparrow_plumage(pixmap, pose, origin, s, mask_ref);

    // Pass 3b: Crisp dark outer ink contour AFTER clipped markings so it pops sharply on both
    // pure white AND dark charcoal desktops!
    if let Some(ref bp) = body_path {
        let mut ink = Paint::default();
        ink.set_color(outline_ink);
        ink.anti_alias = true;
        let st = Stroke {
            width: 1.60 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(bp, &ink, &st, Transform::identity(), None);
    }

    // Draw perky tail in front of rump on 3/4 back & rear views!
    if tail_in_front {
        draw_tail_feathers(pixmap, tail_base_p, tail_mid_p, &tail_tip_p, s);
    }

    // Draw NEAR wing(s) cleanly over the body with darker wing bars & crisp dark ink contour!
    let mut near_indices: Vec<usize> = (0..2).filter(|&i| wing_is_near[i]).collect();
    near_indices.sort_by(|&a, &b| {
        proj(pose.wings[a].elbow)
            .depth
            .partial_cmp(&proj(pose.wings[b].elbow).depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in near_indices {
        draw_wing(pixmap, &pose.wings[i], origin, s, true);
    }

    // Pass 4: Face — iconic dark cheek spots, chin bib, shiny dark bead eyes (strictly front-culled!), & golden beak
    draw_sparrow_face(pixmap, pose, origin, s, mask_ref);
    if beak_in_front {
        draw_beak(pixmap, pose, origin, s);
    }

    // Pass 5: Expressive FX (wing-beat arcs, peck crumb sparks, ball-roll motion lines, Zzz, CHIRP!, loading)
    draw_sparrow_fx(pixmap, pose, head_p, center_p, origin, s);

    // Optional debug skeleton overlay
    if show_bones {
        draw_sparrow_bones(pixmap, pose, origin, s);
    }
}

/// Paints 3D depth-sorted Eurasian tree sparrow plumage lobes (cream belly, warm taupe streaked back,
/// fluffy white cheeks, and chestnut-brown crown cap) clipped strictly inside `body_mask`.
fn draw_sparrow_plumage(
    pixmap: &mut Pixmap,
    pose: &SparrowPose,
    origin: Vec2,
    s: f32,
    mask: Option<&Mask>,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let puff = pose.puff_blend;

    let belly_cream = c8(245, 239, 228, 255);
    let belly_shade = c8(231, 219, 200, 255);
    let cheek_white = c8(251, 248, 242, 255);
    let back_taupe = c8(154, 109, 74, 255);
    let back_deep = c8(130, 88, 56, 255);
    let crown_chestnut = c8(125, 75, 48, 255);
    let crown_hi = c8(150, 96, 62, 255);

    struct Lobe {
        depth: f32,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        angle: f32,
        color: Color,
    }

    let mut lobes: Vec<Lobe> = Vec::with_capacity(20);
    let push_body_lobe = |list: &mut Vec<Lobe>, local: Vec3, rx: f32, ry: f32, col: Color| {
        let wp = body_pt_to_world(pose, local);
        let p = proj(wp);
        list.push(Lobe {
            depth: p.depth,
            x: p.x,
            y: p.y,
            rx: rx * s,
            ry: ry * s,
            angle: 0.0,
            color: col,
        });
    };

    let head_pt_world = |local_dir: Vec3, dist_scale: f32| -> Vec3 {
        let wd = head_dir_to_world(pose, local_dir).normalized();
        pose.head_pos.add(Vec3::new(
            wd.x * pose.head_rx * dist_scale,
            wd.y * pose.head_ry * dist_scale,
            wd.z * pose.head_rx * dist_scale,
        ))
    };

    let push_head_lobe = |list: &mut Vec<Lobe>, local_dir: Vec3, dist: f32, rx: f32, ry: f32, col: Color| {
        let wp = head_pt_world(local_dir, dist);
        let p = proj(wp);
        list.push(Lobe {
            depth: p.depth,
            x: p.x,
            y: p.y,
            rx: rx * s,
            ry: ry * s,
            angle: 0.0,
            color: col,
        });
    };

    let puff_k = lerp(1.15, 1.32, puff);

    // 1. Soft cream underside shadow + ultra-plump cream-buff belly & puffed chest lobes
    push_body_lobe(&mut lobes, Vec3::new(0.5, -16.5, 0.0), 23.0 * puff_k, 13.0 * puff_k, belly_shade);
    push_body_lobe(&mut lobes, Vec3::new(7.5, -5.2, 0.0), 22.0 * puff_k, 19.5 * puff_k, belly_cream);
    push_body_lobe(&mut lobes, Vec3::new(12.2, 2.2, 0.0), 17.5 * puff_k, 15.5 * puff_k, belly_cream);
    for side in [-1.0_f32, 1.0] {
        push_body_lobe(
            &mut lobes,
            Vec3::new(2.2, -6.5, side * 11.8),
            16.8 * puff_k,
            14.8 * puff_k,
            belly_cream,
        );
    }

    // 2. Warm taupe-brown back mantle & shoulder saddle lobes
    push_body_lobe(&mut lobes, Vec3::new(-7.2, 7.2, 0.0), 20.5 * puff_k, 16.5 * puff_k, back_taupe);
    push_body_lobe(&mut lobes, Vec3::new(-12.8, 0.8, 0.0), 19.8 * puff_k, 16.5 * puff_k, back_taupe);
    push_body_lobe(&mut lobes, Vec3::new(-15.0, -4.8, 0.0), 16.2 * puff_k, 13.5 * puff_k, back_deep);
    for side in [-1.0_f32, 1.0] {
        push_body_lobe(
            &mut lobes,
            Vec3::new(-3.2, 4.8, side * 12.2),
            14.5 * puff_k,
            12.8 * puff_k,
            back_taupe,
        );
    }

    // 3. Fluffy bright cream-white cheeks & cloud-like downy Eurasian tree sparrow collar puffs
    for side in [-1.0_f32, 1.0] {
        push_head_lobe(
            &mut lobes,
            Vec3::new(0.42, -0.22, side * 0.86),
            0.58,
            12.6 * puff_k,
            10.8 * puff_k,
            cheek_white,
        );
        push_head_lobe(
            &mut lobes,
            Vec3::new(-0.18, -0.40, side * 0.88),
            0.66,
            9.2 * puff_k,
            7.4 * puff_k,
            cheek_white,
        );
        // Fluffy scalloped cheek-edge puff tuft bridging the white cheek into the warm flank
        push_body_lobe(
            &mut lobes,
            Vec3::new(5.5, 3.0, side * 14.5),
            9.0 * puff_k,
            8.0 * puff_k,
            cheek_white,
        );
    }
    push_head_lobe(
        &mut lobes,
        Vec3::new(0.75, -0.52, 0.0),
        0.56,
        12.0 * puff_k,
        9.4 * puff_k,
        cheek_white,
    );

    // 4. Warm chestnut-brown crown / cap & nape hood (including crown head-tuft tint!)
    push_head_lobe(
        &mut lobes,
        Vec3::new(0.32, 0.90, 0.0),
        0.64,
        15.8 * puff_k,
        11.2 * puff_k,
        crown_chestnut,
    );
    push_head_lobe(
        &mut lobes,
        Vec3::new(-0.18, 0.88, 0.0),
        0.60,
        18.2 * puff_k,
        13.2 * puff_k,
        crown_chestnut,
    );
    push_head_lobe(
        &mut lobes,
        Vec3::new(-0.84, 0.32, 0.0),
        0.58,
        15.8 * puff_k,
        13.0 * puff_k,
        crown_chestnut,
    );
    push_head_lobe(
        &mut lobes,
        Vec3::new(-0.12, 1.0, 0.0),
        0.92,
        10.5 * puff_k,
        7.5 * puff_k,
        crown_chestnut,
    );
    // Depth-sort all plumage lobes back-to-front!
    lobes.sort_by(|a, b| {
        a.depth
            .partial_cmp(&b.depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for l in &lobes {
        fill_ellipse_rot(pixmap, l.x, l.y, l.rx, l.ry, l.angle, l.color, mask);
    }

    // Subtle warm crown sheen on top of chestnut cap when crown faces camera
    let crown_top_n = head_dir_to_world(pose, Vec3::new(0.05, 1.0, 0.0)).normalized();
    if crown_top_n.dot(view_dir()) > 0.05 {
        let hi_p = proj(head_pt_world(Vec3::new(0.08, 0.96, 0.0), 0.72));
        fill_ellipse_rot(
            pixmap,
            hi_p.x,
            hi_p.y,
            9.2 * s * puff_k,
            4.8 * s * puff_k,
            0.0,
            crown_hi,
            mask,
        );
    }

    // 5. Darker chocolate-brown back mantle streaks (strictly visibility-culled on visible dorsal surface!)
    let vd = view_dir();
    let streak_col = c8(82, 53, 35, 255);
    let streak_rows: [(f32, f32, f32); 5] = [
        (-10.5, 11.2, 6.6),
        (-5.2, 13.0, 9.2),
        (0.0, 13.8, 10.0),
        (5.2, 13.0, 9.2),
        (10.5, 11.2, 6.6),
    ];
    for &(z_off, y_a, y_b) in &streak_rows {
        let mid_n = body_dir_to_world(pose, Vec3::new(-0.75, 0.58, z_off * 0.045)).normalized();
        if mid_n.dot(vd) > 0.08 {
            let a = proj(body_pt_to_world(pose, Vec3::new(-3.8, y_a, z_off)));
            let mid = proj(body_pt_to_world(pose, Vec3::new(-11.5, 0.5 * (y_a + y_b) - 1.5, z_off * 0.92)));
            let b = proj(body_pt_to_world(pose, Vec3::new(-18.5, y_b - 6.0, z_off * 0.78)));
            stroke_quad_masked(
                pixmap,
                (a.x, a.y),
                (mid.x, mid.y),
                (b.x, b.y),
                2.05 * s,
                streak_col,
                mask,
            );
        }
    }

    // 6. Soft downy chest & belly fluff wisps (subtle plush feather arcs on the round cream belly!)
    let fluff_wisp_col = c8(196, 174, 150, 145);
    let chest_wisps: [(Vec3, Vec3, f32); 5] = [
        (Vec3::new(18.5, -5.0, 0.0), Vec3::new(1.0, -0.15, 0.0), 4.2),
        (Vec3::new(16.2, -10.5, -6.8), Vec3::new(0.86, -0.30, -0.40), 3.8),
        (Vec3::new(16.2, -10.5, 6.8), Vec3::new(0.86, -0.30, 0.40), 3.8),
        (Vec3::new(11.5, -14.8, 0.0), Vec3::new(0.70, -0.58, 0.0), 4.4),
        (Vec3::new(5.5, -13.0, 13.0), Vec3::new(0.32, -0.35, 0.88), 3.6),
    ];
    for &(local_p, local_n, span) in &chest_wisps {
        let wn = body_dir_to_world(pose, local_n).normalized();
        let facing = wn.dot(vd);
        if facing > 0.25 {
            let p = proj(body_pt_to_world(pose, local_p));
            let w_span = span * s * facing.clamp(0.45, 1.0);
            let dip = 2.0 * s;
            // Cute soft twin-scallop downy feather wisp (`u` / `w` fluff mark)
            stroke_quad_masked(
                pixmap,
                (p.x - w_span, p.y - 0.5 * s),
                (p.x, p.y + dip),
                (p.x + w_span, p.y - 0.5 * s),
                1.25 * s,
                fluff_wisp_col,
                mask,
            );
        }
    }
    // Mirror the side flank downy wisp on the -Z flank too
    {
        let wn = body_dir_to_world(pose, Vec3::new(0.32, -0.35, -0.88)).normalized();
        let facing = wn.dot(vd);
        if facing > 0.25 {
            let p = proj(body_pt_to_world(pose, Vec3::new(5.5, -13.0, -13.0)));
            let w_span = 3.6 * s * facing.clamp(0.45, 1.0);
            stroke_quad_masked(
                pixmap,
                (p.x - w_span, p.y - 0.5 * s),
                (p.x, p.y + 2.0 * s),
                (p.x + w_span, p.y - 0.5 * s),
                1.25 * s,
                fluff_wisp_col,
                mask,
            );
        }
    }
}

/// Builds the exact scalloped silhouette path for an outstretched flapping wing
/// (shared between Pass 1 die-cut sticker halo and `draw_wing` so the border hugs every feather cleanly).
fn build_spread_wing_path(wing: &WingPose, origin: Vec2, s: f32) -> Option<Path> {
    let proj = |p: Vec3| project(p, origin, s);
    let sh = proj(wing.shoulder);
    let el = proj(wing.elbow);
    let p0 = proj(wing.primaries[0]);
    let p1 = proj(wing.primaries[1]);
    let p2 = proj(wing.primaries[2]);
    let p3 = proj(wing.primaries[3]);

    let lead_mid_x = 0.5 * (sh.x + p0.x) + (el.x - sh.x) * 0.14;
    let lead_mid_y = 0.5 * (sh.y + p0.y) - 5.2 * s * (1.0 - 0.35 * wing.flap_angle.signum());
    let trail_mid_x = 0.5 * (p3.x + sh.x) + (el.x - p0.x) * 0.10;
    let trail_mid_y = 0.5 * (p3.y + sh.y) + 5.6 * s;

    let mut pb = PathBuilder::new();
    pb.move_to(sh.x, sh.y);
    pb.quad_to(lead_mid_x, lead_mid_y, p0.x, p0.y);
    pb.quad_to(
        0.5 * (p0.x + p1.x) + (p0.x - el.x) * 0.22,
        0.5 * (p0.y + p1.y) + (p0.y - el.y) * 0.22,
        p1.x,
        p1.y,
    );
    pb.quad_to(
        0.5 * (p1.x + p2.x) + (p1.x - el.x) * 0.20,
        0.5 * (p1.y + p2.y) + (p1.y - el.y) * 0.20,
        p2.x,
        p2.y,
    );
    pb.quad_to(
        0.5 * (p2.x + p3.x) + (p2.x - el.x) * 0.18,
        0.5 * (p2.y + p3.y) + (p2.y - el.y) * 0.18,
        p3.x,
        p3.y,
    );
    pb.quad_to(trail_mid_x, trail_mid_y, sh.x, sh.y);
    pb.close();
    pb.finish()
}

/// Draws a single short wing (folded teardrop shell or spread flapping scalloped feather fan).
fn draw_wing(pixmap: &mut Pixmap, wing: &WingPose, origin: Vec2, s: f32, is_near: bool) {
    let proj = |p: Vec3| project(p, origin, s);
    let sh = proj(wing.shoulder);
    let el = proj(wing.elbow);
    let tp = proj(wing.tip);

    let wing_taupe = c8(146, 101, 66, 255);
    let feather_dark = c8(82, 53, 35, 255);
    let wing_bar_cream = c8(240, 230, 214, 255);
    let outline_ink = c8(54, 34, 24, 255);

    if wing.spread < 0.22 {
        // Folded plump short teardrop wing resting snugly against the sparrow's side
        let dx = tp.x - sh.x;
        let dy = tp.y - sh.y;
        let len = dx.hypot(dy).max(4.0 * s);
        let ang = dy.atan2(dx);
        let cx = sh.x * 0.34 + el.x * 0.36 + tp.x * 0.30;
        let cy = sh.y * 0.34 + el.y * 0.36 + tp.y * 0.30;
        let rx = (len * 0.58).max(7.2 * s);
        let ry = (9.2 * s).min(rx * 0.78).max(4.6 * s);

        let wing_fill = if is_near { wing_taupe } else { c8(126, 86, 56, 255) };
        fill_ellipse_rot(pixmap, cx, cy, rx, ry, ang, wing_fill, None);

        // Clip feather bars inside folded wing ellipse
        if let Some(unit) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
            let xf = Transform::from_scale(rx, ry)
                .post_rotate(ang.to_degrees())
                .post_translate(cx, cy);
            if let Some(mut wmask) = Mask::new(pixmap.width(), pixmap.height()) {
                wmask.fill_path(&unit, FillRule::Winding, true, xf);
                let ux = ang.cos();
                let uy = ang.sin();
                let nx = -uy;
                let ny = ux;
                // Subtle pale cream sparrow wing-bar near upper-mid wing
                let bx = cx - ux * rx * 0.22;
                let by = cy - uy * rx * 0.22;
                stroke_line_masked(
                    pixmap,
                    bx - nx * ry * 0.85,
                    by - ny * ry * 0.85,
                    bx + nx * ry * 0.85,
                    by + ny * ry * 0.85,
                    2.2 * s,
                    wing_bar_cream,
                    Some(&wmask),
                );
                // 2 dark chocolate feather bar streaks along the folded wing
                for &off in &[-0.36_f32, 0.14_f32] {
                    let sx0 = cx + nx * ry * off - ux * rx * 0.10;
                    let sy0 = cy + ny * ry * off - uy * rx * 0.10;
                    let sx1 = cx + nx * ry * off + ux * rx * 0.88;
                    let sy1 = cy + ny * ry * off + uy * rx * 0.88;
                    stroke_line_masked(
                        pixmap,
                        sx0,
                        sy0,
                        sx1,
                        sy1,
                        2.1 * s,
                        feather_dark,
                        Some(&wmask),
                    );
                }
            }
        }

        // Crisp dark ink contour around folded wing so it reads cleanly!
        stroke_ellipse_rot(pixmap, cx, cy, rx, ry, ang, 1.45 * s, outline_ink);
    } else {
        // Outstretched flapping short wing with scalloped primary feather fan!
        let p0 = proj(wing.primaries[0]);
        let p1 = proj(wing.primaries[1]);
        let p2 = proj(wing.primaries[2]);
        let p3 = proj(wing.primaries[3]);

        if let Some(wpath) = build_spread_wing_path(wing, origin, s) {
            let shade_k = if is_near { 1.0 } else { 0.88 };
            let fill_col = if wing.side < 0.0 && !is_near {
                c8(124, 84, 54, 255)
            } else {
                c8(
                    (148.0 * shade_k) as u8,
                    (102.0 * shade_k) as u8,
                    (67.0 * shade_k) as u8,
                    255,
                )
            };
            let mut fill_p = Paint::default();
            fill_p.set_color(fill_col);
            fill_p.anti_alias = true;
            pixmap.fill_path(&wpath, &fill_p, FillRule::Winding, Transform::identity(), None);

            // Clipped primary feather bars & pale covert wing-bar
            if let Some(mut wmask) = Mask::new(pixmap.width(), pixmap.height()) {
                wmask.fill_path(&wpath, FillRule::Winding, true, Transform::identity());
                // Darker outer primary tips
                for &pt in &[p0, p1, p2, p3] {
                    let mid_x = lerp(el.x, pt.x, 0.52);
                    let mid_y = lerp(el.y, pt.y, 0.52);
                    stroke_line_masked(
                        pixmap,
                        mid_x,
                        mid_y,
                        pt.x,
                        pt.y,
                        3.4 * s,
                        feather_dark,
                        Some(&wmask),
                    );
                }
                // Cream sparrow covert bar across mid-wing
                let b0 = (lerp(sh.x, p0.x, 0.45), lerp(sh.y, p0.y, 0.45));
                let b1 = (lerp(sh.x, p3.x, 0.52), lerp(sh.y, p3.y, 0.52));
                stroke_line_masked(
                    pixmap,
                    b0.0,
                    b0.1,
                    b1.0,
                    b1.1,
                    2.5 * s,
                    wing_bar_cream,
                    Some(&wmask),
                );
            }

            // Crisp dark ink outline around the entire outstretched flapping wing!
            let mut ink_p = Paint::default();
            ink_p.set_color(outline_ink);
            ink_p.anti_alias = true;
            let st = Stroke {
                width: 1.55 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&wpath, &ink_p, &st, Transform::identity(), None);
        }
    }
}

/// Draws the perky upturned short tail feathers with dark shafts & crisp outer ink contour.
fn draw_tail_feathers(
    pixmap: &mut Pixmap,
    base: Projected,
    mid: Projected,
    tips: &[Projected; 3],
    s: f32,
) {
    let tail_brown = c8(120, 80, 52, 255);
    let tail_dark = c8(72, 46, 30, 255);
    let outline_ink = c8(54, 34, 24, 255);

    // Draw 3 layered overlapping rounded feathers (outer two first, center feather on top)
    for &idx in &[0usize, 2usize, 1usize] {
        let tip = tips[idx];
        let dx = tip.x - base.x;
        let dy = tip.y - base.y;
        let len = dx.hypot(dy).max(2.0 * s);
        let nx = -dy / len;
        let ny = dx / len;
        let hw_base = 3.2 * s;
        let hw_tip = 2.6 * s;

        let mut pb = PathBuilder::new();
        pb.move_to(base.x - nx * hw_base, base.y - ny * hw_base);
        pb.quad_to(
            mid.x - nx * hw_base * 0.95,
            mid.y - ny * hw_base * 0.95,
            tip.x - nx * hw_tip,
            tip.y - ny * hw_tip,
        );
        pb.quad_to(
            tip.x + (dx / len) * 2.4 * s,
            tip.y + (dy / len) * 2.4 * s,
            tip.x + nx * hw_tip,
            tip.y + ny * hw_tip,
        );
        pb.quad_to(
            mid.x + nx * hw_base * 0.95,
            mid.y + ny * hw_base * 0.95,
            base.x + nx * hw_base,
            base.y + ny * hw_base,
        );
        pb.close();

        if let Some(fpath) = pb.finish() {
            let mut fill_p = Paint::default();
            fill_p.set_color(if idx == 1 { tail_brown } else { c8(104, 68, 44, 255) });
            fill_p.anti_alias = true;
            pixmap.fill_path(&fpath, &fill_p, FillRule::Winding, Transform::identity(), None);

            // Subtle dark central feather shaft line
            stroke_line_masked(
                pixmap,
                lerp(base.x, mid.x, 0.4),
                lerp(base.y, mid.y, 0.4),
                lerp(mid.x, tip.x, 0.85),
                lerp(mid.y, tip.y, 0.85),
                1.05 * s,
                tail_dark,
                None,
            );

            let mut ink_p = Paint::default();
            ink_p.set_color(outline_ink);
            ink_p.anti_alias = true;
            let st = Stroke {
                width: 1.45 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&fpath, &ink_p, &st, Transform::identity(), None);
        }
    }
}

/// Draws a single dainty orange-ochre stick leg with 4 tiny forked toes.
/// When `halo_only` is true, draws only the white die-cut sticker border halo.
fn draw_foot(pixmap: &mut Pixmap, foot: &FootPose, origin: Vec2, s: f32, halo_only: bool) {
    if foot.visibility <= 0.04 {
        return;
    }
    let proj = |p: Vec3| project(p, origin, s);
    let hip = proj(foot.hip);
    let ankle = proj(foot.ankle);
    let f = proj(foot.foot);
    let toes = [
        proj(foot.toes[0]),
        proj(foot.toes[1]),
        proj(foot.toes[2]),
        proj(foot.toes[3]),
    ];

    let a = foot.visibility;
    if halo_only {
        let white = rgba_clamped(0.97, 0.97, 0.96, a);
        let w_leg = 6.2 * s;
        let w_toe = 5.4 * s;
        stroke_line_masked(pixmap, hip.x, hip.y, ankle.x, ankle.y, w_leg, white, None);
        stroke_line_masked(pixmap, ankle.x, ankle.y, f.x, f.y, w_leg, white, None);
        for t in &toes {
            stroke_line_masked(pixmap, f.x, f.y, t.x, t.y, w_toe, white, None);
        }
        return;
    }

    let ink = rgba_clamped(0.28, 0.18, 0.11, a);
    let orange = rgba_clamped(0.88, 0.54, 0.18, a);

    // Dark outline pass
    stroke_line_masked(pixmap, hip.x, hip.y, ankle.x, ankle.y, 3.3 * s, ink, None);
    stroke_line_masked(pixmap, ankle.x, ankle.y, f.x, f.y, 3.1 * s, ink, None);
    for t in &toes {
        stroke_line_masked(pixmap, f.x, f.y, t.x, t.y, 2.55 * s, ink, None);
    }

    // Dainty orange-ochre core pass
    stroke_line_masked(pixmap, hip.x, hip.y, ankle.x, ankle.y, 1.75 * s, orange, None);
    stroke_line_masked(pixmap, ankle.x, ankle.y, f.x, f.y, 1.65 * s, orange, None);
    for t in &toes {
        stroke_line_masked(pixmap, f.x, f.y, t.x, t.y, 1.25 * s, orange, None);
    }
}

/// Draws the white die-cut sticker halo behind the triangular beak using the exact beak silhouette.
fn draw_beak_sticker_halo(
    pixmap: &mut Pixmap,
    pose: &SparrowPose,
    origin: Vec2,
    s: f32,
    sticker_col: Color,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let base = proj(pose.beak_base);
    let up_tip = proj(pose.beak_upper_tip);
    let lo_tip = proj(pose.beak_lower_tip);

    let up_w = head_dir_to_world(pose, Vec3::new(0.0, 1.0, 0.0)).normalized();
    let up_p = proj(pose.beak_base.add(up_w.scale(3.6)));
    let ux = up_p.x - base.x;
    let uy = up_p.y - base.y;
    let ulen = ux.hypot(uy).max(1.0);
    let nx = ux / ulen;
    let ny = uy / ulen;

    let top_base = (base.x + nx * 3.2 * s, base.y + ny * 3.2 * s);
    let bot_base = (base.x - nx * 2.6 * s, base.y - ny * 2.6 * s);

    let mut pb = PathBuilder::new();
    pb.move_to(top_base.0, top_base.1);
    pb.line_to(up_tip.x, up_tip.y);
    pb.line_to(lo_tip.x, lo_tip.y);
    pb.line_to(bot_base.0, bot_base.1);
    pb.close();

    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(sticker_col);
        paint.anti_alias = true;
        let st = Stroke {
            width: 5.2 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        pixmap.stroke_path(&path, &paint, &st, Transform::identity(), None);
    }
}

/// Draws the cute golden-ochre triangular short beak (upper & lower mandible + open pink mouth when chirping).
fn draw_beak(pixmap: &mut Pixmap, pose: &SparrowPose, origin: Vec2, s: f32) {
    let proj = |p: Vec3| project(p, origin, s);
    let base = proj(pose.beak_base);
    let up_tip = proj(pose.beak_upper_tip);
    let lo_tip = proj(pose.beak_lower_tip);

    let beak_gold = c8(232, 168, 56, 255);
    let beak_lower = c8(212, 142, 36, 255);
    let beak_hi = c8(250, 212, 126, 255);
    let mouth_pink = c8(214, 96, 98, 255);
    let outline_ink = c8(54, 34, 24, 255);

    // Compute head-up screen direction for beak base height
    let up_w = head_dir_to_world(pose, Vec3::new(0.0, 1.0, 0.0)).normalized();
    let up_p = proj(pose.beak_base.add(up_w.scale(3.6)));
    let ux = up_p.x - base.x;
    let uy = up_p.y - base.y;
    let ulen = ux.hypot(uy).max(1.0);
    let nx = ux / ulen;
    let ny = uy / ulen;

    // Also compute side width for front-view triangular diamond fullness
    let side_w = head_dir_to_world(pose, Vec3::new(0.0, 0.0, 1.0)).normalized();
    let side_p = proj(pose.beak_base.add(side_w.scale(3.8)));
    let sx_v = side_p.x - base.x;
    let sy_v = side_p.y - base.y;

    let top_base = (base.x + nx * 3.4 * s, base.y + ny * 3.4 * s);
    let bot_base = (base.x - nx * 2.8 * s, base.y - ny * 2.8 * s);
    let side_l = (base.x - sx_v * 0.95, base.y - sy_v * 0.95);
    let side_r = (base.x + sx_v * 0.95, base.y + sy_v * 0.95);

    // Open mouth crimson-pink interior when chirping
    if pose.beak_open > 0.12 {
        let mut mpb = PathBuilder::new();
        mpb.move_to(base.x, base.y);
        mpb.line_to(up_tip.x, up_tip.y);
        mpb.line_to(lo_tip.x, lo_tip.y);
        mpb.close();
        if let Some(mpath) = mpb.finish() {
            let mut mp = Paint::default();
            mp.set_color(mouth_pink);
            mp.anti_alias = true;
            pixmap.fill_path(&mpath, &mp, FillRule::Winding, Transform::identity(), None);
        }
    }

    // Lower beak triangle
    let mut lpb = PathBuilder::new();
    lpb.move_to(side_l.0, side_l.1);
    lpb.line_to(bot_base.0, bot_base.1);
    lpb.line_to(side_r.0, side_r.1);
    lpb.line_to(lo_tip.x, lo_tip.y);
    lpb.close();
    if let Some(lpath) = lpb.finish() {
        let mut lp = Paint::default();
        lp.set_color(beak_lower);
        lp.anti_alias = true;
        pixmap.fill_path(&lpath, &lp, FillRule::Winding, Transform::identity(), None);

        let mut ip = Paint::default();
        ip.set_color(outline_ink);
        ip.anti_alias = true;
        let st = Stroke {
            width: 1.30 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&lpath, &ip, &st, Transform::identity(), None);
    }

    // Upper beak triangle (plump cute golden-ochre cone)
    let mut upb = PathBuilder::new();
    upb.move_to(side_l.0, side_l.1);
    upb.quad_to(top_base.0, top_base.1, side_r.0, side_r.1);
    upb.line_to(up_tip.x, up_tip.y);
    upb.close();
    if let Some(upath) = upb.finish() {
        let mut up = Paint::default();
        up.set_color(beak_gold);
        up.anti_alias = true;
        pixmap.fill_path(&upath, &up, FillRule::Winding, Transform::identity(), None);

        // Warm upper beak highlight glint
        stroke_line_masked(
            pixmap,
            lerp(top_base.0, base.x, 0.35),
            lerp(top_base.1, base.y, 0.35),
            lerp(base.x, up_tip.x, 0.65),
            lerp(base.y, up_tip.y, 0.65),
            1.15 * s,
            beak_hi,
            None,
        );

        let mut ip = Paint::default();
        ip.set_color(outline_ink);
        ip.anti_alias = true;
        let st = Stroke {
            width: 1.35 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&upath, &ip, &st, Transform::identity(), None);
    }
}

/// Draws the Eurasian tree sparrow's iconic dark chocolate cheek spots, tiny chin bib,
/// and shiny dark bead/sticker eyes with white highlight glints.
/// Strictly culled to the front hemisphere (`facing > 0.14`) so eyes NEVER clip through the back of the head!
fn draw_sparrow_face(
    pixmap: &mut Pixmap,
    pose: &SparrowPose,
    origin: Vec2,
    s: f32,
    body_mask: Option<&Mask>,
) {
    let vd = view_dir();
    let project_on_head = |az: f32, el: f32, min_facing: f32| -> Option<(Projected, f32)> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let wd = head_dir_to_world(pose, local).normalized();
        let facing = wd.dot(vd);
        if facing <= min_facing {
            return None;
        }
        let wp = pose.head_pos.add(Vec3::new(
            wd.x * pose.head_rx * 0.94,
            wd.y * pose.head_ry * 0.94,
            wd.z * pose.head_rx * 0.94,
        ));
        Some((project(wp, origin, s), facing))
    };

    let cheek_spot_col = c8(42, 30, 26, 255); // #2A1E1A
    let eye_dark = c8(26, 20, 18, 255);
    let glint_white = c8(255, 255, 255, 248);

    // 1. Iconic Eurasian tree sparrow dark chocolate cheek spots (one on each fluffy white cheek!)
    for side in [-1.0_f32, 1.0] {
        if let Some((cp, facing)) = project_on_head(side * 1.18, -0.22, 0.20) {
            let f = facing.clamp(0.35, 1.0);
            fill_ellipse_rot(
                pixmap,
                cp.x,
                cp.y,
                4.25 * s * f,
                3.55 * s,
                side * 0.18,
                cheek_spot_col,
                body_mask,
            );
        }
    }

    // 2. Tiny cute dark chocolate chin/throat bib right under the golden beak
    if let Some((bp, facing)) = project_on_head(0.0, -0.46, 0.18) {
        let f = facing.clamp(0.35, 1.0);
        fill_ellipse_rot(
            pixmap,
            bp.x,
            bp.y + 0.5 * s,
            3.8 * s * f,
            2.6 * s,
            0.0,
            cheek_spot_col,
            body_mask,
        );
    }

    // 3. Cute shiny dark bead/sticker eyes (strictly front-culled at facing > 0.20!)
    for side in [-1.0_f32, 1.0] {
        if let Some((ep, facing)) = project_on_head(side * 0.68, 0.08, 0.20) {
            let f = facing.clamp(0.38, 1.0);
            let rx = 3.55 * s * f;
            let ry = 3.65 * s;

            match pose.eye_mode {
                SparrowEyeMode::Open => {
                    // Subtle warm rosy-peach puffball cheek blush below each bead eye
                    if facing > 0.30 {
                        fill_ellipse_rot(
                            pixmap,
                            ep.x + side * 0.5 * s,
                            ep.y + 3.7 * s,
                            2.6 * s * f,
                            1.4 * s,
                            0.0,
                            c8(245, 162, 152, 92),
                            body_mask,
                        );
                    }
                    // Subtle warm eye-ring rim for crisp charm
                    fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, 0.0, eye_dark, None);
                    // Main crisp glossy white highlight glint (upper-left)
                    let hx = ep.x - rx * 0.28 + pose.eye_look.x * 0.5 * s * f;
                    let hy = ep.y - ry * 0.30 + pose.eye_look.y * 0.4 * s;
                    fill_circle(pixmap, hx, hy, (1.28 * s * f.sqrt()).max(0.75 * s), glint_white);
                    // Tiny secondary lower-right sparkle
                    fill_circle(
                        pixmap,
                        ep.x + rx * 0.26,
                        ep.y + ry * 0.26,
                        (0.55 * s * f.sqrt()).max(0.38 * s),
                        c8(255, 255, 255, 210),
                    );
                }
                SparrowEyeMode::Focused => {
                    fill_ellipse_rot(pixmap, ep.x, ep.y, rx * 1.04, ry * 0.84, 0.0, eye_dark, None);
                    fill_circle(
                        pixmap,
                        ep.x - rx * 0.26,
                        ep.y - ry * 0.20,
                        (1.12 * s * f.sqrt()).max(0.7 * s),
                        glint_white,
                    );
                }
                SparrowEyeMode::Blink | SparrowEyeMode::Sleep => {
                    // Cozy closed downward arcs (`u u`)
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 1.02, ep.y - 0.4 * s),
                        (ep.x, ep.y + 2.4 * s),
                        (ep.x + rx * 1.02, ep.y - 0.4 * s),
                        1.75 * s,
                        cheek_spot_col,
                        None,
                    );
                    // Soft rosy sleep cheek blush beneath cozy closed eyes
                    if pose.eye_mode == SparrowEyeMode::Sleep && facing > 0.28 {
                        fill_ellipse_rot(
                            pixmap,
                            ep.x + side * 0.6 * s,
                            ep.y + 3.4 * s,
                            2.8 * s * f,
                            1.5 * s,
                            0.0,
                            c8(242, 162, 152, 110),
                            body_mask,
                        );
                    }
                }
                SparrowEyeMode::Happy => {
                    // Joyful upward happy arcs (`^ ^`)
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 1.05, ep.y + 1.1 * s),
                        (ep.x, ep.y - 3.0 * s),
                        (ep.x + rx * 1.05, ep.y + 1.1 * s),
                        2.05 * s,
                        cheek_spot_col,
                        None,
                    );
                }
            }
        }
    }
}

/// Draws comic & cute sparrow action FX (wing-beat motion arcs, peck crumb sparks, ball-roll motion
/// lines, sleepy `Zzz`, `CHIRP! ♪` bubble, and loading curiosity dots).
fn draw_sparrow_fx(
    pixmap: &mut Pixmap,
    pose: &SparrowPose,
    head_p: Projected,
    center_p: Projected,
    origin: Vec2,
    s: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);

    // 1. Rapid wing-flap motion arcs placed cleanly OUTSIDE wingtips (never overlapping the head!)
    if pose.fx_wing_arcs > 0.05 {
        let a = pose.fx_wing_arcs;
        let white = rgba_clamped(0.98, 0.98, 0.97, a * 0.85);
        let ink = rgba_clamped(0.32, 0.22, 0.16, a * 0.72);
        for wing in &pose.wings {
            let sh = proj(wing.shoulder);
            let tp = proj(wing.tip);
            let out_dx = tp.x - sh.x;
            let out_dy = tp.y - sh.y;
            let out_len = out_dx.hypot(out_dy).max(1.0);
            let ux = out_dx / out_len;
            let uy = out_dy / out_len;
            let dir_y = if wing.flap_angle >= 0.0 { 1.0 } else { -1.0 };

            let base_x = tp.x + ux * 6.5 * s;
            let base_y = tp.y + uy * 4.5 * s + dir_y * 4.0 * s;
            // Skip arcs if perspective foreshortening places them over the head/torso!
            if (base_x - head_p.x).hypot(base_y - head_p.y) < 26.0 * s
                || (base_x - center_p.x).hypot(base_y - center_p.y) < 28.0 * s
            {
                continue;
            }
            for k in 0..2 {
                let off_y = dir_y * (2.5 + k as f32 * 4.6) * s;
                let span = (7.2 - k as f32 * 1.6) * s;
                let cx = base_x + ux * (k as f32 * 2.4 * s);
                let cy = base_y + off_y;
                let p0 = (cx - span, cy - dir_y * 2.2 * s);
                let p1 = (cx, cy + dir_y * 1.8 * s);
                let p2 = (cx + span, cy - dir_y * 2.2 * s);
                stroke_quad_masked(pixmap, p0, p1, p2, 2.5 * s, white, None);
                stroke_quad_masked(pixmap, p0, p1, p2, 1.20 * s, ink, None);
            }
        }
    }

    // 2. Comic tap / crumb sparks on rapid ground peck
    if let Some((spark_w, alpha, seed)) = pose.fx_peck_spark {
        let sp = proj(spark_w);
        let a = alpha.clamp(0.0, 1.0);
        let white = rgba_clamped(0.98, 0.98, 0.96, a);
        let gold = rgba_clamped(0.95, 0.74, 0.24, a);
        let crumb = rgba_clamped(0.68, 0.45, 0.25, a);

        // 4 crisp comic radial tap lines
        for i in 0..4 {
            let ang = -PI * 0.88 + (i as f32 / 3.0) * PI * 0.76 + (seed * 0.3).sin() * 0.12;
            let r0 = (4.0 + (1.0 - a) * 6.5) * s;
            let r1 = r0 + 5.2 * s;
            let x0 = sp.x + ang.cos() * r0;
            let y0 = sp.y + ang.sin() * r0;
            let x1 = sp.x + ang.cos() * r1;
            let y1 = sp.y + ang.sin() * r1;
            stroke_line_masked(pixmap, x0, y0, x1, y1, 2.6 * s, white, None);
            stroke_line_masked(pixmap, x0, y0, x1, y1, 1.55 * s, gold, None);
        }
        // 3 bouncing tiny seed crumbs
        for i in 0..3 {
            let t = 1.0 - a;
            let ang = -PI * 0.75 + i as f32 * 0.65 + seed;
            let dist = (5.0 + t * 14.0) * s;
            let cx = sp.x + ang.cos() * dist;
            let cy = sp.y + ang.sin() * dist - (t * PI).sin() * 6.0 * s;
            fill_circle(pixmap, cx, cy, 2.1 * s, white);
            fill_circle(pixmap, cx, cy, 1.25 * s, crumb);
        }
    }

    // 3. Whole-ball roll circular comic motion lines
    if pose.fx_roll_lines > 0.08 {
        let a = pose.fx_roll_lines;
        let white = rgba_clamped(0.98, 0.98, 0.96, a * 0.85);
        let ink = rgba_clamped(0.28, 0.18, 0.13, a * 0.75);
        let base_r = 36.2 * s;
        for k in 0..2 {
            let start_ang = pose.fx_phase * 9.0 * pose.fx_roll_dir + k as f32 * PI;
            let mid_ang = start_ang + 0.55 * pose.fx_roll_dir;
            let end_ang = start_ang + 1.10 * pose.fx_roll_dir;
            let r = base_r + k as f32 * 3.2 * s;
            let p0 = (center_p.x + start_ang.cos() * r, center_p.y + start_ang.sin() * r);
            let p1 = (center_p.x + mid_ang.cos() * (r + 3.0 * s), center_p.y + mid_ang.sin() * (r + 3.0 * s));
            let p2 = (center_p.x + end_ang.cos() * r, center_p.y + end_ang.sin() * r);
            stroke_quad_masked(pixmap, p0, p1, p2, 3.0 * s, white, None);
            stroke_quad_masked(pixmap, p0, p1, p2, 1.55 * s, ink, None);
        }
    }

    // 4. Cozy floating Zzz during ultra-round mochi puff-ball sleep
    if pose.fx_zzz > 0.05 {
        for i in 0..3 {
            let cycle = (pose.fx_phase * 0.42 + i as f32 * 0.33).fract();
            let env = (cycle * PI).sin().powf(0.7) * pose.fx_zzz;
            if env < 0.05 {
                continue;
            }
            let zx = head_p.x + (17.0 + cycle * 15.0 + (cycle * 5.0).sin() * 2.5) * s;
            let zy = head_p.y - (22.0 + cycle * 26.0) * s;
            let sz = (3.4 + cycle * 2.8) * s;
            let white = rgba_clamped(0.98, 0.98, 0.97, env * 0.92);
            let ink = rgba_clamped(0.28, 0.22, 0.20, env * 0.88);
            draw_letter_z(pixmap, zx, zy, sz, 2.7 * s, white);
            draw_letter_z(pixmap, zx, zy, sz, 1.45 * s, ink);
        }
    }

    // 5. Happy `CHIRP!` / musical note speech bubble on volume key
    if let Some((alpha, loud)) = pose.fx_chirp {
        if alpha > 0.05 {
            draw_chirp_bubble(pixmap, head_p, alpha, loud, pose.fx_phase, s);
        }
    }

    // 6. Curious loading indicator dots above head
    if pose.fx_loading > 0.08 {
        let a = pose.fx_loading;
        let white = rgba_clamped(0.98, 0.98, 0.96, a * 0.90);
        let gold = rgba_clamped(0.92, 0.66, 0.22, a * 0.92);
        for i in -1..=1 {
            let phase = pose.fx_phase * 6.0 - (i + 1) as f32 * 0.7;
            let lift = phase.sin().max(0.0) * 3.8 * s;
            let dx = head_p.x + i as f32 * 7.2 * s;
            let dy = head_p.y - 26.5 * s - lift;
            fill_circle(pixmap, dx, dy, 2.6 * s, white);
            fill_circle(pixmap, dx, dy, 1.7 * s, gold);
        }
    }
}

fn draw_letter_z(pixmap: &mut Pixmap, cx: f32, cy: f32, sz: f32, width: f32, col: Color) {
    let x0 = cx - sz;
    let x1 = cx + sz;
    let y0 = cy - sz;
    let y1 = cy + sz;
    stroke_line_masked(pixmap, x0, y0, x1, y0, width, col, None);
    stroke_line_masked(pixmap, x1, y0, x0, y1, width, col, None);
    stroke_line_masked(pixmap, x0, y1, x1, y1, width, col, None);
}

fn draw_chirp_bubble(
    pixmap: &mut Pixmap,
    head_p: Projected,
    alpha: f32,
    loud: bool,
    phase: f32,
    s: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    let jx = ((phase * 7.0).floor() * 9.3).sin() * 0.8 * s;
    let jy = ((phase * 7.0).floor() * 5.7).cos() * 0.8 * s;
    let bx = head_p.x + 20.0 * s + jx;
    let by = head_p.y - 40.0 * s + jy;
    let brx = (if loud { 24.0 } else { 15.0 }) * s;
    let bry = (if loud { 11.0 } else { 9.5 }) * s;

    let white = rgba_clamped(0.99, 0.98, 0.96, a);
    let ink = rgba_clamped(0.22, 0.14, 0.10, a);
    let note_gold = rgba_clamped(0.90, 0.62, 0.18, a);

    // Bubble trail dots
    fill_circle(pixmap, head_p.x + 8.0 * s, head_p.y - 21.0 * s, 2.0 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 8.0 * s, head_p.y - 21.0 * s, 2.0 * s, 2.0 * s, 0.0, 1.2 * s, ink);
    fill_circle(pixmap, head_p.x + 12.5 * s, head_p.y - 26.5 * s, 2.8 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 12.5 * s, head_p.y - 26.5 * s, 2.8 * s, 2.8 * s, 0.0, 1.25 * s, ink);

    // Main speech pill
    fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, white, None);
    stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, 1.55 * s, ink);

    if loud {
        // Draw crisp vector `CHIRP!` + tiny musical note
        let w = 1.45 * s;
        let hh = 3.9 * s;
        let top = by - hh;
        let bot = by + hh;
        let mid = by;
        let mut x = bx - 17.0 * s;

        // C
        stroke_quad_masked(pixmap, (x + 4.0 * s, top), (x - 0.6 * s, mid), (x + 4.0 * s, bot), w, ink, None);
        x += 6.2 * s;
        // H
        stroke_line_masked(pixmap, x, top, x, bot, w, ink, None);
        stroke_line_masked(pixmap, x + 4.0 * s, top, x + 4.0 * s, bot, w, ink, None);
        stroke_line_masked(pixmap, x, mid, x + 4.0 * s, mid, w, ink, None);
        x += 6.4 * s;
        // I
        stroke_line_masked(pixmap, x, top, x, bot, w, ink, None);
        x += 2.8 * s;
        // R
        stroke_line_masked(pixmap, x, top, x, bot, w, ink, None);
        stroke_quad_masked(pixmap, (x, top), (x + 4.8 * s, top + hh * 0.45), (x, mid), w, ink, None);
        stroke_line_masked(pixmap, x + 1.2 * s, mid, x + 4.0 * s, bot, w, ink, None);
        x += 6.4 * s;
        // P
        stroke_line_masked(pixmap, x, top, x, bot, w, ink, None);
        stroke_quad_masked(pixmap, (x, top), (x + 4.8 * s, top + hh * 0.48), (x, mid), w, ink, None);
        x += 6.2 * s;
        // !
        stroke_line_masked(pixmap, x, top, x, bot - 2.2 * s, w, note_gold, None);
        fill_circle(pixmap, x, bot - 0.3 * s, 0.9 * s, note_gold);
    } else {
        // Cute musical eighth note `♪`
        let nx = bx - 1.5 * s;
        let ny = by + 2.8 * s;
        fill_ellipse_rot(pixmap, nx, ny, 2.7 * s, 2.0 * s, -0.35, note_gold, None);
        stroke_line_masked(pixmap, nx + 2.2 * s, ny - 0.4 * s, nx + 2.2 * s, by - 5.2 * s, 1.65 * s, ink, None);
        stroke_quad_masked(
            pixmap,
            (nx + 2.2 * s, by - 5.2 * s),
            (nx + 6.5 * s, by - 3.8 * s),
            (nx + 5.6 * s, by - 0.8 * s),
            1.6 * s,
            ink,
            None,
        );
    }
}

/// Renders the optional skeleton debug overlay (`show_bones = true`).
fn draw_sparrow_bones(pixmap: &mut Pixmap, pose: &SparrowPose, origin: Vec2, s: f32) {
    let proj = |p: Vec3| project(p, origin, s);
    let bw = 1.5 * s;
    let jr = 2.0 * s;
    let dot = |pm: &mut Pixmap, p: Projected, col: Color| {
        fill_circle(pm, p.x, p.y, jr + 0.65 * s, Color::WHITE);
        fill_circle(pm, p.x, p.y, jr * 0.75, col);
    };

    let c_yellow = c8(244, 198, 68, 255);
    let c_green = c8(94, 212, 130, 255);
    let c_cyan = c8(82, 198, 242, 255);
    let c_red = c8(242, 102, 118, 255);
    let c_purple = c8(178, 122, 245, 255);

    let rp = proj(pose.rump_pos);
    let cp = proj(pose.chest_pos);
    let hp = proj(pose.head_pos);
    let bp = proj(pose.beak_upper_tip);
    let tm = proj(pose.tail_mid);
    let tt = proj(pose.tail_tips[1]);

    // Spine + head + beak + tail
    stroke_line_masked(pixmap, rp.x, rp.y, cp.x, cp.y, bw, c_yellow, None);
    stroke_line_masked(pixmap, cp.x, cp.y, hp.x, hp.y, bw, c_yellow, None);
    stroke_line_masked(pixmap, hp.x, hp.y, bp.x, bp.y, bw, c_green, None);
    stroke_line_masked(pixmap, rp.x, rp.y, tm.x, tm.y, bw, c_purple, None);
    stroke_line_masked(pixmap, tm.x, tm.y, tt.x, tt.y, bw, c_purple, None);

    // Wings
    for wing in &pose.wings {
        let sh = proj(wing.shoulder);
        let el = proj(wing.elbow);
        let tp = proj(wing.tip);
        stroke_line_masked(pixmap, sh.x, sh.y, el.x, el.y, bw, c_cyan, None);
        stroke_line_masked(pixmap, el.x, el.y, tp.x, tp.y, bw, c_cyan, None);
        dot(pixmap, sh, c_cyan);
        dot(pixmap, el, c_cyan);
        dot(pixmap, tp, c_cyan);
    }

    // Legs
    for foot in &pose.feet {
        if foot.visibility > 0.05 {
            let hip = proj(foot.hip);
            let ank = proj(foot.ankle);
            let fp = proj(foot.foot);
            stroke_line_masked(pixmap, hip.x, hip.y, ank.x, ank.y, bw, c_red, None);
            stroke_line_masked(pixmap, ank.x, ank.y, fp.x, fp.y, bw, c_red, None);
            dot(pixmap, hip, c_red);
            dot(pixmap, ank, c_red);
            dot(pixmap, fp, c_red);
        }
    }

    dot(pixmap, rp, c_yellow);
    dot(pixmap, cp, c_yellow);
    dot(pixmap, hp, c_green);
    dot(pixmap, bp, c_green);
    dot(pixmap, tt, c_purple);
}

/// Renders the warm chestnut-cream die-cut sticker cursor indicator dot matching the Round Sparrow.
pub fn render_sparrow_cursor_dot(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;

    // Soft ground shadow
    for i in 0..7 {
        let t = i as f32 / 6.0;
        let rx = (4.2 + t * 3.0) * s;
        let ry = (2.4 + t * 1.8) * s;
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
    fill_circle(&mut pm, c, c, r_border, c8(248, 248, 245, 255));
    fill_circle(&mut pm, c, c, r_core, c8(245, 239, 228, 255));

    if let Some(core_path) = PathBuilder::from_circle(c, c, r_core) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&core_path, FillRule::Winding, true, Transform::identity());
            // Warm chestnut sparrow cap on top half
            fill_ellipse_rot(
                &mut pm,
                c,
                c - 2.3 * s,
                4.6 * s,
                2.9 * s,
                0.0,
                c8(125, 75, 48, 255),
                Some(&mask),
            );
            // Iconic tiny chocolate cheek dot + golden beak glint
            fill_circle(&mut pm, c - 1.5 * s, c + 1.0 * s, 0.95 * s, c8(42, 30, 26, 255));
            fill_circle(&mut pm, c + 1.6 * s, c + 0.7 * s, 0.90 * s, c8(232, 168, 56, 255));
        }
        // Crisp dark ink ring so the cream dot pops cleanly on pure white desktops
        let mut ink = Paint::default();
        ink.set_color(c8(54, 34, 24, 255));
        ink.anti_alias = true;
        let st = Stroke {
            width: 0.95 * s,
            ..Stroke::default()
        };
        pm.stroke_path(&core_path, &ink, &st, Transform::identity(), None);
    }

    pm
}

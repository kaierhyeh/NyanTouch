use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{lerp, project, smoothstep, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
    stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule,
};
use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};

use super::{FootPose, SparrowEyeMode, SparrowPose, SparrowVariant, WingPose};

const OUTLINE_INK_RGB: [f32; 3] = [30.0, 28.0, 26.0]; // #1E1C1A bold comic ink

#[inline]
fn c8(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[inline]
fn outline_ink() -> Color {
    c8(30, 28, 26, 255)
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
fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn view_dir() -> Vec3 {
    Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos())
}

#[inline]
fn world_dir_to_body(pose: &SparrowPose, world_dir: Vec3) -> Vec3 {
    world_dir
        .rotate_y(-pose.body_yaw)
        .rotate_x(-pose.body_roll)
        .rotate_z(-pose.body_pitch)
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
    let hr = pose.head_rx * 0.78 / (1.0 + hh * 0.016);
    caps.push(TaperCapsule {
        ax: hx,
        ay: hz,
        ra: hr,
        bx: hx,
        by: hz,
        rb: hr,
    });

    // Tail shadow (when not tucked into a rolling ball)
    if pose.roll_blend < 0.65 {
        let (tbx, tbz, tbh) = project_to_floor(pose.tail_base);
        let tail_ref = pose.tail_tips[0].lerp(pose.tail_tips[2], 0.5);
        let (ttx, ttz, tth) = project_to_floor(tail_ref);
        caps.push(TaperCapsule {
            ax: tbx,
            ay: tbz,
            ra: 5.0 / (1.0 + tbh * 0.022),
            bx: ttx,
            by: ttz,
            rb: 3.0 / (1.0 + tth * 0.024),
        });
    }

    // Spread wing shadows during rapid low-altitude glide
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

/// Renders the Round Sparrow ("球球啾") onto a transparent 320x320 `Pixmap` in crisp
/// bold-outline flat-vector style with NyanTouch's white die-cut sticker border.
pub fn render_sparrow(pixmap: &mut Pixmap, pose: &SparrowPose, scale: f32, show_bones: bool) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    // Calibrate Sparrow default (100% = SCALE_LARGE 1.28) to the cozy 0.78 visual presence!
    let s = scale * 1.15 * (0.78 / 1.28);
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let proj = |p: Vec3| project(p, origin, s);

    let sticker_white = c8(248, 248, 245, 255);
    let ink_col = outline_ink();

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

    // Effective screen-space body ellipses creating the signature bottom-heavy "球球啾" mochi droplet!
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
        rx: pose.head_rx * (0.70 + 0.30 * sxz) * s,
        ry: pose.head_ry * (0.70 + 0.30 * pose.squash.y) * s,
    };

    // Wide squishy lower-belly pillow orb blended smoothly into the torso so EVERY angle has the
    // iconic plump bottom-heavy mochi curve with zero lumps!
    let belly_low_p = proj(body_pt_to_world(
        pose,
        Vec3::new(0.0, lerp(-8.8, -5.8, pose.puff_blend), 0.0),
    ));
    let lower_belly_ell = EllipsePrim {
        cx: belly_low_p.x,
        cy: belly_low_p.y,
        rx: lerp(27.0, 30.2, pose.puff_blend) * sxz * s,
        ry: lerp(20.6, 22.8, pose.puff_blend) * pose.squash.y * s,
    };

    // Signature tall sharp pointed head crest (`冠羽`) ONLY on RedWhiskeredBulbul!
    let crest_scale = if pose.variant == SparrowVariant::RedWhiskeredBulbul {
        (1.0 - pose.roll_blend * 0.86).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let head_up = head_dir_to_world(pose, Vec3::new(0.0, 1.0, 0.0)).normalized();
    let head_fwd = head_dir_to_world(pose, Vec3::new(1.0, 0.0, 0.0)).normalized();
    let crest_root_a = pose.head_pos.add(Vec3::new(
        head_up.x * pose.head_ry * 0.68 + head_fwd.x * 5.2,
        head_up.y * pose.head_ry * 0.68 + head_fwd.y * 5.2,
        head_up.z * pose.head_rx * 0.68 + head_fwd.z * 5.2,
    ));
    let crest_root_b = pose.head_pos.add(Vec3::new(
        head_up.x * pose.head_ry * 0.72 - head_fwd.x * 8.0,
        head_up.y * pose.head_ry * 0.72 - head_fwd.y * 8.0,
        head_up.z * pose.head_rx * 0.72 - head_fwd.z * 8.0,
    ));
    let crest_mid = crest_root_a
        .add(head_up.scale(13.2 * crest_scale))
        .add(head_fwd.scale(3.6 * crest_scale));
    let crest_tip = crest_root_a
        .add(head_up.scale(26.2 * crest_scale))
        .add(head_fwd.scale(6.8 * crest_scale));
    let cra_p = proj(crest_root_a);
    let crb_p = proj(crest_root_b);
    let cm_p = proj(crest_mid);
    let ct_p = proj(crest_tip);
    let crest_caps = [
        TaperCapsule {
            ax: cra_p.x,
            ay: cra_p.y,
            ra: 8.6 * crest_scale * s,
            bx: cm_p.x,
            by: cm_p.y,
            rb: 4.2 * crest_scale * s,
        },
        TaperCapsule {
            ax: crb_p.x,
            ay: crb_p.y,
            ra: 8.4 * crest_scale * s,
            bx: cm_p.x,
            by: cm_p.y,
            rb: 4.1 * crest_scale * s,
        },
        TaperCapsule {
            ax: cm_p.x,
            ay: cm_p.y,
            ra: 4.0 * crest_scale * s,
            bx: ct_p.x,
            by: ct_p.y,
            rb: 0.95 * crest_scale * s,
        },
    ];

    // Tail SDF capsules (matching each variant's exact tail silhouette for the white die-cut sticker halo)
    let tail_r_tip = match pose.variant {
        SparrowVariant::BarnSwallow => 2.1 * s,
        SparrowVariant::LongTailedShrike => 3.0 * s,
        _ => 2.8 * s,
    };
    let tail_caps = [
        TaperCapsule {
            ax: tail_base_p.x,
            ay: tail_base_p.y,
            ra: 6.4 * s,
            bx: tail_mid_p.x,
            by: tail_mid_p.y,
            rb: 5.0 * s,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 4.5 * s,
            bx: tail_tip_p[0].x,
            by: tail_tip_p[0].y,
            rb: tail_r_tip,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 4.5 * s,
            bx: tail_tip_p[2].x,
            by: tail_tip_p[2].y,
            rb: tail_r_tip,
        },
        TaperCapsule {
            ax: tail_mid_p.x,
            ay: tail_mid_p.y,
            ra: 4.2 * s,
            bx: tail_tip_p[1].x,
            by: tail_tip_p[1].y,
            rb: tail_r_tip * 0.95,
        },
    ];

    // Compute tight bounding box for SDF marching squares
    let mut min_x = rump_ell
        .cx
        .min(chest_ell.cx)
        .min(head_ell.cx)
        .min(lower_belly_ell.cx)
        - pose.chest_r * 1.48 * s;
    let mut max_x = rump_ell
        .cx
        .max(chest_ell.cx)
        .max(head_ell.cx)
        .max(lower_belly_ell.cx)
        + pose.chest_r * 1.48 * s;
    let mut min_y = rump_ell
        .cy
        .min(chest_ell.cy)
        .min(head_ell.cy)
        .min(lower_belly_ell.cy)
        - pose.chest_r * 1.48 * s;
    let mut max_y = rump_ell
        .cy
        .max(chest_ell.cy)
        .max(head_ell.cy)
        .max(lower_belly_ell.cy)
        + pose.chest_r * 1.48 * s;

    for c in &tail_caps {
        min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
        max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
        min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
        max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
    }
    if crest_scale > 0.05 {
        for c in &crest_caps {
            min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
            max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
            min_y = min_y.min(c.ay - c.ra).min(c.by - c.rb);
            max_y = max_y.max(c.ay + c.ra).max(c.by + c.rb);
        }
    }

    // Thick comic outline (`2.5 * s`) + crisp NyanTouch white die-cut sticker border outside it!
    let body_ink_w = 2.50 * s;
    let sticker_border = body_ink_w * 0.5 + 2.40 * s; // ~3.65 * s outside iso=0
    let pad = sticker_border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    let step = 2.0_f32;
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_torso = 14.0 * s;
    let k_belly = 9.5 * s;
    let k_head = lerp(13.5, 16.0, pose.puff_blend) * s;
    let k_crest = 2.6 * s;
    let k_tail = 2.8 * s;

    let mut field = vec![1000.0_f32; gw * gh];
    let mut body_only_field = vec![1000.0_f32; gw * gh];
    for gy in 0..gh {
        let py = by0 + gy as f32 * step;
        let row = gy * gw;
        for gx in 0..gw {
            let px = bx0 + gx as f32 * step;
            let d_torso = smin(rump_ell.dist(px, py), chest_ell.dist(px, py), k_torso);
            let d_plump = smin(d_torso, lower_belly_ell.dist(px, py), k_belly);
            let mut d_body = smin(d_plump, head_ell.dist(px, py), k_head);

            // Smoothly blend RedWhiskeredBulbul's iconic tall pointed crest (`冠羽`)!
            if crest_scale > 0.05 {
                let d_crest = crest_caps[0]
                    .dist(px, py)
                    .min(crest_caps[1].dist(px, py))
                    .min(crest_caps[2].dist(px, py));
                d_body = smin(d_body, d_crest, k_crest);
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

    // Pass 1: White die-cut sticker border around tiny feet, beak, exact spread wings, and body+tail SDF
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
                    width: sticker_border * 2.0,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.fill_path(&wpath, &sp, FillRule::Winding, Transform::identity(), None);
                pixmap.stroke_path(&wpath, &sp, &st, Transform::identity(), None);
            }
        }
    }
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, sticker_border) {
        let mut paint = Paint::default();
        paint.set_color(sticker_white);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    // Draw ultra-tiny cute black 3-toe stick feet BEFORE the body orb so the plump bottom
    // outline sits cleanly right over the top of the short legs!
    let mut foot_order = [0usize, 1usize];
    if proj(pose.feet[0].foot).depth > proj(pose.feet[1].foot).depth {
        foot_order.swap(0, 1);
    }
    for &idx in &foot_order {
        draw_foot(pixmap, &pose.feet[idx], origin, s, false);
    }

    // Determine beak front/back sorting (hidden when completely on back of head)
    let beak_facing = head_dir_to_world(pose, Vec3::new(1.0, 0.02, 0.0)).dot(view_dir());
    let beak_in_front = beak_facing > -0.12;
    if !beak_in_front && beak_facing > -0.52 {
        draw_beak(pixmap, pose, origin, s);
    }

    // Determine far vs near wings by projected depth relative to torso center
    let w0_depth = proj(pose.wings[0].elbow).depth;
    let w1_depth = proj(pose.wings[1].elbow).depth;
    let wing_is_near = [
        w0_depth >= center_p.depth - 1.5,
        w1_depth >= center_p.depth - 1.5,
    ];

    // Draw FAR wing(s) behind the main orb
    for i in 0..2 {
        if !wing_is_near[i] {
            draw_wing(pixmap, &pose.wings[i], pose.variant, origin, s, false);
        }
    }

    // Draw perky upturned tail behind body on front / 3/4 front / side views
    let tail_center_depth = 0.5 * (tail_tip_p[0].depth + tail_tip_p[2].depth);
    let tail_in_front = tail_center_depth > center_p.depth + 2.0;
    if !tail_in_front {
        draw_tail_feathers(pixmap, pose.variant, tail_base_p, tail_mid_p, &tail_tip_p, s);
    }

    // Pass 2: Build anti-aliased `body_mask` and shade the 3D flat-vector plumage cleanly per variant!
    let body_path = marching_squares_path(&body_only_field, gw, gh, bx0, by0, step, 0.0);
    let mut body_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref bp) = body_path {
        if let Some(ref mut mask) = body_mask {
            mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
            paint_sparrow_surface_3d(pixmap, pose, origin, s, mask, bx0, by0, bx1, by1);
        }
    }
    let mask_ref = body_mask.as_ref();

    // Pass 3: Bold, crisp, uniform thick dark-charcoal comic outline around the entire mochi orb!
    if let Some(ref bp) = body_path {
        let mut ink = Paint::default();
        ink.set_color(ink_col);
        ink.anti_alias = true;
        let st = Stroke {
            width: body_ink_w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(bp, &ink, &st, Transform::identity(), None);
    }

    // Draw perky tail in front of rump on 3/4 back & rear views!
    if tail_in_front {
        draw_tail_feathers(pixmap, pose.variant, tail_base_p, tail_mid_p, &tail_tip_p, s);
    }

    // Draw NEAR wing(s) snugly over the upper-rear flank (or wide & flapping during FlapGlide!)
    let mut near_indices: Vec<usize> = (0..2).filter(|&i| wing_is_near[i]).collect();
    near_indices.sort_by(|&a, &b| {
        proj(pose.wings[a].elbow)
            .depth
            .partial_cmp(&proj(pose.wings[b].elbow).depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in near_indices {
        draw_wing(pixmap, &pose.wings[i], pose.variant, origin, s, true);
    }

    // Pass 4: Signature "球球啾" cozy almond eyes (strictly front-culled!) & downward dark triangular beak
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

/// Evaluates razor-sharp, anti-aliased 3D flat-vector plumage color-blocking for all 8 "球球啾"
/// variants directly on the smooth orb surface inside `body_mask`.
#[allow(clippy::too_many_arguments)]
fn paint_sparrow_surface_3d(
    pixmap: &mut Pixmap,
    pose: &SparrowPose,
    origin: Vec2,
    s: f32,
    mask: &Mask,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
) {
    let pw = pixmap.width() as usize;
    let ph = pixmap.height() as usize;
    let x0 = (bx0.floor() as isize).clamp(0, pw as isize) as usize;
    let y0 = (by0.floor() as isize).clamp(0, ph as isize) as usize;
    let x1 = (bx1.ceil() as isize).clamp(0, pw as isize) as usize;
    let y1 = (by1.ceil() as isize).clamp(0, ph as isize) as usize;

    // World-space center of the mochi orb for smooth 3D ray-ellipsoid mapping
    let orb_c = body_pt_to_world(pose, Vec3::new(0.0, -0.5, 0.0));
    let orb_p = project(orb_c, origin, s);

    // Effective ellipsoid radii matching the plump bottom-heavy orb in body-local space
    let rx_b = (pose.chest_r * 1.14) * pose.squash.x;
    let ry_b = (pose.chest_r * 1.07) * pose.squash.y;
    let rz_b = (pose.chest_r * 1.14) * pose.squash.z;
    let inv_rx_b = 1.0 / rx_b.max(1.0);
    let inv_ry_b = 1.0 / ry_b.max(1.0);
    let inv_rz_b = 1.0 / rz_b.max(1.0);

    // Orthonormal camera basis vectors mapped into body-local space
    let sin_e = ELEVATION_RAD.sin();
    let cos_e = ELEVATION_RAD.cos();
    let br = world_dir_to_body(pose, Vec3::new(1.0, 0.0, 0.0));
    let bu = world_dir_to_body(pose, Vec3::new(0.0, cos_e, -sin_e));
    let bf = world_dir_to_body(pose, Vec3::new(0.0, sin_e, cos_e));

    // Scaled ray direction in unit-sphere space
    let sd = Vec3::new(bf.x * inv_rx_b, bf.y * inv_ry_b, bf.z * inv_rz_b);
    let a = sd.dot(sd);
    let inv_a = 1.0 / a.max(1e-6);

    // Head offset in body-local space (so head markings track exact 3D eye & beak coordinates!)
    let head_off_b = world_dir_to_body(pose, pose.head_pos.sub(orb_c));
    let inv_hrx = 1.0 / pose.head_rx.max(1.0);
    let inv_hry = 1.0 / pose.head_ry.max(1.0);
    let hy = -pose.head_yaw_rel;
    let hr = -pose.head_roll_rel;
    let hp_ang = -pose.head_pitch_rel;
    let inv_s = 1.0 / s.max(1e-4);

    let mask_data = mask.data();
    let pixels = pixmap.data_mut();
    let variant = pose.variant;

    for py in y0..y1 {
        let v = -((py as f32 + 0.5) - orb_p.y) * inv_s;
        let row_idx = py * pw;
        let ro_y_x = bu.x * v;
        let ro_y_y = bu.y * v;
        let ro_y_z = bu.z * v;

        for px in x0..x1 {
            let idx = row_idx + px;
            let ma = mask_data[idx];
            if ma == 0 {
                continue;
            }

            let u = ((px as f32 + 0.5) - orb_p.x) * inv_s;
            let ro = Vec3::new(
                br.x * u + ro_y_x,
                br.y * u + ro_y_y,
                br.z * u + ro_y_z,
            );
            let so = Vec3::new(ro.x * inv_rx_b, ro.y * inv_ry_b, ro.z * inv_rz_b);
            let b = so.dot(sd);
            let c = so.dot(so) - 1.0;
            let disc = b * b - a * c;
            let t = if disc >= 0.0 {
                (-b + disc.sqrt()) * inv_a
            } else {
                -b * inv_a
            };

            let bp = Vec3::new(ro.x + bf.x * t, ro.y + bf.y * t, ro.z + bf.z * t);
            let b_dir = Vec3::new(bp.x * inv_rx_b, bp.y * inv_ry_b, bp.z * inv_rz_b).normalized();

            let hp = bp
                .sub(head_off_b)
                .rotate_y(hy)
                .rotate_x(hr)
                .rotate_z(hp_ang);
            let h_dir = Vec3::new(hp.x * inv_hrx, hp.y * inv_hry, hp.z * inv_hrx).normalized();

            let rgb = eval_variant_color(variant, b_dir, h_dir);

            let p4 = idx * 4;
            if ma == 255 {
                pixels[p4] = rgb[0].round().clamp(0.0, 255.0) as u8;
                pixels[p4 + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
                pixels[p4 + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
                pixels[p4 + 3] = 255;
            } else {
                let alpha = ma as f32 / 255.0;
                let inv_alpha = 1.0 - alpha;
                pixels[p4] = (rgb[0] * alpha + pixels[p4] as f32 * inv_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                pixels[p4 + 1] = (rgb[1] * alpha + pixels[p4 + 1] as f32 * inv_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                pixels[p4 + 2] = (rgb[2] * alpha + pixels[p4 + 2] as f32 * inv_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                pixels[p4 + 3] = (255.0 * alpha + pixels[p4 + 3] as f32 * inv_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Clean flat-vector color-blocking shader for all 8 "球球啾之中國的雀類" variants!
/// `b_dir`: normalized 3D body-local surface point (`+X` forward, `+Y` up, `±Z` sides).
/// `h_dir`: normalized 3D head-local surface point (locked directly to eyes at `h_az = ±0.50, h_el = +0.16`
/// and beak at `h_az = 0.0, h_el = +0.02`).
#[inline]
fn eval_variant_color(variant: SparrowVariant, b_dir: Vec3, h_dir: Vec3) -> [f32; 3] {
    let aa = 0.026_f32;
    let h_az = h_dir.z.atan2(h_dir.x).abs(); // 0 = front beak, PI/2 = side, PI = back
    let h_el = h_dir.y.clamp(-1.0, 1.0).asin(); // -PI/2..+PI/2
    let b_az = b_dir.z.atan2(b_dir.x).abs();

    match variant {
        // 1. 樹麻雀 (Tree Sparrow — center of reference sheet)
        SparrowVariant::TreeSparrow => {
            let belly = [237.0, 215.0, 190.0]; // #EDD7BE warm sandy-beige
            let belly_shade = [226.0, 200.0, 172.0];
            let back_brown = [139.0, 86.0, 56.0]; // #8B5638 warm chestnut-brown
            let crown_brown = [139.0, 86.0, 56.0];
            let cheek_white = [250.0, 247.0, 243.0];
            let mask_dark = [40.0, 36.0, 34.0]; // #282422 charcoal eye mask
            let cheek_dot = [52.0, 41.0, 36.0];

            // Huge clean warm sandy-beige round belly with subtle bottom curve shading
            let mut col = mix_rgb(belly, belly_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Warm chestnut back mantle wrapping cleanly along the rear/upper sides
            let back_line = -0.10 + 0.20 * (b_az / PI).powi(2);
            let is_back = smoothstep(1.38, 1.72, b_az) * smoothstep(back_line - 0.10, back_line + 0.10, b_dir.y);
            col = mix_rgb(col, back_brown, is_back);

            // Crisp rounded pure-white cheek patch nestled under the eye & framing the face
            let cheek_bot = -0.32 + 0.14 * (h_az / 1.45).powi(2);
            let is_cheek = smoothstep(1.50, 1.26, h_az)
                * smoothstep(cheek_bot - aa, cheek_bot + aa, h_el)
                * smoothstep(0.28 + aa, 0.28 - aa, h_el);
            col = mix_rgb(col, cheek_white, is_cheek);

            // Iconic cute compact dark-brown cheek dot nestled inside each white cheek!
            let d_spot = (((h_az - 0.84) / 0.16).powi(2) + ((h_el + 0.08) / 0.095).powi(2)).sqrt();
            let is_spot = 1.0 - smoothstep(0.84, 1.08, d_spot);
            col = mix_rgb(col, cheek_dot, is_spot * is_cheek);

            // Delicate tiny dark chin shadow right beneath the beak
            let d_chin = ((h_az / 0.15).powi(2) + ((h_el + 0.11) / 0.09).powi(2)).sqrt();
            let is_chin = 1.0 - smoothstep(0.80, 1.08, d_chin);
            col = mix_rgb(col, mask_dark, is_chin);

            // Sleek dark charcoal eye mask connecting across eyes & bridge of beak
            let mask_top = 0.28 - 0.03 * (h_az / 1.2).powi(2);
            let mask_bot = 0.06 + 0.03 * ((h_az - 0.50) / 0.6).powi(2);
            let is_mask = smoothstep(1.16, 0.94, h_az)
                * smoothstep(mask_bot - aa, mask_bot + aa, h_el)
                * smoothstep(mask_top + aa, mask_top - aa, h_el);
            col = mix_rgb(col, mask_dark, is_mask);

            // Warm chestnut-brown cap covering crown & curving smoothly over nape
            let cap_line = 0.27 - 0.22 * smoothstep(1.10, 2.25, h_az);
            let is_cap = smoothstep(cap_line - aa, cap_line + aa, h_el);
            col = mix_rgb(col, crown_brown, is_cap);

            col
        }

        // 2. 北長尾山雀 / 雪之妖精 (Long-Tailed Tit — middle-left of reference sheet)
        SparrowVariant::LongTailedTit => {
            let snow = [250.0, 251.0, 253.0]; // #FAFBFD pure snow-white puffball
            let snow_shade = [235.0, 240.0, 247.0];
            let back_blush = [242.0, 238.0, 242.0];

            let mut col = mix_rgb(snow, snow_shade, smoothstep(-0.62, -0.88, b_dir.y));
            let is_nape = smoothstep(1.90, 2.38, b_az) * smoothstep(-0.04, 0.24, b_dir.y);
            col = mix_rgb(col, back_blush, is_nape * 0.50);
            col
        }

        // 3. 紅頭長尾山雀 (Black-Throated Tit — top-left of reference sheet)
        SparrowVariant::BlackThroatedTit => {
            let belly = [250.0, 242.0, 238.0]; // #FAF2EE soft warm cream-white lower belly
            let belly_shade = [238.0, 224.0, 218.0];
            let rust = [200.0, 90.0, 50.0]; // #C85A32 rich rust-orange crown & broad chest band
            let back_slate = [110.0, 120.0, 134.0]; // slate-grey mantle
            let white_chin = [250.0, 249.0, 247.0];
            let black_mask = [32.0, 30.0, 31.0]; // #201E1F bold black bandit mask

            // Soft warm pinkish-white lower belly
            let mut col = mix_rgb(belly, belly_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // BROAD vibrant rust-orange chest band sweeping cleanly across the ENTIRE front chest & flanks!
            let chest_bot = -0.22 + 0.24 * (b_az / 1.95).powi(2);
            let is_chest = smoothstep(2.10, 1.55, b_az)
                * smoothstep(chest_bot - aa, chest_bot + aa, b_dir.y)
                * smoothstep(0.48 + aa, 0.36, b_dir.y);
            col = mix_rgb(col, rust, is_chest);

            // Cool slate-grey back mantle
            let is_back = smoothstep(1.52, 1.88, b_az) * smoothstep(-0.18, 0.06, b_dir.y);
            col = mix_rgb(col, back_slate, is_back);

            // Slim crisp pure-white chin & cheek collar tucked right below the black bandit mask!
            let chin_bot = -0.22 + 0.14 * (h_az / 1.38).powi(2);
            let is_chin = smoothstep(1.42, 1.18, h_az)
                * smoothstep(chin_bot - aa, chin_bot + aa, h_el)
                * smoothstep(0.08 + aa, 0.04, h_el);
            col = mix_rgb(col, white_chin, is_chin);

            // Cute tiny dark throat dot centered inside the white chin
            let d_throat = ((h_az / 0.20).powi(2) + ((h_el + 0.10) / 0.085).powi(2)).sqrt();
            let is_throat = 1.0 - smoothstep(0.80, 1.08, d_throat);
            col = mix_rgb(col, black_mask, is_throat * is_chin);

            // Bold thick black bandit eye mask wrapping across eyes & cheeks
            let mask_top = 0.34 - 0.04 * (h_az / 1.45).powi(2);
            let mask_bot = 0.04 + 0.04 * (h_az / 1.45).powi(2);
            let is_mask = smoothstep(1.54, 1.30, h_az)
                * smoothstep(mask_bot - aa, mask_bot + aa, h_el)
                * smoothstep(mask_top + aa, mask_top - aa, h_el);
            col = mix_rgb(col, black_mask, is_mask);

            // Rich rust-orange crown cap covering top of head & curving down nape
            let cap_line = 0.33 - 0.18 * smoothstep(1.25, 2.25, h_az);
            let is_cap = smoothstep(cap_line - aa, cap_line + aa, h_el);
            col = mix_rgb(col, rust, is_cap);

            col
        }

        // 4. 灰藍山雀 (Azure Tit — top-center of reference sheet)
        SparrowVariant::AzureTit => {
            let snow = [247.0, 250.0, 253.0]; // #F7FAFD snowy white crown & round belly
            let snow_shade = [228.0, 237.0, 247.0];
            let eye_blue = [84.0, 116.0, 156.0]; // #54749C slate/sky-blue eye stripe
            let nape_blue = [114.0, 152.0, 194.0]; // #7298C2 soft sky-blue nape & upper mantle

            // Pure snow-white crown & huge snowy round belly
            let mut col = mix_rgb(snow, snow_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Soft sky-blue upper-back mantle strictly behind the shoulder (never bleeding onto the white crown!)
            let is_back = smoothstep(1.75, 2.08, b_az)
                * smoothstep(-0.08, 0.14, b_dir.y)
                * smoothstep(0.45, 0.25, h_el);
            col = mix_rgb(col, nape_blue, is_back);

            // Delicate slate-blue / sky-blue eye stripe curving gracefully around the nape into a collar!
            let stripe_center = 0.16 - 0.12 * smoothstep(0.95, 2.15, h_az);
            let stripe_half = lerp(0.062, 0.105, smoothstep(0.90, 2.05, h_az));
            let d_stripe = (h_el - stripe_center).abs();
            let is_stripe = 1.0 - smoothstep(stripe_half - aa, stripe_half + aa, d_stripe);
            let front_taper = smoothstep(0.04, 0.26, h_az) * 0.65 + 0.35;
            let stripe_col = mix_rgb(eye_blue, nape_blue, smoothstep(1.15, 2.05, h_az));
            col = mix_rgb(col, stripe_col, is_stripe * front_taper);

            // Subtle crisp thin dark-blue eye-line accent
            let core_stripe = (1.0 - smoothstep(0.030, 0.056, (h_el - 0.16).abs()))
                * smoothstep(1.22, 0.88, h_az);
            col = mix_rgb(col, [50.0, 76.0, 114.0], core_stripe * 0.72);

            col
        }

        // 5. 紅耳鵯 (Red-Whiskered Bulbul — top-right of reference sheet)
        SparrowVariant::RedWhiskeredBulbul => {
            let belly = [245.0, 229.0, 218.0]; // #F5E5DA soft warm cream-peach belly
            let belly_shade = [232.0, 208.0, 192.0];
            let back_brown = [104.0, 77.0, 62.0]; // dark warm umber back
            let hood_dark = [38.0, 33.0, 30.0]; // #26211E dark charcoal crest & hood
            let cheek_white = [251.0, 250.0, 248.0];
            let crimson_red = [217.0, 56.0, 50.0]; // #D93832 iconic crimson ear whisker!

            // Huge clean soft warm cream-peach belly
            let mut col = mix_rgb(belly, belly_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Warm dark umber-brown back mantle
            let is_back = smoothstep(1.32, 1.66, b_az) * smoothstep(-0.18, 0.06, b_dir.y);
            col = mix_rgb(col, back_brown, is_back);

            // Dark charcoal-black head hood & tall sharp pointed crest!
            let hood_bot = 0.12 - 0.24 * smoothstep(0.95, 1.65, h_az)
                + 0.14 * smoothstep(1.85, 2.55, h_az);
            let is_hood = smoothstep(hood_bot - aa, hood_bot + aa, h_el);
            col = mix_rgb(col, hood_dark, is_hood);

            // Clean dark charcoal lower-cheek moustachial border framing the side/lower white cheek
            let frame_bot = -0.28 + 0.14 * (h_az / 1.25).powi(2);
            let is_cheek_frame = smoothstep(1.36, 1.14, h_az)
                * smoothstep(0.22, 0.42, h_az) // open slightly at front throat just like reference!
                * smoothstep(frame_bot - aa, frame_bot + aa, h_el)
                * smoothstep(0.14 + aa, 0.10, h_el);
            col = mix_rgb(col, hood_dark, is_cheek_frame);

            // Bright pure-white puffy cheek patch nestled cleanly under the eye
            let cheek_bot = -0.23 + 0.14 * (h_az / 1.20).powi(2);
            let is_cheek = smoothstep(1.26, 1.04, h_az)
                * smoothstep(cheek_bot - aa, cheek_bot + aa, h_el)
                * smoothstep(0.12 + aa, 0.08, h_el);
            col = mix_rgb(col, cheek_white, is_cheek);

            // Iconic crisp TINY vibrant crimson-red ear whisker teardrop right behind/under the eye!
            let d_red = (((h_az - 0.78) / 0.17).powi(2) + ((h_el - 0.10) / 0.072).powi(2)).sqrt();
            let is_red = 1.0 - smoothstep(0.82, 1.06, d_red);
            col = mix_rgb(col, crimson_red, is_red);

            col
        }

        // 6. 家燕 (Barn Swallow — middle-right of reference sheet)
        SparrowVariant::BarnSwallow => {
            let belly = [250.0, 251.0, 253.0]; // #FAFBFD crisp pure-white round belly
            let belly_shade = [234.0, 239.0, 246.0];
            let navy = [38.0, 59.0, 94.0]; // #263B5E glossy deep navy-blue
            let navy_hi = [54.0, 82.0, 126.0];
            let slate_band = [96.0, 103.0, 116.0]; // #606774 distinct dark slate-grey chest band!
            let rust = [217.0, 90.0, 43.0]; // #D95A2B vibrant rust-orange forehead & throat

            // Crisp pure-white lower belly
            let mut col = mix_rgb(belly, belly_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Bold distinct dark slate-grey curved chest band directly beneath the rust throat!
            let band_bot = -0.24 + 0.30 * (b_az / 1.65).powi(2);
            let is_band = smoothstep(1.75, 1.38, b_az)
                * smoothstep(band_bot - aa, band_bot + aa, b_dir.y)
                * smoothstep(0.34 + aa, 0.24, b_dir.y);
            col = mix_rgb(col, slate_band, is_band);

            // Glossy deep navy-blue back mantle & crown hood
            let is_back = smoothstep(1.38, 1.72, b_az) * smoothstep(-0.16, 0.08, b_dir.y);
            col = mix_rgb(col, navy, is_back);

            let hood_line = 0.08 - 0.14 * smoothstep(0.90, 1.95, h_az);
            let is_hood = smoothstep(hood_line - aa, hood_line + aa, h_el);
            let gloss = smoothstep(0.45, 0.88, h_el) * 0.45;
            col = mix_rgb(col, mix_rgb(navy, navy_hi, gloss), is_hood);

            // Vibrant rust-orange compact throat/bib right below beak (leaving the grey chest band clearly visible!)
            let throat_bot = -0.24 + 0.22 * (h_az / 1.02).powi(2);
            let is_throat = smoothstep(1.04, 0.84, h_az)
                * smoothstep(throat_bot - aa, throat_bot + aa, h_el)
                * smoothstep(0.10 + aa, 0.06, h_el);
            col = mix_rgb(col, rust, is_throat);

            // Vibrant rust-orange forehead patch above the beak!
            let d_forehead = ((h_az / 0.46).powi(2) + ((h_el - 0.24) / 0.12).powi(2)).sqrt();
            let is_forehead = 1.0 - smoothstep(0.84, 1.08, d_forehead);
            col = mix_rgb(col, rust, is_forehead);

            // Deep navy eye lore mask framing the eyes between rust forehead & rust throat
            let d_eye_mask = (((h_az - 0.54) / 0.34).powi(2) + ((h_el - 0.16) / 0.105).powi(2)).sqrt();
            let is_eye_mask = 1.0 - smoothstep(0.84, 1.08, d_eye_mask);
            col = mix_rgb(col, [30.0, 46.0, 74.0], is_eye_mask);

            col
        }

        // 7. 大山雀 (Great Tit — bottom-left of reference sheet)
        SparrowVariant::GreatTit => {
            let yellow = [250.0, 240.0, 166.0]; // #FAF0A6 soft butter-yellow round belly
            let yellow_shade = [238.0, 224.0, 134.0];
            let olive_back = [110.0, 122.0, 102.0]; // #6E7A66 olive-slate mantle
            let jet_black = [34.0, 37.0, 42.0]; // #22252A glossy jet-black hood & vertical tie
            let cheek_white = [250.0, 251.0, 253.0];

            // Huge plump soft butter-yellow round belly
            let mut col = mix_rgb(yellow, yellow_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Olive-slate back mantle
            let is_back = smoothstep(1.38, 1.72, b_az) * smoothstep(-0.18, 0.06, b_dir.y);
            col = mix_rgb(col, olive_back, is_back);

            // Iconic bold vertical black necktie stripe splitting the yellow belly straight down the center!
            let tie_hw = lerp(0.145, 0.21, smoothstep(-0.65, 0.25, b_dir.y));
            let is_tie = smoothstep(-0.10, 0.15, b_dir.x)
                * (1.0 - smoothstep(tie_hw - aa, tie_hw + aa, b_dir.z.abs()))
                * smoothstep(0.45 + aa, 0.35, b_dir.y);
            col = mix_rgb(col, jet_black, is_tie);

            // Glossy jet-black head cap, mask, collar & throat
            let hood_bot = -0.22 + 0.18 * smoothstep(1.15, 2.05, h_az);
            let is_hood = smoothstep(hood_bot - aa, hood_bot + aa, h_el);
            col = mix_rgb(col, jet_black, is_hood);

            // Crisp pure-white rounded cheek patches completely framed inside the jet-black hood!
            let d_cheek = (((h_az - 0.88) / 0.44).powi(2) + ((h_el + 0.01) / 0.165).powi(2)).sqrt();
            let is_cheek = 1.0 - smoothstep(0.86, 1.06, d_cheek);
            col = mix_rgb(col, cheek_white, is_cheek);

            col
        }

        // 8. 棕背伯勞 (Long-Tailed Shrike — bottom-center of reference sheet)
        SparrowVariant::LongTailedShrike => {
            let belly = [250.0, 243.0, 236.0]; // #FAF3EC clean soft cream belly
            let belly_shade = [238.0, 226.0, 214.0];
            let silver_grey = [166.0, 176.0, 186.0]; // #A6B0BA cool silver-grey crown & upper mantle
            let cinnamon = [214.0, 128.0, 82.0]; // #D68052 warm cinnamon-orange flanks & lower back
            let bandit_black = [34.0, 33.0, 35.0]; // #222123 bold jet-black bandit eye mask

            // Clean soft cream round belly
            let mut col = mix_rgb(belly, belly_shade, smoothstep(-0.58, -0.86, b_dir.y));

            // Warm cinnamon-orange flanks & lower back wrapping richly along sides & shoulder!
            let flank_bot = -0.30 + 0.18 * smoothstep(1.30, 0.76, b_az);
            let is_flank = smoothstep(0.78, 1.08, b_az)
                * smoothstep(flank_bot - aa, flank_bot + aa, b_dir.y)
                * smoothstep(0.46 + aa, 0.24, b_dir.y);
            col = mix_rgb(col, cinnamon, is_flank);

            // Cool silver-grey crown & upper back mantle
            let crown_line = 0.28 - 0.14 * smoothstep(1.25, 2.25, h_az);
            let is_crown = smoothstep(crown_line - aa, crown_line + aa, h_el);
            col = mix_rgb(col, silver_grey, is_crown);

            // Bold thick jet-black bandit eye mask across forehead bridge & eyes!
            let mask_top = 0.31 - 0.03 * (h_az / 1.38).powi(2);
            let mask_bot = 0.05 + 0.04 * (h_az / 1.38).powi(2);
            let is_mask = smoothstep(1.42, 1.18, h_az)
                * smoothstep(mask_bot - aa, mask_bot + aa, h_el)
                * smoothstep(mask_top + aa, mask_top - aa, h_el);
            col = mix_rgb(col, bandit_black, is_mask);

            col
        }
    }
}

/// Per-variant wing color palette `(main_fill, bar_accent, dark_tip)`.
fn wing_palette(variant: SparrowVariant, is_near: bool) -> (Color, Color, Color) {
    let k = if is_near { 1.0_f32 } else { 0.88_f32 };
    let sc = |r: u8, g: u8, b: u8| -> Color {
        c8(
            (r as f32 * k) as u8,
            (g as f32 * k) as u8,
            (b as f32 * k) as u8,
            255,
        )
    };
    match variant {
        SparrowVariant::TreeSparrow => (sc(142, 92, 60), sc(242, 224, 198), sc(64, 42, 30)),
        SparrowVariant::LongTailedTit => (sc(46, 44, 48), sc(204, 168, 172), sc(248, 250, 252)),
        SparrowVariant::BlackThroatedTit => (sc(104, 114, 128), sc(200, 92, 54), sc(42, 44, 48)),
        SparrowVariant::AzureTit => (sc(48, 82, 134), sc(245, 249, 253), sc(118, 158, 202)),
        SparrowVariant::RedWhiskeredBulbul => (sc(98, 72, 58), sc(126, 98, 82), sc(56, 40, 32)),
        SparrowVariant::BarnSwallow => (sc(38, 59, 94), sc(60, 88, 132), sc(26, 40, 66)),
        SparrowVariant::GreatTit => (sc(82, 92, 84), sc(244, 247, 250), sc(42, 46, 52)),
        SparrowVariant::LongTailedShrike => (sc(214, 128, 82), sc(248, 244, 238), sc(34, 33, 36)),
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

/// Draws a single wing (compact tucked flat-vector wing along the upper-rear flank,
/// or spread flapping scalloped feather fan during `FlapGlide`).
fn draw_wing(
    pixmap: &mut Pixmap,
    wing: &WingPose,
    variant: SparrowVariant,
    origin: Vec2,
    s: f32,
    is_near: bool,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let sh = proj(wing.shoulder);
    let el = proj(wing.elbow);
    let tp = proj(wing.tip);

    let (wing_main, wing_accent, wing_dark) = wing_palette(variant, is_near);
    let ink_col = outline_ink();

    if wing.spread < 0.22 {
        // Cute rounded-shoulder folded wing-shell sloping cleanly along the upper-rear flank!
        let dx = tp.x - sh.x;
        let dy = tp.y - sh.y;
        let len = dx.hypot(dy).max(5.5 * s);
        let ang = dy.atan2(dx);
        let ux = ang.cos();
        let uy = ang.sin();
        let nx = -uy;
        let ny = ux;

        let cx = sh.x * 0.34 + el.x * 0.36 + tp.x * 0.30;
        let cy = sh.y * 0.34 + el.y * 0.36 + tp.y * 0.30;
        let rx = (len * 0.56).max(7.8 * s);
        let ry = (6.8 * s).min(rx * 0.68).max(4.4 * s);

        // Rounded front shoulder sweeping smoothly to a neat tucked rear wingtip!
        let p_front_top = (cx - ux * rx * 0.65 - nx * ry * 0.85, cy - uy * rx * 0.65 - ny * ry * 0.85);
        let p_front_bot = (cx - ux * rx * 0.65 + nx * ry * 0.85, cy - uy * rx * 0.65 + ny * ry * 0.85);
        let p_shoulder_ctrl = (cx - ux * rx * 1.18, cy - uy * rx * 1.18);
        let p_back = (cx + ux * rx * 1.02, cy + uy * rx * 1.02);
        let c_top = (cx + ux * rx * 0.15 - nx * ry * 1.10, cy + uy * rx * 0.15 - ny * ry * 1.10);
        let c_bot = (cx + ux * rx * 0.15 + nx * ry * 1.10, cy + uy * rx * 0.15 + ny * ry * 1.10);

        let mut pb = PathBuilder::new();
        pb.move_to(p_front_top.0, p_front_top.1);
        pb.quad_to(c_top.0, c_top.1, p_back.0, p_back.1);
        pb.quad_to(c_bot.0, c_bot.1, p_front_bot.0, p_front_bot.1);
        pb.quad_to(p_shoulder_ctrl.0, p_shoulder_ctrl.1, p_front_top.0, p_front_top.1);
        pb.close();

        if let Some(wpath) = pb.finish() {
            let mut fp = Paint::default();
            fp.set_color(wing_main);
            fp.anti_alias = true;
            pixmap.fill_path(&wpath, &fp, FillRule::Winding, Transform::identity(), None);

            // Clean flat-vector longitudinal layered wing feathers clipped inside `wpath`!
            if let Some(mut wmask) = Mask::new(pixmap.width(), pixmap.height()) {
                wmask.fill_path(&wpath, FillRule::Winding, true, Transform::identity());

                // Lower/outer dark primary feather layer running smoothly along the wing length
                let p0 = (cx - ux * rx * 0.45 + nx * ry * 0.48, cy - uy * rx * 0.45 + ny * ry * 0.48);
                let p1 = (cx + ux * rx * 1.05 + nx * ry * 0.25, cy + uy * rx * 1.05 + ny * ry * 0.25);
                stroke_line_masked(
                    pixmap,
                    p0.0,
                    p0.1,
                    p1.0,
                    p1.1,
                    ry * 1.05,
                    wing_dark,
                    Some(&wmask),
                );

                // Crisp covert accent feather stripe running cleanly along mid-wing!
                let b0 = (cx - ux * rx * 0.65, cy - uy * rx * 0.65);
                let b1 = (cx + ux * rx * 0.72, cy + uy * rx * 0.72);
                let bar_w = match variant {
                    SparrowVariant::TreeSparrow | SparrowVariant::AzureTit | SparrowVariant::GreatTit => 2.5 * s,
                    SparrowVariant::LongTailedTit | SparrowVariant::LongTailedShrike => 2.7 * s,
                    _ => 1.7 * s,
                };
                stroke_line_masked(
                    pixmap,
                    b0.0,
                    b0.1,
                    b1.0,
                    b1.1,
                    bar_w,
                    wing_accent,
                    Some(&wmask),
                );
            }

            // Bold crisp comic outline matching the orb!
            let mut ip = Paint::default();
            ip.set_color(ink_col);
            ip.anti_alias = true;
            let st = Stroke {
                width: 2.10 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&wpath, &ip, &st, Transform::identity(), None);
        }
    } else {
        // Outstretched flapping short wing with scalloped primary feather fan + soft motion-smear trail!
        let p0 = proj(wing.primaries[0]);
        let p1 = proj(wing.primaries[1]);
        let p2 = proj(wing.primaries[2]);
        let p3 = proj(wing.primaries[3]);

        // Soft translucent white/cream feather motion-smear fan during brisk wingbeat sweep!
        let smear_str = ((wing.spread - 0.35) / 0.65).clamp(0.0, 1.0)
            * (1.0 - (wing.flap_angle.abs() / 1.05).clamp(0.0, 1.0));
        if smear_str > 0.10 {
            let trail_dy = if wing.flap_angle < 0.0 { -11.0 * s } else { 8.5 * s };
            let mut spb = PathBuilder::new();
            spb.move_to(sh.x, sh.y);
            spb.quad_to(
                el.x,
                el.y + trail_dy * 0.65,
                p0.x,
                p0.y + trail_dy,
            );
            spb.line_to(p0.x, p0.y);
            spb.line_to(p2.x, p2.y);
            spb.line_to(p3.x, p3.y + trail_dy * 0.35);
            spb.close();
            if let Some(spath) = spb.finish() {
                let mut sp = Paint::default();
                sp.set_color(rgba_clamped(0.98, 0.98, 0.96, smear_str * 0.36));
                sp.anti_alias = true;
                pixmap.fill_path(&spath, &sp, FillRule::Winding, Transform::identity(), None);
            }
        }

        if let Some(wpath) = build_spread_wing_path(wing, origin, s) {
            let mut fill_p = Paint::default();
            fill_p.set_color(wing_main);
            fill_p.anti_alias = true;
            pixmap.fill_path(&wpath, &fill_p, FillRule::Winding, Transform::identity(), None);

            // Clipped primary feather accents & covert wing-bar
            if let Some(mut wmask) = Mask::new(pixmap.width(), pixmap.height()) {
                wmask.fill_path(&wpath, FillRule::Winding, true, Transform::identity());
                for &pt in &[p0, p1, p2, p3] {
                    let mid_x = lerp(el.x, pt.x, 0.50);
                    let mid_y = lerp(el.y, pt.y, 0.50);
                    stroke_line_masked(
                        pixmap,
                        mid_x,
                        mid_y,
                        pt.x,
                        pt.y,
                        3.5 * s,
                        wing_dark,
                        Some(&wmask),
                    );
                }
                let b0 = (lerp(sh.x, p0.x, 0.45), lerp(sh.y, p0.y, 0.45));
                let b1 = (lerp(sh.x, p3.x, 0.52), lerp(sh.y, p3.y, 0.52));
                stroke_line_masked(
                    pixmap,
                    b0.0,
                    b0.1,
                    b1.0,
                    b1.1,
                    2.6 * s,
                    wing_accent,
                    Some(&wmask),
                );
            }

            // Crisp bold dark comic outline around the outstretched wing
            let mut ink_p = Paint::default();
            ink_p.set_color(ink_col);
            ink_p.anti_alias = true;
            let st = Stroke {
                width: 2.15 * s,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&wpath, &ink_p, &st, Transform::identity(), None);
        }
    }
}

/// Draws the perky upturned tail with bold comic outline:
/// - Iconic V-notched twin-feather tail for standard "球球啾" songbirds
/// - Deeply forked glossy navy-blue swallow tail with crisp white inner spots for `BarnSwallow`
/// - Taller sleek upright jet-black tail for `LongTailedShrike`
fn draw_tail_feathers(
    pixmap: &mut Pixmap,
    variant: SparrowVariant,
    base: Projected,
    mid: Projected,
    tips: &[Projected; 3],
    s: f32,
) {
    let ink_col = outline_ink();
    let (tail_fill, tail_stripe) = match variant {
        SparrowVariant::TreeSparrow => (c8(116, 74, 48, 255), Some(c8(82, 50, 32, 255))),
        SparrowVariant::LongTailedTit => (c8(38, 36, 40, 255), Some(c8(248, 250, 253, 255))),
        SparrowVariant::BlackThroatedTit => (c8(46, 50, 58, 255), Some(c8(244, 246, 250, 255))),
        SparrowVariant::AzureTit => (c8(48, 82, 134, 255), Some(c8(246, 249, 253, 255))),
        SparrowVariant::RedWhiskeredBulbul => (c8(88, 62, 48, 255), Some(c8(56, 38, 30, 255))),
        SparrowVariant::BarnSwallow => (c8(34, 52, 84, 255), Some(c8(246, 248, 252, 255))),
        SparrowVariant::GreatTit => (c8(44, 48, 54, 255), Some(c8(244, 247, 250, 255))),
        SparrowVariant::LongTailedShrike => (c8(34, 33, 36, 255), Some(c8(78, 78, 84, 255))),
    };

    let t_left = tips[0];
    let t_notch = tips[1];
    let t_right = tips[2];

    let center_tip_x = 0.5 * (t_left.x + t_right.x);
    let center_tip_y = 0.5 * (t_left.y + t_right.y);
    let dx = center_tip_x - base.x;
    let dy = center_tip_y - base.y;
    let len = dx.hypot(dy).max(2.0 * s);
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;

    let (hw_base, hw_tip_pad) = match variant {
        SparrowVariant::BarnSwallow => (4.4 * s, 1.4 * s),
        SparrowVariant::LongTailedShrike => (4.0 * s, 2.4 * s),
        _ => (4.5 * s, 2.6 * s),
    };

    // Order left/right tip consistently with screen normal `n` so the polygon never self-intersects!
    let proj_l = (t_left.x - center_tip_x) * nx + (t_left.y - center_tip_y) * ny;
    let proj_r = (t_right.x - center_tip_x) * nx + (t_right.y - center_tip_y) * ny;
    let (tip_neg, tip_pos) = if proj_l <= proj_r {
        (t_left, t_right)
    } else {
        (t_right, t_left)
    };

    // Ensure crisp V-notch width even in pure side-profile views where left/right tips overlap in screen space
    let sep = (tip_pos.x - tip_neg.x).hypot(tip_pos.y - tip_neg.y);
    let min_sep = match variant {
        SparrowVariant::BarnSwallow => 8.5 * s,
        SparrowVariant::LongTailedShrike => 4.2 * s,
        _ => 6.2 * s,
    };
    let extra_spread = ((min_sep - sep).max(0.0)) * 0.5;
    let p_neg = (tip_neg.x - nx * (extra_spread + hw_tip_pad * 0.4), tip_neg.y - ny * (extra_spread + hw_tip_pad * 0.4));
    let p_pos = (tip_pos.x + nx * (extra_spread + hw_tip_pad * 0.4), tip_pos.y + ny * (extra_spread + hw_tip_pad * 0.4));

    let notch_pt = match variant {
        SparrowVariant::LongTailedShrike => {
            // Sleek clean squared/gently rounded shrike tail tip (minimal notch!)
            (center_tip_x + ux * 1.4 * s, center_tip_y + uy * 1.4 * s)
        }
        SparrowVariant::BarnSwallow => {
            // Deep dramatic swallow V-fork!
            (lerp(mid.x, t_notch.x, 0.72), lerp(mid.y, t_notch.y, 0.72))
        }
        _ => {
            // Cute crisp V-notched twin-feather tail!
            (lerp(center_tip_x, mid.x, 0.34), lerp(center_tip_y, mid.y, 0.34))
        }
    };

    let mut pb = PathBuilder::new();
    pb.move_to(base.x - nx * hw_base, base.y - ny * hw_base);
    pb.quad_to(
        mid.x - nx * hw_base * 0.96,
        mid.y - ny * hw_base * 0.96,
        p_neg.0,
        p_neg.1,
    );
    pb.line_to(notch_pt.0, notch_pt.1);
    pb.line_to(p_pos.0, p_pos.1);
    pb.quad_to(
        mid.x + nx * hw_base * 0.96,
        mid.y + ny * hw_base * 0.96,
        base.x + nx * hw_base,
        base.y + ny * hw_base,
    );
    pb.close();

    if let Some(tpath) = pb.finish() {
        let mut fp = Paint::default();
        fp.set_color(tail_fill);
        fp.anti_alias = true;
        pixmap.fill_path(&tpath, &fp, FillRule::Winding, Transform::identity(), None);

        // Species-specific tail detail clipped cleanly inside `tpath`
        if let Some(stripe_col) = tail_stripe {
            if let Some(mut tmask) = Mask::new(pixmap.width(), pixmap.height()) {
                tmask.fill_path(&tpath, FillRule::Winding, true, Transform::identity());
                if variant == SparrowVariant::BarnSwallow {
                    // Iconic tiny crisp white inner tail spots on the forked swallow tail!
                    let sp1 = (lerp(mid.x, p_neg.0, 0.45), lerp(mid.y, p_neg.1, 0.45));
                    let sp2 = (lerp(mid.x, p_pos.0, 0.45), lerp(mid.y, p_pos.1, 0.45));
                    fill_ellipse_rot(pixmap, sp1.0, sp1.1, 1.55 * s, 1.1 * s, uy.atan2(ux), stripe_col, Some(&tmask));
                    fill_ellipse_rot(pixmap, sp2.0, sp2.1, 1.55 * s, 1.1 * s, uy.atan2(ux), stripe_col, Some(&tmask));
                } else {
                    // Crisp longitudinal feather stripe along center/edge
                    stroke_line_masked(
                        pixmap,
                        lerp(base.x, mid.x, 0.35),
                        lerp(base.y, mid.y, 0.35),
                        lerp(mid.x, center_tip_x, 0.90),
                        lerp(mid.y, center_tip_y, 0.90),
                        1.75 * s,
                        stripe_col,
                        Some(&tmask),
                    );
                }
            }
        }

        // Bold crisp comic outline around the tail!
        let mut ip = Paint::default();
        ip.set_color(ink_col);
        ip.anti_alias = true;
        let st = Stroke {
            width: 2.15 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&tpath, &ip, &st, Transform::identity(), None);
    }
}

/// Draws ultra-tiny cute dark-black 3-toe stick feet tucked right under the bottom edge of the orb!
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
        let w_leg = 5.4 * s;
        let w_toe = 4.8 * s;
        stroke_line_masked(pixmap, hip.x, hip.y, ankle.x, ankle.y, w_leg, white, None);
        stroke_line_masked(pixmap, ankle.x, ankle.y, f.x, f.y, w_leg, white, None);
        for t in &toes {
            stroke_line_masked(pixmap, f.x, f.y, t.x, t.y, w_toe, white, None);
        }
        return;
    }

    // Ultra-crisp jet-black / dark-charcoal tiny cute 3-toe stick feet matching the reference sheet!
    let ink = rgba_clamped(
        OUTLINE_INK_RGB[0] / 255.0,
        OUTLINE_INK_RGB[1] / 255.0,
        OUTLINE_INK_RGB[2] / 255.0,
        a,
    );
    stroke_line_masked(pixmap, hip.x, hip.y, ankle.x, ankle.y, 2.05 * s, ink, None);
    stroke_line_masked(pixmap, ankle.x, ankle.y, f.x, f.y, 1.95 * s, ink, None);
    for t in &toes {
        stroke_line_masked(pixmap, f.x, f.y, t.x, t.y, 1.65 * s, ink, None);
    }
}

/// Draws the white die-cut sticker halo behind the triangular beak.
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
    let up_p = proj(pose.beak_base.add(up_w.scale(2.8)));
    let ux = up_p.x - base.x;
    let uy = up_p.y - base.y;
    let ulen = ux.hypot(uy).max(1.0);
    let nx = ux / ulen;
    let ny = uy / ulen;

    let top_base = (base.x + nx * 2.5 * s, base.y + ny * 2.5 * s);
    let bot_base = (base.x - nx * 2.1 * s, base.y - ny * 2.1 * s);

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

/// Draws the cute dark-grey/charcoal downward-pointing triangular "球球啾" beak
/// (and tiny adorable dark-dot mini-beak on `LongTailedTit`).
fn draw_beak(pixmap: &mut Pixmap, pose: &SparrowPose, origin: Vec2, s: f32) {
    let proj = |p: Vec3| project(p, origin, s);
    let base = proj(pose.beak_base);
    let up_tip = proj(pose.beak_upper_tip);
    let lo_tip = proj(pose.beak_lower_tip);

    let ink_col = outline_ink();
    let (beak_top, beak_bot, beak_hi) = match pose.variant {
        SparrowVariant::LongTailedTit => (
            c8(46, 44, 46, 255),
            c8(30, 28, 30, 255),
            c8(96, 94, 98, 255),
        ),
        SparrowVariant::TreeSparrow | SparrowVariant::RedWhiskeredBulbul => (
            c8(98, 92, 90, 255),
            c8(52, 48, 48, 255),
            c8(138, 134, 132, 255),
        ),
        _ => (
            c8(88, 92, 100, 255),
            c8(44, 46, 52, 255),
            c8(130, 136, 146, 255),
        ),
    };
    let mouth_pink = c8(218, 102, 104, 255);

    // Compact scale for LongTailedTit's iconic tiny mini-beak; bolder triangular beak for the other 7!
    let b_scale = if pose.variant == SparrowVariant::LongTailedTit {
        0.65
    } else {
        1.22
    };

    let up_w = head_dir_to_world(pose, Vec3::new(0.0, 1.0, 0.0)).normalized();
    let up_p = proj(pose.beak_base.add(up_w.scale(2.8)));
    let ux = up_p.x - base.x;
    let uy = up_p.y - base.y;
    let ulen = ux.hypot(uy).max(1.0);
    let nx = ux / ulen;
    let ny = uy / ulen;

    let side_w = head_dir_to_world(pose, Vec3::new(0.0, 0.0, 1.0)).normalized();
    let side_p = proj(pose.beak_base.add(side_w.scale(3.3 * b_scale)));
    let sx_v = side_p.x - base.x;
    let sy_v = side_p.y - base.y;

    let top_base = (base.x + nx * 2.8 * b_scale * s, base.y + ny * 2.8 * b_scale * s);
    let bot_base = (base.x - nx * 2.1 * b_scale * s, base.y - ny * 2.1 * b_scale * s);
    let side_l = (base.x - sx_v * 0.92, base.y - sy_v * 0.92);
    let side_r = (base.x + sx_v * 0.92, base.y + sy_v * 0.92);

    // Open mouth coral-pink interior when chirping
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

    // Lower beak mandible
    let mut lpb = PathBuilder::new();
    lpb.move_to(side_l.0, side_l.1);
    lpb.line_to(bot_base.0, bot_base.1);
    lpb.line_to(side_r.0, side_r.1);
    lpb.line_to(lo_tip.x, lo_tip.y);
    lpb.close();
    if let Some(lpath) = lpb.finish() {
        let mut lp = Paint::default();
        lp.set_color(beak_bot);
        lp.anti_alias = true;
        pixmap.fill_path(&lpath, &lp, FillRule::Winding, Transform::identity(), None);

        let mut ip = Paint::default();
        ip.set_color(ink_col);
        ip.anti_alias = true;
        let st = Stroke {
            width: 1.45 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&lpath, &ip, &st, Transform::identity(), None);
    }

    // Upper downward-pointing cute dark triangular beak
    let mut upb = PathBuilder::new();
    upb.move_to(side_l.0, side_l.1);
    upb.quad_to(top_base.0, top_base.1, side_r.0, side_r.1);
    upb.line_to(up_tip.x, up_tip.y);
    upb.close();
    if let Some(upath) = upb.finish() {
        let mut up = Paint::default();
        up.set_color(beak_top);
        up.anti_alias = true;
        pixmap.fill_path(&upath, &up, FillRule::Winding, Transform::identity(), None);

        // Subtle cool slate upper ridge sheen
        stroke_line_masked(
            pixmap,
            lerp(top_base.0, base.x, 0.35),
            lerp(top_base.1, base.y, 0.35),
            lerp(base.x, up_tip.x, 0.62),
            lerp(base.y, up_tip.y, 0.62),
            0.95 * s,
            beak_hi,
            None,
        );

        let mut ip = Paint::default();
        ip.set_color(ink_col);
        ip.anti_alias = true;
        let st = Stroke {
            width: 1.50 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&upath, &ip, &st, Transform::identity(), None);
    }
}

/// Draws the signature "球球啾" cozy almond/horizontal dark eyes with subtle crisp white
/// lower/outer rim (or ultra-minimal dark bean eyes on `LongTailedTit`), strictly front-culled
/// (`facing > 0.18`) so eyes NEVER clip onto back views!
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

    let eye_dark = c8(24, 22, 22, 255);
    let rim_white = c8(252, 251, 249, 252);
    let is_snow_fairy = pose.variant == SparrowVariant::LongTailedTit;
    let has_dark_mask = matches!(
        pose.variant,
        SparrowVariant::TreeSparrow
            | SparrowVariant::BlackThroatedTit
            | SparrowVariant::RedWhiskeredBulbul
            | SparrowVariant::BarnSwallow
            | SparrowVariant::GreatTit
            | SparrowVariant::LongTailedShrike
    );

    // Strictly front-culled cozy "球球啾" eyes closely flanking the beak (`az = ±0.50, el = +0.16`)!
    for side in [-1.0_f32, 1.0] {
        if let Some((ep, facing)) = project_on_head(side * 0.50, 0.16, 0.18) {
            let f = facing.clamp(0.36, 1.0);
            let tilt = -side * 0.08;

            match pose.eye_mode {
                SparrowEyeMode::Open => {
                    if is_snow_fairy {
                        // Ultra-minimal adorable dark horizontal oval/bean eyes on pure snow-white!
                        let rx = 3.55 * s * f;
                        let ry = 2.00 * s;
                        let px = ep.x + pose.eye_look.x * 0.35 * s * f;
                        let py = ep.y + pose.eye_look.y * 0.25 * s;
                        fill_ellipse_rot(pixmap, px, py, rx, ry, tilt, eye_dark, body_mask);
                    } else {
                        // Signature "球球啾" super-chill cozy horizontal almond eye with subtle crisp white lower/outer crescent!
                        let rim_rx = 4.65 * s * f;
                        let rim_ry = 1.70 * s;
                        fill_ellipse_rot(
                            pixmap,
                            ep.x,
                            ep.y + 0.85 * s,
                            rim_rx,
                            rim_ry,
                            tilt,
                            rim_white,
                            body_mask,
                        );
                        let rx = 4.05 * s * f;
                        let ry = 1.65 * s;
                        let px = ep.x + pose.eye_look.x * 0.45 * s * f;
                        let py = ep.y + pose.eye_look.y * 0.25 * s;
                        fill_ellipse_rot(pixmap, px, py, rx, ry, tilt, eye_dark, body_mask);
                    }
                }
                SparrowEyeMode::Focused => {
                    if !is_snow_fairy {
                        fill_ellipse_rot(
                            pixmap,
                            ep.x,
                            ep.y + 0.40 * s,
                            4.10 * s * f,
                            1.85 * s,
                            tilt,
                            rim_white,
                            body_mask,
                        );
                    }
                    fill_ellipse_rot(
                        pixmap,
                        ep.x,
                        ep.y,
                        3.35 * s * f,
                        1.25 * s,
                        tilt,
                        eye_dark,
                        body_mask,
                    );
                }
                SparrowEyeMode::Blink | SparrowEyeMode::Sleep => {
                    let rx = 3.4 * s * f;
                    // On dark-masked birds, draw a clean crisp white contrast rim so closed eyes stay crystal-clear!
                    if has_dark_mask {
                        stroke_quad_masked(
                            pixmap,
                            (ep.x - rx, ep.y - 0.3 * s),
                            (ep.x, ep.y + 2.0 * s),
                            (ep.x + rx, ep.y - 0.3 * s),
                            3.0 * s,
                            rim_white,
                            body_mask,
                        );
                    }
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx, ep.y - 0.3 * s),
                        (ep.x, ep.y + 2.0 * s),
                        (ep.x + rx, ep.y - 0.3 * s),
                        1.65 * s,
                        eye_dark,
                        body_mask,
                    );
                    // Subtle cozy rosy blush on light-faced birds during mochi sleep
                    if pose.eye_mode == SparrowEyeMode::Sleep && facing > 0.28 && !has_dark_mask {
                        fill_ellipse_rot(
                            pixmap,
                            ep.x + side * 0.5 * s,
                            ep.y + 3.1 * s,
                            2.4 * s * f,
                            1.25 * s,
                            0.0,
                            c8(245, 166, 162, 105),
                            body_mask,
                        );
                    }
                }
                SparrowEyeMode::Happy => {
                    let rx = 3.5 * s * f;
                    if has_dark_mask {
                        stroke_quad_masked(
                            pixmap,
                            (ep.x - rx, ep.y + 0.9 * s),
                            (ep.x, ep.y - 2.4 * s),
                            (ep.x + rx, ep.y + 0.9 * s),
                            3.2 * s,
                            rim_white,
                            body_mask,
                        );
                    }
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx, ep.y + 0.9 * s),
                        (ep.x, ep.y - 2.4 * s),
                        (ep.x + rx, ep.y + 0.9 * s),
                        1.90 * s,
                        eye_dark,
                        body_mask,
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
        let ink = rgba_clamped(0.18, 0.16, 0.15, a * 0.78);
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
                stroke_quad_masked(pixmap, p0, p1, p2, 2.6 * s, white, None);
                stroke_quad_masked(pixmap, p0, p1, p2, 1.30 * s, ink, None);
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
        let ink = rgba_clamped(0.16, 0.15, 0.14, a * 0.80);
        let base_r = 37.5 * s;
        for k in 0..2 {
            let start_ang = pose.fx_phase * 9.0 * pose.fx_roll_dir + k as f32 * PI;
            let mid_ang = start_ang + 0.55 * pose.fx_roll_dir;
            let end_ang = start_ang + 1.10 * pose.fx_roll_dir;
            let r = base_r + k as f32 * 3.2 * s;
            let p0 = (center_p.x + start_ang.cos() * r, center_p.y + start_ang.sin() * r);
            let p1 = (
                center_p.x + mid_ang.cos() * (r + 3.0 * s),
                center_p.y + mid_ang.sin() * (r + 3.0 * s),
            );
            let p2 = (center_p.x + end_ang.cos() * r, center_p.y + end_ang.sin() * r);
            stroke_quad_masked(pixmap, p0, p1, p2, 3.0 * s, white, None);
            stroke_quad_masked(pixmap, p0, p1, p2, 1.65 * s, ink, None);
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
            let ink = rgba_clamped(0.16, 0.15, 0.14, env * 0.90);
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
    let ink = rgba_clamped(0.14, 0.13, 0.12, a);
    let note_gold = rgba_clamped(0.90, 0.62, 0.18, a);

    // Bubble trail dots
    fill_circle(pixmap, head_p.x + 8.0 * s, head_p.y - 21.0 * s, 2.0 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 8.0 * s, head_p.y - 21.0 * s, 2.0 * s, 2.0 * s, 0.0, 1.25 * s, ink);
    fill_circle(pixmap, head_p.x + 12.5 * s, head_p.y - 26.5 * s, 2.8 * s, white);
    stroke_ellipse_rot(pixmap, head_p.x + 12.5 * s, head_p.y - 26.5 * s, 2.8 * s, 2.8 * s, 0.0, 1.30 * s, ink);

    // Main speech pill
    fill_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, white, None);
    stroke_ellipse_rot(pixmap, bx, by, brx, bry, -0.04, 1.65 * s, ink);

    if loud {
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
    let tt = proj(pose.tail_tips[0].lerp(pose.tail_tips[2], 0.5));

    stroke_line_masked(pixmap, rp.x, rp.y, cp.x, cp.y, bw, c_yellow, None);
    stroke_line_masked(pixmap, cp.x, cp.y, hp.x, hp.y, bw, c_yellow, None);
    stroke_line_masked(pixmap, hp.x, hp.y, bp.x, bp.y, bw, c_green, None);
    stroke_line_masked(pixmap, rp.x, rp.y, tm.x, tm.y, bw, c_purple, None);
    stroke_line_masked(pixmap, tm.x, tm.y, tt.x, tt.y, bw, c_purple, None);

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

/// Renders the default `TreeSparrow` die-cut sticker cursor indicator dot (kept for compatibility).
pub fn render_sparrow_cursor_dot(size: u32) -> Pixmap {
    render_sparrow_cursor_dot_variant(size, SparrowVariant::TreeSparrow)
}

/// Renders a miniature "球球啾" die-cut sticker cursor indicator dot matching the active `SparrowVariant`.
pub fn render_sparrow_cursor_dot_variant(size: u32, variant: SparrowVariant) -> Pixmap {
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

    let (base_col, cap_col, accent_col) = match variant {
        SparrowVariant::TreeSparrow => (c8(237, 215, 190, 255), c8(139, 86, 56, 255), c8(40, 36, 34, 255)),
        SparrowVariant::LongTailedTit => (c8(250, 251, 253, 255), c8(250, 251, 253, 255), c8(30, 28, 30, 255)),
        SparrowVariant::BlackThroatedTit => (c8(250, 241, 237, 255), c8(200, 90, 50, 255), c8(32, 30, 31, 255)),
        SparrowVariant::AzureTit => (c8(247, 250, 253, 255), c8(247, 250, 253, 255), c8(86, 118, 156, 255)),
        SparrowVariant::RedWhiskeredBulbul => (c8(245, 229, 218, 255), c8(40, 35, 32, 255), c8(217, 56, 50, 255)),
        SparrowVariant::BarnSwallow => (c8(250, 251, 253, 255), c8(38, 59, 94, 255), c8(217, 90, 43, 255)),
        SparrowVariant::GreatTit => (c8(250, 240, 166, 255), c8(34, 37, 42, 255), c8(34, 37, 42, 255)),
        SparrowVariant::LongTailedShrike => (c8(250, 243, 236, 255), c8(166, 176, 186, 255), c8(214, 128, 82, 255)),
    };

    let r_core = 4.2 * s;
    let r_border = r_core + 1.65 * s;
    fill_circle(&mut pm, c, c, r_border, c8(248, 248, 245, 255));
    fill_circle(&mut pm, c, c, r_core, base_col);

    if let Some(core_path) = PathBuilder::from_circle(c, c, r_core) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&core_path, FillRule::Winding, true, Transform::identity());
            fill_ellipse_rot(&mut pm, c, c - 2.3 * s, 4.8 * s, 2.9 * s, 0.0, cap_col, Some(&mask));
            match variant {
                SparrowVariant::GreatTit => {
                    // Iconic vertical black necktie stripe!
                    stroke_line_masked(&mut pm, c, c - 0.5 * s, c, c + 4.4 * s, 1.55 * s, accent_col, Some(&mask));
                }
                SparrowVariant::AzureTit => {
                    // Delicate blue eye stripe across middle
                    stroke_line_masked(&mut pm, c - 4.4 * s, c - 0.5 * s, c + 4.4 * s, c - 0.5 * s, 1.35 * s, accent_col, Some(&mask));
                }
                SparrowVariant::RedWhiskeredBulbul => {
                    // Tiny crimson ear spot!
                    fill_circle(&mut pm, c + 1.5 * s, c + 0.2 * s, 1.05 * s, accent_col);
                }
                SparrowVariant::BarnSwallow => {
                    // Vibrant rust throat patch
                    fill_ellipse_rot(&mut pm, c, c + 0.2 * s, 2.5 * s, 1.4 * s, 0.0, accent_col, Some(&mask));
                }
                SparrowVariant::LongTailedTit => {
                    // Ultra-minimal twin tiny dark eyes
                    fill_circle(&mut pm, c - 1.3 * s, c - 0.4 * s, 0.72 * s, accent_col);
                    fill_circle(&mut pm, c + 1.3 * s, c - 0.4 * s, 0.72 * s, accent_col);
                }
                _ => {
                    fill_ellipse_rot(&mut pm, c, c - 0.3 * s, 4.4 * s, 1.2 * s, 0.0, accent_col, Some(&mask));
                }
            }
        }
        // Bold dark comic ring matching the "球球啾" style
        let mut ink = Paint::default();
        ink.set_color(outline_ink());
        ink.anti_alias = true;
        let st = Stroke {
            width: 1.15 * s,
            ..Stroke::default()
        };
        pm.stroke_path(&core_path, &ink, &st, Transform::identity(), None);
    }

    pm
}

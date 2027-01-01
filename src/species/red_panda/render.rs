use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{lerp, project, Projected, Vec2, Vec3};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
    stroke_line_masked, stroke_quad_masked, EllipsePrim, TaperCapsule,
};
use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};

use super::surface3d::paint_red_panda_surface_3d;
use super::{RedPandaEyeMode, RedPandaRigPose};

// Iconic Red Panda 2.5D Die-Cut Sticker Palette (100% solid opaque!)
#[inline] fn fur_russet() -> Color { Color::from_rgba8(206, 88, 40, 255) } // #CE5828
#[inline] fn fur_deep() -> Color { Color::from_rgba8(152, 52, 24, 255) } // rich tear-stripe & shade
#[inline] fn espresso() -> Color { Color::from_rgba8(35, 27, 26, 255) } // #231B1A cursor dot & ears
#[inline] fn cream_ring() -> Color { Color::from_rgba8(244, 223, 190, 255) } // cursor dot accent
#[inline] fn white_face() -> Color { Color::from_rgba8(252, 248, 242, 255) } // crisp warm-white cheeks, muzzle, eyebrows
#[inline] fn paw_pad() -> Color { Color::from_rgba8(136, 92, 86, 255) } // adorable spread paw pad beans
#[inline] fn sticker_white() -> Color { Color::from_rgba8(248, 248, 246, 255) } // die-cut sticker border
#[inline] fn ink_outline() -> Color { Color::from_rgba8(36, 25, 22, 255) } // crisp dark outer contour
#[inline] fn eye_dark() -> Color { Color::from_rgba8(24, 18, 17, 255) }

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
pub(super) fn tail_radius_at(f: f32, s: f32) -> f32 {
    // Plush thick ringed tail: swells generously through the middle, rounds warmly at the tip!
    let swell = (f * PI).sin().powf(0.65) * 3.2;
    (5.5 + swell - f * 0.45) * s
}

/// Projects the Red Panda's 3D skeleton onto floor XZ capsules for the shared 2.5D soft shadow.
fn draw_red_panda_shadow(pixmap: &mut Pixmap, pose: &RedPandaRigPose, origin: Vec2, s: f32) {
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(34);

    for i in 0..pose.spine.len() - 1 {
        let (ax, az, ha) = project_to_floor(pose.spine[i]);
        let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
        let att_a = 1.0 / (1.0 + ha * 0.013);
        let att_b = 1.0 / (1.0 + hb * 0.013);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: pose.spine_radii[i] * 1.06 * att_a,
            bx,
            by: bz,
            rb: pose.spine_radii[i + 1] * 1.06 * att_b,
        });
    }

    let (hx, hz, hh) = project_to_floor(pose.head);
    let hr = pose.head_rx * 0.78 / (1.0 + hh * 0.015);
    caps.push(TaperCapsule {
        ax: hx,
        ay: hz,
        ra: hr,
        bx: hx,
        by: hz,
        rb: hr,
    });

    for leg in &pose.legs {
        let (sx, sz, sh) = project_to_floor(leg.shoulder);
        let (kx, kz, kh) = project_to_floor(leg.knee);
        let (px, pz, ph) = project_to_floor(leg.paw);
        let (tx, tz, th) = project_to_floor(leg.paw_tip);
        let att = |h: f32| 1.0 / (1.0 + h * 0.022);
        let r = leg.radius * 0.92;
        caps.push(TaperCapsule { ax: sx, ay: sz, ra: r * att(sh), bx: kx, by: kz, rb: r * 0.90 * att(kh) });
        caps.push(TaperCapsule { ax: kx, ay: kz, ra: r * 0.90 * att(kh), bx: px, by: pz, rb: r * 0.92 * att(ph) });
        caps.push(TaperCapsule { ax: px, ay: pz, ra: r * 0.92 * att(ph), bx: tx, by: tz, rb: r * 0.85 * att(th) });
    }

    // Lush thick tail casts a rich visible shadow too!
    for i in (0..pose.tail.len() - 1).step_by(2) {
        let next_i = (i + 2).min(pose.tail.len() - 1);
        let (ax, az, ha) = project_to_floor(pose.tail[i]);
        let (bx, bz, hb) = project_to_floor(pose.tail[next_i]);
        let f0 = i as f32 / 13.0;
        let f1 = next_i as f32 / 13.0;
        let ra = tail_radius_at(f0, 1.0) * 0.85 / (1.0 + ha * 0.018);
        let rb = tail_radius_at(f1, 1.0) * 0.85 / (1.0 + hb * 0.018);
        caps.push(TaperCapsule { ax, ay: az, ra, bx, by: bz, rb });
    }

    // Contact AO spots under grounded feet (and propped tail tip in standing threat)
    let mut contacts: Vec<(Vec3, f32)> = Vec::with_capacity(6);
    if pose.sleep_blend < 0.75 {
        for leg in &pose.legs {
            let h = leg.paw.y.max(0.0);
            if h < 6.8 {
                let c = (1.0 - (h - 3.2).max(0.0) / 3.6).clamp(0.0, 1.0);
                contacts.push((leg.paw, c));
            }
        }
        if pose.threat_blend > 0.3 {
            for &idx in &[6usize, 10, 13] {
                if pose.tail[idx].y < 9.5 {
                    contacts.push((pose.tail[idx], pose.threat_blend * 0.65));
                }
            }
        }
    }

    draw_dynamic_planar_shadow(pixmap, &caps, &contacts, origin, s, pose.shadow_scale);
}

pub fn render_red_panda(pixmap: &mut Pixmap, pose: &RedPandaRigPose, scale: f32, show_bones: bool) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let s = scale * 1.15;
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let proj = |p: Vec3| project(p, origin, s);

    // 1. Dynamic 3D planar soft floor shadow
    draw_red_panda_shadow(pixmap, pose, origin, s);

    let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
    let head_p = proj(pose.head);
    let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
    let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
    let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();

    // --- Build Unified 2D SDF for Die-Cut Sticker Silhouette ---
    let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(4);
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

    let head_ell = EllipsePrim {
        cx: head_p.x,
        cy: head_p.y,
        rx: pose.head_rx * s,
        ry: pose.head_ry * s,
    };

    // Subtle fluffy lower-cheek silhouette puffs on head
    let cheek_l_w = pose.head.add(
        Vec3::new(3.2, -4.2, -10.8)
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw),
    );
    let cheek_r_w = pose.head.add(
        Vec3::new(3.2, -4.2, 10.8)
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw),
    );
    let cheek_lp = proj(cheek_l_w);
    let cheek_rp = proj(cheek_r_w);
    let cheek_caps = [
        TaperCapsule {
            ax: cheek_lp.x,
            ay: cheek_lp.y,
            ra: 7.4 * s,
            bx: cheek_lp.x,
            by: cheek_lp.y,
            rb: 7.4 * s,
        },
        TaperCapsule {
            ax: cheek_rp.x,
            ay: cheek_rp.y,
            ra: 7.4 * s,
            bx: cheek_rp.x,
            by: cheek_rp.y,
            rb: 7.4 * s,
        },
    ];

    let mut ear_caps: Vec<TaperCapsule> = Vec::with_capacity(4);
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
    let mut leg_proj: Vec<(Projected, Projected, Option<Projected>, Projected, Projected, f32)> =
        Vec::with_capacity(4);
    for leg in &pose.legs {
        let sh = proj(leg.shoulder);
        let kn = proj(leg.knee);
        let hk = leg.hock.map(&proj);
        let pw = proj(leg.paw);
        let pt = proj(leg.paw_tip);
        let r = leg.radius * s;
        let tip_r = r * (0.94 + leg.pad_spread * 0.24);
        leg_proj.push((sh, kn, hk, pw, pt, r));
        if let Some(hk) = hk {
            leg_caps.push(TaperCapsule { ax: sh.x, ay: sh.y, ra: r * 1.18, bx: kn.x, by: kn.y, rb: r * 1.02 });
            leg_caps.push(TaperCapsule { ax: kn.x, ay: kn.y, ra: r * 0.96, bx: hk.x, by: hk.y, rb: r * 0.88 });
            leg_caps.push(TaperCapsule { ax: hk.x, ay: hk.y, ra: r * 0.88, bx: pw.x, by: pw.y, rb: r * 0.94 });
            leg_caps.push(TaperCapsule { ax: pw.x, ay: pw.y, ra: r * 0.96, bx: pt.x, by: pt.y, rb: tip_r });
        } else {
            leg_caps.push(TaperCapsule { ax: sh.x, ay: sh.y, ra: r * 1.08, bx: kn.x, by: kn.y, rb: r * 0.96 });
            leg_caps.push(TaperCapsule { ax: kn.x, ay: kn.y, ra: r * 0.96, bx: pw.x, by: pw.y, rb: r * 0.94 });
            leg_caps.push(TaperCapsule { ax: pw.x, ay: pw.y, ra: r * 0.96, bx: pt.x, by: pt.y, rb: tip_r });
        }
    }

    let mut tail_caps: Vec<TaperCapsule> = Vec::with_capacity(13);
    for i in 0..tail_p.len() - 1 {
        let f0 = i as f32 / 13.0;
        let f1 = (i + 1) as f32 / 13.0;
        tail_caps.push(TaperCapsule {
            ax: tail_p[i].x,
            ay: tail_p[i].y,
            ra: tail_radius_at(f0, s),
            bx: tail_p[i + 1].x,
            by: tail_p[i + 1].y,
            rb: tail_radius_at(f1, s),
        });
    }

    let mut min_x = head_ell.cx - head_ell.rx;
    let mut max_x = head_ell.cx + head_ell.rx;
    let mut min_y = head_ell.cy - head_ell.ry;
    let mut max_y = head_ell.cy + head_ell.ry;
    for cap in torso_caps
        .iter()
        .chain(cheek_caps.iter())
        .chain(ear_caps.iter())
        .chain(leg_caps.iter())
        .chain(tail_caps.iter())
    {
        min_x = min_x.min(cap.ax - cap.ra).min(cap.bx - cap.rb);
        max_x = max_x.max(cap.ax + cap.ra).max(cap.bx + cap.rb);
        min_y = min_y.min(cap.ay - cap.ra).min(cap.by - cap.rb);
        max_y = max_y.max(cap.ay + cap.ra).max(cap.by + cap.rb);
    }

    let border = 2.55 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    let step = 2.0_f32;
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_head = 3.2 * s;
    let k_cheek = 3.5 * s;
    let k_ear = 2.2 * s;
    let k_leg = 2.2 * s;
    let k_tail = 3.2 * s;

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
            for c in &cheek_caps {
                d_head = smin(d_head, c.dist(px, py), k_cheek);
            }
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

    // Pass 1: Die-cut white sticker border
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, border) {
        let mut paint = Paint::default();
        paint.set_color(sticker_white());
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);

    // Pass 2: 100% solid russet silhouette + clip mask
    let mut body_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref bp) = body_path {
        let mut paint = Paint::default();
        paint.set_color(fur_russet());
        paint.anti_alias = true;
        pixmap.fill_path(bp, &paint, FillRule::Winding, Transform::identity(), None);

        if let Some(ref mut mask) = body_mask {
            mask.fill_path(bp, FillRule::Winding, true, Transform::identity());
        }
    }

    let mask_ref = body_mask.as_ref();

    // Pass 3: True 3D per-pixel Z-Buffer surface shading across head, white-rimmed ears,
    // russet torso & 3D espresso belly, 4 espresso legs, and 14-segment plush ringed tail!
    let (head_mask, front_paws_mask) = if let Some(ref bm) = body_mask {
        paint_red_panda_surface_3d(
            pixmap,
            pose,
            cheek_l_w,
            cheek_r_w,
            origin,
            s,
            bm,
            bx0,
            by0,
            bx1,
            by1,
        )
    } else {
        (None, None)
    };

    // Pass 3b: Facial markings, tear stripes, eyes & nose clipped strictly by the Z-Buffer `head_mask`
    // (automatically occluded when the curled ringed tail or raised front paws pass in front!)
    draw_red_panda_face_details(pixmap, pose, origin, s, head_mask.as_ref().or(mask_ref));

    // Pass 3c: Cute spread paw pads & toe beans when front paws are raised in Standing Threat,
    // clipped strictly by the Z-Buffer `front_paws_mask`!
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());
    let head_fwd = Vec3::new(1.0, 0.0, 0.0)
        .rotate_z(pose.head_pitch)
        .rotate_x(pose.head_roll)
        .rotate_y(pose.head_yaw);
    if head_fwd.dot(view_dir) > -0.15 {
        let paw_mask_ref = front_paws_mask.as_ref().or(mask_ref);
        for i in 0..2 {
            let leg = &pose.legs[i];
            if leg.pad_spread > 0.35 {
                let (_, _, _, pw, pt, r) = leg_proj[i];
                let pad_cx = lerp(pw.x, pt.x, 0.58);
                let pad_cy = lerp(pw.y, pt.y, 0.58);
                let ps = leg.pad_spread;
                fill_ellipse_rot(
                    pixmap,
                    pad_cx,
                    pad_cy + 0.5 * s,
                    r * 0.52 * ps,
                    r * 0.44 * ps,
                    0.0,
                    paw_pad(),
                    paw_mask_ref,
                );
                for k in -1..=1 {
                    let ang = -PI * 0.5 + k as f32 * 0.58;
                    let bx = pad_cx + ang.cos() * r * 0.72 * ps;
                    let by = pad_cy + ang.sin() * r * 0.68 * ps;
                    fill_ellipse_rot(
                        pixmap,
                        bx,
                        by,
                        r * 0.22 * ps,
                        r * 0.25 * ps,
                        k as f32 * 0.3,
                        paw_pad(),
                        paw_mask_ref,
                    );
                }
            }
        }
    }

    // Pass 4: Crisp solid dark outer ink contour AFTER all clipped markings
    if let Some(ref bp) = body_path {
        let mut ink = Paint::default();
        ink.set_color(ink_outline());
        ink.anti_alias = true;
        let ink_st = Stroke {
            width: 1.55 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(bp, &ink, &ink_st, Transform::identity(), None);
    }

    // Pass 5: Comic FX (Standing Threat sparks & `!`, Swipe impact, Sleep Zzz, Chirp, Loading)
    draw_fx(pixmap, pose, &spine_p, head_p, &leg_proj, origin, s);

    // Pass 6: Optional skeleton bones debug overlay
    if show_bones {
        draw_bones_overlay(pixmap, pose, &spine_p, head_p, &ear_l_p, &ear_r_p, &tail_p, origin, s);
    }
}

fn draw_red_panda_face_details(
    pixmap: &mut Pixmap,
    pose: &RedPandaRigPose,
    origin: Vec2,
    s: f32,
    mask: Option<&Mask>,
) {
    let view_dir = Vec3::new(0.0, 22.0_f32.to_radians().sin(), 22.0_f32.to_radians().cos());

    // Helper: projects a 3D spherical coordinate (az, el) onto the head surface.
    // Returns None when facing away from viewer -> guarantees facial features NEVER appear on rear views!
    let project_on_head = |az: f32, el: f32, min_facing: f32| -> Option<(Projected, f32)> {
        let local = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let world_dir = local
            .rotate_z(pose.head_pitch)
            .rotate_x(pose.head_roll)
            .rotate_y(pose.head_yaw);
        let facing = world_dir.dot(view_dir);
        if facing < min_facing {
            return None;
        }
        let world_pos = pose.head.add(Vec3::new(
            world_dir.x * pose.head_rx * 0.90,
            world_dir.y * pose.head_ry * 0.90,
            world_dir.z * pose.head_rx * 0.90,
        ));
        Some((project(world_pos, origin, s), facing))
    };

    // 2. Iconic White Rounded Cheek Patches (plush warm-white puffs on lower cheeks!)
    for side in [-1.0_f32, 1.0] {
        if let Some((cp, f)) = project_on_head(side * 0.78, -0.22, 0.04) {
            let fx = f.clamp(0.42, 1.0);
            fill_ellipse_rot(
                pixmap,
                cp.x,
                cp.y + 0.8 * s,
                7.6 * s * fx,
                6.2 * s,
                side * 0.22,
                white_face(),
                mask,
            );
        }
    }

    // 3. Iconic Crisp White Muzzle & Chin
    if let Some((mp, f)) = project_on_head(0.0, -0.27, 0.08) {
        let fx = f.clamp(0.45, 1.0);
        fill_ellipse_rot(
            pixmap,
            mp.x,
            mp.y + 0.6 * s,
            7.4 * s * fx,
            5.6 * s,
            0.0,
            white_face(),
            mask,
        );
    }

    // 4. Signature Reddish-Brown Tear Stripes (curling from under each eye down beside the white muzzle!)
    for side in [-1.0_f32, 1.0] {
        if let (Some((t0, f0)), Some((t1, _)), Some((t2, _))) = (
            project_on_head(side * 0.44, 0.00, 0.14),
            project_on_head(side * 0.42, -0.22, 0.10),
            project_on_head(side * 0.34, -0.44, 0.05),
        ) {
            let w = (2.65 * s * f0.clamp(0.55, 1.0)).max(1.5 * s);
            stroke_quad_masked(pixmap, (t0.x, t0.y), (t1.x, t1.y), (t2.x, t2.y), w, fur_deep(), mask);
        }
    }

    // 5. Iconic Cute White Eyebrow Dots above each eye!
    let brow_tilt = if pose.eye_mode == RedPandaEyeMode::FierceCute {
        0.34
    } else {
        -0.12
    };
    for side in [-1.0_f32, 1.0] {
        if let Some((bp, f)) = project_on_head(side * 0.44, 0.34, 0.16) {
            let fx = f.clamp(0.45, 1.0);
            fill_ellipse_rot(
                pixmap,
                bp.x,
                bp.y,
                3.35 * s * fx,
                2.25 * s,
                -side * brow_tilt,
                white_face(),
                mask,
            );
        }
    }

    // 6. Expressive NyanTouch Sticker Eyes (strictly hidden on rear/extreme-edge views & masked inside head!)
    let eye_el = if pose.mouth_open > 0.25 { 0.09 } else { 0.06 };
    for side in [-1.0_f32, 1.0] {
        if let Some((ep, facing)) = project_on_head(side * 0.48, eye_el, 0.20) {
            let foreshorten = facing.clamp(0.42, 1.0);
            let rx = 3.55 * s * foreshorten;
            let ry = 3.85 * s;
            let tilt = pose.head_roll * 0.35;

            match pose.eye_mode {
                RedPandaEyeMode::Open => {
                    fill_ellipse_rot(pixmap, ep.x, ep.y, rx, ry, tilt, eye_dark(), mask);
                    // Crisp bright catchlight + tiny lower sparkle
                    let gx = ep.x - rx * 0.26 + pose.eye_look.x * 0.45 * s * foreshorten;
                    let gy = ep.y - ry * 0.28 + pose.eye_look.y * 0.32 * s;
                    fill_ellipse_rot(
                        pixmap,
                        gx,
                        gy,
                        (1.22 * s * foreshorten.sqrt()).max(0.75 * s),
                        1.22 * s,
                        0.0,
                        Color::WHITE,
                        mask,
                    );
                    fill_ellipse_rot(
                        pixmap,
                        ep.x + rx * 0.26,
                        ep.y + ry * 0.30,
                        0.58 * s * foreshorten,
                        0.58 * s,
                        0.0,
                        Color::from_rgba8(255, 248, 240, 210),
                        mask,
                    );
                }
                RedPandaEyeMode::FierceCute => {
                    // Wide determined cute threat eyes with sparkling highlights!
                    let frx = rx * 1.12;
                    let fry = ry * 1.10;
                    fill_ellipse_rot(pixmap, ep.x, ep.y, frx, fry, tilt, eye_dark(), mask);
                    // Dual bright anime-sticker sparkles
                    fill_ellipse_rot(
                        pixmap,
                        ep.x - frx * 0.26,
                        ep.y - fry * 0.26,
                        (1.38 * s * foreshorten.sqrt()).max(0.85 * s),
                        1.38 * s,
                        0.0,
                        Color::WHITE,
                        mask,
                    );
                    fill_ellipse_rot(
                        pixmap,
                        ep.x + frx * 0.28,
                        ep.y + fry * 0.24,
                        0.72 * s * foreshorten,
                        0.72 * s,
                        0.0,
                        Color::WHITE,
                        mask,
                    );
                }
                RedPandaEyeMode::Blink | RedPandaEyeMode::Sleep => {
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 0.95, ep.y - 0.3 * s),
                        (ep.x, ep.y + 2.0 * s),
                        (ep.x + rx * 0.95, ep.y - 0.3 * s),
                        1.85 * s,
                        eye_dark(),
                        mask,
                    );
                }
                RedPandaEyeMode::Happy => {
                    stroke_quad_masked(
                        pixmap,
                        (ep.x - rx * 1.05, ep.y + 1.2 * s),
                        (ep.x, ep.y - 3.3 * s),
                        (ep.x + rx * 1.05, ep.y + 1.2 * s),
                        2.15 * s,
                        eye_dark(),
                        mask,
                    );
                }
            }
        }
    }

    // 7. Cute Dark Espresso Nose & Little Mouth
    if let Some((np, f)) = project_on_head(0.0, -0.18, 0.16) {
        let fx = f.clamp(0.45, 1.0);
        // Rounded dark nose
        fill_ellipse_rot(pixmap, np.x, np.y, 2.55 * s * fx, 1.85 * s, 0.0, eye_dark(), mask);
        fill_ellipse_rot(
            pixmap,
            np.x - 0.65 * s * fx,
            np.y - 0.45 * s,
            0.75 * s * fx,
            0.48 * s,
            0.0,
            Color::from_rgba8(255, 255, 255, 185),
            mask,
        );

        if pose.mouth_open > 0.14 {
            // Cute open "rawr!" / chirp D-mouth with soft pink tongue
            let mrx = (2.6 + pose.mouth_open * 1.9) * s * fx;
            let top_y = np.y + 2.0 * s;
            let bot_y = np.y + (3.6 + pose.mouth_open * 3.0) * s;
            let mut mpb = PathBuilder::new();
            mpb.move_to(np.x - mrx, top_y);
            mpb.quad_to(np.x, top_y - 0.5 * s, np.x + mrx, top_y);
            mpb.cubic_to(
                np.x + mrx * 0.95,
                bot_y + 0.5 * s,
                np.x - mrx * 0.95,
                bot_y + 0.5 * s,
                np.x - mrx,
                top_y,
            );
            mpb.close();
            if let Some(mpath) = mpb.finish() {
                let mut mp = Paint::default();
                mp.set_color(Color::from_rgba8(148, 42, 56, 255));
                mp.anti_alias = true;
                pixmap.fill_path(&mpath, &mp, FillRule::Winding, Transform::identity(), mask);
                fill_ellipse_rot(
                    pixmap,
                    np.x,
                    bot_y - 0.7 * s,
                    mrx * 0.58,
                    (bot_y - top_y) * 0.34,
                    0.0,
                    Color::from_rgba8(238, 138, 146, 255),
                    mask,
                );
            }
        } else if f > 0.45 {
            // Adorable `:3` smile
            stroke_quad_masked(
                pixmap,
                (np.x - 2.9 * s * fx, np.y + 2.5 * s),
                (np.x - 1.2 * s * fx, np.y + 3.5 * s),
                (np.x, np.y + 2.2 * s),
                1.05 * s,
                eye_dark(),
                mask,
            );
            stroke_quad_masked(
                pixmap,
                (np.x, np.y + 2.2 * s),
                (np.x + 1.2 * s * fx, np.y + 3.5 * s),
                (np.x + 2.9 * s * fx, np.y + 2.5 * s),
                1.05 * s,
                eye_dark(),
                mask,
            );
        }
    }
}

fn draw_fx(
    pixmap: &mut Pixmap,
    pose: &RedPandaRigPose,
    spine_p: &[Projected],
    head_p: Projected,
    leg_proj: &[(Projected, Projected, Option<Projected>, Projected, Projected, f32)],
    origin: Vec2,
    s: f32,
) {
    // 1. Standing Threat Comic Intimidation Sparks & `!` around raised paws!
    if pose.threat_spark > 0.05 {
        let a = pose.threat_spark.clamp(0.0, 1.0);
        let pulse = 1.0 + 0.14 * (pose.fx_phase * 16.0).sin();
        let halo = rgba_clamped(0.98, 0.98, 0.97, a);
        let spark_col = rgba_clamped(0.95, 0.38, 0.16, a);
        let gold_col = rgba_clamped(0.98, 0.76, 0.20, a);

        // Radiating comic impact ticks around BOTH raised front paws (FL = 0, FR = 1)
        for &idx in &[0usize, 1] {
            let pt = leg_proj[idx].4;
            let side_dir = if pt.x < head_p.x { -1.0_f32 } else { 1.0 };
            let base_ang = if side_dir < 0.0 { -PI * 0.78 } else { -PI * 0.22 };
            for k in -1..=1 {
                let ang = base_ang + k as f32 * 0.52;
                let r0 = 8.5 * s * pulse;
                let r1 = (14.2 + (if k == 0 { 2.2 } else { 0.0 })) * s * pulse;
                let x0 = pt.x + ang.cos() * r0;
                let y0 = pt.y + ang.sin() * r0;
                let x1 = pt.x + ang.cos() * r1;
                let y1 = pt.y + ang.sin() * r1;
                stroke_line_masked(pixmap, x0, y0, x1, y1, 3.4 * s, halo, None);
                stroke_line_masked(
                    pixmap,
                    x0,
                    y0,
                    x1,
                    y1,
                    1.9 * s,
                    if k == 0 { spark_col } else { gold_col },
                    None,
                );
            }
        }

        // Cute bold comic `!` above the head!
        let ex_x = head_p.x;
        let ex_y = head_p.y - 25.0 * s - (1.0 - a) * 3.0 * s;
        let bar_top = ex_y - 10.5 * s * pulse;
        let bar_bot = ex_y - 2.6 * s;
        stroke_line_masked(pixmap, ex_x, bar_top, ex_x, bar_bot, 5.2 * s, halo, None);
        stroke_line_masked(pixmap, ex_x, bar_top, ex_x, bar_bot, 2.7 * s, spark_col, None);
        fill_circle(pixmap, ex_x, ex_y + 1.4 * s, 2.55 * s, halo);
        fill_circle(pixmap, ex_x, ex_y + 1.4 * s, 1.45 * s, spark_col);
    }

    // 2. Single-paw swipe impact burst
    if let Some((iw, alpha)) = pose.fx_impact {
        let a = alpha.clamp(0.0, 1.0);
        let ip = project(iw, origin, s);
        let halo = rgba_clamped(0.98, 0.98, 0.97, a);
        let gold = rgba_clamped(0.96, 0.76, 0.22, a);
        let base_ang = (ip.y - spine_p[2].y).atan2(ip.x - spine_p[2].x);
        for k in -1..=1 {
            let ang = base_ang + k as f32 * 0.78;
            let r0 = (6.0 + (1.0 - a) * 5.0) * s;
            let r1 = r0 + 5.5 * s;
            let x0 = ip.x + ang.cos() * r0;
            let y0 = ip.y + ang.sin() * r0;
            let x1 = ip.x + ang.cos() * r1;
            let y1 = ip.y + ang.sin() * r1;
            stroke_line_masked(pixmap, x0, y0, x1, y1, 2.8 * s, halo, None);
            stroke_line_masked(pixmap, x0, y0, x1, y1, 1.7 * s, gold, None);
        }
    }

    // 3. Sleep floating Zzz
    if pose.fx_zzz > 0.05 {
        for i in 0..3 {
            let cycle = (pose.fx_phase * 0.48 + i as f32 * 0.33) % 1.0;
            let a = pose.fx_zzz * (cycle * PI).sin().clamp(0.0, 1.0);
            let zx = head_p.x + (10.0 + cycle * 14.0 + (cycle * 5.0).sin() * 2.5) * s;
            let zy = head_p.y - (14.0 + cycle * 26.0) * s;
            let sz = (3.4 + cycle * 2.8) * s;
            let halo = rgba_clamped(0.98, 0.98, 0.97, a);
            let ink = rgba_clamped(0.20, 0.16, 0.15, a);
            let draw_z = |pm: &mut Pixmap, w: f32, col: Color| {
                stroke_line_masked(pm, zx - sz, zy - sz, zx + sz, zy - sz, w, col, None);
                stroke_line_masked(pm, zx + sz, zy - sz, zx - sz, zy + sz, w, col, None);
                stroke_line_masked(pm, zx - sz, zy + sz, zx + sz, zy + sz, w, col, None);
            };
            draw_z(pixmap, 2.8 * s, halo);
            draw_z(pixmap, 1.35 * s, ink);
        }
    }

    // 4. Volume key chirp sound waves
    if let Some((alpha, loud)) = pose.fx_chirp {
        let a = alpha.clamp(0.0, 1.0);
        if a > 0.05 {
            let halo = rgba_clamped(0.98, 0.98, 0.97, a);
            let col = rgba_clamped(0.84, 0.36, 0.18, a);
            let count = if loud { 2 } else { 1 };
            for k in 0..count {
                let r = (18.0 + k as f32 * 6.5) * s;
                let cx = head_p.x + 12.0 * s;
                let cy = head_p.y - 12.0 * s;
                let p0 = (cx + r * 0.45, cy - r * 0.65);
                let p1 = (cx + r * 0.95, cy - r * 0.15);
                let p2 = (cx + r * 0.65, cy + r * 0.35);
                stroke_quad_masked(pixmap, p0, p1, p2, 3.0 * s, halo, None);
                stroke_quad_masked(pixmap, p0, p1, p2, 1.6 * s, col, None);
            }
        }
    }

    // 5. Loading orbit dots
    if pose.fx_loading > 0.05 {
        let a = pose.fx_loading.clamp(0.0, 1.0);
        let cx = head_p.x;
        let cy = head_p.y - 24.0 * s;
        for i in 0..3 {
            let ang = pose.fx_phase * 4.2 + i as f32 * (2.0 * PI / 3.0);
            let dx = cx + ang.cos() * 11.0 * s;
            let dy = cy + ang.sin() * 4.5 * s;
            fill_circle(pixmap, dx, dy, 2.6 * s, rgba_clamped(0.98, 0.98, 0.97, a));
            fill_circle(pixmap, dx, dy, 1.65 * s, rgba_clamped(0.81, 0.35, 0.16, a));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bones_overlay(
    pixmap: &mut Pixmap,
    pose: &RedPandaRigPose,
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
        stroke_line_masked(pixmap, ear[1].x, ear[1].y, ear[2].x, ear[2].y, bw, c_green, None);
        dot(pixmap, ear[1], c_green);
        dot(pixmap, ear[2], c_green);
    }
    dot(pixmap, head_p, c_green);
}

/// Renders the russet-and-white Red Panda die-cut sticker cursor dot.
pub fn render_red_panda_cursor_dot(size: u32) -> Pixmap {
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

    let r_core = 4.2 * s;
    let r_border = r_core + 1.65 * s;
    fill_circle(&mut pm, c, c, r_border, sticker_white());
    fill_circle(&mut pm, c, c, r_core, fur_russet());

    // Cute russet-white cheek & cream ring accent inside core
    if let Some(core_path) = PathBuilder::from_circle(c, c, r_core) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&core_path, FillRule::Winding, true, Transform::identity());
            fill_ellipse_rot(&mut pm, c, c + 2.3 * s, 3.7 * s, 2.2 * s, 0.0, white_face(), Some(&mask));
            fill_ellipse_rot(&mut pm, c - 1.5 * s, c - 1.5 * s, 1.2 * s, 0.85 * s, -0.3, cream_ring(), Some(&mask));
            fill_ellipse_rot(&mut pm, c + 1.5 * s, c - 1.5 * s, 1.2 * s, 0.85 * s, 0.3, cream_ring(), Some(&mask));
            fill_ellipse_rot(&mut pm, c, c + 1.1 * s, 1.0 * s, 0.72 * s, 0.0, espresso(), Some(&mask));
        }
    }

    // Crisp dark ink ring so dot pops on both pure white AND dark desktops
    stroke_ellipse_rot(&mut pm, c, c, r_core, r_core, 0.0, 0.85 * s, ink_outline());
    pm
}

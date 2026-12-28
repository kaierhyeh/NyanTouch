mod coats;
mod face_fx;
pub(crate) mod sdf;
pub(crate) mod shadow;
#[cfg(test)]
mod tests;

use std::f32::consts::PI;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::appearance::{AppearanceConfig, ColorSlot};
use crate::species::cat::{CatRigPose, Coat};

use self::coats::{draw_body_markings, draw_head_markings};
use self::face_fx::{
    draw_bones_overlay, draw_cardboard_crumbs, draw_cardboard_scratches, draw_face, draw_fx,
    draw_leap_takeoff_fx, draw_skid_marks, draw_subtle_rims, draw_yarn_ball,
};
use self::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_quad_masked, EllipsePrim,
    TaperCapsule,
};
use self::shadow::{draw_dynamic_planar_shadow, project_to_floor};

pub(super) struct Palette {
    pub fur: Color,
    pub rim: Color,
    pub stripe: Option<Color>,
    pub patch: Option<Color>,
    pub eye_ring_l: Color,
    pub eye_ring_r: Color,
    pub eye_fill: Color,
    pub eye_pupil: Color,
    pub sticker: Color,
    pub is_ring_eye: bool,
    pub custom_eye_l: Option<Color>,
    pub custom_eye_r: Option<Color>,
}

/// Returns the default base RGB of each editable color slot for a given coat (used by the UI HSV editor).
pub fn default_slot_rgb(coat: Coat, slot: ColorSlot) -> [u8; 3] {
    if matches!(slot, ColorSlot::EyeL | ColorSlot::EyeR) {
        // All cats share the Black Cat's iconic warm golden-yellow default eye color!
        return [242, 192, 54];
    }
    match (coat, slot) {
        (Coat::Black, ColorSlot::Fur) => [10, 10, 12],
        (Coat::Black, ColorSlot::Stripe) => [48, 48, 56],
        (Coat::Black, ColorSlot::Bib) => [236, 238, 242],

        (Coat::Orange, ColorSlot::Fur) => [238, 142, 53],
        (Coat::Orange, ColorSlot::Stripe) => [188, 90, 24],
        (Coat::Orange, ColorSlot::Bib) => [252, 236, 212],

        (Coat::White, ColorSlot::Fur) => [248, 248, 250],
        (Coat::White, ColorSlot::Stripe) => [188, 192, 204],
        (Coat::White, ColorSlot::Bib) => [255, 255, 255],

        (Coat::Calico, ColorSlot::Fur) => [248, 244, 236],
        (Coat::Calico, ColorSlot::Stripe) => [234, 134, 48],
        (Coat::Calico, ColorSlot::Bib) => [32, 30, 34],

        (Coat::MaineCoon, ColorSlot::Fur) => [84, 98, 118],
        (Coat::MaineCoon, ColorSlot::Stripe) => [36, 44, 58],
        (Coat::MaineCoon, ColorSlot::Bib) => [184, 194, 210],

        (Coat::MaineCoonRed, ColorSlot::Fur) => [214, 112, 48],
        (Coat::MaineCoonRed, ColorSlot::Stripe) => [112, 48, 22],
        (Coat::MaineCoonRed, ColorSlot::Bib) => [252, 226, 184],

        (_, ColorSlot::EyeL | ColorSlot::EyeR) => [242, 192, 54],
    }
}

pub(super) fn palette_for(coat: Coat, app: &AppearanceConfig) -> Palette {
    // Unified Black-Cat golden-ring eyes across all 6 default cat coats!
    let eye_ring = Color::from_rgba8(242, 192, 54, 255);
    let eye_fill = Color::from_rgba8(14, 14, 18, 255);
    let eye_pupil = Color::from_rgba8(14, 14, 18, 255);

    let mut pal = match coat {
        Coat::Black => Palette {
            fur: Color::from_rgba8(10, 10, 12, 255),
            rim: Color::from_rgba8(64, 64, 70, 255),
            stripe: None,
            patch: None,
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::Orange => Palette {
            fur: Color::from_rgba8(238, 142, 53, 255),
            rim: Color::from_rgba8(186, 92, 26, 255),
            stripe: Some(Color::from_rgba8(188, 90, 24, 255)),
            patch: None,
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::White => Palette {
            fur: Color::from_rgba8(248, 248, 250, 255),
            rim: Color::from_rgba8(188, 192, 204, 255),
            stripe: None,
            patch: None,
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(44, 46, 54, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::Calico => Palette {
            fur: Color::from_rgba8(248, 244, 236, 255),
            rim: Color::from_rgba8(178, 164, 150, 255),
            stripe: Some(Color::from_rgba8(234, 134, 48, 255)),
            patch: Some(Color::from_rgba8(32, 30, 34, 255)),
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(44, 44, 50, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::MaineCoon => Palette {
            fur: Color::from_rgba8(84, 98, 118, 255),
            rim: Color::from_rgba8(56, 68, 86, 255),
            stripe: Some(Color::from_rgba8(36, 44, 58, 255)),
            patch: Some(Color::from_rgba8(184, 194, 210, 255)),
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(248, 248, 246, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::MaineCoonRed => Palette {
            fur: Color::from_rgba8(214, 112, 48, 255),
            rim: Color::from_rgba8(156, 74, 30, 255),
            stripe: Some(Color::from_rgba8(112, 48, 22, 255)),
            patch: Some(Color::from_rgba8(252, 226, 184, 255)),
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(248, 248, 246, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
    };

    if let Some([r, g, b]) = app.colors.fur {
        pal.fur = Color::from_rgba8(r, g, b, 255);
        let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        if luma > 210.0 {
            pal.rim = Color::from_rgba8(
                (r as f32 * 0.72) as u8,
                (g as f32 * 0.72) as u8,
                (b as f32 * 0.72) as u8,
                255,
            );
            pal.sticker = Color::from_rgba8(44, 46, 54, 255);
        } else if luma < 45.0 {
            pal.rim = Color::from_rgba8(
                r.saturating_add(52),
                g.saturating_add(52),
                b.saturating_add(56),
                255,
            );
            pal.sticker = Color::from_rgba8(246, 246, 243, 255);
        } else {
            pal.rim = Color::from_rgba8(
                (r as f32 * 0.56) as u8,
                (g as f32 * 0.56) as u8,
                (b as f32 * 0.56) as u8,
                255,
            );
            pal.sticker = Color::from_rgba8(246, 246, 243, 255);
        }
    }

    if let Some([r, g, b]) = app.colors.stripe {
        pal.stripe = Some(Color::from_rgba8(r, g, b, 255));
    }

    if let Some([r, g, b]) = app.colors.bib {
        pal.patch = Some(Color::from_rgba8(r, g, b, 255));
    }

    if let Some([r, g, b]) = app.colors.eye_l {
        let ec = Color::from_rgba8(r, g, b, 255);
        pal.custom_eye_l = Some(ec);
        pal.eye_ring_l = ec;
    }

    if let Some([r, g, b]) = app.colors.eye_r {
        let ec = Color::from_rgba8(r, g, b, 255);
        pal.custom_eye_r = Some(ec);
        pal.eye_ring_r = ec;
    }

    pal
}

/// Projects the cat's 3D skeleton onto floor XZ capsules and delegates to the shared
/// 2.5D multi-layered soft planar shadow engine (`shadow::draw_dynamic_planar_shadow`).
fn draw_cat_dynamic_shadow(pixmap: &mut Pixmap, pose: &CatRigPose, origin: Vec2, s: f32) {
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(28);

    for i in 0..pose.spine.len() - 1 {
        let (ax, az, ha) = project_to_floor(pose.spine[i]);
        let (bx, bz, hb) = project_to_floor(pose.spine[i + 1]);
        let att_a = 1.0 / (1.0 + ha * 0.012);
        let att_b = 1.0 / (1.0 + hb * 0.012);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: pose.spine_radii[i] * 1.05 * att_a,
            bx,
            by: bz,
            rb: pose.spine_radii[i + 1] * 1.05 * att_b,
        });
    }

    let (hx, hz, hh) = project_to_floor(pose.head);
    let head_r = pose.head_rx * 0.78 / (1.0 + hh * 0.014);
    caps.push(TaperCapsule {
        ax: hx,
        ay: hz,
        ra: head_r,
        bx: hx,
        by: hz,
        rb: head_r,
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

    if pose.roll_blend < 0.55 {
        for i in (0..pose.tail.len() - 1).step_by(2) {
            let (ax, az, ha) = project_to_floor(pose.tail[i]);
            let next_i = (i + 2).min(pose.tail.len() - 1);
            let (bx, bz, hb) = project_to_floor(pose.tail[next_i]);
            let f = i as f32 / 11.0;
            let tr = (3.0 - f * 1.4).max(1.2);
            caps.push(TaperCapsule {
                ax,
                ay: az,
                ra: tr / (1.0 + ha * 0.025),
                bx,
                by: bz,
                rb: tr / (1.0 + hb * 0.025),
            });
        }
    }

    let mut contacts: Vec<(Vec3, f32)> = Vec::with_capacity(4);
    if pose.roll_blend < 0.35 && pose.sleep_blend < 0.70 {
        for leg in &pose.legs {
            let h = leg.paw.y.max(0.0);
            if h < 6.5 {
                let contact = (1.0 - (h - 3.0).max(0.0) / 3.5).clamp(0.0, 1.0) * (1.0 - pose.roll_blend);
                contacts.push((leg.paw, contact));
            }
        }
    }

    draw_dynamic_planar_shadow(pixmap, &caps, &contacts, origin, s, pose.shadow_scale);
}

#[allow(dead_code)]
pub fn render_cat(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    scale: f32,
    show_bones: bool,
) {
    render_cat_with_appearance(
        pixmap,
        pose,
        coat,
        &AppearanceConfig::default(),
        scale,
        show_bones,
    );
}

pub fn render_cat_with_appearance(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    appearance: &AppearanceConfig,
    scale: f32,
    show_bones: bool,
) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let s = scale * 1.15;
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let pal = palette_for(coat, appearance);

    let proj = |p: Vec3| project(p, origin, s);

    // 1. Shared 2.5D dynamic soft planar ground shadow projected from the 3D skeleton!
    draw_cat_dynamic_shadow(pixmap, pose, origin, s);

    // 1b. Transient 4-paw brake skid lines + rising dust cloud on hard high-speed reversals
    if !pose.fx_skids.is_empty() {
        draw_skid_marks(pixmap, &pose.fx_skids, origin, s);
    }
    // 1c. Straight corrugated-cardboard claw scratches + settled floor paper crumbs
    if !pose.fx_scratches.is_empty() {
        draw_cardboard_scratches(pixmap, &pose.fx_scratches, origin, s);
    }
    if !pose.fx_crumbs.is_empty() {
        draw_cardboard_crumbs(pixmap, &pose.fx_crumbs, false, origin, s);
    }
    // 1d. Upward takeoff puff & launch speed-lines on vertical LeapPounce
    if pose.fx_leap_puff > 0.04 {
        draw_leap_takeoff_fx(pixmap, pose.fx_leap_puff, origin, s);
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

    // Adaptive SDF marching-squares step keeps grid evaluation <1ms even at giant 1000%+ full-screen scale!
    let step = (2.0 * (scale / 1.45).max(1.0)).clamp(2.0, 14.0);
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_head = 3.4 * s;
    let k_ear = 2.1 * s;
    let k_leg = 2.2 * s;
    let k_tail = 4.0 * s;

    let mut field = vec![1000.0_f32; gw * gh];
    let mut head_field = vec![1000.0_f32; gw * gh];
    let mut body_only_field = vec![1000.0_f32; gw * gh];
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

            let mut d_legs = 1000.0_f32;
            for c in &leg_caps {
                d_legs = d_legs.min(c.dist(px, py));
            }
            let mut d_tail = 1000.0_f32;
            for c in &tail_caps {
                d_tail = d_tail.min(c.dist(px, py));
            }

            let d_body_only = smin(smin(d_torso, d_legs, k_leg), d_tail, k_tail);
            let d = smin(smin(smin(d_torso, d_head, k_head), d_legs, k_leg), d_tail, k_tail);

            field[row + gx] = d;
            head_field[row + gx] = d_head;
            body_only_field[row + gx] = d_body_only;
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

    // Pass 1: Clean die-cut sticker border (unified crisp sticker silhouette across ALL coats)
    if let Some(sticker_path) = marching_squares_path(&field, gw, gh, bx0, by0, step, border) {
        let mut paint = Paint::default();
        paint.set_color(pal.sticker);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);
    let head_path = marching_squares_path(&head_field, gw, gh, bx0, by0, step, 0.0);
    let body_only_path = marching_squares_path(&body_only_field, gw, gh, bx0, by0, step, 0.0);

    // Pass 2: 100% solid fur silhouette + exact outer clip mask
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

    // Build solid head-only & torso-only sub-masks strictly intersected with `body_mask`
    let mut head_mask = Mask::new(pixmap.width(), pixmap.height());
    if let (Some(ref hp), Some(ref mut hm), Some(ref bm)) = (&head_path, &mut head_mask, &body_mask) {
        hm.fill_path(hp, FillRule::Winding, true, Transform::identity());
        for (h_px, &b_px) in hm.data_mut().iter_mut().zip(bm.data().iter()) {
            *h_px = ((*h_px as u16 * b_px as u16) / 255) as u8;
        }
    }
    let mut body_only_mask = Mask::new(pixmap.width(), pixmap.height());
    if let (Some(ref bop), Some(ref mut bom), Some(ref bm)) =
        (&body_only_path, &mut body_only_mask, &body_mask)
    {
        bom.fill_path(bop, FillRule::Winding, true, Transform::identity());
        for (o_px, &b_px) in bom.data_mut().iter_mut().zip(bm.data().iter()) {
            *o_px = ((*o_px as u16 * b_px as u16) / 255) as u8;
        }
    }

    let mask_ref = body_mask.as_ref();
    let head_mask_ref = head_mask.as_ref().or(mask_ref);
    let body_only_mask_ref = body_only_mask.as_ref().or(mask_ref);

    // Pass 3: TRUE 3D PAINTER'S DEPTH LAYERING (100% eliminates translucent "jelly" overlap!)
    // - Front / 3/4 / Side view (`head_in_front`): Body markings -> SOLID OPAQUE HEAD -> Head markings
    // - Rear view (`!head_in_front`): Head markings -> SOLID OPAQUE TORSO/LEGS/TAIL -> Body markings
    let head_in_front = head_p.depth >= spine_p[2].depth - 2.5 || pose.roll_blend > 0.35;
    let mut fur_paint = Paint::default();
    fur_paint.set_color(pal.fur);
    fur_paint.anti_alias = true;

    if head_in_front {
        draw_body_markings(
            pixmap,
            pose,
            coat,
            &pal,
            &spine_p,
            head_p,
            &tail_p,
            &leg_proj,
            origin,
            s,
            mask_ref,
        );
        // Solid opaque head volume completely occludes all torso stripes, calico back patches, and chest bib!
        if let Some(ref hp) = head_path {
            pixmap.fill_path(hp, &fur_paint, FillRule::Winding, Transform::identity(), mask_ref);
        }
        draw_head_markings(
            pixmap,
            pose,
            coat,
            &pal,
            &ear_l_p,
            &ear_r_p,
            origin,
            s,
            head_mask_ref,
        );
    } else {
        draw_head_markings(
            pixmap,
            pose,
            coat,
            &pal,
            &ear_l_p,
            &ear_r_p,
            origin,
            s,
            head_mask_ref,
        );
        // Solid opaque torso/legs/tail occludes back of head in rear-facing views!
        if let Some(ref bop) = body_only_path {
            pixmap.fill_path(bop, &fur_paint, FillRule::Winding, Transform::identity(), mask_ref);
        }
        draw_body_markings(
            pixmap,
            pose,
            coat,
            &pal,
            &spine_p,
            head_p,
            &tail_p,
            &leg_proj,
            origin,
            s,
            body_only_mask_ref,
        );
    }

    // Pass 4: Internal depth rims
    draw_subtle_rims(pixmap, pose, &pal, &spine_p, head_p, &tail_p, &leg_proj, s, mask_ref);

    // Pass 5: Eyes & mouth (supports all 3 customizable EyeStyle variants!)
    draw_face(pixmap, pose, coat, appearance.eye_style, &pal, origin, s, mask_ref);

    // Pass 6: Effects + airborne flying cardboard paper shreds popping out over the front claws!
    draw_fx(pixmap, pose, &spine_p, origin, s, mask_ref);
    if !pose.fx_crumbs.is_empty() {
        draw_cardboard_crumbs(pixmap, &pose.fx_crumbs, true, origin, s);
    }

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
#[allow(dead_code)]
pub fn render_cursor_dot(size: u32, coat: Coat) -> Pixmap {
    render_cursor_dot_with_appearance(size, coat, &AppearanceConfig::default())
}

pub fn render_cursor_dot_with_appearance(
    size: u32,
    coat: Coat,
    appearance: &AppearanceConfig,
) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let c = size as f32 * 0.5;
    let s = size as f32 / 24.0;
    let pal = palette_for(coat, appearance);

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

/// Renders the original **にゃんタッチ (NyanTouch)** Japanese paw-stamp icon:
/// solid deep-black rounded-square tile with crisp smooth pure-white border line & bold white paw pads!
/// High contrast on BOTH Windows Light Mode and Dark Mode taskbars at every size (`16px`–`256px`).
pub fn render_paw_icon(size: u32, with_card_bg: bool) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    pm.fill(Color::TRANSPARENT);
    let sz = size as f32;
    let s = sz / 256.0;

    let bg_black = Color::from_rgba8(18, 20, 24, 255);
    let pure_white = Color::from_rgba8(255, 255, 255, 255);

    // Full-bleed rounded-square stamp tile (fills ~96% for crisp giant taskbar tray icons!)
    let outer_pad = if with_card_bg { 8.0 * s } else { 4.0 * s };
    let outer_w = sz - outer_pad * 2.0;
    let outer_r = if with_card_bg { 54.0 * s } else { 58.0 * s };

    if let Some(tile_path) = rounded_square_path(outer_pad, outer_pad, outer_w, outer_w, outer_r) {
        let mut bp = Paint::default();
        bp.set_color(bg_black);
        bp.anti_alias = true;
        pm.fill_path(&tile_path, &bp, FillRule::Winding, Transform::identity(), None);
    }

    // Crisp smooth pure-white rounded-square stamp frame line (clearly separates black tile on dark taskbars!)
    let frame_inset = if with_card_bg { 20.0 * s } else { 14.0 * s };
    let frame_w = sz - frame_inset * 2.0;
    let frame_r = if with_card_bg { 42.0 * s } else { 46.0 * s };
    let frame_stroke = if with_card_bg { 11.5 * s } else { 15.0 * s };
    if let Some(frame_path) = rounded_square_path(frame_inset, frame_inset, frame_w, frame_w, frame_r)
    {
        let mut wp = Paint::default();
        wp.set_color(pure_white);
        wp.anti_alias = true;
        let st = Stroke {
            width: frame_stroke,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&frame_path, &wp, &st, Transform::identity(), None);
    }

    // Center & scale paw pads inside the stamp frame
    let cx = 128.0 * s;
    let cy = 132.0 * s;
    let k = if with_card_bg { 1.00 * s } else { 1.06 * s };

    // 4 plump pure-white oval toe beans in classic Japanese paw-stamp fan arch
    let beans = [
        (-56.0_f32, -10.0_f32, 18.0_f32, 24.5_f32, -0.34_f32),
        (-21.5, -42.0, 19.0, 26.5, -0.10),
        (21.5, -42.0, 19.0, 26.5, 0.10),
        (56.0, -10.0, 18.0, 24.5, 0.34),
    ];
    for &(bx, by, rx, ry, ang) in &beans {
        fill_ellipse_rot(
            &mut pm,
            cx + bx * k,
            cy + by * k,
            rx * k,
            ry * k,
            ang,
            pure_white,
            None,
        );
    }

    // Plump classic rounded bell / heart-arch pure-white main metacarpal pad (exact smooth Bézier!)
    let x = |lx: f32| cx + lx * k;
    let y = |ly: f32| cy + ly * k;
    let mut pb = PathBuilder::new();
    // Start at top apex of main pad
    pb.move_to(x(0.0), y(-6.0));
    // Smooth right slope down into plump right lower lobe
    pb.cubic_to(x(22.0), y(-6.0), x(52.0), y(24.0), x(54.0), y(44.0));
    pb.cubic_to(x(55.5), y(60.0), x(42.0), y(68.0), x(26.0), y(64.5));
    // Gentle upward arch across the bottom edge of the paw pad
    pb.cubic_to(x(11.0), y(61.0), x(-11.0), y(61.0), x(-26.0), y(64.5));
    // Symmetric plump left lower lobe sweeping smoothly back to top apex
    pb.cubic_to(x(-42.0), y(68.0), x(-55.5), y(60.0), x(-54.0), y(44.0));
    pb.cubic_to(x(-52.0), y(24.0), x(-22.0), y(-6.0), x(0.0), y(-6.0));
    pb.close();

    if let Some(pad_path) = pb.finish() {
        let mut wp = Paint::default();
        wp.set_color(pure_white);
        wp.anti_alias = true;
        pm.fill_path(&pad_path, &wp, FillRule::Winding, Transform::identity(), None);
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

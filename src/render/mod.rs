mod coats;
mod face;
mod fx;
mod icon;
pub(crate) mod sdf;
pub(crate) mod shadow;
#[cfg(test)]
mod snapshots;
mod surface3d;
#[cfg(test)]
mod tests;
pub(crate) mod texture;

pub use self::icon::{
    render_cursor_dot_with_appearance, render_paw_icon, rgba_to_bgra,
};
#[cfg(test)]
pub use self::icon::encode_ico;

use std::f32::consts::PI;

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, Pixmap, Stroke, Transform};

use crate::math::{project, Projected, Vec2, Vec3};
use crate::species::appearance::{AppearanceConfig, ColorSlot};
use crate::species::cat::{CatRigPose, Coat};

use self::coats::{draw_head_markings, draw_tail_markings, draw_torso_markings};
use self::face::{draw_face, draw_subtle_rims};
use self::fx::{
    draw_bones_overlay, draw_cardboard_crumbs, draw_cardboard_scratches, draw_fx,
    draw_leap_takeoff_fx, draw_skid_marks, draw_yarn_ball,
};
use self::sdf::{marching_squares_path, smin, EllipsePrim, RoundedBoxPrim, TaperCapsule};
use self::shadow::{draw_dynamic_planar_shadow, project_to_floor};
use self::surface3d::{build_maine_coon_fur_locks, paint_cat_surface_3d, FurLockZone};
use self::texture::apply_surface_textures;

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
        // Maine Coons default to sleek charcoal-black eyes; other cats share the iconic golden-yellow ring!
        return if coat.is_maine_coon() {
            [28, 30, 36]
        } else {
            [242, 192, 54]
        };
    }
    match (coat, slot) {
        (Coat::Black, ColorSlot::Fur) => [10, 10, 12],
        (Coat::Black, ColorSlot::Stripe) => [48, 48, 56],
        (Coat::Black, ColorSlot::Bib) => [236, 238, 242],

        (Coat::Orange, ColorSlot::Fur) => [238, 142, 53],
        (Coat::Orange, ColorSlot::Stripe) => [188, 90, 24],
        (Coat::Orange, ColorSlot::Bib) => [252, 236, 212],

        (Coat::Bengal, ColorSlot::Fur) => [234, 178, 102],
        (Coat::Bengal, ColorSlot::Stripe) => [58, 34, 18],
        (Coat::Bengal, ColorSlot::Bib) => [248, 232, 198],

        (Coat::Calico, ColorSlot::Fur) => [250, 248, 244],
        (Coat::Calico, ColorSlot::Stripe) => [238, 152, 64],
        (Coat::Calico, ColorSlot::Bib) => [44, 44, 50],

        (Coat::MaineCoon, ColorSlot::Fur) => [214, 218, 223],
        (Coat::MaineCoon, ColorSlot::Stripe) => [52, 56, 63],
        (Coat::MaineCoon, ColorSlot::Bib) => [246, 247, 249],

        (Coat::MaineCoonRed, ColorSlot::Fur) => [214, 134, 74],
        (Coat::MaineCoonRed, ColorSlot::Stripe) => [74, 46, 34],
        (Coat::MaineCoonRed, ColorSlot::Bib) => [252, 240, 220],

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
        Coat::Bengal => Palette {
            fur: Color::from_rgba8(234, 178, 102, 255),
            rim: Color::from_rgba8(146, 94, 34, 255),
            stripe: Some(Color::from_rgba8(58, 34, 18, 255)),
            patch: Some(Color::from_rgba8(248, 232, 198, 255)),
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(246, 246, 243, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::Calico => Palette {
            fur: Color::from_rgba8(250, 248, 244, 255),
            rim: Color::from_rgba8(178, 166, 152, 255),
            stripe: Some(Color::from_rgba8(238, 152, 64, 255)),
            patch: Some(Color::from_rgba8(44, 44, 50, 255)),
            eye_ring_l: eye_ring,
            eye_ring_r: eye_ring,
            eye_fill,
            eye_pupil,
            sticker: Color::from_rgba8(44, 44, 50, 255),
            is_ring_eye: true,
            custom_eye_l: None,
            custom_eye_r: None,
        },
        Coat::MaineCoon => {
            let mc_eye = Color::from_rgba8(28, 30, 36, 255);
            Palette {
                fur: Color::from_rgba8(214, 218, 223, 255),
                rim: Color::from_rgba8(64, 70, 80, 255),
                stripe: Some(Color::from_rgba8(52, 56, 63, 255)),
                patch: Some(Color::from_rgba8(246, 247, 249, 255)),
                eye_ring_l: mc_eye,
                eye_ring_r: mc_eye,
                eye_fill,
                eye_pupil,
                sticker: Color::from_rgba8(250, 250, 248, 255),
                is_ring_eye: true,
                custom_eye_l: None,
                custom_eye_r: None,
            }
        }
        Coat::MaineCoonRed => {
            let mc_eye = Color::from_rgba8(28, 30, 36, 255);
            Palette {
                fur: Color::from_rgba8(214, 134, 74, 255),
                rim: Color::from_rgba8(108, 64, 42, 255),
                stripe: Some(Color::from_rgba8(74, 46, 34, 255)),
                patch: Some(Color::from_rgba8(252, 240, 220, 255)),
                eye_ring_l: mc_eye,
                eye_ring_r: mc_eye,
                eye_fill,
                eye_pupil,
                sticker: Color::from_rgba8(250, 250, 248, 255),
                is_ring_eye: true,
                custom_eye_l: None,
                custom_eye_r: None,
            }
        }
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
                0 => 1.03,
                1 => 1.02,
                2 => 1.04,
                3 => 1.12,
                _ => 1.12,
            }
        } else {
            1.0
        };
        let fluff_b = if is_mc {
            match i + 1 {
                1 => 1.02,
                2 => 1.04,
                3 => 1.12,
                _ => 1.12,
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

    // For Maine Coon, keep the rounded cranium graceful so the broad feline muzzle & cheek ruffs frame the face
    // naturally without sticking out like a boxy dog snout in side profile!
    let head_ell = EllipsePrim {
        cx: head_p.x,
        cy: head_p.y,
        rx: pose.head_rx * if is_mc { 1.02 } else { 1.0 } * s,
        ry: pose.head_ry * if is_mc { 0.98 } else { 1.0 } * s,
    };

    // Maine Coon Signature Trait 1: Proud Broad Feline Muzzle Cushion (plush from front, sleek feline profile from side!)
    let mut mc_muzzle_boxes: Vec<RoundedBoxPrim> = Vec::new();
    // Maine Coon Signature Trait 3: Layered Triangular Lion Chest Ruff (broad cheek-collar flaring down over upper chest
    // while keeping the neat lower legs & cream paws clearly visible like Reference Image #4!)
    let mut mc_mane_ells: Vec<EllipsePrim> = Vec::new();
    if is_mc {
        let rot_h = |v: Vec3| v.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);
        let h_tilt = pose.head_roll * 0.35;
        // Softly rounded plush whisker pads tucked gracefully into the lower face (no protruding square dog snout!)
        for side in [-1.0_f32, 1.0] {
            let pad_w = pose.head.add(rot_h(Vec3::new(
                pose.head_rx * 0.56,
                -pose.head_ry * 0.42,
                side * pose.head_rx * 0.44,
            )));
            let pp = proj(pad_w);
            mc_muzzle_boxes.push(RoundedBoxPrim::new(
                pp.x,
                pp.y,
                4.8 * s,
                3.8 * s,
                2.2 * s,
                h_tilt,
            ));
        }
        // Soft broad feline chin cushion directly beneath the whisker pads
        let chin_w = pose.head.add(rot_h(Vec3::new(
            pose.head_rx * 0.52,
            -pose.head_ry * 0.64,
            0.0,
        )));
        let cp = proj(chin_w);
        mc_muzzle_boxes.push(RoundedBoxPrim::new(cp.x, cp.y, 6.2 * s, 3.1 * s, 1.9 * s, h_tilt));

        // Layered triangular lion ruff: wide cheek-to-shoulder collar tapering cleanly above the front paws!
        let chest_c = pose.spine[3].lerp(pose.spine[4], 0.56);
        let fwd_b = pose.spine[4].sub(pose.spine[2]).normalized();
        let mut right_b = Vec3::new(-fwd_b.z, 0.0, fwd_b.x);
        if right_b.len() > 1e-4 {
            right_b = right_b.normalized();
        } else {
            right_b = Vec3::new(0.0, 0.0, 1.0);
        }
        let mane_ext = (1.0 - pose.roll_blend * 0.85).clamp(0.15, 1.0);
        for &(lat, fwd_o, drop, rx_m, ry_m) in &[
            // Slightly trimmed core ellipses so the directional feathered chest-ruff locks break cleanly outside the contour!
            (-8.4_f32, 3.6_f32, 1.0_f32, 5.4_f32, 6.2_f32),
            (8.4, 3.6, 1.0, 5.4, 6.2),
            (-6.0, 5.8, -3.0, 6.0, 7.0),
            (6.0, 5.8, -3.0, 6.0, 7.0),
            (0.0, 7.0, -5.2, 6.2, 8.0),
        ] {
            let mut mw = chest_c
                .add(fwd_b.scale(fwd_o * mane_ext))
                .add(right_b.scale(lat * mane_ext))
                .add(Vec3::new(0.0, drop * mane_ext, 0.0));
            mw.y = mw.y.max(7.2);
            let mp = proj(mw);
            mc_mane_ells.push(EllipsePrim {
                cx: mp.x,
                cy: mp.y,
                rx: rx_m * s,
                ry: ry_m * s,
            });
        }
    }

    // Maine Coon Signature Trait 2: Tall Broad-Based Ears + ONE Single Sleek Swept Lynx Brush-Tuft per Ear!
    // Matches Reference Image #4's graceful single swept brush tip (eliminates forked Y-antennae!).
    let mut ear_caps: Vec<TaperCapsule> = Vec::with_capacity(12);
    let mut mc_lynx_tips: Vec<TaperCapsule> = Vec::new();
    let rot_h_ear = |v: Vec3| v.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);
    for (ear_side, ear3, ear) in [(-1.0_f32, &pose.ear_l, &ear_l_p), (1.0_f32, &pose.ear_r, &ear_r_p)] {
        for i in 0..ear.len() - 1 {
            let base_mul_a = if is_mc && i <= 1 { 1.30 } else { 1.0 };
            let base_mul_b = if is_mc && i == 0 { 1.22 } else { 1.0 };
            ear_caps.push(TaperCapsule {
                ax: ear[i].x,
                ay: ear[i].y,
                ra: pose.ear_radii[i] * base_mul_a * s,
                bx: ear[i + 1].x,
                by: ear[i + 1].y,
                rb: pose.ear_radii[i + 1] * base_mul_b * s,
            });
        }
        if is_mc {
            let tip3 = ear3[3];
            let axis3 = tip3.sub(ear3[2]).normalized();
            let out_w = rot_h_ear(Vec3::new(-0.14, 0.25, ear_side)).normalized();
            let tip_p = ear[3];
            // Single sleek swept lynx brush-tip tuft matching Reference Image #4!
            let dir1 = axis3.scale(0.84).add(out_w.scale(0.54)).normalized();
            let tuft1_p = proj(tip3.add(dir1.scale(8.8)));
            mc_lynx_tips.push(TaperCapsule {
                ax: tip_p.x,
                ay: tip_p.y,
                ra: 1.95 * s,
                bx: tuft1_p.x,
                by: tuft1_p.y,
                rb: 0.85 * s,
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
        let r = leg.radius * if is_mc { 1.06 } else { 1.0 } * s;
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

    // Maine Coon Signature Trait 4: Exact 1.5x Massive Feather-Duster Plume Tail (vs v0.5.5 5.1/7.03/3.95 -> 7.65/10.54/5.93)!
    let mut tail_caps: Vec<TaperCapsule> = Vec::with_capacity(11);
    let tail_n = (tail_p.len() - 1) as f32;
    let tail_r = |f: f32| -> f32 {
        if is_mc {
            (7.65 + (f * PI).sin() * 3.75 - f * 1.72) * s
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

    // Explicit directional tapered conical fur-lock capsules at Maine Coon's 4 silhouette breakers
    // (outer cheek ruffs, chest mane/bib, hind-leg breeches, plume tail tip) — replaces high-freq outline wobble!
    let mut mc_cheek_locks: Vec<TaperCapsule> = Vec::new();
    let mut mc_mane_locks: Vec<TaperCapsule> = Vec::new();
    let mut mc_breech_locks: Vec<TaperCapsule> = Vec::new();
    let mut mc_tail_locks: Vec<TaperCapsule> = Vec::new();
    if is_mc {
        for fl in build_maine_coon_fur_locks(pose) {
            let pa = proj(fl.a);
            let pb = proj(fl.b);
            let cap = TaperCapsule {
                ax: pa.x,
                ay: pa.y,
                ra: fl.ra * s,
                bx: pb.x,
                by: pb.y,
                rb: fl.rb * s,
            };
            match fl.zone {
                FurLockZone::CheekRuff => mc_cheek_locks.push(cap),
                FurLockZone::ChestMane | FurLockZone::ChestManeCore => mc_mane_locks.push(cap),
                FurLockZone::HindBreeches(_) => mc_breech_locks.push(cap),
                FurLockZone::TailPlume => mc_tail_locks.push(cap),
            }
        }
    }

    let mut min_x = head_ell.cx - head_ell.rx;
    let mut max_x = head_ell.cx + head_ell.rx;
    let mut min_y = head_ell.cy - head_ell.ry;
    let mut max_y = head_ell.cy + head_ell.ry;
    for cap in torso_caps
        .iter()
        .chain(ear_caps.iter())
        .chain(mc_lynx_tips.iter())
        .chain(leg_caps.iter())
        .chain(tail_caps.iter())
        .chain(mc_cheek_locks.iter())
        .chain(mc_mane_locks.iter())
        .chain(mc_breech_locks.iter())
        .chain(mc_tail_locks.iter())
    {
        min_x = min_x.min(cap.ax - cap.ra).min(cap.bx - cap.rb);
        max_x = max_x.max(cap.ax + cap.ra).max(cap.bx + cap.rb);
        min_y = min_y.min(cap.ay - cap.ra).min(cap.by - cap.rb);
        max_y = max_y.max(cap.ay + cap.ra).max(cap.by + cap.rb);
    }
    for mb in &mc_muzzle_boxes {
        min_x = min_x.min(mb.cx - mb.hx - 2.0 * s);
        max_x = max_x.max(mb.cx + mb.hx + 2.0 * s);
        min_y = min_y.min(mb.cy - mb.hy - 2.0 * s);
        max_y = max_y.max(mb.cy + mb.hy + 2.0 * s);
    }
    for me in &mc_mane_ells {
        min_x = min_x.min(me.cx - me.rx);
        max_x = max_x.max(me.cx + me.rx);
        min_y = min_y.min(me.cy - me.ry);
        max_y = max_y.max(me.cy + me.ry);
    }

    let border = 1.425 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    // Adaptive SDF marching-squares step (`0.95 px` for Maine Coon keeps pointed fur tufts razor-crisp;
    // combined with group AABB culling & skipping unused 2D sub-masks, stays well under 60 FPS budget!)
    let use_3d_surface = matches!(
        coat,
        Coat::Bengal | Coat::Calico | Coat::MaineCoon | Coat::MaineCoonRed
    );
    let base_step = if is_mc { 1.35_f32 } else { 2.0_f32 };
    let step = (base_step * (scale / 1.45).max(1.0)).clamp(base_step, 14.0);
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    let k_head = 3.4 * s;
    let k_muzzle = 1.9 * s; // smooth plush feline muzzle cushion blend (no blocky dog-snout shelf!)
    let k_ear = if is_mc { 1.35 * s } else { 2.1 * s };
    let k_tuft = 0.46 * s;         // crisp pointed feathered fur-tuft outline (genuinely fluffy silhouette, zero jitter!)
    let k_tuft_sticker = 2.6 * s;  // smooth die-cut fillet between adjacent locks so white border stays clean!
    let k_leg = 2.2 * s;
    let k_tail = 4.0 * s;

    // Precompute tight 2D group bounding boxes so distant grid cells skip entire primitive loops in 4 floats!
    #[derive(Clone, Copy)]
    struct GroupBox {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        empty: bool,
    }
    impl GroupBox {
        fn from_caps(caps: &[TaperCapsule]) -> Self {
            if caps.is_empty() {
                return Self { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, empty: true };
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
            for c in caps {
                x0 = x0.min(c.ax - c.ra).min(c.bx - c.rb);
                x1 = x1.max(c.ax + c.ra).max(c.bx + c.rb);
                y0 = y0.min(c.ay - c.ra).min(c.by - c.rb);
                y1 = y1.max(c.ay + c.ra).max(c.by + c.rb);
            }
            Self { x0, y0, x1, y1, empty: false }
        }
        fn from_ells(ells: &[EllipsePrim]) -> Self {
            if ells.is_empty() {
                return Self { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, empty: true };
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
            for e in ells {
                x0 = x0.min(e.cx - e.rx);
                x1 = x1.max(e.cx + e.rx);
                y0 = y0.min(e.cy - e.ry);
                y1 = y1.max(e.cy + e.ry);
            }
            Self { x0, y0, x1, y1, empty: false }
        }
        fn from_boxes(boxes: &[RoundedBoxPrim], pad_b: f32) -> Self {
            if boxes.is_empty() {
                return Self { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, empty: true };
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
            for b in boxes {
                let r = b.hx.hypot(b.hy) + pad_b;
                x0 = x0.min(b.cx - r);
                x1 = x1.max(b.cx + r);
                y0 = y0.min(b.cy - r);
                y1 = y1.max(b.cy + r);
            }
            Self { x0, y0, x1, y1, empty: false }
        }
        #[inline]
        fn near(&self, px: f32, py: f32, margin: f32) -> bool {
            !self.empty
                && px >= self.x0 - margin
                && px <= self.x1 + margin
                && py >= self.y0 - margin
                && py <= self.y1 + margin
        }
    }

    let gb_mane_ells = GroupBox::from_ells(&mc_mane_ells);
    let gb_mane_locks = GroupBox::from_caps(&mc_mane_locks);
    let gb_muzzle = GroupBox::from_boxes(&mc_muzzle_boxes, 2.5 * s);
    let gb_ears = GroupBox::from_caps(&ear_caps);
    let gb_lynx = GroupBox::from_caps(&mc_lynx_tips);
    let gb_cheek = GroupBox::from_caps(&mc_cheek_locks);
    let gb_legs = GroupBox::from_caps(&leg_caps);
    let gb_breech = GroupBox::from_caps(&mc_breech_locks);
    let gb_tail = GroupBox::from_caps(&tail_caps);
    let gb_tail_locks = GroupBox::from_caps(&mc_tail_locks);
    // Max iso + smooth blend radius needed to guarantee exact `field = 0` & `sticker_field = border` contours!
    let eval_margin = border + k_tail + 4.0 * s;

    let mut field = vec![1000.0_f32; gw * gh];
    let mut sticker_field = if is_mc { vec![1000.0_f32; gw * gh] } else { Vec::new() };
    let mut head_field = if !use_3d_surface { vec![1000.0_f32; gw * gh] } else { Vec::new() };
    let mut torso_field = if !use_3d_surface { vec![1000.0_f32; gw * gh] } else { Vec::new() };
    let mut tail_field = if !use_3d_surface { vec![1000.0_f32; gw * gh] } else { Vec::new() };
    for gy in 0..gh {
        let py = by0 + gy as f32 * step;
        let row = gy * gw;
        for gx in 0..gw {
            let px = bx0 + gx as f32 * step;

            let mut d_torso_core = 1000.0_f32;
            for c in &torso_caps {
                d_torso_core = d_torso_core.min(c.dist(px, py));
            }
            if gb_mane_ells.near(px, py, eval_margin) {
                for me in &mc_mane_ells {
                    d_torso_core = smin(d_torso_core, me.dist(px, py), 1.6 * s);
                }
            }
            let mut d_ml = 1000.0_f32;
            if gb_mane_locks.near(px, py, eval_margin) {
                for c in &mc_mane_locks {
                    d_ml = d_ml.min(c.dist(px, py));
                }
            }
            let d_torso = if d_ml < 900.0 {
                smin(d_torso_core, d_ml, k_tuft)
            } else {
                d_torso_core
            };

            let mut d_head_core = head_ell.dist(px, py);
            if gb_muzzle.near(px, py, eval_margin) {
                for mb in &mc_muzzle_boxes {
                    d_head_core = smin(d_head_core, mb.dist(px, py), k_muzzle);
                }
            }
            let mut d_ears = 1000.0_f32;
            if gb_ears.near(px, py, eval_margin) {
                for c in &ear_caps {
                    d_ears = d_ears.min(c.dist(px, py));
                }
            }
            let mut d_lt = 1000.0_f32;
            if gb_lynx.near(px, py, eval_margin) {
                for c in &mc_lynx_tips {
                    d_lt = d_lt.min(c.dist(px, py));
                }
                if d_lt < 900.0 {
                    d_ears = smin(d_ears, d_lt, 0.72 * s);
                }
            }
            if d_ears < 900.0 {
                d_head_core = smin(d_head_core, d_ears, k_ear);
            }
            let mut d_cl = 1000.0_f32;
            if gb_cheek.near(px, py, eval_margin) {
                for c in &mc_cheek_locks {
                    d_cl = d_cl.min(c.dist(px, py));
                }
            }
            let d_head = if d_cl < 900.0 {
                smin(d_head_core, d_cl, k_tuft)
            } else {
                d_head_core
            };

            let mut d_legs_core = 1000.0_f32;
            if gb_legs.near(px, py, eval_margin) {
                for c in &leg_caps {
                    d_legs_core = d_legs_core.min(c.dist(px, py));
                }
            }
            let mut d_bl = 1000.0_f32;
            if gb_breech.near(px, py, eval_margin) {
                for c in &mc_breech_locks {
                    d_bl = d_bl.min(c.dist(px, py));
                }
            }
            let d_legs = if d_bl < 900.0 {
                smin(d_legs_core, d_bl, k_tuft)
            } else {
                d_legs_core
            };

            let mut d_tail_core = 1000.0_f32;
            if gb_tail.near(px, py, eval_margin) {
                for c in &tail_caps {
                    d_tail_core = d_tail_core.min(c.dist(px, py));
                }
            }
            let mut d_tl = 1000.0_f32;
            if gb_tail_locks.near(px, py, eval_margin) {
                for c in &mc_tail_locks {
                    d_tl = d_tl.min(c.dist(px, py));
                }
            }
            let d_tail = if d_tl < 900.0 {
                smin(d_tail_core, d_tl, k_tuft)
            } else {
                d_tail_core
            };

            let d_torso_legs = smin(d_torso, d_legs, k_leg);
            let d = smin(smin(d_torso_legs, d_head, k_head), d_tail, k_tail);

            field[row + gx] = d;
            if is_mc {
                if appearance.sticker_border && d.abs() < border + 6.0 * s {
                    // Smooth die-cut sticker envelope: softly fillets deep V-clefts between adjacent fur locks
                    // while keeping outward-flicking lynx tips crisp (`0.95 * s`) so they pop clearly!
                    let d_all_locks = d_ml.min(d_cl).min(d_bl).min(d_tl);
                    let d_core = smin(
                        smin(smin(d_torso_core, d_legs_core, k_leg), d_head_core, k_head),
                        d_tail_core,
                        k_tail,
                    );
                    let d_st = smin(d_core, d_all_locks, k_tuft_sticker);
                    sticker_field[row + gx] = smin(d_st, d_lt, 0.95 * s);
                } else {
                    sticker_field[row + gx] = d;
                }
            }
            if !use_3d_surface {
                head_field[row + gx] = d_head;
                torso_field[row + gx] = d_torso_legs;
                tail_field[row + gx] = d_tail;
            }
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

    // Pass 1: Optional die-cut sticker border (independently toggleable in Appearance!)
    if appearance.sticker_border {
        let sf = if is_mc { &sticker_field } else { &field };
        if let Some(sticker_path) = marching_squares_path(sf, gw, gh, bx0, by0, step, border) {
            let mut paint = Paint::default();
            paint.set_color(pal.sticker);
            paint.anti_alias = true;
            pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    let body_path = marching_squares_path(&field, gw, gh, bx0, by0, step, 0.0);
    // Only extract 3 separate sub-layer paths/masks for 2D coats (Black/Orange); 3D coats use `body_mask` directly!
    let head_path = if !use_3d_surface {
        marching_squares_path(&head_field, gw, gh, bx0, by0, step, 0.0)
    } else {
        None
    };
    let torso_path = if !use_3d_surface {
        marching_squares_path(&torso_field, gw, gh, bx0, by0, step, 0.0)
    } else {
        None
    };
    let tail_path = if !use_3d_surface {
        marching_squares_path(&tail_field, gw, gh, bx0, by0, step, 0.0)
    } else {
        None
    };

    // Pass 2: 100% solid base fur silhouette + exact outer clip mask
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

    // Build 3 independent solid sub-masks strictly intersected with `body_mask` ONLY when needed (2D coats)!
    let build_sub_mask = |path: &Option<Path>, bm: &Option<Mask>| -> Option<Mask> {
        let (Some(p), Some(b)) = (path, bm) else { return None; };
        let mut sm = Mask::new(pixmap.width(), pixmap.height())?;
        sm.fill_path(p, FillRule::Winding, true, Transform::identity());
        for (s_px, &b_px) in sm.data_mut().iter_mut().zip(b.data().iter()) {
            *s_px = ((*s_px as u16 * b_px as u16) / 255) as u8;
        }
        Some(sm)
    };
    let head_mask = if !use_3d_surface { build_sub_mask(&head_path, &body_mask) } else { None };
    let torso_mask = if !use_3d_surface { build_sub_mask(&torso_path, &body_mask) } else { None };
    let tail_mask = if !use_3d_surface { build_sub_mask(&tail_path, &body_mask) } else { None };

    let mask_ref = body_mask.as_ref();
    let head_mask_ref = head_mask.as_ref().or(mask_ref);
    let torso_mask_ref = torso_mask.as_ref().or(mask_ref);
    let tail_mask_ref = tail_mask.as_ref().or(mask_ref);

    // Pass 3: Coat shading!
    // - Bengal, Calico, Silver Maine Coon (Rock) & Autumn Red Maine Coon use our True 3D Per-Pixel Soft-Z Surface Shader!
    // - Black & Orange Tabby retain their beloved plush 2D 3-layer depth-sorted pipeline unchanged!
    if use_3d_surface {
        if let Some(bm) = mask_ref {
            paint_cat_surface_3d(
                pixmap, pose, coat, &pal, origin, s, scale, bm, bx0, by0, bx1, by1,
            );
        }
        // Crisp harmonious outer contour matching each 3D coat (Calico-grade readability on Maine Coons!)
        if let Some(ref bp) = body_path {
            let mut ink = Paint::default();
            ink.set_color(match coat {
                Coat::Calico => Color::from_rgba8(32, 32, 38, 255),
                Coat::Bengal => Color::from_rgba8(74, 46, 26, 175),
                Coat::MaineCoon => Color::from_rgba8(44, 50, 60, 232),
                Coat::MaineCoonRed => Color::from_rgba8(68, 38, 24, 232),
                _ => pal.rim,
            });
            ink.anti_alias = true;
            let st = Stroke {
                width: match coat {
                    Coat::Calico => 1.50 * s,
                    Coat::MaineCoon | Coat::MaineCoonRed => 1.22 * s,
                    _ => 1.15 * s,
                },
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(bp, &ink, &st, Transform::identity(), None);
        }
    } else {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum BodyLayer {
            Head,
            Torso,
            Tail,
        }
        let head_depth = head_p.depth + if pose.roll_blend > 0.35 { 12.0 } else { 2.0 };
        let torso_depth = spine_p[2].depth;
        let tail_depth = if tail_p.len() >= 9 {
            0.5 * (tail_p[4].depth + tail_p[8].depth) + 0.6
        } else {
            spine_p[0].depth
        };
        let mut layers = [
            (BodyLayer::Head, head_depth),
            (BodyLayer::Torso, torso_depth),
            (BodyLayer::Tail, tail_depth),
        ];
        layers.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut fur_paint = Paint::default();
        fur_paint.set_color(pal.fur);
        fur_paint.anti_alias = true;

        for (order_idx, &(layer, _)) in layers.iter().enumerate() {
            let needs_occlude = order_idx > 0;
            match layer {
                BodyLayer::Head => {
                    if needs_occlude {
                        if let Some(ref hp) = head_path {
                            pixmap.fill_path(hp, &fur_paint, FillRule::Winding, Transform::identity(), mask_ref);
                        }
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
                }
                BodyLayer::Torso => {
                    if needs_occlude {
                        if let Some(ref tp) = torso_path {
                            pixmap.fill_path(tp, &fur_paint, FillRule::Winding, Transform::identity(), mask_ref);
                        }
                    }
                    draw_torso_markings(
                        pixmap,
                        pose,
                        coat,
                        &pal,
                        &leg_proj,
                        origin,
                        s,
                        torso_mask_ref,
                    );
                }
                BodyLayer::Tail => {
                    if needs_occlude {
                        if let Some(ref tlp) = tail_path {
                            pixmap.fill_path(tlp, &fur_paint, FillRule::Winding, Transform::identity(), mask_ref);
                        }
                    }
                    draw_tail_markings(pixmap, pose, coat, &pal, &tail_p, s, tail_mask_ref);
                }
            }
        }
    }

    // Pass 4: Internal depth rims (skipped on 3D per-pixel coats which already have true 3D shading!)
    if !use_3d_surface {
        draw_subtle_rims(pixmap, pose, &pal, &spine_p, head_p, &tail_p, &leg_proj, s, mask_ref);
    }

    // Pass 4b: Independently combinable 3D Gaussian Velvet Shading & Cat-Local Wool Felt Texture!
    // Applied strictly inside `body_mask` BEFORE structural AO & `draw_face` so creases & eyes remain razor-crisp!
    if (appearance.velvet_shading || appearance.wool_felt) && body_mask.is_some() {
        apply_surface_textures(
            pixmap,
            body_mask.as_ref().unwrap(),
            bx0,
            by0,
            bx1,
            by1,
            spine_p[2],
            s,
            appearance.velvet_shading,
            appearance.wool_felt,
        );
    }

    // Pass 5: Eyes & mouth (supports all 3 customizable EyeStyle variants; Maine Coon defaults to crisp ring-eye!)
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

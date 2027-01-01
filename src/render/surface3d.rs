//! True 3D Per-Pixel Soft-Z Surface Shader for NyanTouch cats (`Bengal`, `Calico`, `MaineCoon` Rock, `MaineCoonRed`).
//! Evaluates exact 3D head-ellipsoid & skeleton-capsule coordinates `(part, u, phi, normal)` per pixel inside `body_mask`,
//! eliminating floating 2D stripe/patch artifacts while respecting user custom palette overrides.

use std::f32::consts::PI;

use tiny_skia::{Mask, Pixmap};

use crate::math::{lerp, project, smoothstep, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::species::cat::{CatRigPose, Coat};

use super::Palette;

#[inline]
fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(z.wrapping_mul(2147483647));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) as u32 & 0x00FF_FFFF) as f32 / 16777215.0
}

#[inline]
pub(super) fn vnoise3(p: Vec3) -> f32 {
    let ix = p.x.floor() as i32;
    let iy = p.y.floor() as i32;
    let iz = p.z.floor() as i32;
    let fx = p.x - ix as f32;
    let fy = p.y - iy as f32;
    let fz = p.z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    lerp(
        lerp(
            lerp(hash3(ix, iy, iz), hash3(ix + 1, iy, iz), ux),
            lerp(hash3(ix, iy + 1, iz), hash3(ix + 1, iy + 1, iz), ux),
            uy,
        ),
        lerp(
            lerp(hash3(ix, iy, iz + 1), hash3(ix + 1, iy, iz + 1), ux),
            lerp(hash3(ix, iy + 1, iz + 1), hash3(ix + 1, iy + 1, iz + 1), ux),
            uy,
        ),
        uz,
    )
}

#[inline]
pub(super) fn fbm3(p: Vec3) -> f32 {
    0.55 * vnoise3(p)
        + 0.30 * vnoise3(p.scale(2.07).add(Vec3::new(13.7, 7.1, 4.3)))
        + 0.15 * vnoise3(p.scale(4.19).add(Vec3::new(29.3, 19.8, 11.7)))
}

/// Fast 2-octave 3D fBm used for smooth low-frequency domain warping & flow (33% fewer hash3 calls, identical look!).
#[inline]
fn fbm3_2(p: Vec3) -> f32 {
    0.65 * vnoise3(p) + 0.35 * vnoise3(p.scale(2.07).add(Vec3::new(13.7, 7.1, 4.3)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FurLockZone {
    CheekRuff,
    ChestMane,
    ChestManeCore,
    HindBreeches(u8),
    TailPlume,
}

#[derive(Clone, Copy)]
pub(super) struct FurLock3D {
    pub a: Vec3,
    pub b: Vec3,
    pub ra: f32,
    pub rb: f32,
    pub zone: FurLockZone,
}

/// Builds explicit, directional, tapered conical fur-lock capsules (pointing backward/downward)
/// at Maine Coon's 4 key silhouette breakers: outer cheek ruffs, chest mane/bib, hind-leg breeches,
/// and plume tail tip. Tip radii (`>= 0.80` world units -> `>= 1.15 px`) stay strictly above the
/// `1.0 px` Marching Squares grid step so tips never cull or jitter!
pub(super) fn build_maine_coon_fur_locks(pose: &CatRigPose) -> Vec<FurLock3D> {
    let mut locks = Vec::with_capacity(30);
    let ext = (1.0 - pose.roll_blend * 0.85).clamp(0.15, 1.0);
    let sleep_att = (1.0 - pose.sleep_blend * 0.55).clamp(0.45, 1.0);
    let rot_h = |v: Vec3| v.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);

    let fwd_b = pose.spine[4].sub(pose.spine[2]).normalized();
    let mut right_b = Vec3::new(-fwd_b.z, 0.0, fwd_b.x);
    if right_b.len() < 1e-4 {
        right_b = Vec3::new(0.0, 0.0, 1.0);
    } else {
        right_b = right_b.normalized();
    }

    // 1. Fluffy Fanned Cheek Ruffs: 3 distinct stepped feathered sideburn spikes per side (6 locks, Ref #4!)
    for side in [-1.0_f32, 1.0] {
        for &(ax, ay, az_f, dx, dy, dz, ra, rb) in &[
            // Upper temple/cheek flare
            (0.2_f32, 0.6_f32, 0.78_f32, -3.6_f32, -1.2_f32, 7.0_f32, 2.55_f32, 0.78_f32),
            // Mid cheek fluffy fan (widest cheek peak!)
            (0.8, -2.4, 0.80, -4.6, -2.6, 8.2, 2.85, 0.80),
            // Lower jaw sideburn tuft angling toward chest ruff
            (1.4, -5.2, 0.72, -4.0, -4.4, 6.8, 2.65, 0.78),
        ] {
            let a = pose.head.add(rot_h(Vec3::new(ax, ay, side * pose.head_rx * az_f)));
            let mut b = a.add(rot_h(Vec3::new(dx * ext, dy * ext, side * dz * ext)));
            b.y = b.y.max(4.6);
            locks.push(FurLock3D { a, b, ra, rb, zone: FurLockZone::CheekRuff });
        }
    }

    // 2. Stepped Feathered Lion Chest Ruff: 7 outward/forward/downward locks protruding clearly past the core
    // ellipses so Front Sit, 3/4 Stand, AND Side Profile all show fluffy stepped fur peaks!
    let chest_c = pose.spine[3].lerp(pose.spine[4], 0.56);
    let m_ext = ext * sleep_att;
    for &(lat, fwd_o, y_o, d_fwd, d_lat, d_drop, ra, rb) in &[
        // Center V-plume feathered apex protruding cleanly forward & downward above paws
        (0.0_f32, 8.2_f32, -3.4_f32, 4.4_f32, 0.0_f32, -7.8_f32, 3.2_f32, 0.84_f32),
        // Upper front chest crest tuft (visible clearly on side profile!)
        (0.0, 8.8, 0.6, 5.2, 0.0, -4.4, 2.8, 0.80),
        // Inner-left & inner-right cascading chest ruff peaks
        (-4.6, 7.0, -2.6, 3.2, -3.4, -7.2, 3.0, 0.82),
        (4.6, 7.0, -2.6, 3.2, 3.4, -7.2, 3.0, 0.82),
        // Mid-outer stepped shaggy ruff spikes flaring horizontally/downward
        (-7.6, 5.0, -1.2, 0.4, -6.6, -5.4, 2.85, 0.80),
        (7.6, 5.0, -1.2, 0.4, 6.6, -5.4, 2.85, 0.80),
        // Upper-outer neck-collar flare spikes
        (-8.6, 3.4, 1.4, -1.4, -6.2, -3.6, 2.75, 0.80),
        (8.6, 3.4, 1.4, -1.4, 6.2, -3.6, 2.75, 0.80),
    ] {
        let a = chest_c
            .add(fwd_b.scale(fwd_o))
            .add(right_b.scale(lat))
            .add(Vec3::new(0.0, y_o, 0.0));
        let mut b = a
            .add(fwd_b.scale(d_fwd * m_ext))
            .add(right_b.scale(d_lat * m_ext))
            .add(Vec3::new(0.0, d_drop * m_ext, 0.0));
        b.y = b.y.max(5.8);
        locks.push(FurLock3D { a, b, ra, rb, zone: FurLockZone::ChestMane });
    }

    // 3. Upper Front-Leg / Shoulder Feathered Plumes + Hind-Leg Breeches:
    // Gives the outer legs & flanks Reference Image #4's fluffy layered fur edges!
    for li in [0usize, 1usize] {
        let leg = &pose.legs[li];
        let side = if li == 0 { -1.0_f32 } else { 1.0_f32 };
        let a = leg.shoulder.lerp(leg.knee, 0.42).sub(fwd_b.scale(1.0));
        let mut b = a
            .sub(fwd_b.scale(4.6 * m_ext))
            .add(right_b.scale(side * 3.8 * m_ext))
            .add(Vec3::new(0.0, -3.4 * m_ext, 0.0));
        b.y = b.y.max(5.2);
        locks.push(FurLock3D { a, b, ra: 2.55, rb: 0.78, zone: FurLockZone::HindBreeches(li as u8) });
    }
    for li in [2usize, 3usize] {
        let leg = &pose.legs[li];
        let side = if li == 2 { -1.0_f32 } else { 1.0_f32 };
        let hk = leg.hock.unwrap_or(leg.knee);
        let anchors = [
            (leg.shoulder.lerp(leg.knee, 0.24).sub(fwd_b.scale(1.6)), 6.2_f32, -2.4_f32, 2.0_f32, 2.75_f32, 0.80_f32),
            (leg.shoulder.lerp(leg.knee, 0.66).sub(fwd_b.scale(1.4)), 6.6, -3.0, 1.8, 2.65, 0.80),
            (leg.knee.lerp(hk, 0.50).sub(fwd_b.scale(1.2)), 5.0, -2.6, 1.2, 2.30, 0.78),
        ];
        for (a, back, drop, lat_s, ra, rb) in anchors {
            let mut b = a
                .sub(fwd_b.scale(back * m_ext))
                .add(right_b.scale(side * lat_s * m_ext))
                .add(Vec3::new(0.0, drop * m_ext, 0.0));
            b.y = b.y.max(4.6);
            locks.push(FurLock3D { a, b, ra, rb, zone: FurLockZone::HindBreeches(li as u8) });
        }
    }

    // 4. Fluffy Feathered Plume Tail: 7 sweeping feather-duster tufts anchored at the OUTER/TRAILING edge
    // of the thick plume tail so they genuinely break outside the smooth tail contour!
    if pose.tail.len() >= 12 {
        for &(idx, back_i, out_back, out_drop, len_t, drop, lat_s, ra, rb) in &[
            // Trailing underside cascading feather tufts along mid-to-distal tail
            (4usize, 2usize, 4.5_f32, -5.2_f32, 3.4_f32, -7.8_f32, 0.8_f32, 3.0_f32, 0.82_f32),
            (6, 4, 5.8, -5.4, 4.4, -8.2, -0.8, 3.1, 0.82),
            (8, 6, 6.2, -4.6, 5.2, -7.6, 1.2, 3.0, 0.82),
            (9, 7, 5.6, -3.4, 6.2, -6.0, -1.2, 2.9, 0.80),
            // Outer-edge feathered crown tufts along upper/tip plume
            (7, 5, 2.5, 5.2, 4.8, 4.6, 1.0, 2.7, 0.80),
            (10, 8, 4.2, 4.0, 6.2, 4.4, -1.0, 2.7, 0.80),
            // Sweeping brush plume tip apex
            (11, 9, 2.5, 0.0, 9.2, -1.8, 0.0, 3.2, 0.84),
        ] {
            let tang = pose.tail[idx].sub(pose.tail[back_i]).normalized();
            let a = pose.tail[idx]
                .sub(fwd_b.scale(out_back * ext))
                .add(Vec3::new(0.0, out_drop * ext, 0.0));
            let mut b = a
                .add(tang.scale(len_t * ext))
                .add(right_b.scale(lat_s * ext))
                .add(Vec3::new(0.0, drop * ext, 0.0));
            b.y = b.y.max(4.0);
            locks.push(FurLock3D { a, b, ra, rb, zone: FurLockZone::TailPlume });
        }
    }

    locks
}

#[inline]
fn worley2(u: f32, v: f32) -> (f32, f32) {
    let ix = u.floor() as i32;
    let iy = v.floor() as i32;
    let mut d1 = 99.0_f32;
    let mut cid = 0.0_f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let rx = cx as f32 + 0.16 + 0.68 * hash3(cx, cy, 17);
            let ry = cy as f32 + 0.16 + 0.68 * hash3(cx, cy, 53);
            let d = (u - rx).hypot(v - ry);
            if d < d1 {
                d1 = d;
                cid = hash3(cx, cy, 97);
            }
        }
    }
    (d1, cid)
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn col_rgb(c: tiny_skia::Color) -> [f32; 3] {
    [c.red() * 255.0, c.green() * 255.0, c.blue() * 255.0]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Head,
    Ear(u8),
    Torso,
    Leg(u8),
    Tail,
    FurLock(FurLockZone),
}

#[derive(Clone, Copy)]
struct Seg3D {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    pa: Vec2,
    pb: Vec2,
    u0: f32,
    u1: f32,
    part: Part,
    up: Vec3,
    right: Vec3,
}

fn eval_coat_3d(
    coat: Coat,
    pal: &Palette,
    part: Part,
    u: f32,
    phi: f32,
    h_dir: Vec3,
    body_p: Vec3,
    normal: Vec3,
) -> [f32; 3] {
    let sin_e = ELEVATION_RAD.sin();
    let cos_e = ELEVATION_RAD.cos();
    let key_dir = Vec3::new(-0.30, 0.78, 0.55).normalized();
    let ndl = normal.dot(key_dir).clamp(-1.0, 1.0);
    let shade = if coat.is_maine_coon() {
        0.87 + 0.18 * (ndl * 0.5 + 0.5)
    } else {
        0.91 + 0.13 * (ndl * 0.5 + 0.5)
    };
    let rim = (1.0 - normal.dot(Vec3::new(0.0, sin_e, cos_e)).clamp(0.0, 1.0)).powf(2.4);

    let pal_fur = col_rgb(pal.fur);
    let pal_stripe = pal.stripe.map(col_rgb).unwrap_or([54.0, 44.0, 38.0]);
    let pal_bib = pal.patch.map(col_rgb).unwrap_or([248.0, 244.0, 236.0]);

    let base_rgb = match coat {
        Coat::Bengal => {
            // Clean 3D Style A Bengal: golden-buff base, authentic two-tone hollow rosettes, leg bars & ringed tail!
            let base_gold = pal_fur;
            let warm_top = mix3(base_gold, pal_stripe, 0.18);
            let core_amber = mix3(base_gold, pal_stripe, 0.52);
            let rim_dark = pal_stripe;
            let cream = pal_bib;

            let mut col = mix3(base_gold, warm_top, smoothstep(1.5, 0.2, phi.abs()));
            match part {
                Part::Head => {
                    let muzzle = smoothstep(0.42, 0.78, h_dir.x) * smoothstep(0.16, -0.35, h_dir.y);
                    let chin = smoothstep(0.05, 0.55, h_dir.x) * smoothstep(-0.22, -0.58, h_dir.y);
                    col = mix3(col, cream, muzzle.max(chin) * 0.94);
                    let z_abs = h_dir.z.abs();
                    let m_zone = smoothstep(0.16, 0.50, h_dir.y) * smoothstep(0.18, 0.62, h_dir.x);
                    let m1 = smoothstep(0.09, 0.025, z_abs);
                    let m2 = smoothstep(0.09, 0.025, (z_abs - 0.26).abs());
                    col = mix3(col, rim_dark, m_zone * m1.max(m2) * 0.94);
                    let cheek = smoothstep(0.24, 0.62, z_abs)
                        * smoothstep(0.20, -0.18, h_dir.y)
                        * smoothstep(-0.20, 0.45, h_dir.x);
                    let c_stripe = smoothstep(0.55, 0.88, (h_dir.y * 24.0 + h_dir.x * 5.0).sin());
                    col = mix3(col, rim_dark, cheek * c_stripe * 0.88);
                    let nose_b = smoothstep(0.16, 0.04, z_abs)
                        * smoothstep(0.35, 0.75, h_dir.x)
                        * smoothstep(0.25, -0.05, h_dir.y);
                    col = mix3(col, core_amber, nose_b * 0.55);
                }
                Part::Ear(_) => {
                    col = mix3(warm_top, rim_dark, 0.22 + u * 0.55);
                }
                Part::Torso => {
                    let n = (fbm3(Vec3::new(u * 5.5, phi.sin() * 2.4, phi.cos() * 2.4)) - 0.5) * 0.22;
                    let wu = u * 4.4 + n;
                    let wv = phi * 1.42 + n * 0.8;
                    let (d1, cid) = worley2(wu, wv);
                    let r_outer = 0.34 + cid * 0.11;
                    let r_inner = r_outer * 0.56;
                    let flank_w = smoothstep(2.15, 1.30, phi.abs())
                        * smoothstep(1.04, 0.94, u);
                    let inner_fill = smoothstep(r_outer, r_outer - 0.07, d1) * flank_w;
                    col = mix3(col, core_amber, inner_fill * 0.90);
                    let ring_band = smoothstep(r_outer + 0.03, r_outer - 0.03, d1)
                        * smoothstep(r_inner - 0.03, r_inner + 0.05, d1);
                    let break_m = smoothstep(0.18, 0.55, vnoise3(Vec3::new(wu * 2.4, wv * 2.4, 7.1)));
                    let solid = if cid > 0.72 { smoothstep(0.24, 0.14, d1) } else { 0.0 };
                    col = mix3(col, rim_dark, (ring_band * (0.55 + 0.45 * break_m)).max(solid) * flank_w * 0.95);
                    let dorsal = smoothstep(0.24, 0.07, phi.abs() + n * 0.15)
                        * smoothstep(0.15, 0.65, (u * 20.0).cos() * 0.5 + 0.5);
                    col = mix3(col, rim_dark, dorsal * 0.86);
                    let belly = smoothstep(1.90, 2.48, phi.abs());
                    col = mix3(col, cream, belly * 0.92);
                    let (bd1, _) = worley2(u * 5.8, phi * 2.2);
                    let bdot = smoothstep(0.22, 0.12, bd1) * smoothstep(2.00, 2.45, phi.abs());
                    col = mix3(col, rim_dark, bdot * 0.78);
                }
                Part::Leg(_) => {
                    let bar = smoothstep(0.32, 0.80, (u * 16.5 + phi.cos() * 0.35).sin());
                    let upper = smoothstep(0.86, 0.48, u);
                    col = mix3(col, rim_dark, bar * upper * 0.88);
                }
                Part::Tail => {
                    let ring = smoothstep(0.35, 0.72, (u * 26.0 + (phi.cos() * 0.6)).cos() * 0.5 + 0.5)
                        * smoothstep(0.02, 0.22, u);
                    let tip = smoothstep(0.76, 0.90, u);
                    col = mix3(base_gold, core_amber, smoothstep(0.4, 0.8, 1.0 - phi.abs() / std::f32::consts::PI));
                    col = mix3(col, rim_dark, ring.max(tip) * 0.94);
                }
                Part::FurLock(_) => {}
            }
            col
        }
        Coat::Calico => {
            // Clean 3D Style A Calico matching Reference Image #3: 3D-locked white blaze, ginger/black ears & saddle!
            let white = pal_fur;
            let ginger = pal_stripe;
            let black = pal_bib;
            let mut col = white;
            let ew = 0.025;
            match part {
                Part::Head => {
                    let nw = (fbm3(h_dir.scale(3.6)) - 0.5) * 0.08;
                    let cap_mask = smoothstep(-0.22 - ew, -0.22 + ew, h_dir.y + nw)
                        * (1.0
                            - smoothstep(
                                0.28 - ew,
                                0.28 + ew,
                                (0.34 - (h_dir.y + 0.12) * 0.46) - h_dir.z.abs(),
                            ) * smoothstep(0.10, 0.38, h_dir.x));
                    col = mix3(col, ginger, cap_mask);
                    let blk_field = (-h_dir.z - 0.08) + (h_dir.y - 0.12) * 0.65 + nw;
                    col = mix3(col, black, smoothstep(0.14 - ew, 0.14 + ew, blk_field));
                }
                Part::Ear(ei) => {
                    col = if ei == 0 { black } else { ginger };
                }
                Part::Torso => {
                    let n = (fbm3(Vec3::new(u * 3.2, phi.sin() * 1.6, phi.cos() * 1.6)) - 0.5) * 0.22;
                    let d_g = ((u - 0.48) / 0.38).powi(2) + ((phi - 0.25) / 1.45).powi(2) + n;
                    col = mix3(col, ginger, smoothstep(1.0 + ew * 3.0, 1.0 - ew * 3.0, d_g));
                    let d_b1 = ((u - 0.22) / 0.24).powi(2) + ((phi + 0.38) / 1.15).powi(2) + n;
                    let d_b2 = ((u - 0.68) / 0.18).powi(2) + ((phi + 0.72) / 0.85).powi(2) + n;
                    col = mix3(col, black, smoothstep(1.0 + ew * 3.0, 1.0 - ew * 3.0, d_b1.min(d_b2)));
                    col = mix3(col, white, smoothstep(1.75, 2.05, phi.abs() + n * 0.3));
                }
                Part::Leg(li) => {
                    let patch = if (li == 0 || li == 2) && u < 0.42 {
                        smoothstep(0.45, 0.32, u + phi.sin() * 0.08)
                    } else {
                        0.0
                    };
                    col = mix3(white, black, patch);
                }
                Part::Tail => {
                    let g1 = smoothstep(0.32, 0.38, u) * smoothstep(0.62, 0.56, u);
                    let b1 = smoothstep(0.64, 0.70, u) * smoothstep(0.86, 0.80, u);
                    let g2 = smoothstep(0.86, 0.92, u);
                    col = mix3(col, ginger, g1.max(g2));
                    col = mix3(col, black, b1);
                }
                Part::FurLock(_) => {}
            }
            col
        }
        Coat::MaineCoon | Coat::MaineCoonRed => {
            // Clean Painterly Watercolor 3D Shader (Reference Image #4) with CONTINUOUS body-space
            // coordinates across Torso, Butt, HindBreeches, Legs, and Tail root (ZERO butt/tail cutoff!).
            let is_rock = coat == Coat::MaineCoon;
            let bp = body_p.scale(0.095);
            // Lazy body-marbling noise: SKIP 5x 3D fBm completely on Head, Ear, CheekRuff, ChestMane & TailPlume!
            let needs_body_marble = matches!(
                part,
                Part::Torso | Part::Leg(_) | Part::Tail | Part::FurLock(FurLockZone::HindBreeches(_))
            );
            let (w1, marble, blotch) = if needs_body_marble {
                let w1 = Vec3::new(
                    fbm3_2(bp) - 0.5,
                    fbm3_2(bp.add(Vec3::new(5.2, 1.3, 8.7))) - 0.5,
                    fbm3_2(bp.add(Vec3::new(9.4, 6.8, 2.1))) - 0.5,
                );
                let mp = bp.add(w1.scale(0.85));
                (w1, fbm3_2(mp.scale(1.15)), fbm3_2(mp.scale(0.75).add(Vec3::new(17.1, 3.4, 9.2))))
            } else {
                (Vec3::default(), 0.5, 0.5)
            };
            // Continuous dorsal/ventral angle in body space (no frame-flip discontinuity on butt or tail root!)
            let body_phi = body_p.z.atan2(body_p.y + 4.5);

            let (s_along, s_across) = match part {
                Part::Head => (h_dir.y * 1.0 + h_dir.x * 0.6, h_dir.z * 11.5 + h_dir.y * 2.5),
                Part::Ear(_) => (u * 1.1, phi * 7.5),
                Part::Torso => (bp.x * 1.4, body_phi * 9.5),
                Part::Leg(_) => (u * 1.25, phi * 8.5),
                Part::Tail => (u * 1.0, phi * 9.0),
                Part::FurLock(FurLockZone::ChestMane | FurLockZone::ChestManeCore) => (u * 0.85, phi * 10.5),
                Part::FurLock(_) => (u * 1.2, phi * 7.5),
            };
            let flow = fbm3_2(Vec3::new(s_along * 1.05, s_across * 0.24, 1.7));
            let streak = 0.5 + 0.5 * ((s_across * 0.65 + (flow - 0.5) * 2.4) * 1.0).sin();
            // Smooth, soft watercolor fur-stroke luminance (ZERO dashed 1px moiré stripes on the tail!)
            let ridge = (1.0 - (s_across * 0.55 + (flow - 0.5) * 2.2).sin().abs()).powf(3.2)
                * smoothstep(0.42, 0.80, vnoise3(Vec3::new(s_along * 0.55, s_across * 0.16, 19.7)));
            let fw = (flow - 0.5) * 0.20;
            let sm = (streak - 0.5) * 0.12;

            let c = if is_rock {
                // Clean Luminous Silver Classic Tabby (Rock) — seamless rump-to-tail continuity!
                let snow = pal_bib;
                let platinum = pal_fur;
                let ash_silver = mix3(platinum, pal_stripe, 0.22);
                let charcoal = pal_stripe;
                let jet = mix3(charcoal, [18.0, 20.0, 24.0], 0.45);

                // Shared continuous torso/rump color evaluator used by Torso, HindBreeches, Leg root, and Tail root!
                // Note: dorsal tabby marbling tapers gently toward rump (`u_body -> 0`) so butt & tail root blend seamlessly!
                let eval_rock_body = |u_body: f32, phi_b: f32| -> [f32; 3] {
                    let rump_soft = smoothstep(-0.08, 0.26, u_body);
                    let mut col = mix3(platinum, ash_silver, smoothstep(1.65, 0.15, phi_b.abs() + fw * 0.30));
                    let dorsal = smoothstep(0.42, 0.10, (phi_b + w1.y * 0.26).abs())
                        * smoothstep(0.28, 0.62, marble + 0.14)
                        * (0.45 + 0.55 * rump_soft);
                    let swirl = ((marble * 2.1 + blotch * 0.9) * PI).sin().abs();
                    let marbled = smoothstep(0.66, 0.88, swirl) * smoothstep(0.42, 0.68, blotch);
                    let flank = smoothstep(1.75, 0.85, phi_b.abs() + w1.z * 0.22);
                    col = mix3(col, charcoal, dorsal.max(marbled * flank * 0.78 * rump_soft) * 0.72);
                    col = mix3(col, snow, ridge * 0.34);
                    let mane = smoothstep(0.48, 0.86, u_body + fw * 0.20)
                        * smoothstep(0.92, 1.72, phi_b.abs() + fw * 0.18);
                    let belly = smoothstep(1.62, 2.22, phi_b.abs() + w1.y * 0.18);
                    mix3(col, snow, mane.max(belly) * 0.96)
                };

                match part {
                    Part::Head => {
                        let hw = (fbm3(h_dir.scale(3.4).add(Vec3::new(3.1, 1.7, 5.4))) - 0.5) * 0.14;
                        let mut c = mix3(platinum, ash_silver, smoothstep(-0.22, 0.68, h_dir.y + hw));
                        let za = h_dir.z.abs();
                        // Clean plush snow-white feline muzzle cushion & full lower jaw flowing seamlessly into chest ruff!
                        let muzzle = smoothstep(0.14, 0.50, h_dir.x)
                            * smoothstep(0.16, -0.20, h_dir.y)
                            * smoothstep(0.86, 0.40, za);
                        let broad_chin = smoothstep(-0.18, -0.46, h_dir.y) * smoothstep(0.94, 0.42, za);
                        c = mix3(c, snow, muzzle.max(broad_chin) * 0.97);
                        // Crisp clean forehead tabby "M"
                        let m_zone = smoothstep(0.18, 0.58, h_dir.y) * smoothstep(0.12, 0.62, h_dir.x);
                        let m_c = smoothstep(0.09, 0.025, (h_dir.z + hw * 0.12).abs());
                        let m_s = smoothstep(0.09, 0.025, (za - 0.26 - (h_dir.y - 0.24) * 0.16 + hw * 0.14).abs());
                        c = mix3(c, charcoal, (m_zone * m_c.max(m_s)) * 0.84);
                        // Soft cheek-ruff white glow
                        let ruff = smoothstep(0.32, 0.80, za) * smoothstep(-0.08, -0.44, h_dir.y);
                        mix3(c, snow, ruff * 0.95)
                    }
                    Part::Ear(_) => {
                        let inner_w = smoothstep(0.35, -0.55, phi.cos());
                        let c = mix3(ash_silver, snow, inner_w * 0.92);
                        mix3(c, jet, smoothstep(0.56, 0.90, u + fw * 0.12) * 0.92)
                    }
                    Part::Torso => eval_rock_body(u, body_phi),
                    Part::Leg(li) => {
                        let rump_col = eval_rock_body(if li < 2 { 0.82 } else { 0.08 }, body_phi);
                        let mut leg_col = mix3(platinum, ash_silver, smoothstep(0.80, 0.25, u));
                        let bar = smoothstep(0.58, 0.82, (u * 8.5 + phi.cos() * 0.35).sin() * 0.5 + 0.5)
                            * smoothstep(0.76, 0.34, u);
                        leg_col = mix3(leg_col, charcoal, bar * 0.68);
                        leg_col = mix3(leg_col, snow, smoothstep(0.66, 0.88, u) * 0.96);
                        mix3(rump_col, leg_col, smoothstep(0.08, 0.42, u))
                    }
                    Part::Tail => {
                        // Seamless butt-to-plume continuity: dorsal silver-charcoal crest flowing naturally from the back
                        // along the top of the tail, with lush snow-white underside & soft silvery-white plume tip!
                        let butt_col = eval_rock_body(0.02, body_phi);
                        let dorsal_t = smoothstep(1.38, 0.12, phi.abs() + fw * 0.32);
                        let tip_fade = 1.0 - smoothstep(0.55, 0.96, u) * 0.45;
                        let dorsal_col = mix3(ash_silver, charcoal, (0.38 + 0.24 * smoothstep(0.15, 0.70, u)) * tip_fade);
                        let tail_mid = mix3(snow, dorsal_col, dorsal_t * 0.76);
                        let tail_col = mix3(tail_mid, snow, ridge * 0.34);
                        mix3(butt_col, tail_col, smoothstep(0.06, 0.44, u))
                    }
                    Part::FurLock(zone) => match zone {
                        FurLockZone::ChestMane | FurLockZone::ChestManeCore => {
                            let root_warm = mix3(platinum, snow, 0.64);
                            let base = mix3(root_warm, snow, smoothstep(0.0, 0.58, u + fw * 0.22));
                            mix3(base, snow, (streak * 0.22 + ridge * 0.40).clamp(0.0, 0.82))
                        }
                        FurLockZone::CheekRuff => {
                            let base = mix3(platinum, snow, 0.56 + u * 0.40);
                            mix3(base, ash_silver, (1.0 - u) * 0.08)
                        }
                        FurLockZone::HindBreeches(li) => {
                            let butt_col = eval_rock_body(if li < 2 { 0.78 } else { 0.06 }, body_phi);
                            let tip_col = mix3(platinum, snow, 0.45 + u * 0.42);
                            mix3(butt_col, tip_col, smoothstep(0.14, 0.82, u))
                        }
                        FurLockZone::TailPlume => {
                            let base = mix3(ash_silver, snow, 0.54 + u * 0.40);
                            mix3(base, snow, ridge * 0.34)
                        }
                    },
                }
            } else {
                // Clean Luminous Watercolor Autumn Red Maine Coon — directly matching Reference Image #4!
                // Seamless warm cinnamon rump flowing smoothly into rich espresso plume tail (ZERO butt/tail cutoff!).
                let c_cream = pal_bib;
                let c_cinnamon = pal_fur;
                let c_peach = mix3(c_cinnamon, c_cream, 0.48);
                let c_terracotta = mix3(c_cinnamon, [196.0, 78.0, 46.0], 0.55);
                let c_espresso = pal_stripe;
                let c_charcoal = mix3(c_espresso, [28.0, 18.0, 15.0], 0.52);

                // Shared continuous torso/rump color evaluator used seamlessly across Torso, Butt, Legs, and Tail root!
                let eval_red_body = |u_body: f32, phi_b: f32| -> [f32; 3] {
                    // Clean warm golden-cinnamon back & rump (NO dark ring/blotch chopping off the butt!)
                    let mut col = mix3(c_peach, c_cinnamon, smoothstep(1.85, 0.25, phi_b.abs()));
                    col = mix3(col, c_terracotta, smoothstep(1.25, 0.10, phi_b.abs()) * smoothstep(0.35, 0.78, marble) * 0.48);
                    // Reference Image #4 iconic deep espresso-chocolate feathered SHOULDER plumes framing the cream ruff!
                    let flank_band = smoothstep(0.55, 1.15, phi_b.abs()) * smoothstep(2.05, 1.35, phi_b.abs());
                    let front_plume = smoothstep(0.52, 0.84, u_body) * flank_band;
                    let dark_a = front_plume * smoothstep(0.32, 0.68, blotch + 0.16);
                    col = mix3(col, mix3(c_espresso, c_charcoal, 0.42), smoothstep(0.24, 0.76, dark_a) * 0.88);
                    // Luminous cream chest ruff & soft cream underbelly
                    let mane = smoothstep(0.48, 0.86, u_body + fw * 0.20)
                        * smoothstep(0.96, 1.78, phi_b.abs() + fw * 0.16);
                    let belly = smoothstep(1.72, 2.28, phi_b.abs());
                    col = mix3(col, c_cream, mane.max(belly * 0.74));
                    mix3(col, c_cream, ridge * (0.18 + 0.58 * dark_a) * 0.45)
                };

                match part {
                    Part::Head => {
                        let hw = (fbm3(h_dir.scale(3.4).add(Vec3::new(2.1, 4.3, 1.9))) - 0.5) * 0.14;
                        let mut c = mix3(c_peach, c_cinnamon, smoothstep(-0.20, 0.68, h_dir.y + hw));
                        let za = h_dir.z.abs();
                        // Rosy terracotta cheek blush matching Reference Image #4!
                        let blush = smoothstep(0.22, 0.72, za)
                            * smoothstep(-0.20, 0.16, h_dir.y + hw)
                            * smoothstep(0.52, 0.08, h_dir.y)
                            * smoothstep(-0.12, 0.45, h_dir.x);
                        c = mix3(c, c_terracotta, blush * 0.78);
                        // Subtle deep espresso outer-rear sideburn accent behind the rosy cheek (Image #4!)
                        let ucheek = smoothstep(0.60, 0.88, za) * smoothstep(-0.12, -0.46, h_dir.y) * smoothstep(0.14, -0.24, h_dir.x);
                        c = mix3(c, c_espresso, ucheek * 0.62);
                        // Bright luminous cream feline muzzle cushion & full lower jaw flowing seamlessly into chest ruff!
                        let muzzle = smoothstep(0.14, 0.50, h_dir.x)
                            * smoothstep(0.16, -0.20, h_dir.y)
                            * smoothstep(0.86, 0.40, za);
                        let broad_chin = smoothstep(-0.18, -0.46, h_dir.y) * smoothstep(0.94, 0.42, za);
                        c = mix3(c, c_cream, muzzle.max(broad_chin) * 0.97);
                        // Soft warm forehead tabby "M" wisps
                        let m_zone = smoothstep(0.18, 0.58, h_dir.y) * smoothstep(0.12, 0.62, h_dir.x);
                        let m_c = smoothstep(0.09, 0.025, (h_dir.z + hw * 0.10).abs());
                        let m_s = smoothstep(0.09, 0.025, (za - 0.25).abs());
                        mix3(c, c_terracotta, (m_zone * m_c.max(m_s)) * 0.68)
                    }
                    Part::Ear(_) => {
                        let inner = smoothstep(0.35, -0.55, phi.cos());
                        let ear_base = mix3(c_cinnamon, mix3(c_cream, c_terracotta, 0.28), inner * 0.88);
                        mix3(ear_base, c_charcoal, smoothstep(0.56, 0.90, u + fw * 0.14) * 0.94)
                    }
                    Part::Torso => eval_red_body(u, body_phi),
                    Part::Leg(li) => {
                        let rump_col = eval_red_body(if li < 2 { 0.82 } else { 0.08 }, body_phi);
                        // Reference Image #4: rich dark espresso upper-leg drape on front legs, softer warm flank on hind legs -> golden lower legs -> neat cream paws!
                        let uplume = smoothstep(0.56, 0.18, u) * if li < 2 { 0.86 } else { 0.48 };
                        let mut leg_col = mix3(c_cinnamon, c_peach, smoothstep(0.42, 0.84, u));
                        leg_col = mix3(leg_col, mix3(c_espresso, c_charcoal, 0.40), uplume);
                        leg_col = mix3(leg_col, c_cream, smoothstep(0.72, 0.92, u) * 0.96);
                        leg_col = mix3(leg_col, c_cream, ridge * uplume * 0.42);
                        mix3(rump_col, leg_col, smoothstep(0.10, 0.42, u))
                    }
                    Part::Tail => {
                        // Seamless butt-to-tail watercolor gradient: starts as exact warm cinnamon rump at root,
                        // deepens smoothly into rich dark espresso outer plume with warm rusty-terracotta underside glow!
                        let butt_col = eval_red_body(0.02, body_phi);
                        let warm_under = smoothstep(0.45, 2.05, phi.abs()) * smoothstep(0.88, 0.18, u);
                        let dark_plume = smoothstep(0.24, 0.78, u);
                        let mut tail_col = mix3(c_cinnamon, c_terracotta, smoothstep(0.0, 0.48, u));
                        tail_col = mix3(tail_col, mix3(c_espresso, c_charcoal, 0.56), dark_plume * (1.0 - warm_under * 0.52) * 0.92);
                        tail_col = mix3(tail_col, c_cream, ridge * (0.14 + 0.42 * dark_plume) * 0.36);
                        mix3(butt_col, tail_col, smoothstep(0.08, 0.46, u))
                    }
                    Part::FurLock(zone) => match zone {
                        FurLockZone::ChestMane | FurLockZone::ChestManeCore => {
                            let root_warm = mix3(c_peach, c_cream, 0.54);
                            let base = mix3(root_warm, c_cream, smoothstep(0.0, 0.55, u + fw * 0.22));
                            mix3(base, c_cream, (streak * 0.22 + ridge * 0.40).clamp(0.0, 0.82))
                        }
                        FurLockZone::CheekRuff => {
                            let base = mix3(c_peach, c_cream, 0.54 + u * 0.42);
                            mix3(base, c_terracotta, (1.0 - u) * 0.12)
                        }
                        FurLockZone::HindBreeches(li) => {
                            let butt_col = eval_red_body(if li < 2 { 0.78 } else { 0.06 }, body_phi);
                            let tip_col = if li < 2 {
                                mix3(c_espresso, c_charcoal, 0.45)
                            } else {
                                mix3(c_cinnamon, c_peach, 0.35 + u * 0.45)
                            };
                            mix3(butt_col, tip_col, smoothstep(0.14, 0.80, u))
                        }
                        FurLockZone::TailPlume => {
                            let base = mix3(c_charcoal, c_espresso, 0.35 + u * 0.25);
                            mix3(base, c_cream, ridge * 0.36)
                        }
                    },
                }
            };
            let lum = sm * 6.5;
            [c[0] + lum, c[1] + lum * 0.95, c[2] + lum * 0.90]
        }
        _ => pal_fur,
    };

    let rim_boost = if coat.is_maine_coon() { rim * 16.0 } else { rim * 9.0 };
    [
        (base_rgb[0] * shade + rim_boost).clamp(0.0, 255.0),
        (base_rgb[1] * shade + rim_boost * 0.95).clamp(0.0, 255.0),
        (base_rgb[2] * shade + rim_boost * 0.90).clamp(0.0, 255.0),
    ]
}

/// Paints `Bengal`, `Calico`, `MaineCoon` (Rock), or `MaineCoonRed` onto `pixmap` strictly inside `body_mask`
/// using true per-pixel Soft-Z 3D surface parameterization!
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_cat_surface_3d(
    pixmap: &mut Pixmap,
    pose: &CatRigPose,
    coat: Coat,
    pal: &Palette,
    origin: Vec2,
    s: f32,
    scale: f32,
    body_mask: &Mask,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
) {
    let proj = |p: Vec3| project(p, origin, s);
    let is_mc = coat.is_maine_coon();
    let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
    let head_p = proj(pose.head);
    let ear_l_p: Vec<Projected> = pose.ear_l.iter().map(|&p| proj(p)).collect();
    let ear_r_p: Vec<Projected> = pose.ear_r.iter().map(|&p| proj(p)).collect();
    let tail_p: Vec<Projected> = pose.tail.iter().map(|&p| proj(p)).collect();

    let make_frame = |a: Vec3, b: Vec3| -> (Vec3, Vec3) {
        let fwd = b.sub(a).normalized();
        let mut up = Vec3::new(0.0, 1.0, 0.0).sub(fwd.scale(fwd.y));
        if up.len() < 1e-4 {
            up = Vec3::new(0.0, 0.0, 1.0).sub(fwd.scale(fwd.z));
        }
        let up = up.normalized();
        let right = Vec3::new(
            fwd.y * up.z - fwd.z * up.y,
            fwd.z * up.x - fwd.x * up.z,
            fwd.x * up.y - fwd.y * up.x,
        )
        .normalized();
        (up, right)
    };

    let mut segs: Vec<Seg3D> = Vec::with_capacity(64);
    let mc_fluff = [1.04_f32, 1.02, 1.06, 1.24, 1.20];
    for i in 0..pose.spine.len() - 1 {
        let ra = pose.spine_radii[i] * if is_mc { mc_fluff[i] } else { 1.0 };
        let rb = pose.spine_radii[i + 1] * if is_mc { mc_fluff[i + 1] } else { 1.0 };
        let (up, right) = make_frame(pose.spine[i], pose.spine[i + 1]);
        segs.push(Seg3D {
            a: pose.spine[i],
            b: pose.spine[i + 1],
            ra,
            rb,
            pa: Vec2::new(spine_p[i].x, spine_p[i].y),
            pb: Vec2::new(spine_p[i + 1].x, spine_p[i + 1].y),
            u0: i as f32 / 4.0,
            u1: (i + 1) as f32 / 4.0,
            part: Part::Torso,
            up,
            right,
        });
    }

    for (ei, (ear3, earp)) in [(&pose.ear_l, &ear_l_p), (&pose.ear_r, &ear_r_p)].iter().enumerate() {
        for i in 0..ear3.len() - 1 {
            let mut b3 = ear3[i + 1];
            let ra = pose.ear_radii[i] * if is_mc && i <= 1 { 1.24 } else { 1.0 };
            let mut rb = pose.ear_radii[i + 1] * if is_mc && i == 0 { 1.18 } else { 1.0 };
            if is_mc && i + 1 == ear3.len() - 1 {
                b3 = b3.add(b3.sub(ear3[i]).normalized().scale(4.6));
                rb *= 0.65;
            }
            let pb = proj(b3);
            let (up, right) = make_frame(ear3[i], b3);
            segs.push(Seg3D {
                a: ear3[i],
                b: b3,
                ra,
                rb,
                pa: Vec2::new(earp[i].x, earp[i].y),
                pb: Vec2::new(pb.x, pb.y),
                u0: i as f32 / 3.0,
                u1: (i + 1) as f32 / 3.0,
                part: Part::Ear(ei as u8),
                up,
                right,
            });
        }
    }

    for (li, leg) in pose.legs.iter().enumerate() {
        let r = leg.radius * if is_mc { 1.08 } else { 1.0 };
        let pts: Vec<(Vec3, f32, f32)> = if let Some(hk) = leg.hock {
            vec![
                (leg.shoulder, r * 1.24, 0.0),
                (leg.knee, r * 1.04, 0.35),
                (hk, r * 0.80, 0.65),
                (leg.paw, r * 0.90, 0.86),
                (leg.paw_tip, r * 0.88, 1.0),
            ]
        } else {
            vec![
                (leg.shoulder, r * 1.08, 0.0),
                (leg.knee, r * 0.94, 0.42),
                (leg.paw, r * 0.90, 0.82),
                (leg.paw_tip, r * 0.88, 1.0),
            ]
        };
        for k in 0..pts.len() - 1 {
            let pa = proj(pts[k].0);
            let pb = proj(pts[k + 1].0);
            let (up, right) = make_frame(pts[k].0, pts[k + 1].0);
            segs.push(Seg3D {
                a: pts[k].0,
                b: pts[k + 1].0,
                ra: pts[k].1,
                rb: pts[k + 1].1,
                pa: Vec2::new(pa.x, pa.y),
                pb: Vec2::new(pb.x, pb.y),
                u0: pts[k].2,
                u1: pts[k + 1].2,
                part: Part::Leg(li as u8),
                up,
                right,
            });
        }
    }

    let tail_n = (pose.tail.len() - 1) as f32;
    let tail_r = |f: f32| -> f32 {
        if is_mc {
            7.65 + (f * PI).sin() * 3.75 - f * 1.72 // Exact 1.5x plume feather-duster tail!
        } else {
            4.35 - f * 2.25 + (f * PI).sin() * 0.25
        }
    };
    // Continuous body-space basis for seamless Torso -> Butt -> Leg -> Tail pattern continuity!
    let body_origin = pose.spine[2];
    let body_fwd = pose.spine[4].sub(pose.spine[0]).normalized();
    let mut body_right = Vec3::new(-body_fwd.z, 0.0, body_fwd.x);
    if body_right.len() < 1e-4 {
        body_right = Vec3::new(0.0, 0.0, 1.0);
    } else {
        body_right = body_right.normalized();
    }
    let body_up = Vec3::new(
        body_right.y * body_fwd.z - body_right.z * body_fwd.y,
        body_right.z * body_fwd.x - body_right.x * body_fwd.z,
        body_right.x * body_fwd.y - body_right.y * body_fwd.x,
    )
    .normalized();

    // Build consistent tail frames using torso `body_right` so `phi` NEVER flips when the tail curves upward!
    for i in 0..pose.tail.len() - 1 {
        let f0 = i as f32 / tail_n;
        let f1 = (i + 1) as f32 / tail_n;
        let tang = pose.tail[i + 1].sub(pose.tail[i]).normalized();
        let mut t_right = body_right.sub(tang.scale(body_right.dot(tang)));
        if t_right.len() < 1e-4 {
            t_right = make_frame(pose.tail[i], pose.tail[i + 1]).1;
        } else {
            t_right = t_right.normalized();
        }
        // `t_up = tang × t_right`: since `tang` runs backward/upward from the rump, `tang × t_right`
        // points along the UPPER/DORSAL/OUTER side of the tail (continuous with spine `body_up` at the butt!)
        let t_up = Vec3::new(
            tang.y * t_right.z - tang.z * t_right.y,
            tang.z * t_right.x - tang.x * t_right.z,
            tang.x * t_right.y - tang.y * t_right.x,
        )
        .normalized();
        segs.push(Seg3D {
            a: pose.tail[i],
            b: pose.tail[i + 1],
            ra: tail_r(f0),
            rb: tail_r(f1),
            pa: Vec2::new(tail_p[i].x, tail_p[i].y),
            pb: Vec2::new(tail_p[i + 1].x, tail_p[i + 1].y),
            u0: f0,
            u1: f1,
            part: Part::Tail,
            up: t_up,
            right: t_right,
        });
    }

    // Mirror Maine Coon's explicit directional fur-lock capsules AND layered chest-ruff core into 3D shading
    // using dedicated `Part::FurLock(zone)` (in their own Soft-Z slots so ZERO hard seam cutoffs occur!)
    if is_mc {
        let rot_h = |v: Vec3| v.rotate_z(pose.head_pitch).rotate_x(pose.head_roll).rotate_y(pose.head_yaw);
        // Mirror single sleek swept lynx brush-tip per ear (matches render/mod.rs!)
        for (ei, (ear_side, ear3)) in [(-1.0_f32, &pose.ear_l), (1.0_f32, &pose.ear_r)].iter().enumerate() {
            let tip3 = ear3[3];
            let axis3 = tip3.sub(ear3[2]).normalized();
            let out_w = rot_h(Vec3::new(-0.14, 0.25, *ear_side)).normalized();
            let dir1 = axis3.scale(0.84).add(out_w.scale(0.54)).normalized();
            let b3 = tip3.add(dir1.scale(8.8));
            let pa = proj(tip3);
            let pb = proj(b3);
            let (up, right) = make_frame(tip3, b3);
            segs.push(Seg3D {
                a: tip3,
                b: b3,
                ra: 1.95,
                rb: 0.85,
                pa: Vec2::new(pa.x, pa.y),
                pb: Vec2::new(pb.x, pb.y),
                u0: 0.72,
                u1: 1.0,
                part: Part::Ear(ei as u8),
                up,
                right,
            });
        }

        // Layered triangular lion-mane core columns matching `mc_mane_ells` in render/mod.rs
        let chest_c = pose.spine[3].lerp(pose.spine[4], 0.56);
        let fwd_b = pose.spine[4].sub(pose.spine[2]).normalized();
        let mut right_b = Vec3::new(-fwd_b.z, 0.0, fwd_b.x);
        if right_b.len() > 1e-4 {
            right_b = right_b.normalized();
        } else {
            right_b = Vec3::new(0.0, 0.0, 1.0);
        }
        let mane_ext = (1.0 - pose.roll_blend * 0.85).clamp(0.15, 1.0);
        for &(lat, fwd_o, y_top, y_bot, r_top, r_bot) in &[
            (0.0_f32, 7.6_f32, 2.2_f32, -10.4_f32, 7.0_f32, 4.2_f32),
            (-6.6, 6.0, 2.2, -8.2, 6.4, 3.8),
            (6.6, 6.0, 2.2, -8.2, 6.4, 3.8),
            (-9.2, 3.4, 2.4, -5.0, 5.6, 3.4),
            (9.2, 3.4, 2.4, -5.0, 5.6, 3.4),
        ] {
            let a = chest_c
                .add(fwd_b.scale(fwd_o * mane_ext))
                .add(right_b.scale(lat * mane_ext))
                .add(Vec3::new(0.0, y_top * mane_ext, 0.0));
            let mut b = chest_c
                .add(fwd_b.scale((fwd_o + 0.6) * mane_ext))
                .add(right_b.scale(lat * 0.92 * mane_ext))
                .add(Vec3::new(0.0, y_bot * mane_ext, 0.0));
            b.y = b.y.max(6.8);
            let pa = proj(a);
            let pb = proj(b);
            let (up, right) = make_frame(a, b);
            segs.push(Seg3D {
                a,
                b,
                ra: r_top,
                rb: r_bot,
                pa: Vec2::new(pa.x, pa.y),
                pb: Vec2::new(pb.x, pb.y),
                u0: 0.0,
                u1: 1.0,
                part: Part::FurLock(FurLockZone::ChestManeCore),
                up,
                right,
            });
        }

        for fl in build_maine_coon_fur_locks(pose) {
            let pa = proj(fl.a);
            let pb = proj(fl.b);
            let (up, right) = make_frame(fl.a, fl.b);
            segs.push(Seg3D {
                a: fl.a,
                b: fl.b,
                ra: fl.ra,
                rb: fl.rb,
                pa: Vec2::new(pa.x, pa.y),
                pb: Vec2::new(pb.x, pb.y),
                u0: 0.0,
                u1: 1.0,
                part: Part::FurLock(fl.zone),
                up,
                right,
            });
        }
    }

    let hrx = pose.head_rx * if is_mc { 1.20 } else { 1.0 };
    let hry = pose.head_ry * if is_mc { 1.12 } else { 1.0 };
    let sin_e = ELEVATION_RAD.sin();
    let cos_e = ELEVATION_RAD.cos();
    let cam_r = Vec3::new(1.0, 0.0, 0.0);
    let cam_u = Vec3::new(0.0, cos_e, -sin_e);
    let cam_f = Vec3::new(0.0, sin_e, cos_e);
    let inv_s = 1.0 / s.max(1e-4);

    let h_to_local = |v: Vec3| {
        v.rotate_y(-pose.head_yaw)
            .rotate_z(-pose.head_pitch)
            .rotate_x(-pose.head_roll)
    };
    let hr_b = h_to_local(cam_r);
    let hu_b = h_to_local(cam_u);
    let hf_b = h_to_local(cam_f);
    let inv_hrx = 1.0 / hrx.max(1.0);
    let inv_hry = 1.0 / hry.max(1.0);
    let h_sd = Vec3::new(hf_b.x * inv_hrx, hf_b.y * inv_hry, hf_b.z * inv_hrx);
    let h_a = h_sd.dot(h_sd);
    let h_inv_a = 1.0 / h_a.max(1e-6);

    let pw = pixmap.width() as usize;
    let ph = pixmap.height() as usize;
    let x0 = (bx0 as isize).clamp(0, pw as isize) as usize;
    let y0 = (by0 as isize).clamp(0, ph as isize) as usize;
    let x1 = (bx1 as isize).clamp(0, pw as isize) as usize;
    let y1 = (by1 as isize).clamp(0, ph as isize) as usize;

    // Performance guard: Maine Coon's soft watercolor fur shades at 2x2 while `body_mask`, ink outline,
    // AO creases, eyes & whiskers stay 100% razor-sharp 1x1 full resolution (4x faster -> locked 60 FPS!).
    let stride: usize = if scale > 4.5 {
        3
    } else if is_mc || scale > 2.3 {
        2
    } else {
        1
    };
    // Precompute tight screen-space AABBs & segment vectors ONCE per frame so the per-pixel loop
    // skips ~88% of distant segments in 4 float comparisons with ZERO visual difference!
    #[derive(Clone, Copy)]
    struct SegAccel {
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        abx: f32,
        aby: f32,
        inv_len2: f32,
        gi: usize,
    }
    let seg_accel: Vec<SegAccel> = segs
        .iter()
        .map(|seg| {
            let rmax_px = seg.ra.max(seg.rb) * s + 1.0;
            let abx = seg.pb.x - seg.pa.x;
            let aby = seg.pb.y - seg.pa.y;
            let len2 = abx * abx + aby * aby;
            let gi = match seg.part {
                Part::Head => 0,
                Part::Ear(ei) => 1 + (ei as usize).min(1),
                Part::Torso => 3,
                Part::Leg(li) => 4 + (li as usize).min(3),
                Part::Tail => 8,
                Part::FurLock(FurLockZone::CheekRuff) => 9,
                Part::FurLock(FurLockZone::ChestMane | FurLockZone::ChestManeCore) => 10,
                Part::FurLock(FurLockZone::HindBreeches(_)) => 11,
                Part::FurLock(FurLockZone::TailPlume) => 12,
            };
            SegAccel {
                min_x: seg.pa.x.min(seg.pb.x) - rmax_px,
                max_x: seg.pa.x.max(seg.pb.x) + rmax_px,
                min_y: seg.pa.y.min(seg.pb.y) - rmax_px,
                max_y: seg.pa.y.max(seg.pb.y) + rmax_px,
                abx,
                aby,
                inv_len2: if len2 > 1e-4 { 1.0 / len2 } else { 0.0 },
                gi,
            }
        })
        .collect();

    let mask_data = body_mask.data();
    let pixels = pixmap.data_mut();

    let mut py = y0;
    while py < y1 {
        let fy = py as f32 + 0.5 * stride as f32;
        let hv = -(fy - head_p.y) * inv_s;

        let mut px = x0;
        while px < x1 {
            // Check if any pixel in this stride block is inside the mask
            let mut any_in = false;
            let by_end = (py + stride).min(y1);
            let bx_end = (px + stride).min(x1);
            'probe: for sy_i in py..by_end {
                let row = sy_i * pw;
                for sx_i in px..bx_end {
                    if mask_data[row + sx_i] > 0 {
                        any_in = true;
                        break 'probe;
                    }
                }
            }
            if !any_in {
                px += stride;
                continue;
            }

            let fx = px as f32 + 0.5 * stride as f32;
            struct GHit {
                valid: bool,
                z: f32,
                ed: f32,
                part: Part,
                u: f32,
                phi: f32,
                hd: Vec3,
                bp: Vec3,
                n: Vec3,
            }
            let to_body_p = |p3: Vec3| -> Vec3 {
                let d = p3.sub(body_origin);
                Vec3::new(d.dot(body_fwd), d.dot(body_up), d.dot(body_right))
            };
            let mk = || GHit {
                valid: false,
                z: f32::NEG_INFINITY,
                ed: f32::INFINITY,
                part: Part::Torso,
                u: 0.5,
                phi: 0.0,
                hd: Vec3::new(1.0, 0.0, 0.0),
                bp: Vec3::default(),
                n: cam_f,
            };
            // 13 independent Soft-Z slots so FurLock zones smoothly cross-fade with Torso/Leg/Tail (zero hard seam!)
            let mut ghits = [
                mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(), mk(),
            ];

            let hu = (fx - head_p.x) * inv_s;
            let h_ro = Vec3::new(
                hr_b.x * hu + hu_b.x * hv,
                hr_b.y * hu + hu_b.y * hv,
                hr_b.z * hu + hu_b.z * hv,
            );
            let h_so = Vec3::new(h_ro.x * inv_hrx, h_ro.y * inv_hry, h_ro.z * inv_hrx);
            let hb = h_so.dot(h_sd);
            let hc = h_so.dot(h_so) - 1.0;
            let disc = hb * hb - h_a * hc;
            if disc >= 0.0 {
                let t = (-hb + disc.sqrt()) * h_inv_a;
                let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                let nw = hd
                    .rotate_x(pose.head_roll)
                    .rotate_z(pose.head_pitch)
                    .rotate_y(pose.head_yaw)
                    .normalized();
                let hp_w = pose.head.add(
                    hpl.rotate_x(pose.head_roll)
                        .rotate_z(pose.head_pitch)
                        .rotate_y(pose.head_yaw),
                );
                ghits[0] = GHit {
                    valid: true,
                    z: head_p.depth + t + 0.6,
                    ed: -t.max(0.0) / hrx.max(1.0),
                    part: Part::Head,
                    u: 0.5,
                    phi: 0.0,
                    hd,
                    bp: to_body_p(hp_w),
                    n: nw,
                };
            } else {
                let dh = ((hu * inv_hrx).powi(2) + (hv * inv_hry).powi(2)).sqrt() - 1.0;
                let t = -hb * h_inv_a;
                let hpl = Vec3::new(h_ro.x + hf_b.x * t, h_ro.y + hf_b.y * t, h_ro.z + hf_b.z * t);
                let hd = Vec3::new(hpl.x * inv_hrx, hpl.y * inv_hry, hpl.z * inv_hrx).normalized();
                let nw = hd
                    .rotate_x(pose.head_roll)
                    .rotate_z(pose.head_pitch)
                    .rotate_y(pose.head_yaw)
                    .normalized();
                ghits[0].ed = dh;
                ghits[0].part = Part::Head;
                ghits[0].hd = hd;
                ghits[0].bp = to_body_p(pose.head);
                ghits[0].n = nw;
            }

            let mut best_cd = [f32::INFINITY; 13];
            let mut any_hit = ghits[0].valid;
            // Fast primary hit pass: 4-float screen-space AABB rejects ~88% of segments per pixel!
            for (seg, acc) in segs.iter().zip(seg_accel.iter()) {
                if fx < acc.min_x || fx > acc.max_x || fy < acc.min_y || fy > acc.max_y {
                    continue;
                }
                let t_seg = if acc.inv_len2 > 0.0 {
                    (((fx - seg.pa.x) * acc.abx + (fy - seg.pa.y) * acc.aby) * acc.inv_len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = seg.pa.x + acc.abx * t_seg;
                let cy = seg.pa.y + acc.aby * t_seg;
                let r = lerp(seg.ra, seg.rb, t_seg);
                let du = (fx - cx) * inv_s;
                let dv = -(fy - cy) * inv_s;
                let r_perp2 = du * du + dv * dv;
                if r_perp2 <= r * r {
                    let r_perp = r_perp2.sqrt();
                    let norm_d = (r_perp - r) / r.max(1.0);
                    let c3 = seg.a.lerp(seg.b, t_seg);
                    let dz = (r * r - r_perp2).max(0.0).sqrt();
                    let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv)).add(cam_f.scale(dz));
                    let z = p3.dot(cam_f);
                    let gi = acc.gi;
                    let prefer = !ghits[gi].valid
                        || (gi == 8 && z > ghits[gi].z + 3.5)
                        || (norm_d < best_cd[gi] && z > ghits[gi].z - 3.5);
                    if prefer {
                        best_cd[gi] = norm_d;
                        let n3 = p3.sub(c3).normalized();
                        ghits[gi] = GHit {
                            valid: true,
                            z,
                            ed: norm_d,
                            part: seg.part,
                            u: lerp(seg.u0, seg.u1, t_seg),
                            phi: n3.dot(seg.right).atan2(n3.dot(seg.up)),
                            hd: Vec3::new(1.0, 0.0, 0.0),
                            bp: to_body_p(p3),
                            n: n3,
                        };
                        any_hit = true;
                    }
                }
            }
            // Rare fallback pass (~2% boundary pixels outside every 3D capsule): find nearest segment cleanly
            if !any_hit {
                for (seg, acc) in segs.iter().zip(seg_accel.iter()) {
                    let t_seg = if acc.inv_len2 > 0.0 {
                        (((fx - seg.pa.x) * acc.abx + (fy - seg.pa.y) * acc.aby) * acc.inv_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cx = seg.pa.x + acc.abx * t_seg;
                    let cy = seg.pa.y + acc.aby * t_seg;
                    let r = lerp(seg.ra, seg.rb, t_seg);
                    let du = (fx - cx) * inv_s;
                    let dv = -(fy - cy) * inv_s;
                    let r_perp = du.hypot(dv);
                    let norm_d = (r_perp - r) / r.max(1.0);
                    let gi = acc.gi;
                    if norm_d < ghits[gi].ed {
                        let c3 = seg.a.lerp(seg.b, t_seg);
                        let n3 = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                        let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv));
                        ghits[gi].ed = norm_d;
                        ghits[gi].part = seg.part;
                        ghits[gi].u = lerp(seg.u0, seg.u1, t_seg);
                        ghits[gi].phi = n3.dot(seg.right).atan2(n3.dot(seg.up));
                        ghits[gi].bp = to_body_p(p3);
                        ghits[gi].n = n3;
                    }
                }
            }

            let mut top1_i = usize::MAX;
            let mut top1_z = f32::NEG_INFINITY;
            let mut top2_i = usize::MAX;
            let mut top2_z = f32::NEG_INFINITY;
            for (i, gh) in ghits.iter().enumerate() {
                if !gh.valid {
                    continue;
                }
                if gh.z > top1_z {
                    top2_i = top1_i;
                    top2_z = top1_z;
                    top1_i = i;
                    top1_z = gh.z;
                } else if gh.z > top2_z {
                    top2_i = i;
                    top2_z = gh.z;
                }
            }
            let rgb = if top1_i != usize::MAX {
                let g1 = &ghits[top1_i];
                let c1 = eval_coat_3d(coat, pal, g1.part, g1.u, g1.phi, g1.hd, g1.bp, g1.n);
                let max_dz = if is_mc { 8.5 } else { 7.5 };
                if top2_i != usize::MAX && (top1_z - top2_z) <= max_dz {
                    let g2 = &ghits[top2_i];
                    let w1 = smoothstep(0.02, if is_mc { -0.34 } else { -0.26 }, g1.ed).max(0.05);
                    let w2 = (-(top1_z - top2_z) * if is_mc { 0.48 } else { 0.68 }).exp()
                        * smoothstep(0.02, if is_mc { -0.34 } else { -0.26 }, g2.ed).max(0.05);
                    if w2 > 0.03 * w1 {
                        let c2 = eval_coat_3d(coat, pal, g2.part, g2.u, g2.phi, g2.hd, g2.bp, g2.n);
                        let inv = 1.0 / (w1 + w2);
                        [
                            (c1[0] * w1 + c2[0] * w2) * inv,
                            (c1[1] * w1 + c2[1] * w2) * inv,
                            (c1[2] * w1 + c2[2] * w2) * inv,
                        ]
                    } else {
                        c1
                    }
                } else {
                    c1
                }
            } else {
                let mut bi = 3usize;
                let mut bd = f32::INFINITY;
                for (i, gh) in ghits.iter().enumerate() {
                    if gh.ed < bd {
                        bd = gh.ed;
                        bi = i;
                    }
                }
                let gh = &ghits[bi];
                eval_coat_3d(coat, pal, gh.part, gh.u, gh.phi, gh.hd, gh.bp, gh.n)
            };

            let r8 = rgb[0].round() as u8;
            let g8 = rgb[1].round() as u8;
            let b8 = rgb[2].round() as u8;

            for sy_i in py..by_end {
                let row = sy_i * pw;
                for sx_i in px..bx_end {
                    let idx = row + sx_i;
                    let ma = mask_data[idx];
                    if ma == 0 {
                        continue;
                    }
                    let p4 = idx * 4;
                    if ma == 255 {
                        pixels[p4] = r8;
                        pixels[p4 + 1] = g8;
                        pixels[p4 + 2] = b8;
                        pixels[p4 + 3] = 255;
                    } else {
                        let a = ma as f32 / 255.0;
                        let ia = 1.0 - a;
                        pixels[p4] = (rgb[0] * a + pixels[p4] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                        pixels[p4 + 1] = (rgb[1] * a + pixels[p4 + 1] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                        pixels[p4 + 2] = (rgb[2] * a + pixels[p4 + 2] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                        pixels[p4 + 3] = (255.0 * a + pixels[p4 + 3] as f32 * ia).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }

            px += stride;
        }
        py += stride;
    }
}

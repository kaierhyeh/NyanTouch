//! True 3D Per-Pixel Z-Buffer Surface Shader for NyanTouch Sharks & Orca.
//! Resolves exact per-pixel 3D depth occlusion between the 15-joint torso/head capsules,
//! variant head anatomy (Hammerhead cephalofoil, WhaleShark broad snout, Classic keel, Orca melon),
//! and all fins (dorsal, pectoral L/R, pelvic L/R, caudal lobes), eliminating 2D layering artifacts
//! across turns, 360° barrel rolls, countershading bellies, and variant markings.

use std::f32::consts::PI;

use tiny_skia::{Color, Mask, Pixmap};

use crate::math::{lerp, project, smoothstep, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::render::sdf::stroke_quad_masked;
use crate::species::shark::{SharkRigPose, SharkVariant};

use super::SharkPalette;

/// Samples the interpolated 3D spine center at station `t` (`0..=7`).
#[inline]
fn sample_spine_pos(pose: &SharkRigPose, t: f32) -> Vec3 {
    let tc = t.clamp(0.0, 7.0);
    let i0 = (tc.floor() as usize).min(6);
    let f = tc - i0 as f32;
    pose.spine[i0].lerp(pose.spine[i0 + 1], f)
}

#[inline]
fn col_rgb(c: Color) -> [f32; 3] {
    [c.red() * 255.0, c.green() * 255.0, c.blue() * 255.0]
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
fn hash2(a: i32, b: i32, salt: u32) -> f32 {
    let mut x = (a as u32).wrapping_mul(374_761_393)
        ^ (b as u32).wrapping_mul(668_265_263)
        ^ salt.wrapping_mul(1_442_695_041);
    x = (x ^ (x >> 13)).wrapping_mul(1_274_126_177);
    ((x ^ (x >> 16)) & 0xFFFF) as f32 / 65535.0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SharkPart {
    Torso,
    HeadCap,
    Hammer,
    DorsalFin,
    PecFin,
    PelvicFin,
    CaudalFin,
}

impl SharkPart {
    #[inline]
    fn is_fin(self) -> bool {
        matches!(
            self,
            SharkPart::DorsalFin | SharkPart::PecFin | SharkPart::PelvicFin | SharkPart::CaudalFin
        )
    }
}

/// Accelerated 3D tapered capsule primitive with precomputed screen-space AABB and local basis.
#[derive(Clone, Copy)]
struct Cap3D {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    pa: Vec2,
    abx: f32,
    aby: f32,
    inv_len2: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    u0: f32,
    u1: f32,
    axis: Vec3,
    inv_world_len: f32,
    up0: Vec3,
    up1: Vec3,
    right0: Vec3,
    right1: Vec3,
    smooth_cyl: bool,
    part: SharkPart,
}

impl Cap3D {
    #[allow(clippy::too_many_arguments)]
    fn new(
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        u0: f32,
        u1: f32,
        up0: Vec3,
        up1: Vec3,
        right0: Vec3,
        right1: Vec3,
        smooth_cyl: bool,
        part: SharkPart,
        origin: Vec2,
        s: f32,
    ) -> Self {
        let pa_p = project(a, origin, s);
        let pb_p = project(b, origin, s);
        let pa = Vec2::new(pa_p.x, pa_p.y);
        let abx = pb_p.x - pa_p.x;
        let aby = pb_p.y - pa_p.y;
        let len2 = abx * abx + aby * aby;
        let pad = ra.max(rb) * s + 1.5;
        let axis_raw = b.sub(a);
        let world_len = axis_raw.len();
        let axis = if world_len > 1e-4 {
            axis_raw.scale(1.0 / world_len)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        Self {
            a,
            b,
            ra,
            rb,
            pa,
            abx,
            aby,
            inv_len2: if len2 > 1e-4 { 1.0 / len2 } else { 0.0 },
            min_x: pa_p.x.min(pb_p.x) - pad,
            max_x: pa_p.x.max(pb_p.x) + pad,
            min_y: pa_p.y.min(pb_p.y) - pad,
            max_y: pa_p.y.max(pb_p.y) + pad,
            u0,
            u1,
            axis,
            inv_world_len: if world_len > 1e-4 { 1.0 / world_len } else { 0.0 },
            up0,
            up1,
            right0,
            right1,
            smooth_cyl,
            part,
        }
    }
}

/// Accelerated 3D thin-plate triangle for dorsal, pectoral, and caudal fins.
#[derive(Clone, Copy)]
struct FinTri3D {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    uv0: (f32, f32),
    uv1: (f32, f32),
    uv2: (f32, f32),
    inv_area: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    normal: Vec3,
    up_ref: Vec3,
    part: SharkPart,
    thickness: f32,
}

impl FinTri3D {
    #[allow(clippy::too_many_arguments)]
    fn new(
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        uv0: (f32, f32),
        uv1: (f32, f32),
        uv2: (f32, f32),
        up_ref: Vec3,
        part: SharkPart,
        thickness: f32,
        origin: Vec2,
        s: f32,
        cam_f: Vec3,
    ) -> Option<Self> {
        let q0 = project(v0, origin, s);
        let q1 = project(v1, origin, s);
        let q2 = project(v2, origin, s);
        let p0 = Vec2::new(q0.x, q0.y);
        let p1 = Vec2::new(q1.x, q1.y);
        let p2 = Vec2::new(q2.x, q2.y);
        let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
        if area.abs() < 0.5 {
            return None;
        }
        // 3D geometric surface normal oriented toward the camera so lighting & belly-side checks are exact!
        let e1 = v1.sub(v0);
        let e2 = v2.sub(v0);
        let mut n = Vec3::new(
            e1.y * e2.z - e1.z * e2.y,
            e1.z * e2.x - e1.x * e2.z,
            e1.x * e2.y - e1.y * e2.x,
        );
        if n.len() < 1e-4 {
            n = up_ref;
        } else {
            n = n.normalized();
        }
        if n.dot(cam_f) < 0.0 {
            n = n.scale(-1.0);
        }
        let pad = (thickness * s).max(1.2);
        Some(Self {
            v0,
            v1,
            v2,
            p0,
            p1,
            p2,
            uv0,
            uv1,
            uv2,
            inv_area: 1.0 / area,
            min_x: p0.x.min(p1.x).min(p2.x) - pad,
            max_x: p0.x.max(p1.x).max(p2.x) + pad,
            min_y: p0.y.min(p1.y).min(p2.y) - pad,
            max_y: p0.y.max(p1.y).max(p2.y) + pad,
            normal: n,
            up_ref,
            part,
            thickness,
        })
    }
}

/// Evaluates the countershading angle threshold (`0 = dorsal top .. PI = belly bottom`) at spine station `t` (`0..=7`).
#[inline]
fn belly_angle_threshold(variant: SharkVariant, t: f32) -> f32 {
    let station = |idx: usize| -> f32 {
        match variant {
            SharkVariant::Orca => match idx {
                0 => 0.72,
                1 => 1.04,
                2 => 1.02,
                3 => 1.06,
                4 => 1.40, // iconic white rear flank blaze
                5 => 1.46,
                6 => 0.68,
                _ => 0.45,
            },
            SharkVariant::WhaleShark => match idx {
                0 => 0.90,
                1 => 1.08,
                2..=3 => 1.12,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Hammerhead => match idx {
                0 => 0.80,
                1 => 1.04,
                2..=3 => 1.14,
                4..=5 => 1.02,
                _ => 0.78,
            },
            SharkVariant::Classic => match idx {
                0 => 0.92,
                1 => 1.24,
                2..=3 => 1.10,
                4..=5 => 1.04,
                _ => 0.78,
            },
        }
    };
    let tc = t.clamp(0.0, 7.0);
    let i0 = (tc.floor() as usize).min(6);
    let f = tc - i0 as f32;
    let belly_half = lerp(station(i0), station(i0 + 1), f);
    // `phi_abs == PI` is straight down (belly center), `0` is straight up (dorsal ridge)
    PI - belly_half
}

/// Evaluates Whale Shark's procedural 3D starry polka dots & delicate transverse bars in isotropic `(gu, gv)` coordinates.
/// Uses a fast 2×2 nearest-cell check (only 4 cells vs 9) with round circular dots!
#[inline]
fn eval_whale_shark_dorsal(base_rgb: [f32; 3], t_spine: f32, phi: f32, snout_uv: Option<(f32, f32)>) -> [f32; 3] {
    let mut col = base_rgb;
    let abs_phi = phi.abs();

    // 1. Subtle delicate pale transverse bars across upper back (`t` in `0.75..5.95`, `|phi| < 1.24`)
    if snout_uv.is_none() && t_spine > 0.65 && t_spine < 6.05 && abs_phi < 1.28 {
        let bar_u = (t_spine - 0.75) / 0.74;
        let frac = (bar_u - bar_u.round()).abs();
        let bar_mask = (1.0 - smoothstep(0.025, 0.075, frac))
            * smoothstep(1.28, 1.02, abs_phi)
            * smoothstep(0.65, 0.95, t_spine)
            * smoothstep(6.05, 5.60, t_spine);
        if bar_mask > 0.01 {
            col = mix3(col, [186.0, 214.0, 236.0], bar_mask * 0.18);
        }
    }

    // 2. Round starry polka dots in isotropic physical arc-length space (fast 2×2 nearest-cell query!)
    if abs_phi < 1.62 && t_spine < 6.65 {
        let (gu, gv) = if let Some((su, sv)) = snout_uv {
            (su, sv)
        } else {
            (t_spine * 2.55, phi * 2.35)
        };
        let iu = (gu - 0.5).floor() as i32;
        let iv = (gv - 0.5).floor() as i32;
        let mut best_spot = 0.0_f32;
        let mut best_bright = 0.0_f32;
        for du in 0..=1 {
            for dv in 0..=1 {
                let cu = iu + du;
                let cv = iv + dv;
                let keep = hash2(cu, cv, 47);
                if (t_spine > 5.3 && keep < 0.35) || (abs_phi > 1.32 && keep < 0.25) {
                    continue;
                }
                let ju = 0.22 + 0.56 * hash2(cu, cv, 11);
                let jv = 0.22 + 0.56 * hash2(cu, cv, 29);
                let dx = gu - (cu as f32 + ju);
                let dy = gv - (cv as f32 + jv);
                let d = dx.hypot(dy);
                let size_var = 0.72 + 0.52 * hash2(cu, cv, 73);
                let rad = 0.215 * size_var * (1.0 - 0.14 * (abs_phi / 1.62));
                if d < rad + 0.05 {
                    let s_m = 1.0 - smoothstep(rad * 0.65, rad + 0.045, d);
                    if s_m > best_spot {
                        best_spot = s_m;
                        best_bright = size_var;
                    }
                }
            }
        }
        if best_spot > 0.01 {
            let dot_rgb = if best_bright > 0.94 {
                [248.0, 246.0, 236.0]
            } else {
                [234.0, 240.0, 246.0]
            };
            col = mix3(col, dot_rgb, best_spot * 0.94);
        }
    }
    col
}

/// Evaluates Orca's 3D silver-grey saddle patch, iconic white oval eye patch, and swooping rear flank blaze.
#[inline]
fn eval_orca_markings(
    base_rgb: [f32; 3],
    belly_rgb: [f32; 3],
    t_spine: f32,
    phi: f32,
) -> [f32; 3] {
    let mut col = base_rgb;
    let abs_phi = phi.abs();

    // 1. Soft pale silver-grey saddle patch behind the dorsal fin (`t` in `3.25..4.95`, `|phi| < 0.88`)
    if t_spine > 3.20 && t_spine < 5.02 && abs_phi < 0.95 {
        let su = (t_spine - 4.05) / 0.84;
        // Teardrop span narrows cleanly toward the front & rear of the saddle
        let width = (0.86 * (1.0 - su * su * 0.85)).max(0.12);
        let sv = abs_phi / width;
        let d = (su * su + sv * sv).sqrt();
        let m = 1.0 - smoothstep(0.76, 1.04, d);
        if m > 0.01 {
            let saddle_rgb = mix3([146.0, 158.0, 174.0], [178.0, 188.0, 202.0], smoothstep(0.45, 0.0, abs_phi));
            col = mix3(col, saddle_rgb, m * 0.84);
        }
    }

    // 2. Iconic crisp pure-white oval eye patch behind & slightly above each eye (`t` in `1.10..1.95`, `|phi| ~ 1.02..1.52`)
    if t_spine > 0.95 && t_spine < 2.12 && abs_phi > 0.82 && abs_phi < 1.66 {
        let du = (t_spine - 1.50) / 0.42;
        // Slight upward tilt toward the rear
        let target_phi = 1.24 - (t_spine - 1.50) * 0.16;
        let dv = (abs_phi - target_phi) / 0.24;
        let d = (du * du + dv * dv).sqrt();
        let m = 1.0 - smoothstep(0.74, 1.02, d);
        if m > 0.01 {
            col = mix3(col, belly_rgb, m);
        }
    }

    // 3. Sweeping snowy-white rear flank blaze rising gently upward behind the pectoral fins (`t` in `3.85..5.35`)
    if t_spine > 3.70 && t_spine < 5.45 && abs_phi > 1.25 && abs_phi < 2.20 {
        let du = (t_spine - 4.55) / 0.68;
        let target_phi = 1.72 - (t_spine - 4.55) * 0.34;
        let dv = (abs_phi - target_phi) / 0.26;
        let d = (du * du + dv * dv).sqrt();
        let m = 1.0 - smoothstep(0.72, 1.02, d);
        if m > 0.01 {
            col = mix3(col, belly_rgb, m);
        }
    }

    col
}

/// Evaluates Whale Shark fin spots in fin-local UV `(u: root..tip, v: lead..trail)`.
#[inline]
fn eval_whale_fin_spots(base_rgb: [f32; 3], u: f32, v: f32, is_dorsal: bool) -> [f32; 3] {
    let spots: &[(f32, f32, f32)] = if is_dorsal {
        &[
            (0.28, 0.35, 0.115),
            (0.54, 0.42, 0.105),
            (0.44, 0.66, 0.095),
            (0.72, 0.28, 0.095),
            (0.20, 0.72, 0.090),
        ]
    } else {
        &[
            (0.26, 0.24, 0.115),
            (0.48, 0.34, 0.105),
            (0.68, 0.20, 0.095),
            (0.36, 0.62, 0.100),
            (0.62, 0.50, 0.090),
            (0.82, 0.26, 0.082),
        ]
    };
    let mut best = 0.0_f32;
    for &(su, sv, sr) in spots {
        let d = (u - su).hypot(v - sv);
        if d < sr + 0.03 {
            best = best.max(1.0 - smoothstep(sr * 0.62, sr + 0.025, d));
        }
    }
    if best > 0.01 {
        mix3(base_rgb, [248.0, 246.0, 236.0], best * 0.94)
    } else {
        base_rgb
    }
}

/// Evaluates final 3D shaded RGB for a winning Shark/Orca surface hit.
#[allow(clippy::too_many_arguments)]
fn shade_shark_hit(
    pose: &SharkRigPose,
    pal: &SharkPalette,
    part: SharkPart,
    t_spine: f32,
    phi: f32,
    fin_uv: (f32, f32),
    snout_uv: Option<(f32, f32)>,
    normal: Vec3,
    up_ref: Vec3,
    light_dir: Vec3,
) -> [f32; 3] {
    let c_dorsal = col_rgb(pal.dorsal);
    let c_deep = col_rgb(pal.dorsal_deep);
    let c_hi = col_rgb(pal.dorsal_hi);
    let c_belly = col_rgb(pal.belly);
    let c_belly_sh = col_rgb(pal.belly_shade);

    let ndl = normal.dot(light_dir);
    let up_dot = normal.dot(up_ref);

    let mut rgb = match part {
        SharkPart::Torso | SharkPart::HeadCap => {
            let abs_phi = phi.abs();
            let thresh = belly_angle_threshold(pose.variant, t_spine);
            // Smooth crisp countershading transition band (~0.13 rad)
            let belly_w = smoothstep(thresh - 0.09, thresh + 0.09, abs_phi);

            // Dorsal shading: deep ridge top -> base mid-flank -> subtle specular upper highlight
            let mut dorsal_col = c_dorsal;
            let ridge_w = smoothstep(0.62, 0.05, abs_phi);
            dorsal_col = mix3(dorsal_col, c_deep, ridge_w * 0.42);
            let sheen_w = (1.0 - smoothstep(0.0, 0.34, (abs_phi - 0.56).abs()))
                * smoothstep(-0.1, 0.65, ndl);
            dorsal_col = mix3(dorsal_col, c_hi, sheen_w * 0.58);

            // Apply variant-specific 3D dorsal markings strictly on the dorsal coat!
            dorsal_col = match pose.variant {
                SharkVariant::WhaleShark => eval_whale_shark_dorsal(dorsal_col, t_spine, phi, snout_uv),
                SharkVariant::Orca => eval_orca_markings(dorsal_col, c_belly, t_spine, phi),
                SharkVariant::Classic | SharkVariant::Hammerhead => dorsal_col,
            };

            // Creamy belly with subtle underside volume shade
            let belly_col = mix3(c_belly, c_belly_sh, smoothstep(0.20, -0.55, ndl) * 0.55);
            mix3(dorsal_col, belly_col, belly_w)
        }
        SharkPart::Hammer => {
            // Hammerhead T-shaped cephalofoil: cool slate-grey top with sheen, creamy-white underside!
            let belly_w = smoothstep(-0.08, -0.32, up_dot);
            let mut top_col = c_dorsal;
            top_col = mix3(top_col, c_hi, smoothstep(0.35, 0.85, ndl) * 0.55);
            let bot_col = mix3(c_belly, c_belly_sh, smoothstep(0.15, -0.55, ndl) * 0.45);
            mix3(top_col, bot_col, belly_w)
        }
        SharkPart::DorsalFin => {
            let mut col = c_dorsal;
            let (fu, fv) = fin_uv;
            if pose.variant == SharkVariant::Classic {
                // Painterly trailing edge shade & leading highlight
                col = mix3(col, c_deep, smoothstep(0.52, 0.92, fv) * 0.62);
                col = mix3(col, c_hi, smoothstep(0.30, 0.04, fv) * smoothstep(0.15, 0.78, fu) * 0.55);
            } else if pose.variant == SharkVariant::Orca {
                col = mix3(col, c_hi, smoothstep(0.35, 0.05, fv) * smoothstep(0.20, 0.80, fu) * 0.62);
            } else if pose.variant == SharkVariant::WhaleShark {
                col = eval_whale_fin_spots(col, fu, fv, true);
            }
            col = mix3(col, c_deep, smoothstep(0.15, -0.45, ndl) * 0.25);
            col
        }
        SharkPart::PecFin => {
            let (fu, fv) = fin_uv;
            let is_underside = up_dot < -0.18 && pose.variant != SharkVariant::Orca;
            if is_underside {
                mix3(c_belly_sh, c_belly, smoothstep(-0.15, 0.55, ndl) * 0.45)
            } else {
                let mut col = c_dorsal;
                if pose.variant == SharkVariant::WhaleShark {
                    col = eval_whale_fin_spots(col, fu, fv, false);
                }
                col = mix3(col, c_deep, smoothstep(0.60, 0.95, fv) * 0.35);
                col = mix3(col, c_hi, smoothstep(0.25, 0.04, fv) * smoothstep(-0.1, 0.6, ndl) * 0.38);
                col
            }
        }
        SharkPart::PelvicFin | SharkPart::CaudalFin => {
            let mut col = c_dorsal;
            let (_, fv) = fin_uv;
            col = mix3(col, c_deep, smoothstep(0.58, 0.96, fv) * 0.42);
            col = mix3(col, c_hi, smoothstep(0.28, 0.05, fv) * smoothstep(0.0, 0.7, ndl) * 0.30);
            col
        }
    };

    // Gentle studio 3D volume lighting keeping the crisp, bright die-cut sticker look
    let light_mul = (0.91 + 0.14 * ndl).clamp(0.82, 1.06);
    rgb[0] = (rgb[0] * light_mul).clamp(0.0, 255.0);
    rgb[1] = (rgb[1] * light_mul).clamp(0.0, 255.0);
    rgb[2] = (rgb[2] * light_mul).clamp(0.0, 255.0);
    rgb
}

/// Paints the entire Shark / Orca body, fins, and markings via a true 3D per-pixel Z-Buffer inside `body_mask`.
///
/// Returns an occlusion-clipped `face_mask` (equal to `body_mask` with pixels occluded by foreground fins
/// zeroed out) so `draw_shark_face_and_gills()` automatically respects near-side pectoral/dorsal/tail occlusion!
pub(super) fn paint_shark_surface_3d(
    pixmap: &mut Pixmap,
    pose: &SharkRigPose,
    pal: &SharkPalette,
    origin: Vec2,
    s: f32,
    body_mask: &Mask,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
) -> Option<Mask> {
    let pw = pixmap.width() as usize;
    let ph = pixmap.height() as usize;
    let x0 = (bx0.floor() as isize).clamp(0, pw as isize) as usize;
    let y0 = (by0.floor() as isize).clamp(0, ph as isize) as usize;
    let x1 = (bx1.ceil() as isize).clamp(0, pw as isize) as usize;
    let y1 = (by1.ceil() as isize).clamp(0, ph as isize) as usize;

    let sin_e = ELEVATION_RAD.sin();
    let cos_e = ELEVATION_RAD.cos();
    let cam_r = Vec3::new(1.0, 0.0, 0.0);
    let cam_u = Vec3::new(0.0, cos_e, -sin_e);
    let cam_f = Vec3::new(0.0, sin_e, cos_e);
    let light_dir = Vec3::new(-0.32, 0.78, 0.54).normalized();
    let inv_s = 1.0 / s.max(1e-4);

    let rot_roll = |v: Vec3, r: f32| v.rotate_x(r).rotate_z(pose.pitch).rotate_y(pose.yaw);

    // 1. Build accelerated 3D capsule primitives: 14 torso segments + head_caps + pelvic fins
    let mut caps: Vec<Cap3D> = Vec::with_capacity(28);
    let roll_at_smooth = |idx: usize| -> f32 {
        let k = idx / 2;
        if idx % 2 == 0 || k >= 7 {
            pose.spine_rolls[k.min(7)]
        } else {
            lerp(pose.spine_rolls[k], pose.spine_rolls[k + 1], 0.5)
        }
    };
    for i in 0..14 {
        let t0 = i as f32 * 0.5;
        let t1 = (i + 1) as f32 * 0.5;
        let r0 = roll_at_smooth(i);
        let r1 = roll_at_smooth(i + 1);
        let up0 = rot_roll(Vec3::new(0.0, 1.0, 0.0), r0);
        let up1 = rot_roll(Vec3::new(0.0, 1.0, 0.0), r1);
        let right0 = rot_roll(Vec3::new(0.0, 0.0, 1.0), r0);
        let right1 = rot_roll(Vec3::new(0.0, 0.0, 1.0), r1);
        caps.push(Cap3D::new(
            pose.spine_smooth[i],
            pose.spine_smooth[i + 1],
            pose.spine_smooth_radii[i],
            pose.spine_smooth_radii[i + 1],
            t0,
            t1,
            up0,
            up1,
            right0,
            right1,
            i > 0 && i < 13,
            SharkPart::Torso,
            origin,
            s,
        ));
    }

    let head_up = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[0]);
    let head_fwd = rot_roll(Vec3::new(1.0, 0.0, 0.0), pose.spine_rolls[0]);
    let head_right = rot_roll(Vec3::new(0.0, 0.0, 1.0), pose.spine_rolls[0]);
    let is_hammer = pose.variant == SharkVariant::Hammerhead;
    for (idx, hc) in pose.head_caps.iter().enumerate() {
        let part = if is_hammer && idx < 5 {
            SharkPart::Hammer
        } else {
            SharkPart::HeadCap
        };
        // Approximate spine station `u` for countershading continuity on snout/belly keel/jaw
        let (u0, u1): (f32, f32) = if pose.variant == SharkVariant::Classic {
            match idx {
                0 => (2.0, 1.0),
                1 => (1.0, 0.0),
                2 => (2.0, 0.7),
                3 => (2.0, 3.0),
                4 => (3.0, 4.0),
                _ => (1.0, 0.5),
            }
        } else {
            (0.8, 0.2)
        };
        let r_idx0 = (u0.round() as usize).min(7);
        let r_idx1 = (u1.round() as usize).min(7);
        let up0 = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[r_idx0]);
        let up1 = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[r_idx1]);
        let right0 = rot_roll(Vec3::new(0.0, 0.0, 1.0), pose.spine_rolls[r_idx0]);
        let right1 = rot_roll(Vec3::new(0.0, 0.0, 1.0), pose.spine_rolls[r_idx1]);
        caps.push(Cap3D::new(
            hc.a,
            hc.b,
            hc.ra,
            hc.rb,
            u0,
            u1,
            up0,
            up1,
            right0,
            right1,
            false,
            part,
            origin,
            s,
        ));
    }

    let pel_up = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[5]);
    let pel_right = rot_roll(Vec3::new(0.0, 0.0, 1.0), pose.spine_rolls[5]);
    for pel in [&pose.pelvic_l, &pose.pelvic_r] {
        caps.push(Cap3D::new(
            pel[0],
            pel[1],
            pose.pelvic_radii[0],
            pose.pelvic_radii[1],
            5.0,
            5.4,
            pel_up,
            pel_up,
            pel_right,
            pel_right,
            false,
            SharkPart::PelvicFin,
            origin,
            s,
        ));
    }

    // 2. Build 3D thin-plate fin triangles (Dorsal, Pectoral L/R, Caudal Upper & Lower)
    let mut tris: Vec<FinTri3D> = Vec::with_capacity(14);
    let dorsal_up = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[3]);
    let pec_up = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[2]);
    let caudal_up = rot_roll(Vec3::new(0.0, 1.0, 0.0), pose.spine_rolls[7]);

    let mut push_tri = |v0, v1, v2, uv0, uv1, uv2, up_r, part, thick| {
        if let Some(t) = FinTri3D::new(v0, v1, v2, uv0, uv1, uv2, up_r, part, thick, origin, s, cam_f) {
            tris.push(t);
        }
    };

    // Dorsal fin (3 triangles covering leading curve, core blade, and trailing scoop)
    let d = &pose.dorsal;
    push_tri(d[0], d[1], d[2], (0.0, 0.0), (0.5, 0.0), (1.0, 0.5), dorsal_up, SharkPart::DorsalFin, 1.8);
    push_tri(d[0], d[2], d[4], (0.0, 0.0), (1.0, 0.5), (0.0, 1.0), dorsal_up, SharkPart::DorsalFin, 2.0);
    push_tri(d[4], d[2], d[3], (0.0, 1.0), (1.0, 0.5), (0.5, 1.0), dorsal_up, SharkPart::DorsalFin, 1.5);

    // Pectoral fins L & R (2 triangles each: leading sweep + trailing blade)
    for pec in [&pose.pec_l, &pose.pec_r] {
        push_tri(pec[0], pec[1], pec[2], (0.0, 0.0), (0.52, 0.12), (1.0, 0.45), pec_up, SharkPart::PecFin, 2.0);
        push_tri(pec[0], pec[2], pec[3], (0.0, 0.0), (1.0, 0.45), (0.0, 1.0), pec_up, SharkPart::PecFin, 2.2);
    }

    // Caudal upper & lower lobes (2 triangles per lobe)
    let c = &pose.caudal;
    push_tri(c[0], c[1], c[2], (0.0, 0.0), (0.5, 0.05), (1.0, 0.45), caudal_up, SharkPart::CaudalFin, 1.8);
    push_tri(c[0], c[2], c[5], (0.0, 0.0), (1.0, 0.45), (0.25, 1.0), caudal_up, SharkPart::CaudalFin, 1.6);
    push_tri(c[0], c[3], c[4], (0.0, 0.0), (0.5, 0.05), (1.0, 0.45), caudal_up, SharkPart::CaudalFin, 1.8);
    push_tri(c[0], c[4], c[5], (0.0, 0.0), (1.0, 0.45), (0.25, 1.0), caudal_up, SharkPart::CaudalFin, 1.6);

    // Build face occlusion mask (starts as a copy of `body_mask`, zeroes pixels where foreground fins occlude torso/head)
    let mut face_mask = Mask::new(pixmap.width(), pixmap.height());
    if let Some(ref mut fm) = face_mask {
        fm.data_mut().copy_from_slice(body_mask.data());
    }

    let mask_data = body_mask.data();
    let pixels = pixmap.data_mut();
    let mut face_mask_data = face_mask.as_mut().map(|m| m.data_mut());
    let ink_rgb = col_rgb(pal.ink);

    // Adaptive stride: exact 1x1 pixels at normal desktop sizes (<= 1.65x), 2x2 only at giant scales (> 165%)
    let stride: usize = if s > 2.2 { 2 } else { 1 };
    let half_stride = stride as f32 * 0.5;

    let mut py = y0;
    while py < y1 {
        let by_end = (py + stride).min(y1);
        let fy = py as f32 + half_stride;
        let mut px = x0;
        while px < x1 {
            let bx_end = (px + stride).min(x1);
            // Quick skip if no pixel in this stride block is inside `body_mask`
            let mut any_in = false;
            for sy_i in py..by_end {
                let row = sy_i * pw;
                for sx_i in px..bx_end {
                    if mask_data[row + sx_i] != 0 {
                        any_in = true;
                        break;
                    }
                }
                if any_in {
                    break;
                }
            }
            if !any_in {
                px += stride;
                continue;
            }

            let fx = px as f32 + half_stride;

            // Z-Buffer competition: track best winning hit AND best body hit (for subtle fin-over-body AO crease!)
            let mut best_z = f32::NEG_INFINITY;
            let mut best_part = SharkPart::Torso;
            let mut best_t = 2.0_f32;
            let mut best_phi = 0.0_f32;
            let mut best_uv = (0.0_f32, 0.0_f32);
            let mut best_snout_uv: Option<(f32, f32)> = None;
            let mut best_n = cam_f;
            let mut best_up = head_up;
            let mut body_z = f32::NEG_INFINITY;
            let mut best_fin_edge = 1.0_f32;

            // A. Test 3D capsules (14 torso + head_caps + pelvic fins)
            for cap in &caps {
                if fx < cap.min_x || fx > cap.max_x || fy < cap.min_y || fy > cap.max_y {
                    continue;
                }
                let t_seg = if cap.inv_len2 > 0.0 {
                    (((fx - cap.pa.x) * cap.abx + (fy - cap.pa.y) * cap.aby) * cap.inv_len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = cap.pa.x + cap.abx * t_seg;
                let cy = cap.pa.y + cap.aby * t_seg;
                let r = lerp(cap.ra, cap.rb, t_seg);
                let du = (fx - cx) * inv_s;
                let dv = -(fy - cy) * inv_s;
                let r_perp2 = du * du + dv * dv;
                if r_perp2 <= r * r {
                    let c3 = cap.a.lerp(cap.b, t_seg);
                    let dz = (r * r - r_perp2).max(0.0).sqrt();
                    let p3 = c3.add(cam_r.scale(du)).add(cam_u.scale(dv)).add(cam_f.scale(dz));
                    let z = p3.dot(cam_f);
                    if !cap.part.is_fin() && z > body_z {
                        body_z = z;
                    }
                    if z > best_z {
                        let raw_n = p3.sub(c3);
                        // Remove spherical endcap axial bulge on interior torso segments for silky rib-free shading!
                        let n3 = if cap.smooth_cyl {
                            let cyl = raw_n.sub(cap.axis.scale(raw_n.dot(cap.axis)));
                            if cyl.len() > 1e-4 { cyl.normalized() } else { raw_n.normalized() }
                        } else {
                            raw_n.normalized()
                        };
                        // Continuous unclamped spine coordinate along the 3D segment axis prevents
                        // spherical endcap UV stretching (keeps WhaleShark spots perfectly round everywhere!)
                        let t_proj = if cap.part == SharkPart::Torso && cap.inv_world_len > 0.0 {
                            (p3.sub(cap.a).dot(cap.axis) * cap.inv_world_len).clamp(-0.35, 1.35)
                        } else {
                            t_seg
                        };
                        let t_val = (cap.u0 + (cap.u1 - cap.u0) * t_proj).clamp(0.0, 7.0);
                        let cap_up = cap.up0.lerp(cap.up1, t_seg).normalized();
                        let cap_right = cap.right0.lerp(cap.right1, t_seg).normalized();
                        // For offset head/belly/jaw capsules (Classic ventral keel, Orca chin/melon),
                        // measure countershading angle `phi` from the main spine axis!
                        let phi_vec = if cap.part == SharkPart::HeadCap {
                            p3.sub(sample_spine_pos(pose, t_val))
                        } else {
                            n3
                        };
                        best_z = z;
                        best_part = cap.part;
                        best_t = t_val;
                        best_phi = phi_vec.dot(cap_right).atan2(phi_vec.dot(cap_up));
                        best_snout_uv = if cap.part == SharkPart::HeadCap && pose.variant == SharkVariant::WhaleShark {
                            let d_snout = p3.sub(pose.spine[0]);
                            Some((d_snout.dot(head_fwd) * 0.25, d_snout.dot(head_right) * 0.25))
                        } else {
                            None
                        };
                        best_n = n3;
                        best_up = cap_up;
                    }
                }
            }

            // B. Test 3D thin-plate fin triangles
            for tri in &tris {
                if fx < tri.min_x || fx > tri.max_x || fy < tri.min_y || fy > tri.max_y {
                    continue;
                }
                let w0 = ((tri.p1.x - fx) * (tri.p2.y - fy) - (tri.p2.x - fx) * (tri.p1.y - fy)) * tri.inv_area;
                let w1 = ((tri.p2.x - fx) * (tri.p0.y - fy) - (tri.p0.x - fx) * (tri.p2.y - fy)) * tri.inv_area;
                let w2 = 1.0 - w0 - w1;
                // Tiny margin (-0.06) covers the thin-plate bevel thickness around the Bezier fin edges cleanly
                if w0 >= -0.06 && w1 >= -0.06 && w2 >= -0.06 {
                    let cw0 = w0.max(0.0);
                    let cw1 = w1.max(0.0);
                    let cw2 = w2.max(0.0);
                    let inv_sum = 1.0 / (cw0 + cw1 + cw2).max(1e-5);
                    let bw0 = cw0 * inv_sum;
                    let bw1 = cw1 * inv_sum;
                    let bw2 = cw2 * inv_sum;
                    let p3 = tri
                        .v0
                        .scale(bw0)
                        .add(tri.v1.scale(bw1))
                        .add(tri.v2.scale(bw2));
                    let z = p3.dot(cam_f) + tri.thickness * 0.55;
                    if z > best_z {
                        best_z = z;
                        best_part = tri.part;
                        best_uv = (
                            tri.uv0.0 * bw0 + tri.uv1.0 * bw1 + tri.uv2.0 * bw2,
                            tri.uv0.1 * bw0 + tri.uv1.1 * bw1 + tri.uv2.1 * bw2,
                        );
                        best_n = tri.normal;
                        best_up = tri.up_ref;
                        best_fin_edge = w0.min(w1).min(w2);
                    }
                }
            }

            // C. Fallback for rare 1–2 px Marching Squares bevel fringe pixels outside every primitive
            if best_z == f32::NEG_INFINITY {
                let mut best_d = f32::INFINITY;
                for cap in &caps {
                    let t_seg = if cap.inv_len2 > 0.0 {
                        (((fx - cap.pa.x) * cap.abx + (fy - cap.pa.y) * cap.aby) * cap.inv_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cx = cap.pa.x + cap.abx * t_seg;
                    let cy = cap.pa.y + cap.aby * t_seg;
                    let r = lerp(cap.ra, cap.rb, t_seg);
                    let du = (fx - cx) * inv_s;
                    let dv = -(fy - cy) * inv_s;
                    let d = du.hypot(dv) - r;
                    if d < best_d {
                        best_d = d;
                        let n3 = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                        let p3 = cap.a.lerp(cap.b, t_seg).add(cam_r.scale(du)).add(cam_u.scale(dv));
                        let t_proj = if cap.part == SharkPart::Torso && cap.inv_world_len > 0.0 {
                            (p3.sub(cap.a).dot(cap.axis) * cap.inv_world_len).clamp(-0.35, 1.35)
                        } else {
                            t_seg
                        };
                        let t_val = (cap.u0 + (cap.u1 - cap.u0) * t_proj).clamp(0.0, 7.0);
                        let cap_up = cap.up0.lerp(cap.up1, t_seg).normalized();
                        let cap_right = cap.right0.lerp(cap.right1, t_seg).normalized();
                        let phi_vec = if cap.part == SharkPart::HeadCap {
                            p3.sub(sample_spine_pos(pose, t_val))
                        } else {
                            n3
                        };
                        best_part = cap.part;
                        best_t = t_val;
                        best_phi = phi_vec.dot(cap_right).atan2(phi_vec.dot(cap_up));
                        best_snout_uv = if cap.part == SharkPart::HeadCap && pose.variant == SharkVariant::WhaleShark {
                            let d_snout = p3.sub(pose.spine[0]);
                            Some((d_snout.dot(head_fwd) * 0.25, d_snout.dot(head_right) * 0.25))
                        } else {
                            None
                        };
                        best_n = n3;
                        best_up = cap_up;
                    }
                }
                // Check if closer to any fin triangle AABB center (thin curved fin tips!)
                for tri in &tris {
                    let dx = (tri.min_x - fx).max(fx - tri.max_x).max(0.0) * inv_s;
                    let dy = (tri.min_y - fy).max(fy - tri.max_y).max(0.0) * inv_s;
                    let d = dx.hypot(dy);
                    if d < best_d {
                        best_d = d;
                        best_part = tri.part;
                        best_uv = (0.5, 0.5);
                        best_n = tri.normal;
                        best_up = tri.up_ref;
                    }
                }
            }

            let mut rgb = shade_shark_hit(
                pose,
                pal,
                best_part,
                best_t,
                best_phi,
                best_uv,
                best_snout_uv,
                best_n,
                best_up,
                light_dir,
            );

            // Subtle crisp internal depth-crease rim where a foreground pectoral/dorsal fin overlaps the torso!
            if best_part == SharkPart::PecFin
                && body_z > f32::NEG_INFINITY
                && best_z > body_z + 1.0
                && best_fin_edge < 0.08
            {
                let crease = (1.0 - smoothstep(-0.04, 0.08, best_fin_edge)) * 0.55;
                rgb = mix3(rgb, ink_rgb, crease);
            }

            let fin_occludes_face = best_part.is_fin() && body_z > f32::NEG_INFINITY && best_z > body_z;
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
                    if fin_occludes_face {
                        if let Some(ref mut fmd) = face_mask_data {
                            fmd[idx] = 0;
                        }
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

    // Subtle safety check: ensure head_right is referenced cleanly without dead-code warning
    let _ = head_right;
    face_mask
}

/// Draws subtle internal depth crease rim separating the foreground pectoral fin root from the torso.
pub(super) fn draw_fin_depth_rims(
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

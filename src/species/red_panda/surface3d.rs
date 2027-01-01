//! True 3D Per-Pixel Z-Buffer Surface Shader for NyanTouch's Red Panda.
//! Resolves exact per-pixel 3D depth occlusion across the head, white-rimmed ears,
//! russet torso & espresso belly, 4 articulated espresso legs, and 14-segment plush ringed tail,
//! eliminating 2D part-sorting seams during curled sleep, standing threat, and tumbling rolls.

use tiny_skia::{Mask, Pixmap};

use crate::math::{lerp, project, smoothstep, Vec2, Vec3, ELEVATION_RAD};

use super::render::tail_radius_at;
use super::RedPandaRigPose;

const FUR_RUSSET: [f32; 3] = [206.0, 88.0, 40.0];
const FUR_LIGHT: [f32; 3] = [224.0, 112.0, 56.0];
const FUR_DEEP: [f32; 3] = [152.0, 52.0, 24.0];
const ESPRESSO: [f32; 3] = [35.0, 27.0, 26.0];
const ESPRESSO_SOFT: [f32; 3] = [58.0, 45.0, 42.0];
const CREAM_RING: [f32; 3] = [244.0, 223.0, 190.0];
const CREAM_SHADE: [f32; 3] = [222.0, 192.0, 152.0];
const WHITE_FACE: [f32; 3] = [252.0, 248.0, 242.0];
const EAR_INNER: [f32; 3] = [64.0, 38.0, 32.0];
const INK_RIM: [f32; 3] = [36.0, 25.0, 22.0];

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RpPart {
    Head,
    Ear,
    Torso,
    Leg(u8),
    Tail,
}

impl RpPart {
    #[inline]
    fn group_id(self) -> u8 {
        match self {
            RpPart::Head | RpPart::Ear => 0,
            RpPart::Torso => 1,
            RpPart::Leg(i) => 2 + i,
            RpPart::Tail => 6,
        }
    }
}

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
    axis: Vec3,
    inv_world_len: f32,
    u0: f32,
    u1: f32,
    part: RpPart,
    z_bias: f32,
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
        part: RpPart,
        z_bias: f32,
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
            axis,
            inv_world_len: if world_len > 1e-4 { 1.0 / world_len } else { 0.0 },
            u0,
            u1,
            part,
            z_bias,
        }
    }
}

/// Evaluates final 3D shaded RGB for a winning Red Panda surface hit.
#[allow(clippy::too_many_arguments)]
fn shade_red_panda_hit(
    pose: &RedPandaRigPose,
    part: RpPart,
    u: f32,
    normal: Vec3,
    body_fwd: Vec3,
    head_facing: f32,
    light_dir: Vec3,
    cam_f: Vec3,
) -> [f32; 3] {
    let ndl = normal.dot(light_dir);
    let mut rgb = match part {
        RpPart::Head => {
            // Rich russet-cinnamon dome with warm crown highlight & soft nape shade on rear views
            let crown_w = smoothstep(0.18, 0.85, normal.y) * smoothstep(-0.1, 0.65, ndl);
            let mut col = mix3(FUR_RUSSET, FUR_LIGHT, crown_w * 0.62);
            let nape_w = smoothstep(0.05, -0.45, head_facing) * smoothstep(0.05, -0.65, normal.y);
            col = mix3(col, FUR_DEEP, nape_w * 0.55);
            col
        }
        RpPart::Ear => {
            // Iconic white-rimmed fluffy red panda ears:
            // russet lower base (`u < 0.36`), crisp thin white outer edge rim, espresso back / warm cocoa front hollow!
            let base_w = 1.0 - smoothstep(0.18, 0.44, u);
            let edge_rim = smoothstep(0.54, 0.18, normal.dot(cam_f));
            let upper_fade = smoothstep(0.26, 0.56, u);
            let white_w = (edge_rim * upper_fade).clamp(0.0, 1.0);
            let center_col = if head_facing < 0.18 {
                ESPRESSO
            } else {
                // Warm cocoa inner hollow with soft white tuft near lower-mid ear
                let tuft = (1.0 - smoothstep(0.0, 0.22, (u - 0.42).abs())) * smoothstep(0.62, 0.92, normal.dot(cam_f));
                mix3(EAR_INNER, WHITE_FACE, tuft * 0.60)
            };
            let ear_col = mix3(center_col, WHITE_FACE, white_w);
            mix3(ear_col, FUR_RUSSET, base_w)
        }
        RpPart::Torso => {
            // True 3D ventral espresso belly vs russet back:
            // Quadruped: belly points downward (`-Y`); Standing Threat: chest/belly faces forward (`+body_fwd`)!
            let ventral_dir = Vec3::new(0.0, -1.0, 0.0)
                .lerp(body_fwd.scale(0.88).add(Vec3::new(0.0, -0.45, 0.0)), pose.threat_blend)
                .normalized();
            let v_dot = normal.dot(ventral_dir);
            // Curled sleep exposes mostly the warm russet back on the rear torso
            let sleep_suppress = if pose.sleep_blend > 0.55 {
                (1.0 - smoothstep(0.55, 0.85, pose.sleep_blend)) * smoothstep(0.25, 0.65, u)
                    + smoothstep(0.55, 0.85, pose.sleep_blend) * smoothstep(0.58, 0.88, u)
            } else {
                1.0
            };
            let belly_thresh = lerp(0.18, 0.06, pose.threat_blend);
            let belly_w = smoothstep(belly_thresh - 0.12, belly_thresh + 0.14, v_dot) * sleep_suppress;

            let dorsal_hi = smoothstep(0.25, 0.88, normal.y) * smoothstep(-0.1, 0.65, ndl);
            let back_col = mix3(FUR_RUSSET, FUR_LIGHT, dorsal_hi * 0.58);
            let belly_col = mix3(ESPRESSO, ESPRESSO_SOFT, smoothstep(-0.1, 0.72, ndl) * 0.62);
            mix3(back_col, belly_col, belly_w)
        }
        RpPart::Leg(_) => {
            mix3(ESPRESSO, ESPRESSO_SOFT, smoothstep(-0.15, 0.78, ndl) * 0.68)
        }
        RpPart::Tail => {
            // Iconic plush alternating russet-orange & warm cream rings + bold dark espresso tip (`u > 0.835`)!
            // Driven continuously by 3D arc-length `u` (`0.0..=1.0`) across all 14 tail nodes!
            let tip_w = smoothstep(0.815, 0.855, u);
            // Rings between `u = 0.15..0.82` (5 lush warm cream bands alternating with russet)
            let ring_coord = (u - 0.14) * 13.5; // ~5 cream peaks across 0.14..0.82
            let band_wave = (ring_coord * std::f32::consts::PI).sin();
            let cream_w = smoothstep(-0.18, 0.22, band_wave)
                * smoothstep(0.11, 0.18, u)
                * (1.0 - tip_w);

            let shade_w = smoothstep(0.18, -0.58, normal.y);
            let russet_c = mix3(FUR_RUSSET, FUR_DEEP, shade_w * 0.72);
            let cream_c = mix3(CREAM_RING, CREAM_SHADE, shade_w * 0.72);
            let banded = mix3(russet_c, cream_c, cream_w);
            let tip_c = mix3(ESPRESSO, ESPRESSO_SOFT, smoothstep(0.0, 0.75, ndl) * 0.50);
            mix3(banded, tip_c, tip_w)
        }
    };

    // Subtle crisp 3D volume lighting matching NyanTouch's bright die-cut sticker aesthetic
    let light_mul = (0.93 + 0.11 * ndl).clamp(0.85, 1.05);
    rgb[0] = (rgb[0] * light_mul).clamp(0.0, 255.0);
    rgb[1] = (rgb[1] * light_mul).clamp(0.0, 255.0);
    rgb[2] = (rgb[2] * light_mul).clamp(0.0, 255.0);
    rgb
}

/// Paints the Red Panda's entire 3D body, ears, espresso legs, and ringed tail via a true per-pixel
/// 3D Z-Buffer inside `body_mask`.
///
/// Returns `(head_mask, front_paws_mask)` so facial markings/eyes and Standing Threat paw pads
/// are pixel-perfectly occluded by foreground tail curls, raised paws, or head!
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_red_panda_surface_3d(
    pixmap: &mut Pixmap,
    pose: &RedPandaRigPose,
    cheek_l_w: Vec3,
    cheek_r_w: Vec3,
    origin: Vec2,
    s: f32,
    body_mask: &Mask,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
) -> (Option<Mask>, Option<Mask>) {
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

    let body_fwd = Vec3::new(pose.body_yaw.cos(), 0.0, pose.body_yaw.sin());
    let head_fwd = Vec3::new(1.0, 0.0, 0.0)
        .rotate_z(pose.head_pitch)
        .rotate_x(pose.head_roll)
        .rotate_y(pose.head_yaw);
    let head_facing = head_fwd.dot(cam_f);

    // Precompute exact 3D head ellipsoid ray constants
    let head_p = project(pose.head, origin, s);
    let hrx = pose.head_rx.max(1.0);
    let hry = pose.head_ry.max(1.0);
    let inv_hrx = 1.0 / hrx;
    let inv_hry = 1.0 / hry;
    let head_min_x = head_p.x - hrx * s - 1.5;
    let head_max_x = head_p.x + hrx * s + 1.5;
    let head_min_y = head_p.y - hry * s - 1.5;
    let head_max_y = head_p.y + hry * s + 1.5;
    // Camera ray in head-scaled ellipsoid space (`rx, ry, rx`)
    let hs_d = Vec3::new(cam_f.x * inv_hrx, cam_f.y * inv_hry, cam_f.z * inv_hrx);
    let h_a = hs_d.dot(hs_d);
    let h_inv_a = 1.0 / h_a.max(1e-6);

    // Build all 3D capsule primitives: cheeks, ears, 4 torso segments, 4 legs, 13 tail segments
    let mut caps: Vec<Cap3D> = Vec::with_capacity(42);

    // Cheek puff spheres (part of Head group, slight +0.4 bias so cheeks sit cleanly in front of neck)
    caps.push(Cap3D::new(cheek_l_w, cheek_l_w, 7.4, 7.4, 0.0, 0.0, RpPart::Head, 0.4, origin, s));
    caps.push(Cap3D::new(cheek_r_w, cheek_r_w, 7.4, 7.4, 0.0, 0.0, RpPart::Head, 0.4, origin, s));

    // Ears (slight -0.6 bias relative to head dome so ears grow cleanly behind face cheeks!)
    for ear in [&pose.ear_l, &pose.ear_r] {
        caps.push(Cap3D::new(
            ear[0],
            ear[1],
            pose.ear_radii[0],
            pose.ear_radii[1],
            0.0,
            0.55,
            RpPart::Ear,
            -0.6,
            origin,
            s,
        ));
        caps.push(Cap3D::new(
            ear[1],
            ear[2],
            pose.ear_radii[1],
            pose.ear_radii[2],
            0.55,
            1.0,
            RpPart::Ear,
            -0.6,
            origin,
            s,
        ));
    }

    // 4 Torso spine segments
    for i in 0..pose.spine.len() - 1 {
        caps.push(Cap3D::new(
            pose.spine[i],
            pose.spine[i + 1],
            pose.spine_radii[i],
            pose.spine_radii[i + 1],
            i as f32 / 4.0,
            (i + 1) as f32 / 4.0,
            RpPart::Torso,
            0.0,
            origin,
            s,
        ));
    }

    // 4 Articulated espresso legs (front legs 0..2 get +0.45 bias when raised in Standing Threat!)
    for (li, leg) in pose.legs.iter().enumerate() {
        let r = leg.radius;
        let tip_r = r * (0.94 + leg.pad_spread * 0.24);
        let part = RpPart::Leg(li as u8);
        let bias = if li < 2 && pose.threat_blend > 0.3 { 0.45 } else { 0.1 };
        if let Some(hk) = leg.hock {
            caps.push(Cap3D::new(leg.shoulder, leg.knee, r * 1.18, r * 1.02, 0.0, 0.3, part, bias, origin, s));
            caps.push(Cap3D::new(leg.knee, hk, r * 0.96, r * 0.88, 0.3, 0.6, part, bias, origin, s));
            caps.push(Cap3D::new(hk, leg.paw, r * 0.88, r * 0.94, 0.6, 0.85, part, bias, origin, s));
            caps.push(Cap3D::new(leg.paw, leg.paw_tip, r * 0.96, tip_r, 0.85, 1.0, part, bias, origin, s));
        } else {
            caps.push(Cap3D::new(leg.shoulder, leg.knee, r * 1.08, r * 0.96, 0.0, 0.4, part, bias, origin, s));
            caps.push(Cap3D::new(leg.knee, leg.paw, r * 0.96, r * 0.94, 0.4, 0.8, part, bias, origin, s));
            caps.push(Cap3D::new(leg.paw, leg.paw_tip, r * 0.96, tip_r, 0.8, 1.0, part, bias, origin, s));
        }
    }

    // 13 Plush ringed tail segments (gentle +1.2 sleep wrap bias on distal segments curled in front!)
    for i in 0..pose.tail.len() - 1 {
        let f0 = i as f32 / 13.0;
        let f1 = (i + 1) as f32 / 13.0;
        let sleep_bias = if pose.sleep_blend > 0.5 && i >= 3 { 1.4 } else { 0.15 };
        caps.push(Cap3D::new(
            pose.tail[i],
            pose.tail[i + 1],
            tail_radius_at(f0, 1.0),
            tail_radius_at(f1, 1.0),
            f0,
            f1,
            RpPart::Tail,
            sleep_bias,
            origin,
            s,
        ));
    }

    let mut head_mask = Mask::new(pixmap.width(), pixmap.height());
    let mut front_paws_mask = Mask::new(pixmap.width(), pixmap.height());
    let mask_data = body_mask.data();
    let pixels = pixmap.data_mut();
    let mut head_mask_data = head_mask.as_mut().map(|m| m.data_mut());
    let mut paws_mask_data = front_paws_mask.as_mut().map(|m| m.data_mut());

    let stride: usize = if s > 2.2 { 2 } else { 1 };
    let half_stride = stride as f32 * 0.5;

    let mut py = y0;
    while py < y1 {
        let by_end = (py + stride).min(y1);
        let fy = py as f32 + half_stride;
        let mut px = x0;
        while px < x1 {
            let bx_end = (px + stride).min(x1);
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

            // Track winning Z hit + closest rival group Z (for crisp 3D depth separation rim!)
            let mut best_z = f32::NEG_INFINITY;
            let mut best_part = RpPart::Torso;
            let mut best_u = 0.0_f32;
            let mut best_n = cam_f;
            let mut best_edge = 1.0_f32; // normalized interior depth (`0` at rim .. `1` at center)
            let mut second_group_z = f32::NEG_INFINITY;

            // A. Test exact 3D Head Ellipsoid
            if fx >= head_min_x && fx <= head_max_x && fy >= head_min_y && fy <= head_max_y {
                let du = (fx - head_p.x) * inv_s;
                let dv = -(fy - head_p.y) * inv_s;
                let ro = cam_r.scale(du).add(cam_u.scale(dv));
                let s_ro = Vec3::new(ro.x * inv_hrx, ro.y * inv_hry, ro.z * inv_hrx);
                let hb = s_ro.dot(hs_d);
                let hc = s_ro.dot(s_ro) - 1.0;
                let disc = hb * hb - h_a * hc;
                if disc >= 0.0 {
                    // Nearest front-surface intersection (largest `+t` along `cam_f`)
                    let t_hit = (-hb + disc.sqrt()) * h_inv_a;
                    let p_rel = ro.add(cam_f.scale(t_hit));
                    let p3 = pose.head.add(p_rel);
                    let z = p3.dot(cam_f) + 0.55;
                    let n3 = Vec3::new(
                        p_rel.x * inv_hrx * inv_hrx,
                        p_rel.y * inv_hry * inv_hry,
                        p_rel.z * inv_hrx * inv_hrx,
                    )
                    .normalized();
                    best_z = z;
                    best_part = RpPart::Head;
                    best_u = 0.0;
                    best_n = n3;
                    best_edge = (disc.sqrt() / h_a.max(1e-4)).clamp(0.0, 1.0);
                }
            }

            // B. Test all 3D capsules (cheeks, ears, torso, legs, 13 ringed tail segments)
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
                    let z = p3.dot(cam_f) + cap.z_bias;

                    if z > best_z {
                        if best_z > f32::NEG_INFINITY && cap.part.group_id() != best_part.group_id() {
                            second_group_z = second_group_z.max(best_z);
                        }
                        let raw_n = p3.sub(c3);
                        let n3 = if matches!(cap.part, RpPart::Tail | RpPart::Torso) {
                            let cyl = raw_n.sub(cap.axis.scale(raw_n.dot(cap.axis)));
                            if cyl.len() > 1e-4 { cyl.normalized() } else { raw_n.normalized() }
                        } else {
                            raw_n.normalized()
                        };
                        let t_proj = if cap.part == RpPart::Tail && cap.inv_world_len > 0.0 {
                            (p3.sub(cap.a).dot(cap.axis) * cap.inv_world_len).clamp(-0.25, 1.25)
                        } else {
                            t_seg
                        };
                        best_z = z;
                        best_part = cap.part;
                        best_u = (cap.u0 + (cap.u1 - cap.u0) * t_proj).clamp(0.0, 1.0);
                        best_n = n3;
                        best_edge = (dz / r.max(1.0)).clamp(0.0, 1.0);
                    } else if cap.part.group_id() != best_part.group_id() {
                        second_group_z = second_group_z.max(z);
                    }
                }
            }

            // C. Fallback for rare 1–2 px SDF border fringe pixels
            if best_z == f32::NEG_INFINITY {
                let du_h = (fx - head_p.x) * inv_s * inv_hrx;
                let dv_h = -(fy - head_p.y) * inv_s * inv_hry;
                let mut best_d = (du_h.hypot(dv_h) - 1.0) * hrx;
                best_part = RpPart::Head;
                best_n = cam_r.scale(du_h).add(cam_u.scale(dv_h)).normalized();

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
                        best_part = cap.part;
                        best_u = lerp(cap.u0, cap.u1, t_seg);
                        best_n = cam_r.scale(du).add(cam_u.scale(dv)).normalized();
                    }
                }
            }

            let mut rgb = shade_red_panda_hit(
                pose,
                best_part,
                best_u,
                best_n,
                body_fwd,
                head_facing,
                light_dir,
                cam_f,
            );

            // Subtle crisp sticker-style internal depth-separation rim when a foreground group
            // (e.g. curled ringed tail, head over chest, raised front paw) clearly overlaps a deeper group!
            if second_group_z > f32::NEG_INFINITY
                && (best_z - second_group_z) > 2.8
                && best_edge < 0.34
            {
                let rim_w = (1.0 - smoothstep(0.08, 0.34, best_edge)) * 0.42;
                rgb = mix3(rgb, INK_RIM, rim_w);
            }

            let is_head = best_part == RpPart::Head;
            let is_front_paw = matches!(best_part, RpPart::Leg(0) | RpPart::Leg(1));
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
                    if is_head {
                        if let Some(ref mut hmd) = head_mask_data {
                            hmd[idx] = ma;
                        }
                    }
                    if is_front_paw {
                        if let Some(ref mut pmd) = paws_mask_data {
                            pmd[idx] = ma;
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

    (head_mask, front_paws_mask)
}

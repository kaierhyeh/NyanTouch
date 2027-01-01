mod face;
mod fx;
mod surface3d;

use std::cell::RefCell;

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::math::{lerp, project, smoothstep, Projected, Vec2, Vec3, ELEVATION_RAD};
use crate::render::sdf::{
    fill_circle, fill_ellipse_rot, marching_squares_path, smin, stroke_ellipse_rot,
    stroke_quad_masked, SplineFinPrim, TaperCapsule,
};
use crate::render::shadow::{draw_dynamic_planar_shadow, project_to_floor};

thread_local! {
    static SHARK_SDF_FIELDS: RefCell<(Vec<f32>, Vec<f32>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

use self::face::draw_shark_face_and_gills;
use self::fx::{draw_shark_bones_overlay, draw_shark_fx, draw_water_ripples, draw_waterline_foam};
use self::surface3d::{draw_fin_depth_rims, paint_shark_surface_3d};
use super::{SharkRigPose, SharkVariant};

/// Shark signature color palette: crisp die-cut sticker contrast on BOTH white & dark desktops.
pub(super) struct SharkPalette {
    pub dorsal: Color,
    pub dorsal_deep: Color,
    pub dorsal_hi: Color,
    pub belly: Color,
    pub belly_shade: Color,
    pub ink: Color,
    pub sticker: Color,
    #[allow(dead_code)]
    pub gill: Color,
    pub eye_dark: Color,
    pub eye_stroke: Color,
    pub blush: Color,
    pub mouth_dark: Color,
    pub tongue: Color,
    pub teeth: Color,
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
                // Cool slate-grey dorsal coat & crisp white belly (Images #5 & #7)
                dorsal: Color::from_rgba8(108, 128, 144, 255),
                dorsal_deep: Color::from_rgba8(82, 102, 118, 255),
                dorsal_hi: Color::from_rgba8(136, 158, 174, 255),
                belly: Color::from_rgba8(248, 250, 252, 255),
                belly_shade: Color::from_rgba8(224, 230, 236, 255),
                ink: Color::from_rgba8(32, 44, 54, 255),
                sticker: Color::from_rgba8(250, 251, 252, 255),
                gill: Color::from_rgba8(54, 72, 86, 220),
                eye_dark: Color::from_rgba8(20, 26, 34, 255),
                eye_stroke: Color::from_rgba8(20, 26, 34, 255),
                blush: Color::from_rgba8(244, 148, 158, 165),
                mouth_dark: Color::from_rgba8(152, 38, 60, 255),
                tongue: Color::from_rgba8(242, 132, 152, 255),
                teeth: Color::from_rgba8(255, 255, 255, 255),
            },
            SharkVariant::WhaleShark => Self {
                // Deep charcoal-slate blue dorsal coat for maximum starry polka-dot pop (Image #9!)
                dorsal: Color::from_rgba8(44, 66, 90, 255),
                dorsal_deep: Color::from_rgba8(30, 48, 68, 255),
                dorsal_hi: Color::from_rgba8(64, 92, 122, 255),
                // Snowy belly (#F5F8FB)
                belly: Color::from_rgba8(245, 248, 251, 255),
                belly_shade: Color::from_rgba8(221, 230, 240, 255),
                ink: Color::from_rgba8(20, 33, 48, 255),
                sticker: Color::from_rgba8(250, 251, 252, 255),
                gill: Color::from_rgba8(28, 48, 70, 220),
                eye_dark: Color::from_rgba8(16, 24, 34, 255),
                eye_stroke: Color::from_rgba8(16, 24, 34, 255),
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
pub(super) fn rgba_clamped(r: f32, g: f32, b: f32, a: f32) -> Color {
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

pub(super) fn view_dir() -> Vec3 {
    Vec3::new(0.0, ELEVATION_RAD.sin(), ELEVATION_RAD.cos())
}

/// Projects the 3D shark skeleton onto floor XZ capsules and draws the shared dynamic planar shadow.
/// Smoothly fades out and skips all 6 shadow bands once submerged underwater (`pose.submerge >= 0.88`).
fn draw_shark_dynamic_shadow(pixmap: &mut Pixmap, pose: &SharkRigPose, origin: Vec2, s: f32) {
    let sub_fade = 1.0 - smoothstep(0.20, 0.88, pose.submerge);
    if sub_fade <= 0.01 {
        return;
    }
    let mut caps: Vec<TaperCapsule> = Vec::with_capacity(26);

    for i in 0..pose.spine_smooth.len() - 1 {
        let (ax, az, ha) = project_to_floor(pose.spine_smooth[i]);
        let (bx, bz, hb) = project_to_floor(pose.spine_smooth[i + 1]);
        let att_a = 1.0 / (1.0 + ha * 0.012);
        let att_b = 1.0 / (1.0 + hb * 0.012);
        caps.push(TaperCapsule {
            ax,
            ay: az,
            ra: pose.spine_smooth_radii[i] * 0.98 * att_a,
            bx,
            by: bz,
            rb: pose.spine_smooth_radii[i + 1] * 0.98 * att_b,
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

    draw_dynamic_planar_shadow(pixmap, &caps, &[], origin, s, pose.shadow_scale * sub_fade);
}

/// Renders the 2.5D die-cut sticker Shark onto `pixmap` (320×320 canvas convention).
pub fn render_shark(pixmap: &mut Pixmap, pose: &SharkRigPose, scale: f32, show_bones: bool) {
    pixmap.fill(Color::TRANSPARENT);

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    // Calibrate Whale Shark default (100% = SCALE_LARGE 1.28) to the majestic 1.70 visual presence!
    let variant_scale = if pose.variant == SharkVariant::WhaleShark {
        1.70 / 1.28
    } else {
        1.0
    };
    let s = scale * 1.15 * variant_scale * pose.breach_scale.clamp(0.85, 1.45);
    let origin = Vec2::new(w * 0.5, h * 0.64);
    let pal = SharkPalette::for_variant(pose.variant);

    let proj = |p: Vec3| project(p, origin, s);

    // 1. Dynamic 3D planar ground shadow + concentric water ripple rings when dorsal-cruising!
    draw_shark_dynamic_shadow(pixmap, pose, origin, s);
    draw_water_ripples(pixmap, pose, origin, s);

    // 2. Project 3D skeleton into screen-space SDF primitives (15-joint articulated spine for kink-free curved turns!)
    let spine_p: Vec<Projected> = pose.spine.iter().map(|&p| proj(p)).collect();
    let smooth_p: Vec<Projected> = pose.spine_smooth.iter().map(|&p| proj(p)).collect();
    let dorsal_p: Vec<Projected> = pose.dorsal.iter().map(|&p| proj(p)).collect();
    let pec_l_p: Vec<Projected> = pose.pec_l.iter().map(|&p| proj(p)).collect();
    let pec_r_p: Vec<Projected> = pose.pec_r.iter().map(|&p| proj(p)).collect();
    let pel_l_p: Vec<Projected> = pose.pelvic_l.iter().map(|&p| proj(p)).collect();
    let pel_r_p: Vec<Projected> = pose.pelvic_r.iter().map(|&p| proj(p)).collect();
    let caudal_p: Vec<Projected> = pose.caudal.iter().map(|&p| proj(p)).collect();

    let mut torso_caps: Vec<TaperCapsule> = Vec::with_capacity(14);
    for i in 0..smooth_p.len() - 1 {
        torso_caps.push(TaperCapsule {
            ax: smooth_p[i].x,
            ay: smooth_p[i].y,
            ra: pose.spine_smooth_radii[i] * s,
            bx: smooth_p[i + 1].x,
            by: smooth_p[i + 1].y,
            rb: pose.spine_smooth_radii[i + 1] * s,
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

    // 2D Bezier Spline-Swept Thin-Plate SDFs with smoothly tapered thickness for ALL fins!
    // Eliminates bloated capsule kinks & pillow seams while keeping crisp hydrodynamic blade edges.
    let p2 = |p: Projected| (p.x, p.y);
    let lerp2 = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);

    let dorsal_tip_r = match pose.variant {
        SharkVariant::Orca => 1.15 * s,
        SharkVariant::Classic => 1.05 * s, // slightly blunted Great White apex (bottom-left silhouette!)
        _ => 0.58 * s,
    };
    let dorsal_root_r = if pose.variant == SharkVariant::Classic { 2.05 * s } else { 1.65 * s };
    let d_lead_c = lerp2(lerp2(p2(dorsal_p[0]), p2(dorsal_p[2]), 0.50), p2(dorsal_p[1]), 0.78);
    let d_trail_c = lerp2(
        lerp2(p2(dorsal_p[4]), p2(dorsal_p[2]), 0.50),
        p2(dorsal_p[3]),
        if pose.variant == SharkVariant::Classic { 0.88 } else { 0.78 },
    );
    let dorsal_fin = SplineFinPrim::new(
        p2(dorsal_p[0]),
        d_lead_c,
        p2(dorsal_p[2]),
        d_trail_c,
        p2(dorsal_p[4]),
        dorsal_root_r,
        dorsal_tip_r,
    );

    let mut spline_fins: Vec<SplineFinPrim> = Vec::with_capacity(6);
    let pec_tip_r = match pose.variant {
        SharkVariant::Orca => 2.35 * s,
        SharkVariant::Classic => 0.82 * s,
        _ => 0.62 * s,
    };
    let pec_root_r = match pose.variant {
        SharkVariant::Orca => 2.60 * s,
        SharkVariant::Classic => 2.15 * s,
        _ => 1.55 * s,
    };
    for pec in [&pec_l_p, &pec_r_p] {
        let p0 = p2(pec[0]);
        let p1 = p2(pec[1]);
        let p2_tip = p2(pec[2]);
        let p3 = p2(pec[3]);
        let p_trail = lerp2(lerp2(p2_tip, p3, 0.52), p1, 0.28);
        spline_fins.push(SplineFinPrim::new(p0, p1, p2_tip, p_trail, p3, pec_root_r, pec_tip_r));
    }

    let mut pelvic_caps: Vec<TaperCapsule> = Vec::with_capacity(4);
    for pel in [&pel_l_p, &pel_r_p] {
        pelvic_caps.push(TaperCapsule {
            ax: pel[0].x,
            ay: pel[0].y,
            ra: pose.pelvic_radii[0] * s,
            bx: pel[1].x,
            by: pel[1].y,
            rb: pose.pelvic_radii[1] * s,
        });
    }
    // Iconic small second dorsal fin & matching small anal fin ahead of the peduncle (bottom-left silhouette!)
    if pose.variant == SharkVariant::Classic {
        let up_5 = Vec3::new(0.0, 1.0, 0.0)
            .rotate_x(pose.spine_rolls[5])
            .rotate_z(pose.pitch)
            .rotate_y(pose.yaw);
        let fwd_5 = Vec3::new(1.0, 0.0, 0.0)
            .rotate_x(pose.spine_rolls[5])
            .rotate_z(pose.pitch)
            .rotate_y(pose.yaw);
        let d2_anchor = pose.spine[4].lerp(pose.spine[5], 0.85);
        let d2_r = lerp(pose.spine_radii[4], pose.spine_radii[5], 0.85);
        let d2_root = proj(d2_anchor.add(up_5.scale(d2_r * 0.72)));
        let d2_tip = proj(d2_anchor.add(up_5.scale(d2_r + 3.8)).sub(fwd_5.scale(4.2)));
        pelvic_caps.push(TaperCapsule {
            ax: d2_root.x,
            ay: d2_root.y,
            ra: 1.85 * s,
            bx: d2_tip.x,
            by: d2_tip.y,
            rb: 0.72 * s,
        });

        let a_anchor = pose.spine[5].lerp(pose.spine[6], 0.25);
        let a_r = lerp(pose.spine_radii[5], pose.spine_radii[6], 0.25);
        let a_root = proj(a_anchor.sub(up_5.scale(a_r * 0.72)));
        let a_tip = proj(a_anchor.sub(up_5.scale(a_r + 3.4)).sub(fwd_5.scale(3.6)));
        pelvic_caps.push(TaperCapsule {
            ax: a_root.x,
            ay: a_root.y,
            ra: 1.65 * s,
            bx: a_tip.x,
            by: a_tip.y,
            rb: 0.68 * s,
        });
    }

    // Heterocercal / lunate crescent caudal lobes as Spline-Swept Thin-Plate SDFs!
    let c0 = p2(caudal_p[0]);
    let c1 = p2(caudal_p[1]);
    let c2 = p2(caudal_p[2]);
    let c3 = p2(caudal_p[3]);
    let c4 = p2(caudal_p[4]);
    let c5 = p2(caudal_p[5]);
    let cu_lead = lerp2(lerp2(c0, c2, 0.50), c1, 0.76);
    let cu_trail = lerp2(lerp2(c2, c5, 0.54), c1, 0.28);
    let cl_lead = lerp2(lerp2(c0, c4, 0.50), c3, 0.76);
    let cl_trail = lerp2(lerp2(c4, c5, 0.54), c3, 0.28);
    let caudal_root_u = match pose.variant {
        SharkVariant::Classic => 2.75 * s,
        SharkVariant::Orca => 2.10 * s,
        _ => 1.35 * s,
    };
    let caudal_root_l = match pose.variant {
        SharkVariant::Classic => 2.55 * s,
        SharkVariant::Orca => 2.10 * s,
        _ => 1.30 * s,
    };
    let caudal_tip_r = match pose.variant {
        SharkVariant::Orca => 0.85 * s,
        SharkVariant::Classic => 0.72 * s,
        _ => 0.56 * s,
    };
    let caudal_fins = [
        SplineFinPrim::new(c0, cu_lead, c2, cu_trail, c5, caudal_root_u, caudal_tip_r),
        SplineFinPrim::new(c0, cl_lead, c4, cl_trail, c5, caudal_root_l, caudal_tip_r),
    ];

    // Bounding box across all primitives
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for cap in torso_caps.iter().chain(head_sdf_caps.iter()).chain(pelvic_caps.iter()) {
        min_x = min_x.min(cap.ax - cap.ra).min(cap.bx - cap.rb);
        max_x = max_x.max(cap.ax + cap.ra).max(cap.bx + cap.rb);
        min_y = min_y.min(cap.ay - cap.ra).min(cap.by - cap.rb);
        max_y = max_y.max(cap.ay + cap.ra).max(cap.by + cap.rb);
    }
    for fin in std::iter::once(&dorsal_fin).chain(spline_fins.iter()).chain(caudal_fins.iter()) {
        let (fx0, fx1, fy0, fy1) = fin.bounds();
        min_x = min_x.min(fx0);
        max_x = max_x.max(fx1);
        min_y = min_y.min(fy0);
        max_y = max_y.max(fy1);
    }

    let border = 2.40 * s;
    let pad = border + 10.0 * s;
    let bx0 = (min_x - pad).max(0.0).floor();
    let by0 = (min_y - pad).max(0.0).floor();
    let bx1 = (max_x + pad).min(w).ceil();
    let by1 = (max_y + pad).min(h).ceil();

    // Crisp adaptive grid step (`1.4 px` at normal scale -> razor-smooth blade fin silhouettes!).
    // Accounts for `variant_scale` so WhaleShark uses the exact same relative resolution as the other 3 sharks.
    let eff_scale = scale * variant_scale;
    let step = (1.4 * (eff_scale / 1.45).max(1.0)).clamp(1.4, 12.0);
    let gw = (((bx1 - bx0) / step).ceil() as usize + 2).max(4);
    let gh = (((by1 - by0) / step).ceil() as usize + 2).max(4);

    // Crisp muscular fin-to-body `smin` transitions (~0.04–0.06 normalized to body radius!)
    let k_head = match pose.variant {
        SharkVariant::Hammerhead => 1.45 * s,
        SharkVariant::Classic => 2.55 * s,
        _ => 2.0 * s,
    };
    let k_dorsal = 0.72 * s;
    let k_fin = 0.78 * s;
    let k_caudal = 0.68 * s;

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

    // Precompute exact group AABBs for 100% lossless distance pruning (zero visual difference!)
    let caps_aabb = |caps: &[TaperCapsule]| -> (f32, f32, f32, f32) {
        let mut x0 = f32::INFINITY;
        let mut x1 = f32::NEG_INFINITY;
        let mut y0 = f32::INFINITY;
        let mut y1 = f32::NEG_INFINITY;
        for c in caps {
            x0 = x0.min(c.ax - c.ra).min(c.bx - c.rb);
            x1 = x1.max(c.ax + c.ra).max(c.bx + c.rb);
            y0 = y0.min(c.ay - c.ra).min(c.by - c.rb);
            y1 = y1.max(c.ay + c.ra).max(c.by + c.rb);
        }
        (x0, x1, y0, y1)
    };
    let box_lb = |b: (f32, f32, f32, f32), px: f32, py: f32| -> f32 {
        (b.0 - px).max(px - b.1).max(b.2 - py).max(py - b.3).max(0.0)
    };
    let head_box = caps_aabb(&head_sdf_caps);
    let mut fins_box = caps_aabb(&pelvic_caps);
    for f in &spline_fins {
        let fb = f.bounds();
        fins_box = (
            fins_box.0.min(fb.0),
            fins_box.1.max(fb.1),
            fins_box.2.min(fb.2),
            fins_box.3.max(fb.3),
        );
    }
    let cb0 = caudal_fins[0].bounds();
    let cb1 = caudal_fins[1].bounds();
    let caudal_box = (
        cb0.0.min(cb1.0),
        cb0.1.max(cb1.1),
        cb0.2.min(cb1.2),
        cb0.3.max(cb1.3),
    );
    // Exact safe cutoff: every grid cell touching `iso = border` or `iso = 0.0` gets its exact distance!
    let cutoff = border + step * 2.5 + k_water + k_head;

    // Reusable thread-local SDF buffers (zero per-frame heap allocation)
    let (sub_path, sticker_path, body_path) = SHARK_SDF_FIELDS.with(|cell| {
        let mut guard = cell.borrow_mut();
        let (field, field_full) = &mut *guard;
        field.clear();
        field.resize(gw * gh, 1000.0_f32);
        if use_water_clip {
            field_full.clear();
            field_full.resize(gw * gh, 1000.0_f32);
        }

        for gy in 0..gh {
            let py = by0 + gy as f32 * step;
            let row = gy * gw;
            for gx in 0..gw {
                let px = bx0 + gx as f32 * step;

                let mut d_torso = cutoff;
                for c in &torso_caps {
                    if c.dist_lb(px, py) < d_torso {
                        d_torso = d_torso.min(c.dist(px, py));
                    }
                }

                if !head_sdf_caps.is_empty() && box_lb(head_box, px, py) < d_torso + k_head {
                    let mut d_head = d_torso + k_head;
                    for c in &head_sdf_caps {
                        if c.dist_lb(px, py) < d_head {
                            d_head = d_head.min(c.dist(px, py));
                        }
                    }
                    if d_head < d_torso + k_head {
                        d_torso = smin(d_torso, d_head, k_head);
                    }
                }

                let mut d = d_torso;
                let d_dorsal = dorsal_fin.dist_bounded(px, py, d + k_dorsal);
                if d_dorsal < d + k_dorsal {
                    d = smin(d, d_dorsal, k_dorsal);
                }

                if box_lb(fins_box, px, py) < d + k_fin {
                    let mut d_fins = d + k_fin;
                    for f in &spline_fins {
                        let df = f.dist_bounded(px, py, d_fins);
                        if df < d_fins {
                            d_fins = df;
                        }
                    }
                    for c in &pelvic_caps {
                        if c.dist_lb(px, py) < d_fins {
                            d_fins = d_fins.min(c.dist(px, py));
                        }
                    }
                    if d_fins < d + k_fin {
                        d = smin(d, d_fins, k_fin);
                    }
                }

                if box_lb(caudal_box, px, py) < d + k_caudal {
                    let lim_c = d + k_caudal;
                    let dc0 = caudal_fins[0].dist_bounded(px, py, lim_c);
                    let dc1 = caudal_fins[1].dist_bounded(px, py, dc0.min(lim_c));
                    let d_caudal = dc0.min(dc1);
                    if d_caudal < lim_c {
                        d = smin(d, d_caudal, k_caudal);
                    }
                }

                if use_water_clip {
                    field_full[row + gx] = d;
                    // Gentle water ripple wave along the waterline cut
                    let wave = ((px - origin.x) * 0.11 + pose.fx_phase * 3.2).sin() * 1.1 * s;
                    let d_water = py - (clip_y + wave);
                    d = smax(d, d_water, k_water);
                }

                field[row + gx] = d;
            }
        }

        let sub_path = if use_water_clip && pose.submerge > 0.15 {
            marching_squares_path(field_full, gw, gh, bx0, by0, step, 0.0)
        } else {
            None
        };
        let sticker_path = marching_squares_path(field, gw, gh, bx0, by0, step, border);
        let body_path = marching_squares_path(field, gw, gh, bx0, by0, step, 0.0);
        (sub_path, sticker_path, body_path)
    });

    // Pass 0.5: Faint translucent 3D underwater body silhouette beneath `water_y` when submerged!
    // Gives immediate 3D depth, flexing, and 45° hydrofoil banking cues during FastSwim & DorsalCruise.
    if let Some(sub_path) = sub_path {
        if let Some(mut under_mask) = Mask::new(pixmap.width(), pixmap.height()) {
            let mut wpb = PathBuilder::new();
            let mut started = false;
            let step_x = 8.0_f32;
            let mut x = bx0;
            while x <= bx1 + step_x {
                let wave = ((x - origin.x) * 0.11 + pose.fx_phase * 3.2).sin() * 1.1 * s;
                let wy = (clip_y + wave - 1.2 * s).clamp(0.0, h);
                if !started {
                    wpb.move_to(x, wy);
                    started = true;
                } else {
                    wpb.line_to(x, wy);
                }
                x += step_x;
            }
            wpb.line_to(bx1 + step_x, h);
            wpb.line_to(bx0, h);
            wpb.close();
            if let Some(water_region) = wpb.finish() {
                under_mask.fill_path(&water_region, FillRule::Winding, true, Transform::identity());
                let sub_a = ((pose.submerge - 0.15) / 0.85).clamp(0.0, 1.0);
                // Clearer deep-ocean underwater silhouette during FastSwim (especially while banking turns!)
                // so the curved flexing head, pectorals & tail read vividly beneath the slicing dorsal fin.
                let turn_vis = if pose.is_fast_swim {
                    (pose.roll.abs() / 0.65).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let halo_a = if pose.is_fast_swim {
                    lerp(0.24, 0.34, turn_vis)
                } else {
                    0.17
                };
                let body_a = if pose.is_fast_swim {
                    lerp(0.42, 0.54, turn_vis)
                } else {
                    0.28
                };
                let mut halo_paint = Paint::default();
                halo_paint.set_color(rgba_clamped(0.26, 0.62, 0.84, halo_a * sub_a));
                halo_paint.anti_alias = true;
                let halo_st = Stroke {
                    width: 2.8 * s,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&sub_path, &halo_paint, &halo_st, Transform::identity(), Some(&under_mask));

                let mut sub_paint = Paint::default();
                sub_paint.set_color(rgba_clamped(0.11, 0.27, 0.42, body_a * sub_a));
                sub_paint.anti_alias = true;
                pixmap.fill_path(&sub_path, &sub_paint, FillRule::Winding, Transform::identity(), Some(&under_mask));
            }
        }
    }

    // Pass 1: Crisp pure-white die-cut sticker border (`iso = border`)
    if let Some(sticker_path) = sticker_path {
        let mut paint = Paint::default();
        paint.set_color(pal.sticker);
        paint.anti_alias = true;
        pixmap.fill_path(&sticker_path, &paint, FillRule::Winding, Transform::identity(), None);
    }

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

    // Pass 3: True 3D per-pixel Z-Buffer surface shading (torso, head anatomy, countershading,
    // variant markings & all fins with exact 3D depth occlusion!) + fin-occluded face mask.
    let face_mask = if let Some(ref bm) = body_mask {
        paint_shark_surface_3d(pixmap, pose, &pal, origin, s, bm, bx0, by0, bx1, by1)
    } else {
        None
    };

    // Pass 4: Internal fin depth crease rims
    draw_fin_depth_rims(pixmap, pose, &pal, &spine_p, origin, s, mask_ref);

    // Pass 5: Gill slits, cute sticker eyes, and open-mouth bite clipped by the Z-Buffer face mask!
    let face_mask_ref = face_mask.as_ref().or(mask_ref);
    draw_shark_face_and_gills(pixmap, pose, &pal, origin, s, face_mask_ref);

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

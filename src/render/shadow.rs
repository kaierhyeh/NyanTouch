use std::cell::RefCell;

use tiny_skia::{Color, FillRule, Paint, Pixmap, Transform};

use crate::math::{project, Vec2, Vec3, ELEVATION_RAD};

use super::sdf::{fill_ellipse_rot, marching_squares_path, smin, TaperCapsule};

thread_local! {
    static SHADOW_FIELD: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Subtle overhead-left-front light direction shared by all species for cohesive desktop shadows.
pub(crate) const SHADOW_LIGHT_DX: f32 = 0.25;
pub(crate) const SHADOW_LIGHT_DZ: f32 = 0.14;

/// Projects a 3D world point `(x, y, z)` onto the ground plane (`y = 0`), returning `(floor_x, floor_z, height)`.
#[inline]
pub(crate) fn project_to_floor(p: Vec3) -> (f32, f32, f32) {
    let h = p.y.max(0.0);
    (p.x + h * SHADOW_LIGHT_DX, p.z + h * SHADOW_LIGHT_DZ, h)
}

/// Shared 2.5D multi-layered soft planar shadow renderer usable by EVERY `CompanionSpecies`
/// (Cat, Shark, Red Panda, Round Sparrow, etc.).
///
/// Evaluates a fast coarse world-XZ SDF across `capsules_xz`, extracts 6 smooth concentric penumbra
/// bands (zero overlapping joint dark blotches!), projects them via the 22° isometric transform,
/// and optionally draws crisp contact AO spots under grounded feet (`contact_spots`: `(world_pos, contact_strength)`).
pub(crate) fn draw_dynamic_planar_shadow(
    pixmap: &mut Pixmap,
    capsules_xz: &[TaperCapsule],
    contact_spots: &[(Vec3, f32)],
    origin: Vec2,
    s: f32,
    hop_fade: f32,
) {
    let fade = hop_fade.clamp(0.0, 1.10);
    if capsules_xz.is_empty() || fade <= 0.01 {
        return;
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for c in capsules_xz {
        min_x = min_x.min(c.ax - c.ra).min(c.bx - c.rb);
        max_x = max_x.max(c.ax + c.ra).max(c.bx + c.rb);
        min_z = min_z.min(c.ay - c.ra).min(c.by - c.rb);
        max_z = max_z.max(c.ay + c.ra).max(c.by + c.rb);
    }

    let pad = 22.0_f32;
    let x0 = (min_x - pad).floor();
    let z0 = (min_z - pad).floor();
    let x1 = (max_x + pad).ceil();
    let z1 = (max_z + pad).ceil();

    let step = 3.0_f32;
    let gw = (((x1 - x0) / step).ceil() as usize + 2).max(4);
    let gh = (((z1 - z0) / step).ceil() as usize + 2).max(4);

    let sin_e = ELEVATION_RAD.sin();
    let shadow_xf = Transform::from_scale(s, s * sin_e).post_translate(origin.x, origin.y + 3.2 * s);
    let bands: [(f32, f32); 6] = [
        (13.5, 0.015),
        (9.5, 0.020),
        (6.0, 0.025),
        (3.0, 0.030),
        (0.5, 0.033),
        (-2.2, 0.035),
    ];

    SHADOW_FIELD.with(|cell| {
        let mut field = cell.borrow_mut();
        field.clear();
        field.resize(gw * gh, 1000.0_f32);

        // Lossless exact pruning: `smin(d, c_dist, 6.0) == d` whenever `c_dist >= d + 6.0`!
        for gy in 0..gh {
            let pz = z0 + gy as f32 * step;
            let row = gy * gw;
            for gx in 0..gw {
                let px = x0 + gx as f32 * step;
                let mut d = 1000.0_f32;
                for c in capsules_xz {
                    if c.dist_lb(px, pz) < d + 6.0 {
                        d = smin(d, c.dist(px, pz), 6.0);
                    }
                }
                field[row + gx] = d;
            }
        }

        for &(iso, base_a) in &bands {
            if let Some(path) = marching_squares_path(&field, gw, gh, x0, z0, step, iso) {
                let mut paint = Paint::default();
                let a = (base_a * fade).clamp(0.0, 1.0);
                paint.set_color(Color::from_rgba(0.0, 0.0, 0.0, a).unwrap_or(Color::TRANSPARENT));
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, shadow_xf, None);
            }
        }
    });

    for &(wp, strength) in contact_spots {
        if strength <= 0.01 {
            continue;
        }
        let cp = project(Vec3::new(wp.x, 0.0, wp.z), origin, s);
        let a = (0.075 * strength).clamp(0.0, 1.0);
        fill_ellipse_rot(
            pixmap,
            cp.x,
            cp.y + 2.4 * s,
            5.6 * s,
            2.6 * s,
            0.0,
            Color::from_rgba(0.0, 0.0, 0.0, a).unwrap_or(Color::TRANSPARENT),
            None,
        );
    }
}

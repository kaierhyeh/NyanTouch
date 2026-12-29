use tiny_skia::{
    Color, FillRule, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::render::default_slot_rgb;
use crate::species::appearance::{AppearanceConfig, ColorSlot, EyeFill, EyeShape};
use crate::species::cat::Coat;
use crate::species::shark::SharkVariant;
use crate::species::sparrow::SparrowVariant;
use crate::species::SpeciesKind;

use super::draw::{fill_circle, fill_rrect, stroke_circle, stroke_line, stroke_rrect};

pub(super) fn draw_coat_avatar(pm: &mut Pixmap, cx: f32, cy: f32, coat: Coat, d: f32) {
    // Transparent hollow golden-yellow ring eyes (fur shows cleanly inside!)
    let eye_ring = Color::from_rgba8(242, 192, 54, 255);
    let (fur, border) = match coat {
        Coat::Black => (
            Color::from_rgba8(14, 14, 18, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::Orange => (
            Color::from_rgba8(238, 142, 53, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::Bengal => (
            Color::from_rgba8(226, 166, 78, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::Calico => (
            Color::from_rgba8(250, 248, 244, 255),
            Color::from_rgba8(48, 48, 54, 255),
        ),
        Coat::MaineCoon => (
            Color::from_rgba8(84, 98, 118, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
        Coat::MaineCoonRed => (
            Color::from_rgba8(214, 112, 48, 255),
            Color::from_rgba8(250, 250, 248, 255),
        ),
    };

    let s = d * 1.10;
    let ear_top = if coat.is_maine_coon() { cy - 12.6 * s } else { cy - 10.4 * s };
    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.2 * s, cy - 3.6 * s);
            pb.line_to(cx + side * 8.0 * s, ear_top - pad * 0.4);
            pb.line_to(cx + side * 8.8 * s, cy + 1.4 * s);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(col);
                paint.anti_alias = true;
                if pad > 0.0 {
                    let st = Stroke {
                        width: pad * 2.0,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
                }
                pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    };

    draw_ears(pm, 1.25 * s, border);
    fill_circle(pm, cx, cy + 2.2 * s, 9.8 * s, border, None);

    draw_ears(pm, 0.0, fur);
    fill_circle(pm, cx, cy + 2.2 * s, 8.6 * s, fur, None);

    if coat == Coat::Calico {
        let orange = Color::from_rgba8(236, 152, 62, 255);
        let dark = Color::from_rgba8(48, 46, 52, 255);
        for (side, col) in [(-1.0_f32, orange), (1.0_f32, dark)] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.2 * s, cy - 3.6 * s);
            pb.line_to(cx + side * 8.0 * s, ear_top);
            pb.line_to(cx + side * 8.8 * s, cy + 1.4 * s);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(col);
                pt.anti_alias = true;
                pm.fill_path(&path, &pt, FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    if let Some(head_path) = PathBuilder::from_circle(cx, cy + 2.2 * s, 8.6 * s) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&head_path, FillRule::Winding, true, Transform::identity());
            match coat {
                Coat::Orange => {
                    let st = Color::from_rgba8(186, 90, 24, 255);
                    for dx in [-2.4_f32, 0.0, 2.4] {
                        stroke_line(pm, cx + dx * s, cy - 6.2 * s, cx + dx * 0.7 * s, cy - 2.2 * s, 1.2 * s, st, Some(&mask));
                    }
                }
                Coat::Bengal => {
                    let espresso = Color::from_rgba8(74, 42, 24, 255);
                    let cream = Color::from_rgba8(248, 232, 198, 255);
                    fill_circle(pm, cx, cy + 7.2 * s, 4.6 * s, cream, Some(&mask));
                    for dx in [-2.5_f32, 0.0, 2.5] {
                        stroke_line(pm, cx + dx * s, cy - 6.4 * s, cx + dx * 0.7 * s, cy - 2.2 * s, 1.15 * s, espresso, Some(&mask));
                    }
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 6.5 * s, cy + 4.4 * s, 1.75 * s, espresso, Some(&mask));
                        fill_circle(pm, cx + side * 6.5 * s, cy + 4.4 * s, 0.75 * s, Color::from_rgba8(168, 108, 48, 255), Some(&mask));
                    }
                }
                Coat::Calico => {
                    let orange = Color::from_rgba8(236, 152, 62, 255);
                    let dark = Color::from_rgba8(48, 46, 52, 255);
                    fill_circle(pm, cx - 6.2 * s, cy - 0.8 * s, 5.4 * s, orange, Some(&mask));
                    fill_circle(pm, cx + 6.4 * s, cy + 0.6 * s, 5.0 * s, orange, Some(&mask));
                    fill_circle(pm, cx + 5.2 * s, cy - 3.8 * s, 4.4 * s, dark, Some(&mask));
                }
                Coat::MaineCoon | Coat::MaineCoonRed => {
                    let (st, fluff) = if coat == Coat::MaineCoonRed {
                        (Color::from_rgba8(112, 48, 22, 255), Color::from_rgba8(252, 226, 184, 255))
                    } else {
                        (Color::from_rgba8(36, 44, 58, 255), Color::from_rgba8(184, 194, 210, 255))
                    };
                    fill_circle(pm, cx, cy + 8.6 * s, 5.4 * s, fluff, Some(&mask));
                    for dx in [-2.4_f32, 0.0, 2.4] {
                        stroke_line(pm, cx + dx * s, cy - 6.2 * s, cx + dx * 0.7 * s, cy - 2.2 * s, 1.2 * s, st, Some(&mask));
                    }
                    for side in [-1.0_f32, 1.0] {
                        stroke_line(pm, cx + side * 7.2 * s, ear_top + 2.2 * s, cx + side * 8.2 * s, ear_top - 0.5 * s, 1.6 * s, st, None);
                    }
                }
                _ => {}
            }
        }
    }

    if coat == Coat::MaineCoon {
        stroke_circle(pm, cx, cy + 2.2 * s, 8.6 * s, 1.0 * s, Color::from_rgba8(44, 52, 66, 255));
    }

    for side in [-1.0_f32, 1.0] {
        let ex = cx + side * 3.3 * s;
        let ey = cy + 2.4 * s;
        stroke_circle(pm, ex, ey, 1.95 * s, 1.15 * s, eye_ring);
    }
}

pub(super) fn draw_species_mini_icon(pm: &mut Pixmap, cx: f32, cy: f32, sp: SpeciesKind, d: f32) {
    let s = d * 0.92;
    match sp {
        SpeciesKind::Cat => {
            let fur = Color::from_rgba8(20, 22, 28, 255);
            for side in [-1.0_f32, 1.0] {
                let mut pb = PathBuilder::new();
                pb.move_to(cx + side * 2.0 * s, cy - 2.5 * s);
                pb.line_to(cx + side * 7.2 * s, cy - 9.4 * s);
                pb.line_to(cx + side * 7.8 * s, cy + 0.8 * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    let mut pt = Paint::default();
                    pt.set_color(fur);
                    pt.anti_alias = true;
                    pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                }
            }
            fill_circle(pm, cx, cy + 1.5 * s, 7.6 * s, fur, None);
            for side in [-1.0_f32, 1.0] {
                stroke_circle(pm, cx + side * 2.8 * s, cy + 1.6 * s, 1.6 * s, 1.0 * s, Color::from_rgba8(242, 192, 54, 255));
            }
        }
        SpeciesKind::Shark => {
            let blue = Color::from_rgba8(82, 128, 168, 255);
            let belly = Color::from_rgba8(242, 246, 252, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 4.0 * s, cy - 1.5 * s);
            pb.quad_to(cx - 1.5 * s, cy - 10.5 * s, cx + 4.5 * s, cy - 8.2 * s);
            pb.quad_to(cx + 2.0 * s, cy - 4.5 * s, cx + 4.0 * s, cy - 1.2 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            fill_circle(pm, cx, cy + 1.4 * s, 7.8 * s, blue, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.4 * s, 7.8 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 6.8 * s, 6.2 * s, belly, Some(&mask));
                }
            }
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 3.1 * s, cy + 0.8 * s, 1.45 * s, Color::from_rgba8(20, 24, 34, 255), None);
            }
        }
        SpeciesKind::RedPanda => {
            let fur = Color::from_rgba8(212, 86, 36, 255);
            let cream = Color::from_rgba8(252, 244, 232, 255);
            let dark = Color::from_rgba8(42, 22, 16, 255);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 6.2 * s, cy - 5.2 * s, 3.6 * s, cream, None);
                fill_circle(pm, cx + side * 6.0 * s, cy - 4.8 * s, 2.3 * s, fur, None);
            }
            fill_circle(pm, cx, cy + 1.4 * s, 7.8 * s, fur, None);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.0 * s, cy + 3.2 * s, 3.1 * s, cream, None);
                fill_circle(pm, cx + side * 2.7 * s, cy + 0.6 * s, 1.45 * s, dark, None);
            }
            fill_circle(pm, cx, cy + 3.4 * s, 1.3 * s, dark, None);
        }
        SpeciesKind::Sparrow => {
            let cap = Color::from_rgba8(118, 78, 48, 255);
            let cream = Color::from_rgba8(248, 242, 230, 255);
            let dark = Color::from_rgba8(32, 26, 24, 255);
            let beak = Color::from_rgba8(236, 168, 44, 255);
            fill_circle(pm, cx, cy + 1.2 * s, 8.2 * s, cream, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, 8.2 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy - 5.6 * s, 8.6 * s, cap, Some(&mask));
                }
            }
            stroke_circle(pm, cx, cy + 1.2 * s, 8.2 * s, 1.0 * s, Color::from_rgba8(102, 74, 52, 255));
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.5 * s, cy + 2.4 * s, 1.65 * s, dark, None);
                fill_circle(pm, cx + side * 2.5 * s, cy + 0.2 * s, 1.35 * s, dark, None);
            }
            fill_circle(pm, cx, cy + 2.0 * s, 1.5 * s, beak, None);
        }
    }
}

pub(super) fn draw_shark_variant_avatar(pm: &mut Pixmap, cx: f32, cy: f32, variant: SharkVariant, d: f32) {
    let s = d * 1.16;
    let ink = Color::from_rgba8(26, 36, 48, 255);
    let belly = Color::from_rgba8(248, 250, 253, 255);

    match variant {
        SharkVariant::Classic => {
            let blue = Color::from_rgba8(78, 120, 156, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 3.5 * s, cy - 3.0 * s);
            pb.quad_to(cx - 1.0 * s, cy - 12.0 * s, cx + 4.5 * s, cy - 9.0 * s);
            pb.line_to(cx + 3.5 * s, cy - 2.5 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            let mut bp = PathBuilder::new();
            bp.move_to(cx + 11.2 * s, cy + 2.2 * s);
            bp.quad_to(cx + 2.0 * s, cy - 5.2 * s, cx - 9.5 * s, cy + 1.5 * s);
            bp.quad_to(cx + 0.5 * s, cy + 9.2 * s, cx + 11.2 * s, cy + 2.2 * s);
            bp.close();
            if let Some(p) = bp.finish() {
                let mut pt = Paint::default();
                pt.set_color(blue);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx + 1.0 * s, cy + 9.5 * s, 7.6 * s, belly, Some(&mask));
                }
                let mut ip = Paint::default();
                ip.set_color(ink);
                ip.anti_alias = true;
                pm.stroke_path(&p, &ip, &Stroke { width: 1.0 * s, ..Stroke::default() }, Transform::identity(), None);
            }
            fill_circle(pm, cx + 5.2 * s, cy + 1.4 * s, 1.35 * s, ink, None);
        }
        SharkVariant::Hammerhead => {
            let teal = Color::from_rgba8(90, 124, 142, 255);
            fill_rrect(pm, cx - 11.8 * s, cy - 5.8 * s, 23.6 * s, 6.2 * s, 3.0 * s, teal);
            stroke_rrect(pm, cx - 11.8 * s, cy - 5.8 * s, 23.6 * s, 6.2 * s, 3.0 * s, 1.0 * s, ink);
            fill_rrect(pm, cx - 4.4 * s, cy - 1.0 * s, 8.8 * s, 11.0 * s, 4.2 * s, teal);
            stroke_rrect(pm, cx - 4.4 * s, cy - 1.0 * s, 8.8 * s, 11.0 * s, 4.2 * s, 1.0 * s, ink);
            fill_circle(pm, cx, cy + 5.4 * s, 3.4 * s, belly, None);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 10.4 * s, cy - 2.7 * s, 1.7 * s, ink, None);
                fill_circle(pm, cx + side * 10.7 * s, cy - 3.1 * s, 0.55 * s, Color::WHITE, None);
            }
        }
        SharkVariant::WhaleShark => {
            let navy = Color::from_rgba8(58, 91, 124, 255);
            fill_circle(pm, cx, cy + 1.2 * s, 9.4 * s, navy, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, 9.4 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 9.0 * s, 7.4 * s, belly, Some(&mask));
                    for (dx, dy) in [(-4.2, -3.5), (0.0, -4.6), (4.2, -3.5), (-5.4, 0.0), (0.0, -0.8), (5.4, 0.0)] {
                        fill_circle(pm, cx + dx * s, cy + dy * s, 1.15 * s, belly, Some(&mask));
                    }
                }
            }
            stroke_circle(pm, cx, cy + 1.2 * s, 9.4 * s, 1.0 * s, ink);
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.2 * s, cy + 2.4 * s, 1.3 * s, ink, None);
            }
        }
        SharkVariant::Orca => {
            let jet = Color::from_rgba8(28, 33, 42, 255);
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 2.8 * s, cy - 3.5 * s);
            pb.line_to(cx + 0.6 * s, cy - 12.8 * s);
            pb.line_to(cx + 3.4 * s, cy - 3.5 * s);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut pt = Paint::default();
                pt.set_color(jet);
                pt.anti_alias = true;
                pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
            }
            fill_circle(pm, cx, cy + 1.6 * s, 9.0 * s, jet, None);
            if let Some(p) = PathBuilder::from_circle(cx, cy + 1.6 * s, 9.0 * s) {
                if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                    fill_circle(pm, cx, cy + 9.0 * s, 7.0 * s, belly, Some(&mask));
                }
            }
            for side in [-1.0_f32, 1.0] {
                fill_circle(pm, cx + side * 4.5 * s, cy - 0.6 * s, 2.2 * s, Color::WHITE, None);
                fill_circle(pm, cx + side * 3.0 * s, cy + 1.4 * s, 1.05 * s, Color::WHITE, None);
            }
        }
    }
}

/// Draws a bare floating vector round sparrow avatar (no circular button frame) for pie-wedge radial slices.
pub(super) fn draw_sparrow_variant_avatar(pm: &mut Pixmap, cx: f32, cy: f32, variant: SparrowVariant, d: f32) {
    let s = d * 1.24;
    let ink = Color::from_rgba8(30, 28, 26, 255);
    let br = 9.0 * s;

    if variant == SparrowVariant::RedWhiskeredBulbul {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 3.6 * s, cy - 5.8 * s);
        pb.line_to(cx - 1.2 * s, cy - 13.4 * s);
        pb.line_to(cx + 3.4 * s, cy - 6.0 * s);
        pb.close();
        if let Some(p) = pb.finish() {
            let mut pt = Paint::default();
            pt.set_color(ink);
            pt.anti_alias = true;
            pm.fill_path(&p, &pt, FillRule::Winding, Transform::identity(), None);
        }
    }

    let (belly, cap) = match variant {
        SparrowVariant::TreeSparrow => (Color::from_rgba8(237, 215, 190, 255), Some(Color::from_rgba8(139, 86, 56, 255))),
        SparrowVariant::LongTailedTit => (Color::from_rgba8(250, 251, 253, 255), None),
        SparrowVariant::BlackThroatedTit => (Color::from_rgba8(250, 247, 242, 255), Some(Color::from_rgba8(200, 90, 50, 255))),
        SparrowVariant::AzureTit => (Color::from_rgba8(247, 250, 253, 255), Some(Color::from_rgba8(96, 146, 204, 255))),
        SparrowVariant::RedWhiskeredBulbul => (Color::from_rgba8(245, 229, 218, 255), Some(Color::from_rgba8(54, 42, 38, 255))),
        SparrowVariant::BarnSwallow => (Color::from_rgba8(248, 250, 253, 255), Some(Color::from_rgba8(38, 59, 94, 255))),
        SparrowVariant::GreatTit => (Color::from_rgba8(250, 240, 166, 255), Some(Color::from_rgba8(34, 37, 42, 255))),
        SparrowVariant::LongTailedShrike => (Color::from_rgba8(248, 242, 232, 255), Some(Color::from_rgba8(166, 176, 186, 255))),
    };

    fill_circle(pm, cx, cy + 1.2 * s, br, belly, None);
    if let Some(p) = PathBuilder::from_circle(cx, cy + 1.2 * s, br) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
            if let Some(cap_col) = cap {
                if variant == SparrowVariant::AzureTit {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.8 * s, cx + 9.0 * s, cy - 0.8 * s, 2.2 * s, cap_col, Some(&mask));
                } else {
                    fill_circle(pm, cx, cy - 6.0 * s, 9.2 * s, cap_col, Some(&mask));
                }
            }
            match variant {
                SparrowVariant::BlackThroatedTit => {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.5 * s, cx + 9.0 * s, cy - 0.5 * s, 2.9 * s, ink, Some(&mask));
                    stroke_line(pm, cx - 9.0 * s, cy + 3.5 * s, cx + 9.0 * s, cy + 3.5 * s, 2.9 * s, Color::from_rgba8(200, 90, 50, 255), Some(&mask));
                }
                SparrowVariant::BarnSwallow => {
                    fill_circle(pm, cx, cy + 0.8 * s, 5.0 * s, Color::from_rgba8(217, 90, 43, 255), Some(&mask));
                    stroke_line(pm, cx - 8.5 * s, cy + 5.0 * s, cx + 8.5 * s, cy + 5.0 * s, 2.3 * s, Color::from_rgba8(92, 98, 108, 255), Some(&mask));
                }
                SparrowVariant::GreatTit => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.5 * s, cy + 0.6 * s, 2.7 * s, Color::WHITE, Some(&mask));
                    }
                    stroke_line(pm, cx, cy + 1.5 * s, cx, cy + 11.0 * s, 2.3 * s, ink, Some(&mask));
                }
                SparrowVariant::RedWhiskeredBulbul => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.1 * s, cy + 1.8 * s, 2.4 * s, Color::WHITE, Some(&mask));
                        fill_circle(pm, cx + side * 4.9 * s, cy + 0.5 * s, 1.2 * s, Color::from_rgba8(217, 56, 50, 255), Some(&mask));
                    }
                }
                SparrowVariant::LongTailedShrike => {
                    stroke_line(pm, cx - 9.0 * s, cy - 0.4 * s, cx + 9.0 * s, cy - 0.4 * s, 2.7 * s, ink, Some(&mask));
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 8.0 * s, cy + 3.2 * s, 3.3 * s, Color::from_rgba8(214, 128, 82, 255), Some(&mask));
                    }
                }
                SparrowVariant::TreeSparrow => {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 4.6 * s, cy + 2.0 * s, 1.3 * s, ink, Some(&mask));
                    }
                }
                _ => {}
            }
        }
    }
    stroke_circle(pm, cx, cy + 1.2 * s, br, 1.45 * s, ink);

    for side in [-1.0_f32, 1.0] {
        fill_circle(pm, cx + side * 2.8 * s, cy - 0.5 * s, 1.1 * s, ink, None);
    }
    fill_circle(pm, cx, cy + 1.1 * s, 1.1 * s, Color::from_rgba8(72, 68, 66, 255), None);
}

pub(super) fn draw_live_appearance_avatar(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    coat: Coat,
    appearance: &AppearanceConfig,
    d: f32,
) {
    let r = 20.5 * d;
    fill_circle(pm, cx, cy, r, Color::WHITE, None);
    stroke_circle(pm, cx, cy, r, 1.35 * d, Color::from_rgba8(226, 214, 188, 255));

    let fur_rgb = appearance
        .colors
        .fur
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Fur));
    let stripe_rgb = appearance
        .colors
        .stripe
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Stripe));
    let bib_rgb = appearance
        .colors
        .bib
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::Bib));
    let eye_l_rgb = appearance
        .colors
        .eye_l
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::EyeL));
    let eye_r_rgb = appearance
        .colors
        .eye_r
        .unwrap_or_else(|| default_slot_rgb(coat, ColorSlot::EyeR));

    let fur = Color::from_rgba8(fur_rgb[0], fur_rgb[1], fur_rgb[2], 255);
    let stripe = Color::from_rgba8(stripe_rgb[0], stripe_rgb[1], stripe_rgb[2], 255);
    let bib = Color::from_rgba8(bib_rgb[0], bib_rgb[1], bib_rgb[2], 255);
    let eye_l = Color::from_rgba8(eye_l_rgb[0], eye_l_rgb[1], eye_l_rgb[2], 255);
    let eye_r = Color::from_rgba8(eye_r_rgb[0], eye_r_rgb[1], eye_r_rgb[2], 255);
    let luma = 0.299 * fur_rgb[0] as f32 + 0.587 * fur_rgb[1] as f32 + 0.114 * fur_rgb[2] as f32;
    let rim = if luma > 210.0 {
        Color::from_rgba8(64, 68, 78, 255)
    } else {
        Color::from_rgba8(248, 248, 250, 255)
    };

    let s = d * 1.24;
    let ear_top = if coat.is_maine_coon() { cy - 12.2 * s } else { cy - 10.2 * s };
    let draw_ears = |pm: &mut Pixmap, pad: f32, col: Color| {
        for side in [-1.0_f32, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + side * 2.2 * s, cy - 3.6 * s);
            pb.line_to(cx + side * 7.8 * s, ear_top - pad * 0.35);
            pb.line_to(cx + side * 8.6 * s, cy + 1.4 * s);
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(col);
                paint.anti_alias = true;
                if pad > 0.0 {
                    let st = Stroke {
                        width: pad * 2.0,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
                }
                pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    };

    if appearance.sticker_border {
        draw_ears(pm, 1.15 * s, rim);
        fill_circle(pm, cx, cy + 2.0 * s, 9.5 * s, rim, None);
    }
    draw_ears(pm, 0.0, fur);
    fill_circle(pm, cx, cy + 2.0 * s, 8.4 * s, fur, None);

    if let Some(head_path) = PathBuilder::from_circle(cx, cy + 2.0 * s, 8.4 * s) {
        if let Some(mut mask) = Mask::new(pm.width(), pm.height()) {
            mask.fill_path(&head_path, FillRule::Winding, true, Transform::identity());
            if appearance.colors.bib.is_some() || coat.is_maine_coon() || coat == Coat::Bengal {
                fill_circle(pm, cx, cy + 8.2 * s, 5.0 * s, bib, Some(&mask));
            }
            if appearance.colors.stripe.is_some() || coat == Coat::Orange || coat == Coat::Bengal || coat.is_maine_coon() {
                for dx in [-2.4_f32, 0.0, 2.4] {
                    stroke_line(
                        pm,
                        cx + dx * s,
                        cy - 6.0 * s,
                        cx + dx * 0.7 * s,
                        cy - 2.2 * s,
                        1.15 * s,
                        stripe,
                        Some(&mask),
                    );
                }
                if coat == Coat::Bengal {
                    for side in [-1.0_f32, 1.0] {
                        fill_circle(pm, cx + side * 6.4 * s, cy + 4.0 * s, 1.65 * s, stripe, Some(&mask));
                    }
                }
            } else if coat == Coat::Calico {
                fill_circle(pm, cx - 6.0 * s, cy - 0.8 * s, 5.2 * s, stripe, Some(&mask));
                fill_circle(pm, cx + 6.2 * s, cy + 0.6 * s, 4.8 * s, stripe, Some(&mask));
                fill_circle(pm, cx + 5.0 * s, cy - 3.6 * s, 4.2 * s, bib, Some(&mask));
            }
        }
    }
    if luma > 180.0 || coat == Coat::MaineCoon {
        stroke_circle(pm, cx, cy + 2.0 * s, 8.4 * s, 0.85 * s, Color::from_rgba8(56, 62, 74, 210));
    }

    let (erx, ery) = match appearance.eye_style.shape {
        EyeShape::Elliptic => (1.85 * s, 2.55 * s),
        EyeShape::Circle => (2.20 * s, 2.20 * s),
    };
    for side in [-1.0_f32, 1.0] {
        let ex = cx + side * 3.3 * s;
        let ey = cy + 2.2 * s;
        let eye = if side < 0.0 { eye_l } else { eye_r };
        if let Some(p) = PathBuilder::from_circle(0.0, 0.0, 1.0) {
            let xf = Transform::from_scale(erx, ery).post_translate(ex, ey);
            match appearance.eye_style.fill {
                EyeFill::Hollow => {
                    let mut sp = Paint::default();
                    sp.set_color(eye);
                    sp.anti_alias = true;
                    let st = Stroke { width: (1.05 * s) / ery, ..Stroke::default() };
                    pm.stroke_path(&p, &sp, &st, xf, None);
                }
                EyeFill::Filled => {
                    let mut pt = Paint::default();
                    pt.set_color(eye);
                    pt.anti_alias = true;
                    pm.fill_path(&p, &pt, FillRule::Winding, xf, None);
                }
            }
        }
    }
}

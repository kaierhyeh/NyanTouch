use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::species::appearance::AppearanceConfig;
use crate::species::cat::Coat;

use super::palette_for;
use super::sdf::{fill_circle, fill_ellipse_rot, stroke_quad_masked};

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
                Coat::Bengal => {
                    if let Some(st) = pal.stripe {
                        fill_circle(&mut pm, c - 1.6 * s, c - 1.2 * s, 1.45 * s, st);
                        fill_circle(&mut pm, c + 1.7 * s, c + 1.1 * s, 1.35 * s, st);
                        fill_circle(&mut pm, c + 1.4 * s, c - 2.0 * s, 0.95 * s, st);
                        fill_circle(&mut pm, c - 1.6 * s, c - 1.2 * s, 0.65 * s, pal.fur);
                        fill_circle(&mut pm, c + 1.7 * s, c + 1.1 * s, 0.58 * s, pal.fur);
                    }
                }
                Coat::Black => {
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

    let outer_pad = if with_card_bg { 8.0 * s } else { 4.0 * s };
    let outer_w = sz - outer_pad * 2.0;
    let outer_r = if with_card_bg { 54.0 * s } else { 58.0 * s };

    if let Some(tile_path) = rounded_square_path(outer_pad, outer_pad, outer_w, outer_w, outer_r) {
        let mut bp = Paint::default();
        bp.set_color(bg_black);
        bp.anti_alias = true;
        pm.fill_path(&tile_path, &bp, FillRule::Winding, Transform::identity(), None);
    }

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

    let cx = 128.0 * s;
    let cy = 132.0 * s;
    let k = if with_card_bg { 1.00 * s } else { 1.06 * s };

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

    let x = |lx: f32| cx + lx * k;
    let y = |ly: f32| cy + ly * k;
    let mut pb = PathBuilder::new();
    pb.move_to(x(0.0), y(-6.0));
    pb.cubic_to(x(22.0), y(-6.0), x(52.0), y(24.0), x(54.0), y(44.0));
    pb.cubic_to(x(55.5), y(60.0), x(42.0), y(68.0), x(26.0), y(64.5));
    pb.cubic_to(x(11.0), y(61.0), x(-11.0), y(61.0), x(-26.0), y(64.5));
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
            let and_stride = ((w as usize + 31) / 32) * 4;
            let xor_size = (w as usize) * (h as usize) * 4;
            let and_size = and_stride * (h as usize);
            let mut dib = Vec::with_capacity(40 + xor_size + and_size);

            dib.extend_from_slice(&40u32.to_le_bytes());
            dib.extend_from_slice(&(w as i32).to_le_bytes());
            dib.extend_from_slice(&((h * 2) as i32).to_le_bytes());
            dib.extend_from_slice(&1u16.to_le_bytes());
            dib.extend_from_slice(&32u16.to_le_bytes());
            dib.extend_from_slice(&0u32.to_le_bytes());
            dib.extend_from_slice(&((xor_size + and_size) as u32).to_le_bytes());
            dib.extend_from_slice(&0i32.to_le_bytes());
            dib.extend_from_slice(&0i32.to_le_bytes());
            dib.extend_from_slice(&0u32.to_le_bytes());
            dib.extend_from_slice(&0u32.to_le_bytes());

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

    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_size as u32;
    for (wb, hb, data) in &payloads {
        out.push(*wb);
        out.push(*hb);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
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

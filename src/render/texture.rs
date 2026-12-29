use tiny_skia::{Mask, Pixmap};

use crate::math::Projected;

/// Fast O(1)-per-pixel separable 1D box blur (horizontal + vertical) for smooth Gaussian heightfields.
fn box_blur_separable(src: &[f32], tmp: &mut [f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    let r = radius.max(1);
    let win = (2 * r + 1) as f32;
    let inv_win = 1.0 / win;

    // Horizontal pass: src -> tmp
    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0_f32;
        for dx in -(r as isize)..=(r as isize) {
            let sx = dx.clamp(0, (w as isize) - 1) as usize;
            sum += src[row + sx];
        }
        tmp[row] = sum * inv_win;
        for x in 1..w {
            let add_x = (x + r).min(w - 1);
            let sub_x = x.saturating_sub(r + 1);
            sum += src[row + add_x] - src[row + sub_x];
            tmp[row + x] = sum * inv_win;
        }
    }

    // Vertical pass: tmp -> dst
    for x in 0..w {
        let mut sum = 0.0_f32;
        for dy in -(r as isize)..=(r as isize) {
            let sy = dy.clamp(0, (h as isize) - 1) as usize;
            sum += tmp[sy * w + x];
        }
        dst[x] = sum * inv_win;
        for y in 1..h {
            let add_y = (y + r).min(h - 1);
            let sub_y = y.saturating_sub(r + 1);
            sum += tmp[add_y * w + x] - tmp[sub_y * w + x];
            dst[y * w + x] = sum * inv_win;
        }
    }
}

/// Deterministic zero-flicker 2D integer hash in `-1.0..=1.0` for local-anchored wool-felt micro-fibers.
#[inline]
fn hash_signed(x: i32, y: i32) -> f32 {
    let mut n = (x.wrapping_mul(374_761_393))
        .wrapping_add(y.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    ((n & 0xFFFF) as f32 / 32767.5) - 1.0
}

/// Applies independently combinable **3D Gaussian Velvet Shading** and **Local-Anchored Wool Felt Grain**
/// strictly inside the companion's tight bounding box & `body_mask`, BEFORE `draw_face` so eyes stay 100% crisp!
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_surface_textures(
    pixmap: &mut Pixmap,
    body_mask: &Mask,
    bx0: f32,
    by0: f32,
    bx1: f32,
    by1: f32,
    anchor: Projected,
    s: f32,
    velvet: bool,
    wool_felt: bool,
) {
    let pw = pixmap.width() as usize;
    let ph = pixmap.height() as usize;
    let x0 = (bx0.floor() as isize).clamp(0, pw as isize) as usize;
    let y0 = (by0.floor() as isize).clamp(0, ph as isize) as usize;
    let x1 = (bx1.ceil() as isize).clamp(0, pw as isize) as usize;
    let y1 = (by1.ceil() as isize).clamp(0, ph as isize) as usize;
    if x1 <= x0 + 2 || y1 <= y0 + 2 {
        return;
    }

    let bw = x1 - x0;
    let bh = y1 - y0;
    let mdata = body_mask.data();

    // 3-pass separable box blur on interior coverage -> silky smooth 3D Gaussian heightfield (ZERO facets!)
    let mut smooth = vec![0.0_f32; bw * bh];
    if velvet || wool_felt {
        let mut buf_a = vec![0.0_f32; bw * bh];
        let mut buf_tmp = vec![0.0_f32; bw * bh];
        for ly in 0..bh {
            let gy = y0 + ly;
            let mrow = gy * pw;
            let brow = ly * bw;
            for lx in 0..bw {
                buf_a[brow + lx] = mdata[mrow + x0 + lx] as f32 / 255.0;
            }
        }
        let rad = (5.0 * s).round().clamp(3.0, 12.0) as usize;
        box_blur_separable(&buf_a, &mut buf_tmp, &mut smooth, bw, bh, rad);
        box_blur_separable(&smooth, &mut buf_tmp, &mut buf_a, bw, bh, rad);
        box_blur_separable(&buf_a, &mut buf_tmp, &mut smooth, bw, bh, rad);
    }

    // Key light from warm top-left front; gentle upward bounce from lower rim
    let lx_dir = -0.30_f32;
    let ly_dir = -0.76_f32;
    let lz_dir = 0.58_f32;

    let anchor_x = anchor.x.round() as i32;
    let anchor_y = anchor.y.round() as i32;
    let grad_scale = (4.8 * s).clamp(3.0, 14.0);

    let pdata = pixmap.data_mut();
    for ly in 0..bh {
        let gy = y0 + ly;
        let mrow = gy * pw;
        let brow = ly * bw;
        let y_up = ly.saturating_sub(1);
        let y_dn = (ly + 1).min(bh - 1);

        for lx in 0..bw {
            let m_u8 = mdata[mrow + x0 + lx];
            if m_u8 < 24 {
                continue;
            }
            let p_idx = (mrow + x0 + lx) * 4;
            let a_u8 = pdata[p_idx + 3];
            if a_u8 < 24 {
                continue;
            }

            let m_w = m_u8 as f32 / 255.0;
            let a_f = a_u8 as f32;
            let inv_a = 255.0 / a_f;
            let mut r = (pdata[p_idx] as f32 * inv_a).min(255.0);
            let mut g = (pdata[p_idx + 1] as f32 * inv_a).min(255.0);
            let mut b = (pdata[p_idx + 2] as f32 * inv_a).min(255.0);

            let h_c = smooth[brow + lx];

            if velvet {
                let x_lt = lx.saturating_sub(1);
                let x_rt = (lx + 1).min(bw - 1);
                let gx = (smooth[brow + x_rt] - smooth[brow + x_lt]) * grad_scale;
                let gy_g = (smooth[y_dn * bw + lx] - smooth[y_up * bw + lx]) * grad_scale;
                let mut nx = -gx;
                let mut ny = -gy_g;
                let mut nz = 0.56_f32;
                let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-4);
                nx /= nlen;
                ny /= nlen;
                nz /= nlen;

                let ndotl = (nx * lx_dir + ny * ly_dir + nz * lz_dir).clamp(-0.65, 1.0);
                let fresnel = (1.0 - nz).powf(2.1) * (1.0 - h_c * 0.45).clamp(0.15, 1.0);
                let shade = (0.90 + 0.15 * ndotl).clamp(0.79, 1.08);
                let lift_r = (ndotl.max(0.0) * 14.0 + fresnel * 22.0) * m_w;
                let lift_g = (ndotl.max(0.0) * 12.0 + fresnel * 19.0) * m_w;
                let lift_b = (ndotl.max(0.0) * 9.0 + fresnel * 16.0) * m_w;

                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                let dark_damp = (luma / 65.0).clamp(0.42, 1.0);

                r = (r * (1.0 + (shade - 1.0) * m_w) + lift_r * dark_damp).clamp(0.0, 255.0);
                g = (g * (1.0 + (shade - 1.0) * m_w) + lift_g * dark_damp).clamp(0.0, 255.0);
                b = (b * (1.0 + (shade - 1.0) * m_w) + lift_b * dark_damp).clamp(0.0, 255.0);
            }

            if wool_felt {
                let cx = (x0 + lx) as i32 - anchor_x;
                let cy = (y0 + ly) as i32 - anchor_y;
                let fine = hash_signed(cx, cy);
                let strand = hash_signed((cx + cy / 2) >> 1, (cy - cx / 3) >> 1);
                let rim_boost = 1.0 + (1.0 - h_c).clamp(0.0, 1.0) * 0.55;
                let grain = (fine * 0.55 + strand * 0.45) * 12.5 * rim_boost * m_w;
                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                let felt_scale = if luma < 36.0 { 0.65 } else { 1.0 };
                r = (r + grain * felt_scale * 1.04).clamp(0.0, 255.0);
                g = (g + grain * felt_scale * 0.99).clamp(0.0, 255.0);
                b = (b + grain * felt_scale * 0.92).clamp(0.0, 255.0);
            }

            let premul = a_f / 255.0;
            pdata[p_idx] = (r * premul).round().clamp(0.0, a_f) as u8;
            pdata[p_idx + 1] = (g * premul).round().clamp(0.0, a_f) as u8;
            pdata[p_idx + 2] = (b * premul).round().clamp(0.0, a_f) as u8;
        }
    }
}

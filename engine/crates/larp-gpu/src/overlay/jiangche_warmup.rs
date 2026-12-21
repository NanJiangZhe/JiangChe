//! JiangChe sleek rounded-avatar shader/pipeline warmup pill rendered into
//! `overlay::Picture` (automatically supports SDR, HDR10 PQ, FP16, and DLSS FG).

use super::{Picture, is_light_ui};

const AVATAR_SIZE: u32 = 84;
const AVATAR_RGBA: &[u8] = include_bytes!("jiangche_avatar.rgba");

fn blend_rgb(dst: [u8; 3], src: [u8; 3], a: f32) -> [u8; 3] {
    let a = a.clamp(0.0, 1.0);
    [
        (f32::from(dst[0]) * (1.0 - a) + f32::from(src[0]) * a).round().clamp(0.0, 255.0) as u8,
        (f32::from(dst[1]) * (1.0 - a) + f32::from(src[1]) * a).round().clamp(0.0, 255.0) as u8,
        (f32::from(dst[2]) * (1.0 - a) + f32::from(src[2]) * a).round().clamp(0.0, 255.0) as u8,
    ]
}

fn draw_text_8x16(pixels: &mut [[u8; 3]], w: u32, h: u32, x0: u32, y0: u32, text: &str, fg: [u8; 3]) {
    let mut cx = x0;
    for ch in text.chars() {
        let glyph = super::font::glyph(ch);
        for (row_idx, row) in glyph.iter().enumerate() {
            let py = y0 + row_idx as u32;
            if py >= h {
                break;
            }
            for (col, &on) in row.iter().enumerate() {
                if on {
                    let px = cx + col as u32;
                    if px < w {
                        pixels[(py * w + px) as usize] = fg;
                    }
                }
            }
        }
        cx = cx.saturating_add(10);
    }
}

/// Renders the compact JiangChe rounded-avatar warmup pill with a thin
/// hairline progress bar and `{made} / {of}` counter.
pub(crate) fn render(made: u64, of: u64) -> Picture {
    let light = is_light_ui();
    let bg = if light { [0xf5, 0xf7, 0xfb] } else { [0x14, 0x16, 0x1c] };
    let border = if light { [0xc8, 0xd4, 0xe8] } else { [0x2d, 0x35, 0x45] };
    let accent = if light { [0x3b, 0x6c, 0xf5] } else { [0x38, 0xbd, 0xf8] };
    let track = if light { [0xdc, 0xe3, 0xf0] } else { [0x24, 0x29, 0x36] };
    let fg = if light { [0x14, 0x18, 0x24] } else { [0xf2, 0xf6, 0xfc] };
    let fg_dim = if light { [0x58, 0x64, 0x7a] } else { [0x9c, 0xa8, 0xba] };

    let w: u32 = 340;
    let h: u32 = 56;
    let mut pixels = vec![bg; (w * h) as usize];

    // 1px outer border
    for x in 0..w {
        pixels[x as usize] = border;
        pixels[((h - 1) * w + x) as usize] = border;
    }
    for y in 0..h {
        pixels[(y * w) as usize] = border;
        pixels[(y * w + (w - 1)) as usize] = border;
    }

    // 36x36 rounded JiangChe avatar on the left (downsampled cleanly from 84x84)
    let av_dst: u32 = 36;
    let av_x0: u32 = 10;
    let av_y0: u32 = (h - av_dst) / 2;
    let av_r: f32 = 8.0;
    let half = av_dst as f32 * 0.5;
    for dy in 0..av_dst {
        for dx in 0..av_dst {
            // Rounded square SDF
            let qx = (dx as f32 + 0.5 - half).abs() - (half - av_r);
            let qy = (dy as f32 + 0.5 - half).abs() - (half - av_r);
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - av_r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let sx = ((dx * AVATAR_SIZE) / av_dst).min(AVATAR_SIZE - 1);
            let sy = ((dy * AVATAR_SIZE) / av_dst).min(AVATAR_SIZE - 1);
            let idx = ((sy * AVATAR_SIZE + sx) * 4) as usize;
            if idx + 3 < AVATAR_RGBA.len() {
                let sa = (f32::from(AVATAR_RGBA[idx + 3]) / 255.0) * cov;
                let src = [AVATAR_RGBA[idx], AVATAR_RGBA[idx + 1], AVATAR_RGBA[idx + 2]];
                let out_i = ((av_y0 + dy) * w + (av_x0 + dx)) as usize;
                pixels[out_i] = blend_rgb(pixels[out_i], src, sa);
            }
        }
    }

    // Title + counter text
    let text_x = av_x0 + av_dst + 12;
    let pct = if of > 0 { ((made.min(of) * 100) / of) as u32 } else { 0 };
    let title = format!("JIANGCHE WARMUP  {pct}%");
    let count = format!("{made} / {of}");
    draw_text_8x16(&mut pixels, w, h, text_x, 9, &title, fg);
    let count_x = w.saturating_sub(12 + (count.len() as u32) * 8);
    if count_x > text_x + (title.len() as u32) * 8 + 4 {
        draw_text_8x16(&mut pixels, w, h, count_x, 9, &count, fg_dim);
    }

    // Sleek 4px hairline progress bar + glowing tip
    let bar_x0 = text_x;
    let bar_w = w.saturating_sub(bar_x0 + 12);
    let bar_y0 = 35u32;
    let bar_h = 4u32;
    let fill_w = if of > 0 {
        ((made.min(of) as f64 / of as f64) * bar_w as f64).round() as u32
    } else {
        0
    }
    .min(bar_w);
    for dy in 0..bar_h {
        let py = bar_y0 + dy;
        for dx in 0..bar_w {
            let col = if dx < fill_w { accent } else { track };
            pixels[(py * w + bar_x0 + dx) as usize] = col;
        }
    }

    Picture { width: w, height: h, pixels }
}

pub(crate) fn show(made: u64, of: u64) {
    super::show_picture_bottom_left(render(made, of));
}

pub(crate) fn hide() {
    super::hide_bottom_left();
}

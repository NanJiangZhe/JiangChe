//! The compact F2 Midnight Titanium liquid-glass performance card,
//! matching `jiangche_perf_panel_preview.html` 1:1 (zero shadow ghosting,
//! crisp 4x supersampled Bahnschrift + Microsoft YaHei UI typography).

pub(crate) mod canvas;
pub(crate) mod paint;
mod small;

use std::sync::Arc;

use canvas::{Canvas, Face};

/// Converts premultiplied `Canvas::px` into straight-alpha RGBA `[r, g, b, a]`
/// matching `overlay::blend` (`SRC_ALPHA / INV_SRC_ALPHA`).
fn canvas_to_rgba(c: Canvas) -> (u32, u32, Vec<[u8; 4]>) {
    let pixels = c
        .px
        .chunks_exact(4)
        .map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else if a == 255 {
                [p[0], p[1], p[2], 255]
            } else {
                let inv = 255.0 / f32::from(a);
                [
                    (f32::from(p[0]) * inv).min(255.0).round() as u8,
                    (f32::from(p[1]) * inv).min(255.0).round() as u8,
                    (f32::from(p[2]) * inv).min(255.0).round() as u8,
                    a,
                ]
            }
        })
        .collect();
    (c.w, c.h, pixels)
}

/// Returns an alpha-blended `Painter` for the compact F2 Midnight Titanium
/// liquid-glass card (268px wide: big FPS + FG + ms pill, 1% Low row,
/// rounded live frame-time sparkline, and VRAM label + gradient pill bar).
#[allow(clippy::too_many_arguments)]
pub(crate) fn small_pill_painter(
    fps: f64,
    frame_ms: f64,
    low1_fps: f64,
    screen_fps: f64,
    generation: (u32, bool),
    counted: bool,
    recent_ms: Vec<f32>,
    vram_mb: Option<(u64, u64)>,
) -> super::Painter {
    Arc::new(move |_w, h| {
        let k = (h as f32 / 1080.0).clamp(0.75, 2.2) * super::panels::scale();
        let px = |v: f32| (v * k).round();

        // Midnight Titanium dark liquid-glass palette (1:1 with preview HTML)
        const SURFACE: [u8; 3] = [20, 24, 34];
        const SUB: [u8; 3] = [255, 255, 255];
        const GRAPH_BG: [u8; 3] = [10, 13, 20];
        const TRACK: [u8; 3] = [255, 255, 255];
        const TEXT: [u8; 3] = [242, 246, 252];
        const MUTED: [u8; 3] = [156, 168, 186];
        const FAINT: [u8; 3] = [108, 120, 139];
        const ACCENT: [u8; 3] = [56, 189, 248];
        const OK: [u8; 3] = [74, 222, 128];
        const WARN: [u8; 3] = [251, 191, 36];
        const DANGER: [u8; 3] = [248, 113, 113];

        let card_w = px(268.0) as u32;
        let pad = px(14.0);
        let has_vram = vram_mb.is_some_and(|(_, b)| b > 0);
        let card_h = px(if has_vram { 164.0 } else { 128.0 }) as u32;
        let mut bg = Canvas::new(card_w, card_h);
        bg.k = k;

        let radius = px(16.0);
        // 1) Anti-aliased translucent dark glass body + subtle 1px border + top shimmer
        bg.fill_round_rect(0.0, 0.0, card_w as f32, card_h as f32, radius, SURFACE, 0.87);
        bg.stroke_round_rect(0.5, 0.5, card_w as f32 - 0.5, card_h as f32 - 0.5, radius, [255, 255, 255], 0.12);
        // Top 1px metallic gloss highlight (5%..95%)
        let gloss_x0 = (card_w as f32 * 0.08) as u32;
        let gloss_x1 = (card_w as f32 * 0.92) as u32;
        for x in gloss_x0..gloss_x1 {
            let t = (x - gloss_x0) as f32 / (gloss_x1 - gloss_x0).max(1) as f32;
            let wave = (t * std::f32::consts::PI).sin();
            let a = 0.30 * wave;
            let i = ((1 * card_w + x) * 4) as usize;
            if i + 3 < bg.px.len() {
                let keep = 1.0 - a;
                bg.px[i] = (255.0 * a + f32::from(bg.px[i]) * keep).min(255.0) as u8;
                bg.px[i + 1] = (255.0 * a + f32::from(bg.px[i + 1]) * keep).min(255.0) as u8;
                bg.px[i + 2] = (255.0 * a + f32::from(bg.px[i + 2]) * keep).min(255.0) as u8;
            }
        }

        // 2) Row 1: Big FPS + optional emerald (FG) + faint FPS + right-aligned ms pill
        let y_top = pad;
        let fps_str = format!("{:.0}", fps);
        let fps_col = if fps < 20.0 {
            DANGER
        } else if fps < 28.0 {
            WARN
        } else {
            TEXT
        };
        let mut x = pad;
        x += bg.text_clean(x, y_top - px(2.0), px(30.0), 700, Face::Names, fps_col, 1.0, false, &fps_str);
        if generation.0 > 1 {
            x += px(4.0);
            let fg_str = format!("({:.0})", screen_fps);
            x += bg.text_clean(x, y_top + px(10.0), px(15.0), 600, Face::Names, OK, 1.0, false, &fg_str);
        }
        x += px(4.0);
        bg.text_clean(x, y_top + px(13.0), px(11.0), 500, Face::Names, FAINT, 1.0, false, "FPS");

        // Right-aligned ms pill
        let ms_str = format!("{:.1} ms", frame_ms);
        let (ms_w, ms_h) = bg.measure_clean(px(12.0), 600, Face::Names, &ms_str);
        let pill_w = ms_w + px(14.0);
        let pill_h = ms_h.max(px(18.0)) + px(4.0);
        let pill_x1 = card_w as f32 - pad;
        let pill_x0 = pill_x1 - pill_w;
        let pill_y0 = y_top + px(4.0);
        bg.fill_round_rect(pill_x0, pill_y0, pill_x1, pill_y0 + pill_h, pill_h * 0.5, SUB, 0.06);
        bg.stroke_round_rect(pill_x0, pill_y0, pill_x1, pill_y0 + pill_h, pill_h * 0.5, SUB, 0.09);
        bg.text_clean(
            pill_x1 - px(7.0),
            pill_y0 + (pill_h - ms_h) * 0.5,
            px(12.0),
            600,
            Face::Names,
            MUTED,
            1.0,
            true,
            &ms_str,
        );

        // 3) Row 2: 1% low + sky-blue value
        let y_low = y_top + px(35.0);
        bg.text_clean(pad, y_low, px(11.5), 400, Face::Ui, MUTED, 1.0, false, "1% low");
        let low_str = if counted && low1_fps > 0.1 {
            format!("{:.0} fps · {:.1} ms", low1_fps, 1000.0 / low1_fps.max(0.1))
        } else {
            "--".to_string()
        };
        let low_col = if counted && low1_fps < 20.0 {
            DANGER
        } else if counted && low1_fps < 28.0 {
            WARN
        } else {
            ACCENT
        };
        bg.text_clean(
            card_w as f32 - pad,
            y_low + px(1.0),
            px(11.5),
            600,
            Face::Names,
            low_col,
            1.0,
            true,
            &low_str,
        );

        // 4) Row 3: Rounded dark frame-time graph box (44px) with 16.7 / 33.3 ms dashed lines
        let gx0 = pad;
        let gy0 = y_low + px(21.0);
        let gx1 = card_w as f32 - pad;
        let gy1 = gy0 + px(46.0);
        let gr = px(10.0);
        bg.fill_round_rect(gx0, gy0, gx1, gy1, gr, GRAPH_BG, 0.72);
        bg.stroke_round_rect(gx0, gy0, gx1, gy1, gr, SUB, 0.09);

        let ip = px(4.0);
        let ix0 = (gx0 + ip).round() as u32;
        let ix1 = (gx1 - ip).round() as u32;
        let iy0 = (gy0 + ip).round() as u32;
        let iy1 = (gy1 - ip).round() as u32;
        let gw = ix1.saturating_sub(ix0).max(1);
        let gh = iy1.saturating_sub(iy0).max(1);
        let max_ms = 45.0f32;

        let blend_px = |buf: &mut [u8], w: u32, x: u32, y: u32, rgb: [u8; 3], a: f32| {
            let i = ((y * w + x) * 4) as usize;
            if i + 3 < buf.len() {
                let keep = 1.0 - a;
                buf[i] = (f32::from(rgb[0]) * a + f32::from(buf[i]) * keep).min(255.0) as u8;
                buf[i + 1] = (f32::from(rgb[1]) * a + f32::from(buf[i + 1]) * keep).min(255.0) as u8;
                buf[i + 2] = (f32::from(rgb[2]) * a + f32::from(buf[i + 2]) * keep).min(255.0) as u8;
                buf[i + 3] = ((a + (f32::from(buf[i + 3]) / 255.0) * keep).min(1.0) * 255.0) as u8;
            }
        };

        // Dashed 33.3ms (amber) & 16.7ms (emerald) reference lines
        for &(ref_ms, col, al) in &[(33.3f32, WARN, 0.45f32), (16.7f32, OK, 0.35f32)] {
            let ry = iy1.saturating_sub(((ref_ms / max_ms).clamp(0.0, 1.0) * gh as f32).round() as u32).max(iy0);
            for x in ix0..ix1 {
                if ((x - ix0) / 3) % 2 == 0 {
                    blend_px(&mut bg.px, card_w, x, ry, col, al);
                }
            }
        }

        // Smooth filled sparkline curve
        let n = recent_ms.len();
        if n > 0 {
            let slots = 56usize;
            for dx in 0..gw {
                let slot = (dx as usize * slots) / gw as usize;
                let back = slots.saturating_sub(1 + slot);
                let Some(&ms) = n.checked_sub(1 + back).and_then(|i| recent_ms.get(i)) else {
                    continue;
                };
                let bh = ((ms / max_ms).clamp(0.0, 1.0) * gh as f32).round() as u32;
                if bh > 0 {
                    let top = iy1.saturating_sub(bh).max(iy0);
                    let stroke_col = if ms > 33.3 {
                        WARN
                    } else {
                        ACCENT
                    };
                    for y in top..iy1 {
                        let frac = 1.0 - (y - top) as f32 / (iy1 - top).max(1) as f32;
                        let a = if y < top + 2 { 0.95 } else { 0.06 + 0.24 * frac };
                        blend_px(&mut bg.px, card_w, ix0 + dx, y, stroke_col, a);
                    }
                }
            }
        }

        // 5) Row 4: Compact VRAM label + rounded gradient pill bar
        if let Some((used, budget)) = vram_mb
            && budget > 0
        {
            let vy = gy1 + px(10.0);
            let over = used > budget;
            bg.text_clean(pad, vy, px(11.5), 400, Face::Ui, MUTED, 1.0, false, "VRAM used");
            let vram_str = format!("{:.1} / {:.1} GB", used as f64 / 1024.0, budget as f64 / 1024.0);
            bg.text_clean(
                card_w as f32 - pad,
                vy + px(1.0),
                px(11.5),
                600,
                Face::Names,
                if over { DANGER } else { TEXT },
                1.0,
                true,
                &vram_str,
            );
            let by0 = vy + px(19.0);
            let bh = px(6.0).max(4.0);
            bg.fill_round_rect(pad, by0, card_w as f32 - pad, by0 + bh, bh * 0.5, TRACK, 0.10);
            let ratio = (used as f32 / budget as f32).clamp(0.02, 1.0);
            let fill_x1 = pad + ratio * (card_w as f32 - pad * 2.0);
            if over {
                bg.fill_round_rect(pad, by0, fill_x1, by0 + bh, bh * 0.5, DANGER, 0.95);
            } else {
                bg.fill_round_rect_grad(pad, by0, fill_x1, by0 + bh, bh * 0.5, ACCENT, OK, 0.95);
            }
        }

        Some(canvas_to_rgba(bg))
    })
}

//! In-game shader pre-warm badge (bottom-left minimal rotating-arc pill) and
//! second-stage world-preparation curtain (full-screen minimal dark gradient
//! with rounded JiangChe avatar, hairline progress, and remaining counter).

use std::sync::Arc;

use super::Painter;
use super::painted::canvas::{Align, Canvas};

const AVATAR_SIZE: u32 = 84;
const AVATAR_RGBA: &[u8] = include_bytes!("jiangche_avatar.rgba");

/// JiangChe cyan-blue accent color (distinct from Kelvaroq's green).
const ACCENT: [u8; 3] = [56, 189, 248];
const TEXT_MAIN: [u8; 3] = [242, 246, 252];
const TEXT_MUTED: [u8; 3] = [156, 168, 186];

/// Converts premultiplied `Canvas::px` into straight-alpha RGBA `[r, g, b, a]`
/// matching `overlay::blend` (`D3D12_BLEND_SRC_ALPHA` / `INV_SRC_ALPHA`), so
/// semi-transparent pill borders and spinner tails have zero darkened fringes.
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

/// Blends a premultiplied `[r, g, b, a]` pixel over `c` at `(x, y)`.
fn blend_premul(c: &mut Canvas, x: i32, y: i32, src: [u8; 4], opacity: f32) {
    if x < 0 || y < 0 || x >= c.w as i32 || y >= c.h as i32 || opacity <= 0.0 {
        return;
    }
    let sa = (f32::from(src[3]) / 255.0) * opacity;
    if sa <= 0.001 {
        return;
    }
    let idx = ((y as u32 * c.w + x as u32) * 4) as usize;
    let keep = 1.0 - sa;
    let p = &mut c.px[idx..idx + 4];
    p[0] = (f32::from(src[0]) * opacity + f32::from(p[0]) * keep).min(255.0) as u8;
    p[1] = (f32::from(src[1]) * opacity + f32::from(p[1]) * keep).min(255.0) as u8;
    p[2] = (f32::from(src[2]) * opacity + f32::from(p[2]) * keep).min(255.0) as u8;
    p[3] = (255.0 * sa + f32::from(p[3]) * keep).min(255.0) as u8;
}

/// Draws an anti-aliased rounded rectangle filled with `color` and optional 1px border.
fn fill_rounded_rect(
    c: &mut Canvas,
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: [u8; 3],
    fill_alpha: f32,
    border: Option<([u8; 3], f32)>,
) {
    let cx = x0 + w * 0.5;
    let cy = y0 + h * 0.5;
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;
    let min_x = (x0.floor() as i32 - 1).max(0);
    let max_x = ((x0 + w).ceil() as i32 + 1).min(c.w as i32 - 1);
    let min_y = (y0.floor() as i32 - 1).max(0);
    let max_y = ((y0 + h).ceil() as i32 + 1).min(c.h as i32 - 1);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = (x as f32 + 0.5 - cx).abs() - hx;
            let py = (y as f32 + 0.5 - cy).abs() - hy;
            let dist = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = fill_alpha * cov;
                let src = [
                    (f32::from(fill[0]) * a).round() as u8,
                    (f32::from(fill[1]) * a).round() as u8,
                    (f32::from(fill[2]) * a).round() as u8,
                    (255.0 * a).round() as u8,
                ];
                blend_premul(c, x, y, src, 1.0);
            }
            if let Some((bc, ba)) = border {
                let b_cov = (1.0 - (dist + 0.5).abs()).clamp(0.0, 1.0);
                if b_cov > 0.0 {
                    let a = ba * b_cov;
                    let src = [
                        (f32::from(bc[0]) * a).round() as u8,
                        (f32::from(bc[1]) * a).round() as u8,
                        (f32::from(bc[2]) * a).round() as u8,
                        (255.0 * a).round() as u8,
                    ];
                    blend_premul(c, x, y, src, 1.0);
                }
            }
        }
    }
}

/// Draws a smooth anti-aliased rotating circular arc spinner (Image 3 style).
fn draw_spinner(c: &mut Canvas, cx: f32, cy: f32, radius: f32, thickness: f32, phase: f32) {
    let half_t = thickness * 0.5;
    let pad = (radius + half_t + 2.0).ceil() as i32;
    let min_x = (cx as i32 - pad).max(0);
    let max_x = (cx as i32 + pad).min(c.w as i32 - 1);
    let min_y = (cy as i32 - pad).max(0);
    let max_y = (cy as i32 + pad).min(c.h as i32 - 1);
    let tau = std::f32::consts::TAU;
    let arc_span = tau * 0.72;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = dx.hypot(dy);
            let ring_cov = (half_t + 0.6 - (d - radius).abs()).clamp(0.0, 1.0);
            if ring_cov <= 0.0 {
                continue;
            }
            // Subtle dim full track
            let track_a = 0.14 * ring_cov;
            blend_premul(
                c,
                x,
                y,
                [
                    (255.0 * track_a) as u8,
                    (255.0 * track_a) as u8,
                    (255.0 * track_a) as u8,
                    (255.0 * track_a) as u8,
                ],
                1.0,
            );
            // Rotating bright arc with smooth tail fade
            let mut angle = dy.atan2(dx) - phase;
            angle = angle.rem_euclid(tau);
            if angle <= arc_span {
                let t = angle / arc_span;
                let a = (t * t * 0.96) * ring_cov;
                blend_premul(
                    c,
                    x,
                    y,
                    [
                        (f32::from(ACCENT[0]) * a).round() as u8,
                        (f32::from(ACCENT[1]) * a).round() as u8,
                        (f32::from(ACCENT[2]) * a).round() as u8,
                        (255.0 * a).round() as u8,
                    ],
                    1.0,
                );
            }
        }
    }
}

/// Stage 1 / in-game minimal bottom-left floating badge (Image 3 style):
/// thin accent bar + rotating arc spinner + "Warming shaders... 2128" (no chunky bar).
pub(crate) fn badge_painter(remaining: u64, loading_cache: bool, phase: f32) -> Painter {
    Arc::new(move |_out_w: u32, out_h: u32| {
        let s = (out_h as f32 / 1080.0).clamp(0.75, 2.0);
        let font_sz = 14.5 * s;
        let label = if loading_cache {
            "Loading pipeline cache... "
        } else {
            "Warming shaders... "
        };
        let count_str = remaining.to_string();

        let probe = Canvas::new(1, 1);
        let (lw, lh) = probe.measure(font_sz, 400, label);
        let (cw, _) = probe.measure(font_sz, 600, &count_str);

        let pad_x = 12.0 * s;
        let bar_w = 2.5 * s;
        let spin_r = 6.2 * s;
        let gap = 9.0 * s;
        let w = (pad_x + bar_w + gap + spin_r * 2.0 + gap + lw + cw + pad_x + 4.0 * s).ceil() as u32;
        let h = ((lh + 14.0 * s).max(32.0 * s)).ceil() as u32;

        let light = super::is_light_ui();
        let pill_bg = if light { [248, 250, 255] } else { [16, 20, 32] };
        let pill_alpha = if light { 0.90 } else { 0.86 };
        let rim = if light {
            Some(([210, 220, 240], 0.55))
        } else {
            Some(([255, 255, 255], 0.22))
        };
        let accent = if light { [77, 107, 254] } else { ACCENT };
        let label_col = if light { [28, 32, 44] } else { TEXT_MUTED };

        let mut c = Canvas::new(w, h);
        c.k = s;
        fill_rounded_rect(
            &mut c,
            0.5,
            0.5,
            w as f32 - 1.0,
            h as f32 - 1.0,
            h as f32 * 0.5,
            pill_bg,
            pill_alpha,
            rim,
        );
        // Thin left vertical accent bar
        fill_rounded_rect(
            &mut c,
            8.0 * s,
            7.0 * s,
            bar_w,
            h as f32 - 14.0 * s,
            bar_w * 0.5,
            accent,
            0.95,
            None,
        );
        // Rotating arc spinner
        let spin_cx = pad_x + bar_w + gap * 0.5 + spin_r;
        let spin_cy = h as f32 * 0.5;
        draw_spinner(&mut c, spin_cx, spin_cy, spin_r, 1.9 * s, phase);
        // Minimal label + accent remaining count
        let text_x = spin_cx + spin_r + gap;
        let text_y = (h as f32 - lh) * 0.5 - 1.0 * s;
        let used = c.text(text_x, text_y, font_sz, 400, label_col, 0.96, Align::Left, label);
        c.text(
            text_x + used,
            text_y,
            font_sz,
            600,
            accent,
            1.0,
            Align::Left,
            &count_str,
        );
        Some(canvas_to_rgba(c))
    })
}

/// Stage 2 world-preparation full-screen minimal curtain (Image 4 style, uniquely JiangChe):
/// deep midnight-indigo radial glow + rounded JiangChe avatar + "Preparing world..."
/// + ultra-thin 2px hairline progress + minimal remaining counter.
pub(crate) fn curtain_painter(made: u64, of: u64, loading_cache: bool, phase: f32) -> Painter {
    Arc::new(move |out_w: u32, out_h: u32| {
        if out_w < 320 || out_h < 200 {
            return None;
        }
        let s = (out_h as f32 / 1080.0).clamp(0.75, 2.0);
        let mut c = Canvas::new(out_w, out_h);
        c.k = s;

        let light = super::is_light_ui();
        let accent = if light { [77, 107, 254] } else { ACCENT };

        // 1. Ambient mesh backdrop (Light: soft pastel periwinkle + warm blush; Dark: deep midnight-indigo aurora)
        let gx = out_w as f32 * 0.72;
        let gy = out_h as f32 * 0.20;
        let gx2 = out_w as f32 * 0.18;
        let gy2 = out_h as f32 * 0.82;
        let inv_r2 = 1.0 / ((out_w.max(out_h) as f32 * 0.72).powi(2));
        for y in 0..out_h {
            let dy = y as f32 - gy;
            let dy2 = dy * dy;
            let dy_b = y as f32 - gy2;
            let dy_b2 = dy_b * dy_b;
            let row = (y * out_w * 4) as usize;
            for x in 0..out_w {
                let dx = x as f32 - gx;
                let g1 = (1.0 - (dx * dx + dy2) * inv_r2).clamp(0.0, 1.0);
                let g1s = g1 * g1;
                let dx_b = x as f32 - gx2;
                let g2 = (1.0 - (dx_b * dx_b + dy_b2) * inv_r2).clamp(0.0, 1.0);
                let g2s = g2 * g2;
                let idx = row + (x * 4) as usize;
                if light {
                    c.px[idx] = (242.0 - g1s * 24.0 + g2s * 12.0).clamp(0.0, 255.0) as u8;
                    c.px[idx + 1] = (245.0 - g1s * 12.0 - g2s * 14.0).clamp(0.0, 255.0) as u8;
                    c.px[idx + 2] = (252.0 + g1s * 3.0 - g2s * 12.0).clamp(0.0, 255.0) as u8;
                } else {
                    c.px[idx] = (7.0 + g1s * 14.0 + g2s * 12.0) as u8;
                    c.px[idx + 1] = (10.0 + g1s * 24.0 + g2s * 10.0) as u8;
                    c.px[idx + 2] = (18.0 + g1s * 40.0 + g2s * 26.0) as u8;
                }
                c.px[idx + 3] = 255;
            }
        }

        let cx = out_w as f32 * 0.5;
        let cy = out_h as f32 * 0.46;

        // 2. Breathing subtle cyan-blue halo behind JiangChe's rounded avatar
        let pulse = 0.5 + 0.5 * (phase * 0.75).sin();
        let draw_av = (AVATAR_SIZE as f32 * s.clamp(0.85, 1.45)).round() as u32;
        let halo_r = draw_av as f32 * (0.78 + 0.08 * pulse);
        let h_pad = (halo_r + 2.0).ceil() as i32;
        for dy in -h_pad..=h_pad {
            for dx in -h_pad..=h_pad {
                let d = (dx as f32).hypot(dy as f32);
                if d < halo_r {
                    let t = 1.0 - d / halo_r;
                    let a = t * t * (0.14 + 0.07 * pulse);
                    blend_premul(
                        &mut c,
                        cx as i32 + dx,
                        cy as i32 + dy,
                        [
                            (f32::from(ACCENT[0]) * a).round() as u8,
                            (f32::from(ACCENT[1]) * a).round() as u8,
                            (f32::from(ACCENT[2]) * a).round() as u8,
                            (255.0 * a).round() as u8,
                        ],
                        1.0,
                    );
                }
            }
        }

        // 3. Blit rounded JiangChe avatar (nearest/bilinear scaled to `draw_av`)
        let av_x0 = (cx - draw_av as f32 * 0.5).round() as i32;
        let av_y0 = (cy - draw_av as f32 * 0.5).round() as i32;
        let inv_scale = AVATAR_SIZE as f32 / draw_av as f32;
        for y in 0..draw_av {
            let sy = ((y as f32 + 0.5) * inv_scale).min(AVATAR_SIZE as f32 - 1.0) as u32;
            for x in 0..draw_av {
                let sx = ((x as f32 + 0.5) * inv_scale).min(AVATAR_SIZE as f32 - 1.0) as u32;
                let si = ((sy * AVATAR_SIZE + sx) * 4) as usize;
                let src = [
                    AVATAR_RGBA[si],
                    AVATAR_RGBA[si + 1],
                    AVATAR_RGBA[si + 2],
                    AVATAR_RGBA[si + 3],
                ];
                blend_premul(&mut c, av_x0 + x as i32, av_y0 + y as i32, src, 1.0);
            }
        }

        let title_col = if light { [20, 22, 30] } else { TEXT_MAIN };
        let track_col = if light { [24, 32, 56] } else { [255, 255, 255] };
        let track_alpha = if light { 0.14 } else { 0.16 };
        let sub_muted = if light { [92, 100, 118] } else { TEXT_MUTED };

        // 4. Minimal title text below avatar
        let title = if loading_cache {
            "Loading scene pipelines..."
        } else {
            "Preparing world..."
        };
        let title_sz = 19.0 * s;
        let (tw, th) = c.measure(title_sz, 400, title);
        let title_y = av_y0 as f32 + draw_av as f32 + 22.0 * s;
        c.text(cx - tw * 0.5, title_y, title_sz, 600, title_col, 0.96, Align::Left, title);

        // 5. Ultra-thin 2.5px hairline progress bar (no bulky bar!)
        let bar_w = 236.0 * s;
        let bar_h = (2.5 * s).max(2.0);
        let bar_x = cx - bar_w * 0.5;
        let bar_y = title_y + th + 16.0 * s;
        fill_rounded_rect(&mut c, bar_x, bar_y, bar_w, bar_h, bar_h * 0.5, track_col, track_alpha, None);
        let frac = if of == 0 { 1.0 } else { (made as f32 / of as f32).clamp(0.02, 1.0) };
        let fill_w = (bar_w * frac).max(bar_h * 2.0);
        fill_rounded_rect(&mut c, bar_x, bar_y, fill_w, bar_h, bar_h * 0.5, accent, 0.96, None);
        // Subtle glowing tip dot
        let tip_x = bar_x + fill_w;
        let tip_y = bar_y + bar_h * 0.5;
        let tip_r = 3.2 * s;
        let tp = tip_r.ceil() as i32 + 1;
        for dy in -tp..=tp {
            for dx in -tp..=tp {
                let d = (dx as f32).hypot(dy as f32);
                if d < tip_r {
                    let a = (1.0 - d / tip_r).powi(2) * 0.85;
                    blend_premul(
                        &mut c,
                        tip_x.round() as i32 + dx,
                        tip_y.round() as i32 + dy,
                        [
                            (255.0 * a) as u8,
                            (255.0 * a) as u8,
                            (255.0 * a) as u8,
                            (255.0 * a) as u8,
                        ],
                        1.0,
                    );
                }
            }
        }

        // 6. Tiny minimal remaining counter below hairline
        let remaining = of.saturating_sub(made);
        let num_str = remaining.to_string();
        let suffix = " left";
        let sub_sz = 13.5 * s;
        let (nw, _) = c.measure(sub_sz, 600, &num_str);
        let (sw, _) = c.measure(sub_sz, 400, suffix);
        let sub_x = cx - (nw + sw) * 0.5;
        let sub_y = bar_y + bar_h + 13.0 * s;
        let used = c.text(sub_x, sub_y, sub_sz, 600, accent, 0.96, Align::Left, &num_str);
        c.text(sub_x + used, sub_y, sub_sz, 400, sub_muted, 0.88, Align::Left, suffix);

        Some(canvas_to_rgba(c))
    })
}

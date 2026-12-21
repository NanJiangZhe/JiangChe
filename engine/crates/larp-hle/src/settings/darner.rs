//! JiangChe Darner Liquid-Glass GDI UI for VODKA:
//! - `font`: Microsoft YaHei UI / Bahnschrift GDI canvas + light/dark liquid-glass palette
//! - `panel`: F3 dual-column Midnight Titanium liquid-glass stats panel (1:1 with preview HTML)
//! - `menu_ui`: F1 Chinese liquid-glass settings & controls menu

pub(crate) mod font;
pub(crate) mod menu_ui;
pub(crate) mod panel;

use std::sync::Arc;

/// Registers the JiangChe Dual-Column Liquid-Glass F3 stats panel renderer with `larp_gpu::overlay`.
/// Applies anti-aliased 16px rounded outer corners + subtle glass rim + top metallic shimmer.
pub(crate) fn stats_painter(p: larp_gpu::overlay::Panel) -> larp_gpu::overlay::Painter {
    Arc::new(move |_w, h| {
        let pct = font::ui_scale(h);
        let lp = font::layout_scale(pct);
        let (canvas, alpha) = panel::render_dual_stats(&p, pct)?;
        let w = canvas.width;
        let ch = canvas.height;
        let mut rgba = canvas.finish();
        let radius = (font::s(16, lp) as f32).min(ch as f32 * 0.45);
        let cx = w as f32 * 0.5;
        let cy = ch as f32 * 0.5;
        let hx = (w as f32 * 0.5 - radius).max(0.0);
        let hy = (ch as f32 * 0.5 - radius).max(0.0);
        let base_a = f32::from(alpha) / 255.0;
        let gloss_x0 = (w as f32 * 0.06) as u32;
        let gloss_x1 = (w as f32 * 0.94) as u32;

        for y in 0..ch {
            for x in 0..w {
                let qx = (x as f32 + 0.5 - cx).abs() - hx;
                let qy = (y as f32 + 0.5 - cy).abs() - hy;
                let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                let inside = (0.5 - dist).clamp(0.0, 1.0);
                let idx = (y * w + x) as usize;
                if inside <= 0.001 {
                    rgba[idx] = [0, 0, 0, 0];
                    continue;
                }
                let mut px = rgba[idx];
                // Subtle 1px translucent glass rim
                let rim = ((dist + 1.2).clamp(0.0, 1.0) * inside) * 0.14;
                if rim > 0.001 {
                    px[0] = (f32::from(px[0]) * (1.0 - rim) + 255.0 * rim).min(255.0) as u8;
                    px[1] = (f32::from(px[1]) * (1.0 - rim) + 255.0 * rim).min(255.0) as u8;
                    px[2] = (f32::from(px[2]) * (1.0 - rim) + 255.0 * rim).min(255.0) as u8;
                }
                // Top 1px metallic gloss shimmer
                if y == 1 && x >= gloss_x0 && x < gloss_x1 {
                    let t = (x - gloss_x0) as f32 / (gloss_x1 - gloss_x0).max(1) as f32;
                    let g = (t * std::f32::consts::PI).sin() * 0.30;
                    px[0] = (f32::from(px[0]) * (1.0 - g) + 255.0 * g).min(255.0) as u8;
                    px[1] = (f32::from(px[1]) * (1.0 - g) + 255.0 * g).min(255.0) as u8;
                    px[2] = (f32::from(px[2]) * (1.0 - g) + 255.0 * g).min(255.0) as u8;
                }
                px[3] = (base_a * inside * 255.0).round() as u8;
                rgba[idx] = px;
            }
        }
        Some((w, ch, rgba))
    })
}

pub(crate) fn menu_painter(view: larp_overlay::SettingsView) -> larp_gpu::overlay::Painter {
    menu_ui::painter(menu_ui::from_settings(&view))
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_overlay::settings::{Control, Row, Setting};

    #[test]
    fn menu_painter_renders_a_picture_at_the_overlay_size() {
        let view = larp_overlay::SettingsView {
            version: "test".into(),
            tabs: vec!["Display".into(), "Controls".into()],
            tab: 0,
            limiter: None,
            fps: Some(60.0),
            vram: None,
            rows: vec![Row::Setting(Setting {
                label: "Test switch".into(),
                control: Control::Switch(true),
                changed: false,
                tag: None,
            })],
            selected: 0,
            scroll: 0.0,
            info: Default::default(),
            status: None,
            hints: vec![],
            hover: None,
        };
        let painter = menu_painter(view);
        for (width, height) in [(1060, 630), (1280, 756), (1696, 1008), (2120, 1260)] {
            let (drawn_width, drawn_height, rgba) =
                painter(width, height).expect("Darner menu painter must render");
            assert_eq!((drawn_width, drawn_height), (width, height));
            assert_eq!(rgba.len(), width as usize * height as usize);
        }
    }
}

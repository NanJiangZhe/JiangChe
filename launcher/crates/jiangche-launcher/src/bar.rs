//! 进度条：一根石墨色的填充配一道扫过的高光；长度未知时改用一根滑动的光带。

use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, Ui, pos2, vec2};

use crate::{theme, tokens};

/// Height of the bars on the pages.
pub const BAR_HEIGHT: f32 = 26.0;

/// A progress bar filled with a pink-to-orange gradient, with its text on top. A light band
/// sweeps across the filled part; with no fraction (length unknown) a band slides along the track.
pub fn gradient_bar(ui: &mut Ui, fraction: Option<f32>, text: &str) {
    sized_bar(ui, fraction, text, BAR_HEIGHT);
}

/// The bar at a chosen height (the launch screen draws a taller one).
pub fn sized_bar(ui: &mut Ui, fraction: Option<f32>, text: &str, height: f32) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    let radius = CornerRadius::same((height / 2.0).min(255.0) as u8);
    let time = ui.input(|i| i.time);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
    let painter = ui.painter().clone();
    // 轻盈半透磨砂进度条底槽（自动适配亮白/暗黑模式）
    painter.rect_filled(rect, radius, theme::track_bg());
    painter.rect_stroke(
        rect,
        radius,
        theme::stroke_soft(),
        egui::StrokeKind::Inside,
    );
    let fill = match fraction {
        Some(f) if f > 0.0 => {
            let width = (rect.width() * f.clamp(0.0, 1.0))
                .max(height)
                .min(rect.width());
            Some((rect.left(), rect.left() + width))
        }
        Some(_) => None,
        None => {
            let (a, b) = crate::anim::moving_band(time, 1.6);
            let x0 = rect.left() + rect.width() * a;
            let x1 = rect.left() + rect.width() * b;
            (x1 - x0 > 1.0).then_some((x0, x1))
        }
    };
    if let Some((fx0, fx1)) = fill {
        let pal = theme::palette();
        // 严格按圆角胶囊半圆弧裁剪填充层（左右起止端绝不突出方角！）
        if let Some(mesh) = theme::pill_band_mesh(rect.shrink(0.5), fx0, fx1, |t| {
            let c = theme::lerp_color(pal.brand, pal.brand_light, t);
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 165)
        }) {
            painter.add(egui::Shape::mesh(mesh));
        }
        if fraction.is_some() {
            let (a, b) = crate::anim::moving_band(time, 1.8);
            let bx0 = fx0 + (fx1 - fx0) * a;
            let bx1 = fx0 + (fx1 - fx0) * b;
            if bx1 - bx0 > 1.0
                && let Some(mesh) = theme::pill_band_mesh(rect.shrink(0.5), bx0, bx1, |t| {
                    let bell = (t * std::f32::consts::PI).sin().max(0.0);
                    Color32::from_white_alpha((72.0 * bell) as u8)
                })
            {
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
    painter.rect_stroke(
        rect,
        radius,
        theme::stroke_soft(),
        egui::StrokeKind::Inside,
    );
    if text.is_empty() {
        return;
    }
    let font = egui::FontId::proportional(tokens::CAPTION + 1.0);
    if !theme::is_light() {
        for offset in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(0.0, -1.0)] {
            painter.text(
                rect.center() + offset,
                egui::Align2::CENTER_CENTER,
                text,
                font.clone(),
                Color32::from_rgba_unmultiplied(6, 6, 7, 200),
            );
        }
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        theme::text(),
    );
}

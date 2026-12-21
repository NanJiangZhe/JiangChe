//! Custom-drawn controls: primary pill button, glass secondary button, pills, toggle switch, and status chips.
//!
//! Built in monochrome: emphasis comes from luminance and hairline borders rather than hue.
//! Every control responds to hover/press and draws a crisp white keyboard focus ring.

use eframe::egui::{
    self, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::theme::{self, lerp_color};
use crate::tokens;

/// Gap between a control and its focus ring.
const FOCUS_GAP: f32 = 3.0;

/// The keyboard focus ring around `rect`, when `response` has the focus.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: CornerRadius) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(FOCUS_GAP),
            radius,
            Stroke::new(2.0_f32, theme::FOCUS),
            StrokeKind::Outside,
        );
    }
}

/// Hover (0..1) and press (0..1) of a control, eased.
fn hover_press(ui: &Ui, response: &Response, enabled: bool) -> (f32, f32) {
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(
        response.id,
        enabled && (response.hovered() || response.has_focus()),
        tokens::HOVER_TIME,
    );
    let press = ctx.animate_bool_with_time(
        response.id.with("press"),
        enabled && response.is_pointer_button_down_on(),
        0.08,
    );
    (hover, press)
}

fn pill_radius(rect: Rect) -> CornerRadius {
    CornerRadius::same((rect.height() / 2.0).min(255.0) as u8)
}

/// Primary button: near-white solid capsule with near-black label; soft glow on hover, slight press sink.
pub fn glow_button(
    ui: &mut Ui,
    enabled: bool,
    label: &str,
    min_size: egui::Vec2,
    pulsing: bool,
) -> Response {
    let big = min_size.y > 48.0;
    let font = egui::FontId::proportional(if big { 22.0 } else { tokens::BODY });
    // Placeholder color during layout; actual tint is applied in paint() so disabled state updates properly.
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(
        min_size.x.max(text.size().x + tokens::XL + tokens::M),
        min_size.y.max(text.size().y + tokens::M),
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    // Reserve `HALO` pixels around the button so the outer glow never bleeds onto neighbors; clip to match.
    const HALO: f32 = 12.0;
    let (outer, response) = ui.allocate_exact_size(size + vec2(HALO, HALO) * 2.0, sense);
    let rect = Rect::from_center_size(outer.center(), size);
    let (hover, press) = hover_press(ui, &response, enabled);
    let jelly = crate::jelly_glass::update_widget(
        ui.ctx(),
        response.id.with("jelly_glow"),
        rect,
        crate::jelly_glass::Input {
            hovered: enabled && response.hovered(),
            pressed: enabled && response.is_pointer_button_down_on(),
            focused: enabled && response.has_focus(),
            disabled: !enabled,
            ..Default::default()
        },
    );
    let pulse = if pulsing && enabled {
        ui.ctx().request_repaint();
        crate::anim::pulse(ui.input(|i| i.time), 1.4)
    } else {
        0.0
    };
    let body = jelly.lens.transform_rect(rect);
    let base_rect = jelly.base.transform_rect(rect);
    let radius = pill_radius(body);
    let painter = ui.painter().with_clip_rect(outer);
    if enabled && !theme::is_light() {
        // Subtle outer lens glow in dark mode; kept clean without white halo in light frosted mode.
        let idle = 0.02 * (ui.input(|i| i.time) as f32 * 1.1).sin() + 0.02;
        let strength = 0.08 + idle + 0.22 * hover + 0.30 * pulse - 0.06 * press;
        for layer in 1..=2_u8 {
            let alpha = (strength.max(0.0) * 42.0 / f32::from(layer)).min(255.0) as u8;
            painter.rect_filled(
                body.expand(f32::from(layer) * 3.0),
                CornerRadius::same(radius.nw.saturating_add(layer * 3)),
                Color32::from_white_alpha(alpha),
            );
        }
    }
    if enabled {
        // 3D Fresnel liquid glass primary button: high-contrast obsidian pill in light mode, tinted glass in dark mode.
        let glass_intensity = 1.12 + 0.34 * hover + 0.14 * jelly.pressure;
        let bevel = if big { 9.5 } else { 7.5 };
        painter.extend(theme::liquid_glass_shapes(
            body,
            f32::from(radius.nw),
            bevel,
            glass_intensity,
            true,
        ));
        if hover > 0.02 {
            theme::paint_cursor_caustic(
                &painter,
                body,
                f32::from(radius.nw),
                ui.input(|i| i.pointer.hover_pos()),
                hover,
            );
        }
    } else {
        painter.rect_filled(body, radius, theme::BUTTON_OFF);
        painter.rect_stroke(
            body,
            radius,
            theme::stroke_soft(),
            StrokeKind::Inside,
        );
    }
    let text_color = if enabled {
        Color32::WHITE
    } else {
        theme::text_muted()
    };
    painter.galley(base_rect.center() - text.size() / 2.0, text, text_color);
    focus_ring(ui, &response, body, radius);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Cinematic hero pure-white Apple pill CTA (`#FFFFFF` fill + `#111114` ink, subtle hover lift).
pub fn hero_play_button(
    ui: &mut Ui,
    enabled: bool,
    label: &str,
    min_size: egui::Vec2,
    pulsing: bool,
) -> Response {
    let font = egui::FontId::proportional(16.0);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(
        min_size.x.max(text.size().x + 48.0),
        min_size.y.max(46.0),
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let (hover, press) = hover_press(ui, &response, enabled);
    if pulsing && enabled {
        ui.ctx().request_repaint();
    }
    let lift = -1.5 * hover + 1.5 * press;
    let body = rect.translate(vec2(0.0, lift));
    let radius = pill_radius(body);
    let painter = ui.painter();

    if enabled {
        // Soft cinematic contact shadow
        painter.rect_filled(
            body.translate(vec2(0.0, 4.0 + 2.0 * hover)).expand(1.0),
            CornerRadius::same(radius.nw.saturating_add(1)),
            Color32::from_black_alpha((72.0 + 28.0 * hover) as u8),
        );
        let fill = if press > 0.3 {
            Color32::from_rgb(0xeb, 0xeb, 0xf0)
        } else if hover > 0.1 {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 245)
        };
        painter.rect_filled(body, radius, fill);
        painter.rect_stroke(
            body,
            radius,
            Stroke::new(1.0, Color32::from_white_alpha(230)),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(body, radius, Color32::from_rgba_unmultiplied(255, 255, 255, 96));
        painter.rect_stroke(
            body,
            radius,
            Stroke::new(1.0, Color32::from_white_alpha(64)),
            StrokeKind::Inside,
        );
    }

    let ink = if enabled {
        Color32::from_rgb(0x11, 0x11, 0x14)
    } else {
        Color32::from_rgba_unmultiplied(17, 17, 20, 140)
    };
    painter.galley(body.center() - text.size() / 2.0, text, ink);
    focus_ring(ui, &response, body, radius);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Cinematic hero dark frosted liquid-glass secondary button.
pub fn hero_glass_button(ui: &mut Ui, enabled: bool, label: &str) -> Response {
    let font = egui::FontId::proportional(14.0);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(text.size().x + 34.0, 44.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let (hover, press) = hover_press(ui, &response, enabled);
    let body = rect.translate(vec2(0.0, -1.0 * hover + 1.0 * press));
    let radius = pill_radius(body);
    let painter = ui.painter();

    let fill_a = if enabled {
        (40.0 + 26.0 * hover - 8.0 * press).clamp(24.0, 76.0) as u8
    } else {
        20
    };
    painter.rect_filled(body, radius, Color32::from_rgba_unmultiplied(18, 20, 26, 92));
    painter.rect_filled(body, radius, Color32::from_white_alpha(fill_a));
    painter.rect_stroke(
        body,
        radius,
        Stroke::new(
            1.0,
            Color32::from_white_alpha((72.0 + 48.0 * hover).min(130.0) as u8),
        ),
        StrokeKind::Inside,
    );
    let ink = if enabled {
        Color32::WHITE
    } else {
        Color32::from_white_alpha(120)
    };
    painter.galley(body.center() - text.size() / 2.0, text, ink);
    focus_ring(ui, &response, body, radius);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Cinematic hero top frosted glass status chip.
pub fn hero_chip(ui: &mut Ui, status: Status, text: &str, tooltip: &str) -> Response {
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 36.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id, response.hovered(), tokens::HOVER_TIME);
    let body = rect.translate(vec2(0.0, -1.5 * hover));
    let radius = pill_radius(body);
    let painter = ui.painter();

    painter.rect_filled(
        body,
        radius,
        Color32::from_rgba_unmultiplied(16, 18, 24, (118.0 + 28.0 * hover) as u8),
    );
    painter.rect_stroke(
        body,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha((54.0 + 36.0 * hover) as u8)),
        StrokeKind::Inside,
    );
    painter.circle_filled(pos2(body.left() + 14.0, body.center().y), 3.5, status.color());
    painter.galley(
        pos2(body.left() + 24.0, body.center().y - galley.size().y / 2.0),
        galley,
        Color32::from_rgb(0xf5, 0xf5, 0xf7),
    );
    response.on_hover_text(tooltip)
}

/// Apple Studio secondary pill button: crisp white ceramic / dark graphite with 1 px hairline border.
pub fn secondary_button(ui: &mut Ui, enabled: bool, label: &str) -> Response {
    let font = egui::FontId::proportional(tokens::BODY);
    let color = if enabled {
        theme::text()
    } else {
        theme::text_faint()
    };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(text.size().x + tokens::L + tokens::S, 34.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let (hover, press) = hover_press(ui, &response, enabled);
    let body = rect.translate(vec2(0.0, 0.5 * press));
    let radius = pill_radius(body);
    let painter = ui.painter();
    let light = theme::is_light();

    if enabled {
        let fill = if light {
            if press > 0.2 {
                Color32::from_rgba_unmultiplied(235, 235, 240, 245)
            } else if hover > 0.1 {
                Color32::from_rgba_unmultiplied(255, 255, 255, 255)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 224)
            }
        } else {
            let a = (14.0 + 14.0 * hover - 4.0 * press).clamp(10.0, 32.0) as u8;
            Color32::from_white_alpha(a)
        };
        let stroke_col = if light {
            Color32::from_rgba_unmultiplied(17, 17, 20, (18.0 + 14.0 * hover) as u8)
        } else {
            Color32::from_white_alpha((24.0 + 20.0 * hover) as u8)
        };
        painter.rect_filled(body, radius, fill);
        painter.rect_stroke(body, radius, Stroke::new(1.0_f32, stroke_col), StrokeKind::Inside);
    } else {
        painter.rect_filled(body, radius, theme::surface_inset());
        painter.rect_stroke(body, radius, theme::stroke_soft(), StrokeKind::Inside);
    }
    painter.galley(body.center() - text.size() / 2.0, text, color);
    focus_ring(ui, &response, body, radius);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Borderless soft-tinted Apple-style status badge pill.
pub fn soft_badge(ui: &mut Ui, text: &str, color: Color32) {
    let font = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 16.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let radius = pill_radius(rect);
    ui.painter()
        .rect_filled(rect, radius, theme::semantic_tint(color));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Apple Tahoe segmented pill controller (shared track + sliding white/graphite active thumb).
pub fn segmented_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    items: &[(T, &str)],
    current: T,
) -> Option<T> {
    let light = theme::is_light();
    let mut picked = None;
    let slot = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(val, label) in items {
                    let selected = val == current;
                    let font = egui::FontId::proportional(12.5);
                    let galley = ui.painter().layout_no_wrap(
                        label.to_string(),
                        font,
                        Color32::PLACEHOLDER,
                    );
                    let sz = vec2(galley.size().x + 24.0, 28.0);
                    let (rect, r) = ui.allocate_exact_size(sz, Sense::click());
                    let cr = CornerRadius::same(14);
                    if selected {
                        if light {
                            ui.painter().rect_filled(
                                rect.translate(vec2(0.0, 1.5)),
                                cr,
                                Color32::from_rgba_unmultiplied(17, 17, 20, 16),
                            );
                        }
                        ui.painter().rect_filled(
                            rect,
                            cr,
                            if light {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0x2c, 0x2e, 0x36)
                            },
                        );
                        ui.painter().rect_stroke(
                            rect,
                            cr,
                            Stroke::new(
                                1.0_f32,
                                if light {
                                    Color32::from_rgba_unmultiplied(17, 17, 20, 14)
                                } else {
                                    Color32::from_white_alpha(26)
                                },
                            ),
                            StrokeKind::Inside,
                        );
                    } else if r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            cr,
                            if light {
                                Color32::from_rgba_unmultiplied(17, 17, 20, 10)
                            } else {
                                Color32::from_white_alpha(14)
                            },
                        );
                    }
                    let fg = if selected || r.hovered() {
                        theme::text()
                    } else {
                        theme::text_muted()
                    };
                    ui.painter()
                        .galley(rect.center() - galley.size() / 2.0, galley, fg);
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !selected {
                        picked = Some(val);
                    }
                }
            });
        });
    let nr = resp.response.rect;
    let track_r = CornerRadius::same((nr.height() * 0.5) as u8);
    let track_fill = if light {
        Color32::from_rgba_unmultiplied(17, 17, 20, 14)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    };
    ui.painter().set(
        slot,
        egui::Shape::Vec(vec![egui::Shape::rect_filled(nr, track_r, track_fill)]),
    );
    picked
}

/// Liquid sheen sweeping left-to-right, clipped tightly to the capsule silhouette.
fn sheen(ui: &Ui, body: Rect, strength: f32) {
    let time = ui.input(|i| i.time) as f32;
    let phase = (time * 0.55) % 1.0;
    let width = body.width() * 0.32;
    let x0 = body.left() - width + (body.width() + width) * phase;
    let x1 = x0 + width;
    let max_alpha = 36.0 * strength;
    if let Some(mesh) = theme::pill_band_mesh(body.shrink(0.5), x0, x1, |t| {
        // Smooth sine arch: 0 at both edges, brightest in the center
        let bell = (t * std::f32::consts::PI).sin().max(0.0);
        Color32::from_white_alpha((max_alpha * bell) as u8)
    }) {
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

/// A choice or tab as a pill; returns true when clicked.
///
/// Selected = solid near-white with near-black text; unselected = glass.
pub fn pill(ui: &mut Ui, selected: bool, label: &str) -> bool {
    let font = egui::FontId::proportional(tokens::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(text.size().x + tokens::L + tokens::S, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (hover, press) = hover_press(ui, &response, true);
    let jelly = crate::jelly_glass::update_widget(
        ui.ctx(),
        response.id.with("jelly_pill"),
        rect,
        crate::jelly_glass::Input {
            hovered: response.hovered(),
            pressed: response.is_pointer_button_down_on(),
            focused: response.has_focus(),
            ..Default::default()
        },
    );
    // Smooth selection pop + spring rebound.
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id.with("selected"), selected, 0.16);
    let pop = 0.96 + 0.04 * on;
    let scaled = Rect::from_center_size(rect.center(), size * pop);
    let body = jelly.lens.transform_rect(scaled);
    let radius = pill_radius(body);
    let painter = ui.painter();
    let light = theme::is_light();
    if light {
        // Soft mist titanium light segmented pill: subtle stone track, white ceramic active pill with Apple blue border.
        if on > 0.05 {
            painter.rect_filled(
                body.translate(vec2(0.0, 2.0)),
                radius,
                Color32::from_rgba_unmultiplied(20, 24, 34, (20.0 * on) as u8),
            );
            painter.rect_filled(
                body,
                radius,
                Color32::from_rgba_unmultiplied(0xfb, 0xfc, 0xfe, (215.0 + 40.0 * on).min(255.0) as u8),
            );
            painter.rect_stroke(
                body,
                radius,
                Stroke::new(
                    1.2_f32,
                    Color32::from_rgba_unmultiplied(0x00, 0x71, 0xe3, (150.0 * on) as u8),
                ),
                StrokeKind::Inside,
            );
        } else {
            let idle_a = (15.0 + 12.0 * hover - 4.0 * press).clamp(11.0, 32.0) as u8;
            painter.rect_filled(
                body,
                radius,
                Color32::from_rgba_unmultiplied(20, 24, 34, idle_a),
            );
            painter.rect_stroke(
                body,
                radius,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 24, 34, 16)),
                StrokeKind::Inside,
            );
        }
        let ink = lerp_color(
            lerp_color(theme::text_muted(), theme::text(), hover),
            Color32::from_rgb(0x00, 0x58, 0xb8),
            on,
        );
        painter.galley(body.center() - text.size() / 2.0, text, ink);
    } else {
        // Midnight titanium Apple Pro active pill: deep sapphire glass with crisp blue border and white ink.
        if on > 0.05 {
            painter.rect_filled(
                body,
                radius,
                Color32::from_rgba_unmultiplied(0x0a, 0x84, 0xff, (52.0 * on) as u8),
            );
            painter.rect_stroke(
                body,
                radius,
                Stroke::new(
                    1.2_f32,
                    Color32::from_rgba_unmultiplied(0x40, 0x9c, 0xff, (185.0 * on) as u8),
                ),
                StrokeKind::Inside,
            );
        } else {
            let a = (11.0 + 14.0 * hover - 4.0 * press).clamp(8.0, 28.0) as u8;
            painter.rect_filled(body, radius, Color32::from_white_alpha(a));
            painter.rect_stroke(
                body,
                radius,
                Stroke::new(1.0_f32, Color32::from_white_alpha((18.0 + 18.0 * hover) as u8)),
                StrokeKind::Inside,
            );
        }
        let ink = lerp_color(
            lerp_color(theme::text_muted(), theme::text(), hover),
            Color32::WHITE,
            on,
        );
        painter.galley(body.center() - text.size() / 2.0, text, ink);
    }
    focus_ring(ui, &response, body, radius);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Disabled locked pill: non-interactive, shows lock reason on hover (e.g. Smooth Motion vs DLSS mutual exclusion).
pub fn pill_locked(ui: &mut Ui, label: &str, tooltip: &str) {
    let font = egui::FontId::proportional(tokens::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(text.size().x + tokens::L + tokens::S, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let radius = pill_radius(rect);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        radius,
        if theme::is_light() {
            Color32::from_rgba_unmultiplied(0x14, 0x18, 0x24, 14)
        } else {
            Color32::from_white_alpha(9)
        },
    );
    painter.rect_stroke(rect, radius, theme::stroke_soft(), StrokeKind::Inside);
    painter.galley(rect.center() - text.size() / 2.0, text, theme::text_faint());
    response.on_hover_text(tooltip);
}

/// What a status chip says about its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Good,
    Warn,
    Bad,
}

impl Status {
    pub fn color(self) -> Color32 {
        match self {
            Status::Good => theme::good(),
            Status::Warn => theme::warn(),
            Status::Bad => theme::bad(),
        }
    }
}

/// The status icon: a check, an exclamation mark or a cross on a coloured disc.
pub fn status_icon(painter: &egui::Painter, center: egui::Pos2, r: f32, status: Status) {
    painter.circle_filled(center, r, status.color());
    let ink = Stroke::new((r / 4.0).max(1.5), theme::ON_ACCENT);
    let k = r * 0.45;
    match status {
        Status::Good => {
            let a = pos2(center.x - k, center.y);
            let b = pos2(center.x - k * 0.25, center.y + k * 0.7);
            let c = pos2(center.x + k, center.y - k * 0.6);
            painter.line_segment([a, b], ink);
            painter.line_segment([b, c], ink);
        }
        Status::Warn => {
            painter.line_segment(
                [
                    pos2(center.x, center.y - k),
                    pos2(center.x, center.y + k * 0.25),
                ],
                ink,
            );
            painter.circle_filled(
                pos2(center.x, center.y + k * 0.8),
                ink.width * 0.6,
                ink.color,
            );
        }
        Status::Bad => {
            let d = k * 0.8;
            painter.line_segment(
                [
                    pos2(center.x - d, center.y - d),
                    pos2(center.x + d, center.y + d),
                ],
                ink,
            );
            painter.line_segment(
                [
                    pos2(center.x - d, center.y + d),
                    pos2(center.x + d, center.y - d),
                ],
                ink,
            );
        }
    }
}

/// A status chip: a small coloured dot and a short text on a glass pill.
pub fn chip(ui: &mut Ui, status: Status, text: &str, tooltip: &str) -> Response {
    let font = egui::FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 42.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id, response.hovered(), tokens::HOVER_TIME);
    let body = rect.translate(vec2(0.0, -2.0 * hover));
    let radius = pill_radius(body);
    let painter = ui.painter();
    painter.extend(theme::liquid_glass_shapes(
        body,
        f32::from(radius.nw),
        4.5,
        0.52 + 0.28 * hover,
        false,
    ));
    // Quiet status dot instead of a heavy colored disc.
    painter.circle_filled(pos2(body.left() + 16.0, body.center().y), 3.5, status.color());
    painter.galley(
        pos2(body.left() + 28.0, body.center().y - galley.size().y / 2.0),
        galley,
        theme::text(),
    );
    response.on_hover_text(tooltip)
}

/// Disabled grayed-out toggle explaining why another setting currently overrides this one
/// (e.g. hardware RT overrides ambient camera/normal mode) instead of hiding the control.
pub fn toggle_locked(ui: &mut Ui, tooltip: &str) {
    let size = vec2(46.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let radius = CornerRadius::same(13);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::GLASS);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_white_alpha(16)),
        StrokeKind::Inside,
    );
    painter.circle_filled(pos2(rect.left() + 13.0, rect.center().y), 9.5, theme::TEXT_MUTED);
    response.on_hover_text(tooltip);
}

/// Liquid glass toggle switch: crisp matte at rest, morphs into a refracting droplet while pressed/dragged.
pub fn toggle(ui: &mut Ui, value: &mut bool) -> bool {
    let size = vec2(48.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    let flipped = response.clicked();
    if flipped {
        *value = !*value;
        response.mark_changed();
    }
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id, *value, tokens::HOVER_TIME);
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let active = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.09,
    );
    let radius = CornerRadius::same(13);
    let painter = ui.painter();
    // Native Apple toggle track: soft translucent off, system green #28CD41 on
    let active_fill = if theme::is_light() {
        Color32::from_rgb(0x28, 0xcd, 0x41)
    } else {
        Color32::from_rgb(0x30, 0xd1, 0x58)
    };
    let off_fill = if theme::is_light() {
        Color32::from_rgba_unmultiplied(0x11, 0x11, 0x14, (36.0 + 14.0 * hover) as u8)
    } else {
        Color32::from_white_alpha((32.0 + 16.0 * hover) as u8)
    };
    if on > 0.02 {
        painter.rect_filled(rect, radius, off_fill);
        painter.rect_filled(
            rect,
            radius,
            Color32::from_rgba_unmultiplied(
                active_fill.r(),
                active_fill.g(),
                active_fill.b(),
                (238.0 * on) as u8,
            ),
        );
        painter.rect_filled(
            rect,
            radius,
            Color32::from_white_alpha((28.0 * on) as u8),
        );
    } else {
        painter.rect_filled(rect, radius, off_fill);
    }
    painter.rect_stroke(
        rect,
        radius,
        if theme::is_light() {
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x18, 0x20, 0x38, 34))
        } else {
            Stroke::new(1.0_f32, Color32::from_white_alpha(48 + (64.0 * on) as u8))
        },
        StrokeKind::Inside,
    );
    let x = rect.left() + 13.0 + (rect.width() - 26.0) * on;
    let center = pos2(x, rect.center().y);
    let glass_morph = (active * 1.0).max(hover * 0.65);
    if glass_morph > 0.05 {
        // Morph into a translucent liquid glass droplet during interaction
        let lens_r = 9.5 + 2.5 * glass_morph;
        let lens_rect = Rect::from_center_size(center, vec2(lens_r * 2.15, lens_r * 1.9));
        let lens_radius = CornerRadius::same((lens_r * 0.95) as u8);
        painter.rect_filled(
            lens_rect,
            lens_radius,
            Color32::from_rgba_unmultiplied(
                0xff,
                0xff,
                0xff,
                (215.0 - 40.0 * active).clamp(150.0, 240.0) as u8,
            ),
        );
        painter.rect_stroke(
            lens_rect,
            lens_radius,
            Stroke::new(1.1_f32, Color32::from_white_alpha((195.0 * glass_morph) as u8)),
            StrokeKind::Inside,
        );
        painter.circle_filled(
            pos2(center.x - 2.0, center.y - lens_r * 0.34),
            2.0,
            Color32::from_white_alpha((185.0 * glass_morph) as u8),
        );
    } else {
        painter.circle_filled(center, 9.5, Color32::from_rgba_unmultiplied(255, 255, 255, 245));
    }
    focus_ring(ui, &response, rect, radius);
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    flipped
}

/// Circular icon badge (obsidian dark / frosted glass light).
pub fn icon_badge(ui: &mut Ui, glyph: &str, dark_fill: bool, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let r = size * 0.5;
    let painter = ui.painter();
    let (bg, fg) = if dark_fill {
        if theme::is_light() {
            (Color32::from_rgb(0x16, 0x18, 0x20), Color32::WHITE)
        } else {
            (Color32::from_rgba_unmultiplied(255, 255, 255, 232), Color32::from_rgb(0x10, 0x12, 0x18))
        }
    } else if theme::is_light() {
        (Color32::from_rgba_unmultiplied(255, 255, 255, 210), theme::text())
    } else {
        (Color32::from_rgba_unmultiplied(255, 255, 255, 24), Color32::WHITE)
    };
    painter.circle_filled(rect.center(), r, bg);
    painter.circle_stroke(rect.center(), r, theme::stroke_soft());
    let font = egui::FontId::proportional((size * 0.44).clamp(11.0, 18.0));
    let galley = painter.layout_no_wrap(glyph.to_string(), font, fg);
    painter.galley(rect.center() - galley.size() * 0.5, galley, fg);
    response
}

/// Bento card header (bold title + muted subtitle).
pub fn bento_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(18.0).strong().color(theme::text()));
    if !subtitle.is_empty() {
        ui.label(egui::RichText::new(subtitle).size(12.5).color(theme::text_muted()));
    }
    ui.add_space(tokens::S);
}

/// Bento metric progress row (circular icon badge + title & gradient bar + bold value).
pub fn bento_metric_row(
    ui: &mut Ui,
    glyph: &str,
    title: &str,
    value_text: &str,
    progress: f32,
    tint: theme::BentoTint,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        icon_badge(ui, glyph, true, 32.0);
        let right_w = 72.0;
        let bar_w = (ui.available_width() - right_w - 16.0).max(80.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.label(egui::RichText::new(title).size(13.5).strong().color(theme::text()));
            let (bar_rect, _) = ui.allocate_exact_size(vec2(bar_w, 6.0), Sense::hover());
            let track = if theme::is_light() {
                Color32::from_rgba_unmultiplied(0x18, 0x20, 0x38, 22)
            } else {
                Color32::from_white_alpha(26)
            };
            ui.painter().rect_filled(bar_rect, CornerRadius::same(3), track);
            let frac = progress.clamp(0.04, 1.0);
            let fill_rect = Rect::from_min_size(bar_rect.min, vec2(bar_rect.width() * frac, bar_rect.height()));
            ui.painter().rect_filled(fill_rect, CornerRadius::same(3), tint.accent());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value_text).size(17.0).strong().color(theme::text()));
        });
    });
}

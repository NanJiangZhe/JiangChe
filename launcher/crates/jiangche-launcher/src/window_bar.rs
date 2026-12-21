//! Custom window bar: draws title, dragging, and min/max/close controls for the borderless window.
//!
//! Replacing the OS titlebar keeps the entire window in one unified visual system.
//! Tradeoffs handled in this file:
//! * Dragging uses `ViewportCommand::StartDrag` (native HTCAPTION, keeping snap and double-click maximize);
//! * Eight-way edge/corner resizing uses `BeginResize`;
//! * Windows 11 rounded corners and shadow are requested explicitly via DWM.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, Ui, vec2,
};

use crate::app::App;
use crate::theme;

/// Window bar height (pt), matching the unified top navigation bar.
pub const HEIGHT: f32 = crate::ui_chrome::TOP_NAV_HEIGHT;
/// Width of one window control button.
const BUTTON_WIDTH: f32 = 46.0;
/// Thickness of edge resize hit zones.
const EDGE: f32 = 4.0;
/// Side length of corner resize hit zones.
const CORNER: f32 = 14.0;
/// Font size for window bar text (smaller than body so it never competes with page titles).
const TITLE_SIZE: f32 = 12.5;
/// Spacing between title segments.
const TITLE_GAP: f32 = 9.0;

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Draws the window bar: name + version + contact QQ on the left, three buttons on the right, draggable background.
pub fn title_bar(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let buttons = BUTTON_WIDTH * 3.0;
    let drag_rect = Rect::from_min_max(full.min, eframe::egui::pos2(full.right() - buttons, full.bottom()));
    let drag = ui.interact(
        drag_rect,
        egui::Id::new("title-bar-drag"),
        Sense::click_and_drag(),
    );
    let maximized = is_maximized(ui.ctx());
    if drag.drag_started() && !maximized {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }

    // Subtle title + inline version so users can read their build version immediately.
    let name = format!("{}  v{}", crate::about::BRAND_TITLE, crate::about::VERSION);
    let name_rect = paint_title(ui, full.left(), full.center().y, name, theme::text_faint());
    let dot = paint_title(
        ui,
        name_rect.right() + TITLE_GAP,
        full.center().y,
        "·".to_owned(),
        theme::text_faint(),
    );

    // Contact info: click to copy the support number without mistyping.
    let qq = format!("QQ {}", crate::about::QQ);
    let galley = ui.painter().layout_no_wrap(
        qq,
        FontId::proportional(TITLE_SIZE),
        Color32::PLACEHOLDER,
    );
    let qq_rect = Rect::from_min_size(
        eframe::egui::pos2(dot.right() + TITLE_GAP, full.center().y - galley.size().y / 2.0),
        galley.size(),
    );
    // Allow dragging the window directly from the title text as well.
    let response = ui.interact(
        qq_rect,
        egui::Id::new("title-bar-qq"),
        Sense::click_and_drag(),
    );
    if response.drag_started() && !maximized {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    ui.painter().galley(
        qq_rect.min,
        galley,
        theme::lerp_color(theme::text_muted(), theme::text(), hover),
    );
    if response.clicked() {
        ui.ctx().copy_text(crate::about::QQ.to_owned());
        app.notice = Some(format!("QQ {} copied to clipboard", crate::about::QQ));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Click to copy QQ number");

    let glyphs = [
        Glyph::Minimize,
        if maximized {
            Glyph::Restore
        } else {
            Glyph::Maximize
        },
        Glyph::Close,
    ];
    for (index, glyph) in glyphs.into_iter().enumerate() {
        let left = full.right() - buttons + index as f32 * BUTTON_WIDTH;
        let rect = Rect::from_min_size(
            eframe::egui::pos2(left, full.top()),
            vec2(BUTTON_WIDTH, full.height()),
        );
        let response = ui.interact(rect, egui::Id::new(("window-button", index)), Sense::click());
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12);
        if hover > 0.0 {
            let hover_fill = if theme::is_light() {
                Color32::from_rgba_unmultiplied(0x16, 0x1c, 0x2c, (22.0 * hover).round() as u8)
            } else {
                Color32::from_white_alpha((30.0 * hover).round() as u8)
            };
            ui.painter().rect_filled(rect, CornerRadius::ZERO, hover_fill);
        }
        paint_glyph(
            ui.painter(),
            rect.center(),
            glyph,
            theme::lerp_color(theme::text_muted(), theme::text(), hover),
        );
        if response.clicked() {
            match glyph {
                Glyph::Minimize => ui
                    .ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                Glyph::Maximize | Glyph::Restore => ui.ctx().send_viewport_cmd(
                    egui::ViewportCommand::Maximized(matches!(glyph, Glyph::Maximize)),
                ),
                Glyph::Close => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
}

/// Reusable drag hit zone for the unified top nav bar (supports drag and double-click maximize/restore).
pub fn drag_background(ui: &mut Ui, rect: Rect) {
    let drag = ui.interact(
        rect,
        egui::Id::new("unified-top-bar-drag"),
        Sense::click_and_drag(),
    );
    let maximized = is_maximized(ui.ctx());
    if drag.drag_started() && !maximized {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// Compact window control buttons (min / max / close) for the unified top nav bar.
/// When `busy_closing` is true, the first close click warns and a second click within 4 s exits.
pub fn window_controls(ui: &mut Ui, busy_closing: bool) -> Option<&'static str> {
    window_controls_inner(ui, busy_closing, false)
}

/// Light-on-dark window control buttons for full-screen dark overlays (splash / preload screen).
pub fn window_controls_on_dark(ui: &mut Ui, busy_closing: bool) -> Option<&'static str> {
    window_controls_inner(ui, busy_closing, true)
}

fn window_controls_inner(ui: &mut Ui, busy_closing: bool, force_dark: bool) -> Option<&'static str> {
    let maximized = is_maximized(ui.ctx());
    let glyphs = [
        Glyph::Minimize,
        if maximized {
            Glyph::Restore
        } else {
            Glyph::Maximize
        },
        Glyph::Close,
    ];
    let mut warn_msg = None;
    // Fixed 94 px width forced left-to-right (- [] x) so outer right_to_left layouts never reverse or stretch it.
    ui.allocate_ui_with_layout(
        vec2(94.0, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (index, glyph) in glyphs.into_iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(response.id.with(index), response.hovered(), 0.12);
                if hover > 0.0 {
                    let hover_fill = if matches!(glyph, Glyph::Close) {
                        Color32::from_rgba_unmultiplied(0xff, 0x3b, 0x30, (210.0 * hover).round() as u8)
                    } else if !force_dark && theme::is_light() {
                        Color32::from_rgba_unmultiplied(17, 17, 20, (18.0 * hover).round() as u8)
                    } else {
                        Color32::from_white_alpha((32.0 * hover).round() as u8)
                    };
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(8), hover_fill);
                }
                let ink = if matches!(glyph, Glyph::Close) && hover > 0.3 {
                    Color32::WHITE
                } else if force_dark {
                    theme::lerp_color(Color32::from_white_alpha(185), Color32::WHITE, hover)
                } else {
                    theme::lerp_color(theme::text_muted(), theme::text(), hover)
                };
                paint_glyph(ui.painter(), rect.center(), glyph, ink);
                if response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    match glyph {
                        Glyph::Minimize => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                        Glyph::Maximize | Glyph::Restore => ui.ctx().send_viewport_cmd(
                            egui::ViewportCommand::Maximized(matches!(glyph, Glyph::Maximize)),
                        ),
                        Glyph::Close => {
                            if busy_closing {
                                let now = ui.input(|i| i.time);
                                let id = egui::Id::new("window-close-arm-ts");
                                let prev: f64 =
                                    ui.ctx().data(|d| d.get_temp(id)).unwrap_or(-100.0);
                                if now - prev <= 4.0 {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                } else {
                                    ui.ctx().data_mut(|d| d.insert_temp(id, now));
                                    warn_msg = Some(
                                        "A download or precompile job is running; click close again within 4 seconds to force quit.",
                                    );
                                }
                            } else {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                    }
                }
            }
        },
    );
    warn_msg
}

/// Paints one text segment in the window bar and returns its rect for sequential layout.
fn paint_title(ui: &Ui, left: f32, center_y: f32, text: String, color: Color32) -> Rect {
    let galley = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(TITLE_SIZE), color);
    let rect = Rect::from_min_size(
        eframe::egui::pos2(left, center_y - galley.size().y / 2.0),
        galley.size(),
    );
    ui.painter().galley(rect.min, galley, color);
    rect
}

/// Draws the three glyphs with 1 px strokes so they stay crisp regardless of font coverage.
fn paint_glyph(painter: &egui::Painter, center: eframe::egui::Pos2, glyph: Glyph, ink: Color32) {
    let stroke = Stroke::new(1.0_f32, ink);
    let r = 5.5;
    match glyph {
        Glyph::Minimize => {
            painter.line_segment(
                [
                    eframe::egui::pos2(center.x - r, center.y),
                    eframe::egui::pos2(center.x + r, center.y),
                ],
                stroke,
            );
        }
        Glyph::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(r * 2.0, r * 2.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Glyph::Restore => {
            let back = Rect::from_min_max(
                eframe::egui::pos2(center.x - r + 2.0, center.y - r),
                eframe::egui::pos2(center.x + r, center.y + r - 2.0),
            );
            painter.rect_stroke(back, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            let front = Rect::from_min_max(
                eframe::egui::pos2(center.x - r, center.y - r + 2.0),
                eframe::egui::pos2(center.x + r - 2.0, center.y + r),
            );
            painter.rect_filled(front, CornerRadius::same(1), theme::INK_2);
            painter.rect_stroke(front, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
        }
        Glyph::Close => {
            let d = r - 0.5;
            painter.line_segment(
                [
                    eframe::egui::pos2(center.x - d, center.y - d),
                    eframe::egui::pos2(center.x + d, center.y + d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    eframe::egui::pos2(center.x - d, center.y + d),
                    eframe::egui::pos2(center.x + d, center.y - d),
                ],
                stroke,
            );
        }
    }
}

fn is_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Invisible resize hit zones on all four edges and corners.
pub fn resize_edges(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    let (w, h) = (screen.width(), screen.height());
    let p = |x: f32, y: f32| eframe::egui::pos2(x, y);
    let rect = |x0, y0, x1, y1| Rect::from_min_max(p(x0, y0), p(x1, y1));
    let zones: [(Rect, egui::ResizeDirection, CursorIcon); 8] = [
        (
            rect(screen.left(), screen.top(), screen.right(), screen.top() + EDGE),
            egui::ResizeDirection::North,
            CursorIcon::ResizeNorth,
        ),
        (
            rect(screen.left(), screen.bottom() - EDGE, screen.right(), screen.bottom()),
            egui::ResizeDirection::South,
            CursorIcon::ResizeSouth,
        ),
        (
            rect(screen.left(), screen.top(), screen.left() + EDGE, screen.bottom()),
            egui::ResizeDirection::West,
            CursorIcon::ResizeWest,
        ),
        (
            rect(screen.right() - EDGE, screen.top(), screen.right(), screen.bottom()),
            egui::ResizeDirection::East,
            CursorIcon::ResizeEast,
        ),
        (
            rect(screen.left(), screen.top(), screen.left() + CORNER, screen.top() + CORNER),
            egui::ResizeDirection::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            rect(screen.right() - CORNER, screen.top(), screen.right(), screen.top() + CORNER),
            egui::ResizeDirection::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            rect(screen.left(), screen.bottom() - CORNER, screen.left() + CORNER, screen.bottom()),
            egui::ResizeDirection::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            rect(
                screen.right() - CORNER,
                screen.bottom() - CORNER,
                screen.right(),
                screen.bottom(),
            ),
            egui::ResizeDirection::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
    ];
    let _ = (w, h);
    for (index, (area, direction, cursor)) in zones.into_iter().enumerate() {
        let response = egui::Area::new(egui::Id::new(("resize-zone", index)))
            .order(egui::Order::Foreground)
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                ui.allocate_exact_size(area.size(), Sense::drag())
                    .1
                    .on_hover_cursor(cursor)
            })
            .inner;
        if response.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

/// One-time setup: center window, apply Windows 11 rounding and borderless style.
pub fn prepare(ctx: &egui::Context, frame: &eframe::Frame) {
    let id = egui::Id::new("window-prepared");
    if ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        return;
    }
    let info = ctx.input(|i| i.viewport().clone());
    // Monitor dimensions may be unavailable on frame 0; center once available.
    let (Some(monitor), Some(outer)) = (info.monitor_size, info.outer_rect) else {
        return;
    };
    let pos = eframe::egui::pos2(
        ((monitor.x - outer.width()) / 2.0).max(0.0),
        ((monitor.y - outer.height()) / 2.0).max(0.0),
    );
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
    round_window(frame);
    ctx.data_mut(|d| d.insert_temp(id, true));
}

/// Windows 11 borderless windows default to sharp corners; request DWM rounding and hide the white border.
/// These attributes are absent on Windows 10, so failures are safely ignored.
fn round_window(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(win.hwnd.get() as *mut core::ffi::c_void);
    // 33 = DWMWA_WINDOW_CORNER_PREFERENCE, 2 = DWMWCP_ROUND
    const CORNER: u32 = 33;
    const BORDER: u32 = 34;
    const ROUND: u32 = 2;
    const NO_BORDER: u32 = 0xFFFF_FFFE;
    // SAFETY: sets two DWM attributes on our own freshly created window handle.
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(CORNER as i32),
            std::ptr::from_ref(&ROUND).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(BORDER as i32),
            std::ptr::from_ref(&NO_BORDER).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Window bar must be tall enough to comfortably hit all three buttons.
    #[test]
    fn the_bar_fits_its_buttons() {
        assert!(HEIGHT >= 32.0);
        assert!(BUTTON_WIDTH >= 40.0, "buttons are too narrow to click comfortably");
        assert!(EDGE <= 8.0, "resize edges should not eat into content");
    }
}

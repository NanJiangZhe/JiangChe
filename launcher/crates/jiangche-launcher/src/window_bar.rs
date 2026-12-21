//! 内部窗口栏：无系统边框时，标题、拖动、最小化/最大化/关闭都由自己画。
//!
//! 为什么去掉系统标题栏：系统那一条是浅色/深色跟着系统走、字体和按钮都不受控，夹在我们这套
//! 黑白灰的玻璃界面顶上永远像两个人做的。改成自绘之后，整块窗口只有一个视觉体系。
//!
//! 代价（都在这一个文件里兜住）：
//! * 拖动靠 `ViewportCommand::StartDrag`（走系统 HTCAPTION，所以贴边吸附、双击最大化还在）；
//! * 四边八向的缩放靠 `BeginResize`，因为无边框窗口自己只剩 1 像素的命中区；
//! * Windows 11 的圆角与阴影属于 DWM，无边框窗口默认没有，要显式打开。

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, Ui, vec2,
};

use crate::app::App;
use crate::theme;

/// 窗口栏的高度（点），与一体化顶部导航栏保持完全一致。
pub const HEIGHT: f32 = crate::ui_chrome::TOP_NAV_HEIGHT;
/// 一个窗口按钮的宽度。
const BUTTON_WIDTH: f32 = 46.0;
/// 四边缩放热区厚度。
const EDGE: f32 = 4.0;
/// 四角缩放热区边长。
const CORNER: f32 = 14.0;
/// 窗口栏文字的字号：比正文小一号，它是「这是哪个程序 + 找谁」，不该抢页面标题。
const TITLE_SIZE: f32 = 12.5;
/// 标题里每一段之间的空隙。
const TITLE_GAP: f32 = 9.0;

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// 画窗口栏：名字 + 版本 + 联系 QQ 在左，三个按钮在右，其余空白处可拖动、双击最大化。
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

    // 名字压得很轻：它是「这是哪个程序」，不该和页面标题抢注意力。
    // 版本号跟在同一行后面，小一号——用户问「我这是哪个版本」时不用翻关于页。
    let name = format!("{}  v{}", crate::about::BRAND_TITLE, crate::about::VERSION);
    let name_rect = paint_title(ui, full.left(), full.center().y, name, theme::text_faint());
    let dot = paint_title(
        ui,
        name_rect.right() + TITLE_GAP,
        full.center().y,
        "·".to_owned(),
        theme::text_faint(),
    );

    // 联系方式：发出去的是整合包，玩家遇到问题第一眼要在窗口上看到找谁。
    // 点一下把号复制走，省得手抄错一位。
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
    // 这一小段也要能拖动窗口：用户习惯抓着标题上的字拖，抓不动会以为窗口卡了。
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
        app.notice = Some(format!("QQ {} 已复制，加好友请说明来意", crate::about::QQ));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("点一下复制 QQ 号");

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

/// 供统一顶部导航栏复用的背景拖动热区（支持拖动窗口与双击最大化/还原）。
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

/// 供统一顶部导航栏右侧复用的紧凑极简窗口控制按钮（最小化 / 最大化 / 关闭）。
/// 当 `busy_closing` 为真时，首次点击关闭会弹出防误触提示，4 秒内再次点击才真正退出。
pub fn window_controls(ui: &mut Ui, busy_closing: bool) -> Option<&'static str> {
    window_controls_inner(ui, busy_closing, false)
}

/// 供全屏深色遮罩（如启动/预加载画面）右上角使用的纯浅色窗口控制按钮，不受浅色主题反色影响。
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
    // 固定 94px 宽度并强制从左到右排列（− □ ×），防止外层 right_to_left 布局反转或撑满整行。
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
                                        "当前有下载或预编译任务正在运行，4 秒内再次点击关闭按钮可强制退出。",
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

/// 在窗口栏里画一段文字，返回它占的矩形（用来把下一段接着排下去）。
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

/// 三个按钮的图形都用 1 像素直线画，比字体里的符号更锐利，也不受字体覆盖影响。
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

/// 无边框窗口四边与四角的缩放热区；不画东西，只负责把拖动交给系统。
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

/// 只做一次的准备：窗口居中、Windows 11 的圆角与无边框。
pub fn prepare(ctx: &egui::Context, frame: &eframe::Frame) {
    let id = egui::Id::new("window-prepared");
    if ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        return;
    }
    let info = ctx.input(|i| i.viewport().clone());
    // 显示器尺寸第一帧可能还拿不到，拿到再算居中。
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

/// Windows 11 的窗口圆角属于 DWM；无边框窗口默认是直角，要显式要圆角并去掉那道白边。
/// 在 Windows 10 上这两个属性不存在，调用会失败，忽略即可。
fn round_window(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(win.hwnd.get() as *mut core::ffi::c_void);
    // 33 = DWMWA_WINDOW_CORNER_PREFERENCE，2 = DWMWCP_ROUND
    const CORNER: u32 = 33;
    const BORDER: u32 = 34;
    const ROUND: u32 = 2;
    const NO_BORDER: u32 = 0xFFFF_FFFE;
    // SAFETY: 只是给本窗口设置两个 DWM 属性，句柄来自 eframe 刚创建的那个窗口。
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

    /// 窗口栏的高度要够放三个按钮的点击区，太矮会点不中。
    #[test]
    fn the_bar_fits_its_buttons() {
        assert!(HEIGHT >= 32.0);
        assert!(BUTTON_WIDTH >= 40.0, "按钮太窄了，鼠标很难点中");
        assert!(EDGE <= 8.0, "缩放热区不该吃掉内容");
    }
}

//! The launch card of the Play page: the profile, the XG library, the launch button, the advanced
//! panel and the folders the game uses.

use eframe::egui::{self, vec2};

use crate::app::{App, Verify};
use crate::{theme, tokens, ui_pages, widgets};

#[allow(dead_code)]
pub fn controls(app: &mut App, ui: &mut egui::Ui) {
    ui.label(tokens::subtitle("启动"));
    ui.add_space(tokens::S);
    let profile = app.profile().clone();
    ui.label(tokens::body(format!("配置：{}", profile.name)).strong());
    ui.label(tokens::muted(format!(
        "状态：{}。{}",
        profile.status.label(),
        profile.note
    )));
    if !profile.pending.is_empty() {
        ui.label(
            tokens::body(format!(
                "等待维护者确认（此配置中设为 0）：{}",
                profile.pending.join(", ")
            ))
            .color(theme::warn()),
        );
    }
    ui.add_space(tokens::M);
    ui_pages::xg_row(app, ui);
    ui.add_space(tokens::M);
    let ready = matches!(&app.verify, Verify::Done(report) if report.is_ok());
    if !ready {
        ui.label(tokens::body("请先在“游戏目录”页检查目录。").color(theme::warn()));
        ui.add_space(tokens::S);
    }
    let can_launch = ready && !app.is_busy();
    if widgets::glow_button(ui, can_launch, "启动游戏", vec2(200.0, 44.0), app.is_busy()).clicked()
    {
        app.start(false);
    }
    ui.add_space(tokens::M);
    advanced(app, ui);
    ui.add_space(tokens::M);
    folders(app, ui);
}

/// Where saves and shaders live, and quick folder switch + cache clean.
fn folders(app: &mut App, ui: &mut egui::Ui) {
    ui.label(tokens::caption(format!(
        "Darner 数据目录：{}",
        app.home_dir_label()
    )));
    ui.label(tokens::caption(format!(
        "着色器缓存目录：{}",
        app.cache_dir
            .as_ref()
            .map_or("未知".to_string(), |d| d.display().to_string())
    )));
    ui.add_space(tokens::S);
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, false, "更改数据目录…") {
            app.pick_home_folder();
        }
        if widgets::pill(ui, false, "更改缓存目录…") {
            app.pick_cache_folder();
        }
        if widgets::secondary_button(ui, !app.is_busy(), "清除着色器缓存").clicked() {
            app.confirm_clean = true;
        }
    });
}

/// 「高级设置」的入口：一个按钮 + 一句说明。
///
/// 原来是 `ui.collapsing`：在设置抽屉的滚动区里，点开以后内容长在下面、抽屉不会跟着滚，
/// 看上去就是「点了没反应、展开不了」。改成独立窗口，点开一定看得见，也不再受布局影响。
pub fn advanced(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, true, "高级设置…").clicked() {
            app.advanced_open = true;
        }
        ui.label(tokens::caption("覆盖项、跳过进程检查、这次启动的环境变量"));
    });
}

/// 高级设置窗口：覆盖项、进程检查、以及这次启动真正会用的环境变量。
pub fn advanced_window(app: &mut App, ctx: &egui::Context) {
    if !app.advanced_open {
        return;
    }
    let mut open = true;
    let max_h = (ctx.content_rect().height() - crate::ui_chrome::TOP_NAV_HEIGHT - 48.0).clamp(300.0, 620.0);
    egui::Window::new("高级设置")
        .open(&mut open)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 16.0))
        .default_width(620.0)
        .max_height(max_h)
        .resizable(true)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("advanced-window")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label(tokens::muted(
                        "覆盖项每行填写一个 KEY=VALUE，变量名须以 LARP_、DARNER_ 或 VKD3D_ 开头。覆盖项优先于默认配置。",
                    ));
                    ui.add(
                        egui::TextEdit::multiline(&mut app.settings.overrides)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY)
                            .font(egui::TextStyle::Monospace),
                    );
                    ui.checkbox(
                        &mut app.settings.skip_process_check,
                        "跳过游戏进程检查（请先确认游戏已退出）",
                    );
                    let profile = app.profile().clone();
                    match crate::env::parse_overrides(&app.settings.overrides) {
                        Ok(pairs) => {
                            let changed = crate::env::overridden_keys(&profile, &pairs);
                            if !changed.is_empty() {
                                ui.label(tokens::caption(format!(
                                    "覆盖配置中的变量：{}",
                                    changed.join(", ")
                                )));
                            }
                        }
                        Err(error) => {
                            ui.label(tokens::body(error.to_string()).color(theme::bad()));
                        }
                    }
                    ui.add_space(tokens::S);
                    ui.label(tokens::subtitle("这次启动的环境变量"));
                    match ui_pages::plan_lines(app) {
                        Some(lines) => {
                            egui::ScrollArea::vertical()
                                .id_salt("advanced-env")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    for line in lines {
                                        ui.monospace(line);
                                    }
                                });
                        }
                        None => {
                            ui.label(tokens::muted("先把游戏目录选好，这里才会列出环境变量。"));
                        }
                    }
                });
        });
    if !open {
        app.advanced_open = false;
    }
}

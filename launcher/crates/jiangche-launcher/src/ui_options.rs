//! 启动设置页面（宽屏分层版）：
//! - 「基础画质（常用）」：小白只看这一页就够了，只放安全常用项并写清作用、建议和改后影响；
//! - 「操控与键鼠」「游戏内菜单 F1/F2/F3」「系统与文件」：各自独立归类，不混不挤；
//! - 「进阶与排错（慎改）」：把所有实验性、高危、底层管线参数集中收口并挂警示横幅，防止小白误改翻车；
//! - 顶部常驻「按本机一键推荐」与「恢复默认设置」，改乱随时一键还原。

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Ui, vec2};

use crate::app::{App, Tab, Verify};

/// Whether this PC offers a GPU upload heap, asked of D3D12 once and kept.
///
/// The query builds a throwaway D3D12 device (a few hundred ms), so it must not run per frame.
/// It is also the only honest answer to "can `VICTORY_HEAP_TWIN` do anything here": the
/// Windows build alone says nothing about Resizable BAR being on in the BIOS, or about the
/// card supporting it at all.
/// Whether this PC offers a GPU upload heap, queried asynchronously off the UI thread
/// so opening 「启动设置」 can never stall or crash the eframe renderer.
fn upload_heap_cached() -> Result<bool, String> {
    static STATE: std::sync::OnceLock<std::sync::Mutex<Option<Result<bool, String>>>> =
        std::sync::OnceLock::new();
    let cell = STATE.get_or_init(|| {
        let m = std::sync::Mutex::new(None);
        std::thread::spawn(|| {
            let res = crate::host::gpu_upload_heap_supported();
            if let Some(c) = STATE.get()
                && let Ok(mut guard) = c.lock()
            {
                *guard = Some(res);
            }
        });
        m
    });
    match cell.lock().ok().and_then(|g| g.clone()) {
        Some(res) => res,
        None => Err("正在后台检测 D3D12 上传堆支持…".to_owned()),
    }
}
use crate::options::{
    AmbientMode, Console, ControlsMode, DlssMode, DlssPreset, EngineFeatures, FpsCap, FrameGen,
    LogLevel, MipBias, MipBiasStep, ReflexMode, UiLanguage,
    MapKeySpeed, MfgMode, Preset, Resolution, RtMode, SeriesSOut, ShadowQuality, Sharpen,
    TextureDetail, TextureQuality, UltrawideMode, UpscalerKind, WindowMode, EIGHT_GB_VRAM_CEIL,
    TEXTURE_ROOM, heap_twin_ok, is_dlss_framegen, multiplier_fits_card, resolve_framegen,
};
use crate::{theme, tokens, ui_pages, widgets};

/// 启动设置的五个分段：常用在前，高危排错收口在最后。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Display,
    Input,
    Overlay,
    System,
    Performance,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Display,
        Section::Input,
        Section::Overlay,
        Section::System,
        Section::Performance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Display => "基础画质（常用）",
            Section::Input => "操控与键鼠",
            Section::Overlay => "游戏内菜单 F1 / F2 / F3",
            Section::System => "系统与文件",
            Section::Performance => "进阶与排错（慎改）",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Section::Display => {
                "新手只看这一页就够了：调整主机档、分辨率、超分、帧生成、贴图和光追，每项都写清了建议和改后影响。"
            }
            Section::Input => {
                "手柄自动识别、键鼠操控、强制英文输入法、载具视角回正与游戏内快捷键。"
            }
            Section::Overlay => {
                "启动器与游戏内 F1 设置菜单双向同步（绝不覆盖你在 F1 里的改动），以及 F2 顶部精简帧率/瓶颈条与 F3 完整性能监测面板。"
            }
            Section::System => {
                "启动后窗口行为、背景音乐、一键打开游戏/启动器日志文件夹、存档备份与着色器缓存目录。"
            }
            Section::Performance => {
                "⚠ 以下均为引擎底层、实验性或画面排错开关。默认已是最佳平衡，普通玩家无需改动；改乱了随时点上方「按本机一键推荐」复原。"
            }
        }
    }
}

/// 宽屏完整「启动设置」页面（macOS Tahoe 系统设置分栏架构：左 216px 分类侧栏 + 操作区，右单行状态条 + 纯净卡片内容区）。
pub fn page(app: &mut App, ui: &mut Ui) {
    let split = ui.available_width() >= 900.0;

    // 子分区切换时平滑淡入（0.16 秒）
    let prev_id = egui::Id::new("options_prev_section");
    let anim_id = egui::Id::new("options_section_anim_at");
    let now = ui.input(|i| i.time);
    let prev: Section = ui
        .ctx()
        .data(|d| d.get_temp(prev_id))
        .unwrap_or(app.settings_section);
    if prev != app.settings_section {
        ui.ctx().data_mut(|d| {
            d.insert_temp(prev_id, app.settings_section);
            d.insert_temp(anim_id, now);
        });
    }
    let started: f64 = ui.ctx().data(|d| d.get_temp(anim_id)).unwrap_or(0.0);
    let progress = crate::anim::eased_progress(now, started, 0.16);

    if split {
        let total_w = ui.available_width();
        let rail_w = 216.0_f32;
        let gap = 18.0_f32;
        let content_w = (total_w - rail_w - gap).max(400.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // 左侧 macOS System Settings 分类与操作侧栏
            ui.allocate_ui_with_layout(
                vec2(rail_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(rail_w);
                    settings_sidebar_rail(app, ui);
                },
            );

            // 右侧主配置区（极简一行状态条 + 纯净分组卡片）
            ui.allocate_ui_with_layout(
                vec2(content_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(content_w);
                    compact_config_strip(app, ui);
                    ui.add_space(10.0);
                    let sub_color = if app.settings_section == Section::Performance {
                        theme::warn()
                    } else {
                        theme::text_muted()
                    };
                    ui.label(
                        RichText::new(app.settings_section.subtitle())
                            .color(sub_color)
                            .size(12.5),
                    );
                    ui.add_space(12.0);
                    if progress < 1.0 {
                        ui.ctx().request_repaint();
                        ui.set_opacity(progress);
                        ui.add_space((1.0 - progress) * 6.0);
                    }
                    render_section_cards(app, ui, content_w >= 860.0);
                },
            );
        });
    } else {
        summary_action_bar(app, ui);
        ui.add_space(tokens::S);
        section_tabs(app, ui);
        ui.add_space(tokens::M);
        if progress < 1.0 {
            ui.ctx().request_repaint();
            ui.set_opacity(progress);
            ui.add_space((1.0 - progress) * 6.0);
        }
        render_section_cards(app, ui, false);
    }
}

fn settings_sidebar_rail(app: &mut App, ui: &mut Ui) {
    let light = theme::is_light();
    let readiness = crate::home::folder_readiness(app.settings.game_path().is_some(), &app.verify);
    let busy = app.is_busy();
    let verifying = matches!(app.verify, Verify::Running);
    let play_label = crate::home::play_label(readiness, busy, verifying);

    theme::card(ui, |ui| {
        ui.label(
            RichText::new("设置分类")
                .size(11.5)
                .strong()
                .color(theme::text_faint()),
        );
        ui.add_space(8.0);
        for section in Section::ALL {
            let active = app.settings_section == section;
            let short_label = match section {
                Section::Display => "基础画质",
                Section::Input => "操控与键鼠",
                Section::Overlay => "游戏内菜单 F1–F3",
                Section::System => "系统与文件",
                Section::Performance => "进阶与排错",
            };
            let (rect, resp) = ui.allocate_exact_size(
                vec2(ui.available_width(), 34.0),
                egui::Sense::click(),
            );
            let cr = CornerRadius::same(10);
            if active {
                let fill = if light {
                    Color32::from_rgba_unmultiplied(0x00, 0x71, 0xe3, 22)
                } else {
                    Color32::from_rgba_unmultiplied(0x0a, 0x84, 0xff, 34)
                };
                ui.painter().rect_filled(rect, cr, fill);
                // Apple Pro 左侧 3px 蓝宝石竖向指示条
                let bar = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 3.0, rect.top() + 7.0),
                    egui::pos2(rect.left() + 6.0, rect.bottom() - 7.0),
                );
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(2), theme::accent());
            } else if resp.hovered() {
                let fill = if light {
                    Color32::from_rgba_unmultiplied(20, 24, 34, 10)
                } else {
                    Color32::from_white_alpha(12)
                };
                ui.painter().rect_filled(rect, cr, fill);
            }
            let fg = if active {
                theme::accent()
            } else if resp.hovered() {
                theme::text()
            } else {
                theme::text_muted()
            };
            let galley = ui.painter().layout_no_wrap(
                short_label.to_string(),
                egui::FontId::proportional(13.0),
                fg,
            );
            ui.painter().galley(
                egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
                galley,
                fg,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                app.settings_section = section;
            }
            ui.add_space(2.0);
        }

        ui.add_space(12.0);
        let w = ui.available_width();
        let (rule, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
        ui.painter().rect_filled(rule, 0, theme::divider());
        ui.add_space(12.0);

        if widgets::glow_button(ui, !busy, play_label, vec2(ui.available_width(), 38.0), busy)
            .clicked()
        {
            match readiness {
                crate::home::Readiness::Ready => app.start(false),
                crate::home::Readiness::NeedsCheck => {
                    app.launch_when_ready = true;
                    app.start_verify();
                }
                crate::home::Readiness::NeedsFolder => app.pick_game_folder(),
                crate::home::Readiness::Problem => app.tab = Tab::Files,
            }
        }
        ui.add_space(8.0);
        if widgets::secondary_button(ui, !busy, "按本机一键推荐")
            .on_hover_text("根据本机显卡/显存/内存自动套用最稳的推荐档位")
            .clicked()
        {
            app.apply_recommended_settings();
        }
        ui.add_space(6.0);
        if widgets::secondary_button(ui, !busy, "恢复默认设置")
            .on_hover_text("重置全部启动项与覆盖项回出厂默认")
            .clicked()
        {
            app.reset_launch_options();
        }
        ui.add_space(6.0);
        if widgets::secondary_button(ui, true, "画质建议评分").clicked() {
            app.tab = Tab::Advice;
        }
    });
}

fn compact_config_strip(app: &App, ui: &mut Ui) {
    let vram_gb = app.vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let adapter = app
        .adapter_name
        .as_deref()
        .unwrap_or("未检测到显卡")
        .replace("NVIDIA GeForce ", "")
        .replace("AMD Radeon ", "");
    let fg_summary = if app.settings.dlss_upscaling && app.settings.options.smooth_motion {
        "Smooth Motion (2x)"
    } else {
        app.settings.options.framegen.label()
    };
    let rt_tier = app.settings.rt_tier.min(2);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        tag_badge(ui, &format!("{adapter} · {vram_gb:.1} GB"), theme::text());
        tag_badge(ui, app.settings.options.console.label(), theme::text_muted());
        tag_badge(ui, app.settings.options.resolution.label(), theme::text_muted());
        tag_badge(ui, fg_summary, theme::text_muted());
        tag_badge(
            ui,
            crate::larp_direct::rt_tier_short_label(rt_tier),
            match rt_tier {
                1 => theme::accent(),
                2 => theme::warn(),
                _ => theme::good(),
            },
        );
        if !app.settings.overrides.trim().is_empty() {
            tag_badge(ui, "已填自定义覆盖项", theme::warn());
        }
    });
}

fn render_section_cards(app: &mut App, ui: &mut Ui, wide: bool) {
    match app.settings_section {
        Section::Display => {
            if wide {
                ui.columns(2, |cols| {
                    preset_console_card(app, &mut cols[0]);
                    cols[0].add_space(tokens::M);
                    display_card(app, &mut cols[0]);

                    framegen_card(app, &mut cols[1]);
                    cols[1].add_space(tokens::M);
                    basic_texture_sharpen_card(app, &mut cols[1]);
                });
            } else {
                preset_console_card(app, ui);
                ui.add_space(tokens::M);
                display_card(app, ui);
                ui.add_space(tokens::M);
                framegen_card(app, ui);
                ui.add_space(tokens::M);
                basic_texture_sharpen_card(app, ui);
            }
        }
        Section::Input => {
            keyboard_card(app, ui);
        }
        Section::Overlay => {
            if wide {
                ui.columns(2, |cols| {
                    f1_sync_card(app, &mut cols[0]);
                    f2_f3_overlay_card(app, &mut cols[1]);
                });
            } else {
                f1_sync_card(app, ui);
                ui.add_space(tokens::M);
                f2_f3_overlay_card(app, ui);
            }
        }
        Section::System => {
            if wide {
                ui.columns(2, |cols| {
                    window_card(app, &mut cols[0]);
                    cols[0].add_space(tokens::M);
                    paths_card(app, &mut cols[0]);
                    cols[0].add_space(tokens::M);
                    userdata_card(app, &mut cols[0]);

                    music_card(app, &mut cols[1]);
                });
            } else {
                window_card(app, ui);
                ui.add_space(tokens::M);
                paths_card(app, ui);
                ui.add_space(tokens::M);
                music_card(app, ui);
                ui.add_space(tokens::M);
                userdata_card(app, ui);
            }
        }
        Section::Performance => {
            advanced_warning_banner(app, ui);
            ui.add_space(tokens::M);
            if wide {
                ui.columns(2, |cols| {
                    safety_and_startup_card(app, &mut cols[0]);
                    cols[0].add_space(tokens::M);
                    f1_memory_card(app, &mut cols[0]);

                    overrides_and_diagnostics_card(app, &mut cols[1]);
                });
            } else {
                safety_and_startup_card(app, ui);
                ui.add_space(tokens::M);
                f1_memory_card(app, ui);
                ui.add_space(tokens::M);
                overrides_and_diagnostics_card(app, ui);
            }
        }
    }
}

/// 兼容旧调用入口（保留以防外部模块调用）。
#[allow(dead_code)]
pub fn cards(app: &mut App, ui: &mut Ui) {
    page(app, ui);
}

/// 兼容旧侧边抽屉入口（按当前分段单列展示）。
pub fn sheet(app: &mut App, ui: &mut Ui) {
    summary_action_bar(app, ui);
    ui.add_space(tokens::M);
    match app.settings_section {
        Section::Display => {
            preset_console_card(app, ui);
            ui.add_space(tokens::M);
            display_card(app, ui);
            ui.add_space(tokens::M);
            framegen_card(app, ui);
            ui.add_space(tokens::M);
            basic_texture_sharpen_card(app, ui);
            let direct_engine = crate::picker::launcher_dir()
                .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
            if !direct_engine {
                ui.add_space(tokens::M);
                basic_lighting_card(app, ui);
            }
        }
        Section::Input => keyboard_card(app, ui),
        Section::Overlay => {
            f1_sync_card(app, ui);
            ui.add_space(tokens::M);
            f2_f3_overlay_card(app, ui);
        }
        Section::System => {
            window_card(app, ui);
            ui.add_space(tokens::M);
            paths_card(app, ui);
            ui.add_space(tokens::M);
            music_card(app, ui);
            ui.add_space(tokens::M);
            userdata_card(app, ui);
        }
        Section::Performance => {
            advanced_warning_banner(app, ui);
            ui.add_space(tokens::M);
            safety_and_startup_card(app, ui);
            ui.add_space(tokens::M);
            let direct_engine = crate::picker::launcher_dir()
                .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
            if !direct_engine {
                quality_fix_and_experimental_card(app, ui);
                ui.add_space(tokens::M);
                advanced_lighting_card(app, ui);
                ui.add_space(tokens::M);
            }
            f1_memory_card(app, ui);
            ui.add_space(tokens::M);
            if !direct_engine {
                f1_pipeline_card(app, ui);
                ui.add_space(tokens::M);
            }
            overrides_and_diagnostics_card(app, ui);
        }
    }
}

// ---------------------------------------------------------------------------
// 顶部总览条 + 分段导航 + 通用徽章/说明组件
// ---------------------------------------------------------------------------

fn summary_action_bar(app: &mut App, ui: &mut Ui) {
    let vram_gb = app.vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let adapter = app
        .adapter_name
        .as_deref()
        .unwrap_or("未检测到显卡")
        .to_string();
    let readiness = crate::home::folder_readiness(app.settings.game_path().is_some(), &app.verify);
    let busy = app.is_busy();
    let verifying = matches!(app.verify, Verify::Running);
    let play_label = crate::home::play_label(readiness, busy, verifying);
    let has_overrides = !app.settings.overrides.trim().is_empty();

    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("当前配置总览"));
            ui.add_space(tokens::S);
            tag_badge(ui, &format!("{adapter} ({vram_gb:.1} GB)"), theme::accent());
            tag_badge(ui, app.settings.options.console.label(), theme::text_muted());
            tag_badge(ui, app.settings.options.resolution.label(), theme::text_muted());
            let fg_summary = if app.settings.dlss_upscaling && app.settings.options.smooth_motion {
                "Smooth Motion (2x)"
            } else {
                app.settings.options.framegen.label()
            };
            tag_badge(ui, fg_summary, theme::text_muted());
            let rt_tier = app.settings.rt_tier.min(2);
            tag_badge(
                ui,
                crate::larp_direct::rt_tier_short_label(rt_tier),
                match rt_tier {
                    1 => theme::accent(),
                    2 => theme::warn(),
                    _ => theme::good(),
                },
            );
            if has_overrides {
                tag_badge(ui, "已填写自定义覆盖项", theme::warn());
            }
        });
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            if widgets::glow_button(ui, !busy, play_label, vec2(150.0, 38.0), busy).clicked() {
                match readiness {
                    crate::home::Readiness::Ready => app.start(false),
                    crate::home::Readiness::NeedsCheck => {
                        app.launch_when_ready = true;
                        app.start_verify();
                    }
                    crate::home::Readiness::NeedsFolder => app.pick_game_folder(),
                    crate::home::Readiness::Problem => app.tab = Tab::Files,
                }
            }
            if widgets::secondary_button(ui, !busy, "按本机一键推荐（小白推荐）")
                .on_hover_text("根据本机显卡/显存/内存自动套用最稳的推荐档位，并关闭所有容易出错的排错开关")
                .clicked()
            {
                app.apply_recommended_settings();
            }
            if widgets::secondary_button(ui, !busy, "恢复默认设置")
                .on_hover_text("把全部启动项和自定义覆盖项重置回出厂默认（不删游戏目录、存档与缓存路径）")
                .clicked()
            {
                app.reset_launch_options();
            }
            if widgets::secondary_button(ui, true, "查看画质建议评分").clicked() {
                app.tab = Tab::Advice;
            }
        });
        if matches!(
            readiness,
            crate::home::Readiness::NeedsFolder | crate::home::Readiness::Problem
        ) {
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new("提示：请先选择并检查包含 game_scarlett_master.exe 的游戏目录，即可直接启动。")
                    .color(theme::warn())
                    .size(tokens::CAPTION),
            );
        }
    });
}

fn section_tabs(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
        for section in Section::ALL {
            let active = app.settings_section == section;
            if widgets::pill(ui, active, section.label()) {
                app.settings_section = section;
            }
        }
    });
    ui.add_space(tokens::XS);
    let sub_color = if app.settings_section == Section::Performance {
        theme::warn()
    } else {
        theme::text_muted()
    };
    ui.label(
        RichText::new(app.settings_section.subtitle())
            .color(sub_color)
            .size(tokens::CAPTION),
    );
}

fn card_title(ui: &mut Ui, text: &str) {
    ui.label(tokens::subtitle(text));
    ui.add_space(tokens::S);
}

fn card_title_with_badge(ui: &mut Ui, text: &str, badge: &str, badge_color: Color32) {
    // 遵循 impeccable 规范，自动去除旧版冗余序号前缀（"1. "、"2. " 等）
    let clean = text
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches('.')
        .trim_start();
    ui.horizontal_wrapped(|ui| {
        ui.label(tokens::subtitle(clean));
        tag_badge(ui, badge, badge_color);
    });
    ui.add_space(tokens::S);
}

fn item_heading(ui: &mut Ui, text: &str, badge: &str, badge_color: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tokens::body(text).strong());
        tag_badge(ui, badge, badge_color);
    });
    ui.add_space(tokens::XS);
}

fn tag_badge(ui: &mut Ui, text: &str, color: Color32) {
    widgets::soft_badge(ui, text, color);
}

fn explain(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .color(theme::text_muted())
            .size(tokens::CAPTION),
    );
}

fn explain_warn(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .color(theme::warn())
            .size(tokens::CAPTION),
    );
}

/// One pill per choice; the chosen one is lit.
fn pills<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    all: &[T],
    label: impl Fn(T) -> &'static str,
) {
    ui.horizontal_wrapped(|ui| {
        for &choice in all {
            if widgets::pill(ui, *value == choice, label(choice)) {
                *value = choice;
            }
        }
    });
}

/// macOS 系统设置标准开关行：文字左对齐、Apple 开关右对齐，整洁克制。
fn toggle_row(ui: &mut Ui, text: &str, value: &mut bool) {
    ui.horizontal(|ui| {
        let toggle_w = 56.0_f32;
        let text_w = (ui.available_width() - toggle_w).max(120.0);
        ui.allocate_ui_with_layout(
            vec2(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.add(egui::Label::new(tokens::body(text)).wrap());
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::toggle(ui, value);
        });
    });
}

/// 被别的设置接管、当前不参与的一行：文字左对齐，锁定开关右对齐。
fn toggle_row_locked(ui: &mut Ui, text: &str, reason: &str) {
    ui.horizontal(|ui| {
        let toggle_w = 56.0_f32;
        let text_w = (ui.available_width() - toggle_w).max(120.0);
        ui.allocate_ui_with_layout(
            vec2(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.add(egui::Label::new(tokens::body(text).color(theme::text_muted())).wrap());
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::toggle_locked(ui, reason);
        });
    });
}

// ---------------------------------------------------------------------------
// 分段 1：基础画质（常用 · 小白只看这一页就够）
// ---------------------------------------------------------------------------

fn preset_console_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "1. 性能预设与主机档", "新手必看", theme::good());
        let options = &mut app.settings.options;

        item_heading(ui, "性能预设", "推荐选「自动」", theme::good());
        let mut choices = Preset::CHOICES.to_vec();
        if !choices.contains(&options.preset) {
            choices.push(options.preset);
        }
        pills(ui, &mut options.preset, &choices, Preset::label);
        explain(ui, options.preset.description());
        explain(
            ui,
            "小白建议保持「自动（按显卡）」，启动器会根据显存大小自动分配安全预算，避免爆显存闪退。",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "主机模拟档位", "最影响画质和帧数", theme::accent());
        pills(ui, &mut options.console, &Console::ALL, Console::label);
        explain(
            ui,
            "• Series X：高画质、支持 1440p/4K 与高密度特效，适合 12 GB+ 显卡。\n\
             • Series S：内部 720p 起步，大幅省显存和 GPU 负载，适合 8 GB 显存卡或追求高帧数。",
        );
    });
}

fn display_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "2. 分辨率、带鱼屏与窗口", "常用", theme::accent());
        let options = &mut app.settings.options;

        item_heading(ui, "输出分辨率", "越高越清越吃显卡", theme::accent());
        const LARP_RESOLUTIONS: [Resolution; 8] = [
            Resolution::Default,
            Resolution::P720,
            Resolution::P1080,
            Resolution::P1440,
            Resolution::P2160,
            Resolution::W3440x1440,
            Resolution::W5120x1440,
            Resolution::Custom,
        ];
        pills(ui, &mut options.resolution, &LARP_RESOLUTIONS, Resolution::label);
        if options.resolution == Resolution::Custom {
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("常用 16:10 快捷："));
                if widgets::pill(
                    ui,
                    options.custom_width == 1920 && options.custom_height == 1200,
                    "1920×1200 (16:10)",
                ) {
                    options.custom_width = 1920;
                    options.custom_height = 1200;
                }
                if widgets::pill(
                    ui,
                    options.custom_width == 2560 && options.custom_height == 1600,
                    "2560×1600 (16:10)",
                ) {
                    options.custom_width = 2560;
                    options.custom_height = 1600;
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal(|ui| {
                ui.label(tokens::caption("宽："));
                ui.add(egui::DragValue::new(&mut options.custom_width).range(0..=9999));
                ui.label("×");
                ui.label(tokens::caption("高："));
                ui.add(egui::DragValue::new(&mut options.custom_height).range(0..=9999));
            });
            if !options.custom_valid() {
                explain_warn(
                    ui,
                    "引擎支持 640×360 至 7680×4320，超出范围时会自动回落到 3840×2160。",
                );
            }
        }
        explain(
            ui,
            "建议选和显示器一致的分辨率；8 GB 显卡建议选 1920×1080，12 GB+ 建议 2560×1440，24 GB 旗舰可选 4K。",
        );

        if options.is_ultrawide() {
            ui.add_space(tokens::M);
            item_heading(ui, "带鱼屏 / 超宽屏适配（21:9 / 32:9）", "超宽屏专用", theme::accent());
            pills(
                ui,
                &mut options.ultrawide_mode,
                &UltrawideMode::ALL,
                UltrawideMode::label,
            );
            let hint = match options.ultrawide_mode {
                UltrawideMode::AutoNative => {
                    if let Some((nw, nh)) = options.ultrawide_native_size() {
                        format!(
                            "原生宽屏铺满：按 {nw}×{nh} 宽屏比例原生渲染铺满全屏，无左右黑边、不拉伸变形（已自动扩容 UI 池防崩）。若极少数场景 UI 异常可改用「16:9 居中黑边」。"
                        )
                    } else {
                        "原生宽屏铺满：按带鱼屏比例输出，无左右黑边、不拉伸变形。".to_string()
                    }
                }
                UltrawideMode::Letterbox16x9 => {
                    "16:9 居中黑边：按标准 16:9 居中、两侧黑边，最稳妥兼容，不拉伸变形。".to_string()
                }
                UltrawideMode::Stretch => {
                    "全屏拉伸：按 16:9 渲染并水平拉满全屏（人物和画面会略微变宽）。".to_string()
                }
            };
            explain(ui, &hint);
        }

        ui.add_space(tokens::M);
        item_heading(ui, "窗口模式", "推荐无边框全屏", theme::good());
        pills(ui, &mut options.window, &WindowMode::ALL, WindowMode::label);
        explain(
            ui,
            "无边框全屏切屏最顺且兼容修改器/F1 菜单；窗口模式适合边看攻略边玩。",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "HDR 高动态范围", "需先开系统 HDR", theme::text_muted());
        toggle_row(
            ui,
            "开启 HDR 输出（按显示器峰值亮度渲染；须先在 Windows 显示设置开启 HDR）",
            &mut options.hdr,
        );
        explain(
            ui,
            "若显示器未开启 Windows HDR（Win+Alt+B），无论是否勾选均按 SDR 输出。",
        );

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "去除黄色滤镜（Fuji3510 日光 3D LUT）",
            "引擎原生 · 全显卡通用",
            theme::good(),
        );
        toggle_row(
            ui,
            "开启引擎原生 Fuji3510 去黄调色（D3D12 呈现层 16³ 3D LUT + 饱和度/暗部恢复）",
            &mut options.fuji3510_deyellow,
        );
        explain(
            ui,
            "无需 ReShade，不覆盖 dxgi.dll，完全兼容插帧与修改器，双平面模式下不染黄 HUD；NVIDIA / AMD / Intel Arc 全卡通用。",
        );

        ui.add_space(tokens::M);
        let xess_fg_active = options.xess_fg_mult >= 2
            || options.frame_generator_override.eq_ignore_ascii_case("xess");
        if xess_fg_active && options.reflex != ReflexMode::Off {
            options.reflex = ReflexMode::Off;
        }
        let low_lat_title = match app.gpu {
            crate::host::GpuVendor::Amd => "低延迟引擎：AMD Anti-Lag 2（RDNA 原生内置）",
            crate::host::GpuVendor::Intel => "低延迟引擎：Intel XeLL（随 XeSS 插帧自动启用）",
            _ => "低延迟引擎：NVIDIA Reflex（与 F1 同步）",
        };
        let low_lat_badge = if xess_fg_active {
            "XeSS (XeLL) 接管中"
        } else {
            match app.gpu {
                crate::host::GpuVendor::Amd => "默认开启 · 可在 F1 随时开关",
                crate::host::GpuVendor::Intel => "随 XeSS 3.0 自动启用",
                _ => "NVIDIA 显卡专属",
            }
        };
        item_heading(
            ui,
            low_lat_title,
            low_lat_badge,
            if xess_fg_active {
                theme::warn()
            } else if app.gpu == crate::host::GpuVendor::Amd {
                theme::accent()
            } else {
                theme::text_muted()
            },
        );
        if app.gpu == crate::host::GpuVendor::Amd {
            explain(
                ui,
                if xess_fg_active {
                    "当前已开启 XeSS 3.0 插帧，AMD Anti-Lag 2 已自动让位给 Intel XeLL 调度器以避免双低延迟器冲突。"
                } else {
                    "已通过 AMD 专用内核（vodka-rdna）原生直连 Radeon 驱动 amdxc64.dll 的 Anti-Lag 2 接口并默认开启，大幅压低操作延迟；进游戏后也可按 F1 随时开关。"
                },
            );
        } else if app.gpu == crate::host::GpuVendor::Intel {
            explain(
                ui,
                "Intel Arc 显卡在开启 XeSS 3.0 插帧时自动启用随包 libxell.dll（Intel Xe Low Latency）低延迟调度，无需额外配置。",
            );
        } else if xess_fg_active {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
                for mode in ReflexMode::ALL {
                    widgets::pill_locked(
                        ui,
                        mode.label(),
                        "已开启 XeSS 插帧，与 NVIDIA Reflex 严格互斥；关闭下方 XeSS 插帧后即可恢复选择。",
                    );
                }
            });
            explain(
                ui,
                "当前已启用 XeSS 帧生成调度，NVIDIA Reflex 已自动锁定关闭以避免双低延迟器打架。",
            );
        } else {
            pills(ui, &mut options.reflex, &ReflexMode::ALL, ReflexMode::label);
            explain(
                ui,
                "不开帧生成也能用，作用是把「渲染完成 → 显示出来」这段排队压短，操作更跟手；\
                 Boost 会额外占用一点 GPU 提升频率爬升，帧数可能略升。",
            );
        }

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "界面语言（F1 / F2 / F3 菜单）",
            "与 F1 同步",
            theme::text_muted(),
        );
        pills(ui, &mut options.ui_language, &UiLanguage::ALL, UiLanguage::label);
        explain(
            ui,
            "只影响游戏内 F1 / F2 / F3 菜单的语言，不影响游戏本身。\
             当前引擎内置的语言只有「简体中文」与「English」两种，其余会回落到跟随系统。",
        );

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("更多画面微调（曝光 / 伽马 / TAA / 垂直同步 / HUD）")
                .size(tokens::BODY)
                .strong()
                .color(theme::text()),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                let gamma_text = if options.gamma_level < 0 {
                    "伽马亮度：游戏默认（15 = 2.4）".to_string()
                } else {
                    format!(
                        "伽马亮度：{}（约 {:.2}）",
                        options.gamma_level,
                        options.gamma_level as f32 * 0.0533 + 1.6
                    )
                };
                ui.label(tokens::caption(&gamma_text));
                if widgets::pill(ui, options.gamma_level < 0, "游戏默认") {
                    options.gamma_level = -1;
                }
                for &(lv, label) in &[(10i8, "10 偏暗"), (15, "15 标准"), (20, "20 偏亮"), (25, "25 很亮")] {
                    if widgets::pill(ui, options.gamma_level == lv, label) {
                        options.gamma_level = lv;
                    }
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("游戏自带 TAA 抗锯齿："));
                for &(val, label) in &[
                    ("", "自动（开超分自动关，防阴影块状）"),
                    ("0", "强制关闭 (0 · 防闪烁推荐)"),
                    ("1", "游戏默认 (1)"),
                    ("2", "增强 (2)"),
                ] {
                    if widgets::pill(ui, options.taa_mode == val, label) {
                        options.taa_mode = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "若画面闪烁或关闭了超分，请选「强制关闭 (0)」；从旧版本升级后若局部仍有闪光，建议在高级设置清理一次着色器缓存。",
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("别名池显存共享（8 GB 省显存 / 消边缘彩边）："));
                if widgets::pill(ui, !options.disable_alias_share, "自动（8 GB 默认开启省显存 · 12 GB+ 默认关闭）") {
                    options.disable_alias_share = false;
                }
                if widgets::pill(ui, options.disable_alias_share, "关闭共享（彻底消蓝/紫/绿彩边 · 多占约 0.8 GB 显存）") {
                    options.disable_alias_share = true;
                }
            });
            explain(
                ui,
                "8 GB 显卡选「自动」会开启别名池共享以省显存，但水面/树叶边缘可能出现蓝/紫/绿彩边；遇到彩边请直接选「关闭共享」（LARP_ALIAS_SHARE=0）并开启 DLSS/FSR 即可根治。",
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("垂直同步间隔 (Sync Interval)："));
                for &(val, label) in &[("", "游戏默认"), ("1", "1（同步）"), ("2", "2（半刷）")] {
                    if widgets::pill(ui, options.sync_interval == val, label) {
                        options.sync_interval = val.to_string();
                    }
                }
            });
            ui.add_space(tokens::XS);
            toggle_row(ui, "拉伸画面填满屏幕（stretch，与 F1 同步）", &mut options.stretch);
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("后期特效（暗角）："));
                for &(val, label) in &[("", "默认"), ("on", "开启"), ("off", "关闭")] {
                    if widgets::pill(ui, options.vignette == val, label) {
                        options.vignette = val.to_string();
                    }
                }
            });
        });

        let custom_over_1080 =
            options.resolution == Resolution::Custom && options.custom_width > 1920;
        if options.console == Console::SeriesS
            && options.framegen != FrameGen::Off
            && (options.resolution.above_full_hd() || custom_over_1080)
        {
            ui.add_space(tokens::S);
            explain_warn(
                ui,
                "⚠ 冲突提醒：Series S 档 + 插帧 + 高于 1080p 会导致游戏启动约 15 秒后断言闪退。请把分辨率改为 1920×1080，或把主机档改为 Series X。",
            );
        }
    });
}

fn framegen_card(app: &mut App, ui: &mut Ui) {
    let dlss_upscaling = app.settings.dlss_upscaling;
    let dlss_framegen = app.settings.dlss_framegen;
    let dlss_mfg = app.settings.dlss_mfg;
    let streamline_missing = app.settings.streamline_missing;
    let dlss_ok = dlss_upscaling && !streamline_missing;
    let eight_gb = Preset::for_vram(app.vram_bytes) == Preset::Safe8;

    theme::card(ui, |ui| {
        card_title_with_badge(ui, "3. 超分与帧生成（提帧核心）", "最影响流畅度", theme::accent());
        let options = &mut app.settings.options;

        // 兜底不变量：非 N 卡绝不开启 Smooth Motion；N 卡 Smooth Motion 与 DLSS 插帧严格互斥。
        if !dlss_upscaling {
            options.smooth_motion = false;
        } else if options.smooth_motion && is_dlss_framegen(options.framegen, dlss_ok, dlss_framegen)
        {
            options.framegen = FrameGen::Off;
        }

        let resolved_fg_now =
            resolve_framegen(options, dlss_upscaling, dlss_framegen, streamline_missing);

        // 1. 超分辨率引擎（与 F1 双向同步：独立支持 NVIDIA DLSS 与 AMD FSR，AMD/Intel 显卡也可完整使用超分）
        item_heading(ui, "超分辨率引擎（与 F1 同步）", "N 卡 DLSS / A·I 卡 AMD FSR", theme::good());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            for kind in UpscalerKind::ALL {
                if kind == UpscalerKind::Dlss && (!dlss_upscaling || streamline_missing) {
                    widgets::pill_locked(
                        ui,
                        kind.label(),
                        "仅 NVIDIA 显卡且具备 Streamline 组件时可用；AMD / Intel 显卡请选择「AMD FSR (3.1/4)」或「自动」。",
                    );
                } else if widgets::pill(ui, options.upscaler == kind, kind.label()) {
                    options.upscaler = kind;
                    if kind != UpscalerKind::Off && options.dlss_mode == DlssMode::Off {
                        options.dlss_mode = DlssMode::Quality;
                    }
                    if kind == UpscalerKind::Off {
                        options.dlss_mode = DlssMode::Off;
                    }
                }
            }
        });

        let gpu_vendor = app.gpu;
        let effective_upscaler = match options.upscaler {
            UpscalerKind::Off => UpscalerKind::Off,
            UpscalerKind::Fsr => UpscalerKind::Fsr,
            UpscalerKind::Xess => UpscalerKind::Xess,
            UpscalerKind::Dlss if dlss_ok => UpscalerKind::Dlss,
            UpscalerKind::Dlss => if gpu_vendor == crate::host::GpuVendor::Intel {
                UpscalerKind::Xess
            } else {
                UpscalerKind::Fsr
            },
            UpscalerKind::Auto => if dlss_ok {
                UpscalerKind::Dlss
            } else if gpu_vendor == crate::host::GpuVendor::Intel {
                UpscalerKind::Xess
            } else {
                UpscalerKind::Fsr
            },
        };
        let forced = effective_upscaler == UpscalerKind::Dlss && resolved_fg_now != FrameGen::Off;

        if streamline_missing && dlss_upscaling {
            explain_warn(
                ui,
                "缺少 bin\\nvidia-sdk\\Streamline\\bin\\x64\\sl.interposer.dll：DLSS 不可用，已自动回退到 AMD FSR。",
            );
        }

        // 超分画质档位：无论是 NVIDIA DLSS 还是 AMD FSR 均完整可用！
        if effective_upscaler != UpscalerKind::Off {
            ui.add_space(tokens::S);
            ui.label(tokens::caption(match effective_upscaler {
                UpscalerKind::Fsr => "AMD FSR 超分画质档位（FSR 3.1 / RX 9000 FSR 4，与 F1 同步）：",
                UpscalerKind::Xess => "Intel XeSS 2.0 超分画质档位（XMX / DP4a，与 F1 同步）：",
                _ => "DLSS 超分画质档位（与 F1 同步）：",
            }));
            ui.horizontal_wrapped(|ui| {
                for mode in [
                    DlssMode::Quality,
                    DlssMode::Balanced,
                    DlssMode::Performance,
                    DlssMode::UltraPerformance,
                    DlssMode::Dlaa,
                ] {
                    if widgets::pill(ui, options.dlss_mode == mode, mode.label()) {
                        options.dlss_mode = mode;
                    }
                }
            });
            if options.dlss_mode == DlssMode::Dlaa {
                explain(
                    ui,
                    "原生抗锯齿（1.0×）：按输出分辨率原生渲染，画面最锐利但最吃显卡；AMD FSR 下即为 Native AA。",
                );
            } else {
                explain(
                    ui,
                    "8 GB 显卡建议「性能」档；12 GB+ 显卡建议「质量」档。此档位同时作用于 NVIDIA DLSS 与 AMD FSR。",
                );
            }

            if effective_upscaler == UpscalerKind::Dlss {
                ui.add_space(tokens::S);
                ui.label(tokens::caption("DLSS AI 模型（仅 DLSS 生效，不影响帧数）："));
                pills(ui, &mut options.dlss_preset, &DlssPreset::ALL, DlssPreset::label);
                explain(ui, "默认 M（Transformer 4.5）画质最新最稳；K 为旧版 Transformer。");
            }
        } else if forced {
            explain(ui, "当前已开启帧生成，建议保持超分开启以获得最佳帧率与稳定性。");
        }

        // 独立区块：AMD FSR 超分与插帧一键配置（解决 AMD 帧生成依赖超分的问题）
        ui.add_space(tokens::M);
        item_heading(ui, "AMD FSR 超分与插帧（全显卡通用）", "已内置官方 FidelityFX DLL", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            let fsr_sr_and_fg = options.upscaler == UpscalerKind::Fsr
                && options.framegen == FrameGen::Fsr3
                && options.xess_fg_mult == 0;
            if widgets::pill(ui, fsr_sr_and_fg, "AMD FSR 超分 + FSR 3 插帧 (2x)") {
                options.upscaler = UpscalerKind::Fsr;
                if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Quality;
                }
                options.framegen = FrameGen::Fsr3;
                options.smooth_motion = false;
                options.xess_fg_mult = 0;
                if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                    options.frame_generator_override.clear();
                }
            }
            let fsr_sr_only = options.upscaler == UpscalerKind::Fsr
                && options.framegen == FrameGen::Off
                && options.xess_fg_mult == 0;
            if widgets::pill(ui, fsr_sr_only, "仅 AMD FSR 超分（不插帧）") {
                options.upscaler = UpscalerKind::Fsr;
                if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Quality;
                }
                options.framegen = FrameGen::Off;
                options.xess_fg_mult = 0;
                if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                    options.frame_generator_override.clear();
                }
            }
        });
        explain(
            ui,
            "使用随包 bin\\fsr\\ 官方 AMD FidelityFX 运行库：开启「AMD FSR 超分 + FSR 3 插帧 (2x)」会同时启用 AMD FSR 超分作为插帧前置，AMD / Intel / NVIDIA 显卡均可直接生效。",
        );

        // 独立区块：Intel XeSS 2.0 超分 + XeSS 3.0 插帧一键配置（全显卡通用，已随包集成官方 libxess / libxess_fg / libxell）
        ui.add_space(tokens::S);
        item_heading(ui, "Intel XeSS 2.0 超分（全显卡通用）", "已内置官方 Intel XeSS 3.0.2 全套 DLL", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            let xess_and_xefg = options.upscaler == UpscalerKind::Xess
                && options.xess_fg_mult == 2;
            if widgets::pill(ui, xess_and_xefg, "Intel XeSS 超分 + XeSS 3.0 插帧 (2x)") {
                options.upscaler = UpscalerKind::Xess;
                if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Quality;
                }
                options.xess_fg_mult = 2;
                options.frame_generator_override = "xess".to_string();
                options.framegen = FrameGen::Off;
                options.smooth_motion = false;
                options.reflex = ReflexMode::Off;
            }
            let xess_and_fg = options.upscaler == UpscalerKind::Xess
                && options.framegen == FrameGen::Fsr3
                && options.xess_fg_mult == 0;
            if widgets::pill(ui, xess_and_fg, "Intel XeSS 超分 + FSR 3 插帧 (2x)") {
                options.upscaler = UpscalerKind::Xess;
                if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Quality;
                }
                options.framegen = FrameGen::Fsr3;
                options.xess_fg_mult = 0;
                if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                    options.frame_generator_override.clear();
                }
                options.smooth_motion = false;
            }
            let xess_only = options.upscaler == UpscalerKind::Xess
                && options.framegen == FrameGen::Off
                && options.xess_fg_mult == 0;
            if widgets::pill(ui, xess_only, "仅 Intel XeSS 超分（不插帧）") {
                options.upscaler = UpscalerKind::Xess;
                if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Quality;
                }
                options.framegen = FrameGen::Off;
                options.xess_fg_mult = 0;
                if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                    options.frame_generator_override.clear();
                }
            }
        });
        explain(
            ui,
            "基于随包 bin\\xess\\ 官方 Intel 签名运行库：Intel Arc 显卡走 XMX 硬件矩阵加速，AMD / NVIDIA 显卡走 DP4a 路径；可直接搭配 XeSS 3.0 原生插帧 + XeLL 低延迟或 FSR 3 插帧。",
        );

        // 2. 帧生成（与 Smooth Motion / XeSS 插帧严格双向互斥，并完整支持 AMD FSR 3 / FSR 4）
        let options = &mut app.settings.options;
        ui.add_space(tokens::M);
        item_heading(ui, "帧生成（DLSS / FSR 3 插帧）", "需消耗 1.5–2 GB 显存", theme::warn());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            for fg in FrameGen::ALL {
                let is_dlss_choice = matches!(
                    fg,
                    FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x
                );
                let auto_would_use_dlss = fg == FrameGen::Auto && dlss_ok && dlss_framegen;

                if !dlss_upscaling && is_dlss_choice {
                    widgets::pill_locked(
                        ui,
                        fg.label(),
                        "仅 NVIDIA 显卡支持 DLSS 插帧；AMD / Intel 显卡请选择「FSR 3 插帧（2x）」或下方「Intel XeSS 3.0 插帧 + XeLL」。",
                    );
                } else if streamline_missing && is_dlss_choice {
                    widgets::pill_locked(
                        ui,
                        fg.label(),
                        "缺少 Streamline 组件（sl.interposer.dll），无法启用 DLSS 插帧。",
                    );
                } else if options.smooth_motion && (is_dlss_choice || auto_would_use_dlss) {
                    widgets::pill_locked(
                        ui,
                        fg.label(),
                        "已开启 NVIDIA Smooth Motion，DLSS 插帧已自动灰显禁用；关闭下方 Smooth Motion 后即可恢复选择。",
                    );
                } else if widgets::pill(ui, options.xess_fg_mult == 0 && options.framegen == fg, fg.label()) {
                    options.framegen = fg;
                    if fg != FrameGen::Off {
                        options.xess_fg_mult = 0;
                        if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                            options.frame_generator_override.clear();
                        }
                    }
                    if is_dlss_framegen(fg, dlss_ok, dlss_framegen) {
                        options.smooth_motion = false;
                    }
                }
            }
        });

        // 独立一列：Intel XeSS 3.0 插帧 + XeLL 低延迟（2x / 3x / 4x，全显卡通用，与 NVIDIA Reflex 及 DLSS/FSR 插帧严格互斥）
        ui.add_space(tokens::M);
        item_heading(
            ui,
            "Intel XeSS 3.0 插帧 + XeLL 低延迟",
            if options.xess_fg_mult >= 2 {
                "已开启 · 自动互斥 Reflex"
            } else {
                "全显卡通用 · Intel Arc 推荐"
            },
            if options.xess_fg_mult >= 2 {
                theme::good()
            } else {
                theme::accent()
            },
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            for &(mult, label) in &[
                (0u8, "关闭"),
                (2u8, "XeSS 2x + XeLL（推荐）"),
                (3u8, "XeSS 3x + XeLL"),
                (4u8, "XeSS 4x + XeLL"),
            ] {
                if widgets::pill(ui, options.xess_fg_mult == mult, label) {
                    options.xess_fg_mult = mult;
                    if mult >= 2 {
                        options.framegen = FrameGen::Off;
                        options.smooth_motion = false;
                        options.reflex = ReflexMode::Off;
                        options.frame_generator_override = "xess".to_string();
                        if options.dlss_mode == DlssMode::Off {
                            options.dlss_mode = DlssMode::Quality;
                        }
                    } else if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                        options.frame_generator_override.clear();
                    }
                }
            }
        });
        explain(
            ui,
            "全显卡支持 2x / 3x / 4x XeSS 帧生成：NVIDIA RTX 20/30/40/50 显卡自动启用内置 dlssg_sm86 v0.4.3（Engine=XeSS，通过 DLSS-G 管线无缝解锁 2x/3x/4x XeSS-FG）；Intel Arc / AMD 显卡自动走随包官方 bin\\xess\\libxess_fg.dll + libxell.dll。开启时自动与上方 DLSS/FSR 插帧互斥。",
        );

        let dlss_fg_active = is_dlss_framegen(options.framegen, dlss_ok, dlss_framegen);
        let resolved_fg =
            resolve_framegen(options, dlss_upscaling, dlss_framegen, streamline_missing);

        if !dlss_upscaling {
            if resolved_fg == FrameGen::Fsr3 {
                explain(
                    ui,
                    "当前生效：AMD / Intel PC FidelityFX 帧生成（2x，已随包内置官方 AMD 签名 DLL，保存后会持久化并同步到 F1，绝不自动回默认）。RX 9000 系列可在「进阶与排错」按需开启实验性 PC FSR 4。",
                );
            } else {
                explain(
                    ui,
                    "当前关闭插帧。AMD / Intel 显卡可直接点击上方「FSR 3 插帧（2x）」开启官方 FidelityFX 帧生成（支持 RX 6000 / 7000 / 9000 与 Intel Arc）。",
                );
            }
        } else if options.smooth_motion {
            explain(
                ui,
                "已开启 NVIDIA Smooth Motion 驱动级插帧：上方 DLSS 插帧已自动灰显锁定，防止与驱动插帧叠加引发果冻/高延迟。",
            );
        } else {
            explain(ui, options.framegen.description());
            if options.framegen != FrameGen::Off {
                explain(
                    ui,
                    "作用：在真实渲染帧之间 AI 插入中间帧，让画面翻倍丝滑。代价：多占 1.5–2 GB 显存并增加少量操作延迟；如果原生帧率本身低于 15 帧，插帧容易出残影。",
                );
            }
        }
        if eight_gb {
            let (text, warn) = options.framegen.eight_gb_hint();
            if warn {
                explain_warn(ui, text);
            } else {
                explain(ui, text);
            }
            // 4x/6x 在 8 GB 卡上可以选，但启动时会按 2x 跑：实测 6x 会先卡十几秒不出帧、
            // 再 0x887A0007 掉设备。这里说明白，免得玩家以为「选了没生效」是 bug。
            if !multiplier_fits_card(app.vram_bytes, options.framegen) {
                explain_warn(
                    ui,
                    "提醒：这块显存（8 GB 及以下）跑 3x/4x 有过卡住十几秒不出画面、然后显卡\
                     掉设备（0x887A0007）的记录。仍按你选的开——真卡了就改回 2x 或关掉插帧。",
                );
            }
        }

        // 帧生成依赖超分辨率提供运动矢量；若用户关闭了超分却开启了插帧，温和提醒开启 FSR / XeSS / DLSS。
        if effective_upscaler == UpscalerKind::Off && resolved_fg != FrameGen::Off {
            explain_warn(
                ui,
                "提示：帧生成需要搭配超分辨率（NVIDIA DLSS / AMD FSR / Intel XeSS）提供运动矢量；请在上方的「超分辨率引擎」里选「自动」或对应厂商超分。",
            );
        }

        // 3. NVIDIA Smooth Motion（与 DLSS 插帧严格双向灰显互斥）
        ui.add_space(tokens::M);
        item_heading(ui, "NVIDIA Smooth Motion（驱动级插帧）", "与 DLSS 插帧互斥", theme::accent());
        if !dlss_upscaling {
            toggle_row_locked(
                ui,
                "NVIDIA Smooth Motion 驱动级帧生成（仅 NVIDIA 显卡支持）",
                "此项由 NVIDIA 驱动提供；AMD / Intel 显卡请使用上方「FSR 3 插帧（2x）」。",
            );
        } else if dlss_fg_active {
            options.smooth_motion = false;
            toggle_row_locked(
                ui,
                "NVIDIA Smooth Motion 驱动级帧生成（已开 DLSS 插帧，自动灰显禁用）",
                "已启用 DLSS 插帧，为避免双重插帧冲突已自动灰显禁用 Smooth Motion；将上方帧生成改为「关闭」即可重新开启。",
            );
        } else {
            let was_on = options.smooth_motion;
            toggle_row(
                ui,
                "开启 NVIDIA Smooth Motion 驱动级 2x 插帧（开启后自动灰掉 DLSS 插帧）",
                &mut options.smooth_motion,
            );
            if !was_on
                && options.smooth_motion
                && is_dlss_framegen(options.framegen, dlss_ok, dlss_framegen)
            {
                options.framegen = FrameGen::Off;
            }
            explain(
                ui,
                "由 NVIDIA 驱动层提供 2x 插帧（与游戏内 DLSS 插帧二选一）。开启它会自动灰显禁用上方 DLSS 插帧；打开 DLSS 插帧也会自动灰显禁用本开关。",
            );
        }

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("更多帧生成与动态模糊微调（后端 / MVFG / 原生比例 / 动态模糊）")
                .size(tokens::BODY)
                .strong()
                .color(theme::text()),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(tokens::XS);
            item_heading(ui, "帧生成后端（与 F1 同步）", "默认自动", theme::accent());
            pills(
                ui,
                &mut options.fg_backend,
                &crate::options::FgBackend::ALL,
                crate::options::FgBackend::label,
            );
            explain(
                ui,
                "默认「自动」使用 Streamline（Darner 风格）；如遇到特定驱动下插帧异常，可切「NGX 原生」对比测试。",
            );

            ui.add_space(tokens::M);
            item_heading(ui, "帧生成算法覆写（与 F1 frame_generator 同步）", "DLSS / FSR / XeSS", theme::accent());
            ui.horizontal_wrapped(|ui| {
                for &(val, label) in &[
                    ("", "自动（跟随上方插帧选项）"),
                    ("dlss", "DLSS 帧生成"),
                    ("fsr", "AMD FSR 3 帧生成"),
                    ("xess", "Intel XeSS 3.0 插帧 + XeLL（需重启生效）"),
                ] {
                    if widgets::pill(ui, options.frame_generator_override == val, label) {
                        options.frame_generator_override = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "NVIDIA 40/50 系推荐 DLSS 帧生成；RTX 20/30 系、AMD 与 Intel 显卡可选 AMD FSR 3（2x）或 Intel XeSS（需重启游戏生效）。",
            );

            ui.add_space(tokens::M);
            item_heading(ui, "游戏原生渲染比例（与 F1 scaling_mode 同步）", "关闭外部超分时生效", theme::text_muted());
            ui.horizontal_wrapped(|ui| {
                for &(val, label) in &[
                    ("", "游戏默认"),
                    ("1/2", "1/2"),
                    ("2/3", "2/3"),
                    ("3/4", "3/4"),
                    ("4/5", "4/5"),
                    ("5/6", "5/6"),
                    ("7/8", "7/8"),
                    ("9/10", "9/10"),
                    ("1/1", "1/1 原生"),
                ] {
                    if widgets::pill(ui, options.scaling_mode == val, label) {
                        options.scaling_mode = val.to_string();
                    }
                }
            });

            ui.add_space(tokens::M);
            item_heading(ui, "动态模糊与参数微调（与 F1 同步）", "按个人喜好", theme::accent());
            pills(
                ui,
                &mut options.motion_blur,
                &crate::options::MotionBlur::ALL,
                crate::options::MotionBlur::label,
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("模糊上限 (Limit)："));
                for &(val, label) in &[("", "默认(16)"), ("4", "4"), ("8", "8"), ("12", "12"), ("16", "16"), ("24", "24"), ("32", "32")] {
                    if widgets::pill(ui, options.motion_blur_limit == val, label) {
                        options.motion_blur_limit = val.to_string();
                    }
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("模糊强度 (Scale)："));
                for &(val, label) in &[("", "默认(1)"), ("0.25", "0.25"), ("0.5", "0.5"), ("0.75", "0.75"), ("1", "1.0"), ("1.5", "1.5"), ("2", "2.0")] {
                    if widgets::pill(ui, options.motion_blur_scale == val, label) {
                        options.motion_blur_scale = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "快速转镜头或高速开车时的运动模糊；觉得晕镜头或开插帧有残影时建议选「关闭」。",
            );
        });

        // 4. MFG 解锁器开关（保留并按卡型智能默认）
        ui.add_space(tokens::M);
        let mfg_active = options
            .mfg_mode
            .resolve(resolved_fg, dlss_upscaling, dlss_framegen, dlss_mfg);
        let (mfg_badge, mfg_color) = if !dlss_upscaling {
            ("仅 N 卡适用", theme::text_muted())
        } else if mfg_active {
            ("本次将开启 MFG", theme::good())
        } else {
            ("本次关闭 MFG", theme::text_muted())
        };
        item_heading(ui, "MFG 解锁器（MFGUnlocker）", mfg_badge, mfg_color);
        if !dlss_upscaling {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
                for mode in MfgMode::ALL {
                    widgets::pill_locked(
                        ui,
                        mode.label(),
                        "MFG 解锁器仅面向 NVIDIA RTX 20 / 30 / 40 系 DLSS 插帧，AMD / Intel 显卡绝不会加载。",
                    );
                }
            });
            explain(ui, "非 NVIDIA 显卡不会加载 MFG 解锁器。");
        } else {
            pills(ui, &mut options.mfg_mode, &MfgMode::ALL, MfgMode::label);
            let card_rule = if dlss_mfg {
                "检测到 RTX 50 系：原生支持 2x / 3x / 4x 多帧，「自动」模式下默认关闭 MFG（不挂第三方钩子）。"
            } else if dlss_framegen {
                "检测到 RTX 40 系：「自动」模式下 DLSS 2x 自动关闭 MFG（走原生更稳），选 DLSS 3x / 4x 自动开启 MFG。"
            } else {
                "检测到 RTX 20 / 30 系（无原生光流）：「自动」模式下开启 DLSS 插帧（2x/3x/4x）默认自动开启 MFG 解锁。"
            };
            explain(ui, card_rule);
            explain(ui, options.mfg_mode.description());
            if options.mfg_mode == MfgMode::Off && !dlss_framegen && dlss_fg_active {
                explain_warn(
                    ui,
                    "⚠ 当前在 RTX 20 / 30 系上手动「强制关闭」了 MFG：无原生光流的显卡关掉 MFG 后 DLSS 插帧不会出帧，建议改回「自动（推荐）」。",
                );
            }
        }

        // 5. 帧率上限
        ui.add_space(tokens::M);
        item_heading(ui, "帧率上限", "一般保持不限", theme::good());
        pills(ui, &mut options.fps_cap, &FpsCap::ALL, FpsCap::label);
        explain(
            ui,
            "帧数波动大、一顿一顿 → 可锁 60 稳帧时间；追求最低操作延迟 → 保持「不限」；30 帧为原版主机节奏。",
        );

        // 6. 江彻独家极速加速（Turbo）与社区实验 GPU 优化（均与游戏内 F1 双向同步）
        ui.add_space(tokens::M);
        item_heading(ui, "江彻极速加速 (Turbo)（与 F1 同步）", "独家 CPU 录制减负", theme::accent());
        toggle_row(
            ui,
            "开启江彻极速加速（描述符 1024 分片锁 + 每线程纹理查找缓存 + 命令列表拷贝记忆化，下次启动生效）",
            &mut options.turbo_mode,
        );
        explain(
            ui,
            "江彻整合包独家打包：将引擎 v1.2.3 内置的 3 项 CPU 录制热路径加速整合成一键开关，降低主城/高绘制数场景下的多线程锁争用；\
             如极个别显卡不兼容，随时关闭即可无损回退。",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "社区实验 GPU 优化（与 F1 同步）", "默认关闭 = CNF 官方稳定", theme::text_muted());
        toggle_row(
            ui,
            "开启社区版宽全局 GPU 拷贝屏障与 5 项实验性 GPU 优化（下次启动生效）",
            &mut options.community_perf_opts,
        );
        explain(
            ui,
            "关闭（推荐）：严格走 CNF 官方稳定屏障与默认路径，减少部分机器上的 Low 帧抖动；\
             开启：启用社区版 5 项实验性 GPU CPU 开销优化（堆表缓存、拷贝批处理、视图镜像、列表复用、非阻塞释放）及宽拷贝屏障。",
        );
    });
}

fn basic_texture_sharpen_card(app: &mut App, ui: &mut Ui) {
    let vram = app.vram_bytes;
    let vram_gb = vram as f64 / (1024.0 * 1024.0 * 1024.0);

    theme::card(ui, |ui| {
        card_title_with_badge(ui, "4. 贴图、光追与锐化", "防爆显存与提帧关键", theme::accent());

        // 3 档光线追踪开关（每次切换都弹出确认提示：需重新编译受影响的着色器管线）
        let rt_tier = app.settings.rt_tier.min(2);
        item_heading(
            ui,
            "光线追踪档位（3 档可选）",
            crate::larp_direct::rt_tier_short_label(rt_tier),
            match rt_tier {
                1 => theme::accent(),
                2 => theme::warn(),
                _ => theme::good(),
            },
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            if widgets::pill(ui, rt_tier == 0, "路线A（去重度光追阴影 · 均衡推荐）")
                && rt_tier != 0
            {
                app.rt_confirm_pending = Some(0);
            }
            if widgets::pill(ui, rt_tier == 1, "完整光追（10 GB+ 推荐 · 原版光影）") && rt_tier != 1 {
                app.rt_confirm_pending = Some(1);
            }
            if widgets::pill(ui, rt_tier == 2, "关闭光追（室内补光 · 低配冲高帧 +40~80%）")
                && rt_tier != 2
            {
                app.rt_confirm_pending = Some(2);
            }
        });
        explain(
            ui,
            "• 路线A（画质均衡推荐）：跳过 31 组重度光追阴影，保留反射与 RTGI 全局光照，室内明亮；\n\
             • 完整光追（10 GB+ 推荐）：原版全光追，光影最完整；\n\
             • 关闭光追（室内补光冲高帧）：彻底卸载 RTGI/反射/BVH 算力并省 ~1.5 GB 显存，引擎呈现层自动开启智能暗部补光解决室内发黑。",
        );
        ui.add_space(tokens::S);

        let options = &mut app.settings.options;

        item_heading(
            ui,
            "DLSS 光线重构 / 光线重建（与 F1 同步）",
            if options.dlss_rr {
                "已开启 · RTX 专用"
            } else {
                "默认关闭 · 8G 显存慎开"
            },
            if options.dlss_rr {
                theme::accent()
            } else {
                theme::text_muted()
            },
        );
        toggle_row(
            ui,
            "开启 DLSS 光线重构降噪（Ray Reconstruction，替代原版光追降噪器，减少反射噪点与闪烁）",
            &mut options.dlss_rr,
        );
        explain(
            ui,
            "仅 NVIDIA RTX 显卡在开启光追 + DLSS 超分时生效（非 N 卡自动忽略）；12 GB+ 显卡推荐开启，8 GB 显存同时开插帧时建议关闭以防显存高压掉帧。",
        );
        if options.dlss_rr && rt_tier == 2 {
            explain_warn(
                ui,
                "提示：当前光追档位为「关闭光追」，光线重构不会生效；切回「路线A」或「完整光追」即可生效。",
            );
        } else if options.dlss_rr && vram > 0 && vram <= EIGHT_GB_VRAM_CEIL {
            explain_warn(
                ui,
                "提示：当前显卡 ≤ 8 GB，同时开启光线重构 + 帧生成容易触发显存高压导致卡顿，如掉帧请关闭此项。",
            );
        }
        ui.add_space(tokens::S);

        item_heading(ui, "智能光追远景剪枝（TLAS Prune）", "v4.2.0 提帧黑科技", theme::good());
        pills(
            ui,
            &mut options.rt_tlas_prune,
            &crate::options::RtTlasPrune::ALL,
            crate::options::RtTlasPrune::label,
        );
        explain(
            ui,
            "开启光追时生效：GPU 侧仅剪除 220m / 140m 外远景光追实例，近中景阴影/RTGI/反射 100% 完整且绝不漂移。",
        );

        ui.add_space(tokens::S);
        item_heading(ui, "深度性能提帧开关", "稳帧提速 · 零闪退", theme::good());
        toggle_row(
            ui,
            "体积云 / 体积流体中档省电提帧（隔帧更新 3D 云雾密度场，肉眼几乎无差、零闪屏）",
            &mut options.volumetrics_half_rate,
        );
        ui.add_space(tokens::M);

        item_heading(ui, "纹理细节（与 F1 同步 · 不重译着色器）", "8 GB 卡推荐降 1 级", theme::warn());
        let mut td = options.texture_detail.normalized();
        pills(
            ui,
            &mut td,
            &TextureDetail::UI_CHOICES,
            TextureDetail::label,
        );
        if td != options.texture_detail.normalized() {
            options.texture_detail = td;
        }
        explain(ui, options.texture_detail.hint());
        explain(
            ui,
            &format!(
                "当前本机显存 {vram_gb:.1} GB → 实际生效：{}。改低可显著防爆显存/掉帧，且不会重译着色器。",
                options.texture_detail.resolved_label(vram),
            ),
        );

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "各向异性过滤 16×（LARP_ANISO_16）",
            if options.aniso_16 {
                "已开启 · 强制 16×"
            } else {
                "默认关闭 · 防衣服闪烁"
            },
            if options.aniso_16 {
                theme::accent()
            } else {
                theme::text_muted()
            },
        );
        toggle_row(
            ui,
            "开启强制 16× 各向异性过滤（拉满远处路面与斜角贴图清晰度，下次启动生效）",
            &mut options.aniso_16,
        );
        explain(
            ui,
            "关闭（推荐）：按游戏原版各向异性采样，避免 NPC 衣服织物与精细材质摩尔纹闪烁；开启后所有各向异性采样器统一拉满至 16×。",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "超分锐化（与 F1 同步）", "几乎不掉帧", theme::good());
        pills(ui, &mut options.sharpen, &Sharpen::ALL, Sharpen::label);
        explain(
            ui,
            match options.sharpen {
                Sharpen::Off => "关闭（0）：游戏原样输出，适合 1440p/4K 原生或 DLAA。",
                Sharpen::Soft => "轻（0.3）：轻微提清晰度，观感自然无毛边（与 F1 0.3 对齐）。",
                Sharpen::Crisp => "清晰（0.7）：推荐搭配 720p / 超分性能档，把糊边拉清晰（与 F1 0.7 对齐）。",
                Sharpen::Max => "强（1.0）：锐度很硬，草木和铁丝网容易发白噪点，仅画面很糊时再用（与 F1 1 对齐）。",
            },
        );
        explain(
            ui,
            "算法固定 NIS（边缘锐化）：只拉边缘的对比度，不跟着放大噪点。\
             CAS 会把纹理细节和颗粒一起锐化，低内渲染分辨率下更容易出白点，所以不再提供。",
        );
    });
}

fn basic_lighting_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "5. 光照与光线追踪（与 F1 同步）", "吃显卡大户", theme::warn());
        let options = &mut app.settings.options;

        // 唯一的光追 3 档入口：同步更新 rt_mode 和旧布尔 raytracing，彻底杜绝状态打架。
        item_heading(ui, "光线追踪模式", "默认关闭最流畅", theme::warn());
        let mut rt = options.effective_rt();
        pills(ui, &mut rt, &RtMode::ALL, RtMode::label);
        options.rt_mode = rt;
        options.raytracing = rt == RtMode::Hardware;

        match rt {
            RtMode::Off => {
                explain(
                    ui,
                    "当前关闭（推荐）：使用下方「间接光补偿（伪光追）」，观感接近且几乎零性能开销，最稳最流畅。",
                );
            }
            RtMode::Software => {
                explain_warn(
                    ui,
                    "⚠ 软件光追（BVH）：用着色器算光追，帧数会大幅下降且显存占用明显升高。掉帧严重请改回「关闭」。",
                );
            }
            RtMode::Hardware => {
                explain_warn(
                    ui,
                    "⚠ 硬件光追（DXR 1.1，实验性）：需要 RTX 20 及以上显卡。室内反弹光与水面反射为真实计算，但首次开启会重译光追着色器、明显掉帧且显存需求大增；建议 12 GB+ 显卡或拍照看画面时开启，遇到水面噪点/卡顿请改回「关闭」。",
                );
            }
        }

        ui.add_space(tokens::S);
        item_heading(ui, "智能光追远景剪枝（TLAS Prune）", "开光追提帧黑科技", theme::good());
        pills(
            ui,
            &mut options.rt_tlas_prune,
            &crate::options::RtTlasPrune::ALL,
            crate::options::RtTlasPrune::label,
        );
        explain(
            ui,
            "开启光追时生效：仅在 GPU 侧剔除 220m / 140m 外的远景光追实例，近中景光追阴影、RTGI 与反射 100% 完整且绝不漂移，大幅降低复杂市区光追开销。",
        );

        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "真异步计算队列（LARP_ASYNC_COMPUTE：独显硬件并行跑计算与图形，提帧 +5~12%，旧驱动不稳可关）",
            &mut options.async_compute,
        );
        toggle_row(
            ui,
            "体积云 / 体积流体中档省电提帧（隔帧更新 3D 云雾密度场，肉眼几乎无差、零闪屏）",
            &mut options.volumetrics_half_rate,
        );

        ui.add_space(tokens::M);
        if rt != RtMode::Off {
            toggle_row_locked(
                ui,
                "间接光补偿（伪光追：已开光追，自动由光追接管）",
                "开启软件/硬件光追后，暗部由光线追踪接管，这一项暂不参与；关掉光追会自动恢复原来的勾选。",
            );
        } else {
            item_heading(ui, "间接光补偿（伪光追）", "推荐保持开启", theme::good());
            toggle_row(
                ui,
                "开启间接光补偿（让室内、建筑背光面不再死黑）",
                &mut options.ambient,
            );
            if options.ambient {
                ui.add_space(tokens::S);
                item_heading(ui, "无光追室内防变黑策略（#305）", "防灯光转出视野黑房", theme::accent());
                pills(
                    ui,
                    &mut options.ambient_mode,
                    &AmbientMode::ALL,
                    AmbientMode::label,
                );
                explain(ui, options.ambient_mode.description());
            } else {
                explain(
                    ui,
                    "不开光追时强烈建议保持开启；如果关掉它，室内和阴影处会变得漆黑一团。更细的雾效/暗部微调在「进阶与排错」里。",
                );
            }
        }
    });
}

// ---------------------------------------------------------------------------
// 分段 2：操控与键鼠
// ---------------------------------------------------------------------------

fn keyboard_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "操控设置", "手柄 / 键鼠均可", theme::good());
        match app.pad.as_deref() {
            Some(pad) => {
                ui.label(tokens::body(format!("已检测到手柄（{pad}）")).color(theme::good()));
            }
            None => {
                ui.label(tokens::body("暂未检测到 XInput 手柄").color(theme::text_muted()));
                explain(
                    ui,
                    "引擎原生支持 Xbox（XInput）和有线/蓝牙 PS5 DualSense / PS4 手柄（无需 DS4Windows）。蓝牙 DualSense 直接配对进游戏即可识别，下方可选「PS5 DualSense（原生）」。",
                );
            }
        }
        ui.add_space(tokens::M);

        item_heading(ui, "输入设备图标（与 F1 同步）", "默认自动即可", theme::good());
        pills(
            ui,
            &mut app.settings.options.controls_mode,
            &ControlsMode::ALL,
            ControlsMode::label,
        );
        explain(ui, app.settings.options.controls_mode.hint());
        ui.add_space(tokens::M);

        item_heading(ui, "原生 1:1 键鼠与自定义键位", "支持 TrueKeys 切换", theme::accent());
        toggle_row(
            ui,
            "启用汉化版 TKC 原生动作级键鼠（默认开启 · 游戏内按 F9 呼出中文改键菜单）",
            &mut app.settings.options.tkc_controls,
        );
        explain(
            ui,
            "由 mods\\tkc-controls.dll 直接注入游戏原生动作表（步行/载具/飞机独立键位 + 键盘渐进转向）。选「自动」时与物理手柄无缝共生；选「纯手柄 / DualSense」时自动互斥禁用；关闭此开关可随时切回 VODKA 内置固定单键位。",
        );
        ui.add_space(tokens::S);
        let bindings_ini = app
            .effective_data_dir()
            .map(|d| d.join("7952987A").join("bindings.ini").display().to_string())
            .unwrap_or_else(|| "data\\7952987A\\bindings.ini".into());
        explain(
            ui,
            &format!(
                "引擎已默认开启原生 1:1 鼠标视角与 GTA V PC 键位（进游戏按 F1 → 控制 可实时改键并自动保存）。真实生效键位文件：{bindings_ini}"
            ),
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "打开生效键位文件 (bindings.ini)") {
                if let Some(root) = crate::picker::launcher_dir() {
                    let data_dir = app
                        .effective_data_dir()
                        .unwrap_or_else(|| root.join("data"));
                    let file = data_dir.join("7952987A").join("bindings.ini");
                    if !file.is_file() {
                        let root_b = root.join("bindings.ini");
                        if root_b.is_file() {
                            if let Some(p) = file.parent() {
                                let _ = std::fs::create_dir_all(p);
                            }
                            let _ = std::fs::copy(&root_b, &file);
                        }
                    }
                    if file.is_file() {
                        crate::app_update::open_url(&file.display().to_string());
                    } else {
                        app.notice = Some(format!("没找到 {}", file.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "一键重置默认键位") {
                if let Some(root) = crate::picker::launcher_dir() {
                    let data_dir = app
                        .effective_data_dir()
                        .unwrap_or_else(|| root.join("data"));
                    let file = data_dir.join("7952987A").join("bindings.ini");
                    if let Some(p) = file.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let root_b = root.join("bindings.ini");
                    let res = if root_b.is_file() {
                        std::fs::copy(&root_b, &file).map(|_| ())
                    } else {
                        let _ = std::fs::remove_file(&file);
                        crate::larp_direct::push_to_larp_ini(
                            &data_dir,
                            &app.settings.options,
                            app.gpu,
                            app.settings.dlss_framegen,
                        )
                    };
                    match res {
                        Ok(()) => {
                            app.notice = Some(
                                "已重置为唯一固定 GTA V PC 键位（Space 跳 / Shift 冲刺 / Ctrl 蹲 / R 换弹 / F 上下车 / E 互动）。"
                                    .to_string(),
                            );
                        }
                        Err(e) => {
                            app.notice = Some(format!("重置键位失败：{e}"));
                        }
                    }
                }
            }
        });
        ui.add_space(tokens::M);

        item_heading(ui, "防打扰与操控手感（与 F1 同步）", "推荐默认", theme::good());
        toggle_row(
            ui,
            "强制英文输入法（推荐开启：防止按 WASD 走路时弹出中文输入法候选框）",
            &mut app.settings.options.ime_english,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "载具视角自动回正（开车时环顾四周，松手后视角自动回到车头正前方）",
            &mut app.settings.options.vehicle_auto_center,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "第一人称视角（实验性 · F7 切换；切回第三人称若人物隐身，上下车或按 V 切视角可恢复）",
            &mut app.settings.options.first_person,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "DualSense 自适应扳机（PS5 手柄有线/蓝牙连接时启用扳机阻力）",
            &mut app.settings.options.ds_triggers,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense 扳机力度："));
            for &(val, label) in &[
                ("", "默认"),
                ("strong", "强"),
                ("medium", "中"),
                ("weak", "弱"),
                ("off", "关闭"),
            ] {
                if widgets::pill(ui, app.settings.options.ds_trigger_strength == val, label) {
                    app.settings.options.ds_trigger_strength = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense 灯条颜色："));
            for &(val, label) in &[
                ("", "默认"),
                ("dynamic", "动态"),
                ("off", "关闭"),
                ("blue", "蓝"),
                ("red", "红"),
                ("amber", "琥珀"),
                ("magenta", "品红"),
                ("white", "白"),
            ] {
                if widgets::pill(ui, app.settings.options.ds_lightbar == val, label) {
                    app.settings.options.ds_lightbar = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense 触觉反馈："));
            for &(val, label) in &[("", "默认"), ("auto", "自动"), ("1", "开启"), ("0", "关闭")] {
                if widgets::pill(ui, app.settings.options.ds_haptics == val, label) {
                    app.settings.options.ds_haptics = val.to_string();
                }
            }
            ui.add_space(tokens::S);
            ui.label(tokens::caption("增益："));
            for &(val, label) in &[
                ("", "默认"),
                ("0", "0 dB"),
                ("4", "+4 dB"),
                ("6", "+6 dB"),
                ("8", "+8 dB"),
                ("10", "+10 dB"),
                ("12", "+12 dB"),
                ("14", "+14 dB"),
            ] {
                if widgets::pill(ui, app.settings.options.haptics_gain == val, label) {
                    app.settings.options.haptics_gain = val.to_string();
                }
            }
        });
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("鼠标视角灵敏度："));
            for &(pct, label) in &[
                (25u16, "0.25"),
                (50, "0.5"),
                (75, "0.75"),
                (100, "1.0"),
                (125, "1.25"),
                (150, "1.5"),
                (200, "2.0"),
                (300, "3.0"),
            ] {
                if widgets::pill(ui, app.settings.options.mouse_sensitivity_pct == pct, label) {
                    app.settings.options.mouse_sensitivity_pct = pct;
                }
            }
        });
        ui.add_space(tokens::S);
        item_heading(ui, "开镜独立灵敏度（与 F1 同步）", "瞄准压枪更稳", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(6.0, 6.0);
            for (pct, label) in [
                (30, "0.3"),
                (50, "0.5"),
                (65, "0.65"),
                (80, "0.8"),
                (100, "1.0（同步）"),
                (125, "1.25"),
                (150, "1.5"),
            ] {
                if widgets::pill(ui, app.settings.options.ads_sensitivity_pct == pct, label) {
                    app.settings.options.ads_sensitivity_pct = pct;
                }
            }
        });
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "键盘驾驶（开启后 WASD 控制载具油门/刹车/转向；关闭则用鼠标左右键控车）",
            &mut app.settings.options.keyboard_driving,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "空手左键直接近战（徒手时点左键直接出拳，持枪时不影响开火）",
            &mut app.settings.options.lmb_melee,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "飞机鼠标直飞（驾驶飞机/直升机时用鼠标直接控制俯仰与滚转）",
            &mut app.settings.options.flight_mouse,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "鼠标 Y 轴反转（向上推鼠标低头、向下拉抬头）",
            &mut app.settings.options.mouse_invert_y,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "鼠标滚轮方向反转（武器/电台滚轮切换方向反向）",
            &mut app.settings.options.wheel_invert,
        );
        ui.add_space(tokens::M);
        explain(
            ui,
            "游戏内常用快捷键：F1 中文设置菜单 · F2 瓶颈诊断 · F3 性能监测 · F4 中文修改器 · F8 立即清理显存 · 键盘备用：Enter/Space 确认，Backspace 返回，Esc 菜单。",
        );
    });
}

// ---------------------------------------------------------------------------
// 分段 3：游戏内菜单 F1 / F2 / F3
// ---------------------------------------------------------------------------

fn f1_sync_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "游戏内 F1 / F2 / F3 双向同步", "自动生效", theme::good());
        let data_ini_dir = app
            .effective_data_dir()
            .map(|d| d.join("7952987A").display().to_string())
            .unwrap_or_else(|| "data\\7952987A".to_string());
        explain(
            ui,
            &format!(
                "• 启动器 → 游戏：你在启动器里改的每一项设置都会自动同步到 {data_ini_dir}\\settings.ini 与 menu_style.ini，进游戏按 F1 第一眼就能看见对应状态。\n\
                 • 游戏 → 启动器：你在游戏里按 F1 / F2 / F3 改完并保存，退出游戏后启动器会自动反向读回来，下次启动不会被覆盖。"
            ),
        );
        ui.add_space(tokens::M);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "立即从游戏内 F1 读取") {
                app.sync_from_darner_now();
            }
            if widgets::pill(ui, false, "立即写入 F1 文件") {
                app.sync_to_darner(true);
            }
            if widgets::pill(ui, false, "打开 F1 设置 (settings.ini)") {
                if let Some(dir) = app.effective_data_dir() {
                    let path = dir.join("7952987A").join("settings.ini");
                    if path.is_file() {
                        crate::app_update::open_url(&path.display().to_string());
                    } else {
                        app.notice = Some(format!("尚未生成 {}", path.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "打开 F1 菜单配置 (menu_style.ini)") {
                if let Some(dir) = app.effective_data_dir() {
                    let path = dir.join("7952987A").join("menu_style.ini");
                    if path.is_file() {
                        crate::app_update::open_url(&path.display().to_string());
                    } else {
                        app.notice = Some(format!("尚未生成 {}", path.display()));
                    }
                }
            }
        });
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        item_heading(ui, "F1 菜单外观设置（与 F1 统计/菜单页同步）", "实时生效", theme::accent());
        let options = &mut app.settings.options;
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("菜单风格："));
            if widgets::pill(ui, !options.menu_style_classic, "Darner 新版（默认）") {
                options.menu_style_classic = false;
            }
            if widgets::pill(ui, options.menu_style_classic, "经典纯文字面板") {
                options.menu_style_classic = true;
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("菜单背景透明度："));
            for &pct in &[0u8, 10, 20, 30, 40, 50, 60, 70, 80] {
                if widgets::pill(ui, options.menu_see_pct == pct, &format!("{pct}%")) {
                    options.menu_see_pct = pct;
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("菜单字号："));
            for &(val, label) in &[("", "标准"), ("medium", "稍大"), ("large", "大"), ("xlarge", "特大")] {
                if widgets::pill(ui, options.menu_text_size == val, label) {
                    options.menu_text_size = val.to_string();
                }
            }
        });
    });
}

fn f2_f3_overlay_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "帧率显示、F2 诊断 & F3 性能面板", "随时可开关", theme::accent());
        let options = &mut app.settings.options;

        toggle_row(
            ui,
            "帧率瓶颈诊断顾问（F2：实时告诉你当前卡在 GPU / CPU / 显存 / 还是编译）",
            &mut options.advisor,
        );

        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "进游戏默认展开详细性能监测面板（F3，进游戏后随时按 F3 开关）",
            &mut options.panel,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("F3 监控层模式（与 F1 同步）："));
            for &(val, label) in &[("0", "关闭"), ("mini", "迷你帧率条"), ("1", "详细面板")] {
                let active = if options.perf_overlay.is_empty() {
                    (val == "mini" && options.overlay) || (val == "0" && !options.overlay)
                } else {
                    options.perf_overlay == val
                };
                if widgets::pill(ui, active, label) {
                    options.perf_overlay = val.to_string();
                    options.overlay = val != "0";
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("监控面板位置："));
            for &(val, label) in &[
                ("", "默认"),
                ("top-left", "左上"),
                ("top-right", "右上"),
                ("bottom-left", "左下"),
                ("bottom-right", "右下"),
            ] {
                if widgets::pill(ui, options.panel_corner == val, label) {
                    options.panel_corner = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("面板缩放："));
            for &(val, label) in &[
                ("", "默认"),
                ("60", "60%"),
                ("80", "80%"),
                ("100", "100%"),
                ("120", "120%"),
                ("140", "140%"),
            ] {
                if widgets::pill(ui, options.panel_scale == val, label) {
                    options.panel_scale = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("面板不透明度："));
            for &pct in &[0u8, 25, 50, 75, 100] {
                if widgets::pill(ui, options.panel_opacity == pct, &format!("{pct}%")) {
                    options.panel_opacity = pct;
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("面板配色："));
            for &(val, label) in &[
                ("", "默认"),
                ("black", "纯黑"),
                ("graphite", "石墨"),
                ("navy", "藏青"),
                ("midnight", "午夜蓝"),
                ("plum", "梅紫"),
                ("violet", "紫罗兰"),
                ("forest", "森绿"),
                ("petrol", "青蓝"),
                ("wine", "酒红"),
                ("brown", "暖棕"),
            ] {
                if widgets::pill(ui, options.panel_color == val, label) {
                    options.panel_color = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        toggle_row(ui, "迷你面板显示详细指标（panel_small_detail）", &mut options.panel_small_detail);
        ui.add_space(tokens::S);
        ui.label(tokens::caption("F3 面板显示内容（按需勾选，只影响监控显示，不影响画质）："));
        ui.add_space(tokens::XS);
        toggle_row(ui, "帧率与单帧耗时（FPS）", &mut options.panel_fps);
        toggle_row(ui, "主机模式与版本（Game）", &mut options.panel_game);
        toggle_row(ui, "分辨率 / DLSS / 光追状态（Picture）", &mut options.panel_picture);
        toggle_row(ui, "GPU 耗时与绘制数（GPU）", &mut options.panel_gpu);
        toggle_row(ui, "游戏内存与显存占用（Memory）", &mut options.panel_memory);
        toggle_row(ui, "CPU 占用与剩余内存（CPU）", &mut options.panel_cpu);
        toggle_row(ui, "硬件型号概览（Specs）", &mut options.panel_specs);
        toggle_row(ui, "最近 2 分钟帧率曲线图（Graphs）", &mut options.panel_graphs);
        toggle_row(ui, "显示监控面板自身耗时（Cost）", &mut options.panel_cost);
    });
}

// ---------------------------------------------------------------------------
// 分段 4：系统与文件
// ---------------------------------------------------------------------------

fn window_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title(ui, "启动器窗口行为");
        toggle_row(
            ui,
            "启动游戏后把启动器最小化到任务栏",
            &mut app.settings.minimize_on_launch,
        );
        if !app.settings.minimize_on_launch {
            ui.add_space(tokens::XS);
            toggle_row(
                ui,
                "启动游戏后保持启动器开启（不自动退出）",
                &mut app.settings.keep_open_after_launch,
            );
        }
        explain(
            ui,
            "开启最小化后，游戏启动时启动器缩到任务栏、暂停背景音乐；游戏退出后自动恢复窗口并反向同步 F1/F2/F3 设置。",
        );
        ui.add_space(tokens::M);
        item_heading(ui, "琉璃液态玻璃外观（LiuLi 风格）", "即时生效 · 仅作用于上层控件", theme::brand());
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("主题色："));
            for (idx, pal) in crate::theme::PALETTES.iter().enumerate() {
                let selected = app.settings.theme_palette as usize == idx;
                if widgets::pill(ui, selected, pal.name) {
                    app.settings.theme_palette = idx as u8;
                    crate::theme::set_palette_index(idx);
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("玻璃强度："));
            for &(label, val) in &[("弱 (55%)", 0.55_f32), ("标准 (78%)", 0.78_f32), ("强 (92%)", 0.92_f32)] {
                let active = (app.settings.glass_opacity - val).abs() < 0.05;
                if widgets::pill(ui, active, label) {
                    app.settings.glass_opacity = val;
                    crate::theme::set_glass_opacity(val);
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal(|ui| {
            ui.label(tokens::caption("微调透明度"));
            let mut op = app.settings.glass_opacity;
            if ui
                .add(
                    egui::Slider::new(&mut op, 0.45..=0.95)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                app.settings.glass_opacity = op;
                crate::theme::set_glass_opacity(op);
            }
            ui.label(tokens::caption(format!("{:.0}%", op * 100.0)));
        });
        explain(
            ui,
            "参考开源「琉璃 LiuLi」iOS 26 液态玻璃规范：背景提供柔和主题色弥散光，顶部悬浮导航栏、主按钮与交互态开关采用四层液态玻璃折射，普通内容卡片保持干净深色哑光不糊字。",
        );
    });
}

fn paths_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "常用日志与配置文件（自动查找）", "反馈问题常用", theme::accent());
        explain(
            ui,
            "遇到闪退或进不去游戏需要发日志排查时，直接点下方两个日志按钮即可自动定位到最新日志所在目录。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "打开游戏日志文件夹") {
                app.open_game_log_dir();
            }
            if widgets::pill(ui, false, "打开启动器日志文件夹") {
                app.open_launcher_log_dir();
            }
            if widgets::pill(ui, false, "打开生效键位 (bindings.ini)") {
                if let Some(root) = crate::picker::launcher_dir() {
                    let data_dir = app
                        .effective_data_dir()
                        .unwrap_or_else(|| root.join("data"));
                    let file = data_dir.join("7952987A").join("bindings.ini");
                    if !file.is_file() {
                        let root_b = root.join("bindings.ini");
                        if root_b.is_file() {
                            if let Some(p) = file.parent() {
                                let _ = std::fs::create_dir_all(p);
                            }
                            let _ = std::fs::copy(&root_b, &file);
                        }
                    }
                    if file.is_file() {
                        crate::app_update::open_url(&file.display().to_string());
                    } else {
                        app.notice = Some(format!("没找到 {}", file.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "打开 F1 设置 (settings.ini)") {
                if let Some(dir) = app.effective_data_dir() {
                    let file = dir.join("7952987A").join("settings.ini");
                    if file.is_file() {
                        crate::app_update::open_url(&file.display().to_string());
                    } else {
                        app.notice = Some(format!("尚未生成 {}", file.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "打开启动器设置目录") {
                if let Some(dir) = crate::store::current_path()
                    .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
                {
                    let _ = std::fs::create_dir_all(&dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
        });
    });
}

fn music_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title(ui, "背景音乐");
        let before = app.settings.music;
        toggle_row(
            ui,
            "进入启动器时自动播放背景音乐（启动游戏后自动暂停）",
            &mut app.settings.music,
        );
        if before != app.settings.music
            && let Some(root) = crate::picker::launcher_dir()
        {
            app.music.set_wanted(app.settings.music, &root);
        }
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            ui.label(tokens::caption("音量"));
            let mut volume = app.settings.music_volume;
            if ui
                .add(
                    egui::Slider::new(&mut volume, 0.0..=1.0)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                app.settings.music_volume = volume;
                app.music.set_volume(volume);
            }
            ui.label(tokens::caption(format!("{:.0}%", volume * 100.0)));
        });
        ui.add_space(tokens::S);
        let count = app.music.tracks().len();
        ui.label(
            RichText::new(if count == 0 {
                "music 文件夹里还没有曲子。把 mp3 / flac / ogg / wav 放进去，按文件名顺序循环播放。"
                    .to_string()
            } else {
                format!("music 文件夹里找到 {count} 首，按文件名顺序循环播放。")
            })
            .color(if count == 0 { theme::warn() } else { theme::text_muted() })
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            if widgets::pill(ui, false, "重新扫描") {
                if let Some(root) = crate::picker::launcher_dir() {
                    app.music.rescan(&root);
                    let count = app.music.tracks().len();
                    app.notice = Some(if count == 0 {
                        "music 文件夹里没找到能放的曲子（支持 mp3 / flac / ogg / wav）。".into()
                    } else {
                        format!("找到 {count} 首。")
                    });
                }
            }
            if widgets::pill(ui, false, "打开 music 文件夹") {
                if let Some(root) = crate::picker::launcher_dir() {
                    let dir = crate::music::folder(&root);
                    let _ = std::fs::create_dir_all(&dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
        });
        if let Some(error) = &app.music.error {
            explain_warn(ui, error);
        }
    });
}

fn userdata_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title(ui, "引擎数据目录与存档备份");
        let data_label = app
            .effective_data_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "data\\".into());
        ui.label(tokens::caption(format!("当前数据目录：{data_label}")));
        let shown = app
            .user_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "（拿不到 %LOCALAPPDATA%）".into());
        ui.label(tokens::caption(format!("备份目录位置：{shown}")));
        explain(
            ui,
            "存放游戏存档（7952987A\\saves）与 F1 配置文件（settings.ini / menu_style.ini）。更改目录后通过 LARP_DATA_DIR 生效，绝不覆盖目标目录已有存档。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "更改数据/存档目录…") {
                app.browse_save_dir();
            }
            if widgets::pill(ui, false, "恢复默认（文档\\data）") {
                app.reset_save_dir();
            }
            if widgets::pill(ui, false, "打开数据目录") {
                if let Some(dir) = app.effective_data_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "打开备份文件夹") {
                if let Some(dir) = &app.user_dir {
                    let _ = std::fs::create_dir_all(dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "立即备份数据") {
                if let Some(data_dir) = app.effective_data_dir() {
                    match crate::userdata::backup_dir_to_root(&data_dir, "data") {
                        Ok(0) => app.notice = Some("数据目录已是最新，没有需要复制的文件。".into()),
                        Ok(count) => {
                            app.notice = Some(format!("已备份 {count} 个文件到用户备份目录。"))
                        }
                        Err(error) => app.notice = Some(format!("备份失败：{error}")),
                    }
                }
            }
        });
    });
}

/// 把字节数写成「1.2 GB」这种给人看的单位。
///
/// 不用二进制前缀（GiB）：Windows 资源管理器显示的是 1024 进制但叫 GB，
/// 玩家会拿这个数字和 Explorer 里的对照，叫 GiB 就对不上了。
fn humansize(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn cache_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title(ui, "着色器缓存位置与清理（与 F1 工具页同步）");
        let shown = app
            .cache_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "（未确定）".into());
        ui.label(tokens::caption(format!("当前位置：{shown}")));
        if app.cache_info_rx.is_some() {
            ui.label(tokens::muted("正在统计占用…（文件很多时要几秒）"));
        } else {
            match &app.cache_info {
                Some(info) if info.exists => {
                    ui.label(tokens::body(format!(
                        "当前占用：{}（{} 个文件）",
                        humansize(info.bytes),
                        info.files
                    )));
                    for (name, bytes, files) in info.parts.iter().take(4) {
                        ui.label(tokens::caption(format!(
                            "　· {name}：{}（{files} 个文件）",
                            humansize(*bytes)
                        )));
                    }
                }
                Some(_) => {
                    ui.label(tokens::muted(
                        "这个目录还不存在——没预热过着色器，缓存是空的。",
                    ));
                }
                None => {
                    ui.label(tokens::muted("（未确定缓存目录）"));
                }
            }
        }
        match app.pipelines {
            Some(ledger) if !ledger.is_empty() => ui.label(tokens::caption(format!(
                "管线账本：已生成 {} 条（跳过 {} 条）",
                ledger.made, ledger.failed
            ))),
            Some(ledger) => ui.label(tokens::caption(format!(
                "管线账本：尚无已生成管线（跳过 {} 条）",
                ledger.failed
            ))),
            None => ui.label(tokens::caption("管线账本：当前目录尚未产生预热记录")),
        };
        explain(
            ui,
            "建议把缓存放在本机固态盘（SSD），外接盘或机械盘会让进图与贴图加载变慢。更改目录后会通过 LARP_CACHE_DIR 生效，新缓存将写入所选目录。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "更改缓存目录…") {
                app.pick_cache_folder();
            }
            if widgets::pill(ui, false, "恢复默认位置") {
                app.reset_cache_folder();
            }
            if widgets::pill(ui, false, "打开缓存目录") {
                if let Some(dir) = &app.cache_dir {
                    let _ = std::fs::create_dir_all(dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "刷新占用") {
                app.refresh_cache_info();
            }
            if widgets::secondary_button(ui, !app.is_busy(), "清除着色器缓存").clicked() {
                app.confirm_clean = true;
            }
            let scanning = app.scanned_caches_rx.is_some();
            if widgets::secondary_button(
                ui,
                !scanning && !app.is_busy(),
                if scanning {
                    "正在扫描全盘…"
                } else {
                    "全盘检测残留缓存"
                },
            )
            .clicked()
            {
                app.start_scan_all_caches();
            }
        });

        // 全盘多盘符残留着色器缓存检测结果（C/D/E/... 及 AppData）
        if app.scanned_caches_rx.is_some() {
            ui.add_space(tokens::S);
            ui.label(tokens::muted(
                "正在后台扫描 C/D/E 等本机盘符与 AppData 目录中的着色器缓存（仅扫描浅层目录，约 1–3 秒）…",
            ));
        } else if let Some(list) = app.scanned_caches.clone() {
            ui.add_space(tokens::M);
            ui.separator();
            ui.add_space(tokens::S);
            let residual_count = list.iter().filter(|c| !c.is_current).count();
            let residual_bytes: u64 = list
                .iter()
                .filter(|c| !c.is_current)
                .map(|c| c.bytes)
                .sum();
            ui.horizontal_wrapped(|ui| {
                if list.is_empty() {
                    ui.label(tokens::body("全盘检测结果：未发现任何着色器缓存目录。"));
                } else if residual_count == 0 {
                    ui.label(tokens::body(format!(
                        "全盘检测结果：共发现 {} 处（均为当前使用目录，无其他盘符旧版残留）。",
                        list.len()
                    )));
                } else {
                    ui.label(
                        tokens::body(format!(
                            "全盘检测结果：共发现 {} 处着色器缓存，其中 {} 处为其他目录/盘符的旧版残留（共占 {}）。",
                            list.len(),
                            residual_count,
                            humansize(residual_bytes)
                        ))
                        .color(theme::warn()),
                    );
                    let clean_all_id = egui::Id::new("cache_clean_all_confirm");
                    let clean_armed: bool = ui.ctx().data(|d| d.get_temp(clean_all_id)).unwrap_or(false);
                    if clean_armed {
                        if widgets::secondary_button(ui, !app.is_busy(), "确认清理全部残留?")
                            .clicked()
                        {
                            ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, false));
                            app.clean_all_residual_caches();
                        }
                        if widgets::pill(ui, false, "取消") {
                            ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, false));
                        }
                    } else if widgets::secondary_button(
                        ui,
                        !app.is_busy(),
                        "一键清理全部旧版残留",
                    )
                    .clicked()
                    {
                        ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, true));
                    }
                }
            });
            ui.label(tokens::caption(
                "安全提示：清理仅删除目录内的 pipelines / shaders / dstorage / images 及缓存账本，绝不删除游戏本体、存档或启动器。",
            ));
            ui.add_space(tokens::XS);
            let mut to_clean: Option<std::path::PathBuf> = None;
            for item in &list {
                egui::Frame::new()
                    .fill(theme::surface_inset())
                    .stroke(theme::stroke_soft())
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let (badge, badge_color) = if item.is_current {
                                ("[当前使用中]", theme::good())
                            } else {
                                ("[旧版残留]", theme::warn())
                            };
                            ui.label(
                                egui::RichText::new(badge)
                                    .size(tokens::CAPTION)
                                    .strong()
                                    .color(badge_color),
                            );
                            ui.label(
                                egui::RichText::new(item.dir.display().to_string())
                                    .size(tokens::CAPTION)
                                    .color(theme::text()),
                            );
                            ui.label(tokens::muted(format!(
                                "· {}（{} 个文件）",
                                humansize(item.bytes),
                                item.files
                            )));
                            if widgets::pill(ui, false, "打开") {
                                crate::app_update::open_url(&item.dir.display().to_string());
                            }
                            if widgets::secondary_button(ui, !app.is_busy(), "安全清理").clicked() {
                                to_clean = Some(item.dir.clone());
                            }
                        });
                    });
                ui.add_space(tokens::XS);
            }
            if let Some(dir) = to_clean {
                app.clean_specific_cache(&dir);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// 分段 5：进阶与排错（慎改 · 高危/实验/底层参数全部集中收口于此）
// ---------------------------------------------------------------------------

fn advanced_warning_banner(app: &mut App, ui: &mut Ui) {
    let fill = Color32::from_rgba_unmultiplied(theme::warn().r(), theme::warn().g(), theme::warn().b(), 20);
    let stroke = Stroke::new(1.2_f32, theme::warn());
    egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(tokens::radius(tokens::R_CARD))
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("⚠ 进阶与排错区：不懂的开关千万不要全打开！")
                        .size(tokens::SUBTITLE)
                        .strong()
                        .color(theme::warn()),
                );
            });
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(
                    "这里的很多开关并不是「开了就画质更好/帧数更高」——部分选项是拿帧率换排错（比如串行翻译、纹理即时复制），\
                     还有的会触发重译 6 万条着色器或引发画面条纹。普通玩家请保持默认；如果不小心改乱了，直接点下方按钮复原。",
                )
                .size(tokens::CAPTION)
                .color(theme::text()),
            );
            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary_button(ui, !app.is_busy(), "一键恢复安全推荐默认").clicked() {
                    app.apply_recommended_settings();
                }
            });
        });
}

fn safety_and_startup_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "内存防崩与启动策略", "保持默认最稳", theme::good());
        let settings = &mut app.settings;

        if !app.anticheat.is_empty() {
            explain_warn(
                ui,
                &format!(
                    "⚠ 检测到本机正在运行 {}：若进游戏几秒闪退，请退出反作弊并重启 Windows 后再试。",
                    app.anticheat.join("、")
                ),
            );
            ui.add_space(tokens::S);
        }

        toggle_row(
            ui,
            "启动前清理系统闲置内存（8 GB / 16 GB 内存推荐开启）",
            &mut settings.options.clean_memory,
        );
        explain(
            ui,
            "作用：把其他后台程序占着不用的待机内存还给系统，只清理闲置页，不影响正在运行的软件。",
        );
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "跳过人脸重定位与热浪后处理（LARP_LEAVE_OUT，推荐保持开启）",
            &mut settings.options.skip_face_heat,
        );
        explain(
            ui,
            "作用：跳过已知会引发拖影花屏的两个主机后处理过程并提升帧率。关掉可能导致人物面部或热浪区域拖影异常。",
        );
        ui.add_space(tokens::S);
        explain(
            ui,
            "提示：NVIDIA 着色器堆（8GB→1024 / 12–16GB→2048 / 24GB+→4096 MiB）已在「工具箱 → 系统优化」中自动管理，也可在游戏内 F1 → 内存页调整。",
        );
        ui.add_space(tokens::M);

        ui.label(tokens::body("着色器预编译并发线程").strong());
        ui.add_space(tokens::XS);
        ui.add(
            egui::Slider::new(&mut settings.jobs, 0..=32)
                .text("预编译线程数（0 = 自动按 CPU 核心数最大化）"),
        );
        explain(
            ui,
            "保持 0 即可自动使用最佳并发；16 GB 内存机器如果预编译时内存吃紧，可手动调低至 4～8。",
        );
        ui.add_space(tokens::M);
        item_heading(ui, "显卡显存总量上限（card_budget，与 F1 内存页同步）", "默认自动", theme::accent());
        ui.horizontal_wrapped(|ui| {
            for &(mb, label) in &[
                (0u32, "默认（自动）"),
                (4096, "4096 MB"),
                (6144, "6144 MB"),
                (8192, "8192 MB"),
                (10240, "10240 MB"),
                (12288, "12288 MB"),
            ] {
                if widgets::pill(ui, settings.options.card_budget_mb == mb, label) {
                    settings.options.card_budget_mb = mb;
                }
            }
        });
        explain(
            ui,
            "限制引擎向显卡声明的总显存预算；仅在需要手动压低显存峰值防止爆显存时调整，普通玩家保持默认即可。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("NVIDIA 阴影着色器替换 (191ecaed66eea3b1)："));
            if widgets::pill(ui, settings.options.nvidia_shadow_replace.is_empty(), "默认开启") {
                settings.options.nvidia_shadow_replace.clear();
            }
            if widgets::pill(ui, settings.options.nvidia_shadow_replace == "0", "跳过替换（排查阴影黑块/616 驱动）") {
                settings.options.nvidia_shadow_replace = "0".to_string();
            }
        });
        explain(
            ui,
            "如在特定 NVIDIA 驱动下出现光影/阴影马赛克黑块，可尝试切换为「跳过替换」对比排查。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("小物体剔除尺寸（small_cull_threshold，与 F1 同步）："));
            for (val, label) in [
                ("", "默认"),
                ("1", "1（轻度）"),
                ("2", "2（6核推荐）"),
                ("4", "4（强力省核）"),
            ] {
                if widgets::pill(ui, settings.options.small_cull_threshold == val, label) {
                    settings.options.small_cull_threshold = val.to_string();
                }
            }
        });
        explain(
            ui,
            "跳过屏幕占比极小的远景杂物绘制（即时生效），显著减少主城 CPU 提交数量与 1% Low 掉帧；6 核 CPU 推荐选「2」。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("画质一键预设（点击即刻高亮生效并写入 settings.ini）："));
            let gpu = app.gpu;
            let data_dir = app.effective_data_dir();
            let is_ultra = app.settings.rt_tier == 1
                && app.settings.full_ray_tracing
                && app.settings.options.texture_detail == crate::options::TextureDetail::Full
                && app.settings.options.small_cull_threshold == "0";
            let is_balanced = app.settings.rt_tier == 0
                && !app.settings.full_ray_tracing
                && !app.settings.options.dlss_rr;
            let busy = app.is_busy();
            ui.add_enabled_ui(!busy, |ui| {
                if widgets::pill(ui, is_ultra, "极致光追画质（12GB+ · 4.3.3 锐利满光追）") {
                    if let Some(dir) = data_dir.as_deref() {
                        match crate::larp_direct::apply_ultra_rt_preset(
                            dir,
                            &mut app.settings.options,
                            &mut app.settings.full_ray_tracing,
                            &mut app.settings.rt_tier,
                            gpu,
                            app.settings.dlss_framegen,
                        ) {
                            Ok(()) => {
                                app.notice = Some(
                                    "已应用「极致光追画质」：Series X + 完整光追 Ultra+ + 原尺寸贴图 + 质量超分 + 零远景剔除 + 关锐化防衣服闪烁，已写入 settings.ini（切换光追档位建议前往「着色器缓存」预编译）。".into(),
                                );
                            }
                            Err(e) => {
                                app.notice = Some(format!("应用「极致光追画质」失败：{e}"));
                            }
                        }
                    } else {
                        app.notice = Some("请先在「游戏目录」页设置游戏路径后再应用画质预设。".into());
                    }
                }
                if widgets::pill(ui, is_balanced, "恢复均衡默认画质（8GB 流畅）") {
                    if let Some(dir) = data_dir.as_deref() {
                        match crate::larp_direct::reset_ultra_rt_preset(
                            dir,
                            &mut app.settings.options,
                            &mut app.settings.full_ray_tracing,
                            &mut app.settings.rt_tier,
                            gpu,
                            app.settings.dlss_framegen,
                        ) {
                            Ok(()) => {
                                app.notice = Some(
                                    "已恢复「均衡默认画质」：路线 A + 均衡超分 + 高贴图 + 原生软阴影 + 关闭锐化/Mip 偏移，已写入 settings.ini。".into(),
                                );
                            }
                            Err(e) => {
                                app.notice = Some(format!("恢复「均衡默认画质」失败：{e}"));
                            }
                        }
                    } else {
                        app.notice = Some("请先在「游戏目录」页设置游戏路径后再恢复预设。".into());
                    }
                }
            });
        });
        explain(
            ui,
            "「极致光追画质」整合了 v4.3.3 高口碑清晰度与完整光追：自动切 Series X + 原尺寸贴图 + 质量超分 + 零远景剔除（0）+ 草地 LOD 1.5 + 光追阴影/BVH Ultra+（N 卡开光线重建），并保持锐化与 Mip 偏移关闭，彻底杜绝 NPC 衣服闪烁与布料摩尔纹。",
        );
        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "ReBAR 显存直写（LARP_HEAP_DIRECT，需 Win11 24H2+ 且开启 Resizable BAR）",
            &mut app.settings.options.heap_direct,
        );
        explain(
            ui,
            "默认关闭。开启后 CPU 直接通过 PCIe BAR 原地写入显存，减少图形队列等待拷贝队列的停顿；不支持 ReBAR 或非 Win11 24H2+ 的电脑会自动安全回退。",
        );
    });
}

fn quality_fix_and_experimental_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "画面排错与实验性功能", "⚠ 默认全关 · 按需开启", theme::warn());
        let options = &mut app.settings.options;

        toggle_row(
            ui,
            "串行翻译（VICTORY_THIN=0）——仅在人物头发变三角扇 / 骨骼错位时开",
            &mut options.serial_translate,
        );
        explain_warn(ui, "副作用：关闭并行翻译，会明显掉帧。画面正常切勿开启。");
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "纹理即时复制（VICTORY_LAZY_TEXTURES=0）——仅在角色脸部出现彩虹噪点时开",
            &mut options.eager_textures,
        );
        explain_warn(ui, "副作用：明显掉帧且大幅增加显存占用。无彩虹噪点切勿开启。");
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "瞬态目标显存复用（DARNER_ALIAS_TARGETS=2，实验性）",
            &mut options.alias_targets,
        );
        explain(
            ui,
            "作用：8 GB 显卡可省约 430 MB 显存（不重译着色器）。已知风险：少数车漆、玻璃或过场会出现条纹/色边，遇到直接关掉即可。",
        );
        ui.add_space(tokens::S);

        // 图形堆双胞胎：默认关。够不够格去问 D3D12（`CHECK_D3D12_FEATURE_GPU_UPLOAD_HEAP`），
        // 不再只看 Windows 版本——24H2 但 BIOS 里 ReBAR 关着一样是「不能用」。
        let win_build = crate::specs::windows_build();
        let heap = upload_heap_cached();
        let twin_ok = heap_twin_ok(win_build, heap.clone());
        toggle_row(
            ui,
            "图形堆双胞胎（VICTORY_HEAP_TWIN，实验性，默认关）",
            &mut options.heap_twin,
        );
        if !twin_ok {
            let build = win_build.map_or_else(|| "读不到".to_string(), |b| b.to_string());
            let why = match &heap {
                Ok(false) => "系统版本够，但这台机器没有可被 CPU 映射的显存：\
                    要么 BIOS 里的 Resizable BAR 没开（Above 4G Decoding + Re-Size BAR），\
                    要么这张卡本身不支持 ReBAR。"
                    .to_string(),
                Err(e) => format!("查不到：{e}"),
                Ok(true) => "系统版本不够。".to_string(),
            };
            explain_warn(
                ui,
                &format!(
                    "你这台机器开了也没用，建议保持关闭。\n· 当前系统 build {build}（需要 26100 及以上）\n· {why}\n\
                     引擎在这种情况下建不出副本，却已经把图形堆换成受内核监视的私有内存，\
                     结果只剩开销、没有收益。"
                ),
            );
        } else if options.heap_twin {
            explain_warn(
                ui,
                "已开启。前提是 BIOS 里的 Resizable BAR 已经打开（Above 4G Decoding + Re-Size BAR）：\
                 满足时每帧可省十几毫秒；不满足时引擎会打出 \
                 `no twin ... why=\"the driver has no GPU upload heaps\"`，\
                 那时这个开关只剩开销，请关掉。开完进一次游戏，看日志里有没有这行。",
            );
        } else {
            explain(
                ui,
                "作用：把游戏的图形堆在显存里建一份副本，GPU 直接读写副本，省掉每帧上万次写缺页\
                 （作者实测一帧 71 ms → 59 ms）。\
                 前提是 Windows 11 24H2 + BIOS 里 Resizable BAR 已开启；两个条件缺一个，\
                 副本建不出来但开销照付，反而更卡。确认自己满足再打开。",
            );
        }
        ui.add_space(tokens::S);

        item_heading(ui, "采样优先驻留（DARNER_SAMPLED_MARKS）", "⚠ 会重译 6 万条管线！", theme::bad());
        pills(
            ui,
            &mut options.engine_features,
            &EngineFeatures::ALL,
            EngineFeatures::label,
        );
        explain_warn(
            ui,
            &format!(
                "强烈建议保持「关闭」！上游实测连 3090 24 GB 开启都会变慢 ~10.7 ms/帧，且切换它会使现有着色器缓存全部失效、重译 6 万多条管线。（本机显存 {} GB → 当前策略：{}）",
                app.vram_bytes / (1024 * 1024 * 1024),
                if options.engine_features.for_vram(app.vram_bytes) {
                    "开启"
                } else {
                    "关闭（推荐）"
                }
            ),
        );
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "过场暂停插帧（DARNER_MOVIE_GATE，默认关）",
            &mut options.movie_gate,
        );
        explain_warn(
            ui,
            "副作用：开放世界里广告牌/电视经常解码视频，开启后可能导致整局游戏都不触发插帧！",
        );
        ui.add_space(tokens::XS);

        toggle_row(
            ui,
            "RTX 40 强开 3X 多帧（DARNER_FORCE_MFG_RTX40，实验性第三方模块）",
            &mut options.force_mfg_rtx40,
        );
        toggle_row(
            ui,
            "实验性 PC FSR 4（DARNER_PC_FSR，仅面向 RX 9000 等新 A 卡，默认关）",
            &mut options.pc_fsr4,
        );
    });
}

fn advanced_lighting_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "光照与阴影微调（F1 同步）", "进阶微调", theme::text_muted());
        let options = &mut app.settings.options;

        if options.effective_rt() == RtMode::Off && options.ambient {
            toggle_row(
                ui,
                "中性探针补光（DARNER_PROBE_NEUTRAL）：无探针数据时用中性灰替代杂色",
                &mut options.probe_neutral,
            );
            toggle_row(
                ui,
                "伪反射估算（DARNER_AMBIENT_SPECULAR）：无光追时估算环境反射（车身发绿发紫请关）",
                &mut options.ambient_specular,
            );
            toggle_row(
                ui,
                "旧版相机与法线（仅排查老版本光影差异用，默认关）",
                &mut options.ambient_precise,
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("雾效亮度上限（DARNER_AMBIENT_AIR）："));
                for (val, label) in [
                    ("1", "1.0 (默认)"),
                    ("1.5", "1.5"),
                    ("2", "2.0"),
                    ("", "无限制"),
                ] {
                    if widgets::pill(ui, options.ambient_air == val, label) {
                        options.ambient_air = val.to_string();
                    }
                }
            });
            ui.add_space(tokens::S);
        } else {
            explain(
                ui,
                "当前已开启光追或已关闭间接光补偿，上述伪光追微调项暂不参与。",
            );
            ui.add_space(tokens::S);
        }

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("暗部阴影提亮（DARNER_SHADOW_LIFT，夜晚太黑可适当调高）："));
            for pct in [0u8, 10, 20, 30, 50, 70, 100] {
                let lbl = if pct == 0 {
                    "关闭".to_string()
                } else {
                    format!("{pct}%")
                };
                if widgets::pill(ui, options.shadow_lift_pct == pct, &lbl) {
                    options.shadow_lift_pct = pct;
                }
            }
        });
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "水体深度光照（DARNER_WATER_LIGHT，默认关：部分显卡水下易出现黑块）",
            &mut options.water_light,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("重绘贴图刷新频率（DARNER_PAINTED_EVERY，越高越吃性能）："));
            for (val, label) in [(0u8, "关闭 (默认)"), (1, "每帧"), (4, "每 4 帧")] {
                if widgets::pill(ui, options.painted_every == val, label) {
                    options.painted_every = val;
                }
            }
        });
    });
}

fn f1_memory_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "F1 显存流式预算", "与 F1 双向同步", theme::accent());
        let options = &mut app.settings.options;

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("显存流式预算（stream_budget，8 GB 卡默认自动 3400 MB）："));
            for (mb, label) in [
                (0u32, "默认(自动)"),
                (2600, "2600 MB"),
                (3000, "3000 MB"),
                (3400, "3400 MB"),
                (3800, "3800 MB"),
                (4200, "4200 MB"),
                (4800, "4800 MB"),
                (5500, "5500 MB"),
            ] {
                if widgets::pill(ui, options.vram_budget_mb == mb, label) {
                    options.vram_budget_mb = mb;
                }
            }
        });
        explain(ui, "控制游戏流式贴图与网格预算；8 GB 显存卡默认自动套用 3400 MB（兼顾不爆显存与减少贴图流式拒绝），12 GB+ 可保持默认或调至 4200–5500 MB。");
    });
}

fn f1_pipeline_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "F1 高级管线提交（底层调试）", "⚠ 非排错勿动", theme::bad());
        let options = &mut app.settings.options;
        explain(
            ui,
            "与游戏内 F1 → 高级调试完全同步。默认档已经是最高流畅度且经过大量测试；仅在出现破面/缺块时逐项下调排查。",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("提交中继级数（DARNER_RELAY，默认 2 级）："));
            for (v, l) in [(2u8, "2 级"), (1, "1 级"), (0, "关闭")] {
                if widgets::pill(ui, options.relay_stage == v, l) {
                    options.relay_stage = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("显卡顺序步骤（DARNER_CARD_STEPS，默认 2 级）："));
            for (v, l) in [(2u8, "2 级"), (1, "1 级"), (0, "关闭")] {
                if widgets::pill(ui, options.card_steps == v, l) {
                    options.card_steps = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("间接绘制批处理（DARNER_INDIRECT_BATCH，默认 2 级）："));
            for (v, l) in [(2u8, "2 级"), (1, "1 级"), (0, "关闭")] {
                if widgets::pill(ui, options.indirect_batch == v, l) {
                    options.indirect_batch = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("显卡比对阈值（DARNER_CARD_BUFFERS_MIN_KB）："));
            for (kb, l) in [(64u32, "64 KB (默认/省CPU)"), (1024, "1024 KB (省显存)")] {
                if widgets::pill(ui, options.card_buffers_min_kb == kb, l) {
                    options.card_buffers_min_kb = kb;
                }
            }
        });
        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "合并提交段数 8（DARNER_JOIN_PARTS=8，默认开启）",
            &mut options.join_parts,
        );
        toggle_row(
            ui,
            "异步提交线程（DARNER_ASYNC_SUBMIT，默认开启）",
            &mut options.async_submit,
        );
        toggle_row(
            ui,
            "放置拷贝后直接填充（DARNER_PLACED_FILLS，测试项，默认关）",
            &mut options.placed_fills,
        );
        toggle_row(
            ui,
            "窄化 GPU 同步屏障（DARNER_NARROW_BARRIERS，测试项，默认关，易闪烁）",
            &mut options.narrow_barriers,
        );
        toggle_row(
            ui,
            "常量堆原地驻留（DARNER_PORT_CONSTANTS，测试项，默认关）",
            &mut options.port_constants,
        );
    });
}

fn overrides_and_diagnostics_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "自定义覆盖项与日志级别", "开发者/排错", theme::text_muted());

        // 自定义覆盖项与实时环境变量弹窗入口
        crate::ui_play::advanced(app, ui);
        ui.add_space(tokens::M);

        // 日志级别与跳过进程检查
        ui.label(tokens::caption("引擎日志详细程度（默认即可，排错时可调高）："));
        pills(ui, &mut app.settings.options.log, &LogLevel::ALL, LogLevel::label);
        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "跳过游戏进程存活检查",
            &mut app.settings.skip_process_check,
        );
        explain(ui, "仅在精简版系统缺少 tasklist.exe 时开启，普通系统保持关闭即可。");

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("实验性：DLSS 5 神经渲染（按 Home 调参）")
                .color(theme::warn())
                .size(tokens::BODY),
        )
        .default_open(app.settings.dlss5_enabled)
        .show(ui, |ui| {
            explain(ui, "ReShade 引擎内载 · 全系 N/A/I 显卡兼容。");
            dlss5_experimental_section(app, ui);
        });
    });
}

fn dlss5_experimental_section(app: &mut App, ui: &mut Ui) {
    app.dlss5.poll();
    let root = crate::picker::launcher_dir();
    let rt_ok = root.as_deref().is_some_and(crate::dlss5::runtime_ready);
    let model_mb = root.as_deref().and_then(crate::dlss5::model_size_mb);
    let model_ok = model_mb.is_some();
    let busy = app.dlss5.busy();
    let gpu_plugin = match app.gpu {
        crate::host::GpuVendor::Nvidia => "NVIDIA 插件",
        crate::host::GpuVendor::Amd => "AMD 插件",
        crate::host::GpuVendor::Intel => "Intel Arc 兼容插件",
        _ => "通用兼容插件",
    };

    let (badge, badge_color) = match (rt_ok, model_mb) {
        (false, _) => ("缺少 bin\\dlss5 运行库".to_owned(), theme::bad()),
        (true, Some(mb)) => (format!("已就绪 {mb:.0} MB · {gpu_plugin}"), theme::good()),
        (true, None) => (format!("需下载或导入 nvngx_dlssnr.dll · {gpu_plugin}"), theme::warn()),
    };
    item_heading(ui, "DLSS 5 神经渲染（ReShade 引擎内载）", &badge, badge_color);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
        let mut on = app.settings.dlss5_enabled;
        ui.add_enabled_ui(rt_ok && model_ok, |ui| {
            widgets::toggle(ui, &mut on);
        });
        app.settings.dlss5_enabled = on;
        // 避免与 VODKA 原生 neural_rendering 冲突
        app.settings.options.neural_rendering = false;
        ui.label(
            RichText::new(if on && model_ok {
                "已开启（进游戏按 Home 键呼出 DLSS 5 / ReShade 调参面板）"
            } else {
                "已关闭（纯净启动）"
            })
            .color(if on && model_ok { theme::warn() } else { theme::text_muted() })
            .size(tokens::BODY),
        );

        if let Some(dir) = root.as_deref() {
            if !busy {
                if widgets::pill(ui, false, if model_ok { "重下模型" } else { "下载模型 DLL" }) {
                    app.dlss5.start_download(dir.to_path_buf());
                }
                if widgets::pill(ui, false, "本地导入…") {
                    app.dlss5.start_import(dir.to_path_buf());
                }
                if model_ok {
                    let del_id = egui::Id::new("dlss5_del_confirm");
                    let armed: bool = ui.ctx().data(|d| d.get_temp(del_id)).unwrap_or(false);
                    if armed {
                        if widgets::pill(ui, true, "确认删除模型?") {
                            ui.ctx().data_mut(|d| d.insert_temp(del_id, false));
                            app.settings.dlss5_enabled = false;
                            match crate::dlss5::remove_model(dir) {
                                Ok(msg) => app.dlss5.notice = Some((msg, true)),
                                Err(err) => app.dlss5.notice = Some((err, false)),
                            }
                        }
                        if widgets::pill(ui, false, "取消") {
                            ui.ctx().data_mut(|d| d.insert_temp(del_id, false));
                        }
                    } else if widgets::pill(ui, false, "删除模型") {
                        ui.ctx().data_mut(|d| d.insert_temp(del_id, true));
                    }
                }
            } else if app.dlss5.can_cancel() && widgets::pill(ui, true, "取消下载") {
                app.dlss5.cancel_download();
            }
        }
    });

    explain(
        ui,
        "全系显卡兼容：NVIDIA 自动加载 renodx-dlss5-Chs，AMD / Intel Arc 自动加载 dlssnr_amd。启动前按真实绝对路径生成 bin\\ReShade.ini 并由引擎在 D3D12 初始化前直接内载 ReShade64.dll（不覆盖 bin\\dxgi.dll）；模型永久保存在 data\\dlss5\\nvngx_dlssnr.dll，退出游戏不会删除。进游戏按 Home 键调参；若与帧生成或 Menyoo 同时开启遇闪退，请关闭其中一项。",
    );

    if let Some(prog) = &app.dlss5.progress {
        ui.label(RichText::new(prog).color(theme::accent()).size(tokens::CAPTION));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    if let Some((msg, ok)) = &app.dlss5.notice {
        ui.label(
            RichText::new(msg)
                .color(if *ok { theme::good() } else { theme::bad() })
                .size(tokens::CAPTION),
        );
    }
}

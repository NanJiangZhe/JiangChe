//! The landing page: the picture across a wide hero with a slow zoom and a gentle lean toward the
//! pointer, a dark gradient on its left carrying the name, the status chips and the big PLAY.

use eframe::egui::{self, Color32, Rect, Stroke, Ui, pos2, vec2};

use crate::app::{App, Tab, Verify};
use crate::home::{self, Readiness};
use crate::host::GpuVendor;
use crate::widgets::{self, Status};
use crate::{cover, shade, splash, theme, tokens, ui_states};

/// Height of the hero: Apple Studio 单屏全幅主视觉占比，留足呼吸感且不裁剪底部按钮。
const HERO_MIN: f32 = 410.0;
const HERO_MIN_NARROW: f32 = 430.0;
const HERO_MAX: f32 = 580.0;
const HERO_SHARE: f32 = 0.74;
/// How far the picture leans away from the pointer (in pan units, see `cover`).
const PARALLAX: f32 = 0.35;

pub fn home(app: &mut App, ui: &mut Ui) {
    ui_states::banner(app, ui);
    crash_safe_launch_banner(app, ui);
    session_report_card(app, ui);
    let readiness = home::folder_readiness(app.settings.game_path().is_some(), &app.verify);
    let layers = app.splash.layers(ui.ctx());
    // 主视觉按自己的时钟循环（10 秒一圈），和启动画面不是同一段片子。
    let clip_time = ui.input(|i| i.time);
    let avail_w = ui.available_width();
    let narrow = avail_w < 1120.0;
    let min_h = if narrow { HERO_MIN_NARROW } else { HERO_MIN };
    let height = (ui.available_height() * HERO_SHARE).clamp(min_h, HERO_MAX);
    let (hero, _) =
        ui.allocate_exact_size(vec2(avail_w, height), egui::Sense::hover());
    let inner = hero_inner(hero, narrow);
    paint_hero(ui, hero, &layers, &mut app.hero_clip, clip_time);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(hero.intersect(ui.clip_rect()));
    hero_text(app, &mut child, readiness, narrow);
    // Apple Studio 纯净标准材质一体化仪表台（4 段 1px 细线分隔，零荧光白边框）
    ui.add_space(14.0);
    liquid_glass_dock(app, ui);
    // 仅在真正发现新版、正在下载或更新失败时展开紧凑更新条，平日已在底部状态栏常驻，彻底告别 120px 巨型空卡片。
    if matches!(
        app.update,
        crate::app_update::Update::Available(_, _)
            | crate::app_update::Update::Applying { .. }
            | crate::app_update::Update::Applied(_)
            | crate::app_update::Update::Failed(_)
    ) {
        ui.add_space(tokens::S);
        crate::ui_update::section(app, ui);
    }
}

/// v4 Apple 浅色磨砂液态玻璃一体化仪表台：
/// 一整块通透液态玻璃承载 4 段 1px 细线分隔的硬件画像 / 渲染方案 / 预估帧率 / 自动重调与重算。
fn liquid_glass_dock(app: &mut App, ui: &mut Ui) {
    let hw = app.hw_report.clone();
    let fps = app.fps_estimate.clone();
    let options = app.settings.options.clone();
    let rt_tier = app.settings.rt_tier;
    let busy = app.is_busy();

    let dock_slot = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(22, 16))
        .show(ui, |ui| {
            let wide = ui.available_width() >= 820.0;
            let divider_color = theme::divider();
            let draw_seg = |ui: &mut Ui, label: &str, value: &str, sub: &str| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(
                        egui::RichText::new(label)
                            .size(11.0)
                            .strong()
                            .color(theme::text_faint()),
                    );
                    ui.label(
                        egui::RichText::new(value)
                            .size(16.0)
                            .strong()
                            .color(theme::text()),
                    );
                    ui.label(
                        egui::RichText::new(sub)
                            .size(12.0)
                            .color(theme::text_muted()),
                    );
                });
            };

            let gpu_short = hw
                .gpu_name
                .replace("NVIDIA GeForce ", "")
                .replace("AMD Radeon ", "")
                .replace("Intel(R) ", "");
            let hw_val = if hw.gpu_vram_gb > 0 {
                format!("{gpu_short} · {} GB", hw.gpu_vram_gb)
            } else {
                gpu_short
            };
            let screen = if hw.screen_width > 0 && hw.screen_height > 0 {
                format!(" · 主屏 {}×{}", hw.screen_width, hw.screen_height)
            } else {
                String::new()
            };
            let hw_sub = format!(
                "{} · {}核{}线程{screen}",
                hw.cpu_short, hw.physical_cores, hw.logical_threads
            );

            let plan_val = format!(
                "{} · {}",
                options.upscaler.label(),
                options.framegen.label()
            );
            let plan_sub = format!(
                "{} · {} · {} · F1 同步",
                options.console.label(),
                options.resolution.label(),
                crate::larp_direct::rt_tier_short_label(rt_tier),
            );

            let est_range = if options.console == crate::options::Console::SeriesX {
                fps.series_x_2k_fg2x
            } else {
                fps.series_s_1080p_fg2x
            };
            let fps_val = format!("{} – {} FPS", est_range.0, est_range.1);
            let cap_txt = match options.fps_cap {
                crate::options::FpsCap::Unlimited => "不限帧",
                crate::options::FpsCap::Sixty => "锁 60 FPS",
                crate::options::FpsCap::Thirty => "锁 30 FPS",
            };
            let fps_sub = format!("{cap_txt} · {} · 无隐性锁帧", fps.tier_name);

            let mut do_recompute = false;

            if wide {
                ui.columns(4, |cols| {
                    draw_seg(&mut cols[0], "硬件自动调优", &hw_val, &hw_sub);
                    let sep1_x = cols[1].max_rect().left() - 8.0;
                    let r1 = cols[1].max_rect();
                    cols[1].painter().vline(
                        sep1_x,
                        (r1.top() + 4.0)..=(r1.bottom() - 4.0),
                        Stroke::new(1.0, divider_color),
                    );
                    draw_seg(&mut cols[1], "当前渲染方案", &plan_val, &plan_sub);

                    let sep2_x = cols[2].max_rect().left() - 8.0;
                    let r2 = cols[2].max_rect();
                    cols[2].painter().vline(
                        sep2_x,
                        (r2.top() + 4.0)..=(r2.bottom() - 4.0),
                        Stroke::new(1.0, divider_color),
                    );
                    draw_seg(&mut cols[2], "预估 2× 流畅度", &fps_val, &fps_sub);

                    let sep3_x = cols[3].max_rect().left() - 8.0;
                    let r3 = cols[3].max_rect();
                    cols[3].painter().vline(
                        sep3_x,
                        (r3.top() + 4.0)..=(r3.bottom() - 4.0),
                        Stroke::new(1.0, divider_color),
                    );
                    cols[3].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            egui::RichText::new("硬件变化自动重调")
                                .size(11.0)
                                .strong()
                                .color(theme::text_faint()),
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            widgets::toggle(ui, &mut app.settings.auto_hw_opt);
                            if widgets::secondary_button(ui, !busy, "重算").clicked() {
                                do_recompute = true;
                            }
                        });
                    });
                });
            } else {
                draw_seg(ui, "硬件自动调优", &hw_val, &hw_sub);
                ui.add_space(10.0);
                draw_seg(ui, "当前渲染方案", &plan_val, &plan_sub);
                ui.add_space(10.0);
                draw_seg(ui, "预估 2× 流畅度", &fps_val, &fps_sub);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("硬件变化自动重调")
                            .size(12.5)
                            .color(theme::text_muted()),
                    );
                    widgets::toggle(ui, &mut app.settings.auto_hw_opt);
                    if widgets::secondary_button(ui, !busy, "重算").clicked() {
                        do_recompute = true;
                    }
                });
            }

            if do_recompute && !busy {
                let data_dir = app.effective_data_dir();
                crate::larp_direct::apply_recommendation(
                    &app.hw_rec,
                    &mut app.settings.options,
                    &mut app.settings.full_ray_tracing,
                    &mut app.settings.rt_tier,
                    app.gpu,
                    app.settings.dlss_framegen,
                    data_dir.as_deref(),
                );
                if let Some(d) = data_dir.as_deref() {
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(d);
                }
                app.settings.last_hw_fingerprint = app.hw_report.fingerprint();
                app.notice = Some(format!(
                    "已按 {}核{}线程 + {} 重新应用最优配置。",
                    app.hw_report.physical_cores,
                    app.hw_report.logical_threads,
                    app.hw_report.gpu_name
                ));
            }
        });

    let rect = resp.response.rect;
    let light = theme::is_light();
    let cr = egui::CornerRadius::same(16);
    let mut dock_shapes = Vec::with_capacity(4);
    if light {
        dock_shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 3.0)),
            cr,
            Color32::from_rgba_unmultiplied(20, 24, 34, 15),
        ));
        dock_shapes.push(egui::Shape::rect_filled(
            rect,
            cr,
            Color32::from_rgba_unmultiplied(0xf4, 0xf5, 0xf8, 244),
        ));
        dock_shapes.push(egui::Shape::rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 24, 34, 20)),
            egui::StrokeKind::Inside,
        ));
        dock_shapes.push(egui::Shape::line_segment(
            [
                pos2(rect.left() + 18.0, rect.top() + 1.0),
                pos2(rect.right() - 18.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(190)),
        ));
    } else {
        dock_shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 4.0)),
            cr,
            Color32::from_black_alpha(64),
        ));
        dock_shapes.push(egui::Shape::rect_filled(
            rect,
            cr,
            Color32::from_rgba_unmultiplied(0x15, 0x18, 0x22, 244),
        ));
        dock_shapes.push(egui::Shape::rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, Color32::from_white_alpha(16)),
            egui::StrokeKind::Inside,
        ));
        dock_shapes.push(egui::Shape::line_segment(
            [
                pos2(rect.left() + 18.0, rect.top() + 1.0),
                pos2(rect.right() - 18.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(38)),
        ));
    }
    ui.painter().set(dock_slot, egui::Shape::Vec(dock_shapes));
}

/// Full-bleed cinema Hero interior padding rect.
fn hero_inner(hero: Rect, narrow: bool) -> Rect {
    let pad_x = if narrow { 24.0 } else { 34.0 };
    let pad_y = if narrow { 20.0 } else { 26.0 };
    hero.shrink2(vec2(pad_x, pad_y))
}

/// Full-bleed cinema cover/video with a subtle top tint (for chips) and smooth bottom vignette.
fn paint_hero(
    ui: &Ui,
    hero: Rect,
    layers: &[splash::Layer],
    clip: &mut crate::video::Clip,
    clip_time: f64,
) {
    let radius = tokens::radius(tokens::R_HERO);
    let ink = Color32::from_rgb(0x0b, 0x0c, 0x10);
    // 电影卡片轻柔投影（在浅色磨砂底上呈现 Apple TV+ 级悬浮质感）
    if theme::is_light() {
        ui.painter().rect_filled(
            hero.translate(vec2(0.0, 10.0)).expand(2.0),
            egui::CornerRadius::same(tokens::R_HERO.saturating_add(2)),
            Color32::from_rgba_unmultiplied(17, 17, 20, 28),
        );
    }
    ui.painter().rect_filled(hero, radius, ink);
    if !clip.ready() {
        if layers.is_empty() {
            ui.painter()
                .add(egui::Shape::mesh(theme::gradient_mesh(hero)));
        } else {
            let pointer = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|p| hero.contains(*p));
            let lean = cover::parallax(pointer, hero, PARALLAX);
            for layer in layers {
                let (zoom, drift) = cover::slide_view(layer.index, layer.progress, 0.5);
                let uv =
                    cover::cover_uv(layer.texture.size_vec2(), hero.size(), zoom, drift + lean);
                egui::Image::new(&layer.texture)
                    .uv(uv)
                    .corner_radius(radius)
                    .tint(Color32::WHITE.gamma_multiply(layer.alpha))
                    .paint_at(ui, hero);
            }
        }
    }
    // 全幅边到边铺满主视觉视频，彻底去除旧版左侧 12% 死黑遮罩。
    clip.paint_rounded_view(
        ui,
        hero,
        clip_time,
        tokens::R_HERO,
        Color32::WHITE,
        1.02,
        vec2(0.0, 0.0),
    );
    if ui.ctx().input(|i| i.focused) {
        let hovered = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| hero.contains(p));
        let interval = if hovered || clip.ready() { 16 } else { 50 };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(interval));
    }
    // 电影级底部柔光暗角（上 0..0.22 轻压保证顶部胶囊可读；中 0.22..0.46 完全通透；下 0.46..1.0 平滑沉暗衬托底部标题与白胶囊）
    let vignette = shade::rounded_vertical(hero, f32::from(tokens::R_HERO), |t| {
        let alpha = if t < 0.22 {
            let k = (t / 0.22).clamp(0.0, 1.0);
            let eased = k * k * (3.0 - 2.0 * k);
            92.0 + (8.0 - 92.0) * eased
        } else if t < 0.46 {
            8.0
        } else {
            let k = ((t - 0.46) / 0.54).clamp(0.0, 1.0);
            let eased = k * k * (3.0 - 2.0 * k);
            8.0 + (226.0 - 8.0) * eased
        };
        Color32::from_rgba_unmultiplied(0x09, 0x0a, 0x0f, alpha.round() as u8)
    });
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(vignette));
    painter.rect_stroke(
        hero,
        radius,
        Stroke::new(
            1.0,
            if theme::is_light() {
                Color32::from_white_alpha(68)
            } else {
                Color32::from_white_alpha(28)
            },
        ),
        egui::StrokeKind::Inside,
    );
}

fn hero_text(app: &mut App, ui: &mut Ui, readiness: Readiness, narrow: bool) {
    let inner = ui.max_rect();

    // 1. 顶部区：至多 2 颗极简磨砂状态胶囊（彻底告别 5 颗胶囊横穿画面）
    let top_rect = Rect::from_min_max(
        inner.min,
        pos2(inner.right(), (inner.top() + 40.0).min(inner.bottom())),
    );
    let mut top_ui = ui.new_child(egui::UiBuilder::new().max_rect(top_rect));
    top_ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        status_chips(app, ui, readiness);
    });

    // 2. 底部区：显式预留底部高度并垂直居中，数学上彻底杜绝按钮被裁切！
    let bot_h = if narrow { 132.0 } else { 84.0 };
    let bot_rect = Rect::from_min_max(
        pos2(inner.left(), (inner.bottom() - bot_h).max(top_rect.bottom() + 8.0)),
        inner.max,
    );
    let mut bot_ui = ui.new_child(egui::UiBuilder::new().max_rect(bot_rect));

    let options = app.settings.options.clone();
    let up_label = match options.upscaler {
        crate::options::UpscalerKind::Off => "无超分",
        crate::options::UpscalerKind::Dlss if app.gpu == GpuVendor::Nvidia => "DLSS",
        crate::options::UpscalerKind::Fsr => "AMD FSR",
        crate::options::UpscalerKind::Xess => "Intel XeSS",
        _ => match app.gpu {
            GpuVendor::Nvidia => "DLSS",
            GpuVendor::Intel => "Intel XeSS",
            _ => "AMD FSR",
        },
    };
    let summary = format!(
        "{} · {} · {} · {} · {} · 与游戏内 F1 双向同步",
        options.console.label(),
        options.resolution.label(),
        up_label,
        options.framegen.label(),
        crate::larp_direct::rt_tier_short_label(app.settings.rt_tier),
    );
    let busy = app.is_busy();
    let verifying = matches!(app.verify, Verify::Running);
    let label = home::play_label(readiness, busy, verifying);
    let play_label = format!("▶  {label}");

    if narrow {
        bot_ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                egui::RichText::new("JiangChe")
                    .size(34.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(
                egui::RichText::new(&summary)
                    .size(12.0)
                    .color(Color32::from_rgba_unmultiplied(245, 245, 247, 190)),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                if widgets::hero_play_button(ui, !busy, &play_label, vec2(168.0, 44.0), busy)
                    .clicked()
                {
                    press_play(app, readiness);
                }
                if widgets::hero_glass_button(ui, true, "Settings")
                    .on_hover_text("Configure resolution, upscaler, frame generation, ray tracing, controls, and overlays")
                    .clicked()
                {
                    app.settings_open = false;
                    app.tab = Tab::Play;
                }
            });
        });
    } else {
        bot_ui.horizontal_centered(|ui| {
            // 左下：JiangChe GTA VI 标题 + 单行配置摘要
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    egui::RichText::new("JiangChe")
                        .size(42.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    egui::RichText::new(&summary)
                        .size(13.0)
                        .color(Color32::from_rgba_unmultiplied(245, 245, 247, 196)),
                );
            });

            // Primary action buttons
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::hero_glass_button(ui, true, "Settings")
                    .on_hover_text("Configure resolution, upscaler, frame generation, ray tracing, controls, and overlays")
                    .clicked()
                {
                    app.settings_open = false;
                    app.tab = Tab::Play;
                }
                if widgets::hero_play_button(ui, !busy, &play_label, vec2(176.0, 46.0), busy)
                    .clicked()
                {
                    press_play(app, readiness);
                }
            });
        });
    }
}

fn status_chips(app: &App, ui: &mut Ui, readiness: Readiness) {
    // 合并显卡 + 缓存 + 目录状态为 1 颗高信息密度状态胶囊（悬停展示完整明细），保持画面极致克制
    let (status, short_txt) = match (app.gpu, readiness, app.cache_ready) {
        (GpuVendor::Unknown, _, _) => (Status::Warn, "No GPU Detected"),
        (_, Readiness::Problem, _) => (Status::Bad, "Game Folder Issue"),
        (_, Readiness::NeedsFolder, _) => (Status::Warn, "Select Game Folder"),
        (_, Readiness::NeedsCheck, _) => (Status::Warn, "Verification Pending"),
        (_, Readiness::Ready, false) => (Status::Warn, "Ready · Warmup Needed"),
        (_, Readiness::Ready, true) => (Status::Good, "Ready"),
    };
    let gpu_detail = app
        .adapter_name
        .clone()
        .unwrap_or_else(|| {
            if app.gpu == GpuVendor::Unknown {
                "No GPU detected".to_string()
            } else {
                app.gpu.label().to_string()
            }
        });
    let cache_detail = if app.cache_ready {
        "Shader cache populated"
    } else {
        "Shader cache empty (first launch will warm up)"
    };
    let dir_detail = match readiness {
        Readiness::Ready => "Game folder verified",
        Readiness::NeedsFolder => "Select the directory containing game_scarlett_master.exe",
        Readiness::NeedsCheck => "Game folder will be checked before launch",
        Readiness::Problem => "Missing required files — open Files & Saves",
    };
    let tip = format!("GPU: {gpu_detail}\nCache: {cache_detail}\nFolder: {dir_detail}");
    widgets::hero_chip(ui, status, short_txt, &tip);

    // 若检测到内核反作弊或高显存后台进程，合并为 1 颗安静的提醒胶囊（悬停看具体进程名与建议）
    let mut warns = Vec::new();
    if !app.anticheat.is_empty() && !app.settings.options.read_bounce {
        warns.push(format!(
            "内核反作弊：{}（可能引起 0x80000003 断点闪退，建议退出并重启 Windows）",
            app.anticheat.join("、")
        ));
    }
    if !app.vram_hogs.is_empty() {
        let vram_gb = crate::specs::round_gb(app.vram_bytes);
        warns.push(format!(
            "高显存后台：{}（当前显存约 {} GB，游戏前关闭可减少进城卡顿）",
            app.vram_hogs.join("、"),
            vram_gb
        ));
    }
    if !warns.is_empty() {
        widgets::hero_chip(ui, Status::Warn, "后台环境提醒", &warns.join("\n"));
    }
}

/// What the big button does: launch when everything is ready, else go to the step that is not.
fn press_play(app: &mut App, readiness: Readiness) {
    match readiness {
        Readiness::Ready => app.start(false),
        Readiness::NeedsCheck => {
            app.launch_when_ready = true;
            app.start_verify();
        }
        Readiness::NeedsFolder => app.pick_game_folder(),
        Readiness::Problem => app.tab = Tab::Files,
    }
}

/// 检测到上次游戏异常退出时在首页展示「安全模式启动」与「导出脱敏诊断包」引导条。
fn crash_safe_launch_banner(app: &mut App, ui: &mut Ui) {
    let Some(reason) = app.last_crash_reason.clone() else {
        return;
    };
    let mut do_safe_launch = false;
    let mut do_export = false;
    let mut do_dismiss = false;
    let busy = app.is_busy();
    let exporting = app.diag_export_rx.is_some();
    ui_states::outcome_card(ui, Status::Warn, "检测到上次游戏异常退出", &reason, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::glow_button(ui, !busy, "安全模式启动（排错）", vec2(170.0, 34.0), false)
            .on_hover_text("本次临时关闭第三方 Mod、帧生成、光线重构、社区实验优化与 DLSS 5（不改动已保存设置）")
            .clicked()
        {
            do_safe_launch = true;
        }
        if widgets::secondary_button(
            ui,
            !exporting,
            if exporting {
                "正在打包…"
            } else {
                "导出脱敏诊断包"
            },
        )
        .clicked()
        {
            do_export = true;
        }
        if widgets::secondary_button(ui, true, "忽略").clicked() {
            do_dismiss = true;
        }
    });
    ui.add_space(tokens::S);
    if do_safe_launch {
        app.start_safe_mode();
    } else if do_export {
        app.export_diag_zip();
    } else if do_dismiss {
        app.dismiss_crash_banner();
    }
}

/// 退出游戏后在首页展示精简快捷条，点击直达「性能诊断」完整波形与归因页面。
fn session_report_card(app: &mut App, ui: &mut Ui) {
    let Some(report) = app.last_session_report.clone() else {
        return;
    };
    let mut dismiss = false;
    let mut open_diag = false;
    let mut export_zip = false;
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            let lead = report
                .causes
                .first()
                .map(|c| c.title.as_str())
                .unwrap_or("已生成诊断报告");
            let color = report
                .causes
                .first()
                .map(|c| match c.severity {
                    crate::telemetry::Severity::Error => theme::bad(),
                    crate::telemetry::Severity::Warn => theme::warn(),
                    crate::telemetry::Severity::Ok => Color32::from_rgb(0x88, 0xd4, 0xa8),
                })
                .unwrap_or(theme::text());
            ui.label(
                egui::RichText::new(format!(
                    "● 本次游玩诊断（{}）：{lead}",
                    report.duration_text()
                ))
                .strong()
                .color(color),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("关闭").clicked() {
                    dismiss = true;
                }
                if ui.small_button("查看完整图表与归因 →").clicked() {
                    open_diag = true;
                }
                if ui
                    .add_enabled(
                        app.diag_export_rx.is_none(),
                        egui::Button::new("导出诊断包").small(),
                    )
                    .clicked()
                {
                    export_zip = true;
                }
            });
        });
    });
    ui.add_space(tokens::S);
    if export_zip {
        app.export_diag_zip();
    }
    if open_diag {
        app.diag_view_live = false;
        app.diag_selected = 0;
        app.tab = Tab::Diagnostics;
    }
    if dismiss {
        app.last_session_report = None;
    }
}

//! 「性能诊断」独立页面（参考 Ray-lea/Argus 资源遥测与归因布局）：
//! - 游戏运行中实时刷新 CPU / 内存 / 显存波形曲线与峰值统计；
//! - 游戏退出后自动归档本次报告（保留最近 10 次），合并日志帧率与异常码给出卡顿/闪退归因；
//! - 未启动游戏时展示当前本机实时内存与显存余量，以及历史游玩报告回顾。

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Ui, pos2, vec2};

use crate::app::{App, Tab};
use crate::telemetry::{SessionReport, Severity};
use crate::{theme, tokens, widgets};

const COLOR_OK: Color32 = Color32::from_rgb(0x7c, 0xd9, 0xa8);
const COLOR_CPU: Color32 = Color32::from_rgb(0x6b, 0xb8, 0xff);
const COLOR_GAME: Color32 = Color32::from_rgb(0xa9, 0x8b, 0xff);
const COLOR_VRAM: Color32 = Color32::from_rgb(0xf2, 0xa6, 0x63);
const COLOR_RAM: Color32 = Color32::from_rgb(0x66, 0xd9, 0xcc);
const COLOR_FPS: Color32 = Color32::from_rgb(0x88, 0xe0, 0x8e);

pub fn page(app: &mut App, ui: &mut Ui) {
    // 顶部标题栏 + 操作按钮
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("性能与卡顿诊断")
                    .size(22.0)
                    .strong()
                    .color(theme::text()),
            );
            ui.label(tokens::caption(
                "游戏运行期间后台每 1.5 秒低频采样 CPU / 内存 / 显存（零帧率损耗），退出后结合日志自动归因卡顿与闪退。",
            ));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::secondary_button(ui, true, "去启动设置调优").clicked() {
                app.tab = Tab::Play;
            }
            let exporting = app.diag_export_rx.is_some();
            if widgets::secondary_button(
                ui,
                !exporting,
                if exporting {
                    "正在打包…"
                } else {
                    "导出脱敏诊断包 (ZIP)"
                },
            )
            .on_hover_text("打包启动器日志、最新游戏日志、配置与硬件摘要，自动隐藏本机用户名，可直接发群排查")
            .clicked()
            {
                app.export_diag_zip();
            }
            if widgets::glow_button(ui, true, "一键日志体检", vec2(124.0, 32.0), false)
                .on_hover_text("扫描最新 game-*.log，自动分析底帧、prep_ms、显存紧缩、卡顿归因并给出可一键执行的修复处方")
                .clicked()
            {
                app.run_log_checkup();
            }
        });
    });
    ui.add_space(tokens::M);

    // 首次进入诊断页自动扫描最近的游戏日志（即便刚重启启动器也能立刻看到体检报告）
    if !app.log_diag_auto_scanned {
        app.run_log_checkup();
    }
    render_log_checkup_section(app, ui);
    ui.add_space(tokens::M);

    // 若游戏正在运行，定时刷新实时曲线
    let live_report = app.session_monitor.as_ref().map(|m| m.live_snapshot());
    if live_report.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1200));
    }

    // 决定当前展示哪份报告：优先实时采样，其次选中的历史报告
    let history_len = app.session_history.len();
    if history_len > 0 {
        app.diag_selected = app.diag_selected.min(history_len - 1);
    }

    if live_report.is_some() || history_len > 0 {
        // 会话切换条
        if history_len > 0 {
            ui.horizontal_wrapped(|ui| {
                if live_report.is_some() {
                    if widgets::pill(ui, app.diag_view_live, "● 本次实时监控") {
                        app.diag_view_live = true;
                    }
                }
                for (idx, item) in app.session_history.iter().enumerate() {
                    let active = !app.diag_view_live && app.diag_selected == idx;
                    let label = if idx == 0 {
                        format!("上次游玩（{}）", item.duration_text())
                    } else {
                        format!("第 -{} 次（{}）", idx + 1, item.duration_text())
                    };
                    if widgets::pill(ui, active, &label) {
                        app.diag_view_live = false;
                        app.diag_selected = idx;
                    }
                }
            });
            ui.add_space(tokens::S);
        }

        let active_report: Option<SessionReport> = if app.diag_view_live {
            live_report.or_else(|| app.session_history.get(app.diag_selected).cloned())
        } else {
            app.session_history
                .get(app.diag_selected)
                .cloned()
                .or(live_report)
        };

        if let Some(report) = active_report {
            render_report(app, ui, &report);
            return;
        }
    }

    // 空态：尚未进行过游玩，展示当前系统实时显存/内存水位
    let now = ui.input(|i| i.time);
    if now - app.diag_idle_checked_at >= 1.5 || app.diag_idle.is_none() {
        app.diag_idle_checked_at = now;
        app.diag_idle = Some(crate::telemetry::probe_idle());
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(1500));

    theme::card(ui, |ui| {
        ui.label(
            RichText::new("等待游戏启动以开始采样")
                .size(16.0)
                .strong()
                .color(theme::text()),
        );
        ui.add_space(tokens::XS);
        ui.label(tokens::caption(
            "点击首页「启动游戏」后，本页会自动记录整局游戏的 CPU、物理内存、虚拟内存提交与独显显存占用曲线；退出游戏后会自动合并日志帧率与异常码，告诉你具体哪里卡顿、为什么掉帧。",
        ));
        if let Some(idle) = &app.diag_idle {
            ui.add_space(tokens::M);
            ui.columns(2, |cols| {
                metric_box(
                    &mut cols[0],
                    "当前系统内存",
                    &format!("{:.1} / {:.1} GB", idle.ram_used_gb, idle.ram_total_gb),
                    &format!("物理占用 {}% · 虚拟内存提交 {}%", idle.ram_pct, idle.commit_pct),
                    if idle.ram_pct >= 85 { theme::warn() } else { COLOR_RAM },
                );
                let vram_val = if idle.vram_budget_mb > 0 {
                    format!("{} / {} MB", idle.vram_used_mb, idle.vram_budget_mb)
                } else {
                    "未读取到独显预算".to_string()
                };
                let vram_sub = if idle.vram_budget_mb > 0 {
                    let pct = (idle.vram_used_mb * 100 / idle.vram_budget_mb.max(1)).min(999);
                    format!("当前桌面显存占 DXGI 预算 {pct}%（建议启动前低于 25%）")
                } else {
                    "启动游戏后将通过 DXGI 实时采样".to_string()
                };
                metric_box(&mut cols[1], "当前独显显存", &vram_val, &vram_sub, COLOR_VRAM);
            });
        }
    });
}

fn render_report(app: &mut App, ui: &mut Ui, report: &SessionReport) {
    // 1. 顶部 4 张核心 KPI 卡片
    ui.columns(4, |cols| {
        let fps_main = match report.fps_avg {
            Some(avg) => format!("{avg:.1} fps"),
            None if report.live => "运行中".to_string(),
            None => "未记录".to_string(),
        };
        let fps_sub = match (report.fps_p1, report.fps_min) {
            (Some(p1), Some(min)) => format!("1% Low {p1:.1} · 最低 {min:.1}"),
            _ => format!("游玩时长 {}", report.duration_text()),
        };
        metric_box(&mut cols[0], "帧率 / 时长", &fps_main, &fps_sub, COLOR_FPS);

        let vram_pct = if report.vram_budget_mb > 0 {
            (report.vram_peak_mb * 100 / report.vram_budget_mb.max(1)).min(999)
        } else {
            0
        };
        let vram_color = if vram_pct >= 94 {
            theme::bad()
        } else if vram_pct >= 88 {
            theme::warn()
        } else {
            COLOR_VRAM
        };
        metric_box(
            &mut cols[1],
            "显存峰值 / 预算",
            &format!("{} MB ({vram_pct}%)", report.vram_peak_mb),
            &format!(
                "均 {} MB · 预算 {} MB · 高载 {}s",
                report.vram_avg_mb, report.vram_budget_mb, report.vram_high_secs
            ),
            vram_color,
        );

        let ram_color = if report.ram_peak_pct >= 92 || report.commit_peak_pct >= 90 {
            theme::bad()
        } else if report.ram_peak_pct >= 85 {
            theme::warn()
        } else {
            COLOR_RAM
        };
        metric_box(
            &mut cols[2],
            "内存 / 虚拟内存峰值",
            &format!("{:.1} / {:.1} GB", report.ram_peak_gb, report.ram_total_gb),
            &format!(
                "物理 {}% · 提交 {}% · 游戏 {} MB",
                report.ram_peak_pct, report.commit_peak_pct, report.game_ram_peak_mb
            ),
            ram_color,
        );

        let cpu_color = if report.cpu_avg_pct >= 88.0 {
            theme::warn()
        } else {
            COLOR_CPU
        };
        metric_box(
            &mut cols[3],
            "CPU 平均 / 峰值",
            &format!("{:.0}% / {:.0}%", report.cpu_avg_pct, report.cpu_peak_pct),
            &format!(
                "游戏进程峰 {:.0}% · 满载 {}s",
                report.game_cpu_peak_pct, report.cpu_high_secs
            ),
            cpu_color,
        );
    });

    ui.add_space(tokens::M);

    // 2. 卡顿与异常归因结论卡片
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            let title = if report.live {
                format!("实时诊断结论（已运行 {}）", report.duration_text())
            } else {
                format!("卡顿与异常归因（时长 {}）", report.duration_text())
            };
            ui.label(RichText::new(title).size(15.5).strong().color(theme::text()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("复制诊断报告").clicked() {
                    ui.ctx().copy_text(report.copy_text());
                    app.notice = Some("已复制性能与卡顿诊断报告到剪贴板。".to_string());
                }
            });
        });
        ui.add_space(tokens::S);
        for c in &report.causes {
            let (badge, color) = match c.severity {
                Severity::Error => ("● 严重", theme::bad()),
                Severity::Warn => ("● 注意", theme::warn()),
                Severity::Ok => ("● 正常", COLOR_OK),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(badge).strong().color(color));
                ui.label(RichText::new(&c.title).strong().color(theme::text()));
            });
            ui.indent(c.title.as_str(), |ui| {
                ui.label(tokens::caption(&c.detail));
            });
            ui.add_space(tokens::XS);
        }
        if report.shader_compiles > 0 {
            ui.label(tokens::caption(format!(
                "日志统计：本次运行期着色器现编 {} 次。",
                report.shader_compiles
            )));
        }
    });

    ui.add_space(tokens::M);

    // 3. Argus 风格资源占用波形图（2x2 网格）
    if report.samples.len() >= 2 {
        ui.columns(2, |cols| {
            // 显存曲线（含 DXGI 预算红线）
            let vram_vals: Vec<f32> = report.samples.iter().map(|s| s.vram_mb as f32).collect();
            let vram_max = (report.vram_budget_mb as f32 * 1.1)
                .max(report.vram_peak_mb as f32 * 1.15)
                .max(1024.0);
            let budget_line = (report.vram_budget_mb > 0).then_some(report.vram_budget_mb as f32);
            chart_card(
                &mut cols[0],
                "独显显存占用趋势 (VRAM)",
                &format!("峰 {} MB / 预算 {} MB", report.vram_peak_mb, report.vram_budget_mb),
                &vram_vals,
                None,
                0.0,
                vram_max,
                budget_line,
                COLOR_VRAM,
                COLOR_VRAM,
            );

            // CPU 曲线（整机 + 游戏进程双线）
            let cpu_vals: Vec<f32> = report.samples.iter().map(|s| s.cpu_pct).collect();
            let game_cpu_vals: Vec<f32> = report.samples.iter().map(|s| s.game_cpu_pct).collect();
            chart_card(
                &mut cols[1],
                "CPU 占用趋势（蓝=整机 · 紫=游戏）",
                &format!("均 {:.0}% / 峰 {:.0}%", report.cpu_avg_pct, report.cpu_peak_pct),
                &cpu_vals,
                Some(&game_cpu_vals),
                0.0,
                100.0,
                Some(90.0),
                COLOR_CPU,
                COLOR_GAME,
            );
        });

        ui.add_space(tokens::S);

        ui.columns(2, |cols| {
            // 内存 & 提交曲线
            let ram_vals: Vec<f32> = report.samples.iter().map(|s| s.ram_pct).collect();
            let commit_vals: Vec<f32> = report.samples.iter().map(|s| s.commit_pct).collect();
            chart_card(
                &mut cols[0],
                "内存与虚拟内存提交趋势（青=物理 · 黄=提交）",
                &format!("物理峰 {}% / 提交峰 {}%", report.ram_peak_pct, report.commit_peak_pct),
                &ram_vals,
                Some(&commit_vals),
                0.0,
                100.0,
                Some(90.0),
                COLOR_RAM,
                theme::warn(),
            );

            // 帧率曲线（若日志含采样）
            if report.fps_series.len() >= 2 {
                let fmax = report
                    .fps_series
                    .iter()
                    .copied()
                    .fold(60.0_f32, f32::max)
                    * 1.15;
                chart_card(
                    &mut cols[1],
                    "帧率采样趋势 (FPS)",
                    &format!(
                        "均 {:.1} / 1% Low {:.1}",
                        report.fps_avg.unwrap_or(0.0),
                        report.fps_p1.unwrap_or(0.0)
                    ),
                    &report.fps_series,
                    None,
                    0.0,
                    fmax,
                    Some(60.0),
                    COLOR_FPS,
                    COLOR_FPS,
                );
            } else {
                theme::card(&mut cols[1], |ui| {
                    ui.label(RichText::new("帧率采样趋势 (FPS)").strong().color(theme::text()));
                    ui.add_space(tokens::S);
                    ui.label(tokens::caption(if report.live {
                        "游戏退出后会自动从本次游戏日志中提取帧率与 1% Low 曲线。"
                    } else {
                        "本次游戏日志未输出周期帧率行（不影响 CPU / 内存 / 显存卡顿归因）；如需帧率曲线可在游戏内按 F3 开启统计。"
                    }));
                });
            }
        });
    }
}

fn metric_box(ui: &mut Ui, label: &str, value: &str, sub: &str, accent: Color32) {
    theme::card(ui, |ui| {
        ui.label(tokens::caption(label));
        ui.add_space(2.0);
        ui.label(RichText::new(value).size(19.0).strong().color(accent));
        ui.add_space(2.0);
        ui.label(tokens::caption(sub));
    });
}

#[allow(clippy::too_many_arguments)]
fn chart_card(
    ui: &mut Ui,
    title: &str,
    right_label: &str,
    primary: &[f32],
    secondary: Option<&[f32]>,
    min_y: f32,
    max_y: f32,
    threshold: Option<f32>,
    primary_color: Color32,
    secondary_color: Color32,
) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong().color(theme::text()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(tokens::caption(right_label));
            });
        });
        ui.add_space(tokens::XS);

        let desired = vec2(ui.available_width().max(180.0), 110.0);
        let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
        let painter = ui.painter_at(rect);

        // 背景与网格线
        painter.rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(12, 13, 16, 210));
        let grid_stroke = Stroke::new(1.0, theme::divider());
        for frac in [0.25_f32, 0.5, 0.75] {
            let y = rect.bottom() - rect.height() * frac;
            painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], grid_stroke);
        }

        let span = (max_y - min_y).max(1e-3);
        let map_y = |v: f32| -> f32 {
            let t = ((v - min_y) / span).clamp(0.0, 1.0);
            rect.bottom() - 4.0 - t * (rect.height() - 8.0)
        };

        // 警戒阈值虚线/红线（例如 DXGI 预算或 90% 警戒线）
        if let Some(th) = threshold {
            let y = map_y(th);
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(238, 120, 120, 150)),
            );
        }

        let to_points = |vals: &[f32]| -> Vec<Pos2> {
            let n = vals.len();
            if n < 2 {
                return Vec::new();
            }
            let step = rect.width() / (n - 1) as f32;
            vals.iter()
                .enumerate()
                .map(|(i, &v)| pos2(rect.left() + i as f32 * step, map_y(v)))
                .collect()
        };

        // 副曲线（例如游戏进程 CPU 或虚拟内存提交）
        if let Some(sec) = secondary {
            let pts = to_points(sec);
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(1.5, secondary_color)));
            }
        }

        // 主曲线 + 半透明渐变填充区域
        let pts = to_points(primary);
        if pts.len() >= 2 {
            let fill = Color32::from_rgba_unmultiplied(
                primary_color.r(),
                primary_color.g(),
                primary_color.b(),
                36,
            );
            for w in pts.windows(2) {
                let quad = vec![
                    w[0],
                    w[1],
                    pos2(w[1].x, rect.bottom()),
                    pos2(w[0].x, rect.bottom()),
                ];
                painter.add(egui::Shape::convex_polygon(quad, fill, Stroke::NONE));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(2.0, primary_color)));
        }

        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, theme::divider()),
            egui::StrokeKind::Inside,
        );
    });
}

/// 引擎级「一键日志深度体检 + 自动修复处方 + 两局对比」面板。
fn render_log_checkup_section(app: &mut App, ui: &mut Ui) {
    if let Some(err) = app.log_diag_error.clone() {
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("引擎日志深度体检")
                        .size(16.0)
                        .strong()
                        .color(theme::text()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::secondary_button(ui, true, "重新扫描").clicked() {
                        app.run_log_checkup();
                    }
                });
            });
            ui.add_space(tokens::XS);
            ui.label(tokens::caption(err.clone()).color(theme::text_muted()));
        });
        return;
    }

    let Some(bundle) = app.log_diag.clone() else {
        return;
    };
    let s = &bundle.latest;

    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("引擎日志深度体检报告")
                        .size(16.0)
                        .strong()
                        .color(theme::text()),
                );
                let rain_tag = if s.rain_fix_active { "雨天修复已激活" } else { "雨天修复未开启" };
                let hud_tag = if s.hudless_active { " · Pre-HUD 抗拖影已激活" } else { "" };
                ui.label(tokens::caption(format!(
                    "日志：{} · 游玩约 {}（{} 组样本）· 帧生成：{}{} · {}",
                    s.file_name,
                    s.duration_text(),
                    s.gameplay_samples,
                    s.fg_backend,
                    hud_tag,
                    rain_tag,
                )));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "重新体检").clicked() {
                    app.run_log_checkup();
                }
            });
        });

        ui.add_space(tokens::M);

        // 4 宫格核心引擎实测指标
        ui.columns(4, |cols| {
            let fps_color = if s.fps_med >= 35.0 {
                COLOR_FPS
            } else if s.fps_med >= 24.0 {
                COLOR_CPU
            } else {
                theme::warn()
            };
            metric_box(
                &mut cols[0],
                "原生底帧（中位）",
                &format!("{:.1} FPS", s.fps_med),
                &format!("10% 低 {:.1} · 最低 {:.1} · 最高 {:.1}", s.fps_p10, s.fps_min, s.fps_max),
                fps_color,
            );
            metric_box(
                &mut cols[1],
                "CPU 翻译准备 (prep)",
                &format!("{:.2} ms", s.prep_med_ms),
                &format!(
                    "每千绘制 {:.2} ms · 场景 {}/峰 {} draws",
                    s.prep_per_1k_draws_med, s.draws_med, s.draws_max
                ),
                COLOR_GAME,
            );
            let vram_color = if s.device_removed || s.vram_no_room > 0 {
                theme::warn()
            } else {
                COLOR_VRAM
            };
            metric_box(
                &mut cols[2],
                "显存峰值与紧缩",
                &format!("{} / {} MB", s.vram_peak_mb, s.vram_budget_mb),
                &format!("紧缩 {} 次 · no_room={} · 掉卡={}", s.vram_compacted, s.vram_no_room, if s.device_removed { "是" } else { "0" }),
                vram_color,
            );
            let hitch_color = if s.hitch_total >= 200 {
                theme::warn()
            } else {
                COLOR_RAM
            };
            metric_box(
                &mut cols[3],
                "卡顿归因 (>65ms)",
                &format!("{} 次", s.hitch_total),
                &format!(
                    "CPU 交帧 {}% · prep {}% · GPU {}% · 内存低 {} MB",
                    s.hitch_cpu_wait_pct, s.hitch_prep_pct, s.hitch_gpu_wait_pct, s.pc_ram_free_min_mb
                ),
                hitch_color,
            );
        });

        // 智能处方 + 一键自动修复
        ui.add_space(tokens::M);
        ui.label(
            RichText::new("诊断结论与一键修复")
                .size(14.0)
                .strong()
                .color(theme::text()),
        );
        ui.add_space(tokens::XS);

        let mut clicked_fix = None;
        for rx in &bundle.prescriptions {
            let accent = match rx.severity {
                Severity::Ok => COLOR_OK,
                Severity::Warn => theme::warn(),
                Severity::Error => Color32::from_rgb(0xe8, 0x5c, 0x5c),
            };
            let badge = match rx.severity {
                Severity::Ok => "健康",
                Severity::Warn => "建议",
                Severity::Error => "异常",
            };
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0, theme::divider()))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("[{badge}]")).strong().color(accent));
                                ui.label(RichText::new(&rx.title).strong().color(theme::text()));
                            });
                            ui.label(tokens::caption(&rx.detail));
                        });
                        if let Some(fix) = rx.fix {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::secondary_button(ui, true, fix.button_label()).clicked() {
                                    clicked_fix = Some(fix);
                                }
                            });
                        }
                    });
                });
            ui.add_space(tokens::XS);
        }
        if let Some(fix) = clicked_fix {
            app.apply_diag_quick_fix(fix);
        }

        // 最近两局历史日志并排对比
        if let Some(prev) = &bundle.previous {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(format!(
                    "最近两局实测对比（上一局 {} → 本局 {}）",
                    prev.file_name, s.file_name
                ))
                .size(14.0)
                .strong()
                .color(theme::text()),
            );
            ui.add_space(tokens::XS);
            egui::Grid::new("diag_log_compare_grid")
                .striped(true)
                .num_columns(4)
                .spacing([20.0, 6.0])
                .show(ui, |ui| {
                    for head in ["对比项", "上一局", "本局", "变化"] {
                        ui.label(RichText::new(head).strong().color(theme::text_muted()));
                    }
                    ui.end_row();

                    let fps_delta = s.fps_med - prev.fps_med;
                    ui.label(tokens::body("原生底帧中位"));
                    ui.label(tokens::body(format!("{:.1} FPS", prev.fps_med)));
                    ui.label(tokens::body(format!("{:.1} FPS", s.fps_med)));
                    ui.label(
                        RichText::new(format!("{fps_delta:+.1} FPS"))
                            .color(if fps_delta >= 0.0 { COLOR_OK } else { theme::warn() }),
                    );
                    ui.end_row();

                    let ppk_pct = if prev.prep_per_1k_draws_med > 0.01 {
                        (s.prep_per_1k_draws_med - prev.prep_per_1k_draws_med)
                            / prev.prep_per_1k_draws_med
                            * 100.0
                    } else {
                        0.0
                    };
                    ui.label(tokens::body("CPU 效率 (ms/千绘制)"));
                    ui.label(tokens::body(format!("{:.3} ms", prev.prep_per_1k_draws_med)));
                    ui.label(tokens::body(format!("{:.3} ms", s.prep_per_1k_draws_med)));
                    ui.label(
                        RichText::new(format!("{ppk_pct:+.1}%"))
                            .color(if ppk_pct <= 0.0 { COLOR_OK } else { theme::warn() }),
                    );
                    ui.end_row();

                    ui.label(tokens::body("场景负载 (draws 中位)"));
                    ui.label(tokens::body(format!("{}", prev.draws_med)));
                    ui.label(tokens::body(format!("{}", s.draws_med)));
                    ui.label(tokens::caption(format!(
                        "{:+}",
                        s.draws_med as i64 - prev.draws_med as i64
                    )));
                    ui.end_row();

                    let comp_delta = s.vram_compacted as i64 - prev.vram_compacted as i64;
                    ui.label(tokens::body("显存紧缩次数"));
                    ui.label(tokens::body(format!("{}", prev.vram_compacted)));
                    ui.label(tokens::body(format!("{}", s.vram_compacted)));
                    ui.label(
                        RichText::new(format!("{comp_delta:+}"))
                            .color(if comp_delta <= 0 { COLOR_OK } else { theme::warn() }),
                    );
                    ui.end_row();
                });
        }
    });
}

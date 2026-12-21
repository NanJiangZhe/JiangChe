//! Performance diagnostics page (Argus-inspired resource telemetry & attribution layout):
//! - Live CPU / RAM / VRAM trend charts and peak stats while the game is running;
//! - Archives the last 10 sessions after exit, merging FPS logs and exit codes for root-cause analysis;
//! - Shows live idle memory/VRAM headroom and past session reports when the game is not running.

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
    // Top header bar + action buttons
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Performance & Stutter Diagnostics")
                    .size(22.0)
                    .strong()
                    .color(theme::text()),
            );
            ui.label(tokens::caption(
                "Low-overhead sampling of CPU / RAM / VRAM every 1.5s during gameplay; automatically attributes stutter and crashes on exit.",
            ));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::secondary_button(ui, true, "Tune Launch Settings").clicked() {
                app.tab = Tab::Play;
            }
            let exporting = app.diag_export_rx.is_some();
            if widgets::secondary_button(
                ui,
                !exporting,
                if exporting {
                    "Packaging..."
                } else {
                    "Export Diagnostics (ZIP)"
                },
            )
            .on_hover_text("Bundles launcher logs, latest game log, config, and hardware summary with username redacted")
            .clicked()
            {
                app.export_diag_zip();
            }
            if widgets::glow_button(ui, true, "Log Checkup", vec2(124.0, 32.0), false)
                .on_hover_text("Scans the latest game-*.log for base FPS, prep_ms, VRAM pressure, and stutter causes with one-click fixes")
                .clicked()
            {
                app.run_log_checkup();
            }
        });
    });
    ui.add_space(tokens::M);

    // Auto-scan the latest game log on first visit
    if !app.log_diag_auto_scanned {
        app.run_log_checkup();
    }
    render_log_checkup_section(app, ui);
    ui.add_space(tokens::M);

    // Periodically repaint live charts while the game is running
    let live_report = app.session_monitor.as_ref().map(|m| m.live_snapshot());
    if live_report.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1200));
    }

    // Choose which report to display: prefer live session, else selected history entry
    let history_len = app.session_history.len();
    if history_len > 0 {
        app.diag_selected = app.diag_selected.min(history_len - 1);
    }

    if live_report.is_some() || history_len > 0 {
        // Session switcher bar
        if history_len > 0 {
            ui.horizontal_wrapped(|ui| {
                if live_report.is_some() {
                    if widgets::pill(ui, app.diag_view_live, "● Live Session") {
                        app.diag_view_live = true;
                    }
                }
                for (idx, item) in app.session_history.iter().enumerate() {
                    let active = !app.diag_view_live && app.diag_selected == idx;
                    let label = if idx == 0 {
                        format!("Last Session ({})", item.duration_text())
                    } else {
                        format!("Session -{} ({})", idx + 1, item.duration_text())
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

    // Empty state: show current live system RAM / VRAM headroom
    let now = ui.input(|i| i.time);
    if now - app.diag_idle_checked_at >= 1.5 || app.diag_idle.is_none() {
        app.diag_idle_checked_at = now;
        app.diag_idle = Some(crate::telemetry::probe_idle());
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(1500));

    theme::card(ui, |ui| {
        ui.label(
            RichText::new("Waiting for Game Launch")
                .size(16.0)
                .strong()
                .color(theme::text()),
        );
        ui.add_space(tokens::XS);
        ui.label(tokens::caption(
            "Start the game to record CPU, RAM, commit charge, and dedicated VRAM curves. When you exit, logs and exit codes are merged into a stutter/crash report.",
        ));
        if let Some(idle) = &app.diag_idle {
            ui.add_space(tokens::M);
            ui.columns(2, |cols| {
                metric_box(
                    &mut cols[0],
                    "System RAM",
                    &format!("{:.1} / {:.1} GB", idle.ram_used_gb, idle.ram_total_gb),
                    &format!("Physical {}% · Commit {}%", idle.ram_pct, idle.commit_pct),
                    if idle.ram_pct >= 85 { theme::warn() } else { COLOR_RAM },
                );
                let vram_val = if idle.vram_budget_mb > 0 {
                    format!("{} / {} MB", idle.vram_used_mb, idle.vram_budget_mb)
                } else {
                    "GPU budget unavailable".to_string()
                };
                let vram_sub = if idle.vram_budget_mb > 0 {
                    let pct = (idle.vram_used_mb * 100 / idle.vram_budget_mb.max(1)).min(999);
                    format!("Desktop VRAM uses {pct}% of DXGI budget (recommended <25% before launch)")
                } else {
                    "Sampled live via DXGI once the game starts".to_string()
                };
                metric_box(&mut cols[1], "Dedicated VRAM", &vram_val, &vram_sub, COLOR_VRAM);
            });
        }
    });
}

fn render_report(app: &mut App, ui: &mut Ui, report: &SessionReport) {
    // 1. Top 4 core KPI cards
    ui.columns(4, |cols| {
        let fps_main = match report.fps_avg {
            Some(avg) => format!("{avg:.1} fps"),
            None if report.live => "Running".to_string(),
            None => "Not recorded".to_string(),
        };
        let fps_sub = match (report.fps_p1, report.fps_min) {
            (Some(p1), Some(min)) => format!("1% Low {p1:.1} · Min {min:.1}"),
            _ => format!("Duration {}", report.duration_text()),
        };
        metric_box(&mut cols[0], "FPS / Duration", &fps_main, &fps_sub, COLOR_FPS);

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
            "VRAM Peak / Budget",
            &format!("{} MB ({vram_pct}%)", report.vram_peak_mb),
            &format!(
                "Avg {} MB · Budget {} MB · High {}s",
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
            "RAM / Commit Peak",
            &format!("{:.1} / {:.1} GB", report.ram_peak_gb, report.ram_total_gb),
            &format!(
                "RAM {}% · Commit {}% · Game {} MB",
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
            "CPU Avg / Peak",
            &format!("{:.0}% / {:.0}%", report.cpu_avg_pct, report.cpu_peak_pct),
            &format!(
                "Game Peak {:.0}% · High {}s",
                report.game_cpu_peak_pct, report.cpu_high_secs
            ),
            cpu_color,
        );
    });

    ui.add_space(tokens::M);

    // 2. Stutter & issue attribution summary card
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            let title = if report.live {
                format!("Live Diagnosis (Running {})", report.duration_text())
            } else {
                format!("Stutter & Issue Attribution ({})", report.duration_text())
            };
            ui.label(RichText::new(title).size(15.5).strong().color(theme::text()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Copy Report").clicked() {
                    ui.ctx().copy_text(report.copy_text());
                    app.notice = Some("Copied diagnostics report to clipboard.".to_string());
                }
            });
        });
        ui.add_space(tokens::S);
        for c in &report.causes {
            let (badge, color) = match c.severity {
                Severity::Error => ("● Critical", theme::bad()),
                Severity::Warn => ("● Warning", theme::warn()),
                Severity::Ok => ("● OK", COLOR_OK),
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
                "Log summary: {} runtime shader compilation(s) during this session.",
                report.shader_compiles
            )));
        }
    });

    ui.add_space(tokens::M);

    // 3. Argus-style resource charts (2x2 grid)
    if report.samples.len() >= 2 {
        ui.columns(2, |cols| {
            // VRAM chart with DXGI budget line
            let vram_vals: Vec<f32> = report.samples.iter().map(|s| s.vram_mb as f32).collect();
            let vram_max = (report.vram_budget_mb as f32 * 1.1)
                .max(report.vram_peak_mb as f32 * 1.15)
                .max(1024.0);
            let budget_line = (report.vram_budget_mb > 0).then_some(report.vram_budget_mb as f32);
            chart_card(
                &mut cols[0],
                "Dedicated VRAM Trend",
                &format!("Peak {} MB / Budget {} MB", report.vram_peak_mb, report.vram_budget_mb),
                &vram_vals,
                None,
                0.0,
                vram_max,
                budget_line,
                COLOR_VRAM,
                COLOR_VRAM,
            );

            // CPU chart (System + Game process)
            let cpu_vals: Vec<f32> = report.samples.iter().map(|s| s.cpu_pct).collect();
            let game_cpu_vals: Vec<f32> = report.samples.iter().map(|s| s.game_cpu_pct).collect();
            chart_card(
                &mut cols[1],
                "CPU Trend (Blue = System · Purple = Game)",
                &format!("Avg {:.0}% / Peak {:.0}%", report.cpu_avg_pct, report.cpu_peak_pct),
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
            // RAM & Commit chart
            let ram_vals: Vec<f32> = report.samples.iter().map(|s| s.ram_pct).collect();
            let commit_vals: Vec<f32> = report.samples.iter().map(|s| s.commit_pct).collect();
            chart_card(
                &mut cols[0],
                "RAM & Commit Trend (Cyan = RAM · Yellow = Commit)",
                &format!("RAM Peak {}% / Commit Peak {}%", report.ram_peak_pct, report.commit_peak_pct),
                &ram_vals,
                Some(&commit_vals),
                0.0,
                100.0,
                Some(90.0),
                COLOR_RAM,
                theme::warn(),
            );

            // FPS chart (if present in logs)
            if report.fps_series.len() >= 2 {
                let fmax = report
                    .fps_series
                    .iter()
                    .copied()
                    .fold(60.0_f32, f32::max)
                    * 1.15;
                chart_card(
                    &mut cols[1],
                    "FPS Trend",
                    &format!(
                        "Avg {:.1} / 1% Low {:.1}",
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
                    ui.label(RichText::new("FPS Trend").strong().color(theme::text()));
                    ui.add_space(tokens::S);
                    ui.label(tokens::caption(if report.live {
                        "FPS and 1% Low curves are extracted from the game log after exit."
                    } else {
                        "This session's log had no periodic FPS lines (CPU/RAM/VRAM attribution is unaffected). Press F3 in-game to enable stats."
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

        // Background and grid lines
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

        // Warning threshold line (e.g. DXGI budget or 90% warning)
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

        // Secondary curve (e.g. game CPU or commit charge)
        if let Some(sec) = secondary {
            let pts = to_points(sec);
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(1.5, secondary_color)));
            }
        }

        // Primary curve + translucent area fill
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

/// Engine log deep checkup, one-click fixes, and two-session comparison panel.
fn render_log_checkup_section(app: &mut App, ui: &mut Ui) {
    if let Some(err) = app.log_diag_error.clone() {
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Engine Log Deep Checkup")
                        .size(16.0)
                        .strong()
                        .color(theme::text()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::secondary_button(ui, true, "Rescan").clicked() {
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
                    RichText::new("Engine Log Checkup Report")
                        .size(16.0)
                        .strong()
                        .color(theme::text()),
                );
                let rain_tag = if s.rain_fix_active { "Rain fix active" } else { "Rain fix off" };
                let hud_tag = if s.hudless_active { " · Pre-HUD anti-ghost active" } else { "" };
                ui.label(tokens::caption(format!(
                    "Log: {} · ~{} ({} samples) · FG: {}{} · {}",
                    s.file_name,
                    s.duration_text(),
                    s.gameplay_samples,
                    s.fg_backend,
                    hud_tag,
                    rain_tag,
                )));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "Re-run Checkup").clicked() {
                    app.run_log_checkup();
                }
            });
        });

        ui.add_space(tokens::M);

        // 4 core measured engine metrics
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
                "Native Base FPS (Median)",
                &format!("{:.1} FPS", s.fps_med),
                &format!("P10 {:.1} · Min {:.1} · Max {:.1}", s.fps_p10, s.fps_min, s.fps_max),
                fps_color,
            );
            metric_box(
                &mut cols[1],
                "CPU Translation (prep)",
                &format!("{:.2} ms", s.prep_med_ms),
                &format!(
                    "{:.2} ms / 1k draws · {}/peak {} draws",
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
                "VRAM Peak & Compaction",
                &format!("{} / {} MB", s.vram_peak_mb, s.vram_budget_mb),
                &format!("Compact {}x · no_room={} · TDR={}", s.vram_compacted, s.vram_no_room, if s.device_removed { "yes" } else { "0" }),
                vram_color,
            );
            let hitch_color = if s.hitch_total >= 200 {
                theme::warn()
            } else {
                COLOR_RAM
            };
            metric_box(
                &mut cols[3],
                "Hitches (>65ms)",
                &format!("{}", s.hitch_total),
                &format!(
                    "CPU wait {}% · prep {}% · GPU {}% · min free RAM {} MB",
                    s.hitch_cpu_wait_pct, s.hitch_prep_pct, s.hitch_gpu_wait_pct, s.pc_ram_free_min_mb
                ),
                hitch_color,
            );
        });

        // Recommendations & one-click fixes
        ui.add_space(tokens::M);
        ui.label(
            RichText::new("Findings & One-Click Fixes")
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
                Severity::Ok => "OK",
                Severity::Warn => "Tip",
                Severity::Error => "Issue",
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

        // Side-by-side comparison of the last two sessions
        if let Some(prev) = &bundle.previous {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(format!(
                    "Last Two Sessions ({} -> {})",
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
                    for head in ["Metric", "Previous", "Latest", "Delta"] {
                        ui.label(RichText::new(head).strong().color(theme::text_muted()));
                    }
                    ui.end_row();

                    let fps_delta = s.fps_med - prev.fps_med;
                    ui.label(tokens::body("Native Base FPS (Median)"));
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
                    ui.label(tokens::body("CPU Efficiency (ms / 1k draws)"));
                    ui.label(tokens::body(format!("{:.3} ms", prev.prep_per_1k_draws_med)));
                    ui.label(tokens::body(format!("{:.3} ms", s.prep_per_1k_draws_med)));
                    ui.label(
                        RichText::new(format!("{ppk_pct:+.1}%"))
                            .color(if ppk_pct <= 0.0 { COLOR_OK } else { theme::warn() }),
                    );
                    ui.end_row();

                    ui.label(tokens::body("Scene Load (Median draws)"));
                    ui.label(tokens::body(format!("{}", prev.draws_med)));
                    ui.label(tokens::body(format!("{}", s.draws_med)));
                    ui.label(tokens::caption(format!(
                        "{:+}",
                        s.draws_med as i64 - prev.draws_med as i64
                    )));
                    ui.end_row();

                    let comp_delta = s.vram_compacted as i64 - prev.vram_compacted as i64;
                    ui.label(tokens::body("VRAM Compactions"));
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

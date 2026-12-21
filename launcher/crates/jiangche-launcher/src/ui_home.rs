//! The landing page: the picture across a wide hero with a slow zoom and a gentle lean toward the
//! pointer, a dark gradient on its left carrying the name, the status chips and the big PLAY.

use eframe::egui::{self, Color32, Rect, Stroke, Ui, pos2, vec2};

use crate::app::{App, Tab, Verify};
use crate::home::{self, Readiness};
use crate::host::GpuVendor;
use crate::widgets::{self, Status};
use crate::{cover, shade, splash, theme, tokens, ui_states};

/// Height of the hero: Apple Studio full-bleed proportion leaving breathing room without clipping bottom buttons.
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
    // Hero clip loops on its own clock (10 s cycle), separate from the startup splash.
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
    // Apple Studio unified 4-segment dock separated by 1 px hairlines.
    ui.add_space(14.0);
    liquid_glass_dock(app, ui);
    // Show compact update bar only when an update is found, downloading, or failed.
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

/// v4 Apple light frosted liquid-glass unified dock:
/// 4 hairline-separated segments for hardware profile / render plan / est. FPS / auto-tune & recompute.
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
                format!(" - Display {}x{}", hw.screen_width, hw.screen_height)
            } else {
                String::new()
            };
            let hw_sub = format!(
                "{} - {}C/{}T{screen}",
                hw.cpu_short, hw.physical_cores, hw.logical_threads
            );

            let plan_val = format!(
                "{} · {}",
                options.upscaler.label(),
                options.framegen.label()
            );
            let plan_sub = format!(
                "{} - {} - {} - F1 sync",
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
                crate::options::FpsCap::Unlimited => "Uncapped",
                crate::options::FpsCap::Sixty => "Cap 60 FPS",
                crate::options::FpsCap::Thirty => "Cap 30 FPS",
            };
            let fps_sub = format!("{cap_txt} - {} - no hidden cap", fps.tier_name);

            let mut do_recompute = false;

            if wide {
                ui.columns(4, |cols| {
                    draw_seg(&mut cols[0], "Auto Hardware Tuning", &hw_val, &hw_sub);
                    let sep1_x = cols[1].max_rect().left() - 8.0;
                    let r1 = cols[1].max_rect();
                    cols[1].painter().vline(
                        sep1_x,
                        (r1.top() + 4.0)..=(r1.bottom() - 4.0),
                        Stroke::new(1.0, divider_color),
                    );
                    draw_seg(&mut cols[1], "Active Render Plan", &plan_val, &plan_sub);

                    let sep2_x = cols[2].max_rect().left() - 8.0;
                    let r2 = cols[2].max_rect();
                    cols[2].painter().vline(
                        sep2_x,
                        (r2.top() + 4.0)..=(r2.bottom() - 4.0),
                        Stroke::new(1.0, divider_color),
                    );
                    draw_seg(&mut cols[2], "Est. 2x Smoothness", &fps_val, &fps_sub);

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
                            egui::RichText::new("Re-tune on HW change")
                                .size(11.0)
                                .strong()
                                .color(theme::text_faint()),
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            widgets::toggle(ui, &mut app.settings.auto_hw_opt);
                            if widgets::secondary_button(ui, !busy, "Recompute").clicked() {
                                do_recompute = true;
                            }
                        });
                    });
                });
            } else {
                draw_seg(ui, "Auto Hardware Tuning", &hw_val, &hw_sub);
                ui.add_space(10.0);
                draw_seg(ui, "Active Render Plan", &plan_val, &plan_sub);
                ui.add_space(10.0);
                draw_seg(ui, "Est. 2x Smoothness", &fps_val, &fps_sub);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Re-tune on HW change")
                            .size(12.5)
                            .color(theme::text_muted()),
                    );
                    widgets::toggle(ui, &mut app.settings.auto_hw_opt);
                    if widgets::secondary_button(ui, !busy, "Recompute").clicked() {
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
                    "Re-applied optimal config for {}C/{}T + {}.",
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
    // Soft cinematic card drop shadow over the light frosted backdrop.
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
    // Edge-to-edge full-bleed hero video without the old left dark mask.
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
    // Soft cinematic vignette (top 0..0.22 light shade for chips; mid clear; bottom 0.46..1.0 darkened for title and CTA).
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

    // 1. Top strip: at most 2 minimal frosted status chips.
    let top_rect = Rect::from_min_max(
        inner.min,
        pos2(inner.right(), (inner.top() + 40.0).min(inner.bottom())),
    );
    let mut top_ui = ui.new_child(egui::UiBuilder::new().max_rect(top_rect));
    top_ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        status_chips(app, ui, readiness);
    });

    // 2. Bottom strip: fixed reserved height, vertically centered so buttons never clip.
    let bot_h = if narrow { 132.0 } else { 84.0 };
    let bot_rect = Rect::from_min_max(
        pos2(inner.left(), (inner.bottom() - bot_h).max(top_rect.bottom() + 8.0)),
        inner.max,
    );
    let mut bot_ui = ui.new_child(egui::UiBuilder::new().max_rect(bot_rect));

    let options = app.settings.options.clone();
    let up_label = match options.upscaler {
        crate::options::UpscalerKind::Off => "No Upscale",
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
        "{} - {} - {} - {} - {} - synced with in-game F1",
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
            // Bottom-left: JiangChe GTA VI title + single-line config summary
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
    // Merge GPU + cache + folder status into one dense status chip (full details on hover).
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

    // Merge kernel anti-cheat and high-VRAM background process warnings into one quiet chip.
    let mut warns = Vec::new();
    if !app.anticheat.is_empty() && !app.settings.options.read_bounce {
        warns.push(format!(
            "Kernel anti-cheat: {} (may cause 0x80000003 breakpoint crash; quit and restart Windows)",
            app.anticheat.join(", ")
        ));
    }
    if !app.vram_hogs.is_empty() {
        let vram_gb = crate::specs::round_gb(app.vram_bytes);
        warns.push(format!(
            "High-VRAM background: {} (~{} GB VRAM; closing before launch reduces traversal stutter)",
            app.vram_hogs.join(", "),
            vram_gb
        ));
    }
    if !warns.is_empty() {
        widgets::hero_chip(ui, Status::Warn, "Background Warning", &warns.join("\n"));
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

/// Banner shown on the home page after an abnormal game exit, offering Safe Mode Launch and diagnostic export.
fn crash_safe_launch_banner(app: &mut App, ui: &mut Ui) {
    let Some(reason) = app.last_crash_reason.clone() else {
        return;
    };
    let mut do_safe_launch = false;
    let mut do_export = false;
    let mut do_dismiss = false;
    let busy = app.is_busy();
    let exporting = app.diag_export_rx.is_some();
    ui_states::outcome_card(ui, Status::Warn, "Previous game exit was abnormal", &reason, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::glow_button(ui, !busy, "Safe Mode Launch", vec2(170.0, 34.0), false)
            .on_hover_text("Temporarily disables third-party mods, frame gen, ray reconstruction, experimental tweaks, and DLSS 5 (saved settings stay unchanged)")
            .clicked()
        {
            do_safe_launch = true;
        }
        if widgets::secondary_button(
            ui,
            !exporting,
            if exporting {
                "Packing..."
            } else {
                "Export Diagnostics"
            },
        )
        .clicked()
        {
            do_export = true;
        }
        if widgets::secondary_button(ui, true, "Ignore").clicked() {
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

/// Compact strip shown after exiting the game, linking straight to the full Diagnostics page.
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
                .unwrap_or("Diagnostic report generated");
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
                    "* Session diagnostics ({}): {lead}",
                    report.duration_text()
                ))
                .strong()
                .color(color),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Close").clicked() {
                    dismiss = true;
                }
                if ui.small_button("View Charts & Findings ->").clicked() {
                    open_diag = true;
                }
                if ui
                    .add_enabled(
                        app.diag_export_rx.is_none(),
                        egui::Button::new("Export Bundle").small(),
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

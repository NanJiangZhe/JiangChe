//! Advice & Graphics Recommendations page (widescreen layout):
//! - Top 2-column dashboard: bottleneck score + GPU/CPU/RAM bars | hardware summary + system checks + community data;
//! - One-click scenario presets (Recommended / Max Smoothness / Crisp Visuals / Flagship Native);
//! - Four clean sub-tabs (Breakdown / System & BIOS / GPU Tier Guide / Troubleshooting).

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Stroke, Ui, vec2};

use crate::advice::{self, Advice, Machine, Row};
use crate::app::{App, Tab};
use crate::options::{Console, DlssPreset, FpsCap, FrameGen, Resolution, ShadowQuality, Sharpen, TextureDetail};
use crate::toolbox::{self, Checks};
use crate::{theme, tokens, ui_pages, widgets};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AdviceTab {
    #[default]
    Details,
    SystemGuide,
    TierGuide,
    Troubleshoot,
}

impl AdviceTab {
    const ALL: [AdviceTab; 4] = [
        AdviceTab::Details,
        AdviceTab::SystemGuide,
        AdviceTab::TierGuide,
        AdviceTab::Troubleshoot,
    ];

    fn label(self) -> &'static str {
        match self {
            AdviceTab::Details => "Detailed Breakdown",
            AdviceTab::SystemGuide => "System & BIOS Checklist",
            AdviceTab::TierGuide => "GPU Tier Guide",
            AdviceTab::Troubleshoot => "Troubleshooting",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            AdviceTab::Details => {
                "Breaks your recommended setup into Rendering & Clarity, Smoothness & VRAM, and Safety & Experimental choices."
            }
            AdviceTab::SystemGuide => {
                "Hardware and OS tweaks that often matter more than graphics settings: Resizable BAR, HAGS, pagefile, power plan, SSD, and background apps."
            }
            AdviceTab::TierGuide => {
                "Side-by-side reference settings, expected FPS, and pitfalls across 8 GB / 12 GB / 16 GB / 24 GB+ NVIDIA, AMD, and Intel GPUs."
            }
            AdviceTab::Troubleshoot => {
                "Blurry visuals, stuttering, white screens, crashes, blocky shadows, black bars, or trainer not opening? Find the exact fix by symptom."
            }
        }
    }
}

pub fn advice(app: &mut App, ui: &mut egui::Ui) {
    // Poll community data and system checks asynchronously so opening this tab never stalls the UI.
    app.poll_portwatch();
    app.ensure_toolbox_async();
    let checks = app.toolbox.clone().unwrap_or_default();

    let machine = Machine::new(
        app.specs.clone(),
        app.adapter_name.as_deref(),
        app.vram_bytes,
    );
    let advice = advice::advise_with(&machine, app.portwatch.as_ref());

    ui_pages::header(
        ui,
        "Graphics Advice",
        "Checks 6 core hardware specs, estimates expected FPS from the v10 engine curve, and applies a tailored preset in one click.",
    );

    let wide = ui.available_width() >= 860.0;

    // 1. Top 2-column dashboard: score + FPS estimate + one-click apply | 6-item hardware + quick checks.
    if wide {
        ui.columns(2, |cols| {
            score_card(app, &mut cols[0], &advice);
            cols[0].add_space(tokens::M);
            if advice.community.is_some() {
                community_card(app, &mut cols[0], &advice);
            }

            hardware_and_checks_card(app, &mut cols[1], &machine, &checks);
        });
    } else {
        score_card(app, ui, &advice);
        ui.add_space(tokens::M);
        hardware_and_checks_card(app, ui, &machine, &checks);
        if advice.community.is_some() {
            ui.add_space(tokens::M);
            community_card(app, ui, &advice);
        }
    }

    ui.add_space(tokens::L);

    // 2. One-click scenario presets.
    preset_scenarios(app, ui, &machine, &advice, wide);

    ui.add_space(tokens::L);

    // 3. Four sub-tabs for detailed reading.
    let tab_id = egui::Id::new("advice_active_subtab");
    let mut active_tab: AdviceTab = ui
        .ctx()
        .data(|d| d.get_temp::<AdviceTab>(tab_id))
        .unwrap_or_default();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
        let seg_items: Vec<(AdviceTab, &str)> =
            AdviceTab::ALL.iter().map(|&t| (t, t.label())).collect();
        if let Some(picked) = widgets::segmented_tabs(ui, &seg_items, active_tab) {
            active_tab = picked;
        }
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "FPS Test ↗").clicked() {
            crate::app_update::open_url("https://portwatch-vi.xyz/fps/");
        }
        if widgets::secondary_button(ui, true, "FPS Leaderboard ↗").clicked() {
            crate::app_update::open_url("https://portwatch-vi.xyz/");
        }
        if widgets::secondary_button(ui, true, "Open Launch Settings ->").clicked() {
            app.settings_open = false;
            app.tab = Tab::Play;
        }
    });
    let prev_id = egui::Id::new("advice_prev_subtab");
    let anim_id = egui::Id::new("advice_subtab_anim_at");
    let now = ui.input(|i| i.time);
    let prev_tab: AdviceTab = ui.ctx().data(|d| d.get_temp(prev_id)).unwrap_or(active_tab);
    if prev_tab != active_tab {
        ui.ctx().data_mut(|d| {
            d.insert_temp(prev_id, active_tab);
            d.insert_temp(anim_id, now);
        });
    }
    let started: f64 = ui.ctx().data(|d| d.get_temp(anim_id)).unwrap_or(0.0);
    let progress = crate::anim::eased_progress(now, started, 0.20);
    if progress < 1.0 {
        ui.ctx().request_repaint();
        ui.set_opacity(progress);
        ui.add_space((1.0 - progress) * 8.0);
    }
    ui.ctx().data_mut(|d| d.insert_temp(tab_id, active_tab));

    ui.add_space(tokens::XS);
    ui.label(
        RichText::new(active_tab.subtitle())
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
    );
    ui.add_space(tokens::M);

    match active_tab {
        AdviceTab::Details => details_section(ui, &advice, wide),
        AdviceTab::SystemGuide => system_guide_section(app, ui, &machine, &checks, wide),
        AdviceTab::TierGuide => tier_guide_section(ui, &machine, wide),
        AdviceTab::Troubleshoot => troubleshoot_section(app, ui, wide),
    }
}

// ---------------------------------------------------------------------------
// Shared helper widgets
// ---------------------------------------------------------------------------

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    widgets::soft_badge(ui, text, color);
}

fn progress_bar(ui: &mut Ui, fraction: f32, color: Color32) {
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 8.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), theme::track_bg());
    let fill_w = (w * fraction.clamp(0.0, 1.0)).max(if fraction > 0.0 { 6.0 } else { 0.0 });
    let fill_rect = Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
    p.rect_filled(fill_rect, CornerRadius::same(4), color);
}

fn hairline(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), theme::divider());
}

fn status_row(ui: &mut Ui, ok: bool, warn_only: bool, label: &str, detail: &str) {
    let color = if ok {
        theme::good()
    } else if warn_only {
        theme::warn()
    } else {
        theme::bad()
    };
    let mark = if ok { "✓" } else { "!" };
    ui.horizontal_wrapped(|ui| {
        badge(ui, mark, color);
        ui.label(tokens::body(label).strong());
        ui.label(RichText::new(detail).size(tokens::CAPTION).color(if ok {
            theme::text_muted()
        } else {
            color
        }));
    });
}

// ---------------------------------------------------------------------------
// 1. Top dashboard cards
// ---------------------------------------------------------------------------

fn score_card(app: &mut App, ui: &mut Ui, advice: &Advice) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("Bottleneck Score"));
            ui.add_space(tokens::XS);
            badge(ui, advice.tier, theme::accent());
        });
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            let score_color = match advice.score {
                80..=100 => theme::good(),
                55..=79 => theme::accent(),
                35..=54 => theme::warn(),
                _ => theme::bad(),
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(format!("{}", advice.score))
                        .size(54.0)
                        .strong()
                        .color(score_color),
                );
                ui.label(
                    RichText::new("Bottleneck score / 100")
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                );
            });
            ui.add_space(tokens::L);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&advice.verdict)
                            .size(tokens::BODY)
                            .color(theme::text()),
                    )
                    .wrap(),
                );
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new("Score equals the weakest component among GPU, CPU, and RAM so abundant RAM never hides a low-VRAM bottleneck.")
                        .size(tokens::CAPTION)
                        .color(theme::text_faint()),
                );
            });
        });

        ui.add_space(tokens::M);
        let weakest = advice
            .parts
            .iter()
            .map(|p| p.percent())
            .min()
            .unwrap_or(0);
        for part in &advice.parts {
            let pct = part.percent();
            let is_weak = pct == weakest;
            let bar_color = if is_weak && pct < 75 {
                theme::warn()
            } else if pct >= 80 {
                theme::good()
            } else {
                theme::accent()
            };
            ui.horizontal(|ui| {
                ui.label(tokens::body(part.name).strong());
                if is_weak {
                    badge(ui, "Bottleneck", theme::warn());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}/{} ({}%)", part.points, part.max, pct))
                            .size(tokens::CAPTION)
                            .color(if is_weak { theme::warn() } else { theme::text_muted() }),
                    );
                });
            });
            ui.add_space(2.0);
            progress_bar(ui, (pct as f32) / 100.0, bar_color);
            ui.add_space(tokens::S);
        }

        if let Some(caution) = advice.caution {
            ui.add_space(tokens::XS);
            let fill = Color32::from_rgba_unmultiplied(
                theme::warn().r(),
                theme::warn().g(),
                theme::warn().b(),
                22,
            );
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, theme::warn()))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("⚠ VRAM caution: {caution}"))
                                .size(tokens::CAPTION)
                                .color(theme::text()),
                        )
                        .wrap(),
                    );
                });
        }

        // Combined v10 engine FPS estimate + one-click tailored recommendation.
        ui.add_space(tokens::M);
        hairline(ui);
        ui.add_space(tokens::M);
        let est = app.fps_estimate.clone();
        let rec = app.hw_rec.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::body("v10 Engine FPS Estimate").strong());
            badge(ui, est.tier_name, theme::brand());
        });
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "- Series S 1080p: native {}-{} FPS  /  2x FG {}-{} FPS",
                    est.series_s_1080p_native.0,
                    est.series_s_1080p_native.1,
                    est.series_s_1080p_fg2x.0,
                    est.series_s_1080p_fg2x.1
                ))
                .size(tokens::CAPTION)
                .color(theme::good()),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "- Series X 1080p: native {}-{} FPS  /  2x FG {}-{} FPS",
                    est.series_x_1080p_native.0,
                    est.series_x_1080p_native.1,
                    (est.series_x_1080p_native.0 as f32 * 1.78).round() as u32,
                    (est.series_x_1080p_native.1 as f32 * 1.82).round() as u32
                ))
                .size(tokens::CAPTION)
                .color(theme::text()),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "- Series X 2K (1440p): native {}-{} FPS  /  2x FG {}-{} FPS",
                    est.series_x_2k_native.0,
                    est.series_x_2k_native.1,
                    est.series_x_2k_fg2x.0,
                    est.series_x_2k_fg2x.1
                ))
                .size(tokens::CAPTION)
                .color(theme::text()),
            )
            .wrap(),
        );
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("Bottleneck note: {}", est.bottleneck_note))
                    .size(tokens::CAPTION)
                    .color(theme::warn()),
            )
            .wrap(),
        );
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("Tailored pick: {}", rec.summary_line))
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
        ui.add_space(tokens::S);
        if widgets::glow_button(
            ui,
            !app.is_busy(),
            "Apply Recommended Settings",
            vec2(220.0, 38.0),
            false,
        )
        .clicked()
        {
            app.apply_hw_recommendation();
        }
    });
}

fn hardware_and_checks_card(app: &mut App, ui: &mut Ui, machine: &Machine, checks: &Checks) {
    let hw = app.hw_report.clone();
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("Core Hardware (6) & System Health"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "Open Toolbox").clicked() {
                    app.tab = Tab::Toolbox;
                }
                ui.add_space(tokens::XS);
                if widgets::secondary_button(ui, true, "Rescan").clicked() {
                    app.refresh_setup();
                }
            });
        });
        ui.add_space(tokens::S);

        let igpu_text = hw
            .igpu_name
            .clone()
            .unwrap_or_else(|| "None detected (discrete GPU only)".to_string());
        let vram_text = if hw.gpu_vram_mb > 0 {
            format!("{} GB ({} MB)", hw.gpu_vram_gb, hw.gpu_vram_mb)
        } else {
            "Could not read VRAM".to_string()
        };
        for (label, value) in [
            ("1. CPU: ", hw.cpu_full.clone()),
            ("2. Discrete GPU: ", hw.gpu_name.clone()),
            ("3. Integrated GPU: ", igpu_text),
            ("4. System RAM: ", format!("{} GB   |   OS: {}", hw.ram_gb, checks.os)),
            (
                "5. Cores / Threads: ",
                format!("{} physical cores / {} logical threads", hw.physical_cores, hw.logical_threads),
            ),
            ("6. Dedicated VRAM: ", vram_text),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(label)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                );
                ui.add(
                    egui::Label::new(RichText::new(value).size(tokens::BODY).color(theme::text()))
                        .wrap(),
                );
            });
        }

        ui.add_space(tokens::M);
        hairline(ui);
        ui.add_space(tokens::M);

        let vc_ok = checks.vc_x64 && checks.vc_x86;
        status_row(
            ui,
            vc_ok,
            false,
            "VC++ Runtime",
            if vc_ok {
                "x64 / x86 installed"
            } else {
                "Missing runtime; install it from Toolbox"
            },
        );
        ui.add_space(tokens::XS);

        let hags_on = checks.hw_sched == Some(2);
        let hags_text = match checks.hw_sched {
            Some(2) => "Enabled (RTX 40/50 DLSS Frame Gen available)",
            Some(_) => "Disabled! RTX 40/50 requires HAGS for DLSS Frame Gen",
            None => "Unknown (check Windows Graphics Settings)",
        };
        status_row(ui, hags_on, !machine.is_nvidia(), "Hardware-Accelerated GPU Scheduling (HAGS)", hags_text);
        ui.add_space(tokens::XS);

        // Match both English and localized Chinese Windows power plan names without CJK literals.
        let plan_ok = checks.plan.contains("\u{9ad8}\u{6027}\u{80fd}")
            || checks.plan.contains("\u{5353}\u{8d8a}")
            || checks.plan.contains("High")
            || checks.plan.contains("Ultimate");
        status_row(
            ui,
            plan_ok,
            true,
            "Power Plan",
            if checks.plan.is_empty() {
                "Not detected (switch to High or Ultimate Performance to avoid CPU downclocking)"
            } else if plan_ok {
                &checks.plan
            } else {
                "Currently Balanced/Power Saver; switch to High Performance in Toolbox"
            },
        );
        ui.add_space(tokens::XS);

        let dvr_off = checks.game_dvr == Some(0);
        status_row(
            ui,
            dvr_off,
            true,
            "Windows Game DVR",
            if dvr_off {
                "Disabled (no wasted encoder or VRAM overhead)"
            } else {
                "May be enabled; disable it in Toolbox to free GPU resources"
            },
        );
        ui.add_space(tokens::XS);

        let rtss_ok = checks.rtss.is_some();
        status_row(
            ui,
            rtss_ok,
            true,
            "RTSS Frame Limiter",
            if rtss_ok {
                "Installed (useful for smoothing frame pacing)"
            } else {
                "Not installed (optional)"
            },
        );
        ui.add_space(tokens::XS);

        let ac_ok = checks.anticheat.is_empty();
        let ac_detail = if ac_ok {
            "No active Tencent ACE / Riot Vanguard detected".to_string()
        } else {
            format!(
                "Detected {} running: if the game crashes with 0x80000003 right after launch, close anti-cheat and reboot Windows first",
                checks.anticheat.join(", ")
            )
        };
        status_row(
            ui,
            ac_ok,
            true,
            "Kernel Anti-Cheat (ACE / Vanguard)",
            &ac_detail,
        );
    });
}

fn community_card(app: &mut App, ui: &mut Ui, advice: &Advice) {
    let Some(c) = &advice.community else { return };
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tokens::subtitle("Community Benchmarks (PortWatch Lab)"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "Refresh").clicked() {
                    app.refresh_portwatch();
                }
            });
        });
        ui.add_space(tokens::XS);
        let share = c.out_of_vram * 100 / c.reports.max(1);
        if let Some(card) = &c.card {
            ui.label(tokens::body(format!(
                "Your {}: {} reports, median {:.1} fps native.",
                card.name, card.reports, card.median_fps
            )));
        }
        ui.label(tokens::body(format!(
            "{} GB VRAM tier: {} reports, median {:.1} fps; {} ({}%) reported low VRAM.",
            c.vram_gb, c.reports, c.median_fps, c.out_of_vram, share
        )));
        ui.add_space(tokens::XS);
        let age = crate::portwatch::age_text(c.at);
        let source = if c.live {
            format!("Live data - {age}")
        } else if c.bundled {
            "Bundled offline snapshot".to_string()
        } else {
            format!("Local cache - {age}")
        };
        ui.label(
            RichText::new(format!(
                "Note: community baseline is 1440p render -> 4K output with no frame gen; enabling DLSS + FG gives significantly higher effective FPS. Source: {source}"
            ))
            .color(theme::text_faint())
            .size(tokens::CAPTION),
        );
    });
}

// ---------------------------------------------------------------------------
// 2. One-click scenario presets
// ---------------------------------------------------------------------------

fn preset_scenarios(
    app: &mut App,
    ui: &mut Ui,
    machine: &Machine,
    advice: &Advice,
    _wide: bool,
) {
    let _nvidia = machine.is_nvidia();
    let rec = app.hw_rec.clone();
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("Quick Scenarios (synced with Launch Settings & F1)"));
            badge(ui, "One-click", theme::good());
        });
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("Tailored pick for this PC: {}", rec.summary_line))
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            if widgets::glow_button(
                ui,
                !app.is_busy(),
                "Recommended for This PC",
                vec2(180.0, 36.0),
                false,
            )
            .on_hover_text(format!("Tailored to your 6 core specs: {}", rec.summary_line))
            .clicked()
            {
                app.apply_recommended_settings();
            }

            let vendor_upscaler = match app.gpu {
                crate::host::GpuVendor::Nvidia => crate::options::UpscalerKind::Dlss,
                crate::host::GpuVendor::Intel => crate::options::UpscalerKind::Xess,
                _ => crate::options::UpscalerKind::Fsr,
            };
            let vendor_fg = if app.settings.dlss_framegen {
                FrameGen::Dlss
            } else {
                FrameGen::Fsr3
            };

            if widgets::secondary_button(ui, !app.is_busy(), "Max Smoothness (Series S | 1080p | Route A)")
                .on_hover_text("Lower VRAM usage and steadier FPS (Route A drops heavy RT shadows while keeping indoor RTGI bright). Ideal for 6-8 GB GPUs.")
                .clicked()
            {
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesS;
                picks.resolution = Resolution::P1080;
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = TextureDetail::High;
                picks.sharpen = Sharpen::Crisp;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = crate::options::DlssMode::Performance;
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                app.settings.rt_tier = 0;
                app.settings.full_ray_tracing = false;
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some("Switched to Max Smoothness: Series S | 1080p | Route A (no heavy RT shadows).".to_string());
            }

            if widgets::secondary_button(ui, !app.is_busy(), "Crisp Visuals (Series X | 2K)")
                .on_hover_text("Balances 2K detail with steady FPS; 8 GB cards pair with Route A")
                .clicked()
            {
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesX;
                picks.resolution = Resolution::P1440;
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = if machine.vram_gb >= 12 {
                    TextureDetail::Full
                } else {
                    TextureDetail::High
                };
                picks.sharpen = Sharpen::Off;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = if machine.vram_gb >= 12 {
                    crate::options::DlssMode::Quality
                } else {
                    crate::options::DlssMode::Balanced
                };
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                if machine.vram_gb >= 12 {
                    app.settings.rt_tier = 1;
                    app.settings.full_ray_tracing = true;
                } else {
                    app.settings.rt_tier = 0;
                    app.settings.full_ray_tracing = false;
                }
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some("Switched to Crisp Visuals: Series X | 2K (1440p).".to_string());
            }

            if widgets::secondary_button(ui, !app.is_busy(), "Flagship Native (16 GB+ Full RT)")
                .on_hover_text("For 16-24 GB flagship GPUs: Series X full-size textures + full ray tracing")
                .clicked()
            {
                let use_4k = machine.vram_gb >= 20;
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesX;
                picks.resolution = if use_4k { Resolution::P2160 } else { Resolution::P1440 };
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = TextureDetail::Full;
                picks.sharpen = Sharpen::Off;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = crate::options::DlssMode::Quality;
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                app.settings.rt_tier = 1;
                app.settings.full_ray_tracing = true;
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some(format!(
                    "Switched to Flagship Native: Series X | {} | Full RT.",
                    picks.resolution.label()
                ));
            }
        });
    });
}

#[allow(clippy::too_many_arguments, dead_code)]
fn scenario_box(
    ui: &mut Ui,
    title: &str,
    tag: &str,
    tag_color: Color32,
    summary: &str,
    desc: &str,
    primary: bool,
    button_label: &str,
    on_click: impl FnOnce(),
) {
    let stroke = if primary {
        Stroke::new(1.2_f32, theme::accent())
    } else {
        theme::stroke_soft()
    };
    egui::Frame::new()
        .fill(theme::subtle_fill())
        .stroke(stroke)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(title).strong());
                badge(ui, tag, tag_color);
            });
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(summary)
                    .size(tokens::CAPTION)
                    .strong()
                    .color(theme::text()),
            );
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(desc)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            let clicked = if primary {
                widgets::glow_button(ui, true, button_label, vec2(150.0, 34.0), false).clicked()
            } else {
                widgets::secondary_button(ui, true, button_label).clicked()
            };
            if clicked {
                on_click();
            }
        });
}

fn apply_clean(app: &mut App, picks: &advice::Picks) {
    let mut opts = crate::options::LaunchOptions::default();
    advice::apply_to(picks, &mut opts);
    app.settings.options = opts;
    app.settings.overrides.clear();
    app.sync_to_darner(false);
}

// ---------------------------------------------------------------------------
// 3A. Sub-tab 1: Detailed recommendation breakdown
// ---------------------------------------------------------------------------

fn details_section(ui: &mut Ui, advice: &Advice, wide: bool) {
    let (mut render_rows, mut memory_rows, mut safety_rows): (Vec<&Row>, Vec<&Row>, Vec<&Row>) =
        (Vec::new(), Vec::new(), Vec::new());

    for row in &advice.rows {
        if row.item.contains("Console")
            || (row.item.contains("resolution") && !row.item.contains("Texture"))
            || row.item.contains("Upscaler")
            || row.item.contains("DLSS model")
            || row.item.contains("Sharpening")
        {
            render_rows.push(row);
        } else if row.item.contains("Frame generation")
            || row.item.contains("FPS cap")
            || row.item.contains("Texture")
            || row.item.contains("Shadow")
        {
            memory_rows.push(row);
        } else {
            safety_rows.push(row);
        }
    }

    if wide {
        ui.columns(2, |cols| {
            advice_group_card(&mut cols[0], "Rendering & Clarity", "Controls sharpness", theme::accent(), &render_rows);
            advice_group_card(&mut cols[1], "Smoothness, Textures & VRAM", "Controls stability", theme::good(), &memory_rows);
        });
    } else {
        advice_group_card(ui, "Rendering & Clarity", "Controls sharpness", theme::accent(), &render_rows);
        ui.add_space(tokens::M);
        advice_group_card(ui, "Smoothness, Textures & VRAM", "Controls stability", theme::good(), &memory_rows);
    }

    ui.add_space(tokens::M);
    if !safety_rows.is_empty() {
        advice_group_card(
            ui,
            "Stability & Experimental Trade-offs",
            "Why defaults are on or off",
            theme::warn(),
            &safety_rows,
        );
        ui.add_space(tokens::M);
    }
    experimental_card(ui, wide);
}

fn advice_group_card(ui: &mut Ui, title: &str, tag: &str, tag_color: Color32, rows: &[&Row]) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle(title));
            badge(ui, tag, tag_color);
        });
        ui.add_space(tokens::M);
        for (idx, row) in rows.iter().enumerate() {
            if idx > 0 {
                ui.add_space(tokens::S);
                hairline(ui);
                ui.add_space(tokens::S);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(row.item).strong());
                ui.add_space(tokens::XS);
                let val_color = if row.value.contains("Off") {
                    theme::text_muted()
                } else if row.value.contains("On") || row.value.contains("Auto") {
                    theme::good()
                } else {
                    theme::accent()
                };
                badge(ui, &row.value, val_color);
            });
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(row.why)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
        }
    });
}

fn experimental_card(ui: &mut Ui, wide: bool) {
    let draw_safe = |ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("Default Under-the-Hood Optimizations"));
                badge(ui, "Automatic", theme::good());
            });
            ui.add_space(tokens::S);
            for (name, desc) in [
                (
                    "NVIDIA Streamline Frame Gen + Reflex",
                    "Automatically uses the bundled signed NVIDIA Streamline libraries (sl.dlss_g + sl.reflex) when DLSS Frame Gen is on. Switch back to NGX anytime in F1 -> Frame Gen.",
                ),
                (
                    "Auto-Sized NVIDIA Shader Heap (1024 / 2048 / 4096 MiB)",
                    "Automatically writes 0x001ABC0F by VRAM (<=10 GB -> 1024, 12-20 GB -> 2048, 24 GB+ -> 4096 MiB) to prevent 0x887A0005 device-lost crashes from the 512 MiB driver default.",
                ),
                (
                    "Upstream Safety Fixes (leak fix / dGPU preference / DSC)",
                    "Includes native 32:9 (5120x1440) output, long-session memory leak fixes, preferring discrete GPUs on laptops, DualSense R2 anti-stick, and 240Hz+ DSC no-signal fixes.",
                ),
                (
                    "Skip Face & Heat-Haze Post-Processing (LARP_LEAVE_OUT)",
                    "Skips two console post-process passes known to cause facial ghosting and heat-haze artifacts while improving frame rate.",
                ),
                (
                    "English IME Lock + F1/F2/F3 Two-Way Sync + Safe Save Dir",
                    "Prevents IME popups on WASD, supports native 21:9/32:9, and reads back in-game F1 changes on exit.",
                ),
            ] {
                ui.label(tokens::body(format!("• {name}")).strong());
                ui.label(RichText::new(desc).size(tokens::CAPTION).color(theme::text_muted()));
                ui.add_space(tokens::XS);
            }
        });
    };

    let draw_risk = |ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("Advanced Settings & Notes"));
                badge(ui, "Optional", theme::warn());
            });
            ui.add_space(tokens::S);
            for (name, desc) in [
                (
                    "Frame Generation Multiplier (2x / 3x / 4x)",
                    "Supports up to 4x FG: native 2x on RTX 40, native 4x on RTX 50; RTX 20/30 needs mfg\\winmm.dll via Streamline. Stick to 2x on 8 GB cards.",
                ),
                (
                    "Hardware-Accelerated GPU Scheduling (HAGS)",
                    "NVIDIA Streamline DLSS Frame Gen requires Windows HAGS (Settings -> System -> Display -> Graphics -> Default graphics settings).",
                ),
                (
                    "VRAM Streaming Budget (stream_budget)",
                    "3600 MB is most stable on 8 GB GPUs. On 12 GB+, leave on Auto or raise to 4500-5000 MB in Advanced Settings or F1 -> Memory.",
                ),
                (
                    "DLSS Model Preset (M / K / J / E / F)",
                    "Default M is the latest Transformer 4.5 model; switch to K (Transformer 4.0) or others in the launcher or F1 -> Display (requires restart).",
                ),
                (
                    "Built-in Shader Precompilation (LARP_PRELOAD=1)",
                    "Shaders normally compile asynchronously in-game; run the launcher's Precompile Shaders button or F1 -> Tools to warm everything up front.",
                ),
            ] {
                ui.label(tokens::body(format!("• {name}")).strong());
                ui.label(RichText::new(desc).size(tokens::CAPTION).color(theme::text_muted()));
                ui.add_space(tokens::XS);
            }
        });
    };

    if wide {
        ui.columns(2, |cols| {
            draw_safe(&mut cols[0]);
            draw_risk(&mut cols[1]);
        });
    } else {
        draw_safe(ui);
        ui.add_space(tokens::M);
        draw_risk(ui);
    }
}

// ---------------------------------------------------------------------------
// 3B. Sub-tab 2: System & BIOS FPS checklist
// ---------------------------------------------------------------------------

fn system_guide_section(
    app: &mut App,
    ui: &mut Ui,
    machine: &Machine,
    checks: &Checks,
    wide: bool,
) {
    let ram = machine.specs.ram_gb;
    let vram = machine.vram_gb;
    let hags_on = checks.hw_sched == Some(2);
    let plan_ok = checks.plan.contains("\u{9ad8}\u{6027}\u{80fd}")
        || checks.plan.contains("\u{5353}\u{8d8a}")
        || checks.plan.contains("High")
        || checks.plan.contains("Ultimate");
    let dvr_off = checks.game_dvr == Some(0);

    let card_rebar = |ui: &mut Ui| {
        guide_card(
            ui,
            "1. Enable Resizable BAR / SAM in BIOS",
            "+15-30% FPS - Strongly recommended",
            theme::good(),
            "Both major engine accelerations (HEAP_TWIN and direct VRAM window buffers) depend directly on ReBAR.\n\
             • On 16 GB+ GPUs it boosts FPS by ~20-30% and saves ~2 GB of shared VRAM;\n\
             • On 16 GB RAM PCs it sharply reduces 0x8007000E out-of-shared-memory crashes.\n\
             How to enable: enter BIOS -> turn on Above 4G Decoding and Resizable BAR / Smart Access Memory -> save & reboot. Confirm Resizable BAR shows Yes in GPU-Z.",
        );
    };

    let card_hags = |ui: &mut Ui| {
        let (tag, color, body) = if hags_on {
            (
                "Enabled ✓",
                theme::good(),
                "Windows Hardware-Accelerated GPU Scheduling (HAGS) is already enabled. RTX 40 / 50 series can use DLSS 2x/3x/4x Frame Gen right away.",
            )
        } else {
            (
                "Disabled ⚠",
                theme::warn(),
                "Windows Hardware-Accelerated GPU Scheduling (HAGS) is currently off!\n\
                 Without it, Streamline disables DLSS Frame Gen on RTX 40 / 50 (logs show OS hardware scheduling disabled).\n\
                 How to enable: Settings -> System -> Display -> Graphics -> Change default graphics settings -> turn on HAGS -> reboot (or toggle in Toolbox).",
            )
        };
        guide_card(ui, "2. Windows HAGS (GPU Scheduling)", tag, color, body);
    };

    let card_pagefile = |ui: &mut Ui| {
        let (tag, color, body) = if ram > 0 && ram <= 16 {
            (
                "Important for 16 GB RAM ⚠",
                theme::warn(),
                "System RAM is <= 16 GB. The Xbox unified memory model produces heavy commit usage on PC, so a small pagefile easily causes WerFault.exe or loading crashes.\n\
                 Recommended: System -> About -> Advanced system settings -> Performance Settings -> Advanced -> Virtual Memory -> pick an SSD with free space and set System Managed or 24576-32768 MB, then reboot.",
            )
        } else {
            (
                "32 GB+ RAM comfortable ✓",
                theme::good(),
                "You have plenty of RAM. Keep Windows Virtual Memory on System Managed on an SSD; do not disable the pagefile completely or commit limits can still crash the game.",
            )
        };
        guide_card(ui, "3. Virtual Memory (Pagefile)", tag, color, body);
    };

    let card_power_dvr = |app: &mut App, ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("4. Power Plan & Background Recording"));
                if plan_ok && dvr_off {
                    badge(ui, "Good ✓", theme::good());
                } else {
                    badge(ui, "Action suggested", theme::warn());
                }
            });
            ui.add_space(tokens::S);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "• Power plan: this port is heavy on single-core CPU submission. Balanced/Power Saver causes frequency dips and uneven frame pacing; switch to High or Ultimate Performance.\n\
                         • Windows Game DVR: continuously reserves GPU video encoder and VRAM; turn it off.\n\
                         • Background VRAM hogs: on 8-12 GB cards, close Wallpaper Engine, extra browser video tabs, and OBS replay buffers to free 1-2.5 GB VRAM.",
                    )
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, true, "Open Toolbox").clicked() {
                app.tab = Tab::Toolbox;
            }
        });
    };

    let card_ssd_shaders = |app: &mut App, ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("5. SSD Placement & Shader Precompilation"));
                badge(ui, "Eliminate stutter", theme::accent());
            });
            ui.add_space(tokens::S);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "• Keep both the game folder and shader cache on a local NVMe / SATA SSD. Running from an HDD or USB drive slows loading and causes blurry streaming textures while driving.\n\
                         • After first install or a GPU driver update, run a full precompile on the Shaders page so you do not stutter compiling in-game.\n\
                         • Press F2 in-game to open the bottleneck advisor and see whether GPU, CPU, VRAM, or compilation is limiting you.",
                    )
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary_button(ui, true, "Go to Shaders Page").clicked() {
                    app.tab = Tab::Shaders;
                }
                if vram > 0 && vram <= 8 {
                    badge(ui, "8 GB: close background apps first", theme::warn());
                }
            });
        });
    };

    let card_cpu_limit = |ui: &mut Ui| {
        guide_card(
            ui,
            "6. Why Do RTX 5080 / 5090 Still Hit a Ceiling?",
            "High-end note",
            theme::accent(),
            "Translating Xbox Series graphics commands to PC D3D12 has a fixed per-frame CPU submission and memory-sync cost (~30-55 ms, or ~18-35 native FPS). Even on an RTX 5090 under 60% GPU load, native FPS hits that CPU limit.\n\
             Best setup on high-end cards:\n\
             1. Enable Resizable BAR in BIOS (+20-30% native FPS);\n\
             2. Enable DLSS 4x (native 2x/3x/4x on RTX 50) for 90-140+ smooth FPS;\n\
             3. Max out resolution (1440p / 4K), full textures, and DLSS Quality or DLAA to turn spare GPU power into image clarity.",
        );
    };

    if wide {
        ui.columns(2, |cols| {
            card_rebar(&mut cols[0]);
            cols[0].add_space(tokens::M);
            card_pagefile(&mut cols[0]);
            cols[0].add_space(tokens::M);
            card_ssd_shaders(app, &mut cols[0]);

            card_hags(&mut cols[1]);
            cols[1].add_space(tokens::M);
            card_power_dvr(app, &mut cols[1]);
            cols[1].add_space(tokens::M);
            card_cpu_limit(&mut cols[1]);
        });
    } else {
        card_rebar(ui);
        ui.add_space(tokens::M);
        card_hags(ui);
        ui.add_space(tokens::M);
        card_pagefile(ui);
        ui.add_space(tokens::M);
        card_power_dvr(app, ui);
        ui.add_space(tokens::M);
        card_ssd_shaders(app, ui);
        ui.add_space(tokens::M);
        card_cpu_limit(ui);
    }
}

fn guide_card(ui: &mut Ui, title: &str, tag: &str, tag_color: Color32, body: &str) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle(title));
            badge(ui, tag, tag_color);
        });
        ui.add_space(tokens::S);
        ui.add(
            egui::Label::new(
                RichText::new(body)
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
    });
}

// ---------------------------------------------------------------------------
// 3C. Sub-tab 3: GPU tier guide (auto-highlights this PC's tier)
// ---------------------------------------------------------------------------

fn tier_guide_section(ui: &mut Ui, machine: &Machine, wide: bool) {
    let nvidia = machine.is_nvidia();
    let vram = machine.vram_gb;

    let my_tier = if !nvidia {
        4
    } else if vram <= 9 {
        0
    } else if vram <= 13 {
        1
    } else if vram <= 18 {
        2
    } else {
        3
    };

    let tiers: [(&str, &str, &str, &str, &str); 5] = [
        (
            "6-8 GB NVIDIA (3060 Ti / 3070 / 4060 / 5060)",
            "Series S | 1080p | DLSS Ultra Perf (0.33) | 2x FG (MVFG/FSR3 optional on 30-series) | High textures | 3600 MB budget | 1024 MiB shader heap",
            "~18-28 FPS native -> ~36-56 FPS with 2x FG",
            "Tight VRAM tier: Ultra Performance is recommended (switch to Performance if distant details look soft). Keep stream_budget at 3600 MB, shader heap at 1024 MiB, and FG at 2x. Close browsers and Wallpaper Engine; set pagefile to 24-32 GB on 16 GB RAM.",
            "VRAM sensitive",
        ),
        (
            "10-12 GB NVIDIA (3080 / 4070 / 4070S / 5070)",
            "Series X | 1440p (or 1080p) | DLSS Quality (M/K) | Streamline 2x/4x | Full textures | 2048 MiB shader heap",
            "~18-30 FPS native -> ~45-90 FPS with FG",
            "Balanced sweet spot: launcher sets a 2048 MiB shader heap automatically. Start with 2x for safety, then try 4x if VRAM headroom allows. ReBAR + HAGS help pacing substantially.",
            "Sweet spot",
        ),
        (
            "16 GB NVIDIA (4070 Ti S / 4080 / 5070 Ti / 5080)",
            "Series X | 1440p / 3440x1440 | DLSS Quality (M/K) | Streamline 4x | Full textures | 2048 MiB shader heap",
            "~22-35 FPS native -> ~85-130 FPS with 4x FG",
            "High-end tier: leave stream_budget on Auto or set 4500-5000 MB. Strongly recommend ReBAR in BIOS and Windows HAGS.",
            "High-end",
        ),
        (
            "24-32 GB Flagship NVIDIA (3090 / 4090 / 5090)",
            "Series X | 4K / 5120x1440 | DLAA 1.0 | Streamline 4x | Full textures | 4096 MiB shader heap",
            "~22-38 FPS native (CPU-limited) -> ~90-145 FPS with 4x FG",
            "Max-quality tier: launcher sets a 4096 MiB shader heap automatically. Run 4K / 32:9 + DLAA freely; to raise native FPS further, enable ReBAR in BIOS and use High Performance power plan.",
            "Max quality",
        ),
        (
            "AMD / Intel Discrete GPUs (RX 6000 / 7000 / 9000 / Arc)",
            "Series S 1080p on 8 GB; Series X 1080p/1440p on 12 GB+ | AMD FSR 3.1/4 or Intel XeSS 2.0 | FSR 3 (2x) / MVFG (2x-6x)",
            "~16-32 FPS native -> ~32-90 FPS with FSR 3 / MVFG",
            "Ships with official signed AMD FidelityFX 3.1 and Intel XeSS 2.0.2 runtimes so upscaling and FG work without DLSS. Enabling SAM/ReBAR in BIOS adds +15-30% native FPS.",
            "AMD / Intel",
        ),
    ];

    let draw_tier = |ui: &mut Ui, idx: usize| {
        let (title, cfg, fps, tip, tag) = tiers[idx];
        let is_mine = idx == my_tier;
        let frame_stroke = if is_mine {
            Stroke::new(1.5_f32, theme::accent())
        } else {
            theme::stroke_soft()
        };
        let frame_fill = if is_mine {
            Color32::from_rgba_unmultiplied(theme::accent().r(), theme::accent().g(), theme::accent().b(), 14)
        } else {
            theme::surface_inset()
        };
        egui::Frame::new()
            .fill(frame_fill)
            .stroke(frame_stroke)
            .corner_radius(tokens::radius(tokens::R_CARD))
            .inner_margin(tokens::card_margin())
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(tokens::subtitle(title));
                    if is_mine {
                        badge(ui, "★ Your PC's tier", theme::good());
                    } else {
                        badge(ui, tag, theme::text_muted());
                    }
                });
                ui.add_space(tokens::S);
                ui.label(tokens::body(format!("Recommended: {cfg}")).strong());
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new(format!("Expected: {fps}"))
                        .size(tokens::CAPTION)
                        .color(theme::accent()),
                );
                ui.add_space(tokens::XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Tuning focus: {tip}"))
                            .size(tokens::CAPTION)
                            .color(theme::text_muted()),
                    )
                    .wrap(),
                );
            });
    };

    if wide {
        ui.columns(2, |cols| {
            draw_tier(&mut cols[0], 0);
            cols[0].add_space(tokens::M);
            draw_tier(&mut cols[0], 2);
            cols[0].add_space(tokens::M);
            draw_tier(&mut cols[0], 4);

            draw_tier(&mut cols[1], 1);
            cols[1].add_space(tokens::M);
            draw_tier(&mut cols[1], 3);
        });
    } else {
        for idx in 0..tiers.len() {
            draw_tier(ui, idx);
            ui.add_space(tokens::M);
        }
    }
}

// ---------------------------------------------------------------------------
// 3D. Sub-tab 4: Visual & FPS troubleshooting
// ---------------------------------------------------------------------------

fn troubleshoot_section(app: &mut App, ui: &mut Ui, wide: bool) {
    let items: [(&str, &str, &str, Color32); 14] = [
        (
            "Crash seconds after launch (0x80000003 / shader DB read as zeros)",
            "Anti-cheat / Disk read",
            "Usually caused by Tencent ACE (SGuard / ACE-Guard) or Riot Vanguard.\n\
             Fix: completely exit kernel anti-cheat and reboot Windows before launching.",
            theme::bad(),
        ),
        (
            "Texture pop-in, missing roads, or white trees at high speed",
            "VRAM streaming saturated",
            "VRAM is full so texture streaming falls behind. Fix: 1. Switch console profile to Series S; 2. Lower Texture Detail (Full -> Medium/Low); 3. Set stream_budget to 3600 MB (8 GB sweet spot) in Advanced Settings or F1 -> Memory.",
            theme::warn(),
        ),
        (
            "Dark squares or missing lighting on water",
            "Water lighting",
            "Includes the VODKA v0.7.3 water and shader patches. If using an old cache, verify you are launching the latest bin\\JiangCheVI.exe.",
            theme::good(),
        ),
        (
            "Intermittent device hung (0x887A0006) with hardware RT",
            "Driver & VRAM",
            "Install the latest GPU driver, apply the NVIDIA shader heap in Toolbox -> System (8GB->1024 / 12-16GB->2048 / 24GB+->4096 MiB), and disable Experimental Community GPU Opts to stay on the stable CNF path.",
            theme::warn(),
        ),
        (
            "Brief character jitter when turning fast with mouse + FG (#298)",
            "Known upstream issue",
            "Known upstream behavior when frame generation is paired with rapid mouse turns. Use a controller or temporarily disable FG to avoid it.",
            theme::accent(),
        ),
        (
            "Blurry image, jagged distant edges, or ghosting",
            "Image clarity",
            "Raise DLSS from Performance to Quality, set DLSS model to K, and set Sharpening (NIS) to Soft or Crisp. On >=12 GB VRAM, switch console profile to Series X.",
            theme::accent(),
        ),
        (
            "Low FPS with GPU stuck at 99%",
            "GPU bottleneck",
            "Lower in order: 1. Disable ray tracing; 2. Drop 4K->1440p or 1440p->1080p; 3. Set DLSS to Performance; 4. Enable 2x/4x FG; 5. Switch to Series S.",
            theme::accent(),
        ),
        (
            "GPU usage only 50-70% while FPS is stuck",
            "CPU submit bottleneck",
            "Single-core console translation ceiling (common on 5080/5090). Fix: enable Resizable BAR in BIOS (+20%+ native FPS), use High Performance power plan, enable DLSS 4x FG, and check F2 in-game.",
            theme::accent(),
        ),
        (
            "White world, disappearing buildings, or crash after minutes",
            "Out of VRAM / RAM",
            "1. Lower Texture Detail one step (Full -> High/Medium); 2. Set texture budget to Save VRAM (70%); 3. Limit 8 GB cards to 2x FG or Off; 4. Close browsers and Wallpaper Engine; 5. Set pagefile to 24-32 GB on 16 GB RAM; 6. Press F8/F7 in-game to flush VRAM.",
            theme::warn(),
        ),
        (
            "Severe single-digit stutter on load or camera turns",
            "Shader compilation",
            "Unseen pipelines are compiling on the fly. Run a full precompile on the Shaders page, keep the cache on an SSD, and keep Sampled Texture Residency (SAMPLED_MARKS) off.",
            theme::warn(),
        ),
        (
            "Blocky shadow squares or mosaic artifacts on faces",
            "TAA & upscaler scale",
            "1. Keep built-in TAA on Auto (off with upscaling) or 0 to avoid double-TAA artifacts;\n\
             2. 1080p Ultra Performance renders at only ~368p; raise to Performance or Balanced if shadows look blocky;\n\
             3. If specific NVIDIA drivers still misbehave, set NVIDIA Shadow Shader Replace to Skip in Advanced.",
            theme::good(),
        ),
        (
            "How to enable frame generation on RTX 20/30, AMD, or Intel",
            "Universal FG",
            "Works without RTX 40/50 optical flow: in Settings -> Upscaling & Frame Gen -> Frame Generator Override, select MVFG (2x-6x universal) or AMD FSR 3 (2x), paired with DLSS / FSR / XeSS 2.0.",
            theme::good(),
        ),
        (
            "Black bars or stretched picture on ultrawide monitors",
            "Ultrawide fit",
            "Select your native ultrawide resolution (3440x1440 21:9 or 5120x1440 32:9) in Basic Display -> Output Resolution, and keep Ultrawide Mode on Native Fill.",
            theme::good(),
        ),
        (
            "Chinese IME popup on WASD / trainer F4 does not open",
            "Controls & trainer",
            "• IME popup: verify Force English IME is enabled under Controls;\n• Trainer F4 missing: verify the GHST trainer toggle is on under Mods, mods\\ghst-trainer.dll is not quarantined by antivirus, and fully restart the game.",
            theme::good(),
        ),
    ];

    let draw_item = |ui: &mut Ui, idx: usize| {
        let (symptom, tag, fix, color) = items[idx];
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(symptom).strong());
                badge(ui, tag, color);
            });
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(fix)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
        });
    };

    if wide {
        ui.columns(2, |cols| {
            for idx in (0..items.len()).step_by(2) {
                draw_item(&mut cols[0], idx);
                cols[0].add_space(tokens::S);
            }
            for idx in (1..items.len()).step_by(2) {
                draw_item(&mut cols[1], idx);
                cols[1].add_space(tokens::S);
            }
        });
    } else {
        for idx in 0..items.len() {
            draw_item(ui, idx);
            ui.add_space(tokens::S);
        }
    }

    ui.add_space(tokens::M);
    ui.horizontal_wrapped(|ui| {
        if widgets::secondary_button(ui, true, "Open Launch Settings").clicked() {
            app.settings_open = false;
            app.tab = Tab::Play;
        }
        if widgets::secondary_button(ui, true, "Open Shaders").clicked() {
            app.tab = Tab::Shaders;
        }
        if widgets::secondary_button(ui, true, "Open Toolbox").clicked() {
            app.tab = Tab::Toolbox;
        }
    });
}

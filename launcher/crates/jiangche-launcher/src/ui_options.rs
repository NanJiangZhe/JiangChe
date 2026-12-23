//! Launch Settings page (widescreen layered layout):
//! - Basic Display: common safe options with clear explanations and impact;
//! - Controls / In-Game Menu F1-F3 / System & Files: clean standalone sections;
//! - Advanced & Troubleshooting: experimental and low-level pipeline switches grouped behind a warning banner;
//! - Always-accessible Recommended & Reset actions to restore defaults anytime.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Ui, vec2};

use crate::app::{App, Tab, Verify};

/// Whether this PC offers a GPU upload heap, asked of D3D12 once and kept.
///
/// The query builds a throwaway D3D12 device (a few hundred ms), so it must not run per frame.
/// It is also the only honest answer to "can `VICTORY_HEAP_TWIN` do anything here": the
/// Windows build alone says nothing about Resizable BAR being on in the BIOS, or about the
/// card supporting it at all.
/// Whether this PC offers a GPU upload heap, queried asynchronously off the UI thread
/// so opening Launch Settings can never stall or crash the eframe renderer.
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
        None => Err("Checking D3D12 upload heap support in background...".to_owned()),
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

/// Five Launch Settings sections: common first, advanced/troubleshooting last.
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
            Section::Display => "Basic Display",
            Section::Input => "Controls & Input",
            Section::Overlay => "In-Game Menu F1 / F2 / F3",
            Section::System => "System & Files",
            Section::Performance => "Advanced & Troubleshoot",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Section::Display => {
                "Most players only need this page: console profile, resolution, upscaler, frame gen, textures, and ray tracing with clear recommendations."
            }
            Section::Input => {
                "Auto controller detection, keyboard & mouse controls, English IME lock, vehicle camera auto-center, and hotkeys."
            }
            Section::Overlay => {
                "Two-way sync with the in-game F1 menu (never overwrites your in-game changes), plus the F2 compact FPS/bottleneck bar and F3 full overlay."
            }
            Section::System => {
                "Window behavior after launch, background music, quick links to game/launcher logs, save backups, and shader cache folder."
            }
            Section::Performance => {
                "⚠ These are low-level, experimental, or diagnostic switches. Defaults are balanced; click Recommended above anytime to reset."
            }
        }
    }
}

/// Widescreen Launch Settings page (left 216px category sidebar + right compact strip & cards).
pub fn page(app: &mut App, ui: &mut Ui) {
    let split = ui.available_width() >= 900.0;

    // Smooth fade-in when switching sections (0.16 s).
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

            // Left category & action sidebar rail.
            ui.allocate_ui_with_layout(
                vec2(rail_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(rail_w);
                    settings_sidebar_rail(app, ui);
                },
            );

            // Right main configuration area (compact status strip + grouped cards).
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
            RichText::new("CATEGORIES")
                .size(11.5)
                .strong()
                .color(theme::text_faint()),
        );
        ui.add_space(8.0);
        for section in Section::ALL {
            let active = app.settings_section == section;
            let short_label = match section {
                Section::Display => "Basic Display",
                Section::Input => "Controls & Input",
                Section::Overlay => "Overlay F1-F3",
                Section::System => "System & Files",
                Section::Performance => "Advanced",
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
                // 3px accent vertical indicator bar on the left edge.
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
        if widgets::secondary_button(ui, !busy, "Recommended for PC")
            .on_hover_text("Automatically apply the safest recommended tier for your GPU, VRAM, and RAM")
            .clicked()
        {
            app.apply_recommended_settings();
        }
        ui.add_space(6.0);
        if widgets::secondary_button(ui, !busy, "Reset Defaults")
            .on_hover_text("Reset all launch options and custom overrides to factory defaults")
            .clicked()
        {
            app.reset_launch_options();
        }
        ui.add_space(6.0);
        if widgets::secondary_button(ui, true, "Graphics Advice").clicked() {
            app.tab = Tab::Advice;
        }
    });
}

fn compact_config_strip(app: &App, ui: &mut Ui) {
    let vram_gb = app.vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let adapter = app
        .adapter_name
        .as_deref()
        .unwrap_or("No GPU detected")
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
        tag_badge(ui, &format!("{adapter} | {vram_gb:.1} GB"), theme::text());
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
            tag_badge(ui, "Custom overrides set", theme::warn());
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

/// Legacy call entry point kept for external modules.
#[allow(dead_code)]
pub fn cards(app: &mut App, ui: &mut Ui) {
    page(app, ui);
}

/// Legacy side-drawer entry point (renders the current section in a single column).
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
// Top overview bar + section pills + shared badge/explanation widgets
// ---------------------------------------------------------------------------

fn summary_action_bar(app: &mut App, ui: &mut Ui) {
    let vram_gb = app.vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let adapter = app
        .adapter_name
        .as_deref()
        .unwrap_or("No GPU detected")
        .to_string();
    let readiness = crate::home::folder_readiness(app.settings.game_path().is_some(), &app.verify);
    let busy = app.is_busy();
    let verifying = matches!(app.verify, Verify::Running);
    let play_label = crate::home::play_label(readiness, busy, verifying);
    let has_overrides = !app.settings.overrides.trim().is_empty();

    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("Current Configuration"));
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
                tag_badge(ui, "Custom overrides set", theme::warn());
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
            if widgets::secondary_button(ui, !busy, "Recommended for PC")
                .on_hover_text("Apply the safest recommended tier for your GPU/VRAM/RAM and turn off troubleshooting toggles")
                .clicked()
            {
                app.apply_recommended_settings();
            }
            if widgets::secondary_button(ui, !busy, "Reset Defaults")
                .on_hover_text("Reset all launch options and custom overrides to factory defaults (keeps game folder, saves, and cache path)")
                .clicked()
            {
                app.reset_launch_options();
            }
            if widgets::secondary_button(ui, true, "View Graphics Advice").clicked() {
                app.tab = Tab::Advice;
            }
        });
        if matches!(
            readiness,
            crate::home::Readiness::NeedsFolder | crate::home::Readiness::Problem
        ) {
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new("Tip: select and verify the game folder containing game_scarlett_master.exe to launch.")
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
    // Strip legacy numeric prefixes ("1. ", "2. ", etc.) automatically.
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

/// Standard toggle row: label left-aligned, toggle switch right-aligned.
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

/// Locked toggle row overridden by another setting: label left, locked switch right.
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
// Section 1: Basic Display (common safe settings)
// ---------------------------------------------------------------------------

fn preset_console_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Performance Preset & Console Profile", "Start here", theme::good());
        let options = &mut app.settings.options;

        item_heading(ui, "Performance Preset", "Auto recommended", theme::good());
        let mut choices = Preset::CHOICES.to_vec();
        if !choices.contains(&options.preset) {
            choices.push(options.preset);
        }
        pills(ui, &mut options.preset, &choices, Preset::label);
        explain(ui, options.preset.description());
        explain(
            ui,
            "Keep this on Auto (by GPU) so the launcher assigns a safe VRAM budget and avoids out-of-VRAM crashes.",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "Console Profile", "Biggest quality & FPS impact", theme::accent());
        pills(ui, &mut options.console, &Console::ALL, Console::label);
        explain(
            ui,
            "• Series X: higher fidelity, 1440p/4K support, denser effects (ideal for 12 GB+ GPUs).\n\
             • Series S: starts at 720p internal, cuts VRAM and GPU load sharply (ideal for 8 GB GPUs or higher FPS).",
        );
    });
}

fn display_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Resolution, Ultrawide & Window", "Common", theme::accent());
        let options = &mut app.settings.options;

        item_heading(ui, "Output Resolution", "Higher = sharper & heavier", theme::accent());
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
                ui.label(tokens::caption("16:10 presets: "));
                if widgets::pill(
                    ui,
                    options.custom_width == 1920 && options.custom_height == 1200,
                    "1920x1200 (16:10)",
                ) {
                    options.custom_width = 1920;
                    options.custom_height = 1200;
                }
                if widgets::pill(
                    ui,
                    options.custom_width == 2560 && options.custom_height == 1600,
                    "2560x1600 (16:10)",
                ) {
                    options.custom_width = 2560;
                    options.custom_height = 1600;
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal(|ui| {
                ui.label(tokens::caption("W: "));
                ui.add(egui::DragValue::new(&mut options.custom_width).range(0..=9999));
                ui.label("x");
                ui.label(tokens::caption("H: "));
                ui.add(egui::DragValue::new(&mut options.custom_height).range(0..=9999));
            });
            if !options.custom_valid() {
                explain_warn(
                    ui,
                    "Engine supports 640x360 to 7680x4320; out-of-range sizes fall back to 3840x2160.",
                );
            }
        }
        explain(
            ui,
            "Match your monitor resolution: 1920x1080 is recommended for 8 GB GPUs, 2560x1440 for 12 GB+, and 4K for 24 GB flagships.",
        );

        if options.is_ultrawide() {
            ui.add_space(tokens::M);
            item_heading(ui, "Ultrawide Mode (21:9 / 32:9)", "Ultrawide", theme::accent());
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
                            "Native Fill: renders at {nw}x{nh} to fill the screen with no black bars or stretching (UI pool auto-expanded). Switch to 16:9 Letterbox if any UI looks off."
                        )
                    } else {
                        "Native Fill: outputs at your ultrawide aspect ratio with no black bars or stretching.".to_string()
                    }
                }
                UltrawideMode::Letterbox16x9 => {
                    "16:9 Letterbox: centered 16:9 with side black bars; safest compatibility without stretching.".to_string()
                }
                UltrawideMode::Stretch => {
                    "Stretch: renders 16:9 and stretches horizontally to fill the monitor (slightly wider image).".to_string()
                }
            };
            explain(ui, &hint);
        }

        ui.add_space(tokens::M);
        item_heading(ui, "Window Mode", "Borderless recommended", theme::good());
        pills(ui, &mut options.window, &WindowMode::ALL, WindowMode::label);
        explain(
            ui,
            "Borderless Fullscreen alt-tabs smoothly and works best with trainers and the F1 menu; Windowed is handy for multitasking.",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "HDR (High Dynamic Range)", "Requires Windows HDR", theme::text_muted());
        toggle_row(
            ui,
            "Enable HDR output (renders to monitor peak brightness; enable HDR in Windows Display Settings first)",
            &mut options.hdr,
        );
        explain(
            ui,
            "If Windows HDR (Win+Alt+B) is off, output stays SDR regardless of this toggle.",
        );

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "Remove Yellow Tint (Fuji3510 Daylight 3D LUT)",
            "Native - all GPUs",
            theme::good(),
        );
        toggle_row(
            ui,
            "Enable native Fuji3510 color grade (D3D12 present 16³ 3D LUT + saturation/shadow recovery)",
            &mut options.fuji3510_deyellow,
        );
        explain(
            ui,
            "No ReShade or dxgi.dll override needed. Fully compatible with frame gen and trainers; works on NVIDIA, AMD, and Intel Arc.",
        );

        ui.add_space(tokens::M);
        let xess_fg_active = options.xess_fg_mult >= 2
            || options.frame_generator_override.eq_ignore_ascii_case("xess");
        if xess_fg_active && options.reflex != ReflexMode::Off {
            options.reflex = ReflexMode::Off;
        }
        let low_lat_title = match app.gpu {
            crate::host::GpuVendor::Amd => "Low Latency: AMD Anti-Lag 2 (RDNA built-in)",
            crate::host::GpuVendor::Intel => "Low Latency: Intel XeLL (auto with XeSS FG)",
            _ => "Low Latency: NVIDIA Reflex (synced with F1)",
        };
        let low_lat_badge = if xess_fg_active {
            "Managed by XeSS (XeLL)"
        } else {
            match app.gpu {
                crate::host::GpuVendor::Amd => "On by default - toggle in F1",
                crate::host::GpuVendor::Intel => "Auto with XeSS 3.0",
                _ => "NVIDIA only",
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
                    "XeSS 3.0 FG is active, so AMD Anti-Lag 2 yields to Intel XeLL to prevent conflicting low-latency schedulers."
                } else {
                    "Connected directly to Radeon amdxc64.dll Anti-Lag 2 via vodka-rdna and enabled by default. Toggle anytime in F1."
                },
            );
        } else if app.gpu == crate::host::GpuVendor::Intel {
            explain(
                ui,
                "Intel Arc GPUs automatically activate the bundled libxell.dll (Intel Xe Low Latency) whenever XeSS 3.0 FG is enabled.",
            );
        } else if xess_fg_active {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
                for mode in ReflexMode::ALL {
                    widgets::pill_locked(
                        ui,
                        mode.label(),
                        "XeSS Frame Gen is active and mutually exclusive with NVIDIA Reflex. Turn off XeSS FG below to re-enable.",
                    );
                }
            });
            explain(
                ui,
                "NVIDIA Reflex is locked off while XeSS Frame Gen is active to avoid conflicting low-latency schedulers.",
            );
        } else {
            pills(ui, &mut options.reflex, &ReflexMode::ALL, ReflexMode::label);
            explain(
                ui,
                "Works even without frame generation to shorten render-to-display latency. Boost uses slight extra GPU power to hold higher clocks.",
            );
        }

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "In-Game Menu Language (F1 / F2 / F3)",
            "Synced with F1",
            theme::text_muted(),
        );
        pills(ui, &mut options.ui_language, &UiLanguage::ALL, UiLanguage::label);
        explain(
            ui,
            "Only changes the F1 / F2 / F3 overlay language, not the game itself. Built-in locales are Simplified Chinese and English.",
        );

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("More Display Tweaks (Gamma / TAA / VSync / Stretch / Vignette)")
                .size(tokens::BODY)
                .strong()
                .color(theme::text()),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                let gamma_text = if options.gamma_level < 0 {
                    "Gamma: game default (15 = 2.4)".to_string()
                } else {
                    format!(
                        "Gamma: {} (~{:.2})",
                        options.gamma_level,
                        options.gamma_level as f32 * 0.0533 + 1.6
                    )
                };
                ui.label(tokens::caption(&gamma_text));
                if widgets::pill(ui, options.gamma_level < 0, "Game Default") {
                    options.gamma_level = -1;
                }
                for &(lv, label) in &[(10i8, "10 Dark"), (15, "15 Standard"), (20, "20 Bright"), (25, "25 Very Bright")] {
                    if widgets::pill(ui, options.gamma_level == lv, label) {
                        options.gamma_level = lv;
                    }
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Built-in TAA: "));
                for &(val, label) in &[
                    ("", "Auto (off with upscaling)"),
                    ("0", "Force Off (0 - anti-flicker)"),
                    ("1", "Game Default (1)"),
                    ("2", "Enhanced (2)"),
                ] {
                    if widgets::pill(ui, options.taa_mode == val, label) {
                        options.taa_mode = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "Pick Force Off (0) if you see shimmering or run without upscaling. Clear shader cache once after upgrading if local flashes persist.",
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Alias Pool Sharing (VRAM vs color fringes): "));
                if widgets::pill(ui, !options.disable_alias_share, "Auto (on for 8 GB, off for 12 GB+)") {
                    options.disable_alias_share = false;
                }
                if widgets::pill(ui, options.disable_alias_share, "Disable Sharing (fixes fringes, +~0.8 GB VRAM)") {
                    options.disable_alias_share = true;
                }
            });
            explain(
                ui,
                "Auto enables alias pool sharing on 8 GB GPUs to save VRAM, which can occasionally leave blue/purple/green fringes on water or foliage. Disable sharing (LARP_ALIAS_SHARE=0) to remove them.",
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("VSync Interval (Sync Interval): "));
                for &(val, label) in &[("", "Game Default"), ("1", "1 (Synced)"), ("2", "2 (Half rate)")] {
                    if widgets::pill(ui, options.sync_interval == val, label) {
                        options.sync_interval = val.to_string();
                    }
                }
            });
            ui.add_space(tokens::XS);
            toggle_row(ui, "Stretch image to fill screen (stretch, synced with F1)", &mut options.stretch);
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Post Effect (Vignette): "));
                for &(val, label) in &[("", "Default"), ("on", "On"), ("off", "Off")] {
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
                "⚠ Conflict: Series S + Frame Gen + resolution above 1080p asserts ~15 s after launch. Set resolution to 1920x1080 or switch console profile to Series X.",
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
        card_title_with_badge(ui, "Upscaling & Frame Generation", "Biggest FPS impact", theme::accent());
        let options = &mut app.settings.options;

        // Safety invariant: never enable Smooth Motion on non-NVIDIA; mutually exclusive with DLSS FG.
        if !dlss_upscaling {
            options.smooth_motion = false;
        } else if options.smooth_motion && is_dlss_framegen(options.framegen, dlss_ok, dlss_framegen)
        {
            options.framegen = FrameGen::Off;
        }

        let resolved_fg_now =
            resolve_framegen(options, dlss_upscaling, dlss_framegen, streamline_missing);

        // 1. Upscaler engine (synced two-way with F1).
        item_heading(ui, "Upscaler Engine (synced with F1)", "DLSS / AMD FSR / XeSS", theme::good());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            for kind in UpscalerKind::ALL {
                if kind == UpscalerKind::Dlss && (!dlss_upscaling || streamline_missing) {
                    widgets::pill_locked(
                        ui,
                        kind.label(),
                        "Requires an NVIDIA GPU with Streamline files. On AMD / Intel, choose AMD FSR (3.1/4) or Auto.",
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
                "Missing bin\\nvidia-sdk\\Streamline\\bin\\x64\\sl.interposer.dll: DLSS is unavailable; falling back to AMD FSR.",
            );
        }

        // Upscaler quality mode (shared by DLSS, FSR, and XeSS).
        if effective_upscaler != UpscalerKind::Off {
            ui.add_space(tokens::S);
            ui.label(tokens::caption(match effective_upscaler {
                UpscalerKind::Fsr => "AMD FSR Quality Mode (FSR 3.1 / RX 9000 FSR 4, synced with F1):",
                UpscalerKind::Xess => "Intel XeSS 2.0 Quality Mode (XMX / DP4a, synced with F1):",
                _ => "DLSS Quality Mode (synced with F1):",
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
                    "Native AA (1.0x): renders at output resolution for maximum sharpness at highest GPU cost (Native AA under AMD FSR).",
                );
            } else {
                explain(
                    ui,
                    "Recommended: Performance on 8 GB GPUs, Quality on 12 GB+. Applies to NVIDIA DLSS, AMD FSR, and Intel XeSS.",
                );
            }

            if effective_upscaler == UpscalerKind::Dlss {
                ui.add_space(tokens::S);
                ui.label(tokens::caption("DLSS AI Model (DLSS only, no FPS impact):"));
                pills(ui, &mut options.dlss_preset, &DlssPreset::ALL, DlssPreset::label);
                explain(ui, "Default M (Transformer 4.5) is the newest and most stable; K is the older Transformer preset.");
            }
        } else if forced {
            explain(ui, "Frame generation is enabled; keep upscaling on for the best stability and FPS.");
        }

        // Quick AMD FSR presets.
        ui.add_space(tokens::M);
        item_heading(ui, "AMD FSR Upscaling & FG (All GPUs)", "Bundled FidelityFX DLLs", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            let fsr_sr_and_fg = options.upscaler == UpscalerKind::Fsr
                && options.framegen == FrameGen::Fsr3
                && options.xess_fg_mult == 0;
            if widgets::pill(ui, fsr_sr_and_fg, "AMD FSR + FSR 3 FG (2x)") {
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
            if widgets::pill(ui, fsr_sr_only, "AMD FSR Upscaling Only") {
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
            "Uses the bundled bin\\fsr\\ official AMD FidelityFX libraries; works on AMD, Intel, and NVIDIA GPUs.",
        );

        // Quick Intel XeSS presets.
        ui.add_space(tokens::S);
        item_heading(ui, "Intel XeSS 2.0 Upscaling (All GPUs)", "Bundled XeSS 3.0.2 DLLs", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            let xess_and_xefg = options.upscaler == UpscalerKind::Xess
                && options.xess_fg_mult == 2;
            if widgets::pill(ui, xess_and_xefg, "Intel XeSS + XeSS 3.0 FG (2x)") {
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
            if widgets::pill(ui, xess_and_fg, "Intel XeSS + FSR 3 FG (2x)") {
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
            if widgets::pill(ui, xess_only, "Intel XeSS Upscaling Only") {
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
            "Uses bundled signed Intel libraries in bin\\xess\\: XMX hardware acceleration on Intel Arc, DP4a on AMD / NVIDIA.",
        );

        // 2. Frame generation (mutually exclusive with Smooth Motion / XeSS FG).
        let options = &mut app.settings.options;
        ui.add_space(tokens::M);
        item_heading(ui, "Frame Generation (DLSS / FSR 3)", "Uses ~1.5-2 GB VRAM", theme::warn());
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
                        "DLSS FG is NVIDIA-only. On AMD / Intel, choose FSR 3 FG (2x) or Intel XeSS 3.0 FG below.",
                    );
                } else if streamline_missing && is_dlss_choice {
                    widgets::pill_locked(
                        ui,
                        fg.label(),
                        "Missing Streamline component (sl.interposer.dll); cannot enable DLSS FG.",
                    );
                } else if options.smooth_motion && (is_dlss_choice || auto_would_use_dlss) {
                    widgets::pill_locked(
                        ui,
                        fg.label(),
                        "NVIDIA Smooth Motion is active; DLSS FG is locked off. Disable Smooth Motion below to re-enable.",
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

        // Standalone Intel XeSS 3.0 FG + XeLL row.
        ui.add_space(tokens::M);
        item_heading(
            ui,
            "Intel XeSS 3.0 Frame Gen + XeLL",
            if options.xess_fg_mult >= 2 {
                "Active - Reflex off"
            } else {
                "All GPUs - Intel Arc rec."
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
                (0u8, "Off"),
                (2u8, "XeSS 2x + XeLL (Rec.)"),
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
            "2x/3x/4x XeSS FG on all GPUs: RTX 20/30/40/50 use built-in dlssg_sm86 v0.4.3 (Engine=XeSS); Intel Arc / AMD use bundled bin\\xess\\libxess_fg.dll + libxell.dll. Mutually exclusive with DLSS/FSR FG above.",
        );

        let dlss_fg_active = is_dlss_framegen(options.framegen, dlss_ok, dlss_framegen);
        let resolved_fg =
            resolve_framegen(options, dlss_upscaling, dlss_framegen, streamline_missing);

        if !dlss_upscaling {
            if resolved_fg == FrameGen::Fsr3 {
                explain(
                    ui,
                    "Active: AMD / Intel PC FidelityFX Frame Gen (2x, bundled signed DLLs, synced with F1). RX 9000 owners can try experimental PC FSR 4 under Advanced.",
                );
            } else {
                explain(
                    ui,
                    "Frame gen is off. AMD / Intel GPUs can select FSR 3 FG (2x) above to enable official FidelityFX frame generation.",
                );
            }
        } else if options.smooth_motion {
            explain(
                ui,
                "NVIDIA Smooth Motion driver FG is active: DLSS FG above is locked off to prevent double frame generation.",
            );
        } else {
            explain(ui, options.framegen.description());
            if options.framegen != FrameGen::Off {
                explain(
                    ui,
                    "Inserts AI-generated frames between rendered frames for smoother motion. Costs ~1.5-2 GB VRAM and slight input latency; base FPS below ~15 may show artifacts.",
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
            if !multiplier_fits_card(app.vram_bytes, options.framegen) {
                explain_warn(
                    ui,
                    "Warning: 8 GB (or smaller) cards have stalled and hit 0x887A0007 device-hung with 3x/4x FG. Still honoring your selection -- drop back to 2x or Off if it hangs.",
                );
            }
        }

        if effective_upscaler == UpscalerKind::Off && resolved_fg != FrameGen::Off {
            explain_warn(
                ui,
                "Tip: frame generation relies on motion vectors from an upscaler (DLSS / FSR / XeSS). Set Upscaler Engine above to Auto or your GPU vendor.",
            );
        }

        // 3. NVIDIA Smooth Motion (mutually exclusive with DLSS FG).
        ui.add_space(tokens::M);
        item_heading(ui, "NVIDIA Smooth Motion (Driver FG)", "Exclusive with DLSS FG", theme::accent());
        if !dlss_upscaling {
            toggle_row_locked(
                ui,
                "NVIDIA Smooth Motion driver frame generation (NVIDIA only)",
                "Provided by the NVIDIA driver; AMD / Intel GPUs should use FSR 3 FG (2x) above.",
            );
        } else if dlss_fg_active {
            options.smooth_motion = false;
            toggle_row_locked(
                ui,
                "NVIDIA Smooth Motion driver frame generation (locked while DLSS FG is active)",
                "DLSS FG is enabled; set Frame Generation above to Off to re-enable Smooth Motion.",
            );
        } else {
            let was_on = options.smooth_motion;
            toggle_row(
                ui,
                "Enable NVIDIA Smooth Motion 2x driver FG (locks out DLSS FG)",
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
                "2x driver-level frame generation (mutually exclusive with in-game DLSS FG).",
            );
        }

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("More Frame Gen & Motion Blur Tweaks (Backend / Override / Scale / Blur)")
                .size(tokens::BODY)
                .strong()
                .color(theme::text()),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(tokens::XS);
            item_heading(ui, "Frame Generation Backend (synced with F1)", "Auto default", theme::accent());
            pills(
                ui,
                &mut options.fg_backend,
                &crate::options::FgBackend::ALL,
                crate::options::FgBackend::label,
            );
            explain(
                ui,
                "Auto uses Streamline (Darner style). Switch to NGX Native to troubleshoot driver-specific issues.",
            );

            ui.add_space(tokens::M);
            item_heading(ui, "Frame Generator Override (F1 frame_generator)", "DLSS / FSR / XeSS", theme::accent());
            ui.horizontal_wrapped(|ui| {
                for &(val, label) in &[
                    ("", "Auto (follow above)"),
                    ("dlss", "DLSS FG"),
                    ("fsr", "AMD FSR 3 FG"),
                    ("xess", "Intel XeSS 3.0 + XeLL (restart req.)"),
                ] {
                    if widgets::pill(ui, options.frame_generator_override == val, label) {
                        options.frame_generator_override = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "RTX 40/50 recommend DLSS FG; RTX 20/30, AMD, and Intel can choose AMD FSR 3 (2x) or Intel XeSS (requires game restart).",
            );

            ui.add_space(tokens::M);
            item_heading(ui, "Native Render Scale (F1 scaling_mode)", "When upscaler is off", theme::text_muted());
            ui.horizontal_wrapped(|ui| {
                for &(val, label) in &[
                    ("", "Game Default"),
                    ("1/2", "1/2"),
                    ("2/3", "2/3"),
                    ("3/4", "3/4"),
                    ("4/5", "4/5"),
                    ("5/6", "5/6"),
                    ("7/8", "7/8"),
                    ("9/10", "9/10"),
                    ("1/1", "1/1 Native"),
                ] {
                    if widgets::pill(ui, options.scaling_mode == val, label) {
                        options.scaling_mode = val.to_string();
                    }
                }
            });

            ui.add_space(tokens::M);
            item_heading(ui, "Motion Blur (synced with F1)", "Preference", theme::accent());
            pills(
                ui,
                &mut options.motion_blur,
                &crate::options::MotionBlur::ALL,
                crate::options::MotionBlur::label,
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Blur Limit: "));
                for &(val, label) in &[("", "Default (16)"), ("4", "4"), ("8", "8"), ("12", "12"), ("16", "16"), ("24", "24"), ("32", "32")] {
                    if widgets::pill(ui, options.motion_blur_limit == val, label) {
                        options.motion_blur_limit = val.to_string();
                    }
                }
            });
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Blur Scale: "));
                for &(val, label) in &[("", "Default (1)"), ("0.25", "0.25"), ("0.5", "0.5"), ("0.75", "0.75"), ("1", "1.0"), ("1.5", "1.5"), ("2", "2.0")] {
                    if widgets::pill(ui, options.motion_blur_scale == val, label) {
                        options.motion_blur_scale = val.to_string();
                    }
                }
            });
            explain(
                ui,
                "Set Off if motion blur feels distracting or produces ghosting with frame generation.",
            );
        });

        // 4. MFG Unlocker toggle.
        ui.add_space(tokens::M);
        let mfg_active = options
            .mfg_mode
            .resolve(resolved_fg, dlss_upscaling, dlss_framegen, dlss_mfg);
        let (mfg_badge, mfg_color) = if !dlss_upscaling {
            ("NVIDIA only", theme::text_muted())
        } else if mfg_active {
            ("MFG will load", theme::good())
        } else {
            ("MFG off", theme::text_muted())
        };
        item_heading(ui, "MFG Unlocker (MFGUnlocker)", mfg_badge, mfg_color);
        if !dlss_upscaling {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
                for mode in MfgMode::ALL {
                    widgets::pill_locked(
                        ui,
                        mode.label(),
                        "MFG Unlocker is only for NVIDIA RTX 20 / 30 / 40 DLSS FG and never loads on AMD / Intel GPUs.",
                    );
                }
            });
            explain(ui, "Never loads on non-NVIDIA GPUs.");
        } else {
            pills(ui, &mut options.mfg_mode, &MfgMode::ALL, MfgMode::label);
            let card_rule = if dlss_mfg {
                "RTX 50 detected: native 2x/3x/4x support, so Auto leaves MFG off (no third-party hook)."
            } else if dlss_framegen {
                "RTX 40 detected: Auto leaves MFG off at 2x (native) and turns it on for 3x/4x."
            } else {
                "RTX 20/30 detected (no native optical flow): Auto enables MFG for 2x/3x/4x DLSS FG."
            };
            explain(ui, card_rule);
            explain(ui, options.mfg_mode.description());
            if options.mfg_mode == MfgMode::Off && !dlss_framegen && dlss_fg_active {
                explain_warn(
                    ui,
                    "⚠ MFG is forced Off on an RTX 20/30 GPU: DLSS FG will not produce frames without MFG. Switch back to Auto.",
                );
            }
        }

        // 5. FPS cap.
        ui.add_space(tokens::M);
        item_heading(ui, "FPS Cap", "Unlimited recommended", theme::good());
        pills(ui, &mut options.fps_cap, &FpsCap::ALL, FpsCap::label);
        explain(
            ui,
            "Cap at 60 for steadier pacing when frame times swing; keep Unlimited for lowest latency; 30 matches original console cadence.",
        );

        // 6. JiangChe Turbo & Experimental Community GPU Opts.
        ui.add_space(tokens::M);
        item_heading(ui, "JiangChe Turbo (synced with F1)", "CPU recording speedup", theme::accent());
        toggle_row(
            ui,
            "Enable JiangChe Turbo (1024-shard descriptor locks + per-thread texture cache + command-list memoization; next launch)",
            &mut options.turbo_mode,
        );
        explain(
            ui,
            "Bundles 3 engine v1.2.3 CPU hot-path recording optimizations into one switch to cut lock contention in dense areas. Disable anytime to revert cleanly.",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "Experimental Community GPU Opts (F1)", "Off = CNF stable", theme::text_muted());
        toggle_row(
            ui,
            "Enable wide global copy barriers and 5 experimental GPU optimizations (next launch)",
            &mut options.community_perf_opts,
        );
        explain(
            ui,
            "Off (recommended): uses official stable CNF barriers and defaults for steadier lows. On: enables 5 experimental CPU-side GPU optimizations (heap cache, copy batching, view mirror, list reuse, non-blocking release).",
        );
    });
}

fn basic_texture_sharpen_card(app: &mut App, ui: &mut Ui) {
    let vram = app.vram_bytes;
    let vram_gb = vram as f64 / (1024.0 * 1024.0 * 1024.0);

    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Textures, Ray Tracing & Sharpening", "VRAM & FPS", theme::accent());

        // 3-tier ray tracing selector (prompts confirmation because affected pipelines recompile).
        let rt_tier = app.settings.rt_tier.min(2);
        item_heading(
            ui,
            "Ray Tracing Tier (3 options)",
            crate::larp_direct::rt_tier_short_label(rt_tier),
            match rt_tier {
                1 => theme::accent(),
                2 => theme::warn(),
                _ => theme::good(),
            },
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            if widgets::pill(ui, rt_tier == 0, "Route A (no heavy RT shadows - rec.)")
                && rt_tier != 0
            {
                app.rt_confirm_pending = Some(0);
            }
            if widgets::pill(ui, rt_tier == 1, "Full RT (10 GB+ rec.)") && rt_tier != 1 {
                app.rt_confirm_pending = Some(1);
            }
            if widgets::pill(ui, rt_tier == 2, "RT Off (+40-80% FPS)")
                && rt_tier != 2
            {
                app.rt_confirm_pending = Some(2);
            }
        });
        explain(
            ui,
            "• Route A (balanced): skips 31 heavy RT shadow passes while keeping reflections and bright indoor RTGI;\n\
             • Full RT (10 GB+): full original ray tracing lighting;\n\
             • RT Off (high FPS): removes RTGI/reflections/BVH (~1.5 GB VRAM saved) with automatic indoor fill lighting.",
        );
        ui.add_space(tokens::S);

        let options = &mut app.settings.options;

        item_heading(
            ui,
            "DLSS Ray Reconstruction (synced with F1)",
            if options.dlss_rr {
                "On - RTX only"
            } else {
                "Off - careful on 8 GB"
            },
            if options.dlss_rr {
                theme::accent()
            } else {
                theme::text_muted()
            },
        );
        toggle_row(
            ui,
            "Enable DLSS Ray Reconstruction denoiser (replaces stock RT denoiser to cut reflection noise/flicker)",
            &mut options.dlss_rr,
        );
        explain(
            ui,
            "Applies only to NVIDIA RTX GPUs with RT + DLSS enabled. Recommended on 12 GB+; leave off on 8 GB with frame gen.",
        );
        ui.add_space(tokens::S);
        let is_nvidia = app.gpu == crate::host::GpuVendor::Nvidia;
        let dlss_active = is_nvidia
            && options.dlss_mode != DlssMode::Off
            && matches!(options.upscaler, UpscalerKind::Dlss | UpscalerKind::Auto);
        let raw_reflections_ready = dlss_active && options.dlss_rr;
        if !raw_reflections_ready && options.raw_reflections {
            options.raw_reflections = false;
        }
        item_heading(
            ui,
            "Raw Ray-Traced Reflections (synced with F1)",
            if !raw_reflections_ready {
                "Requires DLSS + RR"
            } else if options.raw_reflections {
                "On - DLSS RR denoise"
            } else {
                "Off by default"
            },
            if !raw_reflections_ready {
                theme::warn()
            } else if options.raw_reflections {
                theme::good()
            } else {
                theme::text_muted()
            },
        );
        ui.add_enabled_ui(raw_reflections_ready, |ui| {
            toggle_row(
                ui,
                "Enable Raw Reflections (skip stock reflection blur, denoise via DLSS RR)",
                &mut options.raw_reflections,
            );
        });
        if !is_nvidia {
            explain_warn(
                ui,
                "Unavailable: Raw Reflections require an NVIDIA RTX GPU with DLSS Super Resolution + Ray Reconstruction.",
            );
        } else if !dlss_active {
            explain_warn(
                ui,
                "Unavailable: enable NVIDIA DLSS Super Resolution and Ray Reconstruction above first.",
            );
        } else if !options.dlss_rr {
            explain_warn(
                ui,
                "Unavailable: enable DLSS Ray Reconstruction above first.",
            );
        }
        explain(
            ui,
            "Bypasses stock reflection blur so DLSS RR denoises raw RT reflections for sharper water and glass (~1.6 FPS, +201 MB VRAM on RTX 3070 1440p; falls back safely if a pass fails).",
        );
        if options.dlss_rr && rt_tier == 2 {
            explain_warn(
                ui,
                "Tip: ray tracing is currently Off, so Ray Reconstruction has no effect until you switch to Route A or Full RT.",
            );
        } else if options.dlss_rr && vram > 0 && vram <= EIGHT_GB_VRAM_CEIL {
            explain_warn(
                ui,
                "Tip: on <=8 GB GPUs, Ray Reconstruction + Frame Gen can saturate VRAM and stutter. Turn it off if FPS drops.",
            );
        }
        ui.add_space(tokens::S);

        item_heading(ui, "Smart RT Distance Pruning (TLAS Prune)", "v4.2.0 FPS boost", theme::good());
        pills(
            ui,
            &mut options.rt_tlas_prune,
            &crate::options::RtTlasPrune::ALL,
            crate::options::RtTlasPrune::label,
        );
        explain(
            ui,
            "Active when RT is on: prunes distant RT instances beyond 220m/140m on GPU while keeping near/mid shadows, RTGI, and reflections intact.",
        );

        ui.add_space(tokens::S);
        item_heading(ui, "Performance Tweaks", "Steady FPS", theme::good());
        toggle_row(
            ui,
            "Half-rate volumetric clouds & fluids (updates 3D density every other frame; virtually identical visuals)",
            &mut options.volumetrics_half_rate,
        );
        ui.add_space(tokens::M);

        item_heading(ui, "Texture Detail (F1 synced - no recompile)", "8 GB rec.: -1 Level", theme::warn());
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
                "Detected VRAM {vram_gb:.1} GB -> active: {}. Lowering prevents VRAM exhaustion without recompiling shaders.",
                options.texture_detail.resolved_label(vram),
            ),
        );

        ui.add_space(tokens::M);
        item_heading(
            ui,
            "Anisotropic Filtering 16x (LARP_ANISO_16)",
            if options.aniso_16 {
                "On - forced 16x"
            } else {
                "Off - prevents shimmer"
            },
            if options.aniso_16 {
                theme::accent()
            } else {
                theme::text_muted()
            },
        );
        toggle_row(
            ui,
            "Force 16x anisotropic filtering (sharper roads and oblique textures; next launch)",
            &mut options.aniso_16,
        );
        explain(
            ui,
            "Off (recommended): uses game default filtering to avoid moire shimmer on fabrics; On forces all anisotropic samplers to 16x.",
        );

        ui.add_space(tokens::M);
        item_heading(ui, "Upscaler Sharpening (synced with F1)", "Virtually free", theme::good());
        pills(ui, &mut options.sharpen, &Sharpen::ALL, Sharpen::label);
        explain(
            ui,
            match options.sharpen {
                Sharpen::Off => "Off (0): untouched output, best for native 1440p/4K or DLAA.",
                Sharpen::Soft => "Soft (0.3): gentle crispness without halos (matches F1 0.3).",
                Sharpen::Crisp => "Crisp (0.7): recommended for 720p / Performance upscaling (matches F1 0.7).",
                Sharpen::Max => "Strong (1.0): very hard edges; may accentuate noise on foliage/fences (matches F1 1.0).",
            },
        );
        explain(
            ui,
            "Uses NIS edge sharpening only (avoids amplifying texture grain like CAS at low internal scales).",
        );
    });
}

fn basic_lighting_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Lighting & Ray Tracing (synced with F1)", "Heavy GPU load", theme::warn());
        let options = &mut app.settings.options;

        // Single 3-way RT selector keeps rt_mode and legacy raytracing bool synchronized.
        item_heading(ui, "Ray Tracing Mode", "Off = smoothest", theme::warn());
        let mut rt = options.effective_rt();
        pills(ui, &mut rt, &RtMode::ALL, RtMode::label);
        options.rt_mode = rt;
        options.raytracing = rt == RtMode::Hardware;

        match rt {
            RtMode::Off => {
                explain(
                    ui,
                    "Off (recommended): uses the indirect-light stand-in below for similar look at nearly zero cost.",
                );
            }
            RtMode::Software => {
                explain_warn(
                    ui,
                    "⚠ Software RT (BVH): computes RT in shaders with heavy FPS and VRAM cost. Switch back to Off if too slow.",
                );
            }
            RtMode::Hardware => {
                explain_warn(
                    ui,
                    "⚠ Hardware RT (DXR 1.1, experimental): requires RTX 20+. Real indoor bounce light and water reflections, but recompiles shaders and uses much more VRAM (12 GB+ rec.).",
                );
            }
        }

        ui.add_space(tokens::S);
        item_heading(ui, "Smart RT Distance Pruning (TLAS Prune)", "RT speedup", theme::good());
        pills(
            ui,
            &mut options.rt_tlas_prune,
            &crate::options::RtTlasPrune::ALL,
            crate::options::RtTlasPrune::label,
        );
        explain(
            ui,
            "Prunes distant RT instances beyond 220m/140m on GPU while keeping near/mid shadows, RTGI, and reflections intact.",
        );

        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "Async compute queue (LARP_ASYNC_COMPUTE: +5-12% FPS on supported drivers)",
            &mut options.async_compute,
        );
        toggle_row(
            ui,
            "Half-rate volumetric clouds & fluids (updates 3D density every other frame)",
            &mut options.volumetrics_half_rate,
        );

        ui.add_space(tokens::M);
        if rt != RtMode::Off {
            toggle_row_locked(
                ui,
                "Indirect-light stand-in (managed by ray tracing)",
                "Handled automatically while software or hardware RT is enabled; restores your selection when RT is turned off.",
            );
        } else {
            item_heading(ui, "Indirect-Light Stand-In", "Keep On", theme::good());
            toggle_row(
                ui,
                "Enable indirect-light stand-in (prevents pitch-black interiors and shadows)",
                &mut options.ambient,
            );
            if options.ambient {
                ui.add_space(tokens::S);
                item_heading(ui, "Indoor Anti-Darkening (#305)", "Prevents dark rooms", theme::accent());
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
                    "Strongly recommended when RT is off; turning this off leaves interiors and shadows very dark.",
                );
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Section 2: Controls & Input
// ---------------------------------------------------------------------------

fn keyboard_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Controls", "Controller / KBM", theme::good());
        match app.pad.as_deref() {
            Some(pad) => {
                ui.label(tokens::body(format!("Controller detected ({pad})")).color(theme::good()));
            }
            None => {
                ui.label(tokens::body("No XInput controller detected").color(theme::text_muted()));
                explain(
                    ui,
                    "Supports Xbox (XInput) and wired/Bluetooth PS5 DualSense / PS4 controllers natively (no DS4Windows needed).",
                );
            }
        }
        ui.add_space(tokens::M);

        item_heading(ui, "Input Device Hint (synced with F1)", "Auto recommended", theme::good());
        pills(
            ui,
            &mut app.settings.options.controls_mode,
            &ControlsMode::ALL,
            ControlsMode::label,
        );
        explain(ui, app.settings.options.controls_mode.hint());
        ui.add_space(tokens::M);

        item_heading(ui, "Native 1:1 KBM & Custom Bindings", "TrueKeys support", theme::accent());
        toggle_row(
            ui,
            "Enable TKC action-level mouse & keyboard (off by default; disables F1 rebinding, uses F9 menu)",
            &mut app.settings.options.tkc_controls,
        );
        explain(
            ui,
            "Injects mods\\tkc-controls.dll directly into native action tables (separate on-foot/vehicle/aircraft bindings). Coexists with controllers on Auto; disabled in controller-only modes.",
        );
        ui.add_space(tokens::S);
        if app.settings.options.tkc_controls {
            explain_warn(
                ui,
                "TKC is active: engine built-in KBM is disabled (LARP_MNK=0). F1 rebinding and bindings.ini do not apply; press F9 in-game or edit bin\\truekeys.ini.",
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                if widgets::pill(ui, false, "Open truekeys.ini") {
                    if let Some(root) = crate::picker::launcher_dir() {
                        let file = root.join("bin").join("truekeys.ini");
                        if file.is_file() {
                            crate::app_update::open_url(&file.display().to_string());
                        } else {
                            app.notice = Some(format!("Not found: {}", file.display()));
                        }
                    }
                }
            });
        } else {
            let bindings_ini = app
                .effective_data_dir()
                .map(|d| d.join("7952987A").join("bindings.ini").display().to_string())
                .unwrap_or_else(|| "data\\7952987A\\bindings.ini".into());
            explain(
                ui,
                &format!(
                    "Using native VODKA KBM (single unified keymap): rebind live in F1 -> Controls or edit the active file directly: {bindings_ini}"
                ),
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                if widgets::pill(ui, false, "Open bindings.ini") {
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
                            app.notice = Some(format!("Not found: {}", file.display()));
                        }
                    }
                }
                if widgets::pill(ui, false, "Reset Default Keybinds") {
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
                                    "Reset to default PC keybinds (Space jump / Shift sprint / Ctrl crouch / R reload / F vehicle / E interact)."
                                        .to_string(),
                                );
                            }
                            Err(e) => {
                                app.notice = Some(format!("Failed to reset keybinds: {e}"));
                            }
                        }
                    }
                }
            });
        }
        ui.add_space(tokens::M);

        item_heading(ui, "Comfort & Feel (synced with F1)", "Recommended defaults", theme::good());
        toggle_row(
            ui,
            "Force English IME on launch (prevents IME candidate popups while pressing WASD)",
            &mut app.settings.options.ime_english,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "Auto-center vehicle camera (recenters behind car when you stop moving the camera)",
            &mut app.settings.options.vehicle_auto_center,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "First-person camera (experimental - toggle F7; press V or enter/exit vehicle if invisible)",
            &mut app.settings.options.first_person,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "DualSense adaptive triggers (resistance on wired/Bluetooth PS5 controller)",
            &mut app.settings.options.ds_triggers,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense trigger strength: "));
            for &(val, label) in &[
                ("", "Default"),
                ("strong", "Strong"),
                ("medium", "Medium"),
                ("weak", "Weak"),
                ("off", "Off"),
            ] {
                if widgets::pill(ui, app.settings.options.ds_trigger_strength == val, label) {
                    app.settings.options.ds_trigger_strength = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense lightbar: "));
            for &(val, label) in &[
                ("", "Default"),
                ("dynamic", "Dynamic"),
                ("off", "Off"),
                ("blue", "Blue"),
                ("red", "Red"),
                ("amber", "Amber"),
                ("magenta", "Magenta"),
                ("white", "White"),
            ] {
                if widgets::pill(ui, app.settings.options.ds_lightbar == val, label) {
                    app.settings.options.ds_lightbar = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("DualSense haptics: "));
            for &(val, label) in &[("", "Default"), ("auto", "Auto"), ("1", "On"), ("0", "Off")] {
                if widgets::pill(ui, app.settings.options.ds_haptics == val, label) {
                    app.settings.options.ds_haptics = val.to_string();
                }
            }
            ui.add_space(tokens::S);
            ui.label(tokens::caption("Gain: "));
            for &(val, label) in &[
                ("", "Default"),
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
            ui.label(tokens::caption("Mouse look sensitivity: "));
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
        item_heading(ui, "ADS Sensitivity (synced with F1)", "Aiming precision", theme::accent());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(6.0, 6.0);
            for (pct, label) in [
                (30, "0.3"),
                (50, "0.5"),
                (65, "0.65"),
                (80, "0.8"),
                (100, "1.0 (Sync)"),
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
            "Keyboard driving (WASD steers vehicles; off uses mouse buttons)",
            &mut app.settings.options.keyboard_driving,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "Unarmed left-click melee (left-click punches when unarmed; guns unaffected)",
            &mut app.settings.options.lmb_melee,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "Mouse flight steering (direct pitch/roll control in aircraft)",
            &mut app.settings.options.flight_mouse,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "Invert mouse Y axis",
            &mut app.settings.options.mouse_invert_y,
        );
        ui.add_space(tokens::XS);
        toggle_row(
            ui,
            "Invert mouse scroll wheel (weapon/radio cycle direction)",
            &mut app.settings.options.wheel_invert,
        );
        ui.add_space(tokens::M);
        explain(
            ui,
            "In-game hotkeys: F1 Settings Menu | F2 Bottleneck Advisor | F3 Perf Overlay | F4 Trainer | F8 Flush VRAM | Enter/Space confirm, Backspace back, Esc pause.",
        );
    });
}

// ---------------------------------------------------------------------------
// Section 3: In-Game Menu F1 / F2 / F3
// ---------------------------------------------------------------------------

fn f1_sync_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "F1 / F2 / F3 Two-Way Sync", "Automatic", theme::good());
        let data_ini_dir = app
            .effective_data_dir()
            .map(|d| d.join("7952987A").display().to_string())
            .unwrap_or_else(|| "data\\7952987A".to_string());
        explain(
            ui,
            &format!(
                "• Launcher -> Game: changes here sync automatically to {data_ini_dir}\\settings.ini and menu_style.ini.\n\
                 • Game -> Launcher: changes saved in F1 / F2 / F3 are imported back automatically when the game exits."
            ),
        );
        ui.add_space(tokens::M);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "Read from F1 Now") {
                app.sync_from_darner_now();
            }
            if widgets::pill(ui, false, "Write to F1 Files") {
                app.sync_to_darner(true);
            }
            if widgets::pill(ui, false, "Open settings.ini") {
                if let Some(dir) = app.effective_data_dir() {
                    let path = dir.join("7952987A").join("settings.ini");
                    if path.is_file() {
                        crate::app_update::open_url(&path.display().to_string());
                    } else {
                        app.notice = Some(format!("Not yet created: {}", path.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "Open menu_style.ini") {
                if let Some(dir) = app.effective_data_dir() {
                    let path = dir.join("7952987A").join("menu_style.ini");
                    if path.is_file() {
                        crate::app_update::open_url(&path.display().to_string());
                    } else {
                        app.notice = Some(format!("Not yet created: {}", path.display()));
                    }
                }
            }
        });
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        item_heading(ui, "F1 Menu Appearance (synced with F1)", "Live", theme::accent());
        let options = &mut app.settings.options;
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Menu style: "));
            if widgets::pill(ui, !options.menu_style_classic, "Darner Modern (default)") {
                options.menu_style_classic = false;
            }
            if widgets::pill(ui, options.menu_style_classic, "Classic Text Panel") {
                options.menu_style_classic = true;
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Menu background opacity: "));
            for &pct in &[0u8, 10, 20, 30, 40, 50, 60, 70, 80] {
                if widgets::pill(ui, options.menu_see_pct == pct, &format!("{pct}%")) {
                    options.menu_see_pct = pct;
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Menu text size: "));
            for &(val, label) in &[("", "Standard"), ("medium", "Medium"), ("large", "Large"), ("xlarge", "X-Large")] {
                if widgets::pill(ui, options.menu_text_size == val, label) {
                    options.menu_text_size = val.to_string();
                }
            }
        });
    });
}

fn f2_f3_overlay_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "FPS Line, F2 Advisor & F3 Overlay", "Toggle anytime", theme::accent());
        let options = &mut app.settings.options;

        toggle_row(
            ui,
            "Bottleneck advisor (F2: shows live GPU / CPU / VRAM / shader-compile limits)",
            &mut options.advisor,
        );

        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "Open detailed performance panel on launch (F3 toggles live in-game)",
            &mut options.panel,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("F3 overlay mode (synced with F1): "));
            for &(val, label) in &[("0", "Off"), ("mini", "Mini FPS bar"), ("1", "Full panel")] {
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
            ui.label(tokens::caption("Panel corner: "));
            for &(val, label) in &[
                ("", "Default"),
                ("top-left", "Top Left"),
                ("top-right", "Top Right"),
                ("bottom-left", "Bottom Left"),
                ("bottom-right", "Bottom Right"),
            ] {
                if widgets::pill(ui, options.panel_corner == val, label) {
                    options.panel_corner = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Panel scale: "));
            for &(val, label) in &[
                ("", "Default"),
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
            ui.label(tokens::caption("Panel opacity: "));
            for &pct in &[0u8, 25, 50, 75, 100] {
                if widgets::pill(ui, options.panel_opacity == pct, &format!("{pct}%")) {
                    options.panel_opacity = pct;
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Panel theme: "));
            for &(val, label) in &[
                ("", "Default"),
                ("black", "Black"),
                ("graphite", "Graphite"),
                ("navy", "Navy"),
                ("midnight", "Midnight"),
                ("plum", "Plum"),
                ("violet", "Violet"),
                ("forest", "Forest"),
                ("petrol", "Petrol"),
                ("wine", "Wine"),
                ("brown", "Brown"),
            ] {
                if widgets::pill(ui, options.panel_color == val, label) {
                    options.panel_color = val.to_string();
                }
            }
        });
        ui.add_space(tokens::XS);
        toggle_row(ui, "Show detailed metrics in mini bar (panel_small_detail)", &mut options.panel_small_detail);
        ui.add_space(tokens::S);
        ui.label(tokens::caption("F3 panel sections (display only, zero quality impact):"));
        ui.add_space(tokens::XS);
        toggle_row(ui, "FPS & frame time (FPS)", &mut options.panel_fps);
        toggle_row(ui, "Console mode & build (Game)", &mut options.panel_game);
        toggle_row(ui, "Resolution / DLSS / RT (Picture)", &mut options.panel_picture);
        toggle_row(ui, "GPU time & draw calls (GPU)", &mut options.panel_gpu);
        toggle_row(ui, "Game RAM & VRAM (Memory)", &mut options.panel_memory);
        toggle_row(ui, "CPU usage & free RAM (CPU)", &mut options.panel_cpu);
        toggle_row(ui, "Hardware overview (Specs)", &mut options.panel_specs);
        toggle_row(ui, "2-minute FPS trend graphs (Graphs)", &mut options.panel_graphs);
        toggle_row(ui, "Show overlay self-cost (Cost)", &mut options.panel_cost);
    });
}

// ---------------------------------------------------------------------------
// Section 4: System & Files
// ---------------------------------------------------------------------------

fn window_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title(ui, "Launcher Window Behavior");
        toggle_row(
            ui,
            "Minimize launcher to taskbar after game starts",
            &mut app.settings.minimize_on_launch,
        );
        if !app.settings.minimize_on_launch {
            ui.add_space(tokens::XS);
            toggle_row(
                ui,
                "Keep launcher open after game starts (do not auto-exit)",
                &mut app.settings.keep_open_after_launch,
            );
        }
        explain(
            ui,
            "When minimized, music pauses while the game runs; on exit, the launcher restores and reads back F1/F2/F3 changes.",
        );
        ui.add_space(tokens::M);
        item_heading(ui, "LiuLi Liquid Glass Theme", "Live - upper controls only", theme::brand());
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Accent palette: "));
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
            ui.label(tokens::caption("Glass strength: "));
            for &(label, val) in &[("Soft (55%)", 0.55_f32), ("Standard (78%)", 0.78_f32), ("Strong (92%)", 0.92_f32)] {
                let active = (app.settings.glass_opacity - val).abs() < 0.05;
                if widgets::pill(ui, active, label) {
                    app.settings.glass_opacity = val;
                    crate::theme::set_glass_opacity(val);
                }
            }
        });
        ui.add_space(tokens::XS);
        ui.horizontal(|ui| {
            ui.label(tokens::caption("Fine-tune opacity"));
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
            "Liquid glass styling inspired by LiuLi: soft ambient glow behind the window, translucent glass on floating bars/primary buttons/toggles, crisp matte cards for readable text.",
        );
    });
}

fn paths_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Logs & Config Files (auto-located)", "For bug reports", theme::accent());
        explain(
            ui,
            "When reporting crashes or startup issues, click the log buttons below to jump straight to the latest logs.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "Open Game Logs") {
                app.open_game_log_dir();
            }
            if widgets::pill(ui, false, "Open Launcher Logs") {
                app.open_launcher_log_dir();
            }
            if app.settings.options.tkc_controls {
                if widgets::pill(ui, false, "Open truekeys.ini") {
                    if let Some(root) = crate::picker::launcher_dir() {
                        let file = root.join("bin").join("truekeys.ini");
                        if file.is_file() {
                            crate::app_update::open_url(&file.display().to_string());
                        } else {
                            app.notice = Some(format!("Not found: {}", file.display()));
                        }
                    }
                }
            } else if widgets::pill(ui, false, "Open bindings.ini") {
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
                        app.notice = Some(format!("Not found: {}", file.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "Open settings.ini") {
                if let Some(dir) = app.effective_data_dir() {
                    let file = dir.join("7952987A").join("settings.ini");
                    if file.is_file() {
                        crate::app_update::open_url(&file.display().to_string());
                    } else {
                        app.notice = Some(format!("Not yet created: {}", file.display()));
                    }
                }
            }
            if widgets::pill(ui, false, "Open Launcher Config Dir") {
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
        card_title(ui, "Background Music");
        let before = app.settings.music;
        toggle_row(
            ui,
            "Auto-play background music in launcher (pauses when game starts)",
            &mut app.settings.music,
        );
        if before != app.settings.music
            && let Some(root) = crate::picker::launcher_dir()
        {
            app.music.set_wanted(app.settings.music, &root);
        }
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            ui.label(tokens::caption("Volume"));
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
                "No tracks in the music folder yet. Drop mp3 / flac / ogg / wav files in to loop by filename."
                    .to_string()
            } else {
                format!("Found {count} track(s) in music folder; looping by filename.")
            })
            .color(if count == 0 { theme::warn() } else { theme::text_muted() })
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            if widgets::pill(ui, false, "Rescan") {
                if let Some(root) = crate::picker::launcher_dir() {
                    app.music.rescan(&root);
                    let count = app.music.tracks().len();
                    app.notice = Some(if count == 0 {
                        "No playable tracks found in music folder (supports mp3 / flac / ogg / wav).".into()
                    } else {
                        format!("Found {count} track(s).")
                    });
                }
            }
            if widgets::pill(ui, false, "Open music Folder") {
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
        card_title(ui, "Engine Data Directory & Save Backup");
        let data_label = app
            .effective_data_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "data\\".into());
        ui.label(tokens::caption(format!("Active data dir: {data_label}")));
        let shown = app
            .user_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(%LOCALAPPDATA% unavailable)".into());
        ui.label(tokens::caption(format!("Backup dir: {shown}")));
        explain(
            ui,
            "Stores saves (7952987A\\saves) and F1 configs (settings.ini / menu_style.ini). Applied via LARP_DATA_DIR without overwriting existing saves.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "Change Data/Save Dir...") {
                app.browse_save_dir();
            }
            if widgets::pill(ui, false, "Reset Default (Documents\\data)") {
                app.reset_save_dir();
            }
            if widgets::pill(ui, false, "Open Data Dir") {
                if let Some(dir) = app.effective_data_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "Open Backup Dir") {
                if let Some(dir) = &app.user_dir {
                    let _ = std::fs::create_dir_all(dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "Back Up Data Now") {
                if let Some(data_dir) = app.effective_data_dir() {
                    match crate::userdata::backup_dir_to_root(&data_dir, "data") {
                        Ok(0) => app.notice = Some("Data directory is already up to date; no files copied.".into()),
                        Ok(count) => {
                            app.notice = Some(format!("Backed up {count} file(s) to the backup directory."))
                        }
                        Err(error) => app.notice = Some(format!("Backup failed: {error}")),
                    }
                }
            }
        });
    });
}

/// Format bytes as human-readable KB / MB / GB (matching Windows Explorer base-1024 naming).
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
        card_title(ui, "Shader Cache Location & Cleanup (F1 synced)");
        let shown = app
            .cache_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(unknown)".into());
        ui.label(tokens::caption(format!("Current path: {shown}")));
        if app.cache_info_rx.is_some() {
            ui.label(tokens::muted("Calculating size... (may take a few seconds)"));
        } else {
            match &app.cache_info {
                Some(info) if info.exists => {
                    ui.label(tokens::body(format!(
                        "Size: {} ({} files)",
                        humansize(info.bytes),
                        info.files
                    )));
                    for (name, bytes, files) in info.parts.iter().take(4) {
                        ui.label(tokens::caption(format!(
                            "  - {name}: {} ({files} files)",
                            humansize(*bytes)
                        )));
                    }
                }
                Some(_) => {
                    ui.label(tokens::muted(
                        "Folder does not exist yet -- no shaders warmed, cache is empty.",
                    ));
                }
                None => {
                    ui.label(tokens::muted("(cache directory unknown)"));
                }
            }
        }
        match app.pipelines {
            Some(ledger) if !ledger.is_empty() => ui.label(tokens::caption(format!(
                "Pipeline ledger: {} built ({} skipped)",
                ledger.made, ledger.failed
            ))),
            Some(ledger) => ui.label(tokens::caption(format!(
                "Pipeline ledger: no pipelines built yet ({} skipped)",
                ledger.failed
            ))),
            None => ui.label(tokens::caption("Pipeline ledger: no warmup records in this folder yet")),
        };
        explain(
            ui,
            "Keep the shader cache on a local SSD; HDDs or USB drives slow loading and texture streaming. Applied via LARP_CACHE_DIR.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "Change Cache Dir...") {
                app.pick_cache_folder();
            }
            if widgets::pill(ui, false, "Reset Default") {
                app.reset_cache_folder();
            }
            if widgets::pill(ui, false, "Open Cache Dir") {
                if let Some(dir) = &app.cache_dir {
                    let _ = std::fs::create_dir_all(dir);
                    crate::app_update::open_url(&dir.display().to_string());
                }
            }
            if widgets::pill(ui, false, "Refresh Size") {
                app.refresh_cache_info();
            }
            if widgets::secondary_button(ui, !app.is_busy(), "Clear Shader Cache").clicked() {
                app.confirm_clean = true;
            }
            let scanning = app.scanned_caches_rx.is_some();
            if widgets::secondary_button(
                ui,
                !scanning && !app.is_busy(),
                if scanning {
                    "Scanning drives..."
                } else {
                    "Scan All Drives for Leftovers"
                },
            )
            .clicked()
            {
                app.start_scan_all_caches();
            }
        });

        // Multi-drive leftover shader cache scan results.
        if app.scanned_caches_rx.is_some() {
            ui.add_space(tokens::S);
            ui.label(tokens::muted(
                "Scanning local drives (C/D/E/...) and AppData for shader caches in the background (shallow scan, ~1-3 s)...",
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
                    ui.label(tokens::body("Scan result: no shader cache directories found."));
                } else if residual_count == 0 {
                    ui.label(tokens::body(format!(
                        "Scan result: found {} cache(s) (active directory only, no leftovers).",
                        list.len()
                    )));
                } else {
                    ui.label(
                        tokens::body(format!(
                            "Scan result: {} cache(s) found, {} leftover(s) on other paths ({} total).",
                            list.len(),
                            residual_count,
                            humansize(residual_bytes)
                        ))
                        .color(theme::warn()),
                    );
                    let clean_all_id = egui::Id::new("cache_clean_all_confirm");
                    let clean_armed: bool = ui.ctx().data(|d| d.get_temp(clean_all_id)).unwrap_or(false);
                    if clean_armed {
                        if widgets::secondary_button(ui, !app.is_busy(), "Confirm Clean All?")
                            .clicked()
                        {
                            ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, false));
                            app.clean_all_residual_caches();
                        }
                        if widgets::pill(ui, false, "Cancel") {
                            ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, false));
                        }
                    } else if widgets::secondary_button(
                        ui,
                        !app.is_busy(),
                        "Clean All Leftovers",
                    )
                    .clicked()
                    {
                        ui.ctx().data_mut(|d| d.insert_temp(clean_all_id, true));
                    }
                }
            });
            ui.label(tokens::caption(
                "Safety: only deletes pipelines / shaders / dstorage / images and ledger files; never touches game files, saves, or launcher.",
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
                                ("[Active]", theme::good())
                            } else {
                                ("[Leftover]", theme::warn())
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
                                "- {} ({} files)",
                                humansize(item.bytes),
                                item.files
                            )));
                            if widgets::pill(ui, false, "Open") {
                                crate::app_update::open_url(&item.dir.display().to_string());
                            }
                            if widgets::secondary_button(ui, !app.is_busy(), "Clean Safely").clicked() {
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
// Section 5: Advanced & Troubleshooting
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
                    RichText::new("⚠ Advanced & Troubleshooting: do not toggle switches you do not need!")
                        .size(tokens::SUBTITLE)
                        .strong()
                        .color(theme::warn()),
                );
            });
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(
                    "Many toggles here trade FPS for debugging (e.g. serial translation, eager textures), or invalidate 60k compiled pipelines. Leave defaults unless troubleshooting, or click below to restore recommended settings.",
                )
                .size(tokens::CAPTION)
                .color(theme::text()),
            );
            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary_button(ui, !app.is_busy(), "Restore Safe Recommended Defaults").clicked() {
                    app.apply_recommended_settings();
                }
            });
        });
}

fn safety_and_startup_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Memory Safety & Startup", "Defaults recommended", theme::good());
        let settings = &mut app.settings;

        if !app.anticheat.is_empty() {
            explain_warn(
                ui,
                &format!(
                    "⚠ Detected {} running: if the game crashes seconds after launch, exit anti-cheat and reboot Windows first.",
                    app.anticheat.join(", ")
                ),
            );
            ui.add_space(tokens::S);
        }

        toggle_row(
            ui,
            "Clean idle system memory before launch (recommended on 8 / 16 GB RAM)",
            &mut settings.options.clean_memory,
        );
        explain(
            ui,
            "Returns unused standby pages held by other apps back to Windows without closing running programs.",
        );
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "Skip face & heat-haze post-processing (LARP_LEAVE_OUT, recommended)",
            &mut settings.options.skip_face_heat,
        );
        explain(
            ui,
            "Skips two console passes known to cause ghosting/artifacts and improves FPS.",
        );
        ui.add_space(tokens::S);
        explain(
            ui,
            "Note: NVIDIA shader heap (8GB->1024 / 12-16GB->2048 / 24GB+->4096 MiB) is managed automatically in Toolbox -> System or F1 -> Memory.",
        );
        ui.add_space(tokens::M);

        ui.label(tokens::body("Shader Precompile Concurrency").strong());
        ui.add_space(tokens::XS);
        ui.add(
            egui::Slider::new(&mut settings.jobs, 0..=32)
                .text("Precompile threads (0 = auto by CPU cores)"),
        );
        explain(
            ui,
            "Leave at 0 for automatic scaling; lower to 4-8 on 16 GB RAM PCs if memory gets tight during warmup.",
        );
        ui.add_space(tokens::M);
        item_heading(ui, "Total VRAM Budget Cap (card_budget, F1 Memory)", "Auto default", theme::accent());
        ui.horizontal_wrapped(|ui| {
            for &(mb, label) in &[
                (0u32, "Default (Auto)"),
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
            "Caps the total VRAM budget reported to the engine; leave on Default unless troubleshooting VRAM spikes.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("NVIDIA Shadow Shader Replace (191ecaed66eea3b1): "));
            if widgets::pill(ui, settings.options.nvidia_shadow_replace.is_empty(), "Enabled (default)") {
                settings.options.nvidia_shadow_replace.clear();
            }
            if widgets::pill(ui, settings.options.nvidia_shadow_replace == "0", "Skip (troubleshoot blocky shadows)") {
                settings.options.nvidia_shadow_replace = "0".to_string();
            }
        });
        explain(
            ui,
            "Try Skip if blocky/mosaic shadows appear on specific NVIDIA drivers.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Small Object Cull Threshold (small_cull_threshold): "));
            for (val, label) in [
                ("", "Default"),
                ("1", "1 (Light)"),
                ("2", "2 (6-core rec.)"),
                ("4", "4 (Aggressive)"),
            ] {
                if widgets::pill(ui, settings.options.small_cull_threshold == val, label) {
                    settings.options.small_cull_threshold = val.to_string();
                }
            }
        });
        explain(
            ui,
            "Skips tiny distant clutter draws immediately, lowering city CPU draw calls and 1% low drops (2 recommended on 6-core CPUs).",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("One-click quality presets (writes settings.ini): "));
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
                if widgets::pill(ui, is_ultra, "Ultra RT Preset (12 GB+)") {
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
                                    "Applied Ultra RT Preset (Series X + Full RT Ultra+ + Full textures + Quality upscaler + zero cull + sharpening off) to settings.ini. Consider warming shaders afterward.".into(),
                                );
                            }
                            Err(e) => {
                                app.notice = Some(format!("Failed to apply Ultra RT Preset: {e}"));
                            }
                        }
                    } else {
                        app.notice = Some("Set your game folder on the Files page before applying presets.".into());
                    }
                }
                if widgets::pill(ui, is_balanced, "Restore Balanced Default (8 GB)") {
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
                                    "Restored Balanced Default Preset (Route A + Balanced upscaler + High textures + soft shadows + sharpening/Mip Bias off) to settings.ini.".into(),
                                );
                            }
                            Err(e) => {
                                app.notice = Some(format!("Failed to restore Balanced Default Preset: {e}"));
                            }
                        }
                    } else {
                        app.notice = Some("Set your game folder on the Files page before restoring presets.".into());
                    }
                }
            });
        });
        explain(
            ui,
            "Ultra RT Preset sets Series X + Full textures + Quality upscaler + zero culling + Grass LOD 1.5 + RT shadows/BVH Ultra+ (RR on NVIDIA) with sharpening/Mip Bias off to prevent clothing shimmer.",
        );
        ui.add_space(tokens::S);
        item_heading(
            ui,
            "Direct ReBAR VRAM Writes (LARP_HEAP_DIRECT)",
            match app.settings.options.heap_direct_mode {
                crate::options::HeapDirectMode::Auto => "Auto - recommended",
                crate::options::HeapDirectMode::On => "Force On",
                crate::options::HeapDirectMode::Off => "Force Off",
            },
            theme::good(),
        );
        pills(
            ui,
            &mut app.settings.options.heap_direct_mode,
            &crate::options::HeapDirectMode::ALL,
            crate::options::HeapDirectMode::label,
        );
        explain(
            ui,
            "Auto enables direct writes on NVIDIA/Intel GPUs to cut CPU prep latency while keeping AMD off to prevent TDR. Falls back safely if unsupported.",
        );
        ui.add_space(tokens::S);
        item_heading(
            ui,
            "Performance Shader Pack (shader-replace-perf)",
            if app.settings.options.perf_shader_pack { "On - perf pack" } else { "Off - stock shaders" },
            if app.settings.options.perf_shader_pack { theme::good() } else { theme::text_muted() },
        );
        toggle_row(
            ui,
            "Enable VODKA v0.9.1 rebased performance shader pack (bin\\shader-replace-perf)",
            &mut app.settings.options.perf_shader_pack,
        );
        explain(
            ui,
            "Lightly trims shadow, volumetric, and water shader cost while keeping all v0.9.1 local-shadow fixes. Disable anytime if visuals look unexpected.",
        );
    });
}

fn quality_fix_and_experimental_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Rendering Fixes & Experimental", "⚠ Defaults off", theme::warn());
        let options = &mut app.settings.options;

        toggle_row(
            ui,
            "Serial translation (VICTORY_THIN=0) -- only for hair triangle fans / bone glitches",
            &mut options.serial_translate,
        );
        explain_warn(ui, "Side effect: disables parallel translation with a heavy FPS drop. Leave off unless affected.");
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "Eager texture copy (VICTORY_LAZY_TEXTURES=0) -- only for rainbow noise on faces",
            &mut options.eager_textures,
        );
        explain_warn(ui, "Side effect: heavy FPS drop and higher VRAM usage. Leave off unless affected.");
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "Transient target aliasing (DARNER_ALIAS_TARGETS=2, experimental)",
            &mut options.alias_targets,
        );
        explain(
            ui,
            "Saves ~430 MB VRAM on 8 GB cards without recompiling shaders; may cause striping or fringes on glass/car paint.",
        );
        ui.add_space(tokens::S);

        // Graphics heap twin: query D3D12 upload heap capability directly.
        let win_build = crate::specs::windows_build();
        let heap = upload_heap_cached();
        let twin_ok = heap_twin_ok(win_build, heap.clone());
        toggle_row(
            ui,
            "Graphics heap twin (VICTORY_HEAP_TWIN, experimental, off by default)",
            &mut options.heap_twin,
        );
        if !twin_ok {
            let build = win_build.map_or_else(|| "unknown".to_string(), |b| b.to_string());
            let why = match &heap {
                Ok(false) => "OS build is new enough, but no CPU-mappable GPU upload heap was exposed: \
                    enable Above 4G Decoding + Resizable BAR in BIOS (or GPU lacks ReBAR)."
                    .to_string(),
                Err(e) => format!("Could not query: {e}"),
                Ok(true) => "Windows build is too old.".to_string(),
            };
            explain_warn(
                ui,
                &format!(
                    "Not supported on this PC -- keep off.\n- Windows build: {build} (needs 26100+)\n- {why}\n\
                     Without an upload heap, the engine pays write-watch overhead with zero benefit."
                ),
            );
        } else if options.heap_twin {
            explain_warn(
                ui,
                "Enabled. Confirm Resizable BAR is on in BIOS; if logs report `the driver has no GPU upload heaps`, disable this switch.",
            );
        } else {
            explain(
                ui,
                "Mirrors the graphics heap in VRAM to eliminate thousands of write faults/frame (author measured 71 -> 59 ms). Requires Win11 24H2 + BIOS ReBAR.",
            );
        }
        ui.add_space(tokens::S);

        item_heading(ui, "Sampled Texture Residency (DARNER_SAMPLED_MARKS)", "⚠ Recompiles 60k pipelines!", theme::bad());
        pills(
            ui,
            &mut options.engine_features,
            &EngineFeatures::ALL,
            EngineFeatures::label,
        );
        explain_warn(
            ui,
            &format!(
                "Strongly keep Off! Measured ~10.7 ms/frame slower even on RTX 3090 24 GB and invalidates ~60k cached pipelines. (VRAM {} GB -> active: {})",
                app.vram_bytes / (1024 * 1024 * 1024),
                if options.engine_features.for_vram(app.vram_bytes) {
                    "On"
                } else {
                    "Off (recommended)"
                }
            ),
        );
        ui.add_space(tokens::S);

        toggle_row(
            ui,
            "Pause FG during video/cutscenes (DARNER_MOVIE_GATE, off by default)",
            &mut options.movie_gate,
        );
        explain_warn(
            ui,
            "Side effect: in-world billboards/TVs also decode video and may keep FG disabled continuously!",
        );
        ui.add_space(tokens::XS);

        toggle_row(
            ui,
            "Force 3x MFG on RTX 40 (DARNER_FORCE_MFG_RTX40, experimental)",
            &mut options.force_mfg_rtx40,
        );
        toggle_row(
            ui,
            "Experimental PC FSR 4 (DARNER_PC_FSR, RX 9000+ GPUs, off by default)",
            &mut options.pc_fsr4,
        );
    });
}

fn advanced_lighting_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Lighting & Shadow Tweaks (F1 synced)", "Advanced", theme::text_muted());
        let options = &mut app.settings.options;

        if options.effective_rt() == RtMode::Off && options.ambient {
            toggle_row(
                ui,
                "Neutral probe fill (DARNER_PROBE_NEUTRAL): replace noisy color probes with neutral gray",
                &mut options.probe_neutral,
            );
            toggle_row(
                ui,
                "Estimated ambient specular (DARNER_AMBIENT_SPECULAR): disable if cars tint green/purple",
                &mut options.ambient_specular,
            );
            toggle_row(
                ui,
                "Legacy camera & normals (for comparing older builds, off by default)",
                &mut options.ambient_precise,
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Fog brightness cap (DARNER_AMBIENT_AIR): "));
                for (val, label) in [
                    ("1", "1.0 (default)"),
                    ("1.5", "1.5"),
                    ("2", "2.0"),
                    ("", "Unlimited"),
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
                "Ray tracing is on or ambient stand-in is off; these tweaks are currently inactive.",
            );
            ui.add_space(tokens::S);
        }

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Shadow lift (DARNER_SHADOW_LIFT): "));
            for pct in [0u8, 10, 20, 30, 50, 70, 100] {
                let lbl = if pct == 0 {
                    "Off".to_string()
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
            "Water depth lighting (DARNER_WATER_LIGHT, off by default: may show dark blocks)",
            &mut options.water_light,
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Painted texture refresh (DARNER_PAINTED_EVERY): "));
            for (val, label) in [(0u8, "Off (default)"), (1, "Every frame"), (4, "Every 4 frames")] {
                if widgets::pill(ui, options.painted_every == val, label) {
                    options.painted_every = val;
                }
            }
        });
    });
}

fn f1_memory_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "F1 VRAM Streaming Budget", "Synced with F1", theme::accent());
        let options = &mut app.settings.options;

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Streaming budget (stream_budget, 8 GB auto 3400 MB): "));
            for (mb, label) in [
                (0u32, "Default (Auto)"),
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
        explain(ui, "Controls the streaming texture/mesh budget. 8 GB GPUs auto-use 3400 MB; 12 GB+ can stay on Default or raise to 4200-5500 MB.");
    });
}

fn f1_pipeline_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "F1 Pipeline Debug Switches", "⚠ Debug only", theme::bad());
        let options = &mut app.settings.options;
        explain(
            ui,
            "Synced with F1 -> Advanced Debug. Defaults are fastest and thoroughly tested; lower only when isolating rendering bugs.",
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Submit relay stage (DARNER_RELAY, default 2): "));
            for (v, l) in [(2u8, "Stage 2"), (1, "Stage 1"), (0, "Off")] {
                if widgets::pill(ui, options.relay_stage == v, l) {
                    options.relay_stage = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Card sequence steps (DARNER_CARD_STEPS, default 2): "));
            for (v, l) in [(2u8, "Stage 2"), (1, "Stage 1"), (0, "Off")] {
                if widgets::pill(ui, options.card_steps == v, l) {
                    options.card_steps = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Indirect draw batch (DARNER_INDIRECT_BATCH, default 2): "));
            for (v, l) in [(2u8, "Stage 2"), (1, "Stage 1"), (0, "Off")] {
                if widgets::pill(ui, options.indirect_batch == v, l) {
                    options.indirect_batch = v;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Buffer diff threshold (DARNER_CARD_BUFFERS_MIN_KB): "));
            for (kb, l) in [(64u32, "64 KB (Default / CPU)"), (1024, "1024 KB (VRAM)")] {
                if widgets::pill(ui, options.card_buffers_min_kb == kb, l) {
                    options.card_buffers_min_kb = kb;
                }
            }
        });
        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "Join 8 submission parts (DARNER_JOIN_PARTS=8, default on)",
            &mut options.join_parts,
        );
        toggle_row(
            ui,
            "Async submission thread (DARNER_ASYNC_SUBMIT, default on)",
            &mut options.async_submit,
        );
        toggle_row(
            ui,
            "Direct fill after placed copy (DARNER_PLACED_FILLS, experimental)",
            &mut options.placed_fills,
        );
        toggle_row(
            ui,
            "Narrow GPU sync barriers (DARNER_NARROW_BARRIERS, experimental, may flicker)",
            &mut options.narrow_barriers,
        );
        toggle_row(
            ui,
            "Keep constant heap resident (DARNER_PORT_CONSTANTS, experimental)",
            &mut options.port_constants,
        );
    });
}

fn overrides_and_diagnostics_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        card_title_with_badge(ui, "Custom Overrides & Log Level", "Dev / Debug", theme::text_muted());

        // Custom overrides and live env viewer.
        crate::ui_play::advanced(app, ui);
        ui.add_space(tokens::M);

        // Log verbosity and process check bypass.
        ui.label(tokens::caption("Engine log verbosity (raise only when troubleshooting):"));
        pills(ui, &mut app.settings.options.log, &LogLevel::ALL, LogLevel::label);
        ui.add_space(tokens::S);
        toggle_row(
            ui,
            "Skip game process liveness check",
            &mut app.settings.skip_process_check,
        );
        explain(ui, "Only needed on stripped Windows builds lacking tasklist.exe.");

        ui.add_space(tokens::M);
        egui::CollapsingHeader::new(
            RichText::new("Experimental: DLSS 5 Neural Rendering (press Home in-game)")
                .color(theme::warn())
                .size(tokens::BODY),
        )
        .default_open(app.settings.dlss5_enabled)
        .show(ui, |ui| {
            explain(ui, "ReShade engine-loaded - supports NVIDIA, AMD, and Intel GPUs.");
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
        crate::host::GpuVendor::Nvidia => "NVIDIA plugin",
        crate::host::GpuVendor::Amd => "AMD plugin",
        crate::host::GpuVendor::Intel => "Intel Arc compat plugin",
        _ => "Generic compat plugin",
    };

    let (badge, badge_color) = match (rt_ok, model_mb) {
        (false, _) => ("Missing bin\\dlss5 runtime".to_owned(), theme::bad()),
        (true, Some(mb)) => (format!("Ready {mb:.0} MB - {gpu_plugin}"), theme::good()),
        (true, None) => (format!("Download or import nvngx_dlssnr.dll - {gpu_plugin}"), theme::warn()),
    };
    item_heading(ui, "DLSS 5 Neural Rendering (ReShade)", &badge, badge_color);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
        let mut on = app.settings.dlss5_enabled;
        ui.add_enabled_ui(rt_ok && model_ok, |ui| {
            widgets::toggle(ui, &mut on);
        });
        app.settings.dlss5_enabled = on;
        // Avoid conflicting with native VODKA neural_rendering.
        app.settings.options.neural_rendering = false;
        ui.label(
            RichText::new(if on && model_ok {
                "Enabled (press Home in-game to open DLSS 5 / ReShade panel)"
            } else {
                "Disabled (clean launch)"
            })
            .color(if on && model_ok { theme::warn() } else { theme::text_muted() })
            .size(tokens::BODY),
        );

        if let Some(dir) = root.as_deref() {
            if !busy {
                if widgets::pill(ui, false, if model_ok { "Re-download Model" } else { "Download Model DLL" }) {
                    app.dlss5.start_download(dir.to_path_buf());
                }
                if widgets::pill(ui, false, "Import Local...") {
                    app.dlss5.start_import(dir.to_path_buf());
                }
                if model_ok {
                    let del_id = egui::Id::new("dlss5_del_confirm");
                    let armed: bool = ui.ctx().data(|d| d.get_temp(del_id)).unwrap_or(false);
                    if armed {
                        if widgets::pill(ui, true, "Confirm Delete Model?") {
                            ui.ctx().data_mut(|d| d.insert_temp(del_id, false));
                            app.settings.dlss5_enabled = false;
                            match crate::dlss5::remove_model(dir) {
                                Ok(msg) => app.dlss5.notice = Some((msg, true)),
                                Err(err) => app.dlss5.notice = Some((err, false)),
                            }
                        }
                        if widgets::pill(ui, false, "Cancel") {
                            ui.ctx().data_mut(|d| d.insert_temp(del_id, false));
                        }
                    } else if widgets::pill(ui, false, "Delete Model") {
                        ui.ctx().data_mut(|d| d.insert_temp(del_id, true));
                    }
                }
            } else if app.dlss5.can_cancel() && widgets::pill(ui, true, "Cancel Download") {
                app.dlss5.cancel_download();
            }
        }
    });

    explain(
        ui,
        "Works across GPUs: NVIDIA loads renodx-dlss5-Chs; AMD / Intel Arc load dlssnr_amd. Writes bin\\ReShade.ini before launch and loads ReShade64.dll natively (never overwrites dxgi.dll). Model stays in data\\dlss5\\nvngx_dlssnr.dll. Press Home in-game to tune; disable if conflicting with FG or Menyoo.",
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

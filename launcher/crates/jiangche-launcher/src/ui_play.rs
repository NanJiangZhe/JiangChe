//! The launch card of the Play page: the profile, the XG library, the launch button, the advanced
//! panel and the folders the game uses.

use eframe::egui::{self, vec2};

use crate::app::{App, Verify};
use crate::{theme, tokens, ui_pages, widgets};

#[allow(dead_code)]
pub fn controls(app: &mut App, ui: &mut egui::Ui) {
    ui.label(tokens::subtitle("Launch"));
    ui.add_space(tokens::S);
    let profile = app.profile().clone();
    ui.label(tokens::body(format!("Profile: {}", profile.name)).strong());
    ui.label(tokens::muted(format!(
        "Status: {}. {}",
        profile.status.label(),
        profile.note
    )));
    if !profile.pending.is_empty() {
        ui.label(
            tokens::body(format!(
                "Pending maintainer confirmation (set to 0 in this profile): {}",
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
        ui.label(tokens::body("Check the game folder on the Game Folder tab first.").color(theme::warn()));
        ui.add_space(tokens::S);
    }
    let can_launch = ready && !app.is_busy();
    if widgets::glow_button(ui, can_launch, "Play", vec2(200.0, 44.0), app.is_busy()).clicked()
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
        "Darner data folder: {}",
        app.home_dir_label()
    )));
    ui.label(tokens::caption(format!(
        "Shader cache folder: {}",
        app.cache_dir
            .as_ref()
            .map_or("Unknown".to_string(), |d| d.display().to_string())
    )));
    ui.add_space(tokens::S);
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, false, "Change data folder...") {
            app.pick_home_folder();
        }
        if widgets::pill(ui, false, "Change cache folder...") {
            app.pick_cache_folder();
        }
        if widgets::secondary_button(ui, !app.is_busy(), "Clear Shader Cache").clicked() {
            app.confirm_clean = true;
        }
    });
}

/// Entry point for Advanced Settings: a button plus a short description.
/// Opens a standalone window instead of `ui.collapsing` inside the scrolling settings drawer so content is always visible.
pub fn advanced(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, true, "Advanced Settings...").clicked() {
            app.advanced_open = true;
        }
        ui.label(tokens::caption("Overrides, skip process check, effective launch environment"));
    });
}

/// Advanced Settings window: overrides, process check, and effective environment variables for this launch.
pub fn advanced_window(app: &mut App, ctx: &egui::Context) {
    if !app.advanced_open {
        return;
    }
    let mut open = true;
    let max_h = (ctx.content_rect().height() - crate::ui_chrome::TOP_NAV_HEIGHT - 48.0).clamp(300.0, 620.0);
    egui::Window::new("Advanced Settings")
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
                        "One KEY=VALUE override per line. Keys must start with LARP_, DARNER_, or VKD3D_. Overrides take precedence over defaults.",
                    ));
                    ui.add(
                        egui::TextEdit::multiline(&mut app.settings.overrides)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY)
                            .font(egui::TextStyle::Monospace),
                    );
                    ui.checkbox(
                        &mut app.settings.skip_process_check,
                        "Skip running-game process check (ensure the game has exited first)",
                    );
                    let profile = app.profile().clone();
                    match crate::env::parse_overrides(&app.settings.overrides) {
                        Ok(pairs) => {
                            let changed = crate::env::overridden_keys(&profile, &pairs);
                            if !changed.is_empty() {
                                ui.label(tokens::caption(format!(
                                    "Overriding profile variables: {}",
                                    changed.join(", ")
                                )));
                            }
                        }
                        Err(error) => {
                            ui.label(tokens::body(error.to_string()).color(theme::bad()));
                        }
                    }
                    ui.add_space(tokens::S);
                    ui.label(tokens::subtitle("Effective Launch Environment"));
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
                            ui.label(tokens::muted("Select the game folder first to preview environment variables."));
                        }
                    }
                });
        });
    if !open {
        app.advanced_open = false;
    }
}

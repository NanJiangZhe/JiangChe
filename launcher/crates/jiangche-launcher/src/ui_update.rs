//! Check-for-updates card on the home page.

use eframe::egui::{self, vec2};

use crate::app::App;
use crate::app_update::Update;
use crate::update;
use crate::{theme, tokens, widgets};

/// Disabled in the English edition (overwrite upgrades only via Setup).
pub fn card(_app: &mut App, _ui: &mut egui::Ui) {}

fn sum_bytes(entries: &[crate::update::Entry]) -> u64 {
    entries.iter().map(|entry| entry.size).sum()
}

/// Allows `manifest::format_bytes` to format directly via `Display`.
struct ByteSize(u64);

impl std::fmt::Display for ByteSize {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&crate::manifest::format_bytes(self.0))
    }
}

/// Disabled in the English edition (overwrite upgrades only via Setup).
pub fn section(_app: &mut App, _ui: &mut egui::Ui) {}

/// Startup release-notes popup: shown when the manifest version is newer and includes a manual download link.
/// Non-blocking: dismissing hides it for this session; skipping saves to `update-skipped.txt`.
/// Disabled in the English edition.
pub fn announcement(_app: &mut App, _ctx: &egui::Context) {}

/// Embedded English release notes window.
pub fn release_notes_window(app: &mut App, ctx: &egui::Context) {
    if !app.release_notes_open {
        return;
    }
    let mut close = false;
    let mut copied = false;
    // Window height tracks the screen so short displays (e.g. 1366x768) never clip bottom buttons.
    let screen_h = ctx.content_rect().height();
    let avail_h = (screen_h - crate::ui_chrome::TOP_NAV_HEIGHT - 48.0).max(280.0);
    let body_h = (avail_h * 0.65).clamp(160.0, 340.0);
    let max_h = avail_h.min(600.0);
    let title = format!("JiangChe v{} Release Notes", crate::about::VERSION);
    theme::glass_modal(ctx, "release-notes-window", &title, 580.0, max_h, |ui| {
        egui::ScrollArea::vertical()
            .max_height(body_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::about::RELEASE_NOTES)
                            .size(tokens::BODY - 0.5)
                            .color(theme::text()),
                    )
                    .wrap(),
                );
            });
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, true, "OK", vec2(128.0, 36.0), false).clicked() {
                close = true;
            }
            if widgets::secondary_button(ui, true, "Copy Notes").clicked() {
                ui.ctx().copy_text(crate::about::RELEASE_NOTES.to_owned());
                copied = true;
            }
        });
    });
    if copied {
        app.notice = Some(format!("Copied v{} release notes.", crate::about::VERSION));
    }
    if close {
        app.release_notes_open = false;
        app.settings.seen_release = crate::about::VERSION.to_string();
    }
}

/// Credits modal.
pub fn contributors_window(app: &mut App, ctx: &egui::Context) {
    if !app.contributors_open {
        return;
    }
    let mut close = false;
    let screen_h = ctx.content_rect().height();
    let avail_h = (screen_h - crate::ui_chrome::TOP_NAV_HEIGHT - 48.0).max(240.0);
    let body_h = (avail_h * 0.52).clamp(120.0, 320.0);
    let max_h = avail_h.min(480.0);
    theme::glass_modal(ctx, "contributors-window", "Credits", 460.0, max_h, |ui| {
        ui.add(
            egui::Label::new(
                egui::RichText::new("Built upon open-source work from the following contributors:")
                    .size(tokens::BODY - 1.0)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
        ui.add_space(tokens::M);
        egui::ScrollArea::vertical()
            .max_height(body_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
                    for name in crate::about::CONTRIBUTORS {
                        let font = egui::FontId::proportional(tokens::BODY + 0.5);
                        let galley = ui.painter().layout_no_wrap(
                            (*name).to_string(),
                            font,
                            theme::text(),
                        );
                        let size = vec2(galley.size().x + 32.0, galley.size().y + 14.0);
                        let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().add(egui::Shape::Vec(theme::liquid_glass_shapes(
                            r,
                            (r.height() / 2.0).min(16.0),
                            4.0,
                            0.65,
                            false,
                        )));
                        let text_pos = egui::pos2(
                            r.center().x - galley.size().x / 2.0,
                            r.center().y - galley.size().y / 2.0,
                        );
                        ui.painter().galley(text_pos, galley, theme::text());
                    }
                });
            });
        ui.add_space(tokens::L);
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, true, "Close", vec2(112.0, 36.0), false).clicked() {
                close = true;
            }
        });
    });
    if close {
        app.contributors_open = false;
    }
}

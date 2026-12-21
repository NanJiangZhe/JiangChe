//! The optional file manifest on the Game folder page: a button, then a progress bar with speed
//! and time left, a Cancel button, and the result.

use eframe::egui::{self, Ui};

use crate::app::App;
use crate::app_check::ManifestState;
use crate::manifest::manifest_text;
use crate::{bar, theme, tokens, widgets};

pub fn section(app: &mut App, ui: &mut Ui) {
    ui.label(tokens::subtitle("File Verification Manifest (Optional)"));
    ui.add_space(tokens::XS);
    ui.label(tokens::muted(
        "SHA-256 of the required files and the .rpf archives. It reads every byte (minutes for \
             130 GB, then remembered) and is never needed to play.",
    ));
    ui.add_space(tokens::M);
    match app.manifest.clone() {
        ManifestState::Running(progress) => {
            bar::gradient_bar(ui, Some(progress.fraction()), &progress.describe());
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, true, "Cancel").clicked() {
                app.cancel_manifest();
            }
        }
        ManifestState::Done(entries) => {
            let text = manifest_text(&entries);
            ui.collapsing("Show Manifest", |ui| {
                let mut shown = text.clone();
                ui.add(
                    egui::TextEdit::multiline(&mut shown)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.button("Copy Manifest").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
            });
            start_button(app, ui, "Recompute");
        }
        ManifestState::Failed(error) => {
            ui.label(tokens::body(format!("Manifest generation failed: {error}")).color(theme::bad()));
            start_button(app, ui, "Retry");
        }
        ManifestState::Cancelled => {
            ui.label("Cancelled. Previously hashed files are preserved.");
            start_button(app, ui, "Generate Manifest");
        }
        ManifestState::NotRun => start_button(app, ui, "Generate Manifest"),
    }
}

fn start_button(app: &mut App, ui: &mut Ui, label: &str) {
    if widgets::secondary_button(ui, true, label).clicked() {
        app.start_manifest();
    }
}

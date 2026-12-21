//! The four pages of the window: setup checklist, game folder, shader preloading, play.

use eframe::egui::{self, vec2};

use crate::app::{App, Verify};
use crate::setup::State;
use crate::verify::{self, Problem};
use crate::widgets::{self, Status};
use crate::{bar, launch_progress, session, theme, tokens, ui_options, ui_states};
use jiangche_core::run::XgMode;

/// Clickable text line with a persistent underline anchored directly below the first glyph baseline.
///
/// `egui::Ui::hyperlink_to` only shows an underline on hover, which makes links easy to miss.
/// Drawing the underline manually at [`UNDERLINE_DROP`] px below the baseline keeps alignment crisp.
pub fn link_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(tokens::CAPTION),
            color: theme::accent(),
            ..Default::default()
        },
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(
        vec2(galley.size().x, galley.size().y + UNDERLINE_DROP + 1.0),
        egui::Sense::click(),
    );
    let text_rect = egui::Rect::from_min_size(rect.min, galley.size());
    ui.painter().galley(text_rect.min, galley.clone(), theme::accent());

    // Use the glyph row bottom as the visual baseline.
    let baseline = galley
        .rows
        .first()
        .map_or(text_rect.bottom(), |row| text_rect.top() + row.rect().bottom());
    let y = baseline + UNDERLINE_DROP;
    ui.painter().hline(
        text_rect.left()..=text_rect.right(),
        y,
        egui::Stroke::new(1.0_f32, theme::accent()),
    );

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Vertical offset (px) from glyph baseline to underline.
const UNDERLINE_DROP: f32 = 2.0;

/// Unified Apple Studio page header: 24px bold title + single-line subtitle + 1px hairline divider.
pub fn header(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(title)
            .size(24.0)
            .strong()
            .color(theme::text()),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(description)
            .size(13.0)
            .color(theme::text_muted()),
    );
    ui.add_space(12.0);
    let width = ui.available_width();
    let (rule, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rule, 0, theme::divider());
    ui.add_space(14.0);
}

/// Page 1: the checklist, with official links only.
pub fn setup(app: &mut App, ui: &mut egui::Ui) {
    header(
        ui,
        "Setup Check",
        "Checks your local runtime environment. Checkmarks indicate detected items; warning icons could not be confirmed.",
    );
    for item in &app.setup {
        theme::card(ui, |ui| {
            let (status, text) = match &item.state {
                State::Ok(text) => (Status::Good, format!("Found: {text}")),
                State::Missing(text) => (Status::Bad, format!("Missing: {text}")),
                State::Unknown(text) => (Status::Warn, format!("Unknown: {text}")),
            };
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
                widgets::status_icon(ui.painter(), rect.center(), 12.0, status);
                ui.add_space(tokens::S);
                ui.vertical(|ui| {
                    ui.label(tokens::subtitle(item.title));
                    ui.label(tokens::body(text).color(status.color()));
                    ui.label(tokens::caption(format!("Used for: {}", item.needed_for)));
                    if let Some((label, url)) = item.link {
                        // Draw a persistent underline and pointer cursor so the link is clearly clickable.
                        if link_label(ui, label).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                });
            });
        });
        ui.add_space(tokens::S);
    }
    ui.add_space(tokens::S);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("System Info"));
        ui.add_space(tokens::XS);
        ui.label(tokens::body(format!(
            "OS: {}. GPU: {} ({}).",
            app.host.label(),
            app.gpu.label(),
            app.adapter_name.as_deref().unwrap_or("No GPU detected")
        )));
        ui.label(tokens::body(format!(
            "Profile: {} ({}).",
            app.profile().name,
            app.profile().status.label()
        )));
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "Recheck").clicked() {
            app.refresh_setup();
        }
    });
}

/// Page 2: the game folder, its check, and the manifest.
pub fn files(app: &mut App, ui: &mut egui::Ui) {
    header(
        ui,
        "Game Folder",
        "Select the folder outside this launcher that contains game_scarlett_master.exe. Files are opened read-only.",
    );
    if app.settings.game_path().is_none() && !app.is_busy() {
        theme::card(ui, |ui| ui_states::empty_folder(app, ui));
        return;
    }
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Folder"));
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 260.0).max(160.0);
            ui.add(egui::TextEdit::singleline(&mut app.settings.game_dir).desired_width(room));
            if widgets::secondary_button(ui, true, "Browse...").clicked() {
                app.pick_game_folder();
            }
            let idle = !app.is_busy();
            if widgets::glow_button(ui, idle, "Verify Folder", vec2(0.0, 36.0), false).clicked() {
                app.start_verify();
            }
        });
        ui.label(tokens::caption("You can also drag and drop the folder onto this window."));
        ui.add_space(tokens::M);
        folder_state(app, ui);
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| crate::ui_manifest::section(app, ui));
}

/// The result of the folder check, as one of the page states.
fn folder_state(app: &mut App, ui: &mut egui::Ui) {
    match app.verify.clone() {
        Verify::NotRun => {
            ui.label(tokens::muted("Not verified yet. Click \"Verify Folder\" to check file headers."));
        }
        Verify::Running => ui_states::loading(ui, "Verifying files, this usually takes a few seconds..."),
        Verify::Failed(error) => {
            let log = app.log_text();
            ui_states::outcome_card(ui, Status::Bad, "Unable to Verify Folder", &error, |ui| {
                if widgets::secondary_button(ui, true, "Copy Log").clicked() {
                    ui.ctx().copy_text(log);
                }
            });
        }
        Verify::Done(report) if report.is_ok() => ui_states::notice_card(
            ui,
            Status::Good,
            "Folder Check Passed",
            "All required files were found and passed header verification.",
        ),
        Verify::Done(report) => {
            let lines: Vec<String> = report
                .problems
                .iter()
                .map(|(name, problem)| {
                    let text = match problem {
                        Problem::Missing => "Missing".to_string(),
                        Problem::Corrupted(reason) => format!("Corrupted: {reason}"),
                        Problem::Unreadable(reason) => format!("Unreadable: {reason}"),
                    };
                    format!("{name}: {text}")
                })
                .collect();
            let message = lines.join("\n");
            ui_states::outcome_card(ui, Status::Bad, "Files Requiring Repair", &message, |ui| {
                if widgets::secondary_button(ui, true, "Copy List").clicked() {
                    ui.ctx().copy_text(message.clone());
                }
            });
            ui.add_space(tokens::S);
            ui.collapsing("Required Files", |ui| {
                for (name, reason) in verify::required_files() {
                    ui.label(tokens::caption(format!("{name}: {reason}")));
                }
            });
        }
    }
}

/// Page 3: the pipeline warm — the shaders the played scenes drew with, compiled ahead of the game.
pub fn shaders(app: &mut App, ui: &mut egui::Ui) {
    // Query the engine once when opening this page (~1s, cached per environment).
    app.probe_engine_now();
    header(
        ui,
        "Shader Preloading",
        "Precompiles shader pipelines from played scenes into the GPU cache ahead of time to reduce in-game stutter.",
    );
    theme::card(ui, |ui| {
        let backlog = app.backlog;
        // Prefer the engine's own remaining count over the ledger, which can retain stale entries from older builds.
        let engine = app.engine;
        let translated = app.translated_shaders;
        let (status, text, tip) = match (engine, backlog) {
            (Some(engine), _) if engine.known == 0 => {
                if translated >= crate::pipelines::SHADERS_READY_MIN {
                    (
                        Status::Warn,
                        format!(
                            "Shaders translated ({translated} cached); no pipeline list yet - launch the game once, then run full precompile"
                        ),
                        "The engine generates known-pipelines.bin after launching once. After that, run Full Precompile to build all pipelines.",
                    )
                } else {
                    (
                        Status::Warn,
                        "No pipeline list in the current cache folder yet (precompile to translate shaders, then launch once)"
                            .to_string(),
                        "A fresh cache folder has no known-pipelines.bin until the game runs at least once.",
                    )
                }
            }
            (Some(engine), _) if engine.to_make == 0 => (
                Status::Good,
                format!(
                    "All done ({} known by engine, {} compiled)",
                    engine.known, engine.made
                ),
                "Counts reported directly by the engine.",
            ),
            (Some(engine), _) => (
                Status::Warn,
                format!(
                    "{} remaining ({} known by engine, {} compiled)",
                    engine.to_make, engine.known, engine.made
                ),
                "Counts reported directly by the engine.",
            ),
            (None, Some(backlog)) if backlog.is_empty() && backlog.done > 0 => (
                Status::Good,
                format!("Preloading complete ({} pipelines)", backlog.done),
                "Counts from the engine ledger.",
            ),
            (None, Some(backlog)) if !backlog.is_empty() => (
                Status::Warn,
                format!("{} remaining ({} total used)", backlog.left(), backlog.used),
                "Counts from the engine ledger.",
            ),
            (None, _) => {
                let pipes = app.pipelines.map_or(0, |l| l.made);
                if pipes > 0 {
                    (
                        Status::Good,
                        format!("{pipes} compiled pipelines cached ({translated} shaders translated)"),
                        "Counts from the active cache folder (pipelines and shaders subdirectories).",
                    )
                } else if translated >= crate::pipelines::SHADERS_READY_MIN {
                    (
                        Status::Warn,
                        format!("Shaders translated ({translated} cached); pipelines not precompiled yet"),
                        "Click \"Start Full Precompile\" below to compile pipelines ahead of time.",
                    )
                } else {
                    (
                        Status::Warn,
                        "This cache folder has not been precompiled yet".to_string(),
                        "Click the button below to precompile shaders and pipelines.",
                    )
                }
            }
        };
        widgets::chip(ui, status, &text, tip);
        // Ledger entries exceeding what the current engine recognizes are leftovers from older builds/settings.
        if let (Some(engine), Some(backlog)) = (engine, backlog)
            && backlog.left() > engine.to_make
        {
            ui.label(
                egui::RichText::new(format!(
                    "{} additional entries are leftovers from an older engine or settings change and will be skipped.",
                    backlog.left() - engine.to_make
                ))
                .color(theme::text_muted())
                .size(tokens::CAPTION),
            );
        }
        ui.add_space(tokens::M);
        let cache_pipelines = app
            .cache_dir
            .as_ref()
            .map(|d| d.join("pipelines").display().to_string())
            .unwrap_or_else(|| "<cache dir>\\pipelines".to_string());
        ui.label(tokens::body(format!(
            "Runs two native background passes via bin\\JiangCheVI.exe (skippable anytime): \
             (1) translate console shaders -> (2) precompile D3D12 pipelines -> save to {cache_pipelines}. \
             Progress is saved continuously so you can pause and resume later."
        )));
        if let Some(backlog) = backlog.filter(|backlog| !backlog.is_empty()) {
            ui.add_space(tokens::S);
            ui.label(tokens::caption(format!(
                "The {} completed pipelines will load directly from cache; the remaining {} can be compiled now. \
                 If you skip early, remaining pipelines will compile during gameplay.",
                backlog.done,
                backlog.left()
            )));
        }
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            ui.label(tokens::body("Worker threads (0 = use all cores)"));
            ui.add(egui::DragValue::new(&mut app.settings.jobs).range(0..=64));
        });
        ui.add_space(tokens::M);
        let ready = matches!(&app.verify, Verify::Done(report) if report.is_ok());
        if !ready {
            ui.label(tokens::body("Verify your game folder on the \"Game Folder\" page first.").color(theme::warn()));
            ui.add_space(tokens::S);
        }
        let enabled = ready && !app.is_busy();
        ui.horizontal_wrapped(|ui| {
            if widgets::glow_button(
                ui,
                enabled,
                "Start Full Precompile (Background)",
                vec2(240.0, 42.0),
                false,
            )
            .clicked()
            {
                app.start_preload_all();
            }
            if app.is_busy() {
                ui.add_space(tokens::S);
                if widgets::secondary_button(ui, true, "Stop Precompile").clicked() {
                    app.cancel_job();
                }
            }
        });
        if app.is_busy() {
            ui.add_space(tokens::M);
            let fmt_secs = |secs: f64| -> String {
                let s = secs.max(0.0).round() as u64;
                if s >= 60 {
                    format!("{}m {:02}s", s / 60, s % 60)
                } else {
                    format!("{s}s")
                }
            };
            let now = app.now_secs();
            let elapsed = app.tracker.elapsed(now);
            let eta = app.tracker.eta(now);
            if let Some(progress) = app.progress() {
                let eta_text = eta
                    .map(|s| format!(" · ETA {}", fmt_secs(s)))
                    .unwrap_or_default();
                let label = format!(
                    "{} · Elapsed {}{}",
                    launch_progress::count_line(progress),
                    fmt_secs(elapsed),
                    eta_text
                );
                bar::gradient_bar(ui, Some(progress.fraction()), &label);
            } else {
                let label = format!(
                    "Initializing GPU and scanning pipeline list... Elapsed {}",
                    fmt_secs(elapsed)
                );
                bar::gradient_bar(ui, None, &label);
            }
        }
        if !app.log.is_empty() {
            ui.add_space(tokens::M);
            ui.label(tokens::caption("Live compile log:"));
            ui.add_space(tokens::XS);
            egui::Frame::new()
                .fill(theme::surface_inset())
                .stroke(theme::stroke_soft())
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("shaders-compile-log")
                        .max_height(220.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            let visible: Vec<&String> = app
                                .log
                                .iter()
                                .filter(|line| crate::progress::parse_progress(line).is_none())
                                .collect();
                            let skip = visible.len().saturating_sub(120);
                            for line in visible.into_iter().skip(skip) {
                                let color = if line.starts_with("!!") {
                                    theme::bad()
                                } else if line.starts_with("==") || line.contains("preload") {
                                    theme::text()
                                } else {
                                    theme::text_muted()
                                };
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(12.0)
                                        .color(color),
                                );
                            }
                        });
                });
        }
    });
    ui.add_space(tokens::M);
    crate::ui_options::cache_card(app, ui);
}

/// Page 4: Saves location, backup, export, and import.
pub fn saves(app: &mut App, ui: &mut egui::Ui) {
    if !app.saves_loaded {
        app.refresh_saves();
        app.saves_loaded = true;
    }
    header(
        ui,
        "Saves",
        "Stored by default in Documents\\JiangChe GTA VI\\data (separate from the package so upgrades never erase saves). Back up, export, or import saves here.",
    );
    theme::card(ui, |ui| {
        match &app.saves_root {
            Some(root) => {
                ui.label(tokens::subtitle("Save Location"));
                ui.add_space(tokens::XS);
                ui.label(tokens::caption(root.display().to_string()));
                ui.add_space(tokens::XS);
                ui.label(tokens::body(format!(
                    "{} file(s). Backups and imports operate on this folder; current saves are automatically backed up before importing.",
                    app.saves_files
                )));
            }
            None => {
                ui.label(tokens::subtitle("No Saves Yet"));
                ui.add_space(tokens::XS);
                ui.label(tokens::muted("Saves appear here after playing once, or you can import existing saves."));
            }
        }
        ui.add_space(tokens::XS);
        ui.label(
            tokens::caption("Safety note: changing the save folder only switches the path the game uses; it never copies or overwrites existing files in the target folder.")
                .color(theme::good()),
        );
        ui.add_space(tokens::M);
        let idle = !app.is_busy();
        let has_custom = !app.settings.save_dir.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, true, "Open Folder").clicked() {
                app.open_saves_folder();
            }
            if widgets::secondary_button(ui, idle, "Change Save Folder...").clicked() {
                app.browse_save_dir();
            }
            if has_custom && widgets::secondary_button(ui, idle, "Reset Default Path").clicked() {
                app.reset_save_dir();
            }
            if widgets::secondary_button(ui, true, "Refresh").clicked() {
                app.refresh_saves();
            }
        });
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Export & Import"));
        ui.add_space(tokens::XS);
        ui.label(tokens::muted(
            "Export packs the entire save folder into a zip archive. \
             Import restores from a zip or folder (matching files are replaced, other slots are preserved, and a backup is taken first).",
        ));
        ui.add_space(tokens::M);
        let idle = !app.is_busy();
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, idle, "Export Saves...", vec2(150.0, 38.0), false).clicked() {
                app.export_saves();
            }
            if widgets::secondary_button(ui, idle, "Import from ZIP...").clicked() {
                app.import_saves_zip();
            }
            if widgets::secondary_button(ui, idle, "Import from Folder...").clicked() {
                app.import_saves_folder();
            }
        });
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, idle, "Back Up Current Saves").clicked() {
            app.backup_saves();
        }
        if let Some(line) = &app.saves_notice {
            ui.add_space(tokens::S);
            ui.label(tokens::body(line).color(theme::text()));
        }
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Notes When Moving Saves"));
        ui.add_space(tokens::S);
        for line in [
            "· Change Save Folder: point directly to any existing save folder without overwriting files inside it.",
            "· Storage/saves layout is detected automatically; your current saves are backed up before importing.",
            "· Save compatibility depends on engine version; back up before upgrading across major versions.",
            "· Do not switch or import saves while the game is running - close it completely first.",
        ] {
            ui.label(tokens::caption(line));
        }
    });
}

/// Page 5: full-width structured Launch Settings page (novice vs advanced clearly separated).
pub fn play(app: &mut App, ui: &mut egui::Ui) {
    ui_states::banner(app, ui);
    header(
        ui,
        "Launch Settings",
        "All changes save automatically and sync two-way with the in-game F1/F2/F3 overlay. Beginners only need Basic Graphics.",
    );
    ui_options::page(app, ui);
}

/// The confirmation window of the cache clean.
pub fn confirm_clean(app: &mut App, ctx: &egui::Context) {
    if !app.confirm_clean {
        return;
    }
    let target = app
        .cache_dir
        .as_ref()
        .map_or("Unknown folder".to_string(), |d| d.display().to_string());
    let mut close = false;
    theme::glass_modal(ctx, "confirm-clean-modal", "Clear Shader Cache?", 460.0, 260.0, |ui| {
        ui.add(egui::Label::new(tokens::body(format!("This will delete {target}."))).wrap());
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(tokens::muted(
                "Shaders will recompile on the next launch, which may take a few minutes. Your saves will be preserved.",
            ))
            .wrap(),
        );
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, true, "Delete Cache", vec2(120.0, 36.0), false).clicked() {
                app.clean_cache();
            }
            if widgets::secondary_button(ui, true, "Cancel").clicked() {
                close = true;
            }
        });
    });
    if close {
        app.confirm_clean = false;
    }
}

/// The XG library row of the launch card.
pub fn xg_row(app: &mut App, ui: &mut egui::Ui) {
    ui.label(tokens::body("XG Library (optional, use your own xg_xs.dll)"));
    ui.horizontal(|ui| {
        let room = (ui.available_width() - 120.0).max(160.0);
        ui.add(egui::TextEdit::singleline(&mut app.settings.xg_dll).desired_width(room));
        if widgets::secondary_button(ui, true, "Browse...").clicked() {
            app.pick_xg_library();
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut app.settings.xg_mode, XgMode::Real, "Use Original Library");
        ui.radio_value(&mut app.settings.xg_mode, XgMode::Compare, "Compare Mode");
    });
}

/// The plan of the launch: whether it can be made, for the advanced panel.
pub fn plan_lines(app: &App) -> Option<Vec<String>> {
    let profile = app.profile().clone();
    session::make_plan(
        &app.settings,
        &app.repo_or_empty(),
        app.victory_exe.as_deref(),
        &profile,
    )
    .ok()
    .map(|plan| crate::env::describe(&plan.env))
}

//! Trainer page: master switch, quick config, control guide, and folder shortcuts for
//! the bundled GHST Trainer / Menyoo DX12 (larp-adapted).

use eframe::egui::{RichText, Ui};

use crate::app::App;
use crate::widgets::Status;
use crate::{theme, tokens, widgets};

pub fn page(app: &mut App, ui: &mut Ui) {
    let game = app.settings.game_path();
    let root = crate::picker::launcher_dir();
    app.mods.poll_import();
    app.mods.refresh_if_stale(game.as_deref(), root.as_deref());
    app.subtitles.refresh_if_stale(root.as_deref());

    header(ui);
    ui.add_space(tokens::M);
    status_row(app, ui);
    ui.add_space(tokens::M);

    // Sub-tab navigation: unified Apple Tahoe segmented control
    if let Some(picked) = widgets::segmented_tabs(
        ui,
        &[
            (0_u8, "In-Game Trainer (Menyoo / GHST)"),
            (1_u8, "Live Radio / Lyric Subtitles (GtaSub)"),
            (2_u8, "Controls & Guide"),
        ],
        app.mods_subtab,
    ) {
        app.mods_subtab = picked;
    }
    ui.add_space(tokens::M);

    match app.mods_subtab {
        0 => {
            controls_card(app, ui);
        }
        1 => {
            subtitles_card(app, ui, root.as_deref());
        }
        _ => {
            features_card(ui);
            ui.add_space(tokens::M);
            about_card(ui);
        }
    }
    ui.add_space(16.0);
}

/// Standalone custom mods page: manages third-party native `.dll`/`.asi` mods in `mods\`.
pub fn custom_mods_page(app: &mut App, ui: &mut Ui) {
    let game = app.settings.game_path();
    let root = crate::picker::launcher_dir();
    app.mods.poll_import();
    app.mods.refresh_if_stale(game.as_deref(), root.as_deref());

    // Support drag-and-drop install of .zip / .dll / .asi or extracted mod folders
    let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if !dropped.is_empty() {
        app.mods.import_custom_mods(&dropped);
    }

    crate::ui_pages::header(
        ui,
        "Mod Manager",
        "One-click install: drag and drop a .zip archive, .dll / .asi file, or extracted mod folder here, or use the buttons below to install into mods\\.",
    );

    let custom_total = app.mods.custom_mods.iter().filter(|m| !m.builtin).count();
    let custom_enabled = app
        .mods
        .custom_mods
        .iter()
        .filter(|m| !m.builtin && m.enabled)
        .count();
    let paused = app.settings.options.disable_all_custom_mods;

    ui.horizontal_wrapped(|ui| {
        widgets::chip(
            ui,
            if custom_enabled > 0 && !paused {
                Status::Good
            } else {
                Status::Warn
            },
            &format!("Enabled custom mods: {custom_enabled} / {custom_total}"),
            "On launch, the engine automatically scans and loads all enabled .dll/.asi mods under mods\\",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if paused { Status::Warn } else { Status::Good },
            if paused {
                "Clean Mode: All custom mods paused"
            } else {
                "Native Mod Loader: Ready"
            },
            "Clean Mode pauses only third-party custom mods (does not affect built-in trainer selection)",
        );
    });
    ui.add_space(tokens::M);

    netease_radio_card(app, ui, root.as_deref());
    ui.add_space(tokens::M);
    custom_mods_card(app, ui);
    ui.add_space(96.0);
}

/// Bento glass card: NetEase Cloud Car Radio (NetEaseRadio v0.1.0 + ViceHook.dll).
fn netease_radio_card(app: &mut App, ui: &mut Ui, root: Option<&std::path::Path>) {
    theme::card(ui, |ui| {
        widgets::bento_header(
            ui,
            "NetEase Car Radio (NetEaseRadio)",
            "No desktop client needed · Local web QR login (127.0.0.1:16380) · Stream your playlists in-game",
        );
        let Some(root) = root else {
            ui.label(tokens::muted("Launcher directory not found."));
            return;
        };
        let present = crate::mods::netease_radio_present(root);
        let vh_ok = crate::mods::netease_radio_vicehook_ready(root);
        let mut enabled = crate::mods::netease_radio_enabled(root);
        let logged_in = crate::mods::netease_radio_logged_in(root);

        ui.horizontal_wrapped(|ui| {
            widgets::chip(
                ui,
                if present && enabled { Status::Good } else { Status::Warn },
                if !present {
                    "NetEaseRadio.asi not found"
                } else if enabled {
                    "NetEase Radio: Enabled"
                } else {
                    "NetEase Radio: Disabled"
                },
                "Located at mods\\NetEaseRadio.asi, auto-loaded by ViceHook.dll",
            );
            widgets::chip(
                ui,
                if vh_ok { Status::Good } else { Status::Bad },
                if vh_ok {
                    "ViceHook.dll: Ready"
                } else {
                    "Missing ViceHook.dll"
                },
                "NetEaseRadio only requires lightweight ViceHook.dll",
            );
            widgets::chip(
                ui,
                if logged_in { Status::Good } else { Status::Warn },
                if logged_in {
                    "Account: Cookie saved"
                } else {
                    "Account: Not signed in"
                },
                "Login cookie is stored locally at mods\\NetEaseRadio\\cookie.txt",
            );
        });
        ui.add_space(tokens::S);

        // Tile 1: Toggle + open web QR login console
        theme::bento_tile(ui, theme::BentoTint::Peach, |ui| {
            ui.horizontal_wrapped(|ui| {
                if present && widgets::toggle(ui, &mut enabled) {
                    match crate::mods::set_netease_radio_enabled(root, enabled) {
                        Ok(()) => {
                            app.mods.custom_mods = crate::mods::scan_custom_mods(root);
                            app.notice = Some(if enabled {
                                "Enabled NetEase Car Radio (takes effect next launch).".to_string()
                            } else {
                                "Disabled NetEase Car Radio.".to_string()
                            });
                        }
                        Err(err) => app.notice = Some(err),
                    }
                }
                ui.label(
                    RichText::new(if enabled { "NetEase Car Radio Enabled" } else { "NetEase Car Radio Disabled" })
                        .size(tokens::BODY)
                        .strong()
                        .color(theme::text()),
                );
                ui.add_space(tokens::S);
                if widgets::pill(ui, true, "Open Web QR Login Console") {
                    match crate::mods::launch_netease_web_console(root) {
                        Ok(()) => {
                            app.notice = Some(
                                "Started local login console (http://127.0.0.1:16380). Scan with the NetEase mobile app to sign in.".to_string(),
                            );
                        }
                        Err(err) => app.notice = Some(err),
                    }
                }
                if logged_in && widgets::pill(ui, false, "Clear Login Cookie") {
                    match crate::mods::clear_netease_cookie(root) {
                        Ok(()) => app.notice = Some("Cleared local NetEase login cookie.".to_string()),
                        Err(err) => app.notice = Some(err),
                    }
                }
                if widgets::pill(ui, false, "Open Radio Folder") {
                    let dir = crate::mods::netease_radio_dir(root);
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
                }
            });
        });
        ui.add_space(6.0);

        // Tile 2: Audio quality, pause on exit, and hotkeys
        let (mut quality, mut pause_on_exit) = crate::mods::read_netease_config(root);
        let mut cfg_changed = false;
        theme::bento_tile(ui, theme::BentoTint::Sky, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Audio Quality: ")
                        .size(tokens::CAPTION + 0.5)
                        .strong()
                        .color(theme::text()),
                );
                for (q, label) in [(0u8, "Standard 128k"), (1u8, "High 320k"), (2u8, "Lossless FLAC")] {
                    if widgets::pill(ui, quality == q, label) && quality != q {
                        quality = q;
                        cfg_changed = true;
                    }
                }
                ui.add_space(tokens::M);
                if widgets::toggle(ui, &mut pause_on_exit) {
                    cfg_changed = true;
                }
                ui.label(
                    RichText::new("Auto-pause on vehicle exit")
                        .size(tokens::CAPTION + 0.5)
                        .color(theme::text()),
                );
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Usage: In a vehicle, set the in-game radio to Off to start NetEase playlists. Press F5 (or RB+D-Pad Left) for the overlay, Alt+P play/pause, Alt+Left/Right skip tracks.",
                )
                .size(tokens::CAPTION)
                .color(theme::text_muted()),
            );
        });
        if cfg_changed {
            match crate::mods::write_netease_config(root, quality, pause_on_exit) {
                Ok(()) => app.notice = Some("Saved NetEaseRadio config to mods\\NetEaseRadio\\config.ini.".to_string()),
                Err(err) => app.notice = Some(err),
            }
        }
    });
}

fn custom_mods_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Third-Party Mod List (mods\\)"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "One-click install: drag and drop a .zip archive, .dll / .asi file, or mod folder onto this window, or use the buttons below. Companion .ini configs are preserved, and each mod can be toggled or deleted independently.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            if widgets::glow_button(
                ui,
                app.mods.root.is_some(),
                "+ Import Mod (ZIP / DLL / ASI)",
                eframe::egui::vec2(236.0, 34.0),
                false,
            )
            .clicked()
            {
                app.mods.open_import_dialog();
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "Import Mod Folder...").clicked() {
                app.mods.open_import_folder_dialog();
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "Open mods Folder").clicked()
                && let Some(root) = &app.mods.root
            {
                let dir = crate::mods::mods_dir(root);
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "Refresh").clicked() {
                let game = app.settings.game_path();
                let root = crate::picker::launcher_dir();
                app.mods.refresh(game.as_deref(), root.as_deref());
            }
        });

        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut app.settings.options.disable_all_custom_mods);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("Clean Launch: temporarily pause all third-party custom mods (useful for crash troubleshooting)")
                    .color(if app.settings.options.disable_all_custom_mods {
                        theme::warn()
                    } else {
                        theme::text_muted()
                    })
                    .size(tokens::BODY),
            );
        });

        if let Some((msg, ok)) = &app.mods.status {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(msg)
                    .color(if *ok { theme::good() } else { theme::warn() })
                    .size(tokens::CAPTION),
            );
        }

        ui.add_space(tokens::M);
        let list = app.mods.custom_mods.clone();
        if list.is_empty() {
            ui.label(
                RichText::new("No DLL/ASI mods found in mods\\. Click \"+ Import Mod\" above to install one.")
                    .color(theme::text_muted())
                    .size(tokens::BODY),
            );
        } else {
            let mut toggle_idx: Option<usize> = None;
            let mut delete_idx: Option<usize> = None;
            for (idx, item) in list.iter().enumerate() {
                let kb = item.size as f64 / 1024.0;
                let size_str = if kb >= 1024.0 {
                    format!("{:.2} MB", kb / 1024.0)
                } else {
                    format!("{kb:.0} KB")
                };
                ui.horizontal_wrapped(|ui| {
                    if item.builtin {
                        widgets::chip(
                            ui,
                            if item.enabled { Status::Good } else { Status::Warn },
                            if item.enabled { "Built-in · On" } else { "Built-in · Off" },
                            "Managed by the Trainer / Co-op page",
                        );
                    } else {
                        let mut en = item.enabled;
                        widgets::toggle(ui, &mut en);
                        if en != item.enabled {
                            toggle_idx = Some(idx);
                        }
                    }
                    ui.add_space(tokens::XS);
                    ui.label(
                        RichText::new(&item.name)
                            .strong()
                            .color(if item.enabled { theme::text() } else { theme::text_muted() })
                            .size(tokens::BODY),
                    );
                    ui.label(
                        RichText::new(format!("({size_str})"))
                            .color(theme::text_muted())
                            .size(tokens::CAPTION),
                    );
                    if !item.builtin {
                        ui.add_space(tokens::S);
                        let confirm_id = eframe::egui::Id::new("custom_mod_del_confirm");
                        let armed: Option<String> = ui.ctx().data(|d| d.get_temp(confirm_id));
                        let is_armed = armed.as_deref() == Some(item.name.as_str());
                        if is_armed {
                            if widgets::secondary_button(ui, true, "Confirm Delete?").clicked() {
                                ui.ctx().data_mut(|d| d.remove_temp::<String>(confirm_id));
                                delete_idx = Some(idx);
                            }
                            if widgets::pill(ui, false, "Cancel") {
                                ui.ctx().data_mut(|d| d.remove_temp::<String>(confirm_id));
                            }
                        } else if widgets::secondary_button(ui, true, "Delete").clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(confirm_id, item.name.clone()));
                        }
                    }
                });
                ui.add_space(tokens::XS);
            }
            if let Some(i) = toggle_idx {
                app.mods.toggle_custom_mod(i);
            }
            if let Some(i) = delete_idx {
                app.mods.delete_custom_mod(i);
            }
        }
    });
}

fn subtitles_card(app: &mut App, ui: &mut Ui, root: Option<&std::path::Path>) {
    let check = app.subtitles.check;
    let busy = app.subtitles.busy;
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle(
            "Radio / Lyrics / Ambient / Police Live Subtitles (GtaSub v1.5 + Veyra GameSub)",
        ));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "Optional component (not bundled in the main archive): integrates the pre-packaged GtaSub v1.5 engine (no pip setup required) for radio/podcasts, karaoke-style lyrics, ambient/phone dialogue, and police scanner subtitles. Starts and stops with the game.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // Status chips
        ui.horizontal_wrapped(|ui| {
            widgets::chip(
                ui,
                if check.runtime { Status::Good } else { Status::Warn },
                if check.runtime {
                    "GtaSub v1.5 Installed"
                } else {
                    "Engine Not Installed"
                },
                "data\\gamesub\\GtaSub.exe and pre-packaged GameSub runtime",
            );
            ui.add_space(tokens::S);
            widgets::chip(
                ui,
                if check.any_db() { Status::Good } else { Status::Warn },
                if check.any_db() {
                    "Subtitle DB Ready"
                } else {
                    "No Subtitle DB Downloaded"
                },
                "Install at least one official subtitle database (radio DB recommended)",
            );
        });

        ui.add_space(tokens::S);

        // Enable toggle, position, and language
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut app.settings.subtitles_enabled);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(if app.settings.subtitles_enabled {
                    if check.ready() {
                        "Enabled: runs local audio recognition and renders subtitles on launch"
                    } else {
                        "Enabled (complete Step 1 runtime install and Step 2 database download below first)"
                    }
                } else {
                    "Disabled: subtitle recognition does not run on launch (zero background usage)"
                })
                .color(if app.settings.subtitles_enabled && !check.ready() {
                    theme::warn()
                } else {
                    theme::text_muted()
                })
                .size(tokens::BODY),
            );
        });

        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Position: ").color(theme::text_muted()).size(tokens::CAPTION));
            if ui
                .selectable_label(app.settings.subtitles_top, "Top Center (recommended)")
                .clicked()
            {
                app.settings.subtitles_top = true;
            }
            if ui
                .selectable_label(!app.settings.subtitles_top, "Bottom Center")
                .clicked()
            {
                app.settings.subtitles_top = false;
            }
            ui.add_space(tokens::M);
            ui.label(RichText::new("Language: ").color(theme::text_muted()).size(tokens::CAPTION));
            if ui
                .selectable_label(app.settings.subtitles_bilingual, "Bilingual")
                .clicked()
            {
                app.settings.subtitles_bilingual = true;
            }
            if ui
                .selectable_label(!app.settings.subtitles_bilingual, "Single Language")
                .clicked()
            {
                app.settings.subtitles_bilingual = false;
            }
        });

        ui.add_space(tokens::S);

        // Step 1: Runtime installation
        ui.horizontal_wrapped(|ui| {
            let btn_label = if check.runtime {
                "Reinstall / Update GtaSub v1.5.6 & Engine"
            } else {
                "Step 1: Install GtaSub v1.5.6 + Pre-packaged Engine (97.9 MB)"
            };
            if ui
                .add_enabled(!busy && root.is_some(), eframe::egui::Button::new(btn_label))
                .clicked()
                && let Some(dir) = root
            {
                app.subtitles.install_runtime(dir.to_path_buf());
            }
            if let Some(dir) = root {
                let gs_dir = crate::subtitles::gamesub_root(dir);
                if ui.button("Open Subtitle Folder").clicked() {
                    let _ = std::fs::create_dir_all(&gs_dir);
                    let _ = std::process::Command::new("explorer").arg(&gs_dir).spawn();
                }
                if ui.button("Rescan Folder").clicked() {
                    app.subtitles.force_refresh(Some(dir));
                }
                if ui.button("Baidu Netdisk Mirror").clicked() {
                    crate::app_update::open_url(crate::subtitles::GTASUB_PAN_URL);
                }
            }
        });

        ui.add_space(tokens::XS);

        // Step 2: Optional database downloads (auto-detected even if extracted manually)
        ui.label(
            RichText::new("Step 2: Download official subtitle databases (source: k1447266100-alt/GtaSub v1.5.6, mirror code: 9qgw)")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            for kind in crate::subtitles::DbKind::ALL {
                let installed = check.has_db(kind);
                let text = if installed {
                    format!("Installed · {}", kind.label())
                } else {
                    format!("Download {}", kind.label())
                };
                if ui
                    .add_enabled(!busy && root.is_some(), eframe::egui::Button::new(text))
                    .clicked()
                    && let Some(dir) = root
                {
                    app.subtitles.install_db(dir.to_path_buf(), kind);
                }
            }
        });

        if let Some((msg, ok)) = &app.subtitles.status {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(msg)
                    .color(if *ok { theme::good() } else { theme::bad() })
                    .size(tokens::CAPTION),
            );
        }
    });
}

fn header(ui: &mut Ui) {
    ui.label(tokens::title("In-Game Trainer (GHST / Menyoo DX12)"));
    ui.add_space(tokens::XS);
    ui.label(
        RichText::new(
            "Two built-in trainers: GHST (F4 · recommended default) and Menyoo DX12 (Insert · DX12 overlay).\n\
             Only one trainer can be active at a time; the unselected one is automatically renamed to .disabled (including bin\\dxgi.dll) to prevent hook conflicts.",
        )
        .color(theme::text_muted())
        .size(tokens::BODY),
    );
}

fn status_row(app: &mut App, ui: &mut Ui) {
    use crate::mods::TrainerMode;
    let check = app.mods.check;
    let mode = app.settings.trainer_mode;
    let ready = check.ready_for(mode);
    ui.horizontal_wrapped(|ui| {
        widgets::chip(
            ui,
            if check.dll { Status::Good } else { Status::Bad },
            if check.dll {
                "GHST (F4) Ready"
            } else {
                "Missing GHST"
            },
            "mods\\ghst-trainer.dll (or .disabled)",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if check.menyoo {
                Status::Good
            } else {
                Status::Warn
            },
            if check.menyoo {
                "Menyoo DX12 (Insert) Ready"
            } else {
                "Menyoo Not Present"
            },
            "bin\\dxgi.dll (or .disabled) and bin\\menyooStuff\\rvas.json",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if mode == TrainerMode::Off {
                Status::Warn
            } else if ready {
                Status::Good
            } else {
                Status::Bad
            },
            &format!("Toggle Hotkey: {}", mode.hotkey()),
            "Press this key in-game to open the trainer menu",
        );
    });

    if !ready {
        ui.add_space(tokens::XS);
        let missing = match mode {
            TrainerMode::Ghst => "mods\\ghst-trainer.dll",
            TrainerMode::Menyoo => "bin\\dxgi.dll or bin\\menyooStuff\\rvas.json",
            TrainerMode::Off => "",
        };
        ui.label(
            RichText::new(format!(
                "Missing file(s): {missing} (verify the archive was fully extracted and not quarantined by antivirus)."
            ))
            .color(theme::bad())
            .size(tokens::CAPTION),
        );
    }

    if let Some((text, ok)) = &app.mods.status {
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(text)
                .color(if *ok { theme::good() } else { theme::bad() })
                .size(tokens::CAPTION),
        );
    }

    ui.add_space(tokens::S);
    ui.horizontal_wrapped(|ui| {
        for choice in [
            TrainerMode::Ghst,
            TrainerMode::Menyoo,
            TrainerMode::Off,
        ] {
            let selected = app.settings.trainer_mode == choice;
            if ui.selectable_label(selected, choice.label()).clicked() && !selected {
                app.settings.trainer_mode = choice;
                app.settings.mods_enabled = choice != TrainerMode::Off;
                if let Some(root) = app.mods.root.clone() {
                    match crate::mods::sync_trainer_files(&root, choice) {
                        Ok(()) => {
                            let tip = format!(
                                "Switched to \"{}\" (mods\\ state synced automatically).",
                                choice.label()
                            );
                            app.mods.status = Some((tip, true));
                        }
                        Err(e) => {
                            app.mods.status = Some((format!("Failed to switch trainer state: {e}"), false));
                        }
                    }
                    let gd = app.mods.game_dir.clone();
                    app.mods.refresh(gd.as_deref(), Some(&root));
                }
            }
        }
    });
    if app.settings.trainer_mode == TrainerMode::Menyoo {
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new("Menyoo DX12: Press Insert in-game to open, F6 to teleport to waypoint, Ctrl+F7 to hot-reload config (GHST disabled automatically; bin\\dxgi.dll isolated during shader precompile).")
                .color(theme::accent())
                .size(tokens::CAPTION),
        );
    }
}

fn controls_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Trainer Config & Shortcuts"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "These toggles directly update mods\\ghst-trainer.ini (effective on next launch). All 9 numpad quick-keys are disabled by default to prevent accidental triggers.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // 1. Money feature ([risky] money)
        let mut money = app.mods.money_enabled;
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut money);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("Enable Player > Money editor ([risky] money = yes; back up saves before editing)")
                    .color(if money { theme::warn() } else { theme::text_muted() })
                    .size(tokens::BODY),
            );
        });
        if money != app.mods.money_enabled {
            app.mods.set_money_enabled(money);
        }

        ui.add_space(tokens::S);

        // 2. Mission patches ([trainer] mission_patches)
        let mut mission = app.mods.mission_patches;
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut mission);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("Enable mission compatibility patches ([trainer] mission_patches = yes; recommended)")
                    .color(theme::text_muted())
                    .size(tokens::BODY),
            );
        });
        if mission != app.mods.mission_patches {
            app.mods.set_mission_patches(mission);
        }

        ui.add_space(tokens::M);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, app.mods.root.is_some(), "Open mods Folder").clicked()
                && let Some(root) = &app.mods.root
            {
                let dir = crate::mods::mods_dir(root);
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
            }
            ui.add_space(tokens::S);
            let ini_exists = app
                .mods
                .root
                .as_deref()
                .is_some_and(|root| crate::mods::config_path(root).is_file());
            if widgets::secondary_button(ui, ini_exists, "Edit ghst-trainer.ini").clicked()
                && let Some(root) = &app.mods.root
            {
                let ini = crate::mods::config_path(root);
                crate::app_update::open_url(&ini.display().to_string());
            }
            ui.add_space(tokens::S);
            let log_exists = app
                .mods
                .root
                .as_deref()
                .is_some_and(|root| crate::mods::log_path(root).is_file());
            if widgets::secondary_button(ui, log_exists, "View Runtime Log").clicked()
                && let Some(root) = &app.mods.root
            {
                let log = crate::mods::log_path(root);
                crate::app_update::open_url(&log.display().to_string());
            }
            if let Some((_, size)) = &app.mods.legacy_viper {
                let mb = *size as f64 / (1024.0 * 1024.0);
                ui.add_space(tokens::S);
                if widgets::secondary_button(
                    ui,
                    true,
                    &format!("Clean Legacy VIper Copy (free {mb:.0} MB)"),
                )
                .clicked()
                {
                    app.mods.clean_legacy_viper();
                }
            }
        });
    });
}

fn features_card(ui: &mut Ui) {
    const ITEMS: [(&str, &str); 8] = [
        ("Player & Money", "God mode, wanted level / never wanted, stamina and status toggles, plus Player > Money"),
        ("Characters & Companions", "Switch character models and spawn companions with live filtering by name or model ID"),
        ("Weapons & Ammo", "Grant all weapons, refill ammo, and weapon tweaks"),
        ("Vehicles / Boats / Aircraft", "Spawn cars, boats, and aircraft with Left/Right paging and instant typing filter"),
        ("Teleport System", "Teleport to landmarks or map waypoints"),
        ("World & Environment", "Time of day, weather, and world state controls"),
        ("Keyboard Controls", "F4 toggle; Up/Down (or Num 8/2) select; Left/Right (Num 4/6) adjust/page; Enter/5 confirm; Backspace/0 back; Tab/Shift+Tab switch tabs"),
        ("Gamepad Controls", "D-pad move, A confirm, B back, LB / RB switch 9 top tabs, Y jump to letter group"),
    ];

    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("9 Feature Tabs & Quick Controls"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new("Top tabs: Player, Character, Weapons, Vehicles, Boats, Aircraft, Teleport, World, Settings.")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::M);
        ui.columns(2, |columns| {
            for (i, (title, desc)) in ITEMS.iter().enumerate() {
                let col = &mut columns[i % 2];
                col.vertical(|ui| {
                    ui.label(RichText::new(*title).size(tokens::BODY).color(theme::text()));
                    ui.label(
                        RichText::new(*desc)
                            .size(tokens::CAPTION)
                            .color(theme::text_muted()),
                    );
                });
                col.add_space(tokens::S);
            }
        });
    });
}

fn about_card(ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("About & Tips"));
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(
                "GHST Trainer is adapted for the larp engine from ghstace/ghst-trainer (GPL-3.0).\n\
                 • Filtering tip: type the English name or model ID (e.g. Buffalo, Duke, Kalinga) to filter long lists; press Esc to clear.\n\
                 • Hotkey restore: to re-enable numpad shortcuts, click \"Edit ghst-trainer.ini\" above and change entries from off to a key name (e.g. spawn_vehicle = f8), then restart the game.\n\
                 • If F4 does not respond: verify the trainer is enabled above, confirm mods\\ghst-trainer.dll was not quarantined by antivirus, and fully restart the game.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
    });
}

//! Toolbox page: runtimes, frame limiter, power plans, and system checks.
//!
//! Every item on this page either **reads** state (OS version, runtimes, RTSS, power plan) or
//! performs a **reversible** action (switching power plan, launching RTSS, opening official download
//! pages). It never edits BIOS or firmware settings.

use eframe::egui::{self, RichText, Ui};

use crate::app::App;
use crate::toolbox::{self, Checks};
use crate::{theme, tokens, widgets};

pub fn page(app: &mut App, ui: &mut Ui) {
    app.ensure_toolbox_async();
    header(ui);
    notice(app, ui);
    if app.toolbox.is_none() {
        ui.add_space(tokens::L);
        ui.label(tokens::muted("Checking runtimes, power plans, and shader heap status in the background..."));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        return;
    }
    ui.add_space(tokens::M);
    overview(app, ui);
    ui.add_space(tokens::M);
    if ui.available_width() >= 860.0 {
        ui.columns(2, |cols| {
            runtimes(app, &mut cols[0]);
            cols[0].add_space(tokens::M);
            system(app, &mut cols[0]);

            frame_limit(app, &mut cols[1]);
            cols[1].add_space(tokens::M);
            power(app, &mut cols[1]);
        });
    } else {
        runtimes(app, ui);
        ui.add_space(tokens::M);
        system(app, ui);
        ui.add_space(tokens::M);
        frame_limit(app, ui);
        ui.add_space(tokens::M);
        power(app, ui);
    }
    ui.add_space(16.0);
}

fn header(ui: &mut Ui) {
    crate::ui_pages::header(
        ui,
        "Toolbox",
        "Everything outside graphics settings that affects frame pacing: runtimes, frame limiter, power plan, and OS version.",
    );
}

fn card_title(ui: &mut Ui, text: &str) {
    ui.label(tokens::subtitle(text));
    ui.add_space(tokens::S);
}

fn line(ui: &mut Ui, ok: bool, label: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if ok { "✓" } else { "×" })
                .color(if ok { theme::good() } else { theme::bad() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(label).color(theme::text()).size(tokens::BODY));
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail)
                    .color(theme::text_muted())
                    .size(tokens::CAPTION),
            );
        }
    });
}

/// Optional item: checkmark if present, subtle dot otherwise (not treated as an error).
fn optional_line(ui: &mut Ui, ok: bool, label: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if ok { "✓" } else { "·" })
                .color(if ok { theme::good() } else { theme::text_muted() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(label).color(theme::text()).size(tokens::BODY));
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail)
                    .color(theme::text_muted())
                    .size(tokens::CAPTION),
            );
        }
    });
}

fn overview(app: &mut App, ui: &mut Ui) {
    let Some(checks) = app.toolbox.clone() else {
        return;
    };
    theme::card(ui, |ui| {
        card_title(ui, "System Overview");
        line(ui, true, "OS", &checks.os);
        line(
            ui,
            !checks.plan.is_empty(),
            "Power Plan",
            if checks.plan.is_empty() {
                "Unavailable"
            } else {
                &checks.plan
            },
        );
        if let Some(pid) = app.game_pid {
            line(ui, true, "Game", &format!("Running (PID {pid})"));
        } else {
            line(ui, false, "Game", "Not running");
        }
        if checks.anticheat.is_empty() {
            line(ui, true, "Kernel Anti-Cheat", "No Tencent ACE / Riot Vanguard detected");
        } else {
            line(
                ui,
                false,
                "Kernel Anti-Cheat",
                &format!(
                    "Detected {}: if the game crashes with 0x80000003 after a few seconds, exit anti-cheat and reboot before launching",
                    checks.anticheat.join(", ")
                ),
            );
        }
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, true, "Recheck").clicked() {
                app.toolbox = None;
                app.ensure_toolbox_async();
                app.toolbox_notice = Some(("Rechecking runtimes and system settings in the background...".to_string(), true));
            }
            if widgets::secondary_button(ui, true, "Open Game Logs").clicked() {
                app.open_game_log_dir();
            }
            if widgets::secondary_button(ui, true, "Open Launcher Logs").clicked() {
                app.open_launcher_log_dir();
            }
            if widgets::secondary_button(ui, true, "Create Desktop Shortcut").clicked() {
                match toolbox::create_desktop_shortcut() {
                    Ok(p) => {
                        app.toolbox_notice = Some((
                            format!("Created desktop shortcut: {}", p.display()),
                            true,
                        ));
                    }
                    Err(e) => {
                        app.toolbox_notice = Some((e, false));
                    }
                }
            }
        });
    });
}

fn notice(app: &App, ui: &mut Ui) {
    if let Some((text, ok)) = &app.toolbox_notice {
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(text)
                .color(if *ok { theme::good() } else { theme::bad() })
                .size(tokens::CAPTION),
        );
    }
}

fn runtimes(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "Runtimes");
        line(
            ui,
            checks.vc_x64,
            "VC++ 2015-2022 (64-bit)",
            if checks.vc_x64 { "Installed" } else { "Missing - games or mods may crash" },
        );
        line(
            ui,
            checks.vc_x86,
            "VC++ 2015-2022 (32-bit)",
            if checks.vc_x86 { "Installed" } else { "Missing - bundled helper tools may fail to start" },
        );
        line(
            ui,
            checks.dotnet8,
            ".NET 8 Desktop Runtime",
            if checks.dotnet8 { "Installed" } else { "Missing - required by tools like DeltaNFD" },
        );
        line(
            ui,
            checks.webview2,
            "Edge WebView2 Runtime (Optional)",
            if checks.webview2 {
                "Installed"
            } else {
                "Not installed (GHST Trainer does not require WebView2)"
            },
        );
        ui.add_space(tokens::S);
        ui.label(
            RichText::new("Install any missing runtime below (no launcher restart required; accept the UAC prompt).")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, !checks.vc_x64, "Install VC++ x64").clicked() {
                crate::app_update::open_url(toolbox::VC_X64);
            }
            if widgets::secondary_button(ui, !checks.vc_x86, "Install VC++ x86").clicked() {
                crate::app_update::open_url(toolbox::VC_X86);
            }
            if widgets::secondary_button(ui, !checks.dotnet8, "Install .NET 8").clicked() {
                crate::app_update::open_url(toolbox::DOTNET8);
            }
            if widgets::secondary_button(ui, !checks.webview2, "Install WebView2").clicked() {
                crate::app_update::open_url(toolbox::WEBVIEW2_URL);
            }
        });
    });
}

fn system(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "System Optimization");
        ui.label(
            RichText::new(
                "These three toggles write reversible Windows registry values. Some apply immediately; others need a reboot.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        toggle(
            app,
            ui,
            "Hardware-Accelerated GPU Scheduling",
            "Offloads VRAM scheduling to the GPU (HwSchMode). Recommended on 12 GB+ GPUs; requires a reboot.",
            checks.hw_sched.map(|v| v == 2),
            toolbox::set_hw_sched,
        );
        toggle(
            app,
            ui,
            "Windows Game Mode",
            "Reduces background OS activity while the game is in the foreground.",
            checks.game_mode.map(|v| v == 1),
            toolbox::set_game_mode,
        );
        toggle(
            app,
            ui,
            "Background Capture (Game DVR)",
            "Keeps the video encoder active when enabled; turn off if you do not record gameplay.",
            checks.game_dvr.map(|v| v == 1),
            toolbox::set_game_dvr,
        );
        if app.gpu == crate::host::GpuVendor::Nvidia {
            ui.add_space(tokens::M);
            ui.separator();
            ui.add_space(tokens::S);
            let recommended = crate::smooth_motion::recommended_shader_heap_mb(app.vram_bytes);
            let current_text = match checks.nv_shader_heap_mb {
                Some(mb) => format!("Current {mb} MiB (expanded)"),
                None => "Default 512 MiB (expanding helps prevent 0x887A0005 device removal)".to_string(),
            };
            line(
                ui,
                checks.nv_shader_heap_mb.is_some_and(|cur| recommended.is_none_or(|r| cur >= r)),
                "NVIDIA Shader Heap (0x001ABC0F)",
                &current_text,
            );
            ui.label(
                RichText::new(
                    "Auto-configured based on VRAM (<=8 GB -> 1024 MiB, 12-16 GB -> 2048 MiB, 24 GB+ -> 4096 MiB). You can also override it below.",
                )
                .color(theme::text_muted())
                .size(tokens::CAPTION),
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                let bin_dir = app
                    .victory_exe
                    .as_deref()
                    .and_then(std::path::Path::parent)
                    .map(std::path::Path::to_path_buf)
                    .or_else(|| crate::picker::launcher_dir().map(|d| d.join("bin")));
                let auto_label = match recommended {
                    Some(mb) => format!("Auto for VRAM ({mb} MiB)"),
                    None => "Auto for VRAM".to_string(),
                };
                if widgets::secondary_button(ui, recommended.is_some(), &auto_label).clicked()
                    && let Some(mb) = recommended
                {
                    match crate::smooth_motion::set_shader_heap_mb(mb) {
                        Ok(msg) => {
                            if let Some(dir) = &bin_dir {
                                let _ = std::fs::write(dir.join("shader-heap.txt"), mb.to_string());
                            }
                            app.toolbox = Some(toolbox::read());
                            app.toolbox_notice = Some((format!("{msg} (takes effect next launch)"), true));
                        }
                        Err(error) => app.toolbox_notice = Some((format!("Failed to apply: {error}"), false)),
                    }
                }
                for mb in [1024u32, 2048u32, 4096u32] {
                    if widgets::secondary_button(ui, true, &format!("Set {mb} MiB")).clicked() {
                        match crate::smooth_motion::set_shader_heap_mb(mb) {
                            Ok(msg) => {
                                if let Some(dir) = &bin_dir {
                                    let _ = std::fs::write(dir.join("shader-heap.txt"), mb.to_string());
                                }
                                app.toolbox = Some(toolbox::read());
                                app.toolbox_notice = Some((format!("{msg} (takes effect next launch)"), true));
                            }
                            Err(error) => {
                                app.toolbox_notice = Some((format!("Failed to apply: {error}"), false));
                            }
                        }
                    }
                }
            });
        }
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            match &checks.delta {
                Some(exe) => {
                    if widgets::secondary_button(ui, true, "Open DeltaNFD (GPU / ReBar / System Tools)").clicked() {
                        match toolbox::start_delta(exe) {
                            Ok(()) => app.toolbox_notice = Some(("DeltaNFD started.".to_string(), true)),
                            Err(error) => app.toolbox_notice = Some((error, false)),
                        }
                    }
                }
                None => {
                    if widgets::secondary_button(ui, true, "Download DeltaNFD").clicked() {
                        crate::app_update::open_url("https://github.com/DRXiaoXi/DeltaNFD/releases");
                    }
                }
            }
        });
    });
}

/// Toggle row displaying current state and an Enable/Disable button.
fn toggle(
    app: &mut App,
    ui: &mut Ui,
    name: &str,
    why: &str,
    value: Option<bool>,
    set: fn(bool) -> Result<(), String>,
) {
    ui.add_space(tokens::XS);
    ui.horizontal(|ui| {
        let on = value.unwrap_or(false);
        ui.label(
            RichText::new(if on { "✓" } else { "×" })
                .color(if on { theme::good() } else { theme::text_muted() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(name).color(theme::text()).size(tokens::BODY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if on { "Disable" } else { "Enable" };
            if widgets::secondary_button(ui, true, label).clicked() {
                match set(!on) {
                    Ok(()) => {
                        app.toolbox = Some(toolbox::read());
                        app.toolbox_notice = Some((format!("{name}: {}.", if on { "disabled" } else { "enabled" }), true));
                    }
                    Err(error) => app.toolbox_notice = Some((error, false)),
                }
            }
        });
    });
    ui.label(
        RichText::new(why)
            .color(theme::text_muted())
            .size(tokens::CAPTION),
    );
}

fn frame_limit(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "Frame Limiter & Latency");
        line(
            ui,
            checks.rtss.is_some(),
            "RTSS (RivaTuner Statistics Server)",
            if checks.rtss.is_some() {
                if checks.rtss_running {
                    "Installed and running"
                } else {
                    "Installed, not running"
                }
            } else {
                "Not installed"
            },
        );
        ui.label(
            RichText::new(
                "Capping FPS flattens frame times: set the cap to (refresh rate - 3) so the GPU stays off its power limit and jitter drops noticeably. Start RTSS before launching the game.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if let Some(path) = &checks.rtss {
                if widgets::secondary_button(ui, !checks.rtss_running, "Launch RTSS").clicked() {
                    match toolbox::start_rtss(path) {
                        Ok(()) => {
                            app.toolbox_notice = Some(("RTSS started (check your system tray).".to_string(), true));
                            app.toolbox = Some(toolbox::read());
                        }
                        Err(error) => app.toolbox_notice = Some((error, false)),
                    }
                }
            } else if widgets::secondary_button(ui, true, "Open RTSS Download Page").clicked() {
                crate::app_update::open_url("https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/");
            }
        });
    });
}

fn power(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "Power & Scheduling");
        line(
            ui,
            !checks.plan.is_empty(),
            "Active Plan",
            if checks.plan.is_empty() { "Unavailable" } else { &checks.plan },
        );
        ui.label(
            RichText::new(
                "Balanced aggressively downclocks the CPU, causing uneven frame times. Desktops (and plugged-in laptops) should use High Performance; switch back when on battery.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if let Some((guid, name)) = &checks.ultimate
                && widgets::secondary_button(ui, checks.plan_guid != *guid, name).clicked()
            {
                switch(app, guid, name);
            }
            if let Some((guid, name)) = &checks.high
                && widgets::secondary_button(ui, checks.plan_guid != *guid, name).clicked()
            {
                switch(app, guid, name);
            }
            if let Some(before) = app.toolbox_plan_before.clone()
                && widgets::secondary_button(ui, true, "Restore Previous Plan").clicked()
            {
                if toolbox::set_plan(&before).is_ok() {
                    app.toolbox = Some(toolbox::read());
                    app.toolbox_plan_before = None;
                    app.toolbox_notice = Some(("Restored previous power plan.".to_string(), true));
                } else {
                    app.toolbox_notice = Some(("Restore failed: plan may have been modified manually.".to_string(), false));
                }
            }
        });
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(
                "ReBar / Driver Settings: these live in BIOS and your GPU control panel. \
                 To enable ReBar, turn on Above 4G Decoding and Resizable BAR (or Smart Access Memory on AMD) in BIOS, \
                 then verify \"Resizable BAR: Yes\" in GPU-Z. Set driver power management to \"Prefer maximum performance\" and let RTSS handle the frame cap.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
    });
}

fn switch(app: &mut App, guid: &str, name: &str) {
    if app.toolbox_plan_before.is_none() {
        app.toolbox_plan_before = app
            .toolbox
            .as_ref()
            .map(|checks| checks.plan_guid.clone())
            .filter(|guid| !guid.is_empty());
    }
    match toolbox::set_plan(guid) {
        Ok(()) => {
            app.toolbox = Some(toolbox::read());
            app.toolbox_notice = Some((format!("Switched to \"{name}\"."), true));
        }
        Err(error) => app.toolbox_notice = Some((error, false)),
    }
}

/// Compact summary card shown on the Recommended page.
pub fn advice_card(app: &mut App, ui: &mut Ui) {
    // Cache once: toolbox::read() invokes cmd, reads registry, and scans drives C-H.
    if app.toolbox.is_none() {
        app.toolbox = Some(toolbox::read());
    }
    let checks: Checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "System Self-Check");
        line(
            ui,
            checks.vc_x64 && checks.vc_x86,
            "Runtimes",
            if checks.vc_x64 && checks.vc_x86 {
                "Complete"
            } else {
                "Missing VC++ runtimes - install them first"
            },
        );
        line(
            ui,
            checks.plan.contains("High") || checks.plan.contains("Ultimate"),
            "Power Plan",
            if checks.plan.is_empty() {
                "Unavailable"
            } else {
                &checks.plan
            },
        );
        optional_line(
            ui,
            checks.rtss.is_some(),
            "Frame Limiter",
            if checks.rtss.is_some() {
                "RTSS installed (helps flatten frame times)"
            } else {
                "RTSS not installed"
            },
        );
        ui.label(
            RichText::new("Optional: the game runs fine without RTSS, though it helps smooth out frame-time spikes.")
                .color(theme::text_faint())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "Open Toolbox").clicked() {
            app.tab = crate::app::Tab::Toolbox;
        }
    });
}

/// Keep `egui` explicitly referenced.
const _: fn() = || {
    let _ = egui::vec2(0.0, 0.0);
};

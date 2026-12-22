//! Standalone single-file Liquid-Glass Windows installer for JiangChe.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod payload;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, Shadow, Stroke, StrokeKind, Ui, pos2, vec2,
};

use install::{APP_BUILD, APP_DISPLAY_NAME, APP_EXE_NAME, APP_VERSION};
use payload::ExtractReport;

const WIN_W: f32 = 640.0;
const WIN_H: f32 = 460.0;

const BRAND: Color32 = Color32::from_rgb(0x4d, 0x7e, 0xfe);
const BRAND_LIGHT: Color32 = Color32::from_rgb(0x82, 0xb8, 0xff);
const EMERALD: Color32 = Color32::from_rgb(0x32, 0xd5, 0x83);
const DANGER: Color32 = Color32::from_rgb(0xf9, 0x70, 0x66);
const TEXT: Color32 = Color32::from_rgb(0xf3, 0xf5, 0xfa);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x9a, 0xa4, 0xb8);
const TEXT_FAINT: Color32 = Color32::from_rgb(0x66, 0x70, 0x85);

#[derive(Debug, Clone)]
enum WorkerMsg {
    Progress {
        fraction: f32,
        stage: String,
        detail: String,
    },
    Done {
        report: ExtractReport,
        migrated_files: u64,
        warn: Option<String>,
    },
    Failed(String),
}

enum Screen {
    Configure,
    Installing {
        fraction: f32,
        stage: String,
        detail: String,
        rx: Receiver<WorkerMsg>,
    },
    Finished {
        report: ExtractReport,
        migrated_files: u64,
        warn: Option<String>,
    },
    Error(String),
    UninstallConfirm,
    UninstallDone,
}

struct InstallerApp {
    screen: Screen,
    install_dir: PathBuf,
    dir_input: String,
    create_desktop: bool,
    create_start_menu: bool,
    migrate_legacy: bool,
    keep_saves_on_uninstall: bool,
    existing_version: Option<String>,
    payload_info: Option<payload::Trailer>,
    started_at: std::time::Instant,
    uninstall_error: Option<String>,
    launch_error: Option<String>,
}

impl InstallerApp {
    fn new(uninstall_mode: bool) -> Self {
        let install_dir = if uninstall_mode {
            install::read_existing_install_dir().unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .unwrap_or_else(install::default_install_dir)
            })
        } else {
            install::default_install_dir()
        };
        let dir_input = install_dir.to_string_lossy().to_string();
        let existing_version = install::read_existing_version();
        let payload_info = std::env::current_exe()
            .ok()
            .and_then(|p| payload::read_trailer(&p).ok().flatten());
        Self {
            screen: if uninstall_mode {
                Screen::UninstallConfirm
            } else {
                Screen::Configure
            },
            install_dir,
            dir_input,
            create_desktop: true,
            create_start_menu: true,
            migrate_legacy: true,
            keep_saves_on_uninstall: true,
            existing_version,
            payload_info,
            started_at: std::time::Instant::now(),
            uninstall_error: None,
            launch_error: None,
        }
    }

    fn sync_dir_from_input(&mut self) {
        let trimmed = self.dir_input.trim().trim_matches('"');
        if !trimmed.is_empty() {
            self.install_dir = PathBuf::from(trimmed);
        }
    }

    fn start_install(&mut self) {
        self.sync_dir_from_input();
        self.install_dir = install::ensure_not_drive_root(&self.install_dir);
        self.dir_input = self.install_dir.to_string_lossy().to_string();
        let dest = self.install_dir.clone();
        if dest.as_os_str().is_empty() {
            self.screen = Screen::Error("Please select a valid installation directory.".to_string());
            return;
        }
        if let Err(err) = install::check_not_locked(&dest) {
            self.screen = Screen::Error(err);
            return;
        }
        let Ok(self_exe) = std::env::current_exe() else {
            self.screen = Screen::Error("Unable to locate installer executable path.".to_string());
            return;
        };

        let do_desktop = self.create_desktop;
        let do_start_menu = self.create_start_menu;
        let do_migrate = self.migrate_legacy;
        let (tx, rx) = mpsc::channel();

        thread::Builder::new()
            .name("installer-worker".to_string())
            .spawn(move || {
                let _ = tx.send(WorkerMsg::Progress {
                    fraction: 0.02,
                    stage: "Verifying and extracting files…".to_string(),
                    detail: "Preparing stream decoder".to_string(),
                });
                let extract_res = payload::extract_payload(&self_exe, &dest, |u| {
                    let _ = tx.send(WorkerMsg::Progress {
                        fraction: 0.03 + u.fraction * 0.85,
                        stage: "Verifying and extracting files…".to_string(),
                        detail: u.current_file,
                    });
                });
                let report = match extract_res {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(WorkerMsg::Failed(e));
                        return;
                    }
                };

                let mut migrated = 0u64;
                let mut warnings = Vec::new();

                if do_migrate {
                    let _ = tx.send(WorkerMsg::Progress {
                        fraction: 0.90,
                        stage: "Checking legacy save migration…".to_string(),
                        detail: "Preserving user data".to_string(),
                    });
                    match install::migrate_legacy_data(&dest) {
                        Ok(n) => migrated = n,
                        Err(e) => warnings.push(format!("Migration notice: {e}")),
                    }
                }

                let _ = tx.send(WorkerMsg::Progress {
                    fraction: 0.95,
                    stage: "Registering shortcuts and uninstaller…".to_string(),
                    detail: dest.to_string_lossy().to_string(),
                });
                let est_kb = (self_exe.metadata().map(|m| m.len()).unwrap_or(500 * 1024 * 1024)
                    / 1024)
                    .min(u32::MAX as u64) as u32;
                if let Err(e) = install::register_installation(&dest, est_kb) {
                    warnings.push(format!("Registry notice: {e}"));
                }
                if let Err(e) = install::create_shortcuts(&dest, do_desktop, do_start_menu) {
                    warnings.push(format!("Shortcut notice: {e}"));
                }

                let warn = (!warnings.is_empty()).then(|| warnings.join("; "));
                let _ = tx.send(WorkerMsg::Done {
                    report,
                    migrated_files: migrated,
                    warn,
                });
            })
            .ok();

        self.screen = Screen::Installing {
            fraction: 0.02,
            stage: "Initializing installer…".to_string(),
            detail: "Preparing payload".to_string(),
            rx,
        };
    }

    fn poll_worker(&mut self) {
        let mut next: Option<Screen> = None;
        if let Screen::Installing {
            fraction,
            stage,
            detail,
            rx,
        } = &mut self.screen
        {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMsg::Progress {
                        fraction: f,
                        stage: s,
                        detail: d,
                    } => {
                        *fraction = f;
                        *stage = s;
                        *detail = d;
                    }
                    WorkerMsg::Done {
                        report,
                        migrated_files,
                        warn,
                    } => {
                        next = Some(Screen::Finished {
                            report,
                            migrated_files,
                            warn,
                        });
                    }
                    WorkerMsg::Failed(err) => {
                        next = Some(Screen::Error(err));
                    }
                }
            }
        }
        if let Some(screen) = next {
            self.screen = screen;
        }
    }

    fn launch_app_and_close(&mut self, ctx: &egui::Context) {
        let exe = self.install_dir.join(APP_EXE_NAME);
        if !exe.is_file() {
            self.launch_error = Some(format!("Launcher not found: {}", exe.display()));
            return;
        }
        match shell_open(&exe, Some(&self.install_dir)) {
            Ok(()) => {
                self.launch_error = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.launch_error = Some(err);
            }
        }
    }
}

fn shell_open(target: &Path, work_dir: Option<&Path>) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    let target_h = HSTRING::from(target.as_os_str());
    let dir_h = work_dir.map(|d| HSTRING::from(d.as_os_str()));
    let dir_ptr = dir_h.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &target_h,
            PCWSTR::null(),
            dir_ptr,
            SW_SHOWNORMAL,
        )
    };
    if ret.0 as isize <= 32 {
        return Err(format!(
            "Failed to launch {} (ShellExecute code {}). If UAC was cancelled, please retry.",
            target.display(),
            ret.0 as isize
        ));
    }
    Ok(())
}

fn prepare_window(ctx: &egui::Context, frame: &eframe::Frame) {
    let id = egui::Id::new("installer-window-prepared");
    if ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        return;
    }
    let info = ctx.input(|i| i.viewport().clone());
    if let (Some(monitor), Some(outer)) = (info.monitor_size, info.outer_rect) {
        let pos = pos2(
            ((monitor.x - outer.width()) / 2.0).max(0.0),
            ((monitor.y - outer.height()) / 2.0).max(0.0),
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
    }
    round_window_dwm(frame);
    ctx.data_mut(|d| d.insert_temp(id, true));
}

fn round_window_dwm(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = windows::Win32::Foundation::HWND(win.hwnd.get() as *mut core::ffi::c_void);
    const DWMWA_CORNER: i32 = 33;
    const DWMWA_BORDER: i32 = 34;
    const DWMWCP_ROUND: u32 = 2;
    const NO_BORDER: u32 = 0xFFFF_FFFE;
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_CORNER),
            std::ptr::from_ref(&DWMWCP_ROUND).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_BORDER),
            std::ptr::from_ref(&NO_BORDER).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

impl eframe::App for InstallerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.035, 0.043, 0.067, 1.0]
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        prepare_window(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_worker();
        if matches!(self.screen, Screen::Installing { .. }) {
            ctx.request_repaint();
        }

        let screen = ctx.content_rect();
        let t = self.started_at.elapsed().as_secs_f32();
        let painter = ui.painter().clone();
        paint_backdrop(&painter, screen, t);

        painter.rect_stroke(
            screen.shrink(0.5),
            CornerRadius::same(8),
            Stroke::new(1.0_f32, Color32::from_white_alpha(20)),
            StrokeKind::Inside,
        );

        let header = Rect::from_min_size(screen.min, vec2(screen.width(), 58.0));
        let drag_rect = Rect::from_min_max(header.min, pos2(header.right() - 84.0, header.bottom()));
        let drag_resp = ui.interact(drag_rect, ui.id().with("drag_bar"), egui::Sense::drag());
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let badge_c = pos2(header.left() + 34.0, header.center().y + 2.0);
        painter.circle_filled(badge_c, 15.0, BRAND.gamma_multiply(0.18));
        painter.circle_stroke(badge_c, 15.0, Stroke::new(1.2_f32, BRAND_LIGHT.gamma_multiply(0.55)));
        painter.text(
            badge_c,
            Align2::CENTER_CENTER,
            "JC",
            FontId::proportional(12.0),
            TEXT,
        );
        painter.text(
            pos2(header.left() + 60.0, header.center().y - 5.0),
            Align2::LEFT_CENTER,
            APP_DISPLAY_NAME,
            FontId::proportional(16.0),
            TEXT,
        );
        painter.text(
            pos2(header.left() + 60.0, header.center().y + 12.0),
            Align2::LEFT_CENTER,
            format!("v{APP_VERSION}  ·  {APP_BUILD}"),
            FontId::monospace(10.5),
            TEXT_MUTED,
        );

        let busy = matches!(self.screen, Screen::Installing { .. });
        let min_rect = Rect::from_min_size(pos2(header.right() - 72.0, header.top() + 16.0), vec2(26.0, 26.0));
        let close_rect = Rect::from_min_size(pos2(header.right() - 40.0, header.top() + 16.0), vec2(26.0, 26.0));
        let min_resp = ui.interact(min_rect, ui.id().with("win_min"), egui::Sense::click());
        if min_resp.hovered() {
            painter.rect_filled(min_rect, CornerRadius::same(8), Color32::from_white_alpha(20));
        }
        painter.line_segment(
            [pos2(min_rect.left() + 8.0, min_rect.center().y), pos2(min_rect.right() - 8.0, min_rect.center().y)],
            Stroke::new(1.4_f32, TEXT_MUTED),
        );
        if min_resp.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        let close_resp = ui.interact(close_rect, ui.id().with("win_close"), egui::Sense::click());
        if close_resp.hovered() && !busy {
            painter.rect_filled(close_rect, CornerRadius::same(8), DANGER.gamma_multiply(0.75));
        }
        let x_col = if busy {
            TEXT_FAINT
        } else if close_resp.hovered() {
            Color32::WHITE
        } else {
            TEXT_MUTED
        };
        let cx = close_rect.center();
        painter.line_segment([pos2(cx.x - 4.5, cx.y - 4.5), pos2(cx.x + 4.5, cx.y + 4.5)], Stroke::new(1.4_f32, x_col));
        painter.line_segment([pos2(cx.x + 4.5, cx.y - 4.5), pos2(cx.x - 4.5, cx.y + 4.5)], Stroke::new(1.4_f32, x_col));
        if close_resp.clicked() && !busy {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let card = Rect::from_min_max(
            pos2(screen.left() + 22.0, header.bottom() + 8.0),
            pos2(screen.right() - 22.0, screen.bottom() - 22.0),
        );
        paint_glass_card(&painter, card);

        let inner = card.shrink2(vec2(26.0, 22.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let body_ui = &mut child;

        match &self.screen {
            Screen::Configure => self.draw_configure(body_ui),
            Screen::Installing {
                fraction,
                stage,
                detail,
                ..
            } => draw_installing(body_ui, &painter, inner, *fraction, stage, detail, t),
            Screen::Finished {
                report,
                migrated_files,
                warn,
            } => {
                let report = report.clone();
                let migrated_files = *migrated_files;
                let warn = warn.clone();
                self.draw_finished(body_ui, &ctx, &report, migrated_files, warn.as_deref());
            }
            Screen::Error(err) => {
                let msg = err.clone();
                self.draw_error(body_ui, &msg);
            }
            Screen::UninstallConfirm => self.draw_uninstall_confirm(body_ui, &ctx),
            Screen::UninstallDone => draw_uninstall_done(body_ui, &ctx),
        }
    }
}

impl InstallerApp {
    fn draw_configure(&mut self, ui: &mut Ui) {
        let upgrade = install::is_upgrade_dir(&self.install_dir);
        let payload_mb = self
            .payload_info
            .map(|p| p.len as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);

        ui.horizontal(|ui| {
            let (badge_text, badge_col) = if upgrade {
                ("Lossless Upgrade", EMERALD)
            } else {
                ("Fresh Install", BRAND_LIGHT)
            };
            let tag_rect = ui
                .allocate_exact_size(vec2(126.0, 24.0), egui::Sense::hover())
                .0;
            ui.painter().rect(
                tag_rect,
                CornerRadius::same(12),
                badge_col.gamma_multiply(0.16),
                Stroke::new(1.0_f32, badge_col.gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                tag_rect.center(),
                Align2::CENTER_CENTER,
                badge_text,
                FontId::proportional(11.5),
                badge_col,
            );
            if let Some(old_ver) = &self.existing_version
                && upgrade
            {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Detected existing v{old_ver}"))
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            } else if payload_mb > 1.0 {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Single-file payload {payload_mb:.1} MB · zero external runtime"))
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            }
        });

        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(if upgrade {
                "Upgrade JiangChe to v5.2.0"
            } else {
                "Install JiangChe v5.2.0"
            })
            .size(22.0)
            .strong()
            .color(TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(if upgrade {
                "Updates launcher and engine binaries while preserving saves, .ini configs, custom mods, and user tracks."
            } else {
                "Choose an install directory. Drive roots automatically append \\JiangChe."
            })
            .size(12.5)
            .color(TEXT_MUTED),
        );

        ui.add_space(20.0);
        ui.label(
            egui::RichText::new("Install Directory")
                .size(12.0)
                .strong()
                .color(TEXT_MUTED),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let input_w = ui.available_width() - 98.0;
            let resp = ui.add_sized(
                [input_w, 34.0],
                egui::TextEdit::singleline(&mut self.dir_input)
                    .font(FontId::monospace(12.0))
                    .text_color(TEXT)
                    .margin(egui::Margin::symmetric(10, 8)),
            );
            if resp.changed() {
                self.sync_dir_from_input();
            }
            ui.add_space(6.0);
            if glass_button(ui, "Browse…", false, vec2(88.0, 34.0)).clicked()
                && let Some(folder) = rfd::FileDialog::new()
                    .set_title("Select JiangChe Install Directory")
                    .set_directory(&self.install_dir)
                    .pick_folder()
            {
                self.install_dir = install::normalize_picked_dir(&folder);
                self.dir_input = self.install_dir.to_string_lossy().to_string();
            }
        });

        ui.add_space(18.0);
        ui.checkbox(
            &mut self.create_desktop,
            egui::RichText::new("Create Desktop shortcut").size(13.0).color(TEXT),
        );
        ui.add_space(4.0);
        ui.checkbox(
            &mut self.create_start_menu,
            egui::RichText::new("Create Start Menu shortcuts and uninstaller entry")
                .size(13.0)
                .color(TEXT),
        );
        ui.add_space(4.0);
        let has_legacy = self.install_dir.join("data").is_dir();
        ui.checkbox(
            &mut self.migrate_legacy,
            egui::RichText::new(if has_legacy {
                "Migrate detected portable data\\ saves to Documents\\JiangChe\\data (originals kept)"
            } else {
                "Migrate portable data\\ saves to Documents\\JiangChe\\data if found"
            })
            .size(12.5)
            .color(if has_legacy { EMERALD } else { TEXT_MUTED }),
        );

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let no_payload = self.payload_info.is_none();
                ui.label(
                    egui::RichText::new(if no_payload {
                        "Note: debug stub without embedded payload"
                    } else {
                        "SHA-256 streaming verify · lossless upgrade"
                    })
                    .size(11.5)
                    .color(if no_payload { DANGER } else { TEXT_FAINT }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if upgrade { "Upgrade Now" } else { "Install Now" };
                    if glass_button(ui, label, true, vec2(150.0, 40.0)).clicked() {
                        self.start_install();
                    }
                });
            });
        });
    }

    fn draw_finished(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        report: &ExtractReport,
        migrated_files: u64,
        warn: Option<&str>,
    ) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 20.0, EMERALD.gamma_multiply(0.18));
            ui.painter().circle_stroke(
                r.center(),
                20.0,
                Stroke::new(1.6_f32, EMERALD),
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "✓",
                FontId::proportional(20.0),
                EMERALD,
            );
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Installation Complete")
                        .size(22.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "SHA-256 verified ({}…)",
                        report.sha256_hex_prefix
                    ))
                    .size(12.0)
                    .color(EMERALD),
                );
            });
        });

        ui.add_space(20.0);
        ui.horizontal(|ui| {
            stat_card(ui, "Files Written", report.files_written.to_string(), BRAND_LIGHT);
            ui.add_space(10.0);
            stat_card(ui, "Configs Kept", report.files_preserved.to_string(), EMERALD);
            ui.add_space(10.0);
            stat_card(ui, "Mods Updated", report.mods_updated_inplace.to_string(), TEXT);
            if migrated_files > 0 {
                ui.add_space(10.0);
                stat_card(ui, "Saves Migrated", migrated_files.to_string(), EMERALD);
            }
        });

        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(format!("Location: {}", self.install_dir.display()))
                .size(12.0)
                .color(TEXT_MUTED),
        );
        if let Some(w) = warn {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(w).size(11.5).color(DANGER));
        }
        if let Some(err) = &self.launch_error {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(err).size(11.5).color(DANGER));
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                if glass_button(ui, "Open Folder", false, vec2(118.0, 38.0)).clicked()
                    && let Err(err) = shell_open(&self.install_dir, None)
                {
                    self.launch_error = Some(err);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if glass_button(ui, "Launch JiangChe", true, vec2(168.0, 40.0)).clicked() {
                        self.launch_app_and_close(ctx);
                    }
                    ui.add_space(8.0);
                    if glass_button(ui, "Done", false, vec2(84.0, 40.0)).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
    }

    fn draw_error(&mut self, ui: &mut Ui, message: &str) {
        ui.add_space(28.0);
        ui.label(
            egui::RichText::new("Installation Failed")
                .size(22.0)
                .strong()
                .color(DANGER),
        );
        ui.add_space(12.0);
        ui.add(egui::Label::new(egui::RichText::new(message).size(13.0).color(TEXT)).wrap());
        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
            ui.horizontal(|ui| {
                if glass_button(ui, "Change Folder", false, vec2(130.0, 38.0)).clicked() {
                    self.screen = Screen::Configure;
                }
                ui.add_space(8.0);
                if glass_button(ui, "Retry", true, vec2(110.0, 38.0)).clicked() {
                    self.start_install();
                }
            });
        });
    }

    fn draw_uninstall_confirm(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.add_space(18.0);
        ui.label(
            egui::RichText::new("Uninstall JiangChe")
                .size(22.0)
                .strong()
                .color(TEXT),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("Program files will be removed from: {}", self.install_dir.display()))
                .size(12.5)
                .color(TEXT_MUTED),
        );
        ui.add_space(18.0);
        ui.checkbox(
            &mut self.keep_saves_on_uninstall,
            egui::RichText::new("Keep saves and personal settings (Recommended)")
                .size(13.5)
                .color(EMERALD),
        );
        if let Some(err) = &self.uninstall_error {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(err).size(12.0).color(DANGER));
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
            ui.horizontal(|ui| {
                if glass_button(ui, "Uninstall", true, vec2(124.0, 38.0)).clicked() {
                    match install::perform_uninstall(
                        &self.install_dir,
                        self.keep_saves_on_uninstall,
                    ) {
                        Ok(()) => self.screen = Screen::UninstallDone,
                        Err(e) => self.uninstall_error = Some(e),
                    }
                }
                ui.add_space(8.0);
                if glass_button(ui, "Cancel", false, vec2(88.0, 38.0)).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}

fn draw_installing(
    ui: &mut Ui,
    painter: &egui::Painter,
    inner: Rect,
    fraction: f32,
    stage: &str,
    detail: &str,
    t: f32,
) {
    let center = pos2(inner.center().x, inner.top() + 104.0);
    painter.circle_stroke(center, 34.0, Stroke::new(1.5_f32, Color32::from_white_alpha(26)));
    let segs = 22usize;
    let start = t * 3.4;
    let span = std::f32::consts::PI * 1.2;
    for i in 0..segs {
        let f0 = i as f32 / segs as f32;
        let f1 = (i + 1) as f32 / segs as f32;
        let a0 = start + span * f0;
        let a1 = start + span * f1;
        let p0 = pos2(center.x + 34.0 * a0.cos(), center.y + 34.0 * a0.sin());
        let p1 = pos2(center.x + 34.0 * a1.cos(), center.y + 34.0 * a1.sin());
        painter.line_segment(
            [p0, p1],
            Stroke::new(2.8_f32, BRAND_LIGHT.gamma_multiply(f1 * f1)),
        );
    }
    let pct = (fraction.clamp(0.0, 1.0) * 100.0).round() as u32;
    painter.text(
        center,
        Align2::CENTER_CENTER,
        format!("{pct}%"),
        FontId::monospace(14.0),
        TEXT,
    );

    painter.text(
        pos2(inner.center().x, inner.top() + 174.0),
        Align2::CENTER_CENTER,
        stage,
        FontId::proportional(19.0),
        TEXT,
    );
    painter.text(
        pos2(inner.center().x, inner.top() + 204.0),
        Align2::CENTER_CENTER,
        truncate_middle(detail, 54),
        FontId::monospace(11.5),
        TEXT_MUTED,
    );

    let track = Rect::from_min_size(
        pos2(inner.left() + 18.0, inner.top() + 244.0),
        vec2(inner.width() - 36.0, 5.0),
    );
    painter.rect_filled(track, CornerRadius::same(3), Color32::from_white_alpha(22));
    let fw = track.width() * fraction.clamp(0.0, 1.0);
    if fw > 0.5 {
        painter.rect_filled(
            Rect::from_min_size(track.min, vec2(fw, track.height())),
            CornerRadius::same(3),
            BRAND,
        );
    }

    let _ = ui;
}

fn draw_uninstall_done(ui: &mut Ui, ctx: &egui::Context) {
    ui.add_space(44.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("Uninstall Complete")
                .size(22.0)
                .strong()
                .color(EMERALD),
        );
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Thank you for using JiangChe. Preserved saves will be detected automatically if you reinstall.")
                .size(13.0)
                .color(TEXT_MUTED),
        );
        ui.add_space(36.0);
        if glass_button(ui, "Close", true, vec2(124.0, 38.0)).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
}

fn stat_card(ui: &mut Ui, label: &str, value: String, color: Color32) {
    let size = vec2(126.0, 68.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(14),
        Color32::from_white_alpha(12),
        Stroke::new(1.0_f32, Color32::from_white_alpha(24)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        pos2(rect.left() + 14.0, rect.top() + 26.0),
        Align2::LEFT_CENTER,
        value,
        FontId::monospace(20.0),
        color,
    );
    ui.painter().text(
        pos2(rect.left() + 14.0, rect.top() + 48.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.5),
        TEXT_MUTED,
    );
}

fn glass_button(ui: &mut Ui, label: &str, primary: bool, size: egui::Vec2) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let fill = if primary {
        if pressed {
            Color32::from_rgb(0xe0, 0xe7, 0xf6)
        } else if hovered {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(242, 245, 252, 238)
        }
    } else if pressed {
        Color32::from_white_alpha(30)
    } else if hovered {
        Color32::from_white_alpha(24)
    } else {
        Color32::from_white_alpha(12)
    };
    let border = if primary {
        Stroke::new(1.0_f32, if hovered { BRAND_LIGHT } else { Color32::WHITE })
    } else {
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha(if hovered { 48 } else { 26 }),
        )
    };
    let fg = if primary {
        Color32::from_rgb(0x0c, 0x10, 0x19)
    } else {
        TEXT
    };
    ui.painter().rect(
        rect,
        CornerRadius::same((size.y * 0.5) as u8),
        fill,
        border,
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        fg,
    );
    resp
}

fn paint_backdrop(painter: &egui::Painter, rect: Rect, t: f32) {
    let top = Color32::from_rgb(0x08, 0x0b, 0x12);
    let bot = Color32::from_rgb(0x10, 0x16, 0x24);
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bot);
    mesh.colored_vertex(rect.right_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(egui::Shape::mesh(mesh));

    let dx = (t * 0.4).sin() * 24.0;
    let orb1 = pos2(rect.left() + 120.0 + dx, rect.top() + 80.0);
    let orb2 = pos2(rect.right() - 100.0 - dx, rect.bottom() - 60.0);
    for r in [210.0_f32, 140.0, 85.0] {
        painter.circle_filled(orb1, r, BRAND.gamma_multiply(0.065));
        painter.circle_filled(orb2, r * 0.9, BRAND_LIGHT.gamma_multiply(0.05));
    }
}

fn paint_glass_card(painter: &egui::Painter, rect: Rect) {
    let radius = CornerRadius::same(22);
    let shadow = Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    painter.add(shadow.as_shape(rect, radius));
    painter.rect(
        rect,
        radius,
        Color32::from_rgba_unmultiplied(18, 22, 35, 195),
        Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
        StrokeKind::Inside,
    );
    let sheen = Rect::from_min_max(
        pos2(rect.left() + 26.0, rect.top() + 1.0),
        pos2(rect.right() - 26.0, rect.top() + 2.5),
    );
    painter.rect_filled(sheen, CornerRadius::same(2), BRAND_LIGHT.gamma_multiply(0.28));
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 6 {
        return s.to_string();
    }
    let head_len = (max_chars - 3) / 2;
    let tail_len = max_chars - 3 - head_len;
    let head: String = s.chars().take(head_len).collect();
    let tail: String = s.chars().skip(count - tail_len).collect();
    format!("{head}…{tail}")
}

fn install_fonts(ctx: &egui::Context) {
    const NAME: &str = "Noto Sans SC";
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        NAME.to_owned(),
        egui::FontData::from_static(include_bytes!(
            "../../jiangche-launcher/assets/NotoSansSC-Regular.otf"
        ))
        .into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(NAME.to_owned());
    }
    ctx.set_fonts(fonts);
}

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../jiangche-launcher/assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn run_with_renderer(renderer: eframe::Renderer, uninstall_mode: bool) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("JiangChe Setup")
        .with_inner_size([WIN_W, WIN_H])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(false);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "jiangche-setup",
        options,
        Box::new(move |creation| {
            install_fonts(&creation.egui_ctx);
            let mut visuals = egui::Visuals::dark();
            visuals.override_text_color = Some(TEXT);
            visuals.widgets.inactive.bg_fill = Color32::from_white_alpha(14);
            visuals.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_white_alpha(26));
            creation.egui_ctx.set_visuals(visuals);
            Ok(Box::new(InstallerApp::new(uninstall_mode)))
        }),
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--verify-payload") {
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("VERIFY_FAIL: cannot resolve exe path: {e}");
                std::process::exit(1);
            }
        };
        match payload::verify_payload(&exe) {
            Ok(report) => {
                let msg = format!(
                    "VERIFY_OK payload_bytes={} files={} uncompressed_bytes={} sha256_prefix={}\n",
                    report.payload_len,
                    report.file_count,
                    report.total_uncompressed,
                    report.sha256_hex_prefix
                );
                let _ = std::fs::write(std::env::temp_dir().join("jiangche-verify-payload.log"), &msg);
                print!("{msg}");
                std::process::exit(0);
            }
            Err(e) => {
                let msg = format!("VERIFY_FAIL: {e}\n");
                let _ = std::fs::write(std::env::temp_dir().join("jiangche-verify-payload.log"), &msg);
                eprintln!("{msg}");
                std::process::exit(1);
            }
        }
    }

    let uninstall_mode = args.iter().any(|a| a == "--uninstall");

    if run_with_renderer(eframe::Renderer::Glow, uninstall_mode).is_err() {
        let _ = run_with_renderer(eframe::Renderer::Wgpu, uninstall_mode);
    }
}

//! `anyxboxx-launcher`: the graphical launcher a player double-clicks. It checks the setup,
//! verifies the game folder, preloads VIctory's shader cache, picks a profile for the host and the
//! GPU, and starts the game through the same steps as `anyxboxx run`.
//!
//! GUI library: egui through eframe (pure Rust, no C++ binding, no installer). The window is a
//! handful of pages with a log and progress bars, which immediate-mode egui draws in a few hundred
//! lines, and it renders through the OS's own graphics API. The alternative, raw Win32 through the
//! `windows` crate, would have meant hand-written message loops and control layout for the same
//! pages, for no gain in what the launcher does. The logic stays in plain modules that the window
//! only calls, so the tests never need a window.

// No console window in release builds: the children's output goes to the log drawer.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod advice;
mod anim;
mod app;
mod app_check;
mod app_launch;
mod app_update;
mod bar;
mod cache;
mod cover;
mod darner_sync;
mod detached;
mod diag_analyzer;
mod diag_bundle;
mod env;
mod folders_sync;
mod format;
mod home;
mod hero_frames;
mod host;
mod hw_profile;
mod icon;
mod jelly_glass;
mod larp_direct;
// Shared with build.rs / examples/make_icon.rs: `ico_res::res` is build-only and
// `icon_image::ico_file` is generator-only, so they appear unused in the main binary.
#[allow(dead_code)]
mod ico_res;
#[allow(dead_code)]
mod icon_image;
mod job;
mod launch;
mod launch_progress;
mod player_board;
mod loglevel;
mod manifest;
mod memory;
mod mfg_state;
mod mnk;
mod noconsole;
mod nvgpu;
mod nvprofile;
mod options;
mod pad;
mod picker;
mod mods;
mod music;
mod lyrics;
mod pipelines;
mod dlss5;
mod portwatch;
mod portwatch_board;
mod ui_portwatch;
mod ui_music;
mod toolbox;
mod telemetry;
mod ui_coop;
mod ui_diag;
mod ui_mods;
mod ui_toolbox;
mod userdata;
mod policy;
mod processes;
mod profile;
mod progress;
mod saves;
mod session;
mod setup;
mod shade;
mod smooth_motion;
mod splash;
mod specs;
mod splash_frames;
mod store;
mod subtitles;
mod theme;
mod toast;
mod tokens;
mod ui;
mod ui_advice;
mod ui_chrome;
mod ui_home;
mod ui_launch;
mod ui_manifest;
mod ui_options;
mod ui_pages;
mod ui_play;
mod ui_states;
mod ui_update;
mod update;
mod verify;
mod video;
mod warm_state;
mod widgets;
mod window_bar;

use eframe::egui;

/// Maintenance flags: `--make-update <dir>` builds a patch (manifest + changed files);
/// `--serve <port> [dir]` serves a patch folder over HTTP.
/// The launcher requires administrator privileges (game dir writes, power plan, driver settings).
/// If not elevated, relaunch via `runas` (single UAC prompt) and exit this instance.
/// Returns `true` immediately when already elevated.
fn ensure_admin() -> bool {
    // SAFETY: queries only the current process token.
    if unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() } {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let params: Vec<String> = std::env::args().skip(1).collect();
    let params = params.join(" ");
    let file = windows::core::HSTRING::from(exe.as_os_str());
    let args = windows::core::HSTRING::from(params);
    // SAFETY: both HSTRINGs stay valid for the call; HINSTANCE > 32 indicates success.
    let raised = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("runas"),
            &file,
            &args,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    raised.0 as isize <= 32
}

fn admin_and_exit() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    let mut mode: Option<String> = None;
    let mut values: Vec<String> = Vec::new();
    let mut version = String::new();
    let mut notes = String::new();
    let mut url = String::new();
    let mut announcement = String::new();
    while let Some(arg) = args.next() {
        if arg == "--set-exe-icon" {
            let Some(path) = args.next() else {
                eprintln!("Usage: --set-exe-icon <exe path>");
                return Some(2);
            };
            let outcome = icon::patch_exe(std::path::Path::new(&path));
            // Release builds have no console; write result to temp dir for verification.
            let log = std::env::temp_dir().join("jiangche-seticon.log");
            let line = match &outcome {
                Ok(()) => format!("ok: {path}"),
                Err(error) => format!("failed: {path}: {error}"),
            };
            let _ = std::fs::write(&log, line);
            return Some(if outcome.is_ok() { 0 } else { 1 });
        }
        match arg.as_str() {
            "--make-update" | "--make-announce" | "--serve" | "--check-update"
            | "--apply-update" | "--engine-report"
                if mode.is_none() =>
            {
                mode = Some(arg)
            }
            "--version" => version = args.next().unwrap_or_default(),
            "--notes" => notes = args.next().unwrap_or_default(),
            "--url" => url = args.next().unwrap_or_default(),
            "--announcement" => announcement = args.next().unwrap_or_default(),
            _ => values.push(arg),
        }
    }
    let mode = mode?;
    let value = values.first().cloned().unwrap_or_default();
    // Direct update (repair/self-check): `--apply-update [url]`.
    if mode == "--apply-update" {
        let root = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let sources = if value.is_empty() {
            update::sources_from_dir(&root)
        } else {
            vec![value]
        };
        let log = std::env::temp_dir().join("jiangche-update.log");
        let line = match update::fetch_first(&sources) {
            Err(error) => format!("Failed to fetch manifest: {error}"),
            Ok((manifest, url)) => {
                let stale = manifest.stale(&root);
                let base = update::base_of(&url);
                let mut done = 0;
                let mut failed = Vec::new();
                for entry in &stale {
                    let target = root.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
                    match update::download_file(&base, entry, &target) {
                        Ok(_) => done += 1,
                        Err(error) => failed.push(format!("{}: {error}", entry.path)),
                    }
                }
                if failed.is_empty() {
                    format!("Update complete: {done} files (version {})", manifest.version)
                } else {
                    format!("Updated {done}, {} failed:\n{}", failed.len(), failed.join("\n"))
                }
            }
        };
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.starts_with("Update complete") { 0 } else { 1 });
    }
    // Self-check: `--engine-report` asks the engine how many pipelines remain and writes %TEMP%\jiangche-engine.log.
    // Ask the engine directly so users can tell whether remaining counts are stale ledger entries or real work.
    if mode == "--engine-report" {
        let line = match engine_report() {
            Ok(text) => text,
            Err(error) => format!("Failed: {error}"),
        };
        let log = std::env::temp_dir().join("jiangche-engine.log");
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.starts_with("Failed") { 1 } else { 0 });
    }
    // Self-check: `--check-update [url]`, writes result to %TEMP%\jiangche-update.log.
    if mode == "--check-update" {
        let root = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let sources = if value.is_empty() {
            update::sources_from_dir(&root)
        } else {
            vec![value]
        };
        let log = std::env::temp_dir().join("jiangche-update.log");
        let line = match update::fetch_first(&sources) {
            Err(error) => format!("Failed to fetch manifest: {error}"),
            Ok((manifest, url)) => {
                let stale = manifest.stale(&root);
                format!(
                    "URL {url} ({} sources)\nLatest version {} ({})\n{} files to update{}",
                    sources.len(),
                    manifest.version,
                    manifest.notes,
                    stale.len(),
                    if stale.is_empty() { " (up to date)" } else { "" }
                )
            }
        };
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.contains("Failed") || line.starts_with("No ") { 1 } else { 0 });
    }
    // Release builds have no console: log to temp directory before exiting.
    let log = std::env::temp_dir().join("jiangche-update.log");
    let say = |text: String| {
        let _ = std::fs::write(&log, &text);
        eprintln!("{text}");
    };
    let root = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    if mode == "--serve" {
        let port = value.parse::<u16>().unwrap_or(8080);
        // Optional second argument is the served directory; defaults to the launcher directory.
        let served = values
            .get(1)
            .map(std::path::PathBuf::from)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(|| root.clone());
        say(format!("--serve port {port}, dir {}", served.display()));
        if let Err(error) = update::serve(&served, port) {
            say(format!("Failed: {error}"));
            return Some(1);
        }
        return Some(0);
    }
    // --make-announce <dir>: writes an announcement-only manifest without file hashes.
    // Used when large packages live on external hosts so the launcher prompts instead of auto-downloading.
    if mode == "--make-announce" {
        // Default `--version` to `about::BUILD` so users already on this build are not nagged.
        // Setting it higher would nag users who already installed the latest release.
        if version.is_empty() {
            version = crate::about::BUILD.to_string();
        }
        if url.is_empty() {
            say("Failed: --make-announce requires --url (download link)".to_string());
            return Some(2);
        }
        let out = if value.is_empty() {
            root.join("update")
        } else {
            std::path::PathBuf::from(&value)
        };
        let manifest = update::Manifest {
            version: version.clone(),
            notes: notes.clone(),
            announcement: if announcement.is_empty() { notes.clone() } else { announcement.clone() },
            url: Some(url.clone()),
            files: Vec::new(),
        };
        match std::fs::create_dir_all(&out)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                serde_json::to_string_pretty(&manifest)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        std::fs::write(out.join(update::MANIFEST), text).map_err(|e| e.to_string())
                    })
            }) {
            Ok(()) => {
                say(format!("ok: announcement manifest written to {}", out.join(update::MANIFEST).display()));
                Some(0)
            }
            Err(error) => {
                say(format!("Failed: {error}"));
                Some(1)
            }
        }
    } else {
    // --make-update <dir>
    let out = if value.is_empty() {
        root.join("update")
    } else {
        std::path::PathBuf::from(&value)
    };
    let version = if version.is_empty() {
        "dev".to_string()
    } else {
        version
    };
    match update::make_update(&root, &out, &version, &notes) {
        Ok(manifest) => {
            say(format!(
                "ok: {} files, manifest written to {}",
                manifest.files.len(),
                out.join(update::MANIFEST).display()
            ));
            Some(0)
        }
        Err(error) => {
            say(format!("Failed: {error}"));
            Some(1)
        }
    }
    }
}

/// `--engine-report`: builds the launch environment from current settings and queries remaining pipelines.
fn engine_report() -> Result<String, String> {
    let root = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .ok_or("Launcher directory not found")?;
    let profiles = crate::profile::Profiles::embedded().map_err(|error| error.to_string())?;
    let settings = crate::store::current_path()
        .as_deref()
        .and_then(crate::store::load)
        .map(crate::store::Stored::into_settings)
        .unwrap_or_default();
    let host = crate::host::detect_host();
    let adapters = crate::host::enumerate_adapters().ok();
    let gpu = adapters
        .as_deref()
        .map_or(crate::host::GpuVendor::Unknown, crate::host::vendor_of);
    let profile = profiles.select(host, gpu);
    let prebuilt = crate::larp_direct::find_larp_exe(&root)
        .unwrap_or_else(|| root.join("bin").join("victory.exe"));
    let plan = crate::session::make_plan(
        &settings,
        &root,
        prebuilt.is_file().then_some(prebuilt.as_path()),
        profile,
    )
    .map_err(|error| error.to_string())?;
    let exe = plan.victory_path.clone().ok_or("Engine executable not found (bin\\JiangCheVI.exe)")?;
    let engine = crate::pipelines::probe(&exe, &plan.env, std::time::Duration::from_secs(25))
        .ok_or("Engine did not return stats (failed to start or timed out)")?;
    Ok(format!(
        "Engine {}: {} known, {} built, {} skipped, {} remaining",
        exe.display(),
        engine.known,
        engine.made,
        engine.bad,
        engine.to_make
    ))
}

/// Release builds have no console: log and show a native Win32 dialog on fatal startup errors.
fn show_fatal_error(title: &str, body: &str) {
    let _ = std::fs::write(std::env::temp_dir().join("jiangche-startup-error.log"), body);
    let title_w = windows::core::HSTRING::from(title);
    let body_w = windows::core::HSTRING::from(body);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            &body_w,
            &title_w,
            windows::Win32::UI::WindowsAndMessaging::MB_OK
                | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

fn build_viewport() -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("JiangChe")
        .with_inner_size([1600.0, 900.0])
        .with_min_inner_size([1180.0, 720.0])
        .with_decorations(false)
        .with_resizable(true);
    if let Some(icon) = icon::window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    viewport
}

fn run_with_renderer(renderer: eframe::Renderer) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: build_viewport(),
        renderer,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "jiangche-gta6",
        options,
        Box::new(|creation| {
            theme::install_fonts(&creation.egui_ctx);
            theme::apply(&creation.egui_ctx);
            let mut state = app::App::new()?;
            state.apply_args(app_launch::parse_args(std::env::args().skip(1)));
            Ok(Box::new(state))
        }),
    )
}

fn main() -> eframe::Result {
    // Persist panic diagnostics in %TEMP%\jiangche-panic.log and show an error dialog.
    // Saves crash info to %TEMP%\jiangche-panic.log and displays a native error dialog.
    std::panic::set_hook(Box::new(|info| {
        let text = format!(
            "{info}\n\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        let _ = std::fs::write(std::env::temp_dir().join("jiangche-panic.log"), &text);
        show_fatal_error(
            "JiangChe Startup Error",
            &format!("An internal error occurred. Log saved to %TEMP%\\jiangche-panic.log:\n\n{info}"),
        );
    }));
    // Relaunch elevated (UAC prompt) if not already running as admin.
    if !ensure_admin() {
        return Ok(());
    }
    if let Some(code) = admin_and_exit() {
        std::process::exit(code);
    }
    // Overwrite-only upgrades via installer; online self-update is disabled.

    // Prefer lightweight OpenGL (Glow); fall back to DirectX 12 (Wgpu) if OpenGL fails on Win11 25H2/26H2 or hybrid GPUs.
    // Automatically falls back to DirectX 12 (Wgpu) to avoid failing to open on affected systems.
    match run_with_renderer(eframe::Renderer::Glow) {
        Ok(()) => Ok(()),
        Err(glow_err) => {
            let _ = std::fs::write(
                std::env::temp_dir().join("jiangche-renderer-fallback.log"),
                format!("Glow failed, falling back to Wgpu (DX12): {glow_err}\n"),
            );
            match run_with_renderer(eframe::Renderer::Wgpu) {
                Ok(()) => Ok(()),
                Err(wgpu_err) => {
                    let msg = format!(
                        "Failed to initialize graphics (tried OpenGL and DX12):\n\n\
                         OpenGL (Glow): {glow_err}\n\
                         DX12 (Wgpu): {wgpu_err}\n\n\
                         Please update your GPU driver and try again.\n\
                         Details saved to %TEMP%\\jiangche-startup-error.log"
                    );
                    show_fatal_error("JiangChe Failed to Start", &msg);
                    Err(wgpu_err)
                }
            }
        }
    }
}

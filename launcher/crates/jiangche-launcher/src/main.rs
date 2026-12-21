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
// 这两个模块和 build.rs / examples/make_icon.rs 共用同一份源码：`ico_res::res`
// 只有构建期用，`icon_image::ico_file` 只有生成图标时用，在二进制里自然「没人用」。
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

/// 维护用：`--make-update <目录>` 生成补丁（清单 + 变过的文件）；
/// `--serve <端口> [目录]` 把补丁目录用 HTTP 发出去。普通玩家用不到这两个参数。
/// 这个程序天生要管理员：写游戏目录、改电源计划、读显卡与运行库。
/// 双击时如果没提权，就用 `runas` 重新拉起自己（UAC 弹一次），然后把这一份关掉。
/// 已经有权限就直接返回 `true`，不打扰。
fn ensure_admin() -> bool {
    // SAFETY: 只查当前进程的令牌。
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
    // SAFETY: 两个字符串都在调用期间有效；返回值是 HINSTANCE，> 32 表示成功。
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
                eprintln!("用法：--set-exe-icon <exe 路径>");
                return Some(2);
            };
            let outcome = icon::patch_exe(std::path::Path::new(&path));
            // release 版没有控制台，结果写进临时目录，方便核对。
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
    // 直接更新（修包/自检用）：`--apply-update [地址]`。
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
            Err(error) => format!("取清单失败：{error}"),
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
                    format!("更新完成：{done} 个文件（版本 {}）", manifest.version)
                } else {
                    format!("更新了 {done} 个，{} 个失败：\n{}", failed.len(), failed.join("\n"))
                }
            }
        };
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.starts_with("更新完成") { 0 } else { 1 });
    }
    // 自检：`--engine-report` 问引擎「还要做几条」，写进 %TEMP%\jiangche-engine.log。
    // 玩家说「还有几百条没做」时，让他跑这一条，把日志发过来就能判断是账本多算还是真的没做。
    if mode == "--engine-report" {
        let line = match engine_report() {
            Ok(text) => text,
            Err(error) => format!("失败：{error}"),
        };
        let log = std::env::temp_dir().join("jiangche-engine.log");
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.starts_with("失败") { 1 } else { 0 });
    }
    // 自检：`--check-update [地址]`，把结果写进 %TEMP%\jiangche-update.log。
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
            Err(error) => format!("取清单失败：{error}"),
            Ok((manifest, url)) => {
                let stale = manifest.stale(&root);
                format!(
                    "地址 {url}（共 {} 个源）\n最新版本 {}（{}）\n需要更新 {} 个文件{}",
                    sources.len(),
                    manifest.version,
                    manifest.notes,
                    stale.len(),
                    if stale.is_empty() { "，已经是最新" } else { "" }
                )
            }
        };
        let _ = std::fs::write(&log, &line);
        eprintln!("{line}");
        return Some(if line.contains("失败") || line.starts_with("没有") { 1 } else { 0 });
    }
    // release 版没有控制台：结果写一份日志到临时目录，再退出。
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
        // 第二个参数是目录；不给就发启动器自己所在的那个（也就是玩家的包目录）。
        let served = values
            .get(1)
            .map(std::path::PathBuf::from)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(|| root.clone());
        say(format!("--serve 端口 {port}，目录 {}", served.display()));
        if let Err(error) = update::serve(&served, port) {
            say(format!("失败：{error}"));
            return Some(1);
        }
        return Some(0);
    }
    // --make-announce <目录>：只写一份「有新版本，去网盘下载」的清单，不带文件哈希。
    // 大文件放夸克/网盘、不花对象存储流量时用这个；启动器只弹公告，不自动下载。
    if mode == "--make-announce" {
        // 不写 `--version` 就用**本机版本**（`about::BUILD`）：公告的版本号本来就该等于
        // 新包自己的版本，写高了会让「已经装了最新版的人」也收到更新提示。
        if version.is_empty() {
            version = crate::about::BUILD.to_string();
        }
        if url.is_empty() {
            say("失败：--make-announce 需要 --url（网盘分享链接）".to_string());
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
                say(format!("ok: 公告清单写到 {}", out.join(update::MANIFEST).display()));
                Some(0)
            }
            Err(error) => {
                say(format!("失败：{error}"));
                Some(1)
            }
        }
    } else {
    // --make-update <目录>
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
                "ok: {} 个文件，清单写到 {}",
                manifest.files.len(),
                out.join(update::MANIFEST).display()
            ));
            Some(0)
        }
        Err(error) => {
            say(format!("失败：{error}"));
            Some(1)
        }
    }
    }
}

/// `--engine-report`：按玩家当前的设置拼一次启动环境，问引擎「还要做几条」。
fn engine_report() -> Result<String, String> {
    let root = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .ok_or("找不到程序目录")?;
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
    let exe = plan.victory_path.clone().ok_or("找不到引擎主程序（bin\\JiangCheVI.exe）")?;
    let engine = crate::pipelines::probe(&exe, &plan.env, std::time::Duration::from_secs(25))
        .ok_or("引擎没有回统计（可能起不来或超时）")?;
    Ok(format!(
        "引擎 {}：认得 {} 条，做过 {} 条，放弃 {} 条，还要做 {} 条",
        exe.display(),
        engine.known,
        engine.made,
        engine.bad,
        engine.to_make
    ))
}

/// Release 版没有控制台：出错或崩溃时既写日志又弹原生 Win32 提示框，绝不静默闪退。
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
    // 崩溃也要留下线索：release 版没有控制台，panic 默认只往一个看不见的 stderr 写。
    // 玩家报「点一下就没了」时，让他在 %TEMP%\jiangche-panic.log 拿这份记录并直接弹窗提示。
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
    // 没有管理员权限就重新拉起自己（UAC 一次），本进程直接退出。
    if !ensure_admin() {
        return Ok(());
    }
    if let Some(code) = admin_and_exit() {
        std::process::exit(code);
    }
    // Overwrite-only upgrades via installer; online self-update is disabled.

    // 优先使用轻量 OpenGL (Glow)；在 Win11 25H2/26H2 或混合双显 OpenGL ICD 异常时
    // 自动无缝回退到 DirectX 12 (Wgpu)，杜绝「双击直接打不开」。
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

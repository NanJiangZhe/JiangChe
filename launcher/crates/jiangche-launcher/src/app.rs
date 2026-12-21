//! The window's state and the actions behind its buttons. Long work (folder checks, VIctory's
//! translate and game) runs on threads; this module drains their results once per frame.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use crate::app_check::ManifestState;
use crate::app_launch::Banner;
use crate::cache;
use crate::host::{self, Adapter, GpuVendor, Host};
use crate::job::{self, Event, Step};
use crate::launch;
use crate::launch_progress::{self, Stage, Tracker};
use crate::manifest::Outcome;
use crate::picker::{self, Pick};
use crate::pipelines::{self, Ledger};
use crate::processes::Tasklist;
use crate::profile::{Profile, Profiles};
use crate::progress::{Progress, Summary};
use crate::session::{self, Settings};
use crate::setup::{self, Item};
use crate::splash::Splash;
use crate::store::{self, Stored};
use crate::toast::Toasts;
use crate::verify::Report;

/// Lines kept in the log view.
const LOG_CAPACITY: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    /// Graphics recommendations: hardware score and suggested preset table.
    Advice,
    Setup,
    Files,
    /// Saves: location, count, export, and import.
    Saves,
    Shaders,
    Play,
    /// Mods & cheats: VIper loader and trainer settings.
    Mods,
    /// Standalone custom mod manager (scan/import/toggle/delete third-party DLLs under `mods\`).
    CustomMods,
    /// Built-in co-op multiplayer (6-digit room code, UDP P2P hole-punching/relay, host-managed vehicles/NPCs).
    Coop,
    /// Toolbox: runtimes, FPS cap, power plan, and system self-check.
    Toolbox,
    /// Engine leaderboard (PortWatch community live board).
    Leaderboard,
    /// FPS benchmark estimator (PortWatch community samples).
    FpsTest,
    /// Performance and stutter diagnostics (live graphs + post-session report).
    Diagnostics,
}

/// The game folder check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verify {
    NotRun,
    Running,
    Done(Report),
    Failed(String),
}

/// A job running on its thread, whether it is the shader step, its stages and its cancel switch.
pub struct Running {
    pub events: Receiver<Event>,
    pub shaders_only: bool,
    pub stages: Vec<Stage>,
    pub cancel: Arc<AtomicBool>,
    /// "Skip warm" switch on the launch screen: stops the warm step and proceeds into the game.
    pub skip_warm: Arc<AtomicBool>,
    /// Mouse/keyboard mapper helper: started with this launch and stopped when `Running` drops.
    pub mnk: crate::mnk::Running,
    /// Radio subtitles background recognizer: started with the game and stopped on exit/cancel.
    pub subtitles: crate::subtitles::Running,
    /// Experimental DLSS 5 temp-file guard: cleans up `bin\ReShade.ini` and hardlinks on exit/cancel.
    pub dlss5: crate::dlss5::Running,
}

pub struct App {
    pub repo: Option<PathBuf>,
    /// Prebuilt `victory.exe` passed via `--victory-exe`: skips the cargo build and needs no repo.
    pub victory_exe: Option<PathBuf>,
    pub profiles: Profiles,
    pub host: Host,
    pub gpu: GpuVendor,
    pub adapter_name: Option<String>,
    /// Dedicated VRAM of the primary GPU in bytes (0 = detection failed).
    pub vram_bytes: u64,
    /// CPU model / threads / RAM input for graphics recommendations.
    pub specs: crate::specs::Specs,
    /// Full 6-item hardware detection report (CPU/dGPU/iGPU/RAM/cores/VRAM).
    pub hw_report: crate::hw_profile::HardwareReport,
    /// FPS estimate inferred from engine curves and local hardware.
    pub fps_estimate: crate::hw_profile::FpsEstimate,
    /// Tailored engine recommendation for local hardware.
    pub hw_rec: crate::hw_profile::AdaptiveRecommendation,
    /// Active subtab on the Mods page (0 = Menyoo, 1 = Radio subtitles, 2 = Mod catalog).
    pub mods_subtab: u8,
    /// Confirmation dialog state when switching ray-tracing tier (`Some(1)` full RT, `Some(0)` Route A).
    pub rt_confirm_pending: Option<u8>,
    adapters: Option<Vec<Adapter>>,
    pub setup: Vec<Item>,
    pub settings: Settings,
    pub tab: Tab,
    pub verify: Verify,
    pub(crate) verify_rx: Option<Receiver<Result<Report, String>>>,
    pub(crate) verify_started: Option<std::time::Instant>,
    /// The optional SHA-256 manifest job; it never gates PLAY.
    pub manifest: ManifestState,
    pub(crate) manifest_rx: Option<Receiver<Outcome>>,
    pub running: Option<Running>,
    pub log: VecDeque<String>,
    pub summary: Summary,
    pub notice: Option<String>,
    /// Set when the game is up and the launcher may close (see `keep_open_after_launch`).
    pub close_requested: bool,
    pub confirm_clean: bool,
    pub cache_dir: Option<PathBuf>,
    pub splash: Splash,
    /// Splash animation clip (frame-by-frame playback).
    pub splash_clip: crate::video::Clip,
    /// Home hero visual animation clip (separate instance from splash).
    pub hero_clip: crate::video::Clip,
    pub toasts: Toasts,
    /// The step the running job is on (`Building VIctory`, `Running the game`...).
    pub step: Option<String>,
    /// Number of pipelines planned to warm this launch (shown on the launch screen).
    pub plan_warm_left: Option<u64>,
    pub drawer_open: bool,
    /// Whether the right-side launch settings drawer is open.
    pub settings_open: bool,
    /// Active section inside the settings drawer.
    pub settings_section: crate::ui_options::Section,
    /// Whether the advanced settings panel is expanded.
    pub advanced_open: bool,
    /// Whether the shader cache folder holds something (looked at every couple of seconds).
    pub cache_ready: bool,
    pub cache_checked_at: f64,
    /// Controller detected in XInput slot (`None` = none, polled every 2 s).
    pub pad: Option<String>,
    pub(crate) pad_checked_at: f64,
    /// Engine pipeline ledger: how many pipelines were built (`None` = never warmed).
    pub pipelines: Option<Ledger>,
    /// Drawn pipelines from prior sessions not yet built (`None` = no pipelines dir).
    pub backlog: Option<crate::pipelines::Backlog>,
    /// Engine own pipeline summary (`warm --limit 0`).
    pub engine: Option<crate::pipelines::Engine>,
    /// Cache key of the last engine probe (re-probe only when exe/cache/env changes).
    pub(crate) engine_key: Option<String>,
    /// Count of pre-translated shaders under `<cache_dir>\shaders`.
    pub translated_shaders: u64,
    /// Measured cache folder size (`cache::describe`), refreshed only on change/warm/clean.
    pub cache_info: Option<crate::cache::CacheInfo>,
    /// Background receiver measuring cache disk usage without blocking the UI thread.
    pub(crate) cache_info_rx: Option<Receiver<crate::cache::CacheInfo>>,
    /// All shader caches found across local drives (including legacy leftovers).
    pub scanned_caches: Option<Vec<crate::cache::FoundCache>>,
    pub(crate) scanned_caches_rx: Option<Receiver<Vec<crate::cache::FoundCache>>>,
    /// PortWatch community snapshot (fetched in background with cache/bundle fallback).
    pub portwatch: Option<crate::portwatch::Snapshot>,
    pub(crate) portwatch_rx: Option<Receiver<crate::portwatch::Snapshot>>,
    /// Whether PortWatch has already been queried once this session.
    pub portwatch_tried: bool,
    pub board: Option<crate::portwatch_board::LeaderboardData>,
    pub player_board: crate::player_board::PlayerBoardState,
    pub(crate) board_rx: Option<Receiver<Result<crate::portwatch_board::LeaderboardData, String>>>,
    pub board_tried: bool,
    pub board_error: Option<String>,
    pub board_filter: String,
    pub board_playable_only: bool,
    pub fps_samples: Option<crate::portwatch_board::FpsSamplesData>,
    pub(crate) fps_samples_rx: Option<Receiver<Result<crate::portwatch_board::FpsSamplesData, String>>>,
    pub fps_samples_tried: bool,
    pub fps_samples_error: Option<String>,
    pub fps_selected_gpu: String,
    pub fps_gpu_query: String,
    pub fps_rt_on: bool,
    pub fps_proof_only: bool,
    /// User data folder (`%LOCALAPPDATA%\JiangChe GTA VI`) for save backups and settings.
    pub user_dir: Option<std::path::PathBuf>,
    /// Launcher background music player.
    pub music: crate::music::Music,
    /// State for the Mods & Cheats page.
    pub mods: crate::mods::ModsState,
    pub subtitles: crate::subtitles::State,
    pub dlss5: crate::dlss5::State,
    /// System status read by the Toolbox page (loaded on open or button click).
    pub toolbox: Option<crate::toolbox::Checks>,
    toolbox_rx: Option<Receiver<crate::toolbox::Checks>>,
    /// Power plan active before switching, used by Restore.
    pub toolbox_plan_before: Option<String>,
    /// Last Toolbox action result: `(message, succeeded)`.
    pub toolbox_notice: Option<(String, bool)>,
    /// Album cover texture for the current track `(track_index, texture)`.
    pub cover: Option<(usize, eframe::egui::TextureHandle)>,
    /// Track index already attempted for cover loading so missing covers do not re-decode per frame.
    pub cover_tried: Option<usize>,
    /// Tracks whether the window was already minimized for launch so we do not send it every frame.
    pub(crate) minimized: bool,
    /// Request restoring and focusing the window after the game exits.
    pub(crate) restore_requested: bool,
    /// User clicked Later on the update banner for this session.
    pub(crate) announcement_dismissed: bool,
    /// Whether the Saves page has auto-scanned once.
    pub(crate) saves_loaded: bool,
    /// Last mtime written/synced for `darner-settings.txt`.
    pub(crate) darner_settings_mtime: Option<std::time::SystemTime>,
    /// Latest mtime across `settings.ini / menu_style.ini / controls.ini` (1 s live bidirectional sync).
    pub(crate) larp_ini_mtime: Option<std::time::SystemTime>,
    pub(crate) larp_ini_checked_at: f64,
    /// Last mtime written/synced for `%LOCALAPPDATA%\darner\folders.txt`.
    pub(crate) folders_mtime: Option<std::time::SystemTime>,
    /// `--launch`: trigger launch automatically once the window stabilizes (runs once).
    pub(crate) auto_launch: bool,
    /// Detached game PID (polled every second to report exit).
    pub game_pid: Option<u32>,
    /// Subtitles and DLSS 5 temp-file handles held while the detached game runs.
    pub active_subtitles: Option<crate::subtitles::Running>,
    pub active_dlss5: Option<crate::dlss5::Running>,
    /// Background performance/stutter sampler while the game runs.
    pub session_monitor: Option<crate::telemetry::SessionMonitor>,
    /// Most recent post-session diagnostics report.
    pub last_session_report: Option<crate::telemetry::SessionReport>,
    /// Historical session reports (newest first, up to 10).
    pub session_history: Vec<crate::telemetry::SessionReport>,
    /// Selected index in diagnostics history.
    pub diag_selected: usize,
    /// Whether diagnostics displays the live view during gameplay.
    pub diag_view_live: bool,
    /// Live local VRAM/RAM snapshot when idle.
    pub diag_idle: Option<crate::telemetry::IdleSnapshot>,
    pub diag_idle_checked_at: f64,
    /// Background channel for exporting the redacted diagnostics ZIP (`Some` while packing).
    pub diag_export_rx: Option<Receiver<Result<PathBuf, String>>>,
    /// Deep log checkup result (scans last 1-2 `game-*.log` files).
    pub log_diag: Option<crate::diag_analyzer::LogDiagBundle>,
    pub log_diag_error: Option<String>,
    pub log_diag_auto_scanned: bool,
    /// Last abnormal exit reason (persisted in `last-crash.flag` for Safe Mode prompt).
    pub last_crash_reason: Option<String>,
    pub(crate) game_checked_at: f64,
    pub(crate) game_started_at: Option<std::time::Instant>,
    /// Whether auto update check ran on startup (first poll only).
    pub(crate) update_auto_checked: bool,
    /// Detected `saves` directory (`None` = not yet created by the engine).
    pub saves_root: Option<PathBuf>,
    /// Number of files in `saves_root`.
    pub saves_files: u64,
    /// Last message on the Saves page (export / import / backup).
    pub saves_notice: Option<String>,
    /// Update feed URL from `<exe_dir>/update.txt` (`None` = unconfigured).
    pub update_url: Option<String>,
    /// Candidate update sources (`update.txt` entries first, built-in fallbacks last).
    pub update_sources: Vec<String>,
    /// Editable URL text in the update card.
    pub update_url_text: String,
    /// Current update check state.
    pub update: crate::app_update::Update,
    pub(crate) update_rx: Option<Receiver<crate::app_update::Word>>,
    pub(crate) pipelines_checked_at: f64,
    /// When the page on screen was switched to, in egui seconds (for the page transition).
    pub tab_changed_at: f64,
    pub shown_tab: Tab,
    /// Start the game as soon as the folder check passes (PLAY pressed before it ended).
    pub launch_when_ready: bool,
    /// The launch screen's model: stage, progress, pace.
    pub tracker: Tracker,
    /// The outcome of the last job, shown as a card until dismissed or replaced.
    pub banner: Option<Banner>,
    /// Shows the launch screen without running anything (`--preview-launch`, debug builds only).
    pub preview_launch: bool,
    /// Whether the embedded release notes modal is open.
    pub release_notes_open: bool,
    /// Whether the contributors modal is open.
    pub contributors_open: bool,
    /// Conflicting kernel anti-cheats detected (Tencent ACE / Riot Vanguard).
    pub anticheat: Vec<String>,
    /// High-VRAM background processes detected (e.g. Wallpaper Engine, OBS).
    pub vram_hogs: Vec<String>,
    pub(crate) clock: Instant,
    pick_rx: Option<Receiver<(Pick, Option<PathBuf>)>>,
    settings_path: Option<PathBuf>,
    last_saved: Stored,
}

/// The checklist as the machine is now; `adapters` is what DXGI listed (None when it failed).
fn read_setup(
    adapters: Option<&[crate::host::Adapter]>,
    prebuilt_victory: bool,
    anticheat: &[String],
) -> Vec<Item> {
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let program_files = std::env::var_os("ProgramFiles(x86)")
        .map_or_else(|| PathBuf::from("C:\\Program Files (x86)"), PathBuf::from);
    let kits = program_files.join("Windows Kits").join("10").join("bin");
    let mut facts = setup::probe(
        &PathBuf::from(system_root),
        &kits,
        adapters.map(<[_]>::to_vec),
        crate::specs::windows_build(),
        agility_runtime_beside(),
    );
    facts.prebuilt_victory = prebuilt_victory;
    facts.anticheat = anticheat.to_vec();
    setup::checklist(&facts)
}

/// Whether the package bundles the D3D12 Agility SDK runtime (`<exe_dir>/bin/D3D12/D3D12Core.dll`),
/// enabling Shader Model 6.6 on Windows 10 2004+.
fn agility_runtime_beside() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("bin").join("D3D12").join("D3D12Core.dll")))
        .is_some_and(|p| p.is_file())
}

fn ensure_high_perf_gpu_preference(launcher_dir: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let bin = launcher_dir.join("bin");
        for name in ["JiangCheVI.exe", "JiangCheVI-AMD.exe", "larp.exe", "larp-amd.exe"] {
            let exe = bin.join(name);
            if !exe.is_file() {
                continue;
            }
            let _ = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
                    "/v",
                    &exe.display().to_string(),
                    "/t",
                    "REG_SZ",
                    "/d",
                    "GpuPreference=2;",
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    #[cfg(not(windows))]
    let _ = launcher_dir;
}

impl App {
    /// The window's first state: the setup checklist, the GPU and the host are read now.
    pub fn new() -> Result<Self, String> {
        let profiles = Profiles::embedded().map_err(|e| e.to_string())?;
        let settings_path = store::current_path();
        let stored = settings_path.as_deref().and_then(store::load);
        let first_run = stored.is_none();
        let mut settings = stored.map(Stored::into_settings).unwrap_or_default();
        let settings_copy = settings.clone();
        let host = host::detect_host();
        let adapters = host::enumerate_adapters().ok();
        let gpu = adapters
            .as_deref()
            .map_or(GpuVendor::Unknown, host::vendor_of);
        let adapter_name = adapters
            .as_deref()
            .and_then(host::main_adapter)
            .map(|a| a.name.clone());
        let vram_bytes = adapters
            .as_deref()
            .and_then(host::main_adapter)
            .map_or(0, |a| a.dedicated_video_memory);
        let specs = crate::specs::read();
        let hw_report = crate::hw_profile::HardwareReport::build(
            &specs,
            adapters.as_deref().unwrap_or(&[]),
        );
        let fps_estimate = hw_report.estimate_fps();
        let hw_rec = hw_report.recommend();
        let hw_fp = hw_report.fingerprint();
        crate::theme::set_light_mode(settings.light_mode);
        // On first run, or when auto hardware optimization is enabled and hardware changed, tune defaults.
        let hw_changed = settings.auto_hw_opt && settings.last_hw_fingerprint != hw_fp;
        if first_run || hw_changed {
            if first_run {
                let machine = crate::advice::Machine::new(
                    specs.clone(),
                    adapter_name.as_deref(),
                    vram_bytes,
                );
                let picks = crate::advice::picks_for(&machine);
                crate::advice::apply_to(&picks, &mut settings.options);
            }
            let dlss_fg_ok = adapter_name
                .as_deref()
                .is_some_and(crate::options::dlss_framegen_capable);
            crate::larp_direct::apply_recommendation(
                &hw_rec,
                &mut settings.options,
                &mut settings.full_ray_tracing,
                &mut settings.rt_tier,
                gpu,
                dlss_fg_ok,
                None,
            );
            settings.last_hw_fingerprint = hw_fp;
            // Save fingerprint immediately so subsequent launches without UI edits do not re-trigger hw_changed.
            if let Some(p) = settings_path.as_deref() {
                let _ = store::save(p, &Stored::from_settings(&settings));
            }
        }
        // Standardize sharpening on NIS: normalize legacy `cas` values from old configs.
        settings.options.sharpener = settings.options.sharpener.normalized();
        // GPU capabilities: DLSS upscaling (NVIDIA); DLSS FG (RTX 40/50 OFA); native MFG 4x/6x (RTX 50).
        settings.dlss_upscaling = gpu == GpuVendor::Nvidia;
        settings.dlss_framegen = adapter_name
            .as_deref()
            .is_some_and(crate::options::dlss_framegen_capable);
        settings.dlss_mfg = adapter_name
            .as_deref()
            .is_some_and(crate::options::native_multi_frame);
        // VODKA v0.8.1 supports AMD RDNA natively; route all vendors to the same executable for play & preload.
        let victory_exe = picker::launcher_dir().and_then(|dir| {
            crate::larp_direct::find_larp_exe_for_vendor(&dir, gpu).or_else(|| {
                let vic = dir.join("bin").join("victory.exe");
                vic.is_file().then_some(vic)
            })
        });
        // Missing Streamline DLLs prevent DLSS upscaling; `make_plan` disables FG to avoid 0x80000003 assert.
        let streamline_missing = gpu == GpuVendor::Nvidia
            && victory_exe.as_ref().is_some_and(|exe| {
                exe.parent().is_some_and(|dir| {
                    !dir.join("nvidia-sdk")
                        .join("Streamline")
                        .join("bin")
                        .join("x64")
                        .join("sl.interposer.dll")
                        .is_file()
                })
            });
        settings.streamline_missing = streamline_missing;
        let release_notes_open = settings.seen_release != crate::about::VERSION;
        if settings.rt_tier > 2 {
            settings.rt_tier = 0;
            settings.full_ray_tracing = false;
        }
        let (anticheat, vram_hogs) = crate::processes::detect_environment_processes();
        let setup = read_setup(adapters.as_deref(), victory_exe.is_some(), &anticheat);
        let mut app = App {
            repo: jiangche_core::run::find_repo(None),
            victory_exe,
            profiles,
            host,
            gpu,
            adapter_name,
            vram_bytes,
            specs,
            hw_report,
            fps_estimate,
            hw_rec,
            mods_subtab: 0,
            rt_confirm_pending: None,
            setup,
            adapters,
            settings,
            tab: Tab::Home,
            verify: Verify::NotRun,
            verify_rx: None,
            verify_started: None,
            manifest: ManifestState::NotRun,
            manifest_rx: None,
            running: None,
            log: VecDeque::new(),
            summary: Summary::default(),
            notice: crate::memory::page_file_warning(),
            close_requested: false,
            confirm_clean: false,
            cache_dir: None,
            splash: Splash::new(),
            splash_clip: crate::video::Clip::default(),
            hero_clip: crate::video::Clip::hero(),
            toasts: Toasts::default(),
            step: None,
            plan_warm_left: None,
            drawer_open: false,
            settings_open: false,
            settings_section: crate::ui_options::Section::default(),
            advanced_open: false,
            cache_ready: false,
            cache_checked_at: 0.0,
            pad: None,
            pad_checked_at: 0.0,
            pipelines: None,
            backlog: None,
            engine: None,
            engine_key: None,
            translated_shaders: 0,
            cache_info: None,
            cache_info_rx: None,
            scanned_caches: None,
            scanned_caches_rx: None,
            portwatch: None,
            portwatch_rx: None,
            portwatch_tried: false,
            board: None,
            player_board: crate::player_board::PlayerBoardState::load(),
            board_rx: None,
            board_tried: false,
            board_error: None,
            board_filter: String::new(),
            board_playable_only: false,
            fps_samples: None,
            fps_samples_rx: None,
            fps_samples_tried: false,
            fps_samples_error: None,
            fps_selected_gpu: String::new(),
            fps_gpu_query: String::new(),
            fps_rt_on: false,
            fps_proof_only: false,
            user_dir: None,
            music: crate::music::Music::default(),
            mods: crate::mods::ModsState::default(),
            subtitles: crate::subtitles::State::default(),
            dlss5: crate::dlss5::State::default(),
            toolbox: None,
            toolbox_rx: None,
            toolbox_plan_before: None,
            toolbox_notice: None,
            cover: None,
            cover_tried: None,
            minimized: false,
            restore_requested: false,
            announcement_dismissed: false,
            saves_loaded: false,
            darner_settings_mtime: None,
            larp_ini_mtime: None,
            larp_ini_checked_at: -10.0,
            folders_mtime: None,
            auto_launch: false,
            game_pid: None,
            active_subtitles: None,
            active_dlss5: None,
            session_monitor: None,
            last_session_report: None,
            session_history: Vec::new(),
            diag_selected: 0,
            diag_view_live: true,
            diag_idle: None,
            diag_idle_checked_at: 0.0,
            diag_export_rx: None,
            log_diag: None,
            log_diag_error: None,
            log_diag_auto_scanned: false,
            last_crash_reason: crate::diag_bundle::load_crash_reason(),
            game_checked_at: 0.0,
            game_started_at: None,
            update_auto_checked: false,
            saves_root: None,
            saves_files: 0,
            saves_notice: None,
            update_url: None,
            update_sources: Vec::new(),
            update_url_text: String::new(),
            update: crate::app_update::Update::default(),
            update_rx: None,
            pipelines_checked_at: 0.0,
            tab_changed_at: 0.0,
            shown_tab: Tab::Home,
            last_saved: Stored::from_settings(&settings_copy),
            launch_when_ready: false,
            tracker: Tracker::default(),
            banner: None,
            preview_launch: false,
            release_notes_open,
            contributors_open: false,
            anticheat,
            vram_hogs,
            clock: Instant::now(),
            pick_rx: None,
            settings_path,
        };
        if first_run {
            app.log_line(format!(
                "== First run: auto-applied recommended defaults for {} ({} GB VRAM / {} GB RAM / {} threads) ==",
                app.adapter_name.as_deref().unwrap_or("Unknown GPU"),
                crate::specs::round_gb(app.vram_bytes),
                app.specs.ram_gb,
                app.specs.threads,
            ));
        }
        // Async NVIDIA shader heap adjustment (<=8 GB -> 1024 MiB, 12-16 GB+ -> 2048 MiB) off the UI thread.
        if app.gpu == GpuVendor::Nvidia && app.vram_bytes > 0 {
            let vram = app.vram_bytes;
            let bin_dir = app
                .victory_exe
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| picker::launcher_dir().map(|d| d.join("bin")));
            std::thread::spawn(move || {
                let _ = crate::smooth_motion::sync_shader_heap(vram, bin_dir.as_deref());
            });
            crate::nvprofile::ensure_nvidia_profile_async();
        }
        // Migrate saves and INI configs synchronously (<50 ms), then hardlink shader/pipeline caches in background.
        if let Some(cur_root) = picker::launcher_dir() {
            auto_migrate_saves_and_ini(&cur_root);
            std::thread::spawn(move || {
                auto_migrate_shader_cache(&cur_root);
            });
        }
        // Sync folders.txt only in legacy non-direct mode so old Darner paths never hijack portable cache.
        let direct_engine = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if !direct_engine
            && let Some(f_path) = crate::folders_sync::file()
            && let Some(f_mtime) = crate::folders_sync::file_mtime(&f_path)
        {
            let toml_mtime = app
                .settings_path
                .as_deref()
                .and_then(crate::darner_sync::file_mtime);
            let folders_newer = match toml_mtime {
                Some(t) => f_mtime > t,
                None => !first_run,
            };
            if folders_newer && app.import_folders_from_file(&f_path) {
                app.log_line(format!(
                    "== Synced data/cache folders from in-game F1 tools ({}) ==",
                    f_path.display()
                ));
            }
            app.folders_mtime = Some(f_mtime);
        }
        // Clear stale, temp-archive, or deleted-package ghost paths saved in settings.toml before launch.
        {
            let cur_root_opt = picker::launcher_dir();
            let mut cleared: Vec<&'static str> = Vec::new();
            if is_stale_or_ghost_user_path(&app.settings.cache_dir, cur_root_opt.as_deref()) {
                app.settings.cache_dir.clear();
                cleared.push("cache folder");
            }
            if is_stale_or_ghost_user_path(&app.settings.home_dir, cur_root_opt.as_deref()) {
                app.settings.home_dir.clear();
                cleared.push("data folder");
            }
            if is_stale_or_ghost_user_path(&app.settings.save_dir, cur_root_opt.as_deref()) {
                app.settings.save_dir.clear();
                cleared.push("save folder");
            }
            if !cleared.is_empty() {
                app.save_settings_if_changed();
                app.log_line(format!(
                    "== Reset stale/legacy folder paths ({}) to avoid recreating deleted folders ==",
                    cleared.join(", ")
                ));
            }
        }
        app.cache_dir = app.settings.cache_path(crate::picker::launcher_dir().as_deref());
        app.refresh_cache_info();
        if !direct_engine {
            app.sync_folders_to_engine(None, None);
        }
        app.find_game_folder();
        // Background music: scan `music\` and apply user setting.
        if let Some(root) = picker::launcher_dir() {
            app.music.rescan(&root);
            app.music.set_volume(app.settings.music_volume);
            app.music.set_wanted(app.settings.music, &root);
            // Log track status or playback error.
            if let Some(error) = &app.music.error {
                app.log_line(format!("== Music: {error} =="));
            } else if app.settings.music && !app.music.tracks().is_empty() {
                app.log_line(format!(
                    "== Music: playing {} ({} tracks) ==",
                    app.music.title(),
                    app.music.tracks().len()
                ));
            }
        }
        // User data (saves / bindings / F1 settings) under `%LOCALAPPDATA%\JiangChe GTA VI`.
        app.user_dir = crate::userdata::ensure_root();
        // Align backup target with `effective_data_dir()` (`Documents\JiangChe GTA VI\data`).
        let backup_target = if direct_engine {
            app.effective_data_dir()
                .filter(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("data")))
                .and_then(|d| d.parent().map(Path::to_path_buf))
                .or_else(picker::launcher_dir)
        } else {
            picker::launcher_dir().map(|r| crate::userdata::engine_home(&r))
        };
        if let Some(home) = backup_target {
            let _ = std::fs::create_dir_all(&home);
            if home.is_dir() {
                let restored = crate::userdata::restore(&home);
                // First snapshot in background without blocking startup.
                {
                    let home = home.clone();
                    std::thread::spawn(move || crate::userdata::first_snapshot(&home));
                }
                if !restored.is_empty() {
                    app.log_line(format!(
                        "== Restored from user data: {} ==",
                        restored.join(", ")
                    ));
                    app.notice = Some(format!(
                        "Restored {} from user data into this install folder.",
                        restored.join(", ")
                    ));
                }
            }
        }
        // Sweep any stray `.victory-root` source-tree marker before launch.
        app.sweep_source_marker();
        // Read legacy `darner-settings.txt` only when no direct engine executable is present.
        let direct_engine = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if !direct_engine
            && let Some(f1_path) = app.darner_settings_path()
            && let Some(f1_mtime) = crate::darner_sync::file_mtime(&f1_path)
        {
            let toml_mtime = app
                .settings_path
                .as_deref()
                .and_then(crate::darner_sync::file_mtime);
            let f1_is_newer = match toml_mtime {
                Some(t) => f1_mtime > t,
                None => !first_run,
            };
            if f1_is_newer
                && let Ok(n) = crate::darner_sync::import_file_for(
                    &f1_path,
                    &mut app.settings.options,
                    app.settings.dlss_upscaling,
                    app.settings.dlss_framegen,
                    app.settings.dlss_mfg,
                )
                && n > 0
            {
                app.log_line(format!(
                    "== Auto-synced {n} settings from in-game F1/F2/F3 menu ({}) ==",
                    f1_path.display()
                ));
            }
            app.darner_settings_mtime = Some(f1_mtime);
        }
        // Apply glass opacity and palette index to theme layer.
        crate::theme::set_glass_opacity(app.settings.glass_opacity);
        crate::theme::set_palette_index(app.settings.theme_palette as usize);
        // Pull in-game F1/F10 edits from `data\7952987A\settings.ini` immediately on startup.
        if let Some(data_dir) = app.effective_data_dir() {
            if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut app.settings.options) {
                app.log_line(format!(
                    "== Bidirectionally synced settings from in-game F1 menu ({}\\7952987A\\settings.ini) ==",
                    data_dir.display()
                ));
                app.last_saved = Stored::from_settings(&app.settings);
            }
            app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
        }
        // Ensure Smooth Motion and DLSS framegen remain mutually exclusive on startup.
        if !app.settings.dlss_upscaling {
            app.settings.options.smooth_motion = false;
        } else if app.settings.options.smooth_motion
            && crate::options::is_dlss_framegen(
                app.settings.options.framegen,
                app.settings.dlss_upscaling,
                app.settings.dlss_framegen,
            )
        {
            app.settings.options.framegen = crate::options::FrameGen::Off;
        }
        // Refresh `last_saved` snapshot at the end of init so untouched settings are never written back to settings.ini.
        app.last_saved = Stored::from_settings(&app.settings);
        // Scan saves once on startup so the Saves tab does not falsely show empty on first visit.
        app.refresh_saves();
        app.saves_loaded = true;
        if app.settings.game_path().is_some() {
            app.start_verify();
        }
        Ok(app)
    }

    /// Keeps the saved game folder when it still holds the game, else looks for one next to the
    /// launcher and in its parents.
    fn find_game_folder(&mut self) {
        let last = self.settings.game_path();
        let launcher = picker::launcher_dir();
        let found = picker::detect(launcher.as_deref(), last.as_deref());
        if let Some(dir) = found {
            self.settings.game_dir = dir.display().to_string();
        }
    }

    /// Opens the folder dialog on its own thread.
    pub fn pick_game_folder(&mut self) {
        self.open_dialog(Pick::GameFolder);
    }

    /// Choose the Darner data folder.
    pub fn pick_home_folder(&mut self) {
        self.open_dialog(Pick::HomeFolder);
    }

    pub fn reset_home_folder(&mut self) {
        let old_home = self.active_home_dir();
        self.settings.home_dir.clear();
        self.sync_folders_to_engine(old_home.as_deref(), None);
        self.refresh_saves();
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "Darner data folder reset to default: {} (syncs on next launch)",
            self.home_dir_label()
        ));
    }

    pub fn pick_cache_folder(&mut self) {
        self.open_dialog(Pick::CacheFolder);
    }

    /// Reset shader cache folder to default (`%LOCALAPPDATA%\victory\cache`).
    pub fn reset_cache_folder(&mut self) {
        let old_cache = self.cache_dir.clone();
        self.settings.cache_dir.clear();
        self.refresh_cache_path();
        self.sync_folders_to_engine(None, old_cache.as_deref());
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "Shader cache folder reset to default: {} (auto-migrates on next launch/precompile)",
            self.cache_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(unknown)".into())
        ));
    }

    /// Active Darner data folder (`DARNER_HOME`).
    pub fn active_home_dir(&self) -> Option<PathBuf> {
        self.settings.home_path(picker::launcher_dir().as_deref())
    }

    /// Active `darner-settings.txt` path.
    pub fn darner_settings_path(&self) -> Option<PathBuf> {
        self.active_home_dir()
            .map(|h| crate::darner_sync::settings_file_in(&h))
            .or_else(crate::darner_sync::settings_file)
    }

    /// Display label for the Darner data folder.
    pub fn home_dir_label(&self) -> String {
        self.active_home_dir()
            .map_or_else(|| "Unknown".to_string(), |p| p.display().to_string())
    }

    /// Write active data and shader cache folders into `%LOCALAPPDATA%\darner\folders.txt`.
    pub fn sync_folders_to_engine(
        &mut self,
        move_home_from: Option<&Path>,
        move_cache_from: Option<&Path>,
    ) {
        let home = self.active_home_dir();
        let cache = self.cache_dir.clone();
        if let Ok(mtime) = crate::folders_sync::write_picks(
            home.as_deref(),
            cache.as_deref(),
            move_home_from,
            move_cache_from,
        ) && mtime.is_some()
        {
            self.folders_mtime = mtime;
        }
    }

    /// Import data/cache folders changed in the in-game F1 tools tab from `folders.txt`.
    pub fn import_folders_from_file(&mut self, path: &Path) -> bool {
        let Some(picks) = crate::folders_sync::read_file(path) else {
            return false;
        };
        let mut changed = false;
        let portable_home = picker::launcher_dir().map(|r| crate::userdata::engine_home(&r));
        let new_home = if picks.home.is_empty() {
            String::new()
        } else if portable_home
            .as_deref()
            .is_some_and(|p| crate::folders_sync::paths_same(p, Path::new(&picks.home)))
        {
            String::new()
        } else {
            picks.home.clone()
        };
        if self.settings.home_dir != new_home {
            self.settings.home_dir = new_home;
            changed = true;
        }

        let default_cache =
            crate::cache::cache_dir(None, std::env::var_os("LOCALAPPDATA").as_deref(), None, None);
        let new_cache = if picks.cache.is_empty() {
            String::new()
        } else if default_cache
            .as_deref()
            .is_some_and(|p| crate::folders_sync::paths_same(p, Path::new(&picks.cache)))
        {
            String::new()
        } else {
            picks.cache.clone()
        };
        if self.settings.cache_dir != new_cache {
            self.settings.cache_dir = new_cache;
            changed = true;
        }
        if changed {
            self.refresh_cache_path();
            self.refresh_saves();
        }
        changed
    }

    /// Sync back from `%LOCALAPPDATA%\darner\folders.txt` if modified more recently than last sync.
    pub fn sync_folders_from_engine_if_newer(&mut self) -> bool {
        let Some(path) = crate::folders_sync::file() else {
            return false;
        };
        let Some(mtime) = crate::folders_sync::file_mtime(&path) else {
            return false;
        };
        if self.folders_mtime.is_some_and(|prev| mtime <= prev) {
            return false;
        }
        self.folders_mtime = Some(mtime);
        let changed = self.import_folders_from_file(&path);
        if changed {
            let now = Stored::from_settings(&self.settings);
            if let Some(sp) = &self.settings_path {
                let _ = store::save(sp, &now);
            }
            self.last_saved = now;
            self.log_line(format!(
                "== Synced data/cache folders from in-game F1 tools (data: {}, cache: {}) ==",
                self.home_dir_label(),
                self.cache_dir
                    .as_ref()
                    .map_or_else(|| "Unknown".to_string(), |p| p.display().to_string())
            ));
        }
        changed
    }

    /// Refresh Home cache status from the current settings.
    pub fn refresh_cache_path(&mut self) {
        self.cache_dir = self
            .settings
            .cache_path(crate::picker::launcher_dir().as_deref());
        self.cache_checked_at = 0.0;
        self.pipelines_checked_at = 0.0;
        self.cache_ready = crate::home::cache_filled(self.cache_dir.as_deref());
        self.pipelines = self.cache_dir.as_deref().and_then(pipelines::read);
        self.refresh_cache_info();
    }

    /// Opens the file dialog for the xg_xs.dll.
    pub fn pick_xg_library(&mut self) {
        self.open_dialog(Pick::XgLibrary);
    }

    fn open_dialog(&mut self, kind: Pick) {
        if self.pick_rx.is_some() {
            return;
        }
        let start = match kind {
            Pick::GameFolder => self.settings.game_path(),
            Pick::HomeFolder => self.active_home_dir(),
            Pick::CacheFolder => self.cache_dir.clone(),
            Pick::SaveFolder => self.effective_data_dir().or_else(crate::picker::launcher_dir),
            Pick::XgLibrary => PathBuf::from(self.settings.xg_dll.trim())
                .parent()
                .map(PathBuf::from),
            Pick::SavesExportZip | Pick::SavesImportFolder | Pick::SavesImportZip => {
                crate::picker::launcher_dir()
            }
        };
        self.pick_rx = Some(picker::open(kind, start));
    }

    /// Active data/saves root folder (custom `save_dir` or `Documents\JiangChe GTA VI\data`).
    pub fn effective_data_dir(&self) -> Option<PathBuf> {
        let custom = self.settings.save_dir.trim().trim_matches('"');
        if !custom.is_empty() {
            let dir = PathBuf::from(custom);
            if dir.is_dir() {
                return Some(dir);
            }
        }
        if let Some(doc_data) = crate::larp_direct::default_user_data_dir() {
            return Some(doc_data);
        }
        if let Some(app_root) = picker::launcher_dir() {
            if crate::larp_direct::has_direct_engine(&app_root) {
                return Some(app_root.join("data"));
            }
        }
        self.active_home_dir().map(|h| h.join("data"))
    }

    pub fn browse_save_dir(&mut self) {
        self.open_dialog(Pick::SaveFolder);
    }

    /// Reset save folder to default (keeps existing files in the old custom folder untouched).
    pub fn reset_save_dir(&mut self) {
        if self.settings.save_dir.trim().is_empty() {
            let msg = "Already using the default Documents save folder (Documents\\JiangChe GTA VI\\data).".to_string();
            self.saves_notice = Some(msg.clone());
            self.notice = Some(msg);
            return;
        }
        self.settings.save_dir.clear();
        self.refresh_saves();
        self.save_settings_if_changed();
        let msg = "Reset to default Documents save folder (Documents\\JiangChe GTA VI\\data; files in the previous folder were kept).".to_string();
        self.saves_notice = Some(msg.clone());
        self.notice = Some(msg);
    }

    pub fn saves_root(&self) -> Option<PathBuf> {
        if let Some(data_dir) = self.effective_data_dir() {
            // Only recognize `<data_dir>/<title_id>/saves` (not `storage` or bare `data`).
            let mut best: Option<(u64, PathBuf)> = None;
            if let Ok(entries) = std::fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    let cand = entry.path().join(crate::saves::SAVES);
                    if cand.is_dir() {
                        let files = crate::saves::count_files(&cand);
                        if best.as_ref().is_none_or(|(most, _)| files > *most) {
                            best = Some((files, cand));
                        }
                    }
                }
            }
            if let Some((_, path)) = best {
                return Some(path);
            }
            // Default slot path `<data_dir>\7952987A\saves` so users can import saves before first launch.
            return Some(data_dir.join("7952987A").join(crate::saves::SAVES));
        }
        if let Some(home) = self.active_home_dir() {
            return crate::saves::root_in_home(&home);
        }
        let app_root = picker::launcher_dir()?;
        crate::saves::root(&app_root, std::env::var_os("LOCALAPPDATA").as_deref())
    }

    /// Re-scan whether the saves folder exists and count its files.
    pub fn refresh_saves(&mut self) {
        self.saves_root = self.saves_root();
        self.saves_files = self.saves_root.as_deref().map_or(0, crate::saves::count_files);
    }

    pub fn open_saves_folder(&mut self) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("No saves folder yet: check that the package path is valid.".into());
            return;
        };
        let _ = std::fs::create_dir_all(&root);
        let _ = std::process::Command::new("explorer").arg(&root).spawn();
    }

    pub fn export_saves(&mut self) {
        if self.saves_root().is_none() {
            self.saves_notice = Some("No saves found to export.".into());
            return;
        }
        self.open_dialog(Pick::SavesExportZip);
    }

    pub fn import_saves_zip(&mut self) {
        self.open_dialog(Pick::SavesImportZip);
    }

    pub fn import_saves_folder(&mut self) {
        self.open_dialog(Pick::SavesImportFolder);
    }

    /// Back up current saves (also runs automatically before importing).
    pub fn backup_saves(&mut self) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("No saves found to back up.".into());
            return;
        };
        match crate::saves::backup(&root) {
            Ok(path) => self.saves_notice = Some(format!("Backed up to: {}", path.display())),
            Err(error) => self.saves_notice = Some(format!("Backup failed: {error}")),
        }
    }

    /// Import saves from `src` (zip or folder): backs up existing saves first, then merges.
    fn import_saves_from(&mut self, src: &std::path::Path) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("Could not determine saves folder path; check folder permissions.".into());
            return;
        };
        if let Err(error) = std::fs::create_dir_all(&root) {
            self.saves_notice = Some(format!("Could not create saves folder {}: {error}", root.display()));
            return;
        }
        if crate::saves::count_files(&root) > 0
            && let Err(error) = crate::saves::backup(&root)
        {
            self.saves_notice = Some(format!("Pre-import backup failed, aborted: {error}"));
            return;
        }
        match crate::saves::import(&root, src) {
            Ok(n) => {
                self.refresh_saves();
                self.saves_notice = Some(format!(
                    "Import complete: {n} files written to {} (previous saves backed up to data/_saves-backup).",
                    root.display()
                ));
            }
            Err(error) => self.saves_notice = Some(format!("Import failed: {error}")),
        }
    }

    /// Uses `dir` as the game folder when it is one (error toast otherwise), then checks it.
    pub fn set_game_folder(&mut self, dir: &std::path::Path) {
        match picker::validate_game_folder(dir) {
            Ok(()) => {
                self.settings.game_dir = dir.display().to_string();
                self.manifest = ManifestState::NotRun;
                self.notice = Some(format!("Saved game folder: {}", dir.display()));
                self.start_verify();
            }
            Err(reason) => self.notice = Some(format!("Cannot use this folder: {reason}")),
        }
    }

    /// Takes the answer of a dialog, if one came.
    fn poll_dialog(&mut self) {
        let Some(rx) = &self.pick_rx else {
            return;
        };
        let Ok((kind, chosen)) = rx.try_recv() else {
            return;
        };
        self.pick_rx = None;
        let Some(path) = chosen else {
            return;
        };
        match kind {
            Pick::GameFolder => self.set_game_folder(&path),
            Pick::XgLibrary => self.settings.xg_dll = path.display().to_string(),
            Pick::HomeFolder => {
                let target = crate::folders_sync::normalize_picked_folder(&path, false);
                if let Some(cache) = &self.cache_dir {
                    let data = target.join("data");
                    if crate::folders_sync::paths_same(&data, cache)
                        || cache.starts_with(&data)
                        || data.starts_with(cache)
                    {
                        self.notice = Some(
                            "Cannot select this folder: Darner data folder must not overlap the shader cache folder.".to_string(),
                        );
                        return;
                    }
                }
                let old_home = self.active_home_dir();
                let _ = std::fs::create_dir_all(&target);
                self.settings.home_dir = target.display().to_string();
                self.sync_folders_to_engine(old_home.as_deref(), None);
                self.refresh_saves();
                self.save_settings_if_changed();
                self.notice = Some(format!(
                    "Darner data folder set to: {} (saves/config will migrate on next launch)",
                    target.display()
                ));
            }
            Pick::SaveFolder => {
                if let Some(cache) = &self.cache_dir {
                    if crate::folders_sync::paths_same(&path, cache)
                        || path.starts_with(cache)
                        || cache.starts_with(&path)
                    {
                        let msg = "Cannot select this folder: save folder must not overlap the shader cache folder (cleaning cache would delete saves)."
                            .to_string();
                        self.saves_notice = Some(msg.clone());
                        self.notice = Some(msg);
                        return;
                    }
                }
                let _ = std::fs::create_dir_all(&path);
                let existing = crate::saves::count_files(&path);
                // Switch directory only; never copy or overwrite existing save files.
                self.settings.save_dir = path.display().to_string();
                self.refresh_saves();
                self.save_settings_if_changed();
                let msg = if existing > 0 {
                    format!(
                        "Switched save folder to: {} ({} existing files kept untouched)",
                        path.display(),
                        existing
                    )
                } else {
                    format!(
                        "Switched save folder to: {} (empty folder; previous saves were kept untouched)",
                        path.display()
                    )
                };
                self.saves_notice = Some(msg.clone());
                self.notice = Some(msg);
            }
            Pick::CacheFolder => {
                let target = crate::folders_sync::normalize_picked_folder(&path, true);
                if let Some(data) = self.effective_data_dir() {
                    if crate::folders_sync::paths_same(&target, &data)
                        || target.starts_with(&data)
                        || data.starts_with(&target)
                    {
                        self.notice = Some(
                            "Cannot select this folder: shader cache folder must not overlap the save data folder.".to_string(),
                        );
                        return;
                    }
                }
                let old_cache = self.cache_dir.clone();
                let _ = std::fs::create_dir_all(&target);
                self.settings.cache_dir = target.display().to_string();
                self.refresh_cache_path();
                self.sync_folders_to_engine(None, old_cache.as_deref());
                self.save_settings_if_changed();
                self.notice = Some(format!(
                    "Shader cache folder set to: {} (used by both precompile and gameplay)",
                    target.display()
                ));
            }
            Pick::SavesExportZip => {
                let Some(root) = self.saves_root() else {
                    self.saves_notice = Some("No saves found to export.".into());
                    return;
                };
                match crate::saves::export_zip(&root, &path) {
                    Ok(n) => {
                        self.saves_notice = Some(format!("Exported {n} files: {}", path.display()))
                    }
                    Err(error) => self.saves_notice = Some(format!("Export failed: {error}")),
                }
            }
            Pick::SavesImportZip | Pick::SavesImportFolder => self.import_saves_from(&path),
        }
    }

    /// A folder (or a file of it) dropped on the window becomes the game folder.
    pub fn handle_drops(&mut self, ctx: &eframe::egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(path) = dropped {
            self.set_game_folder(&picker::folder_of_drop(&path));
        }
    }

    /// The profile for this host and GPU.
    pub fn profile(&self) -> &Profile {
        self.profiles.select(self.host, self.gpu)
    }

    /// Reads the checklist again (after the user installed something), re-enumerating DXGI adapters.
    pub fn refresh_setup(&mut self) {
        self.adapters = host::enumerate_adapters().ok();
        let main_adapter = self.adapters.as_deref().and_then(host::main_adapter);
        self.gpu = self
            .adapters
            .as_deref()
            .map_or(GpuVendor::Unknown, host::vendor_of);
        // Re-select the engine after a GPU refresh. The AMD/NVIDIA split is a
        // runtime routing decision, so keeping the old path here could launch
        // the wrong binary after an eGPU or adapter-order change. An explicit
        // custom `--victory-exe` remains untouched.
        let is_auto_engine = self.victory_exe.as_ref().is_none_or(|exe| {
            exe.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.eq_ignore_ascii_case("JiangCheVI.exe")
                        || name.eq_ignore_ascii_case("JiangCheVI-AMD.exe")
                        || name.eq_ignore_ascii_case("larp.exe")
                })
        });
        if is_auto_engine {
            self.victory_exe = picker::launcher_dir().and_then(|dir| {
                crate::larp_direct::find_larp_exe_for_vendor(&dir, self.gpu).or_else(|| {
                    let legacy = dir.join("bin").join("victory.exe");
                    legacy.is_file().then_some(legacy)
                })
            });
        }
        self.adapter_name = main_adapter.map(|a| a.name.clone());
        self.vram_bytes = main_adapter.map_or(0, |a| a.dedicated_video_memory);
        self.settings.dlss_upscaling = self.gpu == GpuVendor::Nvidia;
        self.settings.dlss_framegen = self
            .adapter_name
            .as_deref()
            .is_some_and(crate::options::dlss_framegen_capable);
        self.settings.dlss_mfg = self
            .adapter_name
            .as_deref()
            .is_some_and(crate::options::native_multi_frame);
        let (anticheat, vram_hogs) = crate::processes::detect_environment_processes();
        self.anticheat = anticheat;
        self.vram_hogs = vram_hogs;
        self.specs = crate::specs::read();
        self.hw_report = crate::hw_profile::HardwareReport::build(
            &self.specs,
            self.adapters.as_deref().unwrap_or(&[]),
        );
        self.fps_estimate = self.hw_report.estimate_fps();
        self.hw_rec = self.hw_report.recommend();
        self.setup = read_setup(
            self.adapters.as_deref(),
            self.victory_exe.as_ref().is_some_and(|exe| exe.is_file()),
            &self.anticheat,
        );
    }

    /// Apply the hardware-tailored recommendation (writes both settings.ini and larp-switches.ini).
    pub fn apply_hw_recommendation(&mut self) {
        let rec = self.hw_rec.clone();
        let data_dir = self.effective_data_dir();
        crate::larp_direct::apply_recommendation(
            &rec,
            &mut self.settings.options,
            &mut self.settings.full_ray_tracing,
            &mut self.settings.rt_tier,
            self.gpu,
            self.settings.dlss_framegen,
            data_dir.as_deref(),
        );
        if let Some(root) = picker::launcher_dir() {
            let d = data_dir.clone().unwrap_or_else(|| root.join("data"));
            let c = self.cache_dir.clone().unwrap_or_else(|| root.join("cache"));
            let _ = crate::larp_direct::write_larp_switches(
                &root,
                &d,
                &c,
                &self.settings.options,
                &self.hw_report,
                self.settings.rt_tier,
            );
        }
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "Applied recommended settings for {} ({} GB VRAM): {}",
            self.hw_report.gpu_name, self.hw_report.gpu_vram_gb, rec.summary_line
        ));
    }

    /// The repository folder, or an empty path when none was found (the plan is then only shown).
    pub fn repo_or_empty(&self) -> PathBuf {
        self.repo.clone().unwrap_or_default()
    }

    /// Where Darner/VIctory keeps saves and data: portable `engine-home\data`, else `VICTORY_DATA_DIR`,
    /// else `%LOCALAPPDATA%\JiangChe VI\data`.
    pub fn data_dir_label(&self) -> String {
        if let Some(dir) = self.effective_data_dir() {
            return dir.display().to_string();
        }
        let data = std::env::var_os("VICTORY_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("LOCALAPPDATA")
                    .map(|l| PathBuf::from(l).join("JiangChe VI").join("data"))
            });
        data.map_or("Unknown".to_string(), |d| d.display().to_string())
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || matches!(self.verify, Verify::Running)
    }

    /// The last progress report of the translate, for the bar.
    pub fn progress(&self) -> Option<&Progress> {
        self.summary.last_progress.as_ref()
    }

    /// Starts the play steps, or the fast shader preload (`preload <game_dir>`); refused while a game runs.
    pub fn start(&mut self, precompile_only: bool) {
        self.start_with_mode(precompile_only, false);
    }

    /// Starts the full F1-equivalent shader precompilation (`preload <game_dir> --all`).
    pub fn start_preload_all(&mut self) {
        self.start_with_mode(true, true);
    }

    /// Safe Mode launch after a crash: temporarily disables custom mods, framegen, RR, community perf opts, and DLSS 5 without altering saved `settings.toml`.
    pub fn start_safe_mode(&mut self) {
        if self.is_busy() {
            return;
        }
        let saved = self.settings.clone();
        self.settings.options.disable_all_custom_mods = true;
        self.settings.options.tkc_controls = false;
        self.settings.options.framegen = crate::options::FrameGen::Off;
        self.settings.options.xess_fg_mult = 0;
        self.settings.options.smooth_motion = false;
        self.settings.options.dlss_rr = false;
        self.settings.options.community_perf_opts = false;
        self.settings.dlss5_enabled = false;
        self.log_line(
            "== Safe Mode launch: temporarily disabling custom mods, framegen, RR, community opts, and DLSS 5 (saved settings untouched) =="
                .to_string(),
        );
        self.dismiss_crash_banner();
        self.start_with_mode(false, false);
        self.settings = saved;
    }

    /// Dismiss the last crash banner and delete the persisted flag.
    pub fn dismiss_crash_banner(&mut self) {
        self.last_crash_reason = None;
        crate::diag_bundle::clear_crash_reason();
    }

    /// Export a redacted diagnostics ZIP on a background thread and reveal it in Explorer.
    pub fn export_diag_zip(&mut self) {
        if self.diag_export_rx.is_some() {
            return;
        }
        let mut summary = String::new();
        summary.push_str(&format!(
            "JiangChe GTA VI v{} ({})\n",
            crate::about::VERSION,
            crate::about::BUILD
        ));
        summary.push_str(&format!(
            "CPU: {} ({}C/{}T)\nGPU: {} ({} GB)\nRAM: {} GB\nScreen: {}x{}\n",
            self.hw_report.cpu_short,
            self.hw_report.physical_cores,
            self.hw_report.logical_threads,
            self.hw_report.gpu_name,
            self.hw_report.gpu_vram_gb,
            self.hw_report.ram_gb,
            self.hw_report.screen_width,
            self.hw_report.screen_height
        ));
        let o = &self.settings.options;
        summary.push_str(&format!(
            "Config: {} | {} | {} | {} | RT={} | CustomModsDisabled={}\n",
            o.console.label(),
            o.resolution.label(),
            o.upscaler.label(),
            o.framegen.label(),
            crate::larp_direct::rt_tier_short_label(self.settings.rt_tier),
            o.disable_all_custom_mods
        ));
        if let Some(report) = self.session_history.first() {
            summary.push_str("\n--- Latest Session Report ---\n");
            summary.push_str(&report.copy_text());
            summary.push('\n');
        }
        let input = crate::diag_bundle::BundleInput {
            summary_text: summary,
            launcher_dir: picker::launcher_dir(),
            data_dir: self.effective_data_dir(),
            game_dir: self.settings.game_path(),
            settings_path: self.settings_path.clone(),
        };
        let (tx, rx) = mpsc::channel();
        self.diag_export_rx = Some(rx);
        self.notice = Some("Packaging redacted diagnostics ZIP in background...".to_string());
        std::thread::spawn(move || {
            let _ = tx.send(crate::diag_bundle::create_redacted_zip(input));
        });
    }

    /// Deep log checkup: inspect the latest 1-2 `game-*.log` files and produce findings and quick fixes.
    pub fn run_log_checkup(&mut self) {
        self.log_diag_auto_scanned = true;
        let data_dir = self.effective_data_dir();
        let launcher_dir = picker::launcher_dir();
        let game_dir = self.settings.game_path();
        let local_app = std::env::var_os("LOCALAPPDATA");
        let Some(log_dir) = crate::detached::find_game_log_dir(
            data_dir.as_deref(),
            launcher_dir.as_deref(),
            game_dir.as_deref(),
            local_app.as_deref(),
        ) else {
            self.log_diag = None;
            self.log_diag_error = Some("Game log directory not found (launch and play once first).".to_string());
            return;
        };
        match crate::diag_analyzer::analyze_dir(&log_dir, launcher_dir.as_deref()) {
            Ok(bundle) => {
                self.log_diag_error = None;
                self.log_diag = Some(bundle);
            }
            Err(err) => {
                self.log_diag = None;
                self.log_diag_error = Some(err);
            }
        }
    }

    /// Apply a quick fix suggested by the deep log checkup and save immediately.
    pub fn apply_diag_quick_fix(&mut self, fix: crate::diag_analyzer::QuickFix) {
        use crate::diag_analyzer::QuickFix;
        use crate::options::{FpsCap, FrameGen, TextureDetail};
        let bin = picker::launcher_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("bin");
        match fix {
            QuickFix::LowerTextureAndLock2x => {
                self.settings.options.texture_detail = TextureDetail::Low;
                if matches!(
                    self.settings.options.framegen,
                    FrameGen::Dlss3x | FrameGen::Dlss4x
                ) {
                    self.settings.options.framegen = FrameGen::Dlss;
                }
                self.save_settings_if_changed();
                self.notice = Some("Set textures to Low VRAM and locked frame generation to 2x (applies next launch).".to_string());
            }
            QuickFix::SwitchToBalancedTexture => {
                self.settings.options.texture_detail = TextureDetail::Medium;
                self.save_settings_if_changed();
                self.notice = Some("Set textures to Balanced (1 tier down) to ease 8 GB VRAM pressure.".to_string());
            }
            QuickFix::Unlock60Fps => {
                self.settings.options.fps_cap = FpsCap::Sixty;
                self.save_settings_if_changed();
                self.notice = Some("Set FPS cap to 60 FPS (applies next launch).".to_string());
            }
            QuickFix::DisableDxgiProxy => {
                let src = bin.join("dxgi.dll");
                let dst = bin.join("dxgi.dll.disabled");
                if src.is_file() {
                    let _ = std::fs::remove_file(&dst);
                    match std::fs::rename(&src, &dst) {
                        Ok(()) => {
                            self.notice = Some("Safely quarantined bin\\dxgi.dll to dxgi.dll.disabled.".to_string());
                        }
                        Err(e) => {
                            self.notice = Some(format!("Failed to quarantine dxgi.dll (close the game first): {e}"));
                        }
                    }
                } else {
                    self.notice = Some("bin\\dxgi.dll is already quarantined.".to_string());
                }
            }
            QuickFix::CleanStrayWinmm => {
                let target = bin.join("winmm.dll");
                if target.is_file() {
                    match std::fs::remove_file(&target) {
                        Ok(()) => {
                            self.notice = Some("Removed stray bin\\winmm.dll.".to_string());
                        }
                        Err(e) => {
                            self.notice = Some(format!("Failed to remove winmm.dll (close the game first): {e}"));
                        }
                    }
                } else {
                    self.notice = Some("No bin\\winmm.dll detected.".to_string());
                }
            }
        }
        self.run_log_checkup();
    }

    fn poll_diag_export(&mut self) {
        let Some(rx) = self.diag_export_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(zip_path)) => {
                self.diag_export_rx = None;
                if !crate::detached::reveal_in_explorer(&zip_path)
                    && let Some(parent) = zip_path.parent()
                {
                    crate::app_update::open_url(&parent.display().to_string());
                }
                self.notice = Some(format!(
                    "Exported redacted diagnostics bundle: {} (username hidden, safe to share)",
                    zip_path.display()
                ));
            }
            Ok(Err(err)) => {
                self.diag_export_rx = None;
                self.notice = Some(format!("Failed to export diagnostics bundle: {err}"));
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.diag_export_rx = None;
            }
        }
    }

    fn start_with_mode(&mut self, precompile_only: bool, preload_all: bool) {
        if self.is_busy() {
            return;
        }
        self.sweep_mfg_residue();
        self.sweep_source_marker();
        // Direct larp launch: preserve in-game F1 edits by pulling newer disk changes before merging launcher keys.
        if let Some(root) = picker::launcher_dir() {
            let d = self
                .effective_data_dir()
                .unwrap_or_else(|| root.join("data"));
            let c = self
                .cache_dir
                .clone()
                .unwrap_or_else(|| root.join("cache"));
            if crate::pipelines::seed_initial_pipelines(&c) {
                self.log_line(
                    "== Seeded initial pipeline lists (drawn/quad-pipelines.txt) into new cache folder ==".to_string(),
                );
            }
            // Pull newer F1 edits from disk before merging so in-game changes are never overwritten.
            let disk_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
            if disk_mtime.is_some() && disk_mtime != self.larp_ini_mtime {
                if crate::larp_direct::pull_from_larp_ini(&d, &mut self.settings.options) {
                    if let Some(sp) = self.settings_path.as_deref() {
                        let _ = store::save(sp, &Stored::from_settings(&self.settings));
                    }
                    self.log_line("== Pre-launch sync: pulled newer in-game F1 edits ==".to_string());
                }
            }
            // Merge managed keys into settings.ini / menu_style.ini while preserving all other F1 keys.
            let _ = std::fs::create_dir_all(d.join("7952987A").join("saves"));
            let _ = std::fs::create_dir_all(d.join("7952987A").join("storage"));
            if crate::larp_direct::push_to_larp_ini(
                &d,
                &self.settings.options,
                self.gpu,
                self.settings.dlss_framegen,
            )
            .is_ok()
            {
                self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                self.log_line(
                    "== Pre-launch sync: synced display, resolution, and upscaler/FG settings to data\\7952987A\\settings.ini ==".to_string(),
                );
            }
            let keep_host_pad =
                matches!(self.settings.options.controls_mode, crate::options::ControlsMode::Auto);
            let want_tkc = self.settings.options.tkc_controls
                && !self.settings.options.disable_all_custom_mods
                && !matches!(
                    self.settings.options.controls_mode,
                    crate::options::ControlsMode::Gamepad | crate::options::ControlsMode::DualSense
                );
            if crate::larp_direct::sync_tkc_controls(&root, want_tkc, keep_host_pad) {
                let mode_tag = if keep_host_pad {
                    "KB/M + gamepad"
                } else {
                    "KB/M only"
                };
                self.log_line(format!(
                    "== Enabled TKC native action-level KB/M (TrueKeys v0.3.8 - {mode_tag} - press F9 in-game for keybind menu) =="
                ));
            }
            // ReVIvedMP mod toggles on demand (kept .disabled by default and during precompile).
            let revived_cfg = crate::larp_direct::load_revived_config(&root);
            let want_revived = !precompile_only
                && !self.settings.options.disable_all_custom_mods
                && revived_cfg.enabled;
            crate::larp_direct::sync_revived_mod(&root, want_revived);
            // Sync active trainer DLL state before writing larp-switches.ini so LARP_SDL=0 is accurate.
            if !precompile_only
                && let Err(err) = crate::mods::sync_trainer_files(&root, self.settings.trainer_mode)
            {
                self.log_line(format!("== Failed to sync trainer state: {err} =="));
            }
            match crate::larp_direct::write_larp_switches(
                &root,
                &d,
                &c,
                &self.settings.options,
                &self.hw_report,
                self.settings.rt_tier,
            ) {
                Ok(path) => {
                    if self.gpu == GpuVendor::Amd {
                        self.log_line(
                            "== AMD GPU detected: using VODKA v0.8.1 native RDNA path (bin\\JiangCheVI.exe + Wave32) =="
                                .to_string(),
                        );
                    }
                    self.log_line(format!(
                        "== Wrote hardware-tuned engine switches: {} (RT: {}) ==",
                        path.display(),
                        crate::larp_direct::rt_tier_full_label(self.settings.rt_tier)
                    ));
                }
                Err(err) => self.log_line(format!("== Failed to write larp-switches.ini: {err} ==")),
            }
            // Temporarily quarantine bin\dxgi.dll during precompile to prevent 0x887A0005; restore for gameplay.
            let dxgi_live = root.join("bin").join("dxgi.dll");
            let dxgi_bak = root.join("bin").join("dxgi.dll.preload_bak");
            if precompile_only {
                if dxgi_live.is_file() {
                    let _ = std::fs::rename(&dxgi_live, &dxgi_bak);
                }
            } else if dxgi_bak.is_file() {
                if !dxgi_live.is_file() {
                    let _ = std::fs::rename(&dxgi_bak, &dxgi_live);
                } else {
                    let _ = std::fs::remove_file(&dxgi_bak);
                }
            }
            let dlss_fg_selected = !precompile_only
                && matches!(
                    self.settings.options.framegen,
                    crate::options::FrameGen::Dlss
                        | crate::options::FrameGen::Dlss3x
                        | crate::options::FrameGen::Dlss4x
                );
            let xess_mult = if precompile_only {
                0
            } else {
                self.settings.options.xess_fg_mult
            };
            match crate::larp_direct::sync_sm86_proxy(
                &root,
                self.gpu,
                self.settings.dlss_framegen,
                xess_mult,
                dlss_fg_selected,
            ) {
                Some("xess") => self.log_line(format!(
                    "== Auto-activated dlssg_sm86 v0.4.3 for NVIDIA (Engine=XeSS, XeSS {}x FG unlocked) ==",
                    self.settings.options.xess_fg_mult
                )),
                Some("dlss") => self.log_line(
                    "== Auto-activated dlssg_sm86 v0.4.3 for RTX 20/30 (DLSS-G only, SuperResolution off) ==".to_string(),
                ),
                _ => {}
            }
        }
        if let Err(error) = session::guard(&self.settings, &Tasklist) {
            self.notice = Some(error.to_string());
            return;
        }
        let skip_warm = Arc::new(AtomicBool::new(false));
        let profile = self.profile().clone();
        let repo = match (&self.repo, &self.victory_exe) {
            (Some(repo), _) => repo.clone(),
            (None, Some(_)) => PathBuf::new(),
            (None, None) => {
                self.notice = Some(
                    "JiangChe GTA VI project folder not found. Run the launcher from the project folder or pass --victory-exe <path>."
                        .to_string(),
                );
                return;
            }
        };
        let mut plan = match session::make_plan(
            &self.settings,
            &repo,
            self.victory_exe.as_deref(),
            &profile,
        ) {
            Ok(mut plan) => {
                // Wire the Skip warm switch into the warm step (see `spawn_steps`).
                plan.skip_warm = Arc::clone(&skip_warm);
                plan
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                return;
            }
        };
        // Ask the engine how many pipelines remain so stale ledger entries do not inflate the count.
        if plan.warm.is_some()
            && let Some(exe) = plan.victory_path.clone()
            && let Some(engine) = self.engine_report(&exe, &plan.env)
        {
            plan.trust_engine(engine.to_make, self.settings.always_rewarm);
        }
        // Sync folders.txt only in legacy non-direct mode.
        if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            self.sync_folders_to_engine(None, None);
        }
        // Ensure direct bin\larp.exe receives the right LARP_DATA_DIR.
        if let Some(data_dir) = self.effective_data_dir() {
            let _ = std::fs::create_dir_all(&data_dir);
            plan.env
                .push(("LARP_DATA_DIR".into(), data_dir.into_os_string()));
        }
        if !precompile_only && self.settings.options.fuji3510_deyellow {
            plan.env.push(("LARP_FUJI3510".into(), "1".into()));
            self.log_line("== Color grading: enabled native Fuji3510 de-yellow filter (LARP_FUJI3510=1) ==".to_string());
        }
        // `ray_reconstruction` syncs via settings.ini; never lock F1 with LARP_RR=1.
        let xess_mult = if self.settings.options.xess_fg_mult >= 2 {
            self.settings.options.xess_fg_mult.min(4)
        } else if self.settings.options.frame_generator_override.eq_ignore_ascii_case("xess") {
            2
        } else {
            0
        };
        let nv_sm86_xess = self.gpu == GpuVendor::Nvidia
            && xess_mult >= 3
            && picker::launcher_dir().is_some_and(|r| {
                crate::larp_direct::has_sm86_bundle(&r)
                    && r.join("bin")
                        .join("dlssg_sm86")
                        .join("xefg")
                        .join("xefg_kernels.dll")
                        .is_file()
            });
        if !precompile_only && xess_mult >= 2 && !nv_sm86_xess {
            plan.env.push(("LARP_XESS_FG".into(), xess_mult.to_string().into()));
            self.log_line(format!(
                "== Frame generation: enabled Intel XeSS 3.0.2 native FG ({xess_mult}x) + XeLL (LARP_XESS_FG={xess_mult}, Reflex disabled) =="
            ));
        }
        if !precompile_only
            && !self.settings.options.disable_all_custom_mods
            && let Some(root) = picker::launcher_dir()
        {
            let revived_cfg = crate::larp_direct::load_revived_config(&root);
            if revived_cfg.enabled
                && crate::larp_direct::find_revived_dll(&root)
                    .is_some_and(|(_, active)| active)
            {
                let pairs = crate::larp_direct::revived_env_pairs(&root, &revived_cfg);
                for (k, v) in pairs {
                    plan.env.push((k.into(), v.into()));
                }
                self.log_line(format!(
                    "== ReVIvedMP direct connect: server {} - nickname {} ==",
                    revived_cfg.server.trim(),
                    crate::larp_direct::sanitize_revived_name(&revived_cfg.name)
                ));
            }
        }
        if !precompile_only {
            // Runtime marker is kept out of plaintext logs.
            if !self.anticheat.is_empty() && !self.settings.options.read_bounce {
                self.log_line(format!(
                    "== Notice: detected {} running; if 0x80000003 crashes occur on startup, exit anti-cheat and reboot, or enable Read Bounce Buffer (DARNER_READ_BOUNCE=1) in Launch Settings -> Advanced ==",
                    self.anticheat.join(", ")
                ));
            }
            // Write legacy darner-settings.txt only when direct engine binary is absent.
            if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
                self.sync_to_darner(false);
            }
            // Direct larp.exe: configure NVIDIA shader heap via `nv-profile` to avoid 0x887A0005.
            if let Some(root) = picker::launcher_dir()
                && let Some(larp_exe) = crate::larp_direct::find_larp_exe(&root)
            {
                crate::larp_direct::ensure_nvidia_shader_heap(&larp_exe, &self.hw_report);
            }
            // NVIDIA Smooth Motion lives in the driver's profile, not in VIctory's environment:
            // written now, so the game starts with the switch as the Play page shows it. A failure
            // is reported and the game starts all the same.
            // Mutually exclusive with DLSS frame generation.
            let resolved_fg = crate::options::resolve_framegen(
                &self.settings.options,
                self.settings.dlss_upscaling,
                self.settings.dlss_framegen,
                self.settings.streamline_missing,
            );
            let on = self.settings.dlss_upscaling
                && self.settings.options.smooth_motion
                && resolved_fg.multiplier().is_none();
            match crate::smooth_motion::sync(on) {
                Ok(Some(done)) => self.log_line(format!("== {done} ==")),
                Ok(None) => {}
                Err(error) if on => {
                    self.notice = Some(format!("Failed to enable Smooth Motion: {error}"));
                }
                Err(_) => {}
            }
            if self.gpu == GpuVendor::Nvidia && self.vram_bytes > 0 {
                let bin_dir = self
                    .victory_exe
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    .or_else(|| picker::launcher_dir().map(|d| d.join("bin")));
                match crate::smooth_motion::sync_shader_heap(self.vram_bytes, bin_dir.as_deref()) {
                    Ok(Some(done)) => self.log_line(format!("== {done} ==")),
                    Ok(None) => {}
                    Err(error) => {
                        self.log_line(format!("== NVIDIA shader heap auto-setting skipped: {error} =="));
                    }
                }
            }
        }
        // Only override auto shader heap when the user explicitly chose a larger value.
        let auto_heap_mb = crate::smooth_motion::recommended_shader_heap_mb(self.vram_bytes).unwrap_or(0);
        let manual_heap_mb = self.settings.options.shader_heap >> 20;
        if !precompile_only
            && self.settings.options.shader_heap != 0
            && (auto_heap_mb == 0 || manual_heap_mb > auto_heap_mb)
        {
            match crate::nvgpu::set_shader_heap(self.settings.options.shader_heap) {
                Ok(done) => self.log_line(format!(
                    "== NVIDIA shader heap: {} -> {} (profile: {}, read back {}) ==",
                    crate::nvgpu::label(done.value),
                    format_args!("{:#010x}", done.value),
                    done.profile,
                    format_args!("{:#010x}", done.read_back)
                )),
                Err(error) => self.log_line(format!(
                    "== NVIDIA shader heap not written: {error} (driver lib {}) ==",
                    if crate::nvgpu::present() { "present" } else { "missing" }
                )),
            }
        }
        let mut subtitle_port: Option<u16> = None;
        // Force Windows high-performance dGPU preference (GpuPreference=2) for laptop dual-GPU safety.
        if let Some(dir) = picker::launcher_dir() {
            ensure_high_perf_gpu_preference(&dir);
            // Precompile isolates mods via `LARP_NO_MODS=1` without renaming DLLs on disk.
        }
        if !precompile_only && self.settings.subtitles_enabled {
            if let Some(dir) = picker::launcher_dir()
                && crate::subtitles::check_dir(&dir).ready()
                && let Some(port) = crate::subtitles::pick_free_udp_port()
            {
                plan.env
                    .push(("LARP_SUBTITLE_PORT".into(), port.to_string().into()));
                subtitle_port = Some(port);
                self.log_line(format!(
                    "== Radio subtitles: assigned local D3D12 overlay port 127.0.0.1:{port} =="
                ));
            } else {
                self.log_line("== Radio subtitles: runtime or subtitle pack missing, skipping ==".to_string());
            }
        }
        if !precompile_only
            && self.settings.trainer_mode == crate::mods::TrainerMode::Menyoo
            && self.settings.dlss5_enabled
        {
            self.log_line("== Notice: Menyoo DX12 (bin\\dxgi.dll) and experimental DLSS 5 (ReShade) both hook Present; disable one if it crashes ==".to_string());
        }
        let dlss5_guard = if !precompile_only && self.settings.dlss5_enabled {
            if let Some(dir) = picker::launcher_dir() {
                let is_nvidia = matches!(self.gpu, GpuVendor::Nvidia);
                let gpu_tag = match self.gpu {
                    GpuVendor::Nvidia => "NVIDIA - renodx-dlss5-Chs",
                    GpuVendor::Amd => "AMD - dlssnr_amd",
                    GpuVendor::Intel => "Intel Arc - dlssnr_amd",
                    _ => "Generic - dlssnr_amd",
                };
                match crate::dlss5::Running::prepare(&dir, is_nvidia) {
                    Ok(guard) => {
                        let reshade = crate::dlss5::runtime_dir(&dir).join("ReShade64.dll");
                        plan.env.push(("LARP_RESHADE_DLL".into(), reshade.into_os_string()));
                        self.log_line(format!(
                            "== DLSS 5 (experimental): generated bin\\ReShade.ini and loaded ReShade64.dll ({gpu_tag}) =="
                        ));
                        guard
                    }
                    Err(err) => {
                        self.log_line(format!("== DLSS 5 (experimental) skipped: {err} =="));
                        crate::dlss5::Running::none()
                    }
                }
            } else {
                crate::dlss5::Running::none()
            }
        } else {
            if let Some(dir) = picker::launcher_dir() {
                crate::dlss5::cleanup_staged(&dir);
            }
            crate::dlss5::Running::none()
        };
        let steps: Result<Vec<Step>, jiangche_core::run::RunError> = if precompile_only {
            launch::preload_steps(&plan, preload_all)
        } else {
            launch::play_steps(&plan, self.settings.options.warm_first)
        };
        // Log why warm-up will run or be skipped for easier troubleshooting.
        if let Some(warm) = plan.warm.as_ref() {
            self.log_line(if warm.needed {
                format!("== Warm-up: {} pipelines to build ==", warm.left)
            } else if warm.left == 0 {
                "== Warm-up: no pending pipelines in ledger (none recorded or all built) ==".to_string()
            } else {
                format!(
                    "== Warm-up: skipping ({} remaining, prior attempt made no progress or unsupported) ==",
                    warm.left
                )
            });
        }
        let warm_left = plan.warm.as_ref().filter(|warm| warm.needed).map(|warm| warm.left);
        match steps {
            Ok(steps) => self.spawn_steps(steps, precompile_only, skip_warm, warm_left, subtitle_port, dlss5_guard),
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    fn spawn_steps(
        &mut self,
        steps: Vec<Step>,
        shaders_only: bool,
        skip_warm: Arc<AtomicBool>,
        warm_left: Option<u64>,
        subtitle_port: Option<u16>,
        dlss5: crate::dlss5::Running,
    ) {
        let labels: Vec<String> = steps.iter().map(|s| s.label.clone()).collect();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        job::spawn_cancellable(steps, tx, Arc::clone(&cancel));
        self.plan_warm_left = warm_left;
        // larp natively supports KB/M and bin\controls.ini; do not launch legacy jiangche-mnk.exe.
        let mnk = crate::mnk::Running::none();
        let subtitles = if let (Some(port), Some(dir)) = (subtitle_port, picker::launcher_dir()) {
            match crate::subtitles::Running::start(
                &dir,
                port,
                self.settings.subtitles_top,
                self.settings.subtitles_bilingual,
            ) {
                Ok(r) => r,
                Err(err) => {
                    self.log_line(format!("== Failed to start radio subtitles helper: {err} =="));
                    crate::subtitles::Running::none()
                }
            }
        } else {
            crate::subtitles::Running::none()
        };
        self.running = Some(Running {
            events: rx,
            shaders_only,
            stages: launch_progress::stages_of(&labels),
            cancel,
            skip_warm,
            mnk,
            subtitles,
            dlss5,
        });
        self.step = None;
        self.summary = Summary::default();
        self.tracker = Tracker::start(self.now_secs());
        self.banner = None;
        self.notice = None;
    }

    /// Re-measure cache folder disk usage on a background thread without blocking the UI.
    pub fn refresh_cache_info(&mut self) {
        if self.cache_info_rx.is_some() {
            return;
        }
        let Some(dir) = self.cache_dir.clone() else {
            self.cache_info = None;
            self.cache_info_rx = None;
            return;
        };
        // Clear old result before switching folders so stale numbers are not displayed.
        self.cache_info = None;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::cache::describe(&dir));
        });
        self.cache_info_rx = Some(rx);
    }

    /// Collect the background cache size result when ready.
    pub fn poll_cache_info(&mut self) {
        let Some(rx) = &self.cache_info_rx else { return };
        match rx.try_recv() {
            Ok(info) => {
                self.cache_info = Some(info);
                self.cache_info_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // Worker exited unexpectedly: clear instead of spinning on Calculating...
                self.cache_info = None;
                self.cache_info_rx = None;
            }
        }
    }

    /// Scan all local drives and AppData for residual shader caches on a background thread.
    pub fn start_scan_all_caches(&mut self) {
        if self.scanned_caches_rx.is_some() {
            return;
        }
        let current = self.cache_dir.clone();
        let root = crate::picker::launcher_dir();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = crate::cache::scan_all_caches(current.as_deref(), root.as_deref());
            let _ = tx.send(found);
        });
        self.scanned_caches_rx = Some(rx);
    }

    pub fn poll_scanned_caches(&mut self) {
        let Some(rx) = &self.scanned_caches_rx else { return };
        match rx.try_recv() {
            Ok(list) => {
                self.scanned_caches = Some(list);
                self.scanned_caches_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scanned_caches_rx = None;
            }
        }
    }

    /// Safely clean a specific detected cache directory (removes only pipelines/shaders/dstorage/images and ledgers).
    pub fn clean_specific_cache(&mut self, dir: &std::path::Path) {
        match crate::cache::clean_cache_safe(dir) {
            Ok(cache::CleanOutcome::Removed) => {
                self.notice = Some(format!("Safely cleaned cache: {}", dir.display()));
                if self.cache_dir.as_deref() == Some(dir) {
                    self.cache_ready = false;
                    self.pipelines = None;
                    self.backlog = None;
                    self.engine = None;
                    self.engine_key = None;
                    self.translated_shaders = 0;
                    self.refresh_cache_info();
                }
                if let Some(list) = &mut self.scanned_caches {
                    list.retain(|item| item.dir != dir);
                }
            }
            Ok(cache::CleanOutcome::NothingToClean) => {
                self.notice = Some(format!("No residual shader cache left in: {}", dir.display()));
                if let Some(list) = &mut self.scanned_caches {
                    list.retain(|item| item.dir != dir);
                }
            }
            Err(err) => {
                self.notice = Some(err.to_string());
            }
        }
    }

    /// Clean all non-active legacy residual caches, preserving the current cache.
    pub fn clean_all_residual_caches(&mut self) {
        let targets: Vec<(std::path::PathBuf, u64)> = self
            .scanned_caches
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|c| !c.is_current)
                    .map(|c| (c.dir.clone(), c.bytes))
                    .collect()
            })
            .unwrap_or_default();
        if targets.is_empty() {
            self.notice = Some("No residual caches found on other drives or folders.".to_string());
            return;
        }
        let mut ok_count = 0usize;
        let mut freed_bytes = 0u64;
        let mut errs = Vec::new();
        for (dir, bytes) in targets {
            match crate::cache::clean_cache_safe(&dir) {
                Ok(cache::CleanOutcome::Removed) => {
                    ok_count += 1;
                    freed_bytes += bytes;
                    if let Some(list) = &mut self.scanned_caches {
                        list.retain(|item| item.dir != dir);
                    }
                }
                Ok(cache::CleanOutcome::NothingToClean) => {
                    if let Some(list) = &mut self.scanned_caches {
                        list.retain(|item| item.dir != dir);
                    }
                }
                Err(e) => errs.push(e.to_string()),
            }
        }
        let freed_gb = freed_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if errs.is_empty() {
            self.notice = Some(format!(
                "Cleaned {ok_count} residual cache(s), freeing about {freed_gb:.2} GB."
            ));
        } else {
            self.notice = Some(format!(
                "Cleaned {ok_count} ({freed_gb:.2} GB); {} failed: {}",
                errs.len(),
                errs[0]
            ));
        }
    }

    /// Cleans the shader cache after the user confirmed.
    pub fn clean_cache(&mut self) {
        self.confirm_clean = false;
        let Some(dir) = self.cache_dir.clone() else {
            self.notice = Some("Cannot find cache folder: LOCALAPPDATA is not set.".to_string());
            return;
        };
        let cleaned = cache::clean_cache(&dir);
        // With the cache gone, forget BOTH the primary and fallback warm markers and reset live UI state.
        let forgotten = if cleaned.is_ok() {
            let mut warn = String::new();
            if let Some(marker) =
                crate::warm_state::marker_path(std::env::var_os("LOCALAPPDATA").as_deref())
                && let Err(e) = crate::warm_state::forget_marker(&marker)
            {
                warn.push_str(&format!(" (could not remove {}: {e})", marker.display()));
            }
            let fallback = crate::warm_state::fallback_marker(&dir);
            if let Err(e) = crate::warm_state::forget_marker(&fallback) {
                warn.push_str(&format!(" (could not remove {}: {e})", fallback.display()));
            }
            self.cache_ready = false;
            self.pipelines = None;
            self.backlog = None;
            self.engine = None;
            self.engine_key = None;
            self.translated_shaders = 0;
            self.refresh_cache_info();
            if warn.is_empty() { Ok(()) } else { Err(warn) }
        } else {
            Ok(())
        };
        let mut notice = match cleaned {
            Ok(cache::CleanOutcome::Removed) => format!("Cleared shader cache: {}", dir.display()),
            Ok(cache::CleanOutcome::NothingToClean) => "No shader cache to clear.".to_string(),
            Err(error) => error.to_string(),
        };
        if let Err(warning) = forgotten {
            notice.push_str(&warning);
        }
        self.notice = Some(notice);
    }

    /// Poll PortWatch snapshot results (loads cache/network once on first visit).
    pub fn poll_portwatch(&mut self) {
        if let Some(rx) = &self.portwatch_rx {
            match rx.try_recv() {
                Ok(snapshot) => {
                    self.portwatch = Some(snapshot);
                    self.portwatch_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.portwatch_rx = None,
            }
        }
        if self.portwatch.is_none() && self.portwatch_rx.is_none() && !self.portwatch_tried {
            self.portwatch_tried = true;
            self.spawn_portwatch(false);
        }
    }

    /// Refresh PortWatch data online; keep existing snapshot on failure.
    pub fn refresh_portwatch(&mut self) {
        if self.portwatch_rx.is_some() {
            return;
        }
        self.spawn_portwatch(true);
    }

    fn spawn_portwatch(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.portwatch_rx = Some(rx);
        std::thread::spawn(move || {
            let snapshot = if force {
                crate::portwatch::refresh().unwrap_or_else(crate::portwatch::load)
            } else {
                crate::portwatch::load()
            };
            let _ = tx.send(snapshot);
        });
    }

    pub fn poll_board(&mut self) {
        if let Some(rx) = &self.board_rx {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    self.board = Some(data);
                    self.board_error = None;
                    self.board_rx = None;
                }
                Ok(Err(e)) => {
                    self.board_error = Some(e);
                    self.board_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.board_rx = None,
            }
        }
        if self.board.is_none() && self.board_rx.is_none() && !self.board_tried {
            self.board_tried = true;
            self.spawn_board(false);
        }
    }

    pub fn refresh_board(&mut self) {
        if self.board_rx.is_some() {
            return;
        }
        self.board_error = None;
        self.spawn_board(true);
    }

    fn spawn_board(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.board_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::portwatch_board::load_leaderboard(force));
        });
    }

    pub fn poll_fps_samples(&mut self) {
        if let Some(rx) = &self.fps_samples_rx {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    self.fps_samples = Some(data);
                    self.fps_samples_error = None;
                    self.fps_samples_rx = None;
                }
                Ok(Err(e)) => {
                    self.fps_samples_error = Some(e);
                    self.fps_samples_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.fps_samples_rx = None,
            }
        }
        if self.fps_samples.is_none() && self.fps_samples_rx.is_none() && !self.fps_samples_tried {
            self.fps_samples_tried = true;
            self.spawn_fps_samples(false);
        }
    }

    pub fn refresh_fps_samples(&mut self) {
        if self.fps_samples_rx.is_some() {
            return;
        }
        self.fps_samples_error = None;
        self.spawn_fps_samples(true);
    }

    fn spawn_fps_samples(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.fps_samples_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::portwatch_board::load_samples(force));
        });
    }

    /// Query the engine once for remaining pipeline count, cached by `(exe, cache_dir, env)`.
    pub fn engine_report(&mut self, exe: &std::path::Path, env: &jiangche_core::run::Env) -> Option<crate::pipelines::Engine> {
        let key = format!(
            "{}|{}|{}",
            crate::warm_state::build_id(exe),
            self.cache_dir
                .as_ref()
                .map_or(String::new(), |dir| dir.display().to_string()),
            crate::warm_state::env_key(env),
        );
        if self.engine_key.as_deref() == Some(key.as_str()) {
            return self.engine;
        }
        self.engine = crate::pipelines::probe(
            exe,
            env,
            std::time::Duration::from_secs(25),
        );
        if self.engine.is_some() {
            self.engine_key = Some(key);
        }
        self.engine
    }

    /// Probe engine remaining count when opening the Shaders page if not yet probed.
    pub fn probe_engine_now(&mut self) {
        if self.engine_key.is_some() {
            return;
        }
        self.translated_shaders = self
            .cache_dir
            .as_deref()
            .map(|dir| crate::pipelines::count_translated_shaders(dir, 100_000))
            .unwrap_or(0);
        // The larp engine has no legacy `victory warm --used --limit 0` offline probe command.
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            self.engine_key = Some("larp".to_string());
            return;
        }
        let profile = self.profile().clone();
        let Ok(plan) = session::make_plan(
            &self.settings,
            &self.repo_or_empty(),
            self.victory_exe.as_deref(),
            &profile,
        ) else {
            return;
        };
        if let Some(exe) = plan.victory_path.clone() {
            let _ = self.engine_report(&exe, &plan.env);
        }
    }

    /// Asynchronously read Toolbox system status to avoid blocking the UI thread when switching tabs.
    pub fn ensure_toolbox_async(&mut self) {
        if self.toolbox.is_some() || self.toolbox_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.toolbox_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::toolbox::read());
        });
    }

    fn poll_toolbox(&mut self) {
        if let Some(rx) = &self.toolbox_rx {
            if let Ok(checks) = rx.try_recv() {
                self.toolbox = Some(checks);
                self.toolbox_rx = None;
            }
        }
    }

    /// Drains the results of the threads started earlier.
    pub fn poll(&mut self) {
        self.poll_dialog();
        self.poll_verify();
        self.poll_manifest();
        self.poll_job();
        self.poll_game_exit();
        self.poll_diag_export();
        self.poll_larp_ini_live();
        self.poll_pipelines();
        self.poll_update();
        self.poll_cache_info();
        self.poll_scanned_caches();
        self.poll_toolbox();
        self.music.poll();
        // Mark startup update check flag on first poll (does nothing if update.txt is unconfigured).
        if !self.update_auto_checked {
            self.update_auto_checked = true;
        }
    }

    /// Poll the detached game PID every second and report/clean up when it exits.
    fn poll_game_exit(&mut self) {
        let Some(pid) = self.game_pid else { return };
        let now = self.now_secs();
        if now < self.game_checked_at + 1.0 {
            return;
        }
        self.game_checked_at = now;
        if crate::processes::alive(pid) {
            return;
        }
        self.game_pid = None;
        self.active_subtitles = None;
        self.active_dlss5 = None;
        let mut had_error_cause: Option<String> = None;
        if let Some(mon) = self.session_monitor.take() {
            let report = mon.finish();
            if let Some(err) = report
                .causes
                .iter()
                .find(|c| matches!(c.severity, crate::telemetry::Severity::Error))
            {
                had_error_cause = Some(err.title.clone());
            }
            self.log_line(report.copy_text());
            self.session_history.insert(0, report.clone());
            self.session_history.truncate(10);
            self.diag_selected = 0;
            self.diag_view_live = false;
            self.last_session_report = Some(report);
        }
        let played = self
            .game_started_at
            .take()
            .map(|at| at.elapsed().as_secs())
            .unwrap_or(0);
        if let Some(err_title) = had_error_cause {
            let reason = format!(
                "Last session exited abnormally after {played} s ({err_title}). Use Safe Mode launch to temporarily disable custom mods and frame generation."
            );
            crate::diag_bundle::save_crash_reason(&reason);
            self.last_crash_reason = Some(reason);
        } else if played < 45 {
            let reason = format!(
                "Last session exited after only {played} s (possible startup crash). Use Safe Mode launch to troubleshoot without custom mods or experimental options."
            );
            crate::diag_bundle::save_crash_reason(&reason);
            self.last_crash_reason = Some(reason);
        } else {
            self.dismiss_crash_banner();
        }
        let time = if played >= 60 {
            format!("{}m {}s", played / 60, played % 60)
        } else {
            format!("{played}s")
        };
        // Auto-backup active data folder in the background after the game exits.
        let is_direct = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if is_direct {
            if let Some(data_dir) = self.effective_data_dir() {
                std::thread::spawn(move || {
                    let _ = crate::userdata::backup_dir_to_root(&data_dir, "data");
                });
            }
        } else if let Some(home) = self.active_home_dir() {
            std::thread::spawn(move || {
                let _ = crate::userdata::snapshot(&home);
            });
        }
        // Resume launcher background music if still enabled.
        self.music.resume_after_game();
        if self.minimized {
            self.minimized = false;
            self.restore_requested = true;
        }
        self.refresh_saves();
        // Pull any in-game F1/F10 settings saved during the session back into the launcher.
        let mut synced = 0usize;
        if let Some(data_dir) = self.effective_data_dir() {
            if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options) {
                synced = 1;
                let stored = Stored::from_settings(&self.settings);
                if let Some(path) = &self.settings_path {
                    let _ = store::save(path, &stored);
                }
                self.last_saved = stored;
            }
            self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
        }
        if synced == 0 {
            synced = self.sync_from_darner_if_newer();
        }
        self.log_line(format!("== Game exited (played {time}) =="));
        self.notice = Some(if synced > 0 {
            format!("Game exited (played {time}); synced {synced} settings from in-game F1 menu.")
        } else {
            format!("Game exited (played {time}).")
        });
        // Pipelines from this session entered the ledger; re-query the engine next time.
        self.engine = None;
        self.engine_key = None;
    }

    /// Move away any stray `.victory-root` source-tree marker before launch so saves remain writable.
    fn sweep_source_marker(&mut self) {
        let Some(dir) = crate::picker::launcher_dir() else {
            return;
        };
        match crate::policy::move_marker(&dir) {
            Ok(Some(moved)) => self.log_line(format!(
                "== Moved {}: source-tree marker stops the engine from writing data. Renamed to {} ==",
                crate::policy::MARKER,
                moved.file_name().unwrap_or_default().to_string_lossy()
            )),
            Ok(None) => {}
            Err(error) => self.log_line(format!(
                "== Could not move {}: {error}; game may exit immediately on launch ==",
                crate::policy::MARKER
            )),
        }
    }

    /// Move aside stale MFG crash residue into `bin\_mfgstate_bad\` so the next launch starts clean.
    fn sweep_mfg_residue(&mut self) {
        let Some(bin) = self.victory_exe.as_deref().and_then(std::path::Path::parent) else {
            return;
        };
        match crate::mfg_state::sweep(bin) {
            Ok(0) => {}
            Ok(moved) => self.log_line(format!(
                "== Cleared {moved} stale MFG state files into bin\\\\{} ==",
                crate::mfg_state::BAD_FOLDER
            )),
            Err(error) => self.log_line(format!("== Could not clear MFG residue: {error} ==")),
        }
    }

    /// Poll the engine pipeline ledger (every 3 s while warming, every 30 s when idle).
    fn poll_pipelines(&mut self) {
        let now = self.now_secs();
        let warming = self.step.as_deref().is_some_and(crate::launch::is_warm_step);
        let every = if warming { 3.0 } else { 30.0 };
        if now - self.pipelines_checked_at < every {
            return;
        }
        self.pipelines_checked_at = now;
        // Count only this machine device group once reported by the engine.
        let device = self.summary.device.as_deref();
        let fresh = self
            .cache_dir
            .as_deref()
            .and_then(|dir| pipelines::read_for(dir, device));
        // Remaining used-pipeline count drives warm-up decisions (`warm_state`).
        self.backlog = self
            .cache_dir
            .as_deref()
            .and_then(pipelines::backlog);
        if fresh == self.pipelines {
            return;
        }
        if warming && let Some(ledger) = fresh {
            self.log_line(format!(
                "Warm-up progress: {} pipelines built ({} skipped)",
                ledger.made, ledger.failed
            ));
        }
        self.pipelines = fresh;
    }

    /// Watch `data\7952987A\{settings,menu_style,controls}.ini` every second for live bidirectional sync.
    fn poll_larp_ini_live(&mut self) {
        let now = self.now_secs();
        if now - self.larp_ini_checked_at < 1.0 {
            return;
        }
        self.larp_ini_checked_at = now;
        let Some(data_dir) = self.effective_data_dir() else {
            return;
        };
        let Some(disk_mtime) = crate::larp_direct::larp_ini_max_mtime(&data_dir) else {
            return;
        };
        if self.larp_ini_mtime.is_some_and(|prev| disk_mtime <= prev) {
            return;
        }
        self.larp_ini_mtime = Some(disk_mtime);
        if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options) {
            let stored = Stored::from_settings(&self.settings);
            if let Some(path) = &self.settings_path {
                let _ = store::save(path, &stored);
            }
            self.last_saved = stored;
            self.log_line("== Live-synced latest settings from in-game F1 menu ==".to_string());
        }
    }

    /// Writes the settings file when something changed since the last write.
    pub fn save_settings_if_changed(&mut self) {
        let now = Stored::from_settings(&self.settings);
        if now == self.last_saved {
            return;
        }
        // Sync liquid glass theme opacity and accent palette.
        crate::theme::set_glass_opacity(self.settings.glass_opacity);
        crate::theme::set_palette_index(self.settings.theme_palette as usize);
        // Write only changed option diffs into `data\7952987A\settings.ini` and refresh mtime.
        if now.options != self.last_saved.options {
            if let Some(data_dir) = self.effective_data_dir() {
                if crate::larp_direct::push_diff_to_larp_ini(
                    &data_dir,
                    &self.last_saved.options,
                    &self.settings.options,
                    self.gpu,
                    self.settings.dlss_framegen,
                )
                .is_ok()
                {
                    self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
                }
            }
            if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
                self.sync_to_darner(false);
            }
        }
        if let Some(path) = &self.settings_path
            && let Err(error) = store::save(path, &now)
        {
            self.notice = Some(format!("Could not save settings: {error}"));
        }
        self.last_saved = now;
    }

    /// Push all launcher F1 settings to `settings.ini` + `menu_style.ini` (or legacy `darner-settings.txt`).
    pub fn sync_to_darner(&mut self, notify: bool) {
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            let Some(data_dir) = self.effective_data_dir() else {
                if notify {
                    self.notice = Some("Data folder not found; could not write F1 settings.".to_string());
                }
                return;
            };
            match crate::larp_direct::push_to_larp_ini(
                &data_dir,
                &self.settings.options,
                self.gpu,
                self.settings.dlss_framegen,
            ) {
                Ok(()) => {
                    self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
                    if notify {
                        let ini = crate::larp_direct::settings_ini_path(&data_dir);
                        self.notice = Some(format!(
                            "Synced all launcher settings to {} and menu_style.ini.",
                            ini.display()
                        ));
                    }
                }
                Err(error) => {
                    if notify {
                        self.notice = Some(format!("Failed to write F1 settings file: {error}"));
                    }
                }
            }
            return;
        }
        let Some(path) = self.darner_settings_path() else {
            if notify {
                self.notice = Some("Launcher folder not found; could not write darner-settings.txt.".to_string());
            }
            return;
        };
        let resolved_fg = crate::options::resolve_framegen(
            &self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.streamline_missing,
        );
        match crate::darner_sync::write_file(
            &path,
            &self.settings.options,
            &self.settings,
            self.vram_bytes,
            resolved_fg,
        ) {
            Ok(mtime) => {
                self.darner_settings_mtime = mtime;
                if notify {
                    self.notice = Some(format!("Synced launcher settings to {}.", path.display()));
                }
            }
            Err(error) => {
                if notify {
                    self.notice = Some(format!("Failed to write F1 settings file: {error}"));
                }
            }
        }
    }

    /// Import in-game F1/F2/F3 changes if `folders.txt` or `darner-settings.txt` is newer than last sync.
    pub fn sync_from_darner_if_newer(&mut self) -> usize {
        let folder_changed = usize::from(self.sync_folders_from_engine_if_newer());
        let Some(path) = self.darner_settings_path() else {
            return folder_changed;
        };
        let Some(mtime) = crate::darner_sync::file_mtime(&path) else {
            return folder_changed;
        };
        if self.darner_settings_mtime.is_some_and(|prev| mtime <= prev) {
            return folder_changed;
        }
        match crate::darner_sync::import_file_for(
            &path,
            &mut self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.dlss_mfg,
        ) {
            Ok(changed) => {
                self.darner_settings_mtime = Some(mtime);
                if changed > 0 {
                    // Save directly to settings.toml without rewriting darner-settings.txt.
                    let now = Stored::from_settings(&self.settings);
                    if let Some(sp) = &self.settings_path {
                        let _ = store::save(sp, &now);
                    }
                    self.last_saved = now;
                    self.log_line(format!(
                        "== Synced {changed} settings from in-game F1/F2/F3 ({}) ==",
                        path.display()
                    ));
                }
                changed + folder_changed
            }
            Err(_) => folder_changed,
        }
    }

    /// Manually pull latest settings from in-game F1 config files immediately.
    pub fn sync_from_darner_now(&mut self) {
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            let Some(data_dir) = self.effective_data_dir() else {
                self.notice = Some("Data folder not found.".to_string());
                return;
            };
            let ini = crate::larp_direct::settings_ini_path(&data_dir);
            let style = crate::larp_direct::menu_style_ini_path(&data_dir);
            if !ini.is_file() && !style.is_file() {
                self.notice = Some(format!(
                    "{} not found yet (launch the game or save in the F1 menu once).",
                    ini.display()
                ));
                return;
            }
            let changed = crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options);
            self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
            let now = Stored::from_settings(&self.settings);
            if let Some(sp) = &self.settings_path {
                let _ = store::save(sp, &now);
            }
            self.last_saved = now;
            self.notice = Some(if changed {
                format!("Synced latest settings from in-game F1 ({}).", ini.display())
            } else {
                "Launcher and in-game F1 settings are already in sync.".to_string()
            });
            return;
        }
        let folder_changed = if let Some(fp) = crate::folders_sync::file()
            && fp.is_file()
        {
            self.folders_mtime = crate::folders_sync::file_mtime(&fp);
            self.import_folders_from_file(&fp)
        } else {
            false
        };
        let Some(path) = self.darner_settings_path() else {
            self.notice = Some("Launcher folder not found.".to_string());
            return;
        };
        if !path.is_file() {
            if folder_changed {
                let now = Stored::from_settings(&self.settings);
                if let Some(sp) = &self.settings_path {
                    let _ = store::save(sp, &now);
                }
                self.last_saved = now;
                self.notice = Some("Synced data/cache folders from in-game F1 tools!".to_string());
                return;
            }
            self.notice = Some(format!("{} not found yet (launch the game or save in the F1 menu once).", path.display()));
            return;
        }
        match crate::darner_sync::import_file_for(
            &path,
            &mut self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.dlss_mfg,
        ) {
            Ok(changed) => {
                let total = changed + usize::from(folder_changed);
                self.darner_settings_mtime = crate::darner_sync::file_mtime(&path);
                let now = Stored::from_settings(&self.settings);
                if let Some(sp) = &self.settings_path {
                    let _ = store::save(sp, &now);
                }
                self.last_saved = now;
                self.notice = Some(if total > 0 {
                    format!("Synced {total} settings from in-game F1/F2/F3!")
                } else {
                    "Launcher and in-game F1/F2/F3 settings are already in sync.".to_string()
                });
            }
            Err(error) => self.notice = Some(format!("Failed to read F1 settings file: {error}")),
        }
    }

    /// Locate and open the game/engine logs folder (preferring `%LOCALAPPDATA%\JiangChe VI\logs`).
    pub fn open_game_log_dir(&mut self) {
        let root = picker::launcher_dir();
        let data = self.effective_data_dir();
        let game = self.settings.game_path();
        let local = std::env::var_os("LOCALAPPDATA");
        match crate::detached::find_game_log_dir(
            data.as_deref(),
            root.as_deref(),
            game.as_deref(),
            local.as_deref(),
        ) {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                if let Some(latest) = crate::detached::newest_game_log(&dir) {
                    if !crate::detached::reveal_in_explorer(&latest) {
                        crate::app_update::open_url(&dir.display().to_string());
                    }
                    self.notice = Some(format!("Located latest game log: {}", latest.display()));
                } else {
                    crate::app_update::open_url(&dir.display().to_string());
                    self.notice = Some(format!("Opened game log folder: {}", dir.display()));
                }
            }
            None => {
                self.notice = Some("Game log folder not found.".to_string());
            }
        }
    }

    /// Open the persistent launcher log file (`%LOCALAPPDATA%\JiangChe VI\launcher\logs\launcher.log`).
    pub fn open_launcher_log_dir(&mut self) {
        let root = picker::launcher_dir();
        let local = std::env::var_os("LOCALAPPDATA");
        if let Some(file) = crate::detached::launcher_log_file(local.as_deref()) {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if file.is_file() {
                if !crate::detached::reveal_in_explorer(&file) {
                    if let Some(dir) = file.parent() {
                        crate::app_update::open_url(&dir.display().to_string());
                    }
                }
                self.notice = Some(format!("Located launcher log: {}", file.display()));
                return;
            }
        }
        match crate::detached::find_launcher_log_dir(root.as_deref(), local.as_deref()) {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
                self.notice = Some(format!("Opened launcher log folder: {}", dir.display()));
            }
            None => {
                self.notice = Some("Launcher log folder not found (LOCALAPPDATA is not set).".to_string());
            }
        }
    }

    /// Apply safe hardware-based recommended defaults while keeping game/cache/save/music/window preferences.
    pub fn apply_recommended_settings(&mut self) {
        let mut opts = crate::options::LaunchOptions::default();
        opts.raytracing = false;
        opts.rt_mode = crate::options::RtMode::Off;
        opts.ambient = true;
        opts.bvh_stub = true;
        opts.auto_flush = true;
        opts.ime_english = true;
        self.settings.options = opts;
        self.settings.jobs = 0;
        self.settings.always_rewarm = false;
        self.settings.skip_process_check = false;
        self.settings.overrides.clear();
        self.apply_hw_recommendation();
    }

    /// Whether the Low-End Playable preset mode is currently active.
    pub fn is_low_end_playable_active(&self) -> bool {
        self.settings.options.low_end_playable
    }

    /// Toggle the Low-End Playable preset (Route A lighting + low internal quality/culling + VRS + Series S + Performance upscaling + 2x FG).
    pub fn toggle_low_end_playable(&mut self) {
        if self.is_low_end_playable_active() {
            self.settings.options.low_end_playable = false;
            self.settings.auto_hw_opt = true;
            self.apply_recommended_settings();
            self.save_settings_if_changed();
            self.notice = Some("Disabled Low-End Playable preset; restored hardware-based recommendations.".to_string());
            return;
        }
        let opts = &mut self.settings.options;
        opts.low_end_playable = true;
        opts.console = crate::options::Console::SeriesS;
        opts.dlss_mode = crate::options::DlssMode::Performance;
        opts.volumetrics_half_rate = true;
        opts.fps_cap = crate::options::FpsCap::Unlimited;
        opts.texture_detail = if self.vram_bytes > 0 && self.vram_bytes <= 6 * 1024 * 1024 * 1024 {
            crate::options::TextureDetail::Medium
        } else {
            crate::options::TextureDetail::High
        };
        opts.framegen = if self.gpu == crate::host::GpuVendor::Nvidia {
            crate::options::FrameGen::Dlss
        } else {
            crate::options::FrameGen::Fsr3
        };
        self.settings.rt_tier = 0;
        self.settings.full_ray_tracing = false;
        self.settings.auto_hw_opt = false;
        self.save_settings_if_changed();
        self.notice = Some(
            "Enabled Low-End Playable preset: Route A + low quality/culling + VRS + Series S + Performance upscaling + 2x FG (press F9 in-game to tweak crowd/LOD density).".to_string(),
        );
    }

    /// Reset all launch options and overrides to factory defaults (game folder, saves, cache path, and music preserved).
    pub fn reset_launch_options(&mut self) {
        self.settings.options = crate::options::LaunchOptions::default();
        self.settings.jobs = 0;
        self.settings.always_rewarm = false;
        self.settings.skip_process_check = false;
        self.settings.overrides.clear();
        self.sync_to_darner(false);
        self.notice = Some("Reset all launch settings to factory defaults (game folder, saves, and cache path unchanged).".to_string());
    }

    pub(crate) fn log_line(&mut self, line: String) {
        append_launcher_log_file(&line);
        self.log.push_back(line);
        while self.log.len() > LOG_CAPACITY {
            self.log.pop_front();
        }
    }
}

/// Persist launcher console logs to `%LOCALAPPDATA%\JiangChe VI\launcher\logs\launcher.log`, rotating previous to `launcher-prev.log`.
fn append_launcher_log_file(line: &str) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};

    static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    let lock = FILE.get_or_init(|| {
        let local = std::env::var_os("LOCALAPPDATA");
        let file = crate::detached::launcher_log_file(local.as_deref()).and_then(|path| {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
                if path.is_file() {
                    let _ = std::fs::rename(&path, dir.join("launcher-prev.log"));
                }
            }
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&path)
                .ok()
        });
        Mutex::new(file)
    });
    if let Ok(mut guard) = lock.lock() {
        if let Some(f) = guard.as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Check whether a saved custom directory (`cache_dir` / `home_dir` / `save_dir`) is missing, temp-archive, or deleted legacy package shell.
fn is_stale_or_ghost_user_path(raw: &str, cur_root: Option<&Path>) -> bool {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return false;
    }
    let p = PathBuf::from(trimmed);
    if !p.is_dir() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase().replace('/', "\\");
    if lower.contains("rar$")
        || lower.contains(".rartemp")
        || lower.contains("\\temp\\7z")
        || lower.contains("\\temp\\wz")
    {
        return true;
    }
    let cur_norm = cur_root.map(|r| r.to_string_lossy().to_ascii_lowercase());
    for anc in p.ancestors() {
        let Some(name) = anc.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let nl = name.to_ascii_lowercase();
        let is_versioned_pkg = (nl.starts_with("jiangche gta vi v") || nl.starts_with("anyxboxx"))
            && cur_norm.as_deref() != Some(anc.to_string_lossy().to_ascii_lowercase().as_str());
        if is_versioned_pkg && !anc.join("JiangChe GTA VI.exe").is_file() {
            return true;
        }
    }
    false
}

/// List sibling legacy package folders sorted newest-first.
fn sibling_packages(cur_root: &Path) -> Vec<PathBuf> {
    let Some(parent) = cur_root.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut siblings: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() || p == cur_root {
            continue;
        }
        if !p.join("bin").join("victory.exe").is_file()
            && !crate::larp_direct::has_direct_engine(&p)
            && !p.join("engine-home").is_dir()
        {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        siblings.push((mtime, p));
    }
    siblings.sort_by(|a, b| b.0.cmp(&a.0));
    siblings.into_iter().map(|(_, p)| p).collect()
}

/// Synchronously migrate old saves and F1 configs (`settings.ini` / `menu_style.ini`) from legacy locations.
fn auto_migrate_saves_and_ini(cur_root: &Path) {
    let target_data = crate::larp_direct::default_user_data_dir()
        .unwrap_or_else(|| cur_root.join("data"));
    let cur_title_dir = target_data.join("7952987A");
    let cur_saves = cur_title_dir.join("saves");
    let cur_settings = cur_title_dir.join("settings.ini");
    let need_saves = !dir_has_real_files(&cur_saves);
    let need_ini = !cur_settings.is_file();
    if !need_saves && !need_ini {
        return;
    }

    let mut data_candidates: Vec<PathBuf> = Vec::new();
    // 0. Legacy data\7952987A inside the package folder (migrates to Documents).
    data_candidates.push(cur_root.join("data").join("7952987A"));
    // 1. Old engine-home\data left by an in-place upgrade extraction.
    data_candidates.push(cur_root.join("engine-home").join("data").join("7952987A"));
    // 2. Sibling legacy packages (data and engine-home\data).
    for sib in sibling_packages(cur_root) {
        data_candidates.push(sib.join("data").join("7952987A"));
        data_candidates.push(sib.join("engine-home").join("data").join("7952987A"));
    }
    // 3. Historical default paths under %LOCALAPPDATA%.
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let base = PathBuf::from(local);
        for sub in ["larp", "darner", "JiangChe VI", "victory"] {
            data_candidates.push(base.join(sub).join("data").join("7952987A"));
        }
    }

    if need_saves {
        for cand in &data_candidates {
            let src = cand.join("saves");
            if dir_has_real_files(&src) {
                let _ = mirror_tree(&src, &cur_saves, false);
                break;
            }
        }
    }
    if need_ini {
        for cand in &data_candidates {
            let src_ini = cand.join("settings.ini");
            if src_ini.is_file() {
                let _ = std::fs::create_dir_all(&cur_title_dir);
                let _ = std::fs::copy(&src_ini, &cur_settings);
                let src_style = cand.join("menu_style.ini");
                let dst_style = cur_title_dir.join("menu_style.ini");
                if src_style.is_file() && !dst_style.is_file() {
                    let _ = std::fs::copy(&src_style, &dst_style);
                }
                break;
            }
        }
    }
}

/// Migrate shader and pipeline caches in the background using NTFS hardlinks where possible.
fn auto_migrate_shader_cache(cur_root: &Path) {
    let cur_cache = cur_root.join("cache");
    if dir_has_real_files(&cur_cache) {
        return;
    }
    let mut cache_candidates: Vec<PathBuf> = Vec::new();
    cache_candidates.push(cur_root.join("engine-home").join("cache"));
    for sib in sibling_packages(cur_root) {
        cache_candidates.push(sib.join("cache"));
        cache_candidates.push(sib.join("engine-home").join("cache"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let base = PathBuf::from(local);
        cache_candidates.push(base.join("larp").join("cache"));
        cache_candidates.push(base.join("darner").join("cache"));
    }
    for src in &cache_candidates {
        if dir_has_real_files(src) {
            let _ = mirror_tree(src, &cur_cache, true);
            break;
        }
    }
}

/// Recursively check whether `dir` contains at least one non-empty file.
fn dir_has_real_files(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() && entry.metadata().is_ok_and(|m| m.len() > 0) {
                return true;
            }
        }
    }
    false
}

fn mirror_tree(src: &Path, dst: &Path, prefer_hardlink: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&from) else {
            continue;
        };
        for entry in rd.flatten() {
            let sp = entry.path();
            let dp = to.join(entry.file_name());
            if sp.is_dir() {
                let _ = std::fs::create_dir_all(&dp);
                stack.push((sp, dp));
            } else if !dp.exists() {
                if prefer_hardlink {
                    let _ = std::fs::hard_link(&sp, &dp).or_else(|_| std::fs::copy(&sp, &dp).map(drop));
                } else {
                    let _ = std::fs::copy(&sp, &dp);
                }
            }
        }
    }
    Ok(())
}

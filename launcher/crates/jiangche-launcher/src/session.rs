//! What the window asks for, turned into a launch plan or a refusal. The window keeps text
//! fields; this module reads them, so the rules are tested without any window.

use std::path::{Path, PathBuf};

use jiangche_core::run::XgMode;

use crate::detached;
use crate::env::{self, EnvError, Xg};
use crate::launch::Plan;
use crate::options::{FrameGen, LaunchOptions};
use crate::processes::{self, GuardError, ProcessSource};
use crate::profile::Profile;
use crate::warm_state;
use jiangche_core::run::Victory;

/// The window's fields, as typed.
/// `Eq` is no longer derived because volume is `f32`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub game_dir: String,
    /// The advanced panel: one `KEY=VALUE` per line.
    pub overrides: String,
    /// Path of the user's own `xg_xs.dll`, empty for none.
    pub xg_dll: String,
    pub xg_mode: XgMode,
    /// Worker threads of the translate step; 0 means every core.
    pub jobs: u32,
    /// The advanced panel's override of the one-game guard (for hosts without `tasklist`).
    pub skip_process_check: bool,
    /// The Play page's launch options.
    pub options: LaunchOptions,
    /// Darner data folder (saves/config/logs, `DARNER_HOME`). Empty = portable default `<launcher_dir>\engine-home`.
    pub home_dir: String,
    /// Shader cache folder. Empty = local default (`%LOCALAPPDATA%\victory\cache`).
    /// Falls back automatically if the drive is missing on another PC.
    pub cache_dir: String,
    /// Custom save/data folder (`LARP_DATA_DIR`). Empty = default `<package>\data`.
    pub save_dir: String,
    /// Keep the launcher open after the game started (off: it closes once the game is up).
    pub keep_open_after_launch: bool,
    /// "Always re-warm before launch": the shader warm runs even when the marker is current.
    pub always_rewarm: bool,
    /// Whether this GPU supports DLSS upscaling (NVIDIA with Streamline). Probed at startup; not persisted.
    pub dlss_upscaling: bool,
    /// Whether this GPU supports DLSS Frame Generation (RTX 40/50 Optical Flow Accelerator). Not persisted.
    pub dlss_framegen: bool,
    /// Whether this GPU natively supports multi-frame generation (4x/6x): RTX 50 (Blackwell) only. Not persisted.
    pub dlss_mfg: bool,
    /// NVIDIA GPU, but `sl.interposer.dll` is missing from the package (incomplete extraction / AV quarantine). Not persisted.
    pub streamline_missing: bool,
    /// Play background music inside the launcher (`music\` folder).
    pub music: bool,
    /// Music volume 0-1.
    pub music_volume: f32,
    /// Minimize the launcher after launching the game so it doesn't cover the game window.
    pub minimize_on_launch: bool,
    /// In-game trainer mode (GHST / Menyoo DX12 / Off, mutually exclusive).
    pub trainer_mode: crate::mods::TrainerMode,
    /// Load the built-in trainer on launch (derived from `trainer_mode != Off`, kept for legacy configs).
    pub mods_enabled: bool,
    /// Enable native radio/song subtitles on launch (Veyra LocalizationPlus, in-engine D3D12 overlay).
    pub subtitles_enabled: bool,
    /// Radio subtitle position: `true` = top center (recommended, avoids story subtitles), `false` = bottom center.
    pub subtitles_top: bool,
    /// Radio subtitle mode: `true` = bilingual (Chinese + English), `false` = Chinese only.
    pub subtitles_bilingual: bool,
    /// Experimental: enable DLSS 5 on launch (under Advanced & Troubleshooting, off by default).
    pub dlss5_enabled: bool,
    /// Last viewed release notes version (e.g. `"2.0.0"`); shown automatically on first open after an update.
    pub seen_release: String,
    /// Ray tracing mode: `true` = full RT (including heavy RT shadows), `false` = Route A (skip heavy RT shadows, keep reflections/GI).
    /// Kept in sync with `rt_tier == 1` for legacy config compatibility.
    pub full_ray_tracing: bool,
    /// 3-tier RT switch: `0` = Route A (skip heavy RT shadows, keep reflections/GI); `1` = full RT; `2` = all RT off (`LARP_NO_RT=1`).
    pub rt_tier: u8,
    /// Liquid glass control opacity (0.45-0.95, default 0.78).
    pub glass_opacity: f32,
    /// Theme accent palette index (0-7).
    pub theme_palette: u8,
    /// Light / dark liquid glass mode: `true` = light UI, `false` = dark UI (synced to in-engine UI).
    pub light_mode: bool,
    /// Automatically apply optimal tuning parameters on startup when CPU/GPU hardware changes (default on).
    pub auto_hw_opt: bool,
    /// Hardware fingerprint of the last auto-tuning run, avoiding repeated overwrites of manual tweaks.
    pub last_hw_fingerprint: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_dir: String::new(),
            overrides: String::new(),
            xg_dll: String::new(),
            xg_mode: XgMode::Real,
            jobs: 0,
            skip_process_check: false,
            options: LaunchOptions::default(),
            home_dir: String::new(),
            cache_dir: String::new(),
            save_dir: String::new(),
            keep_open_after_launch: false,
            always_rewarm: false,
            dlss_upscaling: false,
            dlss_framegen: false,
            dlss_mfg: false,
            streamline_missing: false,
            music: true,
            music_volume: 0.15,
            minimize_on_launch: true,
            trainer_mode: crate::mods::TrainerMode::Ghst,
            mods_enabled: true,
            subtitles_enabled: false,
            subtitles_top: true,
            subtitles_bilingual: true,
            dlss5_enabled: false,
            seen_release: String::new(),
            full_ray_tracing: true,
            rt_tier: 1,
            glass_opacity: 0.78,
            theme_palette: 0,
            light_mode: true,
            auto_hw_opt: true,
            last_hw_fingerprint: String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("Please select the game folder containing game_scarlett_master.exe first")]
    NoGameFolder,
    #[error(transparent)]
    Env(#[from] EnvError),
}

impl Settings {
    /// The game folder as a path, when one was typed.
    pub fn game_path(&self) -> Option<PathBuf> {
        let trimmed = self.game_dir.trim().trim_matches('"');
        (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
    }

    /// Effective Darner data directory (`DARNER_HOME`): use typed path if its drive exists,
    /// otherwise fall back to portable `<app_root>\engine-home`, then `%LOCALAPPDATA%\darner`.
    pub fn home_path(&self, app_root: Option<&Path>) -> Option<PathBuf> {
        let typed = self.home_dir.trim().trim_matches('"');
        if !typed.is_empty() {
            let dir = PathBuf::from(typed);
            let root = dir.ancestors().last().map(Path::to_path_buf);
            if root.as_deref().is_none_or(Path::exists) {
                return Some(dir);
            }
        }
        if let Some(root) = app_root {
            let portable = crate::userdata::engine_home(root);
            // Always use portable `<app_root>\engine-home` (creating it if missing after extraction)
            // rather than falling back to `%LOCALAPPDATA%\darner`, which would desync from victory.exe.
            let _ = std::fs::create_dir_all(&portable);
            return Some(portable);
        }
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|l| PathBuf::from(l).join("darner"))
    }

    /// Effective shader cache folder.
    ///
    /// Priority from highest to lowest:
    /// 1. Manually configured `cache_dir` (ignored if missing drive/parent);
    /// 2. `cache` under `home_dir` (`DARNER_HOME`): portable installs put `DARNER_HOME` in
    ///    `engine-home`, so the engine writes to `engine-home\cache` rather than `%LOCALAPPDATA%\darner\cache`;
    /// 3. Fallback to `%LOCALAPPDATA%\darner\cache`.
    ///
    /// Intentionally ignores `VICTORY_CACHE_DIR` because stale env vars can point to deleted folders.
    /// `app_root`: package root used to locate portable `engine-home`.
    pub fn cache_path(&self, app_root: Option<&Path>) -> Option<PathBuf> {
        let typed = self.cache_dir.trim().trim_matches('"');
        if !typed.is_empty() {
            let dir = PathBuf::from(typed);
            // Accept custom path only if it or its parent exists; if an older package folder was
            // deleted after upgrading, fall back to this package's portable `cache\`.
            if dir.is_dir() || dir.parent().is_some_and(Path::is_dir) {
                return Some(dir);
            }
        }
        // Portable larp package: when `bin\larp.exe` exists, it reads/writes `<root>\cache\`.
        if let Some(root) = app_root {
            if crate::larp_direct::has_direct_engine(root) {
                return Some(root.join(crate::cache::CACHE_NAME));
            }
        }
        // Home dir first: legacy Darner reads `DARNER_HOME\cache`.
        if let Some(home) = self.home_path(app_root) {
            let root = home.ancestors().last().map(Path::to_path_buf);
            if root.as_deref().is_none_or(Path::exists) {
                return Some(home.join(crate::cache::CACHE_NAME));
            }
        }
        let local = std::env::var_os("LOCALAPPDATA");
        crate::cache::cache_dir(None, local.as_deref(), None, None)
    }

    /// The jobs limit, `None` for every core.
    pub fn jobs_limit(&self) -> Option<usize> {
        (self.jobs > 0).then_some(self.jobs as usize)
    }
}

/// Older versions stored custom bindings at the package root (passed via `VICTORY_MNK_BINDINGS`).
/// The engine now manages `$DARNER_HOME\bindings.ini` directly: migrate the root file once when
/// the target does not exist so upgraded players keep their custom bindings.
fn migrate_root_bindings(app_root: &Path, settings: &Settings) {
    let root = app_root.join("bindings.ini");
    let Some(home) = settings.home_path(Some(app_root)) else {
        return;
    };
    let target = home.join("bindings.ini");
    if target.exists() || !root.is_file() {
        return;
    }
    let _ = std::fs::create_dir_all(&home);
    match std::fs::read(&root) {
        Ok(bytes) => {
            let _ = std::fs::write(&target, bytes);
        }
        Err(e) => {
            eprintln!("Bindings migration failed ({} -> {}): {e}", root.display(), target.display());
        }
    }
}

/// The launch plan for `profile`, with the user's overrides and XG library applied.
/// Dedicated VRAM of the primary GPU in bytes; 0 on detection failure (callers treat as unknown and allow).
///
/// Overridable in tests via [`push_vram_override`] so policy tests like RTX 40 4x MFG unlocking
/// don't depend on the host machine's actual VRAM.
fn detected_vram() -> u64 {
    #[cfg(test)]
    if let Some(v) = vram_override() {
        return v;
    }
    crate::host::enumerate_adapters()
        .ok()
        .and_then(|adapters| {
            crate::host::main_adapter(&adapters).map(|a| a.dedicated_video_memory)
        })
        .unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// Hardcoded VRAM for this test thread (see [`push_vram_override`]).
    static VRAM_OVERRIDE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn vram_override() -> Option<u64> {
    VRAM_OVERRIDE.with(|v| v.get())
}

/// Override VRAM detection on this test thread to return `bytes` until the returned guard drops.
#[cfg(test)]
fn push_vram_override(bytes: u64) -> VramOverride {
    let previous = VRAM_OVERRIDE.with(|v| v.replace(Some(bytes)));
    VramOverride(previous)
}

#[cfg(test)]
struct VramOverride(Option<u64>);

#[cfg(test)]
impl Drop for VramOverride {
    fn drop(&mut self) {
        VRAM_OVERRIDE.with(|v| v.set(self.0));
    }
}

pub fn make_plan(
    settings: &Settings,
    repo: &Path,
    victory_exe: Option<&Path>,
    profile: &Profile,
) -> Result<Plan, SessionError> {
    let game_dir = settings.game_path().ok_or(SessionError::NoGameFolder)?;
    // Probe VRAM once: determines Auto preset, sampled-marks residency, and warns on 4x/6x for 8 GB cards
    // without overriding the player's choice.
    let vram = detected_vram();
    // Resolve final framegen scheme (handles AMD/Intel PC FidelityFX, NVIDIA Smooth Motion exclusivity, and DLAA conflict).
    let framegen = crate::options::resolve_framegen(
        &settings.options,
        settings.dlss_upscaling,
        settings.dlss_framegen,
        settings.streamline_missing,
    );
    // Warn only (do not downgrade): some 8 GB GPUs hit 0x887A0007 on 4x/6x, while others run fine.
    if !crate::options::multiplier_fits_card(vram, framegen) {
        eprintln!(
            "Warning: framegen {framegen:?} has been reported to hang/remove device on {} MB VRAM GPUs; launching with user selection anyway.",
            vram / (1024 * 1024)
        );
    }
    // Auto preset resolves based on detected VRAM.
    let mut options = settings.options.clone();
    if options.preset == crate::options::Preset::Auto {
        options.preset = crate::options::Preset::for_vram(vram);
        // Use DLSS Quality when VRAM allows; drop to Performance on <=6 GB GPUs.
        if vram > 0 && vram < 7 * 1024 * 1024 * 1024
            && options.dlss_mode == crate::options::DlssMode::Quality
        {
            options.dlss_mode = crate::options::DlssMode::Performance;
        }
    }
    let mut overrides = options.env_pairs_with(framegen, settings.dlss_upscaling);
    // On <=8 GB GPUs with framegen enabled, lower texture park reserve from 2300 MB to 900 MB
    // and enable `SETTLE=1` so unused reserve returns to textures instead of spilling into shared RAM.
    if let Some(park_less) = crate::options::tex_park_less_mb_for(vram, framegen) {
        overrides.push((
            crate::options::TEX_PARK_LESS_MB.to_string(),
            park_less.to_string(),
        ));
        overrides.push((crate::options::TEX_PARK_LESS_SETTLE.to_string(), "1".to_string()));
    }
    // Running via `run` (FG off or FSR 3): tell warm to skip `play` defaults so translation fingerprints match.
    if framegen.multiplier().is_none() {
        overrides.push(("VICTORY_NO_PLAY_DEFAULTS".to_string(), "1".to_string()));
    }
    // Enable `VICTORY_CARD_ALL=1` only on machines with >=24 GB RAM; 16 GB PCs overflow shared VRAM (0x8007000E).
    // Explicitly pass `0` below 24 GB to override `DARNER_CARD_ALL=1` in `darner play`.
    overrides.push((
        crate::options::CARD_ALL.to_string(),
        if crate::options::card_all_for(crate::memory::physical_gb()) {
            "1"
        } else {
            "0"
        }
        .to_string(),
    ));
    // Ultrawide (21:9 / 32:9) handling:
    // - `AutoNative` (default): compute an 8-pixel-aligned native size >= 1440p tall and pass `DARNER_NATIVE_WIDE=1`.
    // - `Letterbox16x9` / `Stretch`: fix `VICTORY_NATIVE_SIZE` to `2560x1440`.
    // Custom resolutions pass straight through without ultrawide overrides.
    if options.resolution != crate::options::Resolution::Custom && options.is_ultrawide() {
        match options.ultrawide_mode {
            crate::options::UltrawideMode::AutoNative => {
                if let Some((nw, nh)) = options.ultrawide_native_size() {
                    overrides.push((
                        crate::options::NATIVE_SIZE.to_string(),
                        format!("{nw}x{nh}"),
                    ));
                    overrides.push(("DARNER_NATIVE_WIDE".to_string(), "1".to_string()));
                }
            }
            crate::options::UltrawideMode::Letterbox16x9
            | crate::options::UltrawideMode::Stretch => {
                overrides.push((
                    crate::options::NATIVE_SIZE.to_string(),
                    "2560x1440".to_string(),
                ));
            }
        }
    }
    // `VICTORY_SAMPLED_MARKS` is a translation switch (changes shader fingerprint); off by default in Darner.
    if options.engine_features.for_vram(vram) {
        overrides.push((crate::options::SAMPLED_MARKS.to_string(), "1".to_string()));
    } else {
        overrides.push((crate::options::SAMPLED_MARKS.to_string(), "0".to_string()));
    }
    // `texture_first` controls runtime upload budget & catchup copy (decoupled from sampled marks; no re-translation):
    // on (default) = 24 ms + catchup on; off = 16 ms + catchup off (saves frame time on low VRAM).
    if options.texture_first {
        overrides.push((crate::options::TEXTURE_STAGE_MS.to_string(), "24".to_string()));
        overrides.push((crate::options::TEXTURE_CATCHUP.to_string(), "1".to_string()));
    } else {
        overrides.push((crate::options::TEXTURE_STAGE_MS.to_string(), "16".to_string()));
        overrides.push((crate::options::TEXTURE_CATCHUP.to_string(), "0".to_string()));
    }
    // Darner texture resolution tier (`DARNER_TEXTURE_QUALITY`); does not trigger shader re-translation.
    if let Some(quality) = options.texture_detail.env_value(vram) {
        overrides.push((crate::options::TEXTURE_DETAIL.to_string(), quality.to_string()));
    }
    // Shadow quality injected into title settings (+0x188); skip when already matching console native default.
    let shadow_level = options.shadow_quality.level(vram);
    let native_shadow = match options.console {
        crate::options::Console::SeriesX => 3,
        crate::options::Console::SeriesS => 1,
    };
    if shadow_level != native_shadow {
        overrides.push(options.shadow_quality.pair(vram));
    }
    // MFG Unlocker policy (resolved via `options.mfg_mode`):
    // - Auto: enabled for RTX 20/30 DLSS FG and RTX 40 4x/6x; disabled on RTX 50 (native) and non-NVIDIA/non-DLSS FG.
    // - On / Off: follow manual toggle (still disabled on non-NVIDIA or non-DLSS FG).
    let needs_unlocker = options.mfg_mode.resolve(
        framegen,
        settings.dlss_upscaling,
        settings.dlss_framegen,
        settings.dlss_mfg,
    );
    if !overrides
        .iter()
        .any(|(key, _)| key == crate::options::MFG_UNLOCKER)
    {
        // Pass explicit `0` when unneeded so stale `darner-settings.txt` cannot load `MFGUnlocker.dll`.
        overrides.push((
            crate::options::MFG_UNLOCKER.to_string(),
            if needs_unlocker { "1" } else { "0" }.to_string(),
        ));
    }
    // Reserved note: `VICTORY_DYNAMIC_SLOTS=393216` is kept off by default after causing missing geometry.
    let victory = match victory_exe {
        Some(exe) => Victory::prebuilt(exe),
        None => Victory::locate(repo, false),
    };
    // Resolve Streamline `sl.interposer.dll` directory beside `victory.exe`.
    let wants_streamline = framegen.multiplier().is_some()
        || (settings.dlss_upscaling
            && (settings.options.dlss_mode.is_on() || framegen != FrameGen::Off));
    if wants_streamline {
        if let Ok(victory) = &victory {
            let dir = victory
                .exe
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("nvidia-sdk")
                .join("Streamline")
                .join("bin")
                .join("x64");
            overrides.push((crate::options::STREAMLINE_DIR.to_string(), dir.display().to_string()));
        }
    }
    // Explicitly point AMD FSR 3 / PC FSR 4 at `bin\fidelityfx` and set `DARNER_DLSS_MODE=quality`
    // on non-NVIDIA GPUs so the engine doesn't fall back to 100% native DLAA.
    if framegen == FrameGen::Fsr3 || options.pc_fsr4 {
        if !settings.dlss_upscaling
            && !overrides
                .iter()
                .any(|(k, _)| k == crate::options::DLSS_MODE || k == "DARNER_DLSS_MODE")
        {
            overrides.push(("DARNER_DLSS_MODE".to_string(), "quality".to_string()));
        }
        if let Ok(victory) = &victory {
            let dir = victory
                .exe
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("fidelityfx");
            if dir.is_dir() {
                overrides.push((
                    crate::options::FIDELITYFX_DIR.to_string(),
                    dir.display().to_string(),
                ));
            }
        }
    }
    // Keep bindings and cache portable with the package folder.
    if let Ok(victory) = &victory {
        let app_root = victory
            .exe
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        // Let the engine manage `$DARNER_HOME\bindings.ini` directly (fixes split root vs home bindings).
        if settings.options.mouse_keyboard && app_root.join("bindings.ini").is_file() {
            // Migrate legacy root bindings.ini into engine-home if the destination does not exist yet.
            migrate_root_bindings(&app_root, settings);
        }
        // Home directory (saves / bindings / F1 settings / MFG unlocker): user path or portable `engine-home`.
        // Set `VICTORY_HOME`, `DARNER_HOME`, and `DARNER_HOME_PICKED=1` so folder migration and F1 restart work.
        if let Some(home) = settings.home_path(Some(&app_root)) {
            let _ = std::fs::create_dir_all(&home);
            let home_s = home.display().to_string();
            overrides.push((crate::options::HOME.to_string(), home_s.clone()));
            overrides.push((crate::folders_sync::KEY_HOME.to_string(), home_s));
            overrides.push((crate::folders_sync::PICKED_HOME.to_string(), "1".to_string()));
            // Pass `DARNER_MENU_FILE` and `DARNER_MENU_*` so both `run` and `play` show launcher config in F1.
            let menu_file = home.join("darner-settings.txt");
            overrides.push((
                "DARNER_MENU_FILE".to_string(),
                menu_file.display().to_string(),
            ));
            for (k, v) in crate::darner_sync::managed_pairs(&options, settings, vram, framegen) {
                if k.starts_with("DARNER_MENU_") {
                    overrides.push((k, v));
                }
            }
        }
        // Auxiliary XMenu VI path for ResolvePageDirectory.
        overrides.push((
            "VICTORY_GAME_DIR".to_string(),
            app_root.join("bin").display().to_string(),
        ));
        // Game window / taskbar icon: `jiangche.png` in package root.
        let icon = app_root.join("jiangche.png");
        if icon.is_file() {
            overrides.push((
                crate::options::ICON.to_string(),
                icon.display().to_string(),
            ));
        }
    }
    let resolved_app_root: Option<PathBuf> = victory
        .as_ref()
        .ok()
        .and_then(|v| v.exe.parent().and_then(Path::parent).map(Path::to_path_buf))
        .or_else(crate::picker::launcher_dir);
    // Data / save root: custom `save_dir`, otherwise `Documents\JiangChe GTA VI\data` (decoupled from package folder).
    let custom_data = settings.save_dir.trim().trim_matches('"');
    let effective_data = if !custom_data.is_empty() {
        Some(PathBuf::from(custom_data))
    } else {
        crate::larp_direct::default_user_data_dir().or_else(|| {
            resolved_app_root
                .as_deref()
                .filter(|root| crate::larp_direct::has_direct_engine(root))
                .map(|root| root.join("data"))
        })
    };
    if let Some(dir) = &effective_data {
        let dir_s = dir.display().to_string();
        overrides.push(("LARP_DATA_DIR".to_string(), dir_s.clone()));
        overrides.push(("DARNER_DATA_DIR".to_string(), dir_s));
    }
    // Shader cache: custom `cache_dir`, else `<resolved_app_root>\cache\`.
    let cache = settings.cache_path(resolved_app_root.as_deref().or(Some(repo)));
    if let Some(dir) = &cache {
        let dir_s = dir.display().to_string();
        overrides.push((crate::options::CACHE_DIR.to_string(), dir_s.clone()));
        overrides.push((crate::folders_sync::KEY_CACHE.to_string(), dir_s.clone()));
        overrides.push(("LARP_CACHE_DIR".to_string(), dir_s));
        overrides.push((
            crate::folders_sync::PICKED_CACHE.to_string(),
            "1".to_string(),
        ));
    }
    // Disable upstream English GitHub update banner so users don't overwrite the custom engine.
    overrides.push(("DARNER_UPDATE_CHECK".to_string(), "0".to_string()));
    let typed = env::parse_overrides(&settings.overrides)?;
    // User-typed keys in the advanced panel take highest priority and must survive pool cleanup.
    let typed_keys: Vec<String> = typed.iter().map(|(key, _)| key.clone()).collect();
    overrides.extend(typed);
    // Record which pipelines were actually used so `warm --used` has data instead of building all 60,671.
    if !overrides.iter().any(|(key, _)| key == crate::options::PIPELINE_BOOK) {
        overrides.push((
            crate::options::PIPELINE_BOOK.to_string(),
            "1".to_string(),
        ));
    }
    let xg_text = settings.xg_dll.trim().trim_matches('"');
    let xg = (!xg_text.is_empty()).then(|| Xg {
        dll: PathBuf::from(xg_text),
        mode: settings.xg_mode,
    });
    // Drop legacy AnyXboxX Vice-Tay profile env vars (D3D12_DRED=light, PIPELINE_WORKERS=3, etc.)
    // which throttle modern GPUs and multi-core CPUs under Darner.
    let neutral_profile = Profile {
        env: Default::default(),
        ..profile.clone()
    };
    let mut env = env::build_env(&game_dir, &neutral_profile, &overrides, xg.as_ref())?;
    drop_play_pools(&mut env, &typed_keys);
    // Sync mutually exclusive trainer DLLs (GHST / Menyoo / Off) before launch.
    let launcher_root = crate::picker::launcher_dir();
    if let Some(root) = launcher_root.as_deref() {
        let _ = crate::mods::sync_trainer_files(root, settings.trainer_mode);
    }
    let trainer_ready = settings.trainer_mode != crate::mods::TrainerMode::Off
        && launcher_root
            .as_deref()
            .is_some_and(|root| crate::mods::active_trainer_ready(root, settings.trainer_mode));
    let custom_mods_ready = !settings.options.disable_all_custom_mods
        && launcher_root
            .as_deref()
            .is_some_and(crate::mods::has_enabled_custom_mods);
    let mods_ready = trainer_ready || custom_mods_ready;
    env.push((
        "DARNER_MODS_ENABLED".to_string(),
        std::ffi::OsString::from(if mods_ready { "1" } else { "0" }),
    ));
    if !mods_ready {
        env.push(("LARP_NO_MODS".to_string(), std::ffi::OsString::from("1")));
    }
    let backlog = cache
        .as_deref()
        .and_then(crate::pipelines::backlog)
        .unwrap_or_default();
    let victory_path = victory.as_ref().ok().map(|victory| victory.exe.clone());
    let warm = victory.ok().and_then(|victory| {
        // Store marker under %LOCALAPPDATA%, falling back beside the cache dir if unavailable.
        let marker = warm_state::marker_path(std::env::var_os("LOCALAPPDATA").as_deref())
            .or_else(|| cache.as_deref().map(warm_state::fallback_marker));
        crate::launch::warm_check(
            &victory.exe,
            &env,
            &game_dir,
            settings.always_rewarm,
            settings.options.warm_first,
            marker,
            backlog,
        )
    });
    let game_log = detached::log_dir(std::env::var_os("LOCALAPPDATA").as_deref())
        .map(|dir| detached::game_log_path(&dir, unix_now()));
    // Pass DLSS mode explicitly via `play --dlss` so `play` does not override it back to `quality`.
    let dlss_mode = options.dlss_mode.value();
    let frame_gen = framegen.multiplier().map(|multiplier| (multiplier, dlss_mode));
    Ok(Plan {
        repo: repo.to_path_buf(),
        victory_path,
        victory_exe: victory_exe.map(Path::to_path_buf),
        game_dir,
        env,
        jobs: settings.jobs_limit(),
        game_log,
        warm,
        console: settings.options.console,
        frame_gen,
        fps: settings.options.fps_cap.value(),
        cache_dir: cache,
        skip_warm: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        clean_memory: settings.options.clean_memory,
        backlog,
        engine_left: None,
    })
}

/// Pool tuning (THIN / UNDER / LAND) only applies to our legacy `run` path; upstream `play`
/// sizes threads by core count automatically.
///
/// `typed` lists user-entered keys from the advanced panel, which are always preserved.
fn drop_play_pools(env: &mut jiangche_core::run::Env, typed: &[String]) {
    const POOLS: [&str; 3] = [
        "VICTORY_THIN_THREADS",
        "VICTORY_UNDER_THREADS",
        "VICTORY_LAND_THREADS",
    ];
    env.retain(|(key, _)| {
        !POOLS.contains(&key.as_str()) || typed.iter().any(|typed| typed == key)
    });
}

/// Seconds since the Unix epoch, for the log file name of one launch.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The one-game guard, unless the user skips it in the advanced panel.
pub fn guard(settings: &Settings, source: &impl ProcessSource) -> Result<(), GuardError> {
    if settings.skip_process_check {
        return Ok(());
    }
    processes::ensure_no_game_running(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::GpuVendor;

    /// Bindings file must be managed by the engine directly (`$DARNER_HOME\bindings.ini`);
    /// passing a root `bindings.ini` splits F1 edits from launcher launches.
    #[test]
    fn the_launcher_no_longer_names_a_bindings_file() {
        // Constant keeps its legacy name (`renamed::carry_over` maps `VICTORY_*` to `DARNER_*`).
        assert_eq!(crate::options::MNK_BINDINGS, "VICTORY_MNK_BINDINGS");
        // Verify this override is no longer constructed.
        let needle = format!("{}::{}", "crate::options", "MNK_BINDINGS.to_string()");
        assert!(
            !include_str!("session.rs").contains(&needle),
            "launcher must not pass a bindings.ini path"
        );
    }

    /// Upgraded players: migrate root `bindings.ini` into `engine-home` once when missing.
    #[test]
    fn the_old_root_bindings_move_into_the_home_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(root.join("bindings.ini"), b"A = Space, Enter\n").expect("write");
        let mut settings = Settings::default();
        // Pin target home explicitly instead of using portable `engine-home`.
        let home = root.join("engine-home");
        settings.home_dir = home.display().to_string();
        migrate_root_bindings(root, &settings);
        let moved = home.join("bindings.ini");
        assert_eq!(std::fs::read(&moved).expect("moved"), b"A = Space, Enter\n");
        // Second call: target exists, do not overwrite.
        std::fs::write(root.join("bindings.ini"), b"A = X\n").expect("write");
        migrate_root_bindings(root, &settings);
        assert_eq!(std::fs::read(&moved).expect("kept"), b"A = Space, Enter\n");
    }

    use crate::profile::Profiles;
    use std::io;

    struct Fake(io::Result<Vec<String>>);

    impl ProcessSource for Fake {
        fn image_names(&self) -> io::Result<Vec<String>> {
            match &self.0 {
                Ok(names) => Ok(names.clone()),
                Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
            }
        }
    }

    fn game_folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("game_scarlett_master.exe"), b"x").expect("write");
        dir
    }

    fn profile() -> Profile {
        Profiles::embedded()
            .expect("profiles")
            .select(crate::host::Host::Windows, GpuVendor::Nvidia)
            .clone()
    }

    #[test]
    fn plan_needs_a_game_folder() {
        let settings = Settings::default();
        assert!(matches!(
            make_plan(&settings, Path::new("."), None, &profile()),
            Err(SessionError::NoGameFolder)
        ));
    }

    #[test]
    fn plan_takes_the_jobs_limit_and_uses_darner_defaults() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: format!("\"{}\"", dir.path().display()),
            jobs: 6,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.jobs, Some(6));
        assert_eq!(plan.game_dir, dir.path());
        // Neither run nor play injects legacy Vice-Tay 4070 throttles under Darner.
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_THIN" && v.to_string_lossy() == "1"));
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_RELAY" && v.to_string_lossy() == "2"));
        for legacy in [
            "VICTORY_PIPELINE_WORKERS",
            "VICTORY_D3D12_DRED",
            "VICTORY_CARD_WINDOWS_MB",
            "VICTORY_WAVE_WIDE_ONLY",
        ] {
            assert!(
                !plan.env.iter().any(|(k, _)| k == legacy),
                "legacy Vice-Tay throttle {legacy} must not enter Darner launch env"
            );
        }
    }

    /// AMD / Intel (`dlss_upscaling=false`):
    /// - Off keeps native rendering without FSR/DLSS/MFG;
    /// - FSR 3 / Auto enables PC FidelityFX (`DARNER_PC_FSR=1` + `VICTORY_FSR_FRAMEGEN=1/4`).
    #[test]
    fn amd_card_enables_pc_fsr_framegen_and_keeps_off_clean() {
        let dir = game_folder();
        let amd = Profiles::embedded()
            .expect("profiles")
            .select(crate::host::Host::Windows, GpuVendor::Amd)
            .clone();

        // 1. AMD + Off: pure native rendering, no framegen VRAM overhead.
        let off_settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Off,
                resolution: crate::options::Resolution::P1440,
                ..LaunchOptions::default()
            },
            dlss_upscaling: false,
            dlss_framegen: false,
            ..Settings::default()
        };
        let off_plan = make_plan(&off_settings, Path::new("repo"), None, &amd).expect("plan");
        assert!(off_plan.frame_gen.is_none());
        for forbidden in [
            "VICTORY_FSR_FRAMEGEN",
            "DARNER_PC_FSR",
            "VICTORY_FRAMEGEN",
            "VICTORY_TEX_PARK_LESS_MB",
            "VICTORY_DLSS",
        ] {
            assert!(
                !off_plan.env.iter().any(|(k, _)| k == forbidden),
                "AMD with framegen off must not set {forbidden}"
            );
        }
        assert!(off_plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_1440P" && v.to_string_lossy() == "1"));

        // 2. AMD + FSR 3 / Auto: use PC FidelityFX frame generation.
        for (fg, pc_fsr4, want_fsr) in [
            (crate::options::FrameGen::Fsr3, false, "1"),
            (crate::options::FrameGen::Auto, false, "1"),
            (crate::options::FrameGen::Fsr3, true, "4"),
        ] {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen: fg,
                    pc_fsr4,
                    resolution: crate::options::Resolution::P1440,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: false,
                dlss_framegen: false,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &amd).expect("plan");
            assert!(plan.frame_gen.is_none(), "{fg:?} on AMD uses run + PC FidelityFX");
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_FSR_FRAMEGEN" && v.to_string_lossy() == want_fsr),
                "AMD {fg:?} must set VICTORY_FSR_FRAMEGEN={want_fsr}"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v.to_string_lossy() == "1"),
                "AMD {fg:?} must set DARNER_PC_FSR=1"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "DARNER_DLSS_MODE" && v.to_string_lossy() == "quality"),
                "AMD {fg:?} must set DARNER_DLSS_MODE=quality (avoids native DLAA fallback)"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_NO_PLAY_DEFAULTS" && v.to_string_lossy() == "1"),
                "AMD run path must skip play defaults for matching cache fingerprint"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "0"),
                "AMD must never load NVIDIA MFG unlocker"
            );
            assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_DLSS"));
            assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_FRAMEGEN"));
            assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_1440P" && v.to_string_lossy() == "1"));
            assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_THIN" && v.to_string_lossy() == "1"));
        }
    }

    /// NVIDIA Smooth Motion and DLSS framegen are mutually exclusive.
    #[test]
    fn smooth_motion_disables_dlss_framegen_in_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                smooth_motion: true,
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_none(), "Smooth Motion must not enter DLSS FG play path");
        assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_FRAMEGEN"));
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "0"));
    }

    /// Manual MFG toggle (On / Off) overrides the Auto policy.
    #[test]
    fn mfg_manual_switch_overrides_auto_policy() {
        // Test unlocker policy itself, not VRAM downgrade: pretend 16 GB GPU.
        let _vram = push_vram_override(16 << 30);
        let dir = game_folder();
        let run_case = |mfg_mode, framegen, dlss_framegen, dlss_mfg| {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen,
                    mfg_mode,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: true,
                dlss_framegen,
                dlss_mfg,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
            plan.env
                .iter()
                .any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "1")
        };
        use crate::options::{FrameGen, MfgMode};
        // RTX 40 2x: Auto off, On forces on.
        assert!(!run_case(MfgMode::Auto, FrameGen::Dlss, true, false));
        assert!(run_case(MfgMode::On, FrameGen::Dlss, true, false));
        // RTX 40 4x / RTX 30 2x: Auto on, Off forces off.
        assert!(run_case(MfgMode::Auto, FrameGen::Dlss4x, true, false));
        assert!(!run_case(MfgMode::Off, FrameGen::Dlss4x, true, false));
        assert!(run_case(MfgMode::Auto, FrameGen::Dlss, false, false));
        assert!(!run_case(MfgMode::Off, FrameGen::Dlss, false, false));
    }

    /// The upstream `play` path drops legacy AnyXboxX Vice-Tay profile overrides.
    #[test]
    fn the_play_path_drops_the_anyxboxx_profile() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let has = |name: &str| plan.env.iter().any(|(k, _)| k == name);
        for key in [
            "VICTORY_PIPELINE_WORKERS",
            "VICTORY_CARD_WINDOWS_MB",
            "VICTORY_WAVE_WIDE_ONLY",
            "VICTORY_THIN_THREADS",
            "VICTORY_LAND_THREADS",
        ] {
            assert!(!has(key), "{key} must not appear in upstream engine args: {plan:?}");
        }
        // Thread pools are not injected into play; engine sizes them by core count.
        for key in [
            "VICTORY_THIN_THREADS",
            "VICTORY_UNDER_THREADS",
            "VICTORY_LAND_THREADS",
        ] {
            assert!(!has(key), "{key} must not appear in upstream engine args: {plan:?}");
        }
        // Feature switches remain present.
        assert!(has("VICTORY_FRAMEGEN_X"));
        assert!(has("VICTORY_MFG_UNLOCKER"));
        // Mouse/keyboard is off by default (gamepad-first).
        assert!(!has("VICTORY_MNK"), "must not steal gamepad input by default");
    }

    /// MFG Unlocker loads only on GPUs that need it (RTX 20/30 all FG, RTX 40 3x/4x; never RTX 50).
    #[test]
    fn only_the_cards_that_need_it_load_the_unlocker() {
        // Pretend 16 GB VRAM so GPU-generation rules are tested directly.
        let _vram = push_vram_override(16 << 30);
        let dir = game_folder();
        let case = |framegen, dlss_framegen: bool, dlss_mfg: bool| {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: true,
                dlss_framegen,
                dlss_mfg,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
            plan.env
                .iter()
                .any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "1")
        };
        use crate::options::FrameGen;
        // RTX 20/30: even 2x requires the unlocker.
        assert!(case(FrameGen::Dlss, false, false), "RTX 30 2x requires unlocker");
        assert!(case(FrameGen::Dlss3x, false, false), "RTX 30 3x requires unlocker");
        assert!(case(FrameGen::Dlss4x, false, false), "RTX 30 4x requires unlocker");
        // RTX 40: 2x is native; 3x/4x require the unlocker.
        assert!(!case(FrameGen::Dlss, true, false), "RTX 40 2x must not load unlocker");
        assert!(case(FrameGen::Dlss3x, true, false), "RTX 40 3x requires unlocker");
        assert!(case(FrameGen::Dlss4x, true, false), "RTX 40 4x requires unlocker");
        // RTX 50: native MFG, never load unlocker.
        for framegen in [FrameGen::Dlss, FrameGen::Dlss3x, FrameGen::Dlss4x] {
            assert!(
                !case(framegen, true, true),
                "{framegen:?} on RTX 50 must not load unlocker"
            );
        }
    }

    /// `run` launches skip `play` defaults during warm so translation fingerprints match.
    #[test]
    fn a_run_start_keeps_play_defaults_out_of_the_warm() {
        let dir = game_folder();
        let run = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Off,
                ..LaunchOptions::default()
            },
            ..Settings::default()
        };
        let plan = make_plan(&run, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            plan.env.iter().any(|(k, v)| k == "VICTORY_NO_PLAY_DEFAULTS" && v.to_string_lossy() == "1"),
            "{plan:?}"
        );
        // `play` launch with framegen on omits the flag so warm matches `play`.
        let play = Settings {
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            ..run.clone()
        };
        let plan = make_plan(&play, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            !plan.env.iter().any(|(k, _)| k == "VICTORY_NO_PLAY_DEFAULTS"),
            "{plan:?}"
        );
    }

    /// Ultrawide (21:9 / 32:9):
    /// - Default `AutoNative` outputs native wide size with `DARNER_NATIVE_WIDE=1`;
    /// - `Letterbox16x9` falls back to 2560x1440 centered letterbox mode.
    #[test]
    fn an_ultrawide_output_keeps_frame_generation_at_1440p() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                resolution: crate::options::Resolution::W5120x1440,
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            dlss_mfg: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_some(), "ultrawide must keep frame generation");
        assert!(
            plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_SIZE"
                && v.to_string_lossy() == "5120x1440"),
            "{plan:?}"
        );
        assert!(
            plan.env
                .iter()
                .any(|(k, v)| k == "DARNER_NATIVE_WIDE" && v.to_string_lossy() == "1"),
            "{plan:?}"
        );

        let mut letterbox = settings.clone();
        letterbox.options.ultrawide_mode = crate::options::UltrawideMode::Letterbox16x9;
        let lb_plan = make_plan(&letterbox, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            lb_plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_SIZE"
                && v.to_string_lossy() == "2560x1440"),
            "{lb_plan:?}"
        );

        // Custom resolutions must not have VICTORY_NATIVE_SIZE overridden by ultrawide fallback.
        let mut custom = settings;
        custom.options.resolution = crate::options::Resolution::Custom;
        custom.options.custom_width = 2560;
        custom.options.custom_height = 1080;
        let custom_plan = make_plan(&custom, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            !custom_plan
                .env
                .iter()
                .any(|(k, _)| k == "VICTORY_NATIVE_SIZE"),
            "{custom_plan:?}"
        );
    }

    /// Missing Streamline (`sl.interposer.dll` absent on NVIDIA): disable frame generation completely.
    #[test]
    fn a_missing_streamline_turns_frame_generation_off() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            streamline_missing: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_none(), "must not use play FG path without Streamline");
        for key in ["VICTORY_FRAMEGEN", "VICTORY_FSR_FRAMEGEN", "VICTORY_FRAMEGEN_X"] {
            assert!(!plan.env.iter().any(|(k, _)| k == key), "{key} must not appear: {plan:?}");
        }
    }

    /// Selected `play` settings must reach the command: FPS cap, DLSS mode, console tier, DLSS preset.
    #[test]
    fn the_settings_reach_the_play_command() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                fps_cap: crate::options::FpsCap::Sixty,
                console: crate::options::Console::SeriesS,
                dlss_mode: crate::options::DlssMode::Performance,
                dlss_preset: crate::options::DlssPreset::K,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.fps, 60);
        assert_eq!(plan.frame_gen.map(|(n, mode)| (n, mode)), Some((2, "performance")));
        assert_eq!(plan.console, crate::options::Console::SeriesS);
        let preset = plan
            .env
            .iter()
            .find(|(k, _)| k == "VICTORY_DLSS_PRESET")
            .map(|(_, v)| v.to_string_lossy().into_owned());
        assert_eq!(preset.as_deref(), Some("k"));
    }

    /// DLAA must flow via `--dlss` so `play` does not override `VICTORY_DLSS_MODE` back to `quality`.
    #[test]
    fn dlaa_reaches_the_play_command_as_dlaa() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                dlss_mode: crate::options::DlssMode::Dlaa,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.frame_gen.map(|(n, mode)| (n, mode)), Some((2, "dlaa")));
    }

    /// Cache directory must follow the setting and be passed explicitly to the engine.
    #[test]
    fn the_cache_dir_follows_the_setting() {
        let dir = game_folder();
        let cache = tempfile::tempdir().expect("cache");
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            cache_dir: cache.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let value = plan
            .env
            .iter()
            .find(|(k, _)| k == crate::options::CACHE_DIR)
            .map(|(_, v)| v.clone());
        assert_eq!(
            value.as_deref(),
            Some(std::ffi::OsStr::new(&cache.path().display().to_string()))
        );
        assert_eq!(settings.cache_path(None).as_deref(), Some(cache.path()));
    }

    /// Portable deployment: when home points to `engine-home`, cache resides under it.
    #[test]
    fn a_portable_home_moves_the_cache_under_it() {
        let root = tempfile::tempdir().expect("root");
        let home = root.path().join("engine-home");
        std::fs::create_dir_all(&home).expect("mkdir");
        let settings = Settings {
            home_dir: home.display().to_string(),
            ..Settings::default()
        };
        let cache = settings.cache_path(Some(root.path())).expect("cache path");
        assert_eq!(cache, home.join(crate::cache::CACHE_NAME), "cache should sit inside home");
    }

    /// Explicit `cache_dir` still takes precedence over `home_dir`.
    #[test]
    fn a_typed_cache_dir_still_wins_over_the_home() {
        let root = tempfile::tempdir().expect("root");
        let home = root.path().join("engine-home");
        let typed = root.path().join("my-cache");
        std::fs::create_dir_all(&home).expect("mkdir");
        std::fs::create_dir_all(&typed).expect("mkdir");
        let settings = Settings {
            home_dir: home.display().to_string(),
            cache_dir: typed.display().to_string(),
            ..Settings::default()
        };
        assert_eq!(settings.cache_path(Some(root.path())), Some(typed));
    }

    /// Enable the pipeline book by default so `warm --used` has data, respecting explicit user overrides.
    #[test]
    fn the_plan_turns_on_the_pipeline_book_unless_the_user_says_otherwise() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let book = |plan: &Plan| {
            plan.env
                .iter()
                .find(|(k, _)| k == crate::options::PIPELINE_BOOK)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(book(&plan).as_deref(), Some("1"));

        let typed = Settings {
            overrides: format!("{}=0", crate::options::PIPELINE_BOOK),
            ..settings
        };
        let plan = make_plan(&typed, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(book(&plan).as_deref(), Some("0"), "user override must win");
    }

    /// A saved cache path on a missing drive (e.g. Z:) must fall back to the local default.
    #[test]
    fn a_cache_dir_on_a_missing_drive_falls_back_to_the_local_default() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            cache_dir: "Z:////nowhere////cache".to_string(),
            ..Settings::default()
        };
        let path = settings
            .cache_path(None)
            .expect("LOCALAPPDATA should provide a fallback path");
        assert!(!path.starts_with("Z:"), "must not use missing drive: {}", path.display());
        assert!(
            path.to_string_lossy().to_lowercase().contains("cache"),
            "should fall back to local default cache folder: {}",
            path.display()
        );
    }

    /// On 16+ logical cores, `build_env_with_cpus` sets 12/8/6 or 12/8/8, and `drop_play_pools`
    /// strips all of them unless explicitly typed by the user.
    #[test]
    fn the_play_path_drops_the_pools_even_on_a_24_core_machine() {
        let dir = game_folder();
        let nvidia = profile();
        let pools = |env: &jiangche_core::run::Env| {
            ["VICTORY_THIN_THREADS", "VICTORY_UNDER_THREADS", "VICTORY_LAND_THREADS"]
                .iter()
                .map(|key| {
                    env.iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.to_string_lossy().into_owned())
                })
                .collect::<Vec<_>>()
        };

        // Precondition: 16 cores -> 12/8/6, 24 cores -> 12/8/8.
        for (cores, expected) in [(16, ["12", "8", "6"]), (24, ["12", "8", "8"])] {
            let mut env =
                env::build_env_with_cpus(dir.path(), &nvidia, &[], None, cores).expect("env");
            assert_eq!(
                pools(&env),
                expected.map(|v| Some(v.to_string())).to_vec(),
                "tier for {cores} cores"
            );
            // Strip pools on play path.
            drop_play_pools(&mut env, &[]);
            assert_eq!(pools(&env), vec![None, None, None], "must clear all for {cores} cores");
        }

        // Preserve user-typed pool overrides.
        let typed = vec!["VICTORY_LAND_THREADS".to_string()];
        let mut env = env::build_env_with_cpus(
            dir.path(),
            &nvidia,
            &[("VICTORY_LAND_THREADS".to_string(), "5".to_string())],
            None,
            24,
        )
        .expect("env");
        drop_play_pools(&mut env, &typed);
        assert_eq!(
            pools(&env),
            vec![None, None, Some("5".into())],
            "user-typed value must be preserved"
        );
    }

    #[test]
    fn zero_jobs_means_every_core() {
        let settings = Settings {
            jobs: 0,
            ..Settings::default()
        };
        assert_eq!(settings.jobs_limit(), None);
    }

    #[test]
    fn overrides_from_the_panel_reach_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            overrides: "VICTORY_SHADER_OPT=12".to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let value = plan
            .env
            .iter()
            .find(|(k, _)| k == "VICTORY_SHADER_OPT")
            .map(|(_, v)| v.clone());
        assert_eq!(value.as_deref(), Some(std::ffi::OsStr::new("12")));
    }

    #[test]
    fn a_bad_override_refuses_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            overrides: "NOT_A_VICTORY_KEY=1".to_string(),
            ..Settings::default()
        };
        assert!(matches!(
            make_plan(&settings, Path::new("repo"), None, &profile()),
            Err(SessionError::Env(EnvError::Key(1, _)))
        ));
    }

    #[test]
    fn a_typed_xg_library_that_is_missing_refuses_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            xg_dll: "Z:/nowhere/xg_xs.dll".to_string(),
            ..Settings::default()
        };
        assert!(make_plan(&settings, Path::new("repo"), None, &profile()).is_err());
    }

    #[test]
    fn plan_with_prebuilt_victory_exe_computes_warm_state_without_repo() {
        let dir = game_folder();
        std::fs::write(dir.path().join("shaders.rpf"), b"rpf").expect("write");
        let prebuilt_dir = tempfile::tempdir().expect("tempdir");
        let exe = prebuilt_dir.path().join("victory.exe");
        std::fs::write(&exe, b"MZ").expect("write");
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new(""), Some(&exe), &profile()).expect("plan");
        assert_eq!(plan.victory_exe.as_deref(), Some(exe.as_path()));
        assert!(
            plan.warm.is_some(),
            "warm check should fingerprint the prebuilt victory.exe"
        );
    }

    #[test]
    fn guard_refuses_a_running_game_unless_skipped() {
        let running = Fake(Ok(vec!["victory.exe".to_string()]));
        assert!(guard(&Settings::default(), &running).is_err());
        let skip = Settings {
            skip_process_check: true,
            ..Settings::default()
        };
        assert!(guard(&skip, &running).is_ok());
    }

    #[test]
    fn guard_refuses_when_the_list_cannot_be_read() {
        let broken = Fake(Err(io::Error::other("no tasklist")));
        assert!(matches!(
            guard(&Settings::default(), &broken),
            Err(GuardError::Unknown(_))
        ));
    }
}

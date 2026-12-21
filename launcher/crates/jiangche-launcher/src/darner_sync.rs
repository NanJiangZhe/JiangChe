//! Bidirectional sync between the launcher and Darner's in-game F1 / F2 / F3 menu
//! (`engine-home\darner-settings.txt`).
//!
//! - **Forward sync (launcher -> game)**: When launcher settings change or before launch, write
//!   every F1/F2/F3 key into `engine-home\darner-settings.txt` and pass `DARNER_MENU_FILE` plus
//!   `DARNER_MENU_*` to both `run` and `play` paths so F1 matches the launcher 100%.
//! - **Reverse sync (game -> launcher)**: After the game exits or when the launcher reopens, if
//!   `darner-settings.txt` is newer than the last sync, import all F1/F2/F3 changes back into
//!   `LaunchOptions` and save `settings.toml` so the next launch never overwrites them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::options::{
    AmbientMode, Console, ControlsMode, DlssPreset, FpsCap, FrameGen, LaunchOptions, MapKeySpeed,
    MfgMode, Resolution, RtMode, SeriesSOut, Sharpen, TextureDetail, UltrawideMode,
    WindowMode,
};
use crate::session::Settings;

/// Two slow/glitchy passes skipped by default (matches `DARNER_LEAVE_OUT` in `darner-gpu/src/host/menu.rs`).
const DEFAULT_LEAVE_OUT: &str = "02384a60fda6f2d0,731a39171b568298";

/// Path to `darner-settings.txt` inside the given data folder.
pub fn settings_file_in(home: &Path) -> PathBuf {
    home.join("darner-settings.txt")
}

/// Path to `engine-home\darner-settings.txt` in the default portable install folder.
pub fn settings_file() -> Option<PathBuf> {
    crate::picker::launcher_dir()
        .map(|root| settings_file_in(&crate::userdata::engine_home(&root)))
}

/// File modification time (`None` if the file does not exist).
pub fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// Parse `darner-settings.txt` (skips blank and comment lines; later duplicate keys win, matching `play.rs`).
pub fn parse_file(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    map
}

fn shadow_lift_str(pct: u8) -> String {
    let step = (pct / 10).min(10);
    match step {
        0 => "0".to_string(),
        10 => "0.3".to_string(),
        n => format!("{:.2}", f64::from(n) * 0.03),
    }
}

fn parse_shadow_lift_pct(val: &str) -> Option<u8> {
    let f: f64 = val.trim().parse().ok()?;
    let pct = ((f / 0.03).round() as i32 * 10).clamp(0, 100) as u8;
    Some(pct)
}

fn menu_res_value(options: &LaunchOptions) -> String {
    if options.resolution == Resolution::Custom {
        if let Some((w, h)) = options.size() {
            return format!("{w}x{h}");
        }
    }
    match options.size() {
        Some((w, h)) if w >= 5000 && h <= 1600 => "5120x1440",
        Some((w, h)) if w >= 3400 && h <= 1600 => "3440x1440",
        Some((w, h)) if w * 10 == h * 16 && h >= 1400 => "2560x1600",
        Some((w, h)) if w * 10 == h * 16 => "1920x1200",
        Some((_, h)) if h >= 2160 => "4k",
        Some((_, h)) if h <= 720 => "720",
        Some((_, h)) if h <= 1080 => "1080to1440",
        _ => "1440",
    }
    .to_string()
}

fn menu_dlss_value(options: &LaunchOptions, settings: &Settings, framegen: FrameGen) -> &'static str {
    let dlss_ok = settings.dlss_upscaling && !settings.streamline_missing;
    let effective_upscaler = match options.upscaler {
        crate::options::UpscalerKind::Off => crate::options::UpscalerKind::Off,
        crate::options::UpscalerKind::Fsr => crate::options::UpscalerKind::Fsr,
        crate::options::UpscalerKind::Xess => crate::options::UpscalerKind::Xess,
        crate::options::UpscalerKind::Dlss if dlss_ok => crate::options::UpscalerKind::Dlss,
        crate::options::UpscalerKind::Dlss => crate::options::UpscalerKind::Fsr,
        crate::options::UpscalerKind::Auto => {
            if dlss_ok {
                crate::options::UpscalerKind::Dlss
            } else {
                crate::options::UpscalerKind::Fsr
            }
        }
    };
    if effective_upscaler == crate::options::UpscalerKind::Off {
        return "off";
    }
    if matches!(
        effective_upscaler,
        crate::options::UpscalerKind::Fsr | crate::options::UpscalerKind::Xess
    ) {
        return match options.dlss_mode {
            crate::options::DlssMode::Off => "quality",
            other => other.value(),
        };
    }
    if !options.upscaling_on(framegen, dlss_ok) {
        "off"
    } else {
        options.dlss_mode.value()
    }
}

fn menu_fg_type_value(options: &LaunchOptions, framegen: FrameGen) -> &'static str {
    if options.pc_fsr4 {
        "fsr4"
    } else {
        match framegen {
            FrameGen::Fsr3 => "fsr",
            FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x => "dlss",
            FrameGen::Auto | FrameGen::Off => "auto",
        }
    }
}

fn sharpen_menu_value(s: Sharpen) -> &'static str {
    match s {
        Sharpen::Off => "0",
        Sharpen::Soft => "0.3",
        Sharpen::Crisp => "0.7",
        Sharpen::Max => "1",
    }
}

/// Generate the full F1/F2/F3 key-value list shared by `darner-settings.txt` and `run`/`play` environments.
pub fn managed_pairs(
    options: &LaunchOptions,
    settings: &Settings,
    vram_bytes: u64,
    resolved_framegen: FrameGen,
) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(56);
    let mut set = |k: &str, v: String| pairs.push((k.to_string(), v));

    // ---- F1: Display & upscaling ----
    set("DARNER_MENU_PRESET", "custom".to_string());
    set(
        "DARNER_MENU_CONSOLE",
        match options.console {
            Console::SeriesX => "series-x",
            Console::SeriesS => "series-s",
        }
        .to_string(),
    );
    set("DARNER_MENU_RES", menu_res_value(options));
    set("DARNER_MENU_S_RES", "720".to_string());
    set("DARNER_MENU_S_OUT", options.series_s_out.menu_value().to_string());
    set("DARNER_UPSCALER", options.upscaler.value().to_string());
    set(
        "DARNER_MENU_DLSS",
        menu_dlss_value(options, settings, resolved_framegen).to_string(),
    );
    set(
        "DARNER_DATA_DIR",
        settings.save_dir.trim().trim_matches('"').to_string(),
    );
    set(
        "DARNER_CACHE_DIR",
        settings.cache_dir.trim().trim_matches('"').to_string(),
    );
    set(
        "DARNER_DLSS_PRESET",
        match options.dlss_preset {
            DlssPreset::Default => String::new(),
            other => other.value().to_string(),
        },
    );
    set("DARNER_SHARPEN", sharpen_menu_value(options.sharpen).to_string());
    set("DARNER_SHARPENER", options.sharpener.env_value().to_string());
    // NVIDIA Reflex and Texture LOD Bias: always present in F1; written to darner-settings.txt.
    // Applied next frame or next launch (see `live` in engine `menu.rs`).
    set("DARNER_REFLEX", options.reflex.value().to_string());
    set("DARNER_MIP_BIAS", options.mip_bias.value().to_string());
    // UI language: `auto` follows OS locale; others are locale tags present in `locales/`.
    set("DARNER_MENU_LANGUAGE", options.ui_language.value().to_string());
    set(
        "DARNER_MENU_FPS",
        match options.fps_cap {
            FpsCap::Unlimited => "1000",
            FpsCap::Sixty => "60",
            FpsCap::Thirty => "30",
        }
        .to_string(),
    );
    set("DARNER_MENU_RT", options.effective_rt().menu_value().to_string());

    // ---- F1: Frame generation ----
    let fg_x = match resolved_framegen {
        FrameGen::Off => 0,
        FrameGen::Auto | FrameGen::Fsr3 | FrameGen::Dlss => 2,
        FrameGen::Dlss3x => 3,
        FrameGen::Dlss4x => 4,
    };
    set("DARNER_MENU_FRAMEGEN", fg_x.to_string());
    set(
        "DARNER_MENU_FG_TYPE",
        menu_fg_type_value(options, resolved_framegen).to_string(),
    );
    set("DARNER_MOVIE_GATE", if options.movie_gate { "1" } else { "" }.to_string());
    let mfg_on = options.mfg_mode.resolve(
        resolved_framegen,
        settings.dlss_upscaling,
        settings.dlss_framegen,
        settings.dlss_mfg,
    );
    set("DARNER_MFG_UNLOCKER", if mfg_on { "1" } else { "" }.to_string());
    set(
        "DARNER_COMMUNITY_PERF_OPTS",
        if options.community_perf_opts { "1" } else { "0" }.to_string(),
    );
    set(
        "DARNER_TURBO_MODE",
        if options.turbo_mode { "1" } else { "0" }.to_string(),
    );
    set(
        "DARNER_FORCE_MFG_RTX40",
        if options.force_mfg_rtx40 && options.mfg_mode != MfgMode::Off {
            "1"
        } else {
            ""
        }
        .to_string(),
    );
    let pc_fsr_active =
        options.pc_fsr4 || (!settings.dlss_upscaling && resolved_framegen == FrameGen::Fsr3);
    if pc_fsr_active {
        set("DARNER_PC_FSR", "1".to_string());
    } else {
        set("DARNER_PC_FSR", String::new());
    }

    // ---- F1: Lighting & shadows ----
    let rt_off = options.effective_rt() == RtMode::Off;
    set(
        "DARNER_AMBIENT",
        if options.ambient && rt_off {
            options.ambient_mode.ambient_value()
        } else {
            ""
        }
        .to_string(),
    );
    set(
        "DARNER_AMBIENT_HOLD",
        if options.ambient && rt_off {
            options.ambient_mode.hold_value().unwrap_or("")
        } else {
            ""
        }
        .to_string(),
    );
    set(
        "DARNER_READ_BOUNCE",
        if options.read_bounce { "1" } else { "" }.to_string(),
    );
    set(
        "DARNER_SKIP_BINK",
        if options.skip_bink { "1" } else { "" }.to_string(),
    );
    set("DARNER_SHADOW_LIFT", shadow_lift_str(options.shadow_lift_pct));
    set(
        "DARNER_PROBE_NEUTRAL",
        if options.probe_neutral { "0.3" } else { "0" }.to_string(),
    );
    set(
        "DARNER_AMBIENT_SPECULAR",
        if options.ambient_specular { "1" } else { "" }.to_string(),
    );
    set("DARNER_AMBIENT_AIR", options.ambient_air.trim().to_string());
    set("DARNER_WATER_LIGHT", if options.water_light { "1" } else { "" }.to_string());
    set(
        "DARNER_LEAVE_OUT",
        if options.skip_face_heat { DEFAULT_LEAVE_OUT } else { "" }.to_string(),
    );
    set(
        "DARNER_PAINTED_EVERY",
        if options.painted_every > 0 {
            options.painted_every.to_string()
        } else {
            String::new()
        },
    );

    // ---- F1: VRAM & memory ----
    set(
        "DARNER_INPLACE_VIEW",
        if options.inplace_view > 0 {
            options.inplace_view.to_string()
        } else {
            String::new()
        },
    );
    set(
        "DARNER_VRAM_BUDGET_MB",
        if options.vram_budget_mb > 0 {
            options.vram_budget_mb.to_string()
        } else {
            String::new()
        },
    );
    set(
        "DARNER_SOFT_VIEWS",
        if options.soft_views { "copies" } else { "" }.to_string(),
    );
    set(
        "DARNER_TEXTURE_NO_WAIT",
        if options.texture_no_wait { "1" } else { "" }.to_string(),
    );
    set(
        "DARNER_TEXTURE_QUALITY",
        options.texture_detail.env_value(vram_bytes).unwrap_or("full").to_string(),
    );
    set(
        "DARNER_TEXTURE_AUTO",
        if options.texture_detail == TextureDetail::Auto { "1" } else { "0" }.to_string(),
    );
    set("DARNER_WC_NO_BACK", if options.wc_no_back { "1" } else { "" }.to_string());
    set("DARNER_EARLY_DEPTH", if options.early_depth { "1" } else { "" }.to_string());
    set("DARNER_AUTO_FLUSH", if options.auto_flush { "" } else { "0" }.to_string());
    set("DARNER_ALIAS_SHARE", if options.disable_alias_share { "0" } else { "" }.to_string());

    // ---- F1 / F2 / F3: Display & monitoring overlay ----
    set("DARNER_ADVISOR", if options.advisor { "1" } else { "0" }.to_string());
    set("DARNER_FPS_LINE", if options.overlay { "1" } else { "0" }.to_string());
    set(
        "DARNER_HUD_SIDE",
        if options.hud_right { "right" } else { "left" }.to_string(),
    );
    set(
        "DARNER_FULLSCREEN",
        match options.window {
            WindowMode::Borderless => {
                if options.resolution != Resolution::Custom
                    && options.is_ultrawide()
                    && options.ultrawide_mode == UltrawideMode::Stretch
                {
                    "stretch"
                } else {
                    "1"
                }
            }
            WindowMode::Windowed => "",
        }
        .to_string(),
    );
    set("DARNER_HDR", if options.hdr { "1" } else { "" }.to_string());
    set("DARNER_PANEL", if options.panel { "1" } else { "0" }.to_string());
    set(
        "DARNER_PANEL_SEE",
        if options.panel_opacity > 0 {
            options.panel_opacity.to_string()
        } else {
            String::new()
        },
    );
    for (on, key) in [
        (options.panel_fps, "DARNER_PANEL_FPS"),
        (options.panel_game, "DARNER_PANEL_GAME"),
        (options.panel_picture, "DARNER_PANEL_PICTURE"),
        (options.panel_gpu, "DARNER_PANEL_GPU"),
        (options.panel_memory, "DARNER_PANEL_MEMORY"),
        (options.panel_cpu, "DARNER_PANEL_CPU"),
        (options.panel_specs, "DARNER_PANEL_SPECS"),
        (options.panel_graphs, "DARNER_PANEL_GRAPHS"),
    ] {
        set(key, if on { "" } else { "0" }.to_string());
    }
    set("DARNER_PANEL_COST", if options.panel_cost { "1" } else { "" }.to_string());

    // ---- F1: Controls ----
    set(
        "DARNER_CONTROLS",
        options.controls_mode.env_value().unwrap_or("").to_string(),
    );
    set(
        "DARNER_MOUSE_CAPTURE",
        if options.mouse_capture { "1" } else { "" }.to_string(),
    );
    set("DARNER_MNK", if options.mouse_keyboard { "1" } else { "" }.to_string());
    set(
        "DARNER_VEHICLE_AUTO_CENTER",
        if options.vehicle_auto_center { "1" } else { "" }.to_string(),
    );
    set(
        "DARNER_KEY_STICK_MENU",
        options.map_key_speed.env_value().unwrap_or("").to_string(),
    );
    set("DARNER_IME_ENGLISH", if options.ime_english { "1" } else { "" }.to_string());
    set("DARNER_FG_BACKEND", options.fg_backend.value().to_string());
    set("DARNER_DS_TRIGGERS", if options.ds_triggers { "1" } else { "0" }.to_string());
    set(
        "DARNER_CARD_BUDGET_MB",
        if options.card_budget_mb > 0 {
            options.card_budget_mb.to_string()
        } else {
            String::new()
        },
    );
    set("DARNER_MOTION_BLUR", options.motion_blur.value().to_string());
    set("DARNER_FIRST_PERSON", if options.first_person { "1" } else { "0" }.to_string());
    let sens_f = (options.mouse_sensitivity_pct.clamp(25, 300) as f32) / 100.0;
    let sens_str = format!("{sens_f:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string();
    set("DARNER_MOUSE_SENS", sens_str);
    let ads_f = (options.ads_sensitivity_pct.clamp(10, 200) as f32) / 100.0;
    let ads_str = format!("{ads_f:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string();
    set("DARNER_ADS_SENS", ads_str);
    set("DARNER_LMB_MELEE", if options.lmb_melee { "1" } else { "0" }.to_string());
    set("DARNER_FLIGHT_MOUSE", if options.flight_mouse { "1" } else { "0" }.to_string());
    set("DARNER_KEYBOARD_DRIVING", if options.keyboard_driving { "1" } else { "0" }.to_string());
    set("DARNER_MODS_ENABLED", if settings.mods_enabled { "1" } else { "0" }.to_string());
    set("DARNER_MOUSE_INVERT_Y", if options.mouse_invert_y { "1" } else { "0" }.to_string());
    set("DARNER_WHEEL_INVERT", if options.wheel_invert { "1" } else { "0" }.to_string());
    set("DARNER_SCALING_MODE", options.scaling_mode.clone());
    set(
        "DARNER_GAMMA",
        if options.gamma_level >= 0 {
            options.gamma_level.min(30).to_string()
        } else {
            String::new()
        },
    );
    set("DARNER_EXPOSURE", options.exposure_ev.clone());
    set("DARNER_TAA", options.taa_mode.clone());
    set("DARNER_HUD_SCALE", options.hud_scale.clone());
    set("DARNER_NVAPI_CVV", if options.nvapi_cvv { "1" } else { "0" }.to_string());
    set("DARNER_FRAME_GENERATOR", options.frame_generator_override.clone());
    set("DARNER_MOTION_BLUR_LIMIT", options.motion_blur_limit.clone());
    set("DARNER_MOTION_BLUR_SCALE", options.motion_blur_scale.clone());
    set("DARNER_SYNC_INTERVAL", options.sync_interval.clone());
    set(
        "DARNER_MENU_STYLE",
        if options.menu_style_classic { "classic" } else { "new" }.to_string(),
    );
    set("DARNER_MENU_SEE", options.menu_see_pct.min(80).to_string());
    set("DARNER_MENU_TEXT", options.menu_text_size.clone());
    set("DARNER_NVIDIA_SHADOW_REPLACE", options.nvidia_shadow_replace.clone());

    // ---- F1: Advanced pipeline ----
    set("DARNER_RELAY", options.relay_stage.min(2).to_string());
    set("DARNER_CARD_STEPS", options.card_steps.min(2).to_string());
    set("DARNER_INDIRECT_BATCH", options.indirect_batch.min(2).to_string());
    set("DARNER_PLACED_FILLS", if options.placed_fills { "1" } else { "" }.to_string());
    set(
        "DARNER_NARROW_BARRIERS",
        if options.narrow_barriers { "1" } else { "" }.to_string(),
    );
    set(
        "DARNER_PORT_CONSTANTS",
        if options.port_constants { "1" } else { "" }.to_string(),
    );
    set("DARNER_THIN", if options.serial_translate { "" } else { "1" }.to_string());
    set("DARNER_JOIN_PARTS", if options.join_parts { "8" } else { "" }.to_string());
    set("DARNER_ASYNC_SUBMIT", if options.async_submit { "1" } else { "" }.to_string());
    set(
        "DARNER_CARD_BUFFERS_MIN_KB",
        options.card_buffers_min_kb.to_string(),
    );

    pairs
}

/// Merge launcher settings into `engine-home\darner-settings.txt` (preserving extra user/F1 keys).
pub fn write_file(
    path: &Path,
    options: &LaunchOptions,
    settings: &Settings,
    vram_bytes: u64,
    resolved_framegen: FrameGen,
) -> Result<Option<SystemTime>, String> {
    let existing = std::fs::read_to_string(path).ok();
    let mut map = existing
        .as_deref()
        .map(parse_file)
        .unwrap_or_default();
    for (k, v) in managed_pairs(options, settings, vram_bytes, resolved_framegen) {
        if v.is_empty() {
            // Empty value in F1 means off/unset: keep explicit empty lines for keys like `DARNER_AMBIENT`
            // so F1 and play.rs know it is explicitly disabled rather than applying a default.
            map.insert(k, String::new());
        } else {
            map.insert(k, v);
        }
    }
    let mut out = String::from(
        "# JiangChe GTA VI Launcher bidirectional F1/F2/F3 sync settings\r\n",
    );
    for (k, v) in &map {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push_str("\r\n");
    }
    // Skip rewriting when unchanged so we don't bump mtime and trigger a redundant reverse sync.
    if existing.as_deref() == Some(out.as_str()) {
        return Ok(file_mtime(path));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file_mtime(path))
}

/// Parse `engine-home\darner-settings.txt` and import changes back into `LaunchOptions`, returning changed count.
pub fn import_file(path: &Path, options: &mut LaunchOptions) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(apply_map(&parse_file(&text), options))
}

/// GPU-aware reverse sync: ensures AMD/Intel framegen does not fall back to DLSS, and preserves
/// `MfgMode::Auto` behavior when syncing `DARNER_MFG_UNLOCKER`.
pub fn import_file_for(
    path: &Path,
    options: &mut LaunchOptions,
    dlss_upscaling: bool,
    dlss_framegen: bool,
    dlss_mfg: bool,
) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(apply_map_for(
        &parse_file(&text),
        options,
        dlss_upscaling,
        dlss_framegen,
        dlss_mfg,
    ))
}

/// GPU-aware version of [`apply_map`].
pub fn apply_map_for(
    map: &BTreeMap<String, String>,
    options: &mut LaunchOptions,
    dlss_upscaling: bool,
    dlss_framegen: bool,
    dlss_mfg: bool,
) -> usize {
    let mut changed = apply_map(map, options);
    // Non-NVIDIA GPUs: normalize auto+2x imported as DLSS back to FSR 3; Smooth Motion is NVIDIA-only.
    if !dlss_upscaling {
        if options.framegen.multiplier().is_some() {
            options.framegen = FrameGen::Fsr3;
            changed += 1;
        }
        if options.smooth_motion {
            options.smooth_motion = false;
            changed += 1;
        }
    }
    if let Some(v) = map.get("DARNER_MFG_UNLOCKER") {
        let wanted = v.trim() == "1";
        let resolved_fg =
            crate::options::resolve_framegen(options, dlss_upscaling, dlss_framegen, false);
        // Only meaningful to sync MFG state when DLSS framegen is active.
        if dlss_upscaling && resolved_fg.multiplier().is_some() {
            let auto_val =
                MfgMode::Auto.resolve(resolved_fg, dlss_upscaling, dlss_framegen, dlss_mfg);
            let current_val =
                options
                    .mfg_mode
                    .resolve(resolved_fg, dlss_upscaling, dlss_framegen, dlss_mfg);
            if wanted != current_val {
                options.mfg_mode = if wanted == auto_val {
                    MfgMode::Auto
                } else if wanted {
                    MfgMode::On
                } else {
                    MfgMode::Off
                };
                changed += 1;
            }
        }
    }
    changed
}

/// Apply a parsed `darner-settings.txt` map to `LaunchOptions`, returning the number of changed fields.
pub fn apply_map(map: &BTreeMap<String, String>, options: &mut LaunchOptions) -> usize {
    let mut changed = 0usize;
    macro_rules! update {
        ($field:expr, $val:expr) => {{
            let new_val = $val;
            if $field != new_val {
                $field = new_val;
                changed += 1;
            }
        }};
    }

    if let Some(v) = map.get("DARNER_MENU_CONSOLE") {
        match v.as_str() {
            "series-s" => update!(options.console, Console::SeriesS),
            "series-x" => update!(options.console, Console::SeriesX),
            _ => {}
        }
    }
    if let Some(v) = map.get("DARNER_MENU_RES") {
        // Full bidirectional sync for standard, 16:10 (1920x1200 / 2560x1600), and native 21:9 / 32:9 ultrawide resolutions.
        match v.trim().to_ascii_lowercase().as_str() {
            "2560x1600" => {
                update!(options.resolution, Resolution::Custom);
                update!(options.custom_width, 2560);
                update!(options.custom_height, 1600);
            }
            "1920x1200" => {
                update!(options.resolution, Resolution::Custom);
                update!(options.custom_width, 1920);
                update!(options.custom_height, 1200);
            }
            other if options.resolution != Resolution::Custom => match other {
                "5120x1440" => update!(options.resolution, Resolution::W5120x1440),
                "3440x1440" => update!(options.resolution, Resolution::W3440x1440),
                "4k" | "3840x2160" => update!(options.resolution, Resolution::P2160),
                "1440" | "2560x1440" => update!(options.resolution, Resolution::P1440),
                "1080to1440" | "1920x1080" => update!(options.resolution, Resolution::P1080),
                "720" | "1280x720" => update!(options.resolution, Resolution::P720),
                _ => {
                    if let Some((w_s, h_s)) = other.split_once(['x', '×']) {
                        if let (Ok(w), Ok(h)) = (w_s.trim().parse::<u32>(), h_s.trim().parse::<u32>()) {
                            if (640..=7680).contains(&w) && (360..=4320).contains(&h) {
                                update!(options.resolution, Resolution::Custom);
                                update!(options.custom_width, w);
                                update!(options.custom_height, h);
                            }
                        }
                    }
                }
            },
            _ => {}
        }
    }
    // Map all 6 F1 modes 1:1 (previously balanced collapsed to quality and ultraperformance to performance).
    if let Some(v) = map.get("DARNER_MENU_DLSS") {
        let parsed = match v.trim() {
            "off" => Some(crate::options::DlssMode::Off),
            "dlaa" => Some(crate::options::DlssMode::Dlaa),
            "quality" => Some(crate::options::DlssMode::Quality),
            "balanced" => Some(crate::options::DlssMode::Balanced),
            "performance" => Some(crate::options::DlssMode::Performance),
            "ultraperformance" => Some(crate::options::DlssMode::UltraPerformance),
            _ => None,
        };
        if let Some(mode) = parsed {
            update!(options.dlss_mode, mode);
        }
    }
    if let Some(v) = map.get("DARNER_DLSS_PRESET") {
        let preset = match v.to_ascii_lowercase().as_str() {
            "k" => DlssPreset::K,
            "j" => DlssPreset::J,
            "m" => DlssPreset::M,
            "l" => DlssPreset::L,
            "e" => DlssPreset::E,
            "f" => DlssPreset::F,
            _ => DlssPreset::Default,
        };
        update!(options.dlss_preset, preset);
    }
    if let Some(v) = map.get("DARNER_SHARPEN") {
        let s = match v.trim() {
            "" | "0" | "0.0" | "0.00" | "off" => Sharpen::Off,
            x => match x.parse::<f32>().ok() {
                Some(n) if n <= 0.01 => Sharpen::Off,
                Some(n) if n <= 0.50 => Sharpen::Soft,
                Some(n) if n <= 0.85 => Sharpen::Crisp,
                Some(_) => Sharpen::Max,
                None => options.sharpen,
            },
        };
        update!(options.sharpen, s);
    }
    // Sharpening algorithm is standardized on NIS (CAS removed from UI); normalize legacy `cas` values to NIS.
    if map.contains_key("DARNER_SHARPENER") {
        update!(options.sharpener, options.sharpener.normalized());
    }
    if let Some(v) = map.get("DARNER_REFLEX") {
        update!(options.reflex, crate::options::ReflexMode::from_value(v));
    }
    if let Some(v) = map.get("DARNER_MIP_BIAS") {
        // Unrecognized values (e.g. non-0.25 step like 0.13) fall back to Off, matching engine `mip_bias::parse`.
        update!(options.mip_bias, crate::options::MipBias::from_value(v));
    }
    if let Some(v) = map.get("DARNER_MENU_LANGUAGE") {
        update!(options.ui_language, crate::options::UiLanguage::from_value(v));
    }
    if let Some(v) = map.get("DARNER_HDR") {
        update!(options.hdr, v.trim() == "1");
    }
    if let Some(v) = map.get("DARNER_MENU_S_OUT") {
        let sout = match v.trim() {
            "1440" => SeriesSOut::Out1440,
            "4k" | "4K" => SeriesSOut::Out4k,
            _ => SeriesSOut::Native1080,
        };
        update!(options.series_s_out, sout);
    }
    if let Some(v) = map.get("DARNER_MENU_FPS") {
        match v.trim() {
            "30" => update!(options.fps_cap, FpsCap::Thirty),
            "60" => update!(options.fps_cap, FpsCap::Sixty),
            "120" | "1000" | "0" => update!(options.fps_cap, FpsCap::Unlimited),
            _ => {}
        }
    }
    if let Some(v) = map.get("DARNER_MENU_RT") {
        let rt = match v.as_str() {
            "hardware" => RtMode::Hardware,
            "software" => RtMode::Software,
            _ => RtMode::Off,
        };
        update!(options.rt_mode, rt);
        update!(options.raytracing, rt == RtMode::Hardware);
    }
    if let Some(v) = map.get("DARNER_MENU_FRAMEGEN") {
        let fg_type = map.get("DARNER_MENU_FG_TYPE").map(String::as_str).unwrap_or("auto");
        let fg = match v.trim() {
            "0" | "" => FrameGen::Off,
            "2" => {
                if fg_type == "fsr" || fg_type == "fsr4" {
                    FrameGen::Fsr3
                } else {
                    FrameGen::Dlss
                }
            }
            "3" => {
                if fg_type == "fsr" || fg_type == "fsr4" {
                    FrameGen::Fsr3
                } else {
                    FrameGen::Dlss3x
                }
            }
            "4" | "5" | "6" => {
                if fg_type == "fsr" || fg_type == "fsr4" {
                    FrameGen::Fsr3
                } else {
                    FrameGen::Dlss4x
                }
            }
            _ => options.framegen,
        };
        update!(options.framegen, fg);
        // DLSS framegen and NVIDIA Smooth Motion are mutually exclusive: disable Smooth Motion when importing DLSS FG.
        if fg.multiplier().is_some() {
            update!(options.smooth_motion, false);
        }
    }
    if let Some(v) = map.get("DARNER_MENU_FG_TYPE") {
        update!(options.pc_fsr4, v == "fsr4");
    } else if let Some(v) = map.get("DARNER_PC_FSR") {
        update!(options.pc_fsr4, v == "1");
    }
    if let Some(v) = map.get("DARNER_MOVIE_GATE") {
        update!(options.movie_gate, v == "1");
    }
    if let Some(v) = map.get("DARNER_FORCE_MFG_RTX40") {
        update!(options.force_mfg_rtx40, v == "1");
    }
    // Lighting
    if let Some(v) = map.get("DARNER_AMBIENT") {
        let trimmed = v.trim();
        let on = !trimmed.is_empty() && trimmed != "0";
        update!(options.ambient, on);
        if trimmed.to_ascii_lowercase().starts_with("constant:") {
            update!(options.ambient_mode, AmbientMode::Constant);
        } else if on && options.ambient_mode == AmbientMode::Constant {
            update!(options.ambient_mode, AmbientMode::Estimate);
        }
    }
    if let Some(v) = map.get("DARNER_AMBIENT_HOLD") {
        let hold_on = v.trim().parse::<f32>().ok().is_some_and(|n| n > 0.0);
        if hold_on && options.ambient_mode != AmbientMode::Constant {
            update!(options.ambient_mode, AmbientMode::Hold);
        } else if !hold_on && options.ambient_mode == AmbientMode::Hold {
            update!(options.ambient_mode, AmbientMode::Estimate);
        }
    }
    if let Some(v) = map.get("DARNER_READ_BOUNCE") {
        update!(options.read_bounce, v.trim() == "1");
    }
    if let Some(v) = map.get("DARNER_SKIP_BINK") {
        update!(options.skip_bink, v.trim() == "1");
    }
    if let Some(v) = map.get("DARNER_SHADOW_LIFT")
        && let Some(pct) = parse_shadow_lift_pct(v)
    {
        update!(options.shadow_lift_pct, pct);
    }
    if let Some(v) = map.get("DARNER_PROBE_NEUTRAL") {
        update!(options.probe_neutral, v != "0");
    }
    if let Some(v) = map.get("DARNER_AMBIENT_SPECULAR") {
        update!(options.ambient_specular, v == "1");
    }
    if let Some(v) = map.get("DARNER_AMBIENT_AIR") {
        update!(options.ambient_air, v.clone());
    }
    if let Some(v) = map.get("DARNER_WATER_LIGHT") {
        update!(options.water_light, v == "1");
    }
    if let Some(v) = map.get("DARNER_LEAVE_OUT") {
        update!(options.skip_face_heat, !v.is_empty());
    }
    if let Some(v) = map.get("DARNER_PAINTED_EVERY") {
        let n = v.parse::<u8>().unwrap_or(0);
        update!(options.painted_every, n);
    }
    // VRAM & memory
    if let Some(v) = map.get("DARNER_INPLACE_VIEW") {
        let n = v.parse::<u8>().unwrap_or(0).min(2);
        update!(options.inplace_view, n);
    }
    if let Some(v) = map.get("DARNER_VRAM_BUDGET_MB") {
        let mb = v.parse::<u32>().unwrap_or(0);
        update!(options.vram_budget_mb, mb);
    }
    if let Some(v) = map.get("DARNER_SOFT_VIEWS") {
        update!(options.soft_views, v == "copies" || v == "1");
    }
    if let Some(v) = map.get("DARNER_TEXTURE_NO_WAIT") {
        update!(options.texture_no_wait, v == "1");
    }
    if let Some(v) = map.get("DARNER_TEXTURE_QUALITY") {
        let was_auto = options.texture_detail == TextureDetail::Auto
            && map.get("DARNER_TEXTURE_AUTO").is_some_and(|a| a.trim() == "1");
        let td = match v.trim().to_ascii_lowercase().as_str() {
            "high" | "medium" | "half" | "1 level down" => TextureDetail::Medium,
            "low" | "2 levels down" => TextureDetail::Low,
            "" | "full" | "default" => TextureDetail::Full,
            _ => options.texture_detail,
        };
        if !was_auto {
            update!(options.texture_detail, td);
        }
    }
    if let Some(v) = map.get("DARNER_WC_NO_BACK") {
        update!(options.wc_no_back, v == "1");
    }
    if let Some(v) = map.get("DARNER_EARLY_DEPTH") {
        update!(options.early_depth, v == "1");
    }
    if let Some(v) = map.get("DARNER_AUTO_FLUSH") {
        update!(options.auto_flush, v != "0");
    }
    if let Some(v) = map.get("DARNER_ALIAS_SHARE") {
        update!(options.disable_alias_share, v == "0");
    }
    // Display & F2 / F3 panels
    if let Some(v) = map.get("DARNER_ADVISOR") {
        update!(options.advisor, v == "1");
    }
    if let Some(v) = map.get("DARNER_COMMUNITY_PERF_OPTS") {
        update!(options.community_perf_opts, v == "1");
    }
    if let Some(v) = map.get("DARNER_TURBO_MODE") {
        update!(options.turbo_mode, v == "1");
    }
    if let Some(v) = map.get("DARNER_UPSCALER") {
        let parsed = match v.trim().to_ascii_lowercase().as_str() {
            "dlss" => crate::options::UpscalerKind::Dlss,
            "fsr" => crate::options::UpscalerKind::Fsr,
            "xess" => crate::options::UpscalerKind::Xess,
            "off" => crate::options::UpscalerKind::Off,
            _ => crate::options::UpscalerKind::Auto,
        };
        update!(options.upscaler, parsed);
    }
    if let Some(v) = map.get("DARNER_FPS_LINE") {
        update!(options.overlay, v != "0");
    }
    if let Some(v) = map.get("DARNER_HUD_SIDE") {
        update!(options.hud_right, v == "right");
    }
    if let Some(v) = map.get("DARNER_FULLSCREEN") {
        match v.as_str() {
            "stretch" => {
                update!(options.window, WindowMode::Borderless);
                update!(options.ultrawide_mode, UltrawideMode::Stretch);
            }
            "1" => update!(options.window, WindowMode::Borderless),
            "" | "0" => update!(options.window, WindowMode::Windowed),
            _ => {}
        }
    }
    if let Some(v) = map.get("DARNER_PANEL") {
        update!(options.panel, v == "1");
    }
    if let Some(v) = map.get("DARNER_PANEL_SEE") {
        let pct = v.parse::<u8>().unwrap_or(0);
        update!(options.panel_opacity, pct);
    }
    if let Some(v) = map.get("DARNER_PANEL_FPS") {
        update!(options.panel_fps, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_GAME") {
        update!(options.panel_game, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_PICTURE") {
        update!(options.panel_picture, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_GPU") {
        update!(options.panel_gpu, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_MEMORY") {
        update!(options.panel_memory, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_CPU") {
        update!(options.panel_cpu, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_SPECS") {
        update!(options.panel_specs, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_GRAPHS") {
        update!(options.panel_graphs, v != "0");
    }
    if let Some(v) = map.get("DARNER_PANEL_COST") {
        update!(options.panel_cost, v == "1");
    }
    // Controls
    if let Some(v) = map.get("DARNER_CONTROLS") {
        let mode = match v.as_str() {
            "keyboard" => ControlsMode::Keyboard,
            "gamepad" => ControlsMode::Gamepad,
            "dualsense" => ControlsMode::DualSense,
            _ => ControlsMode::Auto,
        };
        update!(options.controls_mode, mode);
    }
    if let Some(v) = map.get("DARNER_MOUSE_CAPTURE") {
        update!(options.mouse_capture, v == "1");
    }
    if let Some(v) = map.get("DARNER_MNK") {
        update!(options.mouse_keyboard, v == "1");
    }
    if let Some(v) = map.get("DARNER_VEHICLE_AUTO_CENTER") {
        update!(options.vehicle_auto_center, v == "1");
    }
    if let Some(v) = map.get("DARNER_KEY_STICK_MENU") {
        let spd = match v.as_str() {
            "0.25" | "0.4" => MapKeySpeed::Slow,
            "0.75" => MapKeySpeed::Fast,
            "1" | "1.0" => MapKeySpeed::Full,
            _ => MapKeySpeed::Medium,
        };
        update!(options.map_key_speed, spd);
    }
    if let Some(v) = map.get("DARNER_IME_ENGLISH") {
        update!(options.ime_english, v == "1");
    }
    if let Some(v) = map.get("DARNER_FG_BACKEND") {
        let fb = match v.trim().to_ascii_lowercase().as_str() {
            "streamline" => crate::options::FgBackend::Streamline,
            "ngx" => crate::options::FgBackend::Ngx,
            _ => crate::options::FgBackend::Auto,
        };
        update!(options.fg_backend, fb);
    }
    if let Some(v) = map.get("DARNER_DS_TRIGGERS") {
        update!(options.ds_triggers, v != "0");
    }
    if let Some(v) = map.get("DARNER_CARD_BUDGET_MB") {
        let mb = v.trim().parse::<u32>().unwrap_or(0);
        update!(options.card_budget_mb, mb);
    }
    if let Some(v) = map.get("DARNER_MOTION_BLUR") {
        let mb = match v.trim().to_ascii_lowercase().as_str() {
            "off" | "0" => crate::options::MotionBlur::Off,
            "on" | "1" => crate::options::MotionBlur::On,
            _ => crate::options::MotionBlur::Default,
        };
        update!(options.motion_blur, mb);
    }
    if let Some(v) = map.get("DARNER_FIRST_PERSON") {
        update!(options.first_person, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_MOUSE_SENS")
        && let Ok(sens) = v.trim().parse::<f32>()
        && (0.2..=5.0).contains(&sens)
    {
        let pct = (sens * 100.0).round().clamp(25.0, 300.0) as u16;
        update!(options.mouse_sensitivity_pct, pct);
    }
    if let Some(v) = map.get("DARNER_ADS_SENS")
        && let Ok(sens) = v.trim().parse::<f32>()
        && (0.1..=2.0).contains(&sens)
    {
        let pct = (sens * 100.0).round().clamp(10.0, 200.0) as u16;
        update!(options.ads_sensitivity_pct, pct);
    }
    if let Some(v) = map.get("DARNER_LMB_MELEE") {
        update!(options.lmb_melee, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_FLIGHT_MOUSE") {
        update!(options.flight_mouse, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_KEYBOARD_DRIVING") {
        update!(options.keyboard_driving, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_MOUSE_INVERT_Y") {
        update!(options.mouse_invert_y, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_WHEEL_INVERT") {
        update!(options.wheel_invert, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_SCALING_MODE") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.scaling_mode, s);
    }
    if let Some(v) = map.get("DARNER_GAMMA") {
        let g = v.trim().parse::<i8>().ok().filter(|&x| (0..=30).contains(&x)).unwrap_or(-1);
        update!(options.gamma_level, g);
    }
    if let Some(v) = map.get("DARNER_EXPOSURE") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.exposure_ev, s);
    }
    if let Some(v) = map.get("DARNER_TAA") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.taa_mode, s);
    }
    if let Some(v) = map.get("DARNER_HUD_SCALE") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.hud_scale, s);
    }
    if let Some(v) = map.get("DARNER_NVAPI_CVV") {
        update!(options.nvapi_cvv, v == "1" || v.eq_ignore_ascii_case("on"));
    }
    if let Some(v) = map.get("DARNER_FRAME_GENERATOR") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_ascii_lowercase() };
        update!(options.frame_generator_override, s);
    }
    if let Some(v) = map.get("DARNER_MOTION_BLUR_LIMIT") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.motion_blur_limit, s);
    }
    if let Some(v) = map.get("DARNER_MOTION_BLUR_SCALE") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.motion_blur_scale, s);
    }
    if let Some(v) = map.get("DARNER_SYNC_INTERVAL") {
        let s = if v.eq_ignore_ascii_case("default") { String::new() } else { v.trim().to_string() };
        update!(options.sync_interval, s);
    }
    if let Some(v) = map.get("DARNER_MENU_STYLE") {
        update!(options.menu_style_classic, v.trim().eq_ignore_ascii_case("classic"));
    }
    if let Some(v) = map.get("DARNER_MENU_SEE")
        && let Ok(pct) = v.trim().parse::<u8>()
    {
        update!(options.menu_see_pct, pct.min(80));
    }
    if let Some(v) = map.get("DARNER_MENU_TEXT") {
        let s = if v.eq_ignore_ascii_case("default") || v.eq_ignore_ascii_case("small") {
            String::new()
        } else {
            v.trim().to_ascii_lowercase()
        };
        update!(options.menu_text_size, s);
    }
    if let Some(v) = map.get("DARNER_NVIDIA_SHADOW_REPLACE") {
        update!(options.nvidia_shadow_replace, v.trim().to_string());
    }
    // Advanced pipeline
    if let Some(v) = map.get("DARNER_RELAY")
        && let Ok(n) = v.parse::<u8>()
    {
        update!(options.relay_stage, n.min(2));
    }
    if let Some(v) = map.get("DARNER_CARD_STEPS")
        && let Ok(n) = v.parse::<u8>()
    {
        update!(options.card_steps, n.min(2));
    }
    if let Some(v) = map.get("DARNER_INDIRECT_BATCH")
        && let Ok(n) = v.parse::<u8>()
    {
        update!(options.indirect_batch, n.min(2));
    }
    if let Some(v) = map.get("DARNER_PLACED_FILLS") {
        update!(options.placed_fills, v == "1");
    }
    if let Some(v) = map.get("DARNER_NARROW_BARRIERS") {
        update!(options.narrow_barriers, v == "1");
    }
    if let Some(v) = map.get("DARNER_PORT_CONSTANTS") {
        update!(options.port_constants, v == "1");
    }
    if let Some(v) = map.get("DARNER_THIN") {
        update!(options.serial_translate, v.is_empty() || v == "0");
    }
    if let Some(v) = map.get("DARNER_JOIN_PARTS") {
        update!(options.join_parts, v == "8");
    }
    if let Some(v) = map.get("DARNER_ASYNC_SUBMIT") {
        update!(options.async_submit, v == "1");
    }
    if let Some(v) = map.get("DARNER_CARD_BUFFERS_MIN_KB")
        && let Ok(kb) = v.parse::<u32>()
    {
        update!(options.card_buffers_min_kb, kb);
    }

    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_writes_and_reimports_f1_f2_f3_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");
        // Pre-existing unmanaged F1 key must be preserved when writing.
        std::fs::write(&file, "DARNER_ADAPTER=NVIDIA GeForce RTX 4090\r\n").unwrap();

        let mut opts = LaunchOptions::default();
        opts.advisor = true;
        opts.panel = true;
        opts.panel_opacity = 50;
        opts.panel_graphs = false;
        opts.hud_right = true;
        opts.shadow_lift_pct = 30;
        opts.vram_budget_mb = 8192;
        opts.rt_mode = RtMode::Software;
        opts.mouse_capture = true;

        let mut settings = Settings::default();
        settings.dlss_upscaling = true;

        write_file(&file, &opts, &settings, 16 << 30, FrameGen::Dlss).unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains("DARNER_ADAPTER=NVIDIA GeForce RTX 4090"));
        assert!(written.contains("DARNER_ADVISOR=1"));
        assert!(written.contains("DARNER_PANEL=1"));
        assert!(written.contains("DARNER_PANEL_SEE=50"));
        assert!(written.contains("DARNER_PANEL_GRAPHS=0"));
        assert!(written.contains("DARNER_HUD_SIDE=right"));
        assert!(written.contains("DARNER_SHADOW_LIFT=0.09"));
        assert!(written.contains("DARNER_VRAM_BUDGET_MB=8192"));
        assert!(written.contains("DARNER_MENU_RT=software"));
        assert!(written.contains("DARNER_MOUSE_CAPTURE=1"));

        // Simulate player editing and saving a few F1 values in-game, then reverse-import them.
        let edited = format!(
            "{written}DARNER_MENU_FPS=60\r\nDARNER_PANEL_COST=1\r\nDARNER_SHADOW_LIFT=0.15\r\nDARNER_AUTO_FLUSH=0\r\n"
        );
        std::fs::write(&file, edited).unwrap();

        let mut target = LaunchOptions::default();
        let count = import_file(&file, &mut target).unwrap();
        assert!(count > 0);
        assert!(target.advisor);
        assert!(target.panel);
        assert_eq!(target.panel_opacity, 50);
        assert!(!target.panel_graphs);
        assert!(target.panel_cost);
        assert!(target.hud_right);
        assert_eq!(target.shadow_lift_pct, 50);
        assert_eq!(target.fps_cap, FpsCap::Sixty);
        assert_eq!(target.vram_budget_mb, 8192);
        assert_eq!(target.rt_mode, RtMode::Software);
        assert!(!target.auto_flush);
        assert!(target.mouse_capture);
    }

    /// After an AMD user saves FSR 3 / FSR 4 framegen, write+reimport must never reset it to Off.
    #[test]
    fn amd_fsr_framegen_roundtrips_without_resetting_to_off() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");

        let mut opts = LaunchOptions::default();
        opts.framegen = FrameGen::Fsr3;
        opts.pc_fsr4 = false;

        let mut settings = Settings::default();
        settings.dlss_upscaling = false;
        settings.dlss_framegen = false;

        let resolved = crate::options::resolve_framegen(&opts, false, false, false);
        assert_eq!(resolved, FrameGen::Fsr3);

        write_file(&file, &opts, &settings, 16 << 30, resolved).unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains("DARNER_MENU_FRAMEGEN=2"));
        assert!(written.contains("DARNER_MENU_FG_TYPE=fsr\r\n"));
        assert!(written.contains("DARNER_PC_FSR=1"));
        assert!(written.contains("DARNER_MFG_UNLOCKER=\r\n"));

        let mut reimported = LaunchOptions::default();
        import_file_for(&file, &mut reimported, false, false, false).unwrap();
        assert_eq!(reimported.framegen, FrameGen::Fsr3);
        assert!(!reimported.pc_fsr4);
        assert!(!reimported.smooth_motion);

        // AMD + PC FSR 4 must also round-trip cleanly.
        opts.pc_fsr4 = true;
        write_file(&file, &opts, &settings, 16 << 30, resolved).unwrap();
        let written4 = std::fs::read_to_string(&file).unwrap();
        assert!(written4.contains("DARNER_MENU_FG_TYPE=fsr4"));
        let mut reimported4 = LaunchOptions::default();
        import_file_for(&file, &mut reimported4, false, false, false).unwrap();
        assert_eq!(reimported4.framegen, FrameGen::Fsr3);
        assert!(reimported4.pc_fsr4);
    }

    /// Round-tripping RTX 40 under MfgMode::Auto preserves Auto, while a manual F1 change syncs properly.
    #[test]
    fn rtx40_mfg_auto_roundtrip_and_f1_override() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");

        let mut opts = LaunchOptions::default();
        opts.framegen = FrameGen::Dlss; // RTX 40 2x -> Auto=false
        opts.mfg_mode = MfgMode::Auto;
        opts.smooth_motion = false;

        let mut settings = Settings::default();
        settings.dlss_upscaling = true;
        settings.dlss_framegen = true;
        settings.dlss_mfg = false;

        write_file(&file, &opts, &settings, 12 << 30, FrameGen::Dlss).unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains("DARNER_MFG_UNLOCKER=\r\n"));

        // Round-trip import: empty value matches Auto on RTX 40 2x, keeping MfgMode::Auto.
        let mut target = opts.clone();
        import_file_for(&file, &mut target, true, true, false).unwrap();
        assert_eq!(target.mfg_mode, MfgMode::Auto);

        // Simulate forcing MFG unlocker on in F1 -> imports as MfgMode::On and disables Smooth Motion.
        target.smooth_motion = true;
        let edited = format!("{written}DARNER_MFG_UNLOCKER=1\r\n");
        std::fs::write(&file, edited).unwrap();
        import_file_for(&file, &mut target, true, true, false).unwrap();
        assert_eq!(target.mfg_mode, MfgMode::On);
        assert!(!target.smooth_motion);
    }

    /// Newer F1 items (HDR / Series S output size) round-trip losslessly; sharpener is standardized on NIS.
    #[test]
    fn hdr_sharpener_and_series_s_out_roundtrip() {
        use crate::options::Sharpener;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");

        let mut opts = LaunchOptions::default();
        opts.console = Console::SeriesS;
        opts.hdr = true;
        // Even if Cas is still stored, always write NIS.
        opts.sharpener = Sharpener::Cas;
        opts.series_s_out = SeriesSOut::Out1440;

        let settings = Settings::default();
        write_file(&file, &opts, &settings, 8 << 30, FrameGen::Off).unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains("DARNER_HDR=1"));
        assert!(
            !written.contains("DARNER_SHARPENER=cas"),
            "must no longer write cas to engine: {written}"
        );
        assert!(written.contains("DARNER_MENU_S_OUT=1440"));

        let mut target = LaunchOptions::default();
        import_file(&file, &mut target).unwrap();
        assert!(target.hdr);
        assert_eq!(target.sharpener, Sharpener::Nis, "standardize on NIS, no CAS");
        assert_eq!(target.series_s_out, SeriesSOut::Out1440);
    }

    /// Bidirectional sync for Reflex / Texture LOD Bias / UI language added in v2.0.5.
    /// Verifies written values match what the engine expects and round-trip identically.
    #[test]
    fn reflex_mip_bias_and_language_roundtrip() {
        use crate::options::{MipBias, MipBiasStep, ReflexMode, UiLanguage};

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");
        let settings = Settings::default();

        // Use non-default modes for all three so defaults cannot produce false passes.
        let opts = LaunchOptions {
            reflex: ReflexMode::Boost,
            mip_bias: MipBias::Offset(MipBiasStep::M1_00),
            ui_language: UiLanguage::ZhCn,
            ..LaunchOptions::default()
        };
        write_file(&file, &opts, &settings, 8 << 30, FrameGen::Off).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("DARNER_REFLEX=boost"), "Reflex should write boost");
        assert!(text.contains("DARNER_MIP_BIAS=-1"), "LOD bias -1.00 should write -1");
        assert!(
            text.contains("DARNER_MENU_LANGUAGE=zh-CN"),
            "language should write locale tag"
        );

        let mut back = LaunchOptions::default();
        import_file(&file, &mut back).unwrap();
        assert_eq!(back.reflex, ReflexMode::Boost);
        assert_eq!(back.mip_bias, MipBias::Offset(MipBiasStep::M1_00));
        assert_eq!(back.ui_language, UiLanguage::ZhCn);

        // Auto modes and boundary values: auto / auto-soft must not parse as numeric offsets.
        for (mode, want) in [
            (MipBias::Auto, "DARNER_MIP_BIAS=auto"),
            (MipBias::AutoSoft, "DARNER_MIP_BIAS=auto-soft"),
            (MipBias::Offset(MipBiasStep::M3_00), "DARNER_MIP_BIAS=-3"),
            (MipBias::Offset(MipBiasStep::P1_00), "DARNER_MIP_BIAS=1"),
            (MipBias::Off, "DARNER_MIP_BIAS=\r\n"),
        ] {
            let o = LaunchOptions {
                mip_bias: mode,
                ..LaunchOptions::default()
            };
            write_file(&file, &o, &settings, 8 << 30, FrameGen::Off).unwrap();
            let t = std::fs::read_to_string(&file).unwrap();
            assert!(t.contains(want), "{mode:?} should write {want}");
            let mut b = LaunchOptions::default();
            import_file(&file, &mut b).unwrap();
            assert_eq!(b.mip_bias, mode, "{mode:?} should round-trip identically");
        }

        // Manual non-0.25 step values fall back to Off, matching engine behavior.
        let o = LaunchOptions {
            mip_bias: MipBias::Offset(MipBiasStep::M0_25),
            ..LaunchOptions::default()
        };
        write_file(&file, &o, &settings, 8 << 30, FrameGen::Off).unwrap();
        let t = std::fs::read_to_string(&file).unwrap().replace(
            "DARNER_MIP_BIAS=-0.25",
            "DARNER_MIP_BIAS=-0.13",
        );
        std::fs::write(&file, t).unwrap();
        let mut b = LaunchOptions::default();
        import_file(&file, &mut b).unwrap();
        assert_eq!(b.mip_bias, MipBias::Off, "non-0.25 step should fall back to Off");
    }

    /// Bidirectional sync for indoor anti-blackout modes (HOLD 0.6 / constant:0.3) and read bounce buffer (DARNER_READ_BOUNCE=1).
    #[test]
    fn ambient_modes_and_read_bounce_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("darner-settings.txt");
        let settings = Settings::default();

        let opts_hold = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Hold,
            read_bounce: true,
            ..LaunchOptions::default()
        };
        write_file(&file, &opts_hold, &settings, 8 << 30, FrameGen::Off).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("DARNER_AMBIENT=0.8"));
        assert!(text.contains("DARNER_AMBIENT_HOLD=0.6"));
        assert!(text.contains("DARNER_READ_BOUNCE=1"));

        let mut back = LaunchOptions::default();
        import_file(&file, &mut back).unwrap();
        assert!(back.ambient);
        assert_eq!(back.ambient_mode, AmbientMode::Hold);
        assert!(back.read_bounce);

        let opts_const = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Constant,
            read_bounce: false,
            ..LaunchOptions::default()
        };
        write_file(&file, &opts_const, &settings, 8 << 30, FrameGen::Off).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("DARNER_AMBIENT=constant:0.3"));
        assert!(text.contains("DARNER_AMBIENT_HOLD=\r\n"));

        import_file(&file, &mut back).unwrap();
        assert!(back.ambient);
        assert_eq!(back.ambient_mode, AmbientMode::Constant);
        assert!(!back.read_bounce);
    }
}

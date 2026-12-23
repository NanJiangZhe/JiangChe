//! The settings file: `%LOCALAPPDATA%\JiangChe VI\launcher\settings.toml`. It keeps the game folder,
//! the XG library, the thread count and the Play page's options between runs. A missing or broken
//! file is not an error: the launcher starts with its defaults.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use jiangche_core::run::XgMode;
use serde::{Deserialize, Serialize};

use crate::options::LaunchOptions;
use crate::session::Settings;

/// Settings file schema version. Used for one-time migrations when defaults change.
///
/// 2: `mouse_keyboard` default changed from on to off. The old default hijacked controllers
///    (once the engine receives a keybind file it stops polling XInput), so old `true` must reset once.
/// 3 (v2.0.0): `bvh_stub` defaults on (saves 320+ wasted dispatches/frame without RT, zero recompile);
///    `engine_features` reset to auto (sample-shading flags measured 10 ms/frame slower even on 3090).
/// 4 (v5.0.4): Apple light frosted liquid-glass theme rolled out.
/// 5 (v5.0.4 redesign): one-time migration to Apple Studio light frosted look (`light_mode = true`, `glass_opacity = 0.80`); dark mode still toggleable top-right.
/// 6 (v5.0.5): TKC native action-level keyboard & mouse enabled by default (`tkc_controls = true`, F9 menu in-game; auto-yields to pure gamepad/DualSense).
/// 7 (v5.0.7): 16x anisotropic filtering enabled (`aniso_16 = true`) and excessive sharpening disabled (`sharpen = Off`) by default.
/// 8 (v5.2.1): default back to native VODKA keyboard & mouse (`tkc_controls = false`) so F1 and bindings.ini remapping work out of the box.
pub const SCHEMA: u32 = 8;

/// Default background music volume. 15% keeps startup playback gentle.
fn default_music_volume() -> f32 {
    0.15
}

fn default_true() -> bool {
    true
}

fn default_glass_opacity() -> f32 {
    0.78
}

/// What is written to the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Stored {
    pub game_dir: String,
    pub xg_dll: String,
    /// `real` or `compare`.
    pub xg_mode: String,
    pub jobs: u32,
    pub skip_process_check: bool,
    /// Keep the launcher open after the game started.
    /// Darner data folder (config/saves/logs, `DARNER_HOME`); empty = portable `engine-home`.
    #[serde(default)]
    pub home_dir: String,
    /// Shader cache directory; empty = local default location.
    #[serde(default)]
    pub cache_dir: String,
    /// Custom save/data folder (`LARP_DATA_DIR`); empty = default `<modpack>\data`.
    #[serde(default)]
    pub save_dir: String,
    pub keep_open_after_launch: bool,
    pub always_rewarm: bool,
    /// Launcher background music toggle and volume (missing in older files: default on, 0.15).
    #[serde(default = "default_true")]
    pub music: bool,
    #[serde(default = "default_music_volume")]
    pub music_volume: f32,
    /// Missing in older files: default on (minimize launcher after game starts).
    #[serde(default = "default_true")]
    pub minimize_on_launch: bool,
    /// Load built-in trainer on launch (legacy settings.toml compat; superseded by `trainer_mode`).
    #[serde(default = "default_true")]
    pub mods_enabled: bool,
    /// In-game trainer mode (`ghst` / `world_smith` / `off`).
    #[serde(default)]
    pub trainer_mode: Option<crate::mods::TrainerMode>,
    /// Enable native radio subtitles on launch (default off; requires optional component install).
    #[serde(default)]
    pub subtitles_enabled: bool,
    /// Radio subtitle position (default top-center to avoid covering story subtitles).
    #[serde(default = "default_true")]
    pub subtitles_top: bool,
    /// Bilingual radio subtitles toggle (default on).
    #[serde(default = "default_true")]
    pub subtitles_bilingual: bool,
    /// Experimental DLSS 5 (under Advanced & Troubleshooting, default off).
    #[serde(default)]
    pub dlss5_enabled: bool,
    /// Last seen release announcement version (e.g. `"2.0.0"`).
    #[serde(default)]
    pub seen_release: String,
    /// Ray tracing mode: `true` = full RT, `false` = Path A (no heavy RT shadows) for better FPS (legacy compat).
    #[serde(default)]
    pub full_ray_tracing: bool,
    /// 3-tier RT switch: `0` = Path A, `1` = full RT, `2` = RT fully disabled (`LARP_NO_RT=1`).
    #[serde(default)]
    pub rt_tier: Option<u8>,
    /// Liquid glass opacity (0.45-0.95).
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    /// Liquid glass theme palette index (0-7).
    #[serde(default)]
    pub theme_palette: u8,
    /// Light / dark theme: `true` = Apple light frosted glass, `false` = dark liquid glass.
    #[serde(default = "default_true")]
    pub light_mode: bool,
    /// Automatic CPU/GPU hardware detection and tuning (default on).
    #[serde(default = "default_true")]
    pub auto_hw_opt: bool,
    /// Hardware fingerprint from the last auto-tuning run.
    #[serde(default)]
    pub last_hw_fingerprint: String,
    /// Custom environment variable overrides (one `KEY=VALUE` per line).
    #[serde(default)]
    pub overrides: String,
    pub options: LaunchOptions,
    /// Schema version; 0 means unversioned (legacy file).
    #[serde(default)]
    pub schema: u32,
}

impl Stored {
    pub fn from_settings(settings: &Settings) -> Self {
        Stored {
            game_dir: settings.game_dir.clone(),
            xg_dll: settings.xg_dll.clone(),
            xg_mode: settings.xg_mode.as_str().to_string(),
            jobs: settings.jobs,
            skip_process_check: settings.skip_process_check,
            keep_open_after_launch: settings.keep_open_after_launch,
            home_dir: settings.home_dir.clone(),
            cache_dir: settings.cache_dir.clone(),
            save_dir: settings.save_dir.clone(),
            always_rewarm: settings.always_rewarm,
            music: settings.music,
            music_volume: settings.music_volume,
            minimize_on_launch: settings.minimize_on_launch,
            mods_enabled: settings.trainer_mode != crate::mods::TrainerMode::Off,
            trainer_mode: Some(settings.trainer_mode),
            subtitles_enabled: settings.subtitles_enabled,
            subtitles_top: settings.subtitles_top,
            subtitles_bilingual: settings.subtitles_bilingual,
            dlss5_enabled: settings.dlss5_enabled,
            seen_release: settings.seen_release.clone(),
            full_ray_tracing: settings.rt_tier == 1,
            rt_tier: Some(settings.rt_tier.min(2)),
            glass_opacity: settings.glass_opacity,
            theme_palette: settings.theme_palette,
            light_mode: settings.light_mode,
            auto_hw_opt: settings.auto_hw_opt,
            last_hw_fingerprint: settings.last_hw_fingerprint.clone(),
            overrides: settings.overrides.clone(),
            options: settings.options.clone(),
            schema: SCHEMA,
        }
    }

    /// The settings these values describe.
    pub fn into_settings(self) -> Settings {
        let mut options = self.options;
        if self.schema < 2 {
            // Old `mouse_keyboard = true` was a stale default, not a user choice: reset to gamepad mode.
            options.mouse_keyboard = false;
        }
        if self.schema < 3 {
            // v2.0.0 one-time migration: enable BVH stub (zero-recompile win) and revert forced 16 GB sample-shading flag.
            options.bvh_stub = true;
            if options.engine_features == crate::options::EngineFeatures::On {
                options.engine_features = crate::options::EngineFeatures::Auto;
            }
        }
        if self.schema < 6 {
            // v5.0.5 one-time migration: enable TKC native action-level controls by default (still toggleable under Controls).
            options.tkc_controls = true;
        }
        if self.schema < 7 {
            // v5.0.7 one-time migration: enable 16x anisotropic filtering and disable excessive sharpening by default.
            options.aniso_16 = true;
            options.sharpen = crate::options::Sharpen::Off;
        }
        if self.schema < 8 {
            // One-time migration: default back to native VODKA KBM so F1 & bindings.ini rebinding work.
            options.tkc_controls = false;
        }
        let trainer_mode = self.trainer_mode.unwrap_or(if self.mods_enabled {
            crate::mods::TrainerMode::Ghst
        } else {
            crate::mods::TrainerMode::Off
        });
        let rt_tier = self
            .rt_tier
            .unwrap_or(if self.full_ray_tracing { 1 } else { 0 })
            .min(2);
        let light_mode = if self.schema < 5 {
            true
        } else {
            self.light_mode
        };
        let glass_opacity = if self.schema < 5 {
            0.80
        } else {
            self.glass_opacity.clamp(0.45, 0.95)
        };
        Settings {
            game_dir: self.game_dir,
            xg_dll: self.xg_dll,
            xg_mode: if self.xg_mode == "compare" {
                XgMode::Compare
            } else {
                XgMode::Real
            },
            jobs: self.jobs,
            skip_process_check: self.skip_process_check,
            keep_open_after_launch: self.keep_open_after_launch,
            home_dir: self.home_dir,
            cache_dir: self.cache_dir,
            save_dir: self.save_dir,
            always_rewarm: self.always_rewarm,
            music: self.music,
            music_volume: self.music_volume,
            minimize_on_launch: self.minimize_on_launch,
            trainer_mode,
            mods_enabled: trainer_mode != crate::mods::TrainerMode::Off,
            subtitles_enabled: self.subtitles_enabled,
            subtitles_top: self.subtitles_top,
            subtitles_bilingual: self.subtitles_bilingual,
            dlss5_enabled: self.dlss5_enabled,
            seen_release: self.seen_release,
            full_ray_tracing: rt_tier == 1,
            rt_tier,
            glass_opacity,
            theme_palette: self.theme_palette,
            light_mode,
            auto_hw_opt: self.auto_hw_opt,
            last_hw_fingerprint: self.last_hw_fingerprint,
            overrides: self.overrides,
            options,
            ..Settings::default()
        }
    }
}

/// Where the file lives, given `%LOCALAPPDATA%`.
pub fn path_in(local_app_data: Option<&OsStr>) -> Option<PathBuf> {
    local_app_data.filter(|v| !v.is_empty()).map(|root| {
        PathBuf::from(root)
            .join("JiangChe VI")
            .join("launcher")
            .join("settings.toml")
    })
}

/// Legacy path (`%LOCALAPPDATA%\AnyXboxX\launcher\settings.toml`) for seamless one-time migration.
pub fn legacy_path_in(local_app_data: Option<&OsStr>) -> Option<PathBuf> {
    local_app_data.filter(|v| !v.is_empty()).map(|root| {
        PathBuf::from(root)
            .join("AnyXboxX")
            .join("launcher")
            .join("settings.toml")
    })
}

/// Migrates `%LOCALAPPDATA%\AnyXboxX\launcher\{settings.toml,warm-state.txt}` into
/// `%LOCALAPPDATA%\JiangChe VI\launcher\` once when the new file does not exist yet.
pub fn migrate_legacy_in(local_app_data: Option<&OsStr>) {
    let Some(root) = local_app_data.filter(|v| !v.is_empty()) else {
        return;
    };
    let old_dir = PathBuf::from(root).join("AnyXboxX").join("launcher");
    let new_dir = PathBuf::from(root).join("JiangChe VI").join("launcher");
    for name in ["settings.toml", "warm-state.txt", "manifest-cache.toml"] {
        let src = old_dir.join(name);
        let dst = new_dir.join(name);
        if !dst.is_file() && src.is_file() {
            let _ = std::fs::create_dir_all(&new_dir);
            let _ = std::fs::copy(&src, &dst);
        }
    }
}

pub fn current_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA");
    migrate_legacy_in(local.as_deref());
    path_in(local.as_deref())
}

/// Reads the file; `None` when it is missing or cannot be read as settings.
pub fn load(path: &Path) -> Option<Stored> {
    let text = std::fs::read_to_string(path).ok()?;
    toml::from_str(&text).ok()
}

/// Writes the file, creating its folder.
pub fn save(path: &Path, stored: &Stored) -> Result<(), String> {
    let text = toml::to_string_pretty(stored).map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{Keyboard, Preset, Resolution, WindowMode};

    fn sample() -> Settings {
        Settings {
            game_dir: "D:\\Game".to_string(),
            xg_dll: "D:\\xg_xs.dll".to_string(),
            xg_mode: XgMode::Compare,
            jobs: 6,
            skip_process_check: true,
            keep_open_after_launch: true,
            always_rewarm: true,
            options: LaunchOptions {
                preset: Preset::Quality,
                resolution: Resolution::P1080,
                window: WindowMode::Borderless,
                keyboard: Keyboard::Azerty,
                warm_first: true,
                ..LaunchOptions::default()
            },
            ..Settings::default()
        }
    }

    #[test]
    fn settings_survive_a_save_and_a_load() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("a").join("b").join("settings.toml");
        let stored = Stored::from_settings(&sample());
        save(&path, &stored).expect("save");
        let back = load(&path).expect("load");
        assert_eq!(back, stored);
        let settings = back.into_settings();
        assert_eq!(settings.game_dir, "D:\\Game");
        assert_eq!(settings.xg_mode, XgMode::Compare);
        assert_eq!(settings.options.keyboard, Keyboard::Azerty);
        assert!(settings.options.warm_first);
    }

    #[test]
    fn a_missing_or_broken_file_gives_none() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(load(&dir.path().join("nope.toml")).is_none());
        let broken = dir.path().join("broken.toml");
        std::fs::write(&broken, "game_dir = [").expect("write");
        assert!(load(&broken).is_none());
    }

    #[test]
    fn a_partial_file_fills_the_rest_with_defaults() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("partial.toml");
        std::fs::write(
            &path,
            "game_dir = \"E:\\\\G\"\n[options]\nkeyboard = \"qwertz\"\n",
        )
        .expect("write");
        let settings = load(&path).expect("load").into_settings();
        assert_eq!(settings.game_dir, "E:\\G");
        assert_eq!(settings.options.keyboard, Keyboard::Qwertz);
        assert_eq!(settings.options.preset, Preset::Auto);
        assert_eq!(settings.xg_mode, XgMode::Real);
    }

    /// Background music defaults to 15% (gentle on startup). User-adjusted volume must never be overwritten.
    #[test]
    fn the_music_default_is_quiet_but_a_chosen_volume_stays() {
        assert!((Settings::default().music_volume - 0.15).abs() < 1e-6);

        let dir = tempfile::tempdir().expect("temp dir");
        let old = dir.path().join("old.toml");
        std::fs::write(&old, "game_dir = \"E:\\\\G\"\n").expect("write");
        let settings = load(&old).expect("load").into_settings();
        assert!((settings.music_volume - 0.15).abs() < 1e-6, "legacy file without volume uses quiet default");
        assert!(settings.music, "legacy file without toggle defaults to on");

        let mut chosen = sample();
        chosen.music_volume = 0.8;
        let path = dir.path().join("chosen.toml");
        save(&path, &Stored::from_settings(&chosen)).expect("save");
        let settings = load(&path).expect("load").into_settings();
        assert!((settings.music_volume - 0.8).abs() < 1e-6, "user-chosen volume must be preserved");
    }

    /// Old default `mouse_keyboard = true` hijacked controllers. Legacy files without schema reset it to gamepad mode;
    /// choices saved at schema >= 2 are preserved.
    #[test]
    fn an_old_file_gets_the_gamepad_default_back_once() {
        let dir = tempfile::tempdir().expect("temp dir");
        let old = dir.path().join("old.toml");
        std::fs::write(
            &old,
            "game_dir = \"E:\\\\G\"\n[options]\nmouse_keyboard = true\n",
        )
        .expect("write");
        let settings = load(&old).expect("load").into_settings();
        assert!(!settings.options.mouse_keyboard, "old default should not be treated as user choice");

        // User's own selection in a newer file must be preserved.
        let mut chosen = sample();
        chosen.options.mouse_keyboard = true;
        let path = dir.path().join("chosen.toml");
        save(&path, &Stored::from_settings(&chosen)).expect("save");
        let settings = load(&path).expect("load").into_settings();
        assert!(settings.options.mouse_keyboard);
    }

    #[test]
    fn the_path_is_under_local_app_data() {
        let path = path_in(Some(OsStr::new("C:\\L"))).expect("path");
        assert!(
            path.ends_with("JiangChe VI/launcher/settings.toml")
                || path.ends_with("JiangChe VI\\launcher\\settings.toml")
        );
        assert_eq!(path_in(None), None);
        assert_eq!(path_in(Some(OsStr::new(""))), None);
    }

    #[test]
    fn legacy_anyxboxx_settings_migrate_once() {
        let root = tempfile::tempdir().expect("temp dir");
        let old = legacy_path_in(Some(root.path().as_os_str())).expect("old");
        let new = path_in(Some(root.path().as_os_str())).expect("new");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "game_dir = \"E:\\\\Game\"\n").unwrap();
        migrate_legacy_in(Some(root.path().as_os_str()));
        assert!(new.is_file());
        let loaded = load(&new).expect("migrated").into_settings();
        assert_eq!(loaded.game_dir, "E:\\Game");
    }
}

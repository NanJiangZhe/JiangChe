//! The settings file: `%LOCALAPPDATA%\JiangChe VI\launcher\settings.toml`. It keeps the game folder,
//! the XG library, the thread count and the Play page's options between runs. A missing or broken
//! file is not an error: the launcher starts with its defaults.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use jiangche_core::run::XgMode;
use serde::{Deserialize, Serialize};

use crate::options::LaunchOptions;
use crate::session::Settings;

/// 设置文件的版本。改动默认值时靠它做一次性迁移。
///
/// 2：`mouse_keyboard` 的默认值从「开」改成「关」。旧默认把所有人的手柄吃掉了（引擎只要拿到
/// 键位文件就不再问 XInput），所以旧文件里那个 `true` 不能当成玩家的选择，要重置一次。
/// 3（v2.0.0）：`bvh_stub` 默认改开（不开光追时省 320+ 无效派发/帧，零重译）；
/// `engine_features` 重置回自动（Darner 实测采样标记在 3090 上也慢 10 ms/帧）。
/// 4（v5.0.4）：Apple 浅色磨砂液态玻璃主题全面上线。
/// 5（v5.0.4 重构版）：一次性迁移至全新 Apple Studio 浅色磨砂视觉体系（`light_mode = true`，`glass_opacity = 0.80`），之后仍可在右上角自由切换暗黑。
/// 6（v5.0.5）：默认启用汉化版 TKC 原生动作级键鼠（`tkc_controls = true`，游戏内 F9 呼出菜单；纯手柄/DualSense 自动互斥，自动模式支持键鼠手柄共生）。
/// 7（v5.0.7）：默认开启 LMB 同款 16× 各向异性过滤（`aniso_16 = true`）并关闭过高锐化（`sharpen = Off`），兼顾高级质感与零闪烁。
pub const SCHEMA: u32 = 7;

/// 背景音乐的默认音量。15%：开机自动响起时柔和不吵耳。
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
    /// Darner 数据文件夹（配置/存档/日志，`DARNER_HOME`）；空 = 便携目录 `engine-home`。
    #[serde(default)]
    pub home_dir: String,
    /// 着色器缓存目录；空 = 本机默认位置。
    #[serde(default)]
    pub cache_dir: String,
    /// 自定义存档/数据文件夹（`LARP_DATA_DIR`）；空 = 默认 `<整合包>\data`。
    #[serde(default)]
    pub save_dir: String,
    pub keep_open_after_launch: bool,
    pub always_rewarm: bool,
    /// 启动器背景音乐与音量（老文件没有：默认开、0.20）。
    #[serde(default = "default_true")]
    pub music: bool,
    #[serde(default = "default_music_volume")]
    pub music_volume: f32,
    /// 老文件没有这一项：默认开着（启动游戏后缩起来）。
    #[serde(default = "default_true")]
    pub minimize_on_launch: bool,
    /// 启动时加载内置修改器（兼容旧版 settings.toml；新版以 `trainer_mode` 为准）。
    #[serde(default = "default_true")]
    pub mods_enabled: bool,
    /// 游戏内修改器单选模式（`ghst` / `world_smith` / `off`）。
    #[serde(default)]
    pub trainer_mode: Option<crate::mods::TrainerMode>,
    /// 启动游戏时开启原生电台字幕（默认关，需先安装可选组件）。
    #[serde(default)]
    pub subtitles_enabled: bool,
    /// 电台字幕显示位置（默认顶部居中，不挡剧情字幕）。
    #[serde(default = "default_true")]
    pub subtitles_top: bool,
    /// 电台字幕双语显示（默认中英双语）。
    #[serde(default = "default_true")]
    pub subtitles_bilingual: bool,
    /// 实验性 DLSS 5（藏在「进阶与排错」，默认关）。
    #[serde(default)]
    pub dlss5_enabled: bool,
    /// 已看过的版本更新公告（如 `"2.0.0"`）。
    #[serde(default)]
    pub seen_release: String,
    /// 光线追踪模式：`true` = 完整光追，`false` = 路线A去重度光追阴影提帧（兼容旧配置）。
    #[serde(default)]
    pub full_ray_tracing: bool,
    /// 3 档光追开关：`0` = 路线A，`1` = 完整光追，`2` = 彻底关闭全部光追（`LARP_NO_RT=1`）。
    #[serde(default)]
    pub rt_tier: Option<u8>,
    /// 液态玻璃透明度（0.45–0.95）。
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    /// 琉璃液态玻璃主题色序号（0–7）。
    #[serde(default)]
    pub theme_palette: u8,
    /// 亮白 / 暗黑主题：`true` = Apple 浅色磨砂液态玻璃，`false` = 暗黑液态玻璃。
    #[serde(default = "default_true")]
    pub light_mode: bool,
    /// CPU/GPU 硬件检测自动调优开关（默认开）。
    #[serde(default = "default_true")]
    pub auto_hw_opt: bool,
    /// 上次自动调优时的硬件指纹。
    #[serde(default)]
    pub last_hw_fingerprint: String,
    /// 自定义环境变量覆盖（每行 `KEY=VALUE`）。
    #[serde(default)]
    pub overrides: String,
    pub options: LaunchOptions,
    /// 版本号；0 表示没写过（老文件）。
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
            // 老文件的 `mouse_keyboard = true` 是旧默认，不是玩家的选择：重置成手柄模式。
            options.mouse_keyboard = false;
        }
        if self.schema < 3 {
            // v2.0.0 一次性迁移：开启跳过无用光追构建（零重译纯收益），并撤回老版 16 GB 强开采样标记。
            options.bvh_stub = true;
            if options.engine_features == crate::options::EngineFeatures::On {
                options.engine_features = crate::options::EngineFeatures::Auto;
            }
        }
        if self.schema < 6 {
            // v5.0.5 一次性迁移：默认开启汉化版 TKC 原生动作级键鼠（之后玩家仍可在「操控与键鼠」随时自由开关）。
            options.tkc_controls = true;
        }
        if self.schema < 7 {
            // v5.0.7 一次性迁移：默认开启 16× 各向异性过滤并关闭过高锐化（配合头发阴影补丁与 VRS/体积雾优化）。
            options.aniso_16 = true;
            options.sharpen = crate::options::Sharpen::Off;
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

    /// 背景音乐默认 15%（开机自动响时柔和不吵耳）。玩家自己拖过的音量必须留住，不能被新默认盖掉。
    #[test]
    fn the_music_default_is_quiet_but_a_chosen_volume_stays() {
        assert!((Settings::default().music_volume - 0.15).abs() < 1e-6);

        let dir = tempfile::tempdir().expect("temp dir");
        let old = dir.path().join("old.toml");
        std::fs::write(&old, "game_dir = \"E:\\\\G\"\n").expect("write");
        let settings = load(&old).expect("load").into_settings();
        assert!((settings.music_volume - 0.15).abs() < 1e-6, "老文件没写音量：用新的安静默认");
        assert!(settings.music, "老文件没写开关：仍然默认开");

        let mut chosen = sample();
        chosen.music_volume = 0.8;
        let path = dir.path().join("chosen.toml");
        save(&path, &Stored::from_settings(&chosen)).expect("save");
        let settings = load(&path).expect("load").into_settings();
        assert!((settings.music_volume - 0.8).abs() < 1e-6, "玩家自己拖的音量不能被重置");
    }

    /// 旧默认 `mouse_keyboard = true` 把所有人的手柄都吃掉了。老文件没写 schema，
    /// 读到就把这个开关重置成手柄模式；玩家之后自己改的（schema = 2）要保住。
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
        assert!(!settings.options.mouse_keyboard, "老默认不该当成玩家的选择");

        // 玩家自己选的（新文件）必须留住。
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

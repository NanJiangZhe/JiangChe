//! 游戏内修改器（GHST 修改器 中文版，larp 适配版）：管理随包的 `mods\` 目录、
//! `ghst-trainer.dll` / `ghst-trainer.ini` 配置读写与旧版 VIper 残留清理。
//!
//! GHST 修改器（基于 ghstace/ghst-trainer，GPL-3.0 协议）由 larp 引擎原生 `mods\`
//! 加载器在启动时直接加载：
//! - 随包放在 `<启动器目录>\mods\ghst-trainer.dll` 与 `ghst-trainer.ini`，整包可随身携带；
//! - 不改写游戏原版 `game_scarlett_master.exe`，不走外部远程线程注入；
//! - 不依赖 WebView2，进游戏按 `F4` 打开/关闭中文菜单，支持键鼠与手柄操作；
//! - 关闭启动器总开关时通过 `DARNER_MODS_ENABLED=0` -> `LARP_NO_MODS=1` 实现纯净启动。

use std::path::{Path, PathBuf};

/// 软件目录下存放 larp 模组与修改器的文件夹名（`larp.exe` 原生自动扫描 `<larp-root>\mods`）。
pub const MODS_DIR: &str = "mods";
/// GHST 修改器主模块文件名（位于 `mods\`）。
pub const TRAINER_DLL: &str = "ghst-trainer.dll";
/// Menyoo DX12 代理文件名（位于 `bin\`，与 `bin\menyooStuff\` 配套）。
pub const MENYOO_DLL: &str = "dxgi.dll";
/// GHST 修改器配置文件名。
pub const TRAINER_INI: &str = "ghst-trainer.ini";
/// GHST 修改器运行日志文件名。
pub const TRAINER_LOG: &str = "ghst-trainer.log";
/// 默认呼出热键。
pub const DEFAULT_HOTKEY: &str = "F4";
/// 旧版 VIper 在游戏目录留下的 120 MB 副本文件名（用于提示与一键清理）。
pub const LEGACY_VIPER_EXE: &str = "game_scarlett_master.viper";

/// 游戏内修改器加载模式（默认仅启用 GHST 保证零冲突）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(from = "TrainerModeWire", rename_all = "snake_case")]
pub enum TrainerMode {
    /// 仅加载 GHST 汉化修改器（F4 呼出，默认推荐）。
    #[default]
    Ghst,
    /// 仅加载 Menyoo DX12 中文修改器（Insert 呼出，通过 `bin\dxgi.dll` 代理，与 GHST 严格互斥）。
    Menyoo,
    /// 全部关闭（纯净启动，向引擎传递 `LARP_NO_MODS=1`）。
    Off,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum TrainerModeWire {
    Ghst,
    WorldSmith,
    Menyoo,
    Both,
    Off,
}

impl From<TrainerModeWire> for TrainerMode {
    fn from(wire: TrainerModeWire) -> Self {
        match wire {
            TrainerModeWire::Ghst | TrainerModeWire::WorldSmith | TrainerModeWire::Both => {
                TrainerMode::Ghst
            }
            TrainerModeWire::Menyoo => TrainerMode::Menyoo,
            TrainerModeWire::Off => TrainerMode::Off,
        }
    }
}

impl TrainerMode {
    pub fn label(self) -> &'static str {
        match self {
            TrainerMode::Ghst => "仅 GHST（F4 · 默认推荐）",
            TrainerMode::Menyoo => "仅 Menyoo DX12（Insert · 中文）",
            TrainerMode::Off => "全部关闭（纯净启动）",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            TrainerMode::Ghst => "F4",
            TrainerMode::Menyoo => "Insert",
            TrainerMode::Off => "未启用",
        }
    }
}

/// 修改器目录完整性检查结果（同时识别已启用 `.dll` 与已禁用 `.dll.disabled`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InstallCheck {
    pub dll: bool,
    pub menyoo: bool,
    pub ini: bool,
}

impl InstallCheck {
    pub fn ready(self) -> bool {
        self.dll
    }

    pub fn ready_for(self, mode: TrainerMode) -> bool {
        match mode {
            TrainerMode::Ghst => self.dll,
            TrainerMode::Menyoo => self.menyoo,
            TrainerMode::Off => true,
        }
    }
}

fn has_dll_or_disabled(base: &Path, name: &str) -> bool {
    base.join(name).is_file() || base.join(format!("{name}.disabled")).is_file()
}

fn set_dll_active(base: &Path, name: &str, active: bool) -> Result<(), String> {
    let on = base.join(name);
    let off = base.join(format!("{name}.disabled"));
    if active {
        if !on.is_file() && off.is_file() {
            std::fs::rename(&off, &on)
                .map_err(|e| format!("启用 {name} 失败：{e}"))?;
        } else if on.is_file() && off.is_file() {
            let _ = std::fs::remove_file(&off);
        }
    } else if on.is_file() {
        if off.is_file() {
            let _ = std::fs::remove_file(&off);
        }
        std::fs::rename(&on, &off)
            .map_err(|e| format!("禁用 {name} 失败：{e}"))?;
    }
    Ok(())
}

/// 判断 `bin\dxgi.dll` 是否为整合包内置的 Menyoo DX12 代理，避免误伤玩家自己放的第三方 `dxgi.dll`。
fn is_menyoo_dxgi(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    bytes.windows(6).any(|w| w.eq_ignore_ascii_case(b"Menyoo"))
}

/// 同步 `mods\` 与 `bin\` 下的修改器 DLL 状态，确保单选模式下同一时刻仅加载所选修改器，
/// 未选中的自动重命名为 `.disabled`（仅禁用内置 Menyoo 的 `bin\dxgi.dll`，绝不误伤第三方 `dxgi.dll`）。
pub fn sync_trainer_files(root: &Path, mode: TrainerMode) -> Result<(), String> {
    let base = mods_dir(root);
    let bin = root.join("bin");
    let disable_menyoo_if_ours = |bin: &Path| -> Result<(), String> {
        let p = bin.join(MENYOO_DLL);
        if p.is_file() && is_menyoo_dxgi(&p) {
            set_dll_active(bin, MENYOO_DLL, false)?;
        }
        Ok(())
    };
    match mode {
        TrainerMode::Ghst => {
            if bin.is_dir() {
                disable_menyoo_if_ours(&bin)?;
            }
            if base.is_dir() {
                let _ = set_dll_active(&base, "worldsmith.dll", false);
                set_dll_active(&base, TRAINER_DLL, true)?;
            }
        }
        TrainerMode::Menyoo => {
            if base.is_dir() {
                set_dll_active(&base, TRAINER_DLL, false)?;
                let _ = set_dll_active(&base, "worldsmith.dll", false);
            }
            if bin.is_dir() {
                set_dll_active(&bin, MENYOO_DLL, true)?;
            }
        }
        TrainerMode::Off => {
            if bin.is_dir() {
                disable_menyoo_if_ours(&bin)?;
            }
            if base.is_dir() {
                set_dll_active(&base, TRAINER_DLL, false)?;
                let _ = set_dll_active(&base, "worldsmith.dll", false);
            }
        }
    }
    Ok(())
}

/// 软件目录里的 `mods\`（存放 `ghst-trainer.dll`、`ghst-trainer.ini` 等）。
pub fn mods_dir(root: &Path) -> PathBuf {
    root.join(MODS_DIR)
}

/// 检查 `mods\` 与 `bin\` 下的修改器核心文件是否齐全。
pub fn install_check(root: &Path) -> InstallCheck {
    let base = mods_dir(root);
    let bin = root.join("bin");
    InstallCheck {
        dll: has_dll_or_disabled(&base, TRAINER_DLL),
        menyoo: has_dll_or_disabled(&bin, MENYOO_DLL)
            && bin.join("menyooStuff").join("rvas.json").is_file(),
        ini: base.join(TRAINER_INI).is_file(),
    }
}

/// 传给启动判定使用的修改器检查；当前选择的修改器文件齐全时返回 `true`。
pub fn active_trainer_ready(root: &Path, mode: TrainerMode) -> bool {
    let base = mods_dir(root);
    let bin = root.join("bin");
    match mode {
        TrainerMode::Ghst => base.join(TRAINER_DLL).is_file(),
        TrainerMode::Menyoo => bin.join(MENYOO_DLL).is_file(),
        TrainerMode::Off => false,
    }
}

/// 兼容旧调用：检查 `ghst-trainer.dll` 是否存在。
#[allow(dead_code)]
pub fn trainer_dll(root: &Path) -> Option<PathBuf> {
    let path = mods_dir(root).join(TRAINER_DLL);
    path.is_file().then_some(path)
}

/// 配置文件路径：`mods\ghst-trainer.ini`。
pub fn config_path(root: &Path) -> PathBuf {
    mods_dir(root).join(TRAINER_INI)
}

/// 运行日志路径：`mods\ghst-trainer.log`。
pub fn log_path(root: &Path) -> PathBuf {
    mods_dir(root).join(TRAINER_LOG)
}

/// 读取 `ghst-trainer.ini` 中指定 `[section]` 下的布尔键（支持 `yes`/`true`/`1`/`on`）。
fn read_ini_bool(path: &Path, section: &str, key: &str, default: bool) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return default;
    };
    let mut current_section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        if current_section == section
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            let val = v.trim().to_ascii_lowercase();
            return matches!(val.as_str(), "yes" | "true" | "1" | "on");
        }
    }
    default
}

/// 将指定 `[section]` 下的 `key = yes/off` 写回 `ghst-trainer.ini`（无 BOM UTF-8），保留其他所有行与注释。
fn write_ini_bool(path: &Path, section: &str, key: &str, enabled: bool) -> Result<(), String> {
    let value = if enabled { "yes" } else { "off" };
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = if existing.is_empty() {
        Vec::new()
    } else {
        existing.lines().map(str::to_owned).collect()
    };

    let mut current_section = String::new();
    let mut section_line: Option<usize> = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if current_section == section {
                section_line = Some(idx);
            }
            continue;
        }
        if current_section == section
            && !trimmed.starts_with('#')
            && !trimmed.starts_with(';')
            && let Some((k, _)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            *line = format!("{key} = {value}");
            replaced = true;
            break;
        }
    }

    if !replaced {
        if let Some(sec_idx) = section_line {
            lines.insert(sec_idx + 1, format!("{key} = {value}"));
        } else {
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(format!("{key} = {value}"));
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}：{e}", parent.display()))?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(path, out).map_err(|e| format!("{}：{e}", path.display()))
}

/// 读取金额功能开关（`[risky] money = yes/off`）。
pub fn load_money_enabled(root: &Path) -> bool {
    read_ini_bool(&config_path(root), "risky", "money", true)
}

/// 写回金额功能开关到 `mods\ghst-trainer.ini`。
pub fn save_money_enabled(root: &Path, enabled: bool) -> Result<(), String> {
    write_ini_bool(&config_path(root), "risky", "money", enabled)
}

/// 读取任务补丁开关（`[trainer] mission_patches = yes/off`）。
pub fn load_mission_patches(root: &Path) -> bool {
    read_ini_bool(&config_path(root), "trainer", "mission_patches", true)
}

/// 写回任务补丁开关到 `mods\ghst-trainer.ini`。
pub fn save_mission_patches(root: &Path, enabled: bool) -> Result<(), String> {
    write_ini_bool(&config_path(root), "trainer", "mission_patches", enabled)
}

/// 检测游戏目录是否残留旧版 VIper 生成的 `game_scarlett_master.viper`（约 120 MB）。
pub fn legacy_viper_file(game_dir: &Path) -> Option<(PathBuf, u64)> {
    let path = game_dir.join(LEGACY_VIPER_EXE);
    let meta = path.metadata().ok()?;
    meta.is_file().then_some((path, meta.len()))
}

/// 删除游戏目录里残留的旧版 `game_scarlett_master.viper`，返回释放的字节数。
pub fn remove_legacy_viper(game_dir: &Path) -> Result<u64, String> {
    let Some((path, size)) = legacy_viper_file(game_dir) else {
        return Ok(0);
    };
    std::fs::remove_file(&path).map_err(|e| format!("{}：{e}", path.display()))?;
    Ok(size)
}

/// 界面上「修改器」页的状态缓存。
/// `mods\` 目录中扫描到的单个 DLL 模组条目（含自定义模组与内置修改器/联机模块）。
#[derive(Debug, Clone)]
pub struct CustomModEntry {
    /// 规范文件名（不含 `.disabled` 后缀，例如 `my-mod.dll`）。
    pub name: String,
    /// 磁盘实际路径（`mods\foo.dll` 或 `mods\foo.dll.disabled`）。
    pub path: PathBuf,
    pub enabled: bool,
    pub size: u64,
    /// 是否由启动器「修改器/联机」专页托管的内置模块。
    pub builtin: bool,
}

fn is_builtin_mod(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "ghst-trainer.dll"
            | "jc-coop.dll"
            | "vicehook.dll"
            | "neteaseradio.asi"
    )
}

/// 扫描 `mods\` 下的全部 `.dll` / `.asi` 及其 `.disabled` 模组文件。
pub fn scan_custom_mods(root: &Path) -> Vec<CustomModEntry> {
    let dir = mods_dir(root);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = fname.to_ascii_lowercase();
        let (name, enabled) = if lower.ends_with(".dll") || lower.ends_with(".asi") {
            (fname.to_string(), true)
        } else if lower.ends_with(".dll.disabled") || lower.ends_with(".asi.disabled") {
            (fname[..fname.len() - ".disabled".len()].to_string(), false)
        } else {
            continue;
        };
        let builtin = is_builtin_mod(&name);
        out.push(CustomModEntry {
            name,
            path,
            enabled,
            size: meta.len(),
            builtin,
        });
    }
    out.sort_by(|a, b| {
        a.builtin
            .cmp(&b.builtin)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out
}

/// `mods\` 或 `bin\mods\` 目录中是否存在至少一个已启用的第三方自定义 `.dll`/`.asi`、ViceHook 或网易云车载电台。
pub fn has_enabled_custom_mods(root: &Path) -> bool {
    if netease_radio_enabled(root)
        || scan_custom_mods(root)
            .iter()
            .any(|m| !m.builtin && m.enabled)
    {
        return true;
    }
    // 同时检查 bin\mods\（部分第三方修改器教程要求放引擎同级 mods\），防止启动器误发 LARP_NO_MODS=1 拦截。
    let bin_mods = root.join("bin").join(MODS_DIR);
    if let Ok(entries) = std::fs::read_dir(&bin_mods) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(ext) = path.extension().and_then(|e| e.to_str())
                && (ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"))
            {
                return true;
            }
        }
    }
    false
}

// ─────────────────────────── 网易云车载电台（NetEaseRadio） ───────────────────────────

pub fn netease_radio_dir(root: &Path) -> PathBuf {
    mods_dir(root).join("NetEaseRadio")
}

pub fn netease_radio_present(root: &Path) -> bool {
    let m = mods_dir(root);
    m.join("NetEaseRadio.asi").is_file() || m.join("NetEaseRadio.asi.disabled").is_file()
}

pub fn netease_radio_enabled(root: &Path) -> bool {
    mods_dir(root).join("NetEaseRadio.asi").is_file()
}

pub fn netease_radio_vicehook_ready(root: &Path) -> bool {
    let m = mods_dir(root);
    m.join("ViceHook.dll").is_file() || m.join("ViceHook.dll.disabled").is_file()
}

pub fn netease_radio_logged_in(root: &Path) -> bool {
    let cookie = netease_radio_dir(root).join("cookie.txt");
    std::fs::read_to_string(&cookie)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
}

pub fn set_netease_radio_enabled(root: &Path, enabled: bool) -> Result<(), String> {
    let m = mods_dir(root);
    let active = m.join("NetEaseRadio.asi");
    let disabled = m.join("NetEaseRadio.asi.disabled");
    let vh_active = m.join("ViceHook.dll");
    let vh_disabled = m.join("ViceHook.dll.disabled");
    if enabled {
        if !vh_active.is_file() && vh_disabled.is_file() {
            std::fs::rename(&vh_disabled, &vh_active)
                .map_err(|e| format!("启用 ViceHook.dll 失败：{e}"))?;
        }
        if !active.is_file() && disabled.is_file() {
            std::fs::rename(&disabled, &active)
                .map_err(|e| format!("启用 NetEaseRadio.asi 失败：{e}"))?;
        }
    } else if active.is_file() {
        if disabled.is_file() {
            let _ = std::fs::remove_file(&disabled);
        }
        std::fs::rename(&active, &disabled)
            .map_err(|e| format!("停用 NetEaseRadio.asi 失败：{e}"))?;
    }
    Ok(())
}

pub fn launch_netease_web_console(root: &Path) -> Result<(), String> {
    let dir = netease_radio_dir(root);
    let exe = dir.join("NetEaseRadioWeb.exe");
    if !exe.is_file() {
        return Err(format!("未找到扫码控制台程序：{}", exe.display()));
    }
    std::process::Command::new(&exe)
        .current_dir(&dir)
        .spawn()
        .map_err(|e| format!("启动网易云网页控制台失败：{e}"))?;
    Ok(())
}

pub fn clear_netease_cookie(root: &Path) -> Result<(), String> {
    let cookie = netease_radio_dir(root).join("cookie.txt");
    if cookie.is_file() {
        std::fs::remove_file(&cookie).map_err(|e| format!("删除 cookie.txt 失败：{e}"))?;
    }
    Ok(())
}

/// 读取 `mods\NetEaseRadio\config.ini` 的 `(quality: 0..=2, pause_on_exit: bool)`。
pub fn read_netease_config(root: &Path) -> (u8, bool) {
    let cfg = netease_radio_dir(root).join("config.ini");
    let Ok(text) = std::fs::read_to_string(&cfg) else {
        return (1, true);
    };
    let mut quality = 1u8;
    let mut pause_on_exit = true;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "quality" => {
                    if let Ok(q) = v.trim().parse::<u8>() {
                        quality = q.min(2);
                    }
                }
                "pause_on_exit" => {
                    pause_on_exit = v.trim() != "0";
                }
                _ => {}
            }
        }
    }
    (quality, pause_on_exit)
}

/// 写回 `quality` 与 `pause_on_exit` 到 `mods\NetEaseRadio\config.ini`（完整保留其他键）。
pub fn write_netease_config(root: &Path, quality: u8, pause_on_exit: bool) -> Result<(), String> {
    let dir = netease_radio_dir(root);
    let _ = std::fs::create_dir_all(&dir);
    let cfg = dir.join("config.ini");
    let existing = std::fs::read_to_string(&cfg).unwrap_or_else(|_| {
        "[netease_radio]\nenabled=1\ntrigger_mode=0\nplay_mode=0\nquality=1\nvolume=70\npause_on_exit=1\npad_mode=1\ncard_mode=1\ncard_pos=0\ncard_nudge_x=0\ncard_nudge_y=0\ncard_size=100\nweb_port=16380\nlast_playlist_id=daily\n".to_string()
    });
    let mut out = Vec::new();
    let mut saw_q = false;
    let mut saw_p = false;
    for line in existing.lines() {
        let t = line.trim();
        if t.starts_with("quality=") {
            out.push(format!("quality={}", quality.min(2)));
            saw_q = true;
        } else if t.starts_with("pause_on_exit=") {
            out.push(format!("pause_on_exit={}", if pause_on_exit { 1 } else { 0 }));
            saw_p = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !saw_q {
        out.push(format!("quality={}", quality.min(2)));
    }
    if !saw_p {
        out.push(format!("pause_on_exit={}", if pause_on_exit { 1 } else { 0 }));
    }
    std::fs::write(&cfg, out.join("\r\n") + "\r\n")
        .map_err(|e| format!("写入 NetEaseRadio config.ini 失败：{e}"))
}

pub struct ModsState {
    pub check: InstallCheck,
    pub money_enabled: bool,
    pub mission_patches: bool,
    pub root: Option<PathBuf>,
    pub game_dir: Option<PathBuf>,
    pub legacy_viper: Option<(PathBuf, u64)>,
    pub custom_mods: Vec<CustomModEntry>,
    import_rx: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    pub status: Option<(String, bool)>,
    refreshed: Option<std::time::Instant>,
}

impl Default for ModsState {
    fn default() -> Self {
        ModsState {
            check: InstallCheck::default(),
            money_enabled: true,
            mission_patches: true,
            root: None,
            game_dir: None,
            legacy_viper: None,
            custom_mods: Vec::new(),
            import_rx: None,
            status: None,
            refreshed: None,
        }
    }
}

impl ModsState {
    /// 重新扫描 `mods\` 目录、配置与旧版 VIper 残留。
    pub fn refresh(&mut self, game_dir: Option<&Path>, root: Option<&Path>) {
        self.root = root.map(Path::to_path_buf);
        self.game_dir = game_dir.map(Path::to_path_buf);
        if let Some(root) = root {
            self.check = install_check(root);
            self.money_enabled = load_money_enabled(root);
            self.mission_patches = load_mission_patches(root);
            self.custom_mods = scan_custom_mods(root);
        } else {
            self.check = InstallCheck::default();
            self.money_enabled = true;
            self.mission_patches = true;
            self.custom_mods.clear();
        }
        self.legacy_viper = game_dir.and_then(legacy_viper_file);
        self.refreshed = Some(std::time::Instant::now());
    }

    /// 轮询异步文件选择对话框，若用户选定了 `.dll` 则自动复制到 `mods\`。
    pub fn poll_import(&mut self) {
        let picked = match self.import_rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(files)) => {
                self.import_rx = None;
                Some(files)
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.import_rx = None;
                None
            }
            _ => None,
        };
        if let Some(files) = picked
            && !files.is_empty()
        {
            self.import_custom_mods(&files);
        }
    }

    /// 打开原生文件选择对话框，支持一次多选导入 `.zip` 模组包、`.dll`、`.asi` 与配套 `.ini`。
    pub fn open_import_dialog(&mut self) {
        if self.import_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .set_title("一键导入 Mod（支持 .zip 压缩包 / .dll / .asi，可多选）")
                .add_filter("Mod 文件与压缩包 (*.zip;*.dll;*.asi;*.ini)", &["zip", "dll", "asi", "ini"])
                .add_filter("所有文件 (*.*)", &["*"])
                .pick_files()
                .unwrap_or_default();
            let _ = tx.send(files);
        });
    }

    /// 打开文件夹选择对话框，一键整套导入已解压的 Mod 目录（含 .dll/.asi 与配套配置/子目录）。
    pub fn open_import_folder_dialog(&mut self) {
        if self.import_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .set_title("选择已解压的 Mod 文件夹（将自动识别其中的 .dll / .asi 及配套文件）")
                .pick_folder()
                .into_iter()
                .collect();
            let _ = tx.send(files);
        });
    }

    /// 小白式一键导入：自动识别 `.zip` 压缩包、Mod 文件夹、`.dll`/`.asi` 及配套配置文件，
    /// 安全安装到 `mods\` 并自动处理外层包裹目录与 `.disabled` 残留。
    pub fn import_custom_mods(&mut self, files: &[PathBuf]) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("未定位到启动器目录。".to_string(), false));
            return;
        };
        let dir = mods_dir(&root);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = Some((format!("无法创建 mods 目录：{e}"), false));
            return;
        }
        let mut mod_count = 0usize;
        let mut extra_count = 0usize;
        let mut notes = Vec::new();
        let mut errs = Vec::new();
        for src in files {
            if src.is_dir() {
                match import_mod_folder(src, &dir) {
                    Ok((m, e, mut w)) => {
                        mod_count += m;
                        extra_count += e;
                        notes.append(&mut w);
                    }
                    Err(err) => errs.push(err),
                }
                continue;
            }
            let Some(fname) = src.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if lower.ends_with(".zip") {
                match import_mod_zip(src, &dir) {
                    Ok((m, e, mut w)) => {
                        mod_count += m;
                        extra_count += e;
                        notes.append(&mut w);
                    }
                    Err(err) => errs.push(format!("{fname}：{err}")),
                }
                continue;
            }
            if is_system_proxy_dll(&lower) {
                errs.push(format!(
                    "{fname}（系统代理 DLL 不能直接放进 mods\\，防止与游戏引擎或修改器冲突）"
                ));
                continue;
            }
            let is_mod_bin = lower.ends_with(".dll") || lower.ends_with(".asi");
            let is_companion = lower.ends_with(".ini")
                || lower.ends_with(".json")
                || lower.ends_with(".cfg")
                || lower.ends_with(".toml")
                || lower.ends_with(".lua");
            if !is_mod_bin && !is_companion {
                errs.push(format!("{fname}（支持 .zip / .dll / .asi / 配置文件或整个 Mod 文件夹）"));
                continue;
            }
            let dst = dir.join(fname);
            if is_mod_bin {
                let disabled_sibling = dir.join(format!("{fname}.disabled"));
                if disabled_sibling.is_file() {
                    let _ = std::fs::remove_file(&disabled_sibling);
                }
            }
            match std::fs::copy(src, &dst) {
                Ok(_) => {
                    if is_mod_bin {
                        mod_count += 1;
                    } else {
                        extra_count += 1;
                    }
                }
                Err(e) => errs.push(format!("{fname}: {e}")),
            }
        }
        self.custom_mods = scan_custom_mods(&root);
        let note_tail = if notes.is_empty() {
            String::new()
        } else {
            format!("（{}）", notes.join("；"))
        };
        if errs.is_empty() {
            if mod_count == 0 && extra_count == 0 {
                self.status = Some(("未发现可安装的 .dll / .asi 模组文件。".to_string(), false));
            } else if extra_count > 0 {
                self.status = Some((
                    format!(
                        "安装成功！已导入 {mod_count} 个模组与 {extra_count} 个配套文件到 mods\\，下次启动游戏自动生效{note_tail}。"
                    ),
                    true,
                ));
            } else {
                self.status = Some((
                    format!("安装成功！已导入 {mod_count} 个模组到 mods\\，下次启动游戏自动生效{note_tail}。"),
                    true,
                ));
            }
        } else {
            self.status = Some((
                format!(
                    "已导入 {mod_count} 个模组、{extra_count} 个配套文件，部分失败：{}{note_tail}",
                    errs.join("；")
                ),
                false,
            ));
        }
    }

    /// 切换指定自定义模组的启用/禁用状态（安全改名 `.dll` ↔ `.dll.disabled`）。
    pub fn toggle_custom_mod(&mut self, index: usize) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(entry) = self.custom_mods.get(index).cloned() else {
            return;
        };
        if entry.builtin {
            return;
        }
        let dir = mods_dir(&root);
        let target = if entry.enabled {
            dir.join(format!("{}.disabled", entry.name))
        } else {
            dir.join(&entry.name)
        };
        if target.exists() {
            let _ = std::fs::remove_file(&target);
        }
        match std::fs::rename(&entry.path, &target) {
            Ok(()) => {
                self.custom_mods = scan_custom_mods(&root);
                self.status = Some((
                    format!(
                        "模组 {} 已{}（下次启动游戏生效）。",
                        entry.name,
                        if entry.enabled { "禁用" } else { "启用" }
                    ),
                    true,
                ));
            }
            Err(e) => {
                self.status = Some((format!("切换模组 {} 失败：{e}", entry.name), false));
            }
        }
    }

    /// 删除指定自定义模组文件。
    pub fn delete_custom_mod(&mut self, index: usize) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(entry) = self.custom_mods.get(index).cloned() else {
            return;
        };
        if entry.builtin {
            return;
        }
        match std::fs::remove_file(&entry.path) {
            Ok(()) => {
                self.custom_mods = scan_custom_mods(&root);
                self.status = Some((format!("已删除自定义模组 {}。", entry.name), true));
            }
            Err(e) => {
                self.status = Some((format!("删除模组 {} 失败：{e}", entry.name), false));
            }
        }
    }

    /// 每两秒刷新一次，感知外部手动编辑 `ghst-trainer.ini`。
    pub fn refresh_if_stale(&mut self, game_dir: Option<&Path>, root: Option<&Path>) {
        let stale = self
            .refreshed
            .is_none_or(|at| at.elapsed().as_secs_f32() > 2.0);
        if stale {
            self.refresh(game_dir, root);
        }
    }

    /// 切换 `[risky] money` 并立刻写进 `mods\ghst-trainer.ini`。
    pub fn set_money_enabled(&mut self, enabled: bool) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("未定位到启动器目录。".to_string(), false));
            return;
        };
        match save_money_enabled(&root, enabled) {
            Ok(()) => {
                self.money_enabled = enabled;
                self.status = Some((
                    format!(
                        "金额功能已{}（已写入 mods\\ghst-trainer.ini，下次启动游戏生效）。",
                        if enabled { "开启" } else { "关闭" }
                    ),
                    true,
                ));
            }
            Err(error) => self.status = Some((error, false)),
        }
    }

    /// 切换 `[trainer] mission_patches` 并立刻写进 `mods\ghst-trainer.ini`。
    pub fn set_mission_patches(&mut self, enabled: bool) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("未定位到启动器目录。".to_string(), false));
            return;
        };
        match save_mission_patches(&root, enabled) {
            Ok(()) => {
                self.mission_patches = enabled;
                self.status = Some((
                    format!(
                        "任务兼容补丁已{}（已写入 mods\\ghst-trainer.ini，下次启动游戏生效）。",
                        if enabled { "开启" } else { "关闭" }
                    ),
                    true,
                ));
            }
            Err(error) => self.status = Some((error, false)),
        }
    }

    /// 清理游戏目录里残留的旧版 `game_scarlett_master.viper`。
    pub fn clean_legacy_viper(&mut self) {
        let Some(game) = self.game_dir.clone() else {
            return;
        };
        match remove_legacy_viper(&game) {
            Ok(bytes) => {
                self.legacy_viper = None;
                let mb = bytes as f64 / (1024.0 * 1024.0);
                self.status = Some((
                    format!("已删除旧版 VIper 副本，释放 {mb:.1} MB。"),
                    true,
                ));
            }
            Err(error) => self.status = Some((error, false)),
        }
    }
}

fn is_system_proxy_dll(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "dxgi.dll" | "d3d12.dll" | "d3d12core.dll" | "winmm.dll" | "version.dll" | "dinput8.dll"
    )
}

fn sanitize_rel_parts(raw: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    for seg in raw.replace('\\', "/").split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains(':') {
            return None;
        }
        parts.push(seg.to_string());
    }
    if parts.is_empty() { None } else { Some(parts) }
}

/// 智能解包 Mod `.zip` 压缩包到 `mods\`：
/// - 自动剥离多余的单层外框目录与 `mods/` 前缀；
/// - 保留配套 `.ini`/`.json`/子目录资源，屏蔽系统代理 DLL 与路径穿越；
/// - 自动清理同名 `.disabled` 残留。
fn import_mod_zip(zip_path: &Path, dst_mods: &Path) -> Result<(usize, usize, Vec<String>), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("无法打开压缩包：{e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("压缩包格式无效：{e}"))?;

    // 1. 收集所有有效文件条目并分析公共外层目录
    let mut entries: Vec<(usize, Vec<String>)> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| format!("读取压缩包条目失败：{e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(parts) = sanitize_rel_parts(entry.name()) else {
            continue;
        };
        entries.push((i, parts));
    }
    if entries.is_empty() {
        return Err("压缩包为空。".to_string());
    }

    // 剥离单层外框目录（如 `MyMod-v1.0/MyMod.dll`）与 `mods/` 前缀
    for _ in 0..2 {
        let all_nested = entries.iter().all(|(_, p)| p.len() >= 2);
        if !all_nested {
            break;
        }
        let first = entries[0].1[0].to_ascii_lowercase();
        let same_root = entries.iter().all(|(_, p)| p[0].eq_ignore_ascii_case(&first));
        if same_root && (first == "mods" || entries.iter().any(|(_, p)| {
            let last = p.last().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            p.len() == 2 && (last.ends_with(".dll") || last.ends_with(".asi"))
        }) || entries.iter().all(|(_, p)| p[0].eq_ignore_ascii_case(&first))) {
            // 如果单层目录本身就是配套资源文件夹（且根目录已无 dll/asi），仅当里面含 dll/asi 或叫 mods 才剥离
            let has_bin_inside = entries.iter().any(|(_, p)| {
                let last = p.last().map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                last.ends_with(".dll") || last.ends_with(".asi")
            });
            if has_bin_inside || first == "mods" {
                for (_, p) in &mut entries {
                    p.remove(0);
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }

    let mut mods_installed = 0usize;
    let mut extra_installed = 0usize;
    let mut notes = Vec::new();
    let mut skipped_proxies = Vec::new();

    for (idx, parts) in entries {
        let fname = parts.last().cloned().unwrap_or_default();
        let lower = fname.to_ascii_lowercase();
        if is_system_proxy_dll(&lower) {
            skipped_proxies.push(fname);
            continue;
        }
        let mut out_path = dst_mods.to_path_buf();
        for seg in &parts {
            out_path.push(seg);
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        let is_top_mod = parts.len() == 1 && (lower.ends_with(".dll") || lower.ends_with(".asi"));
        if is_top_mod {
            let disabled_sibling = dst_mods.join(format!("{fname}.disabled"));
            if disabled_sibling.is_file() {
                let _ = std::fs::remove_file(&disabled_sibling);
            }
        }
        let mut entry = archive.by_index(idx).map_err(|e| format!("解压条目失败：{e}"))?;
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| format!("写入 {} 失败：{e}", out_path.display()))?;
        std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("写出 {} 失败：{e}", out_path.display()))?;
        if is_top_mod {
            mods_installed += 1;
        } else {
            extra_installed += 1;
        }
    }

    if !skipped_proxies.is_empty() {
        notes.push(format!("已自动跳过系统代理文件 {}", skipped_proxies.join(", ")));
    }
    Ok((mods_installed, extra_installed, notes))
}

/// 递归复制已解压的 Mod 文件夹到 `mods\`（若目录内含 `mods\` 子目录则自动对齐）。
fn import_mod_folder(src_dir: &Path, dst_mods: &Path) -> Result<(usize, usize, Vec<String>), String> {
    let effective_src = if src_dir.join("mods").is_dir() {
        src_dir.join("mods")
    } else {
        src_dir.to_path_buf()
    };
    let mut mods_installed = 0usize;
    let mut extra_installed = 0usize;
    let mut skipped_proxies = Vec::new();

    fn walk(
        base: &Path,
        cur: &Path,
        dst_mods: &Path,
        mods_installed: &mut usize,
        extra_installed: &mut usize,
        skipped_proxies: &mut Vec<String>,
    ) -> Result<(), String> {
        let rd = std::fs::read_dir(cur).map_err(|e| format!("读取目录失败：{e}"))?;
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(base, &p, dst_mods, mods_installed, extra_installed, skipped_proxies)?;
                continue;
            }
            let Ok(rel) = p.strip_prefix(base) else {
                continue;
            };
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if is_system_proxy_dll(&lower) {
                skipped_proxies.push(fname.to_string());
                continue;
            }
            let out_path = dst_mods.join(rel);
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
            }
            let is_top_mod = rel.components().count() == 1
                && (lower.ends_with(".dll") || lower.ends_with(".asi"));
            if is_top_mod {
                let disabled_sibling = dst_mods.join(format!("{fname}.disabled"));
                if disabled_sibling.is_file() {
                    let _ = std::fs::remove_file(&disabled_sibling);
                }
            }
            std::fs::copy(&p, &out_path).map_err(|e| format!("复制 {fname} 失败：{e}"))?;
            if is_top_mod {
                *mods_installed += 1;
            } else {
                *extra_installed += 1;
            }
        }
        Ok(())
    }

    walk(
        &effective_src,
        &effective_src,
        dst_mods,
        &mut mods_installed,
        &mut extra_installed,
        &mut skipped_proxies,
    )?;
    let mut notes = Vec::new();
    if !skipped_proxies.is_empty() {
        notes.push(format!("已自动跳过系统代理文件 {}", skipped_proxies.join(", ")));
    }
    Ok((mods_installed, extra_installed, notes))
}

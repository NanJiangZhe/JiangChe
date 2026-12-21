//! In-game trainer (GHST Trainer, larp-adapted build): manages the bundled `mods\` directory,
//! `ghst-trainer.dll` / `ghst-trainer.ini` config I/O, and legacy VIper leftover cleanup.
//!
//! GHST Trainer (based on ghstace/ghst-trainer, GPL-3.0) is loaded natively by the larp engine
//! `mods\` loader at startup:
//! - Bundled in `<launcher-dir>\mods\ghst-trainer.dll` and `ghst-trainer.ini` for a portable package;
//! - Does not modify the original `game_scarlett_master.exe` or use remote thread injection;
//! - Does not depend on WebView2; press `F4` in game to toggle the menu (keyboard/mouse and gamepad);
//! - Turning off the master switch passes `DARNER_MODS_ENABLED=0` -> `LARP_NO_MODS=1` for a clean launch.

use std::path::{Path, PathBuf};

/// Folder under the launcher directory holding larp mods and trainers (`larp.exe` scans `<larp-root>\mods` natively).
pub const MODS_DIR: &str = "mods";
/// Main GHST Trainer module filename (under `mods\`).
pub const TRAINER_DLL: &str = "ghst-trainer.dll";
/// Menyoo DX12 proxy filename (under `bin\`, paired with `bin\menyooStuff\`).
pub const MENYOO_DLL: &str = "dxgi.dll";
/// GHST Trainer config filename.
pub const TRAINER_INI: &str = "ghst-trainer.ini";
/// GHST Trainer runtime log filename.
pub const TRAINER_LOG: &str = "ghst-trainer.log";
/// Default toggle hotkey.
pub const DEFAULT_HOTKEY: &str = "F4";
/// Leftover 120 MB copy created by legacy VIper in the game folder (detected for prompt & one-click cleanup).
pub const LEGACY_VIPER_EXE: &str = "game_scarlett_master.viper";

/// In-game trainer load mode (defaults to GHST-only to guarantee zero conflicts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(from = "TrainerModeWire", rename_all = "snake_case")]
pub enum TrainerMode {
    /// Load GHST Trainer only (toggle with F4; recommended default).
    #[default]
    Ghst,
    /// Load Menyoo DX12 Trainer only (toggle with Insert, proxied via `bin\dxgi.dll`, mutually exclusive with GHST).
    Menyoo,
    /// Disable all trainers (clean launch, passes `LARP_NO_MODS=1` to the engine).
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
            TrainerMode::Ghst => "GHST Only (F4 · Recommended)",
            TrainerMode::Menyoo => "Menyoo DX12 Only (Insert)",
            TrainerMode::Off => "All Off (Clean Launch)",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            TrainerMode::Ghst => "F4",
            TrainerMode::Menyoo => "Insert",
            TrainerMode::Off => "Disabled",
        }
    }
}

/// Trainer directory integrity check result (recognizes both active `.dll` and disabled `.dll.disabled`).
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
                .map_err(|e| format!("Failed to enable {name}: {e}"))?;
        } else if on.is_file() && off.is_file() {
            let _ = std::fs::remove_file(&off);
        }
    } else if on.is_file() {
        if off.is_file() {
            let _ = std::fs::remove_file(&off);
        }
        std::fs::rename(&on, &off)
            .map_err(|e| format!("Failed to disable {name}: {e}"))?;
    }
    Ok(())
}

/// Check whether `bin\dxgi.dll` is the bundled Menyoo DX12 proxy so user-placed third-party `dxgi.dll` files are untouched.
fn is_menyoo_dxgi(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    bytes.windows(6).any(|w| w.eq_ignore_ascii_case(b"Menyoo"))
}

/// Sync trainer DLL states in `mods\` and `bin\` so only the selected trainer loads in single-choice mode;
/// unselected DLLs are renamed to `.disabled` (only our bundled Menyoo `bin\dxgi.dll`, never third-party ones).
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

/// The `mods\` directory under the launcher root (holds `ghst-trainer.dll`, `ghst-trainer.ini`, etc.).
pub fn mods_dir(root: &Path) -> PathBuf {
    root.join(MODS_DIR)
}

/// Check whether the core trainer files under `mods\` and `bin\` are present.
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

/// Trainer readiness check for launch; returns `true` when the currently selected trainer files are present.
pub fn active_trainer_ready(root: &Path, mode: TrainerMode) -> bool {
    let base = mods_dir(root);
    let bin = root.join("bin");
    match mode {
        TrainerMode::Ghst => base.join(TRAINER_DLL).is_file(),
        TrainerMode::Menyoo => bin.join(MENYOO_DLL).is_file(),
        TrainerMode::Off => false,
    }
}

/// Legacy helper: check whether `ghst-trainer.dll` exists.
#[allow(dead_code)]
pub fn trainer_dll(root: &Path) -> Option<PathBuf> {
    let path = mods_dir(root).join(TRAINER_DLL);
    path.is_file().then_some(path)
}

/// Config file path: `mods\ghst-trainer.ini`.
pub fn config_path(root: &Path) -> PathBuf {
    mods_dir(root).join(TRAINER_INI)
}

/// Runtime log path: `mods\ghst-trainer.log`.
pub fn log_path(root: &Path) -> PathBuf {
    mods_dir(root).join(TRAINER_LOG)
}

/// Read a boolean key under `[section]` in `ghst-trainer.ini` (accepts `yes`/`true`/`1`/`on`).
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

/// Write `key = yes/off` under `[section]` back to `ghst-trainer.ini` (UTF-8 without BOM), preserving all other lines and comments.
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
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read the money feature switch (`[risky] money = yes/off`).
pub fn load_money_enabled(root: &Path) -> bool {
    read_ini_bool(&config_path(root), "risky", "money", true)
}

/// Save the money feature switch to `mods\ghst-trainer.ini`.
pub fn save_money_enabled(root: &Path, enabled: bool) -> Result<(), String> {
    write_ini_bool(&config_path(root), "risky", "money", enabled)
}

/// Read the mission patches switch (`[trainer] mission_patches = yes/off`).
pub fn load_mission_patches(root: &Path) -> bool {
    read_ini_bool(&config_path(root), "trainer", "mission_patches", true)
}

/// Save the mission patches switch to `mods\ghst-trainer.ini`.
pub fn save_mission_patches(root: &Path, enabled: bool) -> Result<(), String> {
    write_ini_bool(&config_path(root), "trainer", "mission_patches", enabled)
}

/// Detect leftover `game_scarlett_master.viper` (~120 MB) created by legacy VIper in the game directory.
pub fn legacy_viper_file(game_dir: &Path) -> Option<(PathBuf, u64)> {
    let path = game_dir.join(LEGACY_VIPER_EXE);
    let meta = path.metadata().ok()?;
    meta.is_file().then_some((path, meta.len()))
}

/// Remove leftover legacy `game_scarlett_master.viper` from the game directory and return bytes freed.
pub fn remove_legacy_viper(game_dir: &Path) -> Result<u64, String> {
    let Some((path, size)) = legacy_viper_file(game_dir) else {
        return Ok(0);
    };
    std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(size)
}

/// State cache for the Trainer / Mods pages.
/// A single DLL/ASI mod entry scanned from `mods\` (includes custom mods and built-in trainer/co-op modules).
#[derive(Debug, Clone)]
pub struct CustomModEntry {
    /// Canonical filename (without `.disabled` suffix, e.g., `my-mod.dll`).
    pub name: String,
    /// Actual path on disk (`mods\foo.dll` or `mods\foo.dll.disabled`).
    pub path: PathBuf,
    pub enabled: bool,
    pub size: u64,
    /// Whether this built-in module is managed by the dedicated Trainer / Co-op page.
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

/// Scan all `.dll` / `.asi` and `.disabled` mod files under `mods\`.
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

/// Check whether `mods\` or `bin\mods\` contains at least one enabled third-party custom `.dll`/`.asi`, ViceHook, or NetEaseRadio.
pub fn has_enabled_custom_mods(root: &Path) -> bool {
    if netease_radio_enabled(root)
        || scan_custom_mods(root)
            .iter()
            .any(|m| !m.builtin && m.enabled)
    {
        return true;
    }
    // Also check bin\mods\ (some third-party mod guides place files alongside the engine) so LARP_NO_MODS=1 isn't sent accidentally.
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

// --------------------------- NetEase Cloud Car Radio (NetEaseRadio) ---------------------------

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
                .map_err(|e| format!("Failed to enable ViceHook.dll: {e}"))?;
        }
        if !active.is_file() && disabled.is_file() {
            std::fs::rename(&disabled, &active)
                .map_err(|e| format!("Failed to enable NetEaseRadio.asi: {e}"))?;
        }
    } else if active.is_file() {
        if disabled.is_file() {
            let _ = std::fs::remove_file(&disabled);
        }
        std::fs::rename(&active, &disabled)
            .map_err(|e| format!("Failed to disable NetEaseRadio.asi: {e}"))?;
    }
    Ok(())
}

pub fn launch_netease_web_console(root: &Path) -> Result<(), String> {
    let dir = netease_radio_dir(root);
    let exe = dir.join("NetEaseRadioWeb.exe");
    if !exe.is_file() {
        return Err(format!("Web login console not found: {}", exe.display()));
    }
    std::process::Command::new(&exe)
        .current_dir(&dir)
        .spawn()
        .map_err(|e| format!("Failed to launch NetEase web console: {e}"))?;
    Ok(())
}

pub fn clear_netease_cookie(root: &Path) -> Result<(), String> {
    let cookie = netease_radio_dir(root).join("cookie.txt");
    if cookie.is_file() {
        std::fs::remove_file(&cookie).map_err(|e| format!("Failed to delete cookie.txt: {e}"))?;
    }
    Ok(())
}

/// Read `(quality: 0..=2, pause_on_exit: bool)` from `mods\NetEaseRadio\config.ini`.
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

/// Write `quality` and `pause_on_exit` back to `mods\NetEaseRadio\config.ini` while preserving all other keys.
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
        .map_err(|e| format!("Failed to write NetEaseRadio config.ini: {e}"))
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
    /// Rescan `mods\`, trainer config, and legacy VIper leftovers.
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

    /// Poll the async file picker and copy selected `.dll` / mod files into `mods\`.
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

    /// Open the native file picker to import `.zip` mod archives, `.dll`, `.asi`, and companion `.ini` files (multi-select).
    pub fn open_import_dialog(&mut self) {
        if self.import_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .set_title("Import Mods (.zip / .dll / .asi, multi-select)")
                .add_filter("Mod files and archives (*.zip;*.dll;*.asi;*.ini)", &["zip", "dll", "asi", "ini"])
                .add_filter("All files (*.*)", &["*"])
                .pick_files()
                .unwrap_or_default();
            let _ = tx.send(files);
        });
    }

    /// Open a folder picker to import an extracted mod folder (with `.dll`/`.asi` and companion files/subfolders).
    pub fn open_import_folder_dialog(&mut self) {
        if self.import_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .set_title("Select extracted mod folder (.dll / .asi and companion files)")
                .pick_folder()
                .into_iter()
                .collect();
            let _ = tx.send(files);
        });
    }

    /// One-click import: detects `.zip` archives, mod folders, `.dll`/`.asi`, and companion config files,
    /// installs them safely into `mods\`, and strips outer wrapper folders and stale `.disabled` files.
    pub fn import_custom_mods(&mut self, files: &[PathBuf]) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("Launcher directory not found.".to_string(), false));
            return;
        };
        let dir = mods_dir(&root);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = Some((format!("Failed to create mods directory: {e}"), false));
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
                    Err(err) => errs.push(format!("{fname}: {err}")),
                }
                continue;
            }
            if is_system_proxy_dll(&lower) {
                errs.push(format!(
                    "{fname} (system proxy DLLs cannot be placed directly in mods\\ to avoid engine or trainer conflicts)"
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
                errs.push(format!("{fname} (supports .zip / .dll / .asi / config files or a mod folder)"));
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
            format!(" ({})", notes.join("; "))
        };
        if errs.is_empty() {
            if mod_count == 0 && extra_count == 0 {
                self.status = Some(("No installable .dll / .asi mod files found.".to_string(), false));
            } else if extra_count > 0 {
                self.status = Some((
                    format!(
                        "Installed {mod_count} mod(s) and {extra_count} companion file(s) to mods\\. Takes effect next launch{note_tail}."
                    ),
                    true,
                ));
            } else {
                self.status = Some((
                    format!("Installed {mod_count} mod(s) to mods\\. Takes effect next launch{note_tail}."),
                    true,
                ));
            }
        } else {
            self.status = Some((
                format!(
                    "Imported {mod_count} mod(s) and {extra_count} companion file(s) with errors: {}{note_tail}",
                    errs.join("; ")
                ),
                false,
            ));
        }
    }

    /// Toggle a custom mod's enabled/disabled state (safely renames `.dll` <-> `.dll.disabled`).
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
                        "Mod {} {} (takes effect next launch).",
                        entry.name,
                        if entry.enabled { "disabled" } else { "enabled" }
                    ),
                    true,
                ));
            }
            Err(e) => {
                self.status = Some((format!("Failed to toggle mod {}: {e}", entry.name), false));
            }
        }
    }

    /// Delete the specified custom mod file.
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
                self.status = Some((format!("Deleted custom mod {}.", entry.name), true));
            }
            Err(e) => {
                self.status = Some((format!("Failed to delete mod {}: {e}", entry.name), false));
            }
        }
    }

    /// Refresh every 2 seconds to pick up external edits to `ghst-trainer.ini`.
    pub fn refresh_if_stale(&mut self, game_dir: Option<&Path>, root: Option<&Path>) {
        let stale = self
            .refreshed
            .is_none_or(|at| at.elapsed().as_secs_f32() > 2.0);
        if stale {
            self.refresh(game_dir, root);
        }
    }

    /// Toggle `[risky] money` and immediately write to `mods\ghst-trainer.ini`.
    pub fn set_money_enabled(&mut self, enabled: bool) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("Launcher directory not found.".to_string(), false));
            return;
        };
        match save_money_enabled(&root, enabled) {
            Ok(()) => {
                self.money_enabled = enabled;
                self.status = Some((
                    format!(
                        "Money feature {} (saved to mods\\ghst-trainer.ini; takes effect next launch).",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                    true,
                ));
            }
            Err(error) => self.status = Some((error, false)),
        }
    }

    /// Toggle `[trainer] mission_patches` and immediately write to `mods\ghst-trainer.ini`.
    pub fn set_mission_patches(&mut self, enabled: bool) {
        let Some(root) = self.root.clone() else {
            self.status = Some(("Launcher directory not found.".to_string(), false));
            return;
        };
        match save_mission_patches(&root, enabled) {
            Ok(()) => {
                self.mission_patches = enabled;
                self.status = Some((
                    format!(
                        "Mission compatibility patches {} (saved to mods\\ghst-trainer.ini; takes effect next launch).",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                    true,
                ));
            }
            Err(error) => self.status = Some((error, false)),
        }
    }

    /// Remove the leftover legacy `game_scarlett_master.viper` from the game directory.
    pub fn clean_legacy_viper(&mut self) {
        let Some(game) = self.game_dir.clone() else {
            return;
        };
        match remove_legacy_viper(&game) {
            Ok(bytes) => {
                self.legacy_viper = None;
                let mb = bytes as f64 / (1024.0 * 1024.0);
                self.status = Some((
                    format!("Removed legacy VIper copy, freed {mb:.1} MB."),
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

/// Smart-extract a mod `.zip` archive into `mods\`:
/// - Automatically strips a single outer wrapper folder and `mods/` prefix;
/// - Keeps companion `.ini`/`.json`/resource subfolders while blocking system proxy DLLs and path traversal;
/// - Automatically removes stale sibling `.disabled` files.
fn import_mod_zip(zip_path: &Path, dst_mods: &Path) -> Result<(usize, usize, Vec<String>), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Failed to open archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid archive format: {e}"))?;

    // 1. Collect all valid file entries and inspect the common outer folder
    let mut entries: Vec<(usize, Vec<String>)> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| format!("Failed to read archive entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(parts) = sanitize_rel_parts(entry.name()) else {
            continue;
        };
        entries.push((i, parts));
    }
    if entries.is_empty() {
        return Err("Archive is empty.".to_string());
    }

    // Strip a single outer wrapper folder (e.g. `MyMod-v1.0/MyMod.dll`) and `mods/` prefix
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
            // Only strip if the wrapper contains a dll/asi or is named `mods`; otherwise it is likely a companion resource folder.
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
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
        }
        let is_top_mod = parts.len() == 1 && (lower.ends_with(".dll") || lower.ends_with(".asi"));
        if is_top_mod {
            let disabled_sibling = dst_mods.join(format!("{fname}.disabled"));
            if disabled_sibling.is_file() {
                let _ = std::fs::remove_file(&disabled_sibling);
            }
        }
        let mut entry = archive.by_index(idx).map_err(|e| format!("Failed to extract entry: {e}"))?;
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| format!("Failed to create {}: {e}", out_path.display()))?;
        std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
        if is_top_mod {
            mods_installed += 1;
        } else {
            extra_installed += 1;
        }
    }

    if !skipped_proxies.is_empty() {
        notes.push(format!("Skipped system proxy DLL(s): {}", skipped_proxies.join(", ")));
    }
    Ok((mods_installed, extra_installed, notes))
}

/// Recursively copy an extracted mod folder into `mods\` (auto-aligns if a nested `mods\` folder exists).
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
        let rd = std::fs::read_dir(cur).map_err(|e| format!("Failed to read directory: {e}"))?;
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
                std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
            }
            let is_top_mod = rel.components().count() == 1
                && (lower.ends_with(".dll") || lower.ends_with(".asi"));
            if is_top_mod {
                let disabled_sibling = dst_mods.join(format!("{fname}.disabled"));
                if disabled_sibling.is_file() {
                    let _ = std::fs::remove_file(&disabled_sibling);
                }
            }
            std::fs::copy(&p, &out_path).map_err(|e| format!("Failed to copy {fname}: {e}"))?;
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
        notes.push(format!("Skipped system proxy DLL(s): {}", skipped_proxies.join(", ")));
    }
    Ok((mods_installed, extra_installed, notes))
}

//! System checks: runtimes, frame limiter, power plans, and game process.
//!
//! This page only does two things: **reads** the settings on the user's machine that actually
//! affect frame times, and performs a few **reversible** actions (switching power plan, launching
//! RTSS, opening official download pages). It does not modify BIOS or install drivers.

use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// Snapshot of system state organized into user-friendly fields.
#[derive(Debug, Clone, Default)]
pub struct Checks {
    /// Short OS version like `Windows 11 (Build 26100)`; `Unknown` if unreadable.
    pub os: String,
    /// VC++ 2015-2022 runtime (x64 / x86): both `vcruntime140.dll` and `msvcp140.dll` exist.
    pub vc_x64: bool,
    pub vc_x86: bool,
    /// .NET 8 Desktop Runtime (`Microsoft.WindowsDesktop.App\8.x`).
    pub dotnet8: bool,
    /// Microsoft Edge WebView2 Runtime (required for XMenu VI trainer UI rendering).
    pub webview2: bool,
    /// Path to RTSS executable, if installed.
    pub rtss: Option<PathBuf>,
    /// Whether RTSS is currently running (in the system tray).
    pub rtss_running: bool,
    /// Active power plan GUID and display label.
    pub plan_guid: String,
    pub plan: String,
    /// GUID and label for High Performance / Ultimate Performance, if present on the system.
    pub high: Option<(String, String)>,
    pub ultimate: Option<(String, String)>,
    /// Hardware-Accelerated GPU Scheduling (`HwSchMode`): 2 = on, 1 = off; None if unreadable.
    pub hw_sched: Option<u32>,
    /// Windows Game Mode.
    pub game_mode: Option<u32>,
    /// Game DVR (background capture): occupies the video encoder when enabled.
    pub game_dvr: Option<u32>,
    /// Installed DeltaNFD executable path.
    pub delta: Option<PathBuf>,
    /// Running conflicting kernel-level anti-cheat processes (Tencent ACE / Riot Vanguard).
    pub anticheat: Vec<String>,
    /// Configured NVIDIA driver shader heap size (MiB); `None` means unset (512 MiB default) or non-NVIDIA GPU.
    pub nv_shader_heap_mb: Option<u32>,
}

/// Run a command with no visible console window and return stdout.
fn hidden(exe: &str, args: &[&str]) -> Option<String> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(exe);
    command.args(args);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let out = command.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn system_root() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// Both `vcruntime140.dll` and `msvcp140.dll` must exist in the target directory.
fn vc_runtime(dir: &std::path::Path) -> bool {
    ["vcruntime140.dll", "msvcp140.dll"]
        .iter()
        .all(|dll| dir.join(dll).is_file())
}

fn dotnet8() -> bool {
    let root = std::env::var_os("ProgramFiles")
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
        .join(r"dotnet\shared\Microsoft.WindowsDesktop.App");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with('8')
    })
}

fn rtss_path() -> Option<PathBuf> {
    let root = std::env::var_os("ProgramFiles(x86)")
        .map_or_else(|| PathBuf::from(r"C:\Program Files (x86)"), PathBuf::from);
    let exe = root.join(r"RivaTuner Statistics Server\RTSS.exe");
    exe.is_file().then_some(exe)
}

/// GUIDs for the four standard power plans. We do not rely on localized `powercfg` text
/// because it is locale-encoded; GUIDs are language-independent.
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";

/// Map known power plan GUIDs to English labels; everything else becomes "Custom Plan".
pub fn plan_label(guid: &str) -> &'static str {
    match guid.to_lowercase().as_str() {
        BALANCED => "Balanced",
        HIGH => "High Performance",
        ULTIMATE => "Ultimate Performance",
        SAVER => "Power Saver",
        _ => "Custom Plan",
    }
}

/// List all power plans reported by `powercfg /list`.
fn plans() -> Vec<(String, String)> {
    let Some(text) = hidden("powercfg", &["/list"]) else {
        return Vec::new();
    };
    parse_plans(&text)
}

/// Parse `powercfg` output into `(GUID, name)` pairs by splitting on `GUID:` (works across locales).
fn parse_plans(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let rest = line.split("GUID:").nth(1)?.trim();
            let (left, right) = match rest.split_once('(') {
                Some((left, right)) => (left, right),
                None => (rest, ""),
            };
            let guid = left.split_whitespace().next()?.to_string();
            // Name may be followed by " *" (active scheme) or other markers.
            let name = right.split(')').next().unwrap_or("").trim().to_string();
            (!guid.is_empty()).then_some((guid, name))
        })
        .collect()
}

/// Active power plan: `(GUID, name)`.
fn active_plan() -> Option<(String, String)> {
    let text = hidden("powercfg", &["/getactivescheme"])?;
    parse_plans(&text).into_iter().next()
}

pub fn read() -> Checks {
    let mut checks = Checks {
        os: os_name(),
        ..Checks::default()
    };
    let root = system_root();
    checks.vc_x64 = vc_runtime(&root.join("System32"));
    checks.vc_x86 = vc_runtime(&root.join("SysWOW64"));
    checks.dotnet8 = dotnet8();
    checks.webview2 = webview2_installed();
    checks.rtss = rtss_path();
    let proc_names = hidden("tasklist", &["/FO", "CSV", "/NH"])
        .map(|text| crate::processes::parse_tasklist_csv(&text))
        .unwrap_or_default();
    checks.rtss_running = checks.rtss.is_some()
        && proc_names
            .iter()
            .any(|image| image.eq_ignore_ascii_case("RTSS.exe"));
    checks.anticheat = crate::processes::detect_anticheat_from_names(&proc_names);
    checks.nv_shader_heap_mb = crate::smooth_motion::get_shader_heap_mb().ok().flatten();
    if let Some((guid, _)) = active_plan() {
        checks.plan = plan_label(&guid).to_string();
        checks.plan_guid = guid;
    }
    checks.hw_sched = reg_dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode");
    // Windows 10/11 enables Game Mode by default; an absent registry key means enabled (1).
    checks.game_mode = Some(
        reg_dword(HKEY_CURRENT_USER, r"Software\Microsoft\GameBar", "AutoGameModeEnabled").unwrap_or(1),
    );
    checks.game_dvr = reg_dword(HKEY_CURRENT_USER, r"System\GameConfigStore", "GameDVR_Enabled");
    checks.delta = delta_path();
    let all: Vec<String> = plans().into_iter().map(|(guid, _)| guid.to_lowercase()).collect();
    if all.iter().any(|guid| guid == ULTIMATE) {
        checks.ultimate = Some((ULTIMATE.to_string(), plan_label(ULTIMATE).to_string()));
    }
    if all.iter().any(|guid| guid == HIGH) {
        checks.high = Some((HIGH.to_string(), plan_label(HIGH).to_string()));
    }
    checks
}

fn os_name() -> String {
    // `ver` prints localized text before the bracketed version number; parse only the numbers inside `[...]`.
    let Some(text) = hidden("cmd", &["/c", "ver"]) else {
        return "Unknown".to_string();
    };
    let inside = match (text.find('['), text.find(']')) {
        (Some(from), Some(to)) if to > from => &text[from + 1..to],
        _ => text.trim(),
    };
    let version = inside
        .split_whitespace()
        .find(|part| part.matches('.').count() >= 2)
        .unwrap_or("");
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() >= 3 {
        let build: u32 = parts[2].trim_end_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0);
        let name = if parts[0].ends_with("10") && build >= 22000 {
            "Windows 11"
        } else {
            "Windows 10"
        };
        format!("{name} (Build {build})")
    } else {
        text.trim().to_string()
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Read a DWORD value; returns `None` when the key is missing or unreadable.
pub fn reg_dword(root: windows::Win32::System::Registry::HKEY, path: &str, name: &str) -> Option<u32> {
    use windows::Win32::System::Registry::{RRF_RT_REG_DWORD, RegGetValueW};
    let (path, name) = (wide(path), wide(name));
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: Both wide strings are NUL-terminated and `size` matches `u32`.
    let status = unsafe {
        RegGetValueW(
            root,
            windows::core::PCWSTR(path.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(value)
}

/// Read a string value (`REG_SZ` / `REG_EXPAND_SZ`); returns `None` when missing.
pub fn reg_string(
    root: windows::Win32::System::Registry::HKEY,
    path: &str,
    name: &str,
) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let (path, name) = (wide(path), wide(name));
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: Both wide strings are NUL-terminated; `size` matches `buf` byte length.
    let status = unsafe {
        RegGetValueW(
            root,
            windows::core::PCWSTR(path.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// System pagefile (virtual memory) settings read from the `PagingFiles` multi-string registry value.
///
/// Each line represents a drive: `C:\pagefile.sys 0 0`, `D:\pagefile.sys 4096 40960`, where the last
/// two numbers are min/max MB. `0 0` means system-managed (actual size cannot be read from the registry).
pub fn pagefile_lines() -> Vec<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
    let name = wide("PagingFiles");
    // Query required size first so multiple entries are never truncated.
    let mut size = 0u32;
    // SAFETY: Size query with a null buffer.
    let sized = unsafe {
        RegGetValueW(
            windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(key.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_MULTI_SZ | RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if sized.is_err() || size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buf` holds `size` bytes; on success it contains NUL-separated strings ending with an extra NUL.
    let read = unsafe {
        RegGetValueW(
            windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(key.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_MULTI_SZ | RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if read.is_err() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for chunk in buf.split(|&c| c == 0) {
        if chunk.is_empty() {
            continue;
        }
        let line = String::from_utf16_lossy(chunk);
        if !line.trim().is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// Parsed entry from one `PagingFiles` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagefileEntry {
    /// Drive root, e.g. `C:\`.
    pub root: String,
    /// Maximum MB; `None` means system-managed (`0 0` in the registry).
    pub max_mb: Option<u64>,
}

/// Parse one line from [`pagefile_lines`]: `C:\pagefile.sys 4096 40960` -> root `C:\`, max 40960 MB.
pub fn parse_pagefile_line(line: &str) -> Option<PagefileEntry> {
    let mut parts = line.split_whitespace();
    let file = parts.next()?;
    let root = file.get(..3)?.to_string();
    parts.next()?; // min MB: unused, consume it
    let max: u64 = parts.next()?.parse().ok()?;
    Some(PagefileEntry {
        root,
        max_mb: (max > 0).then_some(max),
    })
}

/// Configured pagefile size (MB) and whether any drive is system-managed.
///
/// The first element is the sum of fixed maximum limits; the second indicates if any drive is
/// system-managed (in which case actual available commit limit is larger than the fixed sum).
pub fn pagefile_configured() -> (u64, bool) {
    let mut fixed = 0u64;
    let mut managed = false;
    for line in pagefile_lines() {
        match parse_pagefile_line(&line) {
            Some(PagefileEntry { max_mb: Some(mb), .. }) => fixed += mb,
            Some(PagefileEntry { max_mb: None, .. }) => managed = true,
            None => {}
        }
    }
    (fixed, managed)
}

/// Query the NVIDIA driver version directly via `nvidia-smi` (returns vendor format like `621.14`).
///
/// Registry `DriverVersion` uses Windows numbering (`32.0.15.6636`) where 3-digit major versions
/// truncate/shift; `nvidia-smi` already reports the exact vendor version string.
pub fn nvidia_driver_version() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("nvidia-smi");
    cmd.args(["--query-gpu=driver_version", "--format=csv,noheader"]);
    // Hide the console window.
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?.trim();
    // Accept only `major.minor` digits; ignore echoes like `Not Supported`.
    parse_driver_version(first).map(|_| first.to_string())
}

/// Parse a version string like `621.14` into comparable `(major, minor)`.
pub fn parse_driver_version(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.trim().split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Check whether Microsoft Edge WebView2 Runtime is installed (required for the XMenu VI React menu).
pub fn webview2_installed() -> bool {
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let paths = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
    ];
    let name = wide("pv");
    for (root, subkey) in paths {
        let sub = wide(subkey);
        let mut buf = [0u16; 64];
        let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
        // SAFETY: NUL-terminated UTF-16 strings; `size` matches `buf` byte length.
        let status = unsafe {
            RegGetValueW(
                root,
                windows::core::PCWSTR(sub.as_ptr()),
                windows::core::PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.is_ok() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let pv = String::from_utf16_lossy(&buf[..len]);
            if !pv.trim().is_empty() && pv.trim() != "0.0.0.0" {
                return true;
            }
        }
    }
    false
}

/// Write a DWORD registry value (creates the subkey if missing). Requires elevation.
pub fn reg_set_dword(
    root: windows::Win32::System::Registry::HKEY,
    path: &str,
    name: &str,
    value: u32,
) -> Result<(), String> {
    use windows::Win32::System::Registry::{
        KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW,
        RegSetValueExW,
    };
    let (path, name) = (wide(path), wide(name));
    let mut key = Default::default();
    // SAFETY: Wide strings are NUL-terminated; the opened/created key is closed below.
    let opened = unsafe {
        RegCreateKeyExW(
            root,
            windows::core::PCWSTR(path.as_ptr()),
            None,
            windows::core::PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if opened.is_err() {
        return Err(format!("Failed to open registry key ({opened:?})"));
    }
    let bytes = value.to_le_bytes();
    // SAFETY: Data is 4 bytes, matching REG_DWORD.
    let written = unsafe {
        RegSetValueExW(key, windows::core::PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&bytes))
    };
    // SAFETY: Key was opened above.
    let _ = unsafe { RegCloseKey(key) };
    if written.is_ok() {
        Ok(())
    } else {
        Err(format!("Failed to write registry value ({written:?})"))
    }
}

/// Hardware-Accelerated GPU Scheduling: `Some(true)` means enabled.
pub fn hw_sched_on() -> Option<bool> {
    reg_dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode").map(|v| v == 2)
}

pub fn set_hw_sched(on: bool) -> Result<(), String> {
    reg_set_dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", if on { 2 } else { 1 })
}

pub fn set_game_mode(on: bool) -> Result<(), String> {
    reg_set_dword(HKEY_CURRENT_USER, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", u32::from(on))
}

pub fn set_game_dvr(on: bool) -> Result<(), String> {
    reg_set_dword(HKEY_CURRENT_USER, r"System\GameConfigStore", "GameDVR_Enabled", u32::from(on))
}

/// Locate installed DeltaNFD in standard folders and drive roots (`C:\`..`H:\`).
fn delta_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(key) {
            let root = PathBuf::from(dir);
            candidates.push(root.join(r"DeltaNFD\DeltaNFD.exe"));
            candidates.push(root.join(r"Delta NFD\DeltaNFD.exe"));
        }
    }
    // Scan only common local drives to avoid stalling on offline network drives.
    for letter in b'C'..=b'H' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if root.is_dir() {
            candidates.push(root.join(r"Delta NFD\DeltaNFD.exe"));
            candidates.push(root.join(r"DeltaNFD\DeltaNFD.exe"));
        }
    }
    candidates.into_iter().find(|exe| exe.is_file()).and_then(|exe| {
        // Only match the root DeltaNFD.exe, not helper binaries under Backends.
        exe.parent()
            .filter(|dir| dir.join(r"Backends").is_dir() || dir.join("App.xbf").is_file())
            .map(|_| exe.clone())
    })
}

/// Launch DeltaNFD (inherits administrator elevation).
pub fn start_delta(path: &std::path::Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to start DeltaNFD: {e}"))
}

/// Switch the active Windows power plan and report `powercfg` output on failure.
pub fn set_plan(guid: &str) -> Result<(), String> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("powercfg");
    cmd.args(["/setactive", guid]);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().map_err(|e| format!("Failed to run powercfg: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("powercfg failed (exit code {:?})", out.status.code())
        };
        Err(msg)
    }
}

/// Microsoft Edge WebView2 Evergreen standalone installer (used by XMenu VI).
pub const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// Launch RTSS (lives in the system tray).
pub fn start_rtss(path: &std::path::Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to start RTSS: {e}"))
}

/// Create a desktop shortcut pointing to this launcher (`JiangChe.lnk`).
pub fn create_desktop_shortcut() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Failed to get launcher path: {e}"))?;
    let work_dir = exe
        .parent()
        .ok_or_else(|| "Failed to locate launcher directory".to_string())?;
    let exe_s = exe.display().to_string().replace('\'', "''");
    let work_s = work_dir.display().to_string().replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $desk = [Environment]::GetFolderPath('Desktop'); \
         $lnkPath = Join-Path $desk 'JiangChe.lnk'; \
         $sc = $ws.CreateShortcut($lnkPath); \
         $sc.TargetPath = '{exe_s}'; \
         $sc.WorkingDirectory = '{work_s}'; \
         $sc.IconLocation = '{exe_s},0'; \
         $sc.Description = 'JiangChe Launcher'; \
         $sc.Save(); \
         Write-Output $lnkPath"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
    crate::noconsole::hide_console(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run PowerShell to create shortcut: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Failed to create desktop shortcut: {}", err.trim()));
    }
    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path_str.is_empty() {
        return Err("Could not confirm created shortcut path".to_string());
    }
    Ok(std::path::PathBuf::from(path_str))
}

/// Official download URLs (may be unreachable when offline).
pub const VC_X64: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
pub const VC_X86: &str = "https://aka.ms/vs/17/release/vc_redist.x86.exe";
pub const DOTNET8: &str =
    "https://dotnet.microsoft.com/en-us/download/dotnet/8.0/runtime?cid=getdotnetcore";
pub const DELTA_NFD: &str = "https://github.com/DRXiaoXi/DeltaNFD";

#[cfg(test)]
mod tests {
    use super::*;

    /// `nvidia-smi` output should parse cleanly while rejecting strings like `Not Supported`.
    #[test]
    fn the_driver_version_comes_from_nvidia_smi() {
        // Normal single-line vendor format.
        assert_eq!(parse_driver_version("621.14"), Some((621, 14)));
        // Multi-GPU outputs multiple lines; callers pass the first line.
        assert_eq!(parse_driver_version("621.14".trim()), Some((621, 14)));
        // Non-version echoes must be rejected.
        assert_eq!(parse_driver_version("Not Supported"), None);
        assert_eq!(parse_driver_version("N/A"), None);
        assert_eq!(parse_driver_version(""), None);
    }

    /// Driver versions must compare numerically rather than lexicographically.
    #[test]
    fn driver_versions_compare_as_numbers() {
        assert_eq!(parse_driver_version("621.14"), Some((621, 14)));
        assert_eq!(parse_driver_version("566.3"), Some((566, 3)));
        assert!(parse_driver_version("621.14") > parse_driver_version("621.9"), "14 > 9");
        assert!(parse_driver_version("621.14") > parse_driver_version("566.36"));
        assert!(parse_driver_version("630.0") > parse_driver_version("621.14"));
        assert_eq!(parse_driver_version("621"), None, "missing minor version is invalid");
        assert_eq!(parse_driver_version(""), None);
    }

    /// Both localized (e.g. Chinese) and English `powercfg /list` outputs should parse.
    #[test]
    fn the_plans_are_read_from_powercfg() {
        let text = "Existing Power Schemes (* Active)\r\n\
            Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (\u{5e73}\u{8861})\r\n\
            Power Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (\u{9ad8}\u{6027}\u{80fd}) *\r\n";
        let plans = parse_plans(text);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[1].0, "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        assert_eq!(plans[1].1, "\u{9ad8}\u{6027}\u{80fd}");
    }
}

//! The one-game-at-a-time guard: refuses to start VIctory while a VIctory or game process runs.
//! The process list comes from a `ProcessSource`, so the guard is tested with a fake list. When
//! the list cannot be read the launch is refused too: the guard never assumes that no game runs.

use std::io;
use std::process::Command;

/// Image names of the processes that mean a game is running.
pub const GAME_PROCESSES: [&str; 2] = ["victory.exe", "game_scarlett_master.exe"];

/// Kernel-level anti-cheat processes known to interfere with reading the 271 MB shader database (causing `0x80000003` breakpoint crashes shortly after launch).
pub const ACE_PROCESSES: &[&str] = &[
    "SGuard64.exe",
    "SGuardSvc64.exe",
    "SGuardUpdate64.exe",
    "ACE-Tray.exe",
    "ACE-Guard.exe",
    "AntiCheatExpert.exe",
];

/// Riot Vanguard kernel anti-cheat resident processes.
pub const VANGUARD_PROCESSES: &[&str] = &["vgc.exe", "vgtray.exe"];

/// Corresponding kernel anti-cheat service names (for `sc query`, catching drivers still running after tray exit).
const ACE_SERVICES: &[&str] = &["AntiCheatExpert Service", "ACE-BASE", "ACE-GAME"];
const VANGUARD_SERVICES: &[&str] = &["vgk", "vgc"];

pub const LABEL_ACE: &str = "Tencent ACE (SGuard / ACE-Guard)";
pub const LABEL_VANGUARD: &str = "Riot Vanguard";

/// Where the running process names come from.
pub trait ProcessSource {
    fn image_names(&self) -> io::Result<Vec<String>>;
}

/// The real list: `tasklist /FO CSV /NH`, which Windows ships (Proton may not: then the check fails
/// and the launch is refused, unless the user states the check is not needed).
pub struct Tasklist;

impl ProcessSource for Tasklist {
    fn image_names(&self) -> io::Result<Vec<String>> {
        #[cfg(windows)]
        {
            const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
            const INVALID_HANDLE_VALUE: isize = -1;
            #[repr(C)]
            struct ProcessEntry32W {
                dw_size: u32,
                cnt_usage: u32,
                th32_process_id: u32,
                th32_default_heap_id: usize,
                th32_module_id: u32,
                cnt_threads: u32,
                th32_parent_process_id: u32,
                pc_pri_class_base: i32,
                dw_flags: u32,
                sz_exe_file: [u16; 260],
            }
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut std::ffi::c_void;
                fn Process32FirstW(h_snapshot: *mut std::ffi::c_void, lppe: *mut ProcessEntry32W) -> i32;
                fn Process32NextW(h_snapshot: *mut std::ffi::c_void, lppe: *mut ProcessEntry32W) -> i32;
                fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
            }
            // Native Win32 process snapshot: < 1 ms, zero subprocesses, never stalls the UI thread.
            unsafe {
                let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if snap.is_null() || snap as isize == INVALID_HANDLE_VALUE {
                    return Err(io::Error::last_os_error());
                }
                let mut entry: ProcessEntry32W = std::mem::zeroed();
                entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
                let mut out = Vec::with_capacity(256);
                if Process32FirstW(snap, &mut entry) != 0 {
                    loop {
                        let len = entry
                            .sz_exe_file
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.sz_exe_file.len());
                        if len > 0 {
                            out.push(String::from_utf16_lossy(&entry.sz_exe_file[..len]));
                        }
                        if Process32NextW(snap, &mut entry) == 0 {
                            break;
                        }
                    }
                }
                CloseHandle(snap);
                return Ok(out);
            }
        }
        #[cfg(not(windows))]
        {
            let mut command = Command::new("tasklist");
            command.args(["/FO", "CSV", "/NH"]);
            let output = crate::noconsole::hide_console(&mut command).output()?;
            if !output.status.success() {
                return Err(io::Error::other(format!(
                    "tasklist exited with {}",
                    output.status
                )));
            }
            Ok(parse_tasklist_csv(&String::from_utf8_lossy(&output.stdout)))
        }
    }
}

/// The first field (image name) of each CSV line: `"victory.exe","1234",...`.
pub fn parse_tasklist_csv(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix('"')?;
            let end = rest.find('"')?;
            Some(rest[..end].to_string())
        })
        .collect()
}

/// Why a launch is refused.
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error("\"{0}\" is already running. Please close the game or VIctory first.")]
    GameRunning(String),
    #[error("Failed to read process list ({0}); launch aborted. You can skip this check in Advanced Settings.")]
    Unknown(String),
}

/// Checks whether the process is still alive: since the game is launched detached, the launcher relies on this to detect exit.
/// Returns `false` if the handle cannot be opened (process gone); treats query failure on a valid handle as still alive
/// so a transient permission error never reports a false exit.
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: status query only; handle is closed immediately.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return false;
        };
        let wait = WaitForSingleObject(handle, 0);
        let _ = CloseHandle(handle);
        wait != WAIT_OBJECT_0
    }
}

#[cfg(not(windows))]
pub fn alive(_pid: u32) -> bool {
    true
}

/// `Ok` when no game process runs; the names are compared without regard to case.
pub fn ensure_no_game_running(source: &impl ProcessSource) -> Result<(), GuardError> {
    let names = source
        .image_names()
        .map_err(|e| GuardError::Unknown(e.to_string()))?;
    match running_game(&names) {
        Some(name) => Err(GuardError::GameRunning(name)),
        None => Ok(()),
    }
}

/// The first game process in `names`, as listed in `GAME_PROCESSES`.
pub fn running_game(names: &[String]) -> Option<String> {
    names
        .iter()
        .find(|name| {
            GAME_PROCESSES
                .iter()
                .any(|game| game.eq_ignore_ascii_case(name.trim()))
        })
        .map(|name| name.trim().to_string())
}

/// Detects conflicting kernel anti-cheat processes from `tasklist` output (deduplicated, stable order).
pub fn detect_anticheat_in_processes(names: &[String]) -> Vec<&'static str> {
    let has = |targets: &[&str]| {
        names.iter().any(|name| {
            let trimmed = name.trim();
            targets
                .iter()
                .any(|target| target.eq_ignore_ascii_case(trimmed))
        })
    };
    let mut hits = Vec::new();
    if has(ACE_PROCESSES) {
        hits.push(LABEL_ACE);
    }
    if has(VANGUARD_PROCESSES) {
        hits.push(LABEL_VANGUARD);
    }
    hits
}

/// Returns true if `sc query <service>` output indicates the RUNNING state (code 4).
pub fn sc_query_is_running(output: &str) -> bool {
    output.lines().any(|line| {
        let upper = line.to_ascii_uppercase();
        upper.contains("RUNNING") && (upper.contains("STATE") || upper.contains(':'))
    })
}

fn service_running(name: &str) -> bool {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        const SC_MANAGER_CONNECT: u32 = 0x0001;
        const SERVICE_QUERY_STATUS: u32 = 0x0004;
        const SERVICE_RUNNING: u32 = 0x0000_0004;
        #[repr(C)]
        struct ServiceStatus {
            dw_service_type: u32,
            dw_current_state: u32,
            dw_controls_accepted: u32,
            dw_win32_exit_code: u32,
            dw_service_specific_exit_code: u32,
            dw_check_point: u32,
            dw_wait_hint: u32,
        }
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn OpenSCManagerW(machine: *const u16, db: *const u16, access: u32) -> *mut c_void;
            fn OpenServiceW(scm: *mut c_void, name: *const u16, access: u32) -> *mut c_void;
            fn QueryServiceStatus(svc: *mut c_void, status: *mut ServiceStatus) -> i32;
            fn CloseServiceHandle(handle: *mut c_void) -> i32;
        }
        // Native Win32 SCM query: < 0.2 ms, zero `sc.exe` subprocesses on the UI thread.
        unsafe {
            let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if scm.is_null() {
                return false;
            }
            let wide: Vec<u16> = std::ffi::OsStr::new(name)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let svc = OpenServiceW(scm, wide.as_ptr(), SERVICE_QUERY_STATUS);
            let running = if svc.is_null() {
                false
            } else {
                let mut status: ServiceStatus = std::mem::zeroed();
                let ok = QueryServiceStatus(svc, &mut status) != 0;
                CloseServiceHandle(svc);
                ok && status.dw_current_state == SERVICE_RUNNING
            };
            CloseServiceHandle(scm);
            return running;
        }
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("sc");
        cmd.args(["query", name]);
        let Ok(out) = crate::noconsole::hide_console(&mut cmd).output() else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        sc_query_is_running(&String::from_utf8_lossy(&out.stdout))
    }
}

/// Checks whether kernel anti-cheat drivers/services are currently RUNNING (never flags stopped leftovers).
pub fn detect_anticheat_services() -> Vec<&'static str> {
    let mut hits = Vec::new();
    if ACE_SERVICES.iter().any(|svc| service_running(svc)) {
        hits.push(LABEL_ACE);
    }
    if VANGUARD_SERVICES.iter().any(|svc| service_running(svc)) {
        hits.push(LABEL_VANGUARD);
    }
    hits
}

/// Combines process-list hits with service-query results into a deduplicated list of conflicting anti-cheats.
pub fn detect_anticheat_from_names(names: &[String]) -> Vec<String> {
    let mut hits: Vec<&'static str> = detect_anticheat_in_processes(names);
    for svc in detect_anticheat_services() {
        if !hits.contains(&svc) {
            hits.push(svc);
        }
    }
    hits.into_iter().map(str::to_string).collect()
}

/// Common high-VRAM background apps (live wallpapers / recorders); gentle warning only, never force-killed.
const VRAM_HOG_GROUPS: &[(&str, &[&str])] = &[
    ("Wallpaper Engine", &["wallpaper32.exe", "wallpaper64.exe", "ui32.exe"]),
    ("Lively Wallpaper", &["Lively.exe"]),
    ("OBS Studio", &["obs64.exe", "obs32.exe"]),
    ("Bandicam", &["bdcam.exe"]),
];

/// Identifies common high-VRAM background apps from process names (deduplicated, stable order).
pub fn detect_vram_hogs_in_processes(names: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    for (label, targets) in VRAM_HOG_GROUPS {
        let found = names.iter().any(|name| {
            let trimmed = name.trim();
            targets
                .iter()
                .any(|target| target.eq_ignore_ascii_case(trimmed))
        });
        if found {
            hits.push((*label).to_string());
        }
    }
    hits
}

/// Runs a single `tasklist` to detect both conflicting kernel anti-cheats and common high-VRAM background apps.
pub fn detect_environment_processes() -> (Vec<String>, Vec<String>) {
    let names = Tasklist.image_names().unwrap_or_default();
    let anticheat = detect_anticheat_from_names(&names);
    let vram_hogs = detect_vram_hogs_in_processes(&names);
    (anticheat, vram_hogs)
}

/// Full check for whether Tencent ACE or Riot Vanguard kernel anti-cheat is currently running.
pub fn detect_running_anticheat() -> Vec<String> {
    let names = Tasklist.image_names().unwrap_or_default();
    detect_anticheat_from_names(&names)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(io::Result<Vec<String>>);

    impl ProcessSource for Fake {
        fn image_names(&self) -> io::Result<Vec<String>> {
            match &self.0 {
                Ok(names) => Ok(names.clone()),
                Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
            }
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_the_first_csv_field_of_each_line() {
        let text = "\"explorer.exe\",\"1200\",\"Console\",\"1\",\"120,000 K\"\r\n\"victory.exe\",\"77\",\"Console\",\"1\",\"9 K\"\r\n";
        assert_eq!(
            parse_tasklist_csv(text),
            vec!["explorer.exe", "victory.exe"]
        );
    }

    #[test]
    fn ignores_lines_that_are_not_csv_records() {
        assert_eq!(
            parse_tasklist_csv("INFO: No tasks are running.\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_running_victory_or_game_blocks_the_launch() {
        let fake = Fake(Ok(names(&["explorer.exe", "Victory.EXE"])));
        assert!(matches!(
            ensure_no_game_running(&fake),
            Err(GuardError::GameRunning(name)) if name == "Victory.EXE"
        ));
        let game = Fake(Ok(names(&["game_scarlett_master.exe"])));
        assert!(ensure_no_game_running(&game).is_err());
    }

    #[test]
    fn no_game_process_lets_the_launch_go() {
        let fake = Fake(Ok(names(&["explorer.exe", "notvictory.exe"])));
        assert!(ensure_no_game_running(&fake).is_ok());
    }

    #[test]
    fn an_unreadable_process_list_refuses_the_launch() {
        let fake = Fake(Err(io::Error::other("no tasklist")));
        assert!(matches!(
            ensure_no_game_running(&fake),
            Err(GuardError::Unknown(_))
        ));
    }

    #[test]
    fn detects_ace_and_vanguard_processes_without_duplicates() {
        assert!(detect_anticheat_in_processes(&names(&["explorer.exe", "steam.exe"])).is_empty());
        assert_eq!(
            detect_anticheat_in_processes(&names(&["sguard64.exe", "SGuardSvc64.exe"])),
            vec![LABEL_ACE]
        );
        assert_eq!(
            detect_anticheat_in_processes(&names(&["VGC.EXE", "ACE-Guard.exe"])),
            vec![LABEL_ACE, LABEL_VANGUARD]
        );
    }

    #[test]
    fn sc_query_parser_distinguishes_running_from_stopped() {
        let running = "SERVICE_NAME: vgk\r\n        TYPE : 1  KERNEL_DRIVER\r\n        STATE : 4  RUNNING\r\n";
        let stopped = "SERVICE_NAME: vgk\r\n        STATE : 1  STOPPED\r\n";
        assert!(sc_query_is_running(running));
        assert!(!sc_query_is_running(stopped));
    }
}

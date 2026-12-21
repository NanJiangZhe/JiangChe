//! Pre-launch memory cleanup: trims process working sets, flushes the file cache, and purges standby lists.
//!
//! Returns idle pages and standby memory back to the OS before the game starts - most helpful when
//! browsers or background apps hold significant RAM. Ported from the author's MemoryCleaner
//! (`MemoryOptimizer.cs`, trimming per-process to avoid disrupting the game).
//!
//! Best-effort: processes that cannot be opened or adjusted are silently skipped so cleanup never blocks launch.

/// Result of a memory cleanup pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Bytes of physical memory reclaimed (primarily from the standby list).
    pub freed: u64,
    /// Available physical memory after cleanup.
    pub available: u64,
    /// Number of processes trimmed.
    pub trimmed: u32,
    /// Total physical RAM.
    pub total_phys: u64,
    /// Commit limit (physical RAM + page file).
    pub commit_limit: u64,
    /// Remaining commit headroom.
    pub commit_free: u64,
}

impl Outcome {
    /// Human-readable summary line: e.g. `Freed 3.2 GB - Available 12.4 GB - Commit free 30.1 GB (limit 34.2 GB)`.
    pub fn line(&self) -> String {
        format!(
            "Freed {} - Available {} - Commit free {} (limit {}) - Trimmed {} processes",
            crate::manifest::format_bytes(self.freed),
            crate::manifest::format_bytes(self.available),
            crate::manifest::format_bytes(self.commit_free),
            crate::manifest::format_bytes(self.commit_limit),
            self.trimmed
        )
    }

    /// Warns if the page file is too small or disabled.
    ///
    /// This engine commits several GB at once (4K render-target heaps alone can take 8 GB).
    /// Exhausting commit causes `0xc000012d` where even WerFault cannot launch.
    pub fn commit_warning(&self) -> Option<String> {
        if self.commit_limit == 0 || self.total_phys == 0 {
            return None;
        }
        let slack = self.commit_limit.saturating_sub(self.total_phys);
        if slack < 512 << 20 {
            return Some(format!(
                "Page file is nearly disabled: commit limit {} is only {} above physical RAM. \
                 This engine commits several GB and may exit with 0xc000012d (out of commit) at 4K / RT. \
                 Open Settings -> System -> About -> Advanced system settings -> Performance Settings -> \
                 Advanced -> Virtual memory Change, select \"System managed size\", and reboot.",
                crate::manifest::format_bytes(self.commit_limit),
                crate::manifest::format_bytes(slack)
            ));
        }
        if self.commit_free < 2 << 30 {
            return Some(format!(
                "Only {} of commit memory remaining (4K needs several GB at startup). \
                 Close browsers/other games or increase virtual memory to avoid 0xc000012d.",
                crate::manifest::format_bytes(self.commit_free)
            ));
        }
        None
    }
}

/// System processes skipped to avoid screen flicker, tray redraws, or desktop hiccups.
const PROTECTED: [&str; 13] = [
    "System",
    "Idle",
    "Registry",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "lsm",
    "svchost",
    "fontdrvhost",
    "dwm",
];

/// Runs a memory cleanup pass; returns `Err` only if processes cannot be enumerated at all.
pub fn clean() -> Result<Outcome, String> {
    platform::clean()
}

/// Physical RAM in whole GB (rounded down), or 0 if unavailable.
#[cfg(windows)]
pub fn physical_gb() -> u32 {
    (platform::figures().1 / (1 << 30)) as u32
}

/// Physical RAM in whole GB (rounded down), or 0 if unavailable.
#[cfg(not(windows))]
pub fn physical_gb() -> u32 {
    0
}

/// Startup notice when the page file is missing or nearly disabled.
///
/// VRAM spillover on 8 GB GPUs hits system commit; without a page file that triggers `0xc000012d`.
#[cfg(windows)]
pub fn page_file_warning() -> Option<String> {
    let (_, total, limit, _) = platform::figures();
    if total == 0 || limit == 0 {
        return None;
    }
    let slack = limit.saturating_sub(total);
    (slack < 1 << 30).then(|| {
        format!(
            "Page file is missing or nearly disabled (commit limit is only {} above physical RAM). \
             VRAM overflow on 8 GB GPUs consumes system commit and exits with 0xc000012d when exhausted. \
             Open Settings -> System -> About -> Advanced system settings -> Performance Settings -> \
             Advanced -> Virtual memory, set \"System managed size\", and reboot.",
            crate::manifest::format_bytes(slack)
        )
    })
}

#[cfg(not(windows))]
pub fn page_file_warning() -> Option<String> {
    None
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    use super::{Outcome, PROTECTED};

    type Handle = *mut c_void;
    type Bool = i32;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const SE_PRIVILEGE_ENABLED: u32 = 0x0002;

    /// `SystemInformationClass` values for file cache, memory list, registry reconcile, and page combining.
    const SYSTEM_FILE_CACHE_INFORMATION_EX: i32 = 81;
    const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
    const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: i32 = 155;
    const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: i32 = 130;

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[repr(C)]
    struct Luid {
        low: u32,
        high: i32,
    }

    #[repr(C)]
    struct LuidAndAttributes {
        luid: Luid,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenPrivileges {
        count: u32,
        privilege: LuidAndAttributes,
    }

    #[repr(C)]
    struct FileCacheInformationEx {
        current_size: usize,
        peak_size: usize,
        page_fault_count: usize,
        minimum_working_set: usize,
        maximum_working_set: usize,
        current_size_including_transition: usize,
        peak_size_including_transition: usize,
        transition_repurpose_count: usize,
        flags: usize,
    }

    #[repr(C)]
    struct CombineInformationEx {
        handle: *mut c_void,
        pages_combined: usize,
        flags: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn OpenProcess(access: u32, inherit: Bool, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> Bool;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> Bool;
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> Bool;
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn EnumProcesses(pids: *mut u32, bytes: u32, needed: *mut u32) -> Bool;
        fn EmptyWorkingSet(process: Handle) -> Bool;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> Bool;
        fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut Luid) -> Bool;
        fn AdjustTokenPrivileges(
            token: Handle,
            disable_all: Bool,
            new_state: *const TokenPrivileges,
            buffer: u32,
            previous: *mut TokenPrivileges,
            returned: *mut u32,
        ) -> Bool;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSetSystemInformation(class: i32, info: *mut c_void, length: u32) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Enables `SeProfileSingleProcessPrivilege` and `SeIncreaseQuotaPrivilege` (required for standby purge).
    /// Silently skipped without elevation; working-set trimming still runs.
    fn privileges() {
        for name in [
            "SeProfileSingleProcessPrivilege",
            "SeIncreaseQuotaPrivilege",
        ] {
            let mut token: Handle = std::ptr::null_mut();
            // SAFETY: standard Win32 calls; failures are safely skipped.
            unsafe {
                if OpenProcessToken(
                    GetCurrentProcess(),
                    TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                    &mut token,
                ) == 0
                {
                    continue;
                }
                let mut luid = Luid { low: 0, high: 0 };
                let name = wide(name);
                if LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) != 0 {
                    let state = TokenPrivileges {
                        count: 1,
                        privilege: LuidAndAttributes {
                            luid,
                            attributes: SE_PRIVILEGE_ENABLED,
                        },
                    };
                    AdjustTokenPrivileges(
                        token,
                        0,
                        &state,
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    );
                }
                CloseHandle(token);
            }
        }
    }

    fn available() -> u64 {
        figures().0
    }

    /// Returns `(avail_phys, total_phys, commit_limit, commit_free)`.
    pub(super) fn figures() -> (u64, u64, u64, u64) {
        let mut status = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        // SAFETY: struct layout matches Win32 definition and `length` is initialized.
        unsafe {
            if GlobalMemoryStatusEx(&mut status) == 0 {
                (0, 0, 0, 0)
            } else {
                // `total_page_file` is the commit limit; `avail_page_file` is available commit.
                (
                    status.avail_phys,
                    status.total_phys,
                    status.total_page_file,
                    status.avail_page_file,
                )
            }
        }
    }

    /// Process image name without `.exe`, or empty string if inaccessible.
    fn image_name(process: Handle) -> String {
        let mut buffer = [0u16; 520];
        let mut size = buffer.len() as u32;
        // SAFETY: buffer lives on the stack and `size` holds its capacity.
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        if ok == 0 {
            return String::new();
        }
        let text = String::from_utf16_lossy(&buffer[..size as usize]);
        text.rsplit(['\\', '/'])
            .next()
            .unwrap_or(&text)
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .to_string()
    }

    fn trim_all() -> u32 {
        let mut pids = vec![0u32; 4096];
        let mut needed = 0u32;
        // SAFETY: `bytes` matches the buffer capacity in bytes.
        let ok = unsafe {
            EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * 4) as u32,
                &mut needed,
            )
        };
        if ok == 0 {
            return 0;
        }
        let count = (needed as usize / 4).min(pids.len());
        let me = unsafe { GetCurrentProcessId() };
        let mut trimmed = 0;
        for &pid in &pids[..count] {
            if pid == 0 || pid == me {
                continue;
            }
            // SAFETY: handle is closed immediately after use; inaccessible processes are skipped.
            unsafe {
                let process = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                    0,
                    pid,
                );
                if process.is_null() {
                    continue;
                }
                let name = image_name(process);
                if !name.is_empty()
                    && (PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(&name))
                        || name.eq_ignore_ascii_case("MemoryCleaner"))
                {
                    CloseHandle(process);
                    continue;
                }
                if EmptyWorkingSet(process) != 0 {
                    trimmed += 1;
                }
                CloseHandle(process);
            }
        }
        trimmed
    }

    /// File cache: setting `MaximumWorkingSet = usize::MAX` triggers trimming.
    fn flush_file_cache() {
        let mut info = FileCacheInformationEx {
            current_size: 0,
            peak_size: 0,
            page_fault_count: 0,
            minimum_working_set: 0,
            maximum_working_set: usize::MAX,
            current_size_including_transition: 0,
            peak_size_including_transition: 0,
            transition_repurpose_count: 0,
            flags: 0,
        };
        // SAFETY: passes valid struct pointer and size matching the undocumented info class.
        unsafe {
            NtSetSystemInformation(
                SYSTEM_FILE_CACHE_INFORMATION_EX,
                &mut info as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<FileCacheInformationEx>() as u32,
            );
        }
    }

    /// `3` = modified page list, `4` = standby list, `5` = low-priority standby list.
    fn purge_memory_lists() {
        for value in [3i32, 4, 5] {
            let mut info = value;
            // SAFETY: this info class takes a single i32 command value.
            unsafe {
                NtSetSystemInformation(
                    SYSTEM_MEMORY_LIST_INFORMATION,
                    &mut info as *mut _ as *mut std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }
    }

    fn reconcile_and_combine() {
        // SAFETY: registry reconciliation takes no payload; combine takes a zeroed struct.
        unsafe {
            NtSetSystemInformation(
                SYSTEM_REGISTRY_RECONCILIATION_INFORMATION,
                std::ptr::null_mut(),
                0,
            );
            let mut info = CombineInformationEx {
                handle: std::ptr::null_mut(),
                pages_combined: 0,
                flags: 0,
            };
            NtSetSystemInformation(
                SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION,
                &mut info as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<CombineInformationEx>() as u32,
            );
        }
    }

    pub fn clean() -> Result<Outcome, String> {
        privileges();
        let before = available();
        let trimmed = trim_all();
        flush_file_cache();
        purge_memory_lists();
        reconcile_and_combine();
        let (after, total_phys, commit_limit, commit_free) = figures();
        Ok(Outcome {
            freed: after.saturating_sub(before),
            available: after,
            trimmed,
            total_phys,
            commit_limit,
            commit_free,
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Outcome;

    pub fn clean() -> Result<Outcome, String> {
        Err("Memory cleanup is only supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_what_was_freed() {
        let outcome = Outcome {
            freed: 3 * 1024 * 1024 * 1024,
            available: 12 * 1024 * 1024 * 1024,
            trimmed: 87,
            total_phys: 16 * 1024 * 1024 * 1024,
            commit_limit: 40 * 1024 * 1024 * 1024,
            commit_free: 30 * 1024 * 1024 * 1024,
        };
        let line = outcome.line();
        assert!(line.contains("3.0 GB"), "{line}");
        assert!(line.contains("12.0 GB"), "{line}");
        assert!(line.contains("87"), "{line}");
        // Include commit free/limit so 0xc000012d diagnostics are clear.
        assert!(line.contains("30.0 GB") && line.contains("40.0 GB"), "{line}");
        assert!(outcome.commit_warning().is_none(), "no warning when commit headroom is ample");
    }

    /// Disabled/tiny page file must be flagged with guidance on enabling virtual memory.
    #[test]
    fn no_page_file_is_called_out() {
        let outcome = Outcome {
            freed: 0,
            available: 4 * 1024 * 1024 * 1024,
            trimmed: 10,
            total_phys: 16 * 1024 * 1024 * 1024,
            commit_limit: 16 * 1024 * 1024 * 1024 + (100 << 20),
            commit_free: 3 * 1024 * 1024 * 1024,
        };
        let warning = outcome.commit_warning().expect("should warn on missing page file");
        assert!(warning.contains("0xc000012d"), "{warning}");
        assert!(warning.contains("Virtual memory"), "{warning}");
    }

    /// Low remaining commit should also warn even when a page file exists.
    #[test]
    fn little_commit_left_is_called_out() {
        let outcome = Outcome {
            freed: 0,
            available: 1 << 30,
            trimmed: 10,
            total_phys: 16 << 30,
            commit_limit: 40 << 30,
            commit_free: 1 << 30,
        };
        assert!(outcome.commit_warning().is_some_and(|text| text.contains("0xc000012d")));
    }

    /// Live cleanup should succeed and report positive memory statistics.
    #[cfg(windows)]
    #[test]
    fn cleaning_reports_the_memory_it_left() {
        let outcome = clean().expect("clean");
        assert!(outcome.available > 0, "available memory should be readable");
        assert!(outcome.trimmed > 0, "should trim at least some processes");
        assert!(outcome.commit_limit > 0, "commit limit should be readable");
        assert!(outcome.commit_limit >= outcome.total_phys, "commit limit must be >= physical RAM");
    }
}

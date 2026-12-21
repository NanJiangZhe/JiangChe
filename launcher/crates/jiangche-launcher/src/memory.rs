//! 启动前清一次内存：修剪各进程的工作集、刷文件缓存、清待机列表。
//!
//! 玩法是「进游戏前把别的东西占着的闲置内存还回系统」，不是魔法——它改变的是**待机列表**和
//! 各进程已映射但长期没碰的页，所以对「显存/内存被浏览器和启动器自己吃满」这种情况最有效。
//! 移植自作者自己的 MemoryCleaner（`MemoryOptimizer.cs`，逐进程修剪以避免误伤游戏进程）。
//!
//! 全部是尽力而为：拿不到权限、某个进程打不开，都跳过，不报错——清理失败不该挡住进游戏。

/// 一次清理的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// 可用物理内存增加了多少字节（待机列表被还回来的部分）。
    pub freed: u64,
    /// 清理后的可用物理内存。
    pub available: u64,
    /// 修剪了几个进程。
    pub trimmed: u32,
    /// 物理内存总量。
    pub total_phys: u64,
    /// 提交上限（物理内存 + 页面文件）。
    pub commit_limit: u64,
    /// 还能提交多少。
    pub commit_free: u64,
}

impl Outcome {
    /// 给人看的一行：`释放 3.2 GB · 现在可用 12.4 GB · 提交可用 30.1 GB（上限 34.2 GB）`。
    pub fn line(&self) -> String {
        format!(
            "释放 {} · 现在可用 {} · 提交可用 {}（上限 {}）· 修剪了 {} 个进程",
            crate::manifest::format_bytes(self.freed),
            crate::manifest::format_bytes(self.available),
            crate::manifest::format_bytes(self.commit_free),
            crate::manifest::format_bytes(self.commit_limit),
            self.trimmed
        )
    }

    /// 页面文件太小（或者干脆关掉）时给一句实话。
    ///
    /// 这个引擎一次会提交好几个 GB（4K 的渲染目标堆就是 8 GB 一次提交）。提交用尽时
    /// Windows 报的是 `0xc000012d`，连错误报告程序 WerFault 都起不来——玩家看到的
    /// 就是「应用程序无法正常启动(0xc000012d)」，看起来像程序坏了，其实是虚拟内存不够。
    pub fn commit_warning(&self) -> Option<String> {
        if self.commit_limit == 0 || self.total_phys == 0 {
            return None;
        }
        let slack = self.commit_limit.saturating_sub(self.total_phys);
        if slack < 512 << 20 {
            return Some(format!(
                "页面文件几乎没有：提交上限 {} 只比物理内存多 {}。这款引擎一次要提交几个 GB，\
                 4K / 光追时会以 0xc000012d（提交限额用尽）退出。\
                 设置 → 系统 → 系统信息 → 高级系统设置 → 性能「设置」→ 高级 → 虚拟内存「更改」，\
                 选「系统管理的大小」，重启后再试。",
                crate::manifest::format_bytes(self.commit_limit),
                crate::manifest::format_bytes(slack)
            ));
        }
        if self.commit_free < 2 << 30 {
            return Some(format!(
                "提交内存只剩 {}（4K 一开局就要几个 GB）：先关掉浏览器/其它游戏，\
                 或者把虚拟内存改大一点，否则会报 0xc000012d。",
                crate::manifest::format_bytes(self.commit_free)
            ));
        }
        None
    }
}

/// 名字里的这些进程不碰：碰了会闪屏、托盘重画，甚至让桌面卡一下。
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

/// 清一次内存。失败只可能是「完全没法枚举进程」，那种情况返回 `Err`。
pub fn clean() -> Result<Outcome, String> {
    platform::clean()
}

/// 物理内存（GB，向下取整）；读不到时 0。
#[cfg(windows)]
pub fn physical_gb() -> u32 {
    (platform::figures().1 / (1 << 30)) as u32
}

/// 物理内存（GB，向下取整）；读不到时 0。
#[cfg(not(windows))]
pub fn physical_gb() -> u32 {
    0
}

/// 启动时的一句话：这台机器几乎没有页面文件。
///
/// 8 GB 卡的显存一溢出就落到共享内存，也就是占系统提交。页面文件关掉时提交上限≈物理内存，
/// 一顶穿就是 `0xc000012d`（连 WerFault 都起不来）。这条挂在启动提示上，玩家不用翻控制台。
#[cfg(windows)]
pub fn page_file_warning() -> Option<String> {
    let (_, total, limit, _) = platform::figures();
    if total == 0 || limit == 0 {
        return None;
    }
    let slack = limit.saturating_sub(total);
    (slack < 1 << 30).then(|| {
        format!(
            "这台机器没有（或几乎没有）页面文件，提交上限只比物理内存多 {}：\
             8 GB 卡显存溢出时会占系统内存，提交用尽就以 0xc000012d 退出。\
             设置 → 系统 → 系统信息 → 高级系统设置 → 性能「设置」→ 高级 → 虚拟内存，\
             改成「系统管理的大小」后重启。",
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

    /// `SystemInformationClass`：文件缓存工作集 / 内存列表 / 注册表协调 / 合并物理内存。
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

    /// 打开 `SeProfileSingleProcessPrivilege` 和 `SeIncreaseQuotaPrivilege`：清待机列表要它。
    /// 没有管理员权限时会失败——那就不清待机列表，修剪工作集照样做。
    fn privileges() {
        for name in [
            "SeProfileSingleProcessPrivilege",
            "SeIncreaseQuotaPrivilege",
        ] {
            let mut token: Handle = std::ptr::null_mut();
            // SAFETY: 全部是 Win32 调用的常规参数；失败就跳过。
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

    /// `(可用物理内存, 物理内存总量, 提交上限, 可提交)`。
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
        // SAFETY: 结构体按 Win32 的定义排布，长度字段已填好。
        unsafe {
            if GlobalMemoryStatusEx(&mut status) == 0 {
                (0, 0, 0, 0)
            } else {
                // `total_page_file` 就是提交上限，`avail_page_file` 是还能提交的量。
                (
                    status.avail_phys,
                    status.total_phys,
                    status.total_page_file,
                    status.avail_page_file,
                )
            }
        }
    }

    /// 进程的映像名（不带 .exe）；打不开就是空。
    fn image_name(process: Handle) -> String {
        let mut buffer = [0u16; 520];
        let mut size = buffer.len() as u32;
        // SAFETY: 缓冲区在栈上，size 是它的容量。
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
        // SAFETY: 缓冲区长度按字节给，EnumProcesses 只写这一块。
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
            // SAFETY: 句柄用完即关；打不开（系统进程、别的用户）就跳过。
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

    /// 文件缓存：`MaximumWorkingSet = -1` 让它自己缩回去。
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
        // SAFETY: 传的是这个结构体的地址和长度，类号按未文档化的约定。
        unsafe {
            NtSetSystemInformation(
                SYSTEM_FILE_CACHE_INFORMATION_EX,
                &mut info as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<FileCacheInformationEx>() as u32,
            );
        }
    }

    /// `3` 修改页列表、`4` 待机列表、`5` 低优先级待机列表。
    fn purge_memory_lists() {
        for value in [3i32, 4, 5] {
            let mut info = value;
            // SAFETY: 这个类就收一个 int。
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
        // SAFETY: 这两个类都不收参数（或收一个全零的结构体）。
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
        Err("只有 Windows 能清内存".to_string())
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
        // 「提交可用 / 上限」必须写在这行里：0xc000012d 的时候只有这组数字能说明问题。
        assert!(line.contains("30.0 GB") && line.contains("40.0 GB"), "{line}");
        assert!(outcome.commit_warning().is_none(), "提交宽裕时不该多嘴");
    }

    /// 页面文件关掉（提交上限 ≈ 物理内存）要直接被点名，并给出改虚拟内存的路径。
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
        let warning = outcome.commit_warning().expect("应当提示页面文件不足");
        assert!(warning.contains("0xc000012d"), "{warning}");
        assert!(warning.contains("虚拟内存"), "{warning}");
    }

    /// 提交快用完（还有页面文件，但只剩一点）也要说。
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

    /// 真清一次：至少不该报错，而且能报出「可用多少」。
    #[cfg(windows)]
    #[test]
    fn cleaning_reports_the_memory_it_left() {
        let outcome = clean().expect("clean");
        assert!(outcome.available > 0, "可用内存应当读得到");
        assert!(outcome.trimmed > 0, "总该修剪到几个进程");
        assert!(outcome.commit_limit > 0, "提交上限应当读得到");
        assert!(outcome.commit_limit >= outcome.total_phys, "提交上限不该小于物理内存");
    }
}

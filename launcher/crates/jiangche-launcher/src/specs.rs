//! 这台机器的硬件画像：CPU 型号与线程数、内存、显卡名与显存。
//!
//! 只做「读一次、算一次」的事，纯函数部分（分档、评分）在 `advice` 里，方便测试。

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

/// 系统内部版本号（`CurrentBuildNumber`）：22000 起是 Windows 11。
///
/// 引擎要求 Windows 11 的 Direct3D 12（Shader Model 6.6 + 可直接索引的描述符堆），
/// Windows 10 自带的 D3D12 没有它，一启动就会以退出代码 3 报「cannot run the translated shaders」。
pub fn windows_build() -> Option<u32> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const VALUE: &str = "CurrentBuildNumber";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 64];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: 两个字符串是本函数里的 NUL 结尾宽字符；缓冲区与长度一致。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len]).trim().parse().ok()
}

/// 这台机器的大致规格（覆盖 CPU 型号、物理核/逻辑线程、内存）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Specs {
    /// 压缩后的短型号，例如 `i5-12490F`；读不到时是 `未知 CPU`。
    pub cpu: String,
    /// 完整 CPU 型号字符串（例如 `12th Gen Intel(R) Core(TM) i5-12490F`）。
    pub cpu_full: String,
    /// 物理核心数（通过 Win32 `GetLogicalProcessorInformationEx` 精确读取）。
    pub physical_cores: usize,
    /// 逻辑线程数。
    pub threads: usize,
    /// 已安装内存（GB，四舍五入）。
    pub ram_gb: u32,
    /// 主显示器原生宽度（像素），读不到时为 0。
    pub screen_width: u32,
    /// 主显示器原生高度（像素），读不到时为 0。
    pub screen_height: u32,
}

/// 读 CPU 型号、物理核心、逻辑线程、内存与主显示器分辨率；显卡部分由 `host::Adapter` 提供。
pub fn read() -> Specs {
    let raw_cpu = cpu_name().unwrap_or_else(|| "未知 CPU".to_string());
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let physical_cores = physical_core_count().unwrap_or_else(|| (threads / 2).max(1));
    let (screen_width, screen_height) = primary_screen_size();
    Specs {
        cpu: short_cpu_name(&raw_cpu),
        cpu_full: raw_cpu,
        physical_cores,
        threads,
        // 16 GiB 的机器只报 15.x（硬件保留），四舍五入回 16，免得玩家以为自己少了一条内存。
        ram_gb: ram_bytes().map_or(0, |b| round_gb(b)),
        screen_width,
        screen_height,
    }
}

fn primary_screen_size() -> (u32, u32) {
    // SAFETY: GetSystemMetrics 是无状态纯查询 Win32 API。
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    if w > 0 && h > 0 {
        (w as u32, h as u32)
    } else {
        (0, 0)
    }
}

/// 通过 Win32 `GetLogicalProcessorInformationEx(RelationProcessorCore)` 统计精确物理核心数。
fn physical_core_count() -> Option<usize> {
    let mut len = 0u32;
    // 第一次调用获取所需字节长度。
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
            &mut len,
        )
    };
    if ok.is_err() {
        return None;
    }
    let mut count = 0usize;
    let mut offset = 0usize;
    let total = len as usize;
    while offset + std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= total {
        // SAFETY: `buf` 按 API 返回的 `Size` 步进，对齐由 Windows 保证。
        let info = unsafe {
            &*(buf.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
        };
        if info.Size == 0 {
            break;
        }
        if info.Relationship == RelationProcessorCore {
            count += 1;
        }
        offset += info.Size as usize;
    }
    (count > 0).then_some(count)
}

/// 字节换成「人类说的 GB」：`8 GiB` 的卡被驱动报成 7.6 GiB，也应当显示 8。
pub fn round_gb(bytes: u64) -> u32 {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    (bytes as f64 / GB).round() as u32
}

/// `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString`。
fn cpu_name() -> Option<String> {
    const KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    const VALUE: &str = "ProcessorNameString";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 256];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: 两个字符串是本函数里的 NUL 结尾宽字符；缓冲区与长度一致。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return std::env::var("PROCESSOR_IDENTIFIER").ok();
    }
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn ram_bytes() -> Option<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: 结构体长度按 API 要求填好，指针在调用期间有效。
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullTotalPhys)
}

/// 把 `Intel(R) Core(TM) i5-12490F CPU @ 3.00GHz` 压成 `i5-12490F`：界面上一行放得下，
/// 评分也只看型号里的代号。读不出来就原样返回。
pub fn short_cpu_name(full: &str) -> String {
    let cleaned = full
        .replace("(R)", " ")
        .replace("(TM)", " ")
        .replace("(tm)", " ")
        .replace("CPU", " ")
        .replace("@", " ");
    let is_filler = |word: &str| {
        matches!(
            word,
            "Intel" | "Core" | "AMD" | "Ryzen" | "Processor" | "GenuineIntel" | "AuthenticAMD"
        ) || word.ends_with("-Core")
            || word.ends_with("GHz")
            || word.chars().all(|c| c == ' ')
    };
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let useful: Vec<&str> = words.iter().copied().filter(|w| !is_filler(w)).collect();
    if useful.is_empty() {
        return full.trim().to_string();
    }
    // 带横杠的型号自己就完整：i5-12490F / R7-5800X3D。
    if let Some(model) = useful.iter().find(|w| w.contains('-')) {
        return (*model).to_string();
    }
    // Ultra 9 285K：前缀有意义，整段留着。
    if useful[0].eq_ignore_ascii_case("Ultra") {
        return useful.join(" ");
    }
    // Ryzen 7 5800X3D → R7 5800X3D：短，又分得清是我哪一档。
    let last = useful[useful.len() - 1];
    if useful.len() >= 2 && full.contains("Ryzen") {
        let family = useful[useful.len() - 2];
        return format!("R{family} {last}");
    }
    last.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_shortened_to_the_model() {
        assert_eq!(
            short_cpu_name("Intel(R) Core(TM) i5-12490F CPU @ 3.00GHz"),
            "i5-12490F"
        );
        assert_eq!(
            short_cpu_name("AMD Ryzen 7 5800X3D 8-Core Processor"),
            "R7 5800X3D"
        );
        assert_eq!(
            short_cpu_name("Intel(R) Core(TM) Ultra 9 285K"),
            "Ultra 9 285K"
        );
        assert_eq!(short_cpu_name(""), "");
    }

    #[test]
    fn gibibytes_are_rounded_the_way_people_say_them() {
        assert_eq!(round_gb(8_187_428_864), 8, "8 GB 卡被报成 7.6 GiB");
        assert_eq!(round_gb(17_179_869_184), 16);
        assert_eq!(round_gb(34_359_738_368), 32);
        assert_eq!(round_gb(0), 0);
    }

    #[test]
    fn the_windows_build_is_read_or_absent() {
        // 这台机器上一定有值；读不到时返回 None 而不是 panic，界面按「无法确认」处理。
        if let Some(build) = windows_build() {
            assert!(build > 10_000, "内部版本号不像是版本号：{build}");
        }
    }

    #[test]
    fn reading_the_machine_does_not_panic() {
        let specs = read();
        assert!(specs.threads >= 1);
        assert!(!specs.cpu.is_empty());
    }
}

//! Hardware profile for this machine: CPU model and thread count, RAM, GPU name and VRAM.
//!
//! Only handles reading/computing once; pure tiering/scoring logic lives in `advice` for easy testing.

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

/// Windows build number (`CurrentBuildNumber`): 22000+ is Windows 11.
///
/// The engine requires Windows 11's Direct3D 12 (Shader Model 6.6 + directly indexed descriptor heaps).
/// Windows 10's built-in D3D12 lacks it and exits on launch with code 3 ("cannot run the translated shaders").
pub fn windows_build() -> Option<u32> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const VALUE: &str = "CurrentBuildNumber";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 64];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: both strings are NUL-terminated wide literals local to this function; buffer matches size.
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

/// Approximate machine specs (CPU model, physical cores / logical threads, RAM).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Specs {
    /// Shortened model string, e.g. `i5-12490F`; `Unknown CPU` if unreadable.
    pub cpu: String,
    /// Full CPU model string (e.g. `12th Gen Intel(R) Core(TM) i5-12490F`).
    pub cpu_full: String,
    /// Physical core count (read accurately via Win32 `GetLogicalProcessorInformationEx`).
    pub physical_cores: usize,
    /// Logical thread count.
    pub threads: usize,
    /// Installed RAM (GB, rounded).
    pub ram_gb: u32,
    /// Primary monitor native width in pixels, 0 if unreadable.
    pub screen_width: u32,
    /// Primary monitor native height in pixels, 0 if unreadable.
    pub screen_height: u32,
}

/// Reads CPU model, physical cores, logical threads, RAM, and primary display resolution; GPU info comes from `host::Adapter`.
pub fn read() -> Specs {
    let raw_cpu = cpu_name().unwrap_or_else(|| "Unknown CPU".to_string());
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
        // 16 GiB machines report 15.x due to hardware reservation; round back up to 16 so it looks expected.
        ram_gb: ram_bytes().map_or(0, |b| round_gb(b)),
        screen_width,
        screen_height,
    }
}

fn primary_screen_size() -> (u32, u32) {
    // SAFETY: GetSystemMetrics is a stateless read-only Win32 query.
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    if w > 0 && h > 0 {
        (w as u32, h as u32)
    } else {
        (0, 0)
    }
}

/// Counts exact physical cores via Win32 `GetLogicalProcessorInformationEx(RelationProcessorCore)`.
fn physical_core_count() -> Option<usize> {
    let mut len = 0u32;
    // First call retrieves the required buffer size in bytes.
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
        // SAFETY: `buf` advances by the API-returned `Size`, with alignment guaranteed by Windows.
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

/// Converts bytes to human-spoken GB: an 8 GiB card reported as 7.6 GiB should still display as 8.
pub fn round_gb(bytes: u64) -> u32 {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    (bytes as f64 / GB).round() as u32
}

/// Reads `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString`.
fn cpu_name() -> Option<String> {
    const KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    const VALUE: &str = "ProcessorNameString";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 256];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: both strings are NUL-terminated wide literals local to this function; buffer matches size.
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
    // SAFETY: struct length is filled as required by the API; pointer is valid for the call.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullTotalPhys)
}

/// Shortens `Intel(R) Core(TM) i5-12490F CPU @ 3.00GHz` to `i5-12490F` so it fits one UI line
/// and scoring sees just the model code. Returns input unchanged if unparseable.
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
    // Hyphenated models are already complete: i5-12490F / R7-5800X3D.
    if let Some(model) = useful.iter().find(|w| w.contains('-')) {
        return (*model).to_string();
    }
    // Ultra 9 285K: prefix is meaningful, keep the whole phrase.
    if useful[0].eq_ignore_ascii_case("Ultra") {
        return useful.join(" ");
    }
    // Ryzen 7 5800X3D -> R7 5800X3D: concise yet distinguishes tier.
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
        assert_eq!(round_gb(8_187_428_864), 8, "8 GB card reported as 7.6 GiB");
        assert_eq!(round_gb(17_179_869_184), 16);
        assert_eq!(round_gb(34_359_738_368), 32);
        assert_eq!(round_gb(0), 0);
    }

    #[test]
    fn the_windows_build_is_read_or_absent() {
        // Always present on Windows; returns None rather than panicking if unreadable.
        if let Some(build) = windows_build() {
            assert!(build > 10_000, "unexpected Windows build number: {build}");
        }
    }

    #[test]
    fn reading_the_machine_does_not_panic() {
        let specs = read();
        assert!(specs.threads >= 1);
        assert!(!specs.cpu.is_empty());
    }
}

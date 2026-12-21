//! 系统自检：运行库、锁帧工具、电源计划与游戏进程。
//!
//! 这一页只做两件事：把玩家机器上真正影响帧时间的东西**读出来**，以及做几条
//! **可逆**的改动（切电源计划、拉起 RTSS、打开安装页）。不写注册表、不改 BIOS、
//! 不装驱动——那些要么不可逆，要么必须玩家自己在固件里点。

use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// 一次读到的系统状态。字段都按「玩家看得懂」的名字组织。
#[derive(Debug, Clone, Default)]
pub struct Checks {
    /// `Windows 11 26100` 这样的短版本；读不到时是 `未知`。
    pub os: String,
    /// VC++ 2015–2022 运行库（x64 / x86）：`vcruntime140.dll` 与 `msvcp140.dll` 都在。
    pub vc_x64: bool,
    pub vc_x86: bool,
    /// .NET 8 桌面运行时（`Microsoft.WindowsDesktop.App\8.x`）。
    pub dotnet8: bool,
    /// Microsoft Edge WebView2 运行时（XMenu VI 修改器菜单 UI 渲染必需）。
    pub webview2: bool,
    /// RTSS 的 exe，装了才有。
    pub rtss: Option<PathBuf>,
    /// RTSS 正在跑（托盘里那个）。
    pub rtss_running: bool,
    /// 当前电源计划的 GUID 与名字。
    pub plan_guid: String,
    pub plan: String,
    /// 「高性能」「卓越性能」的 GUID，系统里存在才有。
    pub high: Option<(String, String)>,
    pub ultimate: Option<(String, String)>,
    /// 硬件加速 GPU 计划（`HwSchMode`）：2 开、1 关；读不到是 None。
    pub hw_sched: Option<u32>,
    /// Windows 游戏模式。
    pub game_mode: Option<u32>,
    /// 游戏 DVR（后台录制）：开着会持续占用编码器。
    pub game_dvr: Option<u32>,
    /// 装好的 DeltaNFD。
    pub delta: Option<PathBuf>,
    /// 当前正在运行的冲突内核级反作弊（腾讯 ACE / Riot Vanguard）。
    pub anticheat: Vec<String>,
    /// 当前 NVIDIA 驱动配置中的着色器堆大小（MiB）；`None` 表示未设（驱动默认 512 MiB）或非 N 卡。
    pub nv_shader_heap_mb: Option<u32>,
}

/// 隐藏控制台地跑一条命令，拿 stdout。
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

/// `C:\Windows\System32\vcruntime140.dll` 与 `msvcp140.dll` 都在，才算这一版运行库装了。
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

/// `powercfg /list` 里的每一项：(GUID, 名字)。中文与英文的写法都按 `GUID:` 切。
/// 三个常见计划的 GUID。名字不读 `powercfg` 的文本——那是本地化的 GBK，
/// 按 UTF-8 解会变成方块；GUID 是语言无关的。
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";

/// 认得的计划给中文名，别的一律叫「自定义计划」。
pub fn plan_label(guid: &str) -> &'static str {
    match guid.to_lowercase().as_str() {
        BALANCED => "平衡",
        HIGH => "高性能",
        ULTIMATE => "卓越性能",
        SAVER => "节能",
        _ => "自定义计划",
    }
}

/// `powercfg /list` 的每一项。
fn plans() -> Vec<(String, String)> {
    let Some(text) = hidden("powercfg", &["/list"]) else {
        return Vec::new();
    };
    parse_plans(&text)
}

/// 把 `powercfg` 的文本拆成 (GUID, 名字)：中文与英文都按 `GUID:` 切。
fn parse_plans(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let rest = line.split("GUID:").nth(1)?.trim();
            let (left, right) = match rest.split_once('(') {
                Some((left, right)) => (left, right),
                None => (rest, ""),
            };
            let guid = left.split_whitespace().next()?.to_string();
            // 名字后面可能还有 “ *”（当前计划）或别的标记。
            let name = right.split(')').next().unwrap_or("").trim().to_string();
            (!guid.is_empty()).then_some((guid, name))
        })
        .collect()
}

/// 当前电源计划：(GUID, 名字)。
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
    // Windows 10/11 默认开启游戏模式：注册表键不存在时实际状态就是开启（1）。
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
    // `ver` 给的是 “Microsoft Windows [版本 10.0.26200.8655]”（英文系统写 Version）。
    // 两边的版本号一样，所以只认方括号里的数字，不认前面的字。
    let Some(text) = hidden("cmd", &["/c", "ver"]) else {
        return "未知".to_string();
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
        format!("{name}（内部版本 {build}）")
    } else {
        text.trim().to_string()
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读一个 DWORD；没有这个键就是 `None`（和「读失败」一样处理，界面上都不显示）。
pub fn reg_dword(root: windows::Win32::System::Registry::HKEY, path: &str, name: &str) -> Option<u32> {
    use windows::Win32::System::Registry::{RRF_RT_REG_DWORD, RegGetValueW};
    let (path, name) = (wide(path), wide(name));
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: 两个宽字符串都带结尾 0，缓冲区大小按 u32 给。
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

/// 读一个字符串值（REG_SZ / REG_EXPAND_SZ）；没有这个键就是 `None`。
pub fn reg_string(
    root: windows::Win32::System::Registry::HKEY,
    path: &str,
    name: &str,
) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let (path, name) = (wide(path), wide(name));
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: the两个宽字符串都带结尾 0；`size` 与 `buf` 的字节长度一致。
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

/// 系统页面文件（虚拟内存）的设置，从注册表 `PagingFiles` 多字符串读。
///
/// 格式是一行一个盘：`C:\pagefile.sys 0 0`、`D:\pagefile.sys 4096 40960`，最后两个数是最小/最大 MB。
/// `0 0` 表示「系统托管」——Windows 按内存自动伸缩，这时**没法从注册表知道实际大小**，
/// 只能给出一个「至少留多少」的建议。
pub fn pagefile_lines() -> Vec<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
    let name = wide("PagingFiles");
    // 先把大小问出来：`PagingFiles` 可能有好几行，固定缓冲会截断。
    let mut size = 0u32;
    // SAFETY: 空缓冲的大小查询。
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
    // SAFETY: `buf` 有 `size` 字节；成功时里面是若干个以 0 结尾的串，再来一个 0 收尾。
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

/// 一行 `PagingFiles` 里能解析出来的东西。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagefileEntry {
    /// 盘符根，如 `C:\`。
    pub root: String,
    /// 最大 MB；`None` 表示系统托管（注册表里写的是 `0 0`）。
    pub max_mb: Option<u64>,
}

/// 解析 [`pagefile_lines`] 的一行：`C:\pagefile.sys 4096 40960` → 根 `C:\`、最大 40960 MB。
pub fn parse_pagefile_line(line: &str) -> Option<PagefileEntry> {
    let mut parts = line.split_whitespace();
    let file = parts.next()?;
    let root = file.get(..3)?.to_string();
    parts.next()?; // 最小 MB：用不上，但要吃掉
    let max: u64 = parts.next()?.parse().ok()?;
    Some(PagefileEntry {
        root,
        max_mb: (max > 0).then_some(max),
    })
}

/// 这台机器配了多少页面文件（MB）。系统托管的那几个返回 `None`——
/// 它们的大小随负载浮动，注册表里查不到实际值。
///
/// 结果的第一项是「已配置的固定上限之和」，第二项说明有没有系统托管的盘：
/// 有系统托管的盘时，真实可用空间比这个数字**更大**，所以判断「够不够」要按上限算，
/// 而不是按这个和算。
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

/// NVIDIA 驱动版本，直接问 `nvidia-smi`，拿到就是 `621.14` 这种厂商格式。///
/// 不走注册表：`DriverVersion` 是 Windows 编号（`32.0.15.6636`），往里塞的是
/// 「主版本后两位 + 次版本两位」，主版本三位以上时那个位数会被截断或错位
/// （`621.14` 记成 `31.0.15.6214`、`566.36` 记成 `32.0.15.6636`），
/// 靠猜规则还原迟早会算错一位。`nvidia-smi` 的输出本来就是厂商写法，不用换算。
pub fn nvidia_driver_version() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("nvidia-smi");
    cmd.args(["--query-gpu=driver_version", "--format=csv,noheader"]);
    // 不要弹控制台。
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?.trim();
    // 只认 `数字.数字`，别把 `Not Supported` 之类的回显当成版本。
    parse_driver_version(first).map(|_| first.to_string())
}

/// 把 `621.14` 这类版本号拆成可比较的（主, 次）；认不出返回 `None`。
pub fn parse_driver_version(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.trim().split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// 检测系统是否安装了 Microsoft Edge WebView2 运行时（XMenu VI React 菜单界面必需）。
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

/// 写一个 DWORD（若子键不存在则自动创建）。需要管理员（本程序默认就要）。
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
    // SAFETY: 宽字符串带结尾 0；打开或创建的键在下面一定关掉。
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
        return Err(format!("打不开注册表项（{opened:?}）"));
    }
    let bytes = value.to_le_bytes();
    // SAFETY: 数据是 4 字节，长度与类型都对得上。
    let written = unsafe {
        RegSetValueExW(key, windows::core::PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&bytes))
    };
    // SAFETY: 上面刚打开。
    let _ = unsafe { RegCloseKey(key) };
    if written.is_ok() {
        Ok(())
    } else {
        Err(format!("写入失败（{written:?}）"))
    }
}

/// 硬件加速 GPU 计划：`Some(true)` 是开着。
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

/// 装好的 DeltaNFD：先看标准位置，再看每个盘根目录下的 `Delta NFD`。
/// 它是免安装式的布局，玩家多半自己选路径（比如 `D://Delta NFD`），所以盘符要扫一遍。
fn delta_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(key) {
            let root = PathBuf::from(dir);
            candidates.push(root.join(r"DeltaNFD\DeltaNFD.exe"));
            candidates.push(root.join(r"Delta NFD\DeltaNFD.exe"));
        }
    }
    // 只扫常见的本地盘：把 A–Z 全扫一遍遇到脱机的网络盘会卡住界面。
    for letter in b'C'..=b'H' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if root.is_dir() {
            candidates.push(root.join(r"Delta NFD\DeltaNFD.exe"));
            candidates.push(root.join(r"DeltaNFD\DeltaNFD.exe"));
        }
    }
    candidates.into_iter().find(|exe| exe.is_file()).and_then(|exe| {
        // 目录里能跑的是根上的 DeltaNFD.exe；Backends 里那些是它的子进程，不算。
        exe.parent()
            .filter(|dir| dir.join(r"Backends").is_dir() || dir.join("App.xbf").is_file())
            .map(|_| exe.clone())
    })
}

/// 拉起 DeltaNFD（它自己要管理员，本程序已经是管理员，直接继承）。
pub fn start_delta(path: &std::path::Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("启动 DeltaNFD 失败：{e}"))
}

/// 切电源计划。检查真实退出码，失败时把 `powercfg` 的输出/错误原样带回去。
pub fn set_plan(guid: &str) -> Result<(), String> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("powercfg");
    cmd.args(["/setactive", guid]);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().map_err(|e| format!("无法执行 powercfg：{e}"))?;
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
            format!("powercfg 切换失败（退出码 {:?}）", out.status.code())
        };
        Err(msg)
    }
}

/// Microsoft Edge WebView2 Evergreen 独立安装程序（XMenu VI 界面依赖）。
pub const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// 拉起 RTSS（它自己有托盘，不占前台）。
pub fn start_rtss(path: &std::path::Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("启动 RTSS 失败：{e}"))
}

/// 在当前用户桌面一键创建指向本启动器的快捷方式（`江彻 GTA VI.lnk`）。
pub fn create_desktop_shortcut() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取启动器路径：{e}"))?;
    let work_dir = exe
        .parent()
        .ok_or_else(|| "无法定位启动器所在目录".to_string())?;
    let exe_s = exe.display().to_string().replace('\'', "''");
    let work_s = work_dir.display().to_string().replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $desk = [Environment]::GetFolderPath('Desktop'); \
         $lnkPath = Join-Path $desk '江彻 GTA VI.lnk'; \
         $sc = $ws.CreateShortcut($lnkPath); \
         $sc.TargetPath = '{exe_s}'; \
         $sc.WorkingDirectory = '{work_s}'; \
         $sc.IconLocation = '{exe_s},0'; \
         $sc.Description = '江彻 GTA VI 启动器'; \
         $sc.Save(); \
         Write-Output $lnkPath"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
    crate::noconsole::hide_console(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("调用 PowerShell 创建快捷方式失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("创建桌面快捷方式失败：{}", err.trim()));
    }
    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path_str.is_empty() {
        return Err("未能确认快捷方式生成路径".to_string());
    }
    Ok(std::path::PathBuf::from(path_str))
}

/// 这些链接固定为官方地址，离线时打不开是正常的。
pub const VC_X64: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
pub const VC_X86: &str = "https://aka.ms/vs/17/release/vc_redist.x86.exe";
pub const DOTNET8: &str =
    "https://dotnet.microsoft.com/zh-cn/download/dotnet/8.0/runtime?cid=getdotnetcore";
pub const DELTA_NFD: &str = "https://github.com/DRXiaoXi/DeltaNFD";

#[cfg(test)]
mod tests {
    use super::*;

    /// `nvidia-smi` 的输出要能原样认下来；它偶尔会回 `Not Supported` 之类的字。
    #[test]
    fn the_driver_version_comes_from_nvidia_smi() {
        // 正常输出：一行，就是厂商写法。
        assert_eq!(parse_driver_version("621.14"), Some((621, 14)));
        // 多卡时有多行，取第一行（调用方负责切）。
        assert_eq!(parse_driver_version("621.14".trim()), Some((621, 14)));
        // 不是版本号的输出不能当成版本。
        assert_eq!(parse_driver_version("Not Supported"), None);
        assert_eq!(parse_driver_version("N/A"), None);
        assert_eq!(parse_driver_version(""), None);
    }

    /// 版本号要能按数值比大小，不是按字符串。
    #[test]
    fn driver_versions_compare_as_numbers() {
        assert_eq!(parse_driver_version("621.14"), Some((621, 14)));
        assert_eq!(parse_driver_version("566.3"), Some((566, 3)));
        assert!(parse_driver_version("621.14") > parse_driver_version("621.9"), "14 > 9");
        assert!(parse_driver_version("621.14") > parse_driver_version("566.36"));
        assert!(parse_driver_version("630.0") > parse_driver_version("621.14"));
        assert_eq!(parse_driver_version("621"), None, "缺次版本不算");
        assert_eq!(parse_driver_version(""), None);
    }

    /// `powercfg /list` 的两种写法（中文、英文）都要能读出来。
    #[test]
    fn the_plans_are_read_from_powercfg() {
        let text = "现有电源使用方案 (* Active)\r\n\
            电源方案 GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (平衡)\r\n\
            电源方案 GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (高性能) *\r\n";
        let plans = parse_plans(text);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[1].0, "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
        assert_eq!(plans[1].1, "高性能");
    }
}

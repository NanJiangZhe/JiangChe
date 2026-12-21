//! The setup checklist. Each item is `Ok` only when the launcher found evidence of it; a
//! detection it cannot make is `Unknown`, never `Ok`. Links point to official sources only, and
//! nothing is downloaded or installed by the launcher.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::host::Adapter;

pub const RUST_URL: &str = "https://rustup.rs";
pub const WINDOWS_SDK_URL: &str = "https://developer.microsoft.com/windows/downloads/windows-sdk/";
pub const VC_REDIST_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// 「调大虚拟内存」的操作说明：微软自己的中文支持页。
pub const VIRTUAL_MEMORY_URL: &str =
    "https://support.microsoft.com/zh-cn/windows/%E5%A6%82%E4%BD%95%E5%A2%9E%E5%8A%A0%E8%99%9A%E6%8B%9F%E5%86%85%E5%AD%98";
pub const NVIDIA_DRIVER_URL: &str = "https://www.nvidia.com/Download/index.aspx";
pub const AMD_DRIVER_URL: &str = "https://www.amd.com/en/support";
pub const INTEL_DRIVER_URL: &str =
    "https://www.intel.com/content/www/us/en/download-center/home.html";

/// The state of one item of the checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Evidence found; the text says what was found.
    Ok(String),
    /// Evidence not found.
    Missing(String),
    /// The launcher cannot tell; the text says why.
    Unknown(String),
}

/// One checklist line: what it is, its state, and where to get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: &'static str,
    pub state: State,
    pub needed_for: &'static str,
    pub link: Option<(&'static str, &'static str)>,
}

/// Facts the probes read from the machine; kept apart so the decisions are testable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The output of `rustc --version`, when it ran.
    pub rustc: Option<String>,
    /// Whether the launcher has a prebuilt VIctory executable.
    pub prebuilt_victory: bool,
    /// `dxc.exe` found in a Windows SDK bin folder.
    pub dxc: Option<PathBuf>,
    /// `d3d12.dll` in the system folder.
    pub d3d12_dll: bool,
    /// Both VC++ 2015-2022 runtime DLLs in the system folder.
    pub vc_runtime_dlls: bool,
    /// Adapters found (software ones included), when DXGI answered.
    pub adapters: Option<Vec<Adapter>>,
    /// `CurrentBuildNumber`：22000 起是 Windows 11。
    pub windows_build: Option<u32>,
    /// 本包自带 D3D12 Agility SDK 运行时（`bin\D3D12\D3D12Core.dll`）。
    /// 有它，Windows 10 2004 以上也能拿到 Shader Model 6.6。
    pub agility_runtime: bool,
    /// 当前正在运行的冲突内核级反作弊（如腾讯 ACE / Riot Vanguard）。
    pub anticheat: Vec<String>,
    /// 页面文件（虚拟内存）：`(固定上限之和 MB, 是否有系统托管的盘)`。
    /// 系统托管时注册表里读不到实际大小，只能按「至少配到多少」给建议。
    pub pagefile: (u64, bool),
    /// 物理内存 GB（`0` 表示读不到）。用来判断页面文件够不够。
    pub ram_gb: u32,
}

/// The whole checklist, in display order.
pub fn checklist(facts: &Facts) -> Vec<Item> {
    vec![
        Item {
            title: "系统版本",
            state: os_state(facts.windows_build, facts.agility_runtime),
            needed_for: "引擎用的是 Direct3D 12 的 Shader Model 6.6：Windows 11 自带；Windows 10 靠本包 bin\\D3D12 里的运行时",
            link: Some((
                "下载 Windows 11",
                "https://www.microsoft.com/software-download/windows11",
            )),
        },
        if facts.prebuilt_victory {
            Item {
                title: "larp 引擎组件",
                state: State::Ok("已就绪，可直接运行".to_owned()),
                needed_for: "用于启动游戏和预编译着色器",
                link: None,
            }
        } else {
            Item {
                title: "Rust 工具链",
                state: rust_state(facts.rustc.as_deref()),
                needed_for: "用于从源码编译引擎",
                link: Some(("rustup.rs", RUST_URL)),
            }
        },
        Item {
            title: "DirectX 12 运行时（d3d12.dll）",
            state: presence_state(
                facts.d3d12_dll,
                "系统目录中有 d3d12.dll",
                "未找到 d3d12.dll",
            ),
            needed_for: "游戏通过 Direct3D 12 渲染",
            link: None,
        },
        Item {
            title: "VC++ 可再发行组件（x64）",
            state: presence_state(
                facts.vc_runtime_dlls,
                "VCRUNTIME140.dll 和 MSVCP140.dll（未检查版本）",
                "未找到 VCRUNTIME140.dll 或 MSVCP140.dll",
            ),
            needed_for: "启动器和游戏引擎所需的运行库",
            link: Some(("Microsoft VC++ 可再发行组件", VC_REDIST_URL)),
        },
        Item {
            title: "Windows SDK 着色器编译器（dxc.exe）",
            state: match &facts.dxc {
                Some(path) => State::Ok(path.display().to_string()),
                None => State::Missing("Windows Kits\\10\\bin 下未找到 dxc.exe".to_string()),
            },
            needed_for: "仅用于项目的 GPU 测试（验证着色器编译）",
            link: Some(("Windows SDK", WINDOWS_SDK_URL)),
        },
        pagefile_item(facts),
        gpu_item(facts),
        anticheat_item(facts),
    ]
}

/// 页面文件（虚拟内存）建议的最低值，MB。
///
/// 16 GB 内存跑这套整合包时，着色器编译阶段的进程私有内存实测到过 22–25 GB
/// （拿到的玩家日志：`process 22152 MB private`、`PC has 663 MB free`），
/// 扣除物理内存后要靠页面文件兜住那一大截。40 GB 是社区和上游都认可的底线。
pub const PAGEFILE_MIN_16GB_MB: u64 = 40 * 1024;
/// 32 GB 及以上的机器给 16 GB 页面文件就够：物理内存已经能扛住大头。
pub const PAGEFILE_MIN_BIG_RAM_MB: u64 = 16 * 1024;

/// 按内存给页面文件的下限（MB）。
pub fn pagefile_min_mb(ram_gb: u32) -> u64 {
    if ram_gb == 0 || ram_gb <= 20 {
        PAGEFILE_MIN_16GB_MB
    } else {
        PAGEFILE_MIN_BIG_RAM_MB
    }
}

/// 页面文件这一行：够不够、够多少。
///
/// 系统托管（注册表里是 `0 0`）时读不到实际大小——Windows 会自己长，也可能不长。
/// 那种情况给 `Unknown` 而不是假装通过：玩家真崩了才回头查这一项，比现在说「没问题」有用。
fn pagefile_item(facts: &Facts) -> Item {
    let (fixed_mb, managed) = facts.pagefile;
    let need = pagefile_min_mb(facts.ram_gb);
    let state = if fixed_mb == 0 && !managed {
        State::Unknown("注册表里没有页面文件设置（PagingFiles 为空）".to_string())
    } else if fixed_mb >= need {
        State::Ok(format!(
            "已配置 {} GB（建议 {} GB 以上）",
            fixed_mb / 1024,
            need / 1024
        ))
    } else if managed {
        // 有系统托管的盘：真实大小比 fixed_mb 大，但不保证够。
        State::Unknown(format!(
            "系统托管，读不到实际大小（已固定 {} GB，建议整机 {} GB 以上）",
            fixed_mb / 1024,
            need / 1024
        ))
    } else {
        State::Missing(format!(
            "只有 {} GB，建议 {} GB 以上（内存 {} GB）",
            fixed_mb / 1024,
            need / 1024,
            facts.ram_gb
        ))
    };
    Item {
        title: "页面文件（虚拟内存）",
        state,
        needed_for: "着色器编译时进程要 20 GB 以上内存，物理内存不够的部分靠它兜住",
        link: Some(("如何调大虚拟内存", VIRTUAL_MEMORY_URL)),
    }
}

fn anticheat_item(facts: &Facts) -> Item {
    let state = if facts.anticheat.is_empty() {
        State::Ok("未检测到正在运行的腾讯 ACE / Riot Vanguard".to_string())
    } else {
        State::Unknown(format!(
            "检测到正在运行：{}。可能导致进游戏几秒 0x80000003 断点闪退（着色器数据库读出全 0）；建议退出反作弊并重启 Windows，或在「启动设置 → 进阶与排错」开启「防读盘全零缓冲（DARNER_READ_BOUNCE=1）」",
            facts.anticheat.join("、")
        ))
    };
    Item {
        title: "内核级反作弊冲突检查",
        state,
        needed_for: "避免腾讯 ACE（SGuard/ACE-Guard）或 Riot Vanguard 干扰着色器数据库读取引发 0x80000003 闪退",
        link: None,
    }
}

fn rust_state(rustc: Option<&str>) -> State {
    match rustc {
        Some(version) => State::Ok(version.to_string()),
        None => State::Missing("在 PATH 中找不到 rustc".to_string()),
    }
}

fn presence_state(present: bool, found: &str, absent: &str) -> State {
    if present {
        State::Ok(found.to_string())
    } else {
        State::Missing(absent.to_string())
    }
}

/// NVIDIA 支持 GPU upload heap（也就是图形堆双胞胎）的最低驱动版本。
///
/// 引擎那边只认 `D3D12_OPTIONS16` 的答案，而这张表 NVIDIA 上要到 621.14 才开始回答「支持」；
/// 更老的驱动无论 BIOS 里 ReBAR 开没开都拿不到 upload heap。
pub const NVIDIA_MIN_FOR_UPLOAD_HEAP: (u32, u32) = (621, 14);

/// The GPU driver: for NVIDIA the installed version is read from the registry and compared with
/// the oldest one that answers `GPUUploadHeapSupported`; other vendors have no such floor here,
/// so the adapter is reported and the version left to the vendor's site.
fn gpu_item(facts: &Facts) -> Item {
    let (state, link) = match facts.adapters.as_deref() {
        None => (
            State::Unknown("DXGI 无响应，无法读取驱动信息".to_string()),
            None,
        ),
        Some(adapters) => match crate::host::main_adapter(adapters) {
            None => (State::Missing("未找到物理显卡".to_string()), None),
            Some(adapter) => {
                let link = vendor_driver_link(adapter.vendor_id);
                let state = match adapter.vendor_id {
                    crate::host::VENDOR_NVIDIA => nvidia_driver_state(&adapter.name),
                    _ => State::Unknown(format!(
                        "{}：未记录最低驱动版本，请查看厂商网站",
                        adapter.name
                    )),
                };
                (state, link)
            }
        },
    };
    Item {
        title: "显卡驱动",
        state,
        needed_for: "游戏和 VIctory 需要新版 Direct3D 12 驱动",
        link,
    }
}

/// NVIDIA 这一行的判定：读到版本就有了判断依据，读不到才说「未知」。
fn nvidia_driver_state(name: &str) -> State {
    let Some(version) = crate::toolbox::nvidia_driver_version() else {
        return State::Unknown(format!(
            "{name}：读不到驱动版本（可能装的是 DCH 精简安装），请查看厂商网站"
        ));
    };
    match crate::toolbox::parse_driver_version(&version) {
        Some(found) if found >= NVIDIA_MIN_FOR_UPLOAD_HEAP => State::Ok(format!(
            "{name}：驱动 {version}（≥ {}.{}，支持可映射显存）",
            NVIDIA_MIN_FOR_UPLOAD_HEAP.0, NVIDIA_MIN_FOR_UPLOAD_HEAP.1
        )),
        Some(_) => State::Missing(format!(
            "{name}：驱动 {version} 偏旧，{}.{} 起才有可映射显存（图形堆双胞胎要用），建议更新",
            NVIDIA_MIN_FOR_UPLOAD_HEAP.0, NVIDIA_MIN_FOR_UPLOAD_HEAP.1
        )),
        None => State::Unknown(format!("{name}：驱动版本 {version} 读不懂")),
    }
}

fn vendor_driver_link(vendor_id: u32) -> Option<(&'static str, &'static str)> {
    match vendor_id {
        crate::host::VENDOR_NVIDIA => Some(("NVIDIA 驱动", NVIDIA_DRIVER_URL)),
        crate::host::VENDOR_AMD => Some(("AMD 驱动", AMD_DRIVER_URL)),
        crate::host::VENDOR_INTEL => Some(("Intel 驱动", INTEL_DRIVER_URL)),
        _ => None,
    }
}

/// Reads the facts from this machine. `system_root` is `%SystemRoot%`, `kits_bin` the Windows
/// Kits bin folder (`%ProgramFiles(x86)%\Windows Kits\10\bin`).
/// Windows 11（内部版本 22000）或更新才算通过；Win10 上引擎会直接拒绝启动。
pub fn os_state(build: Option<u32>, agility: bool) -> State {
    match build {
        Some(build) if build >= 22_000 => State::Ok(format!("Windows 11（内部版本 {build}）")),
        // Windows 10 2004（19041）起 + 自带的 Agility SDK 运行时，也有 Shader Model 6.6。
        Some(build) if build >= 19_041 && agility => State::Ok(format!(
            "Windows 10（内部版本 {build}）—— 用本包自带的 D3D12 运行时"
        )),
        Some(build) if build >= 19_041 => State::Missing(format!(
            "Windows 10（内部版本 {build}）缺 bin\\D3D12\\D3D12Core.dll：\
             补上这个文件就能跑，否则会以退出代码 3 退出"
        )),
        Some(build) => State::Missing(format!(
            "Windows 10 内部版本 {build} 太老：需要 2004（19041）或更高"
        )),
        None => State::Unknown("读不到系统内部版本号".to_owned()),
    }
}

pub fn probe(
    system_root: &Path,
    kits_bin: &Path,
    adapters: Option<Vec<Adapter>>,
    windows_build: Option<u32>,
    agility_runtime: bool,
) -> Facts {
    let system32 = system_root.join("System32");
    Facts {
        rustc: rustc_version(),
        prebuilt_victory: false,
        dxc: find_dxc(kits_bin),
        d3d12_dll: system32.join("d3d12.dll").is_file(),
        vc_runtime_dlls: system32.join("VCRUNTIME140.dll").is_file()
            && system32.join("MSVCP140.dll").is_file(),
        adapters,
        windows_build,
        agility_runtime,
        anticheat: Vec::new(),
        pagefile: crate::toolbox::pagefile_configured(),
        ram_gb: crate::specs::read().ram_gb,
    }
}

/// The first line of `rustc --version`, e.g. `rustc 1.98.1 (...)`.
pub fn rustc_version() -> Option<String> {
    let mut command = Command::new("rustc");
    command.arg("--version");
    let output = crate::noconsole::hide_console(&mut command).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(|line| line.trim().to_string())
}

/// Parses a dotted numeric Windows SDK version folder name (e.g. `10.0.26100.0`).
fn parse_sdk_version(name: &str) -> Option<Vec<u64>> {
    let parts: Vec<u64> = name
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then_some(parts)
}

/// `dxc.exe` in `<kits_bin>\<version>\x64`, the newest version folder that has one.
pub fn find_dxc(kits_bin: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<(Option<Vec<u64>>, std::ffi::OsString, PathBuf)> =
        std::fs::read_dir(kits_bin)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let dxc = entry.path().join("x64").join("dxc.exe");
                if !dxc.is_file() {
                    return None;
                }
                let name = entry.file_name();
                let version = name.to_str().and_then(parse_sdk_version);
                Some((version, name, dxc))
            })
            .collect();
    candidates.sort();
    candidates.pop().map(|(_, _, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Adapter;

    fn item<'a>(items: &'a [Item], title: &str) -> &'a Item {
        items.iter().find(|i| i.title == title).expect("item")
    }

    fn adapter(vendor_id: u32) -> Adapter {
        Adapter {
            name: "Test GPU".to_string(),
            vendor_id,
            dedicated_video_memory: 1 << 30,
            software: false,
        }
    }

    #[test]
    fn nothing_found_reports_missing_not_ok() {
        let items = checklist(&Facts::default());
        assert!(matches!(
            item(&items, "Rust 工具链").state,
            State::Missing(_)
        ));
        assert!(matches!(
            item(&items, "DirectX 12 运行时（d3d12.dll）").state,
            State::Missing(_)
        ));
        assert!(matches!(item(&items, "显卡驱动").state, State::Unknown(_)));
    }

    /// 页面文件按内存分两档：16 GB 机器要 40 GB，大内存机器 16 GB 就够。
    #[test]
    fn the_pagefile_floor_follows_the_ram() {
        assert_eq!(pagefile_min_mb(0), PAGEFILE_MIN_16GB_MB, "读不到内存时按严的算");
        assert_eq!(pagefile_min_mb(8), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(16), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(20), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(32), PAGEFILE_MIN_BIG_RAM_MB);
        assert_eq!(pagefile_min_mb(64), PAGEFILE_MIN_BIG_RAM_MB);
    }

    #[test]
    fn parse_a_pagefile_line() {
        // 系统托管：`0 0`。
        assert_eq!(
            crate::toolbox::parse_pagefile_line("C:\\pagefile.sys 0 0"),
            Some(crate::toolbox::PagefileEntry {
                root: "C:\\".to_string(),
                max_mb: None
            })
        );
        // 手动设了最大 40 GB。
        assert_eq!(
            crate::toolbox::parse_pagefile_line("D:\\pagefile.sys 4096 40960"),
            Some(crate::toolbox::PagefileEntry {
                root: "D:\\".to_string(),
                max_mb: Some(40960)
            })
        );
        // 认不出的行不能当成「配了 0」以外的东西。
        assert_eq!(crate::toolbox::parse_pagefile_line(""), None);
        assert_eq!(crate::toolbox::parse_pagefile_line("C:\\pagefile.sys"), None);
    }

    /// 配够的说够，配不够的说缺，系统托管的说读不到（不假装通过）。
    #[test]
    fn the_pagefile_row_tells_the_truth() {
        let item = |pagefile, ram_gb| {
            checklist(&Facts {
                pagefile,
                ram_gb,
                ..Facts::default()
            })
            .into_iter()
            .find(|i| i.title == "页面文件（虚拟内存）")
            .expect("这一行要在")
        };

        // 16 GB 内存 + 固定 48 GB：够。
        assert!(matches!(item((48 * 1024, false), 16).state, State::Ok(_)));
        // 16 GB 内存 + 固定 8 GB：不够，要报 Missing。
        assert!(matches!(
            item((8 * 1024, false), 16).state,
            State::Missing(_)
        ));
        // 系统托管：读不到实际大小，不能报 Ok。
        assert!(matches!(item((0, true), 16).state, State::Unknown(_)));
        // 32 GB 内存 + 固定 16 GB：够。
        assert!(matches!(item((16 * 1024, false), 32).state, State::Ok(_)));
        // 注册表里什么都没有。
        assert!(matches!(item((0, false), 16).state, State::Unknown(_)));
    }

    #[test]
    fn prebuilt_victory_needs_no_rust_toolchain() {
        let items = checklist(&Facts {
            prebuilt_victory: true,
            ..Facts::default()
        });
        assert!(matches!(
            item(&items, "larp 引擎组件").state,
            State::Ok(_)
        ));
        assert!(!items.iter().any(|item| item.title == "Rust 工具链"));
    }

    /// Win10（19045）自带 Agility 运行时就能跑；没有它要报「缺文件」，太老的版本报缺失。
    #[test]
    fn windows_10_follows_the_bundled_runtime() {
        assert!(
            matches!(os_state(Some(19_045), true), State::Ok(_)),
            "带运行时应当放行"
        );
        match os_state(Some(19_045), false) {
            State::Missing(text) => assert!(text.contains("D3D12Core.dll"), "{text}"),
            other => panic!("应当报缺文件：{other:?}"),
        }
        assert!(matches!(os_state(Some(17_763), true), State::Missing(_)), "1809 太老");
        assert!(matches!(os_state(Some(22_631), false), State::Ok(_)), "Win11 不需要它");
        assert!(matches!(os_state(None, true), State::Unknown(_)));
    }

    #[test]
    fn found_evidence_reports_ok() {
        let facts = Facts {
            rustc: Some("rustc 1.98.1".to_string()),
            prebuilt_victory: false,
            d3d12_dll: true,
            vc_runtime_dlls: true,
            dxc: Some(PathBuf::from("C:/kits/10.0.1/x64/dxc.exe")),
            adapters: None,
            windows_build: Some(22_631),
            agility_runtime: true,
            anticheat: Vec::new(),
            // 页面文件配够了，别让这一行在「找得到证据」的用例里报缺。
            pagefile: (48 * 1024, false),
            ram_gb: 32,
        };
        let items = checklist(&facts);
        assert!(
            matches!(item(&items, "Rust 工具链").state, State::Ok(ref v) if v == "rustc 1.98.1")
        );
        assert!(matches!(
            item(&items, "VC++ 可再发行组件（x64）").state,
            State::Ok(_)
        ));
        assert!(matches!(
            item(&items, "Windows SDK 着色器编译器（dxc.exe）").state,
            State::Ok(_)
        ));
        assert!(matches!(
            item(&items, "内核级反作弊冲突检查").state,
            State::Ok(_)
        ));
    }

    #[test]
    fn running_anticheat_warns_with_read_bounce_hint() {
        let facts = Facts {
            anticheat: vec![crate::processes::LABEL_ACE.to_string()],
            ..Facts::default()
        };
        let items = checklist(&facts);
        match &item(&items, "内核级反作弊冲突检查").state {
            State::Unknown(text) => {
                assert!(text.contains("ACE"), "{text}");
                assert!(text.contains("DARNER_READ_BOUNCE=1"), "{text}");
            }
            other => panic!("expected warning state, got {other:?}"),
        }
    }

    /// NVIDIA 这一行现在会真的判断：读到版本就按 621.14 比，读不到才说未知。
    /// 断言不写死成某一种，因为跑测试的机器装没装 `nvidia-smi` 不确定。
    #[test]
    fn the_gpu_driver_is_judged_when_a_version_can_be_read() {
        let facts = Facts {
            adapters: Some(vec![adapter(crate::host::VENDOR_NVIDIA)]),
            ..Facts::default()
        };
        let items = checklist(&facts);
        let gpu = item(&items, "显卡驱动");
        // 链接永远指向厂商页面。
        assert_eq!(gpu.link.map(|l| l.1), Some(NVIDIA_DRIVER_URL));
        match &gpu.state {
            // 读到了：要么达标（Ok），要么偏旧（Missing），两种都带着版本号。
            State::Ok(text) => assert!(text.contains("驱动"), "{text}"),
            State::Missing(text) => assert!(text.contains("621.14"), "{text}"),
            // 读不到（没装 nvidia-smi / 精简驱动）：只能是未知，不能瞎判。
            State::Unknown(text) => assert!(!text.is_empty()),
        }
    }

    /// 非 N 卡没有这条下限，保持未知，并把厂商网站给出去。
    #[test]
    fn other_vendors_keep_unknown_but_still_link_the_page() {
        let facts = Facts {
            adapters: Some(vec![adapter(crate::host::VENDOR_AMD)]),
            ..Facts::default()
        };
        let items = checklist(&facts);
        let gpu = item(&items, "显卡驱动");
        assert!(matches!(gpu.state, State::Unknown(_)), "{:?}", gpu.state);
        assert_eq!(gpu.link.map(|l| l.1), Some(AMD_DRIVER_URL));
    }

    #[test]
    fn no_hardware_gpu_is_missing() {
        let facts = Facts {
            adapters: Some(vec![Adapter {
                software: true,
                ..adapter(0x1414)
            }]),
            ..Facts::default()
        };
        assert!(matches!(
            item(&checklist(&facts), "显卡驱动").state,
            State::Missing(_)
        ));
    }

    #[test]
    fn probe_finds_system_dlls_in_a_temp_system_root() {
        let root = tempfile::tempdir().expect("tempdir");
        let system32 = root.path().join("System32");
        std::fs::create_dir_all(&system32).expect("mkdir");
        std::fs::write(system32.join("d3d12.dll"), b"x").expect("write");
        std::fs::write(system32.join("VCRUNTIME140.dll"), b"x").expect("write");
        let kits = tempfile::tempdir().expect("tempdir");
        let facts = probe(root.path(), kits.path(), None, None, true);
        assert!(facts.d3d12_dll);
        assert!(!facts.vc_runtime_dlls, "both DLLs are needed");
        assert!(facts.dxc.is_none());
    }

    #[test]
    fn find_dxc_takes_the_newest_version_that_has_one() {
        let kits = tempfile::tempdir().expect("tempdir");
        for version in ["10.0.19041.0", "10.0.26100.0"] {
            let x64 = kits.path().join(version).join("x64");
            std::fs::create_dir_all(&x64).expect("mkdir");
            std::fs::write(x64.join("dxc.exe"), b"x").expect("write");
        }
        std::fs::create_dir_all(kits.path().join("10.0.99999.0").join("x64")).expect("mkdir");
        let found = find_dxc(kits.path()).expect("dxc");
        assert!(found.to_string_lossy().contains("10.0.26100.0"));
    }

    #[test]
    fn find_dxc_compares_sdk_versions_numerically_and_prefers_version_folders() {
        let kits = tempfile::tempdir().expect("tempdir");
        for folder in ["10.0.9999.0", "10.0.26100.0", "tools"] {
            let x64 = kits.path().join(folder).join("x64");
            std::fs::create_dir_all(&x64).expect("mkdir");
            std::fs::write(x64.join("dxc.exe"), b"x").expect("write");
        }
        let found = find_dxc(kits.path()).expect("dxc");
        assert!(found.to_string_lossy().contains("10.0.26100.0"));

        let newer = kits.path().join("10.0.100000.0").join("x64");
        std::fs::create_dir_all(&newer).expect("mkdir");
        std::fs::write(newer.join("dxc.exe"), b"x").expect("write");
        let found = find_dxc(kits.path()).expect("dxc");
        assert!(found.to_string_lossy().contains("10.0.100000.0"));
    }
}

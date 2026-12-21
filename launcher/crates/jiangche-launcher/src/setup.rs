//! The setup checklist. Each item is `Ok` only when the launcher found evidence of it; a
//! detection it cannot make is `Unknown`, never `Ok`. Links point to official sources only, and
//! nothing is downloaded or installed by the launcher.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::host::Adapter;

pub const RUST_URL: &str = "https://rustup.rs";
pub const WINDOWS_SDK_URL: &str = "https://developer.microsoft.com/windows/downloads/windows-sdk/";
pub const VC_REDIST_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// Guide on increasing virtual memory: official Microsoft support page.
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
    /// `CurrentBuildNumber`: 22000 and above is Windows 11.
    pub windows_build: Option<u32>,
    /// Bundled D3D12 Agility SDK runtime (`bin\D3D12\D3D12Core.dll`).
    /// With it, Windows 10 2004+ also supports Shader Model 6.6.
    pub agility_runtime: bool,
    /// Currently running conflicting kernel anti-cheat (e.g. Tencent ACE / Riot Vanguard).
    pub anticheat: Vec<String>,
    /// Page file (virtual memory): `(sum of fixed max sizes in MB, whether any drive is system-managed)`.
    /// Actual size cannot be read from the registry when system-managed, so only advise a minimum.
    pub pagefile: (u64, bool),
    /// Physical RAM in GB (`0` means unreadable). Used to check whether the page file is large enough.
    pub ram_gb: u32,
}

/// The whole checklist, in display order.
pub fn checklist(facts: &Facts) -> Vec<Item> {
    vec![
        Item {
            title: "OS version",
            state: os_state(facts.windows_build, facts.agility_runtime),
            needed_for: "The engine requires Direct3D 12 Shader Model 6.6: built into Windows 11; Windows 10 uses the bundled bin\\D3D12 runtime",
            link: Some((
                "Download Windows 11",
                "https://www.microsoft.com/software-download/windows11",
            )),
        },
        if facts.prebuilt_victory {
            Item {
                title: "larp engine components",
                state: State::Ok("Ready to run".to_owned()),
                needed_for: "Used to launch the game and precompile shaders",
                link: None,
            }
        } else {
            Item {
                title: "Rust toolchain",
                state: rust_state(facts.rustc.as_deref()),
                needed_for: "Used to build the engine from source",
                link: Some(("rustup.rs", RUST_URL)),
            }
        },
        Item {
            title: "DirectX 12 runtime (d3d12.dll)",
            state: presence_state(
                facts.d3d12_dll,
                "d3d12.dll found in system folder",
                "d3d12.dll not found",
            ),
            needed_for: "The game renders with Direct3D 12",
            link: None,
        },
        Item {
            title: "VC++ Redistributable (x64)",
            state: presence_state(
                facts.vc_runtime_dlls,
                "VCRUNTIME140.dll and MSVCP140.dll (version not checked)",
                "VCRUNTIME140.dll or MSVCP140.dll not found",
            ),
            needed_for: "Runtime libraries required by the launcher and game engine",
            link: Some(("Microsoft VC++ Redistributable", VC_REDIST_URL)),
        },
        Item {
            title: "Windows SDK shader compiler (dxc.exe)",
            state: match &facts.dxc {
                Some(path) => State::Ok(path.display().to_string()),
                None => State::Missing("dxc.exe not found under Windows Kits\\10\\bin".to_string()),
            },
            needed_for: "Only used by GPU tests (shader compilation verification)",
            link: Some(("Windows SDK", WINDOWS_SDK_URL)),
        },
        pagefile_item(facts),
        gpu_item(facts),
        anticheat_item(facts),
    ]
}

/// Recommended minimum page file (virtual memory), in MB.
///
/// On 16 GB RAM PCs, shader compilation has reached 22-25 GB private commit in logs
/// (`process 22152 MB private`, `PC has 663 MB free`), so the page file must cover
/// the overflow beyond physical RAM. 40 GB is the widely recommended floor.
pub const PAGEFILE_MIN_16GB_MB: u64 = 40 * 1024;
/// Machines with 32 GB+ RAM only need a 16 GB page file since physical RAM handles most of it.
pub const PAGEFILE_MIN_BIG_RAM_MB: u64 = 16 * 1024;

/// Recommended minimum page file size (MB) based on installed RAM.
pub fn pagefile_min_mb(ram_gb: u32) -> u64 {
    if ram_gb == 0 || ram_gb <= 20 {
        PAGEFILE_MIN_16GB_MB
    } else {
        PAGEFILE_MIN_BIG_RAM_MB
    }
}

/// Page file checklist row: whether it is large enough and what size is configured.
///
/// When system-managed (`0 0` in registry), actual size cannot be read and Windows may or may
/// not grow it enough. Report `Unknown` rather than pretending it passed.
fn pagefile_item(facts: &Facts) -> Item {
    let (fixed_mb, managed) = facts.pagefile;
    let need = pagefile_min_mb(facts.ram_gb);
    let state = if fixed_mb == 0 && !managed {
        State::Unknown("No page file configured in registry (PagingFiles is empty)".to_string())
    } else if fixed_mb >= need {
        State::Ok(format!(
            "Configured {} GB (recommended {} GB+)",
            fixed_mb / 1024,
            need / 1024
        ))
    } else if managed {
        // System-managed drive present: real size exceeds fixed_mb, but is not guaranteed to suffice.
        State::Unknown(format!(
            "System-managed, actual size unreadable (fixed {} GB, recommended {} GB+ total)",
            fixed_mb / 1024,
            need / 1024
        ))
    } else {
        State::Missing(format!(
            "Only {} GB configured, recommended {} GB+ ({} GB RAM)",
            fixed_mb / 1024,
            need / 1024,
            facts.ram_gb
        ))
    };
    Item {
        title: "Page file (virtual memory)",
        state,
        needed_for: "Shader compilation uses over 20 GB of memory; the page file covers overflow beyond physical RAM",
        link: Some(("How to increase virtual memory", VIRTUAL_MEMORY_URL)),
    }
}

fn anticheat_item(facts: &Facts) -> Item {
    let state = if facts.anticheat.is_empty() {
        State::Ok("No running Tencent ACE / Riot Vanguard detected".to_string())
    } else {
        State::Unknown(format!(
            "Detected running: {}. May cause a 0x80000003 breakpoint crash a few seconds after launch (shader DB read returning all zeros); exit the anti-cheat and reboot Windows, or enable Read Bounce Buffer (DARNER_READ_BOUNCE=1) in Launch Settings -> Advanced",
            facts.anticheat.join(", ")
        ))
    };
    Item {
        title: "Kernel anti-cheat conflict check",
        state,
        needed_for: "Prevents Tencent ACE (SGuard/ACE-Guard) or Riot Vanguard from interfering with shader DB reads and causing 0x80000003 crashes",
        link: None,
    }
}

fn rust_state(rustc: Option<&str>) -> State {
    match rustc {
        Some(version) => State::Ok(version.to_string()),
        None => State::Missing("rustc not found in PATH".to_string()),
    }
}

fn presence_state(present: bool, found: &str, absent: &str) -> State {
    if present {
        State::Ok(found.to_string())
    } else {
        State::Missing(absent.to_string())
    }
}

/// Minimum NVIDIA driver version supporting GPU upload heaps (twin graphics heaps).
///
/// The engine checks `D3D12_OPTIONS16`, which NVIDIA only reports as supported starting at 621.14;
/// older drivers cannot get upload heaps regardless of whether ReBAR is enabled in BIOS.
pub const NVIDIA_MIN_FOR_UPLOAD_HEAP: (u32, u32) = (621, 14);

/// The GPU driver: for NVIDIA the installed version is read from the registry and compared with
/// the oldest one that answers `GPUUploadHeapSupported`; other vendors have no such floor here,
/// so the adapter is reported and the version left to the vendor's site.
fn gpu_item(facts: &Facts) -> Item {
    let (state, link) = match facts.adapters.as_deref() {
        None => (
            State::Unknown("DXGI did not respond; cannot read driver info".to_string()),
            None,
        ),
        Some(adapters) => match crate::host::main_adapter(adapters) {
            None => (State::Missing("No hardware GPU found".to_string()), None),
            Some(adapter) => {
                let link = vendor_driver_link(adapter.vendor_id);
                let state = match adapter.vendor_id {
                    crate::host::VENDOR_NVIDIA => nvidia_driver_state(&adapter.name),
                    _ => State::Unknown(format!(
                        "{}: no minimum driver version recorded; check the vendor website",
                        adapter.name
                    )),
                };
                (state, link)
            }
        },
    };
    Item {
        title: "GPU driver",
        state,
        needed_for: "The game and VIctory require an up-to-date Direct3D 12 driver",
        link,
    }
}

/// Judgment for the NVIDIA row: compare when readable, report Unknown otherwise.
fn nvidia_driver_state(name: &str) -> State {
    let Some(version) = crate::toolbox::nvidia_driver_version() else {
        return State::Unknown(format!(
            "{name}: could not read driver version (possibly a minimal DCH install); check the vendor website"
        ));
    };
    match crate::toolbox::parse_driver_version(&version) {
        Some(found) if found >= NVIDIA_MIN_FOR_UPLOAD_HEAP => State::Ok(format!(
            "{name}: driver {version} (>= {}.{}, supports mappable VRAM)",
            NVIDIA_MIN_FOR_UPLOAD_HEAP.0, NVIDIA_MIN_FOR_UPLOAD_HEAP.1
        )),
        Some(_) => State::Missing(format!(
            "{name}: driver {version} is outdated; {}.{} or newer is needed for mappable VRAM (twin graphics heaps), update recommended",
            NVIDIA_MIN_FOR_UPLOAD_HEAP.0, NVIDIA_MIN_FOR_UPLOAD_HEAP.1
        )),
        None => State::Unknown(format!("{name}: unrecognized driver version {version}")),
    }
}

fn vendor_driver_link(vendor_id: u32) -> Option<(&'static str, &'static str)> {
    match vendor_id {
        crate::host::VENDOR_NVIDIA => Some(("NVIDIA drivers", NVIDIA_DRIVER_URL)),
        crate::host::VENDOR_AMD => Some(("AMD drivers", AMD_DRIVER_URL)),
        crate::host::VENDOR_INTEL => Some(("Intel drivers", INTEL_DRIVER_URL)),
        _ => None,
    }
}

/// Reads the facts from this machine. `system_root` is `%SystemRoot%`, `kits_bin` the Windows
/// Kits bin folder (`%ProgramFiles(x86)%\Windows Kits\10\bin`).
/// Windows 11 (build 22000) or newer passes natively; Win10 needs 2004+ and the bundled Agility SDK runtime.
pub fn os_state(build: Option<u32>, agility: bool) -> State {
    match build {
        Some(build) if build >= 22_000 => State::Ok(format!("Windows 11 (build {build})")),
        // Windows 10 2004 (19041)+ with bundled Agility SDK runtime also provides Shader Model 6.6.
        Some(build) if build >= 19_041 && agility => State::Ok(format!(
            "Windows 10 (build {build}) - using bundled D3D12 runtime"
        )),
        Some(build) if build >= 19_041 => State::Missing(format!(
            "Windows 10 (build {build}) is missing bin\\D3D12\\D3D12Core.dll: \
             restore this file to run, otherwise the engine exits with code 3"
        )),
        Some(build) => State::Missing(format!(
            "Windows 10 build {build} is too old: version 2004 (19041) or newer is required"
        )),
        None => State::Unknown("Could not read OS build number".to_owned()),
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
            item(&items, "Rust toolchain").state,
            State::Missing(_)
        ));
        assert!(matches!(
            item(&items, "DirectX 12 runtime (d3d12.dll)").state,
            State::Missing(_)
        ));
        assert!(matches!(item(&items, "GPU driver").state, State::Unknown(_)));
    }

    /// Page file minimum scales by RAM: 40 GB for 16 GB machines, 16 GB for large-RAM machines.
    #[test]
    fn the_pagefile_floor_follows_the_ram() {
        assert_eq!(pagefile_min_mb(0), PAGEFILE_MIN_16GB_MB, "use strict floor when RAM is unreadable");
        assert_eq!(pagefile_min_mb(8), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(16), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(20), PAGEFILE_MIN_16GB_MB);
        assert_eq!(pagefile_min_mb(32), PAGEFILE_MIN_BIG_RAM_MB);
        assert_eq!(pagefile_min_mb(64), PAGEFILE_MIN_BIG_RAM_MB);
    }

    #[test]
    fn parse_a_pagefile_line() {
        // System-managed: `0 0`.
        assert_eq!(
            crate::toolbox::parse_pagefile_line("C:\\pagefile.sys 0 0"),
            Some(crate::toolbox::PagefileEntry {
                root: "C:\\".to_string(),
                max_mb: None
            })
        );
        // Fixed max size of 40 GB.
        assert_eq!(
            crate::toolbox::parse_pagefile_line("D:\\pagefile.sys 4096 40960"),
            Some(crate::toolbox::PagefileEntry {
                root: "D:\\".to_string(),
                max_mb: Some(40960)
            })
        );
        // Unrecognized lines must not parse as zero-configured.
        assert_eq!(crate::toolbox::parse_pagefile_line(""), None);
        assert_eq!(crate::toolbox::parse_pagefile_line("C:\\pagefile.sys"), None);
    }

    /// Enough reports Ok, too small reports Missing, system-managed reports Unknown (never fakes Ok).
    #[test]
    fn the_pagefile_row_tells_the_truth() {
        let item = |pagefile, ram_gb| {
            checklist(&Facts {
                pagefile,
                ram_gb,
                ..Facts::default()
            })
            .into_iter()
            .find(|i| i.title == "Page file (virtual memory)")
            .expect("page file row must exist")
        };

        // 16 GB RAM + fixed 48 GB: enough.
        assert!(matches!(item((48 * 1024, false), 16).state, State::Ok(_)));
        // 16 GB RAM + fixed 8 GB: too small, report Missing.
        assert!(matches!(
            item((8 * 1024, false), 16).state,
            State::Missing(_)
        ));
        // System-managed: actual size unreadable, must not report Ok.
        assert!(matches!(item((0, true), 16).state, State::Unknown(_)));
        // 32 GB RAM + fixed 16 GB: enough.
        assert!(matches!(item((16 * 1024, false), 32).state, State::Ok(_)));
        // Empty registry entry.
        assert!(matches!(item((0, false), 16).state, State::Unknown(_)));
    }

    #[test]
    fn prebuilt_victory_needs_no_rust_toolchain() {
        let items = checklist(&Facts {
            prebuilt_victory: true,
            ..Facts::default()
        });
        assert!(matches!(
            item(&items, "larp engine components").state,
            State::Ok(_)
        ));
        assert!(!items.iter().any(|item| item.title == "Rust toolchain"));
    }

    /// Win10 (19045) passes with the bundled Agility runtime; without it reports Missing file; older builds fail.
    #[test]
    fn windows_10_follows_the_bundled_runtime() {
        assert!(
            matches!(os_state(Some(19_045), true), State::Ok(_)),
            "should pass with bundled runtime"
        );
        match os_state(Some(19_045), false) {
            State::Missing(text) => assert!(text.contains("D3D12Core.dll"), "{text}"),
            other => panic!("expected Missing file, got {other:?}"),
        }
        assert!(matches!(os_state(Some(17_763), true), State::Missing(_)), "1809 is too old");
        assert!(matches!(os_state(Some(22_631), false), State::Ok(_)), "Win11 does not need it");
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
            // Configure enough page file so this row doesn't report Missing in the found-evidence test.
            pagefile: (48 * 1024, false),
            ram_gb: 32,
        };
        let items = checklist(&facts);
        assert!(
            matches!(item(&items, "Rust toolchain").state, State::Ok(ref v) if v == "rustc 1.98.1")
        );
        assert!(matches!(
            item(&items, "VC++ Redistributable (x64)").state,
            State::Ok(_)
        ));
        assert!(matches!(
            item(&items, "Windows SDK shader compiler (dxc.exe)").state,
            State::Ok(_)
        ));
        assert!(matches!(
            item(&items, "Kernel anti-cheat conflict check").state,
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
        match &item(&items, "Kernel anti-cheat conflict check").state {
            State::Unknown(text) => {
                assert!(text.contains("ACE"), "{text}");
                assert!(text.contains("DARNER_READ_BOUNCE=1"), "{text}");
            }
            other => panic!("expected warning state, got {other:?}"),
        }
    }

    /// The NVIDIA row checks version against 621.14 when readable, and reports Unknown otherwise.
    /// Do not hardcode one branch since the test machine may or may not have `nvidia-smi`.
    #[test]
    fn the_gpu_driver_is_judged_when_a_version_can_be_read() {
        let facts = Facts {
            adapters: Some(vec![adapter(crate::host::VENDOR_NVIDIA)]),
            ..Facts::default()
        };
        let items = checklist(&facts);
        let gpu = item(&items, "GPU driver");
        // Link always points to the vendor site.
        assert_eq!(gpu.link.map(|l| l.1), Some(NVIDIA_DRIVER_URL));
        match &gpu.state {
            // Version read: either meets minimum (Ok) or outdated (Missing), both contain driver version.
            State::Ok(text) => assert!(text.contains("driver"), "{text}"),
            State::Missing(text) => assert!(text.contains("621.14"), "{text}"),
            // Unreadable (no nvidia-smi / minimal driver): must be Unknown.
            State::Unknown(text) => assert!(!text.is_empty()),
        }
    }

    /// Non-NVIDIA GPUs have no floor here; keep Unknown and link the vendor site.
    #[test]
    fn other_vendors_keep_unknown_but_still_link_the_page() {
        let facts = Facts {
            adapters: Some(vec![adapter(crate::host::VENDOR_AMD)]),
            ..Facts::default()
        };
        let items = checklist(&facts);
        let gpu = item(&items, "GPU driver");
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
            item(&checklist(&facts), "GPU driver").state,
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

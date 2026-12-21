//! 直连底端 `bin\larp.exe` 的完整桥接层（彻底取代旧 `victory.exe` 转接进程）：
//!
//! 1. **零转接直通启动**：直接写 `bin\larp-switches.ini` 并由启动器拉起 `bin\larp.exe run <game_exe> --execute`；
//! 2. **真正的双向 `settings.ini` 同步（绝不覆盖 F10 改动）**：
//!    - `data\7952987A\settings.ini` 与 `menu_style.ini` 是游戏内 F10 菜单的唯一真相源；
//!    - 启动器打开及游戏退出后立即反向读取 `settings.ini` 更新启动器 UI；
//!    - 只有玩家在启动器里主动改动了设置（或点击一键应用推荐配置），才定向写入对应键，启动游戏前绝不盲目覆盖 F10 已改好的设置！
//! 3. **按本机硬件自适应的全套 `v10` 引擎开关**：自动根据 6 项硬件画像生成最优 `LARP_*` 参数，适配每一台不同配置的电脑；
//! 4. **路线 A 光追阴影跳过开关**：`full_ray_tracing = false` 时跳过 31 个重度光追阴影（保留反射与 RTGI，零绿光），`true` 时保留完整光追；
//! 5. **全隐藏外部两道着色器预编译**：直接用 `CREATE_NO_WINDOW` 依次运行 `larp.exe translate <game_dir>` 与 `larp.exe translate <game_dir> --pipelines`，绝不弹出游戏窗口！

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::host::GpuVendor;
use crate::hw_profile::{AdaptiveRecommendation, HardwareReport};
use crate::options::{
    Console, DlssMode, DlssPreset, FpsCap, FrameGen, LaunchOptions, ReflexMode, Resolution,
    Sharpen, TextureDetail, UpscalerKind,
};

/// 3 档光追简短标签（0 = 路线A，1 = 完整光追，2 = 关闭光追·室内补光冲高帧）。
pub fn rt_tier_short_label(tier: u8) -> &'static str {
    match tier {
        1 => "完整光追",
        2 => "关闭光追（室内补光冲高帧）",
        _ => "路线A（去重度光追阴影）",
    }
}

/// 3 档光追完整说明标签。
pub fn rt_tier_full_label(tier: u8) -> &'static str {
    match tier {
        1 => "完整光追（原版光影）",
        2 => "关闭光追（LARP_RT=off）",
        _ => "路线A（去重度光追阴影 · 保留反射与 RTGI）",
    }
}

/// 基础防花屏/蓝光留空哈希（官方默认）。
pub const BASE_LEAVE_OUT: &str = "02384a60fda6f2d0,731a39171b568298";

/// 路线 A：31 个重度远景/时域光追阴影着色器哈希（跳过它们可大幅提升 6–10 GB 显卡原生帧，
/// 同时保留反射、RTGI 全局光照与光栅太阳阴影，并保留 DEFRAG_SCAN 02384a60fda6f2d0 防止显存碎片化）。
pub const ROUTE_A_RT_SHADOW_HASHES: &str = concat!(
    "17829ac71aab4e8d,a1b20bc47e3c9597,afeea48bbb9913ad,e8c962358d862e3f,b0f711280e298008,",
    "1250dc0656b3c091,221925bf9ed4e06e,22f3f0f74693bff9,43ce3255529b200a,534b3645dd344ab2,",
    "693d1d787d4a22eb,7ec122fc9eedf367,9701445db7a7e2f9,9ad3577822ed8af2,a41f0b553a07e79d,",
    "a96bb7e19625fc8d,b1e1f8b58b12a8bb,c2d3fdeffa839418,d50c03da6d935d87,e9c39e7efe3c508d,",
    "f656e96a62bb116b,fb515ca95d694c18,ffd9788ba9fec033,",
    "002e93a6cc2aa355,07c93bfb77fecebb,0e64f14fae060d04,4e816e1ef600ddcf,51ada146938b49a2,",
    "559d9f0184e15fe3,96ccb14ef981fd85,dbdbf36298727135"
);

/// 判断整合包根目录是否包含直通引擎（`bin\JiangCheVI.exe` 或兼容旧名 `bin\larp.exe`）。
pub fn has_direct_engine(package_root: &Path) -> bool {
    find_larp_exe(package_root).is_some()
}

/// 找到整合包下的直通引擎可执行文件（优先 `bin\JiangCheVI.exe`，兼容旧名 `bin\larp.exe`）。
pub fn find_larp_exe(package_root: &Path) -> Option<PathBuf> {
    for rel in [
        "bin\\JiangCheEngine.exe",
        "JiangCheEngine.exe",
        "bin\\JiangCheVI.exe",
        "JiangCheVI.exe",
        "bin\\larp.exe",
        "larp.exe",
    ] {
        let p = package_root.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 按本机显卡厂商路由直通引擎可执行文件（VODKA v0.8.1 已原生完善 AMD RDNA 兼容与防掉驱动保护，
/// 全系 NVIDIA / AMD / Intel 统一路由至 `bin\JiangCheVI.exe`）：
pub fn find_larp_exe_for_vendor(package_root: &Path, _vendor: GpuVendor) -> Option<PathBuf> {
    find_larp_exe(package_root)
}

/// `data\7952987A\settings.ini` 路径。
pub fn settings_ini_path(data_dir: &Path) -> PathBuf {
    data_dir.join("7952987A").join("settings.ini")
}

/// `data\7952987A\menu_style.ini` 路径（保存主机档位 `console = series-x / series-s` 与部分菜单开关）。
pub fn menu_style_ini_path(data_dir: &Path) -> PathBuf {
    data_dir.join("7952987A").join("menu_style.ini")
}

/// `data\7952987A\controls.ini` 路径（保存键鼠灵敏度、开镜灵敏度、键盘驾驶、Y 轴/滚轮反转及自定义改键）。
pub fn controls_ini_path(data_dir: &Path) -> PathBuf {
    data_dir.join("7952987A").join("controls.ini")
}

/// 返回 `settings.ini`、`menu_style.ini`、`controls.ini` 三份配置文件的最新修改时间，
/// 用于启动器每 ~1 秒实时检测游戏内 F1 菜单的改动并双向拉取。
pub fn larp_ini_max_mtime(data_dir: &Path) -> Option<std::time::SystemTime> {
    [
        settings_ini_path(data_dir),
        menu_style_ini_path(data_dir),
        controls_ini_path(data_dir),
        data_dir.join("7952987A").join("bindings.ini"),
    ]
    .into_iter()
    .filter_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    .max()
}

/// 确保可供玩家编辑的真实生效键位文件 `data\7952987A\controls.ini` 存在：
/// 若尚不存在且 `bin\controls.ini` 存在，则先复制过去作为种子，避免玩家编辑 `bin\controls.ini` 被覆盖忽略。
pub fn ensure_editable_controls_ini(package_root: &Path, data_dir: &Path) -> PathBuf {
    let active = controls_ini_path(data_dir);
    if !active.is_file() {
        let bin_ini = package_root.join("bin").join("controls.ini");
        if bin_ini.is_file() {
            if let Some(parent) = active.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(&bin_ini, &active);
        }
    }
    active
}

/// 若玩家在外部手动编辑了 `bin\controls.ini`（修改时间晚于 `data\7952987A\controls.ini`），
/// 在启动游戏前自动把 `bin\controls.ini` 同步到引擎实际优先读取的 `data\7952987A\controls.ini`，
/// 彻底解决“改哪个 controls.ini 都不生效”的问题。
pub fn sync_controls_ini_from_bin_if_newer(package_root: &Path, data_dir: &Path) -> bool {
    let bin_ini = package_root.join("bin").join("controls.ini");
    if !bin_ini.is_file() {
        return false;
    }
    let active = controls_ini_path(data_dir);
    let bin_mtime = std::fs::metadata(&bin_ini).and_then(|m| m.modified()).ok();
    let active_mtime = std::fs::metadata(&active).and_then(|m| m.modified()).ok();
    let should_copy = match (bin_mtime, active_mtime) {
        (Some(b), Some(a)) => b > a,
        (Some(_), None) => true,
        _ => false,
    };
    if should_copy {
        if let Some(parent) = active.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        return std::fs::copy(&bin_ini, &active).is_ok();
    }
    false
}

/// 同步 `mods\tkc-controls.dll`（汉化版 TKC TrueKeys 原生动作级键鼠）的启用/禁用状态：
/// - 启用时确保根目录 `tkc.ini` 使用 `toggle = F9`（避开 DLSS 5 Home）和 `menu_renderer = desktop`；
/// - 根据 `keep_host_pad` 同步 `bin\truekeys.ini` 的 `host_pad`（`Auto` 键鼠手柄共生 → `keep`；`Keyboard` 仅键鼠 → `ignore`）。
pub fn sync_tkc_controls(package_root: &Path, enabled: bool, keep_host_pad: bool) -> bool {
    let mods = package_root.join("mods");
    let active = mods.join("tkc-controls.dll");
    let disabled = mods.join("tkc-controls.dll.disabled");
    if enabled {
        if !active.is_file() && disabled.is_file() {
            let _ = std::fs::rename(&disabled, &active);
        }
        if active.is_file() {
            let tkc_ini = package_root.join("tkc.ini");
            if !tkc_ini.is_file() {
                let _ = std::fs::write(
                    &tkc_ini,
                    "enabled = on\ntoggle = F9\nmenu_renderer = desktop\ndebug = off\n",
                );
            } else if let Ok(txt) = std::fs::read_to_string(&tkc_ini) {
                // 避免与 DLSS 5 (ReShade) 默认 Home 冲突，自动把默认 toggle = Home 迁为 F9
                if txt.lines().any(|l| l.trim().eq_ignore_ascii_case("toggle = Home")) {
                    let updated = txt
                        .lines()
                        .map(|l| {
                            if l.trim().eq_ignore_ascii_case("toggle = Home") {
                                "toggle = F9"
                            } else {
                                l
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                        + "\n";
                    let _ = std::fs::write(&tkc_ini, updated);
                }
            }
            // 同步 bin\truekeys.ini 的 host_pad：键鼠手柄共生（Auto）设为 keep，仅键鼠设为 ignore
            let truekeys_ini = package_root.join("bin").join("truekeys.ini");
            if let Ok(txt) = std::fs::read_to_string(&truekeys_ini) {
                let want = if keep_host_pad { "keep" } else { "ignore" };
                let mut changed = false;
                let updated: Vec<String> = txt
                    .lines()
                    .map(|l| {
                        let t = l.trim();
                        if !t.starts_with('#') {
                            if let Some((k, v)) = t.split_once('=') {
                                if k.trim().eq_ignore_ascii_case("host_pad") {
                                    if !v.trim().eq_ignore_ascii_case(want) {
                                        changed = true;
                                        return format!("host_pad = {want}");
                                    }
                                }
                            }
                        }
                        l.to_string()
                    })
                    .collect();
                if changed {
                    let _ = std::fs::write(&truekeys_ini, updated.join("\n") + "\n");
                }
            }
            return true;
        }
        false
    } else {
        if active.is_file() {
            if disabled.is_file() {
                let _ = std::fs::remove_file(&disabled);
            }
            let _ = std::fs::rename(&active, &disabled);
        }
        false
    }
}

/// ReVIvedMP 多人联机直连配置（持久化在 `mods\revived-mp.ini`，默认关闭零开销）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevivedConfig {
    pub enabled: bool,
    pub server: String,
    pub name: String,
    pub password: String,
    pub ambient: bool,
    pub ambient_peds: bool,
}

impl Default for RevivedConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            server: "d95ff38918e6.ofalias.net:35728".to_string(),
            name: "JiangChe".to_string(),
            password: String::new(),
            ambient: true,
            ambient_peds: true,
        }
    }
}

/// 在 `mods\` 目录中查找 ReVIvedMP 客户端模组（`revived-*-lan.dll` 或 `.dll.disabled`）。
/// 返回 `(不含 .disabled 的目标路径, 当前是否已启用)`。
pub fn find_revived_dll(package_root: &Path) -> Option<(PathBuf, bool)> {
    let mods = package_root.join("mods");
    let entries = std::fs::read_dir(&mods).ok()?;
    let mut found_disabled: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if lower.starts_with("revived-") && lower.ends_with("-lan.dll") {
            return Some((entry.path(), true));
        }
        if lower.starts_with("revived-") && lower.ends_with("-lan.dll.disabled") {
            let trimmed = name.to_string_lossy();
            let active_name = &trimmed[..trimmed.len() - ".disabled".len()];
            found_disabled = Some(mods.join(active_name));
        }
    }
    found_disabled.map(|p| (p, false))
}

/// 同步 `mods\revived-*-lan.dll` 的启用/禁用状态（未启用时保持 `.disabled`，单人零开销）。
pub fn sync_revived_mod(package_root: &Path, enabled: bool) -> bool {
    let Some((active, is_active)) = find_revived_dll(package_root) else {
        return false;
    };
    let mut disabled_os = active.as_os_str().to_os_string();
    disabled_os.push(".disabled");
    let disabled = PathBuf::from(disabled_os);

    if enabled {
        if !is_active && disabled.is_file() {
            let _ = std::fs::rename(&disabled, &active);
        }
        active.is_file()
    } else {
        if active.is_file() {
            if disabled.is_file() {
                let _ = std::fs::remove_file(&disabled);
            }
            let _ = std::fs::rename(&active, &disabled);
        }
        false
    }
}

/// 清理玩家昵称：剔除控制字符并限制在 1..=24 UTF-8 字节内（符合 ReVIvedMP 服务端协议）。
pub fn sanitize_revived_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if cleaned.is_empty() {
        return "JiangChe".to_string();
    }
    let mut out = String::new();
    for ch in cleaned.chars() {
        if out.len() + ch.len_utf8() > 24 {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "JiangChe".to_string()
    } else {
        out
    }
}

pub fn load_revived_config(package_root: &Path) -> RevivedConfig {
    let mut cfg = RevivedConfig::default();
    let path = package_root.join("mods").join("revived-mp.ini");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return cfg;
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        let as_bool = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
        match key.as_str() {
            "enabled" => cfg.enabled = as_bool,
            "server" if !val.is_empty() => cfg.server = val.to_string(),
            "name" if !val.is_empty() => cfg.name = val.to_string(),
            "password" => cfg.password = val.to_string(),
            "ambient" => cfg.ambient = as_bool,
            "ambient_peds" => cfg.ambient_peds = as_bool,
            _ => {}
        }
    }
    cfg
}

pub fn save_revived_config(package_root: &Path, cfg: &RevivedConfig) -> Result<(), String> {
    let mods_dir = package_root.join("mods");
    let _ = std::fs::create_dir_all(&mods_dir);
    let path = mods_dir.join("revived-mp.ini");
    let server = if cfg.server.trim().is_empty() {
        "127.0.0.1:7777"
    } else {
        cfg.server.trim()
    };
    let name = sanitize_revived_name(&cfg.name);
    let body = format!(
        "# ReVIvedMP 专用服直连配置（由江彻 GTA VI 启动器自动管理）\r\n\
         enabled={}\r\n\
         server={}\r\n\
         name={}\r\n\
         password={}\r\n\
         ambient={}\r\n\
         ambient_peds={}\r\n",
        u8::from(cfg.enabled),
        server,
        name,
        cfg.password.trim(),
        u8::from(cfg.ambient),
        u8::from(cfg.ambient_peds),
    );
    std::fs::write(&path, body).map_err(|e| format!("写入 mods\\revived-mp.ini 失败：{e}"))
}

/// 构造传给 `JiangCheVI.exe` 的 ReVIvedMP 直连环境变量（对齐官方 Join-Larp.ps1 协议）。
pub fn revived_env_pairs(package_root: &Path, cfg: &RevivedConfig) -> Vec<(String, String)> {
    let server = if cfg.server.trim().is_empty() {
        "127.0.0.1:7777".to_string()
    } else {
        cfg.server.trim().to_string()
    };
    let name = sanitize_revived_name(&cfg.name);
    let mods_dir = package_root.join("mods");
    let mut env = vec![
        ("REVIVED_ENABLED".to_string(), "1".to_string()),
        ("REVIVED_SERVER".to_string(), server),
        ("REVIVED_NAME".to_string(), name),
        ("REVIVED_PUPPETS".to_string(), "1".to_string()),
        ("REVIVED_DEDICATED".to_string(), "1".to_string()),
        ("REVIVED_OVERLAY".to_string(), "0".to_string()),
        ("REVIVED_GAME_THREAD".to_string(), "0".to_string()),
        (
            "REVIVED_AMBIENT".to_string(),
            if cfg.ambient { "1" } else { "0" }.to_string(),
        ),
        (
            "REVIVED_AMBIENT_PEDS".to_string(),
            if cfg.ambient_peds { "1" } else { "0" }.to_string(),
        ),
        (
            "REVIVED_LOG".to_string(),
            mods_dir.join("revived-lan-client.log").display().to_string(),
        ),
        (
            "REVIVED_CLIENT_STATUS".to_string(),
            mods_dir
                .join("revived-lan-status.json")
                .display()
                .to_string(),
        ),
    ];
    let pw = cfg.password.trim();
    if !pw.is_empty() {
        env.push(("REVIVED_PASSWORD".to_string(), pw.to_string()));
    }
    let presets = package_root.join("presets").join("locations.tsv");
    if presets.is_file() {
        env.push(("REVIVED_PRESETS".to_string(), presets.display().to_string()));
    }
    env
}

/// 判断整合包是否内置了 `dlssg_for_sm86`（RTX 20/30 DLSS-G 代理 & N 卡全系 XeSS 2x/3x/4x 帧生成代理）。
pub fn has_sm86_bundle(package_root: &Path) -> bool {
    let sm86 = package_root.join("bin").join("dlssg_sm86");
    (sm86.join("proxy").join("winmm.dll").is_file()
        || sm86.join("proxy").join("version.dll").is_file())
        && sm86.join("backend").join("sm86_backend.dll").is_file()
}

/// 按当前显卡架构与 XeSS 补帧设置自动部署/移除 `dlssg_sm86` 代理与 `dlssg_sm86.ini`：
/// - **NVIDIA 全系（RTX 20/30/40/50）开启 XeSS 2x/3x/4x 插帧**且内置 `xefg_kernels.dll` 时：
///   部署 `bin\version.dll` 代理（清理 `winmm.dll` 防双钩），将 `bin\dlssg_sm86.ini` 切换为
///   `Engine=XeSS` + `MaxGeneratedFrames=1|2|3`（对应 2x/3x/4x），无缝接管 DLSS-G 管线输出 XeSS-FG；
/// - **RTX 20/30 关闭 XeSS 插帧**时：部署 `bin\winmm.dll`（清理 `version.dll`），切回 `Engine=DLSS`；
/// - **RTX 40/50 关闭 XeSS 插帧，以及 AMD / Intel 显卡**：移除 `bin\winmm.dll` 与 `bin\version.dll`，100% 原生零干扰！
pub fn sync_sm86_proxy(
    package_root: &Path,
    vendor: GpuVendor,
    native_dlss_fg: bool,
    xess_fg_mult: u8,
    dlss_fg_selected: bool,
) -> Option<&'static str> {
    let bin = package_root.join("bin");
    let winmm_dst = bin.join("winmm.dll");
    let version_dst = bin.join("version.dll");
    let sm86_dir = bin.join("dlssg_sm86");
    let winmm_src = sm86_dir.join("proxy").join("winmm.dll");
    let version_src = sm86_dir.join("proxy").join("version.dll");
    let has_xefg = sm86_dir.join("xefg").join("xefg_kernels.dll").is_file();

    let copy_if_diff = |src: &Path, dst: &Path| -> bool {
        let same_size = std::fs::metadata(src).ok().map(|m| m.len())
            == std::fs::metadata(dst).ok().map(|m| m.len());
        if !same_size {
            let _ = std::fs::copy(src, dst);
        }
        dst.is_file()
    };

    // 仅在 N 卡需要 XeSS 3x/4x 超倍插帧时由 dlssg_sm86 接管（Intel 原生 libxess_fg.dll 在非 I 卡上限 2x）；
    // 全系 2x XeSS 插帧统一走引擎原生 xefg.rs（LARP_XESS_FG=2），彻底杜绝与 version.dll 双钩互杀导致失效。
    if vendor == GpuVendor::Nvidia && xess_fg_mult >= 3 && has_sm86_bundle(package_root) && has_xefg {
        if winmm_dst.is_file() {
            let _ = std::fs::remove_file(&winmm_dst);
        }
        let max_gen = match xess_fg_mult {
            3 => 2,
            4.. => 3,
            _ => 1,
        };
        let ini = format!(
            "; dlssg_sm86 v0.4.3 — 由江彻 GTA VI 启动器自动配置（N 卡 XeSS {xess_fg_mult}x 帧生成）\r\n\
[General]\r\nEnabled=1\r\n\r\n\
[FrameGeneration]\r\nEngine=XeSS\r\nMaxGeneratedFrames={max_gen}\r\n\r\n\
[DLSSG]\r\nOptimized=1\r\nMode=Quality\r\nPreset=A\r\n\r\n\
[XeSSFG]\r\nMode=Quality\r\nFlowResolution=Middle\r\nUseHudless=Auto\r\n\r\n\
[SuperResolution]\r\nMode=Off\r\n\r\n\
[RayReconstruction]\r\nMode=Off\r\n\r\n\
[Runtime]\r\nMode=Bundled\r\n\r\n\
[Logging]\r\nLevel=1\r\nDirectory=dlssg_sm86\\logs\r\n"
        );
        let _ = std::fs::write(bin.join("dlssg_sm86.ini"), ini);
        let src = if version_src.is_file() { &version_src } else { &winmm_src };
        let dst = if version_src.is_file() { &version_dst } else { &winmm_dst };
        return copy_if_diff(src, dst).then_some("xess");
    }

    if version_dst.is_file() {
        let _ = std::fs::remove_file(&version_dst);
    }

    // 仅在 RTX 20/30 用户明确开启 DLSS 帧生成时按需部署 winmm.dll，绝不劫持 SuperResolution（Mode=Off），
    // 平时或预编译期间彻底清理 winmm.dll，避免与 Menyoo/Streamline 双钩引发拖影或驱动死锁重启。
    let need_sm86 =
        vendor == GpuVendor::Nvidia && !native_dlss_fg && dlss_fg_selected && has_sm86_bundle(package_root);
    if need_sm86 {
        let ini = "; DLSSG for SM86 v0.4.3 — 已由江彻 GTA VI 启动器按需激活（仅 RTX 20/30 DLSS-G）\r\n\
[General]\r\nEnabled=1\r\n\r\n\
[FrameGeneration]\r\nEngine=DLSS\r\nMaxGeneratedFrames=5\r\n\r\n\
[DLSSG]\r\nOptimized=1\r\nMode=Quality\r\nPreset=A\r\n\r\n\
[XeSSFG]\r\nMode=Quality\r\nFlowResolution=Middle\r\nUseHudless=Auto\r\n\r\n\
[SuperResolution]\r\nMode=Off\r\n\r\n\
[RayReconstruction]\r\nMode=Off\r\n\r\n\
[Runtime]\r\nMode=Bundled\r\n\r\n\
[Logging]\r\nLevel=1\r\nDirectory=dlssg_sm86\\logs\r\n";
        let _ = std::fs::write(bin.join("dlssg_sm86.ini"), ini);
        copy_if_diff(&winmm_src, &winmm_dst).then_some("dlss")
    } else {
        if winmm_dst.is_file() {
            let _ = std::fs::remove_file(&winmm_dst);
        }
        None
    }
}

/// 静默自动设置 NVIDIA 着色器堆（`0x001ABC0F`）与全局着色器缓存上限（>= 10 GB），避免 `0x887A0005` 掉驱动与反复重编卡顿。
/// 必须在后台线程非阻塞执行并加 4 秒超时上限，绝不允许阻塞启动器 UI 主线程或留下僵尸子进程！
pub fn ensure_nvidia_shader_heap(larp_exe: &Path, hw: &HardwareReport) {
    if hw.gpu_vendor != crate::host::GpuVendor::Nvidia || hw.gpu_vram_gb == 0 {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let exe = larp_exe.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("jc-nv-profile".into())
            .spawn(move || {
                let Ok(mut child) = std::process::Command::new(&exe)
                    .arg("nv-profile")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                else {
                    return;
                };
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => return,
                        Ok(None) if std::time::Instant::now() < deadline => {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                        _ => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return;
                        }
                    }
                }
            });
    }
}

/// 直接写入 `bin\larp-switches.ini`（取代旧 `victory.exe` 写开关的职责），
/// 完整保留 `v10` 全套优化并根据每台电脑的硬件画像自适应调整，绝不写死单一配置！
pub fn write_larp_switches(
    package_root: &Path,
    data_dir: &Path,
    cache_dir: &Path,
    options: &LaunchOptions,
    hw: &HardwareReport,
    rt_tier: u8,
) -> std::io::Result<PathBuf> {
    let bin = package_root.join("bin");
    let _ = std::fs::create_dir_all(&bin);
    let switches_path = bin.join("larp-switches.ini");

    let rec = hw.recommend();
    let is_nvidia = hw.gpu_vendor == GpuVendor::Nvidia;
    let mut lines: Vec<String> = Vec::with_capacity(36);
    lines.push("; Written directly by JiangChe Launcher (direct engine mode).".to_string());
    lines.push("; F1 in-game settings live in data\\7952987A\\settings.ini (never blindly overwritten).".to_string());
    lines.push(String::new());

    // 帧率上限：VODKA v0.7.3 的 settings.ini 仅接受 20/30/40/60，1000 必须通过 LARP_FRAME_RATE=1000 环境变量生效
    if options.fps_cap == FpsCap::Unlimited {
        lines.push("LARP_FRAME_RATE=1000".to_string());
    }
    // 固定基础开关（严格对齐原版 VODKA v0.7.7 默认策略：不再强写 LARP_PRIORITY_BOOST=keep，
    // 防止后台/换页线程在显存或内存吃紧时被动态提权反抢主渲染线程）
    lines.push("LARP_DENORMALS=flush".to_string());
    // 16 GB 及以下内存：BCPack 8 GB、ZLIB 放宽至 4096 MB 折中，既防老缓存反复淘汰重解压，也守住 16 GB 内存安全线。
    let dstorage_gb = if hw.ram_gb > 0 && hw.ram_gb <= 16 { 8 } else { 16 };
    lines.push(format!("LARP_DSTORAGE_CACHE_GB={dstorage_gb}"));
    if hw.ram_gb > 0 && hw.ram_gb <= 16 {
        lines.push("LARP_DSTORAGE_ZLIB_CAP_MB=4096".to_string());
    }
    // 严格对齐原版 VODKA v0.7.7 满血性能：不强开 LARP_COPY_SLAB_BUDGET=1，也不强设 LARP_PIPELINE_WAIT_MS=8！
    let _ = rec.pipeline_wait_ms;
    // 将启动器亮白 / 暗黑液态玻璃主题及 8 套主题强调色同步给引擎内所有叠加 UI（两段式预热、F1 设置、F2/F3 浮层、字幕栏）
    let is_light = crate::theme::is_light();
    lines.push(format!(
        "LARP_UI_THEME={}",
        if is_light { "light" } else { "dark" }
    ));
    let pal = crate::theme::palette();
    let [r, g, b, _] = pal.brand.to_srgba_unmultiplied();
    let overlay_preset = if is_light {
        "jiangche-light"
    } else {
        "jiangche-dark"
    };
    // Note: larp-switches.ini splits comments on `;` and `#`, so pass `,` and bare 6-digit hex.
    lines.push(format!(
        "LARP_OVERLAY_THEME={overlay_preset},accent={r:02x}{g:02x}{b:02x}"
    ));
    // 重要：不再向 bin\larp-switches.ini 写入 LARP_COMMUNITY_PERF_OPTS / LARP_TURBO_MODE /
    // LARP_STREAM_BUDGET / !LARP_DLSS_PRESET！这 4 项全部归口到 data\7952987A\menu_style.ini
    // 进行真正的双向同步，彻底避免环境变量在 F1 菜单里把它们锁死成 `env` 或顶掉玩家在 F1 的修改！

    // 严禁下发 LARP_HOST_FLOAT=3（bit 1 即 legacy_mul，会关闭 0*NaN=0 保护导致植被/树叶/PBR 材质持续闪烁）
    // 与 LARP_HOST_NATIVE16=1（降低着色器浮点精度引发树叶/远处材质抖动），全部保持 VODKA v0.7.3 原生安全默认。
    let _ = rec.host_float_mask;

    // 按本机物理核心数自适应录制线程：vodka-073 已开启 6 线程 LARP_DEFER_LISTS 延迟翻译池，
    // ≤6 核 CPU 保持引擎原生 5 线程，避免 7+6=13 重载线程抢 6 核拖爆 thin_wait_ms；仅 ≥8 核开启扩展录制线程。
    if hw.physical_cores >= 8 {
        lines.push(format!("LARP_SUBRENDER_WORKERS={}", rec.subrender_workers));
    }
    // 保持 DSP 混响与音频通道完整（引擎已开启 LARP_AUDIO_ASYNC=1 异步解码，避免导航/电话语音偏小发干）
    lines.push("LARP_DSP_REVERB=1".to_string());
    // 强制英文输入法防 WASD 弹出中文候选用框（默认开启，可由启动器选项关闭）
    lines.push(format!("LARP_IME_DETACH={}", if options.ime_english { 1 } else { 0 }));
    // display_mode 归口到 data\7952987A\settings.ini 双向同步，不再写 LARP_DISPLAY_MODE 环境变量锁死 F1 面板。

    // 仅当用户在「更多画面微调」里显式关闭共享别名池时写 LARP_ALIAS_SHARE=0；
    // 否则不下发，完全交由原版 VODKA v0.7.7 引擎 cardmem.rs 按本机显存预算自动决定（紧显存自动开、大显存不强开）。
    let _ = rec.alias_share;
    if options.disable_alias_share {
        lines.push("LARP_ALIAS_SHARE=0".to_string());
    }
    // 显式下发 LARP_HEAP_DIRECT=0/1：防止 AMD vodka-rdna 内核在 Win11 24H2 + ReBAR 下暗中默认开启
    // 显存直写导致 RX 7900 XT 游玩 15–20 分钟后触发 GPU 队列死锁 / TDR 掉驱动；BIOS ReBAR 照常开启零影响。
    lines.push(format!("LARP_HEAP_DIRECT={}", if options.heap_direct { 1 } else { 0 }));

    // 3 档光追开关：
    // 0 = 路线A：跳过 31 组重度远景/时域光追阴影（保留反射、RTGI 及 DEFRAG_SCAN 显存整理着色器）
    // 1 = 完整光追（原版光影）
    // 2 = 关闭光追（LARP_RT=off）
    if rt_tier == 2 {
        lines.push("LARP_RT=off".to_string());
    } else if rt_tier == 0 {
        lines.push(format!("LARP_LEAVE_OUT={ROUTE_A_RT_SHADOW_HASHES}"));
    }

    // 引擎原生 Fuji3510 去除黄色滤镜（D3D12 呈现层 16³ 3D LUT）
    if options.fuji3510_deyellow {
        lines.push("LARP_FUJI3510=1".to_string());
    }

    // 强制 16× 各向异性过滤（由启动器选项控制）+ 原生头发瓦片阴影修复补丁（hair.rs）
    if options.aniso_16 {
        lines.push("LARP_ANISO_16=1".to_string());
    }
    if options.nvidia_shadow_replace == "0" {
        lines.push("LARP_NVIDIA_SHADOW_REPLACE=0".to_string());
    }
    lines.push("LARP_HAIR_TILE_SHADOWS=1".to_string());

    // NVIDIA DLSS 光线重建完全由 settings.ini 中的 ray_reconstruction = on/off 控制，
    // 不再通过 LARP_RR=1 环境变量把游戏内 F1 选项锁死为只读。

    // Intel XeSS 3.0.2 原生插帧 + XeLL 低延迟（与 NVIDIA Reflex 严格互斥）：
    // 注意：当 N 卡选 3x/4x 且由 dlssg_sm86 (Engine=XeSS) 接管 DLSS-G 管线时，严禁同时下发 LARP_XESS_FG，
    // 否则引擎看到 LARP_XESS_FG 会关闭 DLSS-G 管线导致代理无法生效！
    let nv_sm86_xess = is_nvidia
        && options.xess_fg_mult >= 3
        && has_sm86_bundle(package_root)
        && bin.join("dlssg_sm86").join("xefg").join("xefg_kernels.dll").is_file();
    if !nv_sm86_xess {
        if options.xess_fg_mult >= 2 {
            lines.push(format!("LARP_XESS_FG={}", options.xess_fg_mult.min(4)));
        } else if options.frame_generator_override.eq_ignore_ascii_case("xess") {
            lines.push("LARP_XESS_FG=2".to_string());
        }
    }

    // AMD 显卡自动对齐 yotikz / vodka-rdna 兼容策略：
    // 1. LARP_HOST_MAX_WAVE=32：强制走经过海量验证的 Wave32 着色器路径，绕开 amdxc64.dll Wave64 编译崩溃；
    // 2. 不默认开启 LARP_D3D12_DRED=1（完整 DRED 在 AMD 并行编译管线时极易 1 秒触发 0x887A0005 TDR 掉驱动）；
    // 3. LARP_ANTI_LAG=1/0：启用原生 AMD Anti-Lag 2 低延迟（若启用 XeSS 插帧则自动让位给 Intel XeLL）。
    if hw.gpu_vendor == GpuVendor::Amd {
        lines.push("LARP_HOST_MAX_WAVE=32".to_string());
        let xess_fg_on = options.xess_fg_mult >= 2
            || options.frame_generator_override.eq_ignore_ascii_case("xess");
        let _ = xess_fg_on;
    }

    // Streamline / DLSS（仅 N 卡下发，同时提供 LARP_DLSS_PATH 与 LARP_STREAMLINE_DIR 启用 DLSS 帧生成）、AMD FSR 与 Intel XeSS（全卡可用）路径
    if is_nvidia {
        let streamline_dir = bin.join("nvidia-sdk").join("Streamline").join("bin").join("x64");
        if streamline_dir.is_dir() {
            lines.push(format!("LARP_DLSS_PATH={}", streamline_dir.display()));
            lines.push(format!("LARP_STREAMLINE_DIR={}", streamline_dir.display()));
        }
        // RTX 40 系开启 4x/6x（或手动强制开启 MFG 解锁器）时，下发引擎原生识别的
        // `LARP_MFG_UNLOCKER=<绝对路径>\MFGUnlocker.dll`，使 vodka-073 在 slInit 前加载解锁器并放开 4x 多帧生成；
        // RTX 50 系原生支持多帧生成不挂钩子；RTX 20/30 已由 dlssg_sm86 代理接管时避免双钩冲突。
        let mfg_dll = bin.join("mfg").join("MFGUnlocker.dll");
        if mfg_dll.is_file() {
            let upper = hw.gpu_name.to_ascii_uppercase();
            let is_rtx50 = upper.contains("RTX 50") || upper.contains("BLACKWELL");
            let is_rtx40 = upper.contains("RTX 40") || upper.contains("ADA");
            let fg_wants_mfg = matches!(
                options.framegen,
                crate::options::FrameGen::Dlss3x | crate::options::FrameGen::Dlss4x
            );
            let want_mfg = if nv_sm86_xess {
                false
            } else {
                match options.mfg_mode {
                    crate::options::MfgMode::On => true,
                    crate::options::MfgMode::Off => false,
                    crate::options::MfgMode::Auto => {
                        if is_rtx50 {
                            false
                        } else if is_rtx40 {
                            fg_wants_mfg
                        } else {
                            !has_sm86_bundle(package_root)
                                && matches!(
                                    options.framegen,
                                    crate::options::FrameGen::Dlss
                                        | crate::options::FrameGen::Dlss3x
                                        | crate::options::FrameGen::Dlss4x
                                )
                        }
                    }
                }
            };
            if want_mfg {
                lines.push(format!("LARP_MFG_UNLOCKER={}", mfg_dll.display()));
            }
        }
    }
    let fsr_dir = bin.join("fsr");
    if fsr_dir.is_dir() {
        lines.push(format!("LARP_FSR_PATH={}", fsr_dir.display()));
    }
    let xess_dir = bin.join("xess");
    if xess_dir.is_dir() {
        lines.push(format!("LARP_XESS_PATH={}", xess_dir.display()));
    }

    // 游戏语言与引擎叠加 UI 语言同步（VODKA v0.7.3 使用 LARP_GAME_LANGUAGE + LARP_LANGUAGE）
    match options.ui_language {
        crate::options::UiLanguage::ZhCn => {
            lines.push("LARP_GAME_LANGUAGE=zh-CN".to_string());
            lines.push("LARP_LANGUAGE=zh-CN".to_string());
        }
        crate::options::UiLanguage::En => {
            lines.push("LARP_GAME_LANGUAGE=en-US".to_string());
            lines.push("LARP_LANGUAGE=en-US".to_string());
        }
        crate::options::UiLanguage::Auto => {
            lines.push("LARP_LANGUAGE=zh-CN".to_string());
        }
    }

    // resolution 必须通过 LARP_RESOLUTION 下发：VODKA 0.8.1 将 resolution 标为 at_launch()，会直接忽略 settings.ini 里的该键。
    let launch_res = match options.resolution {
        Resolution::Default => None,
        Resolution::P720 => Some("1280x720".to_string()),
        Resolution::P900 => Some("1664x936".to_string()),
        Resolution::P1080 => Some("1920x1080".to_string()),
        Resolution::P1440 => Some("2560x1440".to_string()),
        Resolution::P2160 => Some("3840x2160".to_string()),
        _ => options.size().map(|(w, h)| format!("{w}x{h}")),
    };
    if let Some(res) = launch_res {
        lines.push(format!("LARP_RESOLUTION={res}"));
    }
    // 对齐原版 VODKA v0.7.7 默认开启 LARP_DEFER_LISTS=1（实测城市帧率 +6.8%、GPU 满载，省去 60 秒试跑抖动）
    lines.push("LARP_DEFER_LISTS=1".to_string());
    // 默认解锁全部终极版/附加 DLC（vodka-073 / vodka-rdna 原生 xstore.rs 支持，零着色器缓存失效）
    lines.push("LARP_OWNED=9PN4LLBR8RCH,9PLVSSH8849X".to_string());
    // 默认开启社区动态天气与自由漫游天空雨丝修复（vodka-077 原生内置 weather.rs + rain.rs；
    // 若不设 LARP_RAIN_FIX=1，自由漫游雨天只湿地面和车身、天空不下雨丝！）
    lines.push("LARP_WEATHER_FIX=1".to_string());
    lines.push("LARP_RAIN_FIX=1".to_string());

    // 超宽带鱼屏（含 5120x1440 / 3440x1440 / 2560x1080 / 3840x1600 及任意非 16:9 自定义分辨率）：
    // 自动激活引擎内置 larp-ultrawide 并同步 bin\ultrawide\uw-options.ini，实现真宽屏 0 拉伸 0 黑边全屏渲染。
    let uw_size = options.size().filter(|&(w, h)| {
        w >= 640 && h >= 360 && (w as i64 * 9 - h as i64 * 16).abs() > (h as i64)
    });
    let uw_ini = bin.join("ultrawide").join("uw-options.ini");
    if let Some((uw_w, uw_h)) = uw_size {
        lines.push("LARP_ULTRAWIDE=1".to_string());
        if options.stretch {
            lines.push("LARP_BORDERLESS_STRETCH=1".to_string());
        }
        let uw_dir = bin.join("ultrawide");
        let _ = std::fs::create_dir_all(&uw_dir);
        // Never enable larp-ultrawide's DPI-unaware borderless_fullscreen watcher: it fights
        // host.rs::fit_borderless (Per-Monitor DPI v2) and crops 32:9 / 21:9 / 16:10 displays.
        let uw_content = format!(
            "// Auto-synced by JiangChe Launcher for true aspect-correct ultrawide (no competing window watcher)\n\
             auto_res = false\n\
             res_x = {uw_w}\n\
             res_y = {uw_h}\n\
             borderless_fullscreen = false\n\
             scale_to_fit = false\n\
             stretch_to_fit = false\n\
             fov_scale =\n\
             hud_scale = 1\n\
             loading_art = fit\n\
             disable_upscaling = off\n\
             ignore_gamever = false\n"
        );
        let _ = std::fs::write(&uw_ini, uw_content);
    } else if uw_ini.is_file() {
        let _ = std::fs::remove_file(&uw_ini);
    }

    // 第一人称 F7 快捷键：启动器关闭第一人称时一并禁用 F7 热键，避免误触切换人称（游戏内 F1 仍可手动开启）
    if !options.first_person {
        lines.push("LARP_FIRST_PERSON_HOTKEY=0".to_string());
    }

    // 跳过开场 Bink 动画：vodka-081 由 larp-hle::modules::bink 消费 LARP_SKIP_BINK=1
    if options.skip_bink {
        lines.push("LARP_SKIP_BINK=1".to_string());
    }

    // 显式指向整合包根目录 mods\（确保 ViceHook.dll / NetEaseRadio.asi 等全部加载）
    let mods_dir = package_root.join("mods");
    if mods_dir.is_dir() {
        lines.push(format!("!LARP_MODS_DIR={}", mods_dir.display()));
    }

    // 控制方式：
    // 1) 纯手柄 / DualSense：下发 LARP_MNK=0 彻底禁用键鼠映射；
    // 2) TKC 原生动作级键鼠（TrueKeys 内核）：由 mods\tkc-controls.dll 接管，必须下发 LARP_MNK=0 + LARP_PROMPTS=xbox 防止与 VODKA 内置键鼠冲突；
    // 3) 其余情况：使用 VODKA 内置唯一固定单键位 bindings.ini。
    let tkc_active = options.tkc_controls
        && !options.disable_all_custom_mods
        && !matches!(
            options.controls_mode,
            crate::options::ControlsMode::Gamepad | crate::options::ControlsMode::DualSense
        )
        && package_root.join("mods").join("tkc-controls.dll").is_file();
    // 手柄游玩时自动隐藏 Windows 鼠标指针（动鼠标、按 F1 或切窗口时自动恢复；纯手柄与自动模式均生效）。
    lines.push("LARP_HIDE_PAD_CURSOR=1".to_string());
    // 若启用了 GHST F4 修改器，禁用 SDL3 手柄读取回退至原生 XInputGetState（PlayStation 手柄仍走原生 HID 读卡器不受影响），
    // 使 GHST 的 XInputGetState IAT 拦截重新生效，彻底解决手柄操作 GHST 时按 B 蹲下等串键问题。
    if !options.disable_all_custom_mods
        && package_root.join("mods").join("ghst-trainer.dll").is_file()
    {
        lines.push("LARP_SDL=0".to_string());
    }
    if matches!(
        options.controls_mode,
        crate::options::ControlsMode::Gamepad | crate::options::ControlsMode::DualSense
    ) {
        lines.push("LARP_MNK=0".to_string());
    } else if tkc_active {
        lines.push("LARP_MNK=0".to_string());
        lines.push("LARP_PROMPTS=xbox".to_string());
    } else {
        let bindings_path = data_dir.join("7952987A").join("bindings.ini");
        lines.push(format!("!LARP_MNK_BINDINGS={}", bindings_path.display()));
    }
    lines.push(format!("!LARP_DATA_DIR={}", data_dir.display()));
    lines.push(format!("!LARP_CACHE_DIR={}", cache_dir.display()));

    // 如果玩家在 bin\larp-extra.ini 里写了额外高级覆写，依然兼容追加
    let extra_ini = bin.join("larp-extra.ini");
    if let Ok(extra_text) = std::fs::read_to_string(&extra_ini) {
        let trimmed = extra_text.trim();
        if !trimmed.is_empty() {
            lines.push(String::new());
            lines.push("; user overrides from bin\\larp-extra.ini:".to_string());
            lines.push(trimmed.to_string());
        }
    }

    let content = lines.join("\r\n") + "\r\n";
    atomic_write_text(&switches_path, &content)?;
    Ok(switches_path)
}

/// 反向同步：从 `data\7952987A\settings.ini` 和 `menu_style.ini` 读取游戏内 F10 保存的最新设置回启动器 `LaunchOptions`。
/// 确保在游戏内 F10 改完设置退出后，启动器立刻同步，绝不会被旧值覆盖！
pub fn pull_from_larp_ini(data_dir: &Path, options: &mut LaunchOptions) -> bool {
    let mut changed = false;
    let ini = settings_ini_path(data_dir);
    if let Ok(text) = std::fs::read_to_string(&ini) {
        let map = parse_ini_kv(&text);
        if let Some(res) = map.get("resolution") {
            let trimmed = res.trim().to_ascii_lowercase();
            let parsed = match trimmed.as_str() {
                "1280x720" => Some((Resolution::P720, None)),
                "1664x936" | "1600x900" => Some((Resolution::P900, None)),
                "1920x1080" => Some((Resolution::P1080, None)),
                "2560x1440" => Some((Resolution::P1440, None)),
                "3840x2160" => Some((Resolution::P2160, None)),
                "2560x1080" => Some((Resolution::W2560x1080, None)),
                "3440x1440" => Some((Resolution::W3440x1440, None)),
                "3840x1600" => Some((Resolution::W3840x1600, None)),
                "5120x1440" => Some((Resolution::W5120x1440, None)),
                "default" => Some((Resolution::Default, None)),
                other => other.split_once('x').and_then(|(w, h)| {
                    let w = w.trim().parse::<u32>().ok()?;
                    let h = h.trim().parse::<u32>().ok()?;
                    (w >= 640 && h >= 480).then_some((Resolution::Custom, Some((w, h))))
                }),
            };
            if let Some((r, custom)) = parsed {
                if options.resolution != r {
                    options.resolution = r;
                    changed = true;
                }
                if let Some((w, h)) = custom
                    && (options.custom_width != w || options.custom_height != h)
                {
                    options.custom_width = w;
                    options.custom_height = h;
                    changed = true;
                }
            }
        }
        if let Some(fps) = map.get("frame_rate") {
            let parsed = match fps.trim() {
                "30" => Some(FpsCap::Thirty),
                "60" => Some(FpsCap::Sixty),
                "120" | "1000" | "unlimited" => Some(FpsCap::Unlimited),
                // "default" 时保持当前（含 Unlimited 通过 LARP_FRAME_RATE=1000 生效），绝不把不限帧降级回 60
                _ => None,
            };
            if let Some(f) = parsed && options.fps_cap != f {
                options.fps_cap = f;
                changed = true;
            }
        }
        if let Some(up) = map.get("upscaler") {
            let parsed = match up.trim().to_ascii_lowercase().as_str() {
                "off" => Some(UpscalerKind::Off),
                "default" => Some(UpscalerKind::Auto),
                "dlss" => Some(UpscalerKind::Dlss),
                "fsr" => Some(UpscalerKind::Fsr),
                "xess" => Some(UpscalerKind::Xess),
                _ => None,
            };
            if let Some(u) = parsed && options.upscaler != u {
                options.upscaler = u;
                if u == UpscalerKind::Off {
                    options.dlss_mode = DlssMode::Off;
                } else if options.dlss_mode == DlssMode::Off {
                    options.dlss_mode = DlssMode::Balanced;
                }
                changed = true;
            }
        }
        if let Some(mode) = map.get("upscaler_mode") {
            let parsed = match mode.trim().to_ascii_lowercase().as_str() {
                "native" | "dlaa" => Some(DlssMode::Dlaa),
                "ultra quality" | "quality" => Some(DlssMode::Quality),
                "balanced" => Some(DlssMode::Balanced),
                "performance" => Some(DlssMode::Performance),
                "ultra performance" => Some(DlssMode::UltraPerformance),
                _ => None,
            };
            if let Some(m) = parsed && options.dlss_mode != m {
                options.dlss_mode = m;
                changed = true;
            }
        }
        if let Some(fg) = map.get("frame_generation") {
            let fg_l = fg.trim().to_ascii_lowercase();
            let gen_l = map.get("frame_generator").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
            if gen_l == "xess" {
                let mult: u8 = match fg_l.as_str() {
                    "off" | "0" => 0,
                    "3x" => 3,
                    "4x" => 4,
                    _ => 2,
                };
                if options.xess_fg_mult != mult {
                    options.xess_fg_mult = mult;
                    changed = true;
                }
                if mult == 0 {
                    if options.frame_generator_override.eq_ignore_ascii_case("xess") {
                        options.frame_generator_override.clear();
                        changed = true;
                    }
                    if options.framegen != FrameGen::Off {
                        options.framegen = FrameGen::Off;
                        changed = true;
                    }
                } else if !options.frame_generator_override.eq_ignore_ascii_case("xess") {
                    options.frame_generator_override = "xess".to_string();
                    changed = true;
                }
            } else {
                if options.xess_fg_mult != 0 {
                    options.xess_fg_mult = 0;
                    changed = true;
                }
                if matches!(gen_l.as_str(), "dlss" | "fsr")
                    && !options.frame_generator_override.is_empty()
                    && !options.frame_generator_override.eq_ignore_ascii_case(&gen_l)
                {
                    options.frame_generator_override = gen_l.clone();
                    changed = true;
                }
                let parsed = if fg_l == "off" || fg_l == "0" || fg_l == "default" {
                    Some(FrameGen::Off)
                } else if fg_l == "2x" || fg_l == "on" {
                    if gen_l == "fsr" { Some(FrameGen::Fsr3) } else { Some(FrameGen::Dlss) }
                } else if fg_l == "3x" {
                    Some(FrameGen::Dlss3x)
                } else if fg_l == "4x" || fg_l == "5x" || fg_l == "6x" {
                    Some(FrameGen::Dlss4x)
                } else {
                    None
                };
                if let Some(f) = parsed && options.framegen != f {
                    options.framegen = f;
                    changed = true;
                }
            }
        }
        if let Some(rr) = map.get("ray_reconstruction") {
            let on = matches!(rr.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true");
            if options.dlss_rr != on {
                options.dlss_rr = on;
                changed = true;
            }
        }
        if let Some(dm) = map.get("display_mode") {
            let wm = match dm.trim().to_ascii_lowercase().as_str() {
                "windowed" | "window" | "0" => Some(crate::options::WindowMode::Windowed),
                "borderless" | "fullscreen" | "1" => Some(crate::options::WindowMode::Borderless),
                _ => None,
            };
            if let Some(w) = wm && options.window != w {
                options.window = w;
                changed = true;
            }
        }
        if let Some(tex) = map.get("texture_detail") {
            let parsed = match tex.trim().to_ascii_lowercase().as_str() {
                "default" | "full" | "0" => Some(TextureDetail::Full),
                "1 level down" | "1" => Some(TextureDetail::High),
                "2 levels down" | "2" => Some(TextureDetail::Medium),
                _ => None,
            };
            if let Some(t) = parsed && options.texture_detail != t {
                options.texture_detail = t;
                changed = true;
            }
        }
        if let Some(sh) = map.get("upscaler_sharpening") {
            let parsed = match sh.trim().to_ascii_lowercase().as_str() {
                "off" | "0" | "0.0" => Some(Sharpen::Off),
                "0.1" | "0.2" | "0.3" | "0.4" => Some(Sharpen::Soft),
                "0.5" | "0.6" | "0.7" | "0.8" => Some(Sharpen::Crisp),
                "0.9" | "1" | "1.0" => Some(Sharpen::Max),
                _ => None,
            };
            if let Some(s) = parsed && options.sharpen != s {
                options.sharpen = s;
                changed = true;
            }
        }
        if let Some(hdr) = map.get("hdr") {
            let v = hdr.trim().eq_ignore_ascii_case("on") || hdr.trim() == "1";
            if options.hdr != v {
                options.hdr = v;
                changed = true;
            }
        }
        if let Some(exp) = map.get("exposure") {
            let v = exp.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.exposure_ev != next {
                options.exposure_ev = next;
                changed = true;
            }
        }
        if let Some(gam) = map.get("gamma") {
            let v = gam.trim();
            let next = if v.eq_ignore_ascii_case("default") {
                -1
            } else {
                v.parse::<i8>().unwrap_or(options.gamma_level)
            };
            if options.gamma_level != next {
                options.gamma_level = next;
                changed = true;
            }
        }
        if let Some(taa) = map.get("taa") {
            let v = taa.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.taa_mode != next {
                options.taa_mode = next;
                changed = true;
            }
        }
        if let Some(si) = map.get("sync_interval") {
            let v = si.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.sync_interval != next {
                options.sync_interval = next;
                changed = true;
            }
        }
        if let Some(hs) = map.get("hud_scale") {
            let v = hs.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.hud_scale != next {
                options.hud_scale = next;
                changed = true;
            }
        }
        if let Some(sm) = map.get("scaling_mode") {
            let v = sm.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.scaling_mode != next {
                options.scaling_mode = next;
                changed = true;
            }
        }
        if let Some(mb) = map.get("motion_blur") {
            let next = match mb.trim().to_ascii_lowercase().as_str() {
                "off" | "0" => Some(crate::options::MotionBlur::Off),
                "on" | "1" => Some(crate::options::MotionBlur::On),
                "default" => Some(crate::options::MotionBlur::Default),
                _ => None,
            };
            if let Some(m) = next && options.motion_blur != m {
                options.motion_blur = m;
                changed = true;
            }
        }
        if let Some(mbl) = map.get("motion_blur_limit") {
            let v = mbl.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.motion_blur_limit != next {
                options.motion_blur_limit = next;
                changed = true;
            }
        }
        if let Some(mbs) = map.get("motion_blur_scale") {
            let v = mbs.trim();
            let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
            if options.motion_blur_scale != next {
                options.motion_blur_scale = next;
                changed = true;
            }
        }
        if let Some(lang) = map.get("language") {
            let next = match lang.trim().to_ascii_lowercase().as_str() {
                "zh-cn" => Some(crate::options::UiLanguage::ZhCn),
                "en" => Some(crate::options::UiLanguage::En),
                "default" | "auto" => Some(crate::options::UiLanguage::Auto),
                _ => None,
            };
            if let Some(l) = next && options.ui_language != l {
                options.ui_language = l;
                changed = true;
            }
        }
        if let Some(rf) = map.get("reflex") {
            let next = match rf.trim().to_ascii_lowercase().as_str() {
                "off" | "0" => Some(ReflexMode::Off),
                "on" | "1" => Some(ReflexMode::On),
                "boost" | "2" => Some(ReflexMode::Boost),
                _ => None,
            };
            if let Some(r) = next && options.reflex != r {
                options.reflex = r;
                changed = true;
            }
        }
        if let Some(fp) = map.get("first_person") {
            let v = fp.trim().eq_ignore_ascii_case("on") || fp.trim() == "1";
            if options.first_person != v {
                options.first_person = v;
                changed = true;
            }
        }
        if let Some(cvv) = map.get("nvapi_cvv") {
            let v = cvv.trim().eq_ignore_ascii_case("on") || cvv.trim() == "1";
            if options.nvapi_cvv != v {
                options.nvapi_cvv = v;
                changed = true;
            }
        }
        if let Some(nr) = map.get("neural_rendering") {
            let v = nr.trim().eq_ignore_ascii_case("on") || nr.trim() == "1";
            if options.neural_rendering != v {
                options.neural_rendering = v;
                changed = true;
            }
        }
        if let Some(nrs) = map.get("neural_rendering_scale") {
            let v = nrs.trim();
            let next = if v.eq_ignore_ascii_case("default") || v == "100%" {
                String::new()
            } else {
                v.to_string()
            };
            if options.neural_rendering_scale != next {
                options.neural_rendering_scale = next;
                changed = true;
            }
        }
        let pull_str = |key: &str, dst: &mut String, ch: &mut bool| {
            if let Some(raw) = map.get(key) {
                let v = raw.trim();
                let next = if v.eq_ignore_ascii_case("default") { String::new() } else { v.to_string() };
                if *dst != next {
                    *dst = next;
                    *ch = true;
                }
            }
        };
        pull_str("hdr_paper_white", &mut options.hdr_paper_white, &mut changed);
        pull_str("hdr_peak_nits", &mut options.hdr_peak_nits, &mut changed);
        pull_str("hud_placement", &mut options.hud_placement, &mut changed);
        pull_str("vignette", &mut options.vignette, &mut changed);
        pull_str("film_grain", &mut options.film_grain, &mut changed);
        pull_str("lens_flares", &mut options.lens_flares, &mut changed);
        pull_str("fov_third_on_foot", &mut options.fov_third_on_foot, &mut changed);
        pull_str("fov_third_vehicle", &mut options.fov_third_vehicle, &mut changed);
        pull_str("fov_first_on_foot", &mut options.fov_first_on_foot, &mut changed);
        pull_str("fov_first_vehicle", &mut options.fov_first_vehicle, &mut changed);
        pull_str("small_cull_threshold", &mut options.small_cull_threshold, &mut changed);
    }

    let style = menu_style_ini_path(data_dir);
    if let Ok(text) = std::fs::read_to_string(&style) {
        let mut map = parse_ini_kv(&text);
        // 自愈热修：旧版 v4.0.2 曾误写 `style = modern`（引擎只认 `new`）与无 `prompts` 的 `controls = pad`（锁死键鼠）。
        // 启动器检测到该特征时自动修复磁盘文件，让受影响玩家打开启动器即恢复新版界面与键鼠自动识别！
        let had_bad_style = map
            .get("style")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("modern"));
        let had_accidental_pad = map
            .get("controls")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("pad"))
            && !map.contains_key("prompts");
        if had_bad_style || had_accidental_pad {
            let mut heal_updates = BTreeMap::new();
            let mut heal_removals = Vec::new();
            if had_bad_style {
                heal_updates.insert("style", "new".to_string());
                map.insert("style".to_string(), "new".to_string());
            }
            if had_accidental_pad {
                heal_removals.push("controls");
                map.remove("controls");
            }
            let _ = merge_ini_file_with_removals(&style, &heal_updates, &heal_removals);
        }
        if let Some(c) = map.get("console") {
            let parsed = match c.trim().to_ascii_lowercase().as_str() {
                "series-s" | "series s" => Some(Console::SeriesS),
                "series-x" | "series x" => Some(Console::SeriesX),
                _ => None,
            };
            if let Some(console) = parsed && options.console != console {
                options.console = console;
                changed = true;
            }
        }
        let ctrl_l = map.get("controls").map(|s| s.trim().to_ascii_lowercase());
        let prompt_l = map.get("prompts").map(|s| s.trim().to_ascii_lowercase());
        let parsed_ctrl = match (ctrl_l.as_deref(), prompt_l.as_deref()) {
            (Some("mnk"), _) => crate::options::ControlsMode::Keyboard,
            (Some("pad"), Some("playstation")) => crate::options::ControlsMode::DualSense,
            (Some("pad"), _) => crate::options::ControlsMode::Gamepad,
            _ => crate::options::ControlsMode::Auto,
        };
        if options.controls_mode != parsed_ctrl {
            options.controls_mode = parsed_ctrl;
            changed = true;
        }
        // 仅当 settings.ini 未包含 display_mode 时，才回退读取 menu_style.ini，避免旧 menu_style.ini 顶掉 F1 新改的显示模式
        let has_settings_dm = std::fs::read_to_string(&ini)
            .ok()
            .is_some_and(|t| parse_ini_kv(&t).contains_key("display_mode"));
        if !has_settings_dm && let Some(dm) = map.get("display_mode") {
            let next = if dm.trim().eq_ignore_ascii_case("borderless") {
                crate::options::WindowMode::Borderless
            } else {
                crate::options::WindowMode::Windowed
            };
            if options.window != next {
                options.window = next;
                changed = true;
            }
        }
        if options.fg_backend != crate::options::FgBackend::Auto
            && let Some(fgb) = map.get("fg_backend")
        {
            let next = match fgb.trim().to_ascii_lowercase().as_str() {
                "streamline" => Some(crate::options::FgBackend::Streamline),
                "ngx" => Some(crate::options::FgBackend::Ngx),
                _ => None,
            };
            if let Some(b) = next && options.fg_backend != b {
                options.fg_backend = b;
                changed = true;
            }
        }
        if let Some(ds) = map.get("ds_triggers") {
            let v = ds.trim() != "0" && !ds.trim().eq_ignore_ascii_case("off");
            if options.ds_triggers != v {
                options.ds_triggers = v;
                changed = true;
            }
        }
        if let Some(cb) = map.get("card_budget") {
            if let Ok(mb) = cb.trim().parse::<u32>() && options.card_budget_mb != mb {
                options.card_budget_mb = mb;
                changed = true;
            }
        }
        if let Some(cpo) = map.get("community_perf_opts") {
            let v = cpo.trim() == "1" || cpo.trim().eq_ignore_ascii_case("on");
            if options.community_perf_opts != v {
                options.community_perf_opts = v;
                changed = true;
            }
        }
        if let Some(tm) = map.get("turbo_mode") {
            let v = tm.trim() == "1" || tm.trim().eq_ignore_ascii_case("on");
            if options.turbo_mode != v {
                options.turbo_mode = v;
                changed = true;
            }
        }
        if let Some(st) = map.get("style") {
            let classic = st.trim().eq_ignore_ascii_case("classic");
            if options.menu_style_classic != classic {
                options.menu_style_classic = classic;
                changed = true;
            }
        }
        if let Some(see) = map.get("see") {
            if let Ok(pct) = see.trim().parse::<u8>() && options.menu_see_pct != pct {
                options.menu_see_pct = pct;
                changed = true;
            }
        }
        if let Some(txt) = map.get("text") {
            let v = txt.trim().to_string();
            if options.menu_text_size != v {
                options.menu_text_size = v;
                changed = true;
            }
        }
        if let Some(dp) = map.get("dlss_preset") {
            let next = match dp.trim().to_ascii_uppercase().as_str() {
                "E" => DlssPreset::E,
                "F" => DlssPreset::F,
                "J" => DlssPreset::J,
                "K" => DlssPreset::K,
                "L" => DlssPreset::L,
                "M" => DlssPreset::M,
                _ => DlssPreset::Default,
            };
            if options.dlss_preset != next {
                options.dlss_preset = next;
                changed = true;
            }
        }
        if let Some(sb) = map.get("stream_budget") {
            let next = sb.trim().parse::<u32>().unwrap_or(0);
            if options.vram_budget_mb != next {
                options.vram_budget_mb = next;
                changed = true;
            }
        }
        if let Some(adv) = map.get("advisor") {
            let v = adv.trim() != "0" && !adv.trim().eq_ignore_ascii_case("off");
            if options.advisor != v {
                options.advisor = v;
                changed = true;
            }
        }
        if let Some(po) = map.get("panel_opacity") {
            if let Ok(pct) = po.trim().parse::<u8>() && options.panel_opacity != pct {
                options.panel_opacity = pct;
                changed = true;
            }
        }
        if let Some(psd) = map.get("panel_small_detail") {
            let v = psd.trim() != "0" && !psd.trim().eq_ignore_ascii_case("off");
            if options.panel_small_detail != v {
                options.panel_small_detail = v;
                changed = true;
            }
        }
        if let Some(st) = map.get("stretch") {
            let v = st.trim() == "1" || st.trim().eq_ignore_ascii_case("on");
            if options.stretch != v {
                options.stretch = v;
                changed = true;
            }
        }
        let pull_style_str = |key: &str, dst: &mut String, ch: &mut bool| {
            if let Some(raw) = map.get(key) {
                let v = raw.trim().to_string();
                if *dst != v {
                    *dst = v;
                    *ch = true;
                }
            }
        };
        pull_style_str("ds_trigger_strength", &mut options.ds_trigger_strength, &mut changed);
        pull_style_str("ds_lightbar", &mut options.ds_lightbar, &mut changed);
        pull_style_str("ds_haptics", &mut options.ds_haptics, &mut changed);
        pull_style_str("haptics_gain", &mut options.haptics_gain, &mut changed);
        pull_style_str("perf_overlay", &mut options.perf_overlay, &mut changed);
        if !options.perf_overlay.is_empty() {
            let ov = options.perf_overlay != "0";
            if options.overlay != ov {
                options.overlay = ov;
                changed = true;
            }
        }
        pull_style_str("panel_scale", &mut options.panel_scale, &mut changed);
        pull_style_str("panel_corner", &mut options.panel_corner, &mut changed);
        pull_style_str("panel_color", &mut options.panel_color, &mut changed);
    }

    let ctrl_path = controls_ini_path(data_dir);
    if let Ok(text) = std::fs::read_to_string(&ctrl_path) {
        let map = parse_ini_kv(&text);
        let parse_bool = |v: &str| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on");
        if let Some(s) = map.get("sensitivity").or_else(|| map.get("mouse_sensitivity")) {
            if let Ok(f) = s.trim().parse::<f32>() && f.is_finite() && f >= 0.05 {
                let pct = (f * 100.0).round().clamp(10.0, 500.0) as u16;
                if options.mouse_sensitivity_pct != pct {
                    options.mouse_sensitivity_pct = pct;
                    changed = true;
                }
            }
        }
        if let Some(s) = map.get("ads_sensitivity") {
            if let Ok(f) = s.trim().parse::<f32>() && f.is_finite() && f >= 0.05 {
                let pct = (f * 100.0).round().clamp(10.0, 200.0) as u16;
                if options.ads_sensitivity_pct != pct {
                    options.ads_sensitivity_pct = pct;
                    changed = true;
                }
            }
        }
        if let Some(v) = map.get("lmb_melee") {
            let b = parse_bool(v.trim());
            if options.lmb_melee != b {
                options.lmb_melee = b;
                changed = true;
            }
        }
        if let Some(v) = map.get("flight_mouse") {
            let b = parse_bool(v.trim());
            if options.flight_mouse != b {
                options.flight_mouse = b;
                changed = true;
            }
        }
        if let Some(v) = map.get("keyboard_driving") {
            let b = parse_bool(v.trim());
            if options.keyboard_driving != b {
                options.keyboard_driving = b;
                changed = true;
            }
        }
        if let Some(v) = map.get("invert_y") {
            let b = parse_bool(v.trim());
            if options.mouse_invert_y != b {
                options.mouse_invert_y = b;
                changed = true;
            }
        }
        if let Some(v) = map.get("wheel_invert") {
            let b = parse_bool(v.trim());
            if options.wheel_invert != b {
                options.wheel_invert = b;
                changed = true;
            }
        }
        if let Some(v) = map.get("vehicle_auto_center") {
            let b = v.trim() != "0" && !v.trim().eq_ignore_ascii_case("off") && !v.trim().eq_ignore_ascii_case("false");
            if options.vehicle_auto_center != b {
                options.vehicle_auto_center = b;
                changed = true;
            }
        }
    }
    changed
}

/// 正向定点写入：仅当玩家在启动器里明确修改了设置（或点击「一键应用推荐配置」）时，
/// 才把对应键值增量合并写进 `data\7952987A\settings.ini` 与 `menu_style.ini`，绝不抹掉用户在 F1 里调过的其他 100+ 项！
/// 所有键与值严格对齐 `v10` 引擎 `crates/larp-game/src/settings.rs` 枚举定义，并对 AMD/Intel 显卡做安全兜底。
pub fn push_to_larp_ini(
    data_dir: &Path,
    options: &LaunchOptions,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> std::io::Result<()> {
    push_to_larp_ini_inner(data_dir, None, options, vendor, dlss_fg_capable)
}

/// 真正增量 Diff 写入：只把 `prev` → `options` 之间确实发生变化的键写进 `settings.ini` 与 `menu_style.ini`，
/// 绝不因为用户改动了某一项（如去黄滤镜/解像度）就把用户在 F10 或手改的其他几十项设置全部覆写回默认值！
pub fn push_diff_to_larp_ini(
    data_dir: &Path,
    prev: &LaunchOptions,
    options: &LaunchOptions,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> std::io::Result<()> {
    push_to_larp_ini_inner(data_dir, Some(prev), options, vendor, dlss_fg_capable)
}

fn push_to_larp_ini_inner(
    data_dir: &Path,
    prev: Option<&LaunchOptions>,
    options: &LaunchOptions,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> std::io::Result<()> {
    let ini_path = settings_ini_path(data_dir);
    if let Some(parent) = ini_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let (updates, style_updates, style_removals) =
        collect_larp_ini_maps(data_dir, options, vendor, dlss_fg_capable);
    const STALE_SETTINGS_KEYS: &[&str] = &[
        "fov_first_on_foot",
        "fov_first_vehicle",
        "fov_third_on_foot",
        "fov_third_vehicle",
    ];
    if let Some(prev_opts) = prev {
        let (old_s, old_st, old_rem) =
            collect_larp_ini_maps(data_dir, prev_opts, vendor, dlss_fg_capable);
        let diff_s: BTreeMap<&'static str, String> = updates
            .into_iter()
            .filter(|(k, v)| old_s.get(k) != Some(v))
            .collect();
        if !diff_s.is_empty() {
            merge_ini_file_with_removals(&ini_path, &diff_s, STALE_SETTINGS_KEYS)?;
        }
        let style_path = menu_style_ini_path(data_dir);
        let diff_st: BTreeMap<&'static str, String> = style_updates
            .into_iter()
            .filter(|(k, v)| old_st.get(k) != Some(v))
            .collect();
        let diff_rem: Vec<&'static str> = style_removals
            .into_iter()
            .filter(|k| !old_rem.contains(k))
            .collect();
        if !diff_st.is_empty() || !diff_rem.is_empty() {
            merge_ini_file_with_removals(&style_path, &diff_st, &diff_rem)?;
        }
        let controls_changed = prev_opts.mouse_sensitivity_pct != options.mouse_sensitivity_pct
            || prev_opts.ads_sensitivity_pct != options.ads_sensitivity_pct
            || prev_opts.mouse_invert_y != options.mouse_invert_y
            || prev_opts.wheel_invert != options.wheel_invert
            || prev_opts.keyboard_driving != options.keyboard_driving
            || prev_opts.lmb_melee != options.lmb_melee
            || prev_opts.flight_mouse != options.flight_mouse
            || prev_opts.vehicle_auto_center != options.vehicle_auto_center;
        if controls_changed {
            sync_controls_ini_options(data_dir, options)?;
        }
        return Ok(());
    }
    merge_ini_file_with_removals(&ini_path, &updates, STALE_SETTINGS_KEYS)?;
    let style_path = menu_style_ini_path(data_dir);
    merge_ini_file_with_removals(&style_path, &style_updates, &style_removals)?;
    sync_controls_ini_options(data_dir, options)?;
    Ok(())
}

fn collect_larp_ini_maps(
    data_dir: &Path,
    options: &LaunchOptions,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> (
    BTreeMap<&'static str, String>,
    BTreeMap<&'static str, String>,
    Vec<&'static str>,
) {
    let is_nvidia = vendor == GpuVendor::Nvidia;
    let mut updates: BTreeMap<&'static str, String> = BTreeMap::new();
    updates.insert(
        "language",
        match options.ui_language {
            crate::options::UiLanguage::ZhCn => "zh-CN",
            crate::options::UiLanguage::En => "en",
            crate::options::UiLanguage::Auto => "default",
        }
        .to_string(),
    );
    updates.insert(
        "nvapi_cvv",
        if is_nvidia && options.nvapi_cvv { "on" } else { "off" }.to_string(),
    );
    for (key, value) in [
        ("hdr_paper_white", options.hdr_paper_white.trim()),
        ("hdr_peak_nits", options.hdr_peak_nits.trim()),
        ("hud_placement", options.hud_placement.trim()),
        ("vignette", options.vignette.trim()),
        ("film_grain", options.film_grain.trim()),
        ("lens_flares", options.lens_flares.trim()),
        ("fov_third_on_foot", options.fov_third_on_foot.trim()),
        ("fov_third_vehicle", options.fov_third_vehicle.trim()),
        ("fov_first_on_foot", options.fov_first_on_foot.trim()),
        ("fov_first_vehicle", options.fov_first_vehicle.trim()),
    ] {
        updates.insert(key, if value.is_empty() { "default" } else { value }.to_string());
    }
    // resolution 写入 settings.ini 与游戏内 F1 双向同步（不再用 !LARP_RESOLUTION 锁死 F1）
    let res_val = match options.resolution {
        Resolution::Default => "default".to_string(),
        Resolution::P720 => "1280x720".to_string(),
        Resolution::P900 => "1600x900".to_string(),
        Resolution::P1080 => "1920x1080".to_string(),
        Resolution::P1440 => "2560x1440".to_string(),
        Resolution::P2160 => "3840x2160".to_string(),
        _ => options
            .size()
            .map(|(w, h)| format!("{w}x{h}"))
            .unwrap_or_else(|| "1920x1080".to_string()),
    };
    updates.insert("resolution", res_val);
    // frame_rate 在 settings.ini 中仅接受 default/20/30/40/60：Unlimited 写 "default" 并由 LARP_FRAME_RATE=1000 生效，
    // 这样 pull_from_larp_ini 绝不会把 Unlimited 误回读降级成 Sixty（60 帧锁帧）！
    updates.insert(
        "frame_rate",
        match options.fps_cap {
            FpsCap::Thirty => "30",
            FpsCap::Sixty => "60",
            FpsCap::Unlimited => "default",
        }
        .to_string(),
    );

    // 超分辨率引擎：严格按显卡厂商自动适配（N 卡 DLSS / A 卡 AMD FSR / I 卡 Intel XeSS），绝不在 A/I 卡写入 dlss！
    let eff_upscaler = if options.upscaler == UpscalerKind::Off || options.dlss_mode == DlssMode::Off {
        "off"
    } else {
        match options.upscaler {
            UpscalerKind::Off => "off",
            UpscalerKind::Dlss if is_nvidia => "dlss",
            UpscalerKind::Dlss => match vendor {
                GpuVendor::Intel => "xess",
                _ => "fsr",
            },
            UpscalerKind::Fsr => "fsr",
            UpscalerKind::Xess => "xess",
            UpscalerKind::Auto => match vendor {
                GpuVendor::Nvidia => "dlss",
                GpuVendor::Intel => "xess",
                _ => "fsr",
            },
        }
    };
    updates.insert("upscaler", eff_upscaler.to_string());
    // 严格匹配 settings.rs 的 choices：`native` / `quality` / `balanced` / `performance` / `ultra performance`
    updates.insert(
        "upscaler_mode",
        match options.dlss_mode {
            DlssMode::Dlaa => "native",
            DlssMode::Quality => "quality",
            DlssMode::Balanced => "balanced",
            DlssMode::Performance => "performance",
            DlssMode::UltraPerformance => "ultra performance",
            DlssMode::Off => "quality",
        }
        .to_string(),
    );
    updates.insert(
        "upscaler_sharpening",
        match options.sharpen {
            Sharpen::Off => "off",
            Sharpen::Soft => "0.3",
            Sharpen::Crisp => "0.7",
            Sharpen::Max => "1",
        }
        .to_string(),
    );
    // 恢复原版 VODKA 0.7.7 完整画质默认（不再强开 vrs_enabled=on 或强压 volumetrics=low，
    // 彻底解决雨天空中细雨丝消失与 VRS 叠加帧生成造成的粒子拖影）。
    updates.insert("vrs_enabled", "default".to_string());
    updates.insert("volumetrics_quality", "default".to_string());
    updates.insert("volumetrics_lighting_quality", "default".to_string());
    updates.insert("rt_dynamic_shadows", "off".to_string());

    // 帧生成与帧生成器（严禁在 N 卡上静默把用户选的 DLSS 篡改成 FSR！）：
    // - RTX 40/50（原生 dlss_fg_capable）或内置了 dlssg_for_sm86 / bin\mfg\MFGUnlocker.dll 的 RTX 20/30
    //   均支持 NVIDIA DLSS-G；即使数据目录搬到其他盘，也通过 launcher_dir() 正确检测运行库。
    let launcher_root = crate::picker::launcher_dir();
    let sm86_ready = is_nvidia
        && (data_dir.parent().is_some_and(has_sm86_bundle)
            || launcher_root.as_deref().is_some_and(has_sm86_bundle));
    let mfg_dll_ready = is_nvidia
        && (data_dir
            .parent()
            .is_some_and(|r| r.join("bin").join("mfg").join("MFGUnlocker.dll").is_file())
            || launcher_root
                .as_deref()
                .is_some_and(|r| r.join("bin").join("mfg").join("MFGUnlocker.dll").is_file()));
    let can_dlss_fg = is_nvidia
        && (dlss_fg_capable || sm86_ready || mfg_dll_ready || options.mfg_mode == crate::options::MfgMode::On);
    let default_gen = if can_dlss_fg {
        "dlss"
    } else if vendor == GpuVendor::Intel {
        "xess"
    } else {
        "fsr"
    };
    let nv_sm86_xess = is_nvidia && options.xess_fg_mult >= 3 && sm86_ready;
    let (mut fg_val, mut fg_gen) = if options.xess_fg_mult >= 2 {
        let m = match options.xess_fg_mult {
            3 => "3x",
            4.. => "4x",
            _ => "2x",
        };
        // N 卡由 dlssg_sm86 v0.4.3 (Engine=XeSS) 接管 DLSS-G 管线，解锁真 XeSS 2x/3x/4x 帧生成；
        // Intel / AMD 显卡仍走官方 bin\xess\libxess_fg.dll。
        (m, if nv_sm86_xess { "dlss" } else { "xess" })
    } else {
        match options.framegen {
            FrameGen::Off => ("off", default_gen),
            FrameGen::Auto => ("2x", default_gen),
            FrameGen::Fsr3 => ("2x", "fsr"),
            FrameGen::Dlss => if is_nvidia { ("2x", "dlss") } else { ("2x", "fsr") },
            FrameGen::Dlss3x => if is_nvidia { ("3x", "dlss") } else { ("2x", "fsr") },
            FrameGen::Dlss4x => if is_nvidia { ("4x", "dlss") } else { ("2x", "fsr") },
        }
    };
    let fg_ov = options.frame_generator_override.trim().to_ascii_lowercase();
    if !nv_sm86_xess && matches!(fg_ov.as_str(), "dlss" | "fsr" | "xess") {
        if fg_ov == "dlss" && !is_nvidia {
            fg_gen = "fsr";
        } else {
            fg_gen = match fg_ov.as_str() {
                "dlss" => "dlss",
                "fsr" => "fsr",
                _ => "xess",
            };
            if fg_gen == "xess" && fg_val == "off" {
                fg_val = "2x";
            }
        }
    }
    updates.insert("frame_generation", fg_val.to_string());
    updates.insert("frame_generator", fg_gen.to_string());
    if fg_gen == "xess" && fg_val != "off" {
        updates.insert("reflex", "off".to_string());
    }

    // 严格仅写入 VODKA v0.7.3 settings.rs 真实支持的键值，杜绝未知键/非法值警告
    updates.insert("hdr", if options.hdr { "on" } else { "off" }.to_string());
    let put_opt = |u: &mut BTreeMap<&'static str, String>, k: &'static str, v: &str| {
        let t = v.trim();
        u.insert(k, if t.is_empty() { "default".to_string() } else { t.to_string() });
    };
    updates.insert(
        "gamma",
        if options.gamma_level >= 0 {
            options.gamma_level.to_string()
        } else {
            "default".to_string()
        },
    );
    updates.insert(
        "exposure",
        if options.exposure_ev.trim().is_empty() {
            "default".to_string()
        } else {
            options.exposure_ev.trim().to_string()
        },
    );
    put_opt(&mut updates, "taa", &options.taa_mode);
    // VODKA v0.7.3 sync_interval 仅接受 default / 1 / 2 / 3 / 4（"0" 会被拒收）
    let sync_clean = match options.sync_interval.trim() {
        "1" | "2" | "3" | "4" => options.sync_interval.trim(),
        _ => "default",
    };
    updates.insert("sync_interval", sync_clean.to_string());
    put_opt(&mut updates, "scaling_mode", &options.scaling_mode);
    put_opt(&mut updates, "vignette", &options.vignette);
    updates.insert(
        "motion_blur",
        match options.motion_blur {
            crate::options::MotionBlur::Default => "default",
            crate::options::MotionBlur::Off => "off",
            crate::options::MotionBlur::On => "on",
        }
        .to_string(),
    );
    put_opt(&mut updates, "motion_blur_limit", &options.motion_blur_limit);
    put_opt(&mut updates, "motion_blur_scale", &options.motion_blur_scale);
    updates.insert(
        "first_person",
        if options.first_person { "on" } else { "off" }.to_string(),
    );

    // NVIDIA 专有功能在 AMD / Intel 卡上明确写 off，避免引擎走无意义的 NVAPI 路径
    if is_nvidia {
        updates.insert(
            "reflex",
            if fg_gen == "xess" && fg_val != "off" {
                "off"
            } else {
                match options.reflex {
                    ReflexMode::Off => "off",
                    ReflexMode::On => "on",
                    ReflexMode::Boost => "boost",
                }
            }
            .to_string(),
        );
        updates.insert(
            "ray_reconstruction",
            if options.dlss_rr { "on" } else { "off" }.to_string(),
        );
        updates.insert(
            "neural_rendering",
            if options.neural_rendering { "on" } else { "off" }.to_string(),
        );
        let nr_scale = match options.neural_rendering_scale.trim() {
            "75%" | "0.75" => "75%",
            "50%" | "0.5" | "0.50" => "50%",
            _ => "100%",
        };
        updates.insert("neural_rendering_scale", nr_scale.to_string());
    } else {
        updates.insert("reflex", "off".to_string());
        updates.insert("ray_reconstruction", "off".to_string());
        updates.insert("neural_rendering", "off".to_string());
    }

    // 严格匹配 settings.rs：`full` / `1 level down` / `2 levels down`
    updates.insert(
        "texture_detail",
        match options.texture_detail {
            TextureDetail::Full => "full",
            TextureDetail::High | TextureDetail::Auto => "1 level down",
            TextureDetail::Medium | TextureDetail::Half | TextureDetail::Low => "2 levels down",
        }
        .to_string(),
    );
    let sct_clean = match options.small_cull_threshold.trim() {
        "0" | "0.5" | "1" | "2" | "4" => options.small_cull_threshold.trim(),
        _ => "default",
    };
    updates.insert("small_cull_threshold", sct_clean.to_string());
    // 不再批量覆写 59 项高级画质参数为 default，完全尊重玩家在游戏内 F1 面板所做的细调！

    // 同步 VODKA v0.7.3 的 display_mode 与 panel_scale（严格对齐 75%/100%/125%/150%/200%）
    updates.insert(
        "display_mode",
        match options.window {
            crate::options::WindowMode::Borderless => "borderless",
            crate::options::WindowMode::Windowed => "windowed",
        }
        .to_string(),
    );
    let ps_raw = options.panel_scale.trim().trim_end_matches('%');
    if let Ok(pct) = ps_raw.parse::<u32>() {
        let snapped = if pct <= 87 {
            "75%"
        } else if pct <= 112 {
            "100%"
        } else if pct <= 137 {
            "125%"
        } else if pct <= 175 {
            "150%"
        } else {
            "200%"
        };
        updates.insert("panel_scale", snapped.to_string());
    }

    // 同步全部启动器项到 menu_style.ini（引擎 apps/larp/src/run.rs:1017-1127 全部读取这里的键）
    let mut style_updates = BTreeMap::new();
    let mut style_removals: Vec<&'static str> = Vec::new();
    style_updates.insert(
        "console",
        match options.console {
            Console::SeriesX => "series-x".to_string(),
            Console::SeriesS => "series-s".to_string(),
        },
    );
    // 严格按 UI 的 4 档 controls_mode 同步 controls / prompts：
    // - Auto：必须移除 controls 与 prompts（绝不能写 controls=pad，否则引擎会设 LARP_CONTROLS=pad 锁死禁用键鼠！）
    // - Keyboard：controls=mnk, prompts=keys
    // - Gamepad：controls=pad, prompts=xbox
    // - DualSense：controls=pad, prompts=playstation
    match options.controls_mode {
        crate::options::ControlsMode::Auto => {
            style_removals.push("controls");
            style_removals.push("prompts");
        }
        crate::options::ControlsMode::Keyboard => {
            style_updates.insert("controls", "mnk".to_string());
            style_updates.insert("prompts", "keys".to_string());
        }
        crate::options::ControlsMode::Gamepad => {
            style_updates.insert("controls", "pad".to_string());
            style_updates.insert("prompts", "xbox".to_string());
        }
        crate::options::ControlsMode::DualSense => {
            style_updates.insert("controls", "pad".to_string());
            style_updates.insert("prompts", "playstation".to_string());
        }
    }
    style_updates.insert(
        "display_mode",
        match options.window {
            crate::options::WindowMode::Borderless => "borderless",
            crate::options::WindowMode::Windowed => "windowed",
        }
        .to_string(),
    );
    // 帧生成后端（对齐 VODKA 默认策略，根治 NGX 软件定时的锁帧/卡顿问题）：
    // - NVIDIA 开启 DLSS 插帧且用户选「自动」或「Streamline」时，优先走 Streamline 硬件交换链调度（与 VODKA 一致，丝滑不锁帧）；
    // - 仅当用户显式选 NGX、或使用 FSR / XeSS / MVFG / DittoSR、或关闭插帧时，才使用 ngx 后端。
    let want_streamline = options.fg_backend != crate::options::FgBackend::Ngx
        && is_nvidia
        && fg_val != "off"
        && fg_gen == "dlss";
    style_updates.insert(
        "fg_backend",
        if want_streamline { "streamline" } else { "ngx" }.to_string(),
    );
    style_updates.insert(
        "ds_triggers",
        if options.ds_triggers { "1" } else { "0" }.to_string(),
    );
    if options.card_budget_mb > 0 {
        style_updates.insert("card_budget", options.card_budget_mb.to_string());
    } else {
        style_removals.push("card_budget");
    }
    if options.vram_budget_mb > 0 {
        style_updates.insert("stream_budget", options.vram_budget_mb.to_string());
    } else {
        style_removals.push("stream_budget");
    }
    if is_nvidia {
        match options.dlss_preset {
            DlssPreset::Default => style_removals.push("dlss_preset"),
            DlssPreset::E => { style_updates.insert("dlss_preset", "E".to_string()); }
            DlssPreset::F => { style_updates.insert("dlss_preset", "F".to_string()); }
            DlssPreset::J => { style_updates.insert("dlss_preset", "J".to_string()); }
            DlssPreset::K => { style_updates.insert("dlss_preset", "K".to_string()); }
            DlssPreset::L => { style_updates.insert("dlss_preset", "L".to_string()); }
            DlssPreset::M => { style_updates.insert("dlss_preset", "M".to_string()); }
        }
    } else {
        style_removals.push("dlss_preset");
    }
    style_updates.insert("advisor", if options.advisor { "1" } else { "0" }.to_string());
    style_updates.insert("panel_opacity", options.panel_opacity.to_string());
    style_updates.insert("panel_small_detail", if options.panel_small_detail { "1" } else { "0" }.to_string());
    style_updates.insert("stretch", if options.stretch { "1" } else { "0" }.to_string());
    for (k, v) in [
        ("ds_trigger_strength", options.ds_trigger_strength.trim()),
        ("ds_lightbar", options.ds_lightbar.trim()),
        ("ds_haptics", options.ds_haptics.trim()),
        ("haptics_gain", options.haptics_gain.trim()),
        ("panel_scale", options.panel_scale.trim()),
        ("panel_corner", options.panel_corner.trim()),
        ("panel_color", options.panel_color.trim()),
    ] {
        if v.is_empty() {
            style_removals.push(k);
        } else {
            style_updates.insert(k, v.to_string());
        }
    }
    style_updates.insert(
        "community_perf_opts",
        if options.community_perf_opts { "1" } else { "0" }.to_string(),
    );
    style_updates.insert(
        "turbo_mode",
        if options.turbo_mode { "1" } else { "0" }.to_string(),
    );
    match options.mfg_mode {
        crate::options::MfgMode::On => {
            style_updates.insert("mfg_unlocker", "1".to_string());
        }
        crate::options::MfgMode::Off => {
            style_updates.insert("mfg_unlocker", "0".to_string());
        }
        crate::options::MfgMode::Auto => {
            // 仅在 RTX 40 系开 4x/6x 时自动开启内置 MFG 解锁器；未命中时显式写 0 清除旧残留
            if is_nvidia && dlss_fg_capable && matches!(fg_val, "3x" | "4x" | "5x" | "6x") && fg_gen == "dlss" {
                style_updates.insert("mfg_unlocker", "1".to_string());
            } else {
                style_updates.insert("mfg_unlocker", "0".to_string());
            }
        }
    }
    let perf_ov = if !options.perf_overlay.trim().is_empty() {
        options.perf_overlay.trim().to_string()
    } else if options.overlay {
        "mini".to_string()
    } else {
        "0".to_string()
    };
    style_updates.insert("perf_overlay", perf_ov);
    // 引擎 crates/larp-hle/src/settings/menu.rs:212 判断 `value("style") != Some("new")` 即退回经典黑底界面！
    // 必须写 "new"（绝不能写 "modern"），否则所有用户都会被迫退回旧经典界面！
    style_updates.insert(
        "style",
        if options.menu_style_classic { "classic" } else { "new" }.to_string(),
    );
    style_updates.insert("see", options.menu_see_pct.to_string());
    if !options.menu_text_size.trim().is_empty() {
        style_updates.insert("text", options.menu_text_size.trim().to_string());
    }
    (updates, style_updates, style_removals)
}

fn sync_controls_ini_options(data_dir: &Path, options: &LaunchOptions) -> std::io::Result<()> {
    // 兼容旧版 controls.ini 的通用灵敏度/反转字段（仅供旧工具参考，绝不再反向桥接覆盖 bindings.ini 键位！）
    let ctrl_path = controls_ini_path(data_dir);
    if !ctrl_path.is_file() {
        if let Some(parent) = ctrl_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&ctrl_path, "sensitivity = 1.00\nads_sensitivity = 1.00\n");
    }
    if ctrl_path.is_file() {
        let mut ctrl_updates = BTreeMap::new();
        ctrl_updates.insert(
            "sensitivity",
            format!("{:.2}", (options.mouse_sensitivity_pct.clamp(10, 500) as f32) / 100.0),
        );
        ctrl_updates.insert(
            "ads_sensitivity",
            format!("{:.2}", (options.ads_sensitivity_pct.clamp(10, 200) as f32) / 100.0),
        );
        ctrl_updates.insert("lmb_melee", if options.lmb_melee { "1" } else { "0" }.to_string());
        ctrl_updates.insert("flight_mouse", if options.flight_mouse { "1" } else { "0" }.to_string());
        ctrl_updates.insert("keyboard_driving", if options.keyboard_driving { "1" } else { "0" }.to_string());
        ctrl_updates.insert("invert_y", if options.mouse_invert_y { "1" } else { "0" }.to_string());
        ctrl_updates.insert("wheel_invert", if options.wheel_invert { "1" } else { "0" }.to_string());
        ctrl_updates.insert(
            "vehicle_auto_center",
            if options.vehicle_auto_center { "on" } else { "off" }.to_string(),
        );
        let _ = merge_ini_file(&ctrl_path, &ctrl_updates);
    }

    // 同步 VODKA v0.7.3 引擎唯一真实读取的 data\7952987A\bindings.ini（游戏内 F1 → 控制 实时读写此文件）
    let bindings_path = data_dir.join("7952987A").join("bindings.ini");
    let need_seed = match std::fs::read_to_string(&bindings_path) {
        Ok(txt) => !txt.contains("MoveUp") || !txt.contains("LB"),
        Err(_) => true,
    };
    if need_seed {
        if let Some(parent) = bindings_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let seeded = crate::picker::launcher_dir()
            .map(|r| r.join("bindings.ini"))
            .filter(|p| p.is_file())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_else(|| {
                concat!(
                    "# 江彻 GTA VI（唯一固定 GTA V PC 键位，已关闭 AutoPadLayout 自动切换，永不中途串键）\n",
                    "Enabled = 1\nSensitivity = 0.135\nNativeAim = 1\nAimSensitivity = 0.0022\n",
                    "InvertY = 0\nMenuMouse = 1\nPrompts = auto\nAutoPadLayout = 0\n",
                    "KeyboardDriving = 1\nVehicleAutoCenter = auto\nNativeActions = 1\n",
                    "WheelWeaponSwitch = 1\nHeadlights = H\nQuickThrow = G\nSwitchShoulder = X\n",
                    "Dive = Ctrl\nVehicleAim = Mouse2\nHorn = N\nHandbrake = Space\n",
                    "AircraftYawLeft = Q\nAircraftYawRight = E\nAircraftPitchForward = Shift\n",
                    "AircraftPitchBack = Ctrl\nAircraftGear = G\nFocus = CapsLock, Mouse4\n",
                    "RightStickMouse = Alt\nMoveUp = W\nMoveDown = S\nMoveLeft = A\nMoveRight = D\n",
                    "Sprint = none\nSprintMode = tap\nRT = Mouse1\nLT = Mouse2\n",
                    "A = Space, Enter\nB = Ctrl, Backspace\nX = R, X\nY = F\n",
                    "LB = Tab\nRB = Q, Mouse5\nLS = Shift\nRS = C, Mouse3\nMenu = Esc, P\nView = V\n",
                    "DpadUp = Up, T\nDpadDown = Down\nDpadLeft = Left\nDpadRight = E, Right\n",
                    "LookUp = I\nLookDown = K\nLookLeft = J\nLookRight = L\n"
                )
                .to_string()
            });
        let _ = std::fs::write(&bindings_path, seeded);
    }
    let mut bind_updates = BTreeMap::new();
    bind_updates.insert(
        "AimSensitivity",
        format!("{:.4}", (options.mouse_sensitivity_pct.clamp(10, 500) as f32) / 100.0 * 0.0022),
    );
    bind_updates.insert(
        "InvertY",
        if options.mouse_invert_y { "1" } else { "0" }.to_string(),
    );
    bind_updates.insert(
        "KeyboardDriving",
        if options.keyboard_driving { "1" } else { "0" }.to_string(),
    );
    bind_updates.insert(
        "VehicleAutoCenter",
        if options.vehicle_auto_center { "on" } else { "off" }.to_string(),
    );
    // 自动迁移旧版 AutoPadLayout=1 动态切键预设（及曾被旧 controls.ini 污染的键位）为「唯一固定单键位」：
    // 关闭 AutoPadLayout=0，直接 1:1 对齐 GTA VI 默认手柄布局（Space=跳 / Shift=冲刺 / Ctrl=蹲 / R=换弹 / F=上下车 / E=互动）
    if let Ok(btext) = std::fs::read_to_string(&bindings_path) {
        let bmap = parse_ini_kv(&btext);
        let is_legacy_auto_layout = bmap
            .get("autopadlayout")
            .is_none_or(|v| v.trim() == "1" || v.eq_ignore_ascii_case("true"))
            && bmap
                .get("a")
                .is_some_and(|v| v.eq_ignore_ascii_case("Shift, Enter"))
            && bmap
                .get("b")
                .is_some_and(|v| v.eq_ignore_ascii_case("R, Backspace"))
            && bmap
                .get("x")
                .is_some_and(|v| v.eq_ignore_ascii_case("Space, X"))
            && bmap
                .get("ls")
                .is_some_and(|v| v.eq_ignore_ascii_case("Ctrl"));
        let is_poisoned_by_old_controls = bmap
            .get("a")
            .is_some_and(|v| v.eq_ignore_ascii_case("SPACE, ENTER"))
            && bmap
                .get("b")
                .is_some_and(|v| v.eq_ignore_ascii_case("CTRL, BACKSPACE"))
            && bmap
                .get("ls")
                .is_some_and(|v| v.eq_ignore_ascii_case("SHIFT"));
        if is_legacy_auto_layout || is_poisoned_by_old_controls {
            bind_updates.insert("AutoPadLayout", "0".to_string());
            bind_updates.insert("A", "Space, Enter".to_string());
            bind_updates.insert("B", "Ctrl, Backspace".to_string());
            bind_updates.insert("X", "R, X".to_string());
            bind_updates.insert("Y", "F".to_string());
            bind_updates.insert("LS", "Shift".to_string());
            bind_updates.insert("DpadRight", "E, Right".to_string());
        }
    }
    let _ = merge_ini_file(&bindings_path, &bind_updates);
    Ok(())
}

/// 把 `AdaptiveRecommendation` 一键应用到 `LaunchOptions` 与 3 档光追开关，并立即写入 `settings.ini`。
pub fn apply_recommendation(
    rec: &AdaptiveRecommendation,
    options: &mut LaunchOptions,
    full_ray_tracing: &mut bool,
    rt_tier: &mut u8,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
    data_dir: Option<&Path>,
) {
    options.console = rec.console;
    options.resolution = rec.resolution;
    options.upscaler = rec.upscaler;
    options.dlss_mode = rec.dlss_mode;
    options.dlss_preset = rec.dlss_preset;
    options.framegen = rec.frame_gen;
    options.texture_detail = rec.texture_detail;
    options.vram_budget_mb = rec.stream_budget_mb;
    options.fps_cap = rec.fps_cap;
    options.community_perf_opts = rec.community_perf_opts;
    options.turbo_mode = rec.turbo_mode;
    options.rt_tlas_prune = rec.rt_tlas_prune;
    options.volumetrics_half_rate = rec.volumetrics_half_rate;
    options.small_cull_threshold = rec.small_cull_threshold.to_string();
    // 消除布料/高频纹理摩尔纹与闪烁：一键推荐默认关闭超分锐化与 mip_bias 叠加锐化。
    options.sharpen = crate::options::Sharpen::Off;
    options.mip_bias = crate::options::MipBias::Off;
    if vendor != GpuVendor::Nvidia {
        options.smooth_motion = false;
        options.reflex = ReflexMode::Off;
    }
    *rt_tier = rec.rt_tier.min(2);
    *full_ray_tracing = *rt_tier == 1;
    if let Some(dir) = data_dir {
        let _ = push_to_larp_ini(dir, options, vendor, dlss_fg_capable);
        // 软阴影保持游戏原生 default（避免 low 档抖动软阴影在发丝/皮肤上产生棋盘马赛克）
        let mut soft = BTreeMap::new();
        soft.insert("shadow_soft_shadows", "default".to_string());
        let _ = merge_ini_file(&settings_ini_path(dir), &soft);
    }
}

/// 一键写入「极致光追画质预设」（12 GB+ 显卡推荐）：
/// 融合 v4.3.3 高口碑清晰度（Series X + 原尺寸贴图 + 质量超分 + 零远景剔除）与 Vodka Ultra+ 满光追，
/// 同时保持锐化与 mip_bias 关闭彻底杜绝 NPC 衣服布料摩尔纹与闪烁。
pub fn apply_ultra_rt_preset(
    data_dir: &Path,
    options: &mut LaunchOptions,
    full_ray_tracing: &mut bool,
    rt_tier: &mut u8,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> std::io::Result<()> {
    options.console = Console::SeriesX;
    options.dlss_mode = DlssMode::Quality;
    options.sharpen = crate::options::Sharpen::Off;
    options.mip_bias = crate::options::MipBias::Off;
    options.texture_detail = TextureDetail::Full;
    options.small_cull_threshold = "0".to_string();
    if vendor == GpuVendor::Nvidia {
        options.dlss_rr = true;
    }
    *rt_tier = 1;
    *full_ray_tracing = true;
    push_to_larp_ini(data_dir, options, vendor, dlss_fg_capable)?;
    let mut ultra = BTreeMap::new();
    ultra.insert("grass_lod", "1.5".to_string());
    ultra.insert("small_cull_threshold", "0".to_string());
    ultra.insert("shadow_alpha_shadow_quality", "high".to_string());
    ultra.insert("shadow_alpha_tinted_shadows", "on".to_string());
    ultra.insert("shadow_long_shadows", "on".to_string());
    ultra.insert("shadow_soft_shadows", "high".to_string());
    ultra.insert("rt_dynamic_shadows", "on".to_string());
    ultra.insert("rt_lod_light_shadows", "on".to_string());
    ultra.insert("rt_local_shadows", "ultra".to_string());
    ultra.insert("rt_directional_shadows", "ultra".to_string());
    ultra.insert("bvh_quality", "ultra+".to_string());
    merge_ini_file(&settings_ini_path(data_dir), &ultra)
}

/// 恢复高级光追/草地参数为均衡流畅档（适合 8 GB 显卡，完整同步启动器设置与 `settings.ini`）。
pub fn reset_ultra_rt_preset(
    data_dir: &Path,
    options: &mut LaunchOptions,
    full_ray_tracing: &mut bool,
    rt_tier: &mut u8,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> std::io::Result<()> {
    options.dlss_mode = DlssMode::Balanced;
    options.sharpen = crate::options::Sharpen::Off;
    options.mip_bias = crate::options::MipBias::Off;
    options.texture_detail = TextureDetail::High;
    options.small_cull_threshold = "2".to_string();
    options.dlss_rr = false;
    *rt_tier = 0;
    *full_ray_tracing = false;
    push_to_larp_ini(data_dir, options, vendor, dlss_fg_capable)?;
    let mut defaults = BTreeMap::new();
    for k in [
        "grass_lod",
        "shadow_alpha_shadow_quality",
        "shadow_alpha_tinted_shadows",
        "shadow_long_shadows",
        "rt_dynamic_shadows",
        "rt_lod_light_shadows",
        "rt_local_shadows",
        "rt_directional_shadows",
        "bvh_quality",
    ] {
        defaults.insert(k, "default".to_string());
    }
    defaults.insert("small_cull_threshold", "2".to_string());
    defaults.insert("shadow_soft_shadows", "default".to_string());
    merge_ini_file(&settings_ini_path(data_dir), &defaults)
}

/// 通过 Windows `SHGetKnownFolderPath(FOLDERID_Documents)` 查询系统真实「文档」目录
/// （即使玩家把 Windows「文档」迁移到了 D:/E: 盘也能 100% 精准定位，不再死盯 C 盘）。
#[cfg(windows)]
fn windows_known_documents_dir() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    // FOLDERID_Documents = {FDD39AD0-238F-46AF-ADB4-6C85480369C7}
    const FOLDERID_DOCUMENTS: Guid = Guid {
        data1: 0xFDD39AD0,
        data2: 0x238F,
        data3: 0x46AF,
        data4: [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7],
    };

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            flags: u32,
            token: *mut std::ffi::c_void,
            ppsz_path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(pv: *mut std::ffi::c_void);
    }

    let mut raw: *mut u16 = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_DOCUMENTS, 0, std::ptr::null_mut(), &mut raw) };
    if hr < 0 || raw.is_null() {
        return None;
    }
    let path = unsafe {
        let mut len = 0usize;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(raw, len);
        let os = OsString::from_wide(slice);
        CoTaskMemFree(raw.cast());
        PathBuf::from(os)
    };
    (!path.as_os_str().is_empty()).then_some(path)
}

#[cfg(not(windows))]
fn windows_known_documents_dir() -> Option<PathBuf> {
    None
}

/// 真实可写性探针：避免 Windows「受控文件夹访问权限」或 OneDrive 只读锁定导致 `文档\` 看似存在却静默无法保存存档与 F1 设置。
fn dir_is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".jc_write_probe.tmp");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// 默认用户数据/存档目录：优先系统真实「文档\JiangChe GTA VI\data」，
/// 若被 Windows 受控文件夹访问权限或 OneDrive 锁定导致不可写，自动安全回退至 `%LOCALAPPDATA%\JiangChe VI\data`。
/// 与整合包本体分离，玩家删除旧版文件夹更新时绝不丢失存档与配置。
pub fn default_user_data_dir() -> Option<PathBuf> {
    if let Some(docs) = windows_known_documents_dir() {
        let dir = docs.join("JiangChe GTA VI").join("data");
        if dir_is_writable(&dir) {
            return Some(dir);
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(profile)
            .join("Documents")
            .join("JiangChe GTA VI")
            .join("data");
        if dir_is_writable(&dir) {
            return Some(dir);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(local).join("JiangChe VI").join("data");
        let _ = std::fs::create_dir_all(&dir);
        return Some(dir);
    }
    None
}

/// 启动前缺键兜底补写（老版本升级防回退）：
/// 当 `settings.ini` 已存在但缺少关键键（如 `resolution`、`display_mode`、`frame_rate`、`upscaler`、
/// `upscaler_mode`、`frame_generation`、`texture_detail`、`reflex`）时，仅补写缺失的键，
/// 绝不覆盖 `settings.ini` 里玩家在 F1 已经调好的任何现有键！同时清理陈旧 `fov_*` 警告键。
pub fn ensure_required_settings_keys(
    data_dir: &Path,
    options: &LaunchOptions,
    vendor: GpuVendor,
    dlss_fg_capable: bool,
) -> bool {
    let path = settings_ini_path(data_dir);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return false;
    };
    let existing = parse_ini_kv(&text);
    let (all_updates, style_updates, style_removals) =
        collect_larp_ini_maps(data_dir, options, vendor, dlss_fg_capable);
    let style_path = menu_style_ini_path(data_dir);
    let _ = merge_ini_file_with_removals(&style_path, &style_updates, &style_removals);
    let _ = sync_controls_ini_options(data_dir, options);
    const REQUIRED_KEYS: &[&str] = &[
        "resolution",
        "display_mode",
        "frame_rate",
        "upscaler",
        "upscaler_mode",
        "upscaler_sharpening",
        "frame_generation",
        "texture_detail",
        "reflex",
        "vrs_enabled",
        "volumetrics_quality",
        "volumetrics_lighting_quality",
        "rt_dynamic_shadows",
    ];
    const OPT_MIGRATE_KEYS: &[&str] = &[
        "frame_rate",
        "rt_dynamic_shadows",
    ];
    const STALE_KEYS: &[&str] = &[
        "fov_first_on_foot",
        "fov_first_vehicle",
        "fov_third_on_foot",
        "fov_third_vehicle",
        "desired_fps",
    ];
    let mut missing: BTreeMap<&'static str, String> = BTreeMap::new();
    for &k in REQUIRED_KEYS {
        let is_legacy_default = OPT_MIGRATE_KEYS.contains(&k)
            && existing
                .get(k)
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("default"));
        // 清理 v5.0.8 曾强制写入的 vrs_enabled=on（会导致雨天空中无雨丝且加重帧生成拖影）
        let is_v508_vrs = k == "vrs_enabled"
            && existing
                .get(k)
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("on"));
        if (!existing.contains_key(k) || is_legacy_default || is_v508_vrs)
            && let Some(v) = all_updates.get(k)
            && !existing
                .get(k)
                .is_some_and(|cur| cur.trim().eq_ignore_ascii_case(v.trim()))
        {
            missing.insert(k, v.clone());
        }
    }
    let has_stale = STALE_KEYS.iter().any(|k| existing.contains_key(*k));
    if missing.is_empty() && !has_stale {
        return false;
    }
    merge_ini_file_with_removals(&path, &missing, STALE_KEYS).is_ok()
}

/// 启动前防锁帧兜底检查（保留兼容签名）。
pub fn ensure_uncapped_frame_rate(_data_dir: &Path, _options: &LaunchOptions) -> bool {
    false
}

fn parse_ini_kv(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{FEFF}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let val = v.split(';').next().unwrap_or("").trim();
            out.insert(k.trim().to_ascii_lowercase(), val.to_string());
        }
    }
    out
}

/// 原子写入配置文件（先写同目录临时文件再 `rename` 替换），
/// 彻底避免启动器与游戏内 F1 菜单 1 秒双向热同步并发读写时出现半截/撕裂文件。
fn atomic_write_text(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, content)?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        // 极端情况下杀软短暂占用目标文件导致 rename 失败时，回退直写兜底
        std::fs::write(path, content).map_err(|_| err)?;
    }
    Ok(())
}

fn merge_ini_file(path: &Path, updates: &BTreeMap<&'static str, String>) -> std::io::Result<()> {
    merge_ini_file_with_removals(path, updates, &[])
}

fn merge_ini_file_with_removals(
    path: &Path,
    updates: &BTreeMap<&'static str, String>,
    removals: &[&'static str],
) -> std::io::Result<()> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut insert_at = None;

    for raw in existing.lines() {
        let trimmed = raw.trim().trim_start_matches('\u{FEFF}');
        if trimmed.starts_with('[') {
            if !in_section {
                insert_at = Some(out_lines.len());
            }
            in_section = true;
            out_lines.push(raw.to_string());
            continue;
        }
        if !trimmed.starts_with(';') && !trimmed.starts_with('#') {
            if let Some((k, _)) = trimmed.split_once('=') {
                let key_l = k.trim().to_ascii_lowercase();
                if removals.iter().any(|rk| rk.eq_ignore_ascii_case(&key_l)) {
                    continue;
                }
                if let Some((&canon, new_v)) = updates.iter().find(|(uk, _)| uk.eq_ignore_ascii_case(&key_l)) {
                    if !seen.insert(canon) {
                        // 去重：若该键此前已出现过，直接丢弃重复行
                        continue;
                    }
                    out_lines.push(format!("{canon} = {new_v}"));
                    continue;
                }
            }
        }
        out_lines.push(raw.to_string());
    }

    let missing: Vec<String> = updates
        .iter()
        .filter(|(k, _)| !seen.contains(*k))
        .map(|(k, v)| format!("{k} = {v}"))
        .collect();
    if !missing.is_empty() {
        if let Some(pos) = insert_at {
            for (i, line) in missing.into_iter().enumerate() {
                out_lines.insert(pos + i, line);
            }
        } else {
            out_lines.extend(missing);
        }
    }
    atomic_write_text(path, &(out_lines.join("\r\n") + "\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_hw(vendor: GpuVendor, name: &str, vram_gb: u32, cores: usize) -> HardwareReport {
        HardwareReport {
            cpu_full: "Test CPU".to_string(),
            cpu_short: "Test CPU".to_string(),
            physical_cores: cores,
            logical_threads: cores * 2,
            ram_gb: 32,
            gpu_name: name.to_string(),
            gpu_vendor: vendor,
            gpu_vram_mb: u64::from(vram_gb) * 1024,
            gpu_vram_gb: vram_gb,
            igpu_name: None,
            screen_width: 2560,
            screen_height: 1440,
        }
    }

    #[test]
    fn switches_strictly_gate_nvidia_and_emit_all_3_rt_tiers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("bin/nvidia-sdk/Streamline/bin/x64")).unwrap();
        std::fs::create_dir_all(root.join("bin/fsr")).unwrap();
        std::fs::create_dir_all(root.join("bin/xess")).unwrap();
        let data = root.join("data");
        let cache = root.join("cache");

        // 1. AMD RX 7800 XT + rt_tier = 2（关闭光追 + 室内补光冲高帧）+ 关闭共享别名池
        let amd_hw = fake_hw(GpuVendor::Amd, "AMD Radeon RX 7800 XT", 16, 8);
        let mut opts = LaunchOptions::default();
        opts.disable_alias_share = true;
        let path = write_larp_switches(root, &data, &cache, &opts, &amd_hw, 2).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("LARP_RT=off"), "rt_tier=2 必须下发 LARP_RT=off");
        assert!(!text.contains("LARP_NO_RT_AMBIENT="), "v0.8.1 不应下发废弃的 NO_RT_AMBIENT");
        assert!(text.contains("LARP_HOST_MAX_WAVE=32"), "AMD RDNA 应使用 v0.8.1 已支持的 Wave32 路径");
        assert!(text.contains("LARP_FSR_PATH="), "必须下发 LARP_FSR_PATH");
        assert!(text.contains("LARP_XESS_PATH="), "必须下发 LARP_XESS_PATH");
        assert!(text.contains("LARP_ALIAS_SHARE=0"), "关闭共享别名池必须生效");
        assert!(!text.contains("LARP_HOST_FLOAT="), "A 卡严禁下发 LARP_HOST_FLOAT");
        assert!(!text.contains("LARP_DLSS_PRESET="), "A 卡严禁下发 LARP_DLSS_PRESET");
        assert!(!text.contains("LARP_STREAMLINE_DIR="), "A 卡严禁下发 LARP_STREAMLINE_DIR");

        // 2. Intel Arc B580 + rt_tier = 0 (路线A)
        let intel_hw = fake_hw(GpuVendor::Intel, "Intel Arc B580 Graphics", 12, 8);
        let path = write_larp_switches(root, &data, &cache, &LaunchOptions::default(), &intel_hw, 0).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("LARP_RT=off"), "路线A 不能关闭全部光追");
        assert!(text.contains("LARP_LEAVE_OUT="), "路线A 必须使用 LARP_LEAVE_OUT");
        assert!(text.contains("LARP_XESS_PATH="), "I 卡必须下发 LARP_XESS_PATH");
        assert!(!text.contains("LARP_HOST_FLOAT="), "I 卡严禁下发 LARP_HOST_FLOAT");

        // 3. NVIDIA RTX 3070 (8 GB) + rt_tier = 1 (完整光追)
        let nv_hw = fake_hw(GpuVendor::Nvidia, "NVIDIA GeForce RTX 3070", 8, 6);
        let path = write_larp_switches(root, &data, &cache, &LaunchOptions::default(), &nv_hw, 1).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("LARP_HOST_FLOAT="), "N 卡也禁止下发 LARP_HOST_FLOAT=3，避免 bit1 legacy_mul 导致植被/材质闪烁");
        assert!(!text.contains("LARP_IEEE_MUL=1"), "严禁下发 LARP_IEEE_MUL=1 避免 NaN 闪屏");
        assert!(text.contains("LARP_DSTORAGE_CACHE_GB=16"), "必须限制 DirectStorage 缓存上限为 16 GB");
        assert!(!text.contains("LARP_ALIAS_OVERLAP_LIMIT=0"), "保持默认别名重叠保护防花屏");
        assert!(!text.contains("LARP_OPT_SKIP_UNTOUCHED_LISTS="), "v0.8.1 不应下发废弃的 OPT_SKIP_UNTOUCHED_LISTS");
        assert!(!text.contains("LARP_DLSS_PRESET="), "switches.ini 严禁写入 LARP_DLSS_PRESET 锁死 F1");
        assert!(!text.contains("LARP_STREAM_BUDGET="), "stream_budget 应归口到 menu_style.ini，不应锁死 switches.ini");
        assert!(!text.contains("LARP_COMMUNITY_PERF_OPTS="), "switches.ini 严禁写入 LARP_COMMUNITY_PERF_OPTS 锁死 F1");
        assert!(!text.contains("LARP_TURBO_MODE="), "switches.ini 严禁写入 LARP_TURBO_MODE 锁死 F1");
        assert!(text.contains("LARP_DLSS_PATH="), "N 卡必须下发 LARP_DLSS_PATH");
        assert!(!text.contains("LARP_LEAVE_OUT="), "完整光追不应排除任何 RT 组");
        assert!(text.contains("LARP_DSP_REVERB=1"), "必须下发 LARP_DSP_REVERB=1");
        assert!(text.contains("LARP_IME_DETACH=1"), "必须下发 LARP_IME_DETACH=1");
        assert!(text.contains("LARP_OVERLAY_THEME="), "必须同步下发 LARP_OVERLAY_THEME");
        let theme_line = text
            .lines()
            .find(|l| l.starts_with("LARP_OVERLAY_THEME="))
            .unwrap();
        assert!(!theme_line.contains(';') && !theme_line.contains('#'), "theme switch must not be truncated as comment: {theme_line}");

        // 4. 自定义开关闭环验证：aniso_16 + nvidia_shadow_replace=0 + first_person=false + ime_english=false + skip_bink=true
        let mut custom_opts = LaunchOptions::default();
        custom_opts.aniso_16 = true;
        custom_opts.nvidia_shadow_replace = "0".to_string();
        custom_opts.first_person = false;
        custom_opts.ime_english = false;
        custom_opts.skip_bink = true;
        custom_opts.resolution = Resolution::P1440;
        let path = write_larp_switches(root, &data, &cache, &custom_opts, &nv_hw, 1).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("LARP_RESOLUTION=2560x1440"), "选择 2K 分辨率必须下发 LARP_RESOLUTION=2560x1440:\n{text}");
        assert!(text.contains("LARP_ANISO_16=1"), "开启 16x 必须下发 LARP_ANISO_16=1");
        assert!(text.contains("LARP_NVIDIA_SHADOW_REPLACE=0"), "跳过 N 卡阴影替换必须下发 LARP_NVIDIA_SHADOW_REPLACE=0");
        assert!(text.contains("LARP_FIRST_PERSON_HOTKEY=0"), "关闭第一人称必须下发 LARP_FIRST_PERSON_HOTKEY=0");
        assert!(text.contains("LARP_IME_DETACH=0"), "关闭强制英文输入法必须下发 LARP_IME_DETACH=0");
        assert!(text.contains("LARP_SKIP_BINK=1"), "开启跳过开场动画必须下发 LARP_SKIP_BINK=1");

        // 5. AMD 统一路由至主引擎（不再路由到旧 JiangCheVI-AMD.exe）
        std::fs::write(root.join("bin").join("JiangCheVI.exe"), b"exe").unwrap();
        std::fs::write(root.join("bin").join("JiangCheVI-AMD.exe"), b"old").unwrap();
        let resolved_amd = find_larp_exe_for_vendor(root, GpuVendor::Amd).unwrap();
        assert_eq!(resolved_amd.file_name().unwrap().to_string_lossy(), "JiangCheVI.exe");
    }

    #[test]
    fn controls_ini_syncs_from_bin_when_newer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let data = root.join("data");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let bin_ini = root.join("bin").join("controls.ini");
        std::fs::write(&bin_ini, "[keys]\njump = Space\n").unwrap();

        // 首次缺失时自动从 bin\controls.ini 播种到 data\7952987A\controls.ini
        let active = ensure_editable_controls_ini(root, &data);
        assert!(active.is_file());
        assert_eq!(std::fs::read_to_string(&active).unwrap(), "[keys]\njump = Space\n");

        // 修改 bin\controls.ini 并确保 mtime 晚于 active 后，同步必须生效
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&bin_ini, "[keys]\njump = E\n").unwrap();
        assert!(sync_controls_ini_from_bin_if_newer(root, &data));
        assert_eq!(std::fs::read_to_string(&active).unwrap(), "[keys]\njump = E\n");
    }

    #[test]
    fn settings_ini_roundtrip_matches_v10_engine_choices_for_all_vendors() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = dir.path().join("data");

        // Intel Arc：写 Auto + Dlaa + Full + Unlimited + Dlss FG（应被安全回落为 xess / native / full / 1000 / fsr + nvapi_cvv=off）
        let mut opts = LaunchOptions::default();
        opts.console = Console::SeriesX;
        opts.resolution = Resolution::P1440;
        opts.upscaler = UpscalerKind::Auto;
        opts.dlss_mode = DlssMode::Dlaa;
        opts.texture_detail = TextureDetail::Full;
        opts.fps_cap = FpsCap::Unlimited;
        opts.framegen = FrameGen::Dlss;
        push_to_larp_ini(&data, &opts, GpuVendor::Intel, false).unwrap();

        let text = std::fs::read_to_string(settings_ini_path(&data)).unwrap();
        assert!(text.contains("upscaler = xess"), "Intel 卡必须写 upscaler = xess:\n{text}");
        assert!(text.contains("upscaler_mode = native"), "DLAA/Native 必须写 native:\n{text}");
        assert!(text.contains("texture_detail = full"), "满纹理必须写 full:\n{text}");
        assert!(text.contains("frame_rate = default"), "不限帧应由 settings.ini 使用 default，再由 switches.ini 提供 1000:\n{text}");
        assert!(text.contains("frame_generator = fsr"), "Intel 卡绝不能写 dlss 帧生成器:\n{text}");
        assert!(text.contains("nvapi_cvv = off"), "Intel 卡必须显式关闭 nvapi_cvv:\n{text}");
        assert!(text.contains("reflex = off"), "Intel 卡必须显式关闭 reflex:\n{text}");

        // 反向读取回全新 LaunchOptions，必须 100% 还原
        let mut pulled = LaunchOptions::default();
        assert!(pull_from_larp_ini(&data, &mut pulled));
        assert_eq!(pulled.console, Console::SeriesX);
        assert_eq!(pulled.resolution, Resolution::P1440);
        assert_eq!(pulled.upscaler, UpscalerKind::Xess);
        assert_eq!(pulled.dlss_mode, DlssMode::Dlaa);
        assert_eq!(pulled.texture_detail, TextureDetail::Full);
        assert_eq!(pulled.fps_cap, FpsCap::Unlimited);
        assert_eq!(pulled.framegen, FrameGen::Fsr3);

        // AMD 卡自动选 fsr
        let mut amd_opts = LaunchOptions::default();
        amd_opts.upscaler = UpscalerKind::Auto;
        amd_opts.dlss_mode = DlssMode::Quality;
        push_to_larp_ini(&data, &amd_opts, GpuVendor::Amd, false).unwrap();
        let text = std::fs::read_to_string(settings_ini_path(&data)).unwrap();
        assert!(text.contains("upscaler = fsr"), "AMD 卡必须写 upscaler = fsr:\n{text}");
    }

    #[test]
    fn full_three_file_round_trip_preserves_every_option() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = dir.path().join("data");
        let mut opts = LaunchOptions::default();
        opts.console = Console::SeriesX;
        opts.resolution = Resolution::P900;
        opts.fps_cap = FpsCap::Sixty;
        opts.upscaler = UpscalerKind::Dlss;
        opts.dlss_mode = DlssMode::Balanced;
        opts.sharpen = Sharpen::Crisp;
        opts.framegen = FrameGen::Dlss;
        opts.hdr = true;
        opts.exposure_ev = "+0.5".to_string();
        opts.gamma_level = 18;
        opts.taa_mode = "1".to_string();
        opts.sync_interval = "1".to_string();
        opts.hud_scale = "125%".to_string();
        opts.scaling_mode = "3/4".to_string();
        opts.motion_blur = crate::options::MotionBlur::Off;
        opts.motion_blur_limit = "8".to_string();
        opts.motion_blur_scale = "0.5".to_string();
        opts.ui_language = crate::options::UiLanguage::ZhCn;
        opts.reflex = ReflexMode::Boost;
        opts.first_person = true;
        opts.nvapi_cvv = true;
        opts.controls_mode = crate::options::ControlsMode::Keyboard;
        opts.window = crate::options::WindowMode::Borderless;
        opts.ds_triggers = false;
        opts.card_budget_mb = 6144;
        opts.community_perf_opts = true;
        opts.turbo_mode = true;
        opts.menu_style_classic = false;
        opts.menu_see_pct = 40;
        opts.menu_text_size = "large".to_string();
        opts.mouse_sensitivity_pct = 135;
        opts.ads_sensitivity_pct = 85;
        opts.lmb_melee = true;
        opts.flight_mouse = true;
        opts.keyboard_driving = false;
        opts.mouse_invert_y = true;
        opts.wheel_invert = true;
        opts.vehicle_auto_center = false;
        opts.hdr_paper_white = "250".to_string();
        opts.hdr_peak_nits = "1000".to_string();
        opts.hud_placement = "centered".to_string();
        opts.vignette = "off".to_string();
        opts.film_grain = "off".to_string();
        opts.lens_flares = "on".to_string();
        opts.fov_third_on_foot = "95".to_string();
        opts.fov_third_vehicle = "105".to_string();
        opts.fov_first_on_foot = "90".to_string();
        opts.fov_first_vehicle = "100".to_string();
        opts.ds_trigger_strength = "medium".to_string();
        opts.ds_lightbar = "blue".to_string();
        opts.ds_haptics = "1".to_string();
        opts.haptics_gain = "10".to_string();
        opts.perf_overlay = "1".to_string();
        opts.advisor = true;
        opts.panel_scale = "110".to_string();
        opts.panel_corner = "top-right".to_string();
        opts.panel_opacity = 75;
        opts.panel_color = "navy".to_string();
        opts.panel_small_detail = false;
        opts.stretch = true;
        opts.vram_budget_mb = 2550;
        opts.dlss_preset = DlssPreset::K;

        push_to_larp_ini(&data, &opts, GpuVendor::Nvidia, false).unwrap();
        let ini = std::fs::read_to_string(settings_ini_path(&data)).unwrap();
        assert!(ini.contains("resolution = 1600x900"), "{ini}");
        assert!(ini.contains("language = zh-CN"), "{ini}");
        assert!(ini.contains("frame_generator = dlss"), "{ini}");
        let style = std::fs::read_to_string(menu_style_ini_path(&data)).unwrap();
        assert!(style.contains("fg_backend = streamline"), "{style}");
        assert!(style.contains("controls = mnk"), "{style}");
        assert!(style.contains("prompts = keys"), "{style}");
        assert!(style.contains("style = new"), "{style}");

        let mut pulled = LaunchOptions::default();
        assert!(pull_from_larp_ini(&data, &mut pulled));
        assert_eq!(pulled.console, Console::SeriesX);
        assert_eq!(pulled.resolution, Resolution::P900);
        assert_eq!(pulled.hdr, true);
        assert_eq!(pulled.exposure_ev, "+0.5");
        assert_eq!(pulled.gamma_level, 18);
        assert_eq!(pulled.ui_language, crate::options::UiLanguage::ZhCn);
        assert_eq!(pulled.first_person, true);
        assert_eq!(pulled.nvapi_cvv, true);
        assert_eq!(pulled.controls_mode, crate::options::ControlsMode::Keyboard);
        assert_eq!(pulled.window, crate::options::WindowMode::Borderless);
        assert_eq!(pulled.ds_triggers, false);
        assert_eq!(pulled.card_budget_mb, 6144);
        assert_eq!(pulled.community_perf_opts, true);
        assert_eq!(pulled.turbo_mode, true);
        assert_eq!(pulled.menu_style_classic, false);
        assert_eq!(pulled.menu_see_pct, 40);
        assert_eq!(pulled.menu_text_size, "large");
        assert_eq!(pulled.mouse_sensitivity_pct, 135);
        assert_eq!(pulled.ads_sensitivity_pct, 85);
        assert_eq!(pulled.lmb_melee, true);
        assert_eq!(pulled.flight_mouse, true);
        assert_eq!(pulled.keyboard_driving, false);
        assert_eq!(pulled.mouse_invert_y, true);
        assert_eq!(pulled.wheel_invert, true);
        assert_eq!(pulled.vehicle_auto_center, false);
        assert_eq!(pulled.hdr_paper_white, "250");
        assert_eq!(pulled.hdr_peak_nits, "1000");
        assert_eq!(pulled.hud_placement, "centered");
        assert_eq!(pulled.vignette, "off");
        assert_eq!(pulled.film_grain, "off");
        assert_eq!(pulled.lens_flares, "on");
        assert_eq!(pulled.fov_third_on_foot, "95");
        assert_eq!(pulled.fov_third_vehicle, "105");
        assert_eq!(pulled.fov_first_on_foot, "90");
        assert_eq!(pulled.fov_first_vehicle, "100");
        assert_eq!(pulled.ds_trigger_strength, "medium");
        assert_eq!(pulled.ds_lightbar, "blue");
        assert_eq!(pulled.ds_haptics, "1");
        assert_eq!(pulled.haptics_gain, "10");
        assert_eq!(pulled.perf_overlay, "1");
        assert_eq!(pulled.advisor, true);
        assert_eq!(pulled.panel_scale, "110");
        assert_eq!(pulled.panel_corner, "top-right");
        assert_eq!(pulled.panel_opacity, 75);
        assert_eq!(pulled.panel_color, "navy");
        assert_eq!(pulled.panel_small_detail, false);
        assert_eq!(pulled.stretch, true);
        assert_eq!(pulled.vram_budget_mb, 2550);
        assert_eq!(pulled.dlss_preset, DlssPreset::K);
        // 回读 menu_style.ini 时不能把默认的「自动」（空串 / Auto）覆写成写死的 dlss/streamline。
        assert_eq!(pulled.frame_generator_override, "");
        assert_eq!(pulled.fg_backend, crate::options::FgBackend::Auto);

        // 切回 Auto 模式时必须删除 controls/prompts，且 RTX 40/50 开 4x 时自动写 fg_backend = ngx + mfg_unlocker = 1
        opts.controls_mode = crate::options::ControlsMode::Auto;
        opts.framegen = FrameGen::Dlss4x;
        push_to_larp_ini(&data, &opts, GpuVendor::Nvidia, true).unwrap();
        let style_auto = std::fs::read_to_string(menu_style_ini_path(&data)).unwrap();
        assert!(!style_auto.contains("controls ="), "Auto must remove controls:\n{style_auto}");
        assert!(!style_auto.contains("prompts ="), "Auto must remove prompts:\n{style_auto}");
        assert!(style_auto.contains("fg_backend = streamline"), "Auto FG backend must be streamline:\n{style_auto}");
        assert!(style_auto.contains("mfg_unlocker = 1"), "RTX 40/50 4x must enable mfg_unlocker:\n{style_auto}");
    }
}

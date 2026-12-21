//! What the window asks for, turned into a launch plan or a refusal. The window keeps text
//! fields; this module reads them, so the rules are tested without any window.

use std::path::{Path, PathBuf};

use jiangche_core::run::XgMode;

use crate::detached;
use crate::env::{self, EnvError, Xg};
use crate::launch::Plan;
use crate::options::{FrameGen, LaunchOptions};
use crate::processes::{self, GuardError, ProcessSource};
use crate::profile::Profile;
use crate::warm_state;
use jiangche_core::run::Victory;

/// The window's fields, as typed.
/// 不再派生 `Eq`：音量是 `f32`（`Eq` 要求整数语义）。
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub game_dir: String,
    /// The advanced panel: one `KEY=VALUE` per line.
    pub overrides: String,
    /// Path of the user's own `xg_xs.dll`, empty for none.
    pub xg_dll: String,
    pub xg_mode: XgMode,
    /// Worker threads of the translate step; 0 means every core.
    pub jobs: u32,
    /// The advanced panel's override of the one-game guard (for hosts without `tasklist`).
    pub skip_process_check: bool,
    /// The Play page's launch options.
    pub options: LaunchOptions,
    /// Darner 数据文件夹（存档/配置/日志，`DARNER_HOME`）。空 = 便携默认 `<启动器目录>\engine-home`。
    pub home_dir: String,
    /// 着色器缓存目录。空 = 用本机默认位置（`%LOCALAPPDATA%\victory\cache`）。
    /// 换了电脑、或指定的盘不在了，就自动回到默认位置。
    pub cache_dir: String,
    /// 自定义存档/数据文件夹（对应 `LARP_DATA_DIR`）。空 = 默认 `<整合包>\data`。
    pub save_dir: String,
    /// Keep the launcher open after the game started (off: it closes once the game is up).
    pub keep_open_after_launch: bool,
    /// "Always re-warm before launch": the shader warm runs even when the marker is current.
    pub always_rewarm: bool,
    /// 这块显卡能不能用 DLSS 超分（NVIDIA 且 Streamline 可用）。不进设置文件，启动时探测。
    pub dlss_upscaling: bool,
    /// 这块显卡能不能用 DLSS 帧生成（只有 RTX 40/50 的光流加速器有）。不进设置文件。
    pub dlss_framegen: bool,
    /// 这块卡原生支持多帧（4x/6x）吗：只有 RTX 50（Blackwell）。不进设置文件。
    pub dlss_mfg: bool,
    /// N 卡但包里缺 `sl.interposer.dll`（解压不全/被杀软吃掉）。不进设置文件。
    pub streamline_missing: bool,
    /// 启动器里放背景音乐（`music\` 目录）。默认关：不请自来地响起来最烦人。
    pub music: bool,
    /// 音乐音量 0–1。
    pub music_volume: f32,
    /// 启动游戏后把启动器最小化（省得挡着游戏窗口）。
    pub minimize_on_launch: bool,
    /// 游戏内修改器模式（GHST / Menyoo DX12 / 关闭，严格互斥单选）。
    pub trainer_mode: crate::mods::TrainerMode,
    /// 启动游戏时加载内置修改器（由 `trainer_mode != Off` 推导，保留供旧配置兼容）。
    pub mods_enabled: bool,
    /// 启动游戏时开启原生电台/歌曲字幕（Veyra LocalizationPlus，引擎内 D3D12 渲染，真全屏不遮挡）。
    pub subtitles_enabled: bool,
    /// 电台字幕显示位置：`true` = 顶部居中（推荐，不挡剧情字幕），`false` = 底部居中。
    pub subtitles_top: bool,
    /// 电台字幕模式：`true` = 中英双语，`false` = 仅中文。
    pub subtitles_bilingual: bool,
    /// 实验性：启动游戏时启用 DLSS 5（藏在「进阶与排错」，默认关）。
    pub dlss5_enabled: bool,
    /// 已阅读过的版本更新公告（如 `"2.0.0"`），与当前版本号不同时首次打开自动弹窗展示。
    pub seen_release: String,
    /// 光线追踪模式：`true` = 完整光追（含重度光追阴影），`false` = 路线A提帧（关闭重度光追阴影，保留光追反射/GI）。
    /// 与 `rt_tier == 1` 保持同步（兼容旧配置）。
    pub full_ray_tracing: bool,
    /// 3 档光追开关：`0` = 路线A（去重度光追阴影，保反射/GI）；`1` = 完整光追；`2` = 彻底关闭全部光追（`LARP_NO_RT=1`，冲高帧）。
    pub rt_tier: u8,
    /// 液态玻璃控件透明度（0.45–0.95，默认 0.78）。
    pub glass_opacity: f32,
    /// 琉璃主题强调色序号（0–7：晴空蓝/靛夜紫/青竹碧/落日橙/樱花粉/琥珀金/深海青/静谧墨）。
    pub theme_palette: u8,
    /// 亮白 / 暗黑液态玻璃模式：`true` = 白色元素 UI，`false` = 暗黑色元素 UI（同步至引擎内 UI）。
    pub light_mode: bool,
    /// 启动时检测本机 CPU/GPU 硬件变化后自动应用最优调优参数（默认开）。
    pub auto_hw_opt: bool,
    /// 上次自动调优时的硬件指纹，避免重复覆盖玩家手动调整的画面偏好。
    pub last_hw_fingerprint: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_dir: String::new(),
            overrides: String::new(),
            xg_dll: String::new(),
            xg_mode: XgMode::Real,
            jobs: 0,
            skip_process_check: false,
            options: LaunchOptions::default(),
            home_dir: String::new(),
            cache_dir: String::new(),
            save_dir: String::new(),
            keep_open_after_launch: false,
            always_rewarm: false,
            dlss_upscaling: false,
            dlss_framegen: false,
            dlss_mfg: false,
            streamline_missing: false,
            music: true,
            music_volume: 0.15,
            minimize_on_launch: true,
            trainer_mode: crate::mods::TrainerMode::Ghst,
            mods_enabled: true,
            subtitles_enabled: false,
            subtitles_top: true,
            subtitles_bilingual: true,
            dlss5_enabled: false,
            seen_release: String::new(),
            full_ray_tracing: true,
            rt_tier: 1,
            glass_opacity: 0.78,
            theme_palette: 0,
            light_mode: true,
            auto_hw_opt: true,
            last_hw_fingerprint: String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("请先选择包含 game_scarlett_master.exe 的游戏目录")]
    NoGameFolder,
    #[error(transparent)]
    Env(#[from] EnvError),
}

impl Settings {
    /// The game folder as a path, when one was typed.
    pub fn game_path(&self) -> Option<PathBuf> {
        let trimmed = self.game_dir.trim().trim_matches('"');
        (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
    }

    /// 实际使用的 Darner 数据目录（`DARNER_HOME`）：设置里填了且盘符存在就用它，
    /// 否则回落到便携目录 `<app_root>\engine-home`（若存在或已指定 `app_root`），再否则 `%LOCALAPPDATA%\darner`。
    pub fn home_path(&self, app_root: Option<&Path>) -> Option<PathBuf> {
        let typed = self.home_dir.trim().trim_matches('"');
        if !typed.is_empty() {
            let dir = PathBuf::from(typed);
            let root = dir.ancestors().last().map(Path::to_path_buf);
            if root.as_deref().is_none_or(Path::exists) {
                return Some(dir);
            }
        }
        if let Some(root) = app_root {
            let portable = crate::userdata::engine_home(root);
            // 始终使用便携目录 `<app_root>\engine-home`（解压空目录缺失时自动创建），
            // 绝不能因空目录尚未创建而退回 `%LOCALAPPDATA%\darner`，否则与 victory.exe 读取路径错位导致启动器设置全部不生效！
            let _ = std::fs::create_dir_all(&portable);
            return Some(portable);
        }
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|l| PathBuf::from(l).join("darner"))
    }

    /// 实际使用的着色器缓存目录。
    ///
    /// 三种来源，优先级从高到低：
    /// 1. 设置里手填的 `cache_dir`（不存在的盘自动忽略）；
    /// 2. 家目录（`home_dir`，也对应引擎读的 `DARNER_HOME`）下的 `cache` —— **本整合包走的就是这条**：
    ///    便携部署把家目录指到 `engine-home`，引擎的 `default_dir("cache")` 就落在
    ///    `engine-home\cache`，而不是 `%LOCALAPPDATA%\darner\cache`。以前这里漏了它，
    ///    界面显示的路径和引擎实际写的地方对不上，玩家照着清会清错、查也查不到真缓存；
    /// 3. 都没有才回落到 `%LOCALAPPDATA%\darner\cache`。
    ///
    /// 刻意**不**读 `VICTORY_CACHE_DIR` 环境变量：那个变量可能指向早已搬走的旧目录，
    /// 首页曾经因此误报「着色器缓存为空」。
    /// `app_root`：整合包根目录，用来找便携部署的 `engine-home`；不传就只认设置里填的家目录。
    pub fn cache_path(&self, app_root: Option<&Path>) -> Option<PathBuf> {
        let typed = self.cache_dir.trim().trim_matches('"');
        if !typed.is_empty() {
            let dir = PathBuf::from(typed);
            // 仅当自定义目录本身存在或其直接父目录存在时才采纳；
            // 若玩家升级后删掉了旧版整合包文件夹（例如 `E:\旧版\cache`），自动回退到本包便携 `cache\`，不再指向死路径！
            if dir.is_dir() || dir.parent().is_some_and(Path::is_dir) {
                return Some(dir);
            }
        }
        // larp 引擎便携整合包：若 `bin\larp.exe` 存在，larp 默认直接读写整合包根目录下的 `cache\`。
        if let Some(root) = app_root {
            if crate::larp_direct::has_direct_engine(root) {
                return Some(root.join(crate::cache::CACHE_NAME));
            }
        }
        // 家目录优先：旧 Darner 引擎读 `DARNER_HOME`，它下面就是 `cache`。
        if let Some(home) = self.home_path(app_root) {
            let root = home.ancestors().last().map(Path::to_path_buf);
            if root.as_deref().is_none_or(Path::exists) {
                return Some(home.join(crate::cache::CACHE_NAME));
            }
        }
        let local = std::env::var_os("LOCALAPPDATA");
        crate::cache::cache_dir(None, local.as_deref(), None, None)
    }

    /// The jobs limit, `None` for every core.
    pub fn jobs_limit(&self) -> Option<usize> {
        (self.jobs > 0).then_some(self.jobs as usize)
    }
}

/// 老版本把定制键位放在软件根目录（启动器通过 `VICTORY_MNK_BINDINGS` 递过去）。
/// 现在引擎自己管 `$DARNER_HOME\bindings.ini`：这里在后者不存在时把根目录那份搬过去，
/// 只在「根目录那份比内置默认更旧/一样」的情况下才搬（玩家的定制优先，引擎默认其次）。
fn migrate_root_bindings(app_root: &Path, settings: &Settings) {
    let root = app_root.join("bindings.ini");
    let Some(home) = settings.home_path(Some(app_root)) else {
        return;
    };
    let target = home.join("bindings.ini");
    if target.exists() || !root.is_file() {
        return;
    }
    let _ = std::fs::create_dir_all(&home);
    match std::fs::read(&root) {
        Ok(bytes) => {
            let _ = std::fs::write(&target, bytes);
        }
        Err(e) => {
            eprintln!("键位迁移失败（{} -> {}）：{e}", root.display(), target.display());
        }
    }
}

/// The launch plan for `profile`, with the user's overrides and XG library applied.
/// 本机主显卡的独立显存（字节）；探测失败时 0（调用方按「未知」处理，一律放行）。
///
/// 测试里可被 [`push_vram_override`] 换成一个固定值：像「40 系 4x 该解锁 MFG」这种用例
/// 验的是解锁器策略，不该被跑测试那台机器的真实显存左右——8 GB 的开发机上，
/// 4x 会先被 [`crate::options::multiplier_fits_card`] 降成 2x，用例就永远测不到想测的东西。
fn detected_vram() -> u64 {
    #[cfg(test)]
    if let Some(v) = vram_override() {
        return v;
    }
    crate::host::enumerate_adapters()
        .ok()
        .and_then(|adapters| {
            crate::host::main_adapter(&adapters).map(|a| a.dedicated_video_memory)
        })
        .unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// 本测试线程上写死的显存（见 [`push_vram_override`]）。
    static VRAM_OVERRIDE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn vram_override() -> Option<u64> {
    VRAM_OVERRIDE.with(|v| v.get())
}

/// 让本测试线程上的显存探测返回 `bytes`，直到拿到的 guard 落掉。
#[cfg(test)]
fn push_vram_override(bytes: u64) -> VramOverride {
    let previous = VRAM_OVERRIDE.with(|v| v.replace(Some(bytes)));
    VramOverride(previous)
}

#[cfg(test)]
struct VramOverride(Option<u64>);

#[cfg(test)]
impl Drop for VramOverride {
    fn drop(&mut self) {
        VRAM_OVERRIDE.with(|v| v.set(self.0));
    }
}

pub fn make_plan(
    settings: &Settings,
    repo: &Path,
    victory_exe: Option<&Path>,
    profile: &Profile,
) -> Result<Plan, SessionError> {
    let game_dir = settings.game_path().ok_or(SessionError::NoGameFolder)?;
    // 显存只探一次：它决定「自动」预设、新底座的采样优先驻留开不开，也用来在
    // 8 GB 卡选了 4x/6x 时给一句提醒——注意只是提醒，**不改玩家的选择**。
    let vram = detected_vram();
    // 统一解析最终生效的帧生成方案（覆盖 AMD/Intel PC FidelityFX、N 卡 Smooth Motion 互斥与 DLAA 冲突）。
    let framegen = crate::options::resolve_framegen(
        &settings.options,
        settings.dlss_upscaling,
        settings.dlss_framegen,
        settings.streamline_missing,
    );
    // 8 GB 卡上有过 4x/6x 先十几秒不出帧、再 `0x887A0007` 掉设备的记录，但那只有一份日志；
    // 同样 8 GB 的玩家也有说 6x 一直流畅的。所以这里**只提示不改档**：
    // 想让玩家试的时候能试，真出问题也照实写进日志方便追。
    if !crate::options::multiplier_fits_card(vram, framegen) {
        eprintln!(
            "提醒：插帧倍率 {framegen:?} 在 {} MB 显存的卡上曾出现卡死后掉设备，仍按玩家所选启动。",
            vram / (1024 * 1024)
        );
    }
    // 「自动」预设按显存落地：好卡自动拿到更大的卡上缓冲与纹理预算，不用手动调。
    let mut options = settings.options.clone();
    if options.preset == crate::options::Preset::Auto {
        options.preset = crate::options::Preset::for_vram(vram);
        // 显存够就跑 DLSS 质量档（与实测一致）；6 GB 及以下退回性能档省像素。
        if vram > 0 && vram < 7 * 1024 * 1024 * 1024
            && options.dlss_mode == crate::options::DlssMode::Quality
        {
            options.dlss_mode = crate::options::DlssMode::Performance;
        }
    }
    let mut overrides = options.env_pairs_with(framegen, settings.dlss_upscaling);
    // 8 GB 及以下显卡开帧生成时，把贴图显存留白从上游默认 2300 MB 降至 900 MB
    // （`DARNER_TEX_PARK_LESS_MB=900`），防止独显尚有空间时贴图被提前挤到系统内存。
    // 同时下发 `SETTLE=1`：预扣的空间被非贴图用途占够后要还给贴图，否则预留永久不回收，
    // 8 GB 卡上实测会停在 3.0 GB / 6.7 GB 预算、共享内存涨到 13 GB（上游 12-03 四份报告）。
    // 上游 `play` 路径自己会设 SETTLE，`run` 路径不带，所以这里统一补上。
    if let Some(park_less) = crate::options::tex_park_less_mb_for(vram, framegen) {
        overrides.push((
            crate::options::TEX_PARK_LESS_MB.to_string(),
            park_less.to_string(),
        ));
        overrides.push((crate::options::TEX_PARK_LESS_SETTLE.to_string(), "1".to_string()));
    }
    // 本次走 `run`（关插帧或 FSR 3 插帧，均不走 `play` 子命令）：warm 也必须用这一套环境，
    // 不能套 `play` 的默认表，确保翻译指纹与 `run` 100% 一致（避免「预热完进图又重编」）。
    if framegen.multiplier().is_none() {
        overrides.push(("VICTORY_NO_PLAY_DEFAULTS".to_string(), "1".to_string()));
    }
    // 物理内存够的机器才开 `VICTORY_CARD_ALL=1`：它给被拒副本再加一个系统内存侧，
    // 16 GB 机器上会把 7.4 GB D3D12 共享显存迅速打爆（`0x8007000E`）。
    // `< 24 GB` 时必须显式传 `0` 覆盖 `darner play` 默认表里的 `DARNER_CARD_ALL=1`！
    overrides.push((
        crate::options::CARD_ALL.to_string(),
        if crate::options::card_all_for(crate::memory::physical_gb()) {
            "1"
        } else {
            "0"
        }
        .to_string(),
    ));
    // 上游 `play --res 1440` 的输出尺寸：不写就按显示器形状算，32:9 会要 5120×1440。
    // 但标题的 UI 池是按「两块 3840×2160 legacy 表面 + 两块 2560×1440 target」算的（94 MiB），
    // 5120 宽的 target 多占 2.2 MB，最后一块 legacy 表面就分配不下——UI setup 在 +0x56A2AFD
    // 断言死（实测 5120×1440，插帧一开必崩；不开插帧走 4K 原生镜像，没有 legacy 表面，所以能进）。
    // 固定成 2560×1440：16:9 显示器本来就是这个值，超宽屏则居中显示、左右留黑边，插帧照常可用。
    //
    // **只对超宽屏写**（v1.2.1 起）：它是给「比 16:9 更宽」的输出兜底的，不是给所有人定的
    // 内部分辨率。以前无条件写，玩家选 1080p 时会变成「输出 1920×1080、内部按 2560×1440 渲染」，
    // 两套尺寸对不上，超分/插帧拿到错配的输入——暗部与阴影边缘的抖动多半从这里来。
    // 用户在高级面板里手填的 VICTORY_NATIVE_SIZE 仍然最后赢。
    // 带鱼屏（21:9 / 32:9 等宽屏）适配策略：
    // - `AutoNative`（原生宽屏铺满，默认）：按目标宽高比计算高度 ≥ 1440 且 8 像素对齐的原生尺寸
    //   （如 2560×1080 → 3408×1440、3440×1440 → 3440×1440、3840×1600 → 3840×1600、5120×1440 → 5120×1440），
    //   并透传 `DARNER_NATIVE_WIDE=1`，配合引擎宽屏 UI 池与全屏窗口铺满整块屏幕（无黑边、不拉伸）。
    // - `Letterbox16x9` / `Stretch`：固定 2560×1440（前者居中黑边，后者配合 `DARNER_FULLSCREEN=stretch` 拉伸）。
    // 自定义分辨率完全按用户手填的 WxH 直通引擎，不受外部超宽屏兜底覆盖。
    if options.resolution != crate::options::Resolution::Custom && options.is_ultrawide() {
        match options.ultrawide_mode {
            crate::options::UltrawideMode::AutoNative => {
                if let Some((nw, nh)) = options.ultrawide_native_size() {
                    overrides.push((
                        crate::options::NATIVE_SIZE.to_string(),
                        format!("{nw}x{nh}"),
                    ));
                    overrides.push(("DARNER_NATIVE_WIDE".to_string(), "1".to_string()));
                }
            }
            crate::options::UltrawideMode::Letterbox16x9
            | crate::options::UltrawideMode::Stretch => {
                overrides.push((
                    crate::options::NATIVE_SIZE.to_string(),
                    "2560x1440".to_string(),
                ));
            }
        }
    }
    // 新底座的「采样纹理优先驻留」：8 GB 上每帧多 15–20 ms 回读（实测同场景 13 → 8 帧），
    // 12 GB 起才是净收益。关掉时连同它的两个纹理默认值一起回到旧底座
    // （上传预算 16 ms、关追帧拷贝），这三条就是 2026-11-30 换底座后掉帧的原因。
    // 采样优先驻留（`VICTORY_SAMPLED_MARKS`）是**翻译开关**：改它等于换着色器指纹，
    // 启动器会判定「新版本首次启动」去预热六万多条管线（几小时）。所以这一条只跟显存走，
    // 由「新底座特性」单独开；`texture_first` 只动两条运行时的贴图参数。
    // 采样优先驻留（`VICTORY_SAMPLED_MARKS`）：Darner 默认关闭（实测连 3090 24 GB 都慢 10 ms/帧）。
    if options.engine_features.for_vram(vram) {
        overrides.push((crate::options::SAMPLED_MARKS.to_string(), "1".to_string()));
    } else {
        overrides.push((crate::options::SAMPLED_MARKS.to_string(), "0".to_string()));
    }
    // 材质优先开关直接控制贴图上传预算与追帧拷贝（与采样优先驻留解耦，零着色器重译）：
    // 开（默认，对齐 Darner 原生）= 24 ms + 追帧拷贝开；关 = 16 ms + 追帧拷贝关（低显存省帧时间）。
    if options.texture_first {
        overrides.push((crate::options::TEXTURE_STAGE_MS.to_string(), "24".to_string()));
        overrides.push((crate::options::TEXTURE_CATCHUP.to_string(), "1".to_string()));
    } else {
        overrides.push((crate::options::TEXTURE_STAGE_MS.to_string(), "16".to_string()));
        overrides.push((crate::options::TEXTURE_CATCHUP.to_string(), "0".to_string()));
    }
    // Darner 贴图分辨率挡位（`DARNER_TEXTURE_QUALITY`）：不触发着色器重译。
    // <10 GB 显存自动选 `high`（仅 2048+ 超大贴图降半，8 GB 实测不超预算且不触碰 16 GB 共享内存红线）。
    if let Some(quality) = options.texture_detail.env_value(vram) {
        overrides.push((crate::options::TEXTURE_DETAIL.to_string(), quality.to_string()));
    }
    // 阴影质量：写进标题自己的设置对象（+0x188）。
    // Series X 原生已是高档（3）、Series S 原生已是低档（1），档位与主机原生一致时跳过注入，
    // 避免额外启动后台 `ReadProcessMemory` 守护线程（手填的 VICTORY_SETTINGS_SET 仍排在后面生效）。
    let shadow_level = options.shadow_quality.level(vram);
    let native_shadow = match options.console {
        crate::options::Console::SeriesX => 3,
        crate::options::Console::SeriesS => 1,
    };
    if shadow_level != native_shadow {
        overrides.push(options.shadow_quality.pair(vram));
    }
    // RTX 20/30 没有光流加速器，引擎会直接判「DLSS FRAME GEN: NOT ON THIS CARD」，一帧都不插。
    // MFG Unlocker（随包的第三方 mod，MIT）能在这些卡上把 DLSS 插帧打开——上游 `play` 自己只在
    // 交互式终端里问一次（`offer_mfg`），而启动器下的 stdin 不是终端，问不出来，也就永远不开。
    // 所以这里直接给；用户在高级设置里手填的 VICTORY_MFG_UNLOCKER（比如 0）排在后面，会盖掉它。
    //
    // **只在「靠它才跑得起来」的卡上加载**：
    // - 20/30 系（`!dlss_framegen`）：连 2x 都要它；
    // - 40 系选 4x/6x：原生只有 2x，倍率上限仍靠它放开；
    // - 50 系（`dlss_mfg`）：原生就支持 4x/6x，不加载——以前倍率 >2 就无条件写 `1`，
    //   于是 5090 上也会挂一个第三方 DLL，而那位玩家的 0x80000003 还没排除它。
    // MFG 解锁器策略：由 `options.mfg_mode` 统一决策：
    // - Auto（默认）：RTX 20/30 系开 DLSS 插帧全走 MFG；RTX 40 系 2x 自动关闭 MFG、4x/6x 自动开启 MFG；
    //   RTX 50 系原生支持多帧，不加载 MFG；AMD/Intel 或非 DLSS 插帧关闭 MFG。
    // - On / Off：按用户手动开关决定（非 N 卡或非 DLSS 插帧仍不加载）。
    let needs_unlocker = options.mfg_mode.resolve(
        framegen,
        settings.dlss_upscaling,
        settings.dlss_framegen,
        settings.dlss_mfg,
    );
    if !overrides
        .iter()
        .any(|(key, _)| key == crate::options::MFG_UNLOCKER)
    {
        // 不需要解锁器的卡（如原生支持多帧的 RTX 50 系、或 2x 的 RTX 40 系）显式传 `0`，
        // 避免被 `engine-home\darner-settings.txt` 里的旧配置误挂 `MFGUnlocker.dll` 导致掉驱动。
        overrides.push((
            crate::options::MFG_UNLOCKER.to_string(),
            if needs_unlocker { "1" } else { "0" }.to_string(),
        ));
    }
    // 8 GB 卡：动态描述符槽给到 393,216（上游实测这个数在「新区域流式载入」时不丢 draw；
    // 2^18 会丢，表现是人物透明、画面重影、贴图缺块）。其它档位不动，用户在高级设置里
    // 手填的 VICTORY_DYNAMIC_SLOTS 最后生效、优先这一条。
    // 8 GB 档的这两条**先不默认开**：
    // - `VICTORY_DYNAMIC_SLOTS=393216` 会从标题自己的槽里借走 13 万，实测出现整片画不出来；
    // - 采样优先回收（`VICTORY_SAMPLED_MARKS`）还在验证。
    // 要试就在高级设置里自己填，确认没问题再改回默认。
    let victory = match victory_exe {
        Some(exe) => Victory::prebuilt(exe),
        None => Victory::locate(repo, false),
    };
    // DLSS 超分与 DLSS 插帧都要 Streamline 的 `sl.interposer.dll`：默认路径是上游作者的
    // 开发机目录，这里按 victory.exe 的位置解析成它旁边的 `nvidia-sdk\Streamline\bin\x64`。
    let wants_streamline = framegen.multiplier().is_some()
        || (settings.dlss_upscaling
            && (settings.options.dlss_mode.is_on() || framegen != FrameGen::Off));
    if wants_streamline {
        if let Ok(victory) = &victory {
            let dir = victory
                .exe
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("nvidia-sdk")
                .join("Streamline")
                .join("bin")
                .join("x64");
            overrides.push((crate::options::STREAMLINE_DIR.to_string(), dir.display().to_string()));
        }
    }
    // AMD FSR 3 / PC FSR 4 插帧与超分：显式指定 `bin\fidelityfx`，确保任意工作目录下都能加载官方签名 DLL。
    // 非 N 卡启用 PC FidelityFX 时显式下发 `DARNER_DLSS_MODE=quality`（与上游 `play.rs:896` 对齐），
    // 防止引擎 `Asked::from_env` 在未设模式且开了 `FSR_FRAMEGEN` 时误落成 100% 原生 DLAA 拖垮帧数。
    if framegen == FrameGen::Fsr3 || options.pc_fsr4 {
        if !settings.dlss_upscaling
            && !overrides
                .iter()
                .any(|(k, _)| k == crate::options::DLSS_MODE || k == "DARNER_DLSS_MODE")
        {
            overrides.push(("DARNER_DLSS_MODE".to_string(), "quality".to_string()));
        }
        if let Ok(victory) = &victory {
            let dir = victory
                .exe
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("fidelityfx");
            if dir.is_dir() {
                overrides.push((
                    crate::options::FIDELITYFX_DIR.to_string(),
                    dir.display().to_string(),
                ));
            }
        }
    }
    // 键位文件与缓存目录跟着软件走：整个文件夹拷到别的电脑，仍是「空格=A」且缓存不写 C 盘。
    if let Ok(victory) = &victory {
        let app_root = victory
            .exe
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        // 键位文件**不再由启动器指定路径**：交给引擎自己管。
        //
        // 引擎（`apps/darner/src/play.rs`）在 `DARNER_MNK=1` 且没有 `DARNER_MNK_BINDINGS` 时，
        // 会把「默认键位」写到 `$DARNER_HOME\bindings.ini`（首次），并把路径记成自己的；
        // 游戏内 F1 的改键**写回同一个文件**。启动器以前另传一份根目录 `bindings.ini`，
        // 造成两份分裂：F1 改的写进 engine-home 那份，启动器下次又把根目录那份递上去，
        // 于是玩家改的键位每次启动都被无视（v2.0.4 及以前的问题）。
        //
        // 默认键位现在编在引擎里（`darner-ref/bindings.ini`，江彻定制的键鼠布局），
        // 首次启动写进 engine-home 后就是玩家可改的那一份。
        // 仍然只在「启用键鼠」时传 `DARNER_MNK=1`：引擎一旦读到键位文件就认为键鼠接管输入，
        // 会从根上不问 XInput（`darner-hle/src/modules/gameinput.rs` 的 `mnk::enabled()`），
        // 插着手柄也没反应。
        // 键位文件**不再由启动器指定路径**：交给引擎自己管。
        //
        // 引擎（`apps/darner/src/play.rs`）在 `DARNER_MNK=1` 且没有 `DARNER_MNK_BINDINGS` 时，
        // 会把「默认键位」写到 `$DARNER_HOME\bindings.ini`（首次），并把路径记成自己的；
        // 游戏内 F1 的改键**写回同一个文件**。启动器以前另传一份根目录 `bindings.ini`，
        // 造成两份分裂：F1 改的写进 engine-home 那份，启动器下次又把根目录那份递上去，
        // 于是玩家改的键位每次启动都被无视（v2.0.4 及以前的问题）。
        //
        // 默认键位现在编在引擎里（`darner-ref/bindings.ini`，江彻定制的键鼠布局），
        // 首次启动写进 engine-home 后就是玩家可改的那一份。
        if settings.options.mouse_keyboard && app_root.join("bindings.ini").is_file() {
            // 老版本把定制键位放在根目录：engine-home 还没有键位文件时，先搬过去，
            // 让升级的玩家继续用「空格=A」而不是引擎内置默认。
            migrate_root_bindings(&app_root, settings);
        }
        // 家目录（存档 / 键位 / F1 设置文件 / MFG 解锁器）：优先用户自定义目录，否则便携 `engine-home`。
        // 同时设置 `VICTORY_HOME` + `DARNER_HOME` + `DARNER_HOME_PICKED=1`，确保：
        // 1) 不会因系统已有旧 `DARNER_HOME` 环境变量导致切换失效；
        // 2) 引擎 `darner_core::folders::apply()` 识别为用户选择而非外部锁死变量，
        //    能自动执行 `folders.txt` 里的跨盘搬迁并响应游戏内 F1 切换重启。
        if let Some(home) = settings.home_path(Some(&app_root)) {
            let _ = std::fs::create_dir_all(&home);
            let home_s = home.display().to_string();
            overrides.push((crate::options::HOME.to_string(), home_s.clone()));
            overrides.push((crate::folders_sync::KEY_HOME.to_string(), home_s));
            overrides.push((crate::folders_sync::PICKED_HOME.to_string(), "1".to_string()));
            // 显式透传 `DARNER_MENU_FILE` 与 `DARNER_MENU_*`，让 `run` 路径（A 卡 / 关插帧）与
            // `play` 路径进游戏按 F1 时都能直接显示启动器配置，且保存时写回同一份文件。
            let menu_file = home.join("darner-settings.txt");
            overrides.push((
                "DARNER_MENU_FILE".to_string(),
                menu_file.display().to_string(),
            ));
            for (k, v) in crate::darner_sync::managed_pairs(&options, settings, vram, framegen) {
                if k.starts_with("DARNER_MENU_") {
                    overrides.push((k, v));
                }
            }
        }
        // XMenu VI 辅助路径：`VICTORY_GAME_DIR` 供 XMenu ResolvePageDirectory 查找页面目录。
        overrides.push((
            "VICTORY_GAME_DIR".to_string(),
            app_root.join("bin").display().to_string(),
        ));
        // 游戏窗口 / 任务栏图标：软件目录里的 `jiangche.png`（引擎不设就用游戏自带 logo）。
        let icon = app_root.join("jiangche.png");
        if icon.is_file() {
            overrides.push((
                crate::options::ICON.to_string(),
                icon.display().to_string(),
            ));
        }
    }
    let resolved_app_root: Option<PathBuf> = victory
        .as_ref()
        .ok()
        .and_then(|v| v.exe.parent().and_then(Path::parent).map(Path::to_path_buf))
        .or_else(crate::picker::launcher_dir);
    // 数据 / 存档根目录：优先用户自定义 save_dir，否则系统用户文档 `Documents\JiangChe GTA VI\data`，
    // 彻底与整合包目录解耦，玩家删除整合包文件夹更新时永不丢存档。
    let custom_data = settings.save_dir.trim().trim_matches('"');
    let effective_data = if !custom_data.is_empty() {
        Some(PathBuf::from(custom_data))
    } else {
        crate::larp_direct::default_user_data_dir().or_else(|| {
            resolved_app_root
                .as_deref()
                .filter(|root| crate::larp_direct::has_direct_engine(root))
                .map(|root| root.join("data"))
        })
    };
    if let Some(dir) = &effective_data {
        let dir_s = dir.display().to_string();
        overrides.push(("LARP_DATA_DIR".to_string(), dir_s.clone()));
        overrides.push(("DARNER_DATA_DIR".to_string(), dir_s));
    }
    // 着色器缓存：优先用户自定义 cache_dir，否则整合包根目录（resolved_app_root）下的 cache\，
    // 绝不因普通用户无源码仓库（repo 为空）而错落回 C 盘 %LOCALAPPDATA%\darner\cache。
    let cache = settings.cache_path(resolved_app_root.as_deref().or(Some(repo)));
    if let Some(dir) = &cache {
        let dir_s = dir.display().to_string();
        overrides.push((crate::options::CACHE_DIR.to_string(), dir_s.clone()));
        overrides.push((crate::folders_sync::KEY_CACHE.to_string(), dir_s.clone()));
        overrides.push(("LARP_CACHE_DIR".to_string(), dir_s));
        overrides.push((
            crate::folders_sync::PICKED_CACHE.to_string(),
            "1".to_string(),
        ));
    }
    // 关闭上游英文 GitHub 更新横幅，避免误导玩家用原版英文 darner.exe 覆盖江彻定制内核。
    overrides.push(("DARNER_UPDATE_CHECK".to_string(), "0".to_string()));
    let typed = env::parse_overrides(&settings.overrides)?;
    // 用户在高级面板里亲手填的键，最后一条优先级最高——线程池收尾时必须放过它们。
    let typed_keys: Vec<String> = typed.iter().map(|(key, _)| key.clone()).collect();
    overrides.extend(typed);
    // 记下「这一局真的用到了哪些管线」。引擎默认不记，于是 `warm --used` 没有依据，
    // 只能去啃全部 60671 条（本机实测 26 小时）。开了它，玩过一局之后预热才真的有的放矢。
    // 用户自己在高级面板里填了就按用户的。
    if !overrides.iter().any(|(key, _)| key == crate::options::PIPELINE_BOOK) {
        overrides.push((
            crate::options::PIPELINE_BOOK.to_string(),
            "1".to_string(),
        ));
    }
    let xg_text = settings.xg_dll.trim().trim_matches('"');
    let xg = (!xg_text.is_empty()).then(|| Xg {
        dll: PathBuf::from(xg_text),
        mode: settings.xg_mode,
    });
    // 本启动器已全面迁移至 Darner 底座（run 与 play 路径均由 options::PLAY_REST + BENCH_GROUP
    // 对齐 Darner 满血 SETTINGS 表，线程池由引擎按 CPU 核数自适应）。
    // AnyXboxX 内嵌的 profiles.toml 是给老 Vice-Tay 分支在 RTX 4070 上调出来的（含 D3D12_DRED=light、
    // PIPELINE_WORKERS=3、CARD_WINDOWS_MB=1024、WAVE_WIDE_ONLY 等），灌给 Darner 会把强卡和多核 CPU
    // 锁死在低帧。因此无论是否开插帧，一律清空老 profile.env 并剔除老线程池（用户高级面板手填的除外）。
    let neutral_profile = Profile {
        env: Default::default(),
        ..profile.clone()
    };
    let mut env = env::build_env(&game_dir, &neutral_profile, &overrides, xg.as_ref())?;
    drop_play_pools(&mut env, &typed_keys);
    // 游戏内修改器（GHST / Menyoo 严格单选互斥）：启动前先同步 mods\ 与 bin\ 下的修改器状态，
    // 确保同一时刻绝不会同时加载两款修改器引发冲突。
    let launcher_root = crate::picker::launcher_dir();
    if let Some(root) = launcher_root.as_deref() {
        let _ = crate::mods::sync_trainer_files(root, settings.trainer_mode);
    }
    let trainer_ready = settings.trainer_mode != crate::mods::TrainerMode::Off
        && launcher_root
            .as_deref()
            .is_some_and(|root| crate::mods::active_trainer_ready(root, settings.trainer_mode));
    let custom_mods_ready = !settings.options.disable_all_custom_mods
        && launcher_root
            .as_deref()
            .is_some_and(crate::mods::has_enabled_custom_mods);
    let mods_ready = trainer_ready || custom_mods_ready;
    env.push((
        "DARNER_MODS_ENABLED".to_string(),
        std::ffi::OsString::from(if mods_ready { "1" } else { "0" }),
    ));
    if !mods_ready {
        env.push(("LARP_NO_MODS".to_string(), std::ffi::OsString::from("1")));
    }
    let backlog = cache
        .as_deref()
        .and_then(crate::pipelines::backlog)
        .unwrap_or_default();
    let victory_path = victory.as_ref().ok().map(|victory| victory.exe.clone());
    let warm = victory.ok().and_then(|victory| {
        // 记号先放 %LOCALAPPDATA%；那里拿不到就写在缓存目录旁边（没有记号 = 每次启动都预热一遍）。
        let marker = warm_state::marker_path(std::env::var_os("LOCALAPPDATA").as_deref())
            .or_else(|| cache.as_deref().map(warm_state::fallback_marker));
        crate::launch::warm_check(
            &victory.exe,
            &env,
            &game_dir,
            settings.always_rewarm,
            settings.options.warm_first,
            marker,
            backlog,
        )
    });
    let game_log = detached::log_dir(std::env::var_os("LOCALAPPDATA").as_deref())
        .map(|dir| detached::game_log_path(&dir, unix_now()));
    // 帧生成走上游引擎的 `play`：DLSS 各档直接给倍数（2/4/6）与 DLSS 模式。
    // DLSS 模式以前写死 quality，选「性能」的用户在 play 路径上其实一直是 quality。
    // 8 GB 卡上这一档差得很多（内部渲染 0.67 vs 0.5），改成按设置走。
    // `play` 会用 `--dlss` 覆盖 `VICTORY_DLSS_MODE`，所以档位必须从这条参数走；
    // 只写在环境里（`--set`）会被覆盖成 quality。现在直接按玩家选的档位给。
    let dlss_mode = options.dlss_mode.value();
    let frame_gen = framegen.multiplier().map(|multiplier| (multiplier, dlss_mode));
    Ok(Plan {
        repo: repo.to_path_buf(),
        victory_path,
        victory_exe: victory_exe.map(Path::to_path_buf),
        game_dir,
        env,
        jobs: settings.jobs_limit(),
        game_log,
        warm,
        console: settings.options.console,
        frame_gen,
        fps: settings.options.fps_cap.value(),
        cache_dir: cache,
        skip_warm: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        clean_memory: settings.options.clean_memory,
        backlog,
        engine_left: None,
    })
}

/// 线程池调优（THIN / UNDER / LAND）只属于我们自己那条 `run` 路径。
///
/// 那组数是 4070 SUPER + i7-13700KF（24 线程）上量出来的（世界 19.6 → 23.8 fps），而 16 逻辑核
/// 以上时 `jiangche_core::run::pool_sizes` 会自动升到 12/8/6、24 核以上升到 12/8/8。上游 `play`
/// 路径自己按核数算线程数，套过去没有任何实测依据——等于重演 `PIPELINE_WORKERS` 的错误
/// （把上游线程压到 3 个，实测更慢）。所以走 `play` 时一律不传这三项。
///
/// `typed` 是用户在高级面板里亲手填的键：那是唯一的逃生口，填了就按用户的。
fn drop_play_pools(env: &mut jiangche_core::run::Env, typed: &[String]) {
    const POOLS: [&str; 3] = [
        "VICTORY_THIN_THREADS",
        "VICTORY_UNDER_THREADS",
        "VICTORY_LAND_THREADS",
    ];
    env.retain(|(key, _)| {
        !POOLS.contains(&key.as_str()) || typed.iter().any(|typed| typed == key)
    });
}

/// Seconds since the Unix epoch, for the log file name of one launch.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The one-game guard, unless the user skips it in the advanced panel.
pub fn guard(settings: &Settings, source: &impl ProcessSource) -> Result<(), GuardError> {
    if settings.skip_process_check {
        return Ok(());
    }
    processes::ensure_no_game_running(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::GpuVendor;

    /// 键位文件必须交给引擎自己管：启动器再传一份根目录的 `bindings.ini`，
    /// 会和游戏内 F1 改键写的那份（`$DARNER_HOME\bindings.ini`）分裂，
    /// 玩家改的键位每次启动都被无视（v2.0.4 及以前）。
    #[test]
    fn the_launcher_no_longer_names_a_bindings_file() {
        // 常量仍是旧名（引擎 `renamed::carry_over` 会把 `VICTORY_*` 改成 `DARNER_*`）。
        assert_eq!(crate::options::MNK_BINDINGS, "VICTORY_MNK_BINDINGS");
        // 不再构造这条 override（拼出来是为了不让断言字符串自己命中源码）。
        let needle = format!("{}::{}", "crate::options", "MNK_BINDINGS.to_string()");
        assert!(
            !include_str!("session.rs").contains(&needle),
            "启动器不应再把 bindings.ini 路径递出去"
        );
    }

    /// 升级上来的玩家：根目录那份定制键位要搬进 engine-home，第一次才不会被引擎默认覆盖。
    #[test]
    fn the_old_root_bindings_move_into_the_home_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(root.join("bindings.ini"), b"A = Space, Enter\n").expect("write");
        let mut settings = Settings::default();
        // 未自定义家目录时 `home_path` 返回便携 `engine-home`；这里显式钉住目标目录。
        let home = root.join("engine-home");
        settings.home_dir = home.display().to_string();
        migrate_root_bindings(root, &settings);
        let moved = home.join("bindings.ini");
        assert_eq!(std::fs::read(&moved).expect("moved"), b"A = Space, Enter\n");
        // 第二次：目标已存在，不再覆盖（玩家可能已经改过）。
        std::fs::write(root.join("bindings.ini"), b"A = X\n").expect("write");
        migrate_root_bindings(root, &settings);
        assert_eq!(std::fs::read(&moved).expect("kept"), b"A = Space, Enter\n");
    }

    use crate::profile::Profiles;
    use std::io;

    struct Fake(io::Result<Vec<String>>);

    impl ProcessSource for Fake {
        fn image_names(&self) -> io::Result<Vec<String>> {
            match &self.0 {
                Ok(names) => Ok(names.clone()),
                Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
            }
        }
    }

    fn game_folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("game_scarlett_master.exe"), b"x").expect("write");
        dir
    }

    fn profile() -> Profile {
        Profiles::embedded()
            .expect("profiles")
            .select(crate::host::Host::Windows, GpuVendor::Nvidia)
            .clone()
    }

    #[test]
    fn plan_needs_a_game_folder() {
        let settings = Settings::default();
        assert!(matches!(
            make_plan(&settings, Path::new("."), None, &profile()),
            Err(SessionError::NoGameFolder)
        ));
    }

    #[test]
    fn plan_takes_the_jobs_limit_and_uses_darner_defaults() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: format!("\"{}\"", dir.path().display()),
            jobs: 6,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.jobs, Some(6));
        assert_eq!(plan.game_dir, dir.path());
        // 不论 run 还是 play，都不再注入老 Vice-Tay 4070 节流参数，改用 Darner 满血并行提交。
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_THIN" && v.to_string_lossy() == "1"));
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_RELAY" && v.to_string_lossy() == "2"));
        for legacy in [
            "VICTORY_PIPELINE_WORKERS",
            "VICTORY_D3D12_DRED",
            "VICTORY_CARD_WINDOWS_MB",
            "VICTORY_WAVE_WIDE_ONLY",
        ] {
            assert!(
                !plan.env.iter().any(|(k, _)| k == legacy),
                "旧 Vice-Tay 节流项 {legacy} 不应进入 Darner 启动环境"
            );
        }
    }

    /// A 卡 / Intel（dlss_upscaling=false）：
    /// - 选关闭时干净关闭帧生成，不写 FSR/DLSS/MFG；
    /// - 选 FSR 3 / 自动时正常启用 PC FidelityFX（DARNER_PC_FSR=1 + VICTORY_FSR_FRAMEGEN=1/4），
    ///   且绝不误写 VICTORY_DLSS / VICTORY_FRAMEGEN / VICTORY_MFG_UNLOCKER=1。
    #[test]
    fn amd_card_enables_pc_fsr_framegen_and_keeps_off_clean() {
        let dir = game_folder();
        let amd = Profiles::embedded()
            .expect("profiles")
            .select(crate::host::Host::Windows, GpuVendor::Amd)
            .clone();

        // 1. A 卡选「关闭」：保持纯净原生渲染，不扣插帧显存。
        let off_settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Off,
                resolution: crate::options::Resolution::P1440,
                ..LaunchOptions::default()
            },
            dlss_upscaling: false,
            dlss_framegen: false,
            ..Settings::default()
        };
        let off_plan = make_plan(&off_settings, Path::new("repo"), None, &amd).expect("plan");
        assert!(off_plan.frame_gen.is_none());
        for forbidden in [
            "VICTORY_FSR_FRAMEGEN",
            "DARNER_PC_FSR",
            "VICTORY_FRAMEGEN",
            "VICTORY_TEX_PARK_LESS_MB",
            "VICTORY_DLSS",
        ] {
            assert!(
                !off_plan.env.iter().any(|(k, _)| k == forbidden),
                "A 卡关闭插帧不应包含 {forbidden}"
            );
        }
        assert!(off_plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_1440P" && v.to_string_lossy() == "1"));

        // 2. A 卡选「FSR 3」或「自动」：正常走 PC FidelityFX 帧生成。
        for (fg, pc_fsr4, want_fsr) in [
            (crate::options::FrameGen::Fsr3, false, "1"),
            (crate::options::FrameGen::Auto, false, "1"),
            (crate::options::FrameGen::Fsr3, true, "4"),
        ] {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen: fg,
                    pc_fsr4,
                    resolution: crate::options::Resolution::P1440,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: false,
                dlss_framegen: false,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &amd).expect("plan");
            assert!(plan.frame_gen.is_none(), "{fg:?} 在 A 卡上走 run + PC FidelityFX");
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_FSR_FRAMEGEN" && v.to_string_lossy() == want_fsr),
                "A 卡 {fg:?} 必须设置 VICTORY_FSR_FRAMEGEN={want_fsr}"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v.to_string_lossy() == "1"),
                "A 卡 {fg:?} 必须设置 DARNER_PC_FSR=1"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "DARNER_DLSS_MODE" && v.to_string_lossy() == "quality"),
                "A 卡 {fg:?} 必须设置 DARNER_DLSS_MODE=quality（避免引擎误落成原生 DLAA）"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_NO_PLAY_DEFAULTS" && v.to_string_lossy() == "1"),
                "A 卡 run 路径必须让 warm 跳过 play 默认表，保持缓存指纹一致"
            );
            assert!(
                plan.env.iter().any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "0"),
                "A 卡绝不加载 NVIDIA MFG 解锁器"
            );
            assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_DLSS"));
            assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_FRAMEGEN"));
            assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_1440P" && v.to_string_lossy() == "1"));
            assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_THIN" && v.to_string_lossy() == "1"));
        }
    }

    /// NVIDIA Smooth Motion 与 DLSS 插帧严格互斥：开启 Smooth Motion 时不会下发 DLSS 插帧。
    #[test]
    fn smooth_motion_disables_dlss_framegen_in_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                smooth_motion: true,
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_none(), "开 Smooth Motion 时不能进入 DLSS 插帧 play 路径");
        assert!(!plan.env.iter().any(|(k, _)| k == "VICTORY_FRAMEGEN"));
        assert!(plan.env.iter().any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "0"));
    }

    /// MFG 手动开关（强制开启 / 强制关闭）覆盖自动策略。
    #[test]
    fn mfg_manual_switch_overrides_auto_policy() {
        // 验的是解锁器策略本身，不是显存策略：假装 16 GB 卡，免得跑在 8 GB 开发机上时
        // 4x 先被 `multiplier_fits_card` 降成 2x，用例就测不到 4x 分支。
        let _vram = push_vram_override(16 << 30);
        let dir = game_folder();
        let run_case = |mfg_mode, framegen, dlss_framegen, dlss_mfg| {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen,
                    mfg_mode,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: true,
                dlss_framegen,
                dlss_mfg,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
            plan.env
                .iter()
                .any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "1")
        };
        use crate::options::{FrameGen, MfgMode};
        // 40 系 2x：Auto 关，On 强制开。
        assert!(!run_case(MfgMode::Auto, FrameGen::Dlss, true, false));
        assert!(run_case(MfgMode::On, FrameGen::Dlss, true, false));
        // 40 系 4x / 30 系 2x：Auto 开，Off 强制关。
        assert!(run_case(MfgMode::Auto, FrameGen::Dlss4x, true, false));
        assert!(!run_case(MfgMode::Off, FrameGen::Dlss4x, true, false));
        assert!(run_case(MfgMode::Auto, FrameGen::Dlss, false, false));
        assert!(!run_case(MfgMode::Off, FrameGen::Dlss, false, false));
    }

    /// 上游引擎（play 路径）必须用它自己的默认值：AnyXboxX 的 profile 是给 Vice-Tay 分支
    /// 在 4070 上调的，套过去会把管线线程压到 3 个、强占 512 MB 窗口（实测显存吃满、贴图进不来）。
    #[test]
    fn the_play_path_drops_the_anyxboxx_profile() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let has = |name: &str| plan.env.iter().any(|(k, _)| k == name);
        for key in [
            "VICTORY_PIPELINE_WORKERS",
            "VICTORY_CARD_WINDOWS_MB",
            "VICTORY_WAVE_WIDE_ONLY",
            "VICTORY_THIN_THREADS",
            "VICTORY_LAND_THREADS",
        ] {
            assert!(!has(key), "{key} 不该出现在上游引擎的调用里：{plan:?}");
        }
        // 线程池调优不进 play：上游引擎按核数自己算（实测依据只在 run 路径上）。
        for key in [
            "VICTORY_THIN_THREADS",
            "VICTORY_UNDER_THREADS",
            "VICTORY_LAND_THREADS",
        ] {
            assert!(!has(key), "{key} 不该出现在上游引擎的调用里：{plan:?}");
        }
        // 功能开关仍在。
        assert!(has("VICTORY_FRAMEGEN_X"));
        assert!(has("VICTORY_MFG_UNLOCKER"));
        // 键鼠默认是关的（手柄优先）：要它出现，得在设置里打开。
        assert!(!has("VICTORY_MNK"), "默认不该抢手柄的输入");
    }

    /// MFG Unlocker 只在「靠它才跑得起来」的卡上加载。
    ///
    /// 依据（2026-11-30）：20/30 系不带它时引擎日志是 `DLSS FRAME GEN: NOT ON THIS CARD`，
    /// 一帧不插；带上后同一张 3070 的日志是 `FRAME GEN: DLSS, UNLOCKED BY A MOD`。
    /// 反过来，50 系原生支持 4x/6x，再挂这个第三方 DLL 只是多一个会失败的环节。
    #[test]
    fn only_the_cards_that_need_it_load_the_unlocker() {
        // 同上：验解锁器与显卡代的对应关系，显存假装 16 GB。
        let _vram = push_vram_override(16 << 30);
        let dir = game_folder();
        let case = |framegen, dlss_framegen: bool, dlss_mfg: bool| {
            let settings = Settings {
                game_dir: dir.path().display().to_string(),
                options: LaunchOptions {
                    framegen,
                    ..LaunchOptions::default()
                },
                dlss_upscaling: true,
                dlss_framegen,
                dlss_mfg,
                ..Settings::default()
            };
            let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
            plan.env
                .iter()
                .any(|(k, v)| k == "VICTORY_MFG_UNLOCKER" && v.to_string_lossy() == "1")
        };
        use crate::options::FrameGen;
        // 20/30：2x 也要解锁器。
        assert!(case(FrameGen::Dlss, false, false), "30 系 2x 必须带解锁器");
        assert!(case(FrameGen::Dlss3x, false, false), "30 系 3x 必须带解锁器");
        assert!(case(FrameGen::Dlss4x, false, false), "30 系 4x 必须带解锁器");
        // 40：2x 原生，3x/4x 仍要靠解锁器放开上限。
        assert!(!case(FrameGen::Dlss, true, false), "40 系 2x 不该加载解锁器");
        assert!(case(FrameGen::Dlss3x, true, false), "40 系 3x 仍需要解锁器");
        assert!(case(FrameGen::Dlss4x, true, false), "40 系 4x 仍需要解锁器");
        // 50：原生多帧，一律不加载。
        for framegen in [FrameGen::Dlss, FrameGen::Dlss3x, FrameGen::Dlss4x] {
            assert!(
                !case(framegen, true, true),
                "{framegen:?} 在 50 系上不该加载解锁器"
            );
        }
    }

    /// 不开插帧（走 `run`）时 warm 要跳过 `play` 的默认表：翻译指纹必须与 run 一致，
    /// 否则预热建的管线一条都命中不了（v1.2.0 之前的「预热白做」）。
    #[test]
    fn a_run_start_keeps_play_defaults_out_of_the_warm() {
        let dir = game_folder();
        let run = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Off,
                ..LaunchOptions::default()
            },
            ..Settings::default()
        };
        let plan = make_plan(&run, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            plan.env.iter().any(|(k, v)| k == "VICTORY_NO_PLAY_DEFAULTS" && v.to_string_lossy() == "1"),
            "{plan:?}"
        );
        // 开插帧走 `play`：不加这个开关，让 warm 跟 play 用同一张表（上游 .30.03 的修法）。
        let play = Settings {
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            ..run.clone()
        };
        let plan = make_plan(&play, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            !plan.env.iter().any(|(k, _)| k == "VICTORY_NO_PLAY_DEFAULTS"),
            "{plan:?}"
        );
    }

    /// 带鱼屏（21:9 / 32:9）：
    /// - 默认 `AutoNative`：按原生宽屏输出并透传 `DARNER_NATIVE_WIDE=1` 实现真全屏无黑边不拉伸；
    /// - 选择 `Letterbox16x9`：退回 2560×1440 居中黑边兼容模式。
    #[test]
    fn an_ultrawide_output_keeps_frame_generation_at_1440p() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                resolution: crate::options::Resolution::W5120x1440,
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            dlss_mfg: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_some(), "超宽屏不该再撤掉插帧");
        assert!(
            plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_SIZE"
                && v.to_string_lossy() == "5120x1440"),
            "{plan:?}"
        );
        assert!(
            plan.env
                .iter()
                .any(|(k, v)| k == "DARNER_NATIVE_WIDE" && v.to_string_lossy() == "1"),
            "{plan:?}"
        );

        let mut letterbox = settings.clone();
        letterbox.options.ultrawide_mode = crate::options::UltrawideMode::Letterbox16x9;
        let lb_plan = make_plan(&letterbox, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            lb_plan.env.iter().any(|(k, v)| k == "VICTORY_NATIVE_SIZE"
                && v.to_string_lossy() == "2560x1440"),
            "{lb_plan:?}"
        );

        // 自定义分辨率不该被外部超宽屏逻辑改写 VICTORY_NATIVE_SIZE。
        let mut custom = settings;
        custom.options.resolution = crate::options::Resolution::Custom;
        custom.options.custom_width = 2560;
        custom.options.custom_height = 1080;
        let custom_plan = make_plan(&custom, Path::new("repo"), None, &profile()).expect("plan");
        assert!(
            !custom_plan
                .env
                .iter()
                .any(|(k, _)| k == "VICTORY_NATIVE_SIZE"),
            "{custom_plan:?}"
        );
    }

    /// 包里缺 Streamline（N 卡但没有 sl.interposer.dll）：插帧必须整条撤掉。
    /// 缺了 DLSS 还硬开插帧，就是启动画面 `0x80000003` 的那条路。
    #[test]
    fn a_missing_streamline_turns_frame_generation_off() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss4x,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            dlss_framegen: true,
            streamline_missing: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert!(plan.frame_gen.is_none(), "缺 Streamline 时不该走 play 的插帧路径");
        for key in ["VICTORY_FRAMEGEN", "VICTORY_FSR_FRAMEGEN", "VICTORY_FRAMEGEN_X"] {
            assert!(!plan.env.iter().any(|(k, _)| k == key), "{key} 不该出现：{plan:?}");
        }
    }

    /// 启动器里选的 `play` 参数必须真的进到命令行：帧率上限、DLSS 模式、主机档、DLSS 模型。
    /// 实测依据（2026-11-29）：引擎日志头会把它们回显成
    /// `VICTORY_MENU_FPS=60` / `VICTORY_FRAME_INTERVAL_US=16667` / `console=series-s`。
    #[test]
    fn the_settings_reach_the_play_command() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                fps_cap: crate::options::FpsCap::Sixty,
                console: crate::options::Console::SeriesS,
                dlss_mode: crate::options::DlssMode::Performance,
                dlss_preset: crate::options::DlssPreset::K,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.fps, 60);
        assert_eq!(plan.frame_gen.map(|(n, mode)| (n, mode)), Some((2, "performance")));
        assert_eq!(plan.console, crate::options::Console::SeriesS);
        let preset = plan
            .env
            .iter()
            .find(|(k, _)| k == "VICTORY_DLSS_PRESET")
            .map(|(_, v)| v.to_string_lossy().into_owned());
        assert_eq!(preset.as_deref(), Some("k"));
    }

    /// DLAA 必须从 `--dlss` 走：`play` 会用这条参数覆盖 `VICTORY_DLSS_MODE`，
    /// 只写在环境里会被改回 quality（实测 `play.rs`：`set("VICTORY_DLSS_MODE", dlss)`）。
    #[test]
    fn dlaa_reaches_the_play_command_as_dlaa() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            options: LaunchOptions {
                framegen: crate::options::FrameGen::Dlss,
                dlss_mode: crate::options::DlssMode::Dlaa,
                ..LaunchOptions::default()
            },
            dlss_upscaling: true,
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(plan.frame_gen.map(|(n, mode)| (n, mode)), Some((2, "dlaa")));
    }

    /// 缓存目录必须「设置里写什么就用什么」，且明确传给引擎——
    /// 否则首页显示与实际使用会不一致（之前因此误报「着色器缓存为空」）。
    #[test]
    fn the_cache_dir_follows_the_setting() {
        let dir = game_folder();
        let cache = tempfile::tempdir().expect("cache");
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            cache_dir: cache.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let value = plan
            .env
            .iter()
            .find(|(k, _)| k == crate::options::CACHE_DIR)
            .map(|(_, v)| v.clone());
        assert_eq!(
            value.as_deref(),
            Some(std::ffi::OsStr::new(&cache.path().display().to_string()))
        );
        assert_eq!(settings.cache_path(None).as_deref(), Some(cache.path()));
    }

    /// 便携部署：家目录指到 `engine-home` 时，缓存就在它下面，而不是 `%LOCALAPPDATA%\darner\cache`。
    ///
    /// 引擎的 `default_dir("cache")` 先看 `DARNER_HOME`；启动器以前漏了这一层，界面上显示的
    /// 路径和引擎真正写的地方不是一个，玩家照着界面找缓存会找不到。
    #[test]
    fn a_portable_home_moves_the_cache_under_it() {
        let root = tempfile::tempdir().expect("root");
        let home = root.path().join("engine-home");
        std::fs::create_dir_all(&home).expect("mkdir");
        let settings = Settings {
            home_dir: home.display().to_string(),
            ..Settings::default()
        };
        let cache = settings.cache_path(Some(root.path())).expect("cache path");
        assert_eq!(cache, home.join(crate::cache::CACHE_NAME), "缓存应在家目录下");
    }

    /// 设置里手填的缓存目录仍然最优先，哪怕家目录也设了。
    #[test]
    fn a_typed_cache_dir_still_wins_over_the_home() {
        let root = tempfile::tempdir().expect("root");
        let home = root.path().join("engine-home");
        let typed = root.path().join("my-cache");
        std::fs::create_dir_all(&home).expect("mkdir");
        std::fs::create_dir_all(&typed).expect("mkdir");
        let settings = Settings {
            home_dir: home.display().to_string(),
            cache_dir: typed.display().to_string(),
            ..Settings::default()
        };
        assert_eq!(settings.cache_path(Some(root.path())), Some(typed));
    }

    /// 引擎默认不记「用过的管线」，`warm --used` 就没有依据。启动器必须自己开这本书，
    /// 但用户填了就按用户的。
    #[test]
    fn the_plan_turns_on_the_pipeline_book_unless_the_user_says_otherwise() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let book = |plan: &Plan| {
            plan.env
                .iter()
                .find(|(k, _)| k == crate::options::PIPELINE_BOOK)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(book(&plan).as_deref(), Some("1"));

        let typed = Settings {
            overrides: format!("{}=0", crate::options::PIPELINE_BOOK),
            ..settings
        };
        let plan = make_plan(&typed, Path::new("repo"), None, &profile()).expect("plan");
        assert_eq!(book(&plan).as_deref(), Some("0"), "用户的设置不被覆盖");
    }

    /// 换电脑最容易踩的坑：设置文件里写着别的机器的缓存盘（这台没有 Z:）。
    /// 那块盘不存在就必须回落到本机默认位置，而不是把缓存写到一个用不了的路径。
    #[test]
    fn a_cache_dir_on_a_missing_drive_falls_back_to_the_local_default() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            cache_dir: "Z:////nowhere////cache".to_string(),
            ..Settings::default()
        };
        let path = settings
            .cache_path(None)
            .expect("LOCALAPPDATA 一定有值，回落位置应当给出");
        assert!(!path.starts_with("Z:"), "不该用不存在的盘：{}", path.display());
        assert!(
            path.to_string_lossy().to_lowercase().contains("cache"),
            "应当是本机默认的缓存目录：{}",
            path.display()
        );
    }

    /// 直接盯住「16 核以上」这个前提：24 逻辑核时上游档位确实会给 12/8/6，
    /// 而走 play 之后必须一条不剩；用户在高级面板里手填的那几个要留下来。
    #[test]
    fn the_play_path_drops_the_pools_even_on_a_24_core_machine() {
        let dir = game_folder();
        let nvidia = profile();
        let pools = |env: &jiangche_core::run::Env| {
            ["VICTORY_THIN_THREADS", "VICTORY_UNDER_THREADS", "VICTORY_LAND_THREADS"]
                .iter()
                .map(|key| {
                    env.iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.to_string_lossy().into_owned())
                })
                .collect::<Vec<_>>()
        };

        // 前提：16 核升到 12/8/6、24 核升到 12/8/8——这就是「核多被塞进来」的那条路。
        for (cores, expected) in [(16, ["12", "8", "6"]), (24, ["12", "8", "8"])] {
            let mut env =
                env::build_env_with_cpus(dir.path(), &nvidia, &[], None, cores).expect("env");
            assert_eq!(
                pools(&env),
                expected.map(|v| Some(v.to_string())).to_vec(),
                "{cores} 核时的档位"
            );
            // 走 play：一条不剩。
            drop_play_pools(&mut env, &[]);
            assert_eq!(pools(&env), vec![None, None, None], "{cores} 核时应当全清");
        }

        // 用户手填的放过，没填的仍然清掉。
        let typed = vec!["VICTORY_LAND_THREADS".to_string()];
        let mut env = env::build_env_with_cpus(
            dir.path(),
            &nvidia,
            &[("VICTORY_LAND_THREADS".to_string(), "5".to_string())],
            None,
            24,
        )
        .expect("env");
        drop_play_pools(&mut env, &typed);
        assert_eq!(
            pools(&env),
            vec![None, None, Some("5".into())],
            "用户自己填的值必须留下"
        );
    }

    #[test]
    fn zero_jobs_means_every_core() {
        let settings = Settings {
            jobs: 0,
            ..Settings::default()
        };
        assert_eq!(settings.jobs_limit(), None);
    }

    #[test]
    fn overrides_from_the_panel_reach_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            overrides: "VICTORY_SHADER_OPT=12".to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new("repo"), None, &profile()).expect("plan");
        let value = plan
            .env
            .iter()
            .find(|(k, _)| k == "VICTORY_SHADER_OPT")
            .map(|(_, v)| v.clone());
        assert_eq!(value.as_deref(), Some(std::ffi::OsStr::new("12")));
    }

    #[test]
    fn a_bad_override_refuses_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            overrides: "NOT_A_VICTORY_KEY=1".to_string(),
            ..Settings::default()
        };
        assert!(matches!(
            make_plan(&settings, Path::new("repo"), None, &profile()),
            Err(SessionError::Env(EnvError::Key(1, _)))
        ));
    }

    #[test]
    fn a_typed_xg_library_that_is_missing_refuses_the_plan() {
        let dir = game_folder();
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            xg_dll: "Z:/nowhere/xg_xs.dll".to_string(),
            ..Settings::default()
        };
        assert!(make_plan(&settings, Path::new("repo"), None, &profile()).is_err());
    }

    #[test]
    fn plan_with_prebuilt_victory_exe_computes_warm_state_without_repo() {
        let dir = game_folder();
        std::fs::write(dir.path().join("shaders.rpf"), b"rpf").expect("write");
        let prebuilt_dir = tempfile::tempdir().expect("tempdir");
        let exe = prebuilt_dir.path().join("victory.exe");
        std::fs::write(&exe, b"MZ").expect("write");
        let settings = Settings {
            game_dir: dir.path().display().to_string(),
            ..Settings::default()
        };
        let plan = make_plan(&settings, Path::new(""), Some(&exe), &profile()).expect("plan");
        assert_eq!(plan.victory_exe.as_deref(), Some(exe.as_path()));
        assert!(
            plan.warm.is_some(),
            "warm check should fingerprint the prebuilt victory.exe"
        );
    }

    #[test]
    fn guard_refuses_a_running_game_unless_skipped() {
        let running = Fake(Ok(vec!["victory.exe".to_string()]));
        assert!(guard(&Settings::default(), &running).is_err());
        let skip = Settings {
            skip_process_check: true,
            ..Settings::default()
        };
        assert!(guard(&skip, &running).is_ok());
    }

    #[test]
    fn guard_refuses_when_the_list_cannot_be_read() {
        let broken = Fake(Err(io::Error::other("no tasklist")));
        assert!(matches!(
            guard(&Settings::default(), &broken),
            Err(GuardError::Unknown(_))
        ));
    }
}

//! The launch options of the Play page and the environment each one sets. Every option that
//! reaches VIctory goes through the one table in `env_pairs`, and `ENV_NAMES` lists the variable
//! names it may use: a test checks each of them against VIctory's own sources in this tree, so an
//! option never names a variable nothing reads.
//!
//! Not offered, because the Neptune tree of VIctory has nothing behind them: the Series S console
//! profile. Discord presence stays off (VICTORY_DISCORD=0, set by `anyxboxx run`).

use serde::{Deserialize, Serialize};

use crate::env::Pair;

pub const DISPLAY_MODE: &str = "VICTORY_DISPLAY_MODE";
/// 上游 `play --res 1440` 的输出尺寸。不写就按显示器形状算（32:9 → 5120×1440）。
pub const NATIVE_SIZE: &str = "VICTORY_NATIVE_SIZE";
/// The sizes the title has a display mode for: `VICTORY_DISPLAY_MODE` takes only these.
pub const TITLE_MODES: [(u32, u32); 5] = [
    (1280, 720),
    (1664, 936),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];
/// 标题自己的窗口铺满主显示器、无边框（`VICTORY_FULLSCREEN=1`，引擎 `lifecycle.rs` 里
/// `SetWindowLong(WS_POPUP)` + `SetWindowPos`）。这是唯一的无边框开关：旧版启动器还写过
/// `VICTORY_WINDOW_MODE=borderless`，但引擎从未读过这个名字（exe 里搜不到），已删除。
pub const FULLSCREEN: &str = "VICTORY_FULLSCREEN";
pub const LOG: &str = "VICTORY_LOG";
/// 左上角那行帧率（`VIctory-NVIDIA 17 fps (frame gen 34 fps) ...`）：默认开，写 `0` 关掉。
/// 旧版写的 `VICTORY_OVERLAY`（F10 统计浮层）这套引擎从来没有读过，已换成这条真开关。
pub const FPS_LINE: &str = "VICTORY_FPS_LINE";
/// (接入自 VIctory-NVIDIA) AMD FSR 3 帧生成（插帧）。换帧的 present 由引擎自己接管
/// （日志 `FSR gate: ... framegen=Some("1") gate=true`），不需要再写 `VICTORY_FSR_SWAPCHAIN`。
/// 需要在 Series S 档下运行（无 DLSS 时）。
pub const FSR_FRAMEGEN: &str = "VICTORY_FSR_FRAMEGEN";
/// FSR 插帧的前置条件：提交队列由 `VICTORY_ASYNC_SUBMIT` 打开、relay/late 让 present 提前发出。
pub const ASYNC_SUBMIT: &str = "VICTORY_ASYNC_SUBMIT";
pub const RELAY: &str = "VICTORY_RELAY";
/// NVIDIA DLSS 帧生成（RTX 40/50 系，需要显卡光流加速器）+ DLSS 超分。
pub const DLSS: &str = "VICTORY_DLSS";
/// DLSS 超分的渲染比例档（dlaa / quality / balanced / performance / ultraperformance）。
/// 标题自带的 FSR4 超分在这个主机版本里是坏的，换成 DLSS 是实测最大的一档收益
/// （本机 RTX 3070：4–6 fps → 9.5–10.6 fps）。
pub const DLSS_MODE: &str = "VICTORY_DLSS_MODE";
/// DLSS 模型（default/e/f/j/k/l/m）。
pub const DLSS_PRESET: &str = "VICTORY_DLSS_PRESET";
pub const FRAMEGEN: &str = "VICTORY_FRAMEGEN";
/// 帧生成倍率：2 至 6（RTX 40 只能 2x，RTX 50 可到 6x）。
pub const FRAMEGEN_X: &str = "VICTORY_FRAMEGEN_X";
/// MFG Unlocker（github.com/dashdogy/MFG-Unlocker）：让 RTX 20/30 系（无光流加速器）也用上
/// DLSS 帧生成，并把倍率上限解锁到 5。设 `1` 时上游引擎在启动时加载它。
pub const MFG_UNLOCKER: &str = "VICTORY_MFG_UNLOCKER";

/// 引擎的缓存目录（在 `play` 的 KEPT 白名单里，可用环境变量传）。
pub const CACHE_DIR: &str = "VICTORY_CACHE_DIR";

/// 引擎的「家」目录：存档、键位、MFG 解锁器都在它下面。设成软件自己的文件夹即可整包搬走。
pub const HOME: &str = "VICTORY_HOME";

/// 游戏窗口 / 任务栏图标：`.png` 或 `.ico` 的路径（引擎 `victory-hle/src/modules/icon.rs` 读，
/// 不设就用游戏自带的 logo）。启动器指向软件目录里的 `jiangche.png`。
pub const ICON: &str = "VICTORY_ICON";

/// 跳过「首次启动预热后自我重启」：非交互启动时那一步会卡死。
pub const WARMUP_RESTART: &str = "VICTORY_WARMUP_RESTART";

/// 游戏内修改器 XMenu VI 的 DLL 路径。引擎在游戏主窗口可见后用 `LoadLibraryW` 原生加载，
/// 不修改游戏 exe、不走远程线程注入，并自动在键鼠焦点判定中排除 XMenu 窗口。
pub const XMENU_DLL: &str = "DARNER_XMENU_DLL";

/// 不开光追时的间接光补偿（`VICTORY_AMBIENT`，0.8 = 八成估计；constant:0.3 = 恒定环境光；0 = 关）。
pub const AMBIENT: &str = "VICTORY_AMBIENT";
/// 无光追室内灯光离开视野后的亮度保持比例（`DARNER_AMBIENT_HOLD`，0.6 = 防室内突然变黑，#305）。
pub const AMBIENT_HOLD: &str = "DARNER_AMBIENT_HOLD";
/// 大文件读盘中转缓冲（`DARNER_READ_BOUNCE=1`）：缓解 Win10 / 腾讯 ACE / Vanguard 导致的
/// 着色器数据库读出全 0 → 开机几秒 `0x80000003` 断点闪退。
pub const READ_BOUNCE: &str = "DARNER_READ_BOUNCE";
/// 开帧生成时从显存贴图预算预扣的 MB 数（`DARNER_TEX_PARK_LESS_MB`）：
/// 12 GB+ 默认 2300 MB；8 GB 显存卡自动降至 900 MB，防止显存尚有富余就把贴图提前挤到系统内存。
pub const TEX_PARK_LESS_MB: &str = "DARNER_TEX_PARK_LESS_MB";
/// 预扣的空间一旦被非贴图用途（渲染目标、标题缓冲副本、帧生成）占够，就把它还给贴图
/// （`DARNER_TEX_PARK_LESS_SETTLE=1`）。上游 `play` 路径自己会设；`run` 路径必须由这里下发，
/// 否则预留永久不回收，贴图被长期挤在共享内存里。
pub const TEX_PARK_LESS_SETTLE: &str = "DARNER_TEX_PARK_LESS_SETTLE";
/// 跳过开场动画（`DARNER_SKIP_BINK=1`）：F1 的 SKIP INTRO VIDEOS，只透传不单独做控件。
pub const SKIP_BINK: &str = "DARNER_SKIP_BINK";

/// 8 GB 及以下显存卡开启帧生成时的显存留白上限（9 GiB 边界避免误判 10/12 GB 显卡）。
pub const EIGHT_GB_VRAM_CEIL: u64 = 9 * 1024 * 1024 * 1024;

/// 这块显存能不能用这个倍率的插帧。
///
/// 4x/6x 每个真实帧要额外光流缓冲与前向帧，8 GB 卡上会直接和纹理预算抢同一块显存。
/// 有一份实测（RTX 4060 8 GB，Series S + 1440p + 贴图 high + 6x）：进关卡后先 18.7 秒不出帧
/// （158 个线程合计只用 46 ms CPU，纯 GPU 侧卡住），恢复一阵后 `0x887A0007`
/// （DXGI_ERROR_DEVICE_HUNG）直接掉设备——玩家看到的就是「像 PPT」「等一分半」「有时崩溃」。
///
/// 但也有同样 8 GB 的玩家反馈 6x 一直流畅，所以**这一层只用来提示，不改玩家的选择**：
/// UI 显示提醒、启动时写一行日志，玩家想试就能试，真出问题也有据可查。
pub fn multiplier_fits_card(vram_bytes: u64, framegen: FrameGen) -> bool {
    // 显存未知（探测失败）时一律放行：宁可让玩家自己试，也不要在读不到硬件时阉掉功能。
    if vram_bytes == 0 || vram_bytes > EIGHT_GB_VRAM_CEIL {
        return true;
    }
    !matches!(framegen, FrameGen::Dlss3x | FrameGen::Dlss4x)
}

/// 按显卡显存与帧生成方案计算 `DARNER_TEX_PARK_LESS_MB`：
/// - 未开帧生成：`None`（不扣留白）；
/// - ≤ 8 GB 显卡 + 任意帧生成（DLSS / FSR 3）：`Some("900")`（覆盖上游 2300 MB，防贴图过早停靠内存）；
/// - 10 GB+ 或未知显存 + FSR 3：`Some("2300")`（与 `play` 路径默认 2300 MB 对齐）；
/// - 10 GB+ 或未知显存 + DLSS：`None`（交给 `play` 路径默认 2300 MB）。
/// 按显卡显存与帧生成方案计算 `DARNER_TEX_PARK_LESS_MB`：
/// - 未开帧生成：`None`（不扣留白）；
/// - 任意帧生成：一律 `Some("2300")`，即上游 `play` 路径自己的值。
///
/// 这里曾经对 ≤ 8 GB 的卡写 `900`（v2.0.4 为了压共享显存），但那把贴图过早赶去系统内存：
/// 卡上本该留给贴图的 1.4 GB 被让出来，运行中每取一张都要走 PCIe，玩家体感是持续掉帧。
/// 上游的 2300 是它在 play 路径自己选的平衡点，没有实测证明 900 更好，就不该偏离。
pub fn tex_park_less_mb_for(_vram_bytes: u64, framegen: FrameGen) -> Option<&'static str> {
    match framegen {
        FrameGen::Off => None,
        FrameGen::Auto | FrameGen::Fsr3 | FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x => {
            Some("2300")
        }
    }
}
/// 着色器写进纹理、标题的 CPU 代码随后要读的那些（海面高度图/位移图等），
/// 由引擎把内容回写进标题内存（`VICTORY_TEXTURE_BACK`）。
///
/// **必须开着**：标题的海洋用 256×256 的高度图和位移图算浮力，PC 上这两张图由 compute
/// pass 写、标题的物理在 CPU 上采样；不回写就是「船沉、海面塌下去、游泳失效」
/// （上游 `docs/findings.md` 的 rw1）。引擎默认开（不写等于开），所以这里显式写 `1`，
/// 防止哪一版又把「默认关」抄过来。
pub const TEXTURE_BACK: &str = "VICTORY_TEXTURE_BACK";
/// 物理内存够的机器才给 `VICTORY_CARD_ALL` 的界线（GB）。
///
/// 它给被拒的副本再加一个系统内存侧（和卡上副本一起统计），性能收益来自「更多副本能留在
/// 卡上比较」，但代价是占系统内存。上游测试机 64 GB；我们的用户里一大批 16 GB，那批人已经
/// 在 `0xc000012d` / `0x8007000E` 上出过事，所以按内存分档。
pub const CARD_ALL_RAM_GB: u32 = 24;
/// 给被拒副本再加一个系统内存侧（`VICTORY_CARD_ALL`）。
pub const CARD_ALL: &str = "VICTORY_CARD_ALL";

/// 上游 v2026.11.30.02 只在 `play` 子命令的 SETTINGS 里默认打开的「2026-11-30 基准组」。
///
/// 引擎两条启动路径共用 HLE 与 GPU 层，但默认值不共用：`play` 有一张 SETTINGS 表，`run`
/// 只有环境变量。我们的启动器**不开插帧时走 `run`**，所以这组默认一直没吃到——上游自己记的
/// 实测是同一场景 15.7 fps → 17.4–18.4、卡顿谷 8.8–10 → 12.7–15.7（route2, DLAA，逐帧录制核对）。
///
/// 这里补进环境：`play` 会清掉 `VICTORY_*` 再套自己的表，重复无害；`run` 直接生效。
/// 逐项：`LAZY_COMPARE_MB` 让大副本只比较最近写入的片（卡上每帧少读约 2 GB）；
/// `LAZY_NARROW` 让飞行中的提交也只算这些片；`UAV_FOLD`/`WAIT_SHARE`/`QUIET_WAITS` 合并或
/// 跳过没有写入的等待；`TABLE_SAME` 复用没变的根表；`TEXTURE_SOFT_MB` 给主副本一个 3 GB
/// 的软预算（只放空闲的，从不拒绝新副本）；`CARD_CPU_FILE` 把卡上副本的 CPU 镜像放进缓存
/// 目录的文件里（省常驻内存，`run` 读的就是它）。
///
/// **不含** `VICTORY_CARD_ALL`（见 [`CARD_ALL_RAM_GB`]）与 `VICTORY_UNIFIED_BACK`
/// （上游因「脸和头发被拉成一点」在 .30.02 撤回）。
pub const BENCH_GROUP: &[(&str, &str)] = &[
    ("VICTORY_LAZY_COMPARE_MB", "64"),
    ("VICTORY_LAZY_NARROW", "1"),
    // 不开 UAV_FOLD：Darner 上游实测它在游玩数分钟后触发命令列表关闭失败（0x80070057，#4081），已撤回。
    ("VICTORY_WAIT_SHARE", "1"),
    ("VICTORY_QUIET_WAITS", "1"),
    ("VICTORY_TABLE_SAME", "1"),
    ("VICTORY_TEXTURE_SOFT_MB", "3000"),
    ("VICTORY_CARD_CPU_FILE", "1"),
];

/// Darner 底座 `play` 的 `SETTINGS` 表里、[`BENCH_GROUP`] 之外的其余各条（供 `run` 路径保持一致）。
pub const PLAY_REST: &[(&str, &str)] = &[
    // Darner 核心并行提交与中继管线（play.rs SETTINGS，run 路径同步补齐，彻底释放强卡与 A 卡性能）。
    ("VICTORY_THIN", "1"),
    ("VICTORY_JOIN_PARTS", "8"),
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_MAP_THREADS", "1"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    // Darner 新底座核心：纹理停靠到系统内存（避免 8 GB 爆显存白模）+ 槽位切图前保留旧图（消除闪烁）。
    ("VICTORY_TEX_PARK", "1"),
    ("VICTORY_KEEP_SHOWN", "2"),
    // 感知递交的纹理：一帧里 8 ms 内的纹理 pass 一起做，帮手在每个递交开始时唤醒。
    ("VICTORY_TEXSPK_PASS_MS", "8"),
    ("VICTORY_PASSES_HOT", "1"),
    ("VICTORY_HELPER_PRIORITY", "1"),
    // 着色器写进大的写合并副本留在卡上（上游实测把脸和头发拉成一点的坑不在这一组）。
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
    ("VICTORY_SOFT_VIEWS", "copies"),
    // 纹理池：小纹理不走 4 KiB 池（开着树会闪进闪出），按需求 mip（开着植被闪）。
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_RIPE_BLOCKS", "0"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    // 「拍完再上屏」：列表递交时先把纹理传完，否则流进来的贴图会晚一帧（上游：修 frame-order
    // 与闪烁），新槽位等之前的递交跑完再翻。
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"),
    ("VICTORY_POOL_SMALL", "0"),
    // 描述符堆的同步：表重读、原地同步、细粒度、递交时保护——少任何一条都可能读到旧槽位。
    ("VICTORY_TABLED_REREAD", "1"),
    ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    ("VICTORY_HEAP_SYNC_FIRST", "1"),
    ("VICTORY_SYNC_IN_PLACE", "1"),
    ("VICTORY_SPANS_QUICK", "1"),
    ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
    // 写出的颜色里的 NaN / Inf 变 0：没有它，黑斑会被模糊和时间超分器一帧帧扩散出去。
    ("VICTORY_NAN_SCRUB", "1"),
    // 像素程序保留主机的提前深度测试。
    ("VICTORY_EARLY_DEPTH", "1"),
    // 默认跳过人脸重定位与热浪过程（上游的取值）。
    ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
    // 内存栈：空出来的槽位还回、按预算打包、分配器修剪（都是上游 2026-11-28 之后定的）。
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SAMPLED_EVICT", "0"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    // 上游 Darner v2026.12.02.01 零着色器重译性能 6 件套（N 卡 `play` 与 A 卡 `run` 同步收益）：
    // 省 ~2.3 GB 共享显存 + 原生帧率 +15% + 游戏线程交还系统调度（单帧再省 4.7 ms）。
    // 注：不默认开启 `VICTORY_ALIAS_SHARE=1`——在 Win11 23H2（系统 D3D12 1.602）上首帧即触发
    // 0x887A0001 DXGI_ERROR_INVALID_CALL 掉设备。
    ("VICTORY_PAGE_BUFFERS", "3"),
    ("VICTORY_ASK_JOIN_COST", "1"),
    // `VICTORY_HEAP_TWIN` 不在这里：见常量 `HEAP_TWIN` 的说明。它只在显卡支持
    // GPU upload heap 时才有收益，否则只剩开销，所以交回上游的默认（关）。
    ("VICTORY_CBV_ALIGN", "1"),
    ("VICTORY_WRITE_SITES", "auto"),
    ("VICTORY_TITLE_AFFINITY", "free"),
    // 对齐上游 v2026.12.02.02 `play::SETTINGS`：确保 `run`（关插帧 / AMD FSR）与启动器预编译
    // 和 `play` / F1 预编译使用 100% 相同的着色器缓存键（尤其是 `DARNER_EXACT64`）。
    ("VICTORY_NONCOHERENT_NO_BACK", "1"),
    ("VICTORY_EXACT64", "71883e40620a567a+7168dd781ca7efb9"),
    ("VICTORY_DLSS_WINDOW_HOLD", "1"),
];

/// 这台机器该不该开 `VICTORY_CARD_ALL`（见 [`CARD_ALL_RAM_GB`]）。
pub fn card_all_for(ram_gb: u32) -> bool {
    ram_gb >= CARD_ALL_RAM_GB
}

/// 室内空气散射的上限（`VICTORY_AMBIENT_AIR`）。
pub const AMBIENT_AIR: &str = "VICTORY_AMBIENT_AIR";
/// 用标题自己的相机（`title`）：近平面、视场角与旋转从 resolve 的常量缓冲里取。
pub const AMBIENT_CAMERA: &str = "VICTORY_AMBIENT_CAMERA";
/// 用标题自己的法线（`title`）：曲面用平滑法线，而不是深度叉乘的平面法线。
pub const AMBIENT_NORMALS: &str = "VICTORY_AMBIENT_NORMALS";

/// 预热的时间预算（秒）。引擎到点就收工、写账本，下次接着做——没有它，`victory warm`
/// 会一直算到全部管线做完（本机实测 60671 条 × 12.5 秒/条 ÷ 8 进程 ≈ 26 小时）。
pub const WARM_SECONDS: &str = "VICTORY_WARM_SECONDS";

/// 单次预热的默认预算（秒）：五分钟。`victory warm --used` 自己会断点续传，
/// 没做完的部分下次（或按「立即预热」）接着做，不会从头再来。
pub const WARM_SECONDS_DEFAULT: &str = "300";

/// 「立即预热」按下去时的预算（秒）：一小时。这是用户明确要求的，就让它一次做到底，
/// 而不是又卡在五分钟。
pub const WARM_SECONDS_LONG: &str = "3600";

/// 记下「这一局真的用到了哪些管线」，写进缓存目录的管线账本。
/// 没有它，`warm --used`（只预热用过的管线）无从下手，只能去啃全部 60671 条。
pub const PIPELINE_BOOK: &str = "VICTORY_PIPELINE_BOOK";

/// 全屏 pass 缺管线时的等待上限（引擎默认 10 秒，开设置菜单会因此冻住）。
pub const SCREEN_WAIT_MS: &str = "VICTORY_SCREEN_WAIT_MS";

/// 每帧等缺失管线的上限（引擎默认 500ms，实测会让帧率塌到 2-3 帧）。
pub const PIPELINE_WAIT_MS: &str = "VICTORY_PIPELINE_WAIT_MS";

/// 管线编译线程是否压在最低优先级（`0` 提回普通优先级，编译更快）。
pub const PIPELINE_LOWEST: &str = "VICTORY_PIPELINE_LOWEST";
/// 鼠标键盘（上游引擎 v2026.11.28.03 起）：设 `1` 才启用键位映射（`VICTORY_MNK_BINDINGS`）。
pub const MNK: &str = "VICTORY_MNK";
/// 鼠标键盘的键位文件路径（`bindings.ini`）。
pub const MNK_BINDINGS: &str = "VICTORY_MNK_BINDINGS";
// `VICTORY_MOUSE_CAPTURE` / `VICTORY_MOUSE_WARP` 故意不在这里：引擎的 `mnk` 模块自己
// 就把鼠标锁进窗口并回弹，再开这两条会和它打架（实测视角被反复拉回中心）。
/// Streamline 的 `sl.interposer.dll` 所在目录（`VICTORY_STREAMLINE_DIR`）。
pub const STREAMLINE_DIR: &str = "VICTORY_STREAMLINE_DIR";
/// AMD FidelityFX FSR 3 插帧 DLL 所在目录（`VICTORY_FIDELITYFX_DIR`）。
pub const FIDELITYFX_DIR: &str = "VICTORY_FIDELITYFX_DIR";
/// 串行翻译。引擎（以及 `profiles.toml` 的 windows-nvidia 档）默认 `VICTORY_THIN=1`：
/// 列表调用只记录参数，由我们的线程并行翻译。设 `0` 后在标题线程上顺序翻译，
/// 修「头发三角扇 / 骨骼错位」（并行翻译可能读到上一帧的骨骼缓冲），代价是掉帧。
pub const THIN: &str = "VICTORY_THIN";
/// 纹理即时复制。引擎默认 `1`：宿主的纹理副本在首次使用时才建立。设 `0` 后在标题
/// 创建纹理时就复制，修角色脸部「彩虹噪点」（烘焙皮肤延迟复制时第一眼读到占位数据），
/// 代价是掉帧与显存占用上升。
pub const LAZY_TEXTURES: &str = "VICTORY_LAZY_TEXTURES";
/// 纹理预算占显存的百分比（`victory-gpu` 的贴图队列按它开）。越高贴图越全，过高会把显存打满。
pub const TEXTURE_ROOM: &str = "VICTORY_TEXTURE_ROOM_PERCENT";
/// 新底座的采样纹理优先驻留（在显存里打标记、定期读回）。见 [`EngineFeatures`]。
pub const SAMPLED_MARKS: &str = "VICTORY_SAMPLED_MARKS";
/// 图形堆的「双胞胎」（`VICTORY_HEAP_TWIN=1`，上游实验项，默认关）。
///
/// 开启后标题的图形堆被改成「内核监视每一笔写入」的私有内存，再在显存里建一份同尺寸副本，
/// GPU 读写副本、CPU 只在提交前把改动的 4 KiB 页拷上去。作者实测（RTX 5080 / i9-13900K）
/// 一帧 71 ms 变 59 ms；不开时那块堆每 10 秒在游戏线程上约 87,000 次写缺页。
///
/// **代价是副本根本建不出来时仍然收全款**：引擎需要一个 GPU upload heap（可被 CPU 映射的显存），
/// 它要求 **Windows 11 24H2（build 26100）及以上 + Resizable BAR 开启**。
/// 两者缺一，引擎打一行
/// `no twin of the title's graphics heap ... why="the driver has no GPU upload heaps"`，
/// 副本不建，但图形堆**已经**换成受内核监视的私有内存（约 185 MB）——
/// 收益归零，写缺页的开销全留下。8 GB 卡（RTX 4060 / 5060，BIOS 默认不开 ReBAR）上正是这个组合，
/// 症状「偶尔一顿、过一会儿又好了」对得上写监视随每帧写入量波动。
///
/// 所以默认关，由 [`heap_twin_ok`] 判断够不够格，玩家也可以在「进阶与排错」里手动开。
pub const HEAP_TWIN: &str = "VICTORY_HEAP_TWIN";

/// 这台机器够不够格开 [`HEAP_TWIN`]：Windows build ≥ 26100（24H2）**且**真的查到了 GPU upload heap。
///
/// `heap` 是 [`crate::host::gpu_upload_heap_supported`] 的结果：`Ok(true)` 才是真的能用，
/// `Ok(false)` 是「系统版本够但这张卡/BIOS 没给」，`Err` 是没法回答。
/// 光看 Windows 版本会误判——24H2 + BIOS 里 ReBAR 关着，或者显卡本身不支持 ReBAR，
/// 这两种都会被版本判断放过去，然后在游戏里白付写缺页的开销。
pub fn heap_twin_ok(windows_build: Option<u32>, heap: Result<bool, String>) -> bool {
    windows_build.is_some_and(|b| b >= WIN_11_24H2_BUILD) && heap.as_ref().is_ok_and(|&ok| ok)
}

/// Windows 11 24H2：GPU upload heap 的最低版本，与引擎 `resource::SHARE_FROM_BUILD` 一致。
pub const WIN_11_24H2_BUILD: u32 = 26_100;

/// 每帧纹理上传的时间预算（ms）。新底座默认 24；旧底座 16，8 GB 卡上更快。
pub const TEXTURE_STAGE_MS: &str = "VICTORY_TEXTURE_STAGE_MS";
/// 纹理「追帧」拷贝：新底座默认开；旧底座关，8 GB 卡上更快。
pub const TEXTURE_CATCHUP: &str = "VICTORY_TEXTURE_CATCHUP";
/// 合成阶段的锐化（Darner 原生 NIS，0.0–1.0）。0 = 关，引擎原样。
pub const SHARPEN: &str = "VICTORY_SHARPEN";
/// Darner 贴图分辨率挡位（`DARNER_TEXTURE_QUALITY`，由引擎自动从 `VICTORY_` 映射）。
/// 不触发着色器重译。
pub const TEXTURE_DETAIL: &str = "VICTORY_TEXTURE_QUALITY";
/// Darner 瞬态渲染目标物理页显存复用（`DARNER_ALIAS_TARGETS=2` 严格模式）。
/// 不触发着色器重译；默认关，由用户自选。
pub const ALIAS_TARGETS: &str = "VICTORY_ALIAS_TARGETS";
/// 不开光追时跳过无用的 `XboxBvhBuilder` 构建/拷贝/校验调用（`DARNER_BVH_STUB=1`，Foxhound PR #418）。
/// 不触发着色器重译；开启光追时自动失效；默认开启（纯收益）。
pub const BVH_STUB: &str = "VICTORY_BVH_STUB";
/// 不开光追时让射线遍历直接 miss（`DARNER_BVH_MISS=1`，与 Darner `play::SETTINGS` 对齐）。
/// 配合 `BVH_STUB=1` 必须开启，否则 A 卡 / `run` 路径上的光追着色器会对空 BVH 跑满软件遍历循环导致剧烈卡顿与植被发紫。
pub const BVH_MISS: &str = "VICTORY_BVH_MISS";
/// `warm --used` 同步写入 `host-pipelines.bin`（跨路径共享，避免 AMD 驱动缓存驱逐导致反复重编）。
pub const WARM_SHARED: &str = "DARNER_WARM_SHARED";
/// Darner Series X 真 1440p 渲染路径（不传则 Series X 默认按 4K 内部分辨率跑）。
pub const NATIVE_1440P: &str = "VICTORY_NATIVE_1440P";
/// Darner Series X 1080p 内渲染路径（不开 DLSS 时从 1080p 渲染，大幅减轻显卡负担）。
pub const RENDER_1080P: &str = "VICTORY_RENDER_1080P";
/// 帧间隔上限（微秒），让 `run` 与 `play` 路径同样支持锁 30/60 帧。
pub const FRAME_INTERVAL_US: &str = "VICTORY_FRAME_INTERVAL_US";
/// Darner 输入设备提示（`DARNER_CONTROLS`：自动 / keyboard / gamepad / dualsense）。
pub const CONTROLS: &str = "VICTORY_CONTROLS";
/// Darner 载具视角自动回正（`DARNER_VEHICLE_AUTO_CENTER=1`）。
pub const VEHICLE_AUTO_CENTER: &str = "VICTORY_VEHICLE_AUTO_CENTER";
/// Darner 地图/菜单键盘移动速度（`DARNER_KEY_STICK_MENU`：0.25 / 0.5 / 0.75 / 1）。
pub const KEY_STICK_MENU: &str = "VICTORY_KEY_STICK_MENU";
/// Darner 启动游戏自动切换英文输入法（`DARNER_IME_ENGLISH=1`，防止按键弹出中文候选框）。
pub const IME_ENGLISH: &str = "VICTORY_IME_ENGLISH";
/// Darner 低提交内存自动清理防崩安全阀（`DARNER_AUTO_FLUSH`，默认开，写 `0` 关闭）。
pub const AUTO_FLUSH: &str = "VICTORY_AUTO_FLUSH";
/// Every variable an option may set (the preset's own are in `Preset::overrides`); the tests
/// check them against VIctory's sources.
#[cfg(test)]
pub const ENV_NAMES: [&str; 31] = [
    DISPLAY_MODE,
    FULLSCREEN,
    LOG,
    FPS_LINE,
    FSR_FRAMEGEN,
    ASYNC_SUBMIT,
    RELAY,
    DLSS,
    DLSS_MODE,
    FRAMEGEN,
    FRAMEGEN_X,
    STREAMLINE_DIR,
    THIN,
    LAZY_TEXTURES,
    SAMPLED_MARKS,
    TEXTURE_STAGE_MS,
    TEXTURE_CATCHUP,
    ICON,
    SHARPEN,
    TEXTURE_DETAIL,
    ALIAS_TARGETS,
    BVH_STUB,
    BVH_MISS,
    NATIVE_1440P,
    RENDER_1080P,
    FRAME_INTERVAL_US,
    CONTROLS,
    VEHICLE_AUTO_CENTER,
    KEY_STICK_MENU,
    IME_ENGLISH,
    AUTO_FLUSH,
];

/// VIctory accepts a display size inside these bounds and falls back to 4K outside them.
const WIDTH_RANGE: (u32, u32) = (640, 7680);
const HEIGHT_RANGE: (u32, u32) = (360, 4320);

/// The "8 GB card" preset: VIctory's own reserves on the card cut down so that the card stays
/// under the budget Windows gives the game. With the Windows + NVIDIA profile (1536 MB of draw-data
/// windows, 1536 MB of buffer copies, sized for 12 to 16 GB cards) an RTX 5060 8 GB stood at
/// 8,010 MB in use against a 6,823 MB budget: Windows moved the rest into the PC's memory (6,096 MB
/// of shared memory in use, 1,970 MB of RAM left free) and the texture queue was refused for good.
/// The windows and buffer values are the ones measured on that card at a 5.8 fps median in the
/// world (2026-11-26, Series X, 1080p display mode, Neptune base; Vice-Tay reads no list pool variable).
/// `VICTORY_TEXTURE_MAX_SIZE=1024` keeps the levels of the title's textures over 1024 texels off the
/// card (`victory-gpu` `tiles::max_size`; three quarters of a texture for each level cut), so the
/// texture queue has room for every texture instead of being refused. It works through the
/// `VICTORY_LEVELS_ON_DEMAND=1` of the Neptune profile (Vice-Tay's tuned set does not set it, and
/// it no longer reads `VICTORY_TEXTURE_MAX_SIZE`: see `UNREAD_BY_VICE_TAY` in the tests).
pub const LOW_VRAM: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "512"),
    ("VICTORY_CARD_BUFFERS_MB", "512"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "85"),
];

/// The "12 GB card" preset: Fast's speed with headroom. The profile's reserves (1536 MB of windows
/// and of buffer copies) were sized on 12 to 16 GB cards and measured on a 16 GB one; here they
/// are 1024 MB each, so the texture queue keeps room on a 12 GB card. Not measured on a 12 GB
/// card yet. (不再写 `VICTORY_TEXTURE_MAX_SIZE`：这套引擎没有读它的地方。)
pub const MID_VRAM: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "1024"),
    ("VICTORY_CARD_BUFFERS_MB", "1024"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "80"),
];

/// 「自动（按显卡）」落地用的四档：显存越大，卡上缓冲与纹理预算越高。
///
/// 8 GB 档是本机（RTX 3070 8 GB / i5-12490F）实测出来的：卡上缓冲 640 MB、直映射窗口
/// 512 MB、目标 512 MB、纹理预算 60%，实测显存 5.6–5.9 / 8.0 GB，画面清晰不糊。
/// 12/16 GB 档按同样的比例往上放，让强卡真正吃到自己的显存。
/// 「自动（按显卡）」落地用的四档。
///
/// 只定**纹理预算**这一项：卡上缓冲与直映射窗口交给引擎自己按显存预算算
/// （`shadow.rs`：≤12 GiB 的卡 16/512 MiB，16 GB 4/2048，≥20 GiB 1/8192；
/// 窗口默认 0 = 不映射）。实测把窗口强行设成 512 MB 会白占显存，
/// 在 8 GB 卡 + 4 倍帧生成下正好把纹理挤出去（日志 7217 MB 占用、只剩 551 MB）。
pub const SAFE_6GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "50")];

/// 8 GB 档：配合 Darner `TEX_PARK=1`，不再强行压到 72%，沿用引擎 80% 预算（溢出的贴图由 TEX_PARK 停靠到系统内存）。
pub const SAFE_8GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "80")];

/// 10-12 GB 档：纹理 80%。
///
/// 90% 在 4070 Ti 12 GB 上实测：不开插帧也会稳步涨到 12 GB 顶满，约 3 分钟后设备移除；
/// 80% 留出 2.4 GB 给渲染目标 / 卡上缓冲 / 纹理副本，和引擎给插帧留的量一致。
pub const SAFE_12GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "80")];

/// 16 GB 以上：放开到 92%。
pub const SAFE_16GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "92")];

/// (接入自 Neptune 基座的实测调优) 8 GB 显存档，与上面 `LOW_VRAM` 的区别是**不砍纹理锐度**。
///
/// 依据（2026-11-27/28 在 i5-12490F + RTX 3070 8 GB / 16 GB 上逐项实测）：
/// - 8 GB 卡出问题的不是纹理太大，而是卡上缓冲与直映射窗口开得太大（profile 给的是
///   1536 + 1536，那是 12–16 GB 卡的值）：640 缓冲 + 512 窗口 + 512 目标 + 92% 纹理预算，
///   实测能贴满且不触发驱逐；把纹理砍到 1024 反而让画面糊（背景先被拒 → 黑洞）。
/// - `F16_NEAREST` 修正 16 位浮点舍入：实测修好主角发丝。
/// - `NAN_GUARD` 把导出的 NaN 归 0、无穷归 ±65504：实测修好大部分 NPC 的头发卡。
/// - `PIPELINE_WAIT_MS` 2500 → 100：实测稳定段 9 → 10 帧，组内零离散。
/// - `BAKE_TEXTURES_MS` 作者脚本给 2000 不够，源码注释写明不够时「头部发黑、手上一片噪点」。
pub const TUNED_8GB: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "512"),
    ("VICTORY_CARD_BUFFERS_MB", "640"),
    ("VICTORY_CARD_ROOM_FOR_TARGETS_MB", "512"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "92"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    // F16_NEAREST 与 NAN_GUARD 已移除：本机 RTX 3070 实测会让画面全黑（3495 draws 却全黑），
    // 属于负优化，不能留在预设里。
    ("VICTORY_D3D12_BACKGROUND", "1"),
    ("VICTORY_PIPELINE_WAIT_MS", "100"),
    ("VICTORY_BAKE_TEXTURES_MS", "10000"),
    ("VICTORY_EARLY_TEXTURES_MS", "40"),
];

/// DLSS / FSR 超分的档位，与引擎 F1 的 `DARNER_MENU_DLSS` 一一对应（6 档）。
///
/// 以前这里是 `dlss_super` + `dlss_mode_quality` + `dlss_dlaa` 三个 bool 拼出来的，
/// 只能表达「质量 / 性能 / DLAA / 关」四档，F1 里能选的「平衡」和「超级性能」根本没有入口，
/// 结果就是玩家在 F1 里选了、画质也按 F1 走，但启动器里改不到（2026-12-04 反馈）。
/// 超分辨率引擎选择（与 larp `settings.ini` 的 `upscaler` 双向同步）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscalerKind {
    /// 自动：NVIDIA 显卡走 DLSS，AMD / Intel 显卡走 AMD FSR 3.1/4。
    #[default]
    Auto,
    /// NVIDIA DLSS 超分（仅 NVIDIA 显卡）。
    Dlss,
    /// AMD FSR 超分（FSR 3.1 / RX 9000 FSR 4，A/I/N 全卡通用）。
    Fsr,
    /// Intel XeSS 2.0 超分（XMX / DP4a，Intel Arc / AMD / NVIDIA 全卡通用）。
    Xess,
    /// 关闭外部超分（使用游戏原生渲染）。
    Off,
}

impl UpscalerKind {
    pub const ALL: [UpscalerKind; 5] = [
        UpscalerKind::Auto,
        UpscalerKind::Dlss,
        UpscalerKind::Fsr,
        UpscalerKind::Xess,
        UpscalerKind::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UpscalerKind::Auto => "自动 (按显卡)",
            UpscalerKind::Dlss => "NVIDIA DLSS",
            UpscalerKind::Fsr => "AMD FSR (3.1/4)",
            UpscalerKind::Xess => "Intel XeSS 2.0",
            UpscalerKind::Off => "关闭 (原生)",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            UpscalerKind::Auto => "auto",
            UpscalerKind::Dlss => "dlss",
            UpscalerKind::Fsr => "fsr",
            UpscalerKind::Xess => "xess",
            UpscalerKind::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssMode {
    /// 不做超分，内渲染 = 输出（引擎 `DARNER_MENU_DLSS=off`）。
    Off,
    /// DLAA：原生分辨率 + 抗锯齿（`dlaa`）。
    Dlaa,
    /// 质量：内渲染 67%（`quality`）。实测最清楚的一档，默认。
    #[default]
    Quality,
    /// 平衡：内渲染 58%（`balanced`）。
    Balanced,
    /// 性能：内渲染 50%（`performance`）。
    Performance,
    /// 超级性能：内渲染 33%（`ultraperformance`）。
    UltraPerformance,
}

impl DlssMode {
    pub const ALL: [DlssMode; 6] = [
        DlssMode::Off,
        DlssMode::Dlaa,
        DlssMode::Quality,
        DlssMode::Balanced,
        DlssMode::Performance,
        DlssMode::UltraPerformance,
    ];

    /// 引擎 `DARNER_MENU_DLSS` / `VICTORY_DLSS_MODE` 的取值。
    pub fn value(self) -> &'static str {
        match self {
            DlssMode::Off => "off",
            DlssMode::Dlaa => "dlaa",
            DlssMode::Quality => "quality",
            DlssMode::Balanced => "balanced",
            DlssMode::Performance => "performance",
            DlssMode::UltraPerformance => "ultraperformance",
        }
    }

    /// 界面上的中文名与内渲染比例说明。
    pub fn label(self) -> &'static str {
        match self {
            DlssMode::Off => "关闭（原生渲染）",
            DlssMode::Dlaa => "DLAA · 原生 100%（实验）",
            DlssMode::Quality => "质量 · 内部 67%",
            DlssMode::Balanced => "平衡 · 内部 58%",
            DlssMode::Performance => "性能 · 内部 50%",
            DlssMode::UltraPerformance => "超级性能 · 内部 33%",
        }
    }

    /// 是否会真的做超分（关 = 不做，但 DLAA 也算「开着 DLSS」）。
    pub fn is_on(self) -> bool {
        self != DlssMode::Off
    }

    /// 从旧设置文件的两个 bool 还原（`dlss_super=false` → 关；`dlaa` → DLAA；
    /// `quality` → 质量；否则性能）。迁移用。
    pub fn from_legacy(super_on: bool, quality: bool, dlaa: bool) -> Self {
        if dlaa {
            DlssMode::Dlaa
        } else if !super_on {
            DlssMode::Off
        } else if quality {
            DlssMode::Quality
        } else {
            DlssMode::Performance
        }
    }
}

/// 旧设置文件里没有 `dlss_mode_quality` 时按「开」补齐（质量档是实测更清楚的一档）。
fn default_true() -> bool {
    true
}

/// NVIDIA Reflex 低延迟（`DARNER_REFLEX`）。
///
/// 引擎 `apps/darner/src/play.rs` 的 `saved("DARNER_REFLEX")` 只认三个值：
/// `""`/`off` → 关、`on` → 开、`boost` → 加速。**不开帧生成也能用**，这是它和
/// 帧生成的 Reflex 选项的区别（后者跟着插帧走）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflexMode {
    /// 关（`""`）。
    #[default]
    Off,
    /// 开（`on`）：只降延迟，不影响帧数。
    On,
    /// Boost（`boost`）：额外占用一点 GPU 提升频率爬升，帧数可能略升。
    Boost,
}

impl ReflexMode {
    pub const ALL: [ReflexMode; 3] = [ReflexMode::Off, ReflexMode::On, ReflexMode::Boost];

    /// 引擎 `DARNER_REFLEX` 的取值。
    pub fn value(self) -> &'static str {
        match self {
            ReflexMode::Off => "",
            ReflexMode::On => "on",
            ReflexMode::Boost => "boost",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ReflexMode::Off => "关闭",
            ReflexMode::On => "开启（降延迟，不影响帧数）",
            ReflexMode::Boost => "Boost（额外提频，帧数可能略升）",
        }
    }

    /// 从 F1 文件里的字符串还原；认不出的值按关处理（与引擎 `parse` 一致）。
    pub fn from_value(v: &str) -> Self {
        match v.trim() {
            "on" => ReflexMode::On,
            "boost" => ReflexMode::Boost,
            _ => ReflexMode::Off,
        }
    }
}

/// Texture LOD Bias（`DARNER_MIP_BIAS`）：给游戏自己创建的采样器额外加的 LOD 偏移。
///
/// 引擎底层接受 `-16.0 ~ +16.0` 的任意浮点（`mip_bias::parse` 会 clamp），
/// 但产品面就是 F1 菜单里那 20 档：3 个特殊档 + 17 个数值档（-3.00 起、步进 0.25、到 +1.00）。
/// 负值更锐利（可能闪烁），正值更柔和（可能糊）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MipBias {
    /// 关：用游戏自己的 bias（`""`）。
    #[default]
    Off,
    /// 自动（`auto`）：DLSS 开启时 log2(渲染/显示) - 1，否则 0。NVIDIA 推荐。
    Auto,
    /// 自动柔和（`auto-soft`）：比 auto 再柔一档，DLSS 开启时 log2(渲染/显示)。
    AutoSoft,
    /// 固定偏移，值是 `-3.00 ~ +1.00` 的 0.25 步进。
    Offset(MipBiasStep),
}

/// [`MipBias::Offset`] 的 17 个固定档位（-3.00 … +1.00，步进 0.25）。
///
/// 单独拆出来的原因：`f32` 不能直接做 `Eq`/`Serialize` 的枚举键，用一个整数下标最省事，
/// 同时保证「20 档」这个产品面在类型上是封闭的——不会有人在 UI 里手搓一个引擎没有的值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MipBiasStep {
    #[default]
    #[serde(rename = "m3_00")]
    M3_00,
    #[serde(rename = "m2_75")]
    M2_75,
    #[serde(rename = "m2_50")]
    M2_50,
    #[serde(rename = "m2_25")]
    M2_25,
    #[serde(rename = "m2_00")]
    M2_00,
    #[serde(rename = "m1_75")]
    M1_75,
    #[serde(rename = "m1_50")]
    M1_50,
    #[serde(rename = "m1_25")]
    M1_25,
    #[serde(rename = "m1_00")]
    M1_00,
    #[serde(rename = "m0_75")]
    M0_75,
    #[serde(rename = "m0_50")]
    M0_50,
    #[serde(rename = "m0_25")]
    M0_25,
    #[serde(rename = "0")]
    Zero,
    #[serde(rename = "p0_25")]
    P0_25,
    #[serde(rename = "p0_50")]
    P0_50,
    #[serde(rename = "p0_75")]
    P0_75,
    #[serde(rename = "p1_00")]
    P1_00,
}

impl MipBiasStep {
    pub const ALL: [MipBiasStep; 17] = [
        MipBiasStep::M3_00,
        MipBiasStep::M2_75,
        MipBiasStep::M2_50,
        MipBiasStep::M2_25,
        MipBiasStep::M2_00,
        MipBiasStep::M1_75,
        MipBiasStep::M1_50,
        MipBiasStep::M1_25,
        MipBiasStep::M1_00,
        MipBiasStep::M0_75,
        MipBiasStep::M0_50,
        MipBiasStep::M0_25,
        MipBiasStep::Zero,
        MipBiasStep::P0_25,
        MipBiasStep::P0_50,
        MipBiasStep::P0_75,
        MipBiasStep::P1_00,
    ];

    /// 引擎 `DARNER_MIP_BIAS` 的取值（`-3`、`-2.75` … `1`，与 F1 菜单逐字一致）。
    pub fn value(self) -> &'static str {
        match self {
            MipBiasStep::M3_00 => "-3",
            MipBiasStep::M2_75 => "-2.75",
            MipBiasStep::M2_50 => "-2.5",
            MipBiasStep::M2_25 => "-2.25",
            MipBiasStep::M2_00 => "-2",
            MipBiasStep::M1_75 => "-1.75",
            MipBiasStep::M1_50 => "-1.5",
            MipBiasStep::M1_25 => "-1.25",
            MipBiasStep::M1_00 => "-1",
            MipBiasStep::M0_75 => "-0.75",
            MipBiasStep::M0_50 => "-0.5",
            MipBiasStep::M0_25 => "-0.25",
            MipBiasStep::Zero => "0",
            MipBiasStep::P0_25 => "0.25",
            MipBiasStep::P0_50 => "0.5",
            MipBiasStep::P0_75 => "0.75",
            MipBiasStep::P1_00 => "1",
        }
    }

    /// 界面文案：带符号的两位小数，和 F1 菜单显示的一致。
    pub fn label(self) -> &'static str {
        match self {
            MipBiasStep::M3_00 => "-3.00",
            MipBiasStep::M2_75 => "-2.75",
            MipBiasStep::M2_50 => "-2.50",
            MipBiasStep::M2_25 => "-2.25",
            MipBiasStep::M2_00 => "-2.00",
            MipBiasStep::M1_75 => "-1.75",
            MipBiasStep::M1_50 => "-1.50",
            MipBiasStep::M1_25 => "-1.25",
            MipBiasStep::M1_00 => "-1.00",
            MipBiasStep::M0_75 => "-0.75",
            MipBiasStep::M0_50 => "-0.50",
            MipBiasStep::M0_25 => "-0.25",
            MipBiasStep::Zero => "0.00",
            MipBiasStep::P0_25 => "+0.25",
            MipBiasStep::P0_50 => "+0.50",
            MipBiasStep::P0_75 => "+0.75",
            MipBiasStep::P1_00 => "+1.00",
        }
    }

    /// 从引擎写的字符串还原（认不出返回 `None`，交给调用方保留原值）。
    pub fn from_value(v: &str) -> Option<Self> {
        let v = v.trim();
        if v.is_empty() {
            return None;
        }
        // 引擎写的是 `-3` / `-2.75` / `0` / `1` 这种最简形式；也容忍玩家手改成 `+1.00`。
        let parsed: f32 = v.strip_prefix('+').unwrap_or(v).parse().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        MipBiasStep::ALL
            .into_iter()
            .find(|s| {
                let want: f32 = s.value().parse().unwrap_or(f32::NAN);
                (want - parsed).abs() < 0.001
            })
    }
}

impl MipBias {
    pub const ALL: [MipBias; 3] = [MipBias::Off, MipBias::Auto, MipBias::AutoSoft];

    /// 引擎 `DARNER_MIP_BIAS` 的取值。
    pub fn value(self) -> &'static str {
        match self {
            MipBias::Off => "",
            MipBias::Auto => "auto",
            MipBias::AutoSoft => "auto-soft",
            MipBias::Offset(step) => step.value(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MipBias::Off => "关闭（用游戏自己的 bias）",
            MipBias::Auto => "自动 · DLSS 推荐值",
            MipBias::AutoSoft => "自动柔和 · 再柔一档",
            MipBias::Offset(step) => step.label(),
        }
    }

    /// 当前是不是「自动」类（不是就说明是关闭或固定偏移）。
    pub fn is_auto(self) -> bool {
        matches!(self, MipBias::Auto | MipBias::AutoSoft)
    }

    pub fn from_value(v: &str) -> Self {
        match v.trim() {
            "" => MipBias::Off,
            v if v.eq_ignore_ascii_case("auto") => MipBias::Auto,
            v if v.eq_ignore_ascii_case("auto-soft") => MipBias::AutoSoft,
            v => MipBiasStep::from_value(v).map_or(MipBias::Off, MipBias::Offset),
        }
    }
}

/// 界面语言（`DARNER_MENU_LANGUAGE`）：`auto` 跟随系统，其余是 locale 标签。
///
/// 引擎 `darner_core::i18n` 的可用语言来自 `locales/` 目录，当前只有 `en` 与 `zh-CN`。
/// 这里如实只列这两种——UI 里塞一个引擎没有的标签，玩家选了会被静默回退到系统语言，
/// 反而更像 bug。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    /// 跟随系统（`auto`）。
    #[default]
    Auto,
    /// 简体中文（`zh-CN`）。
    ZhCn,
    /// English（`en`）。
    En,
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 3] = [UiLanguage::Auto, UiLanguage::ZhCn, UiLanguage::En];

    /// 引擎 `DARNER_MENU_LANGUAGE` 的取值。
    pub fn value(self) -> &'static str {
        match self {
            UiLanguage::Auto => "auto",
            UiLanguage::ZhCn => "zh-CN",
            UiLanguage::En => "en",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UiLanguage::Auto => "跟随系统",
            UiLanguage::ZhCn => "简体中文",
            UiLanguage::En => "English",
        }
    }

    pub fn from_value(v: &str) -> Self {
        let v = v.trim();
        if v.eq_ignore_ascii_case("zh-CN") || v.eq_ignore_ascii_case("zh_cn") || v == "zh" {
            UiLanguage::ZhCn
        } else if v.eq_ignore_ascii_case("en") {
            UiLanguage::En
        } else {
            UiLanguage::Auto
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// 按显卡显存自动落地（默认）：6 / 8 / 12 / 16 GB 四档。
    #[default]
    Auto,
    Fast,
    Quality,
    /// For cards with 8 GB of video memory or less.
    LowVram,
    /// For cards with 12 GB of video memory.
    MidVram,
    /// (Neptune 实测调优) 8 GB 显存 + 画质修正，不砍纹理锐度。
    Tuned,
    /// 「自动」落地后的四档。
    Safe6,
    Safe8,
    Safe12,
    Safe16,
}

impl Preset {
    /// 界面上给的预设：自动 / 速度 / 画质 / 实测调优。`LowVram` 与 `MidVram` 是旧的
    /// 手选档（12 GB 卡的人选「8 GB 显存」会掉帧，选「12 GB 显存」会把卡顶满），
    /// 不再摆在界面上；老设置里存着的话仍然按原样工作，并临时显示成一个可改的档。
    pub const CHOICES: [Preset; 4] = [Preset::Auto, Preset::Fast, Preset::Quality, Preset::Tuned];

    pub const ALL: [Preset; 6] = [
        Preset::Auto,
        Preset::Fast,
        Preset::Quality,
        Preset::Tuned,
        Preset::MidVram,
        Preset::LowVram,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Auto => "自动（按显卡）",
            Preset::Fast => "速度优先",
            Preset::Quality => "画质优先",
            Preset::Tuned => "实测调优 · 8 GB",
            Preset::LowVram => "8 GB 显存",
            Preset::MidVram => "12 GB 显存",
            Preset::Safe6 => "自动 · 6 GB",
            Preset::Safe8 => "自动 · 8 GB",
            Preset::Safe12 => "自动 · 12 GB",
            Preset::Safe16 => "自动 · 16 GB+",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Preset::Auto => {
                "按显卡显存自动选档：<7 GB 纹理 50%、8 GB 86%、10-12 GB 90%、16 GB+ 92%。\
                 卡上缓冲与直映射窗口不改，交给引擎按显存自己算（≤12 GB 的卡 512 MB、窗口默认不映射），\
                 这样换到更好的显卡不用手动调，也不会白占显存。"
            }
            Preset::Fast => "经过实测，目前帧率最高的预设。",
            Preset::Quality => {
                "优先保证画质，每帧重新读取窗口和缓冲区。实测约 7–9 FPS，速度优先预设约为 14–17 FPS。"
            }
            Preset::Tuned => {
                "来自 Neptune 基座的逐项实测（i5-12490F + RTX 3070 8 GB）：卡上缓冲 640 MB、\
                 直映射窗口 512 MB、纹理预算 92%，**不砍纹理锐度**；并打开 16 位浮点舍入修正\
                 （修主角发丝）、NaN 防护（修 NPC 头发）、后台着色器线程、管线等待 100 ms。"
            }
            Preset::LowVram => {
                "适用于 8 GB 显卡。将纹理限制为 1024 像素，并减少预留显存，避免占用系统内存。建议搭配 1920×1080。"
            }
            Preset::Safe6 => "自动档（显存 < 7 GB）：纹理预算 50%、上限 1024，保证不溢出。",
            Preset::Safe8 => {
                "自动档（8 GB）：纹理预算 86%。60% 会让大量纹理被拒（贴图不显示），\
                 92% 曾把显存打满；86% 是上游在不开帧生成时的默认值。"
            }
            Preset::Safe12 => "自动档（10-12 GB）：缓冲 1024 / 窗口 1024、纹理 90%、上限 2048。",
            Preset::Safe16 => "自动档（16 GB+）：缓冲 1536 / 窗口 1536、纹理 92%，强卡吃满显存。",
            Preset::MidVram => {
                "适用于 12 GB 显卡。基于速度优先预设，限制纹理为 2048 像素并预留 1024 MB 显存。尚未在 12 GB 显卡上实测。"
            }
        }
    }

    /// 「自动」按显存落地成具体一档。
    pub fn for_vram(vram_bytes: u64) -> Preset {
        let gb = vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if gb < 7.0 {
            Preset::Safe6
        } else if gb < 9.5 {
            Preset::Safe8
        } else if gb < 13.5 {
            Preset::Safe12
        } else {
            Preset::Safe16
        }
    }

    /// The variables this preset adds on top of the profile. Fast is the profile itself; Quality
    /// is main's `-Quality` set (`jiangche_core::run::QUALITY`).
    pub fn overrides(self) -> Vec<Pair> {
        match self {
            Preset::Auto => Vec::new(),
            Preset::Fast => Vec::new(),
            Preset::Quality => jiangche_core::run::QUALITY
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Tuned => TUNED_8GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::LowVram => LOW_VRAM
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe6 => SAFE_6GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe8 => SAFE_8GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe12 => SAFE_12GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe16 => SAFE_16GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::MidVram => MID_VRAM
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }
}

/// 老设置文件里没有这个字段时按「开」处理：DLSS 超分是这台机器上最大的一档收益，
/// 新装和升级都默认享受，玩家真想关再关。
fn on_by_default() -> bool {
    true
}

fn default_mouse_sens_pct() -> u16 {
    100
}

fn default_gamma_unset() -> i8 {
    -1
}

fn default_menu_see_pct() -> u8 {
    20
}

/// 帧生成后端（与 F1 `fg_backend` 同步）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FgBackend {
    #[default]
    Auto,
    Streamline,
    Ngx,
}

impl FgBackend {
    pub const ALL: [FgBackend; 3] = [FgBackend::Auto, FgBackend::Streamline, FgBackend::Ngx];

    pub fn label(self) -> &'static str {
        match self {
            FgBackend::Auto => "自动（默认 Streamline）",
            FgBackend::Streamline => "Streamline（Darner 风格）",
            FgBackend::Ngx => "NGX 原生",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            FgBackend::Auto => "",
            FgBackend::Streamline => "streamline",
            FgBackend::Ngx => "ngx",
        }
    }
}

/// 动态模糊（与 F1 `motion_blur` 同步）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionBlur {
    #[default]
    Default,
    Off,
    On,
}

impl MotionBlur {
    pub const ALL: [MotionBlur; 3] = [MotionBlur::Default, MotionBlur::Off, MotionBlur::On];

    pub fn label(self) -> &'static str {
        match self {
            MotionBlur::Default => "游戏默认",
            MotionBlur::Off => "关闭",
            MotionBlur::On => "开启",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            MotionBlur::Default => "default",
            MotionBlur::Off => "off",
            MotionBlur::On => "on",
        }
    }
}

/// 锐化滤镜算法（`DARNER_SHARPENER`）。
///
/// 只剩 NIS 一个值：它只拉边缘对比度，不跟着放大噪点。CAS 会把纹理细节和颗粒一起锐化，
/// 低内渲染分辨率（720p / DLSS 性能档）下更容易出白点，所以产品上不再提供这个选项。
/// 枚举留着而不是换成常量，是为了 `settings.toml` 里那条 `sharpener = "nis"` 继续能反序列化；
/// 老文件里的 `"cas"` 会落到 [`Sharpener::default`]，也就是 NIS。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sharpener {
    #[default]
    Nis,
    /// 只保留给反序列化兼容：读到的旧 `"cas"` 一律当 NIS，见 [`Sharpener::normalized`]。
    Cas,
}

impl Sharpener {
    pub const ALL: [Sharpener; 1] = [Sharpener::Nis];

    /// 归一化：老设置里存下的 `Cas` 一律变成 `Nis`。读设置和读 F1 文件后都走一次。
    pub fn normalized(self) -> Self {
        Sharpener::Nis
    }

    pub fn label(self) -> &'static str {
        match self {
            Sharpener::Nis => "NIS（边缘锐化）",
            Sharpener::Cas => "CAS（细节锐化）",
        }
    }

    pub fn env_value(self) -> &'static str {
        // 统一 NIS：不再往引擎写 `cas`。
        ""
    }
}

/// Series S 模式下的输出画面尺寸（`DARNER_MENU_S_OUT`）：1080p 原生 / 2K / 4K。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesSOut {
    #[default]
    Native1080,
    Out1440,
    Out4k,
}

impl SeriesSOut {
    pub const ALL: [SeriesSOut; 3] = [SeriesSOut::Native1080, SeriesSOut::Out1440, SeriesSOut::Out4k];

    pub fn label(self) -> &'static str {
        match self {
            SeriesSOut::Native1080 => "1080p（原生）",
            SeriesSOut::Out1440 => "2K（2560×1440）",
            SeriesSOut::Out4k => "4K（3840×2160）",
        }
    }

    pub fn menu_value(self) -> &'static str {
        match self {
            SeriesSOut::Native1080 => "",
            SeriesSOut::Out1440 => "1440",
            SeriesSOut::Out4k => "4k",
        }
    }
}

/// 合成锐化：内渲染尺寸低于输出时补回边缘（`VICTORY_SHARPEN`）。
///
/// 这一条来自 ITzNomadic/VIctory v0.4.0：他们把 720p 渲染 + `0.95` 的 9-tap CAS
/// 当成低配机的标准做法——只降内部分辨率不锐化，画面会糊成「360p 的感觉」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sharpen {
    /// 引擎原样，不做锐化。
    #[default]
    Off,
    /// 0.6：轻微，1080p 渲染时几乎看不出，但不刺眼。
    Soft,
    /// 0.95：720p 渲染 / 强上采样时的推荐值。
    Crisp,
    /// 1.3：边缘很硬，画面颗粒和噪点也会一起被放大。
    Max,
}

impl Sharpen {
    pub const ALL: [Sharpen; 4] = [Sharpen::Off, Sharpen::Soft, Sharpen::Crisp, Sharpen::Max];

    pub fn label(self) -> &'static str {
        match self {
            Sharpen::Off => "关",
            Sharpen::Soft => "轻 (0.3)",
            Sharpen::Crisp => "清晰 (0.7)",
            Sharpen::Max => "强 (1.0)",
        }
    }

    /// 给引擎的值（与 F1 `upscaler_sharpening` 0.1 步进严格对齐，无四舍五入漂移）。
    pub fn value(self) -> f32 {
        match self {
            Sharpen::Off => 0.0,
            Sharpen::Soft => 0.3,
            Sharpen::Crisp => 0.7,
            Sharpen::Max => 1.0,
        }
    }
}

/// Darner 贴图分辨率挡位（`DARNER_TEXTURE_QUALITY`）：不触发着色器重译。
///
/// 实测（RTX 3070 8 GB + 16 GB 内存，720p Series S）：
/// `high` 仅降 2048+ 超大贴图（只减 43 张、省 81 MB），显存压进预算内（余 273 MB），
/// 且 16 GB 共享内存不再触碰 85% 刹停红线（`no-more-parked = 0`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureDetail {
    /// 自动（按显存）：<10 GB 选 `high`（仅 2048+ 降半），≥10 GB 用原尺寸 `full`。
    #[default]
    Auto,
    /// 原尺寸（不降任何贴图）。
    Full,
    /// 高（2048+ 超大贴图降半，画质几乎无损，8 GB 卡最稳）。
    High,
    /// 中（1024+ 降半，4096+ 降 1/4）。
    Medium,
    /// 半尺寸（256+ 全部降半）。
    Half,
    /// 低（64+ 降半，512+ 降 1/4，适合 6 GB 卡）。
    Low,
}

impl TextureDetail {
    pub const ALL: [TextureDetail; 6] = [
        TextureDetail::Auto,
        TextureDetail::Full,
        TextureDetail::High,
        TextureDetail::Medium,
        TextureDetail::Half,
        TextureDetail::Low,
    ];

    /// 与游戏内 F1「纹理细节」（完整 / 降 1 级 / 降 2 级）一一对应的 4 档界面选项。
    pub const UI_CHOICES: [TextureDetail; 4] = [
        TextureDetail::Auto,
        TextureDetail::Full,
        TextureDetail::Medium,
        TextureDetail::Low,
    ];

    /// 把旧版 settings.toml 中的 `High` / `Half` 归一到 F1 的 `Medium`（降 1 级）。
    pub fn normalized(self) -> Self {
        match self {
            TextureDetail::High | TextureDetail::Half => TextureDetail::Medium,
            other => other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextureDetail::Auto => "自动（按显存）",
            TextureDetail::Full => "完整（原尺寸）",
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => "降 1 级（8GB 推荐）",
            TextureDetail::Low => "降 2 级（极限省）",
        }
    }

    /// 落地后的开关取值（`None` = 完整/原尺寸，与 F1 `texture_detail` 一一对应）。
    pub fn env_value(self, vram_bytes: u64) -> Option<&'static str> {
        match self {
            TextureDetail::Auto => {
                if vram_bytes > 0 && vram_bytes < 10 * 1024 * 1024 * 1024 {
                    Some("medium")
                } else {
                    None
                }
            }
            TextureDetail::Full => None,
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => Some("medium"),
            TextureDetail::Low => Some("low"),
        }
    }

    pub fn resolved_label(self, vram_bytes: u64) -> &'static str {
        match self.env_value(vram_bytes) {
            None => "完整（原尺寸 · F1: 完整）",
            Some("high" | "medium" | "half") => "降 1 级（8GB 推荐 · F1: 降 1 级）",
            Some("low") => "降 2 级（极限省 · F1: 降 2 级）",
            Some(_) => "完整（原尺寸 · F1: 完整）",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TextureDetail::Auto => "<10 GB 显存自动选「降 1 级」（大幅省显存防闪退）；≥10 GB 选「完整（原尺寸）」，与 F1 纹理细节完全一致。",
            TextureDetail::Full => "完整（原尺寸）：不降级任何流式纹理，与 F1「完整」一致，适合 12 GB 以上显卡。",
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => "降 1 级：流式纹理降 1 级（可省约 75% 近景显存），与 F1「降 1 级」一致，8 GB 显卡推荐。",
            TextureDetail::Low => "降 2 级：流式纹理降 2 级，与 F1「降 2 级」一致，适合 6 GB 及以下显存极限保底。",
        }
    }
}

/// 纹理预算：玩家在「启动设置 → 纹理」里直接选，不用去高级设置里写变量。
///
/// 每个玩家都问「为什么贴图缺一块」，但极少有人愿意去高级设置改
/// `VICTORY_TEXTURE_ROOM_PERCENT`；这里给四档，默认「自动」跟随显卡档位（8 GB → 86%）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureQuality {
    /// 跟随预设（按显存）。
    #[default]
    Auto,
    /// 省显存：贴图会先被拒一部分，适合 6 GB 卡或帧生成开很高。
    Save,
    /// 均衡。
    Balanced,
    /// 高（8 GB 档的默认值）。
    High,
    /// 极高：显存打满的风险自负，16 GB 卡可用。
    Ultra,
}

impl TextureQuality {
    pub const ALL: [TextureQuality; 5] = [
        TextureQuality::Auto,
        TextureQuality::Save,
        TextureQuality::Balanced,
        TextureQuality::High,
        TextureQuality::Ultra,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TextureQuality::Auto => "自动（按显存）",
            TextureQuality::Save => "省显存",
            TextureQuality::Balanced => "均衡",
            TextureQuality::High => "高",
            TextureQuality::Ultra => "极高",
        }
    }

    /// `None` = 不覆盖预设。
    pub fn percent(self) -> Option<&'static str> {
        match self {
            TextureQuality::Auto => None,
            TextureQuality::Save => Some("70"),
            TextureQuality::Balanced => Some("80"),
            TextureQuality::High => Some("86"),
            TextureQuality::Ultra => Some("92"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TextureQuality::Auto => "跟随上面选的预设：<7 GB 50%、8 GB 72%、10-12 GB 80%、16 GB+ 92%。",
            TextureQuality::Save => "纹理预算 70%：最不容易爆显存，但远处贴图可能先被拒（看着像缺一块）。",
            TextureQuality::Balanced => "纹理预算 80%：12 GB 卡的稳妥档；8 GB 卡仍可能溢出。",
            TextureQuality::High => "纹理预算 86%：12 GB 卡想更清楚可以试；8 GB 卡会顶满显存，别用。",
            TextureQuality::Ultra => "纹理预算 92%：贴图最全，但 8 GB 卡 + 帧生成容易把显存打满、整片发黑。",
        }
    }
}

/// 新底座（v2026.11.29.05 起）的「采样纹理优先驻留」：在显存里标记本帧被采样的纹理，
/// 显存吃紧时最后才回收它们，并定期把标记读回 CPU。
///
/// 实测（RTX 3070 8 GB，2026-11-30）：它让每帧多 15–20 ms 的回读（13→30 ms），
/// 同场景 13 → 8 帧；16 GB 以上有余量时才是净收益（贴图更少被踢）。所以默认按显存自动：
/// 16 GB 起开，其余关；显存探测不到也按关处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineFeatures {
    /// 按显存自动：16 GB 起开，其余关。
    #[default]
    Auto,
    /// 总是开：让新底座优先保住屏幕内采样的纹理（更吃显存、每帧多一次回读）。
    On,
    /// 总是关：回到旧底座的纹理节流（16 ms 上传预算、关追帧拷贝、不记录采样）。
    Off,
}

impl EngineFeatures {
    pub const ALL: [EngineFeatures; 3] = [
        EngineFeatures::Auto,
        EngineFeatures::On,
        EngineFeatures::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EngineFeatures::Auto => "自动（按显存）",
            EngineFeatures::On => "开",
            EngineFeatures::Off => "关",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            EngineFeatures::Auto => {
                "16 GB 及以上开：有余量保住屏幕内采样纹理，贴图更少被踢；\
                 12 GB 及以下关：每帧少 15–20 ms 回读，实测 8→13 帧。"
            }
            EngineFeatures::On => {
                "总是开：人多的大场景里贴图更少被踢；8 GB 卡上会明显掉帧、延迟变高。"
            }
            EngineFeatures::Off => {
                "总是关：回到旧底座的纹理节流（上传预算 16 ms、关追帧拷贝、不记录采样），\
                 8 GB 卡推荐。"
            }
        }
    }

    /// 这台机器该不该开（`Auto` 的落地规则：Darner 上游实测连 RTX 3090 24 GB 上开采样标记都慢 10.7 ms/帧且画面完全一样，故默认全系关闭）。
    pub fn for_vram(self, _vram_bytes: u64) -> bool {
        match self {
            EngineFeatures::On => true,
            EngineFeatures::Off | EngineFeatures::Auto => false,
        }
    }
}

/// 标题设置对象里「阴影质量」那个档位在内存中的位置（见 `victory` 的 `settings_dump`）。
///
/// 地址来自 Series S / Series X 两份 dump 的对比：这个字段 S 档是 1、X 档是 3，跨度两级，
/// 是全部 38 个档位字段里跨度最大的一个。实测把它写成 3，脸上 8–16 像素的方块状阴影 acne
/// 消失——所以它就是阴影质量。
pub const SHADOW_QUALITY_FIELD: &str = "VICTORY_SETTINGS_SET";

/// 阴影质量：标题自己的画质档，不是我们渲染层的东西。
///
/// 低档下阴影图分辨率低，脸上一个纹素被放大成 8–16 像素的方块，随光线角度出现或消失。
/// 这与翻译层无关——换多少条引擎参数都不会变——只能在标题的设置里调。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowQuality {
    /// 按显存自动：12 GB 起高档，其余低档。
    #[default]
    Auto,
    /// 低（Series S 的取值）：阴影更糊、更省。
    Low,
    /// 中。
    Medium,
    /// 高（Series X 的取值）：阴影边缘干净，代价是阴影图更吃显存。
    High,
}

impl ShadowQuality {
    pub const ALL: [ShadowQuality; 4] = [
        ShadowQuality::Auto,
        ShadowQuality::Low,
        ShadowQuality::Medium,
        ShadowQuality::High,
    ];

    /// 写进设置对象的档位值（0 不是合法档，1–3 是低/中/高）。
    pub fn level(self, vram_bytes: u64) -> u32 {
        match self {
            ShadowQuality::Low => 1,
            ShadowQuality::Medium => 2,
            ShadowQuality::High => 3,
            ShadowQuality::Auto => {
                if vram_bytes >= 12 * 1024 * 1024 * 1024 {
                    3
                } else {
                    1
                }
            }
        }
    }

    /// 交给引擎的一对 `(键, 值)`：写进标题设置对象 +0x188 的档位。
    pub fn pair(self, vram_bytes: u64) -> (String, String) {
        (
            SHADOW_QUALITY_FIELD.to_string(),
            format!("0x188:0x{:x}", self.level(vram_bytes)),
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ShadowQuality::Auto => "自动（按显存）",
            ShadowQuality::Low => "低",
            ShadowQuality::Medium => "中",
            ShadowQuality::High => "高",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ShadowQuality::Auto => {
                "12 GB 及以上用「高」，其余用「低」。低档在脸上会有 8–16 像素的方块状阴影，\
                 那是阴影图纹素被放大，不是贴图坏了。"
            }
            ShadowQuality::Low => "阴影图分辨率最低，最省显存；脸上能看到明显的方块状阴影。",
            ShadowQuality::Medium => "中间档，方块变小但仍然存在。",
            ShadowQuality::High => "阴影图分辨率最高，脸上的方块消失；阴影更吃显存。",
        }
    }
}

/// (接入自 VIctory-NVIDIA) 帧生成：AMD FSR 3 插帧或 NVIDIA DLSS 插帧，或关闭。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameGen {
    #[default]
    Off,
    /// 按显卡自动选：RTX 40/50（有光流加速器）用 DLSS 插帧，其余 N 卡用 FSR 3 插帧。
    Auto,
    /// AMD FSR 3 帧生成（任意较新显卡，Series S 档，本包自带 AMD 官方 DLL）。
    Fsr3,
    /// NVIDIA DLSS 帧生成 2 倍（RTX 40/50 原生；20/30 系需 MFG 解锁）。
    Dlss,
    /// NVIDIA DLSS 帧生成 3 倍（每渲染 1 帧生成 2 帧；RTX 50 系原生，20/30/40 系自动走 MFG 解锁）。
    Dlss3x,
    /// NVIDIA DLSS 帧生成 4 倍（RTX 50 系原生，20/30/40 系自动走 MFG 解锁；兼容旧配置 `dlss6x` 自动映射至此）。
    #[serde(alias = "dlss6x")]
    Dlss4x,
}

impl FrameGen {
    pub const ALL: [FrameGen; 6] = [
        FrameGen::Off,
        FrameGen::Auto,
        FrameGen::Fsr3,
        FrameGen::Dlss,
        FrameGen::Dlss3x,
        FrameGen::Dlss4x,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FrameGen::Off => "关闭",
            FrameGen::Auto => "自动（按显卡）",
            FrameGen::Fsr3 => "FSR 3 插帧（2x）",
            FrameGen::Dlss => "DLSS 插帧（2x）",
            FrameGen::Dlss3x => "DLSS 插帧（3x）",
            FrameGen::Dlss4x => "DLSS 插帧（4x）",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FrameGen::Off => "不插帧，以渲染帧率显示。",
            FrameGen::Auto => {
                "RTX 40/50 用 DLSS 插帧，其余 NVIDIA 显卡用 FSR 3 插帧——两者都先用 DLSS 超分，\
                 这是实测最大的一档收益（本机 4–6 fps → 9.5–10.6 fps）。选错也不会崩：\
                 DLSS 插帧不可用时会自动退回 FSR。"
            }
            FrameGen::Fsr3 => "AMD FSR 3 帧生成：把显示帧率加倍。需要 Series S 档，本软件已自带 FSR 3 的 DLL。",
            FrameGen::Dlss => "NVIDIA DLSS 帧生成 2 倍。RTX 40/50 原生支持；\
                 RTX 20/30 系由启动器自动用随包的 MFG Unlocker 解锁（日志写 \"UNLOCKED BY A MOD\"）。",
            FrameGen::Dlss3x => "NVIDIA DLSS 帧生成 3 倍（每渲染 1 帧插 2 帧）。RTX 50 系原生支持；\
                 RTX 20/30/40 系自动用 MFG Unlocker 解锁，显存占用与输入延迟介于 2x 与 4x 之间。",
            FrameGen::Dlss4x => "NVIDIA DLSS 帧生成 4 倍（每渲染 1 帧插 3 帧）。RTX 50 系原生支持；\
                 RTX 20/30/40 系由启动器自动用 MFG Unlocker 解锁。",
        }
    }

    /// DLSS 插帧的倍率（2 / 3 / 4），非 DLSS 插帧返回 `None`。
    pub fn multiplier(self) -> Option<u32> {
        match self {
            FrameGen::Dlss => Some(2),
            FrameGen::Dlss3x => Some(3),
            FrameGen::Dlss4x => Some(4),
            _ => None,
        }
    }

    /// 8 GB 档的取舍，给设置页的提示用；第二项为真时按警告色显示。
    ///
    /// 8 GB 卡（本机 RTX 3070）实测：3x/4x 要额外的光流缓冲与生成帧，和纹理预算抢同一块显存，
    /// 进关卡后画面会大面积为空（纹理队列 `no room`、`dropped` 上千）。2x 的画面与延迟最稳。
    pub fn eight_gb_hint(self) -> (&'static str, bool) {
        match self {
            FrameGen::Dlss3x | FrameGen::Dlss4x => (
                "8 GB 档：3x/4x 要额外的光流缓冲，会和纹理预算抢同一块显存——实测进关卡后画面容易大面积为空。建议先用 2x。",
                true,
            ),
            FrameGen::Off => (
                "8 GB 档：想要插帧就用 2x（DLSS 或 FSR 3）；3x/4x 容易画面大面积为空。",
                false,
            ),
            _ => (
                "8 GB 档：2x 是这块显存下最稳的一档；3x/4x 更吃显存、容易画面大面积为空。",
                false,
            ),
        }
    }

    /// 这一档实际要用哪个插帧器（`Auto` 由显卡能力决定）。
    pub fn resolved(self, dlss_framegen: bool) -> FrameGen {
        match self {
            FrameGen::Auto if dlss_framegen => FrameGen::Dlss,
            FrameGen::Auto => FrameGen::Fsr3,
            other => other,
        }
    }
}

/// MFG 解锁器（`MFGUnlocker.dll`）开关策略。
///
/// - `Auto`（默认，推荐）：
///   - RTX 20 / 30 系（无原生光流）：开 DLSS 插帧时自动开启 MFG；
///   - RTX 40 系：DLSS 2x 自动关闭 MFG（走原生），DLSS 4x / 6x 自动开启 MFG；
///   - RTX 50 系：原生支持 2x / 4x / 6x，自动关闭 MFG；
///   - AMD / Intel 或未开 DLSS 插帧：关闭 MFG。
/// - `On`：强制开启 MFG（仅在使用 NVIDIA DLSS 插帧时生效）。
/// - `Off`：强制关闭 MFG。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MfgMode {
    #[default]
    Auto,
    On,
    Off,
}

impl MfgMode {
    pub const ALL: [MfgMode; 3] = [MfgMode::Auto, MfgMode::On, MfgMode::Off];

    pub fn label(self) -> &'static str {
        match self {
            MfgMode::Auto => "自动（推荐）",
            MfgMode::On => "强制开启",
            MfgMode::Off => "强制关闭",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MfgMode::Auto => {
                "RTX 20 / 30 系开 DLSS 插帧自动开启；RTX 40 系 2x 自动关闭（走原生）、3x/4x 自动开启；RTX 50 系原生不加载。"
            }
            MfgMode::On => "只要启用 NVIDIA DLSS 插帧即强制加载 MFG 解锁器（包括 RTX 40 2x / RTX 50）。",
            MfgMode::Off => "完全禁用 MFG 解锁器（仅使用显卡原生插帧能力；RTX 20/30 系关掉后 DLSS 插帧将不可用）。",
        }
    }

    /// 计算本次启动是否加载 `MFGUnlocker.dll`。
    pub fn resolve(
        self,
        framegen: FrameGen,
        dlss_upscaling: bool,
        dlss_framegen: bool,
        dlss_mfg: bool,
    ) -> bool {
        let Some(multiplier) = framegen.multiplier() else {
            return false;
        };
        if !dlss_upscaling {
            return false;
        }
        match self {
            MfgMode::Off => false,
            MfgMode::On => true,
            MfgMode::Auto => {
                // RTX 20/30（!dlss_framegen）：2x/4x/6x 全走 MFG；
                // RTX 40（dlss_framegen && !dlss_mfg）：2x 自动关闭 MFG，4x/6x 自动开启 MFG；
                // RTX 50（dlss_mfg）：原生多帧，不加载 MFG。
                !dlss_framegen || (multiplier > 2 && !dlss_mfg)
            }
        }
    }
}

/// 当前配置是否指向 NVIDIA DLSS 插帧（含 RTX 40/50 系选「自动」自动落到 DLSS 2x 的情况）。
pub fn is_dlss_framegen(framegen: FrameGen, dlss_upscaling: bool, dlss_framegen: bool) -> bool {
    dlss_upscaling && framegen.resolved(dlss_framegen).multiplier().is_some()
}

/// 统一解析实际生效的帧生成方案（启动计划、F1 双向同步、Smooth Motion 互斥共用同一份真源）：
/// 1. 非 NVIDIA 显卡（AMD / Intel）：支持 PC FidelityFX（FSR 3.1 / FSR 4）帧生成，不再误清零；
/// 2. NVIDIA 显卡若缺 Streamline：安全关闭；
/// 3. NVIDIA Smooth Motion 开启时与 DLSS 插帧严格互斥，DLSS 插帧自动归关闭；
/// 4. NVIDIA 下 DLAA 与 FSR 3 插帧冲突，安全归关闭。
pub fn resolve_framegen(
    options: &LaunchOptions,
    dlss_upscaling: bool,
    dlss_framegen: bool,
    streamline_missing: bool,
) -> FrameGen {
    if !dlss_upscaling {
        return match options.framegen {
            FrameGen::Off => FrameGen::Off,
            FrameGen::Auto
            | FrameGen::Fsr3
            | FrameGen::Dlss
            | FrameGen::Dlss3x
            | FrameGen::Dlss4x => FrameGen::Fsr3,
        };
    }
    if streamline_missing {
        return FrameGen::Off;
    }
    let resolved = options.framegen.resolved(dlss_framegen);
    if options.smooth_motion && resolved.multiplier().is_some() {
        return FrameGen::Off;
    }
    if options.dlss_mode == DlssMode::Dlaa && resolved == FrameGen::Fsr3 {
        return FrameGen::Off;
    }
    resolved
}

/// 这块显卡能不能用 DLSS 帧生成（需要光流加速器：只有 RTX 40/50 系有）。
/// 名字来自 DXGI 的适配器描述，例如 "NVIDIA GeForce RTX 3070"、"RTX 4060 Laptop GPU"。
pub fn dlss_framegen_capable(adapter: &str) -> bool {
    let name = adapter.to_ascii_uppercase();
    ["RTX 40", "RTX 50", "RTX PRO 40", "RTX PRO 50"]
        .iter()
        .any(|mark| name.contains(mark))
}

/// 这块卡**原生**支持多帧（4x/6x）吗：只有 RTX 50（Blackwell）。
///
/// 40 系的 4x/6x 仍要靠随包的 MFG 解锁器放开上限，20/30 系连 2x 都要它；
/// 50 系原生就有，再挂一个第三方钩子只是多一个会失败的环节。
pub fn native_multi_frame(adapter: &str) -> bool {
    let name = adapter.to_ascii_uppercase();
    ["RTX 50", "RTX PRO 50"]
        .iter()
        .any(|mark| name.contains(mark))
}

/// 主机档：标题看到的主机型号（影响内存、分辨率与 FidelityFX 的规格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Console {
    #[default]
    SeriesX,
    SeriesS,
}

impl Console {
    pub const ALL: [Console; 2] = [Console::SeriesX, Console::SeriesS];

    pub fn label(self) -> &'static str {
        match self {
            Console::SeriesX => "Series X（2560×1440 内渲染）",
            Console::SeriesS => "Series S（1280×720 内渲染）",
        }
    }
}

/// 帧率上限：对应上游 `play --fps`（30 = 标题自己的 30，1000 = 不限）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsCap {
    #[default]
    Unlimited,
    Sixty,
    Thirty,
}

impl FpsCap {
    pub const ALL: [FpsCap; 3] = [FpsCap::Unlimited, FpsCap::Sixty, FpsCap::Thirty];

    pub fn label(self) -> &'static str {
        match self {
            FpsCap::Unlimited => "不限",
            FpsCap::Sixty => "60",
            FpsCap::Thirty => "30",
        }
    }

    /// `--fps` 的取值。
    pub const fn value(self) -> u32 {
        match self {
            FpsCap::Unlimited => 1000,
            FpsCap::Sixty => 60,
            FpsCap::Thirty => 30,
        }
    }
}

/// DLSS 模型（`VICTORY_DLSS_PRESET`）：引擎只认 default/e/f/j/k/l/m，写错会直接报错退出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssPreset {
    #[default]
    Default,
    E,
    F,
    J,
    K,
    L,
    M,
}

impl DlssPreset {
    pub const ALL: [DlssPreset; 7] = [
        DlssPreset::Default,
        DlssPreset::K,
        DlssPreset::L,
        DlssPreset::M,
        DlssPreset::J,
        DlssPreset::E,
        DlssPreset::F,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DlssPreset::Default => "默认",
            DlssPreset::E => "E",
            DlssPreset::F => "F",
            DlssPreset::J => "J",
            DlssPreset::K => "K",
            DlssPreset::L => "L",
            DlssPreset::M => "M",
        }
    }

    /// 引擎认的名字；`default` 表示不传。
    pub const fn value(self) -> &'static str {
        match self {
            DlssPreset::Default => "default",
            DlssPreset::E => "e",
            DlssPreset::F => "f",
            DlssPreset::J => "j",
            DlssPreset::K => "k",
            DlssPreset::L => "l",
            DlssPreset::M => "m",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// VIctory's own default (the 4K display the console reports).
    #[default]
    Default,
    P720,
    P900,
    P1080,
    P1440,
    P2160,
    /// 21:9 带鱼屏 2560×1080
    W2560x1080,
    /// 21:9 带鱼屏 3440×1440
    W3440x1440,
    /// 24:10 宽屏 3840×1600
    W3840x1600,
    /// 32:9 超宽带鱼屏 5120×1440
    W5120x1440,
    Custom,
}

impl Resolution {
    pub const ALL: [Resolution; 11] = [
        Resolution::Default,
        Resolution::P720,
        Resolution::P900,
        Resolution::P1080,
        Resolution::P1440,
        Resolution::P2160,
        Resolution::W2560x1080,
        Resolution::W3440x1440,
        Resolution::W3840x1600,
        Resolution::W5120x1440,
        Resolution::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Resolution::Default => "默认",
            Resolution::P720 => "1280x720",
            Resolution::P900 => "1600x900",
            Resolution::P1080 => "1920x1080",
            Resolution::P1440 => "2560x1440",
            Resolution::P2160 => "3840x2160",
            Resolution::W2560x1080 => "2560x1080 (21:9)",
            Resolution::W3440x1440 => "3440x1440 (21:9)",
            Resolution::W3840x1600 => "3840x1600 (24:10)",
            Resolution::W5120x1440 => "5120x1440 (32:9)",
            Resolution::Custom => "自定义",
        }
    }

    fn fixed_size(self) -> Option<(u32, u32)> {
        match self {
            Resolution::P720 => Some((1280, 720)),
            Resolution::P900 => Some((1600, 900)),
            Resolution::P1080 => Some((1920, 1080)),
            Resolution::P1440 => Some((2560, 1440)),
            Resolution::P2160 => Some((3840, 2160)),
            Resolution::W2560x1080 => Some((2560, 1080)),
            Resolution::W3440x1440 => Some((3440, 1440)),
            Resolution::W3840x1600 => Some((3840, 1600)),
            Resolution::W5120x1440 => Some((5120, 1440)),
            Resolution::Default | Resolution::Custom => None,
        }
    }

    /// 比 1920×1080 高的档。实测（Series S + 插帧）：显示模式给到 2560×1440 而显示器只有
    /// 1920×1080 时，标题在启动约 15 秒后以 `0x80000003`（`__debugbreak`、`E_INVALIDARG`）退出。
    pub fn above_full_hd(self) -> bool {
        matches!(
            self,
            Resolution::P1440
                | Resolution::P2160
                | Resolution::W2560x1080
                | Resolution::W3440x1440
                | Resolution::W3840x1600
                | Resolution::W5120x1440
        )
    }
}

/// 带鱼屏（21:9 / 32:9 等宽屏）全屏适配方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UltrawideMode {
    /// 原生宽屏铺满（默认）：按带鱼屏实际宽高比输出宽屏画面，全屏铺满、无左右黑边、不拉伸变形。
    #[default]
    AutoNative,
    /// 16:9 居中黑边：安全兼容模式，以 2560×1440 居中显示、两侧留黑边。
    Letterbox16x9,
    /// 全屏拉伸：16:9 内容水平拉满整个屏幕（`DARNER_FULLSCREEN=stretch`）。
    Stretch,
}

impl UltrawideMode {
    pub const ALL: [UltrawideMode; 3] = [
        UltrawideMode::AutoNative,
        UltrawideMode::Letterbox16x9,
        UltrawideMode::Stretch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UltrawideMode::AutoNative => "原生宽屏铺满（无黑边不拉伸）",
            UltrawideMode::Letterbox16x9 => "16:9 居中黑边",
            UltrawideMode::Stretch => "全屏拉伸",
        }
    }
}

/// 智能光追 TLAS 远景剪枝（`LARP_RT_TLAS_PRUNE`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtTlasPrune {
    /// 关闭（默认，全距离完整光追）
    #[default]
    Off,
    /// 均衡（180 米外远景实例剪枝，近中景 100% 完整光追与阴影）
    Balanced,
    /// 高帧（110 米外远景实例剪枝，中低配开光追大幅提帧）
    Aggressive,
}

impl RtTlasPrune {
    pub const ALL: [Self; 3] = [Self::Off, Self::Balanced, Self::Aggressive];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭（全距原版）",
            Self::Balanced => "均衡（180m 剪枝 · 推荐）",
            Self::Aggressive => "高帧（110m 激进剪枝）",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Balanced => Some("balanced"),
            Self::Aggressive => Some("aggressive"),
        }
    }
}

/// 光线追踪模式（与 F1 菜单 `DARNER_MENU_RT` 完整对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtMode {
    #[default]
    Off,
    /// 软件光追（`DARNER_BVH_BUILDER=1`）
    Software,
    /// 硬件光追 DXR 1.1（`DARNER_HW_RT=1`）
    Hardware,
}

impl RtMode {
    pub const ALL: [RtMode; 3] = [RtMode::Off, RtMode::Software, RtMode::Hardware];

    pub fn label(self) -> &'static str {
        match self {
            RtMode::Off => "关闭",
            RtMode::Software => "软件光追",
            RtMode::Hardware => "硬件光追 (DXR)",
        }
    }

    pub fn menu_value(self) -> &'static str {
        match self {
            RtMode::Off => "off",
            RtMode::Software => "software",
            RtMode::Hardware => "hardware",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Windowed,
    #[default]
    Borderless,
}

impl WindowMode {
    pub const ALL: [WindowMode; 2] = [WindowMode::Windowed, WindowMode::Borderless];

    pub fn label(self) -> &'static str {
        match self {
            WindowMode::Windowed => "窗口模式",
            WindowMode::Borderless => "无边框全屏",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keyboard {
    /// By physical key position: ZQSD works on AZERTY with nothing to set.
    #[default]
    Auto,
    Qwerty,
    Azerty,
    Qwertz,
}

impl Keyboard {
    pub const ALL: [Keyboard; 4] = [
        Keyboard::Auto,
        Keyboard::Qwerty,
        Keyboard::Azerty,
        Keyboard::Qwertz,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Keyboard::Auto => "自动（按键位置）",
            Keyboard::Qwerty => "QWERTY",
            Keyboard::Azerty => "AZERTY",
            Keyboard::Qwertz => "QWERTZ",
        }
    }

    /// The letters of the left stick, up/left/down/right, as printed on that keyboard.
    pub fn move_keys(self) -> &'static str {
        match self {
            Keyboard::Azerty => "Z Q S D",
            Keyboard::Auto => "W A S D 的位置（AZERTY 键盘为 Z Q S D）",
            Keyboard::Qwerty | Keyboard::Qwertz => "W A S D",
        }
    }

    /// The letters of the bumper and trigger keys (left/right) as printed on that keyboard.
    pub fn shoulder_keys(self) -> &'static str {
        match self {
            Keyboard::Azerty => "肩键：A E。扳机：W C",
            Keyboard::Qwertz => "肩键：Q E。扳机：Y C",
            Keyboard::Auto | Keyboard::Qwerty => "肩键：Q E。扳机：Z C",
        }
    }
}

/// Darner 输入设备提示（`DARNER_CONTROLS`）：自动检测 / 键鼠 / Xbox 手柄 / DualSense 原生。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlsMode {
    #[default]
    Auto,
    Keyboard,
    Gamepad,
    DualSense,
}

impl ControlsMode {
    pub const ALL: [ControlsMode; 4] = [
        ControlsMode::Auto,
        ControlsMode::Keyboard,
        ControlsMode::Gamepad,
        ControlsMode::DualSense,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ControlsMode::Auto => "自动识别（键鼠+手柄）",
            ControlsMode::Keyboard => "仅键盘鼠标",
            ControlsMode::Gamepad => "纯手柄（禁用键鼠冲突）",
            ControlsMode::DualSense => "PS5 DualSense 纯手柄",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            ControlsMode::Auto => None,
            ControlsMode::Keyboard => Some("keyboard"),
            ControlsMode::Gamepad => Some("gamepad"),
            ControlsMode::DualSense => Some("dualsense"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ControlsMode::Auto => "自动识别已连接的 Xbox / 蓝牙 DualSense / PS4 手柄或键鼠，支持双柄共存。",
            ControlsMode::Keyboard => "以键盘鼠标为主（建议同步打开下方「键盘鼠标操控」以启用鼠标视角与自定义键位）。",
            ControlsMode::Gamepad => "纯 Xbox / XInput 手柄模式：彻底关闭游戏内键鼠模拟与鼠标捕获，杜绝键鼠与手柄冲突（F1/F2/F3/F4 热键仍可用）。",
            ControlsMode::DualSense => "纯 PS5 DualSense / PS4 手柄模式：彻底关闭键鼠冲突，有线或蓝牙直连原生自适应扳机与触摸板地图（请先关闭 Steam 输入 / DS4Windows）。",
        }
    }
}

/// Darner 地图与菜单界面使用键盘方向键移动指针的速度（`DARNER_KEY_STICK_MENU`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapKeySpeed {
    Slow,
    #[default]
    Medium,
    Fast,
    Full,
}

impl MapKeySpeed {
    pub const ALL: [MapKeySpeed; 4] = [
        MapKeySpeed::Slow,
        MapKeySpeed::Medium,
        MapKeySpeed::Fast,
        MapKeySpeed::Full,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapKeySpeed::Slow => "0.25（精细）",
            MapKeySpeed::Medium => "0.5（默认）",
            MapKeySpeed::Fast => "0.75（较快）",
            MapKeySpeed::Full => "1.0（全速）",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            MapKeySpeed::Slow => Some("0.25"),
            MapKeySpeed::Medium => None,
            MapKeySpeed::Fast => Some("0.75"),
            MapKeySpeed::Full => Some("1"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    #[default]
    Default,
    Warn,
    Info,
    Debug,
}

impl LogLevel {
    pub const ALL: [LogLevel; 4] = [
        LogLevel::Default,
        LogLevel::Warn,
        LogLevel::Info,
        LogLevel::Debug,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Default => "默认",
            LogLevel::Warn => "仅警告",
            LogLevel::Info => "信息",
            LogLevel::Debug => "调试（较慢）",
        }
    }
}

/// 无光追模式下的间接光补偿策略（解决 #305「灯光转出视野后室内突然变黑」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientMode {
    /// 动态估算（默认：`DARNER_AMBIENT=0.8`）。
    #[default]
    Estimate,
    /// 室内保持亮度（`DARNER_AMBIENT=0.8` + `DARNER_AMBIENT_HOLD=0.6`）：
    /// 灯光离开视野后缓慢衰减，兼顾自然光影与防室内突然变黑。
    Hold,
    /// 恒定环境光（`DARNER_AMBIENT=constant:0.3`）：不随视角内灯光变化跳变，室内最稳不变黑。
    Constant,
}

impl AmbientMode {
    pub const ALL: [AmbientMode; 3] = [
        AmbientMode::Estimate,
        AmbientMode::Hold,
        AmbientMode::Constant,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AmbientMode::Estimate => "动态估算（默认 0.8）",
            AmbientMode::Hold => "室内防变黑（HOLD 0.6）",
            AmbientMode::Constant => "恒定环境光（constant:0.3）",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            AmbientMode::Estimate => {
                "跟随画面内可见光源实时估算间接光，室外最自然；但室内灯光转出视野时房间可能突然变暗（#305）。"
            }
            AmbientMode::Hold => {
                "下发 DARNER_AMBIENT_HOLD=0.6：房间亮度衰减速度放慢 4 倍，灯光离开视野后不会立刻黑屏，兼顾自然与防变黑。"
            }
            AmbientMode::Constant => {
                "下发 DARNER_AMBIENT=constant:0.3：始终提供稳定基础环境光，室内转身绝不突然变黑（观感略平，但最稳定）。"
            }
        }
    }

    pub fn ambient_value(self) -> &'static str {
        match self {
            AmbientMode::Estimate | AmbientMode::Hold => "0.8",
            AmbientMode::Constant => "constant:0.3",
        }
    }

    pub fn hold_value(self) -> Option<&'static str> {
        match self {
            AmbientMode::Hold => Some("0.6"),
            AmbientMode::Estimate | AmbientMode::Constant => None,
        }
    }
}

/// What the Play page's cards choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchOptions {
    pub preset: Preset,
    /// 纹理预算（`VICTORY_TEXTURE_ROOM_PERCENT`）。默认跟随预设。
    #[serde(default)]
    pub texture: TextureQuality,
    /// Darner 贴图分辨率挡位（`DARNER_TEXTURE_QUALITY`）。默认按显存自动。
    #[serde(default)]
    pub texture_detail: TextureDetail,
    /// Darner 瞬态渲染目标显存复用（`DARNER_ALIAS_TARGETS=2`）。默认关，由用户自选。
    #[serde(default)]
    pub alias_targets: bool,
    /// 图形堆双胞胎（`VICTORY_HEAP_TWIN=1`）。**默认关**；见 [`HEAP_TWIN`] 与 [`heap_twin_ok`]。
    /// 只有 Windows 11 24H2（build 26100+）且显卡支持 Resizable BAR 时才有收益，
    /// 否则引擎建不出副本，却已经把图形堆换成受内核监视的私有内存——只剩开销。
    #[serde(default)]
    pub heap_twin: bool,
    /// 合成锐化（`VICTORY_SHARPEN`，Darner NIS/CAS 0.0–2.0）。默认关。
    #[serde(default)]
    pub sharpen: Sharpen,
    /// 锐化算法（`DARNER_SHARPENER`：NIS 或 CAS）。默认 NIS。
    #[serde(default)]
    pub sharpener: Sharpener,
    /// HDR 高动态范围输出（`DARNER_HDR=1`，需先开启 Windows HDR）。默认关。
    #[serde(default)]
    pub hdr: bool,
    /// 超分辨率引擎（`auto` / `dlss` / `fsr` / `off`），与游戏内 F1 `upscaler` 双向同步。
    #[serde(default)]
    pub upscaler: UpscalerKind,
    /// 社区版改宽的全局 GPU 拷贝屏障 + 5 项实验性 GPU 优化（`DARNER_COMMUNITY_PERF_OPTS` ↔ `LARP_COMMUNITY_PERF_OPTS`）。
    /// 默认关闭（严格按 CNF 官方稳定路径运行），开启后与游戏内 F1 双向同步。
    #[serde(default)]
    pub community_perf_opts: bool,
    /// 江彻独家 CPU 录制极速加速（`DARNER_TURBO_MODE` ↔ `LARP_TURBO_MODE`）：
    /// 一键启用描述符 1024 分片锁、每线程 `texture_at` 缓存与命令列表阴影拷贝记忆化，压低高绘制数场景 CPU 录制耗时。
    #[serde(default)]
    pub turbo_mode: bool,
    /// Series S 输出画面尺寸（`DARNER_MENU_S_OUT`：1080p / 2K / 4K）。默认 1080p。
    #[serde(default)]
    pub series_s_out: SeriesSOut,
    /// DLSS / FSR 超分档位（`VICTORY_DLSS=1` + `VICTORY_DLSS_MODE`）。**和插帧无关**：
    /// 不管选什么输出分辨率，都用超分把内部分辨率降下来再升回去。RTX 3070 实测
    /// 4–6 → 9.5–10.6 帧，是这套引擎最大的一档收益。默认「质量」。
    #[serde(default)]
    pub dlss_mode: DlssMode,
    /// NVIDIA Reflex 低延迟（`DARNER_REFLEX`：关 / 开 / Boost）。默认关。
    /// 与帧生成的 Reflex 选项独立：不开插帧也能用。
    #[serde(default)]
    pub reflex: ReflexMode,
    /// Texture LOD Bias（`DARNER_MIP_BIAS`）：关 / 自动 / 自动柔和 / 17 个固定偏移，共 20 档。
    /// 默认关（用游戏自己的 bias）。
    #[serde(default)]
    pub mip_bias: MipBias,
    /// 界面语言（`DARNER_MENU_LANGUAGE`：跟随系统 / 简体中文 / English）。默认跟随系统。
    #[serde(default)]
    pub ui_language: UiLanguage,
    pub resolution: Resolution,
    pub custom_width: u32,
    pub custom_height: u32,
    pub window: WindowMode,
    pub keyboard: Keyboard,
    /// 进游戏前清一次内存（修剪各进程工作集、清待机列表）。默认开：这一步不改变游戏本身，
    /// 只是把别的程序占着的闲置页还给系统，对 8 GB 卡/8 GB 内存的机器最划算。
    #[serde(default = "default_true")]
    pub clean_memory: bool,
    /// 鼠标键盘（上游引擎 v2026.11.28.03 起）：鼠标移动=视角、左右键=开火/瞄准。
    ///
    /// **和手柄互斥**：引擎的 `mnk` 模块只要读到键位文件，就完全不问 XInput 了。所以启动器
    /// 只在这个开关打开时才把 `VICTORY_MNK_BINDINGS` 交给引擎（见 `session::make_plan`）。
    /// 默认关：这是个 Xbox 移植，插上手柄就该能用——以前默认开，结果所有人的手柄都没反应。
    pub mouse_keyboard: bool,
    pub log: LogLevel,
    /// Translate the shaders into the cache before starting the game.
    pub warm_first: bool,
    /// 左上角那行帧率（`VICTORY_FPS_LINE=0` 关掉）。以前这里叫「F10 统计浮层」，
    /// 写的是 `VICTORY_OVERLAY`——那个名字这套引擎从来没读过，已换成真开关。
    pub overlay: bool,
    /// Taps A through the start screens for 150 seconds.
    pub auto_a: bool,
    /// Writes a frame-time CSV into the cache folder.
    pub frametime_dump: bool,
    /// NVIDIA Smooth Motion (driver frame generation) for victory.exe: written into the driver's
    /// profile before each launch (`smooth_motion`), not into VIctory's environment.
    pub smooth_motion: bool,
    /// (接入自 VIctory-NVIDIA) 帧生成：FSR 3 插帧 / DLSS 插帧 / 关闭。
    pub framegen: FrameGen,
    /// MFG 解锁器策略：自动（20/30 系开；40 系 2x 关 / 4x 开；50 系关）/ 强制开启 / 强制关闭。
    #[serde(default)]
    pub mfg_mode: MfgMode,
    /// 主机档：Series X 或 Series S（FSR 插帧需要 Series S）。
    pub console: Console,
    /// 帧率上限（只有走上游 `play` 路径、也就是开着帧生成时才生效）。
    #[serde(default)]
    pub fps_cap: FpsCap,
    /// DLSS 模型：默认 / K 等。换模型修拖影、闪烁，是这一版最划算的一档微调。
    #[serde(default)]
    pub dlss_preset: DlssPreset,
    /// 渲染质量修复：串行翻译（`VICTORY_THIN=0`）。修头发三角扇、骨骼错位，代价是掉帧。
    pub serial_translate: bool,
    /// 渲染质量修复：纹理即时复制（`VICTORY_LAZY_TEXTURES=0`）。修脸部彩虹噪点，代价是掉帧。
    pub eager_textures: bool,
    /// 光线追踪（F1 里的 RAY TRACING，`VICTORY_BVH_BUILDER=1`）：让标题自己构建光追结构。
    /// 很慢、部分画面有问题；开启后 `VICTORY_BVH_MISS` 那份修复自动失效（结构是真的了）。
    #[serde(default)]
    pub raytracing: bool,
    /// 不开光追时跳过无用的 `XboxBvhBuilder` 构建（`DARNER_BVH_STUB=1`）。默认开启，开光追时自动停用。
    #[serde(default = "default_true")]
    pub bvh_stub: bool,
    /// 不开光追时补间接光（`VICTORY_AMBIENT=0.8`）：墙面、室内不再全黑。默认开。
    #[serde(default = "default_true")]
    pub ambient: bool,
    /// 无光追时的室内防变黑策略（动态估算 0.8 / 保持亮度 HOLD=0.6 / 恒定环境光 constant:0.3）。
    #[serde(default)]
    pub ambient_mode: AmbientMode,
    /// 大文件读盘中转缓冲（`DARNER_READ_BOUNCE=1`）：缓解 Win10 / 腾讯 ACE / Riot Vanguard
    /// 导致的着色器数据库读出全 0 → 开机几秒 `0x80000003` 断点闪退。默认关。
    #[serde(default)]
    pub read_bounce: bool,
    /// NVIDIA 着色器堆 VA 配额（`0x001ABC0F`），写进 `larp.exe` 的驱动配置。
    ///
    /// 转译层把主机着色器全翻译成 PC 的 DXIL，一个进程里的着色器堆比原生游戏大得多；
    /// 驱动默认只给 512 MB，不够用时会设备丢失、游戏几分钟闪退（玩家反馈）。
    /// 0 = 不动驱动（默认），`nvgpu::SHADER_HEAP_1GB` = 社区解的 1 GB。
    #[serde(default)]
    pub shader_heap: u32,
    /// 跳过开场动画（`DARNER_SKIP_BINK=1`，F1 的 SKIP INTRO VIDEOS）。
    /// 启动器只透传、不单独做控件：以游戏内 F1 为准，改了要能记住。默认关。
    #[serde(default)]
    pub skip_bink: bool,
    /// 这份补光用标题自己的相机与法线（`..._CAMERA/NORMALS=title`）：方向与投影更准，
    /// 曲面的光照更平滑。默认关（防暗部闪动）；想要更好的室内观感可以手动打开。
    #[serde(default)]
    pub ambient_precise: bool,
    /// 新底座的「采样纹理优先驻留」与纹理节流。默认按显存自动（Darner 实测全系推荐关闭）。
    #[serde(default)]
    pub engine_features: EngineFeatures,
    /// 材质优先：开（默认，对齐 Darner 原生）= 24 ms 上传预算 + 追帧拷贝开；
    /// 关 = 16 ms + 追帧拷贝关（低显存省帧时间）。改完下次启动生效，不触发着色器重译。
    #[serde(default = "default_true")]
    pub texture_first: bool,
    /// 阴影质量（标题自己的设置项，见 `SHADOW_QUALITY_FIELD`）：低/中/高。
    ///
    /// 它写的是标题设置对象里的一个档位。低档（Series S 的取值）在脸上会看到 8–16 像素的
    /// 方块状阴影 acne——阴影图纹素被放大，边缘必然是方的；高档把这个纹素缩小，块随之消失。
    /// 默认按显存自动：12 GB 起用高档，其余用低档（低档每帧省一点，且这是主机给 8 GB 机的取值）。
    #[serde(default)]
    pub shadow_quality: ShadowQuality,
    /// Darner 输入设备提示（`DARNER_CONTROLS`：自动 / 键鼠 / Xbox 手柄 / DualSense 原生）。
    #[serde(default)]
    pub controls_mode: ControlsMode,
    /// 启用 TKC 原生动作级键鼠（TrueKeys 内核，`mods\tkc-controls.dll`，游戏内按 F9/F10 呼出中文改键菜单；
    /// 默认关闭，开箱走 VODKA 原生键鼠，支持键鼠与物理手柄随时无缝切换；需要 TKC 动作级键鼠可手动勾选开启）。
    #[serde(default)]
    pub tkc_controls: bool,
    /// Darner 载具视角自动回正（`DARNER_VEHICLE_AUTO_CENTER=1`）。默认关。
    #[serde(default)]
    pub vehicle_auto_center: bool,
    /// Darner 地图/菜单键盘移动速度（`DARNER_KEY_STICK_MENU`）。默认 0.5。
    #[serde(default)]
    pub map_key_speed: MapKeySpeed,
    /// Darner 启动游戏自动切换英文输入法（`DARNER_IME_ENGLISH=1`）。默认开，防按 WASD 弹中文候选框。
    #[serde(default = "default_true")]
    pub ime_english: bool,
    /// Darner 低提交内存自动清理防崩安全阀（`DARNER_AUTO_FLUSH`）。默认开。
    #[serde(default = "default_true")]
    pub auto_flush: bool,
    /// 关闭别名池显存共享（`DARNER_ALIAS_SHARE=0` → `LARP_ALIAS_SHARE=0`），用于彻底消除极少数场景下的边缘蓝/绿/紫光（多占约 0.6–1.1 GB 显存）。默认关（自动：<10 GB 开启共享并由 PR #4307 自动清零）。
    #[serde(default)]
    pub disable_alias_share: bool,
    /// 带鱼屏全屏适配模式（原生宽屏铺满 / 16:9 居中黑边 / 全屏拉伸）。
    #[serde(default)]
    pub ultrawide_mode: UltrawideMode,
    /// 光线追踪模式（关闭 / 软件光追 / 硬件光追 DXR，与 F1 `DARNER_MENU_RT` 同步）。
    #[serde(default)]
    pub rt_mode: RtMode,
    /// 智能光追 TLAS 远景剪枝（`LARP_RT_TLAS_PRUNE`，保持近中景 100% 完整光追，仅剪除远景实例提帧）。
    #[serde(default)]
    pub rt_tlas_prune: RtTlasPrune,
    /// 真异步计算队列（`LARP_ASYNC_COMPUTE=1`，独显硬件并行执行计算与光栅化，提帧 +5~12%）。
    #[serde(default)]
    pub async_compute: bool,
    /// 体积云/体积流体中档性能模式（`LARP_VOLUMETRICS_HALF_RATE=1`，隔帧更新 3D 体积密度场，零闪屏省算力）。
    #[serde(default)]
    pub volumetrics_half_rate: bool,
    // ---- F2 / F3 监控与显示 ----
    /// F2 帧率瓶颈诊断顾问（`DARNER_ADVISOR`）。
    #[serde(default)]
    pub advisor: bool,
    /// 监控面板停靠右侧（`DARNER_HUD_SIDE=right`，默认左侧）。
    #[serde(default)]
    pub hud_right: bool,
    /// F3 性能监测面板默认开启（`DARNER_PANEL=1`）。
    #[serde(default)]
    pub panel: bool,
    /// F3 面板背景透明度（`DARNER_PANEL_SEE`: 0 / 25 / 50 / 75）。
    #[serde(default)]
    pub panel_opacity: u8,
    /// F3 子项：帧率与单帧耗时（`DARNER_PANEL_FPS`）。
    #[serde(default = "default_true")]
    pub panel_fps: bool,
    /// F3 子项：主机模式与版本（`DARNER_PANEL_GAME`）。
    #[serde(default = "default_true")]
    pub panel_game: bool,
    /// F3 子项：分辨率/DLSS/光追（`DARNER_PANEL_PICTURE`）。
    #[serde(default = "default_true")]
    pub panel_picture: bool,
    /// F3 子项：GPU 耗时与绘制数（`DARNER_PANEL_GPU`）。
    #[serde(default = "default_true")]
    pub panel_gpu: bool,
    /// F3 子项：游戏内存与显存（`DARNER_PANEL_MEMORY`）。
    #[serde(default = "default_true")]
    pub panel_memory: bool,
    /// F3 子项：CPU 占用与剩余内存（`DARNER_PANEL_CPU`）。
    #[serde(default = "default_true")]
    pub panel_cpu: bool,
    /// F3 子项：硬件信息（`DARNER_PANEL_SPECS`）。
    #[serde(default = "default_true")]
    pub panel_specs: bool,
    /// F3 子项：实时趋势曲线图（`DARNER_PANEL_GRAPHS`）。
    #[serde(default = "default_true")]
    pub panel_graphs: bool,
    /// F3 子项：显示面板自身耗时（`DARNER_PANEL_COST`）。
    #[serde(default)]
    pub panel_cost: bool,
    // ---- F1 光照与阴影补全 ----
    /// 暗部阴影提亮百分比（`DARNER_SHADOW_LIFT`: 0..=100，每档 10% → 0.00..0.30）。
    #[serde(default)]
    pub shadow_lift_pct: u8,
    /// 中性探针补光（`DARNER_PROBE_NEUTRAL`: 开=`0.3`，关=`0`）。
    #[serde(default = "default_true")]
    pub probe_neutral: bool,
    /// 伪反射估算（`DARNER_AMBIENT_SPECULAR`: 开=`1`，关=空）。
    #[serde(default = "default_true")]
    pub ambient_specular: bool,
    /// 雾效亮度上限（`DARNER_AMBIENT_AIR`: `"1"` / `"1.5"` / `"2"` / `""` 无限制）。
    #[serde(default = "default_ambient_air")]
    pub ambient_air: String,
    /// 水体深度光照（`DARNER_WATER_LIGHT=1`，默认关防黑块）。
    #[serde(default)]
    pub water_light: bool,
    /// 跳过人脸重定位与热浪过程（`DARNER_LEAVE_OUT`，默认开推荐）。
    #[serde(default = "default_true")]
    pub skip_face_heat: bool,
    /// 重绘贴图刷新频率（`DARNER_PAINTED_EVERY`: 0=关, 1=每帧, 4=每4帧）。
    #[serde(default)]
    pub painted_every: u8,
    // ---- F1 显存、帧生成与操控补全 ----
    /// 显卡直读游戏内存（`DARNER_INPLACE_VIEW`: 0=关, 1=部分, 2=部分+缓冲）。
    #[serde(default)]
    pub inplace_view: u8,
    /// 显存占用上限 MB（`DARNER_VRAM_BUDGET_MB`: 0=自动, 4096..12288）。
    #[serde(default)]
    pub vram_budget_mb: u32,
    /// 软视图防切镜卡顿（`DARNER_SOFT_VIEWS=copies`，默认开）。
    #[serde(default = "default_true")]
    pub soft_views: bool,
    /// 贴图不等待加载（`DARNER_TEXTURE_NO_WAIT=1`，默认开）。
    #[serde(default = "default_true")]
    pub texture_no_wait: bool,
    /// 跳过大缓冲回拷（`DARNER_WC_NO_BACK=1`，默认开）。
    #[serde(default = "default_true")]
    pub wc_no_back: bool,
    /// 提前深度测试（`DARNER_EARLY_DEPTH=1`，默认开）。
    #[serde(default = "default_true")]
    pub early_depth: bool,
    /// 过场暂停插帧（`DARNER_MOVIE_GATE=1`，默认关）。
    #[serde(default)]
    pub movie_gate: bool,
    /// RTX 40 强开 3X 插帧（`DARNER_FORCE_MFG_RTX40=1`，默认关）。
    #[serde(default)]
    pub force_mfg_rtx40: bool,
    /// 实验性 PC FSR 4（`DARNER_PC_FSR=1`，主要面向 RX 9000 等新 A 卡，默认关）。
    #[serde(default)]
    pub pc_fsr4: bool,
    /// 鼠标锁定窗口（`DARNER_MOUSE_CAPTURE=1`）。
    #[serde(default)]
    pub mouse_capture: bool,
    // ---- F1 高级调试管线补全 ----
    /// 提交中继级数（`DARNER_RELAY`: 2 / 1 / 0）。
    #[serde(default = "default_stage2")]
    pub relay_stage: u8,
    /// 显卡顺序步骤（`DARNER_CARD_STEPS`: 2 / 1 / 0）。
    #[serde(default = "default_stage2")]
    pub card_steps: u8,
    /// 间接绘制批处理（`DARNER_INDIRECT_BATCH`: 2 / 1 / 0）。
    #[serde(default = "default_stage2")]
    pub indirect_batch: u8,
    /// 放置拷贝后直接填充（`DARNER_PLACED_FILLS=1`）。
    #[serde(default)]
    pub placed_fills: bool,
    /// 窄化 GPU 同步屏障（`DARNER_NARROW_BARRIERS=1`）。
    #[serde(default)]
    pub narrow_barriers: bool,
    /// 常量堆原地驻留（`DARNER_PORT_CONSTANTS=1`）。
    #[serde(default)]
    pub port_constants: bool,
    /// 合并提交段数 8（`DARNER_JOIN_PARTS=8`，默认开）。
    #[serde(default = "default_true")]
    pub join_parts: bool,
    /// 异步提交线程（`DARNER_ASYNC_SUBMIT=1`）。
    #[serde(default)]
    pub async_submit: bool,
    /// 显卡比对变更最小缓冲阈值 KB（`DARNER_CARD_BUFFERS_MIN_KB`: 64 / 1024）。
    #[serde(default = "default_card_min_kb")]
    pub card_buffers_min_kb: u32,
    // ---- 与 F1 对齐补齐的实用项 ----
    /// 帧生成后端（自动 / Streamline / NGX，`DARNER_FG_BACKEND` ↔ `menu_style.ini: fg_backend`）。
    #[serde(default)]
    pub fg_backend: FgBackend,
    /// DualSense 自适应扳机（`DARNER_DS_TRIGGERS` ↔ `menu_style.ini: ds_triggers`）。
    #[serde(default = "on_by_default")]
    pub ds_triggers: bool,
    /// 显卡显存总量上限 MB（0=默认，4096..12288，`DARNER_CARD_BUDGET_MB` ↔ `menu_style.ini: card_budget`）。
    #[serde(default)]
    pub card_budget_mb: u32,
    /// 动态模糊（`DARNER_MOTION_BLUR` ↔ `settings.ini: motion_blur`）。
    #[serde(default)]
    pub motion_blur: MotionBlur,
    /// 第一人称视角（`DARNER_FIRST_PERSON` ↔ `settings.ini: first_person`）。
    #[serde(default)]
    pub first_person: bool,
    /// 鼠标视角灵敏度百分比（100 = 1.0x，`DARNER_MOUSE_SENS` ↔ `controls.ini: sensitivity`）。
    #[serde(default = "default_mouse_sens_pct")]
    pub mouse_sensitivity_pct: u16,
    /// 开镜独立灵敏度百分比（100 = 1.0x，`DARNER_ADS_SENS` ↔ `controls.ini: ads_sensitivity`）。
    #[serde(default = "default_mouse_sens_pct")]
    pub ads_sensitivity_pct: u16,
    /// 空手左键直接近战（`DARNER_LMB_MELEE` ↔ `controls.ini: lmb_melee`）。
    #[serde(default)]
    pub lmb_melee: bool,
    /// 飞机鼠标直飞（`DARNER_FLIGHT_MOUSE` ↔ `controls.ini: flight_mouse`）。
    #[serde(default)]
    pub flight_mouse: bool,
    /// 键盘驾驶（`DARNER_KEYBOARD_DRIVING` ↔ `controls.ini: keyboard_driving`，默认开启，WASD 控车）。
    #[serde(default = "default_true")]
    pub keyboard_driving: bool,
    /// 鼠标 Y 轴反转（`DARNER_MOUSE_INVERT_Y` ↔ `controls.ini: invert_y`）。
    #[serde(default)]
    pub mouse_invert_y: bool,
    /// 鼠标滚轮方向反转（`DARNER_WHEEL_INVERT` ↔ `controls.ini: wheel_invert`）。
    #[serde(default)]
    pub wheel_invert: bool,
    // ---- F1 全量剩余项补齐（100% 覆盖 F1 所有 Tab） ----
    /// 原生渲染比例（不开外部超分时生效，`DARNER_SCALING_MODE` ↔ `settings.ini: scaling_mode`）。
    #[serde(default)]
    pub scaling_mode: String,
    /// 伽马亮度（-1=游戏默认，0..=30，默认 15=2.4，`DARNER_GAMMA` ↔ `settings.ini: gamma`）。
    #[serde(default = "default_gamma_unset")]
    pub gamma_level: i8,
    /// 曝光补偿 EV（""=默认 0.0，"-2.0".."+2.0"，`DARNER_EXPOSURE` ↔ `settings.ini: exposure`）。
    #[serde(default)]
    pub exposure_ev: String,
    /// 引擎原生 Fuji3510 去除黄色滤镜（`LARP_FUJI3510=1`，在 D3D12 呈现层执行 16³ 3D LUT，无需 ReShade）。
    #[serde(default)]
    pub fuji3510_deyellow: bool,
    /// 低配畅玩模式：向游戏引擎下发全套低画质参数（阴影/反射/体积云/水面/粒子/BVH/曲面细分=low），最大化原生帧率。
    #[serde(default)]
    pub low_end_playable: bool,
    /// 纯净启动：临时禁用 `mods\` 下全部第三方自定义 DLL 模组。
    #[serde(default)]
    pub disable_all_custom_mods: bool,
    /// NVIDIA DLSS 光线重建（`settings.ini: ray_reconstruction`，使用 `nvngx_dlssd.dll`）。
    #[serde(default)]
    pub dlss_rr: bool,
    /// 强制 16× 各向异性过滤（`LARP_ANISO_16=1`，移植 LMB 动静采样器统一提升 + 默认关锐化，画面立体锐利且无摩尔纹闪烁）。
    #[serde(default = "default_true_opt")]
    pub aniso_16: bool,
    /// VODKA v0.7.3 引擎原生 DLSS 5 神经渲染（`settings.ini: neural_rendering`，仅 NVIDIA RTX，零 ReShade 注入）。
    #[serde(default)]
    pub neural_rendering: bool,
    /// VODKA v0.7.3 引擎原生 DLSS 5 神经渲染工作比例（`settings.ini: neural_rendering_scale`，""/"100%"/"75%"/"50%"）。
    #[serde(default)]
    pub neural_rendering_scale: String,
    /// Intel XeSS 3.0 插帧 + XeLL 倍率（0=关闭，2=2x，3=3x，4=4x；与 NVIDIA Reflex 及 DLSS/FSR 插帧严格互斥）。
    #[serde(default)]
    pub xess_fg_mult: u8,
    /// 游戏自带 TAA（""=自动[开超分自动关]，"0"/"1"/"2"，`DARNER_TAA` ↔ `settings.ini: taa`）。
    #[serde(default)]
    pub taa_mode: String,
    /// HUD 缩放（""=默认，"50%".."150%"，`DARNER_HUD_SCALE` ↔ `settings.ini: hud_scale`）。
    #[serde(default)]
    pub hud_scale: String,
    /// NVAPI 显存虚拟化 CVV（`DARNER_NVAPI_CVV` ↔ `settings.ini: nvapi_cvv`）。
    #[serde(default)]
    pub nvapi_cvv: bool,
    /// 帧生成算法覆写（""=自动按插帧选择，"dlss"/"fsr"/"mvfg"/"ditto"，`DARNER_FRAME_GENERATOR` ↔ `settings.ini: frame_generator`）。
    #[serde(default)]
    pub frame_generator_override: String,
    /// 动态模糊上限（""=默认，"4"/"8"/"12"/"16"/"24"/"32"，`DARNER_MOTION_BLUR_LIMIT` ↔ `settings.ini: motion_blur_limit`）。
    #[serde(default)]
    pub motion_blur_limit: String,
    /// 动态模糊强度（""=默认，"0.25"/"0.5"/"0.75"/"1"/"1.5"/"2"，`DARNER_MOTION_BLUR_SCALE` ↔ `settings.ini: motion_blur_scale`）。
    #[serde(default)]
    pub motion_blur_scale: String,
    /// 垂直同步间隔（""=默认，"0"/"1"/"2"，`DARNER_SYNC_INTERVAL` ↔ `settings.ini: sync_interval`）。
    #[serde(default)]
    pub sync_interval: String,
    /// F1 菜单风格（false=Darner 新版，true=经典面板，`DARNER_MENU_STYLE` ↔ `menu_style.ini: style`）。
    #[serde(default)]
    pub menu_style_classic: bool,
    /// F1 菜单背景透明度（0..=80 步进 10，默认 20，`DARNER_MENU_SEE` ↔ `menu_style.ini: see`）。
    #[serde(default = "default_menu_see_pct")]
    pub menu_see_pct: u8,
    /// F1 菜单字号（""/"small"/"medium"/"large"/"xlarge"，`DARNER_MENU_TEXT` ↔ `menu_style.ini: text`）。
    #[serde(default)]
    pub menu_text_size: String,
    /// NVIDIA 阴影着色器替换（""=默认开启，"0"=跳过 191ecaed66eea3b1 排查阴影异常，`DARNER_NVIDIA_SHADOW_REPLACE` → `LARP_NVIDIA_SHADOW_REPLACE`）。
    #[serde(default)]
    pub nvidia_shadow_replace: String,
    // === 补齐全部游戏内 F1 菜单项，实现 100% 双向同步 ===
    /// HDR 纸白亮度（`settings.ini: hdr_paper_white`，""=默认，"80".."500"）。
    #[serde(default)]
    pub hdr_paper_white: String,
    /// HDR 峰值亮度（`settings.ini: hdr_peak_nits`，""=默认，"400".."4000"）。
    #[serde(default)]
    pub hdr_peak_nits: String,
    /// 超宽屏 HUD 位置（`settings.ini: hud_placement`，""=默认，"centered" / "screen edges"）。
    #[serde(default)]
    pub hud_placement: String,
    /// 暗角特效（`settings.ini: vignette`，""=默认，"on" / "off"）。
    #[serde(default)]
    pub vignette: String,
    /// 胶片颗粒（`settings.ini: film_grain`，""=默认，"on" / "off"）。
    #[serde(default)]
    pub film_grain: String,
    /// 镜头光晕（`settings.ini: lens_flares`，""=默认，"on" / "off"）。
    #[serde(default)]
    pub lens_flares: String,
    /// 第三人称步行视野 FOV（`settings.ini: fov_third_on_foot`，""=默认，"80".."120"）。
    #[serde(default)]
    pub fov_third_on_foot: String,
    /// 第三人称载具视野 FOV（`settings.ini: fov_third_vehicle`，""=默认，"80".."120"）。
    #[serde(default)]
    pub fov_third_vehicle: String,
    /// 第一人称步行视野 FOV（`settings.ini: fov_first_on_foot`，""=默认，"80".."120"）。
    #[serde(default)]
    pub fov_first_on_foot: String,
    /// 第一人称载具视野 FOV（`settings.ini: fov_first_vehicle`，""=默认，"80".."120"）。
    #[serde(default)]
    pub fov_first_vehicle: String,
    /// DualSense 自适应扳机力度（`menu_style.ini: ds_trigger_strength`，""/strong/medium/weak/off）。
    #[serde(default)]
    pub ds_trigger_strength: String,
    /// DualSense 灯条颜色（`menu_style.ini: ds_lightbar`，""/dynamic/off/blue/red/amber/magenta/white）。
    #[serde(default)]
    pub ds_lightbar: String,
    /// DualSense 触觉反馈（`menu_style.ini: ds_haptics`，""/auto/1/0）。
    #[serde(default)]
    pub ds_haptics: String,
    /// DualSense 触觉反馈增益（`menu_style.ini: haptics_gain`，""/0/4/6/8/10/12/14）。
    #[serde(default)]
    pub haptics_gain: String,
    /// F3 性能监控面板（`menu_style.ini: perf_overlay`，""/0/mini/1）。
    #[serde(default)]
    pub perf_overlay: String,
    /// 监控面板缩放（`menu_style.ini: panel_scale`，""/50..150）。
    #[serde(default)]
    pub panel_scale: String,
    /// 监控面板角落位置（`menu_style.ini: panel_corner`，""/top-left/top-right/bottom-left/bottom-right）。
    #[serde(default)]
    pub panel_corner: String,
    /// 监控面板配色（`menu_style.ini: panel_color`，""/black/plum/graphite/navy/petrol/forest/wine/violet/brown/midnight）。
    #[serde(default)]
    pub panel_color: String,
    /// 迷你面板显示详细信息（`menu_style.ini: panel_small_detail`，默认 true）。
    #[serde(default = "default_true_opt")]
    pub panel_small_detail: bool,
    /// 拉伸画面填满屏幕（`menu_style.ini: stretch`，默认 false，保持原生渲染比例不变形）。
    #[serde(default)]
    pub stretch: bool,
    /// 小物体剔除阈值（`settings.ini: small_cull_threshold`，""=默认，"0"/"0.5"/"1"/"2"/"4"，增大可显著减少主城 CPU DrawCall 压力）。
    #[serde(default)]
    pub small_cull_threshold: String,
    /// ReBAR 显存直写（`LARP_HEAP_DIRECT=1`，默认关闭；需 Win11 24H2+ 且 BIOS 开启 Resizable BAR，不支持时自动回退 Copy Queue）。
    #[serde(default)]
    pub heap_direct: bool,
}

fn default_true_opt() -> bool {
    true
}

fn default_ambient_air() -> String {
    "1".to_string()
}

fn default_stage2() -> u8 {
    2
}

fn default_card_min_kb() -> u32 {
    64
}

impl Default for LaunchOptions {
    fn default() -> Self {
        LaunchOptions {
            preset: Preset::Auto,
            texture: TextureQuality::Auto,
            texture_detail: TextureDetail::Auto,
            alias_targets: false,
            heap_twin: false,
            sharpen: Sharpen::Off,
            sharpener: Sharpener::Nis,
            hdr: false,
            upscaler: UpscalerKind::Auto,
            community_perf_opts: true,
            turbo_mode: true,
            series_s_out: SeriesSOut::Native1080,
            dlss_mode: DlssMode::Quality,
            reflex: ReflexMode::Off,
            mip_bias: MipBias::Off,
            ui_language: UiLanguage::Auto,
            // Full HD by default: the title renders at 1280x720 inside instead of 2560x1440
            // (4K, the size a Series X wrote in its settings). Measured on an RTX 4070 SUPER,
            // Series X: about 20 fps in the world at 4K, 24-30 at 1080p.
            resolution: Resolution::P1080,
            custom_width: 1920,
            custom_height: 1080,
            // 默认无边框全屏：主机画面上不该带标题栏和边框（`VICTORY_FULLSCREEN=1`）。
            window: WindowMode::Borderless,
            keyboard: Keyboard::Auto,
            clean_memory: true,
            mouse_keyboard: false,
            log: LogLevel::Default,
            warm_first: false,
            overlay: true,
            auto_a: false,
            frametime_dump: false,
            smooth_motion: false,
            framegen: FrameGen::Off,
            mfg_mode: MfgMode::Auto,
            console: Console::SeriesX,
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::Default,
            serial_translate: false,
            eager_textures: false,
            raytracing: false,
            bvh_stub: true,
            ambient: true,
            ambient_mode: AmbientMode::Estimate,
            read_bounce: false,
            // 默认就开 1 GB：这个引擎在 N 卡上玩几分钟必闪退是已知问题，留给玩家
            // 自己去设置里找解法没有意义。A 卡上这项会自己跳过。
            shader_heap: crate::nvgpu::SHADER_HEAP_1GB,
            skip_bink: false,
            // 默认**关**（v1.2.1 起）：这条是我们自己加的，上游 `play` 的表里没有它。
            // 它把替身的近平面、视场角、曲面法线换成标题自己的，属于「让室内更自然」的增强，
            // 不是修复。v1.2.0 反馈的「阴影/暗部一闪一闪」最先怀疑的就是它——屏幕空间的
            // 估计光有时间累积，喂进去的相机一旦比这一帧慢一拍，暗部就会忽明忽暗。
            // 想要更好的室内观感可以手动打开。
            ambient_precise: false,
            engine_features: EngineFeatures::Auto,
            texture_first: true,
            shadow_quality: ShadowQuality::Auto,
            controls_mode: ControlsMode::Auto,
            tkc_controls: false,
            vehicle_auto_center: false,
            map_key_speed: MapKeySpeed::Medium,
            ime_english: true,
            auto_flush: true,
            disable_alias_share: false,
            ultrawide_mode: UltrawideMode::AutoNative,
            rt_mode: RtMode::Off,
            rt_tlas_prune: RtTlasPrune::Off,
            async_compute: false,
            volumetrics_half_rate: false,
            advisor: false,
            hud_right: false,
            panel: false,
            panel_opacity: 0,
            panel_fps: true,
            panel_game: true,
            panel_picture: true,
            panel_gpu: true,
            panel_memory: true,
            panel_cpu: true,
            panel_specs: true,
            panel_graphs: true,
            panel_cost: false,
            shadow_lift_pct: 0,
            probe_neutral: true,
            ambient_specular: true,
            ambient_air: "1".to_string(),
            water_light: false,
            skip_face_heat: true,
            painted_every: 0,
            inplace_view: 0,
            vram_budget_mb: 0,
            soft_views: true,
            texture_no_wait: true,
            wc_no_back: true,
            early_depth: true,
            movie_gate: false,
            force_mfg_rtx40: false,
            pc_fsr4: false,
            mouse_capture: false,
            relay_stage: 2,
            card_steps: 2,
            indirect_batch: 2,
            placed_fills: false,
            narrow_barriers: false,
            port_constants: false,
            join_parts: true,
            async_submit: false,
            card_buffers_min_kb: 64,
            fg_backend: FgBackend::Auto,
            ds_triggers: true,
            card_budget_mb: 0,
            motion_blur: MotionBlur::Default,
            first_person: false,
            mouse_sensitivity_pct: 100,
            ads_sensitivity_pct: 100,
            lmb_melee: false,
            flight_mouse: false,
            keyboard_driving: true,
            mouse_invert_y: false,
            wheel_invert: false,
            scaling_mode: String::new(),
            gamma_level: -1,
            exposure_ev: String::new(),
            fuji3510_deyellow: false,
            low_end_playable: false,
            disable_all_custom_mods: false,
            dlss_rr: false,
            aniso_16: true,
            neural_rendering: false,
            neural_rendering_scale: String::new(),
            xess_fg_mult: 0,
            taa_mode: String::new(),
            hud_scale: String::new(),
            nvapi_cvv: false,
            frame_generator_override: String::new(),
            motion_blur_limit: String::new(),
            motion_blur_scale: String::new(),
            sync_interval: String::new(),
            menu_style_classic: false,
            menu_see_pct: 20,
            menu_text_size: String::new(),
            nvidia_shadow_replace: String::new(),
            hdr_paper_white: String::new(),
            hdr_peak_nits: String::new(),
            hud_placement: String::new(),
            vignette: String::new(),
            film_grain: String::new(),
            lens_flares: String::new(),
            fov_third_on_foot: String::new(),
            fov_third_vehicle: String::new(),
            fov_first_on_foot: String::new(),
            fov_first_vehicle: String::new(),
            ds_trigger_strength: String::new(),
            ds_lightbar: String::new(),
            ds_haptics: String::new(),
            haptics_gain: String::new(),
            perf_overlay: String::new(),
            panel_scale: String::new(),
            panel_corner: String::new(),
            panel_color: String::new(),
            panel_small_detail: true,
            stretch: false,
            small_cull_threshold: String::new(),
            heap_direct: false,
        }
    }
}

impl LaunchOptions {
    /// 计算带鱼屏原生铺满时安全、8 像素对齐的 `DARNER_NATIVE_SIZE`（高度 ≥ 1440，避免 UI 池剩余过多断言）。
    /// 例如：`2560×1080` → `3408×1440`、`3440×1440` → `3440×1440`、`3840×1600` → `3840×1600`、`5120×1440` → `5120×1440`。
    pub fn ultrawide_native_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.size()?;
        if !self.is_ultrawide() || h == 0 {
            return None;
        }
        let target_h = h.max(1440);
        let scaled_w = ((u64::from(w) * u64::from(target_h) + u64::from(h / 2)) / u64::from(h)) as u32;
        // 8 像素对齐，上限 5120（32:9）
        let aligned_w = ((scaled_w + 4) / 8 * 8).clamp(2560, 5120);
        let aligned_h = ((target_h + 4) / 8 * 8).clamp(1440, 2160);
        Some((aligned_w, aligned_h))
    }

    /// 实际生效的光追模式（兼容旧 `raytracing: bool` 字段与新 `rt_mode` 枚举）。
    pub fn effective_rt(&self) -> RtMode {
        if self.rt_mode != RtMode::Off {
            self.rt_mode
        } else if self.raytracing {
            RtMode::Hardware
        } else {
            RtMode::Off
        }
    }
    /// The display size to report, `None` for VIctory's default (or an out-of-range custom size).
    pub fn size(&self) -> Option<(u32, u32)> {
        match self.resolution {
            Resolution::Custom => self
                .custom_valid()
                .then_some((self.custom_width, self.custom_height)),
            other => other.fixed_size(),
        }
    }

    /// Whether the custom size is one VIctory accepts.
    pub fn custom_valid(&self) -> bool {
        (WIDTH_RANGE.0..=WIDTH_RANGE.1).contains(&self.custom_width)
            && (HEIGHT_RANGE.0..=HEIGHT_RANGE.1).contains(&self.custom_height)
    }

    /// 输出是不是宽高比超过 16:9 的超宽屏（21:9 / 32:9）。
    ///
    /// 标题的 UI 池与 legacy 界面表面是按 16:9 写死的（3840×2160 + 2560×1440 两组），
    /// 输出比 16:9 更宽时它的分配器会断言死：`int3` 在 `+0x56A2AFD`（池装不下）或
    /// `+0x247AF2D`（剩余量检查），进程以 0x80000003 退出。实测 5120×1440 与 3440×1440
    /// 都在这条路上。宽高比留 1.80 的余量，避开 16:10 / 16:9 的轻微取整误差。
    pub fn is_ultrawide(&self) -> bool {
        self.size()
            .is_some_and(|(width, height)| height > 0 && width as f32 / height as f32 > 1.80)
    }

    /// 这一局 DLSS 超分到底开不开。
    ///
    /// 玩家的开关只决定「想不想开」；插帧开着时超分是**必须**的——插帧（DLSS FG / FSR 3 FG）
    /// 没有超分就跑不起来，标题会在启动画面 `__debugbreak`（0x80000003，+0x2219650）。
    /// 所以这里把插帧当成强制项，界面上也是这么显示的。
    pub fn upscaling_on(&self, framegen: FrameGen, dlss_upscaling: bool) -> bool {
        dlss_upscaling && (self.dlss_mode.is_on() || framegen != FrameGen::Off)
    }

    /// The variables the options set: the preset's, then one table row per option that left its
    /// default. The user's own overrides go after these and win.
    pub fn env_pairs(&self) -> Vec<Pair> {
        self.env_pairs_with(self.framegen, false)
    }

    /// [`Self::env_pairs`] with the frame generator already resolved (`Auto` → one of the two)
    /// and told whether this GPU takes DLSS Super Resolution (`VICTORY_DLSS`).
    pub fn env_pairs_with(&self, framegen: FrameGen, dlss_upscaling: bool) -> Vec<Pair> {
        // DLAA 是 NVIDIA 原生渲染：N 卡上 FSR 3 插帧离了 DLSS 的超分就跑不起来（引擎里也这样拒），
        // 所以 N 卡选了 DLAA 就把 FSR 3 当关闭；AMD / Intel 不受 DLAA 影响。
        let framegen = if dlss_upscaling && self.dlss_mode == DlssMode::Dlaa && framegen == FrameGen::Fsr3 {
            FrameGen::Off
        } else {
            framegen
        };
        let mut pairs = self.preset.overrides();
        // 上游 .30.02 的基准组（见 `BENCH_GROUP`）：`play` 自带，`run` 没有，这里补上。
        for (key, value) in BENCH_GROUP {
            pairs.push(((*key).to_string(), (*value).to_string()));
        }
        // 上游 `play` 表的其余各条（见 `PLAY_REST`）：这些是修闪/修乱序的，不是性能项。
        // `play` 路径本来就有，重复写一遍无害；`run` 路径以前完全没有，v1.2.0 的闪就是这里缺的。
        for (key, value) in PLAY_REST {
            pairs.push(((*key).to_string(), (*value).to_string()));
        }
        // 纹理：玩家选的档位优先于预设（高级设置里的手填仍然最后赢）。
        if let Some(percent) = self.texture.percent() {
            pairs.push((TEXTURE_ROOM.to_string(), percent.to_string()));
        }
        // 插帧要额外吃 1.5–2 GB 显存。上游 `play` 自己开插帧时把纹理预算压到 80%
        // （play.rs 里 `VICTORY_TEXTURE_ROOM_PERCENT = "80"`），我们按显存给的档位
        // （12 GB 90%、16 GB+ 92%）会把它盖回去：实测 4070 Ti 12 GB 开插帧跑到
        // 11.8 / 12.0 GB，随后设备移除（0x887A0005）；同一个人不开插帧完全正常。
        // 所以开插帧（含 DLSS 与 AMD FSR 3）时一律压到 80% 以内（8 GB 档的 78% 不动，"省显存" 的 70% 也不抬）。
        if framegen != FrameGen::Off {
            for (key, value) in pairs.iter_mut() {
                if key == TEXTURE_ROOM
                    && let Ok(percent) = value.parse::<u32>()
                    && percent > 80
                {
                    *value = "80".to_string();
                }
            }
        }
        // 锐化：关就不写这一条（引擎默认 0），保持画面原样。
        if self.sharpen != Sharpen::Off {
            pairs.push((SHARPEN.to_string(), format!("{:.2}", self.sharpen.value())));
        }
        if self.sharpener == Sharpener::Cas {
            pairs.push(("DARNER_SHARPENER".to_string(), "cas".to_string()));
        }
        if self.hdr {
            pairs.push(("DARNER_HDR".to_string(), "1".to_string()));
        }
        // 图形堆双胞胎：只有玩家明确打开时才写这一条，默认交给引擎（关）。
        // 够不够格由 UI 侧按 [`heap_twin_ok`]（Windows 24H2）提示，不在这里偷偷决定。
        if self.heap_twin {
            pairs.push((HEAP_TWIN.to_string(), "1".to_string()));
        }
        // Series S 输出分辨率高于 1080p 时（2K / 4K）透传引擎原生尺寸开关（与上游 F1 `S_OUT` 对齐）。
        if self.console == Console::SeriesS {
            match self.series_s_out {
                SeriesSOut::Native1080 => {}
                SeriesSOut::Out1440 => {
                    pairs.push(("DARNER_NATIVE_1440P".to_string(), "1".to_string()));
                }
                SeriesSOut::Out4k => {
                    pairs.push(("DARNER_NATIVE_SIZE".to_string(), "3840x2160".to_string()));
                }
            }
        }
        // 瞬态渲染目标显存复用（Darner ALIAS_TARGETS=2）：默认关，由用户自行开启。
        if self.alias_targets {
            pairs.push((ALIAS_TARGETS.to_string(), "2".to_string()));
        }
        if let Some((w, h)) = self.size() {
            // 这一条同时决定窗口尺寸与标题的输出尺寸；旧版还另写 `VICTORY_OUTPUT`，
            // 这套引擎从来没有读过它（exe 里搜不到），已删除。
            pairs.push((DISPLAY_MODE.to_string(), format!("{w}x{h}")));
        }
        if self.window == WindowMode::Borderless {
            // 标题自己的窗口（玩家看到的那个）靠 `VICTORY_FULLSCREEN=1` 才会铺满屏幕且无边框；
            // 带鱼屏选择「全屏拉伸」时传 `stretch`。
            let fs = if self.is_ultrawide() && self.ultrawide_mode == UltrawideMode::Stretch {
                "stretch"
            } else {
                "1"
            };
            pairs.push((FULLSCREEN.to_string(), fs.to_string()));
        }
        // Darner 原生操控设置：输入设备提示 / 键鼠 / 鼠标锁定 / 载具视角自动回正 / 地图按键速度 / 强制英文输入法。
        if let Some(controls) = self.controls_mode.env_value() {
            pairs.push((CONTROLS.to_string(), controls.to_string()));
        }
        if self.mouse_keyboard {
            pairs.push((MNK.to_string(), "1".to_string()));
        }
        if self.mouse_capture {
            pairs.push(("DARNER_MOUSE_CAPTURE".to_string(), "1".to_string()));
        }
        if self.vehicle_auto_center {
            pairs.push((VEHICLE_AUTO_CENTER.to_string(), "1".to_string()));
        }
        if let Some(speed) = self.map_key_speed.env_value() {
            pairs.push((KEY_STICK_MENU.to_string(), speed.to_string()));
        }
        if self.ime_english {
            pairs.push((IME_ENGLISH.to_string(), "1".to_string()));
        }
        // 低提交内存自动清理防崩安全阀：引擎默认开启，仅关闭时显式写 0。
        if !self.auto_flush {
            pairs.push((AUTO_FLUSH.to_string(), "0".to_string()));
        }
        // 关闭别名池显存共享（LARP_ALIAS_SHARE=0）：仅用户开启兜底开关时显式写 0。
        if self.disable_alias_share {
            pairs.push(("DARNER_ALIAS_SHARE".to_string(), "0".to_string()));
        }
        // ---- F2 / F3 监控面板与 HUD 设置 ----
        if self.advisor {
            pairs.push(("DARNER_ADVISOR".to_string(), "1".to_string()));
        }
        if self.hud_right {
            pairs.push(("DARNER_HUD_SIDE".to_string(), "right".to_string()));
        }
        if self.panel {
            pairs.push(("DARNER_PANEL".to_string(), "1".to_string()));
        }
        if self.panel_opacity > 0 {
            pairs.push(("DARNER_PANEL_SEE".to_string(), self.panel_opacity.to_string()));
        }
        for (on, key) in [
            (self.panel_fps, "DARNER_PANEL_FPS"),
            (self.panel_game, "DARNER_PANEL_GAME"),
            (self.panel_picture, "DARNER_PANEL_PICTURE"),
            (self.panel_gpu, "DARNER_PANEL_GPU"),
            (self.panel_memory, "DARNER_PANEL_MEMORY"),
            (self.panel_cpu, "DARNER_PANEL_CPU"),
            (self.panel_specs, "DARNER_PANEL_SPECS"),
            (self.panel_graphs, "DARNER_PANEL_GRAPHS"),
        ] {
            if !on {
                pairs.push((key.to_string(), "0".to_string()));
            }
        }
        if self.panel_cost {
            pairs.push(("DARNER_PANEL_COST".to_string(), "1".to_string()));
        }
        // ---- F1 光照、显存、帧生成与管线细项 ----
        if self.shadow_lift_pct > 0 {
            let clamped = (self.shadow_lift_pct / 10).min(10);
            let val = match clamped {
                10 => "0.3".to_string(),
                n => format!("{:.2}", f64::from(n) * 0.03),
            };
            pairs.push(("DARNER_SHADOW_LIFT".to_string(), val));
        }
        if !self.probe_neutral {
            pairs.push(("DARNER_PROBE_NEUTRAL".to_string(), "0".to_string()));
        }
        if !self.ambient_specular {
            pairs.push(("DARNER_AMBIENT_SPECULAR".to_string(), "0".to_string()));
        }
        if self.water_light {
            pairs.push(("DARNER_WATER_LIGHT".to_string(), "1".to_string()));
        }
        if !self.skip_face_heat {
            pairs.push(("DARNER_LEAVE_OUT".to_string(), String::new()));
        }
        if self.painted_every > 0 {
            pairs.push(("DARNER_PAINTED_EVERY".to_string(), self.painted_every.to_string()));
        }
        if self.inplace_view > 0 {
            pairs.push(("DARNER_INPLACE_VIEW".to_string(), self.inplace_view.to_string()));
        }
        if self.vram_budget_mb > 0 {
            pairs.push(("DARNER_VRAM_BUDGET_MB".to_string(), self.vram_budget_mb.to_string()));
        }
        if !self.soft_views {
            pairs.push(("DARNER_SOFT_VIEWS".to_string(), "0".to_string()));
        }
        if !self.texture_no_wait {
            pairs.push(("DARNER_TEXTURE_NO_WAIT".to_string(), "0".to_string()));
        }
        if !self.wc_no_back {
            pairs.push(("DARNER_WC_NO_BACK".to_string(), "0".to_string()));
        }
        if !self.early_depth {
            pairs.push(("DARNER_EARLY_DEPTH".to_string(), "0".to_string()));
        }
        if self.movie_gate {
            pairs.push(("DARNER_MOVIE_GATE".to_string(), "1".to_string()));
        }
        if self.force_mfg_rtx40 && self.mfg_mode != MfgMode::Off {
            pairs.push(("DARNER_FORCE_MFG_RTX40".to_string(), "1".to_string()));
        }
        if self.pc_fsr4 {
            pairs.push(("DARNER_PC_FSR".to_string(), "1".to_string()));
        }
        if self.relay_stage != 2 {
            pairs.push((RELAY.to_string(), self.relay_stage.to_string()));
        }
        if self.card_steps != 2 {
            pairs.push(("DARNER_CARD_STEPS".to_string(), self.card_steps.to_string()));
        }
        if self.indirect_batch != 2 {
            pairs.push(("DARNER_INDIRECT_BATCH".to_string(), self.indirect_batch.to_string()));
        }
        if self.placed_fills {
            pairs.push(("DARNER_PLACED_FILLS".to_string(), "1".to_string()));
        }
        if self.narrow_barriers {
            pairs.push(("DARNER_NARROW_BARRIERS".to_string(), "1".to_string()));
        }
        if self.port_constants {
            pairs.push(("DARNER_PORT_CONSTANTS".to_string(), "1".to_string()));
        }
        if !self.join_parts {
            pairs.push(("DARNER_JOIN_PARTS".to_string(), "1".to_string()));
        }
        if self.async_submit {
            pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
        }
        if self.card_buffers_min_kb != 64 {
            pairs.push((
                "DARNER_CARD_BUFFERS_MIN_KB".to_string(),
                self.card_buffers_min_kb.to_string(),
            ));
        }
        let log = match self.log {
            LogLevel::Default => None,
            LogLevel::Warn => Some("warn"),
            LogLevel::Info => Some("info"),
            LogLevel::Debug => Some("debug"),
        };
        if let Some(value) = log {
            pairs.push((LOG.to_string(), value.to_string()));
        }
        if !self.overlay {
            pairs.push((FPS_LINE.to_string(), "0".to_string()));
        }
        // `auto_a` 与 `frametime_dump` 两个旧开关不再写环境变量：这套引擎没有
        // `VICTORY_AUTO_A` / `VICTORY_FRAMETIME_DUMP`（exe 里搜不到），界面里也一并去掉了。
        // 光线追踪：标题自己构建光追结构（F1 里的 RAY TRACING）。
        // 很慢、部分画面有问题，默认关；开了就不再注入下面那条 miss 修复（结构是真的）。
        // 间接光：不开光追时给背光面与室内补一份估计光。`play` 自带 0.8，这里显式写，
        // 让 `run` 路径也有一样的画面；关掉就是标题自己的输出。
        // 海面高度图/位移图的回写：必须开。关掉会让标题的 CPU 物理读到没写过的内存，
        // 表现就是船沉、海面塌下去、**游泳失效**（v1.1.0–v1.1.2 误写成 0，已改回）。
        // 上游 v2026.11.30.02 关的是 `VICTORY_UNIFIED_BACK`（#3838 的写回分类，会让脸和
        // 头发被拉成一点），**不是**这个变量；这个变量引擎默认就是开。
        // 玩家在高级设置里手填 VICTORY_TEXTURE_BACK=0 仍然赢（排错用）。
        pairs.push((TEXTURE_BACK.to_string(), "1".to_string()));
        // 间接光：不开光追时给背光面与室内补一份估计光。`play` 自带 0.8，这里显式写，
        // 让 `run` 路径也有一样的画面；关掉就是标题自己的输出。
        //
        // **它和硬件光追互斥**：这份估计光是光追的替身（界面上就叫「伪光追」），两个一起开
        // 没有意义——引擎里 `ambient.rs::on()` 在 `rays_found()` 为真时就让替身退场了
        // （只剩 `VICTORY_AMBIENT_RT` 那条「亮度带」还动 Resolve/Radiance，我们从不写它）。
        // 所以光追一开，替身连同它的「相机与法线」一起退出环境：界面灰着、参数里也不写，
        // 两边说的是同一件事。玩家存的勾选不动，关掉光追自动恢复。
        let rt = self.effective_rt();
        let ambient = self.ambient && rt == RtMode::Off;
        let ambient_val = if ambient {
            self.ambient_mode.ambient_value()
        } else {
            "0"
        };
        pairs.push((AMBIENT.to_string(), ambient_val.to_string()));
        // 同时下发 `DARNER_AMBIENT`，确保 `play` 路径下也能覆盖 `play::SETTINGS` 里的默认 `0.8`
        // （支持 `constant:0.3` 恒定环境光或显式关闭 `0`）。
        pairs.push(("DARNER_AMBIENT".to_string(), ambient_val.to_string()));
        if ambient {
            if let Some(hold) = self.ambient_mode.hold_value() {
                pairs.push((AMBIENT_HOLD.to_string(), hold.to_string()));
            }
            if !self.ambient_air.trim().is_empty() {
                pairs.push((AMBIENT_AIR.to_string(), self.ambient_air.trim().to_string()));
            }
            if self.ambient_precise {
                pairs.push((AMBIENT_CAMERA.to_string(), "title".to_string()));
                pairs.push((AMBIENT_NORMALS.to_string(), "title".to_string()));
            }
        }
        if self.read_bounce {
            pairs.push((READ_BOUNCE.to_string(), "1".to_string()));
        }
        if self.skip_bink {
            pairs.push((SKIP_BINK.to_string(), "1".to_string()));
        }
        match rt {
            RtMode::Hardware => {
                // 硬件光追（DXR 1.1）：引擎用显卡的 RT 核心建 BLAS/TLAS，并把遍历循环提升成 RayQuery。
                pairs.push(("VICTORY_HW_RT".to_string(), "1".to_string()));
                pairs.push(("VICTORY_COMMIT_FLOOR_MB".to_string(), "512".to_string()));
                pairs.push(("VICTORY_MEMORY_FLOOR_MB".to_string(), "256".to_string()));
            }
            RtMode::Software => {
                // 软件光追（与 F1 `DARNER_MENU_RT=software` 对齐）：构建软件 BVH。
                pairs.push(("VICTORY_BVH_BUILDER".to_string(), "1".to_string()));
            }
            RtMode::Off => {
                // 与 Darner `play::SETTINGS` 对齐：不开光追时射线直接 miss，避免对着空/未建 BVH 跑满遍历循环。
                pairs.push((BVH_MISS.to_string(), "1".to_string()));
                if self.bvh_stub {
                    // 不开光追时跳过 XboxBvhBuilder 无用构建，省 CPU 与上传缓冲（不触发重译）。
                    pairs.push((BVH_STUB.to_string(), "1".to_string()));
                }
            }
        }
        // (接入自 VIctory-NVIDIA) 帧生成。
        match framegen {
            FrameGen::Off => {}
            FrameGen::Auto | FrameGen::Fsr3 => {
                let fsr_val = if self.pc_fsr4 { "4" } else { "1" };
                pairs.push((FSR_FRAMEGEN.to_string(), fsr_val.to_string()));
                if !dlss_upscaling
                    && !pairs
                        .iter()
                        .any(|(k, _)| k == "DARNER_PC_FSR" || k == "VICTORY_PC_FSR")
                {
                    // AMD / Intel 没有 DLSS 超分，通过 PC FidelityFX（DARNER_PC_FSR=1）
                    // 接入官方 AMD FidelityFX 超分 + FSR 3.1 / FSR 4 帧生成。
                    pairs.push(("DARNER_PC_FSR".to_string(), "1".to_string()));
                }
                pairs.push((FRAMEGEN_X.to_string(), "2".to_string()));
                // Darner 底座下 FSR 3 支持并行提交（`DARNER_THIN=1` 或 `DARNER_ASYNC_SUBMIT=1`），
                // 不再强关 `VICTORY_THIN=0`（避免把 20/30 系及 A 卡用户拖回单线程串行翻译）。
                pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
                pairs.push((RELAY.to_string(), "2".to_string()));
                // `DARNER_TEX_PARK_LESS_MB` 在 `session::make_plan` 中按显卡显存动态写入
                // （≤8 GB 显卡 900 MB，避免贴图过早停靠系统内存；其余 2300 MB）。
            }
            FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x => {
                pairs.push((FRAMEGEN.to_string(), "1".to_string()));
                pairs.push((
                    FRAMEGEN_X.to_string(),
                    framegen.multiplier().unwrap_or(2).to_string(),
                ));
                // MFG 解锁器**不在这里写**：它只该给没有原生 DLSS 插帧的卡（20/30 系）。
                // 40/50 原生支持 4x/6x，再加载这个第三方钩子只是多一个会失败的环节——
                // 由 `session::make_plan` 按探测到的能力决定（见那里的注释）。
                // DLSS 插帧走的是「提交线」（relay），不是宿主列表：
                // 引擎会警告 "DLSS Frame Generation needs the line of submissions
                // (VICTORY_THIN=1 or VICTORY_ASYNC_SUBMIT=1)"，THIN=0 会让插帧直接失效。
                // 实测（RTX 3070）保持 THIN=1 + 异步提交，4 倍帧生成才真正出帧。
                pairs.push((THIN.to_string(), "1".to_string()));
                pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
                pairs.push((RELAY.to_string(), "2".to_string()));
                // `VICTORY_STREAMLINE_DIR` 是路径，在 make_plan 里按 victory.exe 的位置解析。
            }
        }
        // DLSS 超分：标题自带的 FSR4 超分在这个主机版本里是坏的（每次超分要 300 ms 量级），
        // 换成 DLSS 是实测最大的一档收益。**不再绑在插帧上**：只要显卡支持、开关打开，
        // 任何输出分辨率都注入（720p 到 4K 都让 DLSS 去降内部分辨率再升回来）。
        //
        // 反过来是绑死的：插帧（DLSS FG / FSR 3 FG）**必须有超分**才跑得起来。缺了它，
        // 标题在启动画面阶段就 `__debugbreak`（0x80000003，+0x2219650），我们自己的机器
        // 2026-11-30 22:20 复现过（2560×1440 + 插帧 + 超分关）。所以插帧开着时超分强制算开，
        // 玩家关不掉它——想完全不要超分，就得把插帧也关掉。
        let upscaling = self.upscaling_on(framegen, dlss_upscaling);
        if upscaling {
            if !pairs.iter().any(|(k, _)| k == DLSS) {
                pairs.push((DLSS.to_string(), "1".to_string()));
            }
            pairs.push((DLSS_MODE.to_string(), self.dlss_mode.value().to_string()));
        }
        // DLSS 模型：不选就是引擎默认，选了就覆盖（引擎只认 default/e/f/j/k/l/m）。
        if self.dlss_preset != DlssPreset::Default {
            pairs.push((DLSS_PRESET.to_string(), self.dlss_preset.value().to_string()));
        }
        // Series X 渲染路径：以前 `run` 路径只写 DISPLAY_MODE 而不传 NATIVE_1440P / RENDER_1080P，
        // 导致 Darner 一直硬扛主机 4K 渲染管线（强机与 A 卡无论怎么调分辨率都锁在 ~16 帧）。
        // 这里按所选输出高度下发对应的 Darner 渲染路径：
        // - ≤1080p 且不开 DLSS 超分 → RENDER_1080P=1（真 1080p 内渲染）
        // - ≤1440p（含 1080p+DLSS / 1440p 原生或 DLSS）→ NATIVE_1440P=1（真 1440p 管线，与 `darner play --res 1440` 一致）
        // - ≥2160p → 保持 4K 管线，并在下方按需放大 RT Heap 与 Scene Pool。
        if self.console == Console::SeriesX
            && let Some((_, height)) = self.size()
        {
            if height <= 1080 && !upscaling {
                pairs.push((RENDER_1080P.to_string(), "1".to_string()));
            } else if height <= 1440 {
                pairs.push((NATIVE_1440P.to_string(), "1".to_string()));
            }
        }
        // 帧率上限：`play` 路径通过 `--fps` 下发，`run` 路径通过 FRAME_INTERVAL_US 下发，两边行为一致。
        if self.fps_cap != FpsCap::Unlimited {
            let us = (1_000_000.0 / f64::from(self.fps_cap.value())).round() as u32;
            pairs.push((FRAME_INTERVAL_US.to_string(), us.to_string()));
        }
        // 4K 原生：标题的两个内存预算（渲染目标堆 2199 MB、场景池 710 MB）是按主机
        // 2560×1440 的场景写死在镜像里的，4K 原生场景装不下，几秒后就在 +0x2219650 的
        // 内存断点退出（退出代码 -2147483645 / 0x80000003）。引擎留了两个开关把它们放大；
        // 实测 5090：6000 MB 仍然不够，8000 MB 能跑，12000 MB 会把标题的分配器惹毛。
        // 只在「4K 且没有 DLSS 超分」时写：开了超分内渲染是 1080p/1440p，堆够用，
        // 白抬会多提交几个 GB 显存。Series S 内渲染只有 720p，用不上，也别写。
        let native_4k = self.console == Console::SeriesX
            && self.size().is_some_and(|(_, height)| height >= 2160)
            && (!upscaling || self.dlss_mode == DlssMode::Dlaa);
        if native_4k {
            pairs.push(("VICTORY_RT_HEAP_MB".to_string(), "8000".to_string()));
            pairs.push(("VICTORY_SCENE_POOL_MB".to_string(), "1600".to_string()));
        }
        // 渲染质量修复：覆盖 profile 与引擎的默认值（`build_env` 里越靠后越优先，
        // 用户的高级覆盖还在这些之后）。只写 `0`：两个开关在引擎里都是「默认开」。
        if self.serial_translate {
            pairs.push((THIN.to_string(), "0".to_string()));
        }
        if self.eager_textures {
            pairs.push((LAZY_TEXTURES.to_string(), "0".to_string()));
        }
        // 不再覆写老 Vice-Tay 遗留的 `PIPELINE_WAIT_MS=100` / `PIPELINE_LOWEST=0` / `SCREEN_WAIT_MS=1500`：
        // Darner 原生用 `THREAD_PRIORITY_LOWEST` + 按需 `PIPELINE_BOOST` 提权，既不跟游戏提交主线程抢核，
        // 也不会因 100ms 截断反复丢 draw 重试；用户如需微调可在高级面板手填覆盖。
        // `play` 在非交互启动时会卡在「预热后自我重启」，关掉它。
        pairs.push((WARMUP_RESTART.to_string(), "0".to_string()));
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Texture LOD Bias 的产品面就是 F1 那 20 档：3 个特殊档 + 17 个固定偏移。
    ///
    /// 这个数目不是拍脑袋——`darner-ref/crates/darner-gpu/src/host/menu.rs` 的
    /// `Item { var: MIP_BIAS, ... }` 里正好 20 个 `values`。哪天上游加了档位，这条断言会先响。
    #[test]
    fn mip_bias_has_exactly_the_twenty_menu_steps() {
        assert_eq!(MipBiasStep::ALL.len(), 17, "固定偏移档");
        assert_eq!(MipBias::ALL.len(), 3, "关 / 自动 / 自动柔和");
        assert_eq!(MipBiasStep::ALL.len() + MipBias::ALL.len(), 20, "合计 20 档");

        // 起点 -3.00、步进 0.25、终点 +1.00，逐个核对，防止手抄错一个数字。
        for (i, step) in MipBiasStep::ALL.iter().enumerate() {
            let want = -3.0 + 0.25 * i as f32;
            let got: f32 = step.value().parse().expect("数值档必须能被引擎解析");
            assert!(
                (got - want).abs() < 0.001,
                "{step:?}: 期望 {want}，实际 {got}"
            );
        }
        assert_eq!(MipBiasStep::ALL[0].value(), "-3");
        assert_eq!(MipBiasStep::ALL[16].value(), "1");
    }

    /// 每一档都能往返（写出去的字符串能被自己读回来），且特殊档不会被当成数值。
    #[test]
    fn mip_bias_values_roundtrip() {
        for step in MipBiasStep::ALL {
            let mode = MipBias::Offset(step);
            assert_eq!(MipBias::from_value(mode.value()), mode, "{step:?}");
            // 引擎写回的是最简形式；带 `+` 的手改版也要认。
            let plus = format!("+{}", step.value()).replace("+-", "-");
            assert_eq!(MipBias::from_value(&plus), mode, "{plus}");
        }
        for mode in MipBias::ALL {
            if mode != MipBias::Off {
                assert_eq!(MipBias::from_value(mode.value()), mode, "{mode:?}");
            }
        }
        // 空字符串 = 关，和引擎 `parse("")` 一致。
        assert_eq!(MipBias::from_value(""), MipBias::Off);
        assert_eq!(MipBias::from_value("  AUTO  "), MipBias::Auto);
        // 非 0.25 步进：引擎读不懂就关，启动器也关，两边一致。
        assert_eq!(MipBias::from_value("-0.13"), MipBias::Off);
    }

    /// REFLEX 三档与引擎 `saved("DARNER_REFLEX")` 的那三个分支逐字对应。
    #[test]
    fn reflex_values_match_the_engine_branches() {
        assert_eq!(ReflexMode::Off.value(), "", "引擎里关是空串");
        assert_eq!(ReflexMode::On.value(), "on");
        assert_eq!(ReflexMode::Boost.value(), "boost");
        for mode in ReflexMode::ALL {
            assert_eq!(ReflexMode::from_value(mode.value()), mode, "{mode:?}");
            assert!(!mode.label().trim().is_empty());
        }
        // 引擎认不出的值按关处理，启动器跟着关，不让两边分叉。
        assert_eq!(ReflexMode::from_value("nonsense"), ReflexMode::Off);
    }

    /// 界面语言只列引擎 `locales/` 里真实存在的标签。
    #[test]
    fn ui_language_tags_are_the_ones_the_engine_ships() {
        assert_eq!(UiLanguage::Auto.value(), "auto");
        assert_eq!(UiLanguage::ZhCn.value(), "zh-CN");
        assert_eq!(UiLanguage::En.value(), "en");
        for lang in UiLanguage::ALL {
            assert_eq!(UiLanguage::from_value(lang.value()), lang, "{lang:?}");
        }
        // 大小写与 `zh` 简写都要能认回来。
        assert_eq!(UiLanguage::from_value("zh-cn"), UiLanguage::ZhCn);
        assert_eq!(UiLanguage::from_value("zh"), UiLanguage::ZhCn);
        assert_eq!(UiLanguage::from_value("EN"), UiLanguage::En);
        assert_eq!(UiLanguage::from_value("fr"), UiLanguage::Auto);
    }

    /// 8 GB 及以下的卡只放行 2x；4x/6x 会把 GPU 拖到 `0x887A0007`。
    ///
    /// 这份阈值不是猜的：RTX 4060 8 GB + Series S + 1440p + 贴图 high + 6x 的实机日志里，
    /// 先 `no frame shown for 18.7 s`（158 线程合计只用 46 ms CPU），随后
    /// `device removed: 0x887A0007`。玩家侧表现就是「像 PPT、卡死一分半、有时崩溃」。
    #[test]
    fn only_two_times_fits_an_eight_gigabyte_card() {
        let eight = 8u64 << 30;
        let sixteen = 16u64 << 30;

        // 8 GB：2x 放行，3x/4x 不放行。
        assert!(multiplier_fits_card(eight, FrameGen::Dlss));
        assert!(multiplier_fits_card(eight, FrameGen::Fsr3));
        assert!(multiplier_fits_card(eight, FrameGen::Off));
        assert!(!multiplier_fits_card(eight, FrameGen::Dlss3x));
        assert!(!multiplier_fits_card(eight, FrameGen::Dlss4x));

        // 12 / 16 GB：全部放行。
        for big in [12u64 << 30, sixteen] {
            for fg in FrameGen::ALL {
                assert!(multiplier_fits_card(big, fg), "{big} 上 {fg:?} 应该放行");
            }
        }

        // 显存读不到（0）：一律放行，不要在探测失败时阉掉功能。
        for fg in FrameGen::ALL {
            assert!(multiplier_fits_card(0, fg), "显存未知时 {fg:?} 应该放行");
        }

        // 边界：正好 9 GiB 算 8 GB 档；多一字节就算上去。
        assert!(!multiplier_fits_card(EIGHT_GB_VRAM_CEIL, FrameGen::Dlss4x));
        assert!(multiplier_fits_card(EIGHT_GB_VRAM_CEIL + 1, FrameGen::Dlss4x));
    }

    /// 8 GB 卡上选 3x/4x 必须是警告色，2x 只作中性建议——这是实测换来的结论。
    #[test]
    fn four_and_six_times_warn_on_an_eight_gigabyte_card() {
        for fast in [FrameGen::Dlss3x, FrameGen::Dlss4x] {
            let (text, warn) = fast.eight_gb_hint();
            assert!(warn, "{fast:?} 应该按警告色显示");
            assert!(text.contains("2x"), "{text}");
        }
        for steady in [FrameGen::Dlss, FrameGen::Fsr3, FrameGen::Auto, FrameGen::Off] {
            let (text, warn) = steady.eight_gb_hint();
            assert!(!warn, "{steady:?} 不该报警告");
            assert!(!text.is_empty());
        }
    }

    /// 4K 原生（没有 DLSS 超分）必须把标题写死的两个内存预算抬上去，否则几秒后
    /// 在 +0x2219650 的内存断点上以 0x80000003 退出；开了超分内渲染不是 4K，不该白抬。
    #[test]
    fn native_4k_raises_the_titles_memory_budgets() {
        let native = LaunchOptions {
            resolution: Resolution::P2160,
            dlss_mode: DlssMode::Off,
            ..LaunchOptions::default()
        };
        let pairs = native.env_pairs_with(FrameGen::Off, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get("VICTORY_RT_HEAP_MB"), Some("8000"));
        assert_eq!(get("VICTORY_SCENE_POOL_MB"), Some("1600"));

        // 开了超分：内渲染 1080p/1440p，主机预算够用，不该多提交几个 GB。
        let upscaled = LaunchOptions {
            resolution: Resolution::P2160,
            ..LaunchOptions::default()
        };
        let pairs = upscaled.env_pairs_with(FrameGen::Off, true);
        assert!(!pairs.iter().any(|(key, _)| key == "VICTORY_RT_HEAP_MB"), "{pairs:?}");
    }

    /// DLAA：原生渲染 + 只做抗锯齿。写 `dlaa`；玩家把超分开关关掉也照样生效；
    /// 4K 下它同样是原生 4K 场景，必须抬预算。
    #[test]
    fn dlaa_is_native_and_gets_the_bigger_budget() {
        let options = LaunchOptions {
            resolution: Resolution::P2160,
            dlss_mode: DlssMode::Dlaa,
            ..LaunchOptions::default()
        };
        assert!(options.upscaling_on(FrameGen::Off, true), "DLAA 本身就是超分的一种");
        let pairs = options.env_pairs_with(FrameGen::Off, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get(DLSS), Some("1"));
        assert_eq!(get(DLSS_MODE), Some("dlaa"));
        assert_eq!(get("VICTORY_RT_HEAP_MB"), Some("8000"), "4K 原生要抬预算");
        assert_eq!(get("VICTORY_SCENE_POOL_MB"), Some("1600"));
    }

    /// DLAA 不能配 FSR 3 插帧（引擎里那条路会在启动画面断言）；DLSS 插帧与 DLAA 兼容。
    #[test]
    fn dlaa_drops_fsr_frame_generation_only() {
        let options = LaunchOptions {
            dlss_mode: DlssMode::Dlaa,
            ..LaunchOptions::default()
        };
        let fsr = options.env_pairs_with(FrameGen::Fsr3, true);
        assert!(
            !fsr.iter().any(|(key, _)| key == FSR_FRAMEGEN),
            "DLAA 下不该写 FSR 3 插帧：{fsr:?}"
        );
        let dlss_fg = options.env_pairs_with(FrameGen::Dlss, true);
        assert!(
            dlss_fg.iter().any(|(key, value)| key == FRAMEGEN && value == "1"),
            "DLSS 插帧应当保留：{dlss_fg:?}"
        );
    }

    /// 超宽屏（21:9 / 32:9）会让标题的 UI 池分配断言死：判定要覆盖自定义尺寸，
    /// 但别误伤 16:10（1.6）和 16:9 的取整误差。
    #[test]
    fn ultrawide_outputs_are_recognised() {
        let custom = |width, height| LaunchOptions {
            resolution: Resolution::Custom,
            custom_width: width,
            custom_height: height,
            ..LaunchOptions::default()
        };
        assert!(custom(5120, 1440).is_ultrawide(), "32:9 应当算超宽");
        assert!(custom(3440, 1440).is_ultrawide(), "21:9 应当算超宽");
        assert!(!custom(2560, 1440).is_ultrawide(), "16:9 不算");
        assert!(!custom(3840, 2160).is_ultrawide(), "4K 16:9 不算");
        assert!(!custom(1920, 1200).is_ultrawide(), "16:10 不算");
        let preset = LaunchOptions {
            resolution: Resolution::P1440,
            ..LaunchOptions::default()
        };
        assert!(!preset.is_ultrawide());
    }

    /// 海面回写必须是开的：关掉它船会沉、游泳失效（v1.1.0–v1.1.2 的回归）。
    #[test]
    fn the_ocean_read_back_stays_on() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        let value = pairs
            .iter()
            .rev()
            .find(|(k, _)| k == TEXTURE_BACK)
            .map(|(_, v)| v.as_str());
        assert_eq!(value, Some("1"), "{pairs:?}");
    }

    /// 伪光追（引擎那层估计光）和硬件光追互斥：光追一开，`AMBIENT` 归零、
    /// `AMBIENT_AIR` / `AMBIENT_CAMERA` / `AMBIENT_NORMALS` 一律不进环境。
    ///
    /// 引擎里同样如此：`ambient.rs::on()` 在 `rays_found()` 为真时只有设了
    /// `VICTORY_AMBIENT_RT=<least>,<most>` 才让替身动 Resolve/Radiance，我们从不写那条。
    /// 所以这两个一起开着是假的——界面灰着、参数里也得是关的，两边说同一件事。
    #[test]
    fn the_ambient_stand_in_yields_to_ray_tracing() {
        // v1.2.1 起「相机与法线」默认关（它上游没有，且是 v1.2.0 阴影闪的头号嫌疑）。
        let plain = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        assert!(
            plain.iter().any(|(k, v)| k == AMBIENT && v == "0.8"),
            "不开光追时替身要开着：{plain:?}"
        );
        assert!(plain.iter().any(|(k, _)| k == AMBIENT_AIR), "{plain:?}");
        assert!(
            !plain.iter().any(|(k, _)| k == AMBIENT_CAMERA || k == AMBIENT_NORMALS),
            "默认不该写这两条：{plain:?}"
        );

        // 手动打开这一档时才写。
        let precise = LaunchOptions {
            ambient_precise: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(
            precise.iter().any(|(k, _)| k == AMBIENT_CAMERA),
            "打开了就该写：{precise:?}"
        );
        assert!(precise.iter().any(|(k, _)| k == AMBIENT_NORMALS), "{precise:?}");

        let rt = LaunchOptions {
            raytracing: true,
            ambient_precise: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(
            rt.iter().any(|(k, v)| k == AMBIENT && v == "0"),
            "开光追后估计光要归零：{rt:?}"
        );
        assert!(
            !rt.iter().any(|(k, _)| k == AMBIENT_AIR
                || k == AMBIENT_CAMERA
                || k == AMBIENT_NORMALS),
            "开光追后替身的其余三条都不该进环境：{rt:?}"
        );
        assert!(rt.iter().any(|(k, _)| k == "VICTORY_HW_RT"), "{rt:?}");
        // 玩家存的勾选不动：关掉光追，替身按原来的设置回来。
        let back = LaunchOptions {
            raytracing: false,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(back.iter().any(|(k, v)| k == AMBIENT && v == "0.8"), "{back:?}");
    }

    /// 上游 .30.02 的基准组必须真的进环境——它只写在 `play` 的 SETTINGS 里，
    /// 我们不开插帧时走 `run`，漏掉就等于白丢 1.7–2.7 fps。
    #[test]
    fn the_bench_group_reaches_the_environment() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        for (key, value) in BENCH_GROUP {
            assert!(
                pairs.iter().any(|(k, v)| k == key && v == value),
                "{key}={value} 不在环境里：{pairs:?}"
            );
        }
        // 这两个刻意不写：CARD_ALL 要按内存分档，UNIFIED_BACK 上游自己撤回了。
        assert!(!pairs.iter().any(|(k, _)| k == CARD_ALL), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_UNIFIED_BACK"), "{pairs:?}");
    }

    /// 「材质优先」默认开（对齐 Darner 原生 24 ms / 追帧开），关闭可切回 16 ms / 关；
    /// 采样标记在 Darner 底座全系默认关（上游 3090 24 GB 实测也更慢）。
    #[test]
    fn texture_first_picks_the_upstream_values() {
        assert!(LaunchOptions::default().texture_first, "默认对齐 Darner 原生 24 ms / 追帧开");
        let opts = LaunchOptions::default();
        assert!(!opts.engine_features.for_vram(8 * 1024 * 1024 * 1024));
        assert!(!opts.engine_features.for_vram(16 * 1024 * 1024 * 1024));
    }

    /// 阴影质量按档位给出 1/2/3；自动按 12 GB 分界（8 GB 给低档，和主机给 S 的取值一致）。
    #[test]
    fn shadow_quality_follows_the_card() {
        let gb = 1024u64 * 1024 * 1024;
        assert_eq!(ShadowQuality::Low.level(8 * gb), 1);
        assert_eq!(ShadowQuality::Medium.level(8 * gb), 2);
        assert_eq!(ShadowQuality::High.level(8 * gb), 3);
        assert_eq!(ShadowQuality::Auto.level(8 * gb), 1, "8 GB 用低档");
        assert_eq!(ShadowQuality::Auto.level(11 * gb), 1);
        assert_eq!(ShadowQuality::Auto.level(12 * gb), 3, "12 GB 起用高档");
        assert_eq!(ShadowQuality::Auto.level(24 * gb), 3);
    }

    /// 交给引擎的那一对必须写对字段与格式：`VICTORY_SETTINGS_SET=0x188:0x1`。
    #[test]
    fn shadow_quality_pair_writes_the_settings_field() {
        let (key, value) = ShadowQuality::High.pair(8 * 1024 * 1024 * 1024);
        assert_eq!(key, "VICTORY_SETTINGS_SET");
        assert_eq!(value, "0x188:0x3");
        let (_, auto_low) = ShadowQuality::Auto.pair(8 * 1024 * 1024 * 1024);
        assert_eq!(auto_low, "0x188:0x1");
    }

    /// 上游 `play` 表里剩下的 26 条也必须真的进环境。
    ///
    /// v1.2.0 只抄了基准组那 8 条，把修闪的这半张表漏了——`run` 路径（不开插帧）因此
    /// 少了「拍完再上屏」「槽位晚翻」「NaN 归零」「提前深度测试」这几层保护。
    #[test]
    fn the_rest_of_the_play_table_reaches_the_environment() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        for (key, value) in PLAY_REST {
            assert!(
                pairs.iter().any(|(k, v)| k == key && v == value),
                "{key}={value} 不在环境里：{pairs:?}"
            );
        }
        // 这几条是「修闪」的核心，单独点名，免得以后被谁删掉。
        for key in [
            "VICTORY_NAN_SCRUB",
            "VICTORY_PRELUDE_UPLOADS",
            "VICTORY_SHOW_NEW_LATER",
            "VICTORY_POOL_SMALL",
            "VICTORY_LEVELS_ON_DEMAND",
            "VICTORY_EARLY_DEPTH",
            "VICTORY_TABLED_REREAD",
        ] {
            assert!(pairs.iter().any(|(k, _)| k == key), "{key} 丢了：{pairs:?}");
        }
    }

    /// CARD_ALL 只在 24 GB 以上的机器上开：16 GB 机器上它会把提交额度吃得更紧。
    #[test]    fn card_all_waits_for_enough_system_memory() {
        assert!(!card_all_for(0));
        assert!(!card_all_for(16));
        assert!(card_all_for(24));
        assert!(card_all_for(64));
    }

    #[test]
    fn the_defaults_set_full_hd_and_a_borderless_window() {
        let pairs = LaunchOptions::default().env_pairs();
        // 画面：标题自己的窗口，没有这两条无边框全屏不会生效。
        assert!(
            pairs.iter().any(|(k, v)| k == DISPLAY_MODE && v == "1920x1080"),
            "{pairs:?}"
        );
        assert_eq!(
            pairs.iter().find(|(k, _)| k == FULLSCREEN).map(|(_, v)| v.as_str()),
            Some("1")
        );
        // 不再强覆写老 Vice-Tay 的管线优先级与等待超时（保持 Darner 原生 LOWEST + BOOST 调度）。
        for key in ["VICTORY_PIPELINE_WAIT_MS", "VICTORY_PIPELINE_LOWEST", "VICTORY_SCREEN_WAIT_MS"] {
            assert!(!pairs.iter().any(|(k, _)| k == key), "{key} 不应默认覆写：{pairs:?}");
        }
    }

    #[test]
    fn every_choice_maps_to_its_variable() {
        let options = LaunchOptions {
            preset: Preset::Quality,
            resolution: Resolution::P1440,
            window: WindowMode::Borderless,
            keyboard: Keyboard::Azerty,
            log: LogLevel::Debug,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(DISPLAY_MODE), Some("2560x1440"));
        assert_eq!(get(LOG), Some("debug"));
        assert_eq!(get("VICTORY_CARD_WINDOWS_MB"), Some("0"));
        assert_eq!(get("VICTORY_TEXTURE_STAGE_MB"), Some("192"));
    }

    #[test]
    fn the_overlay_toggle_drives_the_frame_rate_line() {
        let options = LaunchOptions {
            overlay: false,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(FPS_LINE), Some("0"));
        // 默认开着：不写这一条，引擎自己的默认就是显示。
        assert!(LaunchOptions::default().overlay);
        assert!(!LaunchOptions::default()
            .env_pairs()
            .iter()
            .any(|(k, _)| k == FPS_LINE));
    }

    #[test]
    fn auto_picks_the_generator_the_card_can_run() {
        // 40/50 系有光流加速器 → DLSS 插帧；其余（20/30 系）→ FSR 3 插帧。
        assert_eq!(FrameGen::Auto.resolved(true), FrameGen::Dlss);
        assert_eq!(FrameGen::Auto.resolved(false), FrameGen::Fsr3);
        // 显式选的档不受显卡影响。
        assert_eq!(FrameGen::Fsr3.resolved(true), FrameGen::Fsr3);
        assert_eq!(FrameGen::Dlss.resolved(false), FrameGen::Dlss);
        assert!(FrameGen::ALL.contains(&FrameGen::Auto));
    }

    #[test]
    fn mfg_mode_policy_covers_rtx_20_30_40_50_and_manual_overrides() {
        // RTX 20 / 30（dlss_upscaling=true, dlss_framegen=false, dlss_mfg=false）：默认全部走 MFG。
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss, true, false, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss3x, true, false, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss4x, true, false, false));
        assert!(!MfgMode::Auto.resolve(FrameGen::Fsr3, true, false, false));
        assert!(!MfgMode::Auto.resolve(FrameGen::Off, true, false, false));

        // RTX 40（dlss_upscaling=true, dlss_framegen=true, dlss_mfg=false）：2x 自动关闭 MFG，3x/4x 自动开启。
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss, true, true, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss3x, true, true, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss4x, true, true, false));

        // RTX 50（dlss_mfg=true）：原生多帧，自动关闭 MFG。
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss, true, true, true));
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss3x, true, true, true));
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss4x, true, true, true));

        // 手动开关：强制开启仅对 N 卡 DLSS 插帧生效；强制关闭永远为 false。
        assert!(MfgMode::On.resolve(FrameGen::Dlss, true, true, false));
        assert!(MfgMode::On.resolve(FrameGen::Dlss4x, true, true, true));
        assert!(!MfgMode::On.resolve(FrameGen::Fsr3, true, false, false));
        assert!(!MfgMode::On.resolve(FrameGen::Dlss, false, false, false));
        assert!(!MfgMode::Off.resolve(FrameGen::Dlss, true, false, false));
        assert!(!MfgMode::Off.resolve(FrameGen::Dlss4x, true, true, false));
    }

    #[test]
    fn resolve_framegen_enforces_smooth_motion_mutex_and_amd_pc_fsr() {
        // NVIDIA + Smooth Motion 开启：所有 DLSS 插帧（含 40/50 系 Auto）归 Off；FSR 3 不冲突。
        let sm_dlss = LaunchOptions {
            smooth_motion: true,
            framegen: FrameGen::Dlss4x,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&sm_dlss, true, true, false), FrameGen::Off);

        let sm_auto_40 = LaunchOptions {
            smooth_motion: true,
            framegen: FrameGen::Auto,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&sm_auto_40, true, true, false), FrameGen::Off);
        // 30 系 Auto 落到 FSR 3，不与 Smooth Motion 的 DLSS 互斥项冲突。
        assert_eq!(resolve_framegen(&sm_auto_40, true, false, false), FrameGen::Fsr3);

        // AMD / Intel（dlss_upscaling=false）：FSR 3 与 Auto 均正常生效，不会归零。
        let amd_fsr = LaunchOptions {
            framegen: FrameGen::Fsr3,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&amd_fsr, false, false, false), FrameGen::Fsr3);
        let amd_off = LaunchOptions {
            framegen: FrameGen::Off,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&amd_off, false, false, false), FrameGen::Off);

        // AMD FSR 3 环境变量：下发 DARNER_PC_FSR=1 与 VICTORY_FSR_FRAMEGEN=1（或 pc_fsr4=true 时为 4）。
        let amd_pairs = amd_fsr.env_pairs_with(FrameGen::Fsr3, false);
        assert!(amd_pairs.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v == "1"));
        assert!(amd_pairs.iter().any(|(k, v)| k == FSR_FRAMEGEN && v == "1"));
        let amd_fsr4 = LaunchOptions {
            framegen: FrameGen::Fsr3,
            pc_fsr4: true,
            ..LaunchOptions::default()
        };
        let amd_pairs4 = amd_fsr4.env_pairs_with(FrameGen::Fsr3, false);
        assert!(amd_pairs4.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v == "1"));
        assert!(amd_pairs4.iter().any(|(k, v)| k == FSR_FRAMEGEN && v == "4"));
    }

    /// 新底座采样标记（`SAMPLED_MARKS`）：Darner 上游实测全系默认关闭（连 3090 24 GB 都慢 10 ms/帧）。
    #[test]
    fn engine_features_follow_vram() {
        assert!(!EngineFeatures::Auto.for_vram(8 * 1024 * 1024 * 1024));
        assert!(!EngineFeatures::Auto.for_vram(0), "探测不到显存按关处理");
        assert!(!EngineFeatures::Auto.for_vram(12 * 1024 * 1024 * 1024));
        assert!(!EngineFeatures::Auto.for_vram(16 * 1024 * 1024 * 1024));
        assert!(EngineFeatures::On.for_vram(0), "手动开就开");
        assert!(!EngineFeatures::Off.for_vram(24 * 1024 * 1024 * 1024));
    }

    /// Darner 贴图分辨率挡位与瞬态目标复用开关。
    #[test]
    fn darner_texture_detail_and_alias_targets_work() {
        assert_eq!(TextureDetail::Auto.env_value(8 * 1024 * 1024 * 1024), Some("medium"));
        assert_eq!(TextureDetail::Auto.env_value(12 * 1024 * 1024 * 1024), None);
        assert_eq!(TextureDetail::Auto.env_value(0), None);
        assert_eq!(TextureDetail::Medium.env_value(16 * 1024 * 1024 * 1024), Some("medium"));
        assert_eq!(TextureDetail::Full.env_value(8 * 1024 * 1024 * 1024), None);

        // ALIAS_TARGETS=2 默认关闭，手动打开时写入 "2"。
        let off = LaunchOptions::default().env_pairs_with(FrameGen::Off, true);
        assert!(!off.iter().any(|(k, _)| k == ALIAS_TARGETS));
        assert!(off.iter().any(|(k, v)| k == "VICTORY_TEX_PARK" && v == "1"));
        assert!(!off.iter().any(|(k, _)| k == "VICTORY_UAV_FOLD"));

        let on = LaunchOptions {
            alias_targets: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(on.iter().any(|(k, v)| k == ALIAS_TARGETS && v == "2"));

        // BVH_STUB=1：默认开启（不开光追时省每帧 320+ 次无效派发）；手动关掉或开启光追时自动停用。
        assert!(off.iter().any(|(k, v)| k == BVH_STUB && v == "1"));
        let stub_off = LaunchOptions {
            bvh_stub: false,
            raytracing: false,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(!stub_off.iter().any(|(k, _)| k == BVH_STUB));
        let stub_with_rt = LaunchOptions {
            bvh_stub: true,
            raytracing: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(!stub_with_rt.iter().any(|(k, _)| k == BVH_STUB));
    }

    #[test]
    fn only_rtx_40_and_50_take_dlss_frame_generation() {
        assert!(!dlss_framegen_capable("NVIDIA GeForce RTX 3070"));
        assert!(!dlss_framegen_capable("NVIDIA GeForce RTX 2080 Ti"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 4060 Laptop GPU"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 4070 SUPER"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 5080"));
    }

    #[test]
    fn an_nvidia_card_upscales_with_dlss_whatever_the_generator() {
        let options = LaunchOptions {
            framegen: FrameGen::Auto,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Fsr3, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(DLSS), Some("1"));
        // 默认质量档：8 GB 以上的卡实测质量档更清楚，帧数不变（瓶颈在提交线程）。
        assert_eq!(get(DLSS_MODE), Some("quality"));
        // FSR 3 的那些变量还在（插帧仍由 FidelityFX 做）。
        assert_eq!(get(FSR_FRAMEGEN), Some("1"));
        // 关掉插帧也照样超分：超分和插帧现在是两个独立开关（2026-12-01a 起）。
        let off = options.env_pairs_with(FrameGen::Off, true);
        assert!(
            off.iter().any(|(k, v)| k == DLSS && v == "1"),
            "关插帧不该关掉超分：{off:?}"
        );
        // 玩家自己把超分开关关掉、但插帧还开着：超分照样写进去——插帧没有超分会在启动
        // 画面把标题断言死（0x80000003）。想真的不要超分，只能连插帧一起关。
        let manual = LaunchOptions {
            dlss_mode: DlssMode::Off,
            ..LaunchOptions::default()
        };
        let manual = manual.env_pairs_with(FrameGen::Fsr3, true);
        assert!(
            manual.iter().any(|(k, v)| k == DLSS && v == "1"),
            "插帧开着时超分必须强制打开：{manual:?}"
        );
        // 两个都关：两个变量都不写。
        let neither = manual_with_no_framegen();
        assert!(
            !neither.iter().any(|(k, _)| k == DLSS || k == DLSS_MODE),
            "{neither:?}"
        );
        // 非 N 卡（dlss_upscaling=false）也不写这两个变量。
        let no_dlss = options.env_pairs_with(FrameGen::Fsr3, false);
        assert!(!no_dlss.iter().any(|(k, _)| k == DLSS || k == DLSS_MODE), "{no_dlss:?}");
    }

    /// 超分关 + 插帧关：这才是「就要原生画面」的那一档，任何超分变量都不该出现。
    fn manual_with_no_framegen() -> Vec<Pair> {
        let options = LaunchOptions {
            dlss_mode: DlssMode::Off,
            framegen: FrameGen::Off,
            ..LaunchOptions::default()
        };
        options.env_pairs_with(FrameGen::Off, true)
    }

    /// 把每一个开关都打开、每个枚举都选一个非默认值，生成一次环境变量表：
    /// 不 panic、不出现空值、不出现「同一个键写两遍还互相矛盾」。
    #[test]
    fn every_switch_at_once_still_makes_one_sane_table() {
        let options = LaunchOptions {
            preset: Preset::Tuned,
            resolution: Resolution::P1080,
            window: WindowMode::Borderless,
            framegen: FrameGen::Dlss4x,
            texture: TextureQuality::High,
            sharpen: Sharpen::Crisp,
            dlss_mode: DlssMode::Quality,
            dlss_preset: DlssPreset::K,
            fps_cap: FpsCap::Sixty,
            console: Console::SeriesX,
            serial_translate: true,
            eager_textures: true,
            raytracing: true,
            mouse_keyboard: true,
            engine_features: EngineFeatures::On,
            clean_memory: true,
            warm_first: true,
            smooth_motion: true,
            log: LogLevel::Debug,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Dlss4x, true);
        assert!(!pairs.is_empty());
        for (key, value) in &pairs {
            assert!(
                key.starts_with("VICTORY_") || key.starts_with("DARNER_"),
                "{key}"
            );
            assert!(!value.trim().is_empty(), "{key} 是空值");
        }
        // `VICTORY_SHARPEN` 和 `VICTORY_DLSS` 都必须真的写进去。
        assert!(pairs.iter().any(|(k, v)| k == SHARPEN && v == "0.70"), "{pairs:?}");
        assert!(pairs.iter().any(|(k, v)| k == DLSS && v == "1"), "{pairs:?}");
        // 超分和锐化各自只该写一次；`VICTORY_THIN` 故意不查——串行翻译和插帧
        // 会各写一次（后者要 1、前者要 0），谁在后谁生效，这是已知的互斥关系。
        for key in [DLSS, DLSS_MODE, SHARPEN] {
            let values: Vec<&str> = pairs
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .collect();
            assert!(
                values.len() <= 1 || values.windows(2).all(|w| w[0] == w[1]),
                "{key} 被写了互相矛盾的值：{values:?}"
            );
        }
    }

    #[test]
    fn the_render_repairs_are_switches_of_their_own() {
        let options = LaunchOptions {
            serial_translate: true,
            eager_textures: true,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let last = |name: &str| {
            pairs
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(last(THIN), Some("0"));
        assert_eq!(last(LAZY_TEXTURES), Some("0"));
        // 默认开启 Darner 并行录制（VICTORY_THIN=1）与懒复制（不写 LAZY_TEXTURES=0）。
        let defaults = LaunchOptions::default().env_pairs();
        let def_last = |name: &str| {
            defaults
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(def_last(THIN), Some("1"));
        assert!(!defaults.iter().any(|(k, _)| k == LAZY_TEXTURES), "{defaults:?}");
        // Darner 底座下 FSR 3 支持并行提交，不再强写 THIN=0，同时显式给 2x 倍率与 TEX_PARK 预留。
        let fsr = LaunchOptions {
            framegen: FrameGen::Fsr3,
            ..LaunchOptions::default()
        }
        .env_pairs();
        assert!(
            !fsr.iter().any(|(k, v)| k == THIN && v == "0"),
            "Darner FSR 3 不应再强关并行翻译：{fsr:?}"
        );
        assert!(
            fsr.iter().any(|(k, v)| k == FRAMEGEN_X && v == "2"),
            "FSR 3 应显式传递 2x 倍率：{fsr:?}"
        );
    }

    /// Darner 并行提交 15 项 + Series X 分辨率真渲染路径 + 新操控与自动防崩安全阀。
    #[test]
    fn darner_perf_path_and_controls_reach_environment() {
        // 1080p 不开 DLSS（如 A 卡）→ RENDER_1080P=1；1440p → NATIVE_1440P=1；4K → 两者都不设。
        let amd_1080 = LaunchOptions {
            resolution: Resolution::P1080,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(amd_1080.iter().any(|(k, v)| k == RENDER_1080P && v == "1"));
        assert!(!amd_1080.iter().any(|(k, _)| k == NATIVE_1440P));
        // Darner 核心提交中继项必须全在。
        for key in [
            "VICTORY_THIN",
            "VICTORY_JOIN_PARTS",
            "VICTORY_RELAY",
            "VICTORY_RELAY_COPY",
            "VICTORY_WIDE_BACK",
            "VICTORY_INDIRECT_WINDOW",
            "VICTORY_UPLOAD_AHEAD",
            "VICTORY_SHOW_AFTER",
            "VICTORY_MAP_THREADS",
            "VICTORY_TEXTURE_NO_WAIT",
        ] {
            assert!(amd_1080.iter().any(|(k, _)| k == key), "{key} 缺失");
        }
        let amd_1440 = LaunchOptions {
            resolution: Resolution::P1440,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(amd_1440.iter().any(|(k, v)| k == NATIVE_1440P && v == "1"));
        assert!(!amd_1440.iter().any(|(k, _)| k == RENDER_1080P));
        let amd_4k = LaunchOptions {
            resolution: Resolution::P2160,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(!amd_4k.iter().any(|(k, _)| k == NATIVE_1440P || k == RENDER_1080P));

        // 操控设置 + 防崩安全阀默认值与自定义值。
        assert!(amd_1080.iter().any(|(k, v)| k == IME_ENGLISH && v == "1"));
        assert!(!amd_1080.iter().any(|(k, _)| k == AUTO_FLUSH), "默认开启不需写 0");
        let custom = LaunchOptions {
            controls_mode: ControlsMode::DualSense,
            vehicle_auto_center: true,
            map_key_speed: MapKeySpeed::Fast,
            ime_english: false,
            auto_flush: false,
            fps_cap: FpsCap::Sixty,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(custom.iter().any(|(k, v)| k == CONTROLS && v == "dualsense"));
        assert!(custom.iter().any(|(k, v)| k == VEHICLE_AUTO_CENTER && v == "1"));
        assert!(custom.iter().any(|(k, v)| k == KEY_STICK_MENU && v == "0.75"));
        assert!(!custom.iter().any(|(k, _)| k == IME_ENGLISH));
        assert!(custom.iter().any(|(k, v)| k == AUTO_FLUSH && v == "0"));
        assert!(custom.iter().any(|(k, v)| k == FRAME_INTERVAL_US && v == "16667"));
    }

    #[test]
    fn quality_is_exactly_mains_quality_set() {
        let quality = Preset::Quality.overrides();
        let expected: Vec<Pair> = jiangche_core::run::QUALITY
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        assert_eq!(quality, expected);
        assert_eq!(quality.len(), 3);
    }

    /// 光追开关现在走**硬件 DXR 1.1**：开 = `VICTORY_HW_RT=1`，且不再写标题的
    /// `VICTORY_BVH_BUILDER`（两个都写时引擎会把 builder 关掉，白白多一条旧路径）。
    #[test]
    fn raytracing_is_the_hardware_one() {
        let rt = LaunchOptions {
            raytracing: true,
            ..LaunchOptions::default()
        };
        let pairs = rt.env_pairs_with(FrameGen::Off, false);
        assert!(pairs.iter().any(|(k, v)| k == "VICTORY_HW_RT" && v == "1"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_BUILDER"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_MISS"), "{pairs:?}");
        // 默认关：不注入光追，同时自动补齐 VICTORY_BVH_MISS=1（与 Darner play::SETTINGS 对齐）。
        let off = LaunchOptions::default();
        let pairs = off.env_pairs_with(FrameGen::Off, false);
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_HW_RT"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_BUILDER"), "{pairs:?}");
        assert!(pairs.iter().any(|(k, v)| k == "VICTORY_BVH_MISS" && v == "1"), "{pairs:?}");
    }

    /// 开插帧时，纹理预算不能高于 80%：插帧要额外吃 1.5–2 GB。
    /// 依据（2026-11-30）：4070 Ti 12 GB 开插帧，90% + 帧生成跑到 11.8 / 12.0 GB，
    /// 随后设备移除（0x887A0005）；不开插帧同一个人完全正常。
    #[test]
    fn frame_generation_keeps_a_fifth_of_the_card() {
        let get = |options: &LaunchOptions, framegen| {
            options
                .env_pairs_with(framegen, true)
                .into_iter()
                .filter(|(key, _)| key == TEXTURE_ROOM)
                .last()
                .map(|(_, value)| value.parse::<u32>().expect("a number"))
        };
        // 12 GB 档：不开插帧 90%，开插帧压到 80%。
        let twelve = LaunchOptions {
            preset: Preset::Safe12,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&twelve, FrameGen::Off), Some(80));
        assert_eq!(get(&twelve, FrameGen::Dlss), Some(80));
        assert_eq!(get(&twelve, FrameGen::Dlss4x), Some(80));
        // 16 GB+ 档同理。
        let sixteen = LaunchOptions {
            preset: Preset::Safe16,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&sixteen, FrameGen::Off), Some(92));
        assert_eq!(get(&sixteen, FrameGen::Dlss), Some(80));
        // 8 GB 档沿用 Darner 默认的 80%（TEX_PARK=1 接管溢出）。
        let eight = LaunchOptions {
            preset: Preset::Safe8,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&eight, FrameGen::Dlss), Some(80));
        // 玩家自己选「省显存」70% 也不抬到 80%。
        let save = LaunchOptions {
            preset: Preset::Safe12,
            texture: TextureQuality::Save,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&save, FrameGen::Dlss), Some(70));
        // 关插帧时保持原档。
        assert_eq!(get(&save, FrameGen::Off), Some(70));
    }

    /// 玩家在「纹理」里选的档位要盖过预设：这是给不愿意写高级设置的人准备的入口。
    #[test]
    fn the_texture_choice_wins_over_the_preset() {
        let mut options = LaunchOptions {
            texture: TextureQuality::High,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(
            pairs
                .iter()
                .any(|(key, value)| key == TEXTURE_ROOM && value == "86"),
            "高 = 86%"
        );
        options.texture = TextureQuality::Ultra;
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(pairs.iter().any(|(key, value)| key == TEXTURE_ROOM && value == "92"));
        // 自动 = 跟随预设，不额外写一条。
        options.texture = TextureQuality::Auto;
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(!pairs.iter().any(|(key, _)| key == TEXTURE_ROOM));
    }

    #[test]
    fn the_8_gb_preset_cuts_the_card_reserves_below_the_profiles() {
        let pairs = Preset::LowVram.overrides();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
        };
        let profile = |name: &str| {
            jiangche_core::run::TUNED
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("in the tuned set")
        };
        for name in ["VICTORY_CARD_WINDOWS_MB", "VICTORY_CARD_BUFFERS_MB"] {
            let low = get(name).expect("set by the preset");
            assert!(
                low < profile(name),
                "{name}: {low} is not below the profile"
            );
        }
        // 纹理上限不再由预设写：这套引擎不读 `VICTORY_TEXTURE_MAX_SIZE`。
        assert_eq!(get("VICTORY_TEXTURE_MAX_SIZE"), None);
        // The texture room is not in the tuned set any more: the preset sits below VIctory's default (90).
        assert!(get("VICTORY_TEXTURE_ROOM_PERCENT").expect("set by the preset") < 90);
        assert!(Preset::ALL.contains(&Preset::LowVram));
    }

    #[test]
    fn the_12_gb_preset_sits_between_fast_and_the_8_gb_one() {
        let value = |preset: Preset, name: &str| {
            preset
                .overrides()
                .into_iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("set by the preset")
        };
        let fast = |name: &str| {
            jiangche_core::run::TUNED
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("in the tuned set")
        };
        for name in ["VICTORY_CARD_WINDOWS_MB", "VICTORY_CARD_BUFFERS_MB"] {
            let mid = value(Preset::MidVram, name);
            // Fast's windows are 1024 MB too, since the Vice-Tay set: the buffers carry the difference.
            assert!(mid <= fast(name), "{name}: {mid} is above Fast");
            assert!(
                mid > value(Preset::LowVram, name),
                "{name}: {mid} is not above 8 GB"
            );
        }
        // 同上：12 GB 档也不再写这条无效的纹理上限。
        assert!(
            !Preset::MidVram
                .overrides()
                .iter()
                .any(|(k, _)| k == "VICTORY_TEXTURE_MAX_SIZE"),
            "12 GB 档不该再写引擎不读的纹理上限"
        );
        assert!(Preset::ALL.contains(&Preset::MidVram));
    }

    #[test]
    fn a_custom_size_is_checked_against_victorys_bounds() {
        let mut options = LaunchOptions {
            resolution: Resolution::Custom,
            custom_width: 1366,
            custom_height: 768,
            // Windowed here so that the nothing-set check below stays about the size alone.
            window: WindowMode::Windowed,
            ..LaunchOptions::default()
        };
        assert_eq!(options.size(), Some((1366, 768)));
        options.custom_width = 100;
        assert_eq!(options.size(), None);
        assert!(!options.env_pairs().iter().any(|(k, _)| k == DISPLAY_MODE));
        options.custom_width = 1366;
        options.custom_height = 5000;
        assert!(!options.custom_valid());
    }

    #[test]
    fn the_legend_shows_the_keys_of_the_layout() {
        assert_eq!(Keyboard::Azerty.move_keys(), "Z Q S D");
        assert_eq!(Keyboard::Qwerty.move_keys(), "W A S D");
        assert!(Keyboard::Auto.move_keys().contains("AZERTY"));
        assert!(Keyboard::Qwertz.shoulder_keys().contains("Y C"));
    }

    /// Names the launcher offers that the **old** Vice-Tay tree in `third_party/victory` does not
    /// read. `third_party` is not the engine we ship any more (that one is `vn-src`, the upstream
    /// `play` line): `VICTORY_FPS_LINE` is read there (`host/menu.rs`), it is only missing from the
    /// stale tree this test can see. `VICTORY_TEXTURE_MAX_SIZE` is read by neither.
    const UNREAD_BY_VICE_TAY: [&str; 14] = [
        "VICTORY_FPS_LINE",
        // 只在新底座的 victory-hle/src/modules/icon.rs 里读。
        "VICTORY_ICON",
        // Darner 原生 NIS 锐化（third_party/victory 是旧底座，没有）。
        "VICTORY_SHARPEN",
        // Darner 原生贴图分辨率挡位与瞬态目标显存复用（由引擎自动映射 DARNER_*）。
        "VICTORY_TEXTURE_QUALITY",
        "VICTORY_ALIAS_TARGETS",
        // 移植自 Foxhound PR #418 的光追构建空实现开关。
        "VICTORY_BVH_STUB",
        // Darner 原生分辨率路径、帧间隔与操控/防崩安全阀。
        "VICTORY_NATIVE_1440P",
        "VICTORY_RENDER_1080P",
        "VICTORY_FRAME_INTERVAL_US",
        "VICTORY_CONTROLS",
        "VICTORY_VEHICLE_AUTO_CENTER",
        "VICTORY_KEY_STICK_MENU",
        "VICTORY_IME_ENGLISH",
        "VICTORY_AUTO_FLUSH",
    ];

    #[test]
    fn every_variable_an_option_names_exists_in_victorys_sources() {
        let victory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("third_party")
            .join("victory")
            .join("crates");
        if !victory.is_dir() {
            return;
        }
        let mut sources = String::new();
        collect_rs(&victory, &mut sources);
        let preset_names: Vec<String> = Preset::Quality
            .overrides()
            .into_iter()
            .chain(Preset::LowVram.overrides())
            .chain(Preset::MidVram.overrides())
            .map(|(k, _)| k)
            .collect();
        for name in ENV_NAMES
            .iter()
            .copied()
            .chain(preset_names.iter().map(String::as_str))
        {
            if UNREAD_BY_VICE_TAY.contains(&name) {
                continue;
            }
            assert!(
                sources.contains(&format!("\"{name}\"")),
                "{name} is read nowhere in third_party/victory"
            );
        }
    }

    fn collect_rs(dir: &Path, into: &mut String) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                into.push_str(&text);
            }
        }
    }
    #[test]
    fn the_display_size_follows_the_resolution() {
        let display = |resolution| {
            LaunchOptions {
                resolution,
                ..LaunchOptions::default()
            }
            .env_pairs()
            .into_iter()
            .find(|(k, _)| k == DISPLAY_MODE)
            .map(|(_, v)| v)
        };
        assert_eq!(display(Resolution::P1080).as_deref(), Some("1920x1080"));
        assert_eq!(display(Resolution::P720).as_deref(), Some("1280x720"));
        assert_eq!(display(Resolution::P900).as_deref(), Some("1600x900"));
        // 「默认」不写这一条，由引擎自己决定。
        assert_eq!(display(Resolution::Default), None);
    }

    #[test]
    fn a_new_launcher_plays_in_full_hd() {
        let pairs = LaunchOptions::default().env_pairs();
        assert!(
            pairs.iter().any(|(k, v)| k == DISPLAY_MODE && v == "1920x1080"),
            "{pairs:?}"
        );
    }

    #[test]
    fn ambient_modes_and_read_bounce_emit_expected_darner_vars() {
        let hold = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Hold,
            read_bounce: true,
            ..LaunchOptions::default()
        };
        let pairs = hold.env_pairs_with(FrameGen::Off, true);
        let get = |k: &str| pairs.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("DARNER_AMBIENT"), Some("0.8"));
        assert_eq!(get(AMBIENT_HOLD), Some("0.6"));
        assert_eq!(get(READ_BOUNCE), Some("1"));

        let constant = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Constant,
            ..LaunchOptions::default()
        };
        let pairs = constant.env_pairs_with(FrameGen::Off, true);
        let get = |k: &str| pairs.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("DARNER_AMBIENT"), Some("constant:0.3"));
        assert_eq!(get(AMBIENT), Some("constant:0.3"));
        assert_eq!(get(AMBIENT_HOLD), None);
        assert_eq!(get(READ_BOUNCE), None);
    }

    /// 锐化算法只剩 NIS：老设置里的 `cas` 要归一，界面也不该再给出第二个选项。
    #[test]
    fn the_sharpener_is_always_nis() {
        assert_eq!(Sharpener::ALL, [Sharpener::Nis], "只留一个选项");
        assert_eq!(Sharpener::Cas.normalized(), Sharpener::Nis, "老值归一成 NIS");
        assert_eq!(Sharpener::Nis.normalized(), Sharpener::Nis);
        assert_eq!(Sharpener::Cas.env_value(), "", "不再往引擎写 cas");
        assert_eq!(Sharpener::default(), Sharpener::Nis);
        // 老 settings.toml 里的 "cas" 仍要能反序列化（不然整个设置文件读不出来），
        // 但值会被 `normalized()` 收成 NIS。
        let old: Sharpener = serde_json::from_str("\"cas\"").expect("旧值要能读");
        assert_eq!(old.normalized(), Sharpener::Nis);
    }

    /// 图形堆双胞胎只在 Windows 11 24H2（build 26100）及以上才可能有收益。
    ///
    /// 版本不够时引擎建不出副本、却已经把图形堆换成受内核监视的私有内存，只剩开销。
    #[test]
    fn the_heap_twin_needs_windows_11_24h2_and_a_real_upload_heap() {
        let yes = Ok(true);
        let no = Ok(false);
        let unknown = Err("没有设备".to_string());

        assert!(!heap_twin_ok(None, yes.clone()), "读不到版本时不开");
        assert!(!heap_twin_ok(Some(22_631), yes.clone()), "Win11 23H2 不够：upload heap 要 24H2");
        assert!(!heap_twin_ok(Some(26_099), yes.clone()), "26100 前一版不够");
        assert!(heap_twin_ok(Some(26_100), yes.clone()), "24H2 + 有 upload heap 才行");
        assert!(heap_twin_ok(Some(26_200), yes.clone()));
        assert!(heap_twin_ok(Some(27_000), yes), "以后的新版本当然也算");

        // 版本够了但机器说「没有」：BIOS 里 ReBAR 关着，或卡本身不支持。
        // 这一条正是只看版本会放过的那种误判。
        assert!(!heap_twin_ok(Some(26_100), no.clone()), "24H2 但没有 upload heap：不开");
        assert!(!heap_twin_ok(Some(27_000), no), "再新的系统也一样");
        // 查不到答案时也不开：宁可少开，也不要让玩家白付写缺页的开销。
        assert!(!heap_twin_ok(Some(26_100), unknown), "查不到就不开");

        assert_eq!(WIN_11_24H2_BUILD, 26_100, "与引擎 resource::SHARE_FROM_BUILD 一致");
    }

    /// 默认不下发这一条：交回引擎的默认（关）。
    #[test]
    fn the_heap_twin_is_not_sent_unless_asked() {
        let opts = LaunchOptions::default();
        assert!(!opts.heap_twin, "默认关");
        let pairs = opts.env_pairs_with(FrameGen::Off, true);
        assert!(
            !pairs.iter().any(|(k, _)| k == HEAP_TWIN),
            "默认不该写 VICTORY_HEAP_TWIN"
        );

        let mut on = LaunchOptions::default();
        on.heap_twin = true;
        let pairs = on.env_pairs_with(FrameGen::Off, true);
        assert!(
            pairs
                .iter()
                .any(|(k, v)| k == HEAP_TWIN && v == "1"),
            "玩家打开时写 1"
        );
    }

    /// 开帧生成时贴图留白一律用上游 `play` 的值 2300，不按显存分档。
    ///
    /// 曾经在 8 GB 卡上压到 900（想省共享显存），但那等于把贴图提前赶去系统内存：
    /// 卡上本该留给贴图的 1.4 GB 被让掉，运行中每取一张都要走 PCIe。
    #[test]
    fn every_card_with_framegen_uses_the_upstream_tex_park_less_mb() {
        let vram_8g = 8u64 << 30;
        let vram_12g = 12u64 << 30;
        for vram in [0, vram_8g, vram_12g] {
            assert_eq!(tex_park_less_mb_for(vram, FrameGen::Off), None, "不开插帧就不扣留白");
            for fg in [FrameGen::Dlss, FrameGen::Dlss3x, FrameGen::Dlss4x, FrameGen::Fsr3, FrameGen::Auto] {
                assert_eq!(
                    tex_park_less_mb_for(vram, fg),
                    Some("2300"),
                    "{vram} 字节显存 + {fg:?} 应沿用上游的 2300"
                );
            }
        }
    }
}

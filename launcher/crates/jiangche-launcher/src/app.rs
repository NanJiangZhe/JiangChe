//! The window's state and the actions behind its buttons. Long work (folder checks, VIctory's
//! translate and game) runs on threads; this module drains their results once per frame.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use crate::app_check::ManifestState;
use crate::app_launch::Banner;
use crate::cache;
use crate::host::{self, Adapter, GpuVendor, Host};
use crate::job::{self, Event, Step};
use crate::launch;
use crate::launch_progress::{self, Stage, Tracker};
use crate::manifest::Outcome;
use crate::picker::{self, Pick};
use crate::pipelines::{self, Ledger};
use crate::processes::Tasklist;
use crate::profile::{Profile, Profiles};
use crate::progress::{Progress, Summary};
use crate::session::{self, Settings};
use crate::setup::{self, Item};
use crate::splash::Splash;
use crate::store::{self, Stored};
use crate::toast::Toasts;
use crate::verify::Report;

/// Lines kept in the log view.
const LOG_CAPACITY: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    /// 鐢昏川�?鸿锛氶厤缃瘎�?+ 涓€�?���?��収杩欎釜璁惧氨琛屻€嶇殑琛ㄣ�?
    Advice,
    Setup,
    Files,
    /// 瀛樻。锛�?��鍝�?���?��姐€佸鍑恒�?��鍏ャ€?
    Saves,
    Shaders,
    Play,
    /// MOD 涓庝綔�?婏細VIper �?��粍鍔犺浇�?+ 璁粌鍣�?��缃�?
    Mods,
    /// 独立自定义 Mod 管理页（扫描/导入/开关/删除 mods\ 下的第三方 DLL 模组）。
    CustomMods,
    /// 自研联机合作（6 位房间码、UDP P2P 打洞/中继、载具与方案 A 房主托管 NPC）。
    Coop,
    /// 工具箱：运行库、锁帧、电源计划、系统自检。
    Toolbox,
    /// 引擎排行榜（PortWatch 社区实时榜单）。
    Leaderboard,
    /// 帧率测试（PortWatch 社区实测估算器）。
    FpsTest,
    /// 性能与卡顿诊断（实时曲线 + 退出后归因报告）。
    Diagnostics,
}

/// The game folder check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verify {
    NotRun,
    Running,
    Done(Report),
    Failed(String),
}

/// A job running on its thread, whether it is the shader step, its stages and its cancel switch.
pub struct Running {
    pub events: Receiver<Event>,
    pub shaders_only: bool,
    pub stages: Vec<Stage>,
    pub cancel: Arc<AtomicBool>,
    /// 鍚姩鐢婚潰涓婄殑銆岃烦杩囬鐑€嶏細缃綅鍚�?��鐑偅涓�??�?��鍋滄�?锛岀洿鎺ヨ繘娓告垙銆?
    pub skip_warm: Arc<AtomicBool>,
    /// 键鼠映射的那个小程序：随这一次启动一起起，`Running` 一走就收掉。
    pub mnk: crate::mnk::Running,
    /// 电台字幕后台识别进程：随游戏一起启动，退出/取消时自动终止。
    pub subtitles: crate::subtitles::Running,
    /// 实验性 DLSS 5 临时路径托管句柄：游戏退出或取消时自动清理 `bin\ReShade.ini` 与硬链接。
    pub dlss5: crate::dlss5::Running,
}

pub struct App {
    pub repo: Option<PathBuf>,
    /// Prebuilt `victory.exe` passed via `--victory-exe`: skips the cargo build and needs no repo.
    pub victory_exe: Option<PathBuf>,
    pub profiles: Profiles,
    pub host: Host,
    pub gpu: GpuVendor,
    pub adapter_name: Option<String>,
    /// 涓绘樉鍗＄殑鐙崰鏄惧瓨锛堝瓧鑺傦級锛氶璁惧垎妗ｄ笌銆? GB 妗ｃ�?��彁绀�?��鎸�?畠钀藉湴�? = 鎺㈡祴澶�?���?
    pub vram_bytes: u64,
    /// CPU 鍨�?�?/ 绾跨�?/ 鍐呭瓨锛氱敾璐ㄥ缓璁殑璇勫垎杈撳叆�?
    pub specs: crate::specs::Specs,
    /// 6 项完整硬件检测报告（CPU/独显/核显/内存/核心线程/显存）。
    pub hw_report: crate::hw_profile::HardwareReport,
    /// 基于 v10 引擎纸面曲线与本机硬件推断的帧率估算。
    pub fps_estimate: crate::hw_profile::FpsEstimate,
    /// 按本机硬件全面定制的引擎推荐配置。
    pub hw_rec: crate::hw_profile::AdaptiveRecommendation,
    /// 修改器页面当前子标签（0 = Menyoo，1 = 电台字幕，2 = 模组目录）。
    pub mods_subtab: u8,
    /// 切换光追开关时的确认弹窗状态：`Some(true)` = 确认开启完整光追，`Some(false)` = 确认关闭重度光追阴影（路线A）。
    pub rt_confirm_pending: Option<u8>,
    adapters: Option<Vec<Adapter>>,
    pub setup: Vec<Item>,
    pub settings: Settings,
    pub tab: Tab,
    pub verify: Verify,
    pub(crate) verify_rx: Option<Receiver<Result<Report, String>>>,
    pub(crate) verify_started: Option<std::time::Instant>,
    /// The optional SHA-256 manifest job; it never gates PLAY.
    pub manifest: ManifestState,
    pub(crate) manifest_rx: Option<Receiver<Outcome>>,
    pub running: Option<Running>,
    pub log: VecDeque<String>,
    pub summary: Summary,
    pub notice: Option<String>,
    /// Set when the game is up and the launcher may close (see `keep_open_after_launch`).
    pub close_requested: bool,
    pub confirm_clean: bool,
    pub cache_dir: Option<PathBuf>,
    pub splash: Splash,
    /// 鍚姩鍔ㄧ敾锛堟娊甯ф挱鏀撅紝�?`video`锛�?�?
    pub splash_clip: crate::video::Clip,
    /// 棣栭〉涓昏瑙�?殑鍔ㄧ敾锛氬彟涓�?��电�?瀛愶紝鍜屽惎鍔ㄧ敾闈�?��涓嶅共鎵�?��?
    pub hero_clip: crate::video::Clip,
    pub toasts: Toasts,
    /// The step the running job is on (`Building VIctory`, `Running the game`...).
    pub step: Option<String>,
    /// 杩欎竴娆″惎鍔ㄨ濂借棰勭儹澶�?��鏉★紙璐︽湰涓婄畻鍑烘潵鐨勶級锛屽惎鍔ㄧ敾闈�?��鐩存帴鍐欏嚭鏉ャ�?
    pub plan_warm_left: Option<u64>,
    pub drawer_open: bool,
    /// 鍙充晶鐨�?��鍔ㄨ缃娊灞�?槸鍚︽墦�?��锛堝�?��ユ槸涓€涓�?���??�闈�?���?
    pub settings_open: bool,
    /// 鎶藉眽閲�?殑鍒嗘锛堢敾闈?/ �?�兘 / 鎿嶄�?/ �?��粺锛夈€?
    pub settings_section: crate::ui_options::Section,
    /// 銆岄�?��ц缃€嶇獥鍙ｆ槸鍚︽墦�?��锛堝�?��堟槸鎶樺彔闈㈡澘锛屽�??�?��鍖洪噷鐐瑰紑�??笉瑙佸唴瀹癸級銆?
    pub advanced_open: bool,
    /// Whether the shader cache folder holds something (looked at every couple of seconds).
    pub cache_ready: bool,
    pub cache_checked_at: f64,
    /// XInput 妲戒綅閲�?湅鍒�?��鎵�?焺锛坄None` = 娌＄湅鍒�?��锛屾瘡涓ょ闂竴娆°�?
    pub pad: Option<String>,
    pub(crate) pad_checked_at: f64,
    /// �?��搸鐨�?��绾胯处鏈細�?��殑鐢熸垚濂戒簡澶�?��鏉＄绾匡紙`None` = 杩欎釜缂撳瓨鐩綍杩樻病棰勭儹杩囷級�?
    pub pipelines: Option<Ledger>,
    /// 璐︽湰鐨�?��涓€鍗�?細鐜╄繃鐨勫�?���?敾杩囩殑绠＄嚎杩樺墿澶氬�?��℃病鍋氾紙`None` = 娌℃湁绠＄嚎鐩綍锛夈€?
    pub backlog: Option<crate::pipelines::Backlog>,
    /// �?��搸鑷繁鎶ョ殑璐︼紙闂竴娆?`warm --limit 0`锛�?細姣旇�?鏈畻鏈噯锛屼笉浼�?��鏃ц褰曠畻鎴�?��鍋氥�?
    pub engine: Option<crate::pipelines::Engine>,
    /// 涓婃闂紩鎿庣敤鐨�?��锛坋xe �?���?+ 缂撳瓨鐩綍 + 棰勭儹鐩稿叧鐜锛夛細鍙樹簡鎵嶉噸鏂伴棶銆?
    pub(crate) engine_key: Option<String>,
    /// `<cache_dir>\shaders` 下已预翻译的着色器数量（随 `probe_engine_now` / 预热完成 / 清缓存刷新）。
    pub translated_shaders: u64,
    /// 缓存目录的实际占用（`cache::describe` 的结果）。
    ///
    /// 玩家最常问的就是「预热过的着色器缓存多大、在哪」。这件事要遍历整个目录，
    /// 每帧跑一次会把界面拖垮，所以结果存在这里，只在换目录 / 预热完成 / 清缓存后重扫。
    pub cache_info: Option<crate::cache::CacheInfo>,
    /// 正在后台量缓存占用的接收端。
    ///
    /// 缓存目录动辄几万个文件（实测 17 万个文件要跑几秒），在 UI 线程上数会让启动器
    /// 整个卡住。这里丢给一个线程，数完再把结果读回来，界面上先显示「正在计算…」。
    pub(crate) cache_info_rx: Option<Receiver<crate::cache::CacheInfo>>,
    /// 全盘扫描发现的所有着色器缓存（含 C/D/E 盘旧版残留）。
    pub scanned_caches: Option<Vec<crate::cache::FoundCache>>,
    pub(crate) scanned_caches_rx: Option<Receiver<Vec<crate::cache::FoundCache>>>,
    /// PortWatch �?惧尯鏁版嵁锛�?��鍙版媺涓�?��★紝涔�?悗鐢ㄧ紦瀛橈紱鎷夸笉鍒板氨閫�?��為�?鍖呭揩鐓с�?
    pub portwatch: Option<crate::portwatch::Snapshot>,
    pub(crate) portwatch_rx: Option<Receiver<crate::portwatch::Snapshot>>,
    /// 宸茬粡涓鸿繖涓€娆�?�細璇濊�?��囨�?鍙栵紙澶�?��涔熶笉姣忓抚閲嶈�?��夈€?
    pub portwatch_tried: bool,
    pub board: Option<crate::portwatch_board::LeaderboardData>,
    pub player_board: crate::player_board::PlayerBoardState,
    pub(crate) board_rx: Option<Receiver<Result<crate::portwatch_board::LeaderboardData, String>>>,
    pub board_tried: bool,
    pub board_error: Option<String>,
    pub board_filter: String,
    pub board_playable_only: bool,
    pub fps_samples: Option<crate::portwatch_board::FpsSamplesData>,
    pub(crate) fps_samples_rx: Option<Receiver<Result<crate::portwatch_board::FpsSamplesData, String>>>,
    pub fps_samples_tried: bool,
    pub fps_samples_error: Option<String>,
    pub fps_selected_gpu: String,
    pub fps_gpu_query: String,
    pub fps_rt_on: bool,
    pub fps_proof_only: bool,
    /// �?��埛鏁版嵁鐩綍锛�?LOCALAPPDATA%\JiangChe GTA VI`锛�?細�?�樻。澶囦唤銆侀�?��嶉兘鍦ㄨ繖銆?
    pub user_dir: Option<std::path::PathBuf>,
    /// 鍚姩鍣ㄩ噷鐨勮儗鏅煶涔愩�?
    pub music: crate::music::Music,
    /// MOD 涓庝綔�?婅繖涓€椤电殑鐘舵€侊紙�?��粍娓�?��銆佽缁冨櫒閰嶇疆銆佽ˉ涓侊級�?
    pub mods: crate::mods::ModsState,
    pub subtitles: crate::subtitles::State,
    pub dlss5: crate::dlss5::State,
    /// 「工具箱」页读到的系统状态（进页面时读一次，按钮按了再读）。
    pub toolbox: Option<crate::toolbox::Checks>,
    toolbox_rx: Option<Receiver<crate::toolbox::Checks>>,
    /// 切电源计划前的那一个，用来「恢复」。
    pub toolbox_plan_before: Option<String>,
    /// 工具箱最近一次操作的结果：文字 + 是否成功。
    pub toolbox_notice: Option<(String, bool)>,
    /// 褰撳墠鏇�?��鐨勫皝闈㈢汗鐞嗭紙鏇�?��搴忓�?+ 绾圭悊锛夛紝鎹㈡瓕鏃堕噸杞�?�?
    pub cover: Option<(usize, eframe::egui::TextureHandle)>,
    /// 宸茬粡涓哄摢涓€棣栬�?���?��灏侀潰锛氳涓嶅�?��ヤ篃绠�?�?��囷紝鍏嶅緱姣忓抚�?��噸鏂拌В鏂囦�?�?
    pub cover_tried: Option<usize>,
    /// 宸茬粡鍥犱负銆屽惎鍔ㄦ父鎴忋�?��缉杩囦�?娆★紝鍒瘡�?�兘鍙戝懡浠ゃ€?
    pub(crate) minimized: bool,
    /// 游戏退出后请求从最小化恢复窗口并聚焦。
    pub(crate) restore_requested: bool,
    /// 本次会话里玩家点了更新公告的「稍后」（保留待更新状态，仅不再弹窗）。
    pub(crate) announcement_dismissed: bool,
    /// 存档页是否已自动扫描过一次。
    pub(crate) saves_loaded: bool,
    /// 启动器上次写入或同步 `darner-settings.txt` 时的修改时间（用于判定游戏内 F1 是否改过）。
    pub(crate) darner_settings_mtime: Option<std::time::SystemTime>,
    /// 直通引擎 `settings.ini / menu_style.ini / controls.ini` 三份文件的最新修改时间（每 1 秒实时双向同步）。
    pub(crate) larp_ini_mtime: Option<std::time::SystemTime>,
    pub(crate) larp_ini_checked_at: f64,
    /// 启动器上次写入或同步 `%LOCALAPPDATA%\darner\folders.txt` 时的修改时间（与 F1 工具页双向同步）。
    pub(crate) folders_mtime: Option<std::time::SystemTime>,
    /// `--launch`锛氱獥鍙ｇǔ�?�氬悗鑷姩�?���??惎鍔ㄦ祦绋�?紙鍙仛涓€娆★級銆?
    pub(crate) auto_launch: bool,
    /// 娓告垙杩涚▼锛坉etached 鍚姩鍚�?��锛氭瘡绉掔湅涓€娆★紝閫�?��嗗氨鍦ㄦ棩蹇�?拰鎻�?��閲岃涓�?���?��?
    pub game_pid: Option<u32>,
    /// 游戏独立运行期间托管的电台字幕进程与 DLSS 5 临时文件句柄（游戏真正退出后才清理）。
    pub active_subtitles: Option<crate::subtitles::Running>,
    pub active_dlss5: Option<crate::dlss5::Running>,
    /// 后台性能与卡顿采样器（游戏运行时低频采样 CPU / RAM / 显存，退出后生成诊断报告）。
    pub session_monitor: Option<crate::telemetry::SessionMonitor>,
    /// 上一次游玩退出后整理的性能与卡顿诊断报告（首页快捷入口，点「查看」跳性能诊断页）。
    pub last_session_report: Option<crate::telemetry::SessionReport>,
    /// 历史游玩诊断报告（最新在前，最多保留 10 条）。
    pub session_history: Vec<crate::telemetry::SessionReport>,
    /// 性能诊断页当前选中的历史索引。
    pub diag_selected: usize,
    /// 性能诊断页在游戏运行时是否查看实时视图。
    pub diag_view_live: bool,
    /// 未游玩时的本机实时显存/内存快照。
    pub diag_idle: Option<crate::telemetry::IdleSnapshot>,
    pub diag_idle_checked_at: f64,
    /// 一键导出脱敏诊断包 ZIP 的后台通道（`Some` 表示正在打包）。
    pub diag_export_rx: Option<Receiver<Result<PathBuf, String>>>,
    /// 一键深度日志体检结果（自动扫描最近 1–2 份 `game-*.log` 并给出处方与两局对比）。
    pub log_diag: Option<crate::diag_analyzer::LogDiagBundle>,
    pub log_diag_error: Option<String>,
    pub log_diag_auto_scanned: bool,
    /// 上次游戏异常退出原因（持久记录于 `last-crash.flag`，用于首页引导「安全模式启动」）。
    pub last_crash_reason: Option<String>,
    pub(crate) game_checked_at: f64,
    pub(crate) game_started_at: Option<std::time::Instant>,
    /// 鍚姩鏃惰嚜鍔ㄦ煡杩囦�?娆℃洿鏂�?��鍙�?���?�?poll 鏃�?級銆?
    pub(crate) update_auto_checked: bool,
    /// 瀛樻。鎵�?��ㄧ殑 `saves` 鐩綍锛坄None` = 杩樻病鐜╄繃锛屽紩鎿庤繕娌�?�缓锛�?�?
    pub saves_root: Option<PathBuf>,
    /// 瀛樻。閲屾湁鍑犱釜鏂囦�?�?
    pub saves_files: u64,
    /// 瀛樻。椤�?��鍚庝竴鏉＄粨鏋滐紙�?�煎�?/ 瀵煎�?/ 澶囦唤锛夈€?
    pub saves_notice: Option<String>,
    /// 鏇存柊鍦板潃锛坄<exe 鐩�?/update.txt`锛�?紝`None` = 杩欎釜鍖�?��閰嶃�?
    pub update_url: Option<String>,
    /// 鍊欓�??洿鏂版簮锛坄update.txt` 鍐欑殑鍦ㄥ�?锛屽唴缃殑鍦ㄥ悗锛夛細�?��釜璇�?��绗竴涓兘�?��氨鐢ㄥ畠�?
    pub update_sources: Vec<String>,
    /// 鍗＄墖閲屾鍦ㄧ�?��戠殑鍦板潃锛堜繚瀛樺悗鍐欏洖 update.txt锛�?�?
    pub update_url_text: String,
    /// 鏇存柊杩欎�?浜�?幇鍦ㄧ殑鐘舵�?���?
    pub update: crate::app_update::Update,
    pub(crate) update_rx: Option<Receiver<crate::app_update::Word>>,
    pub(crate) pipelines_checked_at: f64,
    /// When the page on screen was switched to, in egui seconds (for the page transition).
    pub tab_changed_at: f64,
    pub shown_tab: Tab,
    /// Start the game as soon as the folder check passes (PLAY pressed before it ended).
    pub launch_when_ready: bool,
    /// The launch screen's model: stage, progress, pace.
    pub tracker: Tracker,
    /// The outcome of the last job, shown as a card until dismissed or replaced.
    pub banner: Option<Banner>,
    /// Shows the launch screen without running anything (`--preview-launch`, debug builds only).
    pub preview_launch: bool,
    /// 是否有内嵌「v2.0.0 更新公告」弹窗正在显示。
    pub release_notes_open: bool,
    /// 是否有「贡献名单」弹窗正在显示。
    pub contributors_open: bool,
    /// 启动时及刷新环境检查时检测到的冲突内核反作弊（腾讯 ACE / Riot Vanguard）。
    pub anticheat: Vec<String>,
    /// 启动时及刷新环境检查时检测到的高显存后台进程（如 Wallpaper Engine、OBS），仅温和提醒。
    pub vram_hogs: Vec<String>,
    pub(crate) clock: Instant,
    pick_rx: Option<Receiver<(Pick, Option<PathBuf>)>>,
    settings_path: Option<PathBuf>,
    last_saved: Stored,
}

/// The checklist as the machine is now; `adapters` is what DXGI listed (None when it failed).
fn read_setup(
    adapters: Option<&[crate::host::Adapter]>,
    prebuilt_victory: bool,
    anticheat: &[String],
) -> Vec<Item> {
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let program_files = std::env::var_os("ProgramFiles(x86)")
        .map_or_else(|| PathBuf::from("C:\\Program Files (x86)"), PathBuf::from);
    let kits = program_files.join("Windows Kits").join("10").join("bin");
    let mut facts = setup::probe(
        &PathBuf::from(system_root),
        &kits,
        adapters.map(<[_]>::to_vec),
        crate::specs::windows_build(),
        agility_runtime_beside(),
    );
    facts.prebuilt_victory = prebuilt_victory;
    facts.anticheat = anticheat.to_vec();
    setup::checklist(&facts)
}

/// 本包是否带了 D3D12 Agility SDK 运行时（`<本程序>/bin/D3D12/D3D12Core.dll`）：
/// 有它，Windows 10 2004 以上也能拿到 Shader Model 6.6。
fn agility_runtime_beside() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("bin").join("D3D12").join("D3D12Core.dll")))
        .is_some_and(|p| p.is_file())
}

fn ensure_high_perf_gpu_preference(launcher_dir: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let bin = launcher_dir.join("bin");
        for name in ["JiangCheVI.exe", "JiangCheVI-AMD.exe", "larp.exe", "larp-amd.exe"] {
            let exe = bin.join(name);
            if !exe.is_file() {
                continue;
            }
            let _ = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
                    "/v",
                    &exe.display().to_string(),
                    "/t",
                    "REG_SZ",
                    "/d",
                    "GpuPreference=2;",
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    #[cfg(not(windows))]
    let _ = launcher_dir;
}

impl App {
    /// The window's first state: the setup checklist, the GPU and the host are read now.
    pub fn new() -> Result<Self, String> {
        let profiles = Profiles::embedded().map_err(|e| e.to_string())?;
        let settings_path = store::current_path();
        let stored = settings_path.as_deref().and_then(store::load);
        let first_run = stored.is_none();
        let mut settings = stored.map(Stored::into_settings).unwrap_or_default();
        let settings_copy = settings.clone();
        let host = host::detect_host();
        let adapters = host::enumerate_adapters().ok();
        let gpu = adapters
            .as_deref()
            .map_or(GpuVendor::Unknown, host::vendor_of);
        let adapter_name = adapters
            .as_deref()
            .and_then(host::main_adapter)
            .map(|a| a.name.clone());
        let vram_bytes = adapters
            .as_deref()
            .and_then(host::main_adapter)
            .map_or(0, |a| a.dedicated_video_memory);
        let specs = crate::specs::read();
        let hw_report = crate::hw_profile::HardwareReport::build(
            &specs,
            adapters.as_deref().unwrap_or(&[]),
        );
        let fps_estimate = hw_report.estimate_fps();
        let hw_rec = hw_report.recommend();
        let hw_fp = hw_report.fingerprint();
        crate::theme::set_light_mode(settings.light_mode);
        // 首次启动，或开启「自动硬件优化」且检测到 CPU/GPU/显示器硬件变化时，自动按核心/线程/显存自适应配置最优参数。
        let hw_changed = settings.auto_hw_opt && settings.last_hw_fingerprint != hw_fp;
        if first_run || hw_changed {
            if first_run {
                let machine = crate::advice::Machine::new(
                    specs.clone(),
                    adapter_name.as_deref(),
                    vram_bytes,
                );
                let picks = crate::advice::picks_for(&machine);
                crate::advice::apply_to(&picks, &mut settings.options);
            }
            let dlss_fg_ok = adapter_name
                .as_deref()
                .is_some_and(crate::options::dlss_framegen_capable);
            crate::larp_direct::apply_recommendation(
                &hw_rec,
                &mut settings.options,
                &mut settings.full_ray_tracing,
                &mut settings.rt_tier,
                gpu,
                dlss_fg_ok,
                None,
            );
            settings.last_hw_fingerprint = hw_fp;
            // 立即将硬件指纹与首次自动调优落盘，避免未手动改动 UI 时每次启动都重新触发 hw_changed 顶掉设置
            if let Some(p) = settings_path.as_deref() {
                let _ = store::save(p, &Stored::from_settings(&settings));
            }
        }
        // 锐化算法全档统一 NIS：老存档里存成 `cas` 的玩家，这里纠正一次。
        // 不纠正的话，他们会在「画质建议 → 应用推荐配置」之前一直用着 CAS 的旧值，
        // 而界面上已经没有 CAS 开关了，看起来像设置丢了。
        settings.options.sharpener = settings.options.sharpener.normalized();
        // 显卡能力：NVIDIA 卡走 DLSS 超分；只有 RTX 40/50 能跑 DLSS 插帧（光流加速器）；
        // 只有 RTX 50 原生支持 4x/6x 多帧（其余靠随包的 MFG 解锁器）。
        settings.dlss_upscaling = gpu == GpuVendor::Nvidia;
        settings.dlss_framegen = adapter_name
            .as_deref()
            .is_some_and(crate::options::dlss_framegen_capable);
        settings.dlss_mfg = adapter_name
            .as_deref()
            .is_some_and(crate::options::native_multi_frame);
        // VODKA v0.8.1 已原生完善 AMD RDNA 兼容与防掉驱动保护，全系 NVIDIA / AMD / Intel 统一路由至 bin\JiangCheVI.exe，
        // 启动游戏与后台着色器预热共用同一个 `victory_exe`，确保编译着色器与运行内核完全一致。
        let victory_exe = picker::launcher_dir().and_then(|dir| {
            crate::larp_direct::find_larp_exe_for_vendor(&dir, gpu).or_else(|| {
                let vic = dir.join("bin").join("victory.exe");
                vic.is_file().then_some(vic)
            })
        });
        // 包里的 Streamline 缺了（解压不全、被杀软吃掉）：DLSS 根本打不开，而插帧离了超分
        // 会在启动画面被标题断言死（0x80000003）。这种情况要让 `make_plan` 把插帧关掉。
        let streamline_missing = gpu == GpuVendor::Nvidia
            && victory_exe.as_ref().is_some_and(|exe| {
                exe.parent().is_some_and(|dir| {
                    !dir.join("nvidia-sdk")
                        .join("Streamline")
                        .join("bin")
                        .join("x64")
                        .join("sl.interposer.dll")
                        .is_file()
                })
            });
        settings.streamline_missing = streamline_missing;
        let release_notes_open = settings.seen_release != crate::about::VERSION;
        if settings.rt_tier > 2 {
            settings.rt_tier = 0;
            settings.full_ray_tracing = false;
        }
        let (anticheat, vram_hogs) = crate::processes::detect_environment_processes();
        let setup = read_setup(adapters.as_deref(), victory_exe.is_some(), &anticheat);
        let mut app = App {
            repo: jiangche_core::run::find_repo(None),
            victory_exe,
            profiles,
            host,
            gpu,
            adapter_name,
            vram_bytes,
            specs,
            hw_report,
            fps_estimate,
            hw_rec,
            mods_subtab: 0,
            rt_confirm_pending: None,
            setup,
            adapters,
            settings,
            tab: Tab::Home,
            verify: Verify::NotRun,
            verify_rx: None,
            verify_started: None,
            manifest: ManifestState::NotRun,
            manifest_rx: None,
            running: None,
            log: VecDeque::new(),
            summary: Summary::default(),
            notice: crate::memory::page_file_warning(),
            close_requested: false,
            confirm_clean: false,
            cache_dir: None,
            splash: Splash::new(),
            splash_clip: crate::video::Clip::default(),
            hero_clip: crate::video::Clip::hero(),
            toasts: Toasts::default(),
            step: None,
            plan_warm_left: None,
            drawer_open: false,
            settings_open: false,
            settings_section: crate::ui_options::Section::default(),
            advanced_open: false,
            cache_ready: false,
            cache_checked_at: 0.0,
            pad: None,
            pad_checked_at: 0.0,
            pipelines: None,
            backlog: None,
            engine: None,
            engine_key: None,
            translated_shaders: 0,
            cache_info: None,
            cache_info_rx: None,
            scanned_caches: None,
            scanned_caches_rx: None,
            portwatch: None,
            portwatch_rx: None,
            portwatch_tried: false,
            board: None,
            player_board: crate::player_board::PlayerBoardState::load(),
            board_rx: None,
            board_tried: false,
            board_error: None,
            board_filter: String::new(),
            board_playable_only: false,
            fps_samples: None,
            fps_samples_rx: None,
            fps_samples_tried: false,
            fps_samples_error: None,
            fps_selected_gpu: String::new(),
            fps_gpu_query: String::new(),
            fps_rt_on: false,
            fps_proof_only: false,
            user_dir: None,
            music: crate::music::Music::default(),
            mods: crate::mods::ModsState::default(),
            subtitles: crate::subtitles::State::default(),
            dlss5: crate::dlss5::State::default(),
            toolbox: None,
            toolbox_rx: None,
            toolbox_plan_before: None,
            toolbox_notice: None,
            cover: None,
            cover_tried: None,
            minimized: false,
            restore_requested: false,
            announcement_dismissed: false,
            saves_loaded: false,
            darner_settings_mtime: None,
            larp_ini_mtime: None,
            larp_ini_checked_at: -10.0,
            folders_mtime: None,
            auto_launch: false,
            game_pid: None,
            active_subtitles: None,
            active_dlss5: None,
            session_monitor: None,
            last_session_report: None,
            session_history: Vec::new(),
            diag_selected: 0,
            diag_view_live: true,
            diag_idle: None,
            diag_idle_checked_at: 0.0,
            diag_export_rx: None,
            log_diag: None,
            log_diag_error: None,
            log_diag_auto_scanned: false,
            last_crash_reason: crate::diag_bundle::load_crash_reason(),
            game_checked_at: 0.0,
            game_started_at: None,
            update_auto_checked: false,
            saves_root: None,
            saves_files: 0,
            saves_notice: None,
            update_url: None,
            update_sources: Vec::new(),
            update_url_text: String::new(),
            update: crate::app_update::Update::default(),
            update_rx: None,
            pipelines_checked_at: 0.0,
            tab_changed_at: 0.0,
            shown_tab: Tab::Home,
            last_saved: Stored::from_settings(&settings_copy),
            launch_when_ready: false,
            tracker: Tracker::default(),
            banner: None,
            preview_launch: false,
            release_notes_open,
            contributors_open: false,
            anticheat,
            vram_hogs,
            clock: Instant::now(),
            pick_rx: None,
            settings_path,
        };
        if first_run {
            app.log_line(format!(
                "== 首次启动：已按本机配置（{} · {} GB 显存 / {} GB 内存 / {} 线程）自动应用推荐默认配置 ==",
                app.adapter_name.as_deref().unwrap_or("未知显卡"),
                crate::specs::round_gb(app.vram_bytes),
                app.specs.ram_gb,
                app.specs.threads,
            ));
        }
        // NVIDIA 显卡后台异步调高着色器堆（≤8 GB → 1024 MiB，12–16 GB+ → 2048 MiB），
        // 不阻塞启动器 UI 线程，避免窗口启动时出现「未响应」。
        if app.gpu == GpuVendor::Nvidia && app.vram_bytes > 0 {
            let vram = app.vram_bytes;
            let bin_dir = app
                .victory_exe
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| picker::launcher_dir().map(|d| d.join("bin")));
            std::thread::spawn(move || {
                let _ = crate::smooth_motion::sync_shader_heap(vram, bin_dir.as_deref());
            });
            crate::nvprofile::ensure_nvidia_profile_async();
        }
        // 新版整合包升级/覆盖解压时，先同步迁移存档与 F1 设置（<50ms，保证打开瞬间就能识别到老存档），
        // 再后台用 NTFS 硬链接迁移着色器/管线缓存（零额外磁盘空间、不卡 UI）。
        if let Some(cur_root) = picker::launcher_dir() {
            auto_migrate_saves_and_ini(&cur_root);
            std::thread::spawn(move || {
                auto_migrate_shader_cache(&cur_root);
            });
        }
        // 仅在旧底座（无直连 JiangCheVI.exe）时从 `%LOCALAPPDATA%\darner\folders.txt` 同步目录，
        // 避免直连模式下旧 darner/victory 缓存路径劫持当前便携 cache 目录。
        let direct_engine = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if !direct_engine
            && let Some(f_path) = crate::folders_sync::file()
            && let Some(f_mtime) = crate::folders_sync::file_mtime(&f_path)
        {
            let toml_mtime = app
                .settings_path
                .as_deref()
                .and_then(crate::darner_sync::file_mtime);
            let folders_newer = match toml_mtime {
                Some(t) => f_mtime > t,
                None => !first_run,
            };
            if folders_newer && app.import_folders_from_file(&f_path) {
                app.log_line(format!(
                    "== 已从游戏内 F1 工具页（{}）同步数据/缓存目录 ==",
                    f_path.display()
                ));
            }
            app.folders_mtime = Some(f_mtime);
        }
        // 彻底根治「删除旧版本整合包后，旧版文件夹又突然凭空重生」：
        // `%LOCALAPPDATA%\JiangChe VI\launcher\settings.toml` 跨版本持久保存了 cache_dir / home_dir / save_dir，
        // 必须在计算 `app.cache_dir` 和拉起引擎之前统一清理三类失效路径：
        // 1) 目录已被删除（`!is_dir()`）；
        // 2) 指向 WinRAR / 7z / WinZip 临时解压目录（`rar$` / `.rartemp` / `\temp\7z`）；
        // 3) 指向已被删除但残留空壳的旧版带版本号目录（如 `JiangChe GTA VI v5.0.x` 且内无启动器 exe）。
        {
            let cur_root_opt = picker::launcher_dir();
            let mut cleared: Vec<&'static str> = Vec::new();
            if is_stale_or_ghost_user_path(&app.settings.cache_dir, cur_root_opt.as_deref()) {
                app.settings.cache_dir.clear();
                cleared.push("缓存目录");
            }
            if is_stale_or_ghost_user_path(&app.settings.home_dir, cur_root_opt.as_deref()) {
                app.settings.home_dir.clear();
                cleared.push("数据目录");
            }
            if is_stale_or_ghost_user_path(&app.settings.save_dir, cur_root_opt.as_deref()) {
                app.settings.save_dir.clear();
                cleared.push("存档目录");
            }
            if !cleared.is_empty() {
                app.save_settings_if_changed();
                app.log_line(format!(
                    "== 已自动重置失效/旧版残留路径（{}），防止重建已删除的旧版本文件夹 ==",
                    cleared.join("、")
                ));
            }
        }
        app.cache_dir = app.settings.cache_path(crate::picker::launcher_dir().as_deref());
        app.refresh_cache_info();
        if !direct_engine {
            app.sync_folders_to_engine(None, None);
        }
        app.find_game_folder();
        // 鑳屾櫙闊充�?锛氭壂涓�?��?music\ 鐩綍锛屾寜璁剧疆鍐冲畾瑕佷笉瑕佸搷�?
        if let Some(root) = picker::launcher_dir() {
            app.music.rescan(&root);
            app.music.set_volume(app.settings.music_volume);
            app.music.set_wanted(app.settings.music, &root);
            // 鎺у埗鍙伴噷鐣欎�?琛岋細鏈夋病鏈�?�?��俱€佹斁鐨勫摢棣栥€佹垨鑰呬负浠�?��堟病�?俱€?
            if let Some(error) = &app.music.error {
                app.log_line(format!("== 音乐：{error} =="));
            } else if app.settings.music && !app.music.tracks().is_empty() {
                app.log_line(format!(
                    "== 音乐：正在播放 {}（{} 首） ==",
                    app.music.title(),
                    app.music.tracks().len()
                ));
            }
        }
        // �?��埛鏁版嵁锛堝瓨�??/ 閿�?/ F1 璁剧疆锛夋斁�?`%LOCALAPPDATA%\JiangChe GTA VI`�?        // 绗竴娆¤繍琛屽缓濂芥枃浠跺す锛涙崲鏂板寘锛坋ngine-home 鏄┖鐨勶級鏃舵妸鏃у瓨�?ｆ惉鍥炲幓銆?
        app.user_dir = crate::userdata::ensure_root();
        // 注意：`userdata::restore/snapshot` 会在传入目录下拼接 `data` 子目录，
        // 必须与 `effective_data_dir()`（默认 系统文档\JiangChe GTA VI\data）对齐，彻底消除恢复与备份脑裂。
        let backup_target = if direct_engine {
            app.effective_data_dir()
                .filter(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("data")))
                .and_then(|d| d.parent().map(Path::to_path_buf))
                .or_else(picker::launcher_dir)
        } else {
            picker::launcher_dir().map(|r| crate::userdata::engine_home(&r))
        };
        if let Some(home) = backup_target {
            let _ = std::fs::create_dir_all(&home);
            if home.is_dir() {
                let restored = crate::userdata::restore(&home);
                // 鍗囦笂鏉ョ殑绗竴娆★細褰撳墠�?�樻。杩樻病澶囦唤杩囷紝鍏堝�?��庡彴瀛樹竴浠斤紙涓嶆尅�?�?��楋級�?
                {
                    let home = home.clone();
                    std::thread::spawn(move || crate::userdata::first_snapshot(&home));
                }
                if !restored.is_empty() {
                    app.log_line(format!(
                        "== 从用户数据恢复：{} ==",
                        restored.join("、")
                    ));
                    app.notice = Some(format!(
                        "已把用户数据里的{}恢复进这个安装目录。",
                        restored.join("、")
                    ));
                }
            }
        }
        // �?��绐�?氨娓�??娆★細鍖呴噷娣疯繘鐨�?���?��爲鏍�?��浼氳�?娓告垙涓�?��姩灏遍�?��鍑猴紝鍒瓑鍒扮偣鍚姩鎵嶅彂鐜�?��?
        app.sweep_source_marker();
        // 仅在旧底座（无直连 JiangCheVI.exe / larp.exe）时才读取旧 `darner-settings.txt`；
        // 直连模式下唯一真相源是 `data\7952987A\{settings,menu_style,controls}.ini`。
        let direct_engine = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if !direct_engine
            && let Some(f1_path) = app.darner_settings_path()
            && let Some(f1_mtime) = crate::darner_sync::file_mtime(&f1_path)
        {
            let toml_mtime = app
                .settings_path
                .as_deref()
                .and_then(crate::darner_sync::file_mtime);
            let f1_is_newer = match toml_mtime {
                Some(t) => f1_mtime > t,
                None => !first_run,
            };
            if f1_is_newer
                && let Ok(n) = crate::darner_sync::import_file_for(
                    &f1_path,
                    &mut app.settings.options,
                    app.settings.dlss_upscaling,
                    app.settings.dlss_framegen,
                    app.settings.dlss_mfg,
                )
                && n > 0
            {
                app.log_line(format!(
                    "== 已从游戏内 F1/F2/F3 菜单（{}）自动同步 {n} 项设置 ==",
                    f1_path.display()
                ));
            }
            app.darner_settings_mtime = Some(f1_mtime);
        }
        // 同步琉璃液态玻璃主题色与透明度到主题层。
        crate::theme::set_glass_opacity(app.settings.glass_opacity);
        crate::theme::set_palette_index(app.settings.theme_palette as usize);
        // 若玩家上次在游戏内通过 F10 菜单改过 data\7952987A\settings.ini，启动器打开时立即双向拉取回来，
        // 绝不在下次启动时用启动器旧配置强行覆盖玩家在游戏内 F10 调好的设置。
        if let Some(data_dir) = app.effective_data_dir() {
            if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut app.settings.options) {
                app.log_line(format!(
                    "== 已从游戏内 F1 菜单（{}\\7952987A\\settings.ini）双向同步设置 ==",
                    data_dir.display()
                ));
                app.last_saved = Stored::from_settings(&app.settings);
            }
            app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
        }
        // 启动时兜底检查 Smooth Motion 与 DLSS 插帧互斥（防旧配置文件同时勾选两项）。
        if !app.settings.dlss_upscaling {
            app.settings.options.smooth_motion = false;
        } else if app.settings.options.smooth_motion
            && crate::options::is_dlss_framegen(
                app.settings.options.framegen,
                app.settings.dlss_upscaling,
                app.settings.dlss_framegen,
            )
        {
            app.settings.options.framegen = crate::options::FrameGen::Off;
        }
        // 启动收尾统一刷新 last_saved 快照，绝不在打开启动器第 1 帧把未动过的设置覆写进 settings.ini！
        app.last_saved = Stored::from_settings(&app.settings);
        // 进程序先扫一次存档目录，避免首次点进「存档」页误显示为空。
        app.refresh_saves();
        app.saves_loaded = true;
        if app.settings.game_path().is_some() {
            app.start_verify();
        }
        Ok(app)
    }

    /// Keeps the saved game folder when it still holds the game, else looks for one next to the
    /// launcher and in its parents.
    fn find_game_folder(&mut self) {
        let last = self.settings.game_path();
        let launcher = picker::launcher_dir();
        let found = picker::detect(launcher.as_deref(), last.as_deref());
        if let Some(dir) = found {
            self.settings.game_dir = dir.display().to_string();
        }
    }

    /// Opens the folder dialog on its own thread.
    pub fn pick_game_folder(&mut self) {
        self.open_dialog(Pick::GameFolder);
    }

    /// �??嫨鐫�?��插櫒缂撳瓨鐩綍�?
    pub fn pick_home_folder(&mut self) {
        self.open_dialog(Pick::HomeFolder);
    }

    pub fn reset_home_folder(&mut self) {
        let old_home = self.active_home_dir();
        self.settings.home_dir.clear();
        self.sync_folders_to_engine(old_home.as_deref(), None);
        self.refresh_saves();
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "Darner 数据目录已恢复默认：{}（下次启动自动同步）",
            self.home_dir_label()
        ));
    }

    pub fn pick_cache_folder(&mut self) {
        self.open_dialog(Pick::CacheFolder);
    }

    /// 鎶婄潃鑹插櫒缂撳瓨鐩綍�?��鎴�?��鏈洪�?��わ紙%LOCALAPPDATA%\victory\cache锛�?�?
    pub fn reset_cache_folder(&mut self) {
        let old_cache = self.cache_dir.clone();
        self.settings.cache_dir.clear();
        self.refresh_cache_path();
        self.sync_folders_to_engine(None, old_cache.as_deref());
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "着色器缓存已恢复默认：{}（下次启动或预编译时自动迁移）",
            self.cache_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "（未确定）".into())
        ));
    }

    /// 当前生效的 Darner 数据文件夹（`DARNER_HOME`）。
    pub fn active_home_dir(&self) -> Option<PathBuf> {
        self.settings.home_path(picker::launcher_dir().as_deref())
    }

    /// 当前生效的 `darner-settings.txt` 路径。
    pub fn darner_settings_path(&self) -> Option<PathBuf> {
        self.active_home_dir()
            .map(|h| crate::darner_sync::settings_file_in(&h))
            .or_else(crate::darner_sync::settings_file)
    }

    /// 供界面展示的 Darner 数据文件夹路径。
    pub fn home_dir_label(&self) -> String {
        self.active_home_dir()
            .map_or_else(|| "未知".to_string(), |p| p.display().to_string())
    }

    /// 将当前生效的数据目录与着色器缓存目录写入 `%LOCALAPPDATA%\darner\folders.txt`，
    /// 与游戏内 F1 → 工具页保持完全一致，并在换盘时带上 `MOVE_*_FROM` 让引擎自动迁移旧文件。
    pub fn sync_folders_to_engine(
        &mut self,
        move_home_from: Option<&Path>,
        move_cache_from: Option<&Path>,
    ) {
        let home = self.active_home_dir();
        let cache = self.cache_dir.clone();
        if let Ok(mtime) = crate::folders_sync::write_picks(
            home.as_deref(),
            cache.as_deref(),
            move_home_from,
            move_cache_from,
        ) && mtime.is_some()
        {
            self.folders_mtime = mtime;
        }
    }

    /// 从 `folders.txt` 导入游戏内 F1 工具页修改过的数据/缓存目录；有变更返回 `true`。
    pub fn import_folders_from_file(&mut self, path: &Path) -> bool {
        let Some(picks) = crate::folders_sync::read_file(path) else {
            return false;
        };
        let mut changed = false;
        let portable_home = picker::launcher_dir().map(|r| crate::userdata::engine_home(&r));
        let new_home = if picks.home.is_empty() {
            String::new()
        } else if portable_home
            .as_deref()
            .is_some_and(|p| crate::folders_sync::paths_same(p, Path::new(&picks.home)))
        {
            String::new()
        } else {
            picks.home.clone()
        };
        if self.settings.home_dir != new_home {
            self.settings.home_dir = new_home;
            changed = true;
        }

        let default_cache =
            crate::cache::cache_dir(None, std::env::var_os("LOCALAPPDATA").as_deref(), None, None);
        let new_cache = if picks.cache.is_empty() {
            String::new()
        } else if default_cache
            .as_deref()
            .is_some_and(|p| crate::folders_sync::paths_same(p, Path::new(&picks.cache)))
        {
            String::new()
        } else {
            picks.cache.clone()
        };
        if self.settings.cache_dir != new_cache {
            self.settings.cache_dir = new_cache;
            changed = true;
        }
        if changed {
            self.refresh_cache_path();
            self.refresh_saves();
        }
        changed
    }

    /// 若 `%LOCALAPPDATA%\darner\folders.txt` 修改时间新于上次同步（例如游戏内 F1 改了目录），
    /// 自动同步回启动器并保存 `settings.toml`。
    pub fn sync_folders_from_engine_if_newer(&mut self) -> bool {
        let Some(path) = crate::folders_sync::file() else {
            return false;
        };
        let Some(mtime) = crate::folders_sync::file_mtime(&path) else {
            return false;
        };
        if self.folders_mtime.is_some_and(|prev| mtime <= prev) {
            return false;
        }
        self.folders_mtime = Some(mtime);
        let changed = self.import_folders_from_file(&path);
        if changed {
            let now = Stored::from_settings(&self.settings);
            if let Some(sp) = &self.settings_path {
                let _ = store::save(sp, &now);
            }
            self.last_saved = now;
            self.log_line(format!(
                "== 已从游戏内 F1 工具页同步数据/缓存目录（数据：{}，缓存：{}）==",
                self.home_dir_label(),
                self.cache_dir
                    .as_ref()
                    .map_or_else(|| "未知".to_string(), |p| p.display().to_string())
            ));
        }
        changed
    }

    /// 璁╅椤电殑缂撳瓨鐘舵€佽�?涓婂綋鍓嶈缃�?
    pub fn refresh_cache_path(&mut self) {
        self.cache_dir = self
            .settings
            .cache_path(crate::picker::launcher_dir().as_deref());
        self.cache_checked_at = 0.0;
        self.pipelines_checked_at = 0.0;
        self.cache_ready = crate::home::cache_filled(self.cache_dir.as_deref());
        self.pipelines = self.cache_dir.as_deref().and_then(pipelines::read);
        self.refresh_cache_info();
    }

    /// Opens the file dialog for the xg_xs.dll.
    pub fn pick_xg_library(&mut self) {
        self.open_dialog(Pick::XgLibrary);
    }

    fn open_dialog(&mut self, kind: Pick) {
        if self.pick_rx.is_some() {
            return;
        }
        let start = match kind {
            Pick::GameFolder => self.settings.game_path(),
            Pick::HomeFolder => self.active_home_dir(),
            Pick::CacheFolder => self.cache_dir.clone(),
            Pick::SaveFolder => self.effective_data_dir().or_else(crate::picker::launcher_dir),
            Pick::XgLibrary => PathBuf::from(self.settings.xg_dll.trim())
                .parent()
                .map(PathBuf::from),
            Pick::SavesExportZip | Pick::SavesImportFolder | Pick::SavesImportZip => {
                crate::picker::launcher_dir()
            }
        };
        self.pick_rx = Some(picker::open(kind, start));
    }

    /// 瀛樻。鏍�?��褰曪紙`engine-home/data/<涓绘�?�?/saves`锛�?�?
    /// 当前生效的数据/存档根目录（优先用户自定义 `save_dir`，否则系统用户文档 `Documents\JiangChe GTA VI\data`，
    /// 彻底与整合包本体解耦，玩家删除旧版文件夹更新时永不丢存档）。
    pub fn effective_data_dir(&self) -> Option<PathBuf> {
        let custom = self.settings.save_dir.trim().trim_matches('"');
        if !custom.is_empty() {
            let dir = PathBuf::from(custom);
            if dir.is_dir() {
                return Some(dir);
            }
        }
        if let Some(doc_data) = crate::larp_direct::default_user_data_dir() {
            return Some(doc_data);
        }
        if let Some(app_root) = picker::launcher_dir() {
            if crate::larp_direct::has_direct_engine(&app_root) {
                return Some(app_root.join("data"));
            }
        }
        self.active_home_dir().map(|h| h.join("data"))
    }

    pub fn browse_save_dir(&mut self) {
        self.open_dialog(Pick::SaveFolder);
    }

    /// 恢复默认存档文件夹（仅切回默认位置，原自定义目录里的存档原样保留、绝不删除或覆盖）。
    pub fn reset_save_dir(&mut self) {
        if self.settings.save_dir.trim().is_empty() {
            let msg = "当前已经是默认用户文档存档位置（文档\\JiangChe GTA VI\\data）。".to_string();
            self.saves_notice = Some(msg.clone());
            self.notice = Some(msg);
            return;
        }
        self.settings.save_dir.clear();
        self.refresh_saves();
        self.save_settings_if_changed();
        let msg = "已恢复默认用户文档存档位置（文档\\JiangChe GTA VI\\data，原自定义目录中的存档已完整保留）。".to_string();
        self.saves_notice = Some(msg.clone());
        self.notice = Some(msg);
    }

    pub fn saves_root(&self) -> Option<PathBuf> {
        if let Some(data_dir) = self.effective_data_dir() {
            // 仅认真正的 `<data_dir>/<主机号>/saves`（larp 与 darner 的 XGameSave 均读写 saves，绝不把 storage 或裸 data 目录当存档目录）。
            let mut best: Option<(u64, PathBuf)> = None;
            if let Ok(entries) = std::fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    let cand = entry.path().join(crate::saves::SAVES);
                    if cand.is_dir() {
                        let files = crate::saves::count_files(&cand);
                        if best.as_ref().is_none_or(|(most, _)| files > *most) {
                            best = Some((files, cand));
                        }
                    }
                }
            }
            if let Some((_, path)) = best {
                return Some(path);
            }
            // 尚未建目录时返回标准默认槽位根 `<data_dir>\7952987A\saves`，新用户无需先启动游戏即可直接导入存档。
            return Some(data_dir.join("7952987A").join(crate::saves::SAVES));
        }
        if let Some(home) = self.active_home_dir() {
            return crate::saves::root_in_home(&home);
        }
        let app_root = picker::launcher_dir()?;
        crate::saves::root(&app_root, std::env::var_os("LOCALAPPDATA").as_deref())
    }

    /// 閲嶆柊鐪嬩�?�?��瓨�?ｅ湪涓嶅�?��佹湁鍑犱釜鏂囦�?�?
    pub fn refresh_saves(&mut self) {
        self.saves_root = self.saves_root();
        self.saves_files = self.saves_root.as_deref().map_or(0, crate::saves::count_files);
    }

    pub fn open_saves_folder(&mut self) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("还没有存档目录：请先确认整合包路径完整。".into());
            return;
        };
        let _ = std::fs::create_dir_all(&root);
        let _ = std::process::Command::new("explorer").arg(&root).spawn();
    }

    pub fn export_saves(&mut self) {
        if self.saves_root().is_none() {
            self.saves_notice = Some("还没有存档，没有可导出的。".into());
            return;
        }
        self.open_dialog(Pick::SavesExportZip);
    }

    pub fn import_saves_zip(&mut self) {
        self.open_dialog(Pick::SavesImportZip);
    }

    pub fn import_saves_folder(&mut self) {
        self.open_dialog(Pick::SavesImportFolder);
    }

    /// 澶囦唤鐜板湪杩欎唤锛堝鍏ュ墠涔熶細鑷姩鍋�??娆★級銆?
    pub fn backup_saves(&mut self) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("还没有存档，没有可备份的。".into());
            return;
        };
        match crate::saves::backup(&root) {
            Ok(path) => self.saves_notice = Some(format!("已备份到：{}", path.display())),
            Err(error) => self.saves_notice = Some(format!("备份失败：{error}")),
        }
    }

    /// �?`src`锛坺ip 鎴栨枃浠跺す锛�?噷鐨�?��妗ｈ杩涙潵锛氬厛澶囦唤鐜板�?��欎唤锛屽�?鍚堝苟銆?
    fn import_saves_from(&mut self, src: &std::path::Path) {
        let Some(root) = self.saves_root() else {
            self.saves_notice = Some("无法确定存档目录位置，请检查软件目录权限。".into());
            return;
        };
        if let Err(error) = std::fs::create_dir_all(&root) {
            self.saves_notice = Some(format!("无法创建存档目录 {}：{error}", root.display()));
            return;
        }
        if crate::saves::count_files(&root) > 0
            && let Err(error) = crate::saves::backup(&root)
        {
            self.saves_notice = Some(format!("导入前备份失败，已停下：{error}"));
            return;
        }
        match crate::saves::import(&root, src) {
            Ok(n) => {
                self.refresh_saves();
                self.saves_notice = Some(format!(
                    "导入完成：{n} 个文件已写入 {}（原有存档已自动备份到 data/_saves-backup）。",
                    root.display()
                ));
            }
            Err(error) => self.saves_notice = Some(format!("导入失败：{error}")),
        }
    }

    /// Uses `dir` as the game folder when it is one (error toast otherwise), then checks it.
    pub fn set_game_folder(&mut self, dir: &std::path::Path) {
        match picker::validate_game_folder(dir) {
            Ok(()) => {
                self.settings.game_dir = dir.display().to_string();
                self.manifest = ManifestState::NotRun;
                self.notice = Some(format!("已保存游戏目录：{}", dir.display()));
                self.start_verify();
            }
            Err(reason) => self.notice = Some(format!("无法使用此目录：{reason}")),
        }
    }

    /// Takes the answer of a dialog, if one came.
    fn poll_dialog(&mut self) {
        let Some(rx) = &self.pick_rx else {
            return;
        };
        let Ok((kind, chosen)) = rx.try_recv() else {
            return;
        };
        self.pick_rx = None;
        let Some(path) = chosen else {
            return;
        };
        match kind {
            Pick::GameFolder => self.set_game_folder(&path),
            Pick::XgLibrary => self.settings.xg_dll = path.display().to_string(),
            Pick::HomeFolder => {
                let target = crate::folders_sync::normalize_picked_folder(&path, false);
                if let Some(cache) = &self.cache_dir {
                    let data = target.join("data");
                    if crate::folders_sync::paths_same(&data, cache)
                        || cache.starts_with(&data)
                        || data.starts_with(cache)
                    {
                        self.notice = Some(
                            "无法选择此目录：Darner 数据目录不能与着色器缓存目录重叠。".to_string(),
                        );
                        return;
                    }
                }
                let old_home = self.active_home_dir();
                let _ = std::fs::create_dir_all(&target);
                self.settings.home_dir = target.display().to_string();
                self.sync_folders_to_engine(old_home.as_deref(), None);
                self.refresh_saves();
                self.save_settings_if_changed();
                self.notice = Some(format!(
                    "Darner 数据目录已设为：{}（下次启动游戏时自动复制存档/配置过去）",
                    target.display()
                ));
            }
            Pick::SaveFolder => {
                if let Some(cache) = &self.cache_dir {
                    if crate::folders_sync::paths_same(&path, cache)
                        || path.starts_with(cache)
                        || cache.starts_with(&path)
                    {
                        let msg = "无法选择此目录：存档目录不能与着色器缓存目录重叠（清理缓存会误删存档）。"
                            .to_string();
                        self.saves_notice = Some(msg.clone());
                        self.notice = Some(msg);
                        return;
                    }
                }
                let _ = std::fs::create_dir_all(&path);
                let existing = crate::saves::count_files(&path);
                // 纯切换目录，绝不自动复制或覆盖目标目录内任何已有存档文件！
                self.settings.save_dir = path.display().to_string();
                self.refresh_saves();
                self.save_settings_if_changed();
                let msg = if existing > 0 {
                    format!(
                        "已切换存档目录至：{}（检测到已有 {} 个文件，已原样保留、未做任何覆盖）",
                        path.display(),
                        existing
                    )
                } else {
                    format!(
                        "已切换存档目录至：{}（空目录，下次进游戏将在此保存；原位置的旧存档已完整保留）",
                        path.display()
                    )
                };
                self.saves_notice = Some(msg.clone());
                self.notice = Some(msg);
            }
            Pick::CacheFolder => {
                let target = crate::folders_sync::normalize_picked_folder(&path, true);
                if let Some(data) = self.effective_data_dir() {
                    if crate::folders_sync::paths_same(&target, &data)
                        || target.starts_with(&data)
                        || data.starts_with(&target)
                    {
                        self.notice = Some(
                            "无法选择此目录：着色器缓存目录不能与存档数据目录重叠。".to_string(),
                        );
                        return;
                    }
                }
                let old_cache = self.cache_dir.clone();
                let _ = std::fs::create_dir_all(&target);
                self.settings.cache_dir = target.display().to_string();
                self.refresh_cache_path();
                self.sync_folders_to_engine(None, old_cache.as_deref());
                self.save_settings_if_changed();
                self.notice = Some(format!(
                    "着色器缓存目录已设为：{}（预编译与进游戏将统一读写此目录）",
                    target.display()
                ));
            }
            Pick::SavesExportZip => {
                let Some(root) = self.saves_root() else {
                    self.saves_notice = Some("还没有存档，没有可导出的。".into());
                    return;
                };
                match crate::saves::export_zip(&root, &path) {
                    Ok(n) => {
                        self.saves_notice = Some(format!("已导出 {n} 个文件：{}", path.display()))
                    }
                    Err(error) => self.saves_notice = Some(format!("导出失败：{error}")),
                }
            }
            Pick::SavesImportZip | Pick::SavesImportFolder => self.import_saves_from(&path),
        }
    }

    /// A folder (or a file of it) dropped on the window becomes the game folder.
    pub fn handle_drops(&mut self, ctx: &eframe::egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(path) = dropped {
            self.set_game_folder(&picker::folder_of_drop(&path));
        }
    }

    /// The profile for this host and GPU.
    pub fn profile(&self) -> &Profile {
        self.profiles.select(self.host, self.gpu)
    }

    /// Reads the checklist again (after the user installed something), re-enumerating DXGI adapters.
    pub fn refresh_setup(&mut self) {
        self.adapters = host::enumerate_adapters().ok();
        let main_adapter = self.adapters.as_deref().and_then(host::main_adapter);
        self.gpu = self
            .adapters
            .as_deref()
            .map_or(GpuVendor::Unknown, host::vendor_of);
        // Re-select the engine after a GPU refresh. The AMD/NVIDIA split is a
        // runtime routing decision, so keeping the old path here could launch
        // the wrong binary after an eGPU or adapter-order change. An explicit
        // custom `--victory-exe` remains untouched.
        let is_auto_engine = self.victory_exe.as_ref().is_none_or(|exe| {
            exe.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.eq_ignore_ascii_case("JiangCheVI.exe")
                        || name.eq_ignore_ascii_case("JiangCheVI-AMD.exe")
                        || name.eq_ignore_ascii_case("larp.exe")
                })
        });
        if is_auto_engine {
            self.victory_exe = picker::launcher_dir().and_then(|dir| {
                crate::larp_direct::find_larp_exe_for_vendor(&dir, self.gpu).or_else(|| {
                    let legacy = dir.join("bin").join("victory.exe");
                    legacy.is_file().then_some(legacy)
                })
            });
        }
        self.adapter_name = main_adapter.map(|a| a.name.clone());
        self.vram_bytes = main_adapter.map_or(0, |a| a.dedicated_video_memory);
        self.settings.dlss_upscaling = self.gpu == GpuVendor::Nvidia;
        self.settings.dlss_framegen = self
            .adapter_name
            .as_deref()
            .is_some_and(crate::options::dlss_framegen_capable);
        self.settings.dlss_mfg = self
            .adapter_name
            .as_deref()
            .is_some_and(crate::options::native_multi_frame);
        let (anticheat, vram_hogs) = crate::processes::detect_environment_processes();
        self.anticheat = anticheat;
        self.vram_hogs = vram_hogs;
        self.specs = crate::specs::read();
        self.hw_report = crate::hw_profile::HardwareReport::build(
            &self.specs,
            self.adapters.as_deref().unwrap_or(&[]),
        );
        self.fps_estimate = self.hw_report.estimate_fps();
        self.hw_rec = self.hw_report.recommend();
        self.setup = read_setup(
            self.adapters.as_deref(),
            self.victory_exe.as_ref().is_some_and(|exe| exe.is_file()),
            &self.anticheat,
        );
    }

    /// 一键应用按本机 6 项硬件量身定制的推荐配置（同时写入 settings.ini 与 larp-switches.ini）。
    pub fn apply_hw_recommendation(&mut self) {
        let rec = self.hw_rec.clone();
        let data_dir = self.effective_data_dir();
        crate::larp_direct::apply_recommendation(
            &rec,
            &mut self.settings.options,
            &mut self.settings.full_ray_tracing,
            &mut self.settings.rt_tier,
            self.gpu,
            self.settings.dlss_framegen,
            data_dir.as_deref(),
        );
        if let Some(root) = picker::launcher_dir() {
            let d = data_dir.clone().unwrap_or_else(|| root.join("data"));
            let c = self.cache_dir.clone().unwrap_or_else(|| root.join("cache"));
            let _ = crate::larp_direct::write_larp_switches(
                &root,
                &d,
                &c,
                &self.settings.options,
                &self.hw_report,
                self.settings.rt_tier,
            );
        }
        self.save_settings_if_changed();
        self.notice = Some(format!(
            "已按本机硬件（{} · {} GB 显存）全面应用推荐配置：{}",
            self.hw_report.gpu_name, self.hw_report.gpu_vram_gb, rec.summary_line
        ));
    }

    /// The repository folder, or an empty path when none was found (the plan is then only shown).
    pub fn repo_or_empty(&self) -> PathBuf {
        self.repo.clone().unwrap_or_default()
    }

    /// Where Darner/VIctory keeps saves and data: portable `engine-home\data`, else `VICTORY_DATA_DIR`,
    /// else `%LOCALAPPDATA%\JiangChe VI\data`.
    pub fn data_dir_label(&self) -> String {
        if let Some(dir) = self.effective_data_dir() {
            return dir.display().to_string();
        }
        let data = std::env::var_os("VICTORY_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("LOCALAPPDATA")
                    .map(|l| PathBuf::from(l).join("JiangChe VI").join("data"))
            });
        data.map_or("未知".to_string(), |d| d.display().to_string())
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || matches!(self.verify, Verify::Running)
    }

    /// The last progress report of the translate, for the bar.
    pub fn progress(&self) -> Option<&Progress> {
        self.summary.last_progress.as_ref()
    }

    /// Starts the play steps, or the fast shader preload (`preload <game_dir>`); refused while a game runs.
    pub fn start(&mut self, precompile_only: bool) {
        self.start_with_mode(precompile_only, false);
    }

    /// Starts the full F1-equivalent shader precompilation (`preload <game_dir> --all`).
    pub fn start_preload_all(&mut self) {
        self.start_with_mode(true, true);
    }

    /// 崩溃后「安全模式启动」：本次临时关闭第三方自定义 Mod、帧生成、光线重构、社区实验优化与 DLSS 5，
    /// 绝不改动用户已保存的 `settings.toml` 配置。
    pub fn start_safe_mode(&mut self) {
        if self.is_busy() {
            return;
        }
        let saved = self.settings.clone();
        self.settings.options.disable_all_custom_mods = true;
        self.settings.options.tkc_controls = false;
        self.settings.options.framegen = crate::options::FrameGen::Off;
        self.settings.options.xess_fg_mult = 0;
        self.settings.options.smooth_motion = false;
        self.settings.options.dlss_rr = false;
        self.settings.options.community_perf_opts = false;
        self.settings.dlss5_enabled = false;
        self.log_line(
            "== 安全模式启动：本次临时禁用第三方 Mod、帧生成、光线重构、社区实验优化与 DLSS 5（不修改已保存设置）=="
                .to_string(),
        );
        self.dismiss_crash_banner();
        self.start_with_mode(false, false);
        self.settings = saved;
    }

    /// 忽略上次崩溃引导条并删除持久化标记。
    pub fn dismiss_crash_banner(&mut self) {
        self.last_crash_reason = None;
        crate::diag_bundle::clear_crash_reason();
    }

    /// 后台一键导出脱敏诊断包 ZIP（自动隐藏本机用户名与敏感行，并在资源管理器高亮选中）。
    pub fn export_diag_zip(&mut self) {
        if self.diag_export_rx.is_some() {
            return;
        }
        let mut summary = String::new();
        summary.push_str(&format!(
            "JiangChe GTA VI v{} ({})\n",
            crate::about::VERSION,
            crate::about::BUILD
        ));
        summary.push_str(&format!(
            "CPU: {} ({}C/{}T)\nGPU: {} ({} GB)\nRAM: {} GB\nScreen: {}x{}\n",
            self.hw_report.cpu_short,
            self.hw_report.physical_cores,
            self.hw_report.logical_threads,
            self.hw_report.gpu_name,
            self.hw_report.gpu_vram_gb,
            self.hw_report.ram_gb,
            self.hw_report.screen_width,
            self.hw_report.screen_height
        ));
        let o = &self.settings.options;
        summary.push_str(&format!(
            "Config: {} | {} | {} | {} | RT={} | CustomModsDisabled={}\n",
            o.console.label(),
            o.resolution.label(),
            o.upscaler.label(),
            o.framegen.label(),
            crate::larp_direct::rt_tier_short_label(self.settings.rt_tier),
            o.disable_all_custom_mods
        ));
        if let Some(report) = self.session_history.first() {
            summary.push_str("\n--- Latest Session Report ---\n");
            summary.push_str(&report.copy_text());
            summary.push('\n');
        }
        let input = crate::diag_bundle::BundleInput {
            summary_text: summary,
            launcher_dir: picker::launcher_dir(),
            data_dir: self.effective_data_dir(),
            game_dir: self.settings.game_path(),
            settings_path: self.settings_path.clone(),
        };
        let (tx, rx) = mpsc::channel();
        self.diag_export_rx = Some(rx);
        self.notice = Some("正在后台打包脱敏诊断包 ZIP…".to_string());
        std::thread::spawn(move || {
            let _ = tx.send(crate::diag_bundle::create_redacted_zip(input));
        });
    }

    /// 一键深度体检：读取最新 1–2 份 `game-*.log`，产出底帧/prep_ms/显存紧缩/卡顿归因与一键修复处方。
    pub fn run_log_checkup(&mut self) {
        self.log_diag_auto_scanned = true;
        let data_dir = self.effective_data_dir();
        let launcher_dir = picker::launcher_dir();
        let game_dir = self.settings.game_path();
        let local_app = std::env::var_os("LOCALAPPDATA");
        let Some(log_dir) = crate::detached::find_game_log_dir(
            data_dir.as_deref(),
            launcher_dir.as_deref(),
            game_dir.as_deref(),
            local_app.as_deref(),
        ) else {
            self.log_diag = None;
            self.log_diag_error = Some("未找到游戏日志目录（请先启动并游玩一局游戏）。".to_string());
            return;
        };
        match crate::diag_analyzer::analyze_dir(&log_dir, launcher_dir.as_deref()) {
            Ok(bundle) => {
                self.log_diag_error = None;
                self.log_diag = Some(bundle);
            }
            Err(err) => {
                self.log_diag = None;
                self.log_diag_error = Some(err);
            }
        }
    }

    /// 执行深度体检给出的一键修复动作并立刻保存配置。
    pub fn apply_diag_quick_fix(&mut self, fix: crate::diag_analyzer::QuickFix) {
        use crate::diag_analyzer::QuickFix;
        use crate::options::{FpsCap, FrameGen, TextureDetail};
        let bin = picker::launcher_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("bin");
        match fix {
            QuickFix::LowerTextureAndLock2x => {
                self.settings.options.texture_detail = TextureDetail::Low;
                if matches!(
                    self.settings.options.framegen,
                    FrameGen::Dlss3x | FrameGen::Dlss4x
                ) {
                    self.settings.options.framegen = FrameGen::Dlss;
                }
                self.save_settings_if_changed();
                self.notice = Some("已一键将纹理设为「省显存」并将高倍帧生成稳锁回 2x（下次启动生效）。".to_string());
            }
            QuickFix::SwitchToBalancedTexture => {
                self.settings.options.texture_detail = TextureDetail::Medium;
                self.save_settings_if_changed();
                self.notice = Some("已一键将纹理设为「均衡（降 1 级）」，可显著减少 8 GB 显存高频紧缩。".to_string());
            }
            QuickFix::Unlock60Fps => {
                self.settings.options.fps_cap = FpsCap::Sixty;
                self.save_settings_if_changed();
                self.notice = Some("已一键解锁 60 FPS 上限（下次启动生效）。".to_string());
            }
            QuickFix::DisableDxgiProxy => {
                let src = bin.join("dxgi.dll");
                let dst = bin.join("dxgi.dll.disabled");
                if src.is_file() {
                    let _ = std::fs::remove_file(&dst);
                    match std::fs::rename(&src, &dst) {
                        Ok(()) => {
                            self.notice = Some("已将 bin\\dxgi.dll 安全隔离为 dxgi.dll.disabled。".to_string());
                        }
                        Err(e) => {
                            self.notice = Some(format!("隔离 dxgi.dll 失败（请先关闭游戏）：{e}"));
                        }
                    }
                } else {
                    self.notice = Some("bin\\dxgi.dll 已处于隔离状态，无需重复操作。".to_string());
                }
            }
            QuickFix::CleanStrayWinmm => {
                let target = bin.join("winmm.dll");
                if target.is_file() {
                    match std::fs::remove_file(&target) {
                        Ok(()) => {
                            self.notice = Some("已清理冗余的 bin\\winmm.dll。".to_string());
                        }
                        Err(e) => {
                            self.notice = Some(format!("清理 winmm.dll 失败（请先关闭游戏）：{e}"));
                        }
                    }
                } else {
                    self.notice = Some("未检测到 bin\\winmm.dll，状态正常。".to_string());
                }
            }
        }
        self.run_log_checkup();
    }

    fn poll_diag_export(&mut self) {
        let Some(rx) = self.diag_export_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(zip_path)) => {
                self.diag_export_rx = None;
                if !crate::detached::reveal_in_explorer(&zip_path)
                    && let Some(parent) = zip_path.parent()
                {
                    crate::app_update::open_url(&parent.display().to_string());
                }
                self.notice = Some(format!(
                    "已导出脱敏诊断包：{}（已隐藏本机用户名，可直接发群排查）",
                    zip_path.display()
                ));
            }
            Ok(Err(err)) => {
                self.diag_export_rx = None;
                self.notice = Some(format!("导出诊断包失败：{err}"));
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.diag_export_rx = None;
            }
        }
    }

    fn start_with_mode(&mut self, precompile_only: bool, preload_all: bool) {
        if self.is_busy() {
            return;
        }
        self.sweep_mfg_residue();
        self.sweep_source_marker();
        // 直通 larp 引擎时不再盲目覆盖 settings.ini（保留玩家在游戏内 F1 的所有改动），
        // 但若首次启动尚无 settings.ini，则先同步一次启动器配置（确保 DLSS/分辨率/帧生成等首次即生效）；
        // 若玩家在外部改了 bin\controls.ini，同步到引擎优先读取的 data\7952987A\controls.ini。
        if let Some(root) = picker::launcher_dir() {
            let d = self
                .effective_data_dir()
                .unwrap_or_else(|| root.join("data"));
            let c = self
                .cache_dir
                .clone()
                .unwrap_or_else(|| root.join("cache"));
            if crate::pipelines::seed_initial_pipelines(&c) {
                self.log_line(
                    "== 已为首次缓存目录写入内置首局实机管线种子（drawn/quad-pipelines.txt），减少首局进城边玩边编卡顿 ==".to_string(),
                );
            }
            // 启动前先检查玩家是否在游戏内 F1 刚改过 settings.ini：若磁盘文件比上次同步更新，
            // 先反向拉取 F1 的修改，绝不把玩家在游戏内保存好的设置顶回旧值！
            let disk_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
            if disk_mtime.is_some() && disk_mtime != self.larp_ini_mtime {
                if crate::larp_direct::pull_from_larp_ini(&d, &mut self.settings.options) {
                    if let Some(sp) = self.settings_path.as_deref() {
                        let _ = store::save(sp, &Stored::from_settings(&self.settings));
                    }
                    self.log_line("== 启动前同步：检测到游戏内 F1 较新改动，已先拉取保留 ==".to_string());
                }
            }
            // 启动前先反向拉取磁盘上较新的 F1 改动，再把当前启动器全部受管键增量合并写回 settings.ini / menu_style.ini，
            // 确保启动器与游戏内 F1 设置 100% 一致（合并写入会保留其余 100+ 项未托管 F1 键值）。
            let _ = std::fs::create_dir_all(d.join("7952987A").join("saves"));
            let _ = std::fs::create_dir_all(d.join("7952987A").join("storage"));
            if crate::larp_direct::push_to_larp_ini(
                &d,
                &self.settings.options,
                self.gpu,
                self.settings.dlss_framegen,
            )
            .is_ok()
            {
                self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                self.log_line(
                    "== 启动前同步：已将启动器画面、分辨率与超分/插帧配置同步写入 data\\7952987A\\settings.ini ==".to_string(),
                );
            }
            let keep_host_pad =
                matches!(self.settings.options.controls_mode, crate::options::ControlsMode::Auto);
            let want_tkc = self.settings.options.tkc_controls
                && !self.settings.options.disable_all_custom_mods
                && !matches!(
                    self.settings.options.controls_mode,
                    crate::options::ControlsMode::Gamepad | crate::options::ControlsMode::DualSense
                );
            if crate::larp_direct::sync_tkc_controls(&root, want_tkc, keep_host_pad) {
                let mode_tag = if keep_host_pad {
                    "键鼠手柄共生"
                } else {
                    "纯键鼠模式"
                };
                self.log_line(format!(
                    "== 已启用汉化版 TKC 原生动作级键鼠（TrueKeys v0.3.8 · {mode_tag} · 游戏内按 F9 呼出中文改键菜单）=="
                ));
            }
            // ReVIvedMP 专用服直连模组按需启停：默认关闭保持 .disabled，预编译或禁用自定义模组时自动隔离。
            let revived_cfg = crate::larp_direct::load_revived_config(&root);
            let want_revived = !precompile_only
                && !self.settings.options.disable_all_custom_mods
                && revived_cfg.enabled;
            crate::larp_direct::sync_revived_mod(&root, want_revived);
            // 同步当前所选修改器 DLL 状态（GHST / Menyoo / Off），必须在写 larp-switches.ini 之前执行，
            // 确保 mods\ghst-trainer.dll 已就绪且 LARP_SDL=0 判定准确，避免修改器一直留在 .disabled。
            if !precompile_only
                && let Err(err) = crate::mods::sync_trainer_files(&root, self.settings.trainer_mode)
            {
                self.log_line(format!("== 同步修改器状态失败：{err} =="));
            }
            match crate::larp_direct::write_larp_switches(
                &root,
                &d,
                &c,
                &self.settings.options,
                &self.hw_report,
                self.settings.rt_tier,
            ) {
                Ok(path) => {
                    if self.gpu == GpuVendor::Amd {
                        self.log_line(
                            "== 检测到 AMD 显卡：已启用 VODKA v0.8.1 原生 RDNA 优化路径 (bin\\JiangCheVI.exe + Wave32) =="
                                .to_string(),
                        );
                    }
                    self.log_line(format!(
                        "== 已按本机硬件写入引擎参数：{}（光追：{}）==",
                        path.display(),
                        crate::larp_direct::rt_tier_full_label(self.settings.rt_tier)
                    ));
                }
                Err(err) => self.log_line(format!("== 写入 larp-switches.ini 失败：{err} ==")),
            }
            // 预编译期间临时隔离 bin\dxgi.dll（Menyoo DX12 代理），防止 AMD/NVIDIA 隐藏窗口预编译
            // 1 秒内触发 0x887A0005（显卡设备被移除）；正常启动游戏时自动无损恢复。
            let dxgi_live = root.join("bin").join("dxgi.dll");
            let dxgi_bak = root.join("bin").join("dxgi.dll.preload_bak");
            if precompile_only {
                if dxgi_live.is_file() {
                    let _ = std::fs::rename(&dxgi_live, &dxgi_bak);
                }
            } else if dxgi_bak.is_file() {
                if !dxgi_live.is_file() {
                    let _ = std::fs::rename(&dxgi_bak, &dxgi_live);
                } else {
                    let _ = std::fs::remove_file(&dxgi_bak);
                }
            }
            let dlss_fg_selected = !precompile_only
                && matches!(
                    self.settings.options.framegen,
                    crate::options::FrameGen::Dlss
                        | crate::options::FrameGen::Dlss3x
                        | crate::options::FrameGen::Dlss4x
                );
            let xess_mult = if precompile_only {
                0
            } else {
                self.settings.options.xess_fg_mult
            };
            match crate::larp_direct::sync_sm86_proxy(
                &root,
                self.gpu,
                self.settings.dlss_framegen,
                xess_mult,
                dlss_fg_selected,
            ) {
                Some("xess") => self.log_line(format!(
                    "== 已为 NVIDIA 显卡自动激活 dlssg_sm86 v0.4.3（Engine=XeSS，已解锁 XeSS {}x 帧生成）==",
                    self.settings.options.xess_fg_mult
                )),
                Some("dlss") => self.log_line(
                    "== 已为 RTX 20/30 显卡按需激活 dlssg_sm86 v0.4.3（仅 DLSS-G，不劫持超分）==".to_string(),
                ),
                _ => {}
            }
        }
        if let Err(error) = session::guard(&self.settings, &Tasklist) {
            self.notice = Some(error.to_string());
            return;
        }
        let skip_warm = Arc::new(AtomicBool::new(false));
        let profile = self.profile().clone();
        let repo = match (&self.repo, &self.victory_exe) {
            (Some(repo), _) => repo.clone(),
            (None, Some(_)) => PathBuf::new(),
            (None, None) => {
                self.notice = Some(
                    "没找到 江彻 GTA VI 项目目录。请从项目目录运行启动器，或使用 --victory-exe <路径> 指定已编译的 VIctory。"
                        .to_string(),
                );
                return;
            }
        };
        let mut plan = match session::make_plan(
            &self.settings,
            &repo,
            self.victory_exe.as_deref(),
            &profile,
        ) {
            Ok(mut plan) => {
                // 鍚姩鐢婚潰涓婄殑銆岃烦杩囬鐑€嶅紑鍏宠鎺ヨ繘棰勭儹閭ｄ�?姝ワ紙瑙?`spawn_steps`锛�?�?
                plan.skip_warm = Arc::clone(&skip_warm);
                plan
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                return;
            }
        };
        // 闂紩鎿庝�?娆°€岃繕瑕佸仛鍑犳潯銆嶏細璐︽湰浼氭妸杩欎�?鐗堜笉璁ゅ緱鐨勬�?��板綍涔熺畻鎴�?��鍋氾�?05 鏉�?�氨鏄繖涔堟潵鐨勶級銆?
        if plan.warm.is_some()
            && let Some(exe) = plan.victory_path.clone()
            && let Some(engine) = self.engine_report(&exe, &plan.env)
        {
            plan.trust_engine(engine.to_make, self.settings.always_rewarm);
        }
        // 仅在旧版非直连模式下同步 folders.txt（直连 VODKA/JiangCheVI.exe 通过 LARP_DATA_DIR / LARP_CACHE_DIR 直传，不建 engine-home）。
        if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            self.sync_folders_to_engine(None, None);
        }
        // 确保直连 bin\larp.exe 拿到正确的 LARP_DATA_DIR。
        if let Some(data_dir) = self.effective_data_dir() {
            let _ = std::fs::create_dir_all(&data_dir);
            plan.env
                .push(("LARP_DATA_DIR".into(), data_dir.into_os_string()));
        }
        if !precompile_only && self.settings.options.fuji3510_deyellow {
            plan.env.push(("LARP_FUJI3510".into(), "1".into()));
            self.log_line("== 画面调色：已启用引擎原生 Fuji3510 去除黄色滤镜 (LARP_FUJI3510=1) ==".to_string());
        }
        // ray_reconstruction 完全由 settings.ini 双向同步控制，不再下发 LARP_RR=1 锁死游戏内 F1 开关。
        let xess_mult = if self.settings.options.xess_fg_mult >= 2 {
            self.settings.options.xess_fg_mult.min(4)
        } else if self.settings.options.frame_generator_override.eq_ignore_ascii_case("xess") {
            2
        } else {
            0
        };
        let nv_sm86_xess = self.gpu == GpuVendor::Nvidia
            && xess_mult >= 3
            && picker::launcher_dir().is_some_and(|r| {
                crate::larp_direct::has_sm86_bundle(&r)
                    && r.join("bin")
                        .join("dlssg_sm86")
                        .join("xefg")
                        .join("xefg_kernels.dll")
                        .is_file()
            });
        if !precompile_only && xess_mult >= 2 && !nv_sm86_xess {
            plan.env.push(("LARP_XESS_FG".into(), xess_mult.to_string().into()));
            self.log_line(format!(
                "== 帧生成：已启用 Intel XeSS 3.0.2 原生插帧 ({xess_mult}x) + XeLL 低延迟 (LARP_XESS_FG={xess_mult}，已与 NVIDIA Reflex 互斥关闭) =="
            ));
        }
        if !precompile_only
            && !self.settings.options.disable_all_custom_mods
            && let Some(root) = picker::launcher_dir()
        {
            let revived_cfg = crate::larp_direct::load_revived_config(&root);
            if revived_cfg.enabled
                && crate::larp_direct::find_revived_dll(&root)
                    .is_some_and(|(_, active)| active)
            {
                let pairs = crate::larp_direct::revived_env_pairs(&root, &revived_cfg);
                for (k, v) in pairs {
                    plan.env.push((k.into(), v.into()));
                }
                self.log_line(format!(
                    "== ReVIvedMP 联机直连：目标服务器 {} · 昵称 {}（游戏内可语音/同步玩家与车流）==",
                    revived_cfg.server.trim(),
                    crate::larp_direct::sanitize_revived_name(&revived_cfg.name)
                ));
            }
        }
        if !precompile_only {
            // 运行时标识仅保留在隐蔽溯源印记中，不向明文日志输出。
            if !self.anticheat.is_empty() && !self.settings.options.read_bounce {
                self.log_line(format!(
                    "== 提示：检测到 {} 正在运行；如开机几秒出现 0x80000003 断点闪退，请退出反作弊并重启 Windows，或在「启动设置 → 进阶与排错」开启「防读盘全零缓冲（DARNER_READ_BOUNCE=1）」==",
                    self.anticheat.join("、")
                ));
            }
            // 直连 bin\larp.exe 模式下绝不在启动前盲目覆盖 settings.ini，确保游戏内 F10 改动完整保留；
            // 仅在缺失 larp.exe（老底座回退）时才写 darner-settings.txt。
            if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
                self.sync_to_darner(false);
            }
            // 直连 larp.exe：NVIDIA 显卡自动通过 larp.exe nv-profile 写入着色器堆防 0x887A0005。
            if let Some(root) = picker::launcher_dir()
                && let Some(larp_exe) = crate::larp_direct::find_larp_exe(&root)
            {
                crate::larp_direct::ensure_nvidia_shader_heap(&larp_exe, &self.hw_report);
            }
            // NVIDIA Smooth Motion lives in the driver's profile, not in VIctory's environment:
            // written now, so the game starts with the switch as the Play page shows it. A failure
            // is reported and the game starts all the same.
            // 与 DLSS 插帧严格互斥：非 N 卡或已开 DLSS 插帧时绝不开启 Smooth Motion。
            let resolved_fg = crate::options::resolve_framegen(
                &self.settings.options,
                self.settings.dlss_upscaling,
                self.settings.dlss_framegen,
                self.settings.streamline_missing,
            );
            let on = self.settings.dlss_upscaling
                && self.settings.options.smooth_motion
                && resolved_fg.multiplier().is_none();
            match crate::smooth_motion::sync(on) {
                Ok(Some(done)) => self.log_line(format!("== {done} ==")),
                Ok(None) => {}
                Err(error) if on => {
                    self.notice = Some(format!("无法启用 Smooth Motion：{error}"));
                }
                Err(_) => {}
            }
            if self.gpu == GpuVendor::Nvidia && self.vram_bytes > 0 {
                let bin_dir = self
                    .victory_exe
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    .or_else(|| picker::launcher_dir().map(|d| d.join("bin")));
                match crate::smooth_motion::sync_shader_heap(self.vram_bytes, bin_dir.as_deref()) {
                    Ok(Some(done)) => self.log_line(format!("== {done} ==")),
                    Ok(None) => {}
                    Err(error) => {
                        self.log_line(format!("== NVIDIA 着色器堆自动设置未写入：{error} =="));
                    }
                }
            }
        }
        // NVIDIA 着色器堆配额：仅当用户手动设置了比硬件自动档（1024/2048/4096 MiB）更大的值时才覆盖，
        // 严禁让旧默认值 1 GB（0x40000000）把 12/16/24 GB 显卡刚写好的 2048/4096 MiB 覆写回 1 GB！
        let auto_heap_mb = crate::smooth_motion::recommended_shader_heap_mb(self.vram_bytes).unwrap_or(0);
        let manual_heap_mb = self.settings.options.shader_heap >> 20;
        if !precompile_only
            && self.settings.options.shader_heap != 0
            && (auto_heap_mb == 0 || manual_heap_mb > auto_heap_mb)
        {
            match crate::nvgpu::set_shader_heap(self.settings.options.shader_heap) {
                Ok(done) => self.log_line(format!(
                    "== NVIDIA 着色器堆：{} → {}（配置：{}，驱动回读 {}）==",
                    crate::nvgpu::label(done.value),
                    format_args!("{:#010x}", done.value),
                    done.profile,
                    format_args!("{:#010x}", done.read_back)
                )),
                Err(error) => self.log_line(format!(
                    "== NVIDIA 着色器堆：没写进去：{error}（驱动库{}）==",
                    if crate::nvgpu::present() { "在" } else { "不在" }
                )),
            }
        }
        let mut subtitle_port: Option<u16> = None;
        // 自动为本机 bin\larp.exe / bin\larp-amd.exe 写入 Windows 高性能独显偏好（GpuPreference=2），
        // 避免双显卡笔记本误跑在核显上触发闪退。
        if let Some(dir) = picker::launcher_dir() {
            ensure_high_perf_gpu_preference(&dir);
            // 预编译期间通过 launch::preload_steps 传入 LARP_NO_MODS=1 隔离模组，
            // 不再修改磁盘上修改器 DLL 后缀（避免预编译结束后修改器永久留在 .disabled 状态）。
        }
        if !precompile_only && self.settings.subtitles_enabled {
            if let Some(dir) = picker::launcher_dir()
                && crate::subtitles::check_dir(&dir).ready()
                && let Some(port) = crate::subtitles::pick_free_udp_port()
            {
                plan.env
                    .push(("LARP_SUBTITLE_PORT".into(), port.to_string().into()));
                subtitle_port = Some(port);
                self.log_line(format!(
                    "== 电台字幕：已分配本地 D3D12 原生叠加端口 127.0.0.1:{port}（真全屏无遮挡）=="
                ));
            } else {
                self.log_line("== 电台字幕：未检测到已安装的运行时或字幕库，本次跳过 ==".to_string());
            }
        }
        if !precompile_only
            && self.settings.trainer_mode == crate::mods::TrainerMode::Menyoo
            && self.settings.dlss5_enabled
        {
            self.log_line("== 提示：Menyoo DX12（bin\\dxgi.dll）与实验性 DLSS 5（ReShade）均挂钩 Present，若闪退请先关闭其中一项 ==".to_string());
        }
        let dlss5_guard = if !precompile_only && self.settings.dlss5_enabled {
            if let Some(dir) = picker::launcher_dir() {
                let is_nvidia = matches!(self.gpu, GpuVendor::Nvidia);
                let gpu_tag = match self.gpu {
                    GpuVendor::Nvidia => "NVIDIA · renodx-dlss5-Chs",
                    GpuVendor::Amd => "AMD · dlssnr_amd",
                    GpuVendor::Intel => "Intel Arc · dlssnr_amd",
                    _ => "通用 · dlssnr_amd",
                };
                match crate::dlss5::Running::prepare(&dir, is_nvidia) {
                    Ok(guard) => {
                        let reshade = crate::dlss5::runtime_dir(&dir).join("ReShade64.dll");
                        plan.env.push(("LARP_RESHADE_DLL".into(), reshade.into_os_string()));
                        self.log_line(format!(
                            "== DLSS 5（实验性）：已按本机绝对路径生成 bin\\ReShade.ini 并通过引擎内载 ReShade64.dll（{gpu_tag}）=="
                        ));
                        guard
                    }
                    Err(err) => {
                        self.log_line(format!("== DLSS 5（实验性）未启用：{err} =="));
                        crate::dlss5::Running::none()
                    }
                }
            } else {
                crate::dlss5::Running::none()
            }
        } else {
            if let Some(dir) = picker::launcher_dir() {
                crate::dlss5::cleanup_staged(&dir);
            }
            crate::dlss5::Running::none()
        };
        let steps: Result<Vec<Step>, jiangche_core::run::RunError> = if precompile_only {
            launch::preload_steps(&plan, preload_all)
        } else {
            launch::play_steps(&plan, self.settings.options.warm_first)
        };
        // 鏃ュ織閲屽啓娓呰繖娆′负浠€涔堥鐑€佷负浠€涔堜笉棰�?��锛氫笅涓�?��″嚭闂鑳界洿鎺ュ�?���?��嬶紝涓嶇敤鐚溿€?
        if let Some(warm) = plan.warm.as_ref() {
            self.log_line(if warm.needed {
                format!("== 预热：这次要做 {} 条 ==", warm.left)
            } else if warm.left == 0 {
                "== 预热：账本上没有待做的管线（没玩过，或者已经全做完了）==".to_string()
            } else {
                format!(
                    "== 预热：这次跳过，还剩 {} 条（上一轮试过没有进展，或者驱动做不出来）==",
                    warm.left
                )
            });
        }
        let warm_left = plan.warm.as_ref().filter(|warm| warm.needed).map(|warm| warm.left);
        match steps {
            Ok(steps) => self.spawn_steps(steps, precompile_only, skip_warm, warm_left, subtitle_port, dlss5_guard),
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    fn spawn_steps(
        &mut self,
        steps: Vec<Step>,
        shaders_only: bool,
        skip_warm: Arc<AtomicBool>,
        warm_left: Option<u64>,
        subtitle_port: Option<u16>,
        dlss5: crate::dlss5::Running,
    ) {
        let labels: Vec<String> = steps.iter().map(|s| s.label.clone()).collect();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        job::spawn_cancellable(steps, tx, Arc::clone(&cancel));
        self.plan_warm_left = warm_left;
        // larp 引擎已原生内置 1:1 键鼠与 bin\controls.ini，不再拉起旧版外置 bin\jiangche-mnk.exe 避免按键/视角冲突。
        let mnk = crate::mnk::Running::none();
        let subtitles = if let (Some(port), Some(dir)) = (subtitle_port, picker::launcher_dir()) {
            match crate::subtitles::Running::start(
                &dir,
                port,
                self.settings.subtitles_top,
                self.settings.subtitles_bilingual,
            ) {
                Ok(r) => r,
                Err(err) => {
                    self.log_line(format!("== 电台字幕后台启动失败：{err} =="));
                    crate::subtitles::Running::none()
                }
            }
        } else {
            crate::subtitles::Running::none()
        };
        self.running = Some(Running {
            events: rx,
            shaders_only,
            stages: launch_progress::stages_of(&labels),
            cancel,
            skip_warm,
            mnk,
            subtitles,
            dlss5,
        });
        self.step = None;
        self.summary = Summary::default();
        self.tracker = Tracker::start(self.now_secs());
        self.banner = None;
        self.notice = None;
    }

    /// 重新量一次缓存目录的占用（**后台线程**，不阻塞界面）。
    ///
    /// 玩家点「刷新占用」时也会调这里——缓存是长出来的，启动时量过的那次很快就过时。
    /// 数完的结果在下一次 `poll_cache_info()` 里取回。
    pub fn refresh_cache_info(&mut self) {
        if self.cache_info_rx.is_some() {
            return;
        }
        let Some(dir) = self.cache_dir.clone() else {
            self.cache_info = None;
            self.cache_info_rx = None;
            return;
        };
        // 先清掉旧结果：换目录后旧数字会张冠李戴。
        self.cache_info = None;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::cache::describe(&dir));
        });
        self.cache_info_rx = Some(rx);
    }

    /// 后台那次数完了就把结果收下来。每帧调一次，几乎都是空转。
    pub fn poll_cache_info(&mut self) {
        let Some(rx) = &self.cache_info_rx else { return };
        match rx.try_recv() {
            Ok(info) => {
                self.cache_info = Some(info);
                self.cache_info_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // 线程挂了（极少）：别一直显示「正在计算」，给个空的。
                self.cache_info = None;
                self.cache_info_rx = None;
            }
        }
    }

    /// 后台扫描本机各盘符（C:–Z:）及 AppData 下的全部残留着色器缓存。
    pub fn start_scan_all_caches(&mut self) {
        if self.scanned_caches_rx.is_some() {
            return;
        }
        let current = self.cache_dir.clone();
        let root = crate::picker::launcher_dir();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = crate::cache::scan_all_caches(current.as_deref(), root.as_deref());
            let _ = tx.send(found);
        });
        self.scanned_caches_rx = Some(rx);
    }

    pub fn poll_scanned_caches(&mut self) {
        let Some(rx) = &self.scanned_caches_rx else { return };
        match rx.try_recv() {
            Ok(list) => {
                self.scanned_caches = Some(list);
                self.scanned_caches_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scanned_caches_rx = None;
            }
        }
    }

    /// 安全清理某一个检测到的缓存目录（仅删 pipelines/shaders/dstorage/images 与账本）。
    pub fn clean_specific_cache(&mut self, dir: &std::path::Path) {
        match crate::cache::clean_cache_safe(dir) {
            Ok(cache::CleanOutcome::Removed) => {
                self.notice = Some(format!("已安全清理缓存：{}", dir.display()));
                if self.cache_dir.as_deref() == Some(dir) {
                    self.cache_ready = false;
                    self.pipelines = None;
                    self.backlog = None;
                    self.engine = None;
                    self.engine_key = None;
                    self.translated_shaders = 0;
                    self.refresh_cache_info();
                }
                if let Some(list) = &mut self.scanned_caches {
                    list.retain(|item| item.dir != dir);
                }
            }
            Ok(cache::CleanOutcome::NothingToClean) => {
                self.notice = Some(format!("目录中已无残留着色器缓存：{}", dir.display()));
                if let Some(list) = &mut self.scanned_caches {
                    list.retain(|item| item.dir != dir);
                }
            }
            Err(err) => {
                self.notice = Some(err.to_string());
            }
        }
    }

    /// 一键清理全部「非当前生效」的旧版残留缓存目录，保留当前使用的缓存。
    pub fn clean_all_residual_caches(&mut self) {
        let targets: Vec<(std::path::PathBuf, u64)> = self
            .scanned_caches
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|c| !c.is_current)
                    .map(|c| (c.dir.clone(), c.bytes))
                    .collect()
            })
            .unwrap_or_default();
        if targets.is_empty() {
            self.notice = Some("未发现其他盘符或目录的旧版残留缓存。".to_string());
            return;
        }
        let mut ok_count = 0usize;
        let mut freed_bytes = 0u64;
        let mut errs = Vec::new();
        for (dir, bytes) in targets {
            match crate::cache::clean_cache_safe(&dir) {
                Ok(cache::CleanOutcome::Removed) => {
                    ok_count += 1;
                    freed_bytes += bytes;
                    if let Some(list) = &mut self.scanned_caches {
                        list.retain(|item| item.dir != dir);
                    }
                }
                Ok(cache::CleanOutcome::NothingToClean) => {
                    if let Some(list) = &mut self.scanned_caches {
                        list.retain(|item| item.dir != dir);
                    }
                }
                Err(e) => errs.push(e.to_string()),
            }
        }
        let freed_gb = freed_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if errs.is_empty() {
            self.notice = Some(format!(
                "已清理 {ok_count} 处旧版残留缓存，释放约 {freed_gb:.2} GB 空间。"
            ));
        } else {
            self.notice = Some(format!(
                "已清理 {ok_count} 处（约 {freed_gb:.2} GB），另有 {} 处失败：{}",
                errs.len(),
                errs[0]
            ));
        }
    }

    /// Cleans the shader cache after the user confirmed.
    pub fn clean_cache(&mut self) {
        self.confirm_clean = false;
        let Some(dir) = self.cache_dir.clone() else {
            self.notice = Some("找不到缓存目录：未设置 LOCALAPPDATA。".to_string());
            return;
        };
        let cleaned = cache::clean_cache(&dir);
        // With the cache gone, forget BOTH the primary and fallback warm markers and reset live UI state.
        let forgotten = if cleaned.is_ok() {
            let mut warn = String::new();
            if let Some(marker) =
                crate::warm_state::marker_path(std::env::var_os("LOCALAPPDATA").as_deref())
                && let Err(e) = crate::warm_state::forget_marker(&marker)
            {
                warn.push_str(&format!(" (无法删除 {}: {e})", marker.display()));
            }
            let fallback = crate::warm_state::fallback_marker(&dir);
            if let Err(e) = crate::warm_state::forget_marker(&fallback) {
                warn.push_str(&format!(" (无法删除 {}: {e})", fallback.display()));
            }
            self.cache_ready = false;
            self.pipelines = None;
            self.backlog = None;
            self.engine = None;
            self.engine_key = None;
            self.translated_shaders = 0;
            self.refresh_cache_info();
            if warn.is_empty() { Ok(()) } else { Err(warn) }
        } else {
            Ok(())
        };
        let mut notice = match cleaned {
            Ok(cache::CleanOutcome::Removed) => format!("已清除着色器缓存：{}", dir.display()),
            Ok(cache::CleanOutcome::NothingToClean) => "没有可清除的着色器缓存。".to_string(),
            Err(error) => error.to_string(),
        };
        if let Err(warning) = forgotten {
            notice.push_str(&warning);
        }
        self.notice = Some(notice);
    }

    /// 寤鸿椤�?���?��鏃惰皟鐢細�?跺悗鍙扮嚎绋�?��缁撴灉锛涚涓€娆℃墦�?�?���?��涓€涓嚎绋�?��璇荤紦�??鑱旂綉銆?
    pub fn poll_portwatch(&mut self) {
        if let Some(rx) = &self.portwatch_rx {
            match rx.try_recv() {
                Ok(snapshot) => {
                    self.portwatch = Some(snapshot);
                    self.portwatch_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.portwatch_rx = None,
            }
        }
        if self.portwatch.is_none() && self.portwatch_rx.is_none() && !self.portwatch_tried {
            self.portwatch_tried = true;
            self.spawn_portwatch(false);
        }
    }

    /// 鑱旂綉鍒锋柊锛堝崱鐗囦笂鐨勩�?��埛鏂�?��嶏級锛氬け璐ュ氨淇濈�?鐜版湁鏁版嵁�?
    pub fn refresh_portwatch(&mut self) {
        if self.portwatch_rx.is_some() {
            return;
        }
        self.spawn_portwatch(true);
    }

    fn spawn_portwatch(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.portwatch_rx = Some(rx);
        std::thread::spawn(move || {
            let snapshot = if force {
                crate::portwatch::refresh().unwrap_or_else(crate::portwatch::load)
            } else {
                crate::portwatch::load()
            };
            let _ = tx.send(snapshot);
        });
    }

    pub fn poll_board(&mut self) {
        if let Some(rx) = &self.board_rx {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    self.board = Some(data);
                    self.board_error = None;
                    self.board_rx = None;
                }
                Ok(Err(e)) => {
                    self.board_error = Some(e);
                    self.board_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.board_rx = None,
            }
        }
        if self.board.is_none() && self.board_rx.is_none() && !self.board_tried {
            self.board_tried = true;
            self.spawn_board(false);
        }
    }

    pub fn refresh_board(&mut self) {
        if self.board_rx.is_some() {
            return;
        }
        self.board_error = None;
        self.spawn_board(true);
    }

    fn spawn_board(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.board_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::portwatch_board::load_leaderboard(force));
        });
    }

    pub fn poll_fps_samples(&mut self) {
        if let Some(rx) = &self.fps_samples_rx {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    self.fps_samples = Some(data);
                    self.fps_samples_error = None;
                    self.fps_samples_rx = None;
                }
                Ok(Err(e)) => {
                    self.fps_samples_error = Some(e);
                    self.fps_samples_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.fps_samples_rx = None,
            }
        }
        if self.fps_samples.is_none() && self.fps_samples_rx.is_none() && !self.fps_samples_tried {
            self.fps_samples_tried = true;
            self.spawn_fps_samples(false);
        }
    }

    pub fn refresh_fps_samples(&mut self) {
        if self.fps_samples_rx.is_some() {
            return;
        }
        self.fps_samples_error = None;
        self.spawn_fps_samples(true);
    }

    fn spawn_fps_samples(&mut self, force: bool) {
        let (tx, rx) = mpsc::channel();
        self.fps_samples_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::portwatch_board::load_samples(force));
        });
    }

    /// 闂紩鎿庝�?娆°€屼綘杩欑増杩樿鍋氬嚑鏉°�?��紱鍚屼�?�?exe / 缂撳�?/ 鐜鍙棶涓€娆★紙鏈満瀹炴�?0.9 绉掞級銆?    ///
    /// 璐︽湰鍙ｅ緞浼氭�?*杩欎竴鐗堝紩鎿庝笉璁ゅ緱鐨勬�?��板綍**涔熺畻鎴�?��鍋氾紝鐜╁灏变細鐪�?��銆岃繕鏈?805 鏉°€?    /// 姘歌繙涓嶅姩锛堝紩鎿庤嚜宸辩殑缁熻�?0锛�?�?��繖閲屾嬁�?��搸鐨?`to_make` 绾犳�?�冦�?
    pub fn engine_report(&mut self, exe: &std::path::Path, env: &jiangche_core::run::Env) -> Option<crate::pipelines::Engine> {
        let key = format!(
            "{}|{}|{}",
            crate::warm_state::build_id(exe),
            self.cache_dir
                .as_ref()
                .map_or(String::new(), |dir| dir.display().to_string()),
            crate::warm_state::env_key(env),
        );
        if self.engine_key.as_deref() == Some(key.as_str()) {
            return self.engine;
        }
        self.engine = crate::pipelines::probe(
            exe,
            env,
            std::time::Duration::from_secs(25),
        );
        if self.engine.is_some() {
            self.engine_key = Some(key);
        }
        self.engine
    }

    /// 椤甸潰鎵撳紑鏃堕『鎵�?��涓€娆★紙�?�?��闂繃銆佹垨鑰呯紦�?��?洰褰曡繕娌￠厤濂藉氨璺宠繃锛夈€?
    pub fn probe_engine_now(&mut self) {
        if self.engine_key.is_some() {
            return;
        }
        self.translated_shaders = self
            .cache_dir
            .as_deref()
            .map(|dir| crate::pipelines::count_translated_shaders(dir, 100_000))
            .unwrap_or(0);
        // larp 引擎没有旧 Darner 的 `victory warm --used --limit 0` 离线探测子命令，
        // 避免切到「着色器」页时在主线程同步拉起子进程导致界面卡顿。
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            self.engine_key = Some("larp".to_string());
            return;
        }
        let profile = self.profile().clone();
        let Ok(plan) = session::make_plan(
            &self.settings,
            &self.repo_or_empty(),
            self.victory_exe.as_deref(),
            &profile,
        ) else {
            return;
        };
        if let Some(exe) = plan.victory_path.clone() {
            let _ = self.engine_report(&exe, &plan.env);
        }
    }

    /// 异步读取「工具箱」系统状态，避免切换至工具箱 Tab 时阻塞 UI 主线程。
    pub fn ensure_toolbox_async(&mut self) {
        if self.toolbox.is_some() || self.toolbox_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.toolbox_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::toolbox::read());
        });
    }

    fn poll_toolbox(&mut self) {
        if let Some(rx) = &self.toolbox_rx {
            if let Ok(checks) = rx.try_recv() {
                self.toolbox = Some(checks);
                self.toolbox_rx = None;
            }
        }
    }

    /// Drains the results of the threads started earlier.
    pub fn poll(&mut self) {
        self.poll_dialog();
        self.poll_verify();
        self.poll_manifest();
        self.poll_job();
        self.poll_game_exit();
        self.poll_diag_export();
        self.poll_larp_ini_live();
        self.poll_pipelines();
        self.poll_update();
        self.poll_cache_info();
        self.poll_scanned_caches();
        self.poll_toolbox();
        self.music.poll();
        // �?��绐�?椂鏌ヤ�?娆℃洿鏂�?��鏈�?叕鍛婂氨�?��紙`update.txt` 娌￠厤鍦板潃灏变粈涔堥兘涓嶅仛锛夈€?
        if !self.update_auto_checked {
            self.update_auto_checked = true;
        }
    }

    /// 娓告垙鏄?detached 鍚姩鐨勶細姣忕鐪嬩�?娆�?�畠杩樺�?��嶅湪銆傞�?��浜嗗氨鍐欎�?琛屾棩蹇椼€佸脊涓€鏉℃彁绀猴紝
    /// 骞舵妸銆屾鍦ㄨ繍琛屻€嶆�?鎺�?�?���?��惁鍒欑獥鍙ｄ細涓�?��翠互涓烘父鎴忚繕�?���?���?
    fn poll_game_exit(&mut self) {
        let Some(pid) = self.game_pid else { return };
        let now = self.now_secs();
        if now < self.game_checked_at + 1.0 {
            return;
        }
        self.game_checked_at = now;
        if crate::processes::alive(pid) {
            return;
        }
        self.game_pid = None;
        self.active_subtitles = None;
        self.active_dlss5 = None;
        let mut had_error_cause: Option<String> = None;
        if let Some(mon) = self.session_monitor.take() {
            let report = mon.finish();
            if let Some(err) = report
                .causes
                .iter()
                .find(|c| matches!(c.severity, crate::telemetry::Severity::Error))
            {
                had_error_cause = Some(err.title.clone());
            }
            self.log_line(report.copy_text());
            self.session_history.insert(0, report.clone());
            self.session_history.truncate(10);
            self.diag_selected = 0;
            self.diag_view_live = false;
            self.last_session_report = Some(report);
        }
        let played = self
            .game_started_at
            .take()
            .map(|at| at.elapsed().as_secs())
            .unwrap_or(0);
        if let Some(err_title) = had_error_cause {
            let reason = format!(
                "上次游戏运行 {played} 秒后异常退出（{err_title}）。可使用「安全模式启动」临时关闭第三方 Mod 与帧生成排错。"
            );
            crate::diag_bundle::save_crash_reason(&reason);
            self.last_crash_reason = Some(reason);
        } else if played < 45 {
            let reason = format!(
                "上次游戏仅运行 {played} 秒即退出，可能发生了启动期闪退。可使用「安全模式启动」临时禁用第三方 Mod 与实验项进行排错。"
            );
            crate::diag_bundle::save_crash_reason(&reason);
            self.last_crash_reason = Some(reason);
        } else {
            self.dismiss_crash_banner();
        }
        let time = if played >= 60 {
            format!("{} 分 {} 秒", played / 60, played % 60)
        } else {
            format!("{played} 秒")
        };
        // �?��鍑鸿繖涓�?��诲瓨妗ｅ垰鍐欏畬锛氭�?`engine-home` 閲岀殑�?�樹竴浠藉埌�?��埛鐩綍�?        // 涓�?鎹㈡柊鍖咃紙engine-home 鏄┖鐨勶級灏辫兘鎷�?��鏉ャ�?
        // 游戏退出后自动备份当前生效的数据目录：
        // - 自定义存档目录：直接调用 `backup_dir_to_root(&data)`
        // - 默认便携 `data\`：传整合包根目录 `<root>` 给 `userdata::snapshot`（其内部镜像 `<root>\data`）
        let is_direct = picker::launcher_dir()
            .is_some_and(|r| crate::larp_direct::has_direct_engine(&r));
        if is_direct {
            if let Some(data_dir) = self.effective_data_dir() {
                std::thread::spawn(move || {
                    let _ = crate::userdata::backup_dir_to_root(&data_dir, "data");
                });
            }
        } else if let Some(home) = self.active_home_dir() {
            std::thread::spawn(move || {
                let _ = crate::userdata::snapshot(&home);
            });
        }
        // 娓告垙閫�?���?��闊充箰鎺ョ潃�?撅紙璁剧疆杩樺紑�?��鐨勮瘽锛夈€?
        self.music.resume_after_game();
        if self.minimized {
            self.minimized = false;
            self.restore_requested = true;
        }
        self.refresh_saves();
        // 检测游戏运行期间玩家是否在游戏内 F10 菜单保存过设置；若有变化立即反向同步回启动器，绝不丢失。
        let mut synced = 0usize;
        if let Some(data_dir) = self.effective_data_dir() {
            if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options) {
                synced = 1;
                let stored = Stored::from_settings(&self.settings);
                if let Some(path) = &self.settings_path {
                    let _ = store::save(path, &stored);
                }
                self.last_saved = stored;
            }
            self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
        }
        if synced == 0 {
            synced = self.sync_from_darner_if_newer();
        }
        self.log_line(format!("== 游戏已退出（玩了 {time}）=="));
        self.notice = Some(if synced > 0 {
            format!("游戏已退出（玩了 {time}），并已从游戏内 F1 菜单双向同步 {synced} 项设置。")
        } else {
            format!("游戏已退出（玩了 {time}）。")
        });
        // 杩欎竴灞�?��昏繃鐨勭绾�?��杩涗簡璐︽湰锛氫笅娆￠棶�?��搸瑕�?噸鏂伴棶�?
        self.engine = None;
        self.engine_key = None;
    }

    /// �?��搸鐨�?���?��爲鏍�?��锛坄.victory-root`锛�?細璁╁畠鎷掔粷鍐欐父鎴忔暟鎹紝琛ㄧ幇涓恒€�?偣鍚姩绔�?埢閫�?��猴紝�?��鍑轰�?��?1銆嶃�?    /// 瑙ｅ帇鏃舵妸瀹冨�?��涘寘閲岀殑鎯�?���?��疄鍙戠敓杩囷紝鎵�?��ユ瘡娆�?�惎鍔ㄥ墠閮芥尓璧帮紝骞跺湪鏃ュ織閲岃涓€鍙ャ�?
    fn sweep_source_marker(&mut self) {
        let Some(dir) = crate::picker::launcher_dir() else {
            return;
        };
        match crate::policy::move_marker(&dir) {
            Ok(Some(moved)) => self.log_line(format!(
                "== 移走了 {}：引擎的源码树标记会让它拒绝写游戏数据（游戏会立刻退出）。已改名成 {} ==",
                crate::policy::MARKER,
                moved.file_name().unwrap_or_default().to_string_lossy()
            )),
            Ok(None) => {}
            Err(error) => self.log_line(format!(
                "== 无法移走 {}：{error}；游戏可能一启动就退出 ==",
                crate::policy::MARKER
            )),
        }
    }

    /// 涓婁竴娆″穿婧冪�?涓�?�?MFG 鐘舵�?���?��欎細璁╄В閿佸櫒鍗″湪 bridge status锛堢偣浜嗗惎鍔ㄦ病鍙嶅簲銆佽繘绋?0 CPU锛�?�?    /// 鍚姩鍓嶆妸瀹冩尓杩?`bin\_mfgstate_bad\`锛氱�?�?��鐜板�?锛屼笅涓�?��′粠骞插噣鐘舵€佸紑�??�?
    fn sweep_mfg_residue(&mut self) {
        let Some(bin) = self.victory_exe.as_deref().and_then(std::path::Path::parent) else {
            return;
        };
        match crate::mfg_state::sweep(bin) {
            Ok(0) => {}
            Ok(moved) => self.log_line(format!(
                "== 清掉 {moved} 个 MFG 崩溃残留，移走 bin\\\\{} ==",
                crate::mfg_state::BAD_FOLDER
            )),
            Err(error) => self.log_line(format!("== 无法清理 MFG 残留：{error} ==")),
        }
    }

    /// 璇�?紩鎿庣殑绠＄嚎璐︽湰锛氬畠鍙線鏂囦欢閲岃拷鍔狅紝璇讳�?涓�?氨鐭ラ亾棰勭儹鍋�?��鍝簡銆?    ///
    /// 涔�?墠鍚姩鍣ㄥ彧鐪�?��绋�?�?��鍑虹爜锛屼簬鏄�?��鐑崱姝汇�?��竴鏉℃病鍋氬�?��ャ€嶄篃鎶ユ垚鍔燂紝娓告垙鏃ュ織閲屽嵈鏄?    /// `pipelines=0`鈥斺�?��敤鎴风湅鍒扮殑銆岄鐑�?��磋娌￠鐑€嶅氨鏄繖涓€傜幇鍦ㄧ獥鍙ｆ樉�?虹殑鏄处鏈笂�?    /// �?��疄鏉℃暟锛氶鐑繘琛屼腑姣?2 绉掕涓�?��★紝骞虫椂姣?6 绉掍竴娆★紝鏁板瓧鍙樹簡鎵嶅啓杩涙棩蹇椼�?
    fn poll_pipelines(&mut self) {
        let now = self.now_secs();
        let warming = self.step.as_deref().is_some_and(crate::launch::is_warm_step);
        let every = if warming { 3.0 } else { 30.0 };
        if now - self.pipelines_checked_at < every {
            return;
        }
        self.pipelines_checked_at = now;
        // �?��搸鍦ㄩ�?�?��灞€鏃朵細鎶ヤ�?�?`�?made before (<璁惧�?��?, on <鏄惧�?)`锛氭嬁鍒板悗灏卞彧鏁版湰鏈洪偅缁勶紝
        // 涓嶇劧绐�?彛浼�?��鍒殑鏄惧崱銆佸埆鐨�?��澧冭涓�?��鏉＄洰涓�?��风畻杩涙潵锛堝疄�?1773 vs 571锛�?�?
        let device = self.summary.device.as_deref();
        let fresh = self
            .cache_dir
            .as_deref()
            .and_then(|dir| pipelines::read_for(dir, device));
        // 銆岃繕鏈夊嚑鏉℃病鍋氥€嶆槸銆岃涓嶈棰勭儹銆嶇殑鍞竴渚濇嵁锛堣�?`warm_state`锛�?紝椤甸潰涓婁篃瑕佽兘�??埌銆?
        self.backlog = self
            .cache_dir
            .as_deref()
            .and_then(pipelines::backlog);
        if fresh == self.pipelines {
            return;
        }
        if warming && let Some(ledger) = fresh {
            self.log_line(format!(
                "预热进度：已生成 {} 条管线（放弃 {} 条）",
                ledger.made, ledger.failed
            ));
        }
        self.pipelines = fresh;
    }

    /// 每 1 秒实时监听 `data\7952987A\{settings,menu_style,controls}.ini`：
    /// 无论游戏正在运行还是空闲，只要玩家在 F1 菜单或外部改了配置，启动器立即无感拉取更新 UI 与 settings.toml，
    /// 彻底杜绝「F1 顶不掉启动器」或「启动器拿旧值覆盖 F1」！
    fn poll_larp_ini_live(&mut self) {
        let now = self.now_secs();
        if now - self.larp_ini_checked_at < 1.0 {
            return;
        }
        self.larp_ini_checked_at = now;
        let Some(data_dir) = self.effective_data_dir() else {
            return;
        };
        let Some(disk_mtime) = crate::larp_direct::larp_ini_max_mtime(&data_dir) else {
            return;
        };
        if self.larp_ini_mtime.is_some_and(|prev| disk_mtime <= prev) {
            return;
        }
        self.larp_ini_mtime = Some(disk_mtime);
        if crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options) {
            let stored = Stored::from_settings(&self.settings);
            if let Some(path) = &self.settings_path {
                let _ = store::save(path, &stored);
            }
            self.last_saved = stored;
            self.log_line("== 已实时从游戏内 F1 菜单双向同步最新设置 ==".to_string());
        }
    }

    /// Writes the settings file when something changed since the last write.
    pub fn save_settings_if_changed(&mut self) {
        let now = Stored::from_settings(&self.settings);
        if now == self.last_saved {
            return;
        }
        // 同步琉璃液态玻璃主题色与透明度。
        crate::theme::set_glass_opacity(self.settings.glass_opacity);
        crate::theme::set_palette_index(self.settings.theme_palette as usize);
        // 仅当用户在启动器界面里主动改动了游戏内选项（options）时，才增量写入 data\7952987A\settings.ini，
        // 未动过的 F1 键值原样保留，并立刻刷新 mtime 防止自身写入被误判为外部改动。
        if now.options != self.last_saved.options {
            if let Some(data_dir) = self.effective_data_dir() {
                if crate::larp_direct::push_diff_to_larp_ini(
                    &data_dir,
                    &self.last_saved.options,
                    &self.settings.options,
                    self.gpu,
                    self.settings.dlss_framegen,
                )
                .is_ok()
                {
                    self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
                }
            }
            if !picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
                self.sync_to_darner(false);
            }
        }
        if let Some(path) = &self.settings_path
            && let Err(error) = store::save(path, &now)
        {
            self.notice = Some(format!("无法保存设置：{error}"));
        }
        self.last_saved = now;
    }

    /// 将当前启动器全部 F1 对应设置写入 `settings.ini` + `menu_style.ini`（直连引擎）或旧 `darner-settings.txt`。
    pub fn sync_to_darner(&mut self, notify: bool) {
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            let Some(data_dir) = self.effective_data_dir() else {
                if notify {
                    self.notice = Some("未找到数据目录，无法写入 F1 设置文件。".to_string());
                }
                return;
            };
            match crate::larp_direct::push_to_larp_ini(
                &data_dir,
                &self.settings.options,
                self.gpu,
                self.settings.dlss_framegen,
            ) {
                Ok(()) => {
                    self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
                    if notify {
                        let ini = crate::larp_direct::settings_ini_path(&data_dir);
                        self.notice = Some(format!(
                            "已将启动器全部设置同步写入 {} 与 menu_style.ini。",
                            ini.display()
                        ));
                    }
                }
                Err(error) => {
                    if notify {
                        self.notice = Some(format!("写入 F1 设置文件失败：{error}"));
                    }
                }
            }
            return;
        }
        let Some(path) = self.darner_settings_path() else {
            if notify {
                self.notice = Some("未找到启动器目录，无法写入 darner-settings.txt。".to_string());
            }
            return;
        };
        let resolved_fg = crate::options::resolve_framegen(
            &self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.streamline_missing,
        );
        match crate::darner_sync::write_file(
            &path,
            &self.settings.options,
            &self.settings,
            self.vram_bytes,
            resolved_fg,
        ) {
            Ok(mtime) => {
                self.darner_settings_mtime = mtime;
                if notify {
                    self.notice = Some(format!("已将启动器设置同步写入 {}。", path.display()));
                }
            }
            Err(error) => {
                if notify {
                    self.notice = Some(format!("写入 F1 设置文件失败：{error}"));
                }
            }
        }
    }

    /// 若 `folders.txt` 或 `darner-settings.txt` 修改时间新于上次同步，则将玩家在游戏内 F1/F2/F3 保存的改动导入启动器。
    pub fn sync_from_darner_if_newer(&mut self) -> usize {
        let folder_changed = usize::from(self.sync_folders_from_engine_if_newer());
        let Some(path) = self.darner_settings_path() else {
            return folder_changed;
        };
        let Some(mtime) = crate::darner_sync::file_mtime(&path) else {
            return folder_changed;
        };
        if self.darner_settings_mtime.is_some_and(|prev| mtime <= prev) {
            return folder_changed;
        }
        match crate::darner_sync::import_file_for(
            &path,
            &mut self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.dlss_mfg,
        ) {
            Ok(changed) => {
                self.darner_settings_mtime = Some(mtime);
                if changed > 0 {
                    // 直接落盘 settings.toml（不反写回 darner-settings.txt 以保留游戏内原文件）。
                    let now = Stored::from_settings(&self.settings);
                    if let Some(sp) = &self.settings_path {
                        let _ = store::save(sp, &now);
                    }
                    self.last_saved = now;
                    self.log_line(format!(
                        "== 已从游戏内 F1/F2/F3 同步 {changed} 项设置（{}）==",
                        path.display()
                    ));
                }
                changed + folder_changed
            }
            Err(_) => folder_changed,
        }
    }

    /// 手动立即从游戏内 F1 配置文件（`settings.ini` + `menu_style.ini`，或旧 `darner-settings.txt`）读取并同步回启动器。
    pub fn sync_from_darner_now(&mut self) {
        if picker::launcher_dir().is_some_and(|r| crate::larp_direct::has_direct_engine(&r)) {
            let Some(data_dir) = self.effective_data_dir() else {
                self.notice = Some("未找到数据目录。".to_string());
                return;
            };
            let ini = crate::larp_direct::settings_ini_path(&data_dir);
            let style = crate::larp_direct::menu_style_ini_path(&data_dir);
            if !ini.is_file() && !style.is_file() {
                self.notice = Some(format!(
                    "尚未找到 {}（请先启动游戏或在 F1 菜单保存一次）。",
                    ini.display()
                ));
                return;
            }
            let changed = crate::larp_direct::pull_from_larp_ini(&data_dir, &mut self.settings.options);
            self.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&data_dir);
            let now = Stored::from_settings(&self.settings);
            if let Some(sp) = &self.settings_path {
                let _ = store::save(sp, &now);
            }
            self.last_saved = now;
            self.notice = Some(if changed {
                format!("已从游戏内 F1（{}）同步最新设置！", ini.display())
            } else {
                "启动器与游戏内 F1 设置已经完全一致。".to_string()
            });
            return;
        }
        let folder_changed = if let Some(fp) = crate::folders_sync::file()
            && fp.is_file()
        {
            self.folders_mtime = crate::folders_sync::file_mtime(&fp);
            self.import_folders_from_file(&fp)
        } else {
            false
        };
        let Some(path) = self.darner_settings_path() else {
            self.notice = Some("未找到启动器目录。".to_string());
            return;
        };
        if !path.is_file() {
            if folder_changed {
                let now = Stored::from_settings(&self.settings);
                if let Some(sp) = &self.settings_path {
                    let _ = store::save(sp, &now);
                }
                self.last_saved = now;
                self.notice = Some("已从游戏内 F1 工具页同步数据/缓存目录！".to_string());
                return;
            }
            self.notice = Some(format!("尚未找到 {}（请先启动游戏或在 F1 菜单保存一次）。", path.display()));
            return;
        }
        match crate::darner_sync::import_file_for(
            &path,
            &mut self.settings.options,
            self.settings.dlss_upscaling,
            self.settings.dlss_framegen,
            self.settings.dlss_mfg,
        ) {
            Ok(changed) => {
                let total = changed + usize::from(folder_changed);
                self.darner_settings_mtime = crate::darner_sync::file_mtime(&path);
                let now = Stored::from_settings(&self.settings);
                if let Some(sp) = &self.settings_path {
                    let _ = store::save(sp, &now);
                }
                self.last_saved = now;
                self.notice = Some(if total > 0 {
                    format!("已从游戏内 F1/F2/F3 同步 {total} 项设置！")
                } else {
                    "启动器与游戏内 F1/F2/F3 设置已经完全一致。".to_string()
                });
            }
            Err(error) => self.notice = Some(format!("读取 F1 设置文件失败：{error}")),
        }
    }

    /// 自动查找并打开游戏 / 引擎日志文件夹（优先定位 `%LOCALAPPDATA%\JiangChe VI\logs` 并直接选中最新的 `game-*.log`）。
    pub fn open_game_log_dir(&mut self) {
        let root = picker::launcher_dir();
        let data = self.effective_data_dir();
        let game = self.settings.game_path();
        let local = std::env::var_os("LOCALAPPDATA");
        match crate::detached::find_game_log_dir(
            data.as_deref(),
            root.as_deref(),
            game.as_deref(),
            local.as_deref(),
        ) {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                if let Some(latest) = crate::detached::newest_game_log(&dir) {
                    if !crate::detached::reveal_in_explorer(&latest) {
                        crate::app_update::open_url(&dir.display().to_string());
                    }
                    self.notice = Some(format!("已定位最新游戏日志：{}", latest.display()));
                } else {
                    crate::app_update::open_url(&dir.display().to_string());
                    self.notice = Some(format!("已打开游戏日志文件夹：{}", dir.display()));
                }
            }
            None => {
                self.notice = Some("未找到游戏日志文件夹。".to_string());
            }
        }
    }

    /// 打开持久化启动器日志文件（`%LOCALAPPDATA%\JiangChe VI\launcher\logs\launcher.log`），与游戏日志严格区分。
    pub fn open_launcher_log_dir(&mut self) {
        let root = picker::launcher_dir();
        let local = std::env::var_os("LOCALAPPDATA");
        if let Some(file) = crate::detached::launcher_log_file(local.as_deref()) {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if file.is_file() {
                if !crate::detached::reveal_in_explorer(&file) {
                    if let Some(dir) = file.parent() {
                        crate::app_update::open_url(&dir.display().to_string());
                    }
                }
                self.notice = Some(format!("已定位启动器日志：{}", file.display()));
                return;
            }
        }
        match crate::detached::find_launcher_log_dir(root.as_deref(), local.as_deref()) {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
                self.notice = Some(format!("已打开启动器日志文件夹：{}", dir.display()));
            }
            None => {
                self.notice = Some("未找到启动器日志文件夹（LOCALAPPDATA 未设置）。".to_string());
            }
        }
    }

    /// 按本机 6 项硬件一键套用安全推荐配置（与「画质建议」页共用唯一真相源，绝不互相冲突）；
    /// 保留游戏目录、缓存路径、存档、音乐与窗口偏好不动。
    pub fn apply_recommended_settings(&mut self) {
        let mut opts = crate::options::LaunchOptions::default();
        opts.raytracing = false;
        opts.rt_mode = crate::options::RtMode::Off;
        opts.ambient = true;
        opts.bvh_stub = true;
        opts.auto_flush = true;
        opts.ime_english = true;
        self.settings.options = opts;
        self.settings.jobs = 0;
        self.settings.always_rewarm = false;
        self.settings.skip_process_check = false;
        self.settings.overrides.clear();
        self.apply_hw_recommendation();
    }

    /// 当前是否处于「低配机型画质」模式（47 项内置 Low + 路线A 室内明亮）。
    pub fn is_low_end_playable_active(&self) -> bool {
        self.settings.options.low_end_playable
    }

    /// 独立一键切换「低配机型画质」模式：
    /// - 开启：保留路线A（室内明亮不发黑）+ 游戏 47 项内部画质/视距/小物体剔除 Low + VRS + Series S + 超分性能档 + 2x 插帧 + 不限帧；
    /// - 关闭：恢复按本机硬件自动推荐配置。
    pub fn toggle_low_end_playable(&mut self) {
        if self.is_low_end_playable_active() {
            self.settings.options.low_end_playable = false;
            self.settings.auto_hw_opt = true;
            self.apply_recommended_settings();
            self.save_settings_if_changed();
            self.notice = Some("已关闭「低配机型画质」，恢复按本机硬件推荐配置。".to_string());
            return;
        }
        let opts = &mut self.settings.options;
        opts.low_end_playable = true;
        opts.console = crate::options::Console::SeriesS;
        opts.dlss_mode = crate::options::DlssMode::Performance;
        opts.volumetrics_half_rate = true;
        opts.fps_cap = crate::options::FpsCap::Unlimited;
        opts.texture_detail = if self.vram_bytes > 0 && self.vram_bytes <= 6 * 1024 * 1024 * 1024 {
            crate::options::TextureDetail::Medium
        } else {
            crate::options::TextureDetail::High
        };
        opts.framegen = if self.gpu == crate::host::GpuVendor::Nvidia {
            crate::options::FrameGen::Dlss
        } else {
            crate::options::FrameGen::Fsr3
        };
        self.settings.rt_tier = 0;
        self.settings.full_ray_tracing = false;
        self.settings.auto_hw_opt = false;
        self.save_settings_if_changed();
        self.notice = Some(
            "已开启「低配机型画质」：保留路线A（室内明亮）+ 47 项内置低画质/小物体剔除 + VRS + Series S + 超分性能档 + 2x 插帧（进游戏可按 F9 实时切换人车密度/LOD 提帧档位）！".to_string(),
        );
    }

    /// 恢复全部启动选项与自定义覆盖项为出厂默认（不删游戏目录、存档、缓存路径与音乐设置）。
    pub fn reset_launch_options(&mut self) {
        self.settings.options = crate::options::LaunchOptions::default();
        self.settings.jobs = 0;
        self.settings.always_rewarm = false;
        self.settings.skip_process_check = false;
        self.settings.overrides.clear();
        self.sync_to_darner(false);
        self.notice = Some("已恢复全部启动设置为出厂默认（游戏目录、存档和缓存路径未变动）。".to_string());
    }

    pub(crate) fn log_line(&mut self, line: String) {
        append_launcher_log_file(&line);
        self.log.push_back(line);
        while self.log.len() > LOG_CAPACITY {
            self.log.pop_front();
        }
    }
}

/// 将启动器控制台日志实时持久化到 `%LOCALAPPDATA%\JiangChe VI\launcher\logs\launcher.log`，
/// 启动时自动将上一次日志轮转为 `launcher-prev.log`，保证「打开启动器日志」总能看到真实文件。
fn append_launcher_log_file(line: &str) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};

    static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    let lock = FILE.get_or_init(|| {
        let local = std::env::var_os("LOCALAPPDATA");
        let file = crate::detached::launcher_log_file(local.as_deref()).and_then(|path| {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
                if path.is_file() {
                    let _ = std::fs::rename(&path, dir.join("launcher-prev.log"));
                }
            }
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&path)
                .ok()
        });
        Mutex::new(file)
    });
    if let Ok(mut guard) = lock.lock() {
        if let Some(f) = guard.as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// 判断保存在 `settings.toml` 中的自定义目录（cache_dir / home_dir / save_dir）是否已失效或属于旧版残留空壳：
/// 1) 目录不存在（用户已删除旧版文件夹，绝不能再被 `create_dir_all` 凭空复活）；
/// 2) 指向 WinRAR / 7z / WinZip 临时解压目录（`rar$` / `.rartemp` / `\temp\7z` / `\temp\wz`）；
/// 3) 位于另一个带版本号的旧版整合包目录（如 `JiangChe GTA VI v5.0.x`）内且该旧目录已无启动器主程序（已被删过的残留空壳）。
fn is_stale_or_ghost_user_path(raw: &str, cur_root: Option<&Path>) -> bool {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return false;
    }
    let p = PathBuf::from(trimmed);
    if !p.is_dir() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase().replace('/', "\\");
    if lower.contains("rar$")
        || lower.contains(".rartemp")
        || lower.contains("\\temp\\7z")
        || lower.contains("\\temp\\wz")
    {
        return true;
    }
    let cur_norm = cur_root.map(|r| r.to_string_lossy().to_ascii_lowercase());
    for anc in p.ancestors() {
        let Some(name) = anc.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let nl = name.to_ascii_lowercase();
        let is_versioned_pkg = (nl.starts_with("jiangche gta vi v") || nl.starts_with("anyxboxx"))
            && cur_norm.as_deref() != Some(anc.to_string_lossy().to_ascii_lowercase().as_str());
        if is_versioned_pkg && !anc.join("JiangChe GTA VI.exe").is_file() {
            return true;
        }
    }
    false
}

/// 列出同级目录下按修改时间倒序排列的所有旧版整合包目录（兼容 `JiangCheVI.exe` / `larp.exe` / `victory.exe` / `engine-home`）。
fn sibling_packages(cur_root: &Path) -> Vec<PathBuf> {
    let Some(parent) = cur_root.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut siblings: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() || p == cur_root {
            continue;
        }
        if !p.join("bin").join("victory.exe").is_file()
            && !crate::larp_direct::has_direct_engine(&p)
            && !p.join("engine-home").is_dir()
        {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        siblings.push((mtime, p));
    }
    siblings.sort_by(|a, b| b.0.cmp(&a.0));
    siblings.into_iter().map(|(_, p)| p).collect()
}

/// 同步迁移老存档与 F1 配置文件（`settings.ini` / `menu_style.ini`）：
/// 依次探测 ① 本包旧 `engine-home\data`（覆盖解压场景） ② 同级旧包 `data` 与 `engine-home\data`
/// ③ `%LOCALAPPDATA%\{larp,darner,JiangChe VI,victory}\data`。
fn auto_migrate_saves_and_ini(cur_root: &Path) {
    let target_data = crate::larp_direct::default_user_data_dir()
        .unwrap_or_else(|| cur_root.join("data"));
    let cur_title_dir = target_data.join("7952987A");
    let cur_saves = cur_title_dir.join("saves");
    let cur_settings = cur_title_dir.join("settings.ini");
    let need_saves = !dir_has_real_files(&cur_saves);
    let need_ini = !cur_settings.is_file();
    if !need_saves && !need_ini {
        return;
    }

    let mut data_candidates: Vec<PathBuf> = Vec::new();
    // 0. 旧版整合包目录内残留的 data\7952987A（升级到 v5.0.0 自动迁往系统「文档」）
    data_candidates.push(cur_root.join("data").join("7952987A"));
    // 1. 覆盖解压在本包目录里的旧 engine-home\data
    data_candidates.push(cur_root.join("engine-home").join("data").join("7952987A"));
    // 2. 同级旧版整合包（新版 data 与旧版 engine-home\data）
    for sib in sibling_packages(cur_root) {
        data_candidates.push(sib.join("data").join("7952987A"));
        data_candidates.push(sib.join("engine-home").join("data").join("7952987A"));
    }
    // 3. 系统 %LOCALAPPDATA% 历史默认路径
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let base = PathBuf::from(local);
        for sub in ["larp", "darner", "JiangChe VI", "victory"] {
            data_candidates.push(base.join(sub).join("data").join("7952987A"));
        }
    }

    if need_saves {
        for cand in &data_candidates {
            let src = cand.join("saves");
            if dir_has_real_files(&src) {
                let _ = mirror_tree(&src, &cur_saves, false);
                break;
            }
        }
    }
    if need_ini {
        for cand in &data_candidates {
            let src_ini = cand.join("settings.ini");
            if src_ini.is_file() {
                let _ = std::fs::create_dir_all(&cur_title_dir);
                let _ = std::fs::copy(&src_ini, &cur_settings);
                let src_style = cand.join("menu_style.ini");
                let dst_style = cur_title_dir.join("menu_style.ini");
                if src_style.is_file() && !dst_style.is_file() {
                    let _ = std::fs::copy(&src_style, &dst_style);
                }
                break;
            }
        }
    }
}

/// 后台自动迁移着色器与管线缓存（NTFS 硬链接优先，零额外磁盘占用，删旧目录也不会丢文件）：
/// 依次探测 ① 本包旧 `engine-home\cache` ② 同级旧包 `cache` 与 `engine-home\cache` ③ `%LOCALAPPDATA%\{larp,darner}\cache`。
fn auto_migrate_shader_cache(cur_root: &Path) {
    let cur_cache = cur_root.join("cache");
    if dir_has_real_files(&cur_cache) {
        return;
    }
    let mut cache_candidates: Vec<PathBuf> = Vec::new();
    cache_candidates.push(cur_root.join("engine-home").join("cache"));
    for sib in sibling_packages(cur_root) {
        cache_candidates.push(sib.join("cache"));
        cache_candidates.push(sib.join("engine-home").join("cache"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let base = PathBuf::from(local);
        cache_candidates.push(base.join("larp").join("cache"));
        cache_candidates.push(base.join("darner").join("cache"));
    }
    for src in &cache_candidates {
        if dir_has_real_files(src) {
            let _ = mirror_tree(src, &cur_cache, true);
            break;
        }
    }
}

/// 递归判断目录下是否至少存在一个真实非空文件（避免把空的 `shaders\` / `saves\` 占位子目录误判为「已有数据」而跳过迁移）。
fn dir_has_real_files(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() && entry.metadata().is_ok_and(|m| m.len() > 0) {
                return true;
            }
        }
    }
    false
}

fn mirror_tree(src: &Path, dst: &Path, prefer_hardlink: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&from) else {
            continue;
        };
        for entry in rd.flatten() {
            let sp = entry.path();
            let dp = to.join(entry.file_name());
            if sp.is_dir() {
                let _ = std::fs::create_dir_all(&dp);
                stack.push((sp, dp));
            } else if !dp.exists() {
                if prefer_hardlink {
                    let _ = std::fs::hard_link(&sp, &dp).or_else(|_| std::fs::copy(&sp, &dp).map(drop));
                } else {
                    let _ = std::fs::copy(&sp, &dp);
                }
            }
        }
    }
    Ok(())
}

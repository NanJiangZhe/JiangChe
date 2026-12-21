//! The launch side of the window state: the outcome card of the last job, cancelling a job, the
//! log as text for "Copy log", the events of the running job, and the command line (`--page`,
//! `--victory-exe`, `--preview-launch`).

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use crate::app::{App, Tab};
use crate::job::Event;
use crate::pipelines::{self, Ledger};

/// The outcome of the last job, shown as a card on the Home and Play pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    Success(String),
    Error(String),
}

impl Banner {
    /// The card for a job that ended with `code`.
    pub fn of_exit(code: i32, message: &str) -> Banner {
        if code == 0 {
            Banner::Success(message.to_string())
        } else {
            Banner::Error(message.to_string())
        }
    }
}

/// What the command line asks for: the first page, a prebuilt `victory.exe`, and the launch screen
/// preview.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Args {
    pub page: Option<Tab>,
    pub victory_exe: Option<PathBuf>,
    pub preview_launch: bool,
    /// `--launch`：窗口出来一秒后直接按「启动游戏」（自动化 / 远程启动用）。
    pub auto_launch: bool,
}

/// The page named on the command line (`home`, `setup`, `folder`, `shaders`, `play`).
pub fn tab_named(name: &str) -> Option<Tab> {
    match name.to_ascii_lowercase().as_str() {
        "home" => Some(Tab::Home),
        "advice" | "quality" => Some(Tab::Advice),
        "setup" => Some(Tab::Setup),
        "folder" | "files" | "game-folder" => Some(Tab::Files),
        "saves" | "save" => Some(Tab::Saves),
        "shaders" => Some(Tab::Shaders),
        "play" => Some(Tab::Play),
        "mods" | "cheats" | "trainer" => Some(Tab::Mods),
        "coop" | "online" | "multiplayer" => Some(Tab::Coop),
        _ => None,
    }
}

fn non_empty_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

/// Reads `--page <name>`, `--victory-exe <path>` (or `--victory-exe=<path>`), and
/// `--preview-launch`; anything else is ignored. The preview is only honoured by debug builds
/// (see `App::apply_args`).
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Args {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--victory-exe=") {
            out.victory_exe = non_empty_path(value);
            continue;
        }
        match arg.as_str() {
            "--page" => out.page = args.next().as_deref().and_then(tab_named),
            "--victory-exe" => {
                out.victory_exe = args.next().as_deref().and_then(non_empty_path);
            }
            "--preview-launch" => out.preview_launch = true,
            "--launch" => out.auto_launch = true,
            _ => {}
        }
    }
    out
}

impl App {
    /// Seconds since the window opened (the clock of the launch screen).
    pub fn now_secs(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// Applies the command line: the first page, a prebuilt `victory.exe`, and the preview in
    /// debug builds.
    pub fn apply_args(&mut self, args: Args) {
        if let Some(page) = args.page {
            self.tab = page;
            self.shown_tab = page;
            self.settings_open = false;
        }
        if let Some(exe) = args.victory_exe {
            self.victory_exe = Some(exe);
            self.refresh_setup();
        }
        self.preview_launch = cfg!(debug_assertions) && args.preview_launch;
        self.auto_launch |= args.auto_launch;
        if self.auto_launch || self.preview_launch {
            self.splash.skip_startup();
        }
    }

    /// Asks the running job to stop; the job thread kills its command and reports `Cancelled`.
    pub fn cancel_job(&mut self) {
        if let Some(running) = &mut self.running {
            running.cancel.store(true, Ordering::Relaxed);
            // 取消就把键鼠映射与电台字幕进程也收掉：这一次不玩了。
            running.mnk.stop();
            running.subtitles.stop();
            self.log_line("== 已请求取消 ==".to_string());
        }
        self.preview_launch = false;
    }

    /// 启动画面上「跳过预热」：只停掉预热那一步，接着进游戏。
    ///
    /// 预热的用处是让第一次见到的管线提前编译好，做不完的进游戏后引擎会按需编译（代价是那一
    /// 瞬间顿一下）。所以玩家不想等就该能直接进，而且这一步的账照样记上，下次启动不会重来。
    pub fn skip_warm(&mut self) {
        if let Some(running) = &self.running
            && self.step.as_deref().is_some_and(crate::launch::is_warm_step)
        {
            running.skip_warm.store(true, Ordering::Relaxed);
            self.log_line("== 跳过预热，直接进游戏 ==".to_string());
        }
    }

    /// 现在能不能点「跳过预热」：正在预翻译着色器或预热管线那一步。
    pub fn can_skip_warm(&self) -> bool {
        self.running.is_some()
            && self.step.as_deref().is_some_and(crate::launch::is_warm_step)
    }

    /// The whole log as text, for the clipboard.
    pub fn log_text(&self) -> String {
        self.log.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

impl App {
    /// Takes the events of the running job: its lines, its steps and how it ended.
    pub(crate) fn poll_job(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        let shaders_only = running.shaders_only;
        // 单帧最多消费 256 条日志事件，防止预编译日志洪峰卡死 UI 线程。
        let events: Vec<Event> = running.events.try_iter().take(256).collect();
        let mut outcome = None;
        let mut detached_started = false;
        for event in events {
            match &event {
                Event::Finished(code) => {
                    // 收工时按账本上的真实条数说话：预热一条都没做出来，就不能报「完成」。
                    let device = self.summary.device.clone();
                    let ledger = self
                        .cache_dir
                        .as_deref()
                        .and_then(|dir| pipelines::read_for(dir, device.as_deref()));
                    self.pipelines = ledger;
                    self.pipelines_checked_at = self.now_secs();
                    // Windows 10 的 D3D12 缺 Shader Model 6.6，引擎会以退出代码 3 拒绝启动；
                    // 这种失败要直接说清，别让人以为是包坏了。
                    let old_system = self
                        .log
                        .iter()
                        .rev()
                        .take(40)
                        .any(|line| line.contains("Shader Model 6.6"));
                    // 源码树标记拦住了数据目录（解压时混进来的 .victory-root）。启动器会先挪走，
                    // 万一没挪成（被占用/在上一级目录），这里至少要说清是什么。
                    let stray_marker = self
                        .log
                        .iter()
                        .rev()
                        .take(40)
                        .any(|line| line.contains("inside the VIctory source tree"));
                    let shader_count = self
                        .cache_dir
                        .as_deref()
                        .map(|dir| pipelines::count_translated_shaders(dir, 100_000))
                        .unwrap_or(0);
                    self.translated_shaders = shader_count;
                    let message = finish_message(
                        *code,
                        shaders_only,
                        ledger,
                        shader_count,
                        old_system,
                        stray_marker,
                    );
                    self.banner = Some(Banner::of_exit(*code, &message));
                    outcome = Some(message);
                }
                Event::Failed(error) => {
                    let message = format!("运行失败：{error}");
                    self.banner = Some(Banner::Error(message.clone()));
                    outcome = Some(message);
                }
                Event::Cancelled => outcome = Some("已取消启动。".to_string()),
                Event::Detached { pid, log } => {
                    // 游戏起来了：玩家要听游戏的声音，音乐先停。
                    self.music.pause_for_game();
                    // 记住这个进程：游戏退出后要在窗口里说一声（`poll_game_exit`）。
                    self.game_pid = Some(*pid);
                    self.game_started_at = Some(std::time::Instant::now());
                    self.game_checked_at = self.now_secs();
                    self.last_session_report = None;
                    self.diag_view_live = true;
                    self.session_monitor = Some(crate::telemetry::SessionMonitor::start(
                        *pid,
                        Some(log.clone()),
                    ));
                    detached_started = true;
                    outcome = Some(format!(
                        "游戏引擎正在运行（进程 {pid}）。日志：{}",
                        log.display()
                    ));
                    // 勾选了「启动后最小化」时只缩到任务栏而不关闭，游戏退出后自动恢复。
                    self.close_requested =
                        !self.settings.keep_open_after_launch && !self.settings.minimize_on_launch;
                }
                Event::Started(_) | Event::Line(_) => {}
            }
            self.record(event);
        }
        if let Some(message) = outcome {
            if let Some(mut finished_running) = self.running.take() {
                if detached_started {
                    // 游戏已独立拉起：把电台字幕进程与 DLSS 5 临时文件句柄移交给 App 托管，
                    // 绝不能在 self.running 释放时提前杀掉 bridge.py 或删掉 ReShade.ini！
                    if self.close_requested {
                        finished_running.subtitles.detach();
                        finished_running.dlss5.detach();
                    } else {
                        self.active_subtitles = Some(finished_running.subtitles);
                        self.active_dlss5 = Some(finished_running.dlss5);
                    }
                }
            }
            self.step = None;
            // 任务结束清空残留进度，避免完成后底部进度条仍定格在上一个阶段的百分比。
            self.summary.last_progress = None;
            // 预热跑过之后账本变了：下次问引擎要重新问（不然还拿着旧数字）。
            self.engine = None;
            self.engine_key = None;
            self.notice = Some(message);
        }
    }

    fn record(&mut self, event: Event) {
        let now = self.now_secs();
        let line = match event {
            Event::Started(label) => {
                let display_label = match label.as_str() {
                    "Building VIctory" => "正在准备引擎",
                    "Translating shaders" => "正在预翻译着色器",
                    "Warming the shader cache" => "正在预热着色器管线",
                    "Preloading shaders" => "正在预加载着色器",
                    "Cleaning the RAM" => "正在清理内存",
                    "Running the game" => "正在启动游戏",
                    other => other,
                };
                let line = format!("== {display_label} ==");
                self.tracker.step(&label, now);
                self.step = Some(label);
                line
            }
            Event::Line(line) => {
                self.summary = self.summary.with_line(&line);
                if let Some(progress) = crate::progress::parse_progress(&line) {
                    self.tracker.observe(&progress, now);
                }
                line
            }
            Event::Cancelled => "== 已取消 ==".to_string(),
            // 预热那一步退出 0 时写「预热完成」，别写成「已结束」——玩家会以为游戏退出了。
            Event::Finished(code) => match self.step.as_deref() {
                Some("Translating shaders")
                | Some("Warming the shader cache")
                | Some("Preloading shaders")
                    if code == 0 =>
                {
                    "== 着色器预热完成 ==".to_string()
                }
                Some("Translating shaders")
                | Some("Warming the shader cache")
                | Some("Preloading shaders") => {
                    format!("== 预热结束，退出代码 {code}（不影响进游戏）==")
                }
                _ => format!("== 已结束，退出代码 {code} =="),
            },
            Event::Failed(error) => format!("!! {error}"),
            Event::Detached { pid, log } => format!(
                "== 游戏引擎正在运行（进程 {pid}），日志：{} ==",
                log.display()
            ),
        };
        self.log_line(line);
    }
}

fn finish_message(
    code: i32,
    shaders_only: bool,
    ledger: Option<Ledger>,
    shader_count: u64,
    old_system: bool,
    stray_marker: bool,
) -> String {
    if stray_marker {
        return "包里多了一个 .victory-root 文件（引擎的源码树标记），它会让引擎拒绝写存档，\
                游戏一启动就退出。删掉包里这个隐藏文件再试；新版启动器会自动帮你改名。"
            .to_string();
    }
    if old_system {
        return "这台电脑的 Direct3D 12 跑不了这个引擎：它需要 Shader Model 6.6。\
                Windows 11 自带；Windows 10 需要两件事——内部版本 2004（19041）以上，\
                以及包里 bin\\D3D12\\D3D12Core.dll 这个运行时。\
                确认文件在、系统够新还报这条，就升级到 Windows 11。"
            .to_string();
    }
    match (code, shaders_only) {
        (0, true) => match ledger {
            Some(ledger) if !ledger.is_empty() => format!(
                "着色器预热完成：缓存中已有 {} 份预翻译着色器、{} 条管线（放弃 {} 条），并已同步写入 host-pipelines.bin。",
                shader_count, ledger.made, ledger.failed
            ),
            _ if shader_count > 0 => format!(
                "着色器预翻译完成：已缓存 {} 份主机着色器（首次进游戏将大幅减少翻译卡顿；玩过一局后再点预热，还会自动生成 host-pipelines.bin 管线库）。",
                shader_count
            ),
            _ => "预热跑完了，但未检测到生成的着色器或管线缓存。请确认游戏目录包含 shaders.rpf，或先进游戏玩一局后再试。"
                .to_string(),
        },
        (0, false) => "游戏引擎已正常退出。".to_string(),
        // 0xC0000006 = STATUS_IN_PAGE_ERROR：磁盘读取失败、游戏本体文件损坏/残缺或解压不完整。
        (-1073741818, _) => "游戏本体文件读取失败（0xC0000006 / STATUS_IN_PAGE_ERROR）：\
                通常是 GTA VI 游戏本体（如 packs.rpf 等大文件）下载/解压不完整、文件损坏或硬盘坏道。\
                请核对游戏目录文件大小并重新拷贝/解压完整的游戏本体后再试。"
            .to_string(),
        // 0xc000012d = STATUS_COMMITMENT_LIMIT：提交内存（物理内存 + 页面文件）用尽。
        // 常见于页面文件被关掉/设得太小，而这款引擎一次要提交好几个 GB（4K 的渲染目标堆
        // 就是 8 GB 一次提交）。玩家那边常伴一张「WerFault.exe 无法正常启动(0xc000012d)」，
        // 连错误报告程序都起不来——看着像程序坏了，其实是虚拟内存不够。
        (-1073741523, _) => "系统的提交内存用尽（0xc000012d）：物理内存 + 页面文件不够这一次提交。\
                多半是页面文件被关掉或设得太小：设置 → 系统 → 系统信息 → 高级系统设置 → \
                性能「设置」→ 高级 → 虚拟内存「更改」，选「系统管理的大小」，重启再试。\
                临时办法：把分辨率降到 1920×1080、关掉光追，或少开几个浏览器标签。"
            .to_string(),
        // 0x887A0005 = DXGI_ERROR_DEVICE_REMOVED：显存打满后驱动/Windows 重置了显卡。
        // 4070 Ti 12 GB 开插帧、纹理 90% 时实测 11.8 / 12.0 GB，随后就是这个码。
        (-2005270523, _) => "显卡设备被移除（0x887A0005）：显存被打满，Windows 重置了显卡。\
                把纹理档降到「均衡」（开插帧时启动器会自动压到 80% 以内），帧生成用 2x、\
                分辨率 1920×1080；8 GB 的卡别开 3x / 4x。改完还出现就把纹理选「省显存」。"
            .to_string(),
        // 0x8007000E = E_OUTOFMEMORY：系统的提交内存（物理 + 页面文件）用尽，常见于 16 GB 机器
        // 跑 8 GB 卡：显存溢出到共享内存要占提交，进世界后进程会到 20 GB 以上。
        (-2147024882, _) => "内存不足（0x8007000E）：物理内存 + 页面文件被用尽。\
                16 GB 内存的机器请把虚拟内存改成 16384–32768 MB（或「系统管理的大小」）并重启，\
                启动前关掉浏览器等后台；同时把纹理降到「均衡」、分辨率 1920×1080。"
            .to_string(),
        // 0x80000003 = STATUS_BREAKPOINT（标题断言中断）：常见于内核反作弊/第三方帧率覆盖层注入冲突，
        // 或极少数显卡驱动/插帧档位下的 D3D12 管线异常。
        (-2147483645, _) => "游戏进程在启动时触发标题断言中断（0x80000003）。常见排查步骤：\
                ① 彻底退出第三方帧率监控/录屏覆盖层（如游戏加加、微星小飞机/RTSS、WeGame/GeForce 覆盖层）；\
                ② 若电脑装过完美世界/ACE/Vanguard 等内核反作弊，请重启电脑后再启动；\
                ③ 若开启了 3x/4x 帧生成，可先切回 2x 或关闭插帧测试。\
                仍无法进入请点「复制日志」，把最后几行发出来。"
            .to_string(),
        (code, _) => format!("游戏引擎已停止，退出代码 {code}。请查看日志。"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Args {
        parse_args(list.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn the_command_line_names_the_first_page() {
        assert_eq!(args(&["--page", "shaders"]).page, Some(Tab::Shaders));
        assert_eq!(args(&["--page", "Folder"]).page, Some(Tab::Files));
        assert_eq!(args(&["--page", "nowhere"]).page, None);
        assert_eq!(args(&["--page"]).page, None);
        assert_eq!(args(&[]), Args::default());
    }

    #[test]
    fn the_preview_flag_is_read() {
        let a = args(&["--preview-launch", "--page", "play"]);
        assert!(a.preview_launch);
        assert_eq!(a.page, Some(Tab::Play));
    }

    #[test]
    fn the_victory_exe_flag_reads_separate_and_equals_forms() {
        let separate = args(&[
            "--victory-exe",
            "Z:\\prebuilt\\victory.exe",
            "--page",
            "play",
        ]);
        assert_eq!(
            separate.victory_exe,
            Some(PathBuf::from("Z:\\prebuilt\\victory.exe"))
        );
        assert_eq!(separate.page, Some(Tab::Play));

        let equals = args(&["--victory-exe=\"C:\\out\\victory.exe\""]);
        assert_eq!(
            equals.victory_exe,
            Some(PathBuf::from("C:\\out\\victory.exe"))
        );

        assert_eq!(args(&["--victory-exe"]).victory_exe, None);
        assert_eq!(args(&["--victory-exe", "   "]).victory_exe, None);
        assert_eq!(args(&["--victory-exe="]).victory_exe, None);
    }

    /// Windows 10 上引擎以退出代码 3 拒绝启动，提示必须直说「要 Win11」，
    /// 别让人以为是包坏了。
    #[test]
    fn an_old_system_says_to_upgrade() {
        let message = finish_message(3, false, None, 0, true, false);
        assert!(message.contains("Windows 11"), "{message}");
        assert!(message.contains("Windows 10"), "{message}");
    }

    /// 源码树标记拦住数据目录时，要说清「删掉 .victory-root」，而不是只报退出代码 1。
    #[test]
    fn a_stray_source_marker_is_named() {
        let message = finish_message(1, false, None, 0, false, true);
        assert!(message.contains(".victory-root"), "{message}");
    }

    #[test]
    fn finish_messages_say_what_ended() {
        assert_eq!(finish_message(0, false, None, 0, false, false), "游戏引擎已正常退出。");
        assert!(!finish_message(2, false, None, 0, false, false).contains("Windows 11"));
    }

    /// 0x80000003 是标题自己的断言，光报「退出代码 -2147483645」等于没说：
    /// 提示里必须给出「降到 1080p」「打开 DLSS 超分」这两步能自己动手的处理。
    #[test]
    fn the_titles_own_assertion_comes_with_a_way_out() {
        let message = finish_message(-2147483645, false, None, 0, false, false);
        assert!(message.contains("0x80000003"), "{message}");
        assert!(message.contains("标题断言中断"), "{message}");
        assert!(!message.contains("退出代码 -2147483645"), "不能再只报数字：{message}");
    }

    /// 预热收工时的说法必须跟着账本和预翻译着色器走：做出来了就说清楚多少份/多少条，
    /// 什么都没生成就不能报「完成」。
    #[test]
    fn a_warm_that_made_nothing_does_not_report_completion() {
        let made = Ledger {
            made: 42,
            failed: 3,
        };
        let message = finish_message(0, true, Some(made), 1200, false, false);
        assert!(message.contains("42") && message.contains("3") && message.contains("1200"), "{message}");
        assert!(message.contains("host-pipelines.bin"), "{message}");

        // 首次预热（只有预翻译着色器、还没有 early-pipelines.txt）也要如实汇报缓存数。
        let shaders_only_msg = finish_message(0, true, None, 3200, false, false);
        assert!(shaders_only_msg.contains("3200"), "{shaders_only_msg}");

        for nothing in [None, Some(Ledger::default())] {
            let message = finish_message(0, true, nothing, 0, false, false);
            assert!(message.contains("先进游戏"), "{message}");
            assert!(!message.contains("完成"), "{message}");
        }
    }

    #[test]
    fn a_non_zero_exit_is_an_error_card() {
        assert_eq!(Banner::of_exit(0, "ok"), Banner::Success("ok".into()));
        assert_eq!(Banner::of_exit(3, "bad"), Banner::Error("bad".into()));
    }
}

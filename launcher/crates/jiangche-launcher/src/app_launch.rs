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
    /// `--launch`: click "Play" automatically one second after the window appears (for automation / remote launch).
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
            // Cancel stops the mouse/keyboard mapper and radio subtitles process too: not playing this session.
            running.mnk.stop();
            running.subtitles.stop();
            self.log_line("== Cancellation requested ==".to_string());
        }
        self.preview_launch = false;
    }

    /// "Skip warm" on the launch screen: stops only the warm step and proceeds into the game.
    ///
    /// Warming pre-compiles pipelines seen for the first time; anything left unfinished is compiled
    /// on demand once in-game (at the cost of a brief stutter). Players who don't want to wait can
    /// jump straight in, and progress is still recorded so the next launch won't start over.
    pub fn skip_warm(&mut self) {
        if let Some(running) = &self.running
            && self.step.as_deref().is_some_and(crate::launch::is_warm_step)
        {
            running.skip_warm.store(true, Ordering::Relaxed);
            self.log_line("== Skipping warm-up, launching the game ==".to_string());
        }
    }

    /// Whether "Skip warm" can currently be clicked (translating shaders or warming pipelines).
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
        // Consume at most 256 log events per frame to prevent precompile log bursts from stalling the UI thread.
        let events: Vec<Event> = running.events.try_iter().take(256).collect();
        let mut outcome = None;
        let mut detached_started = false;
        for event in events {
            match &event {
                Event::Finished(code) => {
                    // Report the real ledger counts on completion: if warming produced nothing, don't report "complete".
                    let device = self.summary.device.clone();
                    let ledger = self
                        .cache_dir
                        .as_deref()
                        .and_then(|dir| pipelines::read_for(dir, device.as_deref()));
                    self.pipelines = ledger;
                    self.pipelines_checked_at = self.now_secs();
                    // On Windows 10 without Shader Model 6.6 in D3D12, the engine refuses to start with exit code 3;
                    // explain this clearly instead of letting users assume the package is broken.
                    let old_system = self
                        .log
                        .iter()
                        .rev()
                        .take(40)
                        .any(|line| line.contains("Shader Model 6.6"));
                    // A source-tree marker blocked the data folder (`.victory-root` bundled during extraction).
                    // The launcher moves it away first, but if that failed (locked/parent dir), explain what it is.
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
                    let message = format!("Failed to run: {error}");
                    self.banner = Some(Banner::Error(message.clone()));
                    outcome = Some(message);
                }
                Event::Cancelled => outcome = Some("Launch cancelled.".to_string()),
                Event::Detached { pid, log } => {
                    // The game is running: pause launcher music so the player hears game audio.
                    self.music.pause_for_game();
                    // Remember this PID so we can report when the game exits (`poll_game_exit`).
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
                        "Game engine is running (PID {pid}). Log: {}",
                        log.display()
                    ));
                    // When "Minimize on launch" is checked, minimize to the taskbar instead of closing, then restore on exit.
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
                    // The game launched detached: hand off radio subtitles and DLSS 5 temp-file handles to App
                    // so dropping self.running does not kill bridge.py or delete ReShade.ini prematurely.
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
            // Clear leftover progress when the job ends so the bottom bar doesn't stay stuck on the last stage percentage.
            self.summary.last_progress = None;
            // The ledger changed after warming: re-query the engine next time instead of keeping stale numbers.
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
                    "Building VIctory" => "Preparing engine",
                    "Translating shaders" => "Pre-translating shaders",
                    "Warming the shader cache" => "Warming shader pipelines",
                    "Preloading shaders" => "Preloading shaders",
                    "Cleaning the RAM" => "Cleaning RAM",
                    "Running the game" => "Launching game",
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
            Event::Cancelled => "== Cancelled ==".to_string(),
            // Say "warm-up complete" when a warm step exits 0 instead of "Finished" so users don't think the game exited.
            Event::Finished(code) => match self.step.as_deref() {
                Some("Translating shaders")
                | Some("Warming the shader cache")
                | Some("Preloading shaders")
                    if code == 0 =>
                {
                    "== Shader warm-up complete ==".to_string()
                }
                Some("Translating shaders")
                | Some("Warming the shader cache")
                | Some("Preloading shaders") => {
                    format!("== Warm-up ended with exit code {code} (does not block launching the game) ==")
                }
                _ => format!("== Finished with exit code {code} =="),
            },
            Event::Failed(error) => format!("!! {error}"),
            Event::Detached { pid, log } => format!(
                "== Game engine is running (PID {pid}), log: {} ==",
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
        return "An extra .victory-root file (engine source-tree marker) is in the package folder, which stops the engine \
                from writing save data and causes the game to exit immediately on launch. Remove this hidden file and try again; \
                newer launchers rename it automatically."
            .to_string();
    }
    if old_system {
        return "Direct3D 12 on this PC cannot run this engine: Shader Model 6.6 is required. \
                Windows 11 includes it; Windows 10 needs both build 2004 (19041) or newer \
                and the bundled bin\\D3D12\\D3D12Core.dll runtime. \
                If the file is present and Windows is up to date, upgrade to Windows 11."
            .to_string();
    }
    match (code, shaders_only) {
        (0, true) => match ledger {
            Some(ledger) if !ledger.is_empty() => format!(
                "Shader warm-up complete: {} pre-translated shaders and {} pipelines cached ({} skipped), synced to host-pipelines.bin.",
                shader_count, ledger.made, ledger.failed
            ),
            _ if shader_count > 0 => format!(
                "Shader pre-translation complete: {} host shaders cached (greatly reduces first-run translation stutter; warming again after playing a session will also generate host-pipelines.bin).",
                shader_count
            ),
            _ => "Warm-up finished, but no shader or pipeline cache was detected. Make sure the game folder contains shaders.rpf, or launch the game once and try again."
                .to_string(),
        },
        (0, false) => "Game engine exited normally.".to_string(),
        // 0xC0000006 = STATUS_IN_PAGE_ERROR: disk read failure, corrupted/incomplete game files, or bad extraction.
        (-1073741818, _) => "Failed to read game files (0xC0000006 / STATUS_IN_PAGE_ERROR): \
                this usually means GTA VI game files (such as packs.rpf) are incomplete, corrupted, or on a failing disk. \
                Verify the file sizes in the game folder and re-copy/extract a complete copy before trying again."
            .to_string(),
        // 0xc000012d = STATUS_COMMITMENT_LIMIT: commit charge (physical RAM + page file) exhausted.
        // Often happens when the page file is disabled or too small, as the engine commits several GB at once
        // (an 8 GB render-target heap alone at 4K). Users often see "WerFault.exe could not start (0xc000012d)"
        // alongside it - looks like a broken exe, but it's actually out of virtual memory.
        (-1073741523, _) => "System commit memory exhausted (0xc000012d): physical RAM + page file could not satisfy the allocation. \
                Usually the page file is disabled or too small: Settings -> System -> About -> Advanced system settings -> \
                Performance Settings -> Advanced -> Virtual memory Change -> select System managed size, then reboot. \
                Workaround: lower resolution to 1920x1080, disable ray tracing, or close extra browser tabs."
            .to_string(),
        // 0x887A0005 = DXGI_ERROR_DEVICE_REMOVED: driver/Windows reset the GPU after VRAM filled up.
        // Measured 11.8 / 12.0 GB on a 4070 Ti 12 GB with frame generation and 90% textures right before this code.
        (-2005270523, _) => "GPU device removed (0x887A0005): VRAM ran out and Windows reset the GPU. \
                Lower texture detail to Balanced (auto-capped below 80% with frame generation), use 2x frame generation, \
                and set resolution to 1920x1080; avoid 3x/4x on 8 GB GPUs. If it still happens, switch textures to Low VRAM."
            .to_string(),
        // 0x8007000E = E_OUTOFMEMORY: commit memory exhausted, common on 16 GB RAM PCs with 8 GB GPUs
        // where VRAM spills into shared system memory and the process exceeds 20 GB commit in-world.
        (-2147024882, _) => "Out of memory (0x8007000E): physical RAM + page file exhausted. \
                On 16 GB RAM PCs, set virtual memory to 16384-32768 MB (or System managed size) and reboot, \
                close browsers and background apps before launching, and use Balanced textures at 1920x1080."
            .to_string(),
        // 0x80000003 = STATUS_BREAKPOINT (title assertion break): commonly caused by kernel anti-cheat or
        // third-party FPS overlay injection conflicts, or D3D12 pipeline faults on certain driver/FG settings.
        (-2147483645, _) => "The game hit a title assertion breakpoint on startup (0x80000003). Common fixes: \
                (1) Fully exit third-party FPS/capture overlays (GamePP, MSI Afterburner/RTSS, WeGame/GeForce overlay); \
                (2) If kernel anti-cheat (Perfect World/ACE/Vanguard) is installed, reboot before launching; \
                (3) If 3x/4x frame generation is enabled, test with 2x or frame generation off. \
                If it still fails, click Copy Log and share the last few lines."
            .to_string(),
        (code, _) => format!("Game engine stopped with exit code {code}. Check the log."),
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

    /// On Windows 10 the engine refuses to start with exit code 3; tell users clearly to use Win11
    /// instead of letting them think the package is broken.
    #[test]
    fn an_old_system_says_to_upgrade() {
        let message = finish_message(3, false, None, 0, true, false);
        assert!(message.contains("Windows 11"), "{message}");
        assert!(message.contains("Windows 10"), "{message}");
    }

    /// When a source-tree marker blocks the data dir, explain to delete `.victory-root` instead of just exit code 1.
    #[test]
    fn a_stray_source_marker_is_named() {
        let message = finish_message(1, false, None, 0, false, true);
        assert!(message.contains(".victory-root"), "{message}");
    }

    #[test]
    fn finish_messages_say_what_ended() {
        assert_eq!(finish_message(0, false, None, 0, false, false), "Game engine exited normally.");
        assert!(!finish_message(2, false, None, 0, false, false).contains("Windows 11"));
    }

    /// 0x80000003 is the title's own assertion; reporting only "exit code -2147483645" isn't helpful,
    /// so include actionable troubleshooting steps.
    #[test]
    fn the_titles_own_assertion_comes_with_a_way_out() {
        let message = finish_message(-2147483645, false, None, 0, false, false);
        assert!(message.contains("0x80000003"), "{message}");
        assert!(message.contains("title assertion breakpoint"), "{message}");
        assert!(!message.contains("exit code -2147483645"), "must not report only a bare code: {message}");
    }

    /// Warm-up completion messaging must reflect the ledger and pre-translated shaders: report real counts,
    /// and never say "complete" when nothing was produced.
    #[test]
    fn a_warm_that_made_nothing_does_not_report_completion() {
        let made = Ledger {
            made: 42,
            failed: 3,
        };
        let message = finish_message(0, true, Some(made), 1200, false, false);
        assert!(message.contains("42") && message.contains("3") && message.contains("1200"), "{message}");
        assert!(message.contains("host-pipelines.bin"), "{message}");

        // First warm-up (pre-translated shaders only, no early-pipelines.txt yet) must still report cached count.
        let shaders_only_msg = finish_message(0, true, None, 3200, false, false);
        assert!(shaders_only_msg.contains("3200"), "{shaders_only_msg}");

        for nothing in [None, Some(Ledger::default())] {
            let message = finish_message(0, true, nothing, 0, false, false);
            assert!(message.contains("launch the game once"), "{message}");
            assert!(!message.contains("complete"), "{message}");
        }
    }

    #[test]
    fn a_non_zero_exit_is_an_error_card() {
        assert_eq!(Banner::of_exit(0, "ok"), Banner::Success("ok".into()));
        assert_eq!(Banner::of_exit(3, "bad"), Banner::Error("bad".into()));
    }
}

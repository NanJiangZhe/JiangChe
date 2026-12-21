//! The launch steps, built on the shared pieces of `jiangche_core::run` (the same commands as
//! `anyxboxx run`): build VIctory, warm the shader cache when it is not ready (see `warm_state`),
//! then run the game. The environment is the same for the warm and the game.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use jiangche_core::run::{Env, GAME_EXE, PRECOMPILED_DLLS, RunError, SHADERS, Victory, warm_archives};

use crate::job::Step;
use crate::options::{self, Console};
use crate::pipelines;
use crate::warm_state;

impl Plan {
    /// 用引擎自报的「还要做几条」盖过账本算术。
    ///
    /// 账本口径 `用过 − 做完 − 放弃` 会把**这一版引擎不认得的旧记录**也算成没做，玩家就会
    /// 看到「还有 805 条」永远不动。引擎的 `to_make` 只算它真的会去做的，跟画面表现一致。
    pub fn trust_engine(&mut self, to_make: u64, always: bool) {
        self.engine_left = Some(to_make);
        if let Some(warm) = &mut self.warm {
            let stored = warm.marker.as_deref().and_then(warm_state::read_marker);
            warm.left = to_make;
            // 引擎说一条都不用做（哪怕没有标记、哪怕刚换过引擎），就是真的不用做。
            warm.needed = to_make > 0
                && warm_state::needs_warm(
                    always,
                    stored.as_deref(),
                    &warm.fingerprint,
                    warm.used,
                    to_make,
                );
        }
    }
}

/// 预翻译着色器那一步在窗口里的名字（`larp translate` 第一道：着色器转译）。
pub const SHADERS_LABEL: &str = "Translating shaders";
/// 预热那一步在窗口里的名字（`larp translate --pipelines` 第二道：D3D12 管线预编译）。
pub const WARM_LABEL: &str = "Warming the shader cache";
/// 清内存那一步在窗口里的名字。
pub const CLEAN_LABEL: &str = "Cleaning the RAM";

/// 解析直连引擎可执行文件（支持 `JiangCheVI.exe`、`JiangCheVI-AMD.exe` 及兼容旧名 `larp.exe`）。
fn resolve_direct_larp(plan: &Plan) -> Option<PathBuf> {
    if let Some(exe) = &plan.victory_exe {
        if exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| {
                n.eq_ignore_ascii_case("JiangCheVI-AMD.exe")
                    || n.eq_ignore_ascii_case("JiangCheVI.exe")
                    || n.eq_ignore_ascii_case("larp.exe")
            })
            && exe.is_file()
        {
            return Some(exe.clone());
        }
        for name in ["JiangCheVI.exe", "larp.exe"] {
            let sibling = exe.with_file_name(name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    crate::picker::launcher_dir().and_then(|d| crate::larp_direct::find_larp_exe(&d))
}

/// 构造直连 `bin\larp.exe` 的子进程命令（继承 `plan.env` 并设工作目录为游戏目录）。
fn direct_larp_command(larp_exe: &Path, plan: &Plan) -> std::process::Command {
    let mut cmd = std::process::Command::new(larp_exe);
    cmd.current_dir(&plan.game_dir);
    for (k, v) in &plan.env {
        cmd.env(k, v);
    }
    cmd.env("LARP_SHIM_MANAGED", "1");
    if let Some(cache) = &plan.cache_dir {
        cmd.env("LARP_CACHE_DIR", cache);
    }
    cmd
}

/// Pass the memory limits to the direct `run` command. The launcher also keeps
/// these values in `menu_style.ini`, but the engine does not read that file for
/// its initial budgets.
fn append_direct_budget_args(command: &mut std::process::Command, plan: &Plan) {
    for (argument, key) in [("--stream-budget", "LARP_STREAM_BUDGET")] {
        if let Some(value) = plan
            .env
            .iter()
            .find(|(name, _)| name == key)
            .and_then(|(_, value)| value.to_str())
            .filter(|value| value.parse::<u64>().is_ok_and(|mb| mb > 0))
        {
            command.arg(argument).arg(value);
        }
    }
}

/// 当前步骤是否属于「着色器预热」阶段（支持「跳过预热」按钮与进度刷新）。
pub fn is_warm_step(label: &str) -> bool {
    label == WARM_LABEL || label == SHADERS_LABEL
}

/// What a launch needs, decided by the window.
#[derive(Debug, Clone)]
pub struct Plan {
    pub repo: PathBuf,
    /// Prebuilt `victory.exe` (`--victory-exe`); when set, skips `cargo build` and needs no repo.
    pub victory_exe: Option<PathBuf>,
    pub game_dir: PathBuf,
    pub env: Env,
    /// Worker threads of the warm step; `None` lets VIctory use every core.
    pub jobs: Option<usize>,
    /// The game's log file: when set, the game starts detached and writes its output there.
    pub game_log: Option<PathBuf>,
    /// The shader cache check of this launch; `None` when it could not be made.
    pub warm: Option<WarmState>,
    /// The console model the title sees (Series S for FSR 3 frame generation).
    pub console: Console,
    /// DLSS frame generation through the upstream engine's `play` subcommand:
    /// `(multiplier, dlss_mode)` when on (e.g. `(4, "quality")`), `None` for `run`.
    pub frame_gen: Option<(u32, &'static str)>,
    /// 帧率上限（`play --fps`）：1000 = 不限。
    pub fps: u32,
    /// 着色器缓存目录：预热结束后从这里读账本，把「还剩几条」记进标记。
    pub cache_dir: Option<PathBuf>,
    /// 窗口里的「跳过预热」置位时，预热那一步会被停掉、当成做完了（见 `job::Step::with_skip`）。
    pub skip_warm: Arc<AtomicBool>,
    /// 进游戏前先清一次内存（把闲置页还给系统）。
    pub clean_memory: bool,
    /// 这次启动时账本的现状（用过来算「要不要预热」）。
    pub backlog: pipelines::Backlog,
    /// 解析出来的 victory.exe（问引擎「还要做几条」、以及 build 之后的复查都要它）。
    pub victory_path: Option<PathBuf>,
    /// 引擎自己报的「还要做几条」：`Some` 时它盖过账本算术（账本会多算旧记录）。
    pub engine_left: Option<u64>,
}

/// Whether the shader cache must be warmed before the game, and where the marker goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarmState {
    pub needed: bool,
    pub marker: Option<PathBuf>,
    pub fingerprint: String,
    /// 玩过的局里画过的管线，还有多少条没做（账本上算出来的）。
    pub left: u64,
    /// 账本里「用过」的条数：判断「一局都没玩过」用。
    pub used: u64,
}

fn resolve_victory(plan: &Plan) -> Result<Victory, RunError> {
    match &plan.victory_exe {
        Some(exe) => Victory::prebuilt(exe),
        None => Victory::locate(&plan.repo, false),
    }
}

/// The ordered, deduplicated inputs of `victory warm`: the game folder's own `.rpf` archives,
/// plus `shaders.rpf` (if not already present), `game_scarlett_master.exe` and its two DLLs when
/// `include_precompile` is true.
fn warm_inputs(game_dir: &Path, include_precompile: bool) -> Result<Vec<PathBuf>, RunError> {
    let mut inputs = warm_archives(game_dir)?;
    if include_precompile {
        let shaders = game_dir.join(SHADERS);
        let dlls: Vec<PathBuf> = PRECOMPILED_DLLS.iter().map(|d| game_dir.join(d)).collect();
        for needed in std::iter::once(&shaders).chain(&dlls) {
            if !needed.is_file() {
                return Err(RunError::PrecompileInput(needed.display().to_string()));
            }
        }
        let mut seen: HashSet<String> = inputs
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .collect();
        for path in [shaders, game_dir.join(GAME_EXE)]
            .into_iter()
            .chain(dlls)
        {
            let key = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().to_ascii_lowercase());
            if seen.insert(key) {
                inputs.push(path);
            }
        }
    }
    Ok(inputs)
}

/// The steps of a launch, in order. `warm_first` also includes shaders.rpf, the game executable
/// and its DLLs in the single deduplicated warm step (and its smart-warm marker).
///
/// When VIctory is built first, a warm that looked unneeded is still listed: it checks the
/// fingerprint again once the build is over, because a rebuilt `victory.exe` changes it.
pub fn play_steps(plan: &Plan, warm_first: bool) -> Result<Vec<Step>, RunError> {
    jiangche_core::run::game_exe(&plan.game_dir)?;
    // 直连底层 bin\larp.exe（不再通过 victory.exe 中转）：
    // 环境变量与 larp-switches.ini 已由启动器在拉起前写好，settings.ini 作为唯一真相源由引擎直接读取。
    if let Some(larp_exe) = resolve_direct_larp(plan) {
        let mut steps: Vec<Step> = Vec::new();
        if plan.clean_memory {
            steps.push(clean_step());
        }
        let exe = plan.game_dir.join(jiangche_core::run::GAME_EXE);
        let mut command = direct_larp_command(&larp_exe, plan);
        let console_arg = match plan.console {
            Console::SeriesS => "series-s",
            Console::SeriesX => "series-x",
        };
        command
            .arg("run")
            .arg(&exe)
            .arg("--execute")
            .arg("--console")
            .arg(console_arg);
        append_direct_budget_args(&mut command, plan);
        steps.push(match &plan.game_log {
            Some(log) => Step::detached("Running the game", command, log.clone()),
            None => Step::new("Running the game", command),
        });
        return Ok(steps);
    }

    let victory = resolve_victory(plan)?;
    let build = build_step(&victory);
    let rebuilds = build.is_some();
    let mut steps: Vec<Step> = build.into_iter().collect();
    // larp 引擎在游戏内部异步编译着色器，不走旧 Darner 的离线 `victory shaders` / `victory warm` 子命令。
    let is_larp = victory.exe.with_file_name("JiangCheVI.exe").is_file()
        || victory.exe.with_file_name("JiangCheVI-AMD.exe").is_file()
        || victory.exe.with_file_name("larp.exe").is_file();
    if !is_larp {
        if let Some(warm) = plan.warm.as_ref() {
            if plan
                .cache_dir
                .as_deref()
                .is_some_and(|dir| !pipelines::has_translated_shaders(dir))
            {
                steps.push(shaders_step(&victory, plan));
            }
            let step = warm_step(
                &victory,
                plan,
                warm_first,
                warm.marker.clone(),
                options::WARM_SECONDS_DEFAULT,
            )?;
            if warm.needed {
                steps.push(step);
            } else if rebuilds {
                steps.push(step.with_run_if(stale_after_build(
                    &victory,
                    plan,
                    warm_first,
                    warm.marker.clone(),
                    plan.backlog,
                )?));
            }
        } else if warm_first {
            steps.push(precompile_step(&victory, plan)?);
        }
    }
    if plan.clean_memory {
        steps.push(clean_step());
    }
    let exe = plan.game_dir.join(jiangche_core::run::GAME_EXE);
    let command = victory.game_command_on(
        &exe,
        &plan.game_dir,
        &plan.env,
        plan.console == Console::SeriesS,
        plan.frame_gen,
        plan.fps,
    );
    steps.push(match &plan.game_log {
        Some(log) => Step::detached("Running the game", command, log.clone()),
        None => Step::new("Running the game", command),
    });
    Ok(steps)
}

/// 后台无窗口着色器与管线真实预编译（直连 `bin\JiangCheVI.exe run <game_exe> --execute`）：
/// - 设置 `LARP_PRELOAD=1` + `LARP_PRELOAD_HIDDEN=1` + `LARP_PRELOAD_THREADS=N`；
/// - 真正把转译后的 DXIL 着色器落盘到 `LARP_CACHE_DIR\shaders\`，把编译好的 D3D12 PSO 落盘到 `LARP_CACHE_DIR\pipelines\`；
/// - 每 750ms 输出 `pipelines: X of Y pipelines to make (Z%)` 实时驱动启动器进度条，完成后自动落盘并退出，全程隐藏不弹游戏窗口。
/// （注：此前误调了开发测试命令 `translate --pipelines`，它只在内存里干跑不写缓存也不报进度，导致界面看似空转且缓存目录 0 B。）
pub fn preload_steps(plan: &Plan, all: bool) -> Result<Vec<Step>, RunError> {
    let game_exe = jiangche_core::run::game_exe(&plan.game_dir)?;
    if let Some(larp_exe) = resolve_direct_larp(plan) {
        let logical = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(6);
        let default_jobs = ((logical * 2) / 3).max(2);
        // Intel Arc 的 IGC 编译器自带多线程且有全局编译锁，并发过高会严重锁争用与换页，自动限流至 ≤4 线程。
        let is_intel_gpu = crate::host::enumerate_adapters()
            .ok()
            .and_then(|a| crate::host::main_adapter(&a).map(|m| m.vendor_id == crate::host::VENDOR_INTEL))
            .unwrap_or(false);
        let preload_jobs = match plan.jobs {
            Some(j) => j,
            None if is_intel_gpu => default_jobs.min(4),
            None => default_jobs,
        };

        let mut cmd = direct_larp_command(&larp_exe, plan);
        cmd.arg("run")
            .arg(&game_exe)
            .arg("--execute")
            .env("LARP_NO_MODS", "1")
            .env("LARP_PRELOAD", "1")
            .env("LARP_PRELOAD_HIDDEN", "1")
            .env("LARP_PRELOAD_THREADS", preload_jobs.to_string());
        append_direct_budget_args(&mut cmd, plan);

        let mut step = Step::new(WARM_LABEL, cmd)
            .advisory()
            .with_skip(Arc::clone(&plan.skip_warm));
        if let Some(path) = plan.warm.as_ref().and_then(|w| w.marker.clone()) {
            let inputs = warm_inputs(&plan.game_dir, true).unwrap_or_default();
            let (exe, env) = (larp_exe.clone(), plan.env.clone());
            let cache = plan.cache_dir.clone();
            step = step.with_after(Box::new(move || {
                let current = fingerprint_now(&exe, &env, &inputs);
                let after = cache
                    .as_deref()
                    .and_then(pipelines::backlog)
                    .map_or(0, |b| b.left());
                let _ = warm_state::write_marker(&path, &current, after, 1);
                Ok(())
            }));
        }
        return Ok(vec![step]);
    }

    let victory = resolve_victory(plan)?;
    let mut steps: Vec<Step> = build_step(&victory).into_iter().collect();
    let mut command = victory.preload_command(&plan.game_dir, all, &plan.env);
    // 玩家自己限流时才传 `--jobs`，其余交给引擎的默认（`warm.rs`: 逻辑核数 × 2/3）。
    //
    // 这里曾经无条件下发「核数」满值，想解决「CPU 只跑到 60%」。那是错的：`--jobs` 不是线程数，
    // 是同时跑的 `darner warm` 子进程数，每个子进程都带一整套着色器翻译器。16 GB 的机器上
    // 从 2/3 提到 100% 会把内存顶穿，编译到一半被 OOM 杀掉，玩家看到的就是「编译没跑完／反复重来」。
    // 上游的 2/3 是拿内存峰值换来的经验值，不该为了拉满 CPU 去突破它。
    if let Some(jobs) = plan.jobs {
        command.arg("--jobs").arg(jobs.to_string());
    }
    let label = if all {
        "Preloading shaders"
    } else {
        WARM_LABEL
    };
    let mut step = Step::new(label, command)
        .advisory()
        .with_skip(Arc::clone(&plan.skip_warm));
    if let Some(path) = plan.warm.as_ref().and_then(|w| w.marker.clone()) {
        let inputs = warm_inputs(&plan.game_dir, all)?;
        let (exe, env) = (victory.exe.clone(), plan.env.clone());
        let cache = plan.cache_dir.clone();
        let before = plan.backlog.left();
        step = step.with_after(Box::new(move || {
            let current = fingerprint_now(&exe, &env, &inputs);
            let after = cache
                .as_deref()
                .and_then(pipelines::backlog)
                .map_or(0, |b| b.left());
            let made = before.saturating_sub(after);
            let _ = warm_state::write_marker(&path, &current, after, made);
            Ok(())
        }));
    }
    steps.push(step);
    Ok(steps)
}

/// 兼容旧入口：默认走 `preload_steps(plan, warm_first)`。
pub fn precompile_steps(plan: &Plan, warm_first: bool) -> Result<Vec<Step>, RunError> {
    preload_steps(plan, warm_first)
}

/// `victory shaders <game_dir>`: 多核预翻译游戏目录内的全部着色器到 `<cache>\shaders\`。
/// 建议性步骤，玩家可点「跳过预热」直接进游戏。
fn shaders_step(victory: &Victory, plan: &Plan) -> Step {
    let mut command = victory.shaders_command(&plan.game_dir, &plan.env);
    if let Some(jobs) = plan.jobs {
        command.arg("--jobs").arg(jobs.to_string());
    }
    Step::new(SHADERS_LABEL, command)
        .advisory()
        .with_skip(Arc::clone(&plan.skip_warm))
}

/// 进游戏前清一次内存：修剪各进程的工作集、清待机列表。失败不影响启动。
fn clean_step() -> Step {
    Step::action(
        CLEAN_LABEL,
        Box::new(|| match crate::memory::clean() {
            Ok(outcome) => {
                let mut text = format!("内存：{}", outcome.line());
                // 页面文件太小/关掉这种事，玩家自己不会想到；不在这里说出来，后面就是
                // 一个「应用程序无法正常启动(0xc000012d)」，谁都猜不到是虚拟内存。
                if let Some(warning) = outcome.commit_warning() {
                    text.push_str(&format!("\n{warning}"));
                }
                Ok(Some(text))
            }
            Err(error) => Err(error),
        }),
    )
    .advisory()
}

/// The fingerprint of `exe`, `env` and `archives` as they are now.
fn fingerprint_now(exe: &Path, env: &Env, archives: &[PathBuf]) -> String {
    let identities = warm_state::archive_identities(archives);
    warm_state::fingerprint(&warm_state::build_id(exe), env, &identities)
}

/// The check of a warm listed after a build: needed when the marker no longer matches.
fn stale_after_build(
    victory: &Victory,
    plan: &Plan,
    include_precompile: bool,
    marker: Option<PathBuf>,
    backlog: pipelines::Backlog,
) -> Result<crate::job::RunIf, RunError> {
    let (exe, env) = (victory.exe.clone(), plan.env.clone());
    let inputs = warm_inputs(&plan.game_dir, include_precompile)?;
    Ok(Box::new(move || {
        let stored = marker.as_deref().and_then(warm_state::read_marker);
        warm_state::needs_warm(
            false,
            stored.as_deref(),
            &fingerprint_now(&exe, &env, &inputs),
            backlog.used,
            backlog.left(),
        )
    }))
}

/// The cargo build of VIctory; `None` for a `victory.exe` built beforehand.
fn build_step(victory: &Victory) -> Option<Step> {
    victory
        .build_command()
        .map(|command| Step::new("Building VIctory", command))
}

/// `victory warm --used`: 只做玩过的局里真的画过的管线，带游戏的环境。
///
/// 这一步是**建议性**的：做不完、退非 0 也照进游戏（缺的管线引擎进游戏后按需编译，代价是那一
/// 瞬间顿一下）；玩家可以点「跳过预热」立刻进去。不管成没成功，只要跑过，就把「这一步做过了，
/// 现在还剩几条」记进标记——不记的话下一次启动又会从头再来一遍，也就是「每次进都重新预热」。
fn warm_step(
    victory: &Victory,
    plan: &Plan,
    include_precompile: bool,
    marker: Option<PathBuf>,
    budget: &'static str,
) -> Result<Step, RunError> {
    let inputs = warm_inputs(&plan.game_dir, include_precompile)?;
    let mut command = victory.warm_command(&inputs, &plan.env);
    // 只预热「真的用过」的管线：全部 60671 条在本机实测 12.5 秒/条、8 进程要 26 小时，
    // 不是一个能在启动前等的东西。用过的管线由 `VICTORY_PIPELINE_BOOK=1`（见
    // `session::make_plan`）记进缓存目录，`--used` 读的就是它。
    command.arg("--used");
    // 开启 `DARNER_WARM_SHARED=1`：Darner 在 `warm --used` 编译完后会自动调用 `fill_library()`
    // 写入 `pipelines\host-pipelines.bin`（ID3D12PipelineLibrary），避免 AMD Adrenalin 驱动
    // DXCache 驱逐或跨进程失活导致进游戏重新编译卡顿。用户高级面板手填了则以用户为准。
    if !plan.env.iter().any(|(key, _)| {
        key == options::WARM_SHARED || key == "VICTORY_WARM_SHARED"
    }) {
        command.env(options::WARM_SHARED, "1");
    }
    // 换过引擎或翻译开关（标记里的指纹对不上）：这一轮必须一次做完。分几次做的话，
    // 游戏会在显存已经装满纹理时现编上千条管线，每条都可能 0x8007000E 失败——
    // 2026-11-30 全黑那次就是 1964 条这样死的。宁可多等一次，用长预算。
    let changed = marker
        .as_deref()
        .and_then(warm_state::read_marker)
        .as_deref()
        .and_then(warm_state::parse_marker)
        .zip(plan.warm.as_ref().map(|warm| warm.fingerprint.as_str()))
        .is_some_and(|((of, _, _), now)| of != now);
    let budget = if changed {
        options::WARM_SECONDS_LONG
    } else {
        budget
    };
    // 时间预算：引擎到点收工、写账本、退出 0，下次接着做。用户自己在高级面板里
    // 填了 `VICTORY_WARM_SECONDS` 就按用户的。
    if !plan.env.iter().any(|(key, _)| key == options::WARM_SECONDS) {
        command.env(options::WARM_SECONDS, budget);
    }
    if let Some(jobs) = plan.jobs {
        command.arg("--jobs").arg(jobs.to_string());
    }
    let step = Step::new(WARM_LABEL, command)
        .advisory()
        .with_skip(Arc::clone(&plan.skip_warm));
    Ok(match marker {
        Some(path) => {
            let (exe, env) = (victory.exe.clone(), plan.env.clone());
            let cache = plan.cache_dir.clone();
            // 这次预热开工前还剩多少：收工时用「开工 − 收工」算出这一轮真正做成了几条。
            let before = plan.backlog.left();
            step.with_after(Box::new(move || {
                let current = fingerprint_now(&exe, &env, &inputs);
                // 标记里记的是不是同一版引擎。不是（换过 victory.exe、或标记不在）的话，
                // 「做成多少」用账本算不出来，按「有进展」记——这批本来就要整批重做，
                // 下次启动接着做才对。
                let same_engine = warm_state::read_marker(&path)
                    .as_deref()
                    .and_then(warm_state::parse_marker)
                    .is_some_and(|(of, _, _)| of == current);
                // 收工时「还剩多少」要问引擎，不能信账本：换过引擎（或换过翻译开关）之后，
                // 账本里全是这一版不认的旧记录，`left()` 会算出 0——2026-11-30 换底座那次
                // 就是这样，预热做了 20 条却记成「剩余 0」，下一局只好边玩边编 3400 条。
                let left = crate::pipelines::probe(&exe, &env, std::time::Duration::from_secs(25))
                    .map(|engine| engine.to_make)
                    .or_else(|| {
                        cache
                            .as_deref()
                            .and_then(pipelines::backlog)
                            .map(|backlog| backlog.left())
                    })
                    .unwrap_or(0);
                let made = if same_engine {
                    before.saturating_sub(left)
                } else {
                    warm_state::PROGRESS_MIN
                };
                warm_state::write_marker(&path, &current, left, made)
                    .map_err(|e| format!("could not write {}: {e}", path.display()))
            }))
        }
        None => step,
    })
}

/// `victory warm` on shaders.rpf, the game and its DLLs (fallback when no warm state exists).
fn precompile_step(victory: &Victory, plan: &Plan) -> Result<Step, RunError> {
    let mut command = victory.precompile_command(&plan.game_dir, &plan.env)?;
    command.arg("--used");
    if !plan.env.iter().any(|(key, _)| key == options::WARM_SECONDS) {
        command.env(options::WARM_SECONDS, options::WARM_SECONDS_LONG);
    }
    if let Some(jobs) = plan.jobs {
        command.arg("--jobs").arg(jobs.to_string());
    }
    Ok(Step::new("Preloading shaders", command))
}

/// The check of this launch: the victory.exe identity, the translation switches, and the ledger's
/// backlog (how many used pipelines are still missing).
pub fn warm_check(
    victory_exe: &Path,
    env: &Env,
    game_dir: &Path,
    always: bool,
    include_precompile: bool,
    marker: Option<PathBuf>,
    backlog: pipelines::Backlog,
) -> Option<WarmState> {
    let inputs = warm_inputs(game_dir, include_precompile).ok()?;
    let fingerprint = fingerprint_now(victory_exe, env, &inputs);
    let stored = marker.as_deref().and_then(warm_state::read_marker);
    let needed = warm_state::needs_warm(
        always,
        stored.as_deref(),
        &fingerprint,
        backlog.used,
        backlog.left(),
    );
    Some(WarmState {
        needed,
        marker,
        fingerprint,
        left: backlog.left(),
        used: backlog.used,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::Path;
    use std::process::Command;

    /// The arguments a command receives, for the assertions.
    fn args_of(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn has_victory(repo: &Path) -> bool {
        repo.join("third_party")
            .join("victory")
            .join("Cargo.toml")
            .is_file()
    }

    /// A repository with a VIctory manifest and a game folder holding the files translate needs.
    /// The temp folders are returned so they live as long as the test.
    fn fixture() -> (tempfile::TempDir, tempfile::TempDir, Plan) {
        let repo = tempfile::tempdir().expect("tempdir");
        let victory = repo.path().join("third_party").join("victory");
        std::fs::create_dir_all(&victory).expect("mkdir");
        std::fs::write(victory.join("Cargo.toml"), b"[workspace]\n").expect("write");
        let game = tempfile::tempdir().expect("tempdir");
        for name in [
            "game_scarlett_master.exe",
            "shaders.rpf",
            "XboxBvhBuilder.dll",
            "amd_fidelityfx_upscaler_xbox.dll",
        ] {
            std::fs::write(game.path().join(name), b"x").expect("write");
        }
        let plan = Plan {
            repo: repo.path().to_path_buf(),
            victory_exe: None,
            game_dir: game.path().to_path_buf(),
            game_log: None,
            warm: None,
            env: vec![("VICTORY_LATE_WAIT".to_string(), OsString::from("3"))],
            jobs: Some(4),
            console: Console::SeriesX,
            frame_gen: None,
            fps: 1000,
            cache_dir: None,
            skip_warm: Arc::new(AtomicBool::new(false)),
            clean_memory: false,
            backlog: pipelines::Backlog::default(),
            victory_path: None,
            engine_left: None,
        };
        (repo, game, plan)
    }

    #[test]
    fn play_runs_build_then_game_without_precompile() {
        let (_repo, _game, plan) = fixture();
        let steps = play_steps(&plan, false).expect("steps");
        let labels: Vec<&str> = steps.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["Building VIctory", "Running the game"]);
        let game_args = args_of(&steps[1].command);
        assert_eq!(game_args.first().map(String::as_str), Some("run"));
        assert!(game_args.iter().any(|a| a == "--execute"));
    }

    /// A warm that looked unneeded before the build is listed, and decides once the build is over:
    /// a marker written for another victory.exe makes it run, a marker of this one skips it.
    #[test]
    fn a_warm_after_a_build_checks_the_fingerprint_of_the_new_exe() {
        let (_repo, _game, mut plan) = fixture();
        let marker_dir = tempfile::tempdir().expect("tempdir");
        let marker = marker_dir.path().join("warm-state.txt");
        plan.warm = Some(WarmState {
            needed: false,
            marker: Some(marker.clone()),
            fingerprint: "before the build".to_string(),
            left: 500,
            used: 500,
        });
        plan.backlog = pipelines::Backlog { used: 500, done: 0, failed: 0 };
        let exe = Victory::locate(&plan.repo, false).expect("victory").exe;
        let archives = warm_archives(&plan.game_dir).expect("archives");
        let check = |plan: &Plan| {
            let mut steps = play_steps(plan, false).expect("steps");
            let warm = steps
                .iter_mut()
                .find(|s| s.label == "Warming the shader cache")
                .expect("warm listed after the build");
            (warm.run_if.take().expect("decided after the build"))()
        };
        warm_state::write_marker(&marker, "fingerprint of the old victory.exe", 500, 0).expect("marker");
        assert!(check(&plan));
        warm_state::write_marker(&marker, &fingerprint_now(&exe, &plan.env, &archives), 500, 0)
            .expect("marker");
        assert!(!check(&plan));
    }

    #[test]
    fn precompile_step_passes_the_jobs_limit_after_the_inputs() {
        let (_repo, _game, plan) = fixture();
        let steps = precompile_steps(&plan, false).expect("steps");
        let preload_args = args_of(&steps[1].command);
        assert_eq!(preload_args.first().map(String::as_str), Some("preload"));
        let at = preload_args
            .iter()
            .position(|a| a == "--jobs")
            .expect("--jobs given to preload");
        assert_eq!(preload_args.get(at + 1).map(String::as_str), Some("4"));

        // 完整预编译（同 F1 菜单）：带 `--all` 一次性编译全部管线并入库。
        let all_steps = preload_steps(&plan, true).expect("all steps");
        let all_args = args_of(&all_steps[1].command);
        assert_eq!(all_args.first().map(String::as_str), Some("preload"));
        assert!(all_args.iter().any(|a| a == "--all"), "{all_args:?}");
    }

    /// 玩家没自己限流时不传 `--jobs`：那是 `darner warm` 的子进程数（每个都带一整套翻译器），
    /// 引擎的 2/3 是为内存峰值定的，拉满会把 16 GB 机器顶穿。
    #[test]
    fn no_jobs_limit_leaves_the_engines_two_thirds_alone() {
        let (_repo, _game, mut plan) = fixture();
        plan.jobs = None;
        let steps = precompile_steps(&plan, false).expect("steps");
        let args = args_of(&steps[1].command);
        assert!(
            !args.iter().any(|a| a == "--jobs"),
            "没指定 jobs 时不该覆盖引擎的默认：{args:?}"
        );
    }

    /// 玩家自己限流时才传。
    #[test]
    fn a_jobs_limit_from_the_player_is_passed_through() {
        let (_repo, _game, mut plan) = fixture();
        plan.jobs = Some(6);
        let steps = precompile_steps(&plan, false).expect("steps");
        let args = args_of(&steps[1].command);
        let at = args.iter().position(|a| a == "--jobs").expect("--jobs given");
        assert_eq!(args.get(at + 1).map(String::as_str), Some("6"));
    }

    /// 环境变量里某个键的值（命令行 `env` 设置的）。
    fn env_of(command: &Command, key: &str) -> Option<String> {
        command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new(key))
            .and_then(|(_, value)| value)
            .map(|value| value.to_string_lossy().into_owned())
    }

    /// 预热只做「用过」的管线，并且带时间预算——全部 60671 条在本机实测要 26 小时，
    /// 引擎说「一条都不用做」时，账本算出来的 805 条必须让位——不然玩家会看到永远不动的数字，
    /// 而且每次启动都白跑一遍预热。
    #[test]
    fn the_engine_count_overrides_the_ledger_arithmetic() {
        let (_repo, _game, mut plan) = fixture();
        plan.warm = Some(WarmState {
            needed: true,
            marker: None,
            fingerprint: "f".to_string(),
            left: 805,
            used: 2522,
        });
        plan.trust_engine(0, false);
        let warm = plan.warm.as_ref().expect("warm");
        assert_eq!(warm.left, 0);
        assert!(!warm.needed, "引擎说没有可做的，就不该再跑");
        assert_eq!(plan.engine_left, Some(0));
    }

    /// 不设上限就是又一个「永远预热不完」。「立即预热」给一小时，启动前那次给五分钟。
    #[test]
    fn the_warm_makes_only_used_pipelines_within_a_time_budget() {
        let (_repo, _game, mut plan) = fixture();
        plan.warm = Some(WarmState {
            needed: true,
            marker: None,
            fingerprint: "f".to_string(),
            left: 300,
            used: 300,
        });
        let steps = play_steps(&plan, false).expect("steps");
        let warm = steps
            .iter()
            .find(|s| args_of(&s.command).first().map(String::as_str) == Some("warm"))
            .expect("a warm step before the game");
        let args = args_of(&warm.command);
        assert!(args.iter().any(|a| a == "--used"), "只做用过的管线：{args:?}");
        assert_eq!(
            env_of(&warm.command, options::WARM_SECONDS).as_deref(),
            Some(options::WARM_SECONDS_DEFAULT)
        );

        let steps = precompile_steps(&plan, false).expect("steps");
        let preload = steps
            .iter()
            .find(|s| args_of(&s.command).first().map(String::as_str) == Some("preload"))
            .expect("a preload step");
        assert!(
            env_of(&preload.command, options::WARM_SECONDS).is_none(),
            "「快速预热 / 完整预编译」走 F1 同款 preload，不被五分钟截断"
        );
    }

    #[test]
    fn a_typed_warm_budget_wins_over_the_default() {
        let (_repo, _game, mut plan) = fixture();
        plan.warm = Some(WarmState {
            needed: true,
            marker: None,
            fingerprint: "f".to_string(),
            left: 300,
            used: 300,
        });
        plan.env.push((
            options::WARM_SECONDS.to_string(),
            OsString::from("900"),
        ));
        let steps = play_steps(&plan, false).expect("steps");
        let warm = steps
            .iter()
            .find(|s| args_of(&s.command).first().map(String::as_str) == Some("warm"))
            .expect("a warm step");
        assert_eq!(
            env_of(&warm.command, options::WARM_SECONDS).as_deref(),
            Some("900")
        );
    }

    #[test]
    fn a_missing_game_exe_refuses_the_launch() {
        let (_repo, _game, mut plan) = fixture();
        plan.game_dir = PathBuf::from("Z:/no/such/game/folder");
        assert!(play_steps(&plan, true).is_err());
    }

    #[test]
    fn a_repository_without_victory_is_an_error() {
        let (_repo, _game, mut plan) = fixture();
        let empty = tempfile::tempdir().expect("tempdir");
        plan.repo = empty.path().to_path_buf();
        assert!(!has_victory(&plan.repo));
        assert!(play_steps(&plan, false).is_err());
    }

    #[test]
    fn prebuilt_victory_exe_skips_build_without_requiring_a_repo() {
        let (_repo, _game, mut plan) = fixture();
        let prebuilt_dir = tempfile::tempdir().expect("tempdir");
        let exe = prebuilt_dir.path().join("victory.exe");
        std::fs::write(&exe, b"MZ").expect("write");
        plan.repo = PathBuf::new();
        plan.victory_exe = Some(exe.clone());

        let play = play_steps(&plan, false).expect("play steps");
        let play_labels: Vec<&str> = play.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(play_labels, vec!["Running the game"]);
        assert_eq!(Path::new(play[0].command.get_program()), exe.as_path());

        let warm = precompile_steps(&plan, false).expect("warm steps");
        let warm_labels: Vec<&str> = warm.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(warm_labels, vec!["Warming the shader cache"]);
        assert_eq!(Path::new(warm[0].command.get_program()), exe.as_path());
        assert_eq!(
            args_of(&warm[0].command).first().map(String::as_str),
            Some("preload")
        );
    }

    #[test]
    fn a_missing_prebuilt_victory_exe_refuses_the_launch() {
        let (_repo, _game, mut plan) = fixture();
        plan.victory_exe = Some(PathBuf::from("Z:/no/such/victory.exe"));
        assert!(matches!(
            play_steps(&plan, false),
            Err(RunError::NoVictoryExe(_))
        ));
        assert!(matches!(
            precompile_steps(&plan, false),
            Err(RunError::NoVictoryExe(_))
        ));
    }

    #[test]
    fn warm_first_combines_into_one_deduplicated_warm_and_respects_warm_marker() {
        let (_repo, game, mut plan) = fixture();
        std::fs::write(game.path().join("common.rpf"), b"rpf").expect("write");
        let prebuilt_dir = tempfile::tempdir().expect("tempdir");
        let exe = prebuilt_dir.path().join("victory.exe");
        std::fs::write(&exe, b"MZ").expect("write");
        plan.victory_exe = Some(exe.clone());
        let marker_dir = tempfile::tempdir().expect("tempdir");
        let marker = marker_dir.path().join("warm-state.txt");

        // 1. Turning warm_first on changes the fingerprint relative to archives-only warm.
        let archives_only =
            warm_check(&exe, &plan.env, game.path(), false, false, Some(marker.clone()), pipelines::Backlog { used: 500, done: 0, failed: 0 })
                .expect("archives-only warm check");
        warm_state::write_marker(&marker, &archives_only.fingerprint, 500, 0).expect("write marker");
        let with_binaries =
            warm_check(&exe, &plan.env, game.path(), false, true, Some(marker.clone()), pipelines::Backlog { used: 500, done: 0, failed: 0 })
                .expect("warm_first warm check");
        assert!(
            with_binaries.needed,
            "enabling warm_first after an archives-only warm must warm the binaries once"
        );

        // 2. When warm is needed and warm_first is on: ONE victory warm step.
        plan.warm = Some(with_binaries);
        let mut steps = play_steps(&plan, true).expect("play steps");
        let warm_idx: Vec<usize> = steps
            .iter()
            .enumerate()
            .filter(|(_, s)| args_of(&s.command).first().map(String::as_str) == Some("warm"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            warm_idx.len(),
            1,
            "warm_first must not run two separate victory warm processes"
        );
        // Vice-Tay's `warm` takes no archives (it remakes the pipelines earlier runs noted): the
        // archives and binaries only enter the fingerprint, never the command line.
        let args = args_of(&steps[warm_idx[0]].command);
        assert!(
            !args.iter().any(|a| [".rpf", ".exe", ".dll"].iter().any(|ext| a.ends_with(ext))),
            "Vice-Tay's victory warm refuses file arguments: {args:?}"
        );

        // 3. After the combined warm writes its marker, the next launch skips warm completely.
        //    这一步的 `after` 从缓存目录读账本（这里没有缓存目录，记的就是「不剩」）。
        (steps[warm_idx[0]].after.take().expect("marker writer"))().expect("write marker");
        let after = warm_check(&exe, &plan.env, game.path(), false, true, Some(marker), pipelines::Backlog::default())
            .expect("warm check after marker write");
        assert!(!after.needed, "marker written by warm_first must match warm_check");
        plan.warm = Some(after);
        let steps_warm = play_steps(&plan, true).expect("play steps when already warm");
        assert!(
            !steps_warm
                .iter()
                .any(|s| args_of(&s.command).first().map(String::as_str) == Some("warm")),
            "warm_first must not re-run victory warm on every launch when cache is already warm"
        );
    }
}

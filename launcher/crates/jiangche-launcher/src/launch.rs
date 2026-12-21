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
    /// Override ledger arithmetic with the engine's own remaining pipeline count.
    ///
    /// Ledger math (`used - done - failed`) counts stale records unrecognized by the current engine
    /// version, leaving the UI stuck on phantom pending counts. `to_make` reflects only real work.
    pub fn trust_engine(&mut self, to_make: u64, always: bool) {
        self.engine_left = Some(to_make);
        if let Some(warm) = &mut self.warm {
            let stored = warm.marker.as_deref().and_then(warm_state::read_marker);
            warm.left = to_make;
            // If the engine reports 0 remaining (even with no marker or a new engine), nothing needs warming.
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

/// Display name for the shader pre-translation step (first pass of `larp translate`).
pub const SHADERS_LABEL: &str = "Translating shaders";
/// Display name for the pipeline warm-up step (second pass: D3D12 PSO precompilation).
pub const WARM_LABEL: &str = "Warming the shader cache";
/// Display name for the RAM cleanup step.
pub const CLEAN_LABEL: &str = "Cleaning the RAM";

/// Resolve the direct engine executable (`JiangCheVI.exe`, `JiangCheVI-AMD.exe`, or legacy `larp.exe`).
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

/// Build a subprocess command targeting `bin\larp.exe` directly (inherits `plan.env`, cwd = game dir).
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

/// Whether the current step belongs to shader warm-up (enables "Skip warm" and progress polling).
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
    /// Frame rate cap (`play --fps`): 1000 = unlimited.
    pub fps: u32,
    /// Shader cache folder: read the ledger here after warming and record remaining count in the marker.
    pub cache_dir: Option<PathBuf>,
    /// When "Skip warm" is set, the warm step stops early and is treated as finished (`job::Step::with_skip`).
    pub skip_warm: Arc<AtomicBool>,
    /// Trim idle RAM pages before launching the game.
    pub clean_memory: bool,
    /// Current ledger backlog at launch (used to decide whether warming is needed).
    pub backlog: pipelines::Backlog,
    /// Resolved `victory.exe` path (used to query remaining count and re-check after build).
    pub victory_path: Option<PathBuf>,
    /// Engine-reported remaining count: when `Some`, overrides ledger arithmetic (which overcounts stale entries).
    pub engine_left: Option<u64>,
}

/// Whether the shader cache must be warmed before the game, and where the marker goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarmState {
    pub needed: bool,
    pub marker: Option<PathBuf>,
    pub fingerprint: String,
    /// Drawn pipelines from prior sessions not yet built (computed from ledger).
    pub left: u64,
    /// Total "used" pipeline entries in the ledger (detects whether a session has been played).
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
    // Launch `bin\larp.exe` directly (no `victory.exe` relay):
    // environment variables and `larp-switches.ini` are prepared beforehand; `settings.ini` is the source of truth.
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
    // The larp engine compiles shaders asynchronously in-game; skip legacy Darner offline `shaders` / `warm` commands.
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

/// Headless background shader and pipeline precompilation (invokes `bin\JiangCheVI.exe run <game_exe> --execute`):
/// - sets `LARP_PRELOAD=1`, `LARP_PRELOAD_HIDDEN=1`, and `LARP_PRELOAD_THREADS=N`;
/// - writes translated DXIL shaders to `LARP_CACHE_DIR\shaders\` and compiled D3D12 PSOs to `LARP_CACHE_DIR\pipelines\`;
/// - prints `pipelines: X of Y pipelines to make (Z%)` every 750 ms to drive the progress bar, then exits without showing a game window.
/// (Note: `translate --pipelines` was only an in-memory dry run that wrote no cache and printed no progress.)
pub fn preload_steps(plan: &Plan, all: bool) -> Result<Vec<Step>, RunError> {
    let game_exe = jiangche_core::run::game_exe(&plan.game_dir)?;
    if let Some(larp_exe) = resolve_direct_larp(plan) {
        let logical = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(6);
        let default_jobs = ((logical * 2) / 3).max(2);
        // Intel Arc's IGC compiler is already multi-threaded with a global lock; cap preload workers at <=4 to avoid contention and paging.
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
    // Pass `--jobs` only when the user sets an explicit limit; otherwise keep the engine default (`warm.rs`: 2/3 of logical cores).
    //
    // `--jobs` controls concurrent `darner warm` subprocesses, each hosting a full shader translator.
    // Using 100% of cores on 16 GB RAM PCs exhausts memory and triggers OOM kills mid-compile.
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

/// Legacy entry point: delegates to `preload_steps(plan, warm_first)`.
pub fn precompile_steps(plan: &Plan, warm_first: bool) -> Result<Vec<Step>, RunError> {
    preload_steps(plan, warm_first)
}

/// `victory shaders <game_dir>`: pre-translate all game shaders into `<cache>\shaders\`.
/// Advisory step; players can click "Skip warm" to enter the game immediately.
fn shaders_step(victory: &Victory, plan: &Plan) -> Step {
    let mut command = victory.shaders_command(&plan.game_dir, &plan.env);
    if let Some(jobs) = plan.jobs {
        command.arg("--jobs").arg(jobs.to_string());
    }
    Step::new(SHADERS_LABEL, command)
        .advisory()
        .with_skip(Arc::clone(&plan.skip_warm))
}

/// Clean RAM before launch: trim process working sets and flush the standby list. Failures do not block launch.
fn clean_step() -> Step {
    Step::action(
        CLEAN_LABEL,
        Box::new(|| match crate::memory::clean() {
            Ok(outcome) => {
                let mut text = format!("Memory: {}", outcome.line());
                // Warn about tiny/disabled page files early before the user hits 0xc000012d.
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

/// `victory warm --used`: build only pipelines drawn in prior sessions, using the game's environment.
///
/// This step is **advisory**: even if incomplete or non-zero exit, the game still launches (missing
/// pipelines compile on demand with brief stutters), and players can click "Skip warm". Always
/// write the marker afterward so the next launch does not restart from scratch.
fn warm_step(
    victory: &Victory,
    plan: &Plan,
    include_precompile: bool,
    marker: Option<PathBuf>,
    budget: &'static str,
) -> Result<Step, RunError> {
    let inputs = warm_inputs(&plan.game_dir, include_precompile)?;
    let mut command = victory.warm_command(&inputs, &plan.env);
    // Warm only pipelines actually used (all 60,671 took ~26 h locally at 12.5 s/pipeline across 8 procs).
    // Recorded by `VICTORY_PIPELINE_BOOK=1` (see `session::make_plan`) and consumed by `--used`.
    command.arg("--used");
    // Enable `DARNER_WARM_SHARED=1` so Darner writes `pipelines\host-pipelines.bin` (ID3D12PipelineLibrary),
    // preventing AMD Adrenalin DXCache eviction from forcing recompilation stutters in-game.
    if !plan.env.iter().any(|(key, _)| {
        key == options::WARM_SHARED || key == "VICTORY_WARM_SHARED"
    }) {
        command.env(options::WARM_SHARED, "1");
    }
    // Engine or translation switches changed (marker fingerprint mismatch): use the long budget to
    // finish in one pass rather than compiling thousands of pipelines in-game under VRAM pressure.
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
    // Time budget: engine stops cleanly, writes ledger, exits 0, and resumes next time.
    // User-supplied `VICTORY_WARM_SECONDS` in the advanced panel takes precedence.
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
            // Remaining count before warming, to compute real progress on exit.
            let before = plan.backlog.left();
            step.with_after(Box::new(move || {
                let current = fingerprint_now(&exe, &env, &inputs);
                // If the marker belongs to a different engine build (or is missing), we cannot diff
                // the ledger reliably; mark minimum progress so the next launch continues warming.
                let same_engine = warm_state::read_marker(&path)
                    .as_deref()
                    .and_then(warm_state::parse_marker)
                    .is_some_and(|(of, _, _)| of == current);
                // Query the engine for the true remaining count instead of trusting the ledger
                // (after an engine/switch change, stale ledger lines would falsely report 0 left).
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

        // Full precompile (same as F1 menu): pass `--all` to compile and store all pipelines at once.
        let all_steps = preload_steps(&plan, true).expect("all steps");
        let all_args = args_of(&all_steps[1].command);
        assert_eq!(all_args.first().map(String::as_str), Some("preload"));
        assert!(all_args.iter().any(|a| a == "--all"), "{all_args:?}");
    }

    /// When the user sets no limit, omit `--jobs`: it controls `darner warm` subprocess count, and
    /// the engine's 2/3 default protects 16 GB RAM machines from OOM.
    #[test]
    fn no_jobs_limit_leaves_the_engines_two_thirds_alone() {
        let (_repo, _game, mut plan) = fixture();
        plan.jobs = None;
        let steps = precompile_steps(&plan, false).expect("steps");
        let args = args_of(&steps[1].command);
        assert!(
            !args.iter().any(|a| a == "--jobs"),
            "must not override engine default when jobs is None: {args:?}"
        );
    }

    /// Pass `--jobs` through when explicitly requested by the player.
    #[test]
    fn a_jobs_limit_from_the_player_is_passed_through() {
        let (_repo, _game, mut plan) = fixture();
        plan.jobs = Some(6);
        let steps = precompile_steps(&plan, false).expect("steps");
        let args = args_of(&steps[1].command);
        let at = args.iter().position(|a| a == "--jobs").expect("--jobs given");
        assert_eq!(args.get(at + 1).map(String::as_str), Some("6"));
    }

    /// Value of an environment variable set on the command.
    fn env_of(command: &Command, key: &str) -> Option<String> {
        command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new(key))
            .and_then(|(_, value)| value)
            .map(|value| value.to_string_lossy().into_owned())
    }

    /// Warm only used pipelines with a time budget; when the engine reports 0 remaining, override
    /// stale ledger arithmetic so the player never sees a stuck count or redundant warm-up.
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
        assert!(!warm.needed, "must not run warm when engine reports 0 remaining");
        assert_eq!(plan.engine_left, Some(0));
    }

    /// Without a cap warm-up can stall indefinitely: pre-launch warm uses the 5-minute budget.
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
        assert!(args.iter().any(|a| a == "--used"), "warm only used pipelines: {args:?}");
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
            "preload uses F1-style full pass without the 5-minute cap"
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
        //    Its `after` hook reads the ledger from the cache folder (none here, so 0 remaining).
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

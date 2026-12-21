//! The steps of a launch as reusable pieces: the CLI (`anyxboxx run`) chains them like main's
//! script did, the graphical launcher (`crates/anyxboxx-launcher`) drives them one by one.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{RunArgs, RunError, settings};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
/// The game's two DLLs warmed with its shaders by `--precompile`.
pub const PRECOMPILED_DLLS: [&str; 2] = ["XboxBvhBuilder.dll", "amd_fidelityfx_upscaler_xbox.dll"];
pub const SHADERS: &str = "shaders.rpf";

/// Environment variables given to VIctory, in the order they are set.
pub type Env = Vec<(String, OsString)>;

/// Where VIctory's sources and its built `victory.exe` are. `manifest` is `None` for a
/// `victory.exe` built beforehand (`--victory-exe`): there is nothing to build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Victory {
    pub manifest: Option<PathBuf>,
    pub exe: PathBuf,
    /// Built with the diag profile and the diagnostics feature (`--diag`, `--dred`).
    pub diag: bool,
}

impl Victory {
    /// VIctory in `repo`, release build by default; its target folder is
    /// `third_party\victory\target` unless `CARGO_TARGET_DIR` is set (VIctory is its own workspace).
    pub fn locate(repo: &Path, diag: bool) -> Result<Self, RunError> {
        let victory = repo.join("third_party").join("victory");
        let manifest = victory.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(RunError::NoVictory);
        }
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map_or_else(|| victory.join("target"), PathBuf::from);
        let profile = if diag { "diag" } else { "release" };
        Ok(Victory {
            manifest: Some(manifest),
            exe: target.join(profile).join("victory.exe"),
            diag,
        })
    }

    /// A `victory.exe` built beforehand, used as is: under Proton there is no cargo, so VIctory
    /// is cross-built on the Linux side (`--target x86_64-pc-windows-msvc`) and only run here.
    pub fn prebuilt(exe: &Path) -> Result<Self, RunError> {
        if !exe.is_file() {
            return Err(RunError::NoVictoryExe(exe.display().to_string()));
        }
        Ok(Victory {
            manifest: None,
            exe: exe.to_path_buf(),
            diag: false,
        })
    }

    /// `cargo build` of the release profile (or the diag profile with diagnostics): does nothing
    /// when victory.exe is current. `None` for a prebuilt `victory.exe`.
    pub fn build_command(&self) -> Option<Command> {
        let manifest = self.manifest.as_ref()?;
        let mut command = Command::new("cargo");
        if self.diag {
            command.args(["build", "--profile", "diag", "-p", "victory"]);
            command.args(["--features", "diagnostics"]);
        } else {
            command.args(["build", "--release", "-p", "victory"]);
        }
        command.arg("--manifest-path").arg(manifest);
        Some(command)
    }

    /// `victory warm` with the game's environment (the cache key depends on it). On the Vice-Tay
    /// base `warm` takes no archives: it makes the host pipelines of every pipeline earlier runs
    /// noted, so the driver's cache has them before the game asks. `archives` only enter the warm
    /// fingerprint (`warm_state`), never the command line, which Vice-Tay refuses.
    pub fn warm_command(&self, archives: &[PathBuf], env: &Env) -> Command {
        let _ = archives;
        let mut command = Command::new(&self.exe);
        command.arg("warm");
        command.envs(pairs(env));
        command
    }

    /// `victory shaders <game_dir>`: pre-translates every console shader in the game folder into
    /// `<cache>\shaders` before the first run (so AMD and fresh installs do not stall translating
    /// thousands of shaders in-game, and "Warm now" always does real work even before `early-pipelines.txt`
    /// exists).
    pub fn shaders_command(&self, game_dir: &Path, env: &Env) -> Command {
        let mut command = Command::new(&self.exe);
        command.arg("shaders").arg(game_dir);
        command.envs(pairs(env));
        command
    }

    /// `victory preload <game_dir> [--all]`: the same three-stage command as the in-game F1 menu's
    /// "Precompile Shaders":
    /// 1) pre-translate all shaders in the game directory into `<cache>\shaders\`;
    /// 2) compile pipelines (`all = true` compiles all known pipelines; otherwise only commonly used ones);
    /// 3) pack and write `<cache>\pipelines\host-pipelines.bin` so the game loads them instantly.
    pub fn preload_command(&self, game_dir: &Path, all: bool, env: &Env) -> Command {
        let mut command = Command::new(&self.exe);
        command.arg("preload").arg(game_dir);
        if all {
            command.arg("--all");
        }
        command.envs(pairs(env));
        command
    }

    /// The warm before a first launch (`--precompile`): checks that shaders.rpf, the game and its
    /// two DLLs are there, then runs `victory warm` with the game's environment.
    pub fn precompile_command(&self, game_dir: &Path, env: &Env) -> Result<Command, RunError> {
        let shaders = game_dir.join(SHADERS);
        let dlls: Vec<PathBuf> = PRECOMPILED_DLLS.iter().map(|d| game_dir.join(d)).collect();
        for needed in std::iter::once(&shaders).chain(&dlls) {
            if !needed.is_file() {
                return Err(RunError::PrecompileInput(needed.display().to_string()));
            }
        }
        // Vice-Tay's `warm` reads no files: the inputs are checked so a broken game folder still
        // fails here, as before, and the command is the plain warm.
        let mut command = Command::new(&self.exe);
        command.arg("warm");
        command.envs(pairs(env));
        Ok(command)
    }

    /// `victory run <game> --execute` with the game's environment, `series_s` for the Series S
    /// console profile (FSR 3 frame generation needs it: the title's FidelityFX is made for the
    /// Series S sizes only).
    ///
    /// With `frame_gen` set, the upstream VIctory-NVIDIA engine is driven through its `play`
    /// subcommand instead: DLSS frame generation (with the MFG unlocker) only exists there, and
    /// its `run` subcommand ignores `VICTORY_FRAMEGEN`. `frame_gen` is `(multiplier, dlss_mode)`;
    /// a multiplier above 2 needs the MFG unlocker (`VICTORY_MFG_UNLOCKER=1`), which the caller
    /// adds to `env`.
    ///
    /// The upstream `play` subcommand clears every `VICTORY_*` environment variable it does not
    /// keep (see its `KEPT` list), so on the `play` path every other variable must go through
    /// `--set NAME=VALUE` instead of the environment.
    pub fn game_command(
        &self,
        game_dir: &Path,
        env: &Env,
        series_s: bool,
        frame_gen: Option<(u32, &str)>,
        fps: u32,
    ) -> Command {
        self.game_command_on(&game_dir.join(GAME_EXE), game_dir, env, series_s, frame_gen, fps)
    }

    /// As [`Self::game_command`], with the game's executable named: VIper's modded copy
    /// (`game_scarlett_master.viper`) sits in the same folder and is run the same way.
    pub fn game_command_on(
        &self,
        game_exe: &Path,
        game_dir: &Path,
        env: &Env,
        series_s: bool,
        frame_gen: Option<(u32, &str)>,
        fps: u32,
    ) -> Command {
        // `play` keeps these in the environment; everything else must be `--set`.
        const KEPT: &[&str] = &[
            "VICTORY_HOME",
            "VICTORY_ADAPTER",
            "VICTORY_CONFIG",
            "VICTORY_GAME_DIR",
            "VICTORY_CACHE_DIR",
            "VICTORY_DATA_DIR",
            "VICTORY_STREAMLINE_DIR",
            "VICTORY_FIDELITYFX_DIR",
            "VICTORY_LOG",
            "VICTORY_XMENU_DLL",
            "DARNER_HOME",
            "DARNER_HOME_PICKED",
            "DARNER_ADAPTER",
            "DARNER_CONFIG",
            "DARNER_GAME_DIR",
            "DARNER_CACHE_DIR",
            "DARNER_CACHE_DIR_PICKED",
            "DARNER_DATA_DIR",
            "DARNER_STREAMLINE_DIR",
            "DARNER_FIDELITYFX_DIR",
            "DARNER_LOG",
            "DARNER_XMENU_DLL",
            "DXGI_ADAPTER_EPOCH",
            "D3D12_SYNC_EPOCH",
            "DARNER_UPDATE_CHECK",
        ];
        let mut command = Command::new(&self.exe);
        if let Some((multiplier, dlss_mode)) = frame_gen {
            // Align with the output/internal render path chosen in the launcher so `play` does not
            // hard-code `--res 1440` and clash with the 1080p / 4K tiers or `--set` render-path flags.
            let play_res = if env
                .iter()
                .rev()
                .find(|(k, _)| k == "VICTORY_RENDER_1080P" || k == "DARNER_RENDER_1080P")
                .is_some_and(|(_, v)| v == "1")
            {
                "1080to1440"
            } else if env
                .iter()
                .rev()
                .find(|(k, _)| k == "VICTORY_NATIVE_1440P" || k == "DARNER_NATIVE_1440P")
                .is_some_and(|(_, v)| v == "1")
            {
                "1440"
            } else if env
                .iter()
                .rev()
                .find(|(k, _)| k == "VICTORY_DISPLAY_MODE" || k == "DARNER_DISPLAY_MODE")
                .and_then(|(_, v)| v.to_str())
                .and_then(|s| s.split_once('x'))
                .and_then(|(_, h)| h.parse::<u32>().ok())
                .is_some_and(|h| h >= 2160)
            {
                "4k"
            } else {
                "1440"
            };
            // Upstream engine: `play` is the only path that turns on DLSS frame generation.
            command
                .arg("play")
                .arg(game_exe)
                .arg("--res")
                .arg(play_res)
                .arg("--dlss")
                .arg(dlss_mode)
                .arg("--framegen")
                .arg(multiplier.to_string())
                .arg("--fg-type")
                .arg("dlss")
                // FPS cap: 30 = the title's own cadence, 1000 = uncapped. Only `play` exposes this flag.
                .arg("--fps")
                .arg(fps.to_string());
            if series_s {
                command.arg("--series-s");
            }
            // Kept variables stay in the environment; the rest become `--set` arguments.
            for (key, value) in env {
                if KEPT.contains(&key.as_str()) {
                    command.env(key, value);
                } else {
                    command.arg("--set").arg(format!("{key}={}", value.to_string_lossy()));
                }
            }
        } else {
            command
                .arg("run")
                .arg(game_exe)
                .arg("--execute");
            if series_s {
                command.arg("--console").arg("series-s");
            }
            command.envs(pairs(env));
        }
        command
    }
}

/// The `.rpf` archives directly in `game_dir`, sorted by name (never the folder's other trees).
pub fn warm_archives(game_dir: &Path) -> Result<Vec<PathBuf>, RunError> {
    let entries = std::fs::read_dir(game_dir)
        .map_err(|e| RunError::Spawn(game_dir.display().to_string(), e))?;
    let mut archives: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rpf"))
        })
        .collect();
    if archives.is_empty() {
        return Err(RunError::NoArchive(game_dir.display().to_string()));
    }
    archives.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(archives)
}

/// The game executable of `game_dir`, which must exist.
pub fn game_exe(game_dir: &Path) -> Result<PathBuf, RunError> {
    let exe = game_dir.join(GAME_EXE);
    if exe.exists() {
        Ok(exe)
    } else {
        Err(RunError::NoGame(game_dir.display().to_string()))
    }
}

/// The game's environment, checked like the script (the XG library must exist).
pub fn environment(args: &RunArgs) -> Result<Env, RunError> {
    let mut env = settings::base(args);
    if let Some(dll) = args.xg_dll.as_deref().filter(|p| !p.as_os_str().is_empty()) {
        if !dll.is_file() {
            return Err(RunError::NoXgDll(dll.display().to_string()));
        }
        let absolute =
            std::path::absolute(dll).map_err(|e| RunError::Spawn(dll.display().to_string(), e))?;
        env.extend(settings::xg(&absolute, args.xg_mode.as_str()));
    }
    Ok(env)
}

fn pairs(env: &Env) -> impl Iterator<Item = (&OsStr, &OsStr)> {
    env.iter()
        .map(|(k, v)| (OsStr::new(k.as_str()), v.as_os_str()))
}

/// Waits for the command; a process killed without exit code counts as 1, like PowerShell.
pub fn status(command: &mut Command, name: &str) -> Result<i32, RunError> {
    let status = command
        .status()
        .map_err(|e| RunError::Spawn(name.to_string(), e))?;
    Ok(status.code().unwrap_or(1))
}

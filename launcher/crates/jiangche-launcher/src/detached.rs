//! Starting the game so that it outlives the launcher: a detached process (no console, its own
//! process group), its output written to a log file under `%LOCALAPPDATA%\AnyXboxX\logs` instead
//! of pipes the launcher would have to hold. The launcher then waits briefly and may close.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// `DETACHED_PROCESS`: the child gets no console of its own and does not share the launcher's.
pub const DETACHED_PROCESS: u32 = 0x0000_0008;
/// `CREATE_NEW_PROCESS_GROUP`: a console Ctrl+C of the launcher does not reach the game.
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_NO_WINDOW`: a console child (victory.exe, cargo) opens no window.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long the launcher waits for the game to be running before it lets go of it.
pub const UP_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(200);

/// The creation flags of the detached game: the three constants above, together.
pub fn spawn_flags() -> u32 {
    DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
}

/// `%LOCALAPPDATA%\JiangChe VI\logs`, `None` when LOCALAPPDATA is not set or empty.
pub fn log_dir(local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    local_app_data
        .filter(|v| !v.is_empty())
        .map(|local| PathBuf::from(local).join("JiangChe VI").join("logs"))
}

/// Opens Windows Explorer and selects the given file (`raw_arg` prevents paths with spaces like `JiangChe VI` from breaking `/select,`).
pub fn reveal_in_explorer(file: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", file.display()))
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = file;
        false
    }
}

/// Persistent launcher log directory: `%LOCALAPPDATA%\JiangChe VI\launcher\logs` (separate from game logs).
pub fn launcher_log_dir(local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    local_app_data
        .filter(|v| !v.is_empty())
        .map(|local| PathBuf::from(local).join("JiangChe VI").join("launcher").join("logs"))
}

/// Persistent launcher log file: `%LOCALAPPDATA%\JiangChe VI\launcher\logs\launcher.log`.
pub fn launcher_log_file(local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    launcher_log_dir(local_app_data).map(|d| d.join("launcher.log"))
}

/// Returns the most recent `game-*.log` (or, if `strict_game` is false, any `.log`) modification time inside `dir`.
fn newest_log_mtime(dir: &Path, strict_game: bool) -> Option<std::time::SystemTime> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<std::time::SystemTime> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_log = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("log"));
        if !is_log {
            continue;
        }
        if strict_game {
            let is_game = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().starts_with("game-"));
            if !is_game {
                continue;
            }
        }
        if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
            best = Some(match best {
                Some(prev) if prev >= mtime => prev,
                _ => mtime,
            });
        }
    }
    best
}

/// Picks the candidate directory containing the newest `game-*.log`, else newest `.log`,
/// else first existing directory, else the primary default candidate.
fn pick_best_log_dir(candidates: Vec<PathBuf>, prefer_game_log: bool) -> Option<PathBuf> {
    if prefer_game_log {
        let mut best_game: Option<(std::time::SystemTime, PathBuf)> = None;
        for dir in &candidates {
            if let Some(mtime) = newest_log_mtime(dir, true) {
                if best_game.as_ref().is_none_or(|(prev, _)| mtime > *prev) {
                    best_game = Some((mtime, dir.clone()));
                }
            }
        }
        if let Some((_, dir)) = best_game {
            return Some(dir);
        }
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for dir in &candidates {
        if let Some(mtime) = newest_log_mtime(dir, false) {
            if best.as_ref().is_none_or(|(prev, _)| mtime > *prev) {
                best = Some((mtime, dir.clone()));
            }
        }
    }
    if let Some((_, dir)) = best {
        return Some(dir);
    }
    if let Some(existing) = candidates.iter().find(|d| d.is_dir()) {
        return Some(existing.clone());
    }
    candidates.into_iter().next()
}

/// Returns the most recently modified `game-*.log` (or any `.log`) inside `dir` for quick reveal in Explorer.
pub fn newest_game_log(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best_game: Option<(std::time::SystemTime, PathBuf)> = None;
    let mut best_any: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_log = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("log"));
        if !is_log {
            continue;
        }
        let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        let is_game_log = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().starts_with("game-"));
        if is_game_log {
            if best_game.as_ref().is_none_or(|(prev, _)| mtime > *prev) {
                best_game = Some((mtime, path.clone()));
            }
        }
        if best_any.as_ref().is_none_or(|(prev, _)| mtime > *prev) {
            best_any = Some((mtime, path));
        }
    }
    best_game.or(best_any).map(|(_, p)| p)
}

/// Finds the **game / engine log folder** containing `game-*.log`:
/// prefers `%LOCALAPPDATA%\JiangChe VI\logs` (matching where `session.rs` writes `game-<ts>.log`),
/// with fallbacks for custom `data_dir\7952987A`, legacy `%LOCALAPPDATA%\AnyXboxX\logs`, and `<game_dir>\logs`.
pub fn find_game_log_dir(
    data_dir: Option<&Path>,
    launcher_dir: Option<&Path>,
    game_dir: Option<&Path>,
    local_app_data: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    // 1. Prefer `%LOCALAPPDATA%\JiangChe VI\logs` (where engine stdout `game-*.log` is written).
    if let Some(local) = local_app_data.filter(|v| !v.is_empty()) {
        let base = PathBuf::from(local);
        for dir in [
            base.join("JiangChe VI").join("logs"),
            base.join("AnyXboxX").join("logs"),
            base.join("larp").join("logs"),
        ] {
            if !candidates.contains(&dir) {
                candidates.push(dir);
            }
        }
    }
    // 2. Fallback to the active data directory and bundled crash directory.
    if let Some(data) = data_dir {
        let dir = data.join("7952987A");
        if !candidates.contains(&dir) {
            candidates.push(dir);
        }
    } else if let Some(root) = launcher_dir {
        let dir = root.join("data").join("7952987A");
        if !candidates.contains(&dir) {
            candidates.push(dir);
        }
    }
    if let Some(game) = game_dir {
        let dir = game.join("logs");
        if !candidates.contains(&dir) {
            candidates.push(dir);
        }
    }
    pick_best_log_dir(candidates, true)
}

/// Finds the **launcher log folder** (`%LOCALAPPDATA%\JiangChe VI\launcher\logs`, separate from game logs).
pub fn find_launcher_log_dir(
    launcher_dir: Option<&Path>,
    local_app_data: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(dir) = launcher_log_dir(local_app_data) {
        return Some(dir);
    }
    launcher_dir.map(|root| root.join("logs"))
}

/// `game-<unix seconds>.log` in `dir`: one file per launch.
pub fn game_log_path(dir: &Path, unix_seconds: u64) -> PathBuf {
    dir.join(format!("game-{unix_seconds}.log"))
}

/// Caps historical game logs (keeps the newest 10) so `game-*.log` does not grow unboundedly.
fn prune_old_game_logs(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?;
            if name.starts_with("game-") && name.ends_with(".log") {
                let mtime = e.metadata().ok()?.modified().ok()?;
                Some((mtime, p))
            } else {
                None
            }
        })
        .collect();
    if logs.len() <= keep {
        return;
    }
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old) in logs.into_iter().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// Starts `command` detached, with stdin closed and both output streams written to `log`
/// (created, or truncated, along with its folder).
pub fn spawn_game(mut command: Command, log: &Path) -> io::Result<Child> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
        prune_old_game_logs(dir, 10);
    }
    let file = File::create(log)?;
    let errors = file.try_clone()?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(errors));
    apply_flags(&mut command);
    command.spawn()
}

#[cfg(windows)]
fn apply_flags(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(spawn_flags());
}

#[cfg(not(windows))]
fn apply_flags(_command: &mut Command) {}

/// Waits up to `wait` for the child to be running. `Err` with its exit code when it already
/// ended (the game died at once: the log says why). `Ok` when it is still alive at the end.
pub fn wait_until_up(child: &mut Child, wait: Duration) -> io::Result<Result<(), i32>> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Err(status.code().unwrap_or(1)));
        }
        let elapsed = started.elapsed();
        if elapsed >= wait {
            return Ok(Ok(()));
        }
        std::thread::sleep(POLL.min(wait.saturating_sub(elapsed)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spawn_flags_are_the_three_documented_constants() {
        assert_eq!(spawn_flags(), 0x0000_0008 | 0x0000_0200 | 0x0800_0000);
        assert_eq!(DETACHED_PROCESS, 0x8);
        assert_eq!(CREATE_NEW_PROCESS_GROUP, 0x200);
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
    }

    #[test]
    fn logs_live_under_appdata_jiangche_vi_logs() {
        let dir = log_dir(Some(std::ffi::OsStr::new(r"C:\Users\me\AppData\Local"))).expect("dir");
        assert!(dir.ends_with(Path::new("JiangChe VI").join("logs")));
        assert!(log_dir(None).is_none());
        assert!(log_dir(Some(std::ffi::OsStr::new(""))).is_none());
        let log = game_log_path(&dir, 1_795_654_414);
        assert_eq!(
            log.file_name().and_then(|n| n.to_str()),
            Some("game-1795654414.log")
        );
    }

    #[test]
    fn auto_finder_picks_directory_containing_real_logs() {
        let root = tempfile::tempdir().expect("tempdir");
        let launcher = root.path().join("pkg");
        let local = root.path().join("local");
        // When `%LOCALAPPDATA%\JiangChe VI\logs` has the newest `game-*.log`, prefer it.
        let jc_logs = local.join("JiangChe VI").join("logs");
        std::fs::create_dir_all(&jc_logs).unwrap();
        std::fs::write(jc_logs.join("game-200.log"), "ok").unwrap();
        let found_game = find_game_log_dir(
            None,
            Some(&launcher),
            None,
            Some(local.as_os_str()),
        )
        .expect("game log dir");
        assert_eq!(found_game, jc_logs);
        assert_eq!(
            newest_game_log(&found_game).and_then(|p| p.file_name().map(|n| n.to_os_string())),
            Some(std::ffi::OsString::from("game-200.log"))
        );

        // Launcher logs are strictly separated under `%LOCALAPPDATA%\JiangChe VI\launcher\logs`.
        let found_launcher =
            find_launcher_log_dir(Some(&launcher), Some(local.as_os_str())).expect("launcher dir");
        assert_eq!(
            found_launcher,
            local.join("JiangChe VI").join("launcher").join("logs")
        );
    }

    #[test]
    fn a_child_that_exits_at_once_is_reported_with_its_code() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log = dir.path().join("logs").join("game-test.log");
        let mut command = Command::new(std::env::current_exe().expect("exe"));
        command.arg("--definitely-not-a-test-name-xyz");
        let mut child = spawn_game(command, &log).expect("spawn");
        let outcome = wait_until_up(&mut child, Duration::from_secs(5)).expect("wait");
        assert!(
            outcome.is_err(),
            "an unknown option ends the test binary at once"
        );
        assert!(
            log.is_file(),
            "the log file is created before the child starts"
        );
    }

    #[test]
    fn a_running_child_is_up_after_the_wait() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log = dir.path().join("game.log");
        let mut command = Command::new(std::env::current_exe().expect("exe"));
        command.args(["--ignored", "--exact", "detached::tests::sleeper"]);
        let mut child = spawn_game(command, &log).expect("spawn");
        let outcome = wait_until_up(&mut child, Duration::from_millis(400)).expect("wait");
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(outcome, Ok(()));
    }

    /// Helper of the test above: a test that waits long enough to still be running. Run only by name.
    #[test]
    #[ignore]
    fn sleeper() {
        std::thread::sleep(Duration::from_secs(30));
    }
}

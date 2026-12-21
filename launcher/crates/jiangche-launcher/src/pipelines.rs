//! The engine's own pipeline ledger: which pipelines have actually been built in the GPU driver.
//!
//! Each time `victory warm` builds (or skips) a pipeline, it appends a line to
//! `pipelines\warm-done.txt` or `warm-bad.txt` in the shader cache directory. The compiled pipeline
//! itself goes into the **driver's** shader cache; the engine does not write its own `.bin` back,
//! so these two files are the only real progress the launcher can observe.
//!
//! Each line starts with a device ID (each GPU tracks its own). `count_lines` counts lines across
//! devices to show total recorded entries, regardless of whether each entry can be reused on this
//! machine. For the exact local count, see the engine's own line:
//! `N made before (<device_id>, on <GPU>)`.
//!
//! Previously the launcher only checked for exit code 0, so a stalled warm-up that produced zero
//! pipelines still wrote a completion marker while the game log showed `pipelines=0`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Completed pipelines (the engine's resume ledger).
pub const DONE: &str = "warm-done.txt";
/// Abandoned pipelines (timed out or rejected by driver).
pub const BAD: &str = "warm-bad.txt";
/// Pipelines actually drawn during played sessions (written when `VICTORY_PIPELINE_BOOK=1`).
pub const USED: &str = "early-pipelines.txt";
/// Pipeline subdirectory under the cache folder.
pub const FOLDER: &str = "pipelines";
/// Pre-translated shader subdirectory under the cache folder.
pub const SHADERS_FOLDER: &str = "shaders";
/// Minimum file count considered "shaders pre-translated" (used to decide whether to run `shaders` first on a fresh PC or cleared cache).
pub const SHADERS_READY_MIN: u64 = 500;

/// Built-in first-session pipeline seed (captured from a live full-city run):
/// seeded only when `<cache_dir>\pipelines\drawn-pipelines.txt` or `quad-pipelines.txt` is missing
/// or empty, never overwriting an existing player's ledger. Reduces first-run city traversal stutter.
const SEED_DRAWN_PIPELINES: &[u8] = include_bytes!("../assets/pipeline-seed/drawn-pipelines.txt");
const SEED_QUAD_PIPELINES: &[u8] = include_bytes!("../assets/pipeline-seed/quad-pipelines.txt");

pub fn seed_initial_pipelines(cache_dir: &Path) -> bool {
    let dir = cache_dir.join(FOLDER);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let mut seeded = false;
    for (name, bytes) in [
        ("drawn-pipelines.txt", SEED_DRAWN_PIPELINES),
        ("quad-pipelines.txt", SEED_QUAD_PIPELINES),
    ] {
        let target = dir.join(name);
        let missing_or_empty = std::fs::metadata(&target)
            .map(|m| m.len() == 0)
            .unwrap_or(true);
        if missing_or_empty && std::fs::write(&target, bytes).is_ok() {
            seeded = true;
        }
    }
    seeded
}

/// Count pre-translated shader cache files under `<cache_dir>\shaders` (using `file_type()` to avoid blocking the UI thread with per-file stats).
pub fn count_translated_shaders(cache_dir: &Path, limit: u64) -> u64 {
    let dir = cache_dir.join(SHADERS_FOLDER);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut count = 0u64;
    for entry in entries.flatten() {
        if count >= limit {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if let Ok(sub) = std::fs::read_dir(entry.path()) {
                for item in sub.flatten() {
                    if item.file_type().is_ok_and(|t| t.is_file()) {
                        let name = item.file_name();
                        let name = name.to_string_lossy();
                        if !name.ends_with(".tmp") && name != "translator.txt" {
                            count += 1;
                            if count >= limit {
                                break;
                            }
                        }
                    }
                }
            }
        } else if ft.is_file() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.ends_with(".tmp") && name != "translator.txt" {
                count += 1;
            }
        }
    }
    count
}

/// Whether the cache folder already has enough pre-translated shaders (decides whether to run `victory shaders` first).
pub fn has_translated_shaders(cache_dir: &Path) -> bool {
    count_translated_shaders(cache_dir, SHADERS_READY_MIN) >= SHADERS_READY_MIN
}

/// The two ledger counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ledger {
    /// Pipelines submitted to the driver.
    pub made: u64,
    /// Abandoned pipelines.
    pub failed: u64,
}

impl Ledger {
    /// Zero built pipelines (never warmed, or warm-up produced nothing).
    pub fn is_empty(&self) -> bool {
        self.made == 0
    }
}

/// `<cache_dir>\pipelines`
pub fn folder(cache_dir: &Path) -> PathBuf {
    cache_dir.join(FOLDER)
}

/// Number of non-empty lines in a file; `None` if the file does not exist.
fn count_lines(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().filter(|line| !line.trim().is_empty()).count() as u64)
}

/// Group completed lines by **device** and return the largest group count.
///
/// Each ledger line is `<device_id> <pipeline_id>`; switching GPUs or engine invocation creates
/// a new group. Summing all groups mixes in records from other cards/setups (seen as 1922 in UI
/// vs 1773 reported by engine). The local machine's group is normally the largest.
fn count_made(path: &Path, device: Option<&str>) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut groups: std::collections::BTreeMap<&str, u64> = std::collections::BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let device = line.split_whitespace().next().unwrap_or("");
        *groups.entry(device).or_default() += 1;
    }
    Some(match device {
        // Known local device ID: count only its own group (ledger may contain other GPUs/setups).
        Some(device) => groups.get(device).copied().unwrap_or(0),
        // Unknown yet: take the largest group (usually previous local runs).
        None => groups.values().copied().max().unwrap_or(0),
    })
}

/// How many used pipelines still need to be built into the driver cache.
///
/// This is the **sole** basis for deciding whether to warm on launch. Previously the launcher used
/// an env-var fingerprint that included framegen, resolution, and overlay switches that do not
/// affect pipeline translation, causing unnecessary re-warming whenever players changed a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Backlog {
    /// Pipelines drawn in played sessions (`early-pipelines.txt`).
    pub used: u64,
    /// Those already built under the current translation fingerprint.
    pub done: u64,
    /// Those abandoned by the engine (timeout/driver rejection) - retrying wastes time.
    pub failed: u64,
}

impl Backlog {
    /// Count not yet built and not yet abandoned.
    pub fn left(&self) -> u64 {
        self.used.saturating_sub(self.done).saturating_sub(self.failed)
    }

    /// Nothing left to build (or no pipelines recorded yet).
    pub fn is_empty(&self) -> bool {
        self.left() == 0
    }
}

/// Non-empty trimmed lines; empty set if the file does not exist.
fn lines(path: &Path) -> std::collections::HashSet<String> {
    std::fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Current backlog state; `None` if the pipelines folder does not exist (never warmed).
///
/// "Done" counts only the group for the **current engine version** (fingerprint from the last
/// line of the ledger): after an engine update old groups are stale, and counting them would
/// report 0 remaining and silently skip warm-up.
pub fn backlog(cache_dir: &Path) -> Option<Backlog> {
    let dir = folder(cache_dir);
    if !dir.is_dir() {
        return None;
    }
    let used = lines(&dir.join(USED));
    let bad = std::fs::read_to_string(dir.join(BAD)).unwrap_or_default();
    let failed = bad
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|key| used.contains(*key))
        .count() as u64;
    // Count only the **current engine** group. Each line is `<translation_fp> <pipeline_id>`;
    // updating the engine changes the fingerprint and invalidates older driver records. Taking the
    // largest group was a bug: after swapping victory.exe, the old group stayed bigger and reported
    // 0 remaining, silently skipping warm-up.
    //
    // Current group = fingerprint of the **last line** since the engine appends as it builds.
    let done_text = std::fs::read_to_string(dir.join(DONE)).unwrap_or_default();
    let parsed = done_text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        match (words.next(), words.next()) {
            (Some(of), Some(key)) => Some((of, key)),
            _ => None,
        }
    });
    let current = parsed.clone().last().map(|(of, _)| of).unwrap_or("");
    let done = parsed
        .filter(|(of, key)| *of == current && used.contains(*key))
        .count() as u64;
    Some(Backlog {
        used: used.len() as u64,
        done,
        failed,
    })
}

/// Summary reported by the engine itself: the stats line printed by `victory warm --used --limit 0`.
///
/// ```
/// 83769 pipelines known, 3213 made before (f161fe1364b43245, on NVIDIA GeForce RTX 3070), 30 bad; 0 to make, 1 processes
/// ```
///
/// `to_make` is the true remaining count - subtracting `warm-done.txt` from `early-pipelines.txt`
/// overcounts pipelines this engine version does not recognize (neither in done nor bad), leaving
/// them stuck as "pending" forever.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engine {
    pub known: u64,
    pub made: u64,
    pub bad: u64,
    /// Pipelines this engine version will actually build (recognized, not done, not bad, and in used list).
    pub to_make: u64,
}

/// Ask the engine how many pipelines remain to build: `--limit 0` compiles nothing and takes
/// <2 s on hot cache or ~10 s cold with multi-core naming in Darner.
///
/// Returns `None` on failure (launch error, timeout, unparseable output) so callers fall back to the ledger.
pub fn probe(exe: &Path, env: &[(String, std::ffi::OsString)], timeout: Duration) -> Option<Engine> {
    let mut command = Command::new(exe);
    // Do not pass `--jobs 1`: Darner's `warm --limit 0` hashes names via `known::names`, which takes
    // 40+ s single-threaded and times out; let the engine use default parallelism (~1-11 s).
    command
        .args(["warm", "--used", "--limit", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = crate::noconsole::hide_console(&mut command).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    // Output is only a few KB, but drain on a thread to avoid blocking if the pipe buffer fills.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        use std::io::Read;
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                return None;
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let text = reader.join().ok()?;
    parse_engine(&text)
}

/// Parse the summary line from `warm --limit 0` output.
///
/// Supports both legacy VIctory and Darner formats:
/// - Legacy: `83769 pipelines known, 3213 made before (...), 30 bad; 0 to make, 1 processes`
/// - Darner: `83556 pipelines known, 2152 to warm, named in 11.0 s (3 have no host pipeline here); 0 made before by what is in them (...), 235 the same as another, 0 bad; 0 to make, 8 processes`
///
/// Note: Darner calls `all.truncate(limit)` before printing `to make`, so `--limit 0` prints a
/// truncated `0 to make`; recover the real remaining count as `to_warm - unnamed - made - twins`.
pub fn parse_engine(text: &str) -> Option<Engine> {
    fn number_before(line: &str, marker: &str) -> Option<u64> {
        let at = line.find(marker)?;
        line[..at]
            .split_whitespace()
            .last()?
            .trim_start_matches('(')
            .parse()
            .ok()
    }
    let line = text.lines().find(|line| line.contains("pipelines known"))?;
    let known = number_before(line, " pipelines known")?;
    let made = number_before(line, " made before")?;
    let bad = number_before(line, " bad;")?;
    let raw_to_make = number_before(line, " to make")?;
    let to_make = if let Some(to_warm) = number_before(line, " to warm") {
        let unnamed = number_before(line, " have no host pipeline here").unwrap_or(0);
        let twins = number_before(line, " the same as another").unwrap_or(0);
        raw_to_make.max(
            to_warm
                .saturating_sub(unnamed)
                .saturating_sub(made)
                .saturating_sub(twins),
        )
    } else {
        raw_to_make
    };
    Some(Engine {
        known,
        made,
        bad,
        to_make,
    })
}

/// Read the ledger; `None` if neither ledger file exists (cache never warmed).
pub fn read(cache_dir: &Path) -> Option<Ledger> {
    read_for(cache_dir, None)
}

/// Count pipeline cache files written by larp under `<cache_dir>\pipelines` (uses `file_type()` + dir mtime cache to avoid blocking the UI thread).
fn count_larp_pipeline_files(dir: &Path, limit: u64) -> u64 {
    use std::sync::{Mutex, OnceLock};
    type CacheEntry = (PathBuf, Option<std::time::SystemTime>, Instant, u64);
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    let mtime = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some((ref p, mt, at, n)) = *guard {
            if p == dir && mt == mtime && at.elapsed() < Duration::from_secs(60) {
                return n;
            }
        }
    }
    let mut count = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if count >= limit {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            if count >= limit {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !name.ends_with(".tmp") && !name.ends_with(".txt") && name != "warm-manifest-v1.bin" {
                    count += 1;
                }
            }
        }
    }
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((dir.to_path_buf(), mtime, Instant::now(), count));
    }
    count
}

/// Read the ledger for `device` (the ID reported by the engine); `None` falls back to the largest group.
/// If no Darner ledger files exist, fall back to counting actual larp pipeline files under `pipelines\`.
pub fn read_for(cache_dir: &Path, device: Option<&str>) -> Option<Ledger> {
    let dir = folder(cache_dir);
    let (made, failed) = (
        count_made(&dir.join(DONE), device),
        count_lines(&dir.join(BAD)),
    );
    if made.is_none() && failed.is_none() {
        let larp_files = count_larp_pipeline_files(&dir, 200_000);
        if larp_files > 0 {
            return Some(Ledger {
                made: larp_files,
                failed: 0,
            });
        }
        return None;
    }
    Some(Ledger {
        made: made.unwrap_or(0),
        failed: failed.unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cache_without_a_ledger_says_so() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(read(dir.path()), None);
        // Folder exists without ledger files: still treated as never warmed.
        std::fs::create_dir_all(folder(dir.path())).expect("mkdir");
        assert_eq!(read(dir.path()), None);
    }

    #[test]
    fn the_ledger_counts_its_lines_and_ignores_blanks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(DONE), "dev a\ndev b\n\ndev c\n").expect("write");
        std::fs::write(folder.join(BAD), "dev d hung for 180 s\n").expect("write");
        assert_eq!(
            read(dir.path()),
            Some(Ledger {
                made: 3,
                failed: 1
            })
        );
    }

    /// When the ledger mixes records from other GPUs/setups, count only the local group (e.g. 1922 vs 1773).
    #[test]
    fn records_of_another_device_are_not_counted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        let mut text = String::new();
        for n in 0..3 {
            text.push_str(&format!("olddevice0000001 aaa{n}\n"));
        }
        for n in 0..7 {
            text.push_str(&format!("mydevice00000001 bbb{n}\n"));
        }
        std::fs::write(folder.join(DONE), text).expect("write");
        assert_eq!(read(dir.path()).expect("ledger").made, 7);
    }

    /// With multiple device groups in the ledger, a known device counts only its own group.
    #[test]
    fn a_known_device_counts_only_its_own_group() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        let mut text = String::new();
        for n in 0..5 {
            text.push_str(&format!("aaaaaaaaaaaaaaaa aaa{n}\n"));
        }
        for n in 0..2 {
            text.push_str(&format!("bbbbbbbbbbbbbbbb bbb{n}\n"));
        }
        std::fs::write(folder.join(DONE), text).expect("write");

        assert_eq!(read(dir.path()).expect("ledger").made, 5, "take the largest group when device is unknown");
        assert_eq!(
            read_for(dir.path(), Some("bbbbbbbbbbbbbbbb"))
                .expect("ledger")
                .made,
            2
        );
        assert_eq!(
            read_for(dir.path(), Some("cccccccccccccccc"))
                .expect("ledger")
                .made,
            0,
            "an unseen local device must report 0 instead of borrowing another group"
        );
    }

    /// Remaining count comes strictly from the ledger: used minus done minus failed.
    /// "Done" counts only the **last written group** (current engine version).
    #[test]
    fn the_backlog_counts_the_used_pipelines_not_yet_made() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(
            folder.join(USED),
            "aa\naa\nbb\ncc\ndd\n\nee\n", // duplicates and blank lines are ignored
        )
        .expect("write");
        std::fs::write(
            folder.join(DONE),
            // Old engine group made 4; new engine (last written) made only aa and bb.
            "olddev aa\nolddev bb\nolddev cc\nolddev dd\nnewdev aa\nnewdev bb\n",
        )
        .expect("write");
        std::fs::write(folder.join(BAD), "ee hung for 180 s\nff hung for 180 s\n").expect("write");

        let backlog = backlog(dir.path()).expect("backlog");
        assert_eq!(backlog.used, 5);
        assert_eq!(backlog.done, 2, "count only the last group (current engine)");
        assert_eq!(backlog.failed, 1, "count only failures in the used set");
        assert_eq!(backlog.left(), 2, "cc and dd remain; ee is abandoned");
        assert!(!backlog.is_empty());
    }

    /// Engine's own summary line: `to_make` is the true remaining count.
    #[test]
    fn the_engine_report_is_read_from_the_warm_summary() {
        let text = "INFO host device on the card\n83769 pipelines known, 3213 made before (f161fe1364b43245, on NVIDIA GeForce RTX 3070), 30 bad; 0 to make, 1 processes\n";
        let engine = parse_engine(text).expect("engine");
        assert_eq!(
            engine,
            Engine {
                known: 83769,
                made: 3213,
                bad: 30,
                to_make: 0
            }
        );
        // Ledger overcount case: engine reports 0 remaining.
        assert_eq!(engine.to_make, 0);
        assert!(parse_engine("no summary here").is_none());
    }

    /// Right after switching engines: the new group has 0 entries, so old entries don't count and everything is pending.
    #[test]
    fn a_new_engine_makes_the_whole_used_set_pending_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(USED), "aa\nbb\ncc\n").expect("write");
        // Only old engine records exist.
        std::fs::write(folder.join(DONE), "olddev aa\nolddev bb\nolddev cc\n").expect("write");
        let before = backlog(dir.path()).expect("backlog");
        assert_eq!(before.done, 3, "last line is still the old group (engine unchanged)");

        // New engine appends one line: starts a new group, so remaining items queue again.
        std::fs::write(
            folder.join(DONE),
            "olddev aa\nolddev bb\nolddev cc\nnewdev aa\n",
        )
        .expect("write");
        let after = backlog(dir.path()).expect("backlog");
        assert_eq!(after.done, 1);
        assert_eq!(after.left(), 2, "bb and cc remain for the new engine");
    }

    /// When everything is done, report empty so the next launch skips warm-up.
    #[test]
    fn a_complete_ledger_has_nothing_left() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(USED), "aa\nbb\n").expect("write");
        std::fs::write(folder.join(DONE), "dev aa\ndev bb\n").expect("write");
        let backlog = backlog(dir.path()).expect("backlog");
        assert_eq!(backlog.left(), 0);
        assert!(backlog.is_empty());
    }

    /// Never played (no used list): nothing to warm; don't borrow other groups' records.
    #[test]
    fn a_cache_that_never_played_has_no_backlog() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(DONE), "dev aa\ndev bb\n").expect("write");
        let backlog = backlog(dir.path()).expect("backlog");
        assert_eq!((backlog.used, backlog.done), (0, 0));
        assert!(backlog.is_empty());
    }

    /// No pipelines folder at all (never warmed): return `None` rather than reporting complete.
    #[test]
    fn a_cache_without_the_folder_has_no_backlog_at_all() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(backlog(dir.path()), None);
    }

    #[test]
    fn only_failures_still_read_as_an_empty_cache() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(BAD), "dev d hung for 180 s\n").expect("write");
        let ledger = read(dir.path()).expect("ledger");
        assert_eq!((ledger.made, ledger.failed), (0, 1));
        assert!(ledger.is_empty());
    }

    /// Darner's `warm --used --limit 0` runs `all.truncate(0)` before printing `0 to make`:
    /// recover the real pending count from `to_warm - unnamed - made - twins` to avoid falsely skipping warm-up.
    #[test]
    fn darner_limit_zero_recovers_real_to_make_count() {
        // 1. Completely cold: 2152 - 3 - 0 - 235 = 1914 (must not misread as 0).
        let cold = "83556 pipelines known, 2152 to warm, named in 11.0 s (3 have no host pipeline here); 0 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(cold).expect("darner cold");
        assert_eq!(e, Engine { known: 83556, made: 0, bad: 0, to_make: 1914 });

        // 2. Non-RT already built; enabling hardware RT leaves 214 RT pipelines pending (1700 reused).
        let partial = "83556 pipelines known, 2152 to warm, named in 1.2 s (3 have no host pipeline here); 1700 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(partial).expect("darner hw_rt partial");
        assert_eq!(e.to_make, 214);

        // 3. All built (including after toggling RT back): 2152 - 3 - 1914 - 235 = 0, no re-warm needed.
        let done = "83556 pipelines known, 2152 to warm, named in 0.9 s (3 have no host pipeline here); 1914 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(done).expect("darner done");
        assert_eq!(e.to_make, 0);
    }
}

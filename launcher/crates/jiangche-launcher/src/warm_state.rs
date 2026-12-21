//! Is the shader cache ready for this VIctory build ("smart warm")?
//!
//! Two-layer decision for whether shader warmup is needed:
//!
//! 1. **Ledger** (`pipelines::backlog`): how many pipelines seen in played sessions are still unbuilt.
//!    This is the ground truth the engine itself uses.
//! 2. **Marker** (`warm-state.txt`): when the last warmup ran and how many remained, distinguishing
//!    newly discovered pipelines (new areas visited) from pipelines the driver permanently cannot build.
//!
//! Previously, fingerprinting included all `VICTORY_*` vars (frame gen, resolution, overlays), causing
//! full re-warms on unrelated tweaks. Now only vars affecting translation are fingerprinted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use jiangche_core::run::Env;

pub const MARKER_FILE: &str = "warm-state.txt";
/// Variables that invalidate pipeline translation when changed (`darner-gpu/src/shader_cache.rs`).
/// Includes hardware RT (`HW_RT` / `HW_RT_LIFT`) and Darner flags; `env_key` normalizes `DARNER_*` to `VICTORY_*`.
const IN_KEY: [&str; 29] = [
    "VICTORY_CACHE_DIR",
    "VICTORY_PORT_CBV",
    "VICTORY_WAVE_WIDE",
    "VICTORY_WAVE_WIDE_ONLY",
    "VICTORY_WAVE_DEEP_SKIPS",
    "VICTORY_WAVE_OWN_BITS",
    "VICTORY_WAVE_LOCAL",
    "VICTORY_WAVE_LDS_LOOSE",
    "VICTORY_LDS_FLAGS",
    "VICTORY_F16_NEAREST",
    "VICTORY_HELPER_OWN",
    "VICTORY_FIRSTLANE_OWN",
    "VICTORY_FIRST_HALF",
    "VICTORY_STRICT_JOINS",
    "VICTORY_MESH_OUTPUT_STRICT",
    "VICTORY_BVH_FENCES",
    "VICTORY_BVH_BOUNDS",
    "VICTORY_NAN_GUARD",
    "VICTORY_THREAD_TICKET",
    "VICTORY_HW_RT",
    "VICTORY_HW_RT_LIFT",
    "VICTORY_EARLY_DEPTH",
    "VICTORY_EXACT64",
    "VICTORY_NAN_SCRUB",
    "VICTORY_SAMPLED_MARKS",
    "VICTORY_BVH_MISS",
    "VICTORY_BVH_BUILDER",
    "VICTORY_HOST_FLOAT",
    "VICTORY_RDNA_FLOAT",
];
/// Slack allowed for pipelines that permanently cannot build on this GPU, avoiding redundant full runs.
/// Re-warm once the backlog grows by at least 100 pipelines over the previous marker.
pub const BACKLOG_MARGIN: u64 = 100;
/// Minimum pipelines made in the last run to justify continuing on the next launch.
/// Some unbuildable pipelines are not recorded in any ledger, so runs making fewer than this stop retrying.
pub const PROGRESS_MIN: u64 = 20;

/// `%LOCALAPPDATA%\JiangChe VI\launcher\warm-state.txt`, `None` when LOCALAPPDATA is not set or empty.
pub fn marker_path(local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    local_app_data.filter(|v| !v.is_empty()).map(|local| {
        PathBuf::from(local)
            .join("JiangChe VI")
            .join("launcher")
            .join(MARKER_FILE)
    })
}

/// Fallback marker path inside the cache's pipeline subdirectory when `LOCALAPPDATA` is unavailable
/// or unwritable, preventing repeated multi-minute warmups on every launch.
pub fn fallback_marker(cache_dir: &Path) -> PathBuf {
    crate::pipelines::folder(cache_dir).join("launcher-warm.txt")
}

/// FNV-1a, 64 bits: a stable fingerprint without a new dependency (not a security hash).
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Identity of victory.exe: its size and modification time in seconds. A missing file (not built
/// yet) has its own identity, so the first build always counts as a change.
pub fn build_id(exe: &Path) -> String {
    match std::fs::metadata(exe) {
        Ok(meta) => {
            let secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            format!("{}:{secs}", meta.len())
        }
        Err(_) => "not-built".to_string(),
    }
}

/// The cache-relevant variables, sorted and deduplicated (last entry wins), one `KEY=VALUE` per line.
pub fn env_key(env: &Env) -> String {
    let mut effective: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in env {
        let normalized = match key.strip_prefix("DARNER_") {
            Some(rest) => format!("VICTORY_{rest}"),
            None => key.clone(),
        };
        if IN_KEY.contains(&normalized.as_str()) {
            effective.insert(normalized, value.to_string_lossy().into_owned());
        }
    }
    effective
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `name:size:modified` of each archive, in the order given.
pub fn archive_identities(archives: &[PathBuf]) -> Vec<String> {
    archives
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            match std::fs::metadata(path) {
                Ok(meta) => {
                    let secs = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs());
                    format!("{name}:{}:{secs}", meta.len())
                }
                Err(_) => format!("{name}:missing"),
            }
        })
        .collect()
}

/// The fingerprint of build, environment and archives, as a 16-digit hex string.
pub fn fingerprint(build: &str, env: &Env, archives: &[String]) -> String {
    let text = format!(
        "build={build}\nenv:\n{}\narchives:\n{}",
        env_key(env),
        archives.join("\n")
    );
    format!("{:016x}", fnv1a(&text))
}

/// Whether the warm must run.
///
/// - No sessions played yet (`used == 0`): nothing to warm, skip.
/// - `always` ("always re-warm" checked): warm.
/// - Marker fingerprint matches: re-warm if remaining grew by `BACKLOG_MARGIN` (new areas visited),
///   or if the previous run made real progress (`>= PROGRESS_MIN`) without finishing (e.g. time budget hit).
/// - Fingerprint differs / no marker: warm whenever work exists (`used > 0`).
///
/// Checking fingerprint before backlog fixes the "fake warm after replacing victory.exe" bug where
/// an old engine's ledger made remaining look like 0.
pub fn needs_warm(
    always: bool,
    marker: Option<&str>,
    fingerprint: &str,
    used: u64,
    left: u64,
) -> bool {
    if used == 0 {
        return false;
    }
    if always {
        return true;
    }
    match marker.and_then(parse_marker) {
        Some((of, seen, Some(made))) if of == fingerprint => {
            left > seen.saturating_add(BACKLOG_MARGIN)
                || (left > 0 && made >= PROGRESS_MIN)
        }
        // Legacy markers lacked the "made" count, so we cannot distinguish hitting a wall from not finishing.
        // Run one round to record the new field.
        Some((of, _, None)) if of == fingerprint => left > 0,
        _ => true,
    }
}

/// Marker format: `<fingerprint> <left_after_last_run> <made_in_last_run>`.
///
/// Missing third field parses as `None` rather than `0`, because `0` means "tried and made none".
pub fn parse_marker(text: &str) -> Option<(String, u64, Option<u64>)> {
    let mut words = text.split_whitespace();
    let fingerprint = words.next()?.to_string();
    let left = words.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let made = words.next().and_then(|n| n.parse().ok());
    Some((fingerprint, left, made))
}

/// Reads the marker file; `None` when it is missing or unreadable.
pub fn read_marker(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Writes the fingerprint, the backlog left and what this run made, creating the folder if needed.
pub fn write_marker(path: &Path, fingerprint: &str, left: u64, made: u64) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{fingerprint} {left} {made}\n"))
}

/// Deletes the marker (the shader cache was cleaned): the next launch warms again. A missing
/// marker is not an error.
pub fn forget_marker(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn a_forgotten_marker_makes_the_next_launch_warm() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("warm-state.txt");
        write_marker(&path, "fp", 0, 500).expect("write");
        assert!(!needs_warm(false, read_marker(&path).as_deref(), "fp", 500, 0));
        forget_marker(&path).expect("forget");
        assert!(needs_warm(false, read_marker(&path).as_deref(), "fp", 500, 500));
        forget_marker(&path).expect("a missing marker is fine");
    }

    fn env(pairs: &[(&str, &str)]) -> Env {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), OsString::from(*v)))
            .collect()
    }

    fn archives() -> Vec<String> {
        vec!["a.rpf:10:5".to_string()]
    }

    #[test]
    fn a_missing_marker_means_the_warm_runs() {
        let fp = fingerprint("1:2", &env(&[("VICTORY_WAVE_WIDE", "1")]), &archives());
        assert!(needs_warm(false, None, &fp, 300, 300));
    }

    #[test]
    fn the_same_fingerprint_in_the_marker_skips_the_warm() {
        let fp = fingerprint("1:2", &env(&[("VICTORY_WAVE_WIDE", "1")]), &archives());
        assert!(!needs_warm(false, Some(&format!("{fp} 300 0")), &fp, 300, 300));
    }

    #[test]
    fn a_different_marker_means_the_warm_runs() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        assert!(needs_warm(false, Some("0000000000000000 0 0"), &fp, 300, 300));
    }

    #[test]
    fn always_re_warm_ignores_a_current_marker() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        assert!(needs_warm(true, Some(&fp), &fp, 300, 300));
    }

    /// Never warm when there are no used pipelines, even without a marker or with `always`.
    #[test]
    fn nothing_to_do_means_no_warm() {
        assert!(!needs_warm(true, None, "fp", 0, 0));
        assert!(!needs_warm(false, None, "fp", 0, 0));
    }

    /// Unbuildable pipelines leave a non-zero remainder; do not re-run without progress or backlog growth.
    #[test]
    fn a_lingering_remainder_is_not_reason_to_warm_again() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        let marker = format!("{fp} 30 5");
        assert!(!needs_warm(false, Some(&marker), &fp, 100, 30), "identical state, nothing to do");
        assert!(!needs_warm(false, Some(&marker), &fp, 100, 60), "small growth does not justify a full re-warm");
        assert!(
            needs_warm(false, Some(&marker), &fp, 100, 30 + BACKLOG_MARGIN + 1),
            "new areas added over 100 pipelines, worth re-warming"
        );
    }

    /// If the previous run made >= 20 pipelines without finishing, resume next launch;
    /// if it made 0, stop retrying until backlog grows.
    #[test]
    fn a_productive_run_that_ran_out_of_time_continues_next_launch() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        let still_going = format!("{fp} 1600 {}", PROGRESS_MIN);
        assert!(needs_warm(false, Some(&still_going), &fp, 1800, 1600));
        let hit_a_wall = format!("{fp} 1600 0");
        assert!(!needs_warm(false, Some(&hit_a_wall), &fp, 1800, 1600));
        // Stop once everything is finished.
        let finished = format!("{fp} 0 {}", PROGRESS_MIN);
        assert!(!needs_warm(false, Some(&finished), &fp, 1800, 0));
    }

    /// After replacing victory.exe, the old engine's ledger must not suppress warming for the new engine.
    #[test]
    fn a_new_engine_warms_even_when_the_old_ledger_looks_complete() {
        let fp = fingerprint("100:2", &env(&[]), &archives());
        let marker = format!("{} 0 0", fingerprint("100:1", &env(&[]), &archives()));
        assert!(
            needs_warm(false, Some(&marker), &fp, 1776, 0),
            "engine changed, must re-warm even if remaining looks like 0"
        );
        // Same engine with 0 remaining really needs no warm.
        let same = format!("{fp} 0 0");
        assert!(!needs_warm(false, Some(&same), &fp, 1776, 0));
    }

    /// Missing third field parses as unknown (`None`), not `0` ("tried and made none").
    #[test]
    fn a_marker_without_the_progress_field_is_unknown_not_zero() {
        assert_eq!(
            parse_marker("5048c92976e5509b"),
            Some(("5048c92976e5509b".into(), 0, None))
        );
        assert_eq!(
            parse_marker("5048c92976e5509b 42"),
            Some(("5048c92976e5509b".into(), 42, None))
        );
        assert_eq!(
            parse_marker("5048c92976e5509b 42 130"),
            Some(("5048c92976e5509b".into(), 42, Some(130)))
        );
        assert_eq!(parse_marker("   "), None);
    }

    /// Upgrading from legacy marker format with remaining pipelines triggers one migration run.
    #[test]
    fn an_old_marker_gets_one_make_up_run() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        assert!(needs_warm(false, Some(&format!("{fp} 1776")), &fp, 1776, 1776));
        // No need to re-run just to upgrade the marker format when 0 remain.
        assert!(!needs_warm(false, Some(&format!("{fp} 0")), &fp, 1776, 0));
    }

    #[test]
    fn a_new_victory_build_changes_the_fingerprint() {
        let before = fingerprint("100:1", &env(&[]), &archives());
        let after = fingerprint("100:2", &env(&[]), &archives());
        assert_ne!(before, after);
    }

    #[test]
    fn a_changed_translation_switch_changes_the_fingerprint() {
        let before = fingerprint("1:1", &env(&[("VICTORY_WAVE_WIDE", "1")]), &archives());
        let after = fingerprint("1:1", &env(&[("VICTORY_WAVE_WIDE", "0")]), &archives());
        assert_ne!(before, after);
    }

    /// Hardware RT (`HW_RT`) changes pipeline translation; toggling it changes the fingerprint, and `DARNER_HW_RT` equals `VICTORY_HW_RT`.
    #[test]
    fn toggling_hardware_raytracing_changes_the_fingerprint() {
        let off = fingerprint("1:1", &env(&[]), &archives());
        let on_v = fingerprint("1:1", &env(&[("VICTORY_HW_RT", "1")]), &archives());
        let on_d = fingerprint("1:1", &env(&[("DARNER_HW_RT", "1")]), &archives());
        assert_ne!(off, on_v);
        assert_eq!(on_v, on_d);
    }

    /// Frame gen, resolution, overlays, thread pool, etc. do not affect pipeline translation and must not re-warm.
    #[test]
    fn switches_that_do_not_change_the_translation_do_not_count() {
        let base = fingerprint("1:1", &env(&[("VICTORY_WAVE_WIDE", "1")]), &archives());
        let changed = fingerprint(
            "1:1",
            &env(&[
                ("VICTORY_WAVE_WIDE", "1"),
                ("VICTORY_FRAMEGEN", "1"),
                ("VICTORY_FRAMEGEN_X", "4"),
                ("VICTORY_DLSS_MODE", "performance"),
                ("VICTORY_DLSS_PRESET", "k"),
                ("VICTORY_DISPLAY_MODE", "1920x1080"),
                ("VICTORY_FPS_LINE", "0"),
                ("VICTORY_RELAY", "2"),
                ("VICTORY_THIN", "1"),
                ("VICTORY_THIN_THREADS", "12"),
                ("VICTORY_PIPELINE_BOOK", "1"),
                ("VICTORY_MNK", "1"),
                ("VICTORY_MFG_UNLOCKER", "1"),
                ("VICTORY_PIPELINE_WAIT_MS", "100"),
            ]),
            &archives(),
        );
        assert_eq!(base, changed);
    }

    #[test]
    fn the_game_folder_and_log_level_do_not_change_the_fingerprint() {
        let base = fingerprint("1:1", &env(&[("VICTORY_WAVE_WIDE", "1")]), &archives());
        let moved = fingerprint(
            "1:1",
            &env(&[
                ("VICTORY_WAVE_WIDE", "1"),
                ("VICTORY_GAME_DIR", "D:\\Other"),
                ("VICTORY_LOG", "debug"),
            ]),
            &archives(),
        );
        assert_eq!(base, moved);
    }

    #[test]
    fn non_victory_variables_are_not_part_of_the_key() {
        assert_eq!(env_key(&env(&[("PATH", "x"), ("VKD3D_CONFIG", "y")])), "");
        assert_eq!(
            env_key(&env(&[("VICTORY_WAVE_LOCAL", "2"), ("VICTORY_WAVE_WIDE", "1")])),
            "VICTORY_WAVE_LOCAL=2\nVICTORY_WAVE_WIDE=1"
        );
    }

    #[test]
    fn a_changed_archive_changes_the_fingerprint() {
        let before = fingerprint("1:1", &env(&[]), &["a.rpf:10:5".to_string()]);
        let after = fingerprint("1:1", &env(&[]), &["a.rpf:11:5".to_string()]);
        assert_ne!(before, after);
    }

    #[test]
    fn the_marker_round_trips_through_its_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir
            .path()
            .join("JiangChe VI")
            .join("launcher")
            .join(MARKER_FILE);
        assert!(read_marker(&path).is_none());
        write_marker(&path, "abc", 7, 120).expect("write");
        let text = read_marker(&path).expect("read");
        // Previous run made 120 with 7 left: continue warming on next launch.
        assert!(needs_warm(false, Some(&text), "abc", 127, 7));
        assert_eq!(parse_marker(&text), Some(("abc".into(), 7, Some(120))));
    }

    #[test]
    fn the_marker_lives_under_appdata() {
        let path = marker_path(Some(std::ffi::OsStr::new(r"C:\L"))).expect("path");
        assert!(path.ends_with(Path::new("JiangChe VI").join("launcher").join(MARKER_FILE)));
        assert!(marker_path(None).is_none());
        assert!(marker_path(Some(std::ffi::OsStr::new(""))).is_none());
    }

    /// Fallback marker lands in the cache's pipeline subdir when LOCALAPPDATA is unavailable.
    #[test]
    fn without_appdata_the_marker_sits_beside_the_ledger() {
        let path = fallback_marker(Path::new(r"E:\cde"));
        assert!(path.ends_with(Path::new("pipelines").join("launcher-warm.txt")));
        assert!(path.starts_with(Path::new(r"E:\cde")));
    }

    #[test]
    fn overridden_victory_variables_keep_only_the_last_value() {
        let overridden = env(&[
            ("VICTORY_WAVE_WIDE", "2"),
            ("VICTORY_WAVE_LOCAL", "1"),
            ("VICTORY_WAVE_WIDE", "0"),
        ]);
        let direct = env(&[("VICTORY_WAVE_LOCAL", "1"), ("VICTORY_WAVE_WIDE", "0")]);
        assert_eq!(
            env_key(&overridden),
            "VICTORY_WAVE_LOCAL=1\nVICTORY_WAVE_WIDE=0"
        );
        assert_eq!(
            fingerprint("1:1", &overridden, &archives()),
            fingerprint("1:1", &direct, &archives())
        );
    }

    #[test]
    fn a_missing_victory_exe_is_its_own_build_identity() {
        assert_eq!(
            build_id(Path::new("does-not-exist/victory.exe")),
            "not-built"
        );
    }
}

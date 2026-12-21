//! Is the shader cache ready for this VIctory build ("smart warm")?
//!
//! 判断依据有两层，缺一不可：
//!
//! 1. **账本**（`pipelines::backlog`）：玩过的局里画过的管线，还有多少条没做。这是真相——
//!    引擎自己就是按这个文件判断「还差几条」的。
//! 2. **标记**（`warm-state.txt`）：上一次预热是什么时候、当时还剩多少条。用来判断「这点剩余
//!    是新长出来的（这局又走了新区域），还是本来就会永远剩着（驱动做不出来的那几条）」。
//!
//! 以前这里只比一个环境变量指纹，而且把**所有** `VICTORY_*` 都算进指纹——帧生成、分辨率、
//! 覆盖层这些和管线翻译毫无关系的开关改一档就整盘重做。玩家反馈的「每次进都重新预热管线、
//! 而且特别久」就是它。现在指纹只收引擎翻译真正会读的那几个开关。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use jiangche_core::run::Env;

pub const MARKER_FILE: &str = "warm-state.txt";
/// 变了就必须重做管线的变量：引擎把它们写进翻译指纹（`darner-gpu/src/shader_cache.rs`）。
/// 含硬件光追（`HW_RT` / `HW_RT_LIFT`）与 Darner 翻译开关；`env_key` 会把 `DARNER_*` 归一化成 `VICTORY_*`。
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
/// 剩下这一点点是「本来就会剩下」的：留出余量，别为几条做不出来的管线再跑一遍全程。
///
/// 实测有一部分管线在这台机器上「没有对应的 host 管线」，引擎不会把它们记进账本，于是每次
/// 预热都会再去试一遍（一条两秒上下）。用过的清单每多 100 条才值得再来一轮。
pub const BACKLOG_MARGIN: u64 = 100;
/// 上次预热至少做成了这么多条，才值得「下次启动接着做」。
///
/// 有些管线在这台机器上做不出来，引擎又**不把它们写进任何账本**（实测），于是每次都会重试一遍、
/// 一条也做不成。低于这个数就认为撞上了这类，停手，等真正新长出来的活（`BACKLOG_MARGIN`）。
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

/// 备用的记号位置：缓存目录的管线子目录里。
///
/// 拿不到 `LOCALAPPDATA`（或那里写不进去）时用它。没有记号的下场是**每次启动都预热一遍**，
/// 而预热是分钟级的——宁可把记号写在缓存旁边，也不能让玩家反复等。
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
/// - 一局都没玩过（`used == 0`）——没有可预热的，跳过；
/// - `always`（用户勾了「每次都重做」）——照做；
/// - 标记的指纹和现在一样——剩余比上次收工时多出 `BACKLOG_MARGIN`（这局又走了新区域），
///   或者上次其实在推进（做成 `PROGRESS_MIN` 条以上、但没做完，比如时间预算用完），就再做；
/// - 指纹不一样／没有标记——**只要有活就做一遍**。
///
/// 最后这条是「换了 victory.exe 之后假预热」的修法：老实现先看「剩余」再比指纹，而换引擎后
/// 账本里旧引擎那组还很大，剩余被算成 0，于是直接跳过——引擎换了、管线其实一条都没做。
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
        // 老标记（上一版写的）没有「做成几条」这一栏，分不清「撞墙」和「没做完」。
        // 补做一轮，把这栏补上——就这一次，之后按新格式判断。
        Some((of, _, None)) if of == fingerprint => left > 0,
        _ => true,
    }
}

/// 标记文件的内容：`<指纹> <上次收工时还剩几条没做> <上次一共做成几条>`。
///
/// 前两段是老格式（更早只有一个指纹）。第三段缺失时是 `None`——**不能当 0**：0 表示
/// 「上一轮试过、一条也没做成」，两者含义完全不同（见 `needs_warm`）。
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

    /// 没有可做的管线就别预热——哪怕标记不在、哪怕用户勾了「每次都重做」。
    #[test]
    fn nothing_to_do_means_no_warm() {
        assert!(!needs_warm(true, None, "fp", 0, 0));
        assert!(!needs_warm(false, None, "fp", 0, 0));
    }

    /// 剩下那几条「驱动做不出来」的管线会让剩余永远不是 0。没进展、也没变多，就不该再跑一遍。
    #[test]
    fn a_lingering_remainder_is_not_reason_to_warm_again() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        let marker = format!("{fp} 30 5");
        assert!(!needs_warm(false, Some(&marker), &fp, 100, 30), "一模一样，什么都不用做");
        assert!(!needs_warm(false, Some(&marker), &fp, 100, 60), "多几十条不值得跑一遍全程");
        assert!(
            needs_warm(false, Some(&marker), &fp, 100, 30 + BACKLOG_MARGIN + 1),
            "又走了新区域、多出上百条，才值得再预热一次"
        );
    }

    /// 上一轮其实在推进（做成了 20 条以上）却没做完——比如时间预算到了——下次接着做，
    /// 但不能因为「还有剩余」就每次都来，所以「一条没做成」的那轮之后必须停手。
    #[test]
    fn a_productive_run_that_ran_out_of_time_continues_next_launch() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        let still_going = format!("{fp} 1600 {}", PROGRESS_MIN);
        assert!(needs_warm(false, Some(&still_going), &fp, 1800, 1600));
        let hit_a_wall = format!("{fp} 1600 0");
        assert!(!needs_warm(false, Some(&hit_a_wall), &fp, 1800, 1600));
        // 全做完了就别再来。
        let finished = format!("{fp} 0 {}", PROGRESS_MIN);
        assert!(!needs_warm(false, Some(&finished), &fp, 1800, 0));
    }

    /// 换了 victory.exe：账本里旧引擎的「做完」不能用于新引擎。以前这里会算成「剩余 0」，
    /// 于是静悄悄跳过预热——测试群反馈的「换了 victory 之后假预热」。
    #[test]
    fn a_new_engine_warms_even_when_the_old_ledger_looks_complete() {
        let fp = fingerprint("100:2", &env(&[]), &archives());
        let marker = format!("{} 0 0", fingerprint("100:1", &env(&[]), &archives()));
        assert!(
            needs_warm(false, Some(&marker), &fp, 1776, 0),
            "引擎换了、剩余算成 0，也必须做一遍"
        );
        // 而同一个引擎、账本上写着剩 0，才是真的不用做。
        let same = format!("{fp} 0 0");
        assert!(!needs_warm(false, Some(&same), &fp, 1776, 0));
    }

    /// 老标记缺第三栏：要读成「不知道」，不能读成 0（0 的意思是「试过、没做成」）。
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

    /// 从上一版升级上来：标记是老的、剩余还没清掉，就补做一轮（并且只补这一轮）。
    #[test]
    fn an_old_marker_gets_one_make_up_run() {
        let fp = fingerprint("1:2", &env(&[]), &archives());
        assert!(needs_warm(false, Some(&format!("{fp} 1776")), &fp, 1776, 1776));
        // 做完了就没必要为补格式再跑一趟。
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

    /// 硬件光追（`HW_RT`）会把遍历循环提升成 RayQuery：开/关必须改变预热指纹，且 `DARNER_HW_RT` 与 `VICTORY_HW_RT` 等价。
    #[test]
    fn toggling_hardware_raytracing_changes_the_fingerprint() {
        let off = fingerprint("1:1", &env(&[]), &archives());
        let on_v = fingerprint("1:1", &env(&[("VICTORY_HW_RT", "1")]), &archives());
        let on_d = fingerprint("1:1", &env(&[("DARNER_HW_RT", "1")]), &archives());
        assert_ne!(off, on_v);
        assert_eq!(on_v, on_d);
    }

    /// 帧生成、分辨率、覆盖层、线程池……这些不改管线翻译：改一档设置不该触发整盘重做。
    /// 玩家实测受够了「每次进都重新预热管线」——这就是它的根。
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
        // 上次做成了 120 条但还剩 7 条：按「接着做」的规则，这次仍然要预热。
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

    /// 拿不到 LOCALAPPDATA 时记号落在缓存目录的管线子目录里：没有记号就意味着每次启动都预热。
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

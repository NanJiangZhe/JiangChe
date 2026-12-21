//! 引擎自己记的管线账本：哪些管线真的已经在显卡驱动里生成好了。
//!
//! `victory warm` 每做成一条（或放弃一条）管线，就往着色器缓存目录的
//! `pipelines\warm-done.txt`、`warm-bad.txt` 各追加一行。生成好的管线本身进的是**驱动的**
//! 着色器缓存，引擎不往回写自己的 `.bin`——所以这两个文件是启动器唯一能拿到的真实进度。
//!
//! 行首是设备号（不同显卡各记一份），这里只数行，不分设备：数字表达的是「这个缓存目录里
//! 一共记下了多少条」，和各条能在这台机器上复用无关。要精确到本机，看引擎自己打印的
//! `N made before (<设备号>, on <显卡>)`。
//!
//! 之前启动器只看「进程退出码 0」，于是预热卡死、一条都没做出来时照样写完成标记，
//! 游戏日志里却是 `pipelines=0`——「预热完了却说没预热」就是这么来的。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 做完的管线（引擎的断点续传账本）。
pub const DONE: &str = "warm-done.txt";
/// 放弃的管线（超时、驱动拒绝）。
pub const BAD: &str = "warm-bad.txt";
/// 玩过的那几局真的画过的管线（`VICTORY_PIPELINE_BOOK=1` 时引擎写）。
pub const USED: &str = "early-pipelines.txt";
/// 缓存目录下的管线子目录。
pub const FOLDER: &str = "pipelines";
/// 缓存目录下的预翻译着色器子目录。
pub const SHADERS_FOLDER: &str = "shaders";
/// 认为「已做过着色器预翻译」的文件数门槛（完整翻译约数千份；用于判断全新电脑/清缓存后是否需先跑 `shaders`）。
pub const SHADERS_READY_MIN: u64 = 500;

/// 内置首局实机管线种子（来自实机全城跑图采样）：
/// 仅当 `<cache_dir>\pipelines\drawn-pipelines.txt` 或 `quad-pipelines.txt` 缺失/为空时自动播种，
/// 绝不覆盖老玩家自己积累的管线账本，让新玩家首次预热就能编完常用管线、大幅减少首局进城卡顿。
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

/// 统计 `<cache_dir>\shaders` 下已预翻译的着色器缓存文件数（使用 `file_type()` 避免逐文件 stat 阻塞主线程）。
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

/// 缓存目录里是否已经有足够数量的预翻译着色器（用于决定首次启动是否先跑一次 `victory shaders`）。
pub fn has_translated_shaders(cache_dir: &Path) -> bool {
    count_translated_shaders(cache_dir, SHADERS_READY_MIN) >= SHADERS_READY_MIN
}

/// 账本上的两个数字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ledger {
    /// 已经交给驱动的管线。
    pub made: u64,
    /// 放弃的管线。
    pub failed: u64,
}

impl Ledger {
    /// 一条都没有（从没预热过，或者预热什么也没做出来）。
    pub fn is_empty(&self) -> bool {
        self.made == 0
    }
}

/// `<缓存目录>\pipelines`
pub fn folder(cache_dir: &Path) -> PathBuf {
    cache_dir.join(FOLDER)
}

/// 文件里非空行的条数；文件不在就是 `None`。
fn count_lines(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().filter(|line| !line.trim().is_empty()).count() as u64)
}

/// 做完的那些行按**设备**分组，取条目最多的那一组。
///
/// 账本每行是 `<设备号> <管线号>`，换了显卡/换了引擎调用方式就是另一组。全部相加会把别的卡
/// （或早先另一套环境）的记录算进来——实测就出现过窗口显示 1922 条、引擎自己说 1773 条。
/// 本机那组一定是最大的（其它组只可能来自以前的一小段）。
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
        // 知道本机的设备号：只数它那一组（账本里可能还躺着别的显卡/别的环境的记录）。
        Some(device) => groups.get(device).copied().unwrap_or(0),
        // 还不知道：取最大的那一组（通常是本机以前跑出来的）。
        None => groups.values().copied().max().unwrap_or(0),
    })
}

/// 「还有多少条没做」：用过的管线里，真正进了驱动缓存的有多少。
///
/// 这是判断「这次启动要不要预热」的**唯一**依据。以前用的是「环境变量指纹变了就重来」，
/// 那种指纹把帧生成、分辨率、覆盖层这些**根本不影响管线翻译**的开关也算进去，玩家改一档
/// 设置就得重做几十分钟——「每次进都重新预热」就是这么来的。管线要不要重做，只看账本。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Backlog {
    /// 玩过的局里画过的管线（账本里的 `early-pipelines.txt`）。
    pub used: u64,
    /// 其中已经在当前这一版翻译里做好的。
    pub done: u64,
    /// 其中被引擎放弃的（超时、驱动拒绝）——再做也是白做。
    pub failed: u64,
}

impl Backlog {
    /// 还没做、也不该再试的条数。
    pub fn left(&self) -> u64 {
        self.used.saturating_sub(self.done).saturating_sub(self.failed)
    }

    /// 没有要做的了（或者这局游戏还没记下任何管线）。
    pub fn is_empty(&self) -> bool {
        self.left() == 0
    }
}

/// 非空行，去空白；文件不在就是空集。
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

/// 账本现状；管线目录都没有（从没预热过）时 `None`。
///
/// 「做完的」只算**当前这一版引擎**那一组（指纹取账本最后一行）：换了引擎以后旧组作废，
/// 按旧组算会把剩余算成 0，于是静悄悄地跳过预热。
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
    // 「做完的」只能算**当前这一版引擎**那一组。账本每行是 `<翻译指纹> <管线>`，换引擎 =
    // 换指纹 = 旧的那些记录对新引擎不算数（驱动里那批编译结果已经作废）。
    // 取「条目最多的那组」是个坑：玩家换过 victory.exe 之后，旧引擎那组还更大，于是剩余被
    // 算成 0——启动器就认为「都做完了」，一声不响地跳过预热。测试群反馈的「换了 victory
    // 之后假预热 / 不预热管线」就是它。
    //
    // 当前那组 = 文件**最后一行**的指纹：引擎边做边追加，最后一次写进去的一定是当前这版。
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

/// 引擎自己报的账：`victory warm --used --limit 0` 打印的那一行统计。
///
/// ```
/// 83769 pipelines known, 3213 made before (f161fe1364b43245, on NVIDIA GeForce RTX 3070), 30 bad; 0 to make, 1 processes
/// ```
///
/// `to_make` 才是「还要做几条」——账本里 `early-pipelines.txt` 减去 `warm-done.txt` 会多算：
/// 换过引擎/改过设置之后，早期清单里有些管线**这一版引擎根本不认得**，它们既不在
/// `warm-done.txt` 也不在 `warm-bad.txt`，于是被永远算成「没做」（玩家看到的「还有 805 条」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engine {
    pub known: u64,
    pub made: u64,
    pub bad: u64,
    /// 引擎这一版真正还会去做的条数（它认得、没做过、没放弃、且在用过的清单里）。
    pub to_make: u64,
}

/// 问一次引擎：「你这版还要做几条？」——`--limit 0` 不编译任何管线，
/// 多核命名在 Darner 上热缓存 <2 秒、冷翻译约 10 秒。
///
/// 失败（起不来、超时、输出看不懂）返回 `None`，调用方退回账本口径。
pub fn probe(exe: &Path, env: &[(String, std::ffi::OsString)], timeout: Duration) -> Option<Engine> {
    let mut command = Command::new(exe);
    // 不传 `--jobs 1`：Darner 的 `warm --limit 0` 会跑 `known::names` 计算内容哈希，
    // 单线程要 40 秒+ 必然超时；交给引擎用默认多核（约 1–11 秒）。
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
    // 日志只有几 KB，先起一个读线程：万一超过管道缓冲，主线程也不会卡死。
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

/// 从 `warm --limit 0` 的输出里取那一行统计。
///
/// 同时兼容旧版 VIctory 与新版 Darner：
/// - 旧版：`83769 pipelines known, 3213 made before (...), 30 bad; 0 to make, 1 processes`
/// - Darner：`83556 pipelines known, 2152 to warm, named in 11.0 s (3 have no host pipeline here); 0 made before by what is in them (...), 235 the same as another, 0 bad; 0 to make, 8 processes`
///
/// **关键修复**：Darner 在打印 `to make` 前会先执行 `all.truncate(limit)`，所以 `--limit 0` 时
/// 打印出的 `0 to make` 是截断后的假 0；真实待编译条数为 `to_warm - unnamed - made - twins`。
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

/// 读账本；两个文件都没有（这个缓存目录从没预热过）时 `None`。
pub fn read(cache_dir: &Path) -> Option<Ledger> {
    read_for(cache_dir, None)
}

/// 统计 larp 引擎写在 `<cache_dir>\pipelines` 下的管线缓存文件数（使用 `file_type()` + 目录 mtime 缓存，避免阻塞 UI 线程）。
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

/// 读账本，只数 `device`（引擎自报的那台）那一组；`None` 时退回「条目最多的那组」。
/// 若不存在 Darner 账本文件，则回退统计 larp 写在 `pipelines\` 下的实际管线缓存文件数。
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
        // 目录在、账本不在：仍然是「没预热过」。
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

    /// 账本里混着别的显卡/别的环境的记录时，只算本机那一组（实测 1922 vs 引擎的 1773）。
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

    /// 账本里躺着四组记录时，认识设备号就只数本机那组（实测出现过 1773 与 571 混在一起）。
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

        assert_eq!(read(dir.path()).expect("ledger").made, 5, "不知道设备时取最大的那组");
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
            "本机还没做过就是 0，不该拿别的组顶上"
        );
    }

    /// 「还差多少条」只看账本：用过的减去做好的、再减去放弃的。
    /// 「做好的」只算**最后写入的那一组**（当前这版引擎）。
    #[test]
    fn the_backlog_counts_the_used_pipelines_not_yet_made() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(
            folder.join(USED),
            "aa\naa\nbb\ncc\ndd\n\nee\n", // aa 重复、空行都不算
        )
        .expect("write");
        std::fs::write(
            folder.join(DONE),
            // 老引擎那组做了 4 条，新引擎（最后写的）只做了 aa、bb。
            "olddev aa\nolddev bb\nolddev cc\nolddev dd\nnewdev aa\nnewdev bb\n",
        )
        .expect("write");
        std::fs::write(folder.join(BAD), "ee hung for 180 s\nff hung for 180 s\n").expect("write");

        let backlog = backlog(dir.path()).expect("backlog");
        assert_eq!(backlog.used, 5);
        assert_eq!(backlog.done, 2, "只算最后那一组（当前引擎）");
        assert_eq!(backlog.failed, 1, "只算用过的那些，别组的放弃记录不算");
        assert_eq!(backlog.left(), 2, "cc、dd 还没做；ee 放弃、不再试");
        assert!(!backlog.is_empty());
    }

    /// 引擎自己那一行统计：`to_make` 才是「还要做几条」。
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
        // 玩家报的「805 条」就是这种：账本多算，引擎说 0。
        assert_eq!(engine.to_make, 0);
        assert!(parse_engine("no summary here").is_none());
    }

    /// 换引擎那一刻：新组一条都没写，旧组再满也不算数——剩余必须回到「全部要重做」。
    #[test]
    fn a_new_engine_makes_the_whole_used_set_pending_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = folder(dir.path());
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join(USED), "aa\nbb\ncc\n").expect("write");
        // 只有旧引擎的记录。
        std::fs::write(folder.join(DONE), "olddev aa\nolddev bb\nolddev cc\n").expect("write");
        let before = backlog(dir.path()).expect("backlog");
        assert_eq!(before.done, 3, "最后一行还是旧组，那就按旧组算（此时引擎没换）");

        // 新引擎写了一条：这一条是新的组，剩下的必须重新排队。
        std::fs::write(
            folder.join(DONE),
            "olddev aa\nolddev bb\nolddev cc\nnewdev aa\n",
        )
        .expect("write");
        let after = backlog(dir.path()).expect("backlog");
        assert_eq!(after.done, 1);
        assert_eq!(after.left(), 2, "bb、cc 对新引擎还没做");
    }

    /// 全做完了就该说「没活了」——这是「下一次启动不要再预热」的依据。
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

    /// 一局都没玩过（没有用过的清单）：没有可预热的，也不能拿别的组的记录充数。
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

    /// 连管线目录都没有（这台机器从没预热过）就是 `None`：别把「没预热过」说成「做完了」。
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

    /// Darner 的 `warm --used --limit 0` 会先 `all.truncate(0)` 再打印 `0 to make`：
    /// 必须从 `to_warm - unnamed - made - twins` 还原真实的未编译条数，否则会假跳过预热。
    #[test]
    fn darner_limit_zero_recovers_real_to_make_count() {
        // 1. 全未预热：2152 - 3 - 0 - 235 = 1914，绝不能误判成 0。
        let cold = "83556 pipelines known, 2152 to warm, named in 11.0 s (3 have no host pipeline here); 0 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(cold).expect("darner cold");
        assert_eq!(e, Engine { known: 83556, made: 0, bad: 0, to_make: 1914 });

        // 2. 非光追已全编好，切开硬件光追后仅 214 条光追管线未编（1700 条复用）：
        let partial = "83556 pipelines known, 2152 to warm, named in 1.2 s (3 have no host pipeline here); 1700 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(partial).expect("darner hw_rt partial");
        assert_eq!(e.to_make, 214);

        // 3. 全部编好（无论光追开/关切换回来）：2152 - 3 - 1914 - 235 = 0，不重复预热。
        let done = "83556 pipelines known, 2152 to warm, named in 0.9 s (3 have no host pipeline here); 1914 made before by what is in them (eb9f266a1bfc11e1, on NVIDIA GeForce RTX 3070), 235 the same as another, 0 bad; 0 to make, 8 processes";
        let e = parse_engine(done).expect("darner done");
        assert_eq!(e.to_make, 0);
    }
}

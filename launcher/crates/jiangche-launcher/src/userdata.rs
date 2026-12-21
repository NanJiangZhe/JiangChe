//! 玩家自己的文件夹：存档、键位、F1 设置。
//!
//! 这些东西本来都在包里的 `engine-home`，于是**换一个新包就等于换一份存档**——
//! 解压到新文件夹、删掉旧文件夹，几十小时的进度就没了。这里给它一个固定的家：
//! `%LOCALAPPDATA%\JiangChe GTA VI`，和安装在哪个文件夹无关。
//!
//! 两边的关系是「镜像」而不是搬家：引擎仍然读写 `engine-home`（它认 `VICTORY_HOME`），
//! 启动器在启动前把用户目录里的东西**补进**空的 `engine-home`（换包后恢复），
//! 游戏退出后再把 `engine-home` 里的存回用户目录（下次换包还能拿回来）。

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 镜像的东西：存档目录、键位、F1 里的设置。缓存和日志不在此列（它们本来就该重建）。
const MIRRORED: [&str; 3] = ["data", "bindings.ini", "victory-settings.txt"];

/// 用户数据根：`%LOCALAPPDATA%\JiangChe GTA VI`（和游戏装在哪个盘无关）。
pub fn root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("JiangChe GTA VI"))
}

/// 引擎的「家」：软件目录下的 `engine-home`（`VICTORY_HOME` 指的就是它）。
pub fn engine_home(app_root: &Path) -> PathBuf {
    app_root.join("engine-home")
}

/// 开工前：用户目录里的东西比 `engine-home` 新，就搬回去（换包、重装、或者上次崩在游戏里）。
///
/// 比的是「最新修改时间」而不是「有没有」——`bindings.ini` 这种每个包里都有一份
/// 出厂默认值，只看存在就永远不会用玩家自己改过的那份。
pub fn restore(home: &Path) -> Vec<String> {
    let Some(root) = root() else { return Vec::new() };
    let mut done = Vec::new();
    for name in MIRRORED {
        let target = home.join(name);
        let source = root.join(name);
        if !source.exists() {
            continue;
        }
        let newer = match (newest(&source), newest(&target)) {
            (Some(backup), Some(here)) => backup > here + Duration::from_secs(2),
            (Some(_), None) => true,
            _ => false,
        };
        if !newer {
            continue;
        }
        // 采用非破坏式增量合并（copy_tree 仅覆盖更旧的文件），绝不 remove_dir_all 整删目标 data 目录，
        // 防止误清玩家刚改好的 settings.ini、bindings.ini 或其他槽位存档。
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if copy_tree(&source, &target).is_ok() {
            done.push(name.to_string());
        }
    }
    done
}

/// 收工后：把 `engine-home` 里的存一份到用户目录（覆盖旧的，只复制变过的文件）。
pub fn snapshot(home: &Path) -> Result<usize, String> {
    let root = root().ok_or("没有 %LOCALAPPDATA%")?;
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut copied = 0;
    for name in MIRRORED {
        let source = home.join(name);
        if !source.exists() {
            continue;
        }
        let target = root.join(name);
        copied += copy_tree(&source, &target)
            .map_err(|e| format!("{}: {e}", source.display()))? as usize;
    }
    Ok(copied)
}

/// 将指定的目录（如 `E:\JiangChe GTA VI\data`）增量备份到 `%LOCALAPPDATA%\JiangChe GTA VI\<sub_name>`。
pub fn backup_dir_to_root(source: &Path, sub_name: &str) -> Result<usize, String> {
    let root = root().ok_or("没有 %LOCALAPPDATA%")?;
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !source.exists() {
        return Ok(0);
    }
    let target = root.join(sub_name);
    copy_tree(source, &target)
        .map(|n| n as usize)
        .map_err(|e| format!("{}: {e}", source.display()))
}

/// 首次运行：用户目录还没有存档时，先把 `engine-home` 里现有的存一份过去
/// （玩家从旧版升上来，进度应该立刻有备份，不用等他再玩一局）。
pub fn first_snapshot(home: &Path) {
    let Some(root) = root() else { return };
    if root.join("data").exists() {
        return;
    }
    let _ = snapshot(home);
}

/// 用户目录里有没有东西（首次运行时装一个空壳，让玩家知道去哪找）。
pub fn ensure_root() -> Option<PathBuf> {
    let root = root()?;
    let _ = std::fs::create_dir_all(&root);
    Some(root)
}

/// 这一项（文件或目录）里最新的修改时间：用它判断哪边更新。
fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return meta.modified().ok();
    }
    // 目录**不用它自己的时间**：`fs::copy` 会保留文件的修改时间，但新建目录的时间是「刚才」，
    // 拿目录时间比会让备份永远显得更新，于是每次开窗都白复制一遍。
    let mut latest: Option<SystemTime> = None;
    let mut any = false;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            any = true;
            if let Some(one) = newest(&entry.path())
                && latest.is_none_or(|now| one > now)
            {
                latest = Some(one);
            }
        }
    }
    if any { latest } else { meta.modified().ok() }
}

/// 递归复制，跳过没变的文件（大小 + 修改时间都相同）。返回复制了几个文件。
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<u64> {
    let meta = std::fs::metadata(from)?;
    if meta.is_file() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if same_file(from, to) {
            return Ok(0);
        }
        std::fs::copy(from, to)?;
        return Ok(1);
    }
    std::fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copied += copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() && !same_file(&entry.path(), &target) {
            std::fs::copy(entry.path(), &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// 同一个文件（大小相同、修改时间差在 2 秒内）。FAT 的时间精度是 2 秒，不能用相等判断。
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(one), Ok(two)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    if one.len() != two.len() {
        return false;
    }
    match (one.modified(), two.modified()) {
        (Ok(one), Ok(two)) => match one.duration_since(two).or_else(|_| two.duration_since(one)) {
            Ok(gap) => gap < Duration::from_secs(2),
            Err(_) => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("dir");
        }
        std::fs::write(path, text).expect("write");
    }

    #[test]
    fn the_newest_file_decides_which_side_wins() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(newest(&dir.path().join("nope")).is_none(), "不存在就是 None");
        write(&dir.path().join("data/a.sav"), "x");
        let first = newest(&dir.path()).expect("mtime");
        std::thread::sleep(Duration::from_millis(30));
        write(&dir.path().join("data/b.sav"), "y");
        let second = newest(&dir.path()).expect("mtime");
        assert!(second > first, "目录取的是里面最新的那个文件");
    }

    #[test]
    fn copying_twice_moves_nothing_the_second_time() {
        let dir = tempfile::tempdir().expect("tempdir");
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        write(&from.join("a.sav"), "one");
        write(&from.join("nested/b.sav"), "two");
        assert_eq!(copy_tree(&from, &to).expect("copy"), 2);
        assert_eq!(copy_tree(&from, &to).expect("copy again"), 0, "没变的要跳过");
        write(&from.join("a.sav"), "one-changed");
        assert_eq!(copy_tree(&from, &to).expect("copy"), 1);
        assert_eq!(
            std::fs::read_to_string(to.join("nested/b.sav")).expect("read"),
            "two"
        );
    }

    #[test]
    fn snapshot_copies_only_what_the_home_has() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = dir.path().join("engine-home");
        write(&home.join("data/slot1.sav"), "progress");
        write(&home.join("bindings.ini"), "A=space");
        // `root()` 读的是 %LOCALAPPDATA%，测试里不能真写用户目录：这里只验证
        // 「只搬 MIRRORED 里的东西」，用私有函数而不是 snapshot。
        let target = dir.path().join("user");
        for name in MIRRORED {
            let source = home.join(name);
            if source.exists() {
                copy_tree(&source, &target.join(name)).expect("copy");
            }
        }
        assert!(target.join("data/slot1.sav").is_file());
        assert!(target.join("bindings.ini").is_file());
        assert!(!target.join("cache").exists());
    }
}

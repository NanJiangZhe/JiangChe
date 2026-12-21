//! 与引擎（Darner `darner-core/src/folders.rs` / F1 工具页）共享的文件夹配置文件
//! `%LOCALAPPDATA%\darner\folders.txt` 双向同步模块。
//!
//! 设计目的：
//! 1. **在启动器里更改「着色器缓存目录」或「Darner 数据文件夹」**：
//!    立刻写入 `folders.txt`（附带 `MOVE_CACHE_FROM` / `MOVE_HOME_FROM`），并在启动引擎时
//!    传 `DARNER_CACHE_DIR_PICKED=1` / `DARNER_HOME_PICKED=1` 与 `DARNER_CACHE_DIR` / `DARNER_HOME`，
//!    让引擎开局 `darner_core::folders::apply()` 真正把旧盘符的缓存/数据搬迁到新盘符并删除旧缓存，
//!    彻底解决「改了目录却还留在原盘符 / 被旧环境变量抢占」的问题。
//! 2. **在游戏内 F1 → 工具页更改「Darner 数据文件夹」或「着色器缓存文件夹」**：
//!    游戏内重启时引擎直接读取 `folders.txt` 生效并迁移；游戏退出或启动器再次打开时，
//!    启动器检测 `folders.txt` 变更并自动同步回 `settings.toml` 与界面显示（同时保留尚未完成的
//!    `MOVE_*_FROM` 迁移标记直到引擎真正搬完）。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const FILE_NAME: &str = "folders.txt";
pub const KEY_HOME: &str = "DARNER_HOME";
pub const KEY_CACHE: &str = "DARNER_CACHE_DIR";
pub const KEY_MOVE_HOME_FROM: &str = "MOVE_HOME_FROM";
pub const KEY_MOVE_CACHE_FROM: &str = "MOVE_CACHE_FROM";
pub const PICKED_HOME: &str = "DARNER_HOME_PICKED";
pub const PICKED_CACHE: &str = "DARNER_CACHE_DIR_PICKED";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderPicks {
    pub home: String,
    pub cache: String,
    pub move_home_from: String,
    pub move_cache_from: String,
}

pub fn file_in(local_app_data: Option<&OsStr>) -> Option<PathBuf> {
    local_app_data
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join("darner").join(FILE_NAME))
}

/// `%LOCALAPPDATA%\darner\folders.txt`。
pub fn file() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA");
    file_in(local.as_deref())
}

pub fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// 解析 `folders.txt`（注释行跳过；同名键后写覆盖先写，与 `darner_core::folders::parse` 一致）。
pub fn parse(text: &str) -> FolderPicks {
    let mut picks = FolderPicks::default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim().to_string());
        match k {
            KEY_HOME => picks.home = v,
            KEY_CACHE => picks.cache = v,
            KEY_MOVE_HOME_FROM => picks.move_home_from = v,
            KEY_MOVE_CACHE_FROM => picks.move_cache_from = v,
            _ => {}
        }
    }
    picks
}

pub fn read_file(path: &Path) -> Option<FolderPicks> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(parse(&text))
}

pub fn read() -> Option<FolderPicks> {
    let path = file()?;
    read_file(&path)
}

/// 路径忽略大小写与尾部斜杠比较。
pub fn paths_same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

/// 如果用户不小心选了盘符根目录（如 `E:\`），自动落到 `E:\darner-cache` 或 `E:\darner`，
/// 避免把整个盘符根当成缓存目录或数据目录。
pub fn normalize_picked_folder(path: &Path, is_cache: bool) -> PathBuf {
    let s = path.to_string_lossy();
    let trimmed = s.trim().trim_matches('"');
    let p = PathBuf::from(trimmed);
    let is_drive_root = p.parent().is_none()
        || (trimmed.len() == 2 && trimmed.as_bytes()[1] == b':')
        || (trimmed.len() == 3
            && trimmed.as_bytes()[1] == b':'
            && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/'));
    if is_drive_root {
        p.join(if is_cache { "JiangCheVI-cache" } else { "JiangCheVI-data" })
    } else {
        p
    }
}

/// 将启动器当前生效的 `DARNER_HOME` / `DARNER_CACHE_DIR` 写入 `folders.txt`。
///
/// - 若 `move_home_from` / `move_cache_from` 为 `Some(old)` 且与新目标不同，则写入待搬迁来源，
///   下次启动引擎或预热时 `darner_core::folders::apply()` 会自动搬移并清理旧缓存。
/// - 若文件里已有未执行的 `MOVE_*_FROM` 标记（例如刚改完目录还没重启过游戏），会继续保留它。
/// - 内容未变化时不重写文件，避免无谓刷新 mtime。
pub fn write_picks_to(
    path: &Path,
    home: Option<&Path>,
    cache: Option<&Path>,
    move_home_from: Option<&Path>,
    move_cache_from: Option<&Path>,
) -> Result<Option<SystemTime>, String> {
    let existing_text = std::fs::read_to_string(path).ok();
    let existing = existing_text
        .as_deref()
        .map(parse)
        .unwrap_or_default();

    let home_val = home
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let cache_val = cache
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let final_move_home = match move_home_from {
        Some(from) if !home_val.is_empty() && !paths_same(from, Path::new(&home_val)) => {
            if !existing.move_home_from.is_empty() {
                existing.move_home_from.clone()
            } else {
                from.display().to_string()
            }
        }
        _ => {
            if !existing.move_home_from.is_empty()
                && !home_val.is_empty()
                && !paths_same(Path::new(&existing.move_home_from), Path::new(&home_val))
            {
                existing.move_home_from.clone()
            } else {
                String::new()
            }
        }
    };

    let final_move_cache = match move_cache_from {
        Some(from) if !cache_val.is_empty() && !paths_same(from, Path::new(&cache_val)) => {
            if !existing.move_cache_from.is_empty() {
                existing.move_cache_from.clone()
            } else {
                from.display().to_string()
            }
        }
        _ => {
            if !existing.move_cache_from.is_empty()
                && !cache_val.is_empty()
                && !paths_same(Path::new(&existing.move_cache_from), Path::new(&cache_val))
            {
                existing.move_cache_from.clone()
            } else {
                String::new()
            }
        }
    };

    let mut out = String::from("# The folders picked in F1 (TOOLS) / JiangChe Launcher. Empty: the default.\r\n");
    out.push_str(&format!("{KEY_HOME}={home_val}\r\n"));
    out.push_str(&format!("{KEY_CACHE}={cache_val}\r\n"));
    if !final_move_home.is_empty() {
        out.push_str(&format!("{KEY_MOVE_HOME_FROM}={final_move_home}\r\n"));
    }
    if !final_move_cache.is_empty() {
        out.push_str(&format!("{KEY_MOVE_CACHE_FROM}={final_move_cache}\r\n"));
    }

    if existing_text.as_deref() == Some(out.as_str()) {
        return Ok(file_mtime(path));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file_mtime(path))
}

pub fn write_picks(
    home: Option<&Path>,
    cache: Option<&Path>,
    move_home_from: Option<&Path>,
    move_cache_from: Option<&Path>,
) -> Result<Option<SystemTime>, String> {
    let Some(path) = file() else {
        return Ok(None);
    };
    write_picks_to(&path, home, cache, move_home_from, move_cache_from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_last_value_and_skips_comments() {
        let text = "# comment\r\nDARNER_HOME=C:\\a\r\nDARNER_HOME=E:\\darner\r\nDARNER_CACHE_DIR=D:\\cache\r\nMOVE_CACHE_FROM=C:\\old\r\n";
        let p = parse(text);
        assert_eq!(p.home, r"E:\darner");
        assert_eq!(p.cache, r"D:\cache");
        assert_eq!(p.move_cache_from, r"C:\old");
        assert!(p.move_home_from.is_empty());
    }

    #[test]
    fn drive_root_is_normalized_to_named_subfolder() {
        assert_eq!(
            normalize_picked_folder(Path::new(r"E:\"), true),
            PathBuf::from(r"E:\JiangCheVI-cache")
        );
        assert_eq!(
            normalize_picked_folder(Path::new(r"D:\"), false),
            PathBuf::from(r"D:\JiangCheVI-data")
        );
        assert_eq!(
            normalize_picked_folder(Path::new(r"E:\MyCache"), true),
            PathBuf::from(r"E:\MyCache")
        );
    }

    #[test]
    fn write_picks_preserves_pending_move_and_clears_when_reverted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("folders.txt");
        write_picks_to(
            &file,
            Some(Path::new(r"E:\JiangChe\engine-home")),
            Some(Path::new(r"D:\darner-cache")),
            None,
            Some(Path::new(r"C:\Users\me\AppData\Local\victory\cache")),
        )
        .unwrap();
        let p1 = read_file(&file).unwrap();
        assert_eq!(p1.cache, r"D:\darner-cache");
        assert_eq!(p1.move_cache_from, r"C:\Users\me\AppData\Local\victory\cache");

        // Second change before restart keeps original move source so nothing is stranded.
        write_picks_to(
            &file,
            Some(Path::new(r"E:\JiangChe\engine-home")),
            Some(Path::new(r"F:\shader-cache")),
            None,
            Some(Path::new(r"D:\darner-cache")),
        )
        .unwrap();
        let p2 = read_file(&file).unwrap();
        assert_eq!(p2.cache, r"F:\shader-cache");
        assert_eq!(p2.move_cache_from, r"C:\Users\me\AppData\Local\victory\cache");

        // Reverting back to the original path drops the move marker cleanly.
        write_picks_to(
            &file,
            Some(Path::new(r"E:\JiangChe\engine-home")),
            Some(Path::new(r"C:\Users\me\AppData\Local\victory\cache")),
            None,
            None,
        )
        .unwrap();
        let p3 = read_file(&file).unwrap();
        assert!(p3.move_cache_from.is_empty());
    }
}

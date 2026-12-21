//! Bidirectional sync for `%LOCALAPPDATA%\darner\folders.txt`, shared with the engine
//! (`darner-core/src/folders.rs` / F1 Tools tab).
//!
//! Goals:
//! 1. **When changing the shader cache or Darner data folder in the launcher**:
//!    Immediately write `folders.txt` (with `MOVE_CACHE_FROM` / `MOVE_HOME_FROM`) and pass
//!    `DARNER_CACHE_DIR_PICKED=1` / `DARNER_HOME_PICKED=1` and `DARNER_CACHE_DIR` / `DARNER_HOME`
//!    when launching, so `darner_core::folders::apply()` migrates data off the old drive and cleans
//!    up the old cache instead of being overridden by stale env vars.
//! 2. **When changing either folder in-game via F1 -> Tools**:
//!    The engine applies `folders.txt` on restart; when the game exits or the launcher opens again,
//!    the launcher detects the updated `folders.txt` and syncs it back into `settings.toml` and UI
//!    (preserving pending `MOVE_*_FROM` markers until the engine finishes moving).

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

/// `%LOCALAPPDATA%\darner\folders.txt`.
pub fn file() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA");
    file_in(local.as_deref())
}

pub fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// Parses `folders.txt` (skips comments; last duplicate key wins, matching `darner_core::folders::parse`).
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

/// Case-insensitive path comparison ignoring trailing slashes.
pub fn paths_same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

/// Maps accidental drive-root picks (e.g. `E:\`) to a named subfolder so the root isn't used directly.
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

/// Writes the active `DARNER_HOME` / `DARNER_CACHE_DIR` values to `folders.txt`.
///
/// - If `move_home_from` / `move_cache_from` is `Some(old)` and differs from the new target, records
///   it so `darner_core::folders::apply()` migrates and cleans up the old location on next start.
/// - Preserves any pending `MOVE_*_FROM` marker if the move has not run yet.
/// - Skips rewriting if content is unchanged to avoid bumping mtime needlessly.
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

//! Persistent user folder: saves, keybindings, and F1 settings.
//!
//! These normally live in the package's `engine-home`, so extracting a new package and deleting
//! the old folder wipes hours of progress. This module mirrors them to a stable location:
//! `%LOCALAPPDATA%\JiangChe GTA VI`, independent of install folder.
//!
//! The two folders are mirrored rather than moved: the engine still reads/writes `engine-home`
//! (`VICTORY_HOME`), while the launcher restores newer user files into `engine-home` before launch
//! and snapshots changes back after the game exits.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Mirrored items: save data, keybinds, and F1 settings. Caches and logs are excluded (rebuilt naturally).
const MIRRORED: [&str; 3] = ["data", "bindings.ini", "victory-settings.txt"];

/// User data root: `%LOCALAPPDATA%\JiangChe GTA VI` (independent of game drive).
pub fn root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("JiangChe GTA VI"))
}

/// Engine home: `engine-home` under the app root (`VICTORY_HOME`).
pub fn engine_home(app_root: &Path) -> PathBuf {
    app_root.join("engine-home")
}

/// Before launch: restore items from the user folder when newer than `engine-home` (upgrade, reinstall, or prior crash).
///
/// Compares newest mtime rather than mere existence so factory-default `bindings.ini` never masks user edits.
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
        // Non-destructive incremental merge (copy_tree overwrites older files only); never remove_dir_all
        // on the target data folder, avoiding accidental loss of settings.ini, bindings.ini, or other slots.
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if copy_tree(&source, &target).is_ok() {
            done.push(name.to_string());
        }
    }
    done
}

/// After exit: snapshot `engine-home` into the user folder (copying only changed files).
pub fn snapshot(home: &Path) -> Result<usize, String> {
    let root = root().ok_or("%LOCALAPPDATA% is not set")?;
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

/// Incrementally backs up a directory (e.g. `E:\JiangChe GTA VI\data`) to `%LOCALAPPDATA%\JiangChe GTA VI\<sub_name>`.
pub fn backup_dir_to_root(source: &Path, sub_name: &str) -> Result<usize, String> {
    let root = root().ok_or("%LOCALAPPDATA% is not set")?;
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !source.exists() {
        return Ok(0);
    }
    let target = root.join(sub_name);
    copy_tree(source, &target)
        .map(|n| n as usize)
        .map_err(|e| format!("{}: {e}", source.display()))
}

/// First run: if the user folder has no saves yet, snapshot existing `engine-home` contents immediately
/// so upgrades from older builds are backed up right away.
pub fn first_snapshot(home: &Path) {
    let Some(root) = root() else { return };
    if root.join("data").exists() {
        return;
    }
    let _ = snapshot(home);
}

/// Ensures the user folder exists so players can discover it easily.
pub fn ensure_root() -> Option<PathBuf> {
    let root = root()?;
    let _ = std::fs::create_dir_all(&root);
    Some(root)
}

/// Newest modification time within a file or directory, used to decide which side is fresher.
fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return meta.modified().ok();
    }
    // Never use the directory's own mtime: `fs::copy` preserves file mtimes, while a newly created
    // directory gets "now", making backups look perpetually newer.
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

/// Recursively copies files, skipping unchanged ones (same size and mtime). Returns files copied.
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

/// Same file check (same size, mtime within 2 seconds for FAT timestamp granularity).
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
        assert!(newest(&dir.path().join("nope")).is_none(), "missing path returns None");
        write(&dir.path().join("data/a.sav"), "x");
        let first = newest(&dir.path()).expect("mtime");
        std::thread::sleep(Duration::from_millis(30));
        write(&dir.path().join("data/b.sav"), "y");
        let second = newest(&dir.path()).expect("mtime");
        assert!(second > first, "directory reports newest contained file mtime");
    }

    #[test]
    fn copying_twice_moves_nothing_the_second_time() {
        let dir = tempfile::tempdir().expect("tempdir");
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        write(&from.join("a.sav"), "one");
        write(&from.join("nested/b.sav"), "two");
        assert_eq!(copy_tree(&from, &to).expect("copy"), 2);
        assert_eq!(copy_tree(&from, &to).expect("copy again"), 0, "unchanged files must be skipped");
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
        // `root()` reads %LOCALAPPDATA%, so tests avoid touching the real user folder and test
        // only MIRRORED filtering via the private helper.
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

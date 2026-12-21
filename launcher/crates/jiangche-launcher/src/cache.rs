//! VIctory's shader cache: where it is, and removing it. VIctory keeps the cache in
//! `%LOCALAPPDATA%\victory\cache` (or `VICTORY_CACHE_DIR`); its saves and data live in
//! `victory\data`, which this module never touches.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// The folder name the cache must have for the launcher to delete it.
pub const CACHE_NAME: &str = "cache";

/// Where VIctory's cache is, from the environment values it reads (`VICTORY_CACHE_DIR`, then
/// `LOCALAPPDATA`, then `XDG_CACHE_HOME`, then `HOME/.cache`, as victory-core does).
pub fn cache_dir(
    override_dir: Option<&OsStr>,
    local_app_data: Option<&OsStr>,
    xdg_cache_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    let non_empty = |value: Option<&OsStr>| value.filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = non_empty(override_dir) {
        return Some(dir);
    }
    if let Some(base) = non_empty(local_app_data).or_else(|| non_empty(xdg_cache_home)) {
        return Some(base.join("victory").join(CACHE_NAME));
    }
    non_empty(home).map(|h| h.join(".cache").join("victory").join(CACHE_NAME))
}

/// The cache of the current environment.
// Used by tests and future UI hints; the main UI goes through other `cache_dir` helpers.
#[cfg_attr(not(test), allow(dead_code))]
pub fn current_cache_dir() -> Option<PathBuf> {
    cache_dir(
        std::env::var_os("VICTORY_CACHE_DIR").as_deref(),
        std::env::var_os("LOCALAPPDATA").as_deref(),
        std::env::var_os("XDG_CACHE_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// What `clean_cache` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanOutcome {
    Removed,
    NothingToClean,
}

#[derive(Debug, thiserror::Error)]
pub enum CleanError {
    #[error("Cannot delete \"{0}\". For safety, only directories named \"{CACHE_NAME}\" or containing shaders/pipelines may be deleted.")]
    NotACache(String),
    #[error("Cannot delete \"{0}\": {1}")]
    Io(String, io::Error),
}

/// Deletes the cache folder `dir` and everything in it. Allowed when the folder is named `cache`
/// or visibly contains Darner/VIctory shader cache subfolders (`shaders` / `pipelines`).
pub fn clean_cache(dir: &Path) -> Result<CleanOutcome, CleanError> {
    let named_cache = dir.file_name().is_some_and(|n| n == CACHE_NAME);
    let looks_like_cache = dir.join("shaders").is_dir() || dir.join("pipelines").is_dir();
    if !named_cache && !looks_like_cache {
        return Err(CleanError::NotACache(dir.display().to_string()));
    }
    match std::fs::symlink_metadata(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(CleanOutcome::NothingToClean),
        Err(error) => Err(CleanError::Io(dir.display().to_string(), error)),
        Ok(_) => std::fs::remove_dir_all(dir)
            .map(|()| CleanOutcome::Removed)
            .map_err(|e| CleanError::Io(dir.display().to_string(), e)),
    }
}

/// What is in one cache folder right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheInfo {
    /// The folder itself.
    pub dir: PathBuf,
    /// Total bytes of every file below it.
    pub bytes: u64,
    /// How many files were counted.
    pub files: u64,
    /// Sub-folders worth naming (`shaders`, `pipelines`, and anything else over 1 MB),
    /// largest first: `(name, bytes, files)`.
    pub parts: Vec<(String, u64, u64)>,
    /// `false` when the folder is not there at all (nothing prewarmed yet).
    pub exists: bool,
}

/// Measures the cache folder at `dir`.
///
/// This is the "where did my 20 GB go?" answer: the launcher used to only offer to delete
/// the folder, which left anyone wanting to *look* at it (or clear it by hand) with no way
/// in — the path never appeared anywhere in the UI.
pub fn describe(dir: &Path) -> CacheInfo {
    let mut info = CacheInfo {
        dir: dir.to_path_buf(),
        bytes: 0,
        files: 0,
        parts: Vec::new(),
        exists: dir.is_dir(),
    };
    if !info.exists {
        return info;
    }
    // One pass over the tree, charging each file to the first level under `dir`.
    let mut by_part: std::collections::BTreeMap<String, (u64, u64)> = Default::default();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(here) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&here) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            let size = meta.len();
            info.bytes += size;
            info.files += 1;
            // The first component under `dir`, or "" for files sitting right in it.
            let part = path
                .strip_prefix(dir)
                .ok()
                .and_then(|rel| rel.components().next())
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_default();
            let slot = by_part.entry(part).or_insert((0, 0));
            slot.0 += size;
            slot.1 += 1;
        }
    }
    const MIB: u64 = 1024 * 1024;
    info.parts = by_part
        .into_iter()
        .filter(|(name, (bytes, _))| !name.is_empty() && *bytes >= MIB)
        .map(|(name, (bytes, files))| (name, bytes, files))
        .collect();
    info.parts.sort_by(|a, b| b.1.cmp(&a.1));
    info
}

/// A shader cache directory discovered during a drive scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundCache {
    pub dir: PathBuf,
    pub bytes: u64,
    pub files: u64,
    /// Whether this matches the launcher's currently active cache directory.
    pub is_current: bool,
}

const CACHE_SUBDIRS: &[&str] = &["pipelines", "shaders", "dstorage", "images"];
const CACHE_MARKER_FILES: &[&str] = &[
    "known-pipelines.bin",
    "manifest.txt",
    "manifest.json",
    "pipeline-ledger.txt",
    "warm-state.txt",
    "pipelines.txt",
];

/// Strictly checks whether a directory is a larp/darner/victory shader cache (avoids false positives).
pub fn is_shader_cache_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let has_pipelines = dir.join("pipelines").is_dir();
    let has_shaders = dir.join("shaders").is_dir();
    let has_dstorage = dir.join("dstorage").is_dir();
    let has_images = dir.join("images").is_dir();
    let has_known = dir.join("known-pipelines.bin").is_file();
    (has_pipelines && (has_shaders || has_dstorage || has_images || has_known))
        || (has_shaders && (has_dstorage || has_images || has_known))
}

/// Measures only known shader cache subdirectories and ledger files inside `dir`.
fn measure_cache_only(dir: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut stack = Vec::new();
    for sub in CACHE_SUBDIRS {
        let p = dir.join(sub);
        if p.is_dir() {
            stack.push(p);
        }
    }
    for f in CACHE_MARKER_FILES {
        let p = dir.join(f);
        if let Ok(m) = std::fs::metadata(&p)
            && m.is_file()
        {
            bytes += m.len();
            files += 1;
        }
    }
    while let Some(here) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&here) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// Safely cleans shader cache data inside `dir`:
/// Deletes only known cache subdirectories (`pipelines`/`shaders`/`dstorage`/`images`) and ledger files,
/// never touching game files, saves, or the launcher. Removes the directory itself only if named `cache` and empty afterward.
pub fn clean_cache_safe(dir: &Path) -> Result<CleanOutcome, CleanError> {
    let named_cache = dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(CACHE_NAME));
    if !named_cache && !is_shader_cache_dir(dir) {
        return Err(CleanError::NotACache(dir.display().to_string()));
    }
    if !dir.is_dir() {
        return Ok(CleanOutcome::NothingToClean);
    }
    let mut removed_any = false;
    for sub in CACHE_SUBDIRS {
        let p = dir.join(sub);
        if p.is_dir() {
            std::fs::remove_dir_all(&p)
                .map_err(|e| CleanError::Io(p.display().to_string(), e))?;
            removed_any = true;
        }
    }
    for f in CACHE_MARKER_FILES {
        let p = dir.join(f);
        if p.is_file() {
            std::fs::remove_file(&p)
                .map_err(|e| CleanError::Io(p.display().to_string(), e))?;
            removed_any = true;
        }
    }
    if named_cache {
        let is_empty = std::fs::read_dir(dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false);
        if is_empty {
            let _ = std::fs::remove_dir(dir);
            removed_any = true;
        }
    }
    Ok(if removed_any {
        CleanOutcome::Removed
    } else {
        CleanOutcome::NothingToClean
    })
}

fn norm_key(p: &Path) -> String {
    let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = canon.to_string_lossy().to_string();
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    stripped.trim_end_matches(['\\', '/']).to_ascii_lowercase()
}

fn skip_scan_dir(name: &str) -> bool {
    const SKIP: &[&str] = &[
        "windows",
        "program files",
        "program files (x86)",
        "programdata",
        "$recycle.bin",
        "system volume information",
        "perflogs",
        "recovery",
        "msocache",
        "users",
        "intel",
        "amd",
        "nvidia",
        "steamlibrary",
        "xboxgames",
        "windowsapps",
        "wpSystem",
        ".git",
        "node_modules",
        "target",
    ];
    SKIP.iter().any(|s| s.eq_ignore_ascii_case(name))
}

/// Scans drives (C:-Z:) and common AppData/user directories for leftover shader cache folders.
/// Walks at most 3 levels deep per drive, skipping system folders (typically completes in 1-3 seconds).
pub fn scan_all_caches(current: Option<&Path>, launcher_root: Option<&Path>) -> Vec<FoundCache> {
    let cur_key = current.map(norm_key);
    let mut seen = std::collections::HashSet::<String>::new();
    let mut found = Vec::<FoundCache>::new();

    let mut record = |dir: &Path| {
        if !is_shader_cache_dir(dir) {
            return;
        }
        let key = norm_key(dir);
        if !seen.insert(key.clone()) {
            return;
        }
        let (bytes, files) = measure_cache_only(dir);
        if files == 0 {
            return;
        }
        let is_current = cur_key.as_deref() == Some(key.as_str());
        found.push(FoundCache {
            dir: dir.to_path_buf(),
            bytes,
            files,
            is_current,
        });
    };

    // 1. Current cache directory and launcher directory neighbors
    if let Some(c) = current {
        record(c);
    }
    if let Some(root) = launcher_root {
        record(&root.join("cache"));
        record(&root.join("engine-home").join("cache"));
    }

    // 2. Common %LOCALAPPDATA% locations
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for sub in [
            "larp\\cache",
            "larp",
            "darner\\cache",
            "darner",
            "victory\\cache",
            "victory",
            "AnyXboxX\\cache",
        ] {
            record(&local.join(sub));
        }
    }

    // 3. Shallow directory walker (max_depth levels; stops descending once a cache is found)
    let mut walk = |start: PathBuf, max_depth: usize| {
        let mut stack = vec![(start, 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if is_shader_cache_dir(&dir) {
                record(&dir);
                continue;
            }
            if depth >= max_depth {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(ft) = entry.file_type() else { continue };
                if !ft.is_dir() || ft.is_symlink() {
                    continue;
                }
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with('.') || (depth == 0 && skip_scan_dir(&name_str)) {
                    continue;
                }
                stack.push((entry.path(), depth + 1));
            }
        }
    };

    // 4. User Desktop / Downloads / Documents (depth 3)
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for sub in ["Desktop", "Downloads", "Documents"] {
            let p = profile.join(sub);
            if p.is_dir() {
                walk(p, 3);
            }
        }
    }

    // 5. Shallow scan across C:..Z: (depth 3, covers E:\LaRp, D:\Games\GTA6\cache, etc.)
    for letter in b'C'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        if drive.is_dir() {
            walk(drive, 3);
        }
    }

    found.sort_by(|a, b| b.is_current.cmp(&a.is_current).then_with(|| b.bytes.cmp(&a.bytes)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing directory should not error; just report `exists = false`.
    #[test]
    fn describing_a_missing_cache_says_so() {
        let root = tempfile::tempdir().expect("tempdir");
        let info = describe(&root.path().join("nope"));
        assert!(!info.exists);
        assert_eq!((info.bytes, info.files), (0, 0));
        assert!(info.parts.is_empty());
    }

    /// Total size and file count must match, and subdirectories are sorted largest first.
    #[test]
    fn describing_a_cache_counts_bytes_and_parts() {
        let root = tempfile::tempdir().expect("tempdir");
        let cache = root.path().join("cache");
        std::fs::create_dir_all(cache.join("shaders")).expect("mkdir");
        std::fs::create_dir_all(cache.join("pipelines")).expect("mkdir");
        // shaders: 2 MB
        std::fs::write(cache.join("shaders").join("a.bin"), vec![0u8; 1024 * 1024]).expect("w");
        std::fs::write(cache.join("shaders").join("b.bin"), vec![0u8; 1024 * 1024]).expect("w");
        // pipelines: 3 MB
        std::fs::write(cache.join("pipelines").join("c.bin"), vec![0u8; 3 * 1024 * 1024]).expect("w");
        // Small file at root: 400 bytes, excluded from parts
        std::fs::write(cache.join("note.txt"), vec![0u8; 400]).expect("w");

        let info = describe(&cache);
        assert!(info.exists);
        assert_eq!(info.files, 4);
        assert_eq!(info.bytes, 2 * 1024 * 1024 + 3 * 1024 * 1024 + 400);
        assert_eq!(info.parts.len(), 2, "only subdirectories >= 1 MB are listed");
        assert_eq!(info.parts[0].0, "pipelines", "largest first");
        assert_eq!(info.parts[0].1, 3 * 1024 * 1024);
        assert_eq!(info.parts[1].0, "shaders");
        assert_eq!(info.parts[1].1, 2 * 1024 * 1024);
        assert_eq!(info.parts[1].2, 2);
    }

    #[test]
    fn override_wins_over_local_app_data() {
        let dir = cache_dir(
            Some(OsStr::new("D:\\vc")),
            Some(OsStr::new("C:\\Users\\u\\AppData\\Local")),
            None,
            None,
        );
        assert_eq!(dir, Some(PathBuf::from("D:\\vc")));
    }

    #[test]
    fn default_is_local_app_data_victory_cache() {
        let dir = cache_dir(None, Some(OsStr::new("C:\\L")), None, None);
        assert_eq!(
            dir,
            Some(PathBuf::from("C:\\L").join("victory").join("cache"))
        );
    }

    #[test]
    fn falls_back_to_xdg_then_home_and_empty_values_do_not_count() {
        let xdg = cache_dir(
            Some(OsStr::new("")),
            Some(OsStr::new("")),
            Some(OsStr::new("/x")),
            None,
        );
        assert_eq!(xdg, Some(PathBuf::from("/x").join("victory").join("cache")));
        let home = cache_dir(None, None, None, Some(OsStr::new("/h")));
        assert_eq!(
            home,
            Some(
                PathBuf::from("/h")
                    .join(".cache")
                    .join("victory")
                    .join("cache")
            )
        );
        assert_eq!(cache_dir(None, None, None, None), None);
    }

    #[test]
    fn clean_removes_a_folder_named_cache_with_its_content() {
        let root = tempfile::tempdir().expect("tempdir");
        let cache = root.path().join("cache");
        std::fs::create_dir_all(cache.join("shaders")).expect("mkdir");
        std::fs::write(cache.join("shaders").join("x.bin"), b"x").expect("write");
        assert_eq!(clean_cache(&cache).expect("clean"), CleanOutcome::Removed);
        assert!(!cache.exists());
        assert_eq!(
            clean_cache(&cache).expect("clean"),
            CleanOutcome::NothingToClean
        );
    }

    #[test]
    fn clean_refuses_any_folder_not_named_cache() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        std::fs::create_dir_all(&data).expect("mkdir");
        assert!(matches!(clean_cache(&data), Err(CleanError::NotACache(_))));
        assert!(data.exists(), "a refused folder is left alone");
    }
}

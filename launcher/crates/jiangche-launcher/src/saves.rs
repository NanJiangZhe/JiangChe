//! Saves: location, backup, export, and import ("transfer saves").
//!
//! The engine stores saves in `VICTORY_HOME/data/<host-id>/saves/<slot>/<player>/...`, where the host ID
//! is constant (measured locally as `7952987A`). Users almost always ask: "I brought my save, where does it go?"
//! So this module does three things: find that directory, pack `saves` into a zip / restore from a given zip,
//! and back up the existing saves before importing.
//!
//! All paths follow the engine's own rules (`victory-core/src/config.rs`): wherever `VICTORY_HOME` points,
//! defaulting to `%LOCALAPPDATA%\victory`.

use std::path::{Path, PathBuf};

/// Home folder name (portable: lives inside the app folder).
pub const HOME_FOLDER: &str = "engine-home";
/// Subdirectory where the engine stores saves.
pub const SAVES: &str = "saves";
/// Backups go into `<data>/_saves-backup/<timestamp>`: travels with data without being treated as game data.
const BACKUP_FOLDER: &str = "_saves-backup";

/// Engine home directory: `engine-home` under the app root, or `%LOCALAPPDATA%\victory`.
pub fn home(app_root: &Path, local_app_data: Option<&std::ffi::OsStr>) -> PathBuf {
    let packed = app_root.join(HOME_FOLDER);
    if packed.is_dir() {
        return packed;
    }
    match local_app_data.filter(|v| !v.is_empty()) {
        Some(local) => PathBuf::from(local).join("victory"),
        None => packed,
    }
}

/// `<home>/data`
pub fn data_dir(app_root: &Path, local_app_data: Option<&std::ffi::OsStr>) -> PathBuf {
    home(app_root, local_app_data).join("data")
}

/// Save root for a given data home directory: `<home>/data/<host-id>/saves`.
pub fn root_in_home(home: &Path) -> Option<PathBuf> {
    let data = home.join("data");
    let mut best: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(&data).ok()?.flatten() {
        let saves = entry.path().join(SAVES);
        if !saves.is_dir() {
            continue;
        }
        let files = count_files(&saves);
        if best.as_ref().is_none_or(|(most, _)| files > *most) {
            best = Some((files, saves));
        }
    }
    best.map(|(_, path)| path)
}

/// Save root: `<data>/<host-id>/saves`, or `None` if never played (not yet created).
///
/// When multiple host IDs exist, picks the one with the **most files**: moving PCs/accounts can leave an empty shell behind.
pub fn root(app_root: &Path, local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    root_in_home(&home(app_root, local_app_data))
}

/// Number of files in a directory (used to determine whether saves exist).
pub fn count_files(dir: &Path) -> u64 {
    let mut n = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            n += count_files(&path);
        } else if path.is_file() {
            n += 1;
        }
    }
    n
}

/// Copies the entire `saves` directory to `dest` (creating `dest/saves`), returning the file count.
pub fn export(root: &Path, dest: &Path) -> Result<u64, String> {
    let target = dest.join(SAVES);
    if target.exists() {
        return Err(format!("{} already contains saves; pick another folder", dest.display()));
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    copy_tree(root, &target).map_err(|e| e.to_string())
}

/// Packs `saves` into a zip archive (`dest` is a file such as `my-saves.zip`), returning the file count.
pub fn export_zip(root: &Path, dest: &Path) -> Result<u64, String> {
    let file = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut n = 0;
    for (path, rel) in walk(root) {
        let name = format!("{SAVES}/{}", rel.to_string_lossy().replace('\\', "/"));
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        let mut source = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        std::io::copy(&mut source, &mut zip).map_err(|e| format!("{}: {e}", path.display()))?;
        n += 1;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(n)
}

/// Backs up current saves to `<data>/_saves-backup/<timestamp>` before importing, returning the backup directory.
pub fn backup(root: &Path) -> Result<PathBuf, String> {
    let data = root
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "Invalid save directory layout".to_string())?;
    let stamp = stamp_now();
    let target = data.join(BACKUP_FOLDER).join(&stamp);
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    copy_tree(root, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Backup folder name: `20261129-1800` (local time, using our own civil-date math to avoid a date crate).
fn stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (date, time) = civil(secs + 8 * 3600); // UTC+8
    let (year, month, day) = date;
    let (hour, minute) = time;
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}")
}

/// Unix seconds -> ((year, month, day), (hour, minute)), proleptic Gregorian from 1970 (Howard Hinnant's algorithm).
fn civil(secs: u64) -> ((i64, u32, u32), (u32, u32)) {
    let days = (secs / 86_400) as i64;
    let time = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { y + 1 } else { y };
    ((year, month, day), ((time / 3600) as u32, (time % 3600 / 60) as u32))
}

/// Imports saves from an external source: `src` may be a directory or a zip file.
///
/// Supports standard `saves/` folders, nested `saves/` folders, directories containing 16-hex-digit user slots
/// (such as `0009000000000001`), or a single slot folder selected directly.
/// Found saves are **merged** in (overwriting same-named files while preserving other slots). Returns files written.
pub fn import(root: &Path, src: &Path) -> Result<u64, String> {
    if src.is_dir() {
        return import_dir(root, src);
    }
    let temp = std::env::temp_dir().join(format!("jiangche-saves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
    let outcome = extract_zip(src, &temp).and_then(|()| import_dir(root, &temp));
    let _ = std::fs::remove_dir_all(&temp);
    outcome
}

/// Engine default active XUID (matches `larp-hle::modules::xuser::XUID`).
const DEFAULT_XUID: &str = "0009000000000001";

/// Returns whether the directory directly contains `v<number>` version subdirs (an XGameSave container directory).
fn is_container_dir(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let p = e.path();
            if !p.is_dir() {
                return false;
            }
            p.file_name().is_some_and(|n| {
                let s = n.to_string_lossy();
                s.starts_with('v')
                    && s.len() > 1
                    && s[1..].chars().all(|c| c.is_ascii_digit())
            })
        })
    })
}

/// Clears existing old `v<number>` dirs in the target container before writing a new container:
/// XGameSave always prefers the highest `v<N>`; if the old save is `v15` and the imported one is `v3`,
/// merging alone would make the engine keep loading `v15` and ignore the import.
fn clear_version_dirs(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir()
            && p.file_name().is_some_and(|n| {
                let s = n.to_string_lossy();
                s.starts_with('v')
                    && s.len() > 1
                    && s[1..].chars().all(|c| c.is_ascii_digit())
            })
        {
            let _ = std::fs::remove_dir_all(&p);
        }
    }
}

/// Walks all container directories in `src`, clears old `v<N>` under the matching container in `dst`, then copies.
fn copy_tree_replacing_containers(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if is_container_dir(&dir) {
            if let Ok(rel) = dir.strip_prefix(src) {
                let target_container = if rel.as_os_str().is_empty() {
                    dst.to_path_buf()
                } else {
                    dst.join(rel)
                };
                if target_container.is_dir() {
                    clear_version_dirs(&target_container);
                }
            }
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                }
            }
        }
    }
    copy_tree(src, dst)
}

/// If `src` only contains non-default XUIDs (e.g. `00090123456789AB` exported from another account/console),
/// mirrors a copy to the default `0009000000000001` that `larp` reads so it shows up immediately in game.
fn mirror_foreign_xuid_to_default(src: &Path, root: &Path) -> std::io::Result<()> {
    let Ok(entries) = std::fs::read_dir(src) else {
        return Ok(());
    };
    let mut slots: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && is_slot_folder_name(p) && count_files(p) > 0)
        .collect();
    if slots.is_empty() {
        return Ok(());
    }
    let has_default = slots.iter().any(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(DEFAULT_XUID))
    });
    if has_default {
        return Ok(());
    }
    slots.sort_by_key(|p| std::cmp::Reverse(count_files(p)));
    let default_slot = root.join(DEFAULT_XUID);
    let _ = copy_tree_replacing_containers(&slots[0], &default_slot)?;
    Ok(())
}

/// Searches downward for a parent directory directly containing SCID directories (subdirs with `v<N>` containers), handling loose saves without `saves/0009...`.
fn find_scid_parent(dir: &Path) -> Option<PathBuf> {
    for depth in 0..8 {
        let mut level = vec![dir.to_path_buf()];
        for _ in 0..depth {
            level = level
                .into_iter()
                .flat_map(|d| {
                    std::fs::read_dir(&d)
                        .map(|es| {
                            es.flatten()
                                .map(|e| e.path())
                                .filter(|p| p.is_dir())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                })
                .collect();
        }
        for candidate in level {
            // `candidate` is an SCID directory (its subdirs are containers holding v<N>)
            let has_container_child = std::fs::read_dir(&candidate).is_ok_and(|es| {
                es.flatten()
                    .any(|e| e.path().is_dir() && is_container_dir(&e.path()))
            });
            if has_container_child && count_files(&candidate) > 0 {
                return candidate.parent().map(Path::to_path_buf).or(Some(candidate));
            }
        }
    }
    None
}

fn import_dir(root: &Path, src: &Path) -> Result<u64, String> {
    // Case 1: user directly selected a single 16-hex slot folder (e.g. `0009000000000001` or another XUID)
    if is_slot_folder_name(src) && count_files(src) > 0 {
        let slot_name = src.file_name().unwrap();
        let dest = root.join(slot_name);
        std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let n = copy_tree_replacing_containers(src, &dest).map_err(|e| e.to_string())?;
        if !slot_name.to_string_lossy().eq_ignore_ascii_case(DEFAULT_XUID) {
            let default_dest = root.join(DEFAULT_XUID);
            let _ = copy_tree_replacing_containers(src, &default_dest);
        }
        return Ok(n);
    }
    // Case 2: standard `saves/` or directory containing 16-hex XUID slot folders
    if let Some(from) = find_saves(src) {
        let n = copy_tree_replacing_containers(&from, root).map_err(|e| e.to_string())?;
        let _ = mirror_foreign_xuid_to_default(&from, root);
        return Ok(n);
    }
    // Case 3: loose SCID/container saves (no `saves/` or `0009000000000001/` wrapper); place into the default XUID slot
    if let Some(scid_parent) = find_scid_parent(src) {
        let default_dest = root.join(DEFAULT_XUID);
        std::fs::create_dir_all(&default_dest)
            .map_err(|e| format!("{}: {e}", default_dest.display()))?;
        return copy_tree_replacing_containers(&scid_parent, &default_dest)
            .map_err(|e| e.to_string());
    }
    Err(format!(
        "No valid saves found in {} (expected a saves folder, 16-hex slot directory, or v1/v2 container directory)",
        src.display()
    ))
}

/// Extracts a zip to `dest` (regular files only, skips directories, rejects `..`, handles backslashes and leading slashes).
fn extract_zip(src: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", src.display()))?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let rel = match entry.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => {
                let normalized = entry.name().replace('\\', "/");
                let trimmed = normalized.trim_start_matches('/');
                let mut safe = PathBuf::new();
                let mut bad = false;
                for comp in Path::new(trimmed).components() {
                    match comp {
                        std::path::Component::Normal(c) => safe.push(c),
                        std::path::Component::CurDir => {}
                        _ => {
                            bad = true;
                            break;
                        }
                    }
                }
                if bad || safe.as_os_str().is_empty() {
                    continue;
                }
                safe
            }
        };
        let out = dest.join(rel);
        if entry.is_dir() {
            let _ = std::fs::create_dir_all(&out);
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut target = std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        std::io::copy(&mut entry, &mut target).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(())
}

/// Finds the saves directory in `dir`: either `dir` itself or a `saves` folder up to five levels deep.
pub fn find_saves(dir: &Path) -> Option<PathBuf> {
    let named = dir
        .file_name()
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case(SAVES))
        .unwrap_or(false);
    if named && count_files(dir) > 0 {
        return Some(dir.to_path_buf());
    }
    // Also accept a bare slot folder with no `saves` parent (e.g. `0009000000000001` shared directly).
    if looks_like_slot(dir) {
        return Some(dir.to_path_buf());
    }
    for depth in 0..8 {
        let mut level = vec![dir.to_path_buf()];
        for _ in 0..depth {
            level = level
                .into_iter()
                .flat_map(|dir| {
                    std::fs::read_dir(&dir)
                        .map(|entries| {
                            entries
                                .flatten()
                                .map(|entry| entry.path())
                                .filter(|path| path.is_dir())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                })
                .collect();
        }
        for candidate in level {
            let Some(name) = candidate.file_name() else {
                continue;
            };
            if name.to_string_lossy().eq_ignore_ascii_case(SAVES) && count_files(&candidate) > 0 {
                return Some(candidate);
            }
            if looks_like_slot(&candidate) && count_files(&candidate) > 0 {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_slot_folder_name(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| {
        let s = n.to_string_lossy();
        s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit())
    })
}

/// Slot directory pattern: `0009000000000001` (16 hex digits).
fn looks_like_slot(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.path().is_dir() && is_slot_folder_name(&entry.path()))
    })
}

/// Lists all files under `src` along with their relative paths.
fn walk(src: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let rel = path.strip_prefix(src).unwrap_or(&path).to_path_buf();
                out.push((path, rel));
            }
        }
    }
    out.sort();
    out
}

/// Recursively copies `src` into `dst` (overwriting same-named files while keeping other files in `dst`), returning files written.
pub fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<u64> {
    std::fs::create_dir_all(dst)?;
    let mut written = 0;
    for (path, rel) in walk(src) {
        let target = dst.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&path, &target)?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }

    /// Creates an engine-like directory: `data/7952987A/saves/0009000000000001/<player>/v1/0`
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("engine-home/data/7952987A/saves");
        write(&root.join("0009000000000001/0000-0000/Player/v93/0"), "save");
        (dir, root)
    }

    #[test]
    fn the_saves_folder_is_found_under_the_engine_home() {
        let (dir, root) = fixture();
        let app = dir.path();
        assert_eq!(root_of(app), Some(root.clone()));
        assert_eq!(count_files(&root), 1);
    }

    fn root_of(app: &Path) -> Option<PathBuf> {
        root(app, None)
    }

    #[test]
    fn without_a_packed_home_the_default_place_is_used() {
        let dir = tempfile::tempdir().expect("tempdir");
        let local = dir.path().join("Local");
        let path = home(dir.path(), Some(local.as_os_str()));
        assert!(path.ends_with("victory"), "{}", path.display());
        assert!(!path.starts_with(dir.path().join(HOME_FOLDER)));
    }

    #[test]
    fn an_export_zip_holds_the_trees_and_reads_back() {
        let (dir, root) = fixture();
        let zip_path = dir.path().join("my-saves.zip");
        let n = export_zip(&root, &zip_path).expect("export");
        assert_eq!(n, 1);
        assert!(zip_path.is_file());

        // Clear saves and import them back.
        std::fs::remove_dir_all(&root).expect("remove");
        let n = import(&root, &zip_path).expect("import");
        assert_eq!(n, 1);
        assert!(root.join("0009000000000001/0000-0000/Player/v93/0").is_file());
    }

    #[test]
    fn importing_a_folder_finds_the_saves_inside_it() {
        let (dir, root) = fixture();
        let friend = dir.path().join("friend/JiangChe GTA VI/engine-home/data/9ABCDEF0/saves");
        write(&friend.join("0009000000000001/aaaa/Player/v1/0"), "other");
        let n = import(&root, &dir.path().join("friend")).expect("import");
        assert_eq!(n, 1);
        assert!(root.join("0009000000000001/aaaa/Player/v1/0").is_file());
        assert!(
            root.join("0009000000000001/0000-0000/Player/v93/0").is_file(),
            "import should merge without deleting the original slot"
        );
    }

    #[test]
    fn a_folder_that_is_only_a_slot_is_accepted() {
        let (dir, root) = fixture();
        let slot = dir.path().join("loose/0009000000000002");
        write(&slot.join("b/Player/v1/0"), "slot");
        import(&root, &dir.path().join("loose")).expect("import");
        assert!(root.join("0009000000000002/b/Player/v1/0").is_file());
        // Foreign XUIDs are automatically mirrored to default slot 0009000000000001 so larp can read them.
        assert!(root.join("0009000000000001/b/Player/v1/0").is_file());
    }

    #[test]
    fn importing_lower_version_replaces_higher_version_in_same_container() {
        let (dir, root) = fixture();
        // Existing container has v93; importing v3 must clear old v93 or XGameSave keeps reading v93.
        let incoming = dir.path().join("incoming/saves");
        write(&incoming.join("0009000000000001/0000-0000/Player/v3/0"), "new-save");
        import(&root, &incoming).expect("import");
        assert!(root.join("0009000000000001/0000-0000/Player/v3/0").is_file());
        assert!(!root.join("0009000000000001/0000-0000/Player/v93").exists());
    }

    #[test]
    fn importing_bare_scid_folder_without_xuid_wrapper_works() {
        let (dir, root) = fixture();
        let bare = dir.path().join("bare-save/00000000-0000-0000-0000-00007952987a/PGTA5~abcd/v2/0");
        write(&bare, "scid-save");
        import(&root, &dir.path().join("bare-save")).expect("import");
        assert!(
            root.join("0009000000000001/00000000-0000-0000-0000-00007952987a/PGTA5~abcd/v2/0")
                .is_file()
        );
    }

    #[test]
    fn a_zip_without_saves_says_so() {
        let (dir, root) = fixture();
        let empty = dir.path().join("empty.zip");
        let file = std::fs::File::create(&empty).expect("create");
        zip::ZipWriter::new(file).finish().expect("finish");
        let error = import(&root, &empty).expect_err("no saves inside");
        assert!(error.contains("saves"), "{error}");
    }

    #[test]
    fn a_backup_lands_beside_the_data() {
        let (dir, root) = fixture();
        let backup = backup(&root).expect("backup");
        assert!(backup.starts_with(dir.path().join("engine-home/data")));
        assert_eq!(count_files(&backup), 1);
    }

    /// Backup directory name should look like `20261129-1800` so users recognize the date at a glance.
    #[test]
    fn the_backup_stamp_reads_as_a_date() {
        let stamp = stamp_now();
        assert_eq!(stamp.len(), 13, "{stamp}");
        assert_eq!(&stamp[8..9], "-");
        let (year, month, day) = (
            stamp[..4].parse::<u32>().expect("year"),
            stamp[4..6].parse::<u32>().expect("month"),
            stamp[6..8].parse::<u32>().expect("day"),
        );
        assert!((2024..2100).contains(&year), "{stamp}");
        assert!((1..=12).contains(&month), "{stamp}");
        assert!((1..=31).contains(&day), "{stamp}");
    }

    /// Spot-check known timestamps to verify the Gregorian calendar conversion.
    #[test]
    fn the_civil_date_of_known_timestamps() {
        assert_eq!(civil(0).0, (1970, 1, 1));
        assert_eq!(civil(1_700_000_000).0, (2023, 11, 14));
        assert_eq!(civil(86_399).1, (23, 59));
    }
}

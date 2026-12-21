//! 存档：在哪、备份、导出、导入（「移植存档」）。
//!
//! 引擎把存档放在 `VICTORY_HOME/data/<主机号>/saves/<槽位>/<玩家>/…`，主机号是常量
//! （本机实测 `7952987A`）。玩家的问题几乎都是同一句：「我把存档带过来了，放哪？」
//! 所以这里做三件事：找到那个目录、把整个 `saves` 打包成一个 zip / 从别人给的 zip 装回来、
//! 装之前先备份自己那份。
//!
//! 所有路径都是引擎自己的规则（`victory-core/src/config.rs`）：`VICTORY_HOME` 指哪就在哪，
//! 没设就是 `%LOCALAPPDATA%\victory`。

use std::path::{Path, PathBuf};

/// 家目录名（整包可搬：放在软件自己的文件夹里）。
pub const HOME_FOLDER: &str = "engine-home";
/// 引擎记存档的子目录。
pub const SAVES: &str = "saves";
/// 备份放在 `<data>/_saves-backup/<时间>`：跟着数据一起走，又不会被当成游戏数据。
const BACKUP_FOLDER: &str = "_saves-backup";

/// 引擎的「家」：软件目录下的 `engine-home`，否则 `%LOCALAPPDATA%\victory`。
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

/// 给定数据家目录时的存档根：`<home>/data/<主机号>/saves`。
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

/// 存档根：`<data>/<主机号>/saves`，`None` = 一局都没玩过（还没建）。
///
/// 多个主机号时取**文件最多**的那个：换过机器/换过账号会多出一个空壳，取空的等于没找到。
pub fn root(app_root: &Path, local_app_data: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    root_in_home(&home(app_root, local_app_data))
}

/// 目录里文件的个数（存档的「有没有东西」只看这个）。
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

/// 把 `saves` 整个复制到 `dest`（自动新建 `dest/saves`），返回复制的文件数。
pub fn export(root: &Path, dest: &Path) -> Result<u64, String> {
    let target = dest.join(SAVES);
    if target.exists() {
        return Err(format!("{} 里已经有 saves 了，换个地方", dest.display()));
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    copy_tree(root, &target).map_err(|e| e.to_string())
}

/// 把 `saves` 打包成一个 zip（`dest` 是文件，如 `我的存档.zip`），返回文件数。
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

/// 导入之前把现在这份复制到 `<data>/_saves-backup/<时间>`，返回备份目录。
pub fn backup(root: &Path) -> Result<PathBuf, String> {
    let data = root
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "存档目录不对劲".to_string())?;
    let stamp = stamp_now();
    let target = data.join(BACKUP_FOLDER).join(&stamp);
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    copy_tree(root, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// 备份目录名：`20261129-1800`（本地时间，没有时间库就自己算公历）。
fn stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (date, time) = civil(secs + 8 * 3600); // 东八区
    let (year, month, day) = date;
    let (hour, minute) = time;
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}")
}

/// Unix 秒 → ((年, 月, 日), (时, 分))，公历，从 1970 起算（Howard Hinnant 的算法）。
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

/// 从「别人给的」东西里导入：`src` 可以是文件夹，也可以是 zip。
///
/// 找 `saves` 的办法：支持标准 `saves/` 目录、嵌套多层的 `saves/` 或包含 16 位十六进制用户槽位
/// （如 `0009000000000001`）的任意目录，甚至直接选中的单个槽位文件夹本身。
/// 找到就**合并**进来（同名覆盖，别的槽位保留）。返回值是写进去的文件数。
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

/// 引擎默认活跃 XUID（与 `larp-hle::modules::xuser::XUID` 一致）。
const DEFAULT_XUID: &str = "0009000000000001";

/// 目录里是否直接包含 `v<数字>` 版本子目录（即一个 XGameSave 容器目录）。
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

/// 在写入新容器前，清理目标容器里已有的旧 `v<数字>` 目录：
/// XGameSave 永远优先读取版本号最大的 `v<N>`，如果旧存档是 `v15`、导入的是 `v3`，
/// 仅合并写入会导致引擎继续加载旧 `v15` 而完全无视导入的存档。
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

/// 遍历 `src` 中的所有容器目录，并在 `dst` 对应容器下先清理旧 `v<N>`，再整体复制。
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

/// 若 `src` 根下只有非默认 XUID（例如别人账号/主机导出的 `00090123456789AB`），
/// 额外镜像一份到 `larp` 固定读取的 `0009000000000001`，确保进游戏立刻识别。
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

/// 向下查找直接包含 SCID 目录（子目录里含 `v<N>` 容器）的父目录，兼容未包 `saves/0009...` 的散装存档。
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
            // candidate 是 SCID 目录（其子目录为 container，含 v<N>）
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
    // 情况 1：用户直接选中了单个 16 位槽位文件夹本身（如 `0009000000000001` 或其他 XUID）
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
    // 情况 2：标准 `saves/` 或含 16 位十六进制 XUID 槽位的目录
    if let Some(from) = find_saves(src) {
        let n = copy_tree_replacing_containers(&from, root).map_err(|e| e.to_string())?;
        let _ = mirror_foreign_xuid_to_default(&from, root);
        return Ok(n);
    }
    // 情况 3：散装 SCID / 容器存档（没有 `saves/` 也没有 `0009000000000001/` 外壳），自动落进默认 XUID 槽位
    if let Some(scid_parent) = find_scid_parent(src) {
        let default_dest = root.join(DEFAULT_XUID);
        std::fs::create_dir_all(&default_dest)
            .map_err(|e| format!("{}: {e}", default_dest.display()))?;
        return copy_tree_replacing_containers(&scid_parent, &default_dest)
            .map_err(|e| e.to_string());
    }
    Err(format!(
        "{} 里没找到有效存档（应包含 saves 文件夹、16 位十六进制槽位目录或 v1/v2 容器目录）",
        src.display()
    ))
}

/// 解开一个 zip 到 `dest`（只认普通文件，跳过目录项，防 `..`，兼容反斜杠/前导斜杠）。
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

/// `dir` 里的存档目录：自己就是，或者往下五层以内有一个叫 `saves` 的目录。
pub fn find_saves(dir: &Path) -> Option<PathBuf> {
    let named = dir
        .file_name()
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case(SAVES))
        .unwrap_or(false);
    if named && count_files(dir) > 0 {
        return Some(dir.to_path_buf());
    }
    // 没有 saves 这一层、直接就是槽位目录（有人只发了 `0009000000000001`）：也认。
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

/// 槽位目录长这样：`0009000000000001`（全十六进制、16 位）。
fn looks_like_slot(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.path().is_dir() && is_slot_folder_name(&entry.path()))
    })
}

/// `src` 下的所有文件，以及相对路径。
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

/// 把 `src` 整个复制进 `dst`（同名覆盖，`dst` 里别的文件保留），返回写的文件数。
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

    /// 造一个和引擎一样的目录：`data/7952987A/saves/0009000000000001/<玩家>/v1/0`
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

        // 清空存档再导回来。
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
            "导入是合并，别把原来的槽位删了"
        );
    }

    #[test]
    fn a_folder_that_is_only_a_slot_is_accepted() {
        let (dir, root) = fixture();
        let slot = dir.path().join("loose/0009000000000002");
        write(&slot.join("b/Player/v1/0"), "slot");
        import(&root, &dir.path().join("loose")).expect("import");
        assert!(root.join("0009000000000002/b/Player/v1/0").is_file());
        // 外来 XUID 自动镜像到默认槽位 0009000000000001，确保 larp 能读到。
        assert!(root.join("0009000000000001/b/Player/v1/0").is_file());
    }

    #[test]
    fn importing_lower_version_replaces_higher_version_in_same_container() {
        let (dir, root) = fixture();
        // 原来已有 v93；导入同名容器的 v3 时必须清掉旧 v93，否则 XGameSave 会继续读 v93。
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

    /// 备份目录名要像 `20261129-1800`：玩家要能一眼认出是哪天的。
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

    /// 已知几个时间点对一对，免得公历算法写歪。
    #[test]
    fn the_civil_date_of_known_timestamps() {
        assert_eq!(civil(0).0, (1970, 1, 1));
        assert_eq!(civil(1_700_000_000).0, (2023, 11, 14));
        assert_eq!(civil(86_399).1, (23, 59));
    }
}

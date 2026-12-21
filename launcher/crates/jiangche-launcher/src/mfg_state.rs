//! MFG 解锁器的崩溃残留。
//!
//! 解锁器把 bridge 状态写在 `bin\` 下的临时文件里。上一次崩溃（已知：0xC000001D 非法指令）
//! 留下的 `*.status.json.tmp`、`*.hang.dmp` 会让下一次加载卡在 bridge status——表现就是
//! 「点了启动没反应、进程 0 CPU 也不出窗口」。启动前把这些挪进 `bin\_mfgstate_bad\`，
//! 让解锁器从干净状态开始；`RTXMFG-Universal.status.json` 本身是有效状态，不动。

use std::path::{Path, PathBuf};

/// 残留挪到这里：留着现场，又不影响下一次启动。
pub const BAD_FOLDER: &str = "_mfgstate_bad";

/// 是不是崩溃残留：解锁器的半截临时文件，或者任何内存转储。
pub fn is_residue(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (lower.ends_with(".tmp") && lower.contains("status")) || lower.ends_with(".dmp")
}

/// 把 `bin` 下的残留挪进 `bin\_mfgstate_bad\`，返回挪了几个。目录不存在就当 0。
pub fn sweep(bin: &Path) -> std::io::Result<usize> {
    let Ok(entries) = std::fs::read_dir(bin) else {
        return Ok(0);
    };
    let mut moved = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_residue(&name) {
            continue;
        }
        let bad = bin.join(BAD_FOLDER);
        std::fs::create_dir_all(&bad)?;
        let target = free_name(&bad, &name);
        std::fs::rename(&path, &target)?;
        moved += 1;
    }
    Ok(moved)
}

/// `folder\name`，被占用就加 `-1`、`-2`……不覆盖上一次的现场。
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    for n in 1..1000 {
        let candidate = folder.join(format!("{name}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::write(path, b"x").expect("write");
    }

    #[test]
    fn crash_residue_is_moved_and_real_state_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bin = dir.path();
        touch(&bin.join("RTXMFG-Universal.status.json.tmp"));
        touch(&bin.join("0x1234.hang.dmp"));
        touch(&bin.join("RTXMFG-Universal.status.json"));
        touch(&bin.join("victory.exe"));
        touch(&bin.join("notes.tmp"));

        assert_eq!(sweep(bin).expect("sweep"), 2);
        let bad = bin.join(BAD_FOLDER);
        assert!(bad.join("RTXMFG-Universal.status.json.tmp").is_file());
        assert!(bad.join("0x1234.hang.dmp").is_file());
        // 有效状态、程序本体、无关的 .tmp 都不动。
        assert!(bin.join("RTXMFG-Universal.status.json").is_file());
        assert!(bin.join("victory.exe").is_file());
        assert!(bin.join("notes.tmp").is_file());
        // 第二次没有可挪的。
        assert_eq!(sweep(bin).expect("sweep again"), 0);
    }

    #[test]
    fn a_second_residue_of_the_same_name_does_not_overwrite_the_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bin = dir.path();
        touch(&bin.join("a.hang.dmp"));
        assert_eq!(sweep(bin).expect("first"), 1);
        touch(&bin.join("a.hang.dmp"));
        assert_eq!(sweep(bin).expect("second"), 1);
        let bad = bin.join(BAD_FOLDER);
        assert!(bad.join("a.hang.dmp").is_file());
        assert!(bad.join("a.hang.dmp-1").is_file());
    }

    #[test]
    fn a_missing_bin_folder_is_not_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(sweep(&dir.path().join("nope")).expect("sweep"), 0);
    }

    #[test]
    fn only_unlocker_temp_files_and_dumps_count_as_residue() {
        assert!(is_residue("RTXMFG-Universal.status.json.tmp"));
        assert!(is_residue("x.HANG.DMP"));
        assert!(!is_residue("RTXMFG-Universal.status.json"));
        assert!(!is_residue("random.tmp"));
        assert!(!is_residue("victory.exe"));
    }
}

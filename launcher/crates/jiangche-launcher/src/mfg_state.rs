//! Crash residue left by the MFG unlocker.
//!
//! The unlocker writes bridge status to temporary files under `bin\`. Leftover
//! `*.status.json.tmp` and `*.hang.dmp` files from a prior crash (known: 0xC000001D illegal
//! instruction) can stall the next load on bridge status - appearing as "clicked Launch,
//! nothing happens, 0% CPU, no window". Before launching, move these into `bin\_mfgstate_bad\`
//! so the unlocker starts from a clean state. `RTXMFG-Universal.status.json` itself is valid
//! state and is left untouched.

use std::path::{Path, PathBuf};

/// Residue is moved here to preserve crash evidence without blocking the next launch.
pub const BAD_FOLDER: &str = "_mfgstate_bad";

/// Whether a filename is crash residue: partial unlocker temp files or any memory dump.
pub fn is_residue(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (lower.ends_with(".tmp") && lower.contains("status")) || lower.ends_with(".dmp")
}

/// Moves residue under `bin` into `bin\_mfgstate_bad\`, returning the count moved.
/// Returns 0 if the directory does not exist.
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

/// `folder\name`, appending `-1`, `-2`, ... if taken so previous evidence is never overwritten.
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
        // Valid state, the executable itself, and unrelated .tmp files remain untouched.
        assert!(bin.join("RTXMFG-Universal.status.json").is_file());
        assert!(bin.join("victory.exe").is_file());
        assert!(bin.join("notes.tmp").is_file());
        // Nothing left to move on the second pass.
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

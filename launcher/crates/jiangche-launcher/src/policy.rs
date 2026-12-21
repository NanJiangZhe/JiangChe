//! The engine's "source tree" marker (`.victory-root`) prevents it from writing game data.
//!
//! The engine enforces a rule: game data (saves, converted assets, crash dumps) must not live
//! inside its own source tree. It checks parent directories of the data folder for a `.victory-root`
//! marker file; if found, it refuses to start with `refusing to use ... it is inside the VIctory source tree`
//! and exits with code 1.
//!
//! Real incident (2026-11-29, RTX 5090 user report): extracting the package accidentally included
//! the source-tree marker at the root, causing an immediate exit on launch with only a terse
//! refusal message in the log. Normal players wouldn't know to look for a hidden file, so the
//! launcher moves it aside before each launch and logs what it did.

use std::path::{Path, PathBuf};

/// Marker file name.
pub const MARKER: &str = ".victory-root";
/// Renamed target: preserves evidence and lets users move it back if desired.
pub const MOVED: &str = ".victory-root.moved-by-launcher";

/// Checks whether the marker exists in the launcher's own directory.
pub fn stray(dir: &Path) -> Option<PathBuf> {
    let marker = dir.join(MARKER);
    marker.is_file().then_some(marker)
}

/// Moves the marker to [`MOVED`] in the same directory; returns `Ok(None)` if absent.
pub fn move_marker(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let Some(marker) = stray(dir) else {
        return Ok(None);
    };
    let target = free_name(dir, MOVED);
    std::fs::rename(&marker, &target)?;
    Ok(Some(target))
}

/// Appends `-2`, `-3`, etc. when the target name already exists.
fn free_name(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(base);
    if !first.exists() {
        return first;
    }
    for n in 2..100 {
        let candidate = dir.join(format!("{base}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{base}-{}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stray_marker_is_moved_out_of_the_way() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(move_marker(dir.path()).expect("no marker").is_none());

        std::fs::write(dir.path().join(MARKER), b"").expect("write");
        assert!(stray(dir.path()).is_some());
        let moved = move_marker(dir.path()).expect("moved").expect("a path");
        assert!(moved.exists());
        assert!(!dir.path().join(MARKER).exists());
        assert!(stray(dir.path()).is_none());
    }

    #[test]
    fn moving_twice_keeps_both_copies() {
        let dir = tempfile::tempdir().expect("tempdir");
        for _ in 0..2 {
            std::fs::write(dir.path().join(MARKER), b"").expect("write");
            move_marker(dir.path()).expect("moved");
        }
        assert!(dir.path().join(MOVED).exists());
        assert!(dir.path().join(format!("{MOVED}-2")).exists());
    }
}

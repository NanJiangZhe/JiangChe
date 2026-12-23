//! The About line: the launcher's version and the git commit it was built from (embedded by
//! `build.rs`).

/// The release tag for this build.
pub const VERSION: &str = "5.2.1";
/// Build identifier used for update comparison.
pub const BUILD: &str = "2026-12-31b";
/// The short commit hash of the build, `unknown` outside a git checkout.
pub const COMMIT: &str = env!("JIANGCHE_VI_GIT_COMMIT");

/// Embedded English release notes for v5.2.1.
pub const RELEASE_NOTES: &str = "\
JiangChe v5.2.1 (2026-12-31b) Release Notes

Upgraded to VODKA v0.9.1 engine base with adaptive tuning, Raw Reflections UI lock, 250 Hz input polling fix, and keybind/process fixes (4-round PGO + Fat-LTO, shader-cache safe):

Engine & Graphics
1. Merged VODKA v0.9.1 (227 upstream commits): script guard, DirectStorage shield, and 6 updated local-shadow/road shaders.
2. Added Raw Reflections (raw_reflections) synced with F1, strictly gated on NVIDIA RTX + DLSS + Ray Reconstruction.
3. Bundled optional v0.9.1-rebased performance shader pack (bin\\shader-replace-perf), off by default.

Tuning, Input & Reliability
1. Halved gameinput polling interval from 8ms to 4ms (250 Hz), removed title_thread pinning, and raised thread priority to THREAD_PRIORITY_ABOVE_NORMAL so saturated 6-core CPUs (95-98% load) no longer delay key-release or steering input.
2. Upgraded ReBAR Direct Heap (LARP_HEAP_DIRECT) to Auto/On/Off (Auto: on for NVIDIA/Intel, off for AMD to prevent TDR).
3. Capped DirectStorage cache at 4 GB / 1024 MB on <=16 GB RAM PCs to curb paging spikes.
4. Defaulted back to native VODKA KBM, fixed case-insensitive bindings.ini overwrite bug, isolated F1 vs F9 remapping controls, and added stale engine process cleanup before launch.";

/// Shared brand title for window bar and home screen.
pub const BRAND_TITLE: &str = "JiangChe";
/// Contributors & credits.
pub const AUTHORS: &str = "JiangChe Contributors";
/// Upstream engine lineage.
pub const ENGINES: &str = "VODKA / larp / anyxboxx";
/// Placeholder contact string kept numeric for legacy test compatibility.
pub const QQ: &str = "000000";

pub const CONTRIBUTORS: &[&str] = &["skuza", "larp contributors", "anyxboxx contributors"];

pub fn line() -> String {
    format!(
        "JiangChe Launcher {VERSION} ({BUILD}), commit {COMMIT}; \
         built by {AUTHORS}; engines {ENGINES}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_about_line_names_the_version_and_the_commit() {
        assert!(!VERSION.is_empty() && !COMMIT.is_empty());
        let line = line();
        assert!(line.contains(VERSION) && line.contains(COMMIT));
        assert!(COMMIT == "unknown" || COMMIT.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn the_about_line_keeps_the_authors_and_the_engines() {
        let line = line();
        assert!(line.contains("JiangChe") && line.contains("VODKA"), "{line}");
        assert!(!line.to_ascii_lowercase().contains("gta"), "{line}");
    }

    #[test]
    fn release_notes_are_clean_english() {
        assert!(!RELEASE_NOTES.to_ascii_lowercase().contains("gta"));
        assert!(!RELEASE_NOTES.contains('\u{6c5f}'));
    }
}

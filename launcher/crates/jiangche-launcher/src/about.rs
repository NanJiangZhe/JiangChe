//! The About line: the launcher's version and the git commit it was built from (embedded by
//! `build.rs`).

/// The release tag for this build.
pub const VERSION: &str = "5.2.2";
/// Build identifier used for update comparison.
pub const BUILD: &str = "2026-12-24";
/// The short commit hash of the build, `unknown` outside a git checkout.
pub const COMMIT: &str = env!("JIANGCHE_VI_GIT_COMMIT");

/// Embedded English release notes for v5.2.2.
pub const RELEASE_NOTES: &str = "\
JiangChe v5.2.2 (2026-12-24) Release Notes

Upgraded to VODKA v0.9.2 engine base with fresh 4-round multi-scene PGO (Fat-LTO + cgu=16, shader-cache safe):

Engine & Stability
1. Merged VODKA v0.9.2 (243 files updated), including window placement persistence, DualSense Bluetooth/USB haptics upgrades, prompt auto-detection, and frame cadence improvements.
2. Included DLSS 5 neural rendering VRAM pressure backoff fix (RELAPSE_FRAMES=600) to stop repeated pause/rebuild loops under sustained memory pressure.
3. Preserved 250 Hz (4 ms) ABOVE_NORMAL input polling thread fix for saturated 6-core CPUs.
4. Downgraded noisy LARP_RR_RAW_STAMP_VERDICT INFO logging to DEBUG (eliminates ~50 MB/hour log spam).

Packaging & Versioning
1. Synced PE binary version metadata across engine, launcher, and installer to 5.2.2.0.";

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

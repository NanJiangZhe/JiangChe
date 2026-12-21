//! The About line: the launcher's version and the git commit it was built from (embedded by
//! `build.rs`).

/// The release tag for this build.
pub const VERSION: &str = "5.1.5";
/// Build identifier used for update comparison.
pub const BUILD: &str = "2026-12-30b";
/// The short commit hash of the build, `unknown` outside a git checkout.
pub const COMMIT: &str = env!("JIANGCHE_VI_GIT_COMMIT");

/// Embedded English release notes for v5.1.5.
pub const RELEASE_NOTES: &str = "\
JiangChe v5.1.5 (2026-12-30b) Release Notes

Fixed 2K/4K output resolution launch override and Series X upscaler default recommendations:

Critical Fixes
1. Fixed 2K/4K resolution selections falling back to 1080p: the engine treats resolution as an at_launch() setting and ignores settings.ini, so write_larp_switches() now emits LARP_RESOLUTION automatically (mapping 900p to 1664x936).
2. Fixed Series X default upscaler over-scaling relative to stock VODKA 0.8.1 (50% default): 12 GB tier now defaults to Performance, 16 GB tier to Balanced, and 20 GB+ tier to Quality (no longer forcing native DLAA).

Carried Over from v5.1.4
1. Unconditional Streamline initialization on NVIDIA gameplay devices when XeSS FG is off (instant live DLSS FG toggle in F1).
2. Launcher-to-F1 settings.ini merge sync on launch, ultrawide 32:9 / 21:9 / 16:10 fixes, original splash animation, and lossless standalone Liquid-Glass installer.";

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

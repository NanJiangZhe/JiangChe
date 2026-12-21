//! The About line: the launcher's version and the git commit it was built from (embedded by
//! `build.rs`).

/// The release tag for this build.
pub const VERSION: &str = "5.1.4";
/// Build identifier used for update comparison.
pub const BUILD: &str = "2026-12-30a";
/// The short commit hash of the build, `unknown` outside a git checkout.
pub const COMMIT: &str = env!("JIANGCHE_VI_GIT_COMMIT");

/// Embedded English release notes for v5.1.4.
pub const RELEASE_NOTES: &str = "\
JiangChe v5.1.4 (2026-12-30a) Release Notes

Fixed DLSS Frame Generation live toggling, Launcher-to-F1 settings sync, ultrawide aspect ratios, and restored the original startup splash:

Critical Fixes
1. Fixed DLSS Frame Generation showing Unavailable in F1 on NVIDIA GPUs: Streamline now initializes unconditionally on gameplay devices when XeSS FG is off, allowing instant in-game toggling without restarting.
2. Fixed Launcher and F1 (settings.ini) desync: launching now pulls newer F1 edits first and then merges all launcher-managed keys back into settings.ini (preserving 100+ unmanaged F1 settings), plus pulls frame_generation = default as Off.
3. Fixed 32:9 / 21:9 / 16:10 ultrawide aspect-ratio cropping with 5120x1440, 3840x1600, and 2560x1080 presets plus custom WxH fallback.
4. Direct-engine launch automatically syncs trainer state, defaults GHST enabled, and defaults frame generation backend/override to Auto.

Installer & Core
1. Standalone pure-Rust Liquid-Glass installer with zstd streaming overlay, DWM rounded corners, auto drive-root normalization, UAC-aware launch, lossless overwrite upgrade, and lightweight uninstaller stub (~450 MB saved).
2. Restored the original startup splash animation.
3. VODKA 0.8.1 core with x86-64-v3 optimizations, adaptive hybrid P/E-core worker scaling, headless shader warmup, and unified DLSS / FSR 3 / XeSS / XeFG / XeLL support.";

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

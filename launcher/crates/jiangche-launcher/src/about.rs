//! The About line: the launcher's version and the git commit it was built from (embedded by
//! `build.rs`).

/// The release tag for this build.
pub const VERSION: &str = "5.2.0";
/// Build identifier used for update comparison.
pub const BUILD: &str = "2026-12-31a";
/// The short commit hash of the build, `unknown` outside a git checkout.
pub const COMMIT: &str = env!("JIANGCHE_VI_GIT_COMMIT");

/// Embedded English release notes for v5.2.0.
pub const RELEASE_NOTES: &str = "\
JiangChe v5.2.0 (2026-12-31a) Release Notes

Upgraded to VODKA v0.9.0 engine base with 6 source-verified fixes and crash guards (4-round PGO + Fat-LTO, shader-cache safe):

Engine & Graphics Fixes
1. Fixed concentric headlight shadow ripples (D16_S8 256x depth-bias scaling, LARP_D16_BIAS=0 to disable).
2. DLSS Frame Generation defaults to Projection camera mode (LARP_FG_CAMERA=projection) to reduce fast-pan ghosting (set real for legacy behavior).
3. Fixed XeSS Frame Generation stutter collapse on resume (skips xellSleep by default; 2-frame resume hysteresis).
4. Fixed AMD nighttime flickering building windows (LARP_AMD_NIGHT_BARRIER, AMD default on).
5. Relaxed mild VRAM thinning on 12 GB+ GPUs while adding a 98%/99% anti-OOM hard guard on 10-14 GiB cards.

Stability & Pure Open-Source Edition
1. Added jobpool scaling and poolfull soft-empty guards to curb 0x80000003 crashes under heavy CPU load.
2. Default performance overlay hotkey set to F2 (F1 settings, F2/F3 stats, F8 VRAM trim), cleaning stale F9/F10 hints.
3. Maximum purity: removed all built-in trainers, built-in mods, and co-op tab — only the Custom Mods manager remains.";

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

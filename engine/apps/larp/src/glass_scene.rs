//! Underwater black glass fix (`PengVIn` #2158).
//!
//! The title draws glass a second time, after its water, when the camera is under water. The
//! set-up of that pass binds the quarter-size copy of the scene the title makes for it, then
//! tests the pass type and binds its black default over the copy. The glass then leaves what is
//! behind it times one minus its alpha: black where the alpha is 1.
//!
//! The pass type's test is replaced by one that also reads the set-up's flag asking for the
//! quarter-size copy, which only this pass sets: with it set the copy stays bound.

use larp_game::hooks::{GlassScene, hooks};
use larp_loader::patch;

/// `lea eax, [rsi-0xB]; and al, 0xDF; or al, dil`: zero, for the `je` after it, when the pass
/// type in esi is 0xB or 0x2B and the flag in dil is clear. Only al is tested: the set-up's
/// callers pass 0xB, 0xC, 0xE and 0x2B.
const KEEP: [u8; 8] = [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8];

/// Patches the retail glass pass setup test if the build's hook table defines `glass_scene`.
pub fn install(blake3_hex: &str, base: usize) {
    let Some(hook): Option<GlassScene> = hooks(blake3_hex).and_then(|h| h.glass_scene) else {
        tracing::debug!("hook: none for this build (glass_scene)");
        return;
    };
    // SAFETY: `base` is the verified image base before title threads start, and `KEEP` has the
    // exact 8-byte length of the three replaced instructions with no branch landing inside.
    match unsafe { patch(base + hook.default_test, hook.default_test_code, &KEEP) } {
        Ok(()) => tracing::info!(
            rva = format_args!("{:#x}", hook.default_test),
            "hook: underwater glass quarter-scene keep applied"
        ),
        Err(e) => tracing::warn!(
            rva = format_args!("{:#x}", hook.default_test),
            error = %e,
            "hook: glass_scene not placed"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::KEEP;

    /// Original `mov eax, esi; or eax, 0x20; cmp eax, 0x2B`.
    const TITLE: [u8; 8] = [0x89, 0xF0, 0x83, 0xC8, 0x20, 0x83, 0xF8, 0x2B];

    #[test]
    fn patch_matches_title_length_and_encodings() {
        assert_eq!(KEEP.len(), TITLE.len());
        assert_eq!(KEEP, [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8]);
    }
}

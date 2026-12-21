//! Hair shadowed in the sun with the title's own `rt_local_shadows` (Low): issue #12,
//! `docs/help-wanted-hair.md` (ported from larp-more-better v0.6.3, GPL-3.0-or-later).
//! On by default; `LARP_HAIR_TILE_SHADOWS=off` (or `0`) leaves the title as it is.
//! The title's bytes are compared first: another build of the title is left alone.

const BIT28_AT: usize = 0x3b_10a5;
const BIT28: [u8; 35] = [
    0x80, 0x3d, 0x34, 0x9a, 0x9c, 0x08, 0x00, 0x74, 0x1a, 0x8a, 0x0d, 0x75, 0x8b, 0x9a, 0x08, 0x0a,
    0x0d, 0x6e, 0x8b, 0x9a, 0x08, 0x8b, 0x45, 0xf0, 0x0f, 0xb6, 0xc9, 0x83, 0xe1, 0x01, 0xc1, 0xe1,
    0x1c, 0xeb, 0x05,
];
const SET_BIT28: [u8; 15] = [
    0x8b, 0x45, 0xf0, 0xb9, 0x00, 0x00, 0x00, 0x10, 0xeb, 0x1e, 0x0f, 0x1f, 0x44, 0x00, 0x00,
];

fn matches(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    if at.checked_add(bytes.len()).is_none_or(|end| end > size) {
        return false;
    }
    // SAFETY: inside the mapped image (checked against its size).
    unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) == bytes }
}

/// Applies the patch to the title image of `size` bytes at `base`, unless
/// `LARP_HAIR_TILE_SHADOWS=off`. Call before the title runs.
pub fn install(base: usize, size: usize) {
    let mode = std::env::var("LARP_HAIR_TILE_SHADOWS").unwrap_or_default();
    match mode.trim().to_ascii_lowercase().as_str() {
        "off" | "0" => tracing::info!(
            "title patch: hair tile shadows left as the title has them (LARP_HAIR_TILE_SHADOWS=off)"
        ),
        "" | "on" | "1" => tracing::info!("title patch: {}", hair_tile_shadows(base, size)),
        other => {
            tracing::warn!(
                "title patch: LARP_HAIR_TILE_SHADOWS={other} is not known (on, off); on"
            );
            tracing::info!("title patch: {}", hair_tile_shadows(base, size));
        }
    }
}

fn hair_tile_shadows(base: usize, size: usize) -> String {
    if !matches(base, size, BIT28_AT, &BIT28) {
        return "hair tile shadows left out: the title's bytes are not the ones expected (another build?)".into();
    }
    if let Err(e) =
        unsafe { larp_loader::patch(base + BIT28_AT, &BIT28[..SET_BIT28.len()], &SET_BIT28) }
    {
        return format!("hair tile shadows: title+{BIT28_AT:#x} not patched: {e}");
    }
    "hair in the hair tile shadows whatever rt_local_shadows is (LARP_HAIR_TILE_SHADOWS=off leaves it out)".into()
}

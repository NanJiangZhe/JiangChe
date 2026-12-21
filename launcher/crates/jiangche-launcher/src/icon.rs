//! Icon handling: pixel pipeline is in [`crate::icon_image`] and resource encoding in [`crate::ico_res`].
//!
//! The source of truth is `assets/icon.ico` (generated from `assets/icon.png` by `examples/make_icon.rs`
//! with 10 sizes). `build.rs` compiles it into `.res` for the linker so every executable embeds the
//! icon directly without a post-build patching step.
//!
//! Only two runtime tasks remain: setting the window icon ([`window_icon`]) and patching existing
//! legacy executables ([`patch_exe`], used by `--set-exe-icon`).
//!
//! Note: a running executable cannot modify its own embedded file icon; it must be linked at build time.

use crate::ico_res;
use crate::icon_image;
use eframe::egui;

/// Icon edge length in pixels. Windows scales it down to 16/32/48/256 as needed.
pub const SIZE: u32 = 256;

/// Embedded master icon file containing 10 sizes (`assets/icon.ico`).
pub const ICO: &[u8] = include_bytes!("../assets/icon.ico");

/// Cached UI icon texture (created once and stored in egui temp data).
///
/// Sized at 128 px: the title bar draws at 28 pt (up to 56 px at high DPI), giving ample headroom.
pub fn texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    const SIDE: u32 = 128;
    let id = egui::Id::new("launcher-icon-texture");
    if let Some(handle) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(handle);
    }
    let bytes = include_bytes!("../assets/icon.png");
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    let rgba = icon_image::portrait_rgba(&decoded, SIDE);
    let image = egui::ColorImage::from_rgba_unmultiplied([SIDE as usize, SIDE as usize], &rgba);
    let handle = ctx.load_texture("launcher-icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    Some(handle)
}

/// The window icon, ready for `ViewportBuilder::with_icon`.
pub fn window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData {
        rgba: icon_image::portrait_rgba(&decoded, SIZE),
        width: SIZE,
        height: SIZE,
    })
}

/// Patches icon resources (`RT_ICON` x N + `RT_GROUP_ICON`) into another executable.
///
/// Normal builds do not need this because `build.rs` links `.res` directly. It exists to repair
/// prebuilt executables without recompiling.
pub fn patch_exe(exe: &std::path::Path) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
    };

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    const LANGUAGE: u16 = 0x0409;

    let entries = ico_res::entries(ICO).ok_or("Failed to parse assets/icon.ico")?;
    let group = ico_res::group(&entries);

    let wide: Vec<u16> = exe
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: Win32 resource update calls; buffers stay alive throughout, handle is committed on
    // success and discarded (`discard = true`) on any error path.
    unsafe {
        let handle = BeginUpdateResourceW(PCWSTR(wide.as_ptr()), false)
            .map_err(|e| format!("Failed to open executable resources: {e}"))?;
        let write = |kind: u16, name: u16, data: &[u8]| {
            UpdateResourceW(
                handle,
                // Resource type and name are integer ordinals (MAKEINTRESOURCE).
                PCWSTR(kind as usize as *const u16),
                PCWSTR(name as usize as *const u16),
                LANGUAGE,
                Some(data.as_ptr().cast()),
                data.len() as u32,
            )
        };
        for (index, entry) in entries.iter().enumerate() {
            if let Err(error) = write(RT_ICON, (index + 1) as u16, entry.data) {
                let _ = EndUpdateResourceW(handle, true);
                return Err(format!("Failed to write icon #{}: {error}", index + 1));
            }
        }
        if let Err(error) = write(RT_GROUP_ICON, 1, &group) {
            let _ = EndUpdateResourceW(handle, true);
            return Err(format!("Failed to write icon group: {error}"));
        }
        EndUpdateResourceW(handle, false).map_err(|e| format!("Failed to commit resources: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Explorer and taskbar request these sizes; missing any can fall back to a blank icon.
    #[test]
    fn the_shipped_ico_has_the_sizes_windows_asks_for() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico should parse");
        let sizes: Vec<u8> = entries
            .iter()
            .map(|entry| if entry.size == 0 { 255 } else { entry.size })
            .collect();
        for need in [16u8, 24, 32, 48, 64, 255] {
            assert!(sizes.contains(&need), "missing {need}px icon: {sizes:?}");
        }
        assert!(entries.len() >= 6, "too few sizes: {sizes:?}");
    }

    /// Each entry must be PNG (>=128px) or a BITMAPINFOHEADER DIB (smaller sizes).
    #[test]
    fn every_entry_is_either_a_png_or_a_bitmap() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico should parse");
        for entry in &entries {
            // 256 is stored as 0 in the ICO directory.
            let size = if entry.size == 0 { 256 } else { u32::from(entry.size) };
            if size >= 128 {
                assert_eq!(&entry.data[..8], b"\x89PNG\r\n\x1a\n", "{size} should be PNG");
            } else {
                let header = u32::from_le_bytes(entry.data[..4].try_into().unwrap());
                assert_eq!(header, 40, "{size} should be a 40-byte BITMAPINFOHEADER");
                let width = i32::from_le_bytes(entry.data[4..8].try_into().unwrap());
                let height = i32::from_le_bytes(entry.data[8..12].try_into().unwrap());
                assert_eq!(width, size as i32);
                assert_eq!(height, size as i32 * 2, "height includes AND mask (2x)");
            }
        }
    }

    /// Generated `.res` must carry every icon size.
    #[test]
    fn the_resource_carries_every_size() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico should parse");
        let res = ico_res::res(&entries);
        assert_eq!(&res[..4], &[0, 0, 0, 0]);
        // Each block has at least 8 + 24 header bytes.
        assert!(res.len() > entries.len() * 32, "resource file too small; missing entries?");
    }
}

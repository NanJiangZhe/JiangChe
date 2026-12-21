//! 图标：像素处理在 [`crate::icon_image`]，资源结构在 [`crate::ico_res`]。
//!
//! 图标的**正本**是 `assets/icon.ico`（由 `examples/make_icon.rs` 从 `assets/icon.png`
//! 生成，10 个尺寸）；`build.rs` 把它转成 `.res` 交给链接器，所以每个 exe 里天生就带着
//! 图标，不依赖任何「编译完再补一刀」的步骤。以前正是漏了那一步：补完图标又编译一次，
//! 新 exe 没有资源节，资源管理器只能画一张白纸。
//!
//! 这里只剩两件运行期的事：给窗口对象设图标（[`window_icon`]），以及给**别的**旧 exe
//! 补资源（[`patch_exe`]，`--set-exe-icon` 用）。
//!
//! 注意：运行时改不了自己已经加载的文件图标，只能在构建期把它写进去。

use crate::ico_res;
use crate::icon_image;
use eframe::egui;

/// 图标的边长（像素）。Windows 会自己缩到 16/32/48/256。
pub const SIZE: u32 = 256;

/// 正本图标文件：10 个尺寸，全在 `assets/icon.ico` 里。
pub const ICO: &[u8] = include_bytes!("../assets/icon.ico");

/// 界面里用的图标纹理（只建一次，之后从 egui 的临时数据里取回）。
///
/// 尺寸取 128：顶部栏画 28 点、高 DPI 下最多 56 像素，留一倍余量就够了；再大只是白占显存。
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

/// 把图标写进**另一个** exe 的资源（`RT_ICON` × N + `RT_GROUP_ICON`），修旧包用。
///
/// 正常构建不需要它：`build.rs` 已经把 `.res` 交给链接器了。这里存在的意义是，手里
/// 只有一个编好的 exe、又不想重新编一遍的时候还能救。
pub fn patch_exe(exe: &std::path::Path) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
    };

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    const LANGUAGE: u16 = 0x0409;

    let entries = ico_res::entries(ICO).ok_or("assets/icon.ico 读不出来")?;
    let group = ico_res::group(&entries);

    let wide: Vec<u16> = exe
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: 全部是 Win32 的资源更新调用；缓冲区在本函数内一直有效，
    // 句柄在成功后才交给 EndUpdateResourceW 提交，失败路径直接丢弃（discard = true）。
    unsafe {
        let handle = BeginUpdateResourceW(PCWSTR(wide.as_ptr()), false)
            .map_err(|e| format!("无法打开资源：{e}"))?;
        let write = |kind: u16, name: u16, data: &[u8]| {
            UpdateResourceW(
                handle,
                // 资源类型和名字都是序数：MAKEINTRESOURCE 就是把整数当指针传。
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
                return Err(format!("写入第 {} 张图标失败：{error}", index + 1));
            }
        }
        if let Err(error) = write(RT_GROUP_ICON, 1, &group) {
            let _ = EndUpdateResourceW(handle, true);
            return Err(format!("写入图标组失败：{error}"));
        }
        EndUpdateResourceW(handle, false).map_err(|e| format!("提交资源失败：{e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 资源管理器/任务栏真正会去取的几个尺寸，缺一个就会在某个位置退化成白纸。
    #[test]
    fn the_shipped_ico_has_the_sizes_windows_asks_for() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico 应当能读出来");
        let sizes: Vec<u8> = entries
            .iter()
            .map(|entry| if entry.size == 0 { 255 } else { entry.size })
            .collect();
        for need in [16u8, 24, 32, 48, 64, 255] {
            assert!(sizes.contains(&need), "缺少 {need} 像素的图标：{sizes:?}");
        }
        assert!(entries.len() >= 6, "尺寸太少：{sizes:?}");
    }

    /// 每条数据要么是 PNG（128 及以上），要么是 BITMAPINFOHEADER（更小的），不能是别的。
    #[test]
    fn every_entry_is_either_a_png_or_a_bitmap() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico 应当能读出来");
        for entry in &entries {
            // 目录里 256 记作 0。
            let size = if entry.size == 0 { 256 } else { u32::from(entry.size) };
            if size >= 128 {
                assert_eq!(&entry.data[..8], b"\x89PNG\r\n\x1a\n", "{size} 应当是 PNG");
            } else {
                let header = u32::from_le_bytes(entry.data[..4].try_into().unwrap());
                assert_eq!(header, 40, "{size} 应当是 40 字节的 BITMAPINFOHEADER");
                let width = i32::from_le_bytes(entry.data[4..8].try_into().unwrap());
                let height = i32::from_le_bytes(entry.data[8..12].try_into().unwrap());
                assert_eq!(width, size as i32);
                assert_eq!(height, size as i32 * 2, "高度含 AND 掩码，应当是两倍");
            }
        }
    }

    /// 生成的 `.res` 必须真的带上全部尺寸。
    #[test]
    fn the_resource_carries_every_size() {
        let entries = ico_res::entries(ICO).expect("assets/icon.ico 应当能读出来");
        let res = ico_res::res(&entries);
        assert_eq!(&res[..4], &[0, 0, 0, 0]);
        // 每个块至少 8 + 24 字节头，用来粗查数量不会太少。
        assert!(res.len() > entries.len() * 32, "资源文件太小，像是漏了条目");
    }
}

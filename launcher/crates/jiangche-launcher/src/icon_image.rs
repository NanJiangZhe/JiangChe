//! 图标像素：按人像取景、缩放、四角磨圆，以及把若干张方图拼成一个 `.ico`。
//!
//! 这里只依赖 `image`，不碰 egui 和 windows——构建期的小工具
//! （`examples/make_icon.rs`）用 `#[path]` 直接把它编进去，运行时和生成 `.ico`
//! 时的像素算法因此是同一份，不会各自跑偏。
//!
//! 为什么在运行时做而不是预先切一张图：项目里没有图像处理工具链（没有 PIL、也没装
//! ImageMagick），而 `image` 这个 crate 本来就是依赖。裁切 + 缩放 + 圆角遮罩都是纯函数，
//! 有测试盯着，也方便以后换图。

/// 圆角半径占边长的比例：0.22 和 Windows 11 的应用图标接近。
const CORNER_RATIO: f32 = 0.22;

/// 人像的取景：取景框中心在图上的比例位置。
///
/// 原图是几乎纯白的半身像（1280×1263），整张缩到 16 像素只剩一团白，标题栏里根本认不
/// 出来。所以放大到脸部：眼睛、发丝这些深色细节在小尺寸下还有对比度。40%/30% 和 58%
/// 的比例是拿 16/32/48/256 四个尺寸的对照图挑出来的。
const PORTRAIT_CENTER: (f32, f32) = (0.44, 0.30);
/// 取景框边长占原图短边的比例。
const PORTRAIT_SIDE: f32 = 0.58;

/// 把一张任意尺寸的图做成图标：按人像取景、缩放、四角磨圆（带 1 像素羽化）。
pub fn portrait_rgba(source: &image::RgbaImage, size: u32) -> Vec<u8> {
    portrait_image(source, size).into_raw()
}

/// 同 [`portrait_rgba`]，但留下 `RgbaImage`（拼 `.ico` 时按行取像素更方便）。
pub fn portrait_image(source: &image::RgbaImage, size: u32) -> image::RgbaImage {
    let (width, height) = (source.width() as f32, source.height() as f32);
    let side = (width.min(height) * PORTRAIT_SIDE).round() as u32;
    let left = (width * PORTRAIT_CENTER.0 - side as f32 / 2.0).clamp(0.0, (width - side as f32).max(0.0));
    let top = (height * PORTRAIT_CENTER.1 - side as f32 / 2.0).clamp(0.0, (height - side as f32).max(0.0));
    let square = image::imageops::crop_imm(source, left as u32, top as u32, side, side).to_image();
    let mut scaled = image::imageops::resize(&square, size, size, image::imageops::FilterType::Lanczos3);
    round_corners(&mut scaled, size);
    scaled
}

/// 四角磨圆：按圆角矩形的距离场算，圆外透明、边缘 1 像素羽化。
///
/// 距离场用标准写法 `len(max(|p| - (b - r), 0)) - r`（p 相对中心，b 半边长，r 半径），
/// 负数在内部。这样直边中点不会被误削，只有真正的四个角被切掉。
pub fn round_corners(image: &mut image::RgbaImage, size: u32) {
    let radius = (size as f32 * CORNER_RATIO).max(1.0);
    let half = size as f32 / 2.0;
    let inner = (half - radius).max(0.0);
    for y in 0..size {
        for x in 0..size {
            let px = (x as f32 + 0.5 - half).abs();
            let py = (y as f32 + 0.5 - half).abs();
            let dx = (px - inner).max(0.0);
            let dy = (py - inner).max(0.0);
            let distance = (dx * dx + dy * dy).sqrt() - radius;
            // 内部（负距离）全留，边界向外 1 像素内淡出。
            let keep = (0.5 - distance).clamp(0.0, 1.0);
            if keep < 1.0 {
                let pixel = image.get_pixel_mut(x, y);
                pixel.0[3] = (f32::from(pixel.0[3]) * keep).round() as u8;
            }
        }
    }
}

/// 一个 `.ico` 条目：边长 + 像素。
pub struct Frame {
    pub size: u32,
    pub rgba: Vec<u8>,
}

/// 把若干张方图拼成 `.ico`：小尺寸用 32 位 BMP（最老的路径也认），大尺寸用 PNG。
///
/// 小尺寸必须是 BMP：任务栏 16/24/32、资源管理器 48 用的就是它们，PNG 压缩的小图在
/// 部分外壳路径上会退化成「找不到图标」——这正是之前 exe 显示成白纸窗口的原因之一。
pub fn ico_file(frames: &[Frame]) -> Option<Vec<u8>> {
    use image::ImageEncoder;

    let mut images: Vec<(u32, Vec<u8>, bool)> = Vec::with_capacity(frames.len());
    for frame in frames {
        let is_png = frame.size >= 128;
        let data = if is_png {
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(
                    &frame.rgba,
                    frame.size,
                    frame.size,
                    image::ExtendedColorType::Rgba8,
                )
                .ok()?;
            png
        } else {
            bmp_entry(&frame.rgba, frame.size)?
        };
        images.push((frame.size, data, is_png));
    }

    let mut ico = Vec::new();
    // ICONDIR：保留位 0、类型 1（图标）、条目数。
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    // 目录项之后才是数据，先把偏移算好。
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data, _) in &images {
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(0); // 调色板颜色数：真彩色写 0
        ico.push(0); // 保留
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // 位深
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data, _) in &images {
        ico.extend_from_slice(data);
    }
    Some(ico)
}

/// 32 位 BMP 条目：BITMAPINFOHEADER（高度写两倍，含 AND 掩码）+ 自下而上的 BGRA + 1bpp 掩码。
fn bmp_entry(rgba: &[u8], size: u32) -> Option<Vec<u8>> {
    let expect = (size * size * 4) as usize;
    if rgba.len() != expect {
        return None;
    }
    let mask_stride = size.div_ceil(32) * 4; // 每行 1bpp，按 4 字节对齐
    let mut out = Vec::with_capacity(40 + expect + (mask_stride * size) as usize);

    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // 位深
    out.extend_from_slice(&0u32.to_le_bytes()); // 不压缩
    out.extend_from_slice(&(expect as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); // 横向 DPI
    out.extend_from_slice(&0i32.to_le_bytes()); // 纵向 DPI
    out.extend_from_slice(&0u32.to_le_bytes()); // 调色板
    out.extend_from_slice(&0u32.to_le_bytes()); // 重要颜色
    // 像素：DIB 是自下而上、BGRA。
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    // AND 掩码：alpha 为 0 的像素置 1，其余 0。32 位图标靠 alpha 混合，掩码只是兜底。
    for y in (0..size).rev() {
        let row_start = out.len();
        out.resize(row_start + mask_stride as usize, 0);
        for x in 0..size {
            let alpha = rgba[((y * size + x) * 4 + 3) as usize];
            if alpha == 0 {
                let byte = row_start + (x / 8) as usize;
                out[byte] |= 0x80 >> (x % 8);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(size: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(size, size, image::Rgba([200, 200, 200, 255]))
    }

    #[test]
    fn the_icon_comes_out_square_at_the_requested_size() {
        let source = image::RgbaImage::from_pixel(600, 400, image::Rgba([10, 20, 30, 255]));
        let raw = portrait_rgba(&source, 64);
        assert_eq!(raw.len(), 64 * 64 * 4);
    }

    /// 四个角必须透明，正中间必须保留——这就是「角弄圆了」。
    #[test]
    fn the_corners_are_rounded_away_and_the_middle_survives() {
        let raw = portrait_rgba(&solid(256), 64);
        let alpha = |x: u32, y: u32| raw[((y * 64 + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0, "左上角应当透明");
        assert_eq!(alpha(63, 0), 0, "右上角应当透明");
        assert_eq!(alpha(0, 63), 0, "左下角应当透明");
        assert_eq!(alpha(63, 63), 0, "右下角应当透明");
        assert_eq!(alpha(32, 32), 255, "中心必须是不透明");
        assert_eq!(alpha(32, 0), 255, "上边中点不该被削掉");
    }

    /// 取景放在脸上：取景框中心那一点必须落在图标中心，边框之外的细节不该混进来。
    #[test]
    fn the_frame_lands_on_the_face_not_the_whole_picture() {
        let mut source = solid(400);
        // 在「脸」的位置点一个黑点，在左上角再点一个——只有前者应当出现在图标里。
        let (cx, cy) = (
            (400.0 * PORTRAIT_CENTER.0) as u32,
            (400.0 * PORTRAIT_CENTER.1) as u32,
        );
        for y in cy - 10..cy + 10 {
            for x in cx - 10..cx + 10 {
                source.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        for y in 2..8 {
            for x in 2..8 {
                source.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let raw = portrait_rgba(&source, 32);
        let dark = |x: u32, y: u32| raw[((y * 32 + x) * 4) as usize] < 80;
        assert!(dark(16, 16), "脸的位置应当落在图标中心");
        // 左上角那块在取景框之外（而且被圆角削掉了），图标左上不该有黑色。
        assert!(
            (0..8).all(|y| (0..8).all(|x| !dark(x, y))),
            "取景框之外的细节不该混进图标"
        );
    }

    /// 整幅图左右一半红一半蓝，裁出来仍应左红右蓝——取景不会跑到图外去。
    #[test]
    fn the_frame_stays_inside_the_picture() {
        let mut source = image::RgbaImage::from_pixel(200, 100, image::Rgba([255, 0, 0, 255]));
        for y in 0..100 {
            for x in 100..200 {
                source.put_pixel(x, y, image::Rgba([0, 0, 255, 255]));
            }
        }
        let raw = portrait_rgba(&source, 16);
        let at = |x: u32| {
            let index = ((8 * 16 + x) * 4) as usize;
            (raw[index], raw[index + 2])
        };
        assert!(at(1).0 > at(1).1, "左侧偏红");
        assert!(at(14).1 > at(14).0, "右侧偏蓝");
    }

    /// `.ico` 的目录项数、偏移和内容必须自洽——写错了 Windows 只会静默给白纸。
    #[test]
    fn the_ico_directory_points_at_every_frame() {
        let frames = vec![
            Frame { size: 16, rgba: solid(16).into_raw() },
            Frame { size: 256, rgba: solid(256).into_raw() },
        ];
        let ico = ico_file(&frames).expect("应当能拼出 ico");
        assert_eq!(&ico[4..6], &[2, 0], "两个条目");
        let mut next = 6 + 16 * 2; // 目录之后紧接着就是第一张数据
        for index in 0..2 {
            let entry = 6 + index * 16;
            let size = ico[entry] as usize;
            let length = u32::from_le_bytes(ico[entry + 8..entry + 12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(ico[entry + 12..entry + 16].try_into().unwrap()) as usize;
            assert_eq!(offset, next, "数据块必须首尾相接");
            assert!(offset + length <= ico.len(), "数据不能越界");
            next = offset + length;
            if size == 0 {
                // 256 的宽高字节写 0，内容应当是 PNG。
                assert_eq!(&ico[offset..offset + 8], b"\x89PNG\r\n\x1a\n");
            } else {
                // 小尺寸是 BITMAPINFOHEADER，高度写两倍。
                let height = i32::from_le_bytes(ico[offset + 8..offset + 12].try_into().unwrap());
                assert_eq!(height, size as i32 * 2);
            }
        }
    }
}

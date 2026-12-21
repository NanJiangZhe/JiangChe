//! Icon pixel processing: portrait crop, resize, rounded corners, and `.ico` assembly.
//!
//! Depends only on `image` (no egui or Windows APIs) so `examples/make_icon.rs` can include it
//! via `#[path]` and share the exact same pixel pipeline used at runtime.

/// Corner radius ratio relative to edge length (0.22 approximates Windows 11 app icons).
const CORNER_RATIO: f32 = 0.22;

/// Portrait crop center in normalized image coordinates.
///
/// Zooms onto the face so dark features stay legible at 16/32/48 px against the bright source.
const PORTRAIT_CENTER: (f32, f32) = (0.44, 0.30);
/// Crop side length as a fraction of the source image's shorter dimension.
const PORTRAIT_SIDE: f32 = 0.58;

/// Crops, scales, and rounds the corners (with 1 px feathering) of an arbitrary image into an icon.
pub fn portrait_rgba(source: &image::RgbaImage, size: u32) -> Vec<u8> {
    portrait_image(source, size).into_raw()
}

/// Same as [`portrait_rgba`], returning an `RgbaImage`.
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

/// Rounds the four corners using a rounded-rectangle SDF with 1 px edge feathering.
///
/// Uses `len(max(|p| - (b - r), 0)) - r` so straight edge midpoints remain untouched.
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
            // Keep interior pixels (negative distance) fully opaque; fade over 1 px at the edge.
            let keep = (0.5 - distance).clamp(0.0, 1.0);
            if keep < 1.0 {
                let pixel = image.get_pixel_mut(x, y);
                pixel.0[3] = (f32::from(pixel.0[3]) * keep).round() as u8;
            }
        }
    }
}

/// One `.ico` frame: edge size and RGBA pixels.
pub struct Frame {
    pub size: u32,
    pub rgba: Vec<u8>,
}

/// Encodes square frames into an `.ico` buffer: 32-bit BMP for smaller sizes, PNG for >= 128 px.
///
/// Small sizes use BMP for maximum shell compatibility (taskbar 16/24/32 and Explorer 48).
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
    // ICONDIR: reserved 0, type 1 (icon), entry count.
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    // Image data starts right after the directory entries.
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data, _) in &images {
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(if *size >= 256 { 0 } else { *size as u8 });
        ico.push(0); // Palette count (0 for truecolor)
        ico.push(0); // Reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data, _) in &images {
        ico.extend_from_slice(data);
    }
    Some(ico)
}

/// 32-bit BMP entry: BITMAPINFOHEADER (double height for AND mask) + bottom-up BGRA + 1bpp mask.
fn bmp_entry(rgba: &[u8], size: u32) -> Option<Vec<u8>> {
    let expect = (size * size * 4) as usize;
    if rgba.len() != expect {
        return None;
    }
    let mask_stride = size.div_ceil(32) * 4; // 1bpp per row, 4-byte aligned
    let mut out = Vec::with_capacity(40 + expect + (mask_stride * size) as usize);

    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    out.extend_from_slice(&0u32.to_le_bytes()); // uncompressed
    out.extend_from_slice(&(expect as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); // horizontal DPI
    out.extend_from_slice(&0i32.to_le_bytes()); // vertical DPI
    out.extend_from_slice(&0u32.to_le_bytes()); // palette
    out.extend_from_slice(&0u32.to_le_bytes()); // important colors
    // Pixels: bottom-up BGRA DIB order.
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    // AND mask: set bit for alpha == 0 pixels as a fallback alongside alpha blending.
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

    /// Four corners must be transparent while the center and edge midpoints stay opaque.
    #[test]
    fn the_corners_are_rounded_away_and_the_middle_survives() {
        let raw = portrait_rgba(&solid(256), 64);
        let alpha = |x: u32, y: u32| raw[((y * 64 + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0, "top-left corner should be transparent");
        assert_eq!(alpha(63, 0), 0, "top-right corner should be transparent");
        assert_eq!(alpha(0, 63), 0, "bottom-left corner should be transparent");
        assert_eq!(alpha(63, 63), 0, "bottom-right corner should be transparent");
        assert_eq!(alpha(32, 32), 255, "center must be opaque");
        assert_eq!(alpha(32, 0), 255, "top midpoint must not be clipped");
    }

    /// The crop centers on the portrait region and excludes details outside the frame.
    #[test]
    fn the_frame_lands_on_the_face_not_the_whole_picture() {
        let mut source = solid(400);
        // Place a dark dot at the portrait center and another at the top-left corner.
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
        assert!(dark(16, 16), "portrait center should map to icon center");
        // The top-left dot lies outside the crop frame and must not appear in the icon.
        assert!(
            (0..8).all(|y| (0..8).all(|x| !dark(x, y))),
            "details outside crop frame must not leak into icon"
        );
    }

    /// A half-red/half-blue source stays red on the left and blue on the right.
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
        assert!(at(1).0 > at(1).1, "left side should be red");
        assert!(at(14).1 > at(14).0, "right side should be blue");
    }

    /// Directory count, offsets, and payload formats in `.ico` must be consistent.
    #[test]
    fn the_ico_directory_points_at_every_frame() {
        let frames = vec![
            Frame { size: 16, rgba: solid(16).into_raw() },
            Frame { size: 256, rgba: solid(256).into_raw() },
        ];
        let ico = ico_file(&frames).expect("should build ico");
        assert_eq!(&ico[4..6], &[2, 0], "two entries");
        let mut next = 6 + 16 * 2; // first image immediately follows the directory
        for index in 0..2 {
            let entry = 6 + index * 16;
            let size = ico[entry] as usize;
            let length = u32::from_le_bytes(ico[entry + 8..entry + 12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(ico[entry + 12..entry + 16].try_into().unwrap()) as usize;
            assert_eq!(offset, next, "payload blocks must be contiguous");
            assert!(offset + length <= ico.len(), "payload must not exceed file bounds");
            next = offset + length;
            if size == 0 {
                // 256 is encoded as 0 and stored as PNG.
                assert_eq!(&ico[offset..offset + 8], b"\x89PNG\r\n\x1a\n");
            } else {
                // Small sizes use BITMAPINFOHEADER with doubled height.
                let height = i32::from_le_bytes(ico[offset + 8..offset + 12].try_into().unwrap());
                assert_eq!(height, size as i32 * 2);
            }
        }
    }
}

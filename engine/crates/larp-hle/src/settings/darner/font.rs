//! What the settings menu (`menu.rs`), the stats panel, the start's notice and the advisor
//! (`panel.rs`) are drawn with: a canvas of Windows' own text drawing (GDI, anti-aliased:
//! Segoe UI for headings, Consolas where columns must line up), each text with a drop shadow,
//! and its pixels in the bytes of the swap chain's format. Also the measures every box is
//! scaled by, the colours they share, and the old 5x7 dot letters ([`glyph`]), which still
//! say which characters a save's name is shown with.

use std::ffi::c_void;
use std::sync::OnceLock;


/// A colour (sRGB, 0 to 255 each).
pub(crate) type Rgb = (u8, u8, u8);

/// The faces: headings (Microsoft YaHei UI for crisp CJK + Latin), and monospace rows/numbers
/// (Consolas keeps ASCII/digits strictly monospace while Windows GDI font linking renders CJK).
pub(crate) const MONO: &str = "Consolas";
const CJK: &str = "Microsoft YaHei UI";
/// The settings menu's face (Windows' own; GDI falls back to another where it is missing).
pub(crate) const UI: &str = "Bahnschrift";

/// The colours of every box.
pub(crate) mod theme {
    use super::Rgb;
    /// The box's background, its border, and the line between its parts.
    pub const BG: Rgb = (17, 13, 28);
    pub const BORDER: Rgb = (58, 43, 82);
    pub const DIVIDER: Rgb = (42, 32, 61);
    /// The bar behind the row picked, and behind a graph.
    pub const ROW_HI: Rgb = (35, 26, 56);
    pub const GRAPH_BG: Rgb = (24, 18, 40);
    /// The two accents: the bar on top runs from one to the other.
    pub const PINK: Rgb = (255, 79, 163);
    pub const CYAN: Rgb = (92, 235, 255);
    /// On and live; changed and notes; warnings.
    pub const MINT: Rgb = (92, 255, 184);
    pub const AMBER: Rgb = (255, 184, 92);
    pub const CORAL: Rgb = (255, 110, 140);
    /// Text, a label beside a value, and what matters less (hints, off, the link).
    pub const TEXT: Rgb = (232, 226, 244);
    pub const LABEL: Rgb = (198, 190, 218);
    pub const MUTED: Rgb = (146, 136, 172);
    /// The shadow under every text.
    pub const SHADOW: Rgb = (5, 3, 10);
}

/// The scale of every box in percent for a picture `height` lines high: 100 at about 920
/// lines, never under 95 nor over 275. `over` (`DARNER_UI_PCT`, 50 or more) replaces it.
pub(crate) fn scale_for(height: u32, over: Option<u32>) -> u32 {
    over.filter(|&pct| pct >= 50).map_or_else(|| (height * 117 / 1080).clamp(95, 275), |pct| pct.min(400))
}

/// [`scale_for`] with `DARNER_UI_PCT` as it was at the start.
pub(crate) fn ui_scale(height: u32) -> u32 {
    static OVER: OnceLock<Option<u32>> = OnceLock::new();
    scale_for(height, *OVER.get_or_init(|| std::env::var("DARNER_UI_PCT").ok().and_then(|v| v.trim().parse().ok())))
}

/// `base` pixels (at 100%) at `pct` percent.
pub(crate) const fn s(base: u32, pct: u32) -> u32 {
    (base * pct + 50) / 100
}

/// The height of a text of `base` pixels (at 100%) at `pct` percent: never under the
/// smallest that still reads.
pub(crate) const fn text_px(base: u32, pct: u32) -> u32 {
    let px = s(base, pct);
    if px < SMALLEST { SMALLEST } else { px }
}

/// The scale a box's measures are taken at for `pct` percent. Under [`LEAST_LAYOUT`] the
/// text is not made smaller with the scale (it would not read), so its room is not either.
pub(crate) const fn layout_scale(pct: u32) -> u32 {
    if pct < LEAST_LAYOUT { LEAST_LAYOUT } else { pct }
}

const LEAST_LAYOUT: u32 = 73;

/// How thick a border or a dividing line is at `pct` percent.
pub(crate) const fn border(pct: u32) -> u32 {
    if pct < 200 { 1 } else { pct / 100 }
}

/// How far a text's shadow lies from it at `pct` percent.
pub(crate) const fn shadow(pct: u32) -> i32 {
    if pct < 220 { 1 } else { (pct / 110) as i32 }
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
struct GdiSize {
    cx: i32,
    cy: i32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(hdc: *mut c_void, info: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, object: *mut c_void) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> *mut c_void;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: *mut c_void, text: *const u16, count: i32, size: *mut GdiSize) -> i32;
    fn GetTextExtentExPointW(hdc: *mut c_void, text: *const u16, count: i32, room: i32, fit: *mut i32, widths: *mut i32, size: *mut GdiSize) -> i32;
    fn GdiFlush() -> i32;
}

/// Font face names, UTF-16, NUL-terminated.
const CJK_W: [u16; 19] = [
    b'M' as u16, b'i' as u16, b'c' as u16, b'r' as u16, b'o' as u16, b's' as u16, b'o' as u16, b'f' as u16, b't' as u16, b' ' as u16,
    b'Y' as u16, b'a' as u16, b'H' as u16, b'e' as u16, b'i' as u16, b' ' as u16, b'U' as u16, b'I' as u16, 0,
];
const UI_W: [u16; 12] =
    [b'B' as u16, b'a' as u16, b'h' as u16, b'n' as u16, b's' as u16, b'c' as u16, b'h' as u16, b'r' as u16, b'i' as u16, b'f' as u16, b't' as u16, 0];
const MONO_W: [u16; 9] = [b'C' as u16, b'o' as u16, b'n' as u16, b's' as u16, b'o' as u16, b'l' as u16, b'a' as u16, b's' as u16, 0];

const TRANSPARENT: i32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const FW_NORMAL: i32 = 400;
const FW_BOLD: i32 = 700;
/// The smallest text drawn, in pixels.
const SMALLEST: u32 = 8;

fn colorref((r, g, b): Rgb) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

/// A text as it is drawn: its face, its height in pixels, and whether it is bold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Face {
    pub(crate) name: &'static str,
    pub(crate) px: u32,
    pub(crate) bold: bool,
}

impl Face {
    pub(crate) const fn mono(px: u32, bold: bool) -> Face {
        Face { name: MONO, px, bold }
    }

    pub(crate) const fn ui(px: u32, bold: bool) -> Face {
        Face { name: UI, px, bold }
    }

    fn for_text(self, text: &str) -> Face {
        if !text.is_ascii() && text.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) {
            Face { name: CJK, ..self }
        } else {
            self
        }
    }
}

/// Short overlay strings fit on the stack; longer strings use one allocation.
fn with_text_utf16<R>(text: &str, use_text: impl FnOnce(&[u16]) -> R) -> R {
    let mut short = [0u16; 128];
    if text.len() >= short.len() {
        let mut long = Vec::with_capacity(text.len() + 1);
        long.extend(text.encode_utf16().chain(Some(0)));
        return use_text(&long);
    }
    let mut count = 0;
    for unit in text.encode_utf16() {
        short[count] = unit;
        count += 1;
    }
    use_text(&short[..=count])
}

/// `a` running into `b` by `t` (0 to 1).
pub(crate) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0)).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Maps Darner's built-in deep-purple palette to the launcher's light/dark Bento Liquid Glass palette.
fn adapt_ui_rgb(c: Rgb) -> Rgb {
    if !larp_gpu::overlay::is_light_ui() {
        // Dark Liquid Glass Bento: deep blue-black glass base + crisp bright text + sky-blue accent.
        return match c {
            theme::BG => (14, 18, 28),
            theme::BORDER => (58, 72, 102),
            theme::DIVIDER => (36, 46, 68),
            theme::ROW_HI => (30, 40, 64),
            theme::GRAPH_BG => (18, 24, 38),
            theme::PINK => (77, 107, 254),
            theme::TEXT => (243, 245, 250),
            theme::LABEL => (208, 214, 228),
            theme::MUTED => (144, 152, 172),
            other => other,
        };
    }
    // Light Liquid Glass Bento: frosted porcelain glass base + obsidian text + indigo accent.
    match c {
        theme::BG => (246, 248, 254),
        theme::BORDER => (204, 212, 232),
        theme::DIVIDER => (222, 228, 242),
        theme::ROW_HI => (224, 232, 252),
        theme::GRAPH_BG => (235, 240, 250),
        theme::PINK => (77, 107, 254),
        theme::CYAN => (32, 128, 224),
        theme::MINT => (21, 128, 82),
        theme::AMBER => (180, 107, 9),
        theme::CORAL => (200, 50, 59),
        theme::TEXT => (20, 22, 30),
        theme::LABEL => (46, 52, 66),
        theme::MUTED => (108, 116, 134),
        theme::SHADOW => (226, 232, 244),
        other => other,
    }
}

/// A picture in memory that GDI draws into: 32 bits a pixel (blue, green, red, unused), the
/// top row first.
pub(crate) struct Canvas {
    hdc: *mut c_void,
    bitmap: *mut c_void,
    old_bitmap: *mut c_void,
    bits: *mut u8,
    fonts: Vec<(Face, *mut c_void)>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: `hdc`, `bitmap`, `old_bitmap`, and cached `fonts` were created in `Canvas`.
        // Releasing them prevents leaking GDI handles and multi-MB DIBSections on every F1/F3 paint.
        unsafe {
            if !self.hdc.is_null() {
                if !self.old_bitmap.is_null() {
                    SelectObject(self.hdc, self.old_bitmap);
                }
                for (_, font) in self.fonts.drain(..) {
                    if !font.is_null() {
                        DeleteObject(font);
                    }
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                DeleteDC(self.hdc);
            }
        }
    }
}

impl Canvas {
    pub(crate) fn new(width: u32, height: u32) -> Option<Canvas> {
        if width == 0 || height == 0 {
            return None;
        }
        // SAFETY: a device context and a bitmap of our own, freed in `drop`; the bitmap's
        // memory is `width * height * 4` bytes for as long as the bitmap lives.
        unsafe {
            let hdc = CreateCompatibleDC(std::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let info = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: width as i32,
                    // Negative: the top row first.
                    height: -(height as i32),
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_pels_per_meter: 0,
                    y_pels_per_meter: 0,
                    clr_used: 0,
                    clr_important: 0,
                },
                colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(hdc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(hdc);
                return None;
            }
            let old_bitmap = SelectObject(hdc, bitmap);
            SetBkMode(hdc, TRANSPARENT);
            Some(Canvas {
                hdc,
                bitmap,
                old_bitmap,
                bits: bits.cast::<u8>(),
                fonts: Vec::new(),
                width,
                height,
            })
        }
    }

    fn pixels(&self) -> &[u8] {
        // SAFETY: the bitmap's memory (`new`); GDI has finished what it was asked to draw.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, self.width as usize * self.height as usize * 4)
        }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as `pixels`, and ours alone.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.width as usize * self.height as usize * 4)
        }
    }

    /// The picture as RGBA for `larp_gpu::overlay::show_painted`: the bytes are
    /// blue, green, red, unused in memory, turned round here. What GDI left
    /// untouched has an alpha of 0 and is made solid.
    pub(crate) fn finish(self) -> Vec<[u8; 4]> {
        self.pixels().chunks_exact(4).map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]).collect()
    }

    pub(crate) fn clear(&mut self, color: Rgb) {
        let (r, g, b) = adapt_ui_rgb(color);
        let px = [b, g, r, 0xFF];
        for chunk in self.pixels_mut().chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    }

    /// Fills the pixels from `(x0, y0)` to before `(x1, y1)`, as far as they lie in the picture.
    pub(crate) fn fill_rect(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgb) {
        let (r, g, b) = adapt_ui_rgb(color);
        let (x0, x1) = (x0.min(self.width), x1.min(self.width));
        let (y0, y1) = (y0.min(self.height), y1.min(self.height));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let w = self.width as usize;
        let px = [b, g, r, 0xFF];
        let buf = self.pixels_mut();
        for y in y0..y1 {
            let row = y as usize * w * 4;
            for chunk in buf[row + x0 as usize * 4..row + x1 as usize * 4].chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
    }

    /// The pixels from `x0` to `x1` and `y0` to `y1` (fractions of a pixel count, as far as
    /// they are covered), in a colour that runs from `left` to `right` across them and over
    /// what is there by `alpha_left` to `alpha_right`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shade(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), left: Rgb, right: Rgb, alpha_left: f32, alpha_right: f32) {
        let (left, right) = (adapt_ui_rgb(left), adapt_ui_rgb(right));
        let (w, h) = (self.width as i32, self.height as i32);
        let span = (x1 - x0).max(1.0);
        let buf = self.pixels_mut();
        for py in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cover_y = (((py + 1) as f32).min(y1) - (py as f32).max(y0)).clamp(0.0, 1.0);
            if cover_y <= 0.0 {
                continue;
            }
            for px in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cover_x = (((px + 1) as f32).min(x1) - (px as f32).max(x0)).clamp(0.0, 1.0);
                let t = ((px as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
                let a = ((alpha_left + (alpha_right - alpha_left) * t) * cover_x * cover_y).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let col = mix(left, right, t);
                let at = (py * w + px) as usize * 4;
                let p = &mut buf[at..at + 4];
                p[0] = (f32::from(p[0]) + (f32::from(col.2) - f32::from(p[0])) * a).round() as u8;
                p[1] = (f32::from(p[1]) + (f32::from(col.1) - f32::from(p[1])) * a).round() as u8;
                p[2] = (f32::from(p[2]) + (f32::from(col.0) - f32::from(p[2])) * a).round() as u8;
                p[3] = 0xFF;
            }
        }
    }

    /// A rectangle with rounded corners of `radius` and smoothed edges, filled with a colour
    /// that runs from `left` to `right` across it (or only its outline, `line` wide), over
    /// what is there by `alpha`. In pixels.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), radius: f32, left: Rgb, right: Rgb, alpha: f32, line: Option<f32>) {
        let (left, right) = (adapt_ui_rgb(left), adapt_ui_rgb(right));
        let base_a = alpha.clamp(0.0, 1.0);
        if base_a <= 0.0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let r = radius.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        let span = (x1 - x0).max(1.0);
        let buf = self.pixels_mut();
        for py in ((y0.floor() as i32) - 1).max(0)..((y1.ceil() as i32) + 1).min(h) {
            for px in ((x0.floor() as i32) - 1).max(0)..((x1.ceil() as i32) + 1).min(w) {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                // How far outside the rounded rectangle the pixel's middle lies (negative: inside).
                let qx = (fx - cx).abs() - hx;
                let qy = (fy - cy).abs() - hy;
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let inside = (0.5 - outside).clamp(0.0, 1.0);
                let cover = match line {
                    None => inside,
                    Some(l) => inside * (0.5 + outside + l).clamp(0.0, 1.0),
                };
                let a = cover * base_a;
                if a > 0.0 {
                    let t = ((fx - x0) / span).clamp(0.0, 1.0);
                    let col = mix(left, right, t);
                    let at = (py * w + px) as usize * 4;
                    let p = &mut buf[at..at + 4];
                    p[0] = (f32::from(p[0]) + (f32::from(col.2) - f32::from(p[0])) * a).round() as u8;
                    p[1] = (f32::from(p[1]) + (f32::from(col.1) - f32::from(p[1])) * a).round() as u8;
                    p[2] = (f32::from(p[2]) + (f32::from(col.0) - f32::from(p[2])) * a).round() as u8;
                    p[3] = 0xFF;
                }
            }
        }
    }

    /// How wide and how high `text` is in `face`, in pixels.
    pub(crate) fn text_size(&mut self, text: &str, face: Face) -> (i32, i32) {
        let utf16: Vec<u16> = if text.is_empty() { "Hg".encode_utf16().collect() } else { text.encode_utf16().collect() };
        // Measured in the face it is drawn in (Chinese text: a Chinese face).
        let size = self.with_face(face.for_text(text), |hdc| {
            let mut size = GdiSize { cx: 0, cy: 0 };
            // SAFETY: `utf16` holds the characters counted; room for the answer.
            unsafe { GetTextExtentPoint32W(hdc, utf16.as_ptr(), utf16.len() as i32, &mut size) };
            (size.cx, size.cy)
        });
        if text.is_empty() { (0, size.1) } else { size }
    }

    /// Draws `text` with its middle at height `mid`, its left edge (or, with `from_right`, its
    /// right edge) at `x`, without a shadow. How wide it is.
    pub(crate) fn text_mid(&mut self, x: i32, mid: i32, text: &str, face: Face, color: Rgb, from_right: bool) -> i32 {
        let (w, h) = self.text_size(text, face);
        let left = if from_right { x - w } else { x };
        self.text_from(left, mid - h / 2, text, face, color, 0, false);
        w
    }

    /// Runs `drawn` with `face` picked into the picture's device context (cached per `Canvas`).
    fn with_face<R>(&mut self, face: Face, drawn: impl FnOnce(*mut c_void) -> R) -> R {
        let key = Face {
            px: face.px.max(SMALLEST),
            ..face
        };
        let font = if let Some(&(_, cached)) = self.fonts.iter().find(|&&(f, _)| f == key) {
            cached
        } else {
            // Font face name as NUL-terminated UTF-16 (same as `windows::core::w!`).
            let (name, charset): (&[u16], u32) = match key.name {
                CJK => (&CJK_W, 134), // GB2312_CHARSET
                UI => (&UI_W, 0),
                _ => (&MONO_W, 0),
            };
            // SAFETY: cached on `self` and deleted in `Canvas::drop`; `name` is static NUL-terminated.
            let created = unsafe {
                CreateFontW(
                    -(key.px as i32),
                    0,
                    0,
                    0,
                    if key.bold { FW_BOLD } else { FW_NORMAL },
                    0,
                    0,
                    0,
                    charset,
                    0,
                    0,
                    ANTIALIASED_QUALITY,
                    0,
                    name.as_ptr(),
                )
            };
            if !created.is_null() {
                self.fonts.push((key, created));
            }
            created
        };
        // SAFETY: `font` stays alive for the lifetime of `Canvas` (or null), and `self.hdc` is valid.
        unsafe {
            let old = if font.is_null() { std::ptr::null_mut() } else { SelectObject(self.hdc, font) };
            let out = drawn(self.hdc);
            if !font.is_null() {
                SelectObject(self.hdc, old);
            }
            out
        }
    }

    /// How wide `text` is in `face`, in pixels.
    pub(crate) fn text_width(&mut self, text: &str, face: Face) -> i32 {
        if text.is_empty() {
            return 0;
        }
        with_text_utf16(text, |utf16| self.with_face(face.for_text(text), |hdc| {
            let mut size = GdiSize { cx: 0, cy: 0 };
            // SAFETY: the count excludes the terminating NUL; size has room for the answer.
            unsafe { GetTextExtentPoint32W(hdc, utf16.as_ptr(), (utf16.len() - 1) as i32, &mut size) };
            size.cx
        }))
    }

    /// As much of `text` from its start as is at most `room` pixels wide in `face`.
    pub(crate) fn fitted<'a>(&mut self, text: &'a str, face: Face, room: i32) -> &'a str {
        if text.is_empty() || room <= 0 {
            return "";
        }
        let selected = face.for_text(text);
        let fit = with_text_utf16(text, |utf16| self.with_face(selected, |hdc| {
            let mut fit = 0;
            let mut size = GdiSize { cx: 0, cy: 0 };
            // SAFETY: the string is NUL-terminated and both outputs have room. Partial widths are not needed.
            unsafe {
                GetTextExtentExPointW(hdc, utf16.as_ptr(), (utf16.len() - 1) as i32, room, &mut fit, std::ptr::null_mut(), &mut size);
            }
            fit as usize
        }));
        let mut left = fit;
        let end = text.char_indices().find_map(|(at, c)| {
            let units = c.len_utf16();
            if units > left {
                return Some(at);
            }
            left -= units;
            None
        }).unwrap_or(text.len());
        let prefix = &text[..end];
        // Clipping can remove the last CJK character and change the face used to draw.
        if selected != face.for_text(prefix) {
            return self.fitted(prefix, face, room);
        }
        prefix
    }

    /// Draws `text` with its upper left corner at `(x, y)`, over a shadow `shadow` pixels
    /// down and to the right (0: none).
    pub(crate) fn text(&mut self, x: i32, y: i32, text: &str, face: Face, color: Rgb, shadow: i32) {
        self.text_from(x, y, text, face, color, shadow, false);
    }

    /// [`Canvas::text`], its upper right corner at `(right, y)`.
    pub(crate) fn text_right(&mut self, right: i32, y: i32, text: &str, face: Face, color: Rgb, shadow: i32) {
        self.text_from(right, y, text, face, color, shadow, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn text_from(&mut self, x: i32, y: i32, text: &str, face: Face, color: Rgb, shadow: i32, from_right: bool) {
        if text.is_empty() {
            return;
        }
        with_text_utf16(text, |utf16| self.with_face(face.for_text(text), |hdc| {
            let count = (utf16.len() - 1) as i32;
            // SAFETY: the count excludes the terminating NUL; GDI clips to the picture.
            unsafe {
                let x = if from_right {
                    let mut size = GdiSize { cx: 0, cy: 0 };
                    GetTextExtentPoint32W(hdc, utf16.as_ptr(), count, &mut size);
                    x - size.cx
                } else {
                    x
                };
                if shadow > 0 && !larp_gpu::overlay::is_light_ui() {
                    SetTextColor(hdc, colorref(adapt_ui_rgb(theme::SHADOW)));
                    TextOutW(hdc, x + shadow, y + shadow, utf16.as_ptr(), count);
                }
                SetTextColor(hdc, colorref(adapt_ui_rgb(color)));
                TextOutW(hdc, x, y, utf16.as_ptr(), count);
            }
        }));
    }

}

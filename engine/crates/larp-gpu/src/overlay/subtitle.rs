//! Native D3D12 radio / NPC subtitle overlay receiver (`LARP_SUBTITLE_PORT`).
//!
//! Listens on `127.0.0.1:<LARP_SUBTITLE_PORT>` (UDP) for UTF-8 key=value lines:
//!   POS=top|bottom
//!   TAG=<station or track label>
//!   ZH=<Chinese subtitle line>
//!   EN=<English subtitle line>
//!   TTL=<milliseconds, default 6000>
//!   CLEAR=1
//!
//! Rasterizes crisp CJK + Latin text via Windows GDI (`Microsoft YaHei UI`)
//! into `overlay::Picture` so it composites cleanly onto the D3D12 back buffer
//! in exclusive fullscreen, HDR10, and frame generation.

use std::net::UdpSocket;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::{Picture, is_light_ui};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Cue {
    top: bool,
    tag: String,
    zh: String,
    en: String,
    ttl_ms: u64,
    clear: bool,
}

fn parse_packet(text: &str) -> Cue {
    let mut cue = Cue { top: false, ttl_ms: 6000, ..Default::default() };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        cue.clear = true;
        return cue;
    }
    for line in trimmed.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let val = v.trim();
            match k.trim() {
                "CLEAR" if val == "1" || val.eq_ignore_ascii_case("true") => cue.clear = true,
                "POS" => cue.top = val.eq_ignore_ascii_case("top"),
                "TAG" => cue.tag = val.to_string(),
                "ZH" => cue.zh = val.to_string(),
                "EN" => cue.en = val.to_string(),
                "TTL" => {
                    if let Ok(ms) = val.parse::<u64>() {
                        cue.ttl_ms = ms.clamp(500, 30_000);
                    }
                }
                _ => {}
            }
        }
    }
    if cue.zh.is_empty() && cue.en.is_empty() {
        cue.clear = true;
    }
    cue
}

#[cfg(windows)]
fn render_cue(cue: &Cue) -> Option<Picture> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::*;

    let light = is_light_ui();
    let bg = if light { [0xf5u8, 0xf7, 0xfb] } else { [0x12u8, 0x14, 0x1a] };
    let border = if light { [0xc8u8, 0xd4, 0xe8] } else { [0x2e, 0x36, 0x46] };
    let tag_rgb = if light { [0x3b, 0x6c, 0xf5] } else { [0x38, 0xbd, 0xf8] };
    let zh_rgb = if light { [0x12, 0x16, 0x22] } else { [0xf4, 0xf7, 0xfc] };
    let en_rgb = if light { [0x4c, 0x56, 0x6a] } else { [0xb2, 0xbe, 0xd0] };

    let mut lines: Vec<(String, [u8; 3], i32)> = Vec::new();
    if !cue.tag.is_empty() {
        lines.push((cue.tag.clone(), tag_rgb, 18));
    }
    if !cue.zh.is_empty() {
        lines.push((cue.zh.clone(), zh_rgb, 24));
    }
    if !cue.en.is_empty() {
        lines.push((cue.en.clone(), en_rgb, 19));
    }
    if lines.is_empty() {
        return None;
    }

    let w: i32 = 860;
    let pad_y: i32 = 12;
    let h: i32 = pad_y * 2 + lines.iter().map(|(_, _, sz)| sz + 8).sum::<i32>();

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    // SAFETY: standard Win32 GDI offscreen DIB rendering, all handles released before returning.
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(hdc);
            return None;
        };
        if bits.is_null() {
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            return None;
        }
        let old_bmp = SelectObject(hdc, hbmp.into());

        // Fill background + 1px border directly in BGRA DIB memory
        let buf = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let is_b = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                let c = if is_b { border } else { bg };
                let i = ((y * w + x) * 4) as usize;
                buf[i] = c[2];
                buf[i + 1] = c[1];
                buf[i + 2] = c[0];
                buf[i + 3] = 255;
            }
        }

        SetBkMode(hdc, TRANSPARENT);
        let face: Vec<u16> = "Microsoft YaHei UI\0".encode_utf16().collect();
        let mut y = pad_y;
        for (text, rgb, px) in &lines {
            let hfont = CreateFontW(
                -*px,
                0,
                0,
                0,
                if *px >= 22 { FW_SEMIBOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (FF_DONTCARE.0 | DEFAULT_PITCH.0) as u32,
                windows::core::PCWSTR(face.as_ptr()),
            );
            let old_f = SelectObject(hdc, hfont.into());
            let colorref = u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16);
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(colorref));
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT { left: 18, top: y, right: w - 18, bottom: y + *px + 8 };
            DrawTextW(hdc, &mut wide, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(hdc, old_f);
            let _ = DeleteObject(hfont.into());
            y += *px + 8;
        }
        let _ = GdiFlush();

        let mut pixels = Vec::with_capacity((w * h) as usize);
        for chunk in buf.chunks_exact(4) {
            pixels.push([chunk[2], chunk[1], chunk[0]]);
        }

        SelectObject(hdc, old_bmp);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc);

        Some(Picture { width: w as u32, height: h as u32, pixels })
    }
}

#[cfg(not(windows))]
fn render_cue(_cue: &Cue) -> Option<Picture> {
    None
}

/// Starts the background UDP subtitle receiver once if `LARP_SUBTITLE_PORT` is set.
pub(crate) fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let Ok(raw) = std::env::var("LARP_SUBTITLE_PORT") else {
            return;
        };
        let Ok(port) = raw.trim().parse::<u16>() else {
            return;
        };
        if port == 0 {
            return;
        }
        let Ok(sock) = UdpSocket::bind(("127.0.0.1", port)) else {
            tracing::warn!(port, "subtitles: failed to bind UDP port");
            return;
        };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
        tracing::info!(port, "subtitles: native D3D12 UDP overlay listening on 127.0.0.1:{port}");
        let _ = std::thread::Builder::new().name("larp-subtitles".into()).spawn(move || {
            let mut buf = [0u8; 4096];
            let mut expire: Option<Instant> = None;
            loop {
                match sock.recv(&mut buf) {
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]);
                        let cue = parse_packet(&text);
                        if cue.clear {
                            super::hide_subtitle();
                            expire = None;
                        } else if let Some(pic) = render_cue(&cue) {
                            super::show_picture_subtitle(pic, cue.top);
                            expire = Some(Instant::now() + Duration::from_millis(cue.ttl_ms));
                        }
                    }
                    Err(_) => {
                        if expire.is_some_and(|t| Instant::now() >= t) {
                            super::hide_subtitle();
                            expire = None;
                        }
                    }
                }
            }
        });
    });
}

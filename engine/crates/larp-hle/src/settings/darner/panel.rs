//! JiangChe v5.1.4 Dual-Column Midnight Titanium Liquid-Glass F3 Panel
//! (1:1 match with `jiangche_perf_panel_preview.html` dark frosted glass HUD).

use std::sync::Mutex;

use super::font::{Canvas, Face, Rgb, border, layout_scale, mix, s, text_px};

/// Dual-column F3 panel width at 100% scale (compact height, never blocks minimap).
const PANEL_WIDTH: u32 = 608;
const HISTORY: usize = 96;

#[derive(Clone, Copy)]
struct Palette {
    bg: Rgb,
    sub: Rgb,
    border: Rgb,
    divider: Rgb,
    graph_bg: Rgb,
    track: Rgb,
    text: Rgb,
    muted: Rgb,
    faint: Rgb,
    accent: Rgb,
    ok: Rgb,
    warn: Rgb,
    danger: Rgb,
    violet: Rgb,
    alpha: u8,
}

/// Midnight Titanium Dark Liquid-Glass palette (always crisp dark HUD over gameplay).
fn palette() -> Palette {
    Palette {
        bg: (20, 24, 34),
        sub: (28, 33, 46),
        border: (48, 57, 76),
        divider: (42, 50, 68),
        graph_bg: (10, 13, 20),
        track: (38, 46, 64),
        text: (242, 246, 252),
        muted: (156, 168, 186),
        faint: (108, 120, 139),
        accent: (56, 189, 248),
        ok: (74, 222, 128),
        warn: (251, 191, 36),
        danger: (248, 113, 113),
        violet: (167, 139, 250),
        alpha: 226,
    }
}

struct History {
    frame_ms: Vec<f32>,
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    last_cpu: f32,
}

static HIST: Mutex<Option<History>> = Mutex::new(None);

#[derive(Clone)]
struct PoolItem {
    name: String,
    size_text: String,
    color: Rgb,
}

#[derive(Clone)]
struct DualStats {
    fps_text: String,
    fg_text: Option<String>,
    ms_text: String,
    current_ms: Option<f32>,
    low1_text: String,
    low01_text: String,
    max_text: String,
    max_ms_val: f32,
    gpu_text: String,
    gpu_ratio: f32,
    cpu_pct: u32,
    ram_used_mb: u64,
    ram_total_mb: u64,
    ram_ratio: f32,
    vram_used_mb: u64,
    vram_budget_mb: u64,
    vram_bar_parts: Vec<(u16, Rgb)>,
    vram_bar_mark: Option<u16>,
    pools: Vec<PoolItem>,
    extra_config: Vec<(String, String)>,
    frame_ms_history: Vec<f32>,
}

fn collect_dual_stats(panel: &larp_gpu::overlay::Panel) -> DualStats {
    use larp_gpu::overlay::{Band, Tone};

    let mut fps_text = "--".to_string();
    let mut fg_text: Option<String> = None;
    let mut ms_text = "-- ms".to_string();
    let mut current_ms: Option<f32> = None;
    let mut low1_text = "--".to_string();
    let mut low01_text = "--".to_string();
    let mut max_text = String::new();
    let mut gpu_text = String::new();
    let mut gpu_ratio: f32 = 0.0;
    let mut vram_used_mb: u64 = 0;
    let mut vram_budget_mb: u64 = 0;
    let mut vram_bar_parts: Vec<(u16, Rgb)> = Vec::new();
    let mut vram_bar_mark: Option<u16> = None;
    let mut pools: Vec<PoolItem> = Vec::new();
    let mut extra_config: Vec<(String, String)> = Vec::new();

    for (idx, row) in panel.rows.iter().enumerate() {
        if let Band::Meter { parts, mark, .. } = &row.band {
            if vram_bar_parts.is_empty() && !parts.is_empty() {
                vram_bar_parts = parts
                    .iter()
                    .map(|&(w, c)| (w, (c[0], c[1], c[2])))
                    .collect();
                vram_bar_mark = *mark;
            }
            continue;
        }
        if matches!(row.band, Band::Rule | Band::Bars(_)) {
            continue;
        }

        // Row 0 is the headline FPS row: e.g. ["64", "(128)", "fps", "15.6 ms"]
        if idx == 0 && !row.spans.is_empty() {
            for sp in &row.spans {
                let t = sp.text.trim();
                if t.starts_with('(') && t.ends_with(')') {
                    fg_text = Some(t.to_string());
                } else if t.ends_with("ms") {
                    ms_text = t.to_string();
                    current_ms = extract_first_float(t);
                } else if t != "fps"
                    && fps_text == "--"
                    && t.chars().next().is_some_and(|c| c.is_ascii_digit())
                {
                    fps_text = t.to_string();
                }
            }
            continue;
        }

        let mut name = String::new();
        let mut value = String::new();
        let mut name_rgb: Option<Rgb> = None;
        for sp in &row.spans {
            if sp.column == 0 && name.is_empty() {
                name = sp.text.trim().to_string();
                if let Tone::Rgb(c) = sp.tone {
                    name_rgb = Some((c[0], c[1], c[2]));
                }
            } else {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(sp.text.trim());
            }
        }
        if name.is_empty() && value.is_empty() {
            continue;
        }

        let low = name.to_ascii_lowercase();
        let val_low = value.to_ascii_lowercase();
        let is_mem_val = val_low.contains("mb")
            || val_low.contains("gb")
            || val_low.contains("mib")
            || val_low.contains("gib");

        if low.contains("1%") && !low.contains("0.1%") {
            low1_text = value;
        } else if low.contains("0.1%") {
            low01_text = value;
        } else if low.contains("worst")
            || low.contains("max")
            || name.contains("最慢")
            || name.contains("峰值")
        {
            max_text = value;
        } else if (low == "vram" || name == "显存") && vram_used_mb == 0 {
            if let Some((u, b)) = extract_mem_pair_mb(&value) {
                vram_used_mb = u;
                vram_budget_mb = b;
            } else if let Some(v) = extract_first_float(&value) {
                vram_used_mb = (v * 1024.0).round() as u64;
            }
        } else if (low.contains("budget") || name.contains("预算")) && vram_budget_mb == 0 {
            if let Some(v) = extract_first_float(&value) {
                vram_budget_mb = (v * 1024.0).round() as u64;
            }
        } else if let Some(col) = name_rgb {
            // Colored VRAM pool row (e.g. "显卡图形堆 174 MB") — NEVER confuse with GPU %!
            if pools.len() < 6 {
                pools.push(PoolItem {
                    name,
                    size_text: value,
                    color: col,
                });
            }
        } else if name.contains("驱动") || name.contains("其余") || name.contains("堆空闲") {
            if pools.len() < 6 {
                pools.push(PoolItem {
                    name,
                    size_text: value,
                    color: (116, 132, 152),
                });
            }
        } else if !is_mem_val
            && (low.contains("gpu") || name == "显卡" || name.contains("显卡负载"))
        {
            gpu_text = value.clone();
            if let Some(p) = extract_first_float(&value) {
                gpu_ratio = if val_low.contains('%') {
                    (p / 100.0).clamp(0.0, 1.0)
                } else {
                    (p / 33.3).clamp(0.0, 1.0)
                };
            }
        } else if (name.contains("管线")
            || name.contains("着色器")
            || low.contains("pipeline")
            || low.contains("shader")
            || low.contains("copy")
            || name.contains("拷贝")
            || name.contains("帧"))
            && extra_config.len() < 3
        {
            extra_config.push((name, value));
        }
    }

    let (ram_used_mb, ram_total_mb, ram_ratio) = query_ram_mb();
    let (cpu_pct, frame_ms_history) = {
        let mut guard = HIST.lock().unwrap_or_else(|e| e.into_inner());
        let h = guard.get_or_insert_with(|| History {
            frame_ms: Vec::with_capacity(HISTORY),
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            last_cpu: 0.0,
        });
        let cpu = sample_cpu_ratio(
            &mut h.prev_idle,
            &mut h.prev_kernel,
            &mut h.prev_user,
            &mut h.last_cpu,
        );
        if let Some(ms) = current_ms {
            if h.frame_ms.len() >= HISTORY {
                h.frame_ms.remove(0);
            }
            h.frame_ms.push(ms.clamp(1.0, 120.0));
        }
        (
            (cpu * 100.0).round().clamp(0.0, 100.0) as u32,
            h.frame_ms.clone(),
        )
    };

    // Always compute real rolling max spike from history if not provided
    let max_ms_val = frame_ms_history.iter().copied().fold(0.0f32, f32::max);
    if max_text.is_empty() {
        max_text = if max_ms_val > 0.1 {
            format!("{:.1} ms", max_ms_val)
        } else {
            "--".to_string()
        };
    }

    // If engine didn't provide an explicit GPU % row, derive GPU frame budget load cleanly from frame_ms
    if gpu_text.is_empty() {
        if let Some(ms) = current_ms {
            let load = ((ms / 16.67) * 100.0).clamp(5.0, 100.0);
            gpu_ratio = (load / 100.0).clamp(0.0, 1.0);
            gpu_text = format!("{:.0}% · {:.1} ms", load, ms);
        } else {
            gpu_text = "--".to_string();
        }
    }

    DualStats {
        fps_text,
        fg_text,
        ms_text,
        current_ms,
        low1_text,
        low01_text,
        max_text,
        max_ms_val,
        gpu_text,
        gpu_ratio,
        cpu_pct,
        ram_used_mb,
        ram_total_mb,
        ram_ratio,
        vram_used_mb,
        vram_budget_mb,
        vram_bar_parts,
        vram_bar_mark,
        pools,
        extra_config,
        frame_ms_history,
    }
}

/// Renders the compact 2-column JiangChe Midnight Titanium Liquid-Glass F3 overlay.
pub(crate) fn render_dual_stats(
    panel: &larp_gpu::overlay::Panel,
    pct: u32,
) -> Option<(Canvas, u8)> {
    let st = collect_dual_stats(panel);
    let p = palette();
    let lp = layout_scale(pct);
    let line = border(pct);

    let w = s(PANEL_WIDTH, lp);
    let pad = s(18, lp);
    let gap = s(16, lp);
    let col_w = (w - pad * 2 - gap) / 2;
    let header_h = s(46, lp);
    let body_h = s(260, lp);
    let h = pad + header_h + body_h + pad;

    let mut c = Canvas::new(w, h)?;
    // Base Midnight Titanium dark liquid-glass backdrop (outer 16px rounded corners clipped in darner.rs)
    c.clear(p.bg);

    // ── Header row ──
    let hy = pad;
    let fps_face = Face::ui(text_px(30, pct), true);
    let fps_col = match st.fps_text.parse::<f32>().ok() {
        Some(v) if v < 20.0 => p.danger,
        Some(v) if v < 28.0 => p.warn,
        _ => p.text,
    };
    c.text(
        pad as i32,
        (hy.saturating_sub(s(3, lp))) as i32,
        &st.fps_text,
        fps_face,
        fps_col,
        0,
    );
    let mut cx = pad as i32 + c.text_width(&st.fps_text, fps_face) + s(6, lp) as i32;
    if let Some(ref fg) = st.fg_text {
        let fg_face = Face::ui(text_px(16, pct), true);
        c.text(cx, (hy + s(9, lp)) as i32, fg, fg_face, p.ok, 0);
        cx += c.text_width(fg, fg_face) + s(6, lp) as i32;
    }
    let unit_face = Face::mono(text_px(11, pct), false);
    c.text(cx, (hy + s(13, lp)) as i32, "FPS", unit_face, p.faint, 0);
    cx += c.text_width("FPS", unit_face) + s(10, lp) as i32;

    // Rounded pill for frame time ("15.6 ms")
    let ms_face = Face::mono(text_px(11, pct), true);
    let ms_w = c.text_width(&st.ms_text, ms_face) as u32;
    let pill_w = ms_w + s(14, lp);
    let pill_h = s(20, lp);
    let pill_x = cx as u32;
    let pill_y = hy + s(8, lp);
    c.round_rect(
        (
            pill_x as f32,
            pill_y as f32,
            (pill_x + pill_w) as f32,
            (pill_y + pill_h) as f32,
        ),
        (pill_h / 2) as f32,
        p.sub,
        p.sub,
        1.0,
        None,
    );
    c.round_rect(
        (
            pill_x as f32,
            pill_y as f32,
            (pill_x + pill_w) as f32,
            (pill_y + pill_h) as f32,
        ),
        (pill_h / 2) as f32,
        p.border,
        p.border,
        0.75,
        Some(1.0),
    );
    c.text(
        (pill_x + s(7, lp)) as i32,
        (pill_y + s(3, lp)) as i32,
        &st.ms_text,
        ms_face,
        p.muted,
        0,
    );

    // Right side of header: emerald live dot + brand + latency subline
    let brand_face = Face::ui(text_px(12, pct), true);
    let brand_txt = "JiangChe v5.1.4";
    let bw = c.text_width(brand_txt, brand_face) as u32;
    let dot_d = s(7, lp).max(5);
    let dot_x = (w - pad).saturating_sub(bw + dot_d + s(6, lp));
    let dot_y = hy + s(6, lp);
    c.round_rect(
        (
            dot_x as f32,
            dot_y as f32,
            (dot_x + dot_d) as f32,
            (dot_y + dot_d) as f32,
        ),
        (dot_d / 2) as f32,
        p.ok,
        p.ok,
        1.0,
        None,
    );
    c.text_right(
        (w - pad) as i32,
        (hy + s(2, lp)) as i32,
        brand_txt,
        brand_face,
        p.text,
        0,
    );
    let sub_tag = if st.fg_text.is_some() {
        "Frame Gen Active · F2 Compact / F3 Hide"
    } else {
        "Live Telemetry · F2 Compact / F3 Hide"
    };
    c.text_right(
        (w - pad) as i32,
        (hy + s(19, lp)) as i32,
        sub_tag,
        Face::ui(text_px(10, pct), false),
        p.accent,
        0,
    );

    // Header divider
    let div_y = pad + header_h - s(7, lp);
    c.fill_rect(pad, div_y, w - pad, div_y + line, p.divider);

    let top_y = pad + header_h;
    let col1_x = pad;
    let col2_x = pad + col_w + gap;
    let card_r = s(10, lp) as f32;
    let in_pad = s(12, lp);
    let f_head = Face::ui(text_px(11, pct), true);
    let f_lbl = Face::ui(text_px(11, pct), false);
    let f_val = Face::mono(text_px(11, pct), true);
    let f_tiny = Face::ui(text_px(10, pct), false);
    let f_tiny_m = Face::mono(text_px(10, pct), true);

    let draw_subcard = |c: &mut Canvas, x0: u32, y0: u32, x1: u32, y1: u32| {
        let rect = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
        c.round_rect(rect, card_r, p.sub, p.sub, 1.0, None);
        c.round_rect(rect, card_r, p.border, p.border, 0.85, Some(1.0));
    };

    // ══════════════════ LEFT COLUMN ══════════════════
    // 1) Frame Pacing sub-card
    let fp_h = s(80, lp);
    draw_subcard(&mut c, col1_x, top_y, col1_x + col_w, top_y + fp_h);
    c.text(
        (col1_x + in_pad) as i32,
        (top_y + s(8, lp)) as i32,
        "Frame Rate & Pacing",
        f_head,
        p.muted,
        0,
    );
    c.text_right(
        (col1_x + col_w - in_pad) as i32,
        (top_y + s(9, lp)) as i32,
        "60s Window",
        f_tiny,
        p.faint,
        0,
    );
    let r_step = s(17, lp);
    let mut ry = top_y + s(26, lp);
    let spike_col = if st.max_ms_val > 40.0 {
        p.danger
    } else if st.max_ms_val > 25.0 {
        p.warn
    } else {
        p.text
    };
    for (lbl, val, col) in [
        ("1% Low", st.low1_text.as_str(), p.ok),
        ("0.1% Low", st.low01_text.as_str(), p.warn),
        ("Max Spike", st.max_text.as_str(), spike_col),
    ] {
        c.text((col1_x + in_pad) as i32, ry as i32, lbl, f_lbl, p.muted, 0);
        let fit = c.fitted(val, f_val, (col_w - in_pad * 2 - s(76, lp)) as i32);
        c.text_right(
            (col1_x + col_w - in_pad) as i32,
            ry as i32,
            fit,
            f_val,
            col,
            0,
        );
        ry += r_step;
    }

    // 2) Live Frame-Time Graph with 16.7ms / 33.3ms dashed reference lines
    let gr_y = top_y + fp_h + s(12, lp);
    let gr_h = s(92, lp);
    c.text(
        col1_x as i32,
        gr_y as i32,
        "Frame Time Graph",
        f_head,
        p.muted,
        0,
    );
    c.text_right(
        (col1_x + col_w) as i32,
        (gr_y + s(1, lp)) as i32,
        "16.7 / 33.3 ms Ref",
        f_tiny,
        p.faint,
        0,
    );
    let gx0 = col1_x;
    let gy0 = gr_y + s(18, lp);
    let gx1 = col1_x + col_w;
    let gy1 = gr_y + gr_h;
    c.round_rect(
        (gx0 as f32, gy0 as f32, gx1 as f32, gy1 as f32),
        card_r,
        p.graph_bg,
        p.graph_bg,
        1.0,
        None,
    );
    c.round_rect(
        (gx0 as f32, gy0 as f32, gx1 as f32, gy1 as f32),
        card_r,
        p.border,
        p.border,
        0.75,
        Some(1.0),
    );
    let gp = s(5, lp);
    let igx0 = gx0 + gp;
    let igy0 = gy0 + gp;
    let igx1 = gx1.saturating_sub(gp);
    let igy1 = gy1.saturating_sub(gp);
    let gh = igy1.saturating_sub(igy0).max(1);
    let gw = igx1.saturating_sub(igx0).max(1);
    let max_ms = 45.0f32;
    // Dashed 33.3ms (30fps) & 16.7ms (60fps) lines
    for &(ref_ms, ref_col) in &[(33.3f32, p.warn), (16.7f32, p.ok)] {
        let ry_line = igy1
            .saturating_sub(((ref_ms / max_ms).clamp(0.0, 1.0) * gh as f32).round() as u32)
            .max(igy0);
        let mut x = igx0;
        while x + 3 < igx1 {
            c.fill_rect(
                x,
                ry_line,
                (x + 3).min(igx1),
                (ry_line + 1).min(igy1),
                mix(p.graph_bg, ref_col, 0.52),
            );
            x += 6;
        }
    }
    // Smooth filled curve from frame_ms_history
    let n = st.frame_ms_history.len();
    if n > 0 {
        for dx in 0..gw {
            let idx = (dx as usize * HISTORY) / gw as usize;
            let back = HISTORY.saturating_sub(1 + idx);
            let Some(&ms) = n
                .checked_sub(1 + back)
                .and_then(|k| st.frame_ms_history.get(k))
            else {
                continue;
            };
            let bar_h = ((ms / max_ms).clamp(0.0, 1.0) * gh as f32).round() as u32;
            if bar_h > 0 {
                let top_px = igy1.saturating_sub(bar_h).max(igy0);
                let curve_col = if ms > 33.3 { p.warn } else { p.accent };
                let fill_col = mix(p.graph_bg, curve_col, 0.24);
                c.fill_rect(igx0 + dx, top_px, igx0 + dx + 1, igy1, fill_col);
                c.fill_rect(
                    igx0 + dx,
                    top_px,
                    igx0 + dx + 1,
                    (top_px + 2).min(igy1),
                    curve_col,
                );
            }
        }
    }

    // 3) Extra Render / Pipeline status sub-card
    let cfg_y = gr_y + gr_h + s(12, lp);
    let cfg_h = (top_y + body_h).saturating_sub(cfg_y);
    if cfg_h >= s(40, lp) {
        draw_subcard(&mut c, col1_x, cfg_y, col1_x + col_w, cfg_y + cfg_h);
        c.text(
            (col1_x + in_pad) as i32,
            (cfg_y + s(8, lp)) as i32,
            "Engine & Pipeline",
            f_head,
            p.muted,
            0,
        );
        let mut cy = cfg_y + s(26, lp);
        if st.extra_config.is_empty() {
            c.text(
                (col1_x + in_pad) as i32,
                cy as i32,
                "Shader Pipelines",
                f_lbl,
                p.muted,
                0,
            );
            c.text_right(
                (col1_x + col_w - in_pad) as i32,
                cy as i32,
                "Cached · Smooth",
                f_val,
                p.ok,
                0,
            );
        } else {
            for (k, v) in st.extra_config.iter().take(2) {
                c.text((col1_x + in_pad) as i32, cy as i32, k, f_lbl, p.muted, 0);
                let fit = c.fitted(v, f_val, (col_w - in_pad * 2 - s(76, lp)) as i32);
                c.text_right(
                    (col1_x + col_w - in_pad) as i32,
                    cy as i32,
                    fit,
                    f_val,
                    p.text,
                    0,
                );
                cy += s(17, lp);
            }
        }
    }

    // ══════════════════ RIGHT COLUMN ══════════════════
    // 1) Hardware Load (CPU / GPU / RAM) sub-card
    let hw_h = s(112, lp);
    draw_subcard(&mut c, col2_x, top_y, col2_x + col_w, top_y + hw_h);
    c.text(
        (col2_x + in_pad) as i32,
        (top_y + s(8, lp)) as i32,
        "Hardware Load & System RAM",
        f_head,
        p.muted,
        0,
    );
    let bar_x0 = col2_x + in_pad;
    let bar_x1 = col2_x + col_w - in_pad;
    let bar_w = bar_x1.saturating_sub(bar_x0);
    let bar_h = s(6, lp).max(4);
    let bar_r = (bar_h / 2) as f32;
    let ram_label = if st.ram_total_mb > 0 {
        format!(
            "{:.1} / {:.0} GB",
            st.ram_used_mb as f64 / 1024.0,
            st.ram_total_mb as f64 / 1024.0
        )
    } else {
        "--".to_string()
    };
    let mut hy2 = top_y + s(27, lp);
    for (lbl, val, ratio, c_left, c_right, val_col) in [
        (
            "Processor (CPU)",
            format!("{}%", st.cpu_pct),
            st.cpu_pct as f32 / 100.0,
            p.accent,
            p.accent,
            p.text,
        ),
        (
            "GPU Frame Load",
            st.gpu_text.clone(),
            st.gpu_ratio,
            p.accent,
            p.ok,
            if st.current_ms.is_some_and(|m| m > 33.3) {
                p.warn
            } else {
                p.ok
            },
        ),
        (
            "System RAM",
            ram_label,
            st.ram_ratio,
            p.violet,
            p.violet,
            if st.ram_ratio > 0.90 { p.warn } else { p.text },
        ),
    ] {
        c.text(bar_x0 as i32, hy2 as i32, lbl, f_lbl, p.muted, 0);
        let fit = c.fitted(&val, f_val, (bar_w.saturating_sub(s(88, lp))) as i32);
        c.text_right(bar_x1 as i32, hy2 as i32, fit, f_val, val_col, 0);
        let by = hy2 + s(16, lp);
        c.round_rect(
            (bar_x0 as f32, by as f32, bar_x1 as f32, (by + bar_h) as f32),
            bar_r,
            p.track,
            p.track,
            1.0,
            None,
        );
        let fill_w = (ratio.clamp(0.0, 1.0) * bar_w as f32).round() as u32;
        if fill_w > 0 {
            let fx1 = (bar_x0 + fill_w).min(bar_x1);
            c.round_rect(
                (bar_x0 as f32, by as f32, fx1 as f32, (by + bar_h) as f32),
                bar_r,
                c_left,
                c_right,
                1.0,
                None,
            );
        }
        hy2 += s(27, lp);
    }

    // 2) VRAM by Pool sub-card
    let vr_y = top_y + hw_h + s(12, lp);
    let vr_h = (top_y + body_h).saturating_sub(vr_y);
    draw_subcard(&mut c, col2_x, vr_y, col2_x + col_w, vr_y + vr_h);
    c.text(
        bar_x0 as i32,
        (vr_y + s(8, lp)) as i32,
        "VRAM Pool Breakdown",
        f_head,
        p.muted,
        0,
    );
    let vram_str = if st.vram_budget_mb > 0 {
        format!(
            "{:.1} / {:.1} GB",
            st.vram_used_mb as f64 / 1024.0,
            st.vram_budget_mb as f64 / 1024.0
        )
    } else if st.vram_used_mb > 0 {
        format!("{:.1} GB", st.vram_used_mb as f64 / 1024.0)
    } else {
        "--".to_string()
    };
    let over_vram = st.vram_budget_mb > 0 && st.vram_used_mb > st.vram_budget_mb;
    c.text_right(
        bar_x1 as i32,
        (vr_y + s(8, lp)) as i32,
        &vram_str,
        f_val,
        if over_vram { p.danger } else { p.text },
        0,
    );

    // Stacked multi-color VRAM bar + DXGI budget marker
    let sb_y = vr_y + s(27, lp);
    let sb_h = s(8, lp).max(6);
    c.round_rect(
        (
            bar_x0 as f32,
            sb_y as f32,
            bar_x1 as f32,
            (sb_y + sb_h) as f32,
        ),
        (sb_h / 2) as f32,
        p.track,
        p.track,
        1.0,
        None,
    );
    if !st.vram_bar_parts.is_empty() {
        let mut x = bar_x0;
        for &(share, col) in &st.vram_bar_parts {
            let pw = ((u64::from(share.min(1000)) * u64::from(bar_w)) / 1000) as u32;
            if pw > 0 && x < bar_x1 {
                let end = (x + pw).min(bar_x1);
                c.fill_rect(x, sb_y, end, sb_y + sb_h, col);
                x = end;
            }
        }
        if let Some(mark) = st.vram_bar_mark {
            let mx = bar_x0 + ((u64::from(mark.min(1000)) * u64::from(bar_w)) / 1000) as u32;
            if mx > bar_x0 && mx < bar_x1 {
                c.fill_rect(
                    mx,
                    sb_y.saturating_sub(1),
                    (mx + 2).min(bar_x1),
                    sb_y + sb_h + 1,
                    p.text,
                );
            }
        }
    } else if st.vram_budget_mb > 0 {
        let ratio = (st.vram_used_mb as f32 / st.vram_budget_mb as f32).clamp(0.0, 1.0);
        let fw = (ratio * bar_w as f32).round() as u32;
        if fw > 0 {
            c.round_rect(
                (
                    bar_x0 as f32,
                    sb_y as f32,
                    (bar_x0 + fw).min(bar_x1) as f32,
                    (sb_y + sb_h) as f32,
                ),
                (sb_h / 2) as f32,
                if over_vram { p.danger } else { p.accent },
                if over_vram { p.danger } else { p.ok },
                1.0,
                None,
            );
        }
    }

    // 2-column legend of top 6 VRAM pools with circular colored dots
    let half_w = (bar_w.saturating_sub(s(12, lp))) / 2;
    let leg_y0 = sb_y + sb_h + s(11, lp);
    let dot_s = s(7, lp).max(5);
    for (i, pool) in st.pools.iter().take(6).enumerate() {
        let col_idx = i % 2;
        let row_idx = i / 2;
        let lx = bar_x0 + if col_idx == 1 { half_w + s(12, lp) } else { 0 };
        let ly = leg_y0 + row_idx as u32 * s(19, lp);
        c.round_rect(
            (
                lx as f32,
                (ly + s(4, lp)) as f32,
                (lx + dot_s) as f32,
                (ly + s(4, lp) + dot_s) as f32,
            ),
            (dot_s / 2) as f32,
            pool.color,
            pool.color,
            1.0,
            None,
        );
        let name_x = lx + dot_s + s(5, lp);
        let fit_n = c.fitted(
            &pool.name,
            f_tiny,
            (half_w.saturating_sub(dot_s + s(48, lp))) as i32,
        );
        c.text(name_x as i32, ly as i32, fit_n, f_tiny, p.muted, 0);
        c.text_right(
            (lx + half_w) as i32,
            (ly + s(1, lp)) as i32,
            &pool.size_text,
            f_tiny_m,
            p.text,
            0,
        );
    }

    // Bottom VRAM status footer with subtle divider
    let foot_div_y = vr_y + vr_h - s(24, lp);
    c.fill_rect(bar_x0, foot_div_y, bar_x1, foot_div_y + line, p.divider);
    let foot_y = vr_y + vr_h - s(19, lp);
    let foot_txt = if over_vram {
        "Over DXGI Budget · Lower Textures"
    } else {
        "Healthy Headroom · No Downgrade"
    };
    c.text(
        bar_x0 as i32,
        foot_y as i32,
        foot_txt,
        f_tiny,
        if over_vram { p.danger } else { p.ok },
        0,
    );

    Some((c, p.alpha))
}

fn extract_first_float(s: &str) -> Option<f32> {
    let mut start = None;
    for (i, ch) in s.char_indices() {
        if ch.is_ascii_digit() {
            start.get_or_insert(i);
        } else if ch == '.' && start.is_some() {
            continue;
        } else if let Some(st) = start {
            if let Ok(v) = s[st..i].parse::<f32>() {
                return Some(v);
            }
            start = None;
        }
    }
    start.and_then(|st| s[st..].parse::<f32>().ok())
}

fn extract_mem_pair_mb(s: &str) -> Option<(u64, u64)> {
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() < 2 {
        return None;
    }
    let parse_mb = |seg: &str| -> Option<u64> {
        let v = extract_first_float(seg)?;
        let low = seg.to_ascii_lowercase();
        if low.contains("gb")
            || low.contains("gib")
            || (v < 64.0 && !low.contains("mb") && !low.contains("mib"))
        {
            Some((v * 1024.0).round() as u64)
        } else {
            Some(v.round() as u64)
        }
    };
    let used = parse_mb(parts[0])?;
    let budget = parse_mb(parts.last()?)?;
    (budget > 0).then_some((used, budget))
}

fn query_ram_mb() -> (u64, u64, f32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut st: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        st.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut st) } != 0 && st.ullTotalPhys > 0 {
            let total = st.ullTotalPhys / (1024 * 1024);
            let avail = st.ullAvailPhys / (1024 * 1024);
            let used = total.saturating_sub(avail);
            let ratio = (st.dwMemoryLoad as f32 / 100.0).clamp(0.0, 1.0);
            return (used, total, ratio);
        }
    }
    (0, 0, 0.0)
}

fn sample_cpu_ratio(
    prev_idle: &mut u64,
    prev_kernel: &mut u64,
    prev_user: &mut u64,
    last: &mut f32,
) -> f32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let to_u64 = |ft: FILETIME| ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        let (mut idle, mut kernel, mut user) = (
            FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
        );
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let (i, k, u) = (to_u64(idle), to_u64(kernel), to_u64(user));
            if *prev_kernel != 0 || *prev_user != 0 {
                let di = i.saturating_sub(*prev_idle);
                let dk = k.saturating_sub(*prev_kernel);
                let du = u.saturating_sub(*prev_user);
                let total = dk.saturating_add(du);
                if total > 0 {
                    *last = (total.saturating_sub(di) as f32 / total as f32).clamp(0.0, 1.0);
                }
            }
            (*prev_idle, *prev_kernel, *prev_user) = (i, k, u);
        }
    }
    *last
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_gpu::overlay::{Band, Panel, Row, Span, Tone};

    #[test]
    fn vram_meter_uses_per_mille_scale_not_u16_max() {
        let panel = Panel {
            columns: 2,
            rows: vec![
                Row {
                    band: Band::Plain,
                    spans: vec![
                        Span {
                            column: 0,
                            text: "VRAM".into(),
                            tone: Tone::Text,
                        },
                        Span {
                            column: 1,
                            text: "5.6 / 6.8 GB".into(),
                            tone: Tone::Value,
                        },
                    ],
                },
                Row {
                    band: Band::Meter {
                        parts: vec![(820, [56, 189, 248])],
                        mark: Some(900),
                        thick: 8,
                    },
                    spans: Vec::new(),
                },
            ],
        };
        let (canvas, _alpha) = render_dual_stats(&panel, 100).expect("panel renders");
        let w = canvas.width as usize;
        let h = canvas.height as usize;
        let rgba = canvas.finish();
        // Count pixels matching the accent blue [56, 189, 248] in the VRAM bar rows.
        // At 100% scale, total width is 608 and right-column bar width is ~252 px; 82% is ~206 px wide.
        let mut max_row_blue = 0usize;
        for y in 0..h {
            let count = (0..w)
                .filter(|&x| {
                    let px = rgba[y * w + x];
                    px[0] == 56 && px[1] == 189 && px[2] == 248
                })
                .count();
            if count > max_row_blue {
                max_row_blue = count;
            }
        }
        assert!(
            max_row_blue >= 180,
            "expected ~82% VRAM bar (~206px), got max {max_row_blue}px"
        );
    }
}

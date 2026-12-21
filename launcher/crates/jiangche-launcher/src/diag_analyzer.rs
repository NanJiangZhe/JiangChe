//! Engine-level one-click deep log diagnostics and quick-fix analyzer.
//!
//! Scans `%LOCALAPPDATA%\JiangChe VI\logs\game-*.log` (reads up to the 2 most recent valid logs)
//! with zero extra dependencies in pure Rust:
//! - Native FPS (min / p10 / median / max), `prep_ms`, normalized `prep_ms / 1k draws`, `draws/frame`;
//! - Frame generation backend (Direct NGX / Streamline / FSR / XeSS / Off), `hudless`, rain fix state;
//! - VRAM watermark, `compacted`, `no_room`, `dropped`, RAM, and commit (`committed_mb`, `pc_ram_free_mb`);
//! - Hitch attribution (`thin_wait_ms` CPU submit wait vs `gpu_wait_ms` vs `prep_ms`);
//! - Data-backed prescriptions with one-click fixes ([`QuickFix`]) and side-by-side comparison of the last two sessions.

use std::path::{Path, PathBuf};

use crate::telemetry::Severity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickFix {
    /// 8 GB VRAM crash / out-of-memory: lower textures to Low and lock 3x/4x FG back to 2x.
    LowerTextureAndLock2x,
    /// Frequent VRAM compaction: switch textures to Balanced (1 tier down) with minimal quality loss.
    SwitchToBalancedTexture,
    /// Clear silent 30 FPS cap: set FPS cap to 60 FPS.
    Unlock60Fps,
    /// Quarantine `bin\dxgi.dll` (fixes AMD warm-up/runtime 0x887A0005 conflicts).
    DisableDxgiProxy,
    /// Remove leftover `bin\winmm.dll` (avoids interfering with RTX 40/50 direct NGX or DLSS upscaling).
    CleanStrayWinmm,
}

impl QuickFix {
    pub fn button_label(self) -> &'static str {
        match self {
            QuickFix::LowerTextureAndLock2x => "Lower textures + lock 2x FG",
            QuickFix::SwitchToBalancedTexture => "Use balanced textures",
            QuickFix::Unlock60Fps => "Unlock 60 FPS",
            QuickFix::DisableDxgiProxy => "Quarantine dxgi.dll",
            QuickFix::CleanStrayWinmm => "Remove winmm.dll",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Prescription {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub fix: Option<QuickFix>,
}

#[derive(Clone, Debug, Default)]
pub struct LogSummary {
    pub file_name: String,
    pub path: PathBuf,
    pub gameplay_samples: usize,
    pub duration_secs: u64,
    pub fps_min: f32,
    pub fps_p10: f32,
    pub fps_med: f32,
    pub fps_max: f32,
    pub prep_med_ms: f32,
    pub prep_per_1k_draws_med: f32,
    pub draws_med: u32,
    pub draws_max: u32,
    pub fg_backend: String,
    pub hudless_active: bool,
    pub rain_fix_active: bool,
    pub vram_peak_mb: u64,
    pub vram_budget_mb: u64,
    pub vram_compacted: u64,
    pub vram_no_room: u64,
    pub vram_dropped: u64,
    pub ram_med_mb: u64,
    pub commit_peak_mb: u64,
    pub pc_ram_free_min_mb: u64,
    pub hitch_total: usize,
    pub hitch_max_ms: f32,
    pub hitch_cpu_wait_pct: u32,
    pub hitch_gpu_wait_pct: u32,
    pub hitch_prep_pct: u32,
    pub error_count: usize,
    pub device_removed: bool,
    pub locked_30_hint: bool,
}

impl LogSummary {
    pub fn duration_text(&self) -> String {
        let s = self.duration_secs;
        if s >= 3600 {
            format!("{}h {}m", s / 3600, (s % 3600) / 60)
        } else if s >= 60 {
            format!("{}m {}s", s / 60, s % 60)
        } else {
            format!("{s}s")
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogDiagBundle {
    pub log_dir: PathBuf,
    pub latest: LogSummary,
    pub previous: Option<LogSummary>,
    pub prescriptions: Vec<Prescription>,
}

/// Scans the newest 1-2 `game-*.log` files in `log_dir` containing gameplay data.
pub fn analyze_dir(log_dir: &Path, launcher_dir: Option<&Path>) -> Result<LogDiagBundle, String> {
    let entries = std::fs::read_dir(log_dir)
        .map_err(|e| format!("Failed to read log directory {}: {e}", log_dir.display()))?;

    let mut files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with("game-") || !lower.ends_with(".log") {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        files.push((mtime, path));
    }

    if files.is_empty() {
        return Err(format!(
            "No game-*.log found in {} yet (launch and play briefly first).",
            log_dir.display()
        ));
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));

    let mut parsed: Vec<LogSummary> = Vec::new();
    for (_, path) in files.iter().take(6) {
        if let Ok(sum) = parse_game_log(path) {
            if sum.gameplay_samples > 0 || sum.device_removed || sum.error_count > 0 {
                parsed.push(sum);
                if parsed.len() >= 2 {
                    break;
                }
            }
        }
    }

    let Some(latest) = parsed.first().cloned() else {
        return Err("Recent game-*.log files contain only startup or precompile entries; no in-game FPS samples yet.".to_string());
    };
    let previous = parsed.get(1).cloned();
    let prescriptions = diagnose(&latest, launcher_dir);

    Ok(LogDiagBundle {
        log_dir: log_dir.to_path_buf(),
        latest,
        previous,
        prescriptions,
    })
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for ch in chars.by_ref() {
                if ch.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_f32_kv(line: &str, key: &str) -> Option<f32> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

fn extract_u64_kv(line: &str, key: &str) -> Option<u64> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u64>().ok()
}

/// Parses `larp_gpu::host: 27.1 fps, 36.9 ms/frame (8.0 ms preparing: ...), 6854 draws/frame`.
fn parse_host_fps_line(line: &str) -> Option<(f32, f32, u32)> {
    let tag = "larp_gpu::host:";
    let pos = line.find(tag)?;
    let rest = line[pos + tag.len()..].trim_start();
    let fps_end = rest.find(" fps,")?;
    let fps = rest[..fps_end].trim().parse::<f32>().ok()?;

    let prep_open = rest.find('(')?;
    let prep_rest = &rest[prep_open + 1..];
    let prep_end = prep_rest.find(" ms preparing:")?;
    let prep_ms = prep_rest[..prep_end].trim().parse::<f32>().ok()?;

    let draws_tag = " draws/frame";
    let draws_end = rest.find(draws_tag)?;
    let before_draws = rest[..draws_end].trim_end();
    let draws_start = before_draws
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let draws = before_draws[draws_start..].parse::<u32>().ok()?;
    Some((fps, prep_ms, draws))
}

fn median_f32(vals: &mut [f32]) -> f32 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    vals[vals.len() / 2]
}

fn median_u64(vals: &mut [u64]) -> u64 {
    if vals.is_empty() {
        return 0;
    }
    vals.sort_unstable();
    vals[vals.len() / 2]
}

pub fn parse_game_log(path: &Path) -> Result<LogSummary, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut sum = LogSummary {
        file_name: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("game.log")
            .to_string(),
        path: path.to_path_buf(),
        fg_backend: "Disabled".to_string(),
        pc_ram_free_min_mb: u64::MAX,
        ..Default::default()
    };

    let mut fps_list: Vec<f32> = Vec::new();
    let mut prep_list: Vec<f32> = Vec::new();
    let mut ppk_list: Vec<f32> = Vec::new();
    let mut draws_list: Vec<u64> = Vec::new();
    let mut ram_list: Vec<u64> = Vec::new();
    let mut hitch_cpu_wait = 0usize;
    let mut hitch_gpu_wait = 0usize;
    let mut hitch_prep = 0usize;

    for raw_line in raw.lines() {
        let line = strip_ansi(raw_line);

        if line.contains("0x887A0005")
            || line.contains("DXGI_ERROR_DEVICE_REMOVED")
            || line.contains("device removed")
        {
            sum.device_removed = true;
        }
        if line.contains(" ERROR ") || line.contains("PANIC") {
            sum.error_count += 1;
        }
        if line.contains("rain fix: live toggle available enabled=true") {
            sum.rain_fix_active = true;
        }
        if line.contains("DLSS frame generation (direct NGX): feature created") {
            sum.fg_backend = "DLSS-G (direct NGX)".to_string();
        } else if line.contains("DLSS frame generation: running") {
            if sum.fg_backend == "Disabled" {
                sum.fg_backend = "DLSS-G (Streamline)".to_string();
            }
            if line.contains("hudless=true") {
                sum.hudless_active = true;
            }
        } else if line.contains("FSR frame generation: context made") && sum.fg_backend == "Disabled" {
            sum.fg_backend = "FSR 3 Frame Gen".to_string();
        } else if line.contains("XeSS frame generation") && sum.fg_backend == "Disabled" {
            sum.fg_backend = "XeSS Frame Gen".to_string();
        }

        if let Some((fps, prep_ms, draws)) = parse_host_fps_line(&line) {
            // Skip menus and loading screens (draws < 1000).
            if draws >= 1000 {
                fps_list.push(fps);
                prep_list.push(prep_ms);
                ppk_list.push(prep_ms / (draws as f32 / 1000.0));
                draws_list.push(u64::from(draws));
            }
        }

        if line.contains("hitch:") {
            sum.hitch_total += 1;
            let dt = extract_f32_kv(&line, "dt_ms=").unwrap_or(0.0);
            if dt > sum.hitch_max_ms {
                sum.hitch_max_ms = dt;
            }
            let thin = extract_f32_kv(&line, "thin_wait_ms=").unwrap_or(0.0);
            let gpu = extract_f32_kv(&line, "gpu_wait_ms=").unwrap_or(0.0);
            let prep = extract_f32_kv(&line, "prep_ms=").unwrap_or(0.0);
            if gpu >= thin && gpu >= prep && gpu >= dt * 0.25 {
                hitch_gpu_wait += 1;
            } else if prep > thin && prep >= dt * 0.25 {
                hitch_prep += 1;
            } else {
                hitch_cpu_wait += 1;
            }
        }

        if line.contains("card memory summary") {
            if let Some(v) = extract_u64_kv(&line, "card_mb=") {
                sum.vram_peak_mb = sum.vram_peak_mb.max(v);
            }
            if let Some(v) = extract_u64_kv(&line, "budget_mb=") {
                if v > 0 {
                    sum.vram_budget_mb = sum.vram_budget_mb.max(v);
                }
            }
            if let Some(v) = extract_u64_kv(&line, "compacted=") {
                sum.vram_compacted = sum.vram_compacted.max(v);
            }
            if let Some(v) = extract_u64_kv(&line, "no_room=") {
                sum.vram_no_room = sum.vram_no_room.max(v);
            }
            if let Some(v) = extract_u64_kv(&line, "dropped=") {
                sum.vram_dropped = sum.vram_dropped.max(v);
            }
            if let Some(v) = extract_u64_kv(&line, "ram_mb=") {
                ram_list.push(v);
            }
            if let Some(v) = extract_u64_kv(&line, "committed_mb=") {
                sum.commit_peak_mb = sum.commit_peak_mb.max(v);
            }
            if let Some(v) = extract_u64_kv(&line, "pc_ram_free_mb=") {
                sum.pc_ram_free_min_mb = sum.pc_ram_free_min_mb.min(v);
            }
        }
    }

    if sum.pc_ram_free_min_mb == u64::MAX {
        sum.pc_ram_free_min_mb = 0;
    }

    sum.gameplay_samples = fps_list.len();
    sum.duration_secs = (fps_list.len() as u64) * 5;
    if !fps_list.is_empty() {
        fps_list.sort_by(|a, b| a.total_cmp(b));
        sum.fps_min = fps_list[0];
        sum.fps_p10 = fps_list[(fps_list.len() / 10).min(fps_list.len() - 1)];
        sum.fps_med = fps_list[fps_list.len() / 2];
        sum.fps_max = *fps_list.last().unwrap_or(&0.0);
        sum.prep_med_ms = median_f32(&mut prep_list);
        sum.prep_per_1k_draws_med = median_f32(&mut ppk_list);
        sum.draws_med = median_u64(&mut draws_list) as u32;
        sum.draws_max = draws_list.iter().copied().max().unwrap_or(0) as u32;
        if sum.gameplay_samples >= 6 && (29.4..=30.6).contains(&sum.fps_med) && sum.fps_max <= 31.5 {
            sum.locked_30_hint = true;
        }
    }
    if !ram_list.is_empty() {
        sum.ram_med_mb = median_u64(&mut ram_list);
    }
    if sum.hitch_total > 0 {
        let t = sum.hitch_total as u64;
        sum.hitch_cpu_wait_pct = ((hitch_cpu_wait as u64 * 100) / t) as u32;
        sum.hitch_gpu_wait_pct = ((hitch_gpu_wait as u64 * 100) / t) as u32;
        sum.hitch_prep_pct = ((hitch_prep as u64 * 100) / t) as u32;
    }

    Ok(sum)
}

fn diagnose(s: &LogSummary, launcher_dir: Option<&Path>) -> Vec<Prescription> {
    let mut out = Vec::new();

    if s.device_removed {
        out.push(Prescription {
            severity: Severity::Error,
            title: "GPU device removed detected (0x887A0005 / TDR reset)".to_string(),
            detail: format!(
                "Peak VRAM was {} MB / {} MB budget (no_room={}). Usually caused by VRAM exhaustion or an external dxgi.dll conflict triggering a Windows GPU reset.",
                s.vram_peak_mb, s.vram_budget_mb, s.vram_no_room
            ),
            fix: Some(QuickFix::LowerTextureAndLock2x),
        });
    }

    if s.locked_30_hint {
        out.push(Prescription {
            severity: Severity::Warn,
            title: "Possible silent 30 FPS cap detected".to_string(),
            detail: format!(
                "Median FPS was {:.1} with a max of only {:.1}, matching an older settings.ini falling back to the Xbox 30 FPS default.",
                s.fps_med, s.fps_max
            ),
            fix: Some(QuickFix::Unlock60Fps),
        });
    }

    if !s.device_removed && (s.vram_no_room > 0 || s.vram_compacted >= 8000) {
        out.push(Prescription {
            severity: Severity::Warn,
            title: format!("VRAM near ceiling caused frequent compaction ({} times)", s.vram_compacted),
            detail: format!(
                "Peak VRAM {} / {} MB with {} compactions and {} no_room events. No crash occurred, but constant eviction uses CPU time and causes micro-stutter.",
                s.vram_peak_mb, s.vram_budget_mb, s.vram_compacted, s.vram_no_room
            ),
            fix: Some(QuickFix::SwitchToBalancedTexture),
        });
    }

    if s.pc_ram_free_min_mb > 0 && s.pc_ram_free_min_mb < 750 {
        out.push(Prescription {
            severity: Severity::Warn,
            title: format!("System RAM critically low ({} MB free minimum)", s.pc_ram_free_min_mb),
            detail: format!(
                "Peak virtual memory commit reached {:.1} GB. Close heavy background apps (browsers, recorders) to avoid page-file thrashing or restarts.",
                s.commit_peak_mb as f32 / 1024.0
            ),
            fix: None,
        });
    }

    if s.hitch_total >= 40 && s.hitch_cpu_wait_pct >= 70 && s.hitch_gpu_wait_pct <= 10 {
        out.push(Prescription {
            severity: Severity::Warn,
            title: format!("Primary bottleneck is CPU logic and submission ({}% of hitches)", s.hitch_cpu_wait_pct),
            detail: format!(
                "Recorded {} frame spikes >65ms: {}% spent waiting for game CPU submission (GPU wait only {}%), peak {} draws/frame. Lowering graphics alone helps little; stick to 2x frame gen and close high-CPU background apps.",
                s.hitch_total, s.hitch_cpu_wait_pct, s.hitch_gpu_wait_pct, s.draws_max
            ),
            fix: None,
        });
    }

    if let Some(dir) = launcher_dir {
        let bin = dir.join("bin");
        if s.device_removed && bin.join("dxgi.dll").is_file() {
            out.push(Prescription {
                severity: Severity::Warn,
                title: "bin\\dxgi.dll (Menyoo) was active during the GPU reset".to_string(),
                detail: "To rule out AMD or DXGI proxy conflicts, quarantine it as dxgi.dll.disabled and retry.".to_string(),
                fix: Some(QuickFix::DisableDxgiProxy),
            });
        }
        if bin.join("winmm.dll").is_file() && s.fg_backend.contains("direct NGX") {
            out.push(Prescription {
                severity: Severity::Warn,
                title: "Redundant bin\\winmm.dll detected".to_string(),
                detail: "RTX 40/50 GPUs support direct NGX frame generation natively without the RTX 30-series winmm.dll proxy. Removing it avoids conflicts.".to_string(),
                fix: Some(QuickFix::CleanStrayWinmm),
            });
        }
    }

    if out.is_empty() {
        out.push(Prescription {
            severity: Severity::Ok,
            title: "Session looks healthy with no major bottlenecks or errors".to_string(),
            detail: format!(
                "Native FPS median {:.1} (10% low {:.1}), CPU prep {:.2} ms ({:.2} ms/1k draws), peak VRAM {} / {} MB, 0 device removals.",
                s.fps_med,
                s.fps_p10,
                s.prep_med_ms,
                s.prep_per_1k_draws_med,
                s.vram_peak_mb,
                s.vram_budget_mb
            ),
            fix: None,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_host_fps_and_draws_line() {
        let line = "2026-12-18T03:06:48.779851Z  INFO larp_gpu::host: 27.4 fps, 36.5 ms/frame (7.4 ms preparing: copies 0.7 ms 11.2 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 8554 draws/frame; dropped per frame: 0";
        let (fps, prep, draws) = parse_host_fps_line(line).expect("parsed");
        assert!((fps - 27.4).abs() < 0.01);
        assert!((prep - 7.4).abs() < 0.01);
        assert_eq!(draws, 8554);
    }

    #[test]
    fn strips_ansi_codes_cleanly() {
        let raw = "\x1b[2m2026-12-18\x1b[0m \x1b[32mINFO\x1b[0m hello";
        assert_eq!(strip_ansi(raw), "2026-12-18 INFO hello");
    }

    #[test]
    fn diagnoses_multi_fault_stress_exam_log() {
        let dir = std::env::temp_dir().join(format!("jc-diag-exam-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log_path = dir.join("game-9999999999.log");
        let mut content = String::new();
        content.push_str("2026-12-18T03:00:00Z INFO vodka::rain: rain fix: live toggle available enabled=true\n");
        content.push_str("2026-12-18T03:00:01Z INFO larp_gpu::dlssfg: DLSS frame generation (direct NGX): feature created\n");
        for _ in 0..8 {
            content.push_str("2026-12-18T03:01:00Z INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (10.4 ms preparing: copies 0.8 ms 9.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 7536 draws/frame\n");
        }
        for _ in 0..45 {
            content.push_str("2026-12-18T03:02:00Z WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=88.0 present_ms=0.2 dlssfg_ms=0.2 prep_ms=9.0 gpu_wait_ms=0.0 thin_wait_ms=62.0\n");
        }
        content.push_str("2026-12-18T03:03:00Z INFO larp_gpu::cardmem: card memory summary card_mb=6547 budget_mb=6678 compacted=22357 no_room=300 dropped=1 ram_mb=6839 committed_mb=18356 pc_ram_free_mb=519\n");
        content.push_str("2026-12-18T03:04:00Z ERROR larp_gpu::host: DXGI_ERROR_DEVICE_REMOVED (0x887A0005)\n");
        std::fs::write(&log_path, &content).unwrap();

        let bundle = analyze_dir(&dir, None).expect("analyzed");
        let fixes: Vec<QuickFix> = bundle.prescriptions.iter().filter_map(|p| p.fix).collect();
        assert!(bundle.latest.device_removed);
        assert!(bundle.latest.locked_30_hint);
        assert!(bundle.latest.fg_backend.contains("direct NGX"));
        assert_eq!(bundle.latest.vram_compacted, 22357);
        assert_eq!(bundle.latest.pc_ram_free_min_mb, 519);
        assert!(fixes.contains(&QuickFix::LowerTextureAndLock2x));
        assert!(fixes.contains(&QuickFix::Unlock60Fps));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

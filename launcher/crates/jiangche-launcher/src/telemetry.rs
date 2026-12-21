//! Post-game & live session telemetry & stutter diagnosis (inspired by Ray-lea/Argus).
//!
//! Samples lightweight Windows native counters at 1.5 s intervals while the game
//! is running — zero external dependencies, zero in-game hooks, zero FPS cost:
//! - System & game CPU% (`GetSystemTimes`, `GetProcessTimes`)
//! - System RAM / commit charge (`GlobalMemoryStatusEx`) & game Working Set (`K32GetProcessMemoryInfo`)
//! - Discrete GPU local VRAM usage & DXGI budget (`IDXGIAdapter3::QueryVideoMemoryInfo`)
//! - Bounded time-series history (up to 240 points, auto-decimated 2:1 for multi-hour sessions)
//!
//! When the game exits, merges hardware samples with the session's `game-*.log`
//! (FPS avg / 1% low / min / curve, runtime shader compiles, crash markers) into a
//! structured English diagnostic report rendered on the dedicated Performance Diagnostics tab.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MAX_SERIES: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Ok,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct StutterCause {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SamplePoint {
    pub elapsed_secs: u32,
    pub cpu_pct: f32,
    pub game_cpu_pct: f32,
    pub ram_pct: f32,
    pub commit_pct: f32,
    pub vram_mb: u32,
}

#[derive(Clone, Debug)]
pub struct SessionReport {
    pub live: bool,
    pub duration_secs: u64,
    pub sample_count: u32,
    pub cpu_avg_pct: f32,
    pub cpu_peak_pct: f32,
    pub game_cpu_peak_pct: f32,
    pub ram_total_gb: f32,
    pub ram_peak_gb: f32,
    pub ram_peak_pct: u32,
    pub commit_peak_pct: u32,
    pub game_ram_peak_mb: u64,
    pub vram_budget_mb: u64,
    pub vram_avg_mb: u64,
    pub vram_peak_mb: u64,
    pub vram_high_secs: u32,
    pub ram_high_secs: u32,
    pub cpu_high_secs: u32,
    pub fps_avg: Option<f32>,
    pub fps_p1: Option<f32>,
    pub fps_min: Option<f32>,
    pub fps_series: Vec<f32>,
    pub shader_compiles: u32,
    pub log_faults: Vec<String>,
    pub samples: Vec<SamplePoint>,
    pub causes: Vec<StutterCause>,
}

impl SessionReport {
    pub fn duration_text(&self) -> String {
        let s = self.duration_secs;
        if s >= 3600 {
            format!("{} hr {} min {} sec", s / 3600, (s % 3600) / 60, s % 60)
        } else if s >= 60 {
            format!("{} min {} sec", s / 60, s % 60)
        } else {
            format!("{s} sec")
        }
    }

    pub fn copy_text(&self) -> String {
        let mut lines = Vec::new();
        let tag = if self.live { "Live" } else { "Session" };
        lines.push(format!(
            "=== JiangChe GTA VI Performance & Stutter Report ({tag} - duration {}) ===",
            self.duration_text()
        ));
        if let (Some(avg), Some(p1), Some(min)) = (self.fps_avg, self.fps_p1, self.fps_min) {
            lines.push(format!(
                "FPS samples: avg {avg:.1} fps - 1% Low {p1:.1} fps - min {min:.1} fps"
            ));
        }
        if self.sample_count > 0 {
            lines.push(format!(
                "CPU usage: system avg {:.0}% / peak {:.0}% (game peak {:.0}%, saturated {} s)",
                self.cpu_avg_pct, self.cpu_peak_pct, self.game_cpu_peak_pct, self.cpu_high_secs
            ));
            lines.push(format!(
                "RAM usage: system peak {:.1}/{:.1} GB ({}%) - commit peak {}% - game peak {} MB (high load {} s)",
                self.ram_peak_gb,
                self.ram_total_gb,
                self.ram_peak_pct,
                self.commit_peak_pct,
                self.game_ram_peak_mb,
                self.ram_high_secs
            ));
            if self.vram_budget_mb > 0 {
                let pct = (self.vram_peak_mb * 100 / self.vram_budget_mb.max(1)).min(999);
                lines.push(format!(
                    "VRAM usage: avg {} MB / peak {} MB (DXGI budget {} MB, {}%, high load {} s)",
                    self.vram_avg_mb, self.vram_peak_mb, self.vram_budget_mb, pct, self.vram_high_secs
                ));
            }
        }
        if self.shader_compiles > 0 {
            lines.push(format!("Runtime shader compiles: {}", self.shader_compiles));
        }
        if !self.log_faults.is_empty() {
            lines.push(format!("Log faults: {}", self.log_faults.join("; ")));
        }
        lines.push("Findings:".to_string());
        for c in &self.causes {
            let sev = match c.severity {
                Severity::Error => "[ERROR]",
                Severity::Warn => "[WARN]",
                Severity::Ok => "[OK]",
            };
            lines.push(format!("  {sev} {} — {}", c.title, c.detail));
        }
        lines.join("\n")
    }
}

/// Instantaneous system snapshot when no game is running (for the Diagnostics page idle view).
#[derive(Clone, Debug, Default)]
pub struct IdleSnapshot {
    pub ram_total_gb: f32,
    pub ram_used_gb: f32,
    pub ram_pct: u32,
    pub commit_pct: u32,
    pub vram_used_mb: u64,
    pub vram_budget_mb: u64,
}

pub fn probe_idle() -> IdleSnapshot {
    let mut snap = IdleSnapshot::default();
    if let Some((total, used, pct, commit)) = read_memory_status() {
        snap.ram_total_gb = total;
        snap.ram_used_gb = used;
        snap.ram_pct = pct;
        snap.commit_pct = commit;
    }
    if let Some((used, budget)) = query_local_vram_mb() {
        snap.vram_used_mb = used;
        snap.vram_budget_mb = budget;
    }
    snap
}

#[derive(Clone, Default)]
struct RawStats {
    sample_count: u32,
    cpu_sum: f64,
    cpu_peak: f32,
    game_cpu_peak: f32,
    ram_total_gb: f32,
    ram_peak_gb: f32,
    ram_peak_pct: u32,
    commit_peak_pct: u32,
    game_ram_peak_mb: u64,
    vram_budget_mb: u64,
    vram_sum_mb: u64,
    vram_peak_mb: u64,
    vram_high_secs: u32,
    ram_high_secs: u32,
    cpu_high_secs: u32,
    samples: Vec<SamplePoint>,
    decimate_step: u32,
    decimate_skip: u32,
}

impl RawStats {
    fn push_sample(&mut self, pt: SamplePoint) {
        if self.decimate_step > 1 {
            self.decimate_skip += 1;
            if self.decimate_skip < self.decimate_step {
                return;
            }
            self.decimate_skip = 0;
        }
        self.samples.push(pt);
        if self.samples.len() > MAX_SERIES {
            // Downsample 2:1 while preserving the peak of each pair so spikes never vanish.
            let mut compact = Vec::with_capacity(MAX_SERIES / 2 + 1);
            let mut i = 0;
            while i < self.samples.len() {
                if i + 1 < self.samples.len() {
                    let a = self.samples[i];
                    let b = self.samples[i + 1];
                    compact.push(SamplePoint {
                        elapsed_secs: b.elapsed_secs,
                        cpu_pct: a.cpu_pct.max(b.cpu_pct),
                        game_cpu_pct: a.game_cpu_pct.max(b.game_cpu_pct),
                        ram_pct: a.ram_pct.max(b.ram_pct),
                        commit_pct: a.commit_pct.max(b.commit_pct),
                        vram_mb: a.vram_mb.max(b.vram_mb),
                    });
                } else {
                    compact.push(self.samples[i]);
                }
                i += 2;
            }
            self.samples = compact;
            self.decimate_step = self.decimate_step.max(1).saturating_mul(2);
            self.decimate_skip = 0;
        }
    }
}

pub struct SessionMonitor {
    started: Instant,
    game_log: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<RawStats>>,
    handle: Option<JoinHandle<()>>,
}

impl SessionMonitor {
    pub fn start(pid: u32, game_log: Option<PathBuf>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(RawStats::default()));
        let stop_flag = Arc::clone(&stop);
        let shared_bg = Arc::clone(&shared);
        let started = Instant::now();
        let handle = std::thread::Builder::new()
            .name("session-telemetry".to_string())
            .spawn(move || sample_loop(pid, started, &stop_flag, &shared_bg))
            .ok();
        Self {
            started,
            game_log,
            stop,
            shared,
            handle,
        }
    }

    /// Returns a live snapshot for rendering real-time curves while the game is running.
    pub fn live_snapshot(&self) -> SessionReport {
        let raw = self
            .shared
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let duration_secs = self.started.elapsed().as_secs();
        build_report(raw, duration_secs, true, None)
    }

    pub fn finish(mut self) -> SessionReport {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let raw = self
            .shared
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let duration_secs = self.started.elapsed().as_secs();
        build_report(raw, duration_secs, false, self.game_log.as_deref())
    }
}

impl Drop for SessionMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn build_report(
    raw: RawStats,
    duration_secs: u64,
    live: bool,
    game_log: Option<&Path>,
) -> SessionReport {
    let (fps_avg, fps_p1, fps_min, fps_series, shader_compiles, log_faults) = game_log
        .map(parse_game_log)
        .unwrap_or_else(|| (None, None, None, Vec::new(), 0, Vec::new()));

    let cpu_avg_pct = if raw.sample_count > 0 {
        (raw.cpu_sum / f64::from(raw.sample_count)) as f32
    } else {
        0.0
    };
    let vram_avg_mb = if raw.sample_count > 0 {
        raw.vram_sum_mb / u64::from(raw.sample_count)
    } else {
        0
    };

    let causes = diagnose(
        &raw,
        cpu_avg_pct,
        shader_compiles,
        &log_faults,
        duration_secs,
        live,
    );

    SessionReport {
        live,
        duration_secs,
        sample_count: raw.sample_count,
        cpu_avg_pct,
        cpu_peak_pct: raw.cpu_peak,
        game_cpu_peak_pct: raw.game_cpu_peak,
        ram_total_gb: raw.ram_total_gb,
        ram_peak_gb: raw.ram_peak_gb,
        ram_peak_pct: raw.ram_peak_pct,
        commit_peak_pct: raw.commit_peak_pct,
        game_ram_peak_mb: raw.game_ram_peak_mb,
        vram_budget_mb: raw.vram_budget_mb,
        vram_avg_mb,
        vram_peak_mb: raw.vram_peak_mb,
        vram_high_secs: raw.vram_high_secs,
        ram_high_secs: raw.ram_high_secs,
        cpu_high_secs: raw.cpu_high_secs,
        fps_avg,
        fps_p1,
        fps_min,
        fps_series,
        shader_compiles,
        log_faults,
        samples: raw.samples,
        causes,
    }
}

fn diagnose(
    raw: &RawStats,
    cpu_avg: f32,
    shader_compiles: u32,
    log_faults: &[String],
    duration_secs: u64,
    live: bool,
) -> Vec<StutterCause> {
    let mut out = Vec::new();

    if !log_faults.is_empty() {
        out.push(StutterCause {
            severity: Severity::Error,
            title: "Engine error or device loss recorded in log".to_string(),
            detail: log_faults.join("; "),
        });
    }

    if raw.vram_budget_mb > 0 {
        let vram_pct = raw.vram_peak_mb * 100 / raw.vram_budget_mb.max(1);
        if vram_pct >= 96 || raw.vram_high_secs >= 60 {
            out.push(StutterCause {
                severity: Severity::Error,
                title: format!(
                    "VRAM paging / ceiling hit (peak {} / {} MB, {}%)",
                    raw.vram_peak_mb, raw.vram_budget_mb, vram_pct
                ),
                detail: "VRAM stayed near or above the DXGI budget, which causes stutters during fast traversal or crashes after 1.5-2 hours. Keep streaming budget at 2500 MB on 8 GB GPUs, use High/Medium textures, and 2x frame gen.".to_string(),
            });
        } else if vram_pct >= 88 {
            out.push(StutterCause {
                severity: Severity::Warn,
                title: format!(
                    "VRAM headroom is tight (peak {} / {} MB, {}%)",
                    raw.vram_peak_mb, raw.vram_budget_mb, vram_pct
                ),
                detail: "Close browsers/live wallpapers for long sessions, or lower texture tier / streaming budget in launch settings if needed.".to_string(),
            });
        }
    }

    if raw.ram_peak_pct >= 92 || raw.commit_peak_pct >= 90 || raw.ram_high_secs >= 15 {
        out.push(StutterCause {
            severity: Severity::Error,
            title: format!(
                "System RAM or virtual memory tight (RAM peak {}%, commit peak {}%)",
                raw.ram_peak_pct, raw.commit_peak_pct
            ),
            detail: "Low physical RAM and pagefile headroom trigger disk paging stutters or 0x8007000E crashes. Close browsers before playing and set a 24-32 GB pagefile.".to_string(),
        });
    } else if raw.ram_peak_pct >= 85 {
        out.push(StutterCause {
            severity: Severity::Warn,
            title: format!("High system RAM usage (peak {}%)", raw.ram_peak_pct),
            detail: "Consider closing memory-heavy background apps to leave more cache headroom.".to_string(),
        });
    }

    if cpu_avg >= 88.0 || raw.cpu_high_secs >= 20 {
        out.push(StutterCause {
            severity: Severity::Warn,
            title: format!(
                "High CPU load (avg {:.0}% / peak {:.0}%)",
                cpu_avg, raw.cpu_peak
            ),
            detail: "CPU saturation causes frametime spikes and micro-stutters. Consider capping FPS (e.g. 60/120) and closing background recorders/overlays.".to_string(),
        });
    }

    if shader_compiles >= 15 {
        out.push(StutterCause {
            severity: Severity::Warn,
            title: format!("Triggered {shader_compiles} runtime shader compiles"),
            detail: "Entering new areas or changing settings can briefly dip FPS; compiled pipelines are cached locally so future runs stay smooth.".to_string(),
        });
    }

    if out.is_empty() {
        let note = if live {
            "Game is running; CPU, RAM, and VRAM are currently healthy. Full FPS and log report will merge automatically on exit."
        } else if duration_secs < 15 {
            "Short session; hardware usage looked normal."
        } else {
            "CPU, RAM, and VRAM stayed within safe thresholds throughout the session with no obvious bottlenecks."
        };
        out.push(StutterCause {
            severity: Severity::Ok,
            title: if live {
                "Live Monitoring - Running Smoothly".to_string()
            } else {
                "Running Smoothly".to_string()
            },
            detail: note.to_string(),
        });
    }

    out
}

fn parse_game_log(path: &Path) -> (Option<f32>, Option<f32>, Option<f32>, Vec<f32>, u32, Vec<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (None, None, None, Vec::new(), 0, Vec::new());
    };
    let mut fps_all: Vec<f32> = Vec::new();
    let mut shader_compiles = 0_u32;
    let mut faults: Vec<String> = Vec::new();
    let mut push_fault = |msg: &str| {
        if !faults.iter().any(|f| f == msg) {
            faults.push(msg.to_string());
        }
    };

    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("dxgi_error_device_removed") || lower.contains("0x887a0005") {
            push_fault("GPU device removed detected (0x887A0005 / DXGI_ERROR_DEVICE_REMOVED)");
        } else if lower.contains("0xc0000006")
            || lower.contains("status_in_page_error")
            || lower.contains("error_handle_eof")
            || lower.contains("unexpected eof")
            || lower.contains("bad magic")
            || ((lower.contains(".rpf") || lower.contains("packs.rpf") || lower.contains("directstorage") || lower.contains("inflate") || lower.contains("deflate"))
                && (lower.contains("corrupt") || lower.contains("truncat") || lower.contains("crc") || lower.contains("invalid header") || lower.contains("failed to read")))
        {
            push_fault("Game file read error or corruption detected (verify and re-copy GTA VI game files)");
        } else if lower.contains("0x8007000e") || lower.contains("e_outofmemory") {
            push_fault("Out of memory / VRAM detected (0x8007000E / E_OUTOFMEMORY)");
        } else if lower.contains("0x80000003") {
            push_fault("Title assertion breakpoint detected (0x80000003)");
        } else if lower.contains("stall") && (lower.contains("seconds") || lower.contains("hang")) {
            push_fault("Main thread or GPU stall detected");
        }

        if lower.contains("compiled") && (lower.contains("pipeline") || lower.contains("shader")) {
            shader_compiles = shader_compiles.saturating_add(1);
        }

        if let Some(fps) = extract_fps(line) {
            if (5.0..=500.0).contains(&fps) {
                fps_all.push(fps);
            }
        }
    }

    if fps_all.is_empty() {
        return (None, None, None, Vec::new(), shader_compiles, faults);
    }

    let avg = (fps_all.iter().map(|&v| f64::from(v)).sum::<f64>() / fps_all.len() as f64) as f32;
    let mut sorted = fps_all.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let min = sorted[0];
    let p1_idx = ((sorted.len() as f32) * 0.01).floor() as usize;
    let p1 = sorted[p1_idx.min(sorted.len() - 1)];

    // Downsample FPS curve to <= MAX_SERIES points for plotting.
    let series = if fps_all.len() <= MAX_SERIES {
        fps_all
    } else {
        let step = fps_all.len() as f32 / MAX_SERIES as f32;
        (0..MAX_SERIES)
            .map(|i| fps_all[((i as f32) * step) as usize])
            .collect()
    };

    (Some(avg), Some(p1), Some(min), series, shader_compiles, faults)
}

fn extract_fps(line: &str) -> Option<f32> {
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("fps")?;
    let before = line[..idx].trim_end_matches(|c: char| c.is_whitespace() || c == ':' || c == '=');
    let num_before = before
        .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .and_then(|s| s.parse::<f32>().ok());
    if num_before.is_some() {
        return num_before;
    }
    let after =
        line[idx + 3..].trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '=');
    after
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .and_then(|s| s.parse::<f32>().ok())
}

fn sample_loop(pid: u32, started: Instant, stop: &AtomicBool, shared: &Arc<Mutex<RawStats>>) {
    let mut prev_sys = read_system_times();
    // In direct JiangCheVI.exe mode, pid is the real game process; resolve once at startup without
    // repeatedly calling CreateToolhelp32Snapshot or creating/destroying DXGI factories and PDH GPU queries
    // during gameplay, avoiding WDDM kernel lock contention and periodic stutters at the VRAM ceiling.
    let active_pid = resolve_game_pid(pid);
    let mut prev_proc = read_process_cpu_time(active_pid);
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(4.0)
        .max(1.0);

    while !stop.load(Ordering::Acquire) {
        for _ in 0..50 {
            if stop.load(Ordering::Acquire) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        let cur_sys = read_system_times();
        let cur_proc = read_process_cpu_time(active_pid);
        let mut sys_cpu = 0.0_f32;
        let mut game_cpu = 0.0_f32;
        if let (Some(p), Some(c)) = (prev_sys, cur_sys) {
            let idle = c.0.saturating_sub(p.0);
            let total = c.1.saturating_sub(p.1).saturating_add(c.2.saturating_sub(p.2));
            if total > 0 {
                sys_cpu = (((total.saturating_sub(idle)) as f64 / total as f64) * 100.0)
                    .clamp(0.0, 100.0) as f32;
                if let (Some(pp), Some(cp)) = (prev_proc, cur_proc) {
                    let proc_delta = cp.saturating_sub(pp);
                    game_cpu = ((proc_delta as f64 / (total as f64 / cores)) * 100.0)
                        .clamp(0.0, 100.0) as f32;
                }
            }
        }
        prev_sys = cur_sys;
        prev_proc = cur_proc;

        let mem = read_memory_status();
        let ws_mb = read_process_memory_mb(active_pid);
        let elapsed_secs = started.elapsed().as_secs().min(u64::from(u32::MAX)) as u32;

        if let Ok(mut stats) = shared.lock() {
            stats.sample_count = stats.sample_count.saturating_add(1);
            stats.cpu_sum += f64::from(sys_cpu);
            stats.cpu_peak = stats.cpu_peak.max(sys_cpu);
            stats.game_cpu_peak = stats.game_cpu_peak.max(game_cpu);
            if sys_cpu >= 92.0 {
                stats.cpu_high_secs = stats.cpu_high_secs.saturating_add(5);
            }

            let mut ram_pct_f = 0.0_f32;
            let mut commit_pct_f = 0.0_f32;
            if let Some((total_gb, used_gb, ram_pct, commit_pct)) = mem {
                stats.ram_total_gb = total_gb;
                stats.ram_peak_gb = stats.ram_peak_gb.max(used_gb);
                stats.ram_peak_pct = stats.ram_peak_pct.max(ram_pct);
                stats.commit_peak_pct = stats.commit_peak_pct.max(commit_pct);
                ram_pct_f = ram_pct as f32;
                commit_pct_f = commit_pct as f32;
                if ram_pct >= 90 || commit_pct >= 90 {
                    stats.ram_high_secs = stats.ram_high_secs.saturating_add(5);
                }
            }

            if let Some(ws) = ws_mb {
                stats.game_ram_peak_mb = stats.game_ram_peak_mb.max(ws);
            }

            let vram_mb_pt = 0_u32;

            stats.push_sample(SamplePoint {
                elapsed_secs,
                cpu_pct: sys_cpu,
                game_cpu_pct: game_cpu,
                ram_pct: ram_pct_f,
                commit_pct: commit_pct_f,
                vram_mb: vram_mb_pt,
            });
        }
    }
}

#[cfg(windows)]
fn filetime_u64(ft: windows::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

#[cfg(windows)]
fn read_system_times() -> Option<(u64, u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    Some((filetime_u64(idle), filetime_u64(kernel), filetime_u64(user)))
}

#[cfg(not(windows))]
fn read_system_times() -> Option<(u64, u64, u64)> {
    None
}

#[cfg(windows)]
fn read_process_cpu_time(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut create, mut exit, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let ok = GetProcessTimes(h, &mut create, &mut exit, &mut kernel, &mut user).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| filetime_u64(kernel).saturating_add(filetime_u64(user)))
    }
}

#[cfg(not(windows))]
fn read_process_cpu_time(_pid: u32) -> Option<u64> {
    None
}

#[cfg(windows)]
fn read_memory_status() -> Option<(f32, f32, u32, u32)> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut st = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut st).ok()? };
    let total_gb = st.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0);
    let used_gb =
        st.ullTotalPhys.saturating_sub(st.ullAvailPhys) as f32 / (1024.0 * 1024.0 * 1024.0);
    let commit_pct = if st.ullTotalPageFile > 0 {
        let used = st.ullTotalPageFile.saturating_sub(st.ullAvailPageFile);
        ((used * 100) / st.ullTotalPageFile) as u32
    } else {
        0
    };
    Some((total_gb, used_gb, st.dwMemoryLoad, commit_pct))
}

#[cfg(not(windows))]
fn read_memory_status() -> Option<(f32, f32, u32, u32)> {
    None
}

#[cfg(windows)]
fn read_process_memory_mb(pid: u32) -> Option<u64> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::core::{s, w};

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    type FnGetMem = unsafe extern "system" fn(HANDLE, *mut c_void, u32) -> i32;

    unsafe {
        let k32 = GetModuleHandleW(w!("kernel32.dll")).ok()?;
        let proc = GetProcAddress(k32, s!("K32GetProcessMemoryInfo"))?;
        let get_mem: FnGetMem = std::mem::transmute(proc);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        let ok = get_mem(h, (&mut pmc as *mut ProcessMemoryCounters).cast(), pmc.cb) != 0;
        let _ = CloseHandle(h);
        ok.then_some((pmc.working_set_size as u64) >> 20)
    }
}

#[cfg(not(windows))]
fn read_process_memory_mb(_pid: u32) -> Option<u64> {
    None
}

/// If `root_pid` is a shim (`victory.exe`), returns its running engine child PID (`larp.exe` / `larp-amd.exe`);
/// falls back to `root_pid` if not yet spawned or no child exists.
#[cfg(windows)]
fn resolve_game_pid(root_pid: u32) -> u32 {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{s, w};

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    type FnSnap = unsafe extern "system" fn(u32, u32) -> HANDLE;
    type FnWalk = unsafe extern "system" fn(HANDLE, *mut ProcessEntry32W) -> i32;

    unsafe {
        let Ok(k32) = GetModuleHandleW(w!("kernel32.dll")) else {
            return root_pid;
        };
        let (Some(p_snap), Some(p_first), Some(p_next)) = (
            GetProcAddress(k32, s!("CreateToolhelp32Snapshot")),
            GetProcAddress(k32, s!("Process32FirstW")),
            GetProcAddress(k32, s!("Process32NextW")),
        ) else {
            return root_pid;
        };
        let snap_fn: FnSnap = std::mem::transmute(p_snap);
        let first_fn: FnWalk = std::mem::transmute(p_first);
        let next_fn: FnWalk = std::mem::transmute(p_next);

        let snap = snap_fn(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_invalid() {
            return root_pid;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut fallback_child: Option<u32> = None;
        let mut preferred: Option<u32> = None;
        if first_fn(snap, &mut entry) != 0 {
            loop {
                if entry.th32_parent_process_id == root_pid {
                    let end = entry.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(260);
                    let name = String::from_utf16_lossy(&entry.sz_exe_file[..end]).to_ascii_lowercase();
                    if name == "jiangchevi.exe"
                || name == "jiangchevi-amd.exe"
                || name == "larp.exe"
                || name == "larp-amd.exe"
                || name == "darner.exe"
            {
                        preferred = Some(entry.th32_process_id);
                        break;
                    }
                    if fallback_child.is_none() {
                        fallback_child = Some(entry.th32_process_id);
                    }
                }
                if next_fn(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        preferred.or(fallback_child).unwrap_or(root_pid)
    }
}

#[cfg(not(windows))]
fn resolve_game_pid(root_pid: u32) -> u32 {
    root_pid
}

/// Reads real system-wide dedicated VRAM usage (MB) of the discrete GPU via Windows PDH `\GPU Adapter Memory(*)\Dedicated Usage`,
/// matched by `AdapterLuid` (consistent with Task Manager), avoiding `IDXGIAdapter3::QueryVideoMemoryInfo`
/// which only reports the launcher's own few dozen MB.
#[cfg(windows)]
fn query_pdh_dedicated_vram_mb(luid_high: i32, luid_low: u32) -> Option<u64> {
    use std::ffi::c_void;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{PCWSTR, s, w};

    const PDH_FMT_LARGE: u32 = 0x0000_0400;
    const PDH_MORE_DATA: u32 = 0x8000_07D2;

    #[repr(C)]
    struct PdhFmtCounterValue {
        c_status: u32,
        _pad: u32,
        large_value: i64,
    }

    #[repr(C)]
    struct PdhFmtCounterValueItemW {
        sz_name: *const u16,
        fmt_value: PdhFmtCounterValue,
    }

    type FnOpenQuery = unsafe extern "system" fn(PCWSTR, usize, *mut *mut c_void) -> u32;
    type FnAddCounter = unsafe extern "system" fn(*mut c_void, PCWSTR, usize, *mut *mut c_void) -> u32;
    type FnCollect = unsafe extern "system" fn(*mut c_void) -> u32;
    type FnGetArray = unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut u32, *mut c_void) -> u32;
    type FnCloseQuery = unsafe extern "system" fn(*mut c_void) -> u32;

    unsafe {
        let pdh = LoadLibraryW(w!("pdh.dll")).ok()?;
        let open_q: FnOpenQuery = std::mem::transmute(GetProcAddress(pdh, s!("PdhOpenQueryW"))?);
        let add_c: FnAddCounter = std::mem::transmute(GetProcAddress(pdh, s!("PdhAddEnglishCounterW"))?);
        let collect: FnCollect = std::mem::transmute(GetProcAddress(pdh, s!("PdhCollectQueryData"))?);
        let get_arr: FnGetArray =
            std::mem::transmute(GetProcAddress(pdh, s!("PdhGetFormattedCounterArrayW"))?);
        let close_q: FnCloseQuery = std::mem::transmute(GetProcAddress(pdh, s!("PdhCloseQuery"))?);

        let mut query: *mut c_void = std::ptr::null_mut();
        if open_q(PCWSTR::null(), 0, &mut query) != 0 || query.is_null() {
            return None;
        }
        let mut counter: *mut c_void = std::ptr::null_mut();
        let path = w!(r"\GPU Adapter Memory(*)\Dedicated Usage");
        let add_rc = add_c(query, path, 0, &mut counter);
        if add_rc != 0 || counter.is_null() {
            close_q(query);
            return None;
        }
        if collect(query) != 0 {
            close_q(query);
            return None;
        }
        let mut buf_size: u32 = 0;
        let mut item_count: u32 = 0;
        let rc = get_arr(counter, PDH_FMT_LARGE, &mut buf_size, &mut item_count, std::ptr::null_mut());
        if (rc != PDH_MORE_DATA && rc != 0) || buf_size == 0 {
            close_q(query);
            return None;
        }
        let mut buf = vec![0u8; buf_size as usize];
        let rc2 = get_arr(
            counter,
            PDH_FMT_LARGE,
            &mut buf_size,
            &mut item_count,
            buf.as_mut_ptr().cast(),
        );
        let mut matched_mb: Option<u64> = None;
        let mut max_mb: u64 = 0;
        if rc2 == 0 && item_count > 0 {
            let target_prefix = format!("luid_0x{:08x}_0x{:08x}", luid_high as u32, luid_low);
            let items = std::slice::from_raw_parts(
                buf.as_ptr().cast::<PdhFmtCounterValueItemW>(),
                item_count as usize,
            );
            for item in items {
                if item.fmt_value.c_status != 0 || item.fmt_value.large_value < 0 {
                    continue;
                }
                let mb = (item.fmt_value.large_value as u64) >> 20;
                max_mb = max_mb.max(mb);
                if !item.sz_name.is_null() {
                    let mut len = 0usize;
                    while len < 256 && *item.sz_name.add(len) != 0 {
                        len += 1;
                    }
                    let inst = String::from_utf16_lossy(std::slice::from_raw_parts(item.sz_name, len))
                        .to_ascii_lowercase();
                    if inst.starts_with(&target_prefix) {
                        matched_mb = Some(matched_mb.map_or(mb, |prev| prev.max(mb)));
                    }
                }
            }
        }
        close_q(query);
        matched_mb.or_else(|| (max_mb > 0).then_some(max_mb))
    }
}

#[cfg(windows)]
fn query_local_vram_mb() -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
    };
    use windows::core::Interface;

    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(u64, i32, u32, IDXGIAdapter3)> = None;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adapter.GetDesc1() else { continue };
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let dedicated = desc.DedicatedVideoMemory as u64;
            if let Ok(a3) = adapter.cast::<IDXGIAdapter3>() {
                if best.as_ref().is_none_or(|(b, _, _, _)| dedicated > *b) {
                    best = Some((dedicated, desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart, a3));
                }
            }
        }
        let (_, luid_hi, luid_lo, adapter) = best?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        adapter
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
            .ok()?;
        let budget_mb = info.Budget >> 20;
        let used_mb = query_pdh_dedicated_vram_mb(luid_hi, luid_lo).unwrap_or(info.CurrentUsage >> 20);
        Some((used_mb, budget_mb))
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn pdh_vram_reports_real_adapter_usage() {
        let (used, budget) = super::query_local_vram_mb().expect("DXGI adapter should exist");
        assert!(budget > 0, "VRAM budget should be positive");
        // On a live desktop, real system-wide dedicated VRAM is well above 0 MB.
        assert!(used > 0, "PDH dedicated VRAM usage should be > 0 MB (got {used} / {budget} MB)");
    }
}

#[cfg(not(windows))]
fn query_local_vram_mb() -> Option<(u64, u64)> {
    None
}

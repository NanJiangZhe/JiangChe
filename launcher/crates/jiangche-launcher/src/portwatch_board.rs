//! PortWatch VI live engine leaderboard (`data/community.json`) and FPS estimate samples (`/api/lab/samples`).
//!
//! Both endpoints cache locally (no repeat fetch within 30 minutes) and fall back to the last cache when offline so the UI never blocks.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LEADERBOARD_URL: &str = "https://portwatch-vi.xyz/data/community.json";
pub const SAMPLES_URL: &str = "https://portwatch-vi.xyz/api/lab/samples";
pub const CACHE_TTL_SECS: u64 = 1800;

#[derive(Debug, Clone)]
pub struct BoardEntry {
    pub id: String,
    pub name: String,
    pub repo: Option<String>,
    pub status: String,
    pub score: f32,
    pub reached: String,
    pub playable: bool,
    pub fps: Option<f32>,
    pub fps_low: Option<f32>,
    pub fps_high: Option<f32>,
    pub vram_gb: Option<f32>,
    pub ram_gb: Option<f32>,
    pub render_pct: Option<f32>,
    pub testers: u32,
    pub reports: u32,
    pub with_evidence: u32,
}

#[derive(Debug, Clone)]
pub struct LeaderboardData {
    pub fetched_at: u64,
    pub updated_text: String,
    pub total_testers: u32,
    pub total_reports: u32,
    pub entries: Vec<BoardEntry>,
    pub from_cache: bool,
}

#[derive(Debug, Clone)]
pub struct SampleRow {
    pub gpu_idx: i32,
    pub cpu_idx: i32,
    pub ram_gb: u32,
    pub reached: u8,
    pub fps: f32,
    pub low_1pct: f32,
    pub proof: u8,
    pub vram_out: bool,
    pub ram_out: bool,
}

#[derive(Debug, Clone)]
pub struct BuildSamples {
    pub id: String,
    pub name: String,
    pub off: Vec<SampleRow>,
    pub on: Vec<SampleRow>,
}

#[derive(Debug, Clone)]
pub struct FpsSamplesData {
    pub fetched_at: u64,
    pub days: u32,
    pub gpus: Vec<String>,
    pub cpus: Vec<String>,
    pub builds: Vec<BuildSamples>,
    pub from_cache: bool,
}

#[derive(Debug, Clone)]
pub struct BuildEstimate {
    pub id: String,
    pub name: String,
    pub median_fps: f32,
    pub p10_fps: f32,
    pub p90_fps: f32,
    pub low_1pct: Option<f32>,
    pub sample_count: usize,
    pub exact_gpu: bool,
    pub vram_out_count: usize,
    pub total_attempts: usize,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn cache_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|local| {
            PathBuf::from(local)
                .join("JiangChe VI")
                .join("launcher")
                .join(name)
        })
}

fn file_age_secs(path: &PathBuf) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(modified).ok().map(|d| d.as_secs())
}

pub fn load_leaderboard(force: bool) -> Result<LeaderboardData, String> {
    let path = cache_file("portwatch-community.json");
    if !force
        && let Some(p) = &path
        && file_age_secs(p).is_some_and(|age| age < CACHE_TTL_SECS)
        && let Ok(text) = std::fs::read_to_string(p)
        && let Some(mut data) = parse_leaderboard(&text)
    {
        data.from_cache = true;
        return Ok(data);
    }

    match crate::update::get(LEADERBOARD_URL) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(data) = parse_leaderboard(&text) {
                if let Some(p) = &path {
                    if let Some(dir) = p.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(p, &text);
                }
                return Ok(data);
            }
            Err("Failed to parse PortWatch leaderboard data format".to_owned())
        }
        Err(err) => {
            if let Some(p) = &path
                && let Ok(text) = std::fs::read_to_string(p)
                && let Some(mut data) = parse_leaderboard(&text)
            {
                data.from_cache = true;
                return Ok(data);
            }
            Err(format!("Failed to fetch PortWatch leaderboard: {err}"))
        }
    }
}

pub fn load_samples(force: bool) -> Result<FpsSamplesData, String> {
    let path = cache_file("portwatch-samples.json");
    if !force
        && let Some(p) = &path
        && file_age_secs(p).is_some_and(|age| age < CACHE_TTL_SECS)
        && let Ok(text) = std::fs::read_to_string(p)
        && let Some(mut data) = parse_samples(&text)
    {
        data.from_cache = true;
        return Ok(data);
    }

    match crate::update::get(SAMPLES_URL) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(data) = parse_samples(&text) {
                if let Some(p) = &path {
                    if let Some(dir) = p.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(p, &text);
                }
                return Ok(data);
            }
            Err("Failed to parse PortWatch FPS sample data format".to_owned())
        }
        Err(err) => {
            if let Some(p) = &path
                && let Ok(text) = std::fs::read_to_string(p)
                && let Some(mut data) = parse_samples(&text)
            {
                data.from_cache = true;
                return Ok(data);
            }
            Err(format!("Failed to fetch PortWatch FPS samples: {err}"))
        }
    }
}

fn parse_leaderboard(text: &str) -> Option<LeaderboardData> {
    let root: serde_json::Value = serde_json::from_str(text).ok()?;
    let updated_text = root
        .get("updated")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let totals = root.get("totals");
    let total_testers = totals
        .and_then(|t| t.get("testers"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let total_reports = totals
        .and_then(|t| t.get("reports"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let builds_obj = root.get("builds")?.as_object()?;
    let mut entries = Vec::with_capacity(builds_obj.len());
    for (id, item) in builds_obj {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(id.as_str())
            .to_owned();
        let repo = item
            .get("repo")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let status = item
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let lab = item.get("lab");
        let gta = item.get("gta");
        let score = lab
            .and_then(|l| l.get("score"))
            .and_then(|v| v.as_f64())
            .or_else(|| item.get("siteScore").and_then(|v| v.as_f64()))
            .unwrap_or(0.0) as f32;
        let reached = lab
            .and_then(|l| l.get("reached"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_owned();
        let playable = lab
            .and_then(|l| l.get("playable"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let fps = gta
            .and_then(|g| g.get("fps"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let fps_range = item.get("fpsRange").and_then(|v| v.as_array());
        let fps_low = fps_range
            .and_then(|a| a.first())
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let fps_high = fps_range
            .and_then(|a| a.get(1))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let vram_gb = gta
            .and_then(|g| g.get("vramGb"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let ram_gb = gta
            .and_then(|g| g.get("ramGb"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let render_pct = gta
            .and_then(|g| g.get("render"))
            .and_then(|v| v.as_f64())
            .map(|v| (v * 100.0) as f32);
        let testers = item
            .get("testers")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let reports = item
            .get("reports")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let with_evidence = item
            .get("withEvidence")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        entries.push(BoardEntry {
            id: id.clone(),
            name,
            repo,
            status,
            score,
            reached,
            playable,
            fps,
            fps_low,
            fps_high,
            vram_gb,
            ram_gb,
            render_pct,
            testers,
            reports,
            with_evidence,
        });
    }

    entries.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.testers.cmp(&a.testers))
    });

    Some(LeaderboardData {
        fetched_at: unix_now(),
        updated_text,
        total_testers,
        total_reports,
        entries,
        from_cache: false,
    })
}

fn parse_sample_rows(val: Option<&serde_json::Value>) -> Vec<SampleRow> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|row| {
            let a = row.as_array()?;
            if a.len() < 8 {
                return None;
            }
            let flags = a[7].as_u64().unwrap_or(0) as u8;
            Some(SampleRow {
                gpu_idx: a[0].as_i64().unwrap_or(-1) as i32,
                cpu_idx: a[1].as_i64().unwrap_or(-1) as i32,
                ram_gb: a[2].as_u64().unwrap_or(0) as u32,
                reached: a[4].as_u64().unwrap_or(0) as u8,
                fps: a[5].as_f64().unwrap_or(0.0) as f32,
                low_1pct: a[6].as_f64().unwrap_or(0.0) as f32,
                proof: flags & 3,
                vram_out: (flags & 4) != 0,
                ram_out: (flags & 8) != 0,
            })
        })
        .collect()
}

fn parse_samples(text: &str) -> Option<FpsSamplesData> {
    let root: serde_json::Value = serde_json::from_str(text).ok()?;
    let days = root.get("days").and_then(|v| v.as_u64()).unwrap_or(30) as u32;
    let gpus: Vec<String> = root
        .get("gpus")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let cpus: Vec<String> = root
        .get("cpus")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let builds: Vec<BuildSamples> = root
        .get("builds")?
        .as_array()?
        .iter()
        .filter_map(|b| {
            let id = b.get("id")?.as_str()?.to_owned();
            let name = b
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_owned();
            let modes = b.get("modes");
            Some(BuildSamples {
                id,
                name,
                off: parse_sample_rows(modes.and_then(|m| m.get("off"))),
                on: parse_sample_rows(modes.and_then(|m| m.get("on"))),
            })
        })
        .collect();

    Some(FpsSamplesData {
        fetched_at: unix_now(),
        days,
        gpus,
        cpus,
        builds,
        from_cache: false,
    })
}

pub fn normalize_gpu_name(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let mut out = String::new();
    for word in upper.split_whitespace() {
        if matches!(word, "NVIDIA" | "GEFORCE" | "AMD" | "RADEON" | "INTEL" | "GRAPHICS") {
            continue;
        }
        out.extend(word.chars().filter(|c| c.is_ascii_alphanumeric()));
    }
    out
}

pub fn match_gpu_in_list(adapter: &str, gpus: &[String]) -> Option<String> {
    let want = normalize_gpu_name(adapter);
    if want.is_empty() {
        return None;
    }
    // 1. Exact normalized match
    if let Some(exact) = gpus.iter().find(|g| normalize_gpu_name(g) == want) {
        return Some(exact.clone());
    }
    // 2. Substring match (prefer longest so RTX 4070 doesn't mistakenly match RTX 4070 Ti)
    gpus.iter()
        .filter(|g| {
            let n = normalize_gpu_name(g);
            !n.is_empty() && (want.contains(&n) || n.contains(&want))
        })
        .max_by_key(|g| normalize_gpu_name(g).len())
        .cloned()
}

fn gpu_vendor_tag(name: &str) -> u8 {
    let u = name.to_ascii_uppercase();
    if u.contains("RTX") || u.contains("GTX") || u.contains("NVIDIA") {
        1
    } else if u.contains("RX ") || u.starts_with("RX") || u.contains("RADEON") || u.contains("AMD") {
        2
    } else if u.contains("ARC") || u.contains("INTEL") {
        3
    } else {
        0
    }
}

fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f32;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let t = pos - lo as f32;
    sorted[lo] + (sorted[hi] - sorted[lo]) * t
}

/// Estimates each engine's performance on the selected GPU using real PortWatch `/api/lab/samples` data.
/// Prefers exact-GPU samples; if zero, falls back to all samples from the same vendor labeled as brand reference.
pub fn estimate_all(
    data: &FpsSamplesData,
    selected_gpu: &str,
    rt_on: bool,
    proof_only: bool,
) -> Vec<BuildEstimate> {
    let target_norm = normalize_gpu_name(selected_gpu);
    let target_idx = data
        .gpus
        .iter()
        .position(|g| normalize_gpu_name(g) == target_norm)
        .map(|i| i as i32);
    let target_vendor = gpu_vendor_tag(selected_gpu);

    let mut out = Vec::new();
    for build in &data.builds {
        let rows = if rt_on { &build.on } else { &build.off };
        let filtered = |exact_only: bool| -> (Vec<f32>, Vec<f32>, usize, usize) {
            let mut fps_vals = Vec::new();
            let mut low_vals = Vec::new();
            let mut vram_out = 0usize;
            let mut attempts = 0usize;
            for r in rows {
                if proof_only && r.proof < 1 {
                    continue;
                }
                let ok = if exact_only {
                    target_idx.is_some_and(|idx| r.gpu_idx == idx)
                } else {
                    r.gpu_idx >= 0
                        && data
                            .gpus
                            .get(r.gpu_idx as usize)
                            .is_some_and(|g| target_vendor == 0 || gpu_vendor_tag(g) == target_vendor)
                };
                if !ok {
                    continue;
                }
                attempts += 1;
                if r.vram_out {
                    vram_out += 1;
                }
                if r.reached >= 4 && r.fps > 0.0 {
                    fps_vals.push(r.fps);
                    if r.low_1pct > 0.0 {
                        low_vals.push(r.low_1pct);
                    }
                }
            }
            (fps_vals, low_vals, vram_out, attempts)
        };

        let (mut fps_vals, mut low_vals, vram_out, attempts, exact_gpu) = {
            let (f, l, vo, att) = filtered(true);
            if !f.is_empty() {
                (f, l, vo, att, true)
            } else {
                let (f2, l2, vo2, att2) = filtered(false);
                (f2, l2, vo2, att2, false)
            }
        };

        if fps_vals.is_empty() {
            continue;
        }
        fps_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        low_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        out.push(BuildEstimate {
            id: build.id.clone(),
            name: build.name.clone(),
            median_fps: quantile(&fps_vals, 0.5),
            p10_fps: quantile(&fps_vals, 0.1),
            p90_fps: quantile(&fps_vals, 0.9),
            low_1pct: (!low_vals.is_empty()).then(|| quantile(&low_vals, 0.5)),
            sample_count: fps_vals.len(),
            exact_gpu,
            vram_out_count: vram_out,
            total_attempts: attempts,
        });
    }

    // Sort exact-GPU matches first, then by median FPS descending
    out.sort_by(|a, b| {
        b.exact_gpu
            .cmp(&a.exact_gpu)
            .then_with(|| {
                b.median_fps
                    .partial_cmp(&a.median_fps)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.sample_count.cmp(&a.sample_count))
    });
    out
}

pub fn reached_cn(reached: &str) -> &'static str {
    match reached {
        "playable" => "Playable",
        "world" => "World",
        "menu" => "Menu",
        "boots" => "Boots",
        "loads" => "Loads",
        _ => "Testing",
    }
}

pub fn is_our_engine(id: &str, name: &str) -> bool {
    let id_l = id.to_ascii_lowercase();
    let name_l = name.to_ascii_lowercase();
    id_l == "larp"
        || id_l == "larp-amd"
        || id_l == "cnf-larp"
        || name_l == "larp"
        || name_l == "larp-amd"
}

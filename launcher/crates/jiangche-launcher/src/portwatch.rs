//! Public statistics from PortWatch Lab: fetches live `victory-nvidia` test data and caches it for 12 hours;
//! falls back to the bundled snapshot (captured 2026-11-30) when offline, blocked, or if the API changes,
//! so the recommendations page always has data to display.
//!
//! Data is **community-measured**, not our own benchmarks: tested at 1440p render -> 4K output with no frame generation,
//! so median FPS per VRAM tier is lower than this launcher's default 720p/1080p + frame generation, which is expected.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Fetch URL (PortWatch Lab's public endpoint, same as used in `lab-stats.js`).
pub const URL: &str = "https://portwatch-vi.xyz/api/lab/stats/victory-nvidia";

/// Cache freshness duration: 12 hours.
pub const TTL_SECS: u64 = 12 * 3600;

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub name: String,
    pub reports: u32,
    pub median_fps: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub vram_gb: u32,
    pub reports: u32,
    pub median_fps: f32,
    /// Number of reports flagged as "out of VRAM".
    pub out_of_vram: u32,
}

/// A stats snapshot: timestamp, provenance, and numbers per VRAM tier.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// Capture timestamp (Unix seconds).
    pub at: u64,
    /// True if freshly fetched over the network (false = cached or bundled).
    pub fresh: bool,
    /// True if fetching failed and fell back to the bundled snapshot.
    pub bundled: bool,
    pub testers: u32,
    pub reports: u32,
    pub rows: Vec<Row>,
    /// Per-GPU stats (`byCard`), matched against the local GPU by name.
    pub cards: Vec<Card>,
}

impl Snapshot {
    /// VRAM tier: largest bucket not exceeding local VRAM (8/12/16/24).
    pub fn row_for(&self, vram_gb: u32) -> Option<&Row> {
        let vram = vram_gb.max(8);
        self.rows
            .iter()
            .filter(|row| row.vram_gb <= vram)
            .max_by_key(|row| row.vram_gb)
            .or_else(|| self.rows.iter().min_by_key(|row| row.vram_gb))
    }

    /// Exact-GPU stats (only if the name matches).
    pub fn card_for(&self, gpu: &str) -> Option<&Card> {
        let want = normalize(gpu);
        if want.is_empty() {
            return None;
        }
        let mut best: Option<&Card> = None;
        for card in self.cards.iter() {
            let name = normalize(&card.name);
            if name.is_empty() {
                continue;
            }
            let hit = want == name || want.contains(&name) || name.contains(&want);
            if hit
                && best.is_none_or(|best| {
                    normalize(&best.name).len() < name.len() && card.reports >= best.reports
                })
            {
                best = Some(card);
            }
        }
        best
    }
}

/// `NVIDIA GeForce RTX 3070` / `RTX 3060 12GB` -> `RTX3070` / `RTX306012GB`:
/// keep only alphanumerics and strip vendor/series prefixes so both formats align.
fn normalize(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let mut out = String::new();
    for word in upper.split_whitespace() {
        if matches!(word, "NVIDIA" | "GEFORCE" | "AMD" | "RADEON" | "GRAPHICS") {
            continue;
        }
        out.extend(word.chars().filter(|c| c.is_ascii_alphanumeric()));
    }
    out
}

/// Cache file: `%LOCALAPPDATA%\JiangChe VI\launcher\portwatch.json`.
pub fn cache_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(|local| {
        PathBuf::from(local)
            .join("JiangChe VI")
            .join("launcher")
            .join("portwatch.json")
    })
}

/// Called when opening the recommendations page: uses cache if < 12h old, otherwise fetches; falls back to cache/bundled on failure.
pub fn load() -> Snapshot {
    let cached = cache_path().and_then(|path| std::fs::read_to_string(path).ok());
    let parsed = cached.as_deref().and_then(parse);
    let now = unix_now();
    if let Some(snapshot) = &parsed
        && now.saturating_sub(snapshot.at) < TTL_SECS
    {
        return snapshot.clone();
    }
    let fresh = fetch();
    if let Some(snapshot) = fresh {
        return snapshot;
    }
    parsed.unwrap_or_else(bundled)
}

/// Force network refresh (Refresh button): writes cache on success, keeps existing data on failure.
pub fn refresh() -> Option<Snapshot> {
    let snapshot = fetch()?;
    if let Some(path) = cache_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, serde_json::to_string(&to_json(&snapshot)).unwrap_or_default());
    }
    Some(snapshot)
}

/// Fetch once from the network; writes cache on success.
fn fetch() -> Option<Snapshot> {
    let body = crate::update::get(URL).ok()?;
    let text = String::from_utf8_lossy(&body);
    let mut snapshot = parse(&text)?;
    snapshot.fresh = true;
    if let Some(path) = cache_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, serde_json::to_string(&to_json(&snapshot)).unwrap_or_default());
    }
    Some(snapshot)
}

/// Human-readable relative age like "12 hr ago": shown for both cached and live data so old numbers aren't mistaken for fresh ones.
pub fn age_text(at: u64) -> String {
    let secs = unix_now().saturating_sub(at);
    match secs {
        0..=3600 => "Within 1 hr".to_string(),
        3601..=86_400 => format!("{} hr ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Parses API JSON into a snapshot. Returns `None` if fields don't match (caller falls back to cache/bundled).
fn parse(text: &str) -> Option<Snapshot> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    // Our cached file wraps `{"at": ..., "data": {...}}`; raw API responses parse directly as well.
    let (root, at) = match value.get("data") {
        Some(data) => (
            data,
            value
                .get("at")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or_else(unix_now),
        ),
        None => (
            &value,
            value
                .get("at")
                .and_then(serde_json::Value::as_u64)
                .map_or_else(unix_now, |ms| ms / 1000),
        ),
    };
    let off = root.get("modes")?.get("off")?;
    let fps = off.get("fps")?;
    let caps = off.get("vram")?.get("byCap")?.as_array()?;
    let cards: Vec<Card> = fps
        .get("byCard")
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|card| {
                    Some(Card {
                        name: card.get("card")?.as_str()?.to_string(),
                        reports: card.get("n")?.as_u64()? as u32,
                        median_fps: card.get("median")?.as_f64()? as f32,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let rows: Vec<Row> = caps
        .iter()
        .filter_map(|cap| {
            let vram_gb = cap.get("gb")?.as_u64()? as u32;
            // Keep only tiers >= 8 GB with a median: 4/6 GB have too few samples to be meaningful.
            let median = cap.get("median")?.as_f64()?;
            if vram_gb < 8 {
                return None;
            }
            Some(Row {
                vram_gb,
                reports: cap.get("reports")?.as_u64()? as u32,
                median_fps: median as f32,
                out_of_vram: cap.get("out").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32,
            })
        })
        .collect();
    let mut rows = rows;
    rows.sort_by_key(|row| row.vram_gb);
    if rows.is_empty() {
        return None;
    }
    Some(Snapshot {
        at,
        fresh: false,
        bundled: false,
        testers: root
            .get("totals")
            .and_then(|t| t.get("testers"))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32,
        reports: root
            .get("totals")
            .and_then(|t| t.get("reports"))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32,
        rows,
        cards,
    })
}

fn to_json(snapshot: &Snapshot) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = snapshot
        .rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "gb": row.vram_gb,
                "reports": row.reports,
                "median": row.median_fps,
                "out": row.out_of_vram,
            })
        })
        .collect();
    let cards: Vec<serde_json::Value> = snapshot
        .cards
        .iter()
        .map(|card| {
            serde_json::json!({
                "card": card.name,
                "n": card.reports,
                "median": card.median_fps,
            })
        })
        .collect();
    serde_json::json!({
        "at": snapshot.at * 1000,
        "totals": { "testers": snapshot.testers, "reports": snapshot.reports },
        "modes": { "off": { "fps": { "byCard": cards }, "vram": { "byCap": rows } } }
    })
}

/// Bundled snapshot (captured 2026-11-30: 30 days, 248 testers, 254 reports). Used when offline.
pub fn bundled() -> Snapshot {
    const ROWS: [(u32, u32, f32, u32); 4] = [
        (8, 43, 7.0, 34),
        (12, 47, 9.4, 18),
        (16, 55, 13.7, 18),
        (24, 10, 19.7, 2),
    ];
    const CARDS: [(&str, u32, f32, u32); 6] = [
        // name, reports, median fps, vram
        ("RTX 5080", 17, 17.0, 16),
        ("RTX 3060 12GB", 16, 8.5, 12),
        ("RTX 5070", 14, 13.5, 12),
        ("RTX 4060", 13, 10.0, 8),
        ("RTX 4070", 6, 12.0, 12),
        ("RTX 3060 Ti", 6, 11.5, 8),
    ];
    let mut rows: Vec<Row> = ROWS
        .iter()
        .map(|&(vram_gb, reports, median_fps, out_of_vram)| Row {
            vram_gb,
            reports,
            median_fps,
            out_of_vram,
        })
        .collect();
    rows.sort_by_key(|row| row.vram_gb);
    let cards = CARDS
        .iter()
        .map(|(name, reports, median, _)| Card {
            name: (*name).to_string(),
            reports: *reports,
            median_fps: *median,
        })
        .collect();
    Snapshot {
        at: 1_796_006_198,
        fresh: false,
        bundled: true,
        testers: 248,
        reports: 254,
        rows,
        cards,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "at": 1796006198550,
        "totals": { "testers": 248, "reports": 254 },
        "modes": { "off": {
            "fps": { "byCard": [
                { "card": "RTX 3060 12GB", "n": 16, "median": 8.5 },
                { "card": "RTX 4060", "n": 13, "median": 10 }
            ]},
            "vram": { "byCap": [
                { "gb": 4, "reports": 1, "out": 0, "median": 3.8 },
                { "gb": 8, "reports": 43, "out": 34, "median": 7 },
                { "gb": 12, "reports": 47, "out": 18, "median": 9.4 },
                { "gb": 16, "reports": 55, "out": 18, "median": 13.7 }
            ]}
        }}
    }"#;

    #[test]
    fn the_live_json_is_read_into_rows() {
        let snapshot = parse(SAMPLE).expect("parse");
        assert_eq!(snapshot.testers, 248);
        assert_eq!(snapshot.at, 1_796_006_198);
        // The 4 GB sample is dropped; 8/12/16 remain.
        assert_eq!(snapshot.rows.len(), 3);
        assert_eq!(snapshot.rows[0].vram_gb, 8);
        assert_eq!(snapshot.row_for(8).unwrap().out_of_vram, 34);
        assert_eq!(snapshot.row_for(10).unwrap().vram_gb, 8);
        assert_eq!(snapshot.row_for(16).unwrap().median_fps, 13.7);
    }

    #[test]
    fn a_card_is_matched_by_name_across_spellings() {
        let snapshot = parse(SAMPLE).expect("parse");
        let card = snapshot.card_for("NVIDIA GeForce RTX 4060").expect("4060");
        assert_eq!(card.reports, 13);
        assert!(snapshot.card_for("NVIDIA GeForce RTX 3070").is_none());
    }

    #[test]
    fn the_bundled_snapshot_covers_every_vram_class() {
        let snapshot = bundled();
        assert_eq!(snapshot.row_for(8).unwrap().reports, 43);
        assert_eq!(snapshot.row_for(12).unwrap().median_fps, 9.4);
        assert_eq!(snapshot.row_for(16).unwrap().reports, 55);
        assert_eq!(snapshot.row_for(24).unwrap().median_fps, 19.7);
    }

    /// Run manually: `cargo test -p anyxboxx-launcher the_live_api_parses -- --ignored`
    /// Verifies the live API and WinHTTP (skipped in normal CI runs).
    #[test]
    #[ignore = "needs the network"]
    fn the_live_api_parses() {
        let snapshot = fetch().expect("portwatch api");
        assert!(snapshot.testers > 0);
        assert!(snapshot.rows.iter().any(|row| row.vram_gb == 8));
    }

    #[test]
    fn our_cache_round_trips() {
        let snapshot = bundled();
        let json = serde_json::to_string(&to_json(&snapshot)).expect("json");
        let back = parse(&json).expect("parse");
        assert_eq!(back.rows.len(), snapshot.rows.len());
        assert_eq!(back.rows[0].median_fps, snapshot.rows[0].median_fps);
    }
}

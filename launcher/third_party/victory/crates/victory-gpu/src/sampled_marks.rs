//! Recently sampled / on-screen textures: gives the eviction path a "don't drop what's visible" hint.
//!
//! Upstream VIctory-NVIDIA tracks this by host descriptor slot index (`MARKS`/`PARTS`/`TAKEN` in
//! `sampled.rs`). This engine lacks that slot layer, so we track by **texture address** with the
//! same semantics: record each sampled texture address per frame, and query [`sampled_lately`]
//! during eviction to identify textures still in recent use.
//!
//! Switch: `VICTORY_SAMPLED_MARKS=1` (off by default; when off, queries return `None` and eviction
//! behavior is unchanged).

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

/// Ring buffer window: one slot per second, keeping 120 seconds (matching upstream).
const POINTS: usize = 120;

struct Marks {
    /// Texture addresses sampled during this second.
    points: Vec<HashSet<usize>>,
    /// Current write slot (0..POINTS).
    at: usize,
    /// Frame stamp for each slot, used to evaluate "within the last N frames".
    stamps: Vec<u64>,
}

static MARKS: LazyLock<Option<Mutex<Marks>>> = LazyLock::new(|| {
    let on = std::env::var_os("VICTORY_SAMPLED_MARKS").is_some_and(|v| v == "1");
    on.then(|| {
        Mutex::new(Marks {
            points: vec![HashSet::new(); POINTS],
            at: 0,
            stamps: vec![0; POINTS],
        })
    })
});

/// Frame counter used by eviction to compute "within the last N frames".
static FRAME: AtomicU64 = AtomicU64::new(0);

/// Whether the switch is enabled (`VICTORY_SAMPLED_MARKS=1`). Checked on the recording path first
/// so disabled runs avoid taking the lock for every sampled texture.
pub(crate) fn on() -> bool {
    MARKS.is_some()
}

/// Called at the start of a frame: advance the frame counter and rotate to the next slot when due.
pub(crate) fn begin_frame() {
    let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
    let Some(marks) = MARKS.as_ref() else {
        return;
    };
    let mut marks = marks.lock().unwrap_or_else(|e| e.into_inner());
    // Rotate every 60 frames: 120 slots cover roughly 2 minutes at 60 fps.
    if frame % 60 == 0 {
        let at = (marks.at + 1) % POINTS;
        marks.at = at;
        marks.points[at].clear();
        marks.stamps[at] = frame;
    }
}

/// Record that texture `at` was sampled in this frame.
pub(crate) fn mark(at: usize) {
    let Some(marks) = MARKS.as_ref() else {
        return;
    };
    let frame = FRAME.load(Ordering::Relaxed);
    let mut marks = marks.lock().unwrap_or_else(|e| e.into_inner());
    let point = marks.at;
    if marks.stamps[point] == 0 {
        marks.stamps[point] = frame;
    }
    marks.points[point].insert(at);
}

/// Whether `at` was sampled within the last `frames` frames; `None` if disabled or not yet warmed.
pub(crate) fn sampled_lately(at: usize, frames: u64) -> Option<bool> {
    let marks = MARKS.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
    let now = FRAME.load(Ordering::Relaxed);
    if now < 120 {
        return None;
    }
    let cutoff = now.saturating_sub(frames);
    for (point, stamp) in marks.points.iter().zip(&marks.stamps) {
        if *stamp >= cutoff && point.contains(&at) {
            return Some(true);
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When disabled, every query returns `None` so eviction behavior is untouched.
    #[test]
    fn off_by_default() {
        if MARKS.is_none() {
            assert_eq!(sampled_lately(0x1000, 600), None);
        }
    }
}

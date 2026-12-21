//! 最近被采样 / 在屏幕上的纹理：给回收路径一个「别先扔正在看的」依据。
//!
//! 上游 VIctory-NVIDIA 用宿主描述符槽号做这件事（`sampled.rs` 的 `MARKS`/`PARTS`/`TAKEN`），
//! 我们这套引擎没有那层槽位模型，所以这里按**纹理地址**记，语义相同：
//! 每一帧把被采样到的纹理地址登记进去，回收时用 [`sampled_lately`] 判断「最近还在看」。
//!
//! 开关：`VICTORY_SAMPLED_MARKS=1`（默认关；没开时所有查询返回 `None`，回收路径不受影响）。

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

/// 环形窗口：每秒一个点，保留 120 秒（与上游一致）。
const POINTS: usize = 120;

struct Marks {
    /// 每个点记录「该秒内被采样到的纹理地址」。
    points: Vec<HashSet<usize>>,
    /// 当前写入的点（0..POINTS）。
    at: usize,
    /// 每点对应的帧号，用来算「最近 N 帧」。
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

/// 帧号：回收路径用它算「最近多少帧」。
static FRAME: AtomicU64 = AtomicU64::new(0);

/// 开关是否打开（`VICTORY_SAMPLED_MARKS=1`）。记录路径先用它挡一次，
/// 免得每张被采样的纹理都走到锁上。
pub(crate) fn on() -> bool {
    MARKS.is_some()
}

/// 一帧开始时调用：推进帧号，必要时滚到下一个点。
pub(crate) fn begin_frame() {
    let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
    let Some(marks) = MARKS.as_ref() else {
        return;
    };
    let mut marks = marks.lock().unwrap_or_else(|e| e.into_inner());
    // 每 60 帧换一个点：窗口 120 点 ≈ 两分钟（60 fps 下）。
    if frame % 60 == 0 {
        let at = (marks.at + 1) % POINTS;
        marks.at = at;
        marks.points[at].clear();
        marks.stamps[at] = frame;
    }
}

/// 这一帧采样到了 `at` 这块纹理。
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

/// `at` 是否最近 `frames` 帧内被采样过；`None` = 开关没开 / 还没攒够数据。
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

    /// 没开开关时，任何查询都是 `None`：回收路径不会被这段代码改变。
    #[test]
    fn off_by_default() {
        if MARKS.is_none() {
            assert_eq!(sampled_lately(0x1000, 600), None);
        }
    }
}

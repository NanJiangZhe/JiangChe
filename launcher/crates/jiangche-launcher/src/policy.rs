//! 引擎的「源码树」标记（`.victory-root`）会挡住它自己写游戏数据。
//!
//! 引擎有一条规矩：游戏数据（存档、转换后的资源、崩溃转储）不许落进它自己的源码树。
//! 判断办法是往数据目录的上层找 `.victory-root` 这个标记文件——只要找到，就拒绝启动并报
//! `refusing to use ... it is inside the VIctory source tree`，游戏随即以退出代码 1 退出。
//!
//! 真实案例（2026-11-29，群里一位 RTX 5090 用户）：解压时把源码树的标记一起带进了包根目录，
//! 结果「点启动 → 立刻退出」，日志里只有一句英文拒绝。普通玩家不可能知道要找隐藏文件，
//! 所以启动器在每次启动前把它挪走，并在日志里说清做了什么。

use std::path::{Path, PathBuf};

/// 标记文件名。
pub const MARKER: &str = ".victory-root";
/// 挪走后的名字：留着现场，也方便玩家自己挪回去。
pub const MOVED: &str = ".victory-root.moved-by-launcher";

/// 启动器自己所在目录里有没有这个标记。
pub fn stray(dir: &Path) -> Option<PathBuf> {
    let marker = dir.join(MARKER);
    marker.is_file().then_some(marker)
}

/// 把标记挪到同目录的 [`MOVED`]；没有标记时返回 `Ok(None)`。
pub fn move_marker(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let Some(marker) = stray(dir) else {
        return Ok(None);
    };
    let target = free_name(dir, MOVED);
    std::fs::rename(&marker, &target)?;
    Ok(Some(target))
}

/// 目标重名时加 `-2`、`-3`。
fn free_name(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(base);
    if !first.exists() {
        return first;
    }
    for n in 2..100 {
        let candidate = dir.join(format!("{base}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{base}-{}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stray_marker_is_moved_out_of_the_way() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(move_marker(dir.path()).expect("no marker").is_none());

        std::fs::write(dir.path().join(MARKER), b"").expect("write");
        assert!(stray(dir.path()).is_some());
        let moved = move_marker(dir.path()).expect("moved").expect("a path");
        assert!(moved.exists());
        assert!(!dir.path().join(MARKER).exists());
        assert!(stray(dir.path()).is_none());
    }

    #[test]
    fn moving_twice_keeps_both_copies() {
        let dir = tempfile::tempdir().expect("tempdir");
        for _ in 0..2 {
            std::fs::write(dir.path().join(MARKER), b"").expect("write");
            move_marker(dir.path()).expect("moved");
        }
        assert!(dir.path().join(MOVED).exists());
        assert!(dir.path().join(format!("{MOVED}-2")).exists());
    }
}

//! What the landing page shows and what its big button does, decided from plain facts.

use std::path::Path;

use crate::app::Verify;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// The folder is checked and whole.
    Ready,
    /// No game folder typed yet.
    NeedsFolder,
    /// A folder is typed but not checked, or the check is running.
    NeedsCheck,
    /// The check found missing or damaged files, or could not run.
    Problem,
}

pub fn folder_readiness(has_path: bool, verify: &Verify) -> Readiness {
    if !has_path {
        return Readiness::NeedsFolder;
    }
    match verify {
        Verify::Done(report) if report.is_ok() => Readiness::Ready,
        Verify::Done(_) | Verify::Failed(_) => Readiness::Problem,
        Verify::NotRun | Verify::Running => Readiness::NeedsCheck,
    }
}

/// The text of the hero button.
pub fn play_label(readiness: Readiness, busy: bool, verifying: bool) -> &'static str {
    if verifying {
        return "正在检查游戏目录…";
    }
    if busy {
        return "正在启动…";
    }
    match readiness {
        Readiness::Ready => "启动游戏",
        Readiness::NeedsFolder => "选择游戏目录",
        Readiness::NeedsCheck => "检查游戏目录",
        Readiness::Problem => "修复游戏目录",
    }
}

/// Whether the shader cache folder exists and holds at least one real non-empty file
/// (recursing into `shaders\` / `pipelines\` subfolders so empty placeholder dirs never false-positive).
pub fn cache_filled(dir: Option<&Path>) -> bool {
    let Some(root) = dir else {
        return false;
    };
    if !root.is_dir() {
        return false;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                let name = entry.file_name();
                if !name.to_string_lossy().ends_with(".tmp")
                    && entry.metadata().is_ok_and(|m| m.len() > 0)
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readiness_follows_the_folder_and_its_check() {
        assert_eq!(
            folder_readiness(false, &Verify::NotRun),
            Readiness::NeedsFolder
        );
        assert_eq!(
            folder_readiness(true, &Verify::NotRun),
            Readiness::NeedsCheck
        );
        assert_eq!(
            folder_readiness(true, &Verify::Running),
            Readiness::NeedsCheck
        );
        assert_eq!(
            folder_readiness(true, &Verify::Failed("x".into())),
            Readiness::Problem
        );
    }

    #[test]
    fn the_button_says_what_comes_next() {
        assert_eq!(play_label(Readiness::Ready, false, false), "启动游戏");
        assert_eq!(play_label(Readiness::Ready, true, false), "正在启动…");
        assert_eq!(
            play_label(Readiness::NeedsFolder, false, false),
            "选择游戏目录"
        );
        assert_eq!(
            play_label(Readiness::NeedsCheck, true, true),
            "正在检查游戏目录…"
        );
    }

    #[test]
    fn the_cache_counts_only_when_it_holds_something() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(!cache_filled(Some(dir.path())));
        std::fs::write(dir.path().join("a.bin"), b"x").expect("write");
        assert!(cache_filled(Some(dir.path())));
        assert!(!cache_filled(Some(&dir.path().join("缺失"))));
        assert!(!cache_filled(None));
    }
}

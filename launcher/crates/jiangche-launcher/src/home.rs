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
        return "Checking game folder...";
    }
    if busy {
        return "Launching...";
    }
    match readiness {
        Readiness::Ready => "Launch Game",
        Readiness::NeedsFolder => "Select Game Folder",
        Readiness::NeedsCheck => "Check Game Folder",
        Readiness::Problem => "Repair Game Folder",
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
        assert_eq!(play_label(Readiness::Ready, false, false), "Launch Game");
        assert_eq!(play_label(Readiness::Ready, true, false), "Launching...");
        assert_eq!(
            play_label(Readiness::NeedsFolder, false, false),
            "Select Game Folder"
        );
        assert_eq!(
            play_label(Readiness::NeedsCheck, true, true),
            "Checking game folder..."
        );
    }

    #[test]
    fn the_cache_counts_only_when_it_holds_something() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(!cache_filled(Some(dir.path())));
        std::fs::write(dir.path().join("a.bin"), b"x").expect("write");
        assert!(cache_filled(Some(dir.path())));
        assert!(!cache_filled(Some(&dir.path().join("missing"))));
        assert!(!cache_filled(None));
    }
}

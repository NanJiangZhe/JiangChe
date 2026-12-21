//! Window-side state and actions for the updater: source discovery, checking, downloading, and status labels.

use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};

use crate::app::App;
use crate::picker;
use crate::update::{self, Entry, Manifest};

/// Current status of the updater.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Update {
    /// Not checked yet (or no update URL configured).
    #[default]
    Idle,
    Checking,
    /// Already up to date (carries the reported version).
    Latest(String),
    /// Update available: manifest and files to download.
    Available(Box<Manifest>, Vec<Entry>),
    /// Announcement only: remote version is newer, but files are hosted externally (manual download).
    Announced(Box<Manifest>),
    /// Downloading `done / total`.
    Applying { done: usize, total: usize },
    /// Download finished; takes effect on next launch.
    Applied(String),
    Failed(String),
}

impl Update {
    /// Status badge text shown in the top-right corner of the card.
    pub fn summary(&self) -> String {
        match self {
            Update::Idle => "Not checked".to_string(),
            Update::Checking => "Checking...".to_string(),
            // Show the local version rather than the server string so users aren't misled.
            Update::Latest(_) => format!(
                "Up to date (local v{} - {})",
                crate::about::VERSION,
                crate::about::BUILD
            ),
            Update::Available(manifest, stale) => {
                format!("Update available {} ({} files)", manifest.version, stale.len())
            }
            Update::Announced(manifest) => format!("Update available {} (manual download)", manifest.version),
            Update::Applying { done, total } => format!("Downloading {done}/{total}"),
            Update::Applied(text) => text.clone(),
            Update::Failed(error) => format!("Check failed: {error}"),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Update::Checking | Update::Applying { .. })
    }
}

/// Version dismissed via "Skip this version", stored in the launcher directory.
fn skipped_version() -> Option<String> {
    let path = picker::launcher_dir()?.join("update-skipped.txt");
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

impl App {
    /// "Skip this version": save the version so future checks do not pop up this announcement again.
    pub fn ignore_announcement(&mut self) {
        let Update::Announced(manifest) = &self.update else { return };
        if let Some(dir) = picker::launcher_dir() {
            let _ = std::fs::write(dir.join("update-skipped.txt"), manifest.version.trim());
        }
        self.update = Update::Latest(manifest.version.clone());
    }

    /// "Download": open the download URL in the default browser.
    pub fn open_announcement(&mut self) {
        let Update::Announced(manifest) = &self.update else { return };
        let Some(url) = manifest.effective_download_url() else { return };
        open_url(&url);
    }
}

/// Opens a URL in the default system browser via `ShellExecuteW` (avoids `cmd` mangling `&`).
pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let operation = HSTRING::from("open");
        let file = HSTRING::from(url);
        // SAFETY: passes two NUL-terminated wide strings to ShellExecuteW without retaining the handle.
        unsafe {
            ShellExecuteW(
                None,
                windows::core::PCWSTR(operation.as_ptr()),
                windows::core::PCWSTR(file.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = url;
    }
}

/// Messages sent back from the background updater thread.
pub enum Word {
    Line(String),
    Checked(Box<Manifest>, Vec<Entry>, String),
    Progress(usize, usize),
    Applied(String),
    Failed(String),
}

impl App {
    /// Update sources: entries from `<exe dir>/update.txt` plus built-in defaults.
    /// Multiple lines act as ordered fallbacks when an earlier source fails.
    pub fn find_update_url(&mut self) {
        if !self.update_sources.is_empty() {
            return;
        }
        let Some(dir) = picker::launcher_dir() else { return };
        self.update_sources = update::sources_from_dir(&dir);
        if self.update_url.is_none() {
            self.update_url = self.update_sources.first().cloned();
        }
        if self.update_url_text.is_empty() {
            // Show only URLs written in the local file (built-in defaults should not be saved back).
            let local = update::urls_from_dir(&dir);
            if !local.is_empty() {
                self.update_url_text = local.join("\n");
            }
        }
    }

    /// Writes the configured URLs back to `<exe dir>/update.txt`, one per line.
    /// Clearing all lines falls back to the built-in sources.
    pub fn save_update_url(&mut self) {
        let Some(root) = picker::launcher_dir() else {
            self.update = Update::Failed("Launcher directory not found".into());
            return;
        };
        let mut urls = Vec::new();
        for line in self.update_url_text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !(line.starts_with("http://") || line.starts_with("https://")) {
                self.update = Update::Failed(format!("URL must start with http:// or https://: {line}"));
                return;
            }
            if !urls.iter().any(|seen: &String| seen.eq_ignore_ascii_case(line)) {
                urls.push(line.to_string());
            }
        }
        let mut text = String::from(
            "# Update sources: full URL to update.json, one per line.\r\n\
             # Falls back to the next URL on failure; leave empty to use built-in sources.\r\n",
        );
        for url in &urls {
            text.push_str(url);
            text.push_str("\r\n");
        }
        let path = root.join(update::URL_FILE);
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.update_sources = urls.clone();
                for url in update::DEFAULT_SOURCES {
                    if !self.update_sources.iter().any(|seen| seen.eq_ignore_ascii_case(url)) {
                        self.update_sources.push((*url).to_string());
                    }
                }
                self.update_url = self.update_sources.first().cloned();
                self.update = Update::Idle;
                self.notice = Some(format!("Update URLs saved to {}", path.display()));
            }
            Err(error) => self.update = Update::Failed(format!("{}: {error}", path.display())),
        }
    }

    pub fn check_updates(&mut self) {
        self.find_update_url();
        if self.update_sources.is_empty() {
            self.update = Update::Failed(format!(
                "No update URL configured: place a {} file in the launcher directory",
                update::URL_FILE
            ));
            return;
        }
        let Some(root) = picker::launcher_dir() else {
            self.update = Update::Failed("Launcher directory not found".into());
            return;
        };
        if self.update.busy() {
            return;
        }
        let sources = self.update_sources.clone();
        let (tx, rx) = mpsc::channel();
        self.update = Update::Checking;
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            // Try sources in order; the first one that serves a manifest is used for downloads too.
            match update::fetch_first(&sources) {
                Ok((manifest, url)) => {
                    let stale = manifest.stale(&root);
                    let _ = tx.send(Word::Checked(Box::new(manifest), stale, url));
                }
                Err(error) => {
                    let _ = tx.send(Word::Failed(error));
                }
            }
        });
    }

    pub fn apply_update(&mut self) {
        let Update::Available(_, stale) = self.update.clone() else {
            return;
        };
        let (Some(url), Some(root)) = (self.update_url.clone(), picker::launcher_dir()) else {
            self.update = Update::Failed("Missing update URL or launcher directory".into());
            return;
        };
        // Base URL is the directory containing the manifest (cannot append filenames directly to `.../update.json`).
        let base = update::base_of(&url);
        let total = stale.len();
        let (tx, rx) = mpsc::channel();
        self.update = Update::Applying { done: 0, total };
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let me = std::env::current_exe().ok();
            let mut done = 0;
            for entry in &stale {
                // Path safety check: reject absolute paths, drive letters, and `..` traversal.
                let rel = entry.path.trim();
                let bad_path = rel.is_empty()
                    || rel.starts_with('/')
                    || rel.starts_with('\\')
                    || rel.contains(':')
                    || rel.split(['/', '\\']).any(|seg| seg == "..");
                if bad_path {
                    let _ = tx.send(Word::Failed(format!("Security check failed: illegal path in manifest ({rel})")));
                    return;
                }
                let mut target = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                // Stage the running launcher executable as `.new` so it is swapped on next launch.
                let is_me = me.as_deref().is_some_and(|exe| {
                    entry
                        .path
                        .rsplit('/')
                        .next()
                        .is_some_and(|name| exe.file_name().is_some_and(|own| own == name))
                });
                if is_me && let Some(exe) = me.as_deref() {
                    target = update::staged_name(exe);
                }
                let _ = tx.send(Word::Line(format!("Updating: {}", entry.path)));
                match update::download_file(&base, entry, &target) {
                    Ok(_) => {
                        done += 1;
                        let _ = tx.send(Word::Progress(done, total));
                    }
                    Err(error) => {
                        let _ = tx.send(Word::Failed(error));
                        return;
                    }
                }
            }
            let _ = tx.send(Word::Applied(format!(
                "Updated {done} files. Restart the launcher to apply."
            )));
        });
    }

    /// Polls messages from the background updater task.
    pub(crate) fn poll_update(&mut self) {
        let Some(rx) = self.update_rx.take() else {
            return;
        };
        let mut keep = true;
        loop {
            match rx.try_recv() {
                Ok(Word::Line(line)) => self.log_line(format!("== {line} ==")),
                Ok(Word::Checked(manifest, stale, url)) => {
                    // Promote the working source to the front for future downloads and checks.
                    if let Some(at) = self
                        .update_sources
                        .iter()
                        .position(|seen| seen.eq_ignore_ascii_case(&url))
                    {
                        let used = self.update_sources.remove(at);
                        self.update_sources.insert(0, used);
                    }
                    self.update_url = Some(url);
                    // Announcement-only when newer and either hosted externally or missing a file list.
                    // Manifests with `files` and no external `url` use automatic download (`Available`).
                    let newer = update::is_newer(&manifest.version, crate::about::BUILD);
                    let announce_only = manifest.url.is_some() || manifest.files.is_empty();
                    let skipped = skipped_version();
                    self.update = if newer
                        && announce_only
                        && skipped.as_deref() != Some(manifest.version.trim())
                    {
                        Update::Announced(manifest)
                    } else if stale.is_empty() {
                        Update::Latest(manifest.version.clone())
                    } else {
                        Update::Available(manifest, stale)
                    };
                }
                Ok(Word::Progress(done, total)) => self.update = Update::Applying { done, total },
                Ok(Word::Applied(text)) => {
                    self.update = Update::Applied(text);
                    keep = false;
                    break;
                }
                Ok(Word::Failed(error)) => {
                    self.update = Update::Failed(error);
                    keep = false;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    keep = false;
                    break;
                }
            }
        }
        if keep {
            self.update_rx = Some(rx);
        }
        if !self.update.busy() {
            self.update_rx = None;
        }
    }
}

/// Tests that `Update::summary()` produces clear, human-readable text.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_what_is_going_on() {
        assert_eq!(Update::Idle.summary(), "Not checked");
        assert!(Update::Latest("v1".into()).summary().contains("Up to date"));
        assert!(Update::Applying { done: 2, total: 5 }.summary().contains("2/5"));
        assert!(Update::Failed("unreachable".into()).summary().contains("unreachable"));
        assert!(Update::Checking.busy());
        assert!(!Update::Latest("v1".into()).busy());
    }
}

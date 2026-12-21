//! One-click export of a redacted diagnostic bundle (ZIP) and crash-safe startup marker.
//!
//! All bundled content redacts local usernames and sensitive paths (`C:\Users\<USER>`) so it can
//! be safely shared for troubleshooting.

use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Redacts Windows usernames, user profile paths, and sensitive token/cookie/authorization lines.
pub fn redact_pii(input: &str) -> String {
    let mut out = input.to_string();

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = profile.trim();
        if !p.is_empty() {
            out = replace_case_insensitive(&out, p, r"C:\Users\<USER>");
            let slash = p.replace('\\', "/");
            out = replace_case_insensitive(&out, &slash, "C:/Users/<USER>");
        }
    }
    if let Ok(user) = std::env::var("USERNAME") {
        let u = user.trim();
        if u.len() >= 2 {
            out = replace_case_insensitive(&out, &format!(r"\Users\{u}\"), r"\Users\<USER>\");
            out = replace_case_insensitive(&out, &format!("/Users/{u}/"), "/Users/<USER>/");
            out = replace_case_insensitive(&out, &format!(r"\Users\{u}"), r"\Users\<USER>");
            out = replace_case_insensitive(&out, &format!("/Users/{u}"), "/Users/<USER>");
        }
    }

    // Redact lines that may contain tokens, cookies, or authorization headers.
    let mut cleaned = String::with_capacity(out.len());
    for line in out.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("token") && (lower.contains('=') || lower.contains(':'))
            || lower.contains("cookie") && (lower.contains('=') || lower.contains(':'))
            || lower.contains("authorization:")
        {
            cleaned.push_str("<REDACTED_SECRET_LINE>");
        } else {
            cleaned.push_str(line);
        }
        cleaned.push('\n');
    }
    cleaned
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_h = haystack.to_ascii_lowercase();
    let lower_n = needle.to_ascii_lowercase();
    if !lower_h.contains(&lower_n) {
        return haystack.to_string();
    }
    let mut result = String::with_capacity(haystack.len());
    let mut last = 0;
    let mut search_from = 0;
    while let Some(rel) = lower_h[search_from..].find(&lower_n) {
        let idx = search_from + rel;
        // Replace only on valid UTF-8 char boundaries (defensive check for ASCII needles).
        if haystack.is_char_boundary(idx) && haystack.is_char_boundary(idx + needle.len()) {
            result.push_str(&haystack[last..idx]);
            result.push_str(replacement);
            last = idx + needle.len();
            search_from = last;
        } else {
            search_from = idx + 1;
        }
    }
    result.push_str(&haystack[last..]);
    result
}

/// Reads up to the last `max_bytes` bytes of a file as lossy UTF-8.
fn read_tail_utf8(path: &Path, max_bytes: usize) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    let slice = if data.len() > max_bytes {
        &data[data.len() - max_bytes..]
    } else {
        &data[..]
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// Writes a redacted diagnostic ZIP to `<launcher_dir>\diag\` (or `%LOCALAPPDATA%\JiangChe VI\launcher\diag\`).
pub struct BundleInput {
    pub summary_text: String,
    pub launcher_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub game_dir: Option<PathBuf>,
    pub settings_path: Option<PathBuf>,
}

pub fn create_redacted_zip(input: BundleInput) -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA");
    let out_dir = input
        .launcher_dir
        .as_deref()
        .map(|d| d.join("diag"))
        .or_else(|| {
            local
                .as_deref()
                .map(|l| PathBuf::from(l).join("JiangChe VI").join("launcher").join("diag"))
        })
        .ok_or_else(|| "Unable to determine diagnostic bundle output directory.".to_string())?;
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Failed to create diagnostics directory: {e}"))?;

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let zip_path = out_dir.join(format!("JiangChe_GTAVI_Diag_{secs}.zip"));

    let file = std::fs::File::create(&zip_path)
        .map_err(|e| format!("Failed to create diagnostic archive: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 1. Hardware, settings, and latest session diagnostic summary
    zip.start_file("summary.txt", opts)
        .map_err(|e| format!("Failed to add summary.txt: {e}"))?;
    zip.write_all(redact_pii(&input.summary_text).as_bytes())
        .map_err(|e| format!("Failed to write summary.txt: {e}"))?;

    // 2. Launcher log (last 512 KB max)
    if let Some(log_file) = crate::detached::launcher_log_file(local.as_deref())
        && let Some(text) = read_tail_utf8(&log_file, 512 * 1024)
    {
        let _ = zip.start_file("launcher.log", opts);
        let _ = zip.write_all(redact_pii(&text).as_bytes());
    }

    // 3. Latest game log (last 1 MB max)
    if let Some(game_log_dir) = crate::detached::find_game_log_dir(
        input.data_dir.as_deref(),
        input.launcher_dir.as_deref(),
        input.game_dir.as_deref(),
        local.as_deref(),
    ) && let Some(latest) = crate::detached::newest_game_log(&game_log_dir)
        && let Some(text) = read_tail_utf8(&latest, 1024 * 1024)
    {
        let _ = zip.start_file("game_latest.log", opts);
        let _ = zip.write_all(redact_pii(&text).as_bytes());
    }

    // 4. Launcher settings.toml (redacted)
    if let Some(sp) = input.settings_path.as_deref()
        && let Some(text) = read_tail_utf8(sp, 128 * 1024)
    {
        let _ = zip.start_file("settings_redacted.toml", opts);
        let _ = zip.write_all(redact_pii(&text).as_bytes());
    }

    // 5. In-game F1 settings.ini (redacted)
    if let Some(d) = input.data_dir.as_deref() {
        let ini = d.join("7952987A").join("settings.ini");
        if let Some(text) = read_tail_utf8(&ini, 128 * 1024) {
            let _ = zip.start_file("larp_settings_redacted.ini", opts);
            let _ = zip.write_all(redact_pii(&text).as_bytes());
        }
    }

    zip.finish().map_err(|e| format!("Failed to finalize ZIP: {e}"))?;
    Ok(zip_path)
}

/// Path to the previous-crash marker file (`%LOCALAPPDATA%\JiangChe VI\launcher\last-crash.flag`).
pub fn crash_flag_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(local)
            .join("JiangChe VI")
            .join("launcher")
            .join("last-crash.flag"),
    )
}

pub fn load_crash_reason() -> Option<String> {
    let p = crash_flag_path()?;
    let text = std::fs::read_to_string(p).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn save_crash_reason(reason: &str) {
    if let Some(p) = crash_flag_path() {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, reason);
    }
}

pub fn clear_crash_reason() {
    if let Some(p) = crash_flag_path() {
        let _ = std::fs::remove_file(p);
    }
}

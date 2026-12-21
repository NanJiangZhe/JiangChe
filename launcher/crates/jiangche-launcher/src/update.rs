//! Updates: check, download, and apply patches, plus distributor helpers to generate manifests and serve files.
//!
//! By design, **each file's SHA-256 is the source of truth** rather than version numbers. A distributor
//! runs `--make-update <dir>` to hash every file in the package (excluding player data) into `update.json`
//! and copy changed files; `--serve <port> <dir>` serves them over HTTP. Clients compare `update.json`
//! against local files, download only changed files, verify SHA-256, and move them into place.
//!
//! Transport is plain HTTP; put a reverse proxy in front for HTTPS.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Manifest filename (placed at the root of the update directory).
pub const MANIFEST: &str = "update.json";
/// Optional file containing update source URL(s), one per line.
pub const URL_FILE: &str = "update.txt";
/// Disabled in the English edition (overwrite upgrades only via installer).
pub const DEFAULT_SOURCES: &[&str] = &[];
/// Player data: never updated, uploaded, or overwritten.
const NEVER: [&str; 2] = ["engine-home/data", "engine-home/logs"];

/// An update manifest.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// Human-readable version string (e.g. `2026-11-29`).
    #[serde(default)]
    pub version: String,
    /// Release summary (may be empty).
    #[serde(default)]
    pub notes: String,
    /// Full announcement text (falls back to `notes` when empty).
    #[serde(default)]
    pub announcement: String,
    /// Download page URL for non-direct downloads (cloud drives, etc.).
    /// When set and `files` is empty, the launcher shows the announcement without auto-updating.
    #[serde(default)]
    pub url: Option<String>,
    /// Per-file relative path (forward slashes), size, and SHA-256. Leave empty for announcement-only manifests.
    #[serde(default)]
    pub files: Vec<Entry>,
}

impl Manifest {
    /// Announcement text (prefers `announcement`, falls back to `notes`).
    pub fn raw_announcement(&self) -> &str {
        if self.announcement.trim().is_empty() {
            self.notes.trim()
        } else {
            self.announcement.trim()
        }
    }

    /// If the announcement body itself contains a download URL line, prefer that link over `self.url`
    /// so forgetting to update `url` never shows stale links.
    pub fn effective_download_url(&self) -> Option<String> {
        for line in self.raw_announcement().lines().rev() {
            if let Some(url) = extract_download_line_url(line) {
                return Some(url);
            }
        }
        self.url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    /// Display announcement text with extracted download lines stripped to avoid duplicate links.
    pub fn display_announcement(&self) -> String {
        let kept: Vec<&str> = self
            .raw_announcement()
            .lines()
            .filter(|line| extract_download_line_url(line).is_none())
            .collect();
        kept.join("\n").trim().to_string()
    }
}

fn extract_download_line_url(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let lower = trimmed.to_ascii_lowercase();
    let scheme_pos = lower.find("https://").or_else(|| lower.find("http://"))?;
    let prefix = trimmed[..scheme_pos].trim();
    let is_download_label = prefix.is_empty()
        || prefix.contains("\u{4e0b}\u{8f7d}")
        || prefix.contains("\u{7f51}\u{76d8}")
        || prefix.contains("\u{94fe}\u{63a5}")
        || prefix.contains("\u{5730}\u{5740}")
        || prefix.to_ascii_lowercase().contains("download")
        || prefix.to_ascii_lowercase().contains("url");
    if !is_download_label {
        return None;
    }
    let rest = &trimmed[scheme_pos..];
    let url = rest
        .split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '\u{ff09}' | ')' | ']' | '\u{3011}' | '>' | '\u{300b}' | '\u{ff0c}' | ','
                )
        })
        .next()
        .unwrap_or("")
        .trim();
    if url.len() > "https://".len() {
        Some(url.to_string())
    } else {
        None
    }
}

/// A single file entry inside a manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// Optional direct download URL (e.g. GitHub Release / Cloudflare R2 / OSS).
    /// When provided, the file is fetched from this URL instead of relative to `update.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Compare whether `candidate` is newer than `current` (date + letter style, case-insensitive, optional leading `v`).
/// Equal versions are never considered newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let norm = |text: &str| normalize_version(&text.trim_start_matches(['v', 'V']));
    let (candidate, current) = (norm(candidate), norm(current));
    !candidate.is_empty() && candidate != current && candidate > current
}

/// Zero-pad single-digit month/day segments (e.g. `2026-12-1a` -> `2026-12-01a`) so string ordering stays accurate.
fn normalize_version(text: &str) -> String {
    let text = text.trim().to_ascii_lowercase();
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 {
        return text;
    }
    let pad = |part: &str| -> String {
        let bytes = part.as_bytes();
        let short = match bytes.len() {
            1 => bytes[0].is_ascii_digit(),
            _ => bytes[0].is_ascii_digit() && !bytes[1].is_ascii_digit(),
        };
        if short { format!("0{part}") } else { part.to_string() }
    };
    format!("{}-{}-{}", parts[0], pad(parts[1]), pad(parts[2]))
}

impl Manifest {
    /// Files relative to `root` that need updating (missing or SHA-256 mismatch).
    pub fn stale(&self, root: &Path) -> Vec<Entry> {
        self.files
            .iter()
            .filter(|entry| {
                let path = root.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
                if !path.is_file() {
                    return true;
                }
                match file_sha256(&path) {
                    Ok(sha) => !sha.eq_ignore_ascii_case(&entry.sha256),
                    Err(_) => true,
                }
            })
            .cloned()
            .collect()
    }
}

/// Compute a file's SHA-256 (lowercase hex).
pub fn file_sha256(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// All files in the package except player data, sorted by forward-slash relative path.
pub fn package_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if is_player_data(&rel) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() && rel != MANIFEST && rel != URL_FILE {
                out.push((path, rel));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Player data (saves, logs): excluded from manifests and never overwritten.
pub fn is_player_data(rel: &str) -> bool {
    let rel = rel.replace('\\', "/").to_ascii_lowercase();
    NEVER.iter().any(|never| rel == *never || rel.starts_with(&format!("{never}/")))
}

/// `--make-update`: hash files in `root` into `out/update.json` and copy only changed files to `out`.
pub fn make_update(root: &Path, out: &Path, version: &str, notes: &str) -> Result<Manifest, String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let previous = read_manifest(out).unwrap_or_default();
    let known: HashMap<&str, &str> = previous
        .files
        .iter()
        .map(|entry| (entry.path.as_str(), entry.sha256.as_str()))
        .collect();
    let mut manifest = Manifest {
        version: version.to_string(),
        notes: notes.to_string(),
        announcement: String::new(),
        url: None,
        files: Vec::new(),
    };
    for (path, rel) in package_files(root) {
        let sha = file_sha256(&path)?;
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if known.get(rel.as_str()) != Some(&sha.as_str()) {
            let target = out.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            std::fs::copy(&path, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        manifest.files.push(Entry {
            path: rel,
            size,
            sha256: sha,
            url: None,
        });
    }
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    let path = out.join(MANIFEST);
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(manifest)
}

fn read_manifest(dir: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Fetch `update.json`.
pub fn fetch(url: &str) -> Result<Manifest, String> {
    let body = get(url)?;
    let text = String::from_utf8_lossy(&body);
    serde_json::from_str(&text).map_err(|e| format!("Invalid update.json: {e}"))
}

/// Download a file to `target` (writes `.part`, verifies size & SHA-256, then renames). Returns bytes written.
pub fn download_file(base: &str, entry: &Entry, target: &Path) -> Result<u64, String> {
    let url = entry
        .url
        .as_deref()
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| join_url(base, &entry.path));
    let bytes = get(&url)?;
    if bytes.len() as u64 != entry.size {
        return Err(format!(
            "{}: size mismatch (manifest {}, downloaded {})",
            entry.path,
            entry.size,
            bytes.len()
        ));
    }
    use sha2::{Digest, Sha256};
    let sha = format!("{:x}", Sha256::digest(&bytes));
    if !sha.eq_ignore_ascii_case(&entry.sha256) {
        return Err(format!("{}: checksum mismatch (corrupted or incomplete download)", entry.path));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let part = target.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(bytes.len() as u64)
}

/// Percent-encode non-ASCII and reserved characters in a URL path while keeping `/` intact.
pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Decode `%XX` sequences back to raw UTF-8 bytes.
pub fn decode_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = &text[at + 1..at + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Return the base directory URL of a manifest (`https://h/jc/update.json` -> `https://h/jc`).
pub fn base_of(manifest_url: &str) -> String {
    let trimmed = manifest_url.trim().trim_end_matches('/');
    match trimmed.rfind('/') {
        // Only strip the last segment; keep bare origins like `https://h` intact.
        Some(at) if !trimmed[at..].is_empty() && !trimmed.ends_with("://") => trimmed[..at].to_string(),
        _ => trimmed.to_string(),
    }
}

/// Join `base` (e.g. `http://host:8000/`) with a manifest-relative path.
pub fn join_url(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

/// Read update URLs from `<exe dir>/update.txt` (disabled in this build).
pub fn urls_from_dir(_dir: &Path) -> Vec<String> {
    Vec::new()
}

/// Accept a unique `http(s)://` URL after trimming whitespace and trailing commas.
fn push_url(out: &mut Vec<String>, url: &str) {
    let url = url.trim().trim_end_matches(',').trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if !out.iter().any(|seen| seen.eq_ignore_ascii_case(url)) {
        out.push(url.to_string());
    }
}

/// Return the first update URL from `<exe dir>/update.txt` (legacy helper).
pub fn url_from_dir(dir: &Path) -> Option<String> {
    urls_from_dir(dir).into_iter().next()
}

/// Return candidate update sources (disabled in this build).
pub fn sources_from_dir(_dir: &Path) -> Vec<String> {
    Vec::new()
}

/// Try each source in order and return the first valid manifest; combine all errors if none succeed.
pub fn fetch_first(sources: &[String]) -> Result<(Manifest, String), String> {
    if sources.is_empty() {
        return Err(format!("No update URLs configured: add a URL line to {}", URL_FILE));
    }
    let mut errors = Vec::new();
    for url in sources {
        match fetch(url) {
            Ok(manifest) => return Ok((manifest, url.clone())),
            Err(error) => errors.push(format!("{url} -> {error}")),
        }
    }
    Err(format!("All update sources failed:\n{}", errors.join("\n")))
}

/// Fetch a URL. Uses WinHTTP on Windows for TLS and system proxy support.
pub(crate) fn get(url: &str) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        return winhttp::get(url);
    }
    #[allow(unreachable_code)]
    plain_get(url)
}

/// Plain `http://` fallback (non-Windows; Windows uses `winhttp`).
fn plain_get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("Only http:// URLs are supported: {url}"))?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let connect = if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    let mut stream = TcpStream::connect(&connect).map_err(|e| format!("Failed to connect to {connect}: {e}"))?;
    let path = encode_path(path);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: {authority}\r\nUser-Agent: JiangChe-GTA-VI\r\nAccept: */*\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("Failed to send request to {connect}: {e}"))?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| format!("Failed to read response from {connect}: {e}"))?;
    split_response(&response)
}

/// Native Windows WinHTTP client (handles TLS, proxies, and redirects).
#[cfg(windows)]
mod winhttp {
    use std::ffi::c_void;

    type Handle = *mut c_void;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> Handle;
        fn WinHttpConnect(session: Handle, host: *const u16, port: u16, reserved: u32) -> Handle;
        fn WinHttpOpenRequest(
            connect: Handle,
            verb: *const u16,
            path: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> Handle;
        fn WinHttpSendRequest(
            request: Handle,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: Handle,
            info: u32,
            name: *const u16,
            buffer: *mut c_void,
            len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(request: Handle, buffer: *mut c_void, len: u32, read: *mut u32) -> i32;
        fn WinHttpCloseHandle(handle: Handle) -> i32;
    }

    /// `WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER`
    const STATUS_CODE: u32 = 19 | 0x2000_0000;
    /// Default system WinHTTP proxy configuration.
    const ACCESS_DEFAULT_PROXY: u32 = 0;
    const ACCESS_NO_PROXY: u32 = 1;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `https://host:port/path?a=b` -> `(secure, host, port, path)`.
    pub(super) fn parse(url: &str) -> Option<(bool, String, u16, String)> {
        let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("http://") {
            (false, rest)
        } else {
            return None;
        };
        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, "/"),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
                (host.to_string(), port.parse().ok()?)
            }
            _ => (
                authority.to_string(),
                if secure { 443 } else { 80 },
            ),
        };
        (!host.is_empty()).then_some((secure, host, port, path.to_string()))
    }

    pub fn get(url: &str) -> Result<Vec<u8>, String> {
        let (secure, host, port, path) = parse(url).ok_or_else(|| format!("Invalid URL: {url}"))?;
        // Keep the query string verbatim after `?`; percent-encode the path portion.
        let (path, query) = match path.find('?') {
            Some(at) => (super::encode_path(&path[..at]), path[at..].to_string()),
            None => (super::encode_path(&path), String::new()),
        };
        let path = format!("{path}{query}");
        let (agent, verb, host_w, path_w) = (
            wide("JiangChe-GTA-VI/1"),
            wide("GET"),
            wide(&host),
            wide(&path),
        );
        // SAFETY: Standard WinHTTP calls; handles are null-checked and closed before returning.
        // Bypass system proxy for loopback addresses so local patch servers remain reachable.
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host.starts_with("127.")
            || host == "::1"
            || host == "[::1]";
        let access = if loopback { ACCESS_NO_PROXY } else { ACCESS_DEFAULT_PROXY };
        unsafe {
            let session = WinHttpOpen(agent.as_ptr(), access, std::ptr::null(), std::ptr::null(), 0);
            if session.is_null() {
                return Err("WinHttpOpen failed".to_string());
            }
            let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
            let request = if connect.is_null() {
                WinHttpCloseHandle(session);
                return Err(format!("Failed to connect to {host}:{port}"));
            } else {
                WinHttpOpenRequest(
                    connect,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    // HTTPS requires WINHTTP_FLAG_SECURE; otherwise plain HTTP is sent to port 443.
                    if secure { 0x0080_0000 } else { 0 },
                )
            };
            if request.is_null() {
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                return Err(format!("Failed to open request for {url}"));
            }
            let outcome = (|| -> Result<Vec<u8>, String> {
                if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0)
                    == 0
                {
                    return Err(format!("Failed to send request to {host}:{port}"));
                }
                if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                    return Err(format!("No response from {host}:{port}"));
                }
                let mut status: u32 = 0;
                let mut len = std::mem::size_of::<u32>() as u32;
                if WinHttpQueryHeaders(
                    request,
                    STATUS_CODE,
                    std::ptr::null(),
                    (&mut status as *mut u32).cast(),
                    &mut len,
                    std::ptr::null_mut(),
                ) == 0
                {
                    return Err("Failed to read HTTP status code".to_string());
                }
                if !(200..300).contains(&status) {
                    return Err(format!("Server returned HTTP {status}"));
                }
                let mut body = Vec::new();
                let mut buffer = vec![0u8; 1 << 16];
                loop {
                    let mut read: u32 = 0;
                    if WinHttpReadData(
                        request,
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        &mut read,
                    ) == 0
                    {
                        return Err("Download interrupted".to_string());
                    }
                    if read == 0 {
                        break;
                    }
                    body.extend_from_slice(&buffer[..read as usize]);
                }
                Ok(body)
            })();
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            outcome
        }
    }
}

/// Strip HTTP response headers and reject non-2xx status codes.
fn split_response(response: &[u8]) -> Result<Vec<u8>, String> {
    let at = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Response is missing HTTP headers".to_string())?;
    let head = String::from_utf8_lossy(&response[..at]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "Invalid HTTP status line".to_string())?;
    if !(200..300).contains(&status) {
        return Err(format!("Server returned HTTP {status}"));
    }
    Ok(response[at + 4..].to_vec())
}

/// Swap in a staged `<exe>.new` self-update at startup (no-op in overwrite-only edition).
pub fn apply_pending_self_update() {}

/// Staged executable path used during self-updates: `<exe>.new`.
pub fn staged_name(exe: &Path) -> PathBuf {
    with_suffix(exe, ".new")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);
    PathBuf::from(text)
}

/// `--serve`: serve `dir` as a static HTTP directory until killed.
pub fn serve(dir: &Path, port: u16) -> Result<(), String> {
    let listener = TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("Failed to bind port {port}: {e}"))?;
    println!("Serving {} (port {port})", dir.display());
    println!("Update URL: http://<host IP>:{port}/{MANIFEST}");
    for stream in listener.incoming().flatten() {
        let dir = dir.to_path_buf();
        std::thread::spawn(move || {
            let _ = answer(stream, &dir);
        });
    }
    Ok(())
}

fn answer(mut stream: TcpStream, dir: &Path) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    let mut buffer = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 8192 {
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&buffer[..read]);
    }
    let request = String::from_utf8_lossy(&head);
    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");
    let path = path.split('?').next().unwrap_or("/").trim_start_matches('/');
    let path = if path.is_empty() { MANIFEST } else { path };
    // Only serve files within `dir`: reject any `..` traversal.
    if path.contains("..") {
        return respond(&mut stream, 400, b"bad path");
    }
    let path = decode_path(path);
    let target = dir.join(path.replace('/', std::path::MAIN_SEPARATOR_STR));
    match std::fs::read(&target) {
        Ok(body) => respond(&mut stream, 200, &body),
        Err(_) => respond(&mut stream, 404, b"not found"),
    }
}

fn respond(stream: &mut TcpStream, code: u16, body: &[u8]) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let head = format!(
        "HTTP/1.0 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("bin")).expect("mkdir");
        std::fs::write(dir.path().join("bin/victory.exe"), b"engine").expect("write");
        std::fs::write(dir.path().join("JiangChe GTA VI.exe"), b"launcher").expect("write");
        std::fs::create_dir_all(dir.path().join("engine-home/data/7952987A/saves"))
            .expect("mkdir");
        std::fs::write(dir.path().join("engine-home/data/7952987A/saves/keep"), b"save")
            .expect("write");
        dir
    }

    /// Player data is never included in an update manifest.
    #[test]
    fn player_data_is_never_part_of_an_update() {
        let dir = package();
        let files: Vec<String> = package_files(dir.path()).into_iter().map(|(_, rel)| rel).collect();
        assert!(files.contains(&"bin/victory.exe".to_string()));
        assert!(files.contains(&"JiangChe GTA VI.exe".to_string()));
        assert!(
            !files.iter().any(|f| f.starts_with("engine-home/data")),
            "{files:?}"
        );
    }

    /// Running make_update again copies only changed files.
    #[test]
    fn make_update_copies_only_what_changed() {
        let dir = package();
        let out = tempfile::tempdir().expect("tempdir");
        let manifest = make_update(dir.path(), out.path(), "v1", "initial").expect("make");
        assert_eq!(manifest.version, "v1");
        assert_eq!(manifest.files.len(), 2);
        assert!(out.path().join("bin/victory.exe").is_file());
        assert!(!out.path().join("engine-home/data").exists());

        // Modify one file: only that file should be recopied.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.path().join("bin/victory.exe"), b"engine v2").expect("write");
        let before = std::fs::metadata(out.path().join("JiangChe GTA VI.exe"))
            .and_then(|m| m.modified())
            .expect("mtime");
        make_update(dir.path(), out.path(), "v2", "gamepad fix").expect("make again");
        let after = std::fs::metadata(out.path().join("JiangChe GTA VI.exe"))
            .and_then(|m| m.modified())
            .expect("mtime");
        assert_eq!(before, after, "unchanged file should not be copied again");
        assert_eq!(
            std::fs::read(out.path().join("bin/victory.exe")).expect("read"),
            b"engine v2"
        );
    }

    /// Only missing or hash-mismatched files are treated as stale.
    #[test]
    fn only_files_with_another_hash_are_stale() {
        let dir = package();
        let manifest = make_update(dir.path(), dir.path().join("out").as_path(), "v1", "")
            .expect("make");
        assert!(manifest.stale(dir.path()).is_empty(), "freshly built manifest should have no stale files");

        std::fs::write(dir.path().join("bin/victory.exe"), b"engine v2").expect("write");
        let stale = manifest.stale(dir.path());
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].path, "bin/victory.exe");

        std::fs::remove_file(dir.path().join("JiangChe GTA VI.exe")).expect("remove");
        assert_eq!(manifest.stale(dir.path()).len(), 2, "missing files must be marked stale");
    }

    #[test]
    fn the_url_survives_a_byte_order_mark() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join(URL_FILE),
            "\u{feff}# comment\r\nhttp://h:18080/update.json\r\n",
        )
        .expect("write");
        assert_eq!(
            url_from_dir(dir.path()).as_deref(),
            Some("http://h:18080/update.json"),
            "BOM must not turn a comment line into a URL"
        );
    }

    #[test]
    fn every_line_in_the_file_is_a_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join(URL_FILE),
            "# one per line\r\nhttps://a.example/update.json\r\n\r\nnot-a-url\r\nhttps://b.example/update.json,\r\nhttps://A.example/update.json\r\n",
        )
        .expect("write");
        assert_eq!(
            urls_from_dir(dir.path()),
            vec![
                "https://a.example/update.json".to_string(),
                "https://b.example/update.json".to_string()
            ],
            "comments, blank lines, non-http lines, trailing commas, and case-insensitive duplicates must be handled"
        );
    }

    #[test]
    fn json_form_takes_a_list_too() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join(URL_FILE),
            r#"{"urls":["https://a/1.json","https://b/2.json"]}"#,
        )
        .expect("write");
        assert_eq!(urls_from_dir(dir.path()).len(), 2);
    }

    #[test]
    fn the_local_file_comes_before_the_built_in_sources() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(URL_FILE), "https://mine.example/update.json\n")
            .expect("write");
        let sources = sources_from_dir(dir.path());
        assert_eq!(sources.first().map(String::as_str), Some("https://mine.example/update.json"));
        assert_eq!(sources.len(), 1 + DEFAULT_SOURCES.len());
        // Deduplicate identical URLs.
        let mut all = sources.clone();
        all.extend(sources.iter().cloned());
        let mut seen: Vec<String> = Vec::new();
        for url in all {
            if !seen.iter().any(|s| s.eq_ignore_ascii_case(&url)) {
                seen.push(url);
            }
        }
        assert_eq!(seen.len(), sources.len());
    }

    #[test]
    fn no_sources_at_all_is_an_error_that_says_what_to_do() {
        let error = fetch_first(&[]).expect_err("empty");
        assert!(error.contains(URL_FILE), "{error}");
    }

    #[test]
    fn version_order_follows_the_date_and_letter() {
        assert!(is_newer("2026-11-30w", "2026-11-30v"));
        assert!(is_newer("v2026-12-01a", "2026-11-30z"));
        assert!(!is_newer("2026-11-30v", "2026-11-30v"));
        assert!(!is_newer("", "2026-11-30v"));
        assert!(!is_newer("2026-11-29z", "2026-11-30a"));
        // Equal versions must never count as newer.
        assert!(!is_newer("2026-11-30z", "2026-11-30z"));
        assert!(!is_newer("v2026-11-30Z", "2026-11-30z"), "case and leading v do not affect equality");
        assert!(!is_newer("2026-11-30y", "2026-11-30z"), "older versions do not trigger updates");
        // Single-digit days are zero-padded before comparison.
        assert!(is_newer("2026-12-1a", "2026-11-30z"));
        assert!(!is_newer("2026-12-1a", "2026-12-01a"));
        assert!(is_newer("2026-12-01b", "2026-12-1a"));
    }

    #[test]
    fn the_url_comes_from_a_plain_line_or_json() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(URL_FILE), "http://1.2.3.4:8000/\n").expect("write");
        assert_eq!(
            url_from_dir(dir.path()).as_deref(),
            Some("http://1.2.3.4:8000/")
        );
        std::fs::write(dir.path().join(URL_FILE), r#"{"url":"http://a.b/c"}"#).expect("write");
        assert_eq!(url_from_dir(dir.path()).as_deref(), Some("http://a.b/c"));
        std::fs::write(dir.path().join(URL_FILE), "  \n").expect("write");
        assert!(url_from_dir(dir.path()).is_none());
    }

    #[test]
    fn chinese_names_survive_the_round_trip() {
        let name = "\u{6765}\u{6e90}\u{4e0e}\u{81f4}\u{8c22}.txt";
        let encoded = encode_path(name);
        assert_eq!(encoded, "%E6%9D%A5%E6%BA%90%E4%B8%8E%E8%87%B4%E8%B0%A2.txt");
        assert_eq!(decode_path(&encoded), name);
        // Preserve forward slashes for directory hierarchy.
        assert_eq!(encode_path("bin/x y.dll"), "bin/x%20y.dll");
    }

    #[test]
    fn the_base_is_the_manifest_s_folder() {
        assert_eq!(
            base_of("https://b-125.cos.ap-guangzhou.myqcloud.com/jc/update.json"),
            "https://b-125.cos.ap-guangzhou.myqcloud.com/jc"
        );
        assert_eq!(base_of("http://127.0.0.1:18080/update.json"), "http://127.0.0.1:18080");
        assert_eq!(base_of("http://h:1/a/b/update.json"), "http://h:1/a/b");
        assert_eq!(base_of("http://h:1/update.json/"), "http://h:1");
    }

    #[test]
    fn urls_join_with_one_slash() {
        assert_eq!(join_url("http://h:1/", "/bin/a.exe"), "http://h:1/bin/a.exe");
        assert_eq!(join_url("http://h:1", "bin/a.exe"), "http://h:1/bin/a.exe");
    }

    #[test]
    fn a_non_2xx_answer_is_an_error() {
        let response = b"HTTP/1.0 404 Not Found\r\n\r\nnope".to_vec();
        assert!(split_response(&response).is_err());
        let ok = b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nhi".to_vec();
        assert_eq!(split_response(&ok).expect("ok"), b"hi");
    }

    /// WinHTTP should support HTTPS end-to-end when network access is available.
    #[cfg(windows)]
    #[test]
    fn https_is_fetched_through_the_system_stack() {
        match get("https://ifconfig.me/ip") {
            Ok(body) => assert!(!body.is_empty(), "https response should not be empty"),
            // Offline/blocked environments are not test bugs.
            Err(error) => eprintln!("(skipping https test: {error})"),
        }
    }

    #[test]
    fn urls_are_split_into_host_port_and_path() {
        #[cfg(windows)]
        {
            let (secure, host, port, path) =
                winhttp::parse("https://a.example:8443/x/y?z=1").expect("https");
            assert!(secure);
            assert_eq!((host.as_str(), port, path.as_str()), ("a.example", 8443, "/x/y?z=1"));
            let (secure, host, port, path) = winhttp::parse("http://1.2.3.4/d").expect("http");
            assert!(!secure);
            assert_eq!((host.as_str(), port, path.as_str()), ("1.2.3.4", 80, "/d"));
            let (_, _, port, path) = winhttp::parse("https://h").expect("no path");
            assert_eq!((port, path.as_str()), (443, "/"));
        }
        assert_eq!(join_url("http://h:1/", "/x"), "http://h:1/x");
    }

    /// End-to-end: bind a local port, serve a manifest, and fetch a file back.
    #[test]
    fn the_server_sends_the_manifest_over_a_port() {
        let dir = package();
        let out = dir.path().join("out");
        make_update(dir.path(), &out, "v1", "").expect("make");
        let port = 18471;
        std::thread::spawn(move || {
            let _ = serve(&out, port);
        });
        // Wait briefly for the listener to start.
        for _ in 0..40 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let manifest = fetch(&format!("http://127.0.0.1:{port}/{MANIFEST}")).expect("fetch");
        assert_eq!(manifest.version, "v1");
        assert_eq!(manifest.files.len(), 2);

        // Download to temp dir, verify SHA-256, and move into place.
        let player = tempfile::tempdir().expect("tempdir");
        let entry = manifest
            .files
            .iter()
            .find(|entry| entry.path == "bin/victory.exe")
            .expect("engine in the manifest");
        let target = player.path().join("bin/victory.exe");
        let base = base_of(&format!("http://127.0.0.1:{port}/{MANIFEST}"));
        let written = download_file(&base, entry, &target).expect("download");
        assert_eq!(written, entry.size);
        assert_eq!(std::fs::read(&target).expect("read"), b"engine");

        // Mismatched hash must be rejected before writing to disk.
        let tampered = Entry {
            path: "bin/victory.exe".to_string(),
            size: entry.size,
            sha256: "0".repeat(64),
            url: None,
        };
        assert!(download_file(&base, &tampered, &target).is_err());
    }
}

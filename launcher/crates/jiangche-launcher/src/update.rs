//! 更新：检查、下载、应用补丁；以及给分发者用的「生成补丁包」和「开一个端口」。
//!
//! 设计上刻意简单：**真相是每个文件的 SHA-256**，不是版本号。分发者在自己机器上跑
//! `--make-update <目录>`，启动器会把整个包里除玩家数据以外的文件哈希写进 `update.json`，
//! 并把变过的文件复制过去；然后 `--serve <端口> <目录>` 就能把它们发出去。玩家端拿
//! `update.json` 跟本地比，只下变过的文件，下完校验哈希再落盘。
//!
//! 传输是明文 HTTP：分发者自己开端口，没有证书可配；要 HTTPS 就前面挂一层反代。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// 清单文件名（放在更新目录根上）。
pub const MANIFEST: &str = "update.json";
/// 包里放这个文件，写一行 URL，玩家端就用它检查更新。
pub const URL_FILE: &str = "update.txt";
/// Disabled in the English edition (overwrite upgrades only via installer).
pub const DEFAULT_SOURCES: &[&str] = &[];
/// 玩家数据：永远不更新、不上传、不覆盖。
const NEVER: [&str; 2] = ["engine-home/data", "engine-home/logs"];

/// 一份清单。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// 给人看的版本名（`2026-11-29`）。
    #[serde(default)]
    pub version: String,
    /// 这一版改了什么（可以留空）。
    #[serde(default)]
    pub notes: String,
    /// 公告正文（可以比 `notes` 长；不填就用 `notes`）。
    #[serde(default)]
    pub announcement: String,
    /// 下载页：网盘/夸克这类不能自动下载的地址。有它、`files` 又为空时，
    /// 启动器只弹公告（不再尝试自动更新）。
    #[serde(default)]
    pub url: Option<String>,
    /// 每个文件的路径（相对包根，正斜杠）、大小、SHA-256。
    /// 只做公告时留空数组即可。
    #[serde(default)]
    pub files: Vec<Entry>,
}

impl Manifest {
    /// 公告正文（优先 `announcement`，为空则回退 `notes`）。
    pub fn raw_announcement(&self) -> &str {
        if self.announcement.trim().is_empty() {
            self.notes.trim()
        } else {
            self.announcement.trim()
        }
    }

    /// 如果公告正文里自己写了「下载：https://...」这类行，优先以正文里的新链接为准，
    /// 避免更新公告时忘了改 `url` 字段导致弹窗里出现新旧两个链接、甚至按钮跳去旧网盘。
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

    /// 展示用的公告正文：去掉已提取为底部可点击链接的「下载：https://...」行，
    /// 避免弹窗里重复出现两条下载链接。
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
        || prefix.contains("下载")
        || prefix.contains("网盘")
        || prefix.contains("链接")
        || prefix.contains("地址")
        || prefix.to_ascii_lowercase().contains("download")
        || prefix.to_ascii_lowercase().contains("url");
    if !is_download_label {
        return None;
    }
    let rest = &trimmed[scheme_pos..];
    let url = rest
        .split(|c: char| c.is_whitespace() || matches!(c, '）' | ')' | ']' | '】' | '>' | '》' | '，' | ','))
        .next()
        .unwrap_or("")
        .trim();
    if url.len() > "https://".len() {
        Some(url.to_string())
    } else {
        None
    }
}

/// 清单里的一个文件。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// 可选的单文件独立直链（如 GitHub Release / Cloudflare R2 / OSS）。
    /// 填了就优先从该直链下载，无需与 `update.json` 同源，彻底告别 500 MB 整包重下。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// 清单里的版本比本机新吗：`2026-11-30w` 这类「日期 + 字母」的序号按字符串比就够，
/// 去掉可能的前导 `v`，大小写不敏感。空版本一律不算新。
///
/// **相等就是「不新」**：这一条保证「已经是最新版的人不会再被弹公告」。
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let norm = |text: &str| normalize_version(&text.trim_start_matches(['v', 'V']));
    let (candidate, current) = (norm(candidate), norm(current));
    !candidate.is_empty() && candidate != current && candidate > current
}

/// 把 `2026-12-1a` 补成 `2026-12-01a`：手写版本号时很容易少写一个 0，
/// 而字符串比较里 `2026-12-1a` 会排在 `2026-12-01a` **后面**，会让最新版也收到公告。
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
    /// 相对 `root` 而言需要更新的文件（缺的、或者哈希不一样的）。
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

/// 一个文件的 SHA-256（小写十六进制）。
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

/// 包里（除玩家数据以外）的所有文件，路径用正斜杠，按路径排序。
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

/// 玩家数据（存档、日志）：既不进清单，也不该被覆盖。
pub fn is_player_data(rel: &str) -> bool {
    let rel = rel.replace('\\', "/").to_ascii_lowercase();
    NEVER.iter().any(|never| rel == *never || rel.starts_with(&format!("{never}/")))
}

/// `--make-update`：把 `root` 里的文件哈希写进 `out/update.json`，把**变过的**文件复制到 `out`。
///
/// 同一个输出目录重复跑只会复制改过的文件，所以分发者上传的也只是那一部分。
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

/// 玩家端：取 `update.json`。
pub fn fetch(url: &str) -> Result<Manifest, String> {
    let body = get(url)?;
    let text = String::from_utf8_lossy(&body);
    serde_json::from_str(&text).map_err(|e| format!("update.json 读不懂：{e}"))
}

/// 玩家端：把一个文件下到 `target`（先写 `.part`，校验哈希后才改名），返回字节数。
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
            "{}：大小不对（清单 {}，下到 {}）",
            entry.path,
            entry.size,
            bytes.len()
        ));
    }
    use sha2::{Digest, Sha256};
    let sha = format!("{:x}", Sha256::digest(&bytes));
    if !sha.eq_ignore_ascii_case(&entry.sha256) {
        return Err(format!("{}：校验不过（下载被改过或没下完）", entry.path));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let part = target.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, target).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(bytes.len() as u64)
}

/// 路径里的非 ASCII 与保留字符转成 `%XX`。
///
/// 中文文件名不编码，WinHTTP / COS / nginx 都认不出来——实测 `来源与致谢.txt` 会 404。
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

/// `%XX` 还原成字节（服务端把请求路径变回文件名）。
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

/// 清单地址的「目录」：`https://h/jc/update.json` → `https://h/jc`。
///
/// 下载文件必须用它做基址。以前直接把清单地址当基址，拼出来的
/// `.../update.json/bin/victory.exe` 必然 404——真实更新一跑就露馅。
pub fn base_of(manifest_url: &str) -> String {
    let trimmed = manifest_url.trim().trim_end_matches('/');
    match trimmed.rfind('/') {
        // 只删最后一段；`https://h` 这种没有路径的就原样返回。
        Some(at) if !trimmed[at..].is_empty() && !trimmed.ends_with("://") => trimmed[..at].to_string(),
        _ => trimmed.to_string(),
    }
}

/// `base`（如 `http://host:8000/`）+ 清单里的相对路径。
pub fn join_url(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

/// 从 `<exe 目录>/update.txt` 读出所有更新地址：一行一个（`#` 开头是注释），
/// 也接受 `{"url": "..."}` 和 `{"urls": ["...", "..."]}`。按写字顺序返回，去重。
pub fn urls_from_dir(_dir: &Path) -> Vec<String> {
    Vec::new()
}

/// 收一个地址：只认 http(s)，去掉首尾空白和行尾逗号（从别处粘贴常带），重复的丢掉。
fn push_url(out: &mut Vec<String>, url: &str) {
    let url = url.trim().trim_end_matches(',').trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if !out.iter().any(|seen| seen.eq_ignore_ascii_case(url)) {
        out.push(url.to_string());
    }
}

/// 从 `<exe 目录>/update.txt` 读出第一个更新地址（旧接口，留给只关心一个源的地方）。
pub fn url_from_dir(dir: &Path) -> Option<String> {
    urls_from_dir(dir).into_iter().next()
}

/// 本次要试的源：`update.txt` 里写的排前面（自己填的优先），内置的补在后面，去重。
pub fn sources_from_dir(_dir: &Path) -> Vec<String> {
    Vec::new()
}

/// 逐个试，**第一个能读成清单的就用**。全部失败时把每个源的错误拼起来，
/// 玩家一看就知道「是地址失联，不是启动器坏了」。
pub fn fetch_first(sources: &[String]) -> Result<(Manifest, String), String> {
    if sources.is_empty() {
        return Err(format!("没有更新地址：在软件目录的 {} 里写一行地址", URL_FILE));
    }
    let mut errors = Vec::new();
    for url in sources {
        match fetch(url) {
            Ok(manifest) => return Ok((manifest, url.clone())),
            Err(error) => errors.push(format!("{url} → {error}")),
        }
    }
    Err(format!("所有更新地址都读不到：\n{}", errors.join("\n")))
}

/// 取一个 URL。Windows 上走系统自带的 WinHTTP：http 和 **https** 都行，
/// 也自动跟着系统代理走——玩家在墙内、你在对象存储或隧道上发补丁，都能用。
pub(crate) fn get(url: &str) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        return winhttp::get(url);
    }
    #[allow(unreachable_code)]
    plain_get(url)
}

/// `http://` 的兜底实现（非 Windows 用；Windows 走 `winhttp`）。
fn plain_get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("只支持 http:// 地址：{url}"))?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let connect = if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    let mut stream = TcpStream::connect(&connect).map_err(|e| format!("连不上 {connect}：{e}"))?;
    let path = encode_path(path);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: {authority}\r\nUser-Agent: JiangChe-GTA-VI\r\nAccept: */*\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("请求 {connect} 失败：{e}"))?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|e| format!("读 {connect} 失败：{e}"))?;
    split_response(&response)
}

/// 系统自带的 WinHTTP：TLS、代理、重定向都由它处理。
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
    /// 默认代理（跟着系统的 WinHTTP 配置走）。
    const ACCESS_DEFAULT_PROXY: u32 = 0;
    const ACCESS_NO_PROXY: u32 = 1;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `https://host:port/path?a=b` → `(false, host, port, path)`。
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
        let (secure, host, port, path) = parse(url).ok_or_else(|| format!("地址不对：{url}"))?;
        // `?` 之后是查询串，原样留着；前面的路径要百分号编码。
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
        // SAFETY: 全部是 WinHTTP 的常规调用；句柄都检查过非空，最后统一关掉。
        // 回环地址直连：玩家的系统代理（Clash 之类）默认不代理 127.0.0.1，
        // 走代理反而连不上自己电脑上起的补丁服务。外网仍然用系统代理。
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host.starts_with("127.")
            || host == "::1"
            || host == "[::1]";
        let access = if loopback { ACCESS_NO_PROXY } else { ACCESS_DEFAULT_PROXY };
        unsafe {
            let session = WinHttpOpen(agent.as_ptr(), access, std::ptr::null(), std::ptr::null(), 0);
            if session.is_null() {
                return Err("WinHttpOpen 失败".to_string());
            }
            let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
            let request = if connect.is_null() {
                WinHttpCloseHandle(session);
                return Err(format!("连不上 {host}:{port}"));
            } else {
                WinHttpOpenRequest(
                    connect,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    // https 必须带 WINHTTP_FLAG_SECURE，否则会把明文请求发到 443。
                    if secure { 0x0080_0000 } else { 0 },
                )
            };
            if request.is_null() {
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                return Err(format!("打不开请求 {url}"));
            }
            let outcome = (|| -> Result<Vec<u8>, String> {
                if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0)
                    == 0
                {
                    return Err(format!("发不出去：{host}:{port}"));
                }
                if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                    return Err(format!("没有响应：{host}:{port}"));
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
                    return Err("读不到状态码".to_string());
                }
                if !(200..300).contains(&status) {
                    return Err(format!("服务器回 {status}"));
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
                        return Err("下载中断".to_string());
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

/// 去掉响应头，状态码不是 2xx 就报错。
fn split_response(response: &[u8]) -> Result<Vec<u8>, String> {
    let at = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "服务器回的东西没有 HTTP 头".to_string())?;
    let head = String::from_utf8_lossy(&response[..at]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "看不懂的状态行".to_string())?;
    if !(200..300).contains(&status) {
        return Err(format!("服务器回 {status}"));
    }
    Ok(response[at + 4..].to_vec())
}

/// 上一次更新把新 exe 写成了 `<exe>.new`；启动时换上。
///
/// 不能在更新时直接覆盖：那时启动器自己正跑在这个文件上（Windows 会拒绝写）。改名可以，
/// 所以下一次启动第一件事就是换过来——那一刻它已经不占着了。
pub fn apply_pending_self_update() {}

/// 更新时把新 exe 放哪：`江彻 GTA VI.exe.new`。
pub fn staged_name(exe: &Path) -> PathBuf {
    with_suffix(exe, ".new")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);
    PathBuf::from(text)
}

/// `--serve`：把 `dir` 当静态目录发出去，直到进程被杀。///
/// 一个端口、一个目录，没有别的配置——分发者在自己机器或 VPS 上跑起来，玩家填上地址就行。
pub fn serve(dir: &Path, port: u16) -> Result<(), String> {
    let listener = TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("端口 {port} 打不开：{e}"))?;
    println!("正在提供 {}（端口 {port}）", dir.display());
    println!("更新地址形如：http://<本机 IP>:{port}/{MANIFEST}");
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
    // 只发这个目录里的文件：`..` 一律拒掉。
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
        std::fs::write(dir.path().join("江彻 GTA VI.exe"), b"launcher").expect("write");
        std::fs::create_dir_all(dir.path().join("engine-home/data/7952987A/saves"))
            .expect("mkdir");
        std::fs::write(dir.path().join("engine-home/data/7952987A/saves/keep"), b"save")
            .expect("write");
        dir
    }

    /// 玩家数据永远不进清单，别的东西都要进。
    #[test]
    fn player_data_is_never_part_of_an_update() {
        let dir = package();
        let files: Vec<String> = package_files(dir.path()).into_iter().map(|(_, rel)| rel).collect();
        assert!(files.contains(&"bin/victory.exe".to_string()));
        assert!(files.contains(&"江彻 GTA VI.exe".to_string()));
        assert!(
            !files.iter().any(|f| f.starts_with("engine-home/data")),
            "{files:?}"
        );
    }

    /// 生成一次，清单和文件都在；再生成一次只复制变过的。
    #[test]
    fn make_update_copies_only_what_changed() {
        let dir = package();
        let out = tempfile::tempdir().expect("tempdir");
        let manifest = make_update(dir.path(), out.path(), "v1", "第一版").expect("make");
        assert_eq!(manifest.version, "v1");
        assert_eq!(manifest.files.len(), 2);
        assert!(out.path().join("bin/victory.exe").is_file());
        assert!(!out.path().join("engine-home/data").exists());

        // 改一个文件：第二次只复制它（另一个的时间戳不变）。
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.path().join("bin/victory.exe"), b"engine v2").expect("write");
        let before = std::fs::metadata(out.path().join("江彻 GTA VI.exe"))
            .and_then(|m| m.modified())
            .expect("mtime");
        make_update(dir.path(), out.path(), "v2", "修了手柄").expect("make again");
        let after = std::fs::metadata(out.path().join("江彻 GTA VI.exe"))
            .and_then(|m| m.modified())
            .expect("mtime");
        assert_eq!(before, after, "没变的文件不该再复制一遍");
        assert_eq!(
            std::fs::read(out.path().join("bin/victory.exe")).expect("read"),
            b"engine v2"
        );
    }

    /// 玩家端：只有哈希不一样的文件才算要更新。
    #[test]
    fn only_files_with_another_hash_are_stale() {
        let dir = package();
        let manifest = make_update(dir.path(), dir.path().join("out").as_path(), "v1", "")
            .expect("make");
        assert!(manifest.stale(dir.path()).is_empty(), "刚生成就比对，应该一条都不用更新");

        std::fs::write(dir.path().join("bin/victory.exe"), b"engine v2").expect("write");
        let stale = manifest.stale(dir.path());
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].path, "bin/victory.exe");

        std::fs::remove_file(dir.path().join("江彻 GTA VI.exe")).expect("remove");
        assert_eq!(manifest.stale(dir.path()).len(), 2, "缺的文件也要更新");
    }

    #[test]
    fn the_url_survives_a_byte_order_mark() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join(URL_FILE),
            "\u{feff}# 注释\r\nhttp://h:18080/update.json\r\n",
        )
        .expect("write");
        assert_eq!(
            url_from_dir(dir.path()).as_deref(),
            Some("http://h:18080/update.json"),
            "记事本存的 BOM 不能把注释行变成地址"
        );
    }

    #[test]
    fn every_line_in_the_file_is_a_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join(URL_FILE),
            "# 一行一个\r\nhttps://a.example/update.json\r\n\r\nnot-a-url\r\nhttps://b.example/update.json,\r\nhttps://A.example/update.json\r\n",
        )
        .expect("write");
        assert_eq!(
            urls_from_dir(dir.path()),
            vec![
                "https://a.example/update.json".to_string(),
                "https://b.example/update.json".to_string()
            ],
            "注释、空行、非 http 的行、行尾逗号、大小写重复都要处理"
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
        // 同一个地址不重复出现（内置的与本地写的一样时）。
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
        // 已是最新版（装的就是这个）绝不能算「有新版本」。
        assert!(!is_newer("2026-11-30z", "2026-11-30z"));
        assert!(!is_newer("v2026-11-30Z", "2026-11-30z"), "大小写和 v 前缀不影响相等");
        assert!(!is_newer("2026-11-30y", "2026-11-30z"), "更旧的版本也不弹");
        // 手写少一个 0 的版本号：补规范后按真实先后比，不能让最新版也收到公告。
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
        let name = "来源与致谢.txt";
        let encoded = encode_path(name);
        assert_eq!(encoded, "%E6%9D%A5%E6%BA%90%E4%B8%8E%E8%87%B4%E8%B0%A2.txt");
        assert_eq!(decode_path(&encoded), name);
        // 斜杠要保留，否则目录层次就没了。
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

    /// WinHTTP 要真的能走 https：补丁放在对象存储/隧道上都靠它。
    #[cfg(windows)]
    #[test]
    fn https_is_fetched_through_the_system_stack() {
        match get("https://ifconfig.me/ip") {
            Ok(body) => assert!(!body.is_empty(), "https 应当取到内容"),
            // 没网/被墙：不能算代码错。
            Err(error) => eprintln!("（跳过 https 测试：{error}）"),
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

    /// 端到端：起一个端口，把文件取回来。
    #[test]
    fn the_server_sends_the_manifest_over_a_port() {
        let dir = package();
        let out = dir.path().join("out");
        make_update(dir.path(), &out, "v1", "").expect("make");
        let port = 18471;
        std::thread::spawn(move || {
            let _ = serve(&out, port);
        });
        // 起来要一点时间。
        for _ in 0..40 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let manifest = fetch(&format!("http://127.0.0.1:{port}/{MANIFEST}")).expect("fetch");
        assert_eq!(manifest.version, "v1");
        assert_eq!(manifest.files.len(), 2);

        // 玩家端真正做的事：下到临时目录、校验哈希、落盘。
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

        // 哈希对不上就必须拒绝落盘（防止下到半截/被改过的文件）。
        let tampered = Entry {
            path: "bin/victory.exe".to_string(),
            size: entry.size,
            sha256: "0".repeat(64),
            url: None,
        };
        assert!(download_file(&base, &tampered, &target).is_err());
    }
}

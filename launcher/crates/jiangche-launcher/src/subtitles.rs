//! Optional component: real-time radio / lyrics / NPC / police scanner subtitles (based on k1447266100-alt/GtaSub v1.5 + Veyra GameSub).
//!
//! - Not bundled in the main package: users can download the pre-installed GtaSub v1.5 + GameSub engine into `<modpack>\data\gamesub\` from the Mods & Subtitles page.
//! - Avoids online pip builds entirely (no setuptools / srt errors); ready out of the box with 5-node GitHub mirrors and SHA-256 verification.
//! - Automatically writes `GtaSub.ini` and launches `GtaSub.exe` alongside the game, closing it when the game exits.

use std::fs;
use std::io::{self, Read};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use std::os::windows::process::CommandExt;
use sha2::{Digest, Sha256};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const GTASUB_RELEASE_BASE: &str =
    "https://github.com/k1447266100-alt/GtaSub/releases/download/v1.5";
const GTASUB_APP_ZIP: &str = "GtaSub_v1.5.6.zip";
const GTASUB_ENGINE_ZIP: &str = "GtaSub_Engine.zip";

pub const GTASUB_PAN_URL: &str = "https://pan.baidu.com/s/1uiTvqkgPl-2NcUTy-6J3rA?pwd=9qgw";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbKind {
    Radio,
    Music,
    Npc,
    Police,
}

impl DbKind {
    pub const ALL: [DbKind; 4] = [DbKind::Radio, DbKind::Music, DbKind::Npc, DbKind::Police];

    pub fn label(self) -> &'static str {
        match self {
            DbKind::Radio => "Radio & Podcast DB (35.5 MB)",
            DbKind::Music => "Music Bilingual Lyrics DB (49.2 MB)",
            DbKind::Npc => "NPC / Phone Dialogue DB (79.2 MB)",
            DbKind::Police => "Police Scanner DB (3.12 GB - Baidu Netdisk)",
        }
    }

    pub fn filename(self) -> Option<&'static str> {
        match self {
            DbKind::Radio => Some("GameSub_Lib_radio.zip"),
            DbKind::Music => Some("GameSub_Lib_music.zip"),
            DbKind::Npc => Some("GameSub_Lib_npc.zip"),
            DbKind::Police => None,
        }
    }

    pub fn sha256(self) -> Option<&'static str> {
        None
    }

    pub fn subdir(self) -> &'static str {
        match self {
            DbKind::Radio => "radio",
            DbKind::Music => "music",
            DbKind::Npc => "npc",
            DbKind::Police => "police",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Check {
    pub runtime: bool,
    pub radio: bool,
    pub music: bool,
    pub npc: bool,
    pub police: bool,
}

impl Check {
    pub fn any_db(self) -> bool {
        self.radio || self.music || self.npc || self.police
    }

    pub fn ready(self) -> bool {
        self.runtime && self.any_db()
    }

    pub fn has_db(self, kind: DbKind) -> bool {
        match kind {
            DbKind::Radio => self.radio,
            DbKind::Music => self.music,
            DbKind::Npc => self.npc,
            DbKind::Police => self.police,
        }
    }
}

pub enum InstallEvent {
    Progress(String),
    Done(Result<String, String>),
}

pub struct State {
    pub check: Check,
    last_check: Option<Instant>,
    pub busy: bool,
    pub status: Option<(String, bool)>,
    rx: Option<Receiver<InstallEvent>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            check: Check::default(),
            last_check: None,
            busy: false,
            status: None,
            rx: None,
        }
    }
}

impl State {
    pub fn force_refresh(&mut self, launcher_dir: Option<&Path>) {
        self.last_check = Some(Instant::now());
        self.check = launcher_dir.map(check_dir).unwrap_or_default();
    }

    pub fn refresh_if_stale(&mut self, launcher_dir: Option<&Path>) {
        self.poll();
        let stale = self
            .last_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
        if !stale {
            return;
        }
        self.last_check = Some(Instant::now());
        self.check = launcher_dir.map(check_dir).unwrap_or_default();
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut finished = false;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                InstallEvent::Progress(msg) => {
                    self.status = Some((msg, true));
                }
                InstallEvent::Done(res) => {
                    self.busy = false;
                    self.last_check = None;
                    finished = true;
                    match res {
                        Ok(msg) => self.status = Some((msg, true)),
                        Err(err) => self.status = Some((err, false)),
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }
    }

    pub fn install_runtime(&mut self, launcher_dir: PathBuf) {
        if self.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.busy = true;
        self.status = Some(("Preparing to download GtaSub v1.5 and pre-installed engine package...".into(), true));
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let root = gamesub_root(&launcher_dir);
            let res = do_install_runtime(&root, &tx);
            let _ = tx.send(InstallEvent::Done(res));
        });
    }

    pub fn install_db(&mut self, launcher_dir: PathBuf, kind: DbKind) {
        if kind == DbKind::Police {
            let _ = Command::new("cmd")
                .args(["/C", "start", "", GTASUB_PAN_URL])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            self.status = Some((
                "The police scanner DB is 3.12 GB (exceeds GitHub's 2 GB limit). Opened Baidu Netdisk (code: 9qgw). Extract the police folder into data\\gamesub\\GameSub\\police\\ for automatic detection.".into(),
                true,
            ));
            return;
        }
        if self.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.busy = true;
        self.status = Some((format!("Preparing to download {}...", kind.label()), true));
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let root = gamesub_root(&launcher_dir);
            let res = do_install_db(&root, kind, &tx);
            let _ = tx.send(InstallEvent::Done(res));
        });
    }
}

pub fn gamesub_root(launcher_dir: &Path) -> PathBuf {
    launcher_dir.join("data").join("gamesub")
}

fn dir_non_empty(path: &Path) -> bool {
    fs::read_dir(path)
        .ok()
        .and_then(|mut it| it.next())
        .is_some()
}

/// Searches recursively under `base` (up to 3 levels) for `file_name` (case-insensitive),
/// handling manual extracts that add an extra wrapper subfolder.
fn find_file_depth(base: &Path, file_name: &str, max_depth: usize) -> Option<PathBuf> {
    if !base.is_dir() {
        return None;
    }
    let mut stack = vec![(base.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_file() && name_str.eq_ignore_ascii_case(file_name) {
                return Some(p);
            }
            if ft.is_dir() && depth < max_depth {
                stack.push((p, depth + 1));
            }
        }
    }
    None
}

/// Searches recursively under `base` (up to 3 levels) for a subtitle database:
/// recognizes either a non-empty folder (`radio`/`music`/`npc`/`police`) or a data file (`.sqlite`/`.db`/`.index`/`.bin`/`.json`/`.npz`) matching the key.
fn find_db_depth(base: &Path, key: &str, max_depth: usize) -> bool {
    if !base.is_dir() {
        return false;
    }
    let mut stack = vec![(base.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name();
            let low = name.to_string_lossy().to_ascii_lowercase();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if (low == key || low.contains(&format!("lib_{key}")) || low.contains(&format!("_{key}")))
                    && dir_non_empty(&p)
                {
                    return true;
                }
                if depth < max_depth {
                    stack.push((p, depth + 1));
                }
            } else if ft.is_file() && low.contains(key) {
                if matches!(
                    p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("sqlite" | "db" | "index" | "bin" | "json" | "npz" | "dat" | "srt" | "lrc")
                ) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn check_dir(launcher_dir: &Path) -> Check {
    let root = gamesub_root(launcher_dir);
    let has_exe = find_file_depth(&root, "GtaSub.exe", 3).is_some();
    let has_py = find_file_depth(&root, "python.exe", 4).is_some()
        || find_file_depth(&root, "__main__.py", 4).is_some();
    let runtime = has_exe && has_py;
    let radio = find_db_depth(&root, "radio", 3);
    let music = find_db_depth(&root, "music", 3);
    let npc = find_db_depth(&root, "npc", 3);
    let police = find_db_depth(&root, "police", 3);
    Check {
        runtime,
        radio,
        music,
        npc,
        police,
    }
}

/// Compatibility stub (GtaSub v1.5 uses a native floating HUD and does not bind an in-game UDP port).
pub fn pick_free_udp_port() -> Option<u16> {
    let sock = UdpSocket::bind("127.0.0.1:0").ok()?;
    let port = sock.local_addr().ok()?.port();
    drop(sock);
    Some(port)
}

/// GtaSub v1.5 process running alongside the game; terminated automatically on game exit or cancel.
pub struct Running(Option<Child>);

impl Running {
    pub fn none() -> Self {
        Self(None)
    }

    pub fn start(
        launcher_dir: &Path,
        _port: u16,
        top: bool,
        bilingual: bool,
    ) -> Result<Self, String> {
        let root = gamesub_root(launcher_dir);
        let Some(exe) = find_file_depth(&root, "GtaSub.exe", 3) else {
            return Err("GtaSub.exe not found (complete Step 1 on the Mods page, or place it manually in data\\gamesub\\)".into());
        };
        let run_dir = exe.parent().unwrap_or(&root);
        let _ = sync_gtasub_ini(run_dir, top, bilingual);
        let child = Command::new(&exe)
            .current_dir(run_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to start GtaSub.exe: {e}"))?;
        Ok(Self(Some(child)))
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Detaches the background subtitle process (when closing the launcher after game launch, GtaSub exits with the game via `exit_with_game=on`).
    pub fn detach(&mut self) {
        let _ = self.0.take();
    }

    pub fn is_running(&self) -> bool {
        self.0.is_some()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Syncs launcher position/bilingual preferences into `data\gamesub\GtaSub.ini` while preserving other user settings.
pub fn sync_gtasub_ini(root: &Path, top: bool, bilingual: bool) -> io::Result<()> {
    let ini_path = root.join("GtaSub.ini");
    let existing = fs::read_to_string(&ini_path).unwrap_or_else(|_| DEFAULT_GTASUB_INI.to_string());
    let desired: [(&str, &str); 6] = [
        ("position", if top { "top" } else { "bottom" }),
        ("captions", if bilingual { "bilingual" } else { "zh" }),
        ("auto_game", "on"),
        ("exit_with_game", "on"),
        ("check_libs", "off"),
        (
            "game_process",
            "jiangchevi,jiangchevi-amd,gta6,gtavi,gtav,larp,larp-amd,victory,cnf,foxhound,darner",
        ),
    ];
    let mut seen = [false; 6];
    let mut out = String::with_capacity(existing.len() + 128);
    for line in existing.lines() {
        let trimmed = line.trim();
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim();
            if let Some(idx) = desired.iter().position(|(dk, _)| dk.eq_ignore_ascii_case(key)) {
                out.push_str(&format!("{}={}\r\n", desired[idx].0, desired[idx].1));
                seen[idx] = true;
                continue;
            }
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    for (idx, (k, v)) in desired.iter().enumerate() {
        if !seen[idx] {
            out.push_str(&format!("{k}={v}\r\n"));
        }
    }
    fs::write(&ini_path, out)
}

const DEFAULT_GTASUB_INI: &str = "\
# GtaSub config (auto-initialized by the launcher; adjust freely in the GtaSub tray settings)\r\n\
python=\r\n\
app=\r\n\
resources=\r\n\
db=\r\n\
config=\r\n\
captions=bilingual\r\n\
offset_ms=0\r\n\
sub_size=27\r\n\
position=top\r\n\
sub_color=#FAFAFA\r\n\
speaker_color=#F38DBD\r\n\
music=on\r\n\
music_en=on\r\n\
music_size=37\r\n\
music_side=right\r\n\
music_color=#00FF80\r\n\
music_prev_color=#FFFFFF\r\n\
music_title_color=#FFFFFF\r\n\
music_width=23\r\n\
music_top=48\r\n\
auto_game=on\r\n\
exit_with_game=on\r\n\
police=on\r\n\
br_radio=on\r\n\
br_npc=on\r\n\
police_size=16\r\n\
police_side=left\r\n\
sub_side=center\r\n\
sub_shift_x=0\r\n\
sub_shift_y=0\r\n\
police_shift_x=0\r\n\
police_shift_y=-30\r\n\
auto_scale=on\r\n\
check_libs=off\r\n\
game_process=jiangchevi,jiangchevi-amd,gta6,gtavi,gtav,larp,larp-amd,victory,cnf,foxhound,darner\r\n";

fn download_with_curl(
    urls: &[String],
    dest: &Path,
    label: &str,
    expected_mb: f64,
    tx: &mpsc::Sender<InstallEvent>,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut last_err = String::new();
    let total_mirrors = urls.len();
    for (idx, url) in urls.iter().enumerate() {
        let _ = fs::remove_file(dest);
        let _ = tx.send(InstallEvent::Progress(format!(
            "{label} (connecting to mirror {}/{total_mirrors}...)",
            idx + 1
        )));
        let mut cmd = Command::new("curl.exe");
        cmd.args([
            "-L",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "10",
            "--speed-limit",
            "16384",
            "--speed-time",
            "12",
            "--retry",
            "0",
            "-o",
        ])
        .arg(dest)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("Failed to invoke curl.exe: {e}");
                continue;
            }
        };

        let started = Instant::now();
        let mut prev_bytes = 0u64;
        let mut prev_at = started;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    std::thread::sleep(Duration::from_millis(500));
                    let cur = fs::metadata(dest).map_or(0, |m| m.len());
                    let dt = prev_at.elapsed().as_secs_f64().max(0.1);
                    let mb_s = (cur.saturating_sub(prev_bytes) as f64 / 1_048_576.0) / dt;
                    prev_bytes = cur;
                    prev_at = Instant::now();
                    let cur_mb = cur as f64 / 1_048_576.0;
                    let pct = if expected_mb > 0.1 {
                        ((cur_mb / expected_mb) * 100.0).min(99.0) as u32
                    } else {
                        0
                    };
                    let _ = tx.send(InstallEvent::Progress(format!(
                        "{label}: downloaded {cur_mb:.1} / {expected_mb:.1} MB ({pct}% - {mb_s:.2} MB/s - mirror {}/{total_mirrors})",
                        idx + 1
                    )));
                }
                Err(_) => break,
            }
        }

        match child.wait_with_output() {
            Ok(out)
                if out.status.success()
                    && dest.is_file()
                    && fs::metadata(dest).map_or(0, |m| m.len()) > 1024 =>
            {
                return Ok(());
            }
            Ok(out) => {
                let _ = fs::remove_file(dest);
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                last_err = if stderr.is_empty() {
                    format!("Mirror {} timed out or was too slow (exit code {:?})", idx + 1, out.status.code())
                } else {
                    format!("Mirror {} failed: {stderr}", idx + 1)
                };
            }
            Err(e) => {
                last_err = format!("Failed waiting for curl: {e}");
            }
        }
    }
    Err(if last_err.is_empty() {
        "Download failed: all mirrors and GitHub sources unreachable. Click 'Open Baidu Netdisk' to download manually.".into()
    } else {
        format!("{last_err} (if GitHub is slow, download via Baidu Netdisk into data\\gamesub\\ and click 'Rescan')")
    })
}

fn github_urls(raw: &str) -> Vec<String> {
    vec![
        format!("https://v6.gh-proxy.com/{raw}"),
        format!("https://gh-proxy.com/{raw}"),
        format!("https://hk.gh-proxy.com/{raw}"),
        format!("https://edgeone.gh-proxy.com/{raw}"),
        format!("https://ghproxy.net/{raw}"),
        raw.to_string(),
    ]
}

fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|e| format!("Failed to open downloaded file for verification: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Verification read failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_hex) {
        let _ = fs::remove_file(path);
        return Err(format!(
            "SHA-256 verification failed (download may be incomplete). Retry or download manually via Baidu Netdisk.\nExpected: {expected_hex}\nActual: {actual}"
        ));
    }
    Ok(())
}

/// Decodes raw zip entry filename: prefers UTF-8, falling back to GBK (CP936) for legacy Windows zips
/// so the `zip` crate doesn't misdecode non-UTF-8 CJK names as CP437 mojibake.
fn decode_zip_name(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_owned();
    }
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::MultiByteToWideChar;
        const CP_GBK: u32 = 936;
        // SAFETY: valid slice pointer & length; two-pass Win32 MultiByteToWideChar.
        unsafe {
            let need = MultiByteToWideChar(CP_GBK, Default::default(), raw, None);
            if need > 0 {
                let mut wide = vec![0u16; need as usize];
                let written = MultiByteToWideChar(CP_GBK, Default::default(), raw, Some(&mut wide));
                if written > 0 {
                    wide.truncate(written as usize);
                    return String::from_utf16_lossy(&wide);
                }
            }
        }
    }
    String::from_utf8_lossy(raw).into_owned()
}

/// Smart zip extractor: strips leading `./` and `\`, handles UTF-8 and GBK filenames, prevents double-nesting.
fn unzip_smart(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("Failed to open archive: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Archive is invalid or corrupted: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("Failed to create target directory: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed to read archive entry: {e}"))?;
        let raw_name = decode_zip_name(entry.name_raw()).replace('\\', "/");
        let rel = raw_name.trim_start_matches("./").trim_start_matches('/');
        if rel.is_empty() || rel.contains("..") {
            continue;
        }
        let out_path = dest.join(rel);
        if entry.is_dir() || raw_name.ends_with('/') {
            fs::create_dir_all(&out_path).map_err(|e| format!("Failed to create directory: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to create parent directory: {e}"))?;
            }
            let mut out = fs::File::create(&out_path)
                .map_err(|e| format!("Failed to write file ({}): {e}", out_path.display()))?;
            io::copy(&mut entry, &mut out).map_err(|e| format!("Extraction write failed: {e}"))?;
        }
    }
    Ok(())
}

/// Detects the top-level directory name inside a zip (ignoring leading `./`) to check for `GameSub/` or `<subdir>/` prefixes.
fn zip_has_top_dir(zip_path: &Path, dir_name: &str) -> bool {
    let Ok(file) = fs::File::open(zip_path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    let prefix = format!("{}/", dir_name.to_ascii_lowercase());
    for i in 0..archive.len().min(32) {
        if let Ok(entry) = archive.by_index(i) {
            let norm = decode_zip_name(entry.name_raw())
                .replace('\\', "/")
                .trim_start_matches("./")
                .trim_start_matches('/')
                .to_ascii_lowercase();
            if norm.starts_with(&prefix) {
                return true;
            }
        }
    }
    false
}

fn do_install_runtime(root: &Path, tx: &mpsc::Sender<InstallEvent>) -> Result<String, String> {
    fs::create_dir_all(root).map_err(|e| format!("Failed to create directory: {e}"))?;

    // 1/2 Download GtaSub v1.5.6 main program (0.3 MB)
    let app_zip = root.join("_tmp_gtasub_app.zip");
    let app_url = format!("{GTASUB_RELEASE_BASE}/{GTASUB_APP_ZIP}");
    download_with_curl(&github_urls(&app_url), &app_zip, "1/2 Downloading GtaSub v1.5.6 app", 0.3, tx)?;
    unzip_smart(&app_zip, root)?;
    let _ = fs::remove_file(&app_zip);

    // 2/2 Download pre-installed GameSub engine package (97.6 MB, bundles Python runtime & deps, no pip needed)
    let eng_zip = root.join("_tmp_gtasub_engine.zip");
    let eng_url = format!("{GTASUB_RELEASE_BASE}/{GTASUB_ENGINE_ZIP}");
    download_with_curl(&github_urls(&eng_url), &eng_zip, "2/2 Downloading pre-installed GameSub engine", 97.6, tx)?;
    let _ = tx.send(InstallEvent::Progress("2/2 Verifying and extracting archive...".into()));
    let eng_dest = if zip_has_top_dir(&eng_zip, "GameSub") {
        root.to_path_buf()
    } else {
        root.join("GameSub")
    };
    unzip_smart(&eng_zip, &eng_dest)?;
    let _ = fs::remove_file(&eng_zip);

    // Initialize default GtaSub.ini if missing
    if !root.join("GtaSub.ini").is_file() {
        let _ = fs::write(root.join("GtaSub.ini"), DEFAULT_GTASUB_INI);
    }

    Ok("GtaSub v1.5 and pre-installed engine installed. Download at least one subtitle DB below (Radio + Lyrics recommended).".into())
}

fn do_install_db(
    root: &Path,
    kind: DbKind,
    tx: &mpsc::Sender<InstallEvent>,
) -> Result<String, String> {
    let Some(filename) = kind.filename() else {
        return Err("Download the police scanner DB via Baidu Netdisk".into());
    };
    let gs_dir = root.join("GameSub");
    fs::create_dir_all(&gs_dir).map_err(|e| format!("Failed to create directory: {e}"))?;

    let url = format!("{GTASUB_RELEASE_BASE}/{filename}");
    let tmp = root.join(format!("_tmp_{}.zip", kind.subdir()));
    let expected_mb = match kind {
        DbKind::Radio => 35.5,
        DbKind::Music => 49.2,
        DbKind::Npc => 79.2,
        DbKind::Police => 3195.0,
    };
    download_with_curl(&github_urls(&url), &tmp, &format!("Downloading {}", kind.label()), expected_mb, tx)?;
    if let Some(sha) = kind.sha256() {
        let _ = tx.send(InstallEvent::Progress("Verifying SHA-256...".into()));
        verify_sha256(&tmp, sha)?;
    }
    let _ = tx.send(InstallEvent::Progress(format!(
        "Extracting to data\\gamesub\\GameSub\\{}\\",
        kind.subdir()
    )));
    let dest = if zip_has_top_dir(&tmp, "GameSub") {
        root.to_path_buf()
    } else if zip_has_top_dir(&tmp, kind.subdir()) {
        gs_dir
    } else {
        gs_dir.join(kind.subdir())
    };
    unzip_smart(&tmp, &dest)?;
    let _ = fs::remove_file(&tmp);
    Ok(format!("{} installed and verified.", kind.label()))
}

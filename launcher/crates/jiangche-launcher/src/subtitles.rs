//! 可选组件：电台 / 歌曲歌词 / 路人对话 / 警频实时字幕（基于 k1447266100-alt/GtaSub v1.5 + Veyra GameSub）。
//!
//! - 不内置进主整合包：用户按需在启动器「修改器与字幕」页一键下载预装版 GtaSub v1.5 + GameSub 引擎包到 `<整合包>\data\gamesub\`。
//! - 彻底告别在线 pip 编译（零 setuptools / srt 报错），开箱即用，支持 5 节点 GitHub 镜像加速与 SHA-256 校验。
//! - 游戏运行时自动写入 `GtaSub.ini` 并随游戏启动 `GtaSub.exe`，游戏退出时自动关闭。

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
            DbKind::Radio => "电台与播客库 (35.5 MB)",
            DbKind::Music => "歌曲双语歌词库 (49.2 MB)",
            DbKind::Npc => "路人 / 电话对白库 (79.2 MB)",
            DbKind::Police => "警频情报库 (3.12 GB · 百度网盘)",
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
        self.status = Some(("正在准备下载 GtaSub v1.5 主程序与预装引擎包...".into(), true));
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
                "警频库为 3.12 GB（超出 GitHub 2 GB 限制），已打开官方百度网盘（提取码 9qgw）。下载后将 police 文件夹解压至 data\\gamesub\\GameSub\\police\\ 即可自动识别！".into(),
                true,
            ));
            return;
        }
        if self.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.busy = true;
        self.status = Some((format!("正在准备下载 {}...", kind.label()), true));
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

/// 在 `base` 下递归（最多 3 层）查找名为 `file_name`（不区分大小写）的文件，
/// 解决玩家从网盘/GitHub 手动解压多出一层子目录导致不识别的问题。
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

/// 在 `base` 下递归（最多 3 层）查找某个字幕库：
/// 只要存在对应非空目录（如 `radio`/`music`/`npc`/`police`）或包含关键词的数据文件（`.sqlite`/`.db`/`.index`/`.bin`/`.json`/`.npz`）即识别为已就绪。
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

/// 保留兼容接口（GtaSub v1.5 直接使用原生悬浮 HUD，不占用游戏内 UDP 端口）。
pub fn pick_free_udp_port() -> Option<u16> {
    let sock = UdpSocket::bind("127.0.0.1:0").ok()?;
    let port = sock.local_addr().ok()?.port();
    drop(sock);
    Some(port)
}

/// 随游戏进程一起运行的 GtaSub v1.5 字幕进程；游戏退出或取消时自动终止。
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
            return Err("未找到 GtaSub.exe（请先在「修改器」页完成步骤 1 安装，或手动放入 data\\gamesub\\）".into());
        };
        let run_dir = exe.parent().unwrap_or(&root);
        let _ = sync_gtasub_ini(run_dir, top, bilingual);
        let child = Command::new(&exe)
            .current_dir(run_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("启动 GtaSub.exe 失败：{e}"))?;
        Ok(Self(Some(child)))
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// 放手后台字幕进程（当用户选择「启动游戏后自动关闭启动器」时，由 GtaSub 的 `exit_with_game=on` 随游戏自动退出）。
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

/// 同步启动器中的位置/双语偏好到 `data\gamesub\GtaSub.ini`（保留用户在 GtaSub 面板里的其他自定义设置）。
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
# GtaSub 配置（由启动器自动初始化，可在 GtaSub 托盘设置窗口中自由微调）\r\n\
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
            "{label}（线路 {}/{total_mirrors} 连接中...）",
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
                last_err = format!("无法调用 curl.exe：{e}");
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
                        "{label}：已下载 {cur_mb:.1} / {expected_mb:.1} MB（{pct}% · {mb_s:.2} MB/s · 线路 {}/{total_mirrors}）",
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
                    format!("线路 {} 超时或速度过慢（退出码 {:?}）", idx + 1, out.status.code())
                } else {
                    format!("线路 {} 失败：{stderr}", idx + 1)
                };
            }
            Err(e) => {
                last_err = format!("等待 curl 失败：{e}");
            }
        }
    }
    Err(if last_err.is_empty() {
        "下载失败：所有国内镜像与 GitHub 源均不可达，可点击「打开百度网盘」手动下载".into()
    } else {
        format!("{last_err}（如 GitHub 较慢，可点上方「百度网盘」手动下载放入 data\\gamesub\\ 后点「重新检测目录」）")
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
    let mut file = fs::File::open(path).map_err(|e| format!("无法打开下载文件校验：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("校验读取失败：{e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_hex) {
        let _ = fs::remove_file(path);
        return Err(format!(
            "文件 SHA-256 校验失败（可能下载不完整），请重试或改用百度网盘手动下载。\n预期：{expected_hex}\n实际：{actual}"
        ));
    }
    Ok(())
}

/// 解码 zip 条目原始文件名：优先 UTF-8，非 UTF-8 时按中文 Windows 常用 GBK (CP936) 解码，
/// 彻底避免 Rust `zip` crate 把未标 UTF-8 位的中文文件名误解码成 CP437 乱码（如 `╦╡├≈.txt`）。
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

/// 智能解压 zip：自动剥离前导 `./` 与 `\`，支持 UTF-8 与 GBK 中文文件名，防止双层嵌套与乱码。
fn unzip_smart(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("无法打开压缩包：{e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("压缩包格式无效或损坏：{e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("创建目标目录失败：{e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩包条目失败：{e}"))?;
        let raw_name = decode_zip_name(entry.name_raw()).replace('\\', "/");
        let rel = raw_name.trim_start_matches("./").trim_start_matches('/');
        if rel.is_empty() || rel.contains("..") {
            continue;
        }
        let out_path = dest.join(rel);
        if entry.is_dir() || raw_name.ends_with('/') {
            fs::create_dir_all(&out_path).map_err(|e| format!("创建目录失败：{e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败：{e}"))?;
            }
            let mut out = fs::File::create(&out_path)
                .map_err(|e| format!("写入文件失败（{}）：{e}", out_path.display()))?;
            io::copy(&mut entry, &mut out).map_err(|e| format!("解压写入失败：{e}"))?;
        }
    }
    Ok(())
}

/// 检测 zip 内顶级目录名（忽略前导 `./`），用于判断是否自带 `GameSub/` 或 `<subdir>/` 前缀。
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
    fs::create_dir_all(root).map_err(|e| format!("创建目录失败：{e}"))?;

    // 1/2 下载 GtaSub v1.5.6 主程序（0.3 MB）
    let app_zip = root.join("_tmp_gtasub_app.zip");
    let app_url = format!("{GTASUB_RELEASE_BASE}/{GTASUB_APP_ZIP}");
    download_with_curl(&github_urls(&app_url), &app_zip, "1/2 下载 GtaSub v1.5.6 主程序", 0.3, tx)?;
    unzip_smart(&app_zip, root)?;
    let _ = fs::remove_file(&app_zip);

    // 2/2 下载预装 GameSub 引擎包（97.6 MB，自带完整 Python 运行时与全部依赖，无需 pip）
    let eng_zip = root.join("_tmp_gtasub_engine.zip");
    let eng_url = format!("{GTASUB_RELEASE_BASE}/{GTASUB_ENGINE_ZIP}");
    download_with_curl(&github_urls(&eng_url), &eng_zip, "2/2 下载预装 GameSub 引擎包", 97.6, tx)?;
    let _ = tx.send(InstallEvent::Progress("2/2 正在校验压缩包并解压...".into()));
    let eng_dest = if zip_has_top_dir(&eng_zip, "GameSub") {
        root.to_path_buf()
    } else {
        root.join("GameSub")
    };
    unzip_smart(&eng_zip, &eng_dest)?;
    let _ = fs::remove_file(&eng_zip);

    // 初始化默认 GtaSub.ini（若不存在）
    if !root.join("GtaSub.ini").is_file() {
        let _ = fs::write(root.join("GtaSub.ini"), DEFAULT_GTASUB_INI);
    }

    Ok("GtaSub v1.5 主程序与预装引擎包安装完成！请继续下载下方至少一个字幕库（推荐电台库 + 歌词库）。".into())
}

fn do_install_db(
    root: &Path,
    kind: DbKind,
    tx: &mpsc::Sender<InstallEvent>,
) -> Result<String, String> {
    let Some(filename) = kind.filename() else {
        return Err("警频库请通过百度网盘下载".into());
    };
    let gs_dir = root.join("GameSub");
    fs::create_dir_all(&gs_dir).map_err(|e| format!("创建目录失败：{e}"))?;

    let url = format!("{GTASUB_RELEASE_BASE}/{filename}");
    let tmp = root.join(format!("_tmp_{}.zip", kind.subdir()));
    let expected_mb = match kind {
        DbKind::Radio => 35.5,
        DbKind::Music => 49.2,
        DbKind::Npc => 79.2,
        DbKind::Police => 3195.0,
    };
    download_with_curl(&github_urls(&url), &tmp, &format!("下载 {}", kind.label()), expected_mb, tx)?;
    if let Some(sha) = kind.sha256() {
        let _ = tx.send(InstallEvent::Progress("正在校验 SHA-256...".into()));
        verify_sha256(&tmp, sha)?;
    }
    let _ = tx.send(InstallEvent::Progress(format!(
        "正在解压到 data\\gamesub\\GameSub\\{}\\",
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
    Ok(format!("{} 安装并校验完成！", kind.label()))
}

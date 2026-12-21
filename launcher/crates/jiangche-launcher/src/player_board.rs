//! Player playtime tracking, custom avatar/nickname, and Cloudflare Workers + D1 global leaderboard client.
//!
//! - Account credentials and total playtime are stored in `Documents\JiangChe GTA VI\data\player_profile.json`,
//!   completely decoupled from the modpack folder so deleting old builds never loses playtime or rank.
//! - Real playtime is only accumulated while `JiangCheVI.exe` is actually running; reported asynchronously every 5 minutes and on exit.
//! - Avatars are center-cropped and compressed to `64x64` JPEG (~2-4 KB) and sent as Base64 without needing external image hosting.

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Default Cloudflare Workers + D1 leaderboard backend URL (can be overridden via `api_base` in `player_profile.json`).
pub const DEFAULT_API_BASE: &str = "https://jiangche-leaderboard.jiangche-gtavi.workers.dev";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerProfile {
    pub player_id: String,
    pub token: String,
    pub nickname: String,
    pub avatar_b64: String,
    pub total_seconds: u64,
    pub pending_seconds: u64,
    pub api_base: String,
}

impl Default for PlayerProfile {
    fn default() -> Self {
        let seed = format!(
            "{:?}-{}-{}",
            SystemTime::now().duration_since(UNIX_EPOCH),
            std::process::id(),
            std::env::var("COMPUTERNAME").unwrap_or_default()
        );
        let h1 = sha256_hex(&format!("pid:{seed}"));
        let h2 = sha256_hex(&format!("tok:{seed}:{h1}"));
        Self {
            player_id: h1[..32].to_string(),
            token: h2[..48].to_string(),
            nickname: format!("Player_{}", &h1[..4].to_uppercase()),
            avatar_b64: String::new(),
            total_seconds: 0,
            pending_seconds: 0,
            api_base: String::new(),
        }
    }
}

impl PlayerProfile {
    pub fn effective_api_base(&self) -> &str {
        let custom = self.api_base.trim().trim_end_matches('/');
        if custom.starts_with("http://") || custom.starts_with("https://") {
            custom
        } else {
            DEFAULT_API_BASE
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LeaderboardRow {
    pub rank: u32,
    pub player_id: String,
    pub nickname: String,
    #[serde(default)]
    pub avatar_b64: String,
    #[serde(default)]
    pub gpu_name: String,
    #[serde(default)]
    pub total_seconds: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct PlayerBoardSnapshot {
    pub players: Vec<LeaderboardRow>,
    pub fetched_at: u64,
}

#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub total_seconds: u64,
    pub rank: u32,
    pub synced_delta: u64,
}

pub struct PlayerBoardState {
    pub profile: PlayerProfile,
    pub nickname_draft: String,
    pub snapshot: Option<PlayerBoardSnapshot>,
    pub my_rank: Option<u32>,
    pub error: Option<String>,
    pub status_msg: Option<String>,
    pub tab_playtime: bool,
    board_rx: Option<Receiver<Result<PlayerBoardSnapshot, String>>>,
    sync_rx: Option<Receiver<Result<SyncOutcome, String>>>,
    avatar_rx: Option<Receiver<Result<String, String>>>,
    textures: HashMap<String, Option<TextureHandle>>,
    game_active_since: Option<Instant>,
    last_tick_at: Option<Instant>,
    unsaved_secs: u64,
    last_heartbeat_at: Option<Instant>,
}

impl PlayerBoardState {
    pub fn load() -> Self {
        let profile = load_profile_from_disk();
        let nickname_draft = profile.nickname.clone();
        Self {
            profile,
            nickname_draft,
            snapshot: None,
            my_rank: None,
            error: None,
            status_msg: None,
            tab_playtime: true,
            board_rx: None,
            sync_rx: None,
            avatar_rx: None,
            textures: HashMap::new(),
            game_active_since: None,
            last_tick_at: None,
            unsaved_secs: 0,
            last_heartbeat_at: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.board_rx.is_some()
    }

    pub fn is_syncing(&self) -> bool {
        self.sync_rx.is_some()
    }

    /// Called per frame/interval: tracks actual game runtime, persists every 60s, sends heartbeat every 5m, and flushes on exit.
    pub fn tick_playtime(&mut self, game_running: bool, gpu_name: &str) {
        let now = Instant::now();
        if game_running {
            if self.game_active_since.is_none() {
                self.game_active_since = Some(now);
                self.last_tick_at = Some(now);
                self.last_heartbeat_at = Some(now);
            } else if let Some(prev) = self.last_tick_at {
                let dt = now.saturating_duration_since(prev).as_secs();
                if dt >= 1 {
                    let add = dt.min(120);
                    self.profile.total_seconds = self.profile.total_seconds.saturating_add(add);
                    self.profile.pending_seconds = self.profile.pending_seconds.saturating_add(add);
                    self.unsaved_secs += add;
                    self.last_tick_at = Some(now);
                }
            }
            if self.unsaved_secs >= 60 {
                save_profile_to_disk(&self.profile);
                self.unsaved_secs = 0;
            }
            if self
                .last_heartbeat_at
                .is_some_and(|t| now.saturating_duration_since(t).as_secs() >= 300)
                && self.profile.pending_seconds > 0
                && self.sync_rx.is_none()
            {
                self.last_heartbeat_at = Some(now);
                self.trigger_heartbeat(gpu_name);
            }
        } else if self.game_active_since.is_some() {
            // Game just exited: flush final playtime segment and report
            if let Some(prev) = self.last_tick_at {
                let dt = now.saturating_duration_since(prev).as_secs().min(120);
                if dt > 0 {
                    self.profile.total_seconds = self.profile.total_seconds.saturating_add(dt);
                    self.profile.pending_seconds = self.profile.pending_seconds.saturating_add(dt);
                }
            }
            self.game_active_since = None;
            self.last_tick_at = None;
            self.unsaved_secs = 0;
            save_profile_to_disk(&self.profile);
            if self.profile.pending_seconds > 0 {
                self.trigger_heartbeat(gpu_name);
            }
        }
    }

    pub fn poll(&mut self, gpu_name: &str) -> Option<String> {
        let mut toast = None;
        if let Some(rx) = &self.board_rx {
            if let Ok(res) = rx.try_recv() {
                self.board_rx = None;
                match res {
                    Ok(snap) => {
                        if let Some(me) = snap
                            .players
                            .iter()
                            .find(|p| p.player_id == self.profile.player_id)
                        {
                            self.my_rank = Some(me.rank);
                            if me.total_seconds > self.profile.total_seconds {
                                self.profile.total_seconds = me.total_seconds;
                                save_profile_to_disk(&self.profile);
                            }
                        }
                        self.snapshot = Some(snap);
                        self.error = None;
                    }
                    Err(err) => {
                        self.error = Some(err);
                    }
                }
            }
        }
        if let Some(rx) = &self.sync_rx {
            if let Ok(res) = rx.try_recv() {
                self.sync_rx = None;
                match res {
                    Ok(out) => {
                        self.profile.pending_seconds = self
                            .profile
                            .pending_seconds
                            .saturating_sub(out.synced_delta);
                        if out.total_seconds > self.profile.total_seconds {
                            self.profile.total_seconds = out.total_seconds;
                        }
                        self.my_rank = Some(out.rank);
                        save_profile_to_disk(&self.profile);
                        self.error = None;
                        self.status_msg = Some(format!("Synced to global leaderboard (rank #{})", out.rank));
                        self.refresh_board();
                    }
                    Err(err) => {
                        self.error = Some(err);
                    }
                }
            }
        }
        if let Some(rx) = &self.avatar_rx {
            if let Ok(res) = rx.try_recv() {
                self.avatar_rx = None;
                match res {
                    Ok(b64) => {
                        self.profile.avatar_b64 = b64;
                        self.textures.remove(&self.profile.player_id);
                        save_profile_to_disk(&self.profile);
                        self.trigger_profile_sync(gpu_name);
                        toast = Some("Custom avatar updated and syncing to leaderboard.".to_string());
                    }
                    Err(err) => {
                        if !err.is_empty() {
                            toast = Some(err);
                        }
                    }
                }
            }
        }
        toast
    }

    pub fn refresh_board(&mut self) {
        if self.board_rx.is_some() {
            return;
        }
        let base = self.profile.effective_api_base().to_string();
        let (tx, rx) = mpsc::channel();
        self.board_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(fetch_leaderboard_blocking(&base));
        });
    }

    pub fn save_nickname_and_sync(&mut self, gpu_name: &str) {
        let trimmed: String = self
            .nickname_draft
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .chars()
            .take(24)
            .collect();
        if trimmed.is_empty() {
            self.error = Some("Nickname cannot be empty.".to_string());
            return;
        }
        self.profile.nickname = trimmed.clone();
        self.nickname_draft = trimmed;
        save_profile_to_disk(&self.profile);
        self.trigger_profile_sync(gpu_name);
    }

    pub fn pick_avatar_async(&mut self) {
        if self.avatar_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.avatar_rx = Some(rx);
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Select custom avatar image (PNG / JPG)")
                .add_filter("Image Files", &["png", "jpg", "jpeg"])
                .pick_file();
            let res = match picked {
                Some(path) => encode_avatar_file(&path),
                None => Err(String::new()),
            };
            let _ = tx.send(res);
        });
    }

    pub fn trigger_profile_sync(&mut self, gpu_name: &str) {
        if self.sync_rx.is_some() {
            return;
        }
        let profile = self.profile.clone();
        let gpu = gpu_name.chars().take(48).collect::<String>();
        let (tx, rx) = mpsc::channel();
        self.sync_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(post_profile_or_heartbeat(&profile, 0, &gpu));
        });
    }

    pub fn trigger_heartbeat(&mut self, gpu_name: &str) {
        if self.sync_rx.is_some() || self.profile.pending_seconds == 0 {
            return;
        }
        let delta = self.profile.pending_seconds.min(600);
        let profile = self.profile.clone();
        let gpu = gpu_name.chars().take(48).collect::<String>();
        let (tx, rx) = mpsc::channel();
        self.sync_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(post_profile_or_heartbeat(&profile, delta, &gpu));
        });
    }

    pub fn avatar_texture(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        b64: &str,
    ) -> Option<TextureHandle> {
        if b64.is_empty() {
            return None;
        }
        if let Some(cached) = self.textures.get(key) {
            return cached.clone();
        }
        let tex = decode_avatar_b64(ctx, key, b64);
        self.textures.insert(key.to_string(), tex.clone());
        tex
    }
}

pub fn format_playtime(total_secs: u64) -> String {
    let mins = total_secs / 60;
    let hours = mins / 60;
    let rem_mins = mins % 60;
    if hours > 0 {
        format!("{hours} hr {rem_mins} min")
    } else if mins > 0 {
        format!("{mins} min")
    } else {
        format!("{total_secs} sec")
    }
}

pub fn format_playtime_short(total_secs: u64) -> String {
    if total_secs >= 3600 {
        format!("{:.1} h", total_secs as f64 / 3600.0)
    } else if total_secs >= 60 {
        format!("{} m", total_secs / 60)
    } else {
        format!("{total_secs} s")
    }
}

fn profile_path() -> Option<PathBuf> {
    crate::larp_direct::default_user_data_dir().map(|d| d.join("player_profile.json"))
}

fn load_profile_from_disk() -> PlayerProfile {
    let Some(path) = profile_path() else {
        return PlayerProfile::default();
    };
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(mut p) = serde_json::from_str::<PlayerProfile>(&text)
        && p.player_id.len() >= 8
        && p.token.len() >= 12
    {
        if p.nickname.trim().is_empty() {
            p.nickname = format!("Player_{}", &p.player_id[..4].to_uppercase());
        }
        return p;
    }
    let fresh = PlayerProfile::default();
    save_profile_to_disk(&fresh);
    fresh
}

fn save_profile_to_disk(profile: &PlayerProfile) {
    let Some(path) = profile_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(profile) {
        let _ = std::fs::write(&path, json);
    }
}

fn fetch_leaderboard_blocking(api_base: &str) -> Result<PlayerBoardSnapshot, String> {
    let url = format!("{api_base}/api/leaderboard?limit=100");
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-fsSL", "--max-time", "12", &url]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;
    if !out.status.success() {
        return Err("Failed to connect to leaderboard service (if *.workers.dev is restricted, set a custom domain in player_profile.json or enable a proxy)".to_string());
    }
    #[derive(Deserialize)]
    struct Resp {
        ok: bool,
        #[serde(default)]
        players: Vec<LeaderboardRow>,
        #[serde(default)]
        error: String,
    }
    let resp: Resp = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Failed to parse leaderboard response: {e}"))?;
    if !resp.ok {
        return Err(format!("Leaderboard API error: {}", resp.error));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(PlayerBoardSnapshot {
        players: resp.players,
        fetched_at: now,
    })
}

fn post_profile_or_heartbeat(
    profile: &PlayerProfile,
    delta_seconds: u64,
    gpu_name: &str,
) -> Result<SyncOutcome, String> {
    let endpoint = if delta_seconds > 0 {
        "/api/heartbeat"
    } else {
        "/api/profile"
    };
    let url = format!("{}{}", profile.effective_api_base(), endpoint);
    let payload = serde_json::json!({
        "player_id": profile.player_id,
        "token": profile.token,
        "nickname": profile.nickname,
        "avatar_b64": profile.avatar_b64,
        "gpu_name": gpu_name,
        "delta_seconds": delta_seconds,
    })
    .to_string();

    let mut cmd = Command::new("curl.exe");
    cmd.args([
        "-fsSL",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "--max-time",
        "12",
        "--data-binary",
        "@-",
        &url,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for leaderboard response: {e}"))?;
    if !out.status.success() {
        return Err("Failed to sync leaderboard (saved locally; will retry next time online)".to_string());
    }
    #[derive(Deserialize)]
    struct Resp {
        ok: bool,
        #[serde(default)]
        total_seconds: u64,
        #[serde(default)]
        rank: u32,
        #[serde(default)]
        added_seconds: u64,
        #[serde(default)]
        error: String,
    }
    let resp: Resp = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Failed to parse sync result: {e}"))?;
    if !resp.ok {
        return Err(format!("Leaderboard sync rejected: {}", resp.error));
    }
    Ok(SyncOutcome {
        total_seconds: resp.total_seconds,
        rank: resp.rank.max(1),
        synced_delta: resp.added_seconds,
    })
}

fn encode_avatar_file(path: &Path) -> Result<String, String> {
    let img = image::open(path).map_err(|e| format!("Failed to read avatar image: {e}"))?;
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    let resized = cropped.resize_exact(64, 64, image::imageops::FilterType::Lanczos3);
    let rgb = resized.to_rgb8();
    let mut buf = Cursor::new(Vec::new());
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80);
    enc.encode_image(&rgb)
        .map_err(|e| format!("Failed to compress avatar: {e}"))?;
    let bytes = buf.into_inner();
    if bytes.len() > 16_000 {
        return Err("Avatar still exceeds 16 KB after compression; please choose a simpler image.".to_string());
    }
    Ok(b64_encode(&bytes))
}

fn decode_avatar_b64(ctx: &egui::Context, key: &str, b64: &str) -> Option<TextureHandle> {
    let bytes = b64_decode(b64)?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(format!("player-av-{key}"), color_img, TextureOptions::LINEAR))
}

fn sha256_hex(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    let out = h.finalize();
    out.iter().map(|b| format!("{b:02x}")).collect()
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a' + 26)),
            b'0'..=b'9' => Some(u32::from(c - b'0' + 52)),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = if chunk[2] == b'=' { 0 } else { val(chunk[2])? };
        let d = if chunk[3] == b'=' { 0 } else { val(chunk[3])? };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((n & 0xff) as u8);
        }
    }
    Some(out)
}

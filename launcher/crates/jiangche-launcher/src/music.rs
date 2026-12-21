//! 启动器里的背景音乐：`music\` 目录下的曲子按文件名顺序循环播放。
//!
//! 只做三件事：放、停、换下一首。开关由设置决定（默认关），游戏启动时自动暂停、
//! 退出后接着放——玩家在游戏里听到的永远是游戏自己的声音。
//!
//! 用 `rodio`（纯 Rust：cpal 走 WASAPI，symphonia 解 mp3 / flac / ogg / wav），
//! 不依赖系统里的任何播放器。

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::lyrics::Lyrics;

/// 认得的扩展名。m4a / aac 不在里面：symphonia 默认不带 AAC 解码器。
const EXTENSIONS: [&str; 4] = ["mp3", "flac", "ogg", "wav"];

/// 玩家放音乐的目录（软件目录下的 `music\`）。
pub fn folder(app_root: &Path) -> PathBuf {
    app_root.join("music")
}

/// 扫一遍目录：只收认得的格式，按文件名排序（01-、02- 这种前缀就是播放顺序）。
pub fn scan(app_root: &Path) -> Vec<PathBuf> {
    let dir = folder(app_root);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut tracks: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
        })
        .collect();
    tracks.sort_by(|one, two| {
        one.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .cmp(&two.file_name().unwrap_or_default().to_string_lossy().to_lowercase())
    });
    tracks
}

/// 一首歌的显示名：文件名去掉扩展名。
fn title_of(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "未知曲目".to_string())
}

/// 一首 MP3 的时长：**没有 Xing/Info 头的 CBR 文件**，`Decoder::total_duration()` 返回 `None`
/// （symphonia 只从 Xing/VBRI 头取时长），于是进度条画不出来、`seek()` 也会在第一步就返回。
/// 跳转本身是好的（`try_seek` 照样返回 `Ok`），缺的只是总长度。
///
/// 这里自己数帧：跳过 ID3v2，按 4 字节帧头累计采样数。CBR/VBR 都成立，几毫秒跑完 8 MB。
fn mp3_duration(path: &Path) -> Option<std::time::Duration> {
    let bytes = std::fs::read(path).ok()?;
    mp3_duration_of(&bytes)
}

/// [`mp3_duration`] 的纯函数部分（测试用）。
fn mp3_duration_of(bytes: &[u8]) -> Option<std::time::Duration> {
    let mut at = 0usize;
    // ID3v2：10 字节头 + 同步安全整数长度（有 footer 再加 10）。
    if bytes.get(..3) == Some(b"ID3") && bytes.len() >= 10 {
        let size = ((bytes[6] as usize & 0x7f) << 21)
            | ((bytes[7] as usize & 0x7f) << 14)
            | ((bytes[8] as usize & 0x7f) << 7)
            | (bytes[9] as usize & 0x7f);
        at = 10 + size + if bytes[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // Layer III 的比特率表（kbps），按 MPEG 版本分。
    const MPEG1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const MPEG2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const RATES: [u32; 3] = [44100, 48000, 32000];
    let mut samples: u64 = 0;
    let mut rate: u32 = 0;
    while at + 4 <= bytes.len() {
        let h = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        // 同步字 + Layer III（两位 01）。
        if h & 0xffe0_0000 != 0xffe0_0000 || (h >> 17) & 0b11 != 0b01 {
            // ID3v1（"TAG"）或填充：到结尾就停。
            break;
        }
        let version = (h >> 19) & 0b11; // 3=MPEG1, 2=MPEG2, 0=MPEG2.5
        let bitrate_i = ((h >> 12) & 0b1111) as usize;
        let rate_i = ((h >> 10) & 0b11) as usize;
        let pad = ((h >> 9) & 1) as u32;
        if version == 1 || bitrate_i == 0 || bitrate_i == 15 || rate_i == 3 {
            break;
        }
        let mpeg1 = version == 3;
        let bitrate = if mpeg1 { MPEG1[bitrate_i] } else { MPEG2[bitrate_i] } * 1000;
        let mut sample_rate = RATES[rate_i];
        if version == 2 {
            sample_rate /= 2;
        } else if version == 0 {
            sample_rate /= 4;
        }
        if bitrate == 0 {
            break;
        }
        rate = sample_rate;
        let len = if mpeg1 {
            144 * bitrate / sample_rate + pad
        } else {
            72 * bitrate / sample_rate + pad
        };
        if len < 4 {
            break;
        }
        samples += if mpeg1 { 1152 } else { 576 };
        at += len as usize;
    }
    (rate > 0 && samples > 0).then(|| {
        std::time::Duration::from_secs_f64(samples as f64 / rate as f64)
    })
}

/// 播放器。`OutputStream` 必须一直活着，声音才会继续；它不实现 `Send`，
/// 所以整个结构体留在界面线程里（`eframe::App` 就在主线程跑）。
pub struct Music {
    /// 设备句柄：扔了声音就断，所以和设备一起存着。
    stream: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    tracks: Vec<PathBuf>,
    index: usize,
    /// 设置里的开关：关掉就什么都不放。
    wanted: bool,
    /// 因为游戏在跑而临时停下来。
    paused_for_game: bool,
    volume: f32,
    /// 当前曲目的总时长（解不出来就是 `None`，进度条按 0 画）。
    duration: Option<std::time::Duration>,
    /// 同名的 `.lrc`（没有就没有歌词）。
    lyrics: Option<Lyrics>,
    /// 上一次失败的原因，界面上显示一次就行。
    pub error: Option<String>,
}

impl Default for Music {
    fn default() -> Self {
        Music {
            stream: None,
            sink: None,
            tracks: Vec::new(),
            index: 0,
            wanted: false,
            paused_for_game: false,
            volume: 0.20,
            duration: None,
            lyrics: None,
            error: None,
        }
    }
}

impl Music {
    /// 打开音频设备（拿不到就记下原因，界面照常能用，只是没声音）。
    fn ensure_stream(&mut self) -> bool {
        if self.stream.is_some() {
            return true;
        }
        match OutputStream::try_default() {
            Ok((stream, handle)) => {
                self.stream = Some((stream, handle));
                true
            }
            Err(error) => {
                self.error = Some(format!("打不开音频设备：{error}"));
                false
            }
        }
    }

    /// 重新扫目录（换歌、加歌之后调用）。若音乐开关开着且之前没曲可播，扫到后立即开播。
    pub fn rescan(&mut self, app_root: &Path) {
        self.tracks = scan(app_root);
        if self.index >= self.tracks.len() {
            self.index = 0;
        }
        if self.wanted && !self.paused_for_game && self.sink.is_none() && !self.tracks.is_empty() {
            self.play_current();
        }
    }

    pub fn tracks(&self) -> &[PathBuf] {
        &self.tracks
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn is_playing(&self) -> bool {
        self.sink.as_ref().is_some_and(|sink| !sink.is_paused() && !sink.empty())
    }

    /// 当前曲目的名字（没有就是空）。
    pub fn title(&self) -> String {
        self.tracks
            .get(self.index)
            .map(|path| title_of(path))
            .unwrap_or_default()
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    /// 设置里的开关变了：开就从头放，关就停。
    pub fn set_wanted(&mut self, on: bool, app_root: &Path) {
        if self.wanted == on {
            return;
        }
        self.wanted = on;
        if on {
            if self.tracks.is_empty() {
                self.rescan(app_root);
            }
            if !self.tracks.is_empty() && !self.paused_for_game {
                self.play_current();
            }
        } else {
            self.stop();
        }
    }

    pub fn toggle(&mut self) {
        if self.is_playing() {
            if let Some(sink) = &self.sink {
                sink.pause();
            }
        } else if let Some(sink) = &self.sink {
            sink.play();
        } else {
            self.play_current();
        }
    }

    /// 从当前曲目开头放（换歌 / 第一次播）。
    fn play_current(&mut self) {
        self.stop();
        self.duration = None;
        self.lyrics = None;
        if !self.ensure_stream() {
            return;
        }
        let Some(path) = self.tracks.get(self.index).cloned() else {
            return;
        };
        let Some((_, handle)) = &self.stream else { return };
        let sink = Sink::try_new(handle);
        let sink = match sink {
            Ok(sink) => sink,
            Err(error) => {
                self.error = Some(format!("音频输出失败：{error}"));
                return;
            }
        };
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) => {
                self.error = Some(format!("{}：{error}", path.display()));
                return;
            }
        };
        match Decoder::new(BufReader::new(file)) {
            Ok(source) => {
                // 时长要在 append 之前取（append 会把 source 移走）。
                // 没有 Xing 头的 CBR：解码器给不出总长，自己数帧补上（否则进度条没法用）。
                self.duration = source.total_duration().or_else(|| {
                    path.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
                        .then(|| mp3_duration(&path))
                        .flatten()
                });
                self.lyrics = Lyrics::beside(&path);
                sink.append(source);
                sink.set_volume(self.volume);
                if self.paused_for_game {
                    sink.pause();
                }
                self.sink = Some(sink);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("{} 解不开：{error}", path.display()));
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }

    pub fn next(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        self.index = (self.index + 1) % self.tracks.len();
        self.play_current();
    }

    pub fn previous(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        self.index = (self.index + self.tracks.len() - 1) % self.tracks.len();
        self.play_current();
    }

    /// 这首歌的封面：同名的 jpg / jpeg / png / webp（没有就没有）。
    pub fn cover(&self) -> Option<PathBuf> {
        let track = self.tracks.get(self.index)?;
        ["jpg", "jpeg", "png", "webp"]
            .iter()
            .map(|ext| track.with_extension(ext))
            .find(|path| path.is_file())
    }

    /// 放到哪儿了。`try_seek` 之后也会立刻反映出来。
    pub fn position(&self) -> std::time::Duration {
        self.sink.as_ref().map(|sink| sink.get_pos()).unwrap_or_default()
    }

    pub fn duration(&self) -> Option<std::time::Duration> {
        self.duration
    }

    pub fn lyrics(&self) -> Option<&Lyrics> {
        self.lyrics.as_ref()
    }

    /// 点进度条跳转：`fraction` 是 0..1。
    pub fn seek(&mut self, fraction: f32) {
        let Some(total) = self.duration else { return };
        let fraction = fraction.clamp(0.0, 1.0);
        let target = total.mul_f32(fraction);
        if let Some(sink) = &self.sink {
            let _ = sink.try_seek(target);
        }
    }

    /// 游戏起来了：停下来（玩家要听游戏的声音）。
    pub fn pause_for_game(&mut self) {
        self.paused_for_game = true;
        if let Some(sink) = &self.sink {
            sink.pause();
        }
    }

    /// 游戏退了：设置还开着就接着放。
    pub fn resume_after_game(&mut self) {
        self.paused_for_game = false;
        if !self.wanted {
            return;
        }
        match &self.sink {
            Some(sink) if !sink.empty() => sink.play(),
            _ => self.play_current(),
        }
    }

    /// 每帧调一次：一首放完了就换下一首（单曲循环的错觉靠它）。
    pub fn poll(&mut self) {
        if !self.wanted || self.paused_for_game {
            return;
        }
        let finished = self.sink.as_ref().is_some_and(|sink| sink.empty());
        if finished {
            if self.tracks.len() > 1 {
                self.next();
            } else {
                self.play_current();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_audio_files_are_picked_up_and_sorted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let music = dir.path().join("music");
        std::fs::create_dir_all(&music).expect("dir");
        for name in ["02-第二首.mp3", "01-第一首.flac", "说明.txt", "10-最后.ogg"] {
            std::fs::write(music.join(name), b"x").expect("write");
        }
        let tracks = scan(dir.path());
        let names: Vec<String> = tracks
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["01-第一首.flac", "02-第二首.mp3", "10-最后.ogg"]);
        assert_eq!(title_of(&tracks[0]), "01-第一首");
    }

    #[test]
    fn a_missing_folder_is_just_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(scan(dir.path()).is_empty());
    }

    /// 没有 Xing 头的 CBR：`total_duration()` 给 `None`，得自己数帧。
    /// 10 帧 MPEG1 Layer III / 320 kbps / 44.1 kHz = 10 × 1152 采样 = 0.261 s。
    #[test]
    fn a_cbr_mp3_without_a_xing_header_still_has_a_length() {
        let frame_len = 144 * 320_000 / 44_100; // 1044
        let mut bytes = Vec::new();
        for _ in 0..10 {
            let mut frame = vec![0u8; frame_len];
            frame[..4].copy_from_slice(&[0xff, 0xfb, 0xe0, 0x00]);
            bytes.extend_from_slice(&frame);
        }
        let d = mp3_duration_of(&bytes).expect("要能数出时长");
        assert!((d.as_secs_f64() - 10.0 * 1152.0 / 44_100.0).abs() < 0.01, "{d:?}");
    }

    /// ID3v2 头要跳过，不能把它当成音频帧。
    #[test]
    fn the_id3_tag_is_stepped_over() {
        let frame_len = 144 * 320_000 / 44_100;
        let mut tag = vec![0u8; 10];
        tag[..3].copy_from_slice(b"ID3");
        tag[5] = 0;
        // 同步安全整数：100 字节
        tag[6..10].copy_from_slice(&[0, 0, 0, 100]);
        let mut bytes = tag.clone();
        bytes.extend(std::iter::repeat_n(0u8, 100));
        for _ in 0..4 {
            let mut frame = vec![0u8; frame_len];
            frame[..4].copy_from_slice(&[0xff, 0xfb, 0xe0, 0x00]);
            bytes.extend_from_slice(&frame);
        }
        let d = mp3_duration_of(&bytes).expect("跳过 ID3 后仍要有时长");
        assert!((d.as_secs_f64() - 4.0 * 1152.0 / 44_100.0).abs() < 0.01, "{d:?}");
    }
}

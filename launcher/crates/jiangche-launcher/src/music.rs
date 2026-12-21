//! Launcher background music: loops tracks inside `music\` sorted by filename.
//!
//! Play, pause, and skip tracks; disabled by default in Settings, automatically paused while
//! the game runs, and resumed afterward.
//!
//! Uses `rodio` (pure Rust: cpal/WASAPI + symphonia for mp3/flac/ogg/wav), no external player needed.
/// Supported extensions (m4a/aac excluded because symphonia omits AAC by default).

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::lyrics::Lyrics;

/// Supported extensions (m4a/aac excluded because symphonia omits AAC by default).
const EXTENSIONS: [&str; 4] = ["mp3", "flac", "ogg", "wav"];

/// Folder where users drop background tracks (`<app_root>\music\`).
pub fn folder(app_root: &Path) -> PathBuf {
    app_root.join("music")
}

/// Scans `music\` for supported audio files sorted alphabetically by filename.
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

/// Display title derived from filename without extension.
fn title_of(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown track".to_string())
}

/// Computes MP3 duration by counting MPEG frame headers (works for CBR/VBR without Xing/VBRI tags).
///
/// Symphonia only reads length from Xing/VBRI headers, so CBR files without one return `None`
/// from `total_duration()`, breaking progress bars and seeking. Counting frame headers handles
/// both CBR and VBR quickly.
fn mp3_duration(path: &Path) -> Option<std::time::Duration> {
    let bytes = std::fs::read(path).ok()?;
    mp3_duration_of(&bytes)
}

/// Pure function backing [`mp3_duration`] (used by tests).
fn mp3_duration_of(bytes: &[u8]) -> Option<std::time::Duration> {
    let mut at = 0usize;
    // Skip ID3v2: 10-byte header + synchsafe size (+10 if footer present).
    if bytes.get(..3) == Some(b"ID3") && bytes.len() >= 10 {
        let size = ((bytes[6] as usize & 0x7f) << 21)
            | ((bytes[7] as usize & 0x7f) << 14)
            | ((bytes[8] as usize & 0x7f) << 7)
            | (bytes[9] as usize & 0x7f);
        at = 10 + size + if bytes[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // Layer III bitrate tables (kbps) per MPEG version.
    const MPEG1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const MPEG2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const RATES: [u32; 3] = [44100, 48000, 32000];
    let mut samples: u64 = 0;
    let mut rate: u32 = 0;
    while at + 4 <= bytes.len() {
        let h = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        // Sync word + Layer III (01).
        if h & 0xffe0_0000 != 0xffe0_0000 || (h >> 17) & 0b11 != 0b01 {
            // ID3v1 ("TAG") or padding: stop at end of audio stream.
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

/// Background music player. `OutputStream` is `!Send` and stays on the UI thread.
pub struct Music {
    /// Output device handle kept alive for the duration of playback.
    stream: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    tracks: Vec<PathBuf>,
    index: usize,
    /// Enabled flag from Settings.
    wanted: bool,
    /// Temporarily paused while the game is running.
    paused_for_game: bool,
    volume: f32,
    /// Total duration of the active track (`None` if undecodable).
    duration: Option<std::time::Duration>,
    /// Optional sidecar `.lrc` lyrics.
    lyrics: Option<Lyrics>,
    /// Most recent audio error, displayed once in the UI.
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
    /// Opens the default audio output device; records the error without breaking the UI if unavailable.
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
                self.error = Some(format!("Failed to open audio device: {error}"));
                false
            }
        }
    }

    /// Rescans `music\`, starting playback immediately if enabled and previously empty.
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

    /// Active track title, or empty string if none.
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

    /// Applies the Settings toggle (starts playback when enabled, stops when disabled).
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

    /// Starts playback from the beginning of the current track.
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
                self.error = Some(format!("Audio output failed: {error}"));
                return;
            }
        };
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) => {
                self.error = Some(format!("{}: {error}", path.display()));
                return;
            }
        };
        match Decoder::new(BufReader::new(file)) {
            Ok(source) => {
                // Read duration before appending (append consumes `source`).
                // Fall back to frame counting for CBR MP3s without Xing headers.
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
                self.error = Some(format!("Failed to decode {}: {error}", path.display()));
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

    /// Optional cover image sharing the track stem (jpg/jpeg/png/webp).
    pub fn cover(&self) -> Option<PathBuf> {
        let track = self.tracks.get(self.index)?;
        ["jpg", "jpeg", "png", "webp"]
            .iter()
            .map(|ext| track.with_extension(ext))
            .find(|path| path.is_file())
    }

    /// Current playback position (updates immediately after `try_seek`).
    pub fn position(&self) -> std::time::Duration {
        self.sink.as_ref().map(|sink| sink.get_pos()).unwrap_or_default()
    }

    pub fn duration(&self) -> Option<std::time::Duration> {
        self.duration
    }

    pub fn lyrics(&self) -> Option<&Lyrics> {
        self.lyrics.as_ref()
    }

    /// Seeks to `fraction` (0.0..=1.0) of the track duration.
    pub fn seek(&mut self, fraction: f32) {
        let Some(total) = self.duration else { return };
        let fraction = fraction.clamp(0.0, 1.0);
        let target = total.mul_f32(fraction);
        if let Some(sink) = &self.sink {
            let _ = sink.try_seek(target);
        }
    }

    /// Pauses playback when the game starts.
    pub fn pause_for_game(&mut self) {
        self.paused_for_game = true;
        if let Some(sink) = &self.sink {
            sink.pause();
        }
    }

    /// Resumes playback when the game exits (if still enabled).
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

    /// Called each frame to advance to the next track when the current one finishes.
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
        for name in ["02-second.mp3", "01-first.flac", "readme.txt", "10-last.ogg"] {
            std::fs::write(music.join(name), b"x").expect("write");
        }
        let tracks = scan(dir.path());
        let names: Vec<String> = tracks
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["01-first.flac", "02-second.mp3", "10-last.ogg"]);
        assert_eq!(title_of(&tracks[0]), "01-first");
    }

    #[test]
    fn a_missing_folder_is_just_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(scan(dir.path()).is_empty());
    }

    /// CBR MP3 without Xing header: 10 MPEG1 Layer III frames @ 320 kbps / 44.1 kHz = ~0.261 s.
    /// 10 MPEG1 Layer III frames @ 320 kbps / 44.1 kHz = 10 * 1152 samples = 0.261 s.
    #[test]
    fn a_cbr_mp3_without_a_xing_header_still_has_a_length() {
        let frame_len = 144 * 320_000 / 44_100; // 1044
        let mut bytes = Vec::new();
        for _ in 0..10 {
            let mut frame = vec![0u8; frame_len];
            frame[..4].copy_from_slice(&[0xff, 0xfb, 0xe0, 0x00]);
            bytes.extend_from_slice(&frame);
        }
        let d = mp3_duration_of(&bytes).expect("should compute duration");
        assert!((d.as_secs_f64() - 10.0 * 1152.0 / 44_100.0).abs() < 0.01, "{d:?}");
    }

    /// ID3v2 header must be skipped instead of parsed as audio frames.
    #[test]
    fn the_id3_tag_is_stepped_over() {
        let frame_len = 144 * 320_000 / 44_100;
        let mut tag = vec![0u8; 10];
        tag[..3].copy_from_slice(b"ID3");
        tag[5] = 0;
        // Synchsafe integer: 100 bytes
        tag[6..10].copy_from_slice(&[0, 0, 0, 100]);
        let mut bytes = tag.clone();
        bytes.extend(std::iter::repeat_n(0u8, 100));
        for _ in 0..4 {
            let mut frame = vec![0u8; frame_len];
            frame[..4].copy_from_slice(&[0xff, 0xfb, 0xe0, 0x00]);
            bytes.extend_from_slice(&frame);
        }
        let d = mp3_duration_of(&bytes).expect("should compute duration after skipping ID3v2");
        assert!((d.as_secs_f64() - 4.0 * 1152.0 / 44_100.0).abs() < 0.01, "{d:?}");
    }
}

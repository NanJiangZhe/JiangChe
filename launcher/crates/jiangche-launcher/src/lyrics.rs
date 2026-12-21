//! 歌词：和音频同名的 `.lrc` 文件，按播放位置取当前那一行。
//!
//! 只认最常见的 LRC 格式——`[mm:ss.xx]一行词`，一行可以带多个时间标签
//! （副歌重复时常见）；`[ti:]` `[ar:]` 这类元信息跳过。

use std::path::Path;
use std::time::Duration;

/// 一行词和它开始的时间。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: Duration,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lyrics {
    lines: Vec<Line>,
    /// `[ti:...]`：标题（有就拿来显示，没有就用文件名）。
    pub title: Option<String>,
    /// `[ar:...]`：艺术家。
    pub artist: Option<String>,
}

impl Lyrics {
    /// 读同名 `.lrc`（`01-种子.mp3` → `01-种子.lrc`）。没有就返回 `None`。
    pub fn beside(audio: &Path) -> Option<Lyrics> {
        let path = audio.with_extension("lrc");
        let bytes = std::fs::read(&path).ok()?;
        // 网易云 / QQ 音乐下的歌词都是 UTF-8；万一不是，损失替换也还能读个大概。
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).to_string());
        let lyrics = Lyrics::parse(&text);
        (!lyrics.lines.is_empty()).then_some(lyrics)
    }

    pub fn parse(text: &str) -> Lyrics {
        let mut lines = Vec::new();
        let mut title = None;
        let mut artist = None;
        for raw in text.lines() {
            let mut rest = raw.trim_start();
            let mut stamps = Vec::new();
            // 行首连续的 [mm:ss.xx]
            while let Some(after) = rest.strip_prefix('[') {
                let Some(end) = after.find(']') else { break };
                let inside = &after[..end];
                match parse_stamp(inside) {
                    Some(at) => {
                        stamps.push(at);
                        rest = &after[end + 1..];
                    }
                    // [ti:xxx] / [ar:xxx] 这类元信息：记下来，不当歌词。
                    None => {
                        if let Some((key, value)) = inside.split_once(':') {
                            match key.trim().to_ascii_lowercase().as_str() {
                                "ti" => title = Some(value.trim().to_string()),
                                "ar" => artist = Some(value.trim().to_string()),
                                _ => {}
                            }
                        }
                        stamps.clear();
                        break;
                    }
                }
            }
            let words = rest.trim();
            if stamps.is_empty() || words.is_empty() {
                continue;
            }
            for at in stamps {
                lines.push(Line {
                    at,
                    text: words.to_string(),
                });
            }
        }
        lines.sort_by_key(|line| line.at);
        Lyrics {
            lines,
            title,
            artist,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// 当前该显示哪一行（最后一个已经开始的行），以及它的序号。
    pub fn current(&self, position: Duration) -> Option<usize> {
        if self.lines.is_empty() {
            return None;
        }
        // 二分：找第一个 `at > position` 的位置，前一个就是当前行。
        let next = self
            .lines
            .partition_point(|line| line.at <= position);
        next.checked_sub(1)
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(|line| line.text.as_str())
    }

    /// 下一行（还没到的那句），展开时压在下面当预告。
    pub fn upcoming(&self, index: usize) -> Option<&str> {
        self.lines.get(index + 1).map(|line| line.text.as_str())
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
}

/// `mm:ss` / `mm:ss.xx` / `mm:ss.xxx` → `Duration`。
fn parse_stamp(text: &str) -> Option<Duration> {
    let (minutes, rest) = text.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let (seconds, fraction) = match rest.split_once(['.', ',']) {
        Some((seconds, fraction)) => (seconds, Some(fraction)),
        None => (rest, None),
    };
    let seconds: u64 = seconds.trim().parse().ok()?;
    let millis = match fraction {
        Some(digits) => {
            let digits: String = digits.chars().filter(char::is_ascii_digit).collect();
            let value: u64 = digits.parse().unwrap_or(0);
            match digits.len() {
                0 => 0,
                1 => value * 100,
                2 => value * 10,
                _ => value / 10u64.pow(digits.len() as u32 - 3),
            }
        }
        None => 0,
    };
    Some(Duration::from_secs(minutes * 60 + seconds) + Duration::from_millis(millis))
}

/// `1:23` 这种给人看的时长。
pub fn clock(duration: Duration) -> String {
    let total = duration.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[ti:种子]\n[ar:罗可Lorkin]\n[00:00.00]作词：罗可Lorkin\n[00:16.05]我把寄予厚望的种子\n[01:02.50][02:10.00]副歌重复\n";

    #[test]
    fn meta_lines_are_dropped_and_repeats_expand() {
        let lyrics = Lyrics::parse(SAMPLE);
        assert_eq!(lyrics.len(), 4, "{:?}", lyrics.lines);
        assert_eq!(lyrics.line(0), Some("作词：罗可Lorkin"));
        assert_eq!(lyrics.line(1), Some("我把寄予厚望的种子"));
        assert_eq!(lyrics.line(2), Some("副歌重复"));
        assert_eq!(lyrics.lines[2].at, Duration::from_millis(62_500));
        assert_eq!(lyrics.lines[3].at, Duration::from_millis(130_000));
    }

    #[test]
    fn the_current_line_follows_the_position() {
        let lyrics = Lyrics::parse(SAMPLE);
        assert_eq!(lyrics.current(Duration::ZERO), Some(0));
        assert_eq!(lyrics.current(Duration::from_secs(10)), Some(0));
        assert_eq!(lyrics.current(Duration::from_secs(20)), Some(1));
        assert_eq!(lyrics.current(Duration::from_secs(70)), Some(2));
        assert_eq!(lyrics.current(Duration::from_secs(999)), Some(3));
        assert_eq!(lyrics.upcoming(1), Some("副歌重复"));
    }

    #[test]
    fn stamps_take_two_or_three_decimals() {
        assert_eq!(parse_stamp("00:16.05"), Some(Duration::from_millis(16_050)));
        assert_eq!(parse_stamp("1:02.500"), Some(Duration::from_millis(62_500)));
        assert_eq!(parse_stamp("00:07"), Some(Duration::from_secs(7)));
        assert_eq!(parse_stamp("ti"), None);
    }
}

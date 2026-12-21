//! Lyrics: reads a sidecar `.lrc` file sharing the audio filename and returns the active line.
//!
//! Supports standard LRC format (`[mm:ss.xx]line`, multiple timestamps per line for repeated
//! choruses), and extracts `[ti:]` / `[ar:]` metadata tags.

use std::path::Path;
use std::time::Duration;

/// One lyric line and its start timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: Duration,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lyrics {
    lines: Vec<Line>,
    /// `[ti:...]`: track title (falls back to filename when absent).
    pub title: Option<String>,
    /// `[ar:...]`: artist name.
    pub artist: Option<String>,
}

impl Lyrics {
    /// Loads the sidecar `.lrc` file next to `audio`; returns `None` if absent or empty.
    pub fn beside(audio: &Path) -> Option<Lyrics> {
        let path = audio.with_extension("lrc");
        let bytes = std::fs::read(&path).ok()?;
        // Most LRC files are UTF-8; fall back to lossy decoding otherwise.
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
            // Leading consecutive [mm:ss.xx] tags
            while let Some(after) = rest.strip_prefix('[') {
                let Some(end) = after.find(']') else { break };
                let inside = &after[..end];
                match parse_stamp(inside) {
                    Some(at) => {
                        stamps.push(at);
                        rest = &after[end + 1..];
                    }
                    // Metadata tags such as [ti:xxx] / [ar:xxx] are recorded, not treated as lyrics.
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

    /// Index of the active line at `position` (the last line whose timestamp has passed).
    pub fn current(&self, position: Duration) -> Option<usize> {
        if self.lines.is_empty() {
            return None;
        }
        // Binary search for the first `at > position`; the previous entry is active.
        let next = self
            .lines
            .partition_point(|line| line.at <= position);
        next.checked_sub(1)
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(|line| line.text.as_str())
    }

    /// Next line after `index`, shown as a preview when expanded.
    pub fn upcoming(&self, index: usize) -> Option<&str> {
        self.lines.get(index + 1).map(|line| line.text.as_str())
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
}

/// Parses `mm:ss` / `mm:ss.xx` / `mm:ss.xxx` into a `Duration`.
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

/// Formats a duration as `m:ss`.
pub fn clock(duration: Duration) -> String {
    let total = duration.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[ti:Seed]\n[ar:Lorkin]\n[00:00.00]Lyrics: Lorkin\n[00:16.05]I planted a seed of hope\n[01:02.50][02:10.00]Chorus repeat\n";

    #[test]
    fn meta_lines_are_dropped_and_repeats_expand() {
        let lyrics = Lyrics::parse(SAMPLE);
        assert_eq!(lyrics.len(), 4, "{:?}", lyrics.lines);
        assert_eq!(lyrics.line(0), Some("Lyrics: Lorkin"));
        assert_eq!(lyrics.line(1), Some("I planted a seed of hope"));
        assert_eq!(lyrics.line(2), Some("Chorus repeat"));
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
        assert_eq!(lyrics.upcoming(1), Some("Chorus repeat"));
    }

    #[test]
    fn stamps_take_two_or_three_decimals() {
        assert_eq!(parse_stamp("00:16.05"), Some(Duration::from_millis(16_050)));
        assert_eq!(parse_stamp("1:02.500"), Some(Duration::from_millis(62_500)));
        assert_eq!(parse_stamp("00:07"), Some(Duration::from_secs(7)));
        assert_eq!(parse_stamp("ti"), None);
    }
}

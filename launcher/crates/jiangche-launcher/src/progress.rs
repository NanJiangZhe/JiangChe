//! Reads VIctory's output: the progress lines of `victory translate --cache` and the lines the
//! launcher keeps for its summary. VIctory writes its progress as
//! `<file>: <done> of <total> containers (<pct>%), <secs> s; all files so far: ...` (the
//! pipeline step says `pipelines to make` instead of `containers`), with `\r` between updates on a
//! terminal and `\n` otherwise; the launcher's pipe is never a terminal.

use std::sync::OnceLock;

use regex::Regex;

/// One progress report of a translate run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub percent: u64,
    /// `containers` or `pipelines to make`, as VIctory names them.
    pub what: String,
}

impl Progress {
    /// The fraction for a progress bar, between 0 and 1.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.done.min(self.total) as f32) / (self.total as f32)
    }
}

fn progress_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^(?P<file>.*): (?P<done>\d+) of (?P<total>\d+) (?P<what>containers|pipelines to make) \((?P<pct>\d+)%\)",
        )
        .expect("the progress pattern is valid")
    })
}

fn darner_shaders_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Darner `shaders`: `1000 shaders in the cache, file 1 of 4 (25 %, 12 % of bytes), 8 s`
        Regex::new(
            r"^(?P<shaders>\d+) shaders in the cache, file (?P<file>\d+) of (?P<files>\d+) \((?P<fpct>\d+) %, (?P<bpct>\d+) % of bytes\)",
        )
        .expect("the darner shaders pattern is valid")
    })
}

fn darner_shaders_done_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Darner `shaders` completion summary: `25771 shaders in the cache, 0 do not translate, 118 s`
        Regex::new(r"^(?P<shaders>\d+) shaders in the cache,\s*\d+ do not translate")
            .expect("the darner shaders summary pattern is valid")
    })
}

fn darner_warm_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Darner `warm` / `preload`:
        // `200 of 1800, 12 s`
        // `250 of 1800 in the library, 5 s`
        // `1800 of 1800 in the pipeline library in 12 s`
        Regex::new(
            r"^(?P<done>\d+) of (?P<total>\d+)(?P<lib> in the (?:pipeline )?library)?(?:,|\s+in)\s*\d+\s*s$",
        )
        .expect("the darner warm pattern is valid")
    })
}

/// Parses one line of VIctory / Darner's output; `None` for any other line.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let trimmed = line.trim();
    if let Some(caps) = progress_regex().captures(trimmed) {
        let number = |name: &str| caps[name].parse::<u64>().ok();
        return Some(Progress {
            file: caps["file"].to_string(),
            done: number("done")?,
            total: number("total")?,
            percent: number("pct")?,
            what: caps["what"].to_string(),
        });
    }
    if let Some(caps) = darner_shaders_regex().captures(trimmed) {
        let number = |name: &str| caps[name].parse::<u64>().ok();
        let file_idx = number("file")?;
        let files = number("files")?;
        let bpct = number("bpct")?;
        let shaders = number("shaders")?;
        // Use byte percentage (0..100) for smooth progress bar; keep shader count in file label.
        return Some(Progress {
            file: format!("shaders ({file_idx}/{files}, {shaders} cached)"),
            done: bpct.min(100),
            total: 100,
            percent: bpct.min(100),
            what: "shaders".to_string(),
        });
    }
    if let Some(caps) = darner_shaders_done_regex().captures(trimmed) {
        let shaders = caps["shaders"].parse::<u64>().ok()?;
        return Some(Progress {
            file: format!("shaders ({shaders} cached)"),
            done: 100,
            total: 100,
            percent: 100,
            what: "shaders".to_string(),
        });
    }
    if let Some(caps) = darner_warm_regex().captures(trimmed) {
        let number = |name: &str| caps[name].parse::<u64>().ok();
        let done = number("done")?;
        let total = number("total")?;
        if total == 0 {
            return None;
        }
        let pct = (done.min(total) * 100) / total;
        let (label, what) = if caps.name("lib").is_some() {
            ("host-pipelines.bin", "pipeline library")
        } else {
            ("pipelines", "pipelines to make")
        };
        return Some(Progress {
            file: label.to_string(),
            done,
            total,
            percent: pct,
            what: what.to_string(),
        });
    }
    None
}

/// Device string reported by the engine:
/// - Legacy: `60671 pipelines known, 1 made before (de4269fa4677eda8, on NVIDIA GeForce RTX 3070)`
/// - Darner: `83556 pipelines known, ..., 0 made before by what is in them (de4269fa4677eda8, on AMD Radeon RX 9070 XT)`
pub fn parse_device(line: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"made before(?: by what is in them)? \((?P<device>[0-9a-fA-F]{16})")
            .expect("the device pattern is valid")
    });
    re.captures(line)
        .map(|caps| caps["device"].to_ascii_lowercase())
}

/// Splits a byte stream into lines on `\n` and `\r`, keeping a partial line for the next chunk.
#[derive(Debug, Default)]
pub struct LineSplitter {
    pending: Vec<u8>,
}

/// Strips terminal ANSI color/control escape sequences (e.g. `\x1b[32m`) to avoid garbled boxes in the console and keep progress regexes accurate.
pub fn strip_ansi(s: &str) -> String {
    if !s.as_bytes().contains(&0x1B) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1B' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl LineSplitter {
    /// Feeds bytes and returns the complete lines they end (empty lines dropped, ANSI stripped).
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                if !self.pending.is_empty() {
                    let raw = String::from_utf8_lossy(&self.pending);
                    let clean = strip_ansi(&raw);
                    if !clean.is_empty() {
                        lines.push(clean);
                    }
                    self.pending.clear();
                }
            } else {
                self.pending.push(byte);
            }
        }
        lines
    }

    /// The last partial line, when the stream ends without a newline.
    pub fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let raw = String::from_utf8_lossy(&self.pending);
        let line = strip_ansi(&raw);
        self.pending.clear();
        (!line.is_empty()).then_some(line)
    }
}

/// The last progress report and the last few lines, for the summary.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    pub last_progress: Option<Progress>,
    pub last_line: Option<String>,
    pub lines: u64,
    /// Device ID self-reported by the engine (used to group the pipeline ledger).
    pub device: Option<String>,
}

impl Summary {
    /// The summary after one more line of output.
    pub fn with_line(&self, line: &str) -> Self {
        Summary {
            last_progress: parse_progress(line).or_else(|| self.last_progress.clone()),
            last_line: Some(line.to_string()),
            lines: self.lines + 1,
            device: parse_device(line).or_else(|| self.device.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_FORMAT: &str = "C:\\Games\\pkg\\shaders.rpf: 1280 of 25689 containers (4%), 12.5 s; all files so far: 1100 cached, 150 translated, 20 cached refusals, 10 newly refused";

    #[test]
    fn parses_the_translate_progress_line() {
        let progress = parse_progress(REAL_FORMAT).expect("progress line");
        assert_eq!(progress.file, "C:\\Games\\pkg\\shaders.rpf");
        assert_eq!(
            (progress.done, progress.total, progress.percent),
            (1280, 25689, 4)
        );
        assert_eq!(progress.what, "containers");
    }

    #[test]
    fn parses_the_pipeline_step_line() {
        let line = "C:\\x\\shaders.rpf: 7 of 90 pipelines to make (7%), 3 s; 5 made, 2 found in the library";
        let progress = parse_progress(line).expect("progress line");
        assert_eq!(progress.what, "pipelines to make");
        assert_eq!(progress.total, 90);
    }

    #[test]
    fn the_device_comes_out_of_the_engines_own_line() {
        let line = "60671 pipelines known, 1 made before (de4269fa4677eda8, on NVIDIA GeForce RTX 3070), 27 bad; 0 to make, 6 processes";
        assert_eq!(parse_device(line).as_deref(), Some("de4269fa4677eda8"));
        let darner_line = "83556 pipelines known, 2152 to warm, named in 3.1 s (0 have no host pipeline here); 500 made before by what is in them (a1b2c3d4e5f60789, on AMD Radeon RX 9070 XT), 12 the same as another, 0 bad; 1640 to make, 8 processes";
        assert_eq!(parse_device(darner_line).as_deref(), Some("a1b2c3d4e5f60789"));
        assert!(parse_device("no device here").is_none());
        // Wrong-length hex string is ignored.
        assert!(parse_device("made before (abc, on X)").is_none());
    }

    #[test]
    fn parses_darner_shaders_and_warm_progress_lines() {
        let shaders = parse_progress("2000 shaders in the cache, file 1 of 4 (25 %, 37 % of bytes), 12 s")
            .expect("darner shaders progress");
        assert_eq!((shaders.done, shaders.total, shaders.percent), (37, 100, 37));
        assert_eq!(shaders.what, "shaders");

        let done = parse_progress("25771 shaders in the cache, 0 do not translate, 118 s")
            .expect("darner shaders summary");
        assert_eq!((done.done, done.total, done.percent), (100, 100, 100));
        assert_eq!(done.what, "shaders");

        let warm = parse_progress("400 of 1600, 18 s").expect("darner warm progress");
        assert_eq!((warm.done, warm.total, warm.percent), (400, 1600, 25));
        assert_eq!(warm.what, "pipelines to make");

        let lib = parse_progress("750 of 1500 in the library, 6 s").expect("darner library progress");
        assert_eq!((lib.done, lib.total, lib.percent), (750, 1500, 50));
        assert_eq!(lib.file, "host-pipelines.bin");
        assert_eq!(lib.what, "pipeline library");

        let lib_done = parse_progress("1500 of 1500 in the pipeline library in 12 s")
            .expect("darner library done");
        assert_eq!((lib_done.done, lib_done.total, lib_done.percent), (1500, 1500, 100));
        assert!(parse_progress("0 of 0 in the pipeline library in 0 s").is_none());
    }

    #[test]
    fn the_summary_keeps_the_device_across_later_lines() {
        let summary = Summary::default()
            .with_line("60671 pipelines known, 0 made before (0123456789abcdef, on X), 0 bad; 1 to make")
            .with_line("pipeline 1 deadbeef: hung for 180 s");
        assert_eq!(summary.device.as_deref(), Some("0123456789abcdef"));
    }

    #[test]
    fn other_lines_are_not_progress() {
        assert!(parse_progress("containers   25689 in 270.1 s: 0 already cached").is_none());
        assert!(parse_progress("cache        C:\\x (13000 MB)").is_none());
        assert!(parse_progress("").is_none());
    }

    #[test]
    fn fraction_is_clamped_and_zero_safe() {
        let mut progress = parse_progress(REAL_FORMAT).expect("progress line");
        assert!((progress.fraction() - 1280.0 / 25689.0).abs() < 1e-6);
        progress.total = 0;
        assert_eq!(progress.fraction(), 0.0);
        progress.total = 10;
        progress.done = 99;
        assert_eq!(progress.fraction(), 1.0);
    }

    #[test]
    fn splitter_handles_carriage_returns_and_split_chunks() {
        let mut splitter = LineSplitter::default();
        let mut lines = splitter.push(b"first\r\nsec");
        lines.extend(splitter.push(b"ond\r"));
        lines.extend(splitter.push(b"\n\n"));
        assert_eq!(lines, vec!["first", "second"]);
        assert_eq!(splitter.finish(), None);
    }

    #[test]
    fn splitter_returns_an_unterminated_last_line_on_finish() {
        let mut splitter = LineSplitter::default();
        assert!(splitter.push(b"partial").is_empty());
        assert_eq!(splitter.finish().as_deref(), Some("partial"));
    }

    #[test]
    fn summary_keeps_the_last_progress_across_other_lines() {
        let summary = Summary::default()
            .with_line(REAL_FORMAT)
            .with_line("some other line");
        assert_eq!(summary.lines, 2);
        assert_eq!(summary.last_progress.map(|p| p.done), Some(1280));
        assert_eq!(summary.last_line.as_deref(), Some("some other line"));
    }
}

//! The launcher's switches, read from a file beside the game instead of the
//! environment.
//!
//! larp takes its options from `LARP_*` environment variables, which a
//! launcher can only set by rewriting its own environment and starting the
//! engine as a child. This reads the same names from `larp-switches.ini`
//! (a `NAME=value` line per switch, `;` and `#` starting a comment) and puts
//! them into the environment before anything reads them, so a launcher
//! writes one text file and starts the engine: the engine's own readers are
//! untouched and every switch larp has is reachable.
//!
//! The file is looked for in the order below; the first that exists wins.
//! Only names that start with `LARP_` are taken, and a name already set in
//! the real environment is left alone unless the switch is `!`-prefixed
//! (`!LARP_X=1` replaces what the environment has), so a shell override still
//! wins by default.
//!
//! ```text
//! ; larp-switches.ini
//! LARP_STREAM_BUDGET=3600
//! !LARP_SHADER_OPT=-O3
//! ```
//!
//! `LARP_STREAM_BUDGET` is ours, not the engine's: it is turned into
//! `run --stream-budget` below ([`stream_budget`]), the same budget the
//! pager lowers the title's with.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file's name, looked for beside the executable, beside the package and
/// in the engine's data folder.
pub const FILE: &str = "larp-switches.ini";

/// What the file gave: the switches applied, and the budget `run` is to pass.
#[derive(Debug, Default)]
pub struct Applied {
    /// Every `LARP_*` name set from the file, with what it was set to.
    pub names: BTreeMap<String, String>,
    /// Lines refused, with why: a launcher shows them and goes on.
    pub problems: Vec<String>,
    /// Where the file was, when one was.
    pub path: Option<PathBuf>,
}

impl Applied {
    /// One line for the log, before the engine starts.
    pub fn summary(&self) -> String {
        match &self.path {
            None => format!("switches: no {FILE} found, the environment alone is used"),
            Some(p) => format!(
                "switches: {} from {} ({} refused)",
                self.names.len(),
                p.display(),
                self.problems.len()
            ),
        }
    }
}

/// The folders the file is looked for in, in order: `LARP_SWITCHES` if it
/// names one (a path to the file, or to the folder holding it), the
/// executable's own folder, its parent (a package's `bin\..`), the current
/// folder, and the engine's data folder.
fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(given) = std::env::var_os("LARP_SWITCHES") {
        let given = PathBuf::from(given);
        out.push(if given.is_dir() { given.join(FILE) } else { given });
    }
    if let Ok(exe) = std::env::current_exe() {
        let at = exe.parent().unwrap_or(Path::new("."));
        out.push(at.join(FILE));
        if let Some(up) = at.parent() {
            out.push(up.join(FILE));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join(FILE));
    }
    if let Ok(cfg) = larp_core::Config::load() {
        out.push(cfg.data_dir.join(FILE));
    }
    out
}

/// The first of [`candidates`] that exists and is a file.
pub fn locate() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

/// Reads `text` as the file's contents and sets what it names. `env` is the
/// environment as it is, so a name already there is left alone (a test can
/// pass a made-up one).
fn apply_text(text: &str, env: &dyn Fn(&str) -> Option<String>, set: &mut dyn FnMut(&str, &str)) -> Applied {
    let mut applied = Applied::default();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            applied.problems.push(format!("line {}: not NAME=value: {raw}", n + 1));
            continue;
        };
        let mut name = name.trim();
        let force = name.starts_with('!');
        if force {
            name = name[1..].trim_start();
        }
        let value = value.trim();
        if !name.starts_with("LARP_") {
            applied.problems.push(format!("line {}: not a LARP_ switch: {name}", n + 1));
            continue;
        }
        if name.len() > 96 {
            applied.problems.push(format!("line {}: name too long", n + 1));
            continue;
        }
        if !force && env(name).is_some() {
            // The environment already has it (a shell set it): that wins.
            continue;
        }
        // An empty value unsets, which is how a launcher takes a switch the
        // environment had back off (`!LARP_X=`).
        if value.is_empty() {
            applied.names.insert(name.to_owned(), String::new());
            set(name, "");
            continue;
        }
        applied.names.insert(name.to_owned(), value.to_owned());
        set(name, value);
    }
    applied
}

/// What a package keeps beside the executable, made the engine's own when
/// the environment does not already say: DLSS's and FSR's folders, so a
/// launcher that starts the engine directly (without the package's
/// `launch.ps1`, the only thing that sets these) still gets both upscalers.
/// Only folders that exist are set; anything the environment has is left.
pub fn fill_package_paths() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(bin) = exe.parent() else {
        return;
    };
    for (name, dirs) in [
        ("LARP_DLSS_PATH", &["nvidia-sdk\\Streamline\\bin\\x64", "dlss"][..]),
        ("LARP_STREAMLINE_DIR", &["nvidia-sdk\\Streamline\\bin\\x64", "dlss"][..]),
        ("LARP_FSR_PATH", &["fsr"][..]),
        ("LARP_XESS_PATH", &["xess"][..]),
    ] {
        if std::env::var_os(name).is_some_and(|v| !v.is_empty()) {
            continue;
        }
        for dir in dirs {
            let at = bin.join(dir);
            if at.is_dir() {
                // SAFETY: as in `apply`, before any other thread exists.
                unsafe { std::env::set_var(name, &at) };
                break;
            }
        }
    }
}

/// Reads the file [`locate`] gives and sets its switches. Called first thing
/// in `main`, before the engine reads any of them.
pub fn apply() -> Applied {
    let Some(path) = locate() else {
        return Applied::default();
    };
    let text = match std::fs::read(&path) {
        Ok(bytes) => {
            // A launcher on Windows writes UTF-8; a byte-order mark is
            // dropped, and anything that is not UTF-8 is read lossily.
            String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).into_owned()
        }
        Err(e) => {
            let mut a = Applied::default();
            a.path = Some(path.clone());
            a.problems.push(format!("{}: cannot be read: {e}", path.display()));
            return a;
        }
    };
    let mut applied = apply_text(
        &text,
        &|name| std::env::var(name).ok(),
        &mut |name, value| {
            // SAFETY: `main` calls this before any other thread of ours
            // exists (`larp_tracy::wait_for_profiler` and the engine's
            // threads come after), and nothing else in the process reads or
            // writes the environment concurrently; a reader that starts
            // later sees what this set, which is the point.
            unsafe { std::env::set_var(name, value) };
        },
    );
    applied.path = Some(path);
    applied
}

/// The budget `run` is to pass as `--stream-budget` when neither the command
/// line nor the launch asked for one: `LARP_STREAM_BUDGET=<MB>` from the file
/// or the environment. A number at or above the title's own changes nothing
/// (the pager says so and keeps the title's), so a launcher can write it
/// unconditionally.
pub fn stream_budget() -> Option<u64> {
    std::env::var("LARP_STREAM_BUDGET").ok().and_then(|v| v.trim().parse::<u64>().ok()).filter(|mb| *mb > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, env: &[(&str, &str)]) -> (Applied, BTreeMap<String, String>) {
        let mut got = BTreeMap::new();
        let env = env.to_vec();
        let a = apply_text(
            text,
            &|name| env.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_owned()),
            &mut |name, value| {
                got.insert(name.to_owned(), value.to_owned());
            },
        );
        (a, got)
    }

    #[test]
    fn reads_names_and_values() {
        let (a, got) = run("LARP_STREAM_BUDGET=3600\nLARP_SHADER_OPT=-O3\n", &[]);
        assert!(a.problems.is_empty());
        assert_eq!(got["LARP_STREAM_BUDGET"], "3600");
        assert_eq!(got["LARP_SHADER_OPT"], "-O3");
    }

    #[test]
    fn comments_and_blank_lines_are_skipped() {
        let (a, got) = run("; a note\n\n  # another\nLARP_CORES=6 ; trailing\n", &[]);
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        assert_eq!(got["LARP_CORES"], "6");
    }

    #[test]
    fn the_environment_wins_unless_forced() {
        let (_, got) = run("LARP_CORES=6\n!LARP_VIEW_LIMIT=220\n", &[("LARP_CORES", "8")]);
        assert!(!got.contains_key("LARP_CORES"));
        assert_eq!(got["LARP_VIEW_LIMIT"], "220");
    }

    #[test]
    fn a_name_that_is_not_ours_is_refused() {
        let (a, got) = run("PATH=C:\\x\nLARP_X=1\n", &[]);
        assert_eq!(a.problems.len(), 1);
        assert!(got.contains_key("LARP_X"));
    }

    #[test]
    fn the_budget_parses_and_zero_means_none() {
        // SAFETY: a test binary's threads are not touching these names.
        unsafe {
            std::env::set_var("LARP_STREAM_BUDGET", "3600");
        }
        assert_eq!(stream_budget(), Some(3600));
        // SAFETY: as above.
        unsafe {
            std::env::set_var("LARP_STREAM_BUDGET", "0");
        }
        assert_eq!(stream_budget(), None);
        // SAFETY: as above.
        unsafe {
            std::env::set_var("LARP_STREAM_BUDGET", " default ");
        }
        assert_eq!(stream_budget(), None);
        // SAFETY: as above.
        unsafe {
            std::env::remove_var("LARP_STREAM_BUDGET");
        }
    }
}

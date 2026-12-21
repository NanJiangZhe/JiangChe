//! Start/stop management for the keyboard-and-mouse mapper (`bin\jiangche-mnk.exe`).
//!
//! The engine natively supports only controllers (SDL gamepad + XInput), so keyboard and mouse
//! input goes through a virtual Xbox controller. The launcher spawns this helper alongside
//! Launch Game, and it exits automatically a few seconds after the game closes, leaving no stray
//!
//! process and requiring no manual setup.
//! Bindings live in `engine-home\bindings.ini`, shared with the engine and the launcher panel.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Executable name (matches the `[[bin]]` target in `crates/jiangche-mnk`).
pub const EXE: &str = "jiangche-mnk.exe";

/// Its location inside the package: `bin\`.
pub fn path_in(package: &Path) -> PathBuf {
    package.join("bin").join(EXE)
}

/// Whether it is present in the package (may be absent in older builds or if removed).
pub fn present(package: &Path) -> bool {
    path_in(package).is_file()
}

/// Spawns the helper, writing output to `engine-home\logs\jiangche-mnk.log`; returns `None` if missing.
pub fn start(package: &Path) -> Option<Child> {
    let exe = path_in(package);
    if !exe.is_file() {
        return None;
    }
    let logs = package.join("engine-home").join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let log = std::fs::File::create(logs.join("jiangche-mnk.log")).ok();
    let err = std::fs::File::create(logs.join("jiangche-mnk.err")).ok();
    let mut cmd = Command::new(&exe);
    cmd.current_dir(exe.parent().unwrap_or(package))
        .stdin(Stdio::null());
    // Suppress the console window when spawned from the launcher.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Some(f) = log {
        cmd.stdout(Stdio::from(f));
    } else {
        cmd.stdout(Stdio::null());
    }
    if let Some(f) = err {
        cmd.stderr(Stdio::from(f));
    } else {
        cmd.stderr(Stdio::null());
    }
    cmd.spawn().ok()
}

/// Tracks the spawned helper so it is stopped when the launcher exits.
pub struct Running(Option<Child>);

impl Running {
    pub fn none() -> Running {
        Running(None)
    }

    /// Starts a helper instance (skips if missing).
    pub fn spawn(package: &Path) -> Running {
        Running(start(package))
    }

    /// Reaps the process if it has already exited.
    pub fn poll(&mut self) {
        if let Some(child) = self.0.as_mut()
            && let Ok(Some(_)) = child.try_wait()
        {
            self.0 = None;
        }
    }

    /// Stops the helper immediately (used when cancelling a launch).
    pub fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_bins_exe() {
        let p = path_in(Path::new(r"E:\JiangChe GTA VI"));
        assert!(p.ends_with(r"bin\jiangche-mnk.exe"), "{p:?}");
    }

    #[test]
    fn nothing_to_start_in_an_empty_package() {
        let dir = std::env::temp_dir().join("jiangche-mnk-absent");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!present(&dir));
        assert!(start(&dir).is_none());
    }
}

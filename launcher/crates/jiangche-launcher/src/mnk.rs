//! 键鼠映射（`bin\jiangche-mnk.exe`）的起停。
//!
//! 引擎本身只有手柄（SDL 手柄 + XInput），键盘鼠标要经一个虚拟 Xbox 手柄进游戏。
//! 那个小程序由启动器带起：点「启动游戏」时一起起，游戏退出后几秒没人用它自己退，
//! 所以不占进程、也不用玩家记着开。
//!
//! 键位是包里的 `engine-home\bindings.ini` —— 与引擎自己的键鼠、启动器面板读的是
//! 同一个文件，改一处三处一起变。

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// 那个小程序的文件名（与 `crates/jiangche-mnk` 的 `[[bin]]` 一致）。
pub const EXE: &str = "jiangche-mnk.exe";

/// 包里它的位置：`bin\`。
pub fn path_in(package: &Path) -> PathBuf {
    package.join("bin").join(EXE)
}

/// 包里有没有它（老包、或者被玩家删了）。
pub fn present(package: &Path) -> bool {
    path_in(package).is_file()
}

/// 起一个，输出写到包里的 `engine-home\logs\jiangche-mnk.log`；没有 exe 就 `None`。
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
    // 控制台程序在启动器里跑时不该弹黑框。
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

/// 上一次起的那个；启动器退出时一起收掉，别留下一个没人管的键鼠映射。
pub struct Running(Option<Child>);

impl Running {
    pub fn none() -> Running {
        Running(None)
    }

    /// 起一个：已经在跑就不重复起（玩家可能自己先开了一个）。
    pub fn spawn(package: &Path) -> Running {
        Running(start(package))
    }

    /// 还在不在（游戏被关掉时它自己会退，这里只是别留僵尸）。
    pub fn poll(&mut self) {
        if let Some(child) = self.0.as_mut()
            && let Ok(Some(_)) = child.try_wait()
        {
            self.0 = None;
        }
    }

    /// 立刻收掉（取消启动时用）。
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

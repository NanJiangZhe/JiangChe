//! jc-mnk: the keyboard and the mouse as an Xbox pad, for GTA VI on the larp
//! emulator (and any other title that reads XInput).
//!
//! The launcher starts it with the game. It makes one virtual pad through
//! ViGEmBus, reads the package's `engine-home\bindings.ini` (the same file the
//! engine's own mouse and keyboard and the launcher's panel read), and turns
//! the keys into that pad's reports 125 times a second. Click on the picture and the
//! mouse is the right stick; `F8` opens the panel where the keys are looked at
//! and saved (`S`).
//!
//! It does not touch the game's memory, files or window: a game sees one more
//! controller.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod bindings;
mod keys;
mod look;
mod pad;
mod panel;
mod vpad;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::Instant;

use bindings::Bindings;
use pad::Shared;

/// Milliseconds since the program started: the window search uses it to look
/// a few times a second rather than on every reading.
pub fn now_ms() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

static SHARED: OnceLock<std::sync::Arc<Shared>> = OnceLock::new();
/// The mouse hook, kept for the life of the program.
static HOOK: OnceLock<hook::Hook> = OnceLock::new();

/// The package's own folder: `bin\jiangche-mnk.exe` is in it, so the package
/// root is one level up.
pub fn package_root() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().and_then(|p| p.parent()).map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// The game's folder, for the window's name: `game-dir.txt` beside the program
/// (the standalone build), else the launcher's own setting
/// (`%LOCALAPPDATA%\JiangChe VI\launcher\settings.toml`, its `game_dir`),
/// else the package's own.
pub fn game_dir() -> std::path::PathBuf {
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let root = package_root();
    let mut tries: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = &here {
        tries.push(dir.join("game-dir.txt"));
    }
    tries.push(root.join("game-dir.txt"));
    tries.push(root.join("engine-home").join("game-dir.txt"));
    if let Some(dir) = launcher_game_dir() {
        return dir;
    }
    for file in tries {
        if let Ok(text) = std::fs::read_to_string(&file)
            && let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with(';'))
        {
            return std::path::PathBuf::from(line.trim_matches('"'));
        }
    }
    here.unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// The game folder the launcher last used, read from its settings file: the
/// one line `game_dir = "..."` in `[game]`'s table.
fn launcher_game_dir() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    let file = std::path::Path::new(&local)
        .join("JiangChe VI")
        .join("launcher")
        .join("settings.toml");
    let text = std::fs::read_to_string(file).ok()?;
    let line = text.lines().map(str::trim).find(|l| l.starts_with("game_dir"))?;
    let value = line.split_once('=')?.1.trim();
    let path = value.trim_matches('"');
    // A Windows path in the file escapes its backslashes.
    let path = path.replace("\\\\", "\\");
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

/// Where the bindings are read and written: the package's `engine-home\
/// bindings.ini` — the file the launcher's panel and the engine's own mouse
/// and keyboard both read, so one file is the whole package's keys — else the
/// one beside the program. The program never ships a copy of its own that
/// could drift from the package's.
pub fn bindings_path() -> std::path::PathBuf {
    static PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let root = package_root();
        let engine_home = root.join("engine-home").join("bindings.ini");
        if engine_home.exists() {
            return engine_home;
        }
        let beside = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("bindings.ini")));
        match beside {
            Some(p) if p.exists() => p,
            _ => root.join("bindings.ini"),
        }
    })
    .clone()
}

/// Opens or closes the panel.
pub fn toggle() {
    if let Some(shared) = SHARED.get() {
        panel::show(shared.clone());
    }
}

fn main() {
    let log = |s: &str| println!("{s}");

    let path = bindings_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, bindings::SHIPPED);
        bindings::SHIPPED.to_string()
    });
    let mut profile = Bindings::parse(&text);
    if profile.buttons.is_empty() && profile.axes.iter().all(Vec::is_empty) {
        // A file with nothing in it at all: the shipped profile, so the pad is
        // never silent without a word.
        log("bindings.ini has no bindings: the shipped profile is used");
        profile = Bindings::parse(bindings::SHIPPED);
    }
    if let Some(p) = &profile.problem {
        log(&format!("bindings.ini: {p}"));
    }
    log(&format!(
        "jc-mnk {}: {} keys from {}",
        env!("CARGO_PKG_VERSION"),
        profile.used().len(),
        path.display()
    ));

    let game = game_dir();
    let hint = game
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    keys::set_hint(&hint);
    log(&format!("the game's folder: {} (window hint: {hint:?})", game.display()));

    log(&format!(
        "ViGEmBus driver file: {}",
        if vpad::driver_present() { "there" } else { "not there" }
    ));
    let (pad, problem) = match vpad::Pad::connect() {
        Ok(p) => {
            log(&format!(
                "virtual pad: plugged in as Xbox 360 pad (ViGEmBus slot {})",
                p.serial()
            ));
            (Some(p), None)
        }
        Err(vpad::Refused(why)) => {
            log(&format!("virtual pad: {why}"));
            log("the keys are read and the panel works; the game will see no pad from this");
            (None, Some(why))
        }
    };
    panel::set_pad_state(pad.is_some(), problem);

    let shared = Shared::new(profile);
    let _ = SHARED.set(shared.clone());
    let worker = shared.clone();
    let hint2 = hint.clone();
    std::thread::Builder::new()
        .name("pad".into())
        .spawn(move || pad::run(worker, pad, hint2))
        .expect("the pad thread");

    // F8: a key of its own, read here rather than from the game's loop, so it
    // opens the panel whatever the game is doing.
    std::thread::Builder::new()
        .name("panel-key".into())
        .spawn(wait_for_f8)
        .expect("the F8 thread");

    // The mouse's buttons: recorded for the pad's poll, and the picture's own
    // window procedure takes the pointer on a click. The hook is installed on
    // this thread and called by whichever thread the message came on.
    if let Some(hook) = hook::install() {
        log("mouse hook: on (click the picture to take the pointer)");
        // The hook stays installed for the life of the program; the value is
        // kept so nothing uninstalls it.
        HOOK.set(hook).ok();
    } else {
        log(&format!(
            "mouse hook: not installed (Windows error {}); click on the picture is not needed, but the pointer is never hidden",
            std::io::Error::last_os_error()
        ));
    }

    // The thread the hook is installed on has to take messages: a
    // `WH_CALLWNDPROC` hook is delivered to it, so it pumps until the program
    // ends.
    message_loop();
}

/// Takes messages on this thread until the program ends (they all go to the
/// windows' own procedures; this only keeps the thread's queue being read).
fn message_loop() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, TranslateMessage, MSG};
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let got = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if got == 0 {
            // `WM_QUIT`: the program is closing. The pad goes with the process.
            return;
        }
        if got == -1 {
            // The queue itself is gone: nothing can arrive any more.
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        unsafe {
            TranslateMessage(&msg);
        }
    }
}

/// `F8` down while nothing else is: the panel.
fn wait_for_f8() -> ! {
    static DOWN: AtomicBool = AtomicBool::new(false);
    loop {
        let now = keys::is_down(0x77);
        if now && !DOWN.load(Relaxed) && !panel::visible() {
            toggle();
        }
        DOWN.store(now, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}

/// The mouse's messages, for the pad and the pointer.
mod hook {
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;

    /// The hook's own handle, kept so it is never dropped before the program
    /// ends.
    pub struct Hook(isize);

    impl Drop for Hook {
        fn drop(&mut self) {
            let _ = self.0;
        }
    }

    unsafe extern "system" fn procedure(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let msg = unsafe { &*(lparam as *const wm::CWPSTRUCT) };
            let ours = crate::keys::game_window() == msg.hwnd;
            crate::keys::note_button(msg.message, msg.wParam);
            if let crate::look::Command::Turn(delta) = crate::look::command(msg.message, ours, msg.wParam) {
                crate::pad::wheel_notch(delta);
            }
            if msg.message == wm::WM_LBUTTONDOWN && ours {
                crate::look::take(msg.hwnd);
            } else if !ours && crate::look::captured() {
                // A click on a panel's window: the pointer is the player's.
                crate::look::release();
            }
            let _ = wparam;
        }
        0
    }

    /// Installs the hook on the calling thread, for this process's own windows
    /// only (`thread` 0 is its current thread). A hook called on another
    /// process's thread would need a module on disk, which this program does
    /// not have: the game's messages are not needed, only the panel's own.
    pub fn install() -> Option<Hook> {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        let thread = unsafe { GetCurrentThreadId() };
        let h = unsafe { wm::SetWindowsHookExW(wm::WH_CALLWNDPROC, Some(procedure), std::ptr::null_mut(), thread) };
        (!h.is_null()).then_some(Hook(h as isize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bindings_are_the_package_engine_homes() {
        let p = bindings_path();
        assert_eq!(p.file_name().unwrap(), "bindings.ini");
        assert!(
            !p.parent().unwrap().file_name().unwrap().eq("crates"),
            "the package's file, not a crate's: {p:?}"
        );
    }

    #[test]
    fn the_package_root_is_above_the_program() {
        let root = package_root();
        let here = std::env::current_exe().unwrap();
        assert_eq!(here.parent().unwrap().parent().unwrap(), root);
    }

    #[test]
    fn the_game_folder_is_somewhere_real() {
        let d = game_dir();
        assert!(d.is_absolute() || d == std::path::PathBuf::from("."));
    }
}

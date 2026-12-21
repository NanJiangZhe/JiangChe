//! Key polling: which keys are down now, read the way the emulator reads them,
//! and which window is the game's.
//!
//! The mouse's buttons come from the window procedure (a down the poll can
//! race with is still seen) and from the asynchronous read; the keyboard from
//! the asynchronous read alone, as in the emulator this replaces. Letters are
//! read by their place on the keyboard when `LayoutLetters` is on: an AZERTY
//! player's forward key is where W is, not the key marked W.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VSC_TO_VK,
};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use crate::bindings::{WHEEL_DOWN, WHEEL_UP};

/// The mouse's button keys, as the file names them: the codes 1 to 6.
pub fn is_mouse_button(vk: u8) -> bool {
    (1..=6).contains(&vk)
}

/// The buttons the window procedure saw go down, one bit per code.
static LATCHED: AtomicU32 = AtomicU32::new(0);

/// Forgets every button: the focus is gone, so no release is coming.
pub fn forget_buttons() {
    LATCHED.store(0, Relaxed);
}

/// Records one mouse button message, for [`held`]. A press the 8 ms poll races
/// with is still seen, and the release is the real one rather than a queue's
/// read progress.
pub fn note_button(message: u32, wparam: usize) {
    // Each message its own branch, each with its own code: a `|` of two
    // patterns shares one arm, which is easy to read as one case too many.
    let code: (u32, bool) = match message {
        m if m == wm::WM_LBUTTONDOWN || m == wm::WM_LBUTTONDBLCLK => (1, true),
        m if m == wm::WM_LBUTTONUP => (1, false),
        m if m == wm::WM_RBUTTONDOWN => (2, true),
        m if m == wm::WM_RBUTTONUP => (2, false),
        m if m == wm::WM_MBUTTONDOWN => (4, true),
        m if m == wm::WM_MBUTTONUP => (4, false),
        // The high word of wparam: XBUTTON1 is Mouse4's code 5, XBUTTON2
        // Mouse5's 6.
        m if m == wm::WM_XBUTTONDOWN || m == wm::WM_XBUTTONUP => {
            let which = ((wparam >> 16) & 0xffff) as u16;
            (if which == 2 { 6u32 } else { 5u32 }, m == wm::WM_XBUTTONDOWN)
        }
        _ => return,
    };
    set_latched(code.0, code.1);
}

/// Sets or clears one button's bit in the latch.
fn set_latched(code: u32, down: bool) {
    debug_assert!(code < 32, "a button code past the latch: {code}");
    if down {
        LATCHED.fetch_or(1 << code, Relaxed);
    } else {
        LATCHED.fetch_and(!(1 << code), Relaxed);
    }
}

/// Whether `vk` is down now, as a plain read (no layout, no front test): the
/// panel's own key.
pub fn is_down(vk: u8) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// The keys of the letter row and the number row, by their place on a US
/// keyboard: (scan code, virtual key).
const PLACES: [(u8, u8); 36] = [
    (0x10, b'Q'), (0x11, b'W'), (0x12, b'E'), (0x13, b'R'), (0x14, b'T'), (0x15, b'Y'), (0x16, b'U'),
    (0x17, b'I'), (0x18, b'O'), (0x19, b'P'),
    (0x1E, b'A'), (0x1F, b'S'), (0x20, b'D'), (0x21, b'F'), (0x22, b'G'), (0x23, b'H'), (0x24, b'J'),
    (0x25, b'K'), (0x26, b'L'),
    (0x2C, b'Z'), (0x2D, b'X'), (0x2E, b'C'), (0x2F, b'V'), (0x30, b'B'), (0x31, b'N'), (0x32, b'M'),
    (0x02, b'1'), (0x03, b'2'), (0x04, b'3'), (0x05, b'4'), (0x06, b'5'), (0x07, b'6'), (0x08, b'7'),
    (0x09, b'8'), (0x0A, b'9'), (0x0B, b'0'),
];

/// A keyboard layout, as `GetKeyboardLayout` hands it out (`HKL`).
pub type Layout = *mut std::ffi::c_void;

/// No layout: every letter is its own code.
pub const NO_LAYOUT: Layout = std::ptr::null_mut();

/// The key code `vk` is at, in the layout of the game's window (`layout` is
/// `GetKeyboardLayout`'s handle): the code where the key marked with the letter
/// `vk` is, on a keyboard that prints something else there.
pub fn letter_in_layout(vk: u8, layout: Layout) -> u8 {
    if !vk.is_ascii_uppercase() || layout.is_null() {
        return vk;
    }
    for &(scan, letter) in &PLACES {
        if letter != vk {
            continue;
        }
        let mapped = unsafe { MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK, layout) } as u8;
        // The layout does not print this letter anywhere: keep the code.
        if mapped == 0 {
            return vk;
        }
        return mapped;
    }
    vk
}

/// The layout of the thread that owns `window`.
pub fn layout_of(window: HWND) -> Layout {
    unsafe { GetKeyboardLayout(wm::GetWindowThreadProcessId(window, std::ptr::null_mut())) }
}

/// The keys that are down, as the pad's poll sees them: `wheel` is the wheel's
/// pseudo key pressed at this reading, `layout` the keyboard's.
pub struct Keys {
    pub layout: Layout,
    pub wheel: Option<u8>,
    /// The letters are read by place (`LayoutLetters`).
    pub by_place: bool,
    /// The foreground window is the game's: a key held while another window is
    /// in front is not the game's.
    pub front: bool,
}

impl Keys {
    pub fn held(&self, vk: u8) -> bool {
        if !self.front {
            return false;
        }
        match vk {
            WHEEL_UP | WHEEL_DOWN => return self.wheel == Some(vk),
            _ => {}
        }
        let code = if self.by_place { letter_in_layout(vk, self.layout) } else { vk };
        let down = is_down(code);
        if is_mouse_button(code) {
            down || LATCHED.load(Relaxed) & (1 << u32::from(code)) != 0
        } else {
            down
        }
    }
}

// --- the game's window -----------------------------------------------------

static GAME: AtomicU32 = AtomicU32::new(0);
static FOUND_AT: AtomicU32 = AtomicU32::new(0);

/// What counts as the game's window: the biggest visible window of this
/// process that is not one of ours (`class` is a window class name).
pub fn is_game_window(window: HWND, class: &str) -> bool {
    if window.is_null() || !is_own_process(window) {
        return false;
    }
    if unsafe { wm::IsWindowVisible(window) } == 0 {
        return false;
    }
    // A panel's own window: a layered tool window with `JC_MNK` in its class.
    if class.to_ascii_uppercase().contains("JC_MNK") {
        return false;
    }
    if unsafe { wm::GetWindowLongPtrW(window, wm::GWL_EXSTYLE) } as u32 & wm::WS_EX_TOOLWINDOW != 0 {
        return false;
    }
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { wm::GetClientRect(window, &mut rect) } == 0 {
        return false;
    }
    rect.right - rect.left >= 320 && rect.bottom - rect.top >= 200
}

fn is_own_process(window: HWND) -> bool {
    let mut pid = 0u32;
    unsafe { wm::GetWindowThreadProcessId(window, &mut pid) };
    pid == std::process::id()
}

struct Find {
    /// The game's folder's name: the window the emulator made is titled after
    /// the game, so a window whose title or class holds it is the game's.
    hint: String,
    best: HWND,
    best_area: i64,
}

fn title_of(window: HWND) -> String {
    let n = unsafe { wm::GetWindowTextLengthW(window) };
    if n <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; n as usize + 1];
    let got = unsafe { wm::GetWindowTextW(window, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..got.max(0) as usize])
}

unsafe extern "system" fn enum_find(window: HWND, data: LPARAM) -> BOOL {
    let find = unsafe { &mut *(data as *mut Find) };
    if !is_own_process(window) {
        return 1;
    }
    let mut class = [0u16; 64];
    let n = unsafe { wm::GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    if !is_game_window(window, &class) {
        return 1;
    }
    let title = title_of(window).to_lowercase();
    // The emulator's own big picture window against a panel's or an overlay's:
    // a window named after the game's folder first, then the widest.
    let named = !find.hint.is_empty() && (title.contains(&find.hint) || class.to_lowercase().contains(&find.hint));
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { wm::GetClientRect(window, &mut rect) };
    let area = (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64;
    let score = area + if named { 1 << 40 } else { 0 };
    if score > find.best_area {
        find.best_area = score;
        find.best = window;
    }
    1
}

static HINT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The hint the game window's title carries, for [`game_window`] (its folder's
/// name, in lower case; empty: the widest window).
pub fn set_hint(folder: &str) {
    let mut h = HINT.lock().unwrap_or_else(|e| e.into_inner());
    *h = folder.to_lowercase();
}

/// The game's window: remembered once found, found again when it goes away.
pub fn game_window() -> HWND {
    let known = GAME.load(Relaxed) as HWND;
    if !known.is_null() && unsafe { wm::IsWindow(known) } != 0 && is_own_process(known) {
        return known;
    }
    let since = FOUND_AT.load(Relaxed);
    let ms = crate::now_ms();
    // Looking for a window that is not there yet is a walk of every window on
    // the desktop: a few times a second is enough, not on every reading.
    if since != 0 && ms.saturating_sub(since) < 500 {
        return std::ptr::null_mut();
    }
    FOUND_AT.store(ms.max(1), Relaxed);
    let mut find = Find {
        hint: HINT.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        best: std::ptr::null_mut(),
        best_area: 0,
    };
    unsafe { wm::EnumWindows(Some(enum_find), &mut find as *mut Find as LPARAM) };
    if !find.best.is_null() {
        GAME.store(find.best as u32, Relaxed);
    }
    find.best
}

/// Forgets the remembered window (it was recreated: a resolution change can).
#[allow(dead_code)]
pub fn forget_window() {
    GAME.store(0, Relaxed);
    FOUND_AT.store(0, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_buttons_are_the_six_codes() {
        assert!(is_mouse_button(1));
        assert!(is_mouse_button(6));
        assert!(!is_mouse_button(0));
        assert!(!is_mouse_button(7));
    }

    #[test]
    fn a_letter_off_the_place_table_stays_itself() {
        assert_eq!(letter_in_layout(b'Q', NO_LAYOUT), b'Q', "no layout: the code");
        assert_eq!(letter_in_layout(32, NO_LAYOUT), 32, "space is not a letter");
        assert_eq!(letter_in_layout(b'W', NO_LAYOUT), b'W');
    }

    #[test]
    fn buttons_latch_and_forget() {
        // The latch is one static for the whole program, and the tests run
        // side by side: a test that presses a button holds the same lock while
        // it reads, so the two cannot see each other's presses.
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        forget_buttons();
        note_button(wm::WM_LBUTTONDOWN, 0);
        assert_eq!(LATCHED.load(Relaxed) & 3, 2, "the left button is code 1, so its bit is 2");
        note_button(wm::WM_LBUTTONUP, 0);
        assert_eq!(LATCHED.load(Relaxed) & 3, 0, "and up again");
        // A real XBUTTONDOWN carries XBUTTON1 or XBUTTON2 in wparam's high
        // word: Mouse4's code is 5, Mouse5's 6.
        note_button(wm::WM_XBUTTONDOWN, 1 << 16);
        assert_ne!(LATCHED.load(Relaxed) & (1u32 << 5), 0, "XBUTTON1 is Mouse4's code, 5");
        note_button(wm::WM_XBUTTONDOWN, 2 << 16);
        assert_ne!(LATCHED.load(Relaxed) & (1u32 << 6), 0, "XBUTTON2 is Mouse5's code, 6");
        forget_buttons();
        assert_eq!(LATCHED.load(Relaxed), 0);
    }
}

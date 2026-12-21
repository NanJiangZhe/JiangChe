//! The settings panel: what is bound, what else could be, the reading right
//! now, and whether the pad is there. Its own window (a layered tool window,
//! so it is never in front of the game's picture in a list of the game's
//! windows) and its own thread, since the game's message loop is the
//! emulator's.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    RedrawWindow, RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW,
    BeginPaint, CreateFontW, CreateSolidBrush, EndPaint, FillRect, GetMonitorInfoW, InvalidateRect,
    MonitorFromWindow, SelectObject, SetBkMode, SetTextColor, TextOutW, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_BOLD, FW_NORMAL, HBRUSH, HDC, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PROOF_QUALITY, TRANSPARENT,
};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use crate::bindings::{key_name, Bindings, Control, AXES, BUTTONS};
use crate::pad::Shared;

const CLASS: &str = "JC_MNK_Panel";

// The panel's colours: dark, so it does not glare over a game at night.
const BG: COLORREF = rgb(20, 20, 24);
const TITLE: COLORREF = rgb(255, 255, 255);
const TEXT: COLORREF = rgb(205, 208, 215);
const DIM: COLORREF = rgb(130, 134, 142);
const HOT: COLORREF = rgb(255, 196, 60);
const GOOD: COLORREF = rgb(110, 210, 130);

const RECT_BLANK: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// What the panel does with a key it sees.
enum Act {
    Nothing,
    /// Open or close the capture (`F8` off: the panel is closed, the file read
    /// again on the way).
    Toggle,
    /// `Tab`: the focused column changes.
    Column,
    /// `Enter` on a control: it waits for one key to bind.
    Bind,
    /// `Delete`: the focused key, if one is focused, is unbound.
    Unbind,
    /// The key a control is waiting for.
    Take,
}

/// Which column the key list has the focus on (`Left`/`Right`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Buttons,
    Axes,
}

struct Panel {
    hwnd: HWND,
    /// The copy the panel edits, saved on `S` or when it closes.
    bindings: Bindings,
    /// The file's state at open, to notice a file read again: unsaved work
    /// keeps the close from throwing it away.
    dirty: bool,
    row: usize,
    side: Side,
    /// Waiting for one key to bind to this control.
    waiting: Option<Control>,
    /// The controls as they are listed: buttons, then the axes with a key.
    font_big: HGDIOBJ,
    font: HGDIOBJ,
    font_small: HGDIOBJ,
    brush: HBRUSH,
    /// The line under the title: the pad and the file, or what went wrong.
    status: String,
    status_good: bool,
}

impl Panel {
    fn controls(&self) -> Vec<Control> {
        let mut v: Vec<Control> = (0..BUTTONS.len()).map(Control::Button).collect();
        for i in 0..AXES.len() {
            // The look axes show only once bound: a file without them keeps
            // its list as short as before.
            if i < 6 || !self.bindings.axes[i].is_empty() {
                v.push(Control::Axis(i));
            }
        }
        v
    }

    fn keys_line(&self, c: Control) -> String {
        let keys = self.bindings.keys_of(c);
        if keys.is_empty() {
            return String::new();
        }
        keys.iter().map(|&k| key_name(k)).collect::<Vec<_>>().join(", ")
    }

    fn key_at(&self, text: &str, x: i32) -> Option<u8> {
        // Each key's own box, in the order the line prints them.
        let mut at = 0i32;
        for name in text.split(", ") {
            if name.is_empty() {
                break;
            }
            let w = (name.len() as i32) * 7 + 12;
            if x >= at && x < at + w {
                return crate::bindings::parse_key(name);
            }
            at += w;
        }
        None
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        let top = 86;
        let h = 20;
        let n = self.controls().len();
        if y < top {
            return None;
        }
        let row = ((y - top) / h) as usize;
        (row < n).then_some(row)
    }

    fn save(&mut self) -> bool {
        let text = self.bindings.to_file();
        match std::fs::write(crate::bindings_path(), text) {
            Ok(()) => {
                self.dirty = false;
                true
            }
            Err(e) => {
                self.status = format!("Could not write bindings.ini: {e}");
                self.status_good = false;
                false
            }
        }
    }

    fn act(&mut self, key: u32, down: bool) -> Act {
        if key as u8 == 0x76 {
            // F7: the pointer is the player's while the panel is open.
            if !down {
                return Act::Nothing;
            }
            return Act::Toggle;
        }
        if !down {
            return Act::Nothing;
        }
        let Some(c) = self.controls().get(self.row).copied() else {
            return Act::Nothing;
        };
        if let Some(want) = self.waiting {
            // Escape drops the wait without binding.
            if key == 0x1B {
                self.waiting = None;
                return Act::Nothing;
            }
            if let Some(vk) = vk_of(key) {
                self.bindings.bind(want, vk);
                self.waiting = None;
                if !self.save() {
                    // The panel says why in its status line.
                }
                return Act::Take;
            }
            return Act::Nothing;
        }
        match key {
            0x09 => {
                self.side = if self.side == Side::Buttons { Side::Axes } else { Side::Buttons };
                Act::Column
            }
            0x0D => {
                self.waiting = Some(c);
                Act::Bind
            }
            0x25 => {
                self.row = self.row.saturating_sub(1);
                Act::Column
            }
            0x27 => {
                if self.row + 1 < self.controls().len() {
                    self.row += 1;
                }
                Act::Column
            }
            0x26 => {
                self.row = self.row.saturating_sub(1);
                Act::Column
            }
            0x28 => {
                if self.row + 1 < self.controls().len() {
                    self.row += 1;
                }
                Act::Column
            }
            0x2E => {
                // The first key of the control: Delete takes one at a time,
                // the list shows what is left.
                if let Some(&k) = self.bindings.keys_of(c).first() {
                    self.bindings.unbind(c, k);
                    self.save();
                }
                Act::Unbind
            }
            0x53 => {
                self.save();
                Act::Nothing
            }
            _ => Act::Nothing,
        }
    }

    fn paint(&mut self) {
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mut rc = RECT_BLANK;
        unsafe { wm::GetClientRect(self.hwnd, &mut rc) };
        unsafe {
            FillRect(hdc, &rc, self.brush);
            SetBkMode(hdc, TRANSPARENT as i32);
        }
        let big = unsafe { SelectObject(hdc, self.font_big) };
        self.text(hdc, 16, 10, TITLE, "jc-mnk  —  keyboard and mouse as a virtual pad");
        unsafe { SelectObject(hdc, big) };

        let small = unsafe { SelectObject(hdc, self.font_small) };
        let colour = if self.status_good { GOOD } else { HOT };
        self.text(hdc, 16, 40, colour, &self.status);
        self.text(
            hdc,
            16,
            62,
            DIM,
            "F8 close   Tab column   Up/Down row   Enter bind a key   Delete unbind   S save   Esc cancel bind",
        );
        unsafe { SelectObject(hdc, small) };

        let normal = unsafe { SelectObject(hdc, self.font) };
        let controls = self.controls();
        let mut y = 86;
        for (i, c) in controls.iter().copied().enumerate() {
            let here = i == self.row;
            let label_colour = if here { TITLE } else { TEXT };
            let name = c.name();
            self.text(hdc, 16, y, if here { HOT } else { DIM }, &format!("{i:>2}"));
            self.text(hdc, 44, y, label_colour, name);
            let keys = self.keys_line(c);
            if self.waiting == Some(c) {
                self.text(hdc, 140, y, HOT, "press a key…  (Esc: cancel)");
            } else if keys.is_empty() {
                self.text(hdc, 140, y, DIM, "—");
            } else {
                self.text(hdc, 140, y, TEXT, &keys);
            }
            y += 20;
        }
        unsafe { SelectObject(hdc, normal) };
        unsafe { EndPaint(self.hwnd, &ps) };
    }

    fn text(&self, hdc: HDC, x: i32, y: i32, colour: COLORREF, s: &str) {
        unsafe { SetTextColor(hdc, colour) };
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe { TextOutW(hdc, x, y, wide.as_ptr(), wide.len() as i32) };
    }

    fn status_line(&mut self, pad_ok: bool, problem: Option<String>) {
        let file = crate::bindings_path();
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.status_good = pad_ok && problem.is_none();
        self.status = if let Some(p) = problem {
            format!("bindings.ini: {p}")
        } else if !pad_ok {
            "no virtual pad: the keys are read but the game sees none".to_string()
        } else {
            format!(
                "pad connected   {}   {} bindings   {} controls   readings {}/s",
                name,
                self.bindings.used().len(),
                self.controls().len(),
                "125"
            )
        };
    }
}

fn vk_of(key: u32) -> Option<u8> {
    let k = key as u8;
    // A key the file cannot name is not bound: the value stays readable.
    let named = crate::bindings::parse_key(&key_name(k)).is_some();
    (named && k > 0).then_some(k)
}

unsafe extern "system" fn wndproc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let panel = unsafe { wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) } as *mut Panel;
    match message {
        wm::WM_NCCREATE => {
            let cs = unsafe { &*(lparam as *const wm::CREATESTRUCTW) };
            unsafe { wm::SetWindowLongPtrW(hwnd, wm::GWLP_USERDATA, cs.lpCreateParams as isize) };
            return 1;
        }
        wm::WM_PAINT => {
            if let Some(p) = unsafe { panel.as_mut() } {
                p.paint();
            }
            return 0;
        }
        wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN | wm::WM_KEYUP => {
            if let Some(p) = unsafe { panel.as_mut() } {
                let down = message != wm::WM_KEYUP;
                match p.act(wparam as u32, down) {
                    Act::Toggle => {
                        crate::toggle();
                    }
                    Act::Column | Act::Bind | Act::Unbind | Act::Take => {
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                        return 0;
                    }
                    Act::Nothing => return 0,
                }
            }
            return 0;
        }
        wm::WM_LBUTTONDOWN => {
            if let Some(p) = unsafe { panel.as_mut() } {
                let x = (lparam & 0xffff) as i16 as i32;
                let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                let before = p.row;
                if let Some(row) = p.row_at(y) {
                    p.row = row;
                }
                let control = p.controls().get(p.row).copied();
                let line = control.map(|c| p.keys_line(c)).unwrap_or_default();
                unsafe { SetFocus(hwnd) };
                if let Some(c) = control {
                    if let Some(vk) = p.key_at(&line, x) {
                        // A key's own box takes it off.
                        p.bindings.unbind(c, vk);
                        p.save();
                    } else if before == p.row && x >= 140 && y >= 86 {
                        p.waiting = Some(c);
                    } else {
                        p.waiting = None;
                    }
                    p.side = match c {
                        Control::Button(_) => Side::Buttons,
                        Control::Axis(_) => Side::Axes,
                    };
                }
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            return 0;
        }
        wm::WM_CLOSE => {
            if let Some(p) = unsafe { panel.as_mut() } {
                if p.dirty {
                    p.save();
                }
            }
            crate::toggle();
            return 0;
        }
        wm::WM_DESTROY => return 0,
        _ => {}
    }
    unsafe { wm::DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn make_font(size: i32, bold: bool) -> HGDIOBJ {
    let face: Vec<u16> = "Segoe UI".encode_utf16().chain(std::iter::once(0)).collect();
    let weight = if bold { FW_BOLD } else { FW_NORMAL };
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            PROOF_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    }
}

static PANEL: std::sync::Mutex<Option<isize>> = std::sync::Mutex::new(None);

/// Shows the panel, or hides it: the game's window gets the keys and the
/// pointer back when it goes.
pub fn show(shared: Arc<Shared>) {
    let mut guard = PANEL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = *guard {
        let hwnd = h as HWND;
        unsafe {
            wm::ShowWindow(hwnd, wm::SW_HIDE);
            wm::DestroyWindow(hwnd);
        }
        *guard = None;
        shared.paused.store(false, Relaxed);
        // The game's window takes the front again, and with it the keys.
        let game = crate::keys::game_window();
        if !game.is_null() {
            unsafe { wm::SetForegroundWindow(game) };
        }
        return;
    }
    // A thread of its own: it pumps the panel's messages (and gets the keys),
    // which the program's own thread cannot do for it. The slot is taken here
    // (-1: being made) so a second press of F8 does not make a second panel.
    *guard = Some(-1);
    std::thread::Builder::new()
        .name("panel-ui".into())
        .spawn(move || open(shared))
        .expect("the panel's thread");
}

/// Makes the panel's window and pumps its messages until it is closed.
fn open(shared: Arc<Shared>) {
    let state = pad_state();
    let bindings = match std::fs::read_to_string(crate::bindings_path()) {
        Ok(text) => Bindings::parse(&text),
        Err(_) => {
            // No file yet: the shipped profile, written out once.
            let b = Bindings::parse(crate::bindings::SHIPPED);
            let _ = std::fs::write(crate::bindings_path(), b.to_file());
            b
        }
    };
    let mut panel = Box::new(Panel {
        hwnd: std::ptr::null_mut(),
        dirty: false,
        bindings,
        row: 0,
        side: Side::Buttons,
        waiting: None,
        font_big: make_font(20, true),
        font: make_font(15, false),
        font_small: make_font(13, false),
        brush: unsafe { CreateSolidBrush(BG) },
        status: String::new(),
        status_good: true,
    });
    panel.status_line(state.ok, state.problem);
    unsafe {
        let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let class: Vec<u16> = CLASS.encode_utf16().chain(std::iter::once(0)).collect();
        let mut wc: wm::WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<wm::WNDCLASSEXW>() as u32;
        wc.style = wm::CS_HREDRAW | wm::CS_VREDRAW;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.hCursor = wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW);
        wc.lpszClassName = class.as_ptr();
        wm::RegisterClassExW(&mut wc);
        let title: Vec<u16> = "jc-mnk  keyboard and mouse".encode_utf16().chain(std::iter::once(0)).collect();
        let game = crate::keys::game_window();
        let (x, y) = if game.is_null() {
            (100, 100)
        } else {
            let mut rc = RECT_BLANK;
            wm::GetClientRect(game, &mut rc);
            let monitor = MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut mi);
            let vw = mi.rcWork.right - mi.rcWork.left;
            let vh = mi.rcWork.bottom - mi.rcWork.top;
            let _ = rc;
            (mi.rcWork.left + (vw - 560) / 2, mi.rcWork.top + (vh - 520) / 2)
        };
        let hwnd = wm::CreateWindowExW(
            wm::WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            wm::WS_POPUP | wm::WS_CAPTION | wm::WS_SYSMENU,
            x,
            y,
            560,
            520,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            &*panel as *const Panel as *mut _,
        );
        if hwnd.is_null() {
            *PANEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return;
        }
        panel.hwnd = hwnd;
        shared.paused.store(true, Relaxed);
        // The pointer is the player's while the panel is open.
        crate::look::release();
        wm::ShowWindow(hwnd, wm::SW_SHOW);
        wm::SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN);
        *PANEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(hwnd as isize);
        // The window's messages, which include the keys: read until it closes.
        let mut msg: wm::MSG = std::mem::zeroed();
        while unsafe { wm::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                wm::TranslateMessage(&msg);
                wm::DispatchMessageW(&msg);
            }
        }
        // The box lives as long as the window: the window's own pointer to it
        // is what the procedure used, so it is not freed here.
        std::mem::forget(panel);
        *PANEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Whether the panel is on screen.
pub fn visible() -> bool {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The pad's connection as the panel's status line needs it, for the panel
/// created from another thread (`show` with the state it was made with).
#[derive(Clone, Default)]
pub struct PadState {
    pub ok: bool,
    pub problem: Option<String>,
}

static PAD_STATE: std::sync::Mutex<PadState> = std::sync::Mutex::new(PadState { ok: false, problem: None });

/// Remembers the pad's connection: `show` from here on uses it.
pub fn set_pad_state(ok: bool, problem: Option<String>) {
    *PAD_STATE.lock().unwrap_or_else(|e| e.into_inner()) = PadState { ok, problem };
}

/// The remembered pad state.
pub fn pad_state() -> PadState {
    PAD_STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

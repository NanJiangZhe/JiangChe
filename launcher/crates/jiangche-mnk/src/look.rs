//! Mouse look: the pointer is the player's until a click on the picture takes
//! it; from then it is hidden, the movement since the last reading is the right
//! stick (up positive), and the pointer goes back to the picture's middle after
//! each reading. A click on a panel's own window lets it go again, and so does
//! the game window losing the front.
//!
//! The stick is smoothed over a few readings the way the emulator's own mouse
//! does it, so a fast flick reaches the end of the stick and then decays: the
//! game turns at a rate, not in steps.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// How much of the previous stick value one more reading keeps.
const KEEP: f32 = 0.80;
/// Stick per pixel over one 8 ms reading: 1000 pixels a second is the stick
/// at its end at sensitivity 1.
const GAIN: f32 = 0.16;
/// The reading interval the sensitivity is counted over.
const STEP_MS: f32 = 8.0;
/// No movement for this long and the stick goes back to its middle: a still
/// pointer is not a slow turn.
const REST_MS: u128 = 40;
/// The stick's own low end, where the game's dead zone would swallow it: a
/// small movement is pushed past it in the direction it went.
const DEAD_ZONE: f32 = 0.24;

/// Where the pointer is, relative to the picture's middle, and whether it was
/// taken. Written by the pad thread, read by the panel and the hook.
static CAPTURED: AtomicU32 = AtomicU32::new(0);

/// Whether the pointer is the game's right now.
pub fn captured() -> bool {
    CAPTURED.load(Relaxed) != 0
}

/// The state of the look, kept on the pad thread.
pub struct Look {
    stick: [f32; 2],
    last_motion: Option<Instant>,
    last_read: Option<Instant>,
    /// The pointer was not in the picture when the picture took it (the first
    /// click after a switch from another window): its first jump is dropped.
    settled: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            stick: [0.0; 2],
            last_motion: None,
            last_read: None,
            settled: false,
        }
    }
}

/// Takes the pointer if it is over the picture, and gives the picture's middle
/// back as where the pointer was put.
pub fn take(window: HWND) -> bool {
    if window.is_null() {
        return false;
    }
    let showed = unsafe { wm::ShowCursor(0) };
    // ShowCursor counts up and down from a starting count of 0 in a console
    // program: hide until it says hidden.
    if showed >= 0 {
        unsafe { wm::ShowCursor(0) };
    }
    CAPTURED.store(1, Relaxed);
    recenter(window, true);
    true
}

/// Lets the pointer go: the panel wants it, or the game is not in front.
pub fn release() {
    if CAPTURED.swap(0, Relaxed) != 0 {
        unsafe {
            while wm::ShowCursor(1) < 0 {}
        }
    }
}

/// Puts the pointer in the picture's middle without touching the capture
/// state. `first`: whether the pointer may be pulled in from anywhere (a click
/// on the picture) or only from inside it (a game window that just came back).
fn recenter(window: HWND, first: bool) -> Option<[i32; 2]> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut cursor = POINT { x: 0, y: 0 };
    unsafe {
        if wm::GetClientRect(window, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let mut tl = POINT { x: 0, y: 0 };
        let mut br = POINT {
            x: rect.right,
            y: rect.bottom,
        };
        if ClientToScreen(window, &mut tl) == 0 || ClientToScreen(window, &mut br) == 0 {
            return None;
        }
        if wm::GetCursorPos(&mut cursor) == 0 {
            return None;
        }
        let inside = cursor.x >= tl.x && cursor.x < br.x && cursor.y >= tl.y && cursor.y < br.y;
        if !inside && !first {
            return None;
        }
        let middle = POINT {
            x: tl.x + (br.x - tl.x) / 2,
            y: tl.y + (br.y - tl.y) / 2,
        };
        let delta = [cursor.x - middle.x, cursor.y - middle.y];
        if delta != [0, 0] && wm::SetCursorPos(middle.x, middle.y) == 0 {
            return None;
        }
        Some(delta)
    }
}

impl Look {
    /// Forgets the stick (the panel is open, or the pointer is loose).
    pub fn rest(&mut self) {
        self.stick = [0.0; 2];
        self.last_motion = None;
        self.settled = false;
    }

    /// One reading of the pointer: the right stick it makes, -1 to 1, up
    /// positive.
    pub fn read(&mut self, window: HWND, sensitivity: f32) -> [f32; 2] {
        let now = Instant::now();
        let elapsed = self.last_read.map_or(Duration::from_millis(8), |t| now.duration_since(t));
        self.last_read = Some(now);
        if !captured() {
            self.stick = [0.0; 2];
            return [0.0; 2];
        }
        let moved = recenter(window, !self.settled);
        let delta = match moved {
            Some(d) => {
                self.settled = true;
                d
            }
            // The pointer is outside the picture and was not put back: the
            // window is being dragged or the pointer is on another screen.
            None => [0, 0],
        };
        if delta != [0, 0] {
            self.last_motion = Some(now);
        }
        if self.last_motion.is_none_or(|t| now.duration_since(t).as_millis() >= REST_MS) {
            self.stick = [0.0; 2];
            return [0.0; 2];
        }
        let scale = sensitivity / (elapsed.as_secs_f32() * 1000.0 / STEP_MS);
        for (v, d) in self.stick.iter_mut().zip([delta[0] as f32, -(delta[1] as f32)]) {
            *v = (*v * KEEP + d * GAIN * scale).clamp(-1.0, 1.0);
        }
        let length = self.stick[0].hypot(self.stick[1]);
        if length <= 0.001 {
            return [0.0; 2];
        }
        let gain = (DEAD_ZONE + (1.0 - DEAD_ZONE) * length.min(1.0)) / length;
        [self.stick[0] * gain, self.stick[1] * gain]
    }
}

/// The command a message to the window procedure stands for, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// The left button went down on the picture: take the pointer.
    Take,
    /// A panel window was clicked: let the pointer go.
    Release,
    /// The wheel turned by `delta` (positive: away from the player).
    Turn(i32),
    None,
}

/// What to do about one message (`WM_MOUSEWHEEL`'s high word is the delta),
/// and whether it came to the picture's own window (`ours`).
pub fn command(message: u32, ours: bool, wparam: usize) -> Command {
    match message {
        wm::WM_LBUTTONDOWN if ours => Command::Take,
        wm::WM_LBUTTONDOWN if !ours => Command::Release,
        wm::WM_MOUSEWHEEL if ours => Command::Turn(((wparam >> 16) & 0xffff) as u16 as i16 as i32),
        _ => Command::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_table() {
        assert_eq!(command(wm::WM_LBUTTONDOWN, true, 0), Command::Take);
        assert_eq!(command(wm::WM_LBUTTONDOWN, false, 0), Command::Release);
        // A notch away from the player is 120 in the high word.
        assert_eq!(command(wm::WM_MOUSEWHEEL, true, 120 << 16), Command::Turn(120));
        assert_eq!(command(wm::WM_MOUSEWHEEL, true, (-120i32 as u32 as usize) << 16), Command::Turn(-120));
        assert_eq!(command(wm::WM_MOUSEMOVE, true, 0), Command::None);
    }

    #[test]
    fn the_stick_is_still_without_the_capture() {
        let mut look = Look::default();
        assert_eq!(look.read(std::ptr::null_mut(), 1.0), [0.0, 0.0]);
    }
}

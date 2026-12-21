//! The pad thread: 8 ms readings, the pointer's look, the wheel, the pad's report.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use crate::bindings::{Bindings, Report};
use crate::keys::{self, Keys};
use crate::look::Look;
use crate::vpad::Pad;

/// The reading interval: 125 readings a second, the rate the emulator's own
/// mouse polls at.
pub const STEP: Duration = Duration::from_millis(8);
/// One wheel notch presses its key this long, then lets go for `GAP`.
const WHEEL_PULSE: Duration = Duration::from_millis(70);
const WHEEL_GAP: Duration = Duration::from_millis(40);
/// Notches waiting behind each other, at most: a wild spin is not played back
/// for seconds.
const WHEEL_QUEUE_MAX: usize = 8;

/// The wheel as two keys: a notch has no held state, so each is one short
/// press.
#[derive(Default)]
pub struct Wheel {
    rest: i32,
    queue: std::collections::VecDeque<u8>,
    now: Option<(u8, Instant)>,
    free_at: Option<Instant>,
}

impl Wheel {
    /// A wheel with nothing in it, for the static above.
    const EMPTY: Wheel = Wheel {
        rest: 0,
        queue: std::collections::VecDeque::new(),
        now: None,
        free_at: None,
    };
}

impl Wheel {
    /// Takes one notch in (`up`): a wheel delta's sign says the direction.
    pub fn notch(&mut self, up: bool) {
        if self.queue.len() < WHEEL_QUEUE_MAX {
            self.queue.push_back(if up { crate::bindings::WHEEL_UP } else { crate::bindings::WHEEL_DOWN });
        }
    }

    /// Takes a wheel delta (positive: away from the player, up), for a message
    /// that carries one (`WM_MOUSEWHEEL`'s 120 per notch).
    pub fn scroll(&mut self, delta: i32) {
        if delta != 0 && self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        self.rest = self.rest.saturating_add(delta);
        let n = (self.rest / 120).unsigned_abs() as usize;
        self.rest %= 120;
        for _ in 0..n {
            self.notch(self.rest >= 0);
        }
    }

    /// The pseudo key pressed now, if any.
    fn poll(&mut self, now: Instant) -> Option<u8> {
        if let Some((key, until)) = self.now {
            if now < until {
                return Some(key);
            }
            self.now = None;
            self.free_at = Some(until + WHEEL_GAP);
        }
        if self.free_at.is_none_or(|t| now >= t)
            && let Some(key) = self.queue.pop_front()
        {
            self.now = Some((key, now + WHEEL_PULSE));
            return Some(key);
        }
        None
    }
}

/// What the pad thread shares with the panel.
pub struct Shared {
    pub bindings: Mutex<Bindings>,
    /// The panel is open: the pointer is the player's, and the pad is still.
    pub paused: AtomicBool,
    /// The reading in force, for the panel's live view of it.
    pub last: Mutex<Report>,
    /// Readings made, and readings sent to the pad.
    pub readings: std::sync::atomic::AtomicU64,
    pub sends: std::sync::atomic::AtomicU64,
}

impl Shared {
    pub fn new(bindings: Bindings) -> Arc<Shared> {
        Arc::new(Shared {
            bindings: Mutex::new(bindings),
            paused: AtomicBool::new(false),
            last: Mutex::new(Report::default()),
            readings: Default::default(),
            sends: Default::default(),
        })
    }
}

/// The wheel every reading takes its press from.
static WHEEL: std::sync::Mutex<Wheel> = std::sync::Mutex::new(Wheel::EMPTY);

/// A notch of the wheel from a message, in (positive: away from the player).
pub fn wheel_notch(delta: i32) {
    WHEEL.lock().unwrap_or_else(|e| e.into_inner()).scroll(delta);
}

/// Runs until the process ends. `pad` is `None` when there is no virtual pad:
/// the readings are still made, for the panel and the log.
pub fn run(shared: Arc<Shared>, mut pad: Option<Pad>, hint: String) {
    keys::set_hint(&hint);
    let mut look = Look::default();
    let mut sent = Report::default();
    let mut last_window: HWND = std::ptr::null_mut();
    loop {
        let started = Instant::now();
        let window = keys::game_window();
        let bindings = shared.bindings.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let front = !window.is_null()
            && unsafe { wm::GetForegroundWindow() } == window
            && !shared.paused.load(Relaxed);
        if window != last_window {
            if !last_window.is_null() {
                look.rest();
                crate::look::release();
            }
            last_window = window;
        }
        let report = if front {
            let spin = WHEEL.lock().unwrap_or_else(|e| e.into_inner()).poll(started);
            let held = Keys {
                layout: keys::layout_of(window),
                wheel: spin,
                by_place: bindings.layout_letters,
                front: true,
            };
            let look_now = look.read(window, bindings.sensitivity);
            bindings.reading(&|vk| held.held(vk), look_now)
        } else {
            look.rest();
            *WHEEL.lock().unwrap_or_else(|e| e.into_inner()) = Wheel::default();
            Report::default()
        };
        if !front && crate::look::captured() {
            // Another window is in front: the pointer is the player's again.
            crate::look::release();
        }
        *shared.last.lock().unwrap_or_else(|e| e.into_inner()) = report;
        shared.readings.fetch_add(1, Relaxed);
        // A reading that changes nothing is not sent: the game sees one report
        // per change, not 125 a second of the same one.
        if let Some(p) = pad.as_mut()
            && report.differs(&sent)
        {
            p.send(&report);
            sent = report;
            shared.sends.fetch_add(1, Relaxed);
        }
        let spent = started.elapsed();
        if spent < STEP {
            std::thread::sleep(STEP - spent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::WHEEL_UP;

    #[test]
    fn a_notch_is_one_press_then_a_gap() {
        let mut w = Wheel::default();
        let t0 = Instant::now();
        w.notch(true);
        assert_eq!(w.poll(t0), Some(WHEEL_UP));
        assert_eq!(w.poll(t0 + Duration::from_millis(10)), Some(WHEEL_UP), "held");
        assert_eq!(w.poll(t0 + Duration::from_millis(WHEEL_PULSE.as_millis() as u64 + 1)), None, "gap");
        assert_eq!(w.poll(t0 + WHEEL_PULSE + WHEEL_GAP), None, "queue empty");
    }

    #[test]
    fn notches_queue_up_to_the_cap() {
        let mut w = Wheel::default();
        for _ in 0..20 {
            w.notch(true);
        }
        assert_eq!(w.queue.len(), WHEEL_QUEUE_MAX);
    }

    #[test]
    fn a_wheel_delta_counts_notches() {
        let mut w = Wheel::default();
        w.scroll(240);
        assert_eq!(w.queue.len(), 2);
        w.scroll(-240);
        assert_eq!(w.queue.len(), 4, "two more notches down");
    }
}

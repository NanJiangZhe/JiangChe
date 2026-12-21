//! Controller detection: checks whether any of the four XInput slots is occupied.
//!
//! Used only to show a status line in Settings ("Controller detected" / "No controller detected").
//! One of the most common player questions is "why isn't my controller working?" - showing directly
//! whether the engine can see the controller helps more than any documentation.
//!
//! The engine reads the same XInput API (`victory-hle/src/modules/gameinput.rs`), so this matches
//! in-game behavior; the only mismatch is HID-only controllers (such as PS4/PS5) that do not appear
//! in XInput.

/// Connected controller label, or `None` if all four slots are empty.
pub fn connected() -> Option<String> {
    platform::connected()
}

#[cfg(windows)]
mod platform {
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;
    use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

    /// Background-polled XInput cache so `XInputGetState` can never stall the UI thread.
    pub fn connected() -> Option<String> {
        static CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| {
            let m = Mutex::new(None);
            std::thread::spawn(|| {
                loop {
                    let mut found = None;
                    for slot in 0..4u32 {
                        let mut state = XINPUT_STATE::default();
                        if unsafe { XInputGetState(slot, &mut state) } == 0 {
                            found = Some(format!("XInput Slot {}", slot + 1));
                            break;
                        }
                    }
                    if let Some(c) = CACHE.get()
                        && let Ok(mut guard) = c.lock()
                    {
                        *guard = found;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
            m
        });
        cache.lock().ok().and_then(|g| g.clone())
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn connected() -> Option<String> {
        None
    }
}

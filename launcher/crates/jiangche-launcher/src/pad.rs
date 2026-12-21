//! 手柄探测：XInput 的四个槽位里有没有东西。
//!
//! 只用来在设置里说一句话（「已检测到手柄」/「没检测到手柄」）。玩家最常见的疑问就是
//! 「手柄不能用」——先把「引擎看不看得见你的手柄」这件事直接摆在他面前，比任何文档都管用。
//!
//! 引擎读的是同一套 XInput（`victory-hle/src/modules/gameinput.rs`），所以这里的结论和游戏里
//! 是一致的；不一致只剩一种情况：手柄是 PS4/PS5 那种走 HID 的，XInput 里本来就没有。

/// 手柄的名字，`None` = 四个槽位都空。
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
                            found = Some(format!("XInput 槽位 {}", slot + 1));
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

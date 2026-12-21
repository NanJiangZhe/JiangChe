//! The keys of `bindings.ini`, read the way the emulator that ships one reads
//! them: the same names, the same defaults, the same `#` comments. A player's
//! file that worked there works here.

use std::collections::BTreeSet;

/// The gamepad's buttons, in one order for the file, the panel and the pad's
/// report.
pub const BUTTONS: [&str; 14] = [
    "A", "B", "X", "Y", "LB", "RB", "LS", "RS", "Menu", "View", "DpadUp", "DpadDown", "DpadLeft", "DpadRight",
];

/// What a line of the file can name on its right: the axes, in order.
pub const AXES: [&str; 10] = [
    "LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp", "LookLeft", "LookRight", "LookDown", "LookUp",
];

/// The mouse wheel as two keys of its own. No keyboard has these codes (both
/// unassigned, above the mouse's 1 to 6), so a wheel notch cannot collide with
/// a key a player bound.
pub const WHEEL_UP: u8 = 0x0E;
pub const WHEEL_DOWN: u8 = 0x0F;

/// Which control a name is, for the panel's one list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Control {
    Button(usize),
    Axis(usize),
}

impl Control {
    pub fn name(&self) -> &'static str {
        match self {
            Control::Button(i) => BUTTONS[*i],
            Control::Axis(i) => AXES[*i],
        }
    }
}

/// A key as the file names it, with the name the panel prints for it.
pub fn key_name(vk: u8) -> String {
    match vk {
        1 => "Mouse1".into(),
        2 => "Mouse2".into(),
        4 => "Mouse3".into(),
        5 => "Mouse4".into(),
        6 => "Mouse5".into(),
        WHEEL_UP => "WheelUp".into(),
        WHEEL_DOWN => "WheelDown".into(),
        8 => "Backspace".into(),
        9 => "Tab".into(),
        13 => "Enter".into(),
        16 => "Shift".into(),
        17 => "Ctrl".into(),
        18 => "Alt".into(),
        27 => "Esc".into(),
        32 => "Space".into(),
        33 => "PageUp".into(),
        34 => "PageDown".into(),
        35 => "End".into(),
        36 => "Home".into(),
        37 => "Left".into(),
        38 => "Up".into(),
        39 => "Right".into(),
        40 => "Down".into(),
        45 => "Insert".into(),
        46 => "Delete".into(),
        // The number row and the letters print as themselves; the code page
        // is ASCII in the file too, so a binding stays readable.
        0x30..=0x39 | 0x41..=0x5A => (vk as char).to_string(),
        _ => format!("0x{vk:02X}"),
    }
}

/// A name on the file's right as a key code. `None`: not a key.
pub fn parse_key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16).ok().filter(|v| *v > 0);
    }
    Some(match name.as_str() {
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "WHEELUP" => WHEEL_UP,
        "WHEELDOWN" => WHEEL_DOWN,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 13,
        "SHIFT" => 16,
        "CTRL" => 17,
        "ALT" => 18,
        "ESC" | "ESCAPE" => 27,
        "SPACE" => 32,
        "PAGEUP" => 33,
        "PAGEDOWN" => 34,
        "END" => 35,
        "HOME" => 36,
        "LEFT" => 37,
        "UP" => 38,
        "RIGHT" => 39,
        "DOWN" => 40,
        "INSERT" => 45,
        "DELETE" => 46,
        _ => return None,
    })
}

/// The bindings of one player's file.
#[derive(Clone, Debug)]
pub struct Bindings {
    /// Key to button, in the file's order (the panel shows them in it).
    pub buttons: Vec<(u8, usize)>,
    /// Keys per axis, in `AXES`' order.
    pub axes: [Vec<u8>; 10],
    /// Right stick per cursor pixel over one 8 ms reading.
    pub sensitivity: f32,
    /// Letters by their place on the keyboard rather than their name: an
    /// AZERTY player's forward key is where W is.
    pub layout_letters: bool,
    /// The file did not read: the reason for the panel.
    pub problem: Option<String>,
}

impl Default for Bindings {
    fn default() -> Self {
        Bindings {
            buttons: Vec::new(),
            axes: Default::default(),
            sensitivity: 0.135,
            layout_letters: true,
            problem: None,
        }
    }
}

/// The shipped profile: the same keys this project's launcher and its
/// emulator use, so a player moving between them keeps one set.
pub const SHIPPED: &str = "\
# Edit while the game is closed, or save and press F8 to read it again.
# Several keys for one button, separated by commas. Mouse1 = left, Mouse2 = right.
# A-Z, 0-9, the names below, or a Windows virtual key code such as 0xA2.
# WheelUp and WheelDown are the wheel: one notch is one press.
# LookUp, LookDown, LookLeft and LookRight push the right stick from keys, for
# anything that has to be pushed and held (a car's camera, a fishing rod): I, J,
# K and L here. The mouse looks at the same time
# Sensitivity is stick per cursor pixel over one 8 ms reading.
Sensitivity = 0.135
LookUp = I
LookLeft = J
LookDown = K
LookRight = L
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
RT = Mouse1
LT = Mouse2
A = Space, Enter
B = R, Backspace
X = X
Y = F
LB = Q
RB = E
LS = Shift
RS = H
Menu = Esc
View = Tab
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = Right
";

impl Bindings {
    /// Reads the file's text; a line that does not read costs that line, not
    /// the file, and is named in `problem` for the panel.
    pub fn parse(text: &str) -> Bindings {
        let mut b = Bindings::default();
        let mut bad: Vec<String> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            match b.line(line) {
                Ok(()) => {}
                Err(e) => bad.push(format!("line {}: {e}", n + 1)),
            }
        }
        if !bad.is_empty() {
            b.problem = Some(bad.join("; "));
        }
        b
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        let (out, input) = line.split_once('=').ok_or("no =")?;
        let out = out.trim();
        if out.eq_ignore_ascii_case("Sensitivity") {
            self.sensitivity = input
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|s| s.is_finite() && *s > 0.0)
                .ok_or("Sensitivity needs a number above 0")?;
            return Ok(());
        }
        if out.eq_ignore_ascii_case("LayoutLetters") {
            self.layout_letters = !matches!(input.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false");
            return Ok(());
        }
        let keys = input
            .split(',')
            .map(|k| parse_key(k).ok_or_else(|| format!("not a key: {}", k.trim())))
            .collect::<Result<Vec<u8>, String>>()?;
        if let Some(i) = BUTTONS.iter().position(|n| n.eq_ignore_ascii_case(out)) {
            self.buttons.extend(keys.into_iter().map(|k| (k, i)));
            return Ok(());
        }
        if let Some(i) = AXES.iter().position(|n| n.eq_ignore_ascii_case(out)) {
            self.axes[i].extend(keys);
            return Ok(());
        }
        Err(format!("not a gamepad button: {out}"))
    }

    /// The keys bound to one control, as (key, whether it is the first choice).
    pub fn keys_of(&self, control: Control) -> Vec<u8> {
        match control {
            Control::Button(i) => self.buttons.iter().filter(|(_, b)| *b == i).map(|(k, _)| *k).collect(),
            Control::Axis(i) => self.axes[i].clone(),
        }
    }

    /// Drops one key from one control (`Delete` on the panel's list).
    pub fn unbind(&mut self, control: Control, vk: u8) {
        match control {
            Control::Button(i) => self.buttons.retain(|&(k, b)| !(b == i && k == vk)),
            Control::Axis(i) => self.axes[i].retain(|&k| k != vk),
        }
    }

    /// Adds one key to one control, unless it is there already.
    pub fn bind(&mut self, control: Control, vk: u8) {
        if self.keys_of(control).contains(&vk) {
            return;
        }
        match control {
            Control::Button(i) => self.buttons.push((vk, i)),
            Control::Axis(i) => self.axes[i].push(vk),
        }
    }

    /// The file again, with the shipped comments: what the panel writes back.
    pub fn to_file(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "# Edit while the game is closed, or save and press F8 to read it again.\n\
             # Several keys for one button, separated by commas. Mouse1 = left, Mouse2 = right.\n\
             # A-Z, 0-9, the names below, or a Windows virtual key code such as 0xA2.\n\
             # WheelUp and WheelDown are the wheel: one notch is one press.\n\
             # LookUp, LookDown, LookLeft and LookRight push the right stick from keys (the\n\
             # mouse still looks), e.g. \"LookUp = I\".\n\
             # Sensitivity is stick per cursor pixel over one 8 ms reading.\n\
             # LayoutLetters = 0 binds a letter by the key marked with it (AZERTY: \"W\" is the bottom row's).\n",
        );
        out.push_str(&format!("Sensitivity = {}\n", self.sensitivity));
        out.push_str(&format!("LayoutLetters = {}\n", u8::from(self.layout_letters)));
        for (i, name) in BUTTONS.iter().enumerate() {
            let keys: Vec<String> = self.keys_of(Control::Button(i)).iter().map(|&k| key_name(k)).collect();
            if !keys.is_empty() {
                out.push_str(&format!("{name} = {}\n", keys.join(", ")));
            }
        }
        for (i, name) in AXES.iter().enumerate() {
            let keys: Vec<String> = self.axes[i].iter().map(|&k| key_name(k)).collect();
            if !keys.is_empty() {
                out.push_str(&format!("{name} = {}\n", keys.join(", ")));
            }
        }
        out
    }

    /// Every key the file uses, for the panel's list of what is taken.
    pub fn used(&self) -> BTreeSet<u8> {
        self.buttons.iter().map(|(k, _)| *k).chain(self.axes.iter().flatten().copied()).collect()
    }

    /// The pad's reading: buttons as bits, triggers and sticks 0 to 1 and -1
    /// to 1 (up positive), with `held` saying whether a key is down now. The
    /// right stick is the mouse's (`look`) where no look key is held.
    pub fn reading(&self, held: &dyn Fn(u8) -> bool, look: [f32; 2]) -> Report {
        let mut r = Report::default();
        for &(vk, bit) in &self.buttons {
            if held(vk) {
                r.buttons |= 1 << bit;
            }
        }
        let ax = |i: usize| u8::from(self.axes[i].iter().copied().any(held)) as f32;
        r.left_trigger = ax(0);
        r.right_trigger = ax(1);
        r.left_x = ax(3) - ax(2);
        r.left_y = ax(5) - ax(4);
        r.right_x = if self.axes[6].iter().copied().any(held) || self.axes[7].iter().copied().any(held) {
            ax(7) - ax(6)
        } else {
            look[0]
        };
        r.right_y = if self.axes[8].iter().copied().any(held) || self.axes[9].iter().copied().any(held) {
            ax(9) - ax(8)
        } else {
            look[1]
        };
        r
    }
}

/// One reading of the pad.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

impl Report {
    /// The buttons held, as their names.
    pub fn held(&self) -> Vec<&'static str> {
        BUTTONS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.buttons & (1 << i) != 0)
            .map(|(_, n)| *n)
            .collect()
    }

    /// Bit for bit, the same reading.
    pub fn same(&self, other: &Report) -> bool {
        self.buttons == other.buttons
            && self.left_trigger.to_bits() == other.left_trigger.to_bits()
            && self.right_trigger.to_bits() == other.right_trigger.to_bits()
            && self.left_x.to_bits() == other.left_x.to_bits()
            && self.left_y.to_bits() == other.left_y.to_bits()
            && self.right_x.to_bits() == other.right_x.to_bits()
            && self.right_y.to_bits() == other.right_y.to_bits()
    }

    /// Whether `other` differs by enough to send: a stick within this much of
    /// the last reading is the same reading (`0` is dead-centre exactly, and
    /// sending it keeps a still stick still).
    pub fn differs(&self, other: &Report) -> bool {
        const STICK: f32 = 0.10;
        const TRIGGER: f32 = 0.02;
        let stick = |a: f32, b: f32| (a - b).abs() >= STICK || (a == 0.0) != (b == 0.0);
        let trigger = |a: f32, b: f32| (a - b).abs() >= TRIGGER || (a == 0.0) != (b == 0.0);
        self.buttons != other.buttons
            || stick(self.left_x, other.left_x)
            || stick(self.left_y, other.left_y)
            || stick(self.right_x, other.right_x)
            || stick(self.right_y, other.right_y)
            || trigger(self.left_trigger, other.left_trigger)
            || trigger(self.right_trigger, other.right_trigger)
    }

    /// Nothing held and nothing pushed.
    pub fn is_empty(&self) -> bool {
        self.same(&Report::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Bindings {
        Bindings::parse(SHIPPED)
    }

    #[test]
    fn the_shipped_profile_reads_and_says_nothing_of_a_problem() {
        let b = shipped();
        assert!(b.problem.is_none(), "{:?}", b.problem);
        assert_eq!(b.keys_of(Control::Axis(1)), [1], "RT is the left button");
        assert_eq!(b.keys_of(Control::Axis(0)), [2], "LT is the right button");
        assert_eq!(b.keys_of(Control::Button(3)), [b'F'], "Y is F");
        assert_eq!(b.keys_of(Control::Button(0)), [32, 13], "A is space and enter");
        assert_eq!(b.keys_of(Control::Axis(5)), [b'W']);
        assert_eq!(b.keys_of(Control::Axis(9)), [b'I'], "look up is I");
        assert_eq!(b.keys_of(Control::Axis(6)), [b'J'], "look left is J");
        assert!((b.sensitivity - 0.135).abs() < 1e-6);
    }

    #[test]
    fn a_file_written_back_reads_the_same() {
        let b = shipped();
        let again = Bindings::parse(&b.to_file());
        assert!(again.problem.is_none(), "{:?}", again.problem);
        assert_eq!(b.buttons, again.buttons);
        assert_eq!(b.axes, again.axes);
        assert_eq!(b.keys_of(Control::Button(3)), again.keys_of(Control::Button(3)));
        // The comments come back with it, and the file has no duplicate line.
        let text = b.to_file();
        assert!(text.starts_with("# Edit while the game is closed"));
        assert_eq!(text.matches("\nA = ").count(), 1);
        assert_eq!(text.matches("\nX = ").count(), 1);
    }

    #[test]
    fn a_bad_line_costs_that_line_not_the_file() {
        let b = Bindings::parse("MoveUp = W\nRT = Nonsense\nBogus = Q\nA = Space\n");
        assert_eq!(b.keys_of(Control::Axis(5)), [b'W']);
        assert_eq!(b.keys_of(Control::Button(0)), [32]);
        let problem = b.problem.expect("the two bad lines are named");
        assert!(problem.contains("line 2"), "{problem}");
        assert!(problem.contains("line 3"), "{problem}");
        assert!(!problem.contains("line 1"), "{problem}");
    }

    #[test]
    fn the_mouse_and_the_wheel_are_keys_too() {
        for (text, vk) in [("Mouse1", 1), ("Mouse2", 2), ("WheelUp", WHEEL_UP), ("WheelDown", WHEEL_DOWN)] {
            assert_eq!(parse_key(text), Some(vk), "{text}");
        }
        // A wheel code is not a key any keyboard has, so the panel can tell them apart.
        assert!(parse_key("WheelUp").is_some());
        assert_eq!(parse_key("0x23"), Some(0x23));
        assert_eq!(parse_key("0x00"), None);
        assert_eq!(key_name(WHEEL_UP), "WheelUp");
    }

    #[test]
    fn unbinding_and_binding_one_key() {
        let mut b = shipped();
        b.unbind(Control::Button(3), b'F');
        assert!(b.keys_of(Control::Button(3)).is_empty());
        b.bind(Control::Button(3), b'G');
        b.bind(Control::Button(3), b'G');
        assert_eq!(b.keys_of(Control::Button(3)), [b'G'], "once");
        // A key can be on two controls (look up and handbrake), the game reads both.
        b.bind(Control::Axis(9), b'N');
        assert_eq!(b.keys_of(Control::Axis(9)), [b'I', b'N'], "the shipped I, then the new one");
    }

    #[test]
    fn the_reading_follows_the_keys() {
        let b = shipped();
        let down = |vk: u8| matches!(vk, 32 | b'W' | 1);
        let r = b.reading(&down, [0.0, 0.0]);
        assert_eq!(r.held(), ["A"]);
        assert_eq!(r.right_trigger, 1.0);
        assert_eq!(r.left_trigger, 0.0);
        assert_eq!((r.left_x, r.left_y), (0.0, 1.0));
        // The mouse is the right stick where no look key is held.
        let r = b.reading(&|_| false, [0.4, -0.5]);
        assert_eq!((r.right_x, r.right_y), (0.4, -0.5));
    }

    #[test]
    fn the_look_keys_win_over_the_mouse_while_held() {
        let b = Bindings::parse("LookUp = I\nLookLeft = J\n");
        let r = b.reading(&|vk| vk == b'I', [0.9, 0.9]);
        assert_eq!(r.right_x, 0.9, "no look key sideways: the mouse still looks");
        assert_eq!(r.right_y, 1.0, "the look key pushed it up");
        let r = b.reading(&|vk| vk == b'J', [0.9, 0.9]);
        assert_eq!(r.right_x, -1.0, "the look key pushed it left");
        assert_eq!(r.right_y, 0.9, "and the mouse still looks up and down");
    }

    #[test]
    fn a_reading_is_empty_until_a_key_is_held() {
        assert!(Report::default().is_empty());
        assert!(Report::default().same(&Report::default()));
        let r = Report {
            buttons: 1,
            ..Default::default()
        };
        assert!(!r.is_empty());
    }

    #[test]
    fn a_still_stick_sends_nothing_and_a_moved_one_does() {
        let a = Report {
            right_x: 0.5,
            ..Default::default()
        };
        assert!(!a.differs(&a));
        let b = Report {
            right_x: 0.55,
            ..a
        };
        assert!(!a.differs(&b), "within the dead band");
        let c = Report {
            right_x: 0.0,
            ..a
        };
        assert!(a.differs(&c), "back to centre is a change");
        let d = Report {
            right_x: 0.7,
            ..a
        };
        assert!(a.differs(&d));
        let e = Report {
            buttons: 1,
            ..a
        };
        assert!(a.differs(&e));
    }
}

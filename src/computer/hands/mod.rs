//! Moving the pointer and pressing keys, on every system the way that leaves the user's own
//! pointer alone where there is one.
//!
//! The ways come from Autumn Air, the user's program for computer use: touch on KDE, virtual
//! devices on sway and its relatives, touch injection on Windows.

#[cfg(target_os = "linux")]
pub mod layout;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod x11;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Whose pointer the model works with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    /// Its own where the desktop has a way; where one is needed that only the user's can do, that
    /// one is borrowed and put back.
    #[default]
    Auto,
    /// Its own, also for drags and double clicks; the user's is borrowed only for what no other way
    /// does, such as the wheel, and on KDE a right click.
    Own,
    /// The user's.
    Shared,
}

impl Pointer {
    pub fn named(name: &str) -> Pointer {
        match name {
            "own" => Pointer::Own,
            "shared" => Pointer::Shared,
            _ => Pointer::Auto,
        }
    }
}

pub trait Hands: Send {
    fn name(&self) -> &'static str;
    /// The user can go on using their pointer while the model works.
    fn own_pointer(&self) -> bool;
    /// A real pointer has to go the whole way, not only arrive.
    fn travels(&self) -> bool {
        !self.own_pointer()
    }
    /// The way to a place. A pointer of the model's own is only drawn on the way.
    fn go(&mut self, x: f64, y: f64) -> Result<(), String>;
    /// Rest a real pointer here: menus and hints that open under it.
    fn hover(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.go(x, y)
    }
    /// Press where the pointer is. `plain`: a single click with nothing held, no drag.
    fn press(&mut self, button: Button, plain: bool) -> Result<(), String>;
    fn release(&mut self, button: Button) -> Result<(), String>;
    /// Notches of the wheel to the right and down, where the pointer is.
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String>;
    /// A key by its name in `keys`, or a letter.
    fn key(&mut self, name: &str, down: bool) -> Result<(), String>;
    fn text(&mut self, text: &str) -> Result<(), String>;
    /// Whether every letter of it can be typed into this window: asked before anything is typed.
    /// True: it has to come in one piece.
    fn can_type(&mut self, _text: &str, _into: &super::element::Window) -> Result<bool, String> {
        Ok(false)
    }
    /// The program that gets the keys, when that is not the one in front.
    fn keys_go(&self) -> Option<u32> {
        None
    }
    /// The next press picks something up to carry it elsewhere.
    fn carries(&mut self, _something: bool) {}
    /// How long a right click has to be held; None: there is a right button.
    fn right_hold(&self) -> Option<std::time::Duration> {
        None
    }
    /// What is pressed now is pressed by a finger, not by a button of a mouse.
    fn finger(&self) -> bool {
        false
    }
    /// Put the user's pointer back where it was borrowed.
    fn give_back(&mut self) {}
    /// Let go of everything, whatever happened.
    fn let_go(&mut self) {}
}

/// The X11 number of a key, which Wayland's portal and KWin use too.
pub fn keysym(name: &str) -> Option<u32> {
    Some(match name {
        "ctrl" => 0xffe3,
        "alt" => 0xffe9,
        "shift" => 0xffe1,
        "cmd" => 0xffeb,
        "enter" => 0xff0d,
        "tab" => 0xff09,
        "space" => 0x20,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "escape" => 0xff1b,
        "up" => 0xff52,
        "down" => 0xff54,
        "left" => 0xff51,
        "right" => 0xff53,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "insert" => 0xff63,
        "capslock" => 0xffe5,
        _ => {
            if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                return (1..=20).contains(&n).then_some(0xffbd + n);
            }
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            return Some(letter(c));
        }
    })
}

/// The number of a letter: Latin letters have their own, all others are marked as Unicode.
pub fn letter(c: char) -> u32 {
    match c {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        _ => match c as u32 {
            n @ (0x20..=0x7e | 0xa0..=0xff) => n,
            n => 0x0100_0000 | n,
        },
    }
}

/// The number of a key in the kernel's list, for the keys that do not move with the layout.
pub fn keycode(name: &str) -> Option<u32> {
    Some(match name {
        "ctrl" => 29,
        "alt" => 56,
        "shift" => 42,
        "cmd" => 125,
        "enter" => 28,
        "tab" => 15,
        "space" => 57,
        "backspace" => 14,
        "delete" => 111,
        "escape" => 1,
        "up" => 103,
        "down" => 108,
        "left" => 105,
        "right" => 106,
        "home" => 102,
        "end" => 107,
        "pageup" => 104,
        "pagedown" => 109,
        "insert" => 110,
        "capslock" => 58,
        "f11" => 87,
        "f12" => 88,
        _ => {
            let n = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok())?;
            return match n {
                1..=10 => Some(58 + n),
                13..=20 => Some(170 + n),
                _ => None,
            };
        }
    })
}

/// The key of a US keyboard that carries this character, for the model's own virtual keyboard.
pub fn us_keycode(c: char) -> Option<u32> {
    for (row, start) in [("1234567890-=", 2), ("qwertyuiop[]", 16), ("asdfghjkl;'`", 30), ("\\zxcvbnm,./", 43)] {
        if let Some(at) = row.find(c) {
            return Some(start + at as u32);
        }
    }
    None
}

/// The same with Shift where it is needed.
pub fn us_key(c: char) -> Option<(u32, bool)> {
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    const PLAIN: &str = "`1234567890-=[]\\;',./";
    if c == ' ' {
        return Some((57, false));
    }
    if c.is_ascii_uppercase() {
        return us_keycode(c.to_ascii_lowercase()).map(|code| (code, true));
    }
    match SHIFTED.chars().position(|s| s == c) {
        Some(at) => us_keycode(PLAIN.chars().nth(at)?).map(|code| (code, true)),
        None => us_keycode(c).map(|code| (code, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_a_model_can_name_has_its_numbers() {
        for name in ["enter", "tab", "space", "backspace", "delete", "escape", "up", "down", "left", "right", "home", "end", "pageup", "pagedown", "insert", "capslock", "f1", "f10", "f11", "f12", "f13", "ctrl", "alt", "shift", "cmd"] {
            assert!(keysym(name).is_some() && keycode(name).is_some(), "{name}");
        }
        assert_eq!((keycode("f1"), keycode("f10"), keycode("f13")), (Some(59), Some(68), Some(183)));
        assert_eq!((keysym("a"), keysym("€"), keysym("ä")), (Some(0x61), Some(0x0100_20ac), Some(0xe4)));
        assert_eq!((us_keycode('a'), us_keycode('m'), us_keycode('/'), us_keycode('€')), (Some(30), Some(50), Some(53), None));
        assert!(keysym("nonsense").is_none());
        assert_eq!((us_key('A'), us_key('?'), us_key('~'), us_key(' '), us_key('ö')), (Some((30, true)), Some((53, true)), Some((41, true)), Some((57, false)), None));
    }
}

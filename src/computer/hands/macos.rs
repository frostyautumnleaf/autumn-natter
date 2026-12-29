//! Pointer and keys on macOS. There is one pointer; it is borrowed for a click and put back. With
//! "a pointer of its own" clicks go straight to the program below, and the user's pointer stays
//! where it is. A program finds the place of such a click only if the event was made by NSEvent for
//! the window it is in, and then told both its place on the screen and in the window; without that
//! it takes the corner of the screen, and the Apple menu opens. The Dock, the menu bar and open menus
//! take no such clicks, and what is carried elsewhere follows the real pointer: for them it is
//! borrowed. An open menu follows the real pointer too, so a borrowed one stays until it is closed.

use super::super::access::macos::PERMISSION;
use super::super::desk::macos::{pointer, windows};
use super::super::element::Kind;
use super::super::geometry::Rect;
use super::{Button, Hands, Pointer};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_foundation::{CFData, CFRetained, CFString, CGPoint};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit, CGWarpMouseCursorPosition};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};

/// Lines that one notch of the wheel turns.
const LINES: i32 = 3;
/// Two clicks within this time are a double click.
const DOUBLE: Duration = Duration::from_millis(480);

pub struct Mouse {
    pointer: Pointer,
    source: CFRetained<CGEventSource>,
    at: (f64, f64),
    /// Where the user's pointer was when it was borrowed, and where the model left it.
    home: Option<((f64, f64), (f64, f64))>,
    held: CGEventFlags,
    keys: Vec<(u16, CGEventFlags)>,
    button: Option<Button>,
    /// The program and the window the button went down in.
    into: Option<Into>,
    /// The last click was in an open menu, or in the menu bar, where it opens one.
    in_menu: bool,
    in_bar: bool,
    /// Something is dragged from here to there: what a program lets one carry follows the real pointer.
    carries: bool,
    /// The program the last click went straight to: it gets the keys as well.
    typing: Option<i32>,
    clicks: (i64, Option<Instant>, (f64, f64)),
    letters: HashMap<char, (u16, bool)>,
}

#[derive(Clone, Copy)]
struct Into {
    pid: i32,
    window: i64,
    frame: Rect,
}

// The event source is only used by whoever has the hands.
unsafe impl Send for Mouse {}

pub fn open(pointer: Pointer) -> Result<Box<dyn Hands>, String> {
    if !unsafe { AXIsProcessTrusted() } {
        return Err(PERMISSION.into());
    }
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok_or("macOS takes no input from this program.")?;
    // Else macOS holds back the user's own mouse for a moment after every event of ours.
    CGEventSource::set_local_events_suppression_interval(Some(&source), 0.0);
    Ok(Box::new(Mouse { pointer, source, at: super::super::desk::macos::pointer().unwrap_or_default(), home: None, held: CGEventFlags(0), keys: Vec::new(), button: None, into: None, in_menu: false, in_bar: false, carries: false, typing: None, clicks: (0, None, (0.0, 0.0)), letters: letters() }))
}

fn code_of(name: &str) -> Option<(u16, u64)> {
    const NONE: u64 = 0;
    Some(match name {
        "cmd" => (55, 0x0010_0000),
        "shift" => (56, 0x0002_0000),
        "capslock" => (57, NONE),
        "alt" => (58, 0x0008_0000),
        "ctrl" => (59, 0x0004_0000),
        "enter" => (36, NONE),
        "tab" => (48, NONE),
        "space" => (49, NONE),
        "backspace" => (51, NONE),
        "escape" => (53, NONE),
        "delete" => (117, NONE),
        "insert" => (114, NONE),
        "home" => (115, NONE),
        "end" => (119, NONE),
        "pageup" => (116, NONE),
        "pagedown" => (121, NONE),
        "left" => (123, NONE),
        "right" => (124, NONE),
        "down" => (125, NONE),
        "up" => (126, NONE),
        _ => {
            const F: [u16; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
            let n = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=20).contains(n))?;
            (F[n - 1], NONE)
        }
    })
}

/// Where the letters are on an American keyboard: what is used when macOS does not tell.
const PLAIN: &[(char, u16)] = &[
    ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7), ('c', 8), ('v', 9), ('b', 11), ('q', 12), ('w', 13), ('e', 14), ('r', 15), ('y', 16), ('t', 17), ('1', 18), ('2', 19), ('3', 20), ('4', 21), ('6', 22), ('5', 23), ('=', 24), ('9', 25), ('7', 26), ('-', 27), ('8', 28), ('0', 29), (']', 30),
    ('o', 31), ('u', 32), ('[', 33), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('\'', 39), ('k', 40), (';', 41), ('\\', 42), (',', 43), ('/', 44), ('n', 45), ('m', 46), ('.', 47), ('`', 50),
];

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(layout: *const c_void, code: u16, action: u16, held: u32, keyboard: u32, options: u32, dead: *mut u32, most: usize, long: *mut usize, text: *mut u16) -> i32;
}

/// Which key carries which letter on the user's keyboard. macOS tells it on the main thread only.
fn letters() -> HashMap<char, (u16, bool)> {
    let mut all: HashMap<char, (u16, bool)> = PLAIN.iter().map(|(c, code)| (*c, (*code, false))).collect();
    let own = super::super::overlay::macos::on_main(|| unsafe {
        let mut found: Vec<(char, (u16, bool))> = Vec::new();
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return found;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        if let Some(data) = data.as_ref() {
            for (shift, code) in [true, false].into_iter().flat_map(|s| (0..=50u16).map(move |c| (s, c))) {
                let (mut dead, mut long, mut text) = (0, 0, [0u16; 4]);
                let done = UCKeyTranslate(CFData::byte_ptr(data).cast(), code, 3, if shift { 2 } else { 0 }, u32::from(LMGetKbdType()), 1, &mut dead, 4, &mut long, text.as_mut_ptr());
                if let Some(c) = char::decode_utf16(text[..long.min(4)].iter().copied()).next().and_then(Result::ok).filter(|c| done == 0 && !c.is_control() && *c != ' ') {
                    found.push((c, (code, shift)));
                }
            }
        }
        drop(CFRetained::from_raw(std::ptr::NonNull::new_unchecked(source.cast::<objc2_core_foundation::CFType>())));
        found
    });
    let own = own.unwrap_or_default();
    if !own.is_empty() {
        all.clear();
        // The later ones, without shift, win.
        all.extend(own);
    }
    all
}

/// The window an event is for. It has a number, but no name in the headers.
const WINDOW: CGEventField = CGEventField(51);

type Tell = unsafe extern "C" fn(*const CGEvent, CGPoint);

/// Says where in its window an event is. macOS has a function for it, but no header.
fn window_location() -> Option<Tell> {
    static FOUND: std::sync::OnceLock<Option<Tell>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        let at = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CGEventSetWindowLocation".as_ptr()) };
        (!at.is_null()).then(|| unsafe { std::mem::transmute::<*mut libc::c_void, Tell>(at) })
    })
}

impl Mouse {
    fn post(&self, event: &CGEvent, to: Option<i32>) {
        match to {
            Some(pid) => CGEvent::post_to_pid(pid, Some(event)),
            None => CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event)),
        }
    }

    fn mouse(&self, kind: CGEventType, button: CGMouseButton) -> Result<(), String> {
        let at = CGPoint { x: self.at.0, y: self.at.1 };
        let event = match self.into {
            Some(into) => self.event_in(&into, kind),
            None => CGEvent::new_mouse_event(Some(&self.source), kind, at, button),
        };
        let event = event.ok_or("macOS did not take the click.")?;
        CGEvent::set_flags(Some(&event), self.held);
        CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, self.clicks.0.max(1));
        if let Some(into) = &self.into {
            CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventButtonNumber, i64::from(button.0));
            self.lay(&event, into);
        }
        self.post(&event, self.into.map(|into| into.pid));
        Ok(())
    }

    /// An event that knows which window it is for.
    fn event_in(&self, into: &Into, kind: CGEventType) -> Option<CFRetained<CGEvent>> {
        let kind = match kind {
            CGEventType::LeftMouseDown => NSEventType::LeftMouseDown,
            CGEventType::LeftMouseUp => NSEventType::LeftMouseUp,
            CGEventType::LeftMouseDragged => NSEventType::LeftMouseDragged,
            CGEventType::RightMouseDown => NSEventType::RightMouseDown,
            CGEventType::RightMouseUp => NSEventType::RightMouseUp,
            CGEventType::RightMouseDragged => NSEventType::RightMouseDragged,
            CGEventType::OtherMouseDown => NSEventType::OtherMouseDown,
            CGEventType::OtherMouseUp => NSEventType::OtherMouseUp,
            CGEventType::OtherMouseDragged => NSEventType::OtherMouseDragged,
            _ => NSEventType::MouseMoved,
        };
        // Here places are counted from below.
        let place = CGPoint { x: self.at.0 - into.frame.x, y: into.frame.bottom() - self.at.1 };
        let pressed = if self.button.is_some() { 1.0 } else { 0.0 };
        let since = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            place,
            NSEventModifierFlags(self.held.0 as usize),
            since,
            into.window as isize,
            None,
            self.clicks.0 as isize,
            self.clicks.0.max(1) as isize,
            pressed,
        )?;
        event.CGEvent().map(|event| event.into())
    }

    /// Tells an event its place, on the screen and in the window.
    fn lay(&self, event: &CGEvent, into: &Into) {
        CGEvent::set_location(Some(event), CGPoint { x: self.at.0, y: self.at.1 });
        if let Some(tell) = window_location() {
            unsafe { tell(event, CGPoint { x: self.at.0 - into.frame.x, y: self.at.1 - into.frame.y }) };
        }
        for field in [WINDOW, CGEventField::MouseEventWindowUnderMousePointer, CGEventField::MouseEventWindowUnderMousePointerThatCanHandleThisEvent] {
            CGEvent::set_integer_value_field(Some(event), field, into.window);
        }
    }

    /// Where the keys go: to the program that was clicked, if the user is in another one.
    fn keys_to(&self) -> Option<i32> {
        self.typing.filter(|pid| self.pointer == Pointer::Own && super::super::access::macos::front_pid() != Some(*pid))
    }

    fn moved(&mut self) -> Result<(), String> {
        let (kind, button) = match self.button {
            None => (CGEventType::MouseMoved, CGMouseButton::Left),
            Some(Button::Left) => (CGEventType::LeftMouseDragged, CGMouseButton::Left),
            Some(Button::Right) => (CGEventType::RightMouseDragged, CGMouseButton::Right),
            Some(Button::Middle) => (CGEventType::OtherMouseDragged, CGMouseButton::Center),
        };
        if let Some((_, left)) = &mut self.home {
            *left = self.at;
        }
        self.mouse(kind, button)
    }

    /// Take the user's pointer to where the model's is.
    fn borrow(&mut self) -> Result<(), String> {
        if self.pointer != Pointer::Shared && self.home.is_none() {
            self.home = pointer().map(|home| (home, self.at));
        }
        self.moved()
    }

    /// The program and the window under the model's pointer. None where only the real pointer helps.
    fn under(&self) -> Option<Into> {
        let all = windows();
        let hit = all.iter().find(|w| w.frame.has(self.at.0, self.at.1) && !w.minimized)?;
        let window = hit.key.parse().ok().filter(|_| !matches!(hit.kind, Kind::Panel | Kind::Back | Kind::Popup))?;
        Some(Into { pid: hit.pid as i32, window, frame: hit.frame })
    }

    /// Put the user's pointer back to where it was.
    fn bring_home(&mut self) {
        let Some((home, left)) = self.home.take() else { return };
        // The user took it meanwhile: it is theirs where it is.
        let moved = pointer().is_some_and(|now| (now.0 - left.0).abs() > 4.0 || (now.1 - left.1).abs() > 4.0);
        if !moved {
            CGWarpMouseCursorPosition(CGPoint { x: home.0, y: home.1 });
            // Programs notice only a movement.
            let kept = std::mem::replace(&mut self.at, home);
            let _ = self.mouse(CGEventType::MouseMoved, CGMouseButton::Left);
            self.at = kept;
        }
    }

    fn code(&mut self, code: u16, flag: u64, down: bool) -> Result<(), String> {
        let flag = CGEventFlags(flag);
        if down {
            self.held |= flag;
            self.keys.push((code, flag));
        } else {
            self.held &= !flag;
            self.keys.retain(|k| k.0 != code);
        }
        let event = CGEvent::new_keyboard_event(Some(&self.source), code, down).ok_or("macOS did not take the key.")?;
        // Arrows and the like say that they are no letters.
        let extra = if (96..=126).contains(&code) { 0x0080_0000 } else { 0 };
        CGEvent::set_flags(Some(&event), self.held | CGEventFlags(extra));
        self.post(&event, self.keys_to());
        Ok(())
    }
}

impl Hands for Mouse {
    fn name(&self) -> &'static str {
        if self.pointer == Pointer::Own { "straight to the program" } else { "mouse" }
    }
    fn own_pointer(&self) -> bool {
        self.pointer == Pointer::Own
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        if self.pointer == Pointer::Own {
            return if self.button.is_some() { self.moved() } else { Ok(()) };
        }
        self.borrow()
    }
    fn hover(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        if self.pointer == Pointer::Own {
            self.into = self.under();
            if self.into.is_some() {
                let done = self.moved();
                self.into = None;
                return done;
            }
        }
        self.borrow()
    }
    fn press(&mut self, button: Button, _plain: bool) -> Result<(), String> {
        self.into = if self.pointer == Pointer::Own && !self.carries { self.under() } else { None };
        self.typing = self.into.map(|into| into.pid);
        let below = windows().into_iter().find(|w| w.frame.has(self.at.0, self.at.1)).map(|w| w.kind);
        (self.in_menu, self.in_bar) = (below == Some(Kind::Popup), below == Some(Kind::Panel));
        if self.into.is_none() {
            self.borrow()?;
            std::thread::sleep(Duration::from_millis(16));
        }
        let near = (self.clicks.2 .0 - self.at.0).abs() < 4.0 && (self.clicks.2 .1 - self.at.1).abs() < 4.0;
        let again = near && self.clicks.1.is_some_and(|last| last.elapsed() < DOUBLE);
        self.clicks = (if again { self.clicks.0 + 1 } else { 1 }, Some(Instant::now()), self.at);
        self.button = Some(button);
        match button {
            Button::Left => self.mouse(CGEventType::LeftMouseDown, CGMouseButton::Left),
            Button::Right => self.mouse(CGEventType::RightMouseDown, CGMouseButton::Right),
            Button::Middle => self.mouse(CGEventType::OtherMouseDown, CGMouseButton::Center),
        }
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        if self.button.take().is_none() {
            return Ok(());
        }
        let done = match button {
            Button::Left => self.mouse(CGEventType::LeftMouseUp, CGMouseButton::Left),
            Button::Right => self.mouse(CGEventType::RightMouseUp, CGMouseButton::Right),
            Button::Middle => self.mouse(CGEventType::OtherMouseUp, CGMouseButton::Center),
        };
        self.into = None;
        done
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        let into = if self.pointer == Pointer::Own { self.under() } else { None };
        if into.is_none() {
            self.borrow()?;
        }
        let event = CGEvent::new_scroll_wheel_event2(Some(&self.source), CGScrollEventUnit::Line, 2, -down * LINES, -right * LINES, 0).ok_or("macOS did not take the wheel.")?;
        CGEvent::set_location(Some(&event), CGPoint { x: self.at.0, y: self.at.1 });
        CGEvent::set_flags(Some(&event), self.held);
        if let Some(into) = &into {
            self.lay(&event, into);
        }
        self.post(&event, into.map(|into| into.pid));
        Ok(())
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        if let Some((code, flag)) = code_of(name) {
            return self.code(code, flag, down);
        }
        let mut chars = name.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return Err(format!("there is no key “{name}”")) };
        match self.letters.get(&c).copied() {
            Some((code, _)) => self.code(code, 0, down),
            None if down => self.text(name),
            None => Ok(()),
        }
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        let to = self.keys_to();
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' | '\t' => {
                    let code = if c == '\n' { 36 } else { 48 };
                    self.code(code, 0, true)?;
                    self.code(code, 0, false)?;
                }
                _ => {
                    // The right key where there is one: a few programs look at the key, not at the letter.
                    let (code, shift) = self.letters.get(&c).copied().unwrap_or((0, false));
                    let mut wide = [0u16; 2];
                    let wide = c.encode_utf16(&mut wide);
                    for down in [true, false] {
                        let event = CGEvent::new_keyboard_event(Some(&self.source), code, down).ok_or("macOS did not take the text.")?;
                        CGEvent::set_flags(Some(&event), CGEventFlags(if shift { 0x0002_0000 } else { 0 }));
                        unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), wide.len() as _, wide.as_ptr()) };
                        self.post(&event, to);
                    }
                }
            }
        }
        Ok(())
    }
    fn right_hold(&self) -> Option<Duration> {
        None
    }
    fn keys_go(&self) -> Option<u32> {
        self.keys_to().map(|pid| pid as u32)
    }
    fn carries(&mut self, something: bool) {
        self.carries = something;
    }
    fn give_back(&mut self) {
        let open = || windows().iter().any(|w| w.kind == Kind::Popup);
        // A menu takes a moment to open.
        let until = Instant::now() + Duration::from_millis(if self.in_bar && !self.in_menu { 300 } else { 0 });
        while self.home.is_some() && !open() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(30));
        }
        // After a click in a menu it takes a moment to close.
        let until = Instant::now() + Duration::from_millis(if self.in_menu { 600 } else { 0 });
        while self.home.is_some() && open() {
            if Instant::now() >= until {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        self.bring_home();
    }
    fn let_go(&mut self) {
        if let Some(button) = self.button {
            let _ = self.release(button);
        }
        for (code, flag) in self.keys.clone() {
            let _ = self.code(code, flag.0, false);
        }
        self.bring_home();
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.let_go();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_number() {
        for name in ["cmd", "ctrl", "alt", "shift", "enter", "tab", "space", "backspace", "delete", "escape", "up", "down", "left", "right", "home", "end", "pageup", "pagedown", "f1", "f12", "f20"] {
            assert!(code_of(name).is_some(), "{name}");
        }
        assert!(code_of("f21").is_none() && code_of("x").is_none());
        // No main loop runs here: the American keyboard.
        assert_eq!(letters().get(&'s').map(|k| k.0), Some(1));
    }
}

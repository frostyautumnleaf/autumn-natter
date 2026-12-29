//! The pointer and the keys on Linux.
//!
//! * KDE: KWin's fake input. A tap by touch is a device of its own: the user's pointer stays where
//!   it is. What a finger cannot do (a right click, the wheel, a drag over a text) is done with the
//!   user's pointer, which is put back at once.
//! * sway, Hyprland and relatives, and the private workspace: a virtual pointer and keyboard.
//! * X11: a second pointer of the model's own; see `x11.rs`.
//! * Every other Wayland desktop: the RemoteDesktop portal, which asks the user first.

use super::super::desk::linux::{connect, kwin, Source};
use super::super::element::Window;
use super::super::geometry::{desktop, Rect, Screen};
use super::super::picture::linux::Memory;
use super::layout::Layout;
use super::{keycode, keysym, letter, us_key, us_keycode, Button, Hands, Pointer};
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, Instant};
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_keyboard, wl_pointer, wl_registry, wl_seat},
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1};
use wayland_protocols_wlr::virtual_pointer::v1::client::{zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1};

/// KWin's interface in version 6, made from the list beside this file.
#[allow(non_upper_case_globals, non_camel_case_types, dead_code, unused, missing_docs, clippy::all)]
mod fake_input {
    use wayland_client;
    pub mod __interfaces {
        wayland_scanner::generate_interfaces!("src/computer/hands/fake-input.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("src/computer/hands/fake-input.xml");
}
use fake_input::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
const MIDDLE: u32 = 0x112;
/// How far one notch of the wheel goes, in the units of Wayland.
const NOTCH: f64 = 15.0;
/// One finger is enough; a high number keeps out of the way of a real touch screen.
const FINGER: u32 = 7;
const LONG_PRESS: Duration = Duration::from_millis(720);

fn code_of(button: Button) -> u32 {
    match button {
        Button::Left => LEFT,
        Button::Right => RIGHT,
        Button::Middle => MIDDLE,
    }
}

/// The best way this desktop has. `display`: the socket of a private workspace.
pub fn open(source: &Source, display: Option<&Path>, screens: &[Screen], pointer: Pointer) -> Result<Box<dyn Hands>, String> {
    if *source == Source::X11 {
        return Ok(Box::new(super::x11::Mouse::open(pointer)?));
    }
    let link = Link::open(display)?;
    if link.has("org_kde_kwin_fake_input") {
        return Ok(Box::new(Kwin::open(link, pointer)?));
    }
    if link.has("zwlr_virtual_pointer_manager_v1") && link.has("zwp_virtual_keyboard_manager_v1") {
        return Ok(Box::new(Virtual::open(link, desktop(screens))?));
    }
    Ok(Box::new(Portal { at: (0.0, 0.0), screen: 0, layout: None, awake: false, paste: None, no_numbers: false }))
}

#[derive(Default)]
struct Deaf {
    keymap: Option<(OwnedFd, u32)>,
}
macro_rules! quiet {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Deaf {
        fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
quiet!(OrgKdeKwinFakeInput, ZwlrVirtualPointerManagerV1, ZwlrVirtualPointerV1, wl_seat::WlSeat, ZwpVirtualKeyboardManagerV1, ZwpVirtualKeyboardV1);
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Deaf {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Deaf {
    fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_keyboard::Event::Keymap { fd, size, .. } = event {
            state.keymap = Some((fd, size));
        }
    }
}

struct Link {
    connection: Connection,
    queue: EventQueue<Deaf>,
    globals: wayland_client::globals::GlobalList,
    state: Deaf,
    since: Instant,
}

impl Link {
    fn open(display: Option<&Path>) -> Result<Link, String> {
        let connection = connect(display)?;
        let (globals, queue) = registry_queue_init::<Deaf>(&connection).map_err(|e| e.to_string())?;
        Ok(Link { connection, queue, globals, state: Deaf::default(), since: Instant::now() })
    }
    fn has(&self, name: &str) -> bool {
        self.globals.contents().with_list(|l| l.iter().any(|g| g.interface == name))
    }
    fn time(&self) -> u32 {
        self.since.elapsed().as_millis() as u32
    }
    /// Send, and wait until the desktop has taken it: no step overtakes another.
    fn sync(&mut self) -> Result<(), String> {
        self.queue.roundtrip(&mut self.state).map(|_| ()).map_err(|e| format!("the desktop closed the connection for input: {e}"))
    }
    fn flush(&self) {
        let _ = self.connection.flush();
    }
    /// The user's keyboard layout, as every program is told it.
    fn layout(&mut self) -> Layout {
        let qh = self.queue.handle();
        let text = self.globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=5, ()).ok().and_then(|seat| {
            // A desktop without a keyboard has nothing to tell, and asking would be an error.
            self.sync().ok()?;
            let _keyboard = seat.get_keyboard(&qh, ());
            self.sync().ok()?;
            let (file, size) = self.state.keymap.take()?;
            use std::io::{Read, Seek};
            let mut file = std::fs::File::from(file);
            let mut bytes = Vec::new();
            file.rewind().ok()?;
            file.take(u64::from(size)).read_to_end(&mut bytes).ok()?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        });
        Layout::read(&text.unwrap_or_default())
    }
}

// ---- KDE --------------------------------------------------------------------------------------

struct Kwin {
    link: Link,
    fake: OrgKdeKwinFakeInput,
    pointer: Pointer,
    at: (f64, f64),
    /// What is held now: by touch, or by the pointer.
    finger: bool,
    /// Where the user's pointer was when it was borrowed, and where the model left it.
    home: Option<((f64, f64), (f64, f64))>,
    layout: Option<Layout>,
    held: Vec<u32>,
}

impl Kwin {
    fn open(mut link: Link, pointer: Pointer) -> Result<Kwin, String> {
        let qh = link.queue.handle();
        let fake: OrgKdeKwinFakeInput = link.globals.bind(&qh, 4..=6, ()).map_err(|e| format!("KWin takes no input from programs: {e}"))?;
        fake.authenticate("Autumn Natter".into(), "the model clicks and types for you".into());
        link.sync()?;
        // KWin makes the devices now; programs notice the touch screen a moment later.
        std::thread::sleep(Duration::from_millis(400));
        Ok(Kwin { link, fake, pointer, at: (0.0, 0.0), finger: false, home: None, layout: None, held: Vec::new() })
    }

    /// Take the user's pointer to where the model's is.
    fn borrow(&mut self) -> Result<(), String> {
        if self.pointer == Pointer::Auto && self.home.is_none() {
            if let Some(home) = kwin::pointer() {
                self.home = Some((home, self.at));
            }
        }
        self.fake.pointer_motion_absolute(self.at.0, self.at.1);
        if let Some((_, left)) = &mut self.home {
            *left = self.at;
        }
        self.link.sync()
    }

    fn code(&mut self, code: u32, down: bool) -> Result<(), String> {
        self.fake.keyboard_key(code, u32::from(down));
        if down {
            self.held.push(code);
        } else {
            self.held.retain(|c| *c != code);
        }
        self.link.sync()
    }

    /// The user's keyboard layout, for versions of KWin that take key numbers only.
    fn layout(&mut self) -> &Layout {
        let link = &mut self.link;
        self.layout.get_or_insert_with(|| link.layout())
    }

    fn letter(&mut self, c: char) -> Result<(), String> {
        if self.fake.version() >= 6 {
            self.fake.keyboard_keysym(letter(c), 1);
            self.fake.keyboard_keysym(letter(c), 0);
            return self.link.sync();
        }
        if let Some(code) = match c {
            '\n' => keycode("enter"),
            '\t' => keycode("tab"),
            _ => None,
        } {
            self.code(code, true)?;
            return self.code(code, false);
        }
        let (code, shift) = self.layout().find(c).ok_or_else(|| format!("“{c}” is not on this keyboard, and this version of KWin can type nothing else"))?;
        if shift {
            self.code(42, true)?;
        }
        self.code(code, true)?;
        self.code(code, false)?;
        if shift {
            self.code(42, false)?;
        }
        Ok(())
    }
}

impl Hands for Kwin {
    fn name(&self) -> &'static str {
        if self.pointer == Pointer::Shared {
            "kwin pointer"
        } else {
            "kwin touch"
        }
    }
    fn own_pointer(&self) -> bool {
        self.pointer != Pointer::Shared
    }
    fn finger(&self) -> bool {
        self.finger
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        if self.finger {
            self.fake.touch_motion(FINGER, x, y);
            self.fake.touch_frame();
            self.link.flush();
        } else if self.pointer == Pointer::Shared || self.home.is_some() {
            self.fake.pointer_motion_absolute(x, y);
            if let Some((_, left)) = &mut self.home {
                *left = (x, y);
            }
            self.link.flush();
        }
        Ok(())
    }
    fn hover(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        if self.pointer == Pointer::Own {
            return Ok(());
        }
        self.borrow()
    }
    fn press(&mut self, button: Button, plain: bool) -> Result<(), String> {
        let touch = match self.pointer {
            Pointer::Own => true,
            Pointer::Auto => plain && button == Button::Left,
            Pointer::Shared => false,
        };
        if touch {
            self.finger = true;
            self.fake.touch_down(FINGER, self.at.0, self.at.1);
            self.fake.touch_frame();
        } else {
            self.borrow()?;
            self.fake.button(code_of(button), 1);
        }
        self.link.sync()
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        if std::mem::take(&mut self.finger) {
            self.fake.touch_up(FINGER);
            self.fake.touch_frame();
        } else {
            self.fake.button(code_of(button), 0);
        }
        self.link.sync()
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        // The wheel belongs to a pointer: also "own" has to borrow it.
        let before = self.pointer;
        if before == Pointer::Own {
            self.pointer = Pointer::Auto;
        }
        let lent = self.borrow();
        self.pointer = before;
        lent?;
        for (axis, notches) in [(0, down), (1, right)] {
            if notches != 0 {
                self.fake.axis(axis, f64::from(notches) * NOTCH);
            }
        }
        self.link.sync()
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        if let Some(code) = keycode(name) {
            return self.code(code, down);
        }
        let mut chars = name.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return Err(format!("there is no key “{name}”")) };
        // The key that carries the letter on the user's keyboard, so shortcuts reach the right one.
        if let Some((code, _)) = self.layout().find(c) {
            return self.code(code, down);
        }
        if self.fake.version() >= 6 {
            self.fake.keyboard_keysym(letter(c), u32::from(down));
            return self.link.sync();
        }
        Err(format!("“{c}” is not on this keyboard"))
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        text.chars().try_for_each(|c| self.letter(c))
    }
    fn right_hold(&self) -> Option<Duration> {
        (self.pointer == Pointer::Own).then_some(LONG_PRESS)
    }
    fn give_back(&mut self) {
        if let Some((home, left)) = self.home.take() {
            // The user took it meanwhile: it is theirs where it is.
            let moved = kwin::pointer().is_some_and(|now| (now.0 - left.0).abs() > 3.0 || (now.1 - left.1).abs() > 3.0);
            if !moved {
                self.fake.pointer_motion_absolute(home.0, home.1);
                let _ = self.link.sync();
            }
        }
    }
    fn let_go(&mut self) {
        if std::mem::take(&mut self.finger) {
            self.fake.touch_cancel();
        }
        for code in std::mem::take(&mut self.held) {
            self.fake.keyboard_key(code, 0);
        }
        let _ = self.link.sync();
        self.give_back();
    }
}

// ---- sway and relatives, the private workspace ----------------------------------------------------

struct Virtual {
    link: Link,
    pointer: ZwlrVirtualPointerV1,
    keyboard: ZwpVirtualKeyboardV1,
    area: Rect,
    held: u32,
    down: Vec<Button>,
    last_key: Option<Instant>,
    /// Letters that a US keyboard does not have, and the keys they lie on now.
    letters: Vec<(char, u32)>,
    _map: Option<Memory>,
}

/// The keys that type a character on every keyboard, by the names xkb has for them. Programs take
/// other keys (those for sound, for starting mail) for something else, so foreign letters are put
/// on these.
const TYPING_KEYS: [(&str, u32, u32); 4] = [("AE", 2, 12), ("AD", 16, 12), ("AC", 30, 11), ("AB", 44, 10)];

fn typing_keys() -> impl Iterator<Item = (String, u32)> {
    TYPING_KEYS.iter().flat_map(|(row, first, count)| (0..*count).map(move |n| (format!("{row}{:02}", n + 1), first + n)))
}

impl Virtual {
    fn open(mut link: Link, area: Rect) -> Result<Virtual, String> {
        let qh = link.queue.handle();
        let seat: wl_seat::WlSeat = link.globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let pointers: ZwlrVirtualPointerManagerV1 = link.globals.bind(&qh, 1..=2, ()).map_err(|e| e.to_string())?;
        let keyboards: ZwpVirtualKeyboardManagerV1 = link.globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let pointer = pointers.create_virtual_pointer(Some(&seat), &qh, ());
        let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
        link.sync()?;
        let mut this = Virtual { link, pointer, keyboard, area, held: 0, down: Vec::new(), last_key: None, letters: Vec::new(), _map: None };
        this.keymap(&[])?;
        Ok(this)
    }

    fn keymap(&mut self, letters: &[(char, u32)]) -> Result<(), String> {
        let mut keys = String::new();
        for (name, code) in typing_keys() {
            if let Some((c, _)) = letters.iter().find(|(_, at)| *at == code) {
                let c = *c as u32;
                keys.push_str(&format!("replace key <{name}> {{ [ U{c:04X}, U{c:04X} ] }};\n"));
            }
        }
        let text = format!(
            "xkb_keymap {{\nxkb_keycodes {{ include \"evdev+aliases(qwerty)\" }};\nxkb_types {{ include \"complete\" }};\n\
             xkb_compatibility {{ include \"complete\" }};\nxkb_symbols {{ include \"pc+us\" {keys} }};\n}};\0"
        );
        let mut memory = Memory::new(text.len())?;
        memory.bytes_mut().copy_from_slice(text.as_bytes());
        self.keyboard.keymap(1, memory.file.as_fd(), text.len() as u32);
        self._map = Some(memory);
        self.letters = letters.to_vec();
        self.last_key = None;
        self.link.sync()
    }

    /// The desktop tells a program about another keyboard with its first event, and that one can
    /// be lost: let it be a harmless one.
    fn wake(&mut self) -> Result<(), String> {
        if self.last_key.is_none_or(|t| t.elapsed() > Duration::from_millis(800)) {
            self.keyboard.modifiers(self.held, 0, 0, 0);
            self.link.sync()?;
            std::thread::sleep(Duration::from_millis(60));
        }
        self.last_key = Some(Instant::now());
        Ok(())
    }

    fn code(&mut self, code: u32, down: bool) -> Result<(), String> {
        self.wake()?;
        self.keyboard.key(self.link.time(), code, u32::from(down));
        self.link.sync()
    }
}

fn mask_of(name: &str) -> Option<u32> {
    Some(match name {
        "shift" => 1,
        "ctrl" => 1 << 2,
        "alt" => 1 << 3,
        "cmd" => 1 << 6,
        _ => return None,
    })
}

impl Hands for Virtual {
    fn name(&self) -> &'static str {
        "virtual pointer"
    }
    fn own_pointer(&self) -> bool {
        false
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        let (w, h) = (self.area.w.max(1.0), self.area.h.max(1.0));
        // Quarters of a unit, so sharp screens are met exactly.
        let place = |v: f64, from: f64, most: f64| ((v - from).clamp(0.0, most - 0.25) * 4.0).round() as u32;
        self.pointer.motion_absolute(self.link.time(), place(x, self.area.x, w), place(y, self.area.y, h), (w * 4.0) as u32, (h * 4.0) as u32);
        self.pointer.frame();
        self.link.sync()
    }
    fn press(&mut self, button: Button, _plain: bool) -> Result<(), String> {
        self.pointer.button(self.link.time(), code_of(button), wl_pointer::ButtonState::Pressed);
        self.pointer.frame();
        self.down.push(button);
        self.link.sync()
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        self.pointer.button(self.link.time(), code_of(button), wl_pointer::ButtonState::Released);
        self.pointer.frame();
        self.down.retain(|b| *b != button);
        self.link.sync()
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        for (axis, notches) in [(wl_pointer::Axis::VerticalScroll, down), (wl_pointer::Axis::HorizontalScroll, right)] {
            if notches != 0 {
                self.pointer.axis_source(wl_pointer::AxisSource::Wheel);
                self.pointer.axis_discrete(self.link.time(), axis, f64::from(notches) * NOTCH, notches);
            }
        }
        self.pointer.frame();
        self.link.sync()
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        if down && !self.letters.is_empty() {
            // Shortcuts are meant on a plain keyboard.
            self.keymap(&[])?;
        }
        if let Some(mask) = mask_of(name) {
            // A virtual keyboard says which modifiers are held in a message of its own.
            self.held = if down { self.held | mask } else { self.held & !mask };
            self.wake()?;
            let code = keycode(name).expect("a modifier has a number");
            self.keyboard.key(self.link.time(), code, u32::from(down));
            self.keyboard.modifiers(self.held, 0, 0, 0);
            return self.link.sync();
        }
        let mut chars = name.chars();
        let code = match (keycode(name), chars.next(), chars.next()) {
            (Some(code), ..) => code,
            (None, Some(c), None) => us_keycode(c).ok_or_else(|| format!("there is no key “{name}”"))?,
            _ => return Err(format!("there is no key “{name}”")),
        };
        self.code(code, down)
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        let mut rest: Vec<char> = text.chars().filter(|c| *c != '\r').collect();
        while !rest.is_empty() {
            // As much as fits on the keyboard at once: the plain keys it needs and the foreign letters.
            let (mut plain, mut foreign): (Vec<u32>, Vec<char>) = (Vec::new(), Vec::new());
            let mut to = 0;
            for c in &rest {
                match us_key(*c) {
                    Some((code, _)) if !plain.contains(&code) => plain.push(code),
                    None if !matches!(c, '\n' | '\t') && !foreign.contains(c) => foreign.push(*c),
                    _ => {}
                }
                if plain.len() + foreign.len() > 44 {
                    break;
                }
                to += 1;
            }
            let part: Vec<char> = rest.drain(..to.max(1)).collect();
            let fits = |held: &[(char, u32)]| foreign.iter().all(|c| held.iter().any(|(l, _)| l == c)) && !held.iter().any(|(_, at)| plain.contains(at));
            if !fits(&self.letters) {
                let mut free = typing_keys().map(|(_, code)| code).filter(|code| !plain.contains(code));
                let letters: Vec<(char, u32)> = foreign.iter().filter_map(|c| Some((*c, free.next()?))).collect();
                self.keymap(&letters)?;
            }
            for c in part {
                let (code, shift) = match c {
                    '\n' => (keycode("enter").expect("a known key"), false),
                    '\t' => (keycode("tab").expect("a known key"), false),
                    c => match self.letters.iter().find(|(l, _)| *l == c) {
                        Some((_, code)) => (*code, false),
                        None => us_key(c).ok_or_else(|| format!("“{c}” cannot be typed"))?,
                    },
                };
                self.wake()?;
                if shift {
                    self.keyboard.modifiers(self.held | 1, 0, 0, 0);
                }
                self.keyboard.key(self.link.time(), code, 1);
                self.keyboard.key(self.link.time(), code, 0);
                if shift {
                    self.keyboard.modifiers(self.held, 0, 0, 0);
                }
                self.link.sync()?;
            }
        }
        Ok(())
    }
    fn let_go(&mut self) {
        for button in std::mem::take(&mut self.down) {
            let _ = self.release(button);
        }
        if std::mem::take(&mut self.held) != 0 {
            self.keyboard.modifiers(0, 0, 0, 0);
        }
        let _ = self.link.sync();
    }
}

// ---- the portal --------------------------------------------------------------------------------

/// GNOME types only what lies on the user's own keyboard in the layout that is in use, and leaves
/// out everything else without a word. Such a text is pasted. Where the desktop lends no clipboard,
/// single letters go in by their number, as people do it there: ctrl+shift+u, the number, space.
struct Portal {
    at: (f64, f64),
    screen: u32,
    layout: Option<Layout>,
    /// It has typed before.
    awake: bool,
    /// What comes next is pasted, with these keys.
    paste: Option<&'static [u32]>,
    /// The program in front takes no letters by their number: Chrome and its relatives.
    no_numbers: bool,
}

const CTRL: u32 = 29;
const SHIFT: u32 = 42;
const V: u32 = 47;

impl Portal {
    fn tap(&mut self, sym: u32) -> Result<(), String> {
        let screen = self.which()?;
        crate::desktop::wayland_key(screen, sym, true)?;
        crate::desktop::wayland_key(screen, sym, false)
    }

    fn which(&self) -> Result<u32, String> {
        if self.screen == 0 { crate::desktop::shared_screen_at(self.at.0, self.at.1) } else { Ok(self.screen) }
    }

    /// The keyboard of the portal comes with its first key, and programs that hear of a new
    /// keyboard only then miss that one.
    fn wake(&mut self) -> Result<(), String> {
        if !std::mem::replace(&mut self.awake, true) {
            self.tap(0xffe1)?;
            std::thread::sleep(Duration::from_millis(150));
        }
        Ok(())
    }

    fn layout(&mut self) -> &Layout {
        self.layout.get_or_insert_with(|| Link::open(None).map(|mut link| link.layout()).unwrap_or_default())
    }

    /// Whether a key gives this letter. Where the layout is not known, all of ASCII does.
    fn has(&mut self, c: char) -> bool {
        let layout = self.layout();
        matches!(c, '\n' | '\t' | '\r' | ' ') || if layout.is_empty() { c.is_ascii() } else { layout.has(c) }
    }

    fn all_there(&mut self, text: &str) -> Result<(), String> {
        let foreign: std::collections::BTreeSet<char> = text.chars().filter(|c| self.no_numbers && !self.has(*c)).collect();
        if foreign.is_empty() {
            return Ok(());
        }
        Err(format!("“{}” is not on the user's keyboard, and this desktop lets nothing else be typed into this program.", foreign.into_iter().take(12).collect::<String>()))
    }

    fn by_number(&mut self, c: char) -> Result<(), String> {
        const HELD: [u32; 2] = [0xffe3, 0xffe1];
        let screen = self.which()?;
        HELD.iter().try_for_each(|sym| crate::desktop::wayland_key(screen, *sym, true))?;
        let begun = self.tap(letter('u'));
        HELD.iter().rev().try_for_each(|sym| crate::desktop::wayland_key(screen, *sym, false))?;
        begun?;
        format!("{:x} ", u32::from(c)).chars().try_for_each(|digit| self.tap(letter(digit)))
    }

    /// Whether the user types with another layout than the first one, or by a program that makes
    /// other letters of the keys, as for Japanese.
    fn other_layout() -> bool {
        let ask = |what: &str| crate::util::capture("gsettings", &["get", "org.gnome.desktop.input-sources", what], Duration::from_secs(1));
        let (used, all) = (ask("mru-sources"), ask("sources"));
        used.ok && all.ok && other_source(&used.out, &all.out)
    }
}

/// From lists like [('xkb', 'us'), ('ibus', 'mozc-jp')]: the first one was used last.
fn other_source(used: &str, all: &str) -> bool {
    let first = |list: &str| list.split_once("('").and_then(|(_, rest)| rest.split_once(')')).map(|(one, _)| one.to_string());
    match (first(used), first(all)) {
        (Some(used), all) => !used.starts_with("xkb'") || all.is_some_and(|all| all != used),
        (None, Some(all)) => !all.starts_with("xkb'"),
        (None, None) => false,
    }
}

/// Where ctrl+v means something else.
fn is_terminal(window: &Window) -> bool {
    const NAMES: [&str; 11] = ["term", "konsole", "kitty", "alacritty", "ptyxis", "kgx", "console", "foot", "tilix", "guake", "ghostty"];
    let app = window.app.to_lowercase();
    NAMES.iter().any(|name| app.contains(name))
}

impl Hands for Portal {
    fn name(&self) -> &'static str {
        "remote desktop portal"
    }
    fn own_pointer(&self) -> bool {
        false
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        self.screen = crate::desktop::shared_screen_at(x, y)?;
        crate::desktop::wayland_pointer(self.screen, x.round() as i32, y.round() as i32)
    }
    fn press(&mut self, button: Button, _plain: bool) -> Result<(), String> {
        crate::desktop::wayland_button(self.screen, code_of(button) as i32, true)
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        crate::desktop::wayland_button(self.screen, code_of(button) as i32, false)
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        if down != 0 {
            crate::desktop::wayland_scroll(self.screen, true, down)?;
        }
        if right != 0 {
            crate::desktop::wayland_scroll(self.screen, false, right)?;
        }
        Ok(())
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        self.wake()?;
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            // The key itself: a shortcut works in every layout.
            if let Some((code, _)) = self.layout().find(c).filter(|(code, _)| *code < 128) {
                return crate::desktop::wayland_code(self.which()?, code, down);
            }
        }
        let sym = keysym(name).ok_or_else(|| format!("there is no key “{name}”"))?;
        crate::desktop::wayland_key(self.which()?, sym, down)
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        self.wake()?;
        if let Some(keys) = self.paste.take() {
            let screen = self.which()?;
            let press = || {
                let down = keys.iter().try_for_each(|code| crate::desktop::wayland_code(screen, *code, true));
                std::thread::sleep(Duration::from_millis(20));
                let up = keys.iter().rev().try_for_each(|code| crate::desktop::wayland_code(screen, *code, false));
                down.and(up)
            };
            if crate::desktop::wayland_paste(text, press)? {
                return Ok(());
            }
            self.all_there(text)?;
        }
        for c in text.chars().filter(|c| *c != '\r') {
            if self.has(c) {
                self.tap(letter(c))?;
            } else {
                self.by_number(c)?;
            }
        }
        Ok(())
    }
    fn can_type(&mut self, text: &str, into: &Window) -> Result<bool, String> {
        self.paste = None;
        self.wake()?;
        self.no_numbers = super::super::access::linux::chromium(into.pid);
        if text.chars().all(|c| self.has(c)) && !Portal::other_layout() {
            return Ok(false);
        }
        if crate::desktop::wayland_lends_clipboard() {
            self.paste = Some(if is_terminal(into) { &[CTRL, SHIFT, V] } else { &[CTRL, V] });
            return Ok(true);
        }
        self.all_there(text).map(|()| false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnome_says_which_layout_is_in_use() {
        assert!(!other_source("[('xkb', 'us'), ('xkb', 'ru')]", "[('xkb', 'us'), ('xkb', 'ru')]"));
        assert!(other_source("[('xkb', 'ru'), ('xkb', 'us')]", "[('xkb', 'us'), ('xkb', 'ru')]"));
        assert!(other_source("[('ibus', 'mozc-jp')]", "[('ibus', 'mozc-jp')]"));
        assert!(!other_source("@a(ss) []", "[('xkb', 'de')]") && !other_source("@a(ss) []", "@a(ss) []"));
    }
}

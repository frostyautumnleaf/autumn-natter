//! X11: a second pointer of the model's own (XInput 2), so the user's stays where it is and can be
//! used at the same time.
//!
//! The X server gives every second pointer a second keyboard. Programs with a Chromium of version
//! 137 to 159 inside (Chrome, Electron) listen only to the last keyboard there is, so as long as
//! the second one exists they take no key of the normal one, also not the user's. (Chromium 160
//! listens to all.) So while such a program has the keyboard, the second pointer is there only for
//! the moment of an action, and a key pressed in that moment is handed on by the second keyboard.
//!
//! A master device outlives the program that made it, so a helper takes it away should this
//! program end without doing so.

use super::{keysym, Button, Hands, Pointer};
use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::res::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// What the helper is started with, ahead of the number of this process.
pub const HELPER_FLAG: &str = "--x11-pointer-helper";
const NAME: &str = "Autumn Natter Agent";
/// So long Chromium may need until it hears the usual keyboard again.
const HEARD: Duration = Duration::from_millis(300);

type Problem = Box<dyn std::error::Error>;

fn connect() -> Result<(RustConnection, xproto::Window), Problem> {
    let (link, screen) = x11rb::connect(None)?;
    let root = link.setup().roots[screen].root;
    Ok((link, root))
}

/// The second pointer and its keyboard, on a connection whose input comes from them.
struct Second {
    link: RustConnection,
    root: xproto::Window,
    pointer: u16,
    keyboard: u16,
    /// Shows nothing: the pointer is drawn by the overlay.
    blank: xproto::Cursor,
}

impl Second {
    fn make() -> Result<Second, Problem> {
        let (link, root) = connect()?;
        if link.xinput_xi_query_version(2, 2)?.reply()?.major_version < 2 {
            return Err("XInput 2 is missing".into());
        }
        let name = format!("{NAME} {}", std::process::id());
        link.xinput_xi_change_hierarchy(&[xinput::HierarchyChange {
            len: (2 + name.len().div_ceil(4)) as u16,
            data: xinput::HierarchyChangeData::AddMaster(xinput::HierarchyChangeDataAddMaster { name: name.clone().into_bytes(), send_core: true, enable: true }),
        }])?
        .check()?;
        let masters = link.xinput_xi_query_device(xinput::Device::ALL_MASTER)?.reply()?.infos;
        let find = |what: &str| masters.iter().find(|one| one.name == format!("{name} {what}").as_bytes()).map(|one| one.deviceid);
        let (Some(pointer), Some(keyboard)) = (find("pointer"), find("keyboard")) else { return Err("X11 did not report the new pointer".into()) };
        let (dot, blank) = (link.generate_id()?, link.generate_id()?);
        link.create_pixmap(1, dot, root, 1, 1)?;
        let gc = link.generate_id()?;
        link.create_gc(gc, dot, &xproto::CreateGCAux::new().foreground(0))?;
        link.poly_fill_rectangle(dot, gc, &[xproto::Rectangle { x: 0, y: 0, width: 1, height: 1 }])?;
        link.create_cursor(blank, dot, dot, 0, 0, 0, 0, 0, 0, 0, 0)?;
        link.free_gc(gc)?;
        link.free_pixmap(dot)?;
        // Window zero means this connection only.
        link.xinput_xi_set_client_pointer(x11rb::NONE, pointer)?.check()?;
        let _ = link.xinput_xi_change_cursor(root, blank, pointer)?.check();
        Ok(Second { link, root, pointer, keyboard, blank })
    }

    fn send(&self, kind: u8, detail: u8, to: (f64, f64)) -> Result<(), Problem> {
        self.link.xtest_fake_input(kind, detail, 0, self.root, to.0.round() as i16, to.1.round() as i16, 0)?.check()?;
        Ok(())
    }

    fn go(&self, to: (f64, f64)) -> Result<(), Problem> {
        self.send(xproto::MOTION_NOTIFY_EVENT, 0, to)?;
        // Windows have pointers of their own, so each one under this place is told.
        let mut window = self.root;
        for _ in 0..32 {
            let under = self.link.xinput_xi_query_pointer(window, self.pointer)?.reply()?.child;
            if under == x11rb::NONE {
                break;
            }
            window = under;
            let _ = self.link.xinput_xi_change_cursor(window, self.blank, self.pointer)?.check();
        }
        Ok(())
    }

    /// A key of the user that the program in front did not hear, once more from the second keyboard.
    fn hand_on(&self, code: u8, down: bool, focus: xproto::Window) -> Result<(), Problem> {
        self.link.xinput_xi_set_focus(focus, x11rb::CURRENT_TIME, self.keyboard)?.check()?;
        self.send(if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT }, code, (0.0, 0.0))
    }
}

impl Drop for Second {
    fn drop(&mut self) {
        let _ = remove(&self.link, self.pointer);
    }
}

fn remove(link: &RustConnection, pointer: u16) -> Result<(), Problem> {
    let gone = xinput::HierarchyChangeDataRemoveMaster { deviceid: pointer, return_mode: xinput::ChangeMode::FLOAT, return_pointer: 0, return_keyboard: 0 };
    link.xinput_xi_change_hierarchy(&[xinput::HierarchyChange { len: 3, data: xinput::HierarchyChangeData::RemoveMaster(gone) }])?.check()?;
    Ok(())
}

/// Takes away the pointers that programs left behind; `whose` says which, by the number of the process.
fn sweep(whose: impl Fn(u32) -> bool) -> Result<(), Problem> {
    let (link, _) = connect()?;
    link.xinput_xi_query_version(2, 2)?.reply()?;
    for one in link.xinput_xi_query_device(xinput::Device::ALL_MASTER)?.reply()?.infos {
        let name = String::from_utf8_lossy(&one.name).into_owned();
        let owner = name.strip_prefix(NAME).and_then(|rest| rest.trim().strip_suffix(" pointer")).and_then(|pid| pid.parse().ok());
        if owner.is_some_and(&whose) {
            remove(&link, one.deviceid)?;
        }
    }
    Ok(())
}

/// The helper: waits until the program that started it has ended, however that happened.
pub fn helper_main(arguments: &[String]) -> ! {
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    if let Some(pid) = arguments.first().and_then(|one| one.parse::<u32>().ok()) {
        let _ = sweep(|owner| owner == pid);
    }
    std::process::exit(0)
}

fn helper() -> Option<Child> {
    let exe = std::env::current_exe().ok()?;
    Command::new(exe).arg(HELPER_FLAG).arg(std::process::id().to_string()).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}

/// What the hands and the listener share.
#[derive(Default)]
struct Shared {
    second: Option<Second>,
    /// Buttons the model holds: the pointer cannot go while there are any.
    held: Vec<Button>,
    /// It has to go as soon as it can.
    owed: bool,
    /// When it went.
    gone: Option<Instant>,
}

impl Shared {
    fn retire(&mut self) {
        self.owed = !self.held.is_empty() && self.second.is_some();
        if !self.owed && self.second.take().is_some() {
            self.gone = Some(Instant::now());
        }
    }
}

type Common = Arc<Mutex<Shared>>;

fn lock(common: &Common) -> MutexGuard<'_, Shared> {
    common.lock().unwrap_or_else(|e| e.into_inner())
}

/// Tells which window has the keyboard, and whether its program hears only the last one.
struct Focus {
    link: RustConnection,
    known: HashMap<u32, bool>,
}

impl Focus {
    fn open() -> Result<Focus, Problem> {
        let (link, _) = connect()?;
        let _ = link.res_query_version(1, 2).ok().map(|asked| asked.reply());
        Ok(Focus { link, known: HashMap::new() })
    }

    /// The window with the keyboard, when its program would miss the keys of the normal one.
    fn deaf(&mut self) -> Option<xproto::Window> {
        let window = self.link.get_input_focus().ok()?.reply().ok()?.focus;
        if window <= 1 {
            return None;
        }
        let client = window & !self.link.setup().resource_id_mask;
        let deaf = match self.known.get(&client) {
            Some(known) => *known,
            None => {
                // One that cannot be told is treated with care.
                let deaf = self.process(window).is_none_or(crate::computer::access::linux::chromium);
                self.known.insert(client, deaf);
                deaf
            }
        };
        deaf.then_some(window)
    }

    /// From the X server and not from the window: a program in a container has another number there.
    fn process(&self, window: xproto::Window) -> Option<u32> {
        let ask = res::ClientIdSpec { client: window, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
        let told = self.link.res_query_client_ids(&[ask]).ok()?.reply().ok()?;
        told.ids.iter().find_map(|one| one.value.first().copied()).filter(|pid| *pid > 0)
    }
}

/// Only while the second pointer exists: hears that a key was pressed, and hands it on when the
/// program in front would miss it. Nothing is kept.
fn listen(common: Common, pointer: u16, keyboard: u16) -> Result<(), Problem> {
    let (link, root) = connect()?;
    link.xinput_xi_query_version(2, 2)?.reply()?;
    let mut focus = Focus::open()?;
    let keys = xinput::XIEventMask::RAW_KEY_PRESS | xinput::XIEventMask::RAW_KEY_RELEASE;
    link.xinput_xi_select_events(root, &[
        xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![keys] },
        xinput::EventMask { deviceid: xinput::Device::ALL.into(), mask: vec![xinput::XIEventMask::HIERARCHY] },
    ])?
    .check()?;
    // It may be gone already, and then nothing would ever be heard of that.
    let there = || -> Result<bool, Problem> { Ok(link.xinput_xi_query_device(xinput::Device::ALL_MASTER)?.reply()?.infos.iter().any(|one| one.deviceid == pointer)) };
    if !there()? {
        return Ok(());
    }
    loop {
        let (key, down) = match link.wait_for_event()? {
            Event::XinputHierarchy(_) if !there()? => return Ok(()),
            Event::XinputRawKeyPress(key) => (key, true),
            Event::XinputRawKeyRelease(key) => (key, false),
            _ => continue,
        };
        if key.deviceid == keyboard {
            continue;
        }
        let Some(window) = focus.deaf() else { continue };
        let mut shared = lock(&common);
        let Some(second) = shared.second.as_ref().filter(|one| one.pointer == pointer) else { return Ok(()) };
        let state = link.query_pointer(root)?.reply()?.mask;
        // With these held it is a command to the desktop, which has heard it already.
        let command = state.intersects(xproto::KeyButMask::MOD1 | xproto::KeyButMask::MOD4);
        if !command && writes(&link, key.detail as u8)? {
            let _ = second.hand_on(key.detail as u8, down, window);
        }
        if down {
            // The next keys arrive by themselves again.
            shared.retire();
        }
    }
}

/// A key for writing and moving in a text. Keys for sound and the like belong to the desktop.
fn writes(link: &RustConnection, code: u8) -> Result<bool, Problem> {
    let sym = link.get_keyboard_mapping(code, 1)?.reply()?.keysyms.first().copied().unwrap_or(0);
    let moves = matches!(sym, 0xff08 | 0xff09 | 0xff0d | 0xff50..=0xff57 | 0xff8d | 0xffaa..=0xffb9 | 0xffff);
    let holds = matches!(sym, 0xffe1..=0xffe4 | 0xfe03);
    Ok(moves || holds || (0x20..0xfd00).contains(&sym) || sym >= 0x0100_0000 && sym < 0x0111_0000)
}

pub struct Mouse {
    /// The normal pointer and keyboard.
    link: RustConnection,
    root: xproto::Window,
    pointer: Pointer,
    common: Common,
    focus: Focus,
    helper: Option<Child>,
    at: (f64, f64),
    /// The pointer rests somewhere on purpose, for a menu or a hint that shows under it.
    rests: bool,
    /// Where the user's pointer was when it was borrowed, and where the model left it.
    home: Option<((f64, f64), (f64, f64))>,
    keys: Vec<&'static str>,
}

impl Mouse {
    pub fn open(pointer: Pointer) -> Result<Mouse, String> {
        let words = |e: Problem| format!("The X11 display does not answer: {e}");
        let (link, root) = connect().map_err(words)?;
        link.xtest_get_version(2, 2).map_err(|e| e.to_string())?.reply().map_err(|_| "This X11 display takes no input from programs (XTEST is missing).")?;
        let mut mouse = Mouse {
            link,
            root,
            pointer,
            common: Common::default(),
            focus: Focus::open().map_err(words)?,
            helper: None,
            at: (0.0, 0.0),
            rests: false,
            home: None,
            keys: Vec::new(),
        };
        if pointer != Pointer::Shared {
            let _ = sweep(|owner| !std::path::Path::new(&format!("/proc/{owner}")).exists());
            // A display without a second pointer has to borrow the user's.
            let made = mouse.second().map(|_| ());
            lock(&mouse.common).retire();
            match made {
                Err(problem) if pointer == Pointer::Own => return Err(format!("This X11 display gives the model no pointer of its own: {problem}")),
                Err(_) => mouse.pointer = Pointer::Auto,
                Ok(()) => mouse.pointer = Pointer::Own,
            }
        }
        Ok(mouse)
    }

    fn own(&self) -> bool {
        self.pointer == Pointer::Own
    }

    /// The second pointer, made when there is none.
    fn second(&mut self) -> Result<MutexGuard<'_, Shared>, String> {
        if self.helper.is_none() {
            self.helper = helper();
        }
        let mut shared = lock(&self.common);
        if shared.second.is_none() {
            let made = Second::make().map_err(|e| e.to_string())?;
            let (common, pointer, keyboard) = (self.common.clone(), made.pointer, made.keyboard);
            shared.second = Some(made);
            shared.owed = false;
            let _ = std::thread::Builder::new().name("x11 keys".into()).spawn(move || drop(listen(common, pointer, keyboard)));
        }
        Ok(shared)
    }

    /// Before keys, and after an action: the second pointer goes when the program in front is deaf with it.
    fn clear_the_keyboard(&mut self) {
        if self.own() && lock(&self.common).second.is_some() && self.focus.deaf().is_some() {
            lock(&self.common).retire();
        }
    }

    /// It hears the usual keyboard only after it has asked the X server again which ones there are:
    /// the first letter would be lost.
    fn wait_until_heard(&mut self) {
        let left = lock(&self.common).gone.and_then(|gone| HEARD.checked_sub(gone.elapsed()));
        if let Some(left) = left.filter(|_| self.focus.deaf().is_some()) {
            std::thread::sleep(left);
        }
    }

    fn now(&self) -> Option<(f64, f64)> {
        let at = self.link.query_pointer(self.root).ok()?.reply().ok()?;
        Some((f64::from(at.root_x), f64::from(at.root_y)))
    }

    /// Input of the pointer the model works with.
    fn send(&mut self, kind: u8, detail: u8, to: (f64, f64)) -> Result<(), String> {
        let (link, root) = (&self.link, self.root);
        let sent = if self.own() {
            self.second()?.second.as_ref().map_or(Ok(()), |second| if kind == xproto::MOTION_NOTIFY_EVENT { second.go(to) } else { second.send(kind, detail, to) })
        } else {
            let made = || -> Result<(), Problem> {
                link.xtest_fake_input(kind, detail, 0, root, to.0.round() as i16, to.1.round() as i16, 0)?.check()?;
                Ok(())
            };
            made()
        };
        sent.map_err(|e| format!("The X11 display did not take the input: {e}"))
    }

    fn arrive(&mut self) -> Result<(), String> {
        if self.pointer == Pointer::Auto && self.home.is_none() {
            self.home = self.now().map(|home| (home, self.at));
        }
        if let Some((_, left)) = &mut self.home {
            *left = self.at;
        }
        self.send(xproto::MOTION_NOTIFY_EVENT, 0, self.at)
    }

    fn press_key(&self, sym: u32, down: bool) -> Result<(), Problem> {
        let setup = self.link.setup();
        let first = setup.min_keycode;
        let mapping = self.link.get_keyboard_mapping(first, setup.max_keycode - first + 1)?.reply()?;
        let width = usize::from(mapping.keysyms_per_keycode).max(1);
        let at = mapping.keysyms.iter().position(|one| *one == sym).ok_or("that key is not on this keyboard layout")?;
        let kind = if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT };
        self.link.xtest_fake_input(kind, first + (at / width) as u8, 0, x11rb::NONE, 0, 0, 0)?.check()?;
        Ok(())
    }
}

fn code_of(button: Button) -> u8 {
    match button {
        Button::Left => 1,
        Button::Middle => 2,
        Button::Right => 3,
    }
}

impl Hands for Mouse {
    fn name(&self) -> &'static str {
        if self.own() { "second pointer" } else { "mouse" }
    }
    fn own_pointer(&self) -> bool {
        self.own()
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.at = (x, y);
        self.rests = false;
        self.arrive()
    }
    fn hover(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.go(x, y)?;
        self.rests = true;
        Ok(())
    }
    fn press(&mut self, button: Button, _plain: bool) -> Result<(), String> {
        self.arrive()?;
        lock(&self.common).held.push(button);
        self.send(xproto::BUTTON_PRESS_EVENT, code_of(button), (0.0, 0.0))
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        if !lock(&self.common).held.contains(&button) {
            return Ok(());
        }
        let sent = self.send(xproto::BUTTON_RELEASE_EVENT, code_of(button), (0.0, 0.0));
        let mut shared = lock(&self.common);
        shared.held.retain(|b| *b != button);
        if shared.owed {
            shared.retire();
        }
        sent
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        self.arrive()?;
        for (notches, back, forward) in [(down, 4, 5), (right, 6, 7)] {
            for _ in 0..notches.unsigned_abs() {
                let code = if notches < 0 { back } else { forward };
                self.send(xproto::BUTTON_PRESS_EVENT, code, (0.0, 0.0))?;
                self.send(xproto::BUTTON_RELEASE_EVENT, code, (0.0, 0.0))?;
            }
        }
        Ok(())
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        let sym = keysym(name).ok_or_else(|| format!("there is no key “{name}”"))?;
        self.clear_the_keyboard();
        self.wait_until_heard();
        self.press_key(sym, down).map_err(|e| e.to_string())?;
        if let Some(held) = ["ctrl", "alt", "shift", "cmd"].into_iter().find(|one| *one == name) {
            self.keys.retain(|one| *one != held);
            if down {
                self.keys.push(held);
            }
        }
        Ok(())
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        use enigo::Keyboard;
        self.clear_the_keyboard();
        self.wait_until_heard();
        let mut keyboard = enigo::Enigo::new(&enigo::Settings::default()).map_err(|e| format!("Typing is unavailable: {e}"))?;
        keyboard.text(text).map_err(|e| format!("Typing failed: {e}"))
    }
    fn give_back(&mut self) {
        if !self.rests {
            self.clear_the_keyboard();
        }
        if let Some((home, left)) = self.home.take() {
            // The user took it meanwhile: it is theirs where it is.
            let moved = self.now().is_some_and(|now| (now.0 - left.0).abs() > 3.0 || (now.1 - left.1).abs() > 3.0);
            if !moved {
                let _ = self.send(xproto::MOTION_NOTIFY_EVENT, 0, home);
            }
        }
    }
    fn let_go(&mut self) {
        let held = lock(&self.common).held.clone();
        for button in held {
            let _ = self.release(button);
        }
        for key in std::mem::take(&mut self.keys) {
            let _ = keysym(key).map(|sym| self.press_key(sym, false));
        }
        self.rests = false;
        lock(&self.common).retire();
        self.give_back();
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.let_go();
        if let Some(mut helper) = self.helper.take() {
            drop(helper.stdin.take());
            let _ = helper.wait();
        }
    }
}

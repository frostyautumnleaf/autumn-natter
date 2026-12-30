//! Pointer and keys on Windows. A plain click is a touch, as in Autumn Air: the user's pointer is
//! not needed for it. For everything else (dragging, the wheel, the right button, resting on a
//! thing) the pointer of the mouse is borrowed for a moment and put back.

use super::super::desk::windows::{cursor, layout, pid_of, Aware};
use super::super::geometry::Layout;
use super::{Button, Hands, Pointer};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HWND, POINT, RECT};
use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::Pointer::POINTER_TOUCH_INFO;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::Pointer::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Windows takes a finger that stays down this long for a right click.
const LONG_PRESS: Duration = Duration::from_millis(1200);
const NOTCH: i32 = 120;

fn send(inputs: &[INPUT]) -> Result<(), String> {
    if unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) } as usize == inputs.len() {
        Ok(())
    } else {
        Err(String::from("Windows takes no input now; the screen may be locked or show a question of its own."))
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32, x: i32, y: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: x, dy: y, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn key(code: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(code), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// The real pointer to a real pixel, counted over all screens.
fn move_to(x: i32, y: i32) -> Result<(), String> {
    let side = |n| unsafe { GetSystemMetrics(n) };
    let (left, top, w, h) = (side(SM_XVIRTUALSCREEN), side(SM_YVIRTUALSCREEN), side(SM_CXVIRTUALSCREEN).max(2), side(SM_CYVIRTUALSCREEN).max(2));
    // In 65536ths of all screens together; the middle of the pixel, so that no rounding goes beside it.
    let part = |v: i32, from: i32, long: i32| ((f64::from(v - from) + 0.5) * 65536.0 / f64::from(long)) as i32;
    send(&[mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, 0, part(x, left, w), part(y, top, h))])
}

/// A key press that does nothing, after which Windows lets this program bring a window to the front.
pub fn nudge() {
    let _ = send(&[key(0xE8, 0, KEYBD_EVENT_FLAGS(0)), key(0xE8, 0, KEYEVENTF_KEYUP)]);
}

// ---- a finger -------------------------------------------------------------------------------------

#[derive(Default)]
struct Touch {
    at: (i32, i32),
    down: bool,
}

fn finger(at: (i32, i32), flags: POINTER_FLAGS) -> Result<(), String> {
    let mut info = POINTER_TOUCH_INFO::default();
    info.pointerInfo.pointerType = PT_TOUCH;
    info.pointerInfo.ptPixelLocation = POINT { x: at.0, y: at.1 };
    info.pointerInfo.pointerFlags = flags;
    info.touchMask = TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE;
    info.rcContact = RECT { left: at.0 - 2, top: at.1 - 2, right: at.0 + 2, bottom: at.1 + 2 };
    (info.orientation, info.pressure) = (90, 32000);
    unsafe { InjectTouchInput(&[info]) }.map_err(|e| format!("Windows does not take the touch: {}", e.message()))
}

// ---- programs that run as administrator -------------------------------------------------------------

fn level(process: HANDLE) -> Result<u32, bool> {
    unsafe {
        let mut token = HANDLE::default();
        if let Err(problem) = OpenProcessToken(process, TOKEN_QUERY, &mut token) {
            return Err(problem.code() == ERROR_ACCESS_DENIED.to_hresult());
        }
        let mut long = 0;
        let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut long);
        // Room for numbers as wide as a pointer, as the structure wants them.
        let mut data = vec![0u64; (long as usize).div_ceil(8).max(4)];
        let done = GetTokenInformation(token, TokenIntegrityLevel, Some(data.as_mut_ptr().cast()), (data.len() * 8) as u32, &mut long);
        let _ = CloseHandle(token);
        done.map_err(|_| false)?;
        let sid = (*data.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).saturating_sub(1);
        Ok(*GetSidSubAuthority(sid, last))
    }
}

/// Windows silently throws away the input of a normal program for one that runs as administrator.
fn reachable(window: HWND) -> Result<(), String> {
    static LAST: Mutex<(u32, bool)> = Mutex::new((0, false));
    let pid = if window.is_invalid() { 0 } else { pid_of(window) };
    if pid == 0 || pid == std::process::id() {
        return Ok(());
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != pid {
        let above = unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(process) => {
                    let theirs = level(process);
                    let _ = CloseHandle(process);
                    match (theirs, level(GetCurrentProcess())) {
                        (Ok(theirs), Ok(mine)) => theirs > mine,
                        (Err(refused), _) => refused,
                        _ => false,
                    }
                }
                Err(_) => false,
            }
        };
        *last = (pid, above);
    }
    if last.1 {
        return Err(String::from("This program runs as administrator, and Windows lets no normal program click or type in it. Ask the user to do this step."));
    }
    Ok(())
}

// ---- the hands ------------------------------------------------------------------------------------

pub struct Mouse {
    pointer: Pointer,
    layout: Layout,
    at: (f64, f64),
    /// A finger can be used.
    touches: bool,
    touch: Arc<Mutex<Touch>>,
    finger: bool,
    /// Where the user's pointer was when it was borrowed, and where the model left it.
    home: Option<((i32, i32), (i32, i32))>,
    keys: Vec<(u16, u16, bool)>,
    buttons: Vec<Button>,
}

pub fn open(pointer: Pointer) -> Result<Box<dyn Hands>, String> {
    let touches = pointer != Pointer::Shared && unsafe { InitializeTouchInjection(1, TOUCH_FEEDBACK_NONE) }.is_ok();
    if pointer == Pointer::Own && !touches {
        return Err(String::from("This computer takes no touches from programs, so the model cannot have a pointer of its own here. Choose “Automatic” in the Computer use window."));
    }
    Ok(Box::new(Mouse { pointer, layout: layout(), at: (0.0, 0.0), touches, touch: Arc::default(), finger: false, home: None, keys: Vec::new(), buttons: Vec::new() }))
}

impl Mouse {
    fn pixel(&self) -> (i32, i32) {
        let (x, y) = self.layout.real(self.at.0, self.at.1);
        (x.floor() as i32, y.floor() as i32)
    }

    /// Take the user's pointer to where the model's is.
    fn borrow(&mut self) -> Result<(), String> {
        let to = self.pixel();
        if self.pointer != Pointer::Shared && self.home.is_none() {
            self.home = cursor().map(|home| (home, to));
        }
        if let Some((_, left)) = &mut self.home {
            *left = to;
        }
        move_to(to.0, to.1)
    }

    fn under(&self) -> HWND {
        let (x, y) = self.pixel();
        unsafe { WindowFromPoint(POINT { x, y }) }
    }

    fn code(&mut self, code: u16, down: bool) -> Result<(), String> {
        let (scan, extended) = unsafe { (MapVirtualKeyW(u32::from(code), MAPVK_VK_TO_VSC) as u16, is_extended(code)) };
        let mut flags = if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        if down {
            self.keys.push((code, scan, extended));
        } else {
            self.keys.retain(|k| k.0 != code);
            flags |= KEYEVENTF_KEYUP;
        }
        send(&[key(code, scan, flags)])
    }
}

/// These have a second key of the same number on the number pad.
fn is_extended(code: u16) -> bool {
    [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_INSERT, VK_DELETE, VK_LWIN].contains(&VIRTUAL_KEY(code))
}

fn named(name: &str) -> Option<u16> {
    Some(
        match name {
            "ctrl" => VK_CONTROL,
            "alt" => VK_MENU,
            "shift" => VK_SHIFT,
            "cmd" => VK_LWIN,
            "enter" => VK_RETURN,
            "tab" => VK_TAB,
            "space" => VK_SPACE,
            "backspace" => VK_BACK,
            "delete" => VK_DELETE,
            "escape" => VK_ESCAPE,
            "up" => VK_UP,
            "down" => VK_DOWN,
            "left" => VK_LEFT,
            "right" => VK_RIGHT,
            "home" => VK_HOME,
            "end" => VK_END,
            "pageup" => VK_PRIOR,
            "pagedown" => VK_NEXT,
            "insert" => VK_INSERT,
            "capslock" => VK_CAPITAL,
            _ => {
                let n = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=20).contains(n))?;
                return Some(VK_F1.0 + n - 1);
            }
        }
        .0,
    )
}

impl Hands for Mouse {
    fn name(&self) -> &'static str {
        if self.touches { "touch" } else { "mouse" }
    }
    fn own_pointer(&self) -> bool {
        self.touches
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        let _aware = Aware::on();
        self.at = (x, y);
        let to = self.pixel();
        if self.finger {
            if let Ok(mut touch) = self.touch.lock() {
                touch.at = to;
                return finger(to, POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT);
            }
        } else if !self.touches || self.home.is_some() {
            if let Some((_, left)) = &mut self.home {
                *left = to;
            } else if self.pointer != Pointer::Shared {
                self.home = cursor().map(|home| (home, to));
            }
            return move_to(to.0, to.1);
        }
        Ok(())
    }
    fn finger(&self) -> bool {
        self.finger
    }
    fn hover(&mut self, x: f64, y: f64) -> Result<(), String> {
        let _aware = Aware::on();
        self.at = (x, y);
        if self.pointer == Pointer::Own {
            return Ok(());
        }
        self.borrow()
    }
    fn press(&mut self, button: Button, plain: bool) -> Result<(), String> {
        let _aware = Aware::on();
        // The screens may stand differently than when this began.
        self.layout = layout();
        reachable(self.under())?;
        let touch = match self.pointer {
            // A right click comes here as a left one that is held; what else is not the left button needs the mouse.
            Pointer::Own => button == Button::Left,
            Pointer::Auto => self.touches && plain && button == Button::Left,
            Pointer::Shared => false,
        };
        if touch {
            let at = self.pixel();
            // A touch takes the pointer along in many programs.
            if self.home.is_none() {
                self.home = cursor().map(|home| (home, at));
            }
            match finger(at, POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT) {
                Ok(()) => {
                    self.finger = true;
                    *self.touch.lock().unwrap_or_else(|e| e.into_inner()) = Touch { at, down: true };
                    // Windows forgets a finger that says nothing for a tenth of a second.
                    let held = self.touch.clone();
                    std::thread::spawn(move || loop {
                        std::thread::sleep(Duration::from_millis(40));
                        let _aware = Aware::on();
                        let Ok(touch) = held.lock() else { return };
                        if !touch.down {
                            return;
                        }
                        let _ = finger(touch.at, POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT);
                    });
                    return Ok(());
                }
                Err(problem) if self.pointer == Pointer::Own => return Err(problem),
                // From now on with the mouse.
                Err(_) => self.touches = false,
            }
        }
        self.borrow()?;
        std::thread::sleep(Duration::from_millis(12));
        self.buttons.push(button);
        let flags = match button {
            Button::Left => MOUSEEVENTF_LEFTDOWN,
            Button::Right => MOUSEEVENTF_RIGHTDOWN,
            Button::Middle => MOUSEEVENTF_MIDDLEDOWN,
        };
        send(&[mouse(turned(flags), 0, 0, 0)])
    }
    fn release(&mut self, button: Button) -> Result<(), String> {
        let _aware = Aware::on();
        if std::mem::take(&mut self.finger) {
            let mut touch = self.touch.lock().unwrap_or_else(|e| e.into_inner());
            touch.down = false;
            return finger(touch.at, POINTER_FLAG_UP);
        }
        if !self.buttons.contains(&button) {
            return Ok(());
        }
        self.buttons.retain(|b| *b != button);
        let flags = match button {
            Button::Left => MOUSEEVENTF_LEFTUP,
            Button::Right => MOUSEEVENTF_RIGHTUP,
            Button::Middle => MOUSEEVENTF_MIDDLEUP,
        };
        send(&[mouse(turned(flags), 0, 0, 0)])
    }
    fn wheel(&mut self, right: i32, down: i32) -> Result<(), String> {
        let _aware = Aware::on();
        reachable(self.under())?;
        self.borrow()?;
        if down != 0 {
            send(&[mouse(MOUSEEVENTF_WHEEL, -down * NOTCH, 0, 0)])?;
        }
        if right != 0 {
            send(&[mouse(MOUSEEVENTF_HWHEEL, right * NOTCH, 0, 0)])?;
        }
        Ok(())
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        if down {
            reachable(unsafe { GetForegroundWindow() })?;
        }
        if let Some(code) = named(name) {
            return self.code(code, down);
        }
        let mut chars = name.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return Err(format!("there is no key “{name}”")) };
        // The key that carries the letter on the keyboard of the program in front.
        let found = unsafe {
            let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
            VkKeyScanExW(c as u32 as u16, layout)
        };
        if found == -1 || c as u32 > 0xffff {
            return if down { self.text(name) } else { Ok(()) };
        }
        self.code((found & 0xff) as u16, down)
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        reachable(unsafe { GetForegroundWindow() })?;
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' | '\t' => {
                    let code = if c == '\n' { VK_RETURN.0 } else { VK_TAB.0 };
                    self.code(code, true)?;
                    self.code(code, false)?;
                }
                _ => {
                    let mut wide = [0u16; 2];
                    let inputs: Vec<INPUT> = c.encode_utf16(&mut wide).iter().flat_map(|u| [key(0, *u, KEYEVENTF_UNICODE), key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
                    send(&inputs)?;
                }
            }
        }
        Ok(())
    }
    fn right_hold(&self) -> Option<Duration> {
        (self.pointer == Pointer::Own).then_some(LONG_PRESS)
    }
    fn give_back(&mut self) {
        let _aware = Aware::on();
        let Some((home, left)) = self.home.take() else { return };
        // The user took it meanwhile: it is theirs where it is.
        let moved = cursor().is_some_and(|now| now != home && ((now.0 - left.0).abs() > 4 || (now.1 - left.1).abs() > 4));
        if !moved {
            let _ = move_to(home.0, home.1);
        }
    }
    fn let_go(&mut self) {
        if self.finger {
            let _ = self.release(Button::Left);
        }
        for button in self.buttons.clone() {
            let _ = self.release(button);
        }
        for (code, _, _) in self.keys.clone() {
            let _ = self.code(code, false);
        }
        self.give_back();
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Left-handed people have their buttons turned round, for programs as well.
fn turned(flags: MOUSE_EVENT_FLAGS) -> MOUSE_EVENT_FLAGS {
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } == 0 {
        return flags;
    }
    match flags {
        MOUSEEVENTF_LEFTDOWN => MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_LEFTUP => MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_RIGHTDOWN => MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_RIGHTUP => MOUSEEVENTF_LEFTUP,
        other => other,
    }
}


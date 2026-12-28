//! The desktop behind the computer tool: the real screen on X11, Wayland (through the desktop
//! portal), macOS and Windows, or the private Wayland workspace that has a pointer of its own.
//! The pointer the agent moves is never the user's on X11 and in the workspace.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use super::computer::{Backend, Display, FrontWindow};
use super::screen::WindowEntry;
use crate::util::Watch;
use image::RgbaImage;
use std::cell::RefCell;
use std::time::Duration;

const SETTLE_AFTER_MOVE: Duration = Duration::from_millis(30);

pub struct Desk<'a> {
    chat: &'a str,
    workspace: bool,
    watch: &'a Watch,
    last: Option<(f64, f64)>,
    known: RefCell<Vec<Display>>,
}

impl<'a> Desk<'a> {
    pub fn new(chat: &'a str, workspace: bool, watch: &'a Watch, pointer: Option<(f64, f64)>) -> Desk<'a> {
        Desk { chat, workspace, watch, last: pointer, known: RefCell::new(Vec::new()) }
    }

    fn check(&self) -> Result<(), String> {
        if self.watch.expired() {
            Err(String::from("the action was stopped or timed out."))
        } else {
            Ok(())
        }
    }

    fn display_at(&self, x: f64, y: f64) -> u32 {
        let known = self.known.borrow();
        known
            .iter()
            .find(|d| d.contains(x, y))
            .or_else(|| known.iter().find(|d| d.primary))
            .or_else(|| known.first())
            .map_or(1, |d| d.id)
    }

    fn primary_id(&self) -> u32 {
        let known = self.known.borrow();
        known.iter().find(|d| d.primary).or_else(|| known.first()).map_or(1, |d| d.id)
    }
}

/// What a pointer must do, whatever it is made of.
trait Ptr {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), String>;
    fn button(&mut self, button: u8, pressed: bool) -> Result<(), String>;
    /// A modifier held down while a button is used.
    fn hold(&mut self, modifier: &str, pressed: bool) -> Result<(), String>;
}

fn keysym_of_modifier(name: &str) -> u32 {
    match name {
        "ctrl" => 0xffe3,
        "alt" => 0xffe9,
        "shift" => 0xffe1,
        _ => 0xffeb,
    }
}

#[cfg(target_os = "linux")]
struct AgentPtr<'p>(&'p mut crate::agent_pointer::AgentPointer);

#[cfg(target_os = "linux")]
impl Ptr for AgentPtr<'_> {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.0.move_to(x, y).map_err(|e| e.to_string())
    }
    fn button(&mut self, button: u8, pressed: bool) -> Result<(), String> {
        self.0.button(button, pressed).map_err(|e| e.to_string())
    }
    fn hold(&mut self, modifier: &str, pressed: bool) -> Result<(), String> {
        self.0.key(keysym_of_modifier(modifier), pressed).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
struct WorkspacePtr<'p>(&'p mut crate::wayland_workspace::Workspace);

#[cfg(target_os = "linux")]
impl Ptr for WorkspacePtr<'_> {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.0.move_to(x, y)
    }
    fn button(&mut self, button: u8, pressed: bool) -> Result<(), String> {
        self.0.button(button, pressed)
    }
    fn hold(&mut self, modifier: &str, pressed: bool) -> Result<(), String> {
        self.0.hold_modifier(modifier, pressed)
    }
}

#[cfg(target_os = "linux")]
struct PortalPtr(u32);

#[cfg(target_os = "linux")]
impl Ptr for PortalPtr {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        crate::desktop::wayland_pointer(self.0, x, y)
    }
    fn button(&mut self, button: u8, pressed: bool) -> Result<(), String> {
        match button {
            1..=3 => {
                let code = match button {
                    1 => 0x110,
                    2 => 0x112,
                    _ => 0x111,
                };
                crate::desktop::wayland_button(self.0, code, pressed)
            }
            4..=7 if pressed => {
                let step = if matches!(button, 4 | 6) { -1 } else { 1 };
                crate::desktop::wayland_scroll(self.0, button <= 5, step)
            }
            _ => Ok(()),
        }
    }
    fn hold(&mut self, modifier: &str, pressed: bool) -> Result<(), String> {
        crate::desktop::wayland_key(self.0, keysym_of_modifier(modifier), pressed)
    }
}

#[cfg(not(target_os = "linux"))]
struct EnigoPtr(enigo::Enigo);

#[cfg(not(target_os = "linux"))]
impl Ptr for EnigoPtr {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        use enigo::{Coordinate, Mouse};
        self.0.move_mouse(x, y, Coordinate::Abs).map_err(|e| e.to_string())
    }
    fn button(&mut self, button: u8, pressed: bool) -> Result<(), String> {
        use enigo::{Axis, Button, Direction, Mouse};
        let direction = if pressed { Direction::Press } else { Direction::Release };
        match button {
            1 => self.0.button(Button::Left, direction),
            2 => self.0.button(Button::Middle, direction),
            3 => self.0.button(Button::Right, direction),
            4 | 5 if pressed => self.0.scroll(if button == 4 { -1 } else { 1 }, Axis::Vertical),
            6 | 7 if pressed => self.0.scroll(if button == 6 { -1 } else { 1 }, Axis::Horizontal),
            _ => Ok(()),
        }
        .map_err(|e| e.to_string())
    }
    fn hold(&mut self, modifier: &str, pressed: bool) -> Result<(), String> {
        use enigo::{Direction, Keyboard};
        let key = enigo_modifier(modifier);
        self.0
            .key(key, if pressed { Direction::Press } else { Direction::Release })
            .map_err(|e| e.to_string())
    }
}

fn enigo_modifier(name: &str) -> enigo::Key {
    match name {
        "ctrl" => enigo::Key::Control,
        "alt" => enigo::Key::Alt,
        "shift" => enigo::Key::Shift,
        _ => enigo::Key::Meta,
    }
}

impl Desk<'_> {
    fn with_pointer<T>(&self, x: f64, y: f64, work: impl FnOnce(&mut dyn Ptr) -> Result<T, String>) -> Result<T, String> {
        self.check()?;
        #[cfg(target_os = "linux")]
        {
            if self.workspace {
                return crate::wayland_workspace::with_workspace(self.chat, |w| work(&mut WorkspacePtr(w)));
            }
            if crate::desktop::is_wayland() {
                return work(&mut PortalPtr(self.display_at(x, y)));
            }
            let mut work = Some(work);
            return crate::agent_pointer::with_pointer(|pointer| {
                let work = work.take().expect("the work runs once");
                work(&mut AgentPtr(pointer)).map_err(|e| e.into())
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (x, y);
            let enigo = enigo::Enigo::new(&enigo::Settings::default()).map_err(|e| format!("Desktop input is unavailable: {e}"))?;
            work(&mut EnigoPtr(enigo))
        }
    }

    fn at(&self) -> (f64, f64) {
        self.last.unwrap_or((0.0, 0.0))
    }

    fn pause(&self, duration: Duration) -> Result<(), String> {
        self.check()?;
        std::thread::sleep(duration);
        Ok(())
    }

    fn notches(&mut self, button_back: u8, button_forward: u8, amount: i64) -> Result<(), String> {
        let (x, y) = self.at();
        for _ in 0..amount.unsigned_abs() {
            let button = if amount > 0 { button_forward } else { button_back };
            self.with_pointer(x, y, |p| {
                p.button(button, true)?;
                p.button(button, false)
            })?;
        }
        Ok(())
    }
}

impl Backend for Desk<'_> {
    fn displays(&self) -> Result<Vec<Display>, String> {
        #[cfg(target_os = "linux")]
        let listed = if self.workspace {
            Ok(vec![crate::wayland_workspace::display()])
        } else if crate::desktop::is_wayland() {
            crate::desktop::wayland_displays(true)
        } else {
            crate::desktop::displays()
        };
        #[cfg(not(target_os = "linux"))]
        let listed = crate::desktop::displays();
        let mut listed = listed?;
        // The main display is number 1, as the tool says.
        listed.sort_by_key(|d| std::cmp::Reverse(d.primary));
        let made: Vec<Display> = listed
            .iter()
            .enumerate()
            .map(|(at, d)| Display {
                index: at as u32 + 1,
                id: d.id,
                x: f64::from(d.x),
                y: f64::from(d.y),
                width: f64::from(d.width),
                height: f64::from(d.height),
                primary: d.primary,
            })
            .collect();
        *self.known.borrow_mut() = made.clone();
        Ok(made)
    }

    fn capture(&self, display: &Display) -> Result<RgbaImage, String> {
        self.check()?;
        #[cfg(target_os = "linux")]
        if self.workspace {
            return crate::wayland_workspace::with_workspace(self.chat, |w| w.capture(self.watch));
        }
        crate::desktop::capture_display(display.id).map(|(_, image)| image)
    }

    fn cursor(&self) -> Result<(f64, f64), String> {
        #[cfg(target_os = "linux")]
        if self.workspace {
            return crate::wayland_workspace::with_workspace(self.chat, |w| {
                let (x, y) = w.position();
                Ok((f64::from(x), f64::from(y)))
            });
        }
        self.last.ok_or_else(|| String::from("the pointer has not been moved yet."))
    }

    fn draws_pointer(&self) -> bool {
        !self.workspace
    }

    fn user_pointer(&self) -> Option<(f64, f64)> {
        if self.workspace {
            return None;
        }
        #[cfg(target_os = "linux")]
        if crate::desktop::is_wayland() {
            return None;
        }
        use enigo::{Enigo, Mouse, Settings};
        let (x, y) = Enigo::new(&Settings::default()).ok()?.location().ok()?;
        Some((f64::from(x), f64::from(y)))
    }

    fn move_to(&mut self, x: f64, y: f64) -> Result<(), String> {
        let (px, py) = (x.round() as i32, y.round() as i32);
        self.with_pointer(x, y, |p| p.move_to(px, py))?;
        self.last = Some((x, y));
        Ok(())
    }

    fn click(&mut self, x: f64, y: f64, button: &str, count: u8, mods: &[&str]) -> Result<(), String> {
        let number = match button {
            "right" => 3,
            "middle" => 2,
            _ => 1,
        };
        self.move_to(x, y)?;
        self.pause(SETTLE_AFTER_MOVE)?;
        for modifier in mods {
            self.with_pointer(x, y, |p| p.hold(modifier, true))?;
        }
        let mut result = Ok(());
        for _ in 0..count {
            result = self.with_pointer(x, y, |p| {
                let pressed = p.button(number, true);
                let released = p.button(number, false);
                pressed.and(released)
            });
            if result.is_err() {
                break;
            }
            if let Err(stop) = self.pause(SETTLE_AFTER_MOVE) {
                result = Err(stop);
                break;
            }
        }
        for modifier in mods.iter().rev() {
            let _ = self.with_pointer(x, y, |p| p.hold(modifier, false));
        }
        result
    }

    fn drag(&mut self, points: &[(f64, f64)]) -> Result<(), String> {
        let (sx, sy) = points[0];
        self.move_to(sx, sy)?;
        self.pause(Duration::from_millis(50))?;
        self.with_pointer(sx, sy, |p| p.button(1, true))?;
        let mut result = self.pause(Duration::from_millis(80));
        if result.is_ok() {
            for (x, y) in &points[1..] {
                result = self.move_to(*x, *y).and_then(|_| self.pause(Duration::from_millis(12)));
                if result.is_err() {
                    break;
                }
            }
        }
        if result.is_ok() {
            result = self.pause(Duration::from_millis(80));
        }
        let (ex, ey) = self.at();
        let released = self.with_pointer(ex, ey, |p| p.button(1, false));
        result.and(released)
    }

    fn scroll(&mut self, dx: i64, dy: i64) -> Result<(), String> {
        self.notches(4, 5, dy)?;
        self.notches(6, 7, dx)
    }

    fn key(&mut self, mods: &[&str], key: Option<&str>) -> Result<(), String> {
        self.check()?;
        key_press(self, mods, key)?;
        std::thread::sleep(Duration::from_millis(10));
        Ok(())
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        // One kind of line end and tab, so each of them is the key it stands for.
        let mut run = String::new();
        let text = text.replace("\r\n", "\n");
        for character in text.chars() {
            if matches!(character, '\n' | '\r' | '\t') {
                if !run.is_empty() {
                    self.type_run(&std::mem::take(&mut run))?;
                }
                self.key(&[], Some(if character == '\t' { "tab" } else { "enter" }))?;
            } else {
                run.push(character);
            }
        }
        if !run.is_empty() {
            self.type_run(&run)?;
        }
        Ok(())
    }

    fn front_window(&self) -> FrontWindow {
        #[cfg(target_os = "linux")]
        {
            if self.workspace || crate::desktop::is_wayland() {
                return self
                    .wayland_windows()
                    .and_then(|found| found.front)
                    .map(|window| window_front(&window))
                    .unwrap_or_default();
            }
            return x11_windows::front();
        }
        #[cfg(not(target_os = "linux"))]
        crate::desk_windows::snapshot()
            .and_then(|found| found.front)
            .map(|window| window_front(&window))
            .unwrap_or_default()
    }

    fn window_at(&self, x: f64, y: f64) -> Option<FrontWindow> {
        #[cfg(target_os = "linux")]
        {
            if self.workspace || crate::desktop::is_wayland() {
                let found = self.wayland_windows()?;
                return found
                    .stack
                    .iter()
                    .find(|window| window_front(window).contains(x, y) && window.bounds.is_some())
                    .map(window_front);
            }
            return x11_windows::at(x, y);
        }
        #[cfg(not(target_os = "linux"))]
        {
            #[cfg(windows)]
            return crate::desk_windows::window_at(x, y).map(|window| window_front(&window));
            #[cfg(not(windows))]
            {
                let found = crate::desk_windows::snapshot()?;
                found
                    .stack
                    .iter()
                    .find(|window| window_front(window).contains(x, y) && window.bounds.is_some())
                    .map(window_front)
            }
        }
    }

    fn window_stack(&self) -> Option<Vec<WindowEntry>> {
        #[cfg(target_os = "linux")]
        {
            if self.workspace || crate::desktop::is_wayland() {
                let found = self.wayland_windows()?;
                return Some(
                    found.stack.iter().filter_map(|w| Some((w.key.clone(), w.bounds?))).collect(),
                );
            }
            return x11_windows::stack();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let found = crate::desk_windows::snapshot()?;
            Some(found.stack.iter().filter_map(|w| Some((w.key.clone(), w.bounds?))).collect())
        }
    }

    fn resolve_app(&self, name: &str) -> String {
        #[cfg(target_os = "linux")]
        if !self.workspace {
            return launcher::resolve(name);
        }
        name.to_string()
    }

    fn open_app(&mut self, name: &str) -> Result<String, String> {
        #[cfg(target_os = "linux")]
        if self.workspace {
            crate::wayland_workspace::with_workspace(self.chat, |w| w.launch(name, self.watch))?;
            return Ok(name.to_string());
        }
        #[cfg(target_os = "linux")]
        if let Some(shown) = launcher::open(name)? {
            return Ok(shown);
        }
        #[cfg(target_os = "macos")]
        {
            // A bare name is looked up among installed applications; a path would run any bundle.
            if name.starts_with(['-', '.']) || name.contains(['/', ':']) {
                return Err(String::from("give the application's name, such as Safari, not a path."));
            }
            let done = std::process::Command::new("/usr/bin/open")
                .arg("-a")
                .arg(name)
                .output()
                .map_err(|_| String::from("the application could not be opened."))?;
            return if done.status.success() {
                Ok(name.to_string())
            } else {
                Err(format!("no application named {name} was found on this Mac."))
            };
        }
        #[cfg(windows)]
        return start_menu_app(name);
        #[cfg(not(any(windows, target_os = "macos")))]
        let report = super::open_app(name, self.watch);
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            if report.ok {
                Ok(name.to_string())
            } else {
                Err(report.output)
            }
        }
    }
}

/// The application of the Start menu by that name, started; the name it has there.
#[cfg(windows)]
fn start_menu_app(name: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    if name.contains(['\\', '/', ':', '"', '<', '>', '|']) || name.starts_with(['-', '.']) {
        return Err(String::from("give the application's name as the Start menu shows it, not a path."));
    }
    const SCRIPT: &str = "[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false; \
        $n = $env:AUTUMN_COMPUTER_USE_APP; $apps = Get-StartApps; \
        $a = $apps | Where-Object { $_.Name -eq $n } | Select-Object -First 1; \
        if (-not $a) { $p = '*' + [WildcardPattern]::Escape($n) + '*'; \
        $a = $apps | Where-Object { $_.Name -like $p } | Sort-Object { $_.Name.Length } | Select-Object -First 1 }; \
        if (-not $a) { exit 3 }; \
        Start-Process ('shell:AppsFolder\\' + $a.AppID); Write-Output $a.Name";
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| String::from("C:\\Windows"));
    let shell = std::path::Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    // The name travels in the environment, never in the script text.
    let done = std::process::Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("AUTUMN_COMPUTER_USE_APP", name)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|_| String::from("the application could not be opened."))?;
    if !done.status.success() {
        return Err(format!("no application named {name} was found in the Start menu."));
    }
    let said = String::from_utf8_lossy(&done.stdout);
    Ok(said.trim().lines().last().unwrap_or(name).to_string())
}

fn window_front(window: &crate::desk_windows::Window) -> FrontWindow {
    FrontWindow {
        app: window.app.clone(),
        app_id: window.app_id.clone(),
        title: window.title.clone(),
        pid: window.pid,
        bounds: window.bounds,
    }
}

#[cfg(target_os = "linux")]
impl Desk<'_> {
    /// The windows of the desktop this runs on, or of the private workspace.
    fn wayland_windows(&self) -> Option<crate::wayland_windows::Windows> {
        use crate::wayland_windows::{windows, Source};
        if self.workspace {
            let socket = crate::wayland_workspace::with_workspace(self.chat, |w| Ok(w.ipc_socket())).ok()??;
            return windows(&Source::Sway(socket));
        }
        windows(&crate::wayland_windows::session_source()?)
    }
}

impl Desk<'_> {
    fn type_run(&mut self, text: &str) -> Result<(), String> {
        self.check()?;
        #[cfg(target_os = "linux")]
        {
            if self.workspace {
                return crate::wayland_workspace::with_workspace(self.chat, |w| w.type_text(text, false, self.watch));
            }
            if crate::desktop::is_wayland() {
                let display = self.primary_id();
                for character in text.chars() {
                    self.check()?;
                    super::press_wayland_key(display, super::char_keysym(character))?;
                }
                return Ok(());
            }
        }
        use enigo::{Enigo, Keyboard, Settings};
        let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("Desktop input is unavailable: {e}"))?;
        enigo.text(text).map_err(|e| format!("Desktop typing failed: {e}"))
    }
}

fn named_keysym(name: &str) -> Option<u32> {
    Some(match name {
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
            c as u32
        }
    })
}

fn enigo_key(name: &str) -> Option<enigo::Key> {
    use enigo::Key;
    Some(match name {
        "enter" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "escape" => Key::Escape,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "capslock" => Key::CapsLock,
        "f1" => Key::F1, "f2" => Key::F2, "f3" => Key::F3, "f4" => Key::F4, "f5" => Key::F5,
        "f6" => Key::F6, "f7" => Key::F7, "f8" => Key::F8, "f9" => Key::F9, "f10" => Key::F10,
        "f11" => Key::F11, "f12" => Key::F12,
        other => {
            let mut chars = other.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            Key::Unicode(c)
        }
    })
}

fn key_press(desk: &mut Desk<'_>, mods: &[&str], key: Option<&str>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if desk.workspace {
            let Some(key) = key else { return Ok(()) };
            let mut parts: Vec<String> = mods
                .iter()
                .map(|m| if *m == "cmd" { String::from("super") } else { (*m).to_string() })
                .collect();
            parts.push(key.to_string());
            let chord = parts.join("+");
            let watch = desk.watch;
            return crate::wayland_workspace::with_workspace(desk.chat, |w| w.press(&chord, watch));
        }
        if crate::desktop::is_wayland() {
            let display = desk.primary_id();
            let keysym = match key {
                Some(name) => Some(named_keysym(name).ok_or_else(|| format!("the {name} key isn't on this keyboard layout."))?),
                None => None,
            };
            let mut held = Vec::new();
            let mut result = Ok(());
            for modifier in mods {
                let sym = keysym_of_modifier(modifier);
                result = desk.check().and_then(|_| crate::desktop::wayland_key(display, sym, true));
                if result.is_err() {
                    break;
                }
                held.push(sym);
            }
            if result.is_ok() {
                if let Some(sym) = keysym {
                    result = desk.check().and_then(|_| super::press_wayland_key(display, sym));
                }
            }
            for sym in held.into_iter().rev() {
                let _ = crate::desktop::wayland_key(display, sym, false);
            }
            return result;
        }
    }
    use enigo::{Direction, Enigo, Keyboard, Settings};
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("Desktop input is unavailable: {e}"))?;
    let target = match key {
        Some(name) => Some(enigo_key(name).ok_or_else(|| format!("the {name} key isn't on this keyboard layout."))?),
        None => None,
    };
    let mut held = Vec::new();
    let mut result = Ok(());
    for modifier in mods {
        let modifier = enigo_modifier(modifier);
        if let Err(problem) = enigo.key(modifier, Direction::Press) {
            result = Err(problem.to_string());
            break;
        }
        held.push(modifier);
    }
    if result.is_ok() {
        if let Some(target) = target {
            result = enigo.key(target, Direction::Click).map_err(|e| e.to_string());
        }
    }
    for modifier in held.into_iter().rev() {
        let _ = enigo.key(modifier, Direction::Release);
    }
    result
}

#[cfg(target_os = "linux")]
mod x11_windows {
    //! Which window is in front and which windows are shown, read from the X server the way an
    //! EWMH window manager publishes them. Wayland shows no other app's windows.

    use super::{FrontWindow, WindowEntry};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, MapState, Window, WindowClass};
    use x11rb::rust_connection::RustConnection;

    fn connect() -> Option<(RustConnection, Window)> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots[screen].root;
        Some((connection, root))
    }

    fn atom(connection: &RustConnection, name: &str) -> Option<u32> {
        let found = connection.intern_atom(true, name.as_bytes()).ok()?.reply().ok()?.atom;
        (found != 0).then_some(found)
    }

    fn property(connection: &RustConnection, window: Window, name: &str) -> Vec<u8> {
        let Some(atom) = atom(connection, name) else { return Vec::new() };
        connection
            .get_property(false, window, atom, AtomEnum::ANY, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.value)
            .unwrap_or_default()
    }

    fn long_property(connection: &RustConnection, window: Window, name: &str) -> u32 {
        let raw = property(connection, window, name);
        if raw.len() >= 4 {
            u32::from_ne_bytes([raw[0], raw[1], raw[2], raw[3]])
        } else {
            0
        }
    }

    fn children(connection: &RustConnection, window: Window) -> Vec<Window> {
        connection
            .query_tree(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.children)
            .unwrap_or_default()
    }

    fn client(connection: &RustConnection, window: Window, depth: u32) -> Option<Window> {
        if !property(connection, window, "WM_CLASS").is_empty() {
            return Some(window);
        }
        if depth < 4 {
            for child in children(connection, window).into_iter().rev() {
                if let Some(found) = client(connection, child, depth + 1) {
                    return Some(found);
                }
            }
        }
        None
    }

    fn toplevel(connection: &RustConnection, mut window: Window, root: Window) -> Option<Window> {
        for _ in 0..32 {
            let reply = connection.query_tree(window).ok()?.reply().ok()?;
            if reply.parent == 0 || reply.parent == root {
                return Some(window);
            }
            window = reply.parent;
        }
        None
    }

    fn describe(connection: &RustConnection, root: Window, window: Window) -> FrontWindow {
        let mut title = property(connection, window, "_NET_WM_NAME");
        if title.is_empty() {
            title = property(connection, window, "WM_NAME");
        }
        let class = property(connection, window, "WM_CLASS");
        let names: Vec<String> = class
            .split(|b| *b == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect();
        let bounds = connection.get_geometry(window).ok().and_then(|c| c.reply().ok()).and_then(|geometry| {
            let at = connection.translate_coordinates(window, root, 0, 0).ok()?.reply().ok()?;
            Some([
                f64::from(at.dst_x),
                f64::from(at.dst_y),
                f64::from(geometry.width),
                f64::from(geometry.height),
            ])
        });
        FrontWindow {
            app: names.last().cloned().unwrap_or_default(),
            app_id: names.first().map(|n| n.to_lowercase()).unwrap_or_default(),
            title: String::from_utf8_lossy(&title).into_owned(),
            pid: long_property(connection, window, "_NET_WM_PID"),
            bounds,
        }
    }

    fn shown(connection: &RustConnection, root: Window) -> Vec<(Window, [f64; 4])> {
        let mut found = Vec::new();
        for window in children(connection, root).into_iter().rev() {
            let Some(attributes) = connection.get_window_attributes(window).ok().and_then(|c| c.reply().ok()) else {
                continue;
            };
            if attributes.map_state != MapState::VIEWABLE || attributes.class != WindowClass::INPUT_OUTPUT {
                continue;
            }
            let Some(geometry) = connection.get_geometry(window).ok().and_then(|c| c.reply().ok()) else {
                continue;
            };
            found.push((
                window,
                [
                    f64::from(geometry.x),
                    f64::from(geometry.y),
                    f64::from(geometry.width),
                    f64::from(geometry.height),
                ],
            ));
        }
        found
    }

    pub fn front() -> FrontWindow {
        let Some((connection, root)) = connect() else { return FrontWindow::default() };
        let active = long_property(&connection, root, "_NET_ACTIVE_WINDOW");
        if active != 0 {
            return describe(&connection, root, active);
        }
        // No EWMH window manager: the keys go to the focus, or under the pointer.
        let focus = connection.get_input_focus().ok().and_then(|c| c.reply().ok()).map(|r| r.focus).unwrap_or(0);
        if focus == 0 || focus == 1 || focus == root {
            return FrontWindow::default();
        }
        toplevel(&connection, focus, root)
            .and_then(|top| client(&connection, top, 0))
            .map(|window| describe(&connection, root, window))
            .unwrap_or_default()
    }

    pub fn at(x: f64, y: f64) -> Option<FrontWindow> {
        let (connection, root) = connect()?;
        for (window, [left, top, width, height]) in shown(&connection, root) {
            if !(left <= x && x < left + width && top <= y && y < top + height) {
                continue;
            }
            if let Some(found) = client(&connection, window, 0) {
                return Some(describe(&connection, root, found));
            }
            let active = long_property(&connection, root, "_NET_ACTIVE_WINDOW");
            return (active != 0).then(|| describe(&connection, root, active));
        }
        None
    }

    pub fn stack() -> Option<Vec<WindowEntry>> {
        let (connection, root) = connect()?;
        Some(shown(&connection, root).into_iter().map(|(window, bounds)| (window.to_string(), bounds)).collect())
    }
}

#[cfg(target_os = "linux")]
mod launcher {
    //! Applications by the name the launcher shows, as Unsloth opens them.

    use std::path::PathBuf;

    const APP_DIRS: [&str; 6] = [
        "~/.local/share/applications",
        "/usr/local/share/applications",
        "/usr/share/applications",
        "/var/lib/flatpak/exports/share/applications",
        "~/.local/share/flatpak/exports/share/applications",
        "/var/lib/snapd/desktop/applications",
    ];

    struct Entry {
        path: PathBuf,
        stem: String,
        shown: String,
        command: String,
    }

    fn entries() -> Vec<Entry> {
        let mut found = Vec::new();
        for folder in APP_DIRS {
            let folder = match folder.strip_prefix("~/") {
                Some(rest) => match dirs::home_dir() {
                    Some(home) => home.join(rest),
                    None => continue,
                },
                None => PathBuf::from(folder),
            };
            let Ok(listing) = std::fs::read_dir(&folder) else { continue };
            let mut names: Vec<_> = listing.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            for name in names {
                let Some(stem) = name.strip_suffix(".desktop") else { continue };
                let path = folder.join(&name);
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                let (mut shown, mut command, mut hidden, mut section) = (String::new(), String::new(), false, String::new());
                for line in text.lines() {
                    let line = line.trim();
                    if line.starts_with('[') {
                        section = line.to_string();
                    } else if section != "[Desktop Entry]" {
                        continue;
                    } else if let Some(value) = line.strip_prefix("Name=") {
                        if shown.is_empty() {
                            shown = value.to_string();
                        }
                    } else if let Some(value) = line.strip_prefix("Exec=") {
                        if command.is_empty() {
                            command = value.to_string();
                        }
                    } else if line == "NoDisplay=true" || line == "Hidden=true" {
                        hidden = true;
                    }
                }
                if hidden || shown.is_empty() || command.is_empty() {
                    continue;
                }
                found.push(Entry { path, stem: stem.to_string(), shown, command });
            }
        }
        found
    }

    /// The program an Exec line starts ("eog" for "env A=1 /usr/bin/eog %U"), as models name apps.
    fn program(command: &str) -> String {
        command
            .split_whitespace()
            .find(|word| *word != "env" && !word.contains('='))
            .map(|word| word.trim_matches('"').rsplit('/').next().unwrap_or("").to_lowercase())
            .unwrap_or_default()
    }

    fn find(name: &str) -> Option<Entry> {
        let wanted = name.to_lowercase();
        let mut best: Option<(usize, Entry)> = None;
        for entry in entries() {
            let folded = entry.shown.to_lowercase();
            let stem = entry.stem.to_lowercase();
            let rank = if folded == wanted || stem == wanted {
                0
            } else if wanted == stem.rsplit('.').next().unwrap_or("") || wanted == program(&entry.command) {
                1
            } else if folded.contains(&wanted) {
                2 + folded.len()
            } else {
                continue;
            };
            if best.as_ref().is_none_or(|(at, _)| rank < *at) {
                best = Some((rank, entry));
            }
        }
        best.map(|(_, entry)| entry)
    }

    pub fn resolve(name: &str) -> String {
        if name.contains('/') {
            return name.to_string();
        }
        find(name).map_or_else(|| name.to_string(), |entry| entry.stem)
    }

    /// Start the launcher entry by that name. None when the launcher knows no such application.
    pub fn open(name: &str) -> Result<Option<String>, String> {
        if name.contains('/') || name.starts_with(['-', '.']) {
            return Ok(None);
        }
        let Some(entry) = find(name) else { return Ok(None) };
        let mut command = if let Ok(gio) = which("gio") {
            let mut command = std::process::Command::new(gio);
            command.arg("launch").arg(&entry.path);
            command
        } else {
            let words: Vec<String> = entry
                .command
                .split_whitespace()
                .filter(|part| !part.starts_with('%'))
                .map(|part| part.trim_matches('"').to_string())
                .collect();
            let Some((first, rest)) = words.split_first() else { return Ok(None) };
            let mut command = std::process::Command::new(first);
            command.args(rest);
            command
        };
        use std::os::unix::process::CommandExt;
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|_| format!("{} could not be started.", entry.shown))?;
        Ok(Some(entry.shown))
    }

    fn which(program: &str) -> Result<PathBuf, ()> {
        let path = std::env::var_os("PATH").ok_or(())?;
        std::env::split_paths(&path).map(|dir| dir.join(program)).find(|candidate| candidate.is_file()).ok_or(())
    }
}

//! Screens and windows of macOS. It counts everything in points, on all screens together, so
//! nothing has to be converted.

use super::super::access::macos as ax;
use super::super::element::{Kind, Window};
use super::super::geometry::{ordered, Rect, Screen};
use super::OVERLAY;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMirrorsDisplay, CGDisplayMode, CGEvent, CGGetActiveDisplayList, CGMainDisplayID, CGWindowListCopyWindowInfo, CGWindowListOption};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MENU_BAR: &str = "menu bar";
pub const DOCK: &str = "dock";
pub const DESKTOP: &str = "desktop";

pub fn rect(r: &CGRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

// ---- screens --------------------------------------------------------------------------------------

/// The name of a screen is its number in the system.
pub fn screens() -> Result<Vec<Screen>, String> {
    let (mut ids, mut count) = ([0u32; 32], 0u32);
    unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) };
    let screens: Vec<Screen> = ids[..count as usize]
        .iter()
        // One that shows the same as another is no place of its own.
        .filter(|id| CGDisplayMirrorsDisplay(**id) == 0)
        .map(|id| {
            let mode = CGDisplayCopyDisplayMode(*id);
            let (wide, real) = (CGDisplayMode::width(mode.as_deref()), CGDisplayMode::pixel_width(mode.as_deref()));
            Screen { number: 0, name: id.to_string(), area: rect(&CGDisplayBounds(*id)), scale: if wide > 0 { real as f64 / wide as f64 } else { 1.0 }, main: *id == CGMainDisplayID() }
        })
        .collect();
    if screens.is_empty() {
        return Err(String::from("macOS shows no screen to this program."));
    }
    Ok(ordered(screens))
}

/// Where the user's pointer is.
pub fn pointer() -> Option<(f64, f64)> {
    let event = CGEvent::new(None)?;
    let at = CGEvent::location(Some(&event));
    Some((at.x, at.y))
}

/// Pictures leave our own pointer out, one way or the other (see `picture::macos`).
pub fn can_leave_out() -> bool {
    true
}

// ---- windows --------------------------------------------------------------------------------------

/// What the window server says of one window.
struct Known {
    id: i64,
    pid: i32,
    layer: i64,
    owner: String,
    title: String,
    frame: Rect,
    alpha: f64,
}

type Card = CFDictionary<CFString, CFType>;

fn listed() -> Vec<Known> {
    let Some(all) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else { return Vec::new() };
    // It is a list of dictionaries with names as keys.
    let all: CFRetained<CFArray<Card>> = unsafe { CFRetained::cast_unchecked(all) };
    all.iter()
        .map(|card| {
            let get = |name: &str| card.get(&CFString::from_str(name));
            let number = |name: &str| get(name).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64)).unwrap_or(0.0);
            let text = |name: &str| get(name).and_then(|v| v.downcast_ref::<CFString>().map(ToString::to_string)).unwrap_or_default();
            let frame = get("kCGWindowBounds")
                .and_then(|v| v.downcast::<CFDictionary>().ok())
                .map(|b| {
                    let b: CFRetained<Card> = unsafe { CFRetained::cast_unchecked(b) };
                    let side = |name: &str| b.get(&CFString::from_str(name)).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64)).unwrap_or(0.0);
                    Rect::new(side("X"), side("Y"), side("Width"), side("Height"))
                })
                .unwrap_or_default();
            Known {
                id: number("kCGWindowNumber") as i64,
                pid: number("kCGWindowOwnerPID") as i32,
                layer: number("kCGWindowLayer") as i64,
                owner: text("kCGWindowOwnerName"),
                title: text("kCGWindowName"),
                frame,
                alpha: get("kCGWindowAlpha").and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64)).unwrap_or(1.0),
            }
        })
        .collect()
}

/// (its name for people, its name in the system: "com.apple.finder")
pub fn program(pid: i32) -> (String, String) {
    static KNOWN: Mutex<Option<HashMap<i32, (String, String)>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    if known.len() > 400 {
        known.clear();
    }
    known
        .entry(pid)
        .or_insert_with(|| {
            autoreleasepool(|_| {
                let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return Default::default() };
                (app.localizedName().map(|n| n.to_string()).unwrap_or_default(), app.bundleIdentifier().map(|n| n.to_string().to_lowercase()).unwrap_or_default())
            })
        })
        .clone()
}

/// The programs that have something at the right end of the menu bar.
pub fn with_status_items() -> Vec<i32> {
    let mut pids: Vec<i32> = listed().iter().filter(|w| w.layer == 25 && w.frame.h <= 50.0 && w.owner != "Window Server").map(|w| w.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

/// The program that gets the keys.
fn front_pid(all: &[Known]) -> i32 {
    ax::front_pid().unwrap_or_else(|| all.iter().find(|w| w.layer == 0 && w.alpha > 0.0).map_or(0, |w| w.pid))
}

/// All windows, the front one first.
pub fn windows() -> Vec<Window> {
    let all = listed();
    let front = front_pid(&all);
    let me = std::process::id() as i32;
    let area = screens().map(|s| s.iter().find(|s| s.main).map(|s| s.area).unwrap_or_default()).unwrap_or_default();
    let mut above: Vec<Window> = Vec::new();
    let mut found: Vec<Window> = Vec::new();
    let mut below: Vec<Window> = Vec::new();
    let (mut dock, mut led) = (None, false);
    for w in &all {
        if w.owner == "Window Server" || w.alpha < 0.02 || w.frame.w < 4.0 || w.frame.h < 4.0 || w.title == OVERLAY || (w.pid == me && w.layer >= 1000) {
            continue;
        }
        let (name, id) = program(w.pid);
        let app = if name.is_empty() { w.owner.clone() } else { name };
        let make = |key: String, kind: Kind, frame: Rect| Window { key, app: app.clone(), app_id: id.clone(), title: w.title.clone(), pid: w.pid as u32, frame, inside: frame, kind, front: false, minimized: false, ..Window::default() };
        match (id.as_str(), w.layer) {
            // It lies over the whole screen, but only its bar is there for the user.
            ("com.apple.dock", _) => dock = Some(w.pid),
            ("com.apple.finder", ..=-1) => {
                if below.is_empty() {
                    below.push(Window { title: String::from("desktop"), ..make(DESKTOP.into(), Kind::Back, w.frame) });
                }
            }
            (_, ..=-1) | ("com.apple.windowmanager" | "com.apple.wallpaper.agent", _) => {}
            ("com.apple.notificationcenterui", _) => {
                // The same: a pane without colour, with the notices in it.
                if let Some(frame) = ax::notices(w.pid) {
                    above.push(make(w.id.to_string(), Kind::Notice, frame));
                }
            }
            (_, 0..=19) => {
                let first = w.pid == front && !led;
                led |= first;
                found.push(Window { front: first, ..make(w.id.to_string(), if w.layer == 8 { Kind::Dialog } else { Kind::Normal }, w.frame) });
            }
            // The things at the end of the menu bar are told with it.
            (_, 20..=100) if w.frame.h <= 50.0 || (w.frame.w >= area.w && w.frame.h >= area.h * 0.9) => {}
            (_, 20..=999) => above.push(make(w.id.to_string(), Kind::Popup, w.frame)),
            _ => {}
        }
    }
    let strip = |key: &str, pid: i32, frame: Rect| {
        let (app, app_id) = program(pid);
        Window { key: key.into(), app, app_id, title: key.into(), pid: pid as u32, frame, inside: frame, kind: Kind::Panel, front: false, minimized: false, ..Window::default() }
    };
    if let Some((pid, bar)) = dock.and_then(|pid| Some((pid, ax::dock(pid)?))).filter(|(_, bar)| all_seen(bar)) {
        above.push(strip(DOCK, pid, bar));
    }
    // A program that fills the screen hides the menu bar.
    let whole = found.iter().any(|w| w.front && w.frame.y <= area.y && w.frame.h >= area.h);
    if let Some(bar) = ax::menu_bar(front).filter(|_| !whole) {
        above.push(strip(MENU_BAR, front, bar));
    }
    // Windows of the front program before the others of the same height, as they lie.
    above.extend(found);
    above.extend(minimized());
    above.extend(below);
    above
}

/// A dock that is out of sight has its place outside the screens.
fn all_seen(bar: &Rect) -> bool {
    let (x, y) = bar.middle();
    screens().is_ok_and(|s| s.iter().any(|s| s.area.has(x, y)))
}

/// Windows in the Dock. Every program has to be asked for them, so only now and then.
fn minimized() -> Vec<Window> {
    static LAST: Mutex<Option<(Instant, Vec<Window>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, windows)) = last.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(3)) {
        return windows.clone();
    }
    let pids: Vec<i32> = autoreleasepool(|_| {
        let all = NSWorkspace::sharedWorkspace().runningApplications();
        all.iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular).map(|a| a.processIdentifier()).collect()
    });
    let mut found = Vec::new();
    for pid in pids.into_iter().filter(|p| *p > 0) {
        for (id, title) in ax::minimized(pid) {
            let (app, app_id) = program(pid);
            found.push(Window { key: id, app, app_id, title, pid: pid as u32, frame: Rect::default(), inside: Rect::default(), kind: Kind::Normal, front: false, minimized: true, ..Window::default() });
        }
    }
    *last = Some((Instant::now(), found.clone()));
    found
}

/// Brings a window to the front.
pub fn raise(window: &Window) -> bool {
    let pid = window.pid as i32;
    let app: CFRetained<AXUIElement> = unsafe { AXUIElement::new_application(pid) };
    let yes = CFBoolean::new(true);
    if let Some(at) = ax::window_of(&app, window) {
        ax::set(&at, "AXMinimized", CFBoolean::new(false));
        ax::act(&at, "AXRaise");
        ax::set(&at, "AXMain", yes);
    }
    ax::set(&app, "AXFrontmost", yes);
    autoreleasepool(|_| {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            app.unhide();
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    });
    let until = Instant::now() + Duration::from_millis(700);
    loop {
        if windows().iter().any(|w| w.front && w.key == window.key) {
            return true;
        }
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

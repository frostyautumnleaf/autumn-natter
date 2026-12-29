//! The element list of macOS programs, read over the accessibility service (AXUIElement).
//!
//! Every question goes to the other program, so everything wanted of a thing is asked for at once.
//! Tables are asked for the rows in sight only, menus are looked for where their window lies, and
//! programs with a Chromium inside are told that somebody listens.

use super::super::desk::macos::{program, with_status_items, DESKTOP, DOCK, MENU_BAR};
use super::super::element::{Element, Kind, Role, Silent, States, Tick, Told, Window};
use super::super::geometry::Rect;
use super::tree::{walk, Said, Shown, Tree};
use super::{amount, number, readable};
use objc2_application_services::{AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFHash, CFNumber, CFRetained, CFString, CFType, CGPoint, CGSize};
use std::collections::HashSet;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_millis(2500);
const LONGEST: usize = 2000;
type Thing = CFRetained<AXUIElement>;

pub const PERMISSION: &str = "macOS lets no program read or use other programs before the user allows it. Ask the user to switch Autumn Natter on under System Settings → Privacy & Security → Accessibility, and also under Screen & System Audio Recording, and to try again after that.";

// ---- questions ------------------------------------------------------------------------------------

fn ask(thing: &AXUIElement, what: &str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = std::ptr::null();
    let done = unsafe { thing.copy_attribute_value(&CFString::from_str(what), NonNull::from(&mut value)) };
    let value = NonNull::new(value.cast_mut()).filter(|_| done == AXError::Success)?;
    Some(unsafe { CFRetained::from_raw(value) })
}

pub fn set(thing: &AXUIElement, what: &str, value: &CFType) {
    unsafe { thing.set_attribute_value(&CFString::from_str(what), value) };
}

pub fn act(thing: &AXUIElement, what: &str) {
    unsafe { thing.perform_action(&CFString::from_str(what)) };
}

fn as_thing(value: CFRetained<CFType>) -> Option<Thing> {
    value.downcast::<AXUIElement>().ok()
}

fn as_things(value: CFRetained<CFType>) -> Vec<Thing> {
    let Ok(list) = value.downcast::<CFArray>() else { return Vec::new() };
    let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(as_thing).collect()
}

fn as_text(value: &CFType) -> Option<String> {
    if let Some(text) = value.downcast_ref::<CFString>() {
        return Some(text.to_string());
    }
    as_number(value).map(number)
}

fn as_number(value: &CFType) -> Option<f64> {
    value.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64).or_else(|| value.downcast_ref::<CFBoolean>().map(|b| f64::from(u8::from(b.as_bool()))))
}

fn text(thing: &AXUIElement, what: &str) -> String {
    ask(thing, what).and_then(|v| as_text(&v)).unwrap_or_default()
}

fn point(value: &CFType) -> Option<CGPoint> {
    let mut at = CGPoint { x: 0.0, y: 0.0 };
    let value = value.downcast_ref::<AXValue>()?;
    unsafe { value.value(AXValueType::CGPoint, NonNull::from(&mut at).cast()) }.then_some(at)
}

fn size(value: &CFType) -> Option<CGSize> {
    let mut size = CGSize { width: 0.0, height: 0.0 };
    let value = value.downcast_ref::<AXValue>()?;
    unsafe { value.value(AXValueType::CGSize, NonNull::from(&mut size).cast()) }.then_some(size)
}

fn place(thing: &AXUIElement) -> Option<Rect> {
    let (at, size) = (point(&*ask(thing, "AXPosition")?)?, size(&*ask(thing, "AXSize")?)?);
    Some(Rect::new(at.x, at.y, size.width, size.height))
}

fn app(pid: i32) -> Thing {
    unsafe { AXUIElement::new_application(pid) }
}

/// The number the window server has for a window. macOS tells it by a function without a header.
fn window_id(thing: &AXUIElement) -> Option<u32> {
    type Ask = unsafe extern "C" fn(*const AXUIElement, *mut u32) -> i32;
    static FOUND: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    let ask = (*FOUND.get_or_init(|| {
        let at = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"_AXUIElementGetWindow".as_ptr()) };
        (!at.is_null()).then(|| unsafe { std::mem::transmute::<*mut libc::c_void, Ask>(at) })
    }))?;
    let mut id = 0;
    (unsafe { ask(thing, &mut id) } == 0 && id != 0).then_some(id)
}

/// A window of the window server, as the program itself knows it.
pub fn window_of(app: &AXUIElement, window: &Window) -> Option<Thing> {
    let all = as_things(ask(app, "AXWindows")?);
    let place_of = |t: &Thing| place(t).is_some_and(|r| (r.x - window.frame.x).abs() < 3.0 && (r.y - window.frame.y).abs() < 3.0 && (r.w - window.frame.w).abs() < 3.0);
    all.iter()
        .find(|t| window_id(t).is_some_and(|id| id.to_string() == window.key))
        .or_else(|| all.iter().find(|t| !window.minimized && place_of(t)))
        .or_else(|| all.iter().find(|t| !window.title.is_empty() && text(t, "AXTitle") == window.title))
        .cloned()
}

pub fn front_pid() -> Option<i32> {
    let system = unsafe { AXUIElement::new_system_wide() };
    let front = as_thing(ask(&system, "AXFocusedApplication")?)?;
    let mut pid = 0;
    (unsafe { front.pid(NonNull::from(&mut pid)) } == AXError::Success && pid > 0).then_some(pid)
}

pub fn menu_bar(pid: i32) -> Option<Rect> {
    place(&*as_thing(ask(&app(pid), "AXMenuBar")?)?).filter(|r| !r.is_empty())
}

pub fn dock(pid: i32) -> Option<Rect> {
    as_things(ask(&app(pid), "AXChildren")?).iter().find(|t| text(t, "AXRole") == "AXList").and_then(|t| place(t)).filter(|r| !r.is_empty())
}

/// Where the notices are that the user sees now.
pub fn notices(pid: i32) -> Option<Rect> {
    let mut all: Option<Rect> = None;
    for window in as_things(ask(&app(pid), "AXWindows")?) {
        let mut open = vec![(window, 0)];
        while let Some((thing, deep)) = open.pop() {
            // The groups around them are as high as the screen; a notice says what it is.
            if text(&thing, "AXSubrole").starts_with("AXNotificationCenter") {
                all = place(&thing).map(|r| all.map_or(r, |a| a.join(&r))).or(all);
            } else if deep < 7 {
                open.extend(ask(&thing, "AXChildren").map(as_things).unwrap_or_default().into_iter().take(40).map(|t| (t, deep + 1)));
            }
        }
    }
    all
}

/// (number, title) of the windows that lie in the Dock.
pub fn minimized(pid: i32) -> Vec<(String, String)> {
    let all = ask(&app(pid), "AXWindows").map(as_things).unwrap_or_default();
    all.iter().filter(|t| ask(t, "AXMinimized").is_some_and(|v| as_number(&v) == Some(1.0))).filter_map(|t| Some((window_id(t)?.to_string(), text(t, "AXTitle")))).collect()
}

// ---- reading --------------------------------------------------------------------------------------

/// What is asked of every thing.
const ASKED: [&str; 26] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXHelp",
    "AXValue",
    "AXPosition",
    "AXSize",
    "AXEnabled",
    "AXFocused",
    "AXSelected",
    "AXExpanded",
    "AXDisclosing",
    "AXDisclosureLevel",
    "AXIdentifier",
    "AXPlaceholderValue",
    "AXMinValue",
    "AXMaxValue",
    "AXHidden",
    "AXRequired",
    "AXInvalid",
    "AXElementBusy",
    "AXMenuItemCmdChar",
    "AXMenuItemCmdModifiers",
    "AXMenuItemMarkChar",
    "AXARIACurrent",
];

pub struct Reader {
    /// Programs that were told that somebody listens.
    woken: Mutex<HashSet<i32>>,
}

impl Reader {
    pub fn open() -> Result<Reader, String> {
        if !unsafe { AXIsProcessTrusted() } {
            // macOS shows its own question, with a button that leads to the right page.
            static ASKED_FOR: AtomicBool = AtomicBool::new(false);
            if !ASKED_FOR.swap(true, Ordering::Relaxed) {
                let wish = CFDictionary::<CFString, CFType>::from_slices(&[&*CFString::from_static_str("AXTrustedCheckOptionPrompt")], &[CFBoolean::new(true).as_ref()]);
                unsafe { AXIsProcessTrustedWithOptions(Some(wish.as_opaque())) };
            }
            return Err(PERMISSION.into());
        }
        // A program that hangs shall not hang this one.
        unsafe { AXUIElement::new_system_wide().set_messaging_timeout(1.0) };
        Ok(Reader { woken: Mutex::default() })
    }

    /// What is in these windows, in the same order.
    pub fn read(&self, windows: &[Window]) -> Vec<Told> {
        std::thread::scope(|scope| {
            let all: Vec<_> = windows.iter().map(|window| scope.spawn(move || self.window(window))).collect();
            all.into_iter().map(|one| one.join().unwrap_or_else(|_| Told { silent: Some(Silent::Mute), ..Told::default() })).collect()
        })
    }

    fn window(&self, window: &Window) -> Told {
        let quiet = |why| Told { silent: Some(why), ..Told::default() };
        let pid = window.pid as i32;
        let app = app(pid);
        let kids = |thing: &AXUIElement| ask(thing, "AXChildren").map(as_things).unwrap_or_default();
        let first = !matches!(window.kind, Kind::Panel | Kind::Back) && self.woken.lock().is_ok_and(|mut w| w.insert(pid));
        if first {
            // Electron waits for this one; Chrome and Firefox for the sign of the screen reader.
            set(&app, "AXManualAccessibility", CFBoolean::new(true));
            if reads_on_demand(&window.app_id) {
                set(&app, "AXEnhancedUserInterface", CFBoolean::new(true));
            }
        }
        let find = || -> Option<Node> {
            let list = |things: Vec<Thing>| Some(Node { thing: None, kids: Some(things), role: Role::Panel, kind: String::new(), in_row: false, pid });
            let one = |thing: Thing, role| Some(Node { thing: Some(thing), kids: None, role, kind: String::new(), in_row: false, pid });
            match window.key.as_str() {
                MENU_BAR => {
                    let mut all = kids(&*as_thing(ask(&app, "AXMenuBar")?)?);
                    for owner in with_status_items() {
                        if let Some(bar) = ask(&self::app(owner), "AXExtrasMenuBar").and_then(as_thing) {
                            all.extend(kids(&bar));
                        }
                    }
                    list(all)
                }
                DOCK => list(kids(kids(&app).iter().find(|t| text(t, "AXRole") == "AXList")?)),
                DESKTOP => one(kids(&app).into_iter().find(|t| text(t, "AXRole") == "AXScrollArea")?, Role::Panel),
                _ if window.kind == Kind::Popup => list(vec![self.popup(&app, window)?]),
                _ if window.kind == Kind::Notice => list(ask(&app, "AXWindows").map(as_things)?),
                _ => window_of(&app, window).and_then(|t| one(t, Role::Window)).or_else(|| list(vec![self.popup(&app, window)?])),
            }
        };
        let until = Instant::now() + PATIENCE;
        let look = |until| find().map(|root| walk(&Asked { asked: names(&ASKED) }, root, window.inside, until));
        let Some(mut told) = look(until) else {
            return quiet(if text(&app, "AXRole").is_empty() { Silent::NoAnswer } else { Silent::Mute });
        };
        if first {
            // The page of a browser comes a moment after it was asked for.
            let empty = |told: &Told| told.elements.iter().enumerate().any(|(at, e)| e.role == Role::Document && !told.elements.iter().any(|c| c.parent == Some(at)));
            for _ in 0..8 {
                if told.elements.len() > 5 && !empty(&told) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
                match look(until + Duration::from_secs(2)) {
                    Some(again) => told = again,
                    None => break,
                }
            }
        }
        if told.elements.is_empty() {
            told.silent = Some(Silent::Mute);
        }
        told
    }

    /// A menu is no window for its program. What lies at its place leads to it.
    fn popup(&self, app: &AXUIElement, window: &Window) -> Option<Thing> {
        let (x, y) = window.frame.middle();
        for at in [y, window.frame.y + 14.0, window.frame.bottom() - 14.0] {
            let mut found: *const AXUIElement = std::ptr::null();
            let done = unsafe { app.copy_element_at_position(x as f32, at as f32, NonNull::from(&mut found)) };
            let Some(mut thing) = NonNull::new(found.cast_mut()).filter(|_| done == AXError::Success).map(|t| unsafe { CFRetained::from_raw(t) }) else { continue };
            // Up to the thing that fills the window.
            let mut best = None;
            for _ in 0..24 {
                let Some(r) = place(&thing) else { break };
                let role = text(&thing, "AXRole");
                if role == "AXApplication" || r.share_in(&window.frame.grow(14.0)) < 0.98 {
                    break;
                }
                let whole = matches!(role.as_str(), "AXMenu" | "AXWindow" | "AXPopover" | "AXSheet" | "AXHelpTag");
                best = Some(thing.clone());
                if whole {
                    break;
                }
                let Some(up) = ask(&thing, "AXParent").and_then(as_thing) else { break };
                thing = up;
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }
}

impl Drop for Reader {
    /// It costs those programs time as long as they believe that somebody listens.
    fn drop(&mut self) {
        let Ok(woken) = self.woken.lock() else { return };
        for pid in woken.iter() {
            let app = app(*pid);
            set(&app, "AXManualAccessibility", CFBoolean::new(false));
            if reads_on_demand(&program(*pid).1) {
                set(&app, "AXEnhancedUserInterface", CFBoolean::new(false));
            }
        }
    }
}

/// Browsers that tell what is in a page only when they are asked to.
fn reads_on_demand(id: &str) -> bool {
    ["com.google.chrome", "org.chromium.", "com.microsoft.edgemac", "com.brave.", "com.vivaldi.", "com.operasoftware.", "company.thebrowser.", "org.mozilla.", "app.zen-browser."].iter().any(|start| id.starts_with(start))
}

fn names(all: &[&'static str]) -> CFRetained<CFArray<CFString>> {
    let all: Vec<CFRetained<CFString>> = all.iter().map(|n| CFString::from_static_str(n)).collect();
    CFArray::from_retained_objects(&all)
}

struct Node {
    thing: Option<Thing>,
    /// Known already, instead of asking.
    kids: Option<Vec<Thing>>,
    role: Role,
    /// The role in the words of macOS.
    kind: String,
    in_row: bool,
    pid: i32,
}

struct Asked {
    asked: CFRetained<CFArray<CFString>>,
}

/// The answers of one thing.
struct Card(Option<CFRetained<CFArray<CFType>>>);

impl Card {
    fn get(&self, what: &str) -> Option<CFRetained<CFType>> {
        let at = ASKED.iter().position(|a| *a == what)?;
        // An answer that is missing is told as an error inside a value.
        self.0.as_ref()?.get(at).filter(|v| v.downcast_ref::<AXValue>().is_none_or(|v| unsafe { v.r#type() } != AXValueType::AXError))
    }
    fn text(&self, what: &str) -> String {
        self.get(what).and_then(|v| as_text(&v)).unwrap_or_default()
    }
    fn number(&self, what: &str) -> Option<f64> {
        self.get(what).and_then(|v| as_number(&v))
    }
    fn is(&self, what: &str) -> bool {
        self.number(what).is_some_and(|n| n != 0.0)
    }
}

impl Tree for Asked {
    type Node = Node;

    fn below(&self, node: &Node) -> Vec<(Node, Said)> {
        let list = |what: &str| node.thing.as_ref().and_then(|t| ask(t, what)).map(as_things).filter(|l| !l.is_empty());
        let kids = match (&node.kids, node.kind.as_str()) {
            (Some(known), _) => known.clone(),
            (None, "AXTable" | "AXOutline" | "AXGrid") => {
                let mut rows = list("AXHeader").into_iter().flatten().collect::<Vec<_>>();
                rows.extend(node.thing.as_ref().and_then(|t| ask(t, "AXHeader")).and_then(as_thing));
                rows.extend(list("AXVisibleRows").or_else(|| list("AXRows")).or_else(|| list("AXChildren")).unwrap_or_default());
                rows
            }
            (None, "AXList") => list("AXVisibleChildren").or_else(|| list("AXChildren")).unwrap_or_default(),
            _ => list("AXChildren").unwrap_or_default(),
        };
        kids.into_iter()
            .filter_map(|thing| {
                let (role, kind, said) = self.said(node, &thing)?;
                let in_row = node.in_row || matches!(role, Role::Row | Role::TreeItem);
                Some((Node { thing: Some(thing), kids: None, role, kind, in_row, pid: node.pid }, said))
            })
            .collect()
    }
}

impl Asked {
    fn said(&self, above: &Node, thing: &Thing) -> Option<(Role, String, Said)> {
        let mut values: *const CFArray = std::ptr::null();
        let done = unsafe { thing.copy_multiple_attribute_values(self.asked.as_opaque(), AXCopyMultipleAttributeOptions::empty(), NonNull::from(&mut values)) };
        let values = NonNull::new(values.cast_mut()).filter(|_| done == AXError::Success).map(|v| unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(v)) });
        let card = Card(values);
        let (kind, more) = (card.text("AXRole"), card.text("AXSubrole"));
        if matches!(kind.as_str(), "" | "AXScrollBar" | "AXSplitter" | "AXValueIndicator" | "AXColumn" | "AXGrowArea" | "AXMatte" | "AXRuler" | "AXRulerMarker") || card.is("AXHidden") {
            return None;
        }
        let mut role = role_of(&kind, &more, &above.kind);
        let mut element = Element { name: card.text("AXTitle"), hint: card.text("AXHelp"), ..Element::default() };
        let note = card.text("AXDescription");
        if element.name.trim().is_empty() {
            element.name = note;
        }
        if let (Some(at), Some(size)) = (card.get("AXPosition").and_then(|v| point(&v)), card.get("AXSize").and_then(|v| size(&v))) {
            element.at = Rect::new(at.x, at.y, size.width, size.height);
        }
        let value = card.get("AXValue");
        let said = value.as_deref().and_then(as_text);
        let number = value.as_deref().and_then(as_number);
        match role {
            Role::Text | Role::Item if kind == "AXStaticText" => {
                if let Some(said) = said.filter(|t| !t.trim().is_empty()) {
                    element.name = said;
                }
            }
            Role::Heading => element.level = number.unwrap_or(0.0).clamp(0.0, 9.0) as u8,
            Role::TextBox | Role::Choice => element.value = said.map(|t| t.chars().take(LONGEST).collect::<String>()).filter(|t| !t.is_empty()),
            Role::Slider | Role::Progress | Role::Number => {
                element.value = match number {
                    Some(now) => Some(amount(role, now, card.number("AXMinValue").unwrap_or(0.0), card.number("AXMaxValue").unwrap_or(0.0))),
                    None => said,
                }
            }
            _ => {}
        }
        if role == Role::Button {
            // The three buttons of a window say what they are only in their kind.
            let named = match more.as_str() {
                "AXCloseButton" => "close",
                "AXMinimizeButton" => "minimize",
                "AXZoomButton" | "AXFullScreenButton" => "full screen",
                "AXIncrementArrow" | "AXIncrementPage" => "up",
                "AXDecrementArrow" | "AXDecrementPage" => "down",
                _ => "",
            };
            if element.name.trim().is_empty() {
                element.name = named.into();
            }
        }
        if element.name.trim().is_empty() && (role.takes_text() || matches!(role, Role::Choice | Role::Slider | Role::Number | Role::Checkbox | Role::Radio)) {
            // The words beside it belong to it.
            if let Some(label) = ask(thing, "AXTitleUIElement").and_then(as_thing) {
                element.name = Some(text(&label, "AXValue")).filter(|t| !t.is_empty()).unwrap_or_else(|| text(&label, "AXTitle"));
            }
        }
        let empty = card.text("AXPlaceholderValue");
        if role.takes_text() && !empty.is_empty() {
            // A box that is empty may tell the grey words in it as what it holds.
            if element.value.as_deref() == Some(empty.as_str()) {
                element.value = None;
            }
            if element.name.is_empty() {
                element.name = empty;
            } else if element.hint.is_empty() {
                element.hint = empty;
            }
        }
        if (role.works() || role.drawn()) && element.name.is_empty() && element.hint.is_empty() {
            element.hint = readable(&card.text("AXIdentifier"));
        }
        if role == Role::MenuItem {
            element.keys = shortcut(&card.text("AXMenuItemCmdChar"), card.number("AXMenuItemCmdModifiers").unwrap_or(0.0) as u32);
            // A line between two groups of a menu.
            if element.name.is_empty() && !card.is("AXEnabled") {
                return None;
            }
        }
        if role == Role::Row && above.role == Role::Tree {
            role = Role::TreeItem;
            element.level = card.number("AXDisclosureLevel").unwrap_or(0.0).clamp(0.0, 9.0) as u8;
        }
        element.key = format!("{:x}.{:x}", above.pid, CFHash(Some(thing.as_ref())));
        let ticks = |n: f64| if n == 0.0 { Tick::Off } else if n == 1.0 { Tick::On } else { Tick::Partly };
        let marked = card.text("AXMenuItemMarkChar");
        element.states = States {
            focused: card.is("AXFocused") && !matches!(role, Role::Plain | Role::Panel | Role::Document),
            focusable: role.takes_text(),
            selected: match role {
                // Rows, things in a list, the menu that is open.
                Role::Row | Role::TreeItem | Role::Item | Role::Cell => card.is("AXSelected"),
                Role::Tab => number == Some(1.0) || card.is("AXSelected"),
                Role::Link => !matches!(card.text("AXARIACurrent").as_str(), "" | "false"),
                _ => false,
            },
            tick: match role {
                Role::Checkbox | Role::Radio | Role::Switch | Role::Toggle => Some(ticks(number.unwrap_or(0.0))),
                Role::MenuItem if !marked.is_empty() => Some(if marked == "-" { Tick::Partly } else { Tick::On }),
                _ => None,
            },
            open: match role {
                Role::MenuItem if kind == "AXMenuBarItem" => card.is("AXSelected").then_some(true),
                Role::TreeItem => card.get("AXDisclosing").map(|_| card.is("AXDisclosing")).filter(|open| *open || ask(thing, "AXDisclosedRows").is_some_and(|r| !as_things(r).is_empty())),
                _ if kind == "AXDisclosureTriangle" => Some(number == Some(1.0)),
                // Chrome says of every choice of a list that it is folded.
                Role::Item => card.is("AXExpanded").then_some(true),
                _ => card.get("AXExpanded").map(|_| card.is("AXExpanded")),
            },
            // Many plain things say they cannot be used, which means nothing.
            disabled: (role.works() || role.takes_text()) && card.get("AXEnabled").is_some() && !card.is("AXEnabled"),
            read_only: false,
            busy: card.is("AXElementBusy"),
            required: card.is("AXRequired"),
            wrong: !matches!(card.text("AXInvalid").as_str(), "" | "false" | "0"),
            default: false,
            many_lines: kind == "AXTextArea",
        };
        if role.takes_text() {
            let mut can = 0u8;
            let known = unsafe { thing.is_attribute_settable(&CFString::from_static_str("AXValue"), NonNull::from(&mut can)) } == AXError::Success;
            element.states.read_only = known && can == 0;
        }
        element.role = role;
        element.popup = kind == "AXPopover" || (kind == "AXMenu" && !element.at.is_empty());
        let shown = if element.at.is_empty() && (role.works() || role.takes_text() || kind == "AXMenu") { Shown::No } else { Shown::Yes };
        let leaf = match role {
            Role::Item if kind == "AXStaticText" => true,
            Role::Text | Role::Password | Role::Slider | Role::Progress | Role::Checkbox | Role::Radio | Role::Switch | Role::Tab => true,
            // The menu below it is read where its own window lies.
            Role::MenuItem => true,
            Role::TextBox => element.value.is_some() || kind == "AXTextArea",
            Role::Choice | Role::Button | Role::Toggle | Role::Image | Role::Heading => !element.name.is_empty(),
            _ => false,
        };
        let more = if matches!(kind.as_str(), "AXTable" | "AXOutline") {
            let count = |what: &'static str| {
                let mut many = 0;
                (unsafe { thing.attribute_value_count(&CFString::from_static_str(what), NonNull::from(&mut many)) } == AXError::Success).then_some(many.max(0) as usize)
            };
            count("AXVisibleRows").zip(count("AXRows")).map_or(0, |(seen, all)| if seen > 0 { all.saturating_sub(seen) } else { 0 })
        } else {
            0
        };
        let cuts = matches!(kind.as_str(), "AXScrollArea" | "AXTable" | "AXOutline" | "AXList" | "AXWebArea" | "AXBrowser");
        Some((role, kind, Said { element, shown, cuts, leaf, more }))
    }
}

/// How the keys of a menu item are written here: "cmd+shift+s".
fn shortcut(letter: &str, held: u32) -> String {
    if letter.trim().is_empty() {
        return String::new();
    }
    let mut keys = String::new();
    for (bit, name, on) in [(8, "cmd+", false), (4, "ctrl+", true), (2, "alt+", true), (1, "shift+", true)] {
        if (held & bit != 0) == on {
            keys.push_str(name);
        }
    }
    keys + &letter.to_lowercase()
}

fn role_of(kind: &str, more: &str, above: &str) -> Role {
    if kind == "AXStaticText" && above == "AXList" {
        // What Chrome makes of the choices of a list.
        return Role::Item;
    }
    match more {
        "AXSwitch" => return Role::Switch,
        "AXToggle" | "AXToggleButton" => return Role::Toggle,
        "AXTabButton" => return Role::Tab,
        "AXSecureTextField" => return Role::Password,
        "AXApplicationAlert" | "AXApplicationAlertDialog" => return Role::Alert,
        "AXApplicationStatus" | "AXApplicationLog" => return Role::Notice,
        "AXApplicationDialog" => return Role::Dialog,
        "AXUserInterfaceTooltip" => return Role::Tooltip,
        "AXTabPanel" => return Role::Panel,
        _ if more.starts_with("AXNotificationCenter") => return Role::Notice,
        _ if more.starts_with("AXLandmark") => return Role::Panel,
        _ => {}
    }
    match kind {
        "AXButton" | "AXColorWell" | "AXMenuButton" | "AXDisclosureTriangle" | "AXDockItem" => Role::Button,
        "AXCheckBox" => Role::Checkbox,
        "AXRadioButton" => Role::Radio,
        "AXPopUpButton" | "AXComboBox" => Role::Choice,
        "AXTextField" | "AXTextArea" | "AXSearchField" => Role::TextBox,
        "AXDateTimeArea" | "AXIncrementor" | "AXStepper" => Role::Number,
        "AXStaticText" => Role::Text,
        "AXHeading" => Role::Heading,
        "AXLink" => Role::Link,
        "AXImage" => Role::Image,
        "AXTable" | "AXGrid" => Role::Table,
        "AXOutline" => Role::Tree,
        "AXRow" => Role::Row,
        "AXCell" => Role::Cell,
        "AXList" => Role::List,
        "AXMenuBar" => Role::MenuBar,
        "AXMenu" => Role::Menu,
        "AXMenuItem" | "AXMenuBarItem" | "AXMenuExtra" => Role::MenuItem,
        "AXSlider" => Role::Slider,
        "AXProgressIndicator" | "AXBusyIndicator" | "AXLevelIndicator" | "AXRelevanceIndicator" => Role::Progress,
        "AXToolbar" => Role::Toolbar,
        "AXWebArea" => Role::Document,
        "AXSheet" | "AXDialog" | "AXWindow" | "AXDrawer" | "AXPopover" => Role::Dialog,
        "AXHelpTag" => Role::Tooltip,
        "AXTabGroup" | "AXBrowser" | "AXRadioGroup" => Role::Panel,
        "AXGroup" if above == "AXList" => Role::Item,
        "AXCanvas" => Role::Canvas,
        _ => Role::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_menus_are_written_as_the_model_writes_them() {
        assert_eq!(shortcut("S", 0), "cmd+s");
        assert_eq!(shortcut("S", 1), "cmd+shift+s");
        assert_eq!(shortcut("F", 4), "cmd+ctrl+f");
        assert_eq!(shortcut("\t", 0), "");
        assert_eq!(shortcut("D", 8 | 2), "alt+d");
    }
}

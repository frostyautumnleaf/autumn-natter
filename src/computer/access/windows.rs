//! The element list of Windows programs, read over UI Automation: Win32, WPF, WinForms, UWP and
//! WinUI, Chromium and Firefox, Office, Java and Qt.
//!
//! Every question goes to another program, so all that is wanted of a thing is asked for at once
//! (a cache request), one level of the tree after the other, and every window by its own thread.
#![allow(non_upper_case_globals)] // the names Windows gives its numbers

use super::super::desk::windows::{handle, layout, Aware};
use super::super::element::{Element, Kind, Role, Silent, States, Tick, Told, Window};
use super::super::geometry::{Layout, Placed, Rect};
use super::tree::{walk, Said, Shown, Tree};
use super::{amount, readable};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoIncrementMTAUsage, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, IsHungAppWindow, GA_ROOT};

const PATIENCE: Duration = Duration::from_millis(2500);
/// This program asked the service for something: it has to end in a way of its own, see `computer::leave`.
pub static USED: AtomicBool = AtomicBool::new(false);
const LONGEST: i32 = 2000;

/// What is asked of every thing.
const ASKED: [UIA_PROPERTY_ID; 38] = [
    UIA_RuntimeIdPropertyId,
    UIA_NamePropertyId,
    UIA_ControlTypePropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_IsOffscreenPropertyId,
    UIA_IsEnabledPropertyId,
    UIA_HasKeyboardFocusPropertyId,
    UIA_IsKeyboardFocusablePropertyId,
    UIA_AutomationIdPropertyId,
    UIA_ClassNamePropertyId,
    UIA_FrameworkIdPropertyId,
    UIA_HelpTextPropertyId,
    UIA_AcceleratorKeyPropertyId,
    UIA_AriaRolePropertyId,
    UIA_AriaPropertiesPropertyId,
    UIA_IsPasswordPropertyId,
    UIA_IsRequiredForFormPropertyId,
    UIA_NativeWindowHandlePropertyId,
    UIA_LevelPropertyId,
    UIA_HeadingLevelPropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_ValueValuePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId,
    UIA_RangeValueValuePropertyId,
    UIA_RangeValueMinimumPropertyId,
    UIA_RangeValueMaximumPropertyId,
    UIA_IsTogglePatternAvailablePropertyId,
    UIA_ToggleToggleStatePropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId,
    UIA_ExpandCollapseExpandCollapseStatePropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId,
    UIA_SelectionItemIsSelectedPropertyId,
    UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsScrollPatternAvailablePropertyId,
    UIA_IsGridItemPatternAvailablePropertyId,
    UIA_IsTextPatternAvailablePropertyId,
    UIA_LocalizedControlTypePropertyId,
];

pub struct Reader {
    automation: IUIAutomation,
    request: IUIAutomationCacheRequest,
    every: IUIAutomationCondition,
    /// Programs that were asked before: a browser makes its list only when somebody wants it.
    woken: Mutex<HashSet<u32>>,
}

// These objects belong to no thread; Windows says so of all of them.
unsafe impl Send for Reader {}
unsafe impl Sync for Reader {}

impl Reader {
    pub fn open() -> Result<Reader, String> {
        let no = |e: windows::core::Error| format!("Windows does not tell what the windows show (UI Automation): {}", e.message());
        unsafe {
            // From now on every thread of this program can use the service.
            let _ = CoIncrementMTAUsage();
            USED.store(true, Ordering::Relaxed);
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)).map_err(no)?;
            if let Ok(second) = automation.cast::<IUIAutomation2>() {
                let _ = second.SetConnectionTimeout(1200);
                let _ = second.SetTransactionTimeout(2500);
            }
            let request = automation.CreateCacheRequest().map_err(no)?;
            for one in ASKED {
                // Older versions do not know all of them.
                let _ = request.AddProperty(one);
            }
            let every = automation.CreateTrueCondition().map_err(no)?;
            Ok(Reader { automation, request, every, woken: Mutex::default() })
        }
    }

    /// What is in these windows, in the same order.
    pub fn read(&self, windows: &[Window]) -> Vec<Told> {
        let layout = layout();
        std::thread::scope(|scope| {
            let all: Vec<_> = windows
                .iter()
                .map(|window| {
                    let layout = &layout;
                    scope.spawn(move || {
                        let _aware = Aware::on();
                        self.window(window, layout)
                    })
                })
                .collect();
            all.into_iter().map(|one| one.join().unwrap_or_else(|_| Told { silent: Some(Silent::Mute), ..Told::default() })).collect()
        })
    }

    fn window(&self, window: &Window, layout: &Layout) -> Told {
        let quiet = |why| Told { silent: Some(why), ..Told::default() };
        let Some(at) = handle(window) else { return quiet(Silent::Mute) };
        if unsafe { IsHungAppWindow(at) }.as_bool() {
            return quiet(Silent::NoAnswer);
        }
        let Some(place) = layout.on(&real_of(window, layout)) else { return quiet(Silent::Mute) };
        let until = Instant::now() + PATIENCE;
        let look = |until| {
            // Wine knows only the longer way.
            let root = unsafe { self.automation.ElementFromHandleBuildCache(at, &self.request).or_else(|_| self.automation.ElementFromHandle(at)) }.ok()?;
            let tree = Asked { reader: self, window: at, place };
            Some(walk(&tree, Node { thing: root, role: Role::Window, in_row: false }, window.inside, until))
        };
        let Some(mut told) = look(until) else { return quiet(Silent::NoAnswer) };
        let first = self.woken.lock().is_ok_and(|mut w| w.insert(window.pid));
        if first && window.kind != Kind::Popup {
            // A browser begins with its list when it is asked for the first time.
            let page = |told: &Told| told.elements.iter().any(|e| e.role == Role::Document && told.elements.iter().all(|c| c.parent.is_none_or(|p| told.elements[p].key != e.key)));
            for _ in 0..8 {
                if told.elements.len() > 3 && !page(&told) {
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
}

fn real_of(window: &Window, layout: &Layout) -> Rect {
    let (x, y) = window.frame.middle();
    let (x, y) = layout.real(x, y);
    Rect::new(x, y, 1.0, 1.0)
}

struct Node {
    thing: IUIAutomationElement,
    role: Role,
    /// It lies in a row of a list.
    in_row: bool,
}

struct Asked<'a> {
    reader: &'a Reader,
    window: HWND,
    place: &'a Placed,
}

/// The answers that came with a thing.
struct Card<'a>(&'a IUIAutomationElement);

impl Card<'_> {
    fn get(&self, what: UIA_PROPERTY_ID) -> Option<VARIANT> {
        unsafe { self.0.GetCachedPropertyValue(what) }.ok()
    }
    fn is(&self, what: UIA_PROPERTY_ID) -> bool {
        self.get(what).and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
    }
    fn count(&self, what: UIA_PROPERTY_ID) -> i32 {
        self.get(what).and_then(|v| i32::try_from(&v).ok()).unwrap_or(0)
    }
    fn amount(&self, what: UIA_PROPERTY_ID) -> f64 {
        self.get(what).and_then(|v| f64::try_from(&v).ok()).unwrap_or(0.0)
    }
    fn text(&self, what: UIA_PROPERTY_ID) -> String {
        self.get(what).and_then(|v| BSTR::try_from(&v).ok()).map(|t| t.to_string()).unwrap_or_default()
    }
    /// The number that stays the same as long as the thing is there.
    fn key(&self) -> String {
        let Some(value) = self.get(UIA_RuntimeIdPropertyId) else { return String::new() };
        unsafe {
            let inner = &value.Anonymous.Anonymous;
            if inner.vt.0 != VT_ARRAY.0 | VT_I4.0 {
                return String::new();
            }
            let array = inner.Anonymous.parray;
            let (Ok(first), Ok(last)) = (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) else { return String::new() };
            let mut data = std::ptr::null_mut();
            if last < first || SafeArrayAccessData(array, &mut data).is_err() {
                return String::new();
            }
            let numbers = std::slice::from_raw_parts(data.cast::<i32>(), (last - first + 1) as usize);
            let key = numbers.iter().map(|n| format!("{n:x}")).collect::<Vec<_>>().join(".");
            let _ = SafeArrayUnaccessData(array);
            key
        }
    }
    fn place(&self) -> Rect {
        unsafe { self.0.CachedBoundingRectangle() }.map(|r| super::super::desk::windows::rect(&r)).unwrap_or_default()
    }
}

impl Tree for Asked<'_> {
    type Node = Node;

    fn below(&self, node: &Node) -> Vec<(Node, Said)> {
        let mut out = Vec::new();
        unsafe {
            let Ok(found) = node.thing.FindAllBuildCache(TreeScope_Children, &self.reader.every, &self.reader.request) else { return out };
            for n in 0..found.Length().unwrap_or(0) {
                let Ok(thing) = found.GetElement(n) else { continue };
                let Some((role, said)) = self.said(node, &thing) else { continue };
                let in_row = node.in_row || matches!(role, Role::Item | Role::Row | Role::TreeItem);
                out.push((Node { thing, role, in_row }, said));
            }
        }
        out
    }
}

impl Asked<'_> {
    fn said(&self, above: &Node, thing: &IUIAutomationElement) -> Option<(Role, Said)> {
        let card = Card(thing);
        let own = card.count(UIA_NativeWindowHandlePropertyId);
        if own != 0 {
            let own = HWND(own as isize as *mut std::ffi::c_void);
            // A dialog also hangs below the window it belongs to; it is told as a window of its own.
            if own != self.window && unsafe { GetAncestor(own, GA_ROOT) } == own {
                return None;
            }
        }
        let kind = UIA_CONTROLTYPE_ID(card.count(UIA_ControlTypePropertyId));
        if matches!(kind, UIA_ScrollBarControlTypeId | UIA_ThumbControlTypeId | UIA_SeparatorControlTypeId) {
            return None;
        }
        let aria = card.text(UIA_AriaRolePropertyId).to_lowercase();
        let marks = card.text(UIA_AriaPropertiesPropertyId).to_lowercase();
        let has = |mark: &str| marks.split(';').any(|m| m.trim() == mark);
        let class = card.text(UIA_ClassNamePropertyId);
        let kit = card.text(UIA_FrameworkIdPropertyId);
        let web = matches!(kit.as_str(), "Chrome" | "Gecko");
        let ticks = card.is(UIA_IsTogglePatternAvailablePropertyId);
        let picks = card.is(UIA_IsSelectionItemPatternAvailablePropertyId);
        let valued = card.is(UIA_IsValuePatternAvailablePropertyId);
        let read_only = valued && card.is(UIA_ValueIsReadOnlyPropertyId);
        let focusable = card.is(UIA_IsKeyboardFocusablePropertyId);
        let folds = card.is(UIA_IsExpandCollapsePatternAvailablePropertyId);
        let in_cells = card.is(UIA_IsGridItemPatternAvailablePropertyId);
        let mut element = Element { key: card.key(), name: card.text(UIA_NamePropertyId), hint: card.text(UIA_HelpTextPropertyId), keys: card.text(UIA_AcceleratorKeyPropertyId), ..Element::default() };
        let mut role = role_of(kind, &aria, &class, ticks);
        match role {
            Role::Plain if kind == UIA_CustomControlTypeId => {
                if in_cells {
                    role = Role::Cell;
                } else if ticks {
                    role = Role::Toggle;
                } else if picks {
                    role = Role::Item;
                } else if card.is(UIA_IsInvokePatternAvailablePropertyId) && !element.name.is_empty() {
                    role = Role::Button;
                }
            }
            Role::Row if in_cells && (above.role == Role::Row || aria.contains("cell")) => role = Role::Cell,
            Role::Text if card.count(UIA_HeadingLevelPropertyId) > HeadingLevel_None.0 => {
                role = Role::Heading;
                element.level = (card.count(UIA_HeadingLevelPropertyId) - HeadingLevel_None.0).clamp(0, 9) as u8;
            }
            Role::TextBox if card.is(UIA_IsPasswordPropertyId) => role = Role::Password,
            _ => {}
        }
        // The text of an editor: a document that is no web page.
        let editor = kind == UIA_DocumentControlTypeId && !web && focusable && card.is(UIA_IsTextPatternAvailablePropertyId);
        if editor {
            role = Role::TextBox;
        }
        if role == Role::Heading && element.level == 0 {
            element.level = card.count(UIA_LevelPropertyId).clamp(0, 9) as u8;
        }
        let real = card.place();
        element.at = self.place.units(&real);
        if role.takes_text() && role != Role::Password || (role == Role::Choice && valued) {
            let text = if editor { None } else { Some(card.text(UIA_ValueValuePropertyId)) };
            element.value = text.or_else(|| contents(thing)).map(|t| t.chars().take(LONGEST as usize).collect::<String>().replace("\r\n", "\n").replace('\r', "\n")).filter(|t| !t.is_empty());
        }
        if role == Role::Choice && element.value.is_none() {
            element.value = chosen(thing);
        }
        if card.is(UIA_IsRangeValuePatternAvailablePropertyId) && matches!(role, Role::Slider | Role::Progress | Role::Number) {
            element.value = Some(amount(role, card.amount(UIA_RangeValueValuePropertyId), card.amount(UIA_RangeValueMinimumPropertyId), card.amount(UIA_RangeValueMaximumPropertyId)));
        }
        // The columns of a file list are text boxes nobody can write in.
        if role == Role::TextBox && read_only && above.in_row {
            role = Role::Text;
            if let Some(value) = element.value.take() {
                element.name = value;
            }
        }
        if (role.works() || role.drawn()) && element.name.is_empty() && element.hint.is_empty() {
            element.hint = readable(&card.text(UIA_AutomationIdPropertyId));
        }
        if kind == UIA_TitleBarControlTypeId {
            element.name = String::from("title bar");
        }
        let radio = role == Role::Radio;
        let state = card.count(UIA_ToggleToggleStatePropertyId);
        element.states = States {
            focused: card.is(UIA_HasKeyboardFocusPropertyId) && !matches!(role, Role::Plain | Role::Panel),
            focusable,
            selected: picks && !radio && card.is(UIA_SelectionItemIsSelectedPropertyId),
            tick: if ticks {
                Some(match state {
                    0 => Tick::Off,
                    1 => Tick::On,
                    _ => Tick::Partly,
                })
            } else if radio {
                Some(if picks && card.is(UIA_SelectionItemIsSelectedPropertyId) { Tick::On } else { Tick::Off })
            } else {
                None
            },
            open: folds
                .then(|| match ExpandCollapseState(card.count(UIA_ExpandCollapseExpandCollapseStatePropertyId)) {
                    ExpandCollapseState_Collapsed => Some(false),
                    ExpandCollapseState_Expanded | ExpandCollapseState_PartiallyExpanded => Some(true),
                    _ => None,
                })
                .flatten(),
            disabled: !card.is(UIA_IsEnabledPropertyId),
            read_only: read_only && role.takes_text(),
            busy: has("busy=true"),
            required: has("required=true") || (role.takes_text() && card.is(UIA_IsRequiredForFormPropertyId)),
            wrong: has("invalid=true"),
            default: false,
            many_lines: editor || has("multiline=true"),
        };
        element.role = role;
        // A menu of the program itself, not the bar it hangs from.
        element.popup = role == Role::Menu && kind == UIA_MenuControlTypeId && element.at.h > 44.0 && above.role != Role::MenuBar;
        let away = card.is(UIA_IsOffscreenPropertyId);
        let shown = match (away, element.at.is_empty()) {
            (false, _) => Shown::Yes,
            (true, true) => Shown::No,
            (true, false) => Shown::Scrolled,
        };
        let leaf = match role {
            Role::Text | Role::Heading if !web => true,
            Role::Password | Role::Slider | Role::Progress | Role::Checkbox | Role::Radio => true,
            Role::TextBox => element.value.is_some() || editor,
            Role::Button | Role::Toggle | Role::Image => !element.name.is_empty() && !folds,
            Role::MenuItem | Role::Menu if !element.popup => element.states.open == Some(false),
            _ => false,
        };
        let cuts = card.is(UIA_IsScrollPatternAvailablePropertyId) || matches!(role, Role::List | Role::Tree | Role::Table | Role::Document);
        Some((role, Said { element, shown, cuts, leaf, more: 0 }))
    }
}

/// The text of a document, as much as is worth telling.
fn contents(thing: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let pattern: IUIAutomationTextPattern = thing.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        pattern.DocumentRange().ok()?.GetText(LONGEST).ok().map(|t| t.to_string())
    }
}

/// What is chosen in a list that is folded in.
fn chosen(thing: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let pattern: IUIAutomationSelectionPattern = thing.GetCurrentPatternAs(UIA_SelectionPatternId).ok()?;
        let one = pattern.GetCurrentSelection().ok()?.GetElement(0).ok()?;
        one.CurrentName().ok().map(|t| t.to_string()).filter(|t| !t.trim().is_empty())
    }
}

fn role_of(kind: UIA_CONTROLTYPE_ID, aria: &str, class: &str, ticks: bool) -> Role {
    // A web page says more exactly what a thing is.
    match aria {
        "switch" => return Role::Switch,
        "heading" => return Role::Heading,
        "row" => return Role::Row,
        "gridcell" | "cell" => return Role::Cell,
        "columnheader" | "rowheader" => return Role::Header,
        "alert" => return Role::Alert,
        "status" | "log" => return Role::Notice,
        "dialog" | "alertdialog" => return Role::Dialog,
        "canvas" => return Role::Canvas,
        "video" => return Role::Video,
        "textbox" | "searchbox" => return Role::TextBox,
        "spinbutton" => return Role::Number,
        _ => {}
    }
    match kind {
        UIA_ButtonControlTypeId if class == "ToggleSwitch" => Role::Switch,
        UIA_ButtonControlTypeId if ticks => Role::Toggle,
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => Role::Button,
        UIA_CheckBoxControlTypeId => Role::Checkbox,
        UIA_ComboBoxControlTypeId => Role::Choice,
        UIA_EditControlTypeId => Role::TextBox,
        UIA_HyperlinkControlTypeId => Role::Link,
        UIA_ImageControlTypeId => Role::Image,
        UIA_ListItemControlTypeId => Role::Item,
        UIA_ListControlTypeId => Role::List,
        UIA_MenuControlTypeId => Role::Menu,
        UIA_MenuBarControlTypeId => Role::MenuBar,
        UIA_MenuItemControlTypeId => Role::MenuItem,
        UIA_ProgressBarControlTypeId => Role::Progress,
        UIA_RadioButtonControlTypeId => Role::Radio,
        UIA_SliderControlTypeId => Role::Slider,
        UIA_SpinnerControlTypeId => Role::Number,
        UIA_StatusBarControlTypeId => Role::StatusBar,
        UIA_TabControlTypeId => Role::TabList,
        UIA_TabItemControlTypeId => Role::Tab,
        UIA_TextControlTypeId => Role::Text,
        UIA_ToolBarControlTypeId | UIA_AppBarControlTypeId => Role::Toolbar,
        UIA_ToolTipControlTypeId => Role::Tooltip,
        UIA_TreeControlTypeId => Role::Tree,
        UIA_TreeItemControlTypeId => Role::TreeItem,
        UIA_GroupControlTypeId | UIA_CalendarControlTypeId | UIA_TitleBarControlTypeId => Role::Panel,
        UIA_DataGridControlTypeId | UIA_TableControlTypeId => Role::Table,
        UIA_DataItemControlTypeId => Role::Row,
        UIA_HeaderItemControlTypeId => Role::Header,
        UIA_DocumentControlTypeId => Role::Document,
        UIA_WindowControlTypeId => Role::Dialog,
        _ => Role::Plain,
    }
}

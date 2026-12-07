// Browser and computer actions proposed by the Agentic badge.
//
// Browser use reuses the program's bounded web reader. Computer use is explicit per-chat opt-in
// and is implemented with cross-platform screen capture and input backends.

use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

mod actions;
mod browser;
mod browser_tools;
mod budget;
mod computer;
mod desk;
mod keys;
mod screen;

use crate::tools;

pub const COMPUTER_NAME: &str = "computer_use";
// The helper for a model that cannot work out where things are: the screenshot with rulers, and nine crops.
pub const COMPUTER_ASSIST_NAME: &str = "computer_assist";
const MAX_BROWSER_PAGE_CHARS: usize = 100_000;

#[derive(Default)]
struct BrowserSession {
    tabs: Vec<BrowserTab>,
    active: usize,
    revision: u64,
    pending: Option<BrowserPending>,
    screenshot: Option<crate::attach::Incoming>,
}

#[derive(Clone)]
struct BrowserPending {
    id: String,
    action: Value,
    result: Option<Value>,
}

#[derive(Default)]
struct BrowserTab {
    // The file of the workspace this tab shows, instead of a page.
    file: Option<String>,
    history: Vec<String>,
    current: Option<usize>,
    title: String,
    links: Vec<(String, String)>,
    page_text: String,
    page_html: String,
    revision: u64,
}

static BROWSERS: OnceLock<Mutex<HashMap<String, BrowserSession>>> = OnceLock::new();
static BROWSER_WAKE: OnceLock<Condvar> = OnceLock::new();
static BROWSER_ACTION_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub fn is_browser(name: &str) -> bool {
    browser_tools::is_tool(name)
}

pub fn browser_definitions() -> Vec<Value> {
    browser_tools::definitions()
}

pub fn browser_run(
    name: &str,
    raw: &str,
    chat: &str,
    workdir: &Path,
    watch: &crate::util::Watch,
    vision: bool,
) -> tools::Report {
    browser::run(name, raw, chat, workdir, watch, vision)
}

pub fn browser_step(chat: &str, action: &str) -> tools::Report {
    let direction = match action {
        "back" => -1,
        "forward" => 1,
        _ => 0,
    };
    match browser::step_fetch(chat, direction) {
        Ok(_) => tools::Report { ok: true, output: String::new() },
        Err(problem) => fail(&problem),
    }
}

pub fn close_browser_tab(chat: &str, tab: u64) -> tools::Report {
    browser::close_tab(chat, Some(tab))
}

pub fn is_tool(name: &str) -> bool {
    is_browser(name) || name == COMPUTER_NAME || name == COMPUTER_ASSIST_NAME
}

/// What an action on the computer is doing, and what it did. Nothing for arguments that name no
/// action yet.
pub fn computer_words(arguments: &Value) -> Option<(String, String)> {
    use actions::Action;
    let made = actions::parse_actions(arguments).ok()?;
    let one = |doing: &str, done: &str| (String::from(doing), String::from(done));
    let (mut doing, mut done) = match made.first()? {
        Action::Screenshot { .. } => one("Looking at the screen", "Looked at the screen"),
        Action::Assist { .. } => one("Looking at the screen with the helper view", "Looked at the screen with the helper view"),
        Action::Cursor => one("Checking the pointer", "Checked the pointer"),
        Action::Zoom { .. } => one("Looking closer at the screen", "Looked closer at the screen"),
        Action::Click { count: 2, .. } => one("Double-clicking", "Double-clicked"),
        Action::Click { count: 3, .. } => one("Triple-clicking", "Triple-clicked"),
        Action::Click { button: "right", .. } => one("Right-clicking", "Right-clicked"),
        Action::Click { .. } => one("Clicking", "Clicked"),
        Action::Move { .. } => one("Moving the pointer", "Moved the pointer"),
        Action::Drag { .. } => one("Dragging", "Dragged"),
        Action::Scroll { .. } => one("Scrolling", "Scrolled"),
        Action::Type { .. } => one("Typing", "Typed"),
        Action::Key { .. } => one("Pressing a key", "Pressed a key"),
        Action::Wait { .. } => one("Waiting", "Waited"),
        Action::OpenApp { name } => (format!("Opening {name}"), format!("Opened {name}")),
    };
    if made.len() > 1 {
        let more = format!(" (+{} more)", made.len() - 1);
        doing.push_str(&more);
        done.push_str(&more);
    }
    Some((doing, done))
}

pub fn live_words(name: &str, raw: &str) -> String {
    let parsed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    if name == COMPUTER_NAME && parsed.is_object() {
        if let Some((doing, _)) = computer_words(&parsed) {
            return doing;
        }
    }
    let action = parsed
        .get("action")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| tools::partial_text(raw.trim_start(), "action"));
    let label = if name == COMPUTER_ASSIST_NAME {
        "Looking at the screen with the helper view"
    } else if name == COMPUTER_NAME {
        match action.as_str() {
            "screenshot" => "Taking a desktop screenshot",
            "zoom" => "Zooming into the desktop",
            "open_app" => "Opening an app",
            "wait" => "Waiting on the desktop",
            "type" | "type_text" | "input_text" => "Typing on the desktop",
            "click" | "click_mouse" | "left_click" | "right_click" => "Clicking the desktop",
            "drag" | "drag_mouse" | "left_click_drag" => "Dragging on the desktop",
            "press" | "press_key" | "key" => "Pressing a desktop key",
            "scroll" => "Scrolling the desktop",
            "move" | "mouse_move" => "Moving the desktop pointer",
            "cursor" => "Checking the desktop pointer",
            _ => "Using the computer",
        }
    } else {
        match name {
            "browser_navigate" => "Opening a page",
            "browser_snapshot" => "Reading the page",
            "browser_find" => "Finding page content",
            "browser_click" => "Clicking the page",
            "browser_move_mouse" => "Moving over the page",
            "browser_drag" => "Dragging on the page",
            "browser_type" => "Filling a page field",
            "browser_select" => "Changing a page option",
            "browser_scroll" => "Scrolling the page",
            "browser_press_key" => "Pressing a page key",
            "browser_evaluate" => "Running page JavaScript",
            "browser_screenshot" => "Taking a browser screenshot",
            "browser_history" => "Looking through browser history",
            "browser_tabs" => "Managing browser tabs",
            "browser_read_file" => "Reading a workspace file",
            "browser_edit_file" => "Editing a workspace file",
            _ => "Using the browser",
        }
    };
    let details = [
        "url", "query", "path", "name", "ref", "link", "key", "text", "why",
    ]
    .into_iter()
    .find_map(|field| {
        parsed
            .get(field)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                let partial = tools::partial_text(raw.trim_start(), field);
                (!partial.trim().is_empty()).then_some(partial)
            })
    });
    match details {
        Some(detail) => format!("{label}: {}", detail.chars().take(180).collect::<String>()),
        None => label.to_string(),
    }
}

// The browser panel follows the tool session of the open chat. A URL is all the panel needs:
// the model still reads the bounded page text returned by the tool, and the embedded page is
// isolated from the program's own window.
pub fn browser_state(chat: &str) -> Value {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(held) = sessions.lock() else {
        return json!({"active": 0, "tabs": []});
    };
    let Some(session) = held.get(chat) else {
        return json!({"active": 0, "tabs": []});
    };
    let tabs = session
        .tabs
        .iter()
        .map(|tab| {
            let url = tab
                .current
                .and_then(|current| tab.history.get(current))
                .cloned();
            let text = tab.page_text.chars().take(16_000).collect::<String>();
            let links = tab
                .links
                .iter()
                .take(30)
                .map(|(label, url)| {
                    json!({
                        "label": label.chars().take(160).collect::<String>(),
                        "url": url,
                    })
                })
                .collect::<Vec<_>>();
            json!({"url": url, "title": &tab.title, "text": text, "links": links, "revision": tab.revision})
        })
        .collect::<Vec<_>>();
    let pending = session
        .pending
        .as_ref()
        .filter(|one| one.result.is_none())
        .map(|one| {
            json!({
                "id": one.id,
                "action": one.action,
            })
        });
    json!({"active": session.active + 1, "tabs": tabs, "revision": session.revision, "pending_action": pending})
}

pub fn browser_revision(chat: &str) -> u64 {
    BROWSERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|sessions| sessions.get(chat).map(|session| session.revision))
        .unwrap_or(0)
}

pub fn resolve_browser_action(chat: &str, id: &str, result: Value) -> bool {
    if result.to_string().len() > 4_000_000 {
        return false;
    }
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut held) = sessions.lock() else {
        return false;
    };
    let Some(session) = held.get_mut(chat) else {
        return false;
    };
    let Some(pending) = session.pending.as_mut() else {
        return false;
    };
    if pending.id != id || pending.result.is_some() {
        return false;
    }
    pending.result = Some(result);
    session.revision = session.revision.wrapping_add(1);
    BROWSER_WAKE.get_or_init(Condvar::new).notify_all();
    true
}

pub fn take_browser_screenshot(chat: &str) -> Option<crate::attach::Incoming> {
    BROWSERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?
        .get_mut(chat)?
        .screenshot
        .take()
}

pub fn select_browser_tab(chat: &str, one_based: u64) -> bool {
    let Some(index) = one_based.checked_sub(1) else {
        return false;
    };
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut held) = sessions.lock() else {
        return false;
    };
    let Some(session) = held.get_mut(chat) else {
        return false;
    };
    if index >= session.tabs.len() as u64 {
        return false;
    }
    session.active = index as usize;
    session.revision = session.revision.wrapping_add(1);
    true
}

pub fn browser_page(chat: &str, one_based: u64) -> Option<(String, String)> {
    let index = one_based.checked_sub(1)? as usize;
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let held = sessions.lock().ok()?;
    let tab = held.get(chat)?.tabs.get(index)?;
    let at = tab.current?;
    Some((tab.history.get(at)?.clone(), tab.page_html.clone()))
}

pub fn open_browser_url(chat: &str, url: &str, new_tab: bool) -> tools::Report {
    let url = url.trim();
    if url.len() > 2048 || !(url.starts_with("https://") || url.starts_with("http://")) {
        return fail("Enter a full public http:// or https:// address.");
    }
    match browser::open_page(chat, url, new_tab) {
        Ok(_) => tools::Report { ok: true, output: String::new() },
        Err(problem) => fail(&problem),
    }
}

// Record a navigation made directly in the native browser window. The page is rendered by the
// operating system's webview, while this small record keeps the chat's tab list and tool history
// in sync with it.
pub fn note_browser_navigation(chat: &str, one_based: u64, address: &str) -> Result<bool, String> {
    let url = crate::search::parse_public_browser_url(address)?;
    let index = one_based
        .checked_sub(1)
        .ok_or_else(|| String::from("Choose a one-based browser tab number."))?
        as usize;
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut held = sessions
        .lock()
        .map_err(|_| String::from("The browser session is busy."))?;
    let session = held
        .get_mut(chat)
        .ok_or_else(|| String::from("The browser session has expired."))?;
    let tab = session
        .tabs
        .get_mut(index)
        .ok_or_else(|| String::from("That browser tab is no longer available."))?;
    if tab
        .current
        .and_then(|current| tab.history.get(current))
        .is_some_and(|current| current == url.as_str())
    {
        return Ok(false);
    }
    if let Some(current) = tab.current {
        tab.history.truncate(current + 1);
    }
    tab.history.push(url.to_string());
    tab.current = Some(tab.history.len() - 1);
    if tab.history.len() > 20 {
        let excess = tab.history.len() - 20;
        tab.history.drain(..excess);
        tab.current = tab.current.map(|current| current.saturating_sub(excess));
    }
    tab.links.clear();
    tab.title.clear();
    tab.page_text.clear();
    tab.page_html.clear();
    tab.revision = tab.revision.saturating_add(1);
    session.revision = session.revision.wrapping_add(1);
    Ok(true)
}

pub fn note_browser_title(chat: &str, one_based: u64, title: &str) -> bool {
    let Some(index) = one_based.checked_sub(1).map(|value| value as usize) else {
        return false;
    };
    let title = title
        .chars()
        .filter(|character| !character.is_control())
        .take(100)
        .collect::<String>();
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut held) = sessions.lock() else {
        return false;
    };
    let Some(session) = held.get_mut(chat) else {
        return false;
    };
    let Some(tab) = session.tabs.get_mut(index) else {
        return false;
    };
    if tab.title == title {
        return false;
    }
    tab.title = title;
    tab.revision = tab.revision.wrapping_add(1);
    session.revision = session.revision.wrapping_add(1);
    true
}

pub fn note_browser_new_tab(chat: &str, address: &str) -> Result<u64, String> {
    let url = crate::search::parse_public_browser_url(address)?;
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut held = sessions
        .lock()
        .map_err(|_| String::from("The browser session is busy."))?;
    let session = held.entry(chat.to_string()).or_default();
    if session.tabs.len() >= 8 {
        session.tabs.remove(0);
    }
    let mut tab = BrowserTab::default();
    tab.history.push(url.to_string());
    tab.current = Some(0);
    tab.revision = 1;
    session.tabs.push(tab);
    session.active = session.tabs.len() - 1;
    session.revision = session.revision.wrapping_add(1);
    Ok(session.active as u64 + 1)
}

pub fn computer_definition(target: crate::store::ComputerTarget) -> Value {
    let workspace = uses_private_workspace(target);
    let os = if workspace {
        "a private Wayland workspace"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Linux"
    };
    let modifier = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
    let mut made = computer::definition(COMPUTER_NAME, os, modifier, coordinate_grid());
    if workspace {
        if let Some(Value::String(words)) = made.pointer_mut("/function/description") {
            words.push_str(" The workspace is separate from the user's screen: open_app starts a program by its command name, and the agent's own orange cursor marks the pointer.");
        }
    }
    made
}

pub struct ComputerResult {
    pub report: tools::Report,
    pub image: Option<crate::attach::Incoming>,
    // The crops of the helper view, after the image, in reading order.
    pub extra: Vec<crate::attach::Incoming>,
}

// The model the chat is talking to, which decides whether it answers in pixels or on a grid.
static MODEL: Mutex<String> = Mutex::new(String::new());

// The server the model runs on and the room its context has, which size the screenshots.
static SERVER: Mutex<Option<(String, u64)>> = Mutex::new(None);

pub fn note_server(base_url: &str, context: u64) {
    if let Ok(mut held) = SERVER.lock() {
        *held = Some((base_url.to_string(), context));
    }
}

fn image_budget() -> Option<std::sync::Arc<Mutex<budget::ImageBudget>>> {
    let (base_url, context) = SERVER.lock().ok()?.clone()?;
    if context == 0 {
        return None;
    }
    let count: budget::Count = Box::new(move |width, height| budget::llama_image_tokens(&base_url, width, height));
    Some(std::sync::Arc::new(Mutex::new(budget::ImageBudget::new(count, context))))
}

pub fn note_model(id: &str) {
    if let Ok(mut held) = MODEL.lock() {
        if held.as_str() != id {
            *held = id.to_string();
        }
    }
}

// Which models answer on a 0-1000 grid whatever the picture's size: the families named here, as
// Unsloth's "auto" setting has them. Every other model, the Qwen2 and Qwen2.5 vision towers and
// the ones that were never measured alike, is asked for picture pixels. That is the safe side
// of the doubt: a model that was never measured and is told to use a grid still reads where it
// wants to click off the picture in pixels (Qwen4 does), and on a picture that is wider than
// tall every y it gives then lands too high by the ratio of the sides.
fn coordinate_grid() -> bool {
    let model = MODEL.lock().map(|held| held.to_lowercase()).unwrap_or_default();
    let flat: String = model.chars().filter(|c| !matches!(c, '-' | '_' | ' ')).collect();
    flat.contains("qwen3vl")
        || flat.contains("qwen3.5")
        || flat.contains("qwen3.6")
        || flat.contains("qwen3.7")
        || flat.contains("qwen3.8")
        || flat.contains("qwen3.9")
        || flat.contains("gemma4")
        || (flat.contains("uitars") && !flat.contains("uitars1.5"))
        || flat.contains("gemini")
}

// Screenshots go to the model as JPEG at quality 80, as Unsloth sends them.
fn jpeg_incoming(image: &image::RgbaImage, name: &str) -> Result<crate::attach::Incoming, String> {
    let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
        .encode_image(&rgb)
        .map_err(|e| e.to_string())?;
    Ok(crate::attach::Incoming {
        name: name.to_string(),
        mime: String::from("image/jpeg"),
        data: format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)),
        text: String::new(),
    })
}

pub fn computer_run(
    raw: &str,
    chat: &str,
    target: crate::store::ComputerTarget,
    dangerous_shortcuts: bool,
    full_resolution: bool,
    vision: bool,
    watch: &crate::util::Watch,
) -> ComputerResult {
    match computer::parse(raw) {
        Ok(actions) => computer_exec(actions, chat, target, dangerous_shortcuts, full_resolution, vision, watch),
        Err(problem) => computer_fail(&format!("Error: {problem}")),
    }
}

// The helper view: the screen once more with rulers, and nine crops of it with the range each covers. It takes
// no action on the screen; only the screenshot it sends has the rulers.
pub fn computer_assist_run(
    raw: &str,
    chat: &str,
    target: crate::store::ComputerTarget,
    dangerous_shortcuts: bool,
    full_resolution: bool,
    vision: bool,
    watch: &crate::util::Watch,
) -> ComputerResult {
    let asked: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let mut body = json!({ "action": "assist" });
    if let Some(display) = asked.get("display").and_then(Value::as_u64) {
        body["display"] = json!(display);
    }
    match computer::parse(&body.to_string()) {
        Ok(actions) => computer_exec(actions, chat, target, dangerous_shortcuts, full_resolution, vision, watch),
        Err(problem) => computer_fail(&format!("Error: {problem}")),
    }
}

pub fn computer_assist_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": COMPUTER_ASSIST_NAME,
            "description": crate::tools::with_rule(String::from(
                "Use sparingly, and only after a computer_use screenshot has left you unable to tell where something is or what to click: it sends ten pictures and costs a great deal of context, so never call it as a habit, never twice in a row for the same screen, and not when the screenshot is clear enough to act on. It takes no action. It returns the screen once more with rulers and a dotted line every 100 units drawn on it, and the same screen cut into nine equal parts with the coordinate range each part covers. The rulers are on that one picture only. Then go on with computer_use.",
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "display": {
                        "type": "integer",
                        "description": "Which display to show. Leave it out for the one computer_use last showed."
                    }
                }
            }
        }
    })
}

fn computer_exec(
    actions: Vec<actions::Action>,
    chat: &str,
    target: crate::store::ComputerTarget,
    dangerous_shortcuts: bool,
    full_resolution: bool,
    vision: bool,
    watch: &crate::util::Watch,
) -> ComputerResult {
    if watch.expired() {
        return computer_fail("The computer action was stopped before it began.");
    }
    if !vision {
        return computer_fail(
            "Enable vision for the selected model before using Computer use. The model must be able to inspect the returned screenshots.",
        );
    }
    let workspace = uses_private_workspace(target);
    #[cfg(target_os = "linux")]
    if workspace {
        match crate::wayland_workspace::open(chat, watch) {
            Ok(false) => {}
            Ok(true) => clear_computer_screenshot(chat),
            Err(problem) => return computer_fail(&problem),
        }
        if watch.expired() {
            clear_computer_screenshot(chat);
            return computer_fail("The computer action was stopped.");
        }
    }
    let pointer = computer::session_of(chat).pointer;
    let mut desk = desk::Desk::new(chat, workspace, watch, pointer);
    let outcome = computer::run(chat, &mut desk, actions, coordinate_grid(), workspace, dangerous_shortcuts, full_resolution, image_budget(), watch);
    let assisted = !outcome.crops.is_empty();
    let image = outcome.image.as_ref().and_then(|picture| {
        let name = if outcome.zoomed {
            "desktop-zoom.jpg"
        } else if assisted {
            "desktop-assist-overlay.jpg"
        } else {
            "desktop-screenshot.jpg"
        };
        jpeg_incoming(picture, name).ok()
    });
    let extra = outcome
        .crops
        .iter()
        .enumerate()
        .filter_map(|(n, crop)| jpeg_incoming(crop, &format!("desktop-assist-part-{}.jpg", n + 1)).ok())
        .collect();
    ComputerResult {
        report: tools::Report { ok: outcome.ok, output: outcome.text },
        image,
        extra,
    }
}

fn uses_private_workspace(target: crate::store::ComputerTarget) -> bool {
    cfg!(target_os = "linux") && target == crate::store::ComputerTarget::Workspace
}

pub fn clear_computer_screenshot(chat: &str) {
    computer::forget_session(chat);
}

pub fn close_computer_workspace(chat: &str) {
    clear_computer_screenshot(chat);
    #[cfg(target_os = "linux")]
    crate::wayland_workspace::close(chat);
}

#[cfg(target_os = "linux")]
fn press_wayland_key(display: u32, keysym: u32) -> Result<(), String> {
    let pressed = crate::desktop::wayland_key(display, keysym, true);
    if pressed.is_ok() {
        std::thread::sleep(Duration::from_millis(8));
    }
    let released = crate::desktop::wayland_key(display, keysym, false);
    pressed.and(released)
}

#[cfg(target_os = "linux")]
fn char_keysym(character: char) -> u32 {
    match character {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        character if character as u32 <= 0xff => character as u32,
        character => 0x0100_0000 | character as u32,
    }
}

fn open_app(name: &str, watch: &crate::util::Watch) -> tools::Report {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(|ch| ch.is_control()) {
        return fail("Give one application name or executable path, without arguments.");
    }
    if watch.expired() {
        return fail("The computer action was stopped or timed out before the application opened.");
    }

    #[cfg(target_os = "linux")]
    {
        // Try a desktop application id first, then an executable path/name. Neither invocation
        // uses a shell, so an application name cannot smuggle in additional commands.
        if let Some(id) = name.strip_suffix(".desktop") {
            let desktop_file_exists = [
                "/usr/share/applications",
                "/usr/local/share/applications",
                "/var/lib/flatpak/exports/share/applications",
                "/var/lib/snapd/desktop/applications",
            ]
            .iter()
            .any(|folder| std::path::Path::new(*folder).join(name).is_file());
            if desktop_file_exists
                && std::process::Command::new("gtk-launch")
                    .arg(id)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .is_ok()
            {
                return tools::Report {
                    ok: true,
                    output: format!("Opened application: {name}."),
                };
            }
        }
    }

    match std::process::Command::new(name)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(_) => tools::Report {
            ok: true,
            output: format!("Opened application: {name}."),
        },
        Err(problem) => fail(&format!("Could not open {name}: {problem}")),
    }
}

fn fail(message: &str) -> tools::Report {
    tools::Report {
        ok: false,
        output: message.to_string(),
    }
}

fn computer_fail(message: &str) -> ComputerResult {
    ComputerResult {
        report: fail(message),
        image: None,
        extra: Vec::new(),
    }
}


// The browser tools proposed by the Tools badge. The computer tools are in `crate::computer`.

use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

mod browser;
mod browser_tools;

use crate::tools;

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

pub fn live_words(name: &str, raw: &str) -> String {
    let parsed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let label = match name {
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

fn fail(message: &str) -> tools::Report {
    tools::Report {
        ok: false,
        output: message.to_string(),
    }
}

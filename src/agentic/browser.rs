//! Browser use: the `browser_*` tools of Unsloth Studio run against this program's browser panel.
//! `browser_tools` holds what the model is told and how its arguments are read; this module does
//! the work for each request and tells what the tab saw.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use crate::util::Real;
use super::browser_tools::{self, Seen};
use super::*;

const SNAPSHOT_WAIT: Duration = Duration::from_secs(6);
const READ_CHARS: usize = 20_000;
const LINE_CHARS: usize = 2_000;
const MAX_EDIT_BYTES: u64 = 5 * 1024 * 1024;
const MAX_FOUND_LINES: usize = 40;
const NO_FILE: &str = "No file is open in the browser panel. browser_tabs lists the tabs.";

pub fn run(
    name: &str,
    raw: &str,
    chat: &str,
    workdir: &Path,
    watch: &crate::util::Watch,
    vision: bool,
) -> tools::Report {
    let parsed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let args = if parsed.is_object() { parsed } else { json!({}) };
    let request = match browser_tools::request(name, &args, workdir) {
        Ok(request) => request,
        Err(why) => return fail(&browser_tools::error(&why)),
    };
    if name == browser_tools::SCREENSHOT && !vision {
        return fail("Error: browser screenshots need a vision-enabled model so it can inspect the returned image.");
    }
    match dispatch(&request, chat, workdir, watch) {
        Ok(seen) => {
            let output = browser_tools::format_result(name, &seen);
            tools::Report { ok: !output.starts_with("Error:"), output }
        }
        Err(why) => fail(&browser_tools::error(&why)),
    }
}

fn dispatch(request: &Value, chat: &str, workdir: &Path, watch: &crate::util::Watch) -> Result<Seen, String> {
    match request["op"].as_str().unwrap_or("") {
        "navigate" => navigate(chat, request["url"].as_str().unwrap_or(""), watch),
        "back" => step(chat, -1, watch),
        "forward" => step(chat, 1, watch),
        "reload" => step(chat, 0, watch),
        "open_file" => open_file(chat, request),
        "tabs" => tabs(chat, request["tab"].as_u64()),
        "history" => history(chat, request["query"].as_str().unwrap_or(""), request["limit"].as_u64().unwrap_or(20)),
        "read_file" => read_file(chat, workdir, request["start_line"].as_u64().unwrap_or(1) as usize),
        "edit_file" => edit_file(chat, workdir, request),
        _ => live(chat, workdir, request, watch),
    }
}

// ---------------------------------------------------------------------------------------------
// Pages

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|parsed| parsed.host_str().map(str::to_string)).unwrap_or_default()
}

fn static_text(text: &str, links: &[(String, String)]) -> String {
    let mut out = text.chars().take(MAX_BROWSER_PAGE_CHARS).collect::<String>();
    if !links.is_empty() {
        out.push_str("\n\nLinks:");
        for (label, address) in links.iter().take(30) {
            out.push_str(&format!("\nlink {} <{address}>", serde_json::to_string(label).unwrap_or_default()));
        }
    }
    out
}

/// Open the address in the tab the agent works in, and read the page the way the panel shows it.
fn navigate(chat: &str, url: &str, watch: &crate::util::Watch) -> Result<Seen, String> {
    let stored = open_page(chat, url, false)?;
    arrive(chat, stored, watch)
}

/// The page as the panel shows it now: read by the page agent once it has settled, or what was
/// fetched when the panel does not answer.
fn arrive(chat: &str, fetched: Seen, watch: &crate::util::Watch) -> Result<Seen, String> {
    if watch.expired() {
        return Ok(fetched);
    }
    let looked = crate::util::Watch::new(SNAPSHOT_WAIT);
    if wait_ready(chat, &looked).is_err() {
        return Ok(fetched);
    }
    settle(chat, &looked);
    observe(chat, None, json!({"op": "snapshot"}), &looked).or(Ok(fetched))
}

pub fn open_page(chat: &str, url: &str, new_tab: bool) -> Result<Seen, String> {
    let (final_url, text, links, html) = crate::search::browser_read(url)
        .map_err(|why| format!("the browser could not open the page: {why}"))?;
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
    let session = held.entry(chat.to_string()).or_default();
    if new_tab || session.tabs.is_empty() {
        if session.tabs.len() >= 8 {
            session.tabs.remove(0);
        }
        session.tabs.push(BrowserTab::default());
        session.active = session.tabs.len() - 1;
    }
    let tab = &mut session.tabs[session.active];
    tab.file = None;
    if let Some(current) = tab.current {
        tab.history.truncate(current + 1);
    }
    tab.history.push(final_url.clone());
    tab.current = Some(tab.history.len() - 1);
    if tab.history.len() > 20 {
        let excess = tab.history.len() - 20;
        tab.history.drain(..excess);
        tab.current = tab.current.map(|index| index.saturating_sub(excess));
    }
    tab.links = links.clone();
    tab.page_text = text.chars().take(MAX_BROWSER_PAGE_CHARS).collect();
    tab.page_html = html;
    tab.revision = tab.revision.saturating_add(1);
    session.revision = session.revision.wrapping_add(1);
    if held.len() > 64 {
        if let Some(key) = held.keys().find(|key| key.as_str() != chat).cloned() {
            held.remove(&key);
        }
    }
    Ok(Seen { url: final_url, text: static_text(&text, &links), ..Default::default() })
}

fn step(chat: &str, direction: isize, watch: &crate::util::Watch) -> Result<Seen, String> {
    let fetched = step_fetch(chat, direction)?;
    arrive(chat, fetched, watch)
}

/// The page a step leads to, fetched and kept as the tab's, with nothing asked of the panel.
pub fn step_fetch(chat: &str, direction: isize) -> Result<Seen, String> {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let (target, next) = {
        let held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
        let tab = held
            .get(chat)
            .and_then(|session| session.tabs.get(session.active))
            .ok_or_else(|| String::from("There is no browser history for this chat."))?;
        let current = tab.current.ok_or_else(|| String::from("There is no page open in this chat."))?;
        let next = if direction == 0 {
            current
        } else if direction < 0 {
            current
                .checked_sub(direction.unsigned_abs())
                .ok_or_else(|| String::from("There is no earlier page in this chat."))?
        } else {
            current.saturating_add(direction as usize)
        };
        let url = tab
            .history
            .get(next)
            .cloned()
            .ok_or_else(|| String::from("There is no later page in this chat."))?;
        (url, next)
    };
    let (final_url, text, links, html) = crate::search::browser_read(&target)
        .map_err(|why| format!("the browser could not open the page: {why}"))?;
    {
        let mut held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
        let session = held
            .get_mut(chat)
            .ok_or_else(|| String::from("The browser session expired while the page was loading."))?;
        let tab = session
            .tabs
            .get_mut(session.active)
            .ok_or_else(|| String::from("The browser tab closed while the page was loading."))?;
        tab.history[next] = final_url.clone();
        tab.current = Some(next);
        tab.links = links.clone();
        tab.page_text = text.chars().take(MAX_BROWSER_PAGE_CHARS).collect();
        tab.page_html = html;
        tab.revision = tab.revision.saturating_add(1);
        session.revision = session.revision.wrapping_add(1);
    }
    Ok(Seen { url: final_url, text: static_text(&text, &links), ..Default::default() })
}

/// An action in the page itself, done by the page agent the panel runs in it.
fn live(chat: &str, workdir: &Path, request: &Value, watch: &crate::util::Watch) -> Result<Seen, String> {
    let on_file = BROWSERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|held| held.get(chat).and_then(|session| session.tabs.get(session.active).map(|tab| tab.file.is_some())))
        .unwrap_or(false);
    if on_file {
        // A tab that shows a file has no page: reading it reads the file.
        let about = "This tab shows a file, not a page.";
        return match request["op"].as_str() {
            Some("snapshot") => {
                let mut seen = read_file(chat, workdir, 1)?;
                seen.note = format!("{about} {}", seen.note).trim().to_string();
                Ok(seen)
            }
            Some("find") => find_in_file(chat, workdir, request["query"].as_str().unwrap_or(""), about),
            _ => Err(String::from(
                "This tab shows a file with no page to act on. browser_read_file reads it and browser_edit_file changes it.",
            )),
        };
    }
    let text = |key: &str| request[key].as_str().unwrap_or("").to_string();
    match request["op"].as_str().unwrap_or("") {
        "screenshot" => screenshot(chat, watch),
        "snapshot" => {
            let mut op = json!({"op": "snapshot", "fullPage": request["full_page"] == true});
            if let Some(reference) = request["ref"].as_str() {
                op["ref"] = json!(reference);
            }
            observe(chat, None, op, watch)
        }
        "find" => observe(chat, None, json!({"op": "find", "query": text("query")}), watch),
        "scroll" => {
            let mut op = json!({"op": "scroll", "direction": text("direction")});
            if let Some(reference) = request["ref"].as_str() {
                op["ref"] = json!(reference);
            }
            let before = current_url(chat);
            let moved = agent(chat, op, watch)?;
            after(chat, &before, moved["note"].as_str(), watch)
        }
        "click" => {
            let before = current_url(chat);
            let clicked = if let Some(reference) = request["ref"].as_str() {
                agent(chat, json!({"op": "click", "ref": reference, "directLinks": true}), watch)?
            } else {
                let (px, py) = page_point(chat, request["x"].as_f64().unwrap_or(0.0), request["y"].as_f64().unwrap_or(0.0), watch)?;
                let at = json!({"ref": "", "x": px, "y": py});
                let mut described = json!({"op": "describe"});
                merge_into(&mut described, &at);
                let seen = agent(chat, described, watch)?;
                let mut click = json!({
                    "op": "click",
                    "expect": seen["hit"].as_str().unwrap_or(""),
                    "sig": seen["sig"].as_str().unwrap_or(""),
                    "directLinks": true,
                });
                merge_into(&mut click, &at);
                agent(chat, click, watch)?
            };
            if let Some(url) = clicked["navigate"].as_str() {
                // A link: the tab goes there, and the page is read as it is after that.
                let address = browser_tools::normalize_navigation_url(url)?;
                let stored = open_page(chat, &address, false)?;
                return arrive(chat, stored, watch);
            }
            after(chat, &before, clicked["note"].as_str(), watch)
        }
        "type" => {
            let before = current_url(chat);
            let typed = agent(
                chat,
                json!({"op": "type", "ref": text("ref"), "text": text("text"), "submit": request["submit"] == true}),
                watch,
            )?;
            after(chat, &before, typed["note"].as_str(), watch)
        }
        "select" => {
            let before = current_url(chat);
            let chosen = agent(chat, json!({"op": "select", "ref": text("ref"), "value": text("value")}), watch)?;
            after(chat, &before, chosen["note"].as_str(), watch)
        }
        "press" => {
            let before = current_url(chat);
            let pressed = agent(chat, json!({"op": "press", "key": text("key")}), watch)?;
            after(chat, &before, pressed["note"].as_str(), watch)
        }
        "move" => {
            let before = current_url(chat);
            let at = on_screen(chat, request, "", true, watch)?;
            let moved = agent(chat, json!({"op": "pointer", "phase": "move", "x": at.0, "y": at.1, "shot": at.2}), watch)?;
            after(chat, &before, moved["note"].as_str(), watch)
        }
        "drag" => drag(chat, request, watch),
        "evaluate" => evaluate(chat, &text("script"), watch),
        other => Err(format!("unknown browser action {other}.")),
    }
}

fn merge_into(into: &mut Value, extra: &Value) {
    if let (Some(into), Some(extra)) = (into.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            into.insert(key.clone(), value.clone());
        }
    }
}

fn current_url(chat: &str) -> String {
    let active = browser_state(chat)["active"].as_u64().unwrap_or(1);
    browser_page(chat, active).map(|(url, _)| url).unwrap_or_default()
}

static NEXT_BASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
const REF_SPAN: u64 = 1_000_000;

/// One command for the page agent, and its answer. The refs of each page start from a number of
/// their own, so a ref kept from the last page misses rather than landing on what has that number.
fn agent(chat: &str, mut command: Value, watch: &crate::util::Watch) -> Result<Value, String> {
    let base = NEXT_BASE.fetch_add(REF_SPAN, std::sync::atomic::Ordering::Relaxed) % (REF_SPAN * 2000) + 1;
    command["base"] = json!(base);
    command["span"] = json!(REF_SPAN);
    command["cursor"] = json!(true);
    command["cursorColor"] = json!("rgb(255, 152, 46)");
    let answer = live_action(chat, json!({"agent": command}), watch)?;
    if answer["ok"].as_bool() == Some(true) {
        Ok(answer)
    } else {
        Err(answer["error"].as_str().unwrap_or("the page could not be read.").to_string())
    }
}

/// Until the page answers: it may still be mounting after a navigation.
fn wait_ready(chat: &str, watch: &crate::util::Watch) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        match agent(chat, json!({"op": "status"}), watch) {
            Ok(_) => return Ok(()),
            Err(why) => {
                if watch.expired() || started.elapsed() > Duration::from_secs(8) {
                    return Err(format!(
                        "the page is not answering; it may still be loading, or it is not a web page. Try browser_snapshot again. ({why})"
                    ));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

const SETTLE_QUIET_MS: u64 = 350;
const SETTLE_MAX: Duration = Duration::from_millis(3000);

/// Until the page has been quiet for a moment after an action.
fn settle(chat: &str, watch: &crate::util::Watch) {
    std::thread::sleep(Duration::from_millis(120));
    let started = std::time::Instant::now();
    while !watch.expired() {
        match agent(chat, json!({"op": "status"}), watch) {
            Ok(status) => {
                if status["quietMs"].as_u64().unwrap_or(0) >= SETTLE_QUIET_MS {
                    return;
                }
            }
            Err(_) => return,
        }
        if started.elapsed() >= SETTLE_MAX {
            return;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// What the page says after an action: once it has settled, and wherever it went.
fn after(chat: &str, before: &str, note: Option<&str>, watch: &crate::util::Watch) -> Result<Seen, String> {
    settle(chat, watch);
    let now = current_url(chat);
    if !now.is_empty() && now != before {
        // The page moved on its own: it is read as it is where it landed.
        wait_ready(chat, watch)?;
        settle(chat, watch);
    }
    observe(chat, note.map(str::to_string), json!({"op": "snapshot"}), watch)
}

/// The page read by the agent, as the model is told it.
fn observe(chat: &str, note: Option<String>, op: Value, watch: &crate::util::Watch) -> Result<Seen, String> {
    let answer = agent(chat, op, watch)?;
    let status = agent(chat, json!({"op": "status"}), watch).unwrap_or(Value::Null);
    let joined: Vec<String> = [note, answer["note"].as_str().map(str::to_string)]
        .into_iter()
        .flatten()
        .filter(|one| !one.is_empty())
        .collect();
    Ok(Seen {
        url: current_url(chat),
        title: status["title"].as_str().unwrap_or("").to_string(),
        text: answer["text"].as_str().unwrap_or("").to_string(),
        note: joined.join(" "),
        ..Default::default()
    })
}

/// Where on the page a ref or a point is, in the page's own pixels.
fn on_screen(chat: &str, request: &Value, prefix: &str, scroll: bool, watch: &crate::util::Watch) -> Result<(f64, f64, bool), String> {
    let (rx, ry, rr) = (format!("{prefix}x"), format!("{prefix}y"), format!("{prefix}ref"));
    if let (Some(x), Some(y)) = (request[rx.as_str()].as_f64(), request[ry.as_str()].as_f64()) {
        let (x, y) = page_point(chat, x, y, watch)?;
        return Ok((x, y, false));
    }
    let reference = request[rr.as_str()].as_str().unwrap_or("");
    let found = agent(chat, json!({"op": "locate", "ref": reference, "scroll": scroll}), watch)?;
    match (found["x"].as_f64(), found["y"].as_f64()) {
        (Some(x), Some(y)) => Ok((x, y, false)),
        _ => Err(format!("{reference} is not on screen; scroll to it first.")),
    }
}

// ---------------------------------------------------------------------------------------------
// Screenshots: what was drawn, where, and how a point read off it maps back to the page

/// The page and the viewport a screenshot was taken of, and how its pixels map to the page's:
/// valid only for that page and viewport (from Unsloth Studio's executor.ts `ShotView`).
#[derive(Clone, Debug, PartialEq)]
struct ShotView {
    url: String,
    width: Option<u64>,
    height: Option<u64>,
    scroll_x: Option<i64>,
    scroll_y: Option<i64>,
    scrolls: Option<u64>,
    doc: Option<String>,
    scale_x: f64,
    scale_y: f64,
}

static SHOTS: OnceLock<Mutex<HashMap<String, ShotView>>> = OnceLock::new();

fn shots() -> &'static Mutex<HashMap<String, ShotView>> {
    SHOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

const MAX_SHOT_EDGE: f64 = 1024.0;
const STALE_SHOT: &str = "the page changed since the screenshot those x and y come from; take a new one.";

fn view_of(answer: &Value) -> (Option<u64>, Option<u64>, Option<i64>, Option<i64>, Option<u64>, Option<String>) {
    (
        answer["width"].as_u64(),
        answer["height"].as_u64(),
        answer["scrollX"].as_i64(),
        answer["scrollY"].as_i64(),
        answer["scrolls"].as_u64(),
        answer["doc"].as_str().map(str::to_string),
    )
}

/// A point read off the latest screenshot, in the page's pixels. With no screenshot taken, the
/// point is the page's own; one taken of another page or viewport is refused.
fn page_point(chat: &str, x: f64, y: f64, watch: &crate::util::Watch) -> Result<(f64, f64), String> {
    let shot = shots().lock().ok().and_then(|held| held.get(chat).cloned());
    let Some(shot) = shot else { return Ok((x, y)) };
    if shot.url != current_url(chat) {
        return Err(STALE_SHOT.to_string());
    }
    let status = agent(chat, json!({"op": "status"}), watch)?;
    let (width, height, scroll_x, scroll_y, scrolls, doc) = view_of(&status);
    let same = width == shot.width
        && height == shot.height
        && scroll_x == shot.scroll_x
        && scroll_y == shot.scroll_y
        && scrolls == shot.scrolls
        && doc == shot.doc;
    if !same {
        return Err(STALE_SHOT.to_string());
    }
    Ok((x * shot.scale_x, y * shot.scale_y))
}

fn png_data_url(image: &image::RgbaImage) -> Option<String> {
    use base64::Engine as _;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(image.as_raw()).ok()?;
    }
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// The picture at the page's own size, or smaller to fit the longest edge Unsloth allows, so the x
/// and y read off it map back; and the scale of each axis, which round apart.
fn at_point_scale(image: image::RgbaImage, css: (f64, f64)) -> (image::RgbaImage, f64, f64) {
    let fit = (MAX_SHOT_EDGE / css.0.max(css.1)).min(1.0);
    let width = ((css.0 * fit).round() as u32).max(1);
    let height = ((css.1 * fit).round() as u32).max(1);
    if (width, height) == (image.width(), image.height()) {
        return (image.clone(), css.0 / f64::from(image.width()), css.1 / f64::from(image.height()));
    }
    let scaled = image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3);
    (scaled, css.0 / f64::from(width), css.1 / f64::from(height))
}

/// browser_screenshot: what the user typed into card, code and password fields stays out of the
/// picture, as out of the text, and the picture is the size its points map back from.
fn screenshot(chat: &str, watch: &crate::util::Watch) -> Result<Seen, String> {
    let url = current_url(chat);
    // A page that is busy (a pop-up such as a captcha is still drawing) may fail the first time: it is asked again before it is given up.
    let masked = match agent(chat, json!({"op": "mask", "on": true}), watch) {
        Ok(done) => done,
        Err(_) => {
            std::thread::sleep(Duration::from_millis(400));
            agent(chat, json!({"op": "mask", "on": true}), watch)
                .map_err(|why| format!("the page could not be prepared for a screenshot ({why}); use browser_snapshot."))?
        }
    };
    std::thread::sleep(Duration::from_millis(100));
    let taken = live_action(chat, json!({"action": "screenshot"}), watch);
    let _ = agent(chat, json!({"op": "mask", "on": false}), watch);
    let result = taken?;
    if result["ok"].as_bool() != Some(true) {
        return Err(result["error"].as_str().unwrap_or("the screenshot failed.").to_string());
    }
    // A page that moved during the capture is one nobody checked or masked: no picture of it.
    if current_url(chat) != url {
        return Err(String::from("the page changed while the screenshot was taken; take a snapshot first."));
    }
    let data = result["image"].as_str().ok_or_else(|| String::from("the screenshot failed."))?;
    let encoded = data.split_once(',').map(|(_, rest)| rest).unwrap_or("");
    let bytes = {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|_| String::from("the screenshot was not a readable image."))?
    };
    let image = image::load_from_memory(&bytes).map_err(|_| String::from("the screenshot was not a readable image."))?.to_rgba8();
    if u64::from(image.width()) * u64::from(image.height()) > 8_000_000 {
        return Err(String::from("the screenshot was not a readable image."));
    }
    let css = (
        masked["width"].as_f64().filter(|w| *w >= 1.0).unwrap_or(f64::from(image.width())),
        masked["height"].as_f64().filter(|h| *h >= 1.0).unwrap_or(f64::from(image.height())),
    );
    let (scaled, scale_x, scale_y) = at_point_scale(image, css);
    let Some(url_data) = png_data_url(&scaled) else {
        return Err(String::from("the screenshot was not a readable image."));
    };
    let Some(attachment) = browser_screenshot_attachment(&url_data) else {
        return Err(String::from("the screenshot was not a readable image."));
    };
    let (width, height, scroll_x, scroll_y, scrolls, doc) = view_of(&masked);
    if let Ok(mut held) = shots().lock() {
        held.insert(
            chat.to_string(),
            ShotView { url: url.clone(), width, height, scroll_x, scroll_y, scrolls, doc, scale_x, scale_y },
        );
        if held.len() > 64 {
            if let Some(old) = held.keys().find(|key| key.as_str() != chat).cloned() {
                held.remove(&old);
            }
        }
    }
    if let Ok(mut sessions) = BROWSERS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some(session) = sessions.get_mut(chat) {
            session.screenshot = Some(attachment);
        }
    }
    Ok(Seen {
        url,
        title: result["title"].as_str().unwrap_or("").to_string(),
        picture: Some((scaled.width(), scaled.height())),
        ..Default::default()
    })
}

fn drag(chat: &str, request: &Value, watch: &crate::util::Watch) -> Result<Seen, String> {
    let before = current_url(chat);
    let scroll = request["ref"].is_string() && request["to_ref"].is_string();
    let from = on_screen(chat, request, "", scroll, watch)?;
    let end = on_screen(chat, request, "to_", scroll, watch)?;
    let from = if scroll { on_screen(chat, request, "", false, watch).map_err(|_| String::from("the start and end don't fit on screen together; drag by x and y, or in shorter steps."))? } else { from };
    let described = agent(chat, json!({"op": "describe", "ref": "", "x": from.0, "y": from.1, "shot": from.2}), watch)?;
    let down = agent(
        chat,
        json!({"op": "pointer", "phase": "down", "x": from.0, "y": from.1, "shot": from.2,
               "expect": described["hit"].as_str().unwrap_or(""), "sig": described["sig"].as_str().unwrap_or("")}),
        watch,
    )?;
    let _ = down;
    // Paced like a hand: pages often take one move per frame, or wait for a distance before a drag starts.
    let steps = (((end.0 - from.0).hypot(end.1 - from.1) / 20.0).round() as i64).clamp(5, 25);
    let mut at = from;
    for step in 1..=steps {
        if watch.expired() {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
        let next = if step == steps {
            end
        } else {
            (from.0 + (end.0 - from.0) * step as f64 / steps as f64, from.1 + (end.1 - from.1) * step as f64 / steps as f64, end.2)
        };
        if agent(chat, json!({"op": "pointer", "phase": "move", "x": next.0, "y": next.1, "shot": end.2}), watch).is_err() {
            break;
        }
        at = next;
    }
    let cancel = |why: &str| -> Result<Seen, String> {
        let _ = agent(chat, json!({"op": "pointer", "phase": "cancel", "x": from.0, "y": from.1, "shot": from.2}), watch);
        Err(why.to_string())
    };
    if watch.expired() {
        return cancel("it was stopped.");
    }
    if (at.0, at.1) != (end.0, end.1) {
        return cancel("the drag stopped short; take a snapshot to see where things are.");
    }
    let target = agent(chat, json!({"op": "describe", "ref": "", "x": end.0, "y": end.1, "shot": end.2}), watch);
    let Ok(target) = target else {
        return cancel("nothing is at the drag's end.");
    };
    let up = agent(
        chat,
        json!({"op": "pointer", "phase": "up", "x": end.0, "y": end.1, "shot": end.2,
               "expect": target["hit"].as_str().unwrap_or(""), "sig": target["sig"].as_str().unwrap_or("")}),
        watch,
    );
    match up {
        Ok(done) => after(chat, &before, done["note"].as_str(), watch),
        Err(why) => cancel(&why),
    }
}

const SCRIPT_WAIT: Duration = Duration::from_secs(15);

fn evaluate(chat: &str, script: &str, watch: &crate::util::Watch) -> Result<Seen, String> {
    let before = current_url(chat);
    let status = agent(chat, json!({"op": "status"}), watch)?;
    let doc = status["doc"].as_str().unwrap_or("").to_string();
    if doc.is_empty() {
        return Err(String::from("the page is not answering; take a snapshot."));
    }
    let id = format!("s{:x}{:x}", crate::store::now_secs(), NEXT_BASE.load(std::sync::atomic::Ordering::Relaxed));
    agent(chat, json!({"op": "evaluate", "id": id, "doc": doc, "script": script}), watch)
        .map_err(|why| format!("the script did not run: the page changed, or it has a syntax error. ({why})"))?;
    let mut outcome = format!("Still running after {} s; its result is lost.", SCRIPT_WAIT.as_secs());
    let until = std::time::Instant::now() + SCRIPT_WAIT;
    while std::time::Instant::now() < until && !watch.expired() {
        if current_url(chat) != before {
            outcome = String::from("The page moved on before the script finished.");
            break;
        }
        let answer = agent(chat, json!({"op": "evaluated", "id": id}), watch)?;
        if answer["pending"] != true {
            outcome = answer["text"].as_str().unwrap_or("").to_string();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    settle(chat, watch);
    let now = current_url(chat);
    if !now.is_empty() && now != before {
        return arrive(chat, Seen { url: now, note: outcome.chars().take(900).collect(), ..Default::default() }, watch);
    }
    let title = agent(chat, json!({"op": "status"}), watch).ok().and_then(|s| s["title"].as_str().map(str::to_string)).unwrap_or_default();
    Ok(Seen { url: now, title, text: outcome, ..Default::default() })
}

// ---------------------------------------------------------------------------------------------
// Tabs and history

fn tab_row(tab: &BrowserTab) -> String {
    if let Some(file) = &tab.file {
        return format!("File: {}", file.rsplit('/').next().unwrap_or(file));
    }
    match tab.current.and_then(|at| tab.history.get(at)) {
        Some(url) => {
            let host = host_of(url);
            format!("Web page on {}", if host.is_empty() { String::from("this computer") } else { host })
        }
        None => String::from("New tab"),
    }
}

fn tabs(chat: &str, switch: Option<u64>) -> Result<Seen, String> {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
    let empty = held.get(chat).is_none_or(|session| session.tabs.is_empty());
    if let Some(number) = switch {
        if empty {
            return Err(format!("There is no tab {number}; browser_tabs lists them."));
        }
        let session = held.get_mut(chat).expect("the session is there");
        let Some(tab) = session.tabs.get(number as usize - 1) else {
            return Err(format!("There is no tab {number}; browser_tabs lists them."));
        };
        if tab.file.is_none() && tab.current.is_none() {
            return Err(String::from("That tab has no page or file in it."));
        }
        let file = tab.file.clone();
        let url = tab.current.and_then(|at| tab.history.get(at)).cloned();
        session.active = number as usize - 1;
        session.revision = session.revision.wrapping_add(1);
        return Ok(match (file, url) {
            (Some(path), _) => Seen {
                file: path.rsplit('/').next().unwrap_or(&path).to_string(),
                note: format!("Switched to tab {number}. browser_read_file reads its source and browser_edit_file changes it."),
                ..Default::default()
            },
            (None, url) => {
                let host = host_of(&url.unwrap_or_default());
                Seen {
                    note: format!(
                        "Switched to tab {number}, a web page on {}. browser_snapshot reads it.",
                        if host.is_empty() { String::from("this computer") } else { host }
                    ),
                    ..Default::default()
                }
            }
        });
    }
    if empty {
        return Ok(Seen { text: String::from("No tabs are open."), ..Default::default() });
    }
    let session = held.get(chat).expect("the session is there");
    let rows: Vec<String> = session
        .tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| {
            let marks = if index == session.active { " (the agent's tab, in front)" } else { "" };
            format!("{}. {}{marks}", index + 1, tab_row(tab))
        })
        .collect();
    Ok(Seen { text: rows.join("\n"), note: String::from("browser_tabs with tab switches to one."), ..Default::default() })
}

pub fn close_tab(chat: &str, tab: Option<u64>) -> tools::Report {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut held) = sessions.lock() else {
        return fail("The browser session is busy.");
    };
    let Some(session) = held.get_mut(chat) else {
        return fail("This chat has no open browser tabs.");
    };
    let index = match tab {
        Some(number) => match number.checked_sub(1) {
            Some(index) if index < session.tabs.len() as u64 => index as usize,
            _ => return fail("That browser tab does not exist in this chat."),
        },
        None => session.active,
    };
    session.tabs.remove(index);
    session.revision = session.revision.wrapping_add(1);
    if session.tabs.is_empty() {
        session.active = 0;
    } else if session.active > index {
        session.active -= 1;
    } else if session.active == index {
        session.active = index.min(session.tabs.len() - 1);
    }
    tools::Report { ok: true, output: String::from("Closed the browser tab.") }
}

fn history(chat: &str, query: &str, limit: u64) -> Result<Seen, String> {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
    let needle = query.to_lowercase();
    let mut rows = Vec::new();
    if let Some(session) = held.get(chat) {
        'all: for (tab_index, tab) in session.tabs.iter().enumerate() {
            for (entry_index, url) in tab.history.iter().enumerate().rev() {
                if !needle.is_empty() && !url.to_lowercase().contains(&needle) {
                    continue;
                }
                let here = tab_index == session.active && tab.current == Some(entry_index);
                rows.push(format!("{}<{url}>{}", if here { "* " } else { "" }, if here { " (current)" } else { "" }));
                if rows.len() >= limit.clamp(1, 50) as usize {
                    break 'all;
                }
            }
        }
    }
    if rows.is_empty() {
        return Ok(Seen {
            text: if query.is_empty() {
                String::from("No pages in the history yet.")
            } else {
                format!("No page in the history matches {query:?}.")
            },
            ..Default::default()
        });
    }
    Ok(Seen { text: rows.join("\n"), ..Default::default() })
}

// ---------------------------------------------------------------------------------------------
// Files of the workspace

fn open_file(chat: &str, request: &Value) -> Result<Seen, String> {
    let path = request["path"].as_str().unwrap_or("").to_string();
    let name = request["name"].as_str().unwrap_or("").to_string();
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
    let session = held.entry(chat.to_string()).or_default();
    let at = match session.tabs.iter().position(|tab| tab.file.as_deref() == Some(path.as_str())) {
        Some(at) => at,
        None => {
            if session.tabs.len() >= 8 {
                session.tabs.remove(0);
            }
            session.tabs.push(BrowserTab { file: Some(path.clone()), ..Default::default() });
            session.tabs.len() - 1
        }
    };
    session.active = at;
    session.revision = session.revision.wrapping_add(1);
    let hint = if request["binary"] == true {
        "It has no text to read."
    } else {
        "browser_read_file reads its source and browser_edit_file changes it."
    };
    Ok(Seen { file: name, note: hint.to_string(), ..Default::default() })
}

/// The file tab the file tools work in: the agent's tab, or the newest file tab.
fn file_path(chat: &str) -> Result<String, String> {
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let held = sessions.lock().map_err(|_| String::from("The browser session is busy."))?;
    let session = held.get(chat).ok_or_else(|| String::from(NO_FILE))?;
    if let Some(path) = session.tabs.get(session.active).and_then(|tab| tab.file.clone()) {
        return Ok(path);
    }
    session
        .tabs
        .iter()
        .rev()
        .find_map(|tab| tab.file.clone())
        .ok_or_else(|| String::from(NO_FILE))
}

fn on_disk(workdir: &Path, relative: &str) -> Result<std::path::PathBuf, String> {
    let root = workdir.real().map_err(|_| String::from("the workspace could not be read."))?;
    let full = root.join(relative).real().map_err(|_| String::from("the file is gone from the workspace."))?;
    if !full.starts_with(&root) || !full.is_file() {
        return Err(String::from("the file is gone from the workspace."));
    }
    Ok(full)
}

/// Lines with their numbers, as many as fit one read, and a note on which they are.
fn numbered_lines(text: &str, start: usize) -> (String, String) {
    let mut lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    if lines.len() > 1 && lines.last() == Some(&"") {
        lines.pop();
    }
    let total = lines.len();
    if start > total {
        return (String::new(), format!("The file has {total} line{}.", if total == 1 { "" } else { "s" }));
    }
    let mut out: Vec<String> = Vec::new();
    let mut used = 0usize;
    let mut end = start - 1;
    for (index, raw) in lines.iter().enumerate().skip(start - 1) {
        let length = raw.chars().count();
        let line = if length > LINE_CHARS {
            format!("{} … (line cut; {length} characters)", raw.chars().take(LINE_CHARS).collect::<String>())
        } else {
            (*raw).to_string()
        };
        let row = format!("{}\t{line}", index + 1);
        if !out.is_empty() && used + row.chars().count() > READ_CHARS {
            break;
        }
        used += row.chars().count() + 1;
        out.push(row);
        end = index + 1;
    }
    let rest = if end < total {
        format!(" browser_read_file with start_line {} reads on.", end + 1)
    } else {
        String::new()
    };
    (out.join("\n"), format!("Lines {start}-{end} of {total}.{rest}"))
}

fn read_file(chat: &str, workdir: &Path, start: usize) -> Result<Seen, String> {
    let relative = file_path(chat)?;
    let full = on_disk(workdir, &relative)?;
    let bytes = std::fs::read(&full).map_err(|_| String::from("the file's text could not be read."))?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(Seen {
            file: relative.rsplit('/').next().unwrap_or(&relative).to_string(),
            note: String::from("It has no text to read."),
            ..Default::default()
        });
    };
    let (rows, note) = numbered_lines(&text, start);
    Ok(Seen { file: relative.rsplit('/').next().unwrap_or(&relative).to_string(), text: rows, note, ..Default::default() })
}

fn find_in_file(chat: &str, workdir: &Path, query: &str, note: &str) -> Result<Seen, String> {
    let relative = file_path(chat)?;
    let full = on_disk(workdir, &relative)?;
    let name = relative.rsplit('/').next().unwrap_or(&relative).to_string();
    let Ok(text) = String::from_utf8(std::fs::read(&full).map_err(|_| String::from("the file's text could not be read."))?) else {
        return Ok(Seen { file: name, note: format!("{note} It has no text to read."), ..Default::default() });
    };
    let wanted = query.to_lowercase();
    let mut found: Vec<String> = Vec::new();
    for (index, line) in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).enumerate() {
        if found.len() >= MAX_FOUND_LINES {
            break;
        }
        if line.to_lowercase().contains(&wanted) {
            let shown = if line.chars().count() > 500 {
                format!("{} …", line.chars().take(500).collect::<String>())
            } else {
                line.to_string()
            };
            found.push(format!("{}\t{shown}", index + 1));
        }
    }
    let summary = if found.is_empty() {
        format!("No line holds \"{query}\".")
    } else {
        format!("{}{} matching lines.", if found.len() == MAX_FOUND_LINES { "The first " } else { "" }, found.len())
    };
    Ok(Seen { file: name, text: found.join("\n"), note: format!("{note} {summary}"), ..Default::default() })
}

fn edit_file(chat: &str, workdir: &Path, request: &Value) -> Result<Seen, String> {
    let relative = file_path(chat)?;
    let full = on_disk(workdir, &relative)?;
    let name = relative.rsplit('/').next().unwrap_or(&relative).to_string();
    if std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0) > MAX_EDIT_BYTES {
        return Err(String::from("this file is too large to edit here."));
    }
    let source = String::from_utf8(std::fs::read(&full).map_err(|_| String::from("the file's text could not be read."))?)
        .map_err(|_| String::from("only HTML, React, Markdown, code, text, SVG and CSV files can be edited here, not PDFs, documents, images or media."))?;
    let (edited, line) = if let Some(content) = request["content"].as_str() {
        (content.to_string(), 1)
    } else {
        let mut old = request["old_text"].as_str().unwrap_or("").to_string();
        let mut new = request["new_text"].as_str().unwrap_or("").to_string();
        if old.is_empty() {
            return Err(String::from("old_text is empty."));
        }
        if !source.contains(&old) && source.contains("\r\n") && old.contains('\n') {
            old = old.replace("\r\n", "\n").replace('\n', "\r\n");
            new = new.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        let found = source.matches(&old).count();
        if found == 0 {
            return Err(String::from("old_text is not in the file. Read it again with browser_read_file and copy the text exactly, without the line numbers."));
        }
        let all = request["replace_all"] == true;
        if found > 1 && !all {
            return Err(format!("old_text appears {found} times. Add the text around it so it matches once, or set replace_all."));
        }
        let at = source.find(&old).unwrap_or(0);
        let line = source[..at].matches('\n').count() + 1;
        (if all { source.replace(&old, &new) } else { source.replacen(&old, &new, 1) }, line)
    };
    if edited == source {
        return Ok(Seen { file: name, note: String::from("The file already reads that way; nothing changed."), ..Default::default() });
    }
    std::fs::write(&full, &edited).map_err(|why| format!("the file could not be saved: {why}"))?;
    let changed = request["new_text"].as_str().or_else(|| request["content"].as_str()).unwrap_or("").split('\n').count();
    let (rows, _) = numbered_lines(&edited, line.saturating_sub(2).max(1));
    let shown: Vec<&str> = rows.split('\n').take(40.min(changed + 4)).collect();
    if let Ok(mut held) = BROWSERS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some(session) = held.get_mut(chat) {
            session.revision = session.revision.wrapping_add(1);
        }
    }
    Ok(Seen { file: name, text: shown.join("\n"), note: format!("Edited from line {line}."), ..Default::default() })
}

// ---------------------------------------------------------------------------------------------
// Doing it in the page

fn live_action(chat: &str, action: Value, watch: &crate::util::Watch) -> Result<Value, String> {
    if action.get("agent").is_none() {
        if let Err(problem) = validate_browser_action(&action) {
            return Err(problem);
        }
    }
    let sessions = BROWSERS.get_or_init(|| Mutex::new(HashMap::new()));
    let id = format!(
        "browser-{}",
        BROWSER_ACTION_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    {
        let Ok(mut held) = sessions.lock() else {
            return Err(String::from("The browser session is busy."));
        };
        let Some(session) = held.get_mut(chat) else {
            return Err(String::from("Open a page in the browser panel first."));
        };
        if session
            .tabs
            .get(session.active)
            .and_then(|tab| tab.current)
            .is_none()
        {
            return Err(String::from("Open a page in the browser panel first."));
        }
        if session.pending.is_some() {
            return Err(String::from("The browser is already handling an action for this chat."));
        }
        session.pending = Some(BrowserPending {
            id: id.clone(),
            action,
            result: None,
        });
        session.revision = session.revision.wrapping_add(1);
    }
    let wake = BROWSER_WAKE.get_or_init(Condvar::new);
    loop {
        let Ok(mut held) = sessions.lock() else {
            return Err(String::from("The browser session is busy."));
        };
        let Some(session) = held.get_mut(chat) else {
            return Err(String::from("The browser session closed while the action was waiting."));
        };
        let matching = session
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id);
        if !matching {
            return Err(String::from("The browser action was cancelled."));
        }
        if let Some(result) = session
            .pending
            .as_mut()
            .and_then(|pending| pending.result.take())
        {
            session.pending = None;
            session.revision = session.revision.wrapping_add(1);
            drop(held);
            return Ok(result);
        }
        if watch.expired() {
            session.pending = None;
            session.revision = session.revision.wrapping_add(1);
            wake.notify_all();
            return Err(String::from("The browser action was stopped or timed out."));
        }
        let waited = wake.wait_timeout(held, Duration::from_millis(100));
        if let Err(poisoned) = waited {
            drop(poisoned.into_inner());
            return Err(String::from("The browser session is busy."));
        }
    }
}

fn validate_browser_action(args: &Value) -> Result<(), String> {
    let action = args["action"].as_str().unwrap_or("");
    if !matches!(
        action,
        "snapshot"
            | "find"
            | "click"
            | "move"
            | "drag"
            | "type"
            | "select"
            | "scroll"
            | "press"
            | "evaluate"
            | "screenshot"
    ) {
        return Err(String::from("Choose a supported live browser action."));
    }
    if let Some(query) = args.get("query").and_then(Value::as_str) {
        if query.trim().is_empty() || query.chars().count() > 256 {
            return Err(String::from("Enter a page search of 1 to 256 characters."));
        }
    }
    if action == "find" && args.get("query").and_then(Value::as_str).is_none() {
        return Err(String::from(
            "find needs words to look for on the current page.",
        ));
    }
    if matches!(action, "click" | "move" | "drag") {
        let has_ref = args["ref"].as_str().is_some_and(|reference| {
            reference.len() <= 16
                && reference
                    .strip_prefix('r')
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()))
        });
        if !has_ref {
            for key in ["x", "y"] {
                let Some(number) = args.get(key).and_then(Value::as_f64) else {
                    return Err(format!(
                        "{action} needs a ref from the latest snapshot or page coordinates."
                    ));
                };
                if !number.is_finite() || !(0.0..=20_000.0).contains(&number) {
                    return Err(String::from(
                        "Browser coordinates must be from 0 to 20000 pixels.",
                    ));
                }
            }
        }
        if action == "drag" && !valid_browser_ref(args["to_ref"].as_str().unwrap_or("")) {
            for key in ["to_x", "to_y"] {
                let Some(number) = args.get(key).and_then(Value::as_f64) else {
                    return Err(String::from(
                        "drag needs a destination point with to_x and to_y.",
                    ));
                };
                if !number.is_finite() || !(0.0..=20_000.0).contains(&number) {
                    return Err(String::from(
                        "Browser drag coordinates must be from 0 to 20000 pixels.",
                    ));
                }
            }
        }
    }
    if matches!(action, "type" | "select") && !valid_browser_ref(args["ref"].as_str().unwrap_or(""))
    {
        return Err(format!(
            "{action} needs a ref from the latest browser snapshot."
        ));
    }
    if action == "type" {
        let text = args["text"].as_str().unwrap_or("");
        if text.len() > 4000 || text.contains('\0') {
            return Err(String::from("Browser text is limited to 4000 characters."));
        }
    }
    if action == "select" && args["value"].as_str().unwrap_or("").trim().is_empty() {
        return Err(String::from(
            "Give the dropdown option or true/false for a checkbox.",
        ));
    }
    if action == "press" {
        let key = args["key"].as_str().unwrap_or("");
        let key = key.trim().to_ascii_lowercase();
        let allowed = matches!(
            key.as_str(),
            "enter"
                | "return"
                | "tab"
                | "escape"
                | "esc"
                | "backspace"
                | "delete"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "space"
                | "up"
                | "down"
                | "left"
                | "right"
        ) || key
            .strip_prefix('f')
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| (1..=12).contains(&value))
            || (key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric());
        if !allowed {
            return Err(String::from(
                "Give one browser key such as enter, tab, escape, or an arrow.",
            ));
        }
    }
    if action == "scroll"
        && !valid_browser_ref(args["ref"].as_str().unwrap_or(""))
        && !matches!(args["direction"].as_str(), Some("up" | "down"))
    {
        return Err(String::from("Browser scroll direction must be up or down."));
    }
    if action == "evaluate" {
        let script = args["script"].as_str().unwrap_or("");
        if script.trim().is_empty() || script.len() > 8_000 {
            return Err(String::from("Page JavaScript must be 1 to 8000 characters."));
        }
        if script.chars().any(|ch| {
            ch.is_control() && ch != '\n' && ch != '\t' || matches!(ch, '\u{2028}' | '\u{2029}')
        }) {
            return Err(String::from("Page JavaScript contains hidden control or line-separator characters."));
        }
        if script.contains("\n\n\n\n") || script.contains("\t\t\t\t") {
            return Err(String::from(
                "Page JavaScript contains long blank runs that could hide code from review.",
            ));
        }
    }
    Ok(())
}

fn valid_browser_ref(reference: &str) -> bool {
    reference.len() <= 16
        && reference.strip_prefix('r').is_some_and(|number| {
            !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit())
        })
}

fn browser_screenshot_attachment(data: &str) -> Option<crate::attach::Incoming> {
    let encoded = data.strip_prefix("data:image/png;base64,")?;
    if encoded.len() > 3_000_000 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes.as_slice()));
    let reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width == 0
        || info.height == 0
        || u64::from(info.width) * u64::from(info.height) > 8_000_000
    {
        return None;
    }
    Some(crate::attach::Incoming {
        name: String::from("browser-screenshot.png"),
        mime: String::from("image/png"),
        data: data.to_string(),
        text: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_is_fitted_so_its_points_map_back() {
        let big = image::RgbaImage::new(2000, 1000);
        let (scaled, sx, sy) = at_point_scale(big, (2000.0, 1000.0));
        assert_eq!((scaled.width(), scaled.height()), (1024, 512));
        assert!((sx - 2000.0 / 1024.0).abs() < 1e-9 && (sy - 1000.0 / 512.0).abs() < 1e-9);
        // A hi-dpi capture of a small page is brought down to the page's own size.
        let (same, sx, _) = at_point_scale(image::RgbaImage::new(1600, 800), (800.0, 400.0));
        assert_eq!((same.width(), same.height()), (800, 400));
        assert!((sx - 1.0).abs() < 1e-9);
        // Width and height round apart, so each axis keeps its own scale.
        let (odd, sx, sy) = at_point_scale(image::RgbaImage::new(3000, 1001), (3000.0, 1001.0));
        assert_eq!((odd.width(), odd.height()), (1024, 342));
        assert!((sx - 3000.0 / 1024.0).abs() < 1e-9 && (sy - 1001.0 / 342.0).abs() < 1e-9);
    }

    #[test]
    fn a_point_is_the_pages_own_until_a_screenshot_says_otherwise() {
        let watch = crate::util::Watch::unbounded();
        let chat = crate::store::new_id();
        assert_eq!(page_point(&chat, 10.0, 20.0, &watch).unwrap(), (10.0, 20.0));
        shots().lock().unwrap().insert(
            chat.clone(),
            ShotView { url: String::from("https://example.test/"), width: Some(1), height: Some(1), scroll_x: Some(0), scroll_y: Some(0), scrolls: Some(0), doc: None, scale_x: 2.0, scale_y: 2.0 },
        );
        // The chat shows no such page now, so the screenshot is of another one.
        assert_eq!(page_point(&chat, 10.0, 20.0, &watch).unwrap_err(), STALE_SHOT);
    }

    #[test]
    fn lines_are_numbered_and_the_rest_is_pointed_to() {
        let (rows, note) = numbered_lines("a\nb\nc\n", 2);
        assert_eq!(rows, "2\tb\n3\tc");
        assert_eq!(note, "Lines 2-3 of 3.");
        let (rows, note) = numbered_lines("a\nb", 5);
        assert!(rows.is_empty());
        assert_eq!(note, "The file has 2 lines.");
        let long = (1..=3000).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        let (_, note) = numbered_lines(&long, 1);
        assert!(note.contains("browser_read_file with start_line"), "{note}");
    }

    #[test]
    fn file_tabs_read_and_edit_a_file_of_the_workspace() {
        let folder = std::env::temp_dir().join(format!("browser-files-{}", crate::store::new_id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("page.html"), "<p>one</p>\n<p>two</p>\n").unwrap();
        let chat = crate::store::new_id();
        let watch = crate::util::Watch::unbounded();
        let say = |name: &str, args: Value| run(name, &args.to_string(), &chat, &folder, &watch, false);
        let opened = say("browser_navigate", json!({"url": "page.html"}));
        assert!(opened.ok, "{}", opened.output);
        assert!(opened.output.contains("File: page.html"), "{}", opened.output);
        let read = say("browser_read_file", json!({}));
        assert!(read.output.contains("1\t<p>one</p>"), "{}", read.output);
        let edit = say("browser_edit_file", json!({"old_text": "two", "new_text": "2"}));
        assert!(edit.ok, "{}", edit.output);
        assert_eq!(std::fs::read_to_string(folder.join("page.html")).unwrap(), "<p>one</p>\n<p>2</p>\n");
        let listed = say("browser_tabs", json!({}));
        assert!(listed.output.contains("1. File: page.html (the agent's tab, in front)"), "{}", listed.output);
        let again = say("browser_edit_file", json!({"old_text": "nothing", "new_text": "x"}));
        assert!(!again.ok && again.output.starts_with("Error: old_text is not in the file"), "{}", again.output);
        let away = say("browser_navigate", json!({"url": "../outside.html"}));
        assert!(!away.ok && away.output.contains("is outside the workspace"), "{}", away.output);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn nothing_open_is_said_in_the_words_of_the_original() {
        let folder = std::env::temp_dir();
        let watch = crate::util::Watch::unbounded();
        let made = run("browser_read_file", "{}", "no-such-chat", &folder, &watch, false);
        assert!(!made.ok);
        assert_eq!(made.output, format!("Error: {NO_FILE}"));
        let tabs = run("browser_tabs", "{}", "no-such-chat", &folder, &watch, false);
        assert!(tabs.output.contains("No tabs are open."), "{}", tabs.output);
    }
}

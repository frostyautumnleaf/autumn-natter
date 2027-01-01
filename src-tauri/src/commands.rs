// The calls the window makes into the engine.
//
// The page of the window requests the state with a short poll, in the same way as the browser
// page of the remote mode, and it sends the actions of the user as named calls. Every command
// is async and takes the engine by reference, so Tauri runs it on a worker thread and a slow
// answer never stops the window from drawing. A command that takes a reference must return a
// Result, so each one does. None of them fail on purpose: a bad value answers with a small "not
// ok" record, and the window reads the state again.

use std::path::Path;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use std::{hash::Hash, hash::Hasher};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewBuilder,
    WebviewUrl,
};

use autumn_natter_core::attach;

use autumn_natter_core::engine::Engine;
use autumn_natter_core::logs;
use autumn_natter_core::web;

static BROWSER_DOWNLOAD_GRANTS: OnceLock<
    Mutex<std::collections::HashMap<String, (std::time::Instant, String)>>,
> = OnceLock::new();
static BROWSER_VIEWPORTS: OnceLock<Mutex<std::collections::HashMap<String, BrowserViewport>>> =
    OnceLock::new();
static BROWSER_SCREENSHOT_SIZES: OnceLock<
    Mutex<std::collections::HashMap<String, (u32, u32)>>,
> = OnceLock::new();
static BROWSER_VISIBLE: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
static BROWSER_NAVIGATION_PENDING: OnceLock<
    Mutex<std::collections::HashMap<String, (String, std::time::Instant)>>,
> = OnceLock::new();

#[derive(Clone, Copy, PartialEq)]
struct BrowserViewport {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn browser_viewport(label: &str) -> Option<BrowserViewport> {
    BROWSER_VIEWPORTS.get()?.lock().ok()?.get(label).copied()
}

// Wry packs Linux child webviews into the window's vertical GTK box. The native browser
// instead needs the same window coordinates as the browser slot in the main webview.
#[cfg(target_os = "linux")]
pub(crate) fn install_browser_overlay(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use gtk::{prelude::*, OverlaySignals};

    window.with_webview(|place| {
        let main = place.inner();
        let Some(parent) = main.parent().and_downcast::<gtk::Box>() else { return };
        let overlay = gtk::Overlay::new();
        overlay.set_widget_name("autumn-browser-overlay");
        overlay.connect_get_child_position(|_, child| {
            let viewport = browser_viewport(child.widget_name().as_str())?;
            Some(gtk::gdk::Rectangle::new(
                viewport.x.round() as i32,
                viewport.y.round() as i32,
                viewport.width.round() as i32,
                viewport.height.round() as i32,
            ))
        });
        parent.remove(&main);
        overlay.add(&main);
        parent.pack_start(&overlay, true, true, 0);
        overlay.show_all();
    })
}

#[cfg(target_os = "linux")]
fn add_browser_view(
    window: tauri::Window,
    builder: WebviewBuilder<tauri::Wry>,
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
) -> Result<tauri::Webview, String> {
    use gtk::prelude::*;

    let (send, receive) = mpsc::sync_channel(1);
    let main = window.clone();
    // Build and reparent in one GTK event so the child never gets a frame in the box.
    window.run_on_main_thread(move || {
        let view = match main.add_child(builder, position, size) {
            Ok(view) => view,
            Err(problem) => {
                let _ = send.send(Err(problem.to_string()));
                return;
            }
        };
        let child_view = view.clone();
        let reply = send.clone();
        if let Err(problem) = view.with_webview(move |place| {
            let child = place.inner();
            let parent = child.parent().and_downcast::<gtk::Box>();
            let overlay = parent.as_ref().and_then(|parent| {
                parent.children().into_iter().find_map(|widget| {
                    widget.downcast::<gtk::Overlay>().ok()
                        .filter(|overlay| overlay.widget_name() == "autumn-browser-overlay")
                })
            });
            let result = if let (Some(parent), Some(overlay)) = (parent, overlay) {
                parent.remove(&child);
                child.set_widget_name(child_view.label());
                overlay.add_overlay(&child);
                child.show();
                Ok(child_view)
            } else {
                child.hide();
                Err(String::from("The native browser sidebar is unavailable."))
            };
            let _ = reply.send(result);
        }) {
            let _ = send.send(Err(problem.to_string()));
        }
    }).map_err(|problem| problem.to_string())?;
    receive.recv_timeout(Duration::from_secs(8))
        .map_err(|_| String::from("The native browser could not be placed in the sidebar."))?
}

#[cfg(not(target_os = "linux"))]
fn add_browser_view(
    window: tauri::Window,
    builder: WebviewBuilder<tauri::Wry>,
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
) -> Result<tauri::Webview, String> {
    window.add_child(builder, position, size).map_err(|problem| problem.to_string())
}

// The state as JSON. The page sends the number it already has (since). When nothing changed,
// the answer stays small.
#[tauri::command]
pub async fn get_state(engine: State<'_, Engine>, since: Option<u64>) -> Result<Value, String> {
    let snap = engine.snapshot();
    Ok(web::state(&snap, since))
}

#[tauri::command]
pub async fn get_browser_page(engine: State<'_, Engine>, tab: u64) -> Result<Value, String> {
    engine
        .browser_page(tab)
        .map(|(url, html)| json!({"url": url, "html": html}))
        .ok_or_else(|| String::from("That browser page is no longer available."))
}

#[tauri::command]
pub async fn browser_window_sync(
    app: AppHandle,
    engine: State<'_, Engine>,
    tab: u64,
    visible: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Value, String> {
    let snap = engine.snapshot();
    if tab == 0 {
        return Err(String::from("Choose a one-based browser tab number."));
    }
    let label = native_browser_label(&snap.chat_id, tab);
    let visible_views = BROWSER_VISIBLE.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    for (one, view) in app.webviews() {
        if one.starts_with("agentic-browser-") && one != label {
            let _ = view.hide();
            if let Ok(mut shown) = visible_views.lock() {
                shown.remove(&one);
            }
        }
    }
    let Some((address, _)) = engine.browser_page(tab) else {
        if let Some(view) = app.get_webview(&label) {
            let _ = view.hide();
        }
        if let Ok(mut shown) = visible_views.lock() {
            shown.remove(&label);
        }
        return if visible {
            Err(String::from("Turn on Browser use and open a page first."))
        } else {
            Ok(json!({"ok": true}))
        };
    };
    if !visible {
        if let Some(view) = app.get_webview(&label) {
            view.hide().map_err(|problem| problem.to_string())?;
        }
        if let Ok(mut shown) = visible_views.lock() {
            shown.remove(&label);
        }
        return Ok(json!({"ok": true}));
    }
    if ![x, y, width, height].iter().all(|value| value.is_finite())
        || x < 0.0
        || y < 0.0
        || width < 1.0
        || height < 1.0
        || width > 20_000.0
        || height > 20_000.0
    {
        return Err(String::from("The browser panel has invalid page bounds."));
    }
    let viewport = BrowserViewport {
        x,
        y,
        width,
        height,
    };
    let previous = BROWSER_VIEWPORTS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .map_err(|_| String::from("The browser panel state is busy."))?
        .insert(label.clone(), viewport);
    let was_visible = visible_views
        .lock()
        .map_err(|_| String::from("The browser panel state is busy."))?
        .contains(&label);
    let position = LogicalPosition::new(x, y);
    let size = LogicalSize::new(width, height);
    if let Some(view) = app.get_webview(&label) {
        let target = tauri::Url::parse(&address).map_err(|problem| problem.to_string())?;
        let current = view.url().map_err(|problem| problem.to_string())?;
        let navigation = BROWSER_NAVIGATION_PENDING
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()));
        let navigate = {
            let mut pending = navigation
                .lock()
                .map_err(|_| String::from("The browser navigation state is busy."))?;
            pending.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(30));
            if current == target {
                pending.remove(&label);
                false
            } else if pending
                .get(&label)
                .is_some_and(|(url, _)| url == target.as_str())
            {
                false
            } else {
                // Layout can change again before the webview reports the new URL.
                pending.insert(label.clone(), (target.to_string(), std::time::Instant::now()));
                true
            }
        };
        if navigate {
            if let Err(problem) = view.navigate(target) {
                if let Ok(mut pending) = navigation.lock() {
                    pending.remove(&label);
                }
                return Err(problem.to_string());
            }
        }
        if previous != Some(viewport) {
            #[cfg(target_os = "linux")]
            view.with_webview(|place| {
                use gtk::prelude::*;
                if let Some(overlay) = place.inner().parent() {
                    overlay.queue_allocate();
                }
            }).map_err(|problem| problem.to_string())?;
            #[cfg(not(target_os = "linux"))]
            view.set_bounds(tauri::Rect { position: position.into(), size: size.into() })
                .map_err(|problem| problem.to_string())?;
        }
        if !was_visible {
            view.show().map_err(|problem| problem.to_string())?;
            visible_views
                .lock()
                .map_err(|_| String::from("The browser panel state is busy."))?
                .insert(label.clone());
        }
        return Ok(json!({"ok": true, "url": address}));
    }

    let target = autumn_natter_core::search::validate_public_browser_url(&address)?;
    let navigation_app = app.clone();
    let navigation_chat = snap.chat_id.clone();
    let navigation_label = label.clone();
    let title_chat = snap.chat_id.clone();
    let popup_app = app.clone();
    let popup_chat = snap.chat_id.clone();
    let proxy = crate::browser_proxy::address()?;
    let proxy_url = tauri::Url::parse(&format!("http://{proxy}"))
        .map_err(|problem| format!("Could not configure the safe browser proxy: {problem}"))?;
    let download_app = app.clone();
    let download_label = label.clone();
    let hiding = autumn_natter_core::adblock::page_script();
    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(target))
        .focused(false)
        .proxy_url(proxy_url)
        .on_navigation(move |target| {
            let Ok(target) = autumn_natter_core::search::parse_public_browser_url(target.as_str()) else {
                return false;
            };
            let accepted = navigation_app
                .try_state::<Engine>()
                .is_some_and(|engine| {
                    engine
                        .note_browser_navigation(&navigation_chat, tab, target.as_str())
                        .is_ok()
                });
            if accepted {
                if let Ok(mut pending) = BROWSER_NAVIGATION_PENDING
                    .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
                    .lock()
                {
                    pending.insert(
                        navigation_label.clone(),
                        (target.to_string(), std::time::Instant::now()),
                    );
                }
            }
            accepted
        })
        .on_document_title_changed(move |view, title| {
            let title = title
                .chars()
                .filter(|ch| !ch.is_control())
                .take(100)
                .collect::<String>();
            if let Some(engine) = view.app_handle().try_state::<Engine>() {
                engine.note_browser_title(&title_chat, tab, &title);
            }
        })
        .on_download(move |webview, event| match event {
            tauri::webview::DownloadEvent::Requested { url, destination } => {
                let approved = BROWSER_DOWNLOAD_GRANTS
                    .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
                    .lock()
                    .ok()
                    .and_then(|mut grants| grants.remove(&download_label))
                    .is_some_and(|(at, approved_url)| {
                        at.elapsed() < Duration::from_secs(5)
                            && approved_url.as_str() == url.as_str()
                    });
                if !approved {
                    let _ = webview.app_handle().emit("agentic-browser-download", json!({
                        "url": url.as_str(), "saved": false, "message": "A page started a download without a matching browser tool action. The download was blocked."
                    }));
                    return false;
                }
                let Ok(directory) = download_app.path().download_dir() else {
                    return false;
                };
                if std::fs::create_dir_all(&directory).is_err() {
                    return false;
                }
                let requested = destination
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| String::from("download"));
                *destination = unique_download_path(&directory, &requested);
                true
            }
            tauri::webview::DownloadEvent::Finished { url, path, success } => {
                let _ = download_app.emit("agentic-browser-download", json!({
                    "url": url.as_str(), "saved": success,
                    "path": path.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
                    "message": if success { "Browser download finished." } else { "Browser download failed." }
                }));
                true
            }
            _ => false,
        })
        .on_new_window(move |target, _| {
            let result = autumn_natter_core::search::parse_public_browser_url(target.as_str())
                .and_then(|target| {
                    popup_app
                        .try_state::<Engine>()
                        .ok_or_else(|| String::from("The browser engine is unavailable."))?
                        .note_browser_new_tab(&popup_chat, target.as_str())
                        .map(|_| ())
                });
            let _ = result;
            tauri::webview::NewWindowResponse::Deny
        })
        .on_permission_request(|_, _| tauri::webview::PermissionResponse::Deny);
    // What the lists of the blocker hide goes into every page, in every frame, before it is drawn.
    if !hiding.is_empty() {
        builder = builder.initialization_script_for_all_frames(hiding);
    }
    let window = app
        .get_window("main")
        .ok_or_else(|| String::from("The main application window is unavailable."))?;
    let view = add_browser_view(window, builder, position, size)?;
    view.show().map_err(|problem| problem.to_string())?;
    visible_views
        .lock()
        .map_err(|_| String::from("The browser panel state is busy."))?
        .insert(label);
    Ok(json!({"ok": true, "url": address}))
}

#[tauri::command]
pub async fn browser_window_action(
    app: AppHandle,
    engine: State<'_, Engine>,
    tab: u64,
    action: Value,
) -> Result<Value, String> {
    let snap = engine.snapshot();
    if !snap.tool_switches.browser_use {
        return Err(String::from("Turn on Browser use before using the page."));
    }
    let label = native_browser_label(&snap.chat_id, tab);
    let view = app
        .get_webview(&label)
        .ok_or_else(|| String::from("Open the browser panel before using its page."))?;
    if action["action"] == "screenshot" {
        let (image, width, height) = native_browser_screenshot(&app, &label)?;
        return Ok(
            json!({"ok": true, "title": "", "image": image, "width": width, "height": height,
            "text": "Screenshot of the visible browser page."}),
        );
    }
    let screenshot_size = BROWSER_SCREENSHOT_SIZES.get().and_then(|sizes| {
        sizes.lock().ok()?.get(&label).copied()
    });
    let (scale_x, scale_y) = browser_viewport(&label).zip(screenshot_size)
        .map(|(rect, (width, height))| (rect.width / f64::from(width), rect.height / f64::from(height)))
        .unwrap_or((1.0, 1.0));
    if action["agent"].is_object() {
        let script = agent_script(&action["agent"], scale_x, scale_y)?;
        return evaluate_browser_action(&view, script);
    }
    let script = browser_action_script(&action, None, scale_x, scale_y)?;
    let result = evaluate_browser_action(&view, script)?;
    let Some(url) = result["download_request"].as_str().filter(|_| action["action"] == "click") else {
        return Ok(result);
    };
    let target = autumn_natter_core::search::parse_public_browser_url(url)?;
    let script = browser_action_script(&action, Some(target.as_str()), scale_x, scale_y)?;
    grant_browser_download(&label, target.as_str());
    let result = evaluate_browser_action(&view, script);
    if !result.as_ref().is_ok_and(|value| value["download_started"] == true) {
        revoke_browser_download(&label);
    }
    result
}

fn evaluate_browser_action(view: &tauri::Webview, script: String) -> Result<Value, String> {
    let (send, receive) = mpsc::sync_channel(1);
    view.eval_with_callback(script, move |result| {
        let _ = send.send(result);
    }).map_err(|problem| problem.to_string())?;
    let result = receive.recv_timeout(Duration::from_secs(8))
        .map_err(|_| String::from("The browser page did not return an action result."))?;
    let parsed: Value = serde_json::from_str(&result).unwrap_or_else(|_| Value::String(result));
    Ok(parsed.as_str()
        .and_then(|inner| serde_json::from_str::<Value>(inner).ok())
        .unwrap_or(parsed))
}

fn grant_browser_download(label: &str, url: &str) {
    if let Ok(mut grants) = BROWSER_DOWNLOAD_GRANTS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
    {
        grants.insert(label.to_string(), (std::time::Instant::now(), url.to_string()));
        grants.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(5));
    }
}

fn revoke_browser_download(label: &str) {
    if let Some(grants) = BROWSER_DOWNLOAD_GRANTS.get() {
        if let Ok(mut grants) = grants.lock() {
            grants.remove(label);
        }
    }
}

fn unique_download_path(directory: &std::path::Path, name: &str) -> std::path::PathBuf {
    let cleaned = name
        .chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(160)
        .collect::<String>();
    let mut cleaned = cleaned.trim_matches([' ', '.']).to_string();
    if cleaned.is_empty() {
        cleaned = String::from("download");
    }
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|suffix| {
                    suffix.len() == 1 && matches!(suffix.as_bytes()[0], b'1'..=b'9')
                })
        })
    {
        cleaned.insert(0, '_');
    }
    let name = cleaned.as_str();
    let candidate = directory.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let extension = path.extension().and_then(|value| value.to_str());
    for number in 1..10_000u32 {
        let numbered = match extension {
            Some(extension) => format!("{stem} ({number}).{extension}"),
            None => format!("{stem} ({number})"),
        };
        let candidate = directory.join(numbered);
        if !candidate.exists() {
            return candidate;
        }
    }
    directory.join(format!(
        "download-{}.bin",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs())
    ))
}

fn native_browser_label(chat: &str, tab: u64) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    chat.hash(&mut hash);
    format!("agentic-browser-{:016x}-{tab}", hash.finish())
}

fn native_browser_screenshot(
    app: &AppHandle,
    label: &str,
) -> Result<(String, u32, u32), String> {
    let shown = BROWSER_VISIBLE.get().and_then(|shown| {
        shown.lock().ok().map(|shown| shown.contains(label))
    }).unwrap_or(false);
    let viewport = browser_viewport(label).filter(|_| shown)
        .ok_or_else(|| String::from("The browser page is not positioned in the visible panel."))?;
    let image = capture_browser_view(app, label, viewport)?;
    let (mut bytes, mut width, mut height) = encode_browser_png(&image, 1_440)?;
    // The engine accepts at most 3 MB of base64. Retry at an edge where even an
    // uncompressed RGBA image fits, so a detailed page still reaches the model.
    if bytes.len() > 2_250_000 {
        (bytes, width, height) = encode_browser_png(&image, 720)?;
    }
    if let Ok(mut sizes) = BROWSER_SCREENSHOT_SIZES
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
    {
        sizes.insert(label.to_string(), (width, height));
    }
    Ok((format!("data:image/png;base64,{}", STANDARD.encode(bytes)), width, height))
}

#[cfg(target_os = "linux")]
fn capture_browser_view(
    app: &AppHandle,
    label: &str,
    _viewport: BrowserViewport,
) -> Result<image::RgbaImage, String> {
    use gtk::prelude::*;
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

    let view = app.get_webview(label)
        .ok_or_else(|| String::from("Open the browser panel before taking a screenshot."))?;
    let (send, receive) = mpsc::sync_channel(1);
    // Snapshot the page itself. Wayland doesn't expose global window positions, and
    // desktop capture could include another window covering the sidebar.
    view.with_webview(move |place| {
        let webview = place.inner();
        if !webview.is_mapped() {
            let _ = send.send(Err(String::from("The native browser page is hidden.")));
            return;
        }
        webview.snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE,
            None::<&gtk::gio::Cancellable>, move |result| {
                let image = result.map_err(|problem| problem.to_string())
                    .and_then(browser_snapshot_pixels);
                let _ = send.send(image);
            });
    }).map_err(|problem| problem.to_string())?;
    receive.recv_timeout(Duration::from_secs(8))
        .map_err(|_| String::from("The native browser did not return a screenshot."))?
}

#[cfg(target_os = "linux")]
fn browser_snapshot_pixels(surface: gtk::cairo::Surface) -> Result<image::RgbaImage, String> {
    let surface = gtk::cairo::ImageSurface::try_from(surface)
        .map_err(|_| String::from("The native browser returned an unsupported screenshot surface."))?;
    let (width, height) = (surface.width(), surface.height());
    if width < 1 || height < 1 || i64::from(width) * i64::from(height) > 24_000_000 {
        return Err(String::from("The native browser screenshot has invalid dimensions."));
    }
    let pixbuf = gtk::gdk::pixbuf_get_from_surface(&surface, 0, 0, width, height)
        .ok_or_else(|| String::from("The native browser screenshot could not be read."))?;
    let channels = pixbuf.n_channels() as usize;
    let stride = pixbuf.rowstride() as usize;
    let pixels = pixbuf.read_pixel_bytes();
    let pixels = pixels.as_ref();
    Ok(image::RgbaImage::from_fn(width as u32, height as u32, |x, y| {
        let offset = y as usize * stride + x as usize * channels;
        let alpha = if channels == 4 { pixels[offset + 3] } else { 255 };
        image::Rgba([pixels[offset], pixels[offset + 1], pixels[offset + 2], alpha])
    }))
}

#[cfg(not(target_os = "linux"))]
fn capture_browser_view(
    app: &AppHandle,
    _label: &str,
    viewport: BrowserViewport,
) -> Result<image::RgbaImage, String> {
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| String::from("The main application window is unavailable."))?;
    let inner = main
        .inner_position()
        .map_err(|problem| problem.to_string())?;
    let scale = main.scale_factor().map_err(|problem| problem.to_string())?;
    let title = main.title().map_err(|problem| problem.to_string())?;
    let captured = autumn_natter_core::desktop::capture_application_window(
        std::process::id(),
        &title,
    )?;
    let image = captured.image;
    let left = inner.x - captured.x
        + (viewport.x * scale).round().clamp(0.0, i32::MAX as f64) as i32;
    let top = inner.y - captured.y
        + (viewport.y * scale).round().clamp(0.0, i32::MAX as f64) as i32;
    let width = (viewport.width * scale).round().max(1.0) as u32;
    let height = (viewport.height * scale).round().max(1.0) as u32;
    if left < 0
        || top < 0
        || width == 0
        || height == 0
        || left as u32 + width > image.width()
        || top as u32 + height > image.height()
        || u64::from(width) * u64::from(height) > 24_000_000
    {
        return Err(String::from(
            "The browser panel bounds are outside the application screenshot.",
        ));
    }
    Ok(image::imageops::crop_imm(&image, left as u32, top as u32, width, height).to_image())
}

fn encode_browser_png(image: &image::RgbaImage, max_edge: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let (width, height) = image.dimensions();
    let resize = (f64::from(max_edge) / f64::from(width.max(height))).min(1.0);
    let shot_width = (f64::from(width) * resize).round().max(1.0) as u32;
    let shot_height = (f64::from(height) * resize).round().max(1.0) as u32;
    let resized;
    let image = if (shot_width, shot_height) == (width, height) { image } else {
        resized = image::imageops::resize(
            image,
            shot_width,
            shot_height,
            image::imageops::FilterType::Triangle,
        );
        &resized
    };
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, shot_width, shot_height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|problem| problem.to_string())?;
        writer
            .write_image_data(image.as_raw())
            .map_err(|problem| problem.to_string())?;
    }
    Ok((bytes, shot_width, shot_height))
}

// A command for the page agent of Unsloth Studio, run in the page. The agent is put into the page
// the first time it is asked, and answers the same way every time after.
fn agent_script(command: &Value, scale_x: f64, scale_y: f64) -> Result<String, String> {
    let source = include_str!("../../frontend/page-agent.js");
    let evaluate = command["op"] == "evaluate";
    let words = serde_json::to_string(command).map_err(|problem| problem.to_string())?;
    // A script is put in as a function, for the page's own rules may refuse to compile one.
    let call = if evaluate {
        let script = command["script"].as_str().unwrap_or("");
        format!(
            "return JSON.stringify(agent.evaluate(String(cmd.id||''),cmd.doc,async function(){{{script}\n}}));"
        )
    } else {
        String::from("return JSON.stringify(agent.run(cmd));")
    };
    Ok(format!(
        r#"(function(cmd,sx,sy){{
          if(cmd.shot===true){{
            for(const k of ['x','to_x'])if(Number.isFinite(+cmd[k]))cmd[k]=Number(cmd[k])*sx;
            for(const k of ['y','to_y'])if(Number.isFinite(+cmd[k]))cmd[k]=Number(cmd[k])*sy;
          }}
          const key=Symbol.for('unsloth.agent');
          if(!Object.prototype.hasOwnProperty.call(window,key)){{ {source}
          }}
          const agent=window[key];
          {call}
        }})({words},{scale_x},{scale_y})"#
    ))
}

fn browser_action_script(
    action: &Value,
    download_url: Option<&str>,
    scale_x: f64,
    scale_y: f64,
) -> Result<String, String> {
    let action = serde_json::to_string(action).map_err(|problem| problem.to_string())?;
    let download = json!(download_url);
    let pointer = include_str!("../../frontend/agent-pointer.js");
    Ok(format!(
        r#"(function(a,downloadUrl,scaleX,scaleY){{
          {pointer}
          for(const k of ['x','to_x'])if(Number.isFinite(+a[k]))a[k]=Number(a[k])*scaleX;
          for(const k of ['y','to_y'])if(Number.isFinite(+a[k]))a[k]=Number(a[k])*scaleY;
          const clean=(v,n=60000)=>String(v||'').replace(/\s+/g,' ').trim().slice(0,n);
          const pageText=(node,limit)=>String(node&&(node.innerText||node.textContent)||'').replace(/(?:Uh oh!\s*)?There was an error while loading\.\s*Please reload this page\s*\.?/gi,'').slice(0,limit||30000);
          const visible=e=>{{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>1&&r.height>1&&s.display!=='none'&&s.visibility!=='hidden'&&s.opacity!=='0'}};
          const name=e=>clean(e.getAttribute('aria-label')||e.getAttribute('placeholder')||e.innerText||e.textContent||e.title||e.name||e.tagName.toLowerCase(),180);
          const role=e=>e.getAttribute('role')||(e.tagName==='A'?'link':e.tagName==='BUTTON'?'button':e.tagName==='SELECT'?'combobox':e.tagName==='INPUT'?(e.type==='checkbox'?'checkbox':e.type==='radio'?'radio':'textbox'):e.tagName==='TEXTAREA'||e.isContentEditable?'textbox':'element');
          const controls=()=>{{let out=[],refs=new Map(),i=1;for(const e of document.querySelectorAll('a[href],button,input:not([type=hidden]),textarea,select,[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[tabindex]')){{if(!visible(e))continue;const ref='r'+i++;refs.set(ref,e);out.push({{ref,role:role(e),name:name(e),href:e.tagName==='A'?e.href:'',type:e.type||'',disabled:!!e.disabled}});if(out.length>=400)break}}window.__autumnNatterBrowserRefs=refs;return out}};
          const refs=window.__autumnNatterBrowserRefs||new Map(),op=String(a.action||a.op||''),el=refs.get(String(a.ref||''))||((Number.isFinite(+a.x)&&Number.isFinite(+a.y))?document.elementFromPoint(+a.x,+a.y):null);
          const result=(text,extra={{}})=>Object.assign({{ok:true,title:document.title,text}},extra);
          const point=(target,x,y)=>{{
            if(Number.isFinite(x)&&Number.isFinite(y))return [x,y];
            const r=target.getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2];
          }};
          if(el&&['click','move','drag','type','select'].includes(op))autumnAgentPlacePointer(...point(el,a.x,a.y));
          if(op==='snapshot'){{const links=controls();return result(pageText(document.body,a.full_page?80000:30000),{{links}})}}
          if(op==='find'){{const q=String(a.query||'').toLowerCase(),links=controls().filter(x=>(x.name+' '+x.role).toLowerCase().includes(q)),text=pageText(document.body,30000).split(/\n+/).filter(x=>x.toLowerCase().includes(q)).slice(0,12).join('\n');return result(text,{{links}})}}
          if(op==='evaluate'){{try{{const value=(new Function(String(a.script||'')))();if(value&&typeof value.then==='function')return {{ok:false,error:'This browser action supports synchronous JavaScript results only.'}};return result(typeof value==='string'?value:JSON.stringify(value))}}catch(e){{return {{ok:false,error:'Page JavaScript failed: '+clean(e&&e.message,500)}}}}}}
          if(op==='click'){{
            if(!el)return {{ok:false,error:'That ref is no longer on the page. Take a fresh snapshot.'}};
            if((el.type||'').toLowerCase()==='file')return {{ok:false,error:'File uploads are blocked. Ask the user to choose a file themselves.'}};
            const link=el.closest('a[href]'),href=link?.href,label=name(el);
            const download=href&&(link.hasAttribute('download')||/\bdownload\b/i.test(label)||/\.(pdf|zip|gz|tar|7z|rar|csv|xlsx?|docx?|pptx?|png|jpe?g|gif|mp4|mp3)(?:$|[?#])/i.test(href));
            if(downloadUrl&&(!download||href!==downloadUrl))return {{ok:false,error:'The download target changed. Take a fresh snapshot.'}};
            if(download&&!downloadUrl)return {{ok:true,download_request:href}};
            if(href&&!download&&new URL(href).origin!==location.origin)return {{ok:true,navigate:href,title:document.title,text:'Opened '+label+'.'}};
            const [x,y]=point(el,a.x,a.y);
            el.dispatchEvent(new MouseEvent('click',{{bubbles:true,cancelable:true,clientX:x,clientY:y}}));
            return result('Clicked '+label+'.',{{download_started:!!(download&&downloadUrl)}});
          }}
          if(op==='move'){{if(!el)return {{ok:false,error:'That ref is no longer on the page. Take a fresh snapshot.'}};const [x,y]=point(el,a.x,a.y);el.dispatchEvent(new MouseEvent('mouseover',{{bubbles:true,clientX:x,clientY:y}}));el.dispatchEvent(new MouseEvent('mousemove',{{bubbles:true,clientX:x,clientY:y}}));return result('Moved over '+name(el)+'.')}}
          if(op==='drag'){{const to=refs.get(String(a.to_ref||''));if(!el||(!to&&(!Number.isFinite(+a.to_x)||!Number.isFinite(+a.to_y))))return {{ok:false,error:'The drag points are no longer valid. Take a fresh snapshot.'}};const [sx,sy]=point(el,a.x,a.y),[tx,ty]=point(to,a.to_x,a.to_y);el.dispatchEvent(new MouseEvent('mousedown',{{bubbles:true,clientX:sx,clientY:sy,button:0}}));document.dispatchEvent(new MouseEvent('mousemove',{{bubbles:true,clientX:tx,clientY:ty,button:0}}));document.dispatchEvent(new MouseEvent('mouseup',{{bubbles:true,clientX:tx,clientY:ty,button:0}}));autumnAgentPlacePointer(tx,ty);return result('Dragged the page item.')}}
          if(op==='type'){{if(!el)return {{ok:false,error:'That ref is no longer on the page. Take a fresh snapshot.'}};if((el.type||'').toLowerCase()==='password'||/password|passcode|card number|security code|payment/i.test(name(el)))return {{ok:false,error:'The browser will not type into password or payment fields.'}};if(!('value'in el)&&!el.isContentEditable)return {{ok:false,error:'That ref is not a text field.'}};if(el.isContentEditable)el.textContent=String(a.text||'');else{{const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,String(a.text||''))}}el.dispatchEvent(new InputEvent('input',{{bubbles:true,inputType:'insertText',data:String(a.text||'')}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));if(a.submit){{const f=el.form||el.closest&&el.closest('form');if(f){{f.requestSubmit()}}}}return result('Typed into '+name(el)+'.')}}
          if(op==='select'){{if(!el)return {{ok:false,error:'That ref is no longer on the page. Take a fresh snapshot.'}};const v=String(a.value||'');if(el.tagName==='SELECT'){{const option=Array.from(el.options).find(o=>o.label.toLowerCase()===v.toLowerCase()||o.value===v);if(!option)return {{ok:false,error:'No dropdown option matched.'}};el.value=option.value}}else if(el.type==='checkbox'||el.type==='radio')el.checked=/^(true|yes|1)$/i.test(v);else return {{ok:false,error:'That ref is not a select, checkbox, or radio.'}};el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));return result('Changed '+name(el)+'.')}}
          if(op==='scroll'){{if(a.ref&&!el)return {{ok:false,error:'That ref is no longer on the page. Take a fresh snapshot.'}};const amount=Math.max(1,Math.min(30,Number(a.amount)||1));if(el)el.scrollIntoView({{block:'center'}});else window.scrollBy({{top:(a.direction==='up'?-1:1)*Math.max(200,innerHeight*.75)*amount,behavior:'instant'}});return result(pageText(document.body,30000),{{links:controls()}})}}
          if(op==='press'){{const target=el||document.activeElement||document.body,key=String(a.key||'').toLowerCase(),form=target.form||target.closest&&target.closest('form');if((key==='enter'||key==='return')&&form){{form.requestSubmit(target.matches&&target.matches('button[type=submit],input[type=submit]')?target:undefined);return result('Submitted the page form.')}}if((key==='enter'||key==='return')&&target.matches&&target.matches('a,button,[role=button]')){{target.click();return result('Activated '+name(target)+'.')}}if((key===' '||key==='space')&&target.matches&&target.matches('button,[role=button],input[type=checkbox],input[type=radio]')){{target.click();return result('Activated '+name(target)+'.')}}if(key==='tab'){{const list=Array.from(document.querySelectorAll('a[href],button,input:not([disabled]),textarea,select,[tabindex]:not([tabindex="-1"])')).filter(visible),at=list.indexOf(document.activeElement),next=list[(at+1)%Math.max(1,list.length)];if(next)next.focus();return result('Moved focus to '+(next?name(next):'the next control')+'.')}}if((key==='backspace'||key==='delete')&&(target instanceof HTMLInputElement||target instanceof HTMLTextAreaElement)){{const start=target.selectionStart,end=target.selectionEnd,from=start===end?Math.max(0,start-(key==='backspace'?1:0)):start,to=start===end?Math.min(target.value.length,end+(key==='delete'?1:0)):end;target.setRangeText('',from,to,'end');target.dispatchEvent(new InputEvent('input',{{bubbles:true,inputType:'deleteContentBackward'}}));return result('Edited '+name(target)+'.')}}const map={{return:'Enter',esc:'Escape',space:' ',up:'ArrowUp',down:'ArrowDown',left:'ArrowLeft',right:'ArrowRight'}};const actual=map[key]||a.key;target.dispatchEvent(new KeyboardEvent('keydown',{{key:actual,bubbles:true,cancelable:true}}));target.dispatchEvent(new KeyboardEvent('keyup',{{key:actual,bubbles:true,cancelable:true}}));return result('Pressed '+clean(actual,20)+'.')}}
          return {{ok:false,error:'Unsupported native browser action.'}};
        }})({action},{download},{scale_x},{scale_y})"#
    ))
}

// One action of the user. The name is the same as the route of the remote page, so the two
// share the mapping in web::action.
#[tauri::command]
pub async fn action(
    engine: State<'_, Engine>,
    path: String,
    body: Option<Value>,
) -> Result<Value, String> {
    let text = body.map(|value| value.to_string()).unwrap_or_default();
    // The calls of the Live weights window wait for the engine of the model, which may take minutes.
    if let Some(asked) = web::live_waits(&path, &text) {
        return tauri::async_runtime::spawn_blocking(move || web::live_told(autumn_natter_core::live::call(&asked)))
            .await
            .map_err(|problem| problem.to_string());
    }
    Ok(web::action(&engine, &path, &text))
}

// One attachment of a message, for the block the window draws. The page asks by the id the
// state gave with the message, and gets back the name, the type, the data URL of an image, or
// the text of a file.
#[tauri::command]
pub async fn get_attachment(engine: State<'_, Engine>, id: String) -> Result<Value, String> {
    match engine.attachment(&id) {
        Some(record) => Ok(json!({
            "name": record.name,
            "mime": record.mime,
            "data": record.data,
            "text": record.text,
        })),
        None => Err("That attachment is not here".to_string()),
    }
}

// All of the plan of the open chat, for the window that reads it at a click on the heading over
// the conversation.
#[tauri::command]
pub async fn get_plan(engine: State<'_, Engine>) -> Result<Value, String> {
    match engine.plan() {
        Some(words) => Ok(json!({ "words": words })),
        None => Err("This chat has no plan".to_string()),
    }
}

// A file the user was proposed by the download tool, and all of such an propose wound into one
// archive. The window has no web server between it and the engine, so the bytes return as a
// data URL and the window hangs them on a link; the remote page requests the same two items
// over http. Only the working directory of the open chat is opened for either, which is the rule the
// file tools work to.
#[tauri::command]
pub async fn get_gift(engine: State<'_, Engine>, path: String) -> Result<Value, String> {
    Ok(web::gift_value(&engine, &path))
}

// Writes a file of an offer straight into the Downloads folder of the user, under a name no file there has. The bytes are
// not carried through the page: a webview that is given a data address to download does nothing with it on some systems.
#[tauri::command]
pub async fn save_gift(app: tauri::AppHandle, engine: State<'_, Engine>, path: String) -> Result<Value, String> {
    let Some((name, _, bytes)) = engine.gift(&path) else {
        return Ok(json!({ "ok": false, "status": engine.gift_why(&path) }));
    };
    Ok(save_in_downloads(&app, &name, &bytes))
}

#[tauri::command]
pub async fn save_gift_zip(app: tauri::AppHandle, engine: State<'_, Engine>, paths: Vec<String>) -> Result<Value, String> {
    let Some((name, bytes)) = engine.gift_zip(&paths) else {
        let why = paths.first().map(|one| engine.gift_why(one)).unwrap_or_else(|| String::from("No file was named"));
        return Ok(json!({ "ok": false, "status": why }));
    };
    Ok(save_in_downloads(&app, &name, &bytes))
}

// Writes a board of a design into the Downloads folder, as a page or as a picture. The picture is drawn by a browser of its own.
#[tauri::command]
pub async fn save_mockup(app: tauri::AppHandle, engine: State<'_, Engine>, chat: String, design: String, board: String, kind: String) -> Result<Value, String> {
    let saver = engine.mockup_saver(&chat);
    tauri::async_runtime::spawn_blocking(move || match saver.and_then(|saver| saver.file(&design, &board, &kind)) {
        Ok((name, _, bytes)) => save_in_downloads(&app, &name, &bytes),
        Err(why) => json!({ "ok": false, "status": why }),
    })
    .await
    .map_err(|problem| problem.to_string())
}

fn save_in_downloads(app: &tauri::AppHandle, name: &str, bytes: &[u8]) -> Value {
    let Ok(directory) = app.path().download_dir() else {
        return json!({ "ok": false, "status": "This computer has no Downloads folder to save into" });
    };
    if let Err(problem) = std::fs::create_dir_all(&directory) {
        return json!({ "ok": false, "status": format!("{}: {problem}", directory.display()) });
    }
    let place = unique_download_path(&directory, name);
    match std::fs::write(&place, bytes) {
        Ok(()) => json!({ "ok": true, "path": place.display().to_string(), "name": place.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }),
        Err(problem) => json!({ "ok": false, "status": format!("{}: {problem}", place.display()) }),
    }
}

#[tauri::command]
pub async fn get_gift_zip(engine: State<'_, Engine>, paths: Vec<String>) -> Result<Value, String> {
    Ok(web::gift_zip_value(&engine, &paths))
}

// What the general sidebar asks of the folder of a chat.
#[tauri::command]
pub async fn workspace(
    engine: State<'_, Engine>,
    what: String,
    chat: String,
    path: String,
) -> Result<Value, String> {
    Ok(web::workspace_value(&engine, &what, &chat, &path, true))
}

// A file or a folder of the general sidebar, put into the Downloads folder: a file as it is, and a
// folder as an archive. What could not be finished is taken away again.
#[tauri::command]
pub async fn workspace_save(app: tauri::AppHandle, engine: State<'_, Engine>, chat: String, path: String) -> Result<Value, String> {
    let (root, from, name) = engine.handed_out(&chat, &path, true)?;
    let directory = app.path().download_dir().map_err(|_| "This computer has no Downloads folder to save into")?;
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&directory).map_err(|problem| format!("{}: {problem}", directory.display()))?;
        let folder = from.is_dir();
        let place = unique_download_path(&directory, &if folder { format!("{name}.zip") } else { name.clone() });
        let mut file = std::fs::File::create_new(&place).map_err(|problem| format!("{}: {problem}", place.display()))?;
        let done = if folder {
            autumn_natter_core::folderzip::write(&root, &from, &name, std::io::BufWriter::new(&file), Some(&place))
        } else {
            std::fs::File::open(&from).and_then(|mut read| std::io::copy(&mut read, &mut file)).map(|_| 0)
        };
        match done {
            Ok(left) => Ok(json!({ "ok": true, "path": place.display().to_string(), "left": left })),
            Err(problem) => {
                let _ = std::fs::remove_file(&place);
                Err(format!("It could not be saved to {}: {problem}", place.display()))
            }
        }
    })
    .await
    .map_err(|problem| problem.to_string())?
}

// The editors on this computer that a file can be opened in, for the Open list of the sidebar.
const EDITORS: [(&str, &str); 7] = [
    ("code", "Visual Studio Code"),
    ("codium", "VSCodium"),
    ("zed", "Zed"),
    ("zeditor", "Zed"),
    ("kate", "Kate"),
    ("gedit", "gedit"),
    ("idea", "IntelliJ IDEA"),
];

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

#[tauri::command]
pub async fn workspace_editors() -> Result<Value, String> {
    let found: Vec<Value> = EDITORS
        .iter()
        .filter(|(program, _)| on_path(program))
        .map(|(program, label)| json!({ "id": program, "label": label }))
        .collect();
    Ok(Value::Array(found))
}

// True for a file the desktop would run rather than show. The folder is written to by the model,
// so such a file is never handed to the desktop to open.
fn runs_when_opened(path: &std::path::Path) -> bool {
    let named = path
        .extension()
        .and_then(|end| end.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|end| {
            ["desktop", "exe", "bat", "cmd", "com", "msi", "scr", "lnk", "appimage", "run", "jar"]
                .contains(&end.as_str())
        });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        named || path.metadata().is_ok_and(|one| one.is_file() && one.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    named
}

// Open a file of the folder of a chat: with the program the desktop has for it, in the folder
// that holds it, or in one of the editors above.
#[tauri::command]
pub async fn workspace_open(
    engine: State<'_, Engine>,
    chat: String,
    path: String,
    with: String,
) -> Result<Value, String> {
    let root = engine.place_of(&chat, true).ok_or("There is no folder to open from")?;
    let file = autumn_natter_core::workspace::inside(&root, &path)?;
    let desktop = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let folder = if file.is_dir() { file.clone() } else { file.parent().unwrap_or(&root).to_path_buf() };
    let (program, target) = match with.as_str() {
        "folder" => (desktop.to_string(), folder),
        "default" if !file.is_dir() && runs_when_opened(&file) => {
            return Err("This file would run when opened. Open its folder instead.".into())
        }
        "default" => (desktop.to_string(), file),
        editor if EDITORS.iter().any(|(program, _)| *program == editor) => (editor.to_string(), file),
        _ => return Err("That is no way of opening a file".into()),
    };
    let mut child = std::process::Command::new(&program)
        .arg(&target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|problem| format!("{program} could not be started: {problem}"))?;
    std::thread::spawn(move || child.wait());
    Ok(json!({ "ok": true }))
}

// Open a site the answer used in the browser of the computer. Only an address of the public web
// goes through - the same check the browser panel puts on a page - and it is handed to the opener
// of the desktop as one argument, never to a shell.
#[tauri::command]
pub async fn open_link(url: String) -> Result<Value, String> {
    let target = autumn_natter_core::search::parse_public_browser_url(&url)?;
    let desktop = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(desktop)
        .arg(target.as_str())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|problem| format!("{desktop} could not be started: {problem}"))?;
    std::thread::spawn(move || child.wait());
    Ok(json!({ "ok": true }))
}

// The contents of one file of a show, for the window that checks a file whole. The bytes come
// by the name the block of the show carries, under the same rule of the working directory as the call
// that made the block: while the sandbox of the chat remains only the working directory of the chat is
// opened, and with the sandbox off a file of the computer may be read. A type the window has no
// way of showing is refused.
#[tauri::command]
pub async fn get_displayed(engine: State<'_, Engine>, path: String) -> Result<Value, String> {
    Ok(web::display_value(&engine, &path))
}

// The settings of the program, for the settings panel. The same three calls are behind the
// routes of the remote page, in `web`.
#[tauri::command]
pub async fn get_config(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(web::config_value(&engine))
}

// The installed engines, for the Program tab. What is asked of them goes through `action`.
#[tauri::command]
pub async fn get_engines(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(web::engines_value(&engine))
}

// Store new settings, and refresh what depends on them.
#[tauri::command]
pub async fn save_config(engine: State<'_, Engine>, config: Value) -> Result<Value, String> {
    Ok(web::save_config(&engine, config))
}

// Every repository on disk, most recently used first. The settings panel shows all of them,
// while the top bar shows five.
#[tauri::command]
pub async fn list_repositories(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(web::repositories_value(&engine))
}

// The pre-written prompts of the Program tab. Without an id the call gives the lines of the
// table; with one it gives the text of that prompt, for the user asked to read it.
#[tauri::command]
pub async fn get_prompts(id: String) -> Result<Value, String> {
    Ok(web::prompts_value(&id))
}

// Everything the Model tab needs: the settings it holds, the devices of the computer, and the
// three lists of choices.
#[tauri::command]
pub async fn get_model_settings(engine: State<'_, Engine>, id: String) -> Result<Value, String> {
    Ok(web::model_settings_value(&engine, &id))
}

// Save the settings of one model. A running server is stopped, because it was started with the
// old values.
#[tauri::command]
pub async fn save_model_settings(
    engine: State<'_, Engine>,
    id: String,
    settings: Value,
) -> Result<Value, String> {
    Ok(web::save_model_settings(&engine, &id, settings))
}

// The servers of the user's own, for the MCP tab of the settings panel. The state carries their
// names, their icons and their tools; all of a server, its code included, comes from here.
#[tauri::command]
pub async fn get_mcp(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(web::mcp_value(&engine))
}

// The embedding model of the sources, for the section at the top of the Program tab: the choice
// of the model, its quantization and its vision projector, which of the files are in the folder,
// whether the server that counts the words runs, and how a download is going.
#[tauri::command]
pub async fn get_embed_state(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(engine.embedding_state())
}

// The sources of the open chat, for the pop-up of the sources: the files and their state, the
// folder they are in, the number of them, and the job that may be going on over them.
#[tauri::command]
pub async fn get_sources(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(engine.sources_value())
}

// The logs, for the Logs tab of the settings panel: the output of llama-server, and the log the
// program writes of its own work. The list is small: the name of every log of that type that is
// kept, the date and the time it is at, its size, and which of them this run of the program is
// writing. The type comes with the request, and a word that is neither type is read as the log
// of llama-server.
#[tauri::command]
pub async fn get_logs(kind: Option<String>) -> Result<Value, String> {
    Ok(web::logs_value(logs::Kind::of_word(
        kind.as_deref().unwrap_or_default(),
    )))
}

// One log, from its end. The page asks again by itself while the update of the tab is on live
// or on five seconds, and once when the user presses the button of it. A name that is not the
// name of a log returns the text of an error, as the page of the remote mode does.
#[tauri::command]
pub async fn get_log(id: String, tail: Option<u64>, kind: Option<String>) -> Result<Value, String> {
    Ok(web::log_value(
        logs::Kind::of_word(kind.as_deref().unwrap_or_default()),
        &id,
        tail,
    ))
}

// The command line the next answer will use, read again whenever a field of the Model tab
// moves. Nothing is started: only the arguments are built.
#[tauri::command]
pub async fn preview_command(
    engine: State<'_, Engine>,
    id: String,
    settings: Value,
) -> Result<String, String> {
    Ok(web::preview_line(&engine, &id, settings)
        .as_str()
        .unwrap_or_default()
        .to_string())
}

// ---------------------------------------------------------------- files of the machine
//
// The window takes a file the way the system pointers one over, which is not the way a browser
// page does it. The web view of the system on Linux is WebKitGTK, and WebKitGTK does not bring
// a file let go over the window down to the page at all (the web view of the system keeps its
// list of the drop targets to a handful of types of text, and a file is none of them), and a
// paste of an image brings no file either. Both paths therefore end on this side: the window is
// informed of the drop by Tauri itself, and the clipboard of the computer is asked through the
// toolkit of the system.
//
// What returns is the form the page hangs over the chat composer: the whole name with its
// ending, the type of file, the data URL of an image, or the text of a text file. A file of
// neither carries neither, for nothing else of it would mean anything to the model.

// The most bytes of one file the window reads from the computer. A file bigger than this is on
// the message by name only, for nothing of it would fit a chat anyway.
const MOST_FILE_BYTES: u64 = 12 * 1024 * 1024;

// The files of a list of places, in the order they were given, and no more of them than one
// message may carry.
fn taken(paths: &[String]) -> Vec<Value> {
    paths
        .iter()
        .take(attach::MAX_ATTACHMENTS)
        .filter_map(|place| take_one(place))
        .collect()
}

// One file of the places, read as the page holds it. A place that is no file gives nothing at
// all. A file too big to be read, or one whose type is neither an image nor a text file,
// remains by name only.
fn take_one(place: &str) -> Option<Value> {
    let name = attach::tidy_name(place);
    if name.is_empty() {
        return None;
    }
    // A place that is no file - a directory of the computer, or a place that is not there at
    // all - gives nothing to hang on a message.
    if !std::fs::metadata(place).ok()?.is_file() {
        return None;
    }
    let mime = attach::mime_of(&name).to_string();
    let mut kind = attach::kind_of(&name, &mime);
    let mut data = String::new();
    let mut words = String::new();
    // A file whose ending is not known is opened once, and is a text file when what is in it is
    // text: a template, a file of a tool, a file with no ending. A document that has a reader of its own is
    // not.
    if kind == "file" && !autumn_natter_core::documents::is_document(&name, &mime) {
        if let Some(bytes) = read_small(Path::new(place)) {
            if attach::looks_like_text(&bytes) {
                kind = "text";
            }
        }
    }
    // Only an image and a text file are worth opening. The rest goes to the model by its name,
    // for nothing else of it would mean anything.
    if kind == "video" {
        // A video is read up to the most the program sends, and is by its name only beyond it.
        if let Some(bytes) = read_up_to(Path::new(place), attach::MAX_VIDEO_BYTES) {
            data = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
        }
    } else if kind != "file" {
        if let Some(bytes) = read_small(Path::new(place)) {
            if kind == "image" {
                // An image is sent whatever its size, for there is no ceiling on the size of a
                // file the user hangs on a message. Only the reading of it is bounded, by the
                // space of one file above.
                data = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
            } else {
                match String::from_utf8(bytes) {
                    Ok(all) => {
                        if all.chars().count() > attach::MAX_TEXT_CHARS {
                            let kept: String = all.chars().take(attach::MAX_TEXT_CHARS).collect();
                            words = format!("{}\n{}", kept, attach::CUT_NOTE);
                        } else {
                            words = all;
                        }
                    }
                    // Text that turn out not to be text: the file remains by its name, as any
                    // other file of bytes does.
                    Err(_) => kind = "file",
                }
            }
        }
    }
    Some(json!({
        "name": name,
        "mime": mime,
        "kind": kind,
        "data": data,
        "text": words,
    }))
}

// The bytes of a file, when it is a file and no bigger than the space of one attachment.
// Nothing returns for a folder, for a place that is not there, or for a file too big to be
// taken in.
fn read_small(path: &Path) -> Option<Vec<u8>> {
    read_up_to(path, MOST_FILE_BYTES)
}

// The bytes of a file, when it is a file and no bigger than the most given.
fn read_up_to(path: &Path, most: u64) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok()?.len();
    if size == 0 || size > most {
        return None;
    }
    std::fs::read(path).ok()
}

// The files of a drop the window saw. The window is informed the places of the files, and the
// user put each of them to the program by letting go of it, so they are read as they are now.
#[tauri::command]
pub async fn take_files(paths: Vec<String>) -> Result<Value, String> {
    Ok(json!({ "files": taken(&paths) }))
}

// The clipboard of the computer, asked on the side of the window. The places of a file copied
// from the file manager come first, for a place keeps the name of the file; an image of a
// viewer or of a screen tool comes as no place at all, and is read as it is now.
//
// The answer always reports which path the window took, so the page never asks twice for the
// same: "computer" means the clipboard was read here, and an error means it was not, and the
// page may ask the web view instead.
#[cfg(target_os = "linux")]
#[tauri::command]
pub fn clipboard_take() -> Result<Value, String> {
    // GTK is the work of one thread, which is the thread of the window. A call that arrived on
    // another thread answers that it did nothing, rather than ask GTK of a thread it does not
    // belong to.
    if !gtk::glib::MainContext::default().is_owner() {
        return Err(
            "the clipboard of the computer is read on the thread of the window".to_string(),
        );
    }
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    // The clipboard is first asked what it holds, and only then reached for. Every ask of the
    // clipboard is a wait on whatever program holds it, so the window asks once for the list of
    // types, and then for the one item it is after.
    let kinds: Vec<String> = clipboard
        .wait_for_targets()
        .map(|targets| {
            targets
                .iter()
                .map(|target| target.name().as_str().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let holds = |kind: &str| kinds.iter().any(|one| one.as_str() == kind);

    // A file copied from the file manager comes as a list of places, and a place keeps the
    // whole name of the file. That is worth more than the image a viewer may have put beside
    // the same file, so the places of a copy are requested before an image.
    if holds("text/uri-list") || holds(LIST_OF_PLACES) {
        let mut places: Vec<String> = Vec::new();
        if holds("text/uri-list") {
            places = clipboard
                .wait_for_uris()
                .iter()
                .filter_map(|uri| uri_to_place(uri.as_str()))
                .collect();
        }
        if places.is_empty() {
            places = icon_list(&clipboard);
        }
        return Ok(json!({ "files": taken(&places), "source": "machine" }));
    }
    // Then an image, which the clipboard holds as pixels of its own. They are written out as a
    // portable network image, which is what an image the model is shown has to be.
    if kinds.iter().any(|kind| kind.starts_with("image/")) {
        if let Some(picture) = clipboard.wait_for_image() {
            let png = picture.save_to_bufferv("png", &[]).map_err(|problem| {
                format!(
                    "the image of the clipboard could not be written: {}",
                    problem
                )
            })?;
            // The image is sent whatever its size, for there is no ceiling on the size of a
            // file the user hangs on a message.
            let data = format!("data:image/png;base64,{}", STANDARD.encode(&png));
            return Ok(json!({
                "files": [{
                    "name": "pasted-picture.png",
                    "mime": "image/png",
                    "kind": "image",
                    "data": data,
                    "text": "",
                }],
                "source": "machine",
            }));
        }
    }
    // Text of the clipboard is the business of the chat composer, which was given it by the
    // paste itself. Nothing of the type was requested here.
    Ok(json!({ "files": [], "source": "machine" }))
}

// The clipboard of the computer of the other systems is read by the page, which the web view of
// those systems does allow.
#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub fn clipboard_take() -> Result<Value, String> {
    Err("the clipboard of the computer is read by the page on this system".to_string())
}

// The place on the disk that an address of the clipboard means. The addresses come with the odd
// characters of a name written out in parts.
#[cfg(target_os = "linux")]
pub(crate) fn uri_to_place(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let place = percent_encoding::percent_decode_str(rest)
        .decode_utf8_lossy()
        .into_owned();
    (!place.is_empty()).then_some(place)
}

// The list of places the file manager of GNOME copies with, for it does not always put the
// plain list of addresses beside it.
#[cfg(target_os = "linux")]
const LIST_OF_PLACES: &str = "x-special/gnome-icon-list";

// The places of that list. The list remains one address to a line, and the manager ends it with
// a nothing of its own.
#[cfg(target_os = "linux")]
fn icon_list(clipboard: &gtk::Clipboard) -> Vec<String> {
    let atom = gtk::gdk::Atom::intern(LIST_OF_PLACES);
    let Some(held) = clipboard.wait_for_contents(&atom) else {
        return Vec::new();
    };
    let words = String::from_utf8_lossy(&held.data()).into_owned();
    words
        .split(['\n', '\0'])
        .filter_map(|line| uri_to_place(line.trim()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A directory of its own for the files of one test, for the tests run together and none of
    // them may look at another's work.
    fn room() -> std::path::PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let place =
            std::env::temp_dir().join(format!("atnatter-window-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).expect("a test place for the files can be made");
        place
    }

    // An image of the computer comes as a data URL, a text file as its text, and a file of
    // neither by name only.
    #[test]
    fn a_file_of_the_machine_comes_as_its_kind() {
        let place = room();
        std::fs::write(place.join("swatch.png"), b"not really an image, but bytes")
            .expect("an image of the test can be written");
        std::fs::write(place.join("note.md"), "the words of the note")
            .expect("a text file of the test can be written");
        std::fs::write(place.join("model.bin"), b"\x00\x01 by bytes")
            .expect("a file of bytes of the test can be written");
        let places = vec![
            place.join("swatch.png").to_string_lossy().into_owned(),
            place.join("note.md").to_string_lossy().into_owned(),
            place.join("model.bin").to_string_lossy().into_owned(),
        ];
        let made = taken(&places);
        assert_eq!(made.len(), 3, "every file of the places was checked");
        assert_eq!(made[0]["kind"], "image");
        assert!(made[0]["data"]
            .as_str()
            .unwrap_or("")
            .starts_with("data:image/png;base64,"));
        assert_eq!(made[1]["kind"], "text");
        assert_eq!(made[1]["text"], "the words of the note");
        assert_eq!(made[2]["kind"], "file");
        assert_eq!(made[2]["data"], "");
        assert_eq!(made[2]["text"], "");
        let _ = std::fs::remove_dir_all(&place);
    }

    // A file with text that is not text, and a file too big to be taken in, both remain by
    // their names. A folder gives nothing at all, and neither does a place that is not there.
    #[test]
    fn a_file_that_cannot_be_read_gives_its_name_only() {
        let place = room();
        std::fs::write(place.join("words.txt"), b"\xff\xfe not words")
            .expect("a file of no text can be written");
        let big = place.join("big.png");
        let made = std::fs::File::create(&big).expect("a big file can be made");
        made.set_len(MOST_FILE_BYTES + 1)
            .expect("a big file can be stretched");
        let mut places = vec![
            place.join("words.txt").to_string_lossy().into_owned(),
            big.to_string_lossy().into_owned(),
            place.to_string_lossy().into_owned(),
            place.join("nowhere.txt").to_string_lossy().into_owned(),
        ];
        let made = taken(&places);
        assert_eq!(
            made.len(),
            2,
            "a folder and a place of nowhere give nothing"
        );
        assert_eq!(made[0]["kind"], "file", "text that is not text is a file");
        assert_eq!(made[1]["kind"], "image");
        assert_eq!(
            made[1]["data"], "",
            "an image too big for the space is not read"
        );
        places.clear();
        let _ = std::fs::remove_dir_all(&place);
    }

    // The scripts the native view is given for the page agent, written out so they can be run in
    // a page by hand: the folder is named by AUTUMN_AGENT_SCRIPTS.
    #[test]
    fn the_scripts_for_the_page_agent_are_whole_javascript() {
        let snapshot = agent_script(&json!({"op": "snapshot", "fullPage": true, "base": 1, "span": 1000}), 1.0, 1.0).unwrap();
        let evaluate = agent_script(
            &json!({"op": "evaluate", "id": "s1", "doc": "r2", "script": "return document.title;"}),
            1.0,
            1.0,
        )
        .unwrap();
        assert!(snapshot.contains("agent.run(cmd)") && evaluate.contains("agent.evaluate("));
        if let Some(folder) = std::env::var_os("AUTUMN_AGENT_SCRIPTS") {
            let folder = std::path::PathBuf::from(folder);
            std::fs::write(folder.join("snapshot.js"), snapshot).unwrap();
            std::fs::write(folder.join("evaluate.js"), evaluate).unwrap();
        }
    }
}

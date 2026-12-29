//! Which screens and windows there are on Linux.
//!
//! X11 tells everybody. Wayland tells a program nothing about other programs' windows, so every
//! desktop is asked through what it offers: KWin's scripting service (KDE Plasma), the sockets of
//! sway and Hyprland. GNOME offers nothing: there the programs themselves tell that they have a
//! window, and where it is has to be found in the picture (`anchor`).

use super::super::element::{Kind, Window};
use super::super::geometry::{ordered, Rect, Screen};
use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Whom to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Kde,
    Sway(PathBuf),
    Hyprland(PathBuf),
    /// A Wayland desktop that tells nothing (GNOME and others).
    Closed,
    X11,
}

/// The desktop this program runs on.
pub fn source() -> Source {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let wayland = set("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
    if !wayland {
        return Source::X11;
    }
    if let Some(socket) = set("SWAYSOCK") {
        return Source::Sway(PathBuf::from(socket));
    }
    if let (Some(signature), Some(runtime)) = (set("HYPRLAND_INSTANCE_SIGNATURE"), set("XDG_RUNTIME_DIR")) {
        return Source::Hyprland(PathBuf::from(runtime).join("hypr").join(signature).join(".socket.sock"));
    }
    if std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase().contains("kde") {
        return Source::Kde;
    }
    Source::Closed
}

/// The windows, topmost first; minimized ones too. None: this desktop does not tell.
pub fn windows(source: &Source) -> Option<Vec<Window>> {
    let mut all = windows_of(source)?;
    // The pictures this program lays over the desktop are no windows for anybody.
    all.retain(|w| !(w.pid == std::process::id() && w.title.is_empty()));
    for window in &mut all {
        if let Some(name) = super::super::programs::called(&window.app_id).or_else(|| super::super::programs::called(&window.app)) {
            window.app = name;
        }
    }
    Some(all)
}

/// Brings a window to the front, as a click on it in the taskbar would. False: this desktop has no
/// way for a program to ask for that.
pub fn raise(source: &Source, window: &Window) -> bool {
    match source {
        Source::Kde => {
            let key = serde_json::Value::from(window.key.as_str());
            let body = format!(
                "var all = workspace.windowList ? workspace.windowList() : workspace.clientList(); var done = false;
  for (var i = 0; i < all.length; i++) {{ var w = all[i]; if (String(w.internalId !== undefined ? w.internalId : w.windowId) !== {key}) continue;
    if (w.minimized) w.minimized = false; if (workspace.activeWindow !== undefined) workspace.activeWindow = w; else workspace.activeClient = w; if (workspace.raiseWindow) workspace.raiseWindow(w); done = true; }}
  answer({{ done: done }});"
            );
            kwin::run(&body).is_ok_and(|v| v["done"] == true)
        }
        Source::Sway(socket) => {
            window.key.parse::<u64>().is_ok_and(|id| sway_request(socket, 0, &format!("[con_id={id}] focus")).is_some_and(|v| v[0]["success"] == true))
        }
        Source::Hyprland(socket) => window.key.starts_with("0x") && window.key[2..].chars().all(|c| c.is_ascii_hexdigit()) && {
            let mut answer = String::new();
            UnixStream::connect(socket).is_ok_and(|mut s| {
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                s.write_all(format!("dispatch focuswindow address:{}", window.key).as_bytes()).is_ok() && s.read_to_string(&mut answer).is_ok() && answer.trim() == "ok"
            })
        },
        Source::X11 => x11::raise(&window.key),
        Source::Closed => false,
    }
}

/// Where the user's pointer is, where the desktop tells.
pub fn pointer(source: &Source) -> Option<(f64, f64)> {
    match source {
        Source::Kde => kwin::pointer(),
        Source::X11 => x11::pointer(),
        _ => None,
    }
}

fn windows_of(source: &Source) -> Option<Vec<Window>> {
    match source {
        Source::Kde => kwin::ask(),
        Source::Sway(socket) => sway(socket),
        Source::Hyprland(socket) => hyprland(socket),
        Source::X11 => x11::windows(),
        Source::Closed => None,
    }
}

/// The screens. `display`: the Wayland socket to ask, for a workspace of its own; None: this session's.
pub fn screens(source: &Source, display: Option<&Path>) -> Result<Vec<Screen>, String> {
    let found = match source {
        Source::X11 => x11::screens()?,
        _ => outputs::ask(display)?,
    };
    if found.is_empty() {
        return Err(String::from("The desktop reports no screen."));
    }
    let mut found = ordered(found);
    if !found.iter().any(|s| s.main) {
        // Wayland has no main screen for programs; the one at the origin is it nearly always.
        let at = found.iter().position(|s| s.area.x == 0.0 && s.area.y == 0.0).unwrap_or(0);
        found[at].main = true;
    }
    Ok(found)
}

fn rect_of(v: &Value) -> Rect {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
    Rect::new(n("x"), n("y"), n("width"), n("height"))
}

// ---------------------------------------------------------------------------------------------
// sway

/// The socket of the sway that runs in a folder of its own.
pub fn sway_socket_in(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("sway-ipc.")))
}

/// One question to sway: 0 a command, 3 the outputs, 4 the tree.
pub fn sway_request(socket: &Path, kind: u32, payload: &str) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut message = Vec::from(*b"i3-ipc");
    message.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    message.extend_from_slice(&kind.to_le_bytes());
    message.extend_from_slice(payload.as_bytes());
    stream.write_all(&message).ok()?;
    let mut head = [0u8; 14];
    stream.read_exact(&mut head).ok()?;
    if &head[..6] != b"i3-ipc" {
        return None;
    }
    let length = u32::from_le_bytes([head[6], head[7], head[8], head[9]]) as usize;
    if length > 16 * 1024 * 1024 {
        return None;
    }
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

/// `tabbed`: lies in tabs or a stack, of which only one is seen.
fn sway_collect(node: &Value, floating: bool, tabbed: bool, found: &mut Vec<(bool, Window)>) {
    let list = |name: &str| node[name].as_array().cloned().unwrap_or_default();
    let (nodes, floats) = (list("nodes"), list("floating_nodes"));
    let is_window = matches!(node["type"].as_str(), Some("con" | "floating_con"))
        && nodes.is_empty()
        && floats.is_empty()
        && (node["app_id"].is_string() || node["window_properties"].is_object());
    if is_window {
        let hidden = node["visible"] == false;
        if hidden && !tabbed {
            return;
        }
        let class = node["window_properties"]["class"].as_str().unwrap_or("");
        let id = node["app_id"].as_str().filter(|s| !s.is_empty()).unwrap_or(class);
        let frame = rect_of(&node["rect"]);
        let inner = rect_of(&node["window_rect"]);
        let inside = if inner.is_empty() { frame } else { inner.shift(frame.x, frame.y) };
        let title = rect_of(&node["deco_rect"]);
        let window = Window {
            key: node["id"].to_string(),
            app: id.to_string(),
            app_id: id.to_lowercase(),
            title: node["name"].as_str().unwrap_or("").to_string(),
            pid: node["pid"].as_u64().unwrap_or(0) as u32,
            frame: if title.is_empty() { frame } else { Rect::new(frame.x, frame.y - title.h, frame.w, frame.h + title.h) },
            inside,
            // Where in what the program draws the window begins.
            shadowed: Some(rect_of(&node["geometry"])).filter(|own| own.x > 0.0 || own.y > 0.0).map_or(Rect::default(), |own| Rect::new(inside.x - own.x, inside.y - own.y, inside.w + own.x * 2.0, inside.h + own.y * 2.0)),
            kind: Kind::Normal,
            front: node["focused"] == true,
            minimized: hidden,
            lost: false,
        };
        found.push((floating, window));
        return;
    }
    // A workspace that is not shown has no window that is.
    let shown = |n: &Value| n.to_string().contains("\"visible\":true");
    let tabbed = (tabbed || matches!(node["layout"].as_str(), Some("tabbed" | "stacked"))) && shown(node);
    for child in &nodes {
        sway_collect(child, floating, tabbed, found);
    }
    for child in &floats {
        sway_collect(child, true, false, found);
    }
}

fn sway(socket: &Path) -> Option<Vec<Window>> {
    let mut found = Vec::new();
    sway_collect(&sway_request(socket, 4, "")?, false, false, &mut found);
    let mut panels = Vec::new();
    // Newer versions tell about bars and menus that are no windows.
    for output in sway_request(socket, 3, "").and_then(|v| v.as_array().cloned()).unwrap_or_default() {
        let at = rect_of(&output["rect"]);
        for one in output["layer_shell_surfaces"].as_array().into_iter().flatten() {
            let name = one["namespace"].as_str().unwrap_or("");
            if name.starts_with("autumn-natter") {
                continue;
            }
            let place = rect_of(&one["extent"]).shift(at.x, at.y);
            let kind = match one["layer"].as_str() {
                Some("background" | "bottom") if place.area() > at.area() * 0.8 => Kind::Back,
                _ => Kind::Panel,
            };
            panels.push(Window { key: format!("layer-{name}-{}", panels.len()), app: name.into(), app_id: name.to_lowercase(), frame: place, inside: place, kind, ..Window::default() });
        }
    }
    // Floating windows lie over the others; in each group the later one is above.
    found.reverse();
    let (over, under): (Vec<_>, Vec<_>) = found.into_iter().partition(|(floating, _)| *floating);
    let mut all: Vec<Window> = panels.iter().filter(|p| p.kind == Kind::Panel).cloned().collect();
    all.extend(over.into_iter().chain(under).map(|(_, w)| w));
    all.extend(panels.into_iter().filter(|p| p.kind == Kind::Back));
    Some(all)
}

// ---------------------------------------------------------------------------------------------
// Hyprland

fn hyprland_request(socket: &Path, command: &str) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.write_all(command.as_bytes()).ok()?;
    let mut body = String::new();
    stream.read_to_string(&mut body).ok()?;
    serde_json::from_str(&body).ok()
}

fn hyprland_window(one: &Value) -> Window {
    let n = |list: &str, at: usize| one[list][at].as_f64().unwrap_or(0.0);
    let class = one["class"].as_str().unwrap_or("");
    let at = Rect::new(n("at", 0), n("at", 1), n("size", 0), n("size", 1));
    Window {
        key: one["address"].as_str().unwrap_or("").to_string(),
        app: class.to_string(),
        app_id: class.to_lowercase(),
        title: one["title"].as_str().unwrap_or("").to_string(),
        pid: one["pid"].as_u64().unwrap_or(0) as u32,
        frame: at,
        inside: at,
        ..Window::default()
    }
}

fn hyprland(socket: &Path) -> Option<Vec<Window>> {
    let clients = hyprland_request(socket, "j/clients")?;
    let monitors = hyprland_request(socket, "j/monitors").unwrap_or(Value::Null);
    let shown: Vec<i64> = monitors.as_array().into_iter().flatten().filter_map(|m| m["activeWorkspace"]["id"].as_i64()).collect();
    let front = hyprland_request(socket, "j/activewindow").and_then(|w| w["address"].as_str().map(String::from));
    let mut all: Vec<(bool, i64, Window)> = clients
        .as_array()?
        .iter()
        .filter(|one| one["mapped"] != false && one["hidden"] != true)
        .filter(|one| shown.is_empty() || one["workspace"]["id"].as_i64().is_some_and(|id| shown.contains(&id)))
        .map(|one| {
            let mut window = hyprland_window(one);
            window.front = front.as_deref() == Some(window.key.as_str());
            (one["floating"] != true, one["focusHistoryID"].as_i64().unwrap_or(i64::MAX), window)
        })
        .collect();
    // Floating ones lie above; among them the one used last is the topmost we can tell.
    all.sort_by_key(|(tiled, order, _)| (*tiled, *order));
    let mut found: Vec<Window> = Vec::new();
    let layers = hyprland_request(socket, "j/layers").unwrap_or(Value::Null);
    for (_, output) in layers.as_object().into_iter().flatten() {
        for level in ["3", "2"] {
            for one in output["levels"][level].as_array().into_iter().flatten() {
                let name = one["namespace"].as_str().unwrap_or("");
                if name.starts_with("autumn-natter") {
                    continue;
                }
                let n = |k: &str| one[k].as_f64().unwrap_or(0.0);
                let at = Rect::new(n("x"), n("y"), n("w"), n("h"));
                let pid = one["pid"].as_u64().unwrap_or(0) as u32;
                found.push(Window { key: format!("layer-{}", one["address"].as_str().unwrap_or("")), app: name.into(), app_id: name.to_lowercase(), pid, frame: at, inside: at, kind: Kind::Panel, ..Window::default() });
            }
        }
    }
    found.extend(all.into_iter().map(|(_, _, w)| w));
    Some(found)
}

// ---------------------------------------------------------------------------------------------
// KDE Plasma

/// A script run by KWin tells this program over D-Bus what it sees.
pub mod kwin {
    use super::*;
    use zbus::interface;

    static SINK: Mutex<Option<std::sync::mpsc::Sender<String>>> = Mutex::new(None);
    static LINK: OnceLock<Result<zbus::Connection, String>> = OnceLock::new();
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    struct Receiver;

    #[interface(name = "org.autumn.natter.Desk")]
    impl Receiver {
        fn put(&self, text: String) {
            if let Ok(held) = SINK.lock() {
                if let Some(sink) = held.as_ref() {
                    let _ = sink.send(text);
                }
            }
        }
    }

    fn link() -> Result<&'static zbus::Connection, String> {
        LINK.get_or_init(|| {
            futures::executor::block_on(async {
                zbus::connection::Builder::session()
                    .map_err(|e| e.to_string())?
                    .serve_at("/desk", Receiver)
                    .map_err(|e| e.to_string())?
                    .method_timeout(Duration::from_secs(3))
                    .build()
                    .await
                    .map_err(|e| e.to_string())
            })
        })
        .as_ref()
        .map_err(Clone::clone)
    }

    /// The script that describes all windows, from the topmost down.
    const LIST: &str = r#"
  function box(g) { return g ? { x: g.x, y: g.y, width: g.width, height: g.height } : null; }
  function kind(w) {
    if (w.desktopWindow) return 'back';
    if (w.dock) return 'panel';
    if (w.notification || w.criticalNotification || w.onScreenDisplay) return 'notice';
    if (w.popupMenu || w.dropdownMenu || w.comboBox || w.tooltip || w.appletPopup || w.popupWindow) return 'popup';
    if (w.dialog || w.modal || w.transient) return 'dialog';
    return 'normal';
  }
  function here(w) {
    try {
      if (w.onAllDesktops || !w.desktops || !w.desktops.length) return true;
      for (var i = 0; i < w.desktops.length; i++) if (w.desktops[i] === workspace.currentDesktop) return true;
      return false;
    } catch (e) { return true; }
  }
  var all = [], out = [], active = workspace.activeWindow || workspace.activeClient || null;
  try { all = workspace.stackingOrder; } catch (e) { all = workspace.windowList ? workspace.windowList() : workspace.clientList(); }
  for (var i = all.length - 1; i >= 0; i--) {
    var w = all[i];
    if (!w || w.deleted || !here(w) || (w.hidden && !w.minimized)) continue;
    if (!(w.frameGeometry.width > 0 && w.frameGeometry.height > 0)) continue;
    out.push({ key: String(w.internalId !== undefined ? w.internalId : w.windowId), caption: String(w.caption || ''),
      resourceClass: String(w.resourceClass || ''), resourceName: String(w.resourceName || ''), desktopFileName: String(w.desktopFileName || ''),
      pid: Number(w.pid) || 0, frame: box(w.frameGeometry), inside: box(w.clientGeometry), shadowed: box(w.bufferGeometry), kind: kind(w), minimized: !!w.minimized, front: w === active });
  }
  answer({ windows: out });
"#;

    /// Run a piece of script in KWin and wait for what it says with `answer(...)`.
    pub fn run(body: &str) -> Result<Value, String> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().map_err(|_| "KWin is busy")?;
        let connection = link()?;
        let me = connection.unique_name().ok_or("no name on the session bus")?.to_string();
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let script = format!(
            "(function () {{ function answer(v) {{ v.serial = {serial}; callDBus('{me}', '/desk', 'org.autumn.natter.Desk', 'Put', JSON.stringify(v)); }}\ntry {{ {body} }} catch (e) {{ answer({{ problem: String(e) }}); }} }})();"
        );
        let (send, receive) = std::sync::mpsc::channel();
        *SINK.lock().map_err(|_| "KWin is busy")? = Some(send);
        let started = futures::executor::block_on(start(connection, serial, &script));
        let until = Instant::now() + Duration::from_secs(2);
        let answer = started.and_then(|()| loop {
            match receive.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(text) => {
                    let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    if value["serial"].as_u64() == Some(serial) {
                        break match value["problem"].as_str() {
                            Some(problem) => Err(format!("KWin: {problem}")),
                            None => Ok(value),
                        };
                    }
                }
                Err(_) => break Err(String::from("KWin did not answer.")),
            }
        });
        if let Ok(mut held) = SINK.lock() {
            *held = None;
        }
        answer
    }

    async fn start(connection: &zbus::Connection, serial: u64, script: &str) -> Result<(), String> {
        // KWin reads a script from a file.
        let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let path = folder.join(format!("autumn-natter-desk-{}-{serial}.js", std::process::id()));
        std::fs::write(&path, script).map_err(|e| e.to_string())?;
        let plugin = format!("autumn-natter-desk-{}-{serial}", std::process::id());
        let scripting = zbus::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await.map_err(|e| e.to_string())?;
        let outcome = async {
            let id: i32 = scripting.call("loadScript", &(path.to_string_lossy().as_ref(), plugin.as_str())).await.map_err(|e| e.to_string())?;
            let mut last = String::from("KWin did not run the script.");
            for object in [format!("/Scripting/Script{id}"), format!("/{id}")] {
                match connection.call_method(Some("org.kde.KWin"), object.as_str(), Some("org.kde.kwin.Script"), "run", &()).await {
                    Ok(_) => return Ok(()),
                    Err(error) => last = error.to_string(),
                }
            }
            Err(last)
        }
        .await;
        let _ = scripting.call::<_, _, bool>("unloadScript", &(plugin.as_str(),)).await;
        let _ = std::fs::remove_file(&path);
        outcome
    }

    pub(super) fn window(one: &Value) -> Window {
        let text = |k: &str| one[k].as_str().unwrap_or("").to_string();
        let class = if text("resourceClass").is_empty() { text("resourceName") } else { text("resourceClass") };
        let desktop = text("desktopFileName");
        let frame = rect_of(&one["frame"]);
        let inside = rect_of(&one["inside"]);
        let kind = match one["kind"].as_str() {
            Some("back") => Kind::Back,
            Some("panel") => Kind::Panel,
            Some("notice") => Kind::Notice,
            Some("popup") => Kind::Popup,
            Some("dialog") => Kind::Dialog,
            _ => Kind::Normal,
        };
        Window {
            key: text("key"),
            app: class.clone(),
            app_id: if desktop.is_empty() { class.to_lowercase() } else { desktop.to_lowercase() },
            title: text("caption"),
            pid: one["pid"].as_u64().unwrap_or(0) as u32,
            frame,
            inside: if inside.is_empty() { frame } else { inside },
            shadowed: rect_of(&one["shadowed"]),
            kind,
            front: one["front"] == true,
            minimized: one["minimized"] == true,
            lost: false,
        }
    }

    /// Where the user's pointer is.
    pub fn pointer() -> Option<(f64, f64)> {
        let value = run("answer({ x: workspace.cursorPos.x, y: workspace.cursorPos.y });").ok()?;
        Some((value["x"].as_f64()?, value["y"].as_f64()?))
    }

    pub fn ask() -> Option<Vec<Window>> {
        let value = run(LIST).ok()?;
        Some(value["windows"].as_array()?.iter().map(window).collect())
    }
}

// ---------------------------------------------------------------------------------------------
// Screens on Wayland

mod outputs {
    use super::*;
    use wayland_client::{
        globals::{registry_queue_init, GlobalListContents},
        protocol::{wl_output, wl_registry},
        Connection, Dispatch, Proxy, QueueHandle, WEnum,
    };
    use wayland_protocols::xdg::xdg_output::zv1::client::{
        zxdg_output_manager_v1::ZxdgOutputManagerV1,
        zxdg_output_v1::{self, ZxdgOutputV1},
    };

    #[derive(Default, Clone)]
    struct Output {
        name: String,
        place: (i32, i32),
        mode: (i32, i32),
        turned: bool,
        scale: i32,
        logical_place: Option<(i32, i32)>,
        logical_size: Option<(i32, i32)>,
    }

    #[derive(Default)]
    struct State {
        list: Vec<Output>,
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<ZxdgOutputManagerV1, ()> for State {
        fn event(_: &mut Self, _: &ZxdgOutputManagerV1, _: <ZxdgOutputManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<wl_output::WlOutput, usize> for State {
        fn event(state: &mut Self, _: &wl_output::WlOutput, event: wl_output::Event, at: &usize, _: &Connection, _: &QueueHandle<Self>) {
            let Some(one) = state.list.get_mut(*at) else { return };
            match event {
                wl_output::Event::Geometry { x, y, transform, .. } => {
                    one.place = (x, y);
                    use wl_output::Transform as T;
                    one.turned = matches!(transform, WEnum::Value(T::_90 | T::_270 | T::Flipped90 | T::Flipped270));
                }
                wl_output::Event::Mode { flags, width, height, .. } => {
                    if matches!(flags, WEnum::Value(f) if f.contains(wl_output::Mode::Current)) {
                        one.mode = (width, height);
                    }
                }
                wl_output::Event::Scale { factor } => one.scale = factor,
                wl_output::Event::Name { name } => one.name = name,
                _ => {}
            }
        }
    }
    impl Dispatch<ZxdgOutputV1, usize> for State {
        fn event(state: &mut Self, _: &ZxdgOutputV1, event: zxdg_output_v1::Event, at: &usize, _: &Connection, _: &QueueHandle<Self>) {
            let Some(one) = state.list.get_mut(*at) else { return };
            match event {
                zxdg_output_v1::Event::LogicalPosition { x, y } => one.logical_place = Some((x, y)),
                zxdg_output_v1::Event::LogicalSize { width, height } => one.logical_size = Some((width, height)),
                zxdg_output_v1::Event::Name { name } if one.name.is_empty() => one.name = name,
                _ => {}
            }
        }
    }

    pub fn ask(display: Option<&Path>) -> Result<Vec<Screen>, String> {
        let connection = super::connect(display)?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let mut state = State::default();
        let mut held = Vec::new();
        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" {
                let at = state.list.len();
                state.list.push(Output { scale: 1, ..Output::default() });
                held.push(globals.registry().bind::<wl_output::WlOutput, _, _>(global.name, global.version.min(4), &qh, at));
            }
        }
        if let Ok(manager) = globals.bind::<ZxdgOutputManagerV1, _, _>(&qh, 1..=3, ()) {
            for (at, output) in held.iter().enumerate() {
                manager.get_xdg_output(output, &qh, at);
            }
        }
        for _ in 0..2 {
            queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        }
        Ok(state
            .list
            .iter()
            .filter(|o| o.mode.0 > 0 && o.mode.1 > 0)
            .map(|o| {
                let pixels = if o.turned { (o.mode.1, o.mode.0) } else { o.mode };
                let size = o.logical_size.unwrap_or((pixels.0 / o.scale.max(1), pixels.1 / o.scale.max(1)));
                let place = o.logical_place.unwrap_or(o.place);
                Screen {
                    number: 0,
                    name: o.name.clone(),
                    area: Rect::new(f64::from(place.0), f64::from(place.1), f64::from(size.0), f64::from(size.1)),
                    scale: f64::from(pixels.0) / f64::from(size.0.max(1)),
                    main: false,
                }
            })
            .collect())
    }
}

/// A connection to a Wayland desktop: this session's, or the one behind a socket.
pub fn connect(display: Option<&Path>) -> Result<wayland_client::Connection, String> {
    match display {
        Some(path) => {
            let socket = UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
            wayland_client::Connection::from_socket(socket).map_err(|e| e.to_string())
        }
        None => wayland_client::Connection::connect_to_env().map_err(|e| format!("no Wayland desktop: {e}")),
    }
}

// ---------------------------------------------------------------------------------------------
// X11

pub mod x11 {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, MapState, Window as Id, WindowClass};
    use x11rb::rust_connection::RustConnection;

    struct Server {
        link: RustConnection,
        root: Id,
        atoms: Mutex<std::collections::HashMap<&'static str, u32>>,
    }

    impl Server {
        fn open() -> Option<Server> {
            let (link, screen) = x11rb::connect(None).ok()?;
            let root = link.setup().roots.get(screen)?.root;
            Some(Server { link, root, atoms: Mutex::default() })
        }

        fn atom(&self, name: &'static str) -> u32 {
            if let Some(known) = self.atoms.lock().ok().and_then(|a| a.get(name).copied()) {
                return known;
            }
            let found = self.link.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.atom);
            if let Ok(mut atoms) = self.atoms.lock() {
                atoms.insert(name, found);
            }
            found
        }

        fn raw(&self, window: Id, name: &'static str) -> Vec<u8> {
            self.link
                .get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 4096)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.value)
                .unwrap_or_default()
        }

        fn numbers(&self, window: Id, name: &'static str) -> Vec<u32> {
            self.raw(window, name).chunks_exact(4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]])).collect()
        }

        fn place(&self, window: Id) -> Option<Rect> {
            let size = self.link.get_geometry(window).ok()?.reply().ok()?;
            let at = self.link.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
            Some(Rect::new(f64::from(at.dst_x), f64::from(at.dst_y), f64::from(size.width), f64::from(size.height)))
        }

        fn describe(&self, window: Id, active: Id) -> Option<Window> {
            let inside = self.place(window)?;
            let text = |raw: Vec<u8>| String::from_utf8_lossy(&raw).trim_end_matches('\0').to_string();
            let mut title = text(self.raw(window, "_NET_WM_NAME"));
            if title.is_empty() {
                title = text(self.raw(window, "WM_NAME"));
            }
            let class = self.raw(window, "WM_CLASS");
            let names: Vec<String> = class.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
            // Left, right, top, bottom of the title bar and the edges the window manager draws.
            let edges = self.numbers(window, "_NET_FRAME_EXTENTS");
            let edge = |at: usize| f64::from(edges.get(at).copied().unwrap_or(0).min(400));
            let frame = Rect::new(inside.x - edge(0), inside.y - edge(2), inside.w + edge(0) + edge(1), inside.h + edge(2) + edge(3));
            // GTK's own shadow around its windows belongs to nobody.
            let shadow = self.numbers(window, "_GTK_FRAME_EXTENTS");
            let shade = |at: usize| f64::from(shadow.get(at).copied().unwrap_or(0).min(200));
            let trim = |r: Rect| Rect::new(r.x + shade(0), r.y + shade(2), r.w - shade(0) - shade(1), r.h - shade(2) - shade(3));
            let kinds = self.numbers(window, "_NET_WM_WINDOW_TYPE");
            let is = |name: &'static str| kinds.contains(&self.atom(name));
            let kind = if is("_NET_WM_WINDOW_TYPE_DESKTOP") {
                Kind::Back
            } else if is("_NET_WM_WINDOW_TYPE_DOCK") {
                Kind::Panel
            } else if is("_NET_WM_WINDOW_TYPE_NOTIFICATION") {
                Kind::Notice
            } else if is("_NET_WM_WINDOW_TYPE_POPUP_MENU") || is("_NET_WM_WINDOW_TYPE_DROPDOWN_MENU") || is("_NET_WM_WINDOW_TYPE_TOOLTIP") || is("_NET_WM_WINDOW_TYPE_COMBO") {
                Kind::Popup
            } else if is("_NET_WM_WINDOW_TYPE_DIALOG") {
                Kind::Dialog
            } else {
                Kind::Normal
            };
            let states = self.numbers(window, "_NET_WM_STATE");
            Some(Window {
                key: window.to_string(),
                app: names.last().cloned().unwrap_or_default(),
                app_id: names.first().map(|n| n.to_lowercase()).unwrap_or_default(),
                title,
                pid: self.numbers(window, "_NET_WM_PID").first().copied().unwrap_or(0),
                frame: trim(frame),
                inside: trim(inside),
                shadowed: if shadow.is_empty() { Rect::default() } else { inside },
                kind,
                front: window == active,
                minimized: states.contains(&self.atom("_NET_WM_STATE_HIDDEN")),
                lost: false,
            })
        }

        /// Windows no window manager looks after: menus, tooltips; and all windows when there is no manager.
        fn loose(&self, managed: &[Id]) -> Vec<Id> {
            let children = self.link.query_tree(self.root).ok().and_then(|c| c.reply().ok()).map(|r| r.children).unwrap_or_default();
            children
                .into_iter()
                .rev()
                .filter(|w| !managed.contains(w))
                .filter(|w| {
                    self.link.get_window_attributes(*w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| {
                        a.map_state == MapState::VIEWABLE && a.class == WindowClass::INPUT_OUTPUT && (a.override_redirect || managed.is_empty())
                    })
                })
                .collect()
        }
    }

    pub fn raise(key: &str) -> bool {
        let (Some(server), Ok(window)) = (Server::open(), key.parse::<Id>()) else { return false };
        // The window manager does it, as when the taskbar asks (source 2).
        let ask = x11rb::protocol::xproto::ClientMessageEvent::new(32, window, server.atom("_NET_ACTIVE_WINDOW"), [2, 0, 0, 0, 0]);
        let mask = x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_REDIRECT | x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_NOTIFY;
        server.link.send_event(false, server.root, mask, ask).is_ok_and(|c| c.check().is_ok())
    }

    pub fn pointer() -> Option<(f64, f64)> {
        let server = Server::open()?;
        let at = server.link.query_pointer(server.root).ok()?.reply().ok()?;
        Some((f64::from(at.root_x), f64::from(at.root_y)))
    }

    pub fn windows() -> Option<Vec<Window>> {
        let server = Server::open()?;
        let mut managed = server.numbers(server.root, "_NET_CLIENT_LIST_STACKING");
        if managed.is_empty() {
            managed = server.numbers(server.root, "_NET_CLIENT_LIST");
        }
        let active = server.numbers(server.root, "_NET_ACTIVE_WINDOW").first().copied().unwrap_or(0);
        let active = if active != 0 {
            active
        } else {
            server.link.get_input_focus().ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.focus)
        };
        let here = server.numbers(server.root, "_NET_CURRENT_DESKTOP").first().copied();
        let mut found = Vec::new();
        for window in server.loose(&managed) {
            if let Some(mut one) = server.describe(window, active) {
                if one.inside.w < 4.0 || one.inside.h < 4.0 || one.title == super::super::OVERLAY {
                    continue;
                }
                if !managed.is_empty() && one.kind == Kind::Normal {
                    one.kind = Kind::Popup;
                }
                found.push(one);
            }
        }
        for window in managed.iter().rev() {
            let desk = server.numbers(*window, "_NET_WM_DESKTOP").first().copied();
            if let (Some(desk), Some(here)) = (desk, here) {
                if desk != here && desk != u32::MAX {
                    continue;
                }
            }
            if let Some(one) = server.describe(*window, active) {
                found.push(one);
            }
        }
        Some(found)
    }

    pub fn screens() -> Result<Vec<Screen>, String> {
        let server = Server::open().ok_or("The X11 display does not answer.")?;
        let monitors = server.link.randr_get_monitors(server.root, true).ok().and_then(|c| c.reply().ok()).map(|r| r.monitors).unwrap_or_default();
        let mut found: Vec<Screen> = monitors
            .iter()
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| Screen {
                number: 0,
                name: server.link.get_atom_name(m.name).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.name).into_owned()).unwrap_or_default(),
                area: Rect::new(f64::from(m.x), f64::from(m.y), f64::from(m.width), f64::from(m.height)),
                scale: 1.0,
                main: m.primary,
            })
            .collect();
        if found.is_empty() {
            let size = server.link.get_geometry(server.root).ok().and_then(|c| c.reply().ok()).ok_or("The X11 display has no screen.")?;
            found.push(Screen { number: 1, name: String::new(), area: Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height)), scale: 1.0, main: true });
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sway_tree_gives_the_shown_windows_floating_ones_first() {
        let window = |id: u32, app: &str, focused: bool, visible: bool, x: i32| {
            serde_json::json!({"id": id, "type": "con", "app_id": app, "name": app, "pid": id, "focused": focused, "visible": visible,
                "rect": {"x": x, "y": 24, "width": 640, "height": 776}, "window_rect": {"x": 2, "y": 0, "width": 636, "height": 774},
                "deco_rect": {"x": 0, "y": 0, "width": 640, "height": 24}, "nodes": [], "floating_nodes": []})
        };
        let mut float = window(6, "pop", false, true, 300);
        float["type"] = "floating_con".into();
        let tree = serde_json::json!({"type": "root", "nodes": [{"type": "output", "nodes": [{"type": "workspace",
            "nodes": [window(3, "foot", false, true, 0), window(4, "gimp", true, true, 640), window(5, "gone", false, false, 0)],
            "floating_nodes": [float]}], "floating_nodes": []}], "floating_nodes": []});
        let mut found = Vec::new();
        sway_collect(&tree, false, false, &mut found);
        assert_eq!(found.iter().map(|(f, w)| (*f, w.app.as_str())).collect::<Vec<_>>(), [(false, "foot"), (false, "gimp"), (true, "pop")]);
        let gimp = &found[1].1;
        assert!(gimp.front);
        assert_eq!(gimp.inside, Rect::new(642.0, 24.0, 636.0, 774.0));
        assert_eq!(gimp.frame, Rect::new(640.0, 0.0, 640.0, 800.0));
    }

    #[test]
    fn kwin_windows_are_told_with_their_kind_and_inner_area() {
        let one = serde_json::json!({"key": "{a}", "caption": "Notes", "resourceClass": "org.kde.kwrite", "desktopFileName": "org.kde.kwrite", "pid": 42,
            "frame": {"x": 1920, "y": 0, "width": 800, "height": 630}, "inside": {"x": 1920, "y": 30, "width": 800, "height": 600}, "kind": "dialog", "minimized": false, "front": true});
        let window = kwin::window(&one);
        assert_eq!((window.kind, window.front, window.pid), (Kind::Dialog, true, 42));
        assert_eq!(window.inside, Rect::new(1920.0, 30.0, 800.0, 600.0));
        let bare = serde_json::json!({"frame": {"x": 0, "y": 1040, "width": 1920, "height": 40}, "inside": null, "kind": "panel"});
        assert_eq!(kwin::window(&bare).inside, Rect::new(0.0, 1040.0, 1920.0, 40.0));
    }
}

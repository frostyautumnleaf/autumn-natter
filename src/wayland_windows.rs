//! Which windows there are and which is in front, on Wayland.
//!
//! Wayland shows a program no other program's windows, so each desktop is asked through what it
//! offers for that: KWin's scripting service (KDE Plasma), the IPC of sway and of Hyprland, and
//! the shell's introspection service (GNOME). A desktop that offers none of them has no window
//! information, and every window there is unidentified.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use crate::desk_windows::{Window, Windows};

/// Where the windows are asked of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Kde,
    Sway(PathBuf),
    Hyprland(PathBuf),
    Gnome,
}

/// The desktop of this session, as far as it can tell windows.
pub fn session_source() -> Option<Source> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if let Some(socket) = std::env::var_os("SWAYSOCK").filter(|s| !s.is_empty()) {
        return Some(Source::Sway(PathBuf::from(socket)));
    }
    if let (Some(signature), Some(runtime)) = (std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE"), runtime) {
        let socket = runtime.join("hypr").join(signature).join(".socket.sock");
        return Some(Source::Hyprland(socket));
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if desktop.contains("kde") {
        return Some(Source::Kde);
    }
    if desktop.contains("gnome") {
        return Some(Source::Gnome);
    }
    None
}

static CACHE: OnceLock<Mutex<Vec<(Source, Instant, Option<Windows>)>>> = OnceLock::new();
const FRESH: Duration = Duration::from_millis(150);

/// The windows now, as the desktop lists them. Asked at most every moment: a call of the tool asks
/// for them several times, and a desktop is slow to answer.
pub fn windows(source: &Source) -> Option<Windows> {
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(held) = cache.lock() {
        if let Some((_, at, found)) = held.iter().find(|(one, _, _)| one == source) {
            if at.elapsed() < FRESH {
                return found.clone();
            }
        }
    }
    let found = match source {
        Source::Kde => kde::ask(),
        Source::Sway(socket) => sway(socket),
        Source::Hyprland(socket) => hyprland(socket),
        Source::Gnome => gnome::ask(),
    };
    if let Ok(mut held) = cache.lock() {
        held.retain(|(one, _, _)| one != source);
        held.push((source.clone(), Instant::now(), found.clone()));
        if held.len() > 8 {
            held.remove(0);
        }
    }
    found
}

// ---------------------------------------------------------------------------------------------
// sway

/// The socket of the IPC of the sway that the private workspace runs.
pub fn sway_socket_in(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("sway-ipc.")))
}

fn sway_request(socket: &Path, kind: u32, payload: &str) -> Option<serde_json::Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut message = Vec::new();
    message.extend_from_slice(b"i3-ipc");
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

fn sway_collect(node: &serde_json::Value, found: &mut Vec<Window>, front: &mut Option<Window>, floating: bool) {
    let nodes = node["nodes"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let floats = node["floating_nodes"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let is_window = matches!(node["type"].as_str(), Some("con" | "floating_con"))
        && nodes.is_empty()
        && floats.is_empty()
        && (node["app_id"].is_string() || node["window_properties"].is_object());
    if is_window {
        let class = node["window_properties"]["class"].as_str().unwrap_or("");
        let id = node["app_id"].as_str().filter(|s| !s.is_empty()).unwrap_or(class);
        let rect = &node["rect"];
        let window = Window {
            key: node["id"].to_string(),
            app: id.to_string(),
            app_id: id.to_lowercase(),
            title: node["name"].as_str().unwrap_or("").to_string(),
            pid: node["pid"].as_u64().unwrap_or(0) as u32,
            bounds: Some([
                rect["x"].as_f64().unwrap_or(0.0),
                rect["y"].as_f64().unwrap_or(0.0),
                rect["width"].as_f64().unwrap_or(0.0),
                rect["height"].as_f64().unwrap_or(0.0),
            ]),
        };
        if node["focused"] == true && front.is_none() {
            *front = Some(window.clone());
        }
        if node["visible"] != false {
            found.push(window);
        }
        let _ = floating;
        return;
    }
    for child in floats {
        sway_collect(child, found, front, true);
    }
    for child in nodes {
        sway_collect(child, found, front, floating);
    }
}

fn sway(socket: &Path) -> Option<Windows> {
    let tree = sway_request(socket, 4, "")?;
    let (mut found, mut front) = (Vec::new(), None);
    sway_collect(&tree, &mut found, &mut front, false);
    // Floating windows are above the tiled ones, and they are listed first.
    Some(Windows { front, stack: found })
}

// ---------------------------------------------------------------------------------------------
// Hyprland

fn hyprland_request(socket: &Path, command: &str) -> Option<serde_json::Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.write_all(command.as_bytes()).ok()?;
    let mut body = String::new();
    stream.read_to_string(&mut body).ok()?;
    serde_json::from_str(&body).ok()
}

fn hyprland_window(one: &serde_json::Value) -> Window {
    let at = one["at"].as_array().cloned().unwrap_or_default();
    let size = one["size"].as_array().cloned().unwrap_or_default();
    let number = |list: &[serde_json::Value], at: usize| list.get(at).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
    let class = one["class"].as_str().unwrap_or("");
    Window {
        key: one["address"].as_str().unwrap_or("").to_string(),
        app: class.to_string(),
        app_id: class.to_lowercase(),
        title: one["title"].as_str().unwrap_or("").to_string(),
        pid: one["pid"].as_u64().unwrap_or(0) as u32,
        bounds: Some([number(&at, 0), number(&at, 1), number(&size, 0), number(&size, 1)]),
    }
}

fn hyprland(socket: &Path) -> Option<Windows> {
    let clients = hyprland_request(socket, "j/clients")?;
    let monitors = hyprland_request(socket, "j/monitors").unwrap_or(serde_json::Value::Null);
    let shown: Vec<i64> = monitors
        .as_array()
        .map(|list| list.iter().filter_map(|m| m["activeWorkspace"]["id"].as_i64()).collect())
        .unwrap_or_default();
    let mut windows: Vec<(i64, Window)> = clients
        .as_array()?
        .iter()
        .filter(|one| one["mapped"] != false && one["hidden"] != true)
        .filter(|one| shown.is_empty() || one["workspace"]["id"].as_i64().is_some_and(|id| shown.contains(&id)))
        .map(|one| (one["focusHistoryID"].as_i64().unwrap_or(i64::MAX), hyprland_window(one)))
        .collect();
    // The window used most lately is the topmost we can tell.
    windows.sort_by_key(|(order, _)| *order);
    let active = hyprland_request(socket, "j/activewindow");
    let front = active
        .as_ref()
        .filter(|one| one["address"].is_string())
        .map(hyprland_window);
    Some(Windows { front, stack: windows.into_iter().map(|(_, w)| w).collect() })
}

// ---------------------------------------------------------------------------------------------
// KDE Plasma: a script run by KWin tells this program over D-Bus what it sees.

mod kde {
    use super::*;
    use zbus::{self, interface};

    static SINK: Mutex<Option<std::sync::mpsc::Sender<String>>> = Mutex::new(None);
    static LINK: OnceLock<Result<zbus::Connection, String>> = OnceLock::new();
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    struct Receiver;

    #[interface(name = "org.autumn.natter.Windows")]
    impl Receiver {
        fn put(&self, text: String) {
            if let Ok(held) = SINK.lock() {
                if let Some(sink) = held.as_ref() {
                    let _ = sink.send(text);
                }
            }
        }
    }

    fn name() -> String {
        format!("org.autumn.natter.windows.p{}", std::process::id())
    }

    fn link() -> Result<&'static zbus::Connection, String> {
        LINK.get_or_init(|| {
            futures::executor::block_on(async {
                zbus::connection::Builder::session()
                    .map_err(|e| e.to_string())?
                    .name(name())
                    .map_err(|e| e.to_string())?
                    .serve_at("/windows", Receiver)
                    .map_err(|e| e.to_string())?
                    .build()
                    .await
                    .map_err(|e| e.to_string())
            })
        })
        .as_ref()
        .map_err(Clone::clone)
    }

    fn script(serial: u64) -> String {
        format!(
            r#"(function () {{
  function geometry(w) {{ var g = w.frameGeometry; return [g.x, g.y, g.width, g.height]; }}
  function describe(w) {{
    return {{
      key: String(w.internalId !== undefined ? w.internalId : w.windowId),
      caption: String(w.caption || ''),
      resourceClass: String(w.resourceClass || ''),
      resourceName: String(w.resourceName || ''),
      desktopFileName: String(w.desktopFileName || ''),
      pid: Number(w.pid) || 0,
      bounds: geometry(w)
    }};
  }}
  function shown(w) {{
    if (w.minimized || w.desktopWindow || w.dock || w.notification || w.onScreenDisplay || w.popupMenu || w.tooltip) return false;
    var g = w.frameGeometry;
    if (!(g.width > 0 && g.height > 0)) return false;
    try {{
      if (w.desktops && w.desktops.length && !w.onAllDesktops) {{
        var here = workspace.currentDesktop, found = false;
        for (var i = 0; i < w.desktops.length; i++) {{ if (w.desktops[i] === here) found = true; }}
        if (!found) return false;
      }}
    }} catch (e) {{}}
    return true;
  }}
  var all = [];
  try {{ all = workspace.stackingOrder.slice(); }} catch (e) {{
    try {{ all = workspace.clientList(); }} catch (e2) {{ all = []; }}
  }}
  var active = null;
  try {{ active = workspace.activeWindow || workspace.activeClient || null; }} catch (e) {{}}
  var stack = [];
  for (var i = all.length - 1; i >= 0; i--) {{ if (shown(all[i])) stack.push(describe(all[i])); }}
  callDBus("{name}", "/windows", "org.autumn.natter.Windows", "Put",
    JSON.stringify({{ serial: {serial}, active: active ? describe(active) : null, stack: stack }}));
}})();
"#,
            name = name()
        )
    }

    fn window(one: &serde_json::Value) -> Window {
        let class = one["resourceClass"].as_str().unwrap_or("");
        let id = if class.is_empty() { one["resourceName"].as_str().unwrap_or("") } else { class };
        let bounds = one["bounds"].as_array().map(|b| {
            let n = |at: usize| b.get(at).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            [n(0), n(1), n(2), n(3)]
        });
        // The desktop file names the app best: "app.autumn.natter" for this program.
        let desktop = one["desktopFileName"].as_str().unwrap_or("");
        Window {
            key: one["key"].as_str().unwrap_or("").to_string(),
            app: id.to_string(),
            app_id: if desktop.is_empty() { id.to_lowercase() } else { desktop.to_lowercase() },
            title: one["caption"].as_str().unwrap_or("").to_string(),
            pid: one["pid"].as_u64().unwrap_or(0) as u32,
            bounds,
        }
    }

    async fn run(connection: &zbus::Connection, serial: u64) -> Result<(), String> {
        let folder = std::env::temp_dir();
        let path = folder.join(format!("autumn-kwin-windows-{}-{serial}.js", std::process::id()));
        std::fs::write(&path, script(serial)).map_err(|e| e.to_string())?;
        let plugin = format!("autumn-natter-windows-{}-{serial}", std::process::id());
        let scripting = zbus::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")
            .await
            .map_err(|e| e.to_string())?;
        let loaded: Result<i32, String> = scripting
            .call("loadScript", &(path.to_string_lossy().to_string(), plugin.clone()))
            .await
            .map_err(|e| e.to_string());
        let outcome = async {
            let id = loaded?;
            let mut last = String::from("KWin did not run the script.");
            for object in [format!("/Scripting/Script{id}"), format!("/{id}")] {
                let proxy = zbus::Proxy::new(connection, "org.kde.KWin", object, "org.kde.kwin.Script")
                    .await
                    .map_err(|e| e.to_string())?;
                match proxy.call::<_, _, ()>("run", &()).await {
                    Ok(()) => return Ok(()),
                    Err(error) => last = error.to_string(),
                }
            }
            Err(last)
        }
        .await;
        let _ = scripting.call::<_, _, bool>("unloadScript", &(plugin,)).await;
        let _ = std::fs::remove_file(&path);
        outcome
    }

    pub fn ask() -> Option<Windows> {
        let connection = link().ok()?;
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (send, receive) = std::sync::mpsc::channel();
        *SINK.lock().ok()? = Some(send);
        let started = futures::executor::block_on(run(connection, serial));
        let answer = if started.is_ok() {
            // The script runs in KWin; its answer comes in on the object this program serves.
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match receive.recv_timeout(left) {
                    Ok(text) => {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            if value["serial"].as_u64() == Some(serial) {
                                break Some(value);
                            }
                        }
                    }
                    Err(_) => break None,
                }
            }
        } else {
            None
        };
        if let Ok(mut held) = SINK.lock() {
            *held = None;
        }
        let value = answer?;
        let stack = value["stack"].as_array()?.iter().map(window).collect();
        let front = value["active"].is_object().then(|| window(&value["active"]));
        Some(Windows { front, stack })
    }
}

// ---------------------------------------------------------------------------------------------
// GNOME: the shell's own introspection, when it lets this program read it.

mod gnome {
    use super::*;
    use zbus::{self, zvariant::OwnedValue};
    use std::collections::HashMap;

    pub fn ask() -> Option<Windows> {
        futures::executor::block_on(async {
            let connection = zbus::Connection::session().await.ok()?;
            let proxy = zbus::Proxy::new(
                &connection,
                "org.gnome.Shell.Introspect",
                "/org/gnome/Shell/Introspect",
                "org.gnome.Shell.Introspect",
            )
            .await
            .ok()?;
            let listed: HashMap<u64, HashMap<String, OwnedValue>> = proxy.call("GetWindows", &()).await.ok()?;
            let text = |map: &HashMap<String, OwnedValue>, key: &str| -> String {
                map.get(key)
                    .and_then(|v| <String>::try_from(v.try_clone().ok()?).ok())
                    .unwrap_or_default()
            };
            let flag = |map: &HashMap<String, OwnedValue>, key: &str| -> bool {
                map.get(key).and_then(|v| bool::try_from(v.try_clone().ok()?).ok()).unwrap_or(false)
            };
            let number = |map: &HashMap<String, OwnedValue>, key: &str| -> f64 {
                map.get(key)
                    .and_then(|v| {
                        let v = v.try_clone().ok()?;
                        i32::try_from(v.try_clone().ok()?).map(f64::from).ok().or_else(|| u32::try_from(v).map(f64::from).ok())
                    })
                    .unwrap_or(0.0)
            };
            let (mut front, mut stack) = (None, Vec::new());
            for (key, one) in &listed {
                if flag(one, "is-hidden") {
                    continue;
                }
                let app = text(one, "app-id");
                let class = text(one, "wm-class");
                let name = if app.is_empty() { class } else { app };
                let window = Window {
                    key: key.to_string(),
                    app: name.trim_end_matches(".desktop").to_string(),
                    app_id: name.trim_end_matches(".desktop").to_lowercase(),
                    title: text(one, "title"),
                    pid: 0,
                    bounds: Some([number(one, "x"), number(one, "y"), number(one, "width"), number(one, "height")]),
                };
                if flag(one, "has-focus") {
                    front = Some(window.clone());
                }
                stack.push(window);
            }
            Some(Windows { front, stack })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sway_tree_gives_the_focused_window_and_the_shown_ones() {
        let tree = serde_json::json!({
            "type": "root", "nodes": [{"type": "output", "nodes": [{"type": "workspace", "nodes": [
                {"id": 3, "type": "con", "app_id": "foot", "name": "term", "pid": 7, "focused": false, "visible": true,
                 "rect": {"x": 0, "y": 0, "width": 640, "height": 800}, "nodes": [], "floating_nodes": []},
                {"id": 4, "type": "con", "app_id": "gimp", "name": "pic", "pid": 8, "focused": true, "visible": true,
                 "rect": {"x": 640, "y": 0, "width": 640, "height": 800}, "nodes": [], "floating_nodes": []},
                {"id": 5, "type": "con", "app_id": "hidden", "name": "gone", "pid": 9, "focused": false, "visible": false,
                 "rect": {"x": 0, "y": 0, "width": 10, "height": 10}, "nodes": [], "floating_nodes": []}
            ], "floating_nodes": []}], "floating_nodes": []}], "floating_nodes": []
        });
        let (mut found, mut front) = (Vec::new(), None);
        sway_collect(&tree, &mut found, &mut front, false);
        assert_eq!(found.len(), 2);
        assert_eq!(front.unwrap().app, "gimp");
        assert_eq!(found[1].bounds, Some([640.0, 0.0, 640.0, 800.0]));
    }

    /// Needs the KDE session this runs in.
    #[test]
    #[ignore = "asks the KWin of the running session"]
    fn kwin_tells_which_window_is_in_front() {
        let found = windows(&Source::Kde).expect("KWin answered");
        assert!(!found.stack.is_empty(), "{found:?}");
        eprintln!("front: {:?}", found.front);
        for window in &found.stack {
            eprintln!("{} | {} | {:?}", window.app, window.title, window.bounds);
        }
    }
}

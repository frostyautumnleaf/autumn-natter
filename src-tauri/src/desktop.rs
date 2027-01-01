// The desktop window of Autumn Natter.
//
// Tauri opens one window and shows the page under frontend/, drawn by the web view that the
// operating system already has. The engine runs on the Rust side, behind the calls in
// commands.rs. The page requests the state with a short poll, so the window and the browser
// page of the remote mode read the same engine and show the same.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use autumn_natter_core::computer;
use autumn_natter_core::config::Config;
use autumn_natter_core::engine::Engine;
use autumn_natter_core::util;
use tauri::{Manager, RunEvent};

use crate::commands;

// Open the window and run the event loop until the window is closed.
pub fn run(cfg: Config) -> Result<(), String> {
    // Tame the web view before GTK opens a window. See the notes below.
    calm_the_web_view_on_wayland();
    show_in_the_desktop();

    // The engine is the same one the remote mode drives. It is started before the window, so
    // the first draw already has the models and the chats.
    let engine = Engine::start(cfg);
    engine.keep_llama_current();

    let local_commands: Box<tauri::ipc::InvokeHandler<tauri::Wry>> = Box::new(
        tauri::generate_handler![
            commands::get_state,
            commands::get_browser_page,
            commands::browser_window_sync,
            commands::browser_window_action,
            commands::action,
            commands::get_attachment,
            commands::get_plan,
            commands::get_gift,
            commands::get_gift_zip,
            commands::save_gift,
            commands::workspace_save,
            commands::save_gift_zip,
            commands::save_mockup,
            commands::get_displayed,
            commands::workspace,
            commands::workspace_editors,
            commands::workspace_open,
            commands::open_link,
            commands::get_config,
            commands::get_engines,
            commands::save_config,
            commands::list_repositories,
            commands::get_prompts,
            commands::get_model_settings,
            commands::save_model_settings,
            commands::preview_command,
            commands::get_mcp,
            commands::get_embed_state,
            commands::get_sources,
            commands::get_logs,
            commands::get_log,
            commands::take_files,
            commands::clipboard_take
        ],
    );
    let app = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(move |invoke| {
            // The remote window serves a page from another computer. Its page must use that
            // program's HTTP API, and must never invoke commands against this computer's engine.
            if invoke.message.webview().label() != "main" {
                invoke
                    .resolver
                    .reject("Desktop commands are unavailable in the remote window");
                true
            } else {
                local_commands(invoke)
            }
        })
        // The window is in the settings file, but it is built here, and the file records it
        // with "create": false. Two items the file cannot hold go with it. The leave below is
        // the leave to read the clipboard of the computer, which the web view of the system
        // keeps from the page until it is requested. And on this system the window watches a
        // file let go over it itself, in watch_the_drop below, for the web view of the system
        // never brings such a drop down to the page.
        .setup(|app| {
            let windows = app.config().app.windows.clone();
            let Some(shape) = windows.first() else {
                return Err("No window in the settings of the program".into());
            };
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), shape)?
                .enable_clipboard_access()
                .build()?;
            #[cfg(target_os = "linux")]
            commands::install_browser_overlay(&window)?;
            watch_the_drop(&window);
            forget_cached_files(&window);
            Ok(())
        })
        .build(tauri::tauri_build_context!())
        .map_err(|problem| format!("The window could not be opened: {}", problem))?;

    // Ctrl-C, SIGTERM and the closing of the terminal close the program the way its window does.
    util::watch_for_end();
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        while !util::end_asked() {
            std::thread::sleep(Duration::from_millis(250));
        }
        handle.exit(0);
    });

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } if !CLOSED.load(Ordering::SeqCst) => {
            api.prevent_exit();
            close(app_handle);
        }
        // An end that could not be put off waits here instead.
        RunEvent::Exit => {
            shut_the_engine(app_handle);
            // Nothing comes after this but the end, which Windows sometimes never reaches.
            if computer::sticks() {
                app_handle.cleanup_before_exit();
                computer::leave(0);
            }
        }
        _ => {}
    });
    Ok(())
}

// Set once the engine is shut, which is when the program may end.
static CLOSED: AtomicBool = AtomicBool::new(false);

// The window is going away, so the model must leave the memory with it. A llama-server left behind
// would hold the model in the computer. Writing the conversations out may take seconds, so the
// windows go first and the engine is shut on a thread of its own: no window stands there frozen.
fn close(app: &tauri::AppHandle) {
    static BEGUN: AtomicBool = AtomicBool::new(false);
    if BEGUN.swap(true, Ordering::SeqCst) {
        return;
    }
    for window in app.windows().values() {
        let _ = window.hide();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        shut_the_engine(&app);
        CLOSED.store(true, Ordering::SeqCst);
        app.exit(0);
    });
}

fn shut_the_engine(app: &tauri::AppHandle) {
    if let Some(engine) = app.try_state::<Engine>() {
        engine.shutdown();
    }
}

// WebKitGTK draws the page with the GPU and shares the buffers with the compositor. With the
// NVIDIA driver, explicit sync makes some Wayland compositors close that connection, and GDK ends
// the run with "Error 71 (Protocol error) dispatching to Wayland display". Turning explicit sync
// off cures it and the GPU goes on drawing.
//
// The DMABUF renderer and accelerated compositing are left on. Turning them off also cures the
// error, but then all of the page is drawn on the processor, and the window crawls where the same
// page in a browser does not. A user whose compositor still refuses can start the program with
// WEBKIT_DISABLE_DMABUF_RENDERER=1. Nothing is changed when the user already chose a value, and
// X11 is skipped.
#[cfg(target_os = "linux")]
fn calm_the_web_view_on_wayland() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        || !std::path::Path::new("/proc/driver/nvidia/version").exists()
    {
        return;
    }
    if std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() {
        // SAFETY: the call runs before any thread starts and before GTK reads the environment,
        // so no other code checks this key.
        unsafe {
            std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
        }
    }
}

// The web view of the other systems does not have this problem.
#[cfg(not(target_os = "linux"))]
fn calm_the_web_view_on_wayland() {}

// The page is inside the program, so an earlier build has nothing to give a later one. What the
// web view cached is forgotten as the window opens all the same, so that no style or script of
// an earlier build can be drawn. Only the cache goes: settings and cookies stay.
#[cfg(target_os = "linux")]
fn forget_cached_files(window: &tauri::WebviewWindow) {
    use webkit2gtk::{WebContextExt, WebViewExt};
    let asked = window.with_webview(|place| {
        if let Some(context) = place.inner().context() {
            context.clear_cache();
        }
    });
    if let Err(problem) = asked {
        eprintln!("autumn-natter: the cache of the web view was not cleared: {problem}");
    }
}

#[cfg(not(target_os = "linux"))]
fn forget_cached_files(_window: &tauri::WebviewWindow) {}

// Give the desktop the entry it takes the icon of the taskbar and the menus from. A desktop
// that cannot be written to costs the icon and nothing else.
#[cfg(target_os = "linux")]
fn show_in_the_desktop() {
    use autumn_natter_core::launcher;
    let (Some(data), Ok(program)) = (launcher::data_home(), std::env::current_exe()) else {
        return;
    };
    if let Err(problem) = launcher::install(&data, &program) {
        eprintln!("autumn-natter: the entry for the taskbar was not written: {problem}");
    }
}

#[cfg(not(target_os = "linux"))]
fn show_in_the_desktop() {}

// ---------------------------------------------------------------- a file let go
//
// The settings file reports "dragDropEnabled": false, which keeps Tauri and its web view
// wrapper out of the way of a drop. On the macOS and Windows builds that is enough, for their
// web views bring the drop down to the page and the page takes the files itself. On this system
// it is not enough in either direction: WebKitGTK does not bring a file let go down to the page
// at all (the web view keeps the list of the types of a drop to a handful of types of text, and
// a file is none of them: bugs.webkit.org/show_bug.cgi?id=265857), and the watcher that Tauri
// has of its own for a drop reports one only when the file is let go after the drag has removed
// away and before the loop of the window rests again, which under Wayland it is not
// (tauri-apps/wry#1256). So the window watches the drop itself, on the very widget the web view
// watches it on, and reports the page of it.
//
// The page is informed three items, and nothing of the file itself: that a drag is above the
// window (for the box to record it), that the drag has removed away, and that a file was let go
// with the places of the files. The files are then read by take_files in commands.rs, which is
// the same user the clipboard of the computer uses.

// Word to the page of the window: "over", "away", or "down" with the places of the files that
// were let go.
#[cfg(target_os = "linux")]
fn tell(handle: &tauri::AppHandle, kind: &str, paths: &[String]) {
    use tauri::Emitter;
    let _ = handle.emit(
        "window-drop",
        serde_json::json!({ "kind": kind, "paths": paths }),
    );
}

// What the window knows about the drag that is above it now.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct Drag {
    // The places of the files of this drag, as soon as they are known. The web view asks the
    // drag for its data while it is still moving, so they often is here before anything is let
    // go.
    paths: Vec<String>,
    // True when a file was let go and its places were not known yet. They are of use the moment
    // they come.
    asked: bool,
    // True while a drag is above the window.
    over: bool,
}

// What the window knows about the drag, checked by the handler that needs it. The lock is never
// kept across two of the handlers, and a handler that fell over in the middle of it leaves
// nothing behind that the next one could not make sense of.
#[cfg(target_os = "linux")]
fn watching(
    drag: &std::sync::Arc<std::sync::Mutex<Drag>>,
) -> std::sync::MutexGuard<'_, Drag> {
    drag.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// The window watches a file let go over it. Every handler here only listens: none of them
// reports it handled the drop, so the web view is left to its own work with the drag, and the
// page keeps its text and its markers.
#[cfg(target_os = "linux")]
fn watch_the_drop(window: &tauri::WebviewWindow) {
    use gtk::prelude::*;

    let handle = window.app_handle().clone();
    let drag: std::sync::Arc<std::sync::Mutex<Drag>> = std::sync::Arc::default();

    // The closure runs on the thread of the window, which is the thread GTK is the work of, and
    // that is where its signals may be listened to.
    let listened = window.with_webview(move |place| {
        let webview = place.inner();

        // The places of the files, from the moment the drag gives them up.
        {
            let drag = drag.clone();
            let handle = handle.clone();
            webview.connect_drag_data_received(
                move |_view, _context, _x, _y, held, _info, _time| {
                    // A drag carries many types of itself. Only the list of places is of
                    // interest here, and nothing else answers with any places at all.
                    let made = place_paths(held);
                    if made.is_empty() {
                        return;
                    }
                    let taken = {
                        let mut now = watching(&drag);
                        now.paths = made;
                        if now.asked {
                            now.asked = false;
                            Some(std::mem::take(&mut now.paths))
                        } else {
                            None
                        }
                    };
                    if let Some(files) = taken {
                        tell(&handle, "down", &files);
                    }
                },
            );
        }

        // The file is let go. The places are either already here, or they come of their own in
        // a moment.
        {
            let drag = drag.clone();
            let handle = handle.clone();
            webview.connect_drag_drop(move |_view, _context, _x, _y, _time| {
                let taken = {
                    let mut now = watching(&drag);
                    now.over = false;
                    if now.paths.is_empty() {
                        now.asked = true;
                        None
                    } else {
                        Some(std::mem::take(&mut now.paths))
                    }
                };
                tell(&handle, "away", &[]);
                if let Some(files) = taken {
                    tell(&handle, "down", &files);
                    return false;
                }
                // Should the drag give nothing up after all, the window forgets it asked,
                // rather than answer a later drag with this one.
                let later = drag.clone();
                gtk::glib::timeout_add_local_once(
                    std::time::Duration::from_millis(700),
                    move || {
                        let mut now = watching(&later);
                        if now.asked {
                            now.asked = false;
                            now.paths.clear();
                        }
                    },
                );
                false
            });
        }

        // A drag is above the window, which the chat composer records it.
        {
            let drag = drag.clone();
            let handle = handle.clone();
            webview.connect_drag_motion(move |_view, _context, _x, _y, _time| {
                let came = {
                    let mut now = watching(&drag);
                    if now.over {
                        false
                    } else {
                        now.over = true;
                        true
                    }
                };
                if came {
                    tell(&handle, "over", &[]);
                }
                false
            });
        }

        // The drag has removed away. The places are kept until the run of the loop is through,
        // for under Wayland a file is let go after the drag has removed away, and the places of
        // that file are the places of this drag.
        {
            let drag = drag.clone();
            let handle = handle.clone();
            webview.connect_drag_leave(move |_view, _context, _time| {
                let gone = {
                    let mut now = watching(&drag);
                    if now.over {
                        now.over = false;
                        true
                    } else {
                        false
                    }
                };
                if gone {
                    tell(&handle, "away", &[]);
                }
                let later = drag.clone();
                gtk::glib::idle_add_local_once(move || {
                    let mut now = watching(&later);
                    if !now.asked {
                        now.paths.clear();
                    }
                });
            });
        }
    });
    if let Err(problem) = listened {
        // Nothing was listened to, so the window takes no file by drag. The page is none the
        // wiser, and reports nothing of it.
        eprintln!("autumn-natter: the window could not watch a file let go: {problem}");
    }
}

// The places of the files a drag carries, from the data of the drag. A drag of text, or of an
// image with no place behind it, gives no places.
#[cfg(target_os = "linux")]
fn place_paths(held: &gtk::SelectionData) -> Vec<String> {
    held.uris()
        .iter()
        .filter_map(|uri| crate::commands::uri_to_place(uri.as_str()))
        .collect()
}

// The other systems bring a file let go down to the page, which takes it there.
#[cfg(not(target_os = "linux"))]
fn watch_the_drop(_window: &tauri::WebviewWindow) {}

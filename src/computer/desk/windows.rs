//! Screens and windows of Windows. It counts in real pixels; everything here leaves in the
//! desktop's units (see `geometry::arranged`).

use super::super::element::{Kind, Window};
use super::super::geometry::{arranged, Layout, Rect, Screen};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// While this is held, the thread is told real pixels, whatever the scaling of the program is.
pub struct Aware(DPI_AWARENESS_CONTEXT);

impl Aware {
    pub fn on() -> Aware {
        Aware(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for Aware {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

pub fn rect(r: &RECT) -> Rect {
    Rect::new(f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top))
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|c| *c == 0).unwrap_or(wide.len())])
}

// ---- screens --------------------------------------------------------------------------------------

unsafe extern "system" fn monitor(at: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
    let found = &mut *(to.0 as *mut Vec<(String, Rect, f64, bool)>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(at, std::ptr::addr_of_mut!(info).cast::<MONITORINFO>()).as_bool() {
        let (mut x, mut y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(at, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let name = text(&info.szDevice).trim_start_matches(r"\\.\").to_string();
        found.push((name, rect(&info.monitorInfo.rcMonitor), f64::from(x.max(48)) / 96.0, info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0));
    }
    BOOL(1)
}

/// How the screens stand now.
pub fn layout() -> Layout {
    let _aware = Aware::on();
    let mut found: Vec<(String, Rect, f64, bool)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor), LPARAM(std::ptr::addr_of_mut!(found) as isize));
    }
    Layout(arranged(found))
}

pub fn screens() -> Result<Vec<Screen>, String> {
    let screens: Vec<Screen> = layout().0.into_iter().map(|p| p.screen).collect();
    if screens.is_empty() {
        return Err(String::from("Windows shows no screen to this program; is the session locked?"));
    }
    Ok(screens)
}

pub fn cursor() -> Option<(i32, i32)> {
    let _aware = Aware::on();
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x, at.y))
}

/// Where the user's pointer is, in the desktop's units.
pub fn pointer() -> Option<(f64, f64)> {
    let (x, y) = cursor()?;
    let at = layout().units(&Rect::new(f64::from(x), f64::from(y), 1.0, 1.0));
    Some((at.x, at.y))
}

// ---- windows --------------------------------------------------------------------------------------

unsafe extern "system" fn visit(window: HWND, to: LPARAM) -> BOOL {
    (*(to.0 as *mut Vec<HWND>)).push(window);
    BOOL(1)
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 128];
    let long = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..long])
}

fn title_of(window: HWND) -> String {
    let mut name = [0u16; 512];
    let long = unsafe { GetWindowTextW(window, &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..long])
}

pub fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// A sleeping Store program, or a window on another virtual desktop: "visible", but not shown.
fn cloaked(window: HWND) -> bool {
    let mut value = 0u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, std::ptr::addr_of_mut!(value).cast(), 4) }.is_ok() && value != 0
}

/// Without the edges nobody sees, by which a window is made larger.
fn frame_of(window: HWND) -> Rect {
    let mut r = RECT::default();
    let seen = unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, std::ptr::addr_of_mut!(r).cast(), std::mem::size_of::<RECT>() as u32) };
    if seen.is_err() || r.right <= r.left {
        let _ = unsafe { GetWindowRect(window, &mut r) };
    }
    rect(&r)
}

/// The path of a program's file.
fn file_of(pid: u32) -> Option<Vec<u16>> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = vec![0u16; 2048];
        let mut long = path.len() as u32;
        let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut long);
        let _ = CloseHandle(process);
        done.ok()?;
        path.truncate(long as usize);
        path.push(0);
        Some(path)
    }
}

/// What a program calls itself in its file: "Notepad", "Google Chrome".
fn description(path: &[u16]) -> Option<String> {
    unsafe {
        let file = PCWSTR(path.as_ptr());
        let size = GetFileVersionInfoSizeW(file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()).ok()?;
        let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (mut at, mut long) = (std::ptr::null_mut(), 0u32);
        let list = wide(r"\VarFileInfo\Translation");
        if !VerQueryValueW(data.as_ptr().cast(), PCWSTR(list.as_ptr()), &mut at, &mut long).as_bool() || long < 4 {
            return None;
        }
        let (language, page) = (*at.cast::<u16>(), *at.cast::<u16>().add(1));
        let asked = wide(&format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"));
        if !VerQueryValueW(data.as_ptr().cast(), PCWSTR(asked.as_ptr()), &mut at, &mut long).as_bool() || long < 2 {
            return None;
        }
        Some(text(std::slice::from_raw_parts(at.cast::<u16>(), long as usize)).trim().to_string()).filter(|n| !n.is_empty() && n.chars().count() < 60)
    }
}

/// (its name for people, the name of its file)
fn program(pid: u32) -> (String, String) {
    static KNOWN: Mutex<Option<HashMap<u32, (String, String)>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    if known.len() > 400 {
        known.clear();
    }
    known
        .entry(pid)
        .or_insert_with(|| {
            let Some(path) = file_of(pid) else { return Default::default() };
            let file = text(&path).rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
            let stem = file.strip_suffix(".exe").unwrap_or(&file).to_string();
            (description(&path).unwrap_or(stem), file)
        })
        .clone()
}

/// A Store program lives in a frame that belongs to Windows; its own window lies in it.
fn inner_pid(frame: HWND, pid: u32) -> u32 {
    unsafe extern "system" fn child(window: HWND, to: LPARAM) -> BOOL {
        let found = &mut *(to.0 as *mut (u32, u32));
        let pid = pid_of(window);
        if pid != found.0 && class_of(window) == "Windows.UI.Core.CoreWindow" {
            found.1 = pid;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = (pid, 0);
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(child), LPARAM(std::ptr::addr_of_mut!(found) as isize));
    }
    if found.1 == 0 { pid } else { found.1 }
}

fn kind_of(class: &str, title: &str, style: u32, more: u32, app: &str) -> Option<Kind> {
    Some(match class {
        "Progman" | "WorkerW" => Kind::Back,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => Kind::Panel,
        "#32768" | "ComboLBox" | "Xaml_WindowedPopupClass" | "Auto-Suggest Dropdown" | "MozillaDropShadowWindowClass" | "MozillaMenuWindowClass" => Kind::Popup,
        "tooltips_class32" => Kind::Popup,
        "#32770" => Kind::Dialog,
        // Parts of the shell that are there, but show nothing.
        "Windows.UI.Composition.DesktopWindowContentBridge" | "EdgeUiInputTopWndClass" | "ApplicationManager_ImmersiveShellWindow" | "Internet Explorer_Hidden" | "IME" | "MSCTFIME UI" => return None,
        "Windows.UI.Core.CoreWindow" if app.eq_ignore_ascii_case("shellexperiencehost.exe") => Kind::Notice,
        _ => {
            let bare = style & WS_CAPTION.0 != WS_CAPTION.0 && style & WS_THICKFRAME.0 == 0;
            if more & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 && bare {
                Kind::Popup
            } else if title.is_empty() && !bare && more & WS_EX_APPWINDOW.0 == 0 {
                return None;
            } else {
                Kind::Normal
            }
        }
    })
}

fn describe(window: HWND, front: HWND, layout: &Layout) -> Option<Window> {
    unsafe {
        if !IsWindowVisible(window).as_bool() || cloaked(window) {
            return None;
        }
        let (style, more) = (GetWindowLongW(window, GWL_STYLE) as u32, GetWindowLongW(window, GWL_EXSTYLE) as u32);
        // Pictures that every click goes through, such as our own pointer.
        let glass = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        if more & glass == glass {
            return None;
        }
        let (class, title) = (class_of(window), title_of(window));
        if class == super::super::overlay::windows::CLASS {
            return None;
        }
        let outer = pid_of(window);
        let pid = if class == "ApplicationFrameWindow" { inner_pid(window, outer) } else { outer };
        let (app, app_id) = program(pid);
        let kind = kind_of(&class, &title, style, more, &app_id)?;
        let minimized = IsIconic(window).as_bool();
        let real = frame_of(window);
        if !minimized && (real.w < 4.0 || real.h < 4.0) {
            return None;
        }
        let frame = if minimized { Rect::default() } else { layout.units(&real) };
        Some(Window { key: (window.0 as usize).to_string(), app, app_id, title, pid, frame, inside: frame, kind, front: window == front, minimized, ..Window::default() })
    }
}

/// All windows, the front one first.
pub fn windows() -> Vec<Window> {
    let _aware = Aware::on();
    let mut all: Vec<HWND> = Vec::new();
    // They come from the top to the bottom.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(std::ptr::addr_of_mut!(all) as isize));
    }
    let (front, layout) = (unsafe { GetForegroundWindow() }, layout());
    let mut found: Vec<Window> = all.into_iter().filter_map(|w| describe(w, front, &layout)).collect();
    found.sort_by_key(|w| w.minimized);
    found
}

pub fn handle(window: &Window) -> Option<HWND> {
    window.key.parse::<usize>().ok().map(|n| HWND(n as *mut std::ffi::c_void))
}

/// Brings a window to the front. Windows lets only a program do so that just had the user's input,
/// or shares the input of the one in front.
pub fn raise(window: &Window) -> bool {
    let Some(at) = handle(window) else { return false };
    unsafe {
        if IsIconic(at).as_bool() {
            let _ = ShowWindow(at, SW_RESTORE);
        }
        let there = || GetForegroundWindow() == at;
        let _ = SetForegroundWindow(at);
        if there() {
            return true;
        }
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
        let joined = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = BringWindowToTop(at);
        let _ = SetForegroundWindow(at);
        if joined {
            let _ = AttachThreadInput(me, other, false);
        }
        if there() {
            return true;
        }
        super::super::hands::windows::nudge();
        let _ = SetForegroundWindow(at);
        std::thread::sleep(std::time::Duration::from_millis(60));
        there()
    }
}

/// The version Windows really has, and the number of its build: 10 and 22000 or more is Windows 11.
pub fn version() -> (u32, u32) {
    static KNOWN: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| {
        let mut info = windows::Win32::System::SystemInformation::OSVERSIONINFOW { dwOSVersionInfoSize: std::mem::size_of::<windows::Win32::System::SystemInformation::OSVERSIONINFOW>() as u32, ..Default::default() };
        let _ = unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut info) };
        (info.dwMajorVersion, info.dwBuildNumber)
    })
}

/// From this version on, windows can keep themselves out of pictures of the screen.
pub fn can_leave_out() -> bool {
    version() >= (10, 19041)
}

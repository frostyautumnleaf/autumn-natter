//! Which windows there are and which is in front, on the desktops that tell it: Windows and macOS
//! here, and Wayland desktops in `wayland_windows`.

/// One window, as the desktop describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub key: String,
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub pid: u32,
    pub bounds: Option<[f64; 4]>,
}

/// The window in front, and the windows that are shown, topmost first.
#[derive(Clone, Debug, Default)]
pub struct Windows {
    pub front: Option<Window>,
    pub stack: Vec<Window>,
}

/// The windows of this computer, on the platforms that can list them.
pub fn snapshot() -> Option<Windows> {
    #[cfg(windows)]
    {
        return windows::snapshot();
    }
    #[cfg(target_os = "macos")]
    {
        return macos::snapshot();
    }
    #[allow(unreachable_code)]
    None
}

/// The window a click at this point lands on.
#[cfg(windows)]
pub fn window_at(x: f64, y: f64) -> Option<Window> {
    windows::at(x, y)
}

#[cfg(windows)]
mod windows {
    use super::{Window, Windows};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, WindowFromPoint, GA_ROOT, GWL_EXSTYLE,
        WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    /// Positions in pixels of the screen, whatever the program's own scaling is.
    struct Aware(*mut std::ffi::c_void);

    impl Aware {
        fn on() -> Aware {
            Aware(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
        }
    }

    impl Drop for Aware {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { SetThreadDpiAwarenessContext(self.0) };
            }
        }
    }

    fn describe(hwnd: HWND) -> Window {
        unsafe {
            let mut title = [0u16; 512];
            let length = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
            let mut rect: RECT = std::mem::zeroed();
            let has_rect = GetWindowRect(hwnd, &mut rect) != 0;
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let mut exe = String::new();
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                let mut path = [0u16; 1024];
                let mut size = path.len() as u32;
                if QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut size) != 0 {
                    let full = String::from_utf16_lossy(&path[..size as usize]);
                    exe = full.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                }
                CloseHandle(handle);
            }
            let stem = exe.rsplit_once('.').map_or(exe.clone(), |(stem, _)| stem.to_string());
            Window {
                key: (hwnd as usize).to_string(),
                app: stem,
                app_id: exe.to_lowercase(),
                title: String::from_utf16_lossy(&title[..length]),
                pid,
                bounds: has_rect.then(|| {
                    [
                        f64::from(rect.left),
                        f64::from(rect.top),
                        f64::from(rect.right - rect.left),
                        f64::from(rect.bottom - rect.top),
                    ]
                }),
            }
        }
    }

    /// A suspended Store app or one on another virtual desktop is "visible" but not shown.
    fn cloaked(hwnd: HWND) -> bool {
        let mut value = 0u32;
        let found = unsafe {
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&mut value as *mut u32).cast(), 4)
        };
        found == 0 && value != 0
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        let found = &mut *(data as *mut Vec<Window>);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || cloaked(hwnd) {
            return 1;
        }
        // Clicks pass through a layered window only when it is also transparent.
        let click_through = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as u32;
        if (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & click_through) == click_through {
            return 1;
        }
        let window = describe(hwnd);
        if window.bounds.is_some() {
            found.push(window);
        }
        1
    }

    pub fn snapshot() -> Option<Windows> {
        let _aware = Aware::on();
        let mut stack: Vec<Window> = Vec::new();
        // Top-level windows come in z-order, topmost first.
        let listed = unsafe { EnumWindows(Some(visit), (&mut stack as *mut Vec<Window>) as LPARAM) };
        if listed == 0 {
            return None;
        }
        let hwnd = unsafe { GetForegroundWindow() };
        let front = (!hwnd.is_null()).then(|| describe(hwnd));
        Some(Windows { front, stack })
    }

    pub fn at(x: f64, y: f64) -> Option<Window> {
        let _aware = Aware::on();
        let hwnd = unsafe { WindowFromPoint(POINT { x: x.round() as i32, y: y.round() as i32 }) };
        if hwnd.is_null() {
            return None;
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        (!root.is_null()).then(|| describe(root))
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{Window, Windows};
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
        kCGWindowListOptionOnScreenOnly, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
    };

    /// The Dock's level: from there up, system windows can span the screen.
    const DOCK_LEVEL: i64 = 20;

    fn text(info: &CFDictionary<CFString, CFType>, key: core_foundation::string::CFStringRef) -> String {
        let key = unsafe { CFString::wrap_under_get_rule(key) };
        info.find(&key)
            .and_then(|value| value.downcast::<CFString>())
            .map(|value| value.to_string())
            .unwrap_or_default()
    }

    fn number(info: &CFDictionary<CFString, CFType>, key: core_foundation::string::CFStringRef) -> i64 {
        let key = unsafe { CFString::wrap_under_get_rule(key) };
        info.find(&key)
            .and_then(|value| value.downcast::<CFNumber>())
            .and_then(|value| value.to_i64())
            .unwrap_or(0)
    }

    fn bounds(info: &CFDictionary<CFString, CFType>) -> Option<[f64; 4]> {
        let key = unsafe { CFString::wrap_under_get_rule(kCGWindowBounds) };
        let found = info.find(&key)?;
        let rect = found.downcast::<CFDictionary>()?;
        let rect: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(rect.as_concrete_TypeRef()) };
        let side = |name: &str| -> Option<f64> {
            rect.find(&CFString::new(name))?.downcast::<CFNumber>()?.to_f64()
        };
        Some([side("X")?, side("Y")?, side("Width")?, side("Height")?])
    }

    /// On-screen windows, topmost first, as (layer, window).
    fn listed() -> Vec<(i64, Window)> {
        let Some(array) = copy_window_info(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
        else {
            return Vec::new();
        };
        array
            .iter()
            .map(|item| {
                let info: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(*item as _) };
                (
                    number(&info, unsafe { kCGWindowLayer }),
                    Window {
                        key: number(&info, unsafe { kCGWindowNumber }).to_string(),
                        app: text(&info, unsafe { kCGWindowOwnerName }),
                        app_id: String::new(),
                        // Empty without the Screen Recording grant.
                        title: text(&info, unsafe { kCGWindowName }),
                        pid: number(&info, unsafe { kCGWindowOwnerPID }).max(0) as u32,
                        bounds: bounds(&info),
                    },
                )
            })
            .collect()
    }

    pub fn snapshot() -> Option<Windows> {
        let all = listed();
        // The window in front is the topmost ordinary one: its app is the one in front.
        let front = all.iter().find(|(layer, _)| *layer == 0).map(|(_, window)| window.clone());
        let stack = all
            .into_iter()
            .filter(|(layer, window)| (0..DOCK_LEVEL).contains(layer) && window.bounds.is_some())
            .map(|(_, window)| window)
            .collect();
        Some(Windows { front, stack })
    }
}

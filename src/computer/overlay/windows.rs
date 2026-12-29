//! The pictures over the desktop of Windows. Every picture is a window of its own that is never
//! in front, lets every click through and is left out of pictures of the screen. What can be
//! pressed (the stop button) lies on a second window that is as good as invisible.

use super::super::desk::windows::{can_leave_out, layout, Aware};
use super::super::desk::OVERLAY;
use super::super::geometry::{Layout, Rect};
use super::{bgra, Overlay, Sheet};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "AutumnNatterPointer";
const CLASS_W: PCWSTR = w!("AutumnNatterPointer");
/// New windows of others that also want to be on top may lie over ours.
const AGAIN: Duration = Duration::from_millis(700);

thread_local! {
    static PRESSED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN | WM_POINTERDOWN => {
            PRESSED.with(|p| p.borrow_mut().push(window.0 as isize));
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, w, l),
    }
}

struct Leaf {
    window: HWND,
    layer: u8,
    at: (i32, i32, i32, i32),
    /// The window that takes the clicks, and where it lies in the picture.
    pad: Option<(HWND, (i32, i32, i32, i32))>,
}

pub struct Desktop {
    layout: Layout,
    leaves: HashMap<u64, Leaf>,
    raised: Instant,
}

fn window(clicks: bool) -> Result<HWND, String> {
    let title: Vec<u16> = OVERLAY.encode_utf16().chain([0]).collect();
    let through = if clicks { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
    unsafe {
        let home = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let made = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through, CLASS_W, PCWSTR(title.as_ptr()), WS_POPUP, 0, 0, 1, 1, None, None, Some(home.into()), None).map_err(|e| format!("Windows made no window for the pointer: {}", e.message()))?;
        if can_leave_out() {
            let _ = SetWindowDisplayAffinity(made, WDA_EXCLUDEFROMCAPTURE);
        }
        Ok(made)
    }
}

/// Gives a window its picture, size and place.
fn paint(window: HWND, at: (i32, i32, i32, i32), fill: impl FnOnce(&mut [u8])) -> Result<(), String> {
    let (x, y, w, h) = at;
    unsafe {
        let screen = GetDC(None);
        let store = CreateCompatibleDC(Some(screen));
        let form = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(store), &form, DIB_RGB_COLORS, &mut bits, None, 0);
        let done = made.and_then(|bitmap| {
            fill(std::slice::from_raw_parts_mut(bits.cast::<u8>(), w as usize * h as usize * 4));
            let before = SelectObject(store, bitmap.into());
            let mix = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let done = UpdateLayeredWindow(window, Some(screen), Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }), Some(store), Some(&POINT { x: 0, y: 0 }), COLORREF(0), Some(&mix), ULW_ALPHA);
            SelectObject(store, before);
            let _ = DeleteObject(bitmap.into());
            done
        });
        let _ = DeleteDC(store);
        ReleaseDC(None, screen);
        done.map_err(|e| format!("Windows did not take the picture for the pointer: {}", e.message()))
    }
}

fn on_top(window: HWND, show: bool) {
    let show = if show { SWP_SHOWWINDOW } else { SET_WINDOW_POS_FLAGS(0) };
    let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | show) };
}

fn shift(window: HWND, x: i32, y: i32) {
    let _ = unsafe { SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER) };
}

impl Desktop {
    pub fn open() -> Result<Desktop, String> {
        unsafe {
            let home = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class = WNDCLASSW { lpfnWndProc: Some(hear), hInstance: home.into(), lpszClassName: CLASS_W, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            // It fails when it is there already, which is as good.
            RegisterClassW(&class);
        }
        Ok(Desktop { layout: layout(), leaves: HashMap::new(), raised: Instant::now() })
    }

    /// Everything on top again, the lowest layer first.
    fn raise(&mut self) {
        let mut all: Vec<&Leaf> = self.leaves.values().collect();
        all.sort_by_key(|l| l.layer);
        for leaf in all {
            on_top(leaf.window, false);
            if let Some((pad, _)) = leaf.pad {
                on_top(pad, false);
            }
        }
        self.raised = Instant::now();
    }
}

impl Overlay for Desktop {
    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        let _aware = Aware::on();
        let known = |l: &Layout| l.0.iter().any(|p| p.screen.name == sheet.screen.name && p.screen.area == sheet.screen.area);
        if !known(&self.layout) {
            self.layout = layout();
        }
        let scale = sheet.screen.scale;
        let (x, y) = self.layout.0.iter().find(|p| p.screen.name == sheet.screen.name).map_or((sheet.place.x, sheet.place.y), |p| (p.real.x + sheet.place.x * scale, p.real.y + sheet.place.y * scale));
        let (x, y) = (x.round() as i32, y.round() as i32);
        let new = !self.leaves.contains_key(&sheet.key);
        if new {
            if sheet.picture.is_none() {
                return Ok(());
            }
            self.leaves.insert(sheet.key, Leaf { window: window(false)?, layer: sheet.layer, at: (0, 0, 0, 0), pad: None });
        }
        let leaf = self.leaves.get_mut(&sheet.key).expect("made above");
        match sheet.picture {
            Some(picture) => {
                leaf.at = (x, y, picture.width() as i32, picture.height() as i32);
                paint(leaf.window, leaf.at, |to| bgra(picture.data(), to))?;
            }
            None if (leaf.at.0, leaf.at.1) != (x, y) => {
                (leaf.at.0, leaf.at.1) = (x, y);
                shift(leaf.window, x, y);
            }
            None => {}
        }
        let button = sheet.button.map(|r: Rect| r.scale(scale)).map(|r| (r.x.round() as i32, r.y.round() as i32, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32));
        match (button, leaf.pad) {
            (Some(b), before) => {
                let pad = match before {
                    Some((pad, _)) => pad,
                    None => window(true)?,
                };
                // Seen by nobody, but there for the pointer.
                if before.is_none_or(|(_, old)| old != b) {
                    paint(pad, (x + b.0, y + b.1, b.2, b.3), |to| to.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 0, 1])))?;
                } else {
                    shift(pad, x + b.0, y + b.1);
                }
                if before.is_none() {
                    on_top(pad, true);
                }
                leaf.pad = Some((pad, b));
            }
            (None, Some((pad, _))) => {
                let _ = unsafe { DestroyWindow(pad) };
                leaf.pad = None;
            }
            (None, None) => {}
        }
        if new {
            on_top(leaf.window, true);
            self.raise();
        }
        Ok(())
    }

    fn remove(&mut self, key: u64) {
        if let Some(leaf) = self.leaves.remove(&key) {
            unsafe {
                let _ = DestroyWindow(leaf.window);
                if let Some((pad, _)) = leaf.pad {
                    let _ = DestroyWindow(pad);
                }
            }
        }
    }

    fn flush(&mut self) -> Result<(), String> {
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        if self.raised.elapsed() >= AGAIN {
            let _aware = Aware::on();
            self.raise();
        }
        Ok(())
    }

    fn pressed(&mut self) -> Vec<u64> {
        let _ = self.flush();
        let pressed = PRESSED.with(|p| std::mem::take(&mut *p.borrow_mut()));
        pressed.iter().filter_map(|w| self.leaves.iter().find(|(_, l)| l.pad.is_some_and(|(pad, _)| pad.0 as isize == *w)).map(|(k, _)| *k)).collect()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for key in self.leaves.keys().copied().collect::<Vec<_>>() {
            self.remove(key);
        }
    }
}

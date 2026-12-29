//! Pictures of a screen on Windows, copied from what the desktop has put together.

use super::super::desk::windows::{layout, Aware};
use super::super::geometry::Screen;
use image::RgbaImage;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PW_RENDERFULLCONTENT};

pub fn screen(screen: &Screen) -> Result<RgbaImage, String> {
    let _aware = Aware::on();
    let layout = layout();
    let real = layout.0.iter().find(|p| p.screen.name == screen.name).map(|p| p.real).ok_or("This screen is gone.")?;
    let locked = || String::from("Windows gives no picture of the screen now; it may be locked or show a question of its own.");
    drawn(real.w as i32, real.h as i32, |to, from| unsafe { BitBlt(to, 0, 0, real.w as i32, real.h as i32, Some(from), real.x as i32, real.y as i32, SRCCOPY | CAPTUREBLT) }.is_ok()).ok_or_else(locked)
}

/// A picture of one window, whatever lies over it, and where its corner is.
pub fn window(at: HWND) -> Result<(RgbaImage, i32, i32), String> {
    let _aware = Aware::on();
    let mut r = RECT::default();
    unsafe { GetWindowRect(at, &mut r) }.map_err(|e| e.message())?;
    // Programs that draw with the graphics card give their picture only when asked for all of it.
    let image = drawn(r.right - r.left, r.bottom - r.top, |to, _| unsafe { PrintWindow(at, to, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) }.as_bool()).ok_or("Windows gives no picture of this window.")?;
    Ok((image, r.left, r.top))
}

/// A picture that `draw` fills: it gets the picture to draw into and the screen.
fn drawn(w: i32, h: i32, draw: impl FnOnce(HDC, HDC) -> bool) -> Option<RgbaImage> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let from = GetDC(None);
        if from.is_invalid() {
            return None;
        }
        let to = CreateCompatibleDC(Some(from));
        let form = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let mut picture = None;
        if let Ok(bitmap) = CreateDIBSection(Some(to), &form, DIB_RGB_COLORS, &mut bits, None, 0) {
            let before = SelectObject(to, bitmap.into());
            if draw(to, from) {
                let _ = GdiFlush();
                let bytes = std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4);
                let mut rgba = Vec::with_capacity(bytes.len());
                for p in bytes.chunks_exact(4) {
                    rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
                picture = RgbaImage::from_raw(w as u32, h as u32, rgba);
            }
            SelectObject(to, before);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(to);
        ReleaseDC(None, from);
        picture
    }
}

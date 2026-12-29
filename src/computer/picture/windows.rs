//! Pictures of a screen on Windows, copied from what the desktop has put together.

use super::super::desk::windows::{layout, Aware};
use super::super::geometry::Screen;
use image::RgbaImage;
use windows::Win32::Graphics::Gdi::*;

pub fn screen(screen: &Screen) -> Result<RgbaImage, String> {
    let _aware = Aware::on();
    let layout = layout();
    let real = layout.0.iter().find(|p| p.screen.name == screen.name).map(|p| p.real).ok_or("This screen is gone.")?;
    let (w, h) = (real.w as i32, real.h as i32);
    let locked = || String::from("Windows gives no picture of the screen now; it may be locked or show a question of its own.");
    unsafe {
        let from = GetDC(None);
        if from.is_invalid() {
            return Err(locked());
        }
        let to = CreateCompatibleDC(Some(from));
        let form = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(to), &form, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut picture = Err(locked());
        if let Ok(bitmap) = made {
            let before = SelectObject(to, bitmap.into());
            if BitBlt(to, 0, 0, w, h, Some(from), real.x as i32, real.y as i32, SRCCOPY | CAPTUREBLT).is_ok() {
                let _ = GdiFlush();
                let bytes = std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4);
                let mut rgba = Vec::with_capacity(bytes.len());
                for p in bytes.chunks_exact(4) {
                    rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
                picture = RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or_else(locked);
            }
            SelectObject(to, before);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(to);
        ReleaseDC(None, from);
        picture
    }
}

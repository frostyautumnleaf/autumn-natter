//! Pictures that lie over everything else on the screen and let every click through: the model's
//! pointer, the companion, and what the model draws. Each is a small surface of its own, so moving
//! the pointer costs no more than moving a real one.

use super::geometry::{Rect, Screen};
use resvg::tiny_skia::Pixmap;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "linux")]
pub mod wayland;
#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod x11;

/// One picture on the screen.
pub struct Sheet<'a> {
    pub key: u64,
    /// The higher ones lie over the lower ones.
    pub layer: u8,
    pub screen: &'a Screen,
    /// Where it lies on the desktop. Whole numbers, counted from the corner of its screen.
    pub place: Rect,
    /// Its new picture, in real pixels; nothing when it only moved.
    pub picture: Option<&'a Pixmap>,
    /// The part of it, from its own corner, that takes clicks.
    pub button: Option<Rect>,
}

pub trait Overlay {
    /// Real pixels to one unit of the desktop, for the pictures on this screen.
    fn scale(&self, screen: &Screen) -> f64 {
        screen.scale
    }
    fn show(&mut self, sheet: &Sheet) -> Result<(), String>;
    fn remove(&mut self, key: u64);
    /// Everything is taken off for one picture only and comes back at once: what the desktop would
    /// notice, such as a surface that closes and takes an open menu along, has to stay.
    fn hold(&mut self, _on: bool) {}
    /// Brings everything since the last call to the screen at once.
    fn flush(&mut self) -> Result<(), String>;
    /// The sheets whose button the user has pressed since the last call.
    fn pressed(&mut self) -> Vec<u64>;
    /// The sheets onto whose button a pointer has come since the last call.
    fn touched(&mut self) -> Vec<u64> {
        Vec::new()
    }
}

/// Pixels as the desktop wants them: blue, green, red, with the colours already dimmed by their
/// transparency (they come that way).
pub fn bgra(from: &[u8], to: &mut [u8]) {
    for (a, b) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
        b.copy_from_slice(&[a[2], a[1], a[0], a[3]]);
    }
}

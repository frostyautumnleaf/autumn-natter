//! The desktop as it is: its screens and its windows.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

/// The title of the window that only shows the model's pointer; it is no window for anybody.
pub const OVERLAY: &str = "Autumn Natter pointer";

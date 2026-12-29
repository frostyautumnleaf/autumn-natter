//! Computer use: the model works with programs the way a person does. It reads what the windows
//! show as a list, moves a pointer of its own, clicks and types.

pub mod access;
pub mod align;
pub mod desk;
pub mod element;
pub mod gaps;
pub mod geometry;
pub mod hands;
pub mod keys;
pub mod machine;
pub mod ocr;
pub mod overlay;
pub mod picture;
pub mod programs;
#[cfg(target_os = "linux")]
pub mod room;
pub mod rules;
pub mod scene;
pub mod session;
pub mod stage;
pub mod tidy;
pub mod titlebar;
pub mod tools;
pub mod watch;

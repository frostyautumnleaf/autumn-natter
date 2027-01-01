//! Computer use: the model works with programs the way a person does. It reads what the windows
//! show as a list, moves a pointer of its own, clicks and types.

pub mod about;
pub mod access;
pub mod align;
pub mod budget;
pub mod desk;
pub mod documents;
pub mod free;
pub mod element;
pub mod files;
pub mod gaps;
pub mod geometry;
pub mod hands;
pub mod keeper;
pub mod keys;
pub mod login;
pub mod machine;
pub mod ocr;
pub mod overlay;
pub mod picture;
#[cfg(test)]
pub mod pretend;
pub mod programs;
pub mod prompt;
#[cfg(target_os = "linux")]
pub mod room;
pub mod rounds;
pub mod rules;
pub mod scene;
pub mod session;
pub mod settings;
pub mod shots;
#[cfg(target_os = "linux")]
pub mod showing;
pub mod stage;
pub mod tidy;
pub mod titlebar;
pub mod tools;
pub mod voice;
pub mod watch;
pub mod words;

/// Whether this program must not end the usual way, see `leave`.
pub fn sticks() -> bool {
    #[cfg(windows)]
    return access::windows::USED.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(windows))]
    false
}

/// The last thing a program does that may have used the desktop. Everything of its own is closed.
///
/// The part of Windows that tells what windows show (uiautomationcore.dll) puts its own things away
/// when a program ends, and about once in a hundred times it goes round in there for ever: the
/// window is gone, but the program stays and keeps a processor busy. A program that used it is
/// ended without that.
pub fn leave(code: i32) -> ! {
    #[cfg(windows)]
    if sticks() {
        use std::io::Write;
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = std::io::stdout().flush();
        // SAFETY: it ends this program itself, and nothing comes after it.
        let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    }
    std::process::exit(code)
}

/// What a command of the terminal needs so that the windows of its programs open in the workspace
/// of its chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doorway {
    pub set: Vec<(String, std::ffi::OsString)>,
    pub without: Vec<String>,
    /// Sockets a sandbox has to let through.
    pub doors: Vec<std::path::PathBuf>,
    /// Devices a sandbox has to let through, such as those of a graphics card.
    pub devices: Vec<std::path::PathBuf>,
}

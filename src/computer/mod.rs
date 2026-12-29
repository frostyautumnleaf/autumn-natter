//! Computer use: the model works with programs the way a person does. It reads what the windows
//! show as a list, moves a pointer of its own, clicks and types.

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

/// What a command of the terminal needs so that the windows of its programs open in the workspace
/// of its chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doorway {
    pub set: Vec<(String, std::ffi::OsString)>,
    pub without: Vec<String>,
    /// Sockets a sandbox has to let through.
    pub doors: Vec<std::path::PathBuf>,
}

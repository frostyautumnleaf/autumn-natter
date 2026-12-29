//! Chats that are never saved.
//!
//! The text of a temporary chat is in memory alone. What its tools need on the disk while it is open -
//! the folder it works in, the attachments, the plan, what an answer changed - is removed when it is
//! closed or the program ends. The ids of the open ones are kept in a small file, so the program can
//! remove these things at its next start when it was ended by force.

use std::fs::{self, File};
use std::io::{Seek, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::config;
use crate::store::Chat;

// The file of this run. It stays locked while the program runs, which is how another start of the
// program tells it from one that was left behind.
static MINE: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

fn folder() -> PathBuf {
    config::paths().data.join("temporary")
}

/// Write down which temporary chats are open.
pub fn note(open: &[String]) {
    let Ok(mut mine) = MINE.lock() else { return };
    let place = folder().join(format!("{}.json", std::process::id()));
    if open.is_empty() || mine.as_ref().is_some_and(|(held, _)| *held != place) {
        if let Some((held, file)) = mine.take() {
            drop(file);
            let _ = fs::remove_file(held);
        }
    }
    if open.is_empty() {
        return;
    }
    if mine.is_none() {
        let _ = fs::create_dir_all(folder());
        *mine = File::create(&place).ok().filter(|file| file.try_lock().is_ok()).map(|file| (place, file));
    }
    if let (Some((_, file)), Ok(text)) = (mine.as_mut(), serde_json::to_string(open)) {
        let _ = file.set_len(0).and_then(|_| file.rewind()).and_then(|_| file.write_all(text.as_bytes()));
    }
}

/// Remove what is left on the disk of one that is closed. `shelf` is where its attachments are.
pub fn clear(chat: &Chat, shelf: &std::path::Path) {
    if !chat.meta.temporary {
        return;
    }
    crate::attach::remove_at(shelf, &chat.attachment_ids());
    clear_id(&chat.meta.id, chat.meta.repo_id.is_empty());
}

fn clear_id(id: &str, own_folder: bool) {
    // The id is a name this program made; one that could lead anywhere else is not followed.
    if id.is_empty() || !id.chars().all(|one| one.is_ascii_alphanumeric()) {
        return;
    }
    crate::planning::drop_plan(id);
    crate::changes::drop_chat(id);
    if own_folder {
        let _ = fs::remove_dir_all(config::paths().data.join("work").join(id));
    }
}

/// Remove what runs that were ended by force have left.
pub fn clear_leftovers() {
    for one in fs::read_dir(folder()).into_iter().flatten().flatten() {
        let place = one.path();
        // The file of a run that is still there is locked.
        if !File::open(&place).is_ok_and(|file| file.try_lock().is_ok()) {
            continue;
        }
        let text = fs::read_to_string(&place).unwrap_or_default();
        for id in serde_json::from_str::<Vec<String>>(&text).unwrap_or_default() {
            clear_id(&id, true);
        }
        let _ = fs::remove_file(place);
    }
}

//! The `python` tool in a chat: the block of the call, the figures as pictures of the chat, and the end
//! of the Python of a chat that goes away. The Python itself is `crate::python`.

use super::*;
use crate::python;

/// One call of `python`.
pub(super) fn run_python(call: &ToolCall, thinking: &str, thought_ms: u64, state: &Arc<Mutex<State>>, workdir: &Path, chat: &str) {
    let asked = python::parse(&call.arguments);
    let watch = tool_watch(state);
    let (id, known) = {
        let Ok(mut guard) = state.lock() else { return };
        let known = guard.chat_of(chat).is_some_and(|one| one.messages.iter().any(|m| m.tool_name == python::NAME));
        let shown = if asked.code.is_empty() && asked.restart { String::from("# Start a new Python") } else { asked.code.clone() };
        let id = guard.begin_tool_in(chat, call, &shown, thinking, thought_ms);
        guard.begin_running_in(chat, &id, &watch);
        guard.set_status(&format!("Running Python: {}", python::headline(&shown)));
        (id, known)
    };
    let made = python::run(chat, workdir, &asked, known, &watch);
    let Ok(mut guard) = state.lock() else { return };
    // A chat that was removed while its code ran leaves no Python behind.
    if guard.chat_of(chat).is_none() {
        python::end(chat);
        return;
    }
    let name = |at: usize| if made.pictures.len() == 1 { String::from("Figure.png") } else { format!("Figure {}.png", at + 1) };
    let figures: Vec<attach::Incoming> = made
        .pictures
        .iter()
        .enumerate()
        .map(|(at, picture)| attach::Incoming {
            name: name(at),
            mime: String::from("image/png"),
            data: format!("data:image/png;base64,{}", crate::util::b64(picture)),
            text: String::new(),
        })
        .collect();
    let kept = match guard.attach_place_for_chat(chat) {
        Some(place) if !figures.is_empty() => attach::save_at(&place, &figures),
        _ => Vec::new(),
    };
    guard.finish_tool_with_in(chat, &id, &made.text, made.ok, kept);
}

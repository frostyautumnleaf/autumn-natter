//! The safe copy of a chat (`crate::safecopy`): switching it on and off, telling the model of it, and what
//! the tab of the side bar asks for.

use super::*;
use crate::safecopy::{self, program, Making, Wanted};

/// What the page knows of the copy of the open chat without asking.
#[derive(Clone, Debug, Default)]
pub struct CopySnap {
    pub on: bool,
    /// The chat works in a repository, so there is something to copy.
    pub can: bool,
    /// How far the copy has come while it is being made.
    pub making: Option<f64>,
    pub files: usize,
    pub add: usize,
    pub cut: usize,
    /// Goes up when the tab has something new to ask for.
    pub rev: u64,
}

const OPENED: &str = "copy:";

fn named(files: &[String]) -> String {
    let mut words: Vec<String> = files.iter().take(12).map(|one| format!("`{one}`")).collect();
    if files.len() > words.len() {
        words.push(format!("{} more", files.len() - words.len()));
    }
    words.join(", ")
}

impl State {
    // The chat whose folder a chat works in: a subchat and a player work in that of the chat they belong to.
    pub(super) fn folder_owner<'a>(&'a self, chat: &'a Chat) -> &'a Chat {
        let parent = match (&chat.meta.subchat, &chat.meta.player) {
            (Some(link), _) => link.parent.as_str(),
            (None, Some(player)) => player.parent.as_str(),
            (None, None) => return chat,
        };
        self.chat_of(parent).unwrap_or(chat)
    }

    /// The copy a chat works in instead of the project, with the project.
    pub(super) fn copy_for(&self, chat: &Chat) -> Option<(String, PathBuf)> {
        let owner = self.folder_owner(chat);
        if !owner.meta.safe_copy || owner.meta.repo_id.is_empty() {
            return None;
        }
        Some((owner.meta.id.clone(), self.store.repo_path(&owner.meta.repo_id)?))
    }

    pub(super) fn copy_snap(&self) -> CopySnap {
        let Some(chat) = self.chat() else {
            return CopySnap { on: self.new_safe_copy, can: !self.scope_repo.is_empty(), ..CopySnap::default() };
        };
        let id = &chat.meta.id;
        let mut out = self.copies.get(id).cloned().unwrap_or_default();
        out.on = chat.meta.safe_copy;
        out.can = !chat.meta.repo_id.is_empty();
        out.making = chat.meta.safe_copy.then(|| Making::of(id)).flatten();
        out
    }

    fn copy_news(&mut self, chat: &str, key: &str, words: &str) {
        if let Some(one) = self.chat_of_mut(chat) {
            crate::news::put(&mut one.meta.news, &format!("{OPENED}{key}"), words);
        }
        self.persist_in(chat);
    }

    // The end of a chat takes its copy and its board along. The files of the copy go on a thread of their own.
    pub(super) fn forget_copy(&mut self, chat: &str) {
        self.copies.remove(chat);
        crate::board::forget(chat);
        let chat = chat.to_string();
        std::thread::spawn(move || safecopy::forget(&chat));
    }
}

/// Have the copy ready before anything runs in it. Nothing is ever done in the project instead.
pub(super) fn ready_copy(state: &Arc<Mutex<State>>, chat: &str) -> Result<(), String> {
    let Some((owner, real)) = state.lock().ok().and_then(|guard| guard.copy_for(guard.chat_of(chat)?)) else { return Ok(()) };
    if safecopy::is_made(&owner) {
        return Ok(());
    }
    if let Ok(mut guard) = state.lock() {
        guard.set_status("Making the safe copy of the project");
    }
    let over = Arc::new(AtomicBool::new(false));
    // The page is told now and then how far it is.
    let (watched, ended) = (state.clone(), over.clone());
    std::thread::spawn(move || {
        while !ended.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(300));
            if let Ok(mut guard) = watched.lock() {
                guard.touch();
            }
        }
    });
    let made = safecopy::ensure(&owner, &real);
    over.store(true, Ordering::Relaxed);
    if let Ok(mut guard) = state.lock() {
        if made.is_ok() {
            guard.set_status("The safe copy is ready");
            let left = safecopy::left_out(&owner);
            if !left.is_empty() {
                let words = format!("Too large for the safe copy, so missing there until they are built again: {}.", named(&left));
                // The message that is about to be answered carries it, for it is not on its way yet.
                let answering = guard.live_of(&owner).is_some_and(|one| one.generating);
                match guard.chat_of_mut(&owner).and_then(|one| one.messages.last_mut()).filter(|one| answering && one.role == "You") {
                    Some(message) if message.news.is_empty() => message.news = words,
                    Some(message) => message.news = format!("{}\n\n{words}", message.news),
                    None => guard.copy_news(&owner, "left", &words),
                }
            }
        }
        guard.touch();
    }
    look_again(state, &owner);
    made.map_err(|why| format!("The safe copy could not be made, so nothing was done: {why}. Turn the safe copy off to work in the project itself."))
}

/// Count the changes of a copy again, on a thread of its own. One count at a time for each chat: what
/// changes while it goes on is counted behind it.
pub(super) fn look_again(state: &Arc<Mutex<State>>, chat: &str) {
    static WAITING: std::sync::LazyLock<Mutex<std::collections::HashMap<String, bool>>> = std::sync::LazyLock::new(Default::default);
    let chat = chat.to_string();
    {
        let Ok(mut waiting) = WAITING.lock() else { return };
        if let Some(again) = waiting.get_mut(&chat) {
            *again = true;
            return;
        }
        waiting.insert(chat.clone(), false);
    }
    let state = state.clone();
    std::thread::spawn(move || loop {
        let made = safecopy::pending(&chat);
        if let Ok(mut guard) = state.lock() {
            if guard.chat_of(&chat).is_some_and(|one| one.meta.safe_copy) {
                let held = guard.copies.entry(chat.clone()).or_default();
                held.files = made.files.iter().filter(|one| !one.ignored).count() + made.more;
                (held.add, held.cut) = (made.add, made.cut);
                held.rev += 1;
                guard.touch();
            }
        }
        let Ok(mut waiting) = WAITING.lock() else { return };
        match waiting.get_mut(&chat) {
            Some(again) if *again => *again = false,
            _ => {
                waiting.remove(&chat);
                return;
            }
        }
    });
}

impl Engine {
    /// Everything the tab and the switch of the safe copy ask for.
    pub fn safe_copy(&self, asked: &Value) -> Result<Value, String> {
        let word = |key: &str| asked[key].as_str().unwrap_or_default().to_string();
        let over = asked["over"] == json!(true);
        let done = |value: Value| Ok(value);
        let chat = {
            let state = self.state.lock().map_err(|_| "The program is closing")?;
            if word("chat").is_empty() { state.open_id() } else { word("chat") }
        };
        match word("do").as_str() {
            "on" => {
                self.open_copy(&chat)?;
                done(json!({ "ok": true }))
            }
            "close" => self.close_copy(&chat, asked["take"] == json!(true), over),
            "look" => {
                let mut made = safecopy::about(&chat);
                made["ok"] = json!(true);
                if made["made"] == json!(true) {
                    made["pending"] = json!(safecopy::pending(&chat));
                    made["guess"] = json!(program::guess(&chat));
                }
                made["program"] = program::about(&chat);
                made["guarded"] = json!(tools::is_guarded(self.sandboxed_in(&chat)));
                done(made)
            }
            "program" => done(json!({ "ok": true, "program": program::about(&chat) })),
            "lines" => done(safecopy::lines(&chat, &word("path"))),
            "picture" => {
                let at = asked["at"].as_u64().unwrap_or(0) as usize;
                let made = program::picture(&chat, &word("side"), at).ok_or("The picture is not there any more")?;
                done(json!({ "ok": true, "data": made }))
            }
            "take" => {
                let wanted: Option<Vec<Wanted>> = match asked.get("files") {
                    None | Some(Value::Null) => None,
                    Some(files) => Some(serde_json::from_value(files.clone()).map_err(|problem| problem.to_string())?),
                };
                let parts = wanted.as_ref().is_some_and(|all| all.iter().any(|one| one.blocks.is_some()));
                let made = safecopy::take_over(&chat, wanted, over)?;
                if !made.done.is_empty() {
                    let some = if parts { " (of some files only a part of your changes)" } else { "" };
                    self.tell_of_copy(&chat, &made.step, &format!("The user took these files over from the safe copy into the real project{some}: {}.", named(&made.done)));
                }
                done(json!({ "ok": true, "made": made }))
            }
            "drop" => {
                self.not_while_answering(&chat)?;
                let names: Vec<String> = asked["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                let made = safecopy::drop_changes(&chat, &names)?;
                if !made.done.is_empty() {
                    self.tell_of_copy(&chat, &made.step, &format!("The user does not want your changes to {}: in the safe copy these files are again as they were before. Read them again before you change them, and do not make the same change again unless the user asks for it.", named(&made.done)));
                }
                done(json!({ "ok": true, "made": made }))
            }
            "back" => {
                let step = word("step");
                let made = safecopy::step_back(&chat, &step, over)?;
                if made.changed.is_empty() {
                    // What was done and undone between two messages is not told.
                    let told = self.state.lock().is_ok_and(|state| state.chat_of(&chat).is_some_and(|one| one.meta.news.iter().any(|news| news.key == format!("{OPENED}{step}"))));
                    let words = if told { String::new() } else { format!("The user undid the last step with the safe copy. These files of the real project or the copy are again as they were before it: {}.", named(&made.done)) };
                    self.tell_of_copy(&chat, &step, &words);
                }
                done(json!({ "ok": true, "changed": made.changed, "failed": made.failed }))
            }
            "refresh" => {
                self.not_while_answering(&chat)?;
                let made = safecopy::refresh(&chat)?;
                if !made.done.is_empty() {
                    self.tell_of_copy(&chat, "refresh", &format!("The user changed the real project meanwhile, and these files were brought into the safe copy: {}. Read them again before you change them.", named(&made.done)));
                }
                done(json!({ "ok": true, "made": made }))
            }
            "run" => {
                let (sandbox, access) = {
                    let state = self.state.lock().map_err(|_| "The program is closing")?;
                    (state.chat_of(&chat).is_none_or(|one| one.meta.sandbox_enabled), state.access_of_chat(&chat))
                };
                let (state, id) = (self.state.clone(), chat.clone());
                program::start(&chat, &word("command"), sandbox, access, move || {
                    if let Ok(mut guard) = state.lock() {
                        guard.copies.entry(id.clone()).or_default().rev += 1;
                        guard.touch();
                    }
                })?;
                done(json!({ "ok": true }))
            }
            "stop" => {
                program::stop(&chat);
                done(json!({ "ok": true }))
            }
            _ => Err(String::from("That is not something the safe copy can do")),
        }
    }

    fn sandboxed_in(&self, chat: &str) -> bool {
        self.state.lock().ok().and_then(|state| state.chat_of(chat).map(|one| one.meta.sandbox_enabled)).unwrap_or(true)
    }

    fn not_while_answering(&self, chat: &str) -> Result<(), String> {
        let state = self.state.lock().map_err(|_| "The program is closing")?;
        if state.live_of(chat).is_some_and(|one| one.generating || one.summarising) {
            return Err(String::from("An answer is being written. Wait for its end, or stop it first"));
        }
        Ok(())
    }

    fn tell_of_copy(&self, chat: &str, key: &str, words: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.copy_news(chat, key, words);
        }
        look_again(&self.state, chat);
    }

    // From now on the chat works in a copy. It is made at once, and the next answer waits for it.
    fn open_copy(&self, chat: &str) -> Result<(), String> {
        {
            let mut state = self.state.lock().map_err(|_| "The program is closing")?;
            if state.chat_of(chat).is_none() {
                if state.scope_repo.is_empty() {
                    return Err(String::from("Choose a repository first: a chat without one has a folder of its own, and nothing of yours is in it"));
                }
                state.new_safe_copy = !state.new_safe_copy;
                state.touch();
                return Ok(());
            }
        }
        self.not_while_answering(chat)?;
        {
            let mut state = self.state.lock().map_err(|_| "The program is closing")?;
            let Some(one) = state.chat_of_mut(chat) else { return Ok(()) };
            if one.meta.repo_id.is_empty() {
                return Err(String::from("This chat has a folder of its own, and nothing of yours is in it, so it needs no copy"));
            }
            if one.meta.safe_copy {
                return Ok(());
            }
            one.meta.safe_copy = true;
            state.drop_tasks(chat, false);
            state.copy_news(chat, "state", &opened_words());
            state.touch();
        }
        crate::python::end(chat);
        let (state, chat) = (self.state.clone(), chat.to_string());
        std::thread::spawn(move || {
            if let Err(why) = ready_copy(&state, &chat) {
                if let Ok(mut guard) = state.lock() {
                    if let Some(one) = guard.chat_of_mut(&chat) {
                        one.meta.safe_copy = false;
                        one.meta.news.retain(|news| !news.key.starts_with(OPENED));
                    }
                    guard.persist_in(&chat);
                    guard.report_problem(&why);
                }
            }
        });
        Ok(())
    }

    fn close_copy(&self, chat: &str, take: bool, over: bool) -> Result<Value, String> {
        let there = {
            let mut state = self.state.lock().map_err(|_| "The program is closing")?;
            if state.chat_of(chat).is_none() {
                state.new_safe_copy = false;
                state.touch();
                return Ok(json!({ "ok": true }));
            }
            state.chat_of(chat).is_some_and(|one| one.meta.safe_copy)
        };
        if !there {
            return Ok(json!({ "ok": true }));
        }
        self.not_while_answering(chat)?;
        // One that is still being made is given up.
        safecopy::stop_making(chat);
        let mut words = String::from("The safe copy is closed. You work in the real project again, under the same paths.");
        if safecopy::is_made(chat) {
            if let Ok(mut state) = self.state.lock() {
                // A command that is running works in the copy, which is about to go.
                state.drop_tasks(chat, false);
            }
            crate::python::end(chat);
            if take {
                let made = safecopy::take_over(chat, None, over)?;
                if !made.clash.is_empty() || !made.failed.is_empty() {
                    look_again(&self.state, chat);
                    return Ok(json!({ "ok": true, "made": made }));
                }
                if !made.done.is_empty() {
                    words.push_str(&format!(" The user took over: {}.", named(&made.done)));
                }
            } else {
                let left: Vec<String> = safecopy::pending(chat).files.into_iter().filter(|one| !one.ignored).map(|one| one.path).collect();
                if !left.is_empty() {
                    words.push_str(&format!(" Not taken over, and gone with the copy: your changes to {}.", named(&left)));
                }
            }
            safecopy::close(chat)?;
        }
        let mut state = self.state.lock().map_err(|_| "The program is closing")?;
        let told = state.chat_of(chat).is_some_and(|one| one.messages.iter().any(|m| m.role == "You"));
        if let Some(one) = state.chat_of_mut(chat) {
            one.meta.safe_copy = false;
            one.meta.news.retain(|news| !news.key.starts_with(OPENED));
        }
        state.copies.remove(chat);
        state.copy_news(chat, "state", if told { &words } else { "" });
        state.set_status("The safe copy is closed");
        state.touch();
        Ok(json!({ "ok": true, "closed": true }))
    }
}

/// What the model is told when its chat begins to work in a copy.
pub(super) fn opened_words() -> String {
    String::from(
        "From now on you work in a safe copy of the project. Everything you read, write and run is in the copy, under the usual paths; the user looks at the result in the Safe copy tab beside the chat and takes over with a button there which files, or which parts of them, go into the real project. Nobody has to move anything by hand. Work as always. Only what is in the files reaches the user: a commit stays in the copy, and nothing outside the project is protected, so do not push, deploy, or change a database or service unless the user asks for it.",
    )
}

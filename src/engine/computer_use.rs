//! Computer use in the engine: the chat of the window "Computer use", which works on the user's own
//! desktop, and the private workspace of the other chats.
//!
//! The chat of the window is a chat like any other, so sending, stopping, summaries and the drawing
//! of it are the same. It is kept apart (`State::desk`), has only the tools of the desktop, and is
//! in none of the lists of chats.

use super::*;
use crate::computer::keeper::{Ask, Keeper};
use crate::computer::settings::Settings;
use crate::computer::voice::{Now, Voice};
use crate::computer::{files, prompt, shots, tools as pc, words, Doorway};

/// How many tasks of the window are kept.
const KEPT: usize = 60;
/// A call that takes longer hangs: the longest wait the model may ask for is two minutes.
const LONGEST: Duration = Duration::from_secs(180);
const STOPPED: &str = "The user stopped this.";

/// What was found out about the desktop when it was opened, for the head of the chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    screens: Vec<String>,
    /// How much wider than high the main screen is.
    wide: f64,
    own_pointer: bool,
    /// What the model says can be written on the screen, so it is, and not in the window.
    speaks: bool,
    /// The system, its desktop and the shortcuts set there.
    about: crate::computer::about::About,
}

/// The ids of calls that were made of words the model wrote as an answer; the second when it wrote
/// nothing else.
const SAID: &str = "said_";
const ONLY_SAID: &str = "said_only_";

/// Everything a call has to know that is under the lock of the state.
struct Known {
    keeper: Arc<Keeper>,
    settings: Settings,
    desk: bool,
    sandbox: bool,
    pixels: bool,
    summaries: usize,
}

impl State {
    pub(super) fn is_desk(&self, chat: &str) -> bool {
        self.desk.as_ref().is_some_and(|one| one.meta.id == chat)
    }

    /// Whether a chat may use a private workspace now.
    pub(super) fn workspace_in(&self, chat: &str) -> bool {
        cfg!(target_os = "linux")
            && self.computer_use_available
            && !self.is_desk(chat)
            && self.chat_of(chat).is_some_and(|one| one.meta.tools.computer_use)
    }

    fn pixels_in(&self, chat: &str) -> bool {
        self.model_of(chat).is_some_and(|model| shots::counts_pixels(&model.name))
    }

    pub(super) fn workspace_definitions(&self, chat: &str) -> Vec<Value> {
        pc::definitions(false, 1, self.pictures_can_go_in(chat), self.pixels_in(chat))
    }

    /// The tools of the chat of the window.
    pub(super) fn desk_definitions(&self, chat: &str) -> Vec<Value> {
        let mut list = pc::definitions(true, self.desk_facts.screens.len().max(1), self.pictures_can_go_in(chat), self.pixels_in(chat));
        if self.cfg.computer.search {
            list.push(search::definition());
        }
        list
    }

    /// The head of the chat of the window: nothing of the user's chat settings but the day.
    pub(super) fn desk_words(&self, chat: &Chat) -> Vec<String> {
        let mut head: Vec<String> = Vec::new();
        if let Some(line) = date_message(&self.cfg, began_of(chat)) {
            head.extend(line["content"].as_str().map(str::to_string));
        }
        let sees = self.pictures_can_go_in(&chat.meta.id);
        head.push(prompt::real(&self.desk_facts.screens, (!self.pixels_in(&chat.meta.id)).then_some(self.desk_facts.wide), self.desk_facts.own_pointer, sees, self.desk_facts.speaks, &self.desk_facts.about));
        if self.compaction_on() {
            head.push(compaction_words());
        }
        head
    }

    /// Whether what the model says in this chat stands on the screen and not in the chat.
    pub(super) fn speaks_on_screen(&self, chat: &str) -> bool {
        self.is_desk(chat) && self.desk_facts.speaks
    }

    fn known(&self, chat: &str) -> Option<Known> {
        let one = self.chat_of(chat)?;
        Some(Known {
            keeper: self.keeper.clone(),
            settings: self.cfg.computer.clone(),
            desk: self.is_desk(chat),
            sandbox: one.meta.sandbox_enabled,
            pixels: self.pixels_in(chat),
            summaries: one.messages.iter().filter(|m| m.role == "Summary").count(),
        })
    }

    /// The conversation of the window, begun when there is none.
    fn desk_chat(&mut self) -> String {
        if let Some(desk) = &self.desk {
            return desk.meta.id.clone();
        }
        let mut chat = Chat::new("", &self.current_model_id());
        chat.meta.desk = true;
        chat.meta.code_enabled = false;
        let id = chat.meta.id.clone();
        self.desk = Some(chat);
        id
    }

    fn desk_works(&self) -> bool {
        self.desk.as_ref().is_some_and(|one| self.live_ref(&one.meta.id).generating || self.live_ref(&one.meta.id).summarising)
    }

    /// Puts the conversation of the window away; it stays among the earlier tasks when it has any words.
    fn leave_desk(&mut self) {
        self.keeper.forget_objective();
        let Some(old) = self.desk.take() else { return };
        self.queue_drop(&old.meta.id);
        self.live_drop(&old.meta.id);
        if let Some(slot) = self.context_slot.remove(&old.meta.id) {
            if self.context_holds.get(&slot).is_some_and(|held| *held == old.meta.id) {
                self.context_holds.remove(&slot);
            }
        }
        self.desk_tasks = None;
        self.touch();
    }

    fn remove_desk_task(&mut self, id: &str) {
        self.store.delete_task(id);
        contexts::drop_of_chat(&config::contexts_dir(&self.cfg), &context_prefix(id));
        // Its pictures. The name of the folder is the id of the task and nothing else.
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) {
            let _ = std::fs::remove_dir_all(config::paths().data.join("work").join(id));
        }
        self.desk_tasks = None;
    }

    /// The earlier tasks, newest first: id, title, when.
    fn desk_tasks(&mut self) -> Vec<Value> {
        if self.desk_tasks.is_none() {
            let mut all = self.store.list_tasks();
            for old in all.split_off(all.len().min(KEPT)) {
                self.remove_desk_task(&old.meta.id);
            }
            let list = all.iter().map(|one| json!({ "id": one.meta.id, "title": one.meta.title, "when": store::format_day_clock(one.meta.updated) }));
            self.desk_tasks = Some(list.collect());
        }
        self.desk_tasks.clone().unwrap_or_default()
    }

    pub(super) fn forget_desk_tasks(&mut self) {
        self.desk_tasks = None;
    }

    /// What every page is told, whether it shows the window or not.
    pub(super) fn desk_snap(&self) -> DeskSnap {
        let seen = self.keeper.seen();
        DeskSnap {
            working: self.desk_works(),
            objective: seen.objective,
            hears: self.voice.as_ref().is_some_and(|voice| !matches!(voice.now(), Now::Off | Now::Failed(_))),
            rooms: self.keeper.rooms().into_iter().map(|(chat, _)| chat).collect(),
            rev: self.keeper.mark(),
        }
    }
}

/// See `State::desk_snap`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeskSnap {
    pub working: bool,
    pub objective: String,
    /// The microphone is open.
    pub hears: bool,
    /// The chats that have a private workspace open.
    pub rooms: Vec<String>,
    pub rev: u64,
}

/// Stops the answer of the chat; called from the button and the corner of the desktop. The user's own
/// desktop stays open from one task to the next, so there it is the task that runs then.
fn stopper(state: &Arc<Mutex<State>>, chat: &str, desk: bool) -> Arc<dyn Fn() + Send + Sync> {
    let (state, chat) = (state.clone(), chat.to_string());
    Arc::new(move || {
        let (state, chat) = (state.clone(), chat.clone());
        // Whoever calls this may be what the state waits for.
        std::thread::spawn(move || {
            if let Ok(mut guard) = state.lock() {
                let chat = guard.desk.as_ref().filter(|_| desk).map_or(chat, |now| now.meta.id.clone());
                guard.cancel_chat_in(&chat);
                guard.set_status("You stopped the computer use");
            }
        });
    })
}

/// Opens the desktop of a chat, or takes the one that is open.
fn open(state: &Arc<Mutex<State>>, chat: &str, known: &Known, cancelled: &dyn Fn() -> bool) -> Result<(crate::computer::keeper::Held, bool), String> {
    let tell = |words: &str| {
        if let Ok(mut guard) = state.lock() {
            guard.set_status(words);
        }
    };
    let ask = Ask {
        settings: &known.settings,
        chat,
        summaries: known.summaries,
        sandbox: known.sandbox,
        pixels: known.pixels,
        tell: &tell,
        ended: stopper(state, chat, known.desk),
        cancelled,
    };
    if known.desk { known.keeper.real(&ask) } else { known.keeper.private(&ask) }
}

/// An answer in the window begins: the companion appears, and what the head needs is found out.
pub(super) fn begins(state: &Arc<Mutex<State>>, cancel: &Arc<AtomicBool>, chat: &str) {
    let Some(known) = state.lock().ok().filter(|guard| guard.is_desk(chat)).and_then(|guard| guard.known(chat)) else { return };
    // One that cannot be opened is told by the first call, to the model and the user.
    let Ok((held, _)) = open(state, chat, &known, &|| cancel.load(Ordering::Relaxed)) else { return };
    let about = crate::computer::about::about();
    let facts = {
        let session = held.lock();
        let screens = session.watcher.scene.screens.iter().map(|s| {
            let main = if s.main { ", main" } else { "" };
            format!("{} ({:.0}×{:.0}{main})", s.number, s.area.w, s.area.h)
        });
        let main = session.watcher.scene.screens.iter().find(|s| s.main).or(session.watcher.scene.screens.first());
        Facts { screens: screens.collect(), wide: main.map_or(0.0, |s| s.area.w / s.area.h.max(1.0)), own_pointer: session.own_pointer(), speaks: session.speaks(), about }
    };
    known.keeper.working(true);
    if let Ok(mut guard) = state.lock() {
        guard.desk_facts = facts;
    }
}

pub(super) fn ends(state: &Arc<Mutex<State>>, chat: &str) {
    let Some(keeper) = state.lock().ok().filter(|guard| guard.is_desk(chat)).map(|guard| guard.keeper.clone()) else { return };
    keeper.working(false);
    if let Ok(mut guard) = state.lock() {
        guard.forget_desk_tasks();
        guard.touch();
    }
}

/// What a command of the terminal needs so that its windows open in the workspace of the chat. The
/// workspace is opened when the chat has the switch on and there is none yet.
pub(super) fn doorway(state: &Arc<Mutex<State>>, chat: &str, sandbox: bool) -> Option<Doorway> {
    #[cfg(target_os = "linux")]
    if crate::computer::room::problem().is_some() {
        return None;
    }
    let mut known = state.lock().ok().filter(|guard| guard.workspace_in(chat)).and_then(|guard| guard.known(chat))?;
    known.sandbox = sandbox;
    // Reading words from pictures is for the model's own look; a command does not wait for it.
    known.settings.recognition = false;
    if known.keeper.for_commands(chat).is_none() {
        open(state, chat, &known, &|| false).ok()?;
        #[cfg(target_os = "linux")]
        shows_with_its_first_window(state, chat, &known.keeper);
    }
    known.keeper.for_commands(chat)
}

/// Most commands have no window, and an empty workspace is nothing to look at.
#[cfg(target_os = "linux")]
fn shows_with_its_first_window(state: &Arc<Mutex<State>>, chat: &str, keeper: &Arc<crate::computer::keeper::Keeper>) {
    let (state, chat, keeper) = (Arc::downgrade(state), chat.to_string(), Arc::downgrade(keeper));
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(700));
        let Some(known) = keeper.upgrade() else { return };
        match known.window_waits(&chat) {
            None => return,
            Some(false) => continue,
            Some(true) => {}
        }
        if known.show_private(&chat) {
            if let Some(Ok(mut guard)) = state.upgrade().as_ref().map(|state| state.lock()) {
                guard.touch();
            }
        }
        return;
    });
}

/// The words of an answer as the call that writes them on the screen.
pub(super) fn say(words: &str, alone: bool, last: bool) -> ToolCall {
    // The user reads these on the screen; a note takes no more.
    let words: String = words.trim().chars().take(2400).collect();
    let args = if last { json!({ "text": words, "done": true }) } else { json!({ "text": words }) };
    ToolCall { id: format!("{}{}", if alone && !last { ONLY_SAID } else { SAID }, store::new_id()), name: pc::NOTE.to_string(), arguments: args.to_string() }
}

/// Whether this call says something to the user, and whether that was the last word for now.
pub(super) fn speaks(call: &ToolCall) -> Option<bool> {
    let args: Value = serde_json::from_str(call.arguments.trim()).ok().filter(|_| call.name == pc::NOTE)?;
    let last = pc::ends(&args);
    (last || args["text"].as_str().is_some_and(|text| !text.trim().is_empty())).then_some(last)
}

/// Which call of a step is the last that tells what changed. The ones after it only show the user
/// something.
pub(super) fn last_telling(calls: &[&ToolCall]) -> Option<usize> {
    calls.iter().rposition(|call| pc::tells(&call.name))
}

/// One call of a tool of the desktop. False when it did not work, and the calls behind it in the
/// same step had better not be made.
pub(super) fn run_computer_tool(
    call: &ToolCall,
    thinking: &str,
    thought_ms: u64,
    state: &Arc<Mutex<State>>,
    cancel: &Arc<AtomicBool>,
    chat: &str,
    last: bool,
    after_a_failure: bool,
) -> bool {
    let args: Value = serde_json::from_str(call.arguments.trim()).unwrap_or(Value::Null);
    let shown = words::doing(&call.name, &args).unwrap_or_else(|| call_shown(call));
    let watch = crate::util::Watch::new(LONGEST);
    let (message, known) = {
        let Ok(mut guard) = state.lock() else { return false };
        let id = guard.begin_tool_in(chat, call, &shown, thinking, thought_ms);
        guard.begin_running_in(chat, &id, &watch);
        guard.set_status(&shown);
        (id, guard.known(chat))
    };
    let finish = |ok: bool, words: &str, pictures: Vec<attach::Incoming>| {
        if let Ok(mut guard) = state.lock() {
            guard.finish_screenshots_tool_in(chat, &message, tools::Report { ok, output: words.to_string() }, pictures);
        }
        ok
    };
    let Some(known) = known else { return finish(false, "The chat is gone.", Vec::new()) };
    if cancel.load(Ordering::Relaxed) {
        return finish(false, STOPPED, Vec::new());
    }
    if after_a_failure && pc::acts(&call.name) {
        return finish(false, "Not done, because the call before it did not work.", Vec::new());
    }
    if !args.is_object() {
        return finish(false, "The arguments of this call are not a JSON object. Nothing was done.", Vec::new());
    }

    let pauses = call.id.starts_with(ONLY_SAID);
    let (name, chat_id, held_state, flag, own) = (call.name.clone(), chat.to_string(), state.clone(), cancel.clone(), watch.clone());
    let (keeper, desk) = (known.keeper.clone(), known.desk);
    let made = crate::util::within(&watch, move || {
        let (held, _) = open(&held_state, &chat_id, &known, &|| flag.load(Ordering::Relaxed) || own.stopped())?;
        if !known.desk && known.keeper.show_private(&chat_id) {
            if let Ok(mut guard) = held_state.lock() {
                guard.touch();
            }
        }
        let mut session = held.lock();
        // A stop that came while this waited for its turn still counts, and so does one that comes
        // just now: what the one before left is cleared first, and only then is it asked.
        held.stop.store(false, Ordering::SeqCst);
        if flag.load(Ordering::SeqCst) || own.stopped() {
            return Err(String::from(STOPPED));
        }
        let op = session.reads(&name, args)?;
        let again = session.tells_anew();
        let hurry = session.hurry.clone();
        let over = Arc::new(AtomicBool::new(false));
        // A message of the user ends a wait early.
        let (ears, done, heard) = (held_state.clone(), over.clone(), chat_id.clone());
        if matches!(op, pc::Op::Wait { .. }) {
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    if ears.lock().is_ok_and(|guard| guard.now_waits(&heard)) {
                        hurry.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(150));
                }
            });
        }
        let answer = session.run(op, last);
        over.store(true, Ordering::Relaxed);
        if session.hopeless() {
            flag.store(true, Ordering::Relaxed);
            return Err(String::from("Ended, because the model made the same steps again and again. Tell it what to do differently, or choose a larger model."));
        }
        held.note(&session);
        drop(session);
        let mut text = answer.text();
        if again && !answer.seen.is_empty() && spoken_before(&held_state, &chat_id) {
            text.push_str("\nNumbers from before this list no longer count.");
        }
        if pauses {
            text.push_str(" If this was your last word, call pc_note with done: true and nothing else. If the task is not finished, go on with it.");
        }
        let mut pictures = Vec::new();
        for (at, shot) in answer.pictures.iter().enumerate() {
            pictures.push(shots::incoming(&shot.image, &format!("look-{}.jpg", at + 1))?);
        }
        Ok((answer.ok, text, pictures))
    });
    match made {
        Some(Ok((ok, text, pictures))) => finish(ok, &text, pictures),
        Some(Err(problem)) => finish(false, &problem, Vec::new()),
        None => {
            if desk { keeper.stop_real() } else { keeper.stop_private(chat) }
            let words = if watch.stopped() || cancel.load(Ordering::Relaxed) { STOPPED } else { "This took longer than three minutes and was given up." };
            finish(false, words, Vec::new())
        }
    }
}

/// Whether the model has been given a list of things before.
fn spoken_before(state: &Arc<Mutex<State>>, chat: &str) -> bool {
    state.lock().is_ok_and(|guard| guard.chat_of(chat).is_some_and(|one| one.messages.iter().any(|m| pc::is_tool(&m.tool_name) && m.tool.contains("<screen>"))))
}

/// A message for the chat of the window, written or spoken.
fn computer_send(state: &Arc<Mutex<State>>, jobs: &Sender<Job>, text: String, files: Vec<attach::Incoming>) -> Result<(), String> {
    let mut state = state.lock().map_err(|_| "The program is busy")?;
    if !state.computer_use_available {
        return Err(String::from("Computer use works on the desktop Autumn Natter runs on, and this is a page from another computer"));
    }
    if text.trim().is_empty() && files.is_empty() {
        return Err(String::from("Nothing was written"));
    }
    let chat = state.desk_chat();
    if state.live_ref(&chat).generating {
        // The model reads it at its next step.
        state.say_now_in(&chat, text, files);
        return Ok(());
    }
    let command = planning::split(&text).0;
    if command.is_some_and(|one| !matches!(one, planning::Command::Summarise)) {
        return Err(String::from("Of the commands only /summarise works here"));
    }
    // The window has no model of its own: it uses the one of the top bar as it is now.
    let (model, mode, keep) = (state.current_model_id(), state.thinking_of_open(), state.preserve_of_open());
    if let Some(desk) = state.desk.as_mut() {
        (desk.meta.model_id, desk.meta.thinking_mode, desk.meta.preserve_thinking) = (model, mode, keep);
    }
    let Some(why) = state.sendable_in(&chat) else {
        let sent = Engine::prepare_message_in(&mut state, &chat, text, files).ok_or_else(|| state.status.clone())?;
        state.queue_restart();
        drop(state);
        return jobs.send(Job::Prompt { chat, sent }).map_err(|_| String::from("The program is closing"));
    };
    // Said in the words of the window, for the message is not in any chat yet.
    Err(match why {
        "no model stands chosen for that chat" => String::from("Choose a model in the top bar first"),
        other => other.to_string(),
    })
}

impl Engine {
    /// Everything the window "Computer use" asks for.
    pub fn computer(&self, body: &Value) -> Value {
        let text = |key: &str| body[key].as_str().unwrap_or_default().to_string();
        let answer = match text("op").as_str() {
            "state" => return self.computer_state(body["since"].as_u64()),
            "workspace" => return self.computer_workspace(&text("chat")),
            // The pointers and the companions to choose from.
            "looks" => return json!({ "ok": true, "looks": crate::computer::stage::looks() }),
            "send" => computer_send(&self.state, &self.jobs, text("text"), attach::parse_incoming(body["attachments"].clone())),
            // The user left the window. That it is open is known from its asking for the state.
            "closed" => {
                if let Ok(state) = self.state.lock() {
                    state.keeper.window(false);
                }
                Ok(())
            }
            "stop" => {
                let chat = self.state.lock().ok().and_then(|guard| guard.desk.as_ref().map(|one| one.meta.id.clone()));
                chat.iter().for_each(|chat| self.cancel_chat(chat));
                Ok(())
            }
            "new" => self.computer_change(|state| {
                state.leave_desk();
                Ok(())
            }),
            "open" => self.computer_change(|state| {
                let Some(chat) = state.store.load_task(&text("id")) else { return Err(String::from("That task is not there any more")) };
                state.leave_desk();
                state.live_mut(&chat.meta.id).ctx_used = chat.meta.context_used;
                state.desk = Some(chat);
                Ok(())
            }),
            "remove" => self.computer_change(|state| {
                let id = text("id");
                if state.is_desk(&id) {
                    state.leave_desk();
                }
                state.remove_desk_task(&id);
                Ok(())
            }),
            "set" => self.computer_set(&body["settings"]),
            "clear" => {
                let keeper = self.state.lock().ok().map(|guard| guard.keeper.clone());
                // A call may hold the desktop for a while.
                std::thread::spawn(move || keeper.iter().for_each(|keeper| keeper.clear_marks()));
                Ok(())
            }
            "fetch" => self.computer_fetch(body["what"] == files::VOICE),
            "voice" => self.computer_voice(body["on"].as_bool().unwrap_or(false)),
            "close_workspace" => {
                let keeper = self.state.lock().ok().map(|guard| guard.keeper.clone());
                keeper.iter().for_each(|keeper| keeper.close_private(&text("chat")));
                self.computer_touch();
                Ok(())
            }
            "at_login" => crate::computer::login::set(body["on"].as_bool().unwrap_or(false)),
            _ => Err(String::from("The window asked for something the program does not know")),
        };
        match answer {
            Ok(()) => json!({ "ok": true }),
            Err(why) => json!({ "ok": false, "status": why }),
        }
    }

    fn computer_touch(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.touch();
        }
    }

    fn computer_change(&self, change: impl FnOnce(&mut State) -> Result<(), String>) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "The program is busy")?;
        if state.desk_works() {
            return Err(String::from("The task is still running. Stop it first"));
        }
        let made = change(&mut state);
        state.touch();
        made
    }

    fn computer_set(&self, wanted: &Value) -> Result<(), String> {
        let (keeper, settings) = {
            let mut state = self.state.lock().map_err(|_| "The program is busy")?;
            let mut all = serde_json::to_value(&state.cfg.computer).map_err(|e| e.to_string())?;
            for (name, value) in wanted.as_object().into_iter().flatten() {
                if all.get(name).is_none() {
                    return Err(format!("There is no setting “{name}”"));
                }
                all[name] = value.clone();
            }
            let settings: Settings = serde_json::from_value(all).map_err(|_| "That is not a value this setting can have")?;
            state.cfg.computer = settings.tidy();
            if !state.cfg.computer.voice {
                state.voice = None;
            }
            config::save(&state.cfg).map_err(|e| format!("The settings were not saved: {e}"))?;
            state.touch();
            (state.keeper.clone(), state.cfg.computer.clone())
        };
        std::thread::spawn(move || keeper.taste(&settings));
        Ok(())
    }

    /// Opens the microphone, or closes it. What is said goes to the chat of the window like a written message.
    /// What the user types at the companion on their screen is a message like one from the window.
    pub(super) fn hear_the_companion(state: &Arc<Mutex<State>>, jobs: &Sender<Job>) {
        let (weak, jobs) = (Arc::downgrade(state), Mutex::new(jobs.clone()));
        let said = move |text: String| {
            let state = weak.upgrade().ok_or("The program is closing")?;
            let jobs = jobs.lock().map_err(|_| "The program is closing")?.clone();
            let sent = computer_send(&state, &jobs, text, Vec::new());
            if let Ok(mut guard) = state.lock() {
                if let Err(why) = &sent {
                    guard.set_status(why);
                }
                guard.touch();
            }
            sent
        };
        if let Ok(guard) = state.lock() {
            guard.keeper.tells(Arc::new(said));
        }
    }

    fn computer_voice(&self, on: bool) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "The program is busy")?;
        let keeper = state.keeper.clone();
        // One that failed is opened anew.
        state.voice = None;
        state.touch();
        if !on {
            drop(state);
            keeper.hears(false, false);
            return Ok(());
        }
        if !state.computer_use_available || !state.cfg.computer.voice {
            return Err(String::from("The voice is switched off in the settings of this window"));
        }
        if files::state(files::VOICE) != files::State::Ready {
            return Err(String::from("The speech recognition is not downloaded yet. The button for it is in the settings of this window, under Voice"));
        }
        let (weak, jobs) = (Arc::downgrade(&self.state), self.jobs.clone());
        let said = {
            let weak = weak.clone();
            move |text: String| {
                let Some(state) = weak.upgrade() else { return };
                if let Err(why) = computer_send(&state, &jobs, text, Vec::new()) {
                    if let Ok(mut guard) = state.lock() {
                        guard.set_status(&why);
                    }
                }
            }
        };
        let changed = move |now: &Now| {
            let Some(state) = weak.upgrade() else { return };
            if let Ok(mut guard) = state.lock() {
                guard.touch();
            }
            keeper.hears(!matches!(now, Now::Off | Now::Failed(_)), *now == Now::Hearing);
        };
        state.voice = Some(Voice::open(said, changed));
        Ok(())
    }

    fn computer_fetch(&self, voice: bool) -> Result<(), String> {
        let letters = if voice { files::VOICE.to_string() } else { self.state.lock().map_err(|_| "The program is busy")?.cfg.computer.letters.clone() };
        let state = self.state.clone();
        files::fetch(&letters, move || {
            if let Ok(mut guard) = state.lock() {
                guard.touch();
            }
        });
        self.computer_touch();
        Ok(())
    }

    fn computer_workspace(&self, chat: &str) -> Value {
        let (keeper, design) = match self.state.lock() {
            Ok(guard) => (guard.keeper.clone(), guard.cfg.computer.pointer.clone()),
            Err(_) => return json!({ "ok": false }),
        };
        match keeper.picture(chat, &design) {
            None => json!({ "ok": true, "open": false }),
            Some(Err(why)) => json!({ "ok": true, "open": true, "problem": why }),
            Some(Ok(picture)) => {
                let doing = keeper.rooms().into_iter().find(|(one, _)| one == chat).map(|(_, doing)| doing).unwrap_or_default();
                json!({ "ok": true, "open": true, "objective": doing, "picture": shots::address(&picture, 78).unwrap_or_default() })
            }
        }
    }

    /// The state of the window: its settings and status, its conversation, the earlier tasks.
    fn computer_state(&self, since: Option<u64>) -> Value {
        let Ok(mut state) = self.state.lock() else { return json!({ "ok": false }) };
        if state.computer_use_available {
            state.keeper.window(true);
        }
        let settings = state.cfg.computer.clone();
        let fetched = |kind: &str| match files::state(kind) {
            files::State::Missing => json!({ "state": "missing" }),
            files::State::Coming(done, all) => json!({ "state": "coming", "done": done, "all": all }),
            files::State::Ready => json!({ "state": "ready" }),
            files::State::Failed(why) => json!({ "state": "failed", "why": why }),
        };
        let voice = state.voice.as_ref().map(Voice::now).unwrap_or_default().told();
        let desk = state.desk.as_ref().map(|one| one.meta.id.clone()).unwrap_or_default();
        let model = state.model();
        let seen = state.keeper.seen();
        let tasks: Vec<Value> = state.desk_tasks().into_iter().filter(|one| one["id"] != desk).collect();
        let mut snap = state.snap_of(&desk);
        snap.chat_display = String::from(config::CORPORATE_DISPLAY);
        let waiting: Vec<String> = state.queue_of(&desk).map(|list| list.now.iter().map(|one| one.text.clone()).collect()).unwrap_or_default();
        let sees = if desk.is_empty() { model.as_ref().is_some_and(|m| state.model_settings_of(&m.id()).vision && llama::find_mmproj(&m.path).is_some()) } else { state.pictures_can_go_in(&desk) };
        let works = state.desk_works();
        drop(state);
        json!({
            "ok": true,
            "settings": settings,
            "folder": settings.picture_folder().display().to_string(),
            "recognition": fetched(&settings.letters),
            "recognition_bytes": files::size(&settings.letters),
            "voice": voice,
            "speech": fetched(files::VOICE),
            "speech_bytes": files::size(files::VOICE),
            "system": std::env::consts::OS,
            "model": model.map(|one| one.name).unwrap_or_default(),
            "sees": sees,
            "working": works,
            "waiting": waiting,
            "open": seen.open,
            "objective": seen.objective,
            "input": seen.input,
            "own_pointer": seen.own_pointer,
            "problem": seen.problem,
            "windows": seen.windows,
            "at_login": crate::computer::login::is_on(),
            "tasks": tasks,
            "id": desk,
            "chat": (!desk.is_empty()).then(|| crate::web::state(&snap, since)),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A model that says what `script.json` has for each of its turns.
    const SERVER: &str = r#"#!/usr/bin/env python3
import json, os, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
ROOM = os.path.dirname(os.path.abspath(__file__))
if '--port' not in sys.argv:
    print('version: 1'); sys.exit(0)
def arg(name):
    return int(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else 1
class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.0'
    def log_message(self, *a): pass
    def give(self, what):
        body = json.dumps(what).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_GET(self):
        self.give({'default_generation_settings': {'n_ctx': 32768}, 'total_slots': arg('-np')} if self.path == '/props' else [] if self.path == '/slots' else {'status': 'ok'})
    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers['Content-Length'] or 0)) or b'{}')
        if self.path == '/tokenize':
            return self.give({'tokens': list(range(len(str(asked.get('content', ''))) // 4))})
        if self.path == '/apply-template':
            return self.give({'prompt': json.dumps(asked.get('messages', []))})
        if self.path != '/v1/chat/completions':
            return self.give({})
        with open(ROOM + '/asked.jsonl', 'a') as log:
            log.write(json.dumps(asked) + '\n')
        turn = sum(1 for _ in open(ROOM + '/asked.jsonl')) - 1
        script = json.load(open(ROOM + '/script.json'))
        step = script[min(turn, len(script) - 1)]
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        delta = {'content': step} if isinstance(step, str) else {'tool_calls': [{'index': n, 'id': 'c%d_%d' % (turn, n), 'type': 'function',
            'function': {'name': one[0], 'arguments': json.dumps(one[1])}} for n, one in enumerate(step)]}
        for piece in [{'choices': [{'index': 0, 'delta': delta}]}, {'choices': [{'index': 0, 'delta': {}, 'finish_reason': 'stop' if isinstance(step, str) else 'tool_calls'}]},
                      {'choices': [], 'usage': {'prompt_tokens': 200, 'completion_tokens': 5}}]:
            self.wfile.write(('data: ' + json.dumps(piece) + '\n\n').encode())
        self.wfile.write(b'data: [DONE]\n\n')
__import__('socket').getfqdn = lambda *name: 'localhost'
ThreadingHTTPServer(('127.0.0.1', int(sys.argv[sys.argv.index('--port') + 1])), Handler).serve_forever()
"#;

    /// Something to draw on lies over the desktop as long as this is held.
    struct OnStage;
    impl OnStage {
        fn set() -> OnStage {
            crate::computer::pretend::STAGE.store(true, Ordering::Relaxed);
            OnStage
        }
    }
    impl Drop for OnStage {
        fn drop(&mut self) {
            crate::computer::pretend::STAGE.store(false, Ordering::Relaxed);
        }
    }

    /// The state once nothing works any more.
    fn quiet(engine: &Engine, room: &Path, asks: usize) -> Value {
        let until = Instant::now() + Duration::from_secs(40);
        loop {
            let state = ask(engine, json!({ "op": "state" }));
            if state["working"] == false && asked(room).len() >= asks {
                // Nothing more is asked for behind it.
                std::thread::sleep(Duration::from_millis(400));
                assert_eq!(asked(room).len(), asks);
                return state;
            }
            assert!(Instant::now() < until, "{} asks, {state:#}", asked(room).len());
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// (tool, heading, answer) of every step, and the words of the model that stand in the window.
    fn steps(state: &Value) -> (Vec<(String, String, String)>, Vec<String>) {
        let all = state["chat"]["messages"].as_array().unwrap();
        let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
        let made = all.iter().filter(|one| one["role"] == "Tool").map(|one| (text(one, "tool_name"), text(one, "body"), text(one, "tool"))).collect();
        (made, all.iter().filter(|one| one["role"] == "Assistant").map(|one| text(one, "body")).filter(|body| !body.is_empty()).collect())
    }

    fn on_the_screen(engine: &Engine) -> Option<String> {
        let keeper = engine.state.lock().unwrap().keeper.clone();
        let said = keeper.said();
        said
    }

    // The user looks at the screen: what the model says stands there, whether it used the tool for it or not.
    #[test]
    fn what_the_model_says_stands_on_the_screen_and_not_in_the_window() {
        let _guard = config::test_turn();
        let _stage = OnStage::set();
        let script = json!([
            [["pc_open", { "program": "clock" }]],
            [["pc_note", { "text": "The clock is open.", "done": true }]],
            "## It is **half past nine**.",
            [["pc_note", { "text": "Which note?", "done": true }]]
        ]);
        let Some((engine, room)) = engine("speaks", script) else { return };
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Open the clock" }))["ok"], true);
        // Its last words end the turn: nothing is asked behind them.
        let state = quiet(&engine, &room, 2);
        let (made, words) = steps(&state);
        assert!(words.is_empty(), "{words:?}");
        assert_eq!((made[1].0.as_str(), made[1].1.as_str()), ("pc_note", "On the screen: The clock is open."));
        assert_eq!(on_the_screen(&engine).as_deref(), Some("The clock is open."));
        let head = asked(&room)[0]["messages"][0]["content"].to_string();
        assert!(head.contains("Never answer in plain text") && !head.contains(END_MARKER), "{head}");

        // An answer in the old way goes to the screen as well, without the signs of a formatted text.
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "How late is it?" }))["ok"], true);
        let state = quiet(&engine, &room, 3);
        let (made, words) = steps(&state);
        assert!(words.is_empty() && made.last().unwrap().0 == "pc_note", "{made:?} {words:?}");
        assert_eq!(on_the_screen(&engine).as_deref(), Some("It is half past nine."));
        // The model reads of it as of a call it made, so it learns the way.
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Read the note" }))["ok"], true);
        quiet(&engine, &room, 4);
        let told = asked(&room)[3]["messages"].as_array().unwrap().clone();
        let call = told.iter().rev().find(|one| one["role"] == "assistant").unwrap();
        assert!(call["content"].is_null() && call["tool_calls"][0]["function"]["name"] == "pc_note" && call["tool_calls"][0]["function"]["arguments"].as_str().unwrap().contains("\"done\":true"), "{call:#}");
        assert_eq!(on_the_screen(&engine).as_deref(), Some("Which note?"));
        // A new task begins without them.
        assert_eq!(ask(&engine, json!({ "op": "new" }))["ok"], true);
        assert_eq!(on_the_screen(&engine), None);
    }

    // The box at the companion: what is typed there is a message, and the window is not needed for it.
    #[test]
    fn what_is_typed_at_the_companion_is_sent_like_a_message_of_the_window() {
        use crate::computer::overlay::Typed;
        use crate::computer::pretend::TYPED;
        let _guard = config::test_turn();
        let _stage = OnStage::set();
        let script = json!([
            [["pc_note", { "text": "Which note?", "done": true }]],
            [["pc_note", { "text": "The blue one it is.", "done": true }]],
        ]);
        let Some((engine, room)) = engine("typed-at-it", script) else { return };
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Read the note" }))["ok"], true);
        quiet(&engine, &room, 1);
        let keeper = engine.state.lock().unwrap().keeper.clone();
        let write = |words: &str| {
            keeper.type_to_it();
            *TYPED.lock().unwrap() = vec![Typed::Text(words.into()), Typed::Key { name: "enter", word: false, shift: false }];
        };
        write("The blue one");
        let state = quiet(&engine, &room, 2);
        let told = asked(&room)[1]["messages"].as_array().unwrap().last().unwrap()["content"].to_string();
        assert!(told.contains("The blue one"), "{told}");
        assert_eq!(on_the_screen(&engine).as_deref(), Some("The blue one it is."), "{state:#}");
        // One that cannot be sent says why, and the model is asked nothing.
        write("/plan the day");
        let until = Instant::now() + Duration::from_secs(10);
        while !engine.state.lock().unwrap().status.contains("only /summarise") {
            assert!(Instant::now() < until, "{}", engine.state.lock().unwrap().status);
            std::thread::sleep(Duration::from_millis(30));
        }
        quiet(&engine, &room, 2);
    }

    // With the check for whole answers on, words alone may be a pause in the middle of the work.
    #[test]
    fn words_alone_are_asked_about_once_and_a_failed_step_is_no_end() {
        let _guard = config::test_turn();
        let _stage = OnStage::set();
        let script = json!([
            "Let me open it.",
            [["pc_open", { "program": "clock" }]],
            [["pc_click", { "target": "Nowhere" }], ["pc_note", { "text": "Clicked it.", "done": true }]],
            "I cannot find it.",
            "I cannot find it.",
            "Never said."
        ]);
        let Some((engine, room)) = engine("pauses", script) else { return };
        engine.state.lock().unwrap().cfg.chat_end_marker = true;
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Open the clock" }))["ok"], true);
        let state = quiet(&engine, &room, 5);
        let (made, words) = steps(&state);
        assert!(words.is_empty(), "{words:?}");
        assert!(made[0].2.contains("call pc_note with done: true") && !made.last().unwrap().2.contains("done: true"), "{made:#?}");
        let names: Vec<&str> = made.iter().map(|one| one.0.as_str()).collect();
        assert_eq!(names, ["pc_note", "pc_open", "pc_click", "pc_note", "pc_note", "pc_note"]);
        assert_eq!(on_the_screen(&engine).as_deref(), Some("I cannot find it."));
        assert!(!asked(&room)[0]["messages"][0]["content"].as_str().unwrap().contains(END_MARKER));
    }

    // Asked whether that was all, a model may say nothing at all.
    #[test]
    fn silence_after_the_last_words_is_the_end() {
        let _guard = config::test_turn();
        let _stage = OnStage::set();
        let Some((engine, room)) = engine("silence", json!([[["pc_note", { "text": "Four." }]], "", "Never said."])) else { return };
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "What is 2+2?" }))["ok"], true);
        let state = quiet(&engine, &room, 2);
        assert_eq!(steps(&state).1, Vec::<String>::new(), "{state:#}");
        assert_eq!(on_the_screen(&engine).as_deref(), Some("Four."));
    }

    fn engine(name: &str, script: Value) -> Option<(Engine, PathBuf)> {
        std::process::Command::new("python3").arg("--version").output().ok()?;
        crate::engine::tests::setup();
        let room = std::env::current_dir().unwrap().join("uidata/fake-desk").join(name);
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(room.join("models")).unwrap();
        std::fs::write(room.join("llama-server"), SERVER).unwrap();
        std::fs::set_permissions(room.join("llama-server"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(room.join("models/tiny.gguf"), b"GGUF").unwrap();
        std::fs::write(room.join("script.json"), script.to_string()).unwrap();
        let mut cfg = Config { chat_end_marker: false, llama_dir: room.display().to_string(), models_dir: room.join("models").display().to_string(), ..Config::default() };
        // The files of the text recognition are not fetched by a test.
        cfg.computer.recognition = false;
        Some((Engine::start(cfg), room))
    }

    fn ask(engine: &Engine, body: Value) -> Value {
        engine.computer(&body)
    }

    fn rest(engine: &Engine) -> Value {
        let until = Instant::now() + Duration::from_secs(40);
        loop {
            let state = ask(engine, json!({ "op": "state" }));
            let done = state["working"] == false && state["chat"]["messages"].as_array().is_some_and(|all| all.last().is_some_and(|one| one["role"] == "Assistant" && one["body"] != ""));
            if done || Instant::now() > until {
                assert!(done, "{state:#}");
                return state;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    fn asked(room: &Path) -> Vec<Value> {
        std::fs::read_to_string(room.join("asked.jsonl")).unwrap_or_default().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    // From a message to the click and back, in the conversation of the window alone.
    #[test]
    fn a_task_of_the_window_works_on_the_desktop() {
        let _guard = config::test_turn();
        let script = json!([
            [["pc_objective", { "text": "Write the note" }], ["pc_list", {}], ["pc_click", { "target": "Note" }], ["pc_type", { "text": "Buy apples" }]],
            [["pc_click", { "target": "Nowhere" }], ["pc_type", { "text": "lost" }]],
            [["pc_click", { "target": "Save" }]],
            [["run_terminal", { "command": "echo out" }]],
            "The note is saved."
        ]);
        let Some((engine, room)) = engine("task", script) else { return };
        let before = engine.snapshot().chat_id.clone();
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Write down: buy apples" }))["ok"], true);
        let state = rest(&engine);
        let said: Vec<(String, String, bool)> = state["chat"]["messages"].as_array().unwrap().iter()
            .map(|one| (one["tool_name"].as_str().unwrap().to_string(), one["tool"].as_str().unwrap().to_string(), one["failed"] == true)).collect();
        let named = |name: &str, nth: usize| said.iter().filter(|one| one.0 == name).nth(nth).unwrap_or_else(|| panic!("{name} {nth}: {said:#?}"));
        assert!(!named("pc_click", 0).2 && !named("pc_type", 0).2);
        // What changed is told once, behind the last call of the step, and without the fence for the user.
        assert!(named("pc_type", 0).1.contains("Buy apples") && !named("pc_type", 0).1.contains("<screen>"), "{said:#?}");
        // A click that missed takes the typing behind it along.
        assert!(named("pc_click", 1).2 && named("pc_type", 1).1.starts_with("Not done"), "{said:#?}");
        assert!(named("pc_click", 2).1.contains("Saved: Buy apples"), "{said:#?}");
        assert!(!said.iter().any(|one| one.1.contains("out\n") && !one.2), "no terminal in the window: {said:#?}");
        assert_eq!((state["objective"].as_str(), state["chat"]["chatting"]["corporate"].as_bool()), (Some("Write the note"), Some(true)));
        // The heading names the thing, not its number.
        let heads: Vec<String> = state["chat"]["messages"].as_array().unwrap().iter().filter_map(|one| one["activity"]["head"].as_str().map(str::to_string)).collect();
        assert!(["Objective: Write the note", "Clicked button Save", "Read the desktop"].iter().all(|one| heads.iter().any(|head| head == one)), "{heads:?}");
        // The model has the tools of the desktop and its own head, and nothing of the user's chats.
        let first = &asked(&room)[0];
        let names: Vec<&str> = first["tools"].as_array().unwrap().iter().map(|one| one["function"]["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"pc_note") && names.contains(&"pc_screen") && names.iter().all(|one| one.starts_with("pc_")) && !names.contains(&"pc_look"), "{names:?}");
        let head = first["messages"][0]["content"].as_str().unwrap();
        // It is told nothing of tools it does not have.
        let own = crate::store::ToolSwitches::default();
        assert!(own.title && own.progress, "a chat is told of these");
        for word in ["name_chat", "CHAT NAME", "progress list", "view_images", "subchat", "mockup", "run_terminal"] {
            assert!(!head.contains(word), "{word}: {head}");
        }
        assert!(head.contains("You are the computer use of Autumn Natter") && head.contains("There are 2 screens: 1 (1280×800, main); 2 (1920×1080)"), "{head}");
        // It is no chat of the side bar, and the open chat is the one that was open.
        assert_eq!(engine.snapshot().chat_id, before);
        let id = state["id"].as_str().unwrap().to_string();
        {
            let guard = engine.state.lock().unwrap();
            assert!(guard.store.load_chat(&id).is_none() && guard.store.list_chats("").is_empty());
            let mut found = 0;
            guard.store.each_chat(|_| found += 1);
            assert_eq!(found, 0, "the search of the chats does not read it");
        }

        // A new task leaves it among the earlier ones, from where it opens again.
        assert_eq!(ask(&engine, json!({ "op": "new" }))["ok"], true);
        let state = ask(&engine, json!({ "op": "state" }));
        assert!(state["chat"].is_null());
        assert_eq!(state["objective"], "", "it belongs to the task that was left");
        assert_eq!(state["tasks"][0]["id"], id.as_str());
        assert_eq!(ask(&engine, json!({ "op": "open", "id": id }))["ok"], true);
        assert_eq!(ask(&engine, json!({ "op": "state" }))["chat"]["messages"].as_array().unwrap().len(), said.len());
        assert_eq!(ask(&engine, json!({ "op": "remove", "id": id }))["ok"], true);
        let state = ask(&engine, json!({ "op": "state" }));
        assert!(state["chat"].is_null() && state["tasks"].as_array().unwrap().is_empty(), "{state:#}");
        assert!(!config::paths().data.join("work").join(&id).exists());
    }

    // A call that arrives as words, with a tag the model got wrong, is asked for again and not shown.
    #[test]
    fn a_call_nobody_could_read_is_asked_for_again() {
        let _guard = config::test_turn();
        let wrong = "Opening it now.\n\n<function pc_open>clock\n</function>\n</tool_call>";
        let script = json!([wrong, [["pc_open", { "program": "clock" }]], "The clock is open.", wrong, wrong, wrong, "Never said."]);
        let Some((engine, room)) = engine("unread", script) else { return };
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Open the clock" }))["ok"], true);
        let until = Instant::now() + Duration::from_secs(40);
        while asked(&room).len() < 3 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(40));
        }
        let state = rest(&engine);
        let said: Vec<&str> = state["chat"]["messages"].as_array().unwrap().iter().filter(|one| one["role"] == "Assistant").map(|one| one["body"].as_str().unwrap()).collect();
        assert_eq!(said, ["Opening it now.", "The clock is open."]);
        let last = asked(&room)[1]["messages"].as_array().unwrap().last().unwrap()["content"].to_string();
        assert!(last.contains("a call of pc_open that could not be read") && last.contains("Make the call again"), "{last}");
        // One that never learns it is not asked for ever: its words are shown as they are.
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Again" }))["ok"], true);
        while asked(&room).len() < 6 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(40));
        }
        let state = rest(&engine);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(asked(&room).len(), 6);
        assert!(state["chat"]["messages"].as_array().unwrap().last().unwrap()["body"].as_str().unwrap().contains("clock"), "{state:#}");
    }

    // The user stops it, and a message that is written meanwhile ends a wait.
    #[test]
    fn a_wait_ends_when_the_user_writes_or_stops() {
        let _guard = config::test_turn();
        let script = json!([[["pc_wait", { "ms": 60000 }]], "I read it.", [["pc_wait", { "ms": 60000 }], ["pc_click", { "target": "Save" }]], "Never said."]);
        let Some((engine, room)) = engine("wait", script) else { return };
        let waits = |many: usize| {
            let until = Instant::now() + Duration::from_secs(30);
            while Instant::now() < until {
                let state = ask(&engine, json!({ "op": "state" }));
                let running = state["chat"]["messages"].as_array().into_iter().flatten().filter(|one| one["tool_name"] == "pc_wait").count();
                if running == many && state["working"] == true && state["open"] == true {
                    std::thread::sleep(Duration::from_millis(300));
                    return;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            panic!("it never waited");
        };
        ask(&engine, json!({ "op": "send", "text": "Wait for it" }));
        waits(1);
        let began = Instant::now();
        assert_eq!(ask(&engine, json!({ "op": "new" }))["ok"], false, "a task that runs is not left");
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Never mind the wait" }))["ok"], true);
        rest(&engine);
        assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
        assert!(asked(&room)[1].to_string().contains("Never mind the wait"));

        ask(&engine, json!({ "op": "send", "text": "Again" }));
        waits(2);
        let began = Instant::now();
        ask(&engine, json!({ "op": "stop" }));
        while ask(&engine, json!({ "op": "state" }))["working"] == true {
            assert!(began.elapsed() < Duration::from_secs(10), "it goes on");
            std::thread::sleep(Duration::from_millis(40));
        }
        let state = ask(&engine, json!({ "op": "state" }));
        let clicked = state["chat"]["messages"].as_array().unwrap().iter().any(|one| one["tool_name"] == "pc_click" && one["failed"] != true);
        assert!(!clicked, "{state:#}");
        assert_eq!(asked(&room).len(), 3, "the model is not asked again after a stop");
    }

    // The desktop stays open from one task to the next, and so does the companion with its button.
    #[test]
    fn the_button_at_the_companion_stops_the_task_that_runs_and_not_the_one_before() {
        use crate::computer::{pretend::PRESSED, stage::COMPANION};
        let _guard = config::test_turn();
        let _stage = OnStage::set();
        let script = json!([[["pc_note", { "text": "Done.", "done": true }]], [["pc_wait", { "ms": 60000 }]], [["pc_note", { "text": "Never said.", "done": true }]]]);
        let Some((engine, room)) = engine("stop-at-it", script) else { return };
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Open the clock" }))["ok"], true);
        quiet(&engine, &room, 1);
        assert_eq!(ask(&engine, json!({ "op": "new" }))["ok"], true);
        assert_eq!(ask(&engine, json!({ "op": "send", "text": "Wait for it" }))["ok"], true);
        let until = Instant::now() + Duration::from_secs(30);
        while asked(&room).len() < 2 {
            assert!(Instant::now() < until, "the second task never began");
            std::thread::sleep(Duration::from_millis(40));
        }
        std::thread::sleep(Duration::from_millis(500));
        let began = Instant::now();
        PRESSED.lock().unwrap().push(COMPANION);
        while ask(&engine, json!({ "op": "state" }))["working"] == true {
            assert!(began.elapsed() < Duration::from_secs(10), "it goes on");
            std::thread::sleep(Duration::from_millis(40));
        }
        assert_eq!(asked(&room).len(), 2, "the model is not asked again after a stop");
    }

    // A window that a command in the sandbox opens is read and clicked in the private workspace, and
    // the workspace is no way out of the sandbox. Needs sway, bubblewrap, zenity and busctl.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_in_the_sandbox_opens_its_window_in_the_workspace() {
        let here = |name: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|dir| dir.join(name).is_file());
        if !["sway", "bwrap", "zenity", "busctl"].iter().all(|name| here(name)) || tools::jail_check().is_err() {
            eprintln!("left out: sway, bubblewrap, zenity or busctl is missing");
            return;
        }
        let _guard = config::test_turn();
        let escape = "busctl --address=\"$DBUS_SESSION_BUS_ADDRESS\" call org.freedesktop.Flatpak /org/freedesktop/Flatpak/Development org.freedesktop.Flatpak.Development HostCommand 2>&1; ls \"$XDG_RUNTIME_DIR\"; echo swaysock:$SWAYSOCK";
        let script = json!([
            [["run_terminal", { "command": "zenity --info --title=Greeting --text='Hello from the terminal' && echo closed", "background": true }]],
            [["pc_wait", { "until": "Hello from the terminal", "ms": 15000 }]],
            [["run_terminal", { "command": escape }]],
            [["pc_click", { "target": "OK" }]],
            "It works."
        ]);
        let Some((engine, room)) = engine("workspace", script) else { return };
        engine.new_chat();
        engine.set_code(true);
        engine.set_sandbox(true);
        engine.set_tool_switch("commands", true);
        engine.set_tool_switch("computer_use", true);
        assert!(engine.prompt(String::from("Greet me"), Vec::new()));
        let until = Instant::now() + Duration::from_secs(60);
        let done = |snap: &Snap| !snap.generating && snap.messages.last().is_some_and(|one| one.role == "Assistant" && one.body.contains("It works."));
        while !done(&engine.snapshot()) {
            assert!(Instant::now() < until, "{:#?}", engine.snapshot().messages.iter().map(|m| (&m.tool_name, &m.tool)).collect::<Vec<_>>());
            std::thread::sleep(Duration::from_millis(50));
        }
        let snap = engine.snapshot();
        let chat = snap.chat_id.clone();
        let said: Vec<(&str, &str, bool)> = snap.messages.iter().filter(|one| one.role == "Tool").map(|one| (one.tool_name.as_str(), one.tool.as_str(), one.failed)).collect();
        let tried = said.iter().filter(|one| one.0 == "run_terminal").nth(1).unwrap().1;
        assert!(tried.contains("not provided by any") || tried.contains("ServiceUnknown") || tried.contains("not activatable"), "{said:#?}");
        let sockets: Vec<&str> = tried.lines().filter(|line| ["bus", "a11y"].contains(line) || line.starts_with("wayland-")).collect();
        assert!(sockets.len() == 3 && !tried.contains("sway-ipc") && tried.contains("swaysock:\n") | tried.ends_with("swaysock:"), "{tried}");
        let clicked = said.iter().find(|one| one.0 == "pc_click").unwrap();
        assert!(!clicked.2, "{said:#?}");
        // The user sees the workspace in the side bar.
        let picture = ask(&engine, json!({ "op": "workspace", "chat": chat }));
        assert!(picture["picture"].as_str().is_some_and(|one| one.starts_with("data:image/jpeg;base64,")), "{picture}");
        assert_eq!(snap.desk.rooms, [chat.clone()]);
        // The model reads how the workspace is used, and has none of the tools of the user's desktop.
        let first = &asked(&room)[0];
        assert!(first["messages"][0]["content"].as_str().unwrap().contains("You have a private workspace"));
        assert!(!first["tools"].as_array().unwrap().iter().any(|one| one["function"]["name"] == "pc_note"));
        // Switched off, it is gone.
        engine.set_tool_switch("computer_use", false);
        assert_eq!(ask(&engine, json!({ "op": "workspace", "chat": chat }))["open"], false);
    }

    #[test]
    fn only_calls_that_change_something_ask_for_the_changes() {
        let call = |name: &str| ToolCall { id: String::new(), name: name.into(), arguments: String::new() };
        let all = [call("pc_click"), call("pc_type"), call("pc_objective"), call("pc_note")];
        assert_eq!(last_telling(&all.iter().collect::<Vec<_>>()), Some(1));
        assert_eq!(last_telling(&[&all[2], &all[3]]), None);
    }
}

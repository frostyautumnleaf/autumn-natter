//! What reaches an answer while it is on its way: a message the user sends without waiting for the
//! end of it, and the results of commands that went on in the background.
//!
//! Both go in at the beginning of a step, see `take_in`. A message that finds the model thinking has
//! the thinking cut short, so the model reads it at once; words and calls that are being written are
//! let come to their end. What is left when the answer ends begins the next one: the message as a
//! message of its own, a result as a turn with nothing of the user in it (`chats_to_wake`).

use super::*;
use crate::background::{self, Run, Task};

/// A command that was not asked to go to the background gets this long to end before a message of the
/// user puts it there, so the quick ones stay what they are.
const LEAST_RUN: Duration = Duration::from_millis(1500);

/// A command that was asked to run in the background is watched for this long, so one that fails at
/// once is answered at once.
const SETTLE: Duration = Duration::from_millis(1200);

/// What the program does to end the commands when it closes.
pub(super) const TASKS_CLOSE: Duration = Duration::from_secs(2);

/// A command in the background, as a page is given it.
#[derive(Clone, Debug)]
pub struct TaskRow {
    pub id: String,
    pub message: String,
    pub command: String,
    pub elapsed_ms: u64,
}

/// Whether a result that comes after the answer begins another. A subchat and a player have handed in
/// their work by then.
fn woken(chat: &Chat) -> bool {
    chat.meta.subchat.is_none() && chat.meta.player.is_none()
}

fn whole_folder() -> crate::changes::Touch {
    crate::changes::Touch::Command { text: String::new(), outside: false }
}

impl State {
    // ---- messages that do not wait for the end of the answer

    pub(super) fn now_waits(&self, chat: &str) -> bool {
        self.queue_of(chat).is_some_and(|one| !one.now.is_empty())
    }

    pub(super) fn say_now_in(&mut self, chat: &str, text: String, files: Vec<attach::Incoming>) {
        let Some(list) = self.queue_mut(chat) else { return };
        list.seq += 1;
        let id = list.seq;
        list.now.push(QueueItem { id, text, files, matches: String::new(), ready: false });
        self.live_mut(chat).quiet = false;
        self.touch();
    }

    fn take_now(&mut self, chat: &str, all: bool) -> Vec<QueueItem> {
        let Some(at) = self.queues.iter().position(|one| one.chat == chat) else { return Vec::new() };
        let list = &mut self.queues[at];
        let many = if all { list.now.len() } else { list.now.len().min(1) };
        let taken: Vec<QueueItem> = list.now.drain(..many).collect();
        if list.is_empty() {
            self.queues.remove(at);
        }
        if !taken.is_empty() {
            self.touch();
        }
        taken
    }

    /// The first message that came too late for the answer that has just ended, ready to be sent. One
    /// that cannot be sent goes to the head of the waiting list, where the user finds it.
    pub(super) fn left_over(&mut self, chat: &str) -> Option<SentMessage> {
        let item = self.take_now(chat, false).pop()?;
        if self.sendable_in(chat).is_none() {
            if let Some(mut sent) = Engine::prepare_message_in(self, chat, item.text.clone(), item.files.clone()) {
                sent.queued = Some(Box::new(item));
                return Some(sent);
            }
        }
        self.queue_put_head_in(chat, item);
        None
    }

    // ---- commands in the background

    pub(super) fn tasks_run(&self, chat: &str) -> bool {
        self.tasks.iter().any(|one| one.chat == chat)
    }

    pub(super) fn task_rows(&self, chat: &str) -> Vec<TaskRow> {
        self.tasks
            .iter()
            .filter(|one| one.chat == chat && one.run.ended().is_none())
            .map(|one| TaskRow {
                id: one.id.clone(),
                message: one.message.clone(),
                command: one.command.clone(),
                elapsed_ms: one.run.watch.elapsed().as_millis() as u64,
            })
            .collect()
    }

    /// Put a running command among the tasks of its chat, and give back what it is called.
    fn keep_running(&mut self, chat: &str, message: &str, command: &str, sandbox: bool, run: Run) -> Option<(String, String)> {
        let Some(one) = self.chat_of_mut(chat) else {
            run.watch.stop_now();
            return None;
        };
        one.meta.tasks_made += 1;
        let id = format!("t{}", one.meta.tasks_made);
        if let Some(message) = one.messages.iter_mut().find(|one| one.id == message) {
            message.task = id.clone();
        }
        run.watch.no_limit();
        let mut task = Task {
            id: id.clone(),
            chat: chat.to_string(),
            command: command.to_string(),
            message: message.to_string(),
            sandbox,
            run,
            read: [0, 0],
            stopped: None,
        };
        let printed = task.fresh();
        self.tasks.push(task);
        if let Some(block) = corporate::find_mut(&mut self.live_mut(chat).live_work, message) {
            block.reading = false;
            block.done_head = format!("{} in the background", block.head);
        }
        self.touch();
        Some((id, printed))
    }

    /// Stop the commands of a chat that is going away, or of messages that are not in it any more.
    pub(super) fn drop_tasks(&mut self, chat: &str, lost_only: bool) {
        let kept: std::collections::HashSet<String> = match self.chat_of(chat) {
            Some(one) if lost_only => one.messages.iter().filter(|m| !m.task.is_empty()).map(|m| m.id.clone()).collect(),
            _ => Default::default(),
        };
        self.tasks.retain(|one| {
            let stays = one.chat != chat || kept.contains(&one.message);
            if !stays {
                one.run.watch.stop_now();
            }
            stays
        });
    }

    /// The chats that have something to read and nobody at work on it. A command the user stopped, or
    /// one that ends after the user stopped the answer, waits for the next message instead.
    pub(super) fn chats_to_wake(&self) -> Vec<String> {
        let mut chats: Vec<String> = Vec::new();
        for task in &self.tasks {
            if chats.contains(&task.chat) || task.stopped.is_some() || task.run.ended().is_none() {
                continue;
            }
            let live = self.live_ref(&task.chat);
            if live.generating || live.making_room || live.summarising || live.quiet || live.asking.is_some() {
                continue;
            }
            let Some(chat) = self.chat_of(&task.chat) else { continue };
            if !woken(chat) || chat.meta.goal_paused || self.sendable_in(&task.chat).is_some() {
                continue;
            }
            chats.push(task.chat.clone());
        }
        chats
    }

    fn take_ended(&mut self, chat: &str) -> Vec<(Task, background::End)> {
        let mut ended = Vec::new();
        self.tasks.retain(|one| match one.run.ended() {
            Some(end) if one.chat == chat => {
                ended.push((one.clone(), end));
                false
            }
            _ => true,
        });
        ended
    }

    /// The changes on the disk from here on belong to a new answer. What a command in the background
    /// changed up to now still belongs to the one before.
    pub(super) fn new_changes_in(&mut self, chat: &str) {
        let place = self.chat_of(chat).filter(|_| self.tasks_run(chat)).map(|one| {
            let last = one.messages.iter().rev().find(|m| m.role == "Tool").map(|m| m.call_id.clone());
            (self.workdir_for(one), last)
        });
        if let Some((workdir, Some(call))) = &place {
            if let Some(set) = crate::changes::after(chat, workdir, &whole_folder()) {
                self.set_changes_in(chat, call, set);
            }
        }
        self.begin_changes_in(chat);
        if let Some((workdir, _)) = &place {
            crate::changes::before(chat, workdir, &whole_folder(), true);
        }
    }

    /// The tasks a chat is losing because the program closes, told with the next message.
    pub(super) fn tasks_at_close(&mut self) -> Vec<Task> {
        let tasks = std::mem::take(&mut self.tasks);
        for task in &tasks {
            let Some(chat) = self.chat_of_mut(&task.chat).filter(|one| !one.meta.temporary) else { continue };
            let words = format!("The background task {} (`{}`) was ended, because the user closed the program.", task.id, first_line(&task.command));
            crate::news::put(&mut chat.meta.news, &format!("task:{}", task.id), &words);
            self.persist_in(&task.chat);
        }
        tasks
    }
}

impl Engine {
    /// Send a message without waiting for the answer that is being written: the model reads it at its
    /// next step. False when the chat is not being answered, or the message is a command, which needs
    /// the chat at rest.
    pub(super) fn say_now(state: &mut State, text: &str, files: &[attach::Incoming]) -> bool {
        let chat = state.open_id();
        if chat.is_empty() || !state.live_ref(&chat).generating || state.chat_of(&chat).is_none() {
            return false;
        }
        if planning::asked_as_program(text) || planning::split(text).0.is_some() {
            return false;
        }
        state.say_now_in(&chat, text.to_string(), files.to_vec());
        true
    }

    /// End a command in the background, from its mark in the Terminal tasks tab.
    pub fn stop_task(&self, id: &str) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "The program is busy")?;
        let chat = state.open_id();
        let Some(task) = state.tasks.iter_mut().find(|one| one.chat == chat && one.id == id) else {
            return Err(String::from("That command has ended already"));
        };
        if task.run.ended().is_none() {
            task.stopped = Some("the user");
            task.run.watch.stop_now();
            let words = format!("The command is being stopped: {}", first_line(&task.command));
            state.set_status(&words);
        }
        Ok(())
    }

    /// What the running commands of the open chat printed so far.
    pub(super) fn task_outputs(state: &State, most: usize) -> Value {
        let chat = state.open_id();
        let rows = state.tasks.iter().filter(|one| one.chat == chat && one.run.ended().is_none());
        Value::Array(
            rows.map(|one| {
                json!({
                    "id": one.id,
                    "message": one.message,
                    "output": one.run.watch.printed(most),
                    "elapsed_ms": one.run.watch.elapsed().as_millis() as u64,
                })
            })
            .collect(),
        )
    }
}

/// Put what came in since the last step into the conversation. True when the user wrote something.
pub(super) fn take_in(state: &Arc<Mutex<State>>, chat: &str, workdir: &Path) -> TakenIn {
    let (ended, written, shelf) = {
        let Ok(mut guard) = state.lock() else { return TakenIn::Nothing };
        let ended = guard.take_ended(chat);
        let written = guard.take_now(chat, true);
        let shelf = guard.chat_of(chat).map(|one| guard.attach_place_for(one));
        (ended, written, shelf)
    };
    let came = !ended.is_empty();
    for (mut task, end) in ended {
        let output = task.result(&end);
        let changed = crate::changes::after(chat, workdir, &whole_folder());
        let Ok(mut guard) = state.lock() else { break };
        let call = ToolCall {
            id: format!("call_{}", store::new_id()),
            name: String::from(background::NAME),
            arguments: json!({ "action": background::RESULT, "id": task.id }).to_string(),
        };
        let shown = format!("{} ended: {}", task.id, task.command);
        let id = guard.begin_tool_in(chat, &call, &shown, "", 0);
        guard.mark_task(chat, &id, &task.id, end.took);
        guard.finish_tool_in(chat, &id, &output, end.ok);
        if let Some(set) = changed {
            guard.set_changes_in(chat, &call.id, set);
        }
    }
    if written.is_empty() {
        return if came { TakenIn::Results } else { TakenIn::Nothing };
    }
    for item in written {
        let kept = shelf.as_deref().map(|place| attach::save_at(place, &item.files)).unwrap_or_default();
        let lost = item.files.len().saturating_sub(kept.len());
        let Ok(mut guard) = state.lock() else { break };
        let mut news = guard.news_for(chat);
        if guard.asks_reply_marker(chat) {
            news = [news, reply_marker_notice()].into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join("\n\n");
        }
        if let Some(one) = guard.chat_of_mut(chat) {
            let progress_list = progress_after_user(one);
            one.messages.push(Message {
                id: store::new_id(),
                role: "You".to_string(),
                body: item.text,
                news,
                attachments: kept,
                when: store::now_secs(),
                progress_list,
                ..Default::default()
            });
            one.meta.updated = store::now_secs();
        }
        if lost > 0 {
            guard.push_note_in(chat, &format!("{lost} attachments were too large, or could not be stored, so they were not sent"), true);
        }
    }
    if let Ok(mut guard) = state.lock() {
        guard.new_changes_in(chat);
        guard.live_mut(chat).room_spent = false;
        guard.persist_in(chat);
        guard.touch();
    }
    TakenIn::Message
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TakenIn {
    Nothing,
    // Only results of commands: the model goes on with what it is at.
    Results,
    // The user wrote: the work begins again from their words.
    Message,
}

impl State {
    fn mark_task(&mut self, chat: &str, message: &str, task: &str, took: Duration) {
        if let Some(one) = self.chat_of_mut(chat).and_then(|one| one.messages.iter_mut().find(|m| m.id == message)) {
            one.task = task.to_string();
            one.took_ms = took.as_millis().max(1) as u64;
        }
    }
}

/// Run a command for the call that is waiting for it, until it ends or goes on in the background.
/// The end is given back, or the words about the task it became.
pub(super) fn run_or_leave(
    state: &Arc<Mutex<State>>,
    chat: &str,
    message: &str,
    command: &str,
    workdir: &Path,
    sandbox: bool,
    access: tools::Access,
    watch: &crate::util::Watch,
    asked: bool,
) -> Result<background::End, String> {
    let jobs = state.lock().ok().and_then(|guard| guard.jobs.clone());
    let door = computer_use::doorway(state, chat, sandbox);
    let (page, of) = (Arc::downgrade(state), message.to_string());
    let run = Run::start(command.to_string(), workdir.to_path_buf(), sandbox, access, door, watch.clone(), move || {
        // Not every end begins an answer (see `chats_to_wake`), and the pages have to hear of each: else a command the
        // user stopped would stand there as running.
        if let Some(mut guard) = page.upgrade().as_ref().and_then(|state| state.lock().ok()) {
            if guard.tasks.iter().any(|one| one.message == of) {
                guard.touch();
            }
        }
        if let Some(jobs) = jobs {
            let _ = jobs.send(Job::Tick);
        }
    });
    let mut rest = 20;
    loop {
        if let Some(end) = run.wait(Duration::from_millis(rest)) {
            return Ok(end);
        }
        rest = (rest * 2).min(100);
        if watch.stopped() {
            continue;
        }
        let leave = if asked {
            watch.elapsed() >= SETTLE
        } else {
            watch.elapsed() >= LEAST_RUN && state.lock().is_ok_and(|guard| guard.now_waits(chat))
        };
        if !leave {
            continue;
        }
        let kept = state.lock().ok().and_then(|mut guard| {
            let (id, printed) = guard.keep_running(chat, message, command, sandbox, run.clone())?;
            Some((id, printed, guard.chat_of(chat).is_some_and(woken)))
        });
        return match kept {
            Some((id, printed, woken)) => Err(background::begun_words(&id, &printed, asked, woken)),
            None => Err(String::from("The chat is gone, so the command was stopped")),
        };
    }
}

/// A call of `terminal_task`.
pub(super) fn run_task_tool(
    call: &ToolCall,
    thinking: &str,
    thought_ms: u64,
    state: &Arc<Mutex<State>>,
    cancel: &Arc<AtomicBool>,
    chat: &str,
) {
    let asked = background::parse(&call.arguments);
    let watch = tool_watch(state);
    let (id, message, run) = {
        let Ok(mut guard) = state.lock() else { return };
        // A chat with one task has no other it could mean.
        let mine: Vec<&Task> = guard.tasks.iter().filter(|one| one.chat == chat).collect();
        let named = match (asked.id.as_str(), mine.as_slice()) {
            ("", [one]) => one.id.clone(),
            (id, _) => id.to_string(),
        };
        let found = mine.iter().find(|one| one.id == named).map(|one| (one.command.clone(), one.run.clone()));
        let words = background::partial_words(&call.arguments);
        let shown = found
            .as_ref()
            .filter(|_| asked.action != "list")
            .map_or(words.clone(), |(command, _)| format!("{} {named}: {command}", asked.action));
        let message = guard.begin_tool_in(chat, call, &shown, thinking, thought_ms);
        guard.begin_running_in(chat, &message, &watch);
        guard.set_status(&format!("Background task: {}", first_line(&shown)));
        (named, message, found.map(|(_, run)| run))
    };
    let finish = |output: &str, ok: bool| {
        if let Ok(mut guard) = state.lock() {
            guard.finish_tool_in(chat, &message, output, ok);
        }
    };
    if asked.action == "list" {
        let words = state.lock().map(|mut guard| {
            let lines: Vec<String> = guard
                .tasks
                .iter_mut()
                .filter(|one| one.chat == chat)
                .map(|one| {
                    let state = if one.run.ended().is_some() { "ended, not read yet" } else { "running" };
                    format!("{}: {state}, {}: {}", one.id, background::span(one.run.watch.elapsed()), first_line(&one.command))
                })
                .collect();
            if lines.is_empty() { String::from("No command runs in the background.") } else { lines.join("\n") }
        });
        return finish(&words.unwrap_or_default(), true);
    }
    let Some(run) = run else {
        let words = state
            .lock()
            .map(|guard| {
                let known: Vec<String> = guard.tasks.iter().filter(|one| one.chat == chat).map(|one| one.id.clone()).collect();
                let made = guard.chat_of(chat).map_or(0, |one| one.meta.tasks_made);
                let past = id.trim_start_matches('t').parse::<u32>().is_ok_and(|number| number >= 1 && number <= made);
                let first = if id.is_empty() {
                    String::from("Name the task with its id.")
                } else if past {
                    format!("Task {id} has ended, and its result was given to you when it did.")
                } else {
                    format!("There is no task {id}.")
                };
                if known.is_empty() { format!("{first} No command runs in the background. This tool only follows commands that run_terminal has started: to run one, or to write a file with one, call run_terminal.") } else { format!("{first} Running: {}.", known.join(", ")) }
            })
            .unwrap_or_default();
        return finish(&words, false);
    };
    let mut note = String::new();
    let mut ok = true;
    match asked.action.as_str() {
        "read" => {}
        "write" => {
            if asked.text.is_empty() {
                return finish("Nothing was typed: give the text in `text`.", false);
            }
            match run.watch.write(&asked.text) {
                Ok(()) => {
                    // What it answers is mostly there a moment later.
                    let _ = run.wait(Duration::from_millis(400));
                }
                Err(why) => {
                    ok = false;
                    note = if run.ended().is_some() { String::new() } else { format!("Nothing was typed into {id}: {why}. A command that is typed into has to be started with `background` and `input`.\n") };
                }
            }
        }
        "stop" => {
            if let Ok(mut guard) = state.lock() {
                if let Some(task) = guard.tasks.iter_mut().find(|one| one.chat == chat && one.id == id) {
                    if task.run.ended().is_none() {
                        task.stopped = Some("you");
                    }
                }
            }
            run.watch.stop_now();
            if run.wait(Duration::from_secs(5)).is_none() {
                note = String::from("It has not ended yet.\n");
            }
        }
        "wait" => {
            let most = Duration::from_secs(asked.seconds);
            let began = Instant::now();
            let from = state.lock().ok().and_then(|guard| guard.tasks.iter().find(|one| one.chat == chat && one.id == id).map(|one| one.read)).unwrap_or_default();
            let found = background::until(
                || {
                    if run.ended().is_some() {
                        return Some("");
                    }
                    let mut from = from;
                    (!asked.until.is_empty() && run.watch.fresh(&mut from).contains(&asked.until)).then_some("It printed what you waited for. ")
                },
                || {
                    began.elapsed() >= most
                        || watch.expired()
                        || cancel.load(Ordering::Relaxed)
                        || state.lock().is_ok_and(|guard| guard.now_waits(chat))
                },
            );
            note = match found {
                Some(words) => words.to_string(),
                None if state.lock().is_ok_and(|guard| guard.now_waits(chat)) => String::from("The user wrote a message, so the waiting ended. "),
                None => format!("It has not ended after {} of waiting. Do not just wait again: read below whether it gets on, asks something or stands still, and do other work if there is any. ", background::span(began.elapsed())),
            };
        }
        _ => return finish("Name what to do in `action`: read, wait, write, stop or list.", false),
    }
    let words = state.lock().ok().and_then(|mut guard| {
        let at = guard.tasks.iter().position(|one| one.chat == chat && one.id == id)?;
        match guard.tasks[at].run.ended() {
            Some(end) => {
                let mut task = guard.tasks.remove(at);
                // The block of the call holds the result, so it is the one the page looks the task up by.
                guard.mark_task(chat, &message, &id, end.took);
                ok = ok && (end.ok || task.stopped.is_some());
                Some(task.result(&end))
            }
            None => Some(guard.tasks[at].standing()),
        }
    });
    let words = words.unwrap_or_else(|| format!("Task {id} has ended."));
    finish(&format!("{note}{words}"), ok);
}

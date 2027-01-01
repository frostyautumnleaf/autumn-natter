// The progress list: what the model itself is doing in this chat, shown to the user in a block at
// the end of the chat while the work goes on.
//
// It is neither of its two neighbours. The tasks (`crate::tasks`) belong to a working directory
// and outlive the chat, and the steps (`crate::steps`) are for the user to follow. This list
// belongs to one chat, and says how far the answer has come.
//
// The model has three tools. `show_progress` sets the list up, `update_progress` marks, replaces,
// deletes and adds items, and `clear_progress` takes the list away. An item keeps its number for as
// long as the list stands, so a number never means another item after one was deleted. When an item
// is done the next open one starts by itself, which spares the model a call for every item.
//
// The list rides on messages of the chat: every call that changed it, and every message of the
// user, holds the list as it stood behind it. The newest of them is the list. So it is stored with
// the chat, is there after a restart and with another model, and goes back to what it was when an
// answer is written again.
//
// The model is told the list by the result of each call, with every new message of the user, and
// behind a handoff summary, which removes those results (see `build_history_part` in the engine).
// Each of these texts is made from what stood before it, and stays word for word the same from then
// on: a server keeps its work on a conversation only while nothing in it changes.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::Report;

pub const SHOW_NAME: &str = "show_progress";
pub const UPDATE_NAME: &str = "update_progress";
pub const CLEAR_NAME: &str = "clear_progress";

// The longest text of one item. The block gives an item one line.
pub const GREATEST_TEXT: usize = 160;

// The most items of one list.
pub const MOST_ITEMS: usize = 100;

// After how many calls of other tools the model is reminded of an item that is still in progress.
pub const REMIND_AFTER: usize = 8;

// After how many calls without a list the model is asked for one, and asked again.
const ASK_AFTER: usize = 2;
const ASK_AGAIN: usize = 6;

pub fn is_tool(name: &str) -> bool {
    matches!(name, SHOW_NAME | UPDATE_NAME | CLEAR_NAME)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    ToDo,
    InProgress,
    Done,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::ToDo => "to_do",
            Status::InProgress => "in_progress",
            Status::Done => "done",
        }
    }

    fn told(self) -> &'static str {
        match self {
            Status::ToDo => "to do",
            Status::InProgress => "in progress",
            Status::Done => "done",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub number: u32,
    pub text: String,
    #[serde(default)]
    pub status: Status,
    // How long the item has been worked on, up to `since_ms`.
    #[serde(default)]
    pub spent_ms: u64,
    // When the work on it went on, as a clock time. Zero while nothing works on it. It is not
    // stored: after a restart nothing does.
    #[serde(skip)]
    pub since_ms: i64,
}

impl Item {
    // How long the item has been worked on until now.
    pub fn ms(&self, now: i64) -> u64 {
        self.spent_ms + if self.since_ms > 0 { (now - self.since_ms).max(0) as u64 } else { 0 }
    }

    fn pause(&mut self, now: i64) {
        self.spent_ms = self.ms(now);
        self.since_ms = 0;
    }

    fn start(&mut self, now: i64) {
        self.status = Status::InProgress;
        if self.since_ms == 0 {
            self.since_ms = now;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct List {
    #[serde(default)]
    pub items: Vec<Item>,
    // The highest number that was given out.
    #[serde(default)]
    pub given: u32,
}

impl List {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn done(&self) -> usize {
        self.items.iter().filter(|one| one.status == Status::Done).count()
    }

    pub fn finished(&self) -> bool {
        !self.is_empty() && self.done() == self.items.len()
    }

    pub fn now(&self) -> Option<&Item> {
        self.items.iter().find(|one| one.status == Status::InProgress)
    }

    // Nothing works on the list any more. Tells whether anything did.
    pub fn pause(&mut self, now: i64) -> bool {
        let mut any = false;
        for one in self.items.iter_mut().filter(|one| one.since_ms > 0) {
            one.pause(now);
            any = true;
        }
        any
    }

    // The work goes on.
    pub fn go_on(&mut self, now: i64) {
        for one in self.items.iter_mut().filter(|one| one.status == Status::InProgress) {
            one.start(now);
        }
    }

    // The list as a new message of the user leaves it: one that was finished has done its work.
    pub fn after_user(&self) -> List {
        if self.finished() {
            List::default()
        } else {
            let mut kept = self.clone();
            for one in kept.items.iter_mut() {
                one.since_ms = 0;
            }
            kept
        }
    }

    fn add(&mut self, at: usize, text: String, status: Status) {
        self.given += 1;
        self.items.insert(at, Item { number: self.given, text, status, ..Default::default() });
    }

    // One item is in progress whenever one is open: the first one, unless the model chose.
    fn settle(&mut self, now: i64) {
        if self.now().is_none() {
            if let Some(next) = self.items.iter_mut().find(|one| one.status == Status::ToDo) {
                next.start(now);
            }
        }
    }

    fn place_of(&self, number: u32) -> Option<usize> {
        self.items.iter().position(|one| one.number == number)
    }

    // Every item with its number and status.
    fn lines(&self) -> String {
        self.items
            .iter()
            .map(|one| format!("{}. [{}] {}", one.number, one.status.told(), one.text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    // The list for the result of a call: what is done is named by its number only, for the model
    // wrote those texts a moment ago.
    fn told(&self) -> String {
        if self.is_empty() {
            return String::from("The progress list is empty.");
        }
        let mut out = format!("The progress list, {} of {} done:", self.done(), self.items.len());
        let done: Vec<String> = self
            .items
            .iter()
            .filter(|one| one.status == Status::Done)
            .map(|one| one.number.to_string())
            .collect();
        if !done.is_empty() {
            out.push_str(&format!("\n[done] {}", done.join(", ")));
        }
        for one in self.items.iter().filter(|one| one.status != Status::Done) {
            out.push_str(&format!("\n{}. [{}] {}", one.number, one.status.told(), one.text));
        }
        out.push_str("\n\n");
        match self.now() {
            Some(one) => out.push_str(&format!("Now do item {}. Mark it done the moment it is, before you begin the next one.", one.number)),
            None => out.push_str("Every item is done. Write your final answer now, unless more work is left: then add it."),
        }
        out
    }
}

// What came of one call: what the model is told, and the list when the call changed it.
pub struct Made {
    pub report: Report,
    pub list: Option<List>,
}

fn refused(words: String) -> Made {
    Made { report: Report { ok: false, output: words }, list: None }
}

// ------------------------------------------------------------------ reading a call

fn one_line(words: &str) -> String {
    let flat = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= GREATEST_TEXT {
        return flat;
    }
    let cut: String = flat.chars().take(GREATEST_TEXT - 1).collect();
    format!("{}…", cut.trim_end())
}

// The text of an item without the number, the dash or the box a model puts in front of it. The box
// says when the item is done already.
fn plain(words: &str) -> (String, Status) {
    let mut rest = words.trim();
    let mut status = Status::ToDo;
    loop {
        let before = rest;
        for (mark, says) in [("[x]", Status::Done), ("[X]", Status::Done), ("[ ]", Status::ToDo), ("[done]", Status::Done), ("[to do]", Status::ToDo), ("[in progress]", Status::InProgress)] {
            if let Some(more) = rest.strip_prefix(mark) {
                status = says;
                rest = more.trim_start();
            }
        }
        for mark in ["- ", "* ", "• "] {
            rest = rest.strip_prefix(mark).unwrap_or(rest).trim_start();
        }
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if (1..=3).contains(&digits) {
            if let Some(more) = rest[digits..].strip_prefix(". ").or_else(|| rest[digits..].strip_prefix(") ")) {
                rest = more.trim_start();
            }
        }
        if rest == before {
            return (one_line(rest), status);
        }
    }
}

// A value that may have come as the text of itself, as it does from a model that writes its calls
// as marks and not as JSON.
fn opened(value: &Value) -> Value {
    match value {
        Value::String(text) => match serde_json::from_str::<Value>(text.trim()) {
            Ok(inner @ (Value::Array(_) | Value::Object(_) | Value::Number(_))) => inner,
            _ => value.clone(),
        },
        other => other.clone(),
    }
}

// The texts of new items: a list of texts, a list of objects with a text and perhaps a status, or
// one text with an item on every line.
fn texts_of(value: Option<&Value>) -> Vec<(String, Status)> {
    let Some(value) = value.map(opened) else { return Vec::new() };
    let mut out = Vec::new();
    let lines = |words: &str| words.lines().map(plain).filter(|(text, _)| !text.is_empty()).collect::<Vec<_>>();
    match &value {
        Value::String(text) => out = lines(text),
        Value::Array(list) => {
            for one in list {
                match one {
                    // One text is one item, whatever is in it.
                    Value::String(text) => out.extend(lines(&text.split_whitespace().collect::<Vec<_>>().join(" "))),
                    Value::Object(part) => {
                        let word = |keys: &[&str]| keys.iter().find_map(|key| part.get(*key).and_then(Value::as_str)).unwrap_or("").to_string();
                        let (text, held) = plain(&word(&["text", "content", "item", "title", "name", "label", "task"]).split_whitespace().collect::<Vec<_>>().join(" "));
                        let status = match word(&["status", "state"]).to_lowercase().replace([' ', '-'], "_").as_str() {
                            "done" | "completed" | "complete" | "finished" => Status::Done,
                            "in_progress" | "active" | "doing" | "started" => Status::InProgress,
                            _ => held,
                        };
                        if !text.is_empty() {
                            out.push((text, status));
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    out
}

fn same(one: &str, other: &str) -> bool {
    let flat = |text: &str| text.trim_end_matches(['.', '…']).to_lowercase();
    flat(one) == flat(other)
}

// The numbers begin at 1, and a model that counts from 0 is told so, or it says the same again.
fn no_item(number: u32, list: &List) -> String {
    match (list.items.first(), list.items.last()) {
        (Some(first), Some(last)) => format!("There is no item {number}. The first is {} and the last is {}.", first.number, last.number),
        _ => format!("There is no item {number}."),
    }
}

// The items a value names: numbers, however they are written, or the text of an item.
fn numbers_of(value: Option<&Value>, list: &List) -> Result<Vec<u32>, String> {
    let Some(value) = value.map(opened) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    let mut take = |one: &Value| -> Result<(), String> {
        match one {
            Value::Number(number) => {
                let number = number.as_u64().or_else(|| number.as_f64().map(|one| one as u64)).unwrap_or(0) as u32;
                list.place_of(number).ok_or_else(|| no_item(number, list))?;
                out.push(number);
            }
            Value::String(text) if text.trim().is_empty() => {}
            Value::String(text) => {
                let words = plain(text).0;
                if let Some(held) = list.items.iter().find(|held| same(&held.text, &words)) {
                    out.push(held.number);
                    return Ok(());
                }
                let parts: Vec<&str> = text
                    .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
                    .map(|part| part.trim_matches(|ch: char| matches!(ch, '#' | '.' | '[' | ']' | '"' | '\'')))
                    .filter(|part| !part.is_empty() && !matches!(part.to_lowercase().as_str(), "and" | "item" | "items"))
                    .collect();
                for part in parts {
                    let number: u32 = part.parse().map_err(|_| format!("There is no item \"{}\".", one_line(text)))?;
                    list.place_of(number).ok_or_else(|| no_item(number, list))?;
                    out.push(number);
                }
            }
            _ => {}
        }
        Ok(())
    };
    match &value {
        Value::Array(all) => all.iter().try_for_each(&mut take)?,
        one => take(one)?,
    }
    Ok(out)
}

// ------------------------------------------------------------------ the calls

// Answer one call. `held` is the list of the chat as it stands, and `now` the clock.
pub fn run(name: &str, arguments: &str, held: Option<&List>, now: i64) -> Made {
    let value: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let held = held.filter(|one| !one.is_empty());
    match name {
        SHOW_NAME => show(&value, held, now),
        CLEAR_NAME => match held {
            Some(_) => cleared(),
            None => refused(String::from("There is no progress list, so nothing was removed.")),
        },
        _ => update(&value, held, now),
    }
}

fn cleared() -> Made {
    Made {
        report: Report { ok: true, output: String::from("The progress list is gone from the chat.") },
        list: Some(List::default()),
    }
}

fn show(value: &Value, held: Option<&List>, now: i64) -> Made {
    let asked = if value.is_array() { Some(value) } else { ["items", "steps", "list"].iter().find_map(|key| value.get(*key)) };
    let mut texts = texts_of(asked);
    if texts.is_empty() {
        return refused(format!("No item had any text, so no list is shown. Call {SHOW_NAME} with \"items\", a list of short texts."));
    }
    let left_out = texts.len().saturating_sub(MOST_ITEMS);
    texts.truncate(MOST_ITEMS);
    let mut list = List::default();
    // A model that writes the whole list again to change it does not lose what was done. A list
    // that was finished is another piece of work.
    let mut before: Vec<Item> = held.filter(|one| !one.finished()).map(|one| one.items.clone()).unwrap_or_default();
    for (text, status) in texts {
        list.add(list.items.len(), text, status);
        let made = list.items.last_mut().expect("it was just added");
        if let Some(at) = before.iter().position(|one| same(&one.text, &made.text)) {
            let old = before.remove(at);
            made.spent_ms = old.spent_ms;
            made.since_ms = old.since_ms;
            if made.status == Status::ToDo {
                made.status = old.status;
            }
        }
    }
    only_one(&mut list, None, now);
    list.settle(now);
    let mut output = list.told();
    if left_out > 0 {
        output = format!("A list holds {MOST_ITEMS} items at most, so the last {left_out} were left out.\n\n{output}");
    }
    Made { report: Report { ok: true, output }, list: Some(list) }
}

// At most one item is in progress: the one that is named, or the first. The others wait again, and
// nothing counts the time of an item that is not in progress.
fn only_one(list: &mut List, named: Option<u32>, now: i64) {
    let chosen = named.or_else(|| list.now().map(|one| one.number));
    for one in list.items.iter_mut() {
        if Some(one.number) == chosen {
            one.start(now);
            continue;
        }
        if one.status == Status::InProgress {
            one.status = Status::ToDo;
        }
        one.pause(now);
    }
}

fn update(value: &Value, held: Option<&List>, now: i64) -> Made {
    let Some(held) = held else {
        return refused(format!("There is no progress list in this chat. Set one up with {SHOW_NAME}."));
    };
    let mut list = held.clone();
    let named = |keys: &[&str]| keys.iter().find_map(|key| value.get(*key)).filter(|one| !one.is_null());
    let read = (|| -> Result<_, String> {
        Ok((
            numbers_of(named(&["done", "complete", "completed"]), &list)?,
            numbers_of(named(&["start"]), &list)?,
            numbers_of(named(&["replace"]), &list)?,
            numbers_of(named(&["delete", "remove"]), &list)?,
            numbers_of(named(&["after"]), &list)?,
        ))
    })();
    let not_changed = |why: String| refused(format!("{why} Nothing was changed.\n\n{}", held.told()));
    let (done, start, replace, delete, after) = match read {
        Ok(all) => all,
        Err(why) => return not_changed(why),
    };
    let text = named(&["text"]).and_then(Value::as_str).map(|text| plain(&one_line(text)).0).unwrap_or_default();
    let mut add = texts_of(named(&["add"]));
    if done.is_empty() && start.is_empty() && replace.is_empty() && delete.is_empty() && add.is_empty() {
        return not_changed(String::from("The call named no change. Use done, start, replace with text, delete or add."));
    }
    if replace.len() > 1 {
        return not_changed(String::from("One call replaces one item."));
    }
    if replace.len() == 1 && text.is_empty() {
        return not_changed(String::from("The new words of the item go in \"text\"."));
    }
    for number in done {
        if let Some(at) = list.place_of(number) {
            list.items[at].pause(now);
            list.items[at].status = Status::Done;
        }
    }
    // An item with new words is another piece of work, so it is open again.
    if let Some(at) = replace.first().and_then(|number| list.place_of(*number)) {
        let one = &mut list.items[at];
        one.text = text;
        if one.status == Status::Done {
            one.status = Status::ToDo;
        }
        one.spent_ms = 0;
        one.since_ms = 0;
    }
    if !add.is_empty() {
        let room = MOST_ITEMS.saturating_sub(list.items.len());
        if add.len() > room {
            return not_changed(format!("A list holds {MOST_ITEMS} items at most."));
        }
        let at = after.first().and_then(|number| list.place_of(*number)).map_or(list.items.len(), |at| at + 1);
        for (text, status) in add.drain(..).rev() {
            list.items.insert(at, Item { text, status, ..Default::default() });
        }
        // The numbers are given in the order the items stand in.
        for one in list.items.iter_mut().filter(|one| one.number == 0) {
            list.given += 1;
            one.number = list.given;
        }
    }
    list.items.retain(|one| !delete.contains(&one.number));
    if list.is_empty() {
        return cleared();
    }
    let chosen = start.last().copied().filter(|number| list.place_of(*number).is_some());
    only_one(&mut list, chosen, now);
    list.settle(now);
    Made { report: Report { ok: true, output: list.told() }, list: Some(list) }
}

// ------------------------------------------------------------------ what the model is told

// With a new message of the user, while the list has open items.
pub fn with_message(list: &List) -> String {
    format!(
        "PROGRESS LIST. The user still sees the list of your work in this chat, {} of {} done:\n{}\n\nGo on with it if the next message belongs to that work, and keep it true with {UPDATE_NAME}. If the message is about something else, call {CLEAR_NAME} first.",
        list.done(),
        list.items.len(),
        list.lines()
    )
}

// Behind a handoff summary, which removed the calls that made the list.
pub fn with_summary(list: &List) -> String {
    let next = match list.now() {
        Some(one) => format!("You are on item {}. This is the true state of the list, whatever the summary says. Do not set it up again: go on, and mark each item done with {UPDATE_NAME} the moment it is.", one.number),
        None => String::from("Every item is done."),
    };
    format!(
        "PROGRESS LIST. The user sees this list of your work at the end of the chat, {} of {} done:\n{}\n\n{next}",
        list.done(),
        list.items.len(),
        list.lines()
    )
}

// What the model is told behind the result of another tool. A small model that has begun with the
// work no longer thinks of a list, and one that is deep in an item forgets to mark it, so it is
// reminded at the moment it matters. `quiet` is the number of calls since the list was last
// changed, and `calls` the number since the message of the user, this one with it.
pub fn note_after(list: Option<&List>, name: &str, quiet: usize, calls: usize) -> Option<String> {
    if let Some(list) = list.filter(|one| !one.is_empty()) {
        let one = list.now().filter(|_| quiet > 0 && quiet % REMIND_AFTER == 0)?;
        return Some(format!(
            "[Progress list: item {}, \"{}\", is still shown as in progress. If it is done, mark it now with {UPDATE_NAME}.]",
            one.number, one.text
        ));
    }
    if name == crate::chat_title::NAME {
        return Some(format!("[Next: if this request takes three or more steps, call {SHOW_NAME} now, before you begin.]"));
    }
    match calls {
        ASK_AFTER => Some(format!("[The user sees no progress list. If three or more steps are left, call {SHOW_NAME} now with those steps, before you go on.]")),
        ASK_AGAIN => Some(format!("[You made {calls} calls and the user still sees no progress list. Unless you are done, call {SHOW_NAME} now with the steps that are left.]")),
        _ => None,
    }
}

pub fn definitions() -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: Value| {
        json!({
            "type": "function",
            "function": {
                "name": name,
                "description": description,
                "parameters": { "type": "object", "properties": properties, "required": required }
            }
        })
    };
    let numbers = |words: &str| json!({ "type": "array", "items": { "type": "integer" }, "description": words });
    vec![
        tool(
            SHOW_NAME,
            "Show the user a live list of your own work. Call it first, before any work of three or more steps. The first item is then in progress. The result gives every item its number.",
            json!({
                "items": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "What you will do, in order: one short line for each step."
                }
            }),
            json!(["items"]),
        ),
        tool(
            UPDATE_NAME,
            "Change your progress list by the numbers of its items. Mark an item done the moment it is; the next one then starts by itself. The result is the list as it now stands.",
            json!({
                "done": numbers("Items that are done."),
                "start": { "type": "integer", "description": "The item you work on now, only when it is not the next one." },
                "replace": { "type": "integer", "description": "An item to give other words, which go in text." },
                "text": { "type": "string", "description": "The new words for replace." },
                "delete": numbers("Items to take out."),
                "add": { "type": "array", "items": { "type": "string" }, "description": "New items." },
                "after": { "type": "integer", "description": "The item that add goes behind. Default: the last." }
            }),
            json!([]),
        ),
        tool(
            CLEAR_NAME,
            "Take the whole progress list away, when its work is given up or other work takes its place.",
            json!({}),
            json!([]),
        ),
    ]
}

// The words of the program that tell the model how to use the list.
pub fn system_prompt() -> String {
    format!(
        "PROGRESS LIST\n\n\
With every message of the user, decide first: does it take three or more steps?\n\
- Yes, as when you make something, change several files, find and fix a fault, or read several pages: your first call MUST be {SHOW_NAME}, with one short line for each step. Only the naming of the chat and the loading of tools come before it. Look around after it, not before: the list can be changed at any time.\n\
- No, as with a question, a talk or one quick action: no list.\n\n\
The list stands at the end of the chat, and the user follows your work in it. Without it they only see that they have to wait. It shows what YOU do for the current request. It is not for things to remember later, and not for instructions to the user.\n\n\
Keep it true:\n\
- The moment an item is done, call {UPDATE_NAME} with its number in done, before you begin the next one. The user sees the list stand still until you do. Never save up several items, and never mark one that is not really done.\n\
- When the work changes, change the list: replace, delete or add items.\n\
- Before your final answer every item is marked done, or your answer says which one is open and why.\n\n\
A summary of the conversation does not remove the list: you are told it again."
    )
}

// What the block of a call that is still being written is named by.
pub fn partial_words(name: &str) -> String {
    String::from(match name {
        SHOW_NAME => "the progress list",
        CLEAR_NAME => "the progress list is removed",
        _ => "the progress",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(held: Option<&List>, name: &str, arguments: &str, now: i64) -> (List, String) {
        let made = run(name, arguments, held, now);
        assert!(made.report.ok, "{name} {arguments}: {}", made.report.output);
        (made.list.expect("the call changed the list"), made.report.output)
    }

    fn three() -> List {
        made(None, SHOW_NAME, r#"{"items":["Read the code","Fix the bug","Run the tests"]}"#, 1_000).0
    }

    // The list in one line: the number and the first letter of the status of each item.
    fn seen(list: &List) -> String {
        list.items
            .iter()
            .map(|one| format!("{}{}", one.number, match one.status { Status::ToDo => 't', Status::InProgress => 'p', Status::Done => 'd' }))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_new_list_starts_with_its_first_item() {
        let (list, said) = made(None, SHOW_NAME, r#"{"items":["Read the code","Fix the bug","Run the tests"]}"#, 1_000);
        assert_eq!(seen(&list), "1p 2t 3t");
        assert_eq!(
            said,
            "The progress list, 0 of 3 done:\n1. [in progress] Read the code\n2. [to do] Fix the bug\n3. [to do] Run the tests\n\nNow do item 1. Mark it done the moment it is, before you begin the next one."
        );
    }

    #[test]
    fn a_done_item_starts_the_next_one() {
        let (list, said) = made(Some(&three()), UPDATE_NAME, r#"{"done":[1]}"#, 4_000);
        assert_eq!(seen(&list), "1d 2p 3t");
        assert!(said.starts_with("The progress list, 1 of 3 done:\n[done] 1\n2. [in progress] Fix the bug\n"), "{said}");
        assert_eq!(list.items[0].spent_ms, 3_000);
        assert_eq!(list.items[1].ms(6_500), 2_500);
        let (list, said) = made(Some(&list), UPDATE_NAME, r#"{"done":[2,3]}"#, 9_000);
        assert!(list.finished() && list.now().is_none());
        assert!(said.contains("3 of 3 done") && said.contains("Write your final answer now"), "{said}");
    }

    #[test]
    fn items_are_replaced_deleted_added_and_started() {
        let list = three();
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"replace":2,"text":"Write the module again"}"#, 0);
        assert_eq!(list.items[1].text, "Write the module again");
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"add":["Ask for a look","Merge"],"after":1}"#, 0);
        assert_eq!(seen(&list), "1p 4t 5t 2t 3t");
        // A number goes with its item: what is deleted leaves a gap, and the next item is new.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"delete":[4,3]}"#, 0);
        assert_eq!(seen(&list), "1p 5t 2t");
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"add":["Last"]}"#, 0);
        assert_eq!(seen(&list), "1p 5t 2t 6t");
        // Another item is taken first; the one that was in progress waits.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"start":2}"#, 0);
        assert_eq!(seen(&list), "1t 5t 2p 6t");
        // The item in progress is deleted: the first open one takes its place.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"delete":[2]}"#, 0);
        assert_eq!(seen(&list), "1p 5t 6t");
        // Several changes in one call.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"done":[1],"add":["More"],"delete":[5]}"#, 0);
        assert_eq!(seen(&list), "1d 6p 7t");
        // A done item with new words is open again, and one that is started again is in progress.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"replace":1,"text":"Read more"}"#, 0);
        assert_eq!(seen(&list), "1t 6p 7t");
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"done":[6]}"#, 0);
        assert_eq!(seen(&list), "1p 6d 7t");
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"start":6}"#, 0);
        assert_eq!(seen(&list), "1t 6p 7t");
    }

    #[test]
    fn a_list_is_cleared_and_so_is_one_whose_last_item_goes() {
        let (list, said) = made(Some(&three()), CLEAR_NAME, "{}", 0);
        assert!(list.is_empty() && said.contains("gone"));
        assert!(made(Some(&three()), UPDATE_NAME, r#"{"delete":[1,2,3]}"#, 0).0.is_empty());
        assert!(!run(CLEAR_NAME, "{}", Some(&list), 0).report.ok, "nothing is left to clear");
        let none = run(UPDATE_NAME, r#"{"done":[1]}"#, None, 0);
        assert!(!none.report.ok && none.report.output.contains(SHOW_NAME) && none.list.is_none());
    }

    #[test]
    fn a_call_that_is_wrong_changes_nothing_and_shows_the_list() {
        for (call, says) in [
            (r#"{"done":[1,9]}"#, "There is no item 9. The first is 1 and the last is 3."),
            (r#"{"done":[0],"start":1}"#, "There is no item 0. The first is 1 and the last is 3."),
            (r#"{"done":["The roof"]}"#, "There is no item \"The roof\"."),
            (r#"{"replace":2}"#, "The new words"),
            (r#"{"replace":[1,2],"text":"x"}"#, "One call replaces one item."),
            ("{}", "The call named no change."),
            ("nonsense", "The call named no change."),
        ] {
            let made = run(UPDATE_NAME, call, Some(&three()), 0);
            assert!(!made.report.ok && made.list.is_none(), "{call}");
            assert!(made.report.output.starts_with(says), "{call}: {}", made.report.output);
            assert!(made.report.output.contains("Nothing was changed.\n\nThe progress list, 0 of 3 done:"), "{call}");
        }
        assert!(!run(SHOW_NAME, r#"{"items":["  ",""]}"#, None, 0).report.ok);
        assert!(!run(SHOW_NAME, "{}", None, 0).report.ok);
    }

    // The ways a small model writes the same call.
    #[test]
    fn a_call_is_read_however_it_is_written() {
        for call in [
            r#"{"done":1}"#, r#"{"done":"1"}"#, r#"{"done":"[1]"}"#, r#"{"done":["1"]}"#, r#"{"done":"item 1"}"#, r##"{"done":"#1"}"##,
            r#"{"done":1.0}"#, r#"{"done":"Read the code"}"#, r#"{"done":"read the code."}"#, r#"{"done":["1. Read the code"]}"#, r#"{"completed":[1]}"#,
        ] {
            assert_eq!(seen(&made(Some(&three()), UPDATE_NAME, call, 0).0), "1d 2p 3t", "{call}");
        }
        assert_eq!(seen(&made(Some(&three()), UPDATE_NAME, r#"{"done":"1, 2 and 3"}"#, 0).0), "1d 2d 3d");
        for call in [
            r#"{"items":["Read the code","Fix the bug","Run the tests"]}"#,
            r#"["Read the code","Fix the bug","Run the tests"]"#,
            r#"{"items":"[\"Read the code\",\"Fix the bug\",\"Run the tests\"]"}"#,
            r#"{"items":"1. Read the code\n2. Fix the bug\n3. Run the tests"}"#,
            r#"{"items":["- [ ] Read the code","2) Fix the bug","  Run\nthe   tests "]}"#,
            r#"{"items":[{"text":"Read the code"},{"content":"Fix the bug","status":"pending"},{"title":"Run the tests"}]}"#,
        ] {
            let list = made(None, SHOW_NAME, call, 0).0;
            assert_eq!(seen(&list), "1p 2t 3t", "{call}");
            assert_eq!(list.items.iter().map(|one| one.text.as_str()).collect::<Vec<_>>(), ["Read the code", "Fix the bug", "Run the tests"], "{call}");
        }
        // What only looks like a number or a box stays in the text.
        assert_eq!(plain("3 files are left").0, "3 files are left");
        assert_eq!(plain("2026. A year").0, "2026. A year");
        assert_eq!(plain("[draft] Write it").0, "[draft] Write it");
    }

    #[test]
    fn a_list_written_again_keeps_what_was_done() {
        let (list, _) = made(Some(&three()), UPDATE_NAME, r#"{"done":[1]}"#, 3_000);
        let (again, _) = made(Some(&list), SHOW_NAME, r#"{"items":["Read the code","Look at the log","Fix the bug","Run the tests"]}"#, 5_000);
        assert_eq!(seen(&again), "1d 2t 3p 4t");
        assert_eq!(again.items[0].spent_ms, 2_000);
        // The states a model writes itself are taken, but only one item is in progress.
        let (list, _) = made(None, SHOW_NAME, r#"{"items":[{"text":"a","status":"completed"},{"text":"b","status":"in_progress"},{"text":"c","status":"in_progress"}]}"#, 0);
        assert_eq!(seen(&list), "1d 2p 3t");
        // A finished list has nothing to hand on.
        let (over, _) = made(Some(&three()), UPDATE_NAME, r#"{"done":[1,2,3]}"#, 0);
        assert_eq!(seen(&made(Some(&over), SHOW_NAME, r#"{"items":["Read the code","Fix more"]}"#, 0).0), "1p 2t");
    }

    #[test]
    fn a_list_has_an_end_and_an_item_one_line() {
        let many: Vec<String> = (0..MOST_ITEMS + 5).map(|one| format!("Step number {one}")).collect();
        let (list, said) = made(None, SHOW_NAME, &json!({ "items": many }).to_string(), 0);
        assert_eq!(list.items.len(), MOST_ITEMS);
        assert!(said.starts_with("A list holds 100 items at most, so the last 5 were left out."), "{said}");
        assert!(!run(UPDATE_NAME, r#"{"add":["One more"]}"#, Some(&list), 0).report.ok);
        let (list, _) = made(None, SHOW_NAME, &json!({ "items": ["word ".repeat(100)] }).to_string(), 0);
        assert!(list.items[0].text.chars().count() <= GREATEST_TEXT && list.items[0].text.ends_with('…'));
    }

    #[test]
    fn the_time_of_an_item_stands_still_while_nothing_works_on_it() {
        let mut list = three();
        assert!(list.pause(3_000));
        assert!(!list.pause(9_000), "it stood still already");
        assert_eq!(list.items[0].ms(50_000), 2_000);
        list.go_on(60_000);
        list.go_on(61_000);
        assert_eq!(list.items[0].ms(62_000), 4_000);
        // The clock is not stored: a program that starts again has nothing at work.
        let stored: List = serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!((stored.items[0].since_ms, stored.items[0].status), (0, Status::InProgress));
        // An item that waits again does not go on counting.
        let (list, _) = made(Some(&list), UPDATE_NAME, r#"{"start":3}"#, 65_000);
        assert_eq!((list.items[0].ms(99_000), list.items[2].ms(66_000)), (7_000, 1_000));
    }

    #[test]
    fn a_message_of_the_user_takes_only_a_finished_list_away() {
        let list = three();
        assert_eq!(seen(&list.after_user()), "1p 2t 3t");
        assert_eq!(list.after_user().items[0].since_ms, 0);
        let (over, _) = made(Some(&list), UPDATE_NAME, r#"{"done":[1,2,3]}"#, 0);
        assert!(over.after_user().is_empty());
    }

    #[test]
    fn the_model_is_reminded_when_it_matters() {
        let (list, _) = made(Some(&three()), UPDATE_NAME, r#"{"done":[1]}"#, 0);
        let when = |list: Option<&List>, name: &str| -> Vec<usize> {
            (0..=20).filter(|n| note_after(list, name, *n, *n).is_some()).collect()
        };
        assert_eq!(when(Some(&list), "run_terminal"), [8, 16]);
        assert!(note_after(Some(&list), "run_terminal", 8, 8).unwrap().contains("item 2, \"Fix the bug\""));
        assert_eq!(when(None, "run_terminal"), [2, 6]);
        assert!(note_after(None, crate::chat_title::NAME, 1, 0).unwrap().contains(SHOW_NAME));
        // A list that is done has nothing to be reminded of.
        let (over, _) = made(Some(&list), UPDATE_NAME, r#"{"done":[2,3]}"#, 0);
        assert!(when(Some(&over), "run_terminal").is_empty());
    }

    #[test]
    fn the_model_is_told_every_item_and_its_status() {
        let (list, _) = made(Some(&three()), UPDATE_NAME, r#"{"done":[1]}"#, 0);
        for words in [with_message(&list), with_summary(&list)] {
            assert!(words.contains("1 of 3 done:\n1. [done] Read the code\n2. [in progress] Fix the bug\n3. [to do] Run the tests"), "{words}");
        }
        // The names in the texts are the names of the tools.
        let names: Vec<String> = definitions().iter().map(|one| one["function"]["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, [SHOW_NAME, UPDATE_NAME, CLEAR_NAME]);
        assert!(names.iter().all(|name| is_tool(name)));
        assert!(system_prompt().contains(SHOW_NAME) && system_prompt().contains(UPDATE_NAME));
    }
}

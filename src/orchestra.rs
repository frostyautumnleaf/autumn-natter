// An orchestration: one chat leads several others that all write at the same time.
//
// `/orchestrate 4 32768 <what is wanted>` makes the chat it is sent in the orchestrator of four
// players with a context of 32,768 tokens each. The model of the chat is given the request and one
// tool it has to call first and can call once, `assign_players`: with it every player gets its name,
// its role, its rules, what it has to know, and its first task. From then on the two sides write to
// each other for as long as they need. What a player writes at the end of a turn is its message to the
// orchestrator, and what the orchestrator sends with `message_players` is the player's next message.
//
// A player is like a subchat (see `subchat`): the model's own chat, which the user watches in the side
// bar and does not write in. What is different is the model's processed context. A subchat takes the
// slot of the chat that made it, and the two contexts are written out and read back as they take
// turns. An orchestration has a run of the model of its own, started with a slot for every player and
// one for the orchestrator, so each context stays where it is and all of the players are answered at
// the same time. That run is shared with no other chat, as the run of an evaluation chat is.
//
// The orchestrator writes only while a player rests: its two tools wait for the next message, and a
// player that has written one waits for its answer. So no more answers are written at once than the
// number the user gave.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::ModelSettings;
use crate::tools::extract_object;

// The parts of the tools a player does not have. What speaks to the user, names the chat, shows the
// user how far the work is or hands work on is the orchestrator's, and the one screen of the computer cannot be shared by several.
pub const NOT_FOR_PLAYERS: [&str; 9] = ["ask", "suggest", "hand_out", "title", "tasks", "progress", "subchats", "review", "computer_use"];

pub const COMMAND_WORD: &str = "/orchestrate";
pub const COMMAND_WORDS: &str = "Make this chat the orchestrator of several players: chats that work on parts of your request at the same time and write back and forth with it. Write /orchestrate, how many players write at once, how many tokens of context each one gets, and what you want, such as /orchestrate 3 32768 Compare these three libraries. The model gives every player its role, rules and task, judges what they send back and answers you. /orchestrate off turns it off.";

pub const ASSIGN_NAME: &str = "assign_players";
pub const MESSAGE_NAME: &str = "message_players";
pub const WAIT_NAME: &str = "wait_for_players";

// The most chats a run of llama.cpp is asked for in the Model tab is 32, and the orchestrator is one
// of them. Autumn Engine takes as many, and Strata answers eight at the most.
pub const MOST_PLAYERS: u32 = 31;
pub const MOST_PLAYERS_STRATA: u32 = 7;
// Below the least there is no room for the head of a chat and an answer; above the most the number is
// a slip of the hand.
pub const LEAST_CONTEXT: u32 = 2_048;
pub const MOST_CONTEXT: u32 = 4_194_304;

const LONGEST_NAME: usize = 40;

// The most times in a row the orchestrator is sent back to work after it stopped too early.
pub const MOST_REMINDERS: usize = 3;

pub fn is_tool(name: &str) -> bool {
    matches!(name, ASSIGN_NAME | MESSAGE_NAME | WAIT_NAME)
}

// What makes a chat an orchestrator, kept on its meta.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Orchestra {
    // How many players may be at work at once, and the context of each in tokens.
    pub players: u32,
    pub context: u32,
    // The players have their parts: the one call of `assign_players` is spent.
    #[serde(default)]
    pub assigned: bool,
}

impl Orchestra {
    // The words of the tag over the chat composer.
    pub fn words(&self) -> String {
        format!("{}, {} tokens each", players_words(self.players), grouped(self.context))
    }
}

// Where a player is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    // At work, or waiting to be set going.
    #[default]
    Working,
    // Its message is written, and it rests until the orchestrator writes to it.
    Resting,
    // Stopped by the orchestrator or with it, in the middle of its work.
    Stopped,
}

// What a player is, kept on its meta: whose it is, the part it was given, and what was written
// between it and the orchestrator and is not read yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Player {
    // The chat that leads it.
    pub parent: String,
    // Its place among the players, from 1.
    pub number: u32,
    pub name: String,
    pub role: String,
    pub rules: String,
    // What only this player was told, and what all of them were.
    pub context: String,
    pub shared: String,
    pub task: String,
    // The other players, a line for each.
    #[serde(default)]
    pub others: Vec<String>,
    #[serde(default)]
    pub phase: Phase,
    // Goes up whenever the player is set to work, so that the end of a turn that was stopped is not
    // taken for the end of the one that came after it.
    #[serde(default)]
    pub turn: u64,
    // Messages of the orchestrator the player has not read yet.
    #[serde(default)]
    pub mail: Vec<String>,
    // Messages of the player the orchestrator has not read yet.
    #[serde(default)]
    pub letters: Vec<String>,
    // The orchestration is over, and the player goes as soon as its turn has ended.
    #[serde(skip)]
    pub leaving: bool,
}

// ---------------------------------------------------------------- the command

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    On { players: u32, context: u32 },
    Off,
}

const USAGE: &str = "Write /orchestrate, the number of players, the context of each in tokens, and what you want, such as /orchestrate 3 32768 Compare these three libraries";

// A whole number of the command. `32k` is read as 32 times 1024, for that is how the size of a
// context is often said.
fn number(word: &str) -> Option<u32> {
    let (digits, times) = match word.strip_suffix(['k', 'K']) {
        Some(rest) => (rest, 1024),
        None => (word, 1),
    };
    if digits.is_empty() || !digits.chars().all(|one| one.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok().and_then(|n| u32::try_from(n * times).ok())
}

// Read what follows the command: the two numbers and the request, or `off`. `most` is how many
// players the engine of the model can answer at once.
pub fn parse(rest: &str, most: u32) -> Result<(Request, String), String> {
    let rest = rest.trim_start();
    let cut = |text: &str| -> (String, String) {
        let end = text.find(char::is_whitespace).unwrap_or(text.len());
        (text[..end].to_string(), text[end..].trim_start().to_string())
    };
    let (first, after) = cut(rest);
    if first.eq_ignore_ascii_case("off") {
        return Ok((Request::Off, after));
    }
    let (second, message) = cut(&after);
    let (Some(players), Some(context)) = (number(&first), number(&second)) else {
        return Err(String::from(USAGE));
    };
    if !(1..=most).contains(&players) {
        return Err(format!("The number of players must be from 1 to {most} for this model"));
    }
    if !(LEAST_CONTEXT..=MOST_CONTEXT).contains(&context) {
        return Err(format!(
            "The context of each player must be from {} to {} tokens",
            grouped(LEAST_CONTEXT),
            grouped(MOST_CONTEXT)
        ));
    }
    Ok((Request::On { players, context }, message))
}

// How many players a run on this engine can answer at once.
pub fn most_players(engine: &str) -> u32 {
    if engine == crate::engines::STRATA { MOST_PLAYERS_STRATA } else { MOST_PLAYERS }
}

// ---------------------------------------------------------------- the run

// The settings the model of an orchestration is loaded with, over the settings of the model: a slot
// for every player and one for the orchestrator, each with the context the user gave. llama.cpp is
// told the context of all the slots together, Strata and Autumn Engine the context of one.
pub fn apply(settings: &mut ModelSettings, owner: &str, set: &Orchestra) {
    let slots = set.players + 1;
    settings.parallel = slots;
    settings.ctx_size = if settings.engine == crate::engines::STRATA || settings.engine == crate::autumn::ENGINE {
        set.context
    } else {
        set.context.saturating_mul(slots)
    };
    // The arguments of the user are the last word of the command line, so a size written among them
    // would undo the two above.
    settings.extra_args = without_sizes(&settings.extra_args);
    settings.orchestra = Some(format!("{owner}:{}:{}", set.players, set.context));
}

// The arguments of the user without those that size the run.
fn without_sizes(text: &str) -> String {
    const WITH_VALUE: [&str; 6] = ["-c", "--ctx-size", "--context", "--max-context", "-np", "--parallel"];
    const ALONE: [&str; 2] = ["-kvu", "--kv-unified"];
    let parts = crate::util::split_args(text);
    let mut kept: Vec<String> = Vec::new();
    let mut dropped = false;
    let mut at = 0;
    while at < parts.len() {
        let name = parts[at].split('=').next().unwrap_or_default();
        if WITH_VALUE.contains(&name) {
            dropped = true;
            at += if parts[at].contains('=') { 1 } else { 2 };
            continue;
        }
        if ALONE.contains(&name) {
            dropped = true;
            at += 1;
            continue;
        }
        kept.push(parts[at].clone());
        at += 1;
    }
    // Text with nothing to drop stays as the user wrote it.
    if !dropped {
        return text.to_string();
    }
    kept.iter()
        .map(|part| {
            if part.contains('"') {
                format!("'{part}'")
            } else if part.is_empty() || part.contains(char::is_whitespace) || part.contains('\'') {
                format!("\"{part}\"")
            } else {
                part.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------- the words

fn players_words(count: u32) -> String {
    if count == 1 { String::from("1 player") } else { format!("{count} players") }
}

// 32768 as 32,768.
pub fn grouped(count: u32) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, one) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(one);
    }
    out
}

// What the orchestrator is told, in the head of its chat, for as long as the orchestration is on. It
// says nothing of how far the work has come, so the head stays the same and is read once.
pub fn main_prompt(set: &Orchestra) -> String {
    format!(
        "ORCHESTRATION — you lead {players}\n\n\
         You are the orchestrator. You lead up to {players}: other chats that all work at the same time, each in a context of its own of {context} tokens. You split the work, judge what comes back, and answer the user.\n\n\
         1. Begin the user's request with {assign}. It gives every player its name, role, rules, context and first task, and it can be called only once. Give each one a part it can do while the others work; one that first needs the result of another gets an empty task, and its task with {message} when that result is there. Look around with your other tools first only as far as you need to split the work well.\n\
         2. The result of that call is the first message a player writes back. Judge every message against the task: is it complete, is it right, is there evidence, does it agree with what the others wrote?\n\
         3. Answer with {message}: say what is wrong or missing, answer a question, pass on what another player found, or give the next task. You and every player can write to each other as often as the work needs. A message sets a player to work, so write only what gives it something to do; players at work go on by themselves, and {wait} waits for what they write next.\n\
         4. When you have what the user asked for and no player is at work any more, write the whole answer yourself, once, from the results you judged. The user sees only what you write in this chat, never the messages of the players.\n\n\
         A player knows only what you write to it. It does not see this conversation, the user, or the other players. Do not do a player's work yourself while it is at it.",
        players = players_words(set.players),
        context = grouped(set.context),
        assign = ASSIGN_NAME,
        message = MESSAGE_NAME,
        wait = WAIT_NAME,
    )
}

// What a player is told at the end of its head. `files` says whether it can reach the working folder.
pub fn player_prompt(player: &Player, files: bool) -> String {
    let mut parts = vec![format!(
        "PLAYER — your part in work led by an orchestrator\n\n\
         You are {name}. You are one of several chats that work at the same time, each on its own part. The orchestrator, another chat, gave you your part, judges what you write and puts the results together. The user is not here and cannot answer you.",
        name = player.name,
    )];
    for (title, words) in [
        ("Your role", &player.role),
        ("Your rules", &player.rules),
        ("What every player was told", &player.shared),
        ("What only you were told", &player.context),
    ] {
        if !words.trim().is_empty() {
            parts.push(format!("{title}:\n{}", words.trim()));
        }
    }
    if !player.others.is_empty() {
        parts.push(format!("The other players:\n- {}", player.others.join("\n- ")));
    }
    parts.push(String::from(
        "How you write to the orchestrator: the answer you end your turn with is sent to it as your message. It sees only that text, not your thinking, your tool calls or their results. Its reply is your next message, and you can write to each other as often as the work needs.\n\n\
         Work until your task is done before you end your turn. Then write the whole result: short, with the evidence, and with what you could not do or check. If you cannot go on without a decision, a fact or the result of another player, end your turn with that question.",
    ));
    if files {
        parts.push(String::from(
            "You share the working folder with the other players. Put a long result in a file there and name the file in your message. Do not change a file that belongs to another player's part.",
        ));
    }
    parts.join("\n\n")
}

// The word that sends an orchestrator back to its first step when it stopped without it.
pub fn assign_reminder(set: &Orchestra) -> String {
    format!(
        "[The players have no parts yet, so nothing is being worked on. Call {ASSIGN_NAME} now and give up to {} a name, role, rules, context and first task for the user's request.]",
        players_words(set.players)
    )
}

// The same for one that stopped while players are at work or wrote what it has not read.
pub fn open_reminder(working: &[String], unread: &[String]) -> String {
    let mut said = Vec::new();
    if !unread.is_empty() {
        said.push(format!("You have not read the messages of {}.", unread.join(", ")));
    }
    if !working.is_empty() {
        said.push(format!("Still at work: {}.", working.join(", ")));
    }
    format!(
        "[The work is not finished. {} Call {WAIT_NAME} with \"all\" to wait until they have written. If you no longer need them, name them in the `stop` of {MESSAGE_NAME}. Then answer the user.]",
        said.join(" ")
    )
}

// The prompt of a handoff summary of the orchestrator, with what the summary must keep of the players.
pub fn handoff_prompt(prompt: &str, names: &[String]) -> String {
    if names.is_empty() {
        return prompt.to_string();
    }
    format!(
        "{prompt}\n\nThis chat leads players, other chats that keep their own context: {}. Keep for each of them, under its exact name: the part it has, what it reported, what you made of it, and what it still owes.",
        names.join(", ")
    )
}

// What the orchestrator is given when players wrote to it: their messages, and where everyone is.
pub fn report(letters: &[(String, String)], working: &[String], resting: &[String], stopped: &[String]) -> String {
    let mut parts: Vec<String> = letters
        .iter()
        .map(|(name, words)| format!("Message from {name}:\n\n{}", words.trim()))
        .collect();
    let mut state = Vec::new();
    for (title, names) in [("Still at work", working), ("Done, resting until you give them more work", resting), ("Stopped", stopped)] {
        if !names.is_empty() {
            state.push(format!("{title}: {}.", names.join(", ")));
        }
    }
    if letters.is_empty() {
        parts.push(String::from("No player has written anything new, and none is at work."));
    }
    let next = if working.is_empty() {
        format!("Send work back or give a next task with {MESSAGE_NAME}, or answer the user if you have everything.")
    } else {
        format!("Those at work go on by themselves: call {WAIT_NAME} for what they write next. Use {MESSAGE_NAME} only to give a player something to do.")
    };
    parts.push(format!("{}\n{next}", state.join(" ")).trim().to_string());
    parts.join("\n\n---\n\n")
}

// The message a player leaves when its turn ended without an answer.
pub fn no_answer(why: &str) -> String {
    let why = why.trim();
    if why.is_empty() {
        String::from("(This player stopped without an answer. Write to it to have it go on.)")
    } else {
        format!("(This player stopped without an answer: {why})")
    }
}

// The messages of the orchestrator a player reads at the start of a turn.
pub fn mail_words(mail: &[String]) -> String {
    mail.iter().map(|one| one.trim()).collect::<Vec<_>>().join("\n\n")
}

// ---------------------------------------------------------------- the tools

const WAIT_WORDS: &str = "\"first\" (the default) returns as soon as one player writes back, and the others go on working. \"all\" returns when every player has written. Use \"all\" only when you can do nothing with a part of the results.";

fn wait_part() -> Value {
    json!({ "type": "string", "enum": ["first", "all"], "description": WAIT_WORDS })
}

pub fn definitions(set: &Orchestra) -> Vec<Value> {
    vec![assign_definition(set.players), message_definition(), wait_definition()]
}

fn assign_definition(most: u32) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": ASSIGN_NAME,
            "description": format!(
                "Give the players their parts and start them, all at the same time. Call it once, at the beginning of the work: a second call is refused. You have {}; use as many as there are parts that can be done side by side. A player sees nothing but what you write here, so write for a stranger, with exact paths, names and numbers. The result is the first message that comes back.",
                players_words(most)
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "shared_context": {
                        "type": "string",
                        "description": "What every player has to know: what the user wants, the facts, files and decisions so far."
                    },
                    "players": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": most,
                        "description": "One entry for each player.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "description": "A short name you will write to it by, such as Researcher." },
                                "role": { "type": "string", "description": "Who it is and what it answers for." },
                                "rules": { "type": "string", "description": "What it must and must not do, and what its messages to you must hold." },
                                "context": { "type": "string", "description": "What only this player has to know. Empty if there is nothing." },
                                "task": { "type": "string", "description": "Its first task, and how to tell that it is done. Empty for a player that first needs the result of another: it waits until you write to it." }
                            },
                            "required": ["name", "role", "rules", "context", "task"]
                        }
                    },
                    "wait_for": wait_part()
                },
                "required": ["players"]
            }
        }
    })
}

fn message_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": MESSAGE_NAME,
            "description": format!("Give players something to do and wait for what they write back: answer a question, send work back with what is wrong, pass on what another player found, or give a next task. Every message sets its player to work again, even one that was done, so send no thanks, no news and no word to go on: players go on by themselves, and {WAIT_NAME} waits for them. A player that is still at work reads your message when it has finished its turn. The result is what the players wrote to you, and who is still at work."),
            "parameters": {
                "type": "object",
                "properties": {
                    "messages": {
                        "type": "array",
                        "description": "One entry for each player you write to.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "to": { "type": "string", "description": "The name of the player, or \"all\" when every one of them has something to do." },
                                "message": { "type": "string", "description": "What you tell it. It sees nothing else of what happened here." }
                            },
                            "required": ["to", "message"]
                        }
                    },
                    "stop": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Names of players whose work is no longer needed. They stop at once."
                    },
                    "wait_for": wait_part()
                },
                "required": []
            }
        }
    })
}

fn wait_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": WAIT_NAME,
            "description": "Wait for a player to write back, and get what it wrote. It sends nothing, so the players go on with their work undisturbed. Call it whenever players are still at work and you have nothing to tell them. The result is what they wrote to you, and who is still at work.",
            "parameters": {
                "type": "object",
                "properties": { "wait_for": wait_part() },
                "required": []
            }
        }
    })
}

// One player's part, as the orchestrator wrote it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub role: String,
    pub rules: String,
    pub context: String,
    pub task: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub shared: String,
    pub parts: Vec<Part>,
    pub all: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letters {
    // Who each message is for, as it was written, and the message.
    pub messages: Vec<(String, String)>,
    pub stop: Vec<String>,
    pub all: bool,
}

fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = extract_object(text).unwrap_or(text);
    serde_json::from_str::<Value>(cut).ok().filter(Value::is_object)
}

// The words of a value: a text as it is, a list as lines, and anything else as it is written.
fn plain(value: &Value) -> String {
    match value {
        Value::String(one) => one.trim().to_string(),
        Value::Null => String::new(),
        Value::Array(list) => list.iter().map(plain).filter(|one| !one.is_empty()).map(|one| format!("- {one}")).collect::<Vec<_>>().join("\n"),
        other => other.to_string(),
    }
}

fn word(call: &Value, keys: &[&str]) -> String {
    keys.iter().find_map(|key| call.get(*key)).map(plain).unwrap_or_default()
}

// The list under a key. Some models write a list as a text that holds one, or one entry without the
// list around it.
fn list(call: &Value, keys: &[&str]) -> Vec<Value> {
    let Some(held) = keys.iter().find_map(|key| call.get(*key)) else { return Vec::new() };
    match held {
        Value::Array(list) => list.clone(),
        Value::String(text) => match serde_json::from_str::<Value>(text.trim()) {
            Ok(Value::Array(list)) => list,
            Ok(one @ Value::Object(_)) => vec![one],
            _ if text.trim().is_empty() => Vec::new(),
            _ => vec![held.clone()],
        },
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

fn waits_for_all(call: &Value) -> bool {
    word(call, &["wait_for", "wait"]).eq_ignore_ascii_case("all")
}

// What `assign_players` was given, or why nothing can be made of it. `most` is the number of players
// the user asked for.
pub fn assign_args(raw: &str, most: u32) -> Result<Parts, String> {
    let refused = |why: String| Err(format!("Nothing ran, and the players are still to be assigned: {why}"));
    let Some(call) = object(raw) else {
        return refused(String::from("the call has no readable arguments."));
    };
    let mut parts: Vec<Part> = Vec::new();
    for (at, one) in list(&call, &["players", "assignments"]).iter().enumerate() {
        if !one.is_object() {
            return refused(format!("entry {} of `players` must hold name, role, rules, context and task.", at + 1));
        }
        let part = Part {
            name: word(one, &["name", "player"]),
            role: word(one, &["role", "roles"]),
            rules: word(one, &["rules", "rule"]),
            context: word(one, &["context", "context_info", "background"]),
            task: word(one, &["task", "first_task", "task_details", "instructions"]),
        };
        parts.push(part);
    }
    if parts.is_empty() {
        return refused(String::from("`players` is empty. Give each player a name, role, rules, context and task."));
    }
    if parts.len() > most as usize {
        return refused(format!(
            "you named {} players and there is room for {most}. Put the work into {most} or fewer parts.",
            parts.len()
        ));
    }
    // One that has nothing to begin with waits to be written to, but somebody has to begin.
    if parts.iter().all(|part| part.task.is_empty()) {
        return refused(String::from("no player has a task, so none of them would begin."));
    }
    // Every player is written to by its name, so no two have the same one.
    let mut taken: Vec<String> = Vec::new();
    for (at, part) in parts.iter_mut().enumerate() {
        let mut name: String = part.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_NAME).collect();
        if name.is_empty() || name.eq_ignore_ascii_case("all") {
            name = format!("Player {}", at + 1);
        }
        let first = name.clone();
        let mut more = 2;
        while taken.iter().any(|one| one.eq_ignore_ascii_case(&name)) {
            name = format!("{first} {more}");
            more += 1;
        }
        taken.push(name.clone());
        part.name = name;
    }
    Ok(Parts { shared: word(&call, &["shared_context", "shared", "context"]), parts, all: waits_for_all(&call) })
}

// What `message_players` was given.
pub fn message_args(raw: &str) -> Result<Letters, String> {
    if raw.trim().is_empty() {
        return Ok(Letters::default());
    }
    let Some(call) = object(raw) else {
        return Err(String::from("Nothing was sent: the call has no readable arguments."));
    };
    const TO: [&str; 3] = ["to", "player", "name"];
    const TEXT: [&str; 4] = ["message", "text", "content", "answer"];
    let mut entries = list(&call, &["messages"]);
    // One message written without the list around it.
    if entries.is_empty() && TO.iter().any(|key| call.get(*key).is_some()) {
        entries.push(call.clone());
    }
    let mut messages = Vec::new();
    for (at, one) in entries.iter().enumerate() {
        let (to, text) = (word(one, &TO), word(one, &TEXT));
        if to.is_empty() || text.is_empty() {
            return Err(format!("Nothing was sent: entry {} of `messages` needs both `to` and `message`.", at + 1));
        }
        messages.push((to, text));
    }
    let stop = list(&call, &["stop"]).iter().map(plain).filter(|one| !one.is_empty()).collect();
    Ok(Letters { messages, stop, all: waits_for_all(&call) })
}

// What `wait_for_players` was given: whether it waits for all of them. A message in it would be lost
// without a word, so it is refused.
pub fn wait_args(raw: &str) -> Result<bool, String> {
    let made = message_args(raw)?;
    if !made.messages.is_empty() || !made.stop.is_empty() {
        return Err(format!("Nothing was sent: {WAIT_NAME} only waits. Write to the players, or stop them, with {MESSAGE_NAME}."));
    }
    Ok(made.all)
}

// The player a name means: the name itself, whatever its case, or the number of the player.
pub fn find<'a>(names: &'a [(String, String)], wanted: &str) -> Option<&'a str> {
    let wanted = wanted.trim().trim_matches(['"', '\'', '@']);
    if let Some((id, _)) = names.iter().find(|(_, name)| name.eq_ignore_ascii_case(wanted)) {
        return Some(id);
    }
    let number: usize = wanted.to_ascii_lowercase().trim_start_matches("player").trim_start_matches([' ', '#', '_']).parse().ok()?;
    names.get(number.checked_sub(1)?).map(|(id, _)| id.as_str())
}

// ---------------------------------------------------------------- the block of a call

// Every value of a text parameter in arguments that may still be arriving, in the order they come.
fn values(raw: &str, key: &str) -> Vec<String> {
    let mark = format!("\"{key}\"");
    raw.match_indices(&mark)
        .map(|(at, _)| crate::tools::partial_text(&raw[at..], key))
        .filter(|one| !one.trim().is_empty())
        .collect()
}

// The one thing a call is about, for the header of its block: the names of the players.
pub fn partial_words(name: &str, raw: &str) -> String {
    if name == WAIT_NAME {
        return String::from(if object(raw).is_some_and(|call| waits_for_all(&call)) { "all of them" } else { "the next message" });
    }
    let mut names = values(raw, if name == ASSIGN_NAME { "name" } else { "to" });
    names.dedup();
    names.join(", ")
}

// The body of the block of a call: what was written to each player, to be read by the user.
pub fn shown(name: &str, raw: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    if name == WAIT_NAME {
        out.push(partial_words(name, raw));
    } else if name == ASSIGN_NAME {
        let Ok(made) = assign_args(raw, u32::MAX) else { return crate::tools::live_arguments(raw) };
        out.push(made.parts.iter().map(|one| one.name.as_str()).collect::<Vec<_>>().join(", "));
        if !made.shared.is_empty() {
            out.push(format!("For every player:\n{}", made.shared));
        }
        for part in &made.parts {
            let mut lines = vec![format!("{}:", part.name)];
            for (title, words) in [("Role", &part.role), ("Rules", &part.rules), ("Context", &part.context), ("Task", &part.task)] {
                if !words.is_empty() {
                    lines.push(format!("{title}: {words}"));
                }
            }
            out.push(lines.join("\n"));
        }
    } else {
        let Ok(made) = message_args(raw) else { return crate::tools::live_arguments(raw) };
        if !made.messages.is_empty() {
            out.push(partial_words(name, raw));
        }
        out.extend(made.messages.iter().map(|(to, text)| format!("To {to}:\n{text}")));
        if !made.stop.is_empty() {
            out.push(format!("Stopped: {}", made.stop.join(", ")));
        }
    }
    out.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_may_wait_for_its_first_task_as_long_as_one_begins() {
        let made = assign_args(r#"{"players":[{"name":"Writer","task":"Write it"},{"name":"Critic","role":"Judge it","task":""}]}"#, 3).unwrap();
        assert_eq!(made.parts[1].task, "");
        let why = assign_args(r#"{"players":[{"name":"Writer"},{"name":"Critic","task":" "}]}"#, 3).unwrap_err();
        assert!(why.contains("still to be assigned") && why.contains("none of them would begin"), "{why}");
    }

    #[test]
    fn the_two_numbers_and_the_request_are_read_from_what_follows_the_command() {
        let on = |players, context| Request::On { players, context };
        assert_eq!(parse("4 32768 Compare them", 31).unwrap(), (on(4, 32768), String::from("Compare them")));
        assert_eq!(parse("  2   8k\nTwo\nlines", 31).unwrap(), (on(2, 8192), String::from("Two\nlines")));
        assert_eq!(parse("3 4096", 31).unwrap(), (on(3, 4096), String::new()));
        assert_eq!(parse("off", 31).unwrap(), (Request::Off, String::new()));
        // A request that begins with numbers of its own keeps them.
        assert_eq!(parse("2 4096 10 files are here", 31).unwrap().1, "10 files are here");
        for bad in ["", "3", "three 4096 go", "3 much go", "-1 4096 go", "3.5 4096 go", "Compare them"] {
            assert!(parse(bad, 31).unwrap_err().contains("/orchestrate 3 32768"), "{bad}");
        }
        assert!(parse("0 4096 go", 31).unwrap_err().contains("from 1 to 31"));
        assert!(parse("8 4096 go", most_players(crate::engines::STRATA)).unwrap_err().contains("from 1 to 7"));
        assert!(parse("3 100 go", 31).unwrap_err().contains("2,048"));
        assert!(parse("3 99999999999999 go", 31).is_err());
    }

    #[test]
    fn the_run_has_a_slot_for_every_player_and_one_for_the_orchestrator() {
        let set = Orchestra { players: 3, context: 16_384, assigned: false };
        let mut settings = ModelSettings {
            ctx_size: 131_072,
            parallel: 1,
            extra_args: String::from("--threads 8 -c 131072 --parallel=1 -kvu --chat-template-file \"my file\""),
            ..ModelSettings::default()
        };
        apply(&mut settings, "chat1", &set);
        // llama.cpp shares the size it is given between the slots.
        assert_eq!((settings.parallel, settings.ctx_size), (4, 65_536));
        assert_eq!(settings.extra_args, "--threads 8 --chat-template-file \"my file\"");
        assert_eq!(settings.orchestra.as_deref(), Some("chat1:3:16384"));
        assert!(!serde_json::to_string(&settings).unwrap().contains("chat1"), "never kept with the settings");
        // Strata and Autumn Engine are told the size of one conversation.
        for engine in [crate::engines::STRATA, crate::autumn::ENGINE] {
            let mut one = ModelSettings { engine: String::from(engine), ..ModelSettings::default() };
            apply(&mut one, "chat1", &set);
            assert_eq!((one.parallel, one.ctx_size), (4, 16_384), "{engine}");
        }
        assert_eq!(without_sizes("--flag 'a  b'"), "--flag 'a  b'", "nothing to drop, nothing changed");
    }

    #[test]
    fn the_parts_of_the_players_are_read_and_a_call_that_lacks_something_is_refused() {
        let raw = r#"{"shared_context":"A parser","players":[
            {"name":"Reader","role":"Reads","rules":["Cite files","Change nothing"],"context":"","task":"Read it"},
            {"name":"reader","role":"Reads too","rules":"","context":"src","task":"Read src"},
            {"name":"","role":"Tests","rules":"","context":"","task":"Test it"}],"wait_for":"all"}"#;
        let made = assign_args(raw, 3).unwrap();
        assert_eq!(made.shared, "A parser");
        assert!(made.all);
        let names: Vec<&str> = made.parts.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["Reader", "reader 2", "Player 3"], "no two have one name");
        assert_eq!(made.parts[0].rules, "- Cite files\n- Change nothing");
        assert!(assign_args(raw, 2).unwrap_err().contains("room for 2"));
        assert!(assign_args(r#"{"players":[]}"#, 2).unwrap_err().contains("empty"));
        assert!(assign_args(r#"{"players":[{"name":"A","role":"b"}]}"#, 2).unwrap_err().contains("none of them would begin"));
        assert!(assign_args("nothing", 2).is_err());
        // A list written as a text, which some models do.
        let text = json!({ "players": r#"[{"name":"A","role":"b","task":"c"}]"# }).to_string();
        assert_eq!(assign_args(&text, 2).unwrap().parts[0].task, "c");
    }

    #[test]
    fn a_message_finds_its_player_by_name_or_number() {
        let made = message_args(r#"{"messages":[{"to":"Reader","message":"Again"}],"stop":["Tester"],"wait_for":"first"}"#).unwrap();
        assert_eq!(made.messages, [(String::from("Reader"), String::from("Again"))]);
        assert_eq!((made.stop, made.all), (vec![String::from("Tester")], false));
        assert_eq!(message_args(r#"{"to":"Reader","message":"One"}"#).unwrap().messages.len(), 1);
        assert_eq!(message_args("{}").unwrap(), Letters::default(), "it only waits");
        assert!(message_args(r#"{"messages":[{"to":"Reader"}]}"#).is_err());
        let names = [(String::from("a"), String::from("Reader")), (String::from("b"), String::from("Code tester"))];
        assert_eq!(find(&names, "reader"), Some("a"));
        assert_eq!(find(&names, "@Code Tester"), Some("b"));
        assert_eq!(find(&names, "Player 2"), Some("b"));
        assert_eq!(find(&names, "3"), None);
        assert_eq!(find(&names, "Writer"), None);
    }

    #[test]
    fn each_side_is_told_its_part_and_nothing_of_the_state_of_the_work() {
        let set = Orchestra { players: 3, context: 16_384, assigned: false };
        let head = main_prompt(&set);
        assert!(head.contains("3 players") && head.contains("16,384") && head.contains(ASSIGN_NAME) && head.contains(MESSAGE_NAME) && head.contains(WAIT_NAME));
        assert_eq!(head, main_prompt(&Orchestra { assigned: true, ..set.clone() }), "the head does not change on the way");
        let player = Player {
            name: String::from("Reader"),
            role: String::from("Reads the code"),
            rules: String::from("Change nothing"),
            shared: String::from("A parser in Rust"),
            others: vec![String::from("Tester: runs the tests")],
            ..Default::default()
        };
        let own = player_prompt(&player, true);
        for words in ["You are Reader", "Reads the code", "Change nothing", "A parser in Rust", "Tester: runs the tests", "working folder"] {
            assert!(own.contains(words), "{words}");
        }
        assert!(!own.contains("What only you were told"), "an empty part is left out");
        assert!(!player_prompt(&player, false).contains("working folder"));
        assert_eq!(definitions(&set)[0]["function"]["parameters"]["properties"]["players"]["maxItems"], 3);
    }

    #[test]
    fn waiting_is_a_tool_of_its_own_that_sends_nothing() {
        assert_eq!(wait_args(""), Ok(false));
        assert_eq!(wait_args("{}"), Ok(false));
        assert_eq!(wait_args(r#"{"wait_for":"all"}"#), Ok(true));
        assert!(wait_args(r#"{"messages":[{"to":"Reader","message":"Again"}]}"#).unwrap_err().contains(MESSAGE_NAME));
        assert!(open_reminder(&[String::from("Reader")], &[]).contains(WAIT_NAME));
        assert!(report(&[], &[String::from("Reader")], &[], &[]).contains(WAIT_NAME));
    }

    #[test]
    fn a_report_holds_the_messages_and_where_everyone_is() {
        let names = |list: &[&str]| list.iter().map(|one| one.to_string()).collect::<Vec<_>>();
        let said = report(&[(String::from("Reader"), String::from("Done."))], &names(&["Tester"]), &names(&["Reader"]), &[]);
        assert!(said.starts_with("Message from Reader:\n\nDone."), "{said}");
        assert!(said.contains("Still at work: Tester.") && said.contains("resting until you give them more work: Reader."), "{said}");
        assert!(report(&[], &[], &names(&["Reader"]), &[]).contains("none is at work"));
    }

    #[test]
    fn the_block_of_a_call_names_the_players_while_it_is_written() {
        assert_eq!(partial_words(ASSIGN_NAME, r#"{"players":[{"name":"Reader","role":"x"},{"name":"Tes"#), "Reader, Tes");
        assert_eq!(partial_words(WAIT_NAME, ""), "the next message");
        assert_eq!(shown(WAIT_NAME, r#"{"wait_for":"all"}"#), "all of them");
        assert_eq!(shown(MESSAGE_NAME, r#"{"stop":["Tester"]}"#), "Stopped: Tester");
        let body = shown(MESSAGE_NAME, r#"{"messages":[{"to":"Reader","message":"Again"}]}"#);
        assert_eq!(body, "Reader\n\nTo Reader:\nAgain");
        assert_eq!(grouped(4_194_304), "4,194,304");
        assert_eq!(grouped(512), "512");
    }
}

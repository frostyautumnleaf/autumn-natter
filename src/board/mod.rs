//! The board beside a chat: cards with ideas, facts and questions, joined by threads. The user and the
//! model work on it at the same time, and in an orchestra every player does.
//!
//! What keeps it honest and small is done here and not left to the model: a fact needs a source that can be
//! opened, nothing is put up twice, a call adds a handful of cards at most, what the user wrote is theirs,
//! and what was ruled out stays in sight with its reason. Where the cards stand is worked out in
//! `plane`: the model names groups and threads and never a coordinate.
//!
//! A board belongs to a chat, and to the subchats and players of it. Everyone who works on it is a reader.
//! For each the board holds what they last saw of it, so the result of every call, and the next
//! message of the user, begins with what the others did meanwhile and nothing else.

pub mod plane;
#[cfg(test)]
mod tests;
mod words;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use crate::{config, store};

pub use words::{asked, definitions, headline, system_prompt};

pub const ADD_NAME: &str = "board_add";
pub const CHANGE_NAME: &str = "board_change";
pub const READ_NAME: &str = "board_read";

pub fn is_tool(name: &str) -> bool {
    matches!(name, ADD_NAME | CHANGE_NAME | READ_NAME)
}

const MOST_CARDS: usize = 400;
// The most cards one call adds, and one answer. A model would fill the wall.
pub const MOST_AT_ONCE: usize = 8;
pub const MOST_IN_ANSWER: usize = 16;
const LONGEST: usize = 1_200;
const LONGEST_SOURCE: usize = 600;
const LONGEST_NAME: usize = 60;
// How many steps of the user can be undone.
const MOST_STEPS: usize = 60;
// The cards that were taken away and may still have to be told to a reader.
const MOST_GONE: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Idea,
    Fact,
    Question,
}

impl Kind {
    fn read(word: &str) -> Option<Kind> {
        Some(match word.trim().to_lowercase().as_str() {
            "" | "idea" | "hypothesis" | "guess" | "note" | "suggestion" => Kind::Idea,
            "fact" | "evidence" | "finding" => Kind::Fact,
            "question" => Kind::Question,
            _ => return None,
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            Kind::Idea => "idea",
            Kind::Fact => "fact",
            Kind::Question => "question",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    #[default]
    None,
    // The two that say what the user likes, and are the user's alone.
    Favourite,
    Later,
    // It stays on the board with the reason, so nobody goes down that way again.
    Out,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    #[default]
    Relates,
    Supports,
    Contradicts,
    LeadsTo,
}

impl How {
    fn read(word: &str) -> Option<How> {
        Some(match word.trim().to_lowercase().replace([' ', '-'], "_").as_str() {
            "" | "relates" | "relates_to" | "related" | "connected" | "link" => How::Relates,
            "supports" | "support" | "for" | "confirms" | "proves" => How::Supports,
            "contradicts" | "contradict" | "against" | "refutes" | "disproves" => How::Contradicts,
            "leads_to" | "leads" | "causes" | "then" | "answers" => How::LeadsTo,
            _ => return None,
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            How::Relates => "relates to",
            How::Supports => "supports",
            How::Contradicts => "contradicts",
            How::LeadsTo => "leads to",
        }
    }
}

fn is_false(on: &bool) -> bool {
    !on
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    /// Where a fact is from: a place in a file, an address, or the words themselves.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default)]
    pub mark: Mark,
    /// Why it is ruled out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Who wrote it: nothing for the model of the chat, `USER`, or the name of a player.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// The file of a picture, as `picture` serves it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    pub x: f64,
    pub y: f64,
    /// The user put it where it is, so tidying up is the only thing that moves it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub held: bool,
    #[serde(default)]
    pub when: i64,
}

pub const USER: &str = "you";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub how: How,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

/// What a reader saw of a card, small enough to be kept for each of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Print {
    text: u32,
    source: u32,
    group: u32,
    kind: Kind,
    mark: Mark,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    cards: BTreeMap<String, Print>,
    threads: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub layout: plane::Layout,
    pub cards: Vec<Card>,
    #[serde(default)]
    pub threads: Vec<Thread>,
    // The number of the next card. A number is never given twice, for the words of the chat name cards.
    #[serde(default)]
    next: usize,
    #[serde(default)]
    seen: BTreeMap<String, Seen>,
    // The cards that were taken away, by their number, with their first words.
    #[serde(default)]
    gone: Vec<(String, String)>,
}

// What one step of the user changed, to undo it.
struct Step {
    id: u64,
    by: String,
    before: Vec<Card>,
    after: Vec<Card>,
    threads: (Vec<Thread>, Vec<Thread>),
}

impl Step {
    fn is_something(&self) -> bool {
        !self.before.is_empty() || !self.after.is_empty() || self.threads.0 != self.threads.1
    }
}

#[derive(Default)]
struct Held {
    board: Board,
    rev: u64,
    steps: Vec<Step>,
    undone: Vec<Step>,
}

static HELD: LazyLock<Mutex<HashMap<String, Arc<Mutex<Held>>>>> = LazyLock::new(Default::default);

fn root() -> PathBuf {
    let place = config::paths().data.join("boards");
    std::path::absolute(&place).unwrap_or(place)
}

fn file_of(chat: &str) -> PathBuf {
    root().join(format!("{}.json", store::sanitize_name(chat)))
}

fn pictures_of(chat: &str) -> PathBuf {
    root().join(store::sanitize_name(chat))
}

fn held(chat: &str) -> Arc<Mutex<Held>> {
    let mut all = HELD.lock().unwrap_or_else(|broken| broken.into_inner());
    all.entry(chat.to_string())
        .or_insert_with(|| {
            let board = fs::read(file_of(chat)).ok().and_then(|words| serde_json::from_slice(&words).ok()).unwrap_or_default();
            Arc::new(Mutex::new(Held { board, ..Held::default() }))
        })
        .clone()
}

/// How many cards the board of a chat has, and a number that goes up with every change.
pub fn brief(chat: &str) -> (usize, u64) {
    let held = held(chat);
    let held = held.lock().unwrap_or_else(|broken| broken.into_inner());
    (held.board.cards.len(), held.rev)
}

/// The board goes with its chat.
pub fn forget(chat: &str) {
    if let Ok(mut all) = HELD.lock() {
        all.remove(chat);
    }
    let _ = fs::remove_file(file_of(chat));
    let place = pictures_of(chat);
    if place.is_dir() {
        let _ = fs::remove_dir_all(place);
    }
}

pub fn look(chat: &str) -> (Board, u64) {
    let held = held(chat);
    let held = held.lock().unwrap_or_else(|broken| broken.into_inner());
    (held.board.clone(), held.rev)
}

// Change a board and keep it. Nothing is written when the change is refused.
fn change<T>(chat: &str, by: &str, act: impl FnOnce(&mut Board) -> Result<T, String>) -> Result<(T, u64), String> {
    let held = held(chat);
    let mut held = held.lock().map_err(|_| "The board is busy")?;
    let mut made = held.board.clone();
    let out = act(&mut made)?;
    if made == held.board {
        return Ok((out, 0));
    }
    let place = file_of(chat);
    let words = serde_json::to_vec(&made).map_err(|problem| problem.to_string())?;
    fs::create_dir_all(root()).map_err(|problem| problem.to_string())?;
    let beside = place.with_extension("new");
    fs::write(&beside, words).and_then(|()| fs::rename(&beside, &place)).map_err(|problem| format!("The board could not be written: {problem}"))?;
    let step = step_between(&held.board, &made, by);
    let shown = step.is_something() || made.title != held.board.title || made.layout != held.board.layout;
    held.board = made;
    // What a reader has seen is kept as well, and is nothing the page has to draw.
    held.rev += u64::from(shown);
    let id = if step.is_something() { step.id } else { 0 };
    if step.is_something() {
        held.steps.push(step);
        if held.steps.len() > MOST_STEPS {
            held.steps.remove(0);
        }
        if by == USER {
            held.undone.clear();
        }
    }
    Ok((out, id))
}

fn step_between(before: &Board, after: &Board, by: &str) -> Step {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let differs = |one: &Card, other: &Board| other.card(&one.id) != Some(one);
    Step {
        id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        by: by.to_string(),
        before: before.cards.iter().filter(|one| differs(one, after)).cloned().collect(),
        after: after.cards.iter().filter(|one| differs(one, before)).cloned().collect(),
        threads: (before.threads.clone(), after.threads.clone()),
    }
}

// Every card of a step is put as it was, but for those that somebody changed since.
fn turn(board: &mut Board, from: &[Card], to: &[Card], threads: (&[Thread], &[Thread])) {
    for one in from {
        let same = board.card(&one.id) == Some(one);
        if same && !to.iter().any(|other| other.id == one.id) {
            board.remove(&one.id);
        }
    }
    for one in to {
        let then = from.iter().find(|other| other.id == one.id);
        match board.cards.iter_mut().find(|other| other.id == one.id) {
            Some(now) => {
                if then == Some(now) {
                    *now = one.clone();
                }
            }
            None if then.is_none() => {
                board.gone.retain(|(id, _)| *id != one.id);
                board.cards.push(one.clone());
            }
            None => {}
        }
    }
    let (from, to) = threads;
    board.threads.retain(|one| to.contains(one) || !from.contains(one));
    for one in to {
        let ends = board.card(&one.from).is_some() && board.card(&one.to).is_some();
        if ends && !from.contains(one) && !board.threads.iter().any(|other| other.joins(&one.from, &one.to)) {
            board.threads.push(one.clone());
        }
    }
}

/// Undo the last step of the user, or bring it again. With the number of a step, that one, whoever made it.
pub fn undo(chat: &str, again: bool, id: Option<u64>) -> Result<(), String> {
    let step = {
        let held = held(chat);
        let mut held = held.lock().map_err(|_| "The board is busy")?;
        let list = if again { &mut held.undone } else { &mut held.steps };
        let at = list.iter().rposition(|one| id.map_or(one.by == USER, |id| one.id == id));
        list.remove(at.ok_or("There is nothing to undo")?)
    };
    let (from, to, threads) = if again {
        (&step.before, &step.after, (&step.threads.0[..], &step.threads.1[..]))
    } else {
        (&step.after, &step.before, (&step.threads.1[..], &step.threads.0[..]))
    };
    let made = change(chat, "", |board| {
        turn(board, from, to, threads);
        Ok(())
    });
    if let Ok(mut held) = held(chat).lock() {
        // The way back is a step of its own only in the other list.
        let made = made.as_ref().map_or(0, |(_, id)| *id);
        held.steps.retain(|one| one.id != made);
        if again { held.steps.push(step) } else { held.undone.push(step) }
    }
    made.map(|_| ())
}

impl Thread {
    fn joins(&self, one: &str, two: &str) -> bool {
        (self.from == one && self.to == two) || (self.from == two && self.to == one)
    }
    fn key(&self) -> String {
        format!("{}>{}:{}", self.from, self.to, self.how.word())
    }
}

// A number that stands for a text, the same in every run of the program.
fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

impl Card {
    fn print(&self) -> Print {
        Print { text: hash(&self.text), source: hash(&self.source), group: hash(&self.group), kind: self.kind, mark: self.mark }
    }
}

// The text without its form, to find what says the same.
fn plain_words(text: &str) -> BTreeSet<String> {
    const EMPTY: [&str; 26] = [
        "a", "an", "the", "to", "of", "and", "or", "in", "on", "for", "with", "is", "are", "be", "it", "that", "this", "as", "by", "at", "from", "could", "can",
        "would", "should", "use",
    ];
    text.to_lowercase()
        .split(|one: char| !one.is_alphanumeric())
        .filter(|word| !word.is_empty() && !EMPTY.contains(word))
        .map(|word| word.strip_suffix('s').filter(|short| short.len() > 3).unwrap_or(word).to_string())
        .collect()
}

fn says_the_same(one: &str, two: &str) -> bool {
    let (one, two) = (plain_words(one), plain_words(two));
    if one.is_empty() || two.is_empty() {
        return false;
    }
    let both = one.intersection(&two).count() as f64;
    both / (one.union(&two).count() as f64) >= 0.8
}

// One line, or as many as were written, without what no card needs.
fn clean(text: &str, most: usize) -> String {
    let lines: Vec<&str> = text.trim().lines().map(str::trim_end).collect();
    let text = lines.join("\n");
    if text.chars().count() <= most {
        return text;
    }
    let mut cut: String = text.chars().take(most - 1).collect();
    cut.push('…');
    cut
}

fn one_line(text: &str, most: usize) -> String {
    clean(&text.split_whitespace().collect::<Vec<_>>().join(" "), most)
}

/// One who works on the board.
#[derive(Clone, Debug, Default)]
pub struct Reader {
    /// The chat, by which the board remembers what was seen.
    pub chat: String,
    /// The name of a player; nothing for the model of the chat.
    pub name: String,
    /// The folder the chat works in, for the sources that are files.
    pub workdir: PathBuf,
    /// How many cards this answer has added already.
    pub added: usize,
}

impl Board {
    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|one| one.id == id)
    }

    // A card by the way a model writes its number: `c3`, `C3`, `3`, `#3`, `[c3]`.
    fn find(&self, asked: &str) -> Option<String> {
        let digits: String = asked.trim().trim_matches(['[', ']', '#', '(', ')']).trim_start_matches(['c', 'C']).to_string();
        digits.parse::<usize>().ok().map(|n| format!("c{n}")).filter(|id| self.card(id).is_some())
    }

    fn need(&self, asked: &str) -> Result<String, String> {
        self.find(asked).ok_or_else(|| match self.gone.iter().find(|(id, _)| *id == asked.trim().to_lowercase()) {
            Some(_) => format!("{} is not on the board any more", asked.trim()),
            None => format!("there is no card {}", asked.trim()),
        })
    }

    fn remove(&mut self, id: &str) {
        if let Some(at) = self.cards.iter().position(|one| one.id == id) {
            let card = self.cards.remove(at);
            self.threads.retain(|one| one.from != id && one.to != id);
            self.gone.push((card.id, one_line(&card.text, 80)));
            if self.gone.len() > MOST_GONE {
                self.gone.remove(0);
            }
        }
    }

    // The name of a group as the board has it already, so that one is not made twice by its spelling.
    fn group_named(&self, asked: &str) -> String {
        let mut asked = one_line(asked, LONGEST_NAME);
        // Written like a name in a program, `where_it_stands` is still a heading.
        if !asked.contains(' ') {
            asked = asked.replace('_', " ");
        }
        self.cards.iter().find(|one| one.group.eq_ignore_ascii_case(&asked)).map_or(asked, |one| one.group.clone())
    }

    fn new_id(&mut self) -> String {
        let highest = self.cards.iter().filter_map(|one| one.id[1..].parse::<usize>().ok()).max().unwrap_or(0);
        self.next = self.next.max(highest) + 1;
        format!("c{}", self.next)
    }

    fn join(&mut self, from: &str, to: &str, how: How, label: &str, by: &str) -> Result<(), String> {
        if from == to {
            return Err(format!("{from} cannot be joined to itself"));
        }
        self.threads.retain(|one| !one.joins(from, to));
        self.threads.push(Thread { from: from.into(), to: to.into(), how, label: one_line(label, LONGEST_NAME), by: by.into() });
        Ok(())
    }

    fn all_seen(&self) -> Seen {
        Seen { cards: self.cards.iter().map(|one| (one.id.clone(), one.print())).collect(), threads: self.threads.iter().map(Thread::key).collect() }
    }

    /// What the others did since this reader last saw the board, in as few words as it takes. The reader
    /// has seen it from then on.
    fn catch_up(&mut self, reader: &str) -> String {
        let now = self.all_seen();
        let told = match self.seen.get(reader) {
            // One who never looked is told what there is, not what changed.
            None => String::new(),
            Some(seen) => self.differences(seen),
        };
        self.seen.insert(reader.to_string(), now);
        told
    }

    fn by_words(by: &str) -> &str {
        match by {
            USER => "the user",
            "" => "the main chat",
            name => name,
        }
    }

    fn differences(&self, seen: &Seen) -> String {
        const MOST: usize = 14;
        let mut out: Vec<String> = Vec::new();
        for card in &self.cards {
            let Some(old) = seen.cards.get(&card.id) else {
                let state = match card.mark {
                    Mark::Out => format!(", ruled out: {}", card.why),
                    Mark::Favourite => ", a favourite".into(),
                    Mark::Later => ", for later".into(),
                    Mark::None => String::new(),
                };
                let group = if card.group.is_empty() { String::new() } else { format!(" in \"{}\"", card.group) };
                out.push(format!("{} added {} ({}{state}){group}: {}", Self::by_words(&card.by), card.id, card.kind.word(), self.told_text(card, 300)));
                continue;
            };
            let new = card.print();
            let mut what: Vec<String> = Vec::new();
            if new.text != old.text {
                what.push(format!("now says: {}", self.told_text(card, 300)));
            }
            if new.kind != old.kind {
                what.push(format!("is a{} {} now", if card.kind == Kind::Idea { "n" } else { "" }, card.kind.word()));
            }
            if new.source != old.source {
                what.push(if card.source.is_empty() { "has no source any more".into() } else { format!("has the source {}", one_line(&card.source, 160)) });
            }
            if new.mark != old.mark {
                what.push(match card.mark {
                    Mark::None => match old.mark {
                        Mark::Out => "is open again, not ruled out".into(),
                        _ => "is no longer marked".into(),
                    },
                    Mark::Favourite => "is a favourite of the user".into(),
                    Mark::Later => "is good, but for later".into(),
                    Mark::Out => format!("is ruled out{}", if card.why.is_empty() { String::new() } else { format!(": {}", card.why) }),
                });
            }
            if new.group != old.group {
                what.push(if card.group.is_empty() { "is in no group".into() } else { format!("is in the group \"{}\"", card.group) });
            }
            if !what.is_empty() {
                out.push(format!("{} {}", card.id, what.join("; ")));
            }
        }
        let gone: Vec<String> = seen
            .cards
            .keys()
            .filter(|id| self.card(id).is_none())
            .map(|id| match self.gone.iter().find(|(one, _)| one == id) {
                Some((_, text)) => format!("{id} (\"{text}\")"),
                None => id.clone(),
            })
            .collect();
        if !gone.is_empty() {
            out.push(format!("removed: {}", gone.join(", ")));
        }
        let new: Vec<String> = self.threads.iter().filter(|one| !seen.threads.contains(&one.key())).map(|one| one.told()).collect();
        if !new.is_empty() {
            out.push(format!("new threads: {}", new.join("; ")));
        }
        let now: BTreeSet<String> = self.threads.iter().map(Thread::key).collect();
        let cut: Vec<&str> = seen
            .threads
            .iter()
            .filter(|key| !now.contains(*key))
            .filter_map(|key| key.split_once(':').map(|(ends, _)| ends))
            // One that went with its card, or that only means something else now, is told already.
            .filter(|ends| ends.split_once('>').is_some_and(|(from, to)| self.card(from).is_some() && self.card(to).is_some() && !self.threads.iter().any(|one| one.joins(from, to))))
            .collect();
        if !cut.is_empty() {
            out.push(format!("threads cut: {}", cut.join(", ").replace('>', " to ")));
        }
        if out.len() > MOST {
            let more = out.len() - MOST;
            out.truncate(MOST);
            out.push(format!("and {more} more changes: read the board"));
        }
        out.iter().map(|one| format!("- {one}")).collect::<Vec<_>>().join("\n")
    }

    fn told_text(&self, card: &Card, most: usize) -> String {
        let mut words = one_line(&card.text, most);
        if !card.picture.is_empty() {
            words = if words.is_empty() { String::from("a picture") } else { format!("{words} (with a picture)") };
        }
        words
    }
}

impl Thread {
    fn told(&self) -> String {
        let label = if self.label.is_empty() { String::new() } else { format!(" ({})", self.label) };
        format!("{} {} {}{label}", self.from, self.how.word(), self.to)
    }
}

// ---- where a fact is from

// Whether a source can be looked up, and the source as the card shows it.
fn source_of(workdir: &Path, asked: &str) -> Result<String, String> {
    let words = clean(asked, LONGEST_SOURCE);
    let low = words.to_lowercase();
    if words.chars().count() < 3 {
        return Err("a fact needs a source: a place in a file (src/main.rs:12), an address, or the words of a log, a command or the user. Without one it is an idea".into());
    }
    const NONE: [&str; 14] = [
        "general knowledge", "common knowledge", "my knowledge", "own knowledge", "training data", "well known", "well-known", "common sense", "unknown", "n/a", "none",
        "assumption", "model knowledge", "experience",
    ];
    if NONE.iter().any(|none| low == *none || (low.len() < 60 && low.contains(none) && !low.contains("://"))) {
        return Err(format!("\"{words}\" is no source that can be looked up. Find one, or add it as an idea"));
    }
    if words.contains("://") || words.contains(char::is_whitespace) {
        return Ok(words);
    }
    // One word is the name of a file when it looks like one, and then the file has to be there.
    let name = file_in(&words);
    let looks = name.contains('/') || name.contains('\\') || Path::new(name).extension().is_some_and(|end| end.len() <= 5 && end.to_string_lossy().chars().any(char::is_alphabetic));
    if !looks || low.starts_with("www.") {
        return Ok(words);
    }
    let place = crate::safecopy::inward(workdir, &workdir.join(name));
    if place.exists() {
        Ok(words)
    } else {
        Err(format!("the file {name} is not there"))
    }
}

/// The name of the file in a source like `src/main.rs:12-20`.
pub fn file_in(source: &str) -> &str {
    let mut name = source;
    while let Some((before, after)) = name.rsplit_once(':') {
        let number = !after.is_empty() && after.chars().all(|one| one.is_ascii_digit() || matches!(one, '-' | ',' | 'L'));
        if !number || before.is_empty() {
            break;
        }
        name = before;
    }
    name
}

// ---- the tools

fn list_of<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    match &value[key] {
        Value::Array(all) => all.iter().collect(),
        Value::Null => Vec::new(),
        one => vec![one],
    }
}

fn word_of(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| match &value[*key] {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

/// What came of a call.
pub struct Made {
    pub ok: bool,
    pub output: String,
    pub added: Vec<String>,
}

/// Run one of the tools for a reader. `chat` is the one the board belongs to.
pub fn run(chat: &str, reader: &Reader, name: &str, raw: &str) -> Made {
    let args: Value = match serde_json::from_str(if raw.trim().is_empty() { "{}" } else { raw }) {
        Ok(args) => args,
        Err(problem) => return Made { ok: false, output: format!("The arguments are not valid JSON: {problem}"), added: Vec::new() },
    };
    let made = change(chat, &reader.name, |board| {
        let fresh = !board.seen.contains_key(&reader.chat) && !board.cards.is_empty();
        let news = board.catch_up(&reader.chat);
        let (ok, words, added) = match name {
            ADD_NAME => add(board, reader, &args),
            CHANGE_NAME => alter(board, reader, &args),
            _ => (true, read(board, &word_of(&args, &["card", "id"])), Vec::new()),
        };
        // What a reader does itself is no news to it.
        let now = board.all_seen();
        board.seen.insert(reader.chat.clone(), now);
        let mut parts = Vec::new();
        // The whole board says it better than the changes do.
        if name != READ_NAME {
            if !news.is_empty() {
                parts.push(format!("Changed on the board since you last saw it:\n{news}"));
            } else if fresh {
                parts.push(format!("There were {} cards on the board already, which you have not read: use {READ_NAME}.", board.cards.len() - added.len()));
            }
        }
        parts.push(words);
        Ok((ok, parts.join("\n\n"), added))
    });
    match made {
        Ok(((ok, output, added), _)) => Made { ok, output, added },
        Err(problem) => Made { ok: false, output: problem, added: Vec::new() },
    }
}

fn add(board: &mut Board, reader: &Reader, args: &Value) -> (bool, String, Vec<String>) {
    let mut asked = list_of(args, "cards");
    if asked.is_empty() && args["text"].is_string() {
        asked = vec![args];
    }
    if asked.is_empty() {
        return (false, "Say which cards to add: cards, a list of {kind, text}.".into(), Vec::new());
    }
    if let Some(title) = args["title"].as_str().filter(|_| board.title.is_empty() && !std::ptr::eq(asked[0], args)) {
        board.title = one_line(title, LONGEST_NAME);
    }
    let mut left = MOST_AT_ONCE.min(MOST_IN_ANSWER.saturating_sub(reader.added));
    let mut refused: Vec<String> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    // The number each card of the call was given, for the threads between them.
    let mut given: Vec<Option<String>> = Vec::new();
    let mut cut = 0;
    for (n, one) in asked.iter().enumerate() {
        given.push(None);
        let text = clean(&match one { Value::String(text) => text.clone(), one => word_of(one, &["text", "content", "title"]) }, LONGEST);
        let short = one_line(&text, 60);
        let mut refuse = |why: String| refused.push(format!("{}. \"{short}\": {why}", n + 1));
        if text.is_empty() {
            refuse("it has no text".into());
            continue;
        }
        if left == 0 || board.cards.len() >= MOST_CARDS {
            cut += 1;
            continue;
        }
        let Some(kind) = Kind::read(&word_of(one, &["kind", "type"])) else {
            refuse("a card is an idea, a fact or a question".into());
            continue;
        };
        if let Some(same) = board.cards.iter().find(|card| says_the_same(&card.text, &text)) {
            given[n] = Some(same.id.clone());
            let state = if same.mark == Mark::Out { format!(", ruled out{}", if same.why.is_empty() { String::new() } else { format!(": {}", same.why) }) } else { String::new() };
            refuse(format!("the board has it already as {}{state}", same.id));
            continue;
        }
        let source = word_of(one, &["source"]);
        let source = if kind == Kind::Fact || !source.trim().is_empty() {
            match source_of(&reader.workdir, &source) {
                Ok(source) => source,
                Err(why) => {
                    refuse(why);
                    continue;
                }
            }
        } else {
            String::new()
        };
        let id = board.new_id();
        let group = board.group_named(&word_of(one, &["group"]));
        board.cards.push(Card { id: id.clone(), kind, text, source, group, by: reader.name.clone(), when: store::now_secs(), ..Card::default() });
        given[n] = Some(id.clone());
        added.push(id);
        left -= 1;
    }
    let mut loose = Vec::new();
    for (n, one) in asked.iter().enumerate() {
        let Some(from) = given[n].clone() else { continue };
        for link in list_of(one, "links") {
            let (to, how, label) = match link {
                Value::String(to) => (to.clone(), String::new(), String::new()),
                link => (word_of(link, &["to", "card", "id"]), word_of(link, &["how", "kind", "type"]), word_of(link, &["label"])),
            };
            // `#2` is the second card of this call.
            let to = match to.trim().strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
                Some(n) => given.get(n.wrapping_sub(1)).cloned().flatten().ok_or_else(|| format!("card #{n} of this call was not added")),
                None => board.need(&to),
            };
            let made = to.and_then(|to| {
                let how = How::read(&how).ok_or_else(|| format!("\"{how}\" is no thread: supports, contradicts, leads_to or relates"))?;
                board.join(&from, &to, how, &label, &reader.name)
            });
            if let Err(why) = made {
                loose.push(format!("the thread from {from}: {why}"));
            }
        }
    }
    plane::place(board, &added);
    let mut out = Vec::new();
    if !added.is_empty() {
        let named: Vec<String> = added.iter().filter_map(|id| board.card(id)).map(|card| format!("{} ({})", card.id, card.kind.word())).collect();
        out.push(format!("Added {}.", named.join(", ")));
        // What stands together, so that one name written in two ways is noticed.
        let mut groups: Vec<&str> = Vec::new();
        for group in added.iter().filter_map(|id| board.card(id)).map(|card| card.group.as_str()).filter(|name| !name.is_empty()) {
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        if !groups.is_empty() {
            let held = |group: &str| board.cards.iter().filter(|card| card.group == group).map(|card| card.id.as_str()).collect::<Vec<_>>().join(", ");
            out.push(format!("Groups: {}.", groups.iter().map(|group| format!("{group} ({})", held(group))).collect::<Vec<_>>().join("; ")));
        }
    }
    if !refused.is_empty() {
        out.push(format!("Not added:\n{}", refused.join("\n")));
    }
    if cut > 0 {
        out.push(if board.cards.len() >= MOST_CARDS {
            format!("The board is full with {MOST_CARDS} cards, so {cut} were left out. Combine or remove some first.")
        } else {
            format!("{cut} more were left out: at most {MOST_AT_ONCE} cards a call and {MOST_IN_ANSWER} an answer. Let the user look at these first, and ask whether they want more.")
        });
    }
    if !loose.is_empty() {
        out.push(format!("Not joined: {}.", loose.join("; ")));
    }
    (!added.is_empty(), out.join("\n"), added)
}

fn alter(board: &mut Board, reader: &Reader, args: &Value) -> (bool, String, Vec<String>) {
    let mut done: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut moved: Vec<String> = Vec::new();
    let theirs = |card: &Card, reader: &Reader| card.by != reader.name;
    for one in list_of(args, "cards") {
        let asked = word_of(one, &["card", "id"]);
        let made = board.need(&asked).and_then(|id| {
            let card = board.card(&id).cloned().ok_or("it is gone")?;
            let mut new = card.clone();
            let mut what = Vec::new();
            if let Some(text) = one["text"].as_str().map(|text| clean(text, LONGEST)).filter(|text| !text.is_empty() && *text != card.text) {
                if theirs(&card, reader) {
                    return Err(format!("{id} is written by {}. Put what you have to say on a card of your own and join the two", Board::by_words(&card.by)));
                }
                new.text = text;
                what.push("new text");
            }
            if let Some(source) = one["source"].as_str().filter(|source| !source.trim().is_empty()) {
                new.source = source_of(&reader.workdir, source)?;
                what.push("source");
            }
            let kind = word_of(one, &["kind"]);
            if !kind.is_empty() {
                new.kind = Kind::read(&kind).ok_or("a card is an idea, a fact or a question")?;
                if new.kind == Kind::Fact && new.source.is_empty() {
                    return Err(format!("{id} becomes a fact only with a source"));
                }
                if new.kind != card.kind {
                    what.push(new.kind.word());
                }
            }
            match word_of(one, &["mark"]).to_lowercase().replace([' ', '-'], "_").as_str() {
                "" => {}
                "out" | "ruled_out" => {
                    let why = one_line(&word_of(one, &["why", "reason"]), 400);
                    if why.is_empty() {
                        return Err(format!("say in \"why\" what rules {id} out"));
                    }
                    if card.mark == Mark::Favourite && card.mark != Mark::Out {
                        return Err(format!("{id} is a favourite of the user. Put the reason on a card that contradicts it, and let the user decide"));
                    }
                    (new.mark, new.why) = (Mark::Out, why);
                    what.push("ruled out");
                }
                "open" | "none" => {
                    if card.mark != Mark::Out {
                        return Err(format!("the mark of {id} is the user's"));
                    }
                    (new.mark, new.why) = (Mark::None, String::new());
                    what.push("open again");
                }
                _ => return Err("favourites and what is for later are marked by the user. You can rule a card out, with the reason in \"why\"".into()),
            }
            if let Some(group) = one["group"].as_str() {
                new.group = board.group_named(group);
                if new.group != card.group {
                    new.held = false;
                    moved.push(id.clone());
                    what.push("moved to its group");
                }
            }
            if what.is_empty() {
                return Err(format!("nothing to change in {id}"));
            }
            if let Some(slot) = board.cards.iter_mut().find(|one| one.id == id) {
                *slot = new;
            }
            Ok(format!("{id}: {}", what.join(", ")))
        });
        match made {
            Ok(words) => done.push(words),
            Err(why) => refused.push(why),
        }
    }
    for one in list_of(args, "connect") {
        let made = board.need(&word_of(one, &["from"])).and_then(|from| {
            let to = board.need(&word_of(one, &["to"]))?;
            let how = word_of(one, &["how", "kind", "type"]);
            let how = How::read(&how).ok_or_else(|| format!("\"{how}\" is no thread: supports, contradicts, leads_to or relates"))?;
            board.join(&from, &to, how, &word_of(one, &["label"]), &reader.name)?;
            Ok(format!("{from} {} {to}", how.word()))
        });
        match made {
            Ok(words) => done.push(words),
            Err(why) => refused.push(why),
        }
    }
    for one in list_of(args, "disconnect") {
        let made = board.need(&word_of(one, &["from"])).and_then(|from| {
            let to = board.need(&word_of(one, &["to"]))?;
            match board.threads.iter().find(|one| one.joins(&from, &to)) {
                None => Err(format!("{from} and {to} are not joined")),
                Some(thread) if thread.by == USER => Err(format!("the thread between {from} and {to} is the user's")),
                Some(_) => {
                    board.threads.retain(|one| !one.joins(&from, &to));
                    Ok(format!("{from} and {to} are not joined any more"))
                }
            }
        });
        match made {
            Ok(words) => done.push(words),
            Err(why) => refused.push(why),
        }
    }
    for one in list_of(args, "remove") {
        let asked = match one { Value::String(id) => id.clone(), one => word_of(one, &["card", "id"]) };
        let made = board.need(&asked).and_then(|id| match board.card(&id) {
            Some(card) if theirs(card, reader) => Err(format!("{id} is written by {}, so you cannot remove it. You can rule it out, with the reason", Board::by_words(&card.by))),
            _ => {
                board.remove(&id);
                Ok(format!("removed {id}"))
            }
        });
        match made {
            Ok(words) => done.push(words),
            Err(why) => refused.push(why),
        }
    }
    if let Some(title) = args["title"].as_str().filter(|title| !title.trim().is_empty()) {
        board.title = one_line(title, LONGEST_NAME);
        done.push("new title".into());
    }
    plane::place(board, &moved);
    let layout = word_of(args, &["layout"]);
    if !layout.is_empty() {
        match plane::Layout::read(&layout) {
            Some(layout) => {
                plane::tidy(board, layout, false);
                done.push(format!("laid out as {}", layout.word()));
            }
            None => refused.push(format!("\"{layout}\" is no layout: clusters, columns or flow")),
        }
    }
    let mut out = Vec::new();
    if !done.is_empty() {
        out.push(format!("Done: {}.", done.join("; ")));
    }
    if !refused.is_empty() {
        out.push(format!("Not done: {}.", refused.join("; ")));
    }
    if out.is_empty() {
        out.push("Say what to change: cards, connect, disconnect, remove, title or layout.".into());
    }
    (!done.is_empty(), out.join("\n"), Vec::new())
}

// ---- the board in words

fn card_line(board: &Board, card: &Card, most: usize) -> String {
    let mark = match card.mark {
        Mark::Favourite => ", favourite of the user",
        Mark::Later => ", good but for later",
        _ => "",
    };
    let by = if card.by.is_empty() { String::new() } else { format!(", by {}", Board::by_words(&card.by)) };
    let mut line = format!("{} ({}{mark}{by}): {}", card.id, card.kind.word(), board.told_text(card, most));
    if !card.source.is_empty() {
        line.push_str(&format!(" [source: {}]", one_line(&card.source, 200)));
    }
    let threads: Vec<String> = board
        .threads
        .iter()
        .filter(|one| one.from == card.id)
        .map(|one| format!("{} {}{}", one.how.word(), one.to, if one.label.is_empty() { String::new() } else { format!(" ({})", one.label) }))
        .collect();
    if !threads.is_empty() {
        line.push_str(&format!(" -> {}", threads.join(", ")));
    }
    line
}

/// The groups in the order they came up, and the cards in none of them last.
pub fn groups_of(board: &Board) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for card in board.cards.iter().filter(|one| !one.group.is_empty()) {
        if !out.contains(&card.group) {
            out.push(card.group.clone());
        }
    }
    out
}

fn read(board: &Board, asked: &str) -> String {
    if board.cards.is_empty() {
        return format!("The board is empty. Put something on it with {ADD_NAME}.");
    }
    if !asked.is_empty() {
        let id = match board.need(asked) {
            Ok(id) => id,
            Err(why) => return format!("{why}. Leave \"card\" out to read the whole board."),
        };
        let Some(card) = board.card(&id) else { return String::new() };
        let mut out = vec![card_line(board, card, LONGEST).replacen(&one_line(&card.text, LONGEST), &card.text, 1)];
        if card.mark == Mark::Out {
            out.push(format!("Ruled out: {}", if card.why.is_empty() { "no reason given" } else { &card.why }));
        }
        for thread in board.threads.iter().filter(|one| one.to == id) {
            if let Some(other) = board.card(&thread.from) {
                out.push(format!("{} it: {}", thread.how.word(), card_line(board, other, 300)));
            }
        }
        for thread in board.threads.iter().filter(|one| one.from == id) {
            if let Some(other) = board.card(&thread.to) {
                out.push(format!("it {}: {}", thread.how.word(), card_line(board, other, 300)));
            }
        }
        return out.join("\n");
    }
    let most = if board.cards.len() > 120 { 110 } else { 400 };
    let mut out = vec![format!(
        "{} - {} {}, {} {}",
        if board.title.is_empty() { "Board" } else { &board.title },
        board.cards.len(),
        if board.cards.len() == 1 { "card" } else { "cards" },
        board.threads.len(),
        if board.threads.len() == 1 { "thread" } else { "threads" }
    )];
    let groups = groups_of(board);
    for group in groups.iter().map(String::as_str).chain([""]) {
        let lines: Vec<String> = board.cards.iter().filter(|one| one.group == group && one.mark != Mark::Out).map(|one| card_line(board, one, most)).collect();
        if !lines.is_empty() {
            let head = match (group, groups.is_empty()) {
                ("", true) => String::new(),
                ("", false) => "\nIN NO GROUP\n".into(),
                (group, _) => format!("\nGROUP \"{group}\"\n"),
            };
            out.push(format!("{head}{}", lines.join("\n")));
        }
    }
    let ruled: Vec<String> = board
        .cards
        .iter()
        .filter(|one| one.mark == Mark::Out)
        .map(|one| format!("{}: {}{}", one.id, one_line(&one.text, 160), if one.why.is_empty() { String::new() } else { format!(" - because: {}", one.why) }))
        .collect();
    if !ruled.is_empty() {
        out.push(format!("\nRULED OUT (do not suggest these again)\n{}", ruled.join("\n")));
    }
    let open = open_ends(board);
    if !open.is_empty() {
        out.push(format!("\nOPEN ENDS\n{}", open.iter().map(|one| format!("- {one}")).collect::<Vec<_>>().join("\n")));
    }
    out.join("\n")
}

/// What is missing or does not fit together: seen by the program, for the model and for the user.
pub fn open_ends(board: &Board) -> Vec<String> {
    let mut out = Vec::new();
    let open = |card: &&Card| card.mark != Mark::Out;
    let reach = |id: &str, how: How| -> Vec<&str> {
        board.threads.iter().filter(|one| one.to == id && one.how == how).filter(|one| board.card(&one.from).as_ref().is_some_and(open)).map(|one| one.from.as_str()).collect()
    };
    for card in board.cards.iter().filter(open) {
        let (with, against) = (reach(&card.id, How::Supports), reach(&card.id, How::Contradicts));
        if !with.is_empty() && !against.is_empty() {
            out.push(format!("{} has both: {} supports it, {} contradicts it", card.id, with.join(", "), against.join(", ")));
        } else if card.kind == Kind::Fact && against.iter().any(|id| board.card(id).is_some_and(|one| one.kind == Kind::Fact)) {
            out.push(format!("two facts contradict each other: {} and {}", card.id, against.join(", ")));
        }
    }
    // Only where evidence is collected at all: a board of loose ideas has no gaps of this sort.
    if board.cards.iter().any(|one| one.kind == Kind::Fact) {
        let bare: Vec<&str> = board
            .cards
            .iter()
            .filter(open)
            .filter(|one| one.kind == Kind::Idea && one.mark != Mark::Later)
            .filter(|one| !board.threads.iter().any(|thread| (thread.to == one.id || thread.from == one.id) && [&thread.from, &thread.to].iter().any(|end| board.card(end).is_some_and(|other| other.kind == Kind::Fact))))
            .map(|one| one.id.as_str())
            .collect();
        if !bare.is_empty() {
            out.push(format!("no fact for or against: {}", bare.join(", ")));
        }
    }
    let asked: Vec<&str> = board
        .cards
        .iter()
        .filter(open)
        .filter(|one| one.kind == Kind::Question && !board.threads.iter().any(|thread| thread.from == one.id || thread.to == one.id))
        .map(|one| one.id.as_str())
        .collect();
    if !asked.is_empty() {
        out.push(format!("questions without an answer: {}", asked.join(", ")));
    }
    out
}

/// What the user did since a reader last saw the board, for the head of the next message. Nothing for one
/// who never looked at it.
pub fn unseen(chat: &str, reader: &str) -> String {
    let there = {
        let (board, _) = look(chat);
        match board.seen.get(reader) {
            None => return if board.cards.is_empty() || !board.cards.iter().any(|one| one.by == USER) { String::new() } else {
                // The user began the board alone: the model is told that there is one.
                let _ = change(chat, "", |board| { board.seen.insert(reader.into(), Seen::default()); Ok(()) });
                unseen(chat, reader)
            },
            Some(seen) => *seen != board.all_seen(),
        }
    };
    if !there {
        return String::new();
    }
    let told = change(chat, "", |board| Ok(board.catch_up(reader))).map(|(told, _)| told).unwrap_or_default();
    if told.is_empty() { told } else { format!("On the board, since you last saw it:\n{told}") }
}

// ---- the hand of the user

/// What the page asks for. The answer is what it needs beside the board, which it asks for again.
pub fn by_hand(chat: &str, asked: &Value) -> Result<Value, String> {
    let number = |value: &Value| value.as_f64().filter(|one| one.is_finite()).map(|one| one.clamp(-100_000.0, 100_000.0));
    let (out, step) = change(chat, USER, |board| match asked["do"].as_str().unwrap_or_default() {
        "add" => {
            let mut made = Vec::new();
            for one in list_of(asked, "cards") {
                let text = clean(&word_of(one, &["text"]), LONGEST);
                let picture = word_of(one, &["picture"]);
                if text.is_empty() && picture.is_empty() {
                    continue;
                }
                if board.cards.len() >= MOST_CARDS {
                    return Err(format!("The board is full with {MOST_CARDS} cards"));
                }
                let id = board.new_id();
                let told = word_of(one, &["kind"]);
                // What ends with a question mark is a question, unless the user says what it is.
                let kind = if told.is_empty() && text.ends_with(['?', '？', '؟']) { Kind::Question } else { Kind::read(&told).unwrap_or_default() };
                let mut source = clean(&word_of(one, &["source"]), LONGEST_SOURCE);
                if kind == Kind::Fact && source.is_empty() {
                    source = String::from("the user says so");
                }
                let place = number(&one["x"]).zip(number(&one["y"]));
                let group = board.group_named(&word_of(one, &["group"]));
                board.cards.push(Card {
                    id: id.clone(), kind, text, source, picture, group, by: USER.into(), when: store::now_secs(), held: place.is_some(),
                    x: place.map_or(0.0, |one| one.0), y: place.map_or(0.0, |one| one.1), ..Card::default()
                });
                if place.is_none() {
                    plane::place(board, std::slice::from_ref(&id));
                }
                if let Ok(to) = board.need(&word_of(one, &["from"])) {
                    board.join(&to, &id, How::read(&word_of(one, &["how"])).unwrap_or_default(), "", USER)?;
                }
                made.push(id);
            }
            Ok(json!({ "cards": made }))
        }
        "change" => {
            for id in list_of(asked, "cards").iter().filter_map(|one| one.as_str()) {
                let id = board.need(id)?;
                let group = asked["group"].as_str().map(|group| board.group_named(group));
                let Some(card) = board.cards.iter_mut().find(|one| one.id == id) else { continue };
                if let Some(text) = asked["text"].as_str().map(|text| clean(text, LONGEST)) {
                    if text.is_empty() && card.picture.is_empty() {
                        return Err("A card needs words. Remove it if it is not needed".into());
                    }
                    if text != card.text {
                        card.text = text;
                        // Words the user changed are the user's from then on.
                        card.by = USER.into();
                    }
                }
                if let Some(source) = asked["source"].as_str() {
                    card.source = clean(source, LONGEST_SOURCE);
                }
                if let Some(kind) = asked["kind"].as_str().and_then(Kind::read) {
                    card.kind = kind;
                }
                if card.kind == Kind::Fact && card.source.is_empty() {
                    card.source = String::from("the user says so");
                } else if card.kind != Kind::Fact && card.source == "the user says so" {
                    card.source.clear();
                }
                if let Some(mark) = asked.get("mark") {
                    card.mark = serde_json::from_value(mark.clone()).map_err(|problem| problem.to_string())?;
                    card.why = if card.mark == Mark::Out { one_line(&word_of(asked, &["why"]), 400) } else { String::new() };
                }
                if let Some(group) = group {
                    card.group = group;
                }
            }
            Ok(json!({}))
        }
        "rename_group" => {
            let (old, new) = (word_of(asked, &["group"]), one_line(&word_of(asked, &["to"]), LONGEST_NAME));
            board.cards.iter_mut().filter(|one| one.group == old).for_each(|one| one.group.clone_from(&new));
            Ok(json!({}))
        }
        "move" => {
            let group = asked["group"].as_str().map(|group| board.group_named(group));
            let mut moved = Vec::new();
            for one in list_of(asked, "cards") {
                let id = board.need(&word_of(one, &["card"]))?;
                moved.push(id.clone());
                let Some(card) = board.cards.iter_mut().find(|one| one.id == id) else { continue };
                if let Some((x, y)) = number(&one["x"]).zip(number(&one["y"])) {
                    (card.x, card.y, card.held) = (x, y, true);
                }
                if let Some(group) = &group {
                    card.group.clone_from(group);
                }
            }
            plane::settle(board, &moved);
            Ok(json!({}))
        }
        "connect" => {
            let (from, to) = (board.need(&word_of(asked, &["from"]))?, board.need(&word_of(asked, &["to"]))?);
            let how = How::read(&word_of(asked, &["how"])).unwrap_or_default();
            board.join(&from, &to, how, &word_of(asked, &["label"]), USER)?;
            Ok(json!({}))
        }
        "disconnect" => {
            let (from, to) = (word_of(asked, &["from"]), word_of(asked, &["to"]));
            board.threads.retain(|one| !one.joins(&from, &to));
            Ok(json!({}))
        }
        "remove" => {
            for id in list_of(asked, "cards").iter().filter_map(|one| one.as_str()) {
                board.remove(id);
            }
            Ok(json!({}))
        }
        "tidy" => {
            let layout = plane::Layout::read(&word_of(asked, &["layout"])).unwrap_or(board.layout);
            plane::tidy(board, layout, true);
            Ok(json!({}))
        }
        "title" => {
            board.title = one_line(&word_of(asked, &["title"]), LONGEST_NAME);
            Ok(json!({}))
        }
        "clear" => {
            for id in board.cards.iter().map(|one| one.id.clone()).collect::<Vec<_>>() {
                board.remove(&id);
            }
            Ok(json!({}))
        }
        // The cards of the board of another chat, beside those of this one.
        "bring" => {
            let (other, _) = look(&word_of(asked, &["from"]));
            if other.cards.is_empty() {
                return Err("That board is empty".into());
            }
            if board.cards.len() + other.cards.len() > MOST_CARDS {
                return Err(format!("Together they are more than {MOST_CARDS} cards"));
            }
            let (left, top) = plane::beside(board, &other);
            let mut names: HashMap<String, String> = HashMap::new();
            for card in &other.cards {
                let id = board.new_id();
                names.insert(card.id.clone(), id.clone());
                if !card.picture.is_empty() {
                    let to = pictures_of(chat);
                    let _ = fs::create_dir_all(&to);
                    let _ = fs::copy(pictures_of(&word_of(asked, &["from"])).join(&card.picture), to.join(&card.picture));
                }
                board.cards.push(Card { id, x: card.x + left, y: card.y + top, ..card.clone() });
            }
            for thread in &other.threads {
                if let (Some(from), Some(to)) = (names.get(&thread.from), names.get(&thread.to)) {
                    board.threads.push(Thread { from: from.clone(), to: to.clone(), ..thread.clone() });
                }
            }
            if board.title.is_empty() {
                board.title.clone_from(&other.title);
            }
            Ok(json!({ "cards": other.cards.len() }))
        }
        _ => Err("That is not something the board can do".into()),
    })?;
    let mut out = out;
    out["ok"] = json!(true);
    out["step"] = json!(step);
    Ok(out)
}

/// Keep a picture the user put on the board. The name is what the card holds.
pub fn keep_picture(chat: &str, bytes: &[u8]) -> Result<String, String> {
    const LARGEST: usize = 24 << 20;
    if bytes.len() > LARGEST {
        return Err("The picture is larger than 24 MB".into());
    }
    let read = image::load_from_memory(bytes).map_err(|_| "That is no picture the program can read")?;
    // Larger than a card ever shows it is only slow.
    let small = if read.width().max(read.height()) > 1600 { read.thumbnail(1600, 1600) } else { read };
    let place = pictures_of(chat);
    fs::create_dir_all(&place).map_err(|problem| problem.to_string())?;
    let name = format!("{}.png", store::new_id());
    small.save(place.join(&name)).map_err(|problem| problem.to_string())?;
    Ok(name)
}

/// Where a picture of a board is, by the name on its card.
pub fn picture(chat: &str, name: &str) -> Option<PathBuf> {
    let good = !name.is_empty() && name.chars().all(|one| one.is_ascii_alphanumeric() || one == '.') && !name.contains("..");
    let place = pictures_of(chat).join(name);
    (good && place.is_file()).then_some(place)
}

/// The board as a page of Markdown.
pub fn markdown(chat: &str) -> String {
    let (board, _) = look(chat);
    let mut out = vec![format!("# {}", if board.title.is_empty() { "Board" } else { &board.title })];
    let groups = groups_of(&board);
    for group in groups.iter().map(String::as_str).chain([""]) {
        let cards: Vec<&Card> = board.cards.iter().filter(|one| one.group == group && one.mark != Mark::Out).collect();
        if cards.is_empty() {
            continue;
        }
        if !groups.is_empty() {
            out.push(format!("\n## {}", if group.is_empty() { "Other" } else { group }));
        }
        out.push(String::new());
        out.extend(cards.iter().map(|card| words::markdown_line(&board, card)));
    }
    let ruled: Vec<&Card> = board.cards.iter().filter(|one| one.mark == Mark::Out).collect();
    if !ruled.is_empty() {
        out.push("\n## Ruled out\n".into());
        out.extend(ruled.iter().map(|card| words::markdown_line(&board, card)));
    }
    out.push(String::new());
    out.join("\n")
}

/// Put the board into the folder of the chat as `board.md`, beside one that is there already.
pub fn save(chat: &str, folder: &Path) -> Result<String, String> {
    let words = markdown(chat);
    for n in 1..100 {
        let name = if n == 1 { String::from("board.md") } else { format!("board-{n}.md") };
        let place = folder.join(&name);
        // What this program wrote and nobody changed is the same text again, and not written twice.
        if fs::read_to_string(&place).is_ok_and(|there| there == words) {
            return Ok(name);
        }
        if !place.exists() {
            fs::write(&place, &words).map_err(|problem| problem.to_string())?;
            return Ok(name);
        }
    }
    Err("There are too many boards in the folder already".into())
}

/// The chats that have a board.
pub fn kept() -> Vec<String> {
    let Ok(all) = fs::read_dir(root()) else { return Vec::new() };
    all.flatten().filter_map(|one| one.file_name().to_string_lossy().strip_suffix(".json").map(String::from)).collect()
}

/// How many cards a result of `ADD_NAME` says it added.
pub fn added_in(output: &str) -> usize {
    output.lines().find_map(|line| line.strip_prefix("Added c")).map_or(0, |line| line.matches(", c").count() + 1)
}

/// The name of a project and the words of its plan, from an idea and everything that hangs on it.
pub fn project(board: &Board, card: &str) -> Option<(String, String)> {
    let first = board.card(card)?;
    let mut seen: Vec<&Card> = vec![first];
    let mut at = 0;
    while at < seen.len() && seen.len() < 40 {
        let id = &seen[at].id;
        let next = board.threads.iter().filter(|one| one.from == *id || one.to == *id).map(|one| if one.from == *id { &one.to } else { &one.from });
        for other in next.filter_map(|id| board.card(id)) {
            if other.mark != Mark::Out && !seen.iter().any(|one| one.id == other.id) {
                seen.push(other);
            }
        }
        at += 1;
    }
    let name: String = first.text.split(|one: char| !one.is_alphanumeric()).filter(|word| !word.is_empty()).take(4).collect::<Vec<_>>().join(" ");
    let mut words = format!("/plan {}", one_line(&first.text, 400));
    let rest: Vec<String> = seen
        .iter()
        .skip(1)
        .map(|one| format!("- {}{}{}", if one.kind == Kind::Idea { String::new() } else { format!("{}: ", one.kind.word()) }, one_line(&one.text, 400), if one.source.is_empty() { String::new() } else { format!(" ({})", one_line(&one.source, 160)) }))
        .collect();
    if !rest.is_empty() {
        words.push_str(&format!("\n\nWhat we have collected about it:\n{}", rest.join("\n")));
    }
    Some((if name.is_empty() { "New project".into() } else { name }, words))
}

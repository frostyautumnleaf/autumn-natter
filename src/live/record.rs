//! The record of every change of the weights.
//!
//! Each change has a number and is written to the drive before the engine hears of it: what was asked, with all of its
//! numbers, when, and what made it. What came of it is written after that. Nothing is ever taken out of the record. An
//! edit that is undone is marked as undone, and can be put in again.
//!
//! The weights in the memory are always what the file of the model gives after the edits that are in it, one after
//! another in the order of their numbers. To undo one, the engine works the rows it touched out again, from the file and
//! from the edits that stay (`/live/remake`). So any edit can be undone while the others stay, whatever came after it,
//! and one that is put in again comes to its old place.
//!
//! A record belongs to one file of a model, by what is in the file and not by its name. The weights in the memory are gone
//! when the model is unloaded, so the edits that were in it are out from then on, until the user puts them in again.
//!
//! In `live-weights/record/<model>-<key>/`: `edits.jsonl` has a line for everything that happened, `data` the long lists of
//! numbers by the hash of what is in them, and `tried` the changes the experiments made and took back, a file for each.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::edits::{self, Step};
use super::{ask, get, here, lock, moved, packed, Refusal};

/// What made an edit.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct By {
    /// The tool of the window.
    pub tool: String,
    /// Edits that were made with one press have this in common.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// The experiment that worked the edit out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub run: String,
    /// What that experiment said, or the name of the kept edit.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub says: String,
}

impl By {
    /// As a page or the body of an experiment names it. What an experiment found is looked up here.
    pub fn read(from: &Value) -> By {
        let word = |key: &str| from[key].as_str().filter(|text| edits::good_id(text)).unwrap_or("").to_string();
        let run = word("run");
        let found = if run.is_empty() { None } else { super::jobs::kept_run(&run).ok() };
        let says = found.as_ref().and_then(|one| one["result"]["summary"].as_str()).or(from["says"].as_str()).unwrap_or("");
        By { tool: if word("tool").is_empty() { "weights".into() } else { word("tool") }, group: String::new(), run, says: says.chars().take(300).collect() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Written down, and the engine has not answered yet.
    Begun,
    In,
    Undone,
    /// It was in the model when that was unloaded. `last`: of the last time the model had any.
    Out { last: bool },
    /// The engine did not do it.
    Refused,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Begun => "begun",
            State::In => "in",
            State::Undone => "undone",
            State::Out { .. } => "out",
            State::Refused => "refused",
        }
    }
}

#[derive(Clone, Debug)]
struct Edit {
    n: u64,
    at: i64,
    by: By,
    step: Step,
    // The edits that were in the model when this one was made.
    with: BTreeSet<u64>,
    told: Value,
    state: State,
    // An undo, or a putting in, that was written down and has no end yet.
    asked: Option<State>,
    since: i64,
    why: String,
}

impl Edit {
    fn is_direction(&self) -> bool {
        self.step.what == "direction"
    }

    fn name(&self) -> &str {
        self.step.body["name"].as_str().unwrap_or("")
    }

    // Its rows, or none when it is about all of them.
    fn rows(&self) -> Option<(u64, u64)> {
        let body = &self.step.body;
        if let Some(cells) = body["cells"].as_array() {
            let rows: Vec<u64> = cells.iter().filter_map(|cell| cell[0].as_u64()).collect();
            let (first, last) = (*rows.iter().min()?, *rows.iter().max()?);
            return Some((first, last - first + 1));
        }
        Some((body["first"].as_u64().unwrap_or(0), body["count"].as_u64()?))
    }

    fn touches(&self, name: &str, rows: Option<(u64, u64)>) -> bool {
        let over = match (self.rows(), rows) {
            (Some((a, n)), Some((b, m))) => a < b + m && b < a + n,
            _ => true,
        };
        !self.is_direction() && self.name() == name && over
    }

    fn copied(&self) -> bool {
        self.step.body["op"] == "copy"
    }
}

/// The changes an experiment made and took back.
#[derive(Clone, Debug)]
struct Tried {
    run: String,
    kind: String,
    at: i64,
    count: u64,
}

struct Book {
    dir: PathBuf,
    key: String,
    path: String,
    // Records of the file that was at the same place before.
    earlier: usize,
    edits: Vec<Edit>,
    tried: Vec<Tried>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);
// One change after another: what an undo works out must not be overtaken by a change of another page.
static TURN: Mutex<()> = Mutex::new(());
// Counted up with everything that is written, for the pages to see that something happened.
static LINES: AtomicU64 = AtomicU64::new(0);

const LONG: usize = 256;

fn numbers(of: &Value) -> Vec<u64> {
    of.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()
}

impl Book {
    // What a line of the record says. Everything that happens goes through here, when it happens and when it is read again.
    fn take(&mut self, line: &Value) {
        let at = line["at"].as_i64().unwrap_or(0);
        let which = numbers(&line["n"]);
        let why = line["why"].as_str().unwrap_or("");
        match line["e"].as_str().unwrap_or("") {
            "edit" => self.edits.push(Edit {
                n: line["n"].as_u64().unwrap_or(0),
                at,
                by: serde_json::from_value(line["by"].clone()).unwrap_or_default(),
                step: Step { what: line["what"].as_str().unwrap_or("").into(), body: line["body"].clone() },
                with: numbers(&line["with"]).into_iter().collect(),
                told: Value::Null,
                state: State::Begun,
                asked: None,
                since: at,
                why: String::new(),
            }),
            "asked" => {
                let to = if line["to"] == "in" { State::In } else { State::Undone };
                self.each(&which, |one| one.asked = Some(to));
            }
            "stayed" => self.each(&which, |one| one.asked = None),
            to @ ("in" | "undone" | "refused") => self.each(&which, |one| {
                one.state = match to {
                    "in" => State::In,
                    "undone" => State::Undone,
                    _ => State::Refused,
                };
                one.asked = None;
                one.since = at;
                one.why = why.into();
            }),
            "gone" => {
                let some = self.edits.iter().any(|one| matches!(one.state, State::In | State::Begun));
                for one in &mut self.edits {
                    one.state = match (one.state, one.asked.take()) {
                        (State::In | State::Begun, Some(State::Undone)) => State::Undone,
                        (State::Begun, _) => {
                            one.why = "The program ended before the engine had answered".into();
                            State::Out { last: true }
                        }
                        (State::In, _) => State::Out { last: true },
                        (State::Out { last }, _) => State::Out { last: last && !some },
                        (other, _) => other,
                    };
                }
            }
            "tried" => self.tried.push(Tried { run: line["run"].as_str().unwrap_or("").into(), kind: line["kind"].as_str().unwrap_or("").into(), at, count: 0 }),
            "tried_end" => {
                if let Some(one) = self.tried.iter_mut().rev().find(|one| one.run == line["run"]) {
                    one.count = line["count"].as_u64().unwrap_or(0);
                }
            }
            _ => {}
        }
        // What the engine said of an edit, when it was made and each time it was worked out again.
        for (n, told) in line["told"].as_object().into_iter().flatten() {
            if let Some(one) = n.parse().ok().and_then(|n| self.find(n)) {
                one.told = told.clone();
            }
        }
    }

    fn find(&mut self, n: u64) -> Option<&mut Edit> {
        let at = self.edits.binary_search_by_key(&n, |one| one.n).ok()?;
        self.edits.get_mut(at)
    }

    fn each(&mut self, which: &[u64], mut what: impl FnMut(&mut Edit)) {
        for n in which {
            if let Some(one) = self.find(*n) {
                what(one);
            }
        }
    }

    // Write a line, and only then believe it. A line is on the drive when this returns.
    fn note(&mut self, line: Value) -> Result<(), String> {
        append(&self.dir, "edits.jsonl", &line, true)?;
        self.take(&line);
        LINES.fetch_add(1, Ordering::SeqCst);
        moved();
        Ok(())
    }

    // The same when the thing has happened already: then it is believed, written or not.
    fn happened(&mut self, line: Value) {
        if self.note(line.clone()).is_err() {
            self.take(&line);
            LINES.fetch_add(1, Ordering::SeqCst);
            moved();
        }
    }

    fn inside(&self) -> impl Iterator<Item = &Edit> {
        self.edits.iter().filter(|one| one.state == State::In)
    }

    // Lists of numbers are kept beside the record, by what is in them: an experiment uses the same one many times.
    fn put_away(&self, body: &Value) -> Result<Value, String> {
        let mut body = body.clone();
        for key in ["values", "direction"] {
            let Some(text) = body[key].as_str().filter(|text| text.len() > LONG) else { continue };
            let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|_| format!("{key} is not base64"))?;
            let hash = format!("{:x}", Sha256::digest(&bytes));
            let file = self.dir.join("data").join(&hash);
            if !file.exists() {
                let said = |problem: std::io::Error| problem.to_string();
                fs::create_dir_all(self.dir.join("data")).map_err(said)?;
                let new = file.with_extension("new");
                let mut to = fs::File::create(&new).map_err(said)?;
                to.write_all(&bytes).and_then(|()| to.sync_all()).map_err(said)?;
                fs::rename(&new, &file).map_err(said)?;
            }
            body[key] = json!({ "data": hash, "bytes": bytes.len() });
        }
        Ok(body)
    }

    // An edit as the engine takes it.
    fn whole(&self, one: &Edit) -> Result<Step, String> {
        let mut step = one.step.clone();
        for key in ["values", "direction"] {
            let Some(hash) = step.body[key]["data"].as_str().map(String::from) else { continue };
            let bytes = Some(&hash).filter(|hash| edits::good_id(hash)).and_then(|hash| fs::read(self.dir.join("data").join(hash)).ok()).filter(|bytes| format!("{:x}", Sha256::digest(bytes)) == hash);
            let bytes = bytes.ok_or_else(|| format!("The numbers of edit {} are not in the record any more, or are damaged", one.n))?;
            step.body[key] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
        }
        Ok(step)
    }
}

fn append(dir: &Path, name: &str, line: &Value, sure: bool) -> Result<(), String> {
    let said = |problem: std::io::Error| problem.to_string();
    let file = dir.join(name);
    fs::create_dir_all(file.parent().unwrap_or(dir)).map_err(said)?;
    let mut to = fs::OpenOptions::new().create(true).read(true).append(true).open(&file).map_err(said)?;
    // A line that broke off when the program ended is closed first, so that it does not spoil this one.
    let mut text = String::new();
    if to.metadata().map_err(said)?.len() > 0 {
        let mut last = [0u8];
        to.seek(SeekFrom::End(-1)).and_then(|_| to.read_exact(&mut last)).map_err(said)?;
        if last != *b"\n" {
            text.push('\n');
        }
    }
    text.push_str(&line.to_string());
    text.push('\n');
    to.write_all(text.as_bytes()).map_err(said)?;
    if sure {
        to.sync_data().map_err(said)?;
    }
    Ok(())
}

fn lines(file: &Path) -> Vec<Value> {
    let text = fs::read(file).unwrap_or_default();
    text.split(|byte| *byte == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()
}

fn now() -> i64 {
    crate::store::now_secs()
}

// Which file it is: its size, its date and what is at 64 places of it, for every part of a model in several. Reading all
// of it would take minutes with a big model.
fn identity(model_id: &str) -> String {
    let mut hash = Sha256::new();
    for path in crate::gguf::shards(Path::new(model_id)) {
        let read = || -> std::io::Result<Vec<u8>> {
            const PIECE: u64 = 16 << 10;
            let mut file = fs::File::open(&path)?;
            let about = file.metadata()?;
            let changed = about.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
            let mut seen = [about.len().to_le_bytes(), changed.to_le_bytes()].concat();
            for at in 0..64 {
                file.seek(SeekFrom::Start(about.len().saturating_sub(PIECE) / 63 * at))?;
                (&mut file).take(PIECE).read_to_end(&mut seen)?;
            }
            Ok(seen)
        };
        // A model that is no file is known by its name alone.
        hash.update(read().unwrap_or_else(|_| path.to_string_lossy().into_owned().into_bytes()));
    }
    format!("{:x}", hash.finalize())[..16].to_string()
}

fn folder_of(model_id: &str, key: &str) -> PathBuf {
    let stem = Path::new(model_id).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = stem.chars().take(80).map(|one| if one.is_ascii_alphanumeric() || "-_.".contains(one) { one } else { '_' }).collect();
    super::folder("record").join(format!("{name}-{key}"))
}

/// The model is loaded: its record is read. Its weights are those of its file, so no edit is in it.
pub(super) fn open(model_id: &str) {
    let key = identity(model_id);
    let dir = folder_of(model_id, &key);
    let same_place = |entry: &fs::DirEntry| entry.path() != dir && fs::read(entry.path().join("model.json")).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).is_some_and(|about| about["path"] == model_id);
    let earlier = fs::read_dir(super::folder("record")).into_iter().flatten().flatten().filter(same_place).count();
    let mut book = Book { path: model_id.into(), earlier, edits: Vec::new(), tried: Vec::new(), key, dir };
    for line in lines(&book.dir.join("edits.jsonl")) {
        // The numbers go up. A line that says otherwise was not written by this program.
        if line["e"] != "edit" || line["n"].as_u64().is_some_and(|n| n > book.edits.last().map_or(0, |one| one.n)) {
            book.take(&line);
        }
    }
    // The program ended without unloading the model.
    if book.edits.iter().any(|one| matches!(one.state, State::In | State::Begun)) {
        book.happened(json!({ "e": "gone", "at": now() }));
    }
    *lock(&BOOK) = Some(book);
}

/// The model is unloaded, and the edits that were in it are out.
pub(super) fn close() {
    if let Some(mut book) = lock(&BOOK).take() {
        if book.inside().next().is_some() {
            book.happened(json!({ "e": "gone", "at": now() }));
        }
    }
}

fn with_book<T>(what: impl FnOnce(&mut Book) -> T) -> Option<T> {
    lock(&BOOK).as_mut().map(what)
}

fn no_model() -> Refusal {
    Refusal::new(503, "No model is loaded with live weights")
}

/// The steps that are in the model now, as the engine takes them.
pub fn steps() -> Result<Vec<Step>, String> {
    with_book(|book| book.inside().map(|one| book.whole(one)).collect()).unwrap_or_else(|| Ok(Vec::new()))
}

/// The same for a person.
pub fn words() -> Vec<String> {
    with_book(|book| book.inside().map(|one| edits::words(&one.step)).collect()).unwrap_or_default()
}

/// The record and the edits that are in the model, for what an experiment keeps.
pub fn stands() -> (String, Vec<u64>) {
    with_book(|book| (book.key.clone(), book.inside().map(|one| one.n).collect())).unwrap_or_default()
}

/// For every state the pages are told: how many edits are in the model, how many were when it was unloaded, and a number
/// that moves with everything that is written.
pub(super) fn mark(out: &mut Value) {
    let (inside, last) = with_book(|book| (book.inside().count(), book.edits.iter().filter(|one| one.state == State::Out { last: true }).count())).unwrap_or_default();
    out["edits"] = json!(inside);
    out["out"] = json!(last);
    out["record"] = json!(LINES.load(Ordering::SeqCst));
}

// ---- making an edit

// What the engine said, without what is known anyway.
fn short(told: &Value) -> Value {
    let mut out = json!({});
    for key in ["numbers_changed", "numbers_too_small_to_store", "largest_gap", "relative_change", "examples", "rows"] {
        if !told[key].is_null() {
            out[key] = told[key].clone();
        }
    }
    out
}

fn not_written(problem: String) -> Refusal {
    Refusal::new(500, format!("The change could not be recorded, so it was not made: {problem}"))
}

/// Change the model for the user. `undo` takes the last edit back, and `restore` without a name all of the weights'.
pub fn change(what: &str, body: &Value, by: &By) -> Result<Value, Refusal> {
    let _turn = lock(&TURN);
    here()?;
    let which = |of: &dyn Fn(&Edit) -> bool| with_book(|book| book.inside().filter(|one| of(one)).map(|one| one.n).collect::<Vec<u64>>()).unwrap_or_default();
    match what {
        "undo" => match which(&|_| true).last() {
            Some(last) => turn(&[*last], false),
            None => Err(Refusal::new(409, "There is no edit to undo")),
        },
        "restore" if body["name"].is_null() => turn(&which(&|one| !one.is_direction()), false),
        "direction" if body["scale"].as_f64() == Some(0.0) => turn(&which(&|one| one.is_direction() && (body["layer"].is_null() || one.step.body["layer"] == body["layer"])), false),
        _ => make(what, body, by),
    }
}

fn make(what: &str, body: &Value, by: &By) -> Result<Value, Refusal> {
    let mut body = body.clone();
    if what == "change" && body["op"] == "noise" && body["seed"].is_null() {
        body["seed"] = json!(1);
    }
    // The rows a copy is made of may be changed later, or changed back, so the edit holds the numbers themselves.
    if what == "change" && body["op"] == "copy" && body["values"].is_null() {
        let (Some(source), Some(count)) = (body["source"].as_u64(), body["count"].as_u64()) else {
            return Err(Refusal::new(400, "A copy needs the row to copy from, and how many"));
        };
        let numbers = super::rows(body["name"].as_str().unwrap_or(""), source, count, "now").map_err(|why| Refusal::new(why.status, format!("The rows to copy could not be read: {}", why.text)))?;
        body["values"] = json!(packed(&numbers));
    }
    let n = with_book(|book| {
        let n = book.edits.last().map_or(0, |one| one.n) + 1;
        if n == 1 {
            fs::create_dir_all(&book.dir).and_then(|()| fs::write(book.dir.join("model.json"), json!({ "path": book.path, "key": book.key }).to_string())).map_err(|problem| problem.to_string())?;
        }
        let line = json!({ "e": "edit", "n": n, "at": now(), "by": by, "what": what, "body": book.put_away(&body)?, "with": book.inside().map(|one| one.n).collect::<Vec<_>>() });
        book.note(line).map(|()| n)
    });
    let n = n.ok_or_else(no_model)?.map_err(not_written)?;
    let told = ask(&format!("/{what}"), &body);
    let line = match &told {
        Ok(told) => json!({ "e": "in", "n": [n], "at": now(), "told": { n.to_string(): short(told) } }),
        Err(why) => json!({ "e": "refused", "n": [n], "at": now(), "why": why.text }),
    };
    with_book(|book| book.happened(line));
    // An engine that did not answer may have done it all the same: it is told what the rows are to be.
    if matches!(&told, Err(why) if why.status == 0) && what != "direction" {
        let _ = remake(&[n], false);
    }
    let _ = get("");
    let mut told = told?;
    told["edit"] = json!(n);
    Ok(told)
}

// ---- undoing one, and putting it in again

// Tell the engine what the rows of these edits are to be now, from the edits that are in the model by the record.
fn remake(which: &[u64], look: bool) -> Result<Value, Refusal> {
    let of: BTreeSet<u64> = which.iter().copied().collect();
    let stay: BTreeSet<u64> = stands().1.into_iter().collect();
    rows_from(&of, &stay, look).map(|(told, _)| told)
}

type Again = BTreeMap<String, Vec<u64>>;

// The rows of the edits `of` as the edits `stay` give them. With the answer goes which step was which edit.
fn rows_from(of: &BTreeSet<u64>, stay: &BTreeSet<u64>, look: bool) -> Result<(Value, Again), Refusal> {
    let made = with_book(|book| -> Result<(Vec<Value>, Again), String> {
        let mut rows: BTreeMap<String, Option<Vec<(u64, u64)>>> = BTreeMap::new();
        for one in book.edits.iter().filter(|one| of.contains(&one.n) && !one.is_direction()) {
            let list = rows.entry(one.name().to_string()).or_insert_with(|| Some(Vec::new()));
            match one.rows() {
                Some(some) => list.iter_mut().for_each(|list| list.push(some)),
                None => *list = None,
            }
        }
        let mut again = Again::new();
        let mut tensors = Vec::new();
        for (name, rows) in rows {
            let mine: Vec<&Edit> = book.edits.iter().filter(|one| stay.contains(&one.n) && one.touches(&name, None)).collect();
            let steps = mine.iter().map(|one| book.whole(one)).collect::<Result<Vec<_>, _>>()?;
            again.insert(name.clone(), mine.iter().map(|one| one.n).collect());
            tensors.push(json!({ "name": name, "rows": rows.unwrap_or_default().iter().map(|(first, count)| json!([first, count])).collect::<Vec<_>>(), "steps": steps }));
        }
        Ok((tensors, again))
    });
    let (tensors, again) = made.ok_or_else(no_model)?.map_err(|problem| Refusal::new(500, problem))?;
    if tensors.is_empty() {
        return Ok((json!({ "rows": 0 }), again));
    }
    Ok((ask("/remake", &json!({ "tensors": tensors, "only_look": look }))?, again))
}

// "Edit 3", "Edits 3 and 5", "Edits 3, 5 and 7".
fn named(all: &[u64]) -> String {
    let (last, before) = match all.split_last() {
        Some((last, before)) => (last, before),
        None => return String::new(),
    };
    if before.is_empty() {
        return format!("Edit {last}");
    }
    if all.len() > 6 {
        return format!("{} edits, from {} to {last},", all.len(), all[0]);
    }
    format!("Edits {} and {last}", before.iter().map(u64::to_string).collect::<Vec<_>>().join(", "))
}

// What an undo means for the edits that stay and were made while these were in the model.
fn what_stays(book: &Book, of: &BTreeSet<u64>) -> Vec<String> {
    let (mut found, mut copied, mut again) = (Vec::new(), Vec::new(), Vec::new());
    for later in book.inside().filter(|one| !of.contains(&one.n) && !one.with.is_disjoint(of)) {
        let under = |name: &str, rows: Option<(u64, u64)>| book.edits.iter().any(|one| of.contains(&one.n) && later.with.contains(&one.n) && one.touches(name, rows));
        let source = later.step.body["source"].as_u64().zip(later.step.body["count"].as_u64());
        if !later.by.run.is_empty() {
            found.push(later.n);
        } else if later.copied() && under(later.name(), source) {
            copied.push(later.n);
        } else if !later.is_direction() && under(later.name(), later.rows()) {
            again.push(later.n);
        }
    }
    let was = |all: &[u64]| if all.len() == 1 { "was" } else { "were" };
    let it = if of.len() == 1 { "it" } else { "them" };
    let in_it = if of.len() == 1 { "it was" } else { "they were" };
    let they = if of.len() == 1 { "it" } else { "they" };
    let mut out = Vec::new();
    if !again.is_empty() {
        out.push(format!("{} {} made on top of {it}, and {} worked out again without {it}.", named(&again), was(&again), if again.len() == 1 { "is" } else { "are" }));
    }
    if !found.is_empty() {
        out.push(format!("{} {} worked out while {in_it} in the model. The numbers stay as they were found, and may fit less well now.", named(&found), was(&found)));
    }
    if !copied.is_empty() {
        out.push(format!("{} {} copied from rows {they} had changed. The numbers stay as they were copied.", named(&copied), was(&copied)));
    }
    out
}

// Take edits out of the model, or put them in: the weights first, and then the directions.
fn turn(which: &[u64], put_in: bool) -> Result<Value, Refusal> {
    if which.is_empty() {
        let _ = get("");
        return Ok(json!({ "edits": [], "rows": 0, "says": [] }));
    }
    let of: BTreeSet<u64> = which.iter().copied().collect();
    let to = if put_in { "in" } else { "undone" };
    let prepared = with_book(|book| {
        let mut stay: BTreeSet<u64> = book.inside().map(|one| one.n).collect();
        for n in &of {
            let state = book.find(*n).map(|one| one.state).ok_or_else(|| Refusal::new(404, format!("There is no edit {n} in the record")))?;
            let fits = if put_in { matches!(state, State::Undone | State::Out { .. }) } else { state == State::In };
            if !fits {
                return Err(Refusal::new(409, if put_in { format!("Edit {n} cannot be put in: it is in the model already, or the engine refused it") } else { format!("Edit {n} is not in the model, so there is nothing to undo") }));
            }
            if put_in { stay.insert(*n) } else { stay.remove(n) };
        }
        let (directions, weights): (Vec<u64>, Vec<u64>) = of.iter().copied().partition(|n| book.edits.iter().any(|one| one.n == *n && one.is_direction()));
        let says = if put_in { Vec::new() } else { what_stays(book, &of) };
        book.note(json!({ "e": "asked", "to": to, "n": which, "at": now() })).map_err(not_written)?;
        Ok((stay, weights, directions, says))
    });
    let (stay, weights, directions, mut says) = prepared.ok_or_else(no_model)??;
    let done = (|| {
        let mut out = json!({ "edits": which, "rows": 0 });
        if !weights.is_empty() {
            let (told, again) = rows_from(&weights.iter().copied().collect(), &stay, false).map_err(|why| match why.status {
                400 if !put_in => Refusal::new(400, format!("{} cannot be undone alone, because the edits that stay cannot be worked out without it: {}", named(&weights), why.text)),
                _ => why,
            })?;
            let mut steps = json!({});
            for one in told["tensors"].as_array().into_iter().flatten() {
                let mine = again.get(one["name"].as_str().unwrap_or("")).map(Vec::as_slice).unwrap_or_default();
                for (n, step) in mine.iter().zip(one["steps"].as_array().into_iter().flatten()).filter(|(_, step)| !step.is_null()) {
                    steps[n.to_string()] = short(step);
                }
            }
            with_book(|book| book.happened(json!({ "e": to, "n": weights, "at": now(), "told": steps })));
            out["rows"] = told["rows"].clone();
            out["rows_moved"] = told["rows_moved"].clone();
            // The engine read back what it wrote. Without a step the rows have to be those of the file.
            if again.values().all(Vec::is_empty) && told["rows_as_in_the_file"] != told["rows"] {
                return Err(Refusal::new(500, "The rows are not those of the file, though no edit of them is left. Load the model again"));
            }
            if told["rows_moved"] == 0 {
                says.push(if put_in { "No number in the model moved: later edits set the same ones, or it was too small to be stored." } else { "No number in the model moved: later edits set the same ones, or it had been too small to be stored." }.into());
            }
        }
        // Of the directions after a layer, the newest one that is in the model holds.
        let layers: BTreeSet<u64> = with_book(|book| book.edits.iter().filter(|one| directions.contains(&one.n)).filter_map(|one| one.step.body["layer"].as_u64()).collect()).unwrap_or_default();
        for layer in layers {
            let holds = with_book(|book| book.edits.iter().rev().find(|one| stay.contains(&one.n) && one.is_direction() && one.step.body["layer"] == layer).map(|one| book.whole(one)).transpose()).unwrap_or(Ok(None));
            let body = holds.map_err(|problem| Refusal::new(500, problem))?.map_or_else(|| json!({ "layer": layer, "scale": 0 }), |step| step.body);
            ask("/direction", &body)?;
            let mine = with_book(|book| book.edits.iter().filter(|one| directions.contains(&one.n) && one.step.body["layer"] == layer).map(|one| one.n).collect::<Vec<_>>()).unwrap_or_default();
            with_book(|book| book.happened(json!({ "e": to, "n": mine, "at": now() })));
        }
        Ok(out)
    })();
    if let Err(why) = &done {
        with_book(|book| book.happened(json!({ "e": "stayed", "n": which, "at": now(), "why": why.text })));
        // An engine that did not answer may have done it all the same: it is told what the rows are to be.
        if why.status == 0 {
            let _ = remake(&weights, false);
        }
    }
    let _ = get("");
    let mut out = done?;
    out["says"] = json!(says);
    Ok(out)
}

/// Take edits back, whichever they are. The others stay in the model.
pub fn undo(which: &[u64]) -> Result<Value, Refusal> {
    let _turn = lock(&TURN);
    here()?;
    turn(which, false)
}

/// Put edits in that are undone or were lost with the model: each at its old place among the others.
pub fn redo(which: &[u64]) -> Result<Value, Refusal> {
    let _turn = lock(&TURN);
    here()?;
    turn(which, true)
}

// Whether the model is what its file and the edits in it give, over every matrix anything was changed in. With `right`
// the rows that are not are written again.
fn compare(right: bool) -> Result<Value, Refusal> {
    let _turn = lock(&TURN);
    here()?;
    let known = get("/changes")?;
    let (stay, names, book_of) = with_book(|book| {
        let mut names: BTreeSet<String> = book.inside().filter(|one| !one.is_direction()).map(|one| one.name().to_string()).collect();
        names.extend(known["changed"].as_array().into_iter().flatten().filter_map(|one| one["name"].as_str().map(String::from)));
        let steps = names.iter().map(|name| book.inside().filter(|one| one.touches(name, None)).map(|one| book.whole(one)).collect::<Result<Vec<_>, _>>()).collect::<Result<Vec<_>, _>>();
        (book.inside().count(), names, steps)
    })
    .ok_or_else(no_model)?;
    let steps = book_of.map_err(|problem| Refusal::new(500, problem))?;
    let tensors: Vec<Value> = names.iter().zip(&steps).map(|(name, steps)| json!({ "name": name, "rows": [], "steps": steps })).collect();
    let told = if tensors.is_empty() { json!({ "rows_off": 0, "rows_moved": 0 }) } else { ask("/remake", &json!({ "tensors": tensors, "only_look": !right }))? };
    let all = ask("/check", &json!({}))?;
    let _ = get("");
    let off = told["rows_off"].as_u64().unwrap_or(0) + all["rows_wrong"].as_u64().unwrap_or(0);
    let edits = if stay == 1 { "the edit".to_string() } else { format!("the {stay} edits") };
    let says = match (right, off) {
        (true, _) => format!("{} rows were written again.", told["rows_moved"].as_u64().unwrap_or(0)),
        (false, 0) if stay == 0 => "Every number of the model is the one of its file.".into(),
        (false, 0) => format!("Every number of the model is the one its file and {edits} in it give."),
        (false, _) => format!("{off} rows are not what the file and {edits} in the model give."),
    };
    Ok(json!({ "off": off, "says": says }))
}

// ---- what the experiments try

/// A change an experiment is about to make and will take back.
pub struct Trying {
    run: String,
    n: u64,
}

fn tried_file(run: &str) -> String {
    format!("tried/{run}.jsonl")
}

pub fn trying(run: &str, kind: &str, what: &str, body: &Value) -> Result<Option<Trying>, String> {
    with_book(|book| {
        if !edits::good_id(run) {
            return Ok(None);
        }
        if book.tried.last().is_none_or(|one| one.run != run) {
            book.note(json!({ "e": "tried", "run": run, "kind": kind, "at": now() }))?;
        }
        let body = book.put_away(body)?;
        let one = book.tried.last_mut().expect("the run was just written");
        one.count += 1;
        let n = one.count;
        append(&book.dir, &tried_file(run), &json!({ "n": n, "at": now(), "what": what, "body": body }), false)?;
        Ok(Some(Trying { run: run.into(), n }))
    })
    .unwrap_or(Ok(None))
    .map_err(|problem: String| not_written(problem).text)
}

impl Trying {
    pub fn did(&self, told: Result<&Value, &str>) {
        let line = match told {
            Ok(told) => {
                let mut told = short(told);
                told.as_object_mut().map(|all| all.remove("examples"));
                json!({ "n": self.n, "told": told })
            }
            Err(why) => json!({ "n": self.n, "why": why }),
        };
        let _ = with_book(|book| append(&book.dir, &tried_file(&self.run), &line, false));
    }

    pub fn back(&self) {
        let _ = with_book(|book| append(&book.dir, &tried_file(&self.run), &json!({ "n": self.n, "back": now() }), false));
    }
}

/// An experiment ended: how many changes it made is written once.
pub fn over(run: &str) {
    with_book(|book| {
        if let Some(count) = book.tried.last().filter(|one| one.run == run).map(|one| one.count) {
            book.happened(json!({ "e": "tried_end", "run": run, "count": count, "at": now() }));
        }
    });
}

fn tried_list(run: &str) -> Result<Value, String> {
    const MOST: usize = 2000;
    if !edits::good_id(run) {
        return Err("That experiment is not in the record".into());
    }
    let all = with_book(|book| lines(&book.dir.join(tried_file(run)))).unwrap_or_default();
    let mut out: BTreeMap<u64, Value> = BTreeMap::new();
    for line in all {
        let Some(n) = line["n"].as_u64() else { continue };
        let one = out.entry(n).or_insert_with(|| json!({ "n": n }));
        if let Some(what) = line["what"].as_str() {
            one["at"] = line["at"].clone();
            one["words"] = json!(edits::words(&Step { what: what.into(), body: line["body"].clone() }));
        }
        for key in ["told", "why", "back"] {
            if !line[key].is_null() {
                one[key] = line[key].clone();
            }
        }
    }
    let of = out.len();
    Ok(json!({ "of": of, "changes": out.into_values().take(MOST).collect::<Vec<_>>() }))
}

// ---- what the pages ask

fn shown(one: &Edit) -> Value {
    json!({ "n": one.n, "at": one.at, "tool": one.by.tool, "group": one.by.group, "run": one.by.run, "says": one.by.says, "words": edits::words(&one.step),
        "name": one.step.body["name"], "what": one.step.what, "op": one.step.body["op"], "seed": one.step.body["seed"], "told": one.told, "state": one.state.name(),
        "last": one.state == State::Out { last: true }, "since": one.since, "why": one.why, "with": one.with })
}

pub fn call(op: &str, asked: &Value) -> Result<Value, String> {
    const MOST: usize = 400;
    let which = || -> Result<Vec<u64>, String> {
        let of = |state: fn(&Edit) -> bool| with_book(|book| book.edits.iter().filter(|one| state(one)).map(|one| one.n).collect::<Vec<_>>()).unwrap_or_default();
        let some = match asked["which"].as_str() {
            Some("in") => of(|one| one.state == State::In),
            Some("last") => of(|one| one.state == State::Out { last: true }),
            _ => numbers(&asked["edits"]),
        };
        if some.is_empty() { Err("There is no such edit".into()) } else { Ok(some) }
    };
    match op {
        "record" => {
            let before = asked["before"].as_u64().unwrap_or(u64::MAX);
            let told = with_book(|book| {
                let count = |state: &str| book.edits.iter().filter(|one| one.state.name() == state).count();
                let edits: Vec<Value> = book.edits.iter().rev().filter(|one| one.n < before).take(MOST).map(shown).collect();
                json!({ "key": book.key, "path": book.path, "folder": book.dir, "earlier": book.earlier, "all": book.edits.len(),
                    "in": count("in"), "undone": count("undone"), "out": count("out"), "last": book.edits.iter().filter(|one| one.state == State::Out { last: true }).count(),
                    "more": book.edits.iter().filter(|one| one.n < before).count() > edits.len(), "edits": edits,
                    "tried": book.tried.iter().rev().take(MOST).map(|one| json!({ "run": one.run, "kind": one.kind, "at": one.at, "count": one.count })).collect::<Vec<_>>() })
            });
            told.ok_or_else(|| no_model().text)
        }
        "record_tried" => tried_list(asked["run"].as_str().unwrap_or("")),
        "edit_undo" => Ok(undo(&which()?)?),
        "edit_redo" => Ok(redo(&which()?)?),
        "record_check" => Ok(compare(false)?),
        "record_right" => Ok(compare(true)?),
        _ => Err(format!("There is no {op}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{self as live, jobs, played};
    use super::*;

    const ROWS: &str = "output.weight";

    fn weights(play: &played::Playing) -> played::Weights {
        lock(&play.model).now.clone()
    }

    fn list() -> Value {
        call("record", &json!({})).unwrap()
    }

    // The states of the edits, the first one first.
    fn states() -> Vec<String> {
        let mut all: Vec<String> = list()["edits"].as_array().unwrap().iter().map(|one| one["state"].as_str().unwrap().to_string()).collect();
        all.reverse();
        all
    }

    fn times(first: u64, count: u64, by: f64) -> u64 {
        live::change("change", &json!({ "name": ROWS, "first": first, "count": count, "op": "multiply", "value": by })).unwrap()["edit"].as_u64().unwrap()
    }

    // A record of its own for a test, for the played model has the same name each time.
    fn fresh() -> played::Playing {
        let play = played::play();
        close();
        let _ = fs::remove_dir_all(folder_of("played", &identity("played")));
        open("played");
        play
    }

    // The engine is started again: its weights are those of the file.
    fn load_again(play: &played::Playing) {
        close();
        {
            let mut model = lock(&play.model);
            model.now = model.file.clone();
            model.past.clear();
            model.directions.clear();
        }
        open("played");
    }

    // Every order of 0 to `n`.
    fn orders(n: u64) -> Vec<Vec<u64>> {
        if n == 0 {
            return vec![Vec::new()];
        }
        orders(n - 1).into_iter().flat_map(|one| (0..=one.len()).map(move |at| [&one[..at], &[n], &one[at..]].concat())).collect()
    }

    #[test]
    fn any_edit_is_undone_alone_in_every_order() {
        let play = fresh();
        lock(&play.model).grain = 0.01;
        let along = packed(&[1.0, -2.0, 0.5, 1.0, 0.0, 3.0, -1.0, 0.25]);
        let own = packed(&(0..2 * played::WIDTH).map(|x| x as f32 / 7.0).collect::<Vec<_>>());
        let matrix = "blk.1.ffn_down.weight";
        let edits = [
            ("change", json!({ "name": matrix, "op": "multiply", "value": 1.3 })),
            ("write", json!({ "name": matrix, "cells": [[2, 1, 4], [2, 5, -3], [4, 0, 1]] })),
            ("change", json!({ "name": matrix, "first": 1, "count": 4, "op": "noise", "value": 0.4 })),
            ("project", json!({ "name": matrix, "direction": along, "value": -1 })),
            ("change", json!({ "name": matrix, "first": 2, "count": 2, "op": "add", "values": own })),
        ];
        // What each choice of them gives when no other was ever made.
        let file = weights(&play);
        let mut alone = BTreeMap::new();
        for choice in 0..32u64 {
            for (what, body) in edits.iter().enumerate().filter(|(at, _)| choice >> at & 1 == 1).map(|(_, one)| one) {
                live::ask(&format!("/{what}"), body).unwrap();
            }
            alone.insert(choice, weights(&play));
            lock(&play.model).now = file.clone();
        }
        assert!((1..32).all(|one| alone[&one] != alone[&(one - 1)]));
        for (what, body) in &edits {
            live::change(what, body).unwrap();
        }
        assert_eq!(weights(&play), alone[&31]);
        for order in orders(5) {
            let mut left = 31u64;
            for n in &order {
                undo(&[*n]).unwrap();
                left &= !(1 << (n - 1));
                assert_eq!(weights(&play), alone[&left], "undone {order:?}, at {n}");
            }
            assert_eq!(live::changed().rows, 0);
            // They come back in an order of their own, each to its old place.
            for n in order.iter().rev() {
                redo(&[*n]).unwrap();
                left |= 1 << (n - 1);
                assert_eq!(weights(&play), alone[&left], "put in again {order:?}, at {n}");
            }
        }
        // Several at once.
        undo(&[2, 4]).unwrap();
        assert_eq!(weights(&play), alone[&0b10101]);
        assert_eq!(states(), ["in", "undone", "in", "undone", "in"]);
        assert!(undo(&[2]).unwrap_err().text.contains("nothing to undo"));
        assert!(redo(&[1]).unwrap_err().text.contains("already"));
        assert!(undo(&[99]).is_err());
        assert_eq!(list()["edits"].as_array().unwrap().len(), 5, "nothing leaves the record");
    }

    #[test]
    fn an_undo_says_what_it_means_for_the_later_edits() {
        let play = fresh();
        let row = |n: usize| live::rows(ROWS, n as u64, 1, "now").unwrap();
        let (one, other) = (row(1), row(4));
        assert_eq!(times(1, 1, 3.0), 1);
        assert_eq!(times(1, 1, 2.0), 2);
        // A copy keeps the numbers it copied, whatever becomes of the rows they are from.
        live::change("change", &json!({ "name": ROWS, "first": 4, "count": 1, "op": "copy", "source": 1 })).unwrap();
        let copied = row(4);
        assert_eq!(copied, one.iter().map(|x| x * 3.0 * 2.0).collect::<Vec<_>>());
        let told = undo(&[1]).unwrap();
        assert_eq!(told["says"], json!(["Edit 2 was made on top of it, and is worked out again without it.", "Edit 3 was copied from rows it had changed. The numbers stay as they were copied."]));
        assert_eq!(row(1), one.iter().map(|x| x * 2.0).collect::<Vec<_>>());
        assert_eq!(row(4), copied);
        undo(&[3]).unwrap();
        assert_eq!(row(4), other);
        // An edit that others have covered.
        live::change("write", &json!({ "name": ROWS, "first": 1, "count": 1, "values": packed(&one) })).unwrap();
        assert!(undo(&[2]).unwrap()["says"].as_array().unwrap().iter().any(|say| say.as_str().unwrap().starts_with("No number in the model moved")));
        assert_eq!(weights(&play), lock(&play.model).file);
    }

    #[test]
    fn two_edits_of_one_answer_row_are_undone_apart() {
        let _data = crate::config::test_turn();
        let play = fresh();
        let asked = |question: &str| json!({ "cases": [{ "question": question, "right": "c" }], "controls": ["one", "two", "three", "four"], "ahead": 0.5 });
        let mut after = Vec::new();
        for question in ["Is it red?", "Where is the sea?"] {
            jobs::start("answer_edit", asked(question)).unwrap();
            jobs::wait();
            let told = jobs::value(None);
            assert_eq!(told["problem"], Value::Null, "{told}");
            jobs::start("steps", json!({ "steps": told["result"]["steps"], "from": { "tool": "answer", "run": told["id"] } })).unwrap();
            jobs::wait();
            after.push(live::rows(ROWS, 2, 1, "now").unwrap());
        }
        let all = list();
        assert_eq!(all["edits"][0]["name"], ROWS);
        assert_eq!(all["edits"][0]["tool"], "answer");
        assert!(all["edits"][0]["says"].as_str().unwrap().contains("begin with their word"), "{all}");
        // What the first one added goes, and what the second added stays.
        let told = undo(&[1]).unwrap();
        assert_eq!(told["says"], json!(["Edit 2 was worked out while it was in the model. The numbers stay as they were found, and may fit less well now."]));
        let file = live::rows(ROWS, 2, 1, "file").unwrap();
        let now = live::rows(ROWS, 2, 1, "now").unwrap();
        for at in 0..played::WIDTH {
            assert!((now[at] - (file[at] + after[1][at] - after[0][at])).abs() < 1e-4, "{now:?}");
        }
        undo(&[2]).unwrap();
        assert_eq!(weights(&play), lock(&play.model).file);
        // What they tried and took back is there as well, a list for each experiment.
        let tried = all["tried"].as_array().unwrap();
        assert_eq!(tried.len(), 2, "{all}");
        let list = call("record_tried", &json!({ "run": tried[0]["run"] })).unwrap();
        assert_eq!(list["of"], tried[0]["count"]);
        assert!(list["of"].as_u64().unwrap() >= 3);
        assert!(list["changes"].as_array().unwrap().iter().all(|one| one["back"].is_i64() && one["words"].as_str().unwrap().contains(ROWS)), "{list}");
        // An experiment says which edits were in the model.
        times(5, 1, 2.0);
        jobs::start("answers", json!({ "questions": ["Who?"] })).unwrap();
        jobs::wait();
        let run = jobs::kept_run(jobs::value(None)["id"].as_str().unwrap()).unwrap();
        assert_eq!((&run["edits"], &run["record"]), (&json!([3]), &list_key()));
    }

    fn list_key() -> Value {
        list()["key"].clone()
    }

    #[test]
    fn the_record_outlives_the_model() {
        let play = fresh();
        times(1, 1, 2.0);
        times(2, 1, 2.0);
        live::change("direction", &json!({ "layer": 1, "scale": 1, "direction": packed(&[0.5; played::WIDTH]) })).unwrap();
        undo(&[2]).unwrap();
        let was = weights(&play);
        load_again(&play);
        assert_eq!(states(), ["out", "undone", "out"]);
        assert_eq!(live::mark()["out"], 2);
        assert!(words().is_empty());
        // A new edit has the next number, and the old ones go below it.
        assert_eq!(times(1, 1, 5.0), 4);
        assert_eq!(call("edit_redo", &json!({ "which": "last" })).unwrap()["edits"], json!([1, 3]));
        assert_eq!(states(), ["in", "undone", "in", "in"]);
        assert_eq!(lock(&play.model).directions.len(), 1);
        undo(&[4]).unwrap();
        assert_eq!(weights(&play), was);
        // Only what was in it the last time is "the last time".
        load_again(&play);
        times(6, 1, 2.0);
        load_again(&play);
        assert_eq!(states(), ["out", "undone", "out", "undone", "out"]);
        assert_eq!(call("edit_redo", &json!({ "which": "last" })).unwrap()["edits"], json!([5]));
    }

    #[test]
    fn an_edit_is_on_the_drive_before_the_engine_hears_of_it() {
        let play = fresh();
        times(1, 1, 2.0);
        let dir = with_book(|book| book.dir.clone()).unwrap();
        // The program ends in the middle of an edit: it was written down, and nobody knows what became of it.
        let mut text = fs::read_to_string(dir.join("edits.jsonl")).unwrap();
        text.push_str(&json!({ "e": "edit", "n": 2, "at": 5, "by": { "tool": "weights" }, "what": "change", "body": { "name": ROWS, "first": 3, "count": 1, "op": "set", "value": 0 }, "with": [1] }).to_string());
        text.push_str("\n{\"e\":\"edit\",\"n\":3,\"wha");
        *lock(&BOOK) = None;
        fs::write(dir.join("edits.jsonl"), text).unwrap();
        load_again(&play);
        assert_eq!(states(), ["out", "out"]);
        assert!(list()["edits"][0]["why"].as_str().unwrap().contains("ended before"));
        assert_eq!(times(1, 1, 3.0), 3, "the line that broke off spoils nothing");
        load_again(&play);
        assert_eq!(states(), ["out", "out", "out"]);
        redo(&[2]).unwrap();
        assert!(live::rows(ROWS, 3, 1, "now").unwrap().iter().all(|x| *x == 0.0));
        // No record, no change.
        fs::remove_file(dir.join("edits.jsonl")).unwrap();
        fs::create_dir(dir.join("edits.jsonl")).unwrap();
        let (before, asked) = (weights(&play), lock(&play.model).asked.len());
        let why = live::change("change", &json!({ "name": ROWS, "op": "set", "value": 0 })).unwrap_err();
        assert!(why.text.starts_with("The change could not be recorded, so it was not made"), "{why}");
        assert!(undo(&[2]).is_err());
        assert!(trying("a-run", "pulse", "change", &json!({})).is_err());
        assert_eq!(weights(&play), before);
        assert_eq!(lock(&play.model).asked.len(), asked, "the engine heard nothing of it");
        assert_eq!(words().len(), 1);
        // The next test takes up the record of the same model, and must not find this one.
        close();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_answer_that_does_not_come_leaves_no_doubt() {
        let play = fresh();
        times(1, 1, 2.0);
        let one = weights(&play);
        let file = lock(&play.model).file.clone();
        // The engine makes the change, and the connection breaks before it can say so.
        lock(&play.model).lose = Some("/change");
        assert!(live::change("change", &json!({ "name": ROWS, "first": 3, "count": 1, "op": "set", "value": 9 })).is_err());
        assert_eq!((weights(&play), states()), (one.clone(), vec!["in".to_string(), "refused".into()]));
        // The same with an undo: the edit is still in the record, so it is in the model as well.
        lock(&play.model).lose = Some("/remake");
        assert!(undo(&[1]).is_err());
        assert_eq!((weights(&play), states()[0].as_str()), (one, "in"));
        undo(&[1]).unwrap();
        assert_eq!(weights(&play), file);
    }

    #[test]
    fn numbers_that_are_lost_or_damaged_change_nothing() {
        let play = fresh();
        let long: Vec<f32> = (0..WIDE).map(|x| x as f32).collect();
        const WIDE: usize = 4 * played::WIDTH;
        live::change("change", &json!({ "name": ROWS, "first": 0, "count": 4, "op": "add", "values": packed(&long) })).unwrap();
        times(0, 2, 2.0);
        let data = with_book(|book| book.dir.join("data")).unwrap();
        let files: Vec<PathBuf> = fs::read_dir(&data).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        assert_eq!(files.len(), 0, "short lists stay in the line");
        undo(&[1, 2]).unwrap();
        let long: Vec<f32> = (0..played::WORDS * played::WIDTH).map(|x| x as f32).collect();
        live::change("write", &json!({ "name": ROWS, "values": packed(&long) })).unwrap();
        times(0, 2, 2.0);
        let file = fs::read_dir(&data).unwrap().next().unwrap().unwrap().path();
        let good = fs::read(&file).unwrap();
        fs::write(&file, &good[4..]).unwrap();
        let before = weights(&play);
        assert!(undo(&[4]).unwrap_err().text.contains("The numbers of edit 3"));
        assert_eq!((weights(&play), states()[3].as_str()), (before, "in"));
        fs::write(&file, &good).unwrap();
        undo(&[4]).unwrap();
        assert_eq!(live::rows(ROWS, 0, played::WORDS as u64, "now").unwrap(), long);
        // One that cannot be worked out without the other: 1e30 times 1e30 is no number.
        undo(&[3]).unwrap();
        times(1, 1, 1e-20);
        times(1, 1, 1e30);
        times(1, 1, 1e20);
        let before = weights(&play);
        let why = undo(&[5]).unwrap_err();
        assert!(why.text.starts_with("Edit 5 cannot be undone alone"), "{why}");
        assert_eq!((weights(&play), states()[4].as_str()), (before, "in"));
        // What the engine refuses is in the record as refused.
        assert!(live::change("change", &json!({ "name": "x", "op": "set", "value": 0 })).is_err());
        assert_eq!(list()["edits"][0]["state"], "refused");
        assert_eq!(list()["edits"][0]["why"], "there is no x");
    }

    #[test]
    fn the_newest_direction_of_a_layer_holds() {
        let play = fresh();
        let put = |layer: u64, scale: f64| live::change("direction", &json!({ "layer": layer, "scale": scale, "direction": packed(&[1.0; played::WIDTH]) })).unwrap();
        let now = || lock(&play.model).directions.iter().map(|(layer, numbers)| (*layer, numbers[0])).collect::<Vec<_>>();
        put(1, 1.0);
        put(1, 2.0);
        put(2, 3.0);
        assert_eq!(now(), [(1, 2.0), (2, 3.0)]);
        undo(&[2]).unwrap();
        assert_eq!(now(), [(1, 1.0), (2, 3.0)]);
        redo(&[2]).unwrap();
        undo(&[1]).unwrap();
        assert_eq!(now(), [(1, 2.0), (2, 3.0)]);
        // "Take it away" is an undo as well.
        live::change("direction", &json!({ "layer": 1, "scale": 0 })).unwrap();
        assert_eq!(now(), [(2, 3.0)]);
        live::change("direction", &json!({ "scale": 0 })).unwrap();
        assert!(now().is_empty());
        assert_eq!(states(), ["undone", "undone", "undone"]);
    }

    #[test]
    fn the_model_is_compared_with_the_record() {
        let play = fresh();
        assert_eq!(compare(false).unwrap()["says"], "Every number of the model is the one of its file.");
        times(1, 2, 2.0);
        assert_eq!(compare(false).unwrap()["says"], "Every number of the model is the one its file and the edit in it give.");
        // Something changed the model behind the back of the program.
        let was = weights(&play);
        live::ask("/change", &json!({ "name": ROWS, "first": 2, "count": 1, "op": "add", "value": 1 })).unwrap();
        live::ask("/change", &json!({ "name": "blk.0.ffn_down.weight", "first": 2, "count": 1, "op": "add", "value": 1 })).unwrap();
        let told = compare(false).unwrap();
        assert_eq!((&told["off"], &told["says"]), (&json!(2), &json!("2 rows are not what the file and the edit in the model give.")));
        compare(true).unwrap();
        assert_eq!((weights(&play), compare(false).unwrap()["off"].as_u64()), (was, Some(0)));
    }

    #[test]
    fn a_record_belongs_to_one_file() {
        let _turn = played::play();
        let dir = super::super::folder("a-file");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("model.gguf");
        let mut bytes: Vec<u8> = (0..300_000u32).map(|x| (x % 251) as u8).collect();
        let write = |bytes: &[u8], date: u64| {
            fs::write(&file, bytes).unwrap();
            fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(date)).unwrap();
            identity(file.to_str().unwrap())
        };
        let one = write(&bytes, 1000);
        assert_eq!(write(&bytes, 1000), one);
        assert_ne!(write(&bytes, 2000), one);
        bytes[150_000] ^= 1;
        assert_ne!(write(&bytes, 1000), one);
        // The same file under another name keeps its record.
        bytes[150_000] ^= 1;
        assert_eq!(write(&bytes, 1000), one);
        let other = dir.join("renamed.gguf");
        fs::rename(&file, &other).unwrap();
        assert_eq!(identity(other.to_str().unwrap()), one);
    }

    #[test]
    fn a_page_undoes_by_number() {
        let play = fresh();
        times(1, 1, 2.0);
        let ask = |body: Value| live::call(&body);
        ask(json!({ "op": "change", "what": "change", "from": { "tool": "experts" }, "body": { "name": "blk.0.ffn_down_exps.weight", "first": 8, "count": 8, "op": "multiply", "value": 0 } })).unwrap();
        let all = ask(json!({ "op": "record" })).unwrap();
        assert_eq!((&all["in"], &all["edits"][0]["tool"], &all["edits"][1]["tool"]), (&json!(2), &json!("experts"), &json!("weights")));
        assert_eq!(all["edits"][0]["told"]["rows"], 8);
        ask(json!({ "op": "edit_undo", "edits": [1] })).unwrap();
        assert_eq!(ask(json!({ "op": "record", "before": 2 })).unwrap()["edits"][0]["state"], "undone");
        assert!(ask(json!({ "op": "edit_undo" })).is_err());
        ask(json!({ "op": "edit_undo", "which": "in" })).unwrap();
        assert_eq!(weights(&play), lock(&play.model).file);
        // Not while an experiment has the weights.
        jobs::start("answers", json!({ "questions": (0..400).map(|n| format!("question {n}")).collect::<Vec<_>>() })).unwrap();
        assert!(ask(json!({ "op": "edit_redo", "edits": [1] })).unwrap_err().contains("Stop it first"));
        jobs::stop();
        jobs::wait();
        assert!(ask(json!({ "op": "record_tried", "run": "../../x" })).is_err());
    }
}

//! Live weights: looking into the loaded model while it runs, and changing it.
//!
//! Autumn Engine and Strata can read and change the weights they hold, say what the model would say
//! after each of its layers, and add a direction to its state. They offer it at `/live`, and only when
//! they are started with a key in `LIVE_WEIGHTS_KEY`. The program makes a key of its own for every start
//! while the setting is on, keeps it to itself, and gives it to no page: a page asks the program, and the
//! program asks the engine.
//!
//! Nothing here writes to the file of a model. A change is in the memory of the engine, holds from the
//! next answer on, and is gone when the model is unloaded.
//!
//! - this file: the way to the engine, and what the pages may ask of it;
//! - `record`: every change that was ever made, on the drive, each of which can be undone alone;
//! - `edits`: the changes as steps, which can be kept under a name and run again;
//! - `measure`: questions put to the model, and how likely it finds a word;
//! - `jobs`: the experiments, which take a while and run one at a time;
//! - `trials`: what the experiments do;
//! - `sandbox`: the model works on itself, and plain code decides what came of it.

pub mod edits;
pub mod jobs;
pub mod measure;
pub mod record;
pub mod sandbox;
pub mod trials;

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};

/// The variable the engines read the key from.
pub const KEY_NAME: &str = "LIVE_WEIGHTS_KEY";

const HEADER: &str = "x-live-key";
// A search through every matrix of a big model takes a while, and a change waits for the answer that is being
// written for a minute at most (the engine's own limit).
const LONGEST: Duration = Duration::from_secs(900);
const LARGEST_ANSWER: u64 = 256 << 20;

/// The loaded model, when its engine was started with a key.
#[derive(Clone, Debug)]
pub struct Place {
    pub url: String,
    pub key: String,
    pub model_id: String,
}

// The rows of the model that differ from its file, and the directions that are added, as the engine last said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub rows: u64,
    pub directions: u64,
}

static WANTED: AtomicBool = AtomicBool::new(false);
// Counted up when something the pages show of this has changed: they ask for the state only when it moved.
static STAMP: AtomicU64 = AtomicU64::new(0);
// The kept edits the user wants to be reminded of with the loaded model, by name. They are files, and the pages ask often.
static OFFERED: Mutex<Vec<String>> = Mutex::new(Vec::new());
// Why the last load for this window did not work.
static NOTE: Mutex<String> = Mutex::new(String::new());
static PLACE: Mutex<Option<Place>> = Mutex::new(None);
static CHANGED: Mutex<Changed> = Mutex::new(Changed { rows: 0, directions: 0 });

// Where the kept edits and the results of the experiments are. The tests have a folder of their own, so that nothing they
// play shows up among the results of the user.
fn folder(of: &str) -> std::path::PathBuf {
    #[cfg(test)]
    let data = std::env::temp_dir().join(format!("natter-live-{}", std::process::id()));
    #[cfg(not(test))]
    let data = crate::config::paths().data.join("live-weights");
    data.join(of)
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The count of what the pages show of this.
pub fn stamp() -> u64 {
    STAMP.load(Ordering::SeqCst)
}

fn moved() {
    STAMP.fetch_add(1, Ordering::SeqCst);
}

pub fn note(words: &str) {
    *lock(&NOTE) = words.to_string();
    moved();
}

/// Read again which kept edits are to be named.
pub(crate) fn remind() {
    let names = place().map(|one| edits::offered_for(&one.model_id)).unwrap_or_default();
    *lock(&OFFERED) = names.iter().filter_map(|one| one["name"].as_str().map(String::from)).collect();
    moved();
}

/// What the pages are told with every state: whether the model in the memory is the one of its file.
pub fn mark() -> Value {
    let changed = changed();
    // Once something is changed the reminder has done its work, whether it was followed or not.
    let remind = if changed == Changed::default() { lock(&OFFERED).first().cloned() } else { None };
    let mut out = json!({ "open": place().is_some(), "rows": changed.rows, "directions": changed.directions, "job": jobs::running(), "kept": remind });
    record::mark(&mut out);
    out
}

/// Whether the next start of an engine is given a key: the setting of the user.
pub fn want(on: bool) {
    WANTED.store(on, Ordering::SeqCst);
}

pub fn wanted() -> bool {
    WANTED.load(Ordering::SeqCst)
}

/// A key for one start of an engine, or none while the setting is off.
pub fn new_key() -> Option<String> {
    if !wanted() {
        return None;
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The engine answers: what was changed in the model before it is gone with the model.
pub fn opened(url: &str, key: Option<String>, model_id: &str) {
    record::close();
    if key.is_some() {
        record::open(model_id);
    }
    *lock(&PLACE) = key.map(|key| Place { url: url.to_string(), key, model_id: model_id.to_string() });
    *lock(&CHANGED) = Changed::default();
    note("");
    remind();
}

/// The model is about to be unloaded. An experiment that runs ends first.
pub fn closed() {
    jobs::end_for_unload();
    *lock(&PLACE) = None;
    *lock(&CHANGED) = Changed::default();
    record::close();
    moved();
}

pub fn place() -> Option<Place> {
    lock(&PLACE).clone()
}

pub fn changed() -> Changed {
    *lock(&CHANGED)
}

/// Why the engine did not do it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub text: String,
}

impl Refusal {
    fn new(status: u16, text: impl Into<String>) -> Refusal {
        Refusal { status, text: text.into() }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str(&self.text)
    }
}

impl From<Refusal> for String {
    fn from(why: Refusal) -> String {
        why.text
    }
}

/// What an engine answered: a record, or the numbers of rows as they are.
pub enum Answer {
    Record(Value),
    Numbers(Vec<u8>),
}

// One request to `/live`. A request with a body is a POST.
fn send(place: &Place, path: &str, body: Option<&Value>) -> Result<Answer, Refusal> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout_read(LONGEST).build();
    let url = format!("{}/live{path}", place.url);
    let answer = match body {
        Some(body) => agent.post(&url).set(HEADER, &place.key).send_json(body),
        None => agent.get(&url).set(HEADER, &place.key).call(),
    };
    let (status, response) = match answer {
        Ok(response) => (200, response),
        // An engine from before this was there has no such address.
        Err(ureq::Error::Status(404, _)) if path.is_empty() => {
            return Err(Refusal::new(404, "The installed engine is too old for this: it has no live weights yet. Install its newest version in the settings"));
        }
        Err(ureq::Error::Status(status, response)) => (status, response),
        Err(other) => return Err(Refusal::new(0, format!("The engine does not answer: {other}"))),
    };
    let record = response.content_type().contains("json");
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(LARGEST_ANSWER)
        .read_to_end(&mut bytes)
        .map_err(|problem| Refusal::new(0, format!("The engine's answer broke off: {problem}")))?;
    if status == 200 && !record {
        return Ok(Answer::Numbers(bytes));
    }
    let told: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if status == 200 {
        return Ok(Answer::Record(told));
    }
    let why = told["error"].as_str().or_else(|| told["error"]["message"].as_str()).unwrap_or("no reason was given");
    Err(Refusal::new(status, why))
}

fn here() -> Result<Place, Refusal> {
    place().ok_or_else(|| Refusal::new(503, "No model is loaded with live weights"))
}

/// Read a record of the engine.
pub fn get(path: &str) -> Result<Value, Refusal> {
    match send(&here()?, path, None)? {
        Answer::Record(told) => {
            if path.is_empty() {
                keep_changed(&told);
            }
            Ok(told)
        }
        Answer::Numbers(_) => Err(Refusal::new(500, "The engine answered with numbers where a record was asked for")),
    }
}

/// Ask something of the engine that changes nothing.
pub fn ask(path: &str, body: &Value) -> Result<Value, Refusal> {
    match send(&here()?, path, Some(body))? {
        Answer::Record(told) => Ok(told),
        Answer::Numbers(bytes) => Ok(json!({ "rows": base64::engine::general_purpose::STANDARD.encode(bytes) })),
    }
}

/// The numbers of whole rows, one after another.
pub fn rows(name: &str, first: u64, count: u64, of: &str) -> Result<Vec<f32>, Refusal> {
    match send(&here()?, "/rows", Some(&json!({ "name": name, "first": first, "count": count, "of": of })))? {
        Answer::Numbers(bytes) => Ok(floats(&bytes)),
        Answer::Record(_) => Err(Refusal::new(500, "The engine gave no numbers")),
    }
}

/// Change the model by hand: `change`, `write`, `project`, `undo`, `restore` or `direction`. It goes into the record.
pub fn change(what: &str, body: &Value) -> Result<Value, Refusal> {
    record::change(what, body, &record::By::read(&Value::Null))
}

fn keep_changed(about: &Value) {
    let now = Changed {
        rows: about["changed_rows"].as_u64().unwrap_or(0),
        directions: about["directions"].as_array().map_or(0, |all| all.len() as u64),
    };
    if std::mem::replace(&mut *lock(&CHANGED), now) != now {
        moved();
    }
}

pub fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]])).collect()
}

/// Numbers as the engines take them.
pub fn packed(numbers: &[f32]) -> String {
    let bytes: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The numbers of a text the engine gave.
pub fn unpacked(text: &str) -> Vec<f32> {
    base64::engine::general_purpose::STANDARD.decode(text).map(|bytes| floats(&bytes)).unwrap_or_default()
}

// What a page may ask of the engine by its name there. A change goes through `change`, for its step is kept.
const LOOKS: &[&str] = &["", "/tensors", "/changes", "/held"];
const ASKS: &[&str] = &["/rows", "/look", "/search", "/check", "/trace", "/hold", "/release", "/state"];
const CHANGES: &[&str] = &["change", "write", "project", "undo", "restore", "direction"];

/// The calls that are the program's own: the switch, the loading of a model, and what the window needs to know first.
/// `Engine::live` answers them at once, and none of them waits for the engine of the model.
pub fn of_the_program(asked: &Value) -> bool {
    matches!(asked["op"].as_str(), Some("state" | "switch" | "repeatable" | "load"))
}

/// What is known here without asking the engine, for the head of the window.
pub fn head() -> Value {
    let place = place();
    let mut out = mark();
    out["model"] = json!(place.as_ref().map(|one| one.model_id.clone()));
    out["note"] = json!(*lock(&NOTE));
    out["steps"] = json!(record::words());
    out["tasks"] = json!(sandbox::TASKS);
    out
}

/// One call of a page: `{op, ...}`. What `of_the_program` names is answered by `Engine::live`, and all the rest here. Such a
/// call may take minutes, so it is never run where something else waits.
pub fn call(asked: &Value) -> Result<Value, String> {
    let op = asked["op"].as_str().unwrap_or("");
    let body = &asked["body"];
    match op {
        "get" => {
            let path = asked["path"].as_str().unwrap_or("");
            if !LOOKS.contains(&path) {
                return Err(format!("There is no {path} to read"));
            }
            Ok(get(path)?)
        }
        "ask" => {
            let path = asked["path"].as_str().unwrap_or("");
            if !ASKS.contains(&path) {
                return Err(format!("There is no {path} to ask for"));
            }
            Ok(ask(path, body)?)
        }
        "preset" => trials::preset(body),
        // One question to the model as it is, beside the chats: the debugger holds the answer to it.
        "answer" => {
            let tokens = asked["tokens"].as_u64().unwrap_or(24).clamp(1, 4096);
            Ok(json!({ "answer": measure::answer(asked["question"].as_str().unwrap_or(""), tokens, asked["thinking"] == true)? }))
        }
        "change" => {
            let what = asked["what"].as_str().unwrap_or("");
            if !CHANGES.contains(&what) {
                return Err(format!("There is no change named {what}"));
            }
            jobs::none_runs()?;
            Ok(record::change(what, body, &record::By::read(&asked["from"]))?)
        }
        "edit_undo" | "edit_redo" | "record_check" | "record_right" => {
            jobs::none_runs()?;
            record::call(op, asked)
        }
        "record" | "record_tried" => record::call(op, asked),
        "job_start" => jobs::start(asked["kind"].as_str().unwrap_or(""), body.clone()),
        "job" => Ok(jobs::value(asked["seen"].as_u64())),
        "job_stop" => {
            jobs::stop();
            Ok(jobs::value(None))
        }
        "runs" => Ok(jobs::kept_runs()),
        "run" => jobs::kept_run(asked["id"].as_str().unwrap_or("")),
        "run_delete" => jobs::delete_run(asked["id"].as_str().unwrap_or("")),
        "kept" | "keep" | "keep_delete" | "keep_run" | "keep_switch" => edits::call(op, asked),
        _ => Err(format!("There is no {op}")),
    }
}

#[cfg(test)]
pub(crate) mod played {
    //! An engine that is played: a small model of numbers behind the same requests, for the tests of this folder.
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, MutexGuard};

    pub const LAYERS: usize = 4;
    pub const WIDTH: usize = 8;
    pub const WORDS: usize = 16;
    pub const EXPERTS: usize = 8;

    // The tests share the one place of the program, so they take turns.
    static TURN: Mutex<()> = Mutex::new(());

    /// Weights by name, each `WIDTH` or `WORDS` rows of `WIDTH` numbers.
    pub type Weights = BTreeMap<String, Vec<f32>>;

    pub struct Model {
        pub file: Weights,
        pub now: Weights,
        pub past: Vec<Weights>,
        pub directions: BTreeMap<usize, Vec<f32>>,
        // The changes, while the model of the file is shown for a comparison.
        pub aside: Option<(Weights, BTreeMap<usize, Vec<f32>>)>,
        pub asked: Vec<(String, Value)>,
        // What a matrix can hold: multiples of this. 0 is every number.
        pub grain: f32,
        // The next answer to this call is lost on its way, after the thing was done.
        pub lose: Option<&'static str>,
    }

    impl Model {
        fn new() -> Model {
            let mut file = Weights::new();
            let mut at = 7u32;
            let mut next = || {
                at = at.wrapping_mul(1664525).wrapping_add(1013904223);
                (at >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            };
            for layer in 0..LAYERS {
                for part in ["attn_output", "ffn_down"] {
                    file.insert(format!("blk.{layer}.{part}.weight"), (0..WIDTH * WIDTH).map(|_| next()).collect());
                }
                file.insert(format!("blk.{layer}.ffn_down_exps.weight"), (0..EXPERTS * WIDTH * WIDTH).map(|_| next()).collect());
            }
            file.insert("output.weight".into(), (0..WORDS * WIDTH).map(|_| next() * 4.0).collect());
            Model { now: file.clone(), file, past: Vec::new(), directions: BTreeMap::new(), aside: None, asked: Vec::new(), grain: 0.0, lose: None }
        }

        // The states after each layer for a text: every letter moves the state, and every layer adds to it.
        pub fn states(&self, text: &str) -> Vec<Vec<f32>> {
            let mut state = vec![0.1f32; WIDTH];
            for (at, byte) in text.bytes().enumerate() {
                state[(byte as usize + at) % WIDTH] += 0.3;
            }
            (0..LAYERS)
                .map(|layer| {
                    for part in ["attn_output", "ffn_down"] {
                        let matrix = &self.now[&format!("blk.{layer}.{part}.weight")];
                        let before = state.clone();
                        for (row, one) in state.iter_mut().enumerate() {
                            *one += (0..WIDTH).map(|col| matrix[row * WIDTH + col] * before[col]).sum::<f32>().tanh();
                        }
                    }
                    let experts = &self.now[&format!("blk.{layer}.ffn_down_exps.weight")];
                    for expert in Model::experts(text, layer) {
                        let before = state.clone();
                        for (row, one) in state.iter_mut().enumerate() {
                            let at = (expert * WIDTH + row) * WIDTH;
                            *one += 0.3 * (0..WIDTH).map(|col| experts[at + col] * before[col]).sum::<f32>().tanh();
                        }
                    }
                    if let Some(direction) = self.directions.get(&layer) {
                        state.iter_mut().zip(direction).for_each(|(one, add)| *one += add);
                    }
                    state.clone()
                })
                .collect()
        }

        // The two experts a text goes through: one for all texts, and one by its length.
        fn experts(text: &str, layer: usize) -> [usize; 2] {
            [layer, EXPERTS / 2 + (text.len() + layer) % (EXPERTS / 2)]
        }

        pub fn logits(&self, state: &[f32]) -> Vec<f32> {
            self.now["output.weight"].chunks(WIDTH).map(|row| row.iter().zip(state).map(|(a, b)| a * b).sum()).collect()
        }

        fn said(&self, state: &[f32], words: usize, follow: &[usize]) -> Value {
            let logits = self.logits(state);
            let sum: f32 = logits.iter().map(|one| one.exp()).sum();
            let mut order: Vec<usize> = (0..WORDS).collect();
            order.sort_by(|a, b| logits[*b].total_cmp(&logits[*a]));
            let one = |id: usize| json!({ "id": id, "text": word(id), "p": logits[id].exp() / sum, "logit": logits[id] });
            let mut out = json!({ "words": order.iter().take(words).map(|id| one(*id)).collect::<Vec<_>>() });
            if !follow.is_empty() {
                out["follow"] = follow
                    .iter()
                    .map(|id| {
                        let mut told = one(*id);
                        told["rank"] = json!(order.iter().position(|other| other == id).unwrap() + 1);
                        told
                    })
                    .collect();
            }
            out
        }

        fn changed_rows(&self) -> usize {
            self.aside.as_ref().map_or(&self.now, |(now, _)| now)
                .iter()
                .map(|(name, now)| now.chunks(WIDTH).zip(self.file[name].chunks(WIDTH)).filter(|(a, b)| a != b).count())
                .sum()
        }

        fn about(&self) -> Value {
            json!({ "version": 1, "engine": "played", "arch": "qwen4exp", "layers": LAYERS, "width": WIDTH, "direction_width": WIDTH, "vocab": WORDS,
                "output": "output.weight", "can": ["read", "change", "project", "aside", "trace", "direction"], "cannot": { "hold": "played" }, "changed_rows": self.changed_rows(),
                "changes": self.past.len(), "aside": self.aside.is_some(),
                "directions": self.directions.keys().map(|layer| json!({ "layer": layer, "scale": 1 })).collect::<Vec<_>>() })
        }

        // The rows a change is about, of a matrix with so many.
        fn span(body: &Value, rows: usize) -> (usize, usize) {
            if let Some(cells) = body["cells"].as_array() {
                let all: Vec<usize> = cells.iter().map(|cell| cell[0].as_u64().unwrap() as usize).collect();
                let first = *all.iter().min().unwrap();
                return (first, all.iter().max().unwrap() + 1 - first);
            }
            let first = body["first"].as_u64().unwrap_or(0) as usize;
            (first, body["count"].as_u64().map_or(rows - first.min(rows), |n| n as usize))
        }

        // One change of one matrix, in the model or beside it.
        fn step(&self, what: &str, body: &Value, matrix: &mut [f32]) -> Result<Value, (u16, String)> {
            let (first, count) = Model::span(body, matrix.len() / WIDTH);
            let was = matrix.to_vec();
            let part = first * WIDTH..(first + count) * WIDTH;
            let held = |x: f32| if self.grain > 0.0 { (x / self.grain).round() * self.grain } else { x };
            let own = unpacked(body["values"].as_str().unwrap_or(""));
            if body["values"].is_string() && own.len() != count * WIDTH {
                return Err((400, "not the right number of values".into()));
            }
            let value = body["value"].as_f64().unwrap_or(0.0) as f32;
            match what {
                "change" => {
                    let (from, to) = (body["from_col"].as_u64().unwrap_or(0) as usize, body["to_col"].as_u64().unwrap_or(WIDTH as u64) as usize);
                    // The size of the noise is that of the numbers it is added to.
                    let size = (matrix[part.clone()].iter().map(|x| x * x).sum::<f32>() / (count * WIDTH) as f32).sqrt();
                    for (at, one) in matrix[part.clone()].iter_mut().enumerate() {
                        if (from..to).contains(&(at % WIDTH)) {
                            let x = own.get(at).copied().unwrap_or(value);
                            *one = held(match body["op"].as_str().unwrap_or("") {
                                "multiply" => *one * x,
                                "add" => *one + x,
                                "set" => x,
                                "copy" if !own.is_empty() => x,
                                "noise" => *one + size * x * if (at * 2654435761 + body["seed"].as_u64().unwrap_or(1) as usize * 7919) >> 13 & 1 == 0 { 1.0 } else { -1.0 },
                                other => return Err((400, format!("there is no {other}"))),
                            });
                        }
                    }
                }
                "write" => match body["cells"].as_array() {
                    Some(cells) => cells.iter().for_each(|cell| matrix[cell[0].as_u64().unwrap() as usize * WIDTH + cell[1].as_u64().unwrap() as usize] = held(cell[2].as_f64().unwrap() as f32)),
                    None => matrix[part].iter_mut().zip(&own).for_each(|(one, x)| *one = held(*x)),
                },
                "project" => {
                    let numbers = unpacked(body["direction"].as_str().unwrap_or(""));
                    if numbers.len() != WIDTH {
                        return Err((400, "the direction needs one number for each row".into()));
                    }
                    let long: f32 = numbers.iter().map(|x| x * x).sum();
                    for matrix in matrix.chunks_mut(WIDTH * WIDTH) {
                        for col in 0..WIDTH {
                            let along = (0..WIDTH).map(|row| numbers[row] * matrix[row * WIDTH + col]).sum::<f32>() / long;
                            (0..WIDTH).for_each(|row| matrix[row * WIDTH + col] += value * along * numbers[row]);
                        }
                    }
                }
                "restore" => matrix[part.clone()].copy_from_slice(&self.file[body["name"].as_str().unwrap()][part]),
                other => return Err((400, format!("there is no {other}"))),
            }
            if matrix.iter().any(|x| !x.is_finite()) {
                return Err((400, "numbers that cannot be held".into()));
            }
            let changed = was.iter().zip(matrix.iter()).filter(|(a, b)| a != b).count();
            Ok(json!({ "id": 0, "rows": count, "numbers_changed": changed, "largest_gap": self.grain / 2.0 }))
        }

        pub fn answer(&mut self, path: &str, body: &Value) -> Result<Answer, (u16, String)> {
            self.asked.push((path.to_string(), body.clone()));
            if self.aside.is_some() && matches!(path, "/change" | "/write" | "/project" | "/undo" | "/restore" | "/remake" | "/direction") {
                return Err((409, "the changes are set aside".into()));
            }
            let name = body["name"].as_str().unwrap_or("").to_string();
            let first = body["first"].as_u64().unwrap_or(0) as usize;
            if matches!(path, "/rows" | "/change" | "/write" | "/project" | "/look" | "/search") && !self.now.contains_key(&name) {
                return Err((404, format!("there is no {name}")));
            }
            let rows = self.now.get(&name).map_or(0, |all| all.len() / WIDTH);
            let count = body["count"].as_u64().map_or(rows - first.min(rows), |n| n as usize);
            if first + count > rows && rows > 0 {
                return Err((400, "rows beyond the end".into()));
            }
            let part = first * WIDTH..(first + count) * WIDTH;
            Ok(Answer::Record(match path {
                "" => self.about(),
                "/tensors" => json!({ "tensors": self.now.iter().map(|(name, all)| json!({
                    "name": name, "type": "f32", "stored": "f32", "where": "the card", "cols": WIDTH, "rows": all.len() / WIDTH, "mats": if name.contains("_exps") { EXPERTS } else { 1 },
                    "layer": name.strip_prefix("blk.").and_then(|rest| rest.split('.').next()).map_or(-1, |n| n.parse().unwrap()),
                    "bytes": all.len() * 4, "changeable": true, "changed_rows": 0 })).collect::<Vec<_>>() }),
                "/rows" => {
                    let from = if body["of"] == "file" { &self.file } else { &self.now };
                    return Ok(Answer::Numbers(from[&name][part].iter().flat_map(|one| one.to_le_bytes()).collect()));
                }
                "/change" | "/project" | "/write" => {
                    let before = self.now.clone();
                    let mut matrix = self.now[&name].clone();
                    let mut told = self.step(&path[1..], body, &mut matrix)?;
                    self.past.push(before);
                    self.now.insert(name, matrix);
                    told["id"] = json!(self.past.len());
                    told
                }
                // The rows asked for, and those of every step that touches them, from the file.
                "/remake" => {
                    let mut now = self.now.clone();
                    let (mut rows_of, mut moved, mut as_file, mut all) = (0, 0, 0, Vec::new());
                    for one in body["tensors"].as_array().unwrap() {
                        let name = one["name"].as_str().unwrap();
                        let file = self.file.get(name).ok_or((404, format!("there is no {name}")))?;
                        let rows = file.len() / WIDTH;
                        let mut matrix = file.clone();
                        let steps = one["steps"].as_array().unwrap();
                        let mut mine: std::collections::BTreeSet<usize> = one["rows"].as_array().unwrap().iter().flat_map(|part| {
                            let first = part[0].as_u64().unwrap() as usize;
                            first..first + part[1].as_u64().unwrap() as usize
                        }).collect();
                        if mine.is_empty() {
                            mine = (0..rows).collect();
                        }
                        for _ in steps {
                            for step in steps {
                                let (first, count) = Model::span(&step["body"], rows);
                                if (first..first + count).any(|row| mine.contains(&row)) {
                                    mine.extend(first..first + count);
                                }
                            }
                        }
                        let mut told = Vec::new();
                        for step in steps {
                            told.push(self.step(step["what"].as_str().unwrap(), &step["body"], &mut matrix)?);
                        }
                        for row in mine {
                            let part = row * WIDTH..(row + 1) * WIDTH;
                            rows_of += 1;
                            moved += usize::from(now[name][part.clone()] != matrix[part.clone()]);
                            as_file += usize::from(file[part.clone()] == matrix[part.clone()]);
                            now.get_mut(name).unwrap()[part.clone()].copy_from_slice(&matrix[part]);
                        }
                        all.push(json!({ "name": name, "steps": told }));
                    }
                    let look = body["only_look"] == true;
                    if !look {
                        self.past.push(std::mem::replace(&mut self.now, now));
                    }
                    json!({ "rows": rows_of, (if look { "rows_off" } else { "rows_moved" }): moved, "rows_as_in_the_file": as_file, "tensors": all })
                }
                "/changes" => json!({ "history": [], "changed": self.now.iter().filter(|(name, now)| **now != self.file[*name]).map(|(name, _)| json!({ "name": name, "rows": [] })).collect::<Vec<_>>() }),
                "/check" => json!({ "rows_as_in_the_file": 0, "rows_changed": self.changed_rows(), "rows_wrong": 0 }),
                "/aside" => {
                    if body["on"] == true {
                        let file = self.file.clone();
                        self.aside = Some((std::mem::replace(&mut self.now, file), std::mem::take(&mut self.directions)));
                    } else if let Some((now, directions)) = self.aside.take() {
                        (self.now, self.directions) = (now, directions);
                    }
                    self.about()
                }
                "/look" => {
                    let all = &self.now[&name][part];
                    json!({ "min": all.iter().copied().fold(f32::MAX, f32::min), "max": all.iter().copied().fold(f32::MIN, f32::max),
                        "rms": (all.iter().map(|x| x * x).sum::<f32>() / all.len() as f32).sqrt(), "zeros": all.iter().filter(|x| **x == 0.0).count() })
                }
                "/search" => {
                    let least = body["where"][0]["a"].as_f64().unwrap_or(0.0) as f32;
                    let hits: Vec<Value> = self.now[&name].iter().enumerate().filter(|(_, x)| x.abs() > least)
                        .map(|(at, x)| json!({ "name": name, "row": at / WIDTH, "col": at % WIDTH, "value": x })).collect();
                    json!({ "total": hits.len(), "hits": hits })
                }
                "/undo" => {
                    self.now = self.past.pop().ok_or((409, String::from("nothing to undo")))?;
                    json!({ "left": self.past.len() })
                }
                "/restore" => {
                    self.past.push(self.now.clone());
                    if name.is_empty() {
                        self.now = self.file.clone();
                    } else {
                        let file = self.file[&name][part.clone()].to_vec();
                        self.now.get_mut(&name).unwrap()[part].copy_from_slice(&file);
                    }
                    json!({ "rows": 0 })
                }
                "/direction" => {
                    let scale = body["scale"].as_f64().unwrap_or(0.0) as f32;
                    match body["layer"].as_u64() {
                        None => self.directions.clear(),
                        Some(layer) if scale == 0.0 => {
                            self.directions.remove(&(layer as usize));
                        }
                        Some(layer) => {
                            let numbers = unpacked(body["direction"].as_str().unwrap_or(""));
                            self.directions.insert(layer as usize, numbers.iter().map(|one| one * scale).collect());
                        }
                    }
                    self.about()
                }
                "/trace" => {
                    let text = match body["messages"].as_array() {
                        Some(all) => all.iter().map(|one| one["content"].as_str().unwrap_or("")).collect::<String>(),
                        None => body["prompt"].as_str().unwrap_or("").to_string(),
                    };
                    let states = self.states(&text);
                    let follow: Vec<usize> = body["follow"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|one| one.as_u64().map_or_else(|| id_of(one.as_str().unwrap_or("")), |id| id as usize))
                        .collect();
                    let words = body["words"].as_u64().unwrap_or(5) as usize;
                    let which: Vec<usize> = match &body["layers"] {
                        Value::Bool(false) => Vec::new(),
                        Value::Array(some) => some.iter().map(|one| one.as_u64().unwrap() as usize).collect(),
                        _ => (0..LAYERS).collect(),
                    };
                    let mut out = json!({ "tokens": text.len(), "output": "output.weight", "answer": self.said(&states[LAYERS - 1], words, &follow) });
                    if body["states"] == true {
                        out["last"] = json!(packed(&states[LAYERS - 1]));
                    }
                    out["layers"] = which
                        .into_iter()
                        .map(|layer| {
                            let mut one = self.said(&states[layer], words, &follow);
                            one["layer"] = json!(layer);
                            one["size"] = json!(states[layer].iter().map(|x| x * x).sum::<f32>().sqrt());
                            one["experts"] = json!(Model::experts(&text, layer).map(|expert| [expert, 1]));
                            if body["states"] == true {
                                one["state"] = json!(packed(&states[layer]));
                            }
                            one
                        })
                        .collect();
                    out
                }
                _ => return Err((404, format!("there is no {path}"))),
            }))
        }
    }

    pub fn word(id: usize) -> String {
        char::from(b'a' + id as u8).to_string()
    }

    pub fn id_of(text: &str) -> usize {
        text.trim().bytes().next().map_or(0, |byte| (byte.to_ascii_lowercase().wrapping_sub(b'a')) as usize % WORDS)
    }

    pub struct Playing {
        pub model: Arc<Mutex<Model>>,
        server: Arc<tiny_http::Server>,
        _turn: MutexGuard<'static, ()>,
    }

    impl Drop for Playing {
        fn drop(&mut self) {
            jobs::stop();
            jobs::wait();
            closed();
            self.server.unblock();
        }
    }

    /// Start the played engine and have the program take it for the loaded model.
    pub fn play() -> Playing {
        let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let model = Arc::new(Mutex::new(Model::new()));
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let (held, heard) = (model.clone(), server.clone());
        std::thread::spawn(move || {
            for mut request in heard.incoming_requests() {
                let mut text = String::new();
                let _ = request.as_reader().read_to_string(&mut text);
                let body: Value = serde_json::from_str(&text).unwrap_or(json!({}));
                let url = request.url().to_string();
                let keyed = request.headers().iter().any(|one| one.field.equiv(HEADER) && one.value.as_str() == "the key");
                let mut model = lock(&held);
                let answer = match url.strip_prefix("/live") {
                    Some(_) if !keyed => Err((401, "the key is missing".to_string())),
                    Some(path) => model.answer(path, &body),
                    // An answer to a chat is the likeliest word, three times over.
                    None => {
                        let text: String = body["messages"].as_array().into_iter().flatten().map(|one| one["content"].as_str().unwrap_or("")).collect();
                        let said = model.said(&model.states(&text)[LAYERS - 1], 1, &[]);
                        let word = said["words"][0]["text"].as_str().unwrap().repeat(3);
                        Ok(Answer::Record(json!({ "choices": [{ "message": { "content": word }, "finish_reason": "stop" }] })))
                    }
                };
                let lost = model.lose.is_some_and(|path| url.ends_with(path));
                if lost {
                    model.lose = None;
                }
                drop(model);
                if lost {
                    let mut to = request.into_writer();
                    let _ = to.write_all(b"nothing that could be read\r\n\r\n").and_then(|()| to.flush());
                    continue;
                }
                let (status, kind, bytes) = match answer {
                    Ok(Answer::Record(told)) => (200, "application/json", told.to_string().into_bytes()),
                    Ok(Answer::Numbers(bytes)) => (200, "application/octet-stream", bytes),
                    Err((status, why)) => (status, "application/json", json!({ "error": why }).to_string().into_bytes()),
                };
                let header = tiny_http::Header::from_bytes("Content-Type", kind).unwrap();
                let _ = request.respond(tiny_http::Response::from_data(bytes).with_status_code(status).with_header(header));
            }
        });
        opened(&url, Some("the key".into()), "played");
        Playing { model, server, _turn: turn }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_made_only_while_the_setting_is_on() {
        // An engine that a test starts sets the word as its settings have it.
        let (_data, _turn) = (crate::config::test_turn(), played::play());
        want(false);
        assert_eq!(new_key(), None);
        want(true);
        let (one, other) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(one.len(), 64);
        assert_ne!(one, other);
        want(false);
    }

    #[test]
    fn numbers_survive_the_way_there_and_back() {
        let numbers = [0.0, -1.5, f32::MIN_POSITIVE, 3.25e7];
        assert_eq!(unpacked(&packed(&numbers)), numbers);
        assert!(unpacked("no numbers!").is_empty());
    }

    #[test]
    fn a_page_reads_and_changes_the_model() {
        let play = played::play();
        let about = call(&json!({ "op": "get", "path": "" })).unwrap();
        assert_eq!(about["layers"], played::LAYERS);
        assert_eq!(changed(), Changed::default());
        let was = rows("output.weight", 2, 1, "now").unwrap();
        call(&json!({ "op": "change", "what": "change", "body": { "name": "output.weight", "first": 2, "count": 1, "op": "multiply", "value": 2 } })).unwrap();
        assert_eq!(changed().rows, 1);
        assert_eq!(rows("output.weight", 2, 1, "now").unwrap(), was.iter().map(|one| one * 2.0).collect::<Vec<_>>());
        assert_eq!(rows("output.weight", 2, 1, "file").unwrap(), was);
        call(&json!({ "op": "change", "what": "undo", "body": {} })).unwrap();
        assert_eq!(changed().rows, 0);
        // What the engine refuses is told in its words.
        let why = call(&json!({ "op": "ask", "path": "/rows", "body": { "name": "x" } })).unwrap_err();
        assert_eq!(why, "there is no x");
        // Looked at while the turn is still held: the next test opens a model of its own as soon as it has it.
        closed();
        assert!(place().is_none());
        drop(play);
    }

    #[test]
    fn a_page_reaches_nothing_else_of_the_engine() {
        let _play = played::play();
        for asked in [
            json!({ "op": "get", "path": "/../health" }),
            json!({ "op": "ask", "path": "/change", "body": {} }),
            json!({ "op": "change", "what": "trace", "body": {} }),
            json!({ "op": "melt" }),
            json!({}),
        ] {
            assert!(call(&asked).is_err(), "{asked}");
        }
    }

    #[test]
    fn without_a_loaded_model_there_is_a_reason() {
        let play = played::play();
        closed();
        assert_eq!(get("").unwrap_err().text, "No model is loaded with live weights");
        drop(play);
    }
}

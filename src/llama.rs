// The llama-server process, and the OpenAI compatible calls to it.
//
// Autumn Natter never loads a model by itself. It starts llama-server as a child process and
// sends requests to it over HTTP on the loopback address only.

use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering, AtomicU8};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::config::ModelSettings;
use crate::gpu::Gpu;
use crate::tether::{self, Tethered};
use crate::util;

// KV cache types llama.cpp accepts for -ctk and -ctv.
pub const KV_TYPES: &[&str] = &[
    "f32", "f16", "bf16", "q8_0", "q4_0", "q4_1", "iq4_nl", "q5_0", "q5_1",
];

// Speculative decoding methods llama.cpp accepts for --spec-type, with the text each choice of
// the settings panel pointers to the server. The two remain together here because some choices are
// a pair: ngram-mod and a draft model (MTP or DFlash) at once, which the server takes as a
// comma-separated list and runs both ways of guessing.
//
// The place in this list is the number a set of settings keeps, so a new choice goes at the
// end: the choices before it keep the places the settings files of the users name.
pub const SPEC_TYPES: &[(&str, &str)] = &[
    ("none", "none"),
    ("draft-simple", "draft-simple"),
    ("draft-eagle3", "draft-eagle3"),
    ("draft-mtp", "draft-mtp"),
    ("draft-dflash", "draft-dflash"),
    ("draft-dspark", "draft-dspark"),
    ("ngram-simple", "ngram-simple"),
    ("ngram-map-k", "ngram-map-k"),
    ("ngram-map-k4v", "ngram-map-k4v"),
    ("ngram-mod", "ngram-mod"),
    ("ngram-cache", "ngram-cache"),
    // The pair. The ngram-mod guesses come out of the conversation itself and cost nothing of
    // the model, and the MTP header guesses what it can while the n-grams remain empty handed.
    ("ngram-mod + MTP", "ngram-mod,draft-mtp"),
    // The same pair with a DFlash draft model, which is the file named as the draft model.
    ("ngram-mod + DFlash", "ngram-mod,draft-dflash"),
];

// The names of the choices, for the settings panel.
pub fn spec_names() -> Vec<&'static str> {
    SPEC_TYPES.iter().map(|(name, _value)| *name).collect()
}

// The text one choice pointers to `--spec-type`. A place outside the list is read as all of it
// being off, which is what a settings file that names no choice means.
pub fn spec_value(index: usize) -> &'static str {
    SPEC_TYPES
        .get(index)
        .map(|(_name, value)| *value)
        .unwrap_or("none")
}

// True when the choice requests the ngram-mod guesses, on its own or beside another way of
// guessing. The three numbers of ngram-mod go to the server only then.
pub fn spec_has_ngram_mod(index: usize) -> bool {
    spec_value(index).contains("ngram-mod")
}

// True when the choice requests the MTP header of the model. The header is then the file the
// drafts come from.
pub fn spec_has_mtp(index: usize) -> bool {
    spec_value(index).contains("draft-mtp")
}

// Model load modes shown in the user interface. The value handed to llama.cpp is the last one,
// because directio is called dio there.
pub const LOAD_MODES: &[&str] = &["none", "mmap", "mlock", "mmap+mlock", "directio"];

fn load_mode_value(index: usize) -> &'static str {
    match index {
        0 => "none",
        2 => "mlock",
        3 => "mmap+mlock",
        4 => "dio",
        _ => "mmap",
    }
}

// A model file the user can pick.
#[derive(Clone, Debug)]
pub struct ModelInfo {
    pub path: PathBuf,
    // Name without the folder and without the file ending.
    pub name: String,
    // GGUF or Safetensors.
    pub kind: &'static str,
}

impl ModelInfo {
    // The id of a model is its full path. It is stable across runs.
    pub fn id(&self) -> String {
        self.path.display().to_string()
    }
}

// Search for model files in a directory tree. Hidden folders are skipped. A model that was
// split into parts remains once in the list, and a model that is in a directory of its own is
// named for that folder.
pub fn list_models(dir: &Path) -> Vec<ModelInfo> {
    let mut found: Vec<ModelInfo> = Vec::new();
    walk(dir, 0, 3, &mut found);
    let mut out = named_models(dir, found);
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

// The marker of a split at the end of the name of a model file: `-00001-of-00033`, or the same
// with underscores. It gives the name the model has without the marker, the number of this
// part, and the number of parts in all. A name with no marker gives nothing, so a model of
// eight billion parameters called `llama-3-8b` keeps its name.
fn shard_of(stem: &str) -> Option<(String, usize, usize)> {
    let (before, total) = stem.rsplit_once(['-', '_'])?;
    let total: usize = total.parse().ok()?;
    let (before_of, word) = before.rsplit_once(['-', '_'])?;
    if !word.eq_ignore_ascii_case("of") {
        return None;
    }
    let (base, number) = before_of.rsplit_once(['-', '_'])?;
    let number: usize = number.parse().ok()?;
    // A name that is nothing but the marker of a split names no model.
    if base.is_empty() || number == 0 {
        return None;
    }
    Some((base.to_string(), number, total))
}

// One part of a split, or a whole model, with the name it is in the list under. The parts of
// one model are gathered under the folder they are in and their name without the marker of the
// split; the first of them is kept, for the rest hang off it and are no choice of their own. A
// model that is in a directory of its own inside the directory of models is named for that
// folder, which is the name the user gave it when the files were put there.
fn named_models(root: &Path, found: Vec<ModelInfo>) -> Vec<ModelInfo> {
    // One entry per model: the folder, the name without the marker of a split, the number of
    // the part kept, and the record the list is drawn from.
    let mut kept: Vec<(PathBuf, String, usize, ModelInfo)> = Vec::new();
    for model in found {
        let stem = model.name.clone();
        let (base, number) = match shard_of(&stem) {
            Some((base, number, _total)) => (base, number),
            None => (stem, 1usize),
        };
        let dir = model
            .path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| root.to_path_buf());
        match kept
            .iter_mut()
            .find(|(d, b, _, _)| *d == dir && *b == base)
        {
            // The lowest number of the split is the part that opens the rest.
            Some(slot) if number < slot.2 => *slot = (dir, base, number, model),
            Some(_) => {}
            None => kept.push((dir, base, number, model)),
        }
    }
    // How many models are in each folder, looked up before the folders are given away one by
    // one.
    let mut counts: Vec<(PathBuf, usize)> = Vec::new();
    for (dir, _, _, _) in kept.iter() {
        match counts.iter_mut().find(|(d, _)| d == dir) {
            Some((_, n)) => *n += 1,
            None => counts.push((dir.clone(), 1)),
        }
    }
    let count_at = |dir: &Path| -> usize {
        counts
            .iter()
            .find(|(d, _)| d == dir)
            .map(|(_, n)| *n)
            .unwrap_or(1)
    };
    let mut out: Vec<ModelInfo> = Vec::with_capacity(kept.len());
    for (dir, base, _number, mut model) in kept {
        if dir != root {
            let folder = dir
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            // The directory of one model names that model. A directory of more than one cannot
            // name them all as well, so the name of the file is kept beside it.
            model.name = match (folder.is_empty(), count_at(&dir)) {
                (true, _) => base,
                (false, 1) => folder,
                (false, _) => format!("{folder} ({base})"),
            };
        } else {
            model.name = base;
        }
        out.push(model);
    }
    out
}

// The name a projector of a split model answers to: the name of the model without the marker of
// the split.
fn shard_base(stem: &str) -> String {
    match shard_of(stem) {
        Some((base, _number, _total)) => base,
        None => stem.to_string(),
    }
}

fn walk(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<ModelInfo>) {
    if depth > max_depth {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if name.starts_with('.') {
                continue;
            }
            walk(&path, depth + 1, max_depth, out);
            continue;
        }
        let lower = name.to_lowercase();
        let kind = if lower.ends_with(".gguf") {
            "GGUF"
        } else if lower.ends_with(".safetensors") {
            "Safetensors"
        } else {
            continue;
        };
        // A vision projector file is not a model on its own.
        if lower.contains("mmproj") {
            continue;
        }
        // Nor is an MTP head: it is loaded beside its model, by `find_mtp`.
        if crate::gguf::is_mtp_head(&path) {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(name);
        out.push(ModelInfo {
            path,
            name: stem,
            kind,
        });
    }
}

// Find the vision projector that belongs to a model. It is searched for where the files of the
// model remain, which is a directory of its own when the model has one, and not in the
// directory of models the user pointed at.
pub fn find_mmproj(model: &Path) -> Option<PathBuf> {
    let dir = model.parent()?;
    let stem = model.file_stem()?.to_string_lossy().to_lowercase();
    // The marker of a split is no part of the name a projector answers to.
    let base = shard_base(&stem).to_lowercase();
    let entries = fs::read_dir(dir).ok()?;
    let mut fallback: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.contains("mmproj") {
            continue;
        }
        if !name.ends_with(".gguf") {
            continue;
        }
        let pstem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| name.clone());
        // A projector that was split too is read from its first part.
        if let Some((_pbase, number, _total)) = shard_of(&pstem) {
            if number != 1 {
                continue;
            }
        }
        // Prefer the projector named after the model, with the marker of a split on either side
        // removed.
        let pbase = shard_base(&pstem);
        if pbase.starts_with(&base) || base.starts_with(&pbase) || name.starts_with(&stem) {
            return Some(path);
        }
        if fallback.is_none() {
            fallback = Some(path);
        }
    }
    fallback
}

// Find the MTP header that belongs to a model, the way the vision projector is found: where the
// files of the model remain, which is a directory of its own when the model has one, and not in
// the directory of models the user pointed at.
//
// A header answers to `mtp` in its name. It is never the file of the model itself, for a model
// whose own name carries the word is not a header of itself, and the server would be asked to
// header a model with the model.
/// The shared MTP head (Unsloth's `mtp-<model>-shared-<quant>.gguf`) that sits beside a model, which
/// Strata makes its draft layer from, with nothing to fetch.
pub fn find_shared_mtp(model: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(model.parent()?).ok()?;
    let mut heads: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path != model
                && path.file_name().is_some_and(|name| {
                    let name = name.to_string_lossy().to_lowercase();
                    name.ends_with(".gguf") && name.contains("mtp")
                })
        })
        .collect();
    heads.sort();
    heads.into_iter().find(|head| crate::gguf::is_shared_mtp_head(head))
}

pub fn find_mtp(model: &Path) -> Option<PathBuf> {
    let dir = model.parent()?;
    let stem = model.file_stem()?.to_string_lossy().to_lowercase();
    let base = shard_base(&stem);
    let entries = fs::read_dir(dir).ok()?;
    let mut fallback: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".gguf") || !name.contains("mtp") {
            continue;
        }
        if path == model {
            continue;
        }
        let hstem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| name.clone());
        // A header that was split too is read from its first part.
        if let Some((_hbase, number, _total)) = shard_of(&hstem) {
            if number != 1 {
                continue;
            }
        }
        // Prefer the header named for the model it headers, with the word for the header
        // anywhere between the two ends of the name.
        let hbase = shard_base(&hstem);
        if hbase.starts_with(&base) || base.starts_with(&hbase) {
            return Some(path);
        }
        if fallback.is_none() {
            fallback = Some(path);
        }
    }
    fallback
}

// The notes of a start that report something the user asked for and did not get.
const NOT_KEPT_WORDS: &str = "The conversations the model has read through cannot be kept:";
const NO_TEMPLATE_WORDS: &str =
    "This model has no usable chat template, so no tool and no thinking mode is proposed";
const NO_PROJECTOR_WORDS: &str = "No vision projector file next to";

pub fn is_warning(note: &str) -> bool {
    note.starts_with(NOT_KEPT_WORDS)
        || note == NO_TEMPLATE_WORDS
        || note.starts_with(NO_PROJECTOR_WORDS)
        || crate::strata_q4::is_loop_warning(note)
}

// Whether a Strata process of this program is running.
pub static STRATA_RUNNING: AtomicBool = AtomicBool::new(false);

// What llama-server writes for an argument it does not know, and what the user is told then.
const NO_TABLE_ARGUMENT: &str = "invalid argument: -lzm";
const NO_TABLE_WORDS: &str =
    "This llama.cpp does not know -lzm, so the n-gram/lookup table setting is not applied";

// Take out the table offload this program added. It stands before the user's own arguments.
fn without_table_argument(args: &mut Vec<String>) {
    if let Some(at) = args.iter().position(|arg| arg == "-lzm") {
        args.drain(at..(at + 2).min(args.len()));
    }
}

// llama-server is told the sampling and the like as it starts. A server of Strata or Autumn Engine
// is told them with every request, so they are kept here for the address of the one that runs.
static STRATA_FIELDS: std::sync::Mutex<Option<(String, serde_json::Map<String, Value>)>> =
    std::sync::Mutex::new(None);

fn keep_strata_fields(fields: Option<(String, serde_json::Map<String, Value>)>) {
    *STRATA_FIELDS.lock().unwrap_or_else(|held| held.into_inner()) = fields;
}

// A request as it goes to the server at an address.
fn request_for<'a>(base_url: &str, body: &'a Value) -> std::borrow::Cow<'a, Value> {
    match STRATA_FIELDS.lock().unwrap_or_else(|held| held.into_inner()).as_ref() {
        Some((url, fields)) if url == base_url => {
            std::borrow::Cow::Owned(crate::strata_args::with_fields(body, fields))
        }
        _ => std::borrow::Cow::Borrowed(body),
    }
}

// Whether a Strata server takes a video, from its `/health`: it says `video` when it has a picture reader, and reads the video as groups of two
// frames or as pictures, whichever the reader can. A Strata that says nothing is one that drops a video part without a word, so it is sent none.
fn strata_takes_video(health: &Value) -> bool {
    health["video"] == true
}

// The process of a server. The `Server` has it, and so has the `Hold` of the program.
type Process = Arc<Mutex<Tethered>>;

fn child_of(process: &Process) -> MutexGuard<'_, Tethered> {
    process.lock().unwrap_or_else(|held| held.into_inner())
}

fn ended(process: &Process) -> bool {
    child_of(process).ended()
}

// End a process at once, with everything it started, and wait until it is gone. The process is let
// go of between two looks at it, so a wait here never holds up the closing of the program.
fn end_now(process: &Process) {
    {
        let mut child = child_of(process);
        // Only a child that was not waited for still has its number.
        if !child.ended() {
            util::stop_tree(child.id());
        }
    }
    while !ended(process) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

// The hold the program has on the server it runs. The turn that loads a model, and the unload that
// writes the conversations out, keep the `Server` to themselves for minutes; the program that
// closes ends the process through this, whatever they wait for. Every server is started through it,
// so none is started once the program has closed.
#[derive(Clone, Default)]
pub struct Hold(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    closed: bool,
    process: Option<Process>,
}

// How long a process that was ended by force is waited for. It is gone at once, unless a driver
// still has it.
const FORCED_WAIT: Duration = Duration::from_secs(5);

// How long an engine that was asked to end is given for it, by the program and by the watch that ends
// it when the program is gone.
const STRATA_GIVEN: Duration = Duration::from_secs(60);
const AUTUMN_GIVEN: Duration = Duration::from_secs(20);

impl Hold {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn spawn(&self, command: &mut Command, given: Duration) -> std::io::Result<Process> {
        // The lock is kept over the start, so `close` finds either the process or no start at all.
        let mut held = self.held();
        if held.closed {
            return Err(std::io::Error::other("Autumn Natter is closing"));
        }
        let process = Arc::new(Mutex::new(tether::spawn(command, given)?));
        held.process = Some(process.clone());
        Ok(process)
    }

    // End the server that still runs, and start no other from here on. True when there was one.
    pub fn close(&self) -> bool {
        let process = {
            let mut held = self.held();
            held.closed = true;
            held.process.take()
        };
        let Some(process) = process.filter(|one| !ended(one)) else { return false };
        let (done, gone) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            end_now(&process);
            let _ = done.send(());
        });
        let _ = gone.recv_timeout(FORCED_WAIT);
        true
    }

    // The number of the process of the server that runs.
    #[cfg(test)]
    pub fn pid(&self) -> Option<u32> {
        self.held().process.as_ref().filter(|one| !ended(one)).map(|one| child_of(one).id())
    }
}

// The running llama-server process.
pub struct Server {
    // The process. None for a server that is on another computer and reached through the link, which
    // this program never started and never stops.
    child: Option<Process>,
    // Address of the health and chat endpoints of this run.
    pub url: String,
    // Tokens the current chat can hold.
    pub ctx_total: u64,
    pub model_id: String,
    // Notes for the user, for example a missing vision projector.
    pub notes: Vec<String>,
    // True when the model runs on Strata, whose process owns a server it must stop itself.
    pub strata: bool,
    // True when the model runs on Autumn Engine (autumn.rs), which is asked to end so it can keep
    // where it put the experts of the model.
    pub autumn: bool,
    // True when a request may give the server more tools to read calls with than its chat
    // template writes into the prompt, as `chat_template_kwargs.tools` names them.
    pub splits_tools: bool,
    // The seed of the evaluation chat this run was started for, or nothing for an ordinary run.
    pub evaluation: Option<i64>,
    // The orchestration this run was started for, as `ModelSettings::orchestra` names it.
    pub orchestra: Option<String>,
    // True when the server said it takes video: the projector reads it, which `/props` names
    // under `modalities`. Strata reads pictures only, so a run of it is never one.
    pub video: bool,
    // True when the engine was given a key to its weights (`src/live`).
    pub live: bool,
}

// Give an engine a key to its weights when the user has the live weights on. Without one the engine
// has no such door, so a key that came with the environment of this program is taken away as well.
fn live_key(command: &mut Command) -> Option<String> {
    let key = crate::live::new_key();
    match &key {
        Some(key) => command.env(crate::live::KEY_NAME, key),
        None => command.env_remove(crate::live::KEY_NAME),
    };
    key
}

impl Server {
    // Stop the child process. The call is safe more than once.
    pub fn stop(&mut self) {
        // What was changed in the weights goes with the engine that holds them.
        if self.live {
            crate::live::closed();
        }
        if self.strata {
            self.stop_strata();
            return;
        }
        if self.autumn {
            self.stop_autumn();
            return;
        }
        self.stop_now();
    }

    // A server of another computer, reached through the local bridge of the link. Nothing here
    // starts it or stops it: the other computer holds the model.
    pub fn linked(url: String, model_id: String, ctx_total: u64, video: bool, splits_tools: bool, notes: Vec<String>) -> Server {
        Server {
            child: None,
            url,
            ctx_total,
            model_id,
            notes,
            strata: false,
            autumn: false,
            splits_tools,
            evaluation: None,
            orchestra: None,
            video,
            live: false,
        }
    }

    // Strata is asked to end, so it can stop the server it started, and given a minute for it.
    fn stop_strata(&mut self) {
        self.ask_to_end(STRATA_GIVEN);
        keep_strata_fields(None);
        STRATA_RUNNING.store(false, Ordering::SeqCst);
    }

    // Autumn Engine is asked to end, which writes where it put the experts for the next start, and given
    // twenty seconds for it.
    fn stop_autumn(&mut self) {
        self.ask_to_end(AUTUMN_GIVEN);
        keep_strata_fields(None);
    }

    // Ask the process to end, and end it when it did not within the time given.
    #[cfg_attr(not(unix), allow(unused_variables))]
    fn ask_to_end(&mut self, given: Duration) {
        let Some(process) = self.child.as_ref() else { return };
        #[cfg(unix)]
        {
            let mut child = child_of(process);
            if !child.ended() {
                // SAFETY: the child has not been waited for, so the number is still its own.
                unsafe {
                    libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
                }
            }
            drop(child);
            let until = Instant::now() + given;
            while Instant::now() < until && !ended(process) {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        end_now(process);
    }

    // Start a model on Autumn Engine and wait until it answers. `ask` is what autumn.rs made of the
    // settings of the model.
    pub fn start_autumn(
        binary: &Path,
        model: &ModelInfo,
        ask: &crate::autumn::Ask,
        settings: &ModelSettings,
        cancel: Option<&AtomicBool>,
        hold: &Hold,
    ) -> Result<Server, String> {
        let port = ask
            .args
            .iter()
            .position(|arg| arg == "--port")
            .and_then(|at| ask.args.get(at + 1))
            .cloned()
            .unwrap_or_default();
        let log_place = crate::logs::start(crate::logs::Kind::Server);
        let mut command = Command::new(binary);
        command.args(&ask.args).envs(ask.env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null());
        let key = live_key(&mut command);
        match open_log(log_place.as_deref()).and_then(|file| file.try_clone().ok().map(|copy| (file, copy))) {
            Some((file, copy)) => {
                command.stdout(Stdio::from(file)).stderr(Stdio::from(copy));
            }
            None => {
                command.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let child = hold.spawn(&mut command, AUTUMN_GIVEN).map_err(|problem| format!("Cannot start Autumn Engine: {problem}"))?;
        let mut server = Server {
            child: Some(child),
            url: format!("http://127.0.0.1:{port}"),
            ctx_total: settings.ctx_size as u64,
            model_id: model.id(),
            notes: ask.notes.clone(),
            strata: false,
            autumn: true,
            splits_tools: false,
            evaluation: settings.evaluation,
            orchestra: settings.orchestra.clone(),
            video: false,
            live: key.is_some(),
        };
        // A first read of a big model from the disk takes minutes; the engine answers 503 until it is in.
        let deadline = Instant::now() + Duration::from_secs(1800);
        loop {
            let failed = if load_stopped(cancel) {
                Some(STOPPED_LOAD_WORDS.to_string())
            } else if !server.alive() {
                Some(format!("Autumn Engine stopped before it was ready\n{}", read_tail(log_place.as_deref(), 1600)))
            } else if Instant::now() > deadline {
                Some(format!("Autumn Engine did not become ready in time\n{}", read_tail(log_place.as_deref(), 1600)))
            } else {
                None
            };
            if let Some(words) = failed {
                server.stop();
                return Err(words);
            }
            if let Ok(health) = get_json(&format!("{}/health", server.url)) {
                if health["status"] == "ok" {
                    let props = get_json(&format!("{}/props", server.url)).unwrap_or(json!({}));
                    let told = props["n_ctx"]
                        .as_u64()
                        .or_else(|| props["default_generation_settings"]["n_ctx"].as_u64());
                    if let Some(context) = told.filter(|n| *n > 0) {
                        server.ctx_total = context;
                    }
                    keep_strata_fields(Some((server.url.clone(), ask.request.clone())));
                    crate::live::opened(&server.url, key, &server.model_id);
                    return Ok(server);
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    // Start a model on Strata and wait until it answers. `ask` says what is wanted of it.
    pub fn start_strata(
        model: &ModelInfo,
        ask: &crate::engines::StrataAsk,
        context: u32,
        cancel: Option<&AtomicBool>,
        hold: &Hold,
    ) -> Result<Server, String> {
        let start = crate::engines::strata_start(ask, cancel)?;
        let mut command = start.command;
        let log_place = crate::logs::start(crate::logs::Kind::Server);
        command.stdin(Stdio::null());
        let key = live_key(&mut command);
        match open_log(log_place.as_deref()).and_then(|file| file.try_clone().ok().map(|copy| (file, copy))) {
            Some((file, copy)) => {
                command.stdout(Stdio::from(file)).stderr(Stdio::from(copy));
            }
            None => {
                command.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let child = hold.spawn(&mut command, STRATA_GIVEN).map_err(|problem| format!("Cannot start Strata: {problem}"))?;
        STRATA_RUNNING.store(true, Ordering::SeqCst);
        let mut server = Server {
            child: Some(child),
            url: format!("http://127.0.0.1:{}", ask.port),
            ctx_total: context as u64,
            model_id: model.id(),
            notes: start.notes,
            strata: true,
            autumn: false,
            splits_tools: false,
            evaluation: None,
            orchestra: None,
            video: false,
            live: key.is_some(),
        };
        // Strata prepares a model before its first run, which can take far longer than a load.
        let deadline = Instant::now() + Duration::from_secs(3600);
        loop {
            let failed = if load_stopped(cancel) {
                Some(STOPPED_LOAD_WORDS.to_string())
            } else if !server.alive() {
                Some(format!("Strata stopped before it was ready\n{}", read_tail(log_place.as_deref(), 1600)))
            } else if Instant::now() > deadline {
                Some(format!("Strata did not become ready in time\n{}", read_tail(log_place.as_deref(), 1600)))
            } else {
                None
            };
            if let Some(words) = failed {
                server.stop();
                return Err(words);
            }
            if let Ok(health) = get_json(&format!("{}/health", server.url)) {
                if health["service"] == "strata" && health["loaded"] == true {
                    if let Some(context) = health["max_context"].as_u64().filter(|n| *n > 0) {
                        server.ctx_total = context;
                    }
                    server.splits_tools = health["chat_template_tools_override"] == true;
                    server.video = strata_takes_video(&health);
                    // A start that was given a loop adapter says whether the loop runs, in the notes of the start.
                    if ask.shape == Some(crate::strata_q4::SHAPE) && ask.settings.loop_adapter.is_some() {
                        server.notes.push(crate::strata_q4::loop_note(&health));
                    }
                    keep_strata_fields(Some((server.url.clone(), ask.settings.request.clone())));
                    crate::live::opened(&server.url, key, &server.model_id);
                    return Ok(server);
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    // True while the process is still running.
    pub fn alive(&mut self) -> bool {
        let Some(process) = self.child.as_ref() else {
            // A server of another computer is alive while it answers the health call.
            return get_json(&format!("{}/health", self.url)).is_ok();
        };
        // A process whose handle is removed is treated as dead.
        !ended(process)
    }


    // Start llama-server and wait until it answers.
    //
    // The thinking mode, the choice of keeping the thinking, the tools of the chat and the
    // sandbox of the sandbox are on none of the flags of the server: they ride on every ask
    // instead (see `thinking_kwargs`), so a change of any of them leaves this process, and the
    // model it loaded, be. What a server is started with is the model and the settings of the
    // Model tab, and nothing else.
    //
    // `keep_talks` names the folder the server writes the conversations it has worked through
    // into, and reads them back from -- see `slot_save_flags`. It is none when the user has
    // switched the keeping off, and nothing of a conversation is then kept anywhere.
    //
    // `cancel` is the flag an answer is stopped with. The reading-in of a big model is minutes
    // of waiting, and a stop asked for in the middle of them is asked for the whole of the turn
    // - the load with it - so the flag is looked at again every round of the wait below. A child
    // that is stopped this way is stopped where it stands and nothing is tried again: a second
    // load would be a load the user asked for a second time. No flag is given where nothing of a
    // load may be stopped. `hold` is what the program keeps of the process.
    pub fn start(
        binary: &Path,
        model: &ModelInfo,
        settings: &ModelSettings,
        gpus: &[Gpu],
        keep_talks: Option<&Path>,
        cancel: Option<&AtomicBool>,
        hold: &Hold,
    ) -> Result<Server, String> {
        let port = util::free_port().ok_or("No free port on this machine")?;
        let gpus = crate::gpu::selected(gpus, &settings.gpu_enabled);
        let gpus = gpus.as_slice();
        let mut notes = Vec::new();
        // The folder has to remain before it is named to the server, for the server throws out
        // an argument that names no folder of the disk, and the keeping of every conversation
        // would go missing with it. A folder that cannot be made is set to the user; the server
        // starts none the less, only without the keeping.
        //
        // The switch of the default arguments holds for this text as well, so a server that is
        // given a command line of the user's own is not given an argument it may not know. With
        // the switch off no conversation is kept.
        let keeping = match keep_talks {
            Some(dir) if settings.send_default_args => match fs::create_dir_all(dir) {
                Ok(()) => slot_save_flags(dir),
                Err(problem) => {
                    notes.push(format!(
                        "{} the program directory could not be made ({})",
                        NOT_KEPT_WORDS,
                        problem
                    ));
                    Vec::new()
                }
            },
            // No folder at all, or the switch of the default arguments off: nothing is named to
            // the server, and nothing is kept.
            _ => Vec::new(),
        };
        // Every start requests the chat template of the model. Three items of a chat are
        // extracted from that template and nothing else: the tools the chat proposes, the
        // thinking mode, and the keeping of the thinking. A model whose template will not be is
        // started again without it, and such a server reads no tool call and no thinking flag.
        let mut template = true;
        // A template that takes a message of the system only at the head is started changed, so
        // a switch of a tool can be told in the middle of a chat. See `toolnotes`.
        let mut late = settings.clone();
        if settings.send_default_args && !settings.extra_args.contains("--chat-template") {
            let held = if settings.chat_template.trim().is_empty() {
                crate::gguf::read_string(&model.path, "tokenizer.chat_template")
            } else {
                Some(settings.chat_template.clone())
            };
            if let Some(changed) = held.and_then(|text| late_system_template(&text)) {
                late.chat_template = changed;
                notes.push(String::from(
                    "The chat template was changed to take system messages in the middle of a chat.",
                ));
            }
        }
        let settings = &late;
        let mut args = build_args(
            binary,
            model,
            settings,
            gpus,
            port,
            template,
            &mut notes,
        );
        args.extend(keeping.iter().cloned());

        // One log for this start of the server, under the logs of the program. The Logs tab of
        // the settings panel reads it, and the ten newest of them, so a start that went wrong
        // can still be read after the next one.
        let log_place = crate::logs::start(crate::logs::Kind::Server);
        let mut attempt = 0;
        // False once the server has said it does not know `-lzm`, as older builds do not.
        let mut knows_table = true;
        loop {
            attempt += 1;
            let log = open_log(log_place.as_deref());
            let mut command = Command::new(binary);
            command.args(&args).stdin(Stdio::null());
            crate::engines::with_own_libraries(&mut command, binary);
            if graphs_of_a_spread_model(gpus) {
                command.env("GGML_CUDA_DISABLE_GRAPHS", "1");
            }
            match log {
                Some(file) => {
                    // Both output pipes go to the same log file.
                    if let Ok(copy) = file.try_clone() {
                        command.stderr(Stdio::from(copy));
                    }
                    command.stdout(Stdio::from(file));
                }
                None => {
                    command.stdout(Stdio::null());
                    command.stderr(Stdio::null());
                }
            }
            let child = match hold.spawn(&mut command, Duration::ZERO) {
                Ok(child) => child,
                Err(e) => return Err(format!("Cannot start {}: {}", binary.display(), e)),
            };
            let mut server = Server {
                child: Some(child),
                url: format!("http://127.0.0.1:{}", port),
                ctx_total: settings.ctx_size as u64,
                model_id: model.id(),
                notes: notes.clone(),
                strata: false,
                autumn: false,
                splits_tools: true,
                evaluation: settings.evaluation,
                orchestra: settings.orchestra.clone(),
                video: false,
                live: false,
            };
            match server.wait_ready(log_place.as_deref(), cancel) {
                Ok(props) => {
                    if let Some(n) = props
                        .get("default_generation_settings")
                        .and_then(|d| d.get("n_ctx"))
                        .and_then(|v| v.as_u64())
                    {
                        if n > 0 {
                            server.ctx_total = n;
                        }
                    }
                    server.video = props["modalities"]["video"] == true;
                    return Ok(server);
                }
                Err(problem) => {
                    // A model whose chat template will not be cannot carry the tools of a chat,
                    // a thinking mode, or the keeping of the thinking. One retry without the
                    // template reports the user less and still works.
                    //
                    // With the switch of the default arguments off, the program never requested
                    // the template, so a start that left is not the error in it. The text of
                    // the user would go out again as they are now, and the second attempt would
                    // say the same twice.
                    // A build from before the table offload leaves at its argument, so it is
                    // started again without the one this program sends.
                    if knows_table
                        && problem.exited
                        && settings.send_default_args
                        && read_tail(log_place.as_deref(), usize::MAX).contains(NO_TABLE_ARGUMENT)
                    {
                        knows_table = false;
                        without_table_argument(&mut args);
                        notes.push(NO_TABLE_WORDS.to_string());
                        server.stop_now();
                        attempt -= 1;
                        continue;
                    }
                    if attempt == 1 && template && problem.exited && settings.send_default_args {
                        notes.push(NO_TEMPLATE_WORDS.to_string());
                        template = false;
                        args = build_args(
                            binary,
                            model,
                            settings,
                            gpus,
                            port,
                            template,
                            &mut notes,
                        );
                        // The retry is a whole new command line, so the directory of the kept
                        // conversations is named to it again.
                        if !knows_table {
                            without_table_argument(&mut args);
                        }
                        args.extend(keeping.iter().cloned());
                        server.stop_now();
                        continue;
                    }
                    server.stop_now();
                    let mut text = problem.text;
                    if !problem.output.is_empty() {
                        text.push('\n');
                        text.push_str(&problem.output);
                    }
                    return Err(text);
                }
            }
        }
    }

    fn stop_now(&mut self) {
        if let Some(process) = self.child.as_ref() {
            end_now(process);
        }
    }

    // Wait for the health endpoint. The load of a big model can take minutes. The log of this
    // start is read back when the wait fails, so the text the server gave are with the text of
    // the error. The flag an answer is stopped with is asked about once every round, so a stop
    // asked for while the model is being read in is answered in the fraction of a second, and
    // not when the reading ends - which, for a model of many parts, is not an hour the user
    // stopped has any wish to wait for.
    fn wait_ready(&mut self, log_place: Option<&Path>, cancel: Option<&AtomicBool>) -> Result<Value, Fail> {
        // How far the load is, read off the server while it is waited for.
        let _watch = LoadWatch::start(&self.url);
        let deadline = Instant::now() + Duration::from_secs(900);
        // The status of the last health call, for the error text. Every round of the loop sets
        // it before the text is created.
        let mut last_status: Option<u16>;
        loop {
            // The answer this load was begun for is over, so the load is over with it. Nothing
            // is read back of the log: the server left no fault of its own, it was stopped.
            if load_stopped(cancel) {
                return Err(Fail {
                    text: STOPPED_LOAD_WORDS.to_string(),
                    output: String::new(),
                    exited: false,
                });
            }
            // A child that left early never becomes ready.
            if self.child.as_ref().is_some_and(ended) {
                return Err(Fail {
                    text: "llama-server stopped before it was ready".to_string(),
                    output: read_tail(log_place, 1200),
                    exited: true,
                });
            }
            match get_json(&format!("{}/health", self.url)) {
                Ok(_) => {
                    // The model is loaded. Read the global properties.
                    let props = get_json(&format!("{}/props", self.url)).unwrap_or(json!({}));
                    return Ok(props);
                }
                Err(status) => {
                    last_status = Some(status);
                }
            }
            if Instant::now() > deadline {
                return Err(Fail {
                    text: format!(
                        "llama-server did not become ready in time (last status {})",
                        last_status.unwrap_or(0)
                    ),
                    output: read_tail(log_place, 1200),
                    exited: false,
                });
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

// How far the model being loaded is, in percent; `NO_PERCENT` while that is not known.
static LOAD_PERCENT: AtomicU8 = AtomicU8::new(NO_PERCENT);
const NO_PERCENT: u8 = u8::MAX;

pub fn load_percent() -> Option<u8> {
    Some(LOAD_PERCENT.load(Ordering::Relaxed)).filter(|&one| one <= 100)
}

// Reads the events a llama-server sends of its load, for as long as this is held. A server
// that sends none, as an older build does, leaves the percent unknown.
struct LoadWatch(std::sync::Arc<AtomicBool>);

impl LoadWatch {
    fn start(url: &str) -> LoadWatch {
        LOAD_PERCENT.store(NO_PERCENT, Ordering::Relaxed);
        let over = std::sync::Arc::new(AtomicBool::new(false));
        let (done, url) = (over.clone(), format!("{url}/models/sse"));
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_millis(500))
                .timeout_read(Duration::from_secs(60))
                .build();
            while !done.load(Ordering::Relaxed) {
                match agent.get(&url).call() {
                    Ok(response) => {
                        let lines = std::io::BufRead::lines(std::io::BufReader::new(response.into_reader()));
                        for line in lines.map_while(Result::ok) {
                            if done.load(Ordering::Relaxed) {
                                return;
                            }
                            if let Some(percent) = percent_of(&line) {
                                // A load never goes backwards, whatever a stage starts at.
                                let held = load_percent().unwrap_or(0);
                                LOAD_PERCENT.store(percent.max(held), Ordering::Relaxed);
                            }
                        }
                        return;
                    }
                    // The server has no such address: there is nothing to wait for.
                    Err(ureq::Error::Status(404, _)) => return,
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        });
        LoadWatch(over)
    }
}

impl Drop for LoadWatch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        LOAD_PERCENT.store(NO_PERCENT, Ordering::Relaxed);
    }
}

// The percent one line of those events speaks of. A load is in stages, such as the model and
// then the part of it that reads pictures: the first is the bulk of the file, so it is given
// most of the way.
fn percent_of(line: &str) -> Option<u8> {
    let event: Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    let progress = &event["data"]["progress"];
    let value = progress["value"].as_f64()?.clamp(0.0, 1.0);
    let stages = progress["stages"].as_array()?;
    let at = stages.iter().position(|one| *one == progress["current"])?;
    let share = match (stages.len(), at) {
        (1, _) => value,
        (_, 0) => value * 0.9,
        (many, at) => 0.9 + (at as f64 - 1.0 + value) * 0.1 / (many - 1) as f64,
    };
    Some((share * 100.0).floor().clamp(0.0, 100.0) as u8)
}

// The words the wait for a ready server gives back when the answer it was begun for was stopped
// while the model was still being read in. They say what was stopped and what stands where it
// was: the message of the user is still in the chat, the model is not loaded, and sending the
// message again begins the load again.
pub const STOPPED_LOAD_WORDS: &str =
    "The load of the model was stopped: you stopped the answer while it was being read in. Your message is still in the chat, and send it again to load the model.";

// Whether the answer this load was begun for is over. Where nothing may be stopped no flag is
// given, and a missing flag is an answer that is going on.
fn load_stopped(cancel: Option<&AtomicBool>) -> bool {
    cancel.map(|flag| flag.load(Ordering::Relaxed)).unwrap_or(false)
}

// Why the start failed.
struct Fail {
    text: String,
    output: String,
    exited: bool,
}

// Open the log file of this start. The file was created when the start was requested, and it is
// written from the front again when the server is started a second time in the same run of the
// program.
fn open_log(place: Option<&Path>) -> Option<fs::File> {
    let place = place?;
    fs::OpenOptions::new().write(true).truncate(true).open(place).ok()?;
    // Every line goes to the end the file has then: what a temporary chat wrote is cut out of it while
    // the server writes on (see `crate::temporary`).
    fs::OpenOptions::new().append(true).open(place).ok()
}

// Read the end of a text file, for an error message. No place at all, and no file at all, give
// back nothing.
fn read_tail(path: Option<&Path>, max_bytes: usize) -> String {
    let text = match path {
        Some(place) => fs::read_to_string(place).unwrap_or_default(),
        None => String::new(),
    };
    if text.len() <= max_bytes {
        return text;
    }
    let mut idx = text.len() - max_bytes;
    // Keep whole characters only.
    while idx < text.len() && !text.is_char_boundary(idx) {
        idx += 1;
    }
    text[idx..].to_string()
}

// A model spread over more than one card has its graphs made on each of them, and a graph of
// one card is not with the memory of another: such a server is set to make no graphs at all,
// which costs a little speed and saves the start.
pub fn graphs_of_a_spread_model(gpus: &[Gpu]) -> bool {
    gpus.iter().filter(|g| g.enabled && g.is_offload).count() > 1
}

// Build the command line for llama-server. The server takes many knobs, so the call is a flat
// list.
//
// `template` reports whether the chat template of the model is requested with `--jinja`. It is
// requested on every start, for the three items a chat may change between one answer and the
// next are all extracted from that template and are sent with the request instead of with the
// command line: the tools of the chat, the thinking mode, and the keeping of the thinking of
// the earlier turns. `thinking_kwargs` is the other half of that.
//
// With `send_default_args` off, only the three words of the connection go out: the model, the
// address and the port. Nothing else of this program is named to the server then, and
// the command line is those four words and the extra arguments of the user.
pub fn build_args(
    _binary: &Path,
    model: &ModelInfo,
    settings: &ModelSettings,
    gpus: &[Gpu],
    port: u16,
    template: bool,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--model".into(),
        model.path.display().to_string(),
        // The server must not answer on the network.
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
    ];

    // The switch of the default arguments. A server of another build, a fork that knows none of
    // the arguments llama.cpp answers to today, throws out the command line at the first word
    // it does not know and is removed before the program can speak to it. With the switch off,
    // all of the command line but the four words of the connection is then what the user wrote
    // in the field of the extra arguments, and that field is sent last: another model, another
    // port or another address named there is the last word, as it is for every argument of the
    // tab when the switch is on.
    if !settings.send_default_args {
        notes.push(String::from(
            "The default arguments are off, so the server is given only the model, the address and the port. Nothing of the Model tab is requested, and the conversations are not kept.",
        ));
        for part in util::split_args(&settings.extra_args) {
            args.push(part);
        }
        return args;
    }

    args.extend(vec![
        "--no-webui".into(),
        "--props".into(),
        "--slots".into(),
        // The log of the server is read in the Logs tab of the settings panel, so it holds
        // everything the server has to say: every level of the log, the time before every line,
        // and no colours, for a file holds no colours. These three is here and not in the
        // settings of one model, for a log that hides nothing is what an error is extracted
        // from.
        "-v".into(),
        "--log-timestamps".into(),
        "--log-colors".into(),
        "off".into(),
        "-c".into(),
        settings.ctx_size.to_string(),
        "-ctk".into(),
        KV_TYPES[clamp(settings.kv_index, KV_TYPES.len())].to_string(),
        "-ctv".into(),
        KV_TYPES[clamp(settings.kv_index, KV_TYPES.len())].to_string(),
        "-np".into(),
        settings.parallel.max(1).to_string(),
        "--batch-size".into(),
        settings.batch_size.max(1).to_string(),
        "--ubatch-size".into(),
        settings.ubatch_size.max(1).to_string(),
        "-lm".into(),
        load_mode_value(clamp(settings.load_index, LOAD_MODES.len())).to_string(),
        // Fast attention is on for every start, and has no setting of its own.
        "-fa".into(),
        "on".into(),
        // The n-gram or lookup table of a model that has one: read from the disk as needed,
        // unless the settings say otherwise.
        "-lzm".into(),
        crate::config::one_of(&settings.table_offload, crate::config::TABLE_OFFLOAD).into(),
    ]);

    // The selected split mode uses every enabled offload device. Layer is llama.cpp's default;
    // row and tensor select its other parallel split strategies.
    let offload: Vec<&Gpu> = gpus.iter().filter(|g| g.enabled && g.is_offload).collect();
    let any_offload = gpus.iter().any(|g| g.is_offload);
    if any_offload {
        if offload.is_empty() {
            args.push("--device".into());
            args.push("none".into());
            args.push("-ngl".into());
            args.push("0".into());
        } else {
            let names: Vec<String> = offload.iter().map(|g| g.device.clone()).collect();
            args.push("--device".into());
            args.push(names.join(","));
            args.push("--split-mode".into());
            args.push(settings.split_mode.argument().into());
            // All of the layers go to the cards, which is what putting a model on a card means.
            // llama.cpp reads any negative number as all of the layers, and -1 is its own way
            // of saying it; a great number of layers stated the same in the end, but read as a
            // count the model was over, and left the server nothing to say about the layers of
            // a model that would not fit.
            args.push("-ngl".into());
            args.push("-1".into());
        }
    }

    // A model spread over more than one card has its graphs made on each card, and a graph of
    // one card is not with the memory of another, which the server answers by failing to make
    // the graph at all. Such a server is set to make no graphs, which costs a little speed and
    // saves the start. There is no word for this on the command line, so it is carried in the
    // touch of the server instead. See `graphs_of_a_spread_model`.

    // The fit of the model into the cards is requested whenever the user holds any of a card
    // back, and needs no setting of its own. The server is informed the size of the context the
    // chat was given, and how much of every card is to remain over: the share the user set is
    // what the model may work in, and what is left of a card is the margin. A margin never
    // falls below the least a server needs to remain up in, which is what a slider at all of
    // the cards comes to -- for all of the cards would else request a margin of nothing at all.
    // The least a server may be left remaining over: below this there is no space for the
    // conversation, and a model loaded with such a margin would have nowhere to put it.
    const LEAST_FIT_TARGET: u64 = 256;
    let share = crate::config::sanitize_vram_budget(settings.vram_budget);
    let used_cards = offload.iter();
    let total: u64 = used_cards.clone().map(|g| g.memory_mb).sum();
    if total > 0 && share < 100.0 {
        args.push("--fit".into());
        args.push("on".into());
        args.push("--fit-ctx".into());
        args.push(settings.ctx_size.to_string());
        let margins: Vec<String> = used_cards
            .map(|g| {
                let left = g.memory_mb as f64 * (100.0 - share) / 100.0;
                let margin = (left.round() as u64).max(LEAST_FIT_TARGET);
                margin.min(g.memory_mb).to_string()
            })
            .collect();
        args.push("--fit-target".into());
        args.push(margins.join(","));
    }

    // Sampling of one answer. The values are sent on every start, so the defaults of this
    // program remain over the defaults of the server.
    args.push("--temp".into());
    args.push(settings.temperature.to_string());
    args.push("--top-p".into());
    args.push(settings.top_p.to_string());
    args.push("--top-k".into());
    args.push(settings.top_k.to_string());
    args.push("--min-p".into());
    args.push(settings.min_p.to_string());
    args.push("--repeat-penalty".into());
    args.push(settings.repeat_penalty.to_string());
    args.push("--presence-penalty".into());
    args.push(settings.presence_penalty.to_string());
    // -1 leaves the answer without a limit of tokens.
    args.push("--n-predict".into());
    args.push(settings.max_tokens.to_string());
    // -1 makes the server draw a new seed on every start.
    args.push("--seed".into());
    args.push(settings.seed.to_string());

    // The space for context checkpoints, and the ceiling of the conversation memory. 0
    // turns the checkpoints off, and for the ceiling 0 turns the cache off while -1 lifts the
    // limit.
    args.push("--ctx-checkpoints".into());
    args.push(settings.ctx_checkpoints.to_string());
    args.push("--cache-ram".into());
    args.push(settings.cache_ram.to_string());

    // Prompt caching. The server keeps the work of the prompt and reuses it on the next turn.
    // The flag is sent in one form or the other, so the switch of the window always reaches the
    // server.
    if settings.cache_prompt {
        args.push("--cache-prompt".into());
    } else {
        args.push("--no-cache-prompt".into());
    }

    // A conversation that overflows the space. By default the server shifts the old text
    // out and keeps going. With the switch on, the shift stays away, and the answer stops at
    // the edge of the space.
    if settings.no_context_shift {
        args.push("--no-context-shift".into());
    }

    // Vision projector.
    if settings.vision {
        match find_mmproj(&model.path) {
            Some(path) => {
                args.push("--mmproj".into());
                args.push(path.display().to_string());
            }
            None => notes.push(format!("{} {}", NO_PROJECTOR_WORDS, model.name)),
        }
        // The space one image may take. 0 keeps the value inside the model file, so the
        // flag stays away.
        if settings.image_min_tokens > 0 {
            args.push("--image-min-tokens".into());
            args.push(settings.image_min_tokens.to_string());
        }
        if settings.image_max_tokens > 0 {
            args.push("--image-max-tokens".into());
            args.push(settings.image_max_tokens.to_string());
        }
        // The projector works on the card, by default. With the switch on, it works on the CPU,
        // and the card stays free for the model.
        if settings.mmproj_cpu {
            args.push("--no-mmproj-offload".into());
        }
    }

    // Reasoning budget.
    if settings.reasoning_budget != -1 {
        args.push("--reasoning-budget".into());
        args.push(settings.reasoning_budget.to_string());
    }
    if !settings.reasoning_message.trim().is_empty() {
        args.push("--reasoning-budget-message".into());
        args.push(settings.reasoning_message.clone());
    }

    // Thinking is on no flag of the server. The mode of the current chat, and the choice of
    // keeping the thinking of the earlier turns, are text for the chat template and are sent
    // with every ask -- see `thinking_kwargs` -- so a badge moved between two answers neither
    // changes this command line nor sends the model away with it. The reasoning budget of the
    // Model tab is a setting of the server and stays here.

    // Speculative decoding.
    let spec = spec_value(settings.spec_index);
    if spec != "none" {
        args.push("--spec-type".into());
        args.push(spec.to_string());
        args.push("--spec-draft-n-max".into());
        args.push(settings.draft_tokens.max(1).to_string());
        // The three numbers ngram-mod is given, and only for a choice that requests ngram-mod.
        // 0 keeps the number the server is on, so a set of settings written before these fields
        // existed requests nothing and guesses as it did.
        if spec_has_ngram_mod(settings.spec_index) {
            if settings.ngram_match > 0 {
                args.push("--spec-ngram-mod-n-match".into());
                args.push(settings.ngram_match.to_string());
            }
            if settings.ngram_max > 0 {
                args.push("--spec-ngram-mod-n-max".into());
                args.push(settings.ngram_max.to_string());
            }
            if settings.ngram_min > 0 {
                args.push("--spec-ngram-mod-n-min".into());
                args.push(settings.ngram_min.to_string());
            }
        }
        // The file the guesses come from. For MTP it is the header of the model itself: when
        // the user names no file, the header is searched for beside the model, as the projector
        // of a model that can look at images is.
        let mut draft = settings.draft_model.trim().to_string();
        if draft.is_empty() && spec_has_mtp(settings.spec_index) {
            if let Some(head) = find_mtp(&model.path) {
                notes.push(format!(
                    "The MTP header of the model is read from {}.",
                    head.file_name()
                        .map(|one| one.to_string_lossy().to_string())
                        .unwrap_or_else(|| head.display().to_string())
                ));
                draft = head.display().to_string();
            }
        }
        if !draft.is_empty() {
            args.push("--spec-draft-model".into());
            args.push(draft);
        }
    }

    // The chat template of the model, requested with `--jinja`. The tools of a chat, the
    // thinking mode and the keeping of the thinking are all extracted from that template, so
    // the flag is requested on every start and is no longer over by itself for each of the two
    // asks that used to push it.
    if template {
        args.push("--jinja".into());
    }

    // A custom chat template replaces the one embedded in the model.
    let custom = settings.chat_template.trim().to_string();
    if !custom.is_empty() {
        args.push("--chat-template".into());
        args.push(custom);
    }

    // Free form arguments of the user come last, so they win.
    for part in util::split_args(&settings.extra_args) {
        args.push(part);
    }
    args
}

// A chat template that raises an error over a message of the system after the first, or that
// leaves such a message out, changed to write it where it stands. Nothing for a template that
// needs no change, or whose form is not one this knows.
pub(crate) fn late_system_template(template: &str) -> Option<String> {
    // Qwen3.5 and Qwen3.8 refuse one; the message's words are in `content` there.
    const RAISE: &str = "{{- raise_exception('System message must be at the beginning.') }}";
    const WRITE: &str = "{{- '<|im_start|>system\\n' + content + '<|im_end|>\\n' }}";
    // Qwen3.6 writes its opening system messages apart, and passes over every system message in
    // the loop of the conversation, so each one after the opening is written ahead of that test.
    const SKIP: &str = "{%- if loop.index0 >= num_sys and message.role != \"system\" and message.role != \"developer\" %}";
    const KEEP: &str = "{%- if loop.index0 >= num_sys and (message.role == \"system\" or message.role == \"developer\") %}{{- '<|im_start|>system\\n' + render_content(message.content, false, true)|trim + '<|im_end|>\\n' }}{%- endif %}";
    if !template.contains("<|im_start|>") {
        return None;
    }
    if template.contains(RAISE) {
        Some(template.replace(RAISE, WRITE))
    } else if template.contains(SKIP) && !template.contains(KEEP) {
        Some(template.replace(SKIP, &format!("{KEEP}\n    {SKIP}")))
    } else {
        None
    }
}

// What one ask reports the chat template about thinking, as the json of `chat_template_kwargs`.
// Nothing of the thinking is on the command line of the server, so a badge moved between two
// answers costs no load of a model: the word for it is sent with the request instead.
//
// The server reads this text over the ones it was started with, so a keyword named here holds
// for this ask and for this ask only. A mode this program does not know -- the word `auto` of a
// chat kept from an older version, for example -- sends nothing, which leaves the model to its
// own ways.
//
// `enable_thinking` and `reasoning_effort` are the two words llama.cpp has for a long time.
// `preserve_reasoning` is the word of a newer one: the server takes it from the same place as
// the flag `--reasoning-preserve` of the command line, and puts the four words behind it the
// same way. Those four are named here as well, for a server old enough to know only the text of
// the template itself then reads the same choice, and a template that names none of them takes
// no heed of any.
pub fn thinking_kwargs(mode: &str, preserve: Option<bool>) -> Value {
    let mut made: serde_json::Map<String, Value> = serde_json::Map::new();
    match mode {
        "off" => {
            made.insert(String::from("enable_thinking"), json!(false));
        }
        "on" => {
            made.insert(String::from("enable_thinking"), json!(true));
        }
        "low" | "medium" | "high" | "xhigh" => {
            made.insert(String::from("enable_thinking"), json!(true));
            made.insert(String::from("reasoning_effort"), json!(mode));
        }
        _ => {}
    }
    if let Some(kept) = preserve {
        made.insert(String::from("preserve_reasoning"), json!(kept));
        made.insert(String::from("preserve_thinking"), json!(kept));
        made.insert(String::from("clear_thinking"), json!(!kept));
        made.insert(String::from("truncate_history_thinking"), json!(!kept));
        made.insert(String::from("drop_thinking"), json!(!kept));
    }
    if made.is_empty() {
        return Value::Null;
    }
    Value::Object(made)
}

// The arguments that hand the server the folder it writes the conversations it has worked
// through into, and reads them back from. The folder must remain already: the server throws out
// an argument that names no folder of the disk, which is why `Server::start` makes the folder
// before the arguments are put together.
//
// A server started without these arguments knows nothing of the keeping. It answers a call of
// `slot_state` with text saying that it does not support the action, and the caller takes that
// as a conversation that was not kept.
pub fn slot_save_flags(dir: &Path) -> Vec<String> {
    vec![
        "--slot-save-path".into(),
        dir.display().to_string(),
    ]
}

fn clamp(index: usize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    index.min(len - 1)
}

// Tell the server what to do with the conversation that one of its slots has worked its way
// through. `action` is "save", which copies the worked-through state of the slot into a file of
// the folder from `--slot-save-path`, or "restore", which lays the state from such a file in
// the slot again, so that the next ask of that slot is read on from where the conversation left
// off instead of from its first word.
//
// Nothing here compresses or lays out that file: the conversation is gigabytes, and it is in
// its compressed form except for the moment the server is writing it or reading it.
// `write_talk` and `read_talk` in the engine are the two places that request the file, and they
// do the shortening round this call.
//
// The name of the file goes in the body of the call, and the server searches for it in that
// folder and nowhere else: a name with a folder marker in it, or with a point of the disk, is
// thrown out by the server. `context_name` in the engine makes names that always pass.
//
// The number given back is the bigness of the file in bytes. Both calls answer with an error
// when there is nothing to be done: a slot with no conversation worked through in it, a file
// that is not there, or a file that does not fit the space of the slot. None of those is a
// hurt -- the conversation is then simply read through again, which is what would have happened
// without any keeping -- so the engine takes an error quietly and reports nothing of it.
pub fn slot_state(
    base_url: &str,
    action: &str,
    slot: usize,
    filename: &str,
) -> Result<u64, String> {
    let url = format!("{}/slots/{}?action={}", base_url, slot, action);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        // A whole conversation is copied to, or off, the disk. A long conversation on a slow
        // disk takes longer than the small calls of the endpoints, so the wait here is a long
        // one. Nothing else is asked of the server meanwhile.
        .timeout_read(Duration::from_secs(600))
        .build();
    let body = json!({ "filename": filename });
    match agent.post(&url).send_json(&body) {
        Ok(response) => {
            let mut text = String::new();
            let _ = response.into_reader().read_to_string(&mut text);
            let told = serde_json::from_str::<Value>(&text).map_err(|_| {
                format!(
                    "The server answered the {} of a conversation with text that could not be reads",
                    action
                )
            })?;
            Ok(told
                .get("n_bytes")
                .and_then(Value::as_u64)
                .unwrap_or(0))
        }
        Err(ureq::Error::Status(code, response)) => {
            let mut text = String::new();
            let _ = response.into_reader().read_to_string(&mut text);
            Err(server_message(code, &text))
        }
        Err(other) => Err(format!("Cannot reach the model: {}", other)),
    }
}

// Ask one endpoint on the loopback address. The error carries the status code.
pub fn get_json(url: &str) -> Result<Value, u16> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(10))
        .build();
    match agent.get(url).call() {
        Ok(response) => {
            let mut text = String::new();
            let _ = response.into_reader().read_to_string(&mut text);
            serde_json::from_str(&text).map_err(|_| 0)
        }
        Err(ureq::Error::Status(code, _)) => Err(code),
        Err(_) => Err(0),
    }
}

// Whether one slot of the server is at work on a request right now. The endpoint of the slots is
// there only for a server started with `--slots`, which is how the program starts its own, and
// nothing is given back for a server that has it not - a server of the user's own, reached over
// the network. The caller takes nothing given back as a slot it may send to: the wait for an
// answer is then all the guard there is.
pub fn slot_working(base_url: &str, slot: usize) -> Option<bool> {
    let told = get_json(&format!("{}/slots", base_url)).ok()?;
    let at_work = |one: &Value| -> Option<bool> {
        one.get("id")
            .and_then(|id| id.as_i64())
            .filter(|id| *id as usize == slot)
            .and_then(|_| one.get("is_processing"))
            .and_then(Value::as_bool)
    };
    match told {
        Value::Array(items) => items.iter().find_map(at_work),
        // A server that answers the endpoint with one object answers the slot named in it.
        one => at_work(&one).or_else(|| {
            one.get("slots")
                .and_then(Value::as_array)
                .and_then(|items| items.iter().find_map(at_work))
        }),
    }
}

// Drain the token listing while writing the input. Large inputs and vocabularies cannot
// deadlock on the pipes or hold the turn indefinitely.
pub fn token_count(llama_dir: &str, model: &str, text: &str, cancel: &AtomicBool) -> Option<u64> {
    let tool = crate::config::tokenize_in(Path::new(llama_dir))?;
    let mut command = Command::new(&tool);
    crate::engines::with_own_libraries(&mut command, &tool);
    let mut child = command
        .arg("--model")
        .arg(model)
        .arg("--stdin")
        .arg("--no-escape")
        .arg("--show-count")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let output = child.stdout.take()?;
    std::thread::scope(|threads| {
        let written = threads.spawn(move || input.write_all(text.as_bytes()));
        let counted = threads.spawn(move || {
            let mut reader = BufReader::new(output);
            let mut line = Vec::new();
            let mut count = None;
            while reader.read_until(b'\n', &mut line).ok()? != 0 {
                if let Some(number) = std::str::from_utf8(&line)
                    .ok()
                    .and_then(|line| line.trim().strip_prefix("Total number of tokens: "))
                {
                    count = number.parse().ok();
                }
                line.clear();
            }
            count
        });
        let until = Instant::now() + Duration::from_secs(15);
        let success = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if !cancel.load(Ordering::Relaxed) && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };
        let wrote = written.join().ok()?.is_ok();
        let count = counted.join().ok()?;
        if success && wrote {
            count
        } else {
            None
        }
    })
}

// Use the running model's template and vocabulary to check the actual request. Neither
// endpoint runs generation.
pub fn prompt_token_count(base_url: &str, body: &Value) -> Option<u64> {
    prompt_count(base_url, body).map(|(tokens, _)| tokens)
}

// The same count, and whether the pictures of the request are in it at the size the model reads
// them. Where they are not, the caller has to account for them.
pub fn prompt_count(base_url: &str, body: &Value) -> Option<(u64, bool)> {
    // A long conversation takes a while to write out and count; giving up early would leave
    // only a guess, which reads text dense in numbers far too small.
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .build();
    // Strata counts a request whole, with the template, the tools and the thinking settings the request names: the body goes to it
    // as it is, and the model does not run.
    if let Ok(answer) = agent
        .post(&format!("{base_url}/v1/chat/completions/count_tokens"))
        .send_json(body.clone())
    {
        if let Ok(counted) = answer.into_json::<Value>() {
            if let Some(number) = counted["input_tokens"].as_u64() {
                return Some((number, counted["pictures_counted"].as_bool().unwrap_or(false)));
            }
        }
    }
    // llama.cpp counts a request whole as well, pictures and all.
    if let Ok(answer) = agent
        .post(&format!("{base_url}/v1/chat/completions/input_tokens"))
        .send_json(body.clone())
    {
        if let Some(number) = answer.into_json::<Value>().ok().and_then(|counted| counted["input_tokens"].as_u64()) {
            return Some((number, true));
        }
    }
    let render: Value = match agent
        .post(&format!("{base_url}/apply-template"))
        .send_json(body.clone())
    {
        Ok(answer) => answer.into_json().ok()?,
        // Strata has no such two calls and counts a request whole.
        Err(ureq::Error::Status(404, _)) => {
            let counted: Value = agent
                .post(&format!("{base_url}/v1/messages/count_tokens"))
                .send_json(counting_request(body))
                .ok()?
                .into_json()
                .ok()?;
            return Some((counted["input_tokens"].as_u64()?, false));
        }
        Err(_) => return None,
    };
    let prompt = render["prompt"].as_str()?;
    let counted: Value = agent
        .post(&format!("{base_url}/tokenize"))
        .send_json(json!({ "content": prompt, "add_special": true }))
        .ok()?
        .into_json()
        .ok()?;
    counted["tokens"].as_array().map(|tokens| (tokens.len() as u64, false))
}

// How many tokens a text is to the model the running server holds, by its own vocabulary.
// Nothing when the server cannot say.
pub fn text_token_count(base_url: &str, text: &str) -> Option<u64> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    match agent
        .post(&format!("{base_url}/tokenize"))
        .send_json(json!({ "content": text, "add_special": false }))
    {
        Ok(answer) => {
            let counted: Value = answer.into_json().ok()?;
            counted["tokens"].as_array().map(|tokens| tokens.len() as u64)
        }
        // Strata counts only whole requests: a message of the text alone, less what the
        // wrapping of a message costs, which a message of one letter shows.
        Err(ureq::Error::Status(404, _)) => {
            let count = |words: &str| -> Option<u64> {
                let counted: Value = agent
                    .post(&format!("{base_url}/v1/messages/count_tokens"))
                    .send_json(json!({ "model": "local", "messages": [{ "role": "user", "content": words }] }))
                    .ok()?
                    .into_json()
                    .ok()?;
                counted["input_tokens"].as_u64()
            };
            Some(count(text)?.saturating_sub(count("x")?.saturating_sub(1)))
        }
        Err(_) => None,
    }
}

// How many tokens each of several texts is, in one request where the server answers many at once (`contents`, which Strata
// takes) and one by one where it does not (llama-server). Nothing when any of them cannot be counted.
pub fn token_counts(base_url: &str, texts: &[String]) -> Option<Vec<u64>> {
    if texts.is_empty() {
        return Some(Vec::new());
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(120)).build();
    if let Ok(answer) = agent
        .post(&format!("{base_url}/tokenize"))
        .send_json(json!({ "contents": texts, "add_special": false }))
    {
        let counted: Value = answer.into_json().ok()?;
        if let Some(list) = counted["counts"].as_array() {
            let numbers: Vec<u64> = list.iter().filter_map(Value::as_u64).collect();
            if numbers.len() == texts.len() {
                return Some(numbers);
            }
        }
    }
    texts.iter().map(|text| text_token_count(base_url, text)).collect()
}

// The words of one message, whether they are one string or parts.
fn words_of(content: &Value) -> String {
    match content {
        Value::String(words) => words.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

// A chat request written the way the counting call of Strata reads one: the system words apart,
// the calls of tools as parts of the answers and their results as parts of the user's turn.
// Pictures are left out, for the caller counts those.
pub fn counting_request(body: &Value) -> Value {
    let mut system = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for message in body["messages"].as_array().into_iter().flatten() {
        let words = words_of(&message["content"]);
        let (role, mut parts) = match message["role"].as_str().unwrap_or("") {
            "system" | "developer" => {
                system.push(words);
                continue;
            }
            "tool" => (
                "user",
                vec![json!({
                    "type": "tool_result",
                    "tool_use_id": message["tool_call_id"].as_str().unwrap_or("call"),
                    "content": words,
                })],
            ),
            "assistant" => {
                let mut parts = Vec::new();
                // The thinking that goes back to the model takes its room like any text.
                if let Some(thought) = message["reasoning_content"].as_str().filter(|one| !one.is_empty()) {
                    parts.push(json!({ "type": "thinking", "thinking": thought }));
                }
                if !words.is_empty() {
                    parts.push(json!({ "type": "text", "text": words }));
                }
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    let arguments = call["function"]["arguments"].as_str().unwrap_or("");
                    parts.push(json!({
                        "type": "tool_use",
                        "id": call["id"].as_str().unwrap_or("call"),
                        "name": call["function"]["name"].as_str().unwrap_or("tool"),
                        "input": serde_json::from_str::<Value>(arguments)
                            .ok()
                            .filter(Value::is_object)
                            .unwrap_or_else(|| json!({ "arguments": arguments })),
                    }));
                }
                ("assistant", parts)
            }
            _ => ("user", vec![json!({ "type": "text", "text": words })]),
        };
        // The results of several calls of one answer are one turn.
        if let Some(last) = messages.last_mut().filter(|last| last["role"] == role) {
            if let Some(held) = last["content"].as_array_mut() {
                held.append(&mut parts);
                continue;
            }
        }
        messages.push(json!({ "role": role, "content": parts }));
    }
    let mut request = json!({ "model": "local", "messages": messages });
    if !system.is_empty() {
        request["system"] = json!(system.join("\n\n"));
    }
    // The counting call knows nothing of a second list of tools, so it is given the one that is
    // written into the prompt.
    let mut kwargs = body.get("chat_template_kwargs").cloned();
    let shown = kwargs
        .as_mut()
        .and_then(Value::as_object_mut)
        .and_then(|held| held.remove("tools"));
    let tools: Vec<Value> = shown
        .as_ref()
        .unwrap_or(&body["tools"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| {
            let function = tool.get("function")?;
            Some(json!({
                "name": function["name"].as_str()?,
                "description": function["description"].as_str().unwrap_or(""),
                "input_schema": function.get("parameters").cloned().unwrap_or_else(|| json!({ "type": "object" })),
            }))
        })
        .collect();
    if !tools.is_empty() {
        request["tools"] = json!(tools);
    }
    if let Some(kwargs) = kwargs {
        request["chat_template_kwargs"] = kwargs;
    }
    request
}

// One tool call the model requested.
#[derive(Clone, Debug, Default)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

// How far the server is with the text it was sent. The server sends these numbers while it
// works the prompt through, before it has a word to give back. `total` counts every token of
// the prompt, and `cache` the tokens the server kept from an earlier turn and does not work
// through again.
#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    pub total: u64,
    pub cache: u64,
    pub processed: u64,
    pub time_ms: u64,
    // The images of the prompt, from a server that speaks of them (Autumn Engine): how many
    // there are, the one that is being read (from 1; 0 while the text is), and how far that one
    // is, between 0.0 and 1.0.
    pub images: u64,
    pub image: u64,
    pub image_part: f64,
}

impl Progress {
    // How fast the text that was sent is being worked through, in tokens of the conversation to
    // the second. The server gives the tokens it has done with and the clock it took to do
    // them, so the speed is read from those two. The tokens kept from before are left out, for
    // they cost no work. A piece that names no time gives zero, and the window counts the
    // clocks itself.
    pub fn per_second(&self) -> f64 {
        if self.time_ms == 0 {
            return 0.0;
        }
        let cache = self.cache.min(self.processed);
        let done = self.processed.saturating_sub(cache);
        if done == 0 {
            return 0.0;
        }
        done as f64 / (self.time_ms as f64 / 1000.0)
    }

    // The part of the work that is done, between 0.0 and 1.0. The tokens the server kept from
    // before are left out of both sides, for they cost nothing and would make the work look
    // finished before it began.
    // While an image is read, the part is of that image: the text waits for it.
    pub fn part(&self) -> f64 {
        if self.image > 0 {
            return self.image_part.clamp(0.0, 1.0);
        }
        if self.total == 0 {
            return 0.0;
        }
        let cache = self.cache.min(self.total);
        let room = self.total - cache;
        if room == 0 {
            // Every token was kept from before, so there is nothing to do.
            return 1.0;
        }
        let done = self.processed.min(self.total).saturating_sub(cache);
        (done as f64 / room as f64).clamp(0.0, 1.0)
    }
}

// How full the size of the context is so far, as the server reports it. The server is asked to
// give these numbers on every piece of the answer, and not only at the end of it, so the
// context meter can move while the model writes. `prompt` counts the text of the conversation
// the server has worked through, `cache` the text it kept from an earlier turn, and `written`
// the text the model has given back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    pub prompt: u64,
    pub cache: u64,
    pub written: u64,
    // The two speeds the server measures, given on the same piece of the answer as the counts
    // above. `prompt_per_second` is how fast the text that was sent is worked through, and
    // `decode_per_second` how fast the model is writing. A server that shows nothing of speed
    // leaves both at zero, and the window then counts the clocks itself.
    pub prompt_per_second: f64,
    pub decode_per_second: f64,
}

impl Context {
    // The text the conversation takes up: every word that was sent, whether the server worked
    // it through anew or kept it from before, and every word the model has written. The two
    // sides of the text sent are not together, so all three numbers are wanted.
    pub fn used(&self) -> u64 {
        self.prompt + self.cache + self.written
    }

    // The text the server was sent, and none of the text it has written back: the text it
    // worked through and the text it kept from an earlier turn. This is the space the
    // conversation took when the request was sent. The text sent are in the conversation
    // whichever way the request ends, and it is the one number of it the server speaks that is
    // still true of the conversation when an answer was stopped before its end.
    pub fn sent(&self) -> u64 {
        self.prompt + self.cache
    }
}

// What one streamed answer gave.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub text: String,
    // The model's reasoning, streamed separately from the answer.
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    // The last word the server stated about the prompt it was working through.
    pub progress: Progress,
    // The last word the server stated about the size of the context. A part of no text reports
    // nothing of the conversation and is passed over in silence, as `on_context` is, so this is
    // at zero for a request that never stated anything of the space. `Answer::sent`,
    // extracted from it, is the number the context meter keeps when a request speaks no number
    // of the conversation at its end.
    pub context: Context,
    // The user stopped the answer.
    pub stopped: bool,
    // The program stopped the answer itself, because the conversation came to the space it
    // was given. The text of the answer, and of a tool call that was being written, are kept up
    // to the moment of the cut: the model is still holding its pen in the middle of a word, and
    // what it had written so far is all the program has of the thought.
    pub interrupted: bool,
    // A transport problem, or the message from the server.
    pub error: Option<String>,
}

impl Answer {
    // The size of the text the server was sent on this ask, as the server spoke it. It speaks
    // the same space in two places: on every piece of the answer, in the timings of the
    // conversation, and on the progress of the text being worked through, as all of the prompt.
    // Either can be all there is, for the progress of the prompt is spoken before the first
    // word of the conversation is counted, and the timings go on saying the space while the
    // model writes and stop with the answer. The larger of the two is the space, since the
    // two count the selfsame text.
    //
    // This is what the context meter is on when a request speaks no number at its end: see
    // `meter_after` in the engine.
    pub fn sent(&self) -> u64 {
        self.context.sent().max(self.progress.total)
    }
}

// How long one ask of the server is waited out. The wait is of the silence and not of the work:
// it is the time the server may go without saying a word of anything, measured between one piece
// of the stream and the next, so a long conversation being worked through is never cut off in
// the middle of it. It is never without an end: an ask the server takes and never answers has to
// come back with a word about itself, because the chat it belongs to remains held while the ask
// is out. A request the server holds back because it is still at work in the slot named is the
// silence this waits out; see `wait_for_slot` in the engine, which waits for the slot before the
// ask goes out at all.
pub const ASK_WAIT: Duration = Duration::from_secs(1800);

// Send one chat request and stream the answer. on_text gets every piece of new text as it
// arrives, so the window can show it. on_progress gets the state of the prompt work, as the
// server reports it while the prompt goes through. on_context gets how full the size of the
// context is, as the server reports it on every piece of the answer. on_tool gets the calls of
// the model as they are written, so the user can see the text of a command as the model puts
// them down. The stream has a pointer for everything the window shows at once, so the call is a
// flat list of them.
//
// Two pointers stop the stream. `cancel` is the user's, and `interrupt` is the program's own:
// it is put up when the conversation has come to the space the program meant to keep, and
// the stream is cut off at the next piece of the answer. The one cannot wait for the other, for
// a model writing a tool call bigger than the space it has writes until the space is
// removed, and the space being removed is what the program was trying to avoid. Nothing of
// what came before the cut is lost: the text of the answer and the text of the unfinished call
// is in the answer that is given back, with `interrupted` stated of them.
#[allow(clippy::too_many_arguments)]
pub fn stream_chat(
    base_url: &str,
    body: &Value,
    cancel: &AtomicBool,
    interrupt: &AtomicBool,
    on_text: &mut dyn FnMut(&str),
    on_reasoning: &mut dyn FnMut(&str),
    on_progress: &mut dyn FnMut(Progress),
    on_context: &mut dyn FnMut(Context),
    on_tool: &mut dyn FnMut(&[ToolCall]),
) -> Answer {
    stream_chat_wait(
        base_url,
        body,
        cancel,
        interrupt,
        ASK_WAIT,
        on_text,
        on_reasoning,
        on_progress,
        on_context,
        on_tool,
    )
}

// The same ask with the wait of the server named. The making of the space for a handoff summary
// asks with this: an ask that the server never takes up is ended at the wait, reported on the
// line, and the summarisation goes on without it. See `ask_fold_part` and `ask_summary` in the
// engine.
#[allow(clippy::too_many_arguments)]
pub fn stream_chat_within(
    base_url: &str,
    body: &Value,
    cancel: &AtomicBool,
    interrupt: &AtomicBool,
    wait: Duration,
    on_text: &mut dyn FnMut(&str),
    on_reasoning: &mut dyn FnMut(&str),
    on_progress: &mut dyn FnMut(Progress),
    on_context: &mut dyn FnMut(Context),
    on_tool: &mut dyn FnMut(&[ToolCall]),
) -> Answer {
    stream_chat_wait(
        base_url,
        body,
        cancel,
        interrupt,
        wait,
        on_text,
        on_reasoning,
        on_progress,
        on_context,
        on_tool,
    )
}

// Whether the words of a failed ask say that the server was waited out, rather than that the
// stream was broken. The two are told apart because one of them is the server being slow and
// the other is the connection going.
fn waited_for(problem: &str, wait: Duration) -> bool {
    let said = problem.to_lowercase();
    wait.as_secs() > 0
        && (said.contains("timed out") || said.contains("timeout") || said.contains("would block"))
}

// The ask of the server, with the wait for the answer named. `stream_chat` is the ask of an
// answer and `stream_chat_within` the ask of the space being made; both come here.
#[allow(clippy::too_many_arguments)]
fn stream_chat_wait(
    base_url: &str,
    body: &Value,
    cancel: &AtomicBool,
    interrupt: &AtomicBool,
    wait: Duration,
    on_text: &mut dyn FnMut(&str),
    on_reasoning: &mut dyn FnMut(&str),
    on_progress: &mut dyn FnMut(Progress),
    on_context: &mut dyn FnMut(Context),
    on_tool: &mut dyn FnMut(&[ToolCall]),
) -> Answer {
    let mut answer = Answer::default();
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        // A long prompt can keep the server busy for many minutes.
        .timeout_read(wait)
        .build();
    let url = format!("{}/v1/chat/completions", base_url);
    let response = match agent.post(&url).send_json(request_for(base_url, body).as_ref()) {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) => {
            let mut text = String::new();
            let _ = response.into_reader().read_to_string(&mut text);
            answer.error = Some(server_message(code, &text));
            return answer;
        }
        Err(other) => {
            let said = format!("{}", other);
            // An answer that was stopped, whose server ended before it said a word, is a stopped one.
            answer.stopped = cancel.load(Ordering::Relaxed);
            answer.error = (!answer.stopped).then(|| if waited_for(&said, wait) {
                waited_words(wait)
            } else {
                format!("Cannot reach the model: {}", other)
            });
            return answer;
        }
    };

    let mut stream = response.into_reader();
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    // The parts of one read are worked through one after another, and the size of the context
    // may come to an end under any one of them. So the program's hand is checked after every
    // piece, and not only after every read: a whole tool call can arrive one read, and the call
    // has to be cut off at the part the context window filled under, which is the part the
    // conversation was spoken of in.
    'answer: loop {
        if cancel.load(Ordering::Relaxed) {
            answer.stopped = true;
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                answer.stopped = cancel.load(Ordering::Relaxed);
                break;
            }
            Ok(n) => {
                pending.extend_from_slice(&chunk[..n]);
                while let Some(position) = pending.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = pending.drain(..=position).collect();
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end_matches(['\r', '\n']);
                    if let Some(payload) = text.strip_prefix("data:") {
                        if !apply_event(
                            payload.trim(),
                            &mut answer,
                            on_text,
                            on_reasoning,
                            on_progress,
                            on_context,
                            on_tool,
                        ) {
                            // The stream informed us it is finished.
                            pending.clear();
                            break;
                        }
                        // The context window filled under this piece. The text of it is already
                        // in the answer, and the rest of the stream goes with the connection. A
                        // piece that brought the word the model ends an answer with is not cut
                        // at all: the answer came to its end of itself, and the last item a
                        // stream speaks is often the number that moves the meter, which would
                        // else be read as a call broken in the middle.
                        if answer.finish.is_empty() && interrupt.load(Ordering::Relaxed) {
                            answer.interrupted = true;
                            break 'answer;
                        }
                    }
                }
            }
            Err(e) => {
                // A server that ended under a stopped answer broke nothing off.
                answer.stopped = cancel.load(Ordering::Relaxed);
                if !answer.stopped {
                    let said = format!("{}", e);
                    answer.error = Some(if waited_for(&said, wait) {
                        waited_words(wait)
                    } else {
                        format!("The stream stopped: {}", e)
                    });
                }
                break;
            }
        }
    }
    answer
}

// What the line says when the server was waited out. The wait is named, so a user knows whether
// the server was slow and the conversation big, or the server was gone.
fn waited_words(wait: Duration) -> String {
    let secs = wait.as_secs();
    let said = if secs >= 60 && secs.is_multiple_of(60) {
        format!("{} minutes", secs / 60)
    } else if secs >= 60 {
        format!("{:.1} minutes", secs as f64 / 60.0)
    } else {
        format!("{} seconds", secs)
    };
    format!(
        "The server was sent the request and answered nothing within {} of being asked. \
         It is at work on another request of the same slot, or it is not answering",
        said
    )
}

// The text of an item the server stated. Text remains as one string, or as a list of parts, of
// which the text of a part ride under `text` and an image of one under `image_url`: a list of
// images alone reports nothing at all, and is reported so. Nothing is given when the item is
// neither of those forms, so a silence is informed from a saying by the caller.
fn said_words(said: &Value) -> Option<String> {
    match said {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let mut made = String::new();
            for part in parts {
                if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                    made.push_str(text);
                }
            }
            Some(made)
        }
        _ => None,
    }
}

// Read one SSE payload. False means the stream is over.
fn apply_event(
    payload: &str,
    answer: &mut Answer,
    on_text: &mut dyn FnMut(&str),
    on_reasoning: &mut dyn FnMut(&str),
    on_progress: &mut dyn FnMut(Progress),
    on_context: &mut dyn FnMut(Context),
    on_tool: &mut dyn FnMut(&[ToolCall]),
) -> bool {
    if payload == "[DONE]" {
        return false;
    }
    if payload.is_empty() {
        return true;
    }
    let value: Value = match serde_json::from_str(payload) {
        Ok(value) => value,
        Err(_) => return true,
    };
    // A request that fails after its stream began (an image that cannot be read, behind the
    // progress of the prompt) says so in the stream.
    if value.get("error").is_some_and(|e| !e.is_null()) && value.get("choices").is_none() {
        let code = value["error"].get("code").and_then(|v| v.as_u64()).unwrap_or(500) as u16;
        answer.error = Some(server_message(code, payload));
        return true;
    }
    if let Some(usage) = value.get("usage") {
        answer.prompt_tokens = usage
            .get("prompt_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(answer.prompt_tokens);
        answer.completion_tokens = usage
            .get("completion_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(answer.completion_tokens);
    }
    // The server is requested the state of the prompt work (return_progress). Every number of
    // it is given again in one go, so the last one seen is the one that remains.
    if let Some(made) = value.get("prompt_progress") {
        let number = |name: &str| made.get(name).and_then(|v| v.as_u64()).unwrap_or(0);
        answer.progress = Progress {
            total: number("total"),
            cache: number("cache"),
            processed: number("processed"),
            time_ms: number("time_ms"),
            images: number("images"),
            image: number("image"),
            image_part: made.get("image_part").and_then(|v| v.as_f64()).unwrap_or(0.0),
        };
        on_progress(answer.progress);
    }
    // The size of the context, as the server reports it on this piece. The server is requested
    // the numbers of every piece (timings_per_token), so the context meter moves during the
    // answer. A part of no text at all reports nothing of the conversation, so it is passed
    // over in silence.
    if let Some(made) = value.get("timings") {
        let number = |name: &str| made.get(name).and_then(|v| v.as_u64()).unwrap_or(0);
        let speed = |name: &str| made.get(name).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let told = Context {
            prompt: number("prompt_n"),
            cache: number("cache_n"),
            written: number("predicted_n"),
            prompt_per_second: speed("prompt_per_second"),
            // The speed of now where the server tells it (Autumn Engine), so that the number
            // moves with the writing; the others give the average since the first word. The last
            // piece holds the average alone.
            decode_per_second: match speed("recent_per_second") {
                now if now > 0.0 => now,
                _ => speed("predicted_per_second"),
            },
        };
        if told.used() > 0 {
            // Every number of it is given again in one go, as it is for the progress of the
            // prompt above, so the last piece that stated anything of the conversation is the
            // part that remains when the request is over.
            answer.context = told;
            on_context(told);
        }
    }
    let Some(choice) = value.get("choices").and_then(|c| c.get(0)) else {
        return true;
    };
    if let Some(finish) = choice.get("finish_reason").and_then(|f| f.as_str()) {
        answer.finish = finish.to_string();
    }
    let delta = choice.get("delta").unwrap_or(&Value::Null);
    // The text of an answer come as one string, or as a list of parts of which the text and the
    // images are mixed: a server of the OpenAI form may send either, and the parts of an image
    // carry no text to read. Both are read, for a program that reads only the string sees an
    // answer of parts as a turn with nothing in it and asks the model again over its own
    // answer.
    if let Some(content) = said_words(delta.get("content").unwrap_or(&Value::Null)) {
        if !content.is_empty() {
            answer.text.push_str(&content);
            on_text(&content);
        }
    }
    // Reasoning models stream their thinking in a field of its own. The name of that field is
    // not settled between the servers: llama.cpp returns `reasoning_content`, and a server of
    // the same format gives the same text under `reasoning`. Both are read, and the first of
    // them that holds text is the thinking of this piece, for a program that sees neither reads
    // the turn as an empty one and goes on asking the model over text it had already written.
    if let Some(reasoning) = delta
        .get("reasoning_content")
        .and_then(said_words)
        .filter(|said| !said.is_empty())
        .or_else(|| delta.get("reasoning").and_then(|v| v.as_str()).map(String::from))
    {
        if !reasoning.is_empty() {
            answer.reasoning.push_str(&reasoning);
            on_reasoning(&reasoning);
        }
    }
    // Tool calls arrive in parts. They are joined by their index.
    if let Some(calls) = delta.get("tool_calls").and_then(|c| c.as_array()) {
        // The names and the text of a call is put again below, so all of what is written so far
        // is given back, and not only the part.
        let wrote = !calls.is_empty();
        for item in calls {
            let index = item
                .get("index")
                .and_then(|v| v.as_u64())
                .unwrap_or(answer.tool_calls.len() as u64) as usize;
            while answer.tool_calls.len() <= index {
                answer.tool_calls.push(ToolCall::default());
            }
            let target = &mut answer.tool_calls[index];
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                if !id.is_empty() {
                    target.id.push_str(id);
                }
            }
            if let Some(name) = item
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(|v| v.as_str())
            {
                target.name.push_str(name);
            }
            if let Some(args) = item
                .get("function")
                .and_then(|f| f.get("arguments"))
                .and_then(|v| v.as_str())
            {
                target.arguments.push_str(args);
            }
        }
        if wrote {
            on_tool(&answer.tool_calls);
        }
    }
    true
}

// Turn the error body of the server into one line of text.
fn server_message(code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            let error = value.get("error")?;
            let text = match error {
                Value::String(text) => text.clone(),
                other => other.get("message")?.as_str()?.to_string(),
            };
            Some(text)
        })
        .unwrap_or_else(|| body.lines().next().unwrap_or("").to_string());
    if detail.is_empty() {
        return format!("The model server answered with status {}", code);
    }
    format!("{} (status {})", detail, code)
}

#[cfg(test)]
mod tests {
    // A server that will not end when it is asked, and whose own server is in a session of its own, as
    // the one of Strata is.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_hold_that_closes_ends_a_server_with_all_it_started() {
        let hold = super::Hold::default();
        let place = std::env::temp_dir().join(format!("natter-hold-{}", std::process::id()));
        let script = format!("trap '' TERM; setsid sh -c 'echo $$ > {0}.made; mv {0}.made {0}; sleep 300; :' & while :; do sleep 300; done", place.display());
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &script]);
        let process = hold.spawn(&mut command, Duration::ZERO).unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !place.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let below: u32 = std::fs::read_to_string(&place).unwrap().trim().parse().unwrap();
        let _ = std::fs::remove_file(&place);
        // A process nobody waited for yet is still listed, with the letter of the dead.
        let runs = |pid: u32| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .is_ok_and(|stat| !stat.rsplit_once(')').unwrap().1.trim_start().starts_with('Z'))
        };
        let own = super::child_of(&process).id();
        assert!(runs(own) && runs(below));
        assert!(hold.close());
        assert!(!runs(own) && !runs(below));
        assert!(!hold.close(), "nothing runs any more");
        assert!(hold.spawn(&mut std::process::Command::new("true"), Duration::ZERO).is_err(), "and nothing is started");
    }

    // The run of an orchestration is known by its mark: without it the players wait for a run of their own forever.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_run_on_autumn_engine_carries_the_mark_of_its_orchestration() {
        use std::os::unix::fs::PermissionsExt;
        // A start says which model is loaded, so the tests of the live weights wait for their turn.
        let _turn = crate::live::played::play();
        let place = std::env::temp_dir().join(format!("natter-autumn-run-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let binary = place.join("autumn-engine");
        let script = "#!/usr/bin/env python3\nimport json, sys\nfrom http.server import BaseHTTPRequestHandler, HTTPServer\n\
            __import__('socket').getfqdn = lambda *name: 'localhost'\n\
            class H(BaseHTTPRequestHandler):\n    def log_message(self, *a): pass\n    def do_GET(self):\n        \
            body = json.dumps({'status': 'ok', 'n_ctx': 4096}).encode()\n        self.send_response(200)\n        \
            self.send_header('Content-Length', str(len(body)))\n        self.end_headers()\n        self.wfile.write(body)\n\
            HTTPServer(('127.0.0.1', int(sys.argv[sys.argv.index('--port') + 1])), H).serve_forever()\n";
        std::fs::write(&binary, script).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut settings = crate::config::ModelSettings { engine: crate::autumn::ENGINE.into(), ..Default::default() };
        crate::orchestra::apply(&mut settings, "chat1", &crate::orchestra::Orchestra { players: 3, context: 4_096, assigned: false });
        let model = super::ModelInfo { path: "/m.gguf".into(), name: "m".into(), kind: "GGUF" };
        let ask = crate::autumn::ask(&model.path, &settings, &[], None, crate::util::free_port().unwrap());
        let hold = super::Hold::default();
        let mut server = super::Server::start_autumn(&binary, &model, &ask, &settings, None, &hold).unwrap();
        assert_eq!(server.orchestra.as_deref(), Some("chat1:3:4096"));
        assert_eq!(server.ctx_total, 4_096);
        server.stop();
        let _ = std::fs::remove_dir_all(&place);
    }

    #[test]
    fn the_table_is_offloaded_unless_the_settings_say_otherwise() {
        let model = super::ModelInfo { path: "/m.gguf".into(), name: "m".into(), kind: "GGUF" };
        let built = |settings: &crate::config::ModelSettings| {
            let mut notes = Vec::new();
            super::build_args(std::path::Path::new(""), &model, settings, &[], 1, true, &mut notes)
        };
        let after = |args: &[String]| {
            args.iter().position(|a| a == "-lzm").map(|at| args[at + 1].clone())
        };
        let mut settings = crate::config::ModelSettings::default();
        assert_eq!(after(&built(&settings)).as_deref(), Some("on"));
        // A file of settings from before the option reads as the first value.
        let old: crate::config::ModelSettings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.table_offload.as_str(), old.strata_table_offload.as_str()), ("on", "direct"));
        settings.table_offload = "off".into();
        assert_eq!(after(&built(&settings)).as_deref(), Some("off"));
        settings.table_offload = "sideways".into();
        assert_eq!(after(&built(&settings)).as_deref(), Some("on"));
        settings.send_default_args = false;
        assert_eq!(after(&built(&settings)), None);
        settings.send_default_args = true;
        // Only the one this program added is taken out for a build that does not know it.
        settings.extra_args = "-lzm auto".into();
        let mut args = built(&settings);
        super::without_table_argument(&mut args);
        assert_eq!(args.iter().filter(|a| *a == "-lzm").count(), 1);
        assert_eq!(after(&args).as_deref(), Some("auto"));
    }

    #[test]
    fn a_request_is_counted_for_strata_with_its_tools_and_their_results() {
        let body = serde_json::json!({
            "messages": [
                { "role": "system", "content": "Be brief" },
                { "role": "user", "content": [{ "type": "text", "text": "list" }, { "type": "image_url" }] },
                { "role": "assistant", "content": "", "tool_calls": [
                    { "id": "a", "function": { "name": "ls", "arguments": "{\"dir\":\".\"}" } },
                    { "id": "b", "function": { "name": "pwd", "arguments": "" } },
                ] },
                { "role": "tool", "tool_call_id": "a", "content": "x" },
                { "role": "tool", "tool_call_id": "b", "content": "/" },
            ],
            "tools": [{ "type": "function", "function": { "name": "ls", "parameters": { "type": "object" } } }],
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let asked = super::counting_request(&body);
        assert_eq!(asked["system"], "Be brief");
        let messages = asked["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3, "the two results are one turn");
        assert_eq!(messages[1]["content"][0]["input"]["dir"], ".");
        assert_eq!(messages[2]["content"][1]["tool_use_id"], "b");
        assert_eq!(asked["tools"][0]["name"], "ls");
        assert_eq!(asked["chat_template_kwargs"]["enable_thinking"], false);
    }

    use super::*;
    use crate::editfile;
    use std::path::PathBuf;

    // One model file, and no devices, for the argument tests.
    fn model() -> ModelInfo {
        ModelInfo {
            path: PathBuf::from("/models/one.gguf"),
            name: String::from("one"),
            kind: "GGUF",
        }
    }

    // The directory of the kept conversations goes to the server as one argument, and the
    // server is informed the folder and nothing else: it makes the names of the files inside it
    // by itself.
    #[test]
    fn the_folder_of_the_kept_talks_goes_to_the_server() {
        let flags = slot_save_flags(Path::new("/data/of/the/program/contexts"));
        assert_eq!(
            flags,
            vec![
                String::from("--slot-save-path"),
                String::from("/data/of/the/program/contexts")
            ]
        );
    }

    // The switch of the default arguments, off, leaves the four words of the connection and the
    // text of the user, and nothing else. A server of another build, which throws out a command
    // line at the first word it does not know, is then given a line it can read to the end. The
    // text of the user go last, so a model, an address or a port named there is the last word,
    // as it is for every argument of the tab when the switch is on.
    #[test]
    fn the_switch_of_the_default_arguments_lets_the_user_have_the_line() {
        let settings = ModelSettings {
            send_default_args: false,
            extra_args: String::from("--device none -ngl 0 --jinja"),
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        let want: Vec<String> = [
            "--model", "/models/one.gguf", "--host", "127.0.0.1", "--port",
            "8080", "--device", "none", "-ngl", "0", "--jinja",
        ]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(args, want);
        // The user is informed what the switch removed: nothing of the Model tab is requested,
        // and no conversation is kept.
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("default arguments are off"));
        assert!(notes[0].contains("conversations are not kept"));
    }

    // With the switch on, which is where a new set of settings remains, the text of the
    // connection go out with the arguments of this program, as they always did. A settings file
    // written before the switch existed reads as the switch on, so no model loses the arguments
    // it was started with.
    #[test]
    fn the_default_arguments_go_out_when_the_switch_stands_on() {
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        for word in [
            "--model",
            "--host",
            "--port",
            "--no-webui",
            "--props",
            "--slots",
            "-v",
            "-c",
            "-ctk",
            "--temp",
            "--jinja",
        ] {
            assert!(args.iter().any(|a| a == word), "{} goes out", word);
        }
        assert!(notes.is_empty());
        assert!(!args.iter().any(|a| a == "--alias"), "the name of the model is not sent");
        assert!(ModelSettings::default().send_default_args);
    }

    // A settings file of the day before the switch has no word for it, and is read as the
    // switch on. A file that shows off is read as off.
    #[test]
    fn a_settings_file_without_the_switch_is_read_as_the_switch_on() {
        let held: ModelSettings = serde_json::from_str("{\"ctx_size\":4096}").unwrap();
        assert!(held.send_default_args);
        let off: ModelSettings =
            serde_json::from_str("{\"ctx_size\":4096,\"send_default_args\":false}").unwrap();
        assert!(!off.send_default_args);
    }

    // The Sampling section sends its values to the server on every start, and the defaults of
    // the program are in a new set of settings.
    #[test]
    fn the_sampling_values_go_to_the_server() {
        let settings = ModelSettings {
            temperature: 0.2,
            top_p: 0.5,
            top_k: 7,
            min_p: 0.1,
            repeat_penalty: 1.1,
            presence_penalty: 0.2,
            max_tokens: 256,
            seed: 42,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        let find = |flag: &str| -> String {
            let pos = args.iter().position(|a| a == flag).expect("the flag is there");
            args[pos + 1].clone()
        };
        assert_eq!(find("--temp"), "0.2");
        assert_eq!(find("--top-p"), "0.5");
        assert_eq!(find("--top-k"), "7");
        assert_eq!(find("--min-p"), "0.1");
        assert_eq!(find("--repeat-penalty"), "1.1");
        assert_eq!(find("--presence-penalty"), "0.2");
        assert_eq!(find("--n-predict"), "256");
        assert_eq!(find("--seed"), "42");

        // The defaults of a new set of settings.
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--temp"), "0.7");
        assert_eq!(find_flag(&args, "--top-p"), "0.95");
        assert_eq!(find_flag(&args, "--top-k"), "20");
        assert_eq!(find_flag(&args, "--min-p"), "0");
        assert_eq!(find_flag(&args, "--repeat-penalty"), "1");
        assert_eq!(find_flag(&args, "--presence-penalty"), "0");
        assert_eq!(find_flag(&args, "--n-predict"), "-1");
        assert_eq!(find_flag(&args, "--seed"), "-1");
    }

    // The chat template of the model is requested once, and it is requested on every start. The
    // tools of a chat, the thinking mode and the keeping of the thinking are all extracted from
    // that template and go out with the request, so the flag can be no longer over for one of
    // them alone -- and a start without it would take all three away from the chat.
    #[test]
    fn the_percent_of_a_load_is_read_over_its_stages() {
        let line = |stages: &str, current: &str, value: f64| {
            format!("data: {{\"data\":{{\"progress\":{{\"stages\":{stages},\"current\":\"{current}\",\"value\":{value}}}}}}}")
        };
        let one = "[\"text_model\"]";
        let two = "[\"text_model\",\"mmproj_model\"]";
        assert_eq!(super::percent_of(&line(one, "text_model", 0.5)), Some(50));
        assert_eq!(super::percent_of(&line(two, "text_model", 1.0)), Some(90));
        assert_eq!(super::percent_of(&line(two, "mmproj_model", 0.5)), Some(95));
        assert_eq!(super::percent_of("data: {\"data\":{\"status\":\"loaded\"}}"), None);
        assert_eq!(super::percent_of(": keep"), None);
    }

    #[test]
    fn counting_takes_the_tools_that_are_written_into_the_prompt() {
        let tool = |name: &str| serde_json::json!({ "function": { "name": name } });
        let body = serde_json::json!({
            "messages": [],
            "tools": [tool("a"), tool("late")],
            "chat_template_kwargs": { "enable_thinking": false, "tools": [tool("a")] },
        });
        let asked = super::counting_request(&body);
        assert_eq!(asked["tools"].as_array().unwrap().len(), 1);
        assert_eq!(asked["chat_template_kwargs"], serde_json::json!({ "enable_thinking": false }));
    }

    #[test]
    fn a_template_that_passes_over_late_system_messages_is_changed_once() {
        let held = "<|im_start|>{%- if loop.index0 >= num_sys and message.role != \"system\" and message.role != \"developer\" %}x{%- endif %}";
        let made = super::late_system_template(held).expect("changed");
        assert!(made.contains("render_content(message.content, false, true)"));
        assert!(super::late_system_template(&made).is_none());
    }

    #[test]
    fn a_template_that_refuses_late_system_messages_is_changed_to_write_them() {
        let held = "<|im_start|>{%- if not loop.first %}{{- raise_exception('System message must be at the beginning.') }}{%- endif %}";
        let made = super::late_system_template(held).expect("changed");
        assert!(!made.contains("raise_exception") && made.contains("+ content +"));
        assert!(super::late_system_template(&made).is_none());
        assert!(super::late_system_template("<|im_start|>{{ message.content }}").is_none());
    }

    #[test]
    fn the_chat_template_is_asked_for_once() {
        let templated = ModelSettings {
            chat_template: String::from("{% for message in messages %}{{ message.content }}{% endfor %}"),
            ..Default::default()
        };
        // How many times the flag is on the command line.
        let asked = |settings: &ModelSettings, template: bool| -> usize {
            let mut notes = Vec::new();
            let args = build_args(
                std::path::Path::new(""),
                &model(),
                settings,
                &[],
                8080,
                template,
                &mut notes,
            );
            args.iter().filter(|a| a.as_str() == "--jinja").count()
        };
        let plain = ModelSettings::default();
        // One ask, whichever of the two settings is behind it.
        assert_eq!(asked(&plain, true), 1);
        assert_eq!(asked(&templated, true), 1);
        // The way the flag is closed again is the retry of a model whose template will not be,
        // and it is requested once there too.
        assert_eq!(asked(&plain, false), 0);
        // And the template of the user still goes to the server beside the request.
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &templated,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(
            find_flag(&args, "--chat-template"),
            "{% for message in messages %}{{ message.content }}{% endfor %}"
        );
    }

    // Nothing of the thinking is on the command line of the server any more, so no choice of a
    // badge moves a loaded model.
    #[test]
    fn no_thinking_choice_moves_the_command_line() {
        let line = || {
            let mut notes = Vec::new();
            build_args(
                std::path::Path::new(""),
                &model(),
                &ModelSettings::default(),
                &[],
                8080,
                true,
                &mut notes,
            )
        };
        let args = line();
        for flag in [
            "--reasoning",
            "--reasoning-effort",
            "--reasoning-preserve",
            "--no-reasoning-preserve",
        ] {
            assert!(!args.iter().any(|a| a == flag), "{} stands in the line", flag);
        }
    }

    // The thinking of a request is sent with the request. The switch, the level and the keeping
    // are the three words a chat may move between two answers, and each of them is reported to
    // the chat template of that one ask.
    #[test]
    fn the_thinking_of_an_ask_rides_on_the_ask() {
        let off = thinking_kwargs("off", None);
        assert_eq!(off["enable_thinking"], json!(false));
        assert!(off.get("reasoning_effort").is_none());
        assert!(off.get("preserve_reasoning").is_none());

        let on = thinking_kwargs("on", None);
        assert_eq!(on["enable_thinking"], json!(true));
        assert!(on.get("reasoning_effort").is_none());

        let level = thinking_kwargs("medium", None);
        assert_eq!(level["enable_thinking"], json!(true));
        assert_eq!(level["reasoning_effort"], json!("medium"));

        // A mode the program does not know reports nothing at all, which is what a chat kept
        // from an older version was on before.
        assert!(thinking_kwargs("auto", None).is_null());
        assert!(thinking_kwargs("", None).is_null());
    }

    // The choice to keep the thinking of the turns before the last answer is reported in the
    // one word of a newer server and in the four words a template names for itself, so that
    // both read the same choice. A model whose template has no switch for it -- the choice of
    // none -- reports nothing.
    #[test]
    fn the_kept_thinking_rides_on_the_ask() {
        let held = thinking_kwargs("on", Some(true));
        assert_eq!(held["preserve_reasoning"], json!(true));
        assert_eq!(held["preserve_thinking"], json!(true));
        assert_eq!(held["clear_thinking"], json!(false));
        assert_eq!(held["truncate_history_thinking"], json!(false));
        assert_eq!(held["drop_thinking"], json!(false));

        let dropped = thinking_kwargs("on", Some(false));
        assert_eq!(dropped["preserve_reasoning"], json!(false));
        assert_eq!(dropped["preserve_thinking"], json!(false));
        assert_eq!(dropped["clear_thinking"], json!(true));
        assert_eq!(dropped["truncate_history_thinking"], json!(true));
        assert_eq!(dropped["drop_thinking"], json!(true));

        assert!(thinking_kwargs("on", None).get("preserve_reasoning").is_none());
    }

    // All of the layers go to the cards, and llama.cpp is read with its own number for that --
    // a negative one -- rather than with a count of layers the model cannot be over.
    #[test]
    fn the_layers_go_to_the_cards_as_a_negative_number() {
        let card = Gpu {
            device: String::from("CUDA0"),
            name: String::from("A card"),
            memory_mb: 12288,
            enabled: true,
            is_offload: true,
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            std::slice::from_ref(&card),
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--device"), "CUDA0");
        assert_eq!(find_flag(&args, "-ngl"), "-1");

        // A card the user kept back is no card at all, and the layers stay in the memory of the
        // computer with the model.
        let back = Gpu {
            enabled: false,
            ..card
        };
        let mut notes = Vec::new();
        let held = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[back],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&held, "--device"), "none");
        assert_eq!(find_flag(&held, "-ngl"), "0");
    }

    #[test]
    fn the_gpu_split_mode_uses_all_selected_cards() {
        let cards = [
            Gpu {
                device: String::from("CUDA0"),
                name: String::from("First card"),
                memory_mb: 12288,
                enabled: true,
                is_offload: true,
            },
            Gpu {
                device: String::from("CUDA1"),
                name: String::from("Second card"),
                memory_mb: 16384,
                enabled: true,
                is_offload: true,
            },
        ];
        for mode in [
            crate::config::GpuSplitMode::Layer,
            crate::config::GpuSplitMode::Row,
            crate::config::GpuSplitMode::Tensor,
        ] {
            let settings = ModelSettings {
                split_mode: mode,
                ..Default::default()
            };
            let mut notes = Vec::new();
            let args = build_args(
                std::path::Path::new(""),
                &model(),
                &settings,
                &cards,
                8080,
                true,
                &mut notes,
            );
            assert_eq!(find_flag(&args, "--device"), "CUDA0,CUDA1");
            assert_eq!(find_flag(&args, "--split-mode"), mode.argument());
        }
        assert_eq!(
            ModelSettings::default().split_mode,
            crate::config::GpuSplitMode::Layer
        );
    }

    // The checkpoints and the ceiling of the conversation memory go to the server, and the
    // defaults of the program are in a new set of settings.
    #[test]
    fn the_checkpoints_and_the_cache_ram_go_to_the_server() {
        let settings = ModelSettings {
            ctx_checkpoints: 4,
            cache_ram: -1,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--ctx-checkpoints"), "4");
        assert_eq!(find_flag(&args, "--cache-ram"), "-1");

        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--ctx-checkpoints"), "32");
        assert_eq!(find_flag(&args, "--cache-ram"), "8192");
    }

    // The prompt cache is on for a new set of settings, and the switch of the window reaches
    // the server in one form or the other.
    #[test]
    fn the_cache_prompt_flag_follows_the_switch() {
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(args.iter().any(|a| a == "--cache-prompt"));
        assert!(!args.iter().any(|a| a == "--no-cache-prompt"));

        let settings = ModelSettings {
            cache_prompt: false,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--cache-prompt"));
        assert!(args.iter().any(|a| a == "--no-cache-prompt"));
    }

    // The space one image may take goes to the server with the vision switch on. With the
    // switch off, or with 0 in a field, the flag stays away, and the value inside the model
    // file remains.
    #[test]
    fn the_image_tokens_go_to_the_server_with_vision() {
        let settings = ModelSettings {
            vision: true,
            image_min_tokens: 256,
            image_max_tokens: 1024,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--image-min-tokens"), "256");
        assert_eq!(find_flag(&args, "--image-max-tokens"), "1024");

        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--image-min-tokens"));
        assert!(!args.iter().any(|a| a == "--image-max-tokens"));

        let settings = ModelSettings {
            vision: true,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--image-min-tokens"));
        assert!(!args.iter().any(|a| a == "--image-max-tokens"));
    }

    // Fast attention is sent to the server on every start, with no setting of its own.
    #[test]
    fn fast_attention_is_always_on() {
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "-fa"), "on");
    }

    // The switch for no context shift sends its flag, and the flag stays away for a new set of
    // settings.
    #[test]
    fn the_no_context_shift_flag_follows_the_switch() {
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--no-context-shift"));

        let settings = ModelSettings {
            no_context_shift: true,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(args.iter().any(|a| a == "--no-context-shift"));
    }

    // The switch for the CPU projector sends its flag with the vision switch on, and the flag
    // stays away for a new set of settings.
    #[test]
    fn the_cpu_projector_flag_follows_the_switch() {
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings::default(),
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--no-mmproj-offload"));

        let settings = ModelSettings {
            vision: true,
            mmproj_cpu: true,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(args.iter().any(|a| a == "--no-mmproj-offload"));
    }

    // The server answers a request for the state of the prompt work with a part named
    // prompt_progress, and every number of it is kept.
    #[test]
    fn the_state_of_the_prompt_work_is_read_from_the_stream() {
        let mut answer = Answer::default();
        let mut seen: Vec<u64> = Vec::new();
        let payload = concat!(
            "{\"choices\":[{\"index\":0,\"delta\":{\"content\":null}}],",
            "\"prompt_progress\":{\"total\":215,\"cache\":20,\"processed\":108,\"time_ms\":900}}"
        );
        let going_on = apply_event(
            payload,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |made: Progress| seen.push(made.processed),
            &mut |_| {},
            &mut |_| {},
        );
        assert!(going_on);
        assert_eq!(seen, vec![108]);
        assert_eq!(answer.progress.total, 215);
        assert_eq!(answer.progress.cache, 20);
        assert_eq!(answer.progress.time_ms, 900);
    }

    // The text of a call of the model arrive parts, about one word at a time. All of what is
    // written so far is given back on every piece, so the user can watch a command grow instead
    // of waiting for the end of it.
    #[test]
    fn the_words_of_a_call_are_given_back_as_they_come() {
        let mut answer = Answer::default();
        let mut seen: Vec<String> = Vec::new();
        let pieces = [
            concat!(
                "{\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,",
                "\"id\":\"call-one\",\"type\":\"function\",\"function\":",
                "{\"name\":\"run_terminal\",\"arguments\":\"{\"}}]}}]}"
            ),
            concat!(
                "{\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,",
                "\"function\":{\"arguments\":\"\\\"command\\\":\\\"ls\"}}]}}]}"
            ),
            concat!(
                "{\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,",
                "\"function\":{\"arguments\":\" -la\\\"}\"}}]}}]}"
            ),
        ];
        for piece in pieces {
            apply_event(
                piece,
                &mut answer,
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut |made: &[ToolCall]| seen.push(made[0].arguments.clone()),
            );
        }
        assert_eq!(
            seen,
            vec![
                "{",
                "{\"command\":\"ls",
                "{\"command\":\"ls -la\"}",
            ]
        );
        // The name came with the first piece, and the id with it, so the call is known by the
        // end of it as well as it was before.
        let call = answer.tool_calls.first().expect("one call was written");
        assert_eq!(call.name, "run_terminal");
        assert_eq!(call.id, "call-one");
    }

    // A stream cut off at the limit of the space leaves the text of a call in the middle of
    // them. Those text is all the program has of what the model was put to, so they are in the
    // answer that is given back. And the answer has spoken no finishing word: that is how the
    // stream knows an answer that was stopped from one that came to its end under the very
    // piece that moved the context meter, which is a number the limit is checked by.
    #[test]
    fn the_words_of_a_stopped_call_stand_in_the_answer() {
        let mut answer = Answer::default();
        let mut seen: Vec<String> = Vec::new();
        let pieces = [
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call-edit","type":"function","function":{"name":"edit_file","arguments":"{\"path\":\"notes.md\""}}]}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":",\"edits\":[{\"old_string\":\"th"}}]}}]}"#,
        ];
        for piece in pieces {
            apply_event(
                piece,
                &mut answer,
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut |made: &[ToolCall]| seen.push(made[0].arguments.clone()),
            );
        }
        // The text of the call remains whole up to the part the stream stopped at, and they are
        // the text a server could not read as arguments: the string the model was writing was
        // never shut.
        assert_eq!(
            answer.tool_calls[0].arguments,
            r#"{"path":"notes.md","edits":[{"old_string":"th"#
        );
        let given = seen.last().map(String::as_str);
        assert_eq!(given, Some(r#"{"path":"notes.md","edits":[{"old_string":"th"#));
        assert_eq!(answer.tool_calls[0].name, editfile::EDIT_NAME);
        // No finishing word, so a hand over the stream that stops it is the cut off of an
        // answer, and not the end of one.
        assert!(answer.finish.is_empty());
        assert!(!answer.stopped);
        assert!(!answer.interrupted);
        // The word the model ends an answer with is informed by the part that brings it, and no
        // piece after it can be read as a call broken in the middle.
        apply_event(
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5}}"#,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
        );
        assert_eq!(answer.finish, "stop");
    }

    // A call of a file tool, streamed in the order a model likes rather than in the order the
    // form of the call requests: the text to put in first, the text to take out after them, and
    // the name of the file last of all. The text the user of the chat is handed move with every
    // piece of the stream, so the block of the call holds the change from the first word of it,
    // and is never left blank while the model is still writing.
    #[test]
    fn a_file_call_streamed_the_other_way_about_shows_its_words_as_they_come() {
        let arguments = concat!(
            r#"{"edits":[{"new_string":"uno","old_string":"one"}],"#,
            r#""path":"notes/todo.txt"}"#,
        );
        // One piece of the stream, as the server sends it. The first piece names the tool and
        // carries the marker that opens the text of the call.
        let piece = |words: &str, named: bool| -> String {
            let mut part = json!({ "index": 0, "function": { "arguments": words } });
            if named {
                part["id"] = json!("call-edit");
                part["type"] = json!("function");
                part["function"]["name"] = json!(editfile::EDIT_NAME);
            }
            json!({ "choices": [{ "index": 0, "delta": { "tool_calls": [part] } }] }).to_string()
        };
        let mut answer = Answer::default();
        // The body of the block and the name of the file in the header, as the user was handed
        // them after every piece.
        let mut read: Vec<(String, String)> = Vec::new();
        let mut told = |made: &[ToolCall]| {
            read.push(editfile::live_params(editfile::EDIT_NAME, &made[0].arguments));
        };
        apply_event(
            &piece("{", true),
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut told,
        );
        // The rest of the text come four characters at a time, which is about what a part of an
        // answer carries.
        let mut rest = &arguments[1..];
        while !rest.is_empty() {
            let end = rest
                .char_indices()
                .nth(4)
                .map(|(at, _)| at)
                .unwrap_or(rest.len());
            let (head, tail) = rest.split_at(end);
            apply_event(
                &piece(head, false),
                &mut answer,
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut |_| {},
                &mut told,
            );
            rest = tail;
        }
        // All of the call reads as all of any other call does.
        assert_eq!(
            read.last(),
            Some(&(
                String::from("change 1 · what stands now\no one\nchange 1 · what it becomes\nr uno\n"),
                String::from("notes/todo.txt")
            ))
        );
        // The text of the change was in the block while the file was still unnamed, and they
        // never fell back to nothing after they had begun.
        let words = read
            .iter()
            .position(|(body, _)| !body.is_empty())
            .expect("a note about the change came to the block");
        // The first word the block was given was under the marker of a change, which is what a
        // call written the other way about has to give: the text to put in are the only text
        // that has come so far. A block that waited for the text to take out would show it
        // first, over a marker.
        assert!(
            read[words].0.starts_with("change 1 · what it becomes\nr "),
            "the block first showed {:?}, and not a word under the marker of a change",
            read[words].0
        );
        let named = read
            .iter()
            .position(|(_, name)| !name.is_empty())
            .expect("the file was named");
        assert!(
            words < named,
            "the change came to the block at {} and the name of the file at {}",
            words,
            named
        );
        for (number, (body, _)) in read.iter().enumerate() {
            assert!(
                number < words || !body.is_empty(),
                "the block went blank again at piece {}",
                number
            );
        }
        // The body of the block moved more than once, so the user watched the change being
        // written instead of waiting for the end of it.
        let moves = read
            .windows(2)
            .filter(|pair| pair[0].0 != pair[1].0)
            .count();
        assert!(
            moves > 3,
            "the body of the block moved {} times over {} parts",
            moves,
            read.len()
        );
    }

    // A part of an answer is not a part of a call, so it reports nothing about the calls.
    #[test]
    fn a_piece_of_the_answer_says_nothing_of_the_calls() {
        let mut answer = Answer::default();
        let mut told = 0usize;
        let piece = "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Now\"}}]}";
        apply_event(
            piece,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| told += 1,
        );
        // A piece that carries a call of nothing is passed over too.
        let empty = "{\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[]}}]}";
        apply_event(
            empty,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| told += 1,
        );
        assert_eq!(told, 0);
    }

    // The server is requested the directory the conversation takes on every piece, so the
    // context meter has numbers to move on while the model writes.
    #[test]
    fn the_room_of_the_talk_is_read_from_the_stream() {
        let mut answer = Answer::default();
        let mut seen: Vec<u64> = Vec::new();
        let payload = concat!(
            "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Now\"}}],",
            "\"timings\":{\"cache_n\":14,\"prompt_n\":327,\"predicted_n\":9,\"prompt_ms\":4393.85,",
            "\"prompt_per_second\":26.38,\"predicted_per_second\":5.77}}"
        );
        let going_on = apply_event(
            payload,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |made: Context| seen.push(made.used()),
            &mut |_| {},
        );
        assert!(going_on);
        // 327 text worked through, 14 kept from an earlier turn, and 9 text written by the
        // model.
        assert_eq!(seen, vec![350]);
    }

    // The size of the text the server was sent remains by itself on the answer, for a request
    // that speaks no number at its end is weighed on that text and not on the text the model
    // had written when it was stopped. See the context meter, and `Answer::context`.
    #[test]
    fn the_words_the_server_was_sent_stand_by_themselves() {
        let mut answer = Answer::default();
        // Nothing has been stated of the conversation yet, which is how a request that the
        // server never answered reads.
        assert_eq!(answer.context.used(), 0);
        assert_eq!(answer.context.sent(), 0);
        let piece = concat!(
            "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Now\"}}],",
            "\"timings\":{\"cache_n\":14,\"prompt_n\":327,\"predicted_n\":9}}"
        );
        let going_on = apply_event(
            piece,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_made: Context| {},
            &mut |_| {},
        );
        assert!(going_on);
        // 341 text was sent to the server, 9 had been written back, and the last word of the
        // type is on the answer whichever way the request ends.
        assert_eq!(answer.context.used(), 350);
        assert_eq!(answer.context.sent(), 341);
        // A part of no text at all reports nothing of the conversation, so it leaves the number
        // that remains alone.
        let hush = "{\"choices\":[{\"index\":0,\"delta\":{}}],\"timings\":{\"prompt_n\":0}}";
        apply_event(
            hush,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_made: Context| {},
            &mut |_| {},
        );
        assert_eq!(answer.context.sent(), 341);
        // The answer gives the size of the text it was sent out of the two numbers the server
        // speaks of them, whichever it has.
        assert_eq!(answer.sent(), 341);
        // The progress of the prompt speaks all of the text that was sent before a note about
        // the conversation is counted, which is all there is to go on for an answer the user
        // stopped while the server was still working them through.
        let mut early = Answer::default();
        apply_event(
            concat!(
                "{\"prompt_progress\":{\"total\":213797,\"cache\":0,",
                "\"processed\":98304,\"time_ms\":4000}}"
            ),
            &mut early,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_made: Context| {},
            &mut |_| {},
        );
        assert_eq!(early.context.sent(), 0, "nothing was stated of the conversation itself");
        assert_eq!(early.sent(), 213_797);
    }

    // The two speeds of the work are on the same piece of the answer as the size of the
    // context, for the server is requested the numbers of every piece. The numbers below are as
    // a run of the model really gave them: 817 text of the conversation worked through at 26.4
    // to the second, and 16 text written at 5.8 to the second.
    #[test]
    fn the_two_speeds_of_the_work_are_read_from_the_stream() {
        let mut answer = Answer::default();
        let mut told: Option<Context> = None;
        let payload = concat!(
            "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Now\"}}],",
            "\"timings\":{\"cache_n\":0,\"prompt_n\":817,\"predicted_n\":16,",
            "\"prompt_ms\":30969.59,\"predicted_ms\":2772.1,",
            "\"prompt_per_second\":26.380714,\"predicted_per_second\":5.771872}}"
        );
        apply_event(
            payload,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |made: Context| {
                if told.is_none() {
                    told = Some(made);
                }
            },
            &mut |_| {},
        );
        let said = told.expect("the part carried the space, so it was informed");
        assert!((said.prompt_per_second - 26.380714).abs() < 1e-6);
        assert!((said.decode_per_second - 5.771872).abs() < 1e-6);
        // A piece that shows nothing of speed leaves both at zero, which is how a server
        // without these numbers reads.
        let mut quiet = Answer::default();
        let mut hush: Option<Context> = None;
        apply_event(
            "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"A\"}}],\"timings\":{\"prompt_n\":5}}",
            &mut quiet,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |made: Context| {
                if hush.is_none() {
                    hush = Some(made);
                }
            },
            &mut |_| {},
        );
        let still = hush.expect("the part named a note about the conversation");
        assert_eq!((still.prompt_per_second, still.decode_per_second), (0.0, 0.0));
    }

    // The speed of the text that was sent is reads from the two numbers of the progress of the
    // prompt: the tokens done with, and the clock they took. The tokens kept from before are no
    // work at all, so they are on neither side.
    #[test]
    fn the_speed_of_the_prompt_is_read_from_its_progress() {
        // 817 text in 30.967 seconds, which is 26.4 to the second.
        let going = Progress { total: 817, cache: 0, processed: 817, time_ms: 30967, ..Default::default() };
        assert!((going.per_second() - 26.383).abs() < 0.01, "{}", going.per_second());
        // Half of the text was kept from before. The server counts the tokens it has come to,
        // the kept ones among them, so the work done in the time is the tokens come to less the
        // tokens kept: 60 come to, 40 kept, and 20 done in the second.
        let kept = Progress { total: 100, cache: 40, processed: 60, time_ms: 1000, ..Default::default() };
        assert!((kept.per_second() - 20.0).abs() < 1e-9, "{}", kept.per_second());
        // A piece that names no time, or no work, gives no speed. The first piece of a request
        // is of that form.
        assert_eq!(Progress { total: 817, cache: 0, processed: 0, time_ms: 0, ..Default::default() }.per_second(), 0.0);
        assert_eq!(Progress { total: 0, cache: 0, processed: 0, time_ms: 500, ..Default::default() }.per_second(), 0.0);
    }

    // A piece with no space in it reports nothing of the conversation. The first piece of a
    // request means the request itself, and the numbers of it are nothing.
    #[test]
    fn a_piece_of_no_words_says_nothing_of_the_talk() {
        let mut answer = Answer::default();
        let mut told = 0usize;
        let empty = concat!(
            "{\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":null}}],",
            "\"timings\":{\"cache_n\":0,\"prompt_n\":0,\"predicted_n\":0}}"
        );
        apply_event(
            empty,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| told += 1,
            &mut |_| {},
        );
        assert_eq!(told, 0);
        // A piece with no space of its own in it reports nothing either.
        let plain = "{\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Now\"}}]}";
        apply_event(
            plain,
            &mut answer,
            &mut |_| {},
            &mut |_| {},
            &mut |_| {},
            &mut |_| told += 1,
            &mut |_| {},
        );
        assert_eq!(told, 0);
    }

    // The text of the conversation is counted once, whatever the server kept from before. A
    // context of no text at all takes no space.
    #[test]
    fn the_words_of_the_talk_are_counted_once() {
        assert_eq!(Context::default().used(), 0);
        let fresh = Context {
            prompt: 327,
            cache: 0,
            written: 108,
            ..Context::default()
        };
        assert_eq!(fresh.used(), 435);
        // The same conversation, but the server kept part of the text from before.
        let kept = Context {
            prompt: 4,
            cache: 323,
            written: 108,
            ..Context::default()
        };
        assert_eq!(kept.used(), 435);
    }

    // The part of the work that is done leaves out the tokens the server kept from an earlier
    // turn, for those cost nothing.
    #[test]
    fn the_part_of_the_work_leaves_the_kept_tokens_out() {
        let half = Progress {
            total: 200,
            cache: 100,
            processed: 150,
            time_ms: 10,
            ..Default::default()
        };
        assert!((half.part() - 0.5).abs() < 1e-9);
        // Nothing is known yet, so nothing is done.
        assert_eq!(Progress::default().part(), 0.0);
        // Every token was kept from before, so no work is left to do.
        let kept = Progress {
            total: 200,
            cache: 200,
            processed: 200,
            time_ms: 0,
            ..Default::default()
        };
        assert_eq!(kept.part(), 1.0);
        // A part over the whole is read as the whole.
        let over = Progress {
            total: 100,
            cache: 0,
            processed: 140,
            time_ms: 0,
            ..Default::default()
        };
        assert_eq!(over.part(), 1.0);
        // While an image is read the part is of that image, and after it of the text again.
        let image = Progress { total: 3000, processed: 0, images: 2, image: 1, image_part: 0.4, ..Default::default() };
        assert!((image.part() - 0.4).abs() < 1e-9);
        assert_eq!(Progress { image: 0, image_part: 0.0, processed: 1500, ..image }.part(), 0.5);
    }

    // What Autumn Engine adds to the pieces of a stream: the images of the prompt, the speed of
    // now beside the average, and an error behind the progress.
    #[test]
    fn the_progress_and_the_speeds_of_autumn_engine_are_read() {
        let mut answer = Answer::default();
        let mut speeds: Vec<f64> = Vec::new();
        for payload in [
            "{\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}],\"prompt_progress\":{\"total\":2100,\"cache\":0,\"processed\":0,\"time_ms\":0,\"images\":2,\"image\":2,\"image_part\":0.250}}",
            "{\"choices\":[{\"delta\":{\"content\":\"a\"}}],\"timings\":{\"prompt_n\":2100,\"prompt_per_second\":3000,\"predicted_n\":9,\"predicted_per_second\":70,\"recent_per_second\":95.5}}",
            "{\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"timings\":{\"prompt_n\":2100,\"prompt_per_second\":3000,\"predicted_n\":10,\"predicted_per_second\":71}}",
            "{\"error\":{\"message\":\"picture 1: a bad header\",\"code\":400}}",
        ] {
            assert!(apply_event(payload, &mut answer, &mut |_| {}, &mut |_| {}, &mut |_| {}, &mut |c| speeds.push(c.decode_per_second), &mut |_| {}));
        }
        assert_eq!((answer.progress.images, answer.progress.image), (2, 2));
        assert_eq!(answer.progress.part(), 0.25);
        assert_eq!(speeds, [95.5, 71.0]);
        assert!(answer.error.unwrap().contains("picture 1: a bad header"));
    }

    // The marker of a split is extracted from the name of a file.
    #[test]
    fn the_mark_of_a_split_is_read_from_a_name() {
        let parts = shard_of("Qwen3.8-Flash-Next-AD-5.00bpw-Q5_K_M-M64-00001-of-00033").unwrap();
        assert_eq!(parts.0, "Qwen3.8-Flash-Next-AD-5.00bpw-Q5_K_M-M64");
        assert_eq!(parts.1, 1);
        assert_eq!(parts.2, 33);
        let under = shard_of("model_00002_of_00004").unwrap();
        assert_eq!((under.0.as_str(), under.1, under.2), ("model", 2, 4));
        // A name that is not a split keeps itself.
        assert!(shard_of("llama-3-8b-instruct").is_none());
        assert!(shard_of("Qwen3.5-0.8B-UD-Q6_K_XL").is_none());
        assert!(shard_of("thing-of-00002").is_none());
    }

    // A model split into parts remains once in the list, named for the folder it is in, and its
    // projector is found beside it.
    #[test]
    fn a_split_model_stands_once_in_the_list() {
        let root = std::env::temp_dir().join(format!(
            "atnatter-models-test-{}-1",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let inner = root.join("Qwen-3.8");
        fs::create_dir_all(&inner).unwrap();
        for n in 1..=33 {
            let name = format!("Qwen3.8-Flash-Next-AD-5.00bpw-Q5_K_M-M64-{n:05}-of-00033.gguf");
            fs::write(inner.join(name), b"x").unwrap();
        }
        fs::write(inner.join("Qwen-3.8-mmproj-f16.gguf"), b"x").unwrap();
        fs::write(root.join("Qwen3.5-0.8B-UD-Q6_K_XL.gguf"), b"x").unwrap();
        fs::write(root.join("Qwen3.5-0.8B-UD-Q6_K_XL-mmproj.gguf"), b"x").unwrap();

        let models = list_models(&root);
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Qwen-3.8", "Qwen3.5-0.8B-UD-Q6_K_XL"]);
        // The first part of the split means all of it.
        let split = models.iter().find(|m| m.name == "Qwen-3.8").unwrap();
        assert!(split
            .path
            .to_string_lossy()
            .ends_with("M64-00001-of-00033.gguf"));
        // The projector is read from the directory of the model, where it is.
        let mmproj = find_mmproj(&split.path).expect("the projector is with the model");
        assert_eq!(mmproj.file_name().unwrap(), "Qwen-3.8-mmproj-f16.gguf");
        assert_eq!(mmproj.parent().unwrap(), inner);
        let alone = models.iter().find(|m| m.name != "Qwen-3.8").unwrap();
        let other = find_mmproj(&alone.path).expect("the projector is with the model");
        assert_eq!(other.file_name().unwrap(), "Qwen3.5-0.8B-UD-Q6_K_XL-mmproj.gguf");
        let _ = fs::remove_dir_all(&root);
    }

    // A directory of two models cannot name them both for the folder, so the name of the file
    // is kept beside it.
    #[test]
    fn two_models_in_one_folder_are_told_apart() {
        let root = std::env::temp_dir().join(format!(
            "atnatter-models-test-{}-2",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let inner = root.join("pile");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("first-00001-of-00002.gguf"), b"x").unwrap();
        fs::write(inner.join("second.gguf"), b"x").unwrap();
        let models = list_models(&root);
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["pile (first)", "pile (second)"]);
        let _ = fs::remove_dir_all(&root);
    }

    // The value behind one flag, for the tests.
    fn find_flag(args: &[String], flag: &str) -> String {
        let pos = args.iter().position(|a| a == flag).expect("the flag is there");
        args[pos + 1].clone()
    }

    // The place of one choice in the list of them. The settings keep the place, so a check that
    // named the places would drift with the list.
    fn place_of(name: &str) -> usize {
        spec_names()
            .iter()
            .position(|one| *one == name)
            .unwrap_or_else(|| panic!("{} is not a choice in the settings panel", name))
    }

    // The two ways of guessing go to the server as one list, for the server runs every way
    // named in it. The pair is at the end of the list, so the choices before it keep the places
    // the settings files of the users name.
    #[test]
    fn the_two_ways_of_guessing_go_to_the_server_together() {
        assert_eq!(SPEC_TYPES.len(), 13);
        let pair = place_of("ngram-mod + MTP");
        assert_eq!(pair, 11);
        let flash = place_of("ngram-mod + DFlash");
        assert_eq!(flash, SPEC_TYPES.len() - 1);
        assert_eq!(spec_value(flash), "ngram-mod,draft-dflash");
        assert!(spec_has_ngram_mod(flash) && !spec_has_mtp(flash));
        assert_eq!(spec_value(place_of("ngram-mod")), "ngram-mod");
        assert_eq!(spec_value(place_of("draft-mtp")), "draft-mtp");
        assert_eq!(spec_value(pair), "ngram-mod,draft-mtp");
        // A place the settings name that is no place at all is read as no guessing, and not as
        // the pair.
        assert_eq!(spec_value(99), "none");
        assert!(spec_has_ngram_mod(pair) && spec_has_mtp(pair));
        assert!(spec_has_ngram_mod(place_of("ngram-mod")));
        assert!(!spec_has_mtp(place_of("ngram-mod")));
        assert!(!spec_has_ngram_mod(place_of("draft-mtp")));
        assert!(spec_has_mtp(place_of("draft-mtp")));

        let settings = ModelSettings {
            spec_index: pair,
            draft_tokens: 6,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &settings,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--spec-type"), "ngram-mod,draft-mtp");
        assert_eq!(find_flag(&args, "--spec-draft-n-max"), "6");

        let settings = ModelSettings {
            spec_index: flash,
            draft_model: String::from("/models/dflash.gguf"),
            ngram_match: 24,
            ..Default::default()
        };
        let args = build_args(std::path::Path::new(""), &model(), &settings, &[], 8080, true, &mut notes);
        assert_eq!(find_flag(&args, "--spec-type"), "ngram-mod,draft-dflash");
        assert_eq!(find_flag(&args, "--spec-draft-model"), "/models/dflash.gguf");
        assert_eq!(find_flag(&args, "--spec-ngram-mod-n-match"), "24");
    }

    // The three numbers ngram-mod is given reach the server with a choice that requests
    // ngram-mod, and with that choice only. 0 in a field keeps the number the server is on.
    #[test]
    fn the_numbers_of_ngram_mod_reach_the_server_it_is_asked_for() {
        let asked = ModelSettings {
            spec_index: place_of("ngram-mod"),
            ngram_match: 24,
            ngram_max: 64,
            ngram_min: 48,
            ..Default::default()
        };
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &asked,
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--spec-ngram-mod-n-match"), "24");
        assert_eq!(find_flag(&args, "--spec-ngram-mod-n-max"), "64");
        assert_eq!(find_flag(&args, "--spec-ngram-mod-n-min"), "48");
        // The numbers of a way of guessing the server was not requested stay away, and so does
        // all of them with 0 in the field.
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings {
                spec_index: place_of("draft-mtp"),
                ngram_match: 24,
                ngram_max: 64,
                ngram_min: 48,
                ..Default::default()
            },
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a.starts_with("--spec-ngram-mod")));
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &model(),
            &ModelSettings {
                spec_index: place_of("ngram-mod"),
                ..Default::default()
            },
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a.starts_with("--spec-ngram-mod")));
        // The numbers of the settings that were written before these fields existed are the
        // numbers of the server, which is 0 in each field.
        assert_eq!(ModelSettings::default().ngram_match, 0);
        assert_eq!(ModelSettings::default().ngram_max, 0);
        assert_eq!(ModelSettings::default().ngram_min, 0);
    }

    // The header of a model is searched for where the files of the model remain, and is never
    // the file of the model itself.
    #[test]
    fn the_mtp_head_of_a_model_is_found_beside_it() {
        let root = std::env::temp_dir().join("an-llama-mtp-check");
        let _ = fs::remove_dir_all(&root);
        let inner = root.join("Qwen3.5-9B");
        fs::create_dir_all(&inner).expect("the directory of the model is created");
        let target = inner.join("Qwen3.5-9B-Q4_K_M.gguf");
        fs::write(&target, b"x").expect("the model stands");
        let head = inner.join("Qwen3.5-9B-MTP-Q4_K_M.gguf");
        fs::write(&head, b"x").expect("the head stands");
        fs::write(inner.join("Qwen3.5-9B-mmproj-f16.gguf"), b"x").expect("the projector stands");
        assert_eq!(
            find_mtp(&target).expect("the header is with the model"),
            head
        );
        // A model whose own name carries the word for the header is not a header of itself: it
        // is not proposed back as its own header.
        let named = inner.join("Gemma-4-12B-MTP-QAT.gguf");
        fs::write(&named, b"x").expect("another model stands");
        assert_ne!(find_mtp(&named).unwrap(), named);
        // A model with no header beside it has none.
        let alone = root.join("Alone.gguf");
        fs::write(&alone, b"x").expect("a model alone stands");
        assert!(find_mtp(&alone).is_none(), "no header is in the folder");
        let _ = fs::remove_dir_all(&root);
    }

    // An MTP head is not in the list of models. A full model with the word in its name is.
    #[test]
    fn an_mtp_head_is_not_listed_as_a_model() {
        // A GGUF header with no keys and one tensor of the given name.
        let gguf = |tensor: &str| {
            let mut file = b"GGUF".to_vec();
            file.extend(3u32.to_le_bytes());
            file.extend(1u64.to_le_bytes());
            file.extend(0u64.to_le_bytes());
            file.extend((tensor.len() as u64).to_le_bytes());
            file.extend(tensor.as_bytes());
            file.extend(0u32.to_le_bytes());
            file.extend(0u32.to_le_bytes());
            file.extend(0u64.to_le_bytes());
            file.resize(128, 0);
            file
        };
        let root = std::env::temp_dir().join("an-llama-mtp-list");
        let _ = fs::remove_dir_all(&root);
        let inner = root.join("Qwen");
        fs::create_dir_all(&inner).expect("the directory of the model is created");
        fs::write(inner.join("Qwen-Q4.gguf"), gguf("blk.0.attn.weight")).unwrap();
        fs::write(inner.join("mtp-Qwen-Q8.gguf"), b"x").unwrap();
        fs::write(inner.join("Qwen-MTP-Q8.gguf"), gguf("blk.40.attn.weight")).unwrap();
        fs::write(root.join("Whole-MTP-Q4.gguf"), gguf("blk.0.attn.weight")).unwrap();
        let names: Vec<String> = list_models(&root).into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["Qwen", "Whole-MTP-Q4"]);
        let _ = fs::remove_dir_all(&root);
    }

    // With a choice that requests the header of the model, and no file named by the user, the
    // header found beside the model goes to the server, and is informed in the notes. A file of
    // the user is above it, and a choice that requests no header is given nothing.
    #[test]
    fn the_head_of_the_model_goes_to_the_server_when_mtp_is_asked_for() {
        let root = std::env::temp_dir().join("an-llama-mtp-args");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("the directory of the model is created");
        let target = root.join("Qwen3.5-9B-Q4_K_M.gguf");
        fs::write(&target, b"x").expect("the model stands");
        let head = root.join("Qwen3.5-9B-MTP.gguf");
        fs::write(&head, b"x").expect("the head stands");
        let with_head = ModelInfo {
            path: target.clone(),
            name: String::from("Qwen3.5-9B-Q4_K_M"),
            kind: "GGUF",
        };
        let pair = place_of("ngram-mod + MTP");

        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &with_head,
            &ModelSettings {
                spec_index: pair,
                ..Default::default()
            },
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(
            find_flag(&args, "--spec-draft-model"),
            head.display().to_string()
        );
        assert!(
            notes.iter().any(|one| one.contains("MTP header")),
            "{:?}",
            notes
        );
        // The file the user named is above the header that was found.
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &with_head,
            &ModelSettings {
                spec_index: pair,
                draft_model: String::from("/models/other.gguf"),
                ..Default::default()
            },
            &[],
            8080,
            true,
            &mut notes,
        );
        assert_eq!(find_flag(&args, "--spec-draft-model"), "/models/other.gguf");
        assert!(!notes.iter().any(|one| one.contains("MTP header")));
        // A way of guessing that needs no file is given none, though a header is in the folder.
        let mut notes = Vec::new();
        let args = build_args(
            std::path::Path::new(""),
            &with_head,
            &ModelSettings {
                spec_index: place_of("ngram-mod"),
                ..Default::default()
            },
            &[],
            8080,
            true,
            &mut notes,
        );
        assert!(!args.iter().any(|a| a == "--spec-draft-model"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn strata_is_sent_a_video_only_when_its_health_says_it_takes_one() {
        assert!(strata_takes_video(&json!({ "service": "strata", "images": true, "video": true })));
        assert!(!strata_takes_video(&json!({ "service": "strata", "images": true, "video": false })));
        // an older Strata has no such key and drops a video part without a word
        assert!(!strata_takes_video(&json!({ "service": "strata", "images": true })));
    }

    // The counting calls against a server that answers like Strata's: many texts in one request, a whole request in one.
    #[test]
    fn many_texts_and_a_whole_request_are_counted_by_the_server() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        std::thread::spawn(move || {
            for mut request in server.incoming_requests().take(3) {
                let mut body = String::new();
                request.as_reader().read_to_string(&mut body).unwrap();
                let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let answer = match request.url() {
                    "/tokenize" => {
                        let counts: Vec<usize> = value["contents"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().len()).collect();
                        json!({ "counts": counts })
                    }
                    "/v1/chat/completions/count_tokens" => json!({ "input_tokens": 1234 }),
                    _ => json!({}),
                };
                let _ = request.respond(tiny_http::Response::from_string(answer.to_string()).with_header(
                    "content-type: application/json".parse::<tiny_http::Header>().unwrap(),
                ));
            }
        });
        let base = format!("http://127.0.0.1:{port}");
        assert_eq!(token_counts(&base, &["abc".to_string(), "".to_string(), "hello".to_string()]), Some(vec![3, 0, 5]));
        assert_eq!(prompt_token_count(&base, &json!({ "messages": [{ "role": "user", "content": "x" }] })), Some(1234));
        assert_eq!(token_counts(&base, &[]), Some(Vec::new()));
    }
}

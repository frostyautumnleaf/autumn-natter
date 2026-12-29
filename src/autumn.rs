//! Autumn Engine: the C++/CUDA engine of the repository github.com/frostyautumnleaf/autumn-engine,
//! made for Qwen4-35B-A3B (and Qwen3.8) on NVIDIA cards, three RTX 3060 above all.
//!
//! The repository is private, so nothing of it is fetched here. The user clones it and names the
//! folder in the settings, and the engine is compiled from that folder into `engines/autumn` of
//! the data folder: the folder itself is only read. The engine is offered only when the program
//! is started with `--autumnengine`; without it no model is run on it and the pages show no trace
//! of it.
//!
//! A start is `autumn-engine serve MODEL --host 127.0.0.1 --port P` with the settings of the Model
//! tab in its own words. Like Strata it is told the sampling with every request, not at its start.

use crate::util::Real;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::config::{self, Config, GpuSplitMode, ModelSettings};
use crate::gpu::Gpu;
use crate::llama;

/// The engine word of the settings of a model that runs on Autumn Engine.
pub const ENGINE: &str = "autumn";
/// The argument of the program that offers it.
pub const FLAG: &str = "--autumnengine";
/// Its repository, for the words of the settings. Never fetched: it is private.
pub const REPOSITORY: &str = "github.com/frostyautumnleaf/autumn-engine";

static OFFERED: AtomicBool = AtomicBool::new(false);

/// Offer the engine for this run of the program: the command line said `--autumnengine`.
pub fn offer() {
    OFFERED.store(true, Ordering::SeqCst);
}

pub fn offered() -> bool {
    OFFERED.load(Ordering::SeqCst)
}

/// Where the engine is compiled to, and what is known of that build. Always a whole path: make runs
/// in the folder of the clone, so a data folder given as `--data-dir data` would otherwise send the
/// build into the clone.
pub fn root() -> PathBuf {
    let folder = crate::engines::root().join("autumn");
    std::path::absolute(&folder).unwrap_or(folder)
}

pub fn binary() -> PathBuf {
    root().join("autumn-engine")
}

fn record() -> PathBuf {
    root().join("built.json")
}

/// The build in the engines folder.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Built {
    /// The folder of the repository it was compiled from.
    pub repo: String,
    /// Its commit, with `+changes` when files of it differed from that commit.
    pub commit: String,
    /// The card architecture it was compiled for, as `sm_86`.
    pub arch: String,
    pub nvcc: String,
}

pub fn built() -> Option<Built> {
    let text = fs::read_to_string(record()).ok()?;
    let held: Built = serde_json::from_str(&text).ok()?;
    binary().is_file().then_some(held)
}

/// Why the folder named in the settings is no clone of the engine, or nothing when it is one.
pub fn repo_problem(dir: &str) -> Option<String> {
    let dir = dir.trim();
    if dir.is_empty() {
        return Some("No folder of the Autumn Engine repository is set".into());
    }
    let place = Path::new(dir);
    if !place.is_dir() {
        return Some(format!("{dir} is not a folder"));
    }
    for need in ["Makefile", "src/main.cu", "src/server.cuh"] {
        if !place.join(need).is_file() {
            return Some(format!("{dir} is not a clone of autumn-engine: it has no {need}"));
        }
    }
    None
}

// The newest change of the files the engine is compiled from.
fn sources_changed(dir: &Path) -> Option<SystemTime> {
    let mut newest = fs::metadata(dir.join("Makefile")).and_then(|m| m.modified()).ok();
    for entry in fs::read_dir(dir.join("src")).ok()?.flatten() {
        if let Ok(when) = entry.metadata().and_then(|m| m.modified()) {
            newest = Some(newest.map_or(when, |n| n.max(when)));
        }
    }
    newest
}

fn same_folder(a: &str, b: &str) -> bool {
    let real = |p: &str| Path::new(p.trim()).real().unwrap_or_else(|_| PathBuf::from(p.trim()));
    real(a) == real(b)
}

/// Why the build is behind the folder of the settings: it came from another folder, or files of the
/// folder changed since. Nothing when it is current.
pub fn behind(cfg: &Config, built: &Built) -> Option<&'static str> {
    let dir = cfg.autumn_engine_dir.trim();
    if dir.is_empty() {
        return None;
    }
    if !same_folder(&built.repo, dir) {
        return Some("It was compiled from another folder than the one set here: build it again");
    }
    let made = fs::metadata(binary()).and_then(|m| m.modified()).ok()?;
    sources_changed(Path::new(dir))
        .is_some_and(|changed| changed > made)
        .then_some("Files of the repository changed since it was compiled: build it again")
}

/// The CUDA compiler: on the path, else the newest toolkit under /usr/local or /opt.
pub fn find_nvcc() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        if let Some(found) = std::env::split_paths(&paths).map(|dir| dir.join("nvcc")).find(|p| p.is_file()) {
            return Some(found);
        }
    }
    let mut found: Vec<PathBuf> = ["/usr/local", "/opt"]
        .iter()
        .flat_map(|place| fs::read_dir(place).into_iter().flatten().flatten())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("cuda"))
        .map(|entry| entry.path().join("bin/nvcc"))
        .filter(|path| path.is_file())
        .collect();
    // `cuda-13.5` before `cuda-12.8`; a plain `cuda` link last.
    found.sort_by_key(|path| std::cmp::Reverse(version_of(path)));
    found.into_iter().next()
}

fn version_of(nvcc: &Path) -> Vec<u32> {
    let name = nvcc.ancestors().nth(2).and_then(|dir| dir.file_name()).map(|n| n.to_string_lossy().to_string());
    name.unwrap_or_default()
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// The architecture to compile for: the oldest NVIDIA card of the computer, as `sm_86`. A newer
/// card runs that build too. Asked of nvidia-smi once a run of the program.
pub fn card_arch() -> Option<String> {
    static ARCH: OnceLock<Option<String>> = OnceLock::new();
    ARCH.get_or_init(|| {
        let out = Command::new("nvidia-smi")
            .args(["--query-gpu=compute_cap", "--format=csv,noheader"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        arch_of(&String::from_utf8_lossy(&out.stdout))
    })
    .clone()
}

fn arch_of(listing: &str) -> Option<String> {
    listing
        .lines()
        .filter_map(|line| {
            let (major, minor) = line.trim().split_once('.')?;
            Some((major.trim().parse::<u32>().ok()?, minor.trim().parse::<u32>().ok()?))
        })
        .min()
        .map(|(major, minor)| format!("sm_{major}{minor}"))
}

/// What the build needs of the computer that is missing, in words; nothing when all is there.
pub fn needs() -> Option<String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Some("Autumn Engine is built on Linux x86_64 only".into());
    }
    if card_arch().is_none() {
        return Some("Autumn Engine needs an NVIDIA graphics card".into());
    }
    let mut missing = Vec::new();
    if !crate::engines::on_path("make") {
        missing.push("make");
    }
    if find_nvcc().is_none() {
        missing.push("the NVIDIA CUDA toolkit (nvcc)");
    }
    (!missing.is_empty()).then(|| format!("Install these first, then try again: {}", missing.join(", ")))
}

fn git_commit(dir: &Path) -> String {
    let run = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let Some(commit) = run(&["rev-parse", "--short=12", "HEAD"]) else {
        return "not a git checkout".into();
    };
    match run(&["status", "--porcelain", "--untracked-files=no"]) {
        Some(changes) if !changes.is_empty() => format!("{commit}+changes"),
        _ => commit,
    }
}

/// The arguments of `make` for a build into `out`.
pub fn make_args(dir: &Path, nvcc: &Path, arch: &str, out: &Path) -> Vec<String> {
    vec![
        "-C".into(),
        dir.display().to_string(),
        format!("NVCC={}", nvcc.display()),
        format!("ARCH={arch}"),
        format!("OUT={}", out.display()),
    ]
}

/// Compile the engine from the folder into the engines folder. A run of the installations
/// (`engines::begin`) holds the place while it goes; the binary that runs is replaced only once
/// the new one is whole, so a model on it keeps running.
pub fn build(dir: String) -> Result<(), String> {
    use crate::engines::{phase, say, step};
    phase("Checking what the build needs");
    if let Some(why) = repo_problem(&dir) {
        return Err(why);
    }
    if let Some(why) = needs() {
        return Err(why);
    }
    let nvcc = find_nvcc().ok_or("The NVIDIA CUDA toolkit (nvcc) was not found")?;
    let arch = card_arch().ok_or("No NVIDIA graphics card was found")?;
    let source = PathBuf::from(dir.trim());
    fs::create_dir_all(root()).map_err(|problem| format!("{} cannot be made: {problem}", root().display()))?;
    let out = root().join("autumn-engine.new");
    let _ = fs::remove_file(&out);
    say(&format!("nvcc: {}", nvcc.display()));
    phase(&format!("Compiling for {arch}. This takes two to five minutes"));
    let mut make = Command::new("make");
    make.args(make_args(&source, &nvcc, &arch, &out));
    step(make, "make")?;
    if !out.is_file() {
        return Err("make made no engine where it was asked: this clone is older than the build Natter asks for \
                    (its Makefile needs ARCH and OUT). Update the clone, then build again"
            .into());
    }
    fs::rename(&out, binary()).map_err(|problem| format!("The new engine could not be put in place: {problem}"))?;
    let made = Built {
        repo: source.display().to_string(),
        commit: git_commit(&source),
        arch,
        nvcc: nvcc.display().to_string(),
    };
    let text = serde_json::to_string_pretty(&made).map_err(|problem| problem.to_string())?;
    fs::write(record(), text).map_err(|problem| format!("{} cannot be written: {problem}", record().display()))?;
    say(&format!("built {} from {} ({})", binary().display(), made.repo, made.commit));
    Ok(())
}

/// The engine in the settings and the pages.
pub fn status(cfg: &Config) -> Value {
    if !offered() {
        return json!({ "offered": false });
    }
    let built = built();
    json!({
        "offered": true,
        "repository": REPOSITORY,
        "dir": cfg.autumn_engine_dir,
        "problem": repo_problem(&cfg.autumn_engine_dir),
        "needs": needs(),
        "behind": built.as_ref().and_then(|made| behind(cfg, made)),
        "built": built,
        "folder": root().display().to_string(),
    })
}

/// Why a model set to run on Autumn Engine cannot run, in words for the user; nothing when it can.
pub fn not_ready() -> Option<&'static str> {
    if !offered() {
        return Some(
            "This model is set to run on Autumn Engine, which is offered only when Natter is started with \
             --autumnengine. Start it that way, or choose another engine in the Model tab",
        );
    }
    built().is_none().then_some(
        "Autumn Engine is not built. Set the folder of its repository under Program in the settings and press Build",
    )
}

// ------------------------------------------------------------ the start

/// The most chats the engine answers at the same time.
const MOST_PARALLEL: u32 = 32;

/// The options of `autumn-engine serve`, and how many words follow each.
pub(crate) const OPTIONS: &[(&str, usize)] = &[
    ("--host", 1),
    ("--port", 1),
    ("-c", 1),
    ("--ctx-size", 1),
    ("--mtp", 1),
    ("--no-mtp", 0),
    ("--draft", 1),
    ("--draft-sampling", 1),
    ("--draft-min-p-sampling", 1),
    ("--draft-min-p", 1),
    ("--ngram", 1),
    ("--alias", 1),
    ("--api-key", 1),
    ("--effort", 1),
    (OFFLOAD_TABLE, 0),
    (LOAD_MODE, 1),
    ("-lm", 1),
    ("--ram-budget", 1),
    ("--chat-template", 1),
    ("--chat-template-file", 1),
    ("--temp", 1),
    ("--top-p", 1),
    ("--top-k", 1),
    ("--min-p", 1),
    ("--seed", 1),
    ("--snapshots", 1),
    ("--parallel", 1),
    ("-np", 1),
    ("--max-queue", 1),
    ("--rebalance", 1),
    ("--no-rebalance", 0),
    ("--profile", 1),
    ("--mmproj", 1),
    ("--no-mmproj", 0),
    ("--vision-card", 1),
    ("--vision-cards", 1),
    ("--image-min-tokens", 1),
    ("--image-max-tokens", 1),
    ("--allow-files", 0),
    ("--loop-adapter", 1),
    ("--loop-passes", 1),
    ("--loop-coda", 1),
    ("--lora", 1),
    ("--lora-scaled", 2),
    ("--reasoning-budget", 1),
    ("--kv-initial", 1),
];

/// What a start of the engine is given for a model with its settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub args: Vec<String>,
    /// The cards it may use, when the settings leave some out.
    pub env: Vec<(String, String)>,
    /// The fields every chat request carries.
    pub request: Map<String, Value>,
    pub notes: Vec<String>,
    /// The extra arguments that were not passed, as typed: options of llama.cpp the engine does not have.
    pub left_out: Vec<String>,
}

// Asked for unless the settings say otherwise, so an engine built before it had the option has to do without.
const OFFLOAD_TABLE: &str = "--offload-ngram-table";
// Given when the Model tab names a load mode of its own.
const LOAD_MODE: &str = "--load-mode";

impl Ask {
    /// For the engine at `binary`, which may be older than this program: what it cannot know is taken out and said.
    pub fn for_build(mut self, binary: &Path) -> Ask {
        let knows = |option: &str| {
            std::fs::read(binary).map_or(true, |held| held.windows(option.len()).any(|part| part == option.as_bytes()))
        };
        if self.args.iter().any(|arg| arg == OFFLOAD_TABLE) && !knows(OFFLOAD_TABLE) {
            self.args.retain(|arg| arg != OFFLOAD_TABLE);
            self.notes.push(
                "This build of Autumn Engine is from before it could leave the n-gram table on the disk, so the table is held in \
                 memory. Build it again from newer sources to change that"
                    .into(),
            );
        }
        if let Some(at) = self.args.iter().position(|arg| arg == LOAD_MODE).filter(|_| !knows(LOAD_MODE)) {
            self.args.drain(at..(at + 2).min(self.args.len()));
            self.notes.push(
                "This build of Autumn Engine is from before it had load modes, so the one of the Model tab is not applied. Build \
                 it again from newer sources to change that"
                    .into(),
            );
        }
        self
    }
}

// A word that stands for a value and not an option: it does not start with a dash, or it is a number.
fn is_value(word: &str) -> bool {
    !word.starts_with('-') || word.parse::<f64>().is_ok()
}

/// The extra arguments the engine knows, passed as they are, and the rest left out with their values.
pub fn sort_extra(text: &str) -> (Vec<String>, Vec<String>) {
    let words = crate::util::split_args(text);
    let (mut kept, mut left) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at < words.len() {
        let word = &words[at];
        at += 1;
        // `--name=value` is one word of two.
        let (name, inline) = match word.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (word.as_str(), None),
        };
        match OPTIONS.iter().find(|(known, _)| *known == name) {
            // llama.cpp also takes the name of one of its own templates here (`chatml`); the engine takes the text of one.
            Some(_) if name == "--chat-template" && !inline.or(words.get(at).map(String::as_str)).unwrap_or("").contains('{') => {
                let value = if inline.is_none() { words.get(at).filter(|next| is_value(next)) } else { None };
                at += usize::from(value.is_some());
                left.push(value.map_or_else(|| word.clone(), |value| format!("{word} {value}")));
            }
            Some((_, takes)) => {
                kept.push(name.to_string());
                let mut wanted = *takes;
                if let Some(value) = inline {
                    if wanted > 0 {
                        kept.push(value.to_string());
                        wanted -= 1;
                    }
                }
                for _ in 0..wanted {
                    if let Some(value) = words.get(at) {
                        kept.push(value.clone());
                        at += 1;
                    }
                }
            }
            None => {
                let mut one = word.clone();
                if word.starts_with('-') && inline.is_none() {
                    while words.get(at).is_some_and(|next| is_value(next)) {
                        one.push(' ');
                        one.push_str(&words[at]);
                        at += 1;
                    }
                }
                left.push(one);
            }
        }
    }
    (kept, left)
}

fn card_list(cards: &[Gpu]) -> Option<Result<String, ()>> {
    let offload: Vec<&Gpu> = cards.iter().filter(|card| card.is_offload).collect();
    if offload.iter().all(|card| card.enabled) {
        return None;
    }
    let chosen: Vec<String> = offload
        .iter()
        .filter(|card| card.enabled)
        .filter_map(|card| card.device.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok())
        .map(|n| n.to_string())
        .collect();
    Some(if chosen.is_empty() { Err(()) } else { Ok(chosen.join(",")) })
}

/// The start of the engine for a model: `projector` is the picture reader beside it, when there is one.
pub fn ask(model: &Path, settings: &ModelSettings, cards: &[Gpu], projector: Option<&Path>, port: u16) -> Ask {
    let mut made = Ask {
        args: vec![
            "serve".into(),
            model.display().to_string(),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            port.to_string(),
        ],
        ..Ask::default()
    };
    if !settings.send_default_args {
        // A command line of the user's own: the extra arguments go as they are.
        made.notes.push(
            "The default arguments are off, so Autumn Engine is given only the model, the address and the port, \
             and the extra arguments as they are"
                .into(),
        );
        made.args.extend(crate::util::split_args(&settings.extra_args));
        return made;
    }
    let args = &mut made.args;
    if settings.ctx_size > 0 {
        args.extend(["-c".into(), settings.ctx_size.to_string()]);
    }
    // Each of the chats answered at the same time has a context of that size.
    if settings.parallel > 1 {
        args.extend(["--parallel".into(), settings.parallel.min(MOST_PARALLEL).to_string()]);
    }
    // The user's own chat template, changed as for llama.cpp when it takes system messages only at the head of a chat:
    // a tool that is switched on in the middle of one is told in such a message.
    let template = settings.chat_template.trim();
    if !template.is_empty() {
        args.extend(["--chat-template".into(), llama::late_system_template(template).unwrap_or_else(|| template.to_string())]);
    }
    // The n-gram or lookup table of a model that has one, read from the disk as it is needed.
    if config::one_of(&settings.autumn_table_offload, config::AUTUMN_TABLE_OFFLOAD) == "on" {
        args.push(OFFLOAD_TABLE.into());
    }
    // Where the parts beside the cards are kept; without the argument the engine chooses by the memory there is.
    let load = config::one_of(&settings.autumn_load_mode, config::AUTUMN_LOAD_MODES);
    if load != config::AUTUMN_LOAD_MODES[0] {
        args.extend([LOAD_MODE.into(), load.to_string()]);
    }
    let adapter = settings.loop_adapter.trim();
    if !adapter.is_empty() {
        args.extend(["--loop-adapter".into(), adapter.to_string()]);
    }
    // Guessing ahead: the model's own MTP block (or the file named), and words found again in the conversation.
    let kinds: Vec<&str> = llama::spec_value(settings.spec_index).split(',').collect();
    if kinds.contains(&"draft-mtp") {
        let named = settings.draft_model.trim();
        if !named.is_empty() {
            args.extend(["--mtp".into(), named.to_string()]);
        }
        args.extend(["--draft".into(), settings.draft_tokens.max(1).to_string()]);
    } else {
        args.push("--no-mtp".into());
    }
    if !kinds.iter().any(|kind| kind.starts_with("ngram")) {
        args.extend(["--ngram".into(), "0".into()]);
    } else if settings.ngram_max > 0 {
        args.extend(["--ngram".into(), settings.ngram_max.to_string()]);
    }
    if settings.vision {
        match projector {
            Some(file) => {
                args.extend(["--mmproj".into(), file.display().to_string()]);
                if settings.image_min_tokens > 0 {
                    args.extend(["--image-min-tokens".into(), settings.image_min_tokens.to_string()]);
                }
                if settings.image_max_tokens > 0 {
                    args.extend(["--image-max-tokens".into(), settings.image_max_tokens.to_string()]);
                }
            }
            None => {
                args.push("--no-mmproj".into());
                made.notes.push("No vision projector file is beside the model, so pictures are off".into());
            }
        }
    } else {
        args.push("--no-mmproj".into());
    }
    // An evaluation chat has to be repeatable: the experts stay where they are put, and the seed goes with every request.
    if settings.evaluation.is_some() {
        args.push("--no-rebalance".into());
    }
    match card_list(cards) {
        Some(Ok(list)) => made.env.push(("CUDA_VISIBLE_DEVICES".into(), list)),
        Some(Err(())) => made.notes.push("Autumn Engine needs a graphics card, so the choice of none is not applied".into()),
        None => {}
    }
    made.request = crate::strata_args::request_fields(settings);
    if let Some(seed) = settings.evaluation {
        made.request.insert("seed".into(), json!(seed));
    }

    let first = ModelSettings::default();
    let mut missing = Vec::new();
    let kv = llama::KV_TYPES[settings.kv_index.min(llama::KV_TYPES.len() - 1)];
    if kv != "f16" {
        missing.push("the KV cache type (it is kept in f16)");
    }
    if settings.batch_size != first.batch_size || settings.ubatch_size != first.ubatch_size {
        missing.push("the batch sizes");
    }
    if settings.split_mode != GpuSplitMode::Layer {
        missing.push("the split mode");
    }
    if settings.mmproj_cpu && settings.vision {
        missing.push("pictures read on the processor (they are read on the cards)");
    }
    if !settings.reasoning_message.trim().is_empty() {
        missing.push("reasoning budget message");
    }
    if kinds.iter().any(|k| matches!(*k, "draft-simple" | "draft-eagle3" | "draft-dflash" | "draft-dspark")) {
        missing.push("this kind of speculative decoding");
    }
    if !missing.is_empty() {
        made.notes.push(format!("Autumn Engine has nothing like these, so they are not applied: {}", missing.join(", ")));
    }
    // The extra arguments come last, so they win over the tab. Those of llama.cpp the engine does not know would stop
    // its start, so they are left out.
    let (kept, left) = sort_extra(&settings.extra_args);
    made.args.extend(kept);
    if !left.is_empty() {
        made.notes.push(format!(
            "Extra arguments Autumn Engine does not know are left out: {}",
            left.join(", ")
        ));
    }
    made.left_out = left;
    made
}

/// The command line of a start, for the Model tab.
pub fn preview(ask: &Ask) -> String {
    let mut line = String::from("autumn-engine");
    for (name, value) in &ask.env {
        line = format!("{name}={value} {line}");
    }
    for arg in &ask.args {
        line.push(' ');
        if arg.contains(' ') {
            line.push_str(&format!("\"{arg}\""));
        } else {
            line.push_str(arg);
        }
    }
    let mut text = line.replace("--port 0", "--port <free>");
    if !ask.request.is_empty() {
        let fields: Vec<String> = ask.request.iter().map(|(name, value)| format!("{name}={value}")).collect();
        text.push_str(&format!("\nSent with every request: {}", fields.join(" ")));
    }
    for note in &ask.notes {
        text.push('\n');
        text.push_str(note);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(device: &str, enabled: bool) -> Gpu {
        Gpu { device: device.into(), name: "RTX 3060".into(), memory_mb: 12288, enabled, is_offload: true }
    }

    // Natter's settings of the Swift model on the three cards, with its extra arguments of llama.cpp.
    fn swift() -> ModelSettings {
        ModelSettings {
            ctx_size: 524288,
            kv_index: 1,
            spec_index: llama::SPEC_TYPES.iter().position(|(name, _)| *name == "ngram-mod + MTP").unwrap(),
            draft_tokens: 2,
            vision: true,
            temperature: 1.0,
            top_p: 0.95,
            top_k: 20,
            reasoning_budget: 4096,
            image_min_tokens: 1024,
            image_max_tokens: 4096,
            loop_adapter: "/m/Qwen4-35B-A3B-Loop.safetensors".into(),
            extra_args: "--cpu-range 16-31 --cpu-strict 1 -t 16 -tb 16 -dev CUDA2,CUDA1,CUDA0 --main-gpu 2".into(),
            ..ModelSettings::default()
        }
    }

    #[test]
    fn a_start_is_the_settings_in_the_words_of_the_engine() {
        let cards = [card("CUDA0", true), card("CUDA1", true), card("CUDA2", true)];
        let made = ask(Path::new("/m/Swift.gguf"), &swift(), &cards, Some(Path::new("/m/mmproj.gguf")), 4321);
        assert_eq!(
            made.args.join(" "),
            "serve /m/Swift.gguf --host 127.0.0.1 --port 4321 -c 524288 --offload-ngram-table --loop-adapter /m/Qwen4-35B-A3B-Loop.safetensors \
             --draft 2 --mmproj /m/mmproj.gguf --image-min-tokens 1024 --image-max-tokens 4096"
        );
        assert!(made.env.is_empty());
        assert_eq!(made.request["temperature"], json!(1.0));
        assert_eq!(made.request["top_k"], json!(20));
        assert_eq!(made.request["reasoning_budget_tokens"], json!(4096));
        assert_eq!(
            made.left_out,
            ["--cpu-range 16-31", "--cpu-strict 1", "-t 16", "-tb 16", "-dev CUDA2,CUDA1,CUDA0", "--main-gpu 2"]
        );
        assert!(made.notes.iter().any(|note| note.contains("--cpu-range 16-31")));
    }

    #[test]
    fn the_extra_arguments_the_engine_knows_go_as_they_are() {
        let (kept, left) = sort_extra("--lora a.gguf --lora-scaled 'b c.gguf' 0.5 --no-rebalance -fa on --temp=0.6 --top-k -1");
        assert_eq!(kept, ["--lora", "a.gguf", "--lora-scaled", "b c.gguf", "0.5", "--no-rebalance", "--temp", "0.6", "--top-k", "-1"]);
        assert_eq!(left, ["-fa on"]);
    }

    #[test]
    fn the_table_stays_on_the_disk_unless_said_otherwise() {
        let of = |settings: &ModelSettings| ask(Path::new("/m/a.gguf"), settings, &[], None, 1);
        let has = |made: &Ask| made.args.iter().filter(|arg| *arg == OFFLOAD_TABLE).count();
        let made = of(&ModelSettings::default());
        assert_eq!(has(&made), 1);
        assert_eq!(has(&of(&ModelSettings { autumn_table_offload: "off".into(), ..ModelSettings::default() })), 0);
        // An engine that was built before it had the option is not given it.
        let folder = std::env::temp_dir().join(format!("natter-autumn-build-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (old, new) = (folder.join("old"), folder.join("new"));
        std::fs::write(&old, b"\x7fELF --chat-template").unwrap();
        std::fs::write(&new, b"\x7fELF\0--offload-ngram-table\0").unwrap();
        assert_eq!((has(&made.clone().for_build(&new)), has(&made.clone().for_build(&old))), (1, 0));
        assert!(made.for_build(&old).notes.iter().any(|note| note.contains("Build it again")));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_load_mode_is_passed_when_one_is_chosen() {
        let of = |settings: &ModelSettings| ask(Path::new("/m/a.gguf"), settings, &[], None, 1);
        let mode = |made: &Ask| made.args.iter().position(|arg| arg == LOAD_MODE).map(|at| made.args[at + 1].clone());
        // The engine chooses by itself, and what is set for llama.cpp is not its business.
        assert_eq!(mode(&of(&ModelSettings { load_index: 4, ..ModelSettings::default() })), None);
        let made = of(&ModelSettings { autumn_load_mode: "dio".into(), ..ModelSettings::default() });
        assert_eq!(mode(&made).as_deref(), Some("dio"));
        assert!(!made.notes.iter().any(|note| note.contains("load mode")));
        assert_eq!(mode(&of(&ModelSettings { autumn_load_mode: "nonsense".into(), ..ModelSettings::default() })), None);
        // An engine that was built before it had the option is not given it, nor its value.
        let folder = std::env::temp_dir().join(format!("natter-autumn-load-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let old = folder.join("old");
        std::fs::write(&old, b"\x7fELF --offload-ngram-table").unwrap();
        let without = made.clone().for_build(&old);
        assert!(!without.args.iter().any(|arg| arg == LOAD_MODE || arg == "dio"));
        assert!(without.notes.iter().any(|note| note.contains("load modes")));
        std::fs::remove_dir_all(&folder).unwrap();
        // One among the extra arguments goes along, under either name.
        let (kept, left) = sort_extra("-lm dio --ram-budget 40");
        assert_eq!((kept.join(" ").as_str(), left.len()), ("-lm dio --ram-budget 40", 0));
    }

    #[test]
    fn a_chat_template_of_ones_own_goes_along() {
        let of = |settings: &ModelSettings| ask(Path::new("/m/a.gguf"), settings, &[], None, 1);
        let holds = |made: &Ask, text: &str| made.args.windows(2).any(|pair| pair[0] == "--chat-template" && pair[1] == text);
        let template = "{% for m in messages %}{{ m.content }}{% endfor %}";
        let made = of(&ModelSettings { chat_template: format!("  {template}\n"), ..ModelSettings::default() });
        assert!(holds(&made, template));
        assert!(!made.notes.iter().any(|note| note.contains("template")));
        assert!(!of(&ModelSettings::default()).args.iter().any(|arg| arg.starts_with("--chat-template")));
        // One that takes a message of the system only at the head is changed, as it is for llama.cpp.
        let strict = "<|im_start|>{{- raise_exception('System message must be at the beginning.') }}";
        let made = of(&ModelSettings { chat_template: strict.into(), ..ModelSettings::default() });
        assert!(holds(&made, &llama::late_system_template(strict).unwrap()));
        // In the extra arguments the names of llama.cpp's own templates mean nothing to the engine.
        let (kept, left) = sort_extra("--chat-template chatml --seed 3 --chat-template '{{ messages }}' --chat-template-file 'my file'");
        assert_eq!(kept, ["--seed", "3", "--chat-template", "{{ messages }}", "--chat-template-file", "my file"]);
        assert_eq!(left, ["--chat-template chatml"]);
    }

    #[test]
    fn several_chats_at_once_are_asked_for() {
        let settings = ModelSettings { parallel: 4, ctx_size: 16384, ..ModelSettings::default() };
        let made = ask(Path::new("/m/a.gguf"), &settings, &[], None, 1);
        assert!(made.args.join(" ").contains("-c 16384 --parallel 4"), "{:?}", made.args);
        assert!(!made.notes.iter().any(|note| note.contains("parallel")), "{:?}", made.notes);
        let one = ask(Path::new("/m/a.gguf"), &ModelSettings::default(), &[], None, 1);
        assert!(!one.args.contains(&"--parallel".to_string()));
    }

    #[test]
    fn no_drafting_and_no_pictures_are_said_too() {
        let settings = ModelSettings { spec_index: 0, vision: false, ..ModelSettings::default() };
        let made = ask(Path::new("/m/a.gguf"), &settings, &[], None, 1);
        assert!(made.args.ends_with(&["--no-mtp".into(), "--ngram".into(), "0".into(), "--no-mmproj".into()]));
        let picky = ModelSettings { vision: true, ..settings };
        let made = ask(Path::new("/m/a.gguf"), &picky, &[], None, 1);
        assert!(made.notes.iter().any(|note| note.contains("pictures are off")));
    }

    #[test]
    fn cards_left_out_are_hidden_from_it() {
        let cards = [card("CUDA0", true), card("CUDA1", false), card("CUDA2", true)];
        let made = ask(Path::new("/m/a.gguf"), &ModelSettings::default(), &cards, None, 1);
        assert_eq!(made.env, [("CUDA_VISIBLE_DEVICES".to_string(), "0,2".to_string())]);
        let none = [card("CUDA0", false)];
        let made = ask(Path::new("/m/a.gguf"), &ModelSettings::default(), &none, None, 1);
        assert!(made.env.is_empty());
        assert!(made.notes.iter().any(|note| note.contains("needs a graphics card")));
    }

    #[test]
    fn an_evaluation_run_keeps_its_experts_and_seed() {
        let settings = ModelSettings { evaluation: Some(7), ..ModelSettings::default() };
        let made = ask(Path::new("/m/a.gguf"), &settings, &[], None, 1);
        assert!(made.args.contains(&"--no-rebalance".to_string()));
        assert_eq!(made.request["seed"], json!(7));
    }

    #[test]
    fn a_command_line_of_ones_own_goes_whole() {
        let settings = ModelSettings { send_default_args: false, extra_args: "--whatever 1".into(), ..ModelSettings::default() };
        let made = ask(Path::new("/m/a.gguf"), &settings, &[], None, 9);
        assert_eq!(made.args.join(" "), "serve /m/a.gguf --host 127.0.0.1 --port 9 --whatever 1");
        assert!(made.request.is_empty());
    }

    #[test]
    fn the_build_is_for_the_oldest_card() {
        assert_eq!(arch_of("8.6\n8.6\n8.6\n"), Some("sm_86".into()));
        assert_eq!(arch_of("12.0\n8.9\n"), Some("sm_89".into()));
        assert_eq!(arch_of(""), None);
        let args = make_args(Path::new("/r"), Path::new("/usr/local/cuda-13.5/bin/nvcc"), "sm_86", Path::new("/d/e.new"));
        assert_eq!(args, ["-C", "/r", "NVCC=/usr/local/cuda-13.5/bin/nvcc", "ARCH=sm_86", "OUT=/d/e.new"]);
    }

    #[test]
    fn a_folder_must_be_a_clone_of_the_engine() {
        assert!(repo_problem("").is_some());
        assert!(repo_problem("/nowhere/at/all").is_some());
        let dir = std::env::temp_dir().join(format!("an-autumn-{}", std::process::id()));
        fs::create_dir_all(dir.join("src")).unwrap();
        assert!(repo_problem(&dir.display().to_string()).unwrap().contains("Makefile"));
        for file in ["Makefile", "src/main.cu", "src/server.cuh"] {
            fs::write(dir.join(file), "").unwrap();
        }
        assert_eq!(repo_problem(&dir.display().to_string()), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_newest_toolkit_is_found_first() {
        assert!(version_of(Path::new("/usr/local/cuda-13.5/bin/nvcc")) > version_of(Path::new("/usr/local/cuda-12.8/bin/nvcc")));
        assert!(version_of(Path::new("/opt/cuda/bin/nvcc")).is_empty());
    }

    #[test]
    fn it_is_not_offered_without_the_flag() {
        // The flag is set by the command line alone, which no test reads.
        if !offered() {
            assert_eq!(status(&Config::default()), json!({ "offered": false }));
            assert!(not_ready().unwrap().contains(FLAG));
        }
    }

    #[test]
    fn the_build_goes_to_a_whole_path() {
        // make runs in the clone, where a path of the data folder that is not whole would point.
        assert!(root().is_absolute(), "{}", root().display());
        assert!(binary().is_absolute());
    }
}

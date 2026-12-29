//! Models of the q4_lite shape (Qwen4-35B-A3B) on Strata.
//!
//! Strata is compiled for one shape of model at a time. The engine for this one is compiled
//! beside the main one at the installation. Strata's own setup for these models writes a second
//! copy of the model and fetches weights for drafting, so Natter prepares and starts them itself,
//! as Strata's guide for the shape describes: a small pack of the model's index and tokenizer, a
//! table of experts, and a run file for Strata's server. All of it is made from the files that
//! are here; nothing is downloaded.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

use crate::engines::{self, StrataAsk, StrataStart};
use crate::strata_args::{IMAGE_MAX, IMAGE_MIN};
use crate::tether;

// The memory of the card left free of experts when the picture reader is on it (`VISION` in Strata's setup).
const READER_RESERVE_MIB: &str = "700";

/// The name of the shape, as the engine and the build of it say it.
pub const SHAPE: &str = "q4_lite";

// Run by Strata's Python, which finds the table's writer in its own sources.
const PROFILE_SCRIPT: &str = "import sys\nsys.path.insert(0, sys.argv[1])\nfrom strata_control import qwen4_family\nqwen4_family.write_uniform_profile(sys.argv[2])\n";

fn engine() -> PathBuf {
    engines::strata_terminal().join("engine-q4_lite/strata")
}

// The program that reads pictures, which stands beside its engine.
fn reader() -> PathBuf {
    engine().with_file_name("strata-vision")
}

// The model's name without the marker of a file of several.
fn stem(model: &Path) -> String {
    let name = model.file_stem().and_then(|n| n.to_str()).unwrap_or("model");
    match name.rsplit_once("-of-").and_then(|(head, _)| head.rsplit_once('-')) {
        Some((base, part)) if part.chars().all(|c| c.is_ascii_digit()) => base.to_string(),
        _ => name.to_string(),
    }
}

// The name Strata's server knows the build by.
fn model_name(model: &Path) -> String {
    let name = stem(model).to_ascii_lowercase();
    ["ud-q4_k_xl", "ud-iq4_xs", "ud-iq3_xxs"]
        .iter()
        .find(|quant| name.contains(*quant))
        .map_or_else(|| "qwen4-35b-a3b".to_string(), |quant| format!("qwen4-35b-a3b-{quant}"))
}

/// Everything of a run that follows from the settings of the model, apart from the files that
/// are prepared for it.
#[derive(Debug, Default, PartialEq)]
pub struct Run {
    /// Engine options in order, each with its value when it takes one.
    pub args: Vec<(String, Option<String>)>,
    pub parallel: u32,
    pub gpus: Vec<u32>,
    pub pictures: bool,
    /// The picture reader runs on the processor (`--vision cpu`); otherwise on the card.
    pub reader_cpu: bool,
    /// The fewest and the most tokens a picture becomes; 0 where the user set none.
    pub image_tokens: (u32, u32),
    /// The chat template the user wrote, which the server uses in place of the model's own.
    pub chat_template: Option<String>,
    /// The `STRATA_…` settings of the extra arguments, which the engine reads from its environment.
    pub env: Vec<(String, String)>,
    /// The seconds without a request after which Strata's server unloads the model.
    pub idle_unload: Option<f64>,
}

impl Run {
    fn put(&mut self, name: &str, value: Option<String>) {
        match self.args.iter_mut().find(|(held, _)| held == name) {
            Some(held) => held.1 = value,
            None => self.args.push((name.to_string(), value)),
        }
    }

    fn remove(&mut self, name: &str) {
        self.args.retain(|(held, _)| held != name);
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.args.iter().find(|(held, _)| held == name).and_then(|(_, value)| value.as_deref())
    }

    /// The options as the run file lists them.
    pub fn list(&self) -> Vec<String> {
        self.args
            .iter()
            .flat_map(|(name, value)| std::iter::once(name.clone()).chain(value.clone()))
            .collect()
    }
}

// A context as `strata launch` takes it: a number, or one of thousands as `64k`.
fn tokens(words: &str) -> Option<u64> {
    let lower = words.to_ascii_lowercase();
    match lower.strip_suffix('k') {
        Some(thousands) => thousands.parse::<u64>().ok().map(|n| n * 1024),
        None => lower.parse().ok(),
    }
}

/// What the settings come to for this engine. They are written for `strata launch`, which
/// these models do not go through, so each is put in the engine's own words.
pub fn run_of(ask: &StrataAsk) -> Run {
    let mut run = Run { parallel: 1, ..Run::default() };
    // Strata's guide for the shape, then the settings over it.
    for (name, value) in [
        ("--expert-cache", "auto"),
        ("--prefill", "4096"),
        ("--max-context", "32768"),
        ("--kv", "int8"),
        ("--spec", "2"),
        ("--vram-reserve-mib", "512"),
    ] {
        run.put(name, Some(value.into()));
    }
    run.pictures = ask.settings.pictures.is_some();
    run.reader_cpu = ask.settings.pictures == Some("cpu");
    let words = [ask.settings.options.as_slice(), ask.settings.extra.as_slice()].concat();
    let mut at = 0;
    while at < words.len() {
        let flag = words[at].as_str();
        let value = words.get(at + 1).filter(|next| !next.starts_with("--")).cloned();
        at += if value.is_some() { 2 } else { 1 };
        let Some(value) = value else { continue };
        match flag {
            "--context" => {
                if let Some(n) = tokens(&value) {
                    run.put("--max-context", Some(n.to_string()));
                }
            }
            "--parallel" => run.parallel = value.parse().unwrap_or(1).max(1),
            "--chat-template" => run.chat_template = Some(value),
            "--kv" => run.put("--kv", Some(value)),
            "--gpu" => run.gpus = value.split(',').filter_map(|n| n.trim().parse().ok()).collect(),
            "--vision" => {
                run.pictures = value != "off";
                run.reader_cpu = value == "cpu";
            }
            "--set" => {
                let (name, value) = value.split_once('=').unwrap_or((value.as_str(), "on"));
                // These two are for the server's picture reader, not for the engine.
                if name == IMAGE_MIN {
                    run.image_tokens.0 = value.parse().unwrap_or(0);
                    continue;
                }
                if name == IMAGE_MAX {
                    run.image_tokens.1 = value.parse().unwrap_or(0);
                    continue;
                }
                // Neither are these: `strata launch` puts them in the run file, and the engine stops at an
                // option it does not know.
                if name.starts_with("STRATA_") {
                    run.env.retain(|(held, _)| held != name);
                    if !matches!(value.to_ascii_lowercase().as_str(), "off" | "false" | "no" | "none") {
                        let value = if matches!(value, "" | "on" | "true" | "yes") { "1" } else { value };
                        run.env.push((name.to_string(), value.to_string()));
                    }
                    continue;
                }
                let name = format!("--{}", name.trim_start_matches("--").replace('_', "-"));
                if name == "--idle-unload" {
                    run.idle_unload = value.parse::<f64>().ok().filter(|seconds| *seconds > 0.0 && seconds.is_finite());
                    continue;
                }
                match value {
                    "off" | "false" | "no" | "none" => run.remove(&name),
                    "on" | "true" | "yes" | "" => run.put(&name, None),
                    value => run.put(&name, Some(value.to_string())),
                }
            }
            // The rest are choices of `strata launch`.
            _ => {}
        }
    }
    // The engine answers one ask at a time with the loop adapter, whatever the settings say.
    if ask.settings.loop_adapter.is_some() {
        run.parallel = 1;
    }
    // A reader on the card takes memory there: Strata's own figure is kept free for it, unless the user named one.
    let named = words.iter().any(|word| word.trim_start_matches('-').starts_with("vram-reserve-mib"));
    if run.pictures && !run.reader_cpu && !named {
        run.put("--vram-reserve-mib", Some(READER_RESERVE_MIB.into()));
    }
    // This engine does not start with a window of less than two words.
    if run.value("--spec").and_then(|n| n.parse::<u32>().ok()).is_none_or(|n| n < 2) {
        run.put("--spec", Some("2".into()));
    }
    run
}

/// Whether the draft layer is asked for, and how many words it guesses ahead.
pub fn draft_of(settings: &crate::strata_args::Translated) -> Option<u32> {
    let mut wanted = false;
    let mut ahead = None;
    let mut words = Vec::new();
    if let Some((kind, own)) = &settings.drafting {
        wanted = *kind == "mtp";
        words.extend(own);
    }
    words.extend(settings.options.iter().chain(&settings.extra));
    for pair in words.windows(2) {
        match (pair[0].as_str(), pair[1].as_str()) {
            ("--drafting", kind) => wanted = matches!(kind, "mtp" | "auto"),
            ("--mtp", word) => wanted = word != "off",
            ("--set", word) => {
                if let Some(n) = word.strip_prefix("spec=") {
                    ahead = n.parse().ok().or(ahead);
                }
            }
            _ => {}
        }
    }
    wanted.then(|| ahead.unwrap_or(3))
}

/// The files a run is made of.
pub struct Files<'a> {
    pub model: &'a Path,
    pub pack: PathBuf,
    pub profile: PathBuf,
    /// The draft layer made ready, with the words to guess ahead.
    pub mtp: Option<(PathBuf, u32)>,
    /// The picture reader and the projector of the model.
    pub vision: Option<(PathBuf, PathBuf)>,
    /// The loop adapter the user named. With it the run has no draft layer.
    pub loop_adapter: Option<PathBuf>,
}

/// The run file Strata's server is started with.
pub fn config(run: &Run, files: &Files, port: u16, lib_dirs: Vec<String>, log: &Path) -> Value {
    let word = |path: &Path| path.display().to_string();
    let mut args = vec![
        "--pack".into(),
        word(&files.pack),
        "--native".into(),
        word(files.model),
        "--expert-profile".into(),
        word(&files.profile),
    ];
    args.extend(run.list());
    // The server adds this itself and says so in its log when it is missing.
    if files.vision.is_some() {
        args.push("--vision".into());
    }
    let mut cfg = json!({
        "exe": word(&engine()),
        "args": args,
        "cwd": word(&engines::strata_terminal()),
        "tokenizer": word(&files.pack.join("tokenizer")),
        "model_name": model_name(files.model),
        "arch": "qwen4exp_q4_lite",
        "log": word(log),
        "lib_dirs": lib_dirs,
        "port": port,
        "drafting": "off",
        "effort": "high",
        "thinking": "on",
        "env": { "STRATA_NO_ARENA_THP": "1" },
    });
    for (name, value) in &run.env {
        cfg["env"][name] = json!(value);
    }
    if let Some(seconds) = run.idle_unload {
        cfg["idle_unload_s"] = json!(seconds);
    }
    if run.parallel > 1 {
        cfg["parallel"] = json!(run.parallel);
    }
    match run.gpus.as_slice() {
        [] => {}
        [one] => cfg["gpu"] = json!(one),
        many => cfg["gpu"] = json!(many),
    }
    // Strata's server turns this key into the engine's own words (`--loop-adapter` and two passes) and, with Loop on, leaves the draft
    // layer out and sends a single pass for an ask that has thinking off. The engine runs one ask at a time then.
    if let Some(adapter) = &files.loop_adapter {
        cfg["qwen4_loop"] = json!(word(adapter));
    } else if let Some((runtime, ahead)) = &files.mtp {
        cfg["qwen4_mtp"] = json!(word(runtime));
        cfg["qwen4_mtp_mode"] = json!("on");
        cfg["qwen4_mtp_spec"] = json!(ahead);
    }
    // The server reads this key (serve/server.py custom_chat_template) and uses the text in place of the model's own template.
    if let Some(text) = run.chat_template.as_deref().filter(|text| !text.trim().is_empty()) {
        cfg["chat_template"] = json!(text);
    }
    if let Some((reader, projector)) = &files.vision {
        let threads = std::thread::available_parallelism().map_or(8, |n| (n.get() / 2).max(1));
        // The reader is one program: with "gpu" it reads on the card, without it on the processor.
        // With no limit set, a picture becomes up to 4096 tokens, on the card and on the
        // processor alike.
        let (least, most) = run.image_tokens;
        let most = if most > 0 { most.max(least) } else { least.max(4096) };
        cfg["vision"] = json!({
            "exe": word(reader), "mmproj": word(projector), "model": word(files.model),
            "gpu": !run.reader_cpu, "max_tokens": most, "threads": threads,
        });
        if least > 0 {
            cfg["vision"]["min_tokens"] = json!(least);
        }
    }
    cfg
}

// One step of the preparing, which a stop ends.
fn prepare(mut command: Command, what: &str, log: &Path, cancel: Option<&AtomicBool>) -> Result<(), String> {
    let out = fs::File::create(log).map_err(|problem| problem.to_string())?;
    let err = out.try_clone().map_err(|problem| problem.to_string())?;
    command.stdin(Stdio::null()).stdout(out).stderr(err);
    // What is half prepared is made anew by the next start, which must not find this one still at work.
    let mut child = tether::spawn(&mut command, Duration::ZERO)
        .map_err(|problem| format!("{what} could not be started: {problem}"))?;
    loop {
        if let Some(status) = child.try_wait().map_err(|problem| problem.to_string())? {
            if status.success() {
                return Ok(());
            }
            let said = fs::read_to_string(log).unwrap_or_default();
            let lines: Vec<&str> = said.lines().filter(|line| !line.trim().is_empty()).collect();
            return Err(format!("{what} failed:\n{}", lines[lines.len().saturating_sub(6)..].join("\n")));
        }
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(crate::llama::STOPPED_LOAD_WORDS.to_string());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn python() -> Command {
    let mut command = Command::new(engines::strata_python());
    engines::strata_environment(&mut command);
    command.envs(engines::strata_offline());
    command
}

// The folder of CUDA libraries the engines were compiled against.
fn lib_dirs() -> Vec<String> {
    fs::read_to_string(engines::strata_terminal().join("engine/BUILD.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|build| serde_json::from_value(build["cuda_dirs"].clone()).ok())
        .unwrap_or_default()
}

/// Whether the engine of this shape was compiled.
pub fn installed() -> bool {
    engines::installed_strata().is_some_and(|held| held.shapes.iter().any(|s| s == SHAPE))
        && engine().is_file()
        && reader().is_file()
}

/// Whether the run is asked for repeatable answers, which is what an evaluation chat does, and live weights.
pub fn repeatable(ask: &StrataAsk) -> bool {
    engines::asks_repeatable(ask)
}

/// The loop adapter file the settings name, when it is there.
pub fn loop_file(ask: &StrataAsk) -> Result<Option<PathBuf>, String> {
    let Some(named) = ask.settings.loop_adapter.as_deref() else {
        return Ok(None);
    };
    let file = PathBuf::from(named);
    if file.is_file() {
        Ok(Some(file))
    } else {
        Err(format!("The loop adapter file is not there: {}", file.display()))
    }
}

// What the note says when the loop is not known to run, and the beginning of Strata's own line when it is not.
const LOOP_OFF_WORDS: &str = "Loop: NOT RUNNING";
const LOOP_UNKNOWN_WORDS: &str =
    "The loop adapter was given, but this Strata does not say whether the loop runs, so it is not confirmed. Install Strata again under Program in the settings";

/// Whether a note about the loop says that it is not running, or not confirmed.
pub fn is_loop_warning(note: &str) -> bool {
    note.starts_with(LOOP_OFF_WORDS) || note.starts_with(LOOP_UNKNOWN_WORDS)
}

/// The note for a start that was given a loop adapter, from the health answer of the server once it is ready: Strata's own line,
/// which says whether the engine reported the loop and which file it read, or a warning that an older Strata does not check.
pub fn loop_note(health: &Value) -> String {
    match health["loop"]["line"].as_str() {
        Some(line) => line.to_string(),
        None => format!("{LOOP_UNKNOWN_WORDS}. The engine's own log has a \"loop adapter loaded\" line when it read the file."),
    }
}

/// The command that starts Strata for a model of this shape, with everything it needs made
/// ready first.
pub fn start(ask: &StrataAsk, cancel: Option<&AtomicBool>) -> Result<StrataStart, String> {
    if !installed() {
        return Err("This model needs Strata's engine for its shape, which is not compiled yet. Press Install again for Strata under Program in the settings".into());
    }
    // Before anything is made ready, which takes long the first time.
    let loop_adapter = loop_file(ask)?;
    let terminal = engines::strata_terminal();
    let work = ask.data.join(SHAPE).join(stem(ask.model));
    fs::create_dir_all(&work).map_err(|problem| format!("{}: {problem}", work.display()))?;
    let log = work.join("prepare.log");
    let pack = work.join("pack");
    let packed = ["native_experts.txt", "tokenizer/vocab.json", "tokenizer/chat_template.jinja"]
        .iter()
        .all(|file| pack.join(file).is_file());
    if !packed {
        let mut command = python();
        command.arg(terminal.join("tools/iq_pack.py")).arg("--gguf").arg(ask.model);
        command.arg("--out").arg(&pack).arg("--compat-bf16");
        prepare(command, "Preparing the model", &log, cancel)?;
    }
    let profile = work.join("expert-profile-40x256.bin");
    if !profile.is_file() {
        let mut command = python();
        command.args(["-c", PROFILE_SCRIPT]).arg(&terminal).arg(&profile);
        prepare(command, "Writing the table of experts", &log, cancel)?;
    }
    let mut notes = ask.settings.notes.clone();
    if repeatable(ask) {
        notes.push("Strata starts with repeatable answers".into());
    }
    if loop_adapter.is_some() {
        notes.push("The loop adapter is on: the middle layers run twice for every word, there is no draft layer, and one ask is answered at a time".into());
    }
    // The loop adapter stands in for the draft layer: the two are not run together, so the layer is not even prepared.
    let mut mtp = None;
    if let Some(ahead) = draft_of(&ask.settings).filter(|_| loop_adapter.is_none()) {
        let named = ask.settings.draft_file.as_ref().map(PathBuf::from);
        match named.clone().or_else(|| crate::llama::find_mtp(ask.model)) {
            // A folder made ready before is what the engine takes as it is.
            Some(ready) if ready.join("dense.bin").is_file() => mtp = Some((ready, ahead)),
            Some(sidecar) if sidecar.is_file() => {
                // Each file has a folder of its own, so another file is not taken for this one.
                let runtime = work.join(format!("mtp-rt-{}", stem(&sidecar)));
                if !runtime.join("dense.bin").is_file() {
                    // Made elsewhere first, so a start that is stopped leaves no half of it.
                    let making = work.join("mtp-rt.part");
                    let _ = fs::remove_dir_all(&making);
                    let mut command = python();
                    command.arg(terminal.join("tools/mtp_qwen4_rt.py"));
                    command.arg("--gguf").arg(&sidecar).arg("--out").arg(&making);
                    prepare(command, "Preparing the draft layer", &log, cancel)?;
                    let _ = fs::remove_dir_all(&runtime);
                    fs::rename(&making, &runtime).map_err(|problem| format!("{}: {problem}", runtime.display()))?;
                }
                mtp = Some((runtime, ahead));
            }
            Some(missing) => {
                return Err(format!("The draft file is not there: {}", missing.display()));
            }
            None => notes.push(
                "Strata drafts for this model only with its MTP file beside it, or one named with -mtp, so it runs without".into(),
            ),
        }
    }
    let run = run_of(ask);
    let mut vision = None;
    if run.pictures {
        match crate::llama::find_mmproj(ask.model) {
            Some(projector) => vision = Some((reader(), projector)),
            None => notes.push("Pictures are off: the projector file is not beside the model".into()),
        }
    }
    let files = Files { model: ask.model, pack, profile, mtp, vision, loop_adapter };
    let mut cfg = config(&run, &files, ask.port, lib_dirs(), &work.join("engine.log"));
    // This engine takes the switch for repeatable answers from the environment: it is set for the run of an evaluation
    // chat and only for that one.
    let repeatable = repeatable(ask);
    if repeatable {
        cfg["env"]["STRATA_DETERMINISTIC"] = json!("1");
    }
    // The tier of experts the PCIe share fills is asked for here too, for the engine of this shape does not set it itself.
    let fetch = engines::adapt_fetch_for(repeatable);
    if let Some(value) = fetch {
        cfg["env"]["STRATA_ADAPT_FETCH"] = json!(value);
    }
    let run_file = work.join("run.json");
    let text = serde_json::to_string_pretty(&cfg).map_err(|problem| problem.to_string())?;
    engines::write_atomic(&run_file, &text)?;
    let script = engines::write_supervisor()?;
    let mut command = Command::new(engines::strata_python());
    command.arg("-I").arg("-u").arg(script).arg("--run");
    // The server is not run with `-I`: it takes its own parts from the folder it stands in.
    command.arg(engines::strata_python()).arg("-u").arg(terminal.join("serve/server.py"));
    command.args(["--engine", "strata", "--config"]).arg(&run_file);
    command.arg("--port").arg(ask.port.to_string());
    engines::strata_environment(&mut command);
    command.envs(engines::strata_offline());
    if repeatable {
        command.env("STRATA_DETERMINISTIC", "1");
    } else {
        command.env_remove("STRATA_DETERMINISTIC");
    }
    if let Some(value) = fetch {
        command.env("STRATA_ADAPT_FETCH", value);
    }
    command.env("STRATA_NO_ACQUIRE", "1");
    command.env("PYTHONUNBUFFERED", "1");
    Ok(StrataStart { command, notes })
}

/// What the settings come to, in one line, for the command preview. Nothing is prepared.
pub fn preview(ask: &StrataAsk) -> String {
    let run = run_of(ask);
    let mut line = format!("strata server, q4_lite engine: --native {} ", ask.model.display());
    line.push_str(&run.list().join(" "));
    if run.parallel > 1 {
        line.push_str(&format!(" --parallel {}", run.parallel));
    }
    if run.pictures {
        line.push_str(if run.reader_cpu { " (pictures on, read on the processor)" } else { " (pictures on, read on the card)" });
    }
    if let Some(adapter) = &ask.settings.loop_adapter {
        line.push_str(&format!(" (--loop-adapter {adapter}, two passes, no draft layer)"));
    } else if let Some(ahead) = draft_of(&ask.settings) {
        let file = ask.settings.draft_file.as_ref().map(PathBuf::from).or_else(|| crate::llama::find_mtp(ask.model));
        if let Some(file) = file {
            line.push_str(&format!(" (--mtp made from {}, --spec {ahead})", file.display()));
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ModelSettings;

    fn ask<'a>(settings: &ModelSettings, model: &'a Path) -> StrataAsk<'a> {
        StrataAsk {
            model,
            port: 5,
            data: PathBuf::from("/d"),
            arch: "qwen4exp".into(),
            shape: Some(SHAPE),
            settings: crate::strata_args::translate(settings, "qwen4exp", &[], true, &|| Some(2 << 20)),
        }
    }

    #[test]
    fn the_tier_of_experts_is_asked_for_except_in_an_evaluation_chat() {
        // The user's own environment decides when it says something; this test does not set it, so the answer follows the chat.
        if std::env::var_os("STRATA_ADAPT_FETCH").is_none() {
            assert_eq!(engines::adapt_fetch_for(false), Some("2"));
        }
        assert_eq!(engines::adapt_fetch_for(true), Some("0"));
    }

    #[test]
    fn only_an_evaluation_chat_asks_this_engine_for_repeatable_answers() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let mut settings = ModelSettings::default();
        assert!(!repeatable(&ask(&settings, model)));
        crate::evaluation::apply(&mut settings, 5);
        let asked = ask(&settings, model);
        assert!(repeatable(&asked));
        // The engine is never given the switch as a word of its own: it reads it from the environment.
        assert!(!run_of(&asked).list().iter().any(|word| word.contains("deterministic")));
    }

    #[test]
    fn the_settings_are_put_in_the_words_of_the_engine() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let settings = ModelSettings {
            ctx_size: 65536,
            vision: true,
            parallel: 2,
            extra_args: "--moe-cache-mib 4096 -t 8 -lzm off --tune quick".into(),
            ..ModelSettings::default()
        };
        let run = run_of(&ask(&settings, model));
        assert_eq!(run.value("--max-context"), Some("65536"));
        assert_eq!(run.value("--kv"), Some("fp16"));
        assert_eq!(run.value("--expert-cache"), Some("2048"), "the extra arguments win");
        assert_eq!(run.value("--pool-workers"), Some("8"));
        assert_eq!(run.value("--ple-io"), Some("ram"));
        // The window is never under two, whatever turns drafting off.
        assert_eq!(run.value("--spec"), Some("2"));
        assert_eq!(run.value("--prefill"), Some("4096"), "left to the guide at the first batch size");
        assert_eq!((run.parallel, run.pictures), (2, true));
        let list = run.list();
        for launch_only in ["--context", "--set", "--tune", "--vision", "--drafting", "--parallel"] {
            assert!(!list.iter().any(|arg| arg == launch_only), "{launch_only}: {list:?}");
        }
        assert_eq!(stem(model), "Qwen4-35B-A3B-UD-Q4_K_XL");
        assert_eq!(model_name(model), "qwen4-35b-a3b-ud-q4_k_xl");
        let files = Files {
            model,
            pack: "/w/pack".into(),
            profile: "/w/p.bin".into(),
            mtp: Some(("/w/rt".into(), 4)),
            vision: None,
            loop_adapter: None,
        };
        let cfg = config(&run, &files, 5, vec![], Path::new("/w/e.log"));
        assert_eq!(cfg["args"][2], "--native");
        assert_eq!(cfg["args"][3], model.display().to_string());
        assert_eq!(cfg["arch"], "qwen4exp_q4_lite");
        assert_eq!(cfg["tokenizer"], Path::new("/w/pack").join("tokenizer").display().to_string());
        assert_eq!((cfg["parallel"].as_u64(), cfg["qwen4_mtp_spec"].as_u64()), (Some(2), Some(4)));
        assert!(cfg.get("vision").is_none() && cfg.get("gpu").is_none());
    }

    // The limits of a picture's size in the settings reach the reader, and no engine option.
    #[test]
    fn the_limits_of_a_picture_go_to_the_reader_alone() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let settings = ModelSettings { vision: true, image_min_tokens: 4096, image_max_tokens: 4096, ..ModelSettings::default() };
        let run = run_of(&ask(&settings, model));
        assert_eq!(run.image_tokens, (4096, 4096));
        assert!(!run.args.iter().any(|(name, _)| name.contains("IMAGE")));
    }

    // The run file tells the picture reader which side to read on: the card unless the user kept
    // it off the card, and a `--vision cpu` of the extra arguments says the same.
    #[test]
    fn the_run_file_puts_the_picture_reader_on_the_card_or_the_processor() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let section = |settings: ModelSettings| {
            let run = run_of(&ask(&settings, model));
            let files = Files {
                model,
                pack: "/w/pack".into(),
                profile: "/w/p.bin".into(),
                mtp: None,
                vision: Some(("/e/strata-vision".into(), "/m/mmproj.gguf".into())),
                loop_adapter: None,
            };
            config(&run, &files, 5, vec![], Path::new("/w/e.log"))["vision"].clone()
        };
        let card = section(ModelSettings { vision: true, mmproj_cpu: false, ..ModelSettings::default() });
        assert_eq!(card["gpu"], json!(true), "pictures are read on the card");
        assert_eq!(card["max_tokens"], json!(4096), "a picture may become 4096 tokens on the card");
        let processor = section(ModelSettings { vision: true, mmproj_cpu: true, ..ModelSettings::default() });
        assert_eq!(processor["gpu"], json!(false), "the reader was kept off the card");
        assert_eq!(processor["max_tokens"], json!(4096), "the same cap on the processor");
        let asked = section(ModelSettings { vision: true, extra_args: "--vision cpu".into(), ..ModelSettings::default() });
        assert_eq!(asked["gpu"], json!(false));
    }

    // The chat template of the settings goes to the server by the run file, which takes it in place of the model's own.
    #[test]
    fn the_run_file_carries_the_chat_template_the_user_wrote() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let file = |template: &str| {
            let settings = ModelSettings { chat_template: template.into(), ..ModelSettings::default() };
            let run = run_of(&ask(&settings, model));
            let files = Files { model, pack: "/w/pack".into(), profile: "/w/p.bin".into(), mtp: None, vision: None, loop_adapter: None };
            config(&run, &files, 5, vec![], Path::new("/w/e.log"))
        };
        let template = "{%- for m in messages %}{{ m.content }}{%- endfor %}";
        assert_eq!(file(template)["chat_template"], json!(template));
        assert!(file("")["chat_template"].is_null(), "no template: the model's own");
        assert!(!file(template)["args"].as_array().unwrap().iter().any(|a| a == "--chat-template"), "it is not an engine option");
    }

    // The settings the engine reads from its environment, and the one that is for the server, are no engine options.
    #[test]
    fn the_run_file_carries_the_variables_of_the_extra_arguments() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let settings = ModelSettings {
            extra_args: "--set STRATA_PIN_BY_NEED=1 --set STRATA_KVA=on --set STRATA_BW_Q4=1 --set STRATA_BW_Q4=off \
                         --set idle-unload=300 --set spec_long_ctx=20000"
                .into(),
            ..ModelSettings::default()
        };
        let run = run_of(&ask(&settings, model));
        let files = Files { model, pack: "/w/pack".into(), profile: "/w/p.bin".into(), mtp: None, vision: None, loop_adapter: None };
        let cfg = config(&run, &files, 5, vec![], Path::new("/w/e.log"));
        assert_eq!(cfg["env"], json!({ "STRATA_NO_ARENA_THP": "1", "STRATA_PIN_BY_NEED": "1", "STRATA_KVA": "1" }));
        assert_eq!(cfg["idle_unload_s"].as_f64(), Some(300.0));
        assert_eq!(run.value("--spec-long-ctx"), Some("20000"));
        assert!(!run.list().iter().any(|arg| arg.contains("STRATA") || arg == "--idle-unload"), "{:?}", run.list());
    }

    // The loop adapter of the settings goes to the server by the run file, which turns the key into the engine's own words.
    #[test]
    fn the_run_file_carries_the_loop_adapter_in_place_of_the_draft_layer() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let settings = ModelSettings {
            loop_adapter: "  /l/Qwen4-35B-A3B-Loop.safetensors \n".into(),
            parallel: 4,
            ..ModelSettings::default()
        };
        let made = ask(&settings, model);
        assert_eq!(made.settings.loop_adapter.as_deref(), Some("/l/Qwen4-35B-A3B-Loop.safetensors"), "the spaces around the path are dropped");
        let run = run_of(&made);
        assert_eq!(run.parallel, 1, "the engine answers one ask at a time with the loop adapter");
        let files = Files {
            model,
            pack: "/w/pack".into(),
            profile: "/w/p.bin".into(),
            mtp: Some(("/w/rt".into(), 4)),
            vision: None,
            loop_adapter: Some("/l/Qwen4-35B-A3B-Loop.safetensors".into()),
        };
        let cfg = config(&run, &files, 5, vec![], Path::new("/w/e.log"));
        assert_eq!(cfg["qwen4_loop"], json!("/l/Qwen4-35B-A3B-Loop.safetensors"));
        assert!(cfg.get("qwen4_mtp").is_none() && cfg.get("qwen4_mtp_spec").is_none(), "no draft layer beside the loop");
        assert!(cfg.get("parallel").is_none());
        assert!(!cfg["args"].as_array().unwrap().iter().any(|a| a.as_str().is_some_and(|a| a.contains("loop"))), "it is no engine option of the run file");
        assert!(preview(&made).contains("--loop-adapter /l/Qwen4-35B-A3B-Loop.safetensors"));
        // No adapter named: nothing of it is written, and the draft layer stays.
        let plain = ask(&ModelSettings::default(), model);
        assert!(plain.settings.loop_adapter.is_none());
        let files = Files { loop_adapter: None, ..files };
        let cfg = config(&run_of(&plain), &files, 5, vec![], Path::new("/w/e.log"));
        assert!(cfg.get("qwen4_loop").is_none());
        assert_eq!(cfg["qwen4_mtp"], json!("/w/rt"));
    }

    // A loop adapter that is not there stops the start with the name of the file, before anything is made ready.
    #[test]
    fn a_loop_adapter_file_that_is_not_there_stops_the_start() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let said = loop_file(&ask(&ModelSettings { loop_adapter: "/nowhere/Loop.safetensors".into(), ..ModelSettings::default() }, model));
        assert_eq!(said, Err("The loop adapter file is not there: /nowhere/Loop.safetensors".to_string()));
        assert_eq!(loop_file(&ask(&ModelSettings::default(), model)), Ok(None));
        let dir = std::env::temp_dir().join(format!("natter-loop-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Loop.safetensors");
        fs::write(&file, b"x").unwrap();
        let named = ModelSettings { loop_adapter: file.display().to_string(), ..ModelSettings::default() };
        assert_eq!(loop_file(&ask(&named, model)), Ok(Some(file)));
        let _ = fs::remove_dir_all(&dir);
    }

    // The note of a start with a loop adapter is the line Strata wrote about it; an older Strata that says nothing is a warning, and so is a loop that does not run.
    #[test]
    fn the_start_says_whether_the_loop_runs() {
        let on = json!({ "loop": { "state": "on", "passes": 2, "line": "Loop: ON, verified. The engine loaded /l/Loop.safetensors" } });
        assert_eq!(loop_note(&on), "Loop: ON, verified. The engine loaded /l/Loop.safetensors");
        assert!(!is_loop_warning(&loop_note(&on)));
        let off = json!({ "loop": { "state": "off", "passes": 0, "line": "Loop: NOT RUNNING. A Loop file is set (/l/Loop.safetensors)" } });
        assert!(is_loop_warning(&loop_note(&off)));
        let older = json!({ "status": "ok", "service": "strata" });
        assert!(is_loop_warning(&loop_note(&older)), "{}", loop_note(&older));
    }

    #[test]
    fn the_draft_layer_is_asked_for_by_file_or_by_kind() {
        let model = Path::new("/m/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf");
        let asked = |extra: &str, spec: &str, named: &str| {
            let settings = ModelSettings {
                extra_args: extra.into(),
                spec_index: crate::llama::SPEC_TYPES.iter().position(|(_, v)| *v == spec).unwrap_or(0),
                draft_model: named.into(),
                draft_tokens: 3,
                ..ModelSettings::default()
            };
            let made = ask(&settings, model);
            (draft_of(&made.settings), made.settings.draft_file.clone())
        };
        let file = Some("/d/mtp.gguf".to_string());
        for extra in ["-mtp /d/mtp.gguf", "--mtp /d/mtp.gguf", "--mtp=/d/mtp.gguf"] {
            assert_eq!(asked(extra, "none", ""), (Some(3), file.clone()), "{extra}");
        }
        assert_eq!(asked("", "draft-mtp", "/d/mtp.gguf"), (Some(3), file.clone()));
        assert_eq!(asked("-md /d/mtp.gguf --spec-type draft-mtp", "none", ""), (Some(3), file.clone()));
        assert_eq!(asked("-md /d/mtp.gguf", "none", ""), (None, file));
        assert_eq!(asked("--mtp off", "draft-mtp", ""), (None, None));
        assert_eq!(asked("--mtp on", "none", ""), (Some(3), None));
    }
}

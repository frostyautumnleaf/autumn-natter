//! The extra arguments of a model, written for llama.cpp, as Strata takes them.
//!
//! Each argument is turned into what means the same to Strata, or found to be something Strata
//! does by itself, or left out for having nothing like it there. Arguments of Strata's own are
//! passed on. What became of each is kept, so the settings can say it under the pointer.

use serde::Serialize;

use crate::strata_args::{memory_format, set, Translated, QWEN36};

/// What became of one argument.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Remap {
    /// The argument and its value, as they stand in the field.
    pub text: String,
    /// `mapped`, `strata` for one of Strata's own, `covered` for one Strata needs not be told,
    /// or `dropped`.
    pub kind: &'static str,
    /// What Strata is told, or why it is told nothing.
    pub to: String,
    /// The values the argument takes, and what each becomes.
    pub values: &'static str,
}

// The parts of a text as `util::split_args` makes them, each with where it stands.
fn spans(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut from = None;
    for (at, ch) in text.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => current.push(ch),
            None if ch.is_whitespace() => {
                if let Some(start) = from.take() {
                    out.push((start, at, std::mem::take(&mut current)));
                }
            }
            None => {
                from.get_or_insert(at);
                if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                } else {
                    current.push(ch);
                }
            }
        }
    }
    if let Some(start) = from {
        out.push((start, text.len(), current));
    }
    out
}

// Whether a part is the value of the argument before it: a negative number is one.
fn is_value(part: &str) -> bool {
    !part.starts_with('-') || part.parse::<f64>().is_ok()
}

// llama.cpp's arguments that stand alone. Every other one is followed by its value.
const ALONE: &[&str] = &[
    "-cmoe", "--cpu-moe", "--cache-prompt", "--no-cache-prompt", "--context-shift",
    "--no-context-shift", "--mlock", "--no-mmap", "--mmap", "-dio", "--direct-io", "-ndio",
    "--no-direct-io", "--no-mmproj", "--no-mmproj-offload", "--mmproj-offload", "--no-warmup",
    "--warmup", "-v", "--verbose", "--log-timestamps", "--log-prefix", "--no-log-prefix",
    "--no-log-timestamps", "--jinja", "--no-jinja", "--props", "--slots", "--no-slots",
    "--no-webui", "--no-ui", "--webui", "--metrics", "--perf", "--no-perf", "-kvu",
    "--kv-unified", "--no-kv-unified", "-cb", "--cont-batching", "-nocb", "--no-cont-batching",
    "-nkvo", "--no-kv-offload", "--swa-full", "--no-escape", "-e", "--escape", "--no-repack",
    "-sps", "--special", "-sp", "--check-tensors", "--offline",
];

// The options of `strata launch` a user may write, and whether each takes a value.
const LAUNCH: &[(&str, bool)] = &[
    ("--family", true), ("--model", true), ("--context", true), ("--kv", true),
    ("--vision", true), ("--parallel", true), ("--mtp", true), ("--drafting", true),
    ("--draft", true), ("--draft-vocab", true), ("--split-engine", true), ("--thinking", true),
    ("--tier", true), ("--vram-budget-gib", true), ("--ram-budget-gib", true),
    ("--turbo-ssd", false), ("--expert-skip", true), ("--cpu-coexec", true), ("--gpu", true),
    ("--backend", true), ("--gpu-roles", true), ("--tune", true), ("--tune-allow-small", false),
    ("--turbo", false), ("--turbo-max", false), ("--fast-kernels", false),
    ("--deterministic", false), ("--set", true), ("--pool-cores", true), ("--expert-vram", true),
    ("--resident-experts", false), ("--no-resident-experts", false), ("--custom-label", true),
    ("--engine-path", true), ("--pack-path", true), ("--dfly-model", true), ("--draft-tokens", true),
    ("--chat-template-file", true), ("--chat-template", true),
];

// Options Natter gives Strata itself, which a start would not survive a second time.
const NATTERS: &[(&str, bool)] = &[
    ("--model-path", true), ("--data-dir", true), ("--port", true), ("--access", true),
    ("--listen", true), ("--api-key", true), ("--api-key-env", true), ("--new-key", false),
    ("--no-api-key", false), ("--no-tui", false), ("--yes", false), ("--plan", false),
    ("--stop", false), ("--status", false), ("--output", true), ("--open", false),
    ("--help", false), ("--preset", true), ("--save-preset", true), ("--list-presets", false),
    ("--delete-preset", true), ("--show-key", false), ("--retune", false), ("--restart", false),
    ("--move-data", false), ("--feed", true),
];

// Options of the Strata engine, which go through `--set`.
const ENGINE: &[&str] = &[
    "--expert-cache", "--expert-slots", "--prefill", "--ple-io", "--ple-gguf", "--ple-row-cache",
    "--ple-inflight", "--pcie-frac", "--pool-workers", "--prompt-cache", "--prompt-cache-every",
    "--conversation-cache-mib", "--conversation-cache-slots", "--vram-reserve-mib",
    "--suffix-draft", "--lookup-max-t", "--spec", "--spec-min-p",
];

/// Where an option of Strata's own goes when it stands in the extra arguments by its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// To `strata launch`.
    Launch,
    /// To the engine, through `--set`.
    Engine,
    /// Nowhere: Natter gives it itself.
    Natter,
    Unknown,
}

pub fn place_of(name: &str) -> Place {
    if NATTERS.iter().any(|(one, _)| *one == name) {
        Place::Natter
    } else if LAUNCH.iter().any(|(one, _)| *one == name) {
        Place::Launch
    } else if ENGINE.contains(&name) {
        Place::Engine
    } else {
        Place::Unknown
    }
}

// llama.cpp's sampling arguments and the field of a request each becomes.
const SAMPLING: &[(&str, &str, bool)] = &[
    ("--temp", "temperature", false), ("--temperature", "temperature", false),
    ("--top-p", "top_p", false), ("--top-k", "top_k", true), ("--min-p", "min_p", false),
    ("--repeat-penalty", "repeat_penalty", false), ("--presence-penalty", "presence_penalty", false),
    ("--frequency-penalty", "frequency_penalty", false), ("--repeat-last-n", "repeat_last_n", true),
    ("-s", "seed", true), ("--seed", "seed", true), ("-n", "max_tokens", true),
    ("--predict", "max_tokens", true), ("--n-predict", "max_tokens", true),
    ("--reasoning-budget", "reasoning_budget_tokens", true),
];

// What the arguments of one field add up to, for those that only make sense together.
#[derive(Default)]
struct Together {
    cpu_moe: Option<usize>,
    cache_mib: Option<(usize, u64)>,
    draft_count: Option<(usize, u32)>,
    threads: Option<String>,
    batch_threads: Option<(usize, String)>,
}

struct Reader<'a, 'b> {
    made: &'a mut Translated,
    args: Vec<String>,
    arch: &'b str,
}

impl Reader<'_, '_> {
    // An engine option: sent through `--set`, and said as the engine knows it.
    fn engine(&mut self, name: &str, value: impl std::fmt::Display) -> (&'static str, String) {
        let value = value.to_string();
        set(&mut self.args, name, &value);
        ("mapped", format!("--{name} {value}"))
    }

    // An option of `strata launch`.
    fn launch(&mut self, name: &str, value: impl std::fmt::Display) -> (&'static str, String) {
        let value = value.to_string();
        self.args.extend([name.to_string(), value.clone()]);
        ("mapped", format!("{name} {value}"))
    }

    fn one(&mut self, flag: &str, value: &str, at: usize, together: &mut Together) -> (&'static str, String, &'static str) {
        let covered = |why: &str| ("covered", why.to_string());
        let dropped = |why: &str| ("dropped", why.to_string());
        let bad = || ("dropped", format!("left out: {value:?} is not a value it takes"));
        let number = value.parse::<i64>().ok();
        let q36 = self.arch == QWEN36;

        if let Some((_, field, whole)) = SAMPLING.iter().find(|(name, _, _)| *name == flag) {
            let values = "a number; it is sent with every request";
            let parsed = if *whole {
                number.map(serde_json::Value::from)
            } else {
                value.parse::<f64>().ok().map(serde_json::Value::from)
            };
            let Some(mut parsed) = parsed else {
                let (kind, to) = bad();
                return (kind, to, values);
            };
            // llama.cpp's -1 for "no limit" and "a new one every time" is Strata's saying nothing.
            if matches!(*field, "seed" | "max_tokens" | "reasoning_budget_tokens") && number.is_some_and(|n| n < 0) {
                self.made.request.remove(*field);
                return ("covered", "Strata's own way when it is told nothing".into(), values);
            }
            if *field == "reasoning_budget_tokens" && number == Some(0) {
                parsed = 1.into();
            }
            let said = format!("{field}={parsed} with every request");
            self.made.request.insert((*field).into(), parsed);
            return ("mapped", said, values);
        }

        let (kind, to, values): (&'static str, String, &'static str) = match flag {
            "-lzm" | "--lazy-mode" => {
                let (kind, to) = match value {
                    "on" => self.engine("ple-io", "direct"),
                    "off" => self.engine("ple-io", "ram"),
                    "auto" => covered("Strata reads the table from the disk by itself"),
                    _ => bad(),
                };
                (kind, to, "on → --ple-io direct, off → --ple-io ram (kept in memory), auto → nothing")
            }
            "-lm" | "--load-mode" => {
                let (kind, to) = match value {
                    "dio" => self.engine("ple-io", "direct"),
                    "mlock" | "mmap+mlock" => self.engine("ple-io", "ram"),
                    "mmap" | "none" => covered("Strata decides how it reads the model"),
                    _ => bad(),
                };
                (kind, to, "dio → --ple-io direct, mlock and mmap+mlock → --ple-io ram, mmap and none → nothing")
            }
            "-dio" | "--direct-io" => {
                let (kind, to) = self.engine("ple-io", "direct");
                (kind, to, "no value → --ple-io direct")
            }
            "--mlock" => {
                let (kind, to) = self.engine("ple-io", "ram");
                (kind, to, "no value → --ple-io ram")
            }
            "--mmap" | "--no-mmap" | "-ndio" | "--no-direct-io" => {
                let (kind, to) = covered("Strata decides how it reads the model");
                (kind, to, "no value")
            }
            "--ple" | "--shard" => {
                let (kind, to) = if value.contains(',') {
                    dropped("left out: Strata takes one file for the table")
                } else {
                    self.engine("ple-gguf", value)
                };
                (kind, to, "one file → --ple-gguf")
            }
            "-cmoe" | "--cpu-moe" => {
                together.cpu_moe = Some(at);
                ("covered", String::new(), "no value; with --moe-cache-mib that sets the cache, alone it keeps all experts off the card")
            }
            "--moe-cache-mib" => match value.parse::<u64>() {
                Ok(mib) => {
                    together.cache_mib = Some((at, mib));
                    ("mapped", String::new(), "MiB of the card for experts → --expert-cache (a count of experts), or --expert-vram in GiB for Qwen3.6")
                }
                Err(_) => {
                    let (kind, to) = bad();
                    (kind, to, "a whole number of MiB")
                }
            },
            "--moe-cache-cpu-share" => {
                let (kind, to) = match value.parse::<f64>().ok().filter(|share| (0.0..=1.0).contains(share)) {
                    Some(_) if q36 => dropped("left out: the Qwen3.6 engine has no such share"),
                    // Strata names the share the card reads, which is the rest.
                    Some(share) => self.engine("pcie-frac", ((1.0 - share) * 10000.0).round() / 10000.0),
                    None => bad(),
                };
                (kind, to, "0 to 1, the share the processor computes → --pcie-frac as 1 minus it, the share the card computes")
            }
            "-ncmoe" | "--n-cpu-moe" => {
                let (kind, to) = dropped("left out: Strata places experts by use, not by layer");
                (kind, to, "a number of layers")
            }
            "-t" | "--threads" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => {
                        together.threads = Some(value.to_string());
                        self.engine("pool-workers", n)
                    }
                    Some(_) => covered("Strata takes every core by itself"),
                    None => bad(),
                };
                (kind, to, "threads → --pool-workers")
            }
            "-tb" | "--threads-batch" => {
                together.batch_threads = Some((at, value.to_string()));
                ("dropped", String::new(), "threads; Strata has one number for both, from -t")
            }
            "-Cr" | "--cpu-range" => {
                let (kind, to) = self.launch("--pool-cores", value);
                (kind, to, "lo-hi → --pool-cores")
            }
            "-c" | "--ctx-size" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.launch("--context", n),
                    _ => covered("Strata's own length"),
                };
                (kind, to, "tokens → --context")
            }
            "-np" | "--parallel" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.launch("--parallel", n),
                    _ => covered("Strata fits it to the card"),
                };
                (kind, to, "requests at once, 1 to 64 → --parallel")
            }
            "-ctk" | "--cache-type-k" | "-ctv" | "--cache-type-v" => {
                let mut own = Vec::new();
                let (kind, to) = if crate::llama::KV_TYPES.contains(&value) {
                    memory_format(&mut own, value, self.arch);
                    if own.is_empty() {
                        covered("the first format of this engine")
                    } else {
                        let said = own.join(" ").replace("--set kv=", "--kv ");
                        self.args.extend(own);
                        ("mapped", said)
                    }
                } else {
                    bad()
                };
                (kind, to, "f32, f16, bf16, q8_0, q4_0, q4_1, iq4_nl, q5_0, q5_1 → --kv int8, q4_0, k8v4 or fp16 (Qwen3.6: fp32, fp16, fp8, fp4)")
            }
            "-b" | "--batch-size" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.engine("prefill", n),
                    _ => bad(),
                };
                (kind, to, "prompt tokens read at once → --prefill")
            }
            "--ctx-checkpoints" | "-ctxcp" | "--swa-checkpoints" => {
                let (kind, to) = match number {
                    Some(n) if n >= 0 => self.engine("prompt-cache", n),
                    _ => bad(),
                };
                (kind, to, "checkpoints kept → --prompt-cache, 0 for none")
            }
            "-cms" | "--checkpoint-min-step" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.engine("prompt-cache-every", n),
                    Some(0) => covered("no least spacing is Strata's own spacing"),
                    _ => bad(),
                };
                (kind, to, "tokens between checkpoints → --prompt-cache-every")
            }
            "-cram" | "--cache-ram" => {
                let (kind, to) = match number {
                    Some(n) if n >= 0 => self.engine("conversation-cache-mib", n),
                    Some(-1) => covered("Strata sizes it from the free memory"),
                    _ => bad(),
                };
                (kind, to, "MiB → --conversation-cache-mib, 0 for none, -1 for Strata's own")
            }
            "--cache-prompt" => {
                let (kind, to) = covered("Strata keeps prompts by itself");
                (kind, to, "no value")
            }
            "--no-cache-prompt" => {
                self.engine("prompt-cache", 0);
                self.engine("conversation-cache-mib", 0);
                ("mapped", "--prompt-cache 0 --conversation-cache-mib 0".into(), "no value")
            }
            "--no-context-shift" => {
                let (kind, to) = covered("Strata never shifts the context");
                (kind, to, "no value")
            }
            "--context-shift" => {
                let (kind, to) = dropped("left out: Strata cannot shift the context");
                (kind, to, "no value")
            }
            "-fa" | "--flash-attn" => {
                let (kind, to) = covered("Strata has attention kernels of its own");
                (kind, to, "on, off or auto")
            }
            "-fit" | "--fit" => {
                let (kind, to) = covered("Strata always fits itself to the card");
                (kind, to, "on or off")
            }
            "-fitc" | "--fit-ctx" => {
                let (kind, to) = covered("Strata keeps the context it is told");
                (kind, to, "tokens")
            }
            "-fitt" | "--fit-target" => {
                let most = value.split(',').filter_map(|one| one.parse::<u64>().ok()).max();
                let (kind, to) = match most {
                    Some(mib) => self.engine("vram-reserve-mib", mib),
                    None => bad(),
                };
                (kind, to, "MiB left free on a card → --vram-reserve-mib (the largest, for several)")
            }
            "-ngl" | "--gpu-layers" | "--n-gpu-layers" => {
                let (kind, to) = if value == "0" {
                    dropped("left out: Strata needs a graphics card")
                } else {
                    covered("Strata places the model on the card by itself")
                };
                (kind, to, "a number of layers, auto or all")
            }
            "-dev" | "--device" => {
                let numbers: Vec<&str> =
                    value.split(',').map(|d| d.trim_start_matches(|c: char| !c.is_ascii_digit())).filter(|d| !d.is_empty()).collect();
                let (kind, to) = if numbers.is_empty() {
                    dropped("left out: Strata needs a graphics card")
                } else {
                    self.launch("--gpu", numbers.join(","))
                };
                (kind, to, "CUDA0,CUDA1 → --gpu 0,1")
            }
            "-sm" | "--split-mode" => {
                let (kind, to) = match value {
                    "none" | "layer" => self.launch("--split-engine", "off"),
                    "row" | "tensor" => self.launch("--split-engine", "on"),
                    _ => bad(),
                };
                (kind, to, "layer and none → --split-engine off, row and tensor → --split-engine on")
            }
            "--mmproj" => {
                self.made.pictures = Some("gpu");
                ("mapped", "--vision gpu, with the projector Strata finds beside the model".into(), "a projector file")
            }
            "--no-mmproj" => {
                self.made.pictures = None;
                ("mapped", "--vision off".into(), "no value")
            }
            "--no-mmproj-offload" => {
                if self.made.pictures.is_some() {
                    self.made.pictures = Some("cpu");
                }
                ("mapped", "--vision cpu, when pictures are on".into(), "no value")
            }
            "--mmproj-offload" => {
                if self.made.pictures.is_some() {
                    self.made.pictures = Some("gpu");
                }
                ("mapped", "--vision gpu, when pictures are on".into(), "no value")
            }
            "--spec-type" => {
                let kinds: Vec<&str> = value.split(',').collect();
                let kind_word = if kinds.contains(&"draft-mtp") {
                    Some("mtp")
                } else if kinds.contains(&"draft-dflash") {
                    Some("dflash2")
                } else {
                    None
                };
                let lookup = kinds.iter().any(|k| k.starts_with("ngram"));
                if lookup {
                    self.engine("suffix-draft", 3);
                    self.engine("lookup-max-t", 12);
                }
                let own = self.made.drafting.take().map(|(_, own)| own).unwrap_or_default();
                self.made.drafting = kind_word.map(|word| (word, own));
                let mut said = Vec::new();
                if let Some(word) = kind_word {
                    said.push(format!("--drafting {word}"));
                }
                if lookup {
                    said.push("--suffix-draft 3 --lookup-max-t 12".into());
                }
                let (kind, to) = if value == "none" {
                    ("mapped", "--drafting off".to_string())
                } else if said.is_empty() {
                    dropped("left out: Strata has no such drafting")
                } else {
                    ("mapped", said.join(" "))
                };
                (kind, to, "draft-mtp → --drafting mtp, draft-dflash → --drafting dflash2, ngram-* → prompt lookup, none → off")
            }
            "--spec-draft-n-max" | "--draft-max" | "--draft" | "--draft-n" if number.is_some() => {
                together.draft_count = Some((at, number.unwrap_or(1).max(1) as u32));
                ("mapped", String::new(), "words guessed ahead → --spec")
            }
            "--spec-ngram-mod-n-match" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.engine("suffix-draft", n),
                    _ => bad(),
                };
                (kind, to, "tokens that must repeat → --suffix-draft")
            }
            "--spec-ngram-mod-n-max" => {
                let (kind, to) = match number {
                    Some(n) if n > 0 => self.engine("lookup-max-t", n.min(16)),
                    _ => bad(),
                };
                (kind, to, "longest guess → --lookup-max-t, at most 16")
            }
            "--rope-scaling" | "--rope-scale" | "--rope-freq-base" | "--rope-freq-scale" | "--yarn-orig-ctx"
            | "--yarn-ext-factor" | "--yarn-attn-factor" | "--yarn-beta-fast" | "--yarn-beta-slow" => {
                let (kind, to) = self.engine(&flag[2..], value);
                (kind, to, "the same name and values in Strata")
            }
            "--no-warmup" => {
                let (kind, to) = if q36 {
                    self.engine("no-warmup", "on")
                } else {
                    dropped("left out: this engine has no such switch")
                };
                (kind, to, "no value; only the Qwen3.6 engine has it")
            }
            "--warmup" | "-v" | "--verbose" | "-lv" | "--log-verbosity" | "--log-timestamps" | "--log-prefix"
            | "--no-log-prefix" | "--no-log-timestamps" | "--log-colors" | "--log-file" | "--jinja" | "--props"
            | "--slots" | "--no-slots" | "--no-webui" | "--no-ui" | "--webui" | "--metrics" | "--perf" | "--no-perf"
            | "-kvu" | "--kv-unified" | "--no-kv-unified" | "-cb" | "--cont-batching" | "-nocb"
            | "--no-cont-batching" => {
                let (kind, to) = covered("nothing for Strata to be told");
                (kind, to, "as llama.cpp takes it")
            }
            "-m" | "--model" | "--host" | "--api-key" => {
                let (kind, to) = dropped("left out: Natter sets this itself");
                (kind, to, "Natter's own")
            }
            _ => {
                let (kind, to) = dropped("left out: Strata has nothing like it");
                (kind, to, "none in Strata")
            }
        };
        (kind, to, values)
    }
}

/// Take the extra arguments of a model into what Strata is told. `expert_bytes` gives the size
/// of one expert of the model, asked for only when a cache of experts is written in MiB.
pub fn apply(made: &mut Translated, text: &str, arch: &str, expert_bytes: &dyn Fn() -> Option<u64>) {
    let parts = spans(text);
    let mut together = Together::default();
    let mut remaps: Vec<Remap> = Vec::new();
    let mut reader = Reader { made, args: Vec::new(), arch };
    let mut at = 0;
    while at < parts.len() {
        let (start, mut end, ref word) = parts[at];
        at += 1;
        if !word.starts_with('-') {
            remaps.push(Remap {
                text: text[start..end].into(),
                kind: "dropped",
                to: "left out: it belongs to no argument".into(),
                values: "",
            });
            continue;
        }
        let (flag, joined) = match word.split_once('=').filter(|_| word.starts_with("--")) {
            Some((flag, value)) => (flag.to_string(), Some(value.to_string())),
            None => (word.clone(), None),
        };
        // The draft layer by its file. `--mtp` with on, off or auto stays an option of Strata.
        let drafts = matches!(flag.as_str(), "-mtp" | "-md" | "--model-draft" | "--spec-draft-model");
        let from_file = flag == "--mtp" && !matches!(joined.as_deref().or_else(|| parts.get(at).map(|p| p.2.as_str())), Some("on" | "off" | "auto") | None);
        if drafts || from_file {
            let mut value = joined.clone().unwrap_or_default();
            if joined.is_none() && at < parts.len() && is_value(&parts[at].2) {
                value = parts[at].2.clone();
                end = parts[at].1;
                at += 1;
            }
            let (kind, to) = match value.as_str() {
                "on" | "off" | "auto" => {
                    reader.args.extend(["--mtp".into(), value.clone()]);
                    ("mapped", format!("--mtp {value}"))
                }
                "" => ("dropped", "left out: it names no file".to_string()),
                file => {
                    reader.made.draft_file = Some(file.to_string());
                    // `-mtp` and `--mtp` ask for the draft layer too; the others only name it.
                    if matches!(flag.as_str(), "-mtp" | "--mtp") {
                        reader.args.extend(["--mtp".into(), "on".into()]);
                    }
                    ("mapped", "the draft layer is made from this file and given to the engine as --mtp (Qwen4-35B-A3B only)".to_string())
                }
            };
            remaps.push(Remap { text: text[start..end].into(), kind, to, values: "an mtp .gguf file, or on, off, auto" });
            continue;
        }
        let own = LAUNCH.iter().find(|(name, _)| *name == flag);
        let natters = NATTERS.iter().find(|(name, _)| *name == flag);
        // `--parallel` and `--kv` are also llama.cpp's or Strata's by the same name.
        let takes = match own.or(natters) {
            Some((_, takes)) => *takes,
            None => !ALONE.contains(&flag.as_str()),
        };
        let mut value = joined.clone().unwrap_or_default();
        if joined.is_none() && takes && at < parts.len() && is_value(&parts[at].2) {
            value = parts[at].2.clone();
            end = parts[at].1;
            at += 1;
        }
        let place = remaps.len();
        let (kind, to, values) = if natters.is_some() {
            ("dropped", "left out: Natter sets this itself".to_string(), "Natter's own")
        } else if flag == "--chat-template" && !value.contains('{') {
            // The names of llama.cpp's built-in templates would stop the start.
            ("dropped", "left out: Strata takes the text of a template, not a name".to_string(), "the text of a Jinja template")
        } else if own.is_some() {
            reader.args.push(flag.clone());
            if takes {
                reader.args.push(value.clone());
            }
            ("strata", "an option of `strata launch`, passed as it is".to_string(), "as `strata launch` takes it")
        } else if ENGINE.contains(&flag.as_str()) {
            let (kind, to) = reader.engine(&flag[2..], &value);
            (kind, to, "an option of the Strata engine, sent through --set")
        } else {
            reader.one(&flag, &value, place, &mut together)
        };
        remaps.push(Remap { text: text[start..end].into(), kind, to, values });
    }

    // The cache of experts, which llama.cpp counts in MiB.
    if let Some((place, mib)) = together.cache_mib {
        let (kind, to) = if arch == QWEN36 {
            reader.launch("--expert-vram", (mib as f64 / 1024.0 * 100.0).round() / 100.0)
        } else if mib == 0 {
            reader.engine("expert-cache", 0)
        } else {
            match expert_bytes().filter(|bytes| *bytes > 0) {
                Some(bytes) => reader.engine("expert-cache", (mib << 20) / bytes),
                None => ("dropped", "left out: the size of an expert could not be read from the model".into()),
            }
        };
        remaps[place].kind = kind;
        remaps[place].to = to;
    }
    if let Some(place) = together.cpu_moe {
        if together.cache_mib.is_some() {
            remaps[place].to = "Strata keeps experts in memory already; the cache is set by --moe-cache-mib".into();
        } else {
            reader.engine("expert-cache", 0);
            reader.engine("pcie-frac", 0);
            remaps[place].kind = "mapped";
            remaps[place].to = "--expert-cache 0 --pcie-frac 0".into();
        }
    }
    if let Some((place, count)) = together.draft_count {
        let mut own = Vec::new();
        set(&mut own, "spec", count);
        match reader.made.drafting.as_mut() {
            Some((_, held)) => {
                held.clone_from(&own);
                remaps[place].to = format!("--spec {count}");
            }
            None => {
                reader.args.extend(own);
                remaps[place].to = format!("--spec {count}");
            }
        }
    }
    if let Some((place, count)) = together.batch_threads {
        if together.threads.as_deref() == Some(count.as_str()) {
            remaps[place].kind = "covered";
            remaps[place].to = "the same as -t, which is --pool-workers".into();
        } else {
            remaps[place].to = "left out: Strata has one number of threads, set by -t".into();
        }
    }

    let mut args = std::mem::take(&mut reader.args);
    // With the default arguments off no choice of drafting or pictures is made for the user,
    // so what the extra arguments ask is told as it is.
    if !made.defaults {
        if let Some((kind, own)) = made.drafting.take() {
            args.extend(["--drafting".into(), kind.into()]);
            args.extend(own);
        }
        if let Some(place) = made.pictures.take() {
            args.extend(["--vision".into(), place.into()]);
        }
    }
    let left: Vec<&str> = remaps.iter().filter(|r| r.kind == "dropped").map(|r| r.text.as_str()).collect();
    if !left.is_empty() {
        made.notes.push(format!("Left out of the extra arguments for Strata: {}", left.join(", ")));
    }
    made.extra = args;
    made.remaps = remaps;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, arch: &str, defaults: bool) -> Translated {
        let mut made = Translated { defaults, ..Translated::default() };
        apply(&mut made, text, arch, &|| Some(3 << 20));
        made
    }

    fn holds(args: &[String], one: &str, two: &str) -> bool {
        args.windows(2).any(|pair| pair[0] == one && pair[1] == two)
    }

    fn of<'a>(made: &'a Translated, text: &str) -> &'a Remap {
        made.remaps.iter().find(|r| r.text == text).unwrap_or_else(|| panic!("{text}: {:?}", made.remaps))
    }

    #[test]
    fn lazy_reading_on_is_direct_reading() {
        let made = read("-lzm on", "qwen4exp", true);
        assert_eq!(made.extra, ["--set", "ple-io=direct"]);
        assert_eq!(of(&made, "-lzm on").to, "--ple-io direct");
        assert!(!made.extra.iter().any(|arg| arg.contains("mmap")));
        assert_eq!(read("--lazy-mode off", "qwen4exp", true).extra, ["--set", "ple-io=ram"]);
        assert!(read("-lzm auto", "qwen4exp", true).extra.is_empty());
    }

    #[test]
    fn the_line_of_a_flash_next_model_is_told_to_strata() {
        let made = read(
            "-ngl -1 -lzm on --cpu-moe --moe-cache-mib 6144 -t 8 -tb 8 --moe-cache-cpu-share 0.95",
            "qwen4exp",
            true,
        );
        assert_eq!(
            made.extra,
            ["--set", "ple-io=direct", "--set", "pool-workers=8", "--set", "pcie-frac=0.05", "--set", "expert-cache=2048"]
        );
        assert_eq!(of(&made, "-ngl -1").kind, "covered");
        assert_eq!(of(&made, "--cpu-moe").kind, "covered");
        assert_eq!(of(&made, "--moe-cache-mib 6144").to, "--expert-cache 2048");
        assert_eq!(of(&made, "-tb 8").kind, "covered");
        assert!(made.notes.is_empty(), "{:?}", made.notes);
        // The Qwen3.6 engine counts the cache in GiB and has no share.
        let q36 = read("--moe-cache-mib 6144 --moe-cache-cpu-share 0.5", QWEN36, true);
        assert_eq!(q36.extra, ["--expert-vram", "6"]);
        assert_eq!(of(&q36, "--moe-cache-cpu-share 0.5").kind, "dropped");
        let alone = read("--cpu-moe", "qwen4exp", true);
        assert_eq!(alone.extra, ["--set", "expert-cache=0", "--set", "pcie-frac=0"]);
    }

    #[test]
    fn the_rest_of_your_arguments_have_a_place_too() {
        let made = read(
            "--cache-prompt --no-context-shift -fa on --fit on --fit-ctx 136192 --checkpoint-min-step 2048 -ngl 99 -fit off -ngl 0 --engine lamina",
            "qwen35moe",
            true,
        );
        assert_eq!(made.extra, ["--set", "prompt-cache-every=2048"]);
        assert_eq!(of(&made, "-ngl 0").kind, "dropped");
        assert_eq!(of(&made, "--engine lamina").kind, "dropped");
        for text in ["--cache-prompt", "--no-context-shift", "-fa on", "--fit on", "--fit-ctx 136192", "-fit off", "-ngl 99"] {
            assert_eq!(of(&made, text).kind, "covered", "{text}");
        }
        assert!(made.notes.join(" ").contains("--engine lamina"));
    }

    #[test]
    fn samplers_go_with_the_requests_and_strata_options_pass() {
        let made = read(
            "--temp 0.2 --top-k=40 -n -1 --context 64k --set prefill=8192 --ple-io mmap --port 9 -c 4096 \"-x y\"",
            "qwen4exp",
            true,
        );
        assert_eq!(made.request["temperature"], serde_json::json!(0.2));
        assert_eq!(made.request["top_k"], serde_json::json!(40));
        assert!(holds(&made.extra, "--context", "64k") && holds(&made.extra, "--set", "prefill=8192"));
        assert!(holds(&made.extra, "--set", "ple-io=mmap") && holds(&made.extra, "--context", "4096"));
        assert!(!made.extra.iter().any(|arg| arg == "--port" || arg == "9"));
        assert_eq!(of(&made, "--port 9").kind, "dropped");
    }

    #[test]
    fn drafting_and_pictures_join_the_choices_of_a_start() {
        let text = "--spec-type draft-mtp --spec-draft-n-max 3 --mmproj /p.gguf --no-mmproj-offload";
        // Offloading the projector is the card, and keeping it off the card is the processor.
        let on_card = read("--mmproj /p.gguf --mmproj-offload", "qwen4exp", true);
        assert_eq!(on_card.pictures, Some("gpu"));
        let made = read(text, "qwen4exp", true);
        assert_eq!(made.drafting, Some(("mtp", vec!["--set".to_string(), "spec=3".to_string()])));
        assert_eq!(made.pictures, Some("cpu"));
        assert!(made.extra.is_empty());
        let bare = read(text, "qwen4exp", false);
        assert_eq!(bare.drafting, None);
        assert!(holds(&bare.extra, "--drafting", "mtp") && holds(&bare.extra, "--vision", "cpu"));
    }

    #[test]
    fn each_argument_is_found_where_it_stands() {
        let made = read("  --temp   0.5\n-lzm on  ", "qwen4exp", true);
        assert_eq!(made.remaps[0].text, "--temp   0.5");
        assert_eq!(made.remaps[1].text, "-lzm on");
    }

    #[test]
    fn only_the_text_of_a_chat_template_reaches_strata() {
        assert_eq!(of(&read("--chat-template chatml", "qwen4exp", true), "--chat-template chatml").kind, "dropped");
        let made = read("--chat-template \"{{ messages }}\" --draft-tokens 3", "qwen4exp", true);
        assert!(holds(&made.extra, "--chat-template", "{{ messages }}"));
        assert!(holds(&made.extra, "--draft-tokens", "3"));
    }

    #[test]
    fn a_name_is_known_by_where_it_goes() {
        assert!(matches!(place_of("--context"), Place::Launch));
        assert!(matches!(place_of("--prefill"), Place::Engine));
        assert!(matches!(place_of("--status"), Place::Natter));
        assert!(matches!(place_of("--adapt-every"), Place::Unknown));
    }
}

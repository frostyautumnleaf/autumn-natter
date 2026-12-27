//! The settings of the Model tab as Strata takes them.
//!
//! llama-server is told all of them on its command line. Strata names most of them differently
//! and reads them in three places: options of `strata launch`, engine options handed through
//! its `--set`, and fields of each request. A setting with nothing like it in Strata is named
//! in a note when it was moved from its first value.

use serde_json::{json, Map, Value};

use crate::config::{self, GpuSplitMode, ModelSettings};
use crate::gpu::Gpu;
use crate::llama;

/// The architecture of the Qwen3.6 family, whose engine has its own words for the conversation
/// memory and whose model files carry their draft layer.
pub const QWEN36: &str = "qwen35moe";

/// The architecture of Qwen4-35B-A3B, the one model Strata has a loop adapter for.
pub const QWEN4: &str = "qwen4exp";

// The least a card is left with, as for llama.cpp.
const LEAST_RESERVE_MIB: u64 = 256;

#[derive(Clone, Debug, Default)]
pub struct Translated {
    /// True when the default arguments of the settings are on.
    pub defaults: bool,
    /// Options of `strata launch` that hold whatever else is chosen.
    pub options: Vec<String>,
    /// The kind of drafting the settings ask for, `mtp` or `dflash2`, with the options that
    /// belong to it. They go only with a start that drafts.
    pub drafting: Option<(&'static str, Vec<String>)>,
    /// A file the user named for the draft layer. Only the engine of Qwen4-35B-A3B takes one.
    pub draft_file: Option<String>,
    /// The loop adapter the user named, for a model that has one. Strata's run file takes it by
    /// its path; the middle layers of the model then run twice for every word.
    pub loop_adapter: Option<String>,
    /// Where the picture reader runs, when the settings ask for pictures.
    pub pictures: Option<&'static str>,
    /// The fields every chat request carries.
    pub request: Map<String, Value>,
    /// The extra arguments of the user in Strata's words, which go last and so win.
    pub extra: Vec<String>,
    /// What became of each of the extra arguments.
    pub remaps: Vec<crate::strata_extra::Remap>,
    /// What was asked for and Strata cannot be told.
    pub notes: Vec<String>,
}

/// The names Strata's server reads the limits of a picture's size under.
pub(crate) const IMAGE_MIN: &str = "STRATA_IMAGE_MIN_TOKENS";
pub(crate) const IMAGE_MAX: &str = "STRATA_IMAGE_MAX_TOKENS";

// An engine option, handed through by name.
pub(crate) fn set(options: &mut Vec<String>, name: &str, value: impl std::fmt::Display) {
    options.push("--set".into());
    options.push(format!("{name}={value}"));
}

// The format of the conversation memory, in the words of the engine of a model.
pub(crate) fn memory_format(options: &mut Vec<String>, kv: &str, arch: &str) {
    let word = |options: &mut Vec<String>, word: &str| {
        options.push("--kv".into());
        options.push(word.into());
    };
    if arch == QWEN36 {
        match kv {
            // Its own first format is fp32.
            "f32" => {}
            "f16" | "bf16" => word(options, "fp16"),
            "q8_0" => word(options, "fp8"),
            // `launch --kv` does not know fp4, the engine does.
            _ => set(options, "kv", "fp4"),
        }
        return;
    }
    word(
        options,
        match kv {
            "q8_0" => "int8",
            "q4_0" | "q4_1" | "iq4_nl" => "q4_0",
            "q5_0" | "q5_1" => "k8v4",
            _ => "fp16",
        },
    );
}

/// The numbers of the cards to name to Strata: those the settings choose, on a computer with
/// more than one.
pub fn card_numbers(cards: &[Gpu]) -> Vec<u32> {
    let offload: Vec<&Gpu> = cards.iter().filter(|card| card.is_offload).collect();
    if offload.len() < 2 {
        return Vec::new();
    }
    offload
        .iter()
        .filter(|card| card.enabled)
        .filter_map(|card| card.device.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().ok())
        .collect()
}

/// What the settings of a model become. `cards` carry the choices of the settings already,
/// `projector` says whether a picture projector is beside the model, and `expert_bytes` gives
/// the size of one of its experts.
pub fn translate(
    settings: &ModelSettings,
    arch: &str,
    cards: &[Gpu],
    projector: bool,
    expert_bytes: &dyn Fn() -> Option<u64>,
) -> Translated {
    let mut made = of_the_tab(settings, arch, cards, projector);
    // The extra arguments come after the tab, so they win over it.
    crate::strata_extra::apply(&mut made, &settings.extra_args, arch, expert_bytes);
    made
}

// The fields of the tab alone.
fn of_the_tab(settings: &ModelSettings, arch: &str, cards: &[Gpu], projector: bool) -> Translated {
    let mut made = Translated { defaults: settings.send_default_args, ..Translated::default() };
    if !settings.send_default_args {
        made.notes.push(
            "The default arguments are off, so Strata is given only the model, the address and the port. Nothing of the Model tab is requested."
                .into(),
        );
        return made;
    }
    let options = &mut made.options;
    if settings.ctx_size > 0 {
        options.extend(["--context".into(), settings.ctx_size.to_string()]);
    }
    options.extend(["--parallel".into(), settings.parallel.max(1).to_string()]);
    // An evaluation chat has to be repeatable. Strata's answers follow timing by default - which experts run on the card,
    // and the size of each window of drafted words - so two runs of one prompt can part ways; `--deterministic` fixes both
    // (docs/DETERMINISTIC.md of Strata).
    if settings.evaluation.is_some() || settings.repeatable {
        options.push("--deterministic".into());
    }
    let kv = llama::KV_TYPES[settings.kv_index.min(llama::KV_TYPES.len() - 1)];
    memory_format(options, kv, arch);
    // The n-gram or lookup table of a model that has one.
    set(
        options,
        "ple-io",
        config::one_of(&settings.strata_table_offload, config::STRATA_TABLE_OFFLOAD),
    );
    // How much of a prompt is read at once. At its first value the batch size is left to Strata,
    // which then reads in far larger pieces than llama.cpp does.
    if settings.batch_size != ModelSettings::default().batch_size {
        set(options, "prefill", settings.batch_size.max(1));
    }

    // Checkpoints of the conversation, and the memory conversations are kept in. Without the
    // keeping of prompts there are neither.
    if settings.cache_prompt {
        if settings.ctx_checkpoints >= 0 {
            set(options, "prompt-cache", settings.ctx_checkpoints);
        }
        // -1 lifts the limit, which is Strata's own way when it is told nothing.
        if settings.cache_ram >= 0 {
            set(options, "conversation-cache-mib", settings.cache_ram);
        }
    } else {
        set(options, "prompt-cache", 0);
        set(options, "conversation-cache-mib", 0);
    }

    let numbers = card_numbers(cards);
    if !numbers.is_empty() {
        let list: Vec<String> = numbers.iter().map(u32::to_string).collect();
        options.extend(["--gpu".into(), list.join(",")]);
    }
    let chosen: Vec<&Gpu> = cards.iter().filter(|card| card.is_offload && card.enabled).collect();
    if chosen.len() > 1 {
        let split = if settings.split_mode == GpuSplitMode::Layer { "off" } else { "on" };
        options.extend(["--split-engine".into(), split.into()]);
    }
    if chosen.is_empty() && cards.iter().any(|card| card.is_offload) {
        made.notes.push("Strata needs a graphics card, so the choice of none is not applied".into());
    }

    // The share of the cards the model may work in, as the memory to leave free on each.
    let share = config::sanitize_vram_budget(settings.vram_budget);
    if share < 100.0 {
        let reserve = chosen
            .iter()
            .filter(|card| card.memory_mb > 0)
            .map(|card| {
                let left = (card.memory_mb as f64 * (100.0 - share) / 100.0).round() as u64;
                left.max(LEAST_RESERVE_MIB).min(card.memory_mb)
            })
            .max();
        if let Some(reserve) = reserve {
            set(&mut made.options, "vram-reserve-mib", reserve);
        }
    }

    // Guessing ahead: the draft layer or a drafter, and words found again in the conversation.
    let kinds: Vec<&str> = llama::spec_value(settings.spec_index).split(',').collect();
    let lookup = kinds.iter().any(|kind| kind.starts_with("ngram"));
    if lookup {
        if settings.ngram_match > 0 {
            set(&mut made.options, "suffix-draft", settings.ngram_match);
        }
        if settings.ngram_max > 0 {
            set(&mut made.options, "lookup-max-t", settings.ngram_max.min(16));
        }
    } else {
        // Strata looks words up by itself, which llama.cpp does only when asked.
        set(&mut made.options, "suffix-draft", 0);
        set(&mut made.options, "lookup-max-t", 0);
    }
    let kind = if kinds.contains(&"draft-mtp") {
        Some("mtp")
    } else if kinds.contains(&"draft-dflash") {
        Some("dflash2")
    } else {
        None
    };
    if let Some(kind) = kind {
        let mut own = Vec::new();
        set(&mut own, "spec", settings.draft_tokens.max(1));
        made.drafting = Some((kind, own));
    }
    let named = settings.draft_model.trim();
    if kind == Some("mtp") && !named.is_empty() {
        made.draft_file = Some(named.to_string());
    }

    // The loop adapter is a file of the model it was made for, which Strata runs for Qwen4-35B-A3B only.
    let adapter = settings.loop_adapter.trim();
    if !adapter.is_empty() {
        if arch == QWEN4 {
            made.loop_adapter = Some(adapter.to_string());
        } else {
            made.notes.push("Strata runs a loop adapter only for Qwen4-35B-A3B, so the one named here is not used".into());
        }
    }

    if settings.vision {
        if projector {
            // Pictures on are read on the graphics card, and on the processor when the user chose
            // to keep the reader off the card. "on" would leave it to Strata, which reads on the
            // processor under 24 GiB of card memory whatever was asked.
            made.pictures = Some(if settings.mmproj_cpu { "cpu" } else { "gpu" });
            // How many tokens a picture may take. Strata keeps these with the config of the
            // start, so 0 is said too: it takes an earlier limit away.
            set(&mut made.options, IMAGE_MIN, settings.image_min_tokens.max(0));
            set(&mut made.options, IMAGE_MAX, settings.image_max_tokens.max(0));
        } else {
            made.notes.push("No vision projector file is beside the model, so pictures are off".into());
        }
    }

    made.request = request_fields(settings);

    let first = ModelSettings::default();
    let mut missing = Vec::new();
    if settings.ubatch_size != first.ubatch_size {
        missing.push("micro batch size");
    }
    if settings.load_index != first.load_index {
        missing.push("model load mode");
    }
    // Strata takes the template text as llama.cpp does (`--chat-template`); a template that is not Jinja or cannot
    // render a chat stops the start with the reason, where it was left out in silence before.
    let template = settings.chat_template.trim();
    if !template.is_empty() {
        made.options.push("--chat-template".into());
        made.options.push(template.to_string());
    }
    if !settings.reasoning_message.trim().is_empty() {
        missing.push("reasoning budget message");
    }
    if !named.is_empty() && made.draft_file.is_none() {
        missing.push("draft model file without MTP");
    }
    if lookup && settings.ngram_min > 0 {
        missing.push("shortest n-gram draft");
    }
    if kinds.iter().any(|k| matches!(*k, "draft-simple" | "draft-eagle3" | "draft-dspark")) {
        missing.push("this kind of speculative decoding");
    }
    if !missing.is_empty() {
        made.notes.push(format!("Strata has nothing like these, so they are not applied: {}", missing.join(", ")));
    }
    made
}

/// The fields every chat request carries to a server that is told the sampling with each request
/// and not at its start: Strata, and Autumn Engine.
pub fn request_fields(settings: &ModelSettings) -> Map<String, Value> {
    let mut request = Map::new();
    request.insert("temperature".into(), json!(settings.temperature));
    request.insert("top_p".into(), json!(settings.top_p));
    request.insert("top_k".into(), json!(settings.top_k));
    request.insert("min_p".into(), json!(settings.min_p));
    request.insert("repeat_penalty".into(), json!(settings.repeat_penalty));
    request.insert("presence_penalty".into(), json!(settings.presence_penalty));
    if settings.seed >= 0 {
        request.insert("seed".into(), json!(settings.seed));
    }
    if settings.max_tokens > 0 {
        request.insert("max_tokens".into(), json!(settings.max_tokens));
    }
    // 0 stops the thinking at once in llama.cpp and means no limit in Strata and Autumn Engine.
    if settings.reasoning_budget >= 0 {
        request.insert("reasoning_budget_tokens".into(), json!(settings.reasoning_budget.max(1)));
    }
    request
}

/// A request with the fields of the settings it does not carry itself.
pub fn with_fields(body: &Value, fields: &Map<String, Value>) -> Value {
    let mut body = body.clone();
    if let Some(object) = body.as_object_mut() {
        for (name, value) in fields {
            if name == "max_tokens" && object.get("max_completion_tokens").is_some_and(|v| !v.is_null()) {
                continue;
            }
            if object.get(name).is_none_or(Value::is_null) {
                object.insert(name.clone(), value.clone());
            }
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn translate(settings: &ModelSettings, arch: &str, cards: &[Gpu], projector: bool) -> Translated {
        super::translate(settings, arch, cards, projector, &|| None)
    }

    fn card(device: &str, memory_mb: u64, enabled: bool) -> Gpu {
        Gpu { device: device.into(), name: device.into(), memory_mb, enabled, is_offload: true }
    }

    // True when the two words stand next to each other.
    fn holds(args: &[String], one: &str, two: &str) -> bool {
        args.windows(2).any(|pair| pair[0] == one && pair[1] == two)
    }

    // Strata takes the template text as llama.cpp does: a custom template is passed, not left out.
    // A loop adapter is for Qwen4-35B-A3B alone; for another model the name of the file is dropped, with a note.
    #[test]
    fn a_loop_adapter_is_kept_for_qwen4_and_noted_for_the_rest() {
        let settings = ModelSettings { loop_adapter: " /l/Loop.safetensors ".into(), ..ModelSettings::default() };
        let qwen4 = translate(&settings, QWEN4, &[], false);
        assert_eq!(qwen4.loop_adapter.as_deref(), Some("/l/Loop.safetensors"));
        assert!(!qwen4.notes.iter().any(|note| note.contains("loop adapter")), "{:?}", qwen4.notes);
        let other = translate(&settings, QWEN36, &[], false);
        assert!(other.loop_adapter.is_none());
        assert!(other.notes.iter().any(|note| note.contains("loop adapter")), "{:?}", other.notes);
        assert!(translate(&ModelSettings::default(), QWEN4, &[], false).loop_adapter.is_none());
        assert!(!qwen4.options.iter().chain(&qwen4.extra).any(|word| word.contains("loop")), "it is told by the run file, not by an option");
    }

    #[test]
    fn a_custom_chat_template_is_passed_to_strata() {
        let template = "{%- for m in messages %}{{ m.content }}{%- endfor %}";
        let settings = ModelSettings { chat_template: format!("  {template}\n"), ..ModelSettings::default() };
        let made = translate(&settings, "qwen4exp", &[], true);
        assert!(holds(&made.options, "--chat-template", template));
        assert!(made.notes.iter().all(|note| !note.contains("custom chat template")));
        let made = translate(&ModelSettings::default(), "qwen4exp", &[], true);
        assert!(!made.options.iter().any(|option| option == "--chat-template"));
    }

    #[test]
    fn the_first_settings_are_told_in_the_words_of_strata() {
        let settings = ModelSettings::default();
        let made = translate(&settings, "qwen4exp", &[card("CUDA0", 16000, true)], false);
        let args = &made.options;
        for (one, two) in [
            ("--context", "8192"),
            ("--parallel", "1"),
            ("--kv", "fp16"),
            ("--set", "ple-io=direct"),
            ("--set", "prompt-cache=32"),
            ("--set", "conversation-cache-mib=8192"),
            ("--set", "vram-reserve-mib=1600"),
            ("--set", "suffix-draft=0"),
            ("--set", "lookup-max-t=0"),
        ] {
            assert!(holds(args, one, two), "{one} {two} in {args:?}");
        }
        assert!(!args.contains(&"--gpu".to_string()) && !args.contains(&"--split-engine".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("prefill=")), "{args:?}");
        // llama.cpp's own flags never reach Strata.
        for flag in ["-c", "-ctk", "-np", "--batch-size", "--temp", "--fit-target", "--jinja", "-ngl"] {
            assert!(!args.iter().any(|arg| arg == flag), "{flag}");
        }
        assert_eq!(made.drafting, None);
        assert_eq!(made.request["temperature"], json!(settings.temperature));
        assert_eq!(made.request["top_k"], json!(settings.top_k));
        assert!(made.request.contains_key("repeat_penalty") && made.request.contains_key("min_p"));
        for unset in ["seed", "max_tokens", "reasoning_budget_tokens"] {
            assert!(!made.request.contains_key(unset), "{unset}");
        }
        assert!(made.notes.is_empty(), "{:?}", made.notes);
    }

    #[test]
    fn an_evaluation_chat_asks_strata_for_repeatable_answers_and_the_others_do_not() {
        let mut settings = ModelSettings::default();
        let plain = translate(&settings, "qwen4exp", &[card("CUDA0", 16000, true)], false);
        assert!(!plain.options.contains(&"--deterministic".to_string()), "{:?}", plain.options);
        crate::evaluation::apply(&mut settings, 5);
        let made = translate(&settings, "qwen4exp", &[card("CUDA0", 16000, true)], false);
        assert!(made.options.contains(&"--deterministic".to_string()), "{:?}", made.options);
        let live = ModelSettings { repeatable: true, ..ModelSettings::default() };
        let made = translate(&live, "qwen4exp", &[card("CUDA0", 16000, true)], false);
        assert!(made.options.contains(&"--deterministic".to_string()), "with live weights as well: {:?}", made.options);
    }

    #[test]
    fn moved_settings_follow() {
        let mut settings = ModelSettings {
            kv_index: llama::KV_TYPES.iter().position(|k| *k == "q4_0").unwrap(),
            cache_prompt: false,
            split_mode: GpuSplitMode::Tensor,
            vision: true,
            mmproj_cpu: true,
            seed: 7,
            max_tokens: 100,
            reasoning_budget: 0,
            batch_size: 4096,
            ubatch_size: 64,
            chat_template: "x".into(),
            extra_args: "--set prefill=8192".into(),
            ..ModelSettings::default()
        };
        settings.spec_index = llama::spec_names().iter().position(|n| *n == "ngram-mod + MTP").unwrap();
        settings.strata_table_offload = "ram".into();
        settings.ngram_match = 5;
        settings.ngram_max = 40;
        settings.draft_tokens = 3;
        let cards = [card("CUDA0", 24000, true), card("CUDA1", 12000, true)];
        let made = translate(&settings, QWEN36, &cards, true);
        assert!(holds(&made.options, "--set", "kv=fp4"));
        assert!(holds(&made.options, "--set", "ple-io=ram"));
        assert!(holds(&made.options, "--set", "prefill=4096"));
        assert!(holds(&made.options, "--set", "prompt-cache=0"));
        assert!(holds(&made.options, "--gpu", "0,1"));
        assert!(holds(&made.options, "--split-engine", "on"));
        assert!(holds(&made.options, "--set", "suffix-draft=5"));
        assert!(holds(&made.options, "--set", "lookup-max-t=16"));
        assert!(holds(&made.options, "--set", "vram-reserve-mib=2400"));
        assert_eq!(made.drafting, Some(("mtp", vec!["--set".into(), "spec=3".into()])));
        assert_eq!(made.pictures, Some("cpu"));
        assert_eq!(made.request["seed"], json!(7));
        assert_eq!(made.request["max_tokens"], json!(100));
        assert_eq!(made.request["reasoning_budget_tokens"], json!(1));
        assert_eq!(made.extra, ["--set", "prefill=8192"]);
        let note = made.notes.join(" ");
        assert!(note.contains("micro batch size") && !note.contains("custom chat template"), "{note}");

        // With DFlash in the pair Strata drafts with DFlash2 and keeps its own lookup on.
        settings.spec_index = llama::spec_names().iter().position(|n| *n == "ngram-mod + DFlash").unwrap();
        let made = translate(&settings, QWEN36, &cards, true);
        assert!(holds(&made.options, "--set", "suffix-draft=5"));
        assert!(holds(&made.options, "--set", "lookup-max-t=16"));
        assert_eq!(made.drafting, Some(("dflash2", vec!["--set".into(), "spec=3".into()])));
    }

    // Pictures on are read on the card, and on the processor only when the user kept the reader
    // off the card. "on" would have left it to Strata, which reads on the processor under 24 GiB.
    #[test]
    fn the_picture_reader_is_told_the_card_or_the_processor() {
        let ask = |cpu: bool| {
            let settings = ModelSettings { vision: true, mmproj_cpu: cpu, ..ModelSettings::default() };
            translate(&settings, "qwen4exp", &[card("CUDA0", 16000, true)], true).pictures
        };
        assert_eq!(ask(false), Some("gpu"));
        assert_eq!(ask(true), Some("cpu"));
        let off = ModelSettings { vision: false, ..ModelSettings::default() };
        assert_eq!(translate(&off, "qwen4exp", &[card("CUDA0", 16000, true)], true).pictures, None);
    }

    #[test]
    fn with_the_default_arguments_off_nothing_of_the_tab_is_sent() {
        let settings = ModelSettings {
            send_default_args: false,
            extra_args: "--context 64k".into(),
            vision: true,
            ..ModelSettings::default()
        };
        let made = translate(&settings, "qwen4exp", &[card("CUDA0", 16000, true)], true);
        assert!(!made.defaults);
        assert!(made.options.is_empty() && made.request.is_empty());
        assert_eq!((made.drafting, made.pictures), (None, None));
        assert_eq!(made.extra, ["--context", "64k"]);
    }

    #[test]
    fn a_request_keeps_what_it_says_itself() {
        let fields = translate(
            &ModelSettings { max_tokens: 50, ..ModelSettings::default() },
            "qwen4exp",
            &[],
            false,
        )
        .request;
        let sent = with_fields(&json!({ "max_tokens": -1, "temperature": 0, "top_p": null }), &fields);
        assert_eq!(sent["max_tokens"], -1);
        assert_eq!(sent["temperature"], 0);
        assert_eq!(sent["top_p"], fields["top_p"]);
        let sent = with_fields(&json!({ "max_completion_tokens": 9 }), &fields);
        assert!(sent.get("max_tokens").is_none());
    }
}

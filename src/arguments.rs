//! Every argument of an engine, for the search under the extra arguments of the Model tab: what each
//! does, the values it takes, and how it is written in that field.
//!
//! The lists are read from the engine that is installed, so they are those of its version: llama.cpp
//! and `strata launch` print theirs, and the options of Strata's engine stand in its source with their
//! descriptions. What an engine takes without describing it is described here. Autumn Engine
//! describes none of its options, so all of its list is here.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::strata_args::QWEN36;
use crate::strata_extra::{place_of, Place};

/// One argument of an engine.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Argument {
    /// The names it goes by, the short ones first.
    pub names: Vec<String>,
    /// The value as the engine names it, `N` or `on|off`. Empty for one that takes none.
    pub value: String,
    /// What it does.
    pub about: String,
    /// The values it takes, in words.
    pub takes: String,
    /// The part of the list it belongs to.
    pub group: String,
    /// What is put in the field for it, with a space or `=` at the end where a value has to follow.
    /// Empty for one that cannot be used there.
    pub insert: String,
    /// What else there is to know of it in Natter.
    pub note: String,
}

/// The list of one engine.
#[derive(Clone, Debug, Default, Serialize)]
pub struct List {
    pub engine: String,
    pub arguments: Vec<Argument>,
    /// Why there is no list, in words for the user.
    pub problem: String,
    /// What holds for the whole of the list.
    pub note: String,
}

// ------------------------------------------------------------ the values, in words

fn is_file(value: &str) -> bool {
    matches!(value, "FILE" | "FNAME" | "GGUF" | "SHARD1" | "PACK" | "JINJA_TEMPLATE_FILE")
}

// `on|off`, `{none,layer}`, `[on|off|auto]` and `<0|1>` name every value there is.
fn choices(value: &str) -> Option<Vec<&str>> {
    let bare = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .or_else(|| value.strip_prefix('[').and_then(|v| v.strip_suffix(']')))
        .or_else(|| value.strip_prefix('<').and_then(|v| v.strip_suffix('>')))
        .unwrap_or(value);
    let by = if bare.contains('|') {
        '|'
    } else if value.starts_with('{') {
        ','
    } else {
        return None;
    };
    let all: Vec<&str> = bare.split(by).map(str::trim).collect();
    (all.len() > 1 && all.iter().all(|one| !one.is_empty() && !one.contains(' '))).then_some(all)
}

// Values that are named one by one in the description: a line `allowed values: a, b`, or a list with a
// line `- a: what it means` for each.
fn listed(about: &str) -> Option<String> {
    if let Some(line) = about.lines().find_map(|line| line.strip_prefix("allowed values: ")) {
        return Some(format!("one of: {line}"));
    }
    let named: Vec<&str> = about
        .lines()
        .filter_map(|line| line.strip_prefix("- "))
        .filter_map(|line| line.split([':', ' ']).next())
        .filter(|word| !word.is_empty())
        .collect();
    (named.len() > 1).then(|| format!("one of: {}", named.join(", ")))
}

// The values an argument takes, from the word the engine has for them and its description.
fn takes(value: &str, about: &str) -> String {
    if value.is_empty() {
        return "no value".into();
    }
    if let Some(all) = choices(value) {
        // `N|auto` stands for any number, or the word.
        let said: Vec<&str> = all
            .into_iter()
            .map(|one| match one {
                "N" => "a number",
                "FILE" | "PATH" => "a file",
                "URL" => "an address",
                "DIR" => "a folder",
                one => one,
            })
            .collect();
        return format!("one of: {}", said.join(", "));
    }
    let words: Vec<&str> = value.split(',').collect();
    if words.len() > 2 && words.iter().all(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')) {
        return format!("one or more of these, with commas between them: {}", words.join(", "));
    }
    if let Some((from, to)) = value.strip_prefix('<').and_then(|v| v.strip_suffix('>')).and_then(|v| v.split_once("...")) {
        return format!("a number from {from} to {to}");
    }
    match value {
        "N" if about.contains("'auto', or 'all'") => "a number, auto or all".into(),
        "N" | "F" | "P" | "L" | "SEED" | "INDEX" | "PORT" | "ID" | "MIN" | "SECONDS" | "SIMILARITY" => "a number".into(),
        "M" => "a hexadecimal mask, as ff".into(),
        "lo-hi" => "a range of numbers, as 0-7".into(),
        "GiB" => "a number of GiB".into(),
        "DIR" => "the path of a folder".into(),
        "PATH" => "the path of a file or folder".into(),
        "STRING" | "NAME" | "TEXT" | "MESSAGE" | "PROMPT" | "KEY" | "TOKEN" => "any text".into(),
        "JSON" => "text in JSON".into(),
        "JINJA" | "JINJA_TEMPLATE" => "the text of a Jinja template".into(),
        "URL" => "an address".into(),
        "START END" | "A B" => "two numbers with a space between them".into(),
        _ if is_file(value) => "the path of a file".into(),
        _ => listed(about).unwrap_or_else(|| {
            if value.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                format!("{value}, as described above")
            } else {
                value.to_string()
            }
        }),
    }
}

// ------------------------------------------------------------ reading the printed lists

// The names at the start of `-t,    --threads N`, and the value after them.
fn names_and_value(text: &str) -> (Vec<String>, String) {
    let mut names = Vec::new();
    let mut rest = text.trim();
    while rest.starts_with('-') {
        let end = rest.find([',', ' ']).unwrap_or(rest.len());
        names.push(rest[..end].to_string());
        let after = &rest[end..];
        match after.strip_prefix(',') {
            Some(more) => rest = more.trim_start(),
            None => {
                rest = after.trim();
                break;
            }
        }
    }
    (names, rest.to_string())
}

// An argument and the one that switches it off are printed as one. They are two to whoever looks for one.
fn on_and_off(names: Vec<String>) -> Vec<Vec<String>> {
    let both = names.iter().any(|name| name.starts_with("--") && !name.starts_with("--no-"));
    let (mut on, mut off, mut short) = (Vec::new(), Vec::new(), Vec::new());
    let mut last_is_off = false;
    for name in &names {
        if !name.starts_with("--") {
            short.push(name.clone());
            continue;
        }
        last_is_off = both && name.starts_with("--no-");
        let side = if last_is_off { &mut off } else { &mut on };
        side.append(&mut short);
        side.push(name.clone());
    }
    if last_is_off { off.append(&mut short) } else { on.append(&mut short) }
    [on, off].into_iter().filter(|side| !side.is_empty()).collect()
}

// Lines that were broken only to fit the screen are one again; a list keeps its lines.
fn joined<'a>(lines: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || (line.starts_with("(env: ") && line.ends_with(')')) {
            continue;
        }
        if out.is_empty() {
        } else if line.starts_with("- ") || line.starts_with("(default") || line.starts_with("allowed values") {
            out.push('\n');
        } else {
            out.push(' ');
        }
        out.push_str(line);
    }
    // A link to a page of the project, of which only the bare words would be left.
    if let Some(at) = out.find("[(more info)](") {
        if let Some(end) = out[at..].find(") ").map(|n| at + n + 1).or(out.ends_with(')').then_some(out.len())) {
            out.replace_range(at..end, "");
        }
    }
    out.trim().to_string()
}

fn push(list: &mut Vec<Argument>, names: Vec<String>, value: &str, about: &str, group: &str) {
    let sides = on_and_off(names);
    let first = sides.first().and_then(|side| side.iter().find(|name| name.starts_with("--"))).cloned();
    for (at, names) in sides.into_iter().enumerate() {
        let note = match &first {
            Some(on) if at > 0 => format!("Switches {on} off."),
            _ => String::new(),
        };
        list.push(Argument {
            names,
            value: value.to_string(),
            about: about.to_string(),
            takes: takes(value, about),
            group: group.to_string(),
            insert: String::new(),
            note,
        });
    }
}

// Where llama.cpp begins the descriptions.
const LLAMA_COLUMN: usize = 40;

/// The list `llama-server --help` prints.
pub fn read_llama(text: &str) -> Vec<Argument> {
    let mut list = Vec::new();
    let mut group = String::new();
    let mut held: Option<(String, Vec<&str>)> = None;
    let close = |held: &mut Option<(String, Vec<&str>)>, group: &str, list: &mut Vec<Argument>| {
        if let Some((head, lines)) = held.take() {
            let (names, value) = names_and_value(&head);
            push(list, names, &value, &joined(lines), group);
        }
    };
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("----- ").and_then(|rest| rest.strip_suffix(" -----")) {
            close(&mut held, &group, &mut list);
            group = match name.trim_end_matches(" params") {
                "common" => "General".into(),
                "sampling" => "Sampling".into(),
                "speculative" => "Speculative decoding".into(),
                "example-specific" => "Server".into(),
                other => other.to_string(),
            };
        } else if line.starts_with('-') {
            close(&mut held, &group, &mut list);
            // The description begins on this line only when the names leave room for it.
            let even = |head: &str| {
                head.matches(['<', '[', '{']).count() == head.matches(['>', ']', '}']).count()
            };
            let split = line
                .is_char_boundary(LLAMA_COLUMN.min(line.len()))
                .then(|| line.split_at(LLAMA_COLUMN.min(line.len())))
                .filter(|(head, about)| !about.is_empty() && !about.starts_with(' ') && head.ends_with(' ') && even(head));
            held = Some(match split {
                Some((head, about)) => (head.trim().to_string(), vec![about]),
                None => (line.trim().to_string(), Vec::new()),
            });
        } else if let Some((_, lines)) = held.as_mut() {
            lines.push(line);
        }
    }
    close(&mut held, &group, &mut list);
    list
}

/// The list `strata launch --help` prints, on lines wide enough that none is broken.
pub fn read_launch(text: &str) -> Vec<Argument> {
    let mut list = Vec::new();
    let mut group = String::new();
    let mut held: Option<(String, Vec<&str>)> = None;
    let close = |held: &mut Option<(String, Vec<&str>)>, group: &str, list: &mut Vec<Argument>| {
        if let Some((head, lines)) = held.take() {
            let (names, value) = names_and_value(&head);
            push(list, names, &value, &joined(lines), group);
        }
    };
    for line in text.lines() {
        if !line.starts_with(' ') {
            close(&mut held, &group, &mut list);
            // The examples at the end are written like options.
            if line == "examples:" {
                break;
            }
            if let Some(name) = line.strip_suffix(':') {
                group = format!("strata launch: {name}");
            }
        } else if line.starts_with("  -") && !group.is_empty() {
            close(&mut held, &group, &mut list);
            let line = line.trim();
            held = Some(match line.split_once("  ") {
                Some((head, about)) => (head.to_string(), vec![about]),
                None => (line.to_string(), Vec::new()),
            });
        } else if let Some((_, lines)) = held.as_mut() {
            lines.push(line);
        }
    }
    close(&mut held, &group, &mut list);
    list
}

// The words a program of Strata prints for `--help`, taken from its source: the string literals of
// `usage()`. Asking the program itself would load the libraries of the card for it.
fn printed_in(source: &str) -> String {
    let Some(from) = source.find("void usage() {") else { return String::new() };
    let body = &source[from..];
    let body = &body[..body.find("\n}").unwrap_or(body.len())];
    let mut out = String::new();
    let mut chars = body.chars();
    let mut inside = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' => inside = !inside,
            '\\' if inside => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            _ if inside => out.push(ch),
            _ => {}
        }
    }
    out.replace("%%", "%")
}

// The value of an engine's option at the start of `text`, and what follows it. The list is written by
// hand: a value is a word in capitals or one of choices, and two spaces mostly end it.
fn engine_value(text: &str) -> (String, &str) {
    let mut value = String::new();
    let mut rest = text;
    while let Some(after) = rest.strip_prefix(' ').filter(|after| !after.starts_with(' ')) {
        let end = after.find(' ').unwrap_or(after.len());
        let word = &after[..end];
        let capitals = word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && !word.chars().any(|c| c.is_ascii_lowercase())
            && !word.ends_with([':', '.']);
        let listed = word.contains('|');
        let alone = value.is_empty() && !word.starts_with(['-', '(']) && (after[end..].starts_with("  ") || end == after.len());
        if word.is_empty() || !(capitals || listed || alone) {
            break;
        }
        if !value.is_empty() {
            value.push(' ');
        }
        value.push_str(word);
        rest = &after[end..];
    }
    (value, rest.trim_start())
}

/// The options of Strata's engine out of its source, with the descriptions it prints for them.
pub fn read_engine(source: &str) -> Vec<Argument> {
    // Each option as it is described: names, value, and the lines about it.
    let mut found: Vec<(Vec<String>, String, Vec<String>)> = Vec::new();
    let mut open = 0; // how many of the last ones the next lines belong to
    for line in printed_in(source).lines() {
        let option = line.strip_prefix("  ").filter(|rest| rest.starts_with("--"));
        let Some(mut rest) = option else {
            if line.starts_with("   ") {
                let from = found.len() - open;
                for one in &mut found[from..] {
                    one.2.push(line.trim().to_string());
                }
            }
            continue;
        };
        open = 0;
        let mut about = String::new();
        let mut same = false;
        loop {
            let end = rest.find(' ').unwrap_or(rest.len());
            let name = rest[..end].to_string();
            let (value, after) = engine_value(&rest[end..]);
            match found.last_mut().filter(|_| same) {
                Some(last) => last.0.push(name),
                None => {
                    found.push((vec![name], value, Vec::new()));
                    open += 1;
                }
            }
            if let Some(more) = after.strip_prefix("/ ").filter(|more| more.starts_with("--")) {
                (rest, same) = (more, true);
                continue;
            }
            // More options on the line, when nothing but options with values follows.
            let words: Vec<&str> = after.split(' ').collect();
            let options = words.len() % 2 == 0
                && words.chunks(2).all(|pair| pair[0].starts_with("--") && pair[1].len() == 1);
            if options {
                (rest, same) = (after, false);
                continue;
            }
            about.push_str(after);
            break;
        }
        let from = found.len() - open;
        for one in &mut found[from..] {
            one.2.push(about.clone());
        }
    }
    let mut list: Vec<Argument> = Vec::new();
    for (names, value, lines) in found {
        let about = joined(lines.iter().map(String::as_str));
        // It is a server that Natter starts, so what holds only for one holds.
        let about = about.strip_prefix("--serve: ").unwrap_or(&about).to_string();
        // An option described value by value is one option.
        if let Some(held) = list.iter_mut().find(|held| held.names == names) {
            let new: Vec<&str> = value.split('|').filter(|one| !held.value.split('|').any(|v| v == *one)).collect();
            if !new.is_empty() {
                if !held.value.is_empty() {
                    held.value.push('|');
                }
                held.value.push_str(&new.join("|"));
            }
            held.about = format!("{}\n{}", held.about, if value.is_empty() { about } else { format!("{value}: {about}") });
            held.takes = takes(&held.value, &held.about);
            continue;
        }
        list.push(Argument { names, takes: takes(&value, &about), value, about, ..Argument::default() });
    }
    for (name, value, about) in PLAINER {
        if let Some(held) = list.iter_mut().find(|held| held.names.iter().any(|one| one == name)) {
            held.value = value.to_string();
            if !about.is_empty() {
                held.about = about.to_string();
            }
            held.takes = takes(value, &held.about);
        }
    }
    // What it takes and does not describe. `a == "--name"` is how it reads its command line.
    let taken = names_read(source);
    add_missing(&mut list, &taken, FLASH_NEXT);
    list
}

// The options a program compares its arguments with, in order.
fn names_read(source: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for part in source.split("a == \"--").skip(1) {
        let name = format!("--{}", part.split('"').next().unwrap_or_default());
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn add_missing(list: &mut Vec<Argument>, taken: &[String], known: &[(&str, &str, &str)]) {
    for name in taken {
        if list.iter().any(|held| held.names.contains(name)) {
            continue;
        }
        let (value, about) = known
            .iter()
            .find(|(one, _, _)| one == name)
            .map_or(("", "The engine takes this option and does not describe it."), |(_, value, about)| (*value, *about));
        list.push(Argument {
            names: vec![name.clone()],
            value: value.into(),
            about: about.into(),
            takes: takes(value, about),
            ..Argument::default()
        });
    }
}

// Where the engine's words are notes of its makers, or leave out a value: the name, the value, and what it
// does, empty to keep the engine's words.
const PLAINER: &[(&str, &str, &str)] = &[
    ("--expert-cache", "N|auto", "How many experts are kept on the card. auto = as many as fit after everything else, less --vram-reserve-mib; 0 = none. More on the card means faster answers."),
    ("--prefill", "N|auto|auto:16384|auto:32768", "How many prompt tokens are read at once. More reads long prompts faster and takes more card memory. auto = the largest number up to 8192 the card has room for; auto:16384 and auto:32768 allow more. At most 65280."),
    ("--spec", "N", "How many words are checked in one round when the model guesses ahead: the last sure word and the guesses after it, so 4 is up to 3 guesses."),
    ("--spec-min-p", "P", "How sure the draft layer has to be for a further guess, from 0 to 1. Higher = fewer and surer guesses; 0 = it always guesses up to --spec."),
    ("--suffix-draft", "N", "Words are also guessed from an earlier place in the chat, when at least the last N tokens stood there before (default: 3; 0 = off). Helps when text or code is repeated with changes."),
    ("--pool-workers", "N", "How many processor threads compute the experts that are not on the card (default: 0, one for every physical core but the one the engine itself runs on)."),
    ("--ple-io", "direct|mmap|ram", "How the n-gram table some models have is read. direct (default) = from the SSD as it is needed, never kept in memory; mmap = as a mapped file, which the system keeps in memory while there is room; ram = the whole table is locked in memory at the start."),
    ("--ple-gguf", "FILE", "The file that holds the n-gram table of the model (default: the part of the model that has it)."),
    ("--expert-profile", "FILE", "A profile of which experts are used most (profile.bin). Those are put on the card at the start, instead of whichever come up first."),
    ("--expert-profile-save", "FILE", "What the engine learned about which experts are used most is saved to this file when it stops and every --expert-profile-save-every minutes. A later start takes it with --expert-profile."),
    ("--expert-cache-per-layer", "", "Each layer of the model gets its own share of the experts kept on the card, instead of the first layers taking most of it."),
    ("--mmap-experts", "", "The experts are read from the model file as they are needed, instead of all being loaded into memory at the start. Uses less memory; slower until the system has the file cached."),
    ("--no-pool", "", "For testing: the processor computes no experts, so answers are wrong. It shows the speed of the card alone."),
    ("--no-host-worker", "", "For comparisons: the thread that drives the card does not help to compute experts."),
    ("--no-hit-poke", "", "For comparisons: the card is not told to start at once on the experts it holds, so it waits for the processor."),
    ("--no-ple-prefetch", "", "For comparisons: the rows of the n-gram table are read one at a time instead of together."),
    ("--rope-scaling", "none|linear|yarn", ""),
    ("--rope-freq-base", "N", "The base frequency of the position encoding (default: 0, the model's own)."),
    ("--rope-freq-scale", "F", "How much the angles of the position encoding are shrunk (default: 0, which is 1 divided by --rope-scale)."),
    ("--yarn-ext-factor", "F", "With --rope-scaling yarn: how much of the original positions is mixed in (default: -1, chosen by the engine)."),
    ("--yarn-attn-factor", "F", "With --rope-scaling yarn: the strength of the attention (default: 1)."),
    ("--yarn-beta-fast", "F", "With --rope-scaling yarn: the lower correction limit (default: 32)."),
    ("--yarn-beta-slow", "F", "With --rope-scaling yarn: the upper correction limit (default: 1)."),
    ("--batch-groups", "N|auto", ""),
    ("--host-core", "first|last|sibling", ""),
    ("--pool-affinity", "all|auto|p-cores|measure", ""),
    ("--aux-cpus", "off|auto|LIST", ""),
    ("--loop-coda", "universal|compact", ""),
    ("--loop-passes", "N", "How many times the looped layers run for a word (default: 2 with a Loop adapter)."),
    ("--mtp-max-t", "N", ""),
    ("--lookup-chain", "N", ""),
    ("--lookup-chain-min", "N", ""),
    ("--ram-keep-gib", "N", ""),
    ("--prefill-pipe", "F", ""),
    ("--ple-delay-us", "N", ""),
    ("--top-k", "N", "Words are drawn from the N likeliest."),
    ("--top-p", "F", "Words are drawn from the likeliest ones that add up to this probability."),
    ("--temperature", "F", "How freely words are chosen."),
];

// What Strata's engine takes without a word about it in its list, from its source.
const FLASH_NEXT: &[(&str, &str, &str)] = &[
    ("--adapt-decay", "F", "What the count of how often each expert was used is multiplied by after every round of moving experts, from 0 to 1. A lower number forgets sooner (default: 0.7)."),
    ("--adapt-every", "N", "Every N verify rounds, experts that are used much and are not on the card are swapped with those used least there (default: 4; 0 = the experts stay where they are)."),
    ("--adapt-swaps", "N", "The most experts one round of moving swaps onto the card (default: 96)."),
    ("--control-vector", "FILE", "A control vector GGUF added to the residual stream at strength 1. It can be given again for more. --control-vector-scaled gives each a strength of its own."),
    ("--conversation-spill-dir", "DIR", "The folder parked conversations are written to when the memory for them is full (default: conversation-spill in the data folder)."),
    ("--conversation-spill-mib", "N", "The most disk space parked conversations may take, in MiB (default: 32 GiB or a quarter of the free disk, whichever is less; 0 = none are written to the disk)."),
    ("--conversation-spill-persist", "", "Parked conversations on the disk are kept when the engine stops and are found again at the next start of the same model with the same settings."),
    ("--draft-costs", "FILE", "A file of measured drafting times. It is learned once and then fixed, so the same request drafts the same way after every start (default: times are measured anew)."),
    ("--draft-costs-key", "TEXT", "More words for the key --draft-costs is kept under. With another key the times are learned again."),
    ("--draft-model", "PACK", "The DFlash2 drafter --draft dflash2 uses, made by Strata's tools/dflash2_pack.py."),
    ("--draft-mtp-min-p", "P", "With --draft auto: how sure the MTP has to be for a further guess in requests it drafts for, from 0 to 1 (default: as --spec-min-p)."),
    ("--draft-mtp-spec", "N", "With --draft auto: the widest verify window of requests the MTP drafts for, 2 or more (default: 4)."),
    ("--draft-rule", "df2|mtp|learn", "With --draft auto: which drafter a request gets that names none: DFlash2 (default), the MTP, or whichever proves faster."),
    ("--dump-final-r", "FILE", "For testing: writes the residual after the last layer to a file for every position."),
    ("--eos-ids", "LIST", "The token ids that end an answer, with commas between them (default: 248044,248046). Turns --stop-eos on."),
    ("--expert-profile-save-every", "MIN", "Minutes between two savings of --expert-profile-save (default: 10; 0 = only when the engine stops)."),
    ("--layer-split", "auto|K1,K2", "Splits the layers over several cards: auto places them by the free memory of each, or name the first layer of each later card (default: one card)."),
    ("--loop-adapter", "FILE", "A Loop adapter (.safetensors): the middle layers of the model run again for every word. In Natter, use the Loop adapter field."),
    ("--loop-cd-omega", "F", "With a Loop adapter: the weight of its contrast between the passes (default: 0, off)."),
    ("--loop-cd-think-ids", "START END", "With --loop-cd-thinking: the token ids that open and close the thinking (default: 248068 248069)."),
    ("--loop-cd-thinking", "", "With --loop-cd-omega: the contrast is applied only while the model is thinking."),
    ("--loop-coda", "universal|compact", "Which set of the Loop adapter's weights the last layers use: universal (default), or compact for the Compact build of the model."),
    ("--loop-passes", "N", "How many times the looped layers run for a word (default: 2 with a Loop adapter)."),
    ("--lora", "FILE", "A LoRA adapter in llama.cpp's GGUF form."),
    ("--lora-scale", "F", "The strength of the --lora adapter (default: 1)."),
    ("--mtp-window", "N", "How many of the last tokens the draft layer looks back at (default: 32768; 0 = all of them)."),
    ("--no-fast-attn", "", "For comparisons: the older attention kernels in place of the fast ones."),
    ("--no-fast-select", "", "For comparisons: the older selection of attention cells in place of the fast one."),
    ("--no-fused-gdn", "", "For comparisons: the DeltaNet step in separate kernels in place of one."),
    ("--no-kv-grow", "", "The conversation memory is allocated whole at the start (the default). Switches --kv-grow off."),
    ("--no-prefill-borrow", "", "Reading a prompt gets card memory of its own for the whole session. By default it borrows from the expert cache and gives it back afterwards."),
    ("--no-publish-kernel", "", "For comparisons: copies in the graph in place of the kernel that passes work to the processor."),
    ("--no-spec-split", "", "The verify window runs as one (the default). Switches --spec-split off."),
    ("--no-split-rows", "", "For comparisons: every processor thread computes a whole expert instead of rows of one."),
    ("--pcie-frac", "F", "The share of the experts not on the card that the card computes itself, reading them from memory; the processor computes the rest. From 0 to 1 (default: chosen for the model, about 0.55, and tuned in the first words on one card)."),
    ("--pcie-mode", "auto|dma|kernel|direct", "How the card reads experts from memory for --pcie-frac (default: auto)."),
    ("--prefill-until", "N", "For testing: only the first N tokens of a prompt are read in batches, the rest one at a time (default: 0, all in batches)."),
    ("--prompt-cache-root", "N", "The end of the system prompt gets a checkpoint of its own, which other chats with the same system prompt start from, when it is at least N tokens (default: 2048; 0 = never)."),
    ("--ram-experts-gb", "N", "The same as --resident-budget-gib."),
    ("--resident-budget-gib", "N", "The most memory the experts may take, in GiB. The others are read from the SSD as they are needed (0 = all of them are)."),
    ("--spec-corrupt", "N", "For testing: every Nth guess is replaced with a wrong one."),
    ("--spec-oracle", "FILE", "For testing: guesses come from a file of token ids."),
    ("--serve", "", "The engine runs as a server."),
    ("--spec-split", "", "The verify window runs in two halves that overlap. Measured about 7% slower."),
    ("--split-device", "LIST", "The cards of the later parts of --layer-split, with commas between them (default: the next ones)."),
    ("--split-skip-if-fits", "", "With --layer-split auto: one card is used alone when all of the model fits on it."),
    ("--ssd-experts", "", "The experts are not kept in memory: those not on the card are read from the SSD as they are needed. Slow, for computers with little memory."),
    ("--stop-eos", "", "An answer stops at the token that ends a turn."),
    ("--vram-reserve-later-mib", "N", "Card memory left free on the later cards of a layer split, in MiB (default: as --vram-reserve-mib)."),
    ("--vram-reserve-mib", "N", "Card memory left free when the expert cache is sized, in MiB (default: 700). A larger number leaves more for other programs and fewer experts on the card."),
    ("--vram-segment-mib", "N", "With --vram-elastic: the size of the pieces card memory is given back in, in MiB (default: 512)."),
];

// The options of Strata's engine for the Qwen3.6 family, which describes none of them.
const QWEN36_ENGINE: &[(&str, &str, &str)] = &[
    ("--batch", "N", "How many conversations are answered at the same time."),
    ("--slots", "N", "The same as --batch."),
    ("--batch-mtp", "", "With --batch: each conversation also drafts with the MTP."),
    ("--bench-pp", "N", "Measures reading a prompt of N tokens, prints the speed and exits."),
    ("--bench-tg", "N", "Measures writing N tokens, prints the speed and exits."),
    ("--chunk", "N", "How many prompt tokens are read at once (0 = chosen by the engine)."),
    ("--prefill", "N|auto", "How many prompt tokens are read at once (default: auto)."),
    ("--cpu-threads", "N", "How many processor threads compute experts (default: 0, every core)."),
    ("--pool-workers", "N", "The same as --cpu-threads."),
    ("--ctx", "N", "The context size in tokens."),
    ("--draft-vocab", "N", "The MTP guesses only among the first N token ids."),
    ("--dump-expert-profile", "FILE", "Writes how often each expert was used to a file, which --expert-profile reads."),
    ("--dump-full-logits", "FILE", "For testing: writes the raw output of the model to a file."),
    ("--emb", "FILE", "For testing: pictures as strata-vision wrote them."),
    ("--expert-profile", "FILE", "A profile of how often each expert is used. The most used are put on the card first."),
    ("--expert-slots", "N", "How many experts are kept on the card (default: 0, as many as fit)."),
    ("--expert-vram", "GiB", "Card memory for the experts, in GiB (default: what is free)."),
    ("--greedy", "", "Always the likeliest word."),
    ("--max-context", "N", "The context size in tokens."),
    ("--max-new", "N", "The most tokens written."),
    ("--native", "FILE", "The model."),
    ("--serve", "", "The engine runs as a server."),
    ("--tokens", "LIST", "The prompt as token ids."),
    ("--force", "LIST", "For testing: these token ids are written instead of the model's own."),
    ("--hybrid-rows", "N", "The smallest number of tokens at once for which the card also computes experts that are in memory (default: 128)."),
    ("--kv", "fp32|fp16|fp8|fp4", "The format of the conversation memory. fp16 takes half of fp32's (the default), fp8 a quarter, fp4 an eighth."),
    ("--mtp", "N", "How many words the model's own draft layer guesses ahead (default: 0, off)."),
    ("--n", "N", "For testing: how many tokens are written."),
    ("--no-graph", "", "For comparisons: kernels are started one by one instead of as one graph for a token."),
    ("--no-token-graph", "", "The same as --no-graph."),
    ("--no-warmup", "", "Leaves out the warm-up at the start. The start is quicker and the first answer slower."),
    ("--peer-device", "N", "The number of a second card that also holds and computes experts."),
    ("--peer-reserve", "N", "The same as --peer-reserve-mib."),
    ("--peer-reserve-mib", "N", "Memory left free on the second card, in MiB (default: 600)."),
    ("--peer-slots", "N", "How many experts the second card holds (default: 0, as many as fit)."),
    ("--spec-min-p", "P", "How sure the draft layer has to be for a further guess, from 0 to 1 (default: 0, it always guesses)."),
];

// Options of the engine that every start already carries, or that make it something other than a server.
const ENGINE_FIXED: &[&str] = &[
    "--help", "--pack", "--tokens", "--tokens-file", "--native", "--model", "--serve", "--max-new", "--max-context",
    "--ctx", "--n", "--greedy", "--seed", "--top-k", "--top-p", "--temperature",
];

// Options that make the engine print something and stop.
const ENGINE_EXITS: &[&str] = &["--graph-only", "--gpu-only-full", "--gpu-stages", "--bench-pp", "--bench-tg"];

const FIXED: &str = "Natter sets this itself, so it cannot be used here.";
const QWEN4_PLACES: &[(&str, &str)] = &[
    ("--effort", "Only for Qwen4-35B-A3B. Natter sends the thinking level of the chat with every request instead."),
    ("--loop", "Only for Qwen4-35B-A3B. Name the adapter under Loop adapter in this tab instead."),
    ("--ple", "Only for Qwen4-35B-A3B. Natter uses the table in the model file; for another one, write --ple-gguf with its file."),
];
const UNREACHABLE: &str = "Natter could not talk to the server with it, so it is not offered here.";
const STRATA_FIXED: &str = "Natter starts Strata itself and decides this, so it cannot be used here.";
const EXITS: &str = "The engine prints something and stops, so it cannot be used here.";

// ------------------------------------------------------------ the options of Autumn Engine

const AUTUMN_GENERAL: &str = "General";
const AUTUMN_DRAFTS: &str = "Speculative decoding";
const AUTUMN_SAMPLING: &str = "Sampling";
const AUTUMN_PICTURES: &str = "Pictures";
const AUTUMN_ADAPTERS: &str = "Adapters";

const EACH_REQUEST: &str = "Natter sends its own value with every request, which wins over this one: use the field of the Model tab.";

// The names, the value, the group, what it does, and what else there is to know.
type Described = (&'static [&'static str], &'static str, &'static str, &'static str, &'static str);

const AUTUMN: &[Described] = &[
    (&["-c", "--ctx-size"], "N", AUTUMN_GENERAL, "The context size in tokens, of each chat when several are answered at once (default: 65536). The conversation memory starts smaller and grows up to it, see --kv-initial.", ""),
    (&["-np", "--parallel"], "N", AUTUMN_GENERAL, "How many chats are answered at the same time (default: 1, at most 32). Each keeps its own conversation, with a context of -c tokens. Together they write more words a second than one alone, and each of them fewer.", ""),
    (&["--kv-initial"], "N", AUTUMN_GENERAL, "How many tokens the conversation memory has room for at the start, shared by the chats of --parallel (default: 65536). It doubles when a conversation needs more, up to -c, which takes about 0.3 seconds. Until then the cards hold more experts. 0 = all of -c at once.", ""),
    (&["--rebalance"], "1|0", AUTUMN_GENERAL, "1 (default) = while an answer is written, the parts of the model it uses much move from memory to the cards. 0 = only between requests.", ""),
    (&["--no-rebalance"], "", AUTUMN_GENERAL, "Experts are never moved: each stays where the start put it. Answers can be repeated exactly, and text of another kind than usual is slower.", ""),
    (&["--profile"], "FILE", AUTUMN_GENERAL, "A routing profile of Strata (.bin) that says which experts are used most, for the first start. Later starts use what the engine has counted itself.", ""),
    (&["--snapshots"], "N", AUTUMN_GENERAL, "How many earlier points of conversations are kept in memory for each chat of --parallel, so that a chat goes on from there instead of being read again (default: 4; 0 = none).", ""),
    (&["--max-queue"], "N", AUTUMN_GENERAL, "How many requests may wait while one is answered (default: 64, at least 1). More are refused with error 503.", ""),
    (&["--effort"], "off|low|medium|high|xhigh", AUTUMN_GENERAL, "How much the model thinks when a request does not say (default: high). off = no thinking. On Qwen4 medium means high; on Qwen3.8 high means xhigh.", ""),
    (&["--offload-ngram-table"], "", AUTUMN_GENERAL, "The large n-gram table some models have stays on the SSD, and the few rows each word needs are read as they are needed. It then takes no RAM (20 GiB with Qwen4-35B-A3B). Without it the table is held in RAM when there is room.", "Natter passes this itself while Offload n-gram/lookup table in the Model tab is On."),
    (&["-lm", "--load-mode"], "auto|none|mmap|mlock|mmap+mlock|dio", AUTUMN_GENERAL, "Where the parts of the model that do not fit on the cards are kept. auto (default) = in memory when they fit beside your other programs, and otherwise as dio. mlock = in memory, never moved to the swap file. none = in memory. dio = the parts used most in memory, as many as --ram-budget allows, and the rest read from the SSD when they are needed. mmap = read through the system's file cache. mmap+mlock = the same, held there.", "Natter passes the Model load mode of the Model tab when it is not auto, and one written here counts instead of it."),
    (&["--ram-budget"], "GIB", AUTUMN_GENERAL, "With --load-mode auto or dio: the most memory in GiB for the parts of the model beside the cards (default: what is free, less a reserve for your other programs). The rest is read from the SSD as it is needed.", ""),
    (&["--chat-template"], "JINJA", AUTUMN_GENERAL, "A chat template (Jinja) in place of the one inside the model: how a conversation is written for the model. The text itself, in quotes. A template that cannot be read stops the start and names the line.", "The Chat template field of the Model tab is passed with this argument, and one written here counts instead of it."),
    (&["--chat-template-file"], "FILE", AUTUMN_GENERAL, "The same, read from a file (.jinja).", "It counts instead of the Chat template field of the Model tab."),
    (&["--reasoning-budget"], "N", AUTUMN_GENERAL, "After N tokens of thinking the model is made to give its answer, when a request names no number (default: 0, no limit).", "Natter sends the reasoning budget of the Model tab with every request when one is set there, and it wins over this one."),
    (&["--alias"], "NAME", AUTUMN_GENERAL, "The name the model has in the engine's answers (default: the name of its file).", ""),
    (&["--host"], "ADDRESS", AUTUMN_GENERAL, "The address the engine listens on (default: 127.0.0.1).", FIXED),
    (&["--port"], "N", AUTUMN_GENERAL, "The port the engine listens on (default: 8080).", FIXED),
    (&["--api-key"], "KEY", AUTUMN_GENERAL, "A key every request has to carry.", "Natter sends no key, so its own requests would be refused and it cannot be used here."),
    (&["--mtp"], "auto|model|off|FILE", AUTUMN_DRAFTS, "Where the draft layer (MTP) that guesses words ahead comes from. auto (default) = the model's own when it has one; model = the model's own; off = no guessing; or the path of an MTP file.", ""),
    (&["--no-mtp"], "", AUTUMN_DRAFTS, "No draft layer, the same as --mtp off. Slower answers, and a little more card memory for experts.", ""),
    (&["--draft"], "N", AUTUMN_DRAFTS, "The most words guessed ahead in a round at temperature 0 (default: 3, 1 to 7).", ""),
    (&["--draft-min-p"], "P", AUTUMN_DRAFTS, "At temperature 0, guessing stops at the first word the draft layer gives less than this probability, from 0 to 1 (default: 0.3).", ""),
    (&["--draft-sampling"], "N", AUTUMN_DRAFTS, "The most words guessed ahead in a round when the temperature is above 0 (default: 2, 1 to 7).", ""),
    (&["--draft-min-p-sampling"], "P", AUTUMN_DRAFTS, "The same as --draft-min-p when the temperature is above 0 (default: 0.1).", ""),
    (&["--ngram"], "N", AUTUMN_DRAFTS, "The most words copied ahead from an earlier place in the chat, where the last three words stood before (default: 3; 0 = off). Helps when code or text is repeated with changes.", ""),
    (&["--temp"], "F", AUTUMN_SAMPLING, "The temperature when a request names none. 0 = always the likeliest word (default: 0.6 with thinking, 0.7 without).", EACH_REQUEST),
    (&["--top-p"], "F", AUTUMN_SAMPLING, "Words are drawn from the likeliest ones that add up to this probability, from 0 to 1 (default: 0.95 with thinking, 0.8 without).", EACH_REQUEST),
    (&["--top-k"], "N", AUTUMN_SAMPLING, "Words are drawn from the N likeliest (default: 20; 0 = no limit). Guessing ahead works best from 1 to 32.", EACH_REQUEST),
    (&["--min-p"], "F", AUTUMN_SAMPLING, "Words less likely than this share of the likeliest one are left out, from 0 to 1 (default: 0, off).", EACH_REQUEST),
    (&["--seed"], "N", AUTUMN_SAMPLING, "The same seed gives the same answer to the same chat. It counts while the seed in the Model tab is -1 (default: -1 = random for every answer).", ""),
    (&["--mmproj"], "FILE", AUTUMN_PICTURES, "The picture reader of the model (default: the first mmproj*.gguf beside it).", ""),
    (&["--no-mmproj"], "", AUTUMN_PICTURES, "No pictures: the reader is not loaded, which leaves its card memory to experts.", ""),
    (&["--vision-card", "--vision-cards"], "LIST", AUTUMN_PICTURES, "The numbers of the cards that read pictures, with commas between them, as 0,1,2 (default: all, up to three).", ""),
    (&["--image-min-tokens"], "N", AUTUMN_PICTURES, "The fewest tokens a picture becomes; a smaller picture is enlarged (default: 1024).", ""),
    (&["--image-max-tokens"], "N", AUTUMN_PICTURES, "The most tokens a picture becomes; a larger picture is made smaller (default: 4096). It cannot be below --image-min-tokens.", ""),
    (&["--allow-files"], "", AUTUMN_PICTURES, "A request may name a picture by its path on this computer. Without it only pictures sent inside the request are read.", ""),
    (&["--loop-adapter"], "FILE", AUTUMN_ADAPTERS, "A Loop adapter (.safetensors): layers 12 to 27 run again for every word while the model is thinking. Slower, for better answers with less thinking.", ""),
    (&["--loop-passes"], "N", AUTUMN_ADAPTERS, "With a Loop adapter: how many times those layers run (default: 2). 3 is possible; 1 = the adapter is not used.", ""),
    (&["--loop-coda"], "universal|compact", AUTUMN_ADAPTERS, "Which set of the Loop adapter's weights the last layers use (default: universal). compact is made for the Compact build of the model.", ""),
    (&["--lora"], "FILE", AUTUMN_ADAPTERS, "A LoRA adapter (.gguf) at its full strength. Write it again for each further adapter.", ""),
    (&["--lora-scaled"], "FILE F", AUTUMN_ADAPTERS, "A LoRA adapter (.gguf) with its strength, as 0.5 for half. Write it again for each further adapter.", ""),
];

/// The options of Autumn Engine.
pub fn of_autumn() -> Vec<Argument> {
    AUTUMN
        .iter()
        .map(|(names, value, group, about, note)| {
            let usable = !matches!(names[0], "--host" | "--port" | "--api-key");
            let takes = match *value {
                "FILE F" => "the path of a file, a space, and a number".into(),
                "LIST" => "numbers with commas between them".into(),
                "ADDRESS" => "an address".into(),
                value => takes(value, about),
            };
            Argument {
                names: names.iter().map(|name| name.to_string()).collect(),
                value: value.to_string(),
                about: about.to_string(),
                takes,
                group: group.to_string(),
                insert: if usable { written(names[names.len() - 1], value) } else { String::new() },
                note: note.to_string(),
            }
        })
        .collect()
}

// ------------------------------------------------------------ how each is written in the field

fn written(name: &str, value: &str) -> String {
    if value.is_empty() { name.to_string() } else { format!("{name} ") }
}

fn add_note(one: &mut Argument, note: &str) {
    if !one.note.is_empty() {
        one.note.push(' ');
    }
    one.note.push_str(note);
}

// The long name says more than the short one.
fn long_name(names: &[String]) -> String {
    names.iter().find(|name| name.starts_with("--")).or(names.first()).cloned().unwrap_or_default()
}

fn finish_llama(mut list: Vec<Argument>) -> Vec<Argument> {
    // Those of old versions are still printed, and end the start when they are used.
    list.retain(|one| !one.about.starts_with("the argument has been removed"));
    for one in &mut list {
        let is = |names: &[&str]| one.names.iter().any(|name| names.contains(&name.as_str()));
        if is(&["--model", "--host", "--port", "--slot-save-path"]) {
            add_note(one, FIXED);
        } else if is(&["--api-key", "--api-key-file", "--api-prefix", "--ssl-key-file", "--ssl-cert-file"]) {
            add_note(one, UNREACHABLE);
        } else if is(&["--help", "--version", "--list-devices", "--cache-list", "--completion-bash", "--license"]) {
            add_note(one, EXITS);
        } else {
            one.insert = written(&long_name(&one.names), &one.value);
        }
    }
    list
}

// What a model of the q4_lite shape takes of `strata launch`, which Natter does not start it through.
const Q4_LAUNCH: &[&str] =
    &["--context", "--parallel", "--kv", "--gpu", "--vision", "--mtp", "--drafting", "--chat-template", "--set"];

/// The options of `strata launch` and of the engine as they are written for one model.
pub fn finish_strata(launch: Vec<Argument>, engine: Vec<Argument>, own_start: bool, group: &str) -> Vec<Argument> {
    let mut list = Vec::new();
    for mut one in launch {
        let name = long_name(&one.names);
        if one.about.is_empty() && name == "--output" {
            one.about = "How strata launch prints what it has to say.".into();
        }
        // The three that are for Qwen4-35B-A3B alone have their place in Natter.
        let place = QWEN4_PLACES.iter().find(|(held, _)| *held == name);
        if let Some((_, words)) = place {
            add_note(&mut one, words);
        } else if own_start && !Q4_LAUNCH.contains(&name.as_str()) && place_of(&name) != Place::Natter {
            // The engine may have it by the same name, which is the one that works.
            if engine.iter().any(|held| held.names.contains(&name)) {
                continue;
            }
            add_note(&mut one, "Not for this model: Natter starts it without `strata launch`.");
        } else {
            match place_of(&name) {
                Place::Launch => one.insert = written(&name, &one.value),
                Place::Natter => add_note(&mut one, STRATA_FIXED),
                _ => add_note(&mut one, "Natter does not pass this one on."),
            }
        }
        list.push(one);
    }
    for mut one in engine {
        let name = long_name(&one.names);
        // By the same name `strata launch` is told, which hands it to the engine.
        if list.iter().any(|held| held.names.contains(&name)) {
            continue;
        }
        one.group = group.to_string();
        if name == "--max-context" || name == "--ctx" {
            add_note(&mut one, "Write --context for it.");
        } else if ENGINE_FIXED.contains(&name.as_str()) {
            add_note(&mut one, FIXED);
        } else if ENGINE_EXITS.contains(&name.as_str()) {
            add_note(&mut one, EXITS);
        } else if place_of(&name) == Place::Engine {
            one.insert = written(&name, &one.value);
        } else if one.value.contains(' ') {
            add_note(&mut one, "It takes two values, which Strata cannot be handed through --set.");
        } else {
            let bare = name.trim_start_matches('-');
            one.insert = if one.value.is_empty() { format!("--set {bare}=on") } else { format!("--set {bare}=") };
            add_note(&mut one, "An option of the engine itself, which is handed to it through --set.");
        }
        list.push(one);
    }
    list
}

// ------------------------------------------------------------ what Strata reads from its environment

const VARIABLES: &str = "STRATA_ settings of the engine";

// What a page of Strata's documentation says of a setting: the row of a table that names it, or the sentence that
// does and the one after it. The register gives a line that later edits have moved, so the name is what counts.
fn documented(page: &str, name: &str) -> Option<String> {
    let whole = |line: &str| {
        line.match_indices(name).any(|(at, _)| {
            !line[at + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    let plain = |text: &str| text.replace("**", "").replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ");
    let lines: Vec<&str> = page.lines().collect();
    if let Some(row) = lines.iter().find(|line| line.trim_start().starts_with('|') && whole(line)) {
        // A `|` that is not between two cells is written `\|`.
        let row = row.replace("\\|", "\u{1}");
        let cells: Vec<String> = row.split('|').map(|cell| plain(&cell.replace('\u{1}', "|"))).filter(|cell| cell.len() > 1).collect();
        let said = if cells.first().is_some_and(|cell| whole(cell)) && cells.len() > 1 { cells[1..].join("; ") } else { cells.join("; ") };
        return Some(shortened(&said));
    }
    let at = lines.iter().position(|line| whole(line) && !line.starts_with('#'))?;
    let ends = |line: &str| line.trim().is_empty() || line.starts_with('#') || line.trim_start().starts_with("```");
    let starts_item = |line: &str| line.trim_start().starts_with("- ") || line.trim_start().starts_with("* ");
    let mut from = at;
    while from > 0 && !starts_item(lines[from]) && !ends(lines[from - 1]) {
        from -= 1;
    }
    let mut to = at + 1;
    while to < lines.len() && !ends(lines[to]) && !starts_item(lines[to]) {
        to += 1;
    }
    let text = plain(&lines[from..to].join(" "));
    let text = text.trim_start_matches("- ").trim_start_matches("* ");
    let mut sentences = text.split_inclusive(". ").skip_while(|sentence| !whole(sentence));
    let mut said = sentences.next()?.to_string();
    if let Some(next) = sentences.next().filter(|next| said.len() + next.len() < 500) {
        said.push_str(next);
    }
    Some(shortened(said.trim()))
}

fn shortened(text: &str) -> String {
    if text.chars().count() <= 700 {
        return text.to_string();
    }
    format!("{}\u{2026}", text.chars().take(700).collect::<String>().trim_end())
}

/// The `STRATA_…` settings, out of the register Strata keeps of them (terminal/data/settings-register.json): those
/// the engine reads on this kind of card, but for the retired ones.
/// `page` reads a file of Strata's sources, for the settings the register only points to the documentation for.
pub fn read_register(text: &str, nvidia: bool, page: impl Fn(&str) -> Option<String>) -> Result<Vec<Argument>, String> {
    let mut pages: HashMap<String, Option<String>> = HashMap::new();
    let register: serde_json::Value = serde_json::from_str(text).map_err(|problem| problem.to_string())?;
    let word = |one: &serde_json::Value, key: &str| one[key].as_str().unwrap_or_default().trim().to_string();
    let mut list = Vec::new();
    for one in register["settings"].as_array().into_iter().flatten() {
        let name = word(one, "name");
        let status = word(one, "status");
        let here = one["backends"].as_array().into_iter().flatten().filter_map(|b| b.as_str()).any(|backend| match backend {
            "cpu" | "cuda-hip" => true,
            "cuda" => nvidia,
            "hip" => !nvidia,
            _ => false,
        });
        if !name.starts_with("STRATA_") || !here || status == "retired" {
            continue;
        }
        // A note may start with a mark of who wrote it, as `[auto]`.
        let note = word(one, "note");
        let note = match note.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            Some((_, rest)) => rest.trim(),
            None => note.as_str(),
        };
        let mut about = match SWITCHES.iter().find(|(held, _)| *held == name) {
            Some((_, words)) => words.to_string(),
            None if note.starts_with("not documented for users") => String::new(),
            None => note
                .replace(", not documented for users", ". Strata does not say more about it.")
                .replace(" Not documented for users", ""),
        };
        if note.starts_with("documented for users") {
            let found = one["doc_mentions"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).find_map(|mention| {
                let file = mention.rsplit_once(':').map_or(mention, |(file, _)| file);
                documented(pages.entry(file.to_string()).or_insert_with(|| page(file)).as_deref()?, &name)
            });
            about = found.unwrap_or(about);
        }
        if let Some(first) = about.chars().next() {
            about.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        if about.is_empty() {
            about = "Strata has no description of this setting.".into();
        }
        let default = match &one["code_default"] {
            serde_json::Value::String(held) => held.clone(),
            serde_json::Value::Number(held) => held.to_string(),
            _ => word(one, "default_state"),
        };
        if !default.is_empty() && !about.to_ascii_lowercase().contains("default") {
            about.push_str(&format!("\nDefault: {default}."));
        }
        let (value, takes) = match word(one, "parse").as_str() {
            "int" => ("N", "a whole number"),
            "float" => ("F", "a number that may have decimals"),
            "string" => ("TEXT", "text, as described above"),
            _ => ("0|1", "1 for on, 0 for off"),
        };
        let mut held = Argument {
            insert: format!("--set {name}="),
            names: vec![name],
            value: value.into(),
            about,
            takes: takes.into(),
            group: VARIABLES.into(),
            note: String::new(),
        };
        match status.as_str() {
            "research" => add_note(&mut held, "Made for tests and measurements by the makers of Strata."),
            "rollback" => add_note(&mut held, "It is there to go back to how an earlier version worked."),
            _ => {}
        }
        list.push(held);
    }
    Ok(list)
}

// A page of the sources, and nothing outside of them.
fn inside(home: &Path, file: &str) -> Option<String> {
    let safe = Path::new(file).components().all(|part| matches!(part, std::path::Component::Normal(_)));
    safe.then(|| fs::read_to_string(home.join(file)).ok()).flatten()
}

// The one setting of `--set` that is for Strata's server. An older Strata does not know it.
fn of_server(runner: &str) -> Option<Argument> {
    runner.contains("\"--idle-unload\"").then(|| Argument {
        names: vec!["--idle-unload".into()],
        value: "SECONDS".into(),
        about: "The model is unloaded after this many seconds without a request, which frees the memory of the card. \
                The next request loads it again (default: 0, never)."
            .into(),
        takes: "a number".into(),
        group: "The server of Strata".into(),
        insert: "--set idle-unload=".into(),
        note: "A setting of Strata's server, which is handed to it through --set.".into(),
    })
}

/// Strata's engine for Gemma 4 and Muse-Glimmer (engine/src/gemma/gemma_main.cpp), which has no list of its options.
const GEMMA_ENGINE: &[(&str, &str, &str)] = &[
    ("--model", "FILE", "The model file (.gguf)."),
    ("--gpu", "LIST", "The cards to use, with commas between them (default: 0)."),
    ("--gpus", "LIST", "The same as --gpu."),
    ("--layer-split", "LIST", "How many layers each card holds, with commas between them (default: by the free memory of each)."),
    ("--ctx", "N", "The context size in tokens (default: 8192)."),
    ("--max-context", "N", "The same as --ctx."),
    ("--chunk", "N", "How many prompt tokens are read at once (default: 256)."),
    ("--vram-reserve-mib", "N", "Card memory left free on each card, in MiB (default: 1024)."),
    ("--loop-adapter", "FILE", "A looped model: the adapter and its gates as one GGUF file, made by tools/gemma_loop_pack.py."),
    ("--loop-file", "FILE", "The same as --loop-adapter."),
    ("--loop-passes", "N", "How many times the looped layers run (default: 0, what the adapter says)."),
    ("--loop", "N", "The same as --loop-passes."),
    ("--lora", "FILE", "A LoRA adapter in llama.cpp's GGUF format."),
    ("--lora-scale", "F", "The strength of the LoRA adapter (default: 1)."),
    ("--mtp", "FILE", "The draft model of Gemma 4 (a gemma4-assistant GGUF), which guesses words ahead."),
    ("--mtp-file", "FILE", "The same as --mtp."),
    ("--mtp-draft", "N", "How many words the draft model guesses in one round, 1 to 8 (default: 3)."),
    ("--mtp-min-p", "P", "How sure the draft model has to be for a further guess, from 0 to 1 (default: 0, it always guesses on)."),
    ("--dflash", "FILE", "A DFlash drafter, which guesses a block of words at once."),
    ("--dflash-gpu", "N", "The card the DFlash drafter runs on."),
    ("--dflash-draft", "N", "How many words the DFlash drafter may guess in one round, 1 to 15 (default: 15)."),
    ("--dflash-min-p", "P", "How sure the DFlash drafter has to be for a further guess, from 0 to 1 (default: 0)."),
    ("--dflash-selftest", "N", "For testing: runs the DFlash drafter over N random rows, prints the times and exits."),
    ("--mmproj", "FILE", "The picture reader of the model (mmproj GGUF)."),
    ("--vision", "FILE", "The same as --mmproj."),
    ("--vision-gpus", "LIST", "The cards pictures are read on, with commas between them."),
    ("--image-tokens", "MIN,MAX", "The fewest and the most tokens a picture becomes (default: 0,1120)."),
    ("--image-ids", "A,B,C", "The token ids of a picture, of its beginning and of its end."),
    ("--image-test", "FILE", "For testing: reads one picture, prints the time and exits."),
    ("--eos", "LIST", "The token ids that end an answer, with commas between them."),
    ("--serve", "", "The engine runs as a server."),
    ("--info", "", "Prints what the model file holds and exits."),
    ("--bench", "", "Measures the speed and exits."),
    ("--tokens-file", "FILE", "For testing: a prompt as token ids in a file."),
    ("--gen", "N", "For testing: writes N tokens after --tokens-file."),
    ("--logits-out", "FILE", "For testing: writes the logits of --tokens-file to a file."),
    ("--trace-out", "FILE", "For testing: writes the values inside the model to a file."),
    ("--version", "", "Prints the version and exits."),
];

// The switches the register only names the source of, in the words of Strata's own Terminal.
const SWITCHES: &[(&str, &str)] = &[
    ("STRATA_KVA", "Reads very long prompts faster by approximating part of the work. Answers about long documents can miss or mix up details."),
    ("STRATA_ROUTE_PRIOR", "Prefers the parts of the model already on the graphics card, which makes answers faster on 12 GB cards. In long agent sessions it can repeat itself and give weaker results."),
    ("STRATA_PCIE_FRAC_DEFAULT", "How the work is shared between a Radeon RX 9000 / AI PRO R9700 and the processor. old = the previous, slower way."),
    ("STRATA_PIN_BY_NEED", "Memory is pinned for the card only when it is needed. Answers stay the same."),
];

const GEMMA: &[&str] = &["gemma4", "muse-glimmer"];

/// `strata launch` refuses these models, so what their engine takes can be read and not used.
fn finish_gemma(source: &str) -> Vec<Argument> {
    let mut list = Vec::new();
    add_missing(&mut list, &names_read(source), GEMMA_ENGINE);
    for one in &mut list {
        one.group = "The Gemma engine of Strata".into();
        one.note = "`strata launch`, which Natter starts Strata with, does not take Gemma models. Choose llama.cpp for this one.".into();
    }
    list
}

// ------------------------------------------------------------ asking the installed engines

// A list that was read, until its engine is another build.
static HELD: LazyLock<Mutex<HashMap<String, Vec<Argument>>>> = LazyLock::new(Mutex::default);

fn held(key: String, read: impl FnOnce() -> Result<Vec<Argument>, String>) -> Result<Vec<Argument>, String> {
    if let Some(list) = HELD.lock().unwrap_or_else(|p| p.into_inner()).get(&key) {
        return Ok(list.clone());
    }
    let list = read()?;
    if list.is_empty() {
        return Err("its list of arguments could not be read".into());
    }
    HELD.lock().unwrap_or_else(|p| p.into_inner()).insert(key, list.clone());
    Ok(list)
}

const HELP_WAIT: Duration = Duration::from_secs(20);

// What a program prints for `--help`. It is stopped when it does not come back.
fn printed(mut command: Command) -> Result<String, String> {
    use std::io::Read;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|problem| format!("it could not be asked for its arguments: {problem}"))?;
    let mut pipe = child.stdout.take().ok_or("it could not be asked for its arguments")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let since = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if since.elapsed() < HELP_WAIT => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("it did not answer when asked for its arguments".into());
            }
        }
    }
    reader.join().map_err(|_| "its arguments could not be read".to_string())
}

fn stamp(path: &Path) -> String {
    let changed = fs::metadata(path).and_then(|held| held.modified()).ok();
    format!("{}|{changed:?}", path.display())
}

/// The arguments of a llama-server.
pub fn of_llama(binary: &Path) -> Result<Vec<Argument>, String> {
    // The program beside its libraries may be a small one that a new build leaves as it was.
    let folder = binary.parent().map(stamp).unwrap_or_default();
    held(format!("{}|{folder}", stamp(binary)), || {
        let mut command = Command::new(binary);
        command.arg("--help");
        crate::engines::with_own_libraries(&mut command, binary);
        printed(command).map(|text| finish_llama(read_llama(&text)))
    })
}

/// The arguments of the installed Strata for a model: its architecture, and whether Natter starts it
/// without `strata launch`.
pub fn of_strata(arch: &str, own_start: bool) -> Result<Vec<Argument>, String> {
    let commit = crate::engines::installed_strata().map(|held| held.commit).unwrap_or_default();
    let launch = held(format!("strata launch|{commit}"), || {
        printed(crate::engines::strata_help()).map(|text| read_launch(&text))
    })?;
    let sources = crate::engines::strata_terminal().join("../engine/src");
    if GEMMA.contains(&arch) {
        // A Strata without this engine has nothing for such a model.
        if let Ok(list) = held(format!("strata gemma|{commit}"), || {
            fs::read_to_string(sources.join("gemma/gemma_main.cpp")).map(|text| finish_gemma(&text)).map_err(|p| p.to_string())
        }) {
            return Ok(list);
        }
    }
    let engine = match arch {
        // These have engines of their own that take their options from `strata launch` alone.
        "hy_v4_flash" | "bailing_moe_v3" | "inkling2" | "inkling2_loop" => Vec::new(),
        QWEN36 => held(format!("strata qwen36|{commit}"), || {
            let source = fs::read_to_string(sources.join("qwen35/q36_engine.cu")).map_err(|p| p.to_string())?;
            let from = source.find("strata::qwen35::run(int argc").unwrap_or(0);
            let mut list = Vec::new();
            add_missing(&mut list, &names_read(&source[from..]), QWEN36_ENGINE);
            Ok(list)
        })
        .unwrap_or_default(),
        _ => held(format!("strata engine|{commit}"), || {
            fs::read_to_string(sources.join("program/generate.cpp")).map(|text| read_engine(&text)).map_err(|p| p.to_string())
        })
        .unwrap_or_default(),
    };
    let mut list = finish_strata(launch, engine, own_start, "The engine of Strata");
    let runner = crate::engines::strata_terminal().join("strata_cli/launch/runner.py");
    list.extend(fs::read_to_string(runner).ok().and_then(|text| of_server(&text)));
    let nvidia = crate::engines::installed_strata().is_none_or(|held| held.backend == "cuda");
    let register = crate::engines::strata_terminal().join("data/settings-register.json");
    list.extend(
        held(format!("strata register|{commit}|{nvidia}"), || {
            let home = crate::engines::strata_terminal().join("..");
            read_register(&fs::read_to_string(register).map_err(|p| p.to_string())?, nvidia, |file| inside(&home, file))
        })
        .unwrap_or_default(),
    );
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one<'a>(list: &'a [Argument], name: &str) -> &'a Argument {
        list.iter().find(|held| held.names.iter().any(|n| n == name)).unwrap_or_else(|| panic!("no {name}"))
    }

    const LLAMA: &str = "\
----- common params -----

-h,    --help, --usage                  print usage and exit
-t,    --threads N                      number of CPU threads to use during generation (default: -1)
                                        (env: LLAMA_ARG_THREADS)
-ngl,  --gpu-layers, --n-gpu-layers N   max. number of layers to store in VRAM, either an exact number,
                                        'auto', or 'all' (default: auto)
-kvo,  --kv-offload, -nkvo, --no-kv-offload
                                        whether to enable KV cache offloading (default: enabled)
--swa-full                              use full-size SWA cache (default: false)
                                        [(more
                                        info)](https://github.com/ggml-org/llama.cpp/pull/13194#issuecomment-2868343055)
                                        (env: LLAMA_ARG_SWA_FULL)
-ot,   --override-tensor <tensor name pattern>=<buffer type>,...
                                        override tensor buffer type
-sm,   --split-mode {none,layer,row,tensor}
                                        how to split the model across multiple GPUs, one of:
                                        - none: use one GPU only
                                        - layer (default): split layers and KV across GPUs (pipelined)


----- sampling params -----

--mmproj-auto, --no-mmproj, --no-mmproj-auto
                                        whether to use multimodal projector file (default: enabled)
-lzm,  --lazy-mode MODE                 on-demand reading of certain tensors (default: auto)
                                        - on: read the rows from disk
                                        - off: always keep them resident
--poll <0...100>                        use polling level to wait for work
--spec-type none,draft-mtp,ngram-mod    comma-separated list of types
--draft, --draft-n N                    the argument has been removed. use --spec-draft-n-max
--poll-batch <0|1>                      use polling to wait for work (default: same as --poll)
";

    #[test]
    fn the_list_of_llama_cpp_is_read() {
        let list = finish_llama(read_llama(LLAMA));
        let threads = one(&list, "-t");
        assert_eq!(threads.names, ["-t", "--threads"]);
        assert_eq!((threads.value.as_str(), threads.takes.as_str()), ("N", "a number"));
        assert_eq!(threads.about, "number of CPU threads to use during generation (default: -1)");
        assert_eq!((threads.insert.as_str(), threads.group.as_str()), ("--threads ", "General"));
        let layers = one(&list, "-ngl");
        assert_eq!(layers.names, ["-ngl", "--gpu-layers", "--n-gpu-layers"]);
        assert!(layers.about.ends_with("'auto', or 'all' (default: auto)"), "{}", layers.about);
        assert_eq!(one(&list, "--swa-full").about, "use full-size SWA cache (default: false)");
        assert_eq!(one(&list, "--swa-full").insert, "--swa-full");
        let tensor = one(&list, "-ot");
        assert_eq!(tensor.value, "<tensor name pattern>=<buffer type>,...");
        assert_eq!(tensor.about, "override tensor buffer type");
        let split = one(&list, "-sm");
        assert_eq!(split.takes, "one of: none, layer, row, tensor");
        assert_eq!(split.about.lines().count(), 3);
        assert_eq!(one(&list, "--poll-batch").takes, "one of: 0, 1");
        assert_eq!(one(&list, "--poll-batch").group, "Sampling");
        assert_eq!(one(&list, "--poll").takes, "a number from 0 to 100");
        assert_eq!(one(&list, "-lzm").takes, "one of: on, off");
        assert_eq!(one(&list, "--spec-type").takes, "one or more of these, with commas between them: none, draft-mtp, ngram-mod");
        assert!(!list.iter().any(|held| held.names.contains(&"--draft".to_string())));
        assert_eq!(one(&list, "-ngl").takes, "a number, auto or all");
        assert!(one(&list, "--help").insert.is_empty());
    }

    #[test]
    fn an_argument_and_its_off_switch_are_two() {
        let list = finish_llama(read_llama(LLAMA));
        assert_eq!(one(&list, "--mmproj-auto").names, ["--mmproj-auto"]);
        assert_eq!(one(&list, "--no-mmproj").names, ["--no-mmproj", "--no-mmproj-auto"]);
        assert_eq!(one(&list, "-kvo").names, ["-kvo", "--kv-offload"]);
        let off = one(&list, "-nkvo");
        assert_eq!(off.names, ["-nkvo", "--no-kv-offload"]);
        assert_eq!((off.insert.as_str(), off.note.as_str()), ("--no-kv-offload", "Switches --kv-offload off."));
    }

    const LAUNCH: &str = "\
usage: strata launch [-h] [--context SIZE]

Set up a model.

options:
  -h, --help            show this help message and exit

what to run:
  --context SIZE        how much text it remembers at once: 32k or a number
  --vision off|on|gpu|cpu
                        let the model read pictures
  --port N              port (default 8080)
  --effort off|low|high|xhigh
                        Qwen4-35B-A3B only: how hard it thinks
  --deterministic       the same answer on every run

examples:
  strata launch --plan --model q2_0                show what would happen
";

    const ENGINE: &str = r#"
void usage() {
    std::fprintf(stderr,
                 "strata generate --pack DIR [options]\n"
                 "\n"
                 "  --pack DIR           the \"pack\" directory,\n"
                 "                       with more\n"
                 "  --ple-io direct|mmap|ram  n-gram table reads. \"direct\" (default):\n"
                 "                       unbuffered\n"
                 "  --kv fp16|int8       KV storage\n"
                 "  --kv q4_0            4-bit K/V\n"
                 "  --batch N / --slots N  --serve (opt-in): together\n"
                 "  --yarn-ext-factor F --yarn-attn-factor F\n"
                 "                       YaRN's knobs\n"
                 "  --trim-stage-weights a layer split (the default): 3%% less\n"
                 "  --control-vector-layer-range A B  the layers it follows\n"
                 "  --deterministic      the same answer\n");
}
int main() {
    if (a == "--pack") {}
    else if (a == "--pcie-frac") {}
    else if (a == "--brand-new") {}
}
"#;

    #[test]
    fn the_list_of_the_engine_is_read_from_its_source() {
        let list = read_engine(ENGINE);
        let table = one(&list, "--ple-io");
        assert_eq!(table.takes, "one of: direct, mmap, ram");
        assert!(table.about.starts_with("How the n-gram table"), "{}", table.about);
        assert_eq!(one(&list, "--pack").about, "the \"pack\" directory, with more");
        assert_eq!(one(&list, "--kv").takes, "one of: fp16, int8, q4_0");
        assert_eq!(one(&list, "--kv").about, "KV storage\nq4_0: 4-bit K/V");
        assert_eq!(one(&list, "--batch").names, ["--batch", "--slots"]);
        assert_eq!(one(&list, "--slots").about, "--serve (opt-in): together");
        for name in ["--yarn-ext-factor", "--yarn-attn-factor"] {
            assert_eq!(one(&list, name).value, "F");
            assert!(one(&list, name).about.starts_with("With --rope-scaling yarn"));
        }
        assert_eq!(one(&list, "--trim-stage-weights").value, "");
        assert_eq!(one(&list, "--trim-stage-weights").about, "a layer split (the default): 3% less");
        assert_eq!(one(&list, "--control-vector-layer-range").value, "A B");
        // Those it says nothing about are there too.
        assert!(one(&list, "--pcie-frac").about.starts_with("The share of the experts"));
        assert!(one(&list, "--brand-new").about.contains("does not describe"));
    }

    #[test]
    fn each_option_of_strata_is_written_the_way_that_reaches_it() {
        let list = finish_strata(read_launch(LAUNCH), read_engine(ENGINE), false, "engine");
        assert_eq!(one(&list, "--context").insert, "--context ");
        assert_eq!(one(&list, "--vision").about, "let the model read pictures");
        assert_eq!(one(&list, "--port").note, STRATA_FIXED);
        assert_eq!(one(&list, "--port").insert, "");
        assert_eq!(one(&list, "--ple-io").insert, "--ple-io ");
        assert_eq!(one(&list, "--pcie-frac").insert, "--pcie-frac ");
        assert_eq!(one(&list, "--kv").insert, "--set kv=");
        assert_eq!(one(&list, "--trim-stage-weights").insert, "--set trim-stage-weights=on");
        assert!(one(&list, "--pack").insert.is_empty());
        assert_eq!(one(&list, "--deterministic").insert, "--deterministic");
        assert_eq!(list.iter().filter(|held| held.names.contains(&"--deterministic".to_string())).count(), 1);
    }

    #[test]
    fn a_model_that_does_not_go_through_launch_is_shown_what_works_for_it() {
        let list = finish_strata(read_launch(LAUNCH), read_engine(ENGINE), true, "engine");
        assert_eq!(one(&list, "--context").insert, "--context ");
        assert_eq!(one(&list, "--deterministic").insert, "--set deterministic=on");
        assert!(one(&list, "--effort").insert.is_empty());
        assert!(one(&list, "--effort").note.starts_with("Only for Qwen4-35B-A3B"));
    }

    #[test]
    fn the_settings_of_the_environment_are_read_from_the_register() {
        let text = r#"{"settings": [
            {"name": "STRATA_LONG", "backends": ["cuda-hip"], "parse": "flag", "default_state": "off", "status": "opt-in", "note": "[reviewed] reads long prompts faster"},
            {"name": "STRATA_ROWS", "backends": ["cuda"], "parse": "int", "status": "research", "note": ""},
            {"name": "STRATA_AMD", "backends": ["hip"], "parse": "flag", "status": "opt-in", "note": "x"},
            {"name": "STRATA_MAC", "backends": ["metal"], "parse": "flag", "status": "opt-in", "note": "x"},
            {"name": "STRATA_OLD", "backends": ["cpu"], "parse": "flag", "status": "retired", "note": "x"}]}"#;
        let list = read_register(text, true, |_| None).unwrap();
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list[0].about, "Reads long prompts faster\nDefault: off.");
        assert_eq!((list[0].insert.as_str(), list[0].takes.as_str()), ("--set STRATA_LONG=", "1 for on, 0 for off"));
        assert!(list[1].note.contains("tests") && list[1].takes == "a whole number");
        assert_eq!(read_register(text, false, |_| None).unwrap()[1].names, ["STRATA_AMD"]);
    }

    #[test]
    fn a_setting_is_described_from_the_page_that_names_it() {
        let page = "# STRATA_ROW\n\nOther. Set `STRATA_ROW_MAX` for this. Set `STRATA_ROW=1`\nfor **that**. It is slow. More.\n\n\
                    | `STRATA_CELL=a\\|b` | does a thing |\n";
        assert_eq!(documented(page, "STRATA_ROW").unwrap(), "Set STRATA_ROW=1 for that. It is slow.");
        assert_eq!(documented(page, "STRATA_CELL").unwrap(), "does a thing");
        assert!(documented(page, "STRATA_NONE").is_none());
        let text = r#"{"settings": [{"name": "STRATA_CELL", "backends": ["cpu"], "parse": "flag", "status": "opt-in",
            "note": "[auto] documented for users (docs/A.md:9)", "doc_mentions": ["docs/A.md:9"]}]}"#;
        let list = read_register(text, true, |file| (file == "docs/A.md").then(|| page.to_string())).unwrap();
        assert_eq!(list[0].about, "Does a thing");
        assert!(inside(Path::new("/etc"), "../etc/hostname").is_none() && inside(Path::new("/tmp"), "/etc/hostname").is_none());
    }

    #[test]
    fn every_option_of_autumn_engine_is_described() {
        let list = of_autumn();
        for (name, words) in crate::autumn::OPTIONS {
            let held = one(&list, name);
            assert!(held.about.len() > 20, "{name}");
            assert_eq!(held.value.split_whitespace().count(), *words, "{name}");
        }
        for held in &list {
            for name in &held.names {
                assert!(crate::autumn::OPTIONS.iter().any(|(known, _)| known == name), "{name}");
            }
        }
        assert_eq!(one(&list, "--lora").insert, "--lora ");
        assert!(one(&list, "--port").insert.is_empty());
    }

    // The whole lists of engines on this computer, to be looked through:
    // AN_LLAMA_HELP=file AN_LAUNCH_HELP=file AN_STRATA_SRC=…/engine/src AN_OUT=folder
    //   cargo test -p autumn-natter-core --lib whole_lists -- --ignored
    #[test]
    #[ignore = "reads the engines of this computer"]
    fn whole_lists() {
        let read = |name: &str| fs::read_to_string(std::env::var(name).unwrap()).unwrap();
        let sources = std::path::PathBuf::from(std::env::var("AN_STRATA_SRC").unwrap());
        let engine = read_engine(&fs::read_to_string(sources.join("program/generate.cpp")).unwrap());
        let q36 = fs::read_to_string(sources.join("qwen35/q36_engine.cu")).unwrap();
        let mut small = Vec::new();
        add_missing(&mut small, &names_read(&q36[q36.find("strata::qwen35::run(int argc").unwrap()..]), QWEN36_ENGINE);
        let launch = read_launch(&read("AN_LAUNCH_HELP"));
        let out = std::path::PathBuf::from(std::env::var("AN_OUT").unwrap());
        let mut main = finish_strata(launch.clone(), engine.clone(), false, "The engine of Strata");
        let terminal = sources.join("../../terminal");
        main.extend(of_server(&fs::read_to_string(terminal.join("strata_cli/launch/runner.py")).unwrap()));
        main.extend(read_register(&fs::read_to_string(terminal.join("data/settings-register.json")).unwrap(), true, |file| inside(&terminal.join(".."), file)).unwrap());
        let gemma = finish_gemma(&fs::read_to_string(sources.join("gemma/gemma_main.cpp")).unwrap());
        assert!(!gemma.iter().any(|held| held.about.contains("does not describe")));
        for (name, list) in [
            ("llama", finish_llama(read_llama(&read("AN_LLAMA_HELP")))),
            ("strata", main),
            ("strata-gemma", gemma),
            ("strata-q4", finish_strata(launch.clone(), engine, true, "The engine of Strata")),
            ("strata-q36", finish_strata(launch, small, false, "The engine of Strata")),
            ("autumn", of_autumn()),
        ] {
            for held in &list {
                assert!(held.names.iter().all(|n| n.starts_with('-') || n.starts_with("STRATA_")) && !held.names.is_empty(), "{held:?}");
                assert!(!held.about.is_empty() || !held.takes.is_empty(), "{held:?}");
            }
            fs::write(out.join(format!("{name}.json")), serde_json::to_string_pretty(&list).unwrap()).unwrap();
        }
    }
}

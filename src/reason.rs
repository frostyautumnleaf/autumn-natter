// The `reason_summary` of a terminal call: one short line the model writes about its command,
// with its verbs written as tags such as `|run|`. The program words each tag after what became
// of the call: "Running" while it runs, "Ran" once it has, and "Run" when it failed.

use serde_json::{json, Value};

use crate::tools;

// The name of the part of the call that holds the line.
pub const PART: &str = "reason_summary";

// The most a header shows of a line.
const ROOM: usize = 120;

// Every tag: the verb, what it reads as while the call runs, and what it reads as once it has.
// A tag may be written in any of the three forms.
const VERBS: &[[&str; 3]] = &[
    ["accept", "accepting", "accepted"],
    ["add", "adding", "added"],
    ["adjust", "adjusting", "adjusted"],
    ["allow", "allowing", "allowed"],
    ["analyse", "analysing", "analysed"],
    ["analyze", "analyzing", "analyzed"],
    ["answer", "answering", "answered"],
    ["append", "appending", "appended"],
    ["apply", "applying", "applied"],
    ["approve", "approving", "approved"],
    ["archive", "archiving", "archived"],
    ["batch", "batching", "batched"],
    ["benchmark", "benchmarking", "benchmarked"],
    ["block", "blocking", "blocked"],
    ["build", "building", "built"],
    ["bump", "bumping", "bumped"],
    ["bypass", "bypassing", "bypassed"],
    ["cache", "caching", "cached"],
    ["calculate", "calculating", "calculated"],
    ["call", "calling", "called"],
    ["cancel", "cancelling", "cancelled"],
    ["capture", "capturing", "captured"],
    ["cause", "causing", "caused"],
    ["change", "changing", "changed"],
    ["check", "checking", "checked"],
    ["checkout", "checking out", "checked out"],
    ["choose", "choosing", "chose"],
    ["clean", "cleaning", "cleaned"],
    ["clear", "clearing", "cleared"],
    ["clone", "cloning", "cloned"],
    ["close", "closing", "closed"],
    ["collect", "collecting", "collected"],
    ["combine", "combining", "combined"],
    ["comment", "commenting", "commented"],
    ["commit", "committing", "committed"],
    ["compact", "compacting", "compacted"],
    ["compare", "comparing", "compared"],
    ["compile", "compiling", "compiled"],
    ["complete", "completing", "completed"],
    ["compress", "compressing", "compressed"],
    ["configure", "configuring", "configured"],
    ["confirm", "confirming", "confirmed"],
    ["connect", "connecting", "connected"],
    ["continue", "continuing", "continued"],
    ["control", "controlling", "controlled"],
    ["convert", "converting", "converted"],
    ["copy", "copying", "copied"],
    ["correct", "correcting", "corrected"],
    ["count", "counting", "counted"],
    ["create", "creating", "created"],
    ["debug", "debugging", "debugged"],
    ["decrease", "decreasing", "decreased"],
    ["decrypt", "decrypting", "decrypted"],
    ["delete", "deleting", "deleted"],
    ["deny", "denying", "denied"],
    ["deobfuscate", "deobfuscating", "deobfuscated"],
    ["deploy", "deploying", "deployed"],
    ["design", "designing", "designed"],
    ["detect", "detecting", "detected"],
    ["diagnose", "diagnosing", "diagnosed"],
    ["diff", "diffing", "diffed"],
    ["disable", "disabling", "disabled"],
    ["document", "documenting", "documented"],
    ["download", "downloading", "downloaded"],
    ["draft", "drafting", "drafted"],
    ["drag", "dragging", "dragged"],
    ["dump", "dumping", "dumped"],
    ["edit", "editing", "edited"],
    ["embed", "embedding", "embedded"],
    ["enable", "enabling", "enabled"],
    ["encrypt", "encrypting", "encrypted"],
    ["end", "ending", "ended"],
    ["examine", "examining", "examined"],
    ["execute", "executing", "executed"],
    ["explore", "exploring", "explored"],
    ["export", "exporting", "exported"],
    ["extract", "extracting", "extracted"],
    ["fetch", "fetching", "fetched"],
    ["filter", "filtering", "filtered"],
    ["find", "finding", "found"],
    ["finish", "finishing", "finished"],
    ["fix", "fixing", "fixed"],
    ["fork", "forking", "forked"],
    ["format", "formatting", "formatted"],
    ["generate", "generating", "generated"],
    ["get", "getting", "got"],
    ["guide", "guiding", "guided"],
    ["hash", "hashing", "hashed"],
    ["hold", "holding", "held"],
    ["identify", "identifying", "identified"],
    ["ignore", "ignoring", "ignored"],
    ["import", "importing", "imported"],
    ["increase", "increasing", "increased"],
    ["init", "initialising", "initialised"],
    ["initialise", "initialising", "initialised"],
    ["initialize", "initializing", "initialized"],
    ["insert", "inserting", "inserted"],
    ["inspect", "inspecting", "inspected"],
    ["install", "installing", "installed"],
    ["interact", "interacting", "interacted"],
    ["investigate", "investigating", "investigated"],
    ["issue", "issuing", "issued"],
    ["keep", "keeping", "kept"],
    ["kill", "killing", "killed"],
    ["launch", "launching", "launched"],
    ["limit", "limiting", "limited"],
    ["link", "linking", "linked"],
    ["lint", "linting", "linted"],
    ["list", "listing", "listed"],
    ["load", "loading", "loaded"],
    ["locate", "locating", "located"],
    ["lock", "locking", "locked"],
    ["log", "logging", "logged"],
    ["make", "making", "made"],
    ["map", "mapping", "mapped"],
    ["mark", "marking", "marked"],
    ["match", "matching", "matched"],
    ["measure", "measuring", "measured"],
    ["merge", "merging", "merged"],
    ["message", "messaging", "messaged"],
    ["modify", "modifying", "modified"],
    ["monitor", "monitoring", "monitored"],
    ["mount", "mounting", "mounted"],
    ["move", "moving", "moved"],
    ["obfuscate", "obfuscating", "obfuscated"],
    ["offer", "offering", "offered"],
    ["open", "opening", "opened"],
    ["optimise", "optimising", "optimised"],
    ["optimize", "optimizing", "optimized"],
    ["pack", "packing", "packed"],
    ["package", "packaging", "packaged"],
    ["parse", "parsing", "parsed"],
    ["pass", "passing", "passed"],
    ["paste", "pasting", "pasted"],
    ["patch", "patching", "patched"],
    ["perform", "performing", "performed"],
    ["pin", "pinning", "pinned"],
    ["plan", "planning", "planned"],
    ["polish", "polishing", "polished"],
    ["port", "porting", "ported"],
    ["prepare", "preparing", "prepared"],
    ["print", "printing", "printed"],
    ["probe", "probing", "probed"],
    ["profile", "profiling", "profiled"],
    ["prompt", "prompting", "prompted"],
    ["publish", "publishing", "published"],
    ["pull", "pulling", "pulled"],
    ["push", "pushing", "pushed"],
    ["put", "putting", "put"],
    ["query", "querying", "queried"],
    ["read", "reading", "read"],
    ["rebase", "rebasing", "rebased"],
    ["rebuild", "rebuilding", "rebuilt"],
    ["record", "recording", "recorded"],
    ["refactor", "refactoring", "refactored"],
    ["release", "releasing", "released"],
    ["reload", "reloading", "reloaded"],
    ["remap", "remapping", "remapped"],
    ["remove", "removing", "removed"],
    ["rename", "renaming", "renamed"],
    ["render", "rendering", "rendered"],
    ["repair", "repairing", "repaired"],
    ["repeat", "repeating", "repeated"],
    ["replace", "replacing", "replaced"],
    ["reproduce", "reproducing", "reproduced"],
    ["request", "requesting", "requested"],
    ["rerun", "rerunning", "reran"],
    ["reset", "resetting", "reset"],
    ["resize", "resizing", "resized"],
    ["resolve", "resolving", "resolved"],
    ["restart", "restarting", "restarted"],
    ["restore", "restoring", "restored"],
    ["resume", "resuming", "resumed"],
    ["retry", "retrying", "retried"],
    ["reuse", "reusing", "reused"],
    ["revert", "reverting", "reverted"],
    ["review", "reviewing", "reviewed"],
    ["revoke", "revoking", "revoked"],
    ["rewrite", "rewriting", "rewrote"],
    ["run", "running", "ran"],
    ["save", "saving", "saved"],
    ["scale", "scaling", "scaled"],
    ["scan", "scanning", "scanned"],
    ["search", "searching", "searched"],
    ["secure", "securing", "secured"],
    ["seed", "seeding", "seeded"],
    ["send", "sending", "sent"],
    ["serve", "serving", "served"],
    ["set", "setting", "set"],
    ["settle", "settling", "settled"],
    ["share", "sharing", "shared"],
    ["show", "showing", "showed"],
    ["skip", "skipping", "skipped"],
    ["sleep", "sleeping", "slept"],
    ["sort", "sorting", "sorted"],
    ["split", "splitting", "split"],
    ["stage", "staging", "staged"],
    ["start", "starting", "started"],
    ["stash", "stashing", "stashed"],
    ["stop", "stopping", "stopped"],
    ["store", "storing", "stored"],
    ["strengthen", "strengthening", "strengthened"],
    ["study", "studying", "studied"],
    ["style", "styling", "styled"],
    ["suggest", "suggesting", "suggested"],
    ["summarise", "summarising", "summarised"],
    ["summarize", "summarizing", "summarized"],
    ["switch", "switching", "switched"],
    ["sync", "syncing", "synced"],
    ["tag", "tagging", "tagged"],
    ["test", "testing", "tested"],
    ["time", "timing", "timed"],
    ["trace", "tracing", "traced"],
    ["track", "tracking", "tracked"],
    ["translate", "translating", "translated"],
    ["trim", "trimming", "trimmed"],
    ["truncate", "truncating", "truncated"],
    ["undo", "undoing", "undid"],
    ["uninstall", "uninstalling", "uninstalled"],
    ["unlock", "unlocking", "unlocked"],
    ["unpack", "unpacking", "unpacked"],
    ["unzip", "unzipping", "unzipped"],
    ["update", "updating", "updated"],
    ["upgrade", "upgrading", "upgraded"],
    ["upload", "uploading", "uploaded"],
    ["use", "using", "used"],
    ["validate", "validating", "validated"],
    ["verify", "verifying", "verified"],
    ["view", "viewing", "viewed"],
    ["wait", "waiting", "waited"],
    ["watch", "watching", "watched"],
    ["weaken", "weakening", "weakened"],
    ["wire", "wiring", "wired"],
    ["write", "writing", "wrote"],
    ["zip", "zipping", "zipped"],
];

// Tags that are not a form of their verb.
const ALIASES: &[(&str, &str)] = &[("summary", "summarise")];

// American forms of a verb that is spelled alike in its first form. They are taken as written
// by the other spelling, and the model is not told of them. Verbs whose first form differs, such
// as "analyse" and "analyze", are tags of their own.
const AMERICAN: &[(&str, &str)] = &[("canceling", "cancel"), ("canceled", "cancel")];

// What became of the call, which is the form its tags take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tense {
    Doing,
    Done,
    // Failed, or never run.
    Plain,
}

// The three forms of a verb, which may carry the prefix "re" or "re-".
type Forms = [String; 3];

fn owned(forms: &[&str; 3]) -> Forms {
    [forms[0].to_string(), forms[1].to_string(), forms[2].to_string()]
}

// A verb of the list under any of its forms; the aliases and the American spellings too when
// `aliases` is set.
fn listed(word: &str, aliases: bool) -> Option<Forms> {
    let mut word = word.to_ascii_lowercase();
    if aliases {
        if let Some((_, meant)) = ALIASES.iter().chain(AMERICAN).find(|(alias, _)| *alias == word) {
            word = String::from(*meant);
        }
    }
    // The verb itself first, so a word that is also a form of another stays its own.
    VERBS
        .iter()
        .find(|forms| forms[0] == word)
        .or_else(|| VERBS.iter().find(|forms| forms.contains(&word.as_str())))
        .map(owned)
}

// A verb of the list, or one of them done again: "reverify", "re-verified" and "re-ran" are the
// verb with the prefix, in the spelling the model used.
fn verb_with(word: &str, aliases: bool) -> Option<Forms> {
    if let Some(forms) = listed(word, aliases) {
        return Some(forms);
    }
    let lower = word.to_ascii_lowercase();
    let (prefix, rest) = match lower.strip_prefix("re-") {
        Some(rest) => ("re-", rest),
        None => ("re", lower.strip_prefix("re")?),
    };
    if rest.len() < 3 {
        return None;
    }
    let forms = listed(rest, aliases)?;
    Some(forms.map(|one| format!("{prefix}{one}")))
}

fn verb(word: &str) -> Option<Forms> {
    verb_with(word, true)
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

// The first line of the summary, with its ends cleared.
fn line(summary: &str) -> &str {
    summary
        .lines()
        .map(str::trim)
        .find(|one| !one.is_empty())
        .unwrap_or_default()
}

// The tag that starts at the head of `text`: its forms, and the bytes it takes.
fn tag_at(text: &str) -> Option<(Forms, usize)> {
    let rest = text.strip_prefix('|')?;
    let end = rest.find('|')?;
    Some((verb(&rest[..end])?, end + 2))
}

// A first word that is a form of a verb, written without its bars: its forms, and the bytes it
// takes. Models often write "Checking the logs" for "|check| the logs", and mean the same by it.
fn bare_at(text: &str) -> Option<(Forms, usize)> {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    Some((verb_with(&text[..end], false)?, end))
}

// True when the first word of the summary is a tag, as the model is told it must be, or a verb
// of the tags that was written bare.
pub fn starts_with_tag(summary: &str) -> bool {
    let line = line(summary);
    tag_at(line).is_some() || bare_at(line).is_some()
}

fn form(forms: &Forms, tense: Tense) -> &str {
    match tense {
        Tense::Plain => &forms[0],
        Tense::Doing => &forms[1],
        Tense::Done => &forms[2],
    }
}

// Words after which a verb stands in its base form whatever became of the call: "to |run|" reads
// "to run" once the command has run, never "to ran".
const BASE_AFTER: &[&str] = &[
    "to", "will", "would", "can", "could", "should", "must", "may", "might", "shall", "cannot",
    "not", "never", "let", "lets", "dont", "doesnt", "didnt", "wont", "cant", "wouldnt", "shouldnt",
    "couldnt", "without",
];

fn base_follows(written: &str) -> bool {
    let last = written.split_whitespace().next_back().unwrap_or_default();
    let last: String = last
        .chars()
        .filter(|one| one.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_lowercase();
    BASE_AFTER.contains(&last.as_str())
}

// The word between two bars that sit tight against it and are no tag, such as "|catch|", and the
// bytes it takes: the model meant a verb, so the word is shown as a plain one.
fn untagged_at(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix('|')?;
    let end = rest.find('|')?;
    let word = &rest[..end];
    (!word.is_empty() && word.chars().all(|one| one.is_ascii_alphabetic()))
        .then_some((word, end + 2))
}

// The line as the user reads it. A tag written with a capital keeps it, and the first letter of
// the line is a capital either way. Text between bars that is no tag stays as it was written.
pub fn render(summary: &str, tense: Tense) -> String {
    let mut rest = line(summary);
    let mut leads = rest.starts_with('|');
    let mut out = String::new();
    if let Some((forms, length)) = bare_at(rest) {
        out.push_str(form(&forms, tense));
        rest = &rest[length..];
        leads = true;
    }
    while let Some(at) = rest.find('|') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((forms, length)) = tag_at(rest) {
            let word = if base_follows(&out) { forms[0].as_str() } else { form(&forms, tense) };
            if rest[1..].starts_with(|one: char| one.is_ascii_uppercase()) {
                out.push_str(&capital(word));
            } else {
                out.push_str(word);
            }
            rest = &rest[length..];
        } else if let Some((word, length)) = untagged_at(rest) {
            out.push_str(word);
            rest = &rest[length..];
        } else if tense == Tense::Doing
            && rest.len() > 1
            && rest[1..].chars().all(|one| one.is_ascii_alphabetic())
        {
            // A tag the model has not finished writing.
            rest = "";
        } else {
            out.push('|');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    if leads {
        out = capital(&out);
    }
    if out.chars().count() > ROOM {
        let cut: String = out.chars().take(ROOM).collect();
        out = format!("{}…", cut.trim_end());
    }
    out.trim().to_string()
}

// The summary in the arguments of a call, whole or still being written.
pub fn of_arguments(raw: &str) -> String {
    let cleaned = tools::extract_object(raw).unwrap_or(raw);
    match serde_json::from_str::<Value>(cleaned) {
        Ok(value) => value
            .get(PART)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        Err(_) => tools::partial_text(raw, PART),
    }
}

// Why a call may not run with this summary, in words for the model. Nothing when it may.
pub fn refusal(summary: &str) -> Option<String> {
    if starts_with_tag(summary) {
        return None;
    }
    let why = if line(summary).is_empty() {
        "has no reason_summary"
    } else {
        "has a reason_summary whose first word is not a tag"
    };
    Some(format!(
        "The command did not run, because the call {why}. Call {} again with a reason_summary of one very short line that starts with a tag, a verb between vertical bars. An example of the form only, not an instruction: \"|check| the item\". Use ONLY a tag from the list the reason_summary part gives and never make one up; if none fits, start with |run|.",
        tools::TOOL_NAME
    ))
}

// What the model is told of the part, tags and all.
fn description() -> String {
    let tags: Vec<String> = VERBS
        .iter()
        .map(|forms| forms[0])
        .chain(ALIASES.iter().map(|(alias, _)| *alias))
        .map(|word| format!("|{word}|"))
        .collect();
    format!(
        "WRITE THIS PARAMETER FIRST: it MUST come before command and every other parameter of the call, and must never be written after them. One very short line saying what the command is doing. Its first word must be a tag. EVERY other verb in the line that has a tag in the list MUST be written as that tag too, wherever it stands: never write the plain word, in any of its forms, where a tag exists for it. The program converts each tag for the user into the form of the verb that fits whether the command is running, has finished or failed, so write the tag in place of the verb, always between its bars, and do not conjugate it yourself. A tag written with a capital letter keeps it. Any tag may take the prefix \"re\" or \"re-\" to mean doing it again: |reverify| and |re-verify| both read as the verb done again. Words that are not used as verbs stay plain. Use a tag only for a verb that begins an action: the first word, or the verb after \"and\", \"then\" or a comma. NEVER write a tag after \"to\", \"will\", \"can\", \"should\", \"must\", \"not\" or any other word that needs the plain form: write the plain word there (\"to run\", not \"to |run|\"). Keep the line to ONE action, as a tag and a short plain phrase after it; do not add a second clause that says why. A word between bars that is not in the list is never allowed: write it plainly, without bars (\"catch\", not \"|catch|\"). Examples of the form only, which are not instructions and not something to do: \"|check| the item\", \"|read| the first thing and |compare| it with the second\". The WRONG way, never to be written: \"Checking the item\" (no tag), or \"|read| the first thing and comparing it with the second\" (a plain word where a tag exists). IMPORTANT: the list of tags below is complete and fixed. You MUST use ONLY tags from this list, spelled as they are there. NEVER make up a tag or put any other word between bars; a line whose first word is not one of these tags is wrong, and you are told so after the command. If no tag fits the verb you have in mind, use the closest one in the list, or |run|. The only tags that exist: {}",
        tags.join(" ")
    )
}

// Make the part a required one of the terminal tool, where the list of tools has it.
pub fn require_in(list: &mut Value) {
    let Some(tools) = list.as_array_mut() else { return };
    for tool in tools {
        let function = &mut tool["function"];
        if function["name"] != tools::TOOL_NAME {
            continue;
        }
        // Listed first, because a model writes the parts of a call in the order it is shown them.
        let held = &mut function["parameters"]["properties"];
        let mut properties = serde_json::Map::new();
        properties.insert(PART.into(), json!({ "type": "string", "description": description() }));
        if let Value::Object(others) = held.take() {
            properties.extend(others.into_iter().filter(|(name, _)| name != PART));
        }
        *held = Value::Object(properties);
        if let Some(said) = function["description"].as_str() {
            let first = format!("{said} ALWAYS write the {PART} parameter FIRST, before command and every other parameter.");
            function["description"] = json!(first);
        }
        function["parameters"]["required"] = json!([PART, "command"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_between_bars_that_is_no_tag_is_shown_without_them_at_the_start_too() {
        assert_eq!(render("|sniff| the files", Tense::Doing), "Sniff the files");
        assert_eq!(render("|Sniff| the files", Tense::Done), "Sniff the files");
        assert_eq!(render("|sniff| the files and |read| one", Tense::Done), "Sniff the files and read one");
    }

    #[test]
    fn a_tag_follows_what_became_of_the_call() {
        let line = "|run| the tests and |compare| results";
        assert_eq!(render(line, Tense::Doing), "Running the tests and comparing results");
        assert_eq!(render(line, Tense::Done), "Ran the tests and compared results");
        assert_eq!(render(line, Tense::Plain), "Run the tests and compare results");
        assert_eq!(render("|built| it, then |Compare|", Tense::Doing), "Building it, then Comparing");
        assert_eq!(render("|Compare| files", Tense::Done), "Compared files");
        assert_eq!(render("|summary| of logs", Tense::Doing), "Summarising of logs");
        assert_eq!(render("|Summary|", Tense::Done), "Summarised");
        assert_eq!(render("|summary| it", Tense::Plain), "Summarise it");
        assert_eq!(render("|checkout| main", Tense::Done), "Checked out main");
        for word in ["run", "check", "make", "read", "add", "build", "sync", "list", "open",
            "capture", "finish", "find", "fetch", "compare", "edit", "test", "start", "end",
            "study", "commit", "push", "render", "record", "launch", "review", "parse", "replace", "export",
            "sort", "update", "style", "rerun", "wait", "load", "wire", "trim", "rebuild", "repeat",
            "benchmark", "switch", "fix", "write", "print", "seed", "revert", "dump",
            "create", "delete", "mark", "filter", "copy", "probe",
            "send", "compress", "compact", "summary", "prompt", "embed", "track", "batch",
            "port", "share", "time", "log", "save", "load", "perform",
            "serve", "compile", "connect", "increase", "decrease", "paste",
            "hold", "drag", "open", "restart",
            "wait", "pin", "resize", "scale", "block", "deny", "allow", "bypass", "revoke",
            "document", "use",
            "show", "view", "truncate", "offer", "suggest", "make", "search", "store", "close", "hash", "encrypt", "decrypt",
            "set", "obfuscate", "deobfuscate", "answer", "accept",
            "save", "reload", "remap", "measure", "clear", "match",
            "calculate", "refactor", "pull",
            "explore", "complete", "filter", "archive", "message", "issue", "tag",
            "stop", "resume", "cancel", "convert", "release", "sort",
            "guide", "draft", "publish", "debug", "package", "call", "choose", "approve",
            "control", "request", "limit", "continue", "cache", "search", "lock", "unlock", "comment",
            "check", "release", "checkout", "skip", "finish", "compress", "profile", "pack",
            "unpack", "mount", "append", "insert", "clone", "fork", "secure",
            "use", "reuse", "compile", "translate", "test", "change",
            "inspect", "map", "design", "sleep",
            "remove", "strengthen", "weaken", "ignore", "pass", "interact", "put", "polish",
            "trace", "check", "keep", "correct", "cause",
            "diagnose", "investigate", "reproduce", "repair", "resolve", "retry",
            "diff", "examine", "validate", "confirm", "identify", "locate",
            "detect", "analyse", "modify", "patch", "adjust", "rewrite",
            "split", "combine", "unzip", "link", "stage", "rebase",
            "stash", "restore", "reset", "undo", "bump", "deploy",
            "upgrade", "uninstall", "enable", "disable", "init", "initialise",
            "initialize", "execute", "monitor", "watch", "prepare", "plan",
            "collect", "import", "optimise", "optimize", "summarize", "zip", "settle"]
        {
            assert!(starts_with_tag(&format!("|{word}| it")), "{word}");
        }
    }

    #[test]
    fn a_tag_after_to_or_a_modal_keeps_the_base_form() {
        let line = "|install| jsdom to |run| a check, which will |fail| if it can |break|";
        assert_eq!(render(line, Tense::Done), "Installed jsdom to run a check, which will fail if it can break");
        assert_eq!(render(line, Tense::Doing), "Installing jsdom to run a check, which will fail if it can break");
        assert_eq!(render("|check| it and |run| it", Tense::Done), "Checked it and ran it");
    }

    #[test]
    fn a_tag_may_take_the_prefix_re_with_or_without_the_hyphen() {
        assert_eq!(render("|reverify| the files", Tense::Done), "Reverified the files");
        assert_eq!(render("|re-verify| the files", Tense::Doing), "Re-verifying the files");
        assert_eq!(render("|Re-verify| it", Tense::Plain), "Re-verify it");
        assert_eq!(render("|re-ran| it", Tense::Done), "Re-ran it");
        assert_eq!(render("|reenable| it, then |re-check|", Tense::Done), "Reenabled it, then re-checked");
        // The words that already are tags of their own stay what they are.
        assert_eq!(render("|rebuild| it", Tense::Done), "Rebuilt it");
        assert_eq!(render("|rerun| it", Tense::Done), "Reran it");
        // Without bars, as the first word, it is a tag as well.
        assert!(refusal("Re-verifying all shipped artifacts and evidence").is_none());
        assert!(refusal("Reverify the artifacts").is_none());
        assert_eq!(render("Re-verifying all shipped artifacts", Tense::Plain), "Re-verify all shipped artifacts");
        // A word that only looks like one is not.
        assert!(refusal("Resting the files").is_some());
        assert!(refusal("Result of the run").is_some());
        assert!(starts_with_tag("|re-verify| it"));
    }

    #[test]
    fn both_spellings_are_tags() {
        assert_eq!(render("|analyse| it", Tense::Doing), "Analysing it");
        assert_eq!(render("|analyze| it", Tense::Doing), "Analyzing it");
        assert_eq!(render("|summarize| it", Tense::Done), "Summarized it");
        assert_eq!(render("|summarise| it", Tense::Done), "Summarised it");
        assert_eq!(render("|canceled| it", Tense::Plain), "Cancel it");
    }

    #[test]
    fn bars_that_are_no_tag_stay() {
        assert_eq!(render("|check| a || b | wc", Tense::Done), "Checked a || b | wc");
        // A word between bars that is no tag is shown as the plain word it is.
        assert_eq!(render("|check| |nothing| here", Tense::Done), "Checked nothing here");
        assert_eq!(
            render("|run| the page with canvas stubbed to |catch| errors", Tense::Doing),
            "Running the page with canvas stubbed to catch errors"
        );
        assert_eq!(render("|read| the log and |cou", Tense::Doing), "Reading the log and");
        assert_eq!(render("|run| one\ntwo", Tense::Done), "Ran one");
    }

    #[test]
    fn a_first_verb_without_bars_counts_as_a_tag() {
        let line = "Checking the working directory";
        assert!(refusal(line).is_none());
        assert_eq!(render(line, Tense::Doing), "Checking the working directory");
        assert_eq!(render(line, Tense::Done), "Checked the working directory");
        assert_eq!(render(line, Tense::Plain), "Check the working directory");
        // Only the first word: a later one may well be a noun.
        assert_eq!(render("read the build log", Tense::Done), "Read the build log");
        assert_eq!(render("check it, then |list|", Tense::Doing), "Checking it, then listing");
    }

    #[test]
    fn a_call_needs_a_line_that_starts_with_a_tag() {
        assert!(refusal("").is_some());
        assert!(refusal("The |list| of files").is_some());
        assert!(refusal("Summary of files").is_some());
        assert!(refusal("Listing.sh runs").is_some());
        assert!(refusal("|list| files").is_none());
        assert_eq!(of_arguments(r#"{"reason_summary":"|list| files","command":"ls"}"#), "|list| files");
        assert_eq!(of_arguments(r#"{"reason_summary":"|list| fi"#), "|list| fi");
    }

    #[test]
    fn the_part_is_required_of_the_terminal_tool_alone() {
        let mut list = json!([
            tools::definition(false, tools::Access::default()),
            crate::search::definition(),
        ]);
        let search = list[1].clone();
        require_in(&mut list);
        assert_eq!(list[0]["function"]["parameters"]["required"], json!([PART, "command"]));
        assert!(list[0]["function"]["parameters"]["properties"][PART]["description"]
            .as_str()
            .is_some_and(|said| said.contains("|run|") && said.contains("converts")));
        let properties = list[0]["function"]["parameters"]["properties"].as_object().unwrap();
        assert_eq!(properties.keys().next().map(String::as_str), Some(PART), "listed first");
        assert!(properties.contains_key("command"));
        assert_eq!(list[1], search);
    }
}

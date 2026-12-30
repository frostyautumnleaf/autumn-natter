//! What a finished block of work says over itself in the corporate display: all of its calls in
//! one short sentence, made by the program. "Read a.rs, edited b.rs, edited it again, ran the
//! tests, ran them again" reads as "Edited b.rs and ran the tests".
//!
//! Every call becomes a deed: a verb, what it was done to, and how much it matters. Deeds of one
//! verb are put together, what matters most is said, in the order it was done, and a call that
//! went wrong is told only when nothing after it put it right.

use crate::corporate::{self, WorkBlock};
use crate::{command_words, editfile, reason, search, tools, viewimage};
use serde_json::Value;

// The letters a heading has room for before it is said shorter, and those of one thing in it.
const ROOM: usize = 100;
const THING: usize = 52;
// The things a heading says at most.
const CLAUSES: usize = 4;

// How much a deed matters to the user who reads what was done, from the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Weight {
    // The program's own housekeeping: told only when there is nothing else.
    House,
    Look,
    Run,
    Study,
    Tidy,
    Seek,
    SetUp,
    Act,
    Check,
    Make,
    Ship,
}
use Weight::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Good,
    Bad,
}

/// One thing a call did.
#[derive(Clone, Debug)]
pub struct Deed {
    weight: Weight,
    doing: String,
    done: String,
    // What it was done to, which may be nothing.
    thing: String,
    // How several of them are counted: "files" makes "5 files". Empty where a count of the
    // things would say nothing, so the first of them are named.
    noun: &'static str,
    // How many things this one deed did, where the call only says the number.
    count: usize,
    outcome: Outcome,
    tool: String,
    // The call it was a part of, and the heading of that call, for a block of one call.
    call: String,
    head: String,
}

/// A finished block in words, and the tool whose mark suits it.
#[derive(Debug, PartialEq, Eq)]
pub struct Recap {
    pub head: String,
    pub tool: String,
}

fn lower(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn upper(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

// The first word of a heading as a verb, and what follows it.
fn parted(text: &str) -> (String, &str) {
    let (verb, rest) = text.split_once(' ').unwrap_or((text, ""));
    (lower(verb), rest.trim())
}

fn base_name(path: &str) -> &str {
    let path = path.trim().trim_end_matches(['/', '\\']);
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

// A thing cut at a word, so that one long name does not fill the heading.
fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= THING {
        return text;
    }
    let kept: String = text.chars().take(THING - 1).collect();
    let end = kept.rfind(' ').filter(|at| *at > THING / 2).unwrap_or(kept.len());
    format!("{}…", kept[..end].trim_end_matches([',', ' ', ':', ';']))
}

// How much a verb of the model's own line matters, by its base form.
fn weight_of(verb: &str, rest: &str) -> Weight {
    let about_tests = rest.split(|c: char| !c.is_alphanumeric()).any(|word| {
        matches!(word.to_ascii_lowercase().as_str(), "test" | "tests" | "selftest" | "suite" | "checks" | "checker" | "lint" | "linter" | "clippy" | "benchmark" | "benchmarks")
    });
    match verb {
        "commit" | "push" | "publish" | "release" | "deploy" | "merge" | "send" | "upload" | "share" => Ship,
        "test" | "lint" | "validate" | "verify" | "build" | "rebuild" | "compile" | "benchmark" | "reproduce" => Check,
        "run" | "execute" | "rerun" | "repeat" | "retry" | "check" if about_tests => Check,
        "run" | "execute" | "rerun" | "repeat" | "retry" | "call" | "use" | "perform" | "continue" | "launch" | "start"
        | "restart" | "stop" | "kill" | "serve" | "open" | "close" | "end" | "finish" | "complete" => Run,
        "install" | "uninstall" | "download" | "configure" | "init" | "initialise" | "initialize" | "clone" | "mount" | "pull"
        | "sync" | "upgrade" | "prepare" => SetUp,
        "compare" | "investigate" | "analyse" | "analyze" | "diagnose" | "debug" | "measure" | "review" | "profile" | "study"
        | "explore" | "count" | "trace" | "calculate" | "identify" => Study,
        "read" | "view" | "show" | "list" | "search" | "find" | "inspect" | "check" | "examine" | "locate" | "confirm"
        | "detect" | "scan" | "watch" | "monitor" | "get" | "fetch" | "query" | "print" | "dump" | "probe" | "diff" | "wait"
        | "sleep" | "parse" | "log" | "track" | "load" | "look" | "request" | "collect" | "match" | "time" => Look,
        _ => Make,
    }
}

// How much a deed that `command_words` read out of a command matters, by its past form.
fn weight_of_command(done: &str, thing: &str) -> Weight {
    match done {
        "committed" | "pushed" => Ship,
        "built" | "compiled" => Check,
        "ran" if ["the tests", "the linter"].contains(&thing) || base_name(thing).contains("test") => Check,
        "checked" if ["the build", "types"].contains(&thing) => Check,
        "ran" | "used" | "managed" | "stopped" => Run,
        "installed" | "cloned" | "configured" | "pulled" | "updated" | "added" => SetUp,
        "reviewed" | "compared" | "traced" => Study,
        "removed" | "deleted" | "moved" | "copied" | "linked" | "changed" | "cleaned" | "stashed" | "switched" => Tidy,
        // A repository. A folder is only made for what goes into it.
        "created" if thing == "a repository" => Make,
        "created" => Run,
        "wrote" | "edited" | "formatted" | "applied" | "restored" | "merged" | "rebased" | "reverted" | "reset" => Make,
        _ => Look,
    }
}

// How much a call of a tool of the program matters.
fn weight_of_tool(name: &str) -> Weight {
    use crate::{askuser, background, board, chat_title, cropimage, display, download, goal, media, mockup, orchestra, planning,
        progress_list, python, rag, steps, subchat, suggest, summarise, tasks, toolload, viewpage, viewvideo};
    match name {
        chat_title::NAME | toolload::NAME | summarise::NAME | background::NAME | suggest::NAME | goal::UPDATE_NAME
        | goal::CRITERIA_NAME | goal::PAUSE_NAME | "pc_wait" | "pc_move" | "pc_focus" | "pc_screen" | "pc_note_clear"
        | "pc_draw_erase" | "browser_move_mouse" | "browser_scroll" | "browser_tabs" => House,
        name if progress_list::is_tool(name) => House,
        viewimage::NAME | viewimage::ONE_NAME | viewpage::NAME | viewvideo::NAME | planning::READ_NAME | tasks::VIEW_ALL_NAME
        | tasks::VIEW_ONE_NAME | media::PROBE_NAME | media::CHECK_NAME | mockup::LOOK_NAME | mockup::READ_NAME
        | board::READ_NAME | "browser_snapshot" | "browser_find" | "browser_screenshot" | "browser_history"
        | "browser_read_file" | "pc_list" | "pc_look" | "pc_read" => Look,
        search::NAME | rag::NAME | "browser_navigate" => Seek,
        python::NAME => Run,
        editfile::CREATE_NAME | editfile::EDIT_NAME | cropimage::NAME | media::PROJECT_NAME | media::LAYER_NAME
        | media::CUTOUT_NAME | media::RENDER_NAME | media::EDIT_NAME | media::CAPTIONS_NAME | media::CONVERT_NAME
        | mockup::BOARD_NAME | mockup::EDIT_NAME | mockup::CANVAS_NAME | board::ADD_NAME | board::CHANGE_NAME
        | planning::INIT_NAME | planning::EDIT_NAME | planning::END_NAME | tasks::CREATE_NAME | tasks::CREATE_MANY_NAME
        | tasks::EDIT_NAME | tasks::APPEND_NAME | tasks::COMPLETE_NAME | tasks::CANCEL_NAME | tasks::DELETE_NAME
        | steps::NAME | "browser_edit_file" => Make,
        goal::COMPLETE_NAME => Check,
        askuser::NAME | planning::ASK_NAME | display::NAME | download::NAME => Act,
        name if name.starts_with("browser_") || crate::computer::tools::is_tool(name) => Act,
        name if orchestra::is_tool(name) => Act,
        subchat::CREATE_NAME | subchat::REVIEW_NAME | subchat::REPLY_NAME | subchat::ASK_NAME | subchat::COMPLETE_NAME => Act,
        _ => Run,
    }
}

// The files a tool worked on, as the block names them. A list too long for the block was cut.
fn files_of(block: &WorkBlock) -> Vec<String> {
    block.file.split(", ").map(|one| one.trim_end_matches('…')).filter(|one| !one.is_empty()).map(String::from).collect()
}

/// What one call did. `line` is the line the model wrote over a command, and `still` says that
/// its command goes on in the background.
pub fn deeds(block: &WorkBlock, args: &str, line: &str, still: bool) -> Vec<Deed> {
    let name = block.tool.as_str();
    let outcome = if block.failed { Outcome::Bad } else { Outcome::Good };
    let deed = |weight: Weight, doing: &str, done: &str, thing: &str, noun: &'static str| Deed {
        weight,
        doing: String::from(doing),
        done: String::from(done),
        thing: short(thing),
        noun,
        count: 0,
        outcome,
        tool: String::from(name),
        call: block.id.clone(),
        head: block.head.clone(),
    };
    // What the user stopped neither was done nor went wrong.
    if name.is_empty() || name == "pc_objective" || block.failed && block.output.to_lowercase().contains("stopped by the user") {
        return Vec::new();
    }
    let args = || serde_json::from_str::<Value>(args).unwrap_or(Value::Null);
    let text = |args: &Value, key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    match name {
        tools::TOOL_NAME => of_command(block, line, still, &deed),
        editfile::CREATE_NAME | editfile::EDIT_NAME => {
            let (doing, done) = if name == editfile::CREATE_NAME { ("creating", "created") } else { ("editing", "edited") };
            // The whole path, so that two files of one name are two. It is shortened when it is said.
            vec![Deed { thing: block.file.clone(), ..deed(Make, doing, done, "", "files") }]
        }
        search::NAME => {
            let args = args();
            let (query, url) = (text(&args, "query"), text(&args, "url"));
            if query.is_empty() && !url.is_empty() {
                vec![Deed { count: 1, ..deed(Seek, "reading", "read", host(&url), "pages") }]
            } else {
                vec![deed(Seek, "searching the web", "searched the web", &query, "times")]
            }
        }
        "browser_navigate" => {
            let url = text(&args(), "url");
            let thing = if matches!(url.as_str(), "" | "back" | "forward" | "reload") { "a page" } else { host(&url) };
            vec![Deed { count: 1, ..deed(Seek, "opening", "opened", thing, "pages") }]
        }
        name if viewimage::is_look(name) => {
            let files = files_of(block);
            let many = block.image_count.max(1);
            // A folder or a pattern is one name and many pictures.
            let named = many == 1 && files.len() == 1 && !files[0].contains('*');
            vec![Deed { count: many, thing: if named { files[0].clone() } else { String::new() }, ..deed(Look, "viewing", "viewed", "", "images") }]
        }
        name if crate::cropimage::is_crop(name) => {
            vec![Deed { count: block.image_count.max(1), ..deed(Make, "cropping", "cropped", "", "images") }]
        }
        name if crate::computer::tools::is_tool(name) => vec![of_computer(block, &deed)],
        // A page is worked on in many small calls that say nothing one by one.
        "browser_click" | "browser_type" | "browser_select" | "browser_press_key" | "browser_drag" | "browser_evaluate" => {
            vec![deed(Act, "working on", "worked on", "the page", "")]
        }
        _ => vec![of_tool(name, &deed)],
    }
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    if url.starts_with("file:") {
        return base_name(rest);
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.rsplit('@').next().unwrap_or(host).trim_start_matches("www.")
}

type Maker<'a> = dyn Fn(Weight, &str, &str, &str, &'static str) -> Deed + 'a;

fn of_command(block: &WorkBlock, line: &str, still: bool, deed: &Maker) -> Vec<Deed> {
    let mut found = Vec::new();
    // The line of the model says what the command was for, which no reading of it can.
    if let Some(([plain, doing, done], rest)) = reason::parts(line) {
        found.push(deed(weight_of(&plain, &rest), &doing, &done, rest.trim_end_matches(['.', ':']), ""));
    } else if !line.trim().is_empty() {
        let shown = reason::render(line, reason::Tense::Done);
        let (verb, rest) = parted(&shown);
        found.push(deed(Run, &verb, &verb, rest, ""));
    } else {
        for (doing, done, known) in command_words::each(&block.command) {
            let ((doing, _), (done, thing)) = (parted(&doing), parted(&done));
            if !known {
                found.push(deed(Run, "running", "ran", thing, "commands"));
                continue;
            }
            let made = done == "wrote" && !thing.contains(' ');
            // What a command wrote is a file it made.
            let (doing, done) = if done == "wrote" { (String::from("creating"), String::from("created")) } else { (doing, done) };
            let weight = if made { Make } else { weight_of_command(&done, thing) };
            let named = !thing.starts_with("the ") && !thing.contains(' ');
            let counted = thing.strip_suffix(" files").and_then(|many| many.parse::<usize>().ok());
            let noun = match done.as_str() {
                _ if made => "files",
                "read" | "edited" | "removed" | "moved" | "copied" | "searched" if named || counted.is_some() => "files",
                "listed" if named || counted.is_some() => "folders",
                "ran" if weight == Run => "commands",
                _ => "",
            };
            let mut one = deed(weight, &doing, &done, thing, noun);
            if noun == "files" || noun == "folders" {
                one.count = counted.unwrap_or(1);
                one.thing = if counted.is_some() || thing == "files" { String::new() } else { String::from(thing) };
            } else if noun == "commands" && !thing.contains(' ') {
                one.thing = short(base_name(thing));
            }
            found.push(one);
        }
        if found.is_empty() {
            found.push(deed(Run, "running", "ran", "", "commands"));
        }
        // Of a script that went wrong, what it was mainly for is what went wrong.
        if block.failed {
            let main = found.iter().enumerate().max_by_key(|(at, one)| (one.weight, *at)).map_or(0, |(at, _)| at);
            found = vec![found.swap_remove(main)];
        }
    }
    if still {
        for one in &mut found {
            one.thing = format!("{} {}", one.doing, one.thing).trim().to_string();
            (one.doing, one.done) = (String::from("starting"), String::from("started"));
            one.noun = "";
        }
    }
    found
}

fn of_computer(block: &WorkBlock, deed: &Maker) -> Deed {
    let name = block.tool.as_str();
    let weight = weight_of_tool(name);
    let [doing, done, ..] = crate::computer::words::plain(name).unwrap_or(["Using the computer", "Used the computer", "", ""]);
    let ((doing, _), (plain, about)) = (parted(doing), parted(done));
    if weight == Act && !matches!(name, "pc_note" | "pc_draw" | "pc_highlight") {
        // The heading of the call names the thing it was done to, unless its answer began in some other way.
        let (verb, thing) = parted(&block.head);
        if verb == plain || verb.ends_with("-clicked") {
            return deed(weight, &doing, &verb, thing, "times");
        }
    }
    deed(weight, &doing, &plain, about, "")
}

fn of_tool(name: &str, deed: &Maker) -> Deed {
    let weight = weight_of_tool(name);
    if let Some((server, _)) = crate::mcp::split_tool(name) {
        return deed(weight, "using", "used", &upper(&server.replace('_', " ")), "");
    }
    match corporate::words_of(name) {
        Some([doing, done, _, many]) => {
            let ((doing, _), (done, thing)) = (parted(doing), parted(done));
            // "Created a task" and "Created tasks": several of them are counted.
            let plural = parted(many).1;
            let noun = if plural != thing && !plural.is_empty() { plural } else { "" };
            Deed { count: 1, ..deed(weight, &doing, &done, thing, noun) }
        }
        None => deed(weight, "using", "used", &name.replace('_', " "), ""),
    }
}

// True for one thing named twice: a file goes by its whole path in one call and by a part of it in another.
fn same(noun: &str, one: &str, other: &str) -> bool {
    if one == other || noun != "files" || one.is_empty() || other.is_empty() {
        return one == other;
    }
    let (one, other) = (one.trim_start_matches("./"), other.trim_start_matches("./"));
    let (long, short) = if one.len() > other.len() { (one, other) } else { (other, one) };
    long.strip_suffix(short).is_some_and(|rest| rest.is_empty() || rest.ends_with(['/', '\\']))
}

// The deeds of one verb.
struct Clause {
    weight: Weight,
    done: String,
    things: Vec<String>,
    noun: &'static str,
    count: usize,
    times: usize,
    // True when one of them has no name.
    blank: bool,
    // Where it stands in the sentence.
    at: usize,
    tool: String,
}

fn list(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn often(times: usize) -> String {
    match times {
        2 => String::from("twice"),
        many => format!("{many} times"),
    }
}

impl Clause {
    // The clause with at most `names` things by name.
    fn said(&self, names: usize) -> String {
        let verb = &self.done;
        // "for a" and "for b" are "for a and b".
        let lead = self.things.first().and_then(|one| one.split_once(' ')).map(|(lead, _)| lead)
            .filter(|lead| self.things.len() > 1 && matches!(*lead, "for" | "in" | "to" | "with" | "from" | "on" | "into" | "through" | "at")
                && self.things.iter().all(|one| one.starts_with(&format!("{lead} "))));
        let things: Vec<String> = match (lead, self.noun) {
            (Some(lead), _) => self.things.iter().map(|one| String::from(&one[lead.len() + 1..])).collect(),
            (None, "files" | "folders" | "images") => self.things.iter().map(|one| short(base_name(one))).collect(),
            _ => self.things.clone(),
        };
        let verb = lead.map_or(verb.clone(), |lead| format!("{verb} {lead}"));
        if self.noun == "times" {
            return match things.as_slice() {
                [] => verb,
                [one] if self.times == 1 => if verb == "searched the web" { format!("{verb} for {one}") } else { format!("{verb} {one}") },
                _ if things.len() <= names.min(2) && verb != "searched the web" => format!("{verb} {}", list(&things)),
                _ => format!("{verb} {}", often(self.times)),
            };
        }
        let total = things.len().max(self.count);
        let names = if self.noun == "commands" { names.min(2) } else { names };
        // Three files called index.html are told apart by nothing here.
        let alike = self.noun == "files" && (1..things.len()).any(|at| things[..at].contains(&things[at]));
        if !self.noun.is_empty() && (total > names || alike || things.len() < total) && total > 1 {
            // A plural that counts already, as "tasks to subchats", takes the number before it.
            return format!("{verb} {total} {}{}", self.noun, self.place());
        }
        if things.is_empty() && matches!(self.noun, "files" | "folders") {
            return format!("{verb} files");
        }
        if things.is_empty() {
            let one = if self.noun.is_empty() { String::new() } else { format!("{} {}", if self.noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }, self.noun.trim_end_matches('s')) };
            return format!("{verb} {one}").trim().to_string();
        }
        if things.len() > names {
            let kept = names.saturating_sub(1).max(1);
            return format!("{verb} {} and {} more", things[..kept].join(", "), things.len() - kept);
        }
        let said = format!("{verb} {}", list(&things));
        if self.times > 1 && things.len() == 1 && self.weight == Check { format!("{said} {}", often(self.times)) } else { said }
    }

    // The folder that all of several files are in.
    fn place(&self) -> String {
        let folder = |path: &str| path.rsplit_once('/').map(|(folder, _)| folder.trim_start_matches("./").to_string());
        let first = self.things.first().and_then(|one| folder(one));
        match first {
            Some(first) if self.noun == "files" && !first.is_empty() && self.things.iter().all(|one| folder(one).as_ref() == Some(&first)) => {
                let shown = if first.starts_with('/') || first.chars().count() > 28 { base_name(&first) } else { &first };
                format!(" in {shown}")
            }
            _ => String::new(),
        }
    }
}

// What went wrong and was not put right by what came after it.
fn unsolved(deeds: &[Deed]) -> Vec<&Deed> {
    let any_good = deeds.iter().any(|one| one.outcome == Outcome::Good);
    let mut left: Vec<&Deed> = Vec::new();
    for (at, one) in deeds.iter().enumerate() {
        if one.outcome == Outcome::Good {
            continue;
        }
        let good = |more: &[Deed], test: &dyn Fn(&Deed) -> bool| more.iter().any(|other| other.outcome == Outcome::Good && test(other));
        let solved = match one.weight {
            // A search that finds nothing ends a command as an error does, so a look that failed is
            // told only when nothing at all came of the block.
            House | Look | Study | Tidy | Seek => any_good,
            // The same goes for a command that says nothing of itself, unless the work ended with it.
            Run => good(&deeds[at + 1..], &|other| other.weight >= Run),
            // A file that could not be made may have been there, or edited in place of it.
            _ if one.noun == "files" => good(deeds, &|other| other.weight == Make && other.noun == "files" && same("files", &other.thing, &one.thing)),
            _ => good(&deeds[at + 1..], &|other| other.done == one.done && (other.thing == one.thing || one.weight != Check)),
        };
        if !solved {
            // The same thing that went wrong again is one thing that went wrong.
            left.retain(|was| was.done != one.done || was.thing != one.thing);
            left.push(one);
        }
    }
    left
}

fn went_wrong(deed: &Deed) -> String {
    let thing = if deed.noun == "files" { short(base_name(&deed.thing)) } else { deed.thing.clone() };
    if deed.weight == Check && deed.doing == "running" && thing.starts_with("the ") {
        return format!("{thing} failed");
    }
    match (deed.noun, thing.is_empty()) {
        ("times", _) if deed.done == "searched the web" => String::from("searching the web failed"),
        ("commands", true) => String::from("the command failed"),
        ("files", true) => format!("{} a file failed", deed.doing),
        (_, true) => format!("{} failed", deed.doing),
        _ => format!("{} {thing} failed", deed.doing),
    }
}

fn clauses(deeds: &[Deed]) -> Vec<Clause> {
    let mut out: Vec<Clause> = Vec::new();
    for (at, one) in deeds.iter().enumerate() {
        if one.outcome == Outcome::Bad {
            continue;
        }
        if one.noun == "files" {
            let again = |more: &[Deed], test: &dyn Fn(&Deed) -> bool| {
                more.iter().any(|other| other.outcome == Outcome::Good && other.noun == "files" && test(other) && same("files", &other.thing, &one.thing))
            };
            let (before, after) = (&deeds[..at], &deeds[at + 1..]);
            let told_elsewhere = match one.done.as_str() {
                // What was made here and removed again was only a help, and so was its removal.
                "created" => again(after, &|other| other.done == "removed") && !again(after, &|other| other.weight == Make),
                "removed" => again(before, &|other| other.done == "created") || again(after, &|other| other.weight == Make),
                // A file that was made here and then edited was made.
                "edited" => again(before, &|other| other.done == "created") || again(after, &|other| other.done == "removed"),
                // Nor is it told that a file was read which was then changed.
                _ if one.weight == Look => again(after, &|other| other.weight == Make),
                _ => false,
            };
            if told_elsewhere && !one.thing.is_empty() {
                continue;
            }
        }
        let last = matches!(one.weight, Check | Ship);
        match out.iter_mut().find(|was| was.done == one.done && was.noun == one.noun && (was.weight == Check) == (one.weight == Check)) {
            Some(was) => {
                if one.weight > was.weight {
                    was.weight = one.weight;
                    was.tool.clone_from(&one.tool);
                }
                if last {
                    was.at = at;
                }
                was.times += 1;
                was.blank |= one.thing.is_empty();
                let again = !one.thing.is_empty() && was.things.iter().any(|thing| same(one.noun, thing, &one.thing));
                // The same file again is one file, and "a task" again is another task.
                if !again || !matches!(one.noun, "files" | "folders" | "images") {
                    was.count += one.count;
                }
                if !again && !one.thing.is_empty() {
                    was.things.push(one.thing.clone());
                }
            }
            None => out.push(Clause {
                weight: one.weight,
                done: one.done.clone(),
                things: if one.thing.is_empty() { Vec::new() } else { vec![one.thing.clone()] },
                noun: one.noun,
                count: one.count,
                times: 1,
                blank: one.thing.is_empty(),
                at,
                tool: one.tool.clone(),
            }),
        }
    }
    for one in &mut out {
        // Commands of no name are counted by the call.
        if one.noun == "commands" {
            one.count = if one.blank { one.times } else { 0 };
        }
    }
    out
}

/// What the calls of a finished block did, in one short sentence. Nothing for a block of no calls.
pub fn recap(deeds: &[Deed]) -> Option<Recap> {
    let first = deeds.first()?;
    // One call has a heading that says more than any summary of it.
    if deeds.iter().all(|one| one.call == first.call) && !first.head.is_empty() {
        return Some(Recap { head: first.head.clone(), tool: first.tool.clone() });
    }
    let wrong = unsolved(deeds);
    let mut said = clauses(deeds);
    said.sort_by(|a, b| b.weight.cmp(&a.weight).then(b.times.cmp(&a.times)).then(a.at.cmp(&b.at)));
    if said.iter().any(|one| one.weight > House) {
        said.retain(|one| one.weight > House);
    }
    // "Searched for the port and searched 2 files" is told by the first of them.
    let verbs: Vec<String> = said.iter().map(|one| one.done.clone()).collect();
    let mut at = 0;
    said.retain(|one| {
        at += 1;
        one.done != "searched" || !verbs[..at - 1].contains(&one.done)
    });
    // Commands that say nothing of themselves, and looking about, are only told where little else is.
    let strong = said.iter().filter(|one| one.weight > Run).count();
    let room = CLAUSES - usize::from(!wrong.is_empty()).min(CLAUSES - 1);
    let keep = if strong >= 2 { strong.min(room) } else if strong == 1 { room.min(2) } else { room };
    said.truncate(keep.max(1));
    let tool = said.first().map(|one| one.tool.clone()).or_else(|| wrong.first().map(|one| one.tool.clone()))?;

    let trouble = match wrong.as_slice() {
        [] => String::new(),
        [one] => went_wrong(one),
        many => format!("{} steps failed", many.len()),
    };
    let mut names = 3;
    loop {
        let mut order: Vec<&Clause> = said.iter().collect();
        order.sort_by_key(|one| one.at);
        let mut parts: Vec<String> = order.iter().map(|one| one.said(names)).collect();
        // "Viewed a video and viewed 5 images" is "viewed a video and 5 images".
        for at in (1..parts.len()).rev() {
            let verb = format!("{} ", order[at].done);
            if order[at - 1].done == order[at].done && order[at].weight != Check && order[at - 1].weight != Check
                && !parts[at - 1].contains(" and ") && !parts[at].contains(" and ") && parts[at].starts_with(&verb)
            {
                let more = parts.remove(at);
                parts[at - 1] = format!("{} and {}", parts[at - 1], &more[verb.len()..]);
            }
        }
        // "Created 4 files, edited 3 and removed 2".
        let counts = |text: &str| text.strip_suffix(" files").is_some_and(|rest| rest.ends_with(|c: char| c.is_ascii_digit()));
        for at in (1..parts.len()).rev() {
            if counts(&parts[at]) && counts(&parts[at - 1]) && !parts[at].contains(" and ") {
                let shorter = parts[at].len() - " files".len();
                parts[at].truncate(shorter);
            }
        }
        // "a and b, c, and d": a clause with an "and" of its own needs the comma.
        let mut text = match parts.as_slice() {
            [first @ .., last] if !first.is_empty() && parts.iter().any(|one| one.contains(" and ")) => {
                format!("{}, and {last}", first.join(", "))
            }
            parts => list(parts),
        };
        if !trouble.is_empty() {
            text = if text.is_empty() { trouble.clone() } else { format!("{text}, but {trouble}") };
        }
        if text.chars().count() <= ROOM || names == 1 && said.len() <= 1 {
            return Some(Recap { head: upper(&text), tool });
        }
        if names > 1 { names -= 1 } else { said.pop(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // The heading of a block of these calls: the tool, what it was given, the line of the model
    // over a command, and whether it went well.
    fn said(calls: &[(&str, Value, &str, bool)]) -> String {
        let mut all = Vec::new();
        for (at, (name, args, line, ok)) in calls.iter().enumerate() {
            let mut block = corporate::block_for(name, &format!("c{at}"), args);
            corporate::came_back(&mut block, "ok", *ok, 0, 0);
            all.extend(deeds(&block, &args.to_string(), line, false));
        }
        recap(&all).map(|one| one.head).unwrap_or_default()
    }

    fn run(command: &str) -> (&'static str, Value, &'static str, bool) {
        (tools::TOOL_NAME, json!({"command": command}), "", true)
    }

    fn line(line: &'static str, ok: bool) -> (&'static str, Value, &'static str, bool) {
        (tools::TOOL_NAME, json!({"command": "x"}), line, ok)
    }

    fn file(name: &'static str, path: &str) -> (&'static str, Value, &'static str, bool) {
        (name, json!({"path": path}), "", true)
    }

    #[test]
    fn what_mattered_is_said_and_the_looking_about_is_not() {
        assert_eq!(
            said(&[
                run("cat src/a.rs"),
                run("grep -n foo src/b.rs"),
                file(editfile::EDIT_NAME, "src/a.rs"),
                file(editfile::EDIT_NAME, "src/a.rs"),
                file(editfile::CREATE_NAME, "docs/notes.md"),
                run("cargo test"),
                run("cargo test"),
                run("git add -A && git commit -m x"),
            ]),
            "Edited a.rs, created notes.md, ran the tests twice and committed changes"
        );
    }

    #[test]
    fn files_are_named_while_they_are_few_and_counted_when_they_are_many() {
        let made = |paths: &[&str]| said(&paths.iter().map(|one| file(editfile::CREATE_NAME, one)).collect::<Vec<_>>());
        assert_eq!(made(&["a/x.rs", "a/y.rs"]), "Created x.rs and y.rs");
        assert_eq!(made(&["a/1.rs", "a/2.rs", "a/3.rs", "a/4.rs"]), "Created 4 files in a");
        assert_eq!(made(&["a/1.rs", "b/2.rs", "a/3.rs", "a/4.rs"]), "Created 4 files");
        assert_eq!(made(&["a/index.html", "b/index.html"]), "Created 2 files");
        // A file that was made here and then edited was made, and one that was read first was edited.
        assert_eq!(said(&[file(editfile::CREATE_NAME, "a.rs"), file(editfile::EDIT_NAME, "a.rs")]), "Created a.rs");
        assert_eq!(said(&[run("cat a.rs"), file(editfile::EDIT_NAME, "a.rs")]), "Edited a.rs");
        assert_eq!(said(&[run("cat b.rs"), file(editfile::EDIT_NAME, "a.rs")]), "Read b.rs and edited a.rs");
    }

    #[test]
    fn the_lines_of_the_model_are_put_together_by_their_verb() {
        assert_eq!(
            said(&[line("|fix| the login page", true), line("|fix| the sign-up page", true), line("|push| the fix to GitHub", true)]),
            "Fixed the login page and the sign-up page, and pushed the fix to GitHub"
        );
        assert_eq!(
            said(&[line("|search| for the port", true), line("|search| for the address", true)]),
            "Searched for the port and the address"
        );
    }

    #[test]
    fn what_was_put_right_is_no_failure_and_what_was_not_is_told() {
        assert_eq!(said(&[line("|run| the tests", false), file(editfile::EDIT_NAME, "a.rs"), line("|run| the tests", true)]), "Edited a.rs and ran the tests");
        assert_eq!(said(&[line("|run| the tests", true), file(editfile::EDIT_NAME, "a.rs"), line("|run| the tests", false)]), "Ran the tests and edited a.rs, but the tests failed");
        assert_eq!(said(&[line("|push| the branch", false), line("|push| to GitHub", false)]), "2 steps failed");
        // A search that finds nothing ends as an error does.
        assert_eq!(said(&[run("cat a.rs"), (tools::TOOL_NAME, json!({"command": "grep -n x a.rs"}), "", false)]), "Read a.rs");
        let mut there = file(editfile::CREATE_NAME, "a.rs");
        there.3 = false;
        assert_eq!(said(&[there.clone(), file(editfile::EDIT_NAME, "a.rs")]), "Edited a.rs");
        assert_eq!(said(&[there, file(editfile::EDIT_NAME, "b.rs")]), "Edited b.rs, but creating a.rs failed");
    }

    #[test]
    fn searches_pages_images_and_the_tools_of_the_program_have_their_words() {
        let web = |query: &str| (search::NAME, json!({"query": query}), "", true);
        let page = |url: &str| (search::NAME, json!({"url": url}), "", true);
        assert_eq!(said(&[web("rust traits"), page("https://www.example.com/a")]), "Searched the web for rust traits and read example.com");
        assert_eq!(
            said(&[web("a"), web("b"), web("c"), page("https://a.org"), page("https://b.org"), page("https://c.org"), page("https://d.org")]),
            "Searched the web 3 times and read 4 pages"
        );
        let look = |paths: Value| (viewimage::NAME, json!({"paths": paths}), "", true);
        assert_eq!(said(&[look(json!(["a.png"])), look(json!(["b.png", "c.png"]))]), "Viewed 3 images");
        let task = |name: &str| (crate::tasks::CREATE_NAME, json!({"name": name}), "", true);
        assert_eq!(said(&[task("a"), task("b"), task("c")]), "Created 3 tasks");
        // Housekeeping is told only when there was nothing else.
        let title = (crate::chat_title::NAME, json!({"title": "x"}), "", true);
        assert_eq!(said(&[title.clone(), web("rust traits"), web("rust lifetimes")]), "Searched the web twice");
        assert_eq!(said(&[title, (crate::toolload::NAME, json!({"tools": ["files"]}), "", true)]), "Named the chat and loaded tools");
    }

    #[test]
    fn one_call_keeps_its_own_heading_and_no_heading_is_too_long() {
        assert_eq!(said(&[run("ls; git status; cargo test")]), "Listed files, checked for changes, and 1 more");
        assert_eq!(said(&[]), "");
        let long: Vec<_> = ["alpha", "beta", "gamma", "delta"]
            .iter()
            .flat_map(|one| ["create_file", "edit_file"].map(|tool| (tool, json!({"path": format!("{one}/{}-{tool}.rs", "very-long-name-of-a-file".repeat(3))}), "", true)))
            .collect();
        let head = said(&long);
        assert_eq!(head, "Created 4 files and edited 4");
        assert!(said(&[line("|write| a very long account of everything that was done in this place and in every other", true), line("|send| it to all of the people who asked for it in the last few weeks and months", true)]).chars().count() <= ROOM + 10);
    }

    #[test]
    fn commands_without_a_line_are_told_by_what_they_do() {
        // A file that was made for a moment is nothing the user has.
        assert_eq!(said(&[run("echo x > /tmp/t.txt"), file(editfile::EDIT_NAME, "a.rs"), run("rm /tmp/t.txt")]), "Edited a.rs");
        assert_eq!(said(&[run("rm old.rs"), file(editfile::CREATE_NAME, "/w/old.rs"), run("cargo build")]), "Created old.rs and built the project");
        assert_eq!(said(&[run("python3 a/one.py"), run("python3 a/two.py")]), "Ran one.py and two.py");
        assert_eq!(said(&[run("python3 a/one.py"), run("python3 a/two.py"), run("frob"), run("cargo test"), run("cargo test")]), "Ran 3 commands and ran the tests twice");
        assert_eq!(said(&[run("grep -n foo a.rs"), run("cat b.rs c.rs"), run("cat d.rs"), run("ls src")]), "Searched for foo in a.rs, read 3 files and listed src");
        assert_eq!(said(&[run("echo hi"), run("echo ho")]), "Ran 2 commands");
        let many = |tool: &'static str, from: usize| (from..from + 4).map(move |at| file(tool, &format!("{at}/f{at}.rs"))).collect::<Vec<_>>();
        let work = [many(editfile::EDIT_NAME, 0), vec![run("git init")], many(editfile::CREATE_NAME, 9)].concat();
        assert_eq!(said(&work), "Edited 4 files, and created a repository and 4 files");
        // A command that failed on the way says nothing about how the work came out.
        let mut wrong = run("frob");
        wrong.3 = false;
        assert_eq!(said(&[wrong.clone(), file(editfile::EDIT_NAME, "a.rs"), file(editfile::EDIT_NAME, "b.rs")]), "Edited a.rs and b.rs");
        assert_eq!(said(&[file(editfile::EDIT_NAME, "a.rs"), wrong]), "Edited a.rs, but running frob failed");
        let blender = ("mcp__blender__execute_code", json!({}), "", true);
        assert_eq!(said(&[file(editfile::EDIT_NAME, "a.py"), blender.clone(), blender]), "Edited a.py and used Blender");
    }

    #[test]
    fn a_command_that_goes_on_was_started() {
        let mut all = Vec::new();
        for (id, text, still) in [("a", "|build| the site", false), ("b", "|run| the server", true)] {
            let mut block = corporate::block_for(tools::TOOL_NAME, id, &json!({"command": "x"}));
            corporate::came_back(&mut block, "ok", true, 0, 0);
            all.extend(deeds(&block, "", text, still));
        }
        assert_eq!(recap(&all).unwrap().head, "Built the site and started running the server");
    }
}

// A check of a terminal command before it runs, for the few that destroy a great deal at once:
// a deletion of the root, of the home or of everything in a folder, a deletion whose target
// cannot be told from the command, and the writing over of a disk. The scripts a command runs
// are read and checked the same way, so a deletion does not get past by being put into one.
//
// The command is gone through as the shell would go through it: into every branch, loop, function
// and substitution, with what each variable may hold there. The same walk tells the switches of
// the sandbox which programs a command runs (see `runs`).
//
// This reads text and never runs any of it. It is a guard against a model's mistakes, not a
// wall against a program written to hide what it does: that is what the sandbox is for.

use crate::shell::{self, assignment, name_char, Link, Node, Redirect, Script, Step, Word};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

// The largest script that is read, and how deep one script may lead to another.
const MOST_SCRIPT: u64 = 1_000_000;
const DEEPEST: u8 = 5;
// How many commands are gone through, with those of a loop or a function counted each time.
const MOST_STEPS: usize = 50_000;
// How many values one word may stand for, and how many folders a command may be in.
const MOST_VALUES: usize = 64;
const MOST_PLACES: usize = 8;
// How many functions may run inside each other, and how many substitutions are worked out.
const MOST_CALLS: usize = 12;
const MOST_LOOKED: usize = 20_000;
// The memory for going into a script, which is nested more deeply than a thread has room for.
const STACK: usize = 64 << 20;

// The folders of the system. A deletion of one of them, or of all that is in one, is refused.
const SYSTEM: &[&str] = &[
    "/bin", "/boot", "/dev", "/etc", "/home", "/lib", "/lib32", "/lib64", "/media", "/mnt", "/opt",
    "/proc", "/root", "/run", "/sbin", "/srv", "/sys", "/usr", "/usr/bin", "/usr/include",
    "/usr/lib", "/usr/local", "/usr/sbin", "/usr/share", "/var", "/var/lib", "/Applications",
    "/Library", "/System", "/Users",
];

const SYSTEM_OF_WINDOWS: &[&str] = &[
    "/boot", "/program files", "/program files (x86)", "/programdata", "/recovery", "/system volume information", "/users",
    "/windows", "/windows/system32", "/windows/syswow64", "/windows/winsxs",
];

// Why a command may not run, in words for the model. Nothing when it may.
pub fn refusal(command: &str, workdir: &Path) -> Option<String> {
    let home = dirs::home_dir()
        .map(|one| one.display().to_string())
        .unwrap_or_default();
    refusal_for(command, workdir, &home).or_else(|| cfg!(windows).then(|| refusal_on_windows(command, workdir, &home))?)
}

// The check knows paths with a `/`. For Windows the command is read a second time with its paths
// written that way: `C:\Users\me` is `/c:/Users/me`.
fn refusal_on_windows(command: &str, workdir: &Path, home: &str) -> Option<String> {
    let mut command = command.to_string();
    let drive = home.get(..2).filter(|drive| drive.ends_with(':')).unwrap_or("C:");
    for (name, value) in [("HOMEDRIVE%%HOMEPATH", home), ("USERPROFILE", home), ("SYSTEMROOT", "C:/Windows"), ("WINDIR", "C:/Windows"), ("SYSTEMDRIVE", drive), ("HOMEDRIVE", drive)] {
        for named in [format!("%{name}%"), format!("$env:{name}")] {
            while let Some(at) = command.to_ascii_uppercase().find(&named.to_ascii_uppercase()) {
                command.replace_range(at..at + named.len(), value);
            }
        }
    }
    refusal_for(&with_slashes(&command), Path::new(&with_slashes(&workdir.display().to_string())), &with_slashes(home))
}

fn with_slashes(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut letters = text.chars().peekable();
    let mut before = ' ';
    while let Some(one) = letters.next() {
        if one.is_ascii_alphabetic() && !before.is_alphanumeric() && letters.peek() == Some(&':') {
            out.push('/');
            out.push(one.to_ascii_lowercase());
        } else {
            out.push(if one == '\\' { '/' } else { one });
        }
        before = one;
    }
    out
}

// The place of the disk behind a path of the check.
fn on_disk(place: &str) -> PathBuf {
    let drive = place.as_bytes().get(2) == Some(&b':') && place.starts_with('/');
    PathBuf::from(if drive { &place[1..] } else { place })
}

fn refusal_for(command: &str, workdir: &Path, home: &str) -> Option<String> {
    let found = with_room(|| Check::new(workdir, home, None).shell(command));
    found.unwrap_or_else(|| Some("could not be checked".into())).map(|why| {
        format!("Blocked: the command did not run, because it {why}. Very destructive deletions are not allowed. Do not try to get the same thing done another way; name the exact files or folders that are to go, or ask the user to run it.")
    })
}

// What is looked for in a command: a program by its name and all of its words.
type Wanted<'a> = &'a (dyn Fn(&str, &[String]) -> bool + Sync);

// True when the command runs a program that is wanted, wherever in it that stands. Only the text
// of the command is read, with the scripts it writes itself.
pub fn runs(command: &str, wanted: Wanted) -> bool {
    with_room(|| Check::new(Path::new("/"), "/", Some(wanted)).shell(command).is_some()).unwrap_or(true)
}

// Do the work on a thread with room for it. Nothing when that went wrong.
fn with_room<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work);
        thread.ok()?.join().ok()
    })
}

// What a word may stand for.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    // A text, with `GAP` for each part of it that cannot be told.
    Text(String),
    // Something of the command's own: a folder of `mktemp`, or files that were picked by name.
    Own,
}

const GAP: char = '\u{1}';

fn unknown() -> Vec<Value> {
    vec![Value::Text(GAP.to_string())]
}

fn texts(one: &str) -> Vec<Value> {
    vec![Value::Text(one.to_string())]
}

fn add(to: &mut Vec<Value>, more: Vec<Value>) {
    for one in more {
        if to.len() >= MOST_VALUES {
            let rest = Value::Text(GAP.to_string());
            if !to.contains(&rest) {
                to.push(rest);
            }
            return;
        }
        if !to.contains(&one) {
            to.push(one);
        }
    }
}

// What a condition says about a variable.
#[derive(Clone, Debug)]
enum Narrow {
    // It matches one of these patterns.
    Like(Vec<String>),
    // It was picked in some other way.
    Somehow,
}

type Narrowing = HashMap<String, Narrow>;

fn with(one: &Narrowing, other: &Narrowing) -> Narrowing {
    let mut all = one.clone();
    all.extend(other.clone());
    all
}

#[derive(Clone, Copy, PartialEq)]
enum Language {
    Shell,
    Python,
    Script,
    Ruby,
    Perl,
}

// One command with its words as they are known, for the checks.
#[derive(Clone, Debug, Default)]
struct Command {
    words: Vec<String>,
    // The operator and the word of each redirection.
    redirects: Vec<(String, String)>,
    heredocs: Vec<String>,
    // True when the output of the command before is its input.
    piped: bool,
}

// The commands of each part of a pipe that was read so far.
type Pipe = Vec<Vec<Command>>;

// What the commands so far may have led to.
#[derive(Clone)]
struct State {
    // The folders the command may be in, and nothing for one that cannot be told.
    places: Vec<Option<String>>,
    vars: HashMap<String, Vec<Value>>,
}

struct Check<'a> {
    workdir: PathBuf,
    root: String,
    home: String,
    // The program that is looked for. Nothing means deletions.
    wanted: Option<Wanted<'a>>,
    state: State,
    // The files the command writes itself, which are not on the disk yet when it is checked.
    written: HashMap<String, String>,
    // Every body a function may have, because a branch or another function can give it a new one.
    functions: BTreeMap<String, Vec<Rc<Script>>>,
    // The bodies that were gone through, and those being gone through now.
    called: HashSet<*const Script>,
    running: Vec<*const Script>,
    // The arguments of the function or the script being read, when they are known.
    args: Option<Vec<Vec<Value>>>,
    // The lines a `read` is given.
    feed: Option<Vec<Value>>,
    narrowed: Narrowing,
    // The variables another one was made from.
    origins: HashMap<String, HashSet<String>>,
    // What the last script gone through tells when it went well, and when it failed.
    told: (Narrowing, Narrowing),
    // The commands left for the end of the script.
    traps: Vec<String>,
    loops: usize,
    depth: u8,
    left: usize,
    // How many substitutions were worked out, and how many inside each other are being so now.
    looked: Cell<usize>,
    within: Cell<usize>,
}

// Leave with a reason as soon as there is one.
macro_rules! stop {
    ($found:expr) => {
        if let Some(why) = $found {
            return Some(why);
        }
    };
}

// ------------------------------------------------------------ paths

// A path with its `.` and `..` parts worked out, as far as the words allow.
fn normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn matches_everything(part: &str) -> bool {
    matches!(part, "*" | "**" | ".*" | "*.*" | ".??*" | "?*" | ".[!.]*" | "[!.]*" | "{*,.*}" | "{.,}*") || part.starts_with("!(")
}

// The next variable or substitution of a word: where it begins, where the text goes on, and what
// stands in it. A substitution is given with its brackets.
fn next_reference(chars: &[char], from: usize) -> Option<(usize, usize, String)> {
    let mut at = from;
    while at + 1 < chars.len() {
        if chars[at] != '$' {
            at += 1;
            continue;
        }
        let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
        return Some(match chars[at + 1] {
            '(' => {
                let end = shell::closing(chars, at + 1).map_or(chars.len(), |end| end + 1);
                (at, end, text(at + 1, end))
            }
            '{' => {
                let end = shell::parameter_end(chars, at + 1);
                (at, (end + 1).min(chars.len()), text((at + 2).min(end), end))
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let end = (at + 1..chars.len()).find(|n| !name_char(chars[*n])).unwrap_or(chars.len());
                (at, end, text(at + 1, end))
            }
            c if c.is_ascii_digit() || "@*#?$!-".contains(c) => (at, at + 2, text(at + 1, at + 2)),
            _ => {
                at += 1;
                continue;
            }
        });
    }
    None
}

// The one variable or substitution a word consists of.
fn lone_reference(word: &str) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let (start, end, name) = next_reference(&chars, 0)?;
    (start == 0 && end == chars.len()).then_some(name)
}

// The names of the variables in a text, those inside of substitutions as well.
fn mentions(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut names = Vec::new();
    let mut at = 0;
    while let Some((_, end, name)) = next_reference(&chars, at) {
        let own: String = name.chars().take_while(|c| name_char(*c)).collect();
        names.extend(mentions(&name));
        if !own.is_empty() {
            names.push(own);
        }
        at = end;
    }
    names
}

// True for a pattern that says something of a name.
fn specific(pattern: &str) -> bool {
    pattern.chars().any(|c| !"*?[]!/{}.,^$|()+ ".contains(c))
}

// True for a pattern that takes everything in the folder the command is in.
fn everything_here(word: &str) -> bool {
    let trimmed = word.trim_start_matches("./").trim_end_matches('/');
    !trimmed.is_empty() && !word.starts_with('/') && trimmed.split('/').all(matches_everything)
}

// True for a command that ends the round, the function or the script.
fn leaves(step: &Step) -> bool {
    match &step.node {
        Node::Simple { words, .. } => words.first().is_some_and(|w| matches!(w.text.as_str(), "continue" | "break" | "return" | "exit")),
        Node::Group(inner) => inner.last().is_some_and(leaves),
        _ => false,
    }
}

// Where a search goes through.
fn roots(args: &[String]) -> Vec<&str> {
    let mut roots: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .skip_while(|a| matches!(*a, "-H" | "-L" | "-P"))
        .take_while(|a| !a.starts_with('-') && *a != "!" && *a != "(")
        .collect();
    if roots.is_empty() {
        roots.push(".");
    }
    roots
}

impl<'a> Check<'a> {
    fn new(workdir: &Path, home: &str, wanted: Option<Wanted<'a>>) -> Check<'a> {
        let root = normal(&workdir.display().to_string());
        Check {
            workdir: workdir.to_path_buf(),
            home: normal(home),
            wanted,
            state: State { places: vec![Some(root.clone())], vars: HashMap::new() },
            root,
            written: HashMap::new(),
            functions: BTreeMap::new(),
            called: HashSet::new(),
            running: Vec::new(),
            args: None,
            feed: None,
            narrowed: HashMap::new(),
            origins: HashMap::new(),
            told: Default::default(),
            traps: Vec::new(),
            loops: 0,
            depth: 0,
            left: MOST_STEPS,
            looked: Cell::new(0),
            within: Cell::new(0),
        }
    }

    // A folder that is not to be deleted: the root, a folder of the system, a home, the working
    // directory, and every folder that holds one of those two.
    fn guarded(&self, path: &str) -> bool {
        self.guarded_outside(path) || path == self.root || holds(path, &self.root)
    }

    // The same without the working directory, which a change of mode may well cover.
    fn guarded_outside(&self, path: &str) -> bool {
        if path.as_bytes().get(2) == Some(&b':') {
            // Windows does not tell large letters from small ones.
            let (path, home) = (path.to_lowercase(), self.home.to_lowercase());
            return path.len() <= 4
                || SYSTEM_OF_WINDOWS.contains(&&path[3..])
                || path == home
                || holds(&path, &home)
                || path[3..].strip_prefix("/users/").is_some_and(|rest| !rest.contains('/'));
        }
        path == "/"
            || SYSTEM.contains(&path)
            || (self.home != "/" && (path == self.home || holds(path, &self.home)))
            || path.strip_prefix("/home/").is_some_and(|rest| !rest.contains('/'))
            || (path.len() <= 3 && path.ends_with(':'))
    }

    // Why a deletion of this word is too much, when it is.
    fn target(&self, word: &str, recursive: bool) -> Option<String> {
        self.values(word).iter().find_map(|value| match value {
            Value::Text(text) => self.state.places.iter().find_map(|place| self.path(word, text, recursive, place.as_deref())),
            Value::Own => None,
        })
    }

    // The same for one text the word stands for and one folder the command may be in.
    fn path(&self, shown: &str, word: &str, recursive: bool, place: Option<&str>) -> Option<String> {
        if word.is_empty() {
            return None;
        }
        // One level of braces: `/{bin,etc}` is both.
        if let (Some(open), Some(close)) = (word.find('{'), word.rfind('}')) {
            if open < close && word[open..close].contains(',') && !matches_everything(word) {
                return word[open + 1..close]
                    .split(',')
                    .find_map(|one| self.path(shown, &format!("{}{one}{}", &word[..open], &word[close + 1..]), recursive, place));
            }
        }
        if word.contains(GAP) {
            let left = word.replace(GAP, "");
            let named = left
                .split('/')
                .any(|part| !part.is_empty() && part != "." && part != ".." && !matches_everything(part));
            if !named {
                return recursive.then(|| format!("deletes \"{shown}\", which could be anything: what it stands for cannot be told from the command"));
            }
            if left.starts_with('/') && self.guarded(&normal(&left)) {
                return Some(format!("deletes \"{shown}\", inside a folder of the system"));
            }
            return None;
        }
        let mut word = word.to_string();
        if word == "~" || word.starts_with("~/") {
            word = format!("{}{}", self.home, &word[1..]);
        } else if let Some(user) = word.strip_prefix('~') {
            word = format!("/home/{user}");
        }
        // A drive of Windows, or its root.
        let windows = word.replace('\\', "/");
        let drive = windows.trim_end_matches(['/', '*', '.']);
        if (drive.len() == 2 && drive.ends_with(':')) || word == "\\" {
            return Some(format!("deletes the whole drive \"{word}\""));
        }
        if everything_here(&word) {
            return Some(format!("deletes everything in a folder (\"{word}\") without naming anything"));
        }
        let full = if word.starts_with('/') { word.clone() } else { format!("{}/{word}", place?) };
        let mut path = normal(&full);
        let mut all = false;
        while let Some((parent, last)) = path.rsplit_once('/') {
            if !matches_everything(last) {
                break;
            }
            all = true;
            path = if parent.is_empty() { "/".into() } else { parent.into() };
        }
        if all && (self.guarded(&path) || place == Some(path.as_str())) {
            return Some(format!("deletes everything in \"{path}\""));
        }
        if !all && recursive && self.guarded(&path) {
            return Some(format!("deletes \"{word}\" ({path}) and all that is in it"));
        }
        None
    }

    // -------------------------------------------------------- what a word stands for

    fn values(&self, word: &str) -> Vec<Value> {
        self.values_at(word, 0)
    }

    fn values_at(&self, word: &str, nest: u8) -> Vec<Value> {
        let chars: Vec<char> = word.chars().collect();
        let mut made = texts("");
        let mut at = 0;
        loop {
            let next = next_reference(&chars, at);
            let literal: String = chars[at..next.as_ref().map_or(chars.len(), |one| one.0)].iter().collect();
            for one in &mut made {
                if let Value::Text(text) = one {
                    text.push_str(&literal);
                }
            }
            let Some((_, end, name)) = next else { return made };
            let parts = if nest > 4 { unknown() } else { self.reference(&name, nest + 1) };
            let mut joined = Vec::new();
            for one in &made {
                add(
                    &mut joined,
                    parts
                        .iter()
                        .map(|part| match (one, part) {
                            (Value::Text(one), Value::Text(part)) => Value::Text(format!("{one}{part}")),
                            _ => Value::Own,
                        })
                        .collect(),
                );
            }
            made = joined;
            at = end;
        }
    }

    // What a variable or a substitution stands for, from what is between its brackets.
    fn reference(&self, name: &str, nest: u8) -> Vec<Value> {
        if let Some(body) = name.strip_prefix('(') {
            // A sum is a number, and a number is a harmless name.
            return if body.starts_with('(') && body.ends_with("))") { texts("0") } else { self.output(body.strip_suffix(')').unwrap_or(body), nest) };
        }
        if name.starts_with('#') && name.len() > 1 || matches!(name, "?" | "#" | "$" | "!" | "-") {
            return texts("0");
        }
        if matches!(name, "@" | "*") {
            return self.args.as_ref().map_or_else(unknown, |args| args.concat());
        }
        let own: String = name.chars().take_while(|c| name_char(*c)).collect();
        let mut rest = &name[own.len()..];
        if rest.starts_with('[') {
            rest = rest.find(']').map_or("", |end| &rest[end + 1..]);
        }
        let known = if own.is_empty() {
            None
        } else if let Ok(number) = own.parse::<usize>() {
            match (&self.args, number) {
                (_, 0) => Some(texts("script")),
                (Some(args), n) => Some(args.get(n - 1).cloned().unwrap_or_else(|| texts(""))),
                (None, _) => None,
            }
        } else {
            self.variable(&own)
        };
        let after = |mark: &str| rest.strip_prefix(':').unwrap_or(rest).strip_prefix(mark);
        if rest.is_empty() || after("?").is_some() {
            return known.unwrap_or_else(unknown);
        }
        if let Some(other) = after("-").or_else(|| after("=")) {
            let other = self.values_at(other, nest);
            return match known {
                Some(known) => known.into_iter().flat_map(|one| if one == Value::Text(String::new()) { other.clone() } else { vec![one] }).collect(),
                None => {
                    let mut all = unknown();
                    add(&mut all, other);
                    all
                }
            };
        }
        // An end or a beginning that is cut off. With a pattern in it, what is left cannot be told.
        let (cut, end) = match (rest.strip_prefix('%'), rest.strip_prefix('#')) {
            (Some(cut), _) => (cut, true),
            (_, Some(cut)) => (cut, false),
            _ => return unknown(),
        };
        let Some(known) = known.filter(|_| !cut.contains(['*', '?', '[', '%', '#', '$'])) else { return unknown() };
        let short = |text: String| {
            let made = if end { text.strip_suffix(cut) } else { text.strip_prefix(cut) };
            made.map(String::from).unwrap_or(text)
        };
        known.into_iter().map(|one| if let Value::Text(text) = one { Value::Text(short(text)) } else { one }).collect()
    }

    fn variable(&self, name: &str) -> Option<Vec<Value>> {
        let set = self.state.vars.get(name).cloned();
        let mut values = match name {
            "HOME" => Some(texts(&self.home)),
            "PWD" => Some(self.places()),
            "TMPDIR" if set.is_none() => Some(texts("/tmp")),
            "RANDOM" | "SECONDS" | "LINENO" | "UID" | "EUID" | "PPID" | "BASHPID" => Some(texts("0")),
            _ => None,
        };
        match (&mut values, set) {
            (Some(values), Some(set)) => add(values, set),
            (None, Some(set)) => values = Some(set),
            _ => {}
        }
        let Some(narrow) = self.narrowed.get(name) else { return values };
        let mut out = Vec::new();
        for value in values.unwrap_or_else(unknown) {
            let kept = match (&value, narrow) {
                (Value::Text(text), Narrow::Like(patterns)) if text.starts_with(GAP) && text.len() == 1 || everything_here(text) => {
                    patterns.iter().map(|one| Value::Text(one.clone())).collect()
                }
                // A command that picks among the files of its own folder is left to do so.
                (Value::Text(text), Narrow::Somehow) if everything_here(text) && self.at_home() => vec![Value::Own],
                _ => vec![value],
            };
            add(&mut out, kept);
        }
        Some(out)
    }

    fn places(&self) -> Vec<Value> {
        self.state.places.iter().map(|one| Value::Text(one.clone().unwrap_or_else(|| GAP.to_string()))).collect()
    }

    // True while the command is in the working directory, or in a folder of it.
    fn at_home(&self) -> bool {
        self.state.places.iter().all(|one| one.as_ref().is_some_and(|one| *one == self.root || holds(&self.root, one)))
    }

    // The texts a reference stands for, when all of them are known, and whether they are a list.
    fn known(&self, name: &str) -> Option<(Vec<String>, bool)> {
        let list = name.starts_with('(') || matches!(name, "@" | "*") || name.ends_with("[@]") || name.ends_with("[*]");
        let texts: Option<Vec<String>> = self
            .reference(name, 1)
            .into_iter()
            .map(|one| match one {
                Value::Text(text) if !text.contains(GAP) => Some(text),
                _ => None,
            })
            .collect();
        texts.map(|texts| (texts, list))
    }

    // The text of a word when there is only one it can be.
    fn only(&self, word: &str) -> String {
        match self.values(word).as_slice() {
            [Value::Text(text)] if !text.contains(GAP) => text.clone(),
            _ => word.to_string(),
        }
    }

    // What a word of a list stands for, taken apart as the shell does it.
    fn listed(&self, word: &Word) -> Vec<Value> {
        // `[key]=value` in a list with keys.
        let text = word.text.strip_prefix('[').and_then(|rest| rest.split_once("]=")).map_or(word.text.as_str(), |(_, value)| value);
        let values = self.values(text);
        if !word.plain || !text.contains('$') {
            return values;
        }
        let mut out = Vec::new();
        for value in values {
            match value {
                Value::Text(text) => add(&mut out, text.split_whitespace().map(|one| Value::Text(one.into())).collect()),
                own => add(&mut out, vec![own]),
            }
        }
        out
    }

    // The words of a command with the variables that are known put in. A program that is named by
    // a variable gives one line for each it may be.
    fn lines(&self, words: &[Word]) -> Vec<Vec<String>> {
        let first = words.iter().position(|word| assignment(&word.text).is_none()).unwrap_or(0);
        let mut out: Vec<Vec<String>> = vec![Vec::new()];
        for (n, word) in words.iter().enumerate() {
            let Some((values, list)) = lone_reference(&word.text).and_then(|name| self.known(&name)) else {
                out.iter_mut().for_each(|line| line.push(word.text.clone()));
                continue;
            };
            let split = |text: &String| -> Vec<String> {
                if word.plain || n == first { text.split_whitespace().map(String::from).collect() } else { vec![text.clone()] }
            };
            if list || values.len() == 1 {
                let more: Vec<String> = values.iter().flat_map(split).collect();
                out.iter_mut().for_each(|line| line.extend(more.clone()));
            } else if n == first {
                out = out.iter().flat_map(|line| values.iter().map(|one| [line.clone(), split(one)].concat())).collect();
            } else {
                let flags: Vec<String> = values.iter().filter(|one| one.starts_with('-')).cloned().collect();
                for line in &mut out {
                    line.push(word.text.clone());
                    line.extend(flags.clone());
                }
            }
        }
        out
    }

    // The lines a substitution stands for.
    fn output(&self, body: &str, nest: u8) -> Vec<Value> {
        // A function may ask for its own output.
        let looked = self.looked.get();
        if nest > 4 || looked >= MOST_LOOKED || self.within.get() >= MOST_CALLS {
            return unknown();
        }
        let Some(script) = shell::parse(body) else { return unknown() };
        self.looked.set(looked + 1);
        self.within.set(self.within.get() + 1);
        let mut out = Vec::new();
        let mut pipe: Pipe = Vec::new();
        for (n, step) in script.iter().enumerate() {
            pipe.push(self.flat(step, 0));
            if script.get(n + 1).is_none_or(|next| next.link != Link::Pipe) {
                add(&mut out, self.printed(&std::mem::take(&mut pipe), nest));
            }
        }
        self.within.set(self.within.get() - 1);
        out
    }

    // The lines a pipe prints, as far as they can be told.
    fn printed(&self, pipe: &Pipe, nest: u8) -> Vec<Value> {
        // A command that takes no input drops what the ones before it printed.
        let deaf = |c: &Command| matches!(c.words.first().map(|w| base(w)), Some("ls" | "dir" | "find" | "echo" | "printf" | "pwd" | "seq" | "date" | "mktemp"));
        let pipe = &pipe[pipe.iter().rposition(|part| part.iter().any(deaf)).unwrap_or(0)..];
        let all = || pipe.iter().flatten();
        let search = |c: &Command| matches!(c.words.first().map(|w| base(w)), Some("find"));
        // What was picked by name is the command's own, unless it was searched for all over.
        let wide = |c: &Command| {
            search(c) && roots(&c.words[1..]).iter().any(|root| {
                self.values_at(root, nest).iter().any(|one| match one {
                    Value::Text(text) if text.starts_with(['/', '~']) => {
                        let path = normal(&text.replacen('~', &self.home, usize::from(text.starts_with('~'))));
                        self.guarded_outside(&path) && path != self.root
                    }
                    _ => false,
                })
            })
        };
        if all().any(|c| filters(&c.words)) && !all().any(wide) {
            return vec![Value::Own];
        }
        let passes = pipe.iter().skip(1).flatten().all(|c| {
            matches!(c.words.first().map(|w| base(w)), Some("sort" | "uniq" | "head" | "tail" | "tac" | "cat" | "tee" | "shuf"))
        });
        if !passes {
            return unknown();
        }
        let mut out = Vec::new();
        for command in pipe.iter().take(1).flatten() {
            let Some(name) = command.words.first().map(|w| base(w)) else { continue };
            let args = &command.words[1..];
            let given: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
            let each = |make: &dyn Fn(&str) -> String| -> Vec<Value> {
                given
                    .first()
                    .map(|one| self.values_at(one, nest))
                    .unwrap_or_else(unknown)
                    .into_iter()
                    .map(|one| if let Value::Text(text) = one { Value::Text(make(&text)) } else { one })
                    .collect()
            };
            let made = match name {
                "echo" | "printf" => {
                    let args = &args[args.iter().take_while(|a| name == "echo" && matches!(a.as_str(), "-n" | "-e" | "-E" | "-ne" | "-en")).count()..];
                    let lines: Vec<String> = match args.first() {
                        Some(form) if name == "printf" && form.contains('%') => args[1..].to_vec(),
                        _ => args.join(" ").replace("\\n", "\n").lines().map(String::from).collect(),
                    };
                    lines.iter().take(MOST_VALUES).flat_map(|line| self.values_at(line, nest)).collect()
                }
                "ls" | "dir" => {
                    if given.is_empty() {
                        texts("*")
                    } else {
                        // The names in a folder come without it.
                        given.iter().map(|one| Value::Text(if one.contains('*') { one.to_string() } else { "*".into() })).collect()
                    }
                }
                "find" => roots(args)
                    .iter()
                    .flat_map(|root| self.values_at(root, nest))
                    .map(|one| match one {
                        Value::Text(root) if matches!(root.as_str(), "." | "./") => Value::Text("*".into()),
                        Value::Text(root) => Value::Text(format!("{}/*", root.trim_end_matches('/'))),
                        own => own,
                    })
                    .collect(),
                "cat" if !command.heredocs.is_empty() => {
                    command.heredocs.iter().flat_map(|body| body.lines()).take(MOST_VALUES).flat_map(|line| self.values_at(line, nest)).collect()
                }
                "pwd" => self.places(),
                "mktemp" => vec![Value::Own],
                "seq" | "date" | "wc" | "nproc" | "id" | "expr" | "bc" => texts("0"),
                "basename" => each(&|text| text.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()),
                "dirname" => each(&|text| match text.trim_end_matches('/').rsplit_once('/') {
                    _ if text.contains(GAP) => GAP.to_string(),
                    Some(("", _)) => "/".into(),
                    Some((parent, _)) => parent.into(),
                    None => ".".into(),
                }),
                "realpath" | "readlink" => each(&|text| text.to_string()),
                "true" | "false" | ":" | "[" | "test" | "local" | "declare" | "export" | "set" | "shift" | "return" | "exit"
                | "mkdir" | "read" | "shopt" => Vec::new(),
                _ => unknown(),
            };
            add(&mut out, made);
        }
        out
    }

    // Every single command of a step, whatever block it stands in.
    fn flat(&self, step: &Step, nest: usize) -> Vec<Command> {
        let mut out = Vec::new();
        if nest > 8 {
            return out;
        }
        let mut scripts: Vec<&Script> = Vec::new();
        let mut bodies = Vec::new();
        match &step.node {
            Node::Simple { words, .. } => {
                for words in self.lines(words) {
                    if bodies.is_empty() {
                        bodies = words.first().and_then(|name| self.functions.get(name)).cloned().unwrap_or_default();
                    }
                    out.push(command_of(step, words));
                }
            }
            Node::If { arms, other } => {
                scripts.extend(arms.iter().flat_map(|(test, body)| [test, body]));
                scripts.push(other);
            }
            Node::Loop { test, body } => scripts.extend([test, body]),
            Node::For { body, .. } | Node::Group(body) | Node::Subshell(body) => scripts.push(body),
            Node::Case { arms, .. } => scripts.extend(arms.iter().map(|(_, body)| body)),
            Node::Test(_) | Node::Arithmetic | Node::Function { .. } => {}
        }
        if !bodies.is_empty() {
            out.clear();
            scripts.extend(bodies.iter().map(|body| &**body));
        }
        for step in scripts.into_iter().flatten().take(1000) {
            out.extend(self.flat(step, nest + 1));
        }
        out
    }

    // -------------------------------------------------------- what a condition says

    // What is known of the variables when a command went well, and when it failed.
    fn tells(&self, step: &Step, pipe: &Pipe) -> (Narrowing, Narrowing) {
        let (yes, no) = match &step.node {
            Node::Test(words) => self.compared(words),
            Node::Simple { words, .. } => {
                let words: Vec<String> = words.iter().map(|word| word.text.clone()).collect();
                match words.first().map(|w| base(w)) {
                    Some("[" | "test") => self.compared(&words[1..words.len() - usize::from(words[0] == "[" && words.len() > 1)]),
                    Some("grep" | "egrep" | "fgrep" | "rg") => {
                        let before = pipe.last().into_iter().flatten().flat_map(|c| &c.words);
                        let mut found = Narrowing::new();
                        for name in words.iter().chain(before).flat_map(|word| mentions(word)) {
                            self.narrow(&mut found, &name, Narrow::Somehow);
                        }
                        let turned = words.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('v'));
                        if turned { (Narrowing::new(), found) } else { (found, Narrowing::new()) }
                    }
                    _ => Default::default(),
                }
            }
            _ => Default::default(),
        };
        if step.negated { (no, yes) } else { (yes, no) }
    }

    // A variable and all it was made from.
    fn narrow(&self, into: &mut Narrowing, name: &str, how: Narrow) {
        for origin in self.origins.get(name).into_iter().flatten() {
            into.entry(origin.clone()).or_insert(Narrow::Somehow);
        }
        into.insert(name.to_string(), how);
    }

    fn compared(&self, words: &[String]) -> (Narrowing, Narrowing) {
        let mut ways = words.split(|w| w == "||" || w == "-o").map(|one| self.compared_all(one));
        let (mut yes, mut no) = ways.next().unwrap_or_default();
        for (other, _) in ways {
            no.clear();
            yes = yes
                .into_iter()
                .filter_map(|(name, how)| match (how, other.get(&name)?) {
                    (Narrow::Like(one), Narrow::Like(two)) => Some((name, Narrow::Like([one, two.clone()].concat()))),
                    _ => Some((name, Narrow::Somehow)),
                })
                .collect();
        }
        (yes, no)
    }

    fn compared_all(&self, words: &[String]) -> (Narrowing, Narrowing) {
        let parts: Vec<&[String]> = words.split(|w| w == "&&" || w == "-a").collect();
        let single = parts.len() == 1;
        let (mut yes, mut no) = (Narrowing::new(), Narrowing::new());
        for part in parts {
            let part: Vec<&str> = part.iter().map(String::as_str).filter(|w| !matches!(*w, "(" | ")")).collect();
            let turned = part.iter().take_while(|w| **w == "!").count();
            let mut found = Narrowing::new();
            // True when it is the failing of the comparison that says something.
            let mut fails = false;
            match part[turned..] {
                [left, op @ ("=" | "==" | "!="), right] if specific(right) => {
                    fails = op == "!=";
                    for name in mentions(left) {
                        let whole = lone_reference(left).is_some_and(|one| one == name);
                        self.narrow(&mut found, &name, if whole { Narrow::Like(vec![right.to_string()]) } else { Narrow::Somehow });
                    }
                }
                [left, "=~", right] if specific(right) => {
                    mentions(left).iter().for_each(|name| self.narrow(&mut found, name, Narrow::Somehow));
                }
                [left, "-nt" | "-ot", _] => mentions(left).iter().for_each(|name| self.narrow(&mut found, name, Narrow::Somehow)),
                // Files with nothing in them.
                ["-s", name] => {
                    fails = true;
                    mentions(name).iter().for_each(|name| self.narrow(&mut found, name, Narrow::Somehow));
                }
                _ => {}
            }
            if fails != (turned % 2 == 1) {
                no.extend(found);
            } else {
                yes.extend(found);
            }
        }
        if !single {
            no.clear();
        }
        (yes, no)
    }

    // -------------------------------------------------------- the blocks of a script

    fn shell(&mut self, text: &str) -> Option<String> {
        if self.depth >= DEEPEST {
            return None;
        }
        let packed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if packed.contains(":(){:|:&};:") {
            return Some("is a fork bomb".into());
        }
        let Some(script) = shell::parse(text) else {
            return self.wanted.is_none().then(|| "is nested too deeply to be checked".into());
        };
        let outer = std::mem::take(&mut self.traps);
        stop!(self.script(&script));
        // What was left for the end sees the variables as they are then.
        self.depth += 1;
        for code in std::mem::replace(&mut self.traps, outer) {
            stop!(self.shell(&code));
        }
        self.depth -= 1;
        // A function nothing here calls may be called in a way that is not seen, with anything.
        // Going through one may show the next.
        while self.depth == 0 {
            let missed = self.functions.values().flatten().find(|body| !self.called.contains(&Rc::as_ptr(body))).cloned();
            let Some(body) = missed else { break };
            let start = Some(self.root.clone());
            if !self.state.places.contains(&start) {
                self.state.places.push(start);
            }
            stop!(self.call(&body, None));
        }
        None
    }

    fn call(&mut self, body: &Rc<Script>, args: Option<Vec<Vec<Value>>>) -> Option<String> {
        let this = Rc::as_ptr(body);
        if self.running.contains(&this) || self.running.len() >= MOST_CALLS {
            return None;
        }
        self.called.insert(this);
        self.running.push(this);
        let args = std::mem::replace(&mut self.args, args);
        // A function is no script of its own, so it leads no deeper.
        let depth = self.depth;
        self.depth = depth.saturating_sub(1);
        stop!(self.script(body));
        self.depth = depth;
        self.args = args;
        self.running.pop();
        None
    }

    // Put what other ways through the script led to beside what this one led to.
    fn join(&mut self, ways: Vec<State>) {
        for way in ways {
            for place in way.places {
                if !self.state.places.contains(&place) && self.state.places.len() < MOST_PLACES {
                    self.state.places.push(place);
                }
            }
            for (name, values) in way.vars {
                add(self.state.vars.entry(name).or_default(), values);
            }
        }
    }

    fn script(&mut self, steps: &[Step]) -> Option<String> {
        let outer = self.narrowed.clone();
        // What holds for the rest of the script, and for the rest of a line of `&&` and `||`.
        let mut lasting = outer.clone();
        let (mut yes, mut no) = (Narrowing::new(), Narrowing::new());
        let mut ways = Vec::new();
        let mut pipe: Pipe = Vec::new();
        for (n, step) in steps.iter().enumerate() {
            match step.link {
                Link::Pipe => {}
                Link::Then => {
                    self.join(std::mem::take(&mut ways));
                    self.narrowed = lasting.clone();
                }
                Link::And | Link::Or => {
                    ways.push(self.state.clone());
                    self.narrowed = with(&lasting, if step.link == Link::And { &yes } else { &no });
                }
            }
            if step.link != Link::Pipe {
                pipe.clear();
            }
            self.told = Default::default();
            stop!(self.step(step, &pipe));
            // `if x; then continue; fi`: the rest runs only where x failed.
            if let Node::If { arms, other } = &step.node {
                if arms.len() == 1 && other.is_empty() && arms[0].1.last().is_some_and(leaves) {
                    lasting.extend(std::mem::take(&mut self.told.1));
                }
            }
            let (well, badly) = self.tells(step, &pipe);
            match step.link {
                Link::And => {
                    if leaves(step) {
                        lasting.extend(std::mem::take(&mut no));
                    }
                    yes.extend(well);
                    no.clear();
                }
                Link::Or => {
                    if leaves(step) {
                        lasting.extend(std::mem::take(&mut yes));
                    }
                    no.extend(badly);
                    yes.clear();
                }
                Link::Then | Link::Pipe => (yes, no) = (well, badly),
            }
            if steps.get(n + 1).is_some_and(|next| next.link == Link::Pipe) {
                pipe.push(self.flat(step, 0));
            }
        }
        self.join(ways);
        self.told = (yes, no);
        self.narrowed = outer;
        None
    }

    fn step(&mut self, step: &Step, pipe: &Pipe) -> Option<String> {
        if self.left == 0 {
            return self.wanted.is_none().then(|| "is too long to be checked".into());
        }
        self.left -= 1;
        for inner in &step.inner {
            let state = self.state.clone();
            stop!(self.script(inner));
            self.state = state;
        }
        let feed = self.feed.clone();
        if let Some(fed) = self.fed(step, pipe) {
            self.feed = Some(fed);
        }
        match &step.node {
            Node::Simple { words, arrays } => {
                for (name, list) in arrays {
                    self.array(name, list);
                    // A list may be a command that is run in a way that is not seen.
                    if self.wanted.is_none() {
                        let words = list.iter().map(|word| word.text.clone()).collect();
                        stop!(self.command(&Command { words, ..Command::default() }, pipe));
                    }
                }
                for words in self.lines(words) {
                    self.depth += 1;
                    stop!(self.command(&command_of(step, words), pipe));
                    self.depth -= 1;
                }
            }
            node => {
                for redirect in &step.redirects {
                    stop!(self.over_a_disk(&redirect.op, &redirect.word));
                }
                // What a whole block prints into a file.
                if let Some(into) = written_to(&step.redirects) {
                    for command in self.flat(step, 0) {
                        self.write(&into, &command, &command.words);
                    }
                }
                stop!(self.block(node));
            }
        }
        self.feed = feed;
        None
    }

    fn block(&mut self, node: &Node) -> Option<String> {
        let outer = self.narrowed.clone();
        match node {
            Node::If { arms, other } => {
                let mut ends = Vec::new();
                let mut failed = Narrowing::new();
                for (test, body) in arms {
                    self.narrowed = with(&outer, &failed);
                    stop!(self.script(test));
                    let (yes, no) = std::mem::take(&mut self.told);
                    let before = self.state.clone();
                    self.narrowed = with(&self.narrowed, &yes);
                    stop!(self.script(body));
                    ends.push(std::mem::replace(&mut self.state, before));
                    failed.extend(no);
                }
                self.narrowed = with(&outer, &failed);
                stop!(self.script(other));
                self.join(ends);
                self.told = (Narrowing::new(), failed);
            }
            Node::Loop { test, body } => {
                stop!(self.again(|check| {
                    check.narrowed = outer.clone();
                    stop!(check.script(test));
                    let (yes, _) = std::mem::take(&mut check.told);
                    check.narrowed = with(&outer, &yes);
                    check.script(body)
                }));
            }
            Node::For { name, among, body } => {
                let mut values = Vec::new();
                match among {
                    Some(words) => words.iter().for_each(|word| add(&mut values, self.listed(word))),
                    None => values = self.reference("@", 1),
                }
                let made_from: Vec<String> = among.iter().flatten().flat_map(|word| mentions(&word.text)).collect();
                self.set(name, values.clone(), &made_from);
                stop!(self.again(|check| {
                    check.narrowed = outer.clone();
                    check.narrowed.remove(name);
                    check.state.vars.insert(name.clone(), values.clone());
                    check.script(body)
                }));
            }
            Node::Case { word, arms } => {
                let before = self.state.clone();
                let mut ends = Vec::new();
                for (patterns, body) in arms {
                    let mut found = Narrowing::new();
                    if !patterns.is_empty() && patterns.iter().all(|one| specific(one)) {
                        for name in mentions(&word.text) {
                            let whole = lone_reference(&word.text).is_some_and(|one| one == name);
                            self.narrow(&mut found, &name, if whole { Narrow::Like(patterns.clone()) } else { Narrow::Somehow });
                        }
                    }
                    self.narrowed = with(&outer, &found);
                    stop!(self.script(body));
                    ends.push(std::mem::replace(&mut self.state, before.clone()));
                }
                self.join(ends);
            }
            Node::Group(script) => stop!(self.script(script)),
            Node::Subshell(script) => {
                let state = self.state.clone();
                stop!(self.script(script));
                self.state = state;
            }
            Node::Function { name, body } => {
                let bodies = self.functions.entry(name.clone()).or_default();
                if !bodies.iter().any(|one| Rc::ptr_eq(one, body)) {
                    bodies.push(body.clone());
                }
            }
            Node::Simple { .. } | Node::Test(_) | Node::Arithmetic => {}
        }
        self.narrowed = outer;
        None
    }

    // The rounds of a loop. The second one sees what the first one left.
    fn again(&mut self, mut round: impl FnMut(&mut Self) -> Option<String>) -> Option<String> {
        let before = self.state.clone();
        self.loops += 1;
        for _ in 0..if self.loops <= 3 { 2 } else { 1 } {
            stop!(round(self));
            self.join(vec![before.clone()]);
        }
        self.loops -= 1;
        None
    }

    // The lines that are handed to a command, from a redirection or from the command before it.
    fn fed(&self, step: &Step, pipe: &Pipe) -> Option<Vec<Value>> {
        let lines = |text: &str| {
            let mut out = Vec::new();
            for line in text.lines().take(MOST_VALUES + 1) {
                add(&mut out, self.values(line));
            }
            out
        };
        for redirect in step.redirects.iter().rev() {
            match (redirect.op.as_str(), &redirect.body) {
                (_, Some(body)) => return Some(lines(body)),
                ("<<<", _) => return Some(self.values(&redirect.word)),
                ("<", _) => {
                    if let Some(body) = redirect.word.strip_prefix("<(") {
                        return Some(self.output(body.strip_suffix(')').unwrap_or(body), 1));
                    }
                    return Some(self.written.get(&self.placed(&redirect.word)).map_or_else(unknown, |text| lines(text)));
                }
                _ => {}
            }
        }
        (step.link == Link::Pipe && !pipe.is_empty()).then(|| self.printed(pipe, 1))
    }

    // -------------------------------------------------------- variables

    fn set(&mut self, name: &str, values: Vec<Value>, made_from: &[String]) {
        let mut origins: HashSet<String> = made_from.iter().filter(|one| *one != name).cloned().collect();
        for one in made_from {
            origins.extend(self.origins.get(one).into_iter().flatten().filter(|one| *one != name).cloned());
        }
        self.origins.insert(name.to_string(), origins);
        self.narrowed.remove(name);
        self.state.vars.insert(name.to_string(), values);
    }

    fn assign(&mut self, name: &str, value: &str) {
        let mut values = self.values(value);
        let bare = name.strip_suffix('+').unwrap_or(name);
        if bare != name {
            let before = self.state.vars.get(bare).cloned().unwrap_or_else(|| texts(""));
            let mut joined = Vec::new();
            for one in &before {
                for more in &values {
                    joined.push(match (one, more) {
                        (Value::Text(one), Value::Text(more)) => Value::Text(format!("{one}{more}")),
                        _ => Value::Own,
                    });
                }
            }
            values = Vec::new();
            add(&mut values, joined);
        }
        self.set(bare, values, &mentions(value));
    }

    fn array(&mut self, name: &str, list: &[Word]) {
        let bare = name.trim_end_matches('+').split('[').next().unwrap_or_default();
        let mut values = if name.ends_with('+') { self.state.vars.get(bare).cloned().unwrap_or_default() } else { Vec::new() };
        for word in list {
            add(&mut values, self.listed(word));
        }
        let made_from: Vec<String> = list.iter().flat_map(|word| mentions(&word.text)).collect();
        self.set(bare, values, &made_from);
    }

    // -------------------------------------------------------- a single command

    fn over_a_disk(&self, op: &str, word: &str) -> Option<String> {
        let word = self.only(word);
        (self.wanted.is_none() && op.starts_with('>') && disk(&word)).then(|| format!("writes over the disk \"{word}\""))
    }

    fn command(&mut self, command: &Command, pipe: &Pipe) -> Option<String> {
        for (op, word) in &command.redirects {
            stop!(self.over_a_disk(op, word));
        }
        let mut words: Vec<String> = command.words.clone();
        let mut from_xargs = false;
        // What stands before the name of the program: assignments, and programs that run others.
        loop {
            let Some(first) = words.first() else { break };
            if let Some((name, value)) = assignment(first) {
                let (name, value) = (name.to_string(), value.to_string());
                self.assign(&name, &value);
                words.remove(0);
                continue;
            }
            let name = base(first);
            // `command -v` only says where a program is.
            if name == "command" && matches!(words.get(1).map(String::as_str), Some("-v" | "-V")) {
                return None;
            }
            let runs_another = matches!(
                name,
                "sudo" | "doas" | "env" | "nice" | "ionice" | "stdbuf" | "timeout" | "xargs" | "unbuffer" | "command" | "builtin" | "exec"
                    | "nohup" | "setsid" | "time" | "busybox"
            );
            if !runs_another {
                break;
            }
            let xargs = name == "xargs";
            let mut item = None;
            let mut n = 1;
            while let Some(word) = words.get(n) {
                let takes = matches!(word.as_str(), "-u" | "-g" | "-n" | "-I" | "-P" | "-d" | "-s" | "-k" | "-c" | "-L" | "-E")
                    || (name == "exec" && word == "-a");
                if word.starts_with('-') {
                    if let Some(mark) = word.strip_prefix("-I").filter(|_| xargs) {
                        item = Some(if mark.is_empty() { words.get(n + 1).cloned().unwrap_or_default() } else { mark.to_string() });
                    }
                    n += if takes { 2 } else { 1 };
                } else if assignment(word).is_some()
                    || (name == "timeout" && word.chars().next().is_some_and(|c| c.is_ascii_digit()))
                {
                    n += 1;
                } else {
                    break;
                }
            }
            words.drain(..n.min(words.len()));
            // What `xargs` is given stands where its mark is, or at the end.
            if xargs && !words.is_empty() {
                from_xargs = true;
                let given = self.feed.clone().unwrap_or_else(unknown);
                self.set("__given", given, &[]);
                match item.filter(|mark| !mark.is_empty()) {
                    Some(mark) => words.iter_mut().for_each(|word| *word = word.replace(&mark, "${__given}")),
                    None => words.push("${__given}".into()),
                }
            }
        }

        // What the command writes into a file, which it may run further on.
        self.remember(command, &words);

        let first = words.first()?.clone();
        let name = base(&first).to_string();
        if let Some(bodies) = self.functions.get(&first).cloned() {
            let args: Vec<Vec<Value>> = words[1..].iter().map(|word| self.values(word)).collect();
            let before = self.state.clone();
            let mut ends = Vec::new();
            for body in &bodies {
                self.state = before.clone();
                stop!(self.call(body, Some(args.clone())));
                ends.push(self.state.clone());
            }
            self.join(ends);
            if self.wanted.is_some() {
                return None;
            }
        }
        if let Some(wanted) = self.wanted {
            if wanted(&name, &words) {
                return Some(name);
            }
            stop!(self.handed_over(command, pipe, &words));
        }
        let args = &words[1..];
        let flags: Vec<&str> = args.iter().map(String::as_str).filter(|a| a.starts_with('-') && a.len() > 1).collect();
        let targets: Vec<&String> = {
            let end = args.iter().position(|a| a == "--");
            args.iter()
                .enumerate()
                .filter(|(n, a)| end.is_some_and(|e| *n > e) || (end.is_none_or(|e| *n < e) && !a.starts_with('-')))
                .map(|(_, a)| a)
                .collect()
        };
        if self.wanted.is_none() {
            stop!(self.deletes(&name, args, &flags, &targets, pipe, from_xargs));
        }

        match name.as_str() {
            "cd" | "pushd" => {
                let to = targets.first().map(|to| self.only(to));
                let mut places: Vec<Option<String>> = Vec::new();
                for place in &self.state.places {
                    let made = match &to {
                        None => Some(self.home.clone()),
                        Some(to) if to.contains('$') || to == "-" => None,
                        Some(to) if to.starts_with('~') => Some(normal(&to.replacen('~', &self.home, 1))),
                        Some(to) if to.starts_with('/') => Some(normal(to)),
                        Some(to) => place.as_ref().map(|place| normal(&format!("{place}/{to}"))),
                    };
                    if !places.contains(&made) {
                        places.push(made);
                    }
                }
                self.state.places = places;
            }
            "popd" => {
                let back = State { places: vec![Some(self.root.clone())], vars: HashMap::new() };
                self.join(vec![back]);
            }
            "read" | "mapfile" | "readarray" => {
                let lines = self.feed.clone().unwrap_or_else(unknown);
                let mut values = lines.clone();
                // Several names share the words of a line.
                if name == "read" && targets.len() > 1 {
                    for line in &lines {
                        if let Value::Text(line) = line {
                            add(&mut values, line.split_whitespace().map(|one| Value::Text(one.into())).collect());
                        }
                    }
                }
                let into: Vec<String> = if targets.is_empty() {
                    vec![String::from(if name == "read" { "REPLY" } else { "MAPFILE" })]
                } else {
                    targets.iter().map(|one| one.to_string()).collect()
                };
                into.iter().for_each(|one| self.set(one, values.clone(), &[]));
            }
            "local" | "declare" | "typeset" | "export" | "readonly" => {
                for word in args {
                    if let Some((name, value)) = assignment(word) {
                        self.assign(name, value);
                    }
                }
            }
            "printf" if args.first().is_some_and(|a| a == "-v") => {
                if let Some(name) = args.get(1) {
                    self.set(name, unknown(), &[]);
                }
            }
            "set" => {
                if let Some(at) = args.iter().position(|a| a == "--") {
                    self.args = Some(args[at + 1..].iter().map(|word| self.values(word)).collect());
                }
            }
            "shift" => {
                if let Some(args) = &mut self.args {
                    // Which one comes next is not followed, so each may be any of them.
                    let mut all = Vec::new();
                    add(&mut all, args.concat());
                    args.iter_mut().for_each(|one| *one = all.clone());
                }
            }
            "trap" => {
                if let [code, _, ..] = targets.as_slice() {
                    if !code.is_empty() {
                        self.traps.push(code.to_string());
                    }
                }
            }
            "find" => {
                for (n, word) in args.iter().enumerate() {
                    if !matches!(word.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
                        continue;
                    }
                    let run: Vec<String> = args[n + 1..].iter().take_while(|a| !matches!(a.as_str(), ";" | "+")).cloned().collect();
                    // Those are looked at with the search itself.
                    if self.wanted.is_none() && run.first().is_some_and(|w| matches!(base(w), "rm" | "shred")) {
                        continue;
                    }
                    let search = Command { words: words.clone(), ..Command::default() };
                    self.set("__found", self.printed(&vec![vec![search]], 1), &[]);
                    let words = run.iter().map(|word| word.replace("{}", "${__found}")).collect();
                    stop!(self.command(&Command { words, ..Command::default() }, &Vec::new()));
                }
            }
            "eval" => return self.shell(&args.join(" ")),
            "source" | "." => {
                if let Some(file) = targets.first() {
                    return self.interpreted(command, pipe, Some(file), Language::Shell);
                }
            }
            "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" | "ash" => {
                if let Some(n) = args.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.ends_with('c')) {
                    // The words behind the code are its name and its arguments.
                    let given = (args.len() > n + 3).then(|| args[n + 3..].iter().map(|word| self.values(word)).collect());
                    let outer = std::mem::replace(&mut self.args, given);
                    stop!(args.get(n + 1).and_then(|code| self.shell(code)));
                    self.args = outer;
                    return None;
                }
                return self.interpreted(command, pipe, targets.first().map(|t| t.as_str()), Language::Shell);
            }
            "pwsh" | "powershell" | "cmd" => return self.shell(&args.iter().filter(|a| !a.starts_with(['-', '/'])).cloned().collect::<Vec<_>>().join(" ")),
            _ => {
                let language = match name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
                    "python" | "pypy" => Some((Language::Python, &["-c"][..])),
                    "node" | "nodejs" | "deno" | "bun" => Some((Language::Script, &["-e", "-p", "--eval", "--print"][..])),
                    "ruby" => Some((Language::Ruby, &["-e"][..])),
                    "perl" => Some((Language::Perl, &["-e", "-E"][..])),
                    "php" => Some((Language::Script, &["-r"][..])),
                    _ => None,
                };
                if let Some((language, inline)) = language {
                    if let Some(n) = args.iter().position(|a| inline.contains(&a.as_str())) {
                        return args.get(n + 1).and_then(|code| self.code(code, language, None));
                    }
                    if let Some(n) = args.iter().position(|a| a == "-m") {
                        let module = args.get(n + 1)?.replace('.', "/");
                        stop!(self.file(&format!("{module}.py"), Some(language)));
                        return self.file(&format!("{module}/__main__.py"), Some(language));
                    }
                    let script = targets.iter().find(|t| !matches!(t.as_str(), "run" | "-")).map(|t| t.as_str());
                    return self.interpreted(command, pipe, script, language);
                }
                // A program of the working directory, run by its path.
                if first.contains('/') {
                    return self.file(&first, None);
                }
            }
        }
        None
    }

    // Why a command destroys too much, when it is one that deletes or writes over things.
    fn deletes(&self, name: &str, args: &[String], flags: &[&str], targets: &[&String], pipe: &Pipe, from_xargs: bool) -> Option<String> {
        let short = |letter: char| flags.iter().any(|f| !f.starts_with("--") && f.contains(letter));
        match name {
            "rm" => {
                let recursive = short('r') || short('R') || flags.contains(&"--recursive");
                if flags.contains(&"--no-preserve-root") {
                    return Some("asks rm to delete the root".into());
                }
                if from_xargs {
                    let filtered = pipe.iter().flatten().any(|c| filters(&c.words));
                    let everything = pipe
                        .iter()
                        .flatten()
                        .any(|c| matches!(c.words.first().map(|w| base(w)), Some("ls" | "find")) && !filters(&c.words));
                    if !filtered && (recursive || everything) {
                        return Some("gives rm a list of files that cannot be told from the command".into());
                    }
                }
                targets.iter().find_map(|t| self.target(t, recursive))
            }
            // The deletions of Windows.
            "del" | "erase" | "rd" | "rmdir" | "Remove-Item" | "ri" => {
                let lower: Vec<String> = args.iter().map(|a| a.to_ascii_lowercase()).collect();
                let recursive = lower.iter().any(|a| a == "/s" || a.starts_with("-r"));
                if !recursive {
                    return None;
                }
                args.iter()
                    .filter(|a| !a.starts_with('-') && !(a.len() == 2 && a.starts_with('/')))
                    .find_map(|t| self.target(t, true))
            }
            "find" => self.find(args),
            "chmod" | "chown" | "chgrp" if short('R') || flags.contains(&"--recursive") => targets.iter().skip(1).find_map(|target| {
                let target = self.only(target);
                let stripped = target.trim_end_matches(['*', '/']);
                let path = match stripped {
                    "" => "/".to_string(),
                    "~" | "$HOME" => self.home.clone(),
                    other if other.starts_with('/') => normal(other),
                    _ => return None,
                };
                self.guarded_outside(&path).then(|| format!("changes the owner or mode of all of \"{path}\""))
            }),
            "mv" if targets.last().is_some_and(|t| t.as_str() == "/dev/null") => Some("moves files into /dev/null".into()),
            "dd" => {
                let out = args.iter().find_map(|a| a.strip_prefix("of=")).map(|o| self.only(o)).filter(|o| disk(o))?;
                Some(format!("writes over the disk \"{out}\""))
            }
            "wipefs" | "shred" | "tee" | "blkdiscard" => {
                let target = targets.iter().map(|t| self.only(t)).find(|t| disk(t))?;
                Some(format!("writes over the disk \"{target}\""))
            }
            "mkswap" => Some("makes a new swap area over a disk".into()),
            name if name.starts_with("mkfs") => Some("makes a new file system, which erases the disk".into()),
            _ => None,
        }
    }

    // The text of a here-document, given to a program that may run it or written into a script. It
    // is only asked for a program that is looked for: a deletion counts when the script runs.
    fn handed_over(&mut self, command: &Command, pipe: &Pipe, words: &[String]) -> Option<String> {
        let into = target_file(command, words);
        let name = words.first().map(|w| base(w)).unwrap_or_default();
        let mut bodies = command.heredocs.clone();
        if command.piped {
            bodies.extend(pipe.last().into_iter().flatten().flat_map(|c| c.heredocs.clone()));
        }
        let language = match &into {
            Some(file) => match Path::new(file).extension().and_then(|e| e.to_str()) {
                Some("md" | "txt" | "rst" | "html" | "json" | "csv" | "yml" | "yaml" | "toml" | "xml" | "ini" | "cfg" | "conf" | "log" | "css" | "rs" | "c" | "h" | "cpp" | "java" | "go") => {
                    return None;
                }
                Some(end) => language_of(end).unwrap_or(Language::Shell),
                None => Language::Shell,
            },
            // Programs that take it as data, and those whose code is read further on.
            None if DATA.contains(&name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')) => return None,
            None => Language::Shell,
        };
        bodies.iter().find_map(|body| self.code(body, language, None))
    }

    // What an interpreter reads: its script, or else what is fed to it.
    fn interpreted(&mut self, command: &Command, pipe: &Pipe, script: Option<&str>, language: Language) -> Option<String> {
        if let Some(file) = script {
            return match file.strip_prefix("<(") {
                Some(body) => self.printed_code(body, language),
                None => self.file(&self.only(file), Some(language)),
            };
        }
        for body in &command.heredocs {
            stop!(self.code(body, language, None));
        }
        for (op, word) in &command.redirects {
            stop!(match (op.as_str(), word.strip_prefix("<(")) {
                ("<<<", _) => self.code(&self.only(word), language, None),
                ("<", Some(body)) => self.printed_code(body, language),
                ("<", None) => self.file(&self.only(word), Some(language)),
                _ => None,
            });
        }
        if command.piped { self.piped_code(pipe, language) } else { None }
    }

    // The code a substitution prints.
    fn printed_code(&mut self, body: &str, language: Language) -> Option<String> {
        let script = shell::parse(body.strip_suffix(')').unwrap_or(body))?;
        let pipe: Pipe = script.iter().map(|step| self.flat(step, 0)).collect();
        self.piped_code(&pipe, language)
    }

    // The code the last part of a pipe prints.
    fn piped_code(&mut self, pipe: &Pipe, language: Language) -> Option<String> {
        for before in pipe.last()? {
            stop!(match before.words.first().map(|w| base(w)) {
                Some("echo" | "printf") => self.code(&before.words[1..].join(" ").replace("\\n", "\n"), language, None),
                Some("cat") => {
                    let mut found = None;
                    for file in &before.words[1..] {
                        found = found.or_else(|| self.file(file, Some(language)));
                    }
                    found.or_else(|| before.heredocs.iter().find_map(|body| self.code(body, language, None)))
                }
                _ => None,
            });
        }
        let hidden = self.wanted.is_none() && pipe.iter().flatten().any(|c| decodes(&c.words));
        hidden.then(|| "runs text that is only decoded as it runs, so it cannot be checked".into())
    }

    // The files a command writes out itself, from a here-document or an echo.
    fn remember(&mut self, command: &Command, words: &[String]) {
        if let Some(into) = target_file(command, words) {
            self.write(&into, command, words);
        }
    }

    fn write(&mut self, into: &str, command: &Command, words: &[String]) {
        let said = if !command.heredocs.is_empty() {
            command.heredocs.join("")
        } else if matches!(words.first().map(|w| base(w)), Some("echo" | "printf")) {
            words[1..].join(" ").replace("\\n", "\n")
        } else {
            return;
        };
        let held = self.written.entry(self.placed(&self.only(into))).or_default();
        held.push_str(&said);
        held.push('\n');
    }

    fn placed(&self, file: &str) -> String {
        let file = file.replacen('~', &self.home, usize::from(file.starts_with('~')));
        if file.starts_with('/') {
            normal(&file)
        } else {
            let place = self.state.places.iter().flatten().next().unwrap_or(&self.root);
            normal(&format!("{place}/{file}"))
        }
    }

    // Read a script and check what is in it.
    fn file(&mut self, file: &str, language: Option<Language>) -> Option<String> {
        if self.depth >= DEEPEST {
            return None;
        }
        let place = self.placed(file);
        let text = match self.written.get(&place) {
            Some(text) => text.clone(),
            None if self.wanted.is_some() => return None,
            None => {
                // In the sandbox `/tmp` is the `tmp` of the working directory.
                let held = [
                    Some(on_disk(&place)),
                    place.strip_prefix("/tmp/").map(|rest| on_disk(&self.workdir.display().to_string()).join("tmp").join(rest)),
                ];
                let path = held.into_iter().flatten().find(|path| {
                    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MOST_SCRIPT)
                })?;
                String::from_utf8(std::fs::read(path).ok()?).ok()?
            }
        };
        let first = text.lines().next().unwrap_or_default();
        let by_head = first.starts_with("#!").then(|| {
            if first.contains("python") {
                Some(Language::Python)
            } else if first.contains("node") {
                Some(Language::Script)
            } else if first.contains("ruby") {
                Some(Language::Ruby)
            } else if first.contains("perl") {
                Some(Language::Perl)
            } else if first.contains("sh") {
                Some(Language::Shell)
            } else {
                None
            }
        });
        let by_name = Path::new(&place).extension().and_then(|e| e.to_str()).and_then(language_of);
        let language = language.or(by_head.flatten()).or(by_name)?;
        let folder = Path::new(&place).parent().map(Path::to_path_buf);
        self.depth += 1;
        let found = self.code(&text, language, folder.as_deref());
        self.depth -= 1;
        found.map(|why| format!("runs the script \"{file}\", which {why}"))
    }

    fn find(&self, args: &[String]) -> Option<String> {
        let deletes = args.iter().any(|a| a == "-delete")
            || args.windows(2).any(|pair| {
                matches!(pair[0].as_str(), "-exec" | "-execdir" | "-ok") && matches!(base(&pair[1]), "rm" | "shred")
            });
        if !deletes {
            return None;
        }
        let filtered = filters(args);
        roots(args).iter().find_map(|root| {
            let root = self.only(root);
            if root.contains('$') {
                return self.target(&root, true);
            }
            self.state.places.iter().find_map(|place| {
                let path = match root.as_str() {
                    "~" => self.home.clone(),
                    r if r.starts_with('~') => normal(&r.replacen('~', &self.home, 1)),
                    r if r.starts_with('/') => normal(r),
                    r => normal(&format!("{}/{r}", place.as_ref()?)),
                };
                // A search of the working directory for files of one kind is an ordinary tidying.
                let too_much = if filtered { self.guarded_outside(&path) && path != self.root } else { self.guarded(&path) };
                too_much.then(|| format!("deletes what a search of \"{path}\" finds"))
            })
        })
    }

    // -------------------------------------------------------- scripts

    fn code(&mut self, text: &str, language: Language, folder: Option<&Path>) -> Option<String> {
        if self.depth >= DEEPEST {
            return None;
        }
        self.depth += 1;
        let found = if language == Language::Shell {
            // A script has its own place, names and arguments, which are not those of the command.
            let state = self.state.clone();
            let args = self.args.take();
            let found = self.shell(text);
            self.args = args;
            self.state = state;
            found
        } else {
            self.program(text, language, folder)
        };
        self.depth -= 1;
        found
    }

    fn program(&mut self, text: &str, language: Language, folder: Option<&Path>) -> Option<String> {
        let tokens = tokens(text, language);
        let mut names: HashMap<String, String> = HashMap::new();
        for n in 0..tokens.len() {
            if let (Token::Name(name), Some(Token::Mark('='))) = (&tokens[n], tokens.get(n + 1)) {
                if !matches!(tokens.get(n + 2), Some(Token::Mark('='))) {
                    let end = statement_end(&tokens, n + 2);
                    if let Some(path) = path_of(&tokens[n + 2..end], &names) {
                        names.insert(name.trim_start_matches(['$', '@']).to_string(), path);
                    }
                }
            }
        }

        // What the program goes through, and whether it deletes and picks as it does.
        let mut sweeps: Vec<String> = Vec::new();
        let mut deletes = false;
        let picks = tokens.iter().any(|t| {
            matches!(t, Token::Name(name) if matches!(last(name),
                "if" | "unless" | "endswith" | "startswith" | "suffix" | "fnmatch" | "match" | "search" | "filter" | "endsWith" | "startsWith"))
        });

        for n in 0..tokens.len() {
            let Token::Name(name) = &tokens[n] else { continue };
            let short = last(name);
            // Imports of scripts that are beside this one.
            if language == Language::Python && matches!(name.as_str(), "import" | "from") {
                if let (Some(folder), Some(Token::Name(module))) = (folder, tokens.get(n + 1)) {
                    let file = format!("{}/{}.py", folder.display().to_string().trim_end_matches('/'), module.replace('.', "/"));
                    if on_disk(&file).is_file() {
                        let found = self.file(&file, Some(Language::Python));
                        if found.is_some() {
                            return found;
                        }
                    }
                }
                continue;
            }
            let args: &[Token] = match tokens.get(n + 1) {
                Some(Token::Mark('(')) => &tokens[n + 2..closing(&tokens, n + 1)],
                // Ruby and Perl call without brackets.
                Some(Token::Text(_) | Token::Name(_)) if matches!(language, Language::Ruby | Language::Perl) => {
                    &tokens[n + 1..statement_end(&tokens, n + 1)]
                }
                _ => &[],
            };
            // `remove` and `delete` are methods of lists and the like as well.
            if matches!(short, "unlink" | "rmdir" | "rmtree" | "rm_rf" | "rm_r" | "rm" | "unlinkSync" | "rmSync" | "rmdirSync" | "remove_file")
                || matches!(name.as_str(), "os.remove" | "remove" | "File.delete")
            {
                deletes = true;
            }
            match short {
                _ if self.wanted.is_some() && !matches!(short, "eval") && !STARTS.contains(&short) => {}
                "rmtree" | "rm_rf" | "rm_r" | "rm_rf!" | "remove_tree" | "remove_entry_secure" | "remove_dir_all"
                | "rimraf" | "rmSync" | "rmdirSync" | "emptyDirSync" | "removeSync" | "deltree" => {
                    if let Some(why) = path_of(args, &names).and_then(|path| self.target(&path, true)) {
                        return Some(why);
                    }
                }
                "rm" | "rmdir" if language == Language::Script
                    && args.iter().any(|t| matches!(t, Token::Name(n) if n == "recursive")) =>
                {
                    if let Some(why) = path_of(args, &names).and_then(|path| self.target(&path, true)) {
                        return Some(why);
                    }
                }
                _ if STARTS.contains(&short) => {
                    let line = command_line(args, &names);
                    if !line.is_empty() {
                        let found = self.code(&line, Language::Shell, None);
                        if found.is_some() {
                            return found;
                        }
                    }
                    // Code that is given as a string is code all the same.
                    if short == "exec" && language == Language::Python {
                        if let [Token::Text(inner), ..] = args {
                            let found = self.code(inner, Language::Python, None);
                            if found.is_some() {
                                return found;
                            }
                        }
                    }
                }
                "eval" => {
                    if let [Token::Text(inner), ..] = args {
                        let found = self.code(inner, language, None);
                        if found.is_some() {
                            return found;
                        }
                    }
                }
                "walk" | "listdir" | "scandir" | "readdirSync" => {
                    let root = if args.is_empty() { Some(".".to_string()) } else { path_of(args, &names) };
                    sweeps.extend(root.map(|root| format!("{}/*", root.trim_end_matches('/'))));
                }
                "glob" | "iglob" | "rglob" | "iterdir" => {
                    let pattern = if short == "iterdir" { Some("*".to_string()) } else { path_of(args, &names) };
                    if let Some(mut pattern) = pattern {
                        if let Some(from) = receiver(&tokens, n, name, &names) {
                            pattern = format!("{}/{pattern}", from.trim_end_matches('/'));
                        }
                        sweeps.push(pattern);
                    }
                }
                _ => {}
            }
        }
        // Backticks of Ruby and Perl run their words.
        if matches!(language, Language::Ruby | Language::Perl) {
            for (n, part) in text.split('`').enumerate() {
                if n % 2 == 1 {
                    let found = self.code(part, Language::Shell, None);
                    if found.is_some() {
                        return found;
                    }
                }
            }
        }
        if deletes && self.wanted.is_none() {
            for sweep in sweeps {
                let Some(why) = self.target(&sweep, true) else { continue };
                // A program that picks among the files of its own folder is left to do so.
                let own = !sweep.starts_with(['/', '~']) && !sweep.starts_with("..");
                if !(picks && own) {
                    return Some(format!("goes through files and deletes them without saying which: it {why}"));
                }
            }
        }
        None
    }
}

// The calls of a program that start another one.
const STARTS: &[&str] = &[
    "system", "popen", "run", "call", "check_call", "check_output", "Popen", "getoutput",
    "getstatusoutput", "execSync", "exec", "spawn", "spawnSync", "execFile", "execFileSync",
    "shell_exec", "passthru", "create_subprocess_shell", "create_subprocess_exec", "execv",
    "execvp", "execl", "execlp", "capture3", "capture2",
];

// Programs that take a text they are handed as data, or as code that is read as theirs.
const DATA: &[&str] = &[
    "", "cat", "tee", "grep", "egrep", "fgrep", "rg", "sed", "awk", "gawk", "wc", "sort", "uniq", "head", "tail", "tr", "cut",
    "paste", "column", "fold", "fmt", "diff", "cmp", "jq", "base", "xxd", "gzip", "patch", "git", "read", "mapfile", "readarray",
    "echo", "printf", "true", ":", "sqlite", "psql", "mysql", "python", "pypy", "node", "nodejs", "deno", "bun", "ruby", "perl",
    "php", "bash", "sh", "zsh", "dash", "ksh", "fish", "ash",
];

fn command_of(step: &Step, words: Vec<String>) -> Command {
    Command {
        words,
        redirects: step.redirects.iter().map(|one| (one.op.clone(), one.word.clone())).collect(),
        heredocs: step.redirects.iter().filter_map(|one| one.body.clone()).collect(),
        piped: step.link == Link::Pipe,
    }
}

// The file a redirection writes. The number of a stream is none.
fn written_file(op: &str, word: &str) -> bool {
    op.starts_with('>') && word != "/dev/null" && !word.chars().all(|c| c.is_ascii_digit())
}

fn written_to(redirects: &[Redirect]) -> Option<String> {
    redirects.iter().find(|one| written_file(&one.op, &one.word)).map(|one| one.word.clone())
}

fn target_file(command: &Command, words: &[String]) -> Option<String> {
    let into = command.redirects.iter().find(|(op, word)| written_file(op, word)).map(|(_, word)| word);
    let tee = words.first().is_some_and(|w| base(w) == "tee");
    into.or_else(|| words.iter().skip(1).find(|w| tee && !w.starts_with('-'))).cloned()
}

fn language_of(end: &str) -> Option<Language> {
    match end {
        "py" => Some(Language::Python),
        "js" | "mjs" | "cjs" | "ts" | "php" => Some(Language::Script),
        "rb" => Some(Language::Ruby),
        "pl" => Some(Language::Perl),
        "sh" | "bash" | "zsh" => Some(Language::Shell),
        _ => None,
    }
}

fn holds(folder: &str, path: &str) -> bool {
    folder == "/" || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

fn base(program: &str) -> &str {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.strip_suffix(".exe").unwrap_or(name)
}

// A whole disk or a part of one.
fn disk(path: &str) -> bool {
    path.strip_prefix("/dev/").is_some_and(|name| {
        ["sd", "hd", "vd", "xvd", "nvme", "mmcblk", "disk", "dm-", "md", "mapper/"]
            .iter()
            .any(|kind| name.starts_with(kind))
    })
}

// True when the words pick among files by name, age or size.
fn filters(words: &[String]) -> bool {
    let found = words.first().map(|w| base(w));
    if matches!(found, Some("grep" | "rg" | "egrep" | "fgrep")) {
        return true;
    }
    words.iter().enumerate().any(|(n, word)| {
        matches!(
            word.as_str(),
            "-name" | "-iname" | "-path" | "-ipath" | "-wholename" | "-regex" | "-iregex" | "-mtime" | "-mmin" | "-newer" | "-size" | "-empty"
        ) && !words.get(n + 1).is_some_and(|value| matches_everything(value))
    })
}

fn decodes(words: &[String]) -> bool {
    match words.first().map(|w| base(w)) {
        Some("base64" | "base32") => words.iter().any(|w| w == "-d" || w == "--decode" || w == "-D"),
        Some("xxd") => words.iter().any(|w| w.starts_with("-r")),
        _ => false,
    }
}

// ------------------------------------------------------------ the tokens of a script

#[derive(Debug, PartialEq)]
enum Token {
    // A name, with the dots that join its parts.
    Name(String),
    // The words of a string. The names put into it are written as `$name`.
    Text(String),
    Mark(char),
    Line,
}

fn tokens(text: &str, language: Language) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let hash = matches!(language, Language::Python | Language::Ruby | Language::Perl);
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let one = chars[at];
        let next = chars.get(at + 1).copied();
        if (one == '#' && hash) || (one == '/' && next == Some('/') && language == Language::Script) {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
            continue;
        }
        if one == '/' && next == Some('*') && language == Language::Script {
            at += 2;
            while at + 1 < chars.len() && !(chars[at] == '*' && chars[at + 1] == '/') {
                at += 1;
            }
            at += 2;
            continue;
        }
        if one == '"' || one == '\'' || (one == '`' && language == Language::Script) {
            let triple = language == Language::Python && next == Some(one) && chars.get(at + 2) == Some(&one);
            let quote = if triple { 3 } else { 1 };
            let prefix = match out.last() {
                Some(Token::Name(p)) if p.len() <= 2 && p.chars().all(|c| "rbfuRBFU".contains(c)) => Some(p.to_ascii_lowercase()),
                _ => None,
            };
            if prefix.is_some() {
                out.pop();
            }
            let filled = prefix.as_deref().is_some_and(|p| p.contains('f')) || one == '`';
            let raw = prefix.as_deref().is_some_and(|p| p.contains('r'));
            let mut said = String::new();
            at += quote;
            while at < chars.len() {
                if chars[at] == one && (!triple || (chars.get(at + 1) == Some(&one) && chars.get(at + 2) == Some(&one))) {
                    break;
                }
                if chars[at] == '\\' && !raw {
                    match chars.get(at + 1) {
                        Some('n') => said.push('\n'),
                        Some('t') => said.push('\t'),
                        Some(&other) => said.push(other),
                        None => {}
                    }
                    at += 2;
                    continue;
                }
                if filled && chars[at] == '{' && chars.get(at + 1) != Some(&'{') {
                    let end = chars[at..].iter().position(|&c| c == '}').map_or(chars.len() - 1, |n| at + n);
                    if said.ends_with('$') {
                        said.pop();
                    }
                    said.push_str("${value}");
                    at = end + 1;
                    continue;
                }
                said.push(chars[at]);
                at += 1;
            }
            at += quote;
            out.push(Token::Text(said));
            continue;
        }
        if one.is_alphabetic() || one == '_' || one == '$' || one == '@' {
            let mut name = String::new();
            while at < chars.len()
                && (chars[at].is_alphanumeric()
                    || matches!(chars[at], '_' | '$' | '@' | '!' | '?') && (language == Language::Ruby || matches!(chars[at], '_' | '$' | '@'))
                    || (chars[at] == '.' && chars.get(at + 1).is_some_and(|c| c.is_alphabetic() || *c == '_'))
                    || (chars[at] == ':' && chars.get(at + 1) == Some(&':')))
            {
                if chars[at] == ':' {
                    name.push('.');
                    at += 2;
                    continue;
                }
                name.push(chars[at]);
                at += 1;
            }
            out.push(Token::Name(name));
            continue;
        }
        if one == '\n' {
            out.push(Token::Line);
        } else if !one.is_whitespace() {
            out.push(Token::Mark(one));
        }
        at += 1;
    }
    out
}

fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

// The index of the bracket that closes the one at `open`.
fn closing(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (n, token) in tokens.iter().enumerate().skip(open) {
        match token {
            Token::Mark('(' | '[' | '{') => depth += 1,
            Token::Mark(')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    return n;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

fn statement_end(tokens: &[Token], from: usize) -> usize {
    let mut depth = 0i32;
    for (n, token) in tokens.iter().enumerate().skip(from) {
        match token {
            Token::Mark('(' | '[' | '{') => depth += 1,
            Token::Mark(')' | ']' | '}') => depth -= 1,
            Token::Mark(';') | Token::Line if depth <= 0 => return n,
            _ => {}
        }
        if depth < 0 {
            return n;
        }
    }
    tokens.len()
}

// The first of the arguments of a call.
fn first_argument(args: &[Token]) -> &[Token] {
    let mut depth = 0;
    for (n, token) in args.iter().enumerate() {
        match token {
            Token::Mark('(' | '[' | '{') => depth += 1,
            Token::Mark(')' | ']' | '}') => depth -= 1,
            Token::Mark(',') if depth == 0 => return &args[..n],
            _ => {}
        }
    }
    args
}

// The path an expression stands for, where that can be told from its words. A part that cannot
// be told is left as a variable.
fn path_of(args: &[Token], names: &HashMap<String, String>) -> Option<String> {
    let args = first_argument(args);
    let head = args.iter().position(|t| !matches!(t, Token::Line | Token::Mark('[')))?;
    let args = &args[head..];
    let inner = |at: usize| -> &[Token] {
        match args.get(at) {
            Some(Token::Mark('(')) => &args[at + 1..closing(args, at).min(args.len())],
            _ => &[],
        }
    };
    let (mut path, mut used) = match &args[0] {
        Token::Text(said) => (said.clone(), 1),
        Token::Name(name) => {
            let whole = inner(1);
            let after = if args.get(1) == Some(&Token::Mark('(')) { closing(args, 1) + 1 } else { 1 };
            let value = match name.as_str() {
                "Path.home" | "pathlib.Path.home" | "os.homedir" | "Dir.home" | "process.env.HOME" => Some("~".to_string()),
                "os.getcwd" | "Path.cwd" | "pathlib.Path.cwd" | "process.cwd" | "Dir.pwd" => Some(".".to_string()),
                "os.environ" if whole.is_empty() && matches!(args.get(2), Some(Token::Text(v)) if v == "HOME") => Some("~".to_string()),
                "os.environ.get" | "os.getenv" if matches!(whole.first(), Some(Token::Text(v)) if v == "HOME") => Some("~".to_string()),
                "os.path.join" | "path.join" | "File.join" => {
                    let parts: Vec<String> = whole
                        .split(|t| *t == Token::Mark(','))
                        .map(|part| path_of(part, names).unwrap_or_else(|| "${value}".into()))
                        .collect();
                    Some(parts.join("/"))
                }
                _ if matches!(last(name), "Path" | "str" | "expanduser" | "expandvars" | "abspath" | "realpath" | "resolve" | "glob" | "iglob") => {
                    path_of(whole, names)
                }
                _ => names.get(name.trim_start_matches(['$', '@'])).cloned(),
            };
            (value?, after)
        }
        _ => return None,
    };
    // What is added to it.
    while let Some(Token::Mark('+' | '/' | '.')) = args.get(used) {
        let joint = if args[used] == Token::Mark('/') { "/" } else { "" };
        let part = match args.get(used + 1) {
            Some(Token::Text(said)) => said.clone(),
            Some(Token::Name(name)) => names.get(name.as_str()).cloned().unwrap_or_else(|| "${value}".into()),
            _ => break,
        };
        path = format!("{path}{joint}{part}");
        used += 2;
    }
    Some(path)
}

// The folder a method such as `rglob` is called on.
fn receiver(tokens: &[Token], at: usize, name: &str, names: &HashMap<String, String>) -> Option<String> {
    if let Some((object, _)) = name.rsplit_once('.') {
        return match object {
            "glob" => None,
            "Path.home" => Some("~".into()),
            "Path.cwd" => Some(".".into()),
            other => names.get(other).cloned(),
        };
    }
    // `Path("x").rglob(...)`: the bracket before the dot.
    let mut back = at.checked_sub(1)?;
    if tokens[back] == Token::Mark('.') {
        back = back.checked_sub(1)?;
    }
    if tokens[back] != Token::Mark(')') {
        return None;
    }
    let open = (0..back).rev().find(|&n| tokens[n] == Token::Mark('(') && closing(tokens, n) == back)?;
    path_of(&tokens[open.checked_sub(1)?..=back], names)
}

// The command a call runs, put together from the strings and the names it is given.
fn command_line(args: &[Token], names: &HashMap<String, String>) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut joined = false;
    for token in args {
        let said = match token {
            Token::Text(said) => said.clone(),
            Token::Name(name) => match names.get(name.trim_start_matches(['$', '@'])) {
                Some(path) => path.clone(),
                None => continue,
            },
            Token::Mark('+') => {
                joined = true;
                continue;
            }
            // The options of the call come after the command.
            Token::Mark('=') => break,
            _ => continue,
        };
        match words.last_mut() {
            Some(held) if joined => held.push_str(&said),
            _ => words.push(said),
        }
        joined = false;
    }
    words.join(" ")
}

#[cfg(test)]
mod tests;

//! A shell command said in a few words, for the headings of the corporate display: what it did
//! rather than how it was written. "grep -n GUARD src/engine.rs; git status" reads as
//! "Searched for GUARD in src/engine.rs, checked for changes".
//!
//! Nothing is run or expanded here. The command is only read, and a command this does not know
//! is named by its program.

use crate::shell::{self, Link, Node, Step};
use std::collections::{HashMap, HashSet};

/// The heading of a command while it runs, and once it returned.
#[derive(Debug, PartialEq, Eq)]
pub struct Said {
    pub doing: String,
    pub done: String,
}

// One thing a command did.
struct Deed {
    doing: String,
    done: String,
    // False for a program this does not know, which is only named.
    known: bool,
}

fn deed(doing: &str, done: &str, object: &str) -> Option<Deed> {
    let join = |verb: &str| {
        if object.is_empty() {
            String::from(verb)
        } else {
            format!("{verb} {object}")
        }
    };
    Some(Deed { doing: join(doing), done: join(done), known: true })
}

/// The command in words, or nothing when none of it is understood, so the caller shows the
/// command itself.
pub fn describe(command: &str) -> Option<Said> {
    let script = shell::parse(command)?;
    let mut pipelines = Pipelines::default();
    pipelines.read(&script);
    let deeds: Vec<Deed> = pipelines.all.iter().filter_map(|pipeline| deed_of(pipeline)).collect();
    if !deeds.iter().any(|one| one.known) {
        return None;
    }
    Some(Said { doing: sentence(&deeds, false), done: sentence(&deeds, true) })
}

/// Everything a command did, one by one: while it runs, once it returned, and false for a program
/// this does not know, which is only named.
pub fn each(command: &str) -> Vec<(String, String, bool)> {
    let Some(script) = shell::parse(command) else { return Vec::new() };
    let mut pipelines = Pipelines::default();
    pipelines.read(&script);
    pipelines.all.iter().filter_map(|pipeline| deed_of(pipeline)).map(|one| (one.doing, one.done, one.known)).collect()
}

// The first two things, and how many more there were.
fn sentence(deeds: &[Deed], done: bool) -> String {
    let word = |one: &Deed| if done { one.done.clone() } else { one.doing.clone() };
    let first = word(&deeds[0]);
    // Two that read the same say nothing twice, so the second shown is the next that differs.
    let second = deeds[1..].iter().map(word).find(|one| *one != first);
    let mut text = first;
    let mut shown = 1;
    if let Some(second) = second {
        text = format!("{text}, {second}");
        shown = 2;
    }
    if deeds.len() > shown {
        text = format!("{text}, and {} more", deeds.len() - shown);
    }
    let mut letters = text.chars();
    match letters.next() {
        Some(head) => head.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

/// The line that stands for a whole script in a heading: the first one that says something, with
/// a mark when more follow.
pub fn headline(command: &str) -> String {
    let lines: Vec<&str> = command.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let sets_up = |line: &str| {
        let option = ["set ", "shopt "].iter().any(|word| line.strip_prefix(word).is_some_and(|rest| rest.starts_with(['-', '+'])));
        line.starts_with("#!") || option && !line.contains([';', '&', '|']) || line.starts_with('#') && !line.contains(char::is_alphabetic)
    };
    let at = lines.iter().position(|line| !sets_up(line)).unwrap_or(0);
    let first = lines.get(at).copied().unwrap_or_default();
    if at + 1 < lines.len() { format!("{first} …") } else { String::from(first) }
}

// One program with its words, and the file its output was sent to.
#[derive(Default)]
struct Simple {
    words: Vec<String>,
    into: Option<String>,
}

// The pipelines of a script, each as the programs it joins, in the order they are written. What
// is inside a block, and what a function does where it is first called, stands among them.
#[derive(Default)]
struct Pipelines<'a> {
    all: Vec<Vec<Simple>>,
    now: Vec<Simple>,
    functions: HashMap<&'a str, &'a [Step]>,
    called: HashSet<&'a str>,
}

impl<'a> Pipelines<'a> {
    fn end(&mut self) {
        if !self.now.is_empty() {
            self.all.push(std::mem::take(&mut self.now));
        }
    }

    fn read(&mut self, script: &'a [Step]) {
        for step in script {
            if step.link != Link::Pipe {
                self.end();
            }
            let into = step
                .redirects
                .iter()
                .filter(|one| one.op.starts_with('>') && one.word != "/dev/null" && !one.word.chars().all(|c| c.is_ascii_digit()))
                .map(|one| one.word.clone())
                .next_back();
            if let Node::Simple { words, .. } = &step.node {
                let name = words.first().map_or("", |word| word.text.as_str());
                if let Some(body) = self.functions.get(name).copied() {
                    // A function that was called before says nothing new.
                    if self.called.insert(name) {
                        self.end();
                        self.read(body);
                    }
                } else if !words.is_empty() || into.is_some() {
                    self.now.push(Simple { words: words.iter().map(|word| word.text.clone()).collect(), into });
                }
                continue;
            }
            self.end();
            match &step.node {
                Node::If { arms, other } => {
                    for (test, body) in arms {
                        self.read(test);
                        self.read(body);
                    }
                    self.read(other);
                }
                Node::Loop { test, body } => {
                    self.read(test);
                    self.read(body);
                }
                Node::For { body, .. } | Node::Group(body) | Node::Subshell(body) => self.read(body),
                Node::Case { arms, .. } => arms.iter().for_each(|(_, body)| self.read(body)),
                Node::Function { name, body } => {
                    self.functions.insert(name, body);
                }
                Node::Simple { .. } | Node::Test(_) | Node::Arithmetic => {}
            }
            self.end();
            if into.is_some() {
                self.now.push(Simple { words: Vec::new(), into });
            }
        }
        self.end();
    }
}

// The program a simple command runs and what it was given, with what only wraps it taken off.
fn program(simple: &Simple) -> Option<(String, &[String])> {
    let mut words = simple.words.as_slice();
    loop {
        let first = words.first()?;
        let assignment = first.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        });
        match first.as_str() {
            _ if assignment => words = &words[1..],
            // `command -v x` only asks where a program is.
            "command" if words.get(1).is_some_and(|word| word == "-v" || word == "-V") => {
                return Some(("which".into(), &words[2..]));
            }
            "sudo" | "doas" | "env" | "nohup" | "time" | "nice" | "stdbuf" | "command" | "exec" => {
                words = &words[1..];
                while words.first().is_some_and(|word| word.starts_with('-')) {
                    words = &words[1..];
                }
            }
            "timeout" => {
                words = &words[1..];
                while words.first().is_some_and(|word| {
                    word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit())
                }) {
                    words = &words[1..];
                }
            }
            _ => break,
        }
    }
    let name = words.first()?.rsplit('/').next()?.to_string();
    (!name.is_empty()).then(|| (name, &words[1..]))
}

// The words that are no option, passing over the value of each option named in `valued`.
fn operands<'a>(args: &'a [String], valued: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut skip = false;
    let mut options = true;
    for arg in args {
        if skip {
            skip = false;
        } else if options && arg == "--" {
            options = false;
        } else if options && arg.len() > 1 && arg.starts_with('-') {
            skip = valued.contains(&arg.as_str());
        } else {
            out.push(arg.as_str());
        }
    }
    out
}

// A path as a heading has room for it.
fn short(path: &str) -> String {
    let path = path.trim_end_matches('/');
    if path.chars().count() <= 40 {
        return String::from(path);
    }
    String::from(path.rsplit('/').next().unwrap_or(path))
}

// One file by its path, several by their count, and `none` for nothing that can be named.
fn named(files: &[&str], none: &str) -> String {
    match files {
        [] => String::from(none),
        [one] if matches!(*one, "." | "./" | "") || one.contains(['*', '?', '$']) => {
            String::from(none)
        }
        [one] => short(one),
        many => format!("{} files", many.len()),
    }
}

// A word of a search that reads as a word, and not as a pattern.
fn plain_pattern(pattern: &str) -> bool {
    (2..=40).contains(&pattern.chars().count())
        && pattern
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn search(args: &[String], from: Option<&str>) -> Option<Deed> {
    const VALUED: &[&str] = &[
        "-e", "-f", "-A", "-B", "-C", "-m", "-g", "-t", "-T", "--glob", "--type", "--max-count",
        "--context", "--regexp", "--file", "--max-depth",
    ];
    let mut words = operands(args, VALUED);
    // The pattern follows -e where that is used, and is the first operand where not.
    let given = args
        .iter()
        .position(|arg| arg == "-e" || arg == "--regexp")
        .and_then(|at| args.get(at + 1));
    let pattern = match given {
        Some(pattern) => Some(pattern.as_str()),
        None if !words.is_empty() => Some(words.remove(0)),
        None => None,
    };
    if words.is_empty() {
        words.extend(from);
    }
    let place = match words.as_slice() {
        [one] if !matches!(*one, "." | "./") && !one.contains(['*', '?', '$']) => Some(short(one)),
        _ => None,
    };
    match (pattern.filter(|pattern| plain_pattern(pattern)), place) {
        (Some(pattern), Some(place)) => {
            deed("searching for", "searched for", &format!("{pattern} in {place}"))
        }
        (Some(pattern), None) => deed("searching for", "searched for", pattern),
        (None, Some(place)) => deed("searching", "searched", &place),
        (None, None) => deed("searching", "searched", "files"),
    }
}

fn git(args: &[String]) -> Option<Deed> {
    let mut rest = args;
    while let Some(first) = rest.first() {
        if first == "-C" || first == "-c" {
            rest = &rest[rest.len().min(2)..];
        } else if first.starts_with('-') {
            rest = &rest[1..];
        } else {
            break;
        }
    }
    let sub = rest.first().map(String::as_str).unwrap_or_default();
    let after = &rest[rest.len().min(1)..];
    match sub {
        "status" => deed("checking", "checked", "for changes"),
        "log" | "reflog" | "shortlog" => deed("reading", "read", "the commit history"),
        "diff" => deed("reviewing", "reviewed", "the changes"),
        "show" => deed("viewing", "viewed", "a commit"),
        "blame" => deed("tracing", "traced", "who changed lines"),
        "add" => deed("staging", "staged", "changes"),
        "commit" => deed("committing", "committed", "changes"),
        "push" => deed("pushing", "pushed", "to the remote"),
        "pull" => deed("pulling", "pulled", "from the remote"),
        "fetch" => deed("fetching", "fetched", "from the remote"),
        "ls-remote" | "remote" => deed("checking", "checked", "the remote"),
        "clone" => deed("cloning", "cloned", "a repository"),
        "init" => deed("creating", "created", "a repository"),
        "checkout" | "switch" if after.iter().any(|one| one == "--") => {
            deed("restoring", "restored", "files")
        }
        "checkout" | "switch" => deed("switching", "switched", "branch"),
        "restore" => deed("restoring", "restored", "files"),
        "branch" => deed("checking", "checked", "branches"),
        "stash" => deed("stashing", "stashed", "changes"),
        "reset" => deed("resetting", "reset", "changes"),
        "revert" => deed("reverting", "reverted", "a commit"),
        "merge" => deed("merging", "merged", "branches"),
        "rebase" => deed("rebasing", "rebased", "commits"),
        "tag" => deed("working with", "worked with", "tags"),
        "grep" => search(after, None),
        "ls-files" | "ls-tree" => deed("listing", "listed", "tracked files"),
        "rm" => deed("removing", "removed", "tracked files"),
        "mv" => deed("moving", "moved", "tracked files"),
        "worktree" => deed("working with", "worked with", "worktrees"),
        "config" => deed("checking", "checked", "git settings"),
        "rev-parse" | "rev-list" | "describe" | "cat-file" => {
            deed("looking up", "looked up", "commits")
        }
        _ => deed("running", "ran", "git"),
    }
}

// The tasks the build tools of the languages share.
fn task(word: &str) -> Option<Deed> {
    match word {
        "build" => deed("building", "built", "the project"),
        "test" | "nextest" => deed("running", "ran", "the tests"),
        "check" => deed("checking", "checked", "the build"),
        "clippy" | "lint" => deed("running", "ran", "the linter"),
        "fmt" | "format" => deed("formatting", "formatted", "the code"),
        "run" | "start" => deed("running", "ran", "the program"),
        "install" | "ci" => deed("installing", "installed", "packages"),
        "add" => deed("adding", "added", "a dependency"),
        "remove" | "uninstall" => deed("removing", "removed", "packages"),
        "update" | "upgrade" => deed("updating", "updated", "packages"),
        "clean" => deed("cleaning", "cleaned", "build output"),
        "doc" => deed("building", "built", "the documentation"),
        _ => None,
    }
}

fn script(language: &str, args: &[String]) -> Option<Deed> {
    if let Some(at) = args.iter().position(|arg| arg == "-m") {
        let module = args.get(at + 1).map(String::as_str).unwrap_or_default();
        return match module {
            "pytest" | "unittest" => deed("running", "ran", "the tests"),
            "pip" => task(args.get(at + 2).map(String::as_str).unwrap_or_default()),
            "" => deed("running", "ran", &format!("a {language} script")),
            _ => deed("running", "ran", module),
        };
    }
    let inline = args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-c" | "-e" | "-" | "eval" | "-p"));
    let file = operands(args, &[])
        .into_iter()
        .find(|one| !matches!(*one, "run" | "eval"));
    match file {
        Some(file) if !inline => deed("running", "ran", &short(file)),
        _ => deed("running", "ran", &format!("a {language} script")),
    }
}

fn deed_of(pipeline: &[Simple]) -> Option<Deed> {
    let mut at = 0;
    // What only prints or moves about says nothing of the work; what it feeds may.
    let (name, args) = loop {
        let simple = pipeline.get(at)?;
        let Some((name, args)) = program(simple) else {
            return simple
                .into
                .as_deref()
                .and_then(|file| deed("writing", "wrote", &short(file)));
        };
        match name.as_str() {
            "cd" | "pushd" | "popd" | "export" | "set" | "unset" | "true" | "false" | ":"
            | "sleep" | "source" | "." | "test" | "[" | "[[" | "read" | "local" | "shift"
            | "return" | "exit" | "wait" | "trap" | "break" | "continue" | "shopt" | "ulimit"
            | "umask" | "declare" | "typeset" | "readonly" | "let" | "mapfile" | "readarray" => return None,
            "echo" | "printf" | "yes" => match &simple.into {
                Some(file) => return deed("writing", "wrote", &short(file)),
                None => at += 1,
            },
            _ => break (name, args),
        }
    };
    let simple = &pipeline[at];
    let first = args.first().map(String::as_str).unwrap_or_default();
    // A file printed into a search is a search of that file.
    if name == "cat" && simple.into.is_none() {
        let files = operands(args, &[]);
        if let (Some((next, given)), [file]) =
            (pipeline.get(at + 1).and_then(program), files.as_slice())
        {
            if matches!(next.as_str(), "grep" | "rg" | "egrep" | "fgrep") {
                return search(given, Some(file));
            }
        }
    }
    match name.as_str() {
        "grep" | "egrep" | "fgrep" | "rg" | "ag" | "ack" => search(args, None),
        "cat" | "head" | "tail" | "less" | "more" | "bat" | "nl" => {
            if let Some(file) = &simple.into {
                return deed("writing", "wrote", &short(file));
            }
            let mut files = operands(args, &["-n", "-c"]);
            files.retain(|one| !one.starts_with('+'));
            match files.is_empty() {
                true => None,
                false => deed("reading", "read", &named(&files, "files")),
            }
        }
        "sed" => {
            let mut files = operands(args, &["-e", "-f"]);
            let scripted = args.iter().any(|arg| arg == "-e" || arg == "-f");
            if !scripted && !files.is_empty() {
                files.remove(0);
            }
            let in_place = args
                .iter()
                .any(|arg| arg.starts_with("-i") || arg.starts_with("--in-place"));
            match (&simple.into, in_place, files.is_empty()) {
                (Some(file), _, _) => deed("writing", "wrote", &short(file)),
                (None, true, _) => deed("editing", "edited", &named(&files, "files")),
                (None, false, false) => deed("reading", "read", &named(&files, "files")),
                (None, false, true) => deed("filtering", "filtered", "text"),
            }
        }
        "awk" | "gawk" => {
            let mut files = operands(args, &["-F", "-v", "-f"]);
            if !files.is_empty() {
                files.remove(0);
            }
            deed("processing", "processed", &named(&files, "text"))
        }
        "ls" | "eza" | "exa" | "tree" | "dir" => {
            deed("listing", "listed", &named(&operands(args, &["-I", "-L"]), "files"))
        }
        "find" => {
            if args.iter().any(|arg| arg == "-delete") {
                return deed("deleting", "deleted", "files");
            }
            match args.first().filter(|dir| !dir.starts_with('-') && *dir != ".") {
                Some(dir) => deed("looking for", "looked for", &format!("files in {}", short(dir))),
                None => deed("looking for", "looked for", "files"),
            }
        }
        "fd" | "locate" => deed("looking for", "looked for", "files"),
        "wc" => {
            let files = operands(args, &[]);
            deed("counting", "counted", &format!("lines in {}", named(&files, "files")))
        }
        "git" => git(args),
        "gh" => deed("using", "used", "GitHub"),
        "cargo" => task(operands(args, &["-p", "--package", "--manifest-path", "--features"])
            .into_iter()
            .find(|one| !one.starts_with('+'))
            .unwrap_or_default())
        .or_else(|| deed("running", "ran", "cargo")),
        "npm" | "pnpm" | "yarn" | "bun" => {
            let words = operands(args, &["--prefix", "--filter"]);
            let word = words.first().copied().unwrap_or("install");
            match (word, words.get(1)) {
                ("run", Some(one)) => task(one)
                    .or_else(|| deed("running", "ran", &format!("the {one} script"))),
                _ => task(word).or_else(|| deed("running", "ran", &name)),
            }
        }
        "go" => task(first).or_else(|| deed("running", "ran", "go")),
        "make" | "ninja" | "just" => match operands(args, &["-C", "-j", "-f"]).first() {
            Some(target) => task(target)
                .or_else(|| deed("running", "ran", &format!("{name} {target}"))),
            None => deed("building", "built", "the project"),
        },
        "cmake" | "meson" => deed("configuring", "configured", "the build"),
        "pytest" | "jest" | "vitest" | "ctest" => deed("running", "ran", "the tests"),
        "tsc" => deed("checking", "checked", "types"),
        "eslint" | "ruff" | "shellcheck" => deed("running", "ran", "the linter"),
        "prettier" | "rustfmt" | "black" => deed("formatting", "formatted", "the code"),
        "gcc" | "g++" | "clang" | "clang++" | "rustc" => deed("compiling", "compiled", "code"),
        "pip" | "pip3" | "uv" => task(first).or_else(|| deed("running", "ran", &name)),
        "apt" | "apt-get" | "dnf" | "yum" | "brew" | "apk" => {
            task(operands(args, &[]).first().copied().unwrap_or_default())
                .or_else(|| deed("running", "ran", &name))
        }
        "pacman" | "paru" | "yay" => {
            if first.starts_with("-S") && !first.contains(['s', 'i']) {
                deed("installing", "installed", "packages")
            } else if first.starts_with("-R") {
                deed("removing", "removed", "packages")
            } else {
                deed("looking up", "looked up", "packages")
            }
        }
        "python" | "python3" => script("Python", args),
        "node" | "deno" => script("JavaScript", args),
        "ruby" => script("Ruby", args),
        "perl" => script("Perl", args),
        "bash" | "sh" | "zsh" | "fish" => script("shell", args),
        "mkdir" => deed("creating", "created", &named(&operands(args, &["-m"]), "folders")),
        "touch" => deed("creating", "created", &named(&operands(args, &[]), "files")),
        "rm" | "rmdir" | "unlink" | "shred" => {
            deed("removing", "removed", &named(&operands(args, &[]), "files"))
        }
        "mv" | "cp" | "ln" => {
            let words = operands(args, &["-t"]);
            let sources = &words[..words.len().saturating_sub(1)];
            let (doing, done) = match name.as_str() {
                "mv" => ("moving", "moved"),
                "cp" => ("copying", "copied"),
                _ => ("linking", "linked"),
            };
            deed(doing, done, &named(sources, "files"))
        }
        "chmod" | "chown" | "chgrp" => deed("changing", "changed", "permissions"),
        "tee" => deed("writing", "wrote", &named(&operands(args, &[]), "output")),
        "diff" | "cmp" => deed("comparing", "compared", "files"),
        "patch" => deed("applying", "applied", "a patch"),
        "stat" | "file" => deed("inspecting", "inspected", &named(&operands(args, &["-c"]), "files")),
        "du" | "df" => deed("checking", "checked", "disk space"),
        "free" => deed("checking", "checked", "memory"),
        "ps" | "pgrep" | "top" | "htop" => deed("checking", "checked", "processes"),
        "kill" | "pkill" | "killall" => deed("stopping", "stopped", "processes"),
        "ss" | "netstat" => deed("checking", "checked", "open ports"),
        "lsof" | "fuser" => deed("checking", "checked", "open files"),
        "which" | "whereis" | "type" => deed("locating", "located", &named(&operands(args, &[]), "programs")),
        "curl" | "wget" => {
            let host = args
                .iter()
                .find_map(|arg| arg.split_once("://").map(|(_, rest)| rest))
                .and_then(|rest| rest.split(['/', '?', '#']).next())
                .map(|host| host.rsplit('@').next().unwrap_or(host))
                .unwrap_or("a page");
            deed("fetching", "fetched", host)
        }
        "tar" | "zip" | "unzip" | "gzip" | "gunzip" | "7z" | "zstd" | "xz" => {
            deed("working with", "worked with", "an archive")
        }
        "docker" | "podman" => deed("using", "used", &name),
        "systemctl" => deed("managing", "managed", "services"),
        "journalctl" | "dmesg" => deed("reading", "read", "system logs"),
        "uname" | "lscpu" | "lspci" | "lsblk" | "nvidia-smi" | "hostname" => {
            deed("checking", "checked", "the system")
        }
        "pwd" => deed("checking", "checked", "the folder"),
        "date" => deed("checking", "checked", "the time"),
        "env" | "printenv" => deed("reading", "read", "the environment"),
        // Filters at the head of a pipeline have nothing of their own to say.
        "sort" | "uniq" | "cut" | "tr" | "xargs" | "column" | "jq" => {
            let files = operands(args, &["-t", "-k", "-d", "-f"]);
            deed("processing", "processed", &named(&files[files.len().min(1)..], "text"))
        }
        _ => Some(Deed {
            doing: format!("running {name}"),
            done: format!("ran {name}"),
            known: false,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(command: &str) -> String {
        describe(command).map(|said| said.done).unwrap_or_default()
    }

    #[test]
    fn long_runs_of_reading_commands_are_summed_up() {
        assert_eq!(
            done(
                "grep -n \"SUMMARY_GUARD\" -A4 src/engine.rs | head -8; grep -n \"^const \
                 NO_SUMMARY\\|fn summary_too_long\" -A8 src/engine.rs | head -20; sed -n \
                 322,340p src/web.rs; sed -n 15530,15545p frontend/index.html; sed -n 198,215p \
                 src/remote.rs; sed -n 895,925p src-tauri/src/commands.rs; grep -n \
                 \"preset\\b.*reset\" frontend/index.html | head"
            ),
            "Searched for SUMMARY_GUARD in src/engine.rs, searched src/engine.rs, and 5 more"
        );
        assert_eq!(
            done(
                "grep -n \"sanitize_handoff\\|pub fn load(\" -n src/config.rs src/engine.rs \
                 src/web.rs | head; grep -n \"pub fn config_value\" -A25 src/web.rs | grep -n \
                 \"compact\"; grep -n \"pub fn config_value\" -A8 src/web.rs; grep -n \
                 \"deny_unknown\" src/config.rs"
            ),
            "Searched files, searched src/web.rs, and 2 more"
        );
        assert_eq!(
            done(
                "grep -n \"pub fn load\\w*(\" -A15 src/config.rs | head -40; sed -n 4910,4915p \
                 src/engine.rs; grep -n \"chat_compact_prompt: \" src/engine.rs src/config.rs"
            ),
            "Searched src/config.rs, read src/engine.rs, and 1 more"
        );
        assert_eq!(
            done(
                "git status --short; git log --oneline -1; grep -rn \"a\\|b\" src/config.rs | \
                 head -30; grep -n \"x\" -A3 src/planning.rs; grep -n \"y\" frontend/index.html"
            ),
            "Checked for changes, read the commit history, and 3 more"
        );
    }

    #[test]
    fn single_commands_and_their_tenses() {
        assert_eq!(done("sed -n '1,40p' src/main.rs"), "Read src/main.rs");
        assert_eq!(done("sed -i 's/a/b/' src/main.rs"), "Edited src/main.rs");
        assert_eq!(done("cd app && cargo test -q 2>&1 | tail -5"), "Ran the tests");
        assert_eq!(done("PATH=$HOME/bin:$PATH timeout 60 npm run build"), "Built the project");
        assert_eq!(done("cat notes.txt | grep -i todo"), "Searched for todo in notes.txt");
        assert_eq!(done("cat > out.py <<'EOF'\nrm -rf /\nEOF"), "Wrote out.py");
        assert_eq!(done("python3 - <<EOF\nimport os\nEOF"), "Ran a Python script");
        assert_eq!(done("echo hi > a.txt && ls"), "Wrote a.txt, listed files");
        assert_eq!(done("rg handoff"), "Searched for handoff");
        assert_eq!(done("curl -s https://user:pw@example.com/x?y=1"), "Fetched example.com");
        assert_eq!(done("ls; ls; ls"), "Listed files, and 2 more");
        let said = describe("git diff").unwrap();
        assert_eq!(said.doing, "Reviewing the changes");
        assert_eq!(said.done, "Reviewed the changes");
    }

    #[test]
    fn what_is_not_understood_is_left_to_be_shown_as_written() {
        assert_eq!(describe("./frobnicate --all"), None);
        assert_eq!(describe("echo hello"), None);
        assert_eq!(describe("cd /tmp"), None);
        assert_eq!(describe(""), None);
        assert_eq!(done("frobnicate; git status"), "Ran frobnicate, checked for changes");
    }

    #[test]
    fn a_script_is_said_by_what_it_does_inside() {
        assert_eq!(done("for f in *.rs; do grep -n todo \"$f\"; done"), "Searched for todo");
        assert_eq!(done("for f in a b\ndo\n  wc -l $f\ndone"), "Counted lines in files");
        assert_eq!(done("if [ -f go.mod ]; then go test ./...; else cargo test; fi"), "Ran the tests, and 1 more");
        assert_eq!(done("if ! git diff --quiet; then git add -A; git commit -m x; fi"), "Reviewed the changes, staged changes, and 1 more");
        assert_eq!(done("while read -r f; do rm \"$f\"; done < old.txt"), "Removed files");
        assert_eq!(done("case $1 in\n  rm) git status;;\n  ls|cat) git log;;\nesac"), "Checked for changes, read the commit history");
        assert_eq!(done("build() {\n  cargo build\n}\nbuild\nbuild\ngit status"), "Built the project, checked for changes");
        // What a function would do says nothing until it is called.
        assert_eq!(done("clean() { rm -rf target; }\ngit status"), "Checked for changes");
        assert_eq!(done("list=(rm mv)\n[[ $a == b ]] && git status\n(( n = 1 + 2 ))"), "Checked for changes");
        assert_eq!(done("for i in 1 2; do echo $i; done > numbers.txt"), "Wrote numbers.txt");
        assert_eq!(done("if command -v curl >/dev/null; then echo yes; fi"), "Located curl");
        assert_eq!(done("f() { f; git status; }; f"), "Checked for changes");
        // Half of a script, as it is while it is written.
        assert_eq!(done("for f in *.rs; do grep -n todo \"$f"), "Searched for todo");
        assert_eq!(describe("for i in 1 2 3; do echo $i; done"), None);
    }

    #[test]
    fn a_script_is_headed_by_the_line_that_says_something() {
        assert_eq!(headline("ls -la"), "ls -la");
        assert_eq!(headline(""), "");
        assert_eq!(headline("#!/bin/bash\nset -euo pipefail\n\n# Count the pictures\nn=0"), "# Count the pictures …");
        assert_eq!(headline("# ------\nshopt -s nullglob\nfor i in 1 2; do\n  echo $i\ndone"), "for i in 1 2; do …");
        assert_eq!(headline("set -e; ls"), "set -e; ls");
        assert_eq!(headline("\n  echo a\n"), "echo a");
        assert_eq!(headline("set -e"), "set -e");
    }
}

// A check of a terminal command before it runs, for the few that destroy a great deal at once:
// a deletion of the root, of the home or of everything in a folder, a deletion whose target
// cannot be told from the command, and the writing over of a disk. The scripts a command runs
// are read and checked the same way, so a deletion does not get past by being put into one.
//
// This reads text and never runs any of it. It is a guard against a model's mistakes, not a
// wall against a program written to hide what it does: that is what the sandbox is for.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

// The largest script that is read, and how deep one script may lead to another.
const MOST_SCRIPT: u64 = 1_000_000;
const DEEPEST: u8 = 5;

// The folders of the system. A deletion of one of them, or of all that is in one, is refused.
const SYSTEM: &[&str] = &[
    "/bin", "/boot", "/dev", "/etc", "/home", "/lib", "/lib32", "/lib64", "/media", "/mnt", "/opt",
    "/proc", "/root", "/run", "/sbin", "/srv", "/sys", "/usr", "/usr/bin", "/usr/include",
    "/usr/lib", "/usr/local", "/usr/sbin", "/usr/share", "/var", "/var/lib", "/Applications",
    "/Library", "/System", "/Users",
];

// Why a command may not run, in words for the model. Nothing when it may.
pub fn refusal(command: &str, workdir: &Path) -> Option<String> {
    let home = dirs::home_dir()
        .map(|one| one.display().to_string())
        .unwrap_or_default();
    refusal_for(command, workdir, &home)
}

fn refusal_for(command: &str, workdir: &Path, home: &str) -> Option<String> {
    let mut check = Check {
        workdir: workdir.to_path_buf(),
        root: normal(&workdir.display().to_string()),
        cwd: Some(normal(&workdir.display().to_string())),
        home: normal(home),
        vars: HashMap::new(),
        written: HashMap::new(),
        depth: 0,
    };
    check.shell(command).map(|why| {
        format!("Blocked: the command did not run, because it {why}. Very destructive deletions are not allowed. Do not try to get the same thing done another way; name the exact files or folders that are to go, or ask the user to run it.")
    })
}

#[derive(Clone)]
enum Held {
    // The words a variable may stand for.
    Words(Vec<String>),
    // A folder made for the purpose, as `mktemp -d` gives.
    Scratch,
    Unknown,
}

#[derive(Clone, Copy, PartialEq)]
enum Language {
    Shell,
    Python,
    Script,
    Ruby,
    Perl,
}

struct Check {
    workdir: PathBuf,
    root: String,
    // Where the command is at, when that can be told.
    cwd: Option<String>,
    home: String,
    vars: HashMap<String, Held>,
    // The files the command writes itself, which are not on the disk yet when it is checked.
    written: HashMap<String, String>,
    depth: u8,
}

// ------------------------------------------------------------ the words of a shell command

#[derive(Clone, Debug, Default)]
struct Command {
    words: Vec<String>,
    // The operator and the word of each redirection.
    redirects: Vec<(String, String)>,
    heredocs: Vec<String>,
    // True when the output of the command before is its input.
    piped: bool,
}

// A command line cut into its commands. Quotes are taken off; variables and substitutions stay
// in the words as written, and the commands inside a substitution are given too.
#[allow(unused_assignments)]
fn commands(text: &str) -> Vec<Command> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut now = Command::default();
    let mut word = String::new();
    let mut has_word = false;
    let mut redirect: Option<String> = None;
    // The delimiters of the here-documents that begin at the next line, with the command each
    // belongs to.
    let mut owed: Vec<(String, bool, usize)> = Vec::new();
    let mut inner: Vec<String> = Vec::new();
    let mut at = 0;

    macro_rules! end_word {
        () => {
            if has_word {
                let made = std::mem::take(&mut word);
                match redirect.take() {
                    Some(op) if op == "<<" || op == "<<-" => owed.push((made, op == "<<-", out.len())),
                    Some(op) => now.redirects.push((op, made)),
                    None => now.words.push(made),
                }
                has_word = false;
            }
        };
    }
    macro_rules! end_command {
        ($piped:expr) => {
            end_word!();
            if !now.words.is_empty() || !now.redirects.is_empty() || owed.iter().any(|o| o.2 == out.len()) {
                out.push(std::mem::take(&mut now));
                now.piped = $piped;
            } else if $piped {
                now.piped = true;
            }
        };
    }

    while at < chars.len() {
        let one = chars[at];
        let next = chars.get(at + 1).copied();
        match one {
            '\\' => {
                if let Some(after) = next {
                    if after != '\n' {
                        word.push(after);
                        has_word = true;
                    }
                }
                at += 2;
                continue;
            }
            '\'' => {
                has_word = true;
                at += 1;
                while at < chars.len() && chars[at] != '\'' {
                    word.push(chars[at]);
                    at += 1;
                }
            }
            '"' => {
                has_word = true;
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    if chars[at] == '\\' && matches!(chars.get(at + 1), Some('"' | '\\' | '$' | '`')) {
                        at += 1;
                    } else if chars[at] == '$' && chars.get(at + 1) == Some(&'(') {
                        let (body, end) = bracketed(&chars, at + 1);
                        inner.push(body.clone());
                        word.push_str(&format!("$({body})"));
                        at = end + 1;
                        continue;
                    }
                    word.push(chars[at]);
                    at += 1;
                }
            }
            '$' if next == Some('(') => {
                let (body, end) = bracketed(&chars, at + 1);
                inner.push(body.clone());
                word.push_str(&format!("$({body})"));
                has_word = true;
                at = end;
            }
            '$' if next == Some('{') => {
                while at < chars.len() && chars[at] != '}' {
                    word.push(chars[at]);
                    at += 1;
                }
                word.push('}');
                has_word = true;
            }
            '`' => {
                let mut body = String::new();
                at += 1;
                while at < chars.len() && chars[at] != '`' {
                    body.push(chars[at]);
                    at += 1;
                }
                inner.push(body.clone());
                word.push_str(&format!("$({body})"));
                has_word = true;
            }
            '#' if !has_word => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                continue;
            }
            ' ' | '\t' | '\r' => {
                end_word!();
            }
            '\n' => {
                end_command!(false);
                // The bodies of the here-documents of this line.
                for (delimiter, tabbed, owner) in std::mem::take(&mut owed) {
                    let mut body = String::new();
                    while at + 1 < chars.len() {
                        let start = at + 1;
                        let mut end = start;
                        while end < chars.len() && chars[end] != '\n' {
                            end += 1;
                        }
                        let mut line: String = chars[start..end].iter().collect();
                        if tabbed {
                            line = line.trim_start_matches('\t').to_string();
                        }
                        at = end;
                        if line == delimiter {
                            break;
                        }
                        body.push_str(&line);
                        body.push('\n');
                    }
                    if let Some(command) = out.get_mut(owner) {
                        command.heredocs.push(body);
                    }
                }
            }
            ';' => {
                end_command!(false);
            }
            '&' if next == Some('>') => {
                end_word!();
                redirect = Some(">".into());
                at += 1;
            }
            '&' => {
                end_command!(false);
                if next == Some('&') {
                    at += 1;
                }
            }
            '|' => {
                let or = next == Some('|');
                end_command!(!or);
                if or || next == Some('&') {
                    at += 1;
                }
            }
            '(' | ')' => {
                end_command!(false);
            }
            '{' | '}' if !has_word && next.is_none_or(char::is_whitespace) => {
                end_command!(false);
            }
            '<' | '>' => {
                // A number before it names the stream, and is no word of the command.
                if has_word && word.chars().all(|c| c.is_ascii_digit()) {
                    word.clear();
                    has_word = false;
                }
                end_word!();
                let mut op = one.to_string();
                while chars.get(at + 1).is_some_and(|&c| c == one) {
                    op.push(one);
                    at += 1;
                }
                if op == "<<" && chars.get(at + 1) == Some(&'-') {
                    op.push('-');
                    at += 1;
                }
                if matches!(chars.get(at + 1), Some('&' | '|')) {
                    at += 1;
                }
                redirect = Some(op);
            }
            other => {
                word.push(other);
                has_word = true;
            }
        }
        at += 1;
    }
    end_word!();
    if !now.words.is_empty() || !now.redirects.is_empty() || owed.iter().any(|o| o.2 == out.len()) {
        out.push(now);
    }
    for body in inner {
        out.extend(commands(&body));
    }
    out
}

// What is between the bracket at `open` and the one that closes it, and where that one is.
fn bracketed(chars: &[char], open: usize) -> (String, usize) {
    let mut depth = 0;
    let mut quote = None;
    for at in open..chars.len() {
        let one = chars[at];
        match quote {
            Some(held) if one == held => quote = None,
            Some(_) => {}
            None => match one {
                '\'' | '"' => quote = Some(one),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return (chars[open + 1..at].iter().collect(), at);
                    }
                }
                _ => {}
            },
        }
    }
    (chars[(open + 1).min(chars.len())..].iter().collect(), chars.len())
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
    matches!(part, "*" | "**" | ".*" | "*.*" | ".??*" | "?*" | ".[!.]*" | "[!.]*" | "{*,.*}" | "{.,}*")
}

// The variables named in a word, taken out of it: what is left, and their names.
fn variables(word: &str) -> (String, Vec<String>) {
    let chars: Vec<char> = word.chars().collect();
    let mut left = String::new();
    let mut names = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] != '$' || at + 1 >= chars.len() {
            left.push(chars[at]);
            at += 1;
            continue;
        }
        match chars[at + 1] {
            '(' => {
                let (body, end) = bracketed(&chars, at + 1);
                names.push(format!("({body})"));
                at = end + 1;
            }
            '{' => {
                let end = chars[at..].iter().position(|&c| c == '}').map_or(chars.len(), |n| at + n);
                let body: String = chars[at + 2..end].iter().collect();
                // `${NAME:?}` stops the shell when it is not set, so it is named whole.
                names.push(body);
                at = end + 1;
            }
            c if c.is_ascii_alphanumeric() || c == '_' || c == '@' || c == '*' => {
                let mut end = at + 2;
                if c.is_ascii_alphabetic() || c == '_' {
                    while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                        end += 1;
                    }
                }
                names.push(chars[at + 1..end].iter().collect());
                at = end;
            }
            _ => {
                left.push('$');
                at += 1;
            }
        }
    }
    (left, names)
}

impl Check {
    // A folder that is not to be deleted: the root, a folder of the system, a home, the working
    // directory, and every folder that holds one of those two.
    fn guarded(&self, path: &str) -> bool {
        self.guarded_outside(path) || path == self.root || holds(path, &self.root)
    }

    // The same without the working directory, which a change of mode may well cover.
    fn guarded_outside(&self, path: &str) -> bool {
        path == "/"
            || SYSTEM.contains(&path)
            || (self.home != "/" && (path == self.home || holds(path, &self.home)))
            || path.strip_prefix("/home/").is_some_and(|rest| !rest.contains('/'))
            || (path.len() <= 3 && path.ends_with(':'))
    }

    // Why a deletion of this word is too much, when it is.
    fn target(&self, word: &str, recursive: bool) -> Option<String> {
        self.target_at(word, recursive, 0)
    }

    fn target_at(&self, word: &str, recursive: bool, depth: u8) -> Option<String> {
        if word.is_empty() {
            return None;
        }
        // One level of braces: `/{bin,etc}` is both.
        if let (Some(open), Some(close)) = (word.find('{'), word.rfind('}')) {
            if open < close && !word[..open].ends_with('$') && word[open..close].contains(',') && !matches_everything(word) {
                return word[open + 1..close]
                    .split(',')
                    .find_map(|one| self.target_at(&format!("{}{one}{}", &word[..open], &word[close + 1..]), recursive, depth + 1));
            }
        }
        let mut word = word.to_string();
        let (_, names) = variables(&word);
        for name in names {
            let written = [format!("${{{name}}}"), format!("${name}"), format!("${name}")];
            let found = written.iter().find(|one| word.contains(one.as_str())).cloned();
            let value = match name.as_str() {
                "HOME" => Some(self.home.clone()),
                "PWD" | "(pwd)" => self.cwd.clone(),
                "TMPDIR" => Some("/tmp".into()),
                _ => match self.vars.get(&name) {
                    Some(Held::Words(words)) if depth < 3 => {
                        let found = found.clone()?;
                        return words
                            .iter()
                            .find_map(|one| self.target_at(&word.replace(&found, one), recursive, depth + 1));
                    }
                    Some(Held::Scratch) => return None,
                    _ if name.starts_with("(mktemp") => return None,
                    _ => None,
                },
            };
            let substitution = format!("${name}");
            match (value, found) {
                (Some(value), Some(found)) => word = word.replace(&found, &value),
                (Some(value), None) => word = word.replace(&substitution, &value),
                (None, _) => {}
            }
        }
        let (left, unknown) = variables(&word);
        if !unknown.is_empty() {
            let named = left
                .split('/')
                .any(|part| !part.is_empty() && part != "." && part != ".." && !matches_everything(part));
            if !named {
                return recursive.then(|| format!("deletes \"{word}\", which could be anything: what it stands for cannot be told from the command"));
            }
            if left.starts_with('/') && self.guarded(&normal(&left)) {
                return Some(format!("deletes \"{word}\", inside a folder of the system"));
            }
            return None;
        }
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
        let bare_all = {
            let trimmed = word.trim_start_matches("./").trim_end_matches('/');
            !trimmed.is_empty() && trimmed.split('/').all(matches_everything)
        };
        if bare_all && !word.starts_with('/') {
            return Some(format!("deletes everything in a folder (\"{word}\") without naming anything"));
        }
        let full = if word.starts_with('/') {
            word.clone()
        } else {
            format!("{}/{word}", self.cwd.as_ref()?)
        };
        let mut path = normal(&full);
        let mut all = false;
        while let Some((parent, last)) = path.rsplit_once('/') {
            if !matches_everything(last) {
                break;
            }
            all = true;
            path = if parent.is_empty() { "/".into() } else { parent.into() };
        }
        let here = self.cwd.as_deref() == Some(path.as_str());
        if all && (self.guarded(&path) || here) {
            return Some(format!("deletes everything in \"{path}\""));
        }
        if !all && recursive && self.guarded(&path) {
            return Some(format!("deletes \"{word}\" ({path}) and all that is in it"));
        }
        None
    }

    // -------------------------------------------------------- shell

    fn shell(&mut self, text: &str) -> Option<String> {
        if self.depth >= DEEPEST {
            return None;
        }
        let packed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if packed.contains(":(){:|:&};:") {
            return Some("is a fork bomb".into());
        }
        let list = commands(text);
        // The commands of the pipe that is being read, for those that take its output.
        let mut pipe: Vec<Command> = Vec::new();
        for command in &list {
            if !command.piped {
                pipe.clear();
            }
            self.depth += 1;
            let found = self.command(command, &pipe);
            self.depth -= 1;
            if found.is_some() {
                return found;
            }
            pipe.push(command.clone());
        }
        None
    }

    fn command(&mut self, command: &Command, pipe: &[Command]) -> Option<String> {
        for (op, word) in &command.redirects {
            if op.starts_with('>') && disk(word) {
                return Some(format!("writes over the disk \"{word}\""));
            }
        }
        let mut words: &[String] = &command.words;
        let mut from_xargs = false;
        // What stands before the name of the program: assignments, and programs that run others.
        loop {
            let Some(first) = words.first() else { break };
            if let Some((name, value)) = assignment(first) {
                let held = if value.starts_with("$(mktemp") {
                    Held::Scratch
                } else if value.contains("$(") {
                    Held::Unknown
                } else {
                    Held::Words(vec![value.to_string()])
                };
                self.vars.insert(name.to_string(), held);
                words = &words[1..];
                continue;
            }
            let name = base(first);
            let skipped = match name {
                "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!" | "command" | "builtin"
                | "exec" | "nohup" | "setsid" | "busybox" | "time" => 1,
                "sudo" | "doas" | "env" | "nice" | "ionice" | "stdbuf" | "timeout" | "xargs" | "unbuffer" => {
                    from_xargs |= name == "xargs";
                    let mut n = 1;
                    while let Some(word) = words.get(n) {
                        let takes = matches!(word.as_str(), "-u" | "-g" | "-n" | "-I" | "-P" | "-d" | "-s" | "-k" | "-c" | "-L" | "-E");
                        if word.starts_with('-') {
                            n += if takes { 2 } else { 1 };
                        } else if assignment(word).is_some()
                            || (name == "timeout" && word.chars().next().is_some_and(|c| c.is_ascii_digit()))
                        {
                            n += 1;
                        } else {
                            break;
                        }
                    }
                    n
                }
                _ => 0,
            };
            if skipped == 0 {
                break;
            }
            words = &words[skipped.min(words.len())..];
        }

        // What the command writes into a file, which it may run further on.
        self.remember(command, words);

        let Some(first) = words.first() else { return None };
        let name = base(first).to_string();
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
        let short = |letter: char| flags.iter().any(|f| !f.starts_with("--") && f.contains(letter));

        match name.as_str() {
            "cd" | "pushd" => {
                self.cwd = match targets.first() {
                    None => Some(self.home.clone()),
                    Some(to) if to.contains('$') || to.as_str() == "-" => None,
                    Some(to) if to.starts_with('~') => Some(normal(&to.replacen('~', &self.home, 1))),
                    Some(to) if to.starts_with('/') => Some(normal(to)),
                    Some(to) => self.cwd.as_ref().map(|cwd| normal(&format!("{cwd}/{to}"))),
                };
            }
            "for" if args.get(1).is_some_and(|a| a == "in") => {
                let listed: Vec<String> = args[2..].to_vec();
                let held = if listed.iter().any(|w| w.contains("$(")) { Held::Unknown } else { Held::Words(listed) };
                self.vars.insert(args[0].clone(), held);
            }
            "read" => {
                for target in &targets {
                    self.vars.insert((*target).clone(), Held::Unknown);
                }
            }
            "rm" => {
                let recursive = short('r') || short('R') || flags.contains(&"--recursive");
                if flags.contains(&"--no-preserve-root") {
                    return Some("asks rm to delete the root".into());
                }
                if from_xargs {
                    let filtered = pipe.iter().any(|c| filters(&c.words));
                    let everything = pipe.iter().any(|c| {
                        matches!(c.words.first().map(|w| base(w)), Some("ls" | "find")) && !filters(&c.words)
                    });
                    if !filtered && (recursive || everything) {
                        return Some("gives rm a list of files that cannot be told from the command".into());
                    }
                }
                if let Some(why) = targets.iter().find_map(|t| self.target(t, recursive)) {
                    return Some(why);
                }
            }
            // The deletions of Windows.
            "del" | "erase" | "rd" | "rmdir" | "Remove-Item" | "ri" => {
                let lower: Vec<String> = args.iter().map(|a| a.to_ascii_lowercase()).collect();
                let recursive = lower.iter().any(|a| a == "/s" || a.starts_with("-r"));
                if recursive {
                    let found = args
                        .iter()
                        .filter(|a| !a.starts_with('-') && !(a.len() == 2 && a.starts_with('/')))
                        .find_map(|t| self.target(t, true));
                    if found.is_some() {
                        return found;
                    }
                }
            }
            "find" => {
                if let Some(why) = self.find(args) {
                    return Some(why);
                }
            }
            "chmod" | "chown" | "chgrp" if short('R') || flags.contains(&"--recursive") => {
                for target in targets.iter().skip(1) {
                    let stripped = target.trim_end_matches(['*', '/']);
                    let path = match stripped {
                        "" => "/".to_string(),
                        "~" | "$HOME" => self.home.clone(),
                        other if other.starts_with('/') => normal(other),
                        _ => continue,
                    };
                    if self.guarded_outside(&path) {
                        return Some(format!("changes the owner or mode of all of \"{path}\""));
                    }
                }
            }
            "mv" if targets.last().is_some_and(|t| t.as_str() == "/dev/null") => {
                return Some("moves files into /dev/null".into());
            }
            "dd" => {
                if let Some(out) = args.iter().find_map(|a| a.strip_prefix("of=")).filter(|o| disk(o)) {
                    return Some(format!("writes over the disk \"{out}\""));
                }
            }
            "wipefs" | "shred" | "tee" | "blkdiscard" => {
                if let Some(target) = targets.iter().find(|t| disk(t)) {
                    return Some(format!("writes over the disk \"{target}\""));
                }
            }
            "mkswap" => return Some("makes a new swap area over a disk".into()),
            name if name.starts_with("mkfs") => return Some("makes a new file system, which erases the disk".into()),
            "eval" => return self.shell(&args.join(" ")),
            "source" | "." => {
                if let Some(file) = targets.first() {
                    return self.file(file, Some(Language::Shell));
                }
            }
            "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" | "ash" => {
                if let Some(n) = args.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.ends_with('c')) {
                    return args.get(n + 1).and_then(|code| self.shell(code));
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
                        return self
                            .file(&format!("{module}.py"), Some(language))
                            .or_else(|| self.file(&format!("{module}/__main__.py"), Some(language)));
                    }
                    let script = targets.iter().find(|t| !matches!(t.as_str(), "run" | "-")).map(|t| t.as_str());
                    return self.interpreted(command, pipe, script, language);
                }
                // A program of the working directory, run by its path.
                if first.contains('/') {
                    return self.file(first, None);
                }
            }
        }
        None
    }

    // What an interpreter reads: its script, or else what is fed to it.
    fn interpreted(&mut self, command: &Command, pipe: &[Command], script: Option<&str>, language: Language) -> Option<String> {
        if let Some(file) = script {
            return self.file(file, Some(language));
        }
        for body in &command.heredocs {
            if let Some(why) = self.code(body, language, None) {
                return Some(why);
            }
        }
        for (op, word) in &command.redirects {
            let found = match op.as_str() {
                "<<<" => self.code(word, language, None),
                "<" => self.file(word, Some(language)),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        let before = pipe.last().filter(|_| command.piped)?;
        match before.words.first().map(|w| base(w)) {
            Some("echo" | "printf") => self.code(&before.words[1..].join(" "), language, None),
            Some("cat") => {
                let files: Vec<String> = before.words[1..].to_vec();
                files
                    .iter()
                    .find_map(|file| self.file(file, Some(language)))
                    .or_else(|| before.heredocs.iter().find_map(|body| self.code(body, language, None)))
            }
            _ if pipe.iter().any(|c| decodes(&c.words)) => {
                Some("runs text that is only decoded as it runs, so it cannot be checked".into())
            }
            _ => None,
        }
    }

    // The files a command writes out itself, from a here-document or an echo.
    fn remember(&mut self, command: &Command, words: &[String]) {
        let name = words.first().map(|w| base(w));
        let into = command
            .redirects
            .iter()
            .find(|(op, _)| op.starts_with('>'))
            .map(|(_, word)| word.clone())
            .or_else(|| (name == Some("tee")).then(|| words.iter().skip(1).find(|w| !w.starts_with('-')).cloned()).flatten());
        let Some(into) = into else { return };
        let said = if !command.heredocs.is_empty() {
            command.heredocs.join("")
        } else if matches!(name, Some("echo" | "printf")) {
            words[1..].join(" ").replace("\\n", "\n")
        } else {
            return;
        };
        let held = self.written.entry(self.placed(&into)).or_default();
        held.push_str(&said);
        held.push('\n');
    }

    fn placed(&self, file: &str) -> String {
        let file = file.replacen('~', &self.home, usize::from(file.starts_with('~')));
        if file.starts_with('/') {
            normal(&file)
        } else {
            normal(&format!("{}/{file}", self.cwd.as_deref().unwrap_or(&self.root)))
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
            None => {
                // In the sandbox `/tmp` is the `tmp` of the working directory.
                let held = [
                    Some(PathBuf::from(&place)),
                    place.strip_prefix("/tmp/").map(|rest| self.workdir.join("tmp").join(rest)),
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
        let by_name = match Path::new(&place).extension().and_then(|e| e.to_str()) {
            Some("py") => Some(Language::Python),
            Some("js" | "mjs" | "cjs" | "ts" | "php") => Some(Language::Script),
            Some("rb") => Some(Language::Ruby),
            Some("pl") => Some(Language::Perl),
            Some("sh" | "bash" | "zsh") => Some(Language::Shell),
            _ => None,
        };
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
        let mut roots: Vec<&str> = args
            .iter()
            .map(String::as_str)
            .skip_while(|a| matches!(*a, "-H" | "-L" | "-P"))
            .take_while(|a| !a.starts_with('-') && *a != "!" && *a != "(")
            .collect();
        if roots.is_empty() {
            roots.push(".");
        }
        roots.iter().find_map(|root| {
            if root.contains('$') {
                return self.target(root, true);
            }
            let path = match *root {
                "~" => self.home.clone(),
                r if r.starts_with('~') => normal(&r.replacen('~', &self.home, 1)),
                r if r.starts_with('/') => normal(r),
                r => normal(&format!("{}/{r}", self.cwd.as_ref()?)),
            };
            // A search of the working directory for files of one kind is an ordinary tidying.
            let too_much = if filtered { self.guarded_outside(&path) && path != self.root } else { self.guarded(&path) };
            too_much.then(|| format!("deletes what a search of \"{path}\" finds"))
        })
    }

    // -------------------------------------------------------- scripts

    fn code(&mut self, text: &str, language: Language, folder: Option<&Path>) -> Option<String> {
        if self.depth >= DEEPEST {
            return None;
        }
        self.depth += 1;
        let found = if language == Language::Shell {
            // A script has its own place and names, which are not those of the command.
            let (cwd, vars) = (self.cwd.clone(), self.vars.clone());
            let found = self.shell(text);
            self.cwd = cwd;
            self.vars = vars;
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
                    let file = folder.join(format!("{}.py", module.replace('.', "/")));
                    if file.is_file() {
                        let found = self.file(&file.display().to_string(), Some(Language::Python));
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
                "system" | "popen" | "run" | "call" | "check_call" | "check_output" | "Popen" | "getoutput"
                | "getstatusoutput" | "execSync" | "exec" | "spawn" | "spawnSync" | "execFile" | "execFileSync"
                | "shell_exec" | "passthru" | "create_subprocess_shell" | "create_subprocess_exec" | "execv"
                | "execvp" | "execl" | "execlp" | "capture3" | "capture2" => {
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
        if deletes {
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

fn holds(folder: &str, path: &str) -> bool {
    folder == "/" || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

fn base(program: &str) -> &str {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let fine = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    fine.then_some((name, value))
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

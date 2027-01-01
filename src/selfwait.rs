//! A check for a wait that finds itself.
//!
//! `while pgrep -f "train"; do sleep 10; done` looks for a program by the whole of its command
//! line, and the shell that runs the loop has the word on its own command line. So the loop always
//! finds itself: a wait for the end of the program never ends, and a wait for its beginning is over
//! at once. Models write this often, and such a command then stands among the background tasks
//! until the program is closed.
//!
//! Only what surely finds itself is refused. A pattern that cannot be told from the text, a search
//! that leaves its own shell out, and a loop that is only written into a script are all let through.

use crate::shell::{self, Link, Node, Script, Step};

/// Why a command may not run, in words for the model. Nothing when it may.
pub fn refusal(command: &str) -> Option<String> {
    let pattern = found(command, 0)?;
    Some(format!(
        "The command did not run: its loop would find itself. `pgrep -f` searches whole command lines, and `{pattern}` stands on the command line of the loop's own shell too, so it is found every time, whether the program runs or not. \
         If you began the program as a background task, wait for that task with terminal_task. Otherwise find its process id first, with a command that has no loop, and wait for that: `tail --pid=ID -f /dev/null`. \
         For a program you have not started yet, use `background` true and no loop: you are told when it ends."
    ))
}

// How deep one shell may stand inside another, as in `timeout 60 bash -c '...'`.
const DEEPEST: u8 = 4;

// The pattern of a wait in this text that finds the shell which runs the text.
fn found(text: &str, depth: u8) -> Option<String> {
    if depth > DEEPEST || !(text.contains("pgrep") || text.contains("pkill")) {
        return None;
    }
    in_script(&shell::parse(text)?, text, false, depth)
}

fn in_script(script: &Script, text: &str, looped: bool, depth: u8) -> Option<String> {
    script.iter().enumerate().find_map(|(at, step)| {
        // `pgrep ... || break` decides about the loop as a condition does.
        let decides = looped && script.get(at + 1).is_some_and(|next| matches!(next.link, Link::And | Link::Or));
        decides
            .then(|| asks(script, at, text))
            .flatten()
            .or_else(|| in_step(step, text, looped, depth))
            .or_else(|| step.inner.iter().find_map(|inner| in_script(inner, text, looped, depth)))
    })
}

fn in_step(step: &Step, text: &str, looped: bool, depth: u8) -> Option<String> {
    let go = |script: &Script, looped: bool| in_script(script, text, looped, depth);
    match &step.node {
        Node::Loop { test, body } => condition(test, text).or_else(|| go(test, true)).or_else(|| go(body, true)),
        Node::For { body, .. } => go(body, true),
        Node::If { arms, other } => arms
            .iter()
            .find_map(|(test, then)| looped.then(|| condition(test, text)).flatten().or_else(|| go(test, looped)).or_else(|| go(then, looped)))
            .or_else(|| go(other, looped)),
        Node::Case { arms, .. } => arms.iter().find_map(|(_, script)| go(script, looped)),
        Node::Group(script) | Node::Subshell(script) => go(script, looped),
        Node::Function { body, .. } => go(body, looped),
        // A shell inside the command has the text it is given on a command line of its own.
        Node::Simple { words, .. } => {
            let shells = words.iter().any(|word| matches!(base(&word.text), "sh" | "bash" | "zsh" | "dash" | "ksh" | "ssh"));
            words.iter().filter(|_| shells).filter(|word| word.text.contains(char::is_whitespace)).find_map(|word| found(&word.text, depth + 1))
        }
        Node::Test(_) | Node::Arithmetic => None,
    }
}

fn condition(test: &Script, text: &str) -> Option<String> {
    (0..test.len()).find_map(|at| asks(test, at, text))
}

// The pattern, when this step of a condition asks whether a program is there and finds itself.
fn asks(script: &Script, at: usize, text: &str) -> Option<String> {
    let step = &script[at];
    if let Some(pattern) = search(script, at, text) {
        return Some(pattern);
    }
    // `[ -n "$(pgrep ...)" ]`, or a count of them held against none.
    let words: Vec<&str> = match &step.node {
        Node::Simple { words, .. } if words.first().is_some_and(|word| matches!(word.text.as_str(), "[" | "test")) => words.iter().map(|word| word.text.as_str()).collect(),
        Node::Test(words) => words.iter().map(String::as_str).collect(),
        _ => return None,
    };
    let none = words.iter().any(|word| matches!(*word, "-n" | "-z"))
        || words.windows(2).any(|two| matches!(two, ["-gt" | "-ne" | "-eq", "0"] | ["-ge" | "-lt", "1"]));
    none.then(|| step.inner.iter().find_map(|inner| (0..inner.len()).find_map(|at| search(inner, at, text)))).flatten()
}

// The pattern of a `pgrep -f`, when what it finds goes on unfiltered and its own shell is in it.
fn search(script: &Script, at: usize, text: &str) -> Option<String> {
    let Node::Simple { words, .. } = &script[at].node else { return None };
    let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).skip_while(|word| matches!(*word, "sudo" | "command")).collect();
    let (name, args) = words.split_first()?;
    let name = base(name);
    // `pkill -0` sends nothing and only asks.
    let args = match name {
        "pgrep" => args,
        "pkill" => args.strip_prefix(&["-0"])?,
        _ => return None,
    };
    let filtered = script[at + 1..].iter().take_while(|step| step.link == Link::Pipe).any(|step| match &step.node {
        Node::Simple { words, .. } => !words.first().is_some_and(|word| matches!(base(&word.text), "wc" | "head" | "tail" | "cat")),
        _ => true,
    });
    let (pattern, any_case) = whole_line_pattern(args)?;
    let own = format!("bash -c {text}");
    let finds = || regex::RegexBuilder::new(pattern).case_insensitive(any_case).dot_matches_new_line(true).build().is_ok_and(|pattern| pattern.is_match(&own));
    (!filtered && finds()).then(|| pattern.to_string())
}

// The pattern of a search over whole command lines, and whether capitals count. Nothing for a
// search by name, for one that is narrowed so its own shell may fall out, and for a pattern that
// is not known before the command runs.
fn whole_line_pattern<'a>(args: &[&'a str]) -> Option<(&'a str, bool)> {
    let (mut full, mut any_case, mut pattern) = (false, false, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--" => {
                pattern = pattern.or(args.next().copied());
                break;
            }
            "--full" => full = true,
            "--ignore-case" => any_case = true,
            "--count" | "--list-full" | "--list-name" | "--quiet" | "--newest" | "--oldest" => {}
            long if long.starts_with("--") => return None,
            short if short.len() > 1 && short.starts_with('-') => {
                for (at, letter) in short.char_indices().skip(1) {
                    match letter {
                        'f' => full = true,
                        'i' => any_case = true,
                        'a' | 'l' | 'c' | 'n' | 'o' | 'q' => {}
                        // The user, and what stands between the numbers: the value is the rest or the next word.
                        'u' | 'U' | 'd' => {
                            if at + 1 == short.len() {
                                args.next();
                            }
                            break;
                        }
                        _ => return None,
                    }
                }
            }
            word => pattern = pattern.or(Some(word)),
        }
    }
    let pattern = pattern.filter(|one| full && !one.is_empty())?;
    let letters: Vec<char> = pattern.chars().collect();
    let unknown = letters.contains(&'`') || letters.windows(2).any(|two| two[0] == '$' && (shell::name_char(two[1]) || matches!(two[1], '{' | '(' | '$' | '@' | '*' | '?')));
    (!unknown).then_some((pattern, any_case))
}

fn base(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_that_finds_itself_is_refused() {
        for command in [
            // The two that stood among the background tasks for hours.
            "cd /srv/x && while pgrep -f \"autumn train\" >/dev/null 2>&1; do sleep 15; done; tail -5 out/train.log",
            "cd /srv/x && while pgrep -f \"embed-head\" >/dev/null 2>&1; do sleep 10; done; tail -2 out/embed.log; ls -l out | grep v2",
            "until ! pgrep -f embed-head; do sleep 1; done",
            "until pgrep -f my-server; do sleep 1; done",
            "while pgrep -af 'python.*train' > /dev/null; do sleep 1; done",
            "while pgrep -fi EMBED-head; do sleep 1; done",
            "while pgrep -u me -f embed; do sleep 1; done",
            "while sudo /usr/bin/pgrep --full -- embed; do sleep 1; done",
            "while pkill -0 -f embed; do sleep 1; done",
            "while [ -n \"$(pgrep -f embed)\" ]; do sleep 1; done",
            "while [[ -n $(pgrep -f embed) ]]; do sleep 1; done",
            "while [ $(pgrep -f embed | wc -l) -gt 0 ]; do sleep 1; done",
            "while true; do pgrep -f embed > /dev/null || break; sleep 5; done",
            "while true; do if ! pgrep -f embed; then break; fi; sleep 5; done",
            "for i in $(seq 60); do pgrep -f embed || break; sleep 5; done",
            "timeout 600 bash -c 'while pgrep -f embed; do sleep 1; done'",
            "ssh box 'while pgrep -f embed; do sleep 1; done'",
            // The brackets help nothing when the word stands elsewhere in the command.
            "while pgrep -f '[e]mbed'; do sleep 1; done; tail embed.log",
        ] {
            assert!(refusal(command).is_some(), "let through: {command}");
        }
        let said = refusal("while pgrep -f \"embed-head\"; do sleep 1; done").unwrap();
        assert!(said.contains("`embed-head`") && said.contains("terminal_task") && said.contains("tail --pid"), "{said}");
    }

    #[test]
    fn a_wait_that_ends_is_let_through() {
        for command in [
            "pgrep -f embed-head",
            "pgrep -f embed-head && echo running || echo ended",
            "while pgrep embed-head; do sleep 1; done",
            "while pgrep -x embed-head; do sleep 1; done",
            "while pgrep -fx embed-head; do sleep 1; done",
            "while pgrep -fA embed-head; do sleep 1; done",
            "while pgrep -f -P 12 embed; do sleep 1; done",
            "while pgrep -f '[e]mbed-head'; do sleep 1; done",
            "while pgrep -f '^embed-head'; do sleep 1; done",
            "while pgrep -f \"$NAME\"; do sleep 1; done",
            "while pgrep -f embed | grep -v $$ | grep -q .; do sleep 1; done",
            "while [ $(pgrep -f embed | wc -l) -gt 1 ]; do sleep 1; done",
            "while ps aux | grep embed | grep -v grep; do sleep 1; done",
            "while kill -0 123; do sleep 1; done; pgrep -f embed",
            "for one in a b; do pgrep -f embed; done",
            "tail --pid=123 -f /dev/null",
            "echo 'while pgrep -f embed; do sleep 1; done'",
            "cat > wait.sh <<'END'\nwhile pgrep -f embed; do sleep 1; done\nEND\n",
        ] {
            assert_eq!(refusal(command), None, "refused: {command}");
        }
    }

    // The check says of a real loop what the loop does.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_check_agrees_with_what_the_shell_does() {
        if !std::process::Command::new("pgrep").arg("-V").output().is_ok_and(|made| made.status.success()) {
            return;
        }
        let word = format!("nobody-{}", std::process::id());
        for (command, itself) in [
            (format!("while pgrep -f {word} > /dev/null; do sleep 0.1; done"), true),
            (format!("while pgrep -f '[n]{}' > /dev/null; do sleep 0.1; done", &word[1..]), false),
            (String::from("while pgrep -x nobody-here > /dev/null; do sleep 0.1; done"), false),
        ] {
            let limit = std::time::Duration::from_secs(if itself { 1 } else { 20 });
            let made = crate::util::capture("bash", &["-c", &command], limit);
            assert_eq!((made.timed_out, refusal(&command).is_some()), (itself, itself), "{command}");
        }
    }
}

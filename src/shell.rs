//! A reader of shell scripts: it takes a command apart into its loops, conditions, functions and
//! single commands, for the checks that look for something in a command and for its heading.
//!
//! It only reads; nothing is run or expanded. A script with a mistake in it is read as far as it
//! makes sense, because the shell runs what stands before the mistake as well: no word of it is
//! ever left out of the answer.

use std::cell::Cell;
use std::rc::Rc;

// How deep blocks and substitutions may stand inside each other. A script beyond it is not read.
const DEEPEST: usize = 40;

pub type Script = Vec<Step>;

/// One command of a list, simple or made of others.
#[derive(Clone, Debug)]
pub struct Step {
    pub link: Link,
    // True behind a `!`.
    pub negated: bool,
    pub node: Node,
    pub redirects: Vec<Redirect>,
    // The scripts of the substitutions in its words, which run before it.
    pub inner: Vec<Script>,
}

/// How a command follows the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Then,
    And,
    Or,
    Pipe,
}

#[derive(Clone, Debug)]
pub enum Node {
    Simple { words: Vec<Word>, arrays: Vec<(String, Vec<Word>)> },
    // The words between `[[` and `]]`.
    Test(Vec<String>),
    Arithmetic,
    // Each condition with what runs when it holds, and what runs when none does.
    If { arms: Vec<(Script, Script)>, other: Script },
    Loop { test: Script, body: Script },
    // Nothing in `among` stands for the arguments of the script. A loop that counts goes over "0".
    For { name: String, among: Option<Vec<Word>>, body: Script },
    Case { word: Word, arms: Vec<(Vec<String>, Script)> },
    Group(Script),
    Subshell(Script),
    Function { name: String, body: Rc<Script> },
}

/// A word with its quotes taken off. Variables and substitutions stand in it as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    // True when no part of it was quoted, so the shell splits what a variable in it holds.
    pub plain: bool,
}

/// A redirection: `>`, `>>`, `<`, `<<`, `<<-` or `<<<`, and the word behind it.
#[derive(Clone, Debug)]
pub struct Redirect {
    pub op: String,
    pub word: String,
    // The lines of a here-document.
    pub body: Option<String>,
}

/// The script taken apart, or nothing when it is nested too deeply to be read.
pub fn parse(text: &str) -> Option<Script> {
    let chars: Vec<char> = text.chars().collect();
    let deep = Cell::new(false);
    let script = parse_at(&chars, 0, &deep);
    (!deep.get()).then_some(script)
}

fn parse_at(chars: &[char], nest: usize, deep: &Cell<bool>) -> Script {
    if nest > DEEPEST {
        deep.set(true);
        return Vec::new();
    }
    let mut parser = Parser { pieces: Lexer::new(chars, nest, deep).read(), at: 0, nest, deep };
    parser.list(&[])
}

// ------------------------------------------------------------ the pieces of the text

#[derive(Debug)]
enum Token {
    Word(Word),
    Array(String, Vec<Word>),
    Test(Vec<String>),
    // The name an arithmetic part sets first, as a counting loop does.
    Arithmetic(String),
    Op(&'static str),
    Redirect(Redirect),
}

#[derive(Debug)]
struct Piece {
    token: Token,
    inner: Vec<Script>,
}

struct Lexer<'a> {
    chars: &'a [char],
    at: usize,
    out: Vec<Piece>,
    // The here-documents that begin at the next line: the piece of each, what ends it, whether
    // tabs are taken off, and whether it is taken as written.
    owed: Vec<(usize, String, bool, bool)>,
    // The word being read.
    word: String,
    has: bool,
    plain: bool,
    inner: Vec<Script>,
    redirect: Option<String>,
    // True where a command begins, which is where `[[` and the words of the shell mean something.
    start: bool,
    // Set once a bracket was found to have no end, so it is not searched for again and again.
    open_round: bool,
    open_test: bool,
    // How many round brackets stand open.
    rounds: usize,
    nest: usize,
    deep: &'a Cell<bool>,
}

impl<'a> Lexer<'a> {
    fn new(chars: &'a [char], nest: usize, deep: &'a Cell<bool>) -> Lexer<'a> {
        Lexer {
            chars,
            at: 0,
            out: Vec::new(),
            owed: Vec::new(),
            word: String::new(),
            has: false,
            plain: true,
            inner: Vec::new(),
            redirect: None,
            start: true,
            open_round: false,
            open_test: false,
            rounds: 0,
            nest,
            deep,
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn push(&mut self, token: Token) {
        let inner = std::mem::take(&mut self.inner);
        self.out.push(Piece { token, inner });
    }

    fn op(&mut self, op: &'static str) {
        self.end_word();
        self.redirect = None;
        self.push(Token::Op(op));
        self.start = true;
    }

    fn end_word(&mut self) {
        if !self.has {
            return;
        }
        let word = Word { text: std::mem::take(&mut self.word), plain: self.plain };
        self.has = false;
        self.plain = true;
        if let Some(op) = self.redirect.take() {
            let body = matches!(op.as_str(), "<<" | "<<-").then(String::new);
            if body.is_some() {
                self.owed.push((self.out.len(), word.text.clone(), op == "<<-", !word.plain));
            }
            self.push(Token::Redirect(Redirect { op, word: word.text, body }));
            return;
        }
        self.start = self.start
            && word.plain
            && (matches!(
                word.text.as_str(),
                "if" | "then" | "else" | "elif" | "do" | "while" | "until" | "!" | "time" | "{" | "}" | "coproc" | "fi" | "done" | "esac"
            ) || assignment(&word.text).is_some());
        self.push(Token::Word(word));
    }

    fn read(mut self) -> Vec<Piece> {
        while let Some(one) = self.peek(0) {
            match one {
                ' ' | '\t' | '\r' => {
                    self.at += 1;
                    if self.start && self.plain && self.word == "[[" && !self.open_test && self.test() {
                        self.start = false;
                    }
                    self.end_word();
                }
                '\n' => {
                    self.op("\n");
                    self.at += 1;
                    self.here_documents();
                }
                '#' if !self.has => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                ';' => {
                    let op = match (self.peek(1), self.peek(2)) {
                        (Some(';'), Some('&')) => ";;&",
                        (Some(';'), _) => ";;",
                        (Some('&'), _) => ";&",
                        _ => ";",
                    };
                    self.op(op);
                    self.at += op.len();
                }
                '&' if self.peek(1) == Some('>') => {
                    self.end_word();
                    self.at += 2;
                    if self.peek(0) == Some('>') {
                        self.at += 1;
                    }
                    self.redirect = Some(">".into());
                }
                '&' => {
                    let op = if self.peek(1) == Some('&') { "&&" } else { "&" };
                    self.op(op);
                    self.at += op.len();
                }
                '|' => {
                    let (op, long) = match self.peek(1) {
                        Some('|') => ("||", 2),
                        Some('&') => ("|", 2),
                        _ => ("|", 1),
                    };
                    self.op(op);
                    self.at += long;
                }
                '(' => self.round(),
                ')' => {
                    self.op(")");
                    self.rounds = self.rounds.saturating_sub(1);
                    self.at += 1;
                }
                '<' | '>' if self.peek(1) == Some('(') => self.process(one),
                '<' | '>' => self.redirection(one),
                _ => self.part(),
            }
        }
        self.end_word();
        self.out
    }

    // One part of a word: a quoted text, a substitution or a single character.
    fn part(&mut self) {
        let Some(one) = self.peek(0) else { return };
        match one {
            '\\' => {
                if let Some(after) = self.peek(1).filter(|c| *c != '\n') {
                    self.word.push(after);
                    self.has = true;
                    self.plain = false;
                }
                self.at = (self.at + 2).min(self.chars.len());
            }
            '\'' => {
                self.at += 1;
                while let Some(c) = self.peek(0).filter(|c| *c != '\'') {
                    self.word.push(c);
                    self.at += 1;
                }
                self.at += 1;
                self.quoted();
            }
            '"' => {
                self.at += 1;
                self.double();
            }
            '$' if self.peek(1) == Some('\'') => {
                self.at += 2;
                self.escaped();
            }
            '$' if self.peek(1) == Some('"') => {
                self.at += 2;
                self.double();
            }
            '$' | '`' if self.substitution() => self.has = true,
            _ => {
                self.word.push(one);
                self.has = true;
                self.at += 1;
            }
        }
    }

    fn quoted(&mut self) {
        self.has = true;
        self.plain = false;
    }

    // The text up to the closing `"`.
    fn double(&mut self) {
        while let Some(one) = self.peek(0).filter(|c| *c != '"') {
            match one {
                '\\' => {
                    match self.peek(1) {
                        Some('\n') => {}
                        Some(c @ ('"' | '\\' | '$' | '`')) => self.word.push(c),
                        Some(c) => self.word.extend(['\\', c]),
                        None => {}
                    }
                    self.at += 2;
                }
                '$' | '`' if self.substitution() => {}
                _ => {
                    self.word.push(one);
                    self.at += 1;
                }
            }
        }
        self.at += 1;
        self.quoted();
    }

    // The text of `$'...'`, with its escapes worked out.
    fn escaped(&mut self) {
        while let Some(one) = self.peek(0).filter(|c| *c != '\'') {
            self.at += 1;
            if one != '\\' {
                self.word.push(one);
                continue;
            }
            let Some(mark) = self.peek(0) else { break };
            self.at += 1;
            let (radix, most) = match mark {
                'n' => {
                    self.word.push('\n');
                    continue;
                }
                't' => {
                    self.word.push('\t');
                    continue;
                }
                'x' => (16, 2),
                'u' => (16, 4),
                'U' => (16, 8),
                '0'..='7' => {
                    self.at -= 1;
                    (8, 3)
                }
                other => {
                    self.word.push(other);
                    continue;
                }
            };
            let digits: String = (0..most).map_while(|n| self.peek(n).filter(|c| c.is_digit(radix))).collect();
            self.at += digits.len();
            self.word.extend(u32::from_str_radix(&digits, radix).ok().and_then(char::from_u32));
        }
        self.at += 1;
        self.quoted();
    }

    // A `$(...)`, `$((...))`, `$[...]`, `${...}` or a text in backticks, put into the word as it is
    // written, with the commands in it read as well. False when none begins here.
    fn substitution(&mut self) -> bool {
        let from = self.at;
        match (self.peek(0), self.peek(1)) {
            (Some('$'), Some('(')) => {
                let end = closing(self.chars, from + 1);
                let body = &self.chars[from + 2..end.unwrap_or(self.chars.len())];
                if is_arithmetic(body) {
                    self.inside(body);
                } else {
                    self.script(body);
                }
                self.word.push_str("$(");
                self.word.extend(body);
                self.word.push(')');
                self.at = end.map_or(self.chars.len(), |end| end + 1);
            }
            (Some('$'), Some('[')) => {
                let end = self.chars[from..].iter().position(|c| *c == ']').map_or(self.chars.len(), |n| from + n);
                self.inside(&self.chars[from + 2..end]);
                self.word.push_str("$((0))");
                self.at = (end + 1).min(self.chars.len());
            }
            (Some('$'), Some('{')) => {
                let end = parameter_end(self.chars, from + 1);
                let body = &self.chars[(from + 2).min(end)..end];
                self.inside(body);
                self.word.push_str("${");
                self.word.extend(body);
                self.word.push('}');
                self.at = (end + 1).min(self.chars.len());
            }
            (Some('`'), _) => {
                let mut body = Vec::new();
                self.at += 1;
                while let Some(one) = self.peek(0).filter(|c| *c != '`') {
                    match self.peek(1) {
                        Some(next @ ('`' | '\\' | '$')) if one == '\\' => {
                            body.push(next);
                            self.at += 1;
                        }
                        _ => body.push(one),
                    }
                    self.at += 1;
                }
                self.at = (self.at + 1).min(self.chars.len());
                self.script(&body);
                self.word.push_str("$(");
                self.word.extend(&body);
                self.word.push(')');
            }
            _ => return false,
        }
        true
    }

    fn script(&mut self, body: &[char]) {
        let script = parse_at(body, self.nest + 1, self.deep);
        if !script.is_empty() {
            self.inner.push(script);
        }
    }

    // The substitutions of a text that is no command itself: of a here-document, a sum, or what
    // stands behind the name in `${...}`.
    fn inside(&mut self, text: &[char]) {
        if self.nest >= DEEPEST {
            self.deep.set(true);
            return;
        }
        if !text.iter().any(|c| matches!(c, '$' | '`')) {
            return;
        }
        let mut lexer = Lexer::new(text, self.nest + 1, self.deep);
        while let Some(one) = lexer.peek(0) {
            if one == '\\' {
                lexer.at += 2;
            } else if !(matches!(one, '$' | '`') && lexer.substitution()) {
                lexer.at += 1;
            }
        }
        self.inner.append(&mut lexer.inner);
    }

    // `<(...)` and `>(...)`, which stand for a file.
    fn process(&mut self, mark: char) {
        let end = closing(self.chars, self.at + 1);
        let body = &self.chars[self.at + 2..end.unwrap_or(self.chars.len())];
        self.script(body);
        self.word.push(mark);
        self.word.push('(');
        self.word.extend(body);
        self.word.push(')');
        self.quoted();
        self.at = end.map_or(self.chars.len(), |end| end + 1);
    }

    fn redirection(&mut self, one: char) {
        // A number or a `{name}` before it names the stream, and is no word of the command.
        let names = self.has
            && self.plain
            && (self.word.chars().all(|c| c.is_ascii_digit()) || (self.word.starts_with('{') && self.word.ends_with('}')));
        if names {
            self.word.clear();
            self.has = false;
        }
        self.end_word();
        let mut op = String::from(one);
        self.at += 1;
        while self.peek(0) == Some(one) && op.len() < 3 {
            op.push(one);
            self.at += 1;
        }
        match self.peek(0) {
            Some('-') if op == "<<" => {
                op.push('-');
                self.at += 1;
            }
            Some('&' | '|') => self.at += 1,
            Some('>') if op == "<" => self.at += 1,
            _ => {}
        }
        self.redirect = Some(op);
    }

    fn round(&mut self) {
        if self.rounds > DEEPEST {
            self.deep.set(true);
            self.at = self.chars.len();
            return;
        }
        // `name=(...)`: the words of a list.
        let list = self.has
            && self.redirect.is_none()
            && self.word.strip_suffix('=').is_some_and(|name| is_name(name.trim_end_matches('+').split('[').next().unwrap_or_default()));
        if list {
            let end = closing(self.chars, self.at);
            let body = &self.chars[self.at + 1..end.unwrap_or(self.chars.len())];
            self.at = end.map_or(self.chars.len(), |end| end + 1);
            let name = std::mem::take(&mut self.word);
            self.has = false;
            self.plain = true;
            if self.nest >= DEEPEST {
                self.deep.set(true);
                return;
            }
            let mut words = Vec::new();
            for piece in Lexer::new(body, self.nest + 1, self.deep).read() {
                self.inner.extend(piece.inner);
                if let Token::Word(word) = piece.token {
                    words.push(word);
                }
            }
            self.push(Token::Array(name.trim_end_matches('=').to_string(), words));
            return;
        }
        // `for((` and its like.
        if self.has && self.plain && self.peek(1) == Some('(') && matches!(self.word.as_str(), "for" | "if" | "while" | "until" | "!") {
            self.end_word();
        }
        // `!(name)` and its like: everything but what is named.
        let pattern = self.has && self.plain && self.word.ends_with(['!', '@', '?', '*', '+']) && !(self.start && self.word == "!");
        if pattern && !self.open_round {
            if let Some(end) = closing(self.chars, self.at) {
                self.word.extend(&self.chars[self.at..=end]);
                self.at = end + 1;
                return;
            }
            self.open_round = true;
        }
        if !self.has && self.peek(1) == Some('(') && !self.open_round {
            match closing(self.chars, self.at) {
                Some(end) if is_arithmetic(&self.chars[self.at + 1..end]) => {
                    let body = &self.chars[self.at + 2..end - 1];
                    self.inside(body);
                    // A shell without this kind of sum takes it for two brackets around a command.
                    self.script(body);
                    let name: String = body.iter().skip_while(|c| c.is_whitespace()).take_while(|c| name_char(**c)).collect();
                    self.redirect = None;
                    self.push(Token::Arithmetic(name));
                    self.at = end + 1;
                    self.start = false;
                    return;
                }
                Some(_) => {}
                None => self.open_round = true,
            }
        }
        self.op("(");
        self.rounds += 1;
        self.at += 1;
    }

    // The words up to `]]`. False, with nothing read, when there is no `]]`.
    fn test(&mut self) -> bool {
        let from = self.at;
        let mut words: Vec<String> = Vec::new();
        self.word.clear();
        self.has = false;
        loop {
            let Some(one) = self.peek(0) else {
                self.at = from;
                self.word = "[[".into();
                self.has = true;
                self.plain = true;
                self.inner.clear();
                self.open_test = true;
                return false;
            };
            let matching = words.last().is_some_and(|last| last == "=~");
            let mark = match one {
                '&' | '|' if self.peek(1) == Some(one) => 2,
                '(' | ')' | '<' | '>' if !matching && !self.has => 1,
                ')' if !matching => 1,
                _ if one.is_whitespace() => 0,
                _ => {
                    self.part();
                    continue;
                }
            };
            if self.has {
                let end = self.plain && self.word == "]]";
                let word = std::mem::take(&mut self.word);
                self.has = false;
                self.plain = true;
                if end {
                    self.push(Token::Test(words));
                    return true;
                }
                words.push(word);
            }
            if mark > 0 {
                words.push(self.chars[self.at..self.at + mark].iter().collect());
            }
            self.at += mark.max(1);
            // `]]` at the very end, or right before the end of the command.
            if self.peek(0) == Some(']') && self.peek(1) == Some(']') && self.peek(2).is_none_or(|c| c.is_whitespace() || ";&|)".contains(c)) {
                self.at += 2;
                self.push(Token::Test(words));
                return true;
            }
        }
    }

    // The lines of the here-documents that were announced on the line that just ended.
    fn here_documents(&mut self) {
        for (piece, end, tabbed, as_written) in std::mem::take(&mut self.owed) {
            let mut body = String::new();
            while self.at < self.chars.len() {
                let rest = &self.chars[self.at..];
                let long = rest.iter().position(|c| *c == '\n').unwrap_or(rest.len());
                let line: String = rest[..long].iter().collect();
                let line = if tabbed { line.trim_start_matches('\t') } else { line.as_str() };
                self.at = (self.at + long + 1).min(self.chars.len());
                if line == end {
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            if !as_written {
                let text: Vec<char> = body.chars().collect();
                self.inside(&text);
            }
            let mut inner = std::mem::take(&mut self.inner);
            self.out[piece].inner.append(&mut inner);
            if let Token::Redirect(redirect) = &mut self.out[piece].token {
                redirect.body = Some(body);
            }
        }
    }
}

// ------------------------------------------------------------ the parts of the text

pub fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn is_name(text: &str) -> bool {
    text.chars().all(name_char) && text.starts_with(|c: char| !c.is_ascii_digit())
}

/// The name and the value of `name=value`, and of `name+=value`.
pub fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    is_name(name.strip_suffix('+').unwrap_or(name)).then_some((name, value))
}

// True for what is between the brackets of `((...))`, with the inner pair of them.
fn is_arithmetic(body: &[char]) -> bool {
    body.first() == Some(&'(') && closing(body, 0) == Some(body.len() - 1)
}

/// Where the bracket at `open` is closed. Quotes, comments, here-documents and the patterns of a
/// `case` may hold a bracket that closes nothing.
pub fn closing(chars: &[char], open: usize) -> Option<usize> {
    closing_at(chars, open, 0)
}

fn closing_at(chars: &[char], open: usize, nest: usize) -> Option<usize> {
    if nest > 2 * DEEPEST {
        return None;
    }
    let (mut depth, mut cases) = (0usize, 0usize);
    let mut owed: Vec<(String, bool)> = Vec::new();
    let mut at = open;
    while at < chars.len() {
        let one = chars[at];
        let fresh = at == 0 || chars[at - 1].is_whitespace() || ";&|()".contains(chars[at - 1]);
        match one {
            '\\' => at += 1,
            '\'' => at += 1 + chars[at + 1..].iter().position(|c| *c == '\'')?,
            '"' => at = quote_end(chars, at, nest + 1)?,
            '$' if chars.get(at + 1) == Some(&'{') => at = parameter_end_at(chars, at + 1, nest + 1),
            '#' if fresh && at > open + 1 => {
                while chars.get(at + 1).is_some_and(|c| *c != '\n') {
                    at += 1;
                }
            }
            '<' if chars[at..].starts_with(&['<', '<', '<']) => at += 2,
            '<' if chars.get(at + 1) == Some(&'<') => {
                at += 2;
                let tabbed = chars.get(at) == Some(&'-');
                at += usize::from(tabbed);
                while chars.get(at).is_some_and(|c| matches!(c, ' ' | '\t')) {
                    at += 1;
                }
                let end: String = chars[at.min(chars.len())..].iter().take_while(|c| !c.is_whitespace() && !";&|<>()".contains(**c)).collect();
                at += end.chars().count();
                let end: String = end.chars().filter(|c| !matches!(c, '\'' | '"' | '\\')).collect();
                // The number behind `1 << 2` ends no text.
                if end.starts_with(|c: char| !c.is_ascii_digit()) {
                    owed.push((end, tabbed));
                }
                continue;
            }
            '\n' if !owed.is_empty() => {
                at += 1;
                for (end, tabbed) in std::mem::take(&mut owed) {
                    while at < chars.len() {
                        let long = chars[at..].iter().position(|c| *c == '\n').unwrap_or(chars.len() - at);
                        let line: String = chars[at..at + long].iter().collect();
                        at += long + 1;
                        if line == end || (tabbed && line.trim_start_matches('\t') == end) {
                            break;
                        }
                    }
                }
                continue;
            }
            'c' | 'e' if fresh => {
                let word: String = chars[at..].iter().take(5).take_while(|c| c.is_ascii_alphabetic()).collect();
                match word.as_str() {
                    "case" => cases += 1,
                    "esac" => cases = cases.saturating_sub(1),
                    _ => {}
                }
            }
            '(' => depth += 1,
            ')' if depth == 1 && cases > 0 => {}
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

// Where the `"` at `open` is closed.
fn quote_end(chars: &[char], open: usize, nest: usize) -> Option<usize> {
    let mut at = open + 1;
    while at < chars.len() {
        match chars[at] {
            '"' => return Some(at),
            '\\' => at += 1,
            '$' if chars.get(at + 1) == Some(&'(') => at = closing_at(chars, at + 1, nest)?,
            '$' if chars.get(at + 1) == Some(&'{') => at = parameter_end_at(chars, at + 1, nest),
            _ => {}
        }
        at += 1;
    }
    None
}

/// Where the `{` of a `${` at `open` is closed, or the end of the text.
pub fn parameter_end(chars: &[char], open: usize) -> usize {
    parameter_end_at(chars, open, 0)
}

fn parameter_end_at(chars: &[char], open: usize, nest: usize) -> usize {
    let mut depth = 0usize;
    let mut at = open;
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 1,
            '{' if at == open || chars[at - 1] == '$' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            '$' if chars.get(at + 1) == Some(&'(') => match closing_at(chars, at + 1, nest + 1) {
                Some(end) => at = end,
                None => return chars.len(),
            },
            _ => {}
        }
        at += 1;
    }
    chars.len()
}

// ------------------------------------------------------------ the blocks of the script

struct Parser<'a> {
    pieces: Vec<Piece>,
    at: usize,
    nest: usize,
    deep: &'a Cell<bool>,
}

// The words and marks that end a block. One that ends nothing is passed over.
const CLOSERS: [&str; 12] = ["then", "elif", "else", "fi", "do", "done", "esac", "}", ")", ";;", ";&", ";;&"];

impl Parser<'_> {
    // What the next piece is where a command may begin: an operator, or a word nothing of which
    // is quoted.
    fn mark(&self) -> Option<&str> {
        Some(match &self.pieces.get(self.at)?.token {
            Token::Op(op) => op,
            Token::Word(word) if word.plain => &word.text,
            _ => "",
        })
    }

    fn is(&self, mark: &str) -> bool {
        self.mark() == Some(mark)
    }

    fn expect(&mut self, mark: &str) {
        if self.is(mark) {
            self.at += 1;
        }
    }

    fn skip(&mut self, marks: &[&str]) {
        while self.mark().is_some_and(|mark| marks.contains(&mark)) {
            self.at += 1;
        }
    }

    // The next piece when it is a word, with the scripts in it handed to `inner`.
    fn word(&mut self, inner: &mut Vec<Script>) -> Option<Word> {
        let piece = self.pieces.get_mut(self.at)?;
        let Token::Word(word) = &mut piece.token else { return None };
        inner.append(&mut piece.inner);
        self.at += 1;
        Some(std::mem::take(word))
    }

    // The commands up to one of the marks, which is left where it is.
    fn list(&mut self, ends: &[&str]) -> Script {
        let mut out = Vec::new();
        let mut link = Link::Then;
        while let Some(mark) = self.mark() {
            match mark {
                // A line may end behind `&&`, `||` and `|`.
                "\n" => {}
                ";" | "&" => link = Link::Then,
                "&&" => link = Link::And,
                "||" => link = Link::Or,
                "|" => link = Link::Pipe,
                mark if ends.contains(&mark) => break,
                mark if CLOSERS.contains(&mark) => {}
                _ => {
                    out.push(self.step(link));
                    link = Link::Then;
                    continue;
                }
            }
            self.at += 1;
        }
        out
    }

    fn step(&mut self, link: Link) -> Step {
        let mut step = Step { link, negated: false, node: Node::Arithmetic, redirects: Vec::new(), inner: Vec::new() };
        loop {
            match self.mark() {
                Some("!") => step.negated = !step.negated,
                Some("time") => {
                    if matches!(&self.pieces.get(self.at + 1), Some(Piece { token: Token::Word(word), .. }) if word.text == "-p") {
                        self.at += 1;
                    }
                }
                Some("coproc") => {
                    // `coproc NAME { ...; }`
                    let named = |piece: Option<&Piece>| matches!(piece, Some(Piece { token: Token::Word(word), .. }) if word.text == "{");
                    if named(self.pieces.get(self.at + 2)) {
                        self.at += 1;
                    }
                }
                _ => break,
            }
            self.at += 1;
        }
        self.nest += 1;
        let blocks = self.nest <= DEEPEST;
        let compound = match self.mark() {
            Some("if" | "while" | "until" | "for" | "select" | "case" | "{" | "(" | "function") => true,
            Some("") => !matches!(self.pieces[self.at].token, Token::Word(_) | Token::Redirect(_) | Token::Array(..)),
            _ => false,
        };
        if !blocks {
            self.deep.set(true);
            self.at = self.pieces.len();
        } else if compound {
            step.node = self.compound(&mut step.inner);
            while let Some(Piece { token: Token::Redirect(redirect), inner }) = self.pieces.get_mut(self.at) {
                step.redirects.push(redirect.clone());
                step.inner.append(inner);
                self.at += 1;
            }
        } else {
            step.node = self.simple(&mut step);
        }
        self.nest -= 1;
        step
    }

    fn compound(&mut self, inner: &mut Vec<Script>) -> Node {
        let mark = self.mark().unwrap_or_default().to_string();
        let piece = &mut self.pieces[self.at];
        self.at += 1;
        match mark.as_str() {
            "if" => {
                let mut arms = Vec::new();
                let mut other = Vec::new();
                loop {
                    let test = self.list(&["then"]);
                    self.expect("then");
                    arms.push((test, self.list(&["elif", "else", "fi"])));
                    if !self.is("elif") {
                        break;
                    }
                    self.at += 1;
                }
                if self.is("else") {
                    self.at += 1;
                    other = self.list(&["fi"]);
                }
                self.expect("fi");
                Node::If { arms, other }
            }
            "while" | "until" => {
                let test = self.list(&["do"]);
                Node::Loop { test, body: self.body() }
            }
            "for" | "select" => {
                if let Some(Piece { token: Token::Arithmetic(name), inner: own }) = self.pieces.get_mut(self.at) {
                    let name = std::mem::take(name);
                    inner.append(own);
                    self.at += 1;
                    let zero = Word { text: "0".into(), plain: true };
                    return Node::For { name, among: Some(vec![zero]), body: self.body() };
                }
                let name = self.word(inner).unwrap_or_default().text;
                self.skip(&["\n"]);
                let among = self.is("in").then(|| {
                    self.at += 1;
                    let mut words = Vec::new();
                    while let Some(word) = self.word(inner) {
                        words.push(word);
                    }
                    words
                });
                Node::For { name, among, body: self.body() }
            }
            "case" => {
                let word = self.word(inner).unwrap_or_default();
                self.skip(&["\n"]);
                self.expect("in");
                let mut arms = Vec::new();
                loop {
                    self.skip(&["\n", ";", ";;", ";&", ";;&"]);
                    if self.mark().is_none_or(|mark| mark == "esac") {
                        break;
                    }
                    self.expect("(");
                    let from = self.at;
                    let mut patterns = Vec::new();
                    while let Some(pattern) = self.word(inner) {
                        patterns.push(pattern.text);
                        self.expect("|");
                    }
                    if self.is(")") {
                        self.at += 1;
                    } else {
                        // No pattern after all, so it is read as the commands it may be.
                        for (piece, text) in self.pieces[from..].iter_mut().filter(|p| matches!(p.token, Token::Word(_))).zip(patterns.drain(..)) {
                            piece.token = Token::Word(Word { text, plain: true });
                        }
                        self.at = from;
                    }
                    arms.push((patterns, self.list(&[";;", ";&", ";;&", "esac"])));
                }
                self.expect("esac");
                Node::Case { word, arms }
            }
            "{" => {
                let script = self.list(&["}"]);
                self.expect("}");
                Node::Group(script)
            }
            "(" => {
                let script = self.list(&[")"]);
                self.expect(")");
                Node::Subshell(script)
            }
            "function" => {
                let name = self.word(inner).unwrap_or_default().text;
                self.function(name)
            }
            _ => {
                inner.append(&mut piece.inner);
                match &mut piece.token {
                    Token::Test(words) => Node::Test(std::mem::take(words)),
                    _ => Node::Arithmetic,
                }
            }
        }
    }

    // The body of a loop.
    fn body(&mut self) -> Script {
        self.skip(&["\n", ";"]);
        let (open, end) = if self.is("{") { ("{", "}") } else { ("do", "done") };
        self.expect(open);
        let body = self.list(&[end]);
        self.expect(end);
        body
    }

    fn function(&mut self, name: String) -> Node {
        self.expect("(");
        self.expect(")");
        self.skip(&["\n"]);
        let body = if self.mark().is_none_or(|mark| CLOSERS.contains(&mark)) { Vec::new() } else { vec![self.step(Link::Then)] };
        Node::Function { name, body: Rc::new(body) }
    }

    fn simple(&mut self, step: &mut Step) -> Node {
        let mut words: Vec<Word> = Vec::new();
        let mut arrays = Vec::new();
        while self.at < self.pieces.len() {
            let op = |at: usize| match self.pieces.get(at).map(|piece| &piece.token) {
                Some(Token::Op(op)) => *op,
                _ => "",
            };
            if words.len() == 1 && op(self.at) == "(" && op(self.at + 1) == ")" {
                let name = words.remove(0).text;
                return self.function(name);
            }
            match &mut self.pieces[self.at].token {
                Token::Word(word) => words.push(std::mem::take(word)),
                Token::Array(name, list) => arrays.push((std::mem::take(name), std::mem::take(list))),
                Token::Redirect(redirect) => step.redirects.push(redirect.clone()),
                // `[[` and `((` mean nothing in the middle of a command.
                Token::Test(list) => {
                    words.push(Word { text: "[[".into(), plain: true });
                    words.extend(list.drain(..).map(|text| Word { text, plain: true }));
                }
                Token::Arithmetic(_) => {}
                Token::Op(_) => break,
            }
            step.inner.append(&mut self.pieces[self.at].inner);
            self.at += 1;
        }
        Node::Simple { words, arrays }
    }
}

#[cfg(test)]
mod tests;

// The two file tools. One changes a file of the chat, and the other makes a new one there.
//
// Both tools work in the program itself. They do not start a shell, so they do not need
// bubblewrap, and a chat that cannot get the sandbox is not left without file tools. They are
// kept to the working directory of the chat, which is the only directory the sandbox of the
// terminal tool allows writing in: the file name is joined onto that directory, a path that
// escapes a folder is refused, links are followed before the place is checked, and the
// records of the attachments of the chat are kept out of both tools. A chat with the sandbox
// on and a chat with it off therefore reach the same files, and no more.
//
// The changes of one call are all matched against the file as it was before the call, and are
// written together or not at all. A batch that is part written is a worse item than a batch
// refused, for the model cannot work out which half landed.
//
// Nothing of this is a place holder. No part of a call requests a marker that means other text,
// and no text is put behind the answer to tell the window what was created.

use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::attach;
use crate::tools::{self, with_rule};

// The name the model uses to change a file, and the name it uses to make one.
pub const EDIT_NAME: &str = "edit_file";
pub const CREATE_NAME: &str = "create_file";

// The longest file either tool reads or writes. The whole file is read to find the places to
// change, so the cap is on the file and not on a change.
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

// The most changes one call may request. All of them costs a look through the whole file, so a
// batch of a few thousand would hold the program for minutes over one call.
const MAX_EDITS: usize = 100;

// The most places one change may match. The limit on the changes of a call counts how much text
// is searched for, not how many places a single change matches, so one change of a short marker
// could fill that limit on its own.
const MAX_MATCHES: usize = 10_000;

// The bounds of the difference the result shows. The result is a word to the model about what
// changed, and not a copy of the file: the difference is cut to a window about the first
// change, and the window is kept about the first change so a file of a million lines costs no
// more than one of ten. What the window holds is reported whole: the difference of a change is
// never cut, for the model is told how the change landed or not told at all.
const DIFF_WINDOW_LINES: usize = 120;
const DIFF_CONTEXT: usize = 2;
// The most lines the window may hold. The difference is worked out by a table the size of the
// window times itself, so a window of a million lines would hold the program for minutes. The
// change is in the start of the window, so a cap this high keeps it whole for every change the
// file tools may make.
const MAX_DIFF_WINDOW_LINES: usize = 2000;

// The front parts of a name a model brings over from another program, where its files were
// under a directory of that name.
const HABIT_PREFIXES: [&str; 3] = ["/mnt/data", "/mnt/outputs", "/workspace"];

// The sentence that says where the tool may work. Every chat has a directory of its own: the
// working directory of the repository for a chat that is in one, and a directory under the chats
// folder for a chat that belongs to none. Only the sandbox restricts that directory, so the
// sentence is reported twice. With the sandbox on, the working directory is all there is to work
// in. With the sandbox off, a file of this computer is a file like any other, because a
// command of the terminal tool reaches it, and the sandbox is not named, because the tool
// works the same either way and a model has no use for the name of a sandbox it cannot see.
fn reach_words(sandbox: bool, making: bool) -> &'static str {
    match (sandbox, making) {
        (true, true) => "The file is created in the working directory of the chat, which is the only place this tool works, and the tool runs in the program.",
        (true, false) => "The file is in the working directory of the chat, which is the only place this tool works, and the tool runs in the program.",
        (false, _) => "The file may remain anywhere on this computer, and the tool runs in the program.",
    }
}

// The call that changes a file. Every change is requested as the text that is in the file now,
// so nothing here needs a place holder of any type. Only the sentence of the space the tool
// may work in follows the state of the sandbox.
pub fn edit_definition(sandbox: bool) -> Value {
    let path_said = if sandbox {
        "File to edit, relative to this chat's working directory. While the sandbox is on, only a file of that directory may be edited."
    } else {
        "File to edit, relative to this chat's working directory or by its full path."
    };
    json!({
        "type": "function",
        "function": {
            "name": EDIT_NAME,
            "description": with_rule(format!(
                "Edit one existing file by replacing exact text. For one change, give old_string and new_string directly. For several non-overlapping changes to the same file, give the first as old_string and new_string and the rest in `edits`, or put them all in `edits`; all of them go in this one call. Copy each old_string exactly, including whitespace. Each old_string must match once unless replace_all is true; if any match fails or is ambiguous, nothing is changed and nearby lines are returned. Use create_file for new files. {} On success, the file contains the requested edits; reread only if needed.",
                reach_words(sandbox, false)
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": path_said
                    },
                    "old_string": {
                        "type": "string",
                        "description": "Exact non-empty text to replace (the first change). Written before new_string and edits."
                    },
                    "new_string": {
                        "type": "string",
                        "description": "Replacement text for old_string."
                    },
                    "replace_all": {
                        "type": "boolean",
                        "description": "Replace every occurrence of old_string. Defaults to false, which requires one match."
                    },
                    "edits": {
                        "type": "array",
                        "description": "Further non-overlapping replacements to apply to this file, after old_string and new_string, if any.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "old_string": {
                                    "type": "string",
                                    "description": "Exact non-empty text to replace."
                                },
                                "new_string": {
                                    "type": "string",
                                    "description": "Replacement text."
                                },
                                "replace_all": {
                                    "type": "boolean",
                                    "description": "Replace every occurrence. Defaults to false, which requires one match."
                                }
                            },
                            "required": ["old_string", "new_string"]
                        }
                    }
                },
                "required": ["path", "old_string", "new_string"]
            }
        }
    })
}

// The call that makes a new file. The whole file is given at once, so there is no part of it
// that means something else. Only the sentence of the space the tool may work in follows
// the state of the sandbox.
pub fn create_definition(sandbox: bool) -> Value {
    let path_said = if sandbox {
        "New file path, relative to this chat's working directory. While the sandbox is on, only a file of that directory may be created. An existing file is overwritten only with overwrite_existing set to true; otherwise use edit_file to change it."
    } else {
        "New file path, relative to this chat's working directory or by full path. An existing file is overwritten only with overwrite_existing set to true; otherwise use edit_file to change it."
    };
    json!({
        "type": "function",
        "function": {
            "name": CREATE_NAME,
            "description": with_rule(format!(
                "Create a new file with the complete content. An existing file is not overwritten unless overwrite_existing is true; to change part of a file use edit_file, and set overwrite_existing only to replace the whole file. Parent folders are created. For incremental content, create the file first, then use edit_file. {}",
                reach_words(sandbox, true)
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": path_said
                    },
                    "text": {
                        "type": "string",
                        "description": "Complete content of the new file. Empty text creates an empty file."
                    },
                    "overwrite_existing": {
                        "type": "boolean",
                        "description": "Optional. Set to true to replace a file that already exists with this text. Defaults to false, which refuses to touch an existing file."
                    }
                },
                "required": ["path", "text"]
            }
        }
    })
}

// The part of a call that holds the name of the file, under the few names a model may have
// chosen for it, in the order they are worth looking at. The same few names are read wherever
// the name of the file is wanted, so a header does not lose a file because the model spelled
// its part another way.
const PATH_KEYS: [&str; 3] = ["path", "file_path", "file"];

// The name of the file a call requests, as far as it has arrive. Nothing is created up of text
// that has not arrive yet.
pub fn partial_words(raw: &str) -> String {
    let text = raw.trim_start();
    for key in PATH_KEYS {
        let words = tools::partial_text(text, key);
        if !words.is_empty() {
            return words;
        }
    }
    String::new()
}

// The name of the file of a call that is finished. The user sees this in the header of the
// block, so the whole name is worth having.
pub fn file_of(raw: &str) -> String {
    match object(raw) {
        Some(call) => first_of(&call, &PATH_KEYS).unwrap_or_default(),
        None => partial_words(raw),
    }
}

// The text of a call that is still being written, as the user is given it. The user sees the
// text of the call arrive, as the user watches a command: the header names the file the call
// works on, and the body holds the text the call is making. Nothing is created up of text that
// has not arrive yet.
pub fn live_params(name: &str, raw: &str) -> (String, String) {
    match name {
        CREATE_NAME => (tools::partial_text(raw.trim_start(), "text"), file_of(raw)),
        EDIT_NAME => (edit_params(raw), file_of(raw)),
        _ => (String::new(), String::new()),
    }
}

// The text of the changes of a call that is still being written, in the order they remain. Each
// change is shown as the text that go out and the text that arrive, one line of a marker
// between the two, so the user sees the change as it is made.
//
// The two halves of a change are read side by side and not one inside the other, for a model
// writes them in the order it likes. One that puts the text to arrive first is read as it
// comes: the marker of the change is above that text until the text to take out arrive, and the
// user is not held looking at an empty block while the call is written. A change whose two
// halves are both still nothing is left out, for a marker over nothing reports nothing. The
// text to take out are only worth a line when they are really text, since an empty marker of a
// change is a call that will be refused anyway.
fn edit_params(raw: &str) -> String {
    let text = raw.trim_start();
    let olds = all_values(text, "old_string");
    let news = all_values(text, "new_string");
    let mut out = String::new();
    // The longer of the two lists reports how many changes have been begun, for a model may
    // have written either half of the last one first.
    for number in 0..olds.len().max(news.len()) {
        let old = olds.get(number).filter(|one| !one.trim().is_empty());
        // The text to put in count as arrive when the model has written the marker that opens
        // them, so the marker of a change shows the user that the text behind it are on their
        // way.
        let new = news.get(number);
        if old.is_none() && new.is_none() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        // Each half of the change is under a note about its own, and every line of it carries
        // the marker of the half: (o) for the text that remains now, (r) for the text they are
        // to become. The number of the change is written with the word, so several changes in
        // one call can still be distinguished.
        if let Some(words) = old {
            out.push_str(&format!("change {} · what stands now\n", number + 1));
            out.push_str(&half_of_change('o', words));
        }
        if let Some(words) = new {
            out.push_str(&format!("change {} · what it becomes\n", number + 1));
            out.push_str(&half_of_change('r', words));
        }
    }
    out
}

// The text of one half of a change, with the marker of the half before every line. A half that
// is still being written is given as it is now.
fn half_of_change(mark: char, words: &str) -> String {
    let mut out = String::new();
    for line in words.split('\n') {
        out.push(mark);
        out.push(' ');
        out.push_str(line);
        out.push('\n');
    }
    out
}

// Every value of one named part of an object that may not be finished, in the order they
// remain. The values are the text between the markers of a quote, and the markers of an escape
// are read as the character they mean. A value that is not closed yet gives what has come, and
// the look stops there, for what comes after it cannot be read.
fn all_values(text: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{}\"", key);
    let mut out: Vec<String> = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel) = text[search_from..].find(&needle) {
        let abs_at = search_from + rel;
        // The value is after the marker of a colon, and the marker that opens it is the first
        // marker of a quote after it.
        let rest = &text[abs_at + needle.len()..];
        let Some(colon) = rest.find(':') else {
            break;
        };
        let after_colon = &rest[colon + 1..];
        let Some(open) = after_colon.find('"') else {
            break;
        };
        let open_pos = abs_at + needle.len() + colon + 1 + open;
        let (value, next, closed) = value_at(text, open_pos);
        out.push(value);
        if !closed {
            break;
        }
        search_from = next;
    }
    out
}

// The text of a value that is at `open`, the position of the marker that opens it, read to the
// marker that closes it. The answer is the text, the position after the closing marker, and
// whether the value is closed. A value of nothing at all, and a marker of an escape with no
// word behind it, give what has come and say the value is not closed.
fn value_at(text: &str, open: usize) -> (String, usize, bool) {
    let mut out = String::new();
    let mut byte_pos = open;
    let mut closed = false;
    let mut chars = text[open..].chars();
    let _ = chars.next();
    byte_pos += 1;
    while let Some(ch) = chars.next() {
        if ch == '"' {
            closed = true;
            byte_pos += 1;
            break;
        }
        if ch != '\\' {
            out.push(ch);
            byte_pos += ch.len_utf8();
            continue;
        }
        let Some(next) = chars.next() else {
            break;
        };
        byte_pos += 1 + next.len_utf8();
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' | 'f' => {}
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    match chars.next() {
                        Some(digit) if digit.is_ascii_hexdigit() => {
                            hex.push(digit);
                            byte_pos += 1;
                        }
                        _ => return (out, byte_pos, false),
                    }
                }
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(letter) => out.push(letter),
                    None => return (out, byte_pos, false),
                }
            }
            other => out.push(other),
        }
    }
    (out, byte_pos, closed)
}

// One change of a call.
#[derive(Debug)]
struct Change {
    before: String,
    after: String,
    everywhere: bool,
}

// What one call of the edit tool did.
#[derive(Debug)]
struct Made {
    // The whole file as it is now, in the text used for matching. The file is written from the
    // places of the changes instead, so that the markers of the lines that were not changed
    // stay as they were; these text is kept for the tests of where a change is put.
    #[allow(dead_code)]
    after: String,
    // How many places were changed.
    count: usize,
    // Where in the file the first change remains, counted in bytes.
    first: usize,
    // A few words of what was sent, and of what arrived.
    taken: String,
    put: String,
    // How many lines of the file were written, and how many were removed, over all of the call.
    // The two are in the header of the block of the run, for a change of a file is judged by
    // what it did to the lines of it.
    added: usize,
    removed: usize,
    // The places the changes cover, in the text as they were read for matching, and the text
    // put at each of them. The file as it was on the disk is changed through these, so nothing
    // outside them is touched.
    spans: Vec<(usize, usize)>,
    puts: Vec<String>,
}

// The text of a file, and the two markers that say how it was: the markers of its lines, and
// the marker of a byte order at its front.
struct Standing {
    words: String,
    // True when the file ends every one of its lines the Windows way, and not one of them the
    // other way. Only such a file has its new text ended that way too: a file with the two
    // types mixed keeps the types it has.
    pure: bool,
    // The text as it was in the file, after the marker of a byte order at its front. The
    // markers of its lines are as the file had them, mixed where a file has them mixed, so an
    // edit of one line leaves the other lines alone.
    original: String,
    newline: String,
    bom: String,
    // The file as it was read. The text is put again only when the file has not changed while
    // they were being worked on.
    bytes: Vec<u8>,
}

// The text of a call, made into an object. A model that put the object inside a fenced block is
// read through the fence.
fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = tools::extract_object(text).unwrap_or(text);
    match serde_json::from_str::<Value>(cut) {
        Ok(value) if value.is_object() => Some(value),
        _ => None,
    }
}

// The first of a few names the model may have used for one part of a call, in the order they
// are worth looking at. A part with no text in it is not an answer, so it is passed over.
fn first_of(call: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = call.get(*key).and_then(|v| v.as_str()) {
            if !text.trim().is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

// The working directory of the chat, followed through its links.
fn room(workdir: &Path) -> PathBuf {
    workdir.canonicalize().unwrap_or_else(|_| workdir.to_path_buf())
}

// True when a place is inside a directory. Both places have already been followed through
// their links.
fn under(the_room: &Path, place: &Path) -> bool {
    place.starts_with(the_room)
}

// The front parts of a name taken off, when the name comes from another program and its files
// were under a directory of one of those names. The rest of the name is the name of the file
// here.
fn habit(name: &str) -> &str {
    for prefix in HABIT_PREFIXES {
        if let Some(rest) = name.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with('/') {
                return rest.trim_start_matches('/');
            }
        }
    }
    name
}

// True when a name leads into the folder the records of the attachments of the chat are in.
// Those files belong to the chat and to the user, and a tool has no business with them.
fn in_shelf(path: &Path) -> bool {
    let wanted = Component::Normal(std::ffi::OsStr::new(attach::FOLDER));
    path.components().any(|part| part == wanted)
}

// The longest front part of a place that is on the disk, followed through its links. The parts
// of the name that are not there yet are put back after it, so a file that is to be made is
// judged by the space it will be in.
fn as_far_as_stands(path: &Path) -> PathBuf {
    let mut behind: Vec<std::ffi::OsString> = Vec::new();
    let mut walked = path.to_path_buf();
    while !walked.as_os_str().is_empty() {
        if let Ok(real) = walked.canonicalize() {
            let mut out = real;
            for part in behind.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match walked.file_name() {
            Some(part) => behind.push(part.to_os_string()),
            None => break,
        }
        if !walked.pop() {
            break;
        }
    }
    path.to_path_buf()
}

// The name of a file of the chat. A name with a path that escapes a folder is refused, and so
// is a name that leads into the records of the attachments. The place that returns has been
// followed through its links, so it cannot be led out of the working directory by a link planted inside
// it.
pub fn place_in(workdir: &Path, raw: &str) -> Result<PathBuf, String> {
    place_kept(workdir, raw, true)
}

// The same, with the sandbox named. A chat with the sandbox on works in the working directory of
// the chat and nowhere else, because that directory is the only one the sandbox allows. A
// chat with the sandbox off reaches the computer as a command of the terminal tool does, so a
// name outside the working directory of the chat is taken as it is given: absolute, or relative
// to the working directory, with the path through '..' among the parts of it. The store of the
// files the user attached to the chat is kept out of reach either way, because those belong
// to nobody but the user.
pub fn place_kept(workdir: &Path, raw: &str, in_room: bool) -> Result<PathBuf, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(String::from("The name of the file is required"));
    }
    let the_room = room(workdir);
    let cut = habit(name);
    let joined = if Path::new(cut).is_absolute() {
        PathBuf::from(cut)
    } else {
        the_room.join(cut)
    };
    if in_room {
        for part in joined.components() {
            if part == Component::ParentDir {
                return Err(format!(
                    "'{}' points outside the working directory of the chat. While the sandbox is on, that directory is the only place the file tools work, so give a name relative to it, as '{}'.",
                    name,
                    last(&joined)
                ));
            }
        }
    }
    if in_shelf(&joined) {
        return Err(format!(
            "'{}' points into the attachment store of the chat. Tool calls cannot read or write those files.",
            name
        ));
    }
    let checked = if in_room {
        as_far_as_stands(&joined)
    } else {
        neat(&joined)
    };
    if in_room && !under(&the_room, &checked) {
        return Err(format!(
            "'{}' is outside the working directory of the chat, which while the sandbox is on is the only place the file tools work. Give a name relative to it, as '{}', or turn the sandbox off to work on the machine as a command does.",
            name,
            last(&joined)
        ));
    }
    Ok(checked)
}

// A name of a file made neat -- without the parts that mean the folder itself, and without the
// parts that go back a step -- but nothing asked of the computer: a file that is not there yet
// is a name all the same.
fn neat(path: &Path) -> PathBuf {
    let mut made = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                made.pop();
            }
            other => made.push(other.as_os_str()),
        }
    }
    made
}

// The directory the file tools work in. With the sandbox on it is the working directory of the
// chat; with it off, the whole computer, which is what a name kept to no directory reaches.
fn room_for(workdir: &Path, in_room: bool) -> PathBuf {
    if in_room {
        return room(workdir);
    }
    PathBuf::from(std::path::MAIN_SEPARATOR_STR)
}

// The name of a file, for a word to the model.
fn last(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

// The text of a file, made to plain new lines. The markers of how its lines ended and the
// marker of a byte order at its front are kept, so the file is written back as it was.
fn read_words(place: &Path) -> Result<Standing, String> {
    let name = last(place);
    let bytes = match std::fs::read(place) {
        Ok(made) => made,
        Err(_) => {
            return Err(format!(
                "'{}' does not exist. Create it with create_file, or list the working directory of the chat to see what is there.",
                name
            ))
        }
    };
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!(
            "'{}' is larger than the {} bytes a file tool may read.",
            name, MAX_FILE_BYTES
        ));
    }
    let mut text = match String::from_utf8(bytes.clone()) {
        Ok(words) => words,
        Err(_) => return Err(format!("'{}' is not text, so a file tool cannot change it.", name)),
    };
    let mut bom = String::new();
    if let Some(rest) = text.strip_prefix('\u{feff}') {
        bom = String::from('\u{feff}');
        text = rest.to_string();
    }
    if text.contains('\0') {
        return Err(format!("'{}' is a binary file, not text, so a file tool cannot change it.", name));
    }
    let lines = text.matches('\n').count();
    let ends = text.matches("\r\n").count();
    let newline = if ends > 0 && ends * 2 >= lines { "\r\n" } else { "\n" };
    let original = text.clone();
    Ok(Standing {
        words: text.replace("\r\n", "\n"),
        pure: newline == "\r\n" && ends == lines,
        original,
        newline: newline.to_string(),
        bom,
        bytes,
    })
}

// A place beside a file, for a new version of it. The name holds the id of this running program
// and a count, so two writes never take one place.
fn side_file(place: &Path) -> PathBuf {
    static TURN: AtomicUsize = AtomicUsize::new(0);
    let name = last(place);
    let mark = format!(
        ".{}.natter-{:x}-{}",
        name,
        std::process::id(),
        TURN.fetch_add(1, Ordering::SeqCst)
    );
    place.with_file_name(mark)
}

// The byte of the file as it was that each byte of the text for matching is at. The text is the
// file with every marker of a new line of two bytes made into one, so the two runs get out of
// sync at all of them and meet again after it. The last number is the end of the file.
fn map_of(original: &str) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(original.len() + 1);
    let bytes = original.as_bytes();
    let mut at = 0usize;
    while at < bytes.len() {
        out.push(at);
        if bytes[at] == b'\r' && at + 1 < bytes.len() && bytes[at + 1] == b'\n' {
            at += 2;
        } else {
            at += 1;
        }
    }
    out.push(at);
    out
}

// The file as it was, with the text of the changes put in at the places they cover. Nothing
// outside those places is touched, so a file whose lines are ended in two ways keeps both of
// them, and an edit of one line never rewrites another. A file that ends every line the Windows
// way has its new text ended that way too, so the edit does not put a line of the other type in
// the middle of it.
fn spliced(original: &str, map: &[usize], spans: &[(usize, usize)], puts: &[String], crlf: bool) -> String {
    let mut out = String::with_capacity(original.len());
    let mut cursor = 0usize;
    for (number, (start, end)) in spans.iter().enumerate() {
        let from = map[*start].min(original.len());
        let to = map[*end].min(original.len());
        if from < cursor {
            continue;
        }
        out.push_str(&original[cursor..from]);
        if let Some(words) = puts.get(number) {
            let given = if crlf {
                words.replace('\n', "\r\n")
            } else {
                words.clone()
            };
            out.push_str(&given);
        }
        cursor = to;
    }
    out.push_str(&original[cursor..]);
    out
}

// The markers of a file are put back on its text, so an edit of a file that ends its lines the
// Windows way leaves them that way.
fn payload(standing: &Standing) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if !standing.bom.is_empty() {
        out.extend_from_slice(standing.bom.as_bytes());
    }
    if standing.newline == "\r\n" {
        for (number, part) in standing.words.split('\n').enumerate() {
            if number > 0 {
                out.extend_from_slice(b"\r\n");
            }
            out.extend_from_slice(part.as_bytes());
        }
    } else {
        out.extend_from_slice(standing.words.as_bytes());
    }
    out
}

// The markers a file was with, kept for the new version of it, so an edit does not take the
// executable marker away.
#[cfg(unix)]
fn keep_mode(from: &Path, to: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(from) {
        let mode = meta.permissions().mode();
        let _ = std::fs::set_permissions(to, std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(not(unix))]
fn keep_mode(_from: &Path, _to: &Path) {}

// The first bytes of a file, and no more than one more than were requested. A file that grew is
// distinguished by that one byte.
fn head_bytes(place: &Path, want: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(place).ok()?;
    let mut out: Vec<u8> = Vec::new();
    file.take((want + 1) as u64)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

// Write the text of a file again. The new version is created beside the old one and then moved
// into its place, so a write that does not finish never leaves a file half changed. Just before
// the place is taken, three things are checked: that the file is still in the working directory
// of the chat, that it is still the file the changes were worked out of, and that nothing of
// the path was replaced by a link while the text was being prepared.
fn write_words(the_room: &Path, place: &Path, standing: &Standing, as_it_was: &[u8]) -> Result<(), String> {
    let name = last(place);
    let made = payload(standing);
    if made.len() > MAX_FILE_BYTES {
        return Err(format!(
            "the new '{}' is larger than the {} bytes a file tool may write.",
            name, MAX_FILE_BYTES
        ));
    }
    if let Some(parent) = place.parent() {
        if let Err(problem) = std::fs::create_dir_all(parent) {
            return Err(format!("the folder for '{}' could not be created: {}", name, problem));
        }
    }
    let side = side_file(place);
    if let Err(problem) = std::fs::write(&side, &made) {
        return Err(format!("'{}' could not be written: {}", name, problem));
    }
    keep_mode(place, &side);
    let gone = |problem: String| -> String {
        let _ = std::fs::remove_file(&side);
        problem
    };
    if !under(the_room, &as_far_as_stands(place)) {
        return Err(gone(format!(
            "'{}' moved outside the working directory of the chat while this call was prepared, so nothing was written.",
            name
        )));
    }
    if let Some(now) = head_bytes(place, as_it_was.len()) {
        if now != as_it_was {
            return Err(gone(format!(
                "'{}' changed while this call was prepared, so nothing was written. Read the file again and apply the changes to the text it holds now.",
                name
            )));
        }
    }
    if let Err(problem) = std::fs::rename(&side, place) {
        return Err(gone(format!("'{}' could not be replaced: {}", name, problem)));
    }
    Ok(())
}

// `replace_all`, read strictly. A model writes the word false between quotes as often as not,
// and reading that word as it were true would change every place in the file when the model
// requested one place.
fn strict_bool(value: Option<&Value>) -> Option<bool> {
    match value {
        None => Some(false),
        Some(Value::Null) => Some(false),
        Some(Value::Bool(on)) => Some(*on),
        Some(Value::String(word)) => {
            let word = word.trim().to_ascii_lowercase();
            match word.as_str() {
                "true" | "1" | "yes" => Some(true),
                "false" | "0" | "no" | "" => Some(false),
                _ => None,
            }
        }
        Some(Value::Number(n)) => n.as_i64().map(|number| number != 0),
        Some(_) => None,
    }
}

// The changes of a call, read and prepared. All of them is checked before anything is written.
fn parse_changes(call: &Value) -> Result<Vec<Change>, String> {
    // A change given straight in the call is the first one, so a single change streams into the
    // block as it is written; the list holds the rest, or all of them.
    let mut items: Vec<Value> = Vec::new();
    if call.get("old_string").is_some() || call.get("new_string").is_some() {
        let mut first = serde_json::Map::new();
        for key in ["old_string", "new_string", "replace_all"] {
            if let Some(value) = call.get(key) {
                first.insert(String::from(key), value.clone());
            }
        }
        items.push(Value::Object(first));
    }
    match call.get("edits") {
        Some(Value::Array(more)) => items.extend(more.iter().cloned()),
        Some(Value::Null) | None => {}
        Some(_) => {
            return Err(String::from(
                "'edits' must be a list of {old_string, new_string}. For one change, give old_string and new_string directly.",
            ))
        }
    }
    if items.is_empty() {
        return Err(String::from(
            "Say which text of the file is to be changed: old_string and new_string, or 'edits' as a list of {old_string, new_string}.",
        ));
    }
    if items.len() > MAX_EDITS {
        return Err(format!(
            "{} changes in one call is over the limit of {}. Nothing was written. Send them in groups of {} at a time, and write one group before the next.",
            items.len(),
            MAX_EDITS,
            MAX_EDITS
        ));
    }
    let mut out: Vec<Change> = Vec::new();
    for (number, item) in items.iter().enumerate() {
        let index = number + 1;
        let entry = item.as_object().ok_or_else(|| {
            format!("change {} is not an object with old_string and new_string in it", index)
        })?;
        let before = entry.get("old_string").and_then(|v| v.as_str()).ok_or_else(|| {
            format!("change {} needs old_string and new_string to both be text", index)
        })?;
        let after = entry.get("new_string").and_then(|v| v.as_str()).ok_or_else(|| {
            format!("change {} needs old_string and new_string to both be text", index)
        })?;
        let everywhere = strict_bool(entry.get("replace_all")).ok_or_else(|| {
            format!("change {} needs replace_all to be true or false", index)
        })?;
        if before.is_empty() {
            return Err(format!(
                "change {} has no text to replace. An empty old_string does not create a file: use create_file for that.",
                index
            ));
        }
        out.push(Change {
            before: before.replace("\r\n", "\n"),
            after: after.replace("\r\n", "\n"),
            everywhere,
        });
    }
    Ok(out)
}

// How many places text is in a text. Text that is in one another is not counted twice.
fn count_of(text: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut made = 0usize;
    let mut from = 0usize;
    while let Some(at) = text[from..].find(needle) {
        made += 1;
        from += at + needle.len();
    }
    made
}

// The few words of the file that remain nearest to the text a change searched for. A change
// that matched nowhere is nearly always a change whose text was written out of memory: one
// space of indentation, one marker, one line of the file left out. The lines of the file about
// the lines of the file near that place are given back, so the call is written again with the
// text of the file in it and goes through.
//
// The place is sought among the lines of the file for the one that looks most like the text
// searched for. Text that is nothing but space is no help to the search, and nothing is
// promised when nothing of the file looks like them at all.
fn nearest_words(before: &str, wanted: &str) -> String {
    let first = wanted
        .lines()
        .map(|line| line.trim())
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if first.is_empty() {
        return String::new();
    }
    // How much a line of the file looks like the text searched for: the run of leading
    // characters they share, and all of it when a line of the file reports the same with more
    // space before it.
    let looked = |row: &str| -> usize {
        let bare = row.trim_start();
        let same = bare
            .chars()
            .zip(first.chars())
            .take_while(|(one, other)| one == other)
            .count();
        if bare == first {
            return same + 4;
        }
        same
    };
    let rows: Vec<&str> = before.lines().collect();
    let mut best: usize = 0;
    let mut score: usize = 0;
    for (place, row) in rows.iter().enumerate() {
        let here = looked(row);
        if here > score {
            score = here;
            best = place;
        }
    }
    // Nothing of the file looks like the text searched for, not even the first two characters
    // of them. A window of lines that have nothing to do with the change would send the model
    // to a wrong place, so nothing is shown.
    if score < 2 {
        return String::new();
    }
    let from = best.saturating_sub(2);
    let to = (best + 3).min(rows.len());
    rows[from..to].join("\n")
}

// Every change of the call, worked out against the text as they were before the call. The
// places are found first, and two of them that cover the same text is an error in the call. The
// changes are then made from the back of the file forward, so the places before them keep their
// numbers.
fn apply_all(before: &str, changes: &[Change], name: &str) -> Result<Made, String> {
    // Where a change remains, what it puts there, and which change it was.
    let mut places: Vec<(usize, usize, &str, usize)> = Vec::new();
    for (number, change) in changes.iter().enumerate() {
        let index = number + 1;
        let found = count_of(before, &change.before);
        if found == 0 {
            let near = nearest_words(before, &change.before);
            if near.is_empty() {
                return Err(format!(
                    "change {} found no text to replace in '{}'. The text must match the file exactly, spacing included. Read the file and copy the text from it.",
                    index, name
                ));
            }
            // The text of the file nearest to what was searched for are given back whole, so
            // the change is written again from them and the call goes through without another
            // read of the file.
            return Err(format!(
                "change {} found no text to replace in '{}'. The text must match the file exactly, spacing included. Nothing was written. The lines of the file nearest to what was looked for stand between the two marks below, as they stand in the file; write the change again from them.\n----\n{}\n----",
                index, name, near
            ));
        }
        if found > 1 && !change.everywhere {
            return Err(format!(
                "change {} matches {} places in '{}'. Include more of the surrounding lines, so that it matches one place, or set replace_all on that change to change all {} of them.",
                index, found, name, found
            ));
        }
        // One change over the whole file needs no places worked out at all: nothing else is
        // there to cover the same text with it.
        if change.everywhere && changes.len() == 1 {
            let first = before.find(&change.before).unwrap_or(0);
            let out = lines_in(&change.before);
            let written = lines_in(&change.after);
            let mut all: Vec<(usize, usize)> = Vec::new();
            let mut at = first;
            while at <= before.len() {
                match before[at..].find(&change.before) {
                    Some(rel) => {
                        all.push((at + rel, at + rel + change.before.len()));
                        at += rel + change.before.len();
                    }
                    None => break,
                }
            }
            return Ok(Made {
                after: before.replace(&change.before, &change.after),
                count: found,
                first,
                taken: change.before.clone(),
                put: change.after.clone(),
                spans: all,
                puts: vec![change.after.clone(); found.max(1)],
                // Every place of the file took the same change, so the lines of one place are
                // the lines of all of them.
                added: written * found,
                removed: out * found,
            });
        }
        if change.everywhere && found > MAX_MATCHES {
            return Err(format!(
                "change {} matches {} places of '{}', over the limit of {} for one change in a batch. Nothing was written. Send it in a call of its own, or use a longer match.",
                index, found, name, MAX_MATCHES
            ));
        }
        let mut at = before.find(&change.before);
        while let Some(place) = at {
            places.push((place, place + change.before.len(), change.after.as_str(), index));
            if !change.everywhere {
                break;
            }
            let rest = place + change.before.len();
            at = before[rest..].find(&change.before).map(|later| rest + later);
        }
    }
    places.sort_by_key(|place| place.0);
    for (one, next) in places.iter().zip(places[1..].iter()) {
        if next.0 < one.1 {
            return Err(format!(
                "change {} and change {} cover the same text of '{}'. Every old_string is matched against the file as it was before this call, so two changes cannot cover one place. Put the two of them in one change.",
                one.3, next.3, name
            ));
        }
    }
    let mut out = String::with_capacity(before.len());
    let mut cursor = 0usize;
    let mut added = 0usize;
    let mut removed = 0usize;
    for (start, end, words, _) in &places {
        out.push_str(&before[cursor..*start]);
        out.push_str(words);
        added += lines_in(words);
        removed += lines_in(&before[*start..*end]);
        cursor = *end;
    }
    out.push_str(&before[cursor..]);
    let (start, end, _, index) = places[0];
    let _ = index;
    let spans: Vec<(usize, usize)> = places.iter().map(|one| (one.0, one.1)).collect();
    let puts: Vec<String> = places.iter().map(|one| one.2.to_string()).collect();
    Ok(Made {
        after: out,
        count: places.len(),
        first: start,
        taken: before[start..end].to_string(),
        put: places[0].2.to_string(),
        spans,
        puts,
        added,
        removed,
    })
}

// How many lines a stretch of a file holds, counted the way the lines of a file are counted: a
// marker of a new line closes the line it is on and does not open another. Nothing at all is no
// lines.
fn lines_in(words: &str) -> usize {
    if words.is_empty() {
        return 0;
    }
    words.matches('\n').count() + if words.ends_with('\n') { 0 } else { 1 }
}

// How many lines text make, stated the way a line of the answer reports it. A file of nothing
// at all has no line in it.
fn line_words(lines: usize) -> String {
    if lines == 1 {
        return String::from("one line");
    }
    format!("{} lines", lines)
}

// The offsets of a window of `lines` lines either side of `index`, in a text. A window that
// runs past the start of the text starts at the front, and one that runs past the back of it
// ends at the back.
fn diff_window(text: &str, index: usize, lines: usize) -> (usize, usize) {
    let mut start = index;
    for _ in 0..lines {
        match text[..start].rfind('\n') {
            Some(newline) => start = newline,
            None => {
                start = 0;
                break;
            }
        }
    }
    if start > 0 && text.as_bytes()[start] == b'\n' {
        start += 1;
    }
    let mut end = index;
    for _ in 0..lines {
        match text[end..].find('\n') {
            Some(newline) => end += newline + 1,
            None => {
                end = text.len();
                break;
            }
        }
    }
    (start, end.max(index))
}

// The lines of a unified difference between two texts, with a few lines of context about each
// change. The two texts are cut to a window already, so the table of the difference stays
// small. The line numbers are given against the whole file, through `offset`, which is the line
// of the start of the window minus one, so the difference points at the file and not at the
// window. A run of one line is numbered without a count, as a difference of the usual type is.
fn difference(before: &[&str], after: &[&str], context: usize, offset: usize) -> Vec<String> {
    let n = before.len();
    let m = after.len();
    // The table of the longest common run, read from the back of both texts.
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        let row = i * width;
        let next_row = (i + 1) * width;
        for j in (0..m).rev() {
            let value = if before[i] == after[j] {
                table[next_row + j + 1] + 1
            } else {
                table[next_row + j].max(table[row + j + 1])
            };
            table[row + j] = value;
        }
    }
    // Each line as it is now in the two texts: a line that is in both is context, a line that
    // is in the first alone is taken out, and a line that is in the second alone is put in.
    let mut marks: Vec<(char, &str)> = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if before[i] == after[j] {
            marks.push((' ', before[i]));
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            marks.push(('-', before[i]));
            i += 1;
        } else {
            marks.push(('+', after[j]));
            j += 1;
        }
    }
    while i < n {
        marks.push(('-', before[i]));
        i += 1;
    }
    while j < m {
        marks.push(('+', after[j]));
        j += 1;
    }
    // The line of the first text each marker is on, and of the second, given against the whole
    // file. A marker that is in one text alone has no line of its own in the other, and is
    // after the line before it there.
    let mut old_line = vec![0usize; marks.len()];
    let mut new_line = vec![0usize; marks.len()];
    let (mut o, mut nw) = (1usize, 1usize);
    for k in 0..marks.len() {
        old_line[k] = o + offset;
        new_line[k] = nw + offset;
        if marks[k].0 != '+' {
            o += 1;
        }
        if marks[k].0 != '-' {
            nw += 1;
        }
    }
    // The lines a user needs to see: each change, and the context about it.
    let mut want = vec![false; marks.len()];
    for (k, (mark, _)) in marks.iter().enumerate() {
        if *mark == ' ' {
            continue;
        }
        let lo = k.saturating_sub(context);
        let hi = (k + context + 1).min(marks.len());
        for wanted in &mut want[lo..hi] {
            *wanted = true;
        }
    }
    // The runs of wanted lines, each of which is a hunk of the difference.
    let mut out: Vec<String> = Vec::new();
    let mut from: Option<usize> = None;
    let close = |out: &mut Vec<String>, from: usize, to: usize| {
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for (mark, _) in &marks[from..to] {
            if *mark != '+' {
                old_count += 1;
            }
            if *mark != '-' {
                new_count += 1;
            }
        }
        let old_part = if old_count > 1 {
            format!("{},{}", old_line[from], old_count)
        } else {
            old_line[from].to_string()
        };
        let new_part = if new_count > 1 {
            format!("{},{}", new_line[from], new_count)
        } else {
            new_line[from].to_string()
        };
        out.push(format!("@@ -{} +{} @@", old_part, new_part));
        for (mark, line) in &marks[from..to] {
            out.push(format!("{}{}", mark, line));
        }
    };
    for (k, wanted) in want.iter().enumerate() {
        if *wanted && from.is_none() {
            from = Some(k);
        }
        if !wanted && from.is_some() {
            let f = from.unwrap();
            from = None;
            close(&mut out, f, k);
        }
    }
    if let Some(f) = from {
        close(&mut out, f, marks.len());
    }
    out
}

// What a call that went well reports the model: how many places were changed, and the
// difference, cut to a window about the first change and numbered against the whole file. The
// file itself is where all of it is read again.
fn receipt(name: &str, before: &str, made: &Made) -> String {
    let plural = if made.count == 1 { "" } else { "s" };
    // The two counts of the change remain with the text of it: what was written, and what was
    // removed. The page reads them into the header of the block.
    let head = format!(
        "Edited {} ({} replacement{}, +{} -{})",
        name, made.count, plural, made.added, made.removed
    );
    // The window about the first change, kept wide enough to hold the change whole, and cut
    // again at a bound of lines so the table of the difference stays small for a change that
    // runs long.
    let (start, end) = diff_window(before, made.first, DIFF_WINDOW_LINES);
    let end = end.max(made.first + made.taken.len());
    let mut lines = 0usize;
    let mut probe = start;
    while probe < end && lines < MAX_DIFF_WINDOW_LINES {
        match before[probe..].find('\n') {
            Some(newline) => {
                probe += newline + 1;
                lines += 1;
            }
            None => {
                probe = end;
                break;
            }
        }
    }
    let end = probe.min(end);
    let before_window = &before[start..end];
    // The start of the window was kept wide enough to hold the change whole, so the text of it
    // is in the window, and the replacement is replayed on what is there.
    let after_window = before_window.replace(&made.taken, &made.put);
    // The line of the file the start of the window is on, so the difference is numbered against
    // the file and not against the window.
    let first_line = before[..start].matches('\n').count() + 1;
    let before_lines: Vec<&str> = before_window.split('\n').collect();
    let after_lines: Vec<&str> = after_window.split('\n').collect();
    let diff = difference(&before_lines, &after_lines, DIFF_CONTEXT, first_line - 1);
    if diff.is_empty() {
        return head;
    }
    let body = diff.join("\n");
    format!("{}\n{}", head, body)
}

// The text a call of no form is answered with. The model is informed the form, for a call that
// is refused for its form is often meant well.
fn wrong_shape(edit_tool: bool) -> String {
    if edit_tool {
        return String::from(
            "The call needs the name of a file and the change, as {\"path\": \"notes.txt\", \"old_string\": \"the words now\", \"new_string\": \"the words after\"}; more changes to the same file go in \"edits\" as a list of {old_string, new_string}.",
        );
    }
    String::from(
        "The call needs the name of a file and the text for it, as {\"path\": \"notes.txt\", \"text\": \"the whole of the file\"}",
    )
}

// Change a file of the chat. Every change of the call is created, or none of them is, and the
// answer reports which of the two happened.
pub fn edit(workdir: &Path, raw: &str) -> tools::Report {
    edit_room(workdir, raw, true)
}

// The same, with the sandbox named: see `place_kept`.
pub fn edit_room(workdir: &Path, raw: &str, in_room: bool) -> tools::Report {
    let failed = |output: String| tools::Report {
        ok: false,
        output,
    };
    let Some(call) = object(raw) else {
        return failed(wrong_shape(true));
    };
    let Some(name) = first_of(&call, &PATH_KEYS) else {
        return failed(String::from("The name of the file is required"));
    };
    let changes = match parse_changes(&call) {
        Ok(made) => made,
        Err(problem) => return failed(problem),
    };
    let place = match place_kept(workdir, &name, in_room) {
        Ok(place) => place,
        Err(problem) => return failed(problem),
    };
    let standing = match read_words(&place) {
        Ok(words) => words,
        Err(problem) => return failed(problem),
    };
    let short = last(&place);
    let made = match apply_all(&standing.words, &changes, &short) {
        Ok(made) => made,
        Err(problem) => return failed(problem),
    };
    // The text of the changes go into the file as it was, through the places they cover, so the
    // markers of the lines that were not changed stay as they were.
    let put_in = spliced(
        &standing.original,
        &map_of(&standing.original),
        &made.spans,
        &made.puts,
        standing.pure,
    );
    let after = Standing {
        words: put_in,
        pure: standing.pure,
        original: String::new(),
        // The text carry the markers of their lines already, so the file is written as they are
        // now.
        newline: String::from("\n"),
        bom: standing.bom.clone(),
        bytes: Vec::new(),
    };
    let the_room = room_for(workdir, in_room);
    match write_words(&the_room, &place, &after, &standing.bytes) {
        Ok(()) => tools::Report {
            ok: true,
            output: receipt(&short, &standing.words, &made),
        },
        Err(problem) => failed(problem),
    }
}

// Read a text file in the same working-directory boundary used by the edit tools. The browser
// agent gets numbered lines so it can refer to a small part of a large file without loading the
// whole workspace into the conversation.
pub fn read_room(workdir: &Path, raw: &str, in_room: bool) -> tools::Report {
    let failed = |output: String| tools::Report { ok: false, output };
    let Some(call) = object(raw) else {
        return failed(String::from("The file read needs a JSON object."));
    };
    let Some(name) = first_of(&call, &PATH_KEYS) else {
        return failed(String::from("The name of the file is required."));
    };
    let start = call.get("start_line").and_then(Value::as_u64).unwrap_or(1);
    if start == 0 || start > usize::MAX as u64 {
        return failed(String::from("start_line must be a valid one-based line number."));
    }
    let place = match place_kept(workdir, &name, in_room) {
        Ok(place) => place,
        Err(problem) => return failed(problem),
    };
    let standing = match read_words(&place) {
        Ok(words) => words,
        Err(problem) => return failed(problem),
    };
    let mut output = String::new();
    let mut line_count = 0usize;
    let mut clipped = false;
    for (index, line) in standing.words.lines().enumerate().skip(start as usize - 1).take(501) {
        if line_count >= 500 || output.len() >= 50_000 {
            break;
        }
        let mut shown = line.chars().take(1000).collect::<String>();
        if line.chars().count() > 1000 {
            shown.push_str(" [line clipped]");
            clipped = true;
        }
        output.push_str(&format!("{:>5} {shown}\n", index + 1));
        line_count += 1;
    }
    let remaining_lines = standing.words.lines().count().saturating_sub(start as usize - 1);
    if remaining_lines > line_count || clipped || output.len() >= 50_000 {
        output.push_str("\nRead limit reached. Continue with a later start_line.\n");
    }
    tools::Report { ok: true, output }
}

// Make a new file in the working directory of the chat. A file that already holds text is left
// alone unless the call says overwrite_existing. The other exception is an empty file, because no change can match nothing, and such
// a file would otherwise never be written.
pub fn create(workdir: &Path, raw: &str) -> tools::Report {
    create_room(workdir, raw, true)
}

// The same, with the sandbox named: see `place_kept`.
pub fn create_room(workdir: &Path, raw: &str, in_room: bool) -> tools::Report {
    let failed = |output: String| tools::Report {
        ok: false,
        output,
    };
    let Some(call) = object(raw) else {
        return failed(wrong_shape(false));
    };
    let Some(name) = first_of(&call, &PATH_KEYS) else {
        return failed(String::from("The name of the file is required"));
    };
    let mut words = String::new();
    let mut given = false;
    for key in ["text", "content", "body", "new_string"] {
        if let Some(text) = call.get(key).and_then(|v| v.as_str()) {
            words = text.replace("\r\n", "\n");
            given = true;
            break;
        }
    }
    if !given {
        return failed(format!(
            "the text for '{}' is required. An empty string makes an empty file.",
            name
        ));
    }
    if words.len() > MAX_FILE_BYTES {
        return failed(format!(
            "the text for '{}' is larger than the {} bytes a file tool may write.",
            name, MAX_FILE_BYTES
        ));
    }
    let place = match place_kept(workdir, &name, in_room) {
        Ok(place) => place,
        Err(problem) => return failed(problem),
    };
    let the_room = room_for(workdir, in_room);
    if let Some(parent) = place.parent() {
        if let Err(problem) = std::fs::create_dir_all(parent) {
            return failed(format!(
                "the folder for '{}' could not be created: {}",
                name, problem
            ));
        }
    }
    // The working directory is checked again, because a directory on the path may have been
    // replaced by a link while the folders on the way were being made.
    if !under(&the_room, &as_far_as_stands(&place)) {
        return failed(format!(
            "'{}' moved outside the working directory of the chat while it was prepared, so nothing was written.",
            name
        ));
    }
    // The lines of the file, counted the way a line of text ends: a marker of a new line at the
    // end closes the last line and does not open another.
    let lines = if words.is_empty() {
        0usize
    } else {
        words.matches('\n').count() + if words.ends_with('\n') { 0 } else { 1 }
    };
    let overwrite = call.get("overwrite_existing").is_some_and(|v| {
        v.as_bool().unwrap_or_else(|| v.as_str().is_some_and(|text| text.eq_ignore_ascii_case("true")))
    });
    let stood = std::fs::symlink_metadata(&place).ok();
    if let Some(meta) = stood {
        if place.is_dir() {
            return failed(format!("'{}' is a folder, so no file can be written there.", name));
        }
        if meta.len() > 0 && !overwrite {
            return failed(format!(
                "'{}' already exists with {} bytes in it. create_file does not overwrite a file unless overwrite_existing is true; to change part of this file, use edit_file.",
                name,
                meta.len()
            ));
        }
        // The file is empty, or its replacement was asked for, so it is filled instead of rebuilt.
        let replaced = meta.len() > 0;
        if let Err(problem) = std::fs::write(&place, words.as_bytes()) {
            return failed(format!("'{}' could not be written: {}", name, problem));
        }
        return tools::Report {
            ok: true,
            output: format!(
                "{} '{}'. {}, {} bytes.",
                if replaced { "Overwrote" } else { "Created" },
                name,
                line_words(lines),
                words.len()
            ),
        };
    }
    use std::io::Write;
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&place);
    match opened {
        Ok(mut file) => {
            if let Err(problem) = file.write_all(words.as_bytes()) {
                drop(file);
                let _ = std::fs::remove_file(&place);
                return failed(format!(
                    "'{}' could not be written, so it was removed again: {}",
                    name, problem
                ));
            }
            tools::Report {
                ok: true,
                output: format!(
                    "Created '{}'. {}, {} bytes.",
                    name,
                    line_words(lines),
                    words.len()
                ),
            }
        }
        Err(problem) => failed(format!("'{}' could not be created: {}", name, problem)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The working directory of a chat, made for one test and removed again. The tests take turns
    // from a counter, so two of them never work in one directory.
    static TURN_OF_TEST: AtomicUsize = AtomicUsize::new(0);

    fn room_of(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "autumn-natter-file-tools-{}-{}",
            std::process::id(),
            TURN_OF_TEST.fetch_add(1, Ordering::SeqCst)
        ));
        let place = root.join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&place).expect("the working directory of the chat could not be created");
        place
    }

    #[test]
    fn a_file_is_overwritten_only_when_the_call_says_so() {
        let room = room_of("overwrite");
        std::fs::write(room.join("a.txt"), "old text").unwrap();
        let refused = create(&room, r#"{"path":"a.txt","text":"new"}"#);
        assert!(!refused.ok && refused.output.contains("overwrite_existing"), "{}", refused.output);
        assert_eq!(std::fs::read_to_string(room.join("a.txt")).unwrap(), "old text");
        let no = create(&room, r#"{"path":"a.txt","text":"new","overwrite_existing":false}"#);
        assert!(!no.ok);
        let done = create(&room, r#"{"path":"a.txt","text":"new\n","overwrite_existing":true}"#);
        assert!(done.ok && done.output.starts_with("Overwrote 'a.txt'"), "{}", done.output);
        assert_eq!(std::fs::read_to_string(room.join("a.txt")).unwrap(), "new\n");
        std::fs::create_dir(room.join("d")).unwrap();
        assert!(!create(&room, r#"{"path":"d","text":"x","overwrite_existing":true}"#).ok);
        let fresh = create(&room, r#"{"path":"b.txt","text":"x","overwrite_existing":true}"#);
        assert!(fresh.ok && fresh.output.starts_with("Created"), "{}", fresh.output);
    }

    // The form of both calls. No part of either of them means other text: there is no place
    // holder, no marker of a file put behind the answer, and nothing to fill in with a name
    // that is not a name.
    #[test]
    fn no_part_of_a_file_call_stands_for_another_part() {
        let made = edit_definition(true);
        let call = made.get("function").expect("the tool is a function");
        assert_eq!(call.get("name").and_then(|v| v.as_str()), Some(EDIT_NAME));
        let mut keys: Vec<String> = call
            .get("parameters")
            .and_then(|p| p.get("properties"))
            .and_then(|p| p.as_object())
            .expect("the parts of a call are listed")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                String::from("edits"),
                String::from("new_string"),
                String::from("old_string"),
                String::from("path"),
                String::from("replace_all"),
            ]
        );
        let want = call
            .get("parameters")
            .and_then(|p| p.get("required"))
            .and_then(|r| r.as_array())
            .expect("the parts that must come are listed");
        assert_eq!(
            want,
            &vec![String::from("path"), String::from("old_string"), String::from("new_string")][..]
        );

        let made = create_definition(true);
        let call = made.get("function").expect("the tool is a function");
        assert_eq!(call.get("name").and_then(|v| v.as_str()), Some(CREATE_NAME));
        let mut keys: Vec<String> = call
            .get("parameters")
            .and_then(|p| p.get("properties"))
            .and_then(|p| p.as_object())
            .expect("the parts of a call are listed")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(keys, vec![String::from("overwrite_existing"), String::from("path"), String::from("text")]);

        // Nothing of a place holder is in the text handed to the model.
        for made in [
            edit_definition(true),
            edit_definition(false),
            create_definition(true),
            create_definition(false),
        ] {
            let words = made.to_string().to_lowercase();
            for forbidden in ["placeholder", "place holder", "sentinel", "__", "<file>", "todo: fill"] {
                assert!(!words.contains(forbidden), "the call offers {}: {}", forbidden, made);
            }
        }
    }

    // The directory a file tool may work in is reported in both states, because every chat has a
    // directory of its own and a model has to know how far it reaches. With the sandbox on, the
    // working directory is all there is to work in, and the sandbox is named. With the sandbox off,
    // a file of this computer is a file like any other, and the model has to hear so, or it will
    // not name a file outside the working directory of the chat; the sandbox, which is not there,
    // is not named either.
    #[test]
    fn the_room_of_the_file_tools_is_said_in_both_states() {
        let said = |made: &Value| {
            made["function"]["description"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let path = |made: &Value| {
            made["function"]["parameters"]["properties"]["path"]["description"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        // The sandbox on: the working directory of the chat is all there is, and the sandbox is named where
        // the name of a file is requested.
        for made in [edit_definition(true), create_definition(true)] {
            let words = said(&made);
            assert!(words.contains("the tool runs in the program"), "{}", words);
            let named = path(&made);
            assert!(named.contains("While the sandbox is on"), "{}", named);
            assert!(named.contains("only a file of that directory"), "{}", named);
        }
        // The wall down: a file of this computer is a file like any other, and no word of the
        // wall that is not there is in the call.
        for made in [edit_definition(false), create_definition(false)] {
            let words = said(&made);
            assert!(words.contains("anywhere on this computer"), "{}", words);
            assert!(!words.contains("the only place this tool works"), "{}", words);
            assert!(!words.to_lowercase().contains("sandbox"), "{}", words);
            let named = path(&made);
            assert!(named.contains("full path"), "{}", named);
            assert!(!named.to_lowercase().contains("sandbox"), "{}", named);
        }
    }

    // Every change is matched against the file as it was before the call. A change that could
    // match what an earlier change of the same call brought in would land in text the model
    // never read.
    // The difference a call reports is the whole of the change it made within the window about
    // the first change. It was cut at forty lines, at two hundred characters of one line, and
    // at four thousand characters in all, with a line saying so at the end: a model that wrote a
    // large change was told the start of it and left to hope the rest landed. The window is
    // still bounded, for a file of a million lines is to cost no more than one of ten; what the
    // window holds is reported whole.
    #[test]
    fn the_difference_of_a_change_is_reported_whole() {
        let taken = String::from("beta\n");
        let put: String = (1..=200)
            .map(|number| format!("line {} of what was written\n", number))
            .collect();
        let first = 1;
        let before = String::from("alpha\nbeta\ngamma\n");
        let made = Made {
            after: before.replace(&taken, &put),
            count: 1,
            first,
            taken,
            put: put.clone(),
            added: 200,
            removed: 1,
            spans: vec![(first, first + 5)],
            puts: vec![put],
        };
        let told = receipt("notes/big.md", &before, &made);
        assert!(
            !told.contains("more diff lines"),
            "the difference was cut short after {} characters",
            told.chars().count()
        );
        assert!(
            !told.contains("result truncated"),
            "the difference was cut at the end of what it held"
        );
        assert!(
            told.contains("line 1 of what was written"),
            "the start of the change is not reported: {told}"
        );
        assert!(
            told.contains("line 200 of what was written"),
            "the end of the change is not reported"
        );
    }

    #[test]
    fn every_change_is_matched_against_the_file_as_it_stood() {
        let before = "one\ntwo\nthree\n";
        let changes = vec![
            Change { before: "one".into(), after: "uno".into(), everywhere: false },
            // The marker of the first change is not in the file as it was.
            Change { before: "un".into(), after: "un".into(), everywhere: false },
        ];
        let made = apply_all(before, &changes, "notes.txt");
        assert!(made.is_err());
        assert!(made.unwrap_err().contains("found no text to replace"));
    }

    // A change that matched nowhere is answered with the lines of the file nearest to the text
    // it searched for. The error is nearly always a word written out of memory, and the text of
    // the file beside it is what the call needs to be written again and go through.
    #[test]
    fn a_change_that_matched_nowhere_gives_the_words_of_the_file() {
        let before = "use std::io;\n\nfn main() {\n    let word = read();\n    print(word);\n}\n";
        let changes = vec![Change {
            // The same line as the file holds it, but written from memory: the spaces about the
            // sign of giving are removed, so it matches nowhere.
            before: "let word=read();".into(),
            after: "let word=read_line();".into(),
            everywhere: false,
        }];
        let words = apply_all(before, &changes, "main.rs").unwrap_err();
        assert!(words.contains("found no text to replace"), "{}", words);
        assert!(
            words.contains("    let word = read();"),
            "the line of the file was not given back: {}",
            words
        );
        assert!(
            words.contains("write the change again from them"),
            "the answer does not say what to do with the lines: {}",
            words
        );
        // The lines of the file remain whole: the space of the indentation is kept, and nothing
        // is put before a line that would be copied with it.
        assert!(words.contains("----\n"), "the lines are not flagged off: {}", words);
    }

    // Nothing of the file looks like the text the change searched for. A window of lines that
    // have nothing to do with the change would send the model to a wrong place, so nothing is
    // shown and the model is sent to read the file.
    #[test]
    fn a_change_that_matched_nothing_near_is_sent_to_read_the_file() {
        let before = "alpha\nbeta\ngamma\ndelta\n";
        let changes = vec![Change {
            before: "fn parse(input: &str) -> Result<u32, Error> {".into(),
            after: "fn parse(input: &str) -> Result<u64, Error> {".into(),
            everywhere: false,
        }];
        let words = apply_all(before, &changes, "notes.txt").unwrap_err();
        assert!(
            words.contains("Read the file and copy the text from it"),
            "{}",
            words
        );
        assert!(!words.contains("----"), "a window of lines that are nothing to the change was shown: {}", words);
    }

    // Two changes of one call cannot cover one place.
    #[test]
    fn two_changes_that_cover_one_place_are_refused() {
        let before = "alpha beta\n";
        let changes = vec![
            Change { before: "alpha".into(), after: "aleph".into(), everywhere: false },
            Change { before: "alpha beta".into(), after: "bet".into(), everywhere: false },
        ];
        let made = apply_all(before, &changes, "notes.txt");
        assert!(made.is_err());
        assert!(made.unwrap_err().contains("cover the same text"));
    }

    // Text that is in more than one place need the change flagged for every place, or the call
    // is refused with the number of the places in it.
    #[test]
    fn words_in_several_places_need_replace_all() {
        let before = "xa xa xa\n";
        // The one change, requested one place.
        let changes = vec![Change {
            before: "xa".into(),
            after: "xb".into(),
            everywhere: false,
        }];
        let made = apply_all(before, &changes, "many.txt");
        let problem = made.unwrap_err();
        assert!(problem.contains("3 places"), "{}", problem);
        // The same change, flagged for every place.
        let changes = vec![Change {
            before: "xa".into(),
            after: "xb".into(),
            everywhere: true,
        }];
        let made = apply_all(before, &changes, "many.txt").expect("every place is changed");
        assert_eq!(made.after, "xb xb xb\n");
        assert_eq!(made.count, 3);
        assert_eq!(made.first, 0);
        // A batch of two: the places of both are worked out, and the count holds every place
        // that was changed.
        let changes = vec![
            Change { before: "xa".into(), after: "xb".into(), everywhere: true },
            Change { before: "\n".into(), after: "!\n".into(), everywhere: false },
        ];
        let made = apply_all(before, &changes, "many.txt").expect("the batch is written");
        assert_eq!(made.after, "xb xb xb!\n");
        assert_eq!(made.count, 4);
    }

    // A name of a file is a place in the working directory of the chat, and nowhere else. A path that
    // escapes a folder, a place of the computer named whole, a link that leads out of the
    // space, and the records of the attachments are all refused.
    #[test]
    fn a_name_is_kept_inside_the_room_of_the_chat() {
        let root = room_of("chat");
        assert!(place_in(&root, "notes.txt").is_ok());
        assert!(place_in(&root, "src/parse.rs").is_ok());
        for outside in ["../elsewhere", "notes/../../x", "/etc/passwd", ".attachments/ab12cd.json"]
        {
            let refused = place_in(&root, outside);
            assert!(refused.is_err(), "{} was let through", outside);
        }
        // A name a model brought over from another program keeps its last part, and that part
        // is in the working directory of the chat.
        let habit = place_in(&root, "/mnt/data/notes/plan.txt").expect("the habit name is a file name");
        assert_eq!(last(&habit), "plan.txt");
        assert!(under(&room(&root), &habit));
        // A link remaining in the space and pointing out of it.
        #[cfg(unix)]
        {
            let secret = root.parent().expect("the space has a folder above it");
            let outside = secret.join("secret.txt");
            std::fs::write(&outside, "NOT-FOR-A-TOOL").unwrap();
            std::os::unix::fs::symlink(&outside, root.join("link.txt")).unwrap();
            let refused = place_in(&root, "link.txt");
            assert!(refused.is_err(), "a link out of the working directory was let through");
            // The working directory itself may be named in full, which is how a model names a file it
            // extracted from a listing.
            let whole = room(&root).join("notes.txt").display().to_string();
            assert!(place_in(&root, &whole).is_ok());
        }
    }

    // With the sandbox down the file tools run on the computer, as a command of the terminal
    // tool does: a name outside the working directory of the chat is then a name like any other, and a
    // path that goes back a step is a part of it. The store of the files the user hung on the
    // chat is kept out of reach either way, and the wall is the sandbox alone.
    #[test]
    fn a_name_outside_the_room_is_worked_on_while_the_jail_is_down() {
        let root = room_of("wide");
        let elsewhere = room_of("yonder");
        let far = elsewhere.join("plan.txt");
        let said = format!(
            "{{\"path\":\"{}\",\"text\":\"written outside the room\\n\"}}",
            far.display()
        );
        // The wall up: the same name is refused, and nothing is there.
        let kept = create_room(&root, &said, true);
        assert!(!kept.ok, "a name outside the working directory was let through");
        assert!(!far.exists());
        // The wall down: the file is created where it was named.
        let made = create_room(&root, &said, false);
        assert!(made.ok, "{}", made.output);
        assert!(far.is_file(), "the file was not written where it was named");
        // A name that goes back a step is a path of the computer, and not a way out of
        // anything, when there is no sandbox boundary about the space.
        let back = format!(
            "{}/sub/../up.txt",
            elsewhere.display()
        );
        let stepped = create_room(
            &root,
            &format!("{{\"path\":\"{}\",\"text\":\"up\\n\"}}", back),
            false,
        );
        assert!(stepped.ok, "{}", stepped.output);
        assert!(elsewhere.join("up.txt").is_file());
        // The store of the files of the chat is out of reach with the sandbox boundary off as
        // well as with the wall up.
        let shelf = format!(
            "{}/.attachments/ab12cd.json",
            room(&root).display()
        );
        assert!(place_kept(&root, &shelf, false).is_err());
    }

    // A change given straight in the call is the first, and the list holds the rest. A server that
    // reads the parts of a call out of the model's text hands a list over only when it is finished,
    // while a plain part streams into the block as it is written; so a single change is made plain.
    #[test]
    fn a_change_may_be_given_straight_in_the_call() {
        let root = room_of("chat");
        let notes = root.join("flat.txt");
        std::fs::write(&notes, "one\ntwo\nthree\n").unwrap();
        let out = edit(&root, r#"{"path":"flat.txt","old_string":"one","new_string":"uno"}"#);
        assert!(out.ok, "{}", out.output);
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "uno\ntwo\nthree\n");
        // The first change straight, the others in the list, all written together.
        let out = edit(
            &root,
            r#"{"path":"flat.txt","old_string":"two","new_string":"deux","edits":[{"old_string":"three","new_string":"tri"}]}"#,
        );
        assert!(out.ok && out.output.contains("2 replacements"), "{}", out.output);
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "uno\ndeux\ntri\n");
        // Half of one is a refusal that says what is missing, and nothing at all says what to give.
        let out = edit(&root, r#"{"path":"flat.txt","old_string":"uno"}"#);
        assert!(!out.ok && out.output.contains("new_string"), "{}", out.output);
        let out = edit(&root, r#"{"path":"flat.txt"}"#);
        assert!(!out.ok && out.output.contains("old_string"), "{}", out.output);
        // What is written in the call is shown as it comes, straight or in a list.
        assert!(
            edit_params(r#"{"path":"flat.txt","old_string":"uno","new_string":"un"#).contains("r un"),
            "{}",
            edit_params(r#"{"path":"flat.txt","old_string":"uno","new_string":"un"#)
        );
    }

    // A batch is written all at once, or not at all, and the answer reports what was changed,
    // as a difference numbered against the file.
    #[test]
    fn a_batch_of_changes_is_written_once_or_not_at_all() {
        let root = room_of("chat");
        let notes = root.join("notes.txt");
        std::fs::write(&notes, "one\ntwo\nthree\n").unwrap();
        // The second change names text that is not in the file.
        let half = r#"{"path":"notes.txt","edits":[{"old_string":"one","new_string":"uno"},{"old_string":"four","new_string":"done"}]}"#;
        let out = edit(&root, half);
        assert!(!out.ok, "{}", out.output);
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "one\ntwo\nthree\n");
        // The same call with the text mended writes both changes, and the answer counts them
        // and shows the difference of the first.
        let whole = r#"{"path":"notes.txt","edits":[{"old_string":"one","new_string":"uno"},{"old_string":"three","new_string":"tri"}]}"#;
        let out = edit(&root, whole);
        assert!(out.ok, "{}", out.output);
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "uno\ntwo\ntri\n");
        assert!(out.output.starts_with("Edited notes.txt (2 replacements,"), "{}", out.output);
        assert!(out.output.contains("@@ -1,3 +1,3 @@"), "{}", out.output);
        assert!(out.output.contains("-one"), "{}", out.output);
        assert!(out.output.contains("+uno"), "{}", out.output);
        // A change that is not on the first line is numbered against the file, and the text
        // that was sent and arrived is in the difference.
        let next = r#"{"path":"notes.txt","edits":[{"old_string":"two","new_string":"deux"}]}"#;
        let out = edit(&root, next);
        assert!(out.output.starts_with("Edited notes.txt (1 replacement,"), "{}", out.output);
        assert!(out.output.contains("-two"), "{}", out.output);
        assert!(out.output.contains("+deux"), "{}", out.output);
    }

    // The difference is numbered against the whole file, and not against the window it was cut
    // from, so a change in the middle of a long file points at the line it is on.
    #[test]
    fn the_difference_is_numbered_against_the_file() {
        let root = room_of("chat");
        let place = root.join("mid.txt");
        let words: Vec<String> = (1..=9001).map(|n| format!("line{}", n)).collect();
        std::fs::write(&place, words.join("\n") + "\n").unwrap();
        let out = edit(
            &root,
            r#"{"path":"mid.txt","edits":[{"old_string":"line8000\n","new_string":"CHANGED\n"}]}"#,
        );
        assert!(out.ok, "{}", out.output);
        assert!(out.output.contains("@@ -7998"), "{}", out.output);
        assert!(out.output.contains("+CHANGED"), "{}", out.output);
        assert!(out.output.contains("-line8000"), "{}", out.output);
    }

    // A change that adds a line is numbered for the line it grows, and a change in the first
    // lines still numbers from one.
    #[test]
    fn the_difference_counts_the_lines_it_grows() {
        let root = room_of("chat");
        let place = root.join("grow.txt");
        let words: Vec<String> = (1..=401).map(|n| format!("line{}", n)).collect();
        std::fs::write(&place, words.join("\n") + "\n").unwrap();
        let out = edit(
            &root,
            r#"{"path":"grow.txt","edits":[{"old_string":"line200\n","new_string":"A\nB\n"}]}"#,
        );
        assert!(out.ok, "{}", out.output);
        assert!(out.output.contains("@@ -198,5 +198,6 @@"), "{}", out.output);
        let top = root.join("top.txt");
        let words: Vec<String> = (1..=200).map(|n| format!("line{}", n)).collect();
        std::fs::write(&top, words.join("\n") + "\n").unwrap();
        let out = edit(
            &root,
            r#"{"path":"top.txt","edits":[{"old_string":"line2\n","new_string":"TOP\n"}]}"#,
        );
        assert!(out.ok, "{}", out.output);
        assert!(out.output.contains("@@ -1"), "{}", out.output);
    }

    // A file that ends its lines the Windows way is read through that and written back the same
    // way, so an edit does not change every line of it.
    #[test]
    fn the_lines_of_a_file_keep_the_marks_they_had() {
        let root = room_of("chat");
        let place = root.join("lines.txt");
        std::fs::write(&place, b"one\r\ntwo\r\n").unwrap();
        let out = edit(
            &root,
            r#"{"path":"lines.txt","edits":[{"old_string":"two","new_string":"deux"}]}"#,
        );
        assert!(out.ok, "{}", out.output);
        assert_eq!(std::fs::read(&place).unwrap(), b"one\r\ndeux\r\n");
    }

    // A new file is created, folders on the way are created with it, and a file that is there
    // with text in it is left as it is.
    #[test]
    fn a_new_file_is_made_and_one_that_stands_is_left() {
        let root = room_of("chat");
        let made = create(&root, r#"{"path":"notes/hello.txt","text":"hello\n"}"#);
        assert!(made.ok, "{}", made.output);
        assert_eq!(std::fs::read_to_string(root.join("notes/hello.txt")).unwrap(), "hello\n");
        assert!(made.output.contains("one line"), "{}", made.output);
        let again = create(&root, r#"{"path":"notes/hello.txt","text":"other"}"#);
        assert!(!again.ok, "{}", again.output);
        assert!(again.output.contains("edit_file"), "{}", again.output);
        assert_eq!(std::fs::read_to_string(root.join("notes/hello.txt")).unwrap(), "hello\n");
        // A file of nothing is filled, for no change can match nothing.
        std::fs::write(root.join("empty.txt"), "").unwrap();
        assert!(create(&root, r#"{"path":"empty.txt","text":"filled\n"}"#).ok);
        assert_eq!(std::fs::read_to_string(root.join("empty.txt")).unwrap(), "filled\n");
        // A name out of the working directory makes nothing, neither the file nor the folders on the
        // way to it.
        assert!(!create(&root, r#"{"path":"../escape.txt","text":"x"}"#).ok);
        assert!(!root.parent().unwrap().join("escape.txt").exists());
        assert!(!create(&root, r#"{"path":".attachments/ab12cd.json","text":"x"}"#).ok);
    }

    // The text of the file of a call that is not finished yet. The user watches the name of the
    // file arrive, as the user watches a command.
    #[test]
    fn the_name_of_the_file_is_read_while_the_call_is_written() {
        assert_eq!(partial_words(""), String::new());
        assert_eq!(partial_words("{"), String::new());
        assert_eq!(partial_words(r#"{"path":"no"#), "no");
        assert_eq!(
            partial_words(r#"{"path":"notes/todo.txt","edits":[{"old_string":"x"#),
            "notes/todo.txt"
        );
        assert_eq!(file_of(r#"{"path":"notes/todo.txt","edits":[]}"#), "notes/todo.txt");
        // A call with no name of a file in it yet gives nothing.
        assert_eq!(file_of(r#"{"edits":[]}"#), String::new());
        // The name of the file is read wherever the model put it, so a call that writes the
        // changes first and the name last is named as soon as the name begins.
        assert_eq!(file_of(r#"{"edits":[],"path":"notes/to"}"#), "notes/to");
        assert_eq!(
            file_of(r#"{"edits":[{"old_string":"one"}],"path":"notes/to"#),
            "notes/to"
        );
        // A model that spelled its part another way is read the same way while the call is
        // written as it is read when the call is over.
        assert_eq!(partial_words(r#"{"file_path":"notes/to"#), "notes/to");
        assert_eq!(partial_words(r#"{"file":"notes/to"#), "notes/to");
        assert_eq!(file_of(r#"{"file":"notes/todo.txt"}"#), "notes/todo.txt");
    }

    // The two halves of a change are read in the order they arrive, and not only in the order
    // the form of the call requests them. A model that writes the text to put in before the
    // text to take out is read while it writes, so the user of the block is not left looking at
    // an empty body until the two halves happen to meet.
    #[test]
    fn the_two_halves_of_a_change_are_read_in_the_order_they_come() {
        // The order the form of the call requests, which is the order most models keep to: the
        // text to take out comes first, and the text to put in joins it when its marker is
        // written.
        assert_eq!(
            edit_params(r#"{"path":"notes/todo.txt","edits":[{"old_string":"one","new_string":"u"#),
            "change 1 · what stands now\no one\nchange 1 · what it becomes\nr u\n"
        );
        // The other way about. The marker of the change is above the text that has come, and
        // the text to take out walks in front of it when it arrives.
        assert_eq!(
            edit_params(r#"{"edits":[{"new_string":"un"#),
            "change 1 · what it becomes\nr un\n"
        );
        assert_eq!(
            edit_params(r#"{"edits":[{"new_string":"uno","old_string":"o"#),
            "change 1 · what stands now\no o\nchange 1 · what it becomes\nr uno\n"
        );
        // The marker of a change is shown as soon as it has a half of its own, for a user
        // watching a block wants to see it move.
        assert_eq!(
            edit_params(r#"{"edits":[{"new_string":""#),
            "change 1 · what it becomes\nr \n"
        );
        assert_eq!(
            edit_params(r#"{"edits":[{"old_string":"one","new_string":""#),
            "change 1 · what stands now\no one\nchange 1 · what it becomes\nr \n"
        );
        // Two changes written the other way about are read side by side, so each half of each
        // change is where it belongs.
        assert_eq!(
            edit_params(
                r#"{"edits":[{"new_string":"uno","old_string":"one"},{"new_string":"dos","old_string":"tw"#),
            "change 1 · what stands now\no one\nchange 1 · what it becomes\nr uno\n\nchange 2 · what stands now\no tw\nchange 2 · what it becomes\nr dos\n"
        );
        // A change with no text at all in it is left out, and so is a change of nothing but a
        // space between the text to take out, for a marker over nothing reports nothing.
        assert_eq!(edit_params(""), String::new());
        assert_eq!(edit_params(r#"{"path":"notes/todo.txt","edits":[{#), String::new());
        assert_eq!(edit_params(r#"{"edits":[{"old_string":"  "#), String::new());
        // All of a call is read the same way as half of one.
        assert_eq!(
            edit_params(
                r#"{"edits":[{"new_string":"uno","old_string":"one"}],"path":"notes/todo.txt"}"#
            ),
            "change 1 · what stands now\no one\nchange 1 · what it becomes\nr uno\n"
        );
        // Both halves of a call that is still being written: the name of the file in the
        // header, and the text of the change in the body, each as far as it has come.
        let (body, name) = live_params(EDIT_NAME, r#"{"edits":[{"new_string":"un"#);
        assert_eq!(body, "change 1 · what it becomes\nr un\n");
        assert_eq!(name, String::new());
        let (body, name) = live_params(EDIT_NAME, r#"{"edits":[],"path":"notes/to"#);
        assert_eq!(body, String::new());
        assert_eq!(name, "notes/to");
    }

    // A whole call written the other way about - the text to put in before the text to take
    // out, and the name of the file after both - walked a character at a time, as the stream of
    // an answer pointers it out. Two items are checked over every one of those looks: the body
    // of the block never is above nothing once a half of a change has begun, and the name of
    // the file is read from the character it begins at, whichever half of the call it is in.
    #[test]
    fn a_call_written_backwards_is_read_a_character_at_a_time() {
        let call = String::from(concat!(
            r#"{"edits":[{"new_string":"uno","old_string":"one"},"#,
            r#"{"new_string":"dos","old_string":"two"}],"path":"notes/todo.txt"}"#,
        ));
        let opened = r#""new_string":""#;
        let named = r#""path":""#;
        // The body and the name of the file at every length of the call, from nothing at all to
        // all of it.
        let mut bodies: Vec<String> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for cut in 0..=call.len() {
            let (body, name) = live_params(EDIT_NAME, &call[..cut]);
            bodies.push(body);
            names.push(name);
        }
        // All of the call reads as all of any other call does.
        assert_eq!(
            bodies[call.len()].as_str(),
            "change 1 · what stands now\no one\nchange 1 · what it becomes\nr uno\n\nchange 2 · what stands now\no two\nchange 2 · what it becomes\nr dos\n"
        );
        assert_eq!(names[call.len()].as_str(), "notes/todo.txt");
        // From the first character after the marker that opens the text to put in, every look
        // holds a note about the change. This is the stretch the user used to sit out: the
        // block was blank, and the text of the change popped in whole when the two halves of it
        // happened to meet.
        let begun = call.find(opened).expect("the call opens its first text");
        for (cut, body) in bodies.iter().enumerate().skip(begun + opened.len()) {
            assert!(
                !body.is_empty(),
                "the body of the block was blank {} characters into the call",
                cut
            );
        }
        // The name of the file is nothing until it is begun, and then every character of it as
        // far as it has come, which is how a command of the terminal tool is read.
        let at = call.find(named).expect("the call names its file at the last") + named.len();
        for (cut, name) in names.iter().enumerate().take(at) {
            assert!(
                name.is_empty(),
                "a file was named before its name began: {} characters in",
                cut
            );
        }
        let whole = "notes/todo.txt";
        for (come, name) in names.iter().enumerate().skip(at) {
            let gone = (come - at).min(whole.len());
            assert_eq!(name.as_str(), &whole[..gone], "the name of the file fell behind");
        }
    }

    // `replace_all` is read strictly. The word false between quotes is off, and a word that is
    // neither of the two is refused rather than read as on.
    #[test]
    fn replace_all_is_read_strictly() {
        assert_eq!(strict_bool(None), Some(false));
        assert_eq!(strict_bool(Some(&json!(true))), Some(true));
        assert_eq!(strict_bool(Some(&json!("false"))), Some(false));
        assert_eq!(strict_bool(Some(&json!("true"))), Some(true));
        assert_eq!(strict_bool(Some(&json!(1))), Some(true));
        assert_eq!(strict_bool(Some(&json!("maybe"))), None);
        assert_eq!(strict_bool(Some(&json!([]))), None);
        // A call that gives the word between quotes is not read as a change of every place in
        // the file.
        let root = room_of("chat");
        let place = root.join("many.txt");
        std::fs::write(&place, "xa xa xa\n").unwrap();
        let out = edit(
            &root,
            r#"{"path":"many.txt","edits":[{"old_string":"xa","new_string":"xb","replace_all":"false"}]}"#,
        );
        assert!(!out.ok, "{}", out.output);
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "xa xa xa\n");
    }

    // A file that changed while the call was making itself ready is not set back to the text of
    // the call, and a write that is refused leaves no other version of the file remaining
    // beside it.
    #[test]
    fn a_file_changed_in_the_middle_is_left_alone() {
        let root = room_of("chat");
        let place = root.join("race.txt");
        std::fs::write(&place, "one\n").unwrap();
        let standing = Standing {
            words: "two\n".into(),
            pure: false,
            original: String::from("two\n"),
            newline: String::from("\n"),
            bom: String::new(),
            bytes: Vec::new(),
        };
        let the_room = room(&root);
        // The text the change was worked out of are still the text of the file.
        assert!(write_words(&the_room, &place, &standing, b"one\n").is_ok());
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "two\n");
        // Now they are not, so this write is refused.
        let out = write_words(&the_room, &place, &standing, b"different\n");
        assert!(out.is_err());
        assert!(out.unwrap_err().contains("nothing was written"));
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "two\n");
        let left: Vec<String> = std::fs::read_dir(&root)
            .expect("the room can be read")
            .filter_map(|entry| entry.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .collect();
        assert!(
            !left.iter().any(|name| name.contains("natter")),
            "a refused write left a file behind: {:?}",
            left
        );
    }

    // A file of bytes, and a file that is not there, are stated plainly.
    #[test]
    fn a_file_of_bytes_is_not_changed() {
        let root = room_of("chat");
        std::fs::write(root.join("bytes.bin"), [b'a', 0, b'b']).unwrap();
        let out = edit(&root, r#"{"path":"bytes.bin","edits":[{"old_string":"a","new_string":"b"}]}"#);
        assert!(!out.ok);
        assert!(out.output.contains("bytes"), "{}", out.output);
        let out = edit(&root, r#"{"path":"gone.txt","edits":[{"old_string":"a","new_string":"b"}]}"#);
        assert!(!out.ok);
        assert!(out.output.contains("create_file"), "{}", out.output);
        // A call of no form at all is answered with the form.
        let out = edit(&root, "notes.txt");
        assert!(!out.ok);
        assert!(out.output.contains("edits"), "{}", out.output);
    }
}

// The tests of where a change is put. A change must land on the text the model read, and all of
// the rest of the file must stay as it was. The two tests here work out the same calls twice:
// once by the tool, and once by a second way of going about it, which markers the bytes the
// changes cover and then walks the file once. The two ways share no code, so a change put in
// the wrong place shows up as a difference between them.
#[cfg(test)]
mod placement {
    use super::*;

    // A few words out of a count, so a test can name the case that failed.
    struct Drawn(usize);

    impl Drawn {
        fn next(&mut self, below: usize) -> usize {
            // A step of xorshift. The same start always gives the same numbers, so a test that
            // failed can be run again.
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 as f64 / u64::MAX as f64 * below as f64) as usize
        }
    }

    // The text of a small file, made of short lines out of a few letters, so the same text is
    // in many places of it.
    fn made_of(drawn: &mut Drawn, lines: usize) -> String {
        const LETTERS: [char; 3] = ['a', 'b', 'c'];
        let mut out = String::new();
        for _ in 0..lines {
            let length = 1 + drawn.next(3);
            for _ in 0..length {
                out.push(LETTERS[drawn.next(LETTERS.len())]);
            }
            out.push('\n');
        }
        out
    }

    // The places one needle covers, read the way the tool reads them: from the front, and never
    // over a place it has taken already.
    fn places_of(before: &str, needle: &str) -> Vec<(usize, usize)> {
        // Every place is checked first, for a needle that is in more than one place is an error
        // unless all of them were requested.
        let mut out = Vec::new();
        let mut from = 0usize;
        while let Some(rel) = before[from..].find(needle) {
            let at = from + rel;
            out.push((at, at + needle.len()));
            from = at + needle.len();
        }
        out
    }

    // The file after a batch of changes, worked out by marking the bytes the changes cover and
    // walking the file once. The text of the file and the text put in it are distinguished by
    // remaining in two lists, so no word of the file can be mistaken for a word put in.
    fn expected(before: &str, changes: &[Change]) -> Result<String, ()> {
        let mut taken = vec![false; before.len()];
        let mut put: Vec<(usize, usize, &str)> = Vec::new();
        for change in changes {
            let found = places_of(before, &change.before);
            if found.is_empty() {
                return Err(());
            }
            if found.len() > 1 && !change.everywhere {
                return Err(());
            }
            // One place was requested, and the first of the places it is in is the one the tool
            // takes.
            let chosen = if change.everywhere {
                found
            } else {
                vec![(found[0].0, found[0].1)]
            };
            for place in chosen {
                put.push((place.0, place.1, change.after.as_str()));
            }
        }
        put.sort_by_key(|one| one.0);
        for (one, next) in put.iter().zip(put[1..].iter()) {
            if next.0 < one.1 {
                return Err(());
            }
        }
        for (start, end, _) in &put {
            for mark in &mut taken[*start..*end] {
                if *mark {
                    return Err(());
                }
                *mark = true;
            }
        }
        let mut out = String::new();
        let mut cursor = 0usize;
        for (start, end, words) in &put {
            out.push_str(&before[cursor..*start]);
            out.push_str(words);
            cursor = *end;
        }
        out.push_str(&before[cursor..]);
        Ok(out)
    }

    // A batch of changes out of the text of a file, so all of them match something. A needle
    // is a stretch of the file, whole lines or part of a line, and the text put in are short
    // and out of the same letters.
    fn batch(before: &str, drawn: &mut Drawn) -> Vec<Change> {
        let lines: Vec<&str> = before.split('\n').filter(|one| !one.is_empty()).collect();
        if lines.is_empty() {
            return Vec::new();
        }
        let count = 1 + drawn.next(3);
        let mut out = Vec::new();
        for _ in 0..count {
            // A needle that runs over the end of one line and the start of the next, for that
            // is where a change is easiest to put in the wrong place: the text of it is in two
            // lines at once.
            if drawn.next(3) == 0 && lines.len() > 1 {
                let at = drawn.next(lines.len() - 1);
                let first = lines[at];
                let second = lines[at + 1];
                let left = first.chars().skip(1 + drawn.next(first.chars().count().saturating_sub(1))).collect::<String>();
                let right: String = second.chars().take(1 + drawn.next(2)).collect();
                let joined = format!("{}
{}", left, right);
                if before.contains(&joined) {
                    out.push(Change {
                        before: joined,
                        after: letters_of(drawn),
                        everywhere: drawn.next(6) == 0,
                    });
                    continue;
                }
            }
            let line = lines[drawn.next(lines.len())];
            let whole = drawn.next(2) == 0;
            let before_words = if whole {
                format!("{}\n", line)
            } else if line.chars().count() > 1 {
                let letters: Vec<char> = line.chars().collect();
                let at = drawn.next(letters.len() - 1);
                letters[at..at + 1 + drawn.next(1)].iter().collect()
            } else {
                line.to_string()
            };
            if before_words.is_empty() {
                continue;
            }
            let after_words = match drawn.next(3) {
                0 => String::new(),
                1 => format!("{}\n", letters_of(drawn)),
                _ => letters_of(drawn),
            };
            out.push(Change {
                before: before_words,
                after: after_words,
                everywhere: drawn.next(4) == 0,
            });
        }
        out
    }

    fn letters_of(drawn: &mut Drawn) -> String {
        const LETTERS: [char; 3] = ['x', 'y', 'z'];
        let mut out = String::new();
        for _ in 0..1 + drawn.next(3) {
            out.push(LETTERS[drawn.next(LETTERS.len())]);
        }
        out
    }

    // The two ways must agree, case after case: the same text out, or the same refusal, over
    // many files and many batches.
    #[test]
    fn the_two_ways_agree_over_many_batches() {
        let mut drawn = Drawn(0x2545f491_4f8c2e5);
        let mut agreed = 0usize;
        let mut refused = 0usize;
        for round in 0..3000 {
            let for_lines = 1 + drawn.next(6);
            let before = made_of(&mut drawn, for_lines);
            let changes = batch(&before, &mut drawn);
            if changes.is_empty() {
                continue;
            }
            let got = apply_all(&before, &changes, "notes.txt");
            let want = expected(&before, &changes);
            match (&got, &want) {
                (Ok(made), Ok(words)) => {
                    assert_eq!(
                        made.after, *words,
                        "round {} of {:?} with {:?} put the text elsewhere",
                        round, before, changes
                    );
                    agreed += 1;
                }
                (Err(_), Err(_)) => refused += 1,
                _ => panic!(
                    "round {}: the tool stated {:?} and the other way stated {:?} of {:?} with {:?}",
                    round,
                    got.as_ref().map(|made| made.after.as_str()).unwrap_or("-"),
                    want.is_ok(),
                    before,
                    changes
                ),
            }
        }
        // Both halves must have been reached, for a test that only ever agreed reports nothing
        // about a refusal, and the other way about.
        assert!(agreed > 100, "only {} batches were written", agreed);
        assert!(refused > 20, "only {} batches were refused", refused);
    }
}

// The tests of the markers of the lines of a file. A change of one line is a change of that
// line: the way the other lines are ended is not part of it, and a file that ends its lines in
// two ways keeps both ways.
#[cfg(test)]
mod marks {
    #[test]
    fn the_path_is_listed_first() {
        for sandbox in [false, true] {
            for tool in [super::edit_definition(sandbox), super::create_definition(sandbox)] {
                let parts = tool["function"]["parameters"]["properties"].as_object().unwrap();
                assert_eq!(parts.keys().next().map(String::as_str), Some("path"));
                // As it is written into a request.
                let said = tool["function"]["parameters"]["properties"].to_string();
                assert!(said.starts_with("{\"path\""), "{said}");
            }
        }
    }

    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // A directory of its own for one test, so the tests are not on one another's file.
    fn corner(what: &str) -> std::path::PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let here = std::env::temp_dir().join(format!(
            "natter-marks-{}-{}-{}",
            std::process::id(),
            what,
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&here);
        std::fs::create_dir_all(&here).expect("a corner");
        here
    }

    fn changed(here: &Path, name: &str, old: &str, new: &str) -> String {
        let raw = format!(
            "{{\"path\":\"{}\",\"edits\":[{{\"old_string\":{},\"new_string\":{}}}]}}",
            name,
            serde_json::json!(old),
            serde_json::json!(new)
        );
        let made = edit_room(here, &raw, true);
        assert!(made.ok, "{}", made.output);
        std::fs::read_to_string(here.join(name)).expect("read back")
    }

    // A file that ends its lines in two ways keeps both of them: the edit puts its text where
    // it was set to and leaves the rest of the file as it was, byte for byte.
    #[test]
    fn a_file_of_two_kinds_of_lines_keeps_both() {
        let here = corner("mixed");
        std::fs::write(here.join("mixed.txt"), "one\r\ntwo\nthree\r\n").expect("write");
        let after = changed(&here, "mixed.txt", "two\n", "TWO\n");
        assert_eq!(after, "one\r\nTWO\nthree\r\n");
    }

    // A file that ends every line the Windows way has its new text ended that way too, so the
    // edit does not put a line of the other type in the middle of it.
    #[test]
    fn a_file_of_windows_lines_writes_its_new_words_the_same_way() {
        let here = corner("crlf");
        std::fs::write(here.join("crlf.txt"), "one\r\ntwo\r\n").expect("write");
        let after = changed(&here, "crlf.txt", "two\r\n", "TWO\nX\r\n");
        assert_eq!(after, "one\r\nTWO\r\nX\r\n");
    }

    // A file of no markers of the Windows type is written as it was read.
    #[test]
    fn a_file_of_plain_lines_is_written_as_it_stood() {
        let here = corner("plain");
        std::fs::write(here.join("plain.txt"), "one\ntwo\n").expect("write");
        let after = changed(&here, "plain.txt", "two", "TWO");
        assert_eq!(after, "one\nTWO\n");
    }

    // The marker of a byte order at the start of a file is there after an edit as it was before
    // it.
    #[test]
    fn a_file_with_a_mark_at_its_front_keeps_it() {
        let here = corner("bom");
        std::fs::write(here.join("bom.txt"), "\u{feff}one\ntwo\n").expect("write");
        let after = changed(&here, "bom.txt", "two", "TWO");
        assert_eq!(after, "\u{feff}one\nTWO\n");
    }
}

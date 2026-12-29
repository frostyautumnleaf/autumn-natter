//! Chats that are never saved.
//!
//! The text of a temporary chat is in memory alone. What its tools need on the disk while it is open -
//! the folder it works in, the attachments, the plan, what an answer changed - is removed when it is
//! closed or the program ends. The ids of the open ones are kept in a small file, so the program can
//! remove these things at its next start when it was ended by force.
//!
//! The server of the model writes every request into its log, words and all, for the Logs tab. The parts
//! of the log that come from a temporary chat are noted, and cut out of the file when it is closed.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::store::Chat;
use crate::{config, logs, proglog};

// The file of this run. It stays locked while the program runs, which is how another start of the
// program tells it from one that was left behind.
static MINE: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

fn folder() -> PathBuf {
    config::paths().data.join("temporary")
}

// What the file of a run holds.
#[derive(Default, Serialize, Deserialize)]
struct Left {
    open: Vec<String>,
    logs: Vec<Part>,
}

/// A part of a log that a temporary chat wrote. Without an end it goes on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Part {
    chat: String,
    log: PathBuf,
    from: u64,
    to: Option<u64>,
}

#[derive(Default)]
struct Heard {
    open: Vec<String>,
    parts: Vec<Part>,
    // The temporary chats that are being answered, one entry for each turn, and how many turns of
    // others there are.
    ours: Vec<String>,
    others: usize,
    // Where the server listens, and how many slots it has.
    server: Option<(String, usize)>,
}

static HEARD: Mutex<Heard> = Mutex::new(Heard { open: Vec::new(), parts: Vec::new(), ours: Vec::new(), others: 0, server: None });

// The lines of an answer that is done are still on their way into the log for a moment.
const LAST_LINES: Duration = Duration::from_millis(700);

/// Write down which temporary chats are open.
pub fn note(open: &[String]) {
    let Ok(mut heard) = HEARD.lock() else { return };
    heard.open = open.to_vec();
    write_down(&heard);
}

fn write_down(heard: &Heard) {
    let Ok(mut mine) = MINE.lock() else { return };
    let place = folder().join(format!("{}.json", std::process::id()));
    let empty = heard.open.is_empty() && heard.parts.is_empty();
    if empty || mine.as_ref().is_some_and(|(held, _)| *held != place) {
        if let Some((held, file)) = mine.take() {
            drop(file);
            let _ = fs::remove_file(held);
        }
    }
    if empty {
        return;
    }
    if mine.is_none() {
        let _ = fs::create_dir_all(folder());
        *mine = File::create(&place).ok().filter(|file| file.try_lock().is_ok()).map(|file| (place, file));
    }
    let left = Left { open: heard.open.clone(), logs: heard.parts.clone() };
    if let (Some((_, file)), Ok(text)) = (mine.as_mut(), serde_json::to_string(&left)) {
        let _ = file.set_len(0).and_then(|_| file.rewind()).and_then(|_| file.write_all(text.as_bytes()));
    }
}

fn log_now() -> Option<(PathBuf, u64)> {
    let name = logs::current(logs::Kind::Server);
    let place = (!name.is_empty()).then(|| logs::dir().join(name))?;
    let length = fs::metadata(&place).ok()?.len();
    Some((place, length))
}

/// A turn begins. `chat` is the temporary chat it belongs to, or nothing for a chat that is kept. What
/// is written from now on belongs to the temporary chat until a turn of another one begins: the server
/// is also asked between two turns, how long the text in the composer is for one.
pub fn turn_begins(chat: Option<&str>) {
    let Ok(mut heard) = HEARD.lock() else { return };
    let now = log_now();
    let Some(chat) = chat else {
        heard.others += 1;
        heard.close_quiet(now);
        return;
    };
    heard.ours.push(chat.to_string());
    heard.open_parts(now);
}

/// The server of the model was started, often by the first message of a chat: from here on its new log
/// holds words of the chats that are being answered.
pub fn server_started(url: &str, slots: usize) {
    if let Ok(mut heard) = HEARD.lock() {
        heard.server = Some((url.to_string(), slots));
        heard.open_parts(log_now());
    }
}

/// The turn is over.
pub fn turn_ends(chat: Option<&str>) {
    let Ok(mut heard) = HEARD.lock() else { return };
    let Some(chat) = chat else {
        heard.others = heard.others.saturating_sub(1);
        return;
    };
    if let Some(at) = heard.ours.iter().position(|one| one == chat) {
        heard.ours.swap_remove(at);
    }
    if heard.others > 0 {
        // Another chat is being answered beside it, and the log is its own from here.
        std::thread::spawn(|| {
            std::thread::sleep(LAST_LINES);
            if let Ok(mut heard) = HEARD.lock() {
                if heard.others > 0 {
                    heard.close_quiet(log_now());
                }
            }
        });
    }
}

impl Heard {
    // Every temporary chat that is being answered has a part of this log that is open.
    fn open_parts(&mut self, now: Option<(PathBuf, u64)>) {
        let Some((log, from)) = now else { return };
        for chat in &self.ours {
            if !self.parts.iter().any(|one| one.chat == *chat && one.log == log && one.to.is_none()) {
                self.parts.push(Part { chat: chat.clone(), log: log.clone(), from, to: None });
            }
        }
        write_down(self);
    }

    // The parts of the chats that are not being answered end here.
    fn close_quiet(&mut self, now: Option<(PathBuf, u64)>) {
        let ours = std::mem::take(&mut self.ours);
        let mut any = false;
        for part in self.parts.iter_mut().filter(|one| one.to.is_none() && !ours.contains(&one.chat)) {
            let end = now.as_ref().filter(|(log, _)| *log == part.log).map(|(_, length)| *length);
            part.to = end.or_else(|| fs::metadata(&part.log).ok().map(|about| about.len()));
            any = true;
        }
        self.ours = ours;
        if any {
            write_down(self);
        }
    }

    // Cut what a chat wrote out of the logs. The parts of others are moved with what stands before them.
    fn cut(&mut self, chat: &str) {
        self.cut_only(chat);
        write_down(self);
    }

    fn cut_only(&mut self, chat: &str) {
        let (mine, mut rest): (Vec<Part>, Vec<Part>) = std::mem::take(&mut self.parts).into_iter().partition(|one| one.chat == chat);
        let mut logs: Vec<PathBuf> = mine.iter().map(|one| one.log.clone()).collect();
        logs.sort();
        logs.dedup();
        for log in logs {
            let mut spans: Vec<(u64, u64)> = mine.iter().filter(|one| one.log == log).map(|one| (one.from, one.to.unwrap_or(u64::MAX))).collect();
            let first = spans.iter().map(|one| one.0).min().unwrap_or_default();
            spans.extend(echoes(&log, first).unwrap_or_default());
            let spans = joined(spans);
            match cut_file(&log, &spans) {
                Ok(()) => {
                    let gone = |at: u64| spans.iter().map(|(from, to)| at.min(*to).saturating_sub(*from)).sum::<u64>();
                    for one in rest.iter_mut().filter(|one| one.log == log) {
                        one.from -= gone(one.from);
                        one.to = one.to.map(|to| to - gone(to));
                    }
                }
                Err(problem) if log.exists() => {
                    proglog::note(proglog::STORE, &format!("what a temporary chat wrote into the log of the server is still there: {problem}"));
                }
                Err(_) => {}
            }
        }
        self.parts = rest;
    }
}

// When a slot of the server is given a request, it writes down what the slot held before, with every word
// of it. Such a line can stand in the turn of another chat, so all of them behind the first word of the
// temporary chat go.
fn echoes(log: &Path, first: u64) -> std::io::Result<Vec<(u64, u64)>> {
    let mut file = File::open(log)?;
    file.seek(SeekFrom::Start(first))?;
    let mut reader = BufReader::with_capacity(1 << 20, file);
    let (mut at, mut line, mut out) = (first, Vec::new(), Vec::new());
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line)? as u64;
        if length == 0 {
            return Ok(out);
        }
        let head = String::from_utf8_lossy(&line[..line.len().min(200)]);
        if head.contains("launching slot") {
            out.push((at, at + length));
        }
        at += length;
    }
}

// The server still has the last conversation of a slot in its memory. A request of one letter puts
// another in its place.
fn wash(server: &Option<(String, usize)>, others: &[usize]) {
    let Some((url, slots)) = server else { return };
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(2)).timeout_read(Duration::from_secs(60)).build();
    for slot in (0..*slots).filter(|slot| !others.contains(slot)) {
        let body = serde_json::json!({ "prompt": ".", "n_predict": 1, "cache_prompt": false, "id_slot": slot });
        let _ = agent.post(&format!("{url}/completion")).send_json(&body);
    }
}

// The spans in their order, those that touch as one.
fn joined(mut spans: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    spans.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

// Take spans out of a file the server may be writing to: what stands behind them moves up. The server
// writes to the end the file has, wherever that is, and what it adds meanwhile is moved as well.
fn cut_file(place: &Path, spans: &[(u64, u64)]) -> std::io::Result<()> {
    let mut from = File::open(place)?;
    let mut into = File::options().write(true).open(place)?;
    let Some((mut end, _)) = spans.first().copied() else { return Ok(()) };
    if from.metadata()?.len() <= end {
        return Ok(());
    }
    into.seek(SeekFrom::Start(end))?;
    let mut buffer = vec![0u8; 1 << 20];
    for (at, (_, to)) in spans.iter().enumerate() {
        let next = spans.get(at + 1).map_or(u64::MAX, |one| one.0);
        if *to >= next || *to == u64::MAX {
            continue;
        }
        from.seek(SeekFrom::Start(*to))?;
        let mut left = next - to;
        while left > 0 {
            let most = buffer.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let got = from.read(&mut buffer[..most])?;
            if got == 0 {
                break;
            }
            into.write_all(&buffer[..got])?;
            (left, end) = (left - got as u64, end + got as u64);
        }
    }
    into.set_len(end)
}

/// Remove what the closed chats wrote into the logs, now. For the end of the program.
pub fn finish() {
    let Ok(mut heard) = HEARD.lock() else { return };
    heard.open.clear();
    let mut chats: Vec<String> = heard.parts.iter().map(|one| one.chat.clone()).collect();
    chats.sort();
    chats.dedup();
    for chat in chats {
        heard.cut(&chat);
    }
    write_down(&heard);
}

/// Remove what is left on the disk of one that is closed. `shelf` is where its attachments are, and
/// `others` are the slots of the server that hold the conversations of other chats.
pub fn clear(chat: &Chat, shelf: &Path, others: &[usize]) {
    if !chat.meta.temporary {
        return;
    }
    crate::attach::remove_at(shelf, &chat.attachment_ids());
    clear_id(&chat.meta.id, chat.meta.repo_id.is_empty());
    let id = chat.meta.id.clone();
    if HEARD.lock().is_ok_and(|heard| heard.parts.iter().any(|one| one.chat == id)) {
        let others = others.to_vec();
        std::thread::spawn(move || {
            let server = HEARD.lock().ok().and_then(|heard| heard.server.clone());
            wash(&server, &others);
            std::thread::sleep(LAST_LINES);
            if let Ok(mut heard) = HEARD.lock() {
                heard.cut(&id);
            }
        });
    }
}

fn clear_id(id: &str, own_folder: bool) {
    // The id is a name this program made; one that could lead anywhere else is not followed.
    if id.is_empty() || !id.chars().all(|one| one.is_ascii_alphanumeric()) {
        return;
    }
    crate::planning::drop_plan(id);
    crate::changes::drop_chat(id);
    if own_folder {
        let _ = fs::remove_dir_all(config::paths().data.join("work").join(id));
    }
}

/// Remove what runs that were ended by force have left.
pub fn clear_leftovers() {
    for one in fs::read_dir(folder()).into_iter().flatten().flatten() {
        let place = one.path();
        // The file of a run that is still there is locked.
        if !File::open(&place).is_ok_and(|file| file.try_lock().is_ok()) {
            continue;
        }
        let text = fs::read_to_string(&place).unwrap_or_default();
        let left: Left = serde_json::from_str(&text).unwrap_or_default();
        for id in &left.open {
            clear_id(id, true);
        }
        let mut heard = Heard { parts: left.logs, ..Heard::default() };
        let mut chats: Vec<String> = heard.parts.iter().map(|one| one.chat.clone()).collect();
        chats.sort();
        chats.dedup();
        for chat in chats {
            heard.cut_only(&chat);
        }
        let _ = fs::remove_file(place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_temporary_chat_wrote_is_cut_out_of_a_log() {
        let place = std::env::temp_dir().join(format!("natter-cut-{}.log", std::process::id()));
        let write = |words: &str| {
            use std::io::Write;
            File::options().create(true).append(true).open(&place).unwrap().write_all(words.as_bytes()).unwrap();
        };
        let _ = fs::remove_file(&place);
        write("start. SECRET one. kept. SECRET two. end.");
        let part = |chat: &str, from: u64, to: Option<u64>| Part { chat: chat.into(), log: place.clone(), from, to };
        let mut heard = Heard {
            parts: vec![part("a", 25, Some(37)), part("a", 7, Some(19)), part("b", 19, Some(25)), part("b", 37, None)],
            ..Heard::default()
        };
        heard.cut_only("a");
        assert_eq!(fs::read_to_string(&place).unwrap(), "start. kept. end.");
        assert_eq!(heard.parts, [part("b", 7, Some(13)), part("b", 13, None)]);
        // The one that is written to goes on at the end the file has now.
        write(" more.");
        heard.cut_only("b");
        assert_eq!(fs::read_to_string(&place).unwrap(), "start. ");
        assert_eq!(joined(vec![(5, 9), (1, 3), (8, 12), (3, 4)]), [(1, 4), (5, 12)]);
        // What the slot held before is told again in the turn of another chat.
        write("1 I slot launch_slot_: launching slot : {SECRET}\nkept too\n");
        heard.parts = vec![part("d", 6, Some(7))];
        heard.cut_only("d");
        assert_eq!(fs::read_to_string(&place).unwrap(), "start.kept too\n");
        fs::write(&place, "start. ").unwrap();
        // A log that is gone, and one that is shorter than it was.
        cut_file(&place, &[(500, 900)]).unwrap();
        assert_eq!(fs::read_to_string(&place).unwrap(), "start. ");
        fs::remove_file(&place).unwrap();
        heard.parts = vec![part("c", 0, None)];
        heard.cut_only("c");
        assert!(heard.parts.is_empty());
    }
}

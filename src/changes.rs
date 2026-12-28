//! What an answer changed on the disk: the files, how many lines each gained and lost, and the
//! lines themselves, for the block that stands at the end of the answer.
//!
//! A file tool names the one file it writes, so that file is read before the call and after it. A
//! command may write anywhere in the folder of the chat, so the folder is looked over before the
//! call and after it, and the files that differ were changed by the call. What a file held before the
//! answer first changed it is kept until the next message of the user, and every count is made
//! against that: a line written and taken out again in one answer counts for nothing.
//!
//! The counts go with the message of the newest call that changed something. The lines are only
//! wanted when the user opens a file, so they are in a table of their own.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::workspace::{self, Line};
use crate::{config, db, editfile, proglog};

// The most entries of a folder that are looked over, and the longest the first look may take. A
// folder that is larger or slower is not compared: only the file tools are counted there.
const MOST_WALKED: usize = 40_000;
const LONGEST_WALK: Duration = Duration::from_millis(1500);
// The longest file that is compared, and the most that is held of a folder.
const MOST_ONE: u64 = 2 * 1024 * 1024;
const MOST_HELD: usize = 64 * 1024 * 1024;
const LONGEST_READ: Duration = Duration::from_millis(2000);
// The most lines of either side of a comparison.
const MOST_COMPARED: usize = 20_000;
// The most files one call is followed over, and the most that are named in a chat.
const MOST_CHANGED: usize = 3000;
const MOST_NAMED: usize = 300;
// How much of the lines is kept: of one file, of one line, and of one answer.
const MOST_LINES: usize = 1200;
const MOST_LETTERS: usize = 600;
const MOST_KEPT: usize = 600 * 1024;

// Folders that hold what was built, fetched or put aside by a program, wherever they are.
const SKIPPED: [&str; 14] = [
    ".git", "node_modules", "target", "__pycache__", ".venv", "venv", ".local", ".cache", ".npm",
    ".cargo", ".rustup", crate::attach::FOLDER, crate::rag::FOLDER,
    // The versions of the boards of a design.
    crate::mockup::BEFORE,
];
// What the sandbox and the programs in it write at the top of the folder, which is their home.
const SKIPPED_AT_TOP: [&str; 7] =
    ["tmp", ".bash_history", ".python_history", ".lesshst", ".viminfo", ".wget-hsts", ".pki"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Edited,
    New,
    Deleted,
}

/// One changed file. The path is relative to the folder of the chat, or whole when the file is
/// outside it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub what: What,
    #[serde(default)]
    pub add: usize,
    #[serde(default)]
    pub cut: usize,
    // True of a file with no lines to count: an image, or a file too long to compare.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

/// Everything one answer changed. The totals are of all the files, also of those not named.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Set {
    pub id: String,
    pub files: Vec<File>,
    #[serde(default)]
    pub more: usize,
    pub add: usize,
    pub cut: usize,
}

/// What a call may write to.
#[derive(Debug, PartialEq, Eq)]
pub enum Touch {
    File(PathBuf),
    Folder,
}

/// What the call named may change, or nothing for a call that changes no file.
pub fn touch_of(name: &str, arguments: &str, workdir: &Path, in_room: bool) -> Option<Touch> {
    match name {
        editfile::EDIT_NAME | editfile::CREATE_NAME => {
            editfile::place_kept(workdir, &editfile::file_of(arguments), in_room).ok().map(Touch::File)
        }
        crate::tools::TOOL_NAME | "browser_edit_file" => Some(Touch::Folder),
        name if crate::mcp::is_tool(name)
            || crate::media::is_tool(name)
            || crate::mockup::is_tool(name)
            || crate::subchat::is_main_tool(name)
            || crate::orchestra::is_tool(name) => Some(Touch::Folder),
        _ => None,
    }
}

// What a file held at one moment.
#[derive(Clone, Debug)]
enum Held {
    Nothing,
    Text(String),
    // Not text, or too long to read. The mark tells two of them apart, when the file was read.
    Other(Option<u64>),
}

impl Held {
    fn same(&self, other: &Held) -> bool {
        match (self, other) {
            (Held::Nothing, Held::Nothing) => true,
            (Held::Text(a), Held::Text(b)) => a == b,
            (Held::Other(Some(a)), Held::Other(Some(b))) => a == b,
            _ => false,
        }
    }
    fn size(&self) -> usize {
        if let Held::Text(text) = self { text.len() } else { 0 }
    }
}

fn held_of(bytes: Vec<u8>) -> Held {
    if bytes.contains(&0) {
        let mut mark = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut mark);
        return Held::Other(Some(mark.finish()));
    }
    Held::Text(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(odd) => String::from_utf8_lossy(odd.as_bytes()).into_owned(),
    })
}

fn read_now(path: &Path) -> Held {
    let Ok(about) = fs::symlink_metadata(path) else { return Held::Nothing };
    if !about.is_file() || about.len() > MOST_ONE {
        return Held::Other(None);
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(MOST_ONE + 1).read_to_end(&mut bytes));
    if read.is_err() { Held::Other(None) } else { held_of(bytes) }
}

// What the disk says of a file without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stat {
    size: u64,
    written: (u64, u32),
    // When the file was last touched in any way, where the system keeps it: a program may set the
    // time of writing back.
    touched: (i64, i64),
}

fn moment(when: std::io::Result<SystemTime>) -> (u64, u32) {
    when.ok()
        .and_then(|when| when.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|since| (since.as_secs(), since.subsec_nanos()))
        .unwrap_or_default()
}

impl Stat {
    fn of(about: &fs::Metadata) -> Stat {
        #[cfg(unix)]
        let touched = {
            use std::os::unix::fs::MetadataExt;
            (about.ctime(), about.ctime_nsec())
        };
        #[cfg(not(unix))]
        let touched = (0, 0);
        Stat { size: about.len(), written: moment(about.modified()), touched }
    }
}

// Every file of the folder that is somebody's work, by its path from the top. Nothing when the
// folder is too large. Links are not followed.
fn walk(root: &Path, git: bool, until: Option<Instant>) -> Option<HashMap<PathBuf, Stat>> {
    let mut out = HashMap::new();
    let mut waiting = vec![PathBuf::new()];
    let mut walked = 0usize;
    while let Some(folder) = waiting.pop() {
        let top = folder.as_os_str().is_empty();
        let Ok(read) = fs::read_dir(root.join(&folder)) else { continue };
        for entry in read.flatten() {
            walked += 1;
            if walked > MOST_WALKED || (walked % 256 == 0 && until.is_some_and(|until| Instant::now() > until)) {
                return None;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let word = name.to_string_lossy();
            if SKIPPED.contains(&word.as_ref())
                || (top && (SKIPPED_AT_TOP.contains(&word.as_ref()) || (!git && word == ".config")))
            {
                continue;
            }
            if kind.is_dir() {
                waiting.push(folder.join(&name));
            } else if kind.is_file() {
                if let Ok(about) = entry.metadata() {
                    out.insert(folder.join(&name), Stat::of(&about));
                }
            }
        }
    }
    Some(out)
}

// ---- git, which says what is ignored, and holds what an unchanged file was

// Ask git with `given` on its input. Both 0 and 1 are answers: 1 says that nothing was found.
fn git(root: &Path, args: &[&str], given: Vec<u8>) -> Option<Vec<u8>> {
    let mut child = workspace::git_command(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    // Git answers while it reads, so the two go on at the same time.
    let writer = std::thread::spawn(move || { let _ = input.write_all(&given); });
    let made = child.wait_with_output().ok()?;
    let _ = writer.join();
    matches!(made.status.code(), Some(0 | 1)).then_some(made.stdout)
}

fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

// Those of the paths the repository ignores.
fn ignored(root: &Path, paths: &[PathBuf]) -> HashSet<PathBuf> {
    let given: Vec<u8> = paths.iter().flat_map(|path| format!("{}\0", slashed(path)).into_bytes()).collect();
    git(root, &["check-ignore", "-z", "--stdin"], given)
        .map(|said| {
            said.split(|byte| *byte == 0)
                .filter(|one| !one.is_empty())
                .map(|one| PathBuf::from(String::from_utf8_lossy(one).into_owned()))
                .collect()
        })
        .unwrap_or_default()
}

// The files that are as git last saw them, each with the name of its contents in the repository.
// They need not be read before a command: git still has them when the command has changed them.
fn untouched(root: &Path, stats: &HashMap<PathBuf, Stat>) -> HashMap<PathBuf, String> {
    let mut out = HashMap::new();
    let Some(place) = git(root, &["rev-parse", "--git-path", "index"], Vec::new()) else { return out };
    let index = root.join(String::from_utf8_lossy(&place).trim_end());
    let Ok(about) = fs::metadata(index) else { return out };
    let kept = moment(about.modified());
    let Some(said) = git(root, &["ls-files", "-s", "-z", "--debug"], Vec::new()) else { return out };
    // One file: `100644 <name> 0<tab><path>`, a zero, and five lines about it.
    let mut before: Option<(PathBuf, String)> = None;
    for piece in said.split(|byte| *byte == 0) {
        let piece = String::from_utf8_lossy(piece);
        let head = if let Some((path, name)) = before.take() {
            let mut lines = piece.splitn(6, '\n');
            let about: Vec<&str> = lines.by_ref().take(5).collect();
            let number = |line: usize, word: &str| {
                about.get(line)?.trim().strip_prefix(word)?.split('\t').next().map(str::trim)
            };
            let written = number(1, "mtime:")
                .and_then(|one| one.split_once(':'))
                .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u32>().ok()?)));
            let size = number(4, "size:").and_then(|one| one.parse::<u64>().ok());
            if let (Some(written), Some(size), Some(stat)) = (written, size, stats.get(&path)) {
                // A file written in the moment the index was could have changed unseen.
                let same = stat.size == size
                    && stat.written.0 == written.0
                    && (written.1 == 0 || written.1 == stat.written.1);
                if same && (written.0 < kept.0 || (written.1 != 0 && written < kept)) {
                    out.insert(path, name);
                }
            }
            lines.next().unwrap_or_default().to_string()
        } else {
            piece.into_owned()
        };
        if let Some((about, path)) = head.split_once('\t') {
            let mut words = about.split(' ');
            if let (Some("100644" | "100755"), Some(name), Some("0")) = (words.next(), words.next(), words.next()) {
                before = Some((PathBuf::from(path), name.to_string()));
            } else {
                before = Some((PathBuf::new(), String::new()));
            }
        }
    }
    out
}

// The contents git has under these names.
fn contents(root: &Path, names: &[String]) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    if names.is_empty() {
        return out;
    }
    let given = names.iter().flat_map(|name| format!("{name}\n").into_bytes()).collect();
    let Some(said) = git(root, &["cat-file", "--batch"], given) else { return out };
    let mut rest = said.as_slice();
    while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let words: Vec<&str> = head.split(' ').collect();
        let (Some(name), Some(size)) = (words.first(), words.get(2).and_then(|one| one.parse::<usize>().ok())) else {
            continue;
        };
        if size > rest.len() {
            break;
        }
        out.insert(name.to_string(), rest[..size].to_vec());
        rest = &rest[(size + 1).min(rest.len())..];
    }
    out
}

// ---- the watch over one answer

// The folder as it was when it was last looked over.
struct Folder {
    git: bool,
    stats: HashMap<PathBuf, Stat>,
    untouched: HashMap<PathBuf, String>,
    texts: HashMap<PathBuf, Held>,
    bytes: usize,
}

impl Folder {
    fn new(root: &Path) -> Option<Folder> {
        let began = Instant::now();
        let top = git(root, &["rev-parse", "--show-toplevel"], Vec::new()).is_some_and(|said| !said.is_empty());
        // A folder that lies ignored in a repository around it is no part of that repository.
        let around = top && git(root, &["check-ignore", "."], Vec::new()).is_some_and(|said| !said.is_empty());
        let git = top && !around;
        let stats = walk(root, git, Some(began + LONGEST_WALK))?;
        let untouched = if git { untouched(root, &stats) } else { HashMap::new() };
        let mut made = Folder { git, stats: HashMap::new(), untouched, texts: HashMap::new(), bytes: 0 };
        let until = Instant::now() + LONGEST_READ;
        for (path, stat) in &stats {
            if !made.untouched.contains_key(path) {
                made.keep(root, path, stat, Some(until));
            }
        }
        made.stats = stats;
        Some(made)
    }

    // Hold what a file has in it, as far as there is room and time.
    fn keep(&mut self, root: &Path, path: &Path, stat: &Stat, until: Option<Instant>) {
        self.let_go(path);
        let room = self.bytes + stat.size as usize <= MOST_HELD && until.is_none_or(|until| Instant::now() < until);
        let held = if room { read_now(&root.join(path)) } else { Held::Other(None) };
        self.bytes += held.size();
        self.texts.insert(path.to_path_buf(), held);
    }

    fn let_go(&mut self, path: &Path) {
        self.untouched.remove(path);
        if let Some(old) = self.texts.remove(path) {
            self.bytes -= old.size();
        }
    }

    // The files that are not as they were, and the folder as it is now.
    fn moved(&self, now: &HashMap<PathBuf, Stat>) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = now
            .iter()
            .filter(|(path, stat)| self.stats.get(*path) != Some(stat))
            .map(|(path, _)| path.clone())
            .chain(self.stats.keys().filter(|path| !now.contains_key(*path)).cloned())
            .collect();
        out.sort();
        out
    }

    fn settle(&mut self, root: &Path, now: HashMap<PathBuf, Stat>, moved: &[PathBuf]) {
        for path in moved {
            match now.get(path) {
                Some(stat) => self.keep(root, path, stat, None),
                None => self.let_go(path),
            }
        }
        self.stats = now;
    }
}

// The comparison of one file, kept until the file changes again.
struct Compared {
    stat: Option<Stat>,
    file: Option<File>,
    letters: usize,
}

struct Watch {
    id: String,
    root: PathBuf,
    // Every file the answer changed, with what it held before the first change.
    first: BTreeMap<PathBuf, Held>,
    compared: HashMap<PathBuf, Compared>,
    folder: Option<Folder>,
    // The folder is too large to be looked over.
    vast: bool,
    // The file a call of a file tool is about to write, as it was.
    pending: Option<(PathBuf, Held)>,
}

static WATCHES: LazyLock<Mutex<HashMap<String, Arc<Mutex<Watch>>>>> = LazyLock::new(Default::default);

fn watch_of(chat: &str, workdir: &Path) -> Option<Arc<Mutex<Watch>>> {
    let root = workdir.canonicalize().ok()?;
    let mut all = WATCHES.lock().ok()?;
    let fresh = |root: PathBuf| {
        Arc::new(Mutex::new(Watch {
            id: crate::store::new_id(),
            root,
            first: BTreeMap::new(),
            compared: HashMap::new(),
            folder: None,
            vast: false,
            pending: None,
        }))
    };
    let held = all.entry(chat.to_string()).or_insert_with(|| fresh(root.clone()));
    // A chat that was moved to another repository in between begins again there.
    if held.lock().is_ok_and(|one| one.root != root) {
        *held = fresh(root);
    }
    Some(held.clone())
}

/// Look at what the call may change, before it runs. `whole` is for a chat whose files others
/// write for it all the while: what changed since the last look is its own too.
pub fn before(chat: &str, workdir: &Path, touch: &Touch, whole: bool) {
    let Some(watch) = watch_of(chat, workdir) else { return };
    let Ok(mut watch) = watch.lock() else { return };
    let watch = &mut *watch;
    match touch {
        Touch::File(path) => watch.pending = Some((path.clone(), read_now(path))),
        Touch::Folder if watch.vast => {}
        Touch::Folder => match &mut watch.folder {
            None => {
                watch.folder = Folder::new(&watch.root);
                if watch.folder.is_none() {
                    watch.vast = true;
                    proglog::note(proglog::FOLDERS, &format!("{} is too large to follow what commands change in it", watch.root.display()));
                }
            }
            Some(_) if whole => {}
            Some(folder) => match walk(&watch.root, folder.git, None) {
                Some(now) => {
                    let moved = folder.moved(&now);
                    folder.settle(&watch.root, now, &moved);
                }
                None => {
                    watch.folder = None;
                    watch.vast = true;
                }
            },
        },
    }
}

/// Look again after the call. All the answer changed so far returns when this call changed
/// something, and nothing when it did not.
pub fn after(chat: &str, workdir: &Path, touch: &Touch) -> Option<Set> {
    let watch = watch_of(chat, workdir)?;
    let mut watch = watch.lock().ok()?;
    let watch = &mut *watch;
    let mut changed = false;
    match touch {
        Touch::File(_) => {
            let (path, was) = watch.pending.take()?;
            if !was.same(&read_now(&path)) {
                watch.first.entry(path).or_insert(was);
                changed = true;
            }
        }
        Touch::Folder => {
            let folder = watch.folder.as_mut()?;
            let Some(now) = walk(&watch.root, folder.git, None) else {
                watch.folder = None;
                watch.vast = true;
                return None;
            };
            let moved = folder.moved(&now);
            let skip = if folder.git && !moved.is_empty() { ignored(&watch.root, &moved) } else { HashSet::new() };
            let wanted: Vec<&PathBuf> = moved.iter().filter(|path| !skip.contains(*path)).take(MOST_CHANGED).collect();
            let names: Vec<String> = wanted.iter().filter_map(|path| folder.untouched.get(*path).cloned()).collect();
            let blobs = contents(&watch.root, &names);
            for path in wanted {
                let was = match (folder.stats.get(path), folder.untouched.get(path)) {
                    (None, _) => Held::Nothing,
                    // Contents of another length went through a filter on their way to the disk.
                    (Some(stat), Some(name)) => match blobs.get(name) {
                        Some(bytes) if bytes.len() as u64 == stat.size && stat.size <= MOST_ONE => held_of(bytes.clone()),
                        _ => Held::Other(None),
                    },
                    (Some(_), None) => folder.texts.get(path).cloned().unwrap_or(Held::Other(None)),
                };
                let whole = watch.root.join(path);
                if !was.same(&read_now(&whole)) {
                    watch.first.entry(whole).or_insert(was);
                    changed = true;
                }
            }
            folder.settle(&watch.root, now, &moved);
        }
    }
    changed.then(|| watch.set(chat))
}

impl Watch {
    // All that was changed, compared with what was there before the answer.
    fn set(&mut self, chat: &str) -> Set {
        let mut rows: Vec<(String, Option<String>)> = Vec::new();
        for (path, was) in &self.first {
            let stat = fs::symlink_metadata(path).ok().map(|about| Stat::of(&about));
            if self.compared.get(path).is_some_and(|one| one.stat == stat) {
                continue;
            }
            let name = slashed(path.strip_prefix(&self.root).unwrap_or(path));
            let kept: usize = self.compared.iter().filter(|(one, _)| *one != path).map(|(_, one)| one.letters).sum();
            let made = compare(&name, was, &read_now(path));
            let words = made.as_ref().map(|(_, lines)| kept_lines(lines, MOST_KEPT.saturating_sub(kept)));
            self.compared.insert(path.clone(), Compared {
                stat,
                file: made.map(|(file, _)| file),
                letters: words.as_ref().map_or(0, String::len),
            });
            rows.push((name, words));
        }
        if let Err(problem) = write_rows(chat, &self.id, &rows) {
            proglog::note(proglog::STORE, &format!("the changed lines of an answer are not kept: {problem}"));
        }
        let mut files: Vec<File> = self.compared.values().filter_map(|one| one.file.clone()).collect();
        // The file with the most changes first.
        files.sort_by(|a, b| (b.add + b.cut).cmp(&(a.add + a.cut)).then_with(|| a.path.cmp(&b.path)));
        let (add, cut) = files.iter().fold((0, 0), |(add, cut), one| (add + one.add, cut + one.cut));
        let more = files.len().saturating_sub(MOST_NAMED);
        files.truncate(MOST_NAMED);
        Set { id: self.id.clone(), files, more, add, cut }
    }
}

// One file before and after. Nothing when it is as it was.
fn compare(name: &str, was: &Held, now: &Held) -> Option<(File, Vec<Line>)> {
    if was.same(now) {
        return None;
    }
    let what = match (was, now) {
        (Held::Nothing, _) => What::New,
        (_, Held::Nothing) => What::Deleted,
        _ => What::Edited,
    };
    let text = |held: &Held| match held {
        Held::Nothing => Some(String::new()),
        Held::Text(text) => Some(text.clone()),
        Held::Other(_) => None,
    };
    let mut file = File { path: name.to_string(), what, add: 0, cut: 0, plain: true };
    let (Some(old), Some(new)) = (text(was), text(now)) else { return Some((file, Vec::new())) };
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    if old.len() > MOST_COMPARED || new.len() > MOST_COMPARED {
        return Some((file, Vec::new()));
    }
    let lines = workspace::compare(&old, &new);
    file.add = lines.iter().filter(|line| line.kind == '+').count();
    file.cut = lines.iter().filter(|line| line.kind == '-').count();
    // Only the ends of the lines changed, or the file is empty.
    file.plain = file.add + file.cut == 0;
    Some((file, workspace::about_changes(lines)))
}

// The lines as they are kept and given to the page, and how many changed ones did not fit.
fn kept_lines(lines: &[Line], room: usize) -> String {
    let mut out: Vec<Value> = Vec::new();
    let mut letters = 0usize;
    let mut left = 0usize;
    for line in lines {
        let changed = matches!(line.kind, '+' | '-');
        if out.len() >= MOST_LINES || letters > room || left > 0 {
            left += usize::from(changed);
            continue;
        }
        let mut text: String = line.text.chars().take(MOST_LETTERS).collect();
        if text.len() < line.text.len() {
            text.push('\u{2026}');
        }
        letters += text.len() + 24;
        out.push(json!([line.kind.to_string(), line.old, line.new, text]));
    }
    json!({ "lines": out, "left": left }).to_string()
}

// ---- the table of the lines

fn database() -> Result<Arc<db::Db>, String> {
    db::open(&config::paths().data.join(db::CHATS_DB), db::Kind::Chats)
}

fn write_rows(chat: &str, set: &str, rows: &[(String, Option<String>)]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    database()?.write(|conn| {
        for (path, words) in rows {
            match words {
                Some(words) => conn.execute(
                    "INSERT INTO changes (chat_id, set_id, path, lines) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(set_id, path) DO UPDATE SET lines = excluded.lines",
                    params![chat, set, path, words],
                ),
                None => conn.execute("DELETE FROM changes WHERE set_id = ?1 AND path = ?2", params![set, path]),
            }
            .map_err(db::fault)?;
        }
        Ok(())
    })
}

/// The changed lines of one file. `asked` is the id of the set, a line end, and the path.
pub fn lines(chat: &str, asked: &str) -> Value {
    let (set, path) = asked.split_once('\n').unwrap_or_default();
    let found = database().and_then(|database| {
        database.read(|conn| {
            Ok(conn
                .query_row(
                    "SELECT lines FROM changes WHERE chat_id = ?1 AND set_id = ?2 AND path = ?3",
                    params![chat, set, path],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(db::fault)?)
        })
    });
    match found.ok().flatten().and_then(|words| serde_json::from_str::<Value>(&words).ok()) {
        Some(mut made) => {
            made["ok"] = json!(true);
            made
        }
        None => json!({ "ok": false, "status": "The lines of this change were not kept" }),
    }
}

/// A new message of the user, or an answer asked again: what comes now is counted from here. The
/// lines of sets no message of the chat carries any more are let go.
pub fn begin(chat: &str, carried: &[&str]) {
    if let Ok(mut all) = WATCHES.lock() {
        all.remove(chat);
    }
    let gone = database().and_then(|database| {
        database.write(|conn| {
            let sets: Vec<String> = {
                let mut asked = conn.prepare("SELECT DISTINCT set_id FROM changes WHERE chat_id = ?1").map_err(db::fault)?;
                let rows = asked.query_map(params![chat], |row| row.get(0)).map_err(db::fault)?;
                rows.flatten().collect()
            };
            for set in sets.iter().filter(|set| !carried.contains(&set.as_str())) {
                conn.execute("DELETE FROM changes WHERE set_id = ?1", params![set]).map_err(db::fault)?;
            }
            Ok(())
        })
    });
    if let Err(problem) = gone {
        proglog::note(proglog::STORE, &format!("changed lines are not removed: {problem}"));
    }
}

/// The turn is over. What the files held before stays, for an answer may be gone on with; the rest
/// of the folder is read again when that happens.
pub fn rest(chat: &str) {
    let held = WATCHES.lock().ok().and_then(|all| all.get(chat).cloned());
    if let Some(watch) = held {
        if let Ok(mut watch) = watch.lock() {
            watch.folder = None;
            watch.pending = None;
        }
    }
}

/// A chat that is removed takes its lines with it.
pub fn drop_chat(chat: &str) {
    begin(chat, &[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn setup() {
        config::set_data_dir(PathBuf::from("uidata/changes-tests"));
        let _ = config::ensure_dirs();
        crate::migrate::mark_ran(&config::paths().data);
    }

    fn room(name: &str) -> PathBuf {
        let room = std::env::temp_dir().join(format!("natter-changes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(room.join("src")).unwrap();
        room.canonicalize().unwrap()
    }

    // One command of the chat: what stands around `work` in the engine.
    fn command(chat: &str, room: &Path, work: impl FnOnce()) -> Option<Set> {
        before(chat, room, &Touch::Folder, false);
        work();
        after(chat, room, &Touch::Folder)
    }

    fn said(set: &Set) -> Vec<String> {
        set.files.iter().map(|one| format!("{} {:?} +{} -{}", one.path, one.what, one.add, one.cut)).collect()
    }

    fn in_git(room: &Path, args: &[&str]) {
        let made = Command::new("git").arg("-C").arg(room).args(args).output().unwrap();
        assert!(made.status.success(), "{args:?}: {}", String::from_utf8_lossy(&made.stderr));
    }

    fn repository(name: &str) -> PathBuf {
        let room = room(name);
        in_git(&room, &["init", "-q"]);
        for (key, value) in [("user.email", "check@example.com"), ("user.name", "check"), ("commit.gpgsign", "false")] {
            in_git(&room, &["config", key, value]);
        }
        room
    }

    // A file written long enough ago that the index of git can vouch for it.
    fn aged(path: &Path) {
        let then = SystemTime::now() - Duration::from_secs(60);
        fs::File::options().write(true).open(path).unwrap().set_modified(then).unwrap();
    }

    #[test]
    fn a_command_is_followed_in_a_folder_without_git() {
        let _turn = config::test_turn();
        setup();
        let room = room("plain");
        fs::write(room.join("src/a.txt"), "one\ntwo\nthree\n").unwrap();
        fs::write(room.join("old.txt"), "gone\n").unwrap();
        fs::write(room.join("same.txt"), "same\n").unwrap();
        begin("aaaaaaaaa1", &[]);
        let set = command("aaaaaaaaa1", &room, || {
            fs::write(room.join("src/a.txt"), "one\n2\nthree\nfour\n").unwrap();
            fs::write(room.join("b.txt"), "new\nfile\n").unwrap();
            fs::remove_file(room.join("old.txt")).unwrap();
            // Written again with the same contents, and what a program puts aside for itself.
            fs::write(room.join("same.txt"), "same\n").unwrap();
            for one in ["node_modules/x", "tmp", ".cache"] {
                fs::create_dir_all(room.join(one)).unwrap();
                fs::write(room.join(one).join("f.txt"), "x\n").unwrap();
            }
            fs::write(room.join(".bash_history"), "ls\n").unwrap();
        })
        .unwrap();
        assert_eq!(said(&set), ["src/a.txt Edited +2 -1", "b.txt New +2 -0", "old.txt Deleted +0 -1"]);
        assert_eq!((set.add, set.cut, set.more), (4, 2, 0));
        let lines = lines("aaaaaaaaa1", &format!("{}\nsrc/a.txt", set.id));
        assert_eq!(lines["lines"], json!([[" ", 1, 1, "one"], ["-", 2, null, "two"], ["+", null, 2, "2"], [" ", 3, 3, "three"], ["+", null, 4, "four"]]));
        assert_eq!(lines["left"], 0);
        // Another chat is not given them.
        assert_eq!(super::lines("aaaaaaaaa2", &format!("{}\nsrc/a.txt", set.id))["ok"], false);
        assert!(command("aaaaaaaaa1", &room, || {}).is_none(), "nothing changed");
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn everything_is_counted_against_the_start_of_the_answer() {
        let _turn = config::test_turn();
        setup();
        let room = room("whole");
        let chat = "aaaaaaaaa3";
        fs::write(room.join("a.txt"), "one\ntwo\n").unwrap();
        begin(chat, &[]);
        let first = command(chat, &room, || fs::write(room.join("a.txt"), "one\n22\n").unwrap()).unwrap();
        // A file tool, on the same file: the line it takes back counts for nothing.
        let touch = touch_of(editfile::EDIT_NAME, r#"{"path":"a.txt","old_string":"22","new_string":"two\nthree"}"#, &room, true).unwrap();
        assert_eq!(touch, Touch::File(room.join("a.txt")));
        before(chat, &room, &touch, false);
        fs::write(room.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        let second = after(chat, &room, &touch).unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(said(&second), ["a.txt Edited +1 -0"]);
        // What the user changes between two calls is not the answer's.
        fs::write(room.join("mine.txt"), "mine\n").unwrap();
        let third = command(chat, &room, || fs::write(room.join("c.txt"), "c\n").unwrap()).unwrap();
        assert_eq!(said(&third), ["a.txt Edited +1 -0", "c.txt New +1 -0"]);
        // The turn ends, and the answer is gone on with.
        rest(chat);
        let fourth = command(chat, &room, || fs::remove_file(room.join("c.txt")).unwrap()).unwrap();
        assert_eq!((fourth.id.as_str(), said(&fourth)), (first.id.as_str(), vec![String::from("a.txt Edited +1 -0")]));
        // Everything taken back leaves an empty set.
        let last = command(chat, &room, || fs::write(room.join("a.txt"), "one\ntwo\n").unwrap()).unwrap();
        assert_eq!((last.files.len(), last.add, last.cut), (0, 0, 0));
        assert_eq!(lines(chat, &format!("{}\na.txt", first.id))["ok"], false);
        // The next message begins a set of its own, and the lines nobody shows any more go.
        let kept = command(chat, &room, || fs::write(room.join("a.txt"), "x\n").unwrap()).unwrap();
        begin(chat, &[&kept.id]);
        assert_eq!(lines(chat, &format!("{}\na.txt", kept.id))["ok"], true);
        let next = command(chat, &room, || fs::write(room.join("a.txt"), "y\n").unwrap()).unwrap();
        assert_ne!(next.id, first.id);
        assert_eq!(said(&next), ["a.txt Edited +1 -1"]);
        drop_chat(chat);
        assert_eq!(lines(chat, &format!("{}\na.txt", kept.id))["ok"], false);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn a_repository_is_followed_without_reading_what_git_holds() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let _turn = config::test_turn();
        setup();
        let room = repository("git");
        let chat = "aaaaaaaaa4";
        fs::write(room.join(".gitignore"), "*.log\nout/\n").unwrap();
        fs::write(room.join("src/a b.txt"), "one\ntwo\n").unwrap();
        fs::write(room.join("src/gone.txt"), "gone\n").unwrap();
        fs::write(room.join("dirty.txt"), "clean\n").unwrap();
        for one in [".gitignore", "src/a b.txt", "src/gone.txt", "dirty.txt"] {
            aged(&room.join(one));
        }
        in_git(&room, &["add", "."]);
        in_git(&room, &["commit", "-qm", "first"]);
        // Changed by the user before the answer, and not committed.
        fs::write(room.join("dirty.txt"), "clean\nuser\n").unwrap();
        // Helpers a model could have written into the settings of the repository.
        let trap = std::env::temp_dir().join(format!("natter-changes-trap-{}", std::process::id()));
        let helper = format!("touch {}", trap.display());
        for key in ["core.fsmonitor", "filter.trap.clean", "filter.trap.smudge", "diff.external"] {
            in_git(&room, &["config", key, &helper]);
        }
        fs::write(room.join(".git/info/attributes"), "* filter=trap\n").unwrap();

        let stats = walk(&room, true, None).unwrap();
        let mut known: Vec<String> = untouched(&room, &stats).keys().map(|path| slashed(path)).collect();
        known.sort();
        assert_eq!(known, [".gitignore", "src/a b.txt", "src/gone.txt"]);

        begin(chat, &[]);
        let set = command(chat, &room, || {
            fs::write(room.join("src/a b.txt"), "one\n2\n").unwrap();
            fs::remove_file(room.join("src/gone.txt")).unwrap();
            fs::write(room.join("dirty.txt"), "clean\nuser\nmodel\n").unwrap();
            fs::write(room.join("run.log"), "noise\n").unwrap();
            fs::create_dir_all(room.join("out")).unwrap();
            fs::write(room.join("out/made.txt"), "noise\n").unwrap();
        })
        .unwrap();
        assert_eq!(said(&set), ["src/a b.txt Edited +1 -1", "dirty.txt Edited +1 -0", "src/gone.txt Deleted +0 -1"]);
        // A commit changes no file. Going back to an older one does.
        assert!(command(chat, &room, || {
            in_git(&room, &["-c", "core.fsmonitor=false", "-c", "filter.trap.clean=cat", "commit", "-qam", "second"]);
        })
        .is_none());
        assert!(!trap.exists(), "a helper of the repository was run");
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn files_without_lines_are_named_and_long_ones_are_cut() {
        let _turn = config::test_turn();
        setup();
        let room = room("odd");
        let chat = "aaaaaaaaa5";
        fs::write(room.join("same.bin"), [0u8, 1, 2]).unwrap();
        begin(chat, &[]);
        let set = command(chat, &room, || {
            fs::write(room.join("a.png"), [0x89u8, 0, 7]).unwrap();
            fs::write(room.join("same.bin"), [0u8, 1, 2]).unwrap();
            fs::write(room.join("empty.txt"), "").unwrap();
            fs::write(room.join("long.txt"), "line\n".repeat(MOST_LINES + 10)).unwrap();
        })
        .unwrap();
        assert_eq!(said(&set), [format!("long.txt New +{} -0", MOST_LINES + 10), "a.png New +0 -0".into(), "empty.txt New +0 -0".into()]);
        assert!(set.files[1].plain && set.files[2].plain && !set.files[0].plain);
        assert_eq!(lines(chat, &format!("{}\nlong.txt", set.id))["left"], 10);
        drop_chat(chat);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn only_calls_that_may_write_are_followed() {
        let room = room("which");
        let touch = |name: &str| touch_of(name, r#"{"path":"src/new.rs"}"#, &room, true);
        assert_eq!(touch(crate::tools::TOOL_NAME), Some(Touch::Folder));
        assert_eq!(touch(editfile::CREATE_NAME), Some(Touch::File(room.join("src/new.rs"))));
        for name in [crate::search::NAME, crate::rag::NAME, crate::askuser::NAME, crate::progress_list::SHOW_NAME] {
            assert_eq!(touch(name), None, "{name}");
        }
        assert_eq!(touch_of(editfile::EDIT_NAME, r#"{"path":"../out.txt"}"#, &room, true), None);
        let _ = fs::remove_dir_all(&room);
    }
}

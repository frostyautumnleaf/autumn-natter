//! What an answer changed on the disk: the files, how many lines each gained and lost, and the
//! lines themselves, for the block that stands at the end of the answer.
//!
//! A file tool names the one file it writes, so that file is read before the call and after it. A
//! command may write anywhere in the folder of the chat, so the folder is looked over before the
//! call and after it, and the files that differ were changed by the call. What a file held before the
//! answer first changed it is kept until the next message of the user, and every count is made
//! against that: a line written and taken out again in one answer counts for nothing.
//!
//! Where the folder of the chat is too large to be looked over, git is asked what differs instead.
//! A command that runs outside the sandbox may also write past the folder, so the files and folders
//! it names there are looked at in the same way.
//!
//! The counts go with the message of the newest call that changed something. The lines are only
//! wanted when the user opens a file, so they are in a table of their own. What the files held
//! before goes to `crate::undo`, from where the user can take a change back.

use crate::util::Real;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::workspace::{self, Line};
use crate::{config, db, editfile, proglog, undo};

// The most entries of a folder that are looked over, and the longest the first look may take. A
// folder that is larger or slower is not compared: only the file tools are counted there.
const MOST_WALKED: usize = 40_000;
const LONGEST_WALK: Duration = Duration::from_millis(1500);
// The longest file that is compared, and the most that is held of a folder.
const MOST_ONE: u64 = 2 * 1024 * 1024;
const MOST_HELD: usize = 64 * 1024 * 1024;
const LONGEST_READ: Duration = Duration::from_millis(2000);
// What is too large for the memory is put aside on the disk, as far as this goes. A disk that can
// share the blocks of two files takes no room for it, and is not held to the limit.
const MOST_ASIDE: u64 = 384 * 1024 * 1024;
// A folder a command names outside the folder of the chat, and how many such places are followed.
const MOST_WALKED_OUTSIDE: usize = 4000;
const MOST_PLACES: usize = 12;
const MOST_NAMED_FILES: usize = 60;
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
    // The user took this change back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    // What the file held before could not be kept, so the change cannot be taken back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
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
    // The folder, and what the words of the command name besides. `outside` is true of a command
    // that no sandbox keeps in the folder.
    Command { text: String, outside: bool },
}

/// What the call named may change, or nothing for a call that changes no file.
pub fn touch_of(name: &str, arguments: &str, workdir: &Path, in_room: bool) -> Option<Touch> {
    match name {
        editfile::EDIT_NAME | editfile::CREATE_NAME => {
            editfile::place_kept(workdir, &editfile::file_of(arguments), in_room).ok().map(Touch::File)
        }
        crate::tools::TOOL_NAME => {
            Some(Touch::Command { text: crate::tools::parse_arguments(arguments).0, outside: !in_room })
        }
        crate::virtualscreen::NAME if crate::virtualscreen::starts_a_program(arguments) => {
            Some(Touch::Command { text: crate::tools::parse_arguments(arguments).0, outside: !in_room })
        }
        // A program that runs there already may save a file.
        "browser_edit_file" | crate::virtualscreen::NAME | crate::background::NAME | crate::python::NAME => Some(Touch::Folder),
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
pub(crate) enum Held {
    Nothing,
    Bytes(Arc<Vec<u8>>),
    // Too large for the memory, so a copy on the disk holds it.
    Aside(Arc<undo::Aside>),
    // There, and not read.
    Unknown,
}

impl Held {
    // Whether the file at this place still holds this.
    fn same(&self, path: &Path) -> bool {
        match (self, read_now(path)) {
            (Held::Nothing, Held::Nothing) => true,
            (Held::Bytes(a), Held::Bytes(b)) => *a == b,
            (Held::Bytes(_) | Held::Aside(_), Held::Nothing) => false,
            (Held::Aside(copy), _) => undo::same_files(copy.place(), path),
            _ => false,
        }
    }
    fn size(&self) -> usize {
        if let Held::Bytes(bytes) = self { bytes.len() } else { 0 }
    }
    // The text of it, when it is one.
    fn text(&self) -> Option<String> {
        match self {
            Held::Nothing => Some(String::new()),
            Held::Bytes(bytes) if !bytes.contains(&0) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        }
    }
}

// What a file held before the answer changed it, with all it takes to put it back.
#[derive(Clone, Debug)]
pub(crate) struct First {
    pub held: Held,
    // Who may read, write and run it, where the system has such marks.
    pub mode: Option<u32>,
    // The folders that were not there before the file was made, the deepest first.
    pub made: Vec<PathBuf>,
}

pub(crate) fn read_now(path: &Path) -> Held {
    let Ok(about) = fs::symlink_metadata(path) else { return Held::Nothing };
    if !about.is_file() || about.len() > MOST_ONE {
        return Held::Unknown;
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(MOST_ONE + 1).read_to_end(&mut bytes));
    if read.is_err() { Held::Unknown } else { Held::Bytes(Arc::new(bytes)) }
}

pub(crate) fn mode_of(about: &fs::Metadata) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(about.permissions().mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = about;
        None
    }
}

// The folders over a file that are not there, the deepest first.
fn missing_over(path: &Path) -> Vec<PathBuf> {
    path.ancestors().skip(1).take_while(|one| !one.as_os_str().is_empty() && !one.exists()).map(Path::to_path_buf).collect()
}

pub(crate) fn first_now(path: &Path) -> First {
    let mode = fs::symlink_metadata(path).ok().and_then(|about| mode_of(&about));
    First { held: read_now(path), mode, made: missing_over(path) }
}

// What the disk says of a file without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stat {
    pub size: u64,
    written: (u64, u32),
    // When the file was last touched in any way, where the system keeps it: a program may set the
    // time of writing back.
    touched: (i64, i64),
    pub mode: Option<u32>,
}

fn moment(when: std::io::Result<SystemTime>) -> (u64, u32) {
    when.ok()
        .and_then(|when| when.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|since| (since.as_secs(), since.subsec_nanos()))
        .unwrap_or_default()
}

impl Stat {
    // What a copy of the file has in common with it.
    pub fn told(self) -> (u64, (u64, u32)) {
        (self.size, self.written)
    }

    pub fn of(about: &fs::Metadata) -> Stat {
        #[cfg(unix)]
        let touched = {
            use std::os::unix::fs::MetadataExt;
            (about.ctime(), about.ctime_nsec())
        };
        #[cfg(not(unix))]
        let touched = (0, 0);
        Stat { size: about.len(), written: moment(about.modified()), touched, mode: mode_of(about) }
    }
}

// The files of a folder, and the folders in it.
#[derive(Default)]
pub(crate) struct Seen {
    pub files: HashMap<PathBuf, Stat>,
    folders: HashSet<PathBuf>,
}

// Every file of the folder that is somebody's work, by its path from the top. Nothing when the
// folder is too large. Links are not followed.
pub(crate) fn walk(root: &Path, git: bool, most: usize, until: Option<Instant>) -> Option<Seen> {
    let mut out = Seen::default();
    let mut waiting = vec![PathBuf::new()];
    let mut walked = 0usize;
    while let Some(folder) = waiting.pop() {
        let top = folder.as_os_str().is_empty();
        let Ok(read) = fs::read_dir(root.join(&folder)) else { continue };
        for entry in read.flatten() {
            walked += 1;
            if walked > most || (walked % 256 == 0 && until.is_some_and(|until| Instant::now() > until)) {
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
                out.folders.insert(folder.join(&name));
                waiting.push(folder.join(&name));
            } else if kind.is_file() {
                if let Ok(about) = entry.metadata() {
                    out.files.insert(folder.join(&name), Stat::of(&about));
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

pub(crate) fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

// Those of the paths the repository ignores.
pub(crate) fn ignored(root: &Path, paths: &[PathBuf]) -> HashSet<PathBuf> {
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

// How a folder is followed: by reading it, or by asking git when there is too much to read.
enum Way {
    Read {
        git: bool,
        seen: Seen,
        untouched: HashMap<PathBuf, String>,
    },
    Asked {
        // The commit the folder stood on, and what every file held that was not as in it.
        commit: String,
        other: HashMap<PathBuf, First>,
    },
}

// The folder as it was when it was last looked over.
struct Folder {
    root: PathBuf,
    most: usize,
    way: Way,
    texts: HashMap<PathBuf, Held>,
    bytes: usize,
}

impl Folder {
    fn new(root: &Path, most: usize) -> Option<Folder> {
        let began = Instant::now();
        let top = git(root, &["rev-parse", "--show-toplevel"], Vec::new()).is_some_and(|said| !said.is_empty());
        // A folder that lies ignored in a repository around it is no part of that repository.
        let around = top && git(root, &["check-ignore", "."], Vec::new()).is_some_and(|said| !said.is_empty());
        let git = top && !around;
        let blank = |way: Way| Folder { root: root.to_path_buf(), most, way, texts: HashMap::new(), bytes: 0 };
        let Some(seen) = walk(root, git, most, Some(began + LONGEST_WALK)) else {
            if !git {
                return None;
            }
            let (commit, other) = asked(root)?;
            return Some(blank(Way::Asked { commit, other }));
        };
        let untouched = if git { untouched(root, &seen.files) } else { HashMap::new() };
        // The smallest first, so that as many as possible are held.
        let mut wanted: Vec<(PathBuf, Stat)> = seen
            .files
            .iter()
            .filter(|(path, _)| !untouched.contains_key(*path))
            .map(|(path, stat)| (path.clone(), *stat))
            .collect();
        wanted.sort_by_key(|(_, stat)| stat.size);
        let mut made = blank(Way::Read { git, seen, untouched });
        let until = Instant::now() + LONGEST_READ;
        let mut room = MOST_ASIDE;
        for (path, stat) in &wanted {
            made.keep(path, stat, Some(until), &mut room);
        }
        Some(made)
    }

    // Hold what a file has in it, as far as there is room and time.
    fn keep(&mut self, path: &Path, stat: &Stat, until: Option<Instant>, room: &mut u64) {
        self.let_go(path);
        let late = until.is_some_and(|until| Instant::now() > until);
        let place = self.root.join(path);
        let held = if late {
            Held::Unknown
        } else if stat.size <= MOST_ONE && self.bytes + stat.size as usize <= MOST_HELD {
            read_now(&place)
        } else {
            undo::put_aside(&place, stat.size, room).map_or(Held::Unknown, |one| Held::Aside(Arc::new(one)))
        };
        self.bytes += held.size();
        self.texts.insert(path.to_path_buf(), held);
    }

    fn let_go(&mut self, path: &Path) {
        if let Way::Read { untouched, .. } = &mut self.way {
            untouched.remove(path);
        }
        if let Some(old) = self.texts.remove(path) {
            self.bytes -= old.size();
        }
    }

    // Look again. The files that are not as they were are given back with what they held, when
    // they are asked for; from now on the folder is known as it is. False when it grew too large.
    fn look(&mut self, tell: Option<&mut dyn FnMut(PathBuf, First)>) -> bool {
        let root = self.root.clone();
        let (git, seen, untouched) = match &mut self.way {
            Way::Asked { commit, other } => {
                let Some((now, changed)) = asked(&root) else { return false };
                if let Some(tell) = tell {
                    for (path, was) in told_by_git(&root, commit, other, &now, &changed) {
                        tell(root.join(path), was);
                    }
                }
                (*commit, *other) = (now, changed);
                return true;
            }
            Way::Read { git, seen, untouched } => (*git, seen, untouched),
        };
        let Some(now) = walk(&root, git, self.most, None) else { return false };
        let mut moved: Vec<PathBuf> = now
            .files
            .iter()
            .filter(|(path, stat)| seen.files.get(*path) != Some(stat))
            .map(|(path, _)| path.clone())
            .chain(seen.files.keys().filter(|path| !now.files.contains_key(*path)).cloned())
            .collect();
        moved.sort();
        if let Some(tell) = tell {
            let skip = if git && !moved.is_empty() { ignored(&root, &moved) } else { HashSet::new() };
            let wanted: Vec<&PathBuf> = moved.iter().filter(|path| !skip.contains(*path)).take(MOST_CHANGED).collect();
            let small = |path: &&&PathBuf| seen.files.get(**path).is_some_and(|stat| stat.size <= MOST_ONE);
            let names: Vec<String> =
                wanted.iter().filter(small).filter_map(|path| untouched.get(*path).cloned()).collect();
            let blobs = contents(&root, &names);
            for path in wanted {
                let stat = seen.files.get(path);
                let held = match (stat, untouched.get(path)) {
                    (None, _) => Held::Nothing,
                    // Contents of another length went through a filter on their way to the disk.
                    (Some(stat), Some(name)) if stat.size <= MOST_ONE => match blobs.get(name) {
                        Some(bytes) if bytes.len() as u64 == stat.size => Held::Bytes(Arc::new(bytes.clone())),
                        _ => Held::Unknown,
                    },
                    (Some(stat), Some(name)) => undo::from_git(&root, name, stat.size)
                        .map_or(Held::Unknown, |one| Held::Aside(Arc::new(one))),
                    (Some(_), None) => self.texts.get(path).cloned().unwrap_or(Held::Unknown),
                };
                let made = if stat.is_none() {
                    path.ancestors()
                        .skip(1)
                        .take_while(|one| !one.as_os_str().is_empty() && !seen.folders.contains(*one))
                        .map(|one| root.join(one))
                        .collect()
                } else {
                    Vec::new()
                };
                tell(root.join(path), First { held, mode: stat.and_then(|stat| stat.mode), made });
            }
        }
        let stats: Vec<(PathBuf, Option<Stat>)> =
            moved.into_iter().map(|path| { let stat = now.files.get(&path).copied(); (path, stat) }).collect();
        *seen = now;
        let mut room = MOST_ASIDE;
        for (path, stat) in stats {
            match stat {
                Some(stat) => self.keep(&path, &stat, None, &mut room),
                None => self.let_go(&path),
            }
        }
        true
    }
}

// What git says of a folder that is too large to be read: the commit it stands on, and every file
// that is not as in it, with what it holds.
fn asked(root: &Path) -> Option<(String, HashMap<PathBuf, First>)> {
    let commit = git(root, &["rev-parse", "-q", "--verify", "HEAD"], Vec::new())?;
    let commit = String::from_utf8_lossy(&commit).trim().to_string();
    if commit.is_empty() {
        return None;
    }
    let mut out = HashMap::new();
    for args in [
        &["diff", "--name-only", "--relative", "--no-renames", "--no-ext-diff", "--no-textconv", "-z", "HEAD"][..],
        &["ls-files", "--others", "--exclude-standard", "-z"][..],
    ] {
        for one in git(root, args, Vec::new())?.split(|byte| *byte == 0).filter(|one| !one.is_empty()) {
            if out.len() >= MOST_CHANGED {
                return None;
            }
            let path = PathBuf::from(String::from_utf8_lossy(one).into_owned());
            let first = first_now(&root.join(&path));
            out.insert(path, first);
        }
    }
    Some((commit, out))
}

// The files that differ between two looks of git, each with what it held at the first.
fn told_by_git(
    root: &Path,
    commit: &str,
    before: &HashMap<PathBuf, First>,
    now: &str,
    after: &HashMap<PathBuf, First>,
) -> Vec<(PathBuf, First)> {
    let mut paths: Vec<PathBuf> = before.keys().chain(after.keys()).cloned().collect();
    if commit != now {
        let said = git(root, &["diff", "--name-only", "--relative", "--no-renames", "--no-ext-diff", "-z", commit, now], Vec::new());
        paths.extend(
            said.unwrap_or_default()
                .split(|byte| *byte == 0)
                .filter(|one| !one.is_empty())
                .map(|one| PathBuf::from(String::from_utf8_lossy(one).into_owned())),
        );
    }
    paths.sort();
    paths.dedup();
    paths.truncate(MOST_CHANGED);
    // What the folder is called from the top of the repository, which is how git names a file of a commit.
    let inside = git(root, &["rev-parse", "--show-prefix"], Vec::new())
        .map(|said| String::from_utf8_lossy(&said).trim_end().to_string())
        .unwrap_or_default();
    let named: Vec<PathBuf> = paths.iter().filter(|path| !before.contains_key(*path)).cloned().collect();
    let names: Vec<String> = named.iter().map(|path| format!("{commit}:{inside}{}", slashed(path))).collect();
    let given = names.iter().flat_map(|name| format!("{name}\n").into_bytes()).collect();
    let about = git(root, &["cat-file", "--batch-check"], given).unwrap_or_default();
    let mut blobs: HashMap<PathBuf, (String, u64)> = HashMap::new();
    for (path, line) in named.iter().zip(String::from_utf8_lossy(&about).lines()) {
        let words: Vec<&str> = line.split(' ').collect();
        if let [name, "blob", size] = words[..] {
            blobs.insert(path.clone(), (name.to_string(), size.parse().unwrap_or(u64::MAX)));
        }
    }
    let small: Vec<String> = blobs.values().filter(|(_, size)| *size <= MOST_ONE).map(|(name, _)| name.clone()).collect();
    let texts = contents(root, &small);
    paths
        .into_iter()
        .filter_map(|path| {
            let first = match before.get(&path) {
                Some(first) => first.clone(),
                None => {
                    let held = match blobs.get(&path) {
                        None => Held::Nothing,
                        Some((name, size)) if *size <= MOST_ONE => {
                            texts.get(name).map_or(Held::Unknown, |bytes| Held::Bytes(Arc::new(bytes.clone())))
                        }
                        Some((name, size)) => {
                            undo::from_git(root, name, *size).map_or(Held::Unknown, |one| Held::Aside(Arc::new(one)))
                        }
                    };
                    let made = after.get(&path).filter(|_| matches!(held, Held::Nothing)).map(|_| Vec::new()).unwrap_or_default();
                    let mode = after.get(&path).and_then(|one| one.mode);
                    First { held, mode, made }
                }
            };
            (!first.held.same(&root.join(&path))).then_some((path, first))
        })
        .collect()
}

// The files and folders the words of a command name, as far as they can be told: what follows a
// `cd` is where the next names are looked for. The names are whole and hold no `..`.
fn named_in(text: &str, root: &Path) -> Vec<PathBuf> {
    let home = dirs::home_dir();
    let mut out: Vec<PathBuf> = Vec::new();
    let text = &crate::safecopy::words_in(root, text);
    let mut base = root.to_path_buf();
    let mut entering = false;
    // The first word of a command is the program it runs.
    let mut program = true;
    for word in words_of(text) {
        if word == "\n" {
            (entering, program) = (false, true);
            continue;
        }
        if word == "cd" || word == "pushd" {
            (entering, program) = (true, false);
            continue;
        }
        // The switches of cmd.exe, as in `cd /d D:\\work`.
        if cfg!(windows) && word.len() == 2 && word.starts_with('/') {
            continue;
        }
        if program && !word.contains('=') {
            program = matches!(word.as_str(), "sudo" | "env" | "exec" | "time" | "nohup" | "then" | "do" | "else" | "!" | "{");
            continue;
        }
        let word = word.split_once('=').filter(|(name, _)| name.starts_with('-') || !name.contains('/')).map_or(word.as_str(), |(_, value)| value);
        if word.is_empty() || word.starts_with('-') || word.contains("://") {
            continue;
        }
        let tail = |mark: &str| word.strip_prefix(mark).map(|rest| rest.trim_start_matches('/').to_string());
        let place = match (tail("~/").or_else(|| tail("$HOME")).or_else(|| tail("${HOME}")), &home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ if word == "~" => match &home {
                Some(home) => home.clone(),
                None => continue,
            },
            _ => base.join(word),
        };
        // A star stands for names that are not known here, so the folder over it is meant.
        let place: PathBuf = place.components().take_while(|one| !one.as_os_str().to_string_lossy().contains(['*', '?', '[', '$', '`'])).collect();
        let mut whole = PathBuf::new();
        for one in place.components() {
            match one {
                std::path::Component::ParentDir => { whole.pop(); }
                std::path::Component::CurDir => {}
                other => whole.push(other),
            }
        }
        if entering {
            base = whole.clone();
            entering = false;
        }
        if !out.contains(&whole) {
            out.push(whole);
        }
    }
    out
}

// The words of a line of the shell, with a line end where one command stops and the next begins.
fn words_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut letters = text.chars().peekable();
    while let Some(one) = letters.next() {
        match (quote, one) {
            (Some(mark), one) if one == mark => quote = None,
            (Some(_), one) => word.push(one),
            (None, '\'' | '"') => quote = Some(one),
            // For cmd.exe it only parts the names of a path.
            (None, '\\') if !cfg!(windows) => word.extend(letters.next()),
            (None, one) if one.is_whitespace() || matches!(one, ';' | '|' | '&' | '<' | '>' | '(' | ')') => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                if matches!(one, '\n' | ';' | '|' | '&' | '(' | ')') {
                    out.push(String::from("\n"));
                }
            }
            (None, one) => word.push(one),
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

// Whether a place is too much, or nobody's work: the whole disk, the home of the user, what the
// system keeps for itself.
pub(crate) fn too_wide(place: &Path) -> bool {
    let own = ["/dev", "/proc", "/sys", "/run"];
    place.parent().is_none()
        || own.iter().any(|one| place.starts_with(one))
        || dirs::home_dir().is_some_and(|home| home.starts_with(place))
        || place.starts_with(&config::paths().data)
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
    first: BTreeMap<PathBuf, First>,
    compared: HashMap<PathBuf, Compared>,
    folder: Option<Folder>,
    // The folder is too large to be looked over.
    vast: bool,
    // What commands named besides: folders outside the folder of the chat, and single files.
    others: Vec<Folder>,
    files: BTreeMap<PathBuf, First>,
    // The file a call of a file tool is about to write, as it was.
    pending: Option<(PathBuf, First)>,
}

static WATCHES: LazyLock<Mutex<HashMap<String, Arc<Mutex<Watch>>>>> = LazyLock::new(Default::default);

fn watch_of(chat: &str, workdir: &Path) -> Option<Arc<Mutex<Watch>>> {
    let root = workdir.real().ok()?;
    let mut all = WATCHES.lock().ok()?;
    let fresh = |root: PathBuf| {
        Arc::new(Mutex::new(Watch {
            id: crate::store::new_id(),
            root,
            first: BTreeMap::new(),
            compared: HashMap::new(),
            folder: None,
            vast: false,
            others: Vec::new(),
            files: BTreeMap::new(),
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
    if let Touch::File(path) = touch {
        watch.pending = Some((path.clone(), first_now(path)));
        return;
    }
    if !whole {
        // What moved between two calls was moved by somebody else.
        watch.others.retain_mut(|one| one.look(None));
        for (path, first) in watch.files.iter_mut() {
            *first = first_now(path);
        }
    }
    match &mut watch.folder {
        _ if watch.vast => {}
        None => {
            watch.folder = Folder::new(&watch.root, MOST_WALKED);
            if watch.folder.is_none() {
                watch.vast = true;
                proglog::note(proglog::FOLDERS, &format!("{} is too large to follow what commands change in it", watch.root.display()));
            }
        }
        Some(_) if whole => {}
        Some(folder) => {
            if !folder.look(None) {
                watch.folder = None;
                watch.vast = true;
            }
        }
    }
    let Touch::Command { text, outside } = touch else { return };
    for place in named_in(text, &watch.root) {
        let inside = place.starts_with(&watch.root);
        if (inside && !watch.vast) || (!inside && !outside) || too_wide(&place) || place == watch.root {
            continue;
        }
        if watch.files.contains_key(&place) || watch.others.iter().any(|one| place.starts_with(&one.root)) {
            continue;
        }
        if place.is_dir() {
            if watch.others.len() < MOST_PLACES {
                watch.others.extend(place.real().ok().and_then(|place| Folder::new(&place, MOST_WALKED_OUTSIDE)));
            }
        } else if watch.files.len() < MOST_NAMED_FILES && place.parent().is_some_and(|over| over.is_dir() || inside) {
            let first = first_now(&place);
            watch.files.insert(place, first);
        }
    }
}

/// Look again after the call. All the answer changed so far returns when this call changed
/// something, and nothing when it did not.
pub fn after(chat: &str, workdir: &Path, touch: &Touch) -> Option<Set> {
    let watch = watch_of(chat, workdir)?;
    let mut watch = watch.lock().ok()?;
    let watch = &mut *watch;
    let mut found: Vec<(PathBuf, First)> = Vec::new();
    if let Touch::File(_) = touch {
        found.push(watch.pending.take()?);
    } else {
        let mut tell = |path: PathBuf, was: First| found.push((path, was));
        if let Some(folder) = watch.folder.as_mut() {
            if !folder.look(Some(&mut tell)) {
                watch.folder = None;
                watch.vast = true;
            }
        }
        watch.others.retain_mut(|one| one.look(Some(&mut tell)));
        for (path, first) in watch.files.iter_mut() {
            let now = first_now(path);
            tell(path.clone(), std::mem::replace(first, now));
        }
    }
    let mut changed = false;
    for (path, was) in found {
        if !was.held.same(&path) {
            watch.first.entry(path).or_insert(was);
            changed = true;
        }
    }
    changed.then(|| watch.set(chat))
}

impl Watch {
    // All that was changed, compared with what was there before the answer.
    fn set(&mut self, chat: &str) -> Set {
        let mut rows: Vec<(String, Option<String>)> = Vec::new();
        let mut kept_for_undo: Vec<(String, &Path, &First)> = Vec::new();
        for (path, was) in &self.first {
            let stat = fs::symlink_metadata(path).ok().map(|about| Stat::of(&about));
            if self.compared.get(path).is_some_and(|one| one.stat == stat) {
                continue;
            }
            let name = slashed(path.strip_prefix(&self.root).unwrap_or(path));
            let kept: usize = self.compared.iter().filter(|(one, _)| *one != path).map(|(_, one)| one.letters).sum();
            let made = compare(&name, &was.held, path);
            let words = made.as_ref().map(|(_, lines)| kept_lines(lines, MOST_KEPT.saturating_sub(kept)));
            self.compared.insert(path.clone(), Compared {
                stat,
                file: made.map(|(file, _)| file),
                letters: words.as_ref().map_or(0, String::len),
            });
            kept_for_undo.push((name.clone(), path, was));
            rows.push((name, words));
        }
        if let Err(problem) = write_rows(chat, &self.id, &rows) {
            proglog::note(proglog::STORE, &format!("the changed lines of an answer are not kept: {problem}"));
        }
        let lost = undo::keep(chat, &self.id, &kept_for_undo).unwrap_or_else(|problem| {
            proglog::note(proglog::STORE, &format!("what files held before an answer is not kept: {problem}"));
            kept_for_undo.iter().map(|(name, ..)| name.clone()).collect()
        });
        for one in self.compared.values_mut().filter_map(|one| one.file.as_mut()) {
            one.lost |= lost.contains(&one.path);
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
fn compare(name: &str, was: &Held, path: &Path) -> Option<(File, Vec<Line>)> {
    if was.same(path) {
        return None;
    }
    let now = &read_now(path);
    let what = match (was, now) {
        (Held::Nothing, _) => What::New,
        (_, Held::Nothing) => What::Deleted,
        _ => What::Edited,
    };
    let mut file = File {
        path: name.to_string(),
        what,
        add: 0,
        cut: 0,
        plain: true,
        back: false,
        lost: matches!(was, Held::Unknown),
    };
    let (Some(old), Some(new)) = (was.text(), now.text()) else { return Some((file, Vec::new())) };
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

// The rows of the chats that are never saved: by chat, and there by set and path.
type Unsaved = HashMap<String, HashMap<(String, String), String>>;
static UNSAVED: LazyLock<Mutex<Unsaved>> = LazyLock::new(Default::default);

/// The changed lines of this chat are kept in memory and not in the database, until it is dropped.
pub fn never_saved(chat: &str) {
    if let Ok(mut all) = UNSAVED.lock() {
        all.entry(chat.to_string()).or_default();
    }
}

fn write_rows(chat: &str, set: &str, rows: &[(String, Option<String>)]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    if let Some(held) = UNSAVED.lock().map_err(|_| "it is busy")?.get_mut(chat) {
        for (path, words) in rows {
            let key = (set.to_string(), path.clone());
            match words {
                Some(words) => held.insert(key, words.clone()),
                None => held.remove(&key),
            };
        }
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
    let unsaved = UNSAVED.lock().ok().and_then(|all| all.get(chat).map(|held| held.get(&(set.to_string(), path.to_string())).cloned()));
    let found = unsaved.map(Ok).unwrap_or_else(|| database().and_then(|database| {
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
    }));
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
    if let Some(held) = UNSAVED.lock().ok().as_mut().and_then(|all| all.get_mut(chat)) {
        held.retain(|(set, _), _| carried.contains(&set.as_str()));
        undo::sweep(chat, carried);
        return;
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
    undo::sweep(chat, carried);
}

/// The turn is over. What the files held before stays, for an answer may be gone on with; the rest
/// of the folder is read again when that happens.
pub fn rest(chat: &str) {
    let held = WATCHES.lock().ok().and_then(|all| all.get(chat).cloned());
    if let Some(watch) = held {
        if let Ok(mut watch) = watch.lock() {
            watch.folder = None;
            watch.others.clear();
            watch.files.clear();
            watch.pending = None;
        }
    }
}

/// A chat that is removed takes its lines with it.
pub fn drop_chat(chat: &str) {
    begin(chat, &[]);
    if let Ok(mut all) = UNSAVED.lock() {
        all.remove(chat);
    }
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
        room.real().unwrap()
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

    // The lines of a chat that is never saved are shown while it is open, and never reach the database.
    #[test]
    fn the_lines_of_a_temporary_chat_stay_in_memory() {
        let _turn = config::test_turn();
        setup();
        let room = room("unsaved");
        let chat = "aaaaaaaaa9";
        never_saved(chat);
        begin(chat, &[]);
        let set = command(chat, &room, || fs::write(room.join("a.txt"), "secret\n").unwrap()).unwrap();
        let asked = format!("{}\na.txt", set.id);
        assert!(lines(chat, &asked)["lines"].to_string().contains("secret"));
        let held = |database: Arc<db::Db>| database.read(|conn| conn.query_row("SELECT COUNT(*) FROM changes WHERE chat_id = ?1", params![chat], |row| row.get::<_, i64>(0)).map_err(db::fault));
        assert_eq!(database().and_then(held).unwrap(), 0);
        // The next message keeps what the chat still shows; a closed chat keeps nothing.
        begin(chat, &[&set.id]);
        assert_eq!(lines(chat, &asked)["ok"], true);
        drop_chat(chat);
        assert_eq!(lines(chat, &asked)["ok"], false);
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

        let stats = walk(&room, true, MOST_WALKED, None).unwrap().files;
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

    // A repository with more in it than is read is followed by what git says of it.
    #[test]
    fn a_repository_too_large_to_be_read_is_asked_of_git() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let _turn = config::test_turn();
        setup();
        let top = repository("vast");
        let room = top.join("part");
        fs::create_dir_all(room.join("src")).unwrap();
        for (name, text) in [("src/a.txt", "one\n"), ("b.txt", "b\n"), ("mine.txt", "mine\n"), ("gone.txt", "gone\n")] {
            fs::write(room.join(name), text).unwrap();
        }
        in_git(&top, &["add", "."]);
        in_git(&top, &["commit", "-qm", "first"]);
        fs::write(room.join("mine.txt"), "mine\nuser\n").unwrap();
        let mut folder = Folder::new(&room, 2).unwrap();
        assert!(matches!(folder.way, Way::Asked { .. }));
        fs::write(room.join("src/a.txt"), "two\n").unwrap();
        fs::write(room.join("mine.txt"), "model\n").unwrap();
        fs::write(room.join("new.txt"), "new\n").unwrap();
        fs::remove_file(room.join("gone.txt")).unwrap();
        fs::write(room.join("b.txt"), "committed\n").unwrap();
        in_git(&top, &["commit", "-qm", "second", "part/b.txt"]);
        let mut found = Vec::new();
        assert!(folder.look(Some(&mut |path: PathBuf, was: First| {
            found.push(format!("{}: {:?}", slashed(path.strip_prefix(&room).unwrap()), was.held.text()));
        })));
        assert_eq!(found, [
            r#"b.txt: Some("b\n")"#,
            r#"gone.txt: Some("gone\n")"#,
            r#"mine.txt: Some("mine\nuser\n")"#,
            r#"new.txt: Some("")"#,
            r#"src/a.txt: Some("one\n")"#,
        ]);
        let mut again = 0;
        assert!(folder.look(Some(&mut |_: PathBuf, _: First| again += 1)));
        assert_eq!(again, 0);
        let _ = fs::remove_dir_all(&top);
    }

    #[test]
    fn the_places_a_command_names_are_told() {
        let root = Path::new("/w/project");
        let named = |text: &str| -> Vec<String> {
            named_in(text, root).iter().map(|one| slashed(one)).filter(|one| !one.starts_with("/w/project")).collect()
        };
        assert_eq!(named("cp a.txt ../b.txt"), ["/w/b.txt"]);
        assert_eq!(named("cd '/tmp/x y' && rm -f *.log sub/z"), ["/tmp/x y", "/tmp/x y/sub/z"]);
        assert_eq!(named("curl https://a.b/c --output=/tmp/c.html >/tmp/log 2>&1"), ["/tmp/c.html", "/tmp/log"]);
        assert_eq!(named("ls -la src"), Vec::<String>::new());
        let home = dirs::home_dir().unwrap();
        assert_eq!(named("echo x >> ~/.profile"), [slashed(&home.join(".profile"))]);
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
        assert!(matches!(touch(crate::tools::TOOL_NAME), Some(Touch::Command { outside: false, .. })));
        assert_eq!(touch(editfile::CREATE_NAME), Some(Touch::File(room.join("src/new.rs"))));
        for name in [crate::search::NAME, crate::rag::NAME, crate::askuser::NAME, crate::progress_list::SHOW_NAME] {
            assert_eq!(touch(name), None, "{name}");
        }
        assert_eq!(touch_of(editfile::EDIT_NAME, r#"{"path":"../out.txt"}"#, &room, true), None);
        let _ = fs::remove_dir_all(&room);
    }
}

//! The safe copy: a chat works in a copy of the project, and the user decides what of it goes into the
//! real one.
//!
//! The copy is in the folder of the data, `copies/<chat>/work/<name of the project>`. The model never
//! hears of that place. The sandbox shows the copy where the project is, the file tools turn a path in
//! the project into one in the copy (`inward`), and what a tool says of the copy is turned back
//! (`words_out`). So the paths in the chat, in build files and in environments stay right.
//!
//! Beside the copy lies `base`, the project as it was when the copy was made. What differs between the
//! two is what the model did. What differs between `base` and the project is what the user did in the
//! meantime. A file, or some of its lines, is taken over with both kept where they do not meet.
//!
//! `crate::undo` holds what a file was before it was taken over, so that can be taken back.

use crate::util::Real;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::changes::{self, First, Stat, What};
use crate::{attach, config, rag, store, undo, workspace};

mod making;
pub mod program;

pub use making::{ensure, stop_making, Making};

// The most of one file that is kept beside the copy for telling two changes apart, and of all of them
// together. A disk that can share the blocks of two files takes no room for it and has no such limit.
const MOST_BASE_ONE: u64 = 2 * 1024 * 1024;
const MOST_BASE: u64 = 1024 * 1024 * 1024;
// How much is looked over for a comparison.
const MOST_WALKED: usize = 600_000;
const LONGEST_WALK: Duration = Duration::from_secs(30);
const MOST_LISTED: usize = 2000;
const MOST_IGNORED: usize = 100;
// The most lines one file shows.
const MOST_LINES: usize = 4000;
const MOST_COMPARED: usize = 20_000;

fn root() -> PathBuf {
    let place = config::paths().data.join("copies");
    std::path::absolute(&place).unwrap_or(place)
}

fn room_of(chat: &str) -> PathBuf {
    root().join(store::sanitize_name(chat))
}

fn name_of(real: &Path) -> std::ffi::OsString {
    real.file_name().map(|name| name.to_os_string()).unwrap_or_else(|| "project".into())
}

/// Where the copy of a chat is, whether it is there yet or not.
pub fn place(chat: &str, real: &Path) -> PathBuf {
    room_of(chat).join("work").join(name_of(real))
}

// The second copy, in which the program is started as it was before.
fn place_before(chat: &str, real: &Path) -> PathBuf {
    room_of(chat).join("before").join(name_of(real))
}

fn place_base(chat: &str) -> PathBuf {
    room_of(chat).join("base")
}

// ---- one place seen as another

// The projects the copies stand for, by the folder of their chat.
static REALS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Default::default);

// The copy a path is in: the folder of the copy, and the project it stands for.
fn copy_of(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let plain = root();
    let top = if path.starts_with(&plain) { plain } else { plain.real().ok().filter(|top| path.starts_with(top))? };
    let mut parts = path.strip_prefix(&top).ok()?.components();
    let (Some(Component::Normal(chat)), Some(Component::Normal(kind)), Some(Component::Normal(name))) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if kind != "work" && kind != "before" {
        return None;
    }
    let key = chat.to_string_lossy().into_owned();
    let held = REALS.lock().ok()?.get(&key).cloned();
    let real = match held {
        Some(real) => real,
        None => {
            let real = read_info_at(&top.join(chat))?.real;
            REALS.lock().ok()?.insert(key, real.clone());
            real
        }
    };
    Some((top.join(chat).join(kind).join(name), real))
}

/// The path as the user and the model know it: that of the project for one in a copy of it.
pub fn shown(path: &Path) -> PathBuf {
    match copy_of(path) {
        Some((copy, real)) => real.join(path.strip_prefix(&copy).unwrap_or(Path::new(""))),
        None => path.to_path_buf(),
    }
}

/// The project a folder is the copy of.
pub fn real_of(workdir: &Path) -> Option<PathBuf> {
    copy_of(workdir).map(|(_, real)| real)
}

/// The path as it is on the disk: one in the project is that of the copy, when `workdir` is a copy.
pub fn inward(workdir: &Path, path: &Path) -> PathBuf {
    let Some((copy, real)) = copy_of(workdir) else { return path.to_path_buf() };
    if path.starts_with(&copy) {
        return path.to_path_buf();
    }
    let inner = path.strip_prefix(&real).ok().map(Path::to_path_buf).or_else(|| {
        let followed = real.real().ok()?;
        path.strip_prefix(followed).ok().map(Path::to_path_buf)
    });
    match inner {
        Some(inner) if inner.as_os_str().is_empty() => copy,
        Some(inner) => copy.join(inner),
        None => path.to_path_buf(),
    }
}

/// Words with the paths of the project in them, for a program that does not see the copy in its place.
pub fn words_in(workdir: &Path, text: &str) -> String {
    let Some((copy, real)) = copy_of(workdir) else { return text.to_string() };
    replace_path(text, &real.display().to_string(), &copy.display().to_string())
}

/// Words of a tool, with the place of a copy written as that of the project.
pub fn words_out<'a>(workdir: &Path, text: &'a str) -> Cow<'a, str> {
    let Some((copy, real)) = copy_of(workdir) else { return Cow::Borrowed(text) };
    let real = real.display().to_string();
    let mut out = Cow::Borrowed(text);
    for place in [Some(copy.clone()), copy.real().ok()].into_iter().flatten() {
        let place = place.display().to_string();
        if out.contains(&place) {
            out = Cow::Owned(replace_path(&out, &place, &real));
        }
    }
    out
}

// A path put in the place of another, where it is whole: `/a/project-two` is not in `/a/project`.
fn replace_path(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let after = &rest[at + from.len()..];
        let whole = !after.chars().next().is_some_and(|next| next.is_alphanumeric() || matches!(next, '-' | '_'));
        out.push_str(&rest[..at]);
        out.push_str(if whole { to } else { from });
        rest = after;
    }
    out.push_str(rest);
    out
}

// ---- what is written down of a copy

/// Something the user did with the changes of the copy, which can be taken back.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    /// They were let go, and not taken over.
    #[serde(default)]
    pub dropped: bool,
    pub when: i64,
    pub files: Vec<String>,
    #[serde(default)]
    pub back: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Info {
    real: PathBuf,
    made: i64,
    // Folders of a build that were too large to be copied, with their size.
    left_out: Vec<(String, u64)>,
    #[serde(default)]
    steps: Vec<Step>,
    // What the program is started with.
    #[serde(default)]
    command: String,
    // The copy is gone, and only what was done with it is left.
    #[serde(default)]
    closed: bool,
}

// One file of the project as it was when it was copied.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Mark {
    // What the disk said of the file in the project, and of the one in the copy.
    real: Option<Stat>,
    copy: Option<Stat>,
    // Its contents are in `base`.
    base: bool,
}

type Marks = HashMap<String, Mark>;

fn read_info_at(room: &Path) -> Option<Info> {
    serde_json::from_slice(&fs::read(room.join("copy.json")).ok()?).ok()
}

fn read_info(chat: &str) -> Option<Info> {
    read_info_at(&room_of(chat))
}

fn write_json(place: &Path, value: &impl Serialize) -> Result<(), String> {
    let words = serde_json::to_vec(value).map_err(|problem| problem.to_string())?;
    undo::write_whole(place, &words, None)
}

fn write_info(chat: &str, info: &Info) -> Result<(), String> {
    write_json(&room_of(chat).join("copy.json"), info)
}

fn read_marks(chat: &str) -> Marks {
    fs::read(room_of(chat).join("files.json")).ok().and_then(|words| serde_json::from_slice(&words).ok()).unwrap_or_default()
}

fn write_marks(chat: &str, marks: &Marks) -> Result<(), String> {
    write_json(&room_of(chat).join("files.json"), marks)
}

// One at a time for each chat: a comparison reads what a step writes.
static TURNS: LazyLock<Mutex<HashMap<String, Arc<Mutex<Kept>>>>> = LazyLock::new(Default::default);

// What a comparison found, for as long as neither file is touched.
#[derive(Default)]
struct Kept {
    files: HashMap<String, (Option<Stat>, Option<Stat>, Option<Change>)>,
}

fn turn_of(chat: &str) -> Arc<Mutex<Kept>> {
    TURNS.lock().map(|mut all| all.entry(chat.to_string()).or_default().clone()).unwrap_or_default()
}

/// Whether the copy of a chat is there and whole.
pub fn is_made(chat: &str) -> bool {
    read_info(chat).is_some_and(|info| !info.closed)
}

// ---- what the model changed

/// How a change of the copy meets one the user made to the same file of the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Meets {
    /// The user did not change it.
    No,
    /// In other places of the file, so both can be kept.
    Apart,
    /// In the same place, or in a file that is no text.
    Clash,
}

#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub path: String,
    pub what: What,
    pub add: usize,
    pub cut: usize,
    /// There are no lines to show.
    pub plain: bool,
    /// How large the file is in the project, and in the copy.
    pub was: u64,
    pub size: u64,
    /// The file may be run now, or may no longer be.
    pub runs: Option<bool>,
    pub meets: Meets,
    /// Git ignores the file, so it is only taken over when it is named.
    pub ignored: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Pending {
    pub files: Vec<Change>,
    /// How many are not named here.
    pub more: usize,
    pub add: usize,
    pub cut: usize,
    /// How large all files are, in the project as it was and in the copy.
    pub was: u64,
    pub size: u64,
    /// Files the user changed in the project since they were copied.
    pub newer: Vec<String>,
    pub problem: String,
}

fn stat_of(path: &Path) -> Option<Stat> {
    let about = fs::symlink_metadata(path).ok()?;
    about.is_file().then(|| Stat::of(&about))
}

fn text_of(path: &Path) -> Option<String> {
    let about = fs::symlink_metadata(path).ok()?;
    if !about.is_file() || about.len() > MOST_BASE_ONE {
        return None;
    }
    String::from_utf8(fs::read(path).ok()?).ok().filter(|text| !text.contains('\0'))
}

// The places one file has.
struct Sides {
    base: PathBuf,
    copy: PathBuf,
    real: PathBuf,
}

fn sides(chat: &str, real: &Path, name: &str) -> Sides {
    Sides { base: place_base(chat).join(name), copy: place(chat, real).join(name), real: real.join(name) }
}

// Whether the user left the file of the project as it was.
fn untouched(side: &Sides, mark: Option<&Mark>) -> bool {
    let now = stat_of(&side.real);
    match mark {
        None => fs::symlink_metadata(&side.real).is_err(),
        Some(mark) => now.is_some() && (now.map(Stat::told) == mark.real.map(Stat::told) || (mark.base && undo::same_files(&side.base, &side.real))),
    }
}

// One file of the copy against what it was. Nothing when it is as it was.
fn change_of(name: &str, side: &Sides, mark: Option<&Mark>) -> Option<Change> {
    let (now, was) = (stat_of(&side.copy), mark.and_then(|mark| mark.copy));
    let what = match (mark.is_some(), now.is_some()) {
        (false, false) => return None,
        (false, true) => What::New,
        (true, false) => What::Deleted,
        (true, true) => What::Edited,
    };
    let runs = match (was.and_then(|one| one.mode), now.and_then(|one| one.mode)) {
        (Some(was), Some(now)) if (was ^ now) & 0o111 != 0 => Some(now & 0o111 != 0),
        _ => None,
    };
    if what == What::Edited && runs.is_none() {
        let has_base = mark.is_some_and(|mark| mark.base);
        if now == was || (has_base && undo::same_files(&side.base, &side.copy)) {
            return None;
        }
    }
    let untouched = untouched(side, mark);
    let mut change = Change {
        path: name.to_string(),
        what,
        add: 0,
        cut: 0,
        plain: true,
        was: if what == What::New { 0 } else { was.map_or(0, |one| one.size) },
        size: now.map_or(0, |one| one.size),
        runs,
        meets: if untouched { Meets::No } else { Meets::Clash },
        ignored: false,
    };
    let old = if what == What::New { Some(String::new()) } else { mark.filter(|mark| mark.base).and_then(|_| text_of(&side.base)) };
    let new = if what == What::Deleted { Some(String::new()) } else { text_of(&side.copy) };
    if let (Some(old), Some(new)) = (old, new) {
        let (before, after): (Vec<&str>, Vec<&str>) = (split(&old), split(&new));
        if before.len().max(after.len()) <= MOST_COMPARED {
            let lines = workspace::compare(&before, &after);
            change.add = lines.iter().filter(|line| line.kind == '+').count();
            change.cut = lines.iter().filter(|line| line.kind == '-').count();
            change.plain = change.add + change.cut == 0;
        }
        if !untouched && what == What::Edited {
            let stands = text_of(&side.real);
            if stands.as_deref() == Some(new.as_str()) || stands.is_some_and(|stands| undo::merge(&old, &stands, &new).is_some()) {
                change.meets = Meets::Apart;
            }
        }
    }
    if !untouched && what != What::Edited && match what {
        What::New => undo::same_files(&side.real, &side.copy),
        _ => fs::symlink_metadata(&side.real).is_err(),
    } {
        change.meets = Meets::Apart;
    }
    Some(change)
}

fn split(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn slashed(path: &Path) -> String {
    changes::slashed(path)
}

fn walk(place: &Path) -> Option<HashMap<PathBuf, Stat>> {
    let git = place.join(".git").exists();
    changes::walk(place, git, MOST_WALKED, Some(Instant::now() + LONGEST_WALK)).map(|seen| seen.files)
}

// Which of the files git ignores in the copy.
fn ignored(place: &Path, names: &[String]) -> HashSet<String> {
    if names.is_empty() || !place.join(".git").exists() {
        return HashSet::new();
    }
    let paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
    changes::ignored(place, &paths).iter().map(|path| slashed(path)).collect()
}

/// What is different in the copy, with as many files as a list can show.
pub fn pending(chat: &str) -> Pending {
    let turn = turn_of(chat);
    let Ok(mut kept) = turn.lock() else { return Pending::default() };
    let mut out = pending_in(chat, &mut kept);
    let own = out.files.iter().filter(|one| !one.ignored).count();
    let (mut mine, mut theirs) = (0usize, 0usize);
    out.files.retain(|one| {
        let count = if one.ignored { &mut theirs } else { &mut mine };
        *count += 1;
        *count <= if one.ignored { MOST_IGNORED } else { MOST_LISTED }
    });
    out.more = own.saturating_sub(MOST_LISTED);
    out
}

/// The names of all changed files, also of those a list has no room for.
pub fn changed(chat: &str) -> Vec<String> {
    let turn = turn_of(chat);
    let Ok(mut kept) = turn.lock() else { return Vec::new() };
    pending_in(chat, &mut kept).files.into_iter().filter(|one| !one.ignored).map(|one| one.path).collect()
}

// Everything that is different in the copy.
fn pending_in(chat: &str, kept: &mut Kept) -> Pending {
    let failed = |problem: &str| Pending { problem: problem.to_string(), ..Pending::default() };
    let Some(info) = read_info(chat).filter(|info| !info.closed) else { return failed("The copy is not there") };
    let copy = place(chat, &info.real);
    let marks = read_marks(chat);
    let (now, theirs) = std::thread::scope(|scope| {
        let real = scope.spawn(|| walk(&info.real));
        (walk(&copy), real.join().ok().flatten())
    });
    let Some(now) = now else { return failed("The copy has too many files to compare") };
    let now: BTreeMap<String, Stat> = now.into_iter().map(|(path, stat)| (slashed(&path), stat)).collect();
    // The names whose files are not as the disk last said they were.
    let mut names: Vec<String> = now
        .iter()
        .filter(|(name, stat)| marks.get(*name).and_then(|mark| mark.copy).as_ref() != Some(stat))
        .map(|(name, _)| name.clone())
        .collect();
    names.extend(marks.keys().filter(|name| !now.contains_key(*name)).cloned());
    let mut out = Pending {
        was: marks.values().filter_map(|mark| mark.copy).map(|stat| stat.size).sum(),
        size: now.values().map(|stat| stat.size).sum(),
        ..Pending::default()
    };
    if let Some(theirs) = theirs {
        let mut newer: Vec<String> = theirs
            .iter()
            .map(|(path, stat)| (slashed(path), stat))
            .filter(|(name, stat)| marks.get(name).and_then(|mark| mark.real).map(Stat::told) != Some(stat.told()))
            .map(|(name, _)| name)
            .chain(marks.keys().filter(|name| !theirs.contains_key(Path::new(name.as_str()))).cloned())
            .filter(|name| {
                let side = sides(chat, &info.real, name);
                !untouched(&side, marks.get(name)) && !undo::same_files(&side.real, &side.copy) && !(stat_of(&side.real).is_none() && stat_of(&side.copy).is_none())
            })
            .collect();
        let dull = ignored(&copy, &newer);
        newer.retain(|name| !dull.contains(name));
        newer.sort();
        out.newer = newer;
    }
    let dull = ignored(&copy, &names);
    let mut fresh = HashMap::new();
    for name in names {
        let side = sides(chat, &info.real, &name);
        let stats = (stat_of(&side.copy), stat_of(&side.real));
        let change = match kept.files.remove(&name) {
            Some((copy, real, change)) if (copy, real) == stats => change,
            _ => change_of(&name, &side, marks.get(&name)),
        };
        fresh.insert(name.clone(), (stats.0, stats.1, change.clone()));
        if let Some(mut change) = change {
            change.ignored = dull.contains(&name);
            out.files.push(change);
        }
    }
    kept.files = fresh;
    out.files.sort_by(|a, b| a.ignored.cmp(&b.ignored).then_with(|| a.path.cmp(&b.path)));
    out.add = out.files.iter().filter(|one| !one.ignored).map(|one| one.add).sum();
    out.cut = out.files.iter().filter(|one| !one.ignored).map(|one| one.cut).sum();
    out
}

// Both sides count: once a part is taken over, the numbers of the other parts are different ones.
fn mark_of(old: &str, new: &str) -> String {
    let both = Sha256::new().chain_update(old.len().to_le_bytes()).chain_update(old).chain_update(new).finalize();
    both.iter().take(12).map(|byte| format!("{byte:02x}")).collect()
}

/// The lines of one changed file. Every run of changed lines has a number, by which it can be taken
/// over alone, and `mark` says of which state of the file they are.
pub fn lines(chat: &str, name: &str) -> Value {
    let refused = |why: &str| json!({ "ok": false, "status": why });
    let Some(info) = read_info(chat).filter(|info| !info.closed) else { return refused("The copy is not there") };
    if !is_name(name) {
        return refused("That is no file of the project");
    }
    let marks = read_marks(chat);
    let side = sides(chat, &info.real, name);
    let mark = marks.get(name);
    let old = match mark {
        None => Some(String::new()),
        Some(mark) => mark.base.then(|| text_of(&side.base)).flatten(),
    };
    let new = if stat_of(&side.copy).is_none() { Some(String::new()) } else { text_of(&side.copy) };
    let (Some(old), Some(new)) = (old, new) else { return refused("This file has no lines to show") };
    let (before, after) = (split(&old), split(&new));
    if before.len().max(after.len()) > MOST_COMPARED {
        return refused("This file is too long to show its lines");
    }
    let made = workspace::about_changes(workspace::compare(&before, &after));
    let (mut block, mut open) = (0usize, false);
    let mut out = Vec::new();
    let mut left = 0usize;
    for line in made {
        let changed = matches!(line.kind, '+' | '-');
        if changed && !open {
            block += 1;
        }
        open = changed;
        if out.len() >= MOST_LINES {
            left += usize::from(changed);
            continue;
        }
        let text: String = line.text.trim_end_matches(['\n', '\r']).chars().take(1000).collect();
        out.push(json!([line.kind.to_string(), line.old, line.new, text, if changed { block } else { 0 }]));
    }
    json!({ "ok": true, "lines": out, "left": left, "blocks": block, "mark": mark_of(&old, &new) })
}

// ---- what the user does with it

/// One file to be taken over: whole, or only the runs of lines with these numbers.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Wanted {
    pub path: String,
    #[serde(default)]
    pub blocks: Option<Vec<usize>>,
    #[serde(default)]
    pub mark: String,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Done {
    pub done: Vec<String>,
    /// Those in which a change of the user was kept as well.
    pub merged: Vec<String>,
    /// Those the user changed in the same place. Nothing was written when there is one.
    pub clash: Vec<String>,
    /// Those that could not be written, with the reason.
    pub failed: Vec<(String, String)>,
    /// The step, for taking it back.
    pub step: String,
}

// A name inside the project, as this module writes it.
fn is_name(name: &str) -> bool {
    !name.is_empty() && Path::new(name).components().all(|part| matches!(part, Component::Normal(_)))
}

// What is held of a step to take it back: the marks of its files, and their contents in `base`.
fn step_room(chat: &str, step: &str) -> PathBuf {
    room_of(chat).join("steps").join(store::sanitize_name(step))
}

// The name the undo of these steps is kept under, apart from that of the chat.
fn undo_name(chat: &str) -> String {
    format!("copy-{chat}")
}

enum Way {
    // The file of the copy as it is.
    Copy,
    Text(String),
    Remove,
    // It is there already.
    Stands,
}

/// Take files over into the project. With no names given, everything that git does not ignore. With
/// `over`, the version of the copy is written where the user changed the same place.
pub fn take_over(chat: &str, wanted: Option<Vec<Wanted>>, over: bool) -> Result<Done, String> {
    let turn = turn_of(chat);
    let mut kept = turn.lock().map_err(|_| "The program is closing")?;
    let mut info = read_info(chat).filter(|info| !info.closed).ok_or("The copy is not there")?;
    if !info.real.is_dir() {
        return Err(format!("The folder {} is not there any more", info.real.display()));
    }
    let wanted = match wanted {
        Some(wanted) => wanted,
        None => {
            let held = pending_in(chat, &mut kept);
            if !held.problem.is_empty() {
                return Err(held.problem);
            }
            held.files.into_iter().filter(|one| !one.ignored).map(|one| Wanted { path: one.path, ..Wanted::default() }).collect()
        }
    };
    let mut marks = read_marks(chat);
    let mut out = Done::default();
    // What is to be written, and what the copy is compared with from then on.
    let mut ways: Vec<(String, Sides, Way, Way)> = Vec::new();
    for one in &wanted {
        if !is_name(&one.path) {
            return Err(format!("'{}' is no file of the project", one.path));
        }
        let side = sides(chat, &info.real, &one.path);
        let mark = marks.get(&one.path);
        let Some(change) = change_of(&one.path, &side, mark) else { continue };
        let accepted = match &one.blocks {
            None => match change.what {
                What::Deleted => Way::Remove,
                _ => Way::Copy,
            },
            Some(blocks) => {
                let old = if mark.is_none() { Some(String::new()) } else { text_of(&side.base) };
                let (Some(old), Some(new)) = (old, text_of(&side.copy)) else {
                    return Err(format!("{} has no lines to choose from", one.path));
                };
                if !one.mark.is_empty() && one.mark != mark_of(&old, &new) {
                    return Err(format!("{} was changed since you looked at it. Look at it again.", one.path));
                }
                Way::Text(with_blocks(&old, &new, blocks))
            }
        };
        let step = if change.meets == Meets::No {
            None
        } else {
            meeting(&side, mark, &accepted)
        };
        match step {
            Some(way) => {
                if matches!(way, Way::Text(_)) {
                    out.merged.push(one.path.clone());
                }
                ways.push((one.path.clone(), side, way, accepted));
            }
            None if change.meets == Meets::No || over => {
                let way = match &accepted {
                    Way::Text(text) => Way::Text(text.clone()),
                    Way::Remove => Way::Remove,
                    _ => Way::Copy,
                };
                ways.push((one.path.clone(), side, way, accepted));
            }
            None => out.clash.push(one.path.clone()),
        }
    }
    if !out.clash.is_empty() {
        return Ok(Done { clash: out.clash, ..Done::default() });
    }
    let step = store::new_id();
    let held = step_room(chat, &step);
    let mut old_marks: HashMap<String, Option<Mark>> = HashMap::new();
    let mut firsts: Vec<(String, PathBuf, First)> = Vec::new();
    for (name, side, way, accepted) in ways {
        let first = changes::first_now(&side.real);
        let old = marks.get(&name).copied();
        if old.is_some_and(|mark| mark.base) {
            let _ = copy_file(&side.base, &held.join("base").join(&name));
        }
        if let Err(why) = write_way(&side, &way) {
            out.failed.push((name, why));
            continue;
        }
        old_marks.insert(name.clone(), old);
        if !matches!(way, Way::Stands) {
            firsts.push((name.clone(), side.real.clone(), first));
        }
        advance(&name, &side, &accepted, &mut marks);
        out.done.push(name);
    }
    out.merged.retain(|name| out.done.contains(name));
    if !out.done.is_empty() {
        let named: Vec<(String, &Path, &First)> = firsts.iter().map(|(name, path, first)| (name.clone(), path.as_path(), first)).collect();
        undo::keep(&undo_name(chat), &step, &named)?;
        fs::create_dir_all(&held).map_err(|problem| problem.to_string())?;
        write_json(&held.join("files.json"), &old_marks)?;
        write_marks(chat, &marks)?;
        info.steps.push(Step { id: step.clone(), dropped: false, when: store::now_secs(), files: out.done.clone(), back: false });
        write_info(chat, &info)?;
        out.step = step;
    }
    Ok(out)
}

// What to write into a file both sides changed, or nothing when that cannot be told.
fn meeting(side: &Sides, mark: Option<&Mark>, accepted: &Way) -> Option<Way> {
    let stands = fs::symlink_metadata(&side.real).is_ok();
    match accepted {
        Way::Remove => (!stands).then_some(Way::Stands),
        _ => {
            if matches!(accepted, Way::Copy) && undo::same_files(&side.real, &side.copy) {
                return Some(Way::Stands);
            }
            let old = mark.filter(|mark| mark.base).and_then(|_| text_of(&side.base))?;
            let new = match accepted {
                Way::Text(text) => text.clone(),
                _ => text_of(&side.copy)?,
            };
            undo::merge(&old, &text_of(&side.real)?, &new).map(Way::Text)
        }
    }
}

// The text with only some of its changes.
fn with_blocks(old: &str, new: &str, blocks: &[usize]) -> String {
    let base: Vec<String> = split(old).into_iter().map(String::from).collect();
    let made: Vec<String> = split(new).into_iter().map(String::from).collect();
    let mut out = String::new();
    let mut at = 0usize;
    for (n, (from, to, lines)) in undo::hunks(&base, &made).into_iter().enumerate() {
        if !blocks.contains(&(n + 1)) {
            continue;
        }
        base[at..from].iter().chain(&lines).for_each(|line| out.push_str(line));
        at = to;
    }
    base[at..].iter().for_each(|line| out.push_str(line));
    out
}

fn write_way(side: &Sides, way: &Way) -> Result<(), String> {
    if fs::symlink_metadata(&side.real).is_ok_and(|about| !about.is_file()) && !matches!(way, Way::Stands) {
        return Err(String::from("something else stands in its place"));
    }
    let made_room = || side.real.parent().map_or(Ok(()), fs::create_dir_all).map_err(|problem| problem.to_string());
    match way {
        Way::Stands => Ok(()),
        Way::Remove => {
            fs::remove_file(&side.real).or_else(|problem| if problem.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(problem) }).map_err(|problem| problem.to_string())?;
            // A folder with nothing left in it goes as well, when it is gone from the copy.
            let mut pair = (side.real.parent(), side.copy.parent());
            while let (Some(real), Some(copy)) = pair {
                if copy.exists() || fs::remove_dir(real).is_err() {
                    break;
                }
                pair = (real.parent(), copy.parent());
            }
            Ok(())
        }
        Way::Text(text) => {
            made_room()?;
            let mode = stat_of(&side.copy).and_then(|stat| stat.mode);
            undo::write_whole(&side.real, text.as_bytes(), mode)
        }
        Way::Copy => {
            made_room()?;
            let beside = undo::beside(&side.real);
            let mode = stat_of(&side.copy).and_then(|stat| stat.mode);
            copy_file(&side.copy, &beside).and_then(|()| undo::settle(&beside, &side.real, mode)).map_err(|problem| {
                let _ = fs::remove_file(&beside);
                problem.to_string()
            })
        }
    }
}

// What was taken over is what the copy is compared with from now on.
fn advance(name: &str, side: &Sides, accepted: &Way, marks: &mut Marks) {
    let had = marks.get(name).copied();
    let real = stat_of(&side.real);
    match accepted {
        Way::Remove => {
            let _ = fs::remove_file(&side.base);
            marks.remove(name);
        }
        Way::Text(text) => {
            if let Some(over) = side.base.parent() {
                let _ = fs::create_dir_all(over);
            }
            let base = undo::write_whole(&side.base, text.as_bytes(), Some(0o600)).is_ok();
            // The rest of the changes is still to be found in the copy.
            marks.insert(name.to_string(), Mark { real: None, copy: had.and_then(|mark| mark.copy).or(real), base });
        }
        _ => {
            let copy = stat_of(&side.copy);
            let small = copy.is_some_and(|stat| stat.size <= MOST_BASE_ONE);
            let _ = fs::remove_file(&side.base);
            let base = small && copy_file(&side.copy, &side.base).is_ok();
            // Where a change of the user was kept, the project differs from the copy, and says so.
            let same = undo::same_files(&side.real, &side.copy);
            marks.insert(name.to_string(), Mark { real: real.filter(|_| same), copy, base });
        }
    }
}

/// Let a change go: the file of the copy is again as it was.
pub fn drop_changes(chat: &str, names: &[String]) -> Result<Done, String> {
    let turn = turn_of(chat);
    let _kept = turn.lock().map_err(|_| "The program is closing")?;
    let mut info = read_info(chat).filter(|info| !info.closed).ok_or("The copy is not there")?;
    let mut marks = read_marks(chat);
    let mut out = Done::default();
    let step = store::new_id();
    let mut firsts: Vec<(String, PathBuf, First)> = Vec::new();
    for name in names {
        if !is_name(name) {
            return Err(format!("'{name}' is no file of the project"));
        }
        let side = sides(chat, &info.real, name);
        let first = changes::first_now(&side.copy);
        let done = match marks.get(name) {
            None => fs::remove_file(&side.copy).map_err(|problem| problem.to_string()),
            Some(mark) => {
                // A large file was not kept, but the project still has it when the user left it alone.
                let from = if mark.base { &side.base } else { &side.real };
                if !mark.base && !untouched(&side, Some(mark)) {
                    Err(String::from("what it held before is not kept"))
                } else {
                    let mode = mark.copy.and_then(|stat| stat.mode);
                    let beside = undo::beside(&side.copy);
                    side.copy.parent().map_or(Ok(()), fs::create_dir_all)
                        .and_then(|()| copy_file(from, &beside))
                        .and_then(|()| undo::settle(&beside, &side.copy, mode))
                        .map_err(|problem| problem.to_string())
                }
            }
        };
        match done {
            Ok(()) => {
                if let Some(mark) = marks.get_mut(name) {
                    mark.copy = stat_of(&side.copy);
                }
                firsts.push((name.clone(), side.copy, first));
                out.done.push(name.clone());
            }
            Err(why) => out.failed.push((name.clone(), why)),
        }
    }
    if !out.done.is_empty() {
        let named: Vec<(String, &Path, &First)> = firsts.iter().map(|(name, path, first)| (name.clone(), path.as_path(), first)).collect();
        undo::keep(&undo_name(chat), &step, &named)?;
        write_marks(chat, &marks)?;
        info.steps.push(Step { id: step.clone(), dropped: true, when: store::now_secs(), files: out.done.clone(), back: false });
        write_info(chat, &info)?;
        out.step = step;
    }
    Ok(out)
}

/// Take a step back. Nothing is written when one of its files was changed since, but with `over`.
pub fn step_back(chat: &str, id: &str, over: bool) -> Result<undo::Moved, String> {
    let turn = turn_of(chat);
    let _kept = turn.lock().map_err(|_| "The program is closing")?;
    let mut info = read_info(chat).ok_or("There is nothing to take back")?;
    let at = info.steps.iter().position(|one| one.id == id && !one.back).ok_or("This was taken back already")?;
    if info.steps[at].dropped && info.closed {
        return Err(String::from("The copy these changes were in is gone"));
    }
    let made = undo::take(&undo_name(chat), id, None, false, over)?;
    if !made.changed.is_empty() {
        return Ok(made);
    }
    if !info.steps[at].dropped && !info.closed {
        // The change is only in the copy again, so it is compared with what it was compared with before.
        let held = step_room(chat, id);
        let old: HashMap<String, Option<Mark>> =
            fs::read(held.join("files.json")).ok().and_then(|words| serde_json::from_slice(&words).ok()).unwrap_or_default();
        let mut marks = read_marks(chat);
        for (name, mark) in old {
            let side = sides(chat, &info.real, &name);
            let _ = fs::remove_file(&side.base);
            match mark {
                Some(mut mark) => {
                    if mark.base {
                        mark.base = copy_file(&held.join("base").join(&name), &side.base).is_ok();
                    }
                    if undo::same_files(&side.real, &side.base) {
                        mark.real = stat_of(&side.real);
                    }
                    marks.insert(name, mark);
                }
                None => {
                    marks.remove(&name);
                }
            }
        }
        write_marks(chat, &marks)?;
    }
    info.steps[at].back = true;
    write_info(chat, &info)?;
    Ok(made)
}

/// Bring what the user changed in the project since into the copy. Files both changed in the same place
/// are left alone, and are named as clashes.
pub fn refresh(chat: &str) -> Result<Done, String> {
    let turn = turn_of(chat);
    let mut kept = turn.lock().map_err(|_| "The program is closing")?;
    let info = read_info(chat).filter(|info| !info.closed).ok_or("The copy is not there")?;
    let newer = pending_in(chat, &mut kept).newer;
    let mut marks = read_marks(chat);
    let mut out = Done::default();
    for name in newer {
        let side = sides(chat, &info.real, &name);
        let mark = marks.get(&name).copied();
        let mine = change_of(&name, &side, mark.as_ref()).is_some();
        let theirs = stat_of(&side.real);
        let written: Result<bool, String> = if !mine {
            match theirs {
                None => fs::remove_file(&side.copy).map(|()| true).map_err(|problem| problem.to_string()),
                Some(stat) => {
                    let beside = undo::beside(&side.copy);
                    side.copy.parent().map_or(Ok(()), fs::create_dir_all)
                        .and_then(|()| copy_file(&side.real, &beside))
                        .and_then(|()| undo::settle(&beside, &side.copy, stat.mode))
                        .map(|()| true)
                        .map_err(|problem| problem.to_string())
                }
            }
        } else {
            let texts = (text_of(&side.base).filter(|_| mark.is_some_and(|mark| mark.base)), text_of(&side.copy), text_of(&side.real));
            match texts {
                (Some(base), Some(copy), Some(real)) => match undo::merge(&base, &copy, &real) {
                    Some(text) => undo::write_whole(&side.copy, text.as_bytes(), None).map(|()| true),
                    None => Ok(false),
                },
                _ => Ok(false),
            }
        };
        match written {
            Ok(false) => out.clash.push(name),
            Err(why) => out.failed.push((name, why)),
            Ok(true) => {
                if mine {
                    out.merged.push(name.clone());
                }
                let _ = fs::remove_file(&side.base);
                match theirs {
                    None => {
                        marks.remove(&name);
                    }
                    Some(stat) => {
                        let base = stat.size <= MOST_BASE_ONE && copy_file(&side.real, &side.base).is_ok();
                        let copy = if mine { mark.and_then(|mark| mark.copy) } else { stat_of(&side.copy) };
                        marks.insert(name.clone(), Mark { real: theirs, copy, base });
                    }
                }
                out.done.push(name);
            }
        }
    }
    if !out.done.is_empty() {
        write_marks(chat, &marks)?;
    }
    Ok(out)
}

// ---- the end of a copy

/// Close the copy. What was not taken over is gone with it, but the files the user attached to the chat
/// come back to the project, for the chat still shows them.
pub fn close(chat: &str) -> Result<(), String> {
    program::stop(chat);
    let turn = turn_of(chat);
    let mut kept = turn.lock().map_err(|_| "The program is closing")?;
    let Some(mut info) = read_info(chat).filter(|info| !info.closed) else { return Ok(()) };
    let (from, to) = (attach::shelf(&place(chat, &info.real)), attach::shelf(&info.real));
    for one in fs::read_dir(&from).into_iter().flatten().flatten() {
        let there = to.join(one.file_name());
        if !there.exists() && one.file_type().is_ok_and(|kind| kind.is_file()) {
            fs::create_dir_all(&to).and_then(|()| copy_file(&one.path(), &there)).map_err(|problem| format!("The attachments of the chat could not be brought back: {problem}"))?;
        }
    }
    info.closed = true;
    write_info(chat, &info)?;
    kept.files.clear();
    let room = room_of(chat);
    for part in ["work", "before", "base", "pictures"] {
        making::remove_tree(&room.join(part));
    }
    let _ = fs::remove_file(room.join("files.json"));
    Ok(())
}

/// The chat is removed, and everything of its copy with it.
pub fn forget(chat: &str) {
    program::stop(chat);
    stop_making(chat);
    let room = room_of(chat);
    if chat.is_empty() || !room.is_dir() {
        return;
    }
    let turn = turn_of(chat);
    let _kept = turn.lock();
    making::remove_tree(&room);
    undo::sweep(&undo_name(chat), &[]);
    if let Ok(mut all) = REALS.lock() {
        all.remove(&store::sanitize_name(chat));
    }
    if let Ok(mut all) = TURNS.lock() {
        all.remove(chat);
    }
}

/// What the tab shows besides the files.
pub fn about(chat: &str) -> Value {
    let Some(info) = read_info(chat) else { return json!({ "made": false, "steps": [] }) };
    json!({
        "made": !info.closed,
        "when": info.made,
        "real": info.real.display().to_string(),
        "left_out": info.left_out.iter().map(|(name, size)| json!({ "name": name, "size": size })).collect::<Vec<_>>(),
        "steps": info.steps,
        "command": info.command,
    })
}

/// Whether a place is in a copy that is not there any more.
pub fn is_gone(place: &Path) -> bool {
    let root = root();
    let Ok(rest) = place.strip_prefix(&root) else { return false };
    let mut parts = rest.components();
    let work = root.join(parts.by_ref().take(2).collect::<PathBuf>());
    rest.components().nth(1).is_some_and(|part| part.as_os_str() == "work") && !work.is_dir()
}

/// The folders of a build that are not in the copy, for the model.
pub fn left_out(chat: &str) -> Vec<String> {
    read_info(chat).map(|info| info.left_out.into_iter().map(|(name, _)| name).collect()).unwrap_or_default()
}

/// Copy one file, with what the disk says of it. Its blocks are shared where the disk can do that.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let about = fs::symlink_metadata(from)?;
    if let Some(over) = to.parent() {
        fs::create_dir_all(over)?;
    }
    if undo::share(from, to) {
        fs::set_permissions(to, about.permissions())?;
    } else {
        fs::copy(from, to)?;
    }
    if let Ok(when) = about.modified() {
        // A file that may not be written can still be given a time by its owner, but not everywhere.
        let file = fs::File::open(to)?;
        if file.set_modified(when).is_err() {
            let _ = fs::OpenOptions::new().write(true).open(to).and_then(|file| file.set_modified(when));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

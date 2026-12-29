//! Taking back what an answer changed on the disk, one file or all of them, and bringing it again.
//!
//! `crate::changes` finds the files an answer changed and what they held before. That is kept here,
//! in the folder of the data, as long as a message of the chat still shows the change: the contents
//! by their mark, so a file that is changed again and again is kept once for each state, and a list
//! for every answer that says which file had which.
//!
//! Before anything is written, every file is compared with what the answer left. One that was changed
//! since is not written over: when it is a text and the later change is somewhere else in it, only the
//! lines of the answer are taken back; otherwise nothing at all is done and the user is asked.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::changes::{mode_of, read_now, First, Held};
use crate::{config, workspace};

// The most of what the answer left in a file that is kept beside what was there before.
const MOST_AFTER: u64 = 2 * 1024 * 1024;
// The longest text two later changes are looked for in.
const MOST_MERGED: usize = 20_000;

fn folder() -> PathBuf {
    config::paths().data.join("undo")
}

fn folder_of(chat: &str) -> PathBuf {
    folder().join(crate::store::sanitize_name(chat))
}

// ---- a copy on the disk of a file that is too large for the memory

/// A copy put aside. It goes when nothing holds it any more.
#[derive(Debug)]
pub(crate) struct Aside(PathBuf);

impl Aside {
    pub fn place(&self) -> &Path {
        &self.0
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn new_aside() -> Option<PathBuf> {
    static SWEPT: Once = Once::new();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let place = folder().join("aside");
    fs::create_dir_all(&place).ok()?;
    // What a run that ended badly left behind.
    SWEPT.call_once(|| {
        let own = format!("{}-", std::process::id());
        for one in fs::read_dir(&place).into_iter().flatten().flatten() {
            let old = one.metadata().and_then(|about| about.modified()).ok().and_then(|when| when.elapsed().ok());
            if !one.file_name().to_string_lossy().starts_with(&own) && old.is_some_and(|old| old.as_secs() > 24 * 3600) {
                let _ = fs::remove_file(one.path());
            }
        }
    });
    Some(place.join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
}

// A copy that shares the blocks of the file, where the disk can do that. It takes no time and no room.
#[cfg(target_os = "linux")]
pub(crate) fn share(from: &Path, to: &Path) -> bool {
    use std::os::fd::AsRawFd;
    const FICLONE: libc::c_ulong = 0x4004_9409;
    let (Ok(source), Ok(made)) = (fs::File::open(from), fs::File::create(to)) else { return false };
    // SAFETY: both descriptors are open for as long as the call lasts.
    let done = unsafe { libc::ioctl(made.as_raw_fd(), FICLONE as _, source.as_raw_fd()) } == 0;
    if !done {
        let _ = fs::remove_file(to);
    }
    done
}

#[cfg(target_os = "macos")]
pub(crate) fn share(from: &Path, to: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let name = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes()).ok();
    let (Some(from), Some(to)) = (name(from), name(to)) else { return false };
    // SAFETY: both names end with a zero and live as long as the call.
    unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) == 0 }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn share(_from: &Path, _to: &Path) -> bool {
    false
}

/// Put a copy of the file aside. `room` is how much may still be copied; a shared copy costs none.
pub(crate) fn put_aside(path: &Path, size: u64, room: &mut u64) -> Option<Aside> {
    let made = Aside(new_aside()?);
    if share(path, &made.0) {
        return Some(made);
    }
    if size > *room {
        return None;
    }
    let copied = fs::copy(path, &made.0).ok()?;
    *room = room.saturating_sub(copied);
    Some(made)
}

/// Put aside what git holds under this name, when it is as long as the file was.
pub(crate) fn from_git(root: &Path, name: &str, size: u64) -> Option<Aside> {
    let made = Aside(new_aside()?);
    let out = fs::File::create(&made.0).ok()?;
    let done = workspace::git_command(root)
        .args(["cat-file", "blob", name])
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    (done && fs::metadata(&made.0).is_ok_and(|about| about.len() == size)).then_some(made)
}

/// Whether two files hold the same.
pub(crate) fn same_files(a: &Path, b: &Path) -> bool {
    let sizes = (fs::symlink_metadata(a), fs::symlink_metadata(b));
    let (Ok(one), Ok(two)) = sizes else { return false };
    if !one.is_file() || !two.is_file() || one.len() != two.len() {
        return false;
    }
    let (Ok(one), Ok(two)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut one, mut two) = (BufReader::with_capacity(1 << 17, one), BufReader::with_capacity(1 << 17, two));
    let (mut left, mut right) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let Ok(read) = one.read(&mut left) else { return false };
        if read == 0 {
            return true;
        }
        if two.read_exact(&mut right[..read]).is_err() || left[..read] != right[..read] {
            return false;
        }
    }
}

// ---- what is kept

// What a file held at one moment, as the list of an answer says it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum State {
    // The file was not there.
    Nothing,
    // The contents are kept under this mark.
    Kept(String),
    // The contents are not kept, but they can be told apart from others.
    Seen(String),
    Lost,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    place: PathBuf,
    was: State,
    #[serde(default)]
    was_mode: Option<u32>,
    // What the answer left.
    now: State,
    #[serde(default)]
    now_mode: Option<u32>,
    // The folders that were made for the file, the deepest first.
    #[serde(default)]
    made: Vec<PathBuf>,
    // What was there when the user took the change back, to bring it again.
    #[serde(default)]
    back: Option<State>,
}

type List = BTreeMap<String, Entry>;

// One at a time: two lists of a chat share their contents.
static TURN: Mutex<()> = Mutex::new(());

fn mark_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mark_of_file(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut mark = Sha256::new();
    let mut piece = vec![0u8; 1 << 17];
    loop {
        let read = file.read(&mut piece).ok()?;
        if read == 0 {
            return Some(mark.finalize().iter().map(|byte| format!("{byte:02x}")).collect());
        }
        mark.update(&piece[..read]);
    }
}

fn list_place(chat: &str, set: &str) -> PathBuf {
    folder_of(chat).join(format!("{}.json", crate::store::sanitize_name(set)))
}

fn read_list(chat: &str, set: &str) -> Option<List> {
    serde_json::from_slice(&fs::read(list_place(chat, set)).ok()?).ok()
}

fn write_list(chat: &str, set: &str, list: &List) -> Result<(), String> {
    let place = list_place(chat, set);
    let words = serde_json::to_vec(list).map_err(|problem| problem.to_string())?;
    write_whole(&place, &words, None)
}

// A file is written beside its place and moved there, so it is never half written.
pub(crate) fn write_whole(place: &Path, bytes: &[u8], mode: Option<u32>) -> Result<(), String> {
    let beside = beside(place);
    let made = fs::write(&beside, bytes).and_then(|()| settle(&beside, place, mode));
    made.map_err(|problem| {
        let _ = fs::remove_file(&beside);
        problem.to_string()
    })
}

pub(crate) fn beside(place: &Path) -> PathBuf {
    let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
    place.with_file_name(format!(".{name}.{}.natter", crate::store::new_id()))
}

pub(crate) fn settle(made: &Path, place: &Path, mode: Option<u32>) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let kept = mode.or_else(|| fs::metadata(place).ok().map(|about| about.permissions().mode() & 0o7777));
        if let Some(mode) = kept {
            fs::set_permissions(made, fs::Permissions::from_mode(mode))?;
        }
    }
    #[cfg(not(unix))]
    let _ = mode;
    fs::rename(made, place)
}

fn hold_bytes(chat: &str, bytes: &[u8]) -> Result<State, String> {
    let mark = mark_of(bytes);
    let place = folder_of(chat).join("held").join(&mark);
    if !place.is_file() {
        fs::create_dir_all(place.parent().unwrap_or(&place)).map_err(|problem| problem.to_string())?;
        write_whole(&place, bytes, Some(0o600))?;
    }
    Ok(State::Kept(mark))
}

fn hold_file(chat: &str, from: &Path) -> Result<State, String> {
    let mark = mark_of_file(from).ok_or("a file could not be read")?;
    let place = folder_of(chat).join("held").join(&mark);
    if !place.is_file() {
        fs::create_dir_all(place.parent().unwrap_or(&place)).map_err(|problem| problem.to_string())?;
        if !share(from, &place) {
            fs::copy(from, &place).map_err(|problem| problem.to_string())?;
        }
    }
    Ok(State::Kept(mark))
}

fn hold(chat: &str, held: &Held) -> Result<State, String> {
    match held {
        Held::Nothing => Ok(State::Nothing),
        Held::Bytes(bytes) => hold_bytes(chat, bytes),
        Held::Aside(copy) => hold_file(chat, copy.place()),
        Held::Unknown => Ok(State::Lost),
    }
}

// What stands at a place now. A small file is kept, a large one is only told apart.
fn hold_now(chat: &str, path: &Path) -> Result<State, String> {
    match read_now(path) {
        Held::Unknown if fs::symlink_metadata(path).is_ok_and(|about| about.is_file()) => {
            Ok(mark_of_file(path).map_or(State::Lost, State::Seen))
        }
        held => hold(chat, &held),
    }
}

fn mode_now(path: &Path) -> Option<u32> {
    fs::symlink_metadata(path).ok().and_then(|about| mode_of(&about))
}

/// Keep what these files held before an answer, and what the answer left in them. The names of those
/// that cannot be taken back return.
pub(crate) fn keep(chat: &str, set: &str, files: &[(String, &Path, &First)]) -> Result<HashSet<String>, String> {
    let _turn = TURN.lock();
    let mut lost = HashSet::new();
    if files.is_empty() {
        return Ok(lost);
    }
    fs::create_dir_all(folder_of(chat)).map_err(|problem| problem.to_string())?;
    let mut list = read_list(chat, set).unwrap_or_default();
    for (name, place, first) in files {
        let was = match list.get(name) {
            Some(entry) => entry.was.clone(),
            None => hold(chat, &first.held)?,
        };
        if was == State::Lost {
            lost.insert(name.clone());
        }
        list.insert(name.clone(), Entry {
            place: place.to_path_buf(),
            was,
            was_mode: first.mode,
            now: hold_now(chat, place)?,
            now_mode: mode_now(place),
            made: first.made.clone(),
            back: None,
        });
    }
    write_list(chat, set, &list)?;
    drop_unnamed(chat);
    Ok(lost)
}

// The contents no list names any more.
fn drop_unnamed(chat: &str) {
    let place = folder_of(chat);
    let mut named = HashSet::new();
    for one in fs::read_dir(&place).into_iter().flatten().flatten() {
        if one.path().extension().is_some_and(|end| end == "json") {
            let Some(list) = fs::read(one.path()).ok().and_then(|words| serde_json::from_slice::<List>(&words).ok()) else { return };
            for entry in list.into_values() {
                for state in [Some(entry.was), Some(entry.now), entry.back].into_iter().flatten() {
                    if let State::Kept(mark) = state {
                        named.insert(mark);
                    }
                }
            }
        }
    }
    for one in fs::read_dir(place.join("held")).into_iter().flatten().flatten() {
        if !named.contains(one.file_name().to_string_lossy().as_ref()) {
            let _ = fs::remove_file(one.path());
        }
    }
}

/// Let go of everything of a chat but what these sets need.
pub(crate) fn sweep(chat: &str, carried: &[&str]) {
    let _turn = TURN.lock();
    let place = folder_of(chat);
    if carried.is_empty() {
        let _ = fs::remove_dir_all(&place);
        return;
    }
    let mut any = false;
    for one in fs::read_dir(&place).into_iter().flatten().flatten() {
        let name = one.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".json").is_some_and(|set| !carried.contains(&set)) {
            any |= fs::remove_file(one.path()).is_ok();
        }
    }
    if any {
        drop_unnamed(chat);
    }
}

// ---- taking back

/// What came of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// The files that are as the user asked now.
    pub done: Vec<String>,
    /// Those of them where a later change was left in place.
    pub merged: Vec<String>,
    /// The files that were changed since, over which nothing was written.
    pub changed: Vec<String>,
    /// The files that could not be moved, each with the reason.
    pub failed: Vec<(String, String)>,
}

enum Step {
    Remove,
    Write(Vec<u8>),
    Copy(PathBuf),
}

/// Take back what one answer changed: one file of it, or all when none is named. With `again`, bring
/// back what was taken. Nothing is done when a file was changed since, but with `over`.
pub fn take(chat: &str, set: &str, path: Option<&str>, again: bool, over: bool) -> Result<Moved, String> {
    let _turn = TURN.lock();
    let mut list = read_list(chat, set).ok_or("What these files held before is not kept any more")?;
    let mut out = Moved::default();
    let mut steps: Vec<(String, Step, State)> = Vec::new();
    if list.iter().any(|(_, entry)| crate::safecopy::is_gone(&entry.place)) {
        return Err(String::from("These changes were made in a safe copy that is closed now. What was taken over from it can be taken back in the Safe copy tab."));
    }
    for (name, entry) in &list {
        if path.is_some_and(|one| one != name) || entry.back.is_some() != again {
            continue;
        }
        // From where to where: what the file should hold now, and what it held when it was left.
        let (wanted, left) = if again {
            (entry.back.clone().unwrap_or(State::Lost), entry.was.clone())
        } else {
            (entry.was.clone(), entry.now.clone())
        };
        if matches!(wanted, State::Lost | State::Seen(_)) {
            out.failed.push((name.clone(), String::from("what it held is not kept")));
            continue;
        }
        let stands = match hold_now(chat, &entry.place) {
            Ok(stands) => stands,
            Err(problem) => {
                out.failed.push((name.clone(), problem));
                continue;
            }
        };
        let step = match &wanted {
            State::Kept(mark) => Step::Copy(folder_of(chat).join("held").join(mark)),
            _ => Step::Remove,
        };
        if stands == left || stands == wanted || over {
            steps.push((name.clone(), step, stands));
            continue;
        }
        match merged(chat, &left, &stands, &wanted) {
            Some(text) => {
                out.merged.push(name.clone());
                steps.push((name.clone(), Step::Write(text), stands));
            }
            None => out.changed.push(name.clone()),
        }
    }
    if !out.changed.is_empty() {
        return Ok(Moved { changed: out.changed, ..Moved::default() });
    }
    for (name, step, stands) in steps {
        let Some(entry) = list.get_mut(&name) else { continue };
        let mode = if again { entry.now_mode } else { entry.was_mode };
        match write_step(entry, step, mode) {
            Ok(()) => {
                entry.back = (!again).then_some(stands);
                if again {
                    entry.now = hold_now(chat, &entry.place).unwrap_or(State::Lost);
                }
                out.done.push(name);
            }
            Err(problem) => out.failed.push((name, problem)),
        }
    }
    if !again {
        // A folder is written down with the first file that was put into it, and that one may go before
        // the others do. So the folders are looked at once more when all files are gone.
        let mut made: Vec<&PathBuf> = list.values().filter(|entry| entry.back.is_some()).flat_map(|entry| &entry.made).collect();
        made.sort_by_key(|one| std::cmp::Reverse(one.components().count()));
        for one in made {
            let _ = fs::remove_dir(one);
        }
    }
    out.merged.retain(|name| out.done.contains(name));
    write_list(chat, set, &list)?;
    drop_unnamed(chat);
    Ok(out)
}

fn write_step(entry: &Entry, step: Step, mode: Option<u32>) -> Result<(), String> {
    let words = |problem: std::io::Error| problem.to_string();
    let place = &entry.place;
    if fs::symlink_metadata(place).is_ok_and(|about| !about.is_file()) {
        return Err(String::from("something else stands in its place"));
    }
    if let Step::Remove = step {
        match fs::remove_file(place) {
            Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => return Err(problem.to_string()),
            _ => {}
        }
        // Only a folder with nothing left in it goes.
        for one in &entry.made {
            let _ = fs::remove_dir(one);
        }
        return Ok(());
    }
    if let Some(over) = place.parent() {
        fs::create_dir_all(over).map_err(words)?;
    }
    match step {
        Step::Write(bytes) => write_whole(place, &bytes, None),
        Step::Copy(from) => {
            let made = beside(place);
            let done = if share(&from, &made) { Ok(0) } else { fs::copy(&from, &made) };
            done.and_then(|_| settle(&made, place, mode)).map_err(|problem| {
                let _ = fs::remove_file(&made);
                problem.to_string()
            })
        }
        Step::Remove => Ok(()),
    }
}

// The file with the change of the answer taken out, and what came later left in. Nothing when one of
// the three is no text, or both changed the same place.
fn merged(chat: &str, left: &State, stands: &State, wanted: &State) -> Option<Vec<u8>> {
    let text = |state: &State| match state {
        State::Kept(mark) => {
            let place = folder_of(chat).join("held").join(mark);
            let about = fs::metadata(&place).ok()?;
            if about.len() > MOST_AFTER {
                return None;
            }
            String::from_utf8(fs::read(place).ok()?).ok().filter(|text| !text.contains('\0'))
        }
        _ => None,
    };
    merge(&text(left)?, &text(stands)?, &text(wanted)?).map(String::into_bytes)
}

/// Every change from one text to another: which lines of the first it takes out, and what it puts there.
pub(crate) fn hunks(base: &[String], new: &[String]) -> Vec<(usize, usize, Vec<String>)> {
    let old: Vec<&str> = base.iter().map(String::as_str).collect();
    let new: Vec<&str> = new.iter().map(String::as_str).collect();
    let mut out: Vec<(usize, usize, Vec<String>)> = Vec::new();
    let mut at = 0usize;
    let mut open = false;
    for line in workspace::compare(&old, &new) {
        if line.kind == ' ' {
            at += 1;
            open = false;
            continue;
        }
        if !open {
            out.push((at, at, Vec::new()));
            open = true;
        }
        let Some(last) = out.last_mut() else { continue };
        if line.kind == '-' {
            at += 1;
            last.1 = at;
        } else {
            last.2.push(line.text);
        }
    }
    out
}

// Two changes of one text put together, when they are in different places of it.
pub(crate) fn merge(base: &str, one: &str, two: &str) -> Option<String> {
    let split = |text: &str| -> Vec<String> { text.split_inclusive('\n').map(String::from).collect() };
    let (base, one, two) = (split(base), split(one), split(two));
    if base.len().max(one.len()).max(two.len()) > MOST_MERGED {
        return None;
    }
    let (first, second) = (hunks(&base, &one), hunks(&base, &two));
    let mut all: Vec<(usize, usize, Vec<String>)> = first.clone();
    for hunk in second {
        if first.contains(&hunk) {
            continue;
        }
        if first.iter().any(|other| hunk.0 <= other.1 && other.0 <= hunk.1) {
            return None;
        }
        all.push(hunk);
    }
    all.sort_by_key(|hunk| (hunk.0, hunk.1));
    let mut out = String::new();
    let mut at = 0usize;
    for (from, to, lines) in all {
        base[at..from].iter().chain(&lines).for_each(|line| out.push_str(line));
        at = to;
    }
    base[at..].iter().for_each(|line| out.push_str(line));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::Real;
    use crate::changes::{self, Touch};
    use crate::editfile;

    fn setup(name: &str) -> PathBuf {
        config::set_data_dir(PathBuf::from("uidata/changes-tests"));
        let _ = config::ensure_dirs();
        crate::migrate::mark_ran(&config::paths().data);
        let room = std::env::temp_dir().join(format!("natter-undo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(&room).unwrap();
        room.real().unwrap()
    }

    fn command(chat: &str, room: &Path, text: &str, work: impl FnOnce()) -> Option<changes::Set> {
        let touch = Touch::Command { text: text.to_string(), outside: true };
        changes::before(chat, room, &touch, false);
        work();
        changes::after(chat, room, &touch)
    }

    fn read(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap_or_else(|_| String::from("(none)"))
    }

    #[test]
    fn a_new_folder_goes_with_its_last_file_unless_the_user_uses_it() {
        let _turn = config::test_turn();
        let room = setup("folder");
        let chat = "undofffff1";
        // One file after the other, so only the first of them is written down with the folders.
        let files = ["new/a.txt", "new/deep/b.txt", "new/z.txt"];
        let firsts: Vec<(String, PathBuf, First)> = files
            .iter()
            .map(|name| {
                let place = room.join(name);
                let first = changes::first_now(&place);
                fs::create_dir_all(place.parent().unwrap()).unwrap();
                fs::write(&place, "x\n").unwrap();
                (String::from(*name), place, first)
            })
            .collect();
        let named: Vec<(String, &Path, &First)> = firsts.iter().map(|(name, place, first)| (name.clone(), place.as_path(), first)).collect();
        keep(chat, "one", &named).unwrap();
        assert_eq!(take(chat, "one", None, false, false).unwrap().done.len(), 3);
        assert!(!room.join("new").exists());
        assert_eq!(take(chat, "one", None, true, false).unwrap().done.len(), 3);
        assert_eq!(read(room.join("new/deep/b.txt")), "x\n");
        fs::write(room.join("new/mine.txt"), "mine\n").unwrap();
        take(chat, "one", None, false, false).unwrap();
        assert!(!room.join("new/deep").exists() && read(room.join("new/mine.txt")) == "mine\n");
    }

    #[test]
    fn what_a_command_changed_is_taken_back_and_brought_again() {
        let _turn = config::test_turn();
        let room = setup("all");
        let chat = "undoaaaaa1";
        let large = vec![7u8; 3 * 1024 * 1024];
        fs::write(room.join("a.txt"), "one\ntwo\n").unwrap();
        fs::write(room.join("gone.sh"), "echo\n").unwrap();
        fs::write(room.join("large.bin"), &large).unwrap();
        fs::write(room.join("odd.txt"), [b'a', 0xff, b'\n']).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(room.join("gone.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        changes::begin(chat, &[]);
        let set = command(chat, &room, "make all", || {
            fs::write(room.join("a.txt"), "one\n2\n").unwrap();
            fs::remove_file(room.join("gone.sh")).unwrap();
            fs::create_dir_all(room.join("new/deep")).unwrap();
            fs::write(room.join("new/deep/b.txt"), "b\n").unwrap();
            fs::write(room.join("large.bin"), vec![8u8; 3 * 1024 * 1024]).unwrap();
            fs::write(room.join("odd.txt"), "plain\n").unwrap();
        })
        .unwrap();
        assert!(set.files.iter().all(|one| !one.lost), "{set:?}");
        // One file alone.
        let one = take(chat, &set.id, Some("a.txt"), false, false).unwrap();
        assert_eq!(one.done, ["a.txt"]);
        assert_eq!((read(room.join("a.txt")), room.join("gone.sh").exists()), ("one\ntwo\n".into(), false));
        // The rest.
        let rest = take(chat, &set.id, None, false, false).unwrap();
        assert_eq!(rest.done.len(), 4, "{rest:?}");
        assert!(!room.join("new").exists(), "the folders made for a file go with it");
        assert_eq!(fs::read(room.join("large.bin")).unwrap(), large);
        assert_eq!(fs::read(room.join("odd.txt")).unwrap(), [b'a', 0xff, b'\n']);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(room.join("gone.sh")).unwrap().permissions().mode() & 0o777, 0o755);
        }
        // Nothing is left to take back.
        assert_eq!(take(chat, &set.id, None, false, false).unwrap(), Moved::default());
        // And again. The large file was not kept, so it says so.
        let again = take(chat, &set.id, None, true, false).unwrap();
        assert_eq!(again.done.len(), 4);
        assert_eq!(again.failed.len(), 1, "{again:?}");
        assert_eq!((read(room.join("a.txt")), read(room.join("new/deep/b.txt"))), ("one\n2\n".into(), "b\n".into()));
        assert!(!room.join("gone.sh").exists());
        changes::drop_chat(chat);
        assert!(!folder_of(chat).exists());
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn a_later_change_is_left_in_place_or_asked_about() {
        let _turn = config::test_turn();
        let room = setup("later");
        let chat = "undoaaaaa2";
        let text = |a: &str, b: &str| format!("{a}\n2\n3\n4\n5\n{b}\n");
        fs::write(room.join("a.txt"), text("1", "6")).unwrap();
        fs::write(room.join("b.txt"), "b\n").unwrap();
        changes::begin(chat, &[]);
        let set = command(chat, &room, "sed", || {
            fs::write(room.join("a.txt"), text("one", "6")).unwrap();
            fs::write(room.join("b.txt"), "bee\n").unwrap();
        })
        .unwrap();
        // The user changed another line of the first file, and the same one of the second.
        fs::write(room.join("a.txt"), text("one", "six")).unwrap();
        fs::write(room.join("b.txt"), "mine\n").unwrap();
        let asked = take(chat, &set.id, None, false, false).unwrap();
        assert_eq!(asked, Moved { changed: vec!["b.txt".into()], ..Moved::default() });
        assert_eq!(read(room.join("a.txt")), text("one", "six"), "nothing is done before the user said so");
        let one = take(chat, &set.id, Some("a.txt"), false, false).unwrap();
        assert_eq!((one.done, one.merged), (vec![String::from("a.txt")], vec![String::from("a.txt")]));
        assert_eq!(read(room.join("a.txt")), text("1", "six"));
        let over = take(chat, &set.id, Some("b.txt"), false, true).unwrap();
        assert_eq!((over.done.len(), read(room.join("b.txt"))), (1, "b\n".into()));
        // What was written over comes back.
        take(chat, &set.id, Some("b.txt"), true, false).unwrap();
        assert_eq!(read(room.join("b.txt")), "mine\n");
        changes::drop_chat(chat);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn a_command_is_followed_out_of_the_folder_where_it_names_a_place() {
        let _turn = config::test_turn();
        let room = setup("out");
        let other = setup("out-other");
        let chat = "undoaaaaa3";
        fs::write(other.join("c.conf"), "old\n").unwrap();
        fs::create_dir_all(other.join("sub")).unwrap();
        fs::write(other.join("sub/d.txt"), "d\n").unwrap();
        fs::write(room.join("in.txt"), "in\n").unwrap();
        changes::begin(chat, &[]);
        let text = format!("sed -i s/old/new/ '{0}/c.conf' && cd {0}/sub && echo x > e.txt; rm -f d.txt", other.display());
        let set = command(chat, &room, &text, || {
            fs::write(other.join("c.conf"), "new\n").unwrap();
            fs::write(other.join("sub/e.txt"), "x\n").unwrap();
            fs::remove_file(other.join("sub/d.txt")).unwrap();
        })
        .unwrap();
        assert_eq!(set.files.len(), 3, "{set:?}");
        take(chat, &set.id, None, false, false).unwrap();
        assert_eq!((read(other.join("c.conf")), read(other.join("sub/d.txt"))), ("old\n".into(), "d\n".into()));
        assert!(!other.join("sub/e.txt").exists());
        changes::drop_chat(chat);
        let _ = (fs::remove_dir_all(&room), fs::remove_dir_all(&other));
    }

    #[test]
    fn a_file_tool_and_a_command_on_one_file_are_one_change() {
        let _turn = config::test_turn();
        let room = setup("both");
        let chat = "undoaaaaa4";
        changes::begin(chat, &[]);
        let touch = changes::touch_of(editfile::CREATE_NAME, r#"{"path":"n/a.txt"}"#, &room, true).unwrap();
        changes::before(chat, &room, &touch, false);
        fs::create_dir_all(room.join("n")).unwrap();
        fs::write(room.join("n/a.txt"), "made\n").unwrap();
        changes::after(chat, &room, &touch).unwrap();
        let set = command(chat, &room, "echo more >> n/a.txt", || fs::write(room.join("n/a.txt"), "made\nmore\n").unwrap()).unwrap();
        assert_eq!(set.files.len(), 1);
        take(chat, &set.id, None, false, false).unwrap();
        assert!(!room.join("n").exists());
        take(chat, &set.id, None, true, false).unwrap();
        assert_eq!(read(room.join("n/a.txt")), "made\nmore\n");
        changes::drop_chat(chat);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn two_changes_are_put_together_only_in_different_places() {
        assert_eq!(merge("a\nb\nc\nd\n", "a\nb\nc\nD\n", "A\nb\nc\nd\n").as_deref(), Some("A\nb\nc\nD\n"));
        assert_eq!(merge("a\nb\n", "a\nx\n", "a\ny\n"), None);
        assert_eq!(merge("a\nb\nc\n", "a\nc\n", "a\nb\nc\nd\n").as_deref(), Some("a\nc\nd\n"));
        assert_eq!(merge("a", "a\nb", "a"), Some("a\nb".into()));
    }
}

//! Making the copy of a project: which files, how, and how far it has come.

use crate::util::Real;
use super::*;

// What is left of the disk when a copy is made.
const SPARE: u64 = 2 * 1024 * 1024 * 1024;
// The folders of a build are only copied when they are no larger than this, or take no room.
const MOST_BUILT: u64 = 2 * 1024 * 1024 * 1024;
const MOST_ENTRIES: usize = 1_000_000;
// The file by which programs mark a folder that can be made again.
const CACHE_TAG: &str = "CACHEDIR.TAG";

/// How far a copy has come.
#[derive(Default)]
pub struct Making {
    done: AtomicU64,
    total: AtomicU64,
    stop: AtomicBool,
}

static ALL: LazyLock<Mutex<HashMap<String, Arc<Making>>>> = LazyLock::new(Default::default);

impl Making {
    /// How much of the copy of a chat is there, from 0 to 1, while it is being made.
    pub fn of(chat: &str) -> Option<f64> {
        let one = ALL.lock().ok()?.get(chat)?.clone();
        let total = one.total.load(Ordering::Relaxed);
        Some(if total == 0 { 0.0 } else { (one.done.load(Ordering::Relaxed) as f64 / total as f64).min(1.0) })
    }
}

/// Give up a copy that is being made.
pub fn stop_making(chat: &str) {
    if let Some(one) = ALL.lock().ok().and_then(|all| all.get(chat).cloned()) {
        one.stop.store(true, Ordering::Relaxed);
    }
}

// Which files a folder has, and the folders of a build in it, which are listed apart.
#[derive(Default)]
struct Found {
    folders: Vec<PathBuf>,
    files: Vec<(PathBuf, u64)>,
    links: Vec<PathBuf>,
    built: Vec<PathBuf>,
}

fn look(top: &Path, from: PathBuf, whole: bool, stop: &AtomicBool) -> Result<Found, String> {
    let mut out = Found::default();
    let mut waiting = vec![from];
    let mut seen = 0usize;
    while let Some(folder) = waiting.pop() {
        if stop.load(Ordering::Relaxed) {
            return Err(String::from("It was stopped"));
        }
        let at_top = folder.as_os_str().is_empty();
        let read = match fs::read_dir(top.join(&folder)) {
            Ok(read) => read,
            Err(problem) if at_top => return Err(format!("The folder {} cannot be read: {problem}", top.display())),
            Err(_) => continue,
        };
        for entry in read.flatten() {
            seen += 1;
            if seen > MOST_ENTRIES {
                return Err(String::from("The project has more than a million files, which is too many for a copy"));
            }
            let Ok(kind) = entry.file_type() else { continue };
            let path = folder.join(entry.file_name());
            if kind.is_symlink() {
                out.links.push(path);
            } else if kind.is_dir() {
                // The sources belong to the chat and are read where they are.
                if at_top && entry.file_name() == rag::FOLDER {
                    continue;
                }
                if !whole && (entry.file_name() == "__pycache__" || entry.path().join(CACHE_TAG).is_file()) {
                    out.built.push(path);
                    continue;
                }
                out.folders.push(path.clone());
                waiting.push(path);
            } else if kind.is_file() {
                out.files.push((path, entry.metadata().map_or(0, |about| about.len())));
            }
        }
    }
    Ok(out)
}

/// The copy of a chat, made now if it is not there. A second call waits for the first.
pub fn ensure(chat: &str, real: &Path) -> Result<(), String> {
    if is_made(chat) {
        return Ok(());
    }
    let turn = turn_of(chat);
    let _kept = turn.lock().map_err(|_| "The program is closing")?;
    if is_made(chat) {
        return Ok(());
    }
    let real = real.real().map_err(|problem| format!("The folder {} cannot be opened: {problem}", real.display()))?;
    if changes::too_wide(&real) || root().starts_with(&real) {
        return Err(format!("{} is not the folder of one project, so it cannot be copied", real.display()));
    }
    let making = Arc::new(Making::default());
    if let Ok(mut all) = ALL.lock() {
        all.insert(chat.to_string(), making.clone());
    }
    let made = make(chat, &real, &making);
    if let Ok(mut all) = ALL.lock() {
        all.remove(chat);
    }
    if made.is_err() {
        for part in ["work", "base"] {
            remove_tree(&room_of(chat).join(part));
        }
    }
    made
}

fn make(chat: &str, real: &Path, making: &Making) -> Result<(), String> {
    let room = room_of(chat);
    // What a run that ended badly left behind.
    for part in ["work", "base", "before", "pictures"] {
        remove_tree(&room.join(part));
    }
    let copy = place(chat, real);
    fs::create_dir_all(&copy).map_err(|problem| format!("The copy could not be made: {problem}"))?;
    let left_out = bring(real, &copy, making)?;
    git_of(real, &copy, making)?;
    // What the disk says of the files of the project, read behind the copy: one that was changed in
    // the meantime is then seen as changed, and compared by its contents.
    let mine = walk(&copy).ok_or("The project has too many files to compare")?;
    let theirs = walk(real).unwrap_or_default();
    let base = place_base(chat);
    let mut marks = Marks::new();
    let mut names: Vec<(&PathBuf, &Stat)> = mine.iter().collect();
    names.sort_by_key(|(_, stat)| stat.size);
    let sharing = shares(&copy, &base);
    let mut spent = 0u64;
    let mut wanted: Vec<&PathBuf> = Vec::new();
    for (path, stat) in names {
        let fits = sharing || (stat.size <= MOST_BASE_ONE && spent + stat.size <= MOST_BASE);
        if fits {
            spent += stat.size;
            wanted.push(path);
        }
        let real = theirs.get(path).filter(|other| other.told() == stat.told()).copied();
        marks.insert(slashed(path), Mark { real, copy: Some(*stat), base: fits });
    }
    let missed = in_parallel(&wanted, &making.stop, |path| copy_file(&copy.join(path), &base.join(path)).is_ok());
    if making.stop.load(Ordering::Relaxed) {
        return Err(String::from("It was stopped"));
    }
    for n in missed {
        if let Some(mark) = marks.get_mut(&slashed(wanted[n])) {
            mark.base = false;
        }
    }
    let steps = Vec::new();
    let command = read_info(chat).map(|info| info.command).unwrap_or_default();
    write_marks(chat, &marks)?;
    // Written last: a copy without this file is not whole.
    write_info(chat, &Info { real: real.to_path_buf(), made: store::now_secs(), left_out, steps, command, closed: false })?;
    if let Ok(mut all) = REALS.lock() {
        all.insert(store::sanitize_name(chat), real.to_path_buf());
    }
    Ok(())
}

// Whether the disk can share the blocks of two files between these places.
fn shares(from: &Path, to: &Path) -> bool {
    let _ = fs::create_dir_all(to);
    let (one, two) = (from.join(format!(".{}.natter", store::new_id())), to.join(format!(".{}.natter", store::new_id())));
    // An empty file is shared by disks that cannot share a full one.
    let done = fs::write(&one, [7u8; 8192]).is_ok() && undo::share(&one, &two);
    let _ = fs::remove_file(&one);
    let _ = fs::remove_file(&two);
    done
}

/// Bring a folder to hold what another one does. Files that are there already and unchanged are left
/// alone, and what the other one does not have is removed. The folders left out return.
pub(super) fn bring(from: &Path, to: &Path, making: &Making) -> Result<Vec<(String, u64)>, String> {
    let mut found = look(from, PathBuf::new(), false, &making.stop)?;
    let size = |found: &Found| found.files.iter().map(|(_, size)| size).sum::<u64>();
    // The disk of the project is not written to, so the test of sharing is between the copy and itself
    // with a file of the project.
    let sharing = found.files.iter().find(|(_, size)| *size > 0).is_some_and(|(path, _)| {
        let probe = to.join(format!(".{}.natter", store::new_id()));
        let done = undo::share(&from.join(path), &probe);
        let _ = fs::remove_file(&probe);
        done
    });
    let mut left_out = Vec::new();
    let mut built = Vec::new();
    for folder in std::mem::take(&mut found.built) {
        let mut inner = look(from, folder.clone(), true, &making.stop)?;
        inner.folders.push(folder.clone());
        built.push((folder, size(&inner), inner));
    }
    let all_built: u64 = built.iter().map(|(_, size, _)| size).sum();
    let free = free_space(to).unwrap_or(u64::MAX);
    let own = size(&found);
    let with_built = sharing || (all_built <= MOST_BUILT && own + all_built + SPARE <= free);
    for (folder, size, inner) in built {
        if with_built {
            found.folders.extend(inner.folders);
            found.files.extend(inner.files);
            found.links.extend(inner.links);
        } else if folder.file_name().is_some_and(|name| name != "__pycache__") {
            left_out.push((slashed(&folder), size));
        }
    }
    if !sharing && own.saturating_add(SPARE) > free {
        return Err(format!("The project is {} large, and the disk has only {} left", large(own), large(free)));
    }
    making.total.store(size(&found) + found.files.len() as u64, Ordering::Relaxed);
    let wanted: HashSet<PathBuf> = found.files.iter().map(|(path, _)| path.clone()).chain(found.links.iter().cloned()).chain(found.folders.iter().cloned()).collect();
    clear_others(to, &wanted);
    for folder in &found.folders {
        fs::create_dir_all(to.join(folder)).map_err(|problem| format!("The copy could not be made: {problem}"))?;
    }
    let missed = in_parallel(&found.files, &making.stop, |(path, size)| {
        let (one, two) = (from.join(path), to.join(path));
        let done = same_look(&one, &two) || {
            let _ = fs::remove_file(&two);
            copy_file(&one, &two).is_ok()
        };
        making.done.fetch_add(size + 1, Ordering::Relaxed);
        // A file that went in the meantime is none that failed.
        done || !one.exists()
    });
    if making.stop.load(Ordering::Relaxed) {
        return Err(String::from("It was stopped"));
    }
    if let Some(first) = missed.first() {
        return Err(format!("{} could not be copied{}", found.files[*first].0.display(), if missed.len() > 1 { format!(", and {} more", missed.len() - 1) } else { String::new() }));
    }
    for link in &found.links {
        let _ = fs::remove_file(to.join(link));
        if let Ok(target) = fs::read_link(from.join(link)) {
            let _ = make_link(&target, &to.join(link), &from.join(link));
        }
    }
    left_out.sort();
    Ok(left_out)
}

#[cfg(unix)]
fn make_link(target: &Path, at: &Path, _was: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn make_link(target: &Path, at: &Path, was: &Path) -> std::io::Result<()> {
    if was.is_dir() { std::os::windows::fs::symlink_dir(target, at) } else { std::os::windows::fs::symlink_file(target, at) }
}

#[cfg(not(any(unix, windows)))]
fn make_link(_target: &Path, _at: &Path, _was: &Path) -> std::io::Result<()> {
    Ok(())
}

// Whether a file is there already as it should be, by its size and its times.
fn same_look(one: &Path, two: &Path) -> bool {
    match (stat_of(one), stat_of(two)) {
        (Some(one), Some(two)) => one.told() == two.told() && one.mode == two.mode,
        _ => false,
    }
}

// Remove what is not wanted from a folder that was filled before.
fn clear_others(place: &Path, wanted: &HashSet<PathBuf>) {
    let mut waiting = vec![PathBuf::new()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(place.join(&folder)).into_iter().flatten().flatten() {
            let path = folder.join(entry.file_name());
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if wanted.contains(&path) {
                if is_folder {
                    waiting.push(path);
                }
            } else if is_folder {
                remove_tree(&entry.path());
            } else {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

// Do something with each of them on several threads. The numbers of those that failed return.
fn in_parallel<T: Sync>(all: &[T], stop: &AtomicBool, each: impl Fn(&T) -> bool + Sync) -> Vec<usize> {
    let next = AtomicUsize::new(0);
    let missed = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, usize::from).clamp(2, 8);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(one) = all.get(n).filter(|_| !stop.load(Ordering::Relaxed)) else { return };
                if !each(one) {
                    if let Ok(mut missed) = missed.lock() {
                        missed.push(n);
                    }
                }
            });
        }
    });
    let mut missed = missed.into_inner().unwrap_or_default();
    missed.sort_unstable();
    missed
}

// A worktree and a submodule have only a file that says where their repository is. Git in the copy would
// then work on the real one, so the copy is given a repository of its own, at the same commit and with
// the same index.
fn git_of(real: &Path, copy: &Path, making: &Making) -> Result<(), String> {
    if !real.join(".git").is_file() {
        return Ok(());
    }
    let ask = |args: &[&str]| -> Option<PathBuf> {
        let made = workspace::git_command(real).args(args).output().ok().filter(|made| made.status.success())?;
        Some(real.join(String::from_utf8(made.stdout).ok()?.trim_end()))
    };
    let _ = fs::remove_file(copy.join(".git"));
    let (Some(own), Some(common)) = (ask(&["rev-parse", "--absolute-git-dir"]), ask(&["rev-parse", "--git-common-dir"])) else {
        return Ok(());
    };
    let to = copy.join(".git");
    fs::create_dir_all(&to).map_err(|problem| problem.to_string())?;
    bring(&common, &to, making)?;
    remove_tree(&to.join("worktrees"));
    for name in ["HEAD", "index", "ORIG_HEAD", "MERGE_HEAD"] {
        if own != common && own.join(name).is_file() {
            let _ = fs::remove_file(to.join(name));
            copy_file(&own.join(name), &to.join(name)).map_err(|problem| problem.to_string())?;
        }
    }
    let _ = workspace::git_command(copy).args(["config", "--file", ".git/config", "--unset", "core.worktree"]).output();
    Ok(())
}

/// Remove a folder of ours, also when a program took the right to write into parts of it away.
pub(super) fn remove_tree(place: &Path) {
    if fs::symlink_metadata(place).is_err() || fs::remove_dir_all(place).is_ok() {
        return;
    }
    let mut waiting = vec![place.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&folder, fs::Permissions::from_mode(0o700));
        }
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                waiting.push(entry.path());
            } else if cfg!(windows) && kind.is_file() {
                if let Ok(about) = entry.metadata() {
                    let mut rights = about.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    rights.set_readonly(false);
                    let _ = fs::set_permissions(entry.path(), rights);
                }
            }
        }
    }
    if let Err(problem) = fs::remove_dir_all(place) {
        crate::proglog::note(crate::proglog::FOLDERS, &format!("{} could not be removed: {problem}", place.display()));
    }
}

/// A size as a person reads it.
pub(super) fn large(bytes: u64) -> String {
    let mut size = bytes as f64;
    for unit in ["bytes", "KB", "MB", "GB"] {
        if size < 1000.0 {
            return if unit == "bytes" || size >= 100.0 { format!("{size:.0} {unit}") } else { format!("{size:.1} {unit}") };
        }
        size /= 1000.0;
    }
    format!("{size:.1} TB")
}

/// How much may still be written to the disk a folder is on.
#[cfg(unix)]
fn free_space(place: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(place.as_os_str().as_bytes()).ok()?;
    // SAFETY: the name ends with a zero, and the answer is written into a value of its own type.
    let mut said: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(name.as_ptr(), &mut said) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some(said.f_bavail as u64 * said.f_frsize as u64)
}

#[cfg(windows)]
fn free_space(place: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let name: Vec<u16> = place.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: the name ends with a zero, and only the first of the three numbers is asked for.
    let done = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(name.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (done != 0).then_some(free)
}

#[cfg(not(any(unix, windows)))]
fn free_space(_place: &Path) -> Option<u64> {
    None
}

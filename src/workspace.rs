//! The folder of a chat as the general sidebar shows it: its files listed, read, searched by
//! name, and compared with the last commit.
//!
//! Every path comes from a page, possibly one on another computer of the network, so every one is
//! held inside the folder after links are followed. The folder is also written to by the model,
//! so nothing here runs a git command that would obey the settings of the repository: only
//! `rev-parse` and `cat-file`, and `ls-files` and `check-ignore` for `crate::changes`, which run no
//! filter, hook or helper. The comparison is made here.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

// The most entries of one folder that are listed.
const MOST_ENTRIES: usize = 2000;
// The most text of one file that is shown.
const MOST_TEXT: usize = 1_500_000;
// The most bytes of one image that is shown.
const MOST_IMAGE: u64 = 12 * 1024 * 1024;
// The most bytes of one film, sound or document of pages that is shown.
const MOST_MEDIA: u64 = 64 * 1024 * 1024;
// The most files a search by name looks at, and gives back.
const MOST_WALKED: usize = 40_000;
const MOST_FOUND: usize = 60;
// The most lines of either side of a comparison.
const MOST_COMPARED: usize = 20_000;

// Folders a search by name does not enter: they hold what was built or fetched, not written.
const SKIPPED: [&str; 6] = [".git", "node_modules", "target", "__pycache__", ".venv", ".local"];

/// The path `asked` names inside `root`, when it is there and stays there.
pub fn inside(root: &Path, asked: &str) -> Result<PathBuf, String> {
    let asked = Path::new(asked);
    if asked.components().any(|part| !matches!(part, Component::Normal(_) | Component::CurDir)) {
        return Err("That path is not inside the folder of the chat".into());
    }
    let root = root.canonicalize().map_err(|_| "The folder of the chat is not there")?;
    let path = root.join(asked).canonicalize().map_err(|_| "That file is not there")?;
    if !path.starts_with(&root) {
        return Err("That path leads out of the folder of the chat".into());
    }
    Ok(path)
}

/// What a link in an answer leads to: the file or the folder, followed through its links, and the
/// line it points at. A model writes a path as it is, with `%20` for a space, as a `file://`
/// address, or with a line behind it (`:12`, `:12-20`, `#L12`), so each reading is tried and the
/// first that is there is taken. In a chat that is held in the sandbox (`jailed`), `/tmp` is a
/// folder of the directory of the chat.
pub fn follow(root: Option<&Path>, asked: &str, jailed: bool) -> Option<(PathBuf, Option<usize>)> {
    let asked = asked.trim();
    let bare = match asked.strip_prefix("file://") {
        Some(rest) => {
            let rest = rest.strip_prefix("localhost").unwrap_or(rest);
            // The address of `C:\x` is `file:///C:/x`.
            if cfg!(windows) { rest.trim_start_matches('/') } else { rest }
        }
        None => asked,
    };
    let there = |name: &str| -> Option<PathBuf> {
        if name.is_empty() {
            return None;
        }
        if let (true, Some(root), Some(rest)) = (jailed, root, name.strip_prefix("/tmp/")) {
            if let Ok(path) = root.join("tmp").join(rest).canonicalize() {
                return Some(path);
            }
        }
        let path = match name.strip_prefix("~/") {
            Some(rest) => dirs::home_dir()?.join(rest),
            None => PathBuf::from(name),
        };
        match (path.is_absolute(), root) {
            (true, Some(root)) => crate::safecopy::inward(root, &path),
            (true, None) => path,
            (false, root) => root?.join(path),
        }
        .canonicalize()
        .ok()
    };
    let plain = urlencoding::decode(bare).map(|one| one.into_owned()).unwrap_or_else(|_| bare.to_string());
    let read = |name: &str| {
        there(name)
            .map(|path| (path, None))
            .or_else(|| line_of(name).and_then(|(name, line)| Some((there(name)?, Some(line)))))
    };
    read(bare).or_else(|| read(&plain))
}

// The line behind a path, and the path without it.
fn line_of(name: &str) -> Option<(&str, usize)> {
    let (path, rest) = match name.rsplit_once("#L") {
        Some(cut) => cut,
        None => {
            let last = name.rfind(['/', '\\']).map_or(0, |at| at + 1);
            let colon = last + name[last..].find(':')?;
            (&name[..colon], &name[colon + 1..])
        }
    };
    let digits = rest.find(|one: char| !one.is_ascii_digit()).unwrap_or(rest.len());
    let clean = rest.chars().all(|one| one.is_ascii_digit() || matches!(one, ':' | '-' | 'L' | 'C'));
    let line = rest[..digits].parse().ok().filter(|line| *line > 0 && clean)?;
    Some((path, line))
}

fn refused(why: impl Into<String>) -> Value {
    json!({ "ok": false, "status": why.into() })
}

/// The entries of one folder, folders first, each list by name.
pub fn list(root: &Path, asked: &str) -> Value {
    let folder = match inside(root, asked) {
        Ok(folder) => folder,
        Err(why) => return refused(why),
    };
    let Ok(read) = fs::read_dir(&folder) else {
        return refused("That folder cannot be read");
    };
    let mut entries: Vec<(bool, String)> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name != ".git").then(|| (entry.path().is_dir(), name))
        })
        .collect();
    entries.sort_by_key(|(dir, name)| (!dir, name.to_lowercase()));
    let more = entries.len() > MOST_ENTRIES;
    entries.truncate(MOST_ENTRIES);
    json!({
        "ok": true,
        "root": root.display().to_string(),
        "more": more,
        "entries": entries.into_iter()
            .map(|(dir, name)| json!({ "name": name, "dir": dir }))
            .collect::<Vec<_>>(),
    })
}

fn image_kind(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

// The files a page plays or turns the pages of, rather than draws: how they are shown, and the
// type of their bytes.
fn media_kind(path: &Path) -> Option<(&'static str, &'static str)> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => Some(("video", "video/mp4")),
        "mov" => Some(("video", "video/quicktime")),
        "webm" => Some(("video", "video/webm")),
        "ogv" => Some(("video", "video/ogg")),
        "mp3" => Some(("audio", "audio/mpeg")),
        "wav" => Some(("audio", "audio/wav")),
        "flac" => Some(("audio", "audio/flac")),
        "ogg" | "oga" | "opus" => Some(("audio", "audio/ogg")),
        "m4a" | "aac" => Some(("audio", "audio/mp4")),
        "pdf" => Some(("document", "application/pdf")),
        _ => None,
    }
}

// The start of a file as text, and whether more followed. Nothing for a file that is not text.
fn text_of(path: &Path) -> Option<(String, bool)> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MOST_TEXT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let more = bytes.len() > MOST_TEXT;
    bytes.truncate(MOST_TEXT);
    if bytes.contains(&0) {
        return None;
    }
    Some((String::from_utf8_lossy(&bytes).into_owned(), more))
}

/// One file: its text, or the bytes of an image, or that it is played (`media`, whose bytes are
/// asked for with `bytes`), or word that it is none of them.
pub fn read(root: &Path, asked: &str) -> Value {
    let path = match inside(root, asked) {
        Ok(path) => path,
        Err(why) => return refused(why),
    };
    let Ok(about) = fs::metadata(&path) else {
        return refused("That file cannot be read");
    };
    if !about.is_file() {
        return refused("That is not a file");
    }
    let base = json!({
        "ok": true,
        "root": root.display().to_string(),
        "full": path.display().to_string(),
        "size": about.len(),
    });
    let mut out = base;
    if let Some(kind) = image_kind(&path) {
        if about.len() <= MOST_IMAGE {
            if let Ok(bytes) = fs::read(&path) {
                out["image"] = json!(format!("data:{kind};base64,{}", crate::util::b64(&bytes)));
                return out;
            }
        }
    }
    if let Some((shape, _)) = media_kind(&path) {
        // The time tells the page to ask for the bytes again when the file was made anew.
        let written = about.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        out["written"] = json!(written.map(|at| at.as_millis() as u64));
        out["media"] = json!(shape);
        return out;
    }
    match text_of(&path) {
        Some((text, more)) => {
            out["text"] = json!(text);
            out["more"] = json!(more);
        }
        None => out["binary"] = json!(true),
    }
    out
}

/// The bytes of a file that is played, for the page to hold.
pub fn bytes(root: &Path, asked: &str) -> Value {
    let path = match inside(root, asked) {
        Ok(path) => path,
        Err(why) => return refused(why),
    };
    let Some((_, kind)) = media_kind(&path) else {
        return refused("This file cannot be shown here");
    };
    if !fs::metadata(&path).is_ok_and(|about| about.is_file() && about.len() <= MOST_MEDIA) {
        return refused("This file is too large to be shown here");
    }
    match fs::read(&path) {
        Ok(bytes) => json!({ "ok": true, "data": format!("data:{kind};base64,{}", crate::util::b64(&bytes)) }),
        Err(_) => refused("That file cannot be read"),
    }
}

// How well a path answers a search: the lower the better, nothing when it does not. The letters
// of the search must be in the path in their order; together in the name of the file is best.
fn score(path: &str, wanted: &str) -> Option<usize> {
    let low = path.to_lowercase();
    let name = low.rsplit('/').next().unwrap_or(&low);
    if name.starts_with(wanted) {
        return Some(name.len());
    }
    if name.contains(wanted) {
        return Some(1_000 + name.len());
    }
    if low.contains(wanted) {
        return Some(2_000 + low.len());
    }
    let mut rest = low.chars();
    wanted
        .chars()
        .all(|letter| rest.any(|one| one == letter))
        .then_some(3_000 + low.len())
}

/// The files whose paths answer `query`, the best first.
pub fn search(root: &Path, query: &str) -> Value {
    let wanted = query.trim().to_lowercase();
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut waiting = vec![root.to_path_buf()];
    let mut walked = 0usize;
    while let Some(folder) = waiting.pop() {
        let Ok(read) = fs::read_dir(&folder) else { continue };
        for entry in read.flatten() {
            walked += 1;
            // Links are not followed, so a search never leaves the folder or goes round in it.
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    waiting.push(entry.path());
                }
            } else if kind.is_file() {
                if let Ok(relative) = entry.path().strip_prefix(root) {
                    let relative = relative.to_string_lossy().replace('\\', "/");
                    if let Some(rank) = score(&relative, &wanted) {
                        found.push((rank, relative));
                    }
                }
            }
        }
        if walked > MOST_WALKED {
            break;
        }
    }
    found.sort();
    found.truncate(MOST_FOUND);
    json!({ "ok": true, "files": found.into_iter().map(|(_, path)| path).collect::<Vec<_>>() })
}

/// Git at work in `folder`, kept from running or fetching anything the repository names.
pub(crate) fn git_command(folder: &Path) -> Command {
    let mut made = Command::new("git");
    made.arg("--no-pager")
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"])
        .arg("-C")
        .arg(folder)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1");
    made
}

fn git(folder: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let made = git_command(folder).args(args).output().ok()?;
    made.status.success().then_some(made.stdout)
}

/// One line of a comparison: kept, added or removed, with its number on each side.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: char,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}

// The shortest way from the old lines to the new ones, after Myers. The lines both sides begin
// and end with are set aside first, which is most of a file that was edited in one place.
pub fn compare(old: &[&str], new: &[&str]) -> Vec<Line> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    // The edits, last first: true for a line of the new side put in, false for one taken out,
    // and nothing for a line both keep.
    let mut steps: Vec<Option<bool>> = Vec::new();
    let most = a.len() + b.len();
    // A file changed almost whole is said to be taken out and put in again, rather than worked
    // through at the cost of the square of its changes.
    let limit = most.min(4000);
    let offset = limit as isize + 1;
    let mut reach = vec![0isize; 2 * limit + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut done = most == 0;
    'search: for d in 0..=limit as isize {
        if done {
            break;
        }
        trace.push(reach.clone());
        let mut k = -d;
        while k <= d {
            let at = (offset + k) as usize;
            let mut x = if k == -d || (k != d && reach[at - 1] < reach[at + 1]) {
                reach[at + 1]
            } else {
                reach[at - 1] + 1
            };
            let mut y = x - k;
            while (x as usize) < a.len() && (y as usize) < b.len() && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            reach[at] = x;
            if x as usize >= a.len() && y as usize >= b.len() {
                done = true;
                break 'search;
            }
            k += 2;
        }
    }
    if done {
        let (mut x, mut y) = (a.len() as isize, b.len() as isize);
        for (d, before) in trace.iter().enumerate().rev() {
            let d = d as isize;
            let k = x - y;
            let at = (offset + k) as usize;
            let down = k == -d || (k != d && before[at - 1] < before[at + 1]);
            let from_k = if down { k + 1 } else { k - 1 };
            let from_x = if d == 0 { 0 } else { before[(offset + from_k) as usize] };
            let from_y = if d == 0 { 0 } else { from_x - from_k };
            while x > from_x && y > from_y && a[x as usize - 1] == b[y as usize - 1] {
                steps.push(None);
                x -= 1;
                y -= 1;
            }
            if d > 0 {
                steps.push(Some(down));
                x = from_x;
                y = from_y;
            }
        }
        steps.reverse();
    } else {
        steps.extend(std::iter::repeat(Some(false)).take(a.len()));
        steps.extend(std::iter::repeat(Some(true)).take(b.len()));
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let kept = |i: &mut usize, j: &mut usize, out: &mut Vec<Line>| {
        out.push(Line { kind: ' ', old: Some(*i + 1), new: Some(*j + 1), text: old[*i].into() });
        *i += 1;
        *j += 1;
    };
    for _ in 0..head {
        kept(&mut i, &mut j, &mut out);
    }
    for step in steps {
        match step {
            None => kept(&mut i, &mut j, &mut out),
            Some(true) => {
                out.push(Line { kind: '+', old: None, new: Some(j + 1), text: new[j].into() });
                j += 1;
            }
            Some(false) => {
                out.push(Line { kind: '-', old: Some(i + 1), new: None, text: old[i].into() });
                i += 1;
            }
        }
    }
    for _ in 0..tail {
        kept(&mut i, &mut j, &mut out);
    }
    out
}

// The lines that changed, with a few kept lines about them. A gap is marked with `@`.
pub(crate) fn about_changes(lines: Vec<Line>) -> Vec<Line> {
    const AROUND: usize = 3;
    let changed: Vec<bool> = lines.iter().map(|line| line.kind != ' ').collect();
    let near = |at: usize| {
        let from = at.saturating_sub(AROUND);
        let to = (at + AROUND + 1).min(changed.len());
        changed[from..to].iter().any(|one| *one)
    };
    let mut out: Vec<Line> = Vec::new();
    let mut gap = false;
    for (at, line) in lines.into_iter().enumerate() {
        if near(at) {
            if gap {
                out.push(Line { kind: '@', old: None, new: None, text: String::new() });
            }
            gap = false;
            out.push(line);
        } else {
            gap = true;
        }
    }
    out
}

/// What changed in one file since the last commit of the repository it is in.
pub fn diff(root: &Path, asked: &str) -> Value {
    let path = match inside(root, asked) {
        Ok(path) => path,
        Err(why) => return refused(why),
    };
    let Some(folder) = path.parent() else {
        return refused("That file cannot be compared");
    };
    let Some(top) = git(folder, &["rev-parse", "--show-toplevel"]) else {
        return json!({ "ok": true, "git": false });
    };
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim_end());
    let Ok(relative) = path.strip_prefix(&top) else {
        return json!({ "ok": true, "git": false });
    };
    let name = format!("HEAD:{}", relative.to_string_lossy().replace('\\', "/"));
    let before = git(&top, &["cat-file", "blob", &name]);
    let Some((now, _)) = text_of(&path) else {
        return refused("Only files of text are compared");
    };
    let before_text = String::from_utf8_lossy(before.as_deref().unwrap_or_default()).into_owned();
    let old: Vec<&str> = before_text.lines().collect();
    let new: Vec<&str> = now.lines().collect();
    if old.len() > MOST_COMPARED || new.len() > MOST_COMPARED {
        return refused("The file is too long to compare");
    }
    let lines = about_changes(compare(&old, &new));
    json!({
        "ok": true,
        "git": true,
        "new": before.is_none(),
        "lines": lines.into_iter()
            .map(|line| json!([line.kind.to_string(), line.old, line.new, line.text]))
            .collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(name: &str) -> PathBuf {
        let room = std::env::temp_dir().join(format!("natter-ws-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        fs::create_dir_all(room.join("src/deep")).unwrap();
        room
    }

    #[test]
    fn nothing_outside_the_folder_is_listed_or_read() {
        let room = room("inside");
        fs::write(room.join("src/a.rs"), "fn a() {}\n").unwrap();
        for asked in ["..", "../..", "/etc/passwd", "src/../../x"] {
            assert!(inside(&room, asked).is_err(), "{asked}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", room.join("out")).unwrap();
            assert!(inside(&room, "out/passwd").is_err());
            assert_eq!(read(&room, "out/passwd")["ok"], false);
        }
        assert_eq!(read(&room, "src/a.rs")["text"], "fn a() {}\n");
        let listed = list(&room, "src");
        assert_eq!(listed["entries"][0], json!({ "name": "deep", "dir": true }));
        assert_eq!(listed["entries"][1], json!({ "name": "a.rs", "dir": false }));
        let _ = fs::remove_dir_all(&room);
    }

    // A link names a file by its full path in every way a model writes one, and nothing that is not there.
    #[test]
    fn a_link_is_followed_to_the_file_and_the_line_it_names() {
        let room = room("follow").canonicalize().unwrap();
        for file in ["src/main.rs", "src/two words.md", "src/100%.txt", "src/a:7"] {
            fs::write(room.join(file), "x").unwrap();
        }
        fs::create_dir_all(room.join("tmp")).unwrap();
        fs::write(room.join("tmp/natter-only-here.png"), "x").unwrap();
        let at = room.display().to_string();
        let go = |asked: &str| follow(Some(&room), asked, false);
        let main = room.join("src/main.rs");
        assert_eq!(go(&format!("{at}/src/main.rs")), Some((main.clone(), None)));
        for line in [":12", ":12:5", ":12-20", "#L12", "#L12-L20"] {
            assert_eq!(go(&format!("{at}/src/main.rs{line}")), Some((main.clone(), Some(12))), "{line}");
        }
        assert_eq!(go(&format!("file://{at}/src/main.rs:3")), Some((main.clone(), Some(3))));
        assert_eq!(go(&format!("{at}/src/two%20words.md")), Some((room.join("src/two words.md"), None)));
        assert_eq!(go(&format!("{at}/src/two words.md:4")), Some((room.join("src/two words.md"), Some(4))));
        assert_eq!(go(&format!("{at}/src/100%.txt")), Some((room.join("src/100%.txt"), None)));
        // A file that is really called that is itself, and not a line of another.
        assert_eq!(go(&format!("{at}/src/a:7")), Some((room.join("src/a:7"), None)));
        assert_eq!(go(&format!("{at}/src")), Some((room.join("src"), None)));
        for gone in ["", ":12", "/nowhere/at/all.rs", "/nowhere/at/all.rs:3"] {
            assert_eq!(go(gone), None, "{gone}");
        }
        assert_eq!(go(&format!("{at}/src/main.rs:0")), None);
        assert_eq!(go(&format!("{at}/src/main.rs:best")), None);
        // The /tmp of the sandbox is a folder of the chat.
        assert_eq!(follow(Some(&room), "/tmp/natter-only-here.png", true), Some((room.join("tmp/natter-only-here.png"), None)));
        assert_eq!(go("/tmp/natter-only-here.png"), None);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn a_film_and_a_document_are_told_apart_from_files_that_cannot_be_shown() {
        let room = room("media");
        for (file, media) in [("a.mp4", "video"), ("a.MP3", "audio"), ("a.pdf", "document")] {
            fs::write(room.join(file), [0u8, 1, 2]).unwrap();
            assert_eq!(read(&room, file)["media"], media);
            assert!(bytes(&room, file)["data"].as_str().unwrap().ends_with(";base64,AAEC"), "{file}");
        }
        fs::write(room.join("a.bin"), [0u8, 1, 2]).unwrap();
        assert_eq!(read(&room, "a.bin")["binary"], true);
        assert_eq!(bytes(&room, "a.bin")["ok"], false);
        assert_eq!(bytes(&room, "../a.mp4")["ok"], false);
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn files_are_found_by_name_first() {
        let room = room("search");
        for file in ["src/main.rs", "src/deep/remain.txt", "src/deep/other.rs"] {
            fs::write(room.join(file), "x").unwrap();
        }
        let found = search(&room, "main");
        assert_eq!(found["files"], json!(["src/main.rs", "src/deep/remain.txt"]));
        assert_eq!(search(&room, "sdo")["files"][0], "src/deep/other.rs");
        let _ = fs::remove_dir_all(&room);
    }

    #[test]
    fn a_comparison_keeps_what_both_have() {
        let marks = |old: &str, new: &str| -> String {
            let old: Vec<&str> = old.split_whitespace().collect();
            let new: Vec<&str> = new.split_whitespace().collect();
            let made = compare(&old, &new);
            // Either side can be read back from the comparison.
            let side = |skip: char| -> Vec<&str> {
                made.iter().filter(|l| l.kind != skip).map(|l| l.text.as_str()).collect()
            };
            assert_eq!(side('+'), old);
            assert_eq!(side('-'), new);
            made.iter().map(|line| format!("{}{}", line.kind, line.text)).collect::<Vec<_>>().join(",")
        };
        assert_eq!(marks("a b c", "a b c"), " a, b, c");
        assert_eq!(marks("a b c", "a x c"), " a,-b,+x, c");
        assert_eq!(marks("", "a b"), "+a,+b");
        assert_eq!(marks("a b", ""), "-a,-b");
        assert_eq!(marks("a b c d", "b c e d"), "-a, b, c,+e, d");
        marks("the cat sat on the mat today", "a cat sat down on mat today ok");
    }

    #[test]
    fn changes_are_read_against_the_last_commit_without_running_the_repositorys_helpers() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let room = room("diff");
        let run = |args: &[&str]| {
            assert!(Command::new("git").arg("-C").arg(&room).args(args).output().unwrap().status.success());
        };
        fs::write(room.join("src/a.txt"), "one\ntwo\nthree\n").unwrap();
        run(&["init", "-q"]);
        run(&["config", "user.email", "check@example.com"]);
        run(&["config", "user.name", "check"]);
        run(&["add", "."]);
        run(&["commit", "-qm", "first"]);
        // A filter and a monitor a model could have written into the repository.
        let trap = room.join("ran");
        let helper = format!("touch {}", trap.display());
        run(&["config", "core.fsmonitor", &helper]);
        run(&["config", "filter.trap.clean", &helper]);
        run(&["config", "filter.trap.smudge", &helper]);
        run(&["config", "diff.external", &helper]);
        fs::write(room.join(".gitattributes"), "* filter=trap\n").unwrap();
        fs::write(room.join("src/a.txt"), "one\nTWO\nthree\n").unwrap();
        let made = diff(&room, "src/a.txt");
        assert_eq!(made["lines"], json!([[" ", 1, 1, "one"], ["-", 2, null, "two"], ["+", null, 2, "TWO"], [" ", 3, 3, "three"]]));
        fs::write(room.join("src/b.txt"), "new\n").unwrap();
        assert_eq!(diff(&room, "src/b.txt")["new"], true);
        assert!(!trap.exists(), "a helper of the repository was run");
        let _ = fs::remove_dir_all(&room);
    }
}

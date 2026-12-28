//! Mock-up designing: the tools a model designs with, on a canvas the user sees beside the chat.
//!
//! A design is a folder under `designs` in the working directory of the chat. Every board of it, a
//! screen or a page, is an HTML file of its own, and `canvas.json` says which boards there are, how
//! large they are, how the canvas is laid out and what the user set. So a design outlasts the chat,
//! opens in any browser, and can be changed by hand.
//!
//! The five tools:
//!
//! * `mockup_board` - one board, written whole.
//! * `mockup_edit` - a part of a board, or of a file several boards share, replaced.
//! * `mockup_look` - the boards as a browser draws them, with what is wrong with them.
//! * `mockup_read` - what is on the canvas, or the text of one board.
//! * `mockup_canvas` - the canvas itself: its layout, words and arrows, names, copies, shared files.
//!
//! The canvas is drawn by `frontend/mockup-canvas.js`, which asks for the boards here (`listed`,
//! `page_of`) and brings the changes of the user back (`change`).

pub mod page;
pub mod plane;
pub mod prompts;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::viewimage::{Opening, Picture};
use crate::{editfile, sheet, store, tools, util, viewimage, viewpage};

pub const BOARD_NAME: &str = "mockup_board";
pub const EDIT_NAME: &str = "mockup_edit";
pub const LOOK_NAME: &str = "mockup_look";
pub const READ_NAME: &str = "mockup_read";
pub const CANVAS_NAME: &str = "mockup_canvas";

pub use prompts::{definitions, system_prompt};

/// The folder of the designs, in the working directory of the chat.
pub const ROOT: &str = "designs";
/// The pictures and fonts of a design, in its folder.
pub const ASSETS: &str = "assets";
const LIST: &str = "canvas.json";
// Every board as it was before its last change.
pub const BEFORE: &str = ".before";

const MOST_BOARDS: usize = 60;
const MOST_LOOKED: usize = 12;
const MOST_TEXT: usize = 1_500_000;
// The most letters of one board that are read back in one call.
const MOST_READ: usize = 48_000;

/// The time a look is given when the user set no limit on tool calls.
pub const LONGEST: Duration = Duration::from_secs(120);

pub fn is_tool(name: &str) -> bool {
    matches!(name, BOARD_NAME | EDIT_NAME | LOOK_NAME | READ_NAME | CANVAS_NAME)
}

// ---------------------------------------------------------------- a design

/// A setting of a board that the user may move: a variable of its CSS (`--accent`), or an attribute of its root (`density` is
/// `data-density`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Tweak {
    pub name: String,
    pub label: String,
    /// color, range, choice, switch or text.
    pub kind: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Board {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// The heading over the group the board stands in. Boards without one are a group as well.
    #[serde(default)]
    pub section: String,
    /// Where the model placed it, in the words of `plane::parse`. Without them it stands in its group.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
    /// Where the user moved it, which counts for more than the place above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tweaks: Vec<Tweak>,
    /// What the user set, by the name of the setting.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Canvas {
    pub name: String,
    #[serde(default)]
    pub touched: i64,
    /// rows, columns or grid: how the groups stand.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub layout: String,
    /// How many boards stand beside each other in a grid; 0 for as many as fit well.
    #[serde(default, skip_serializing_if = "none")]
    pub columns: usize,
    #[serde(default)]
    pub boards: Vec<Board>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<plane::Note>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrows: Vec<plane::Arrow>,
    /// The boards that were taken off last, so that they can be put back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<Board>,
}

fn none(count: &usize) -> bool {
    *count == 0
}

impl Canvas {
    /// Where everything stands: first the boards and then the words, in their order. The user's moves are not in it, so what stands
    /// by a board stays when the user moves that board.
    pub fn laid(&self) -> plane::Laid {
        let boards = self.boards.iter().map(|one| plane::Item {
            id: &one.id,
            group: Some(&one.section),
            size: (f64::from(one.width), f64::from(one.height)),
            place: &one.place,
        });
        let notes = self.notes.iter().map(|one| plane::Item { id: &one.id, group: None, size: one.room(), place: &one.place });
        plane::lay(&boards.chain(notes).collect::<Vec<_>>(), &self.layout, self.columns, &self.arrows)
    }

    // The same as the user sees it, with the boards where the user moved them.
    fn seen(&self) -> plane::Laid {
        let mut laid = self.laid();
        for (one, spot) in self.boards.iter().zip(laid.spots.iter_mut()) {
            if let (Some(x), Some(y)) = (one.x, one.y) {
                (spot.x, spot.y) = (x, y);
            }
        }
        laid
    }

    // The place of something that is put beside a board the user has moved: a point next to where that board is seen now. Every other
    // place stays as it was asked.
    fn beside_the_moved(&self, id: &str) -> Option<String> {
        let own = |one: &str| one.eq_ignore_ascii_case(id);
        let places = self.boards.iter().map(|one| (&one.id, &one.place)).chain(self.notes.iter().map(|one| (&one.id, &one.place)));
        let (at, place) = places.enumerate().find(|(_, (one, _))| own(one)).map(|(at, (_, place))| (at, place))?;
        let Some(plane::Place::Beside(_, by)) = plane::parse(place) else { return None };
        self.boards.iter().find(|one| one.id.eq_ignore_ascii_case(&by) && one.x.is_some())?;
        // Everything else stands where it is seen.
        let mut now = self.clone();
        let places = now.boards.iter_mut().map(|one| &mut one.place).chain(now.notes.iter_mut().map(|one| &mut one.place));
        for (n, (place, spot)) in places.zip(self.seen().spots).enumerate() {
            if n != at {
                *place = plane::words_of(&plane::Place::Point(spot.x, spot.y));
            }
        }
        let spot = now.laid().spots[at];
        Some(plane::words_of(&plane::Place::Point(spot.x, spot.y)))
    }

    // The user's moves are given up for the order the model made.
    fn settle(&mut self) {
        for board in self.boards.iter_mut() {
            (board.x, board.y) = (None, None);
        }
    }

    // A new board stands behind the last one of its group.
    fn add(&mut self, board: Board) {
        let at = self.boards.iter().rposition(|one| one.section == board.section).map_or(self.boards.len(), |at| at + 1);
        self.boards.insert(at, board);
    }
}

/// One design: its folder and what is on its canvas.
#[derive(Clone, Debug)]
pub struct Design {
    pub slug: String,
    pub dir: PathBuf,
    pub canvas: Canvas,
}

// The model and the user change a design at the same time, so each change is read, made and written alone.
fn alone() -> MutexGuard<'static, ()> {
    static BUSY: Mutex<()> = Mutex::new(());
    BUSY.lock().unwrap_or_else(|held| held.into_inner())
}

fn slug_of(name: &str) -> String {
    let mut out = String::new();
    for one in name.trim().chars().flat_map(char::to_lowercase) {
        if one.is_alphanumeric() {
            out.push(one);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { String::from("design") } else { out }
}

fn high_for(width: u32) -> u32 {
    match width {
        0..=500 => 844,
        501..=1000 => 1100,
        _ => 800,
    }
}

impl Design {
    fn load(root: &Path, slug: &str) -> Option<Design> {
        let slug = slug.to_string();
        if slug.is_empty() || slug.starts_with('.') || slug.contains(['/', '\\']) {
            return None;
        }
        let dir = root.join(&slug).canonicalize().ok()?;
        if !dir.is_dir() || !dir.starts_with(root.canonicalize().ok()?) {
            return None;
        }
        let mut canvas: Canvas = get(&dir, LIST).and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        if canvas.name.trim().is_empty() {
            canvas.name = slug.replace('-', " ");
        }
        // A name in the list comes from a file anybody may write: it names a file of this folder and no other.
        let plain = |file: &str| !file.is_empty() && !file.starts_with('.') && !file.contains(['/', '\\']);
        canvas.boards.retain(|one| plain(&one.file) && held(&dir, &one.file).is_some());
        canvas.gone.retain(|one| plain(&one.file));
        // A page somebody put into the folder is a board as well.
        let mut loose: Vec<String> = std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .map(|one| one.file_name().to_string_lossy().into_owned())
            .filter(|name| name.to_ascii_lowercase().ends_with(".html") && !name.starts_with('.'))
            .filter(|name| !canvas.boards.iter().any(|one| one.file == *name) && held(&dir, name).is_some())
            .collect();
        loose.sort();
        for file in loose {
            let id = file[..file.len() - 5].to_string();
            canvas.boards.push(Board { title: String::new(), id, file, width: 1280, height: 800, ..Board::default() });
        }
        if canvas.boards.is_empty() && canvas.gone.is_empty() && !dir.join(LIST).is_file() {
            return None;
        }
        Some(Design { slug, dir, canvas })
    }

    // The model worked on the design: it is the newest now, and the one a call means that names none.
    fn save(&mut self) -> Result<(), String> {
        self.canvas.touched = store::now_millis();
        self.store()
    }

    fn store(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.canvas).map_err(|why| why.to_string())?;
        put(&self.dir, LIST, text.as_bytes())
    }

    fn board(&self, asked: &str) -> Option<&Board> {
        self.canvas.boards.iter().find(|one| same(one, asked))
    }

    fn board_mut(&mut self, asked: &str) -> Option<&mut Board> {
        self.canvas.boards.iter_mut().find(|one| same(one, asked))
    }

    // Put a board in the place of the one with its id, or on the canvas as a new one.
    fn hold(&mut self, board: Board) {
        match self.board_mut(&board.id) {
            Some(held) => *held = board,
            None => self.canvas.add(board),
        }
    }

    fn text_of(&self, board: &Board) -> String {
        get(&self.dir, &board.file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
    }

    // The files several boards use, by name.
    fn shared(&self) -> Vec<(String, u64)> {
        let mut found: Vec<(String, u64)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|one| {
                let name = one.file_name().to_string_lossy().into_owned();
                (page::is_code(&name) && !name.starts_with('.')).then(|| one.metadata().map(|about| (name, about.len())).ok())?
            })
            .collect();
        found.sort();
        found
    }

    // Keep a file as it is, before it is changed.
    fn keep(&self, file: &str) {
        if let Some(bytes) = get(&self.dir, file) {
            self.keep_as(file, &bytes);
        }
    }

    fn keep_as(&self, file: &str, bytes: &[u8]) {
        // The versions are of use to the canvas and not to a repository.
        let _ = put(&self.dir, &format!("{BEFORE}/.gitignore"), b"*\n");
        let _ = put(&self.dir, &before(file), bytes);
    }

    // The groups of the canvas: the heading of each and its boards.
    fn groups(&self) -> Vec<(&str, Vec<&Board>)> {
        let mut groups: Vec<(&str, Vec<&Board>)> = Vec::new();
        for board in &self.canvas.boards {
            match groups.iter_mut().find(|(title, _)| *title == board.section) {
                Some((_, held)) => held.push(board),
                None => groups.push((&board.section, vec![board])),
            }
        }
        groups
    }

    fn ids(&self) -> String {
        self.groups()
            .into_iter()
            .map(|(title, held)| {
                let ids: Vec<&str> = held.iter().map(|one| one.id.as_str()).collect();
                if title.is_empty() { ids.join(", ") } else { format!("{title}: {}", ids.join(", ")) }
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    // The next id that no board has, in the manner of the one given: A2 after A1, home-2 after home.
    fn free_id(&self, like: &str) -> String {
        let digits = like.chars().rev().take_while(char::is_ascii_digit).count();
        let (stem, number) = like.split_at(like.len() - digits);
        let stem = if digits == 0 { format!("{stem}-") } else { stem.to_string() };
        let first: u32 = number.parse().unwrap_or(1);
        (first + 1..).map(|n| format!("{stem}{n}")).find(|id| self.board(id).is_none()).unwrap_or_default()
    }
}

fn same(board: &Board, asked: &str) -> bool {
    let asked = asked.trim();
    let bare = asked.strip_suffix(".html").unwrap_or(asked);
    board.id.eq_ignore_ascii_case(bare) || board.file.eq_ignore_ascii_case(asked)
}

/// How a board is called where a person reads it. An id such as A1 stands before the title, and one that is a word does not.
fn called(id: &str, title: &str) -> String {
    let short = id.chars().count() <= 4 && id.chars().any(|one| one.is_ascii_digit());
    match (title.trim(), short) {
        ("", _) => id.to_string(),
        (title, true) => format!("{id} {title}"),
        (title, false) => title.to_string(),
    }
}

fn before(file: &str) -> String {
    format!("{BEFORE}/{file}")
}

// A file of a design, followed through its links. A command of the sandbox can make a link to anywhere, and this program is not
// held by the sandbox, so what leads out of the folder of the design is not there.
fn held(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name).canonicalize().ok()?;
    (path.is_file() && path.starts_with(dir.canonicalize().ok()?)).then_some(path)
}

fn get(dir: &Path, name: &str) -> Option<Vec<u8>> {
    std::fs::read(held(dir, name)?).ok()
}

// Write a file of a design so that whoever reads it meanwhile finds the old one or the new one, never half of it. A link in its
// place is replaced and not followed.
fn put(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let problem = |why: std::io::Error| format!("{name} could not be written: {why}");
    let place = dir.join(name);
    let room = place.parent().unwrap_or(dir);
    std::fs::create_dir_all(room).map_err(problem)?;
    if !room.canonicalize().map_err(problem)?.starts_with(dir.canonicalize().map_err(problem)?) {
        return Err(format!("{name} leads out of the folder of the design"));
    }
    let side = room.join(format!(".{}.part", store::new_id()));
    std::fs::write(&side, bytes).and_then(|()| std::fs::rename(&side, &place)).map_err(|why| {
        let _ = std::fs::remove_file(&side);
        problem(why)
    })
}

// The folder of a new design, or of one that is there.
fn make_room(root: &Path, design: &mut Design) -> Result<(), String> {
    let made = std::fs::create_dir_all(&design.dir).and_then(|()| Ok((design.dir.canonicalize()?, root.canonicalize()?)));
    let (dir, root) = made.map_err(|why| format!("The folder of the design could not be made: {why}"))?;
    if !dir.starts_with(&root) {
        return Err(format!("{ROOT}/{} leads out of the working directory. Give the design another name.", design.slug));
    }
    design.dir = dir;
    Ok(())
}

/// Every design under this folder, the one that was changed last first.
pub fn all(root: &Path) -> Vec<Design> {
    let mut found: Vec<Design> =
        std::fs::read_dir(root).into_iter().flatten().flatten().filter_map(|one| Design::load(root, &one.file_name().to_string_lossy())).collect();
    found.sort_by(|a, b| b.canvas.touched.cmp(&a.canvas.touched).then_with(|| a.slug.cmp(&b.slug)));
    found
}

fn named(all: &[Design], asked: &str) -> Option<Design> {
    let asked = asked.trim().trim_end_matches('/');
    let last = asked.rsplit('/').next().unwrap_or(asked);
    let slug = slug_of(last);
    all.iter()
        .find(|one| one.canvas.name.eq_ignore_ascii_case(asked) || one.slug == last)
        .or_else(|| all.iter().find(|one| one.slug == slug || slug_of(&one.canvas.name) == slug))
        .cloned()
}

// ---------------------------------------------------------------- the tools

/// What a call works with besides its arguments.
pub struct Around<'a> {
    pub workdir: &'a Path,
    /// Whether the model can be shown pictures.
    pub sees: bool,
    /// Whether the sandbox of the chat is on, and what it lets a command reach.
    pub jailed: bool,
    pub access: tools::Access,
    /// The bytes of a file the user attached to the chat, by its name.
    pub attached: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    pub watch: &'a util::Watch,
}

impl Around<'_> {
    fn root(&self) -> Result<PathBuf, String> {
        editfile::place_kept(self.workdir, ROOT, self.jailed)
    }

    // The bytes of a file a page names, wherever the chat may read it.
    fn reach(&self, name: &str) -> Option<Vec<u8>> {
        let read = |name: &str| {
            let place = editfile::place_kept(self.workdir, name, self.jailed).ok()?;
            (std::fs::metadata(&place).ok()?.len() < 32 * 1024 * 1024).then(|| std::fs::read(&place).ok())?
        };
        let bare = name.trim_start_matches("./");
        // A page may name a file from its own folder, which is two below the working directory.
        read(name)
            .or_else(|| read(bare.trim_start_matches("../")))
            .or_else(|| (self.attached)(bare.rsplit('/').next().unwrap_or(bare)).filter(|bytes| !bytes.is_empty()))
    }
}

fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = tools::extract_object(text).unwrap_or(text);
    serde_json::from_str::<Value>(cut).ok().filter(Value::is_object)
}

fn text<'a>(given: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| given.get(*key).and_then(Value::as_str)).map(str::trim).filter(|one| !one.is_empty())
}

// A list of ids, however it was written: a list, or one text with commas.
fn listed_in(given: &Value, keys: &[&str]) -> Vec<String> {
    let Some(value) = keys.iter().find_map(|key| given.get(*key)) else { return Vec::new() };
    let pieces: Vec<String> = match value {
        Value::Array(list) => list.iter().filter_map(|one| one.as_str().map(String::from).or_else(|| one.as_u64().map(|n| n.to_string()))).collect(),
        Value::String(one) => one.split(',').map(String::from).collect(),
        _ => Vec::new(),
    };
    pieces.into_iter().map(|one| one.trim().to_string()).filter(|one| !one.is_empty()).collect()
}

fn told(output: String) -> Opening {
    Opening { report: tools::Report { ok: true, output }, pictures: Vec::new() }
}

fn refused(why: impl Into<String>) -> Opening {
    Opening { report: tools::Report { ok: false, output: why.into() }, pictures: Vec::new() }
}

/// Run one call of the suite.
pub fn run(name: &str, raw: &str, around: &Around) -> Opening {
    let Some(given) = object(raw) else {
        return refused(if name == BOARD_NAME {
            format!("The call did not arrive whole, so nothing was written. Write the board shorter, and add the rest with {EDIT_NAME}.")
        } else {
            String::from("The call needs a JSON object with its arguments.")
        });
    };
    let made = match name {
        BOARD_NAME => board(&given, around),
        EDIT_NAME => edit(&given, around),
        READ_NAME => read(&given, around),
        CANVAS_NAME => arrange(&given, around),
        LOOK_NAME => return look(&given, around).unwrap_or_else(refused),
        _ => Err(String::from("No such tool")),
    };
    made.map_or_else(refused, told)
}

/// What the block of a call names: the boards it is about, or the canvas.
pub fn partial_words(name: &str, raw: &str) -> String {
    let given = object(raw);
    let one = |key: &str| match &given {
        Some(given) => text(given, &[key]).unwrap_or_default().to_string(),
        None => tools::partial_text(raw, key),
    };
    match name {
        BOARD_NAME => called(&one("id"), &one("title")),
        EDIT_NAME => one("board"),
        LOOK_NAME => given.as_ref().map(|given| listed_in(given, &["boards", "board"]).join(", ")).unwrap_or_default(),
        READ_NAME => [one("board"), one("design")].into_iter().find(|one| !one.is_empty()).unwrap_or_default(),
        _ => [one("name"), one("design")].into_iter().find(|one| !one.is_empty()).unwrap_or_default(),
    }
}

// The design a call names, or the one that was worked on last.
fn chosen(given: &Value, around: &Around) -> Result<Design, String> {
    let all = all(&around.root()?);
    if all.is_empty() {
        return Err(format!("There is no design yet. The first {BOARD_NAME} makes one."));
    }
    match text(given, &["design"]) {
        None => Ok(all[0].clone()),
        Some(asked) => named(&all, asked).ok_or_else(|| {
            let names: Vec<String> = all.iter().map(|one| format!("\"{}\"", one.canvas.name)).collect();
            format!("There is no design \"{asked}\". There is: {}.", names.join(", "))
        }),
    }
}

fn no_board(design: &Design, asked: &str) -> String {
    format!("There is no board {asked} in \"{}\". There is: {}.", design.canvas.name, design.ids())
}

// An id as it may stand in a name of a file.
fn clean_id(asked: &str) -> Result<String, String> {
    let bare = asked.trim();
    let id = bare.strip_suffix(".html").unwrap_or(bare);
    let good = !id.is_empty() && id.chars().count() <= 32 && id.chars().all(|one| one.is_alphanumeric() || matches!(one, '-' | '_'));
    good.then(|| id.to_string()).ok_or_else(|| format!("\"{asked}\" is no id for a board. Use a short name of letters, digits, - and _, such as checkout or A1."))
}

// The page out of what a model wrote: without the fence around it, and with a doctype.
fn page_text(given: &str) -> String {
    let mut text = given.trim();
    if let Some(rest) = text.strip_prefix("```") {
        text = rest.split_once('\n').map_or("", |(_, body)| body).trim_end();
        text = text.strip_suffix("```").unwrap_or(text).trim();
    }
    let text = text.replace("\r\n", "\n");
    let low = text.get(..200).unwrap_or(&text).to_ascii_lowercase();
    if low.contains("<!doctype") { format!("{text}\n") } else { format!("<!doctype html>\n{text}\n") }
}

fn tweaks_of(given: &Value) -> Result<Option<Vec<Tweak>>, String> {
    let list = match given.get("tweaks") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(list)) => list.clone(),
        Some(Value::String(text)) => serde_json::from_str(text).map_err(|_| String::from("`tweaks` must be a list of objects."))?,
        Some(_) => return Err(String::from("`tweaks` must be a list of objects.")),
    };
    let word = |value: &Value| match value {
        Value::String(one) => one.trim().to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let mut made: Vec<Tweak> = Vec::new();
    for one in &list {
        let name = one.get("name").map(word).unwrap_or_default();
        let name = name.strip_prefix("data-").unwrap_or(&name).to_string();
        let bare = name.strip_prefix("--").unwrap_or(&name);
        if bare.is_empty() || !bare.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '-' | '_')) {
            return Err(format!("A tweak needs a `name`: a CSS variable such as --accent, or a word such as density. \"{name}\" is neither."));
        }
        let options: Vec<String> = one.get("options").and_then(Value::as_array).map(|list| list.iter().map(word).filter(|one| !one.is_empty()).collect()).unwrap_or_default();
        let number = |key: &str| one.get(key).and_then(|value| value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()));
        let (min, max) = (number("min"), number("max"));
        let mut value = one.get("value").or_else(|| one.get("default")).map(word).unwrap_or_default();
        let kind = if options.len() > 1 {
            "choice"
        } else if min.is_some() && max.is_some() {
            "range"
        } else if value.starts_with('#') {
            "color"
        } else if matches!(value.as_str(), "true" | "false" | "on" | "off") {
            "switch"
        } else {
            "text"
        };
        let unit = one.get("unit").map(word).unwrap_or_default();
        if kind == "range" {
            // 12px and 12 with the unit px are the same.
            value = value.trim_end_matches(|one: char| !one.is_ascii_digit()).to_string();
        }
        if value.is_empty() {
            value = if kind == "range" { min.unwrap_or_default().to_string() } else { options.first().cloned().unwrap_or_default() };
        }
        if kind == "switch" {
            value = String::from(if matches!(value.as_str(), "true" | "on") { "on" } else { "off" });
        }
        let label = one.get("label").map(word).filter(|one| !one.is_empty()).unwrap_or_else(|| bare.replace(['-', '_'], " "));
        made.push(Tweak { name, label, kind: String::from(kind), value, min, max, step: number("step"), unit, options });
    }
    Ok(Some(made))
}

// The words of a page about what was wrong in it, for the answer of the call that wrote it.
fn notes(design: &Design, board: &Board, text: &str, settled: &page::Settled) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(tag) = page::unfinished(text) {
        out.push(format!("The page stops before its end: {tag} is missing. Finish it with {EDIT_NAME}."));
    }
    if !settled.copied.is_empty() {
        let list: Vec<String> = settled.copied.iter().map(|(was, now)| if was == now { was.clone() } else { format!("{was} is now {now}") }).collect();
        out.push(format!("Copied into the design: {}.", list.join(", ")));
    }
    if !settled.missing.is_empty() {
        out.push(format!("Not found, so not shown: {}. Name a file of the working directory or one the user attached, or draw it with SVG or CSS.", settled.missing.join(", ")));
    }
    let web = page::from_the_web(text);
    if !web.is_empty() {
        out.push(format!("Not loaded: {}. A board gets nothing from the web but Google Fonts. Write it into the page.", web.join(", ")));
    }
    let lost: Vec<String> = goes_of(text)
        .into_iter()
        .filter(|to| !design.canvas.boards.iter().any(|one| same(one, to.trim_start_matches('#')) || one.title.eq_ignore_ascii_case(to)))
        .collect();
    if !lost.is_empty() {
        out.push(format!("data-go names boards that are not there yet: {}.", lost.join(", ")));
    }
    let code: String = design.shared().iter().filter_map(|(name, _)| get(&design.dir, name)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).collect();
    let unused: Vec<&str> = board.tweaks.iter().map(|one| one.name.as_str()).filter(|name| !text.contains(name) && !code.contains(name)).collect();
    if !unused.is_empty() {
        out.push(format!("Nothing in the page uses the tweak {}: use it as var(--name), or as [data-name=value] on the root.", unused.join(", ")));
    }
    out
}

// The boards a page leads to with `data-go`.
fn goes_of(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, word) in text.match_indices("data-go=") {
        let rest = &text[at + word.len()..];
        let to = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or_default(),
            _ => rest.split(|one: char| one.is_whitespace() || one == '>').next().unwrap_or_default(),
        };
        // What a script puts together is not known here.
        if to.is_empty() || to.contains(['$', '{', '+', '\\', '<', '"', '\'']) || found.iter().any(|one| one == to) {
            continue;
        }
        found.push(to.to_string());
    }
    found
}

fn size_in(given: &Value) -> (Option<u32>, Option<u32>) {
    (
        viewimage::whole_number(given, &["width"]).map(|one| one.clamp(120, 3840)),
        viewimage::whole_number(given, &["height"]).map(|one| one.clamp(80, 8000)),
    )
}

// A board as a call describes it: the one with this id with what the call says anew, or a new one.
fn headed(design: &Design, id: &str, given: &Value) -> Result<Board, String> {
    let was = design.board(id).cloned();
    let new = was.is_none();
    let mut board = was.unwrap_or_else(|| Board { file: format!("{}.html", id.to_lowercase()), id: id.to_string(), ..Board::default() });
    let (wide, high) = size_in(given);
    if new {
        board.width = wide.unwrap_or(1280);
        board.height = high.unwrap_or_else(|| high_for(board.width));
    } else {
        board.height = high.unwrap_or(if wide.is_some_and(|wide| wide != board.width) { high_for(wide.unwrap_or_default()) } else { board.height });
        board.width = wide.unwrap_or(board.width);
    }
    if let Some(title) = text(given, &["title"]) {
        // The id stands before the title already.
        let bare = title.strip_prefix(board.id.as_str()).filter(|rest| rest.starts_with([' ', '.', ':', '-', '\u{b7}']));
        board.title = bare.map(|rest| rest.trim_start_matches([' ', '.', ':', '-', '\u{b7}'])).filter(|one| !one.is_empty()).unwrap_or(title).to_string();
    }
    if let Some(section) = text(given, &["section"]) {
        board.section = section.to_string();
    }
    if let Some(place) = plane::asked(given)? {
        board.place = place;
        (board.x, board.y) = (None, None);
        let mut with = design.clone();
        with.hold(board.clone());
        board.place = with.canvas.beside_the_moved(&board.id).unwrap_or(board.place);
    }
    Ok(board)
}

// What is not as it may have been meant in the places of the canvas: an id that is not there, and boards that lie over others.
fn misplaced(design: &Design, only: Option<&str>) -> Vec<String> {
    let canvas = &design.canvas;
    let ids: Vec<&str> = canvas.boards.iter().map(|one| one.id.as_str()).chain(canvas.notes.iter().map(|one| one.id.as_str())).collect();
    let places = canvas.boards.iter().map(|one| one.place.as_str()).chain(canvas.notes.iter().map(|one| one.place.as_str()));
    let there = |id: &str| ids.iter().any(|one| one.eq_ignore_ascii_case(id));
    let mine = |id: &str| only.is_none_or(|only| only.eq_ignore_ascii_case(id));
    let mut said = Vec::new();
    for (id, place) in ids.iter().zip(places) {
        if let Some(plane::Place::Beside(_, by)) = plane::parse(place).filter(|_| mine(id)) {
            if !there(&by) {
                said.push(format!("{id} is to stand \"{place}\", but there is no {by} yet. Until then it stands in its group."));
            }
        }
    }
    for (one, other) in plane::over(&canvas.laid().spots) {
        if mine(ids[one]) || mine(ids[other]) {
            said.push(format!("{} and {} lie over each other. If that is not meant, give one of them another `at`.", ids[one], ids[other]));
        }
    }
    said.truncate(8);
    said
}

fn board(given: &Value, around: &Around) -> Result<String, String> {
    let html = ["html", "content", "code"].iter().find_map(|key| given.get(*key).and_then(Value::as_str)).filter(|one| !one.trim().is_empty());
    let Some(html) = html else {
        return Err(format!("The call needs `html`, the whole page of the board. To change a part of a board, use {EDIT_NAME}."));
    };
    if html.len() > MOST_TEXT {
        return Err(String::from("The page is too long for a board. Put pictures into files, and name them in it."));
    }
    let tweaks = tweaks_of(given)?;
    let root = around.root()?;
    let _alone = alone();
    let found = all(&root);
    let asked = text(given, &["design"]);
    let mut design = match asked.map(|asked| (asked, named(&found, asked))) {
        Some((_, Some(design))) => design,
        None if !found.is_empty() => found[0].clone(),
        other => {
            let name = other.map(|(asked, _)| asked).or_else(|| text(given, &["title"])).unwrap_or("Design");
            let slug = slug_of(name);
            Design { dir: root.join(&slug), slug, canvas: Canvas { name: name.to_string(), ..Canvas::default() } }
        }
    };
    let id = match (text(given, &["id", "board"]), text(given, &["title"])) {
        (Some(asked), _) => clean_id(asked)?,
        (None, Some(title)) => slug_of(title).chars().take(24).collect(),
        (None, None) => design.free_id("board"),
    };
    let new = design.board(&id).is_none();
    if new && design.canvas.boards.len() >= MOST_BOARDS {
        return Err(format!("A canvas holds {MOST_BOARDS} boards. Take some off with {CANVAS_NAME}, or name another `design`."));
    }
    let mut board = headed(&design, &id, given)?;
    if let Some(tweaks) = tweaks {
        board.values.retain(|name, _| tweaks.iter().any(|one| one.name == *name));
        board.tweaks = tweaks;
    }
    make_room(&root, &mut design)?;
    let settled = page::settle(&design.dir, &page_text(html), &|name| around.reach(name));
    if !new {
        design.keep(&board.file);
    }
    put(&design.dir, &board.file, settled.text.as_bytes())?;
    design.hold(board.clone());
    design.canvas.gone.retain(|one| !one.id.eq_ignore_ascii_case(&board.id));
    design.save()?;
    let mut out = format!(
        "Board {} \"{}\" is {} the canvas \"{}\", {} by {} pixels ({ROOT}/{}/{}). The user sees it.",
        board.id,
        board.title,
        if new { "on" } else { "written anew on" },
        design.canvas.name,
        board.width,
        board.height,
        design.slug,
        board.file
    );
    for note in notes(&design, &board, &settled.text, &settled).into_iter().chain(misplaced(&design, Some(&board.id))) {
        out.push_str(&format!("\n- {note}"));
    }
    out.push_str(&format!("\nOn the canvas: {}. When the boards of this step are written, look at them with {LOOK_NAME}.", design.ids()));
    Ok(out)
}

fn edit(given: &Value, around: &Around) -> Result<String, String> {
    let Some(asked) = text(given, &["board", "id", "file", "path"]) else {
        return Err(String::from("The call needs `board`: the id of a board, or the name of a shared file."));
    };
    let _alone = alone();
    let mut design = chosen(given, around)?;
    let file = match design.board(asked) {
        Some(board) => board.file.clone(),
        None => {
            let bare = asked.rsplit('/').next().unwrap_or(asked);
            design.shared().into_iter().map(|(name, _)| name).find(|name| name == bare).ok_or_else(|| no_board(&design, asked))?
        }
    };
    let was = get(&design.dir, &file).ok_or_else(|| no_board(&design, asked))?;
    let mut call = given.clone();
    let list = call.as_object_mut().ok_or("The call needs an object")?;
    for key in ["file", "file_path", "filename", "name"] {
        list.shift_remove(key);
    }
    list.insert(String::from("path"), json!(format!("{ROOT}/{}/{file}", design.slug)));
    let made = editfile::edit_room(around.workdir, &call.to_string(), around.jailed);
    if !made.ok {
        return Err(made.output);
    }
    let now = get(&design.dir, &file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let settled = page::settle(&design.dir, &now, &|name| around.reach(name));
    // What it was before the change is kept only now that there was one.
    if was != now.as_bytes() {
        design.keep_as(&file, &was);
    }
    if settled.text != now {
        put(&design.dir, &file, settled.text.as_bytes())?;
    }
    design.save()?;
    let mut out = made.output;
    if let Some(board) = design.board(asked).cloned() {
        for note in notes(&design, &board, &settled.text, &settled) {
            out.push_str(&format!("\n- {note}"));
        }
    } else {
        let users: Vec<&str> = design.canvas.boards.iter().filter(|one| design.text_of(one).contains(&file)).map(|one| one.id.as_str()).collect();
        out.push_str(&if users.is_empty() { String::from("\n- No board uses this file.") } else { format!("\nUsed by {}.", users.join(", ")) });
    }
    Ok(out)
}

// A canvas in words: its groups, boards and settings, and where they stand.
fn overview(design: &Design) -> String {
    let canvas = &design.canvas;
    let mut out = format!("Canvas \"{}\" in {ROOT}/{}, its groups in {}", canvas.name, design.slug, if canvas.layout.is_empty() { plane::LAYOUTS[0] } else { &canvas.layout });
    let laid = canvas.seen();
    let spot = |id: &str| canvas.boards.iter().position(|one| one.id == id).map(|at| laid.spots[at]).unwrap_or_default();
    for (title, boards) in design.groups() {
        if !title.is_empty() {
            out.push_str(&format!("\n\n{title}"));
        }
        for board in boards {
            let size = std::fs::metadata(design.dir.join(&board.file)).map(|about| about.len()).unwrap_or_default();
            let at = spot(&board.id);
            let why = match plane::parse(&board.place) {
                _ if board.x.is_some() => String::from(", moved there by the user"),
                Some(plane::Place::Beside(..)) => format!(" ({})", board.place),
                _ => String::new(),
            };
            out.push_str(&format!("\n- {} \"{}\", {} by {} pixels at {}, {}{why}, {} letters", board.id, board.title, board.width, board.height, at.x, at.y, util::count(size)));
            for tweak in &board.tweaks {
                let value = match board.values.get(&tweak.name) {
                    Some(set) if *set != tweak.value => format!("{set}, set by the user (you wrote {})", tweak.value),
                    _ => tweak.value.clone(),
                };
                out.push_str(&format!("\n  tweak {}: {value}", tweak.name));
            }
        }
    }
    if !canvas.notes.is_empty() {
        out.push_str("\n\nNotes");
        for (note, at) in canvas.notes.iter().zip(&laid.spots[canvas.boards.len()..]) {
            out.push_str(&format!("\n- {} ({}) at {}, {}: {}", note.id, note.size, at.x, at.y, note.text.replace('\n', " ")));
        }
    }
    if !canvas.arrows.is_empty() {
        let words = |one: &plane::Arrow| if one.text.is_empty() { String::new() } else { format!(" \"{}\"", one.text) };
        let list: Vec<String> = canvas.arrows.iter().map(|one| format!("{} to {}{}", one.from, one.to, words(one))).collect();
        out.push_str(&format!("\n\nArrows: {}", list.join(", ")));
    }
    let shared = design.shared();
    if !shared.is_empty() {
        let list: Vec<String> = shared.iter().map(|(name, _)| name.clone()).collect();
        out.push_str(&format!("\n\nShared files: {}", list.join(", ")));
    }
    out
}

fn read(given: &Value, around: &Around) -> Result<String, String> {
    let design = chosen(given, around)?;
    let Some(asked) = text(given, &["board", "id", "file"]) else {
        let others: Vec<String> = all(&around.root()?).iter().filter(|one| one.slug != design.slug).map(|one| format!("\"{}\"", one.canvas.name)).collect();
        let more = if others.is_empty() { String::new() } else { format!("\n\nOther canvases: {}", others.join(", ")) };
        return Ok(overview(&design) + &more);
    };
    let file = match design.board(asked) {
        Some(board) => board.file.clone(),
        None => design.shared().into_iter().map(|(name, _)| name).find(|name| name == asked).ok_or_else(|| no_board(&design, asked))?,
    };
    let whole = get(&design.dir, &file).ok_or_else(|| format!("{file} could not be read"))?;
    let whole = String::from_utf8_lossy(&whole);
    let lines: Vec<&str> = whole.lines().collect();
    let from = viewimage::whole_number(given, &["from_line", "from"]).map_or(1, |one| one as usize).clamp(1, lines.len().max(1));
    let to = viewimage::whole_number(given, &["to_line", "to"]).map_or(lines.len(), |one| one as usize).clamp(from, lines.len().max(from));
    let mut room = MOST_READ;
    let mut last = from - 1;
    let mut body = String::new();
    for line in lines.iter().take(to).skip(from - 1) {
        if line.len() > room && last >= from {
            break;
        }
        room = room.saturating_sub(line.len() + 1);
        body.push_str(line);
        body.push('\n');
        last += 1;
    }
    let mut out = format!("{file}, lines {from} to {last} of {}, as they stand in the file:\n{body}", lines.len());
    if last < to {
        out.push_str(&format!("\nTo go on, make the same call with `from_line` {}.", last + 1));
    }
    Ok(out)
}

fn arrange(given: &Value, around: &Around) -> Result<String, String> {
    let _alone = alone();
    let root = around.root()?;
    let mut done: Vec<String> = Vec::new();
    let files: Vec<(String, String)> = match given.get("files") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|one| Some((text(one, &["name", "file", "path"])?.to_string(), one.get("text").or_else(|| one.get("content"))?.as_str()?.to_string())))
            .collect(),
        Some(Value::Object(list)) => list.iter().filter_map(|(name, body)| Some((name.clone(), body.as_str()?.to_string()))).collect(),
        _ => Vec::new(),
    };
    let composes = !files.is_empty() || ["layout", "notes", "columns"].iter().any(|key| given.get(*key).is_some_and(|one| !one.is_null()));
    // Shared files and the layout may come before the first board, and make the design.
    let mut design = match chosen(given, around) {
        Ok(design) => design,
        Err(why) => {
            let name = text(given, &["design", "name"]).filter(|_| composes).ok_or(why)?;
            let slug = slug_of(name);
            done.push(format!("The canvas \"{name}\" is made"));
            Design { dir: root.join(&slug), slug, canvas: Canvas { name: name.to_string(), ..Canvas::default() } }
        }
    };
    if composes {
        make_room(&root, &mut design)?;
    }
    for (name, body) in &files {
        let name = name.trim().trim_start_matches("./");
        if !page::is_code(name) || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(format!("\"{name}\" cannot be shared. A shared file is a plain name that ends in .css or .js."));
        }
        design.keep(name);
        let settled = page::settle(&design.dir, body, &|name| around.reach(name));
        put(&design.dir, name, settled.text.as_bytes())?;
        let link = if name.ends_with(".css") { format!("<link rel=\"stylesheet\" href=\"{name}\">") } else { format!("<script src=\"{name}\"></script>") };
        done.push(format!("{name} is saved; a board uses it with {link}"));
        if !settled.missing.is_empty() {
            done.push(format!("{name} names files that are not there: {}", settled.missing.join(", ")));
        }
    }
    if let Some(name) = text(given, &["name"]).filter(|name| *name != design.canvas.name) {
        design.canvas.name = name.to_string();
        done.push(format!("The canvas is now called \"{name}\""));
    }
    if let Some(Value::Array(list)) = given.get("copy") {
        for one in list {
            let (Some(from), Some(to)) = (text(one, &["from"]), text(one, &["to"])) else {
                return Err(String::from("Each `copy` needs `from` and `to`, the ids of two boards."));
            };
            let mut board = design.board(from).cloned().ok_or_else(|| no_board(&design, from))?;
            let id = clean_id(to)?;
            if design.board(&id).is_some() {
                return Err(format!("There is a board {id} already."));
            }
            let body = design.text_of(&board);
            let near = design.canvas.boards.iter().position(|one| same(one, from)).unwrap_or_default();
            board.place = beside(&board);
            board.file = format!("{}.html", id.to_lowercase());
            board.id = id;
            (board.x, board.y) = (None, None);
            if let Some(place) = plane::asked(one)? {
                board.place = place;
            }
            board.title = text(one, &["title"]).unwrap_or(&board.title).to_string();
            board.section = text(one, &["section"]).unwrap_or(&board.section).to_string();
            put(&design.dir, &board.file, body.as_bytes())?;
            let at = design.canvas.boards.iter().rposition(|one| one.section == board.section).unwrap_or(near.max(design.canvas.boards.len() - 1));
            done.push(format!("{} is a copy of {from}", board.id));
            design.canvas.boards.insert(at + 1, board);
        }
    }
    if let Some(Value::Array(list)) = given.get("boards") {
        for one in list {
            let asked = text(one, &["id", "board"]).ok_or("Each of `boards` needs its `id`.")?.to_string();
            let (wide, high) = size_in(one);
            let place = plane::asked(one)?;
            if design.board(&asked).is_none() {
                return Err(no_board(&design, &asked));
            }
            if let Some(board) = design.board_mut(&asked) {
                board.title = text(one, &["title"]).unwrap_or(&board.title).to_string();
                board.section = text(one, &["section"]).unwrap_or(&board.section).to_string();
                board.width = wide.unwrap_or(board.width);
                board.height = high.unwrap_or(board.height);
                if let Some(place) = place {
                    board.place = place;
                    (board.x, board.y) = (None, None);
                }
                done.push(format!("{} is changed", board.id));
            }
            if let (Some(place), Some(board)) = (design.canvas.beside_the_moved(&asked), design.board_mut(&asked)) {
                board.place = place;
            }
        }
    }
    if let Some(layout) = text(given, &["layout"]) {
        let known = plane::LAYOUTS.iter().find(|one| one.eq_ignore_ascii_case(layout) || one.trim_end_matches('s').eq_ignore_ascii_case(layout));
        let known = known.ok_or_else(|| format!("There is no layout \"{layout}\". There is: {}. For any other, give the boards an `at`.", plane::LAYOUTS.join(", ")))?;
        design.canvas.layout = known.to_string();
        design.canvas.settle();
        done.push(format!("The groups stand in {known}"));
    }
    if let Some(columns) = viewimage::whole_number(given, &["columns"]) {
        design.canvas.columns = (columns as usize).min(MOST_BOARDS);
        done.push(format!("A grid has {columns} columns"));
    }
    if let Some(Value::Array(list)) = given.get("notes") {
        for one in list {
            write_down(&mut design, one)?;
        }
        done.push(String::from("The notes are on the canvas"));
    }
    if let Some(Value::Array(list)) = given.get("arrows") {
        design.canvas.arrows.clear();
        for one in list.iter().take(MOST_BOARDS * 2) {
            let (Some(from), Some(to)) = (text(one, &["from"]), text(one, &["to"])) else {
                return Err(String::from("Each of `arrows` needs `from` and `to`, the ids of two boards."));
            };
            let words = text(one, &["text", "label"]).unwrap_or_default().chars().take(60).collect();
            design.canvas.arrows.push(plane::Arrow { from: from.to_string(), to: to.to_string(), text: words });
        }
        done.push(format!("{} arrows are drawn", design.canvas.arrows.len()));
    }
    for asked in listed_in(given, &["remove"]) {
        if let Some(at) = design.canvas.notes.iter().position(|one| one.id.eq_ignore_ascii_case(&asked)) {
            design.canvas.notes.remove(at);
        } else {
            take_off(&mut design, &asked)?;
        }
        done.push(format!("{asked} is off the canvas"));
    }
    let order = listed_in(given, &["order"]);
    if !order.is_empty() {
        let place = |board: &Board| order.iter().position(|one| same(board, one)).unwrap_or(order.len());
        design.canvas.boards.sort_by_key(place);
        design.canvas.settle();
        done.push(String::from("The boards stand in the new order"));
    }
    if done.is_empty() {
        return Ok(format!("Nothing was changed.\n\n{}", overview(&design)));
    }
    design.save()?;
    let mut out = done.join(".\n") + ".";
    let ids: Vec<&str> = design.canvas.boards.iter().map(|one| one.id.as_str()).collect();
    for one in design.canvas.arrows.iter().filter(|one| ![&one.from, &one.to].iter().all(|end| ids.iter().any(|id| id.eq_ignore_ascii_case(end)))) {
        out.push_str(&format!("\n- The arrow from {} to {} waits for a board that is not there yet.", one.from, one.to));
    }
    for one in misplaced(&design, None) {
        out.push_str(&format!("\n- {one}"));
    }
    Ok(format!("{out}\n\n{}", overview(&design)))
}

// Words for the canvas, new or in the place of those with the same id.
fn write_down(design: &mut Design, given: &Value) -> Result<(), String> {
    let id = clean_id(text(given, &["id"]).ok_or("Each of `notes` needs an `id` and its `text`.")?)?;
    if design.board(&id).is_some() {
        return Err(format!("There is a board {id} already. Give the note another id."));
    }
    let was = design.canvas.notes.iter().position(|one| one.id.eq_ignore_ascii_case(&id));
    let mut note = was.map(|at| design.canvas.notes[at].clone()).unwrap_or_else(|| plane::Note { id, size: String::from("text"), ..plane::Note::default() });
    match text(given, &["text"]) {
        Some(words) => note.text = words.trim().chars().take(1200).collect(),
        None if was.is_none() => return Err(format!("The note {} needs its `text`.", note.id)),
        None => {}
    }
    if let Some(size) = text(given, &["size"]) {
        note.size = String::from(match size.to_ascii_lowercase().as_str() {
            "title" => "title",
            "heading" => "heading",
            _ => "text",
        });
    }
    note.width = viewimage::whole_number(given, &["width"]).map(|one| one.clamp(80, 6000)).or(note.width);
    if let Some(place) = plane::asked(given)? {
        note.place = place;
    }
    match was {
        Some(at) => design.canvas.notes[at] = note,
        None if design.canvas.notes.len() >= MOST_BOARDS => return Err(format!("A canvas holds {MOST_BOARDS} notes.")),
        None => design.canvas.notes.push(note),
    }
    let at = was.unwrap_or(design.canvas.notes.len() - 1);
    if let Some(place) = design.canvas.beside_the_moved(&design.canvas.notes[at].id.clone()) {
        design.canvas.notes[at].place = place;
    }
    Ok(())
}

// The place of a copy: in the group as the first one, or beside it when that has a place of its own.
fn beside(board: &Board) -> String {
    if board.place.is_empty() { String::new() } else { plane::words_of(&plane::Place::Beside(plane::Side::Right, board.id.clone())) }
}

// Take a board off. Its page is kept with the versions, so it can be put back.
fn take_off(design: &mut Design, asked: &str) -> Result<(), String> {
    let at = design.canvas.boards.iter().position(|one| same(one, asked)).ok_or_else(|| no_board(design, asked))?;
    let board = design.canvas.boards[at].clone();
    design.keep(&board.file);
    if held(&design.dir, &before(&board.file)).is_none() {
        return Err(format!("{} could not be put away, so it stays.", board.id));
    }
    std::fs::remove_file(design.dir.join(&board.file)).map_err(|why| format!("{} could not be taken off: {why}", board.id))?;
    // What stood by it stays where it is.
    let spots = design.canvas.laid().spots;
    let leaves = |place: &str| matches!(plane::parse(place), Some(plane::Place::Beside(_, by)) if by.eq_ignore_ascii_case(&board.id));
    let places = design.canvas.boards.iter_mut().map(|one| &mut one.place).chain(design.canvas.notes.iter_mut().map(|one| &mut one.place));
    for (place, spot) in places.zip(&spots).filter(|(place, _)| leaves(place)) {
        *place = plane::words_of(&plane::Place::Point(spot.x, spot.y));
    }
    design.canvas.boards.remove(at);
    design.canvas.gone.retain(|one| one.id != board.id);
    design.canvas.gone.push(board);
    let many = design.canvas.gone.len().saturating_sub(20);
    design.canvas.gone.drain(..many);
    Ok(())
}

// ---------------------------------------------------------------- a look

// What the script in the page of a board is told.
fn about(design: &Design, board: &Board) -> Value {
    let boards: Vec<Value> = design.canvas.boards.iter().map(|one| json!({ "id": one.id, "title": one.title })).collect();
    let values: serde_json::Map<String, Value> = values_of(board).into_iter().map(|(name, value)| (name, json!(value))).collect();
    json!({ "id": board.id, "boards": boards, "values": values, "lines": page::lines_before() })
}

// The settings of a board as they stand, in the words of CSS.
fn values_of(board: &Board) -> Vec<(String, String)> {
    board
        .tweaks
        .iter()
        .map(|one| {
            let value = board.values.get(&one.name).unwrap_or(&one.value);
            (one.name.clone(), if one.kind == "range" { format!("{value}{}", one.unit) } else { value.clone() })
        })
        .collect()
}

fn look(given: &Value, around: &Around) -> Result<Opening, String> {
    let design = chosen(given, around)?;
    let asked = listed_in(given, &["boards", "board", "id"]);
    let mut boards: Vec<Board> = Vec::new();
    if asked.is_empty() {
        boards.extend(design.canvas.boards.iter().cloned());
    }
    for one in &asked {
        boards.push(design.board(one).cloned().ok_or_else(|| no_board(&design, one))?);
    }
    if boards.is_empty() {
        return Err(format!("There is no board on \"{}\" yet.", design.canvas.name));
    }
    let left: Vec<String> = boards.iter().skip(MOST_LOOKED).map(|one| one.id.clone()).collect();
    boards.truncate(MOST_LOOKED);
    let on = |key: &str| given.get(key).is_some_and(|one| one == &json!(true) || one == &json!("true"));
    // The whole canvas on one picture. The pages of the boards are still opened, for what is wrong in them.
    let afar = on("canvas") && around.sees;
    let (wide, high) = size_in(given);
    let scroll = given.get("scroll_y").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as u64;
    let script = given.get("script").and_then(Value::as_str).filter(|one| !one.trim().is_empty());
    let whole = on("full_page");
    let sizes: Vec<(u32, u32)> = boards.iter().map(|one| (wide.unwrap_or(one.width), high.unwrap_or(one.height).min(2400))).collect();
    let drawn = viewpage::draw(around.workdir, around.jailed, around.access, around.watch, |room| {
        let mut requests = Vec::new();
        for (n, (board, (wide, high))) in boards.iter().zip(&sizes).enumerate() {
            let place = room.join(format!("board-{n}.html"));
            std::fs::write(&place, page::live(&design.dir, &design.text_of(board), &about(&design, board)))?;
            requests.push(json!({
                "page": place.display().to_string(),
                "width": wide, "height": high, "wait_ms": 600,
                "scroll_y": if whole { Value::Null } else { json!(scroll) },
                "full_page": whole,
                "script": script,
                "facts": include_str!("facts.js"),
            }));
        }
        if afar {
            let (page, wide, high) = page_from_afar(&design);
            let place = room.join("canvas.html");
            std::fs::write(&place, page)?;
            requests.push(json!({ "page": place.display().to_string(), "width": wide, "height": high, "wait_ms": 1200, "scroll_y": 0 }));
        }
        Ok(requests)
    })?;
    let canvas = drawn.get(boards.len()).and_then(|one| one.shots.first().cloned());

    let mut lines: Vec<String> = Vec::new();
    let mut shots: Vec<(String, Vec<u8>)> = Vec::new();
    for (n, ((board, (wide, high)), made)) in boards.iter().zip(&sizes).zip(drawn).enumerate() {
        let answer = &made.answer;
        let list = |key: &str| -> Vec<String> { answer[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect() };
        let mut said: Vec<String> = Vec::new();
        if let Some(error) = answer["error"].as_str() {
            said.push(format!("It could not be shown: {error}."));
        }
        said.extend(list("console").into_iter().map(|one| format!("Script: {}", in_the_file(&one, &format!("board-{n}.html:"), &board.file))));
        said.extend(list("broken").into_iter().map(|one| format!("Picture not loaded: {}", if one.starts_with("data:") { "a file that is no picture" } else { &one })));
        said.extend(list("notes"));
        said.extend(list("facts"));
        let head = format!("{} {}, {wide} by {high}", board.id, board.title);
        lines.push(if said.is_empty() { format!("{head}: no fault found.") } else { format!("{head}:\n- {}", said.join("\n- ")) });
        if let Some(shot) = made.shots.into_iter().next() {
            shots.push((format!("{} {}", board.id, board.title), shot));
        }
    }
    let mut out = String::new();
    let mut pictures: Vec<Picture> = Vec::new();
    if !around.sees {
        out.push_str("You cannot see pictures, so this is only what was measured in the pages.\n");
    } else if afar {
        let bytes = canvas.ok_or("The browser made no picture of the canvas")?;
        out.push_str("The whole canvas as the user sees it. Judge the layout by it, and a board by a look at that board.\n");
        pictures.push(picture(&design.canvas.name, &bytes));
    } else if shots.len() == 1 {
        let (name, bytes) = &shots[0];
        out.push_str("The board as a browser draws it.\n");
        pictures.push(picture(name.trim(), bytes));
    } else if shots.len() > 1 {
        let (made, laid) = together(&shots)?;
        out.push_str(&format!("The boards as a browser draws them, on {laid}. Look at one alone to judge its details.\n"));
        pictures = made;
    }
    out.push_str(&lines.join("\n"));
    if on("canvas") {
        for one in misplaced(&design, None) {
            out.push_str(&format!("\n- {one}"));
        }
        out.push_str(&format!("\n\n{}\n", overview(&design)));
    }
    if !left.is_empty() {
        out.push_str(&format!("\nNot shown, for one look takes {MOST_LOOKED}: {}.", left.join(", ")));
    }
    if around.jailed && !around.access.net() {
        out.push_str("\nThe sandbox has no network, so Google Fonts are replaced by their fallbacks here. The user sees the real ones.");
    }
    let ok = !pictures.is_empty() || !around.sees;
    Ok(Opening { report: tools::Report { ok, output: out }, pictures })
}

fn picture(name: &str, bytes: &[u8]) -> Picture {
    Picture { name: format!("{name}.png"), mime: String::from("image/png"), data: format!("data:image/png;base64,{}", util::b64(bytes)), parts: Vec::new() }
}

// A page with every board in a frame, at the place and in the size it has on the canvas, and the size of that page.
fn page_from_afar(design: &Design) -> (String, u32, u32) {
    let canvas = &design.canvas;
    let laid = canvas.seen();
    let (left, top, right, low) = plane::around(laid.spots.iter()).unwrap_or((0.0, 0.0, 1280.0, 800.0));
    let scale = (1600.0 / (right - left)).min(1300.0 / (low - top)).min(1.0);
    let (edge, head) = (28.0, 76.0);
    let safe = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let at = |x: f64, y: f64| ((x - left) * scale + edge, (y - top) * scale + head);
    let mut body = String::new();
    for (board, spot) in canvas.boards.iter().zip(&laid.spots) {
        let (x, y) = at(spot.x, spot.y);
        let page = page::alone(&design.dir, &design.text_of(board), &values_of(board));
        body.push_str(&format!(
            "<iframe sandbox=\"allow-scripts\" style=\"left:{x}px;top:{y}px;width:{}px;height:{}px\" srcdoc=\"{}\"></iframe>\
             <i style=\"left:{x}px;top:{}px;width:{}px\">{}</i>\n",
            spot.w,
            spot.h,
            page.replace('&', "&amp;").replace('"', "&quot;"),
            y - 20.0,
            (spot.w * scale).max(30.0),
            safe(&called(&board.id, &board.title))
        ));
    }
    for head in &laid.heads {
        let (x, y) = at(head.x, head.y);
        let size = (58.0 * scale).clamp(13.0, 46.0);
        body.push_str(&format!("<b style=\"left:{x}px;top:{}px;font-size:{size}px\">{}</b>\n", y - 24.0 - size * 1.2, safe(&head.title)));
    }
    for (note, spot) in canvas.notes.iter().zip(&laid.spots[canvas.boards.len()..]) {
        let (x, y) = at(spot.x, spot.y);
        let (size, line) = note.letters();
        let weight = if note.size == "text" { 400 } else { 700 };
        body.push_str(&format!("<p style=\"left:{x}px;top:{y}px;width:{}px;font-size:{size}px;line-height:{line};font-weight:{weight}\">{}</p>\n", spot.w, safe(&note.text)));
    }
    let middle = |id: &str| canvas.boards.iter().position(|one| one.id.eq_ignore_ascii_case(id)).map(|n| laid.spots[n]);
    let mut lines = String::new();
    for arrow in &canvas.arrows {
        let (Some(a), Some(b)) = (middle(&arrow.from), middle(&arrow.to)) else { continue };
        // From the side of the one to the side of the other that faces it.
        let beside = (b.x - a.x - a.w).max(a.x - b.x - b.w) > (b.y - a.y - a.h).max(a.y - b.y - b.h);
        let (from, to) = if beside {
            let right = b.x > a.x;
            ((if right { a.x + a.w } else { a.x }, a.y + a.h / 2.0), (if right { b.x } else { b.x + b.w }, b.y + b.h / 2.0))
        } else {
            let down = b.y > a.y;
            ((a.x + a.w / 2.0, if down { a.y + a.h } else { a.y }), (b.x + b.w / 2.0, if down { b.y } else { b.y + b.h }))
        };
        let ((x1, y1), (x2, y2)) = (at(from.0, from.1), at(to.0, to.1));
        lines.push_str(&format!(
            "<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" marker-end=\"url(#end)\"/><text x=\"{}\" y=\"{}\"{}>{}</text>\n",
            (x1 + x2) / 2.0 + if beside { 0.0 } else { 8.0 },
            (y1 + y2) / 2.0 + if beside { -6.0 } else { 4.0 },
            if beside { "" } else { " style=\"text-anchor:start\"" },
            safe(&arrow.text)
        ));
    }
    let (wide, high) = (((right - left) * scale + edge * 2.0).ceil().max(320.0), ((low - top) * scale + head + edge).ceil().max(240.0));
    let page = format!(
        "<!doctype html><meta charset=\"utf-8\"><style>body{{margin:0;height:{high}px;overflow:hidden;background:#1c1a17;color:#ece7df;font:12px/1.4 system-ui,sans-serif}}\
         body>*{{position:absolute;margin:0;white-space:nowrap}}iframe{{border:0;background:#fff;transform:scale({scale});transform-origin:0 0}}\
         i{{font-style:normal;color:#b5ada1;overflow:hidden;text-overflow:ellipsis}}p{{white-space:pre-wrap;transform:scale({scale});transform-origin:0 0}}\
         svg{{left:0;top:0;stroke:#e9a25b;stroke-width:1.6}}text{{fill:#ece7df;stroke:none;text-anchor:middle;font-size:11px}}</style>\n{body}\
         <svg width=\"{wide}\" height=\"{high}\"><marker id=\"end\" viewBox=\"0 0 8 8\" refX=\"7\" refY=\"4\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto\"><path d=\"M0 0 8 4 0 8z\" fill=\"#e9a25b\" stroke=\"none\"/></marker>{lines}</svg>"
    );
    (page, wide as u32, high as u32)
}

// A fault with the line it has in the file of the board, and not in the page that was made of it.
fn in_the_file(words: &str, page: &str, file: &str) -> String {
    let Some((before, rest)) = words.split_once(page) else { return words.to_string() };
    let end = rest.find(|one: char| !one.is_ascii_digit()).unwrap_or(rest.len());
    match rest[..end].parse::<usize>() {
        Ok(line) if line > page::lines_before() => format!("{before}{file}, line {}{}", line - page::lines_before(), &rest[end..]),
        _ => format!("{before}{file}{}", &rest[end..]),
    }
}

// Several boards on one sheet, each with its name under it.
fn together(shots: &[(String, Vec<u8>)]) -> Result<(Vec<Picture>, String), String> {
    let mut read = Vec::new();
    for (name, bytes) in shots {
        read.push((name.trim().to_string(), viewimage::decode_rgba(bytes, name)?.0));
    }
    let sizes: Vec<(u32, u32)> = read.iter().map(|(_, one)| one.dimensions()).collect();
    let grid = sheet::grid(&sizes, sheet::Ask::default());
    let cells: Vec<sheet::Cell> = read.iter().map(|(name, one)| sheet::Cell { label: name.clone(), picture: sheet::fit(one, grid.wide, grid.high) }).collect();
    let (mut pictures, laid) = viewimage::sheets_of(&grid, &cells, "boards")?;
    for (picture, part) in pictures.iter_mut().zip(cells.chunks(grid.per_sheet())) {
        picture.parts = sheet::places(&grid, part).into_iter().zip(part).map(|(at, cell)| store::Part { name: cell.label.clone(), at }).collect();
    }
    Ok((pictures, laid))
}

// ---------------------------------------------------------------- the canvas of the user

// What changes when a page has to be drawn again: its own file, and those that all pages share.
fn stamp_of(design: &Design, board: &Board) -> String {
    let mark = |place: PathBuf| {
        let about = std::fs::metadata(place).ok()?;
        let when = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(format!("{when:x}.{:x}", about.len()))
    };
    let mut parts: Vec<String> = design.shared().into_iter().filter_map(|(name, _)| mark(design.dir.join(name))).collect();
    parts.extend(mark(design.dir.join(&board.file)));
    parts.extend(mark(design.dir.join(ASSETS)));
    parts.join("-")
}

/// Every design under this folder, as the page draws them. `writing` names the boards the model is writing at the moment, a list of
/// what stands before the page in their calls. They have their place on the canvas before there is a file of them. Without a folder
/// there are only those.
pub fn listed(root: Option<&Path>, writing: &str) -> Value {
    let mut found = root.map(all).unwrap_or_default();
    // The designs that have no folder yet, in which nothing is looked for.
    let mut unmade: Vec<String> = Vec::new();
    let mut drafts: Vec<(String, String)> = Vec::new();
    for one in serde_json::from_str::<Vec<Value>>(writing).unwrap_or_default().iter().take(MOST_BOARDS) {
        let Some(id) = text(one, &["id"]).and_then(|id| clean_id(id).ok()) else { continue };
        let slug = match (text(one, &["design"]), found.first()) {
            (Some(asked), _) => named(&found, asked).map(|design| design.slug),
            (None, first) => first.map(|design| design.slug.clone()),
        };
        let slug = slug.unwrap_or_else(|| {
            let name = text(one, &["design", "title"]).unwrap_or("Design");
            let slug = slug_of(name);
            found.insert(0, Design { dir: PathBuf::new(), slug: slug.clone(), canvas: Canvas { name: name.to_string(), ..Canvas::default() } });
            unmade.push(slug.clone());
            slug
        });
        let Some(design) = found.iter_mut().find(|one| one.slug == slug) else { continue };
        // A place that is not written out yet is none.
        let mut given = one.clone();
        if plane::asked(&given).is_err() {
            given["at"] = Value::Null;
        }
        if let Ok(board) = headed(design, &id, &given) {
            drafts.push((slug, board.id.clone()));
            design.hold(board);
        }
    }
    let designs: Vec<Value> = found
        .iter()
        .map(|design| {
            let canvas = &design.canvas;
            let laid = canvas.seen();
            let made = !unmade.contains(&design.slug);
            let there = |file: &str| made && held(&design.dir, file).is_some();
            let boards: Vec<Value> = canvas
                .boards
                .iter()
                .zip(&laid.spots)
                .map(|(one, at)| {
                    let mut made = json!(one);
                    made["at"] = json!({ "x": at.x, "y": at.y });
                    made["called"] = json!(called(&one.id, &one.title));
                    made["stamp"] = json!(if there(&one.file) { stamp_of(design, one) } else { String::new() });
                    made["draft"] = json!(drafts.iter().any(|(slug, id)| *slug == design.slug && *id == one.id));
                    made["before"] = json!(there(&before(&one.file)));
                    made["path"] = json!(format!("{ROOT}/{}/{}", design.slug, one.file));
                    made
                })
                .collect();
            let notes: Vec<Value> = canvas
                .notes
                .iter()
                .zip(&laid.spots[canvas.boards.len()..])
                .map(|(one, at)| {
                    let (size, line) = one.letters();
                    let above = matches!(plane::parse(&one.place), Some(plane::Place::Beside(plane::Side::Above, _)));
                    json!({ "id": one.id, "text": one.text, "size": one.size, "letters": size, "line": line, "above": above, "at": { "x": at.x, "y": at.y, "w": at.w, "h": at.h } })
                })
                .collect();
            json!({
                "slug": design.slug, "name": canvas.name, "touched": canvas.touched, "path": format!("{ROOT}/{}", design.slug), "boards": boards,
                "notes": notes, "arrows": canvas.arrows, "heads": laid.heads.iter().map(plane::Head::json).collect::<Vec<_>>()
            })
        })
        .collect();
    json!({ "ok": true, "designs": designs, "rules": page::RULES })
}

// The design of this folder name, which comes from a page and may be anything.
fn of_slug(root: &Path, slug: &str) -> Result<Design, String> {
    Design::load(root, slug).ok_or_else(|| String::from("That design is not there any more"))
}

/// The page of one board, `slug/id`, ready for the frame it is shown in.
pub fn page_of(root: &Path, asked: &str) -> Result<String, String> {
    let (slug, id) = asked.split_once('/').ok_or("No board was named")?;
    let design = of_slug(root, slug)?;
    let board = design.board(id).ok_or("That board is not there any more")?;
    Ok(page::live(&design.dir, &design.text_of(board), &about(&design, board)))
}

/// What the boards of a chat are saved with: its folder, and what its commands may reach.
pub struct Saver {
    pub workdir: PathBuf,
    pub jailed: bool,
    pub access: tools::Access,
}

impl Saver {
    /// A board as a file for the user: its name, its type and its bytes. `kind` is `png` for a picture, which a browser draws at
    /// the size of the board, and anything else for the page.
    pub fn file(&self, slug: &str, id: &str, kind: &str) -> Result<(String, &'static str, Vec<u8>), String> {
        let root = crate::workspace::inside(&self.workdir, ROOT)?;
        file_of(&root, slug, id, kind, self)
    }
}

fn file_of(root: &Path, slug: &str, id: &str, kind: &str, saver: &Saver) -> Result<(String, &'static str, Vec<u8>), String> {
    let design = of_slug(root, slug)?;
    let board = design.board(id).ok_or("That board is not there any more")?.clone();
    let name = format!("{} {}", board.id, board.title).chars().map(|one| if one.is_alphanumeric() || matches!(one, ' ' | '-' | '_' | '.') { one } else { '-' }).collect::<String>();
    let name = name.trim().to_string();
    let page = page::alone(&design.dir, &design.text_of(&board), &values_of(&board));
    if kind != "png" {
        return Ok((format!("{name}.html"), "text/html", page.into_bytes()));
    }
    let drawn = viewpage::draw(&saver.workdir, saver.jailed, saver.access, &util::Watch::new(LONGEST), |room| {
        let place = room.join("board.html");
        std::fs::write(&place, page::live(&design.dir, &design.text_of(&board), &about(&design, &board)))?;
        Ok(vec![json!({ "page": place.display().to_string(), "width": board.width, "height": board.height, "wait_ms": 700, "scroll_y": 0 })])
    })?;
    let made = drawn.into_iter().next().ok_or("The browser made no picture of the board")?;
    if let Some(error) = made.answer["error"].as_str() {
        return Err(format!("The picture could not be made: {error}"));
    }
    let bytes = made.shots.into_iter().next().ok_or("The browser made no picture of the board")?;
    Ok((format!("{name}.png"), "image/png", bytes))
}

/// A change the user made on the canvas: `design` and `op`, with what the change needs.
pub fn change(root: &Path, asked: &Value) -> Result<Value, String> {
    let word = |key: &str| asked.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let _alone = alone();
    let mut design = of_slug(root, &word("design"))?;
    let id = word("board");
    let missing = || String::from("That board is not there any more");
    match word("op").as_str() {
        "move" => {
            let at = |key: &str| asked.get(key).and_then(Value::as_f64).filter(|one| one.is_finite()).map(|one| one.clamp(-1.0e6, 1.0e6).round());
            let board = design.board_mut(&id).ok_or_else(missing)?;
            (board.x, board.y) = (at("x"), at("y"));
        }
        "tidy" => design.canvas.settle(),
        // One setting of one board or of several. Without a value it goes back to what the model wrote.
        "set" => {
            let name = word("name");
            let value = asked.get("value").and_then(Value::as_str).map(|one| one.chars().take(200).collect::<String>());
            for id in listed_in(asked, &["boards"]) {
                let Some(board) = design.board_mut(&id) else { continue };
                match &value {
                    Some(value) if board.tweaks.iter().any(|one| one.name == name && one.value != *value) => {
                        board.values.insert(name.clone(), value.clone());
                    }
                    _ => {
                        board.values.remove(&name);
                    }
                }
            }
        }
        "title" => {
            let title = word("title");
            if title.is_empty() {
                return Err(String::from("A board needs a name"));
            }
            design.board_mut(&id).ok_or_else(missing)?.title = title.chars().take(120).collect();
        }
        "name" => {
            let name = word("name");
            if name.is_empty() {
                return Err(String::from("A design needs a name"));
            }
            design.canvas.name = name.chars().take(120).collect();
        }
        // The board as it was before its last change, and back again.
        "swap" => {
            let file = design.board(&id).ok_or_else(missing)?.file.clone();
            let held = get(&design.dir, &before(&file)).ok_or("There is no version before this one")?;
            design.keep(&file);
            put(&design.dir, &file, &held)?;
        }
        "copy" => {
            let mut board = design.board(&id).ok_or_else(missing)?.clone();
            if design.canvas.boards.len() >= MOST_BOARDS {
                return Err(format!("A canvas holds {MOST_BOARDS} boards"));
            }
            let body = design.text_of(&board);
            let at = design.canvas.boards.iter().position(|one| one.id == board.id).unwrap_or_default();
            board.place = beside(&board);
            board.id = design.free_id(&board.id);
            board.file = format!("{}.html", board.id.to_lowercase());
            (board.x, board.y) = (None, None);
            put(&design.dir, &board.file, body.as_bytes())?;
            design.canvas.boards.insert(at + 1, board);
        }
        "remove" => take_off(&mut design, &id)?,
        "restore" => {
            let at = design.canvas.gone.iter().rposition(|one| one.id == id).ok_or_else(missing)?;
            let board = design.canvas.gone.remove(at);
            if design.board(&board.id).is_some() {
                return Err(format!("There is another board {} now", board.id));
            }
            let held = get(&design.dir, &before(&board.file)).ok_or_else(missing)?;
            put(&design.dir, &board.file, &held)?;
            design.canvas.add(board);
        }
        _ => return Err(String::from("That is nothing a canvas can do")),
    }
    design.store()?;
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests;

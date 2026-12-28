// The tool that shows images to the model.
//
// One image goes to the model as it is. Two or more are put together on one numbered sheet (see `sheet`), because a model that
// looks at twenty images one by one spends its context on them and cannot compare them. A call may name files, a whole folder,
// a pattern such as `shots/*.png`, and addresses of the web, and it may still ask for its images one by one, each at full size.
//
// An image may be in the working directory of the chat, or it may be addressed straight on the web.
// Both paths end in the same place: the bytes are read, the type of the image is extracted from
// the bytes and not out of the end of the name, and the image is written as a record in the
// directory of the attachments of the chat. The message of the run carries that record, and the
// text the model is sent carry the image itself after the short result of the run. That is how
// an image reaches a vision model here: as a part of the answer of the tool, and not as a run
// of base64 in the middle of a sentence.
//
// The block the user sees holds the result and nothing else. The bytes go to the model alone,
// so no block of the chat can ever hold a wall of base64.
//
// An image can only be shown to a model that can look at images: the vision switch of the model
// settings must be on, and a projector file must remain next to the model for the server to
// take. Without both there is nothing to hand an image to, so the tool records it plainly and
// reads no bytes at all.
//
// The type of the image is read from the markers at its front, for a name may say anything.
// Only the types the projector of llama.cpp can turn into pixels are let through: PNG, JPEG,
// GIF, BMP and WebP.
//
// A WebP is decoded by this program and sent as a PNG. The projector reads PNG, JPEG, GIF and
// BMP with stb_image, and decodes a WebP only when the server was built with video support and
// ffmpeg is in the path of the computer. Sending the WebP whole would therefore work on one
// computer and fail on the next, so the image is decoded here, where a reason can still be
// given, and re-encoded. A TIFF is refused, for nothing on either side reads it.

use serde_json::{json, Value};
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Duration;

use crate::attach;
use crate::cropimage;
use crate::editfile;
use crate::media::fonts::Fonts;
use crate::sheet;
use crate::store;
use crate::tools;
use crate::util;
use crate::viewpage;
use crate::viewvideo;

// The name the model uses to have images shown to it. The tool was named for one image, and is
// named for the two of them now that one call may carry more than one. A call that arrives
// under the name of one is still read, for a model that read the list of tools of the
// conversation above may write that name again.
pub const NAME: &str = "view_images";
pub const ONE_NAME: &str = "view_image";

// True when a call of this name is a look at images, under either of the two names the tool has
// had.
pub fn is_look(name: &str) -> bool {
    name == NAME || name == ONE_NAME
}

// The most bytes of one image. An image of more than this is a wall of pixels, and a projector
// of this size makes little of a wall.
const MAX_PICTURE_BYTES: usize = 12 * 1024 * 1024;

// The most bytes of one image that goes on a sheet. It is made smaller there, so it may weigh more than one that is sent whole.
const MAX_SHEET_BYTES: usize = 64 * 1024 * 1024;

// The most images one call shows one by one. Every image is paid for in the size of the context.
const MOST_PICTURES: usize = 8;

// The most images one call puts on sheets.
const MOST_TOGETHER: usize = 72;

// The endings of the files taken out of a folder. A file named by itself is known by its first bytes, whatever it is called.
const ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp"];

// The most pixels of one image. Past this the image holds more pixels than a projector uses,
// and all of them is paid for in the size of the context.
const MOST_PIXELS: u64 = 40_000_000;

// The text of the call, and the text the user is shown. The space the files may be in
// follows the state of the sandbox, as it does for the two tools of the files: the wall over
// the working directory of the chat is the sandbox, and only the sandbox.
pub fn definition(sandbox: bool) -> Value {
    let paths_said = if sandbox {
        "Image files, folders or patterns, relative to the working directory. The sandbox is on: only files in that directory can be opened."
    } else {
        "Image files, folders or patterns, anywhere on this computer: relative to the working directory, or by full path."
    };
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": format!("Look at one image, or at up to {MOST_TOGETHER} in one call. Two or more are put together on one numbered sheet, which costs far less context than separate looks and lets you compare them. So never look at several images one at a time: name them all in ONE call, or name their folder or a pattern such as `shots/*.png`. Then look again only at an image whose details you need, by itself or with `{}`. PNG, JPEG, GIF, BMP and WebP. For videos and moving images use `{}`. Needs a model with vision.", cropimage::NAME, viewvideo::NAME),
            "parameters": {
                "type": "object",
                "properties": {
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": paths_said
                    },
                    "urls": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Image URLs."
                    },
                    "columns": {
                        "type": "integer",
                        "description": "Images in a row of the sheet. By default, whatever makes them largest. The rows stay together on one sheet while the images are large enough."
                    },
                    "width": {
                        "type": "integer",
                        "description": "Width of each image on the sheet, in pixels. By default, as large as fits."
                    },
                    "labels": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Names to write on the sheet, in the order of the images; \"\" for an image without one. By default its number and file name. To compare things seen from several sides, give each thing a row or a column with `columns` and name only its first image."
                    },
                    "label_place": {
                        "type": "string",
                        "enum": sheet::PLACES,
                        "description": "Labels under the images (default), in the corner of each, or none."
                    },
                    "start": {
                        "type": "integer",
                        "description": "Begin at this number of the list, to go on where an earlier call stopped."
                    },
                    "separate": {
                        "type": "boolean",
                        "description": format!("Show each image by itself at full size instead, at most {MOST_PICTURES}. Costly: only when every detail of each matters.")
                    }
                },
                "required": []
            }
        }
    })
}

/// What the model is told of the tools that show it something: this one, the crop, the video and the page. The definitions say
/// what each of them takes; this says which one to take, how to lay a sheet out for a question, and that a look comes before the
/// word that something is done. `media` is whether the chat has the tools that make a picture as well.
pub fn system_prompt(media: bool) -> String {
    let (crop, video, page) = (cropimage::NAME, viewvideo::NAME, viewpage::NAME);
    let keep = if media {
        format!(
            "make it with {} and {}, as described under SHOWCASE",
            crate::media::PROJECT_NAME,
            crate::media::RENDER_NAME
        )
    } else {
        String::from("make it as a file with the tools you have (without success, say that the tools of Media management, in the tools menu of the chat, make such pictures)")
    };
    format!(
        "LOOKING AT IMAGES\n\n\
These tools show pictures to you. Take the one that fits:\n\
- Several images, or a folder of them: ONE call of {NAME}. They come back together on one numbered sheet, up to {MOST_TOGETHER} in a call.\n\
- A detail of one image, such as small writing: {crop}, with every part you need in one call.\n\
- A video or a moving image: {video}. First the whole length, then closer with `from` and `to`.\n\
- An HTML or SVG file: {page}.\n\
Never write a script or run a command to join, shrink or cut images or to take out frames only to look at them.\n\n\
Go from the whole to the detail: first the sheet, then only the image or the part you still have a question about. A sheet shows images smaller than they are. Never read small writing or judge a fine detail from it: open that image alone, or crop it. For a place you saw on a sheet, crop with `unit` set to `fraction`.\n\n\
Lay the sheet out for your question:\n\
- Things seen from several sides, or versions to compare: one row for each. Name the images row by row, set `columns` to the number of views, and label only the first image of each row, with the name the thing has: {{\"paths\":[\"oak-front.png\",\"oak-side.png\",\"pine-front.png\",\"pine-side.png\"],\"columns\":2,\"labels\":[\"Oak\",\"\",\"Pine\",\"\"]}}\n\
- Before and after: in pairs, with `columns` 2.\n\
- Many images to look through: name only the folder or the pattern. The result lists the file behind each number.\n\n\
When you made or changed images, a video or a page, look at the result before you say that it is done. Make all of them first, then look at them in one call.\n\n\
In your answer name the files, not only their numbers on a sheet. A sheet is for looking and is not saved as a file. When the user wants a picture to keep or to show, such as a showcase with a title over each row, {keep}, and look at it before you hand it over."
    )
}

// The parts of a call that is finished: the names of the files, and the addresses of the
// images. A model writes a name other than the one that was requested more often than one would
// think, so the other names a local model reaches for are read as well, and a part that holds
// one image is read as a list of one.
pub fn parts_of(raw: &str) -> (Vec<String>, Vec<String>) {
    let Some(call) = object(raw) else {
        let text = raw.trim_start();
        return (
            some(tools::partial_text(text, "path")),
            some(tools::partial_text(text, "url")),
        );
    };
    (names_of(&call, &PATH_KEYS), names_of(&call, &URL_KEYS))
}

// The keys a model uses for the files of a call, and the keys it uses for the addresses of the
// web.
const PATH_KEYS: [&str; 8] =
    ["path", "paths", "file", "files", "file_path", "filepath", "filename", "name"];
const URL_KEYS: [&str; 7] = ["url", "urls", "uri", "uris", "href", "link", "image_url"];

// One piece of text, in a list of them, when it has text in it.
fn some(text: String) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    vec![text.trim().to_string()]
}

// The names under the keys of a call. A key holds one image or a list of them, a name of
// nothing is passed over, and a name written twice is checked once.
fn names_of(call: &Value, keys: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for key in keys {
        match call.get(*key) {
            Some(Value::String(one)) => hold_name(&mut found, one),
            Some(Value::Array(list)) => {
                for one in list {
                    if let Some(text) = one.as_str() {
                        hold_name(&mut found, text);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

// Every image the call named, one to a line, for the block the user is shown: the files and then the addresses, in the order the
// call gave them. While the call is still being written only the first name has come, and that one is given. Nothing when none has.
pub fn all_words(raw: &str) -> String {
    let (paths, urls) = parts_of(raw);
    let all: Vec<String> = paths.into_iter().chain(urls).collect();
    if all.is_empty() {
        return partial_words(raw);
    }
    all.join("\n")
}

// One name more, when it has text in it and has not been held already.
fn hold_name(found: &mut Vec<String>, text: &str) {
    let one = text.trim();
    if one.is_empty() || found.iter().any(|held| held == one) {
        return;
    }
    found.push(one.to_string());
}

// The one item the call named, as far as it has come. The user watches this while the call is
// written. A name of a file is worth showing whole, for the address may not have come yet, and
// a list is watched from its first name.
pub fn partial_words(raw: &str) -> String {
    let text = raw.trim_start();
    for key in ["path", "paths", "file", "files"] {
        let name = tools::partial_text(text, key);
        if !name.is_empty() {
            return name;
        }
    }
    for key in ["url", "urls"] {
        let name = tools::partial_text(text, key);
        if !name.is_empty() {
            return name;
        }
    }
    first_of_a_list(text, &["paths", "path", "urls", "url"])
}

// The first name inside a list that is still being written. The marker of the list came, and
// the text of the first name of it are what the user should see.
fn first_of_a_list(text: &str, keys: &[&str]) -> String {
    for key in keys {
        let Some(at) = text.find(&format!("\"{}\"", key)) else { continue };
        let rest = &text[at + key.len() + 2..];
        let Some(open) = rest.find('[') else { continue };
        let after = &rest[open + 1..];
        let Some(quote) = after.find('"') else { continue };
        let tail = &after[quote + 1..];
        let mut name = String::new();
        for one in tail.chars() {
            if one == '"' || one == '\\' {
                break;
            }
            name.push(one);
        }
        if !name.is_empty() {
            return name;
        }
    }
    String::new()
}

// An image that was read, in the form the directory of the attachments wants: the whole file
// name, the type of the file, and the bytes as a data URL.
pub struct Picture {
    pub name: String,
    pub mime: String,
    pub data: String,
    // The images on it, when it is a sheet of several.
    pub parts: Vec<store::Part>,
}

// What one call came to: the result the model is given, and the images that go with it, when
// there are any to give. More than one image goes in the order the call named them, and an
// image the call named but the program could not read is not among them.
pub struct Opening {
    pub report: tools::Report,
    pub pictures: Vec<Picture>,
}

/// How many images a call is about, as far as its words tell: a folder and a pattern stand for more than one.
pub fn count_of(raw: &str) -> usize {
    let (paths, urls) = parts_of(raw);
    let of_path = |name: &String| {
        let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
        if last.contains(['*', '?']) || !last.contains('.') { 2 } else { 1 }
    };
    paths.iter().map(of_path).sum::<usize>() + urls.len()
}

// How the result begins when one image was opened by itself.
const ONE_OPENED: &str = "Opened an image: ";

/// True when this is the result of a look at one image by itself.
pub fn opened_one(output: &str) -> bool {
    output.starts_with(ONE_OPENED)
}

/// What a model that looks at one image after another is told beside the result.
pub fn one_by_one_note() -> String {
    format!("(You are looking at images one at a time. If there are more to look at, name them all in one call of {NAME}: they come back together on one sheet, which takes far less of the context.)")
}

// One image a call wants to see: a file or an address, and its number in the list of the call.
struct Wanted {
    what: String,
    address: bool,
    number: usize,
}

// An image that is ready to be put on a sheet: what the call can name it by, its size, and its bytes when they came from the
// web. A file is read again when it is drawn, so that a folder of large photos is never in memory all at once.
struct Ready<'a> {
    wanted: &'a Wanted,
    label: String,
    bytes: Option<Vec<u8>>,
    size: (u32, u32),
    moves: bool,
}

const STOPPED: &str = "The look at the images was stopped before it was finished.";

// Look at images. `vision_on` is the answer of the engine about the model in use: whether an
// image can be shown to it at all. `in_room` is the sandbox boundary of the chat: while the
// sandbox remains, a name of a file is taken inside the working directory of the chat and nowhere else,
// and with the sandbox off it reaches the computer as a command of the terminal tool does.
// `watch` is the clock of the call, which the user may stop.
pub fn open(workdir: &Path, raw: &str, vision_on: bool, in_room: bool, watch: &util::Watch) -> Opening {
    let (paths, urls) = parts_of(raw);
    if paths.is_empty() && urls.is_empty() {
        return refused(
            "The call needs the name of one or more files in the chat, or the address of one or more images on the web",
        );
    }
    // With nothing to hand an image to there is no work to do, so no byte is read. The text
    // reports what is in the way, for the model is to know whether to ask again of another
    // model or to say what the image was for.
    if !vision_on {
        return refused(
            "the images cannot be shown, because this model has no vision: turn the vision setting of the model on and put a projector file next to the model, or describe in text what you need from the images",
        );
    }
    let call = object(raw).unwrap_or(Value::Null);
    let mut not_shown: Vec<String> = Vec::new();
    let mut names: Vec<(String, bool)> = Vec::new();
    for path in &paths {
        match spread_out(workdir, path, in_room) {
            Ok(found) => {
                for one in found {
                    if !names.iter().any(|(was, _)| *was == one) {
                        names.push((one, false));
                    }
                }
            }
            Err(problem) => not_shown.push(problem),
        }
    }
    names.extend(urls.into_iter().map(|one| (one, true)));
    let whole = names.len();
    if whole == 0 {
        return refused(&not_shown.join(" "));
    }
    let start = whole_number(&call, &["start"]).unwrap_or(1) as usize;
    let wanted: Vec<Wanted> = names
        .into_iter()
        .enumerate()
        .map(|(place, (what, address))| Wanted { what, address, number: place + 1 })
        .skip(start - 1)
        .collect();
    if wanted.is_empty() {
        return refused(&format!("`start` is {start}, but the call names only {whole} images."));
    }
    let separate = ["separate", "separately"].iter().any(|key| match call.get(*key) {
        Some(Value::Bool(on)) => *on,
        Some(Value::String(text)) => text.trim().eq_ignore_ascii_case("true"),
        _ => false,
    });
    if separate || (whole == 1 && not_shown.is_empty()) {
        return one_by_one(workdir, &wanted, not_shown, in_room, watch);
    }
    let labels = call.get("labels").and_then(Value::as_array).filter(|list| !list.is_empty()).map(|list| {
        list.iter().map(|one| one.as_str().map(str::trim).unwrap_or_default().to_string()).collect::<Vec<String>>()
    });
    together(workdir, &wanted, layout_of(&call), labels.as_deref(), not_shown, in_room, watch)
}

/// What a call asks of the layout of its sheet.
pub(crate) fn layout_of(call: &Value) -> sheet::Ask {
    sheet::Ask {
        columns: whole_number(call, &["columns", "cols"]),
        width: whole_number(call, &["width", "cell_width"]),
        place: call.get("label_place").and_then(Value::as_str).and_then(sheet::Place::of).unwrap_or_default(),
    }
}

// A whole number from 1 up that a model wrote under one of several names, as a number or as the text of one.
pub(crate) fn whole_number(call: &Value, keys: &[&str]) -> Option<u32> {
    keys.iter()
        .find_map(|key| match call.get(*key) {
            Some(Value::Number(one)) => one.as_f64(),
            Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
            _ => None,
        })
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.round().clamp(1.0, 1.0e6) as u32)
}

// The images a path of the call stands for: the file itself, every image of a folder, or those whose names a pattern fits, in
// the order a person would count them in. The folders inside a folder are named when it holds no image, so the next call can
// name one of them.
fn spread_out(workdir: &Path, name: &str, in_room: bool) -> Result<Vec<String>, String> {
    let place = editfile::place_kept(workdir, name, in_room)?;
    let (folder, pattern) = if place.is_dir() {
        (name.trim_end_matches(std::path::is_separator), None)
    } else if name.contains(['*', '?']) && !place.exists() {
        match name.rfind(std::path::is_separator) {
            Some(at) => (&name[..at], Some(&name[at + 1..])),
            None => (".", Some(name)),
        }
    } else {
        return Ok(vec![name.to_string()]);
    };
    if folder.contains(['*', '?']) {
        return Err(format!("'{}': only the last part of a path may hold a pattern.", short(name)));
    }
    let place = editfile::place_kept(workdir, if folder.is_empty() { "/" } else { folder }, in_room)?;
    let list = std::fs::read_dir(&place).map_err(|_| format!("'{}': there is no folder '{}'.", short(name), short(folder)))?;
    let mut found: Vec<String> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for one in list.flatten() {
        let file = one.file_name().to_string_lossy().to_string();
        if file.starts_with('.') {
            continue;
        }
        if one.path().is_dir() {
            folders.push(file);
            continue;
        }
        let ending = Path::new(&file).extension().map(|one| one.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if ENDINGS.contains(&ending.as_str()) && pattern.is_none_or(|one| fits_pattern(one, &file)) {
            found.push(file);
        }
    }
    if found.is_empty() {
        folders.sort_by_cached_key(|one| counted(one));
        let inside = if folders.is_empty() {
            String::new()
        } else {
            format!(" The folders in it: {}.", first_words(&folders.join(", "), 400))
        };
        return Err(format!("'{}' holds no image (PNG, JPEG, GIF, BMP or WebP).{inside}", short(name)));
    }
    found.sort_by_cached_key(|one| counted(one));
    let front = if folder == "." { String::new() } else { format!("{folder}/") };
    Ok(found.into_iter().map(|one| format!("{front}{one}")).collect())
}

// Whether a name fits a pattern: `*` is any run of characters and `?` any one, and capitals do not count.
fn fits_pattern(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            // The last star takes one character more, and the rest is tried again.
            star = Some((at, from + 1));
            p = at + 1;
            n = from + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|one| *one == '*')
}

// A name as it is sorted: its runs of digits count as numbers, so `frame2` stands before `frame10`.
fn counted(name: &str) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut letters = String::new();
    let mut digits = String::new();
    for one in name.to_lowercase().chars() {
        if one.is_ascii_digit() {
            digits.push(one);
            continue;
        }
        if !digits.is_empty() {
            out.push((std::mem::take(&mut letters), std::mem::take(&mut digits).parse().unwrap_or(u64::MAX)));
        }
        letters.push(one);
    }
    out.push((letters, digits.parse().unwrap_or(0)));
    out
}

// Put images together on sheets. They are measured first, which settles the layout, and then read and drawn into their cells.
// `labels` are the names the call chose, by the numbers of the images: an image without one is not labelled.
fn together(workdir: &Path, wanted: &[Wanted], ask: sheet::Ask, labels: Option<&[String]>, mut not_shown: Vec<String>, in_room: bool, watch: &util::Watch) -> Opening {
    let taken = &wanted[..wanted.len().min(MOST_TOGETHER)];
    let measured = sheet::on_each(taken, |_, one| {
        if watch.expired() { Err(String::new()) } else { measure(workdir, one, in_room) }
    });
    let mut ready: Vec<Ready> = Vec::new();
    for one in measured {
        match one {
            Ok(made) => ready.push(made),
            Err(problem) => not_shown.push(problem),
        }
    }
    if watch.expired() {
        return refused(STOPPED);
    }
    if ready.is_empty() {
        return refused(&not_shown.join(" "));
    }
    let sizes: Vec<(u32, u32)> = ready.iter().map(|one| one.size).collect();
    let grid = sheet::grid(&sizes, ask);
    let most = grid.per_sheet() * sheet::MOST_SHEETS;
    // The number of the last image this call got to: the next call goes on after it.
    let last = if ready.len() > most { ready[most - 1].wanted.number } else { taken.last().map_or(0, |one| one.number) };
    ready.truncate(most);
    let drawn = sheet::on_each(&ready, |_, one| {
        if watch.expired() {
            return Err(String::new());
        }
        let again;
        let bytes = match &one.bytes {
            Some(held) => held,
            None => {
                again = from_room(workdir, &one.wanted.what, in_room, MAX_SHEET_BYTES)?.1;
                &again
            }
        };
        let (pixels, _) = decode_rgba(bytes, &one.wanted.what)?;
        let label = match labels {
            Some(names) => names.get(one.wanted.number - 1).cloned().unwrap_or_default(),
            None => {
                let stem = Path::new(&one.label).file_stem().map(|made| made.to_string_lossy().to_string()).unwrap_or_default();
                format!("{} {stem}", one.wanted.number)
            }
        };
        Ok(sheet::Cell { label, picture: sheet::fit(&pixels, grid.wide, grid.high) })
    });
    if watch.expired() {
        return refused(STOPPED);
    }
    let mut cells: Vec<sheet::Cell> = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut smaller = false;
    let mut moving = false;
    for (one, made) in ready.iter().zip(drawn) {
        match made {
            Ok(cell) => {
                smaller |= cell.picture.width() < one.size.0;
                moving |= one.moves;
                lines.push(format!(
                    "{}. {} ({} by {}{})",
                    one.wanted.number,
                    one.wanted.what,
                    one.size.0,
                    one.size.1,
                    if one.moves { ", first frame of a moving image" } else { "" }
                ));
                cells.push(cell);
                named.push(&one.wanted.what);
            }
            Err(problem) => not_shown.push(problem),
        }
    }
    if cells.is_empty() {
        return refused(&not_shown.join(" "));
    }
    let count = cells.len();
    let (mut pictures, laid) = match sheets_of(&grid, &cells, "sheet") {
        Ok(made) => made,
        Err(problem) => return refused(&problem),
    };
    for (picture, (part, names)) in pictures.iter_mut().zip(cells.chunks(grid.per_sheet()).zip(named.chunks(grid.per_sheet()))) {
        let one = |(at, name): ([u32; 4], &&str)| store::Part { name: name.to_string(), at };
        picture.parts = sheet::places(&grid, part).into_iter().zip(names).map(one).collect();
    }
    let mut output = format!(
        "Put {} on {laid}:\n{}",
        if count == 1 { String::from("1 image") } else { format!("{count} images together") },
        lines.join("\n")
    );
    if smaller {
        output.push_str(&format!(
            "\nThey are shown smaller than they are. For the details of one, call {NAME} for that one alone, or {} for a part of it.",
            cropimage::NAME
        ));
    }
    if moving {
        output.push_str(&format!("\n{} shows the other frames of a moving image.", viewvideo::NAME));
    }
    if !not_shown.is_empty() {
        output.push_str(&format!("\nNot shown: {}", not_shown.join(" ")));
    }
    let left = wanted.last().map_or(0, |one| one.number).saturating_sub(last);
    if left > 0 {
        output.push_str(&format!("\nLeft out: {left} more. To go on, make the same call with `start` {}.", last + 1));
    }
    Opening { report: tools::Report { ok: true, output }, pictures }
}

/// Draw the cells on as many sheets as they need, and say in words how they are laid out.
pub(crate) fn sheets_of(grid: &sheet::Grid, cells: &[sheet::Cell], name: &str) -> Result<(Vec<Picture>, String), String> {
    let fonts = Fonts::new();
    let mut pictures: Vec<Picture> = Vec::new();
    let mut sides: Vec<String> = Vec::new();
    let one_sheet = cells.len() <= grid.per_sheet();
    for (place, part) in cells.chunks(grid.per_sheet()).enumerate() {
        let made = sheet::draw(grid, part, &fonts);
        let file = sheet::written(&made)?;
        let number = if one_sheet { String::new() } else { format!("-{}", place + 1) };
        pictures.push(Picture {
            name: format!("{name}{number}.{}", file.ending),
            mime: String::from(file.mime),
            data: format!("data:{};base64,{}", file.mime, util::b64(&file.bytes)),
            parts: Vec::new(),
        });
        sides.push(format!("{} by {}", made.width(), made.height()));
    }
    let laid = format!(
        "{} ({} pixels), {} in a row, counted from left to right and from top to bottom",
        if one_sheet { String::from("one sheet") } else { format!("{} sheets of up to {} each", sides.len(), grid.per_sheet()) },
        sides.join(", "),
        grid.columns.min(cells.len() as u32)
    );
    Ok((pictures, laid))
}

// What the layout of a sheet has to know of an image. The type is read from the first bytes, and the size from the header.
fn measure<'a>(workdir: &Path, wanted: &'a Wanted, in_room: bool) -> Result<Ready<'a>, String> {
    let (label, bytes) =
        if wanted.address { from_address(&wanted.what)? } else { from_room(workdir, &wanted.what, in_room, MAX_SHEET_BYTES)? };
    let kind = kind_of(&bytes).ok_or_else(|| no_picture(&wanted.what))?;
    let size = if kind.mime == WEBP.mime {
        image_webp::WebPDecoder::new(Cursor::new(&bytes)).ok().map(|one| one.dimensions())
    } else {
        pixels(kind, &bytes).and_then(|(wide, high)| Some((u32::try_from(wide).ok()?, u32::try_from(high).ok()?)))
    };
    let size = match size {
        Some((wide, high)) if u64::from(wide) * u64::from(high) > MOST_PIXELS => {
            return Err(too_many_pixels(&wanted.what, u64::from(wide), u64::from(high)));
        }
        Some((wide, high)) if wide > 0 && high > 0 => (wide, high),
        // A header that does not say its size plainly: the decoder finds it, or says what is wrong.
        _ => decode_rgba(&bytes, &wanted.what).map(|(made, _)| made.dimensions())?,
    };
    let moves = viewvideo::moves(&bytes);
    Ok(Ready { wanted, label, size, moves, bytes: wanted.address.then_some(bytes) })
}

// Why a file is not shown: it is a video, which has a tool of its own, or no image at all.
fn no_picture(name: &str) -> String {
    if attach::is_video("", name) {
        return format!("'{}' is a video: look at it with {}.", short(name), viewvideo::NAME);
    }
    format!(
        "'{}' is not an image this program can send. The projector reads PNG, JPEG, GIF, BMP and WebP. The type is read from the first bytes of the file, not from the end of its name.",
        short(name)
    )
}

fn too_many_pixels(name: &str, wide: u64, high: u64) -> String {
    format!(
        "'{}' is {} by {} pixels, which is more than this program sends ({} pixels at the most). The image would fill the context window and the projector would use little of it.",
        short(name),
        util::count(wide),
        util::count(high),
        util::count(MOST_PIXELS)
    )
}

// Show images one by one, each as it is.
fn one_by_one(workdir: &Path, wanted: &[Wanted], mut not_shown: Vec<String>, in_room: bool, watch: &util::Watch) -> Opening {
    let mut pictures: Vec<Picture> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    let mut moving: Vec<String> = Vec::new();
    for one in wanted.iter().take(MOST_PICTURES) {
        if watch.expired() {
            return refused(STOPPED);
        }
        match whole_picture(workdir, one, in_room) {
            Ok((picture, measure, moves)) => {
                said.push(format!("{}: {} ({})", picture.name, measure, one.number));
                if moves {
                    moving.push(picture.name.clone());
                }
                pictures.push(picture);
            }
            Err(problem) => not_shown.push(problem),
        }
    }
    if pictures.is_empty() {
        return refused(&not_shown.join(" "));
    }
    let left_out = wanted.len().saturating_sub(MOST_PICTURES);
    let mut output = String::new();
    if pictures.len() == 1 && not_shown.is_empty() && left_out == 0 {
        output.push_str(&format!("{ONE_OPENED}{}.", said[0]));
    } else {
        output.push_str(&format!(
            "Opened {} images, in this order:",
            pictures.len()
        ));
        for (place, one) in said.iter().enumerate() {
            output.push_str(&format!("\n{}. {}", place + 1, one));
        }
        if !not_shown.is_empty() {
            output.push_str(&format!("\nNot shown: {}", not_shown.join(" ")));
        }
        if left_out > 0 {
            output.push_str(&format!(
                "\nLeft out of the call: {} of them, because one call shows at most {} images one by one. Without `separate` they go together on one sheet.",
                left_out, MOST_PICTURES
            ));
        }
    }
    if !moving.is_empty() {
        output.push_str(&format!("\nOnly the first frame of a moving image is shown ({}): {} shows the others.", moving.join(", "), viewvideo::NAME));
    }
    Opening {
        report: tools::Report { ok: true, output },
        pictures,
    }
}

// One image as it is sent by itself, with the words for its type, size and weight, and whether it moves.
fn whole_picture(workdir: &Path, wanted: &Wanted, in_room: bool) -> Result<(Picture, String, bool), String> {
    let (name, bytes) = source_of(workdir, &wanted.what, wanted.address, in_room)?;
    let kind = kind_of(&bytes).ok_or_else(|| no_picture(&name))?;
    // A WebP is decoded here and sent as a PNG, so that the answer does not depend on
    // whether the server was built with ffmpeg.
    let decoded = if kind.mime == WEBP.mime {
        Some(webp_to_png(&bytes).map_err(|problem| format!("'{}' is a WebP and {}.", short(&name), problem))?)
    } else {
        None
    };
    let mime: &str = if decoded.is_some() { PNG.mime } else { kind.mime };
    let out: &[u8] = decoded.as_ref().map(|one| one.bytes.as_slice()).unwrap_or(&bytes);
    let size = match decoded.as_ref() {
        Some(one) => Some((one.wide, one.high)),
        None => pixels(kind, &bytes),
    };
    if let Some((wide, high)) = size {
        if wide.saturating_mul(high) > MOST_PIXELS {
            return Err(too_many_pixels(&name, wide, high));
        }
    }
    let measure = match size {
        Some((wide, high)) => format!(
            "{}, {} by {} pixels, {}",
            called(kind, decoded.is_some()),
            util::count(wide),
            util::count(high),
            weight(out.len())
        ),
        None => format!("{}, {}", called(kind, decoded.is_some()), weight(out.len())),
    };
    let data = format!("data:{};base64,{}", mime, util::b64(out));
    Ok((Picture { mime: String::from(mime), data, name, parts: Vec::new() }, measure, viewvideo::moves(&bytes)))
}

// The bytes of one image the call named, by its file or its address, under the same rules as the tool that shows images: the
// working directory of the chat while the sandbox is on, the size ceiling, the records of the attachments kept out.
pub(crate) fn source_of(workdir: &Path, what: &str, address: bool, in_room: bool) -> Result<(String, Vec<u8>), String> {
    if address { from_address(what) } else { from_room(workdir, what, in_room, MAX_PICTURE_BYTES) }
}

// The pixels of an image, top row first, as the model is shown it: left to right and top to bottom from the top-left corner,
// which is the order every coordinate a model reads off a picture is in. The type is read from the first bytes. A WebP is
// decoded here, an animated GIF gives its first frame, and the turn a camera wrote into the file (EXIF) is not applied, for the
// model is shown the pixels as they stand and reads its coordinates off those. The size is checked before anything is decoded.
pub(crate) fn decode_rgba(bytes: &[u8], name: &str) -> Result<(image::RgbaImage, &'static str), String> {
    let Some(kind) = kind_of(bytes) else {
        return Err(format!(
            "'{}' is not an image this program can read. It reads PNG, JPEG, GIF, BMP and WebP. The type is read from the first bytes of the file, not from the end of its name.",
            short(name)
        ));
    };
    if let Some((wide, high)) = pixels(kind, bytes) {
        if wide.saturating_mul(high) > MOST_PIXELS {
            return Err(format!(
                "'{}' is {} by {} pixels, which is more than this program works on ({} pixels at the most).",
                short(name),
                util::count(wide),
                util::count(high),
                util::count(MOST_PIXELS)
            ));
        }
    }
    if kind.mime == WEBP.mime {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))
            .map_err(|one| format!("'{}' could not be read as a WebP ({one})", short(name)))?;
        let (wide, high) = decoder.dimensions();
        if u64::from(wide) * u64::from(high) > MOST_PIXELS {
            return Err(format!("'{}' is larger than this program works on", short(name)));
        }
        let room = decoder
            .output_buffer_size()
            .ok_or_else(|| String::from("the image is too large for this program to hold in memory"))?;
        let mut raw = vec![0u8; room];
        decoder
            .read_image(&mut raw)
            .map_err(|one| format!("the pixels of '{}' could not be decoded ({one})", short(name)))?;
        let rgba = if decoder.has_alpha() {
            image::RgbaImage::from_raw(wide, high, raw)
        } else {
            let mut full = Vec::with_capacity(raw.len() / 3 * 4);
            for pixel in raw.chunks_exact(3) {
                full.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
            image::RgbaImage::from_raw(wide, high, full)
        };
        return rgba
            .map(|made| (made, kind.name))
            .ok_or_else(|| format!("the pixels of '{}' did not fit its size", short(name)));
    }
    let format = match kind.mime {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" => image::ImageFormat::Jpeg,
        "image/gif" => image::ImageFormat::Gif,
        _ => image::ImageFormat::Bmp,
    };
    image::load_from_memory_with_format(bytes, format)
        .map(|made| (made.to_rgba8(), kind.name))
        .map_err(|one| format!("'{}' could not be decoded ({one})", short(name)))
}

// An image of the chat. The work-directory rule of the file tools applies to this path: while the
// sandbox remains, the name is joined onto the working directory of the chat and a path that goes up
// out of it is refused, and with the sandbox off the name reaches the computer as a command of
// the terminal tool does. The records of the attachments are kept out either way. `most` is the
// ceiling of its bytes.
fn from_room(workdir: &Path, name: &str, in_room: bool, most: usize) -> Result<(String, Vec<u8>), String> {
    let place = editfile::place_kept(workdir, name, in_room)?;
    let label = place
        .file_name()
        .map(|one| one.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    // The size is requested before the bytes are taken in, so a file of a thousand megabytes is
    // refused and not carried about.
    if let Ok(made) = std::fs::metadata(&place) {
        over_the_ceiling(name, made.len() as usize, most)?;
    }
    let bytes = match std::fs::read(&place) {
        Ok(made) => made,
        Err(_) => {
            return Err(format!(
                "'{}' does not exist. Give the name of an image in the working directory of the chat, or the address of one on the web.",
                short(&label)
            ));
        }
    };
    over_the_ceiling(&label, bytes.len(), most)?;
    Ok((label, bytes))
}

// An image of the web. It is fetched here, in the program, and not by a command: the sandbox of
// a command has no network.
fn from_address(address: &str) -> Result<(String, Vec<u8>), String> {
    if !address.starts_with("http://") && !address.starts_with("https://") {
        return Err(format!(
            "\"{}\" is no address to read. An address starts with http:// or https://",
            short(address)
        ));
    }
    let bytes = fetch(address)?;
    over_the_ceiling(address, bytes.len(), MAX_PICTURE_BYTES)?;
    Ok((name_of_address(address), bytes))
}

// The bytes of one address, stopped at the ceiling of an image plus a byte, so a page that is
// no image and goes on for ever is not carried about.
fn fetch(address: &str) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(20))
        .redirects(5)
        .build();
    let made = agent
        .get(address)
        .set("user-agent", AGENT)
        .set("accept", "image/png, image/jpeg, image/gif, image/bmp")
        .call();
    let response = match made {
        Ok(response) => response,
        Err(problem) => return Err(format!("the image at {} could not be read: {}", address, first_words(&problem.to_string(), 200))),
    };
    let mut bytes: Vec<u8> = Vec::new();
    let mut stream = response.into_reader();
    let _ = stream
        .by_ref()
        .take((MAX_PICTURE_BYTES + 1) as u64)
        .read_to_end(&mut bytes);
    Ok(bytes)
}

// The text the browser of the computer reports. An address of the web is asked as a browser
// would ask it, or a house of images answers with a test instead.
pub(crate) const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";

// Say when an image is past the ceiling of bytes.
fn over_the_ceiling(name: &str, bytes: usize, most: usize) -> Result<(), String> {
    if bytes <= most {
        return Ok(());
    }
    Err(format!(
        "'{}' is larger than the {} limit for one image. Use a smaller image.",
        short(name),
        weight(most)
    ))
}

// The name of the image an address means: the last part of the path in front of the marker of a
// query, turned back into the characters it was written with. An address of nothing to name is
// named for what it is.
fn name_of_address(address: &str) -> String {
    let road = address.split(['?', '#']).next().unwrap_or(address);
    let last = road.rsplit('/').next().unwrap_or("").trim();
    if last.is_empty() {
        return String::from("an image from the web");
    }
    let cut = urlencoding::decode(last).unwrap_or(std::borrow::Cow::Borrowed(last));
    let name = first_words(cut.trim(), 200);
    if name.is_empty() {
        String::from("an image from the web")
    } else {
        name
    }
}

// How the result names an image. A WebP is sent as a PNG, and the user is informed both: what
// was on the disk, and what went to the model.
fn called(kind: &Kind, converted: bool) -> String {
    if converted {
        return format!("{}, sent as PNG", kind.name);
    }
    String::from(kind.name)
}

// One type of image, with the text the result calls it and the marker the data URL of it
// carries.
struct Kind {
    name: &'static str,
    mime: &'static str,
}

const PNG: Kind = Kind { name: "PNG", mime: "image/png" };
const JPEG: Kind = Kind { name: "JPEG", mime: "image/jpeg" };
const GIF: Kind = Kind { name: "GIF", mime: "image/gif" };
const BMP: Kind = Kind { name: "BMP", mime: "image/bmp" };
// A WebP is recognised so that it can be turned into a PNG. The mime of it is never sent to the
// model: the projector reads it only when the server was built with video support and ffmpeg is
// in the path.
const WEBP: Kind = Kind { name: "WebP", mime: "image/webp" };

/// What the type of an image is called, from its first bytes. Nothing for a file that is no image this program reads.
pub(crate) fn kind_name(bytes: &[u8]) -> Option<&'static str> {
    kind_of(bytes).map(|kind| kind.name)
}

// The type of an image, from the markers at its front. Nothing returns for a file that is none
// of the types the projector can be given.
fn kind_of(bytes: &[u8]) -> Option<&'static Kind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(&PNG);
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return Some(&JPEG);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(&GIF);
    }
    if bytes.starts_with(b"BM") {
        return Some(&BMP);
    }
    // A WebP is a RIFF page that names itself WEBP twelve bytes in.
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(&WEBP);
    }
    None
}

// A WebP prepared for the model: the PNG bytes, and the measure of the image as its own decoder
// read them.
struct Decoded {
    bytes: Vec<u8>,
    wide: u64,
    high: u64,
}

// Turn a WebP into a PNG. The projector of llama.cpp reads PNG, JPEG, GIF and BMP with
// stb_image, and reaches a WebP only through ffmpeg, which is in the path on some machines and
// not on others. Decoding here keeps one answer for every computer. An animated WebP gives its
// first frame, which is the image a model can be asked about.
fn webp_to_png(bytes: &[u8]) -> Result<Decoded, String> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))
        .map_err(|one| format!("the file could not be read as a WebP ({one})"))?;
    let (wide, high) = decoder.dimensions();
    let room = decoder.output_buffer_size().ok_or_else(|| {
        String::from("the image is too large for this program to hold in memory")
    })?;
    let mut pixels = vec![0u8; room];
    decoder
        .read_image(&mut pixels)
        .map_err(|one| format!("its pixels could not be decoded ({one})"))?;
    let colour = if decoder.has_alpha() {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    };
    let mut out: Vec<u8> = Vec::new();
    {
        let mut writer = png::Encoder::new(&mut out, wide, high);
        writer.set_color(colour);
        // The image is written for a projector to read once, not kept for long, so the fastest
        // compression is the one that costs the least time.
        writer.set_compression(png::Compression::Fast);
        let mut page = writer
            .write_header()
            .map_err(|one| format!("a PNG of it could not be begun ({one})"))?;
        page.write_image_data(&pixels)
            .map_err(|one| format!("a PNG of it could not be written ({one})"))?;
    }
    Ok(Decoded {
        bytes: out,
        wide: u64::from(wide),
        high: u64::from(high),
    })
}

// How wide and how high an image is, for the ceiling of pixels. A type whose height and width
// are not to be read from the start of it gives nothing, and the ceiling of bytes is above it
// alone.
fn pixels(kind: &Kind, bytes: &[u8]) -> Option<(u64, u64)> {
    if kind.mime == PNG.mime {
        // The markers of the front, the length of the first part, the name of it, and then the
        // width and the height in forty eight bits each.
        let wide = big32(bytes.get(16..20)?)?;
        let high = big32(bytes.get(20..24)?)?;
        return Some((wide, high));
    }
    if kind.mime == GIF.mime {
        // The two numbers of sixteen bits after the six markers of the front, of which the
        // little end comes first.
        let wide = little16(bytes.get(6..8)?)?;
        let high = little16(bytes.get(8..10)?)?;
        return Some((wide, high));
    }
    if kind.mime == BMP.mime {
        // The header of a Windows image carries the two numbers of thirty two bits, little end
        // first, and a negative height only reports which way the rows of pixels run.
        let wide = little32(bytes.get(18..22)?)?;
        let high = (little32(bytes.get(22..26)?)? as i32).unsigned_abs() as u64;
        return Some((wide, high));
    }
    jpeg_pixels(bytes)
}

// The width and the height of a JPEG. The parts of one remain one behind another, each with its
// own marker, and the part that shows how big the image is the one that begins with the marker
// of a start of frame.
fn jpeg_pixels(bytes: &[u8]) -> Option<(u64, u64)> {
    let mut at = 2usize;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xff {
            return None;
        }
        let mark = bytes[at + 1];
        // A marker of nothing but a fill, and a marker of a start of frame with no length of
        // its own, carry no length.
        if mark == 0xff || (0xd0..=0xd9).contains(&mark) || mark == 0x01 {
            at += 2;
            continue;
        }
        let length = big16(bytes.get(at + 2..at + 4)?)?;
        // The markers of a start of frame, of either of the two orders, and of the ones of a
        // lossy or a lossless coding.
        let of_frame = (0xc0..=0xcf).contains(&mark) && !matches!(mark, 0xc4 | 0xc8 | 0xcc);
        if of_frame && at + 9 <= bytes.len() {
            let high = big16(bytes.get(at + 5..at + 7)?)?;
            let wide = big16(bytes.get(at + 7..at + 9)?)?;
            return Some((wide, high));
        }
        at += 2 + usize::try_from(length).unwrap_or(0);
    }
    None
}

// A number of sixteen bits, written with the great end first, as a JPEG writes the length of a
// part and the size of an image.
fn big16(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 2 {
        return None;
    }
    Some(((bytes[0] as u64) << 8) | bytes[1] as u64)
}

// A number of sixteen bits, written with the little end first.
fn little16(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 2 {
        return None;
    }
    Some(((bytes[1] as u64) << 8) | bytes[0] as u64)
}

// A number of thirty two bits, written with the great end first, as the start of a PNG writes
// the width and the height.
fn big32(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 4 {
        return None;
    }
    Some(
        ((bytes[0] as u64) << 24)
            | ((bytes[1] as u64) << 16)
            | ((bytes[2] as u64) << 8)
            | bytes[3] as u64,
    )
}

// A number of thirty two bits, written with the little end first, as the header of a Windows
// image writes them.
fn little32(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 4 {
        return None;
    }
    Some(
        ((bytes[3] as u64) << 24)
            | ((bytes[2] as u64) << 16)
            | ((bytes[1] as u64) << 8)
            | bytes[0] as u64,
    )
}

// How big an image is, in the text of the result.
fn weight(bytes: usize) -> String {
    const KILO: usize = 1024;
    if bytes < 64 * KILO {
        return format!("{} bytes", util::count(bytes as u64));
    }
    let kilo = bytes as f64 / KILO as f64;
    if kilo < 1024.0 {
        return format!("{:.0} KiB", kilo);
    }
    format!("{:.1} MiB", kilo / 1024.0)
}

// A call that came to nothing, with the reason in it.
fn refused(problem: &str) -> Opening {
    Opening {
        report: tools::Report {
            ok: false,
            output: problem.to_string(),
        },
        pictures: Vec::new(),
    }
}

// Text truncated, so a name of a file of a thousand characters does not fill the reason of a
// refusal.
fn short(text: &str) -> String {
    first_words(text, 200)
}

// The first text of a run, cut at the length requested, with a marker that shows the rest was
// left out.
fn first_words(text: &str, most: usize) -> String {
    let out: String = text.chars().take(most).collect();
    if out.chars().count() < text.chars().count() {
        return format!("{} ...", out);
    }
    out
}

// The text of the call, made into an item with parts in it.
fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = tools::extract_object(text).unwrap_or(text);
    serde_json::from_str::<Value>(cut)
        .ok()
        .filter(|value| value.is_object())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // The working directory of a chat, made for one test and removed again. The tests take turns
    // through a count, so two of them never work in one space.
    static TURN_OF_TEST: AtomicUsize = AtomicUsize::new(0);

    fn room_of(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "autumn-natter-view-image-{}-{}",
            std::process::id(),
            TURN_OF_TEST.fetch_add(1, Ordering::SeqCst)
        ));
        let place = root.join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&place).expect("the working directory of the chat could not be created");
        place
    }

    // A look with no end of time.
    fn look(room: &Path, raw: &str, vision_on: bool, in_room: bool) -> Opening {
        open(room, raw, vision_on, in_room, &util::Watch::unbounded())
    }

    // The pixels of an image as the model is given it.
    fn seen(picture: &Picture) -> image::RgbImage {
        let bytes = util::b64_of(picture.data.split_once(',').unwrap().1).unwrap();
        image::load_from_memory(&bytes).unwrap().to_rgb8()
    }

    fn save(place: PathBuf, wide: u32, high: u32, colour: [u8; 3]) {
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(wide, high, image::Rgb(colour)).save(place).unwrap();
    }

    // An image of one pixel, written the way a PNG is written: the markers of the front, the
    // header of it, the text of one pixel, and the marker of the end. It is a real PNG, so the
    // tool is tried against an image and not against a form made up for the test.
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8,
        0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xf7, 0x03, 0x41, 0x43, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    // A PNG header of an image of the size requested, with nothing behind it.
    fn png_of(wide: u32, high: u32) -> Vec<u8> {
        let mut made = TINY_PNG[..24].to_vec();
        made[16..20].copy_from_slice(&wide.to_be_bytes());
        made[20..24].copy_from_slice(&high.to_be_bytes());
        made
    }

    // The directory the images may be in is reported in both states, as it is for the file
    // tools. With the sandbox on, every file checked is a file of the working directory of the
    // chat. With the sandbox off, a file of this computer may be named in full, and the sandbox
    // that is not there is not named either.
    #[test]
    fn the_room_of_the_pictures_is_said_in_both_states() {
        let said = |made: &Value| {
            format!(
                "{} {}",
                made["function"]["description"].as_str().unwrap_or_default(),
                made["function"]["parameters"]["properties"]["paths"]["description"]
                    .as_str()
                    .unwrap_or_default()
            )
        };
        let up = said(&definition(true));
        assert!(up.contains("The sandbox is on"), "{}", up);
        assert!(up.contains("only files in that directory"), "{}", up);
        let down = said(&definition(false));
        assert!(down.contains("anywhere on this computer"), "{}", down);
        assert!(down.contains("by full path"), "{}", down);
        assert!(!down.to_lowercase().contains("sandbox"), "{}", down);
    }

    // The call needs one of its two parts, and records it without naming the other program.
    #[test]
    fn the_call_needs_one_of_the_two_things() {
        let room = room_of("nothing");
        let made = look(&room, "{}", true, true);
        assert!(!made.report.ok);
        assert!(made.report.output.contains("name of one or more files"), "{}", made.report.output);
        assert!(made.pictures.is_empty());
    }

    // Without a projector there is nothing to hand an image to, so the bytes of the image are
    // not even read.
    #[test]
    fn no_picture_is_read_while_vision_is_off() {
        let room = room_of("blind");
        std::fs::write(room.join("cat.png"), TINY_PNG).expect("the image could not be written");
        let made = look(&room, "{\"paths\":[\"cat.png\"]}", false, true);
        assert!(!made.report.ok);
        assert!(
            made.report.output.contains("have no vision") || made.report.output.contains("has no vision"),
            "{}",
            made.report.output
        );
        assert!(made.pictures.is_empty());
    }

    // An image of the directory returns as a record of an attachment: the file name, the type
    // of it, and the bytes of it in the form a data URL wants.
    #[test]
    fn a_picture_of_the_room_is_handed_over() {
        let room = room_of("view");
        std::fs::write(room.join("cat.png"), TINY_PNG).expect("the image could not be written");
        let made = look(&room, "{\"path\":\"cat.png\"}", true, true);
        assert!(made.report.ok, "{}", made.report.output);
        assert!(made.report.output.contains("1 by 1 pixels"), "{}", made.report.output);
        assert!(made.report.output.contains("69 bytes"), "{}", made.report.output);
        assert_eq!(made.pictures.len(), 1);
        let picture = &made.pictures[0];
        assert_eq!(picture.name, "cat.png");
        assert_eq!(picture.mime, "image/png");
        assert!(picture.data.starts_with("data:image/png;base64,"), "{}", picture.data);
        // The text of an image of one pixel are short, and nothing of the image is in the
        // result.
        assert!(!made.report.output.contains("base64"), "{}", made.report.output);
    }

    // One call shows more than one image at full size when it asks for that, in the order the call
    // named them. An image of the two that is no image does not stop the other.
    #[test]
    fn one_call_hands_over_more_than_one_picture() {
        let room = room_of("many");
        std::fs::write(room.join("one.png"), TINY_PNG).expect("the first picture");
        std::fs::create_dir_all(room.join("notes")).expect("the folder of the pictures");
        std::fs::write(room.join("notes/two.png"), TINY_PNG).expect("the second picture");
        std::fs::write(room.join("notes/three.txt"), b"words").expect("the file of words");
        let made = look(
            &room,
            "{\"paths\":[\"one.png\",\"notes/two.png\",\"notes/three.txt\"],\"separate\":true}",
            true,
            true,
        );
        assert!(made.report.ok, "{}", made.report.output);
        assert_eq!(made.pictures.len(), 2);
        assert_eq!(made.pictures[0].name, "one.png");
        assert_eq!(made.pictures[1].name, "two.png");
        assert!(made.report.output.contains("Opened 2 images"), "{}", made.report.output);
        assert!(made.report.output.contains("three.txt"), "{}", made.report.output);
        // The order of the result is the order of the images, so the model is informed which of
        // the two it is being shown.
        let first = made.report.output.find("one.png").expect("the first name");
        let second = made.report.output.find("two.png").expect("the second name");
        assert!(first < second, "{}", made.report.output);
    }

    // A call of more images than one call may carry records it, and the first of them are still
    // handed over.
    #[test]
    fn a_call_of_too_many_pictures_says_so() {
        let room = room_of("crowd");
        let mut asked: Vec<String> = Vec::new();
        for n in 0..MOST_PICTURES + 3 {
            let name = format!("pic{}.png", n);
            std::fs::write(room.join(&name), TINY_PNG).expect("an image could not be written");
            asked.push(format!("\"{}\"", name));
        }
        let made = look(&room, &format!("{{\"paths\":[{}],\"separate\":true}}", asked.join(",")), true, true);
        assert!(made.report.ok);
        assert_eq!(made.pictures.len(), MOST_PICTURES);
        assert!(made.report.output.contains("Left out of the call: 3"), "{}", made.report.output);
    }

    // A name that leads up out of the working directory of the chat is refused while the sandbox
    // is on, as it is by the file tools. With the sandbox off, the same name is a file of this
    // computer like any other, which is what the user chose by turning the sandbox off.
    #[test]
    fn a_name_that_leads_out_of_the_room_is_refused_while_the_wall_stands() {
        let room = room_of("out");
        let made = look(&room, "{\"path\":\"../../etc/passwd\"}", true, true);
        assert!(!made.report.ok);
        assert!(made.report.output.contains("outside the working directory"), "{}", made.report.output);
        // The same name with the sandbox boundary off is read as a file, and a text file is
        // answered for what it is: not an image.
        let free = look(&room, "{\"path\":\"../../etc/hostname\"}", true, false);
        assert_eq!(free.pictures.len(), 0);
        assert!(free.report.output.contains("does not exist")
            || free.report.output.contains("not an image"), "{}", free.report.output);
        // A name that leads up out of the working directory is not refused at the entry point
        // when the sandbox is off.
        assert!(!free.report.output.contains("outside the working directory"), "{}", free.report.output);
    }

    // A text file is no image, and the answer reports what types are read.
    #[test]
    fn a_file_of_words_is_no_picture() {
        let room = room_of("words");
        std::fs::write(room.join("notes.txt"), b"one two three").expect("the file could not be written");
        let made = look(&room, "{\"path\":\"notes.txt\"}", true, true);
        assert!(!made.report.ok);
        assert!(made.report.output.contains("PNG, JPEG, GIF, BMP and WebP"), "{}", made.report.output);
    }

    // A WebP is let through and sent as a PNG, for the projector of llama.cpp reads a WebP only
    // through ffmpeg. The result names both.
    #[test]
    fn a_webp_is_sent_as_a_png() {
        let room = room_of("webp");
        std::fs::write(room.join("cat.webp"), webp_of(4, 3)).expect("the file could not be written");
        let made = look(&room, "{\"path\":\"cat.webp\"}", true, true);
        assert!(made.report.ok, "{}", made.report.output);
        assert_eq!(made.pictures.len(), 1);
        assert_eq!(made.pictures[0].mime, "image/png", "the model is given a PNG");
        assert!(
            made.pictures[0]
                .data
                .starts_with("data:image/png;base64,iVBORw0KGgo"),
            "the data URL holds a PNG"
        );
        assert!(made.report.output.contains("WebP, sent as PNG"), "{}", made.report.output);
        assert!(made.report.output.contains("4 by 3 pixels"), "{}", made.report.output);
    }

    // A file that names itself a WebP and holds nothing of one is refused with a reason, and
    // the rest of the call is not held up by it.
    #[test]
    fn a_webp_that_will_not_decode_is_refused_with_a_reason() {
        let room = room_of("badwebp");
        std::fs::write(
            room.join("hollow.webp"),
            b"RIFF\x14\x00\x00\x00WEBPVP8 \x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00",
        )
        .expect("the file could not be written");
        std::fs::write(room.join("good.webp"), webp_of(2, 2)).expect("the file could not be written");
        let made = look(
            &room,
            "{\"paths\":[\"hollow.webp\",\"good.webp\"]}",
            true,
            true,
        );
        assert!(made.report.ok, "{}", made.report.output);
        assert_eq!(made.pictures.len(), 1, "the good picture still goes");
        assert!(made.report.output.contains("hollow.webp"), "{}", made.report.output);
        assert!(made.report.output.contains("WebP"), "{}", made.report.output);
    }

    // An image of more pixels than the ceiling is refused, before the model is created to pay
    // for all of them.
    #[test]
    fn a_picture_of_too_many_pixels_is_refused() {
        let room = room_of("huge");
        std::fs::write(room.join("wall.png"), png_of(9000, 9000)).expect("the header could not be written");
        let made = look(&room, "{\"path\":\"wall.png\"}", true, true);
        assert!(!made.report.ok);
        assert!(made.report.output.contains("pixels"), "{}", made.report.output);
        assert!(made.report.output.contains("wall.png"), "{}", made.report.output);
    }

    // The type of an image is read from the markers at its front, and a type the projector
    // cannot turn into pixels is not let through.
    #[test]
    fn the_kind_is_read_from_the_marks_at_the_front() {
        assert_eq!(kind_of(&png_of(2, 2)).map(|k| k.mime), Some("image/png"));
        assert_eq!(
            kind_of(&[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46]).map(|k| k.mime),
            Some("image/jpeg")
        );
        assert_eq!(
            kind_of(b"GIF89a\x01\x00\x01\x00").map(|k| k.mime),
            Some("image/gif")
        );
        assert_eq!(kind_of(b"BM\x00\x00\x00\x00\x00\x00").map(|k| k.mime), Some("image/bmp"));
        // A WebP names itself as a RIFF page, and it is let through: this program decodes it
        // and sends a PNG in its place.
        assert_eq!(
            kind_of(&webp_of(2, 2)).map(|k| k.mime),
            Some("image/webp")
        );
        assert!(kind_of(b"not a picture at all").is_none());
        // A TIFF is refused, for nothing on either side reads it.
        assert!(kind_of(b"II\x2a\x00\x08\x00\x00\x00").is_none());
    }

    // A WebP of one colour, made by the encoder of the same crate the tool reads with, so the
    // test holds a real WebP and not an image of one.
    fn webp_of(wide: u32, high: u32) -> Vec<u8> {
        let mut pixels: Vec<u8> = Vec::new();
        for y in 0..high {
            for x in 0..wide {
                pixels.push((x * 40) as u8);
                pixels.push((y * 60) as u8);
                pixels.push(128);
                pixels.push(255);
            }
        }
        let mut out: Vec<u8> = Vec::new();
        image_webp::WebPEncoder::new(&mut out)
            .encode(&pixels, wide, high, image_webp::ColorType::Rgba8)
            .expect("the image could not be written as a WebP");
        out
    }

    // The number of pixels of a header, of each of the four types.
    #[test]
    fn the_pixels_of_a_header_are_read() {
        assert_eq!(pixels(&PNG, &png_of(640, 480)), Some((640, 480)));
        assert_eq!(pixels(&GIF, b"GIF89a\x80\x02\xe0\x01"), Some((640, 480)));
        let mut bmp: Vec<u8> = b"BM\x00\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00".to_vec();
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&640u32.to_le_bytes());
        bmp.extend_from_slice(&480u32.to_le_bytes());
        assert_eq!(pixels(&BMP, &bmp), Some((640, 480)));
        // A header of an image is the start of a run of parts, each of them named and given a
        // length of its own.
        let mut jpeg: Vec<u8> = vec![0xff, 0xd8, 0xff, 0xe0];
        jpeg.extend_from_slice(&[0x00, 0x10]);
        jpeg.extend_from_slice(b"JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00");
        jpeg.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08]);
        jpeg.extend_from_slice(&480u16.to_be_bytes());
        jpeg.extend_from_slice(&640u16.to_be_bytes());
        assert_eq!(pixels(&JPEG, &jpeg), Some((640, 480)));
    }

    // A name of a file may arrive any of the forms a model reaches for, in the old one of one
    // image and in the new one of a list, and the user is shown the name of the image while the
    // call is written.
    #[test]
    fn the_names_a_model_uses_for_its_two_parts() {
        assert_eq!(parts_of("{\"file\":\"cat.png\"}").0, vec![String::from("cat.png")]);
        assert_eq!(
            parts_of("{\"image_url\":\"https://e.org/c.png\"}").1,
            vec![String::from("https://e.org/c.png")]
        );
        // A list of names, and a name written twice.
        assert_eq!(
            parts_of("{\"paths\":[\"one.png\",\"two.png\",\"one.png\",\" \"]}"),
            (vec![String::from("one.png"), String::from("two.png")], Vec::new())
        );
        // The part of one is read as a list of one, so a model that keeps to the old form is
        // served as well.
        assert_eq!(
            parts_of("{\"path\":\"cat.png\",\"url\":\"https://e.org/c.png\"}"),
            (
                vec![String::from("cat.png")],
                vec![String::from("https://e.org/c.png")]
            )
        );
        assert_eq!(partial_words("{\"path\":\"notes/cat"), "notes/cat");
        assert_eq!(partial_words("{\"url\":\"https://e.org/c"), "https://e.org/c");
        // The first name of a list that is still being written.
        assert_eq!(partial_words("{\"paths\":[\"one.pn"), "one.pn");
    }

    // The address of an image gives its name, and an address of a house of the web with nothing
    // at the end of it is no image to read.
    #[test]
    fn the_name_of_a_picture_of_the_web() {
        assert_eq!(name_of_address("https://e.org/pics/Cat%20Big.png?v=2"), "Cat Big.png");
        assert_eq!(name_of_address("https://e.org/"), "an image from the web");
    }

    // Several images come back as one sheet: each in a cell of its own, in the order of the call, with a list that says which
    // number is which file. A file that is no image is named beside them.
    #[test]
    fn several_images_come_back_on_one_sheet() {
        let room = room_of("sheet");
        let colours = [[200, 0, 0], [0, 200, 0], [0, 0, 200], [200, 200, 0]];
        for (place, colour) in colours.iter().enumerate() {
            save(room.join(format!("shots/hat{}.png", place + 1)), 400, 300, *colour);
        }
        std::fs::write(room.join("shots/words.txt"), b"words").unwrap();
        std::fs::write(room.join("film.mp4"), b"\0\0\0\x18ftypmp42").unwrap();
        let made = look(&room, r#"{"paths":["shots/hat1.png","shots/hat2.png","shots/hat3.png","shots/hat4.png","shots/words.txt","film.mp4"],"columns":2}"#, true, true);
        let said = &made.report.output;
        assert!(made.report.ok, "{said}");
        assert_eq!(made.pictures.len(), 1, "{said}");
        assert!(said.contains("Put 4 images together on one sheet"), "{said}");
        assert!(said.contains("2 in a row"), "{said}");
        assert!(said.contains("\n3. shots/hat3.png (400 by 300)"), "{said}");
        assert!(said.contains("'shots/words.txt' is not an image"), "{said}");
        assert!(said.contains("'film.mp4' is a video: look at it with view_video"), "{said}");
        // They stand at their own size, so nothing is said of them being smaller.
        assert!(!said.contains("smaller"), "{said}");
        let sheet = seen(&made.pictures[0]);
        assert_eq!(made.pictures[0].name, "sheet.png");
        for (place, (x, y)) in [(200, 150), (604, 150), (200, 486), (604, 486)].iter().enumerate() {
            assert_eq!(sheet.get_pixel(*x, *y).0, colours[place], "cell {}", place + 1);
        }
        // The sheet tells which file stands where on it: the first and the last pixel of each place are of that image, and what
        // is around it is not.
        let parts = &made.pictures[0].parts;
        assert_eq!(parts.len(), 4);
        for (place, part) in parts.iter().enumerate() {
            assert_eq!(part.name, format!("shots/hat{}.png", place + 1));
            let [x, y, wide, high] = part.at;
            assert_eq!((wide, high), (400, 300));
            assert_eq!(sheet.get_pixel(x, y).0, colours[place], "cell {}", place + 1);
            assert_eq!(sheet.get_pixel(x + wide - 1, y + high - 1).0, colours[place], "cell {}", place + 1);
            assert_eq!((sheet.get_pixel(x - 1, y).0, sheet.get_pixel(x, y - 1).0), ([255; 3], [255; 3]), "cell {}", place + 1);
        }
        let alone = look(&room, r#"{"path":"shots/hat1.png"}"#, true, true);
        assert!(opened_one(&alone.report.output), "{}", alone.report.output);
        assert!(alone.pictures[0].parts.is_empty(), "one image by itself is no sheet");
        assert!(!opened_one(said));
    }

    // The words of the suite name every tool of it and send the model to the tools that make a picture only when the chat has
    // them, and the call they give as an example does what they say of it: a row for each thing, on one sheet.
    #[test]
    fn the_prompt_of_the_suite_keeps_to_what_the_tools_do() {
        let (with, without) = (system_prompt(true), system_prompt(false));
        for one in [NAME, cropimage::NAME, viewvideo::NAME, viewpage::NAME] {
            assert!(with.contains(one) && without.contains(one), "{one}");
        }
        assert!(with.contains(crate::media::RENDER_NAME) && !without.contains("media_") && without.contains("Media management"), "{without}");
        assert!(crate::media::system_prompt().contains("\nSHOWCASE\n"));
        let crop = cropimage::definition(true).to_string();
        assert!(crop.contains("`fraction`") && crop.contains("\"unit\""), "{crop}");

        let room = room_of("prompt");
        let colours = [[200, 0, 0], [0, 200, 0], [0, 0, 200], [200, 200, 0]];
        for (name, colour) in ["oak-front", "oak-side", "pine-front", "pine-side"].iter().zip(colours) {
            save(room.join(format!("{name}.png")), 1200, 1300, colour);
        }
        let from = without.find("{\"paths\"").expect("an example");
        let example = &without[from..from + without[from..].find('}').unwrap() + 1];
        let made = look(&room, example, true, true);
        assert!(made.report.output.contains("Put 4 images together on one sheet"), "{}", made.report.output);
        assert!(made.report.output.contains("2 in a row"), "{}", made.report.output);
    }

    // A sheet of things seen from two sides: the call names its own labels, for the first row alone, and puts them in the corners.
    #[test]
    fn a_call_may_name_its_own_labels() {
        let room = room_of("labels");
        for name in ["a1", "b1", "a2", "b2"] {
            save(room.join(format!("{name}.png")), 300, 200, [120, 120, 120]);
        }
        let made = look(&room, r#"{"paths":["a1.png","b1.png","a2.png","b2.png"],"columns":2,"labels":["spear gun","moonpod"],"label_place":"corner"}"#, true, true);
        assert!(made.report.ok, "{}", made.report.output);
        let sheet = seen(&made.pictures[0]);
        assert_eq!((sheet.width(), sheet.height()), (608, 408), "no strip stands under the pictures");
        let plain = |left: u32, top: u32| (left..left + 300).all(|x| (top..top + 200).all(|y| sheet.get_pixel(x, y).0 == [120, 120, 120]));
        assert!(plain(2, 206) && plain(306, 206), "the second row has no labels");
        if Fonts::new().database().faces().next().is_some() {
            assert!(!plain(2, 2) && !plain(306, 2), "the first row has them");
        }
        let bare = look(&room, r#"{"paths":["a1.png","b1.png"],"columns":2,"label_place":"none"}"#, true, true);
        assert_eq!(seen(&bare.pictures[0]).height(), 204);
    }

    // A folder and a pattern stand for the images they hold, counted as a person counts them.
    #[test]
    fn a_folder_and_a_pattern_stand_for_their_images() {
        let room = room_of("folder");
        for name in ["frame10.png", "frame2.png", "frame1.png", "other.PNG", ".hidden.png"] {
            save(room.join("set").join(name), 20, 20, [9, 9, 9]);
        }
        std::fs::write(room.join("set/notes.txt"), b"words").unwrap();
        let all = spread_out(&room, "set/", true).unwrap();
        assert_eq!(all, ["set/frame1.png", "set/frame2.png", "set/frame10.png", "set/other.PNG"]);
        assert_eq!(spread_out(&room, "set/frame?.png", true).unwrap(), ["set/frame1.png", "set/frame2.png"]);
        assert_eq!(spread_out(&room, "set/*.png", true).unwrap().len(), 4);
        assert_eq!(spread_out(&room, "set/frame2.png", true).unwrap(), ["set/frame2.png"]);
        let full = room.join("set").to_string_lossy().to_string();
        assert_eq!(spread_out(&room, &format!("{full}/*2.png"), false).unwrap(), [format!("{full}/frame2.png")]);
        // The folder of a folder is named, and a pattern in the middle of a path is not guessed at.
        let above = spread_out(&room, ".", true).unwrap_err();
        assert!(above.contains("holds no image") && above.contains("The folders in it: set."), "{above}");
        assert!(spread_out(&room, "*/frame1.png", true).unwrap_err().contains("last part"));
        assert!(spread_out(&room, "none/*.png", true).unwrap_err().contains("no folder 'none'"));
        assert!(spread_out(&room, "../*.png", true).unwrap_err().contains("outside the working directory"));
        let made = look(&room, r#"{"paths":["set/*.png","set/frame2.png"]}"#, true, true);
        assert!(made.report.output.contains("Put 4 images together"), "{}", made.report.output);
        // How many images a call means is guessed from its words where the disk is not asked.
        assert_eq!(count_of(r#"{"paths":["a.png","b.png"],"url":"https://e.org/x"}"#), 3);
        assert_eq!(count_of(r#"{"path":"a.png"}"#), 1);
        assert_eq!(count_of(r#"{"path":"set/*.png"}"#), 2);
        assert_eq!(count_of(r#"{"path":"set"}"#), 2);
    }

    // More images than one call takes: the call says how many are left, and `start` goes on with them under the same numbers.
    #[test]
    fn a_long_list_is_gone_through_with_start() {
        let room = room_of("long");
        for place in 1..=80 {
            save(room.join(format!("many/p{place}.png")), 60, 60, [place as u8, 0, 0]);
        }
        let made = look(&room, r#"{"paths":["many"]}"#, true, true);
        let said = &made.report.output;
        assert_eq!(made.pictures.len(), 2, "{said}");
        assert!(said.contains("Put 72 images together on 2 sheets of up to 36 each"), "{said}");
        // The second sheet goes on with the names where the first ended.
        assert_eq!((made.pictures[0].parts.len(), made.pictures[1].parts.len()), (36, 36));
        let first = &made.pictures[1].parts[0];
        assert_eq!(first.name, "many/p37.png");
        assert_eq!(seen(&made.pictures[1]).get_pixel(first.at[0] + 5, first.at[1] + 5).0, [37, 0, 0]);
        assert!(said.contains("Left out: 8 more. To go on, make the same call with `start` 73."), "{said}");
        let rest = look(&room, r#"{"paths":["many"],"start":73}"#, true, true);
        let said = &rest.report.output;
        assert!(said.contains("Put 8 images together on one sheet") && said.contains("\n73. many/p73.png") && said.contains("\n80. many/p80.png"), "{said}");
        assert!(!said.contains("Left out"), "{said}");
        let past = look(&room, r#"{"paths":["many"],"start":99}"#, true, true);
        assert!(!past.report.ok && past.report.output.contains("names only 80 images"), "{}", past.report.output);
        // Cells as wide as a sheet hold one image to a sheet, and the call goes on where the sheets ended.
        for place in 1..=6 {
            save(room.join(format!("big/p{place}.png")), 1800, 1500, [0, place as u8, 0]);
        }
        let wide = look(&room, r#"{"paths":["big"],"width":1800}"#, true, true);
        assert_eq!(wide.pictures.len(), sheet::MOST_SHEETS, "{}", wide.report.output);
        assert!(wide.report.output.contains("Left out: 2 more. To go on, make the same call with `start` 5."), "{}", wide.report.output);
    }

    // A call that was stopped says so and shows nothing.
    #[test]
    fn a_call_that_was_stopped_ends() {
        let room = room_of("stopped");
        save(room.join("a.png"), 10, 10, [1, 1, 1]);
        save(room.join("b.png"), 10, 10, [1, 1, 1]);
        let watch = util::Watch::new(Duration::ZERO);
        let made = open(&room, r#"{"paths":["a.png","b.png"]}"#, true, true, &watch);
        assert!(!made.report.ok && made.pictures.is_empty());
        assert_eq!(made.report.output, STOPPED);
    }

    // The words of the tool tell the model to look at many images in one call.
    #[test]
    fn the_tool_tells_the_model_to_put_images_together() {
        let said = definition(false)["function"]["description"].as_str().unwrap().to_string();
        assert!(said.contains("name them all in ONE call"), "{said}");
        assert!(said.contains(viewvideo::NAME) && said.contains(cropimage::NAME), "{said}");
        assert!(one_by_one_note().contains("in one call of view_images"));
    }
}

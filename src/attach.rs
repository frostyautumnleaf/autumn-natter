// Attachments: the files a user hangs on a message.
//
// A user drags files on to the chat composer, or pastes them, and each file becomes an
// attachment. The page reads an image as a data URL and a text file as its text, and sends both
// with the message. The engine keeps the text of one attachment in a record of its own, and
// keeps the id, the name and the type in the message.
//
// The records are under a directory of the chat that holds them: the folder `.attachments`
// inside the repository of the chat, or inside the working folder the program gave a chat with
// no repository. A chat and its files therefore remain together, so the files of a chat are
// still there when the chat is opened again the next day, and they go with the repository when
// the user moves it. A command of the tool sees them too, for the folder is in the space
// the command works in.
//
// The text that go to the model name every attachment with its place in the order the user
// attached it, and its whole file name, ending included. Images go out in that same order, each
// one spoken of by its number just before it remains. A user can then write about the third
// image, and the model knows which image that is. A text file is sent as its text. A document
// of the forms that keep their text hidden -- a PDF, an RTF file -- is sent as the text
// extracted from it, which is read once, when the record is written. A file of neither is sent
// by name only, for nothing else of it would mean anything to the model.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config;
use crate::documents;
use crate::store;

// The most attachments one message may carry. llama.cpp has a directory of its own for images
// in one message, and a chat composer with more blocks than this reports less, not more.
pub const MAX_ATTACHMENTS: usize = 16;

// The most text of one attachment that go to the model. A file of more is cut, and the model is
// informed that it was cut.
pub const MAX_TEXT_CHARS: usize = 200_000;

// The most bytes of one video that go to the model. The bytes of a video travel in the request
// and are kept in the record of the attachment, so a bigger video is on the message by its name
// only, and the model is told that.
pub const MAX_VIDEO_BYTES: u64 = 64 * 1024 * 1024;

// The longest file name kept. A name longer than this is cut at the end.
pub const MAX_NAME_CHARS: usize = 200;

// The text that remains after a text file the model was not given whole. The same text remains
// wherever a file is cut, so the model is never informed a whole file was given when it was
// not.
pub const CUT_NOTE: &str = "(the file was cut here, because it held more text than this program sends)";

// The text that replaces the text of a document whose text is an image of text: a scan, or a
// page of a drawing. The model is informed what it has, rather than left to guess at an empty
// space.
pub const NO_WORDS_NOTE: &str =
    "(no text could be extracted from this document: it may be a scan, or a page of drawings)";

// The text that replaces the text of a document that keeps its text behind a code this program
// cannot read.
pub const CLOSED_NOTE: &str =
    "(this document keeps its words behind a code this program cannot read, so only its name is sent)";

// Endings that mean an image the vision projector can read.
const IMAGE_ENDINGS: [&str; 8] = [
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff",
];

// Endings that mean a video a video-capable model can watch: the projector hands the file to ffmpeg,
// which reads all of these.
const VIDEO_ENDINGS: [&str; 10] = [
    "mp4", "webm", "mkv", "mov", "avi", "m4v", "mpg", "mpeg", "ogv", "3gp",
];

// Endings that mean a text file. The model reads these as they are, so they go out among the
// text of the message.
const TEXT_ENDINGS: &[&str] = &[
    "txt", "text", "md", "markdown", "mdx", "rst", "adoc", "asciidoc", "org", "tex", "sty", "cls", "bib", "rs",
    "py", "pyi", "js", "mjs", "cjs", "ts", "tsx", "jsx", "json", "jsonl", "ipynb", "toml", "yaml",
    "yml", "ini", "cfg", "conf", "properties", "env", "sh", "bash", "zsh", "fish", "bat",
    "ps1", "make", "mk", "cmake", "gradle", "csv", "tsv", "log", "sql", "html", "htm", "css",
    "scss", "less", "xml", "xsl", "svg", "c", "h", "cpp", "hpp", "cc", "hh", "go", "java",
    "kt", "kts", "scala", "swift", "rb", "php", "pl", "pm", "lua", "r", "dart", "vue",
    "svelte", "proto", "graphql", "diff", "patch", "po", "pot", "srt", "vtt",
    // Templates, the files of the tools of a project, and the other languages.
    "jinja", "jinja2", "j2", "tmpl", "tpl", "hbs", "mustache", "ejs", "erb", "njk", "twig",
    "liquid", "lock", "gitignore", "gitattributes", "editorconfig", "dockerfile", "cs", "fs",
    "vb", "m", "mm", "hs", "ml", "ex", "exs", "erl", "clj", "cljs", "groovy", "jl", "zig",
    "nim", "v", "sv", "vhdl", "asm", "tf", "hcl", "nix", "service", "desktop", "cu", "cuh",
    "glsl", "vert", "frag", "wgsl", "gd", "tcl", "awk", "mod", "sum", "lst",
];

// One attachment as the page sends it: the whole file name with its ending, the type of the
// file, the data URL of an image, or the text of a text file. A file that is neither carries
// neither.
#[derive(Clone, Debug, Default)]
pub struct Incoming {
    pub name: String,
    pub mime: String,
    pub data: String,
    pub text: String,
}

// What is in the record of one attachment on disk.
#[derive(Clone, Debug, Default)]
pub struct Stored {
    pub name: String,
    pub mime: String,
    pub data: String,
    pub text: String,
}

// The name of the directory of the records, inside the working directory of the chat.
pub const FOLDER: &str = ".attachments";

// The folder that holds the records of the attachments of one chat. It is inside the working directory that
// chat works in, which is its repository, or its own folder under `work/` when it has no
// repository.
pub fn shelf(workdir: &Path) -> PathBuf {
    workdir.join(FOLDER)
}

// The folder an older run of the program kept the records in: one flat folder under the data
// directory, with no record of the chat in its name. It is checked once, and only to move what
// is in it away.
pub fn old_dir() -> PathBuf {
    config::paths().data.join("attachments")
}

// Move the records of these attachments out of the old folder into the working directory of the
// chat that holds them. A record that is in the new place already is left where it is, and a
// record that is in neither place is nothing to move. The number of what moved returns, so the
// caller can say whether the old folder is empty now.
pub fn move_old(place: &Path, ids: &[String]) -> usize {
    move_from(&old_dir(), place, ids)
}

// The same move, between two folders that are named. This is what the move of the old records
// drops to, and it is what a test can try without touching the place the program keeps its data
// in.
pub fn move_from(from: &Path, place: &Path, ids: &[String]) -> usize {
    if !from.is_dir() {
        return 0;
    }
    let mut moved = 0usize;
    for id in ids {
        if !looks_like_id(id) {
            continue;
        }
        let name = format!("{}.json", id);
        let was = from.join(&name);
        let now = place.join(&name);
        if !was.is_file() || now.exists() {
            continue;
        }
        if !place.is_dir() && fs::create_dir_all(place).is_err() {
            break;
        }
        if fs::rename(&was, &now).is_ok() {
            moved += 1;
        }
    }
    moved
}

// The record of one attachment, searched for under a list of spaces. Every space holds
// chats, and the record of a chat is in a directory of that chat, so this walks the spaces
// and opens only the record it was requested. It is the slow way, for when the chat that holds
// the record is not known.
pub fn find_in(rooms: &[PathBuf], id: &str) -> Option<Stored> {
    if !looks_like_id(id) {
        return None;
    }
    for room in rooms {
        let Ok(entries) = fs::read_dir(room) else {
            continue;
        };
        for entry in entries.flatten() {
            let chat = entry.path();
            if !chat.is_dir() {
                continue;
            }
            if let Some(record) = read_at(&shelf(&chat), id) {
                return Some(record);
            }
        }
    }
    None
}

// Take the old folder away when it holds nothing left.
pub fn drop_old_dir() {
    let _ = fs::remove_dir(old_dir());
}

// True for the ten hexadecimal characters of an id, and for nothing else. A caller from the web
// may hand over anything, so nothing that smells like a path is opened.
fn looks_like_id(id: &str) -> bool {
    id.len() == 10 && id.chars().all(|c| c.is_ascii_hexdigit())
}

// True when the attachment is an image the model can be shown. An unknown type falls back to
// the ending of the file name.
pub fn is_image(mime: &str, name: &str) -> bool {
    if mime.starts_with("image/") {
        // The web page type of an image is text, and this program has no user for it. It is
        // among the files of text instead.
        return !mime.contains("svg");
    }
    if mime.starts_with("text/") || !mime.is_empty() && mime != "application/octet-stream" {
        return false;
    }
    match ending(name) {
        Some(end) => IMAGE_ENDINGS.contains(&end.as_str()),
        None => false,
    }
}

// True when the attachment is a video. The type the page gave is believed when it says video; with
// no type, or the type of a stream of bytes, the ending of the name decides.
pub fn is_video(mime: &str, name: &str) -> bool {
    if mime.starts_with("video/") {
        return true;
    }
    if !mime.is_empty() && mime != "application/octet-stream" {
        return false;
    }
    match ending(name) {
        Some(end) => VIDEO_ENDINGS.contains(&end.as_str()),
        None => false,
    }
}

// True when the attachment is a text file.
pub fn is_text(mime: &str, name: &str) -> bool {
    if mime.contains("svg") {
        return true;
    }
    if mime.is_empty() || mime == "application/octet-stream" {
        return match ending(name) {
            Some(end) => TEXT_ENDINGS.contains(&end.as_str()),
            None => false,
        };
    }
    mime.starts_with("text/")
        || matches!(
            mime,
            "application/json"
                | "application/x-sh"
                | "application/javascript"
                | "application/typescript"
                | "application/xml"
                | "application/x-yaml"
                | "application/toml"
        )
}

// Whether the bytes of a file are text that can be read as it is: valid UTF-8, with no zero byte and
// hardly a control character that is no part of ordinary writing. A file whose ending this program does not
// know - a template, a file of a tool, a file with no ending at all - is told by its content, so what a
// model can read plainly is never sent as a name alone.
pub fn looks_like_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.contains(&0) {
        return false;
    }
    let Ok(text) = std::str::from_utf8(bytes) else { return false };
    let odd = text
        .chars()
        .filter(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t' | '\u{0c}' | '\u{1b}'))
        .count();
    odd * 100 <= text.chars().count()
}

// Which of the three types a file is, stated in the word the page and the window both use for a
// block over the chat composer: an image, a text file, or a file that can only be named.
pub fn kind_of(name: &str, mime: &str) -> &'static str {
    if is_image(mime, name) {
        "image"
    } else if is_video(mime, name) {
        "video"
    } else if is_text(mime, name) {
        "text"
    } else {
        "file"
    }
}

// The type of file the ending of its name reports it is. The window needs this when it takes a
// file from the computer by its place, for a place on the disk carries no type of its own. A
// name with no ending, or an ending this program does not know, remains as a stream of bytes.
pub fn mime_of(name: &str) -> &'static str {
    match ending(name).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("tif") | Some("tiff") => "image/tiff",
        Some("svg") => "image/svg+xml",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("mov") => "video/quicktime",
        Some("avi") => "video/x-msvideo",
        Some("m4v") => "video/x-m4v",
        Some("mpg") | Some("mpeg") => "video/mpeg",
        Some("ogv") => "video/ogg",
        Some("3gp") => "video/3gpp",
        Some("pdf") => "application/pdf",
        Some("rtf") => "application/rtf",
        Some("doc") => "application/msword",
        Some("docx") => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
        Some("xls") => "application/vnd.ms-excel",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("ppt") => "application/vnd.ms-powerpoint",
        Some("pptx") => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        Some("epub") => "application/epub+zip",
        Some("txt") | Some("log") => "text/plain",
        Some("md") | Some("markdown") => "text/markdown",
        Some("html") | Some("htm") => "text/html",
        Some("css") => "text/css",
        Some("csv") => "text/csv",
        Some("js") | Some("mjs") => "text/javascript",
        Some("json") => "application/json",
        Some("toml") => "application/toml",
        Some("yaml") | Some("yml") => "application/x-yaml",
        Some("xml") => "application/xml",
        Some("sh") | Some("bash") => "application/x-sh",
        _ => "application/octet-stream",
    }
}

// The ending of a file name, in lower case. A name with no ending gives nothing.
fn ending(name: &str) -> Option<String> {
    let dot = name.rfind('.')?;
    if dot + 1 >= name.len() || dot == 0 {
        return None;
    }
    Some(name[dot + 1..].to_ascii_lowercase())
}

// The file name the model is given: no folder path, no control characters, and cut at the
// length a block can show.
pub fn tidy_name(raw: &str) -> String {
    // A path from another system may come with the name. The last part of it is the name of the
    // file.
    let last = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let mut out = String::new();
    for ch in last.chars() {
        if ch.is_control() {
            continue;
        }
        out.push(ch);
        if out.chars().count() >= MAX_NAME_CHARS {
            break;
        }
    }
    out.trim().to_string()
}

// The attachments of a send call, in the order the page sent them. An entry with no name is
// dropped. The order of what is left remains as the user made it. A file is kept whatever its
// size, for there is no ceiling on the size of a file the user hangs on a message; the text of
// a text file is cut only where they go to the model, and the model is informed of the cut.
pub fn parse_incoming(value: Value) -> Vec<Incoming> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<Incoming> = Vec::new();
    for item in items.iter().take(MAX_ATTACHMENTS) {
        let name = tidy_name(item.get("name").and_then(|v| v.as_str()).unwrap_or(""));
        if name.is_empty() {
            continue;
        }
        let mime = item
            .get("mime")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let data = item
            .get("data")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let text = item
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(Incoming {
            name,
            mime,
            data,
            text,
        });
    }
    out
}

// The text of an attachment that the page sent as a form of bytes: a PDF, an RTF file. The page
// sends no text of such a file, for the text of it is not to be had without reading the form,
// so the reading is done here, once, when the record is written. Nothing returns when the file
// is no such document, or when the page sent text of its own.
fn words_of_shape(file: &Incoming) -> Option<String> {
    if !file.text.trim().is_empty() {
        return None;
    }
    if !documents::is_document(&file.name, &file.mime) {
        return None;
    }
    match documents::words_of_data_url(&file.name, &file.mime, &file.data) {
        // The form was read, and the page has no text in it: a scan, or a page of a drawing.
        Some(words) if words.trim().is_empty() => Some(String::from(NO_WORDS_NOTE)),
        Some(words) => Some(words),
        // No form of this type could be read at all.
        None => Some(String::from(CLOSED_NOTE)),
    }
}

// Write the records of new attachments in the working directory of the chat that holds them, and
// give back the markers the message keeps. A record that cannot be written loses that
// attachment, and the user is informed of it by the count that returns short.
pub fn save_at(place: &Path, files: &[Incoming]) -> Vec<store::Attachment> {
    let _ = fs::create_dir_all(place);
    let mut out: Vec<store::Attachment> = Vec::new();
    for file in files {
        let id = store::new_id();
        let words = words_of_shape(file).unwrap_or_else(|| file.text.clone());
        let record = json!({
            "name": file.name,
            "mime": file.mime,
            "data": file.data,
            "text": words,
        });
        let text = serde_json::to_string(&record).unwrap_or_else(|_| String::from("{}"));
        if fs::write(record_path(place, &id), text).is_err() {
            continue;
        }
        out.push(store::Attachment {
            id,
            name: file.name.clone(),
            mime: file.mime.clone(),
            image: is_image(&file.mime, &file.name),
            video: is_video(&file.mime, &file.name),
            parts: Vec::new(),
        });
    }
    out
}

// The text kept in the record of one attachment, cut at the longest run this program sends. A
// record with nothing in it records it, for a file that holds no text is not the same to the
// model as a file that was never read.
fn words_of_record(record: &Stored) -> String {
    let words = record.text.as_str();
    if words.trim().is_empty() {
        return String::from("(the file held no text)");
    }
    if words.chars().count() > MAX_TEXT_CHARS {
        let cut = words
            .char_indices()
            .nth(MAX_TEXT_CHARS)
            .map(|(at, _)| at)
            .unwrap_or(words.len());
        return format!("{}\n{}", &words[..cut], CUT_NOTE);
    }
    words.to_string()
}

// The record of one attachment, read from the working directory of the chat.
pub fn read_at(place: &Path, id: &str) -> Option<Stored> {
    if !looks_like_id(id) {
        return None;
    }
    let path = record_path(place, id);
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let text_of = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    // A record with no name is not one of ours.
    let _ = value.get("name").and_then(|v| v.as_str())?;
    Some(Stored {
        name: text_of("name"),
        mime: text_of("mime"),
        data: text_of("data"),
        text: text_of("text"),
    })
}

// Take one attachment away from the disk. The chat that held it is removed, so its records may
// go too.
pub fn remove_at(place: &Path, ids: &[String]) {
    for id in ids {
        if looks_like_id(id) {
            let _ = fs::remove_file(record_path(place, id));
        }
    }
}

// The way from the working directory of the chat to the record of one attachment. The id is ten
// hexadecimal characters, so nothing that smells like a path is opened.
fn record_path(place: &Path, id: &str) -> PathBuf {
    place.join(format!("{}.json", id))
}

// Whether the image in this data URL moves. Only an image of a kind that can move is read for it.
fn moves(data: &str) -> bool {
    let Some((head, body)) = data.split_once(',') else { return false };
    // A PNG says it at its beginning, so a large one is not read whole.
    let body = if head.contains("png") { body.get(..1 << 20).unwrap_or(body) } else { body };
    ["gif", "webp", "png"].iter().any(|kind| head.contains(kind)) && crate::util::b64_of(body).is_some_and(|bytes| crate::viewvideo::moves(&bytes))
}

// The content of a user message for the API. With no attachments this is the text of the user,
// exactly as they were before.
//
// With attachments it is a list of parts. The text of the user comes first, and after it the
// list of the attachments with their numbers. Then, in the same order, a text file follows as a
// part of its own, and an image follows as an image part with one line of text before it that
// names its number and its file. The images are therefore in the order of the list, and each
// can be named by its number.
pub fn content_at(place: &Path, body: &str, attachments: &[store::Attachment], vision_on: bool) -> Value {
    content_with(place, body, attachments, Sight { pictures: vision_on, ..Sight::default() })
}

/// What a model is able to see of the files attached to a message.
#[derive(Clone, Copy, Default)]
pub struct Sight {
    /// Images are sent to it.
    pub pictures: bool,
    /// Videos are sent to it as videos, and it watches them.
    pub videos: bool,
    /// It has the tool that takes the frames out of a moving image, and out of a video where `films` is set too.
    pub frames: bool,
    pub films: bool,
}

// The same, for a model that may also be given videos as videos: a video follows its line of text
// as a part of the type `video_url`, which a server with a projector that reads video takes, and
// the model watches. For a model or an engine that cannot, the video is named in the list and no
// more, so the model never claims to have watched it. A model with the tool for it is told that it
// can look at the frames.
pub fn content_with(place: &Path, body: &str, attachments: &[store::Attachment], sight: Sight) -> Value {
    let (vision_on, video_on) = (sight.pictures, sight.videos);
    if attachments.is_empty() {
        return json!(body);
    }
    let kept: Vec<Option<Stored>> = attachments
        .iter()
        .map(|one| read_at(place, &one.id))
        .collect();
    // What is sent of each attachment: the bytes of an image, the text of a text file or of a
    // document extracted from its form, or nothing but the name of it. A document that informed
    // the model plainly that it has no text to give carries no part of its own, for the report
    // is in the list.
    let mut carries: Vec<bool> = Vec::with_capacity(attachments.len());
    let mut told: Vec<Option<&'static str>> = Vec::with_capacity(attachments.len());
    for (number, one) in attachments.iter().enumerate() {
        if is_image(&one.mime, &one.name) || is_video(&one.mime, &one.name) {
            carries.push(false);
            told.push(None);
            continue;
        }
        let words = kept[number]
            .as_ref()
            .map(|record| record.text.trim())
            .unwrap_or("");
        if words == NO_WORDS_NOTE {
            carries.push(false);
            told.push(Some(NO_WORDS_NOTE));
        } else if words == CLOSED_NOTE {
            carries.push(false);
            told.push(Some(CLOSED_NOTE));
        } else {
            carries.push(is_text(&one.mime, &one.name) || !words.is_empty());
            told.push(None);
        }
    }
    let mut parts: Vec<Value> = Vec::new();
    let mut lead = String::new();
    if !body.trim().is_empty() {
        lead.push_str(body.trim_end());
        lead.push('\n');
    }
    lead.push('\n');
    lead.push_str(&format!(
        "This message has {} attachments, in this order:\n",
        attachments.len()
    ));
    let mut picture_of = 0usize;
    let mut film_of = 0usize;
    for (number, one) in attachments.iter().enumerate() {
        let kind = if is_video(&one.mime, &one.name) {
            if video_on {
                film_of += 1;
                format!("a video, video number {}", film_of)
            } else if !(sight.frames && sight.films) {
                String::from("a video, which this model cannot watch here, so only its name is sent to the model")
            } else if kept[number].as_ref().is_none_or(|made| made.data.is_empty()) {
                format!("a video of more than {} MB, which is kept by its name only, so it cannot be looked at", MAX_VIDEO_BYTES / (1024 * 1024))
            } else {
                format!("a video, which is not shown here: to look at its frames, call {} with this name as the path", crate::viewvideo::NAME)
            }
        } else if is_image(&one.mime, &one.name) {
            if !vision_on {
                String::from("an image, which this model cannot see, because vision is off")
            } else {
                // The number of the image counts only the images that really go out, so "the
                // third image" is never a gap.
                picture_of += 1;
                if sight.frames && kept[number].as_ref().is_some_and(|made| moves(&made.data)) {
                    format!(
                        "a moving image, image number {picture_of}, of which only the first frame is shown: to look at the others, call {} with this name as the path",
                        crate::viewvideo::NAME
                    )
                } else {
                    format!("an image, image number {}", picture_of)
                }
            }
        } else if is_text(&one.mime, &one.name) {
            String::from("a text file, given in full below")
        } else if carries[number] {
            if documents::is_document(&one.name, &one.mime) {
                String::from("a document, given in full below")
            } else {
                String::from("a text file, given in full below")
            }
        } else if let Some(said) = told[number] {
            String::from(said)
        } else {
            String::from("a file that cannot be read here, so only its name is sent to the model")
        };
        lead.push_str(&format!("{}. {} ({})\n", number + 1, one.name, kind));
    }
    lead.push('\n');
    parts.push(json!({ "type": "text", "text": lead }));

    let mut picture_of = 0usize;
    let mut film_of = 0usize;
    for (number, one) in attachments.iter().enumerate() {
        if is_video(&one.mime, &one.name) {
            if !video_on {
                continue;
            }
            film_of += 1;
            let data = kept[number].as_ref().map(|made| made.data.clone()).unwrap_or_default();
            if data.is_empty() {
                parts.push(json!({
                    "type": "text",
                    "text": format!(
                        "Video number {}, attachment {} named {}, could not be shown: its bytes are not kept (a video of more than {} MB is kept by its name only), so it was not watched.",
                        film_of,
                        number + 1,
                        one.name,
                        MAX_VIDEO_BYTES / (1024 * 1024)
                    ),
                }));
                continue;
            }
            parts.push(json!({
                "type": "text",
                "text": format!(
                    "Here is video number {}, attachment {} named {}:",
                    film_of,
                    number + 1,
                    one.name
                ),
            }));
            parts.push(json!({
                "type": "video_url",
                "video_url": { "url": video_data_url(&data, &one.mime, &one.name) },
            }));
        } else if is_image(&one.mime, &one.name) {
            if !vision_on {
                continue;
            }
            picture_of += 1;
            let data = kept[number].as_ref().map(|made| made.data.clone()).unwrap_or_default();
            if data.is_empty() {
                parts.push(json!({
                    "type": "text",
                    "text": format!(
                        "Image number {}, attachment {} named {}, was missing when the model was asked again.",
                        picture_of,
                        number + 1,
                        one.name
                    ),
                }));
                continue;
            }
            // The words that came with an image (where in the original a crop was cut from) go to the model with it.
            let note = kept[number].as_ref().map(|made| made.text.trim().to_string()).filter(|text| !text.is_empty());
            parts.push(json!({
                "type": "text",
                "text": match note {
                    Some(note) => format!(
                        "Here is image number {}, attachment {} named {}. Note from the user: {}",
                        picture_of,
                        number + 1,
                        one.name,
                        note
                    ),
                    None => format!(
                        "Here is image number {}, attachment {} named {}:",
                        picture_of,
                        number + 1,
                        one.name
                    ),
                },
            }));
            parts.push(json!({
                "type": "image_url",
                "image_url": { "url": data },
            }));
        } else if carries[number] {
            let words = kept[number]
                .as_ref()
                .map(words_of_record)
                .unwrap_or_else(|| String::from("(the file was missing when the model was asked again)"));
            parts.push(json!({
                "type": "text",
                "text": format!(
                    "The text of attachment {}, named {}:\n{}",
                    number + 1,
                    one.name,
                    words
                ),
            }));
        }
    }
    Value::Array(parts)
}

// The address of a video as the server takes it: a data URL whose type says video. The page names
// the type of the file it read, and a file with no type, or the type of a stream of bytes, would be
// refused by the server for it, so the type is put right from the ending of the name.
fn video_data_url(data: &str, mime: &str, name: &str) -> String {
    if data.starts_with("data:video/") {
        return data.to_string();
    }
    let Some(at) = data.find(";base64,") else {
        return data.to_string();
    };
    let kind = if mime.starts_with("video/") { mime } else { mime_of(name) };
    let kind = if kind.starts_with("video/") { kind } else { "video/mp4" };
    format!("data:{kind}{}", &data[at..])
}

// The text of a tool result, with the images attached to the same message after it. A tool
// that opened an image gives the text of its result here and the image itself as a part, so
// that the model is shown the image and not a run of base64 written out in text. Without the
// switch for images, or without an image on the message, these are the plain text, as they were
// before the tool of images came.
pub fn parts_at(
    place: &Path,
    words: &str,
    attachments: &[store::Attachment],
    vision_on: bool,
) -> Value {
    let pictures: Vec<&store::Attachment> = attachments.iter().filter(|one| one.image).collect();
    if !vision_on || pictures.is_empty() {
        return json!(words);
    }
    let mut parts = vec![json!({ "type": "text", "text": words })];
    for one in pictures {
        match read_at(place, &one.id) {
            Some(record) if !record.data.is_empty() => parts.push(json!({
                "type": "image_url",
                "image_url": { "url": record.data },
            })),
            _ => parts.push(json!({
                "type": "text",
                "text": format!(
                    "The image named {} was missing when the model was asked again.",
                    one.name
                )
            })),
        }
    }
    Value::Array(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The records of the attachments are in a directory of the chat that holds them, so a test
    // makes a place of its own to keep them in. Each test has a folder no other test checks,
    // for the tests run together.
    fn test_shelf() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let place = std::env::temp_dir().join(format!("atnatter-attach-test-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&place);
        fs::create_dir_all(&place).expect("a test place for the records can be made");
        place
    }

    fn incoming(name: &str, mime: &str, data: &str, text: &str) -> Incoming {
        Incoming {
            name: name.to_string(),
            mime: mime.to_string(),
            data: data.to_string(),
            text: text.to_string(),
        }
    }

    // The words that come with an image (where in the original a crop was cut from) are kept with it and go to the model beside it.
    #[test]
    fn the_note_of_an_image_goes_to_the_model_with_the_image() {
        let place = test_shelf();
        let saved = save_at(
            &place,
            &[
                incoming("crop.png", "image/png", "data:image/png;base64,AAA=", "Cropped from \"a.png\": x 1 to 5, y 2 to 6."),
                incoming("plain.png", "image/png", "data:image/png;base64,AAA=", ""),
            ],
        );
        let sent = content_with(&place, "look", &saved, Sight { pictures: true, ..Sight::default() }).to_string();
        assert!(sent.contains("Note from the user: Cropped from"), "{sent}");
        assert!(sent.contains("x 1 to 5, y 2 to 6"));
        assert!(sent.contains("named plain.png:"), "an image with no note is introduced as before: {sent}");
        let _ = fs::remove_dir_all(&place);
    }

    // The image type is known from the type of the file, and from the ending when the type
    // reports nothing. A web image is text, and the ending of an image alone does not make a
    // text file an image.
    #[test]
    fn a_picture_is_known_from_its_kind_or_its_ending() {
        assert!(is_image("image/png", "photo"));
        assert!(is_image("", "photo.PNG"));
        assert!(is_image("application/octet-stream", "shot.jpeg"));
        assert!(!is_image("image/svg+xml", "drawing.svg"));
        assert!(!is_image("text/plain", "notes.txt"));
        assert!(!is_image("application/json", "data.json"));
    }

    // A template, a file of a tool and a file with no ending are text files all the same: the ending
    // is known for the common ones, and the content tells the rest, so the model is given the words
    // and not the name alone.
    #[test]
    fn a_file_of_unknown_ending_is_text_when_its_content_is_text() {
        assert!(is_text("", "chat_template.jinja"));
        assert!(is_text("application/octet-stream", "layout.j2"));
        assert!(looks_like_text("{%- if messages -%}\n  hello ünïcode\n{%- endif -%}\n".as_bytes()));
        assert!(looks_like_text("Makefile\ttabs and\r\nlines".as_bytes()));
        assert!(!looks_like_text(&[]));
        assert!(!looks_like_text(&[0x25, 0x50, 0x44, 0x46, 0x00, 0x01]));
        assert!(!looks_like_text(&[0xff, 0xfe, 0x41, 0x42]));
        assert!(!looks_like_text(&[1, 2, 3, 4, 5, 6, 7, 8, 65, 66]));
        // What the page or the window read as text goes to the model in full, whatever the ending.
        let place = test_shelf();
        let made = save_at(
            &place,
            &[incoming("notes.weird", "application/octet-stream", "", "line one\nline two")],
        );
        let value = content_at(&place, "look", &made, false);
        let all = value.to_string();
        assert!(all.contains("a text file, given in full below"), "{all}");
        assert!(all.contains("line one"), "{all}");
        assert!(all.contains("The text of attachment 1, named notes.weird"), "{all}");
        let _ = fs::remove_dir_all(&place);
    }

    // A text file is known from its type, or from its ending when the type reports nothing.
    #[test]
    fn a_file_of_words_is_known_from_its_kind_or_its_ending() {
        assert!(is_text("text/plain", "notes"));
        assert!(is_text("application/json", "data"));
        assert!(is_text("image/svg+xml", "drawing.svg"));
        assert!(is_text("", "main.rs"));
        assert!(is_text("application/octet-stream", "cargo.toml"));
        assert!(!is_text("", "photo.png"));
        assert!(!is_text("application/pdf", "paper.pdf"));
    }

    // A name keeps its ending, loses its path, and loses the characters that no file name
    // should hold.
    #[test]
    fn a_name_keeps_its_ending_and_loses_its_road() {
        assert_eq!(tidy_name("/home/user/notes.txt"), "notes.txt");
        assert_eq!(tidy_name("C:\\temp\\photo.jpg"), "photo.jpg");
        assert_eq!(tidy_name("bad\u{0}name.md"), "badname.md");
        assert_eq!(tidy_name("   spaced.txt   "), "spaced.txt");
        let long = "a".repeat(400);
        assert_eq!(tidy_name(&long).chars().count(), MAX_NAME_CHARS);
    }

    // The send call gives its attachments in order. An entry with no name is dropped, and
    // nothing past the ceiling is kept.
    #[test]
    fn the_send_call_gives_its_attachments_in_order() {
        let body = json!([
            { "name": "first.png", "mime": "image/png", "data": "data:image/png;base64,AAA=" },
            { "name": "", "mime": "text/plain", "text": "no name, so nothing" },
            { "name": "second.txt", "mime": "text/plain", "text": "the text" },
        ]);
        let made = parse_incoming(body);
        assert_eq!(made.len(), 2);
        assert_eq!(made[0].name, "first.png");
        assert_eq!(made[1].name, "second.txt");
        assert_eq!(made[1].text, "the text");
        // A file of any size is kept, for there is no ceiling on the size of a file the user
        // hangs on a message.
        let big = json!([{ "name": "big.txt", "mime": "text/plain", "text": "x".repeat(MAX_TEXT_CHARS + 1) }]);
        let kept_big = parse_incoming(big);
        assert_eq!(kept_big.len(), 1);
        assert_eq!(kept_big[0].name, "big.txt");
        assert_eq!(kept_big[0].text.chars().count(), MAX_TEXT_CHARS + 1);
    }

    // With no attachments the message is sent exactly as it did before this part of the program
    // existed.
    #[test]
    fn a_message_without_attachments_sends_plain_words() {
        let made = content_at(Path::new("."), "Hello there", &[], true);
        assert_eq!(made, json!("Hello there"));
    }

    // The text that go out name every attachment by its number and its whole file name, count
    // the images apart from the files of text, and keep the images in the order of the list.
    #[test]
    fn the_attachments_stand_numbered_in_the_order_they_came() {
        let _guard = config::test_turn();
        let shelf = test_shelf();
        let files = vec![
            incoming("photo.png", "image/png", "data:image/png;base64,AAA=", ""),
            incoming("notes.txt", "text/plain", "", "the words of the note"),
            incoming("tool.zip", "application/zip", "", ""),
        ];
        let kept = save_at(&shelf, &files);
        assert_eq!(kept.len(), 3);
        assert!(kept[0].image);
        assert!(!kept[1].image);

        let made = content_at(&shelf, "Look at these", &kept, true);
        let parts = made.as_array().expect("the content is a list of parts");
        let lead = parts[0].get("text").unwrap().as_str().unwrap();
        assert!(lead.starts_with("Look at these"));
        assert!(lead.contains("1. photo.png (an image, image number 1)"));
        assert!(lead.contains("2. notes.txt (a text file, given in full below)"));
        assert!(lead.contains("3. tool.zip (a file that cannot be read here"));
        // The text of the text file go out under their number and name.
        let words = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .find(|t| t.starts_with("The text of attachment 2"))
            .expect("the text of the second attachment");
        assert!(words.contains("named notes.txt"));
        assert!(words.contains("the words of the note"));
        // The image is sent as an image part, with its number named just before it.
        let image_at = parts
            .iter()
            .position(|p| p.get("type").and_then(|t| t.as_str()) == Some("image_url"))
            .expect("the picture goes out");
        let before = parts[image_at - 1].get("text").unwrap().as_str().unwrap();
        assert!(before.contains("image number 1"));
        assert!(before.contains("photo.png"));
        let url = parts[image_at]["image_url"]["url"].as_str().unwrap();
        assert_eq!(url, "data:image/png;base64,AAA=");
        // The file of neither type remains by name only, and requests no part of its own.
        assert_eq!(
            parts
                .iter()
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("image_url"))
                .count(),
            1
        );

        remove_at(&shelf, &kept.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
    }

    // A document of a form that keeps its text hidden is read once, when its record is written,
    // and its text then go out with the message as the text of a text file does. A page of no
    // text reports what it is, and a file of a form the program cannot read reports that too.
    #[test]
    fn a_document_goes_out_with_the_words_read_out_of_it() {
        let _guard = config::test_turn();
        let shelf = test_shelf();
        let page = b"BT /F1 12 Tf 10 700 Td (The plan of the work) Tj 0 -14 Td (and its second line) Tj ET";
        let made = format!("%PDF-1.4\n1 0 obj\n<< /Length {} >>\nstream\n", page.len());
        let mut bytes: Vec<u8> = made.into_bytes();
        bytes.extend_from_slice(page);
        bytes.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        let url = format!("data:application/pdf;base64,{}", crate::util::b64(&bytes));
        let kept = save_at(
            &shelf,
            &[incoming("plan.pdf", "application/pdf", &url, "")],
        );
        assert_eq!(kept.len(), 1);
        assert!(!kept[0].image, "a document is no picture");
        let record = read_at(&shelf, &kept[0].id).expect("the record was written");
        assert!(
            record.text.contains("The plan of the work"),
            "the text of the page was not extracted from it: {}",
            record.text
        );
        let made = content_at(&shelf, "Read my plan", &kept, true);
        let parts = made.as_array().expect("the content is a list of parts");
        let list = parts[0].get("text").unwrap().as_str().unwrap();
        assert!(
            list.contains("1. plan.pdf (a document, given in full below)"),
            "{}",
            list
        );
        let words = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .find(|t| t.starts_with("The text of attachment 1"))
            .expect("the words of the document go out");
        assert!(words.contains("and its second line"), "{}", words);
        remove_at(&shelf, &kept.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
        let _ = fs::remove_dir_all(&shelf);
    }

    // A page whose text is an image of text is informed as such, in the list of the
    // attachments, and carries no part of its own.
    #[test]
    fn a_page_of_no_words_says_what_it_is() {
        let _guard = config::test_turn();
        let shelf = test_shelf();
        let page = b"q 1 0 0 1 0 0 cm /Im0 Do Q";
        let made = format!("%PDF-1.4\n1 0 obj\n<< /Length {} >>\nstream\n", page.len());
        let mut bytes: Vec<u8> = made.into_bytes();
        bytes.extend_from_slice(page);
        bytes.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        let url = format!("data:application/pdf;base64,{}", crate::util::b64(&bytes));
        let kept = save_at(
            &shelf,
            &[
                incoming("scan.pdf", "application/pdf", &url, ""),
                incoming("kit.zip", "application/zip", "", ""),
            ],
        );
        let made = content_at(&shelf, "The scan", &kept, true);
        let parts = made.as_array().expect("the content is a list of parts");
        let list = parts[0].get("text").unwrap().as_str().unwrap();
        assert!(list.contains(NO_WORDS_NOTE), "{}", list);
        assert!(
            list.contains("2. kit.zip (a file that cannot be read here"),
            "{}",
            list
        );
        assert_eq!(
            parts
                .iter()
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("text"))
                .count(),
            1,
            "a page of no text requests no part of its own"
        );
        remove_at(&shelf, &kept.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
        let _ = fs::remove_dir_all(&shelf);
    }

    // Two images take two numbers in the order the user attached them. With the vision switch
    // off, no image is sent, and the list reports why.
    #[test]
    fn pictures_keep_their_order_and_their_names() {
        let _guard = config::test_turn();
        let shelf = test_shelf();
        let files = vec![
            incoming("cat.png", "image/png", "data:image/png;base64,CAT", ""),
            incoming("dog.png", "image/png", "data:image/png;base64,DOG", ""),
        ];
        let kept = save_at(&shelf, &files);
        let made = content_at(&shelf, "Which one barks?", &kept, true);
        let parts = made.as_array().unwrap();
        let urls: Vec<&str> = parts
            .iter()
            .filter_map(|p| p.get("image_url").and_then(|u| u.get("url")))
            .filter_map(|u| u.as_str())
            .collect();
        assert_eq!(urls, vec!["data:image/png;base64,CAT", "data:image/png;base64,DOG"]);
        let lead = parts[0].get("text").unwrap().as_str().unwrap();
        assert!(lead.contains("image number 1"));
        assert!(lead.contains("image number 2"));

        let off = content_at(&shelf, "Which one barks?", &kept, false);
        let parts = off.as_array().unwrap();
        assert!(!parts
            .iter()
            .any(|p| p.get("type").and_then(|t| t.as_str()) == Some("image_url")));
        let lead = parts[0].get("text").unwrap().as_str().unwrap();
        assert!(lead.contains("vision is off"));

        remove_at(&shelf, &kept.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
    }

    // The record of an attachment reads back as it was written, and an id that is not an id
    // opens nothing.
    #[test]
    fn a_record_reads_back_and_a_strange_id_opens_nothing() {
        let _guard = config::test_turn();
        let shelf = test_shelf();
        let files = vec![incoming("note.md", "text/markdown", "", "# Header")];
        let kept = save_at(&shelf, &files);
        let made = read_at(&shelf, &kept[0].id).expect("the record reads back");
        assert_eq!(made.name, "note.md");
        assert_eq!(made.text, "# Header");
        assert!(read_at(&shelf, "").is_none());
        assert!(read_at(&shelf, "../../etc/passwd").is_none());
        remove_at(&shelf, &kept.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
        assert!(read_at(&shelf, &kept[0].id).is_none());
    }

    // The records are in a directory of the working directory of the chat, under the name
    // `.attachments`, so a chat and its files are found together.
    #[test]
    fn the_records_stand_in_a_folder_of_the_room_of_the_chat() {
        let room = test_shelf();
        let folder = shelf(&room);
        assert_eq!(folder.file_name().and_then(|n| n.to_str()), Some(".attachments"));
        let files = vec![incoming("note.md", "text/markdown", "", "words")];
        let kept = save_at(&folder, &files);
        assert_eq!(kept.len(), 1, "the record was written");
        assert!(record_path(&folder, &kept[0].id).is_file(), "it stands in the folder");
        assert!(read_at(&folder, &kept[0].id).is_some());
        remove_at(&folder, &[kept[0].id.clone()]);
        let _ = fs::remove_dir_all(&room);
    }

    // A run of the program that kept the records in one flat folder moves them into the work
    // directory of the chat that carries them. A record that is not requested, and one that is
    // in the new place already, stay put.
    #[test]
    fn the_records_of_an_older_run_move_into_the_room_of_the_chat() {
        let rooms = test_shelf();
        let old = rooms.join("of-old-run");
        let room = rooms.join("the-chat");
        let folder = shelf(&room);
        fs::create_dir_all(&old).expect("the old folder can be made");
        let files = vec![
            incoming("a.txt", "text/plain", "", "one"),
            incoming("b.txt", "text/plain", "", "two"),
        ];
        let kept = save_at(&folder, &files);
        let now = record_path(&folder, &kept[0].id);
        let was = record_path(&old, &kept[0].id);
        fs::rename(&now, &was).expect("a record goes back to the old folder");
        let ids = vec![kept[0].id.clone(), kept[1].id.clone()];
        assert_eq!(move_from(&old, &folder, &ids), 1, "one record moved");
        assert!(now.is_file(), "the record is with the chat now");
        assert!(!was.exists(), "the old folder holds it no longer");
        assert!(read_at(&folder, &kept[0].id).is_some());
        assert_eq!(move_from(&old, &folder, &ids), 0, "nothing left to move");
        let _ = fs::remove_dir_all(&rooms);
    }

    // When the chat that holds a record is not known, the spaces of the chats are walked,
    // and only the record that was requested is opened.
    #[test]
    fn a_record_is_found_by_walking_the_rooms() {
        let rooms = test_shelf();
        let chat = rooms.join("chat-one");
        let files = vec![incoming("found.txt", "text/plain", "", "here")];
        let kept = save_at(&shelf(&chat), &files);
        let made = find_in(std::slice::from_ref(&rooms), &kept[0].id).expect("the record is found");
        assert_eq!(made.name, "found.txt");
        assert!(find_in(std::slice::from_ref(&rooms), "0000000000").is_none());
        assert!(find_in(std::slice::from_ref(&rooms), "../outside").is_none());
        let _ = fs::remove_dir_all(&rooms);
    }

    // A place on the disk carries no type of its own, so the window is given one from the
    // ending of the name, and the three types of block follow.
    #[test]
    fn a_place_on_disk_is_named_by_its_ending() {
        assert_eq!(mime_of("photo.png"), "image/png");
        assert_eq!(mime_of("photo.JPG"), "image/jpeg");
        assert_eq!(mime_of("notes.md"), "text/markdown");
        assert_eq!(mime_of("no-ending"), "application/octet-stream");
        // A document of a form that keeps its text hidden is named by its ending, and remains
        // as a file of its own: the reading of it is the work of the program, not of the page.
        assert_eq!(mime_of("plan.pdf"), "application/pdf");
        assert_eq!(mime_of("notes.rtf"), "application/rtf");
        assert_eq!(kind_of("plan.pdf", mime_of("plan.pdf")), "file");
        assert_eq!(kind_of("notes.rtf", mime_of("notes.rtf")), "file");
        assert_eq!(kind_of("photo.png", mime_of("photo.png")), "image");
        assert_eq!(kind_of("notes.md", mime_of("notes.md")), "text");
        assert_eq!(kind_of("model.bin", mime_of("model.bin")), "file");
        // A type of its own outranks the ending, for the computer that handed the file over
        // knows better than a name.
        assert_eq!(kind_of("copy", "image/png"), "image");
    }

    // A video is known from its type, or from its ending when the type reports nothing, and is
    // never taken for an image or a file of words.
    #[test]
    fn a_video_is_known_from_its_kind_or_its_ending() {
        assert!(is_video("video/webm", "clip"));
        assert!(is_video("", "clip.MP4"));
        assert!(is_video("application/octet-stream", "holiday.mkv"));
        assert!(!is_video("image/gif", "loop.gif"));
        assert!(!is_video("text/plain", "clip.mp4"));
        assert!(!is_video("", "notes.txt"));
        assert_eq!(kind_of("video.webm", mime_of("video.webm")), "video");
        assert_eq!(mime_of("video.webm"), "video/webm");
        assert!(!is_image("video/webm", "video.webm"));
        assert!(!is_text("video/webm", "video.webm"));
    }

    // A video goes to a model that can watch one as a `video_url` part with its own line of text
    // before it, numbered apart from the images, and to a model that cannot as its name alone with
    // a plain statement that it was not watched.
    #[test]
    fn a_video_is_sent_as_a_video_to_a_model_that_can_watch_and_by_name_to_the_rest() {
        let place = test_shelf();
        let files = vec![
            incoming("first.png", "image/png", "data:image/png;base64,AAA=", ""),
            incoming("video.webm", "video/webm", "data:video/webm;base64,GkXf", ""),
            incoming("odd.mp4", "", "data:application/octet-stream;base64,AAAA", ""),
        ];
        let kept = save_at(&place, &files);
        assert_eq!(kept.len(), 3);
        assert!(!kept[0].video && kept[1].video && kept[2].video);
        assert!(!kept[1].image);

        let watched = content_with(&place, "what happens?", &kept, Sight { pictures: true, videos: true, ..Sight::default() });
        let parts = watched.as_array().expect("a list of parts");
        let lead = parts[0]["text"].as_str().unwrap();
        assert!(lead.contains("1. first.png (an image, image number 1)"), "{lead}");
        assert!(lead.contains("2. video.webm (a video, video number 1)"), "{lead}");
        assert!(lead.contains("3. odd.mp4 (a video, video number 2)"), "{lead}");
        let films: Vec<&Value> = parts.iter().filter(|p| p["type"] == "video_url").collect();
        assert_eq!(films.len(), 2);
        assert_eq!(films[0]["video_url"]["url"], "data:video/webm;base64,GkXf");
        // A type the server would refuse is put right from the ending of the name.
        assert_eq!(films[1]["video_url"]["url"], "data:video/mp4;base64,AAAA");
        let at = parts.iter().position(|p| p["type"] == "video_url").unwrap();
        assert!(parts[at - 1]["text"].as_str().unwrap().contains("Here is video number 1, attachment 2 named video.webm"));

        // A model that sees pictures but cannot watch: named, not sent, and not claimed.
        let named = content_with(&place, "what happens?", &kept, Sight { pictures: true, ..Sight::default() });
        let parts = named.as_array().unwrap();
        assert!(parts.iter().all(|p| p["type"] != "video_url"));
        let lead = parts[0]["text"].as_str().unwrap();
        assert!(lead.contains("2. video.webm (a video, which this model cannot watch here"), "{lead}");
        // A model with the tool for it is told how to look at the frames, unless there is nothing to take them out of.
        let framed = content_with(&place, "what happens?", &kept, Sight { pictures: true, videos: false, frames: true, films: true });
        let lead = framed[0]["text"].as_str().unwrap();
        assert!(lead.contains("2. video.webm (a video, which is not shown here: to look at its frames, call view_video"), "{lead}");
        assert!(lead.contains("1. first.png (an image, image number 1)"), "{lead}");
        assert!(framed.as_array().unwrap().iter().all(|p| p["type"] != "video_url"));
        // The older entry point never sends one.
        let older = content_at(&place, "x", &kept, true);
        assert!(older.to_string().find("video_url").is_none());
        let _ = fs::remove_dir_all(&place);
    }

    // A video that was not kept (too big, or the record is gone) is said to be missing when the
    // model is to watch it, rather than skipped without a word.
    #[test]
    fn a_video_that_was_not_kept_is_reported_to_the_model() {
        let place = test_shelf();
        let kept = save_at(&place, &[incoming("big.mp4", "video/mp4", "", "")]);
        let said = content_with(&place, "", &kept, Sight { pictures: true, videos: true, ..Sight::default() });
        let text = said.to_string();
        assert!(text.contains("could not be shown"), "{text}");
        assert!(!text.contains("video_url"));
        let _ = fs::remove_dir_all(&place);
    }
}

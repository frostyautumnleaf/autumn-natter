// The window the chat has for looking at one file whole, and what it may read.
//
// The model no longer has a tool of its own to put a file in this window: it offers files with
// `offer_files`, and a click on such a block opens this window over the file. Blocks that older
// chats hold from the tool that was removed keep their button, so they open the same window.
//
// Only the types the window can really show are let through: text, an image, a drawing of
// lines, a page of html, and a document of pages. An archive is refused, for a window of the
// chat is not a folder, and a type nothing knows is refused too.
//
// The window reads the file again when the user opens it, so what is shown is on the computer
// at that moment. The bytes are never kept in the text of the conversation.
//
// The path of a file follows the state of the sandbox, as the file tools do: while the sandbox
// remains only the working directory of the chat is opened, and with the sandbox off a file of the
// computer may be shown.

use serde::{Deserialize, Serialize};
use std::path::Path;

// The name the removed tool had. Chats written while it existed still hold calls under this
// name, so the heading of such a call is still known.
pub const NAME: &str = "display_files";

// The greatest file the window reads. A file above this is named and refused: the window is for
// reading a page, and a file of that size is taken with the proposal tool instead.
pub const GREATEST_FILE: u64 = 8 * 1024 * 1024;

// The types of file the window shows, as an image of a drawing of lines.
const PICTURE_ENDINGS: &str = "png jpg jpeg gif webp bmp ico avif";
const VECTOR_ENDINGS: &str = "svg";
// The films a webview plays by itself.
const VIDEO_ENDINGS: &str = "mp4 webm mov m4v ogv";
// A film is read up to the size one block of a download may carry.
const GREATEST_VIDEO: u64 = 64 * 1024 * 1024;
const PAGE_ENDINGS: &str = "html htm xhtml";
const DOCUMENT_ENDINGS: &str = "pdf";
const WORDS_ENDINGS: &str = "txt text md markdown mdx rst adoc asciidoc org tex bib csv tsv \
                             json jsonl yaml yml toml xml ini conf cfg env css scss less js mjs \
                             cjs ts tsx jsx rs py pyi c h cpp hpp cc hh go java kt kts scala \
                             swift rb php pl pm lua r dart vue svelte sql sh bash zsh fish diff \
                             patch po pot srt vtt log";

// How one file is shown: "text", "image", "vector", "page", "document", or nothing at all when
// the window has no way of showing that type. The word goes to the page with the file, so the
// page does not keep a list of its own.
pub fn shape(extension: &str) -> &'static str {
    let tail = extension.to_ascii_lowercase();
    let tail = tail.trim_start_matches('.');
    if tail.is_empty() {
        return "";
    }
    if has(PICTURE_ENDINGS, tail) {
        return "picture";
    }
    if has(VECTOR_ENDINGS, tail) {
        return "vector";
    }
    if has(VIDEO_ENDINGS, tail) {
        return "video";
    }
    if has(PAGE_ENDINGS, tail) {
        return "page";
    }
    if has(DOCUMENT_ENDINGS, tail) {
        return "document";
    }
    if has(WORDS_ENDINGS, tail) {
        return "words";
    }
    ""
}

// True when the window has a way of showing this type of file.
pub fn displayable(extension: &str) -> bool {
    !shape(extension).is_empty()
}

fn has(list: &str, tail: &str) -> bool {
    list.split(' ').any(|one| one == tail)
}

// One file of one call. The record of the message holds these, so the block is drawn again when
// the chat is opened another day, and in the page of the remote mode. `path` is the name the
// window asks the program for, and `shape` is how the window shows that file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shown {
    pub name: String,
    pub extension: String,
    pub shape: String,
    pub path: String,
    pub size: u64,
}

// The path of a file, read as the file tools read a name. While the sandbox is on, the working
// directory of the chat is the only place opened; with the sandbox off, a name of this computer
// is taken as it is given.
fn place_of(workdir: &Path, asked: &str, sandbox: bool) -> Option<std::path::PathBuf> {
    crate::editfile::place_kept(workdir, asked, sandbox)
        .ok()
        .filter(|place| place.is_file())
}

// The bytes of one file of a block, for the window. The name is read the same way the tool read
// it, and the same rule of the space lies over it: while the sandbox remains only the
// working directory of the chat is opened, and with the sandbox off a name of the computer is taken as
// it is given. A type the window does not show is refused here too, so a name cannot be used to
// read a file the tool would not show.
pub fn bytes_of(
    workdir: &Path,
    asked: &str,
    sandbox: bool,
) -> Option<(String, String, Vec<u8>)> {
    let place = place_of(workdir, asked, sandbox)?;
    let name = place.file_name()?.to_string_lossy().to_string();
    let (_, tail) = crate::download::split_name(&name);
    if !displayable(&tail) {
        return None;
    }
    let size = std::fs::metadata(&place).map(|m| m.len()).unwrap_or(0);
    let most = if shape(&tail) == "video" { GREATEST_VIDEO } else { GREATEST_FILE };
    if size > most {
        return None;
    }
    let bytes = std::fs::read(&place).ok()?;
    Some((name, crate::download::mime(&tail).to_string(), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room_of(name: &str) -> std::path::PathBuf {
        let place = std::env::temp_dir().join(format!(
            "autumn-natter-display-{}-{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).expect("the directory of the test could not be made");
        place
    }

    // The window shows five types and nothing else. An archive and a type nothing knows are
    // turned away, which is what the tool reports the model.
    #[test]
    fn the_kinds_of_the_window_are_known() {
        assert_eq!(shape("md"), "words");
        assert_eq!(shape("rs"), "words");
        assert_eq!(shape("png"), "picture");
        assert_eq!(shape("svg"), "vector");
        assert_eq!(shape("MP4"), "video");
        assert_eq!(shape("webm"), "video");
        assert_eq!(shape("mkv"), "");
        assert_eq!(shape("html"), "page");
        assert_eq!(shape("pdf"), "document");
        assert_eq!(shape("zip"), "");
        assert_eq!(shape("tar"), "");
        assert_eq!(shape(""), "");
        assert!(displayable("MD"), "a tail is asked without its case");
        assert!(!displayable("zip"));
    }

    // The window requests the bytes by the name the block carries, and the same rule of the
    // space lies over the asking. A type the window does not show is refused there too.
    #[test]
    fn the_bytes_of_a_block_come_by_the_name_of_the_block() {
        let room = room_of("bytes");
        std::fs::write(room.join("read.txt"), "the words").expect("the file was written");
        std::fs::write(room.join("book.zip"), "no").expect("the archive was written");
        let made = bytes_of(&room, "read.txt", true).expect("the words of the file");
        assert_eq!(made.0, "read.txt");
        assert_eq!(made.2, b"the words".to_vec());
        assert!(bytes_of(&room, "book.zip", true).is_none(), "an archive was read");
        assert!(bytes_of(&room, "../gone.me", true).is_none());
        let _ = std::fs::remove_dir_all(&room);
    }

    // A film is read up to the size of one block of a download, where a page of words stops at 8 MiB.
    #[test]
    fn a_film_is_shown_up_to_the_size_of_a_download() {
        let room = room_of("film");
        let film = vec![7u8; 9 * 1024 * 1024];
        std::fs::write(room.join("clip.mp4"), &film).expect("the film was written");
        std::fs::write(room.join("big.txt"), &film).expect("the text was written");
        let made = bytes_of(&room, "clip.mp4", true).expect("the film");
        assert_eq!((made.0.as_str(), made.1.as_str(), made.2.len()), ("clip.mp4", "video/mp4", film.len()));
        assert!(bytes_of(&room, "big.txt", true).is_none(), "words above 8 MiB were read");
        let _ = std::fs::remove_dir_all(&room);
    }
}

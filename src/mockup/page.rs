//! The page of a board, from the file the model wrote to what is shown.
//!
//! The file on the disk stays as the model wrote it, so it opens in any browser and can be edited by
//! hand. What goes into the frame of the canvas is made from it each time: the pictures, fonts,
//! styles and scripts beside it are put into the page itself, for a frame with no origin of its own
//! reads no files, and a small script (`frame.js`) lets the canvas speak with the page.
//!
//! A page of the canvas is opened without the user asking for it, so it reaches nothing on the web
//! but the fonts of Google: a picture taken from an address would carry whatever the address holds
//! out of the computer.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::util;

const FRAME: &str = include_str!("frame.js");

// What a page may load. The scripts are the ones in it.
pub const RULES: &str = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' data: blob:; style-src 'unsafe-inline' data: https://fonts.googleapis.com; font-src data: https://fonts.gstatic.com; img-src data: blob:; media-src data: blob:; connect-src data: blob:; worker-src blob:; form-action 'none'; base-uri 'none'";

const FONT_HOSTS: [&str; 2] = ["fonts.googleapis.com", "fonts.gstatic.com"];

// The files a page may take in, with the types of their bytes.
const KINDS: [(&str, &str); 23] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("bmp", "image/bmp"),
    ("woff2", "font/woff2"),
    ("woff", "font/woff"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("ogg", "audio/ogg"),
    ("wav", "audio/wav"),
    ("css", "text/css"),
    ("js", "text/javascript"),
    ("mjs", "text/javascript"),
    ("json", "application/json"),
];

// The most bytes one page takes in. A page is carried whole to the window, and again after a change.
const MOST_TAKEN: usize = 32 * 1024 * 1024;

fn ending_of(name: &str) -> Option<&'static (&'static str, &'static str)> {
    let end = name.rsplit_once('.')?.1.to_ascii_lowercase();
    KINDS.iter().find(|(one, _)| *one == end)
}

pub fn is_code(name: &str) -> bool {
    matches!(ending_of(name), Some(("css" | "js" | "mjs", _)))
}

/// The name of a file in the text of a page. `direct` is one the page loads by itself: `src=`, `href=`, `poster=` and `url(`.
/// Another is a string of a script that may be a file or only read like one.
#[derive(Debug, PartialEq)]
struct Named {
    from: usize,
    to: usize,
    direct: bool,
}

// Where the text before a name says that the page loads it, and by which word.
fn loaded_by(before: &str) -> Option<&'static str> {
    let before = before.trim_end();
    if before.len() >= 4 && before.is_char_boundary(before.len() - 4) && before[before.len() - 4..].eq_ignore_ascii_case("url(") {
        return Some("url");
    }
    let word = before.strip_suffix('=')?.trim_end().to_ascii_lowercase();
    ["src", "href", "poster"].into_iter().find(|one| word.ends_with(one))
}

// Every name of a file in the text, in order.
fn names_in(text: &str) -> Vec<Named> {
    let mut found: Vec<Named> = Vec::new();
    for (dot, _) in text.match_indices('.') {
        if found.last().is_some_and(|one| dot < one.to) {
            continue;
        }
        let rest = &text[dot + 1..];
        let end = rest.find(|one: char| !one.is_ascii_alphanumeric()).unwrap_or(rest.len());
        if !(2..=5).contains(&end) || ending_of(&text[dot..dot + 1 + end]).is_none() {
            continue;
        }
        let to = dot + 1 + end;
        let Some((at, open)) = text[..dot].char_indices().rev().take(300).find(|(_, one)| matches!(one, '"' | '\'' | '`' | '(' | '=' | '<' | '>' | '\n')) else {
            continue;
        };
        let from = at + open.len_utf8();
        let name = &text[from..to];
        let after = text[to..].chars().next();
        let closed = match open {
            '"' | '\'' | '`' => after == Some(open) || matches!(after, Some('?' | '#')),
            '(' => matches!(after, Some(')' | '?' | '#' | ' ')),
            '=' => matches!(after, Some('>' | ' ' | '/' | '\n')) && !name.contains(char::is_whitespace),
            _ => false,
        };
        if !closed || name.is_empty() || name.contains("${") || name.contains("://") || name.starts_with("//") || name.starts_with("data:") {
            continue;
        }
        let before = if matches!(open, '(' | '=') { &text[..from] } else { &text[..at] };
        let direct = loaded_by(before).is_some();
        if !direct && (open == '(' || open == '=' || !name.contains('/') || is_code(name)) {
            continue;
        }
        found.push(Named { from, to, direct });
    }
    found
}

/// What a page asked of the web that it will not get, by address.
pub fn from_the_web(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("http") {
        let rest = &text[at..];
        let Some(address) = rest.strip_prefix("https://").or_else(|| rest.strip_prefix("http://")) else { continue };
        let quoted = text[..at].trim_end_matches(['"', '\'', '`']);
        let word = loaded_by(quoted);
        let imported = quoted.trim_end().ends_with("@import") || quoted.trim_end().ends_with("from");
        if word.is_none() && !imported {
            continue;
        }
        // A link the user may press is not something the page loads.
        if word == Some("href") {
            let tag = text[..at].rfind('<').map_or("", |open| &text[open..at]).to_ascii_lowercase();
            if !tag.starts_with("<link") || tag.contains("preconnect") {
                continue;
            }
        }
        let host = address.split(['/', '"', '\'', ')', '?']).next().unwrap_or_default();
        if FONT_HOSTS.contains(&host) {
            continue;
        }
        let end = rest.find(|one: char| one.is_whitespace() || matches!(one, '"' | '\'' | '`' | ')' | '>' | '<')).unwrap_or(rest.len());
        let shown: String = rest[..end].chars().take(90).collect();
        if !found.contains(&shown) {
            found.push(shown);
        }
    }
    found
}

/// What came of the files a page names: the text with the names they have now, those that were copied
/// beside the page, and those that are nowhere.
#[derive(Debug, Default)]
pub struct Settled {
    pub text: String,
    pub copied: Vec<(String, String)>,
    pub missing: Vec<String>,
}

fn plain(name: &str) -> String {
    let bare = name.replace("&amp;", "&");
    urlencoding::decode(&bare).map(|one| one.into_owned()).unwrap_or(bare)
}

// A file of the design itself, as a page names it.
fn beside(dir: &Path, name: &str) -> Option<PathBuf> {
    super::held(dir, &plain(name))
}

/// Bring the files a page names into the folder of its design, so that the design is whole by itself.
/// `reach` gives the bytes of a file elsewhere: in the working directory, or attached by the user.
pub fn settle(dir: &Path, text: &str, reach: &dyn Fn(&str) -> Option<Vec<u8>>) -> Settled {
    let mut made = Settled::default();
    let mut from = 0;
    for one in names_in(text) {
        made.text.push_str(&text[from..one.from]);
        from = one.to;
        let name = &text[one.from..one.to];
        if beside(dir, name).is_some() {
            made.text.push_str(name);
            continue;
        }
        let asked = plain(name);
        if let Some((_, now)) = made.copied.iter().find(|(was, _)| *was == asked) {
            made.text.push_str(now);
            continue;
        }
        match reach(&asked).and_then(|bytes| keep(dir, &asked, &bytes)) {
            Some(now) => {
                made.text.push_str(&now);
                made.copied.push((asked, now));
            }
            None => {
                made.text.push_str(name);
                if one.direct && !made.missing.contains(&asked) {
                    made.missing.push(asked);
                }
            }
        }
    }
    made.text.push_str(&text[from..]);
    made
}

// Write the bytes of a file into the folder for them, under a name that no other file has.
fn keep(dir: &Path, asked: &str, bytes: &[u8]) -> Option<String> {
    let code = is_code(asked);
    let whole = asked.rsplit(['/', '\\']).next()?;
    let (stem, end) = whole.rsplit_once('.')?;
    let stem: String = stem.chars().map(|one| if one.is_alphanumeric() || matches!(one, '-' | '_') { one } else { '-' }).take(60).collect();
    let stem = if stem.trim_matches('-').is_empty() { String::from("file") } else { stem };
    for number in 1..200 {
        let name = if number == 1 { format!("{stem}.{end}") } else { format!("{stem}-{number}.{end}") };
        let name = if code { name } else { format!("{}/{name}", super::ASSETS) };
        if dir.join(&name).symlink_metadata().is_err() {
            super::put(dir, &name, bytes).ok()?;
        } else if super::get(dir, &name).as_deref() != Some(bytes) {
            continue;
        }
        return Some(name);
    }
    None
}

// The text with every file it names put into it.
fn whole(dir: &Path, text: &str, left: &mut usize, depth: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for one in names_in(text) {
        let name = &text[one.from..one.to];
        let Some(path) = beside(dir, name) else { continue };
        let Ok(mut bytes) = std::fs::read(&path) else { continue };
        let Some((_, kind)) = ending_of(name) else { continue };
        if is_code(name) {
            if depth > 3 {
                continue;
            }
            bytes = whole(dir, &String::from_utf8_lossy(&bytes), left, depth + 1).into_bytes();
        }
        if bytes.len() > *left {
            continue;
        }
        *left -= bytes.len();
        out.push_str(&text[from..one.from]);
        out.push_str(&format!("data:{kind};base64,{}", util::b64(&bytes)));
        from = one.to;
        // What stood behind the name (`?v=2`) belongs to no address of this kind.
        if text[from..].starts_with('?') {
            from += text[from..].find(['"', '\'', '`', ')', '>', ' ', '#']).unwrap_or(0);
        }
    }
    out.push_str(&text[from..]);
    out
}

// The place just behind an opening tag, or nothing when the page has none.
fn behind(low: &str, tag: &str) -> Option<usize> {
    low.match_indices(tag).find_map(|(at, _)| {
        let next = low[at + tag.len()..].chars().next()?;
        (next == '>' || next.is_whitespace()).then(|| at + low[at..].find('>').map_or(tag.len(), |end| end + 1))
    })
}

// Put something at the very start of the head. In front of the doctype it would send the page into
// the old way of laying out.
fn into_head(text: &str, what: &str) -> String {
    let low = text.to_ascii_lowercase();
    let at = behind(&low, "<head").or_else(|| behind(&low, "<html")).or_else(|| behind(&low, "<!doctype"));
    match at {
        Some(at) => format!("{}{what}{}", &text[..at], &text[at..]),
        None => format!("<!doctype html>{what}{text}"),
    }
}

/// How many lines stand before the first line of the model in the page `live` makes, for the line a fault is told with.
pub fn lines_before() -> usize {
    FRAME.trim().matches('\n').count()
}

/// The page of a board as the canvas shows it. `about` is what the script in it is told: the board, the boards beside it and the
/// values of its settings.
pub fn live(dir: &Path, text: &str, about: &Value) -> String {
    let body = whole(dir, text, &mut MOST_TAKEN.clone(), 0);
    let told = about.to_string().replace("</", "<\\/").replace("<!--", "<\\!--");
    into_head(
        &body,
        &format!(
            "<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{RULES}\"><script>({})({told});</script>",
            FRAME.trim().trim_end_matches(';')
        ),
    )
}

/// The page of a board as a file of its own: everything it needs is in it, with the values the user set.
pub fn alone(dir: &Path, text: &str, values: &[(String, String)]) -> String {
    let body = whole(dir, text, &mut MOST_TAKEN.clone(), 0);
    let mut lines = String::new();
    for (name, value) in values {
        let (name, value) = (json!(name), json!(value));
        lines.push_str(&if name.as_str().is_some_and(|one| one.starts_with("--")) {
            format!("r.style.setProperty({name},{value});")
        } else {
            format!("r.setAttribute('data-'+{name},{value});")
        });
    }
    let set = if lines.is_empty() { String::new() } else { format!("<script>{{const r=document.documentElement;{}}}</script>", lines.replace("</", "<\\/")) };
    into_head(&body, &format!("<meta charset=\"utf-8\">{set}"))
}

/// What is wrong with the text of a page as it stands: a part that was never finished.
pub fn unfinished(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    for tag in ["script", "style", "svg"] {
        let opened = low.matches(&format!("<{tag}")).filter(|_| true).count();
        let shut = low.matches(&format!("</{tag}")).count();
        if opened > shut && low.rfind(&format!("<{tag}")) > low.rfind(&format!("</{tag}")) {
            return Some(format!("</{tag}>"));
        }
    }
    (behind(&low, "<html").is_some() && !low.contains("</html")).then(|| String::from("</html>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<(&str, bool)> {
        names_in(text).into_iter().map(|one| (&text[one.from..one.to], one.direct)).collect()
    }

    #[test]
    fn the_files_of_a_page_are_told_from_words_that_read_like_files() {
        assert_eq!(names(r#"<img src="a b.png"><img src='x/y.JPG?v=2'><img src=c.webp><div style="background:url(d.svg)">"#),
            [("a b.png", true), ("x/y.JPG", true), ("c.webp", true), ("d.svg", true)]);
        assert_eq!(names(r#"@font-face{src: url("f.woff2") format('woff2')}"#), [("f.woff2", true)]);
        assert_eq!(names(r#"<link rel="stylesheet" href="a.css"><script src="kit.js"></script>"#), [("a.css", true), ("kit.js", true)]);
        // A list of a script: a path is a file, and a bare name is only a word.
        assert_eq!(names("[{name:'Harbour.png', img:'./harbour.png', code:'src/main.js'}]"), [("./harbour.png", false)]);
        assert_eq!(names("img.src = 'one.png'; pic.src=`${base}/two.png`"), [("one.png", true)]);
        for nothing in ["Open Harbour.png now", r#"<img src="https://x.org/a.png">"#, r#"<img src="data:image/png;base64,AA.png">"#, "a=b.length", "file.jpeg.", "ü.png"] {
            assert_eq!(names(nothing), [], "{nothing}");
        }
    }

    #[test]
    fn what_a_page_wants_of_the_web_is_named_but_for_fonts_and_links() {
        let text = r#"<link rel=preconnect href="https://fonts.gstatic.com"><link href="https://fonts.googleapis.com/css2?family=Inter" rel=stylesheet>
            <script src="https://cdn.tailwindcss.com"></script><a href="https://example.org">x</a><img src='http://pics.org/a.png'>
            <style>@import "https://x.org/a.css"; b{background:url(https://y.org/b.png)}</style><svg xmlns="http://www.w3.org/2000/svg">"#;
        assert_eq!(from_the_web(text), ["https://cdn.tailwindcss.com", "http://pics.org/a.png", "https://x.org/a.css", "https://y.org/b.png"]);
    }

    #[test]
    fn what_is_added_stands_in_the_head_and_never_before_the_doctype() {
        let added = |text: &str| into_head(text, "+");
        assert_eq!(added("<!DOCTYPE html><html lang=en><head>\n<title>"), "<!DOCTYPE html><html lang=en><head>+\n<title>");
        assert_eq!(added("<!doctype html><header>a</header>"), "<!doctype html>+<header>a</header>");
        assert_eq!(added("<html><body>"), "<html>+<body>");
        assert_eq!(added("<b>x</b>"), "<!doctype html>+<b>x</b>");
    }

    #[test]
    fn a_page_that_stops_in_the_middle_is_known() {
        assert_eq!(unfinished("<!doctype html><html><body><script>let a = 1").as_deref(), Some("</script>"));
        assert_eq!(unfinished("<html><body><p>x").as_deref(), Some("</html>"));
        assert_eq!(unfinished("<html><script>'<script'</script><body></body></html>"), None);
        assert_eq!(unfinished("<h1>a</h1>"), None);
    }
}

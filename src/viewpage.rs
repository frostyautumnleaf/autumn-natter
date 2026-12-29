// The tool that shows the model an HTML file as a browser draws it. The page is opened in a headless Firefox of its own by the
// driver beside this file (viewpage.py), which runs as a command of the chat does: under the sandbox when the sandbox is on,
// with the network only when the chat has opened it, and under the clock of the call. The pictures go to the model as those of
// view_images do.
use crate::util::Real;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::editfile;
use crate::tools;
use crate::util;
use crate::viewimage::{Opening, Picture};

pub const NAME: &str = "view_html";

pub(crate) const DRIVER: &str = include_str!("viewpage.py");

const KINDS: [&str; 4] = ["html", "htm", "xhtml", "svg"];

const WIDTH: u64 = 1280;
const HEIGHT: u64 = 800;
const WAIT_MS: u64 = 500;
const MAX_PICTURE_BYTES: usize = 12 * 1024 * 1024;

// The time one look is given when the user set no limit on tool calls, so a page that never comes to rest cannot hold the answer
// for ever.
pub const LONGEST: Duration = Duration::from_secs(90);

pub fn definition(sandbox: bool) -> Value {
    let path_said = if sandbox {
        "The HTML or SVG file, relative to the working directory."
    } else {
        "The HTML or SVG file, relative to the working directory, or by full path."
    };
    let net_said = if sandbox {
        " The sandbox is on: the page loads nothing from the web unless the chat has network access."
    } else {
        ""
    };
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": format!(
                "See an HTML or SVG file as a browser draws it, to check its look and layout. Use this instead of installing or scripting a renderer. The page's scripts run. A short page comes as one picture, a long one as its first four screens; scroll_y or selector shows another part. The result also lists the page size, script errors, console warnings and images that did not load. Needs a model with vision.{}",
                net_said
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": path_said },
                    "selector": { "type": "string", "description": "Show only the first element that matches this CSS selector." },
                    "scroll_y": { "type": "integer", "description": "Show one screen, scrolled this many pixels down." },
                    "full_page": { "type": "boolean", "description": "Show a long page whole in one picture; small text is then hard to read." },
                    "width": { "type": "integer", "description": "Window width in CSS pixels, default 1280; about 390 for a phone." },
                    "height": { "type": "integer", "description": "Window height in CSS pixels, default 800." },
                    "script": { "type": "string", "description": "JavaScript to run before the picture, for example to open a menu or fill in a field." },
                    "wait_ms": { "type": "integer", "description": "Milliseconds to let the page settle, default 500, at most 10000." }
                },
                "required": ["path"]
            }
        }
    })
}

// The file a call names, for the line of its block, read from a call that may not be finished.
pub fn path_of(raw: &str) -> String {
    match serde_json::from_str::<Value>(raw) {
        Ok(call) => call.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
        Err(_) => tools::partial_text(raw.trim_start(), "path"),
    }
}

// A number of the call, which a model may write as text, kept inside its bounds.
fn number(call: &Value, key: &str, least: u64, most: u64) -> Option<u64> {
    let value = call.get(key)?;
    let made = value
        .as_u64()
        .or_else(|| value.as_f64().map(|one| one.max(0.0) as u64))
        .or_else(|| value.as_str().and_then(|one| one.trim().parse().ok()))?;
    Some(made.clamp(least, most))
}

fn text<'a>(call: &'a Value, key: &str) -> Option<&'a str> {
    call.get(key).and_then(Value::as_str).filter(|one| !one.trim().is_empty())
}

pub(crate) fn program(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let usual = [PathBuf::from("/usr/bin"), PathBuf::from("/usr/local/bin")];
    names
        .iter()
        .flat_map(|name| usual.iter().cloned().chain(std::env::split_paths(&path)).map(move |room| room.join(name)))
        .find(|place| place.is_file())
}

fn refused(reason: &str) -> Opening {
    Opening {
        report: tools::Report { ok: false, output: String::from(reason) },
        pictures: Vec::new(),
    }
}

// A folder of one look, removed when the look is over however it ended.
pub(crate) struct Room(pub PathBuf);

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn quoted(place: &Path) -> String {
    format!("'{}'", place.display().to_string().replace('\'', "'\\''"))
}

/// One page as the browser drew it: what the driver says of it, and its pictures.
pub(crate) struct Drawn {
    pub answer: Value,
    pub shots: Vec<Vec<u8>>,
}

/// Draw pages in one browser, one after another. `make` is given a folder that lasts as long as the look does, may write pages
/// into it, and says what to draw: for each page its `page`, `width`, `height` and `wait_ms`, and where wanted `scroll_y`,
/// `full_page`, `selector`, a `script` to run first, and `facts`, the body of a function whose answer comes back.
pub(crate) fn draw(
    workdir: &Path,
    in_room: bool,
    access: tools::Access,
    watch: &util::Watch,
    make: impl FnOnce(&Path) -> std::io::Result<Vec<Value>>,
) -> Result<Vec<Drawn>, String> {
    if !cfg!(unix) {
        return Err(String::from("Viewing HTML files is not available on this system"));
    }
    let (Some(firefox), Some(python)) = (program(&["firefox", "firefox-esr"]), program(&["python3"])) else {
        return Err(String::from("Viewing HTML files needs Firefox and Python 3 to be installed on this computer. Tell the user which is missing rather than building a renderer yourself."));
    };
    // The one place a command of the sandbox may write is the working directory, so the folder of the look is there while the
    // sandbox is on.
    let _ = std::fs::create_dir_all(workdir);
    let workdir = &workdir.real().unwrap_or_else(|_| workdir.to_path_buf());
    let base = if in_room { workdir.join("tmp") } else { std::env::temp_dir() };
    let room = Room(base.join(format!("view_html-{}", crate::store::new_id())));
    let written = std::fs::create_dir_all(&room.0).and_then(|()| make(&room.0)).and_then(|pages| {
        let request = json!({ "firefox": firefox.display().to_string(), "pages": pages });
        std::fs::write(room.0.join("viewpage.py"), DRIVER)?;
        std::fs::write(room.0.join("request.json"), request.to_string())
    });
    if let Err(problem) = written {
        return Err(format!("The page could not be opened: {problem}"));
    }
    let command = format!("{} -I {} {}", quoted(&python), quoted(&room.0.join("viewpage.py")), quoted(&room.0));
    let ran = tools::run_watched(&command, workdir, in_room, access, watch);
    // The driver writes what it has after every page, so those drawn before the time ran out are not lost.
    let answers: Vec<Value> = std::fs::read_to_string(room.0.join("result.json"))
        .ok()
        .and_then(|one| serde_json::from_str(&one).ok())
        .unwrap_or_default();
    if answers.is_empty() {
        let why = if ran.timed_out { String::from("it did not finish in the time of the call") } else { ran.output };
        return Err(format!("The page could not be opened: {}", why.trim()));
    }
    Ok(answers
        .into_iter()
        .map(|answer| {
            let names = answer["shots"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let shots = names.filter_map(|shot| std::fs::read(room.0.join(shot)).ok()).collect();
            Drawn { answer, shots }
        })
        .collect())
}

// Look at one page. `in_room` is whether the sandbox of the chat is on, and `access` what it lets a command reach.
pub fn open(workdir: &Path, raw: &str, vision_on: bool, in_room: bool, access: tools::Access, watch: &util::Watch) -> Opening {
    let call: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let Some(name) = text(&call, "path") else {
        return refused("The call needs the path of an HTML or SVG file");
    };
    if !vision_on {
        return refused(
            "the page cannot be shown, because this model has no vision: turn the vision setting of the model on and put a projector file next to the model",
        );
    }
    let place = match editfile::place_kept(workdir, name, in_room) {
        Ok(made) => made,
        Err(why) => return refused(&why),
    };
    let kind = place.extension().and_then(|one| one.to_str()).unwrap_or("").to_ascii_lowercase();
    if !KINDS.contains(&kind.as_str()) {
        return refused(&format!("'{name}' is not an HTML or SVG file. To look at a picture, use view_images."));
    }
    if !place.is_file() {
        return refused(&format!("There is no file '{name}'"));
    }
    let request = json!({
        "page": place.display().to_string(),
        "width": number(&call, "width", 200, 2560).unwrap_or(WIDTH),
        "height": number(&call, "height", 200, 2000).unwrap_or(HEIGHT),
        "wait_ms": number(&call, "wait_ms", 0, 10_000).unwrap_or(WAIT_MS),
        "scroll_y": number(&call, "scroll_y", 0, 10_000_000),
        "full_page": call.get("full_page").is_some_and(|one| one == &json!(true) || one == &json!("true")),
        "selector": text(&call, "selector"),
        "script": text(&call, "script"),
    });
    let Drawn { answer, shots } = match draw(workdir, in_room, access, watch, |_| Ok(vec![request])).map(|made| made.into_iter().next()) {
        Ok(Some(made)) => made,
        Ok(None) => return refused("The page could not be opened"),
        Err(why) => return refused(&why),
    };
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        return refused(&format!("The page could not be shown: {error}"));
    }
    let label = place.file_name().map(|one| one.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
    let mut pictures = Vec::new();
    for bytes in shots {
        if bytes.len() > MAX_PICTURE_BYTES {
            return refused("The picture of the page is too large to send. Ask for one part of it with selector or scroll_y.");
        }
        pictures.push(Picture {
            name: format!("{}-{}.png", label, pictures.len() + 1),
            mime: String::from("image/png"),
            data: format!("data:image/png;base64,{}", util::b64(&bytes)),
            parts: Vec::new(),
        });
    }
    if pictures.is_empty() {
        return refused("The browser made no picture of the page");
    }
    Opening {
        report: tools::Report { ok: true, output: words(&label, &answer, in_room && !access.net()) },
        pictures,
    }
}

// What the model is told beside the pictures.
fn words(label: &str, answer: &Value, cut_off: bool) -> String {
    let num = |value: &Value| value.as_f64().unwrap_or(0.0).round() as u64;
    let (wide, tall) = (num(&answer["inner"][0]), num(&answer["inner"][1]));
    let (page_wide, page_tall) = (num(&answer["width"]), num(&answer["height"]));
    let mut out = format!("Opened {label}");
    if let Some(title) = answer["title"].as_str().filter(|one| !one.is_empty()) {
        out.push_str(&format!(" (title: {title})"));
    }
    out.push_str(&format!(". Window {wide} by {tall}; page {page_wide} by {page_tall} pixels."));
    if answer["element"].is_object() {
        let place = &answer["element"]["box"];
        out.push_str(&format!(
            "\nShown: the element, {} by {} at x {}, y {} ({} matched).",
            num(&place[0]), num(&place[1]), num(&place[2]), num(&place[3]), num(&answer["element"]["matches"])
        ));
    } else if answer["whole"] == json!(true) {
        out.push_str("\nShown: the whole page.");
    } else {
        let parts: Vec<String> = answer["shown"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|at| format!("{}-{}", num(at), (num(at) + tall).min(page_tall.max(tall))))
            .collect();
        out.push_str(&format!("\nShown, by pixels from the top: {}. Use scroll_y for another part.", parts.join(", ")));
    }
    if page_wide > wide {
        out.push_str(&format!("\nThe page is wider than the window by {} pixels and scrolls sideways.", page_wide - wide));
    }
    for (key, head) in [("console", "Errors and console messages"), ("broken", "Images that did not load"), ("notes", "Notes")] {
        let lines: Vec<&str> = answer[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if !lines.is_empty() {
            out.push_str(&format!("\n{head}:\n- {}", lines.join("\n- ")));
        }
    }
    if cut_off {
        out.push_str("\nThe sandbox of this chat has no network, so nothing the page takes from the web was loaded.");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!doctype html><title>Demo</title><body style="margin:0;font:40px sans-serif"><h1>Dashboard</h1>
<div style="height:3000px;background:linear-gradient(#fdd,#ddf)">tall</div>
<div id="x" style="height:100px;width:200px;background:lime">X box</div><img src="nope.png">
<script>console.error("custom problem");alert("hello");setTimeout(()=>{undefinedThing()},0)</script>"#;

    fn room(name: &str) -> PathBuf {
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("uidata/viewpage-tests").join(name);
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("a b.html"), PAGE).unwrap();
        place
    }

    fn look(workdir: &Path, args: Value, in_room: bool) -> Opening {
        open(workdir, &args.to_string(), true, in_room, tools::Access::default(), &util::Watch::new(LONGEST))
    }

    #[test]
    fn a_call_is_refused_before_a_browser_is_started() {
        let at = room("refused");
        for (args, said) in [
            (json!({}), "needs the path"),
            (json!({"path": "a b.txt"}), "not an HTML"),
            (json!({"path": "none.html"}), "There is no file"),
            (json!({"path": "../other.html"}), "outside"),
        ] {
            let made = look(&at, args, true);
            assert!(!made.report.ok && made.report.output.contains(said), "{}", made.report.output);
        }
        let blind = open(&at, r#"{"path":"a b.html"}"#, false, true, tools::Access::default(), &util::Watch::new(LONGEST));
        assert!(blind.report.output.contains("no vision"));
        assert_eq!(path_of(r#"{"path":"a.html"#), "a.html");
    }

    // Starts a real browser: run it with `cargo test -p autumn-natter-core --lib viewpage -- --ignored`.
    #[test]
    #[ignore]
    fn a_page_is_drawn_in_the_sandbox_and_out_of_it() {
        for in_room in [true, false] {
            let at = room(if in_room { "jailed" } else { "open" });
            let mut args = json!({"path": "a b.html"});
            let long = look(&at, args.clone(), in_room);
            println!("in_room {in_room}: {}", long.report.output);
            assert!(long.report.ok && long.pictures.len() == 4, "{}", long.report.output);
            assert!(long.report.output.contains("custom problem") && long.report.output.contains("undefinedThing"));
            assert!(long.report.output.contains("nope.png"));
            std::fs::write(at.join("first.txt"), &long.pictures[0].data).unwrap();
            args["selector"] = json!("#x");
            let part = look(&at, args.clone(), in_room);
            println!("{}", part.report.output);
            assert!(part.report.ok && part.pictures.len() == 1, "{}", part.report.output);
            std::fs::write(at.join("part.txt"), &part.pictures[0].data).unwrap();
            let phone = look(&at, json!({"path": "a b.html", "scroll_y": 500, "width": 390, "script": "document.querySelector('h1').textContent='Changed'"}), in_room);
            println!("{}", phone.report.output);
            assert!(phone.report.ok && phone.pictures.len() == 1, "{}", phone.report.output);
            // Nothing of the look is left behind.
            assert!(!std::fs::read_dir(at.join("tmp")).map(|mut one| one.any(|_| true)).unwrap_or(false));
        }
    }
}

//! The tools of computer use: what the model is told about them, and how a call is read. They are
//! the tools of Autumn Air, changed for a model that reads lists instead of watching a film: a
//! place is normally the number of a thing.

use super::keys::{parse_keys, Chord};
use super::stage::marks::{color, Color};
use serde_json::{json, Value};

/// What a call points at.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A number from the list.
    Thing(u32),
    /// 0 to 1000 across and down the picture looked at last, else the screen.
    At(f64, f64),
    /// The words on a thing, when the model has no number.
    Named(String),
    /// A place on the screen with this number, whichever one the model works on.
    On(usize, f64, f64),
    /// "7" can be the number of a thing or what a key of a calculator is called.
    Either(u32, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Screen,
    Window(String),
    Place(Place),
    Area([f64; 4]),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Objective(String),
    List { window: Option<String>, find: Option<String>, part: usize },
    Read(Place),
    Focus(Option<String>),
    Look { what: View, why: String },
    Open(String),
    Screen(String),
    Move(Place),
    Click { at: Place, button: Press, count: u32, hold: u64, with: Vec<&'static str> },
    /// Press at the first place, through the others (each with its milliseconds), let go at the last.
    Drag { way: Vec<(Place, u64)>, button: Press, with: Vec<&'static str> },
    Scroll { at: Option<Place>, right: i32, down: i32, until: Option<String> },
    Type { text: String, replace: bool, submit: bool },
    Key { chords: Vec<Chord>, times: u32 },
    Wait { ms: u64, until: Option<String>, gone: bool },
    Highlight { drawing: String, what: Vec<Place>, areas: Vec<[f64; 4]>, color: Option<Color> },
    Draw { drawing: String, points: Vec<Place>, color: Option<Color>, width: f32, ms: u64, closed: bool, fill: Option<Color> },
    Erase { drawing: Option<String>, line: Option<u32> },
    MoveDrawing { drawing: String, right: f64, down: f64 },
    Note { name: String, text: String, at: Option<Place>, color: Option<Color>, size: Option<f32>, bold: Option<bool>, append: bool, last: bool },
    MoveNote { name: String, at: Place },
    /// Its last words were said before.
    Done,
    ClearNote(Option<String>),
    Screenshot { what: View, name: Option<String> },
}

impl Op {
    /// It uses the pointer or the keyboard.
    pub fn acts(&self) -> bool {
        matches!(self, Op::Move(_) | Op::Click { .. } | Op::Drag { .. } | Op::Scroll { .. } | Op::Type { .. } | Op::Key { .. })
    }
    /// It only shows the user something; the desktop does not change.
    pub fn shows(&self) -> bool {
        matches!(self, Op::Highlight { .. } | Op::Draw { .. } | Op::Erase { .. } | Op::MoveDrawing { .. } | Op::Note { .. } | Op::MoveNote { .. } | Op::Done | Op::ClearNote(_))
    }
}

/// Every tool, in the order the model is told of them; true for those that need the user's real
/// desktop, where somebody watches.
pub const NAMES: [(&str, bool); 21] = [
    ("pc_objective", false),
    ("pc_list", false),
    ("pc_read", false),
    ("pc_focus", false),
    ("pc_look", false),
    ("pc_open", false),
    ("pc_click", false),
    ("pc_move", false),
    ("pc_drag", false),
    ("pc_scroll", false),
    ("pc_type", false),
    ("pc_key", false),
    ("pc_wait", false),
    ("pc_screen", true),
    ("pc_highlight", true),
    ("pc_draw", true),
    ("pc_draw_erase", true),
    ("pc_draw_move", true),
    ("pc_note", true),
    ("pc_note_clear", true),
    ("pc_screenshot", true),
];

pub fn is_tool(name: &str) -> bool {
    NAMES.iter().any(|(n, _)| *n == name)
}

/// Whether the model wants to know what changed after such a call. The others only show the user
/// something.
pub fn tells(name: &str) -> bool {
    is_tool(name) && !matches!(name, "pc_objective" | "pc_screenshot") && !name.starts_with("pc_highlight") && !name.starts_with("pc_draw") && !name.starts_with("pc_note")
}

/// Whether it uses the pointer or the keyboard.
pub fn acts(name: &str) -> bool {
    matches!(name, "pc_click" | "pc_move" | "pc_drag" | "pc_scroll" | "pc_type" | "pc_key")
}

/// Whether it only puts something on the screen for the user to see, at places the model gives.
pub fn shows(name: &str) -> bool {
    matches!(name, "pc_highlight" | "pc_draw" | "pc_draw_move" | "pc_note")
}

const MOST_POINTS: usize = 160;
const MOST_TEXT: usize = 8000;

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())).filter(|n: &f64| n.is_finite())
}

fn words<'a>(a: &'a Value, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|n| a.get(*n)).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
}

fn yes(a: &Value, name: &str) -> Option<bool> {
    a.get(name).and_then(|v| v.as_bool().or_else(|| match v.as_str()?.to_lowercase().as_str() { "true" | "yes" => Some(true), "false" | "no" => Some(false), _ => None }))
}

fn within(a: &Value, name: &str, normal: f64, least: f64, most: f64) -> f64 {
    a.get(name).and_then(number).unwrap_or(normal).clamp(least, most)
}

/// The number of a thing: 12, "12", "[12]", "#12", or a piece of the list: "[12] button Save".
fn thing(v: &Value) -> Option<u32> {
    if let Some(n) = v.as_u64() {
        return u32::try_from(n).ok();
    }
    if let Some(n) = v.as_f64().filter(|n| n.fract() == 0.0 && *n >= 0.0) {
        return Some(n as u32);
    }
    let text = v.as_str()?.trim();
    let listed = text.strip_prefix('[').and_then(|t| t.split_once(']')).map(|(n, _)| n);
    listed.unwrap_or_else(|| text.trim_start_matches(['[', '#'])).trim().parse().ok()
}

/// A thing by its number, or by its name when the text is no number.
fn meant(v: &Value) -> Option<Place> {
    match (thing(v), v) {
        (Some(n), Value::String(text)) if text.trim().chars().all(|c| c.is_ascii_digit()) => Some(Place::Either(n, text.trim().to_string())),
        (Some(n), _) => Some(Place::Thing(n)),
        (None, Value::String(name)) if !name.trim().is_empty() => Some(Place::Named(name.trim().to_string())),
        _ => None,
    }
}

/// How far outside a picture a place may be and still mean its edge.
const EDGE: f64 = 15.0;

fn at(x: &Value, y: &Value) -> Result<Place, String> {
    let (Some(x), Some(y)) = (number(x), number(y)) else { return Err(String::from("x and y have to be numbers from 0 to 1000.")) };
    for (name, n) in [("x", x), ("y", y)] {
        if !(-EDGE..=1000.0 + EDGE).contains(&n) {
            return Err(format!("{name} is {n}, but places go from 0 to 1000 across and down, whatever the size of the screen. Nothing was done."));
        }
    }
    Ok(Place::At(x.clamp(0.0, 1000.0), y.clamp(0.0, 1000.0)))
}

/// A place in any of the ways models write one.
fn place(v: &Value) -> Result<Option<Place>, String> {
    match v {
        Value::Object(o) => {
            if let Some(target) = ["target", "number", "id", "thing"].iter().find_map(|k| o.get(*k)).filter(|t| !t.is_null()) {
                return match (meant(target), target) {
                    (Some(place), _) => Ok(Some(place)),
                    (None, Value::Object(_) | Value::Array(_)) => place(target),
                    _ => Err(String::from("target is the number of a thing in the list, like 12.")),
                };
            }
            match (o.get("x"), o.get("y")) {
                (Some(x), Some(y)) if !x.is_null() && !y.is_null() => {
                    let Place::At(x, y) = at(x, y)? else { unreachable!("it was made of x and y") };
                    Ok(Some(on(o).map_or(Place::At(x, y), |screen| Place::On(screen, x, y))))
                }
                (None | Some(Value::Null), None | Some(Value::Null)) => Ok(None),
                _ => Err(String::from("A place needs both x and y.")),
            }
        }
        Value::Array(two) if two.len() == 2 => at(&two[0], &two[1]).map(Some),
        Value::Null => Ok(None),
        other => meant(other).map(Some).ok_or_else(|| String::from("A place is the number of a thing in the list, or x and y.")),
    }
}

/// The screen a place names: 1, "1" or "screen 1".
fn on(place: &serde_json::Map<String, Value>) -> Option<usize> {
    let v = place.get("screen").or_else(|| place.get("monitor"))?;
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    v.as_str().map_or_else(|| number(v).map(|n| n as usize), digits)
}

fn needed(a: &Value) -> Result<Place, String> {
    place(a)?.ok_or_else(|| String::from("Say where: target (a number from the list), or x and y."))
}

fn places(v: Option<&Value>, what: &str) -> Result<Vec<Value>, String> {
    let list = match v {
        Some(Value::Array(list)) => list.clone(),
        Some(one @ (Value::Object(_) | Value::Number(_))) => vec![one.clone()],
        Some(Value::String(text)) => serde_json::from_str::<Vec<Value>>(text).or_else(|_| text.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| thing(&json!(t)).map(Value::from).ok_or(())).collect::<Result<_, _>>())
            // Not numbers: the words on one thing.
            .unwrap_or_else(|()| vec![json!(text)]),
        _ => return Err(format!("{what} is missing: a list.")),
    };
    if list.is_empty() || list.len() > MOST_POINTS {
        return Err(format!("{what} needs 1 to {MOST_POINTS} entries."));
    }
    Ok(list)
}

fn button(a: &Value) -> Press {
    match words(a, &["button"]).map(str::to_lowercase).as_deref() {
        Some("right") => Press::Right,
        Some("middle") => Press::Middle,
        _ => Press::Left,
    }
}

fn held(a: &Value) -> Result<Vec<&'static str>, String> {
    let Some(v) = a.get("with").or_else(|| a.get("modifiers")).filter(|v| !v.is_null()) else { return Ok(Vec::new()) };
    let empty = v.as_str().is_some_and(|t| t.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty);
    if empty {
        return Ok(Vec::new());
    }
    let chords = parse_keys(v)?;
    match &chords[..] {
        [one] if one.key.is_none() => Ok(one.mods.clone()),
        _ => Err(String::from("with takes only keys to hold: ctrl, shift, alt or super.")),
    }
}

fn hue(a: &Value, name: &str) -> Result<Option<Color>, String> {
    match words(a, &[name]) {
        None => Ok(None),
        Some(c) => color(c).map(Some).ok_or_else(|| format!("“{c}” is no colour: use a name like red or green, or #ff8800.")),
    }
}

fn area(v: &Value) -> Option<[f64; 4]> {
    let side = |names: [&str; 2], n: usize| names.iter().find_map(|k| v.get(*k)).or_else(|| v.get(n)).and_then(number);
    let all = [side(["x", "left"], 0)?, side(["y", "top"], 1)?, side(["w", "width"], 2)?, side(["h", "height"], 3)?];
    (all[2] > 0.0 && all[3] > 0.0 && all.iter().all(|n| (-EDGE..=1000.0 + EDGE).contains(n))).then_some(all)
}

fn view(a: &Value) -> Result<View, String> {
    if let Some(area) = area(a) {
        return Ok(View::Area(area));
    }
    if let Some(window) = a.get("window").filter(|v| !v.is_null()) {
        return Ok(View::Window(window.as_str().map(str::to_string).unwrap_or_else(|| window.to_string())));
    }
    let whole = |v: &Value| v.as_str().is_some_and(|t| matches!(t.trim().to_lowercase().as_str(), "screen" | "desktop" | "everything" | "whole screen"));
    if a.get("target").is_some_and(whole) || a.get("what").is_some_and(whole) {
        return Ok(View::Screen);
    }
    if let Some(at) = place(a)? {
        return match at {
            Place::At(x, y) | Place::On(_, x, y) => Ok(View::Area([(x - 100.0).max(0.0), (y - 100.0).max(0.0), 200.0, 200.0])),
            at => Ok(View::Place(at)),
        };
    }
    match a.get("what") {
        Some(v) if thing(v).is_some() => Ok(View::Place(meant(v).expect("asked above"))),
        Some(Value::String(t)) if !t.trim().is_empty() => Ok(View::Window(t.trim().to_string())),
        _ => Err(String::from("Say what to look at: target (a number), window, an area with x, y, w, h, or what: \"screen\".")),
    }
}

fn name_of(a: &Value) -> Result<String, String> {
    words(a, &["drawing", "name"]).map(str::to_string).ok_or_else(|| String::from("Give it a name."))
}

/// Turns the pixels of places that name their screen into the 0 to 1000 everything here is counted
/// in: `of` is the size of a screen. `from_pixels` leaves them alone.
pub fn from_pixels_on(args: &mut Value, of: &dyn Fn(usize) -> Option<(f64, f64)>) -> Result<(), String> {
    match args {
        Value::Object(all) => {
            if let Some(size) = on(all).and_then(of) {
                for name in ["x", "y", "w", "h"] {
                    if let Some(v) = all.get_mut(name) {
                        let mut alone = json!({ name: v.take() });
                        from_pixels(&mut alone, size)?;
                        *v = alone[name].take();
                    }
                }
                return Ok(());
            }
            all.values_mut().try_for_each(|v| from_pixels_on(v, of))
        }
        Value::Array(all) => all.iter_mut().try_for_each(|v| from_pixels_on(v, of)),
        _ => Ok(()),
    }
}

/// Goes through every number of a call that is a place or a length on the screen. The second value
/// is true for those across, false for those down.
fn each(args: &mut Value, with: &mut dyn FnMut(&mut Value, bool) -> Result<(), String>) -> Result<(), String> {
    match args {
        // What names its screen does not count in the picture or on the screen the others count in.
        Value::Object(all) if on(all).is_some() && all.contains_key("x") => {}
        Value::Object(all) => {
            for (name, v) in all.iter_mut() {
                match name.as_str() {
                    "x" | "left" | "w" | "width" | "dx" => with(v, true)?,
                    "y" | "top" | "h" | "height" | "dy" => with(v, false)?,
                    _ => each(v, with)?,
                }
            }
        }
        Value::Array(all) => {
            // [x, y], [x, y, ms] and [x, y, w, h] inside a list; a list of numbers alone is things.
            for one in all.iter_mut() {
                let Value::Array(numbers) = one else {
                    each(one, with)?;
                    continue;
                };
                let box_of_four = numbers.len() == 4;
                for (at, v) in numbers.iter_mut().enumerate().filter(|(at, _)| *at < 2 || box_of_four) {
                    with(v, at % 2 == 0)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Turns places in pixels of a picture or a screen into the 0 to 1000 everything here is counted in.
/// For models that answer in pixels whatever they are told: see `shots::counts_pixels`.
pub fn from_pixels(args: &mut Value, size: (f64, f64)) -> Result<(), String> {
    let size = (size.0.max(1.0), size.1.max(1.0));
    each(args, &mut |v, across| {
        let Some(n) = number(v) else { return Ok(()) };
        let (whole, name, long) = if across { (size.0, "x", "wide") } else { (size.1, "y", "high") };
        if n > whole + EDGE {
            return Err(format!("{name} is {n}, but what it counts in is only {whole:.0} pixels {long}. Nothing was done."));
        }
        *v = json!(n * 1000.0 / whole);
        Ok(())
    })
}

/// Whether a place of the call lies beyond what places are counted in.
pub fn beyond(args: &Value, size: (f64, f64)) -> bool {
    each(&mut args.clone(), &mut |v, across| match number(v) {
        Some(n) if n > EDGE + if across { size.0 } else { size.1 } => Err(String::new()),
        _ => Ok(()),
    })
    .is_err()
}

/// Lists that came as text become lists, and the points x, y, x, y, … of a line become pairs, so
/// that whoever counts the places finds them.
pub fn unfold(args: &mut Value) {
    let Some(all) = args.as_object_mut() else { return };
    for name in ["points", "from", "to", "what"] {
        let Some(v) = all.get_mut(name) else { continue };
        if let Some(read) = v.as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(|r| r.is_array() || r.is_object()) {
            *v = read;
        }
        if name == "points" {
            if let Some(flat) = v.as_array().filter(|l| l.len() >= 4 && l.len() % 2 == 0 && l.iter().all(Value::is_number)) {
                *v = flat.chunks(2).map(|two| json!(two)).collect();
            }
        }
    }
}

/// Reads one call.
pub fn read(name: &str, args: &Value) -> Result<Op, String> {
    let mut args = args.clone();
    unfold(&mut args);
    let empty = json!({});
    let a = if args.is_object() { &args } else { &empty };
    let ms = |name: &str, normal: f64, most: f64| within(a, name, normal, 0.0, most) as u64;
    Ok(match name {
        "pc_objective" => Op::Objective(words(a, &["text", "objective"]).ok_or("text is missing: what you are doing now, in a few words.")?.chars().take(120).collect()),
        "pc_list" => Op::List { window: words(a, &["window"]).map(str::to_string).or_else(|| a.get("window").and_then(thing).map(|n| n.to_string())), find: words(a, &["find"]).map(str::to_string), part: within(a, "part", 1.0, 1.0, 99.0) as usize },
        "pc_read" => Op::Read(a.get("target").map(place).transpose()?.flatten().filter(|p| !matches!(p, Place::At(..) | Place::On(..))).ok_or("target is missing: the number of the thing to read.")?),
        "pc_focus" => {
            let window = words(a, &["window", "program", "target"]).map(str::to_string).or_else(|| a.get("window").and_then(thing).map(|n| n.to_string())).ok_or("window is missing: a window, or \"desktop\".")?;
            Op::Focus((!matches!(window.to_lowercase().as_str(), "desktop" | "none" | "all" | "screen")).then_some(window))
        }
        "pc_look" => Op::Look { what: view(a)?, why: words(a, &["why", "reason"]).ok_or("why is missing: what the list does not tell you.")?.to_string() },
        "pc_open" => Op::Open(words(a, OPENED).ok_or("what is missing: the name of a program, a file or a folder.")?.to_string()),
        "pc_screen" => Op::Screen(a.get("screen").or_else(|| a.get("monitor")).and_then(|v| v.as_str().map(|t| t.trim().to_string()).or_else(|| number(v).map(|n| format!("{n}")))).filter(|t| !t.is_empty()).ok_or("screen is missing: its number.")?),
        "pc_move" => Op::Move(needed(a)?),
        "pc_click" => Op::Click { at: needed(a)?, button: button(a), count: within(a, "count", 1.0, 1.0, 3.0) as u32, hold: ms("hold_ms", 0.0, 30_000.0), with: held(a)? },
        "pc_drag" => {
            let mut way: Vec<(Place, u64)> = Vec::new();
            if let (Some(from), Some(to)) = (a.get("from"), a.get("to")) {
                way.push((place(from)?.ok_or("from is no place.")?, 0));
                way.push((place(to)?.ok_or("to is no place.")?, ms("ms", 500.0, 20_000.0)));
            } else {
                for p in places(a.get("points"), "points")? {
                    let long = p.get("ms").or_else(|| p.get(2)).and_then(number).unwrap_or(400.0).clamp(20.0, 20_000.0) as u64;
                    let p = if let Value::Array(three) = &p { if three.len() == 3 { json!([three[0], three[1]]) } else { p } } else { p };
                    way.push((place(&p)?.ok_or("A point needs target, or x and y.")?, long));
                }
            }
            if way.len() < 2 {
                return Err(String::from("A drag needs from and to."));
            }
            Op::Drag { way, button: button(a), with: held(a)? }
        }
        "pc_scroll" => {
            let steps = within(a, "steps", 5.0, 1.0, 60.0) as i32;
            let (right, down) = match words(a, &["direction"]).map(str::to_lowercase).as_deref() {
                Some("down") | None => (0, steps),
                Some("up") => (0, -steps),
                Some("right") => (steps, 0),
                Some("left") => (-steps, 0),
                _ => return Err(String::from("direction is up, down, left or right.")),
            };
            Op::Scroll { at: place(a)?, right, down, until: words(a, &["until"]).map(str::to_string) }
        }
        "pc_type" => {
            let text = a.get("text").and_then(Value::as_str).ok_or("text is missing.")?.to_string();
            if text.chars().count() > MOST_TEXT {
                return Err(format!("At most {MOST_TEXT} letters at once."));
            }
            if let Some(problem) = super::keys::typed_text_problem(&text) {
                return Err(problem.replace("the key action", "pc_key"));
            }
            Op::Type { text, replace: yes(a, "replace").unwrap_or(false), submit: yes(a, "submit").unwrap_or(false) }
        }
        "pc_key" => Op::Key { chords: parse_keys(a.get("keys").or_else(|| a.get("key")).unwrap_or(&Value::Null))?, times: within(a, "times", 1.0, 1.0, 50.0) as u32 },
        "pc_wait" => {
            let until = words(a, &["until"]).map(str::to_string);
            // Some models count in seconds whatever the description says.
            let seconds = ["seconds", "secs", "s"].iter().find_map(|key| a.get(*key).and_then(number)).map(|n| (n * 1000.0).clamp(0.0, 120_000.0) as u64);
            let ms = seconds.unwrap_or_else(|| ms("ms", if until.is_some() { 15_000.0 } else { 1000.0 }, 120_000.0));
            Op::Wait { ms, until, gone: yes(a, "gone").unwrap_or(false) }
        }
        "pc_highlight" => {
            let (mut what, mut areas) = (Vec::new(), Vec::new());
            for one in places(a.get("what").or_else(|| a.get("targets")).or_else(|| a.get("boxes")).or_else(|| a.get("target")), "what")? {
                match area(&one) {
                    Some(area) => areas.push(area),
                    None => what.push(place(&one)?.ok_or("Every entry is a number from the list, or x, y, w and h.")?),
                }
            }
            Op::Highlight { drawing: words(a, &["drawing", "name"]).unwrap_or("highlight").to_string(), what, areas, color: hue(a, "color")? }
        }
        "pc_draw" => Op::Draw {
            drawing: name_of(a)?,
            points: {
                let list = places(a.get("points"), "points")?;
                list.iter().map(|p| place(p)?.ok_or_else(|| String::from("A point needs x and y."))).collect::<Result<_, _>>()?
            },
            color: hue(a, "color")?,
            width: within(a, "thickness", 5.0, 1.0, 60.0) as f32,
            ms: ms("ms", 600.0, 20_000.0),
            closed: yes(a, "closed").unwrap_or(false),
            fill: hue(a, "fill")?,
        },
        "pc_draw_erase" => Op::Erase { drawing: words(a, &["drawing", "name"]).filter(|d| !d.eq_ignore_ascii_case("all")).map(str::to_string), line: a.get("line").or_else(|| a.get("stroke")).and_then(thing) },
        "pc_draw_move" => Op::MoveDrawing { drawing: name_of(a)?, right: within(a, "dx", 0.0, -1000.0, 1000.0), down: within(a, "dy", 0.0, -1000.0, 1000.0) },
        "pc_note" => {
            let name = words(a, &["name"]).unwrap_or("main").to_string();
            let empty = a.get("text").and_then(Value::as_str).is_none_or(|t| t.trim().is_empty());
            if empty && ends(a) {
                return Ok(Op::Done);
            }
            let at = place(a)?;
            match (a.get("text").and_then(Value::as_str), at) {
                (Some(text), at) => {
                    if text.chars().count() > 2400 {
                        return Err(String::from("A note has at most 2400 letters."));
                    }
                    Op::Note { name, text: text.to_string(), at, color: hue(a, "color")?, size: a.get("size").and_then(number).map(|n| n.clamp(10.0, 120.0) as f32), bold: yes(a, "bold"), append: yes(a, "append").unwrap_or(false), last: ends(a) }
                }
                (None, Some(at)) => Op::MoveNote { name, at },
                (None, None) => return Err(String::from("text is missing; to move a note give its name and a place.")),
            }
        }
        "pc_note_clear" => Op::ClearNote(words(a, &["name"]).filter(|n| !n.eq_ignore_ascii_case("all")).map(str::to_string)),
        "pc_screenshot" => Op::Screenshot { what: view(a)?, name: words(a, &["name"]).map(str::to_string) },
        other => return Err(format!("There is no tool {other}.")),
    })
}

/// The tool with which the model speaks to the user.
pub const NOTE: &str = "pc_note";

/// Whether a call of pc_note says that these are the last words for now.
pub fn ends(args: &Value) -> bool {
    match &args["done"] {
        Value::Bool(yes) => *yes,
        Value::String(word) => word.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// What pc_open calls the thing to open, and what models call it.
pub const OPENED: &[&str] = &["what", "program", "file", "path", "folder", "name", "window", "target"];

/// The tools as the model is told of them. `real`: the user's own desktop; `screens`: how many it
/// has; `sees`: the model can look at pictures; `pixels`: it counts places in them in pixels.
pub fn definitions(real: bool, screens: usize, sees: bool, pixels: bool) -> Vec<Value> {
    let text = |d: &str| json!({"type": "string", "description": d});
    let whole = |d: &str| json!({"type": "integer", "description": d});
    let flag = |d: &str| json!({"type": "boolean", "description": d});
    let target = || json!({"type": "integer", "description": "number of a thing in the list"});
    // Every tool with places says what they are counted in: a model that is not told takes pixels.
    let (across, down, counted) = if pixels {
        ("pixels in the picture you looked at last, else on the screen", "pixels down", "x and y are pixels in the picture you looked at last, else on the screen.")
    } else {
        ("0-1000 across the picture you looked at last, else the screen", "0-1000 down", "x and y go from 0 to 1000 across and down the picture you looked at last, else the whole screen; they are not pixels.")
    };
    // Places in pictures only help a model that sees them.
    let spot = |mut more: Value| {
        let all = more.as_object_mut().expect("made here");
        all.insert("target".into(), target());
        all.insert("x".into(), json!({"type": "number", "description": format!("only without target: {across}")}));
        all.insert("y".into(), json!({"type": "number", "description": down}));
        more
    };
    let buttons = json!({"type": "string", "enum": ["left", "right", "middle"]});
    let tool = |name: &str, about: &str, props: Value, needed: &[&str]| json!({"type": "function", "function": {"name": name, "description": about, "parameters": {"type": "object", "properties": props, "required": needed}}});
    let point = json!({"type": "object", "properties": {"target": {"type": "integer"}, "x": {"type": "number"}, "y": {"type": "number"}}});
    // Only a drag goes from one screen to another in one call.
    let (mut end, mut across_screens) = (point.clone(), String::new());
    if screens > 1 {
        end["properties"]["screen"] = json!({"type": "integer", "description": "number of the screen x and y are on, if it is another one"});
        across_screens = String::from(" To carry something to another screen, a window by its title bar too, give that end its screen: {\"screen\": 1, \"x\": 500, \"y\": 300}.");
    }
    let mut all = vec![
        tool("pc_objective", "Say what you are doing now, in 2 to 5 words; the user reads it on the screen. Call it when you begin and whenever that changes.", json!({"text": text("like: Verify plan status")}), &["text"]),
        tool("pc_list", "List what is on the desktop now: the windows, and everything in the front window (or another one) with its number. Every action already answers with what changed, so use this only to begin, to see another window, or to search.", json!({"window": text("w2 or part of its title; default: the front one"), "find": text("only things with these words"), "part": whole("next part of a long list")}), &[]),
        tool("pc_read", "The whole content of one thing: long texts, explanations, shortcuts.", json!({"target": target()}), &["target"]),
        tool("pc_focus", "Report only what happens in one program from now on; \"desktop\" for everything again.", json!({"window": text("w2, part of its title, or desktop")}), &["window"]),
        if real {
            tool("pc_open", "Start a program, open a file or folder, or bring a window to the front.", json!({"what": text("name of the program; name of the file or folder, or its path; or w2")}), &["what"])
        } else {
            tool("pc_open", "Start a program, or bring its window to the front if it is open.", json!({"program": text("its name, or w2")}), &["program"])
        },
        tool("pc_click", "Move the pointer to a thing and click it.", spot(json!({"button": buttons, "count": whole("2 for a double click"), "hold_ms": whole("keep it pressed so long"), "with": text("keys to hold, like ctrl")})), &[]),
        tool("pc_move", "Rest the pointer on a thing without clicking, for hints and menus that open under it.", spot(json!({})), &[]),
        tool("pc_drag", &format!("Press at one place, move, let go at another. {counted}{across_screens}"), json!({"from": end, "to": end, "points": {"type": "array", "items": end, "description": "instead of from and to: every point of the way, each may have ms"}, "ms": whole("how long the way takes, default 500"), "button": buttons, "with": text("keys to hold")}), &[]),
        tool("pc_scroll", "Turn the wheel over a list or page.", spot(json!({"direction": {"type": "string", "enum": ["down", "up", "left", "right"]}, "steps": whole("default 5; 10 is about a page"), "until": text("stop as soon as these words are in sight")})), &["direction"]),
        tool("pc_type", "Type text where the keyboard is. Click the text box first.", json!({"text": text(""), "replace": flag("replace what is in the box"), "submit": flag("press enter afterwards")}), &["text"]),
        tool("pc_key", "Press keys in the front window.", json!({"keys": text("like enter, ctrl+s, alt+left; several one after the other with spaces"), "times": whole("")}), &["keys"]),
        tool("pc_wait", "Wait until something appears (or is gone), or for a time.", json!({"until": text("words that have to appear"), "gone": flag("wait until these words are gone"), "ms": whole("longest time")}), &[]),
    ];
    if sees {
        all.insert(4, tool("pc_look", "See a picture. Expensive: only when the list cannot tell you what you need, for drawings, photos, games, or something you cannot find. Look at one thing or window; the whole screen is the last resort.", json!({"target": target(), "window": text("w2 or part of its title"), "what": {"type": "string", "enum": ["screen"]}, "x": {"type": "number", "description": across}, "y": {"type": "number"}, "w": {"type": "number"}, "h": {"type": "number", "description": "with x, y, w: a part of the last picture"}, "why": text("what the list does not tell")}), &["why"]));
    }
    if !real {
        return all;
    }
    if screens > 1 {
        all.push(tool("pc_screen", "Work on another screen: x and y, looks and your notes are about that one from now on.", json!({"screen": text("its number or name")}), &["screen"]));
    }
    all.extend([
        tool("pc_highlight", &format!("Draw boxes around things to show the user where they are. {counted}"), json!({"what": {"type": "array", "items": {}, "description": "numbers from the list, or {x,y,w,h} from the left upper corner"}, "drawing": text("its name, default highlight"), "color": text("")}), &["what"]),
        tool("pc_draw", &format!("Draw a line over the desktop for the user. Lines of the same name are one drawing. It clicks nothing. {counted} What is higher has the smaller y. Like a house: walls 400,700 600,700 600,500 400,500 closed, roof 380,500 500,380 620,500 closed, door 480,700 480,600 530,600 530,700."), json!({"drawing": text("its name"), "points": {"type": "array", "items": point}, "color": text("name or #ff8800"), "thickness": whole("default 5"), "ms": whole("how long drawing it takes"), "closed": flag("join the ends"), "fill": text("colour inside a closed line")}), &["drawing", "points"]),
        tool("pc_draw_erase", "Erase one line of a drawing, a drawing, or all of them.", json!({"drawing": text("its name, or all"), "line": whole("only this line")}), &["drawing"]),
        tool("pc_draw_move", "Move a drawing.", json!({"drawing": text(""), "dx": {"type": "number", "description": "to the right, counted like x"}, "dy": {"type": "number", "description": "down"}}), &["drawing", "dx", "dy"]),
        tool(NOTE, "Write on the user's screen. This is how you talk to the user. Without a name it is what you say now: it stands in a free place near its target, else near what you did last, and goes by itself; a question stays. With a name and a place it is a note that stays beside something; the same name again replaces it, and without text it moves.", spot(json!({"text": text(""), "done": flag("true with your last words: the task is finished, or you wait for the user"), "name": text("only for a note that stays"), "color": text(""), "size": whole("letter height, default 22"), "bold": flag(""), "append": flag("add to what is there")})), &[]),
        tool("pc_note_clear", "Remove a note, or all.", json!({"name": text("its name, or all")}), &["name"]),
        tool("pc_screenshot", "Save a picture as a file for the user. You do not see it.", json!({"target": target(), "window": text(""), "what": {"type": "string", "enum": ["screen"]}, "x": {"type": "number", "description": across}, "y": {"type": "number"}, "w": {"type": "number"}, "h": {"type": "number"}, "name": text("file name")}), &[]),
    ]);
    // Empty explanations only cost tokens.
    for tool in &mut all {
        if let Some(props) = tool["function"]["parameters"]["properties"].as_object_mut() {
            for prop in props.values_mut().filter_map(Value::as_object_mut) {
                if prop.get("description").and_then(Value::as_str) == Some("") {
                    prop.remove("description");
                }
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_read_in_every_way_models_write_them() {
        let at = |v: Value| match read("pc_click", &v) { Ok(Op::Click { at, .. }) => Ok(at), Ok(_) => panic!(), Err(e) => Err(e) };
        for v in [json!({"target": 12}), json!({"target": "[12]"}), json!({"target": 12.0}), json!({"target": {"target": 12}})] {
            assert_eq!(at(v), Ok(Place::Thing(12)));
        }
        assert_eq!(at(json!({"target": " 12"})), Ok(Place::Either(12, "12".into())));
        assert_eq!(at(json!({"x": "500", "y": 250})), Ok(Place::At(500.0, 250.0)));
        assert_eq!(at(json!({"target": "Save as"})), Ok(Place::Named("Save as".into())));
        assert_eq!(at(json!({"target": "[134] item Ship 4"})), Ok(Place::Thing(134)));
        assert!(at(json!({"x": 1600, "y": 300})).unwrap_err().contains("0 to 1000"));
        assert!(at(json!({"x": 5})).is_err() && at(json!({})).is_err() && read("pc_click", &Value::Null).is_err());
        // A null beside the used way is what strict formats send.
        assert_eq!(at(json!({"target": null, "x": 1, "y": 2})), Ok(Place::At(1.0, 2.0)));
        for screen in [json!(2), json!("2"), json!("screen 2")] {
            assert_eq!(at(json!({"screen": screen, "x": 1, "y": 2})), Ok(Place::On(2, 1.0, 2.0)));
        }
        // Each counted in the pixels of its own screen.
        let mut both = json!({"from": {"x": 960, "y": 540}, "to": {"screen": 1, "x": 640, "y": 360}});
        from_pixels_on(&mut both, &|number| (number == 1).then_some((1280.0, 720.0))).unwrap();
        from_pixels(&mut both, (1920.0, 1080.0)).unwrap();
        assert_eq!(read("pc_drag", &both).unwrap(), Op::Drag { way: vec![(Place::At(500.0, 500.0), 0), (Place::On(1, 500.0, 500.0), 500)], button: Press::Left, with: vec![] });
        assert_eq!(at(json!({"target": 3, "x": null, "y": null})), Ok(Place::Thing(3)));
    }

    #[test]
    fn calls_are_read_with_their_details() {
        let click = read("pc_click", &json!({"target": 4, "button": "Right", "count": 9, "with": "ctrl+shift"})).unwrap();
        assert_eq!(click, Op::Click { at: Place::Thing(4), button: Press::Right, count: 3, hold: 0, with: vec!["ctrl", "shift"] });
        assert!(read("pc_click", &json!({"target": 4, "with": "ctrl+a"})).is_err());
        assert_eq!(read("pc_drag", &json!({"from": 3, "to": {"x": 10, "y": 20}, "ms": 700})).unwrap(), Op::Drag { way: vec![(Place::Thing(3), 0), (Place::At(10.0, 20.0), 700)], button: Press::Left, with: vec![] });
        assert!(matches!(read("pc_drag", &json!({"points": [[1, 2], [3, 4, 100], {"target": 5}]})).unwrap(), Op::Drag { way, .. } if way.len() == 3 && way[1].1 == 100));
        assert!(matches!(read("pc_scroll", &json!({"direction": "up", "steps": 3})).unwrap(), Op::Scroll { at: None, right: 0, down: -3, .. }));
        assert!(matches!(read("pc_focus", &json!({"window": "Desktop"})).unwrap(), Op::Focus(None)));
        assert!(matches!(read("pc_wait", &json!({"until": "Saved"})).unwrap(), Op::Wait { ms: 15_000, .. }));
        assert!(matches!(read("pc_wait", &json!({"seconds": 6})).unwrap(), Op::Wait { ms: 6_000, .. }));
        assert!(matches!(read("pc_highlight", &json!({"target": "input display"})).unwrap(), Op::Highlight { what, .. } if what.len() == 1));
        assert!(read("pc_type", &json!({"text": "a\u{1b}"})).unwrap_err().contains("pc_key"));
    }

    #[test]
    fn pixels_of_a_picture_become_parts_of_it() {
        let mut args = json!({"x": 640, "y": "180", "target": null, "steps": 5});
        from_pixels(&mut args, (1280.0, 720.0)).unwrap();
        assert_eq!((args["x"].as_f64(), args["y"].as_f64(), args["steps"].as_i64()), (Some(500.0), Some(250.0), Some(5)));
        let mut args = json!({"points": [[128, 72, 400], {"x": 1280, "y": 720}], "what": [3, 4, [0, 0, 640, 360]]});
        from_pixels(&mut args, (1280.0, 720.0)).unwrap();
        assert_eq!(args, json!({"points": [[100.0, 100.0, 400], {"x": 1000.0, "y": 1000.0}], "what": [3, 4, [0.0, 0.0, 500.0, 500.0]]}));
        assert!(from_pixels(&mut json!({"x": 1500, "y": 2}), (1280.0, 720.0)).unwrap_err().contains("1280"));
        // A way to go counts like a place.
        let mut args = json!({"drawing": "a", "dx": -64, "dy": 72});
        from_pixels(&mut args, (1280.0, 720.0)).unwrap();
        assert_eq!((args["dx"].as_f64(), args["dy"].as_f64()), (Some(-50.0), Some(100.0)));
    }

    #[test]
    fn places_beyond_the_measure_are_noticed_in_every_way_they_are_written() {
        for v in [json!({"points": [[100, 200], [1160, 300]]}), json!({"points": [100, 200, 1160, 300]}), json!({"points": "[[100, 200], [1160, 300]]"}), json!({"what": [3, {"x": 900, "y": 10, "w": 1100, "h": 5}]}), json!({"x": "1040", "y": 3})] {
            let mut v = v;
            unfold(&mut v);
            assert!(beyond(&v, (1000.0, 1000.0)) && !beyond(&v, (2560.0, 1440.0)), "{v}");
        }
        // Not places: the time a line takes, the numbers of things.
        assert!(!beyond(&json!({"points": [[1, 2, 4000]], "ms": 4000, "what": [2000, 3000]}), (1000.0, 1000.0)));
    }

    #[test]
    fn every_tool_with_places_says_what_they_are_counted_in() {
        for pixels in [false, true] {
            for tool in definitions(true, 2, true, pixels) {
                let told = tool.to_string();
                if told.contains("\"x\"") {
                    assert!(if pixels { told.contains("pixels in the picture") } else { told.contains("0-1000 across") || told.contains("0 to 1000 across") }, "{told}");
                }
            }
        }
    }

    #[test]
    fn a_look_needs_a_reason_and_a_thing() {
        assert!(read("pc_look", &json!({"target": 3})).unwrap_err().contains("why"));
        assert_eq!(read("pc_look", &json!({"what": "screen", "why": "x"})).unwrap(), Op::Look { what: View::Screen, why: "x".into() });
        assert_eq!(read("pc_look", &json!({"target": "screen", "why": "x"})).unwrap(), Op::Look { what: View::Screen, why: "x".into() });
        assert!(matches!(read("pc_look", &json!({"window": "KCalc", "why": "x"})).unwrap(), Op::Look { what: View::Window(w), .. } if w == "KCalc"));
        assert!(matches!(read("pc_look", &json!({"x": 1, "y": 2, "w": 30, "h": 40, "why": "x"})).unwrap(), Op::Look { what: View::Area([_, _, w, _]), .. } if w == 30.0));
        assert!(read("pc_look", &json!({"why": "x"})).is_err());
    }

    #[test]
    fn boxes_and_lines_are_read() {
        assert!(matches!(read("pc_highlight", &json!({"what": [3, "[4]", {"x": 1, "y": 2, "w": 3, "h": 4}]})).unwrap(), Op::Highlight { what, areas, .. } if what.len() == 2 && areas.len() == 1));
        assert!(matches!(read("pc_highlight", &json!({"what": "3, 4"})).unwrap(), Op::Highlight { what, .. } if what.len() == 2));
        assert!(matches!(read("pc_draw", &json!({"drawing": "d", "points": [1, 2, 3, 4, 5, 6], "color": "red"})).unwrap(), Op::Draw { points, color: Some([0xE0, ..]), .. } if points.len() == 3));
        assert!(read("pc_draw", &json!({"drawing": "d", "points": [[1, 2]], "color": "beautiful"})).is_err());
        assert!(matches!(read("pc_note", &json!({"text": "Hello"})).unwrap(), Op::Note { name, .. } if name == "main"));
        assert!(matches!(read("pc_note", &json!({"name": "a", "x": 5, "y": 6})).unwrap(), Op::MoveNote { .. }));
    }

    #[test]
    fn every_tool_is_defined_and_the_whole_stays_short() {
        let named = |real, screens, sees| definitions(real, screens, sees, false).iter().map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(named(true, 2, true), NAMES.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>());
        assert!(!named(true, 1, true).contains(&"pc_screen".to_string()) && !named(true, 1, false).contains(&"pc_look".to_string()));
        assert!(named(false, 3, true).iter().all(|n| NAMES.iter().any(|(m, real)| m == n && !real)));
        // About four letters are a token.
        let long = |real, screens| serde_json::to_string(&definitions(real, screens, true, false)).unwrap().len();
        assert!(long(true, 2) < 11_500 && long(false, 1) < 7_000, "{} {}", long(true, 2), long(false, 1));
    }
}

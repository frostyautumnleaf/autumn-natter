//! The virtual screen: programs with windows run on a screen that exists only in memory (Xvfb), and
//! the model looks at it, clicks and types there. Nothing of it reaches the screen, the pointer or the
//! keyboard of the user, and it works on a computer without a desktop as well.
//!
//! It is one tool. A call starts a program, works through steps, or does both, and comes back with a
//! picture, the windows there are and what the programs printed. The programs are commands of the chat
//! like those of the terminal: under the sandbox when it is on, and under the same refusals. They stay
//! between the calls, and end with the screen: when the model closes it, when the chat goes, when
//! nobody used it for a while, and when this program ends, however that happens.

use std::path::Path;

use serde_json::{json, Value};

use crate::tools::{self, Access};
use crate::util::Watch;
use crate::viewimage::Opening;

pub const NAME: &str = "virtual_screen";

/// The time one call is given when the user set no limit on tool calls.
pub const LONGEST: std::time::Duration = std::time::Duration::from_secs(180);

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const MOST_STEPS: usize = 40;

/// So many minutes without a call, and the screen is closed: a game nobody looks at keeps several
/// cores of the processor busy.
const IDLE_MINUTES: u64 = 15;

/// What is missing for it on this computer, in words for the user. Nothing when it can be used.
pub fn problem() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return Some(String::from("The virtual screen works on Linux only."));
    }
    crate::viewpage::program(&["Xvfb"]).is_none().then(|| {
        String::from("The virtual screen needs the program Xvfb, which is not installed. Its package is xvfb on Ubuntu and Debian, xorg-x11-server-Xvfb on Fedora and xorg-server-xvfb on Arch.")
    })
}

pub fn definition(sandbox: bool) -> Value {
    let room = if sandbox { " The programs run in the sandbox, as commands of the terminal do." } else { "" };
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": format!(
                "Run a program that has a window, such as a game or an app you made, on a hidden screen, and see and use it there. The user's screen, mouse and keyboard are not touched. Each call can start a program, then do steps, and returns a picture of the screen with the open windows and what the programs printed. Programs keep running between calls. Read the picture before the next steps, as places come from it. Do not start Xvfb or xvfb-run yourself. There is no desktop and no window manager: a window opens at the top left without a title bar. Graphics are drawn by the processor unless you ask for the graphics card, so 3D is slow to start and to run. Close the screen when you are done; after {IDLE_MINUTES} minutes without a call it closes itself.{room}"
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "A program to start on the screen, as a shell command run in the working directory. Leave it out to go on with what is open." },
                    "steps": {
                        "type": "array",
                        "description": "What to do, in order, before the picture is taken.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "do": { "type": "string", "enum": ACTIONS, "description": "hold keeps keys down for ms, as games need it." },
                                "x": { "type": "number", "description": "Across the picture, from 0 (left) to 1000 (right)." },
                                "y": { "type": "number", "description": "Down the picture, from 0 (top) to 1000 (bottom)." },
                                "to_x": { "type": "number", "description": "drag: where it ends." },
                                "to_y": { "type": "number" },
                                "text": { "type": "string", "description": "type: the text." },
                                "keys": { "type": "string", "description": "press: a key or shortcut such as enter or ctrl+s, several apart by spaces. hold: keys held together, such as w+space." },
                                "amount": { "type": "integer", "description": "scroll: notches down, or up when negative." },
                                "ms": { "type": "integer", "description": "hold and wait: how long, at most 30000." }
                            },
                            "required": ["do"]
                        }
                    },
                    "wait_ms": { "type": "integer", "description": "How long to let the screen settle before the picture, default 700. A program that was just started is waited for until its window shows and it has begun to draw." },
                    "picture": { "type": "boolean", "description": "false: only the text, when you do not need to see it." },
                    "gpu": { "type": "boolean", "description": "With command. true: the program draws with the graphics card. Leave it out unless the processor is too slow for what you want to see, because the card may be busy with the model or other work." },
                    "width": { "type": "integer", "description": format!("Width of the screen in pixels when it is opened, default {WIDTH}, at most 1920.") },
                    "height": { "type": "integer", "description": format!("Height, default {HEIGHT}, at most 1200.") },
                    "close": { "type": "boolean", "description": "true: end all programs and close the screen. With command: do that first and start afresh, for example after you changed the program." }
                }
            }
        }
    })
}

const ACTIONS: [&str; 10] = ["click", "double_click", "right_click", "move", "drag", "scroll", "type", "press", "hold", "wait"];

/// One step, checked before anything is done.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Click { at: (f64, f64), button: u8, times: u8 },
    Move((f64, f64)),
    Drag((f64, f64), (f64, f64)),
    Scroll(Option<(f64, f64)>, i64),
    Type(String),
    Press(Vec<crate::computer::keys::Chord>),
    Hold(Vec<String>, u64),
    Wait(u64),
}

fn number(one: Option<&Value>) -> Option<f64> {
    let one = one?;
    one.as_f64().or_else(|| one.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

fn yes(call: &Value, key: &str) -> Option<bool> {
    match call.get(key)? {
        Value::Bool(on) => Some(*on),
        Value::String(word) => Some(word.trim().eq_ignore_ascii_case("true")),
        _ => None,
    }
}

fn command_in(call: &Value) -> Option<String> {
    call.get("command").and_then(Value::as_str).filter(|one| !one.trim().is_empty()).map(str::to_string)
}

/// Whether a call starts a program, which counts as a command of the chat.
pub fn starts_a_program(raw: &str) -> bool {
    serde_json::from_str::<Value>(raw).is_ok_and(|call| command_in(&call).is_some())
}

// The list of the steps. Small models write it as a text, or send one step without a list.
fn listed(call: &Value) -> Vec<Value> {
    let read;
    let held = match call.get("steps") {
        Some(Value::String(text)) => {
            read = serde_json::from_str(text).unwrap_or(Value::Null);
            &read
        }
        Some(other) => other,
        None => return Vec::new(),
    };
    match held {
        Value::Array(all) => all.clone(),
        Value::Object(_) => vec![held.clone()],
        _ => Vec::new(),
    }
}

fn place(one: &Value, x: &str, y: &str) -> Result<(f64, f64), String> {
    let (Some(across), Some(down)) = (number(one.get(x)), number(one.get(y))) else {
        return Err(format!("needs {x} and {y}, from 0 to 1000"));
    };
    if ![across, down].iter().all(|n| (0.0..=1000.0).contains(n)) {
        return Err(format!("{x} and {y} go from 0 to 1000 across and down the picture, whatever its size in pixels"));
    }
    Ok((across, down))
}

fn step_of(one: &Value) -> Result<Step, String> {
    let word = one.get("do").or_else(|| one.get("action")).and_then(Value::as_str).unwrap_or_default().trim().to_lowercase();
    let text = |key: &str| one.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    let ms = |usual: f64| number(one.get("ms")).unwrap_or(usual).clamp(0.0, 30_000.0) as u64;
    let click = |button, times| place(one, "x", "y").map(|at| Step::Click { at, button, times });
    match word.as_str() {
        "click" => click(1, 1),
        "double_click" => click(1, 2),
        "right_click" => click(3, 1),
        "move" => place(one, "x", "y").map(Step::Move),
        "drag" => Ok(Step::Drag(place(one, "x", "y")?, place(one, "to_x", "to_y")?)),
        "scroll" => {
            let at = if one.get("x").is_some() { Some(place(one, "x", "y")?) } else { None };
            Ok(Step::Scroll(at, number(one.get("amount")).unwrap_or(3.0).clamp(-50.0, 50.0) as i64))
        }
        "type" => {
            let text = text("text").ok_or("needs the text")?;
            match crate::computer::keys::typed_text_problem(text) {
                Some(wrong) => Err(wrong.to_string()),
                None => Ok(Step::Type(text.to_string())),
            }
        }
        "press" => crate::computer::keys::parse_keys(one.get("keys").or_else(|| one.get("key")).unwrap_or(&Value::Null)).map(Step::Press),
        "hold" => {
            let keys = text("keys").or_else(|| text("key")).ok_or("needs the keys")?;
            let keys: Result<Vec<String>, String> = keys.split(['+', ' ', ',']).filter(|key| !key.is_empty()).map(crate::computer::keys::canonical_key).collect();
            let keys = keys?;
            if keys.is_empty() || keys.iter().any(|key| key.starts_with("shift+")) {
                return Err(String::from("needs plain keys, such as w+space"));
            }
            Ok(Step::Hold(keys, ms(500.0)))
        }
        "wait" => Ok(Step::Wait(ms(1000.0))),
        other => Err(format!("\"{other}\" is no step; there are {}", ACTIONS.join(", "))),
    }
}

fn steps_of(call: &Value) -> Result<Vec<Step>, String> {
    let all = listed(call);
    if all.is_empty() && !matches!(call.get("steps"), None | Some(Value::Null)) && call["steps"] != json!([]) {
        return Err(String::from("steps could not be read: it has to be a list of objects such as {\"do\": \"click\", \"x\": 500, \"y\": 500}. Nothing was done."));
    }
    if all.len() > MOST_STEPS {
        return Err(format!("At most {MOST_STEPS} steps go into one call. Nothing was done."));
    }
    all.iter().enumerate().map(|(n, one)| step_of(one).map_err(|why| format!("Step {}: {why}. Nothing was done.", n + 1))).collect()
}

/// What a call does, one thing on each line, for its block. The call may not be finished yet.
pub fn words(raw: &str) -> String {
    let Ok(call) = serde_json::from_str::<Value>(raw) else {
        return tools::partial_text(raw.trim_start(), "command");
    };
    let mut lines = Vec::new();
    if yes(&call, "close") == Some(true) {
        lines.push(String::from("close the screen"));
    }
    if let Some(command) = command_in(&call) {
        lines.push(command);
        if yes(&call, "gpu") == Some(true) {
            lines.push(String::from("on the graphics card"));
        }
    }
    lines.extend(listed(&call).iter().map(|one| {
        let word = one.get("do").or_else(|| one.get("action")).and_then(Value::as_str).unwrap_or("step").replace('_', " ");
        let said = |key: &str| one.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        match word.as_str() {
            "type" => format!("type “{}”", said("text")),
            "press" | "hold" => format!("{word} {}", said("keys")),
            _ => match (number(one.get("x")), number(one.get("y"))) {
                (Some(x), Some(y)) => format!("{word} at {x}, {y}"),
                _ => word,
            },
        }
    }));
    if lines.is_empty() {
        lines.push(String::from("look at the screen"));
    }
    lines.join("\n")
}

fn refused(reason: impl Into<String>) -> Opening {
    Opening { report: tools::Report { ok: false, output: reason.into() }, pictures: Vec::new() }
}

/// What a call is made for.
pub struct Around<'a> {
    pub chat: &'a str,
    pub workdir: &'a Path,
    /// The model can be shown pictures.
    pub sees: bool,
    /// The sandbox of the chat is on.
    pub jailed: bool,
    pub access: Access,
    pub watch: &'a Watch,
}

pub fn run(raw: &str, around: &Around) -> Opening {
    let Ok(call @ Value::Object(_)) = serde_json::from_str::<Value>(raw) else {
        return refused("The call could not be read.");
    };
    let steps = match steps_of(&call) {
        Ok(steps) => steps,
        Err(why) => return refused(why),
    };
    if let Some(problem) = problem() {
        return refused(format!("{problem} Tell the user, and do not look for a way around it."));
    }
    system::run(&call, &steps, around)
}

/// The screen of a chat and all that runs on it ends. Nothing is waited for.
pub fn end(chat: &str) {
    system::end(chat);
}

/// Every screen ends, and is gone when this returns.
pub fn end_all() {
    system::end_all();
}

#[cfg(target_os = "linux")]
#[path = "virtualscreen/linux.rs"]
mod system;

#[cfg(not(target_os = "linux"))]
mod system {
    use super::*;
    pub fn run(_: &Value, _: &[Step], _: &Around) -> Opening {
        refused("The virtual screen works on Linux only.")
    }
    pub fn end(_: &str) {}
    pub fn end_all() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_checked_whole_before_anything_is_done() {
        let said = |steps: Value| steps_of(&json!({ "steps": steps }));
        for (steps, part) in [
            (json!([{ "do": "wait" }, { "do": "click", "x": 5 }]), "Step 2: needs x and y"),
            (json!([{ "do": "click", "x": 1279, "y": 5 }]), "from 0 to 1000"),
            (json!([{ "do": "jump" }]), "\"jump\" is no step"),
            (json!([{ "do": "type" }]), "needs the text"),
            (json!([{ "do": "press", "keys": "nokey" }]), "is not a key"),
            (json!([{ "do": "hold", "keys": "?" }]), "plain keys"),
            (json!("click the button"), "could not be read"),
            (json!(vec![json!({ "do": "wait" }); 41]), "At most 40"),
        ] {
            let why = said(steps).unwrap_err();
            assert!(why.contains(part) && why.contains("Nothing was done"), "{why}");
        }
        assert_eq!(said(json!([])), Ok(vec![]));
        assert_eq!(steps_of(&json!({})), Ok(vec![]));
        // As small models write it: the list as a text, one step without a list, numbers as texts.
        assert_eq!(said(json!("[{\"do\":\"wait\",\"ms\":\"50\"}]")), Ok(vec![Step::Wait(50)]));
        assert_eq!(said(json!({ "action": "click", "x": "10", "y": 20 })), Ok(vec![Step::Click { at: (10.0, 20.0), button: 1, times: 1 }]));
        assert_eq!(said(json!([{ "do": "hold", "keys": "W+Space", "ms": 99_999 }])), Ok(vec![Step::Hold(vec!["w".into(), "space".into()], 30_000)]));
    }

    #[test]
    fn a_call_is_told_in_words() {
        let raw = json!({ "command": "./game", "close": true, "steps": [{ "do": "double_click", "x": 5, "y": 6 }, { "do": "type", "text": "hi" }, { "do": "press", "keys": "enter" }] }).to_string();
        assert_eq!(words(&raw), "close the screen\n./game\ndouble click at 5, 6\ntype “hi”\npress enter");
        assert_eq!(words("{}"), "look at the screen");
        assert_eq!(words("{\"command\": \"./ga"), "./ga");
        assert!(starts_a_program(&raw) && !starts_a_program("{\"command\": \" \"}") && !starts_a_program("{}"));
    }
}

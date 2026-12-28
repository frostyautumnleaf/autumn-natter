//! The computer tool's arguments, in whatever dialect a model learned, as validated actions.
//! A port of Unsloth Studio's `computer_use/actions.py`.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use super::keys::{chord_text, parse_keys, typed_text_problem, Chord, MAX_REPEAT};
use serde_json::Value;

pub const MAX_ACTIONS: usize = 8;
pub const MAX_TEXT_CHARS: usize = 4000;
pub const MAX_WAIT_S: f64 = 10.0;
pub const MAX_SCROLL: i64 = 30;
pub const MAX_APP_NAME_CHARS: usize = 80;
/// Past any screenshot or 0-1000 grid: a mistake, not a far corner.
const MAX_COORDINATE: f64 = 20_000.0;

pub const ACTIONS: [&str; 12] = [
    "screenshot",
    "zoom",
    "click",
    "double_click",
    "right_click",
    "move",
    "drag",
    "scroll",
    "type",
    "key",
    "wait",
    "open_app",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Screenshot { display: Option<u32> },
    /// The helper view: the screenshot with rulers, and nine crops of it. Only the `computer_assist` tool makes it.
    Assist { display: Option<u32> },
    Cursor,
    Zoom { region: [f64; 4], display: Option<u32> },
    Click { x: f64, y: f64, button: &'static str, count: u8, mods: Vec<&'static str> },
    Move { x: f64, y: f64 },
    Drag { x: f64, y: f64, to_x: f64, to_y: f64 },
    Scroll { at: Option<(f64, f64)>, dx: i64, dy: i64 },
    Type { text: String, submit: bool },
    Key { chords: Vec<Chord>, repeat: u32 },
    Wait { seconds: f64 },
    OpenApp { name: String },
}

impl Action {
    /// The ops that put input on the desktop.
    pub fn is_input(&self) -> bool {
        matches!(
            self,
            Action::Click { .. }
                | Action::Move { .. }
                | Action::Drag { .. }
                | Action::Scroll { .. }
                | Action::Type { .. }
                | Action::Key { .. }
        )
    }
}

fn op_alias(op: &str) -> &str {
    match op {
        "left_click" | "single_click" | "tap" | "mouse_click" | "click_mouse" | "left_single" => "click",
        "left_double" | "doubleclick" | "double_tap" => "double_click",
        "right_single" | "rightclick" | "context_click" => "right_click",
        "mouse_move" | "move_mouse" | "move_to" | "hover" => "move",
        "left_click_drag" | "drag_and_drop" | "drag_mouse" | "swipe" => "drag",
        "keypress" | "key_press" | "press_key" | "press_keys" | "press" | "hotkey" | "shortcut" => "key",
        "type_text" | "input_text" | "write" | "paste_text" => "type",
        "take_screenshot" | "capture" | "see" => "screenshot",
        "sleep" => "wait",
        "launch_app" | "launch" | "open_application" | "application" | "app" => "open_app",
        "cursor_position" => "cursor",
        other => other,
    }
}

fn number(raw: &Value, what: &str) -> Result<f64, String> {
    let bad = || format!("{what} must be a number.");
    let value = match raw {
        Value::Bool(_) | Value::Null | Value::Array(_) | Value::Object(_) => return Err(bad()),
        Value::Number(n) => n.as_f64().ok_or_else(bad)?,
        Value::String(text) => text.trim().parse::<f64>().map_err(|_| bad())?,
    };
    if value.is_finite() {
        Ok(value)
    } else {
        Err(bad())
    }
}

fn coordinate(raw: &Value, what: &str) -> Result<f64, String> {
    let value = number(raw, what)?;
    if !(0.0..=MAX_COORDINATE).contains(&value) {
        return Err(format!("{what} is off the screen."));
    }
    Ok(value)
}

fn numbers_in(value: &Value) -> Option<Vec<f64>> {
    match value {
        Value::Object(map) => {
            if map.contains_key("x") && map.contains_key("y") {
                Some(vec![number(&map["x"], "x").ok()?, number(&map["y"], "y").ok()?])
            } else {
                None
            }
        }
        Value::Array(items) => {
            let flat: Vec<&Value> = if !items.is_empty() && items.iter().all(Value::is_array) {
                items.iter().flat_map(|item| item.as_array().into_iter().flatten()).collect()
            } else {
                items.iter().collect()
            };
            flat.into_iter().map(|item| number(item, "a coordinate").ok()).collect()
        }
        Value::String(text) => {
            let mut found = Vec::new();
            let bytes: Vec<char> = text.chars().collect();
            let mut at = 0;
            while at < bytes.len() {
                // -?\d+(?:\.\d+)?
                let start = at;
                let mut cursor = at;
                if bytes[cursor] == '-' {
                    cursor += 1;
                }
                let digits = cursor;
                while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                    cursor += 1;
                }
                if cursor == digits {
                    at = start + 1;
                    continue;
                }
                if cursor + 1 < bytes.len() && bytes[cursor] == '.' && bytes[cursor + 1].is_ascii_digit() {
                    cursor += 1;
                    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                        cursor += 1;
                    }
                }
                if let Ok(n) = bytes[start..cursor].iter().collect::<String>().parse::<f64>() {
                    found.push(n);
                }
                at = cursor;
            }
            (!found.is_empty()).then_some(found)
        }
        _ => None,
    }
}

fn as_point(value: &Value) -> Option<(f64, f64)> {
    let numbers = numbers_in(value)?;
    match numbers.len() {
        2 => Some((numbers[0], numbers[1])),
        4 => Some(((numbers[0] + numbers[2]) / 2.0, (numbers[1] + numbers[3]) / 2.0)),
        _ => None,
    }
}

const POINT_KEYS: [&str; 7] =
    ["coordinate", "coordinates", "position", "point", "location", "loc", "start_box"];
const END_POINT_KEYS: [&str; 7] =
    ["end_coordinate", "end", "to", "target", "end_box", "end_point", "destination"];
const START_POINT_KEYS: [&str; 5] =
    ["start_coordinate", "start", "from", "start_point", "startCoordinate"];

fn present<'a>(raw: &'a Value, key: &str) -> Option<&'a Value> {
    raw.get(key).filter(|value| !value.is_null())
}

fn xy(raw: &Value, prefix: &str) -> Result<Option<(f64, f64)>, String> {
    let (x, y) = (present(raw, &format!("{prefix}x")), present(raw, &format!("{prefix}y")));
    let empty = |v: &Value| v.as_str() == Some("");
    match (x, y) {
        (Some(x), Some(y)) if !empty(x) && !empty(y) => Ok(Some((
            coordinate(x, &format!("{prefix}x"))?,
            coordinate(y, &format!("{prefix}y"))?,
        ))),
        _ => Ok(None),
    }
}

fn named(raw: &Value, keys: &[&str]) -> Result<Option<(f64, f64)>, String> {
    for key in keys {
        if let Some(value) = present(raw, key) {
            let Some(point) = as_point(value) else {
                return Err(format!("{key} must be a point such as [640, 360]."));
            };
            return Ok(Some((coordinate(&Value::from(point.0), "x")?, coordinate(&Value::from(point.1), "y")?)));
        }
    }
    Ok(None)
}

fn point(raw: &Value) -> Result<Option<(f64, f64)>, String> {
    match xy(raw, "")? {
        Some(found) => Ok(Some(found)),
        None => named(raw, &POINT_KEYS),
    }
}

fn need_point(raw: &Value, op: &str) -> Result<(f64, f64), String> {
    point(raw)?.ok_or_else(|| format!("{op} needs x and y, taken from the latest screenshot."))
}

fn modifiers(raw: &Value) -> Result<Vec<&'static str>, String> {
    let held = ["modifiers", "hold_keys", "holdKeys"]
        .iter()
        .filter_map(|key| raw.get(*key))
        .find(|value| {
            !(value.is_null()
                || value.as_str() == Some("")
                || value.as_array().is_some_and(Vec::is_empty))
        });
    let Some(held) = held else { return Ok(Vec::new()) };
    let joined = match held {
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string).unwrap_or_else(|| item.to_string()))
            .collect::<Vec<_>>()
            .join("+"),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let chords = parse_keys(&Value::String(joined))?;
    let first = &chords[0];
    if first.key.is_some() {
        return Err(String::from("modifiers takes only ctrl, alt, shift or cmd."));
    }
    Ok(first.mods.clone())
}

fn whole(raw: Option<&Value>, what: &str, low: i64, high: i64, default: i64) -> Result<i64, String> {
    let Some(raw) = raw.filter(|value| !value.is_null() && value.as_str() != Some("")) else {
        return Ok(default);
    };
    let value = number(raw, what)?;
    if value.fract() != 0.0 {
        return Err(format!("{what} must be a whole number."));
    }
    Ok((value as i64).clamp(low, high))
}

fn scroll(raw: &Value) -> Result<Action, String> {
    let at = point(raw)?;
    let direction = present(raw, "direction")
        .or_else(|| present(raw, "scroll_direction"))
        .map(|value| value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()))
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let amount = ["amount", "scroll_amount", "scrollCount", "clicks"]
        .iter()
        .find_map(|key| raw.get(*key).filter(|v| !v.is_null()));
    let (mut dx, mut dy) = (0i64, 0i64);
    if !direction.is_empty() {
        if !matches!(direction.as_str(), "up" | "down" | "left" | "right") {
            return Err(String::from("direction must be \"up\", \"down\", \"left\" or \"right\"."));
        }
        let notches = whole(amount, "amount", 1, MAX_SCROLL, 3)?;
        dx = match direction.as_str() { "left" => -notches, "right" => notches, _ => 0 };
        dy = match direction.as_str() { "up" => -notches, "down" => notches, _ => 0 };
    } else {
        // OpenAI's scroll_x / scroll_y and Qwen's pixels are pixel distances; a notch is about 100.
        for (key, axis) in [("scroll_x", 'x'), ("scroll_y", 'y'), ("pixels", 'q')] {
            let Some(value) = raw.get(key).filter(|v| !v.is_null() && v.as_str() != Some("")) else {
                continue;
            };
            let pixels = number(value, key)?;
            if pixels == 0.0 {
                continue;
            }
            // Python's round() rounds halves to even.
            let size = ((pixels.abs() / 100.0).round_ties_even() as i64).clamp(1, MAX_SCROLL);
            let notches = if pixels < 0.0 { -size } else { size };
            match axis {
                'x' => dx = notches,
                'y' => dy = notches,
                _ => dy = -notches,
            }
        }
        if dx == 0 && dy == 0 {
            return Err(String::from("scroll needs a direction: \"up\", \"down\", \"left\" or \"right\"."));
        }
    }
    Ok(Action::Scroll { at, dx, dy })
}

fn drag(raw: &Value) -> Result<Action, String> {
    let (start, end);
    if let Some(path) = raw.get("path").and_then(Value::as_array).filter(|p| p.len() >= 2) {
        let points: Vec<Option<(f64, f64)>> = path.iter().map(as_point).collect();
        if points.iter().any(Option::is_none) {
            return Err(String::from("path must be a list of points such as [[10, 20], [200, 20]]."));
        }
        start = points[0];
        end = points[points.len() - 1];
    } else {
        let mut first = match xy(raw, "")? {
            Some(found) => Some(found),
            None => named(raw, &START_POINT_KEYS)?,
        };
        let mut last = match xy(raw, "to_")? {
            Some(found) => Some(found),
            None => named(raw, &END_POINT_KEYS)?,
        };
        let other = named(raw, &POINT_KEYS)?;
        if first.is_none() {
            first = other;
        } else if last.is_none() {
            last = other;
        }
        start = first;
        end = last;
    }
    let (Some(start), Some(end)) = (start, end) else {
        return Err(String::from("drag needs x and y to start from, and to_x and to_y to end at."));
    };
    Ok(Action::Drag {
        x: coordinate(&Value::from(start.0), "x")?,
        y: coordinate(&Value::from(start.1), "y")?,
        to_x: coordinate(&Value::from(end.0), "to_x")?,
        to_y: coordinate(&Value::from(end.1), "to_y")?,
    })
}

fn zoom(raw: &Value) -> Result<Action, String> {
    let region = present(raw, "region").or_else(|| present(raw, "box"));
    let numbers = region.and_then(numbers_in);
    let Some(numbers) = numbers.filter(|n| n.len() == 4) else {
        return Err(String::from("zoom needs region: [left, top, right, bottom] in the latest screenshot."));
    };
    let mut out = [0.0; 4];
    for (slot, n) in out.iter_mut().zip(numbers) {
        *slot = coordinate(&Value::from(n), "region")?;
    }
    if out[2] - out[0] < 1.0 || out[3] - out[1] < 1.0 {
        return Err(String::from("region is empty: right and bottom must be past left and top."));
    }
    let display = match present(raw, "display") {
        Some(value) if value.as_str() != Some("") => Some(whole(Some(value), "display", 1, 16, 1)? as u32),
        _ => None,
    };
    Ok(Action::Zoom { region: out, display })
}

fn text_action(raw: &Value) -> Result<Action, String> {
    let text = present(raw, "text").or_else(|| present(raw, "content"));
    let Some(text) = text.and_then(Value::as_str).filter(|t| !t.is_empty()) else {
        return Err(String::from("type needs text."));
    };
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!("text is longer than {MAX_TEXT_CHARS} characters."));
    }
    // One kind of line end, so a CRLF is one Enter, here and in every backend.
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut submit = raw.get("submit") == Some(&Value::Bool(true))
        || raw.get("press_enter") == Some(&Value::Bool(true));
    // UI-TARS ends the text with a newline to submit it.
    if text.ends_with('\n') && !text[..text.len() - 1].contains('\n') {
        text.pop();
        submit = true;
    }
    if let Some(problem) = typed_text_problem(&text) {
        return Err(problem.to_string());
    }
    if text.is_empty() && !submit {
        return Err(String::from("type needs text."));
    }
    Ok(Action::Type { text, submit })
}

fn key_action(raw: &Value) -> Result<Action, String> {
    let mut value = Value::Null;
    for name in ["keys", "key", "combo", "combination", "text"] {
        if let Some(found) = raw.get(name) {
            let empty = found.is_null()
                || found.as_str() == Some("")
                || found.as_array().is_some_and(Vec::is_empty);
            if !empty {
                value = found.clone();
                break;
            }
        }
    }
    let chords = parse_keys(&value)?;
    let repeat = whole(raw.get("repeat"), "repeat", 1, MAX_REPEAT, 1)? as u32;
    Ok(Action::Key { chords, repeat })
}

fn one(raw: &Value) -> Result<Action, String> {
    if !raw.is_object() {
        return Err(String::from("each action is an object with an action name."));
    }
    let name = match raw.get("action") {
        Some(Value::Null) | None => match raw.get("type") {
            Some(Value::String(text)) => Some(Value::String(text.clone())),
            _ => raw.get("op").cloned(),
        },
        other => other.cloned(),
    };
    let shown = match &name {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let lowered = shown.trim().to_lowercase().replace('-', "_").replace(' ', "_");
    let op = op_alias(&lowered).to_string();
    match op.as_str() {
        "screenshot" | "assist" => {
            let display = match present(raw, "display") {
                Some(value) if value.as_str() != Some("") => Some(whole(Some(value), "display", 1, 16, 1)? as u32),
                _ => None,
            };
            Ok(if op == "assist" { Action::Assist { display } } else { Action::Screenshot { display } })
        }
        "cursor" => Ok(Action::Cursor),
        "zoom" => zoom(raw),
        "click" | "double_click" | "right_click" | "middle_click" | "triple_click" => {
            let (x, y) = need_point(raw, &op)?;
            let mut button = present(raw, "button")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("left")
                .trim()
                .to_lowercase();
            let count_raw = ["count", "clicks", "clickCount"].iter().find_map(|key| raw.get(*key));
            let mut count = whole(count_raw, "count", 1, 3, 1)?;
            match op.as_str() {
                "double_click" => count = 2,
                "triple_click" => count = 3,
                "right_click" => button = String::from("right"),
                "middle_click" => button = String::from("middle"),
                _ => {}
            }
            if button == "wheel" {
                button = String::from("middle");
            }
            let button = match button.as_str() {
                "left" => "left",
                "right" => "right",
                "middle" => "middle",
                _ => return Err(String::from("button must be \"left\", \"right\" or \"middle\".")),
            };
            Ok(Action::Click { x, y, button, count: count as u8, mods: modifiers(raw)? })
        }
        "move" => {
            let (x, y) = need_point(raw, "move")?;
            Ok(Action::Move { x, y })
        }
        "drag" => drag(raw),
        "scroll" => scroll(raw),
        "type" => text_action(raw),
        "key" => key_action(raw),
        "wait" => {
            let seconds = present(raw, "seconds")
                .or_else(|| present(raw, "duration"))
                .or_else(|| present(raw, "time"))
                .cloned()
                .unwrap_or_else(|| Value::from(1));
            Ok(Action::Wait { seconds: number(&seconds, "seconds")?.clamp(0.0, MAX_WAIT_S) })
        }
        "open_app" => {
            let app = ["name", "app", "application", "text"]
                .iter()
                .find_map(|key| raw.get(*key).and_then(Value::as_str).filter(|s| !s.is_empty()))
                .unwrap_or("");
            let app = app.split_whitespace().collect::<Vec<_>>().join(" ");
            if app.is_empty() {
                return Err(String::from("open_app needs name: the application to open or bring to the front."));
            }
            if app.chars().count() > MAX_APP_NAME_CHARS {
                return Err(String::from("name is too long for an application name."));
            }
            Ok(Action::OpenApp { name: app })
        }
        "" => Err(format!("action is missing. Use one of: {}.", ACTIONS.join(", "))),
        _ => Err(format!("'{shown}' is not an action. Use one of: {}.", ACTIONS.join(", "))),
    }
}

pub fn parse_actions(arguments: &Value) -> Result<Vec<Action>, String> {
    let Some(map) = arguments.as_object() else {
        return Err(String::from("arguments must be an object with an action."));
    };
    let batch = ["then", "actions", "steps"]
        .iter()
        .find_map(|key| map.get(*key).and_then(Value::as_array));
    let filled = |key: &str| {
        map.get(key).is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
    };
    let has_first = filled("action")
        || filled("op")
        || map.get("type").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty());
    let mut raws: Vec<&Value> = Vec::new();
    if has_first || batch.is_none() {
        raws.push(arguments);
    }
    if let Some(batch) = batch {
        raws.extend(batch.iter());
    }
    if raws.is_empty() {
        return Err(format!("action is missing. Use one of: {}.", ACTIONS.join(", ")));
    }
    if raws.len() > MAX_ACTIONS {
        return Err(format!("at most {MAX_ACTIONS} actions in one call."));
    }
    raws.into_iter().map(one).collect()
}

/// Python's `{:g}`.
pub fn g(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e16 {
        return format!("{}", value as i64);
    }
    let text = format!("{value:.6e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-4..6).contains(&exponent) {
        let digits = (5 - exponent).max(0) as usize;
        let fixed = format!("{value:.digits$}");
        return fixed.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

/// One action in a few words. Typed text is never included in full.
pub fn describe(action: &Action) -> String {
    match action {
        Action::Click { x, y, button, count, mods } => {
            let mut kind = match *button {
                "right" => "Right-click",
                "middle" => "Middle-click",
                _ => "Click",
            };
            if *count == 2 {
                kind = "Double-click";
            } else if *count == 3 {
                kind = "Triple-click";
            }
            let held = mods.join("+");
            format!(
                "{kind} at ({}, {}){}",
                g(*x),
                g(*y),
                if held.is_empty() { String::new() } else { format!(" holding {held}") }
            )
        }
        Action::Move { x, y } => format!("Move the pointer to ({}, {})", g(*x), g(*y)),
        Action::Drag { x, y, to_x, to_y } => {
            format!("Drag from ({}, {}) to ({}, {})", g(*x), g(*y), g(*to_x), g(*to_y))
        }
        Action::Scroll { dx, dy, .. } => {
            let mut parts = Vec::new();
            if *dy != 0 {
                parts.push(format!("{} {}", if *dy > 0 { "down" } else { "up" }, dy.abs()));
            }
            if *dx != 0 {
                parts.push(format!("{} {}", if *dx > 0 { "right" } else { "left" }, dx.abs()));
            }
            format!("Scroll {}", parts.join(" and "))
        }
        Action::Type { text, submit } => {
            let preview = if text.chars().count() <= 40 {
                text.clone()
            } else {
                format!("{}...", text.chars().take(37).collect::<String>())
            };
            let breaks = text.matches('\n').count();
            let breaks = match breaks {
                0 => String::new(),
                1 => String::from(" (with 1 Enter between lines)"),
                n => format!(" (with {n} Enters between lines)"),
            };
            format!("Type \"{preview}\"{breaks}{}", if *submit { " and press Enter" } else { "" })
        }
        Action::Key { chords, repeat } => {
            let keys = chords.iter().map(chord_text).collect::<Vec<_>>().join(" ");
            format!("Press {keys}{}", if *repeat > 1 { format!(" x{repeat}") } else { String::new() })
        }
        Action::Wait { seconds } => format!("Wait {}s", g(*seconds)),
        Action::OpenApp { name } => format!("Open {name}"),
        Action::Zoom { .. } => String::from("Zoom in on the screen"),
        Action::Cursor => String::from("Read the pointer position"),
        Action::Screenshot { .. } => String::from("Take a screenshot"),
        Action::Assist { .. } => String::from("Look at the screen with the helper view"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(value: Value) -> Vec<Action> {
        parse_actions(&value).unwrap()
    }

    #[test]
    fn dialects_land_on_the_same_actions() {
        assert_eq!(parse(json!({"action": "left_click", "coordinate": [10, 20]})), parse(json!({"action": "click", "x": 10, "y": 20})));
        assert_eq!(
            parse(json!({"action": "scroll", "x": 5, "y": 6, "scroll_y": 250})),
            vec![Action::Scroll { at: Some((5.0, 6.0)), dx: 0, dy: 2 }]
        );
        assert_eq!(parse(json!({"type": "type", "text": "hi\n"})), vec![Action::Type { text: "hi".into(), submit: true }]);
        assert_eq!(
            parse(json!({"action": "drag", "path": [[1, 2], [3, 4], [5, 6]]})),
            vec![Action::Drag { x: 1.0, y: 2.0, to_x: 5.0, to_y: 6.0 }]
        );
        let batch = parse(json!({"action": "click", "x": 1, "y": 2, "then": [{"action": "key", "keys": "enter"}]}));
        assert_eq!(batch.len(), 2);
        assert_eq!(parse(json!({"actions": [{"action": "wait", "seconds": 99}]})), vec![Action::Wait { seconds: 10.0 }]);
    }

    #[test]
    fn mistakes_are_named() {
        assert!(parse_actions(&json!({"action": "click"})).unwrap_err().contains("needs x and y"));
        assert!(parse_actions(&json!({"action": "dance"})).unwrap_err().contains("not an action"));
        assert!(parse_actions(&json!({"x": 1})).unwrap_err().contains("action is missing"));
        assert!(parse_actions(&json!({"action": "click", "x": 99999, "y": 1})).unwrap_err().contains("off the screen"));
        assert!(parse_actions(&json!({"action": "zoom", "region": [5, 5, 5, 9]})).unwrap_err().contains("empty"));
        let nine: Vec<Value> = (0..8).map(|_| json!({"action": "wait"})).collect();
        assert!(parse_actions(&json!({"action": "wait", "then": nine})).unwrap_err().contains("at most 8"));
    }

    #[test]
    fn words_of_an_action_match_the_originals() {
        assert_eq!(describe(&parse(json!({"action": "double_click", "x": 3.5, "y": 4}))[0]), "Double-click at (3.5, 4)");
        assert_eq!(describe(&parse(json!({"action": "key", "keys": "ctrl+a", "repeat": 2}))[0]), "Press ctrl+a x2");
    }
}

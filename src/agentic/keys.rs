//! Key names as models write them (xdotool, pyautogui, DOM, nut-js spellings) to one canonical set.
//! A port of Unsloth Studio's `computer_use/keys.py`.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

/// "cmd" is Command on macOS, the Windows key on Windows and Super on Linux.
pub const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "cmd"];
pub const MAX_CHORDS: usize = 8;
pub const MAX_REPEAT: i64 = 50;

/// Modifiers in the canonical order, then the one key (none for a bare modifier press).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: Vec<&'static str>,
    pub key: Option<String>,
}

fn alias(name: &str) -> &str {
    match name {
        "control" | "ctl" | "lctrl" | "rctrl" | "control_l" | "control_r" => "ctrl",
        "option" | "opt" | "alt_l" | "alt_r" | "lalt" | "ralt" => "alt",
        "shift_l" | "shift_r" | "lshift" | "rshift" => "shift",
        "command" | "super" | "super_l" | "super_r" | "win" | "windows" | "meta" | "os" => "cmd",
        "return" | "kp_enter" => "enter",
        "esc" => "escape",
        "back_space" => "backspace",
        "del" | "forwarddelete" => "delete",
        "ins" => "insert",
        "pgup" | "page_up" | "prior" => "pageup",
        "pgdn" | "pgdown" | "page_down" | "next" => "pagedown",
        "arrowup" | "uparrow" | "up_arrow" => "up",
        "arrowdown" | "downarrow" | "down_arrow" => "down",
        "arrowleft" | "leftarrow" | "left_arrow" => "left",
        "arrowright" | "rightarrow" | "right_arrow" => "right",
        "spacebar" => "space",
        "caps_lock" => "capslock",
        "minus" | "hyphen" => "-",
        "plus" => "+",
        "equal" | "equals" => "=",
        "comma" => ",",
        "period" | "dot" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "apostrophe" | "quote" => "'",
        "grave" | "backtick" => "`",
        "bracketleft" => "[",
        "bracketright" => "]",
        other => other,
    }
}

fn is_named_key(name: &str) -> bool {
    matches!(
        name,
        "enter"
            | "tab"
            | "space"
            | "backspace"
            | "delete"
            | "escape"
            | "up"
            | "down"
            | "left"
            | "right"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "insert"
            | "capslock"
    ) || name
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=20).contains(&n) && !name[1..].starts_with('0'))
}

/// What a US keyboard types without Shift; a chord's key has to be one physical key.
fn is_plain_char(name: &str) -> bool {
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => c.is_ascii_lowercase() || c.is_ascii_digit() || "-=[]\\;',./`".contains(c),
        _ => false,
    }
}

fn shifted(name: &str) -> Option<char> {
    let mut chars = name.chars();
    let (c, rest) = (chars.next()?, chars.next());
    if rest.is_some() {
        return None;
    }
    const FROM: &str = "~!@#$%^&*()_+{}|:\"<>?";
    const TO: &str = "`1234567890-=[]\\;',./";
    FROM.chars().position(|f| f == c).and_then(|at| TO.chars().nth(at))
}

pub fn canonical_key(raw: &str) -> Result<String, String> {
    let text = raw.trim();
    if text.is_empty() {
        if raw == " " {
            return Ok(String::from("space"));
        }
        return Err(String::from("a key name is empty."));
    }
    let lowered = text.to_lowercase();
    let name = alias(&lowered).to_string();
    if MODIFIERS.contains(&name.as_str()) || is_named_key(&name) || is_plain_char(&name) {
        return Ok(name);
    }
    if let Some(base) = shifted(&name) {
        // "ctrl+?" means the key that carries "?", pressed with Shift.
        return Ok(format!("shift+{base}"));
    }
    Err(format!(
        "'{raw}' is not a key. Use names such as enter, tab, escape, backspace, up, f5, or a single character, joined with + for a shortcut (ctrl+c)."
    ))
}

fn split_chord(text: &str) -> Vec<String> {
    if text == "+" || text == "-" {
        return vec![text.to_string()];
    }
    let mut parts: Vec<String> = text.split('+').map(str::to_string).collect();
    // "ctrl++" is Ctrl with the plus key.
    if parts.len() >= 2 && parts[parts.len() - 1].is_empty() && parts[parts.len() - 2].is_empty() {
        parts.truncate(parts.len() - 2);
        parts.push(String::from("+"));
    }
    if parts.len() == 1 && text.contains('-') && text.chars().count() > 1 {
        let dashed: Vec<&str> = text.split('-').collect();
        let head_ok = dashed[..dashed.len() - 1].iter().all(|part| {
            let lowered = part.to_lowercase();
            MODIFIERS.contains(&alias(&lowered))
        });
        if head_ok && !dashed[dashed.len() - 1].is_empty() {
            parts = dashed.into_iter().map(str::to_string).collect();
        }
    }
    parts
}

fn chord_of(names: &[String]) -> Result<Chord, String> {
    let mut mods: Vec<&'static str> = Vec::new();
    let mut key: Option<String> = None;
    for raw in names {
        let mut name = canonical_key(raw)?;
        if name.starts_with("shift+") && name.len() > 6 {
            if !mods.contains(&"shift") {
                mods.push("shift");
            }
            name = name[6..].to_string();
        }
        if let Some(found) = MODIFIERS.iter().find(|m| **m == name) {
            if !mods.contains(found) {
                mods.push(found);
            }
        } else if key.is_none() {
            key = Some(name);
        } else {
            return Err(format!(
                "'{}' holds two keys at once; a shortcut is modifiers plus one key.",
                names.join("+")
            ));
        }
    }
    Ok(Chord {
        mods: MODIFIERS.iter().copied().filter(|m| mods.contains(m)).collect(),
        key,
    })
}

pub fn parse_keys(value: &serde_json::Value) -> Result<Vec<Chord>, String> {
    use serde_json::Value;
    let chords = match value {
        Value::Array(items) => {
            let names: Vec<String> = items
                .iter()
                .filter(|item| !item.is_null())
                .map(|item| item.as_str().map(str::to_string).unwrap_or_else(|| item.to_string()))
                .filter(|name| !name.is_empty())
                .collect();
            if names.is_empty() {
                return Err(String::from("keys is empty."));
            }
            if names.iter().any(|name| name.contains('+') && name != "+") {
                names
                    .iter()
                    .map(|name| chord_of(&split_chord(name)))
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                vec![chord_of(&names)?]
            }
        }
        Value::String(text) if !text.is_empty() => {
            if text == " " {
                vec![Chord { mods: Vec::new(), key: Some(String::from("space")) }]
            } else {
                text.split_whitespace()
                    .map(|part| chord_of(&split_chord(part)))
                    .collect::<Result<Vec<_>, _>>()?
            }
        }
        _ => {
            return Err(String::from(
                "keys must name a key or shortcut, for example \"enter\" or \"ctrl+c\".",
            ))
        }
    };
    if chords.is_empty() {
        return Err(String::from("keys is empty."));
    }
    if chords.len() > MAX_CHORDS {
        return Err(format!("at most {MAX_CHORDS} shortcuts in one key action."));
    }
    Ok(chords)
}

pub fn chord_text(chord: &Chord) -> String {
    let mut parts: Vec<&str> = chord.mods.to_vec();
    if let Some(key) = &chord.key {
        parts.push(key);
    }
    parts.join("+")
}

pub fn typed_text_problem(text: &str) -> Option<&'static str> {
    // [^\x00-\x08\x0b\x0c\x0e-\x1f\x7f]: tab, line feed and carriage return are allowed.
    let bad = text.chars().any(|c| {
        matches!(c as u32, 0x00..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f | 0x7f)
    });
    bad.then_some("text has control characters; use the key action for keys such as escape.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(value: serde_json::Value) -> Vec<String> {
        parse_keys(&value).unwrap().iter().map(chord_text).collect()
    }

    #[test]
    fn spellings_of_models_become_one_name() {
        assert_eq!(text(json!("Control+C")), ["ctrl+c"]);
        assert_eq!(text(json!("Return")), ["enter"]);
        assert_eq!(text(json!("super+l")), ["cmd+l"]);
        assert_eq!(text(json!("ctrl-shift-t")), ["ctrl+shift+t"]);
        assert_eq!(text(json!("ctrl++")), ["ctrl+shift+="]);
        assert_eq!(text(json!("ctrl+?")), ["ctrl+shift+/"]);
        assert_eq!(text(json!("PageDown Tab")), ["pagedown", "tab"]);
        assert_eq!(text(json!(["ctrl", "a"])), ["ctrl+a"]);
        assert_eq!(text(json!(["ctrl+a", "ctrl+c"])), ["ctrl+a", "ctrl+c"]);
        assert_eq!(text(json!(" ")), ["space"]);
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(parse_keys(&json!("ctrl+a+b")).is_err());
        assert!(parse_keys(&json!("blorp")).is_err());
        assert!(parse_keys(&json!("")).is_err());
        assert!(parse_keys(&json!("f21")).is_err());
        assert!(typed_text_problem("a\u{1b}b").is_some());
        assert!(typed_text_problem("a\tb\n").is_none());
    }
}

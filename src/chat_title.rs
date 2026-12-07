// The tool that names the chat.
//
// A chat starts out with the first words of the first message as its name. That is rarely a
// name worth reading in the side bar a week later. This tool lets the model give the chat a
// short, one-line summary of what it is about: it is asked to do so as the very first thing it
// does in a new chat, and later only when the subject of the chat has really moved on.
//
// The call runs at once and waits for nothing. The name is written to the chat itself, so the
// side bar and the title of the window show it as soon as the call is made.
//
// The tool falls under the Tools badge, in the same section as the tasks, and has a line of its
// own in the drop-down of the badge. It is on in a fresh install.

use serde_json::{json, Value};

use crate::tools::with_rule;

// Name the model uses to name the chat.
pub const NAME: &str = "name_chat";

// The longest name. A longer one is a sentence, and a name of the side bar is one line.
pub const GREATEST: usize = 60;

// What one call came to: the report for the model, and the name to give the chat when the call
// went well.
pub struct Made {
    pub report: crate::tools::Report,
    pub title: Option<String>,
}

// The tool as the model is informed of it.
pub fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": with_rule(String::from(
                "Name this chat with a short summary of what it is about. One line, at most 60 characters, no quotes and no full stop. Call it first in a new chat, and again only when the subject has clearly changed.",
            )),
            "parameters": {
                "type": "object",
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "The name of the chat: a concise one-line summary."
                    }
                },
                "required": ["title"]
            }
        }
    })
}

// The name a call asks for, made one line of at most `GREATEST` characters, or nothing when it
// holds no words.
pub fn clean(words: &str) -> String {
    let flat = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = flat
        .trim_matches(|ch: char| matches!(ch, '"' | '\'' | '“' | '”' | '`' | '*' | '#'))
        .trim()
        .trim_end_matches(['.', '。'])
        .trim()
        .to_string();
    if flat.chars().count() <= GREATEST {
        return flat;
    }
    let cut: String = flat.chars().take(GREATEST - 1).collect();
    format!("{}…", cut.trim_end())
}

// The title the arguments of a call hold.
fn asked(arguments: &str) -> String {
    let value: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    match &value {
        Value::Object(part) => part
            .get("title")
            .or_else(|| part.get("name"))
            .or_else(|| part.get("summary"))
            .and_then(|one| one.as_str())
            .unwrap_or("")
            .to_string(),
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

// Run one call.
pub fn run(arguments: &str) -> Made {
    let title = clean(&asked(arguments));
    if title.is_empty() {
        return Made {
            report: crate::tools::Report {
                ok: false,
                output: String::from("No name was given. Call name_chat again with a \"title\" of a few words."),
            },
            title: None,
        };
    }
    Made {
        report: crate::tools::Report { ok: true, output: format!("The chat is now named: {title}") },
        title: Some(title),
    }
}

// What the block of a call that is still being written is named by: the name so far.
pub fn partial_words(arguments: &str) -> String {
    let from = match arguments.find("\"title\"") {
        Some(at) => at + "\"title\"".len(),
        None => return String::new(),
    };
    let rest = arguments[from..].trim_start_matches(|ch: char| ch == ':' || ch.is_whitespace());
    let Some(rest) = rest.strip_prefix('"') else { return String::new() };
    let mut word = String::new();
    let mut letters = rest.chars();
    while let Some(ch) = letters.next() {
        match ch {
            '\\' => {
                if let Some(next) = letters.next() {
                    word.push(next);
                }
            }
            '"' => break,
            other => word.push(other),
        }
    }
    clean(&word)
}

// The words of the program that tell the model how to use the tool.
pub fn system_prompt() -> &'static str {
    "CHAT NAME\n\n\
Use name_chat to give this chat a name. This is mandatory: the very first thing you do in a new chat, before any other tool and before you write your answer, is call name_chat with a short summary of what the user wants. After that, call it sparingly, only when the subject of the chat has clearly changed and the name no longer fits.\n\n\
The name is one line of at most 60 characters: plain words that sum up the subject, with no quotes, no full stop, no markdown and no \"Chat about\" in front."
}

// The same for a chat that is already going on when the tool is added to it: there is nothing
// mandatory about the first call, for the chat has a name.
pub fn late_prompt() -> &'static str {
    "CHAT NAME\n\n\
Use name_chat to rename this chat with a short summary, sparingly: only when the subject of the chat has clearly changed and the name no longer fits. The name is one line of at most 60 characters, with no quotes, no full stop and no markdown."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(clean("  \"Fix the login bug.\"  "), "Fix the login bug");
        assert_eq!(clean("Two\nlines\n here"), "Two lines here");
        let long = clean(&"word ".repeat(40));
        assert!(long.chars().count() <= GREATEST, "{long}");
        assert!(long.ends_with('…'));
    }

    #[test]
    fn a_call_without_words_is_refused() {
        assert!(!run("{}").report.ok);
        assert!(!run("{\"title\":\"  \"}").report.ok);
        let made = run("{\"title\":\"Plan a trip to Lisbon\"}");
        assert!(made.report.ok);
        assert_eq!(made.title.as_deref(), Some("Plan a trip to Lisbon"));
    }

    #[test]
    fn the_name_is_read_while_it_is_written() {
        assert_eq!(partial_words("{\"title\": \"Plan a tr"), "Plan a tr");
        assert_eq!(partial_words("{\"ti"), "");
    }
}

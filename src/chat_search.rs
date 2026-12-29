//! One search over every chat of every repository.
//!
//! The words are looked for as they are written, whatever their case, and a phrase in quotation marks
//! is one word. A message is found when it holds all of them. The rows of the database are looked
//! through as text first, so only a chat that can hold the words is read whole.

use regex::Regex;
use serde_json::{json, Value};

use crate::store::{Chat, Message, Repo, Store};

/// How many chats are given back, and how many places of each.
const MOST_CHATS: usize = 60;
const MOST_PLACES: usize = 4;
/// How much stands before and behind the first word in the line that is shown.
const BEFORE: usize = 36;
const LINE: usize = 170;

/// The words of a search: split at spaces, and what stands in quotation marks kept together.
pub fn words_of(asked: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (place, part) in asked.split(['"', '“', '”', '„']).enumerate() {
        if place % 2 == 1 {
            out.push(part.trim().to_string());
        } else {
            out.extend(part.split_whitespace().map(String::from));
        }
    }
    out.retain(|one| !one.is_empty());
    let mut seen = std::collections::HashSet::new();
    out.retain(|one| seen.insert(one.to_lowercase()));
    out
}

fn finder(word: &str) -> Option<Regex> {
    Regex::new(&format!("(?i){}", regex::escape(word))).ok()
}

// A word as it stands in the text of a row, which is JSON.
fn in_row(word: &str) -> String {
    let text = serde_json::to_string(word).unwrap_or_default();
    text.get(1..text.len().saturating_sub(1)).unwrap_or_default().to_string()
}

// What of a message is looked through.
fn text_of(message: &Message) -> String {
    let mut text = message.body.clone();
    if message.role == "Tool" && !message.tool.is_empty() {
        text.push('\n');
        text.push_str(&message.tool);
    }
    for file in &message.attachments {
        text.push_str("\n[");
        text.push_str(&file.name);
        text.push(']');
    }
    text
}

fn who(message: &Message) -> Option<&'static str> {
    match message.role.as_str() {
        "You" => Some("You"),
        "Assistant" => Some("Answer"),
        "Summary" => Some("Summary"),
        "Tool" => Some(match message.tool_name.as_str() {
            crate::tools::TOOL_NAME => "Terminal",
            crate::search::NAME => "Web search",
            crate::editfile::EDIT_NAME | crate::editfile::CREATE_NAME => "File",
            _ => "Tool",
        }),
        _ => None,
    }
}

// One line around the first of the words, in pieces: every second one is a word that was looked for.
fn line_of(text: &str, words: &[Regex]) -> Vec<String> {
    let first = words.iter().filter_map(|one| one.find(text)).map(|one| one.start()).min().unwrap_or(0);
    let begin = text[..first].char_indices().rev().take(BEFORE).last().map_or(first, |(at, _)| at);
    let end = text[begin..].char_indices().nth(LINE).map_or(text.len(), |(at, _)| begin + at);
    let flat = text[begin..end].split_whitespace().collect::<Vec<_>>().join(" ").replace("**", "");
    let flat = format!("{}{flat}{}", if begin > 0 { "…" } else { "" }, if end < text.len() { "…" } else { "" });
    pieces(&flat, words)
}

fn pieces(text: &str, words: &[Regex]) -> Vec<String> {
    let mut found: Vec<(usize, usize)> =
        words.iter().flat_map(|one| one.find_iter(text).map(|m| (m.start(), m.end())).collect::<Vec<_>>()).collect();
    found.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    let (mut out, mut at) = (Vec::new(), 0);
    for (start, end) in found {
        if start < at {
            continue;
        }
        out.push(text[at..start].to_string());
        out.push(text[start..end].to_string());
        at = end;
    }
    out.push(text[at..].to_string());
    out
}

struct Hit {
    rank: (u8, i64),
    value: Value,
}

fn look(chat: &Chat, words: &[Regex], repo: &str) -> Option<Hit> {
    let all = |text: &str| words.iter().all(|one| one.is_match(text));
    let title = all(&chat.meta.title);
    let mut places = Vec::new();
    let (mut count, mut spoken, mut turn) = (0usize, false, String::new());
    // What was written comes before what a tool brought.
    let mut of_tools = Vec::new();
    for message in &chat.messages {
        if message.role == "You" || message.role == "Summary" {
            turn = message.id.clone();
        }
        let Some(who) = who(message) else { continue };
        let text = text_of(message);
        if !all(&text) {
            continue;
        }
        count += 1;
        let list = if message.role == "Tool" { &mut of_tools } else { spoken = true; &mut places };
        if list.len() < MOST_PLACES {
            list.push(json!({ "id": message.id, "turn": turn, "who": who, "line": line_of(&text, words) }));
        }
    }
    if !title && count == 0 {
        return None;
    }
    places.extend(of_tools);
    places.truncate(MOST_PLACES);
    let meta = &chat.meta;
    let rank = if title { 0 } else if spoken { 1 } else { 2 };
    Some(Hit {
        rank: (rank, -meta.opened.max(meta.updated)),
        value: json!({
            "id": meta.id,
            "title": pieces(&meta.title, words),
            "repo": meta.repo_id,
            "place": if meta.archived { format!("{repo}{}Archived", if repo.is_empty() { "" } else { " · " }) } else { repo.to_string() },
            "when": crate::store::format_when(meta.updated),
            "count": count,
            "places": places,
        }),
    })
}

/// Look through every chat. `open` are the chats that are in memory only.
pub fn search(store: &Store, repos: &[Repo], open: &[Chat], asked: &str) -> Value {
    let words = words_of(asked);
    let finders: Vec<Regex> = words.iter().filter_map(|one| finder(one)).collect();
    if finders.is_empty() {
        return json!({ "asked": asked, "words": [], "chats": [], "repositories": [], "more": 0 });
    }
    let rows: Vec<Regex> = words.iter().filter_map(|one| finder(&in_row(one))).collect();
    let name_of = |id: &str| repos.iter().find(|one| one.id == id).map(|one| one.name.clone()).unwrap_or_default();
    let mut hits: Vec<Hit> = open.iter().filter_map(|chat| look(chat, &finders, "Temporary")).collect();
    store.each_chat(|data| {
        if rows.iter().all(|one| one.is_match(data)) {
            if let Ok(chat) = serde_json::from_str::<Chat>(data) {
                hits.extend(look(&chat, &finders, &name_of(&chat.meta.repo_id)));
            }
        }
    });
    hits.sort_by_key(|one| one.rank);
    let more = hits.len().saturating_sub(MOST_CHATS);
    let repositories: Vec<Value> = repos
        .iter()
        .filter(|one| finders.iter().all(|word| word.is_match(&one.name)))
        .map(|one| json!({ "id": one.id, "name": pieces(&one.name, &finders) }))
        .collect();
    json!({
        "asked": asked,
        "words": words,
        "chats": hits.into_iter().take(MOST_CHATS).map(|one| one.value).collect::<Vec<_>>(),
        "repositories": repositories,
        "more": more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(role: &str, body: &str) -> Message {
        Message { id: crate::store::new_id(), role: role.into(), body: body.into(), ..Default::default() }
    }

    #[test]
    fn a_phrase_is_one_word_and_a_word_counts_once() {
        assert_eq!(words_of("red  \"maple leaf\" Red tree"), ["red", "maple leaf", "tree"]);
        assert!(words_of(" \"\" ").is_empty());
    }

    #[test]
    fn a_message_is_found_when_it_holds_all_of_the_words() {
        let mut chat = Chat::new("", "m");
        chat.meta.title = "Leaves".into();
        chat.messages = vec![said("You", "Which TREE is Ärmel?"), said("Assistant", "The maple.\n\nIts tree is red."), said("Note", "maple tree")];
        let find = |asked: &str| {
            let words: Vec<Regex> = words_of(asked).iter().filter_map(|one| finder(one)).collect();
            look(&chat, &words, "Wood").map(|one| one.value)
        };
        let found = find("maple tree").unwrap();
        assert_eq!(found["count"], 1);
        assert_eq!(found["places"][0]["turn"], json!(chat.messages[0].id), "an answer is under its question");
        assert_eq!(found["places"][0]["line"], json!(["The ", "maple", ". Its ", "tree", " is red."]));
        assert_eq!(find("ärmel tree").unwrap()["places"][0]["who"], "You");
        assert_eq!(find("leaves").unwrap()["title"], json!(["", "Leaves", ""]));
        assert!(find("maple which").is_none(), "the words are in two messages");
    }

    #[test]
    fn a_long_text_is_cut_around_the_word() {
        let text = format!("{} NEEDLE {}", "höhe ".repeat(100), "weit ".repeat(100));
        let line = line_of(&text, &[finder("needle").unwrap()]);
        assert!(line[0].starts_with('…') && line[1] == "NEEDLE" && line[2].ends_with('…'));
        assert!(line.concat().chars().count() < 180);
        assert_eq!(in_row("say \"a\\b\""), "say \\\"a\\\\b\\\"");
    }
}

//! What the model is told of the board, and what is told of it elsewhere.

use serde_json::{json, Value};

use super::{Board, Card, Kind, Mark, ADD_NAME, CHANGE_NAME, MOST_AT_ONCE, READ_NAME};

/// How the board is used, for the head of a chat that has it. `shared` is true in an orchestra.
pub fn system_prompt(shared: bool) -> String {
    let mut words = format!(
        "THE BOARD\n\n\
         A board stands beside this chat. You and the user both put cards on it, move them and join them with threads, at the same time. Use it to brainstorm, to find the cause of a problem, to weigh a decision or to collect research. Do not use it for a plain question or a small job.\n\n\
         - A card is an idea (a guess, a suggestion, a possibility), a fact (something that was looked up, always with its source) or a question (something nobody knows yet). One thought a card, in one or two short sentences.\n\
         - Never write a guess as a fact. Look it up with your other tools, then put it up with the place you found it.\n\
         - Join cards where it says something: a fact supports or contradicts an idea, one thing leads to another. Contradictions are worth the most.\n\
         - Put cards that belong together in one group with a short name.\n\
         - A few good cards are better than many: three to six at a time, then let the user look. For ideas, come from different sides: the smallest version, the opposite, a mix with another field, one strange limit. Leave out what everybody would say first.\n\
         - Before you collect ideas for something open, such as a new project, ask one or two short questions about what the user enjoys and how much time there is, unless you know it.\n\
         - The user marks favourites and what is for later: build on the favourites. What is ruled out stays ruled out. Rule out a card yourself only with a reason, best with a fact that contradicts it.\n\
         - What the user or somebody else wrote is theirs: answer it with a card of your own.\n\
         - Changes of the user reach you with the result of your next call or with the next message. Go along with them without remark.\n\
         - In your answer name cards as [c3]: the user can press that. Do not repeat the board in the answer: say in a few sentences what stands out and what you would do next.\n\n\
         Use {ADD_NAME} for new cards, {CHANGE_NAME} to change, join, group or lay them out, and {READ_NAME} to read the board. You see ids only there, so read it before you change cards that you did not just add."
    );
    if shared {
        words.push_str("\n\nThe board is shared by the orchestrator, all players and the user. Every card carries the name of the one who wrote it, and what the others did since your last call comes with the result of your next one. Look at what is there before you add something, join your cards to those of the others, and contradict them where they are wrong.");
    }
    words
}

pub fn definitions() -> Vec<Value> {
    let kind = json!({ "type": "string", "enum": ["idea", "fact", "question"] });
    let how = json!({ "type": "string", "enum": ["supports", "contradicts", "leads_to", "relates"], "description": "What the first card does to the second." });
    vec![
        json!({ "type": "function", "function": {
            "name": ADD_NAME,
            "description": format!("Put new cards on the board beside the chat, at most {MOST_AT_ONCE} in a call. The program finds the place for them. Returns their ids. A card that is on the board already is not added again."),
            "parameters": { "type": "object", "required": ["cards"], "properties": {
                "cards": { "type": "array", "items": { "type": "object", "required": ["kind", "text"], "properties": {
                    "kind": kind,
                    "text": { "type": "string", "description": "One thought in one or two short sentences." },
                    "source": { "type": "string", "description": "Needed for a fact: a place in a file (src/main.rs:12), an address, or the exact words of a log, a command or the user." },
                    "group": { "type": "string", "description": "A short heading in plain words. Cards with the same one stand together, so give it to several." },
                    "links": { "type": "array", "description": "Threads from this card to others.", "items": { "type": "object", "required": ["to", "how"], "properties": {
                        "to": { "type": "string", "description": "The id of a card on the board such as c3, or #2 for the second card of this call." },
                        "how": how
                    } } }
                } } },
                "title": { "type": "string", "description": "What the board is about, the first time." }
            } }
        } }),
        json!({ "type": "function", "function": {
            "name": CHANGE_NAME,
            "description": "Change what is on the board: rewrite your own cards, give a source, rule a card out, group cards, join them with threads or cut one, remove your own cards, lay the board out again.",
            "parameters": { "type": "object", "properties": {
                "cards": { "type": "array", "items": { "type": "object", "required": ["card"], "properties": {
                    "card": { "type": "string", "description": "The id, such as c3." },
                    "text": { "type": "string" },
                    "kind": kind,
                    "source": { "type": "string" },
                    "group": { "type": "string" },
                    "mark": { "type": "string", "enum": ["out", "open"], "description": "out rules the card out and needs why; open takes that back." },
                    "why": { "type": "string", "description": "The reason it is ruled out, in one sentence." }
                } } },
                "connect": { "type": "array", "items": { "type": "object", "required": ["from", "to", "how"], "properties": {
                    "from": { "type": "string" }, "to": { "type": "string" }, "how": how,
                    "label": { "type": "string", "description": "A word or two on the thread, only where they say more." }
                } } },
                "disconnect": { "type": "array", "items": { "type": "object", "required": ["from", "to"], "properties": { "from": { "type": "string" }, "to": { "type": "string" } } } },
                "remove": { "type": "array", "items": { "type": "string" } },
                "layout": { "type": "string", "enum": ["clusters", "columns", "flow"], "description": "clusters: every group a patch of cards, for ideas. columns: the groups side by side, for a decision. flow: from left to right along the threads, for causes." },
                "title": { "type": "string" }
            } }
        } }),
        json!({ "type": "function", "function": {
            "name": READ_NAME,
            "description": "Read the board: all cards with their ids, sources and threads, what is ruled out, and where evidence is missing or does not fit together.",
            "parameters": { "type": "object", "properties": {
                "card": { "type": "string", "description": "Only this card, whole, with everything it is joined to and its picture." }
            } }
        } }),
    ]
}

/// The words of a call for its block in the chat.
pub fn headline(name: &str, args: &Value) -> String {
    let short = |text: &str| -> String {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() > 70 { format!("{}…", line.chars().take(69).collect::<String>()) } else { line }
    };
    match name {
        ADD_NAME => {
            let cards = args["cards"].as_array().map(Vec::as_slice).unwrap_or_default();
            let first = cards.first().and_then(|one| one["text"].as_str()).map(short).unwrap_or_default();
            if cards.len() > 1 { format!("{first} and {} more", cards.len() - 1) } else { first }
        }
        CHANGE_NAME => {
            let many = |key: &str| args[key].as_array().map_or(0, Vec::len);
            let mut parts = Vec::new();
            // One card alone is named, so the block in the chat says which.
            if let (1, Some(card)) = (many("cards"), args["cards"][0]["card"].as_str()) {
                parts.push(card.to_string());
            }
            for (key, one, more) in [("cards", "card", "cards"), ("connect", "new thread", "new threads"), ("disconnect", "thread cut", "threads cut"), ("remove", "card removed", "cards removed")] {
                match many(key) {
                    0 => {}
                    1 if key == "cards" => {}
                    1 => parts.push(format!("1 {one}")),
                    n => parts.push(format!("{n} {more}")),
                }
            }
            if args["layout"].is_string() {
                parts.push("new layout".into());
            }
            parts.join(", ")
        }
        _ => args["card"].as_str().unwrap_or_default().to_string(),
    }
}

pub(super) fn markdown_line(board: &Board, card: &Card) -> String {
    let kind = match card.kind {
        Kind::Idea => "",
        Kind::Fact => "**Fact:** ",
        Kind::Question => "**Question:** ",
    };
    let mark = match card.mark {
        Mark::Favourite => " ★",
        Mark::Later => " (later)",
        _ => "",
    };
    let mut line = format!("- {kind}{}{mark}", card.text.replace('\n', "  \n  "));
    if !card.source.is_empty() {
        line.push_str(&format!("  \n  Source: {}", card.source.replace('\n', " ")));
    }
    if card.mark == Mark::Out && !card.why.is_empty() {
        line.push_str(&format!("  \n  Because: {}", card.why));
    }
    for thread in board.threads.iter().filter(|one| one.from == card.id) {
        if let Some(other) = board.card(&thread.to) {
            line.push_str(&format!("\n  - {} “{}”", thread.how.word(), super::one_line(&other.text, 80)));
        }
    }
    line
}

/// What the user asks of the model with a press on cards: the message, as they would write it.
pub fn asked(what: &str, cards: &[&Card], words: &str) -> Option<String> {
    let named = |card: &&Card| {
        let text = if card.text.is_empty() { String::from("the picture") } else { format!("“{}”", super::one_line(&card.text, 160)) };
        format!("[{}] {text}", card.id)
    };
    let list = cards.iter().map(|one| named(one)).collect::<Vec<_>>().join(", ");
    let one = cards.len() == 1;
    let message = match what {
        "more" => format!("On the board: give me four to six more ideas in the direction of {list}. Come from different sides, such as the smallest version, the opposite, a mix with another field or one strange limit."),
        "combine" => format!("On the board: combine {list} into two or three new ideas that are better than each of them alone, and join them to where they come from."),
        "grow" => format!("On the board: open {list} up into branches: what it is, who it is for, the best thing about it, the hardest part, and the smallest version worth making. One card each, joined to it."),
        "challenge" => format!("On the board: argue against {list}. Put up the strongest reasons why {} wrong or would fail, joined as contradictions, with facts where you can find them.", if one { "it is" } else { "they are" }),
        "evidence" => format!("On the board: find evidence for and against {list}. Look it up, put up what you find as facts with their sources, joined to {}, and say so if you find nothing.", if one { "it" } else { "them" }),
        "answer" => format!("On the board: find an answer to {list}. Look it up, and join what you find to the question."),
        "words" => format!("About {list} on the board: {}", words.trim()),
        _ => return None,
    };
    Some(message)
}

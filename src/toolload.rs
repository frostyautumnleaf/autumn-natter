//! Tools the model loads when it needs them.
//!
//! A line of the menu of the tools has three states: on, on demand, and off. A group that is on demand
//! goes to the model as one line that says what it is for and which tools are in it. The model calls
//! `load_tools` with the names of the groups it wants, and is given the definitions as the result.
//! From then on the tools are called like any other: the definitions ride on the message of the call as
//! a notice does (see `crate::toolnotes`), so the head of the conversation stays as it was.
//!
//! The definition of `load_tools` itself never changes with what is in the menu, for the same reason.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const NAME: &str = "load_tools";

/// A group as the model was told of it: the part of the menu, and the line about it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub part: String,
    pub line: String,
}

/// A group that waits to be loaded.
#[derive(Clone, Debug)]
pub struct Group {
    pub part: String,
    // The name the model calls it by, and the one the user reads in the menu.
    pub name: String,
    pub label: String,
    pub about: String,
    pub tools: Vec<Value>,
}

// What the model calls a part of the menu by, and what the part is for: the words by which it has to
// find the right one without having seen a definition.
fn known(part: &str) -> Option<(&'static str, &'static str)> {
    Some(match part {
        "commands" => ("terminal", "Run shell commands in the working directory: look through, search and read files, build, test, use git, run scripts and programs, also in the background."),
        "python" => ("python", "Run Python with variables that stay between calls: exact and symbolic maths, statistics, data files, plots shown as pictures. Use it for every calculation that has to be right. It is for calculating: a script the user asked for is made with files."),
        "files" => ("files", "Create a file, and change one by replacing text in it. Needed whenever the user asks for a file, a script or a document: code that was only run is not saved anywhere."),
        "picture" => ("images", "Look at pictures, cut out and enlarge a part of one, look at frames of a video or GIF, and see an HTML file as a browser draws it."),
        "ask" => ("ask_user", "Stop and ask the user a question with answers to choose from, when you cannot go on without a decision of theirs."),
        "suggest" => ("suggestions", "End an answer with up to three buttons for what the user may want next."),
        "media" => ("media", "Inspect, cut, join and convert video and sound, add captions and overlays, and render animated infographics and videos."),
        "mockup" => ("mockup", "Design screens, pages and prototypes as live boards on a canvas beside the chat."),
        "board" => ("board", "Collect notes, evidence, questions and ideas as cards with connections on a board beside the chat, which the user works on with you."),
        "summarise" => ("summarise", "Put the conversation into a summary to free room in your context."),
        "tasks" => ("tasks", "Keep a lasting list of tasks for the working directory, shared by all of its chats."),
        "progress" => ("progress", "Show the user a list of the steps of your work and mark each one when it is done."),
        "title" => ("chat_name", "Give this chat a short name."),
        "hand_out" => ("offer_files", "Hand the user a file of the working directory with a button to open or save it."),
        "steps" => ("steps", "End an answer with a list of steps the user goes through one at a time."),
        "search" => ("web_search", "Search the web and read a page of it. For everything that may have changed since you were trained, or that you are not sure of."),
        "subchats" => ("subchats", "Hand a task that needs much reading to a chat of its own, and get back only the result."),
        "review" => ("second_opinion", "Have the finished work checked by a fresh chat that has not seen how it was made."),
        "browser_use" => ("browser", "Open web pages in a real browser panel: read, click, type, scroll and take pictures of a page. For pages that need more than reading."),
        "computer_use" => ("computer", "Use programs with windows on a screen of your own: read what they show, move the pointer, click and type."),
        _ => return None,
    })
}

impl Group {
    /// `label` is what the menu calls the part. A server of the user's own is known by its label alone.
    pub fn new(part: &str, label: &str, tools: Vec<Value>) -> Group {
        let (name, about) = match known(part) {
            Some((name, about)) => (name.to_string(), about.to_string()),
            None => (crate::mcp::slug_of(label), about_server(label, &tools)),
        };
        Group { part: part.to_string(), name, label: label.to_string(), about, tools }
    }

    pub fn told(&self) -> Told {
        let names: Vec<&str> = self.tools.iter().map(crate::toolnotes::name_of).collect();
        // The tools of a server are told one by one in its words already.
        let line = if known(&self.part).is_some() {
            format!("- {}: {} Tools: {}.", self.name, self.about, names.join(", "))
        } else {
            format!("- {}: {}", self.name, self.about)
        };
        Told { part: self.part.clone(), line }
    }

    // Whether the model means this group, by its name, the word of the menu, or one of its tools.
    fn is_meant(&self, asked: &str) -> bool {
        let plain = |text: &str| text.trim().to_lowercase().replace([' ', '-', '_'], "");
        let asked = plain(asked);
        [&self.name, &self.label, &self.part].iter().any(|one| plain(one) == asked)
            || self.tools.iter().any(|one| plain(crate::toolnotes::name_of(one)) == asked)
    }
}

// What a server of the user's own offers: each tool with the first words about it.
fn about_server(label: &str, tools: &[Value]) -> String {
    const MOST: usize = 40;
    let mut said: Vec<String> = tools
        .iter()
        .take(MOST)
        .map(|one| {
            let about = one["function"]["description"].as_str().unwrap_or_default();
            let first = about.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
            let first = first.split_once(". ").map_or(first, |(first, _)| first).trim_end_matches('.');
            let short: String = first.chars().take(90).collect();
            let name = crate::mcp::shown_tool(crate::toolnotes::name_of(one));
            if short.is_empty() { name } else { format!("{name} ({short})") }
        })
        .collect();
    if tools.len() > MOST {
        said.push(format!("and {} more", tools.len() - MOST));
    }
    format!("The tools of the user's own server \"{label}\": {}.", said.join("; "))
}

pub fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": "Load tool groups that are listed under TOOLS ON DEMAND. The result holds the full definitions of their tools, which you can call directly from then on. Name every group the task needs in one call.",
            "parameters": {
                "type": "object",
                "properties": {
                    "groups": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "The names of the groups, as they stand in the list."
                    }
                },
                "required": ["groups"]
            }
        }
    })
}

/// The words at the head of a chat with groups on demand.
pub fn system_prompt(groups: &[Told]) -> String {
    if groups.is_empty() {
        return String::new();
    }
    format!(
        "TOOLS ON DEMAND\n\n\
Besides the tools you were given, you have the tool groups listed here. They are allowed and ready to use. Only their definitions are left out, to save room. To use a group, call {NAME} with its name: the definitions of its tools come back as the result, and from then on you call these tools directly by their own names, for the rest of this chat.\n\n\
- Look through this list before you say that you cannot do something, and before you find a way around a missing tool.\n\
- Load a group as soon as the task needs it. Do not ask the user first. When you know that you need several, load them in one call.\n\
- Load only what the task needs, and each group once: a loaded group stays.\n\
- Do not call a tool of a group that is not loaded, and do not guess its parameters.\n\n\
The groups:\n{}",
        lines(groups)
    )
}

fn lines(groups: &[Told]) -> String {
    groups.iter().map(|one| one.line.clone()).collect::<Vec<_>>().join("\n")
}

/// What the model is told when the groups it can load are not those it was last told of. `usable` says
/// of a part whether its tools are at hand now, which is why it left the list.
pub fn news(before: &[Told], now: &[Told], usable: impl Fn(&str) -> bool) -> Option<String> {
    let added: Vec<Told> = now.iter().filter(|one| !before.contains(one)).cloned().collect();
    let gone: Vec<&str> = before
        .iter()
        .filter(|one| !now.iter().any(|other| other.part == one.part) && !usable(&one.part))
        .map(|one| one.line.trim_start_matches("- ").split(':').next().unwrap_or_default())
        .collect();
    let mut parts = Vec::new();
    if !gone.is_empty() {
        parts.push(format!(
            "IMPORTANT - TOOL GROUPS DISABLED. The user has switched off: {}. You can no longer load them, and you MUST NOT call their tools.",
            gone.join(", ")
        ));
    }
    if !added.is_empty() {
        parts.push(if before.is_empty() {
            system_prompt(&added)
        } else {
            format!("IMPORTANT - NEW TOOL GROUPS. You can now load these groups as well, with {NAME}:\n{}", lines(&added))
        });
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

// The names in the arguments of a call. Small models write one name as a text, or call the field
// something else.
pub fn asked(arguments: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let field = ["groups", "group", "names", "name", "tools"].iter().find_map(|key| value.get(key)).unwrap_or(&value);
    let split = |text: &str| -> Vec<String> {
        if let Ok(inner @ Value::Array(_)) = serde_json::from_str::<Value>(text) {
            return inner.as_array().into_iter().flatten().filter_map(|one| one.as_str().map(String::from)).collect();
        }
        text.split([',', '\n', ';']).map(|one| one.trim().to_string()).filter(|one| !one.is_empty()).collect()
    };
    match field {
        Value::Array(all) => all.iter().filter_map(Value::as_str).flat_map(split).collect(),
        Value::String(text) => split(text),
        _ => Vec::new(),
    }
}

/// What a call comes to: the parts that are loaded by it, and what the model is told. `at_hand` says of
/// a name whether it is a group or a tool that can be called already.
pub struct Loaded {
    pub ok: bool,
    pub parts: Vec<String>,
    pub definitions: Vec<Value>,
    pub words: String,
}

pub fn load(arguments: &str, waiting: &[Group], at_hand: impl Fn(&str) -> bool) -> Loaded {
    let asked = asked(arguments);
    let mut out = Loaded { ok: true, parts: Vec::new(), definitions: Vec::new(), words: String::new() };
    let (mut names, mut there, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
    for one in &asked {
        match waiting.iter().find(|group| group.is_meant(one)) {
            Some(group) if out.parts.contains(&group.part) => {}
            Some(group) => {
                out.parts.push(group.part.clone());
                out.definitions.extend(group.tools.iter().cloned());
                names.push(group.name.clone());
            }
            None if at_hand(one) => there.push(one.clone()),
            None => unknown.push(one.clone()),
        }
    }
    let mut parts = Vec::new();
    if !out.definitions.is_empty() {
        let definitions: Vec<String> = out.definitions.iter().map(|one| one["function"].to_string()).collect();
        parts.push(format!(
            "Loaded: {}. Call these tools directly by their own names from now on. Their definitions:\n{}",
            names.join(", "),
            definitions.join("\n")
        ));
    }
    if !there.is_empty() {
        parts.push(format!("Already loaded, so call them directly: {}.", there.join(", ")));
    }
    if !unknown.is_empty() || asked.is_empty() {
        out.ok = !out.parts.is_empty() || !there.is_empty();
        let left: Vec<&str> =
            waiting.iter().filter(|one| !out.parts.contains(&one.part)).map(|one| one.name.as_str()).collect();
        let wrong = if asked.is_empty() {
            String::from("The call named no group.")
        } else {
            format!("There is no group of this name to load: {}.", unknown.join(", "))
        };
        parts.push(if left.is_empty() {
            format!("{wrong} No group is left to load.")
        } else {
            format!("{wrong} The groups you can load are: {}.", left.join(", "))
        });
    }
    out.words = parts.join("\n\n");
    out
}

/// What the block of the call names: the groups, also while they are still being written.
pub fn partial_words(arguments: &str) -> String {
    let whole = asked(arguments);
    if !whole.is_empty() {
        return whole.join(", ");
    }
    let Some((_, rest)) = arguments.split_once('[') else { return String::new() };
    rest.split('"').skip(1).step_by(2).filter(|one| !one.trim().is_empty()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> Value {
        json!({ "type": "function", "function": { "name": name, "description": format!("Does {name}. And more.") } })
    }

    fn groups() -> Vec<Group> {
        vec![
            Group::new("commands", "Terminal commands", vec![tool("run_terminal")]),
            Group::new("files", "File management", vec![tool("edit_file"), tool("create_file")]),
            Group::new("mcp:1", "My Server", vec![tool("mcp__my_server__look")]),
        ]
    }

    #[test]
    fn a_group_is_found_by_any_name_it_has() {
        for name in ["files", "File management", "edit_file", "\"files\"]"] {
            let made = load(&json!({ "groups": [name.trim_matches(['"', ']'])] }).to_string(), &groups(), |_| false);
            assert_eq!(made.parts, ["files"], "{name}");
            assert!(made.ok && made.words.contains("Does edit_file") && made.words.contains("Does create_file"));
        }
        assert_eq!(load(r#"{"groups":"files, terminal"}"#, &groups(), |_| false).parts, ["files", "commands"]);
        assert_eq!(load(r#"{"group":"[\"my server\"]"}"#, &groups(), |_| false).parts, ["mcp:1"]);
    }

    #[test]
    fn what_cannot_be_loaded_is_said_with_what_can() {
        let made = load(r#"{"groups":["wings"]}"#, &groups(), |_| false);
        assert!(!made.ok && made.words.contains("wings") && made.words.contains("terminal, files, my_server"), "{}", made.words);
        let made = load(r#"{"groups":["web_search"]}"#, &groups(), |name| name == "web_search");
        assert!(made.ok && made.words.starts_with("Already loaded"), "{}", made.words);
        assert!(!load("", &[], |_| false).ok);
    }

    #[test]
    fn the_list_names_every_tool_and_its_use() {
        let told: Vec<Told> = groups().iter().map(Group::told).collect();
        let words = system_prompt(&told);
        assert!(words.contains("- terminal: Run shell commands") && words.contains("Tools: edit_file, create_file."));
        assert!(words.contains("look (Does mcp__my_server__look)"), "{words}");
        assert!(system_prompt(&[]).is_empty());
    }

    #[test]
    fn a_change_of_the_list_is_told_and_a_loaded_group_is_not() {
        let told: Vec<Told> = groups().iter().map(Group::told).collect();
        assert_eq!(news(&told, &told, |_| false), None);
        assert_eq!(news(&told, &told[1..], |part| part == "commands"), None, "it was loaded");
        let off = news(&told, &told[1..], |_| false).unwrap();
        assert!(off.contains("switched off: terminal.") && !off.contains("NEW"));
        let more = news(&told[..1], &told, |_| false).unwrap();
        assert!(more.contains("- files:") && !more.contains("- terminal:"));
        assert!(news(&[], &told, |_| false).unwrap().starts_with("TOOLS ON DEMAND"));
    }

    #[test]
    fn a_call_that_is_being_written_names_its_groups() {
        assert_eq!(partial_words(r#"{"groups": ["files", "web_se"#), "files, web_se");
        assert_eq!(partial_words(r#"{"groups": ["files"]}"#), "files");
    }
}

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
    // Which messages of the user it is loaded for. Without this a model takes a group for something
    // it may do without: nearly everything can also be answered in text.
    pub when: String,
    pub tools: Vec<Value>,
}

// What the model calls a part of the menu by, what the part is for, and when it is loaded: the words by
// which it has to find the right one, and at the right time, without having seen a definition. The
// texts of the tools themselves say when they are used as well, but the model reads those only once it
// has loaded them.
fn known(part: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match part {
        "commands" => (
            "terminal",
            "Run shell commands in the working directory: look through, search and read files, build, test, use git, run scripts and programs, also in the background.",
            "the answer depends on what is in the working directory or on this computer, or something is to be built, tested, installed or run",
        ),
        "python" => (
            "python",
            "Run Python with variables that stay between calls: exact and symbolic maths, statistics, data files, plots shown as pictures. A script the user wants to have is made with files.",
            "a number, a date or a statistic has to be right, or data is to be worked through or plotted. Do not work it out in your head",
        ),
        "files" => (
            "files",
            "Create a file, and change one by replacing text in it.",
            "the user wants a script, a program, a letter or another document, or a change in a file, also when they do not say the word file. What stands only in your answer is not saved anywhere",
        ),
        "picture" => (
            "images",
            "Look at pictures, cut out and enlarge a part of one, look at frames of a video or GIF, and see an HTML file as a browser draws it.",
            "the user names a picture, a video or a page whose look matters, or you made one and have to see how it came out",
        ),
        "screen" => (
            "virtual_screen",
            "Run a program that has a window on a hidden screen, see it in pictures, and click and type in it. The user's own screen is not touched.",
            "a program with a window has to be started, tried out, tested or seen, such as a game or an app you made. Do not say that you cannot see it, and do not set up Xvfb yourself",
        ),
        "ask" => (
            "ask_user",
            "Ask the user a question with answers to choose from, and wait for the answer.",
            "you need a choice or a piece of information from the user to go on. Ask with this tool and not in the text of your answer",
        ),
        "suggest" => (
            "suggestions",
            "End an answer with up to three buttons for what the user may want next.",
            "your work is done and leaves the user a real choice of what comes next",
        ),
        "media" => (
            "media",
            "Inspect, cut, join and convert video and sound, add captions and overlays, and render animated infographics and videos.",
            "the user wants a video, an animation or sound to be made, changed or looked into",
        ),
        // It says that a board is a real page: a model that has to choose between a mock-up and files
        // takes the files otherwise, as the more useful of the two.
        "mockup" => (
            "mockup",
            "Design websites, apps, screens and pages as live boards on a canvas beside the chat. Every board is a real HTML page, which the user can click through and save as a file.",
            "the user asks you to design, redesign or mock up something to look at, such as a website, an app, a page or a poster, wants versions to choose from, or asks how something could look. This holds also when they may want finished files in the end: the design comes first. Do not describe it in text or in a block of code",
        ),
        "board" => (
            "board",
            "A thinking board beside the chat: ideas, facts and questions as cards with connections, which the user moves, marks and adds to together with you.",
            "the user wants to brainstorm, find or sort ideas, think up or plan something open, weigh a decision, find the cause of a problem or collect research. Load it at the start of such a talk, before the first ideas, and put them on the board and not in your answer",
        ),
        "summarise" => (
            "summarise",
            "Put the conversation into a summary to free room in your context.",
            "the user asks for that, or a large part of the work is finished and the conversation is long",
        ),
        "tasks" => (
            "tasks",
            "Keep a lasting list of tasks for the working directory, shared by all of its chats.",
            "the user speaks of tasks, a to-do list or something to do later, or the work goes on beyond this answer",
        ),
        "progress" => (
            "progress",
            "Show the user a list of the steps of your work and mark each one when it is done.",
            "what the user asks for takes you three or more steps",
        ),
        "title" => ("chat_name", "Give this chat a short name.", "the chat is new, or its subject has clearly changed"),
        "hand_out" => (
            "offer_files",
            "Hand the user a file of the working directory with a button to open or save it.",
            "you made or found a file that the user wants to have",
        ),
        "steps" => (
            "steps",
            "End an answer with a list of steps the user goes through one at a time.",
            "the user has to do three or more things themselves, one after the other",
        ),
        "search" => (
            "web_search",
            "Search the web and read a page of it.",
            "the answer may have changed since you were trained, as with prices, versions, news and people in office, or you are not sure of it, or the user gives you an address",
        ),
        "subchats" => (
            "subchats",
            "Hand a task that needs much reading to a chat of its own, and get back only the result.",
            "a part of the work needs much reading or searching but has a short answer",
        ),
        "review" => (
            "second_opinion",
            "Have the finished work checked by a fresh chat that has not seen how it was made.",
            "a larger piece of work is finished, before you tell the user that it is done",
        ),
        "browser_use" => (
            "browser",
            "Open web pages in a real browser panel: read, click, type, scroll and take pictures of a page.",
            "something is to be done on a page, a page does not show its content to web_search, or a page you made is to be tried out",
        ),
        "computer_use" => (
            "computer",
            "Use programs with windows on a screen of your own: read what they show, move the pointer, click and type.",
            "something is to be done in a program that has a window",
        ),
        _ => return None,
    })
}

impl Group {
    /// `label` is what the menu calls the part. A server of the user's own is known by its label alone.
    pub fn new(part: &str, label: &str, tools: Vec<Value>) -> Group {
        let (name, about, when) = match known(part) {
            Some((name, about, when)) => (name.to_string(), about.to_string(), when.to_string()),
            None => (
                crate::mcp::slug_of(label),
                about_server(label, &tools),
                format!("the user names {label}, or wants something that one of these tools does"),
            ),
        };
        Group { part: part.to_string(), name, label: label.to_string(), about, when, tools }
    }

    pub fn told(&self) -> Told {
        let names: Vec<&str> = self.tools.iter().map(crate::toolnotes::name_of).collect();
        // The tools of a server are told one by one in its words already.
        let line = if known(&self.part).is_some() {
            format!("- {}: {} Load when {}. Tools: {}.", self.name, self.about, self.when, names.join(", "))
        } else {
            format!("- {}: {} Load when {}.", self.name, self.about, self.when)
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
            "description": "Load tool groups that are listed under TOOLS ON DEMAND. Call it before you answer, as soon as a message of the user fits what the list says behind Load when. The result holds the full definitions of their tools, which you can call directly from then on. Name every group the task needs in one call.",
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
The tool groups listed here are yours as much as the tools you were given, and the user has set them up for you to use. Only their definitions are left out, to save room. Call {NAME} with the name of a group: the definitions of its tools come back as the result, and from then on you call these tools directly by their own names, for the rest of this chat.\n\n\
With every message of the user, before you write your answer, go through the list: does the message fit what a group says behind \"Load when\"?\n\
- It fits: load the group now, then do the work with its tools. That you could also answer in text is no reason to do without it. The user does not have to name the group, and you do not ask first.\n\
- It fits several: load them in one call.\n\
- Loading comes first, also before a progress list or a task: what steps there are depends on the tools you have.\n\
- It fits none, as with a greeting, thanks, small talk or a question you know the answer to: load nothing and answer.\n\n\
This holds for every message, not only for the first: when the talk has gone on in text so far and a group fits it, load the group now. A loaded group stays, so load it only once.\n\n\
Look through the list as well before you say that you cannot do something, and before you find a way around a missing tool. Do not call a tool of a group that is not loaded, and do not guess its parameters.\n\n\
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

    // A model that only reads what a group is takes it for something it may do without, and answers in text.
    #[test]
    fn every_group_says_when_it_is_loaded() {
        let parts = [
            "commands", "python", "files", "picture", "screen", "ask", "suggest", "media", "mockup", "board", "summarise", "tasks",
            "progress", "title", "hand_out", "steps", "search", "subchats", "review", "browser_use", "computer_use",
        ];
        for part in parts {
            assert!(known(part).is_some(), "{part} has no words of its own");
            let line = Group::new(part, part, vec![tool("it")]).told().line;
            let (_, when) = line.split_once(" Load when ").unwrap_or_else(|| panic!("{line}"));
            assert!(when.ends_with(". Tools: it.") && !when.contains(".."), "{line}");
        }
        assert!(Group::new("mcp:1", "My Server", vec![tool("look")]).told().line.contains("Load when the user names My Server"));
        let words = system_prompt(&[Group::new("board", "Thinking board", vec![tool("board_add")]).told()]);
        assert!(words.contains("With every message of the user") && words.contains("brainstorm"), "{words}");
        assert!(definition()["function"]["description"].as_str().unwrap().contains("Load when"));
        // "Design three websites" went to the files, because nothing said that a board is a page as well.
        let mockup = Group::new("mockup", "Mock-up designing", vec![tool("mockup_board")]).told().line;
        assert!(["a website", "real HTML page", "save as a file", "the design comes first"].iter().all(|one| mockup.contains(one)), "{mockup}");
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

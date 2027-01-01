// Tools switched on and off without the conversation being read again.
//
// The list of tools and the texts about them are at the head of every request, and a server keeps
// its work on a conversation only while that head stays word for word as it was. So a chat keeps
// the head it was first sent, and a switch that moves afterwards is told to the model in a message
// of the system, put in front of the next message of the user. A tool added that way is called by
// its own name like any other: the server is given it in the list it reads calls with, and is told
// to write only the first list into the prompt (`chat_template_kwargs.tools`). A server that
// cannot be told that writes such a call as words, which are read here.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::skills::{self, Skill};
use crate::toolload::{self, Told};

// How a model of each family is told to write a call, for a chat whose head has no tools and so
// never says it.
pub const XML_FORMAT: &str = "<tool_call>\n<function={function-name}>\n<parameter={parameter-name}>\n{parameter-value}\n</parameter>\n</function>\n</tool_call>";
pub const JSON_FORMAT: &str = "<tool_call>\n{\"name\": \"{function-name}\", \"arguments\": {arguments-as-json}}\n</tool_call>";

// The head a chat was first sent, as far as the tools go.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Base {
    // The list of tools of every request of the chat.
    #[serde(default)]
    pub tools: Vec<Value>,
    // Which texts about tools are in the first message of the system.
    #[serde(default)]
    pub tasks: bool,
    // Whether the first message of the system tells the model to name the chat.
    #[serde(default)]
    pub title: bool,
    // Whether it says how the progress list is used.
    #[serde(default)]
    pub progress: bool,
    #[serde(default)]
    pub media: bool,
    #[serde(default)]
    pub mockup: bool,
    #[serde(default)]
    pub board: bool,
    // Whether it says how the private workspace is used.
    #[serde(default)]
    pub computer: bool,
    // Whether it says how the tools that show an image are used.
    #[serde(default)]
    pub pictures: bool,
    // Whether the first message of the system says what subchats are for.
    #[serde(default)]
    pub subchats: bool,
    #[serde(default)]
    pub rag: Option<String>,
    // The goal whose instruction is in the first message of the system.
    #[serde(default)]
    pub goal: Option<String>,
    // The groups of tools the first message of the system says can be loaded. See `toolload`.
    #[serde(default)]
    pub later: Vec<Told>,
    // The skills whose text is in the first message of the system. See `skills`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<skills::Given>,
    // The mark of the rest of the head. A head that changed for another reason is read again in
    // any case, so the list is then settled afresh.
    #[serde(default)]
    pub mark: u64,
}

// One change of the tools, kept on the message of the user it went out with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    #[serde(default)]
    pub on: Vec<String>,
    #[serde(default)]
    pub off: Vec<String>,
    // The definitions this notice showed the model for the first time.
    #[serde(default)]
    pub added: Vec<Value>,
    // The goal the model was told of by this notice, empty for one that was cleared. Absent
    // when the notice says nothing of a goal.
    #[serde(default)]
    pub goal: Option<String>,
    // The groups that can be loaded, as the model was told of them by this notice. Absent when it
    // says nothing of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub later: Option<Vec<Told>>,
    // The skills this notice switched on and off. Absent when it says nothing of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<skills::News>,
    // The words of the message of the system.
    pub words: String,
}

pub fn name_of(definition: &Value) -> &str {
    definition["function"]["name"].as_str().unwrap_or_default()
}

// Every tool the model has been shown, with the definition it was shown.
pub fn known(base: &Base, notices: &[&Notice]) -> BTreeMap<String, Value> {
    base.tools
        .iter()
        .chain(notices.iter().flat_map(|one| one.added.iter()))
        .map(|one| (name_of(one).to_string(), one.clone()))
        .collect()
}

// The tools the model was shown only in a notice, in the order of their names.
pub fn late(base: &Base, notices: &[&Notice]) -> Vec<Value> {
    let first: BTreeSet<&str> = base.tools.iter().map(name_of).collect();
    known(base, notices)
        .into_iter()
        .filter(|(name, _)| !first.contains(name.as_str()))
        .map(|(_, definition)| definition)
        .collect()
}

// The tools the model was last told it may use.
fn active(base: &Base, notices: &[&Notice]) -> BTreeSet<String> {
    let mut on: BTreeSet<String> = base
        .tools
        .iter()
        .map(|one| name_of(one).to_string())
        .collect();
    for notice in notices {
        for name in &notice.off {
            on.remove(name);
        }
        on.extend(notice.on.iter().cloned());
    }
    on
}

// True when the head of the chat can no longer stand for the tools as they are now: a tool the
// model knows is defined otherwise, if only in the order of its parts.
pub fn outgrown(base: &Base, notices: &[&Notice], current: &[Value]) -> bool {
    let known = known(base, notices);
    current
        .iter()
        .any(|one| known.get(name_of(one)).is_some_and(|was| was.to_string() != one.to_string()))
}

// True when a tool is on that the model has never been shown.
pub fn has_new(base: &Base, notices: &[&Notice], current: &[Value]) -> bool {
    let known = known(base, notices);
    current.iter().any(|one| !known.contains_key(name_of(one)))
}

fn listed(names: &[String]) -> String {
    names.join(", ")
}

// What the model is told when the goal is not the one it was last told of: the new word for it,
// and the words of the message. The long instruction of a goal is given once.
fn goal_news(base: &Base, notices: &[&Notice], goal: Option<&str>) -> Option<(String, String)> {
    let told: Vec<&str> = base
        .goal
        .as_deref()
        .into_iter()
        .chain(notices.iter().filter_map(|one| one.goal.as_deref()))
        .collect();
    let last = told.last().copied().unwrap_or_default();
    let now = goal.unwrap_or_default();
    if last == now {
        return None;
    }
    let words = if now.is_empty() {
        String::from("IMPORTANT - GOAL CLEARED. The user has cleared the goal. You MUST NOT pursue it any further. The instruction about an active goal no longer applies.")
    } else if told.iter().any(|one| !one.is_empty()) {
        format!("IMPORTANT - GOAL ACTIVE. The goal you must now pursue to verified completion is: {now}\n\nThe instructions for an active goal given earlier in this conversation apply to it in full.")
    } else {
        format!("IMPORTANT - GOAL ACTIVE.\n\n{}", crate::goal::system_prompt(now))
    };
    Some((now.to_string(), words))
}

// The notice for the tools, the skills and the goal as they are now, or nothing when the model knows how
// they stand. `texts` are the longer instructions that go with tools shown for the first time.
pub fn notice(
    base: &Base,
    notices: &[&Notice],
    current: &[Value],
    waiting: &[Told],
    usable: impl Fn(&str) -> bool,
    skills_on: &[std::sync::Arc<Skill>],
    goal: Option<&str>,
    format: Option<&str>,
    texts: impl Fn(&BTreeSet<String>) -> Vec<String>,
) -> Option<Notice> {
    let known = known(base, notices);
    let active = active(base, notices);
    let now: BTreeSet<String> = current.iter().map(|one| name_of(one).to_string()).collect();
    // The way to load groups is not taken away with the last of them: it says that none is left.
    let off: Vec<String> = active.difference(&now).filter(|name| *name != toolload::NAME).cloned().collect();
    let on: Vec<String> = now.difference(&active).cloned().collect();
    let news = goal_news(base, notices, goal);
    let told = notices.iter().rev().find_map(|one| one.later.as_ref()).unwrap_or(&base.later);
    let groups = toolload::news(told, waiting, usable);
    let told: Vec<&skills::News> = notices.iter().filter_map(|one| one.skills.as_ref()).collect();
    let skilled = skills::news(&base.skills, &told, skills_on);
    if on.is_empty() && off.is_empty() && news.is_none() && groups.is_none() && skilled.is_none() {
        return None;
    }
    let (again, new): (Vec<String>, Vec<String>) =
        on.iter().cloned().partition(|name| known.contains_key(name));
    // The way to load groups comes with the words about the groups.
    let named: Vec<String> = new.iter().filter(|name| *name != toolload::NAME).cloned().collect();
    // A skill is long, so the short words come behind it, nearer to the message of the user.
    let mut parts = Vec::new();
    let skills = skilled.map(|(made, words)| {
        parts.push(words);
        made
    });
    if !off.is_empty() {
        parts.push(format!(
            "IMPORTANT - TOOLS DISABLED. The user has switched off: {}. You MUST NOT call them. They can no longer be used until the user enables them again; a call to one is ignored and nothing runs. This overrides everything said about them earlier.",
            listed(&off)
        ));
    }
    if !again.is_empty() {
        parts.push(format!(
            "IMPORTANT - TOOLS ENABLED. The user has switched on again: {}. You may use them from now on, exactly as they were described earlier in this conversation. This overrides any earlier notice that they were disabled.",
            listed(&again)
        ));
    }
    let added: Vec<Value> = current
        .iter()
        .filter(|one| new.iter().any(|name| name == name_of(one)))
        .cloned()
        .collect();
    if !added.is_empty() {
        let definitions: Vec<String> = added.iter().map(|one| one["function"].to_string()).collect();
        let definitions = definitions.join("\n");
        parts.push(if named.is_empty() {
            format!("IMPORTANT - NEW TOOL. You may call this tool from now on, directly by its own name. Its definition:\n{definitions}")
        } else {
            format!(
                "IMPORTANT - NEW TOOLS ENABLED. The user has switched on: {}. You may use them from now on. Call each one directly by its own name, as you call any tool. Their definitions:\n{definitions}",
                listed(&named)
            )
        });
        if let Some(format) = format {
            parts.push(format!("To call a tool, use exactly this format:\n{format}"));
        }
        parts.extend(texts(&new.iter().cloned().collect()));
    }
    let goal = news.map(|(now, words)| {
        parts.push(words);
        now
    });
    let later = groups.map(|words| {
        parts.push(words);
        waiting.to_vec()
    });
    Some(Notice { on, off, added, goal, later, skills, words: parts.join("\n\n") })
}

// True when the byte at `at` is inside a fenced block of code.
fn fenced(text: &str, at: usize) -> bool {
    text[..at].lines().filter(|line| line.trim_start().starts_with("```")).count() % 2 == 1
}

// Where the first call of one of `tools` written as words begins: at the start of a line,
// outside a block of code.
fn call_start(text: &str, tools: &BTreeMap<String, Value>) -> Option<usize> {
    text.match_indices("<function=").find_map(|(at, mark)| {
        let name = text[at + mark.len()..].split('>').next()?;
        if !tools.contains_key(name) {
            return None;
        }
        let before = text[..at].trim_end();
        let start = if before.ends_with("<tool_call>") { before.len() - "<tool_call>".len() } else { at };
        let line = text[..start].rsplit('\n').next().unwrap_or_default();
        (line.trim().is_empty() && !fenced(text, start)).then_some(start)
    })
}

// A call at the end of an answer that nobody could read, so that it arrived as words: where it
// begins and the name it asked for. `known` says which names are tools, for a text may well show
// how some call is written.
pub fn unread_call(text: &str, known: impl Fn(&str) -> bool) -> Option<(usize, String)> {
    let whole = text.trim_end();
    if !(whole.ends_with("</tool_call>") || whole.ends_with("</function>")) {
        return None;
    }
    let mut starts: Vec<usize> = ["<tool_call>", "<function"].iter().flat_map(|mark| whole.match_indices(mark)).map(|(at, _)| at).collect();
    starts.sort_unstable();
    let start = starts.into_iter().find(|&at| whole[..at].rsplit('\n').next().unwrap_or_default().trim().is_empty() && !fenced(whole, at))?;
    // `<function=name>`, `<function name>` and `"name": "name"`, with whatever stands between.
    let call = &whole[start..];
    let after = call.find("<function").map(|at| &call[at + "<function".len()..]).or_else(|| call.find("\"name\"").map(|at| &call[at + "\"name\"".len()..]))?;
    let name: String = after.trim_start_matches(|c: char| matches!(c, '=' | ':' | '"' | '\'') || c.is_whitespace()).chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')).collect();
    known(&name).then_some((start, name))
}

// A value of a parameter, in the type the definition gives it.
fn typed(definition: &Value, key: &str, raw: &str) -> Value {
    let kind = &definition["function"]["parameters"]["properties"][key]["type"];
    if kind != "string" {
        if let Ok(value) = serde_json::from_str::<Value>(raw.trim()) {
            return value;
        }
    }
    Value::String(raw.to_string())
}

// The calls a model wrote as words in the form of the Qwen XML, for the tools a server was not
// given: where they begin, and each name with its arguments. With `whole`, nothing is a call
// unless every one of them is complete and nothing follows; without it, the last one is taken as
// far as it has been written.
pub fn text_calls(
    text: &str,
    tools: &BTreeMap<String, Value>,
    whole: bool,
) -> Option<(usize, Vec<(String, String)>)> {
    let start = call_start(text, tools)?;
    let mut rest = &text[start..];
    let mut calls = Vec::new();
    while !rest.trim().is_empty() {
        let head = rest.trim_start();
        let head = head.strip_prefix("<tool_call>").unwrap_or(head).trim_start();
        let Some((name, mut body)) = head
            .strip_prefix("<function=")
            .and_then(|after| after.split_once('>'))
        else {
            if whole { return None } else { break }
        };
        let Some(definition) = tools.get(name) else { return None };
        let mut arguments = serde_json::Map::new();
        let mut complete = false;
        loop {
            body = body.trim_start();
            if let Some(after) = body.strip_prefix("</function>") {
                body = after.trim_start();
                rest = body.strip_prefix("</tool_call>").unwrap_or(body);
                complete = true;
                break;
            }
            let Some((key, value)) = body
                .strip_prefix("<parameter=")
                .and_then(|after| after.split_once('>'))
            else {
                break;
            };
            let value = value.strip_prefix('\n').unwrap_or(value);
            // The value ends at the first closing tag that another part of the call follows, so
            // a value that holds the tag itself is kept whole.
            let end = value.match_indices("</parameter>").find(|(at, mark)| {
                let next = value[at + mark.len()..].trim_start();
                next.starts_with("<parameter=") || next.starts_with("</function>")
            });
            let (raw, after) = match end {
                Some((at, mark)) => (&value[..at], &value[at + mark.len()..]),
                None => (value, ""),
            };
            let raw = raw.strip_suffix('\n').unwrap_or(raw);
            arguments.insert(key.to_string(), typed(definition, key, raw));
            body = after;
            if end.is_none() {
                break;
            }
        }
        calls.push((name.to_string(), Value::Object(arguments).to_string()));
        if !complete {
            if whole { return None } else { break }
        }
    }
    (!calls.is_empty()).then_some((start, calls))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_nobody_could_read_is_found_at_the_end_of_an_answer() {
        let known = |name: &str| matches!(name, "name_chat" | "pc_open");
        let said = "Opening Bluetooth settings now.\n\n<function name_chat>Bluetooth settings\n</function>\n</tool_call>";
        assert_eq!(unread_call(said, known), Some((said.find("<function").unwrap(), String::from("name_chat"))));
        for call in ["<tool_call>\n<function = pc_open>\n</function>\n</tool_call>", "<tool_call>\n{\"name\": \"pc_open\", \"arguments\": {\"program\": \"x\"}\n</tool_call>\n", "<function=pc_open><program>x</function>"] {
            assert_eq!(unread_call(call, known), Some((0, String::from("pc_open"))), "{call}");
        }
        // Shown, not made: in a block of code, in a sentence, in the middle, or with a name that is no tool.
        for text in [
            "Like this:\n```\n<function=pc_open>\n</function>\n```",
            "It is written <function=pc_open></function>",
            "<function=pc_open>\n</function>\nThat is how it looks.",
            "<tool_call>\n<function=get_weather>\n</function>\n</tool_call>",
            "No call at all.",
        ] {
            assert_eq!(unread_call(text, known), None, "{text}");
        }
    }

    fn tool(name: &str) -> Value {
        json!({ "type": "function", "function": { "name": name, "description": format!("does {name}") } })
    }

    fn news_of(base: &Base, notices: &[&Notice], current: &[Value], goal: Option<&str>, format: Option<&str>, texts: impl Fn(&BTreeSet<String>) -> Vec<String>) -> Option<Notice> {
        notice(base, notices, current, &[], |_| false, &[], goal, format, texts)
    }

    fn base(names: &[&str]) -> Base {
        Base { tools: names.iter().map(|name| tool(name)).collect(), ..Base::default() }
    }

    #[test]
    fn a_switch_is_told_in_short_and_a_new_tool_in_full() {
        let base = base(&["a"]);
        assert!(news_of(&base, &[], &[tool("a")], None, None, |_| Vec::new()).is_none());

        let off = news_of(&base, &[], &[], None, None, |_| Vec::new()).unwrap();
        assert_eq!(off.off, ["a"]);
        assert!(off.words.contains("DISABLED") && !off.words.contains("does a"));

        let again = news_of(&base, &[&off], &[tool("a")], None, None, |_| Vec::new()).unwrap();
        assert_eq!(again.on, ["a"]);
        assert!(again.added.is_empty() && !again.words.contains("does a"));

        let new = news_of(&base, &[], &[tool("a"), tool("b")], None, None, |_| vec!["How to b.".into()]).unwrap();
        assert!(new.words.contains("does b") && new.words.contains("How to b."));
        assert!(!new.words.contains("does a"));

        // A tool that came in a notice is known after it, and switching it back is short too.
        let gone = news_of(&base, &[&new], &[tool("a")], None, None, |_| Vec::new()).unwrap();
        let back = news_of(&base, &[&new, &gone], &[tool("a"), tool("b")], None, None, |_| Vec::new()).unwrap();
        assert!(back.added.is_empty() && !back.words.contains("does b"));
        assert_eq!(late(&base, &[&new]), [tool("b")]);
    }

    #[test]
    fn a_goal_is_told_in_full_once() {
        let base = base(&[]);
        let tell = |notices: &[&Notice], goal| news_of(&base, notices, &[], goal, None, |_| Vec::new());
        let first = tell(&[], Some("ship it")).unwrap();
        assert!(first.words.contains("This comes before changing anything") && first.words.contains("ACTIVE GOAL") && first.words.contains("ship it"));
        assert!(tell(&[&first], Some("ship it")).is_none());
        let cleared = tell(&[&first], None).unwrap();
        assert!(cleared.words.contains("GOAL CLEARED"));
        let next = tell(&[&first, &cleared], Some("then rest")).unwrap();
        assert!(next.words.contains("then rest") && !next.words.contains("This comes before changing anything"));
    }

    #[test]
    fn a_changed_definition_settles_the_list_afresh() {
        let held = base(&["a"]);
        assert!(!outgrown(&held, &[], &[tool("a"), tool("b")]));
        assert!(has_new(&held, &[], &[tool("a"), tool("b")]));
        let mut other = tool("a");
        other["function"]["description"] = json!("else");
        assert!(outgrown(&held, &[], &[other]));
    }

    #[test]
    fn a_call_written_as_words_is_read_for_a_known_tool_alone() {
        let tools: BTreeMap<String, Value> = [(
            String::from("run"),
            json!({ "function": { "parameters": { "properties": {
                "command": { "type": "string" }, "count": { "type": "integer" } } } } }),
        )]
        .into();
        let call = "<tool_call>\n<function=run>\n<parameter=command>\necho '</parameter>'\n</parameter>\n<parameter=count>\n2\n</parameter>\n</function>\n</tool_call>";
        let text = format!("On it.\n\n{call}");
        let (start, calls) = text_calls(&text, &tools, true).expect("a call");
        assert_eq!(&text[..start], "On it.\n\n");
        let arguments: Value = serde_json::from_str(&calls[0].1).unwrap();
        assert_eq!(arguments, json!({ "command": "echo '</parameter>'", "count": 2 }));
        // Quoted in a block of code, in a sentence, of another tool, unfinished, or followed by words.
        assert!(text_calls(&format!("```\n{call}\n```"), &tools, true).is_none());
        assert!(text_calls(&format!("Write {call}"), &tools, true).is_none());
        assert!(text_calls(&call.replace("=run>", "=other>"), &tools, true).is_none());
        let half = &call[..call.len() - 40];
        assert!(text_calls(half, &tools, true).is_none());
        assert_eq!(text_calls(half, &tools, false).unwrap().1[0].0, "run");
        assert!(text_calls(&format!("{call}\nThat is the form."), &tools, true).is_none());
    }
}

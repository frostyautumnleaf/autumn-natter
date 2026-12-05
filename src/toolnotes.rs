// Tools switched on and off without the conversation being read again.
//
// The list of tools and the texts about them are at the head of every request, and a server keeps
// its work on a conversation only while that head stays word for word as it was. So a chat keeps
// the head it was first sent, and a switch that moves afterwards is told to the model in a message
// of the system, put in front of the next message of the user. A tool the model has never been
// shown cannot join the list, so it is described in that message and called through one small
// tool that is in the list from the start.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools;

// The tool that carries a call of a tool added after the list was settled.
pub const DISPATCH: &str = "use_added_tool";

// The head a chat was first sent, as far as the tools go.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Base {
    // The list of tools of every request of the chat.
    #[serde(default)]
    pub tools: Vec<Value>,
    // Which texts about tools are in the first message of the system.
    #[serde(default)]
    pub tasks: bool,
    #[serde(default)]
    pub infographics: bool,
    #[serde(default)]
    pub rag: Option<String>,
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
    // The words of the message of the system.
    pub words: String,
}

pub fn name_of(definition: &Value) -> &str {
    definition["function"]["name"].as_str().unwrap_or_default()
}

pub fn dispatcher() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": DISPATCH,
            "description": "Call a tool that a later system message of this conversation added. Use it only for the tools such a message says to call this way.",
            "parameters": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "The name of the added tool." },
                    "arguments": { "type": "object", "description": "The arguments of that tool, as its description gives them." }
                },
                "required": ["name", "arguments"]
            }
        }
    })
}

// Every tool the model has been shown, with the definition it was shown.
pub fn known(base: &Base, notices: &[&Notice]) -> BTreeMap<String, Value> {
    base.tools
        .iter()
        .chain(notices.iter().flat_map(|one| one.added.iter()))
        .filter(|one| name_of(one) != DISPATCH)
        .map(|one| (name_of(one).to_string(), one.clone()))
        .collect()
}

// The tools the model was shown only in a notice, which it calls through the dispatcher.
pub fn added_names(notices: &[&Notice]) -> BTreeSet<String> {
    notices
        .iter()
        .flat_map(|one| one.added.iter())
        .map(|one| name_of(one).to_string())
        .collect()
}

// The tools the model was last told it may use.
fn active(base: &Base, notices: &[&Notice]) -> BTreeSet<String> {
    let mut on: BTreeSet<String> = base
        .tools
        .iter()
        .map(|one| name_of(one).to_string())
        .filter(|name| name != DISPATCH)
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
// model knows is defined otherwise, or a new one has no way to be called.
pub fn outgrown(base: &Base, notices: &[&Notice], current: &[Value]) -> bool {
    let known = known(base, notices);
    let can_add = base.tools.iter().any(|one| name_of(one) == DISPATCH);
    current.iter().any(|one| match known.get(name_of(one)) {
        Some(was) => was != one,
        None => !can_add,
    })
}

fn listed(names: &[String]) -> String {
    names.join(", ")
}

// The notice for the tools as they are now, or nothing when the model knows how they stand.
// `texts` are the longer instructions that go with tools shown for the first time.
pub fn notice(
    base: &Base,
    notices: &[&Notice],
    current: &[Value],
    texts: impl Fn(&BTreeSet<String>) -> Vec<String>,
) -> Option<Notice> {
    let known = known(base, notices);
    let active = active(base, notices);
    let late = added_names(notices);
    let now: BTreeSet<String> = current.iter().map(|one| name_of(one).to_string()).collect();
    let off: Vec<String> = active.difference(&now).cloned().collect();
    let on: Vec<String> = now.difference(&active).cloned().collect();
    if on.is_empty() && off.is_empty() {
        return None;
    }
    let (again, new): (Vec<String>, Vec<String>) =
        on.iter().cloned().partition(|name| known.contains_key(name));
    let mut parts = Vec::new();
    if !off.is_empty() {
        parts.push(format!(
            "IMPORTANT - TOOLS DISABLED. The user has switched off: {}. You MUST NOT call them. They can no longer be used until the user enables them again; a call to one is ignored and nothing runs. This overrides everything said about them earlier.",
            listed(&off)
        ));
    }
    if !again.is_empty() {
        let through: Vec<String> = again.iter().filter(|name| late.contains(*name)).cloned().collect();
        let mut said = format!(
            "IMPORTANT - TOOLS ENABLED. The user has switched on again: {}. You may use them from now on, exactly as they were described earlier in this conversation. This overrides any earlier notice that they were disabled.",
            listed(&again)
        );
        if !through.is_empty() {
            said.push_str(&format!(" Call {} through {DISPATCH}.", listed(&through)));
        }
        parts.push(said);
    }
    let added: Vec<Value> = current
        .iter()
        .filter(|one| new.iter().any(|name| name == name_of(one)))
        .cloned()
        .collect();
    if !added.is_empty() {
        let definitions: Vec<String> = added.iter().map(|one| one["function"].to_string()).collect();
        parts.push(format!(
            "IMPORTANT - NEW TOOLS ENABLED. The user has switched on: {}. You may use them from now on. They are not in your list of tools: call each one ONLY through {DISPATCH}, with `name` set to the tool and `arguments` set to its arguments. Their definitions:\n{}",
            listed(&new),
            definitions.join("\n")
        ));
        parts.extend(texts(&new.iter().cloned().collect()));
    }
    Some(Notice { on, off, added, words: parts.join("\n\n") })
}

// The call a call of the dispatcher stands for, when it names a tool the model was given that way.
pub fn unwrap(arguments: &str, late: &BTreeSet<String>) -> Option<(String, String)> {
    let cleaned = tools::extract_object(arguments).unwrap_or(arguments);
    let value: Value = serde_json::from_str(cleaned).ok()?;
    let name = value["name"].as_str()?;
    if !late.contains(name) {
        return None;
    }
    let inner = match &value["arguments"] {
        // Some models write the object as a string of JSON.
        Value::String(text) => text.clone(),
        Value::Null => String::from("{}"),
        other => other.to_string(),
    };
    Some((name.to_string(), inner))
}

// The same for a call that is still being written: the name once all of it is there, and the
// arguments as far as they have come.
pub fn unwrap_partial(arguments: &str, late: &BTreeSet<String>) -> Option<(String, String)> {
    let name = tools::partial_text(arguments, "name");
    if !late.contains(&name) {
        return None;
    }
    let inner = arguments
        .split_once("\"arguments\"")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix(':'))
        .map(str::trim_start)
        .unwrap_or_default();
    Some((name, inner.to_string()))
}

// The arguments of the dispatcher for a call it carried, as the model is sent it again.
pub fn wrap(name: &str, arguments: &str) -> String {
    let inner = serde_json::from_str::<Value>(arguments)
        .unwrap_or_else(|_| Value::String(arguments.to_string()));
    json!({ "name": name, "arguments": inner }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> Value {
        json!({ "type": "function", "function": { "name": name, "description": format!("does {name}") } })
    }

    fn base(names: &[&str]) -> Base {
        let mut tools: Vec<Value> = names.iter().map(|name| tool(name)).collect();
        tools.push(dispatcher());
        Base { tools, ..Base::default() }
    }

    #[test]
    fn a_switch_is_told_in_short_and_a_new_tool_in_full() {
        let base = base(&["a"]);
        assert!(notice(&base, &[], &[tool("a")], |_| Vec::new()).is_none());

        let off = notice(&base, &[], &[], |_| Vec::new()).unwrap();
        assert_eq!(off.off, ["a"]);
        assert!(off.words.contains("DISABLED") && !off.words.contains("does a"));

        let again = notice(&base, &[&off], &[tool("a")], |_| Vec::new()).unwrap();
        assert_eq!(again.on, ["a"]);
        assert!(again.added.is_empty() && !again.words.contains("does a"));

        let new = notice(&base, &[], &[tool("a"), tool("b")], |_| vec!["How to b.".into()]).unwrap();
        assert!(new.words.contains("does b") && new.words.contains("How to b."));
        assert!(!new.words.contains("does a"));

        // A tool that came in a notice is known after it, and switching it back is short too.
        let gone = notice(&base, &[&new], &[tool("a")], |_| Vec::new()).unwrap();
        let back = notice(&base, &[&new, &gone], &[tool("a"), tool("b")], |_| Vec::new()).unwrap();
        assert!(back.added.is_empty() && !back.words.contains("does b"));
        assert!(back.words.contains(DISPATCH));
    }

    #[test]
    fn a_changed_definition_or_no_way_to_add_settles_the_list_afresh() {
        let held = base(&["a"]);
        assert!(!outgrown(&held, &[], &[tool("a"), tool("b")]));
        let mut other = tool("a");
        other["function"]["description"] = json!("else");
        assert!(outgrown(&held, &[], &[other]));
        let bare = Base { tools: vec![tool("a")], ..Base::default() };
        assert!(outgrown(&bare, &[], &[tool("b")]));
    }

    #[test]
    fn the_dispatcher_carries_only_the_tools_it_was_given() {
        let late: BTreeSet<String> = [String::from("b")].into();
        let call = r#"{"name":"b","arguments":{"x":1}}"#;
        assert_eq!(unwrap(call, &late), Some(("b".into(), r#"{"x":1}"#.into())));
        assert_eq!(unwrap(r#"{"name":"c","arguments":{}}"#, &late), None);
        assert_eq!(
            unwrap_partial(r#"{"name":"b","arguments":{"x":"ha"#, &late),
            Some(("b".into(), r#"{"x":"ha"#.into()))
        );
        assert_eq!(serde_json::from_str::<Value>(&wrap("b", r#"{"x":1}"#)).unwrap(),
            serde_json::from_str::<Value>(call).unwrap());
    }
}

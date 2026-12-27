//! The changes of the weights as steps, and edits that are kept under a name.
//!
//! A step is a request that changed the model, as it was sent. Running the same steps again gives the same
//! weights, for the engine does the same arithmetic with the same numbers, so an edit is kept as its steps and
//! not as a copy of the matrices. A kept edit belongs to the model it was made on. It is never put into a model
//! by itself: one that the user marked is offered at the next load, and only the user runs it.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{changed, jobs, place, record};

/// One change of the model: `what` is the name of the request (`change`, `write`, `project`, `restore`,
/// `direction`), `body` what was sent with it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub what: String,
    pub body: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Kept {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub model_id: String,
    pub made: u64,
    /// Offered when its model is loaded again.
    #[serde(default)]
    pub offered: bool,
    pub steps: Vec<Step>,
}

/// What a person reads of a step.
pub fn words(step: &Step) -> String {
    let body = &step.body;
    let name = body["name"].as_str().unwrap_or("the whole model");
    let number = |key: &str| body[key].as_f64().map(|n| format!("{n}")).unwrap_or_default();
    let rows = match (body["first"].as_u64(), body["count"].as_u64()) {
        (Some(first), Some(1)) => format!(", row {first}"),
        (Some(first), Some(count)) => format!(", rows {first} to {}", first + count.max(1) - 1),
        _ => String::new(),
    };
    let cols = match (body["from_col"].as_u64(), body["to_col"].as_u64()) {
        (Some(from), Some(to)) if to == from + 1 => format!(", column {from}"),
        (Some(from), Some(to)) => format!(", columns {from} to {}", to.max(1) - 1),
        _ => String::new(),
    };
    match step.what.as_str() {
        "change" => match body["op"].as_str().unwrap_or("") {
            "multiply" | "add" | "set" if !body["values"].is_null() => format!("{name}{rows}: {} a number of its own for each", if body["op"] == "multiply" { "times" } else if body["op"] == "add" { "plus" } else { "set to" }),
            "multiply" => format!("{name}{rows}{cols}: times {}", number("value")),
            "add" => format!("{name}{rows}{cols}: plus {}", number("value")),
            "set" => format!("{name}{rows}{cols}: set to {}", number("value")),
            "noise" => format!("{name}{rows}: noise of {} of its size", number("value")),
            "copy" => format!("{name}{rows}: copied from row {}{}", number("source"), if body["count"].as_u64().unwrap_or(1) > 1 { " on" } else { "" }),
            other => format!("{name}{rows}: {other}"),
        },
        "write" => match body["cells"].as_array().map(Vec::as_slice) {
            Some([one]) => format!("{name}, row {}, column {}: set to {}", one[0], one[1], one[2]),
            Some(some) => format!("{name}, row {}: {} numbers set", some.first().map_or(&Value::Null, |one| &one[0]), some.len()),
            None => format!("{name}{rows}: numbers of its own"),
        },
        "project" => format!("{name}{rows}: {} along a direction", number("value")),
        "restore" => format!("{name}{rows}: as in the file"),
        "direction" => format!("A direction after layer {}, at strength {}", number("layer"), number("scale")),
        other => other.to_string(),
    }
}

// ---- the edits that are kept: one file each

fn folder() -> PathBuf {
    super::folder("edits")
}

// An id is a file name, so it holds nothing that leads elsewhere.
pub fn good_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub fn all() -> Vec<Kept> {
    let mut found: Vec<Kept> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|end| end == "json"))
        .filter_map(|entry| serde_json::from_slice(&fs::read(entry.path()).ok()?).ok())
        .collect();
    found.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| a.id.cmp(&b.id)));
    found
}

fn save(one: &Kept) -> Result<(), String> {
    let said = |problem: std::io::Error| format!("The edit could not be kept: {problem}");
    fs::create_dir_all(folder()).map_err(said)?;
    let file = folder().join(format!("{}.json", one.id));
    let new = file.with_extension("new");
    fs::write(&new, serde_json::to_vec(one).unwrap_or_default()).map_err(said)?;
    fs::rename(&new, &file).map_err(said)
}

fn find(id: &str) -> Result<Kept, String> {
    all().into_iter().find(|one| one.id == id).ok_or_else(|| "That edit is not kept any more".to_string())
}

/// Keep steps under a name.
pub fn keep(name: &str, note: &str, steps: Vec<Step>) -> Result<Kept, String> {
    let model_id = place().ok_or("No model is loaded with live weights")?.model_id;
    if steps.is_empty() {
        return Err("Nothing is changed in the model, so there is nothing to keep".into());
    }
    let name = name.trim();
    let one = Kept {
        id: crate::store::new_id(),
        name: if name.is_empty() { "Edit".into() } else { name.chars().take(120).collect() },
        note: note.chars().take(4000).collect(),
        model_id,
        made: crate::store::now_secs().max(0) as u64,
        offered: false,
        steps,
    };
    save(&one)?;
    Ok(one)
}

fn shown(one: &Kept) -> Value {
    json!({ "id": one.id, "name": one.name, "note": one.note, "model": one.model_id, "made": one.made, "offered": one.offered,
        "steps": one.steps.iter().map(words).collect::<Vec<_>>() })
}

/// What a page asks about kept edits.
pub fn call(op: &str, asked: &Value) -> Result<Value, String> {
    let id = asked["id"].as_str().unwrap_or("");
    match op {
        "kept" => {
            let here = place().map(|one| one.model_id);
            Ok(json!({
                "edits": all().iter().map(shown).collect::<Vec<_>>(),
                "model": here,
                "now": record::words(),
            }))
        }
        "keep" => {
            let made = keep(asked["name"].as_str().unwrap_or(""), asked["note"].as_str().unwrap_or(""), record::steps()?)?;
            Ok(shown(&made))
        }
        "keep_delete" => {
            if !good_id(id) {
                return Err("That edit is not kept any more".into());
            }
            fs::remove_file(folder().join(format!("{id}.json"))).map_err(|problem| format!("The edit could not be removed: {problem}"))?;
            super::remind();
            Ok(json!({}))
        }
        "keep_switch" => {
            let mut one = find(id)?;
            one.offered = asked["on"] == true;
            save(&one)?;
            super::remind();
            Ok(shown(&one))
        }
        "keep_run" => {
            let one = find(id)?;
            let here = place().ok_or("No model is loaded with live weights")?.model_id;
            if one.model_id != here && asked["anyway"] != true {
                return Err(format!("That edit was made on {}, and {here} is loaded", one.model_id));
            }
            // It is run on the model of the file, where its steps were made, unless it is to be put on top.
            if (changed().rows > 0 || changed().directions > 0) && asked["on_top"] != true {
                return Err("The model is changed already. Restore it first, or put the edit on top".into());
            }
            jobs::start("steps", json!({ "steps": one.steps, "from": { "tool": "kept", "says": one.name } }))
        }
        _ => Err(format!("There is no {op}")),
    }
}

/// The edits the user wants to be asked about when this model is loaded.
pub fn offered_for(model_id: &str) -> Vec<Value> {
    all().iter().filter(|one| one.offered && one.model_id == model_id).map(shown).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{self as live, played};
    use super::*;

    fn steps() -> Vec<Step> {
        record::steps().unwrap()
    }

    #[test]
    fn a_step_is_said_in_words() {
        let say = |what: &str, body: Value| words(&Step { what: what.into(), body });
        assert_eq!(say("change", json!({ "name": "x", "first": 3, "count": 1, "op": "multiply", "value": 2 })), "x, row 3: times 2");
        assert_eq!(say("change", json!({ "name": "x", "from_col": 3, "to_col": 9, "op": "set", "value": 0 })), "x, columns 3 to 8: set to 0");
        assert_eq!(say("change", json!({ "name": "x", "first": 3, "count": 1, "op": "add", "values": "AAAA" })), "x, row 3: plus a number of its own for each");
        assert_eq!(say("write", json!({ "name": "x", "cells": [[4, 7, 0.5]] })), "x, row 4, column 7: set to 0.5");
        assert_eq!(say("change", json!({ "name": "x", "first": 3, "count": 2, "op": "copy", "source": 9 })), "x, rows 3 to 4: copied from row 9 on");
        assert_eq!(say("write", json!({ "name": "x", "cells": [[4, 7, 0.5], [4, 8, 1]] })), "x, row 4: 2 numbers set");
        assert_eq!(say("direction", json!({ "layer": 1, "scale": 2 })), "A direction after layer 1, at strength 2");
    }

    #[test]
    fn an_edit_is_kept_and_run_again() {
        let _data = crate::config::test_turn();
        let play = played::play();
        assert!(keep("nothing", "", steps()).is_err());
        live::change("change", &json!({ "name": "output.weight", "first": 3, "count": 2, "op": "add", "value": 1 })).unwrap();
        let after = live::rows("output.weight", 0, 16, "now").unwrap();
        let kept = call("keep", &json!({ "name": " Louder ", "note": "for a test" })).unwrap();
        assert_eq!(kept["name"], "Louder");
        assert_eq!(kept["steps"], json!(["output.weight, rows 3 to 4: plus 1"]));
        let id = kept["id"].as_str().unwrap().to_string();
        // Not on a model that is changed already.
        assert!(call("keep_run", &json!({ "id": id })).unwrap_err().contains("changed already"));
        live::change("restore", &json!({})).unwrap();
        assert!(steps().is_empty());
        call("keep_run", &json!({ "id": id })).unwrap();
        jobs::wait();
        assert_eq!(live::rows("output.weight", 0, 16, "now").unwrap(), after);
        assert_eq!(steps().len(), 1);
        // It is offered only when the user marked it, and only for its own model.
        assert!(offered_for("played").is_empty());
        call("keep_switch", &json!({ "id": id, "on": true })).unwrap();
        assert_eq!(offered_for("played").len(), 1);
        assert_eq!(live::mark()["kept"], Value::Null, "the model is changed already");
        live::change("restore", &json!({})).unwrap();
        assert_eq!(live::mark()["kept"], "Louder");
        assert!(offered_for("another").is_empty());
        drop(play);
        call("keep_delete", &json!({ "id": id })).unwrap();
        assert!(all().iter().all(|one| one.id != id));
    }

    #[test]
    fn an_id_never_leads_out_of_the_folder() {
        for bad in ["", "../x", "a/b", "a.json", "\u{e9}"] {
            assert!(!good_id(bad), "{bad}");
            assert!(call("keep_delete", &json!({ "id": bad })).is_err());
        }
        assert!(good_id("1a2b-3c_4"));
    }
}

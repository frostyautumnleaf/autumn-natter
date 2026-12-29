//! What the user reads about a call: while it runs, and once it is done.

use super::element::one_line;
use serde_json::Value;

fn word<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|n| args.get(*n)).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
}

fn quoted(text: &str) -> String {
    format!("“{}”", one_line(text, 48))
}

/// While it runs. The numbers of the list mean nothing to the user, so a thing is only named when
/// the model named it.
pub fn doing(name: &str, args: &Value) -> Option<String> {
    let target = word(args, &["target"]).filter(|t| !t.trim_matches(['[', ']', '#']).chars().all(|c| c.is_ascii_digit()));
    let on = |verb: &str| target.map_or_else(|| verb.to_string(), |t| format!("{verb} {}", quoted(t)));
    let window = |t: &str| if t.trim_start_matches(['w', 'W']).chars().all(|c| c.is_ascii_digit()) { String::from("a window") } else { one_line(t, 48) };
    Some(match name {
        "pc_objective" => format!("Objective: {}", one_line(word(args, &["text", "objective"])?, 80)),
        "pc_list" => match word(args, &["find"]) {
            Some(find) => format!("Searching the desktop for {}", quoted(find)),
            None => String::from("Reading the desktop"),
        },
        "pc_read" => String::from("Reading a text"),
        "pc_focus" => word(args, &["window", "program"]).map_or_else(|| String::from("Watching one program"), |w| if w.eq_ignore_ascii_case("desktop") { String::from("Watching the whole desktop") } else { format!("Watching only {}", window(w)) }),
        "pc_look" => word(args, &["why", "reason"]).map_or_else(|| String::from("Looking at a picture"), |why| format!("Looking closer: {}", one_line(why, 80))),
        "pc_open" => word(args, super::tools::OPENED).map_or_else(|| String::from("Opening a program or file"), |p| format!("Opening {}", window(p))),
        "pc_screen" => String::from("Going to another screen"),
        "pc_move" => on("Pointing at a place"),
        "pc_click" => {
            let right = word(args, &["button"]).is_some_and(|b| b.eq_ignore_ascii_case("right"));
            let twice = args.get("count").and_then(Value::as_u64).unwrap_or(1) == 2;
            on(if right { "Right-clicking" } else if twice { "Double-clicking" } else { "Clicking" })
        }
        "pc_drag" => String::from("Dragging"),
        "pc_scroll" => word(args, &["until"]).map_or_else(|| format!("Scrolling {}", word(args, &["direction"]).unwrap_or("down")), |u| format!("Scrolling to {}", quoted(u))),
        "pc_type" => format!("Typing {}", quoted(word(args, &["text"])?)),
        "pc_key" => word(args, &["keys", "key"]).map_or_else(|| String::from("Pressing keys"), |k| format!("Pressing {}", one_line(k, 40))),
        "pc_wait" => word(args, &["until"]).map_or_else(|| String::from("Waiting"), |u| format!("Waiting for {}", quoted(u))),
        "pc_highlight" => String::from("Showing you a place"),
        "pc_draw" => String::from("Drawing on the screen"),
        "pc_draw_erase" => String::from("Erasing a drawing"),
        "pc_draw_move" => String::from("Moving a drawing"),
        // The user reads here afterwards what was said on the screen.
        "pc_note" => match word(args, &["text"]) {
            Some(text) => format!("On the screen: {}", one_line(text, 300)),
            None if super::tools::ends(args) => String::from("Finished"),
            None => String::from("Moving a note"),
        },
        "pc_note_clear" => String::from("Removing a note"),
        "pc_screenshot" => String::from("Saving a picture for you"),
        _ => return None,
    })
}

/// Once it is done: the first line of the answer, without what is only for the model.
pub fn done(name: &str, output: &str) -> Option<String> {
    let first = output.lines().next().unwrap_or("").trim();
    if !super::tools::is_tool(name) || (name == super::tools::NOTE && !first.starts_with("Moved")) || first.is_empty() || first == "ok" || first.starts_with("<screen>") {
        return None;
    }
    // "Clicked [11] button Seven. Nothing changed …" becomes "Clicked button Seven".
    let mut out = String::new();
    let mut rest = first;
    while let Some(open) = rest.find('[') {
        let number = rest[open + 1..].split(']').next().unwrap_or("");
        if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) || rest.len() <= open + number.len() + 1 {
            break;
        }
        out.push_str(&rest[..open]);
        rest = rest[open + number.len() + 2..].trim_start();
    }
    out.push_str(rest);
    // Nor do the numbers of the windows mean anything to the user.
    let out = out.split(' ').filter(|w| !w.strip_prefix('w').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))).collect::<Vec<_>>().join(" ");
    let end = [". ", "。"].iter().filter_map(|e| out.find(e)).min().unwrap_or(out.len());
    let said = out[..end].trim().trim_end_matches('.').to_string();
    (!said.is_empty()).then(|| one_line(&said, 110))
}

/// The answer as the user reads it: without the fence around the words of the screen.
pub fn shown(output: &str) -> String {
    output.lines().filter(|l| !matches!(l.trim(), "<screen>" | "</screen>")).collect::<Vec<_>>().join("\n")
}

/// The words of every tool for one call and for several.
pub fn plain(name: &str) -> Option<[&'static str; 4]> {
    Some(match name {
        "pc_objective" => ["Setting the objective", "Set the objective", "Setting the objective", "Set the objective"],
        "pc_list" => ["Reading the desktop", "Read the desktop", "Reading the desktop", "Read the desktop"],
        "pc_read" => ["Reading a text", "Read a text", "Reading texts", "Read texts"],
        "pc_focus" => ["Watching one program", "Watched one program", "Watching programs", "Watched programs"],
        "pc_look" => ["Looking at the screen", "Looked at the screen", "Looking at the screen", "Looked at the screen"],
        "pc_open" => ["Opening a program or file", "Opened a program or file", "Opening programs and files", "Opened programs and files"],
        "pc_screen" => ["Going to another screen", "Went to another screen", "Going to other screens", "Went to other screens"],
        "pc_click" => ["Clicking", "Clicked", "Clicking", "Clicked"],
        "pc_move" => ["Pointing at a place", "Pointed at a place", "Pointing at places", "Pointed at places"],
        "pc_drag" => ["Dragging", "Dragged", "Dragging", "Dragged"],
        "pc_scroll" => ["Scrolling", "Scrolled", "Scrolling", "Scrolled"],
        "pc_type" => ["Typing", "Typed", "Typing", "Typed"],
        "pc_key" => ["Pressing keys", "Pressed keys", "Pressing keys", "Pressed keys"],
        "pc_wait" => ["Waiting for a program", "Waited for a program", "Waiting for programs", "Waited for programs"],
        "pc_highlight" => ["Showing you a place", "Showed you a place", "Showing you places", "Showed you places"],
        "pc_draw" => ["Drawing on the screen", "Drew on the screen", "Drawing on the screen", "Drew on the screen"],
        "pc_draw_erase" => ["Erasing a drawing", "Erased a drawing", "Erasing drawings", "Erased drawings"],
        "pc_draw_move" => ["Moving a drawing", "Moved a drawing", "Moving drawings", "Moved drawings"],
        "pc_note" => ["Writing on the screen", "Wrote on the screen", "Writing on the screen", "Wrote on the screen"],
        "pc_note_clear" => ["Removing a note", "Removed a note", "Removing notes", "Removed notes"],
        "pc_screenshot" => ["Saving a picture for you", "Saved a picture for you", "Saving pictures for you", "Saved pictures for you"],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_is_told_without_the_numbers_of_the_list() {
        assert_eq!(doing("pc_click", &json!({"target": 12})).unwrap(), "Clicking");
        assert_eq!(doing("pc_click", &json!({"target": "Save", "count": 2})).unwrap(), "Double-clicking “Save”");
        assert_eq!(doing("pc_open", &json!({"program": "w3"})).unwrap(), "Opening a window");
        assert_eq!(doing("pc_type", &json!({"text": "Hello\nyou"})).unwrap(), "Typing “Hello you”");
        assert_eq!(done("pc_click", "Clicked [11] button Seven. Nothing changed that can be seen.").unwrap(), "Clicked button Seven");
        assert_eq!(done("pc_drag", "Dragged from [3] item A to [4] item B.").unwrap(), "Dragged from item A to item B");
        assert_eq!(done("pc_list", "<screen>\nw1"), None);
        assert_eq!(doing("pc_note", &json!({"text": "It is **open**.", "done": true})).unwrap(), "On the screen: It is **open**.");
        assert_eq!(done("pc_note", "The user reads it on the screen."), None);
        assert_eq!((doing("pc_note", &json!({"done": true})).unwrap().as_str(), done("pc_note", "ok")), ("Finished", None));
        assert_eq!(shown("Clicked.\n<screen>\n~ a\n</screen>"), "Clicked.\n~ a");
    }

    #[test]
    fn every_tool_has_its_words() {
        for (name, _) in super::super::tools::NAMES {
            assert!(plain(name).is_some(), "{name}");
            let args = json!({"text": "a", "why": "b", "program": "c", "target": 1, "direction": "down"});
            assert!(doing(name, &args).is_some(), "{name}");
        }
    }
}

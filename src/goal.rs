// A goal belongs to one chat until it is verified complete or the user clears it. The command
// starts or resumes it; the completion and pause tools are the only ways the model ends its run.

use serde_json::{json, Value};

use crate::tools::{self, Report};

fn no(output: impl Into<String>) -> Report {
    Report {
        ok: false,
        output: output.into(),
    }
}

fn yes(output: impl Into<String>) -> Report {
    Report {
        ok: true,
        output: output.into(),
    }
}

pub const COMMAND_WORD: &str = "/goal";
pub const COMMAND_WORDS: &str = "Pursue a goal through the planning, work and checks it needs. The model keeps going until it verifies completion.";
pub const CRITERIA_NAME: &str = "set_goal_criteria";
pub const COMPLETE_NAME: &str = "complete_goal";
pub const PAUSE_NAME: &str = "pause_goal";
pub const UPDATE_NAME: &str = "update_goal_criterion";

// The instruction of a goal, in the system message at the top of the conversation. It is the
// same text from the start of the goal to long after it closed: the server keeps its work on a
// prompt only up to the first word that differs, so a change here would have the whole context
// read again. What happens to the goal is told further down, by the calls that make it happen.
pub fn system_prompt(goal: &str) -> String {
    format!(
        "ACTIVE GOAL — pursue this to verified completion\n\nGoal: {goal}\n\nThis instruction stays here after the goal is closed. It holds until {complete_tool} is accepted further down in the conversation; from then on the goal is finished, and later messages are ordinary ones. The acceptance criteria are the ones registered with {criteria_tool}. While a question asked with {pause_tool} has no answer from the user, ask it or explain the blocker briefly, and do not act on the goal.\n\nKeep this goal active across messages, tool results, errors and handoff summaries. A normal answer that sounds finished does not complete it. Continue working until the completion tool accepts a verified report, unless essential user input is required or the user clears the goal.\n\
         \n\
         Work to the user's actual request and constraints. Before changing anything, call {criteria_tool} to register concise, task-appropriate acceptance criteria and a measurable finish line. Scale the criteria and method to the task: a simple creative task may need only one criterion and an editorial review; do not invent code tests or unnecessary steps. For a nontrivial technical task, inspect the current state, make an ordered plan, implement the needed changes, run relevant checks, inspect their results and the final changes, then repair and rerun failures until every criterion passes. Research goals need sourced, current evidence when available. Use available tools when they materially help, and never say a check passed unless its result supports that claim.\n\
         \n\
         Preserve every registered criterion and progress in handoff summaries. Add new criteria when the user's clarification adds requirements; never remove or weaken one already registered on your own. A registered criterion can be changed or removed only with {update_tool}, and only when the user, in a message of their own sent after the criteria were last changed, asked for that change or allowed it; the program refuses the call unless it finds their words. A criterion being hard, failing, or out of reach is never a reason: pause with {pause_tool} and ask the user instead. If the user explicitly replaces the objective, they can start a new one with /goal. If a tool fails, diagnose it and try a sound alternative. Do not abandon unfinished criteria or call the goal complete because the context is short, a step limit was reached, or work is difficult. If a required decision, permission, or fact is unavailable and you cannot make safe progress without it, use the pause tool with one specific question; otherwise keep working.\n\
         \n\
         Call the completion tool only after every registered criterion is met. Send a concise result and one check for every registered criterion, naming each by its number from the list the criteria call returned; the goal text does not need repeating. The evidence of a check must describe an actual observable check or result. A failed or unverified criterion means the goal is still active; continue the work instead. If the report is refused, the reply says what to fix: fix that and call again. Once completion is accepted, give the user a concise final report.",
        criteria_tool = CRITERIA_NAME,
        complete_tool = COMPLETE_NAME,
        pause_tool = PAUSE_NAME,
        update_tool = UPDATE_NAME,
    )
}

// The criteria registered before a handoff summary, said again after it, since the call that
// registered them is no longer sent.
pub fn criteria_words(criteria: &[String]) -> String {
    let listed = criteria
        .iter()
        .enumerate()
        .map(|(index, criterion)| format!("{}. {}", index + 1, criterion))
        .collect::<Vec<_>>()
        .join("\n");
    format!("Registered acceptance criteria of the goal (all must pass):\n{listed}")
}

// The user-role continuation placed after an ordinary model answer that did not complete the
// goal. It is transient and is not written into the visible transcript.
pub fn continue_prompt(goal: &str) -> String {
    format!(
        "[Continue pursuing the active goal: {goal}. Your previous message did not complete it. Work on the remaining acceptance criteria now; do not repeat that message or claim completion without passing evidence for every relevant criterion. Use the available tools when they help.]"
    )
}

// Extra summary instructions keep the objective and its unfinished criteria intact when the
// conversation is compacted.
pub fn handoff_prompt(prompt: &str, goal: &str, criteria: &[String], paused: bool) -> String {
    format!(
        "{prompt}\n\nACTIVE GOAL — NOT COMPLETE\nGoal: {goal}\nRegistered criteria: {}\nState: {}\nPreserve the exact objective, user constraints, every acceptance criterion, completed work, actual check results, failures still being repaired, and the next concrete step. Do not describe the goal as complete unless it was explicitly verified and accepted by the completion tool.",
        if criteria.is_empty() { String::from("none yet") } else { criteria.join("; ") },
        if paused { "paused while waiting for user input" } else { "in progress" }
    )
}

// Tools only offered while a goal is active.
pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": CRITERIA_NAME,
                "description": tools::with_rule(String::from(
                    "Register the acceptance criteria of the active goal before changing anything: short, checkable statements of what must be true when the goal is done. The reply numbers them. Criteria sent are added to the ones already registered, which are never removed, so call again with only the new ones when the user adds a requirement.",
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "criteria": {
                            "type": "array",
                            "description": "Nonempty list of short, observable finish criteria. A short list for complex work, one or two for a simple task.",
                            "items": { "type": "string", "minLength": 1 }
                        }
                    },
                    "required": ["criteria"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": COMPLETE_NAME,
                "description": tools::with_rule(String::from(
                    "Close the active goal once every registered criterion is met and checked. Send one check for each criterion, naming it by its number from the list set_goal_criteria returned, with the evidence that it passed. The goal text does not need repeating. If the report is refused, the reply says exactly what to fix and lists the criteria; fix that and call again. This records completion; it does not do the work.",
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string", "description": "Short description of the finished result." },
                        "checks": {
                            "type": "array",
                            "description": "One item per criterion.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "criterion": { "type": "integer", "description": "The number of the criterion, as listed when the criteria were registered." },
                                    "evidence": { "type": "string", "description": "What was run or looked at, and what it showed." },
                                    "passed": { "type": "boolean", "description": "True when the evidence shows the criterion is met. Defaults to true." }
                                },
                                "required": ["criterion", "evidence"]
                            }
                        }
                    },
                    "required": ["summary", "checks"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": UPDATE_NAME,
                "description": tools::with_rule(String::from(
                    "Change or remove ONE registered acceptance criterion, ONLY because the user asked for exactly that or allowed it, in a message they wrote in this chat after the criteria were last changed. The program checks `user_words` against the user's messages and refuses the call if it does not find them. NEVER use this tool on your own initiative or to make the goal easier: a criterion that is hard, failing, impossible, slow, or beyond your tools or context is not a reason. If you think a criterion is wrong, call pause_goal and ask the user, wait for their reply, and only then use this tool with their reply quoted. To add a criterion, use set_goal_criteria instead.",
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["replace", "remove"], "description": "replace: reword the criterion. remove: delete it." },
                        "criterion": { "type": "integer", "description": "The number of the criterion, as listed when the criteria were registered." },
                        "new_text": { "type": "string", "description": "For replace: the new wording of the criterion." },
                        "user_words": { "type": "string", "description": "The user's own words, copied exactly from their message, asking for or allowing this change. Not a paraphrase and not your own words." }
                    },
                    "required": ["action", "criterion", "user_words"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": PAUSE_NAME,
                "description": tools::with_rule(String::from(
                    "Pause an active goal only when one essential user decision, permission, or fact blocks all safe progress. Ask one specific question and state why it is needed. The goal remains active and resumes when the user replies. Do not use this for ordinary uncertainty, tool failures, or work you can investigate yourself.",
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "reason": { "type": "string", "description": "Why no safe progress is possible without user input." },
                        "question": { "type": "string", "description": "One concise, necessary question for the user." }
                    },
                    "required": ["reason", "question"]
                }
            }
        }),
    ]
}

// ---------------------------------------------------------------- matching criteria

// A text with its case, spacing and punctuation taken out, so a criterion the model writes again
// from memory still matches the one that was registered.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .split(|one: char| !one.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word.to_lowercase());
    }
    out
}

// The registered criteria, numbered the way the model is told to name them.
pub fn numbered(criteria: &[String]) -> String {
    criteria
        .iter()
        .enumerate()
        .map(|(index, criterion)| format!("{}. {}", index + 1, criterion))
        .collect::<Vec<_>>()
        .join("\n")
}

// The number a criterion was named by, when it was named by one: 2, "2", "#2", "2.", "criterion 2".
fn named_by_number(value: &Value) -> Option<usize> {
    if let Some(number) = value.as_u64() {
        return usize::try_from(number).ok();
    }
    let text = value.as_str()?.trim();
    let text = text
        .strip_prefix("criterion")
        .or_else(|| text.strip_prefix("Criterion"))
        .unwrap_or(text)
        .trim()
        .trim_start_matches('#')
        .trim_end_matches(['.', ')', ':'])
        .trim();
    if !text.is_empty() && text.chars().all(|one| one.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

// Which registered criterion a report names: by number, or by its text however it was copied. A text
// that is the start of one criterion, or holds one whole, names it when no other fits as well.
fn which(value: &Value, criteria: &[String]) -> Result<usize, String> {
    if let Some(number) = named_by_number(value) {
        return if (1..=criteria.len()).contains(&number) {
            Ok(number - 1)
        } else {
            Err(format!("There is no criterion {number}"))
        };
    }
    let said = plain(value.as_str().unwrap_or_default());
    if said.is_empty() {
        return Err(String::from("A check names no criterion"));
    }
    let own: Vec<String> = criteria.iter().map(|one| plain(one)).collect();
    if let Some(at) = own.iter().position(|one| *one == said) {
        return Ok(at);
    }
    let near: Vec<usize> = own
        .iter()
        .enumerate()
        .filter(|(_, one)| {
            (said.len() >= 12 && (one.starts_with(&said) || one.contains(&said)))
                || (one.len() >= 12 && said.contains(one.as_str()))
        })
        .map(|(at, _)| at)
        .collect();
    match near.as_slice() {
        [one] => Ok(*one),
        [] => Err(String::from("A check names no registered criterion")),
        _ => Err(String::from("A check names more than one registered criterion")),
    }
}

// What is shown of a goal call while it is written and once it is in the chat: the words of the
// call, not its raw parts.
pub fn shown(name: &str, raw: &str) -> String {
    let parsed = tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(value) = parsed else {
        return tools::live_arguments(raw);
    };
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    match name {
        CRITERIA_NAME => value
            .get("criteria")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .enumerate()
                    .map(|(at, one)| format!("{}. {}", at + 1, one.trim()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default(),
        COMPLETE_NAME => {
            let mut lines = vec![text("summary")];
            for (at, check) in value
                .get("checks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let which = match check.get("criterion") {
                    Some(Value::String(one)) if named_by_number(check.get("criterion").unwrap_or(&Value::Null)).is_none() => {
                        one.chars().take(60).collect::<String>()
                    }
                    Some(one) => format!("criterion {}", named_by_number(one).unwrap_or(at + 1)),
                    None => format!("criterion {}", at + 1),
                };
                let proof = check.get("evidence").and_then(Value::as_str).unwrap_or_default().trim();
                lines.push(format!("{which}: {proof}"));
            }
            lines.retain(|one| !one.trim().is_empty());
            lines.join("\n")
        }
        UPDATE_NAME => {
            let number = value
                .get("criterion")
                .and_then(named_by_number)
                .map(|one| one.to_string())
                .unwrap_or_default();
            let first = if text("action") == "remove" {
                format!("Remove criterion {number}")
            } else {
                format!("Replace criterion {number}: {}", text("new_text"))
            };
            format!("{first}\nUser said: \u{201c}{}\u{201d}", text("user_words"))
        }
        PAUSE_NAME => [text("question"), text("reason")]
            .into_iter()
            .filter(|one| !one.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => tools::live_arguments(raw),
    }
}

// Register criteria. The criteria sent are added to the ones already registered: nothing registered
// is ever removed, so a call may send only the new ones or the whole list. The goal named in the call
// is not checked; the chat has one active goal and it is that one.
pub fn set_criteria(
    raw: &str,
    _active_goal: &str,
    existing: &[String],
) -> Result<Vec<String>, String> {
    let parsed =
        tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(value) = parsed else {
        return Err(String::from("The acceptance criteria were not valid JSON. Call again with `criteria`: a list of short, checkable statements."));
    };
    let Some(items) = value.get("criteria").and_then(Value::as_array) else {
        return Err(String::from(
            "Provide `criteria`: a list of one or more short, checkable acceptance criteria.",
        ));
    };
    if items.is_empty() {
        return Err(String::from("`criteria` is empty. Provide one or more short, checkable acceptance criteria."));
    }
    let mut criteria: Vec<String> = existing.to_vec();
    let mut total_chars: usize = criteria.iter().map(|one| one.chars().count()).sum();
    for item in items {
        let Some(text) = item.as_str().map(str::trim).filter(|text| !text.is_empty()) else {
            return Err(String::from(
                "Every acceptance criterion must be nonempty text.",
            ));
        };
        let chars = text.chars().count();
        if chars > 500 {
            return Err(String::from(
                "Keep each acceptance criterion under 500 characters; say what is checked, not how.",
            ));
        }
        // One already registered, however it was written again, stays as it was registered.
        let again = plain(text);
        if criteria.iter().any(|one| plain(one) == again) {
            continue;
        }
        total_chars += chars;
        if total_chars > 16_000 || criteria.len() >= 50 {
            return Err(String::from(
                "Too many criteria: keep to 50 criteria and 16,000 characters in all.",
            ));
        }
        criteria.push(String::from(text));
    }
    Ok(criteria)
}

// Change or remove one criterion, with nothing checked but the call itself. Used to apply a change that
// was accepted, and to read it again after a handoff summary.
pub fn apply_change(raw: &str, criteria: &[String]) -> Result<(Vec<String>, String), String> {
    let parsed =
        tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(value) = parsed else {
        return Err(String::from("The change was not valid JSON."));
    };
    let action = value.get("action").and_then(Value::as_str).unwrap_or_default().trim();
    let Some(number) = value.get("criterion").and_then(named_by_number) else {
        return Err(format!("Name the criterion by its number. The criteria are:\n{}", numbered(criteria)));
    };
    if !(1..=criteria.len()).contains(&number) {
        return Err(format!("There is no criterion {number}. The criteria are:\n{}", numbered(criteria)));
    }
    let at = number - 1;
    let mut changed = criteria.to_vec();
    let said = match action {
        "remove" => {
            if criteria.len() == 1 {
                return Err(String::from("That is the only criterion; a goal needs at least one. Replace it instead."));
            }
            let gone = changed.remove(at);
            format!("Removed criterion {number}: {gone}")
        }
        "replace" => {
            let text = value.get("new_text").and_then(Value::as_str).unwrap_or_default().trim();
            if text.is_empty() || text.chars().count() > 500 {
                return Err(String::from("For replace, `new_text` must be the new wording, under 500 characters."));
            }
            if changed.iter().enumerate().any(|(other, one)| other != at && plain(one) == plain(text)) {
                return Err(String::from("Another criterion already says that."));
            }
            let was = std::mem::replace(&mut changed[at], String::from(text));
            format!("Criterion {number} was: {was}\nCriterion {number} is now: {text}")
        }
        _ => return Err(String::from("`action` must be \"replace\" or \"remove\".")),
    };
    Ok((changed, said))
}

// A change of a criterion the user asked for. `user_messages` are the messages the user wrote after the
// criteria were last changed, and nothing else: the call is refused unless the words it quotes as
// theirs are in one of them.
pub fn change_criteria(
    raw: &str,
    criteria: &[String],
    user_messages: &[String],
) -> Result<(Vec<String>, String), String> {
    let parsed =
        tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let quoted = parsed
        .as_ref()
        .and_then(|value| value.get("user_words"))
        .and_then(Value::as_str)
        .map(plain)
        .unwrap_or_default();
    let refusal = || {
        String::from("REFUSED. Registered criteria may only be changed when the user asked for it or allowed it. The program did not find the words you quoted in any message the user sent after the criteria were last changed, so nothing changed and the goal is as it was. Do not change a criterion on your own, and do not try again with other words of your own. If a criterion cannot be met or seems wrong, call pause_goal and ask the user; only if they then say to change it, call this tool again quoting their reply exactly.")
    };
    if quoted.chars().count() < 12 {
        return Err(refusal());
    }
    if !user_messages.iter().any(|message| plain(message).contains(&quoted)) {
        return Err(refusal());
    }
    apply_change(raw, criteria)
}

// What the model is told once criteria are registered.
pub fn registered_words(criteria: &[String]) -> String {
    format!(
        "Registered {} acceptance criteria. They are kept through handoff summaries and cannot be removed; further calls only add to them. When the work is done, call {COMPLETE_NAME} with one check for each, naming it by its number:\n{}",
        criteria.len(),
        numbered(criteria)
    )
}

// Parse a completion report. Every registered criterion must have a passing check with evidence. A
// criterion is named by its number or by its text, and the report need not repeat the goal. When
// the report is refused, the reply says what to change and lists the criteria by number.
pub fn completion(raw: &str, _active_goal: &str, criteria: &[String]) -> Report {
    let parsed =
        tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(value) = parsed else {
        return no(format!("The completion report was not valid JSON. The goal remains active. Call again with `summary` and `checks`, one check per criterion:\n{}", numbered(criteria)));
    };
    if criteria.is_empty() {
        return no(format!("No acceptance criteria are registered yet. Register them with {CRITERIA_NAME} first. The goal remains active."));
    }
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if summary.is_empty() {
        return no("The completion report needs a short `summary` of the result. The goal remains active.");
    }
    if summary.chars().count() > 2_000 {
        return no("Keep the completion summary under 2,000 characters. The goal remains active.");
    }
    let Some(checks) = value.get("checks").and_then(Value::as_array) else {
        return no(format!("The completion report needs `checks`: one item per criterion, each with `criterion` (its number), `evidence`, and `passed`.\n{}\nThe goal remains active.", numbered(criteria)));
    };
    let mut proofs: Vec<Option<String>> = vec![None; criteria.len()];
    let mut problems: Vec<String> = Vec::new();
    for check in checks {
        let at = match check.get("criterion").map(|one| which(one, criteria)) {
            Some(Ok(at)) => at,
            Some(Err(why)) => {
                problems.push(format!("{why}. Name a criterion by its number."));
                continue;
            }
            None => {
                problems.push(String::from("A check has no `criterion`. Name it by its number."));
                continue;
            }
        };
        let number = at + 1;
        let proof = check
            .get("evidence")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        // A check that does not say `passed` and has evidence is a passing one.
        let passed = check.get("passed").and_then(Value::as_bool).unwrap_or(true);
        if !passed {
            problems.push(format!("Criterion {number} is marked as not passed. Finish it, check it, then report it."));
        } else if proof.is_empty() {
            problems.push(format!("Criterion {number} has no `evidence`. Say what you ran or looked at and what it showed."));
        } else if proof.chars().count() > 2_000 {
            problems.push(format!("The evidence for criterion {number} is over 2,000 characters. Shorten it."));
        } else if proofs[at].is_some() {
            problems.push(format!("Criterion {number} is reported twice. Send one check for each."));
        } else {
            proofs[at] = Some(String::from(proof));
        }
    }
    for (at, proof) in proofs.iter().enumerate() {
        if proof.is_none() && !problems.iter().any(|one| one.starts_with(&format!("Criterion {} ", at + 1))) {
            problems.push(format!("Criterion {} has no passing check.", at + 1));
        }
    }
    if !problems.is_empty() {
        return no(format!(
            "The goal was not closed and remains active. Fix these and call {COMPLETE_NAME} again:\n- {}\nThe criteria are:\n{}",
            problems.join("\n- "),
            numbered(criteria)
        ));
    }
    let evidence: Vec<String> = criteria
        .iter()
        .zip(&proofs)
        .enumerate()
        .map(|(at, (criterion, proof))| {
            format!("{}. {}: {}", at + 1, criterion, proof.as_deref().unwrap_or_default())
        })
        .collect();
    yes(format!(
        "Goal completion accepted. Result: {summary}\nVerified checks:\n{}\nNow give the user a concise final report grounded in this evidence.",
        evidence.join("\n")
    ))
}

// A blocked goal remains stored but stops automatic continuation until the user responds.
pub fn pause(raw: &str) -> Report {
    let parsed =
        tools::extract_object(raw).and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(value) = parsed else {
        return no("The pause request was not valid JSON. Continue the goal or provide a valid reason and question.");
    };
    let reason = value
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let question = value
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if reason.is_empty() || question.is_empty() {
        return no(
            "A pause needs a specific blocker and a concise question. The goal remains active.",
        );
    }
    if reason.chars().count() > 2_000 || question.chars().count() > 1_000 {
        return no("Keep the pause reason under 2,000 characters and the question under 1,000. The goal remains active.");
    }
    yes(format!(
        "The goal is paused, not complete. The user must answer this question before work can safely continue: {question}\nReason: {reason}\nAsk the user this question plainly, then wait."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_needs_passing_evidence_for_every_criterion() {
        let criteria = vec![String::from("Valid syntax"), String::from("No regressions in the suite")];
        let valid = r#"{"summary":"Parser added","checks":[{"criterion":1,"evidence":"Compilation succeeded"},{"criterion":2,"passed":true,"evidence":"All 40 tests pass"}]}"#;
        let accepted = completion(valid, "Create and verify the parser", &criteria);
        assert!(accepted.ok, "{}", accepted.output);
        assert!(accepted.output.contains("Compilation succeeded") && accepted.output.contains("2. No regressions"));

        // The goal need not be repeated, and a wrong one does not matter.
        assert!(completion(&valid.replace("{\"summary\"", "{\"goal\":\"nonsense\",\"summary\""), "Create parser", &criteria).ok);
        let failed = valid.replace("\"passed\":true", "\"passed\":false");
        let refused = completion(&failed, "g", &criteria);
        assert!(!refused.ok && refused.output.contains("Criterion 2 is marked as not passed"), "{}", refused.output);
        let bare = valid.replace("Compilation succeeded", "");
        let refused = completion(&bare, "g", &criteria);
        assert!(!refused.ok && refused.output.contains("Criterion 1 has no `evidence`"), "{}", refused.output);
        // One criterion left out is named, and the criteria are listed by number.
        let one = r#"{"summary":"x","checks":[{"criterion":1,"evidence":"ok"}]}"#;
        let refused = completion(one, "g", &criteria);
        assert!(!refused.ok && refused.output.contains("Criterion 2 has no passing check") && refused.output.contains("2. No regressions"), "{}", refused.output);
        assert!(!completion(valid, "g", &[]).ok);
    }

    #[test]
    fn a_criterion_is_named_by_number_or_by_text_however_it_was_copied() {
        let criteria = vec![
            String::from("A looped-layer variant of Qwen4 exists as a GGUF file under ./looped/, and runs."),
            String::from("The file size is reported and is not more than ~1.05x the original."),
        ];
        let by = |first: &str, second: &str| {
            completion(
                &format!(r#"{{"summary":"done","checks":[{{"criterion":{first},"evidence":"seen"}},{{"criterion":{second},"evidence":"seen"}}]}}"#),
                "g",
                &criteria,
            )
        };
        assert!(by("1", "2").ok);
        assert!(by("\"1\"", "\"#2\"").ok);
        assert!(by("\"criterion 2\"", "\"1.\"").ok);
        // The text copied loosely: other case, other spacing and punctuation, or only the start.
        assert!(by(
            "\"a looped layer variant of qwen4 exists as a gguf file under ./looped/ and runs\"",
            "\"The file size is reported and is not more than 1.05x the original\""
        ).ok);
        assert!(by("\"A looped-layer variant of Qwen4 exists\"", "\"The file size is reported\"").ok);
        // Out of range, and two checks for one criterion, are said plainly.
        let refused = by("3", "2");
        assert!(!refused.ok && refused.output.contains("There is no criterion 3"), "{}", refused.output);
        let twice = by("1", "1");
        assert!(!twice.ok && twice.output.contains("reported twice"), "{}", twice.output);
    }

    #[test]
    fn acceptance_criteria_are_only_ever_added_to() {
        let first = set_criteria(r#"{"criteria":["Story is under 500 words"]}"#, "Write a short story", &[]).unwrap();
        assert_eq!(first, ["Story is under 500 words"]);
        // Only the new one, or the whole list, or the same one written a little differently.
        let added = set_criteria(r#"{"criteria":["Includes the requested character"]}"#, "g", &first).unwrap();
        assert_eq!(added, ["Story is under 500 words", "Includes the requested character"]);
        let again = set_criteria(
            r#"{"criteria":["story is under 500 words!","Includes the requested character","Has a title"]}"#,
            "g",
            &added,
        )
        .unwrap();
        assert_eq!(again.len(), 3);
        assert_eq!(again[0], "Story is under 500 words", "a criterion keeps the words it was registered with");
        assert!(set_criteria(r#"{"criteria":[]}"#, "g", &first).is_err());
        assert!(registered_words(&again).contains("3. Has a title"));
    }

    #[test]
    fn a_criterion_changes_only_on_words_the_user_wrote() {
        let criteria = vec![String::from("Tests pass"), String::from("Docs are updated"), String::from("Looks good")];
        let said = vec![String::from("Please drop the docs criterion, I will write them myself.")];
        let remove = r#"{"action":"remove","criterion":2,"user_words":"drop the docs criterion"}"#;
        let (left, told) = change_criteria(remove, &criteria, &said).expect("the user asked for it");
        assert_eq!(left, ["Tests pass", "Looks good"]);
        assert!(told.contains("Removed criterion 2"));
        let replace = r#"{"action":"replace","criterion":"1","new_text":"Unit tests pass","user_words":"Please drop the docs criterion, I will write them myself"}"#;
        assert_eq!(change_criteria(replace, &criteria, &said).unwrap().0[0], "Unit tests pass");
        // Words the user never wrote, words of the model, a paraphrase, nothing, and too little.
        for words in ["make the goal easier", "remove the criterion because it is hard", "", "ok", "docs"] {
            let call = format!(r#"{{"action":"remove","criterion":2,"user_words":"{words}"}}"#);
            let refused = change_criteria(&call, &criteria, &said).unwrap_err();
            assert!(refused.starts_with("REFUSED"), "{words}: {refused}");
        }
        assert!(change_criteria(remove, &criteria, &[]).is_err(), "no message of the user at all");
        assert!(change_criteria("not json", &criteria, &said).is_err());
        // Even with the user's words, the call itself has to be sound.
        let bad = r#"{"action":"remove","criterion":9,"user_words":"drop the docs criterion"}"#;
        assert!(change_criteria(bad, &criteria, &said).unwrap_err().contains("There is no criterion 9"));
        let lone = vec![String::from("Only one")];
        let last = r#"{"action":"remove","criterion":1,"user_words":"drop the docs criterion"}"#;
        assert!(change_criteria(last, &lone, &said).is_err());
        assert!(shown(UPDATE_NAME, replace).contains("User said:"));
    }

    #[test]
    fn what_is_shown_of_a_goal_call_is_its_words() {
        let shown_done = shown(COMPLETE_NAME, r#"{"summary":"All shipped","checks":[{"criterion":1,"evidence":"tests pass"},{"criterion":"The file is small","evidence":"1.02x"}]}"#);
        assert_eq!(shown_done, "All shipped\ncriterion 1: tests pass\nThe file is small: 1.02x");
        assert_eq!(shown(CRITERIA_NAME, r#"{"criteria":["a","b"]}"#), "1. a\n2. b");
        assert_eq!(shown(PAUSE_NAME, r#"{"reason":"r","question":"Which one?"}"#), "Which one?\nr");
    }

    #[test]
    fn a_pause_requires_a_reason_and_question_but_keeps_the_goal_open() {
        let report = pause(
            r#"{"reason":"The target environment is unknown","question":"Which environment should I target?"}"#,
        );
        assert!(report.ok);
        assert!(report.output.contains("not complete"));
        assert!(!pause(r#"{"reason":"unknown","question":" "}"#).ok);
    }

    #[test]
    fn goal_prompt_scales_verification_to_the_requested_work() {
        let prompt = system_prompt("Write a story");
        assert!(prompt.contains("do not invent code tests"));
        assert!(prompt.contains("set_goal_criteria"));
        assert!(prompt.contains("completion tool"));
        assert!(prompt.contains("by its number"));
        assert!(continue_prompt("Write a story").contains("previous message did not complete it"));
        assert!(handoff_prompt("Summarize", "Write a story", &[], false).contains("NOT COMPLETE"));
    }

    #[test]
    fn active_goal_and_criteria_survive_chat_metadata_serialization() {
        let mut saved = crate::store::ChatMeta::default();
        saved.goal = Some(String::from("Repair and verify the feature"));
        saved.goal_started = 1_800_000_000;
        saved.goal_criteria = vec![String::from("The regression check passes")];
        saved.goal_paused = true;
        let encoded = serde_json::to_string(&saved).expect("goal metadata serializes");
        let restored: crate::store::ChatMeta =
            serde_json::from_str(&encoded).expect("goal metadata restores");
        assert_eq!(restored.goal, saved.goal);
        assert_eq!(restored.goal_started, saved.goal_started);
        assert_eq!(restored.goal_criteria, saved.goal_criteria);
        assert!(restored.goal_paused);
    }

    // The criteria are never refused for the goal text that comes with them: the chat has one active goal, and it is that one.
    // A model that copies the goal wrongly, or leaves it out, or sends words of its own, registers its criteria all the same.
    #[test]
    fn criteria_register_whatever_goal_text_comes_with_them() {
        for raw in [
            r#"{"criteria":["It runs"]}"#,
            r#"{"goal":"","criteria":["It runs"]}"#,
            r#"{"goal":"something else entirely","criteria":["It runs"]}"#,
            r#"{"goal":"Make it work","criteria":["It runs"]}"#,
            r#"{"goal":"\nMake it work ","criteria":["It runs"]}"#,
        ] {
            let got = set_criteria(raw, "Make it work", &[]).unwrap_or_else(|why| panic!("{raw}: {why}"));
            assert_eq!(got, vec![String::from("It runs")], "{raw}");
        }
    }

    // What the model is told reads as sentences: no refusal says "are" of one thing, or "none" of a count.
    #[test]
    fn the_refusals_read_as_sentences() {
        let all = [
            set_criteria("nonsense", "g", &[]).unwrap_err(),
            set_criteria(r#"{"criteria":[]}"#, "g", &[]).unwrap_err(),
            set_criteria(r#"{"criteria":[" "]}"#, "g", &[]).unwrap_err(),
            apply_change(r#"{"action":"remove","criterion":9}"#, &[String::from("a")]).unwrap_err(),
        ];
        for one in all {
            assert!(one.chars().next().is_some_and(|c| c.is_uppercase() || c == '`'), "{one}");
            assert!(one.trim_end().ends_with(['.', ':', '`']) || one.contains('\n'), "{one}");
            assert!(!one.contains("do not name") && !one.contains("exact active goal"), "{one}");
        }
    }
}

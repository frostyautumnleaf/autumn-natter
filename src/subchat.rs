// Subchats: a task handed to a fresh chat so that what it reads does not fill this one.
//
// A web search of a dozen pages takes tens of thousands of tokens of reading to find a sentence.
// Done in the main chat, those tokens stay in its context for good, and every later answer pays for
// them. A subchat is the main chat's way to do such a task elsewhere: it names the task and the
// background, a second conversation does the reading, and only its short result comes back.
//
// This is not an agent running beside the main chat. There is one model and one chat is answered at
// a time; what moves is the model's processed context. While the subchat works, the context of the
// main chat is written out of the slot (the same swap that two chats of one server make, see
// `contexts`), the subchat's is in the slot, and when the subchat asks a question or finishes, the
// main chat's is read back in. The subchat starts from the very same head as the main chat - the
// same system message, the same list of tools - so the server does not read that head again; its own
// instructions come after it, and its two tools are added to the list the way a tool switched on
// late is, without the head being read over (see `toolnotes`).
//
// Four tools, two for each side:
//
// * the main chat has `subchat_create`, which gives the task, and `subchat_reply`, which answers a
//   question the subchat asked;
// * the subchat has `subchat_ask`, a question to the main chat that it cannot go on without, and
//   `subchat_complete`, which ends it with its result.
//
// The task is given the way a goal is: the subchat is kept at it until it calls one of its two
// tools, and a turn that ends without either is answered with a message that tells it to go on.
// The subchat is not a chat of the user's. It has no file, is not in the list of chats, and takes
// no message from the user; the user watches it in the side bar.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::{extract_object, with_rule};

pub const CREATE_NAME: &str = "subchat_create";
pub const REPLY_NAME: &str = "subchat_reply";
pub const ASK_NAME: &str = "subchat_ask";
pub const COMPLETE_NAME: &str = "subchat_complete";

// The first message of a subchat, the one the user sees at its head. The task itself is in the
// instructions that follow the head, where a goal's is.
pub const FIRST_MESSAGE: &str = "Begin the task.";

// True of any of the four tools.
pub fn is_tool(name: &str) -> bool {
    matches!(name, CREATE_NAME | REPLY_NAME | ASK_NAME | COMPLETE_NAME)
}

// The two tools only the main chat may call, and the two only a subchat may.
pub fn is_main_tool(name: &str) -> bool {
    matches!(name, CREATE_NAME | REPLY_NAME)
}

pub fn is_sub_tool(name: &str) -> bool {
    matches!(name, ASK_NAME | COMPLETE_NAME)
}

// Where a subchat is in its task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    // At work, or waiting to be set going.
    #[default]
    Working,
    // Stopped on a question the main chat has not answered yet.
    Asked,
    // Finished: it is about to be taken away.
    Done,
}

// What a subchat is, kept on its meta: whose it is, what it was given, and where it stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    // The chat that made it, and that waits on it.
    pub parent: String,
    pub details: String,
    pub context: String,
    pub phase: Phase,
    // The question it asked, while it waits for the answer.
    pub question: String,
    // The message it finished with.
    pub result: String,
}

// ---------------------------------------------------------------- the words

// What the main chat is told about subchats, once, in the head of the chat. It is kept short: the
// tool descriptions say the rest.
pub fn main_prompt() -> String {
    format!(
        "SUBCHATS\n\nA subchat does a task that needs a lot of reading or searching but has a short answer, so what it reads never enters this conversation. Use {create} for work such as researching a question over many web pages, going through many files for one fact, or comparing several sources. Do not use it for a short task you can do directly, or for work whose steps the user should see here.\n\nThe subchat begins with none of this conversation: it is given only `task_details` (what to do and what to bring back) and `task_context` (everything it needs to know that you know). Write both so that a stranger could do the task. It works while you wait, then its result is the result of {create}. Use that result; do not repeat the work. If it comes back as a question, answer it at once and precisely with {reply}; the subchat then goes on. One subchat is open at a time.",
        create = CREATE_NAME,
        reply = REPLY_NAME,
    )
}

// What a subchat is told, after the head it shares with the main chat. The task is given as a
// goal is: it is the whole of the subchat's work, and the subchat does not stop until it ends it.
pub fn sub_prompt(details: &str, context: &str) -> String {
    format!(
        "SUBCHAT — a task given to you by the main chat\n\nYou are a subchat: a second conversation opened by the main chat, with the same tools and settings, to do one task so that its reading stays out of the main chat. The user is not in this conversation and cannot answer you. The main chat waits for your result.\n\nTask:\n{details}\n\nContext from the main chat:\n{context}\n\nWork on the task until it is done, using your tools. Then call {complete} with a message that holds the whole result the main chat needs: complete and short, with the sources or evidence it asked for, and nothing it did not ask for. The main chat sees only that message, not your work. Calling {complete} ends this subchat.\n\nIf you cannot go on without information only the main chat has, and a reasonable assumption would not do, call {ask} with one precise question; use it only for what is critical, since the main chat's context is costly to come back to. You are paused until it answers, and its answer arrives as the next message.\n\nA normal answer does not finish the task. If you stop without calling {complete} or {ask}, you will be told to go on. Do not stop until the task is done or you are blocked on a critical question. If the context grows long it is summarised for you, and the task and what you have done stay.",
        complete = COMPLETE_NAME,
        ask = ASK_NAME,
    )
}

// The message that sends a subchat back to work when its turn ended without a tool of its own. It
// is transient, as a goal's is: it is not written into the visible transcript.
pub fn continue_prompt(details: &str) -> String {
    format!(
        "[Continue the subchat task: {details}. You stopped without finishing it. Work on what is left now. When the task is done, call {complete} with the whole result; if you are blocked on something only the main chat knows and cannot go on, call {ask} with one precise question. A normal answer does not end the subchat.]",
        complete = COMPLETE_NAME,
        ask = ASK_NAME,
    )
}

// The message of the main chat's answer, as the subchat reads it.
pub fn answer_message(answer: &str) -> String {
    format!("[Answer from the main chat to your question]\n{answer}\n\nGo on with the task.")
}

// What the main chat is told when the subchat finishes.
pub fn finished_words(message: &str) -> String {
    format!("Subchat finished. Its result:\n\n{}", message.trim())
}

// What the main chat is told when the subchat has a question for it.
pub fn asked_words(question: &str) -> String {
    format!(
        "The subchat is waiting on a question:\n\n{}\n\nAnswer it with {REPLY_NAME} (`answer`). The subchat goes on when you do; the result of that call is its next question or its result.",
        question.trim()
    )
}

// The notice a subchat is given for its tools, in place of the one a user's switch makes: nobody
// switched anything, the subchat just has other tools than the chat that made it.
pub fn sub_notice_words(words: &str) -> String {
    let mut text = words.to_string();
    for (from, to) in [
        (
            "IMPORTANT - TOOLS DISABLED. The user has switched off:",
            "IMPORTANT - NOT AVAILABLE IN A SUBCHAT. Tools only the main chat has:",
        ),
        (
            "They can no longer be used until the user enables them again; a call to one is ignored and nothing runs. This overrides everything said about them earlier.",
            "A call to one is ignored and nothing runs.",
        ),
        (
            "IMPORTANT - NEW TOOLS ENABLED. The user has switched on:",
            "IMPORTANT - SUBCHAT TOOLS. These tools are yours in this subchat:",
        ),
    ] {
        text = text.replace(from, to);
    }
    text
}

// ---------------------------------------------------------------- the calls

fn object(raw: &str) -> Option<Value> {
    let text = raw.trim();
    let cut = extract_object(text).unwrap_or(text);
    serde_json::from_str::<Value>(cut).ok().filter(Value::is_object)
}

// The words of one parameter, under the name it was asked for or one a model reaches for.
fn word(raw: &str, keys: &[&str]) -> String {
    match object(raw) {
        Some(call) => keys
            .iter()
            .find_map(|key| call.get(*key))
            .map(|value| match value {
                Value::String(one) => one.trim().to_string(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .unwrap_or_default(),
        None => String::new(),
    }
}

// What `subchat_create` was given.
pub fn create_args(raw: &str) -> (String, String) {
    (
        word(raw, &["task_details", "details", "task", "task_description"]),
        word(raw, &["task_context", "context", "background"]),
    )
}

pub fn reply_arg(raw: &str) -> String {
    word(raw, &["answer", "reply", "message", "text"])
}

pub fn ask_arg(raw: &str) -> String {
    word(raw, &["question", "ask", "message", "text"])
}

pub fn complete_arg(raw: &str) -> String {
    word(raw, &["message", "result", "summary", "answer", "text"])
}

// The one thing the call is about, as far as it has come: the first words of the task, the
// question, or the answer, for the header of the block while it is written.
pub fn partial_words(raw: &str) -> String {
    for key in ["task_details", "question", "answer", "message"] {
        let held = crate::tools::partial_text(raw.trim_start(), key);
        if !held.is_empty() {
            return held;
        }
    }
    String::new()
}

// ---------------------------------------------------------------- the definitions

// The tools of the main chat: giving a task, and answering a question of the subchat.
pub fn main_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": CREATE_NAME,
                "description": with_rule(String::from(
                    "Hand one self-contained task that needs much reading or searching but has a short answer to a subchat, so its reading stays out of this conversation. The subchat starts with none of this conversation; it is given only the two parameters. While it works you wait; the result of this call is its final message, or a question it needs answered with subchat_reply. Not for short tasks."
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_details": { "type": "string", "description": "What the subchat must do and exactly what it must bring back." },
                        "task_context": { "type": "string", "description": "Everything it needs to know that you know: facts, constraints, file names, what is already tried. It cannot see this conversation." }
                    },
                    "required": ["task_details", "task_context"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": REPLY_NAME,
                "description": with_rule(String::from(
                    "Answer the question a subchat is waiting on, when the result of subchat_create or of an earlier subchat_reply says it has asked one. The result of this call is the subchat's next question or its final result."
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "answer": { "type": "string", "description": "The answer to the subchat's question, complete and precise." }
                    },
                    "required": ["answer"]
                }
            }
        }),
    ]
}

// The tools of a subchat: a question for the main chat, and the end of the task.
pub fn sub_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": ASK_NAME,
                "description": with_rule(String::from(
                    "Ask the main chat one question. Only for something critical to finishing the task that you cannot find out by working and cannot reasonably assume. You are paused until the main chat answers; the answer arrives as the next message."
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "question": { "type": "string", "description": "One precise question." }
                    },
                    "required": ["question"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": COMPLETE_NAME,
                "description": with_rule(String::from(
                    "Finish the task. `message` is the whole result for the main chat, which sees nothing else of your work: complete, short, with the evidence it asked for. This ends the subchat."
                )),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "message": { "type": "string", "description": "The final result for the main chat." }
                    },
                    "required": ["message"]
                }
            }
        }),
    ]
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn the_four_names_are_two_for_each_side() {
        for name in [CREATE_NAME, REPLY_NAME, ASK_NAME, COMPLETE_NAME] {
            assert!(is_tool(name));
            assert_ne!(is_main_tool(name), is_sub_tool(name), "{name} is on one side only");
        }
        assert!(!is_tool("web_search"));
        let names = |list: Vec<Value>| -> Vec<String> {
            list.iter().map(|one| one["function"]["name"].as_str().unwrap_or_default().to_string()).collect()
        };
        assert_eq!(names(main_definitions()), vec![CREATE_NAME, REPLY_NAME]);
        assert_eq!(names(sub_definitions()), vec![ASK_NAME, COMPLETE_NAME]);
        let sub = sub_definitions();
        assert_eq!(sub.len(), 2);
        assert_eq!(sub[1]["function"]["parameters"]["required"][0], "message");
    }

    #[test]
    fn the_arguments_are_read_under_the_names_a_model_uses() {
        let (details, context) = create_args(r#"{"task_details":"find the version","task_context":"it is a Java game"}"#);
        assert_eq!((details.as_str(), context.as_str()), ("find the version", "it is a Java game"));
        let (details, context) = create_args(r#"{"task":"a","background":"b"}"#);
        assert_eq!((details.as_str(), context.as_str()), ("a", "b"));
        assert_eq!(create_args("not json"), (String::new(), String::new()));
        assert_eq!(reply_arg(r#"{"answer":" yes "}"#), "yes");
        assert_eq!(ask_arg(r#"{"question":"which one?"}"#), "which one?");
        assert_eq!(complete_arg("```json\n{\"result\":\"done\"}\n```"), "done");
        assert_eq!(partial_words(r#"{"task_details":"find the ve"#), "find the ve");
    }

    #[test]
    fn the_words_say_what_each_side_must_do() {
        let sub = sub_prompt("DETAILS HERE", "CONTEXT HERE");
        assert!(sub.contains("DETAILS HERE") && sub.contains("CONTEXT HERE"));
        assert!(sub.contains(COMPLETE_NAME) && sub.contains(ASK_NAME));
        assert!(sub.contains("If you stop without calling"), "a goal-like instruction to go on");
        assert!(continue_prompt("T").contains("subchat_complete"));
        let main = main_prompt();
        assert!(main.contains(CREATE_NAME) && main.contains(REPLY_NAME) && main.contains("task_context"));
        assert!(asked_words("Which?").contains(REPLY_NAME));
        assert!(finished_words("  X ").ends_with("\n\nX"));
        assert!(answer_message("A").contains("Answer from the main chat"));
    }
}

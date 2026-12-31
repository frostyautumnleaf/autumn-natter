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
// A fifth tool, `second_opinion`, opens a subchat that checks the finished work of the main chat (see
// `engine/second_opinion.rs`). It is given what the user asked for and what came of it, and cannot ask
// back: the answer would tell it how the work was made.
//
// The task is given the way a goal is: the subchat is kept at it until it calls one of its two
// tools, and a turn that ends without either is answered with a message that tells it to go on.
// The subchat is not a chat of the user's. It has no file, is not in the list of chats, and takes
// no message from the user; the user watches it in the side bar.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::extract_object;

pub const CREATE_NAME: &str = "subchat_create";
pub const REPLY_NAME: &str = "subchat_reply";
pub const ASK_NAME: &str = "subchat_ask";
pub const COMPLETE_NAME: &str = "subchat_complete";
pub const REVIEW_NAME: &str = "second_opinion";

// The task of a subchat that checks the work, as the user reads it and as it is kept at it.
pub const REVIEW_TASK: &str = "Check the finished work and report what is wrong with it";

// The first message of a subchat, the one the user sees at its head. The task itself is in the
// instructions that follow the head, where a goal's is.
pub const FIRST_MESSAGE: &str = "Begin the task.";
// The one of a chat that checks: a small model answers "Begin the task" with a greeting.
pub const FIRST_CHECK: &str = "Begin the check now. Look first at what is really there, then try it out, and end with subchat_complete.";

// True of any of the five tools.
pub fn is_tool(name: &str) -> bool {
    is_main_tool(name) || is_sub_tool(name)
}

// The tools only the main chat may call, and the two only a subchat may.
pub fn is_main_tool(name: &str) -> bool {
    matches!(name, CREATE_NAME | REPLY_NAME | REVIEW_NAME)
}

// Whether a chat that checks the work of another may use a tool: it looks and tries, and changes
// nothing. A command may still write, for a build or a test has to.
pub fn review_may(name: &str) -> bool {
    use crate::{askuser, download, editfile, media, mockup, steps, suggest, tasks};
    if name == ASK_NAME || crate::computer::tools::is_tool(name) {
        return false;
    }
    if matches!(name, editfile::EDIT_NAME | editfile::CREATE_NAME | "browser_edit_file" | askuser::NAME | suggest::NAME | steps::NAME | download::NAME) {
        return false;
    }
    if media::is_tool(name) {
        return name == media::PROBE_NAME;
    }
    if mockup::is_tool(name) {
        return matches!(name, mockup::LOOK_NAME | mockup::READ_NAME);
    }
    if crate::board::is_tool(name) {
        return name == crate::board::READ_NAME;
    }
    if tasks::is_tool(name) {
        return matches!(name, tasks::VIEW_ALL_NAME | tasks::VIEW_ONE_NAME);
    }
    true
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
    // The newest report it wrote as a plain answer in place of finishing with it. It is what the main
    // chat is given when the subchat never makes the call, or is stopped.
    #[serde(default)]
    pub draft: String,
    // It checks the work of the chat that made it, and `context` is what it is told of that work.
    #[serde(default)]
    pub review: bool,
    // What a checking chat did to files although it may not, and whether that was undone.
    #[serde(default)]
    pub meddled: Vec<(String, bool)>,
}

// ---------------------------------------------------------------- the words

// What the main chat is told about subchats, once, in the head of the chat. It is kept short: the
// tool descriptions say the rest.
pub fn main_prompt() -> String {
    format!(
        "SUBCHATS\n\n\
         Use {create} for work that needs a lot of reading or searching but has a short answer, such as researching a question over many web pages, finding one fact in many files, or comparing several sources. Do not use it for a short task, or for work whose steps the user should see here.\n\n\
         The subchat sees only `task_details` and `task_context`, so write both for a stranger. Use its result and do not repeat the work. If it asks a question, answer at once and precisely with {reply}. Only one subchat runs at a time: for several, start the first now and the next when it has answered.",
        create = CREATE_NAME,
        reply = REPLY_NAME,
    )
}

// The head of a subchat lists the tools of the main chat, so a model that looks there for its own does
// not find them, and may trust that list over the notice that gave it the two.
fn own_tools(review: bool) -> String {
    let (names, are) = if review { (COMPLETE_NAME.to_string(), "is a real tool of yours") } else { (format!("{COMPLETE_NAME} and {ASK_NAME}"), "are real tools of yours") };
    format!("{names} {are} and work. The list of tools at the very start is that of the main chat, so you do not find them there: they were added after it. Call them like any other tool. {COMPLETE_NAME} takes one parameter, `message`.")
}

// What a subchat is told, after the head it shares with the main chat. The task is given as a
// goal is: it is the whole of the subchat's work, and the subchat does not stop until it ends it.
pub fn sub_prompt(details: &str, context: &str) -> String {
    format!(
        "SUBCHAT — a task given to you by the main chat\n\n\
         You are a second conversation, opened by the main chat to do one task with the same tools, so that its reading stays out of the main chat. The main chat waits for your result. The user is not here and cannot answer you.\n\n\
         Task:\n{details}\n\nContext from the main chat:\n{context}\n\n\
         Work until the task is done. Then call {complete} with the whole result: complete, short, with the sources or evidence that were asked for and nothing else. The main chat sees only that message, and the call ends this subchat. {own}\n\n\
         If you cannot go on without something only the main chat knows, and no reasonable assumption would do, call {ask} with one precise question. You are paused until the answer arrives as the next message.\n\n\
         A normal answer does not finish the task. If you stop without calling {complete} or {ask}, you will be told to go on. When the context grows long it is summarised for you; the task and what you have done stay.",
        own = own_tools(false),
        complete = COMPLETE_NAME,
        ask = ASK_NAME,
    )
}

// What a subchat that checks the work is told.
pub fn review_prompt(brief: &str) -> String {
    format!(
        "SECOND OPINION — you check finished work\n\n\
         You are a second conversation with the same tools, opened to check the work of another. You have not seen how it was made, and that is the point: judge only what is there. The user is not here and cannot answer you.\n\n\
         {brief}\n\n\
         How to check:\n\
         1. Take the user's words one by one and see for yourself whether each wish is met: open the files, run the program and its tests, look at pages and pictures, work out numbers and facts again.\n\
         2. Then look for what nobody asked about but would hurt: errors, cases that break it, lost data, changes that do not belong to the request.\n\
         3. Try to prove each suspicion wrong before you report it. Report only what you saw happen or can show in the file. Leave out matters of taste.\n\n\
         Change nothing: no file is edited, and what a command writes must be thrown away afterwards. Never make a file that is missing and never mend one that is wrong: that it is missing or wrong is what you report. Files you need for trying something out go into $TMPDIR.\n\n\
         Where the user asks for a second opinion or a check, that is you. Do not look for another.\n\n\
         End with {COMPLETE_NAME}. Its message is all that is read of your work. Begin it with one line, \"Holds up\" or \"Has problems\". Then list the problems, the worst first, each with where it is (file and line), what happens and how you saw it. Close with one line on what you tried that works, and one on what you could not check. A normal answer does not finish the check. If you stop without calling {COMPLETE_NAME}, you will be told to go on. {own}",
        own = own_tools(true),
    )
}

// The message that sends a subchat back to work when its turn ended without a tool of its own. It
// is transient, as a goal's is: it is not written into the visible transcript.
pub fn continue_prompt(details: &str, review: bool) -> String {
    if review {
        return format!("[Continue: {details}. You stopped without finishing it. Check what is left now, then call {COMPLETE_NAME} with your report. A normal answer does not end it. If your report is written already, do not check again: send it. {own}]", own = own_tools(true));
    }
    format!(
        "[Continue the subchat task: {details}. You stopped without finishing it. Work on what is left now, then call {complete} with the whole result. Call {ask} only if you cannot go on without something the main chat alone knows. A normal answer does not end the subchat. If the result is written already, do not work on: send it. {own}]",
        own = own_tools(false),
        complete = COMPLETE_NAME,
        ask = ASK_NAME,
    )
}

// Whether a plain answer of a subchat is a report and not a word on the way: a checking chat begins
// its report with its verdict, and any other result worth handing over is of some length.
pub fn is_report(text: &str, review: bool) -> bool {
    let text = text.trim();
    text.chars().count() >= 200
        || review
            && text.lines().any(|line| {
                let line = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
                line.starts_with("holds up") || line.starts_with("has problems")
            })
}

// What a call of a tool of the main chat is answered with in a subchat.
pub fn not_yours(review: bool) -> String {
    format!("Nothing ran. Only the main chat has this tool. {}", own_tools(review))
}

// The message of the main chat's answer, as the subchat reads it.
pub fn answer_message(answer: &str) -> String {
    format!("[Answer from the main chat to your question]\n{answer}\n\nGo on with the task.")
}

// What the main chat is told when the subchat finishes.
pub fn finished_words(message: &str) -> String {
    format!("Subchat finished. Its result:\n\n{}", message.trim())
}

// What the main chat is told when the work was checked.
pub fn opinion_words(message: &str) -> String {
    format!(
        "Second opinion, from a chat that saw only the request and the result:\n\n{}\n\n(Look at each point yourself before you act on it. Correct what is right, and tell the user in a few words what was found and what you did about it, also when you disagree.)",
        message.trim()
    )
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
            "A call to one runs nothing.",
        ),
        (
            "IMPORTANT - NEW TOOLS ENABLED. The user has switched on:",
            "IMPORTANT - SUBCHAT TOOLS. These tools are yours in this subchat, although the list at the very start does not have them:",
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

// What `second_opinion` was given.
pub fn review_args(raw: &str) -> (String, String) {
    (word(raw, &["work", "result", "summary", "message", "text"]), word(raw, &["look_at", "focus", "check"]))
}

pub fn complete_arg(raw: &str) -> String {
    word(raw, &["message", "result", "summary", "answer", "text"])
}

// The one thing the call is about, as far as it has come: the first words of the task, the
// question, or the answer, for the header of the block while it is written.
pub fn partial_words(raw: &str) -> String {
    for key in ["task_details", "question", "answer", "message", "look_at", "work"] {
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
                "description": "Hand a subchat one self-contained task that needs much reading or searching but has a short answer, so that the reading stays out of this conversation. It sees nothing but the two parameters. You wait while it works; the result is its final message, or a question to answer with subchat_reply. Not for short tasks.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_details": { "type": "string", "description": "What to do, and exactly what to bring back." },
                        "task_context": { "type": "string", "description": "Everything you know that it needs: facts, constraints, file names, what was already tried." }
                    },
                    "required": ["task_details", "task_context"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": REPLY_NAME,
                "description": "Answer the question a subchat is waiting on. The result is its next question or its final result.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "answer": { "type": "string", "description": "The answer, complete and precise." }
                    },
                    "required": ["answer"]
                }
            }
        }),
    ]
}

// The tool that has the work checked.
pub fn review_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": REVIEW_NAME,
            "description": "Have your finished work checked by a fresh chat before you tell the user it is done. It is given the user's messages word for word, the list of changed files and the two parameters, sees nothing of this conversation, and changes nothing. You wait; the result is its report. Use it once when a larger piece of work is finished, and again only after large corrections. Not for small answers.",
            "parameters": {
                "type": "object",
                "properties": {
                    "work": { "type": "string", "description": "What the result is and how to try it: what was built, the commands that run and test it, where things are. If the result is a text or an answer, the whole of it. Only facts: not how you made it, what was hard, or how sure you are." },
                    "look_at": { "type": "string", "description": "Optional: what should be checked above all." }
                },
                "required": ["work"]
            }
        }
    })
}

// The tools of a subchat: a question for the main chat, and the end of the task.
pub fn sub_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": ASK_NAME,
                "description": "Ask the main chat one question, only when the task cannot be finished without the answer, you cannot find it out, and no reasonable assumption would do. You are paused until it answers; the answer is the next message.",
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
                "description": "End the task with its result. `message` is all the main chat sees of your work: complete, short, with the evidence it asked for.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "message": { "type": "string", "description": "The whole result." }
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
        for name in [CREATE_NAME, REPLY_NAME, REVIEW_NAME, ASK_NAME, COMPLETE_NAME] {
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
        assert!(continue_prompt("T", false).contains("subchat_complete"));
        assert!(!continue_prompt("T", true).contains(ASK_NAME) && !review_prompt("B").contains(ASK_NAME));
        let main = main_prompt();
        assert!(main.contains(CREATE_NAME) && main.contains(REPLY_NAME) && main.contains("task_context"));
        assert!(asked_words("Which?").contains(REPLY_NAME));
        assert!(finished_words("  X ").ends_with("\n\nX"));
        assert!(answer_message("A").contains("Answer from the main chat"));
        // Wherever a subchat is told to finish, it is told that the tool is there although the list is without it.
        for words in [sub, review_prompt("B"), continue_prompt("T", false), continue_prompt("T", true), not_yours(false), not_yours(true)] {
            assert!(words.contains("and work. The list of tools at the very start is that of the main chat"), "{words}");
        }
        assert!(!not_yours(true).contains(ASK_NAME));
    }

    #[test]
    fn a_report_is_told_from_a_word_on_the_way() {
        assert!(!is_report("Let me look at the file now.", false) && !is_report("It looks fine to me.", true));
        assert!(is_report("I tried it.\n\n**Has problems**\n1. a.rs:3", true) && !is_report("Has problems", false));
        assert!(is_report(&"word ".repeat(50), false));
    }
}

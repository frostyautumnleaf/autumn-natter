//! A second opinion: a fresh chat checks the finished work. It is a subchat (`crate::subchat`) that is
//! given what the user asked for, word for word, what came of it and which files changed, and nothing
//! of how it was made. It may look at everything and try everything, and changes nothing.

use super::*;

// How much of the messages of the user the reviewer is given. The first ones say what the work is and
// the last ones what became of it, so what is cut is cut from the middle.
const MOST_ASKED: usize = 16_000;
const MOST_FILES: usize = 80;

/// The message that `/review` sends for the user.
const ASKED: &str = "Get a second opinion on the finished work, then correct what it rightly finds.";

impl State {
    /// What the reviewer is told, from the chat itself and from the words of the call.
    pub(super) fn review_brief(&self, chat: &str, work: &str, look_at: &str) -> String {
        let Some(held) = self.chat_of(chat) else { return String::new() };
        let asked: Vec<String> = held
            .messages
            .iter()
            .filter(|one| one.role == "You" && !one.body.trim().is_empty() && one.body.trim() != ASKED)
            .map(|one| one.body.trim().to_string())
            .collect();
        let mut files: Vec<(String, &'static str)> = Vec::new();
        for file in held.messages.iter().filter_map(|one| one.changes.as_ref()).flat_map(|set| &set.files).filter(|one| !one.back) {
            let state = match file.what {
                crate::changes::What::Edited => "changed",
                crate::changes::What::New => "new",
                crate::changes::What::Deleted => "deleted",
            };
            match files.iter_mut().find(|(path, _)| *path == file.path) {
                // A file that was made and then changed is still a new one.
                Some((_, held)) => *held = if state == "changed" { *held } else { state },
                None => files.push((file.path.clone(), state)),
            }
        }
        let mut brief = String::from("WHAT THE USER ASKED FOR, word for word, oldest first:\n");
        brief.push_str(&middle_cut(&asked));
        brief.push_str("\n\nWHAT CAME OF IT, as the one who did the work puts it. Take it as a claim, not as a fact:\n");
        brief.push_str(work.trim());
        if files.is_empty() {
            brief.push_str("\n\nNO FILE WAS CHANGED by this work, as far as the program saw. If a file was asked for or is claimed, look whether it is there at all.");
        } else {
            brief.push_str("\n\nFILES THAT WERE CHANGED:\n");
            let lines: Vec<String> = files.iter().take(MOST_FILES).map(|(path, state)| format!("- {path} ({state})")).collect();
            brief.push_str(&lines.join("\n"));
            if files.len() > MOST_FILES {
                brief.push_str(&format!("\n- and {} more", files.len() - MOST_FILES));
            }
        }
        if !look_at.trim().is_empty() {
            brief.push_str(&format!("\n\nTO BE CHECKED ABOVE ALL:\n{}", look_at.trim()));
        }
        brief
    }

    /// Whether a chat is one that checks the work of another.
    pub(super) fn is_review(&self, chat: &str) -> bool {
        self.chat_of(chat).and_then(|one| one.meta.subchat.as_ref()).is_some_and(|link| link.review)
    }
}

/// A checking chat may change nothing, and a small model does it all the same: it mends what it was to
/// report. So what a call of it did to the files is undone behind the call, by the notes the program
/// takes of every change, and it is told so while it can still turn to its report.
pub(super) fn undo_at_once(state: &Arc<Mutex<State>>, chat: &str, call: &str, set: crate::changes::Set) {
    if set.files.is_empty() {
        return;
    }
    let done = crate::undo::take(chat, &set.id, None, false, false).unwrap_or_default().done;
    let mut told = Vec::new();
    let Ok(mut guard) = state.lock() else { return };
    let Some(one) = guard.chat_of_mut(chat) else { return };
    for file in &set.files {
        let what = match file.what {
            crate::changes::What::Edited => "it changed it",
            crate::changes::What::New => "it made it",
            crate::changes::What::Deleted => "it deleted it",
        };
        let words = format!("`{}` ({what})", file.path);
        let undone = done.contains(&file.path);
        told.push(words.clone());
        if let Some(link) = one.meta.subchat.as_mut().filter(|link| !link.meddled.iter().any(|(held, was)| *held == words && *was == undone)) {
            link.meddled.push((words, undone));
        }
    }
    if let Some(message) = one.messages.iter_mut().rev().find(|m| m.role == "Tool" && m.call_id == call) {
        message.tool.push_str(&format!(
            "\n\nNOTE OF THE PROGRAM: this call changed files of the user: {}. You check and change nothing, so it was undone at once. If a file is missing or wrong, that is your finding: do not mend it, end with {} and say so. What you need for trying things out goes into $TMPDIR.",
            told.join(", "),
            crate::subchat::COMPLETE_NAME
        ));
    }
    guard.persist_in(chat);
    guard.touch();
}

/// What the main chat reads of it. What the other chat had to make or mend is the most telling part
/// of a check.
pub(super) fn meddled(state: &Arc<Mutex<State>>, sub: &str) -> String {
    let all = state.lock().ok().and_then(|guard| guard.chat_of(sub).and_then(|one| one.meta.subchat.as_ref()).map(|link| link.meddled.clone())).unwrap_or_default();
    let list = |undone: bool| all.iter().filter(|one| one.1 == undone).map(|one| one.0.as_str()).collect::<Vec<_>>().join(", ");
    let (done, left) = (list(true), list(false));
    let mut words = String::new();
    if !done.is_empty() {
        words.push_str(&format!(
            "\n\nNOTE OF THE PROGRAM: the checking chat may change nothing, but it did, and that was undone: {done}. The files are as your work left them, so what the report says about these files may be about its own version. A file it made was missing from your work, and one it changed may be wrong: look at each and do it yourself."
        ));
    }
    if !left.is_empty() {
        words.push_str(&format!("\n\nNOTE OF THE PROGRAM: the checking chat also changed what could not be undone: {left}. Look at it before you go on."));
    }
    words
}

// How often a checking chat may do what it did before, until it is told, and until it is ended.
const REPEATS_TOLD: usize = 3;
const REPEATS_MOST: usize = 9;

/// A checking chat changes nothing, so the same step twice shows the same thing twice. A small model
/// does not notice and would look at one file for ever. True: it was told, went on, and is ended.
pub(super) fn goes_round(state: &Arc<Mutex<State>>, chat: &str) -> bool {
    let Ok(mut guard) = state.lock() else { return false };
    if !guard.is_review(chat) {
        return false;
    }
    let Some(one) = guard.chat_of_mut(chat) else { return false };
    let mut seen = std::collections::HashSet::new();
    let (mut repeats, mut last) = (0, false);
    for step in one.messages.iter().filter(|m| m.role == "Tool") {
        last = !seen.insert((step.tool_name.as_str(), step.body.trim()));
        repeats += usize::from(last);
    }
    if !last || repeats < REPEATS_TOLD {
        return false;
    }
    if repeats < REPEATS_MOST {
        if let Some(step) = one.messages.iter_mut().rev().find(|m| m.role == "Tool") {
            step.tool.push_str(&format!(
                "\n\nNOTE OF THE PROGRAM: you did exactly this before, and nothing changed since. Do not look again: call {} now and report what you know, also when it is only that everything works.",
                crate::subchat::COMPLETE_NAME
            ));
        }
        return false;
    }
    let words = one.messages.iter().rev().find(|m| m.role == "Assistant" && !m.body.trim().is_empty()).map(|m| m.body.trim().to_string());
    if let Some(link) = one.meta.subchat.as_mut() {
        link.phase = crate::subchat::Phase::Done;
        link.result = format!(
            "No report: the checking chat did the same steps again and again and was ended. Check the work yourself.{}",
            words.map(|words| format!(" The last thing it wrote: {words}")).unwrap_or_default()
        );
    }
    true
}

// The messages with a number each. When they are too long, the middle ones go first.
fn middle_cut(asked: &[String]) -> String {
    let mut kept: Vec<Option<String>> =
        asked.iter().enumerate().map(|(at, words)| Some(format!("{}. {words}", at + 1))).collect();
    let size = |all: &[Option<String>]| all.iter().flatten().map(String::len).sum::<usize>();
    while size(&kept) > MOST_ASKED && kept.iter().flatten().count() > 2 {
        let left: Vec<usize> = kept.iter().enumerate().filter(|(_, one)| one.is_some()).map(|(at, _)| at).collect();
        kept[left[left.len() / 2]] = None;
    }
    let gone = kept.iter().filter(|one| one.is_none()).count();
    let mut lines: Vec<String> = kept
        .into_iter()
        .flatten()
        .map(|one| {
            let count = one.chars().count();
            if count <= MOST_ASKED { return one }
            let head: String = one.chars().take(MOST_ASKED * 2 / 3).collect();
            let tail: String = one.chars().skip(count - MOST_ASKED / 3).collect();
            format!("{head}\n[...]\n{tail}")
        })
        .collect();
    if gone > 0 {
        lines.push(format!("({gone} messages between these are left out.)"));
    }
    lines.join("\n\n")
}

impl Engine {
    /// The user asks for a second opinion on the work of the open chat.
    pub fn second_opinion(&self) -> bool {
        let on = self.state.lock().is_ok_and(|state| {
            state.chat().is_some_and(|chat| chat.meta.tools.review && !chat.meta.tools.later.contains("review"))
        });
        if !on {
            self.set_tool_state("review", "on");
        }
        self.prompt(String::from(ASKED), Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subchat;

    #[test]
    fn long_requests_lose_their_middle() {
        assert_eq!(middle_cut(&["one".into(), "two".into()]), "1. one\n\n2. two");
        let many: Vec<String> = (0..9).map(|n| format!("{n} {}", "word ".repeat(1000))).collect();
        let made = middle_cut(&many);
        assert!(made.starts_with("1. 0 ") && made.contains("9. 8 ") && !made.contains("5. 4 "), "{}", &made[..80]);
        assert!(made.ends_with("messages between these are left out.)") && made.len() < MOST_ASKED + 100);
        let one = middle_cut(&["x".repeat(50_000)]);
        assert!(one.len() < MOST_ASKED + 20 && one.contains("[...]"));
    }

    #[test]
    fn a_reviewer_reads_and_tries_and_changes_nothing() {
        for name in ["edit_file", "create_file", "browser_edit_file", "ask_user", "media_render", "mockup_edit", "create_task", "pc_click", subchat::ASK_NAME] {
            assert!(!subchat::review_may(name), "{name}");
        }
        for name in [tools::TOOL_NAME, crate::python::NAME, search::NAME, viewimage::NAME, viewpage::NAME, "browser_navigate", mockup::LOOK_NAME, subchat::COMPLETE_NAME] {
            assert!(subchat::review_may(name), "{name}");
        }
    }
}

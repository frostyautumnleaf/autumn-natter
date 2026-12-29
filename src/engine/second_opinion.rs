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
        if !files.is_empty() {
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
        for name in ["edit_file", "create_file", "browser_edit_file", "ask_user", "media_render", "mockup_edit", "create_task", "computer_use", subchat::ASK_NAME] {
            assert!(!subchat::review_may(name), "{name}");
        }
        for name in [tools::TOOL_NAME, crate::python::NAME, search::NAME, viewimage::NAME, viewpage::NAME, "browser_navigate", mockup::LOOK_NAME, subchat::COMPLETE_NAME] {
            assert!(subchat::review_may(name), "{name}");
        }
    }
}

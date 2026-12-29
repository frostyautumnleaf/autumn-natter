//! What the user does to the work of the model besides writing to it: taking a change back, moving a
//! card of the board, accepting a file of the safe copy. The model is told in front of the next
//! message of the user, once, and in as few words as it takes.
//!
//! A piece of news has a key. A second one with the same key takes the place of the first, and one
//! that undoes the first takes it away, so what was done and undone between two messages is not
//! told at all.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    pub key: String,
    pub words: String,
}

const BACK: &str = "back:";
const AGAIN: &str = "again:";

/// Put a piece of news in the place of an earlier one with its key. Empty words take it away.
pub fn put(news: &mut Vec<News>, key: &str, words: &str) {
    news.retain(|one| one.key != key);
    if !words.is_empty() {
        news.push(News { key: key.to_string(), words: words.to_string() });
    }
}

/// The user took back the change of a file, or brought it again.
pub fn changed_back(news: &mut Vec<News>, set: &str, path: &str, again: bool) {
    let (key, other) = if again { (AGAIN, BACK) } else { (BACK, AGAIN) };
    let before = news.len();
    news.retain(|one| one.key != format!("{other}{set}:{path}"));
    if news.len() == before {
        put(news, &format!("{key}{set}:{path}"), path);
    }
}

/// All of it as the model is told, and nothing left to tell.
pub fn take(news: &mut Vec<News>) -> String {
    let all = std::mem::take(news);
    let named = |mark: &str| -> Vec<String> {
        all.iter().filter(|one| one.key.starts_with(mark)).map(|one| format!("`{}`", one.words)).collect()
    };
    let mut parts = Vec::new();
    let back = named(BACK);
    if !back.is_empty() {
        parts.push(format!(
            "The user took back your changes to {}. On the disk everything there is again as it was before you changed it. Read a file again before you change it, and do not make the same change again unless the user asks for it.",
            back.join(", ")
        ));
    }
    let again = named(AGAIN);
    if !again.is_empty() {
        parts.push(format!("The user brought your changes to {} back again after having taken them back.", again.join(", ")));
    }
    parts.extend(all.iter().filter(|one| !one.key.starts_with(BACK) && !one.key.starts_with(AGAIN)).map(|one| one.words.clone()));
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_undone_is_not_told() {
        let mut news = Vec::new();
        changed_back(&mut news, "s", "a.rs", false);
        changed_back(&mut news, "s", "b.rs", false);
        changed_back(&mut news, "s", "a.rs", true);
        put(&mut news, "board", "one");
        put(&mut news, "board", "two");
        let said = take(&mut news);
        assert!(said.contains("`b.rs`") && !said.contains("a.rs") && said.ends_with("two") && !said.contains("one\n"), "{said}");
        assert!(news.is_empty() && take(&mut news).is_empty());
        changed_back(&mut news, "s", "a.rs", true);
        assert!(take(&mut news).contains("`a.rs` back again"));
    }
}

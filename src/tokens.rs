//! How many tokens a conversation is to the model: asked of the running server, which writes it out with the model's own
//! chat template, reads it with the model's own tokenizer and counts its pictures. Nothing here is worked out from the
//! length of a text; where no model is loaded at all, nothing is returned.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::llama;

struct Held {
    base: String,
    model: String,
    // The template settings of the request last made, which decide what of the conversation is written out.
    kwargs: Value,
    counts: HashMap<u64, u64>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);
// Counts kept, so the same text is not asked about twice.
const MOST_KEPT: usize = 20_000;

/// The server that counts from now on. The tests of the engine run many stand-in servers beside one another, so none of
/// them is taken there.
pub fn use_server(base_url: &str, model: &str) {
    if cfg!(test) || base_url.is_empty() {
        return;
    }
    let Ok(mut held) = HELD.lock() else { return };
    if held.as_ref().is_none_or(|one| one.base != base_url || one.model != model) {
        *held = Some(Held {
            base: base_url.to_string(),
            model: model.to_string(),
            kwargs: Value::Null,
            counts: HashMap::new(),
        });
    }
}

pub fn note_request(body: &Value) {
    if let Ok(mut held) = HELD.lock() {
        if let Some(one) = held.as_mut() {
            one.kwargs = body["chat_template_kwargs"].clone();
        }
    }
}

#[cfg(test)]
thread_local! {
    /// A counter a test puts in the place of the server: the tokens of the messages by a rule of its own.
    pub static TEST_COUNTER: std::cell::Cell<Option<fn(&Value) -> u64>> = const { std::cell::Cell::new(None) };
}

/// The tokens of these messages, or nothing when no server can say.
pub fn of_messages(history: &Value) -> Option<u64> {
    #[cfg(test)]
    if let Some(counter) = TEST_COUNTER.with(|held| held.get()) {
        return Some(counter(history));
    }
    let (base, kwargs, key) = {
        let held = HELD.lock().ok()?;
        let one = held.as_ref()?;
        let mut hasher = DefaultHasher::new();
        one.kwargs.to_string().hash(&mut hasher);
        history.to_string().hash(&mut hasher);
        let key = hasher.finish();
        if let Some(count) = one.counts.get(&key) {
            return Some(*count);
        }
        (one.base.clone(), one.kwargs.clone(), key)
    };
    let count = count(&base, &kwargs, history.as_array()?)?;
    if let Ok(mut held) = HELD.lock() {
        if let Some(one) = held.as_mut().filter(|one| one.base == base) {
            if one.counts.len() >= MOST_KEPT {
                one.counts.clear();
            }
            one.counts.insert(key, count);
        }
    }
    Some(count)
}

fn count(base: &str, kwargs: &Value, items: &[Value]) -> Option<u64> {
    if items.is_empty() {
        return Some(0);
    }
    // A count, and whether the server read the pictures into it.
    let ask = |messages: Vec<Value>| {
        let mut body = json!({ "messages": messages });
        if !kwargs.is_null() {
            body["chat_template_kwargs"] = kwargs.clone();
        }
        llama::prompt_count(base, &body)
    };
    // A server that leaves pictures out of its count gets the usual allowance: it has no other way to say.
    let sized = |(tokens, pictured): (u64, bool), items: &[Value]| {
        if pictured { tokens } else { tokens + pictures(items) * UNCOUNTED_PICTURE }
    };
    // A single message is asked about as a part, for its own size.
    if items.len() > 1 && items.iter().any(|item| item["role"] == "user") {
        if let Some(made) = ask(items.to_vec()) {
            return Some(sized(made, items));
        }
    }
    // A part is counted behind a turn of the user, which is taken off the count again. So what the template adds around
    // a whole conversation is not counted into every part, and a part it cannot write alone is written all the same.
    let turn = json!({ "role": "user", "content": "." });
    let head = items.iter().take_while(|item| item["role"] == "system").count();
    let mut behind = items.to_vec();
    behind.insert(head, turn.clone());
    // Where the part has a system message, the turn taken off has one too: without it the template writes its own.
    let mut alone = vec![turn];
    if head > 0 {
        alone.insert(0, json!({ "role": "system", "content": "." }));
    }
    if let (Some(all), Some(alone)) = (ask(behind), ask(alone)) {
        return Some(sized(all, items).saturating_sub(alone.0));
    }
    // A part the template refuses altogether: its texts one by one.
    let texts = texts(items);
    let words: u64 = llama::token_counts(base, &texts)?.iter().sum();
    Some(words + pictures(items) * UNCOUNTED_PICTURE)
}

const UNCOUNTED_PICTURE: u64 = 1000;

fn pictures(items: &[Value]) -> u64 {
    items
        .iter()
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .filter(|part| part["type"] == "image_url")
        .count() as u64
}

fn texts(items: &[Value]) -> Vec<String> {
    let mut texts = Vec::new();
    for item in items {
        match &item["content"] {
            Value::String(text) => texts.push(text.clone()),
            Value::Array(parts) => texts.extend(parts.iter().filter_map(|part| part["text"].as_str()).map(String::from)),
            _ => {}
        }
        texts.extend(item["reasoning_content"].as_str().map(String::from));
        for call in item["tool_calls"].as_array().into_iter().flatten() {
            for key in ["name", "arguments"] {
                texts.extend(call["function"][key].as_str().map(String::from));
            }
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_the_template_cannot_write_is_counted_behind_a_turn_of_the_user() {
        // A server whose template needs a turn of the user, and that counts a token per letter and five per message.
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut text = String::new();
                let _ = request.as_reader().read_to_string(&mut text);
                let body: Value = serde_json::from_str(&text).unwrap_or_default();
                let items = body["messages"].as_array().cloned().unwrap_or_default();
                let answer = if items.iter().any(|item| item["role"] == "user") {
                    let letters: usize = items.iter().map(|item| item["content"].as_str().unwrap_or("").len() + 5).sum();
                    json!({ "input_tokens": letters, "pictures_counted": true })
                } else {
                    json!({ "error": "No user query found" })
                };
                let _ = request.respond(tiny_http::Response::from_string(answer.to_string()));
            }
        });
        let whole = [json!({ "role": "user", "content": "abc" })];
        assert_eq!(count(&base, &Value::Null, &whole), Some(8));
        let part = [json!({ "role": "tool", "content": "abcdefg" })];
        assert_eq!(count(&base, &Value::Null, &part), Some(12));
    }
}

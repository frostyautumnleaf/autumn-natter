// A call that is cut short, and the call the model writes after the space was made.
//
// The server answers the first ask with a call whose text never stops coming, and the ask that
// ends on the handoff block of a summarisation with a smaller call that does come to an end. That
// is what a model does with the space a handoff summary just made, and all of what the user is
// owed is that the answer goes on after it: the small call is let come, it runs, and an answer of
// the step is after it.
//
// The check also reads the two asks this turned on. The request for the summary carries the report
// of the call that was stopped, for the block of that call is where the writing stopped and the
// summary is written of the conversation as it remains. The request that follows the marker
// carries the report no more: the marker cuts it off with the rest of the text the summary means.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::config::ModelSettings;
use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ANSWERS: &str = r#"
def kind(body):
    if asks_for_summary(body):
        return 'summary'
    if body['messages'][-1]['role'] == 'tool':
        return 'answer'
    return 'twice' if after_summary(body) else 'call'

def answer(talk, body, kind):
    if kind == 'summary':
        talk.words('The notes were asked for, and the call that writes them was cancelled.')
        return talk.end(sent=2500)
    if kind == 'answer':
        talk.words('The first part of the notes is written.')
        return talk.end(sent=1900)
    if kind == 'twice':
        talk.call('{"path":"notes/big.md","content":"The first part."}', name='edit_file', id='call-2')
        return talk.end('tool_calls', sent=1800)
    talk.call('{"path":"notes/big.md","content":"', name='edit_file', sent=2400, written=10)
    for n in range(400):
        talk.call(f'Line {n} of the notes says something about the work. ', sent=2400, written=20 + 20 * n)
        time.sleep(0.02)
    talk.call('"}')
    talk.end('tool_calls', sent=2400, written=8000)
"#;

// Wait until a look gives an answer, or until five minutes have passed.
fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(300);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited too long for {}", what);
        sleep(Duration::from_millis(200));
    }
}

#[test]
fn a_call_cut_short_is_followed_by_an_answer_and_not_by_a_turn_with_none() {
    let room = Room::new(4096, ANSWERS);
    let cfg = room.config_with(ModelSettings { max_tokens: 200, ..Default::default() });
    assert_eq!(cfg.chat_compaction, "handoff");
    assert_eq!(cfg.chat_compact_by, "percent");
    assert_eq!(cfg.chat_compact_percent, 85);

    let engine = Engine::start(cfg);
    engine.new_chat();
    engine.set_code(true);
    engine.set_tool_switch("files", true);
    engine.prompt(
        "Write the file notes/big.md with the edit_file tool.".to_string(),
        Vec::new(),
    );

    // The answer ends. Before the fix it ended under the block of the second call with nothing
    // of an answer in it.
    // The chat is at rest for a moment between two steps, so the answer itself is waited for.
    let snap = wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        assert!(!s.generating || s.busy, "an answer is written and the program says that it is at rest");
        let answered = s.messages.iter().any(|m| m.role == "Assistant" && m.body.contains("The first part of the notes"));
        (!s.generating && !s.busy && answered).then_some(s)
    });
    println!("status: {}", snap.status);
    println!(
        "the chat: {:?}",
        snap.messages
            .iter()
            .map(|m| format!("{}: {}", m.role, m.body.chars().take(60).collect::<String>()))
            .collect::<Vec<String>>()
    );

    // The call that never ran is before the summarisation, where the writing stopped, and not
    // under the heading of it.
    let cut_at = snap
        .messages
        .iter()
        .position(|m| m.cancelled)
        .expect("a call stands cancelled");
    let summary_at = snap
        .messages
        .iter()
        .position(|m| m.role == "Summary" && !m.body.trim().is_empty())
        .expect("the space was freed by a handoff summary");
    assert!(
        cut_at < summary_at,
        "the block of the call is under the summarisation"
    );

    // All of the error: the model gave no answer, and the chat was under the block of the call
    // with a line saying so.
    let quiet = snap
        .messages
        .iter()
        .filter(|m| m.body.contains("the model gave no answer"))
        .count();
    assert_eq!(quiet, 0, "the turn with no answer of the model is in the chat");
    assert!(
        !snap.status.contains("not written") && !snap.status.contains("cannot"),
        "the engine stated: {}",
        snap.status
    );

    // The requests, as a server saw them. The request for the summary carries the report of the
    // call that never ran, and the request that follows the marker carries it no more.
    let asks = wait_for("the asks of the server", || {
        let text = room.text("asks.jsonl");
        (text.matches("\"kind\"").count() >= 3).then_some(text)
    });
    let lines: Vec<&str> = asks.lines().filter(|l| !l.trim().is_empty()).collect();
    println!("the asks: {}", lines.len());
    // The requests are read by what they were, for a summary the space did not like is asked
    // again with the short prompt of the settings, and the count of the requests is not an item
    // a check should lean on.
    let asked_for = |what: &str| {
        lines
            .iter()
            .find(|line| line.contains(&format!("\"kind\": \"{}\"", what)))
            .copied()
            .unwrap_or_default()
            .to_string()
    };
    let first = asked_for("call");
    let summary = asked_for("summary");
    let twice = asked_for("twice");
    assert!(!first.is_empty(), "no ask for an answer: {}", lines.len());
    assert!(!summary.is_empty(), "no ask for a summary");
    assert!(
        !twice.is_empty(),
        "the request that ends on the handoff block was never made"
    );
    assert!(
        summary.contains("A tool call was cancelled"),
        "the request for the summary carried no telling of the call"
    );
    assert!(
        !twice.contains("A tool call was cancelled"),
        "the report of the call went back to the model after the summarisation"
    );
    // The request after the space was freed ends on the handoff block, which shows in its own
    // text that the work is to be continued. No word of the program rides behind it.
    let third: serde_json::Value = serde_json::from_str(&twice).expect("an ask of the server");
    let items = third["messages"].as_array().expect("the conversation of the request");
    let last = items.last().expect("a conversation with a last message");
    assert_eq!(
        last["role"].as_str().expect("a role"),
        "user",
        "the request after the space was freed did not end on the handoff block"
    );
    assert!(
        last["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with("[The session was compacted"),
        "the request after the space was freed did not end on the handoff block: {}",
        last
    );
    // Nothing of the call that never ran goes back as a call: the text of it stop in the
    // middle, and a server set to read arguments out of them would error over them.
    assert!(
        !twice.contains("tool_calls"),
        "the report of the first call went back to the server as a call"
    );

    // The second call finished and was run, so its block is after the report of the first one.
    // This is all of what the user was owed: the chat did not stop under the block of a call
    // that never ran.
    let ran = snap
        .messages
        .iter()
        .skip(cut_at + 1)
        .filter(|m| m.role == "Tool" && !m.cancelled)
        .count();
    assert!(
        ran > 0,
        "nothing ran after the cancelled call, so the answer stopped there"
    );

    engine.shutdown();
}

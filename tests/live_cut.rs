// A tool call bigger than the space.
//
// The server streams a tool call whose text never stops coming, while the size of the context
// climbs on every piece of it. A model that is writing such a call never stops of itself, so the
// check is that the program stops the writing at the limit set for the summarisation, that the
// call which never ran is in the chat where the writing stopped, that the space is then made by a
// handoff summary written of the telling of that call, and that the text of a call that never ran
// goes back to the model no more.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::config::ModelSettings;
use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

// The call comes in pieces of twenty tokens behind a conversation of 2,400, so it runs past the
// limit at 3,481 of the 4,096 tokens of the space, and its own end is far behind that.
const ANSWERS: &str = r#"
def kind(body):
    if asks_for_summary(body):
        return 'summary'
    return 'answer' if after_summary(body) else 'call'

def answer(talk, body, kind):
    if kind == 'summary':
        talk.words('The notes were asked for, and the call that writes them was cancelled.')
        return talk.end(sent=2500)
    if kind == 'answer':
        talk.words('The file is written in smaller parts now.')
        return talk.end(sent=1800)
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

// The number in the text "hung up after 42 parts", which the server writes when the client is
// removed in the middle of a call.
fn pieces_before_hanging_up(log: &str) -> Option<usize> {
    let before = log.split("hung up after ").nth(1)?;
    let digits: String = before.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

#[test]
fn a_tool_call_bigger_than_the_room_is_cut_off_and_told_of() {
    let room = Room::new(4096, ANSWERS);
    let cfg = room.config_with(ModelSettings { max_tokens: 200, ..Default::default() });
    // The limit the settings are at by default: the handoff summary, at a share of the space.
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

    // The writing is stopped, the space is freed, and the model is asked again and answers.
    // Then the chat stays still, with the cancelled call in it. It is at rest for a moment between
    // two of these steps as well, so the answer itself is waited for.
    let snap = wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        assert!(!s.generating || s.busy, "an answer is written and the program says that it is at rest");
        let answered = s.messages.iter().any(|m| m.role == "Assistant" && m.body.contains("in smaller parts now"));
        (!s.generating && !s.busy && answered).then_some(s)
    });
    println!("status: {}", snap.status);
    assert!(
        !snap.status.contains("not written") && !snap.status.contains("cannot"),
        "the engine stated: {}",
        snap.status
    );

    // The call that never ran is in the chat, named for the file it was pointed at, with the
    // text of it had reached.
    let cut_at = snap
        .messages
        .iter()
        .position(|m| m.cancelled)
        .expect("a call stands cancelled");
    let cut = &snap.messages[cut_at];
    assert_eq!(cut.role, "Tool");
    assert_eq!(cut.tool_name, "edit_file");
    assert!(cut.failed, "a call that never ran is not a run that came off");
    assert!(
        cut.tool_args.starts_with("{\"path\":\"notes/big.md\""),
        "the text the model had written were lost: {}",
        cut.tool_args
    );
    assert!(cut.tool.chars().count() > 20, "the block reports nothing of it");
    println!("the cancelled call: {} [{}]", cut.body, cut.tool);

    // And it is before the summarisation, where the writing stopped: the request for the
    // summary is made of the conversation as it is now, so it carries the report of the call,
    // and the marker then cuts the report off.
    let summary_at = snap
        .messages
        .iter()
        .position(|m| m.role == "Summary" && !m.body.trim().is_empty())
        .expect("the space was freed by a handoff summary");
    assert!(
        cut_at < summary_at,
        "the block of the call is under the heading of the summarisation"
    );

    // What the three asks looked like from the side of a server.
    let asks = wait_for("the three asks of the server", || {
        let text = room.text("asks.jsonl");
        (text.matches("\"kind\"").count() >= 3).then_some(text)
    });
    let lines: Vec<&str> = asks.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(lines[0].contains("\"kind\": \"call\""), "the first ask: {}", lines[0]);
    assert!(lines[1].contains("\"kind\": \"summary\""), "the second ask: {}", lines[1]);
    assert!(lines[2].contains("\"kind\": \"answer\""), "the third ask: {}", lines[2]);
    // The request for the summary carries the report of the call that never ran: the model that
    // writes the summary reads what it was put to, and what it had written when the writing
    // stopped.
    assert!(
        lines[1].contains("A tool call was cancelled"),
        "the request for the summary carried no telling of the call"
    );
    // The request that came after the space was freed carries no telling of it, for the marker
    // cuts it off with the rest of the text the summary means. The conversation ends on the
    // handoff block, which shows in its own text that the work is to be continued.
    assert!(
        !lines[2].contains("A tool call was cancelled"),
        "the report of the call went back to the model after the summarisation"
    );
    assert!(
        !lines[2].contains("tool_calls"),
        "the text of the cut-off call went back as a call"
    );
    let third: serde_json::Value = serde_json::from_str(lines[2]).expect("an ask of the server");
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

    // The client was removed in the middle of the call, which is the whole point: no answer
    // that ran to the end of it could have been cut.
    let log = room.text("server.log");
    println!("server log:\n{}", log);
    let pieces = pieces_before_hanging_up(&log).expect("the server was hung up on");
    assert!(pieces >= 2, "the call was hung up on after {} parts", pieces);
    assert!(pieces < 400, "all of the call came: {} parts", pieces);

    engine.shutdown();
}

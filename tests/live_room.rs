// The space the conversation is in. Two ways the handoff summary is come to:
//
// * the model is writing, and the conversation comes to the limit under the answer. The writing
//    is stopped, the space is freed, and the answer goes on;
// * the model calls a tool, and the result of that tool puts the conversation past the limit.
//    The space is freed before the model is asked again, so the request does not go out over
//    the limit and return with nothing in it.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

// The server weighs the conversation it is sent, as a real one does.
const ANSWERS: &str = r#"
def kind(body):
    if asks_for_summary(body):
        return 'summary'
    if after_summary(body):
        return 'answer'
    if (root / 'tool').exists():
        return 'over' if body['messages'][-1]['role'] == 'tool' else 'call'
    return 'ramble'

def answer(talk, body, kind):
    sent = weight(body['messages'])
    if kind == 'summary':
        talk.words('The work was asked for and has begun, and it is to be finished now.')
    elif kind == 'answer':
        talk.words('Now it is finished.')
    elif kind == 'call':
        talk.call(json.dumps({'reason_summary': '|print| the file', 'command': 'seq -s " " 1 4000'}), name='run_terminal')
        return talk.end('tool_calls', sent=sent, written=40)
    elif kind == 'ramble':
        for n in range(2000):
            talk.words(f'And then the {n}th day of the war came, and it was much like the one before. ',
                       sent=sent, written=20 * (n + 1))
            time.sleep(0.005)
    talk.end(sent=sent)
"#;

fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(180);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited too long for {}", what);
        sleep(Duration::from_millis(100));
    }
}

fn stand_up(room: &Room) -> Engine {
    let cfg = room.config();
    // The limit the settings are at by default: the handoff summary, at a share of the space.
    assert_eq!(cfg.chat_compaction, "handoff");
    assert_eq!(cfg.chat_compact_by, "percent");
    assert_eq!(cfg.chat_compact_percent, 85);
    Engine::start(cfg)
}

// The answer is stopped while the model writes, the space is freed out of a handoff summary,
// and the answer goes on after it.
#[test]
fn the_summarisation_kicks_in_while_the_model_is_writing() {
    let room = Room::new(8192, ANSWERS);
    let engine = stand_up(&room);
    engine.new_chat();
    engine.prompt("Tell me the whole story of the war.".to_string(), Vec::new());

    let snap = wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        (!s.generating
            && !s.busy
            && s.messages
                .iter()
                .any(|m| m.role == "Summary" && m.body.trim().len() > 20)
            && s.messages.iter().any(|m| {
                m.role == "Assistant" && m.body.contains("finished")
            }))
            .then_some(s)
    });
    println!("status: {}", snap.status);
    println!(
        "the chat: {:?}",
        snap.messages
            .iter()
            .map(|m| format!("{}: {}", m.role, m.body.chars().take(40).collect::<String>()))
            .collect::<Vec<_>>()
    );
    assert!(
        !snap.status.contains("not written") && !snap.status.contains("gave out"),
        "the engine stated: {}",
        snap.status
    );
    let summary = snap
        .messages
        .iter()
        .find(|m| m.role == "Summary")
        .expect("a summarisation is in the chat");
    assert!(
        summary.body.trim().len() > 20,
        "the summarisation is empty: {:?}",
        summary.body
    );
    // The writing of the ramble was stopped, not let run to the end.
    let log = room.text("server.log");
    println!("server log:\n{}", log);
    assert!(
        log.contains("hung up after"),
        "the writing was never stopped:\n{}",
        log
    );
    // And the answer went on after the space was freed.
    let last = snap.messages.last().expect("the chat did not end empty");
    assert_eq!(last.role, "Assistant");
    assert!(last.body.contains("finished"), "the answer never came: {:?}", last.body);
    engine.shutdown();
}

// A tool whose result puts the conversation past the limit is followed by the space being made,
// and not by a request that returns with nothing in it.
#[test]
fn the_summarisation_kicks_in_after_a_tool_filled_the_room() {
    let room = Room::new(16_384, ANSWERS);
    std::fs::write(room.file("tool"), "").unwrap();
    let engine = stand_up(&room);
    engine.new_chat();
    engine.set_code(true);
    engine.set_sandbox(false);
    engine.set_tool_switch("commands", true);
    // A message long enough that the conversation is under the limit before the tool and past
    // it after: the result of the tool is the longest item in the conversation, and it is what
    // puts the conversation over the limit.
    let mut words = String::from("Here is the file I want changed. ");
    for n in 0..800 {
        words.push_str(&format!("Line {} of the file reports something about the work.\n", n));
    }
    engine.prompt(words.clone(), Vec::new());

    let snap = wait_for("the space to be made after the tool, and the answer to come", || {
        let s = engine.snapshot();
        (!s.generating
            && !s.busy
            && s.messages.iter().any(|m| m.role == "Tool")
            && s.messages.iter().any(|m| m.role == "Summary")
            && s.messages
                .iter()
                .any(|m| m.role == "Assistant" && m.body.contains("finished")))
            .then_some(s)
    });
    println!("status: {}", snap.status);
    println!(
        "the chat: {:?}",
        snap.messages
            .iter()
            .map(|m| format!("{}: {}", m.role, m.body.chars().take(40).collect::<String>()))
            .collect::<Vec<_>>()
    );
    let told: Vec<String> = snap
        .messages
        .iter()
        .filter(|m| m.role == "Note")
        .map(|m| m.body.clone())
        .collect();
    assert!(
        !told.iter().any(|m| m.contains("neither words nor a call")),
        "the request was sent over the limit: {:?}",
        told
    );
    assert!(
        !snap.status.contains("not written") && !snap.status.contains("gave out"),
        "the engine stated: {}",
        snap.status
    );
    let log = room.text("server.log");
    println!("server log:\n{}", log);
    // The space was freed before the request that needed it: the marker of the summarisation is
    // above the answer the model gave afterwards.
    let summary_at = snap
        .messages
        .iter()
        .position(|m| m.role == "Summary")
        .expect("a summarisation is in the chat");
    let answer_at = snap
        .messages
        .iter()
        .position(|m| m.role == "Assistant" && m.body.contains("finished"))
        .expect("the answer came");
    assert!(
        summary_at < answer_at,
        "the space was not made before the answer was requested"
    );
    assert_eq!(
        snap.messages.iter().filter(|m| m.role == "Summary").count(),
        1,
        "more than one space was created for one answer"
    );
    engine.shutdown();
}

// A summarisation that is started again.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

// The conversation weighs 700 tokens a message, so it comes to the share set for the summarisation
// after a few of them, and a summary cuts it short again.
const ANSWERS: &str = r#"
def kind(body):
    return 'summary' if asks_for_summary(body) else 'answer'

def answer(talk, body, kind):
    said = sum(one['role'] != 'system' for one in body['messages'])
    if kind == 'summary':
        # The server is having a bad day, and the summary comes back with nothing in it.
        if (root / 'summary-bad').exists():
            return talk.end(sent=400 + 700 * said)
        talk.words('Some numbered messages were sent, and each was answered.')
    else:
        talk.words('Right.')
    talk.end(sent=400 + 700 * said)
"#;

fn wait_for<T>(engine: &Engine, what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(found) = look() {
            return found;
        }
        if Instant::now() >= until {
            let s = engine.snapshot();
            let said: Vec<String> = s.messages.iter().map(|m| format!("{}: {}", m.role, m.body.chars().take(30).collect::<String>())).collect();
            panic!("waited too long for {what}: {:?}, generating {}, busy {}, marks {:?}, messages {said:?}", s.status, s.generating, s.busy, marks(engine));
        }
        sleep(Duration::from_millis(100));
    }
}

fn engine_for(room: &Room) -> Engine {
    let mut cfg = room.config();
    cfg.chat_compaction = "handoff".to_string();
    cfg.chat_compact_by = "percent".to_string();
    cfg.chat_compact_percent = 70;
    Engine::start(cfg)
}

fn marks(engine: &Engine) -> Vec<(usize, String)> {
    engine.snapshot().handoffs.iter().map(|h| (h.number, h.state.to_string())).collect()
}

#[test]
fn a_summarisation_started_again_keeps_its_place_and_the_chat_goes_on() {
    let room = Room::new(8192, ANSWERS);
    let bad = room.file("summary-bad");
    let engine = engine_for(&room);
    engine.new_chat();
    // The summary server is having a day, so the marker is left empty.
    std::fs::write(&bad, b"").expect("the mark of a bad summary");
    let sent = stand_in::talk_until_summary(&engine, 13);
    // Every message is answered by then, for a summary is not started again while an answer is written.
    // One that was sent in the moment the summary began is not lost: it stands at the head of the waiting list.
    wait_for(&engine, "the failed summary to be owed", || {
        let s = engine.snapshot();
        let of = |role: &str| s.messages.iter().filter(|m| m.role == role).count();
        let waits = s.queue.as_ref().map_or(0, |one| one.items.len());
        (!s.generating && !s.busy && of("You") + waits == sent && of("Assistant") + waits == sent && marks(&engine) == [(1, "owed".to_string())]).then_some(())
    });

    // Started again, this time with a server that answers.
    std::fs::remove_file(&bad).expect("the day is over");
    engine.restart_handoff();
    // The summary is written this time, under the number it had, and no second one is made.
    wait_for(&engine, "the summary again", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy && marks(&engine).iter().any(|one| one.1 == "done")).then_some(())
    });
    assert_eq!(marks(&engine), [(1, "done".to_string())]);

    // The chat takes a message again.
    engine.prompt("after the summary".to_string(), Vec::new());
    wait_for(&engine, "the message and its answer", || {
        let s = engine.snapshot();
        let at = s.messages.iter().position(|m| m.role == "You" && m.body == "after the summary")?;
        s.messages[at..].iter().any(|m| m.role == "Assistant" && m.body == "Right.").then_some(())
    });
    engine.shutdown();
}

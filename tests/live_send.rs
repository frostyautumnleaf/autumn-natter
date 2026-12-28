// Sending a message after a handoff summary.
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
        talk.words('Some numbered messages were sent, and each was answered.')
    else:
        talk.words('Right.')
    talk.end(sent=400 + 700 * said)
"#;

fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited too long for {}", what);
        sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_message_may_be_sent_after_a_summarisation() {
    let room = Room::new(8192, ANSWERS);
    let mut cfg = room.config();
    cfg.chat_compaction = "handoff".to_string();
    cfg.chat_compact_by = "percent".to_string();
    cfg.chat_compact_percent = 70;

    let engine = Engine::start(cfg);
    engine.new_chat();

    // Conversation until the space is past the share set for the summarisation, and its summary.
    stand_in::talk_until_summary(&engine, 11);
    wait_for("the summary", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy && s.handoffs.iter().any(|h| h.state == "done")).then_some(())
    });

    // Send again. The chat must take the message.
    engine.prompt("after the summary".to_string(), Vec::new());
    wait_for("the message and its answer", || {
        let s = engine.snapshot();
        let at = s.messages.iter().position(|m| m.role == "You" && m.body == "after the summary")?;
        s.messages[at..].iter().any(|m| m.role == "Assistant" && m.body == "Right.").then_some(())
    });
    engine.shutdown();
}

// The context meter when a request is stopped.
//
// The server tells of a conversation of 91,000 tokens on every piece of a slow answer, out of a
// request of a line or two, and tells the number of the whole context at the end only if nobody
// has hung up. That is the form of a long working chat, in which the measure of the text that
// remains reads at a hundredth of what the server counts of the same conversation.
//
// The check is the error in the meter that fell. Stop the answer in the middle and the request
// tells no number at its end. The meter is then kept by `meter_after` on the size of the text the
// server was sent, which the parts of the answer told, and it does not fall to the measure of the
// text -- which would read as a chat that had all of the space to spare -- and it does not keep
// the number of the writing that was stopped, for a stop takes text away.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

// The numbers the script is at, which the check is weighed against.
const SENT: u64 = 91_000;

const ANSWERS: &str = r#"
def kind(body):
    return 'answer'

def answer(talk, body, kind):
    for n in range(600):
        talk.words(f'And then came part {n} of the story. ', sent=91000, written=10 * (n + 1))
        time.sleep(0.05)
    talk.end(sent=91000, written=6000)
"#;

// Wait until a look gives an answer, or until five minutes have passed.
fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(300);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited too long for {}", what);
        sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_stopped_ask_leaves_the_meter_on_the_words_the_server_was_sent() {
    let room = Room::new(131_072, ANSWERS);
    let engine = Engine::start(room.config());
    engine.new_chat();
    engine.prompt("Tell me a long story.".to_string(), Vec::new());

    // The meter moves with the answer: the parts of it speak the size of the context, and the
    // writing of the model climbs above the text that was sent.
    let climbing = wait_for("the meter to move with the answer", || {
        let s = engine.snapshot();
        (s.generating && s.context_used > SENT + 200).then_some(s.context_used)
    });
    println!("the meter climbed to {} while the model wrote", climbing);

    // The pointer goes up. The way back to the server is closed before the last piece comes, so
    // the request speaks no number of the conversation at its end.
    engine.cancel();
    let after = wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy).then_some(s)
    });
    println!(
        "status: {} meter: {} words: {}",
        after.status,
        after.context_used,
        after
            .messages
            .iter()
            .map(|m| m.role.len() + m.body.len())
            .sum::<usize>()
    );
    assert!(
        after.status.contains("Stopped"),
        "the answer did not end on the stop: {}",
        after.status
    );

    // The meter is on the size of the text the server was sent, and not on the measure of the
    // text that remains: that measure would read as a chat with all of the space to spare,
    // which was the error.
    assert!(
        after.context_used > SENT / 2,
        "the meter fell to the measure of the text: {}",
        after.context_used
    );
    assert_eq!(
        after.context_used, SENT,
        "the meter neither fell nor kept the writing that was stopped"
    );
    // And the number of the stopped writing is not kept over the conversation: a stop takes the
    // text it had written away.
    assert!(
        after.context_used < climbing,
        "the meter kept the number of a writing that is removed: {} against {}",
        after.context_used,
        climbing
    );

    // The text the model had written is in the chat, as it always has: the measure of it
    // rides with the number of the text sent, and the next ask makes the server speak again and
    // takes the meter where it is.
    let words = after
        .messages
        .last()
        .map(|m| m.body.clone())
        .unwrap_or_default();
    println!("the stopped answer is at {} characters", words.chars().count());
    assert!(!words.is_empty(), "the stopped answer left nothing behind");

    engine.shutdown();
}

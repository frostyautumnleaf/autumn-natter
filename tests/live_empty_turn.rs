// A turn of the model with nothing in it.
//
// The server comes to its own end straight out of a thought. A turn with no text of its own goes
// back to the server as a saying of the model with nothing after it, and the server is then put to
// go on where the model left off: it leaves the turn empty again, and every send of the chat ends
// under "(the model gave no answer)". The check is that the program asks on with a word of its own
// behind such a turn, that the word never comes into the chat, that no request ever is sent on an
// empty turn alone, and -- with a model that has nothing to give at all -- that two turns of
// nothing end the answer and tell the user.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ANSWERS: &str = r#"
STUBBORN = (root / 'stubborn').exists()

def kind(body):
    last = body['messages'][-1]
    if 'You wrote nothing above' in words_of(last):
        return 'word'
    return 'empty' if last['role'] == 'assistant' and not words_of(last) else 'other'

def answer(talk, body, kind):
    if STUBBORN:
        return talk.end(written=1)
    if kind == 'word':
        talk.words('The two files are written and the tests pass.')
    else:
        talk.thought('There is nothing left to do here.')
    talk.end()
"#;

// Wait until a look gives an answer, or until two minutes have passed.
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

// Wait until the script has answered this many asks of the conversation, or until two minutes
// have passed. The state of the program is not checked here, for it is idle before the worker
// has begun and idle again after it, and a check that only waits for idle passes at once.
fn wait_asks(room: &Room, most: usize) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        let found = room.kinds();
        if found.len() >= most {
            return found;
        }
        assert!(
            Instant::now() < until,
            "waited too long for {} asks, saw {:?}",
            most,
            found
        );
        sleep(Duration::from_millis(100));
    }
}

// The rows of the chat, as `role body` lines, so a look shows what the user has.
fn rows(engine: &Engine) -> Vec<String> {
    engine
        .snapshot()
        .messages
        .iter()
        .map(|m| format!("{} {}", m.role, m.body))
        .collect()
}

// The program and the chat, with the tools proposed so that the model has something to fall back on.
fn start(room: &Room) -> Engine {
    let engine = Engine::start(room.config());
    engine.new_chat();
    engine.set_code(true);
    engine
}

// The model thought, wrote no line of its own, and stopped. The answer is asked on with the
// word of the program behind the empty turn, the model answers it, and the user is left with
// the text of an answer rather than with a line about an answer that never came.
#[test]
fn a_turn_of_nothing_is_asked_on_with_a_word_of_the_program() {
    let room = Room::new(4096, ANSWERS);
    let engine = start(&room);
    engine.prompt("the first message".to_string(), Vec::new());
    // The first ask, and the request that carries the word of the program.
    wait_asks(&room, 2);
    wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy).then_some(())
    });
    sleep(Duration::from_millis(300));
    let said = rows(&engine);
    let asked = room.kinds();
    println!("asks: {:?}", asked);
    for line in &said {
        println!("chat: {}", line);
    }
    println!("status: {}", engine.snapshot().status);
    // No request was sent on an empty turn alone, and the second ask carried the word.
    assert_eq!(
        asked,
        vec!["other".to_string(), "word".to_string()],
        "the request behind a turn of nothing did not carry the word of the program"
    );
    // The row of the turn of nothing is with nothing in it, as the template of the model writes
    // an empty turn.
    assert!(
        said.iter()
            .any(|line| line.starts_with("Assistant") && line.trim_end() == "Assistant"),
        "the row of the turn of nothing is not in the chat"
    );
    // The answer came, so nothing was written about an answer that never came.
    let joined = said.join("\n");
    assert!(
        joined.contains("The two files are written and the tests pass."),
        "the text of the answer never reached the chat"
    );
    assert!(
        !joined.contains("the model gave no answer"),
        "the user was informed there was no answer, although there was one"
    );
    // The word of the program rode on the request and never came into the chat.
    assert!(
        !joined.contains("You wrote nothing above"),
        "the word of the program came to the window"
    );
    engine.shutdown();
}

// The model has nothing to give: it answers with nothing even when the word of the program is
// behind its empty turn. Two turns of nothing end the answer, the user is informed in the chat
// as well as under the top bar, and no third ask is sent for the same format of nothing.
#[test]
fn two_turns_of_nothing_end_the_answer_and_tell_the_reader() {
    let room = Room::new(4096, ANSWERS);
    std::fs::write(room.file("stubborn"), "").unwrap();
    let engine = start(&room);
    engine.prompt("the first message".to_string(), Vec::new());
    // The first ask and the two that carry the word of the program: after the second of them
    // the answer ends, and no third ask is sent.
    wait_asks(&room, 3);
    wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy).then_some(())
    });
    sleep(Duration::from_millis(300));
    let said = rows(&engine);
    let asked = room.kinds();
    println!("asks: {:?}", asked);
    for line in &said {
        println!("chat: {}", line);
    }
    println!("status: {}", engine.snapshot().status);
    assert!(
        !asked.contains(&"empty".to_string()),
        "a request was sent on an empty turn alone"
    );
    assert_eq!(
        asked.iter().filter(|kind| kind.as_str() == "word").count(),
        2,
        "the model was out-asked with the word of the program"
    );
    let joined = said.join("\n");
    assert!(
        joined.contains("no answer twice"),
        "the user was not informed in the chat that the answer ended"
    );
    assert!(
        engine.snapshot().status.contains("no answer twice"),
        "the user was not informed under the top bar"
    );
    engine.shutdown();
}

// The space that gave out under a turn of nothing.
//
// The server answers the first ask with the numbers of a conversation past the limit of the space
// and with no word at all, which is what the server of a chat that is above its space answers
// with -- the space it counts holds the list of the tools and the markers of the template, which
// remain before the text of the conversation and which the program does not count of its own
// accord. The request therefore returns with neither text nor a call. What the check means:
//
// * the writing is not stopped over a step that wrote nothing of itself, for there is no word
//    in it to carry on, and stopping it is what left the chat under the text of a space that
//    gave out;
// * the space is freed out of a handoff summary, and the model is put back to work behind it of
//    its own accord: the conversation is sent again from the first message of the user with the
//    block of the summarisation after it, and none of the text the summary means;
// * the model then answers, and the user is left with the text of an answer and not with a line
//    about a space that gave out.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::{Engine, CONTINUE_PROMPT};
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ANSWERS: &str = r#"
def kind(body):
    if asks_for_summary(body):
        return 'summary'
    return 'handoff' if after_summary(body) else 'gone'

def answer(talk, body, kind):
    if kind == 'gone':
        return talk.end('length', sent=4096, written=0)
    talk.words('A page about the show was asked for.' if kind == 'summary' else 'Going on with the work.')
    talk.end(sent=500)
"#;

// The first text of the block that goes round a handoff summary, as they are now in the
// request. `engine::HANDOFF_FIRST` is the same text; they are written out here so that a change
// to them is a change to this file as well.
const HANDOFF: &str = "[The session was compacted";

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

// Wait until the script has answered this many asks of the conversation. The state of the
// program is not checked here, for it is idle before the worker has begun and idle again after
// it.
fn wait_asks(room: &Room, most: usize) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(180);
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

// The rows of the chat, as `role body` lines.
fn rows(engine: &Engine) -> Vec<String> {
    engine
        .snapshot()
        .messages
        .iter()
        .map(|m| format!("{} {}", m.role, m.body))
        .collect()
}

// The space gave out under a step that wrote neither text nor a call. The answer is not ended
// there: the space is freed out of a handoff summary, the conversation is sent again from the
// first message of the user with the summary after it, and the model goes on with the work.
#[test]
fn a_space_that_gave_out_under_nothing_is_followed_by_the_work_going_on() {
    let room = Room::new(4096, ANSWERS);
    let cfg = room.config();
    assert_eq!(cfg.chat_compaction, "handoff");
    assert_eq!(cfg.chat_compact_by, "percent");
    assert_eq!(cfg.chat_compact_percent, 85);
    let engine = Engine::start(cfg);
    engine.new_chat();
    engine.set_code(true);
    engine.prompt("Write me a page about the show".to_string(), Vec::new());
    // The request the space gave out under, the request for the summary, and the request that
    // puts the model back to work behind it.
    let asked = wait_asks(&room, 3);
    wait_for("the answer to come to an end", || {
        let s = engine.snapshot();
        (!s.generating && !s.busy).then_some(())
    });
    sleep(Duration::from_millis(400));
    let said = rows(&engine);
    let seen = room.rows("asks.jsonl");
    println!("asks: {:?}", asked);
    for line in &said {
        println!("chat: {}", line);
    }
    println!("status: {}", engine.snapshot().status);
    assert_eq!(
        asked,
        vec!["gone", "summary", "handoff"],
        "the work was not continued behind the summarisation"
    );
    // The request that put the model back to work carried the first message of the user and the
    // block of the summarisation, and nothing of the text the summary means.
    let going_on = seen
        .iter()
        .find(|one| one["kind"].as_str() == Some("handoff"))
        .expect("the ask behind the summarisation");
    let messages = going_on["messages"].as_array().expect("the conversation of the request");
    let word_of = |one: &serde_json::Value| {
        one["content"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| one["content"].to_string())
    };
    let roles: Vec<String> = messages
        .iter()
        .map(|one| one["role"].as_str().unwrap_or_default().to_string())
        .collect();
    println!("the ask behind the summarisation: {:?}", roles);
    // The conversation that is sent is the first message of the user, the block of the summarisation
    // and the word of the program that has the model go on: the space begun afresh from the first
    // prompt of the chat, with none of the text the summary means -- the turn of nothing among them.
    let of_the_talk = messages
        .iter()
        .filter(|one| one["role"].as_str() != Some("system"))
        .map(word_of)
        .collect::<Vec<String>>();
    let [first, block, word] = &of_the_talk[..] else {
        panic!("the ask behind the summarisation carried something else as well: {of_the_talk:?}");
    };
    assert!(first.contains("Write me a page about the show"), "{first}");
    assert!(block.starts_with(HANDOFF), "{block}");
    assert_eq!(word, CONTINUE_PROMPT);
    // The model answered, and the user reads an answer.
    let joined = said.join("\n");
    assert!(
        joined.contains("Going on with the work"),
        "the text of the model behind the summarisation never reached the chat"
    );
    assert!(
        !joined.contains("The space gave out"),
        "the user was informed the space gave out, although the work went on"
    );
    assert!(
        !engine.snapshot().status.contains("gave out"),
        "the top bar reports the space gave out: {}",
        engine.snapshot().status
    );
    // The chat was summarised, and the marker of it is where the user can see it: the space was
    // freed, and the line of the summarisations records it.
    assert!(
        engine
            .snapshot()
            .handoffs
            .iter()
            .any(|one| one.state == "done"),
        "the summarisation is not in the line of them"
    );
    engine.shutdown();
}

// The line that says what the model is doing.
//
// The line under the chat said what the model was last seen to do, and nothing of what it was
// doing now: once a tool had run, the line went on saying "The model is reading the tool result"
// through all of the thinking, the writing and the tool call of the next step - and it said it
// while the model was writing a file, which is the thing the user noticed. One answer of the
// stand-in holds a command, the report of it, a step of thinking, and an answer after it. The line
// is read over and over while that goes on, and the order of what it said is what is checked.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

// Each step takes a while, so that the line is seen in every one of them.
const ANSWERS: &str = r#"
def kind(body):
    return 'answer' if body['messages'][-1]['role'] == 'tool' else 'call'

def answer(talk, body, kind):
    time.sleep(0.4)
    if kind == 'call':
        talk.call(json.dumps({'reason_summary': '|look| at the folder', 'command': 'echo here; sleep 0.4'}), name='run_terminal')
        return talk.end('tool_calls')
    for n in range(8):
        talk.thought('The folder holds something. ')
        time.sleep(0.05)
    for n in range(8):
        talk.words('Here is what it holds. ')
        time.sleep(0.05)
    talk.end()
"#;

// The line of the status, read again and again, with the repeats of one saying left out. The
// answer goes on over threads of the program of its own, so nothing is waited for here that would
// let a phase come to an end unheard of.
fn read_the_line(engine: &Engine) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut worked = false;
    let until = Instant::now() + Duration::from_secs(180);
    loop {
        let snap = engine.snapshot();
        worked |= snap.generating || snap.busy;
        if seen.last().map(|one| one.as_str()) != Some(snap.status.as_str()) {
            println!("  the line: {}", snap.status);
            seen.push(snap.status);
        }
        if worked && !snap.generating && !snap.busy {
            break;
        }
        assert!(Instant::now() < until, "the answer never came to its end");
        sleep(Duration::from_millis(4));
    }
    seen
}

// The place of the first saying after `from` that holds one of `words`, and nothing before it.
fn after(seen: &[String], from: usize, words: &[&str]) -> Option<usize> {
    seen[from + 1..]
        .iter()
        .position(|one| words.iter().any(|word| one.contains(word)))
        .map(|at| at + from + 1)
}

#[test]
fn the_line_follows_the_model_from_a_tool_to_the_answer() {
    let room = Room::new(16_384, ANSWERS);
    let mut cfg = room.config();
    // The summarisation is left out of the way, so that nothing but the answer moves the line.
    cfg.chat_compaction = "off".to_string();

    let engine = Engine::start(cfg);
    engine.new_chat();
    // The tool of the terminal is on, so the command the model asks for is really run and its
    // report goes back - which is the step of the answer the line has to follow.
    engine.set_code(true);
    engine.set_tool_switch("commands", true);
    // Not every computer has the sandbox, and a command that is refused is over before it is seen.
    engine.set_sandbox(false);
    engine.prompt("Show me what the folder holds".to_string(), Vec::new());
    let seen = read_the_line(&engine);
    println!("the whole of the line: {:?}", seen);

    // The command, its report, a step of thinking, the answer, and the chat at rest: in that
    // order, which is what the line was written to say and did not.
    let ran = seen
        .iter()
        .position(|one| one.contains("Running a command"))
        .expect("the line never said a command was being run");
    // Only until the next request goes out, which can be too short for a slow computer to see.
    let read = after(&seen, ran, &["reading the tool result"]).unwrap_or(ran);
    let thought = after(&seen, read, &["The model is thinking"]).unwrap_or_else(|| {
        panic!(
            "the line went on saying what the step before was, instead of saying that the model \
             was thinking, after the tool result was sent: the command ran at {}, its report at {}",
            ran, read
        )
    });
    let wrote = after(&seen, thought, &["The model is writing the answer"])
        .expect("the line never said the model was writing the answer");
    assert_eq!(
        "Ready",
        seen.last().map(|one| one.as_str()).unwrap_or(""),
        "the line did not say the chat was at rest when the answer was over"
    );
    assert!(
        after(&seen, read, &["Running a command"]).is_none(),
        "the line went back to a command that had already run, between the tool result and the end"
    );
    println!(
        "the line held: command at {}, report at {}, thinking at {}, writing at {}, rest at the end",
        ran, read, thought, wrote
    );
    engine.shutdown();
}

// A badge moved does not load the model again.
//
// The stand-in writes one line to starts.jsonl for every start of it, and one line to asks.jsonl
// for every ask, with the `chat_template_kwargs` and the count of the tools it was sent.
//
// The check is all of the rule the program is on now. The thinking mode, the tools and the sandbox
// go out with the request, so a chat that moves all three between two answers is answered by the
// server that is already up: one start for the session, and two asks that say different items
// about the thinking. Before this, each of those moves took the running server with it and the
// model was loaded over again.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::Duration;

const ANSWERS: &str = r#"
def kind(body):
    return 'answer'

def answer(talk, body, kind):
    talk.words('Right.')
    talk.end()
"#;

// Wait until the answer is over and the worker has let go of the chat.
fn wait_for_answer(engine: &Engine) {
    let until = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        let s = engine.snapshot();
        if !s.generating && !s.busy {
            return;
        }
        assert!(std::time::Instant::now() < until, "the answer never finished");
        sleep(Duration::from_millis(100));
    }
}

// Wait until the script has taken one more ask than it had. The worker takes the work out of a
// queue, so a prompt is not on its way until the moment the worker has it, and the state
// reports nothing of the answer before that.
fn wait_for_ask(room: &Room, before: usize) {
    let until = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        if room.kinds().len() > before {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "the request never reached the script"
        );
        sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_badge_moved_loads_no_model_again() {
    let room = Room::new(4096, ANSWERS);
    // The mode of the thinking can be chosen only for a model whose template knows it.
    room.template("{%- if enable_thinking %}<think>{% endif %}");
    let mut cfg = room.config();
    cfg.chat_compaction = String::from("off");
    // A copy of the settings is kept beside the engine, so a switch of the Chatting section can
    // be written over later as the settings panel writes it: all of the settings, with one item
    // in them changed.
    let kept = cfg.clone();
    let engine = Engine::start(cfg);
    engine.new_chat();
    engine.set_thinking("off");
    engine.set_code(true);
    engine.set_sandbox(true);

    // The first answer: thinking off, the tools of the program on.
    engine.prompt("one".to_string(), Vec::new());
    wait_for_ask(&room, 0);
    wait_for_answer(&engine);
    let first = room.rows("asks.jsonl").pop().expect("the first ask reached the script");
    println!(
        "first ask: kwargs={} tools={}",
        first["kwargs"], first["tools"]
    );
    assert_eq!(first["kwargs"]["enable_thinking"], serde_json::json!(false));
    assert!(
        first["tools"].as_u64().unwrap_or(0) > 0,
        "the first ask carried no tool"
    );

    // Every badge that used to move the server is moved, and a second answer is requested.
    engine.set_thinking("on");
    engine.set_code(false);
    engine.set_search(true);
    engine.set_sandbox(false);
    // The Chatting switch of the journey a sent message makes is written over at the same
    // moment. It touches nothing of the server, for the movement is only on the screen, and the
    // page is informed of it with the next state.
    let mut moved = kept.clone();
    moved.chat_send_anim = false;
    engine.save_settings(moved);
    engine.prompt("two".to_string(), Vec::new());
    wait_for_ask(&room, 1);
    wait_for_answer(&engine);
    let second = room.rows("asks.jsonl").pop().expect("the second ask reached the script");
    println!(
        "second ask: kwargs={} tools={}",
        second["kwargs"], second["tools"]
    );
    assert_eq!(second["kwargs"]["enable_thinking"], serde_json::json!(true));

    // One server ran over the session, and it answered both asks.
    let began = room.rows("starts.jsonl");
    println!("servers that ran: {}", began.len());
    for one in &began {
        println!("  start on port {}", one["port"]);
    }
    assert_eq!(
        began.len(),
        1,
        "a badge moved, and the model was loaded again"
    );
    // The switch reached the page, and the model never noticed it.
    assert!(
        !engine.snapshot().chat_send_anim,
        "the writing of the switch never reached the page"
    );
    engine.shutdown();
}

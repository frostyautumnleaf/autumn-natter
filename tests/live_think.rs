// A tool call written between two thoughts.
#![cfg(unix)]

mod stand_in;

use autumn_natter_core::engine::Engine;
use stand_in::Room;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ANSWERS: &str = r#"
def kind(body):
    return 'answer' if body['messages'][-1]['role'] == 'tool' else 'call'

def think(talk):
    for n in range(8):
        talk.thought('There is more to look at. ')
        time.sleep(0.05)

def answer(talk, body, kind):
    think(talk)
    if kind == 'answer':
        talk.words('The folder was looked at.')
        return talk.end()
    talk.call(json.dumps({'reason_summary': '|look| at the folder', 'command': 'echo here'}), name='run_terminal')
    think(talk)
    talk.end('tool_calls')
"#;

#[test]
fn a_tool_written_between_thoughts_comes_to_an_end() {
    let room = Room::new(4096, ANSWERS);
    let mut cfg = room.config();
    cfg.chat_compaction = "off".to_string();

    let engine = Engine::start(cfg);
    engine.new_chat();
    engine.set_code(true);
    engine.set_tool_switch("commands", true);
    // Not every computer has the sandbox, and without it the command would be refused.
    engine.set_sandbox(false);
    engine.prompt("look at the folder".to_string(), Vec::new());
    sleep(Duration::from_millis(200));
    println!("status just after: {} / model={:?}", engine.snapshot().status, engine.snapshot().model_id);

    let until = Instant::now() + Duration::from_secs(60);
    let mut written = Vec::new();
    let last = loop {
        let s = engine.snapshot();
        let line = format!(
            "gen={} live={:?} live_len={} think={} msgs=[{}]",
            s.generating,
            s.live_tools.iter().map(|o| (o.command.clone(), o.done)).collect::<Vec<_>>(),
            s.live_text.len(), s.live_reasoning.len(),
            s.messages
                .iter()
                .map(|m| format!(
                    "{}:{}:{}",
                    m.role,
                    if m.failed { 'F' } else { '.' },
                    m.body.replace('\n', " ").chars().take(22).collect::<String>()
                ))
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("{}", line);
        written.extend(s.live_tools.iter().map(|one| one.done));
        if !s.generating {
            break s;
        }
        assert!(Instant::now() < until, "the answer never finished");
        sleep(Duration::from_millis(90));
    };
    // The block of a call stops saying it is being written as soon as the model moves on from it,
    // while the answer still goes on.
    assert!(written.contains(&true), "the call was never seen as written: {written:?}");
    assert!(last.messages.iter().any(|one| one.role == "Tool" && !one.cancelled), "the call never ran");
    assert_eq!(last.messages.last().map(|one| one.body.as_str()), Some("The folder was looked at."));
    engine.shutdown();
}

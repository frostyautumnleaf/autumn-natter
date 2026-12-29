// A tool switched off and on again in a chat, against a stand-in for llama-server that keeps
// what it was sent.
#![cfg(unix)]

use autumn_natter_core::config::{self, Config};
use autumn_natter_core::{
    engine::{Engine, END_MARKER},
    store,
};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

// Answers in words, except to a message that asks it to try the terminal. END_MARKER stands for
// the marker of the engine: an answer without it is taken as cut off and asked for again.
const SERVER: &str = r#"#!/usr/bin/env python3
import http.server
import json
from pathlib import Path
import os
import sys
import threading
import time

# The test may end before the engine has stopped its server, so the server ends with it.
parent = os.getppid()
def watch():
    while os.getppid() == parent:
        time.sleep(0.2)
    os._exit(0)
threading.Thread(target=watch, daemon=True).start()

root = Path(__file__).parent
port = int(sys.argv[sys.argv.index('--port') + 1])

class Handler(http.server.BaseHTTPRequestHandler):
    def send_json(self, result, status=200):
        data = json.dumps(result).encode()
        self.send_response(status)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.send_json({'status': 'ok'} if self.path == '/health' else {})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if self.path != '/v1/chat/completions':
            self.send_json({}, 404)
            return
        with (root / 'asks.jsonl').open('a') as log:
            log.write(json.dumps(body) + '\n')
        last = body['messages'][-1]
        if last['role'] == 'user' and last['content'] == 'try':
            delta = {'tool_calls': [{'index': 0, 'id': 'c1', 'type': 'function',
                     'function': {'name': 'run_terminal', 'arguments': json.dumps(
                         {'reason_summary': '|run| it', 'command': 'touch ran-anyway'})}}]}
            finish = 'tool_calls'
        else:
            delta, finish = {'content': 'Right.\nEND_MARKER'}, 'stop'
        chunks = [{'choices': [{'delta': delta, 'finish_reason': None}]},
                  {'choices': [{'delta': {}, 'finish_reason': finish}],
                   'usage': {'prompt_tokens': 10, 'completion_tokens': 1}}]
        data = ''.join('data: ' + json.dumps(c) + '\n\n' for c in chunks) + 'data: [DONE]\n\n'
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        self.wfile.write(data.encode())

__import__('socket').getfqdn = lambda *name: 'localhost'
http.server.HTTPServer(('127.0.0.1', port), Handler).serve_forever()
"#;

#[test]
fn a_switched_off_tool_is_told_and_not_run_and_the_head_stays() {
    let scratch = std::env::temp_dir().join(format!("autumn-tool-switch-{}", store::new_id()));
    fs::create_dir_all(&scratch).unwrap();
    config::set_data_dir(scratch.join("data"));
    let server = scratch.join("llama-server");
    fs::write(&server, SERVER.replace("END_MARKER", END_MARKER)).unwrap();
    fs::set_permissions(&server, fs::Permissions::from_mode(0o755)).unwrap();
    let model = scratch.join("fixture.gguf");
    fs::write(&model, b"GGUF").unwrap();
    let dir = scratch.display().to_string();
    let engine = Engine::start(Config {
        llama_dir: dir.clone(),
        models_dir: dir,
        model_id: model.display().to_string(),
        ..Config::default()
    });
    engine.new_chat();
    engine.set_code(true);
    engine.set_sandbox(false);
    // Both are off in a fresh install, and only a tool the chat was shown can be taken from it.
    engine.set_tool_switch("commands", true);
    engine.set_tool_switch("files", true);

    let say = |words: &str, answers: usize| {
        engine.prompt(words.into(), Vec::new());
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let snap = engine.snapshot();
            let said = snap.messages.iter().filter(|m| m.role == "You").count();
            let asked = fs::read_to_string(scratch.join("asks.jsonl")).unwrap_or_default();
            if said == answers && asked.lines().count() >= answers && !snap.generating && !snap.busy {
                break snap;
            }
            assert!(Instant::now() < until, "stalled: {}", snap.status);
            std::thread::sleep(Duration::from_millis(100));
        }
    };

    say("hello", 1);
    engine.set_tool_switch("commands", false);
    let off = say("try", 2);
    engine.set_tool_switch("commands", true);
    say("again", 3);
    // A tool the chat was never shown: given to the server, and left out of the prompt.
    engine.set_tool_switch("files", false);
    say("fewer", 4);
    engine.set_search(true);
    say("more", 5);

    let asks: Vec<Value> = fs::read_to_string(scratch.join("asks.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(asks.len(), 5, "a call of a switched off tool is not answered or asked over");
    assert!(off.messages.iter().all(|m| m.role != "Tool"));
    assert!(off.messages.iter().any(|m| m.role == "Note" && m.body.contains("switched off")));
    for ask in &asks[1..4] {
        assert_eq!(ask["tools"], asks[0]["tools"], "the list stays");
        let first = asks[0]["messages"].as_array().unwrap();
        assert_eq!(ask["messages"].as_array().unwrap()[..first.len()], first[..]);
    }
    let told = |ask: &Value| {
        let items = ask["messages"].as_array().unwrap();
        let notice = &items[items.len() - 2];
        assert_eq!(notice["role"], "system");
        notice["content"].as_str().unwrap().to_string()
    };
    assert!(told(&asks[1]).contains("TOOLS DISABLED"));
    assert!(told(&asks[2]).contains("TOOLS ENABLED"));

    let names = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|one| one["function"]["name"].as_str().unwrap().to_string())
            .collect()
    };
    let last = &asks[4];
    assert_eq!(last["chat_template_kwargs"]["tools"], asks[0]["tools"], "the prompt keeps its list");
    assert_eq!(names(&last["tools"]).len(), names(&asks[0]["tools"]).len() + 1);
    assert!(told(last).contains("NEW TOOLS"));

    engine.shutdown();
    let _ = fs::remove_dir_all(&scratch);
}

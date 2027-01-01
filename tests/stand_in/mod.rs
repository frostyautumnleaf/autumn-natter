// What the live tests share: a folder of their own for each of them, and a stand-in for
// llama-server in it. It is a script that reads no model and answers as the test tells it to, so
// these tests need nothing but python3 and run on every computer.
#![allow(dead_code)]

use autumn_natter_core::config::{self, Config, ModelSettings};
use autumn_natter_core::engine::Engine;
use autumn_natter_core::store;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

// The part every stand-in has. A test puts its own `kind` and `answer` in the place of ANSWERS:
//
// * `kind(body)` names an ask. The name is written to asks.jsonl with the conversation of the ask;
// * `answer(talk, body, kind)` writes the answer through `talk`, piece by piece.
//
// Beside asks.jsonl there are starts.jsonl, with a line for every start of the server, and
// server.log, with what `note` was given and how many pieces went out before the program hung up.
const SERVER: &str = r#"#!/usr/bin/env python3
import http.server
import json
import os
from pathlib import Path
import sys
import threading
import time

# The program asks a llama-server for its version and its cards before it starts one.
if '--port' not in sys.argv:
    sys.exit(0)

# A test that fails does not stop its server, so the server ends with it.
parent = os.getppid()
def watch():
    while os.getppid() == parent:
        time.sleep(0.2)
    os._exit(0)
threading.Thread(target=watch, daemon=True).start()

root = Path(__file__).parent
port = int(sys.argv[sys.argv.index('--port') + 1])
ROOM = ROOM_OF_THE_TEST
VISION = (root / 'mmproj-fixture.gguf').exists()
lock = threading.Lock()

def write(name, text):
    with lock, (root / name).open('a') as log:
        log.write(text + '\n')

def note(text):
    write('server.log', text)

def words_of(message):
    content = message.get('content') or ''
    if isinstance(content, list):
        content = ''.join(part.get('text', '') for part in content)
    return content

def last_words(body):
    return words_of(body['messages'][-1])

# A token for every four letters, as the program itself weighs a text.
def weight(messages):
    return len(json.dumps(messages)) // 4

def asks_for_summary(body):
    return last_words(body).startswith(('Write a handoff summary', 'Write a very short'))

def after_summary(body):
    return any(words_of(one).startswith('[The session was compacted') for one in body['messages'])

class Talk:
    def __init__(self, out):
        self.out = out
        self.pieces = 0

    def piece(self, value):
        self.out.write(('data: ' + json.dumps(value) + '\n\n').encode())
        self.out.flush()
        self.pieces += 1

    # `sent` and `written` are the tokens of the conversation and of the answer so far.
    def delta(self, delta, sent=None, written=0):
        value = {'choices': [{'index': 0, 'delta': delta, 'finish_reason': None}]}
        if sent is not None:
            value['timings'] = {'prompt_n': sent, 'cache_n': 0, 'predicted_n': written}
        self.piece(value)

    def words(self, text, **size):
        self.delta({'content': text}, **size)

    def thought(self, text, **size):
        self.delta({'reasoning_content': text}, **size)

    # The first piece of a call has its name and its id, and those behind it only more of the arguments.
    def call(self, arguments, name=None, id=None, **size):
        call = {'index': 0, 'function': {'arguments': arguments}}
        if name:
            call['id'] = id or 'call-1'
            call['type'] = 'function'
            call['function']['name'] = name
        self.delta({'tool_calls': [call]}, **size)

    def end(self, finish='stop', sent=200, written=5):
        self.piece({'choices': [{'index': 0, 'delta': {}, 'finish_reason': finish}]})
        self.piece({'choices': [], 'usage': {'prompt_tokens': sent, 'completion_tokens': written}})

# None while the server is ready. A test that has a model load for ever gives it another.
health = None
# What the server says to an ask it refuses.
def refusal(body):
    return None

ANSWERS

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *said):
        pass

    def give(self, value, status=200):
        data = json.dumps(value).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == '/health':
            if health:
                return health(self)
            return self.give({'status': 'ok'})
        if self.path == '/props':
            return self.give({'default_generation_settings': {'n_ctx': ROOM}, 'total_slots': 1,
                              'modalities': {'vision': VISION, 'audio': False}})
        self.give([] if self.path == '/slots' else {})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'] or 0)) or b'{}')
        if self.path == '/tokenize':
            return self.give({'tokens': [1] * (len(str(body.get('content', ''))) // 4)})
        if self.path == '/apply-template':
            return self.give({'prompt': json.dumps(body.get('messages', []))})
        if self.path != '/v1/chat/completions':
            return self.give({})
        what = kind(body)
        write('asks.jsonl', json.dumps({
            'kind': what, 'progress': body.get('return_progress', False), 'kwargs': body.get('chat_template_kwargs', {}),
            'tools': len(body.get('tools', [])), 'messages': body['messages']}))
        refused = refusal(body)
        if refused:
            return self.give({'error': {'code': 400, 'message': refused, 'type': 'invalid_request_error'}}, 400)
        if not body.get('stream'):
            return self.give({'choices': [{'index': 0, 'message': {'role': 'assistant', 'content': 'Yes.'},
                                           'finish_reason': 'stop'}]})
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        talk = Talk(self.wfile)
        try:
            answer(talk, body, what)
            self.wfile.write(b'data: [DONE]\n\n')
        except OSError:
            note(f'hung up after {talk.pieces} parts')

__import__('socket').getfqdn = lambda *name: 'localhost'
server = http.server.ThreadingHTTPServer(('127.0.0.1', port), Handler)
server.daemon_threads = True
write('starts.jsonl', json.dumps({'port': port, 'pid': os.getpid()}))
server.serve_forever()
"#;

// The data folder can be chosen once in a run of the program, so the tests of one file share it.
// They take turns, and each of them finds it empty.
static TURN: Mutex<()> = Mutex::new(());
static DATA: OnceLock<PathBuf> = OnceLock::new();

pub struct Room {
    pub place: PathBuf,
    pub data: PathBuf,
    size: u32,
    _turn: MutexGuard<'static, ()>,
}

impl Room {
    // `size` is the context window of the model, in tokens. `answers` is the part of the stand-in
    // that is of this test alone.
    pub fn new(size: u32, answers: &str) -> Room {
        let turn = TURN.lock().unwrap_or_else(|broken| broken.into_inner());
        let place = std::env::temp_dir().join(format!("autumn-natter-stand-in-{}", store::new_id()));
        fs::create_dir_all(&place).unwrap();
        let place = place.canonicalize().unwrap();
        let script = SERVER.replace("ROOM_OF_THE_TEST", &size.to_string()).replace("ANSWERS", answers);
        fs::write(place.join("llama-server"), script).unwrap();
        fs::set_permissions(place.join("llama-server"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(place.join("fixture.gguf"), b"GGUF").unwrap();
        let data = DATA.get_or_init(|| {
            let data = std::env::temp_dir().join(format!("autumn-natter-stand-in-{}-data", store::new_id()));
            config::set_data_dir(data.clone());
            data
        });
        Room { place, data: data.clone(), size, _turn: turn }
    }

    pub fn model(&self) -> String {
        self.place.join("fixture.gguf").display().to_string()
    }

    // Give the model file a chat template. It has nothing else in it.
    pub fn template(&self, text: &str) {
        let key = "tokenizer.chat_template";
        let mut file = b"GGUF".to_vec();
        file.extend(3u32.to_le_bytes());
        file.extend(0u64.to_le_bytes());
        file.extend(1u64.to_le_bytes());
        file.extend((key.len() as u64).to_le_bytes());
        file.extend(key.as_bytes());
        // 8 is the type of a text.
        file.extend(8u32.to_le_bytes());
        file.extend((text.len() as u64).to_le_bytes());
        file.extend(text.as_bytes());
        fs::write(self.file("fixture.gguf"), file).unwrap();
    }

    // The settings of a program that runs the stand-in. The word a model ends its answers with is
    // left out, for it has tests of its own, and no filter lists are fetched from the internet.
    pub fn config(&self) -> Config {
        self.config_with(ModelSettings::default())
    }

    pub fn config_with(&self, settings: ModelSettings) -> Config {
        let dir = self.place.display().to_string();
        let mut cfg = Config {
            llama_dir: dir.clone(),
            models_dir: dir,
            model_id: self.model(),
            chat_end_marker: false,
            browser_adblock: false,
            ..Config::default()
        };
        let settings = ModelSettings { ctx_size: self.size, gpu_enabled: vec![false; 8], ..settings };
        cfg.model_settings.insert(self.model(), settings);
        cfg
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.place.join(name)
    }

    // A file the stand-in writes, as it is now.
    pub fn text(&self, name: &str) -> String {
        fs::read_to_string(self.file(name)).unwrap_or_default()
    }

    pub fn rows(&self, name: &str) -> Vec<Value> {
        self.text(name).lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    // The names of the asks so far.
    pub fn kinds(&self) -> Vec<String> {
        self.rows("asks.jsonl").iter().filter_map(|one| one["kind"].as_str().map(String::from)).collect()
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        // A test that failed leaves its folders for a look. Of one that passed, a thread of the
        // program may still be writing its last line, so they are removed until they stay gone.
        if std::thread::panicking() {
            return;
        }
        for _ in 0..40 {
            let _ = fs::remove_dir_all(&self.place);
            let _ = fs::remove_dir_all(&self.data);
            std::thread::sleep(Duration::from_millis(50));
            if !self.place.exists() && !self.data.exists() {
                return;
            }
        }
    }
}

// Whether a process of this id is on the computer.
pub fn running(pid: u64) -> bool {
    let asked = std::process::Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status();
    asked.is_ok_and(|told| told.success())
}

// Send numbered messages, each once the one before it is answered, until the chat has asked for a
// summary. That may happen a moment after an answer, and a chat that is owed its summary takes no
// message, so the summary is looked for first.
//
// The number of messages that were sent is given back. On a slow computer one more may be on its way
// than was answered before the summary: an answer is at its end a moment before its summary begins.
pub fn talk_until_summary(engine: &Engine, most: usize) -> usize {
    for n in 1..=most {
        engine.prompt(format!("message {n}"), Vec::new());
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let s = engine.snapshot();
            let of = |role: &str| s.messages.iter().filter(|m| m.role == role).count();
            if !s.generating && !s.busy {
                if !s.handoffs.is_empty() {
                    return n;
                }
                if of("You") >= n && of("Assistant") >= n {
                    break;
                }
            }
            assert!(Instant::now() < until, "message {n} was never answered: {}", s.status);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    panic!("the chat asked for no summary in {most} messages");
}

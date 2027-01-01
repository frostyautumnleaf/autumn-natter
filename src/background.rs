//! Terminal commands that go on while the model does something else.
//!
//! Every command runs on a thread of its own. The model either asks for it to stay there, with
//! `background`, or the program puts it there because the user wrote a message while the model was
//! waiting for the command. From then on it is a task with a short name, `t1`. The model goes back to
//! it with `terminal_task`, and is given its result by itself when the command ends: at the next step
//! of the answer, or as the beginning of a new one when it had finished its answer. How the tasks and
//! the answers of a chat fit together is in `crate::engine::meanwhile`.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::tools::{self, Access, Outcome};
use crate::util::Watch;

pub const NAME: &str = "terminal_task";

/// The word for a result that came by itself. The model never asks with it.
pub const RESULT: &str = "result";

// How long `wait` waits when it names no time.
const WAIT: u64 = 60;

/// A command that is running, or has run.
#[derive(Clone)]
pub struct Run {
    pub watch: Watch,
    end: Arc<(Mutex<Option<End>>, Condvar)>,
}

/// What a command came to.
#[derive(Clone, Debug)]
pub struct End {
    pub ok: bool,
    pub output: String,
    pub sandboxed: bool,
    pub took: Duration,
}

impl Run {
    /// Begin a command. `over` is called when it has ended, from the thread it ran on.
    pub fn start(command: String, workdir: PathBuf, sandbox: bool, access: Access, door: Option<crate::computer::Doorway>, watch: Watch, over: impl FnOnce() + Send + 'static) -> Run {
        let run = Run { watch, end: Arc::default() };
        let (watch, end) = (run.watch.clone(), run.end.clone());
        std::thread::spawn(move || {
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                tools::run_beside(&command, &workdir, sandbox, access, door.as_ref(), &watch)
            }))
            .unwrap_or_else(|_| Outcome {
                ok: false,
                output: String::from("The command could not be run"),
                sandboxed: sandbox,
                timed_out: false,
            });
            if let Ok(mut held) = end.0.lock() {
                *held = Some(End { ok: made.ok, output: made.output, sandboxed: made.sandboxed, took: watch.elapsed() });
            }
            end.1.notify_all();
            over();
        });
        run
    }

    pub fn ended(&self) -> Option<End> {
        self.end.0.lock().ok()?.clone()
    }

    /// Wait for the end of the command, no longer than the time given.
    pub fn wait(&self, most: Duration) -> Option<End> {
        let held = self.end.0.lock().ok()?;
        let (held, _) = self.end.1.wait_timeout_while(held, most, |end| end.is_none()).ok()?;
        held.clone()
    }
}

/// A command in the background.
#[derive(Clone)]
pub struct Task {
    pub id: String,
    pub chat: String,
    pub command: String,
    /// The message of the call that began it.
    pub message: String,
    pub sandbox: bool,
    pub run: Run,
    /// How far the model has read what it printed.
    pub read: [usize; 2],
    /// The user or the model ended it.
    pub stopped: Option<&'static str>,
}

impl Task {
    /// What it printed since the model last looked.
    pub fn fresh(&mut self) -> String {
        self.run.watch.fresh(&mut self.read)
    }

    /// The result of the command, without what the model has read of it before.
    pub fn result(&mut self, end: &End) -> String {
        let read_before = self.read != [0, 0];
        let mut said = rest_of(&self.run.watch, &mut self.read, end);
        if let Some(by) = self.stopped {
            said = format!("(Stopped by {by}.)\n{}", if said.trim().is_empty() { "(no output)" } else { said.as_str() });
        }
        if self.sandbox && !end.sandboxed {
            said.push_str("\n(The command did not run, because the sandbox was not available)");
        }
        format!("Task {} ended after {}{}.\n{said}", self.id, span(end.took), if read_before { ". New since you last looked" } else { "" })
    }

    /// How the task is while it runs.
    pub fn standing(&mut self) -> String {
        let new = self.fresh();
        let new = if new.is_empty() { String::from("(nothing new was printed)") } else { new };
        format!("Task {} is running, for {} so far.\n{new}", self.id, span(self.run.watch.elapsed()))
    }
}

/// What a command that has ended printed, without what was read of it before.
pub fn rest_of(watch: &Watch, read: &mut [usize; 2], end: &End) -> String {
    if *read == [0, 0] {
        return end.output.clone();
    }
    let new = watch.fresh(read);
    let code = end.output.lines().last().filter(|line| line.starts_with("(exit code ")).unwrap_or_default();
    let new = if new.trim().is_empty() { String::from("(nothing new was printed)") } else { new };
    if code.is_empty() || new.ends_with(code) { new } else { format!("{new}\n{code}") }
}

/// What the model is told of a command that goes on in the background. `woken` says whether its result
/// can begin an answer of its own: a subchat and a player have nobody who asks them again.
pub fn begun_words(id: &str, printed: &str, asked: bool, woken: bool) -> String {
    let why = if asked {
        format!("Task {id} runs in the background.")
    } else {
        format!("The user wrote a message, so you are not kept waiting: this command goes on in the background as task {id}.")
    };
    let then = if woken {
        "Its result is given to you when it ends, also after your answer."
    } else {
        "Its result is given to you when it ends, but not after you have finished: wait for it before that if you need it."
    };
    let printed = if printed.trim().is_empty() { String::from("It has printed nothing so far.") } else { format!("Printed so far:\n{printed}") };
    // What is to be done next stands last, where it is read last: without it a model waits at once.
    let next = if asked { " Do not wait for it now if any part of the request can be done without it: do that part next." } else { "" };
    format!("{why} {printed}\n{then} Until then you do not know how it went.{next} Do not ask whether it has ended: you are told. {NAME} reads, waits for or stops it.")
}

pub fn span(time: Duration) -> String {
    let seconds = time.as_secs();
    match seconds {
        0 => format!("{} ms", time.as_millis()),
        1..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}

/// What stands behind the result of a command that was run `times` times lately and gave the same.
pub fn same_again_note(times: usize) -> String {
    format!("[This command has now given the same result {times} times, apart from its numbers. Looking again does not make anything go faster. If you are watching something that still runs, stop checking it and do other work that does not need it. To hear of its end without looking, run one command with `background` true that ends when it ends, such as `while kill -0 PID 2>/dev/null; do sleep 5; done; tail LOG`: its result comes to you by itself. Only when no other work is left, wait for that task once with {NAME}.]")
}

/// How a model works with the tasks it has started. The examples say more than the rules: a small model
/// copies what it has seen done.
const HOW: &str = r#"Go back to a command that runs in the background: read it, wait for it, type into it, stop it, or list all that run. A background command is a task with a name such as t1.

WHAT HAPPENS WITHOUT YOU. When a task ends, its result is put before you at your next step, whatever you are doing. If you have finished your answer by then, the result begins a new one (not if you are a subchat or a player: those wait for what they need before they finish). So you never have to ask whether a task is done. Until its result is there, you do not know how it went: do not say that it worked, and build nothing on it that a failure would spoil.

AFTER YOU STARTED A TASK, take the first of these that fits:
1. Something in the request does not need its result: do that now. There is nearly always something: the next file, the tests for it, the text that explains it, reading what comes next, checking a part that is finished.
2. Another long command does not need its result: start that one too.
3. It is a server or another program that has to be up first: `wait` with `until`, the words it prints when it is ready, and `seconds` 30 or so. Then use it.
4. Nothing is left without its result: `wait` once, with `seconds` as long as the command may reasonably take, such as 600 for a build of some minutes. One long wait, not many short ones: you are back the moment it ends, and a message of the user ends the waiting too.
5. The user can go on without it: tell them what runs and what you will do with the result, and end your answer. The result wakes you.

WHEN TO LOOK. `read` has a reason or it is not done: the command may have gone wrong early, you need a line it has printed by now, or the user asks how far it is. Two looks at the same task with nothing done between them are one too many. Seeing nothing new says little: many programs print only at the end.

WHEN A WAIT RAN OUT, do not simply wait again. Read what it printed and decide: it makes progress, so wait once more with a longer time, or do other work; it asks a question, so `write` the answer, or stop it and start it again with the switch that answers; it has stood still for much longer than it should, so `stop` it, find out why, and start it in another way. Never start a second copy beside one that still runs: they fight over the same files and ports.

WHEN A RESULT COMES, read its exit code and its last lines before anything else.
- It went well: take up the work that needed it. If you are in the middle of something, finish that step first.
- It failed: that goes before new work that builds on it. Find the first error, not the last, search the log for it, change the cause, and run it again in the background. The same command again without a change gives the same failure.
- It is out of date, because you have changed the files since it started: run it again before you trust it.

KEEP ORDER. Know what each task is for; `list` shows them all, and is worth one look before you start something heavy or finish. Stop what is not needed any more: a server after its test, a run whose question is answered, a build of files you have changed since. Stop only what you have started, by its task. Before your last words, every task has ended, has been stopped, or is named to the user as still running and why. Tasks end when the user closes the program: what has to outlive it, the user starts.

EXAMPLES
A build beside other work: run_terminal {"command":"cargo build > build.log 2>&1; code=$?; tail -n 30 build.log; exit $code","background":true} gives t1. Write the README and the tests meanwhile. The result of t1 comes by itself; then run the tests.
Three suites: three calls of run_terminal with `background` true in one answer give t1, t2, t3. Go on. Each result comes when it is there; repair the first failure while the others still run.
A server: run_terminal {"command":"npm run dev","background":true} gives t1, then terminal_task {"action":"wait","id":"t1","until":"http://","seconds":30}, then use the page, and at the end terminal_task {"action":"stop","id":"t1"}.
A program that asks: run_terminal {"command":"npm init","background":true,"input":true} gives t1, then terminal_task {"action":"write","id":"t1","text":"my-app\n"}.
Wrong: terminal_task read, read, read, each time "still running". Right: other work, or one wait."#;

pub fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": HOW,
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["read", "wait", "write", "stop", "list"],
                        "description": "read: what it printed since you last looked. wait: stand still until it ends or prints `until`, only when nothing else can be done. write: type into it, if it was started with input. stop: end it. list: all tasks of this chat, and how long they have run."
                    },
                    "id": { "type": "string", "description": "The task, such as t1. Not needed for list, or when only one runs." },
                    "seconds": { "type": "integer", "description": format!("wait: the longest to wait, {WAIT} if left out. Give what the command may reasonably need: you are back as soon as it ends.") },
                    "until": { "type": "string", "description": "wait: come back as soon as it prints this text, such as the address of a server that is ready." },
                    "text": { "type": "string", "description": "write: the text to type. End it with \\n to press Enter." }
                },
                "required": ["action"]
            }
        }
    })
}

/// A call of the tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub action: String,
    pub id: String,
    pub seconds: u64,
    pub until: String,
    pub text: String,
}

pub fn parse(raw: &str) -> Asked {
    let value: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let number = |key: &str| value.get(key).and_then(|one| one.as_f64().or_else(|| one.as_str()?.trim().parse().ok()));
    let id = value.get("id").map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_string)).unwrap_or_default();
    let id = id.trim().trim_start_matches("task ").to_string();
    Asked {
        action: text("action").trim().to_lowercase(),
        id: if id.chars().all(|one| one.is_ascii_digit()) && !id.is_empty() { format!("t{id}") } else { id },
        seconds: number("seconds").map_or(WAIT, |given| given.max(0.0) as u64),
        until: text("until"),
        text: text("text"),
    }
}

/// Whether a call of the terminal tool asks for the background. Only a command there can be typed into.
pub fn asked_for(raw: &str) -> bool {
    says_yes(raw, "background") || typed_into(raw)
}

/// Whether the command is to be typed into. The others have no input: with one that stays open, a
/// program that reads it when it is given no file, as `rg` does, would never end.
pub fn typed_into(raw: &str) -> bool {
    says_yes(raw, "input")
}

fn says_yes(raw: &str, key: &str) -> bool {
    let value: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    match value.get(key) {
        Some(Value::Bool(on)) => *on,
        Some(Value::String(word)) => word.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// A command that ends in `&`, the way a shell is told to go on: the same command as a task, so that
/// what it prints is not lost. Nothing for every other command.
pub fn left_behind(command: &str) -> Option<String> {
    let body = command.trim_end().strip_suffix('&')?;
    let last = body.lines().next_back()?;
    // Two of them join commands, a backslash makes a letter of it, and a comment says nothing.
    if last.trim().is_empty() || body.ends_with(['&', '\\', '>', '<', '|']) || last.starts_with('#') || last.contains(" #") {
        return None;
    }
    // With others in the background before it, the task lasts until all are done.
    let signs = body.replace("&&", "").replace(">&", "").replace("&>", "");
    Some(if signs.contains('&') { format!("{}\nwait", command.trim_end()) } else { body.trim_end().to_string() })
}

/// The few words of a call for the header of its block.
pub fn partial_words(raw: &str) -> String {
    let asked = parse(raw);
    match (asked.action.as_str(), asked.id.as_str()) {
        ("", _) => String::new(),
        ("list", _) => String::from("list"),
        (action, id) => format!("{action} {id}").trim().to_string(),
    }
}

/// What a call does and what it did, for the blocks of the corporate display.
pub fn own_words(args: &Value) -> Option<(String, String)> {
    let asked = parse(&args.to_string());
    let id = asked.id;
    let pair = |doing: &str, done: &str| Some((format!("{doing} background task {id}"), format!("{done} background task {id}")));
    match asked.action.as_str() {
        "read" => pair("Looking at", "Looked at"),
        "wait" => pair("Waiting for", "Waited for"),
        "write" => pair("Typing into", "Typed into"),
        "stop" => pair("Stopping", "Stopped"),
        RESULT => Some((format!("Background task {id} ended"), format!("Background task {id} ended"))),
        "list" => Some((String::from("Looking at the background tasks"), String::from("Looked at the background tasks"))),
        _ => None,
    }
}

/// Wait until something is so, looking again and again. Nothing returns when `enough` says so first.
pub fn until<T>(mut look: impl FnMut() -> Option<T>, mut enough: impl FnMut() -> bool) -> Option<T> {
    let mut rest = 20;
    loop {
        if let Some(found) = look() {
            return Some(found);
        }
        if enough() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(rest));
        rest = (rest + 20).min(100);
    }
}

/// Stop these tasks and wait a moment until the last program of them is gone.
pub fn stop_all(tasks: &[Task], most: Duration) {
    for task in tasks {
        task.run.watch.stop_now();
    }
    let until = Instant::now() + most;
    for task in tasks {
        let _ = task.run.wait(until.saturating_duration_since(Instant::now()));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn begin(command: &str, watch: Watch) -> Task {
        let run = Run::start(command.into(), std::env::temp_dir(), false, Access::default(), None, watch, || {});
        Task {
            id: "t1".into(),
            chat: "c".into(),
            command: command.into(),
            message: "m".into(),
            sandbox: false,
            run,
            read: [0, 0],
            stopped: None,
        }
    }

    #[test]
    fn a_command_is_read_typed_into_and_ends() {
        let mut task = begin("echo ready; read word; echo \"got $word\"; exit 3", Watch::unbounded().with_input());
        let first = until(|| Some(task.fresh()).filter(|one| !one.is_empty()), || false).unwrap();
        assert_eq!(first, "ready");
        assert!(task.run.ended().is_none());
        assert!(task.standing().contains("is running") && task.standing().contains("nothing new"));
        task.run.watch.write("tea\n").unwrap();
        let end = task.run.wait(Duration::from_secs(5)).unwrap();
        assert!(!end.ok);
        let said = task.result(&end);
        assert!(said.contains("got tea\n(exit code 3)") && !said.contains("ready"), "{said}");
    }

    // A subchat and a player are not asked again when a command ends after they have finished.
    #[test]
    fn the_words_of_a_task_promise_no_more_than_is_done() {
        let told = |asked, woken| begun_words("t1", "", asked, woken);
        assert!(told(true, true).contains("also after your answer") && !told(true, true).contains("before that"));
        assert!(told(true, false).contains("not after you have finished: wait for it before that") && !told(true, false).contains("also after"));
        assert!(told(false, true).starts_with("The user wrote a message") && !told(false, true).contains("do that part next"));
        assert!(told(true, true).contains("do that part next"));
    }

    // The examples are copied by small models, so each has to be a call the program can run.
    #[test]
    fn the_examples_of_the_tool_can_be_run() {
        let calls: Vec<&str> = HOW.match_indices("{\"").map(|(at, _)| &HOW[at..=at + HOW[at..].find('}').unwrap()]).collect();
        assert_eq!(calls.len(), 6);
        for call in calls {
            let read: Value = serde_json::from_str(call).unwrap_or_else(|why| panic!("{call}: {why}"));
            if read["command"].is_string() {
                assert!(asked_for(call) && left_behind(read["command"].as_str().unwrap()).is_none());
            } else {
                assert!(["wait", "write", "stop"].contains(&parse(call).action.as_str()) && parse(call).id == "t1", "{call}");
            }
        }
        assert_eq!(parse(HOW.lines().find(|line| line.starts_with("A program that asks")).map(|line| &line[line.rfind('{').unwrap()..=line.rfind('}').unwrap()]).unwrap()).text, "my-app\n");
    }

    #[test]
    fn what_nobody_read_is_given_whole_and_a_stop_is_told() {
        let mut task = begin("echo one; echo two", Watch::unbounded());
        let end = task.run.wait(Duration::from_secs(5)).unwrap();
        assert!(end.ok && task.result(&end).ends_with("\none\ntwo"));
        assert!(task.run.watch.write("x").is_err());

        let mut task = begin("sleep 30", Watch::unbounded());
        task.stopped = Some("the user");
        stop_all(std::slice::from_ref(&task), Duration::from_secs(5));
        let end = task.run.ended().expect("it was stopped");
        assert!(end.took < Duration::from_secs(5) && task.result(&end).contains("Stopped by the user"));
    }

    #[test]
    fn long_output_is_read_on_from_its_place() {
        let watch = Watch::unbounded().with_input();
        let mut task = begin("i=0; while [ $i -lt 40000 ]; do echo line$i; i=$((i+1)); done; read x; echo last", watch);
        let clock = task.run.watch.clone();
        let seen = until(|| { let _ = task.fresh(); (task.read[0] > 380_000).then_some(task.read[0]) }, || clock.elapsed().as_secs() > 20);
        assert!(seen.is_some(), "{:?}", task.read);
        task.run.watch.write("\n").unwrap();
        let end = task.run.wait(Duration::from_secs(5)).unwrap();
        let said = task.result(&end);
        assert!(said.contains("last") && said.len() < 20_000, "{} long", said.len());
    }

    #[test]
    fn calls_are_read_the_way_models_write_them() {
        assert_eq!(parse(r#"{"action":"Wait","id":"task t2","seconds":"5"}"#), Asked { action: "wait".into(), id: "t2".into(), seconds: 5, ..Default::default() });
        assert_eq!(parse(r#"{"action":"read","id":3}"#).id, "t3");
        assert_eq!(parse("{").action, "");
        assert!(asked_for(r#"{"command":"x","background":true}"#) && asked_for(r#"{"background":"true"}"#) && !asked_for(r#"{"command":"x"}"#));
        assert!(asked_for(r#"{"command":"x","input":true}"#) && typed_into(r#"{"input":"True"}"#) && !typed_into(r#"{"command":"x","background":true}"#));
        assert_eq!(partial_words(r#"{"action":"stop","id":"t4"}"#), "stop t4");
        for (written, task) in [
            ("sleep 12 &", Some("sleep 12")),
            ("cd web && python3 -m http.server > log 2>&1 & \n", Some("cd web && python3 -m http.server > log 2>&1")),
            ("a & b &", Some("a & b &\nwait")),
            ("make\nnode server.js &", Some("make\nnode server.js")),
            ("a &&", None), ("echo \\&", None), ("ls # this &", None), ("server & sleep 1; curl x", None), ("&", None), ("echo '&'", None),
        ] {
            assert_eq!(left_behind(written).as_deref(), task, "{written}");
        }
        assert_eq!(own_words(&json!({"action":"wait","id":"t1"})).unwrap().1, "Waited for background task t1");
        assert_eq!(span(Duration::from_millis(61_500)), "1 min 1 s");
    }
}

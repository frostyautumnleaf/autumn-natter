//! Live Python: one Python process for each chat, whose variables stay between the calls.
//!
//! The process is always in a sandbox, whatever the chat lets its commands do (`jail`): it reads and
//! writes the working directory, sees none of the user's other files, and has no network. The Python
//! is one of the program's own, with numpy, sympy and matplotlib in it, so it is the same on every
//! computer (`runtime`). `runner.py` runs inside and answers in lines of JSON; the figures a call
//! leaves open come back as pictures.

mod jail;
mod runtime;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::util::Watch;

pub use runtime::{ready, unsupported};

pub const NAME: &str = "python";

// Chats whose Python is kept at once. The one that rested longest makes room for another.
const MOST_ALIVE: usize = 4;
// How long a run is given to stop with its variables kept.
const STOPPING: Duration = Duration::from_secs(4);
// The longest line that is read from the process: a call with several large figures.
const LONGEST_LINE: u64 = 64 << 20;
// The most of what a call printed that the model is given.
const MOST_WORDS: usize = 24_000;

pub fn definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": "Run Python code in this chat's own Python 3.13. It works like a notebook: variables, functions and imports stay for the next call, and the value of the last line is shown without print. np (numpy), sp (sympy), plt (matplotlib.pyplot) and the usual standard modules are there without an import. Figures are shown to the user when the call ends, so leave out plt.show() and savefig. Calculate with it instead of in your head. For exact results use whole numbers, fractions.Fraction or sympy (sp.Rational(1, 3), sp.sqrt(2), sp.integrate, sp.solve), not floats. It runs in a sandbox: it reads and writes files of the working directory, and has no network and no other packages. The code of a call is not saved as a file: when the user asked for a script or a file, create that file.",
            "parameters": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "The code to run." },
                    "restart": { "type": "boolean", "description": "Start a new Python without the variables of earlier calls first." }
                },
                "required": ["code"]
            }
        }
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub code: String,
    pub restart: bool,
}

/// What a call asks for. Models write the code in fences, or as the whole of the arguments.
pub fn parse(arguments: &str) -> Asked {
    let read: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let code = ["code", "source", "script", "python", "command"]
        .iter()
        .find_map(|key| read.get(*key).and_then(Value::as_str))
        .unwrap_or_default();
    let restart = read.get("restart").is_some_and(|one| one.as_bool().unwrap_or_else(|| one.as_str() == Some("true")));
    Asked { code: unfenced(code), restart }
}

fn unfenced(code: &str) -> String {
    let inner = code.trim();
    let Some(rest) = inner.strip_prefix("```").and_then(|rest| rest.strip_suffix("```")) else {
        return code.trim_matches(['\n', '\r']).trim_end().to_string();
    };
    rest.split_once('\n').map_or(rest, |(_, body)| body).trim_end().to_string()
}

/// What a call is known by: the comment it begins with, or its first line that does something.
pub fn headline(code: &str) -> String {
    let lines = || code.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines().next().unwrap_or_default();
    if let Some(said) = first.strip_prefix('#').map(|said| said.trim_matches(['#', ' ', '-', '='])).filter(|said| said.len() > 2) {
        return said.to_string();
    }
    lines()
        .find(|line| !line.starts_with(['#', '"', '@']) && !line.starts_with("import ") && !line.starts_with("from "))
        .unwrap_or(first)
        .to_string()
}

/// What came of a call.
#[derive(Debug, Default)]
pub struct Made {
    pub ok: bool,
    pub text: String,
    pub pictures: Vec<Vec<u8>>,
}

impl Made {
    fn failed(text: impl Into<String>) -> Made {
        Made { ok: false, text: text.into(), pictures: Vec::new() }
    }
}

// The process of one chat.
struct Kernel {
    place: PathBuf,
    run: jail::Run,
    heard: Mutex<mpsc::Receiver<Value>>,
    input: Mutex<Box<dyn Write + Send>>,
    // When it last did something, counted from the start of the program.
    used: AtomicU64,
    busy: AtomicBool,
    calls: AtomicU64,
}

fn alive() -> &'static Mutex<HashMap<String, Arc<Kernel>>> {
    static ALIVE: OnceLock<Mutex<HashMap<String, Arc<Kernel>>>> = OnceLock::new();
    ALIVE.get_or_init(Mutex::default)
}

fn now() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// End the Python of a chat, if it has one.
pub fn end(chat: &str) {
    if let Ok(mut all) = alive().lock() {
        all.remove(chat);
    }
}

/// Whether the chat has a Python with variables in it.
pub fn runs(chat: &str) -> bool {
    alive().lock().is_ok_and(|all| all.contains_key(chat))
}

impl Kernel {
    fn start(place: &Path) -> Result<Kernel, String> {
        let (run, input, output) = jail::start(&runtime::python(), &runtime::runner()?, &runtime::fonts(), place)?;
        let (told, heard) = mpsc::channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let mut line = Vec::new();
                match output.by_ref().take(LONGEST_LINE).read_until(b'\n', &mut line) {
                    Ok(read) if read > 0 && line.ends_with(b"\n") => {}
                    _ => return,
                }
                let Ok(said) = serde_json::from_slice(&line) else { return };
                if told.send(said).is_err() {
                    return;
                }
            }
        });
        let kernel = Kernel {
            place: place.to_path_buf(),
            run,
            heard: Mutex::new(heard),
            input: Mutex::new(input),
            used: AtomicU64::new(now()),
            busy: AtomicBool::new(false),
            calls: AtomicU64::new(0),
        };
        let first = kernel.heard.lock().map_err(|_| String::from("Python is not usable"))?.recv_timeout(Duration::from_secs(30));
        match first {
            Ok(said) if said.get("ready").is_some() => Ok(kernel),
            _ => Err(format!("Python did not start in its sandbox. {}", kernel.run.fault())),
        }
    }

    fn tell(&self, words: Value) -> bool {
        self.input.lock().is_ok_and(|mut input| writeln!(input, "{words}").and_then(|_| input.flush()).is_ok())
    }

    // Run some code, and wait for its end or for that of the clock.
    fn call(&self, code: &str, watch: &Watch) -> Result<(Value, String, bool), String> {
        let heard = self.heard.lock().map_err(|_| String::from("Python is not usable"))?;
        let number = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        // What a program left running prints after its call belongs to no call.
        while heard.try_recv().is_ok() {}
        let gone = || String::from("Python ended in the middle of the call: it ran out of memory, or a library crashed.");
        if !self.tell(json!({ "id": number, "code": code })) {
            return Err(gone());
        }
        let (mut printed, mut stopping) = (String::new(), None::<Instant>);
        loop {
            match heard.recv_timeout(Duration::from_millis(40)) {
                Ok(said) => {
                    if let Some(some) = said["out"].as_str() {
                        printed.push_str(some);
                        watch.show(some);
                    } else if said["done"].as_u64() == Some(number) {
                        return Ok((said, printed, stopping.is_some()));
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(format!("{}\n{printed}", gone())),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            match stopping {
                None if watch.expired() => {
                    self.tell(json!({ "stop": true }));
                    stopping = Some(Instant::now());
                }
                Some(since) if since.elapsed() > STOPPING => return Err(format!("(Python did not stop when it was told to, so it was ended.)\n{printed}")),
                _ => {}
            }
        }
    }
}

/// Run a call in the Python of the chat. `known` tells that the chat ran some before, so the loss of
/// its variables is worth a word.
pub fn run(chat: &str, place: &Path, asked: &Asked, known: bool, watch: &Watch) -> Made {
    if asked.code.trim().is_empty() && !asked.restart {
        return Made::failed("Nothing ran: `code` is empty.");
    }
    if let Some(why) = unsupported() {
        return Made::failed(format!("Python cannot run here: {why}"));
    }
    if !ready() {
        let began = Instant::now();
        if let Err(why) = runtime::install(&|words| watch.show(words), &|| watch.stopped()) {
            return Made::failed(format!("Python could not be set up: {why}"));
        }
        // The time of the call is for the call.
        watch.extend(began.elapsed());
    }
    let mut note = String::new();
    let held = {
        let Ok(mut all) = alive().lock() else { return Made::failed("Python is not usable.") };
        if all.get(chat).is_some_and(|one| asked.restart || one.place != place || one.run.ended()) {
            all.remove(chat);
        }
        all.get(chat).cloned()
    };
    let kernel = match held {
        Some(one) => one,
        None => {
            let made = match Kernel::start(place) {
                Ok(made) => Arc::new(made),
                Err(why) => return Made::failed(why),
            };
            if asked.restart {
                note = String::from("(A new Python was started. It has no variables yet.)");
            } else if known {
                note = String::from("(This is a new Python: the variables, functions and imports of earlier calls are gone.)");
            }
            if let Ok(mut all) = alive().lock() {
                while all.len() >= MOST_ALIVE {
                    let oldest = all
                        .iter()
                        .filter(|(_, one)| !one.busy.load(Ordering::Relaxed))
                        .min_by_key(|(_, one)| one.used.load(Ordering::Relaxed))
                        .map(|(chat, _)| chat.clone());
                    let Some(oldest) = oldest else { break };
                    all.remove(&oldest);
                }
                all.insert(chat.to_string(), made.clone());
            }
            made
        }
    };
    if asked.code.trim().is_empty() {
        return Made { ok: true, text: note, pictures: Vec::new() };
    }
    kernel.busy.store(true, Ordering::Relaxed);
    let came = kernel.call(&asked.code, watch);
    kernel.used.store(now(), Ordering::Relaxed);
    kernel.busy.store(false, Ordering::Relaxed);
    let (said, printed, _) = match came {
        Ok(came) => came,
        Err(why) => {
            end(chat);
            return Made::failed(joined(&[&note, &why, "(Its variables are gone. The next call starts a new Python.)"]));
        }
    };
    told(&said, &printed, &note, watch)
}

fn joined(parts: &[&str]) -> String {
    parts.iter().map(|part| part.trim_matches('\n').trim_end()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n")
}

// The words of a call that came to its end.
fn told(said: &Value, printed: &str, note: &str, watch: &Watch) -> Made {
    let word = |key: &str| said[key].as_str().unwrap_or_default();
    let pictures: Vec<Vec<u8>> =
        said["pictures"].as_array().into_iter().flatten().filter_map(|one| crate::util::b64_of(one.as_str()?)).collect();
    let mut parts = vec![note.to_string(), middle_out(printed)];
    let lost = said["lost"].as_u64().unwrap_or(0);
    if lost > 0 {
        parts.push(format!("({lost} more characters were printed and are left out.)"));
    }
    parts.push(word("value").to_string());
    parts.push(word("fault").to_string());
    if said["stopped"].as_bool() == Some(true) {
        let why = if watch.stopped() { "The user stopped the call" } else { "The call ran out of its time and was stopped" };
        parts.push(format!("({why} after {} s. The variables are kept.)", watch.elapsed().as_secs()));
    }
    if !word("missing").is_empty() {
        parts.push(String::from("(Besides the standard library there are numpy, sympy, mpmath, matplotlib and Pillow, and nothing can be installed. Use these.)"));
    }
    if !pictures.is_empty() {
        let more = said["more"].as_u64().map(|more| format!(" {more} more were left out.")).unwrap_or_default();
        parts.push(format!("({} shown to the user.{more})", if pictures.len() == 1 { String::from("1 figure") } else { format!("{} figures", pictures.len()) }));
    }
    let ok = said["ok"].as_bool() == Some(true);
    if ok && parts.iter().skip(1).all(|part| part.trim().is_empty()) {
        let set: Vec<&str> = said["set"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        parts.push(if set.is_empty() { String::from("(no output)") } else { format!("(No output. Set: {})", set.join(", ")) });
    }
    Made { ok, text: joined(&parts.iter().map(String::as_str).collect::<Vec<_>>()), pictures }
}

// The start and the end of a long text.
fn middle_out(text: &str) -> String {
    let count = text.chars().count();
    if count <= MOST_WORDS {
        return text.to_string();
    }
    let head: String = text.chars().take(MOST_WORDS * 2 / 3).collect();
    let tail: String = text.chars().skip(count - MOST_WORDS / 3).collect();
    format!("{head}\n({} characters are left out here.)\n{tail}", count - MOST_WORDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_are_read_the_way_models_write_them() {
        assert_eq!(parse(r#"{"code":"x = 1\nx"}"#), Asked { code: "x = 1\nx".into(), restart: false });
        assert_eq!(parse(r#"{"code":"```python\nprint(1)\n```","restart":true}"#), Asked { code: "print(1)".into(), restart: true });
        assert_eq!(parse(r#"{"code":"  if x:\n    y"}"#).code, "  if x:\n    y");
        assert_eq!(headline("# Plot the growth\nimport numpy"), "Plot the growth");
        assert_eq!(headline("import numpy as np\nfrom math import pi\n\nx = np.arange(3)"), "x = np.arange(3)");
    }

    // Everything the tool promises, in the real sandbox. It needs the Python of the program, which is
    // downloaded once: NATTER_PYTHON names a folder that has it.
    #[test]
    #[ignore = "needs the Python of the program (80 MB)"]
    fn variables_stay_figures_come_back_and_nothing_gets_out() {
        let place = std::env::temp_dir().join(format!("natter-python-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("data.csv"), "a,b\n1,2\n3,4\n").unwrap();
        // Not under /tmp, which the sandbox has one of its own of.
        let secret = std::env::current_dir().unwrap().join(format!("uidata/natter-secret-{}", std::process::id()));
        std::fs::create_dir_all(secret.parent().unwrap()).unwrap();
        std::fs::write(&secret, "nobody may read this").unwrap();
        let ask = |code: &str| run("t", &place, &Asked { code: code.into(), restart: false }, true, &Watch::new(Duration::from_secs(60)));

        let first = ask("x = 41\ndef up(n): return n + 1");
        assert!(first.ok && first.text.contains("new Python") && first.text.contains("Set: x (41), up (function)"), "{first:?}");
        assert_eq!(ask("print('so'); up(x)").text, "so\n42");
        assert_eq!(ask("sp.integrate(sp.exp(-sp.Symbol('t')**2), (sp.Symbol('t'), -sp.oo, sp.oo))").text, "sqrt(pi)");
        assert_eq!(ask("sum(int(r['b']) for r in csv.DictReader(open('data.csv')))").text, "6");
        let drawn = ask("plt.plot([1, 3, 2])\nplt.title('Leaves')");
        assert!(drawn.ok && drawn.pictures.len() == 1 && drawn.pictures[0].starts_with(b"\x89PNG"), "{}", drawn.text);
        assert_eq!(drawn.text, "(1 figure shown to the user.)");
        assert!(ask("open('made.txt', 'w').write('here')").ok && place.join("made.txt").is_file());

        let fault = ask("def g():\n    return 1 / 0\ng()");
        assert!(!fault.ok && fault.text.contains("ZeroDivisionError") && !fault.text.contains("runner.py"), "{}", fault.text);
        // Its own line and where it ended inside the library, not the way there.
        let deep = ask("k = sp.Symbol('k')\nsp.Rational(1, k**2)").text;
        assert!(deep.contains("sp.Rational(1, k**2)") && deep.contains("TypeError: invalid input"), "{deep}");
        assert!(deep.matches("File \"").count() == 2 && deep.contains("File \"sympy"), "{deep}");
        assert!(ask("import pandas").text.contains("nothing can be installed"));

        // The walls: no file of the user, no network, nothing written outside, no program of the user seen.
        for code in [
            format!("open({:?}).read()", secret.display().to_string()),
            format!("open({:?}, 'a').write('x')", secret.display().to_string()),
            format!("os.listdir({:?})", dirs::home_dir().unwrap().join(".config").display().to_string()),
            format!("open({:?}, 'w')", runtime::python().with_file_name("planted").display().to_string()),
            String::from("import socket; socket.create_connection(('1.1.1.1', 53), 3)"),
            format!("os.kill({}, 0)", std::process::id()),
        ] {
            let made = ask(&code);
            assert!(!made.ok && made.text.contains("Error"), "{code}: {}", made.text);
        }
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "nobody may read this");
        assert!(ask("np.ones((90000, 90000, 9))").text.contains("Unable to allocate"));

        // A call that takes too long is stopped, and the variables are still there.
        let began = Instant::now();
        let long = run("t", &place, &Asked { code: "y = 7\nwhile True: pass".into(), restart: false }, true, &Watch::new(Duration::from_millis(600)));
        assert!(!long.ok && long.text.contains("The variables are kept") && began.elapsed() < Duration::from_secs(5), "{}", long.text);
        assert_eq!(ask("x + y").text, "48");
        let deaf = "import signal\nsignal.signal(signal.SIGINT, signal.SIG_IGN)\nwhile True: pass";
        let long = run("t", &place, &Asked { code: deaf.into(), restart: false }, true, &Watch::new(Duration::from_millis(300)));
        assert!(long.text.contains("variables are gone"), "{}", long.text);
        assert!(ask("x").text.contains("NameError"));
        assert!(ask("os._exit(3)").text.contains("variables are gone"));

        // Two chats have two of them, and an ended one is gone from the computer.
        ask("x = 1");
        run("u", &place, &Asked { code: "x = 2".into(), restart: false }, false, &Watch::new(Duration::from_secs(60)));
        assert_eq!(ask("x").text, "1");
        assert!(runs("t") && runs("u"));
        let held = alive().lock().unwrap().get("t").cloned().unwrap();
        end("t");
        end("u");
        assert!(!runs("t"));
        let id = held.run.id();
        drop(held);
        let until = Instant::now() + Duration::from_secs(5);
        while jail::is_there(id) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!jail::is_there(id));
        let _ = std::fs::remove_dir_all(&place);
        let _ = std::fs::remove_file(&secret);
    }
}

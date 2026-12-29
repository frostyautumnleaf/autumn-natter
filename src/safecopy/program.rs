//! The program of the project as it was and as it is in the copy, side by side: a picture of each when it
//! serves a page or opens a window, or what each printed.
//!
//! Neither is started in the project itself: a program writes files as it runs. The older one is started
//! in a second copy, which is brought up to date before each run. Both see themselves in the place of the
//! project. In a sandbox without the network each has ports of its own, so they run at the same time;
//! otherwise one runs after the other. On Linux their windows open on an invisible desktop, one for each.

use super::*;
use crate::tools::{self, Access};
use crate::{proglog, util, viewpage};

const DRIVER: &str = include_str!("program.py");

// The longest a program is waited for, with everything it has to build first.
const LONGEST: u64 = 300;
const WIDTH: u64 = 1280;
const HEIGHT: u64 = 800;

/// The two sides: the project as it is, and the copy.
const SIDES: [&str; 2] = ["before", "after"];

#[derive(Clone, Default)]
struct Side {
    state: &'static str,
    room: PathBuf,
    made: Value,
    shots: Vec<PathBuf>,
}

struct Both {
    id: String,
    command: String,
    began: Instant,
    sides: Mutex<[Side; 2]>,
    watch: util::Watch,
    over: AtomicBool,
    compared: Mutex<Value>,
}

static ALL: LazyLock<Mutex<HashMap<String, Arc<Both>>>> = LazyLock::new(Default::default);

fn held(chat: &str) -> Option<Arc<Both>> {
    ALL.lock().ok()?.get(chat).cloned()
}

/// Whether the program of a chat is running for a comparison.
pub fn is_running(chat: &str) -> bool {
    held(chat).is_some_and(|both| !both.over.load(Ordering::Relaxed))
}

/// Start both. `told` is called whenever there is something new to show.
pub fn start(chat: &str, command: &str, sandbox: bool, access: Access, told: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
    let command = command.trim().to_string();
    if command.is_empty() {
        return Err(String::from("Say how the program is started"));
    }
    if is_running(chat) {
        return Err(String::from("It is running already"));
    }
    let mut info = read_info(chat).filter(|info| !info.closed).ok_or("The copy is not there")?;
    if info.command != command {
        info.command.clone_from(&command);
        write_info(chat, &info)?;
    }
    let both = Arc::new(Both {
        id: store::new_id(),
        command,
        began: Instant::now(),
        sides: Mutex::new([Side { state: "waits", ..Side::default() }, Side { state: "waits", ..Side::default() }]),
        watch: util::Watch::new(Duration::from_secs(LONGEST + 120)),
        over: AtomicBool::new(false),
        compared: Mutex::default(),
    });
    if let Ok(mut all) = ALL.lock() {
        all.insert(chat.to_string(), both.clone());
    }
    let chat = chat.to_string();
    std::thread::spawn(move || {
        let _ = fs::remove_dir_all(room_of(&chat).join("pictures"));
        let places = [place_before(&chat, &info.real), place(&chat, &info.real)];
        both.set(0, |side| side.state = "copying");
        told();
        let ready = fs::create_dir_all(&places[0]).map_err(|problem| problem.to_string()).and_then(|()| {
            making::bring(&info.real, &places[0], &Making::default()).map(|_| ())
        });
        let run = |n: usize| {
            if n == 0 {
                if let Err(why) = &ready {
                    both.set(0, |side| {
                        side.state = "done";
                        side.made = json!({ "kind": "text", "error": format!("The project could not be copied: {why}") });
                    });
                    told();
                    return;
                }
            }
            both.run(&chat, n, &places[n], sandbox, access);
            told();
        };
        if sandbox && !access.net() {
            std::thread::scope(|scope| {
                scope.spawn(|| run(1));
                run(0);
            });
        } else {
            run(0);
            run(1);
        }
        if let (Ok(sides), Ok(mut compared)) = (both.sides.lock(), both.compared.lock()) {
            *compared = compare(&sides);
        }
        both.over.store(true, Ordering::Relaxed);
        told();
    });
    Ok(())
}

impl Both {
    fn set(&self, n: usize, change: impl FnOnce(&mut Side)) {
        if let Ok(mut sides) = self.sides.lock() {
            change(&mut sides[n]);
        }
    }

    fn run(&self, chat: &str, n: usize, workdir: &Path, sandbox: bool, access: Access) {
        let finished = |made: Value, shots: Vec<PathBuf>| {
            self.set(n, |side| *side = Side { state: "done", room: PathBuf::new(), made, shots });
        };
        if self.watch.stopped() {
            return finished(json!({ "kind": "text", "error": "It was stopped" }), Vec::new());
        }
        // Its windows are none on the user's desktop, where they would be in the way.
        #[cfg(target_os = "linux")]
        let mut showing = crate::computer::showing::Showing::open((WIDTH as u32, HEIGHT as u32), || self.watch.stopped());
        #[cfg(target_os = "linux")]
        let door = showing.as_ref().and_then(|one| one.door());
        #[cfg(not(target_os = "linux"))]
        let door: Option<crate::computer::Doorway> = None;
        let Some(python) = viewpage::program(&["python3"]).filter(|_| cfg!(unix)) else {
            // Without the driver there are no pictures, but what it prints can still be shown.
            self.set(n, |side| side.state = "running");
            let watch = util::Watch::new(Duration::from_secs(60));
            let ran = tools::run_beside(&self.command, workdir, sandbox, access, door.as_ref(), &watch);
            let output = words_out(workdir, &ran.output).into_owned();
            return finished(json!({ "kind": "text", "output": output, "exit": if ran.ok { json!(0) } else { Value::Null } }), Vec::new());
        };
        // The one folder a command of the sandbox may write to is that of the copy.
        let room = viewpage::Room(workdir.join(tools::TMP_ROOM).join(format!("program-{}", store::new_id())));
        let page = self.command.to_ascii_lowercase().ends_with(".html") && workdir.join(&self.command).is_file();
        let ask = json!({
            "command": self.command,
            "page": page.then(|| workdir.join(&self.command).display().to_string()),
            "shell": "/bin/sh",
            "firefox": viewpage::program(&["firefox", "firefox-esr"]).map(|place| place.display().to_string()),
            "seconds": LONGEST,
            "width": WIDTH,
            "height": HEIGHT,
        });
        let written = fs::create_dir_all(&room.0)
            .and_then(|()| fs::write(room.0.join("program.py"), DRIVER))
            .and_then(|()| fs::write(room.0.join("viewpage.py"), viewpage::DRIVER))
            .and_then(|()| fs::write(room.0.join("ask.json"), ask.to_string()));
        if let Err(problem) = written {
            return finished(json!({ "kind": "text", "error": problem.to_string() }), Vec::new());
        }
        self.set(n, |side| {
            side.state = "running";
            side.room.clone_from(&room.0);
        });
        let line = format!("{} -I {} {}", viewpage::quoted(&python), viewpage::quoted(&room.0.join("program.py")), viewpage::quoted(&room.0));
        let run = || tools::run_beside(&line, workdir, sandbox, access, door.as_ref(), &self.watch);
        #[cfg(target_os = "linux")]
        let (ran, window) = {
            let over = AtomicBool::new(false);
            std::thread::scope(|scope| {
                let (over, room) = (&over, &room.0);
                let eyes = showing.as_mut().map(|showing| {
                    scope.spawn(move || {
                        let seen = showing.wait(over);
                        if seen.is_some() {
                            // There is nothing more to wait for.
                            let _ = fs::write(room.join("stop"), "");
                        }
                        seen
                    })
                });
                let ran = run();
                over.store(true, Ordering::Relaxed);
                (ran, eyes.and_then(|eyes| eyes.join().ok().flatten()))
            })
        };
        #[cfg(not(target_os = "linux"))]
        let ran = run();
        let made: Option<Value> = fs::read(room.0.join("result.json")).ok().and_then(|words| serde_json::from_slice(&words).ok());
        let Some(mut made) = made else {
            let why = if self.watch.stopped() { String::from("It was stopped") } else { words_out(workdir, ran.output.trim()).into_owned() };
            proglog::note(proglog::FOLDERS, &format!("the program of a safe copy was not shown: {why}"));
            return finished(json!({ "kind": "text", "error": why, "output": printed_in(&room.0, workdir) }), Vec::new());
        };
        if let Some(output) = made["output"].as_str().map(|text| words_out(workdir, text).into_owned()) {
            made["output"] = json!(output);
        }
        let kept = room_of(chat).join("pictures");
        let _ = fs::create_dir_all(&kept);
        let names: Vec<String> = made["shots"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        let shots: Vec<PathBuf> = names
            .iter()
            .enumerate()
            .filter_map(|(at, name)| {
                let to = kept.join(format!("{}-{}-{at}.png", self.id, SIDES[n]));
                fs::copy(room.0.join(name), &to).ok().map(|_| to)
            })
            .collect();
        #[cfg(target_os = "linux")]
        let shots: Vec<PathBuf> = match window.filter(|_| shots.is_empty()) {
            None => shots,
            Some(seen) => {
                let to = kept.join(format!("{}-{}-window.png", self.id, SIDES[n]));
                (made["kind"], made["title"], made["exit"], made["notes"]) = (json!("window"), json!(seen.title), Value::Null, json!([]));
                seen.picture.save(&to).map(|()| vec![to]).unwrap_or_default()
            }
        };
        finished(made, shots);
    }
}

fn printed_in(room: &Path, workdir: &Path) -> String {
    let bytes = fs::read(room.join("output.txt")).unwrap_or_default();
    let from = bytes.len().saturating_sub(20_000);
    words_out(workdir, &String::from_utf8_lossy(&bytes[from..])).into_owned()
}

/// End a comparison that is running. What there is by then is shown.
pub fn stop(chat: &str) {
    let Some(both) = held(chat) else { return };
    let rooms: Vec<PathBuf> = both.sides.lock().map(|sides| sides.iter().map(|side| side.room.clone()).collect()).unwrap_or_default();
    for room in rooms.iter().filter(|room| room.is_dir()) {
        let _ = fs::write(room.join("stop"), "");
    }
    let watch = both.watch.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(if rooms.is_empty() { 0 } else { 8 }));
        watch.stop_now();
    });
}

// How much of the two pictures differs, and where; or which lines of the two outputs do.
fn compare(sides: &[Side; 2]) -> Value {
    if let (Some(one), Some(two)) = (sides[0].shots.first(), sides[1].shots.first()) {
        let (Ok(one), Ok(two)) = (image::open(one), image::open(two)) else { return Value::Null };
        let (one, two) = (one.to_rgba8(), two.to_rgba8());
        if one.dimensions() != two.dimensions() {
            return json!({ "size": true });
        }
        let (mut left, mut top, mut right, mut low, mut count) = (u32::MAX, u32::MAX, 0u32, 0u32, 0u64);
        for ((x, y, a), b) in one.enumerate_pixels().zip(two.pixels()) {
            if a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 8) {
                (left, top, right, low, count) = (left.min(x), top.min(y), right.max(x), low.max(y), count + 1);
            }
        }
        let (wide, tall) = one.dimensions();
        if count == 0 {
            return json!({ "same": true });
        }
        let part = |value: u32, whole: u32| f64::from(value) / f64::from(whole.max(1));
        return json!({
            "share": count as f64 / (f64::from(wide) * f64::from(tall)),
            "box": [part(left, wide), part(top, tall), part(right + 1 - left, wide), part(low + 1 - top, tall)],
        });
    }
    let text = |side: &Side| side.made["output"].as_str().unwrap_or_default().to_string();
    let (one, two) = (text(&sides[0]), text(&sides[1]));
    if one == two && sides[0].made["exit"] == sides[1].made["exit"] && sides[0].made["error"].is_null() && sides[1].made["error"].is_null() {
        return json!({ "same": true });
    }
    let (old, new): (Vec<&str>, Vec<&str>) = (one.lines().collect(), two.lines().collect());
    if old.len().max(new.len()) > MOST_LINES {
        return Value::Null;
    }
    let lines = workspace::compare(&old, &new);
    let of = |kind: char| -> Vec<usize> {
        lines.iter().filter(|line| line.kind == kind).filter_map(|line| if kind == '-' { line.old } else { line.new }).collect()
    };
    json!({ "cut": of('-'), "add": of('+') })
}

/// Both sides as the tab shows them.
pub fn about(chat: &str) -> Value {
    let Some(both) = held(chat) else { return Value::Null };
    let Ok(sides) = both.sides.lock() else { return Value::Null };
    let real = read_info(chat).map(|info| info.real).unwrap_or_default();
    let places = [place_before(chat, &real), place(chat, &real)];
    let side = |n: usize| {
        let one = &sides[n];
        let mut made = one.made.clone();
        if one.state == "running" {
            made = json!({ "kind": "text", "output": printed_in(&one.room, &places[n]) });
        }
        if !made.is_object() {
            made = json!({});
        }
        made["state"] = json!(one.state);
        made["shots"] = json!(one.shots.len());
        made
    };
    json!({
        "id": both.id,
        "command": both.command,
        "running": !both.over.load(Ordering::Relaxed),
        "elapsed": both.began.elapsed().as_millis() as u64,
        "before": side(0),
        "after": side(1),
        "compared": both.compared.lock().map(|one| one.clone()).unwrap_or_default(),
    })
}

/// One of the pictures, as the page takes it.
pub fn picture(chat: &str, side: &str, at: usize) -> Option<String> {
    let both = held(chat)?;
    let n = SIDES.iter().position(|one| *one == side)?;
    let place = both.sides.lock().ok()?[n].shots.get(at)?.clone();
    Some(format!("data:image/png;base64,{}", util::b64(&fs::read(place).ok()?)))
}

/// How the program of a project is probably started. The user can write something else.
pub fn guess(chat: &str) -> String {
    let Some(info) = read_info(chat) else { return String::new() };
    if !info.command.is_empty() {
        return info.command;
    }
    guess_in(&place(chat, &info.real))
}

fn guess_in(folder: &Path) -> String {
    let there = |name: &str| folder.join(name).is_file();
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
    if there("package.json") {
        let made: Value = serde_json::from_str(&read("package.json")).unwrap_or_default();
        let runner = if there("pnpm-lock.yaml") {
            "pnpm run"
        } else if there("yarn.lock") {
            "yarn run"
        } else if there("bun.lock") || there("bun.lockb") {
            "bun run"
        } else {
            "npm run"
        };
        if let Some(name) = ["dev", "start", "serve", "preview"].iter().find(|name| made["scripts"][**name].is_string()) {
            return format!("{runner} {name}");
        }
    }
    if there("manage.py") {
        return String::from("python3 manage.py runserver");
    }
    if there("Cargo.toml") && (there("src/main.rs") || read("Cargo.toml").contains("[[bin]]")) {
        return String::from("cargo run");
    }
    if there("go.mod") && there("main.go") {
        return String::from("go run .");
    }
    if let Some(name) = ["index.html", "public/index.html", "dist/index.html"].iter().find(|name| there(name)) {
        return String::from(*name);
    }
    if let Some(name) = ["app.py", "main.py", "server.py", "run.py", "__main__.py"].iter().find(|name| there(name)) {
        return format!("python3 {name}");
    }
    if let Some(name) = ["index.js", "server.js", "main.js", "app.js"].iter().find(|name| there(name)) {
        return format!("node {name}");
    }
    if read("Makefile").lines().any(|line| line.starts_with("run:")) {
        return String::from("make run");
    }
    // A small project of one Python file: that one is the program.
    let scripts: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|one| one.file_name().into_string().ok())
        .filter(|name| name.ends_with(".py"))
        .collect();
    match scripts.as_slice() {
        [one] if one.chars().all(|c| c.is_alphanumeric() || "._-".contains(c)) => format!("python3 {one}"),
        _ => String::new(),
    }
}

#[cfg(test)]
pub(super) fn guessed(folder: &Path) -> String {
    guess_in(folder)
}

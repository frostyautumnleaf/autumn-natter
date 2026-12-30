//! Works on a real desktop as a model would: by the tools of computer use, by names, and it checks
//! what the list says afterwards. It moves the pointer and types, so it runs only when it is asked
//! to, on a desktop nobody uses (on GitHub, or a test desktop):
//!
//!     NATTER_DESKTOP_TEST=window,page cargo test -p autumn-natter-core --test real_desktop
//!
//! On Linux tests/desktop/linux.sh starts a desktop without a screen for it.
//!
//! `window` is a native window (tests/desktop/window.*), `page` a page in the browser of
//! NATTER_BROWSER, `mute` (Linux) the native window without a list, as games are: only its picture
//! is read; `icons` (KDE with plasmashell) right-clicks on the desktop itself; `screens` (KDE with two
//! screens) brings the window to the other one; `talk` presses the companion and its stop button
//! with the user's pointer and types into the box that opens there; `behind` (macOS, a pointer of its own) works in the window while the user is in
//! another program and their pointer rests; `ends` uses the desktop and closes everything again,
//! NATTER_DESKTOP_ENDS times, and the program has to end every time. Pictures of what went wrong go
//! to the folder NATTER_DESKTOP_OUT.

use autumn_natter_core::computer::{self, element::Kind, files, hands, machine, session};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MOD: &str = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };

fn main() {
    #[cfg(target_os = "linux")]
    autumn_natter_core::desktop::help_if_asked();
    let Some(wanted) = std::env::var("NATTER_DESKTOP_TEST").ok().filter(|v| !v.is_empty()) else {
        println!("real_desktop: skipped (it would use the pointer of this computer; NATTER_DESKTOP_TEST is not set)");
        return;
    };
    if cfg!(windows) && wanted != "once" && std::env::var_os("NATTER_DESKTOP_WATCHED").is_none() {
        std::process::exit(i32::from(!watched()));
    }
    let work = move || {
        let good = all(&wanted);
        // The last line of a run that ends as it should.
        println!("everything is closed");
        computer::leave(i32::from(!good))
    };
    // On macOS only the main thread may show windows, such as the model's pointer.
    #[cfg(target_os = "macos")]
    autumn_natter_core::computer::overlay::macos::with_main_loop(work);
    #[cfg(not(target_os = "macos"))]
    work();
}

fn all(wanted: &str) -> bool {
    if wanted == "once" {
        return once();
    }
    #[cfg(target_os = "linux")]
    autumn_natter_core::computer::access::linux::switch(true).expect("the desktop tells what its windows show");
    files::fetch("latin", || ());
    let reader = files::wait("latin", Duration::from_secs(240), || false);
    println!("recognition: {}", if reader.is_some() { "there" } else { "MISSING" });
    let mut good = reader.is_some();
    for (round, way) in std::env::var("NATTER_DESKTOP_POINTERS").unwrap_or_else(|_| "auto".into()).split(',').enumerate() {
        for name in wanted.split(',') {
            // The user types with the user's keyboard, whatever the model has.
            let way = if name == "talk" { "shared" } else { way };
            if ["talk", "ends"].contains(&name) && round > 0 {
                continue;
            }
            if name == "ends" {
                good &= ends();
                continue;
            }
            goes_on();
            println!("\n######## {name}, pointer: {way}");
            let mut desk = Desk::open(way, reader.clone());
            let mut program = start(name);
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match name {
                "mute" => mute(&mut desk),
                "behind" => behind(&mut desk),
                "carry" => carry(&mut desk),
                "talk" => talk(&mut desk),
                "screens" => screens(&mut desk),
                "icons" => icons(&mut desk),
                _ => scenario(&mut desk, name),
            }));
            desk.picture(&format!("{name}-{way}"));
            if done.is_err() {
                good = false;
                println!("######## {name}, pointer: {way}: FAILED");
            } else {
                println!("######## {name}, pointer: {way}: ok");
            }
            let _ = program.kill();
            let _ = program.wait();
            std::thread::sleep(Duration::from_millis(800));
        }
    }
    good
}

fn out() -> PathBuf {
    std::env::var_os("NATTER_DESKTOP_OUT").map_or_else(std::env::temp_dir, PathBuf::from)
}

/// The test goes on: said before and after each part.
fn goes_on() {
    let _ = std::fs::create_dir_all(out());
    // Something new each time: Windows does not count an empty file written over an empty one.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let _ = std::fs::write(out().join("goes-on.txt"), now.as_millis().to_string());
}

/// Works in a second program and watches it: when that one stands still, the log shows where.
fn watched() -> bool {
    let (mut before, mut since) = (String::new(), Instant::now());
    let mut program = Command::new(std::env::current_exe().expect("this program")).env("NATTER_DESKTOP_WATCHED", "1").spawn().expect("this program starts again");
    loop {
        match program.try_wait() {
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            how => return how.is_ok_and(|how| how.is_some_and(|how| how.success())),
        }
        let last = std::fs::read_to_string(out().join("goes-on.txt")).unwrap_or_default();
        if last != before {
            (before, since) = (last, Instant::now());
        }
        // No part takes this long; the longest is the text recognition that is fetched at first.
        if since.elapsed() > Duration::from_secs(270) {
            println!("######## the test stands still: FAILED");
            where_it_stands(program.id());
            let _ = program.kill();
            let _ = program.wait();
            return false;
        }
    }
}

/// A program that used the desktop has to end, every time. Each round is a program of its own.
fn ends() -> bool {
    let rounds: u32 = std::env::var("NATTER_DESKTOP_ENDS").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
    println!("\n######## ends, {rounds} times");
    let mut stuck = 0;
    for round in 1..=rounds {
        let since = Instant::now();
        let mut program = Command::new(std::env::current_exe().expect("this program")).env("NATTER_DESKTOP_TEST", "once").stdin(Stdio::null()).spawn().expect("this program starts again");
        let ended = loop {
            match program.try_wait() {
                Ok(Some(how)) => break how.success(),
                Ok(None) if since.elapsed() < Duration::from_secs(40) => std::thread::sleep(Duration::from_millis(50)),
                _ => {
                    println!("round {round}: it does not end");
                    where_it_stands(program.id());
                    let _ = program.kill();
                    let _ = program.wait();
                    break false;
                }
            }
        };
        goes_on();
        println!("round {round}: {} after {:?}", if ended { "ended" } else { "FAILED" }, since.elapsed());
        stuck += u32::from(!ended);
    }
    println!("######## ends: {}", if stuck == 0 { "ok".to_string() } else { format!("{stuck} of {rounds} FAILED") });
    stuck == 0
}

/// What every thread of a program that hangs is doing, where Windows' debugger is installed.
fn where_it_stands(program: u32) {
    let debugger = Path::new(r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe");
    if !debugger.exists() {
        return println!("(no debugger here)");
    }
    // It only looks, and is gone after a minute whatever happens.
    let Ok(mut looks) = Command::new(debugger).args(["-pv", "-p", &program.to_string(), "-c", "~*k 40; !locks; qd"]).stdin(Stdio::null()).spawn() else { return };
    let since = Instant::now();
    while matches!(looks.try_wait(), Ok(None)) && since.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = looks.kill();
    let _ = looks.wait();
}

/// One round: the desktop is used, everything is closed. The last line says how far it came.
fn once() -> bool {
    files::fetch("latin", || ());
    let reader = files::wait("latin", Duration::from_secs(60), || false);
    let mut desk = Desk::open("auto", reader.clone());
    let mut program = start(if std::env::var_os("NATTER_BROWSER").is_some() { "page" } else { "window" });
    let until = Instant::now() + Duration::from_secs(20);
    let mut use_it = |name: &str, args: Value| desk.session.reads(name, args).map(|op| desk.session.run(op, true));
    let mut drawn = false;
    while !drawn && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(300));
        drawn = use_it("pc_highlight", json!({"target": "Book", "text": "This one"})).is_ok_and(|answer| answer.ok);
    }
    let read = reader.is_none() || use_it("pc_list", json!({})).is_ok_and(|answer| answer.seen.contains("Gusts up to"));
    let _ = program.kill();
    let _ = program.wait();
    std::thread::sleep(Duration::from_millis(800));
    println!("once: used {drawn}, read {read}, closes");
    drop(desk);
    println!("once: desktop closed");
    drop(reader);
    println!("once: ends");
    drawn
}

fn start(name: &str) -> Child {
    let folder = std::env::var("NATTER_DESKTOP_FILES").map_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/desktop"), PathBuf::from);
    let mut call = if name == "icons" {
        // KDE's desktop with two files on it. Only in a home of its own (linux.sh): never among the user's files.
        assert!(std::env::var_os("INSIDE").is_some(), "icons: only by tests/desktop/linux.sh");
        let desktop = PathBuf::from(std::env::var("HOME").unwrap()).join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::write(desktop.join("harbour.txt"), "berth 13").unwrap();
        std::fs::write(desktop.join("ships.txt"), "Lotte").unwrap();
        let mut call = Command::new("plasmashell");
        call.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        call
    } else if !["page", "carry"].contains(&name) {
        let mut call = if cfg!(windows) {
            let mut call = Command::new("powershell");
            call.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"]).arg(folder.join("window.ps1"));
            call
        } else if cfg!(target_os = "macos") {
            // Built before, as a program with a name of its own.
            Command::new(std::env::var("NATTER_WINDOW").expect("NATTER_WINDOW: the built window.swift"))
        } else {
            let mut call = Command::new("python3");
            call.arg(folder.join("window.py")).env("NO_AT_BRIDGE", if name == "mute" { "1" } else { "0" });
            call
        };
        call.stdin(Stdio::null());
        call
    } else {
        let browser = std::env::var("NATTER_BROWSER").expect("NATTER_BROWSER");
        let page = folder.join("harbour.html");
        let page = if cfg!(windows) { format!("file:///{}", page.display().to_string().replace('\\', "/")) } else { format!("file://{}", page.display()) };
        let page = if name == "carry" { format!("{page}?busy={}", std::env::var("NATTER_BUSY").unwrap_or_else(|_| "150".into())) } else { page };
        // A new one every time: after a browser was ended by force it asks whether to bring its pages back.
        static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let own = std::env::temp_dir().join(format!("natter-browser-{}-{}", std::process::id(), STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let mut call = Command::new(&browser);
        if browser.to_lowercase().contains("firefox") {
            // A new profile greets with dialogs and pages of its own.
            let quiet = ["browser.aboutwelcome.enabled", "datareporting.policy.dataSubmissionEnabled", "browser.shell.checkDefaultBrowser"];
            let _ = std::fs::create_dir_all(&own);
            // The graphics card of a test machine is a sham: Firefox stands still when it tries it.
            let draws = "user_pref(\"gfx.webrender.software\", true);\nuser_pref(\"widget.dmabuf.enabled\", false);\n";
            let _ = std::fs::write(own.join("user.js"), quiet.map(|name| format!("user_pref(\"{name}\", false);\n")).concat() + draws);
            call.arg("--profile").arg(&own).args(["--new-instance", "--new-window"]).arg(page);
        } else {
            if std::env::var("NATTER_BROWSER_ROOT").is_ok() {
                // As root in a container Chrome only starts without a sandbox. It opens one page of our own.
                call.args(["--no-sandbox", "--password-store=basic"]);
            }
            call.arg(format!("--user-data-dir={}", own.display())).args(["--no-first-run", "--no-default-browser-check", "--disable-search-engine-choice-screen", "--window-size=900,760", "--window-position=20,20", "--new-window"]).arg(page);
        }
        call
    };
    call.spawn().unwrap_or_else(|e| panic!("{name} does not start: {e}"))
}

struct Desk {
    session: session::Session,
    out: PathBuf,
    /// What was typed at the companion.
    said: Receiver<String>,
    /// How often its stop button was pressed.
    stops: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Desk {
    fn open(way: &str, reader: Option<Arc<autumn_natter_core::computer::ocr::Reader>>) -> Desk {
        let out = PathBuf::from(std::env::var("NATTER_DESKTOP_OUT").unwrap_or_else(|_| std::env::temp_dir().display().to_string()));
        let _ = std::fs::create_dir_all(&out);
        let wishes = session::Wishes { pictures: out.clone(), ..session::Wishes::default() };
        let (to, said) = channel();
        let to = Mutex::new(to);
        let stops = Arc::new(AtomicUsize::new(0));
        let count = stops.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let wanted = machine::Wanted { pointer: hands::Pointer::named(way), wishes, reader, stop: stop.clone(), ended: Arc::new(move || println!("(the stop button, {} before)", count.fetch_add(1, Ordering::SeqCst))), said: Arc::new(move |text| to.lock().unwrap().send(text).map_err(|e| e.to_string())), overlay: true };
        let mut session = machine::real(wanted).expect("the desktop");
        println!("input: {}", session.hands_name());
        session.begin();
        Desk { session, out, said, stops, stop }
    }

    /// One call of the model. Everything is printed, so that the log says what it saw.
    fn call(&mut self, name: &str, args: Value) -> session::Answer {
        println!(">>> {name} {args}");
        let since = Instant::now();
        let answer = match self.session.reads(name, args) {
            Ok(op) => self.session.run(op, true),
            Err(problem) => session::Answer { said: problem, ..session::Answer::default() },
        };
        println!("{} {}\n{}    ({:?})", if answer.ok { "ok" } else { "NO" }, answer.said, answer.seen, (since.elapsed(), self.session.watcher.took));
        answer
    }

    /// The call has to work, and the words have to be on the desktop within a few seconds.
    fn does(&mut self, name: &str, args: Value, then: &str) {
        let answer = self.call(name, args);
        assert!(answer.ok, "{name}: {}", answer.said);
        if !then.is_empty() && !answer.seen.contains(then) {
            let waited = self.call("pc_wait", json!({"until": then, "ms": 6000}));
            assert!(waited.ok && !waited.said.to_lowercase().contains("not appear"), "after {name}: “{then}” is not there");
        }
    }

    /// The number of what is called so in the window in front or in a list that folded out of it, as
    /// a model reads it from the list.
    fn number(&self, name: &str) -> String {
        let scene = &self.session.watcher.scene;
        let near: Vec<u32> = scene.windows.iter().filter(|w| w.window.front || w.window.kind == Kind::Popup).map(|w| w.number).collect();
        let found = scene.things.iter().find(|t| near.contains(&t.window) && !t.under && t.item.name.trim() == name);
        format!("[{}]", found.unwrap_or_else(|| panic!("“{name}” is not in the list")).number)
    }

    fn picture(&mut self, name: &str) {
        // Where everything is said to be, to compare with the picture.
        let scene = &self.session.watcher.scene;
        let list: String = scene.things.iter().map(|t| format!("w{} [{}] {} {:?} {:.0},{:.0} {:.0}x{:.0}\n", t.window, t.number, t.item.role.word(), t.item.name, t.item.at.x, t.item.at.y, t.item.at.w, t.item.at.h)).collect();
        let _ = std::fs::write(self.out.join(format!("{name}.txt")), list);
        for (at, (screen, picture)) in machine::screen_pictures().into_iter().enumerate() {
            if let Ok(picture) = picture {
                let _ = picture.save(self.out.join(format!("{name}-{}.png", at + 1)));
                println!("picture of {screen}: {name}-{}.png", at + 1);
            }
        }
    }
}

/// The same in every toolkit: the names of the things are the same.
fn scenario(desk: &mut Desk, name: &str) {
    let title = if name == "window" { "Harbour window" } else { "Harbour page" };
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let list = desk.call("pc_list", json!({}));
        if list.seen.contains(title) && list.seen.contains("] Overnight (off") {
            break;
        }
        assert!(Instant::now() < until, "“{title}” does not come up");
        // It may have come up behind another window.
        if list.seen.contains(title) {
            desk.call("pc_open", json!({"program": title}));
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    desk.does("pc_objective", json!({"text": "Booking a berth"}), "");
    // Text: letters of other languages as well.
    desk.does("pc_click", json!({"target": "Vessel"}), "");
    desk.does("pc_type", json!({"text": "Möwe €7"}), "Möwe €7");
    desk.does("pc_click", json!({"target": "Overnight"}), "");
    // A list that folds out in a window of its own.
    desk.does("pc_click", json!({"target": "Berth"}), "14");
    let berth = desk.number("13");
    desk.picture(&format!("{name}-choice"));
    desk.does("pc_click", json!({"target": berth}), "");
    desk.does("pc_click", json!({"target": "Book"}), "Booked Möwe €7 at 13 overnight");
    // What stands in the box is replaced.
    desk.does("pc_click", json!({"target": "Vessel"}), "");
    desk.does("pc_type", json!({"text": "Lotte", "replace": true}), "Lotte");
    desk.does("pc_click", json!({"target": "Book"}), "Booked Lotte at 13 overnight");
    desk.does("pc_key", json!({"keys": format!("{MOD}+a")}), "");
    // A long list.
    desk.does("pc_scroll", json!({"target": "Ships", "direction": "down", "until": "Ship 42", "steps": 40}), "Ship 42");
    desk.does("pc_click", json!({"target": "Ship 42"}), "Chose Ship 42");
    // A menu.
    desk.does("pc_click", json!({"target": "Tools"}), "Clear");
    desk.does("pc_click", json!({"target": "Clear"}), "Cleared");
    // Drawn text is read from the picture.
    assert!(desk.session.watcher.scene.windows.iter().any(|w| desk.session.watcher.scene.has(w.number, "Gusts up to 38 knots")), "the drawn text was not read");
    if name == "page" {
        desk.does("pc_click", json!({"target": "Sound horn"}), "The horn sounds");
        desk.does("pc_drag", json!({"from": "Crate", "to": "Hold"}), "Crate in the hold");
    }
    // Only this window, then everything again.
    desk.does("pc_focus", json!({"window": title}), "");
    desk.does("pc_focus", json!({"window": "desktop"}), "");
    // The right button brings a menu in a text box everywhere.
    desk.does("pc_click", json!({"target": "Vessel", "button": "right"}), "Paste");
    desk.does("pc_key", json!({"keys": "escape"}), "");
    desk.does("pc_highlight", json!({"target": "Book", "text": "This one"}), "");
    // The shortcut the model is told for this desktop does what it is told to do.
    let about = autumn_natter_core::computer::about::about();
    println!("{about:?}");
    if let Some((_, keys)) = about.keys.iter().find(|(what, _)| cfg!(target_os = "linux") && name == "window" && *what == "minimize the window") {
        desk.does("pc_click", json!({"target": "Vessel"}), "");
        let answer = desk.call("pc_key", json!({"keys": keys}));
        if !answer.seen.contains("is minimized now") {
            // The way out of sight can take longer than the step.
            std::thread::sleep(Duration::from_millis(1200));
            desk.call("pc_list", json!({}));
        }
        assert!(desk.session.watcher.scene.windows.iter().any(|w| w.window.title == title && w.window.minimized), "{keys} did not minimize the window");
        // GNOME lets no program bring a window back.
        if about.name.contains("KDE") {
            desk.does("pc_open", json!({"program": title}), "Overnight");
        }
    }
}

/// A program that tells nothing: everything is read from its picture.
fn mute(desk: &mut Desk) {
    let until = Instant::now() + Duration::from_secs(30);
    while !desk.call("pc_list", json!({})).seen.contains("Overnight") {
        assert!(Instant::now() < until, "the window does not come up");
        std::thread::sleep(Duration::from_millis(700));
    }
    let ticked = desk.call("pc_click", json!({"target": "Overnight"}));
    // The empty box can have been read as a "0", which is gone then, and the mark as a letter.
    let seen = format!("{} {}", ticked.said, ticked.seen);
    assert!(ticked.ok && (seen.contains("the picture did") || seen.contains("gone:") || seen.contains("+ seen")), "{seen}");
    desk.does("pc_click", json!({"target": "Book"}), "at 12 overnight");
    desk.does("pc_scroll", json!({"target": "Ship 3", "direction": "down", "until": "Ship 42", "steps": 40}), "Ship 42");
    desk.does("pc_click", json!({"target": "Ship 42"}), "Chose Ship 42");
    desk.does("pc_click", json!({"target": "Tools"}), "Clear");
    desk.does("pc_click", json!({"target": "Clear"}), "Cleared");
}

/// A window goes to the other screen, carried by its title bar and with the shortcut the model is
/// told, and the model hears where it is. Needs two screens and title bars of the desktop (KDE).
fn screens(desk: &mut Desk) {
    let until = Instant::now() + Duration::from_secs(60);
    while !desk.call("pc_list", json!({})).seen.contains("] Overnight (off") {
        assert!(Instant::now() < until, "the window does not come up");
        std::thread::sleep(Duration::from_millis(1500));
    }
    let place = |desk: &Desk| {
        let scene = &desk.session.watcher.scene;
        let frame = scene.windows.iter().find(|w| w.window.title == "Harbour window").expect("the window").window.frame;
        let on = scene.screens.iter().find(|s| s.area.has(frame.middle().0, frame.middle().1)).expect("it is on a screen").clone();
        (frame, on)
    };
    let (frame, first) = place(desk);
    let other = desk.session.watcher.scene.screens.iter().find(|s| s.number != first.number).expect("a second screen").number;
    desk.call("pc_screen", json!({"screen": first.number}));
    let (x, y) = first.area.thousandth(frame.middle().0, frame.y + 12.0);
    let refused = desk.call("pc_drag", json!({"from": {"x": x, "y": y}, "to": {"x": -260.4, "y": y}}));
    assert!(!refused.ok && refused.said.contains(&format!("{{\"screen\": {other}, ")), "{}", refused.said);
    let went = desk.call("pc_drag", json!({"from": {"x": x, "y": y}, "to": {"screen": other, "x": 500, "y": 100}}));
    assert!(went.said.contains(&format!("on screen {other}. You work on screen {other} now.")), "{}", went.said);
    let told = |desk: &mut Desk, answer: &session::Answer, number: usize| {
        let words = format!("is on screen {number} now");
        let until = Instant::now() + Duration::from_secs(4);
        let mut heard = answer.seen.contains(&words);
        while !heard && Instant::now() < until {
            heard = desk.call("pc_wait", json!({"ms": 300})).seen.contains(&words);
        }
        assert!(heard && place(desk).1.number == number, "the window is not on screen {number}");
    };
    told(desk, &went, other);
    let about = autumn_natter_core::computer::about::about();
    let keys = &about.keys.iter().find(|(what, _)| *what == "move it to the next screen").expect("KDE has a shortcut for it").1;
    let back = desk.call("pc_key", json!({"keys": keys}));
    told(desk, &back, first.number);
}

/// The stop button at the companion is pressed as the user does it. The model works again after it.
fn stops(desk: &mut Desk, when: &str) {
    let before = desk.stops.load(Ordering::SeqCst);
    desk.session.try_stop().unwrap_or_else(|why| panic!("{when}: {why}"));
    let until = Instant::now() + Duration::from_secs(3);
    while desk.stops.load(Ordering::SeqCst) == before {
        assert!(Instant::now() < until, "the stop button {when} did nothing");
        std::thread::sleep(Duration::from_millis(30));
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(desk.stops.load(Ordering::SeqCst), before + 1, "once is once");
    assert!(desk.call("pc_move", json!({"x": 500, "y": 500})).said.contains("Stopped by the user"), "the model goes on");
    desk.stop.store(false, Ordering::SeqCst);
}

/// The box at the companion gets what is typed there, with letters of other languages, and the
/// window that had the keyboard before gets it back.
fn talk(desk: &mut Desk) {
    let until = Instant::now() + Duration::from_secs(60);
    while !desk.call("pc_list", json!({})).seen.contains("] Overnight (off") {
        assert!(Instant::now() < until, "the window does not come up");
        std::thread::sleep(Duration::from_millis(1500));
    }
    desk.does("pc_click", json!({"target": "Vessel"}), "");
    desk.does("pc_type", json!({"text": "Lotte"}), "Lotte");
    desk.does("pc_note", json!({"text": "Which berth shall I take?"}), "");
    let until = Instant::now() + Duration::from_secs(10);
    while desk.session.companion().is_none() {
        assert!(Instant::now() < until, "the companion cannot be pressed: {:?}", desk.session.stage_problem());
        std::thread::sleep(Duration::from_millis(100));
    }
    desk.picture("talk-asks");
    stops(desk, "at rest");
    desk.session.try_box("Möwe an 13").unwrap_or_else(|why| panic!("{why}"));
    let said = desk.said.recv_timeout(Duration::from_secs(8));
    println!("typed at the companion: {said:?}");
    assert_eq!(said.as_deref(), Ok("Möwe an 13"));
    // Opened once more, for the picture, and closed again.
    desk.session.open_box();
    std::thread::sleep(Duration::from_millis(1200));
    assert!(desk.session.types(), "the box did not stay open");
    desk.picture("talk-open");
    stops(desk, "beside the open box");
    desk.session.open_box();
    std::thread::sleep(Duration::from_millis(1200));
    let list = desk.call("pc_list", json!({}));
    assert!(list.seen.contains("Lotte") && !list.seen.contains("Möwe an"), "the letters went to the window as well");
    desk.does("pc_type", json!({"text": " II"}), "Lotte II");
}

/// The desktop of KDE itself: a right click brings the menu of a file, and beside the files that of
/// the desktop, which no finger ever brings, however long it stays down.
fn icons(desk: &mut Desk) {
    let until = Instant::now() + Duration::from_secs(60);
    while !desk.call("pc_list", json!({})).seen.contains("] harbour.txt") {
        assert!(Instant::now() < until, "the files of the desktop do not come up");
        std::thread::sleep(Duration::from_millis(1500));
    }
    desk.does("pc_click", json!({"target": "harbour.txt", "button": "right"}), "Rename");
    desk.picture("icons-file");
    desk.does("pc_key", json!({"keys": "escape"}), "");
    desk.does("pc_click", json!({"x": 500, "y": 600, "button": "right"}), "Wallpaper");
    desk.picture("icons-blank");
    desk.does("pc_key", json!({"keys": "escape"}), "");
    // The menu can be used, not only seen: the pointer that was borrowed is back where it was by then.
    desk.does("pc_click", json!({"target": "harbour.txt", "button": "right"}), "Rename");
    desk.does("pc_click", json!({"target": "Rename"}), "");
    desk.does("pc_type", json!({"text": "pier"}), "");
    desk.does("pc_key", json!({"keys": "enter"}), "pier.txt");
}

/// Something is carried in a web page that is busy with other things: it has to arrive.
fn carry(desk: &mut Desk) {
    let until = Instant::now() + Duration::from_secs(40);
    while !desk.call("pc_list", json!({})).seen.contains("Hold") {
        assert!(Instant::now() < until, "the page does not come up");
        std::thread::sleep(Duration::from_millis(700));
    }
    // Not more often: the guard against going in circles stops who repeats the same steps.
    let mut arrived = 0;
    for _ in 0..6 {
        desk.call("pc_click", json!({"target": "Book"}));
        let answer = desk.call("pc_drag", json!({"from": "Crate", "to": "Hold"}));
        assert!(answer.ok, "{}", answer.said);
        arrived += i32::from(answer.seen.contains("Crate in the hold") || desk.call("pc_wait", json!({"until": "Crate in the hold", "ms": 1500})).ok);
    }
    println!("carried: {arrived} of 6 arrived");
    // One may be lost on a computer that is itself out of breath.
    assert!(arrived >= 5);
}

/// The user is in another program: that one stays in front, gets no letter, and the pointer rests.
#[cfg(target_os = "macos")]
fn behind(desk: &mut Desk) {
    use autumn_natter_core::computer::desk::macos::pointer;
    let up = |desk: &mut Desk, words: &str| {
        let until = Instant::now() + Duration::from_secs(20);
        while !desk.call("pc_list", json!({})).seen.contains(words) {
            assert!(Instant::now() < until, "“{words}” does not come up");
            std::thread::sleep(Duration::from_millis(700));
        }
    };
    up(desk, "Overnight");
    let mut front = Command::new(std::env::var("NATTER_WINDOW").unwrap()).arg("aside").stdin(Stdio::null()).spawn().unwrap();
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        up(desk, "Notes");
        let before = pointer();
        desk.does("pc_click", json!({"target": "Overnight"}), "");
        desk.does("pc_click", json!({"target": "Vessel"}), "");
        desk.does("pc_type", json!({"text": "Möwe €7"}), "Möwe €7");
        desk.does("pc_click", json!({"target": "Book"}), "Booked Möwe €7 at 12 overnight");
        desk.does("pc_scroll", json!({"target": "Ships", "direction": "down", "until": "Ship 42", "steps": 40}), "Ship 42");
        assert_eq!(before, pointer(), "the user's pointer was moved");
        let scene = &desk.session.watcher.scene;
        let front = scene.front().map(|w| w.window.title.clone());
        let notes = scene.things.iter().find(|t| t.item.name == "Notes").and_then(|t| t.item.value.clone());
        assert_eq!((front.as_deref(), notes.as_deref()), (Some("Front window"), None));
    }));
    let _ = front.kill();
    let _ = front.wait();
    if let Err(problem) = done {
        std::panic::resume_unwind(problem);
    }
}

#[cfg(not(target_os = "macos"))]
fn behind(_: &mut Desk) {}

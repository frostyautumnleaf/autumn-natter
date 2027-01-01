//! With the real Xvfb, where there is one, and a window program that is this test itself.

use super::*;
use serde_json::json;
use x11rb::protocol::Event;

const WINDOW_TEST: &str = "virtualscreen::system::tests::a_program_is_seen_and_used";
const BESIDE: &str = "NATTER_SCREEN_WINDOW";

/// A window that says what it is told, and turns from white to red when it is clicked.
fn window_program(title: &str) {
    let (link, screen) = x11rb::connect(None).expect("the key of the screen lets it in");
    let screen = &link.setup().roots[screen];
    let window = link.generate_id().unwrap();
    let hears = xproto::EventMask::BUTTON_PRESS | xproto::EventMask::BUTTON_RELEASE | xproto::EventMask::KEY_PRESS | xproto::EventMask::KEY_RELEASE | xproto::EventMask::EXPOSURE;
    let look = xproto::CreateWindowAux::new().background_pixel(0xffffff).event_mask(hears);
    link.create_window(x11rb::COPY_DEPTH_FROM_PARENT, window, screen.root, 0, 0, 640, 360, 0, xproto::WindowClass::INPUT_OUTPUT, 0, &look).unwrap();
    link.change_property8(xproto::PropMode::REPLACE, window, xproto::AtomEnum::WM_NAME, xproto::AtomEnum::STRING, title.as_bytes()).unwrap();
    link.map_window(window).unwrap();
    link.flush().unwrap();
    println!("\nREADY in {}", std::env::current_dir().unwrap().display());
    // Loads behind a first picture, as a game does. The number is for how many seconds.
    if let Some(seconds) = title.strip_prefix("Loads ") {
        let until = Instant::now() + Duration::from_secs(seconds.parse().unwrap());
        while Instant::now() < until {
            std::hint::spin_loop();
        }
        link.change_window_attributes(window, &xproto::ChangeWindowAttributesAux::new().background_pixel(0x00ff00)).unwrap();
        link.clear_area(false, window, 0, 0, 0, 0).unwrap();
        link.flush().unwrap();
    }
    let mut text = String::new();
    while let Ok(event) = link.wait_for_event() {
        match event {
            Event::ButtonPress(at) => {
                println!("down {} at {} {}", at.detail, at.event_x, at.event_y);
                link.change_window_attributes(window, &xproto::ChangeWindowAttributesAux::new().background_pixel(0xff0000)).unwrap();
                link.clear_area(false, window, 0, 0, 0, 0).unwrap();
                link.flush().unwrap();
            }
            Event::ButtonRelease(at) => println!("up {} at {} {}", at.detail, at.event_x, at.event_y),
            Event::KeyPress(key) => {
                let syms = link.get_keyboard_mapping(key.detail, 1).unwrap().reply().unwrap().keysyms;
                let sym = syms[usize::from(u16::from(key.state) & 1 == 1 && syms.len() > 1 && syms[1] != 0)];
                match sym {
                    0xff0d => {
                        println!("line: {text}");
                        text.clear();
                    }
                    0x20..=0xff => text.push(char::from_u32(sym).unwrap()),
                    0x0100_0000.. => text.push(char::from_u32(sym & 0xff_ffff).unwrap()),
                    0xffe1 => {}
                    other => println!("key {other:x} with {}", u16::from(key.state)),
                }
                if text == "quit" {
                    println!("bye");
                    std::process::exit(3);
                }
            }
            Event::KeyRelease(key) if text.ends_with('w') => println!("released {}", key.detail),
            _ => {}
        }
    }
}

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("uidata/virtual-screen-tests").join(name);
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).unwrap();
        Place(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn call(chat: &str, place: &Place, jailed: bool, args: Value) -> Opening {
    call_for(chat, place, jailed, args, Duration::from_secs(600))
}

fn call_for(chat: &str, place: &Place, jailed: bool, args: Value, idle: Duration) -> Opening {
    let watch = Watch::new(Duration::from_secs(60));
    let around = Around { chat, workdir: &place.0, sees: true, jailed, access: Default::default(), watch: &watch };
    let made = run_for(&args, &super::super::steps_of(&args).unwrap(), &around, idle);
    println!("{} ms for {}", watch.elapsed().as_millis(), super::super::words(&args.to_string()).replace('\n', " / "));
    made
}

fn dot(made: &Opening, x: u32, y: u32) -> [u8; 3] {
    let data = made.pictures[0].data.strip_prefix("data:image/png;base64,").unwrap();
    image::load_from_memory(&util::b64_of(data).unwrap()).unwrap().to_rgb8().get_pixel(x, y).0
}

fn absent() -> bool {
    let absent = super::super::problem();
    if let Some(why) = &absent {
        assert!(std::env::var_os("CI").is_none(), "the checks of every change need it: {why}");
        println!("not tested: {why}");
    }
    absent.is_some()
}

fn server_of(chat: &str) -> (u32, PathBuf, PathBuf) {
    let Some(Slot::Open(screen)) = slots().get(chat).map(|one| match one { Slot::Open(one) => Slot::Open(one.clone()), Slot::Idle => Slot::Idle }) else { panic!("no screen") };
    let screen = screen.lock().unwrap();
    (screen.server.id(), screen.folder.0.clone(), PathBuf::from(format!("/tmp/.X11-unix/X{}", screen.display)))
}

fn within(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn a_program_is_seen_and_used() {
    if let Ok(title) = std::env::var(BESIDE) {
        return window_program(&title);
    }
    if absent() {
        return;
    }
    // The end of an engine in another test closes every screen.
    let _turn = crate::config::test_turn();
    std::thread::scope(|both| {
        both.spawn(|| used_from_start_to_end(false));
        both.spawn(|| used_from_start_to_end(true));
    });
}

fn used_from_start_to_end(jailed: bool) {
    let me = std::env::current_exe().unwrap();
    if jailed && tools::jail_check().is_err() {
        println!("not tested in the sandbox, which this computer does not have");
        return;
    }
    let place = Place::new(if jailed { "jailed" } else { "open" });
    let chat = if jailed { "screen-test-jailed" } else { "screen-test-open" };
    // The sandbox shows a command only the working directory.
    std::fs::copy(&me, place.0.join("window")).unwrap();
    let program = |title: &str| format!("{BESIDE}='{title}' ./window --exact {WINDOW_TEST} --nocapture");

    let nothing = call(chat, &place, jailed, json!({ "steps": [{ "do": "click", "x": 5, "y": 5 }] }));
    assert!(!nothing.report.ok && nothing.report.output.contains("Start a program"), "{}", nothing.report.output);

    let first = call(chat, &place, jailed, json!({ "command": program("First"), "wait_ms": 100 }));
    let said = &first.report.output;
    assert!(first.report.ok && said.contains("runs. It printed:") && said.contains("READY in"), "{said}");
    assert!(said.contains("“First”, x 0 to 500, y 0 to 500"), "{said}");
    assert_eq!((dot(&first, 100, 100), dot(&first, 1000, 600)), ([255, 255, 255], [0, 0, 0]));

    // A click lands where the picture says, and what it changed is seen.
    let used = call(chat, &place, jailed, json!({ "wait_ms": 200, "steps": [
        { "do": "click", "x": 250, "y": 250 },
        { "do": "type", "text": "Grüße, Ж&9 \"A\"\n" },
        { "do": "press", "keys": "ctrl+left f5" },
        { "do": "drag", "x": 100, "y": 100, "to_x": 400, "to_y": 200 },
        { "do": "scroll", "x": 50, "y": 50, "amount": -2 },
        { "do": "right_click", "x": 10, "y": 20 }
    ] }));
    let said = &used.report.output;
    for part in ["down 1 at 320 180", "line: Grüße, Ж&9 \"A\"", "key ff51 with 4", "key ffc2 with 0", "down 1 at 128 72", "up 1 at 512 144", "down 4 at 64 36", "down 3 at 13 14"] {
        assert!(said.contains(part), "{part} is missing in {said}");
    }
    assert!(used.report.ok && !said.contains("READY"), "only what is new: {said}");
    assert_eq!(dot(&used, 100, 100), [255, 0, 0]);

    // A second program is on top and has the keyboard, and the first one takes it back with a click.
    let second = call(chat, &place, jailed, json!({ "command": program("Second"), "steps": [{ "do": "type", "text": "two\n" }], "picture": false }));
    let said = &second.report.output;
    assert!(second.pictures.is_empty() && said.contains("Program 2"), "{said}");
    assert!(said.find("“Second”") < said.find("“First”") && said.contains("line: two"), "{said}");
    let quits = call(chat, &place, jailed, json!({ "steps": [{ "do": "hold", "keys": "w", "ms": 300 }, { "do": "press", "keys": "enter" }, { "do": "type", "text": "quit" }, { "do": "wait", "ms": 600 }] }));
    let said = &quits.report.output;
    assert!(said.contains("released") && said.contains("bye\n(exit code 3)") && said.contains("Program 2") && said.contains("ended after"), "{said}");
    assert!(said.contains("“First”") && !said.contains("“Second”"), "{said}");
    let back = call(chat, &place, jailed, json!({ "steps": [{ "do": "type", "text": "one\n" }] }));
    assert!(back.report.output.contains("line: one"), "the window that is left has the keyboard: {}", back.report.output);

    if jailed {
        // The sandbox has no graphics card in it unless the call asks for one.
        let held = |gpu: bool| call(chat, &place, true, json!({ "command": "ls /dev", "gpu": gpu, "picture": false, "wait_ms": 0 })).report.output;
        assert!(!held(false).contains("nvidia") && !held(false).contains("dri"));
        assert_eq!(held(true).contains("nvidiactl"), nvidia());
    }

    // The picture is that of the program and not the one it loads behind, and a long wait is told.
    let loaded = call(chat, &place, jailed, json!({ "command": program("Loads 3"), "close": true, "wait_ms": 0 }));
    assert_eq!(dot(&loaded, 100, 100), [0, 255, 0], "{}", loaded.report.output);
    assert!(!loaded.report.output.contains("still loading"), "{}", loaded.report.output);
    let loads = call(chat, &place, jailed, json!({ "command": program("Loads 30"), "close": true, "wait_ms": 0 }));
    assert_eq!(dot(&loads, 100, 100), [255, 255, 255]);
    assert!(loads.report.ok && loads.report.output.contains("still loading"), "{}", loads.report.output);

    // Everything goes with the screen.
    let (server, folder, socket) = server_of(chat);
    assert!(folder.exists() && socket.exists());
    let closed = call(chat, &place, jailed, json!({ "close": true }));
    assert!(closed.report.ok && closed.report.output.contains("are closed"));
    assert!(!folder.exists() && !socket.exists() && !Path::new(&format!("/proc/{server}")).exists());
    assert!(call(chat, &place, jailed, json!({ "close": true })).report.output.contains("No virtual screen"));
    let left: Vec<_> = std::fs::read_dir(&place.0).unwrap().flatten().map(|one| one.file_name()).filter(|one| one != "window" && one != "tmp").collect();
    assert!(left.is_empty(), "{left:?}");
    if jailed {
        // The sandbox hangs the socket into this folder, which stays behind empty.
        let _ = std::fs::remove_dir(place.0.join("tmp/.X11-unix"));
        assert_eq!(std::fs::read_dir(place.0.join("tmp")).unwrap().count(), 0, "nothing of the screen is left in the working directory");
    }
}

#[test]
fn a_program_that_fails_is_told_and_a_screen_nobody_uses_goes() {
    if absent() {
        return;
    }
    let _turn = crate::config::test_turn();
    let place = Place::new("fails");
    let chat = "screen-test-fails";
    let failed = call(chat, &place, false, json!({ "command": "echo no such level >&2; exit 4", "width": 640, "height": 480, "steps": [{ "do": "press", "keys": "enter" }] }));
    let said = &failed.report.output;
    assert!(!failed.report.ok && said.contains("no such level") && said.contains("(exit code 4)") && said.contains("no step was done"), "{said}");
    assert!(said.contains("No window is open"), "{said}");
    // Nothing of the desktop of the user is named to a program.
    let told = call(chat, &place, false, json!({ "command": "echo \"$DISPLAY|${WAYLAND_DISPLAY-none}|$XDG_RUNTIME_DIR|$DBUS_SESSION_BUS_ADDRESS\"", "width": 800 }));
    let (_, folder, socket) = server_of(chat);
    let number = socket.display().to_string().replace("/tmp/.X11-unix/X", ":");
    assert!(told.report.output.contains(&format!("{number}|none|{0}|unix:path={0}/none", folder.display())), "{}", told.report.output);
    assert!(told.report.output.contains("stays 640 by 480"), "{}", told.report.output);
    // Drawn by the processor unless the card is asked for, and told when that says nothing.
    let drawn = |gpu: bool| {
        let args = json!({ "command": "echo \"[$LIBGL_ALWAYS_SOFTWARE|${VK_DRIVER_FILES:+one driver}|$__GLX_VENDOR_LIBRARY_NAME]\"", "gpu": gpu, "wait_ms": 0 });
        call(chat, &place, false, args).report.output
    };
    let (usual, card) = (drawn(false), drawn(true));
    assert!(usual.contains("[1|one driver|mesa]") && !usual.contains("NVIDIA"), "{usual}");
    assert!(if nvidia() { card.contains("[||nvidia]") && !card.contains("Only NVIDIA") } else { card.contains("[||]") && card.contains("Only NVIDIA") }, "{card}");
    let idle = call(chat, &place, false, json!({ "gpu": true, "wait_ms": 0 }));
    assert!(idle.report.output.contains("gpu counts only"), "{}", idle.report.output);
    // Closed from outside, as when the chat is deleted.
    end(chat);
    assert!(within(5, || !folder.exists() && !socket.exists()));

    let begun = call_for(chat, &place, false, json!({ "command": "sleep 300", "close": true, "wait_ms": 0, "steps": [] }), Duration::from_millis(300));
    assert!(begun.report.output.contains("sleep 300) runs"), "{}", begun.report.output);
    assert!(within(10, || matches!(slots().get(chat), Some(Slot::Idle))), "nobody uses it");
    let late = call(chat, &place, false, json!({}));
    assert!(!late.report.ok && late.report.output.contains("had been closed"), "{}", late.report.output);

    // A server that is gone is told, and the next program gets a new one.
    assert!(call(chat, &place, false, json!({ "command": "true", "wait_ms": 0 })).report.ok);
    let (server, ..) = server_of(chat);
    // SAFETY: the server was started by this test and is still held.
    unsafe { libc::kill(server as i32, libc::SIGKILL) };
    std::thread::sleep(Duration::from_millis(200));
    let gone = call(chat, &place, false, json!({}));
    assert!(!gone.report.ok && gone.report.output.contains("has ended by itself"), "{}", gone.report.output);
    assert!(call(chat, &place, false, json!({ "command": "true", "wait_ms": 0 })).report.ok);
    end_all();
    assert!(slots().get(chat).is_none());
}

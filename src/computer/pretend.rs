//! A desktop for the tests: two screens, a program with a text box and a button, and one with a
//! picture. No test reaches the desktop of whoever runs it.

use super::element::{Element, Kind, Role, States, Told, Window};
use super::geometry::{Rect, Screen};
use super::hands::{Button, Hands};
use super::machine::Wanted;
use super::overlay::{Overlay, Sheet, Typed};
use super::session::{Host, Session};
use super::stage::Stage;
use super::watch::{Eyes, Watcher};
use image::RgbaImage;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct World {
    pub at: (f64, f64),
    pub typed: String,
    pub in_box: bool,
    pub saved: String,
    pub opened: bool,
    pub presses: usize,
    pub keys: Vec<String>,
    /// Icons lie on the first screen, behind the windows.
    pub icons: bool,
}

pub type Shared = Arc<Mutex<World>>;

const BOX: Rect = Rect { x: 120.0, y: 200.0, w: 400.0, h: 30.0 };
const SAVE: Rect = Rect { x: 120.0, y: 250.0, w: 90.0, h: 32.0 };

struct Sight(Shared);

fn window(key: &str, app: &str, title: &str, frame: Rect, front: bool) -> Window {
    Window { key: key.into(), app: app.into(), app_id: app.to_lowercase(), title: title.into(), pid: key.len() as u32 + 100, frame, inside: frame, front, ..Window::default() }
}

fn element(key: &str, role: Role, name: &str, at: Rect) -> Element {
    Element { key: key.into(), parent: None, role, name: name.into(), at, ..Element::default() }
}

impl Eyes for Sight {
    fn screens(&mut self) -> Result<Vec<Screen>, String> {
        let screen = |number, x, w, h, main| Screen { number, name: format!("P-{number}"), area: Rect::new(x, 0.0, w, h), scale: 1.0, main };
        Ok(vec![screen(1, 0.0, 1280.0, 800.0, true), screen(2, 1280.0, 1920.0, 1080.0, false)])
    }
    fn windows(&mut self) -> Result<Vec<Window>, String> {
        let world = self.0.lock().unwrap();
        let mut all = vec![window("notes", "Notes", "Untitled", Rect::new(100.0, 100.0, 600.0, 400.0), true), window("maps", "Maps", "Harbour", Rect::new(1400.0, 100.0, 800.0, 600.0), false)];
        if world.opened {
            all[0].front = false;
            all.insert(0, window("clock", "Clock", "Clock", Rect::new(200.0, 500.0, 300.0, 200.0), true));
        }
        if world.icons {
            all.push(Window { kind: Kind::Back, ..window("back", "plasmashell", "Desktop @ QRect(0,0 1280x800)", Rect::new(0.0, 0.0, 1280.0, 800.0), false) });
        }
        Ok(all)
    }
    fn read(&mut self, windows: &[Window]) -> Vec<Told> {
        let world = self.0.lock().unwrap();
        let of = |w: &Window| match w.key.as_str() {
            "notes" => {
                let mut text = element("box", Role::TextBox, "Note", BOX);
                text.value = Some(world.typed.clone());
                text.states = States { focused: world.in_box, focusable: true, ..States::default() };
                let label = if world.saved.is_empty() { String::from("Nothing saved yet") } else { format!("Saved: {}", world.saved) };
                vec![text, element("save", Role::Button, "Save", SAVE), element("label", Role::Text, &label, Rect::new(120.0, 300.0, 300.0, 20.0))]
            }
            "maps" => vec![element("map", Role::Canvas, "Map", Rect::new(1420.0, 150.0, 760.0, 500.0))],
            // As KDE tells them: an area with its name written below it, and one for every empty place.
            "back" => {
                let mut all = Vec::new();
                for (n, (name, x)) in [("nat.txt", 900.0), ("docs", 1000.0), ("undefined", 1100.0), ("under.txt", 300.0)].into_iter().enumerate() {
                    let parent = all.len();
                    all.push(element(&format!("icon{n}"), Role::Canvas, name, Rect::new(x, 300.0, 96.0, 86.0)));
                    if name != "undefined" {
                        all.push(Element { parent: Some(parent), ..element(&format!("label{n}"), Role::Text, &name.replace('.', ".\u{200B}"), Rect::new(x + 6.0, 360.0, 84.0, 18.0)) });
                    }
                }
                all
            }
            _ => vec![
                element("time", Role::Text, "Half past nine", Rect::new(220.0, 560.0, 120.0, 20.0)),
                element("one", Role::Button, "1", Rect::new(220.0, 600.0, 30.0, 30.0)),
                element("many", Role::Button, "900", Rect::new(260.0, 600.0, 30.0, 30.0)),
            ],
        };
        windows.iter().map(|w| Told { elements: of(w), ..Told::default() }).collect()
    }
    fn picture(&mut self, screen: &Screen) -> Result<RgbaImage, String> {
        Ok(RgbaImage::from_pixel(screen.area.w as u32, screen.area.h as u32, image::Rgba([90, 120, 80, 255])))
    }
    fn still(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(1))
    }
}

struct Fingers(Shared);

impl Hands for Fingers {
    fn name(&self) -> &'static str {
        "pretend"
    }
    fn own_pointer(&self) -> bool {
        true
    }
    fn go(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.0.lock().unwrap().at = (x, y);
        Ok(())
    }
    fn press(&mut self, _: Button, _: bool) -> Result<(), String> {
        let mut world = self.0.lock().unwrap();
        world.presses += 1;
        world.in_box = BOX.has(world.at.0, world.at.1);
        // The second press of a double click on an icon.
        if world.icons && Rect::new(900.0, 300.0, 96.0, 86.0).has(world.at.0, world.at.1) && world.presses % 2 == 0 {
            world.opened = true;
        }
        if SAVE.has(world.at.0, world.at.1) {
            world.saved = world.typed.clone();
        }
        Ok(())
    }
    fn release(&mut self, _: Button) -> Result<(), String> {
        Ok(())
    }
    fn wheel(&mut self, _: i32, _: i32) -> Result<(), String> {
        Ok(())
    }
    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        if down {
            self.0.lock().unwrap().keys.push(name.into());
        }
        Ok(())
    }
    fn text(&mut self, text: &str) -> Result<(), String> {
        let mut world = self.0.lock().unwrap();
        if world.in_box {
            world.typed.push_str(text);
        }
        Ok(())
    }
}

struct Desk(Shared);

impl Host for Desk {
    fn open(&mut self, name: &str) -> Result<String, String> {
        if name.eq_ignore_ascii_case("list.txt") {
            self.0.lock().unwrap().opened = true;
            return Ok("Opened “list.txt”".into());
        }
        if !name.eq_ignore_ascii_case("clock") {
            return Err(format!("No program called “{name}” is installed."));
        }
        self.0.lock().unwrap().opened = true;
        Ok("Started Clock".into())
    }
    fn on_desktop(&mut self) -> Vec<String> {
        if self.0.lock().unwrap().icons { vec!["nat.txt".into(), "under.txt".into()] } else { vec!["list.txt".into(), "docs".into()] }
    }
    fn raise(&mut self, _: &Window) -> bool {
        false
    }
}

/// What lies over the desktop now, by its number.
pub type Sheets = Arc<Mutex<std::collections::HashMap<u64, Rect>>>;

/// The tests of the engine that need something to draw on switch it on for as long as they run.
pub static STAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the user types into the box at the companion, once it is open.
pub static TYPED: Mutex<Vec<Typed>> = Mutex::new(Vec::new());

/// What the user presses of what lies over the desktop that the engine opened last, by its number.
/// Those of the tests before may still be there, and must not take it.
pub static PRESSED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static OPENED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `open`: the number of the box, while it is there.
/// The last: how many the engine had opened with it; none for those of the tests here.
struct Glass(Sheets, Option<u64>, Option<u64>);

impl Overlay for Glass {
    fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
        self.0.lock().unwrap().insert(sheet.key, sheet.place);
        if sheet.keys {
            self.1 = Some(sheet.key);
        }
        Ok(())
    }
    fn remove(&mut self, key: u64) {
        self.0.lock().unwrap().remove(&key);
        self.1 = self.1.filter(|open| *open != key);
    }
    fn flush(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn pressed(&mut self) -> Vec<u64> {
        let last = self.2.is_some_and(|number| number == OPENED.load(std::sync::atomic::Ordering::SeqCst));
        if last { std::mem::take(&mut *PRESSED.lock().unwrap()) } else { Vec::new() }
    }
    fn types(&self) -> bool {
        true
    }
    fn typed(&mut self) -> Vec<Typed> {
        self.1.map(|_| std::mem::take(&mut *TYPED.lock().unwrap())).unwrap_or_default()
    }
}

/// The same desktop with something to draw on over it, and no companion.
pub fn with_stage(wanted: Wanted) -> Result<(Session, Shared, Sheets), String> {
    let (world, sheets) = (Shared::default(), Sheets::default());
    let mut sight = Sight(world.clone());
    let (glass, screens) = (Glass(sheets.clone(), None, wanted.overlay.then(|| OPENED.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1)), sight.screens()?);
    let (stop, ended) = (wanted.stop.clone(), wanted.ended.clone());
    let stopped = move || {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        ended();
    };
    let stage = Stage::open(move || Ok(Box::new(glass)), wanted.wishes.taste.clone(), screens, stopped, wanted.said.clone())?;
    stage.watch_corners();
    let watcher = Watcher::new(Box::new(sight), None, |_| false);
    let mut session = Session::new(watcher, Box::new(Fingers(world.clone())), Box::new(Desk(world.clone())), Some(stage), wanted.wishes, wanted.stop);
    session.wake()?;
    Ok((session, world, sheets))
}

pub fn session(wanted: Wanted) -> Result<(Session, Shared), String> {
    let world = Shared::default();
    let watcher = Watcher::new(Box::new(Sight(world.clone())), None, |_| false);
    let mut session = Session::new(watcher, Box::new(Fingers(world.clone())), Box::new(Desk(world.clone())), None, wanted.wishes, wanted.stop);
    session.wake()?;
    Ok((session, world))
}

mod tests {
    use super::*;
    use crate::computer::session::Wishes;
    use crate::computer::stage::Taste;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn new(pixels: bool) -> (Session, Shared) {
        let wishes = Wishes { pixels, ..Wishes::default() };
        session(Wanted { pointer: super::super::hands::Pointer::Own, wishes, reader: None, stop: Arc::new(AtomicBool::new(false)), ended: Arc::new(|| {}), said: Arc::new(|_| Ok(())), overlay: false }).unwrap()
    }

    /// A step of the model never falls into the box in which the user types.
    #[test]
    fn a_step_waits_while_the_user_types_and_is_dropped_when_they_wrote() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let (taken, stop) = (sent.clone(), Arc::new(AtomicBool::new(false)));
        let said = move |text: String| {
            taken.lock().unwrap().push(text);
            Ok(())
        };
        let wanted = Wanted { pointer: super::super::hands::Pointer::Own, wishes: Wishes::default(), reader: None, stop: stop.clone(), ended: Arc::new(|| {}), said: Arc::new(said), overlay: false };
        let (mut session, world, sheets) = with_stage(wanted).unwrap();
        session.begin();
        let until = |what: &str, there: &dyn Fn() -> bool| {
            let since = Instant::now();
            while !there() {
                assert!(since.elapsed() < Duration::from_secs(8), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let count = || sheets.lock().unwrap().len();
        until("the companion", &|| session.companion().is_some());
        let before = count();
        session.open_box();
        until("the box and its button", &|| session.types() && count() >= before + 2);
        // Words of the model do not need the keyboard; a click would take it from the user.
        assert!(call(&mut session, "pc_note", json!({ "text": "Take your time" })).0);
        let presses = world.lock().unwrap().presses;
        let other = stop.clone();
        let stops = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            other.store(true, Ordering::Relaxed);
        });
        let (did, why) = call(&mut session, "pc_click", json!({ "target": "Save" }));
        assert!(!did && why.contains("Stopped by the user"), "{why}");
        stops.join().unwrap();
        stop.store(false, Ordering::Relaxed);
        assert_eq!(world.lock().unwrap().presses, presses);
        // Closed without a word: the step is done.
        session.open_box();
        until("the box to close", &|| !session.types());
        assert!(call(&mut session, "pc_click", json!({ "target": "Save" })).0);
        assert!(world.lock().unwrap().presses > presses && sent.lock().unwrap().is_empty());
        assert!(session.rest(), "nobody types, so it may go");
    }

    fn on_stage(pixels: bool) -> (Session, Shared, Sheets) {
        let wishes = Wishes { pixels, taste: Taste { companion: None, ..Taste::default() }, ..Wishes::default() };
        with_stage(Wanted { pointer: super::super::hands::Pointer::Own, wishes, reader: None, stop: Arc::new(AtomicBool::new(false)), ended: Arc::new(|| {}), said: Arc::new(|_| Ok(())), overlay: false }).unwrap()
    }

    /// Where the points of a line are on the desktop.
    fn points(session: &Session, drawing: &str, line: usize) -> Vec<(i32, i32)> {
        session.marks.drawings[drawing].lines[line].points.iter().map(|p| (p.0.round() as i32, p.1.round() as i32)).collect()
    }

    fn comes(what: &str, there: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(8);
        while !there() {
            assert!(Instant::now() < until, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // The house of a model that draws in pixels of the screen: its door comes first and could be
    // meant either way, the wall can only be pixels.
    #[test]
    fn a_house_drawn_in_pixels_stands_where_its_numbers_say() {
        let (mut session, _world, _sheets) = on_stage(false);
        session.begin();
        let door = json!({"drawing": "house", "points": [[620, 600], [620, 500], [700, 500], [700, 600]], "ms": 1});
        let (ok, said) = call(&mut session, "pc_draw", door);
        assert!(ok && !said.contains("pixels"), "{said}");
        // Read as it was told to count: 0 to 1000 on a screen of 1280 x 800.
        assert_eq!(points(&session, "house", 0)[0], (794, 480));
        let (ok, said) = call(&mut session, "pc_draw", json!({"drawing": "house", "points": [500, 400, 1160, 400, 1160, 600, 500, 600], "closed": true, "ms": 1}));
        assert!(ok && said.contains("1280 wide and 800 high") && said.contains("The line before it"), "{said}");
        assert_eq!(points(&session, "house", 1), [(500, 400), (1160, 400), (1160, 600), (500, 600)]);
        assert_eq!(points(&session, "house", 0), [(620, 600), (620, 500), (700, 500), (700, 600)]);
        // From now on also what could be meant either way, and it is not told again.
        let (ok, said) = call(&mut session, "pc_draw", json!({"drawing": "house", "points": [{"x": 520, "y": 420}, {"x": 560, "y": 420}], "ms": 1}));
        assert!(ok && !said.contains("pixels"), "{said}");
        assert_eq!(points(&session, "house", 2), [(520, 420), (560, 420)]);
        assert!(call(&mut session, "pc_draw_move", json!({"drawing": "house", "dx": 64, "dy": -80})).0);
        assert_eq!(session.marks.drawings["house"].shift.to, (64.0, -80.0));
        // Clicks go on counting as told, and what lies outside is refused, not guessed.
        let presses = session.spot.get();
        let (ok, said) = call(&mut session, "pc_click", json!({"x": 1160, "y": 400}));
        assert!(!ok && said.contains("0 to 1000") && session.spot.get() == presses, "{said}");
        let (ok, said) = call(&mut session, "pc_draw", json!({"drawing": "house", "points": [[100, 100], [3000, 100]], "ms": 1}));
        assert!(!ok && said.contains("1280 pixels wide"), "{said}");
    }

    #[test]
    fn a_drawing_counted_as_told_stays_as_it_is() {
        let (mut session, _world, _sheets) = on_stage(false);
        session.begin();
        for _ in 0..2 {
            assert!(call(&mut session, "pc_draw", json!({"drawing": "a", "points": [[0, 0], [500, 500], [1000, 1000]], "ms": 1})).0);
        }
        assert_eq!(points(&session, "a", 1), [(0, 0), (640, 400), (1280, 800)]);
        // On a picture the numbers count in the picture, and what goes beyond it is meant on the screen.
        assert!(call(&mut session, "pc_look", json!({"window": "Notes", "why": "x"})).0);
        assert!(call(&mut session, "pc_draw", json!({"drawing": "b", "points": [[0, 0], [1000, 1000]], "ms": 1})).0);
        assert_eq!(points(&session, "b", 0), [(100, 100), (700, 500)]);
        assert!(call(&mut session, "pc_draw", json!({"drawing": "c", "points": [[10, 20], [1200, 30]], "ms": 1})).0);
        assert_eq!(points(&session, "c", 0), [(10, 20), (1200, 30)]);
        // The next picture is told with its measure, so that counts again.
        assert!(call(&mut session, "pc_look", json!({"window": "Notes", "why": "x"})).0);
        assert!(call(&mut session, "pc_draw", json!({"drawing": "d", "points": [[0, 0], [1000, 1000]], "ms": 1})).0);
        assert_eq!(points(&session, "d", 0), [(100, 100), (700, 500)]);
    }

    #[test]
    fn a_model_that_counts_in_pixels_does_so_before_it_has_seen_a_picture() {
        let (mut session, world, _sheets) = on_stage(true);
        session.begin();
        assert!(call(&mut session, "pc_draw", json!({"drawing": "a", "points": [[100, 200], [1160, 700]], "ms": 1})).0);
        assert_eq!(points(&session, "a", 0), [(100, 200), (1160, 700)]);
        assert!(call(&mut session, "pc_click", json!({"x": 1160, "y": 700})).0);
        let at = world.lock().unwrap().at;
        assert!((at.0 - 1160.0).abs() < 1.0 && (at.1 - 700.0).abs() < 1.0, "{at:?}");
    }

    #[test]
    fn the_pointer_stays_on_the_screen_while_the_window_is_open() {
        let (mut session, _world, sheets) = on_stage(false);
        let pointer = |sheets: &Sheets| sheets.lock().unwrap().get(&1).copied();
        let corners = |sheets: &Sheets| sheets.lock().unwrap().keys().filter(|key| (10..100).contains(*key)).count();
        session.begin();
        // It is there before the model has moved it.
        comes("the pointer at the beginning", || pointer(&sheets).is_some_and(|at| at.has(640.0, 400.0)));
        comes("the patches in the corners", || corners(&sheets) > 0);
        assert!(call(&mut session, "pc_click", json!({"x": 250, "y": 250})).0);
        session.end(true);
        session.rest();
        comes("no patches when nothing is to be stopped", || corners(&sheets) == 0);
        std::thread::sleep(Duration::from_millis(700));
        assert!(pointer(&sheets).is_some_and(|at| at.has(320.0, 200.0)), "{:?}", pointer(&sheets));
        // The window is closed, opened again, and closed at the end of a task.
        session.show_pointer(false);
        comes("no pointer", || pointer(&sheets).is_none());
        session.show_pointer(true);
        comes("the pointer where it was", || pointer(&sheets).is_some_and(|at| at.has(320.0, 200.0)));
        session.begin();
        comes("the patches again", || corners(&sheets) > 0);
        session.end(false);
        comes("no pointer after a task without the window", || pointer(&sheets).is_none());
    }

    fn call(session: &mut Session, name: &str, args: Value) -> (bool, String) {
        let answer = match session.reads(name, args) {
            Ok(op) => session.run(op, true),
            Err(problem) => return (false, problem),
        };
        (answer.ok, answer.text())
    }

    #[test]
    fn the_list_comes_once_and_then_only_what_changed() {
        let (mut session, world) = new(false);
        let (ok, first) = call(&mut session, "pc_list", json!({}));
        assert!(ok && first.contains("text box [1] Note") && first.contains("button [2] Save") && first.contains("Nothing saved yet"), "{first}");
        let (ok, clicked) = call(&mut session, "pc_click", json!({"target": "Note"}));
        assert!(ok && !clicked.contains("[2]") && !clicked.contains("Nothing saved yet"), "{clicked}");
        let (ok, typed) = call(&mut session, "pc_type", json!({"text": "Buy apples"}));
        assert!(ok && typed.contains("Buy apples"), "{typed}");
        let (ok, saved) = call(&mut session, "pc_click", json!({"target": "Save"}));
        assert!(ok && saved.contains("Saved: Buy apples") && !saved.contains("Harbour"), "{saved}");
        assert_eq!(world.lock().unwrap().saved, "Buy apples");
        // The pointer went to the thing itself; nothing was pressed from afar.
        assert_eq!(world.lock().unwrap().presses, 2);
    }

    #[test]
    fn what_it_says_stands_near_what_it_is_about() {
        let wishes = Wishes::default();
        let (mut session, _world, sheets) = with_stage(Wanted { pointer: super::super::hands::Pointer::Own, wishes, reader: None, stop: Arc::new(AtomicBool::new(false)), ended: Arc::new(|| {}), said: Arc::new(|_| Ok(())), overlay: false }).unwrap();
        session.begin();
        let companion = |sheets: &Sheets| sheets.lock().unwrap().get(&4).copied();
        let words = |sheets: &Sheets| sheets.lock().unwrap().iter().filter(|(key, _)| **key >= 100).map(|(_, at)| *at).max_by(|a, b| a.y.total_cmp(&b.y));
        // Where the words are once they stand still. New words take the place of the old ones, and for a
        // moment there may be none.
        let settled = |sheets: &Sheets| {
            let (mut last, mut since) = (None, Instant::now());
            let begun = Instant::now();
            loop {
                let now = words(sheets).map(|at| (at.x, at.y, at.w, at.h));
                if now != last {
                    (last, since) = (now, Instant::now());
                }
                if let Some((x, y, w, h)) = now.filter(|_| since.elapsed() > Duration::from_millis(100)) {
                    return Rect::new(x, y, w, h);
                }
                assert!(begun.elapsed() < Duration::from_secs(8), "the words do not come to rest");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        comes("the companion at the top in the middle", || companion(&sheets).is_some_and(|at| (at.middle().0 - 640.0).abs() < 2.0 && at.y < 60.0));
        let before = session.spot.get();
        let started = Instant::now();
        let long = "It works on. ".repeat(20);
        assert!(call(&mut session, "pc_note", json!({"text": long})).0);
        assert!(started.elapsed() < Duration::from_millis(600), "the work does not wait for the writing");
        assert_eq!(session.spot.get(), before, "the pointer does not go there");
        comes("the words below it", || words(&sheets).zip(companion(&sheets)).is_some_and(|(w, c)| (w.middle().0 - 640.0).abs() < 2.0 && w.y >= c.bottom() + 40.0 && w.y < c.bottom() + 65.0));
        // They step aside together when the model works below the words, and come back after.
        let at = settled(&sheets).middle();
        assert!(call(&mut session, "pc_click", json!({"x": at.0 / 1.28, "y": at.1 / 0.8})).0);
        comes("both in the corner", || words(&sheets).zip(companion(&sheets)).is_some_and(|(w, c)| c.x > 900.0 && w.right() > 1200.0 && !w.has(at.0, at.1)));
        assert!(call(&mut session, "pc_move", json!({"x": 60, "y": 900})).0);
        comes("the companion at its place again", || companion(&sheets).is_some_and(|at| (at.middle().0 - 640.0).abs() < 2.0 && at.y < 60.0));
        // What it says now is about the thing it did last or names, and hides none of the others.
        let near = |sheets: &Sheets, x: f64, y: f64| words(sheets).is_some_and(|w| w.grow(90.0).has(x, y) && !w.has(x, y));
        assert!(call(&mut session, "pc_note", json!({"text": "Here it is"})).0);
        comes("the words near the pointer", || near(&sheets, 0.06 * 1280.0, 0.9 * 800.0));
        assert!(call(&mut session, "pc_note", json!({"text": "Press this?", "target": "Save"})).0);
        let save = session.watcher.scene.things.iter().find(|t| t.item.name == "Save").unwrap().item.at;
        comes("the words beside the button", || words(&sheets).is_some_and(|w| w.cut(&save).is_none() && w.grow(60.0).cut(&save).is_some()));
        let stands = settled(&sheets);
        assert!(session.watcher.scene.things.iter().filter(|t| t.item.at.area() < 100_000.0).all(|t| t.item.at.cut(&stands).is_none()));
        // The user does not know the numbers of the list.
        let number = session.watcher.scene.things.iter().find(|t| t.item.name == "Save").unwrap().number;
        assert!(call(&mut session, "pc_note", json!({"text": format!("Press [{number}], not [999] or [x]?")})).0);
        assert_eq!(session.marks.notes["main"].text, "Press “Save”, not [999] or [x]?");
        assert!(call(&mut session, "pc_note", json!({"text": format!("The Save button is [{number}]?")})).0);
        assert_eq!(session.marks.notes["main"].text, "The Save button is here?");
        for (said, shown) in [("Button # is Save?", "This button is Save?"), ("Click button #?", "Click “Save”?"), ("Button [#] Save is marked?", "Button Save is marked?"), ("Save [#], then wait?", "Save, then wait?"), ("Item # of 3?", "Item # of 3?")] {
            assert!(call(&mut session, "pc_note", json!({"text": said.replace('#', &number.to_string())})).0);
            assert_eq!(session.marks.notes["main"].text, shown.replace('#', &number.to_string()));
        }
        assert!(call(&mut session, "pc_note", json!({"text": format!("Button {number}?")})).0);
        comes("beside the button again", || words(&sheets).is_some_and(|w| w.cut(&save).is_none() && w.grow(60.0).cut(&save).is_some()));
        let stands = settled(&sheets);
        // A question stays; the pointer that comes there moves it.
        assert_eq!(session.marks.notes["main"].until, None);
        let at = stands.middle();
        assert!(call(&mut session, "pc_move", json!({"x": at.0 / 1.28, "y": at.1 / 0.8})).0);
        comes("the words elsewhere", || words(&sheets).is_some_and(|w| !w.has(at.0, at.1)));
        // Drawings are not hidden, neither by the companion nor by the words.
        assert!(call(&mut session, "pc_draw", json!({"drawing": "roof", "points": [[300, 260], [500, 60], [700, 260]], "ms": 10})).0);
        // However quickly it was drawn, the pointer stands at the end of the line.
        comes("the pointer at the end", || sheets.lock().unwrap().get(&1).is_some_and(|at| at.grow(6.0).has(896.0, 208.0)));
        comes("the companion beside the drawing", || companion(&sheets).is_some_and(|at| at.x > 900.0));
        assert!(call(&mut session, "pc_note", json!({"text": "A roof", "done": true})).0);
        let roof = Rect::new(384.0, 48.0, 512.0, 160.0);
        assert!(session.marks.notes["main"].until.is_some());
        std::thread::sleep(Duration::from_millis(120));
        comes("the words near it", || session.marks.notes.get("main").is_some_and(|n| roof.grow(80.0).has(f64::from(n.at.to.0), f64::from(n.at.to.1)) || roof.grow(80.0).has(f64::from(n.at.to.0) + 80.0, f64::from(n.at.to.1) + 40.0)));
        comes("the words beside it as well", || sheets.lock().unwrap().iter().filter(|(k, at)| **k >= 100 && (at.w - roof.w).abs() > 30.0).all(|(_, at)| at.cut(&roof).is_none()));
        assert!(call(&mut session, "pc_draw_erase", json!({"drawing": "all"})).0);
        comes("the companion at home", || companion(&sheets).is_some_and(|at| (at.middle().0 - 640.0).abs() < 2.0));
        // A remark goes by itself, and the model is not told of it any more.
        session.marks.notes.get_mut("main").unwrap().until = Some(0.0);
        assert!(call(&mut session, "pc_note", json!({"name": "other", "text": "x", "x": 500, "y": 500})).0);
        assert!(!session.marks.notes.contains_key("main"));
        assert!(call(&mut session, "pc_note_clear", json!({})).0);
        // Far too much for the screen: its beginning, and the model hears of it.
        let (ok, said) = call(&mut session, "pc_note", json!({"text": "A long line of words to read.\n".repeat(75)}));
        assert!(ok && said.contains("say it shorter") && session.marks.notes["main"].text.ends_with('…'), "{said}");
        comes("it fits", || words(&sheets).is_some_and(|w| w.h > 300.0 && w.bottom() <= 800.0));
        // A note beside a thing is another matter, and stays.
        assert!(call(&mut session, "pc_note", json!({"name": "here", "text": "Press this", "x": 100, "y": 500})).0);
        session.end(true);
        assert_eq!(session.marks.notes.len(), 2);
        session.begin();
        assert_eq!(session.marks.notes.keys().collect::<Vec<_>>(), ["here"]);
    }

    #[test]
    fn the_icons_on_the_desktop_are_in_the_list_and_open_with_a_double_click() {
        let (mut session, world) = new(false);
        world.lock().unwrap().icons = true;
        let (ok, first) = call(&mut session, "pc_list", json!({}));
        assert!(ok && first.contains("desktop with its icons") && first.contains("item [6] nat.txt; [7] docs"), "{first}");
        // Neither the empty places nor what a window covers.
        assert!(!first.contains("undefined") && !first.contains("under.txt") && !first.contains("plasmashell"), "{first}");
        let (ok, found) = call(&mut session, "pc_list", json!({"window": "desktop"}));
        assert!(ok && found.contains("docs") && !found.contains("Save"), "{found}");
        let (ok, said) = call(&mut session, "pc_click", json!({"target": "nat.txt", "count": 2}));
        assert!(ok && said.contains("Clock"), "{said}");
        assert!(!first.contains("not in sight"), "{first}");
        // Where no icon is in sight, the names of what lies there.
        let (mut session, _world) = new(false);
        let (_, first) = call(&mut session, "pc_list", json!({}));
        assert!(!first.contains("desktop with") && first.contains("not in sight (pc_open opens them by name): “list.txt”, “docs”\n</screen>"), "{first}");
    }

    #[test]
    fn a_file_opens_by_its_name() {
        let (mut session, _world) = new(false);
        let (ok, said) = call(&mut session, "pc_open", json!({"what": "list.txt"}));
        assert!(ok && said.starts_with("Opened “list.txt”.") && said.contains("Clock"), "{said}");
        let (ok, said) = call(&mut session, "pc_open", json!({"file": "/nowhere/at/all.txt"}));
        assert!(!ok, "{said}");
    }

    #[test]
    fn a_key_called_1_is_not_mixed_up_with_the_thing_number_1() {
        let (mut session, world) = new(false);
        call(&mut session, "pc_list", json!({}));
        assert!(call(&mut session, "pc_open", json!({"program": "clock"})).0);
        let (ok, asked) = call(&mut session, "pc_click", json!({"target": "1"}));
        assert!(!ok && asked.contains("[1] text box Note") && asked.contains("button 1") && world.lock().unwrap().presses == 0, "{asked}");
        // There is no thing with that number, and a number is a number.
        let (ok, clicked) = call(&mut session, "pc_click", json!({"target": "900"}));
        assert!(ok && clicked.contains("button 900"), "{clicked}");
        assert!(call(&mut session, "pc_click", json!({"target": "[1]"})).1.contains("text box Note"));
        assert!(call(&mut session, "pc_click", json!({"target": 1})).1.contains("text box Note"));
    }

    #[test]
    fn going_round_in_circles_is_told_then_refused_and_ends() {
        let (mut session, world) = new(false);
        call(&mut session, "pc_list", json!({}));
        let save = |session: &mut Session| call(session, "pc_click", json!({"target": "Save"}));
        assert!((0..2).all(|_| !save(&mut session).1.contains("same steps")));
        assert!((0..3).all(|_| save(&mut session).1.contains("same steps have now been made")));
        assert_eq!(world.lock().unwrap().presses, 5);
        let (ok, refused) = save(&mut session);
        assert!(!ok && refused.contains("Not done"), "{refused}");
        assert_eq!(world.lock().unwrap().presses, 5);
        // Something else is free, and after it this is as well.
        assert!(call(&mut session, "pc_click", json!({"target": "Note"})).0);
        assert!(save(&mut session).0);
        for _ in 0..12 {
            save(&mut session);
        }
        assert!(session.hopeless());
        session.begin();
        assert!(!session.hopeless() && save(&mut session).0);
    }

    #[test]
    fn nothing_is_typed_without_a_text_box_that_was_clicked() {
        let (mut session, world) = new(false);
        let (ok, said) = call(&mut session, "pc_type", json!({"text": "hello"}));
        assert!(!ok, "{said}");
        assert!(world.lock().unwrap().typed.is_empty());
    }

    #[test]
    fn a_second_screen_has_places_and_pictures_of_its_own() {
        let (mut session, world) = new(false);
        let (ok, said) = call(&mut session, "pc_screen", json!({"screen": 2}));
        assert!(ok && said.contains("1920×1080"), "{said}");
        assert!(call(&mut session, "pc_click", json!({"x": 500, "y": 500})).0);
        assert_eq!(world.lock().unwrap().at, (1280.0 + 960.0, 540.0));
        // In the picture of a window the numbers count in that picture.
        assert!(call(&mut session, "pc_look", json!({"window": "Maps", "why": "the harbour"})).0);
        assert!(call(&mut session, "pc_click", json!({"x": 0, "y": 1000})).0);
        let at = world.lock().unwrap().at;
        assert!((at.0 - 1400.0).abs() < 2.0 && (at.1 - 700.0).abs() < 2.0, "{at:?}");
    }

    #[test]
    fn a_model_that_counts_in_pixels_hits_the_same_place() {
        let (mut session, world) = new(true);
        let (ok, said) = call(&mut session, "pc_look", json!({"window": "Maps", "why": "the harbour"}));
        assert!(ok && said.contains("800 pixels wide and 600 high"), "{said}");
        assert!(call(&mut session, "pc_click", json!({"x": 400, "y": 300})).0);
        let at = world.lock().unwrap().at;
        assert!((at.0 - 1800.0).abs() < 2.0 && (at.1 - 400.0).abs() < 2.0, "{at:?}");
    }

    #[test]
    fn waiting_ends_when_it_is_there_and_when_the_user_writes() {
        let (mut session, _world) = new(false);
        assert!(call(&mut session, "pc_open", json!({"program": "Clock"})).0);
        let (ok, said) = call(&mut session, "pc_wait", json!({"until": "Half past nine", "ms": 2000}));
        assert!(ok, "{said}");
        let (ok, said) = call(&mut session, "pc_wait", json!({"until": "Midnight", "ms": 200}));
        assert!(!ok && said.contains("did not appear"), "{said}");
        let hurry = session.hurry.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            hurry.store(true, Ordering::Relaxed);
        });
        let began = Instant::now();
        let (ok, said) = call(&mut session, "pc_wait", json!({"ms": 20_000}));
        assert!(ok && said.contains("the user wrote"), "{said}");
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_focus_leaves_out_what_other_programs_do() {
        let (mut session, world) = new(false);
        call(&mut session, "pc_list", json!({}));
        // What was told a moment ago is not told again.
        let (ok, said) = call(&mut session, "pc_focus", json!({"window": "Notes"}));
        assert!(ok && !said.contains("<screen>"), "{said}");
        let (ok, said) = call(&mut session, "pc_focus", json!({"window": "Maps"}));
        assert!(ok && said.contains("drawn area"), "{said}");
        world.lock().unwrap().saved = "in secret".into();
        let (_, said) = call(&mut session, "pc_wait", json!({"ms": 50}));
        assert!(!said.contains("in secret"), "{said}");
        let (_, said) = call(&mut session, "pc_focus", json!({"window": "desktop"}));
        let (_, later) = call(&mut session, "pc_wait", json!({"ms": 50}));
        assert!(format!("{said}{later}").contains("in secret"), "{said}\n{later}");
    }
}

//! A desktop for the tests: two screens, a program with a text box and a button, and one with a
//! picture. No test reaches the desktop of whoever runs it.

use super::element::{Element, Role, States, Told, Window};
use super::geometry::{Rect, Screen};
use super::hands::{Button, Hands};
use super::machine::Wanted;
use super::session::{Host, Session};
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
        if !name.eq_ignore_ascii_case("clock") {
            return Err(format!("No program called “{name}” is installed."));
        }
        self.0.lock().unwrap().opened = true;
        Ok("Clock".into())
    }
    fn raise(&mut self, _: &Window) -> bool {
        false
    }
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
    use crate::computer::tools::{from_pixels, read};
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn new(pixels: bool) -> (Session, Shared) {
        let wishes = Wishes { pixels, ..Wishes::default() };
        session(Wanted { pointer: super::super::hands::Pointer::Own, wishes, reader: None, stop: Arc::new(AtomicBool::new(false)), ended: Arc::new(|| {}), overlay: false }).unwrap()
    }

    fn call(session: &mut Session, name: &str, mut args: Value) -> (bool, String) {
        if let Some(size) = session.counted_in() {
            from_pixels(&mut args, size).unwrap();
        }
        let answer = match read(name, &args) {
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

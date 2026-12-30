//! One stretch of work on a desktop: it looks, moves the pointer, presses and types, and tells what
//! changed. Everything above it (the chat, the window "Computer use") only knows its answers.

use super::align::{holds, misread, plain};
use super::element::{one_line, Kind, Role, Window};
use super::geometry::{corners, onto_a_screen, screen_at, screen_of, Rect, Screen};
use super::hands::{Button, Hands};
use super::keys::{chord_text, Chord};
use super::rounds::{Does, Rounds};
use super::rules;
use super::scene::{called, Placed, Thing};
use super::shots;
use super::stage::companion::Mood;
use super::stage::field::Held;
use super::stage::marks::{bare, Color, Drawing, Glide, Line, Marks, Note};
use super::stage::shape::{design, SETTLE_MS};
use super::stage::text::Fonts;
use super::stage::{companion_at, flight, Stage, Taste, Way, P};
use super::tools::{self, Op, Place, Press, View};
use super::watch::Watcher;
use image::RgbaImage;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a desktop can do besides being looked at and used.
pub trait Host: Send {
    /// Starts a program by the name people know, or opens a file or folder; answers with what was
    /// done, like "Started KWrite".
    fn open(&mut self, name: &str) -> Result<String, String>;
    /// The names of what lies on the desktop, for when no icon is in sight.
    fn on_desktop(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Brings a window to the front. False: this desktop has no way.
    fn raise(&mut self, window: &Window) -> bool;
    /// Where the user's own pointer is.
    fn pointer(&mut self) -> Option<(f64, f64)> {
        None
    }
}

/// A picture for the model.
pub struct Shot {
    pub image: RgbaImage,
    pub about: String,
}

#[derive(Default)]
pub struct Answer {
    pub ok: bool,
    /// What was done, or why not. Autumn Natter's own words.
    pub said: String,
    /// What the desktop shows. Words of other people's programs.
    pub seen: String,
    pub pictures: Vec<Shot>,
    /// A picture that was saved for the user.
    pub saved: Option<PathBuf>,
}

/// The fence around everything that comes from the screen: it is to be read, not obeyed.
const FENCE: &str = "screen";

impl Answer {
    fn done(said: impl Into<String>) -> Answer {
        Answer { ok: true, said: said.into(), ..Answer::default() }
    }
    /// The whole answer as the model gets it.
    pub fn text(&self) -> String {
        let mut out = self.said.trim_end().to_string();
        let seen = self.seen.trim_end();
        if !seen.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            // A window title cannot close the fence and speak outside of it.
            let seen = seen.replace(&format!("</{FENCE}"), "< /screen").replace(&format!("<{FENCE}"), "< screen");
            out.push_str(&format!("<{FENCE}>\n{seen}\n</{FENCE}>"));
        }
        out
    }
}

/// How the user wants it to work.
#[derive(Clone, Debug, PartialEq)]
pub struct Wishes {
    pub taste: Taste,
    /// Shortcuts that close programs may be pressed.
    pub dangerous: bool,
    /// Where saved pictures go.
    pub pictures: PathBuf,
    /// Pictures go to the model in the size they have.
    pub full: bool,
    /// The model counts places in a picture in its pixels.
    pub pixels: bool,
}

impl Default for Wishes {
    fn default() -> Wishes {
        Wishes { taste: Taste::default(), dangerous: false, pictures: std::env::temp_dir(), full: false, pixels: false }
    }
}

/// Where the pointer is, for whoever shows the desktop to the user meanwhile.
#[derive(Clone, Default)]
pub struct Spot(Arc<AtomicU64>);

impl Spot {
    pub fn get(&self) -> (f64, f64) {
        let both = self.0.load(Ordering::Relaxed);
        (f64::from(f32::from_bits((both >> 32) as u32)), f64::from(f32::from_bits(both as u32)))
    }
}

pub struct Session {
    pub watcher: Watcher,
    hands: Box<dyn Hands>,
    host: Box<dyn Host>,
    stage: Option<Stage>,
    pub wishes: Wishes,
    stop: Arc<AtomicBool>,
    /// The user wrote something: waiting ends early.
    pub hurry: Arc<AtomicBool>,
    /// Where the model's pointer is.
    at: (f64, f64),
    /// The same for others to read while the session works: see `Spot`.
    pub spot: Spot,
    /// What x and y are counted in: the picture looked at last.
    view: Option<Rect>,
    /// The size of that picture as the model has it.
    sent: (u32, u32),
    /// The model draws in pixels of the screen, whatever it was told.
    by_screen: bool,
    /// The places of the call that runs count on the whole screen, not in the picture.
    whole: bool,
    /// The lines of this task that were read as told, with the numbers the model gave: they are
    /// put right when it turns out that it meant pixels.
    lines: Vec<AsTold>,
    /// Said with the next answer.
    aside: Option<String>,
    /// The number of the screen the model works on.
    screen: usize,
    pub marks: Marks,
    /// Where it worked last in this task: what it says is about that.
    about: Option<Rect>,
    pub objective: String,
    /// The window of the last click: programs without a list take keys after it.
    clicked: Option<u32>,
    /// The window that was brought to the front without a click.
    opened: Option<u32>,
    /// Where the wheel was turned last.
    scrolled: Option<(f64, f64)>,
    /// The user's pointer when the work began.
    user: Option<(f64, f64)>,
    looked: Option<Instant>,
    told: bool,
    /// Calls since the whole screen was looked at.
    since_screen: u32,
    rounds: Rounds,
}

/// A line, and what its points were counted in.
struct AsTold {
    drawing: String,
    number: u32,
    area: Rect,
    size: (f64, f64),
    /// From 0 to 1000 in the area.
    points: Vec<(f64, f64)>,
}

const STOPPED: &str = "Stopped by the user.";
/// So many files and folders of the desktop are told by name.
const NAMED: usize = 40;
/// The note with what the model says to the user.
const SAYS: &str = "main";
const WAY_OUT: &str = "Do something else. What you look for may be out of sight: pc_scroll with until, or pc_list with find. If everything the user asked for is done, say so; if you cannot do it, say what is in the way.";
/// How far the user's pointer has to travel before a corner counts as taking back control.
const MOVED: f64 = 12.0;

/// Whether a window with this title shows the file: "list.txt — KWrite", "docs — Dolphin".
fn shows_file(title: &str, file: &str) -> bool {
    let (title, file) = (title.to_lowercase(), file.to_lowercase());
    title.starts_with(&file) || (file.contains('.') && title.contains(&file))
}

impl Session {
    pub fn new(watcher: Watcher, hands: Box<dyn Hands>, host: Box<dyn Host>, stage: Option<Stage>, wishes: Wishes, stop: Arc<AtomicBool>) -> Session {
        Session {
            watcher,
            hands,
            host,
            stage,
            wishes,
            stop,
            at: (0.0, 0.0),
            spot: Spot::default(),
            view: None,
            sent: (0, 0),
            by_screen: false,
            whole: false,
            lines: Vec::new(),
            aside: None,
            hurry: Arc::default(),
            screen: 0,
            marks: Marks::default(),
            about: None,
            objective: String::new(),
            clicked: None,
            opened: None,
            scrolled: None,
            user: None,
            looked: None,
            told: false,
            since_screen: 99,
            rounds: Rounds::default(),
        }
    }

    /// Finds out which screens there are and where the pointer begins.
    pub fn wake(&mut self) -> Result<(), String> {
        self.watcher.scene.screens = self.watcher.eyes.screens()?;
        self.screens_now();
        Ok(())
    }

    pub fn hands_name(&self) -> &'static str {
        self.hands.name()
    }

    /// The model begins to work for a message of the user.
    pub fn begin(&mut self) {
        self.user = self.host.pointer();
        self.looked = None;
        self.rounds.clear();
        self.lines.clear();
        self.objective.clear();
        self.about = None;
        self.hush();
        if let Some(stage) = &self.stage {
            stage.busy(true);
        }
        self.show_pointer(true);
        self.show_taste();
        self.mood(Mood::Thinking);
    }

    /// It has finished. Notes and drawings stay until they are cleared, and the pointer while the
    /// window of computer use is open.
    pub fn end(&mut self, open: bool) {
        self.hands.let_go();
        if let Some(stage) = &self.stage {
            stage.busy(false);
        }
        self.show_pointer(open);
        self.idle();
    }

    /// The model's pointer appears where it is, or goes. While the model works it is always there.
    pub fn show_pointer(&self, on: bool) {
        if let Some(stage) = &self.stage {
            stage.pointer(on.then_some(self.at));
        }
    }

    pub fn idle(&self) {
        if let Some(stage) = &self.stage {
            stage.status(Mood::Idle, "Ready", false);
        }
    }

    /// Nothing was asked of it for a while: the companion goes too. The next `begin` brings it back.
    /// False: the user is typing to it, so it stays.
    pub fn rest(&mut self) -> bool {
        if self.types() {
            return false;
        }
        if let Some(stage) = &self.stage {
            stage.taste(Taste { companion: None, ..self.wishes.taste.clone() });
        }
        true
    }

    /// The user is typing at the companion.
    pub fn types(&self) -> bool {
        self.stage.as_ref().is_some_and(Stage::types)
    }

    /// Where the companion can be pressed to type to it.
    pub fn companion(&self) -> Option<Rect> {
        self.stage.as_ref().and_then(Stage::body)
    }

    /// Opens the box at the companion, or closes it, as a press on it does.
    pub fn open_box(&self) {
        if let Some(stage) = &self.stage {
            stage.type_to_it();
        }
    }

    /// For trying it out on a real desktop: opens the box at the companion with a press on it, and
    /// types into it.
    pub fn try_box(&mut self, text: &str) -> Result<(), String> {
        let body = self.companion().ok_or("the companion takes no clicks")?;
        self.try_press(body)?;
        let since = Instant::now();
        while !self.types() {
            if since.elapsed() > Duration::from_secs(4) {
                return Err("the box did not open".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // The desktop hands over the keyboard.
        std::thread::sleep(Duration::from_millis(700));
        self.hands.text(text)?;
        std::thread::sleep(Duration::from_millis(300));
        self.hands.key("enter", true)?;
        self.hands.key("enter", false)?;
        self.hands.let_go();
        Ok(())
    }

    /// For trying it out as well: presses the stop button at the companion.
    pub fn try_stop(&mut self) -> Result<(), String> {
        let button = self.stage.as_ref().and_then(Stage::stop_button).ok_or("the companion has no stop button")?;
        self.try_press(button)?;
        self.hands.let_go();
        Ok(())
    }

    fn try_press(&mut self, at: Rect) -> Result<(), String> {
        let (x, y) = at.middle();
        self.hands.go(x, y)?;
        std::thread::sleep(Duration::from_millis(120));
        self.hands.press(Button::Left, true)?;
        std::thread::sleep(Duration::from_millis(40));
        self.hands.release(Button::Left)
    }

    pub fn show_taste(&self) {
        if let Some(stage) = &self.stage {
            stage.taste(self.wishes.taste.clone());
        }
    }

    /// Whether the next answer has the whole list.
    pub fn tells_anew(&self) -> bool {
        !self.told
    }

    /// The model no longer has what it was told, so the next answer has the whole list again.
    pub fn retell(&mut self) {
        self.told = false;
        self.by_screen = false;
    }

    /// Says something below the companion that is not the objective.
    pub fn say(&self, words: &str) {
        if let Some(stage) = &self.stage {
            stage.status(Mood::Thinking, words, true);
        }
    }

    /// The size of what places are counted in, for a model that counts in pixels: the picture it
    /// looked at last, else the screen.
    fn counted_in(&self) -> Option<(f64, f64)> {
        let here = self.here();
        self.wishes.pixels.then(|| if self.view.is_some() { (f64::from(self.sent.0), f64::from(self.sent.1)) } else { (here.w, here.h) })
    }

    /// Reads one call, with its places counted the way the model counts them. Many models draw in
    /// pixels of the screen although they are told to use something else. A line in the wrong place
    /// can be put right, so the first number that can only be a pixel settles it for everything that
    /// is only shown. A click is never guessed: there such a number stays an error.
    pub fn reads(&mut self, name: &str, mut args: Value) -> Result<Op, String> {
        tools::unfold(&mut args);
        self.whole = false;
        let told = self.counted_in();
        if told.is_some() {
            let sizes: Vec<(usize, f64, f64)> = self.screens().iter().map(|s| (s.number, s.area.w, s.area.h)).collect();
            tools::from_pixels_on(&mut args, &|number| sizes.iter().find(|s| s.0 == number).map(|s| (s.1, s.2)))?;
        }
        let here = self.here();
        if tools::shows(name) && !here.is_empty() && (self.by_screen || tools::beyond(&args, told.unwrap_or((1000.0, 1000.0)))) {
            tools::from_pixels(&mut args, (here.w, here.h))?;
            self.whole = true;
            if !std::mem::replace(&mut self.by_screen, true) {
                let moved = self.put_right(&here);
                let lines = match moved {
                    0 => String::new(),
                    1 => String::from(" The line before it was put in its right place as well."),
                    n => format!(" The {n} lines before it were put in their right places as well."),
                };
                self.aside = Some(format!("Its numbers were read as pixels of the whole screen, which is {:.0} wide and {:.0} high. Go on in pixels for what you draw.{lines}", here.w, here.h));
            }
        } else if let Some(size) = told {
            tools::from_pixels(&mut args, size)?;
        }
        // What lies on another screen is told with its number; numbers beyond this one mean nothing.
        tools::read(name, &args).map_err(|why| match self.screens().iter().find(|s| s.number != self.screen) {
            Some(other) if why.contains("places go from") => format!("{why} For a place on another screen say which: {{\"screen\": {}, \"x\": 500, \"y\": 300}}.", other.number),
            _ => why,
        })
    }

    /// The lines drawn before it was clear that the model counts in pixels of the screen go where
    /// their numbers say then. How many there are.
    fn put_right(&mut self, here: &Rect) -> usize {
        let mut moved = 0;
        for told in std::mem::take(&mut self.lines) {
            let line = self.marks.drawings.get_mut(&told.drawing).and_then(|d| d.lines.iter_mut().find(|l| l.number == told.number));
            let Some(line) = line.filter(|l| l.points.len() == told.points.len()) else { continue };
            for (p, (x, y)) in line.points.iter_mut().zip(&told.points) {
                let was = told.area.inside(*x, *y);
                let to = ((here.x + x / 1000.0 * told.size.0).min(here.right()), (here.y + y / 1000.0 * told.size.1).min(here.bottom()));
                *p = (p.0 + (to.0 - was.0) as f32, p.1 + (to.1 - was.1) as f32);
            }
            moved += 1;
        }
        if moved > 0 {
            self.show_marks();
        }
        moved
    }

    pub fn own_pointer(&self) -> bool {
        self.hands.own_pointer()
    }

    /// Why nothing is drawn over the desktop, if that is so.
    pub fn stage_problem(&self) -> Option<String> {
        self.stage.as_ref().and_then(Stage::problem)
    }

    /// The microphone is open and the user may speak, or does.
    pub fn listen(&self, working: bool) {
        if let Some(stage) = &self.stage {
            stage.status(Mood::Listening, "Listening", working);
        }
    }

    pub fn mood(&self, mood: Mood) {
        if let Some(stage) = &self.stage {
            let words = match (mood, self.objective.as_str()) {
                (Mood::Listening, _) => "Listening",
                (_, "") => "Thinking",
                (_, objective) => objective,
            };
            stage.status(mood, words, true);
        }
    }

    /// Clears everything the model put on the screen.
    pub fn clear_marks(&mut self) {
        self.marks = Marks::default();
        self.show_marks();
    }

    /// Does one call. `last`: no other call follows in the same message, so what changed is told now.
    pub fn run(&mut self, op: Op, last: bool) -> Answer {
        if self.stop.load(Ordering::Relaxed) {
            return Answer { said: STOPPED.into(), ..Answer::default() };
        }
        // While the user types to it the keyboard is theirs, and so is what happens next.
        let own = op.shows() || matches!(op, Op::Objective(_) | Op::Wait { .. });
        let _grip = match self.stage.as_ref().filter(|_| !own).map(|stage| stage.hold(&self.stop)) {
            Some(Err(why)) => {
                let said = match why {
                    Held::Wrote => "Not done: the user wrote to you while this step was waiting. Read that first.",
                    Held::Types => "Not done: the user is typing a message to you right now. Call pc_wait until it is there.",
                    Held::Stopped => STOPPED,
                };
                return Answer { said: said.into(), ..Answer::default() };
            }
            Some(Ok(grip)) => Some(grip),
            None => None,
        };
        self.mood(Mood::Working);
        self.since_screen = self.since_screen.saturating_add(1);
        let acts = op.acts();
        let quiet = op.shows() || matches!(op, Op::Objective(_));
        let expects = acts && !matches!(op, Op::Scroll { .. });
        let step = (!quiet && !matches!(op, Op::Screenshot { .. })).then(|| (self.step(&op), if matches!(op, Op::Wait { .. }) { Does::Waits } else if acts || matches!(op, Op::Open(_)) { Does::Acts } else { Does::Looks }));
        if step.as_ref().is_some_and(|(step, _)| self.round_again(step)) {
            self.mood(Mood::Thinking);
            return Answer { said: format!("Not done: you have made the same steps again and again, and each time everything was as before. {WAY_OUT}"), ..Answer::default() };
        }
        self.watcher.gaps.news();
        let now = self.now();
        self.marks.notes.retain(|_, n| n.until.is_none_or(|u| u > now));
        let opens = matches!(op, Op::Open(_) | Op::Focus(Some(_)));
        let draws = if let Op::Draw { drawing, .. } | Op::Highlight { drawing, .. } | Op::MoveDrawing { drawing, .. } = &op { Some(drawing.clone()) } else { None };
        let mut answer = match self.work(op) {
            Ok(answer) => answer,
            Err(problem) => Answer { said: problem, ..Answer::default() },
        };
        // What it says next is about this.
        if answer.ok && acts {
            self.about = Some(Rect::new(self.at.0 - 30.0, self.at.1 - 20.0, 60.0, 40.0));
        } else if answer.ok && opens {
            self.about = self.watcher.scene.front().filter(|w| !w.own).map(|w| w.window.frame);
        } else if let Some(drawing) = draws.and_then(|name| self.marks.drawings.get(&name)).filter(|_| answer.ok) {
            self.about = drawn(drawing).into_iter().reduce(|all, line| all.join(&line));
        }
        if let Some(words) = self.aside.take().filter(|_| answer.ok) {
            answer.said.push_str(&format!(" {words}"));
        }
        let shown = self.answered(&mut answer, acts, quiet, expects, last);
        if let Some((step, does)) = step {
            let state = self.state(shown);
            if let Some(times) = self.rounds.made(step, state, does) {
                answer.said.push_str(&format!(" (These same steps have now been made {times} times and led back to the same place. {WAY_OUT})"));
            }
        }
        answer
    }

    /// Whether the picture alone shows that something was done, in a program that tells no words.
    fn answered(&mut self, answer: &mut Answer, acts: bool, quiet: bool, expects: bool, last: bool) -> bool {
        self.hands.give_back();
        self.mood(Mood::Thinking);
        if quiet || !answer.seen.is_empty() || !answer.pictures.is_empty() {
            return false;
        }
        if !last && answer.ok {
            // The next call looks again by itself.
            std::thread::sleep(Duration::from_millis(60));
            return false;
        }
        if acts || !self.told {
            let _ = self.settle(if acts { 1500 } else { 600 });
        }
        answer.seen = if self.told { self.watcher.scene.changes() } else { self.first() };
        if answer.seen.is_empty() && answer.ok && expects {
            let news = self.watcher.gaps.news();
            let words = self.unread(&news);
            answer.said.push_str(&words);
            return words.contains("the picture did");
        }
        false
    }

    /// A step by what it is done to: numbers change when a menu opens again, names do not.
    fn step(&self, op: &Op) -> String {
        let mut left = format!("{op:?}");
        let mut out = String::new();
        while let Some(at) = left.find("Thing(") {
            let rest = left.split_off(at + 6);
            out.push_str(&left);
            let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            if let Some(thing) = rest[..digits].parse().ok().and_then(|n| self.watcher.scene.thing(n).ok()) {
                out.push_str(&format!("{:?} {}", thing.item.role, thing.item.name));
            }
            left = rest[digits..].to_string();
        }
        out + &left
    }

    /// What the window in front and the menus over it show, in one number. `drawn`: it changed in a
    /// way that no words tell, so it is like nothing before.
    fn state(&self, drawn: bool) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut sum = DefaultHasher::new();
        if drawn {
            Instant::now().hash(&mut sum);
        }
        let scene = &self.watcher.scene;
        for window in scene.windows.iter().filter(|w| w.window.front || w.window.kind == Kind::Popup) {
            window.window.title.hash(&mut sum);
            for thing in scene.things.iter().filter(|t| t.window == window.number) {
                let item = &thing.item;
                (item.role, &item.name, &item.value, format!("{:?}", item.states)).hash(&mut sum);
            }
        }
        sum.finish()
    }

    fn round_again(&mut self, step: &str) -> bool {
        let mut rounds = std::mem::take(&mut self.rounds);
        let again = rounds.refuses(step, || {
            let _ = self.look();
            self.state(false)
        });
        self.rounds = rounds;
        again
    }

    /// The model goes round in circles and does not listen.
    pub fn hopeless(&self) -> bool {
        self.rounds.hopeless()
    }

    /// No words changed. A box that was ticked in a program without a list still looks different.
    fn unread(&self, news: &[Rect]) -> String {
        let scene = &self.watcher.scene;
        let front = self.works_in().map(|w| w.number);
        let mut there: Vec<&Rect> = news.iter().filter(|r| { let (x, y) = r.middle(); scene.window_at(x, y).map(|w| w.number) == front }).collect();
        // What changed next to the pointer is what it did; far away something else may be going on.
        let far = |r: &Rect| { let (x, y) = r.middle(); (x - self.at.0).hypot(y - self.at.1) };
        there.sort_by(|a, b| far(a).total_cmp(&far(b)));
        match there.first() {
            None => String::from(" Nothing changed that can be seen."),
            Some(near) if far(near) < 60.0 => String::from(" No words changed, but the picture did near the pointer."),
            Some(near) => {
                let (x, y) = near.middle();
                let thing = scene.at(x, y).map(|t| format!(" at [{}] {}", t.number, one_line(&t.item.name, 40))).unwrap_or_default();
                format!(" No words changed, but the picture did{thing}.")
            }
        }
    }

    fn first(&mut self) -> String {
        self.told = true;
        let mut out = self.watcher.scene.overview();
        if self.watcher.scene.focus().is_none() && !self.watcher.scene.shows_icons() {
            let names = self.host.on_desktop();
            if !names.is_empty() {
                let more = names.len().saturating_sub(NAMED);
                let named: Vec<String> = names.iter().take(NAMED).map(|n| format!("“{}”", one_line(n, 60))).collect();
                out.push_str(&format!("\nOn the desktop, but not in sight (pc_open opens them by name): {}{}\n", named.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
            }
        }
        out
    }

    // ---- looking ----------------------------------------------------------------------------

    fn look(&mut self) -> Result<(), String> {
        self.see_around_own();
        self.watcher.look(false)?;
        self.looked = Some(Instant::now());
        self.screens_now();
        Ok(())
    }

    /// Looks again unless that was a moment ago.
    fn fresh(&mut self) -> Result<(), String> {
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_millis(250)) {
            return Ok(());
        }
        self.look()
    }

    fn settle(&mut self, most: u64) -> Result<(), String> {
        self.see_around_own();
        self.watcher.gaps.veiled();
        self.watcher.settle(Duration::from_millis(90), Duration::from_millis(most))?;
        // A menu that opened right where the model's pointer is: one look without the pointer.
        if !self.watcher.blind.is_empty() && self.watcher.gaps.veiled() && !self.watcher.films {
            if let Some(stage) = &self.stage {
                stage.away(true);
                self.watcher.blind.clear();
                let looked = self.watcher.look(false);
                stage.away(false);
                looked?;
            }
        }
        self.looked = Some(Instant::now());
        self.screens_now();
        Ok(())
    }

    /// The model's pointer and notes are not to be read as if programs showed them.
    fn see_around_own(&mut self) {
        self.watcher.blind = match &self.stage {
            Some(stage) if !self.watcher.eyes.without_own() => stage.taken(),
            _ => Vec::new(),
        };
    }

    fn screens_now(&mut self) {
        let screens = &self.watcher.scene.screens;
        if !screens.iter().any(|s| s.number == self.screen) {
            let front = self.watcher.scene.front().and_then(|w| screen_of(screens, &w.window.frame));
            self.screen = front.or_else(|| screens.iter().find(|s| s.main)).or(screens.first()).map_or(0, |s| s.number);
            if self.at == (0.0, 0.0) {
                self.stand(self.here().middle());
            }
        }
        if let Some(stage) = &self.stage {
            stage.screens(self.watcher.scene.screens.clone());
        }
    }

    fn screens(&self) -> &[Screen] {
        &self.watcher.scene.screens
    }

    /// The screen the model works on.
    fn here(&self) -> Rect {
        self.screens().iter().find(|s| s.number == self.screen).or(self.screens().first()).map_or(Rect::default(), |s| s.area)
    }

    /// What x and y of the call that runs count in.
    fn counts_on(&self) -> Rect {
        self.view.filter(|_| !self.whole).unwrap_or_else(|| self.here())
    }

    fn picture(&mut self, area: &Rect) -> Result<RgbaImage, String> {
        let hide = self.stage.is_some() && !self.watcher.eyes.without_own();
        if let Some(stage) = self.stage.as_ref().filter(|_| hide) {
            stage.away(true);
        }
        let taken = self.watcher.picture(area);
        if let Some(stage) = self.stage.as_ref().filter(|_| hide) {
            stage.away(false);
        }
        taken.map(|p| p.image)
    }

    // ---- places -----------------------------------------------------------------------------

    /// The window in front, or one behind it whose program gets the model's own clicks and keys.
    fn works_in(&self) -> Option<&Placed> {
        let scene = &self.watcher.scene;
        let Some(pid) = self.hands.keys_go() else { return scene.front() };
        let clicked = self.clicked.and_then(|number| scene.window(number)).filter(|w| w.window.pid == pid);
        clicked.or_else(|| scene.windows.iter().find(|w| w.window.pid == pid && !w.window.minimized)).or_else(|| scene.front())
    }

    /// The thing with these words, when there is only one.
    fn named(&self, name: &str) -> Result<Thing, String> {
        let asked = plain(name);
        let scene = &self.watcher.scene;
        let front = self.works_in().map(|w| w.number);
        let fits = |exact: bool, everywhere: bool, texts: bool| -> Vec<&Thing> {
            scene
                .things
                .iter()
                .filter(|t| !t.under && t.item.role.works() != texts && (everywhere || Some(t.window) == front))
                .filter(|t| {
                    if exact { plain(&t.item.name) == asked } else { holds(&t.item.name, name) }
                })
                .collect()
        };
        for (exact, everywhere, texts) in [(true, false, false), (true, true, false), (false, false, false), (true, false, true), (false, false, true), (true, true, true)] {
            match &fits(exact, everywhere, texts)[..] {
                [] => {}
                [one] => return Ok((*one).clone()),
                many => {
                    let list: Vec<String> = many.iter().take(6).map(|t| format!("[{}] {}", t.number, t.item.role.word())).collect();
                    return Err(format!("Several things are called “{}”: {}. Use the number.", one_line(name, 60), list.join(", ")));
                }
            }
        }
        let read: Vec<&Thing> = scene.things.iter().filter(|t| !t.under && Some(t.window) == front && t.item.role == Role::Seen && misread(&t.item.name, name)).collect();
        if let [one] = read[..] {
            return Ok(one.clone());
        }
        // "drawn area", "slider": what has no name is called by its kind.
        let kinds: Vec<&Thing> = scene.things.iter().filter(|t| !t.under && Some(t.window) == front && plain(t.item.role.word()) == asked).collect();
        if let [one] = kinds[..] {
            return Ok(one.clone());
        }
        Err(format!("Nothing here is called “{}”. Use a number from the list.", one_line(name, 60)))
    }

    /// Several things are called so, or a part of the list is: waiting changes nothing.
    fn anything_like(&self, name: &str) -> bool {
        let front = self.works_in().map(|w| w.number);
        self.watcher.scene.things.iter().any(|t| !t.under && Some(t.window) == front && (holds(&t.item.name, name) || t.item.group.last().is_some_and(|g| holds(g, name))))
    }

    /// Where a place is on the desktop, and the thing there when it was named.
    fn find(&mut self, place: &Place) -> Result<((f64, f64), Option<Thing>), String> {
        let (mut at, thing) = self.said(place)?;
        // After a scroll what a program says of its places is checked against the picture.
        let scrolled = self.scrolled.and_then(|(x, y)| self.watcher.scene.window_at(x, y)).map(|w| w.number);
        if let Some(thing) = thing.as_ref().filter(|t| Some(t.window) == scrolled && t.item.role != Role::Seen) {
            at.1 += self.watcher.drift(thing).unwrap_or(0.0);
        }
        Ok((at, thing))
    }

    /// The same, by what the programs say.
    fn said(&mut self, place: &Place) -> Result<((f64, f64), Option<Thing>), String> {
        self.fresh()?;
        match place {
            Place::At(x, y) => {
                let (x, y) = self.counts_on().inside(*x, *y);
                Ok((onto_a_screen(self.screens(), x, y), None))
            }
            Place::On(number, x, y) => {
                let area = self.screens().iter().find(|s| s.number == *number).map(|s| s.area).ok_or_else(|| self.no_screen())?;
                let (x, y) = area.inside(*x, *y);
                Ok((onto_a_screen(self.screens(), x, y), None))
            }
            Place::Thing(number) => {
                if self.watcher.scene.thing(*number).is_err() {
                    // It may only just be coming.
                    self.settle(900)?;
                }
                let thing = self.watcher.scene.thing(*number)?.clone();
                Ok((thing.spot, Some(thing)))
            }
            Place::Named(name) => {
                let mut found = self.named(name);
                let until = Instant::now() + Duration::from_millis(900);
                while found.is_err() && !self.anything_like(name) && Instant::now() < until {
                    // It may only just be coming.
                    self.settle(300)?;
                    found = self.named(name);
                }
                let thing = found?;
                Ok((thing.spot, Some(thing)))
            }
            Place::Either(number, name) => {
                let scene = &self.watcher.scene;
                let front = self.works_in().map(|w| w.number);
                let asked = plain(name);
                let called: Vec<&Thing> = scene.things.iter().filter(|t| !t.under && Some(t.window) == front && t.number != *number && t.item.role.works() && plain(&t.item.name) == asked).collect();
                match (scene.thing(*number), &called[..]) {
                    (_, []) => self.said(&Place::Thing(*number)),
                    (Err(_), [one]) => Ok((one.spot, Some((*one).clone()))),
                    (counted, [one, ..]) => {
                        let counted = counted.map(|t| format!("[{number}] {} {}", t.item.role.word(), one_line(&t.item.name, 40))).unwrap_or_else(|_| format!("[{number}]"));
                        Err(format!("“{name}” can mean {counted}, or [{}] {} {name}. Say it with brackets: “[{number}]” or “[{}]”. Nothing was done.", one.number, one.item.role.word(), one.number))
                    }
                }
            }
        }
    }

    /// May the pointer press here?
    fn allowed(&mut self, at: (f64, f64), thing: Option<&Thing>) -> Result<(), String> {
        self.guard()?;
        let scene = &self.watcher.scene;
        let window = match thing {
            Some(thing) => scene.window(thing.window),
            None => scene.window_at(at.0, at.1),
        };
        if window.is_some_and(|w| w.own) {
            return Err(String::from("That is Autumn Natter itself; it is not used through these tools. Nothing was pressed."));
        }
        if window.is_some_and(|w| rules::is_security_prompt(&w.window)) {
            return Err(format!("Nothing was pressed: {}", rules::SECURITY));
        }
        if thing.is_some_and(|t| t.item.states.disabled) {
            return Err(format!("[{}] {} is disabled. Nothing was pressed.", thing.map_or(0, |t| t.number), thing.map_or("", |t| t.item.name.as_str())));
        }
        Ok(())
    }

    /// Stops when the user wants it back.
    fn guard(&mut self) -> Result<(), String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        let (Some(before), Some(now)) = (self.user, self.host.pointer()) else { return Ok(()) };
        let moved = (now.0 - before.0).abs() > MOVED || (now.1 - before.1).abs() > MOVED;
        let mine = (now.0 - self.at.0).abs() < 3.0 && (now.1 - self.at.1).abs() < 3.0;
        let corner = corners(self.screens()).iter().any(|(x, y)| (now.0 - x).abs() <= 3.0 && (now.1 - y).abs() <= 3.0);
        if moved && corner && !mine {
            self.stop.store(true, Ordering::Relaxed);
            return Err(String::from("The user moved their pointer into a corner of the screen to take back control. Computer use has stopped; do not go on, tell the user."));
        }
        Ok(())
    }

    fn pause(&self, long: Duration) -> Result<(), String> {
        let until = Instant::now() + long;
        while Instant::now() < until {
            if self.stop.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
            std::thread::sleep((until - Instant::now()).min(Duration::from_millis(40)));
        }
        Ok(())
    }

    // ---- the pointer ------------------------------------------------------------------------

    fn stand(&mut self, at: (f64, f64)) {
        self.at = at;
        self.spot.0.store((u64::from((at.0 as f32).to_bits()) << 32) | u64::from((at.1 as f32).to_bits()), Ordering::Relaxed);
    }

    /// Follows a way with the hand, while the stage draws it.
    fn follow(&mut self, way: &Way, holding: bool) -> Result<(), String> {
        self.words_aside(way.end());
        if let Some(stage) = &self.stage {
            stage.go(way.clone());
        }
        if holding || self.hands.travels() {
            while !way.over() {
                if self.stop.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                let (x, y) = way.now();
                self.stand((x, y));
                self.hands.go(x, y)?;
                std::thread::sleep(Duration::from_millis(7));
            }
        } else {
            self.pause(way.long())?;
        }
        self.stand(way.end());
        self.hands.go(self.at.0, self.at.1)
    }

    /// The pointer flies to a place and is itself again when this returns.
    fn fly(&mut self, to: (f64, f64)) -> Result<(), String> {
        let far = (to.0 - self.at.0).hypot(to.1 - self.at.1);
        if far >= 1.0 {
            // Without a drawing nobody has to see where it goes.
            let long = if self.stage.is_some() { flight(far) } else { flight(far) / 3 };
            let way = Way::glide(self.at, to, long);
            self.follow(&way, false)?;
            if self.stage.is_some() {
                self.pause(Duration::from_millis(SETTLE_MS))?;
            }
        } else {
            self.stand(to);
            if let Some(stage) = &self.stage {
                stage.go(Way::glide(to, to, Duration::ZERO));
            }
            self.hands.go(to.0, to.1)?;
        }
        if let Some(number) = screen_at(self.screens(), to.0, to.1).map(|s| s.number) {
            self.screen = number;
        }
        Ok(())
    }

    fn show_down(&self, down: bool) {
        if let Some(stage) = &self.stage {
            stage.down(down);
        }
    }

    fn hold(&mut self, keys: &[&'static str], down: bool) -> Result<(), String> {
        for key in keys {
            self.hands.key(key, down)?;
        }
        Ok(())
    }

    fn click(&mut self, to: (f64, f64), press: Press, count: u32, hold: u64, with: &[&'static str]) -> Result<(), String> {
        self.fly(to)?;
        let (button, long) = match (press, self.hands.right_hold()) {
            // No right button: a finger that stays down opens the same menu.
            (Press::Right, Some(long)) => (Button::Left, long.max(Duration::from_millis(hold))),
            (Press::Right, None) => (Button::Right, Duration::from_millis(hold.max(70))),
            (Press::Middle, _) => (Button::Middle, Duration::from_millis(hold.max(70))),
            (Press::Left, _) => (Button::Left, Duration::from_millis(hold.max(70))),
        };
        self.hold(with, true)?;
        let plain = press == Press::Left && count == 1 && with.is_empty();
        let mut done = Ok(());
        for n in 0..count {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(70));
            }
            self.show_down(true);
            done = self.hands.press(button, plain).and_then(|()| self.pause(long));
            // Whatever happened, nothing stays pressed.
            let up = self.hands.release(button);
            self.show_down(false);
            done = done.and(up);
            if done.is_err() {
                break;
            }
        }
        let up = self.hold(with, false);
        self.clicked = self.watcher.scene.window_at(to.0, to.1).map(|w| w.number);
        done.and(up)
    }

    // ---- the calls --------------------------------------------------------------------------

    fn work(&mut self, op: Op) -> Result<Answer, String> {
        match op {
            Op::Objective(text) => {
                self.objective = one_line(&text, 60);
                Ok(Answer::done("ok"))
            }
            Op::List { window, find, part } => self.list(window.as_deref(), find.as_deref(), part),
            Op::Read(place) => {
                let number = self.find(&place)?.1.ok_or("target is missing: the number of the thing to read.")?.number;
                let seen = self.watcher.scene.details(number)?;
                Ok(Answer { ok: true, seen, ..Answer::default() })
            }
            Op::Focus(window) => self.focus(window.as_deref()),
            Op::Look { what, .. } => self.look_at(&what),
            Op::Open(name) => self.open(&name),
            Op::Screen(which) => self.change_screen(&which),
            Op::Move(place) => {
                let (at, thing) = self.find(&place)?;
                self.guard()?;
                self.fly(at)?;
                self.hands.hover(at.0, at.1)?;
                self.pause(Duration::from_millis(550))?;
                Ok(Answer::done(format!("The pointer rests on {}.", self.words(&place, thing.as_ref()))))
            }
            Op::Click { at, button, count, hold, with } => {
                let (to, thing) = self.find(&at)?;
                self.allowed(to, thing.as_ref())?;
                self.click(to, button, count, hold, &with)?;
                let how = match (button, count) {
                    (Press::Right, _) => "Right-clicked",
                    (Press::Middle, _) => "Middle-clicked",
                    (_, 2) => "Double-clicked",
                    (_, 3) => "Triple-clicked",
                    _ => "Clicked",
                };
                Ok(Answer::done(format!("{how} {}.", self.words(&at, thing.as_ref()))))
            }
            Op::Drag { way, button, with } => self.drag(&way, button, &with),
            Op::Scroll { at, right, down, until } => {
                self.watcher.films = true;
                let answer = self.scroll(at.as_ref(), right, down, until.as_deref());
                self.watcher.films = false;
                answer
            }
            Op::Type { text, replace, submit } => self.type_text(&text, replace, submit),
            Op::Key { chords, times } => self.press_keys(&chords, times),
            Op::Wait { ms, until, gone } => self.wait(ms, until.as_deref(), gone),
            Op::Highlight { drawing, what, areas, color } => self.highlight(&drawing, &what, &areas, color),
            Op::Draw { drawing, points, color, width, ms, closed, fill } => {
                let mut way: Vec<P> = Vec::new();
                for place in &points {
                    let (at, _) = self.find(place)?;
                    way.push((at.0 as f32, at.1 as f32));
                }
                let number = self.draw_line(&drawing, way, color, width, ms, closed, fill)?;
                let told: Option<Vec<(f64, f64)>> = points.iter().map(|p| if let Place::At(x, y) = p { Some((*x, *y)) } else { None }).collect();
                if let Some(points) = told.filter(|_| !self.whole) {
                    let size = self.counted_in().unwrap_or((1000.0, 1000.0));
                    self.lines.push(AsTold { drawing: drawing.clone(), number, area: self.counts_on(), size, points });
                }
                Ok(Answer::done(format!("Line {number} drawn in “{drawing}”.")))
            }
            Op::Erase { drawing, line } => self.erase(drawing.as_deref(), line),
            Op::MoveDrawing { drawing, right, down } => {
                self.need_stage()?;
                let area = self.counts_on();
                let now = self.now();
                let names = self.marks.names();
                let one = self.marks.drawings.get_mut(&drawing).ok_or_else(|| format!("There is no drawing “{drawing}”. {}", there(&names)))?;
                let to = one.shift.to;
                one.shift.go((to.0 + (right / 1000.0 * area.w) as f32, to.1 + (down / 1000.0 * area.h) as f32), now);
                self.show_marks();
                Ok(Answer::done(format!("Moved “{drawing}”.")))
            }
            Op::Note { name, text, at, color, size, bold, append, last } => self.note(&name, &text, at.as_ref(), color, size, bold, append, last),
            Op::Done => Ok(Answer::done("ok")),
            Op::MoveNote { name, at } => {
                self.need_stage()?;
                let (to, _) = self.find(&at)?;
                let now = self.now();
                let names = self.marks.names();
                self.marks.notes.get_mut(&name).ok_or_else(|| format!("There is no note “{name}”. {}", there(&names)))?.at.go((to.0 as f32, to.1 as f32), now);
                if let Some(note) = self.marks.notes.get_mut(&name) {
                    if std::mem::take(&mut note.beside) {
                        note.at = Glide::still(note.at.to);
                    }
                    note.until = None;
                }
                self.show_marks();
                Ok(Answer::done(format!("Moved note “{name}”.")))
            }
            Op::ClearNote(name) => {
                match name {
                    Some(name) => {
                        if self.marks.notes.remove(&name).is_none() {
                            return Err(format!("There is no note “{name}”. {}", there(&self.marks.names())));
                        }
                    }
                    None => self.marks.notes.clear(),
                }
                self.show_marks();
                Ok(Answer::done("Removed."))
            }
            Op::Screenshot { what, name } => self.screenshot(&what, name.as_deref()),
        }
    }

    /// What was pressed, in a few words.
    fn words(&self, place: &Place, thing: Option<&Thing>) -> String {
        let here = match (thing, place) {
            (Some(thing), _) => Some(thing),
            (None, _) => self.watcher.scene.at(self.at.0, self.at.1).filter(|t| t.item.role.works()),
        };
        match (here, place) {
            (Some(t), _) if t.item.name.is_empty() => format!("[{}] {}", t.number, t.item.role.word()),
            (Some(t), _) => format!("[{}] {} {}", t.number, t.item.role.word(), one_line(&t.item.name, 60)),
            (None, Place::At(x, y)) => format!("{x:.0},{y:.0}"),
            (None, Place::On(screen, x, y)) => format!("{x:.0},{y:.0} on screen {screen}"),
            _ => String::from("it"),
        }
    }

    fn list(&mut self, window: Option<&str>, find: Option<&str>, part: usize) -> Result<Answer, String> {
        self.look()?;
        let seen = if window.is_none() && find.is_none() && part <= 1 {
            self.first()
        } else if let (None, Some(find)) = (window, find) {
            // Searched everywhere, the front window first.
            let open: Vec<u32> = self.watcher.scene.windows.iter().filter(|w| !w.own && !w.window.minimized && w.window.kind != Kind::Back && w.covered < 0.98).map(|w| w.number).collect();
            let found: Vec<String> = open.iter().filter(|n| self.watcher.scene.has(**n, find)).copied().collect::<Vec<_>>().into_iter().map(|n| self.watcher.scene.window_text(n, Some(find), part)).collect();
            if found.is_empty() {
                format!("Nothing in sight matches “{}”. Further down a list or page it is found by pc_scroll with until.", one_line(find, 60))
            } else {
                found.join("\n")
            }
        } else {
            let front = self.works_in().map(|w| w.number);
            let scene = &mut self.watcher.scene;
            let number = match window {
                Some(which) => scene.find_window(which)?.number,
                None => scene.focus().or(front).ok_or("No window is open.")?,
            };
            scene.window_text(number, find, part)
        };
        let mut said = String::new();
        if let Some(problem) = self.watcher.blinded.take() {
            said = format!("(No picture could be taken, so drawn text is missing: {problem})");
        }
        let marks = self.marks.names();
        if !marks.is_empty() {
            said.push_str(&format!("{}Yours on the screen: {marks}.", if said.is_empty() { "" } else { "\n" }));
        }
        Ok(Answer { ok: true, said, seen, ..Answer::default() })
    }

    fn focus(&mut self, window: Option<&str>) -> Result<Answer, String> {
        self.fresh()?;
        let Some(which) = window else {
            self.watcher.scene.set_focus(None);
            return Ok(Answer { ok: true, said: "Everything on the desktop is reported again.".into(), seen: self.watcher.scene.windows_text(), ..Answer::default() });
        };
        let (number, name, own) = {
            let window = self.watcher.scene.find_window(which)?;
            (window.number, called(&window.window), window.own)
        };
        if own {
            return Err(String::from("That is Autumn Natter itself."));
        }
        // What is in it was told already, and what changed since comes with the answer.
        let known = self.watcher.scene.told_of(number);
        self.watcher.scene.set_focus(Some(number));
        if known {
            return Ok(Answer { ok: true, said: format!("Only w{number} {name} is reported from now on. Its list is as you know it."), ..Answer::default() });
        }
        self.told = true;
        let seen = self.watcher.scene.window_text(number, None, 1);
        Ok(Answer { ok: true, said: format!("Only w{number} {name} is reported from now on."), seen, ..Answer::default() })
    }

    /// The part of the desktop a view means.
    fn area_of(&mut self, what: &View) -> Result<(Rect, String), String> {
        self.fresh()?;
        Ok(match what {
            View::Screen => (self.here(), if self.screens().len() > 1 { format!("screen {}", self.screen) } else { "the screen".into() }),
            View::Window(which) => {
                let window = self.watcher.scene.find_window(which)?;
                if window.own {
                    return Err(String::from("That is Autumn Natter itself; there is nothing to look at for you."));
                }
                if window.window.minimized {
                    return Err(format!("w{} is minimized; bring it to the front with pc_open.", window.number));
                }
                (window.window.frame, format!("w{} {}", window.number, called(&window.window)))
            }
            View::Place(place) => {
                let (at, thing) = self.find(place)?;
                match thing {
                    Some(thing) => (thing.item.at.grow(6.0), self.words(place, Some(&thing))),
                    None => (Rect::new(at.0 - 100.0, at.1 - 100.0, 200.0, 200.0), String::from("that place")),
                }
            }
            View::Area([x, y, w, h]) => {
                let area = self.counts_on();
                let ((left, top), (right, bottom)) = (area.inside(*x, *y), area.inside(x + w, y + h));
                (Rect::new(left, top, right - left, bottom - top), String::from("that part"))
            }
        })
    }

    fn look_at(&mut self, what: &View) -> Result<Answer, String> {
        if *what == View::Screen {
            if self.since_screen < 4 {
                return Err(String::from("You looked at the whole screen a moment ago. Search with pc_list and find, or look at one window or thing."));
            }
            self.since_screen = 0;
        }
        let (area, name) = self.area_of(what)?;
        let shown = self.screens().iter().filter_map(|s| s.area.cut(&area)).fold(Rect::default(), |all, r| all.join(&r));
        if shown.w < 2.0 || shown.h < 2.0 {
            return Err(String::from("That is not on any screen."));
        }
        // Another window over it: the picture would show that one.
        let mut said = String::new();
        if let View::Window(which) = what {
            if let Some(covered) = self.watcher.scene.find_window(which).ok().filter(|w| w.covered > 0.3) {
                said = format!("Other windows cover w{} partly; pc_open brings it to the front. ", covered.number);
            }
        }
        let image = self.picture(&shown)?;
        let image = shots::shrink(image, shots::size(shown.w.round() as u32, shown.h.round() as u32, self.wishes.full));
        self.view = Some(shown);
        self.sent = image.dimensions();
        // It is told anew what places count in.
        self.by_screen = false;
        self.lines.clear();
        said.push_str(&if self.wishes.pixels {
            format!("{name}. This picture is {} pixels wide and {} high; x and y now count in its pixels.", self.sent.0, self.sent.1)
        } else {
            format!("{name}. x and y now count from 0 to 1000 in this picture.")
        });
        Ok(Answer { ok: true, said, pictures: vec![Shot { image, about: name }], ..Answer::default() })
    }

    fn open(&mut self, name: &str) -> Result<Answer, String> {
        self.fresh()?;
        self.guard()?;
        let file = super::documents::surely(name).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()));
        let known = match &file {
            // A page that only mentions the name is not the file.
            Some(file) => self.watcher.scene.windows.iter().find(|w| !w.own && w.window.kind != Kind::Back && shows_file(&w.window.title, file)).cloned(),
            None => self.watcher.scene.find_window(name).ok().filter(|w| w.window.kind != Kind::Back).cloned(),
        };
        if known.as_ref().is_some_and(|w| w.own) {
            return Err(String::from("That is Autumn Natter itself."));
        }
        // "w3" and "3" can only be windows.
        let number_only = name.trim().trim_start_matches(['w', 'W']).chars().all(|c| c.is_ascii_digit());
        if number_only && known.is_none() {
            return self.watcher.scene.find_window(name).map(|_| Answer::default());
        }
        if let Some(window) = known {
            if window.window.front && !window.window.minimized {
                self.opened = Some(window.number);
                return Ok(Answer::done(format!("w{} {} is in front already.", window.number, called(&window.window))));
            }
            // A browser that is started again would only open one more window.
            let raised = self.host.raise(&window.window) || (!window.window.app_id.is_empty() && super::programs::comes_forward(&window.window.app) && self.host.open(&window.window.app).is_ok());
            if raised {
                self.wait_for_front(Some(window.number), Duration::from_secs(4))?;
                if self.watcher.scene.window(window.number).is_some_and(|w| w.window.front) {
                    self.opened = Some(window.number);
                    return Ok(Answer::done(format!("Brought w{} {} to the front.", window.number, called(&window.window))));
                }
            }
            if let Some(spot) = self.harmless_spot(window.number) {
                self.click(spot, Press::Left, 1, 0, &[])?;
                self.wait_for_front(Some(window.number), Duration::from_secs(2))?;
                if self.watcher.scene.window(window.number).is_some_and(|w| w.window.front) {
                    self.opened = Some(window.number);
                    return Ok(Answer::done(format!("Clicked w{} {}: it is in front now.", window.number, called(&window.window))));
                }
            }
            return Err(format!("This desktop lets no program bring w{} to the front. Click a part of it that is in sight or its entry in the panel, or press super and choose it there.", window.number));
        }
        let before = self.watcher.scene.windows.iter().map(|w| w.number).max();
        let done = self.host.open(name)?;
        let opened = done.strip_prefix("Opened “").and_then(|d| d.strip_suffix('”')).map(str::to_string);
        if let Some(file) = opened {
            return self.wait_for_file(&done, &file, before);
        }
        self.wait_for_front(None, Duration::from_secs(12))?;
        let new = self.watcher.scene.windows.iter().any(|w| Some(w.number) > before);
        self.opened = self.watcher.scene.front().filter(|w| Some(w.number) > before).map(|w| w.number);
        Ok(Answer::done(if new { format!("{done}.") } else { format!("{done}; its window is not there yet. Use pc_wait.") }))
    }

    /// A file opens in a window of its own or in one that is there already.
    fn wait_for_file(&mut self, done: &str, file: &str, before: Option<u32>) -> Result<Answer, String> {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            self.pause(Duration::from_millis(150))?;
            self.look()?;
            let scene = &self.watcher.scene;
            let new = scene.front().filter(|w| Some(w.number) > before && w.window.front);
            let shown = new.or_else(|| scene.windows.iter().find(|w| !w.own && w.window.kind != Kind::Back && shows_file(&w.window.title, file)));
            if let Some((number, front)) = shown.map(|w| (w.number, w.window.front)) {
                self.settle(2500)?;
                self.opened = Some(number).filter(|_| front);
                return Ok(Answer::done(if front { format!("{done}.") } else { format!("{done}: it is in w{number}, behind another window. pc_open with w{number} brings it to the front.") }));
            }
            if Instant::now() > until {
                return Ok(Answer::done(format!("{done}; no window shows it yet. Use pc_wait, or pc_list to look for it.")));
            }
        }
    }

    /// A place in a window where a click does nothing but bring it to the front: a plain text.
    fn harmless_spot(&self, window: u32) -> Option<(f64, f64)> {
        let scene = &self.watcher.scene;
        let plain = |t: &&Thing| t.window == window && !t.under && matches!(t.item.role, Role::Text | Role::Heading | Role::Seen) && t.item.states.open.is_none();
        let free = |at: &(f64, f64)| {
            let here = scene.window_at(at.0, at.1).map(|w| w.number) == Some(window);
            here && !scene.things.iter().any(|t| t.window == window && !t.under && t.item.role.works() && t.item.at.grow(3.0).has(at.0, at.1))
        };
        scene.things.iter().filter(plain).map(|t| t.spot).find(free)
    }

    /// Until this window, or a new one, is in front.
    fn wait_for_front(&mut self, window: Option<u32>, most: Duration) -> Result<(), String> {
        let before: Vec<u32> = self.watcher.scene.windows.iter().map(|w| w.number).collect();
        let until = Instant::now() + most;
        loop {
            self.pause(Duration::from_millis(150))?;
            self.look()?;
            let front = self.watcher.scene.front().filter(|w| w.window.front).map(|w| (w.number, w.covered));
            if front.is_some_and(|(f, covered)| window.map_or(!before.contains(&f), |w| w == f && (covered < 0.9 || Instant::now() + most > until + Duration::from_secs(1)))) {
                // A program that has just opened still builds its window.
                return self.settle(if window.is_none() { 2500 } else { 700 });
            }
            if Instant::now() > until {
                return Ok(());
            }
        }
    }

    fn no_screen(&self) -> String {
        let names: Vec<String> = self.screens().iter().map(|s| format!("{} ({:.0}×{:.0})", s.number, s.area.w, s.area.h)).collect();
        format!("There is no such screen. There are: {}.", names.join(", "))
    }

    fn change_screen(&mut self, which: &str) -> Result<Answer, String> {
        self.fresh()?;
        let count = self.screens().len();
        let asked = plain(which);
        let digits: String = asked.chars().filter(char::is_ascii_digit).collect();
        let found = if asked == "next" {
            self.screens().iter().find(|s| s.number == self.screen % count + 1)
        } else {
            self.screens().iter().find(|s| plain(&s.name) == asked).or_else(|| self.screens().iter().find(|s| digits.parse() == Ok(s.number)))
        };
        let Some(screen) = found.cloned() else {
            return Err(self.no_screen());
        };
        self.view = None;
        self.fly(screen.area.middle())?;
        self.screen = screen.number;
        Ok(Answer::done(format!("Working on screen {} now ({:.0}×{:.0}).", screen.number, screen.area.w, screen.area.h)))
    }

    fn drag(&mut self, way: &[(Place, u64)], press: Press, with: &[&'static str]) -> Result<Answer, String> {
        let mut points = Vec::new();
        let mut names = Vec::new();
        let mut carried = false;
        for (n, (place, ms)) in way.iter().enumerate() {
            let (at, thing) = self.find(place)?;
            // A thing that is carried elsewhere, not a handle that is pulled or an area that is drawn on.
            carried |= n == 0 && thing.as_ref().is_some_and(|t| !matches!(t.item.role, Role::Slider | Role::Canvas | Role::TextBox | Role::Number | Role::Document | Role::Plain));
            if n == 0 || n + 1 == way.len() {
                self.allowed(at, thing.as_ref())?;
                names.push(match (&thing, place) {
                    (Some(_), _) => self.words(place, thing.as_ref()),
                    (None, Place::At(x, y)) => format!("{x:.0},{y:.0}"),
                    (None, Place::On(screen, x, y)) => format!("{x:.0},{y:.0} on screen {screen}"),
                    _ => String::new(),
                });
            }
            points.push((at, Duration::from_millis(*ms)));
        }
        let button = match press { Press::Left => Button::Left, Press::Right => Button::Right, Press::Middle => Button::Middle };
        self.fly(points[0].0)?;
        self.hold(with, true)?;
        self.show_down(true);
        let moved = (|| {
            self.hands.carries(carried);
            self.hands.press(button, false)?;
            // With a finger things are only picked up after a moment; before that it moves the page.
            self.pause(Duration::from_millis(if carried && self.hands.finger() { 750 } else { 110 }))?;
            let mut from = points[0].0;
            if carried && !self.hands.finger() {
                // A program notices only after a few pixels that something is carried, and a busy one
                // needs a moment more to pick it up.
                let to = points[1].0;
                let part = (9.0 / (to.0 - from.0).hypot(to.1 - from.1).max(1.0)).min(0.4);
                let near = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
                self.follow(&Way::glide(from, near, Duration::from_millis(60)), true)?;
                self.linger(200)?;
                from = near;
            }
            self.follow(&Way::through(from, &points[1..]), true)?;
            // What is dragged over something is often taken only after a moment. Under half a second:
            // after that some file managers open the folder below.
            if carried { self.linger(440) } else { self.pause(Duration::from_millis(140)) }
        })();
        let up = self.hands.release(button);
        self.hands.carries(false);
        self.show_down(false);
        let keys = self.hold(with, false);
        self.clicked = self.watcher.scene.window_at(points[0].0 .0, points[0].0 .1).map(|w| w.number);
        moved.and(up).and(keys)?;
        let mut told = format!("Dragged {} to {}.", names[0], names.last().map_or("", String::as_str));
        if let Some(now) = screen_at(self.screens(), self.at.0, self.at.1).map(|s| s.number).filter(|now| *now != self.screen) {
            self.screen = now;
            self.view = None;
            told.push_str(&format!(" You work on screen {now} now."));
        }
        Ok(Answer::done(told))
    }

    /// Wait with something in the hand. A program may ask itself only at a movement whether it takes
    /// what is held over it, so the pointer trembles by a pixel and ends where it was.
    fn linger(&mut self, ms: u64) -> Result<(), String> {
        let (x, y) = self.at;
        for n in 0..ms / 40 {
            self.hands.go(x + (n % 2) as f64, y)?;
            self.pause(Duration::from_millis(40))?;
        }
        self.hands.go(x, y)
    }

    /// The middle of what the list shows under a heading ("# Ships"): a place for the wheel.
    fn under_heading(&self, name: &str) -> Option<(f64, f64)> {
        let scene = &self.watcher.scene;
        let front = self.works_in().map(|w| w.number);
        let asked = plain(name);
        let of = |exact: bool| {
            let mut all = scene.things.iter().filter(|t| !t.under && Some(t.window) == front && t.item.group.last().is_some_and(|g| if exact { plain(g) == asked } else { holds(g, name) }));
            let area = all.next().map(|first| all.fold(first.item.at, |area, t| area.join(&t.item.at)))?;
            // Between two rows is as good as on one, but not outside the window.
            self.works_in().and_then(|w| area.cut(&w.window.frame)).map(|area| area.middle())
        };
        of(true).or_else(|| of(false)).map(|(x, y)| onto_a_screen(self.screens(), x, y))
    }

    fn scroll(&mut self, at: Option<&Place>, right: i32, down: i32, until: Option<&str>) -> Result<Answer, String> {
        if let Some(place) = at {
            let (to, thing) = match (self.find(place), place) {
                (Err(problem), Place::Named(name)) => (self.under_heading(name).ok_or(problem)?, None),
                (found, _) => found?,
            };
            return self.turn_wheel(to, thing.as_ref(), right, down, until).map(|(answer, _)| answer);
        }
        self.fresh()?;
        let scene = &self.watcher.scene;
        let window = scene.focus().and_then(|f| scene.window(f)).or_else(|| self.works_in()).ok_or("No window is open.")?;
        let (area, number) = (window.window.inside, window.number);
        // Where the model has its pointer, as with a real wheel.
        let pointer = Some(self.at).filter(|at| (self.clicked.is_some() || self.scrolled.is_some()) && scene.window_at(at.0, at.1).is_some_and(|w| w.number == number));
        // The largest list or page; without one the middle of the window.
        let large = scene
            .things
            .iter()
            .filter(|t| t.window == number && !t.under && matches!(t.item.role, Role::Document | Role::List | Role::Table | Role::Tree | Role::TextBox | Role::Canvas) && t.item.at.area() > area.area() * 0.2)
            .max_by(|a, b| a.item.at.area().total_cmp(&b.item.at.area()))
            .and_then(|t| t.item.at.cut(&area));
        let middle = large.unwrap_or(area).middle();
        let middle = onto_a_screen(self.screens(), middle.0, middle.1);
        if let Some(pointer) = pointer {
            let (answer, moved) = self.turn_wheel(pointer, None, right, down, until)?;
            if moved || (pointer.0 - middle.0).hypot(pointer.1 - middle.1) < 30.0 {
                return Ok(answer);
            }
        }
        self.turn_wheel(middle, None, right, down, until).map(|(answer, _)| answer)
    }

    /// The wheel over a place, and whether anything moved or what was looked for is there.
    fn turn_wheel(&mut self, to: (f64, f64), thing: Option<&Thing>, right: i32, down: i32, until: Option<&str>) -> Result<(Answer, bool), String> {
        self.allowed(to, thing.filter(|t| !t.item.states.disabled))?;
        self.fly(to)?;
        self.scrolled = Some(to);
        let steps = right.abs().max(down.abs());
        let already = until.is_some_and(|words| self.in_sight(words));
        if already {
            return Ok((Answer::done(format!("“{}” is in sight already; nothing was scrolled.", until.unwrap_or(""))), true));
        }
        let window = self.watcher.scene.window_at(to.0, to.1).map(|w| w.number);
        let most = if until.is_some() { steps.max(60) } else { steps };
        let start = self.sight(window);
        let start_names = self.names(&start);
        let mut mark = start.clone();
        let (mut turned, mut looked, mut stride, mut still, mut careful) = (0, 0, 1, false, false);
        while turned < most {
            self.guard()?;
            self.hands.wheel(right.signum(), down.signum())?;
            turned += 1;
            self.pause(Duration::from_millis(32))?;
            if let Some(words) = until.filter(|_| turned - looked >= stride || turned == most) {
                self.settle(500)?;
                if careful {
                    self.stand_still(window)?;
                }
                if self.in_sight(words) && self.stays(words, window, (right.signum(), down.signum()))? {
                    return Ok((Answer::done(format!("Scrolled {turned} steps: “{}” is in sight.", one_line(words, 60))), true));
                }
                let now = self.sight(window);
                if now == mark && !still {
                    // A program that is busy scrolls late: one more turn before this counts as the end.
                    still = true;
                    self.pause(Duration::from_millis(180))?;
                    (looked, stride) = (turned, 1);
                    continue;
                }
                if now == mark {
                    return Ok((Answer::done(format!("This is the end, and “{}” did not come.", one_line(words, 60))), now != start));
                }
                // Where only the picture tells, rows are not known well enough to skip any.
                let silent = self.watcher.scene.window_at(to.0, to.1).is_some_and(|w| w.silent.is_some());
                let mut now = now;
                if !careful && !silent && passed_unread(&mark, &now, down == 0) {
                    // It glides on after the wheel, and so past rows that nobody read: back to where
                    // these begin, and from there one step at a time.
                    careful = true;
                    for _ in 0..12 {
                        self.hands.wheel(-right.signum(), -down.signum())?;
                        self.stand_still(window)?;
                        if self.in_sight(words) && self.drawn_there(words, window)? {
                            return Ok((Answer::done(format!("Scrolled {turned} steps: “{}” is in sight.", one_line(words, 60))), true));
                        }
                        now = self.sight(window);
                        if !passed_unread(&mark, &now, down == 0) {
                            break;
                        }
                    }
                }
                stride = if silent || careful { 1 } else { steps_a_look(&mark, &now, turned - looked, down == 0) };
                (mark, looked, still) = (now, turned, false);
            }
        }
        if let Some(words) = until {
            return Ok((Answer::done(format!("Scrolled {turned} steps; “{}” is not in sight yet.", one_line(words, 60))), true));
        }
        self.settle(700)?;
        let now = self.sight(window);
        if now == start {
            return Ok((Answer::done("Nothing moved: this is the end, or it does not scroll here."), false));
        }
        let way = if down > 0 { "down" } else if down < 0 { "up" } else if right > 0 { "right" } else { "left" };
        let unread = if passed_unread(&start, &now, down == 0) { unread(&start_names, &self.names(&now), down < 0 || right < 0) } else { String::new() };
        Ok((Answer::done(format!("Scrolled {way}.{unread}")), true))
    }

    /// Programs that glide are still moving when the words are first seen, and may carry them out
    /// again: wait until all stands still, and go back a little if need be.
    fn stays(&mut self, words: &str, window: Option<u32>, way: (i32, i32)) -> Result<bool, String> {
        for back in 0..9 {
            if back > 0 {
                self.hands.wheel(-way.0, -way.1)?;
            }
            self.stand_still(window)?;
            if self.in_sight(words) && self.drawn_there(words, window)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A browser can tell its list a good while later than it draws it: wait until the words are where
    /// the list says they are, in two looks one after the other. False: they went out of sight again.
    fn drawn_there(&mut self, words: &str, window: Option<u32>) -> Result<bool, String> {
        let mut agreed = false;
        for _ in 0..14 {
            let there = |t: &&Thing| window.is_none_or(|w| t.window == w) && !t.under && t.item.role != Role::Seen && holds(&t.item.name, words);
            let Some(thing) = self.watcher.scene.things.iter().find(there).cloned() else { return Ok(self.in_sight(words)) };
            let now = self.watcher.stands(&thing) != Some(false);
            if now && agreed {
                return Ok(true);
            }
            agreed = now;
            self.pause(Duration::from_millis(150))?;
            self.look()?;
        }
        Ok(self.in_sight(words))
    }

    /// Wait until nothing in the window moves. A turn of the wheel may show only after a while, so
    /// standing still means for a while.
    fn stand_still(&mut self, window: Option<u32>) -> Result<(), String> {
        let (mut mark, mut since, until) = (self.sight(window), Instant::now(), Instant::now() + Duration::from_millis(2500));
        while since.elapsed() < Duration::from_millis(400) && Instant::now() < until {
            self.pause(Duration::from_millis(60))?;
            self.look()?;
            let now = self.sight(window);
            if now != mark {
                (mark, since) = (now, Instant::now());
            }
        }
        Ok(())
    }

    /// Which thing of a window is where: the same as long as nothing moved.
    fn sight(&self, window: Option<u32>) -> Vec<(u32, i64, i64)> {
        self.watcher.scene.things.iter().filter(|t| window.is_none_or(|w| t.window == w)).map(|t| (t.number, t.item.at.x.round() as i64, t.item.at.y.round() as i64)).collect()
    }

    /// What these things are called, from the top down.
    fn names(&self, sight: &[(u32, i64, i64)]) -> Vec<(u32, String)> {
        let mut all: Vec<&(u32, i64, i64)> = sight.iter().collect();
        all.sort_by_key(|(_, x, y)| (*y, *x));
        all.iter().filter_map(|(number, ..)| self.watcher.scene.things.iter().find(|t| t.number == *number)).map(|t| (t.number, one_line(&t.item.name, 40))).collect()
    }

    fn in_sight(&self, words: &str) -> bool {
        let scene = &self.watcher.scene;
        match scene.focus() {
            Some(focus) => scene.has(focus, words),
            None => scene.windows.iter().filter(|w| !w.own).any(|w| scene.has(w.number, words)),
        }
    }

    /// The window that gets the keys, when it may.
    fn keys_go_to(&mut self) -> Result<Option<Thing>, String> {
        self.fresh()?;
        self.guard()?;
        let scene = &self.watcher.scene;
        if let Some(window) = scene.windows.iter().find(|w| w.window.front) {
            if window.own {
                return Err(String::from("Autumn Natter's own window is in front, so the keys would go into this chat. Click the window you mean first, or use pc_open."));
            }
            if rules::is_security_prompt(&window.window) {
                return Err(format!("Nothing was typed: {}", rules::SECURITY));
            }
        }
        if self.hands.keys_go().is_some() {
            let window = self.works_in().map(|w| w.number);
            return Ok(self.watcher.scene.things.iter().find(|t| Some(t.window) == window && t.item.states.focused).cloned());
        }
        Ok(scene.keyboard().cloned())
    }

    fn type_text(&mut self, text: &str, replace: bool, submit: bool) -> Result<Answer, String> {
        let keyboard = self.keys_go_to()?;
        match &keyboard {
            Some(t) if t.item.states.read_only && t.item.role.takes_text() => return Err(format!("[{}] {} can only be read. Nothing was typed.", t.number, one_line(&t.item.name, 50))),
            Some(t) if matches!(t.item.role, Role::Button | Role::Link | Role::Checkbox | Role::Radio | Role::Switch | Role::Toggle | Role::Slider | Role::Tab | Role::MenuItem) => {
                return Err(format!("The keyboard is on [{}] {} {}, which takes no text. Click the text box first. Nothing was typed.", t.number, t.item.role.word(), one_line(&t.item.name, 50)));
            }
            Some(t) if t.item.role.takes_text() || matches!(t.item.role, Role::Choice | Role::Cell | Role::Canvas) => {}
            // Something else has it, or the program does not say what: where the model clicked, it can
            // type. One without a list has only its window, a terminal for example.
            _ => {
                let front = self.works_in();
                let silent = front.is_some_and(|w| w.silent.is_some());
                let number = front.map(|w| w.number);
                if number.is_none() || (self.clicked != number && !(silent && self.opened == number)) {
                    return Err(String::from("No text box has the keyboard. Click the one you mean first. Nothing was typed."));
                }
            }
        }
        let into = self.works_in().map(|w| w.window.clone()).unwrap_or_default();
        let whole = self.hands.can_type(text, &into).map_err(|problem| format!("{problem} Nothing was typed."))?;
        if replace {
            let one_line = keyboard.as_ref().is_some_and(|t| t.item.role.takes_text() && !t.item.states.many_lines);
            if cfg!(target_os = "macos") && one_line {
                // On macOS cmd+a is an entry of a program's Edit menu, and a small program may have none.
                self.chord(&Chord { mods: vec!["cmd"], key: Some("left".into()) })?;
                self.chord(&Chord { mods: vec!["shift", "cmd"], key: Some("right".into()) })?;
            } else {
                self.chord(&Chord { mods: vec![if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }], key: Some("a".into()) })?;
            }
            self.pause(Duration::from_millis(60))?;
            if text.is_empty() {
                self.chord(&Chord { mods: Vec::new(), key: Some("backspace".into()) })?;
            }
        }
        // As quick as a good typist, and quicker the longer it is: nobody watches a page being typed.
        let letters: Vec<char> = text.replace("\r\n", "\n").chars().collect();
        let each = Duration::from_secs_f64((1.0 / 30.0f64).min(3.5 / letters.len().max(1) as f64));
        let at_once = if whole { letters.len().max(1) } else { ((0.012 / each.as_secs_f64()).ceil() as usize).max(1) };
        for part in letters.chunks(at_once) {
            if self.stop.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
            self.hands.text(&part.iter().collect::<String>())?;
            std::thread::sleep(if whole { Duration::from_millis(60) } else { each * part.len() as u32 });
        }
        if submit {
            self.pause(Duration::from_millis(60))?;
            self.chord(&Chord { mods: Vec::new(), key: Some("enter".into()) })?;
        }
        let into = keyboard.filter(|t| t.item.role.takes_text()).map_or_else(String::new, |t| {
            let name = one_line(&t.item.name, 40);
            format!(" into [{}] {}", t.number, if name.is_empty() { t.item.role.word() } else { &name })
        });
        Ok(Answer::done(format!("Typed {} letters{into}{}.", letters.len(), if submit { " and pressed enter" } else { "" })))
    }

    fn chord(&mut self, chord: &Chord) -> Result<(), String> {
        self.hold(&chord.mods, true)?;
        let mut done = Ok(());
        if let Some(key) = &chord.key {
            done = self.hands.key(key, true);
            std::thread::sleep(Duration::from_millis(18));
            done = done.and(self.hands.key(key, false));
        } else {
            std::thread::sleep(Duration::from_millis(40));
        }
        let up: Vec<&'static str> = chord.mods.iter().rev().copied().collect();
        done.and(self.hold(&up, false))
    }

    fn press_keys(&mut self, chords: &[Chord], times: u32) -> Result<Answer, String> {
        rules::keys_allowed(chords, self.wishes.dangerous)?;
        self.keys_go_to()?;
        for _ in 0..times {
            for chord in chords {
                if self.stop.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                self.chord(chord)?;
                std::thread::sleep(Duration::from_millis(35));
            }
        }
        let names: Vec<String> = chords.iter().map(|chord| super::about::called(&chord_text(chord), super::about::logo_key())).collect();
        Ok(Answer::done(format!("Pressed {}{}.", names.join(" "), if times > 1 { format!(" {times} times") } else { String::new() })))
    }

    fn wait(&mut self, ms: u64, until: Option<&str>, gone: bool) -> Result<Answer, String> {
        let started = Instant::now();
        let most = Duration::from_millis(ms);
        const CUT: &str = "The waiting was cut short: the user wrote something.";
        self.hurry.store(false, Ordering::Relaxed);
        let Some(words) = until else {
            while started.elapsed() < most && !self.hurry.load(Ordering::Relaxed) {
                self.pause(Duration::from_millis(100).min(most.saturating_sub(started.elapsed())))?;
            }
            if self.hurry.load(Ordering::Relaxed) {
                return Ok(Answer::done(CUT));
            }
            self.look()?;
            return Ok(Answer::done(format!("Waited {:.1} s.", started.elapsed().as_secs_f64())));
        };
        loop {
            self.look()?;
            if self.in_sight(words) != gone {
                return Ok(Answer::done(format!("“{}” {} after {:.1} s.", one_line(words, 60), if gone { "is gone" } else { "is there" }, started.elapsed().as_secs_f64())));
            }
            if self.hurry.load(Ordering::Relaxed) {
                return Ok(Answer::done(CUT));
            }
            if started.elapsed() >= most {
                return Err(format!("“{}” {} after {:.0} s.", one_line(words, 60), if gone { "is still there" } else { "did not appear" }, most.as_secs_f64()));
            }
            self.pause(Duration::from_millis(350).min(most.saturating_sub(started.elapsed())))?;
        }
    }

    // ---- for the user to see ----------------------------------------------------------------

    fn need_stage(&self) -> Result<(), String> {
        match &self.stage {
            Some(stage) => match stage.problem() {
                Some(problem) => Err(format!("Nothing can be drawn over this desktop: {problem}")),
                None => Ok(()),
            },
            None => Err(String::from("Nothing can be drawn over this desktop.")),
        }
    }

    fn now(&self) -> f64 {
        self.stage.as_ref().map_or(0.0, Stage::now)
    }

    fn show_marks(&self) {
        if let Some(stage) = &self.stage {
            stage.marks(&self.marks);
        }
    }

    fn accent(&self) -> Color {
        let c = design(&self.wishes.taste.pointer).accent;
        [c[0], c[1], c[2], 255]
    }

    /// The pen goes to the first point and draws; it is finished when this returns.
    #[allow(clippy::too_many_arguments)]
    fn draw_line(&mut self, drawing: &str, points: Vec<P>, color: Option<Color>, width: f32, ms: u64, closed: bool, fill: Option<Color>) -> Result<u32, String> {
        self.need_stage()?;
        let first = points.first().copied().ok_or("A line needs points.")?;
        self.fly_pen((f64::from(first.0), f64::from(first.1)))?;
        let color = color.unwrap_or_else(|| self.accent());
        let line = Line { number: 0, points, color, width, closed, fill, from: self.now() + 0.01, seconds: ms as f32 / 1000.0 };
        let end = if closed { first } else { line.points.last().copied().unwrap_or(first) };
        let number = self.marks.add_line(drawing, line);
        self.show_marks();
        self.pause(Duration::from_millis(ms + 15))?;
        self.pen_done((f64::from(end.0), f64::from(end.1)));
        Ok(number)
    }

    fn fly_pen(&mut self, to: (f64, f64)) -> Result<(), String> {
        let far = (to.0 - self.at.0).hypot(to.1 - self.at.1);
        let way = Way::glide(self.at, to, flight(far));
        if let Some(stage) = &self.stage {
            stage.dot(true);
            stage.go(way.clone());
        }
        // Only the drawn pointer goes: the desktop below notices nothing.
        self.pause(way.long())?;
        self.stand(to);
        Ok(())
    }

    fn pen_done(&mut self, at: (f64, f64)) {
        self.stand(at);
        if let Some(stage) = &self.stage {
            stage.dot(false);
            // A short line can be finished between two pictures.
            stage.go(Way::glide(at, at, Duration::ZERO));
        }
    }

    fn highlight(&mut self, drawing: &str, what: &[Place], areas: &[[f64; 4]], color: Option<Color>) -> Result<Answer, String> {
        self.need_stage()?;
        let mut boxes = Vec::new();
        for place in what {
            let (at, thing) = self.find(place)?;
            boxes.push(thing.map_or(Rect::new(at.0 - 20.0, at.1 - 20.0, 40.0, 40.0), |t| t.item.at));
        }
        for area in areas {
            boxes.push(self.area_of(&View::Area(*area))?.0);
        }
        let count = boxes.len();
        // One after the other, but not slower than somebody can wait for.
        let ms = (1800 / count as u64).clamp(60, 280);
        for area in boxes {
            // A little wider, so that the line covers nothing of it.
            let r = area.grow(4.0);
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            self.draw_line(drawing, vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], color, 3.0, ms, true, None)?;
        }
        Ok(Answer::done(format!("{count} box{} drawn in “{drawing}”.", if count == 1 { "" } else { "es" })))
    }

    fn erase(&mut self, drawing: Option<&str>, line: Option<u32>) -> Result<Answer, String> {
        match (drawing, line) {
            (None, _) => self.marks.drawings.clear(),
            (Some(name), line) => {
                let names = self.marks.names();
                let one = self.marks.drawings.get_mut(name).ok_or_else(|| format!("There is no drawing “{name}”. {}", there(&names)))?;
                if let Some(number) = line {
                    let before = one.lines.len();
                    one.lines.retain(|l| l.number != number);
                    if one.lines.len() == before {
                        return Err(format!("“{name}” has no line {number}. {}", there(&names)));
                    }
                }
                if line.is_none() || one.lines.is_empty() {
                    self.marks.drawings.remove(name);
                }
            }
        }
        self.show_marks();
        Ok(Answer::done("Erased."))
    }

    #[allow(clippy::too_many_arguments)]
    fn note(&mut self, name: &str, text: &str, at: Option<&Place>, color: Option<Color>, size: Option<f32>, bold: Option<bool>, append: bool, last: bool) -> Result<Answer, String> {
        self.need_stage()?;
        let mut about = None;
        let to = match at {
            Some(place) => {
                let (at, thing) = self.find(place)?;
                about = Some(thing.as_ref().map_or(Rect::new(at.0 - 8.0, at.1 - 8.0, 16.0, 16.0), |t| t.item.at));
                // Beside a thing, not on it.
                Some(thing.map_or(at, |t| (t.item.at.x, t.item.at.bottom() + 8.0)))
            }
            None => None,
        };
        let (text, thing) = self.without_numbers(&bare(text));
        if name == SAYS {
            return Ok(self.tell(&text, about.or(thing), color, append, last));
        }
        let old = self.marks.notes.get(name).cloned();
        let here = self.here();
        let place = to.map(|t| (t.0 as f32, t.1 as f32)).or(old.as_ref().map(|o| o.at.to)).unwrap_or(((here.x + here.w * 0.05) as f32, (here.y + here.h * 0.08) as f32));
        let (before, already) = match (&old, append) {
            (Some(old), true) => (old.text.clone(), old.text.chars().count()),
            _ => (String::new(), 0),
        };
        let whole = format!("{before}{text}");
        let new = whole.chars().count().saturating_sub(already);
        // At a hand's speed when it is short; a long one is there after four seconds.
        let quick = 40.0f32.max(new as f32 / 4.0);
        let number = self.marks.number();
        let wide = (here.w as f32 * 0.42).max(240.0);
        // Not over the right or the lower edge of its screen.
        let corner = (place.0.min((here.right() - 80.0) as f32).max(here.x as f32), place.1.min((here.bottom() - 50.0) as f32).max(here.y as f32));
        let corner = if to.is_some() || old.is_some() { place } else { corner };
        let note = Note {
            number,
            at: Glide::still(corner),
            text: whole,
            color: color.or(old.as_ref().map(|o| o.color)).unwrap_or([0xFF, 0xF1, 0xD6, 255]),
            size: size.or(old.as_ref().map(|o| o.size)).unwrap_or(22.0),
            bold: bold.or(old.as_ref().map(|o| o.bold)).unwrap_or(false),
            wide,
            from: self.now() + 0.01,
            already,
            quick,
            spoken: false,
            beside: false,
            until: None,
        };
        let long = note.seconds();
        self.fly_pen((f64::from(corner.0) + 12.0, f64::from(corner.1) + 24.0))?;
        let mut note = note;
        note.from = self.now() + 0.01;
        let end = note.caret(f64::MAX, &Fonts::default());
        self.marks.notes.insert(name.to_string(), note);
        self.show_marks();
        self.pause(Duration::from_secs_f32(long + 0.05))?;
        self.pen_done((f64::from(corner.0 + end.0), f64::from(corner.1 + end.1)));
        Ok(Answer::done(format!("Note “{name}” written.")))
    }

    /// The user does not see the numbers of the list: their names stand there instead. With the
    /// place of the first thing.
    fn without_numbers(&self, text: &str) -> (String, Option<Rect>) {
        let (text, mut first) = self.without_bare_numbers(text);
        let text = text.as_str();
        let (mut out, mut rest) = (String::new(), text);
        while let Some(open) = rest.find('[') {
            let (head, tail) = rest.split_at(open);
            out.push_str(head);
            let known = tail.find(']').and_then(|end| Some((end, tail[1..end].parse::<u32>().ok()?))).and_then(|(end, n)| Some((end, self.watcher.scene.things.iter().find(|t| t.number == n)?)));
            let Some((end, thing)) = known else {
                out.push('[');
                rest = &tail[1..];
                continue;
            };
            first = first.or(Some(thing.item.at));
            let name = one_line(&thing.item.name, 40);
            // "The Save button is [11]": the words stand beside it.
            let told = name.is_empty() || text.to_lowercase().contains(&name.to_lowercase());
            rest = &tail[end + 1..];
            if !told {
                out.push_str(&format!("“{name}”"));
            } else if [" is ", " at ", " in "].iter().any(|word| out.ends_with(word)) && !rest.starts_with(|c: char| c == ' ') {
                out.push_str("here");
            } else {
                // "Button [11] Save": the name stands there already.
                out.truncate(out.trim_end().len());
            }
        }
        (out + rest, first)
    }

    /// "Button 11", where 11 is a button of the list.
    fn without_bare_numbers(&self, text: &str) -> (String, Option<Rect>) {
        let low = text.to_lowercase();
        for thing in &self.watcher.scene.things {
            let kind = thing.item.role.word();
            let said = format!("{kind} {}", thing.number);
            // (Small letters of a few languages are longer than their large ones: then the places differ.)
            let Some(at) = low.find(&said).filter(|_| low.len() == text.len()) else { continue };
            let end = at + said.len();
            let whole = !text[end..].starts_with(|c: char| c.is_alphanumeric()) && !text[..at].ends_with(|c: char| c.is_alphanumeric());
            if !whole || !text.is_char_boundary(at) || text[end..].trim_start().starts_with("of ") {
                continue;
            }
            let name = one_line(&thing.item.name, 40);
            let instead = if name.is_empty() || low.contains(&name.to_lowercase()) {
                format!("{} {kind}", if text[at..].starts_with(char::is_uppercase) { "This" } else { "this" })
            } else {
                format!("“{name}”")
            };
            return (format!("{}{instead}{}", &text[..at], &text[end..]), Some(thing.item.at));
        }
        (text.to_string(), None)
    }

    /// What the model says to the user, while it goes on working: in a free place near what it is
    /// about, else beside its companion. Remarks go when they were read, a question stays.
    fn tell(&mut self, text: &str, about: Option<Rect>, color: Option<Color>, append: bool, last: bool) -> Answer {
        let (size, now) = (21.0, self.now());
        let old = self.marks.notes.get(SAYS).filter(|n| n.until.is_none_or(|u| u > now)).cloned();
        let kept = old.as_ref().filter(|_| append);
        let (before, already) = kept.map_or((String::new(), 0), |old| (format!("{}\n", old.text), old.text.chars().count() + 1));
        let mut whole = format!("{before}{text}");
        let about = about.or(self.about);
        let screen = about.and_then(|r| screen_of(self.screens(), &r)).map_or_else(|| self.here(), |s| s.area);
        let fonts = Fonts::default();
        let mut wide = (screen.w as f32 * 0.27).clamp(240.0, 480.0);
        // As much as can be shown without hiding the desktop; the window has all of it.
        let most = (((screen.h * 0.6) as f32 / (size * 1.32)) as usize).max(3);
        let mut lines = fonts.wrap(&whole, size, false, wide);
        if lines.len() > 6 {
            wide = (screen.w as f32 * 0.36).clamp(300.0, 640.0);
            lines = fonts.wrap(&whole, size, false, wide);
        }
        let mut cut = "";
        if let Some((start, _)) = lines.get(most) {
            whole = whole.chars().take(start.saturating_sub(1)).collect::<String>().trim_end().to_string() + " …";
            cut = " Only the beginning fits on the screen: say it shorter.";
        }
        let letters = whole.chars().count();
        let asks = whole.lines().any(|line| line.trim_end().ends_with('?'));
        let mut note = Note {
            number: self.marks.number(),
            at: Glide::still((0.0, 0.0)),
            quick: 45.0f32.max(letters.saturating_sub(already) as f32 / 3.0),
            text: whole,
            color: color.unwrap_or([0xFF, 0xF1, 0xD6, 255]),
            size,
            bold: false,
            wide,
            from: now + 0.01,
            already,
            spoken: true,
            beside: true,
            until: None,
        };
        // Nobody waits for the last words, so there is more time to find them.
        let read = 2.5 + 0.07 * letters as f64 + if last { 5.0 } else { 0.0 };
        note.until = (!asks).then_some(note.from + f64::from(note.seconds()) + read);
        if let Some(old) = kept {
            (note.at, note.beside) = (old.at, old.beside);
        } else if let Some(about) = about {
            let at = self.room_for(&note, &about, &screen);
            (note.at, note.beside) = (Glide::still((at.x as f32, at.y as f32)), false);
        }
        self.marks.notes.insert(SAYS.to_string(), note);
        self.show_marks();
        Answer::done(format!("The user reads it on the screen.{cut}"))
    }

    /// Where these words hide the least of what is on the screen.
    fn room_for(&self, note: &Note, about: &Rect, screen: &Rect) -> Rect {
        let scene = &self.watcher.scene;
        let part = |area: &Rect| area.area() / screen.area().max(1.0);
        // What fills the screen is only the ground, and of a large box only its text counts.
        let mut taken: Vec<(Rect, f64)> = Vec::new();
        for thing in scene.things.iter().filter(|t| !t.under) {
            let at = thing.item.at;
            match &thing.item.value {
                Some(value) if part(&at) > 0.05 => {
                    let (rows, wide) = (value.lines().count() as f64, value.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64);
                    taken.push((Rect::new(at.x, at.y, at.w.min(50.0 + wide * 10.0), at.h.min(12.0 + rows * 24.0)), 1.0));
                    taken.push((at, 0.04));
                }
                _ if part(&at) < 0.12 => taken.push((at, 1.0)),
                _ if part(&at) < 0.5 => taken.push((at, 0.3)),
                _ => {}
            }
        }
        // Nobody knows what stands in a window that tells nothing.
        taken.extend(scene.windows.iter().filter(|w| w.silent.is_some() && !w.window.minimized && w.covered < 0.9).map(|w| (w.window.frame, 0.25)));
        // (What it says of a whole window may stand in it, where there is room.)
        if part(about) < 0.12 {
            taken.push((*about, 1.5));
        }
        taken.push((Rect::new(self.at.0 - 14.0, self.at.1 - 14.0, 40.0, 40.0), 1.5));
        if self.wishes.taste.companion.is_some() {
            taken.push((companion_at(self.wishes.taste.corner, (250.0, 130.0), screen), 1.0));
        }
        taken.extend(self.marks.drawings.values().flat_map(drawn).map(|line| (line, 1.0)));
        let fonts = Fonts::default();
        let size = |n: &Note| n.room(&fonts);
        taken.extend(self.marks.notes.values().filter(|n| !n.spoken).map(|n| (Rect::new(f64::from(n.at.to.0), f64::from(n.at.to.1), f64::from(size(n).0), f64::from(size(n).1)), 1.5)));
        let (w, h) = size(note);
        super::free::place((f64::from(w.ceil()), f64::from(h.ceil())), about, screen, &taken)
    }

    /// Words that stand where the pointer goes find another place.
    fn words_aside(&mut self, to: (f64, f64)) {
        let now = self.now();
        let Some(note) = self.marks.notes.get(SAYS).filter(|n| n.spoken && !n.beside && n.until.is_none_or(|u| u > now)) else { return };
        let (w, h) = note.room(&Fonts::default());
        if !Rect::new(f64::from(note.at.to.0), f64::from(note.at.to.1), f64::from(w), f64::from(h)).grow(12.0).has(to.0, to.1) {
            return;
        }
        let screen = screen_at(self.screens(), to.0, to.1).map_or_else(|| self.here(), |s| s.area);
        let at = self.room_for(note, &Rect::new(to.0 - 30.0, to.1 - 20.0, 60.0, 40.0), &screen);
        if let Some(note) = self.marks.notes.get_mut(SAYS) {
            note.at.go((at.x as f32, at.y as f32), now);
        }
        self.show_marks();
    }

    /// Whether what the model says can be shown on this desktop.
    pub fn speaks(&self) -> bool {
        self.need_stage().is_ok()
    }

    /// What it said last goes; notes it put beside things stay.
    pub fn hush(&mut self) {
        if self.marks.notes.get(SAYS).is_some_and(|n| n.spoken) {
            self.marks.notes.remove(SAYS);
            self.show_marks();
        }
    }

    fn screenshot(&mut self, what: &View, name: Option<&str>) -> Result<Answer, String> {
        let (area, shown) = self.area_of(what)?;
        let area = self.screens().iter().filter_map(|s| s.area.cut(&area)).fold(Rect::default(), |all, r| all.join(&r));
        if area.w < 4.0 || area.h < 4.0 {
            return Err(String::from("That is too small, or on no screen."));
        }
        if let Some(stage) = &self.stage {
            stage.frame(Some((area, false)));
            self.pause(Duration::from_millis(320))?;
            stage.frame(None);
        }
        let image = self.picture(&area)?;
        if let Some(stage) = &self.stage {
            stage.frame(Some((area, true)));
            std::thread::sleep(Duration::from_millis(260));
            stage.frame(None);
        }
        let folder = self.wishes.pictures.clone();
        std::fs::create_dir_all(&folder).map_err(|e| format!("The folder {} cannot be made: {e}", folder.display()))?;
        let stem: String = name.unwrap_or("Screenshot").trim_end_matches(".png").chars().map(|c| if c.is_alphanumeric() || " -_.,()".contains(c) { c } else { '-' }).take(80).collect();
        let stem = stem.trim_matches(['.', ' ']);
        let stem = if stem.is_empty() { "Screenshot" } else { stem };
        let path = (1..10_000).map(|n| folder.join(if n == 1 { format!("{stem}.png") } else { format!("{stem} {n}.png") })).find(|p| !p.exists()).ok_or("There are too many pictures with this name.")?;
        image.save_with_format(&path, image::ImageFormat::Png).map_err(|e| format!("The picture could not be saved: {e}"))?;
        Ok(Answer { ok: true, said: format!("A picture of {shown} is saved as {}.", path.display()), saved: Some(path), ..Answer::default() })
    }
}

/// The areas the lines of a drawing take up.
fn drawn(drawing: &Drawing) -> Vec<Rect> {
    let by = drawing.shift.to;
    drawing.lines.iter().map(Line::room).map(|(l, t, r, b)| Rect::new(f64::from(l + by.0), f64::from(t + by.1), f64::from(r - l), f64::from(b - t))).collect()
}

fn there(names: &str) -> String {
    if names.is_empty() { String::from("Nothing of yours is on the screen.") } else { format!("There are {names}.") }
}

/// Whether so much was scrolled at once that nothing of what was in sight is left: then something may
/// lie between that nobody read. What still tells the two looks together is a row that was there before
/// and moved along with the list. A button that goes elsewhere in the same moment tells nothing.
fn passed_unread(before: &[(u32, i64, i64)], after: &[(u32, i64, i64)], across: bool) -> bool {
    let (along, aside) = (|t: &(u32, i64, i64)| if across { t.1 } else { t.2 }, |t: &(u32, i64, i64)| if across { t.2 } else { t.1 });
    let only = |one: &[(u32, i64, i64)], other: &[(u32, i64, i64)]| -> Vec<i64> { one.iter().filter(|t| !other.iter().any(|o| o.0 == t.0)).map(along).collect() };
    let (gone, new) = (only(before, after), only(after, before));
    if gone.len() < 3 || new.len() < 3 {
        return false;
    }
    // Where the rows lie. The last one may stand out a little.
    let (low, high) = gone.iter().chain(&new).fold((i64::MAX, i64::MIN), |(low, high), at| (low.min(*at), high.max(*at)));
    let edge = (high - low) / 4;
    let among = |at: i64| (low - edge..=high + edge).contains(&at);
    !before.iter().any(|b| after.iter().any(|a| a.0 == b.0 && (along(a) - along(b)).abs() > 2 && (aside(a) - aside(b)).abs() <= 2 && among(along(a)) && among(along(b))))
}

/// Between which two things of a list nothing was read. `up`: the way back.
fn unread(before: &[(u32, String)], after: &[(u32, String)], up: bool) -> String {
    let only = |one: &[(u32, String)], other: &[(u32, String)]| -> Vec<String> { one.iter().filter(|(n, name)| !name.is_empty() && !other.iter().any(|(m, _)| m == n)).map(|(_, name)| name.clone()).collect() };
    let (upper, lower) = if up { (only(after, before), only(before, after)) } else { (only(before, after), only(after, before)) };
    match (upper.last(), lower.first()) {
        (Some(last), Some(first)) => format!(" What lies between “{last}” and “{first}” went by unread: to find something there, scroll with until and its words."),
        _ => String::from(" What lies between went by unread: to find something, scroll with until and its words."),
    }
}

/// How many steps of the wheel may go by before the next look, so that no row of the list goes by
/// unseen: what moved last tells how far a step goes and how high the list is.
fn steps_a_look(before: &[(u32, i64, i64)], after: &[(u32, i64, i64)], steps: i32, across: bool) -> i32 {
    let along = |one: &(u32, i64, i64)| if across { one.1 } else { one.2 };
    let moved: Vec<(i64, i64)> = after.iter().filter_map(|a| before.iter().find(|b| b.0 == a.0).map(|b| (along(b), along(a)))).filter(|(b, a)| a != b).collect();
    let mut far: Vec<i64> = moved.iter().map(|(b, a)| (a - b).abs()).collect();
    far.sort_unstable();
    // Nothing of what was there is there still: every step goes by a whole list.
    let Some(far) = far.get(far.len() / 2).copied() else { return 1 };
    let places = || moved.iter().flat_map(|(b, a)| [*b, *a]);
    let high = places().max().unwrap_or(0) - places().min().unwrap_or(0);
    let one = (far / i64::from(steps.max(1))).max(1);
    (high * 7 / 10 / one).clamp(1, 5) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_way_at_once_is_told_to_have_skipped_something() {
        // A heading that stays (1) and rows of a list.
        let rows = |from: u32| std::iter::once((1, 0, 0)).chain((0..5).map(|n| (from + n, 10, 20 + i64::from(n) * 20))).collect::<Vec<_>>();
        assert!(passed_unread(&rows(10), &rows(40), false));
        // One row is in sight before and after: nothing was missed.
        assert!(!passed_unread(&rows(10), &rows(14), false));
        assert!(!passed_unread(&rows(10), &rows(10), false));
    }

    #[test]
    fn a_button_that_moves_elsewhere_does_not_hide_rows_that_went_by() {
        // Chrome on a Mac: its profile button (57) gets shorter in the very look in which the list jumps.
        let rows = |from: u32| (0..7).map(move |n| (from + n, 35, 303 + i64::from(n) * 17));
        let page = |button: (u32, i64, i64), from: u32| std::iter::once(button).chain(rows(from)).chain([(76, 62, 479), (95, 42, 567)]).collect::<Vec<_>>();
        assert!(passed_unread(&page((57, 711, 77), 87), &page((57, 844, 77), 145), false));
        // Something below the list slides up a little: that is no row either.
        let mut slid = page((57, 844, 77), 145);
        slid.last_mut().unwrap().2 -= 20;
        assert!(passed_unread(&page((57, 711, 77), 87), &slid, false));
        // The last row is the first one now: nothing was missed, whatever the button does.
        assert!(!passed_unread(&page((57, 711, 77), 87), &page((57, 844, 77), 93), false));
    }

    #[test]
    fn a_jump_says_what_was_not_read() {
        let named = |all: &[(u32, &str)]| all.iter().map(|(n, name)| (*n, name.to_string())).collect::<Vec<_>>();
        let (before, after) = (named(&[(1, "Ships"), (2, "Ship 1"), (3, "Ship 6")]), named(&[(1, "Ships"), (8, "Ship 55"), (9, "Ship 60")]));
        assert!(unread(&before, &after, false).contains("between “Ship 6” and “Ship 55”"));
        assert!(unread(&after, &before, true).contains("between “Ship 6” and “Ship 55”"));
    }

    #[test]
    fn a_small_list_is_looked_at_after_every_step_of_the_wheel() {
        let rows = |from: i64, high: i64| -> Vec<(u32, i64, i64)> { (0..60).map(|n| (n as u32, 10, n * 20 - from)).filter(|r| (0..high).contains(&r.2)).collect() };
        assert_eq!(steps_a_look(&rows(0, 220), &rows(120, 220), 1, false), 1);
        assert_eq!(steps_a_look(&rows(0, 900), &rows(120, 900), 1, false), 5);
        assert_eq!(steps_a_look(&rows(0, 200), &rows(600, 200), 1, false), 1);
    }
}

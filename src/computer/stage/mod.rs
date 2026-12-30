//! Everything the user sees of the model on the desktop: its pointer, the companion with the
//! status bar, and what the model draws or writes. A thread of its own keeps it moving.

pub mod companion;
pub mod field;
pub mod marks;
pub mod shape;
pub mod text;

use super::geometry::{corners, screen_at, screen_of, Rect, Screen};
use super::overlay::{Overlay, Sheet};
use companion::Companion;
pub use companion::Mood;
use field::{Did, Field, Grip, Held, Turn};
use marks::Marks;
use resvg::tiny_skia::{Path, PathBuilder, Pixmap, Transform};
use shape::{design, outline, room, Morph, Pose};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use text::Fonts;

pub type P = (f32, f32);

/// The pointers and the companions as pictures, for the settings to choose from.
pub fn looks() -> HashMap<String, String> {
    use base64::Engine as _;
    let address = |picture: Pixmap| picture.encode_png().map(|png| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))).unwrap_or_default();
    let fonts = Fonts::default();
    let pointers = ["autumn", "maple", "blue"].map(|name| (name.to_string(), address(shape::picture(&design(name), 3.0).0)));
    let companions = companion::NAMES.iter().filter_map(|name| {
        let mut one = Companion::new(name);
        one.words = String::from("Listening");
        one.mood = Mood::Listening;
        (0..60).for_each(|_| one.step(0.05, &fonts));
        Some((name.to_string(), address(one.picture(1.5, &fonts)?)))
    });
    pointers.into_iter().chain(companions).collect()
}

/// Slow at both ends, never over the aim.
pub fn ease(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
}

/// How long the pointer takes for a way: quick, but never at once.
pub fn flight(far: f64) -> Duration {
    Duration::from_millis((120.0 + far * 0.2).clamp(120.0, 480.0) as u64)
}

pub fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    // The share of a corner that makes a curve look like a circle.
    const ROUND: f32 = 0.5523;
    let r = r.min(w / 2.0).min(h / 2.0);
    let c = r * (1.0 - ROUND);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - c, y, x + w, y + c, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - c, x + w - c, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + c, y + h, x, y + h - c, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + c, x + c, y, x + r, y);
    p.close();
    p.finish()
}

/// A way the pointer goes. The stage and the hand both follow it by the clock, so what is seen and
/// what is pressed are at the same place.
#[derive(Clone, Debug)]
pub struct Way {
    /// The places, each with the seconds at which it is reached.
    points: Vec<((f64, f64), f64)>,
    since: Instant,
    smooth: bool,
}

impl Way {
    pub fn glide(from: (f64, f64), to: (f64, f64), long: Duration) -> Way {
        Way { points: vec![(from, 0.0), (to, long.as_secs_f64())], since: Instant::now(), smooth: true }
    }
    /// Through several places, each with the time it takes to get there.
    pub fn through(from: (f64, f64), others: &[((f64, f64), Duration)]) -> Way {
        let mut points = vec![(from, 0.0)];
        let mut at = 0.0;
        for (place, long) in others {
            at += long.as_secs_f64().max(0.001);
            points.push((*place, at));
        }
        Way { points, since: Instant::now(), smooth: others.len() == 1 }
    }
    pub fn long(&self) -> Duration {
        Duration::from_secs_f64(self.points.last().map_or(0.0, |p| p.1))
    }
    pub fn over(&self) -> bool {
        self.since.elapsed() >= self.long()
    }
    pub fn end(&self) -> (f64, f64) {
        self.points.last().map_or((0.0, 0.0), |p| p.0)
    }
    pub fn now(&self) -> (f64, f64) {
        self.at(self.since.elapsed().as_secs_f64())
    }
    fn at(&self, seconds: f64) -> (f64, f64) {
        let all = self.points.last().map_or(0.0, |p| p.1);
        let t = if self.smooth && all > 0.0 { f64::from(ease((seconds / all) as f32)) * all } else { seconds };
        for pair in self.points.windows(2) {
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            if t < to {
                let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
                return (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            }
        }
        self.end()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Corner {
    /// In the middle of the upper edge.
    #[default]
    Top,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub fn named(name: &str) -> Corner {
        match name {
            "top_left" => Corner::TopLeft,
            "top_right" => Corner::TopRight,
            "bottom_left" => Corner::BottomLeft,
            "bottom_right" => Corner::BottomRight,
            _ => Corner::Top,
        }
    }
    fn low(self) -> bool {
        matches!(self, Corner::BottomLeft | Corner::BottomRight)
    }
    fn next(self) -> Corner {
        match self {
            Corner::Top => Corner::TopRight,
            Corner::TopRight => Corner::BottomRight,
            Corner::BottomRight => Corner::BottomLeft,
            Corner::BottomLeft => Corner::TopLeft,
            Corner::TopLeft => Corner::Top,
        }
    }
}

/// How the user wants it to look.
#[derive(Clone, Debug, PartialEq)]
pub struct Taste {
    pub pointer: String,
    /// 1 is the normal size.
    pub size: f32,
    /// Nothing for no companion.
    pub companion: Option<String>,
    pub corner: Corner,
}

impl Default for Taste {
    fn default() -> Taste {
        Taste { pointer: "autumn".into(), size: 1.0, companion: Some("mistral".into()), corner: Corner::default() }
    }
}

enum Do {
    /// Notice a pointer that is pushed into a corner of the desktop.
    Corners,
    Taste(Taste),
    Screens(Vec<Screen>),
    Go(Way),
    /// The pen or the writing leads the pointer: it stays a dot.
    Dot(bool),
    Down(bool),
    /// The pointer rests at this place, or goes.
    Pointer(Option<(f64, f64)>),
    /// The model works. Only then the corners stop it.
    Busy(bool),
    Status { mood: Mood, words: String, stop: bool },
    Marks(Box<Marks>),
    /// The rectangle of a picture that is taken for the user, and whether it flashes.
    Frame(Option<(Rect, bool)>),
    /// Nothing is drawn while a picture of the screen is taken; answers when it is gone.
    Away(bool, Sender<()>),
    /// As if the user had pressed the companion.
    Type,
}

/// What becomes of a message the user typed at the companion: sent, or why not.
pub type Said = Arc<dyn Fn(String) -> Result<(), String> + Send + Sync>;

/// The handle the rest of the program holds. The thread ends with it.
pub struct Stage {
    to: Sender<Do>,
    seen: Arc<Mutex<Seen>>,
    turn: Arc<Turn>,
    /// Seconds on this clock are what the marks count in.
    pub since: Instant,
}

/// What the thread tells back.
#[derive(Default)]
struct Seen {
    /// The rooms on the desktop its pictures take now.
    taken: Vec<Rect>,
    /// Where they were a moment ago: a picture may still show them there.
    before: Vec<(Rect, Instant)>,
    problem: Option<String>,
    /// Where the companion can be pressed, to type to it.
    body: Option<Rect>,
    /// Where its stop button is, while it has one.
    stop: Option<Rect>,
}

impl Stage {
    /// `overlay` is made on the thread that draws. `stopped` is called when the user presses the
    /// stop button below the companion, `said` with what they typed to it.
    pub fn open(
        overlay: impl FnOnce() -> Result<Box<dyn Overlay>, String> + Send + 'static,
        taste: Taste,
        screens: Vec<Screen>,
        stopped: impl Fn() + Send + 'static,
        said: Said,
    ) -> Result<Stage, String> {
        let (to, from) = channel();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let since = Instant::now();
        let (ready, opened) = channel();
        let told = seen.clone();
        let turn = Arc::new(Turn::default());
        let whose = turn.clone();
        std::thread::Builder::new()
            .name("computer use stage".into())
            .spawn(move || match overlay() {
                Ok(overlay) => {
                    let mut play = Play::new(overlay, taste, screens, since, told, whose.clone());
                    let first = play.draw();
                    let go = first.is_ok();
                    let _ = ready.send(first);
                    if go {
                        play.run(&from, &stopped, &said);
                    }
                    whose.over(false);
                }
                Err(problem) => {
                    let _ = ready.send(Err(problem));
                }
            })
            .map_err(|e| e.to_string())?;
        opened.recv_timeout(Duration::from_secs(6)).map_err(|_| String::from("the pictures over the desktop did not open in time"))??;
        Ok(Stage { to, seen, turn, since })
    }

    /// The model wants to use the desktop: it waits while the user types to it.
    pub fn hold(&self, stop: &AtomicBool) -> Result<Grip, Held> {
        self.turn.model(stop, field::PATIENCE)
    }
    /// The user is typing at the companion.
    pub fn types(&self) -> bool {
        self.turn.types()
    }
    /// Opens the box to type in, or closes it, as a press on the companion does.
    pub fn type_to_it(&self) {
        self.tell(Do::Type);
    }
    /// Where the companion can be pressed.
    pub fn body(&self) -> Option<Rect> {
        self.seen.lock().ok().and_then(|s| s.body)
    }

    /// Where the button is that stops the model.
    pub fn stop_button(&self) -> Option<Rect> {
        self.seen.lock().ok().and_then(|s| s.stop)
    }

    /// Where the desktop does not say where the user's pointer is: patches nobody sees, in the
    /// corners, notice it, and count as the stop button.
    pub fn watch_corners(&self) {
        self.tell(Do::Corners);
    }

    fn tell(&self, what: Do) {
        let _ = self.to.send(what);
    }
    pub fn now(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
    pub fn taste(&self, taste: Taste) {
        self.tell(Do::Taste(taste));
    }
    pub fn screens(&self, screens: Vec<Screen>) {
        self.tell(Do::Screens(screens));
    }
    pub fn go(&self, way: Way) {
        self.tell(Do::Go(way));
    }
    pub fn dot(&self, on: bool) {
        self.tell(Do::Dot(on));
    }
    pub fn down(&self, down: bool) {
        self.tell(Do::Down(down));
    }
    pub fn pointer(&self, at: Option<(f64, f64)>) {
        self.tell(Do::Pointer(at));
    }
    pub fn busy(&self, busy: bool) {
        self.tell(Do::Busy(busy));
    }
    pub fn status(&self, mood: Mood, words: &str, stop: bool) {
        self.tell(Do::Status { mood, words: words.to_string(), stop });
    }
    pub fn marks(&self, marks: &Marks) {
        self.tell(Do::Marks(Box::new(marks.clone())));
    }
    pub fn frame(&self, frame: Option<(Rect, bool)>) {
        self.tell(Do::Frame(frame));
    }
    /// Takes everything off the screen for a moment and waits until it is gone.
    pub fn away(&self, away: bool) {
        let (done, wait) = channel();
        self.tell(Do::Away(away, done));
        let _ = wait.recv_timeout(Duration::from_millis(400));
        if away {
            // The desktop shows its next picture without them.
            std::thread::sleep(Duration::from_millis(45));
        }
    }
    /// The places its pictures cover, so nobody reads the model's own words there.
    pub fn taken(&self) -> Vec<Rect> {
        let recent = |s: &Seen| s.before.iter().filter(|(_, at)| at.elapsed() < Duration::from_millis(300)).map(|(r, _)| *r).collect::<Vec<_>>();
        self.seen.lock().map(|s| s.taken.iter().copied().chain(recent(&s)).map(|r| r.grow(6.0)).collect()).unwrap_or_default()
    }
    pub fn problem(&self) -> Option<String> {
        self.seen.lock().ok().and_then(|s| s.problem.clone())
    }
}

const POINTER: u64 = 1;
pub const COMPANION: u64 = 2;
const FRAME: u64 = 3;
/// The companion itself; `COMPANION` is the bar below it.
const BODY: u64 = 4;
const FIELD: u64 = 5;
const SEND: u64 = 6;
/// How long the bar says that a message has arrived, and why one did not.
const GOT: &str = "Got it";
const NEWS: Duration = Duration::from_millis(1600);
const WHY: Duration = Duration::from_secs(8);
/// The desktop has this long to give the box the keyboard.
const KEYBOARD: Duration = Duration::from_secs(3);
/// The corners of the desktop, one after the other.
const CORNERS: u64 = 10;
/// How large a patch in a corner is, and how long a pointer that is there already is not meant.
const PATCH: f64 = 2.0;
const SETTLED: Duration = Duration::from_millis(500);
/// Lines and notes have their own numbers after this.
const MARKS: u64 = 100;

struct Play {
    overlay: Box<dyn Overlay>,
    fonts: Fonts,
    taste: Taste,
    screens: Vec<Screen>,
    since: Instant,
    seen: Arc<Mutex<Seen>>,
    way: Option<Way>,
    at: (f64, f64),
    morph: Morph,
    dot: bool,
    down: bool,
    shown: bool,
    pose: Option<(Pose, (f64, f64))>,
    companion: Option<Companion>,
    corner: Corner,
    /// How big the companion was that stood there last.
    stood: (f32, f32),
    marks: Marks,
    frame: Option<(Rect, bool)>,
    flash: f32,
    away: bool,
    /// What lies on the screens now, and where.
    sheets: HashMap<u64, Rect>,
    /// Marks whose picture is finished and need not be made again, with their screen.
    finished: HashSet<u64>,
    drawn: Instant,
    companion_drawn: Instant,
    /// Since when the patches in the corners are there; None: they are not wanted.
    corners: Option<Option<Instant>>,
    busy: bool,
    /// What the bar says when there is nothing more important.
    words: String,
    turn: Arc<Turn>,
    field: Field,
    /// The box is open, since when, and whether it had the keyboard.
    open: Option<(Instant, bool)>,
    /// How far from the companion's bar it stands, so that it hides nothing the model said.
    apart: f64,
    /// The user pressed the companion in the middle of a step: it opens after that.
    wanted: bool,
    /// Something is said in the bar until then.
    news: Option<(String, Instant)>,
    /// How the box was drawn last: with the caret, and what it asks for.
    field_drawn: Option<(bool, &'static str)>,
    send_drawn: bool,
    /// Where the stop button is in the picture of the companion's bar.
    stop_at: Option<Rect>,
    /// A message is on its way, and what came of it when it was not taken.
    sending: Arc<AtomicBool>,
    refused: Arc<Mutex<Option<(String, String)>>>,
}

impl Play {
    fn new(overlay: Box<dyn Overlay>, taste: Taste, screens: Vec<Screen>, since: Instant, seen: Arc<Mutex<Seen>>, turn: Arc<Turn>) -> Play {
        let main = screens.iter().find(|s| s.main).or(screens.first()).map_or(Rect::default(), |s| s.area);
        let now = Instant::now();
        let mut play = Play {
            overlay,
            fonts: Fonts::default(),
            corner: taste.corner,
            stood: (0.0, 0.0),
            taste: Taste { companion: None, ..taste.clone() },
            screens,
            since,
            seen,
            way: None,
            at: (main.right() - 90.0, main.bottom() - 170.0),
            morph: Morph::default(),
            dot: false,
            down: false,
            shown: false,
            pose: None,
            companion: None,
            marks: Marks::default(),
            frame: None,
            flash: 0.0,
            away: false,
            sheets: HashMap::new(),
            finished: HashSet::new(),
            drawn: now,
            companion_drawn: now,
            corners: None,
            busy: true,
            words: String::new(),
            turn,
            field: Field::default(),
            open: None,
            apart: 0.0,
            wanted: false,
            news: None,
            field_drawn: None,
            send_drawn: false,
            stop_at: None,
            sending: Arc::default(),
            refused: Arc::default(),
        };
        play.dress(taste);
        play
    }

    fn run(mut self, from: &Receiver<Do>, stopped: &dyn Fn(), said: &Said) {
        let mut acks: Vec<Sender<()>> = Vec::new();
        loop {
            let wait = self.next_picture();
            let mut next = match from.recv_timeout(wait) {
                Ok(what) => Some(what),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            while let Some(what) = next {
                self.take(what, &mut acks);
                next = from.try_recv().ok();
            }
            if let Err(problem) = self.draw() {
                if let Ok(mut seen) = self.seen.lock() {
                    seen.problem = Some(problem);
                    seen.taken.clear();
                }
                // Without its pictures the model still works; the program goes on.
                break;
            }
            for done in acks.drain(..) {
                let _ = done.send(());
            }
            let pressed = self.overlay.pressed();
            if self.pushed_away() || pressed.contains(&COMPANION) {
                stopped();
            }
            // Not when the model itself pressed there.
            if pressed.contains(&BODY) && !(self.turn.models() && self.sheets.get(&BODY).is_some_and(|r| r.grow(10.0).has(self.at.0, self.at.1))) {
                self.pressed_body();
            }
            self.talk(pressed.contains(&SEND), said);
        }
        self.shut();
        for key in self.sheets.keys() {
            self.overlay.remove(*key);
        }
        let _ = self.overlay.flush();
    }

    /// The user pressed the companion: the box opens, or closes.
    fn pressed_body(&mut self) {
        if self.open.is_some() {
            self.shut();
        } else {
            self.wanted = !self.wanted;
        }
    }

    /// Closes the box. What stands in it stays for the next time.
    fn shut(&mut self) {
        self.wanted = false;
        if self.open.take().is_some() {
            for key in [FIELD, SEND] {
                if self.sheets.remove(&key).is_some() {
                    self.overlay.remove(key);
                }
            }
            let _ = self.overlay.flush();
            if !self.sending.load(Ordering::Relaxed) {
                self.turn.over(false);
            }
        }
    }

    /// Everything about the box: what was typed, whether it opens or closes.
    fn talk(&mut self, send: bool, said: &Said) {
        if let Some((text, why)) = self.refused.lock().ok().and_then(|mut r| r.take()) {
            self.news = Some((why, Instant::now() + WHY));
            if self.field.is_empty() {
                self.field.put(&text);
                self.field_drawn = None;
            }
        }
        if self.wanted && self.companion.is_some() && !self.sending.load(Ordering::Relaxed) && self.turn.user() {
            self.apart = self.clear_of_words();
            (self.wanted, self.open, self.field_drawn) = (false, Some((Instant::now(), false)), None);
            self.field.used = Instant::now();
            self.news = self.news.take().filter(|(words, _)| words != GOT);
        }
        let typed = self.overlay.typed();
        let Some((since, had)) = &mut self.open else { return };
        *had |= self.overlay.listens();
        if !*had && since.elapsed() > KEYBOARD {
            self.news = Some((String::from("The desktop kept the keyboard"), Instant::now() + WHY));
            return self.shut();
        }
        let mut message = if send { self.field.take() } else { None };
        for one in typed {
            self.field_drawn = None;
            match self.field.typed(one, &self.fonts) {
                Did::Send(text) => message = Some(text),
                Did::Close => return self.shut(),
                Did::Changed => self.news = None,
                Did::Nothing => {}
            }
        }
        if let Some(text) = message {
            self.sending.store(true, Ordering::Relaxed);
            self.shut();
            self.news = Some((GOT.to_string(), Instant::now() + NEWS));
            let (said, turn, sending, refused) = (said.clone(), self.turn.clone(), self.sending.clone(), self.refused.clone());
            // Whoever takes the message may be waiting for this thread.
            std::thread::spawn(move || {
                let taken = said(text.clone());
                let sent = taken.is_ok();
                if let (Err(why), Ok(mut refused)) = (taken, refused.lock()) {
                    *refused = Some((text, why));
                }
                // A step that was held back goes on only now, when the message is there to be read.
                turn.over(sent);
                sending.store(false, Ordering::Relaxed);
            });
        } else if self.field.used.elapsed() > field::QUIET {
            self.shut();
        }
    }

    fn asked(&self) -> bool {
        self.marks.notes.values().any(|n| n.spoken && n.text.trim_end().ends_with('?'))
    }

    /// What the bar says now.
    fn bar_words(&self) -> &str {
        let idle = self.companion.as_ref().is_some_and(|c| c.mood == Mood::Idle && !c.stop);
        match &self.news {
            Some((words, until)) if Instant::now() < *until => words,
            _ if self.wanted => "One moment",
            _ if idle && self.open.is_none() && self.overlay.types() => {
                if !self.field.is_empty() {
                    "Click me to go on"
                } else if self.asked() {
                    "Click me to answer"
                } else {
                    "Click me to type"
                }
            }
            _ => &self.words,
        }
    }

    /// Has the user pushed their pointer into a corner? Not when it was there from the start, and
    /// not when the model went there itself.
    fn pushed_away(&mut self) -> bool {
        let touched = self.overlay.touched();
        let Some(Some(since)) = self.corners else { return false };
        since.elapsed() > SETTLED
            && corners(&self.screens).iter().enumerate().any(|(n, (x, y))| {
                let to = self.way.as_ref().map_or(self.at, Way::end);
                let own = [self.at, to].iter().any(|at| (at.0 - x).hypot(at.1 - y) < 24.0);
                touched.contains(&(CORNERS + n as u64)) && !own
            })
    }

    /// How long nothing changes by itself.
    fn next_picture(&self) -> Duration {
        let now = self.since.elapsed().as_secs_f64();
        let since = self.drawn.elapsed();
        let every = |ms: u64| Duration::from_millis(ms).saturating_sub(since).max(Duration::from_millis(1));
        if self.away {
            return Duration::from_millis(if self.open.is_some() { 30 } else { 200 });
        }
        if self.shown && (self.way.is_some() || !self.morph.at_rest()) {
            return Duration::from_micros(8_300).saturating_sub(since).max(Duration::from_micros(500));
        }
        let drawing = self.marks.drawings.values().any(|d| d.lines.iter().any(|l| l.done(now) < 1.0 || now - d.shift.since < 0.5));
        let writing = self.marks.notes.values().any(|n| n.letters(now) < n.text.chars().count() || now - n.at.since < 0.5);
        let fading = self.marks.notes.values().any(|n| (0.001..1.0).contains(&n.strength(now)));
        if drawing || writing || fading || self.flash > 0.0 || self.open.is_some() || self.wanted {
            return every(16);
        }
        match &self.companion {
            Some(c) if c.restless(&self.fonts) => every(25),
            Some(c) if c.mood == Mood::Idle => every(66),
            Some(_) => every(40),
            None => Duration::from_millis(500),
        }
    }

    fn dress(&mut self, taste: Taste) {
        match &taste.companion {
            Some(name) => {
                if !self.companion.as_ref().is_some_and(|c| c.is(name)) {
                    let mut new = Companion::new(name);
                    if let Some(old) = self.companion.take() {
                        (new.mood, new.words, new.stop) = (old.mood, old.words, old.stop);
                    }
                    self.companion = Some(new);
                }
                if let Some(c) = &mut self.companion {
                    c.wear(&design(&taste.pointer));
                }
            }
            None => {
                self.companion = None;
                self.shut();
            }
        }
        if self.open.is_none() {
            self.corner = taste.corner;
        }
        self.pose = None;
        self.taste = taste;
    }

    fn take(&mut self, what: Do, acks: &mut Vec<Sender<()>>) {
        match what {
            Do::Taste(taste) => {
                self.dress(taste);
                self.make_room(self.way.as_ref().map_or(self.at, Way::end));
            }
            Do::Corners => self.corners = Some(None),
            Do::Screens(screens) => {
                if screens != self.screens {
                    self.screens = screens;
                    self.forget();
                }
            }
            Do::Go(way) => {
                self.shown = true;
                self.make_room(way.end());
                self.way = Some(way);
            }
            Do::Dot(on) => self.dot = on,
            Do::Down(down) => self.down = down,
            Do::Pointer(at) => {
                self.shown = at.is_some();
                if let Some(at) = at.filter(|_| self.way.is_none()) {
                    self.at = at;
                }
            }
            Do::Busy(busy) => {
                // The patches take the clicks in the corners, so they are only there while they are needed.
                if self.busy != busy && !busy {
                    for key in (CORNERS..MARKS).filter(|key| self.sheets.remove(key).is_some()) {
                        self.overlay.remove(key);
                    }
                    self.corners = self.corners.map(|_| None);
                }
                self.busy = busy;
            }
            Do::Status { mood, words, stop } => {
                self.words = words;
                if let Some(c) = &mut self.companion {
                    (c.mood, c.stop) = (mood, stop);
                }
            }
            Do::Marks(marks) => {
                // A finished line whose points changed is painted again.
                let old: HashMap<u32, &Vec<P>> = self.marks.drawings.values().flat_map(|d| &d.lines).map(|l| (l.number, &l.points)).collect();
                for line in marks.drawings.values().flat_map(|d| &d.lines).filter(|l| old.get(&l.number).is_some_and(|p| **p != l.points)) {
                    self.finished.remove(&(MARKS + u64::from(line.number)));
                }
                self.marks = *marks;
                self.make_room(self.way.as_ref().map_or(self.at, Way::end));
            }
            Do::Frame(frame) => {
                self.flash = if frame.is_some_and(|f| f.1) { 1.0 } else { 0.0 };
                self.frame = frame;
            }
            Do::Away(away, done) => {
                self.away = away;
                self.overlay.hold(away);
                if away {
                    self.forget();
                }
                acks.push(done);
            }
            Do::Type => self.pressed_body(),
        }
    }

    /// Takes everything off the screens; the next picture brings it back. The box stays: it would
    /// lose the keyboard while somebody types.
    fn forget(&mut self) {
        let box_at = self.sheets.remove(&FIELD).filter(|_| self.open.is_some());
        for key in std::mem::take(&mut self.sheets).into_keys() {
            self.overlay.remove(key);
        }
        self.sheets.extend(box_at.map(|place| (FIELD, place)));
        self.finished.clear();
        self.pose = None;
        self.corners = self.corners.map(|_| None);
    }

    /// The companion is where the user wants it, and steps aside while the model works or draws
    /// there, or where the words below it stand.
    fn make_room(&mut self, to: (f64, f64)) {
        // Nobody wants the box to run away while they type.
        if self.open.is_some() {
            return;
        }
        let Some(screen) = screen_at(&self.screens, to.0, to.1).map(|s| s.area) else { return };
        let size = self.companion.as_ref().map_or(self.stood, Companion::size);
        let words = self.marks.notes.values().find(|n| n.beside).map(|n| n.room(&self.fonts));
        let areas = |corner: Corner| {
            let by = companion_at(corner, size, &screen);
            [self.companion.as_ref().map(|_| by), words.map(|room| words_at(corner, &by, room, &screen))].into_iter().flatten()
        };
        let mut all = [self.taste.corner; 5];
        for n in 1..all.len() {
            all[n] = all[n - 1].next();
        }
        let clear = |corner: &Corner| !areas(*corner).any(|area| area.grow(14.0).has(to.0, to.1));
        let drawn = |area: Rect| self.marks.drawings.values().any(|d| d.lines.iter().any(|l| l.crosses(d.shift.to, &area.grow(4.0))));
        let free = all.iter().find(|corner| clear(corner) && !areas(**corner).any(drawn));
        self.corner = free.or_else(|| all.iter().find(|corner| clear(corner))).copied().unwrap_or(self.taste.corner);
    }

    fn companion_area(&self, pointer: (f64, f64)) -> Option<Rect> {
        self.area_of(self.companion.as_ref()?.size(), pointer)
    }

    /// The place of what the model says: below the companion, or above one at the lower edge. It
    /// stays there when the companion has gone.
    fn beside_companion(&self, room: (f32, f32), pointer: (f64, f64)) -> Option<Rect> {
        let by = self.area_of(self.companion.as_ref().map_or(self.stood, Companion::size), pointer)?;
        let screen = screen_at(&self.screens, pointer.0, pointer.1)?.area;
        let place = words_at(self.corner, &by, room, &screen);
        Some(match self.open.and_then(|_| self.box_area(pointer, self.apart)).filter(|b| b.cut(&place).is_some()) {
            Some(taken) => words_at(self.corner, &by.join(&taken), room, &screen),
            None => place,
        })
    }

    /// Where a note stands.
    fn note_area(&self, note: &marks::Note, now: f64) -> Rect {
        let (at, room) = (note.at.at(now), note.room(&self.fonts));
        let own = Rect::new(f64::from(at.0.round()), f64::from(at.1.round()), f64::from(room.0.ceil()), f64::from(room.1.ceil()));
        if note.beside { self.beside_companion(room, self.at).unwrap_or(own) } else { own }
    }

    /// How far from the bar the box has to open to hide no words. It stays there while it is open,
    /// also when the words go.
    fn clear_of_words(&self) -> f64 {
        let now = self.since.elapsed().as_secs_f64();
        let words: Vec<Rect> = self.marks.notes.values().filter(|n| n.strength(now) > 0.0).map(|n| self.note_area(n, now)).collect();
        let mut apart = 0.0;
        for _ in 0..=words.len() {
            let Some(all) = self.box_area(self.at, apart) else { break };
            let Some(hidden) = words.iter().find(|w| w.grow(4.0).cut(&all).is_some()) else { return apart };
            apart += if self.corner.low() { all.bottom() - hidden.y } else { hidden.bottom() - all.y } + 6.0;
        }
        // No room for both.
        0.0
    }

    /// The box with its button: next to the companion's bar, or so far from it.
    fn box_area(&self, pointer: (f64, f64), apart: f64) -> Option<Rect> {
        let mut by = self.companion_area(pointer)?;
        by.h += apart;
        if self.corner.low() {
            by.y -= apart;
        }
        let (w, h) = self.field.size(&self.fonts);
        Some(words_at(self.corner, &by, (w + field::send_size() - 8.0, h.max(field::send_size())), &screen_at(&self.screens, pointer.0, pointer.1)?.area))
    }

    fn area_of(&self, size: (f32, f32), pointer: (f64, f64)) -> Option<Rect> {
        Some(companion_at(self.corner, size, &screen_at(&self.screens, pointer.0, pointer.1)?.area))
    }

    fn show(&mut self, key: u64, layer: u8, place: Rect, picture: Option<&Pixmap>, button: Option<Rect>, at: Option<(f64, f64)>) -> Result<(), String> {
        let screen = match at {
            Some((x, y)) => screen_at(&self.screens, x, y),
            None => screen_of(&self.screens, &place),
        };
        let Some(screen) = screen else { return Ok(()) };
        self.overlay.show(&Sheet { key, layer, screen, place, picture, button, keys: key == FIELD })?;
        self.sheets.insert(key, place);
        Ok(())
    }

    fn draw(&mut self) -> Result<(), String> {
        let dt = self.drawn.elapsed().as_secs_f32().min(0.1);
        self.drawn = Instant::now();
        if self.away {
            return self.overlay.flush();
        }
        let now = self.since.elapsed().as_secs_f64();
        self.draw_marks(now)?;
        self.draw_frame(dt)?;
        self.draw_companion()?;
        self.draw_field()?;
        self.draw_pointer(now, dt)?;
        self.lay_corners()?;
        self.overlay.flush()?;
        if let Ok(mut seen) = self.seen.lock() {
            let now: Vec<Rect> = self.sheets.iter().filter(|(key, _)| !(CORNERS..MARKS).contains(*key)).map(|(_, place)| *place).collect();
            let gone: Vec<(Rect, Instant)> = seen.taken.iter().filter(|r| !now.contains(r)).map(|r| (*r, Instant::now())).collect();
            seen.before.retain(|(_, at)| at.elapsed() < Duration::from_millis(300));
            seen.before.extend(gone);
            seen.taken = now;
            seen.body = self.sheets.get(&BODY).copied().filter(|_| self.overlay.types());
            seen.stop = self.sheets.get(&COMPANION).zip(self.stop_at).map(|(bar, button)| button.shift(bar.x, bar.y));
        }
        Ok(())
    }

    fn lay_corners(&mut self) -> Result<(), String> {
        if self.corners != Some(None) || !self.busy {
            return Ok(());
        }
        for (n, (x, y)) in corners(&self.screens).into_iter().enumerate() {
            let inside = |v: f64, from: f64, to: f64| if v - from < to - v { from } else { to - PATCH };
            let Some(screen) = self.screens.iter().find(|s| s.area.grow(0.5).has(x, y)) else { continue };
            let place = Rect::new(inside(x, screen.area.x, screen.area.right()), inside(y, screen.area.y, screen.area.bottom()), PATCH, PATCH);
            let side = (PATCH * self.overlay.scale(screen)).round().max(1.0) as u32;
            let Some(clear) = Pixmap::new(side, side) else { continue };
            self.show(CORNERS + n as u64, 1, place, Some(&clear), Some(Rect::new(0.0, 0.0, PATCH, PATCH)), Some(place.middle()))?;
        }
        self.corners = Some(Some(Instant::now()));
        Ok(())
    }

    fn draw_pointer(&mut self, now: f64, dt: f32) -> Result<(), String> {
        if !self.shown {
            if self.sheets.remove(&POINTER).is_some() {
                self.overlay.remove(POINTER);
                self.pose = None;
            }
            return Ok(());
        }
        let mut flying = false;
        if let Some(way) = &self.way {
            self.at = way.now();
            flying = !way.over();
            if !flying {
                self.way = None;
            }
        } else if self.dot {
            // The pen leads: the end of the line that grows, or the next letter.
            let line = self.marks.drawings.values().flat_map(|d| d.lines.iter().map(move |l| (l, d.shift.at(now)))).filter(|(l, _)| now >= l.from && l.done(now) < 1.0).last();
            let note = self.marks.notes.values().find(|n| !n.spoken && now >= n.from && n.letters(now) < n.text.chars().count());
            if let Some((line, shift)) = line {
                let p = tip(line, now);
                self.at = (f64::from(p.0 + shift.0), f64::from(p.1 + shift.1));
            } else if let Some(note) = note {
                let (corner, caret) = (note.at.at(now), note.caret(now, &self.fonts));
                let aim = (f64::from(corner.0 + caret.0), f64::from(corner.1 + caret.1));
                let u = f64::from(1.0 - (-dt * 30.0).exp());
                self.at = (self.at.0 + (aim.0 - self.at.0) * u, self.at.1 + (aim.1 - self.at.1) * u);
            }
        }
        let pose = self.morph.step((self.at.0 as f32, self.at.1 as f32), flying, self.dot, self.down, dt);
        if self.pose.is_some_and(|(p, at)| at == self.at && (p.arrow - pose.arrow).abs() < 0.002 && (p.reach - pose.reach).abs() < 0.1 && (p.size - pose.size).abs() < 0.002) {
            return Ok(());
        }
        self.pose = Some((pose, self.at));
        let line = outline(&Pose { size: pose.size * self.taste.size, ..pose });
        let Some(screen) = screen_at(&self.screens, self.at.0, self.at.1) else { return Ok(()) };
        let (l, t, r, b) = room(&line);
        // The sheet lies on whole pixels of its screen, the pointer on it at its exact place.
        let corner = (((self.at.0 - screen.area.x) as f32 + l).floor(), ((self.at.1 - screen.area.y) as f32 + t).floor());
        let inside = ((self.at.0 - screen.area.x) as f32 - corner.0, (self.at.1 - screen.area.y) as f32 - corner.1);
        let (w, h) = ((r - l + 2.0).ceil(), (b - t + 2.0).ceil());
        let scale = self.overlay.scale(screen) as f32;
        let place = Rect::new(screen.area.x + f64::from(corner.0), screen.area.y + f64::from(corner.1), f64::from(w), f64::from(h));
        let mut picture = Pixmap::new((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32).ok_or("no room for the pointer")?;
        shape::paint(&mut picture, &line, &design(&self.taste.pointer), Transform::from_translate(inside.0, inside.1).post_scale(scale, scale));
        self.show(POINTER, 9, place, Some(&picture), None, Some(self.at))
    }

    fn draw_companion(&mut self) -> Result<(), String> {
        if let Some(companion) = &self.companion {
            self.stood = companion.size();
        }
        let since = self.companion_drawn.elapsed();
        let words = self.bar_words().to_string();
        let Some(companion) = &mut self.companion else {
            for key in [COMPANION, BODY] {
                if self.sheets.remove(&key).is_some() {
                    self.overlay.remove(key);
                }
            }
            return Ok(());
        };
        // While the pointer flies the companion need not move at every one of its pictures.
        if self.sheets.contains_key(&COMPANION) && since < Duration::from_millis(30) {
            return Ok(());
        }
        self.companion_drawn = Instant::now();
        companion.words = words;
        companion.step(since.as_secs_f32().min(0.1), &self.fonts);
        let Some(place) = self.companion_area(self.at) else { return Ok(()) };
        let companion = self.companion.as_ref().expect("looked at above");
        let scale = screen_at(&self.screens, self.at.0, self.at.1).map_or(1.0, |s| self.overlay.scale(s) as f32);
        let (Some(bar), Some(body)) = (companion.bar_picture(scale, &self.fonts), companion.body_picture(scale)) else { return Ok(()) };
        let foot = f64::from(companion::FOOT);
        let button = companion.button().map(|((x, y), r)| Rect::new(f64::from(x - r), f64::from(y - r) - place.h + foot, f64::from(2.0 * r), f64::from(2.0 * r)));
        self.stop_at = button;
        self.show(COMPANION, 8, Rect { y: place.bottom() - foot, h: foot, ..place }, Some(&bar), button, Some(self.at))?;
        let side = f64::from(companion::BODY);
        let at = Rect::new(place.x + (place.w - side) / 2.0, place.y + f64::from(companion::HEAD), side, side);
        // The model's pointer may have to go where it stands: then its click has to go through.
        let free = self.overlay.types() && !at.grow(4.0).has(self.at.0, self.at.1);
        let pad = free.then(|| Rect::new(14.0, 8.0, side - 28.0, side - 14.0));
        self.show(BODY, 8, at, Some(&body), pad, Some(self.at))
    }

    /// The box in which the user types, and the button beside it.
    fn draw_field(&mut self) -> Result<(), String> {
        if self.open.is_none() {
            return Ok(());
        }
        let Some(all) = self.box_area(self.at, self.apart) else { return Ok(()) };
        let scale = screen_at(&self.screens, self.at.0, self.at.1).map_or(1.0, |s| self.overlay.scale(s) as f32);
        let (w, h) = self.field.size(&self.fonts);
        let place = Rect::new(all.x, all.y, f64::from(w), f64::from(h));
        let look = (self.field.blinks(), if self.asked() { "Type your answer" } else { "Type a message" });
        if self.field_drawn != Some(look) || self.sheets.get(&FIELD) != Some(&place) {
            let Some(picture) = self.field.picture(scale, &self.fonts, look.1) else { return Ok(()) };
            if self.show(FIELD, 9, place, Some(&picture), Some(Rect::new(0.0, 0.0, place.w, place.h)), Some(self.at)).is_err() {
                // Everything else on the desktop goes on without it.
                self.news = Some((String::from("I cannot show a box here"), Instant::now() + WHY));
                self.shut();
                return Ok(());
            }
            self.field_drawn = Some(look);
        }
        let (side, ready) = (f64::from(field::send_size()), !self.field.is_empty());
        let place = Rect::new(all.right() - side, place.bottom() - side, side, side);
        if self.sheets.get(&SEND) != Some(&place) || self.send_drawn != ready {
            let Some(picture) = field::send_button(scale, ready) else { return Ok(()) };
            let edge = (side - f64::from(field::SEND)) / 2.0;
            let button = ready.then(|| Rect::new(edge, edge, side - 2.0 * edge, side - 2.0 * edge));
            self.show(SEND, 8, place, Some(&picture), button, Some(self.at))?;
            self.send_drawn = ready;
        }
        Ok(())
    }

    fn draw_marks(&mut self, now: f64) -> Result<(), String> {
        let mut wanted: HashSet<u64> = HashSet::new();
        let mut todo: Vec<(u64, u8, Rect, Option<Pixmap>, bool)> = Vec::new();
        for drawing in self.marks.drawings.values() {
            let shift = drawing.shift.at(now);
            for line in &drawing.lines {
                let key = MARKS + u64::from(line.number);
                wanted.insert(key);
                let (l, t, r, b) = line.room();
                let place = Rect::new(f64::from((l + shift.0).floor()), f64::from((t + shift.1).floor()), f64::from((r - l).ceil() + 1.0), f64::from((b - t).ceil() + 1.0));
                let ready = self.finished.contains(&key);
                if ready && self.sheets.get(&key) == Some(&place) {
                    continue;
                }
                let picture = if ready {
                    None
                } else {
                    let scale = screen_of(&self.screens, &place).map_or(1.0, |s| self.overlay.scale(s) as f32);
                    let Some(mut picture) = Pixmap::new((place.w as f32 * scale).round() as u32, (place.h as f32 * scale).round() as u32) else { continue };
                    let moved = Transform::from_translate(shift.0 - place.x as f32, shift.1 - place.y as f32);
                    line.paint(&mut picture, now, moved.post_scale(scale, scale));
                    Some(picture)
                };
                todo.push((key, 2, place, picture, line.done(now) >= 1.0));
            }
        }
        for note in self.marks.notes.values().filter(|n| n.strength(now) > 0.0) {
            let key = MARKS + u64::from(note.number);
            wanted.insert(key);
            let place = self.note_area(note, now);
            let ready = self.finished.contains(&key) && note.strength(now) >= 1.0;
            if ready && self.sheets.get(&key) == Some(&place) {
                continue;
            }
            let picture = if ready {
                None
            } else {
                let scale = screen_of(&self.screens, &place).map_or(1.0, |s| self.overlay.scale(s) as f32);
                let Some(mut picture) = Pixmap::new((place.w as f32 * scale).round() as u32, (place.h as f32 * scale).round() as u32) else { continue };
                note.paint(&mut picture, now, &self.fonts, Transform::from_scale(scale, scale));
                Some(picture)
            };
            todo.push((key, 3, place, picture, note.letters(now) >= note.text.chars().count()));
        }
        let gone: Vec<u64> = self.sheets.keys().filter(|k| **k >= MARKS && !wanted.contains(k)).copied().collect();
        for key in gone {
            self.overlay.remove(key);
            self.sheets.remove(&key);
            self.finished.remove(&key);
        }
        for (key, layer, place, picture, done) in todo {
            self.show(key, layer, place, picture.as_ref(), None, None)?;
            if done {
                self.finished.insert(key);
            }
        }
        Ok(())
    }

    fn draw_frame(&mut self, dt: f32) -> Result<(), String> {
        let Some((area, _)) = self.frame else {
            if self.sheets.remove(&FRAME).is_some() {
                self.overlay.remove(FRAME);
            }
            return Ok(());
        };
        let place = Rect::new((area.x - 4.0).floor(), (area.y - 4.0).floor(), area.w.ceil() + 8.0, area.h.ceil() + 8.0);
        if self.sheets.get(&FRAME) == Some(&place) && self.flash <= 0.0 {
            return Ok(());
        }
        self.flash = (self.flash - dt * 4.0).max(0.0);
        let scale = screen_of(&self.screens, &place).map_or(1.0, |s| self.overlay.scale(s) as f32);
        let Some(mut picture) = Pixmap::new((place.w as f32 * scale).round() as u32, (place.h as f32 * scale).round() as u32) else { return Ok(()) };
        use resvg::tiny_skia::{FillRule, Paint, Stroke, StrokeDash};
        let accent = design(&self.taste.pointer).accent;
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        let to = Transform::from_scale(scale, scale);
        if let Some(shape) = rounded(3.0, 3.0, place.w as f32 - 6.0, place.h as f32 - 6.0, 6.0) {
            paint.set_color_rgba8(accent[0], accent[1], accent[2], 40);
            picture.fill_path(&shape, &paint, FillRule::Winding, to, None);
            if self.flash > 0.0 {
                paint.set_color_rgba8(255, 246, 226, (self.flash * 150.0) as u8);
                picture.fill_path(&shape, &paint, FillRule::Winding, to, None);
            }
            paint.set_color_rgba8(accent[0], accent[1], accent[2], 235);
            picture.stroke_path(&shape, &paint, &Stroke { width: 2.0, dash: StrokeDash::new(vec![9.0, 6.0], 0.0), ..Stroke::default() }, to, None);
        }
        self.show(FRAME, 4, place, Some(&picture), None, None)
    }
}

/// Where a companion of this size stands on a screen.
pub fn companion_at(corner: Corner, size: (f32, f32), screen: &Rect) -> Rect {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    // Room for a panel at the lower and the upper edge.
    let (left, right) = (screen.x + 16.0, screen.right() - w - 16.0);
    let (top, bottom) = (screen.y + 44.0, screen.bottom() - h - 56.0);
    let (x, y) = match corner {
        Corner::Top => (screen.x + ((screen.w - w) / 2.0).round(), top),
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    };
    Rect::new(x, y, w, h)
}

/// Where words stand beside a companion.
fn words_at(corner: Corner, by: &Rect, room: (f32, f32), screen: &Rect) -> Rect {
    let (w, h) = (f64::from(room.0.ceil()), f64::from(room.1.ceil()));
    let x = match corner {
        Corner::Top => by.middle().0 - w / 2.0,
        Corner::TopLeft | Corner::BottomLeft => by.x,
        Corner::TopRight | Corner::BottomRight => by.right() - w,
    };
    let y = if corner.low() { by.y - h - 6.0 } else { by.bottom() + 6.0 };
    Rect::new(x.min(screen.right() - w - 8.0).max(screen.x + 8.0).round(), y.min(screen.bottom() - h - 8.0).max(screen.y + 8.0).round(), w, h)
}

/// Where the pen is on a line that grows.
fn tip(line: &marks::Line, now: f64) -> P {
    let way = line.way();
    let mut left = line.long() * line.done(now);
    for w in way.windows(2) {
        let step = ((w[0].0 - w[1].0).powi(2) + (w[0].1 - w[1].1).powi(2)).sqrt();
        if step >= left && step > 0.0 {
            let u = left / step;
            return (w[0].0 + (w[1].0 - w[0].0) * u, w[0].1 + (w[1].1 - w[0].1) * u);
        }
        left -= step;
    }
    way.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<(u64, usize, Rect, bool)>>>, Arc<Mutex<Vec<u64>>>);

    impl Overlay for Fake {
        fn show(&mut self, s: &Sheet) -> Result<(), String> {
            if let Some(p) = s.picture {
                assert_eq!((p.width(), p.height()), ((s.place.w * s.screen.scale).round() as u32, (s.place.h * s.screen.scale).round() as u32));
            }
            self.0.lock().unwrap().push((s.key, s.screen.number, s.place, s.picture.is_some()));
            Ok(())
        }
        fn remove(&mut self, key: u64) {
            self.1.lock().unwrap().push(key);
        }
        fn flush(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn pressed(&mut self) -> Vec<u64> {
            Vec::new()
        }
    }

    fn screens() -> Vec<Screen> {
        vec![
            Screen { number: 1, name: "a".into(), area: Rect::new(-1000.0, 0.0, 1000.0, 800.0), scale: 1.5, main: false },
            Screen { number: 2, name: "b".into(), area: Rect::new(0.0, 0.0, 1920.0, 1080.0), scale: 1.0, main: true },
        ]
    }

    /// Says that a pointer comes to a corner whenever it is asked.
    struct Pushed(u64);

    impl Overlay for Pushed {
        fn show(&mut self, _: &Sheet) -> Result<(), String> {
            Ok(())
        }
        fn remove(&mut self, _: u64) {}
        fn flush(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn pressed(&mut self) -> Vec<u64> {
            Vec::new()
        }
        fn touched(&mut self) -> Vec<u64> {
            vec![self.0]
        }
    }

    #[test]
    fn a_pointer_pushed_into_a_corner_stops_the_model() {
        // The corners of the two screens that end the desktop: 0 to 2 on the left one, 3 to 5 on the right one.
        let run = |corner: u64, own: (f64, f64), watched: bool, stops_it: bool| {
            let stops = Arc::new(Mutex::new(0));
            let count = stops.clone();
            let stage = Stage::open(move || Ok(Box::new(Pushed(CORNERS + corner))), Taste::default(), screens(), move || *count.lock().unwrap() += 1, Arc::new(|_| Ok(()))).unwrap();
            if watched {
                stage.watch_corners();
            }
            let since = Instant::now();
            stage.go(Way::glide(own, own, Duration::from_millis(1)));
            std::thread::sleep(Duration::from_millis(300));
            // On a busy computer this look can come too late to say anything.
            let early = if since.elapsed() < SETTLED { *stops.lock().unwrap() } else { 0 };
            // What has to come is waited for; what must not come gets the time it would need.
            let most = Duration::from_millis(if stops_it { 8000 } else { 750 });
            while *stops.lock().unwrap() == 0 && since.elapsed() < most {
                std::thread::sleep(Duration::from_millis(10));
            }
            let late = *stops.lock().unwrap();
            (early, late > 0)
        };
        assert_eq!(run(0, (500.0, 500.0), true, true), (0, true));
        assert_eq!(run(0, (-998.0, 2.0), true, false), (0, false), "the model's own pointer");
        assert_eq!(run(0, (500.0, 500.0), false, false), (0, false), "not asked for");
    }

    /// Somebody presses the companion and types: what they press, what they type, and the box.
    #[derive(Clone, Default)]
    struct Typist(Arc<Mutex<(Vec<u64>, Vec<super::super::overlay::Typed>, bool)>>);

    impl Overlay for Typist {
        fn show(&mut self, sheet: &Sheet) -> Result<(), String> {
            self.0.lock().unwrap().2 |= sheet.keys;
            Ok(())
        }
        fn remove(&mut self, key: u64) {
            self.0.lock().unwrap().2 &= key != FIELD;
        }
        fn flush(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn pressed(&mut self) -> Vec<u64> {
            std::mem::take(&mut self.0.lock().unwrap().0)
        }
        fn types(&self) -> bool {
            true
        }
        fn typed(&mut self) -> Vec<super::super::overlay::Typed> {
            let mut now = self.0.lock().unwrap();
            if now.2 { std::mem::take(&mut now.1) } else { Vec::new() }
        }
    }

    #[test]
    fn what_is_typed_at_the_companion_is_sent_and_never_lost() {
        use super::super::overlay::Typed;
        let (typist, sent) = (Typist::default(), Arc::new(Mutex::new(Vec::new())));
        let (hand, taken) = (typist.clone(), sent.clone());
        // The first one is refused.
        let said = move |text: String| {
            let mut all = taken.lock().unwrap();
            all.push(text);
            if all.len() == 1 { Err(String::from("Choose a model first")) } else { Ok(()) }
        };
        let stage = Stage::open(move || Ok(Box::new(hand)), Taste::default(), screens(), || {}, Arc::new(said)).unwrap();
        stage.status(Mood::Idle, "Ready", false);
        let press = |key: u64| typist.0.lock().unwrap().0.push(key);
        let types = |what: Typed| typist.0.lock().unwrap().1.push(what);
        let key = |name: &'static str| Typed::Key { name, word: false, shift: false };
        press(BODY);
        comes("the box", || typist.0.lock().unwrap().2 && stage.types());
        types(Typed::Text("Open the map".into()));
        types(key("enter"));
        comes("the first message", || sent.lock().unwrap().len() == 1);
        comes("the box gone", || !typist.0.lock().unwrap().2 && !stage.types());
        // It stands in the box again, and goes on from there; closing the box keeps it as well.
        press(BODY);
        types(Typed::Text(" of".into()));
        types(key("escape"));
        comes("the box closed", || typist.0.lock().unwrap().1.is_empty() && !stage.types());
        // The button beside the box.
        press(BODY);
        comes("the box again", || stage.types());
        types(Typed::Text(" today".into()));
        comes("the letters", || typist.0.lock().unwrap().1.is_empty());
        press(SEND);
        comes("the second message", || sent.lock().unwrap().len() == 2);
        assert_eq!(*sent.lock().unwrap(), ["Open the map", "Open the map of today"]);
        // In the middle of a step it opens after that.
        comes("nobody types", || !stage.types());
        let grip = stage.hold(&AtomicBool::new(false)).ok().unwrap();
        press(BODY);
        std::thread::sleep(Duration::from_millis(200));
        assert!(!stage.types());
        drop(grip);
        comes("the box after the step", || stage.types());
        stage.taste(Taste { companion: None, ..Taste::default() });
        comes("no box without a companion", || !stage.types());
    }

    #[test]
    fn a_way_is_the_same_for_the_eye_and_the_hand() {
        let way = Way::glide((0.0, 0.0), (100.0, 0.0), Duration::from_millis(200));
        assert_eq!((way.at(0.0), way.at(0.1), way.at(0.5)), ((0.0, 0.0), (50.0, 0.0), (100.0, 0.0)));
        let bent = Way::through((0.0, 0.0), &[((10.0, 0.0), Duration::from_millis(100)), ((10.0, 20.0), Duration::from_millis(200))]);
        assert_eq!((bent.at(0.05), bent.at(9.0)), ((5.0, 0.0), (10.0, 20.0)));
        assert!((bent.at(0.2).1 - 10.0).abs() < 1e-6);
    }

    /// A busy computer draws fewer pictures, and later: what has to come is waited for.
    fn comes(what: &str, there: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(8);
        while !there() {
            assert!(Instant::now() < until, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_pointer_flies_over_two_screens_and_the_companion_steps_aside() {
        let fake = Fake::default();
        let to = fake.clone();
        let stage = Stage::open(move || Ok(Box::new(to)), Taste::default(), screens(), || {}, Arc::new(|_| Ok(()))).unwrap();
        let last = |key: u64| fake.0.lock().unwrap().iter().rfind(|s| s.0 == key).map(|s| (s.1, s.2));
        stage.status(Mood::Working, "Opening the map", true);
        comes("the companion at the top in the middle", || last(BODY).is_some_and(|(_, at)| (at.middle().0 - 960.0).abs() < 2.0 && at.y < 60.0));
        // Right below the companion: it goes to another corner of the same screen.
        let (x, y) = last(BODY).unwrap().1.middle();
        stage.go(Way::glide((1200.0, 300.0), (x, y), Duration::from_millis(100)));
        comes("the companion in a corner", || last(BODY).is_some_and(|(_, at)| at.x > 1500.0 && at.y < 100.0));
        // To the screen on the left, and the companion goes with it.
        stage.go(Way::glide((x, y), (-500.0, 400.0), Duration::from_millis(600)));
        comes("the pointer on the left screen, at rest", || last(POINTER).is_some_and(|(screen, at)| screen == 1 && at.has(-500.0, 400.0) && at.w < 60.0));
        comes("the companion on the left screen", || last(BODY).is_some_and(|(screen, _)| screen == 1));
        let seen = fake.0.lock().unwrap().clone();
        let pointer: Vec<_> = seen.iter().filter(|s| s.0 == POINTER).collect();
        assert!(pointer.iter().any(|s| !s.2.has(x, y) && !s.2.has(-500.0, 400.0)), "it was never seen on its way");
        assert!(pointer.iter().any(|s| s.2.w > 100.0), "it never stretched");
        comes("the places of all three", || stage.seen.lock().unwrap().taken.len() == 3);
        stage.away(true);
        comes("all gone", || [POINTER, COMPANION, BODY].iter().all(|key| fake.1.lock().unwrap().contains(key)));
        let before = fake.0.lock().unwrap().len();
        stage.away(false);
        comes("all back", || [POINTER, COMPANION, BODY].iter().all(|key| fake.0.lock().unwrap()[before..].iter().any(|s| s.0 == *key)));
    }

    #[test]
    fn the_box_hides_nothing_that_was_said() {
        for (corner, low) in [(Corner::Top, false), (Corner::BottomRight, true)] {
            let typist = Typist::default();
            let since = Instant::now();
            let mut play = Play::new(Box::new(typist.clone()), Taste { corner, ..Taste::default() }, screens(), since, Arc::default(), Arc::default());
            let said: Said = Arc::new(|_| Ok(()));
            play.draw().unwrap();
            // Words beside the companion, and a remark about something right there.
            let note = |number: u32, beside: bool, at: (f64, f64), until: Option<f64>| marks::Note { number, at: marks::Glide::still((at.0 as f32, at.1 as f32)), text: "Which one?".into(), color: [255; 4], size: 20.0, bold: false, wide: 300.0, from: 0.0, already: 99, quick: 60.0, spoken: true, beside, until };
            let mut marks = Marks::default();
            marks.notes.insert("main".into(), note(1, true, (0.0, 0.0), None));
            play.take(Do::Marks(Box::new(marks.clone())), &mut Vec::new());
            play.draw().unwrap();
            let there = play.box_area(play.at, 0.0).unwrap();
            marks.notes.insert("other".into(), note(2, false, (there.x + 20.0, if low { there.y - 40.0 } else { there.bottom() + 10.0 }), Some(since.elapsed().as_secs_f64() + 0.4)));
            play.take(Do::Marks(Box::new(marks)), &mut Vec::new());
            play.draw().unwrap();
            let words: Vec<Rect> = play.sheets.iter().filter(|(key, _)| **key >= MARKS).map(|(_, at)| *at).collect();
            assert_eq!(words.len(), 2);
            play.pressed_body();
            play.talk(false, &said);
            play.draw().unwrap();
            let (field, send) = (play.sheets[&FIELD], play.sheets[&SEND]);
            for one in &words {
                assert!(field.cut(one).is_none() && send.cut(one).is_none(), "{corner:?}: {field:?} hides {one:?}");
                assert!(play.sheets.values().any(|at| at == one), "the words stay where they are");
                assert!(if low { field.bottom() < one.y } else { field.y > one.bottom() });
            }
            // The words go; the box stays under the hands of who types.
            std::thread::sleep(Duration::from_millis(800));
            play.draw().unwrap();
            assert_eq!(play.sheets.keys().filter(|key| **key >= MARKS).count(), 1);
            assert_eq!(play.sheets[&FIELD], field);
            play.shut();
            assert!(!play.sheets.contains_key(&FIELD));
        }
    }

    #[test]
    fn a_finished_mark_is_only_moved_not_drawn_again() {
        let fake = Fake::default();
        let since = Instant::now();
        let mut play = Play::new(Box::new(fake.clone()), Taste { companion: None, ..Taste::default() }, screens(), since, Arc::default(), Arc::default());
        let now = || since.elapsed().as_secs_f64();
        // Picture after picture, as the stage does it, until it is so.
        let until = |play: &mut Play, there: &dyn Fn(&Play) -> bool| {
            for _ in 0..2000 {
                play.draw().unwrap();
                if there(play) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            panic!("it does not come to an end");
        };
        let mut marks = Marks::default();
        let line = marks::Line { number: 0, points: vec![(100.0, 100.0), (300.0, 100.0)], color: [255; 4], width: 4.0, closed: false, fill: None, from: now(), seconds: 0.4 };
        let key = MARKS + u64::from(marks.add_line("way", line));
        play.take(Do::Marks(Box::new(marks.clone())), &mut Vec::new());
        until(&mut play, &|play| play.finished.contains(&key));
        let drawn = fake.0.lock().unwrap().len();
        assert!(drawn > 0 && fake.0.lock().unwrap().iter().all(|s| s.0 == key && s.3));
        play.draw().unwrap();
        assert_eq!(fake.0.lock().unwrap().len(), drawn, "nothing changed, so nothing is drawn");
        marks.drawings.get_mut("way").unwrap().shift.go((0.0, 60.0), now());
        play.take(Do::Marks(Box::new(marks.clone())), &mut Vec::new());
        let first = fake.0.lock().unwrap()[0].2.y;
        until(&mut play, &|_| fake.0.lock().unwrap().last().unwrap().2.y - first == 60.0);
        let seen = fake.0.lock().unwrap().clone();
        assert!(seen.len() > drawn && seen[drawn..].iter().all(|s| !s.3));
        marks.drawings.clear();
        play.take(Do::Marks(Box::new(marks)), &mut Vec::new());
        play.draw().unwrap();
        assert_eq!(*fake.1.lock().unwrap(), vec![key]);
    }
}

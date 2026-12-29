//! The box below the companion in which the user types to the model, and whose turn at the keyboard
//! it is: the model holds still while the user types, so its letters never end up in the box.

use super::text::Fonts;
use crate::computer::overlay::Typed;
use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Left alone for this long the box closes and keeps what stands in it.
pub const QUIET: Duration = Duration::from_secs(30);
/// How long a step of the model waits for the user at most.
pub const PATIENCE: Duration = Duration::from_secs(90);

const WIDE: f32 = 340.0;
const PAD: (f32, f32) = (16.0, 10.0);
const LETTERS: f32 = 14.5;
const LINE: f32 = 20.0;
/// More lines than this are scrolled.
const MOST: usize = 6;
/// Room around it for its shadow.
const EDGE: f32 = 6.0;
/// The side of the round button beside it.
pub const SEND: f32 = 40.0;
/// No message is longer; a paste may be.
const LONGEST: usize = 20_000;

const PAPER: [u8; 4] = [0x1F, 0x17, 0x13, 0xF6];
const INK: [u8; 4] = [0xFF, 0xF4, 0xDC, 0xFF];

pub enum Did {
    Nothing,
    /// Something in it changed.
    Changed,
    Send(String),
    Close,
}

pub struct Field {
    text: Vec<char>,
    caret: usize,
    /// Everything is chosen: what is typed next takes its place.
    all: bool,
    /// The last key, or when it was opened.
    pub used: Instant,
}

impl Default for Field {
    fn default() -> Field {
        Field { text: Vec::new(), caret: 0, all: false, used: Instant::now() }
    }
}

impl Field {
    pub fn is_empty(&self) -> bool {
        self.text.iter().all(|c| c.is_whitespace())
    }

    pub fn put(&mut self, text: &str) {
        self.text = text.chars().take(LONGEST).collect();
        (self.caret, self.all, self.used) = (self.text.len(), false, Instant::now());
    }

    /// Takes the words out, to be sent.
    pub fn take(&mut self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let text: String = std::mem::take(&mut self.text).into_iter().collect();
        (self.caret, self.all) = (0, false);
        Some(text.trim().to_string())
    }

    fn insert(&mut self, text: &str) {
        self.drop_chosen();
        let new: Vec<char> = text.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else if c == '\t' { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).take(LONGEST.saturating_sub(self.text.len())).collect();
        let long = new.len();
        self.text.splice(self.caret..self.caret, new);
        self.caret += long;
    }

    /// Whether there was anything chosen.
    fn drop_chosen(&mut self) -> bool {
        if std::mem::take(&mut self.all) {
            self.text.clear();
            self.caret = 0;
            return true;
        }
        false
    }

    /// The beginning of the word before the caret, or the end of the one behind it.
    fn word(&self, back: bool) -> usize {
        let mut at = self.caret;
        let step = |at: usize| if back { at.checked_sub(1) } else { (at < self.text.len()).then_some(at + 1) };
        let letter = |at: usize| self.text[if back { at - 1 } else { at }].is_alphanumeric();
        let mut inside = false;
        while let Some(next) = step(at) {
            let now = letter(at);
            if inside && !now {
                break;
            }
            inside |= now;
            at = next;
        }
        at
    }

    fn lines(&self, fonts: &Fonts) -> Vec<(usize, String)> {
        fonts.wrap(&self.text.iter().collect::<String>(), LETTERS, false, WIDE - 2.0 * PAD.0)
    }

    /// The line the caret is in, and how far into it.
    fn place(&self, fonts: &Fonts, lines: &[(usize, String)]) -> (usize, f32) {
        let line = lines.iter().rposition(|(from, _)| *from <= self.caret).unwrap_or(0);
        let from = lines.get(line).map_or(0, |l| l.0);
        let before: String = self.text[from.min(self.caret)..self.caret].iter().collect();
        (line, fonts.wide(&before, LETTERS, false).min(WIDE - 2.0 * PAD.0))
    }

    /// A line up or down, to the letter nearest to where the caret was.
    fn climb(&mut self, down: bool, fonts: &Fonts) {
        let lines = self.lines(fonts);
        let (line, x) = self.place(fonts, &lines);
        let Some((from, words)) = (if down { Some(line + 1) } else { line.checked_sub(1) }).and_then(|n| lines.get(n)) else {
            self.caret = if down { self.text.len() } else { 0 };
            return;
        };
        let mut best = (f32::MAX, 0);
        let mut wide = 0.0;
        for (n, c) in words.chars().map(Some).chain([None]).enumerate() {
            if (wide - x).abs() < best.0 {
                best = ((wide - x).abs(), n);
            }
            wide += c.map_or(0.0, |c| fonts.wide(c.encode_utf8(&mut [0; 4]), LETTERS, false));
        }
        self.caret = from + best.1;
    }

    pub fn typed(&mut self, what: Typed, fonts: &Fonts) -> Did {
        self.used = Instant::now();
        let (name, word, shift) = match what {
            Typed::Text(text) => {
                self.insert(&text);
                return Did::Changed;
            }
            Typed::All => {
                self.all = !self.text.is_empty();
                return Did::Changed;
            }
            Typed::Left => return Did::Close,
            Typed::Key { name, word, shift } => (name, word, shift),
        };
        match name {
            "enter" if shift => self.insert("\n"),
            "enter" => return self.take().map_or(Did::Nothing, Did::Send),
            "escape" => return Did::Close,
            "backspace" | "delete" => {
                if !self.drop_chosen() {
                    let back = name == "backspace";
                    let to = match (back, word) {
                        (_, true) => self.word(back),
                        (true, false) => self.caret.saturating_sub(1),
                        (false, false) => (self.caret + 1).min(self.text.len()),
                    };
                    self.text.drain(to.min(self.caret)..to.max(self.caret));
                    self.caret = self.caret.min(to);
                }
            }
            "left" | "right" | "up" | "down" | "home" | "end" => {
                let chosen = std::mem::take(&mut self.all);
                match name {
                    "left" if chosen => self.caret = 0,
                    "right" if chosen => self.caret = self.text.len(),
                    "left" if word => self.caret = self.word(true),
                    "right" if word => self.caret = self.word(false),
                    "left" => self.caret = self.caret.saturating_sub(1),
                    "right" => self.caret = (self.caret + 1).min(self.text.len()),
                    "home" if word => self.caret = 0,
                    "end" if word => self.caret = self.text.len(),
                    "home" => self.caret = self.text[..self.caret].iter().rposition(|c| *c == '\n').map_or(0, |at| at + 1),
                    "end" => self.caret = self.text[self.caret..].iter().position(|c| *c == '\n').map_or(self.text.len(), |at| self.caret + at),
                    _ => self.climb(name == "down", fonts),
                }
            }
            _ => return Did::Nothing,
        }
        Did::Changed
    }

    /// The size of its picture.
    pub fn size(&self, fonts: &Fonts) -> (f32, f32) {
        let lines = self.lines(fonts).len().clamp(1, MOST);
        (WIDE + 2.0 * EDGE, lines as f32 * LINE + 2.0 * (PAD.1 + EDGE))
    }

    /// The caret is seen half of the time, and always right after a key.
    pub fn blinks(&self) -> bool {
        self.used.elapsed().as_millis() % 1060 < 530
    }

    /// `asks`: what stands in it while it is empty.
    pub fn picture(&self, scale: f32, fonts: &Fonts, asks: &str) -> Option<Pixmap> {
        let (w, h) = self.size(fonts);
        let mut out = Pixmap::new((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32)?;
        let place = Transform::from_scale(scale, scale);
        let shape = super::rounded(EDGE, EDGE, w - 2.0 * EDGE, h - 2.0 * EDGE, 20.0)?;
        ground(&mut out, &shape, PAPER, place);
        let lines = self.lines(fonts);
        let (at, x) = self.place(fonts, &lines);
        let shown = lines.len().min(MOST);
        let first = (at + 1).saturating_sub(shown);
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        for (n, (_, words)) in lines.iter().enumerate().skip(first).take(shown) {
            let top = EDGE + PAD.1 + (n - first) as f32 * LINE;
            if self.all {
                paint.set_color_rgba8(0xC4, 0x62, 0x2D, 0xB0);
                let long = fonts.wide(words, LETTERS, false).max(4.0);
                if let Some(band) = super::rounded(EDGE + PAD.0 - 2.0, top, long + 4.0, LINE, 3.0) {
                    out.fill_path(&band, &paint, FillRule::Winding, place, None);
                }
            }
            fonts.draw(&mut out, words, EDGE + PAD.0, top + LINE / 2.0 + LETTERS * 0.35, LETTERS, false, INK, place);
        }
        if self.text.is_empty() {
            fonts.draw(&mut out, asks, EDGE + PAD.0 + 3.0, EDGE + PAD.1 + LINE / 2.0 + LETTERS * 0.35, LETTERS, false, [0x94, 0x8B, 0x7C, 0xFF], place);
        }
        if self.blinks() && !self.all {
            paint.set_color_rgba8(0xF2, 0xA6, 0x5A, 0xFF);
            if let Some(caret) = super::rounded(EDGE + PAD.0 + x - 0.8, EDGE + PAD.1 + (at - first) as f32 * LINE + 1.5, 1.8, LINE - 3.0, 0.9) {
                out.fill_path(&caret, &paint, FillRule::Winding, place, None);
            }
        }
        Some(out)
    }
}

fn ground(out: &mut Pixmap, shape: &resvg::tiny_skia::Path, color: [u8; 4], place: Transform) {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    for (wide, alpha) in [(8.0, 10), (5.0, 18), (2.5, 26)] {
        paint.set_color_rgba8(10, 6, 4, alpha);
        out.stroke_path(shape, &paint, &Stroke { width: wide, ..Stroke::default() }, place.pre_translate(0.0, 1.0), None);
    }
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    out.fill_path(shape, &paint, FillRule::Winding, place, None);
}

/// The round button beside the box that sends what stands in it. `ready`: there is something.
pub fn send_button(scale: f32, ready: bool) -> Option<Pixmap> {
    let side = SEND + 2.0 * EDGE;
    let mut out = Pixmap::new((side * scale).round().max(1.0) as u32, (side * scale).round().max(1.0) as u32)?;
    let place = Transform::from_scale(scale, scale);
    let mut circle = PathBuilder::new();
    circle.push_circle(side / 2.0, side / 2.0, SEND / 2.0);
    ground(&mut out, &circle.finish()?, if ready { [0xFF, 0xFB, 0xF2, 0xFF] } else { PAPER }, place);
    let mut arrow = PathBuilder::new();
    let (x, y) = (side / 2.0, side / 2.0);
    arrow.move_to(x, y + 7.5);
    arrow.line_to(x, y - 7.0);
    arrow.move_to(x - 6.0, y - 1.0);
    arrow.line_to(x, y - 7.0);
    arrow.line_to(x + 6.0, y - 1.0);
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    let ink = if ready { [0x1F, 0x17, 0x13] } else { [0x94, 0x8B, 0x7C] };
    paint.set_color_rgba8(ink[0], ink[1], ink[2], 0xFF);
    let line = Stroke { width: 2.4, line_cap: resvg::tiny_skia::LineCap::Round, line_join: resvg::tiny_skia::LineJoin::Round, ..Stroke::default() };
    out.stroke_path(&arrow.finish()?, &paint, &line, place, None);
    Some(out)
}

/// The room of the button's picture around it.
pub fn send_size() -> f32 {
    SEND + 2.0 * EDGE
}

// ---- whose turn it is ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Who {
    #[default]
    Nobody,
    Model,
    User,
}

#[derive(Default)]
struct State {
    who: Who,
    /// How many messages were typed at the companion.
    sent: u64,
}

/// Whose turn at the keyboard and the pointer it is.
#[derive(Default)]
pub struct Turn {
    state: Mutex<State>,
    news: Condvar,
}

/// Why a step of the model is not done now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The user wrote something meanwhile, which the model should read first.
    Wrote,
    /// The user is still typing.
    Types,
    Stopped,
}

/// The model's turn; it ends when this goes, whatever happened.
pub struct Grip(Arc<Turn>);

impl Drop for Grip {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        if state.who == Who::Model {
            state.who = Who::Nobody;
        }
        self.0.news.notify_all();
    }
}

impl Turn {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The model wants to do something. It waits while the user types.
    pub fn model(self: &Arc<Self>, stop: &AtomicBool, patience: Duration) -> Result<Grip, Held> {
        let since = Instant::now();
        let mut state = self.lock();
        let sent = state.sent;
        while state.who == Who::User {
            if stop.load(Ordering::Relaxed) {
                return Err(Held::Stopped);
            }
            if since.elapsed() >= patience {
                return Err(Held::Types);
            }
            state = self.news.wait_timeout(state, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        }
        if state.sent != sent {
            return Err(Held::Wrote);
        }
        state.who = Who::Model;
        drop(state);
        Ok(Grip(self.clone()))
    }

    /// The user wants to type. Not in the middle of a step.
    pub fn user(&self) -> bool {
        let mut state = self.lock();
        if state.who == Who::Model {
            return false;
        }
        state.who = Who::User;
        true
    }

    /// The user is done, with a message or without.
    pub fn over(&self, sent: bool) {
        let mut state = self.lock();
        if state.who == Who::User {
            state.who = Who::Nobody;
        }
        state.sent += u64::from(sent);
        self.news.notify_all();
    }

    pub fn types(&self) -> bool {
        self.lock().who == Who::User
    }

    pub fn models(&self) -> bool {
        self.lock().who == Who::Model
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &'static str) -> Typed {
        Typed::Key { name, word: false, shift: false }
    }

    fn typed(field: &mut Field, all: impl IntoIterator<Item = Typed>) -> String {
        let fonts = Fonts::default();
        for one in all {
            field.typed(one, &fonts);
        }
        field.text.iter().collect()
    }

    #[test]
    fn it_is_edited_like_any_box() {
        let mut field = Field::default();
        let word = |name| Typed::Key { name, word: true, shift: false };
        assert_eq!(typed(&mut field, [Typed::Text("Open the big map".into()), word("backspace"), Typed::Text("clöck".into())]), "Open the big clöck");
        assert_eq!(typed(&mut field, [key("home"), key("delete"), Typed::Text("o".into()), word("right"), word("right"), Typed::Text(",".into())]), "open the, big clöck");
        assert_eq!(typed(&mut field, [key("end"), key("left"), key("backspace"), Typed::Key { name: "enter", word: false, shift: true }]), "open the, big clö\nk");
        assert_eq!(typed(&mut field, [key("up"), Typed::Text("X".into())]), "Xopen the, big clö\nk");
        assert_eq!(typed(&mut field, [Typed::All, Typed::Text("a\r\nb\tc\u{7}".into())]), "a\nb c");
        assert_eq!(typed(&mut field, [Typed::All, key("backspace"), key("backspace"), key("left"), key("down")]), "");
        let fonts = Fonts::default();
        assert!(matches!(field.typed(key("enter"), &fonts), Did::Nothing), "nothing to send");
        field.typed(Typed::Text("  Save it \n".into()), &fonts);
        assert!(matches!(field.typed(key("enter"), &fonts), Did::Send(text) if text == "Save it"));
        assert!(field.is_empty() && matches!(field.typed(key("escape"), &fonts), Did::Close) && matches!(field.typed(Typed::Left, &fonts), Did::Close));
    }

    #[test]
    fn it_grows_with_its_words_and_shows_the_caret() {
        let fonts = Fonts::default();
        let mut field = Field::default();
        let (wide, high) = field.size(&fonts);
        let empty = field.picture(1.0, &fonts, "Type a message").unwrap();
        assert_eq!((empty.width(), empty.height()), (wide as u32, high as u32));
        // The caret at its left end, right after it was opened.
        assert!(empty.pixel((EDGE + PAD.0) as u32, (high / 2.0) as u32).unwrap().red() > 200);
        field.put(&"Tell the harbour master about the plan of today. ".repeat(3));
        let more = field.size(&fonts);
        assert!(more.0 == wide && more.1 > high + LINE);
        field.put(&"line\n".repeat(40));
        assert_eq!(field.size(&fonts).1, high + (MOST - 1) as f32 * LINE);
        assert!(field.picture(1.5, &fonts, "").is_some() && send_button(1.0, true).is_some());
    }

    #[test]
    fn the_model_holds_still_while_the_user_types() {
        let (turn, stop) = (Arc::new(Turn::default()), AtomicBool::new(false));
        let soon = Duration::from_millis(60);
        // In the middle of a step the box does not open.
        let grip = turn.model(&stop, soon).ok().unwrap();
        assert!(turn.models() && !turn.user());
        drop(grip);
        assert!(turn.user() && turn.types());
        assert_eq!(turn.model(&stop, soon).err(), Some(Held::Types));
        let later = |sent: bool| {
            let other = turn.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(80));
                other.over(sent);
            })
        };
        let wait = later(false);
        assert!(turn.model(&stop, Duration::from_secs(9)).is_ok(), "it was closed without a word");
        wait.join().unwrap();
        turn.user();
        let wait = later(true);
        assert_eq!(turn.model(&stop, Duration::from_secs(9)).err(), Some(Held::Wrote));
        wait.join().unwrap();
        // The step after that one is done.
        assert!(turn.model(&stop, soon).is_ok());
        turn.user();
        stop.store(true, Ordering::Relaxed);
        assert_eq!(turn.model(&stop, Duration::from_secs(9)).err(), Some(Held::Stopped));
    }
}

//! Looking at the desktop: windows, their element lists and what is only drawn, put together into
//! the scene the model is told about.

use super::align::{drift, plain, stands, straighten, whereabouts};
use super::element::{kept, Element, Kind, Role, Told, Window};
use super::gaps::{marks, rest, Gaps};
use super::geometry::{desktop, uncovered, Rect, Screen};
use super::ocr::{Line, Reader};
use super::picture::{join, Picture};
use super::scene::{Scene, Shown, Thing};
use super::tidy::{known_places, tidy, Item};
use super::titlebar::{self, Order};
use image::RgbaImage;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How a system lets itself be looked at.
pub trait Eyes: Send {
    fn screens(&mut self) -> Result<Vec<Screen>, String>;
    /// All windows, the front one first.
    fn windows(&mut self) -> Result<Vec<Window>, String>;
    fn read(&mut self, windows: &[Window]) -> Vec<Told>;
    fn picture(&mut self, screen: &Screen) -> Result<RgbaImage, String>;
    /// The model's own pointer and notes are not in the pictures.
    fn without_own(&self) -> bool {
        false
    }
    /// How long the programs have been still. None: they do not say.
    fn still(&self) -> Option<Duration> {
        None
    }
}

pub struct Watcher {
    pub eyes: Box<dyn Eyes>,
    /// Text recognition; without its files only the lists are read.
    pub reader: Option<Arc<Reader>>,
    pub gaps: Gaps,
    /// Read places that keep moving as well: while the wheel turns, a list looks like a film.
    pub films: bool,
    pub scene: Scene,
    /// Where the model's own pointer and notes lie: nothing to read there.
    pub blind: Vec<Rect>,
    /// Windows of this program.
    own: fn(&Window) -> bool,
    /// Why no picture could be taken, told once.
    pub blinded: Option<String>,
    /// Which buttons the desktop's title bars have.
    order: Order,
    /// The last reading of every window, for those that are not read this time.
    kept: HashMap<String, Shown>,
    /// When the icons on a desktop were read last. They seldom change, and there are many places
    /// for them to ask about.
    icons: HashMap<String, Instant>,
    /// How long the last look took, and how much of it was reading pictures.
    pub took: (Duration, Duration),
}

/// How old the icons on the desktop may be.
const ICONS: Duration = Duration::from_secs(3);

/// KDE tells an icon as a drawn area with its name written below it, and one called "undefined"
/// for every place without an icon.
fn as_icons(elements: &mut Vec<Element>) {
    let same = |a: &str, b: &str| {
        let bare = |t: &str| t.chars().filter(|c| !matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{AD}')).collect::<String>();
        !a.is_empty() && bare(a) == bare(b)
    };
    let mut gone = vec![false; elements.len()];
    for at in 0..elements.len() {
        if elements[at].role != Role::Canvas {
            continue;
        }
        let below: Vec<usize> = (0..elements.len()).filter(|n| elements[*n].parent == Some(at)).collect();
        if below.is_empty() && elements[at].name == "undefined" {
            gone[at] = true;
        } else if let Some(label) = below.iter().copied().find(|n| elements[*n].role == Role::Text && same(&elements[*n].name, &elements[at].name)) {
            elements[at].role = Role::Item;
            gone[label] = true;
        }
    }
    let mut places: Vec<Option<usize>> = Vec::with_capacity(elements.len());
    let mut next = 0;
    for gone in &gone {
        places.push((!gone).then_some(next));
        next += usize::from(!gone);
    }
    let mut stay = gone.iter().map(|g| !g);
    elements.retain(|_| stay.next() == Some(true));
    for element in elements.iter_mut() {
        element.parent = element.parent.and_then(|p| places[p]);
    }
}

/// Pictures of the screens, taken when the first is needed.
struct Shots<'a> {
    screens: &'a [Screen],
    taken: HashMap<usize, Option<Picture>>,
    problem: Option<String>,
}

impl Shots<'_> {
    fn of(&mut self, eyes: &mut dyn Eyes, area: &Rect) -> Option<Picture> {
        for screen in self.screens.iter().filter(|s| s.area.cut(area).is_some()) {
            if !self.taken.contains_key(&screen.number) {
                let shot = match eyes.picture(screen) {
                    Ok(image) => Some(Picture { image, area: screen.area }),
                    Err(problem) => {
                        self.problem = Some(problem);
                        None
                    }
                };
                self.taken.insert(screen.number, shot);
            }
        }
        // Only the pictures in question are joined.
        let parts: Vec<Picture> = self.taken.values().flatten().filter_map(|p| p.cut(area)).collect();
        join(&parts, area)
    }
}

impl Watcher {
    /// Another text recognition, or none. What was read before is read again with it.
    pub fn reads_with(&mut self, reader: Option<Arc<Reader>>) {
        let same = match (&self.reader, &reader) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.gaps = Gaps::default();
            self.reader = reader;
        }
    }

    pub fn new(eyes: Box<dyn Eyes>, reader: Option<Arc<Reader>>, own: fn(&Window) -> bool) -> Watcher {
        Watcher { eyes, reader, gaps: Gaps::default(), films: false, scene: Scene::default(), blind: Vec::new(), own, blinded: None, order: Order::of_user(), kept: HashMap::new(), icons: HashMap::new(), took: Default::default() }
    }

    /// How far the things around this one are drawn from where they are said to be, read from the picture.
    pub fn drift(&mut self, thing: &Thing) -> Option<f64> {
        let (rows, lines) = self.rows_and_lines(thing)?;
        drift(&rows, &lines)
    }

    /// Whether the picture shows this thing where it is said to be. None: that cannot be read there.
    pub fn stands(&mut self, thing: &Thing) -> Option<bool> {
        let (rows, lines) = self.rows_and_lines(thing)?;
        if drift(&rows, &lines).is_some() {
            return Some(false);
        }
        stands(&thing.item.name, &thing.item.at, &lines)
    }

    /// The things around this one as they are said to be, and what is read there.
    fn rows_and_lines(&mut self, thing: &Thing) -> Option<(Vec<(&str, Rect)>, Vec<Line>)> {
        let reader = self.reader.clone()?;
        let screens = self.eyes.screens().ok()?;
        let near = |t: &&Thing| t.window == thing.window && t.item.group == thing.item.group && !t.item.at.is_empty() && !t.item.name.is_empty() && (t.item.at.middle().1 - thing.item.at.middle().1).abs() < 90.0;
        let rows: Vec<(&str, Rect)> = self.scene.things.iter().filter(near).map(|t| (t.item.name.as_str(), t.item.at)).collect();
        let area = rows.iter().map(|(_, at)| *at).reduce(|a, b| a.join(&b))?.grow(30.0);
        let area = area.cut(&self.scene.window(thing.window)?.window.frame)?;
        let picture = Shots { screens: &screens, taken: HashMap::new(), problem: None }.of(self.eyes.as_mut(), &area)?;
        let whole = Rect::new(0.0, 0.0, f64::from(picture.image.width()), f64::from(picture.image.height()));
        let lines = reader.read(&picture.image, &[whole], picture.scale()).ok()?;
        let lines: Vec<Line> = lines.into_iter().map(|line| Line { at: picture.desktop(&line.at), ..line }).collect();
        Some((rows, lines))
    }

    /// Look at the desktop as it is now. `films`: also read places that keep moving.
    pub fn look(&mut self, films: bool) -> Result<(), String> {
        let started = Instant::now();
        let mut reading = Duration::ZERO;
        let screens = self.eyes.screens()?;
        let mut windows = self.eyes.windows()?;
        let mut shots = Shots { screens: &screens, taken: HashMap::new(), problem: None };
        let own = self.own;
        let focus = self.scene.focus().and_then(|f| self.scene.window(f)).map(|w| (w.window.key.clone(), w.window.pid));
        // Which windows are read: with a focus only those of its program and the one in front.
        let wanted: Vec<bool> = {
            let covers: Vec<Rect> = windows.iter().map(|w| if w.minimized || w.lost { Rect::default() } else { w.frame }).collect();
            windows
                .iter()
                .enumerate()
                .map(|(at, w)| {
                    if w.minimized || own(w) {
                        return false;
                    }
                    if w.kind == Kind::Back && !w.front && self.icons.get(&w.key).is_some_and(|at| at.elapsed() < ICONS) {
                        return false;
                    }
                    let over: Vec<Rect> = covers[..at].iter().filter(|r| !r.is_empty()).copied().collect();
                    let seen: f64 = uncovered(w.frame, &over).iter().map(Rect::area).sum();
                    let hidden = !w.lost && seen < w.frame.area() * 0.02;
                    let aside = focus.as_ref().is_some_and(|(key, pid)| *key != w.key && (*pid != w.pid || *pid == 0) && !w.front);
                    !hidden && !aside
                })
                .collect()
        };
        let asked: Vec<Window> = windows.iter().zip(&wanted).filter(|(_, w)| **w).map(|(w, _)| w.clone()).collect();
        let mut told: Vec<Option<Told>> = Vec::with_capacity(windows.len());
        let mut answers = self.eyes.read(&asked).into_iter();
        for wanted in &wanted {
            told.push(if *wanted { answers.next() } else { None });
        }
        // Desktops that do not say where windows are: find them by their words.
        let mut screen_lines: Vec<Line> = Vec::new();
        if windows.iter().zip(&wanted).any(|(w, wanted)| w.lost && *wanted) {
            let since = Instant::now();
            if let Some(reader) = self.reader.clone() {
                for screen in &screens {
                    if let Some(picture) = shots.of(self.eyes.as_mut(), &screen.area) {
                        screen_lines.extend(self.gaps.read(&reader, &format!("screen {}", screen.name), &picture, &[], &self.blind, films)?);
                    }
                }
            }
            for (window, told) in windows.iter_mut().zip(told.iter_mut()) {
                let Some(told) = told.as_mut().filter(|_| window.lost) else { continue };
                match whereabouts(&told.elements, &screen_lines).or_else(|| alone(window, &screens)) {
                    Some((x, y)) => {
                        window.frame = window.frame.shift(x, y);
                        window.inside = window.inside.shift(x, y);
                        for element in told.elements.iter_mut().filter(|e| !e.at.is_empty()) {
                            element.at = element.at.shift(x, y);
                        }
                        window.lost = false;
                    }
                    None => told.elements.clear(),
                }
                if !window.lost && window.front {
                    // What stands on it is no word of the windows below.
                    screen_lines.retain(|l| l.at.share_in(&window.frame) < 0.5);
                }
            }
            // Which of the others lies over which is unknown: where two are at the same place, only
            // what can be read there is in sight.
            let stage = |w: &Window| w.kind == Kind::Panel && w.frame.area() >= desktop(&screens).area() * 0.9;
            let places: Vec<Rect> = windows.iter().map(|w| if w.lost || w.minimized || stage(w) { Rect::default() } else { w.frame }).collect();
            for (at, told) in told.iter_mut().enumerate().filter(|(at, _)| !windows[*at].front && !places[*at].is_empty()) {
                let Some(told) = told else { continue };
                let others: Vec<Rect> = places.iter().enumerate().filter(|(n, r)| *n != at && !r.is_empty()).map(|(_, r)| *r).collect();
                told.elements = only_readable(std::mem::take(&mut told.elements), &screen_lines, &others);
            }
            reading += since.elapsed();
        }
        // A menu can be a window of the desktop and a part of its program's window at the same time.
        let folded = |t: &Option<Told>| -> Vec<Rect> {
            let Some(told) = t else { return Vec::new() };
            let mut places = Vec::new();
            for (at, top) in told.elements.iter().enumerate().filter(|(_, e)| e.popup) {
                places.push(top.at);
                // Chromium gives the list of a choice the place of the choice; its entries are right.
                places.extend(told.elements.iter().filter(|e| e.parent == Some(at) && !e.at.is_empty()).map(|e| e.at).reduce(|a, b| a.join(&b)));
            }
            places.retain(|place| !place.is_empty());
            places
        };
        let popups: Vec<Vec<Rect>> = told.iter().map(folded).collect();
        let twice: Vec<bool> = windows
            .iter()
            .zip(&told)
            .map(|(w, t)| {
                w.kind == Kind::Popup
                    && t.as_ref().is_some_and(|t| t.elements.is_empty())
                    && windows.iter().zip(&popups).any(|(o, p)| o.pid == w.pid && p.iter().any(|r| r.share_in(&w.frame) > 0.7 && w.frame.share_in(&r.grow(16.0)) > 0.7))
            })
            .collect();
        let mut keep = twice.iter().map(|t| !t);
        windows.retain(|_| keep.next() == Some(true));
        let mut keep = twice.iter().map(|t| !t);
        told.retain(|_| keep.next() == Some(true));
        let mut keep = twice.iter().map(|t| !t);
        let mut popups = popups;
        popups.retain(|_| keep.next() == Some(true));
        let covers: Vec<Rect> = windows.iter().map(|w| if w.minimized || w.lost || w.kind == Kind::Panel && w.frame.area() >= desktop(&screens).area() * 0.9 { Rect::default() } else { w.frame }).collect();
        // Where none has the keyboard, the model is told of the topmost.
        let foremost = if windows.iter().any(|w| w.front) { None } else { windows.iter().position(|w| !w.minimized && !own(w) && matches!(w.kind, Kind::Normal | Kind::Dialog)) };
        let mut shown: Vec<Shown> = Vec::with_capacity(windows.len());
        for (at, (window, told)) in windows.iter().zip(told).enumerate() {
            let Some(mut told) = told else {
                let mut kept = self.kept.get(&window.key).filter(|_| !window.minimized && !own(window)).cloned().unwrap_or_default();
                // A window that was moved in the meantime took its things along.
                let (dx, dy) = (window.frame.x - kept.window.frame.x, window.frame.y - kept.window.frame.y);
                for item in kept.items.iter_mut().filter(|i| !i.at.is_empty()) {
                    item.at = item.at.shift(dx, dy);
                }
                (kept.window, kept.own) = (window.clone(), own(window));
                shown.push(kept);
                continue;
            };
            if window.kind == Kind::Back {
                as_icons(&mut told.elements);
                self.icons.insert(window.key.clone(), Instant::now());
            }
            let over: Vec<Rect> = covers[..at].iter().filter(|r| !r.is_empty()).copied().collect();
            let deep = window.front || foremost == Some(at) || told.silent.is_some() || told.skewed || focus.as_ref().is_some_and(|(key, _)| *key == window.key) || self.scene.knows(&window.key);
            let mut seen: Vec<Line> = Vec::new();
            let mut bar: Vec<Item> = Vec::new();
            let strip = titlebar::strip(window).filter(|s| !window.lost && over.iter().all(|o| o.cut(s).is_none()));
            if let Some(reader) = self.reader.clone().filter(|_| deep && !window.lost && window.kind != Kind::Back) {
                let since = Instant::now();
                if let Some(picture) = shots.of(self.eyes.as_mut(), &window.frame) {
                    // Menus of other programs lie over everything.
                    let others = popups.iter().enumerate().filter(|(n, _)| *n != at).flat_map(|(_, p)| p);
                    // The title is known already, and its buttons are no text.
                    let mut skip: Vec<Rect> = over.iter().chain(others).chain(&titlebar::strip(window)).copied().collect();
                    if strip.is_some() {
                        bar = titlebar::buttons(&picture, window, &self.order);
                    }
                    let lines = if told.skewed {
                        let lines = self.gaps.read(&reader, &window.key, &picture, &skip, &self.blind, films)?;
                        straighten(&mut told.elements, &lines);
                        lines
                    } else {
                        skip.extend(known_places(&told.elements));
                        self.gaps.read(&reader, &window.key, &picture, &skip, &self.blind, films)?
                    };
                    seen = rest(lines, &known_places(&told.elements), &all_words(window, &told.elements));
                }
                reading += since.elapsed();
            } else if told.skewed {
                straighten(&mut told.elements, &[]);
            }
            let (mut items, popups) = tidy(&window.title, &window.app, &told.elements);
            items.extend(bar);
            place_seen(&mut items, seen);
            let this = Shown { window: window.clone(), items, popups, silent: told.silent, beyond: told.beyond, own: false };
            self.kept.insert(window.key.clone(), this.clone());
            shown.push(this);
        }
        self.blinded = shots.problem.take();
        let open: Vec<&str> = windows.iter().map(|w| w.key.as_str()).collect();
        self.kept.retain(|key, _| open.contains(&key.as_str()));
        self.icons.retain(|key, _| open.contains(&key.as_str()));
        self.gaps.forget(&|key| key.starts_with("screen ") || open.contains(&key));
        self.scene.update(screens, shown);
        self.took = (started.elapsed(), reading);
        Ok(())
    }

    /// Look again until nothing moves any more, at most so long. A program that answers a click
    /// with a page of its own needs a moment.
    pub fn settle(&mut self, least: Duration, most: Duration) -> Result<(), String> {
        let started = Instant::now();
        std::thread::sleep(least);
        while started.elapsed() < most {
            match self.eyes.still() {
                Some(still) if still < Duration::from_millis(110) => std::thread::sleep(Duration::from_millis(30)),
                _ => break,
            }
        }
        // Menus fade out and pages slide in: wait until the picture is still as well.
        if self.reader.is_some() {
            let area = self.eyes.windows().ok().and_then(|w| w.iter().find(|w| w.front && !w.lost && !w.frame.is_empty()).map(|w| w.frame));
            let mut before: Option<Vec<u64>> = None;
            let mut last = usize::MAX;
            while let Some(area) = area.filter(|_| started.elapsed() < most) {
                let Ok(picture) = self.picture(&area) else { break };
                let now = marks(&picture.image);
                let different = before.as_ref().map_or(usize::MAX, |b| if b.len() == now.len() { b.iter().zip(&now).filter(|(a, b)| a != b).count() } else { usize::MAX });
                // A blinking cursor is two tiles; a film changes as much every time.
                if different <= 2 || (different != usize::MAX && last != usize::MAX && different.abs_diff(last) * 5 <= last) {
                    break;
                }
                last = different;
                before = Some(now);
                std::thread::sleep(Duration::from_millis(45));
            }
        }
        self.look(self.films)
    }

    /// A picture of a part of the desktop.
    pub fn picture(&mut self, area: &Rect) -> Result<Picture, String> {
        let screens = self.eyes.screens()?;
        let mut shots = Shots { screens: &screens, taken: HashMap::new(), problem: None };
        shots.of(self.eyes.as_mut(), area).ok_or_else(|| shots.problem.take().unwrap_or_else(|| String::from("this place is on no screen")))
    }
}

/// A maximized window needs no search: it is as large as its screen, or nearly.
fn alone(window: &Window, screens: &[Screen]) -> Option<(f64, f64)> {
    let fits = |s: &&Screen| (s.area.w - window.frame.w).abs() < 2.0 && (0.0..80.0).contains(&(s.area.h - window.frame.h));
    let mut fitting = screens.iter().filter(fits);
    let one = fitting.next().filter(|_| window.front)?;
    fitting.next().is_none().then_some((one.area.x, one.area.bottom() - window.frame.h))
}

/// Of a window that may be covered by others: what can be read at its place, and what lies between.
fn only_readable(elements: Vec<Element>, lines: &[Line], others: &[Rect]) -> Vec<Element> {
    let read = |e: &Element| {
        if !others.iter().any(|o| e.at.share_in(o) > 0.4) {
            return true;
        }
        let name = plain(&e.name);
        name.len() >= 2 && lines.iter().any(|l| l.at.cut(&e.at.grow(6.0)).is_some() && plain(&l.text).contains(&name))
    };
    let mut keep: Vec<bool> = elements.iter().map(read).collect();
    for at in (0..elements.len()).rev() {
        if keep[at] {
            if let Some(parent) = elements[at].parent {
                keep[parent] = true;
            }
        }
    }
    kept(elements, &keep)
}

fn all_words(window: &Window, elements: &[Element]) -> Vec<String> {
    let mut words = vec![window.title.clone(), window.app.clone()];
    for element in elements {
        for text in [Some(&element.name), element.value.as_ref(), Some(&element.hint).filter(|_| element.role.takes_text())].into_iter().flatten() {
            if !text.trim().is_empty() {
                words.push(text.clone());
            }
        }
    }
    words
}

/// Texts from the picture go to the drawn area they are in, or where they are read: between the
/// things above and below them.
fn place_seen(items: &mut Vec<Item>, lines: Vec<Line>) {
    for line in lines {
        let mut item = Item { role: Role::Seen, name: line.text, at: line.at, ..Item::default() };
        let sure = line.sure > 0.88;
        // Icons look like letters now and then: "00" for two rings.
        let letters = item.name.chars().filter(|c| c.is_alphabetic()).count();
        let icon = letters < 2 && items.iter().any(|i| i.role.works() && !i.role.takes_text() && line.at.share_in(&i.at) > 0.7 && i.at.h < 60.0);
        if icon {
            continue;
        }
        // Half-drawn letters of a button that is being pressed are no name.
        if !sure && items.iter().any(|i| matches!(i.role, Role::Button | Role::Toggle) && !i.name.is_empty() && line.at.share_in(&i.at) > 0.8) {
            continue;
        }
        // What names a button without a name: its own words, drawn by the program.
        let bare = items.iter_mut().find(|i| i.role.works() && !i.role.takes_text() && i.name.is_empty() && line.at.share_in(&i.at) > 0.8 && i.at.h < line.at.h * 3.5);
        if let Some(bare) = bare {
            bare.name = item.name;
            continue;
        }
        // A button called "All clear" on which "AC" is written: people call it by what they see.
        let named = items.iter_mut().find(|i| matches!(i.role, Role::Button | Role::Toggle | Role::Tab | Role::Link) && line.at.share_in(&i.at) > 0.8 && i.at.h < 200.0 && item.name.len() < 40);
        if let Some(named) = named {
            let before = named.name.len();
            named.name = format!("{} ({})", named.name, item.name);
            named.written += named.name.len() - before;
            continue;
        }
        let area = items.iter().rposition(|i| i.role.drawn() && line.at.share_in(&i.at) > 0.6);
        let after = area.map(|at| {
            let mut to = at + 1;
            while to < items.len() && items[to].role == Role::Seen && items[to].at.share_in(&items[at].at) > 0.6 {
                to += 1;
            }
            item.group = items[at].group.clone();
            to
        });
        items.insert(after.unwrap_or(items.len()), item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_text_stands_with_its_area_and_names_bare_buttons() {
        let at = |x: f64, y: f64, w: f64, h: f64| Rect::new(x, y, w, h);
        let mut items = vec![
            Item { role: Role::Canvas, name: "Chart".into(), at: at(0.0, 0.0, 300.0, 200.0), ..Item::default() },
            Item { role: Role::Button, at: at(0.0, 210.0, 80.0, 30.0), ..Item::default() },
        ];
        let line = |text: &str, r: Rect| Line { text: text.into(), sure: 1.0, at: r };
        place_seen(&mut items, vec![line("38 kn", at(20.0, 20.0, 40.0, 14.0)), line("Reload", at(15.0, 216.0, 50.0, 16.0)), line("42 kn", at(20.0, 60.0, 40.0, 14.0))]);
        let told: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(told, ["Chart", "38 kn", "42 kn", "Reload"]);
        let mut keys = vec![Item { role: Role::Button, name: "All clear".into(), at: at(0.0, 0.0, 300.0, 140.0), ..Item::default() }];
        place_seen(&mut keys, vec![line("AC", at(130.0, 50.0, 40.0, 30.0))]);
        assert_eq!(keys[0].name, "All clear (AC)");
    }

    #[test]
    fn a_covered_part_of_a_window_is_not_told() {
        let element = |parent: Option<usize>, name: &str, y: f64| Element { parent, name: name.into(), role: Role::Button, at: Rect::new(0.0, y, 80.0, 20.0), ..Element::default() };
        let all = vec![Element { role: Role::Panel, at: Rect::new(0.0, 0.0, 500.0, 500.0), ..Element::default() }, element(Some(0), "Open", 0.0), element(Some(0), "Close", 40.0)];
        let lines = [Line { text: "Open".into(), sure: 1.0, at: Rect::new(10.0, 2.0, 40.0, 14.0) }];
        let left = only_readable(all.clone(), &lines, &[Rect::new(300.0, 300.0, 500.0, 500.0)]);
        assert_eq!(left.len(), 3, "nothing lies over them");
        let left = only_readable(all, &lines, &[Rect::new(0.0, 0.0, 500.0, 500.0)]);
        assert_eq!(left.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["", "Open"]);
    }
}

//! What the model is told: every window and every thing in it with a short number that stays, only
//! what can be seen, and after a step only what changed since it was told last.

use super::align::{alike, holds, misread, plain};
use super::element::{one_line, Kind, Role, Silent, Tick, Window};
use super::geometry::{screen_of, uncovered, Rect, Screen};
use super::tidy::Item;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// A window as it was read just now.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub window: Window,
    pub items: Vec<Item>,
    /// Where menus and lists lie that are folded out over it.
    pub popups: Vec<Rect>,
    pub silent: Option<Silent>,
    /// Things out of sight in lists and pages.
    pub beyond: usize,
    /// It belongs to Autumn Natter: nothing in it is told or pressed.
    pub own: bool,
}

/// One numbered thing.
#[derive(Clone, Debug)]
pub struct Thing {
    pub number: u32,
    /// The number of its window.
    pub window: u32,
    pub item: Item,
    /// The place to press it: the middle of what can be seen of it.
    pub spot: (f64, f64),
    /// It is there, but a menu or another window lies over it.
    pub under: bool,
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub number: u32,
    pub window: Window,
    pub silent: Option<Silent>,
    pub beyond: usize,
    pub own: bool,
    /// How much of it other windows cover, 0 to 1.
    pub covered: f64,
}

/// What was last said about a thing.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    window: u32,
    /// Without the letters that were only read on it.
    words: String,
    written: String,
    value: String,
    at: Rect,
    /// How often it changed in a row without a rest: clocks and meters.
    restless: u8,
}

impl Said {
    /// Whether it reads differently now. That the letters on a button were read this time and not the
    /// last is no change of the program.
    fn changed(&self, now: &Said) -> bool {
        self.words != now.words || self.value != now.value || (!self.written.is_empty() && !now.written.is_empty() && self.written != now.written)
    }
}

#[derive(Default)]
pub struct Scene {
    next: u32,
    pub screens: Vec<Screen>,
    /// Front first.
    pub windows: Vec<Placed>,
    pub things: Vec<Thing>,
    /// Menus and lists that are folded out, with the window they belong to.
    pub popups: Vec<(u32, Rect)>,
    window_numbers: HashMap<String, u32>,
    /// Numbers that were given before: what comes back gets its old one.
    given: HashMap<(u32, String), u32>,
    /// Windows the model has read.
    known: HashSet<u32>,
    said: HashMap<u32, Said>,
    /// What went out of sight, and in which step: scrolled back to, it need not be told again.
    left: HashMap<u32, (Said, u32)>,
    step: u32,
    said_windows: HashMap<u32, String>,
    /// Those that were told as minimized.
    said_away: HashSet<u32>,
    /// The screen each was told on.
    said_on: HashMap<u32, usize>,
    front: Option<u32>,
    focus: Option<u32>,
}

const MOST_LETTERS: usize = 9000;
const LONGEST_VALUE: usize = 260;
/// For so many steps the model is trusted to remember what it was told.
const REMEMBERED: u32 = 30;

impl Scene {
    pub fn focus(&self) -> Option<u32> {
        self.focus
    }

    /// Whether what is in a window has been told and its changes since are.
    pub fn told_of(&self, window: u32) -> bool {
        self.known.contains(&window)
    }

    pub fn set_focus(&mut self, window: Option<u32>) {
        self.focus = window;
    }

    /// Whether the model has read this window.
    pub fn knows(&self, key: &str) -> bool {
        self.window_numbers.get(key).is_some_and(|n| self.known.contains(n))
    }

    /// Take over a new reading of the desktop: things that were there keep their numbers.
    pub fn update(&mut self, screens: Vec<Screen>, shown: Vec<Shown>) {
        let old: Vec<Thing> = std::mem::take(&mut self.things);
        let covers: Vec<Rect> = shown.iter().map(|s| if s.window.minimized { Rect::default() } else { s.window.frame }).collect();
        self.windows.clear();
        self.popups.clear();
        for (at, shown) in shown.into_iter().enumerate() {
            let next = self.window_numbers.len() as u32 + 1;
            let number = *self.window_numbers.entry(shown.window.key.clone()).or_insert(next);
            let over: Vec<Rect> = covers[..at].iter().filter(|r| !r.is_empty()).copied().collect();
            self.popups.extend(shown.popups.iter().map(|r| (number, *r)));
            let frame = shown.window.frame;
            let seen: f64 = uncovered(frame, &over).iter().map(Rect::area).sum();
            let covered = if frame.is_empty() { 0.0 } else { 1.0 - seen / frame.area() };
            let mut before: Vec<Option<&Thing>> = old.iter().filter(|t| t.window == number).map(Some).collect();
            let mut taken: Vec<Option<u32>> = vec![None; shown.items.len()];
            let mut visible: Vec<Option<((f64, f64), bool)>> = Vec::with_capacity(shown.items.len());
            for item in &shown.items {
                visible.push(if shown.window.minimized || shown.own { None } else { spot(item, &shown.window, &over, &shown.popups) });
            }
            // First by what the system calls it, then by what it is and where.
            let by_key: HashMap<&str, usize> = before.iter().enumerate().filter_map(|(n, t)| t.map(|t| (t.item.key.as_str(), n))).filter(|(k, _)| !k.is_empty()).collect();
            for (n, item) in shown.items.iter().enumerate() {
                if let Some(at) = by_key.get(item.key.as_str()) {
                    if let Some(thing) = before[*at].filter(|t| same_kind(t.item.role, item.role)) {
                        taken[n] = Some(thing.number);
                        before[*at] = None;
                    }
                }
            }
            let mut by_look: HashMap<(Role, String), Vec<usize>> = HashMap::new();
            for (n, thing) in before.iter().enumerate() {
                if let Some(thing) = thing {
                    by_look.entry((thing.item.role, plain(&thing.item.name))).or_default().push(n);
                }
            }
            for (n, item) in shown.items.iter().enumerate() {
                if taken[n].is_some() || visible[n].is_none() {
                    continue;
                }
                let name = plain(&item.name);
                let far = |other: &Thing| (other.item.at.x - item.at.x).abs() + (other.item.at.y - item.at.y).abs();
                let same = by_look.get(&(item.role, name.clone())).into_iter().flatten().filter_map(|b| before[*b].map(|t| (*b, far(t)))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(b, _)| b);
                // Read text that differs by a letter or two at the same place is the same text.
                let same = same.or_else(|| {
                    (item.role == Role::Seen)
                        .then(|| before.iter().position(|t| t.is_some_and(|t| t.item.role == Role::Seen && far(t) < 12.0 && (alike(&plain(&t.item.name), &name) > 0.6 || t.item.at.share_in(&item.at) > 0.7))))
                        .flatten()
                });
                if let Some(thing) = same.and_then(|b| before[b].take()) {
                    taken[n] = Some(thing.number);
                }
            }
            let mut used: HashSet<u32> = taken.iter().flatten().copied().collect();
            if self.given.len() > 30_000 {
                self.given.clear();
            }
            for ((item, known), spot) in shown.items.into_iter().zip(taken).zip(visible) {
                let Some((spot, under)) = spot else { continue };
                let name = (number, if item.key.is_empty() { format!("{:?} {}", item.role, plain(&item.name)) } else { format!("{:?} {}", item.role, item.key) });
                let number_of = known.or_else(|| self.given.get(&name).copied().filter(|n| !used.contains(n))).unwrap_or_else(|| {
                    self.next += 1;
                    self.next
                });
                used.insert(number_of);
                self.given.insert(name, number_of);
                self.things.push(Thing { number: number_of, window: number, item, spot, under });
            }
            self.windows.push(Placed { number, window: shown.window, silent: shown.silent, beyond: shown.beyond, own: shown.own, covered });
        }
        self.screens = screens;
        if self.focus.is_some_and(|f| !self.windows.iter().any(|w| w.number == f)) {
            self.focus = None;
        }
    }

    /// The number of the screen a window is on, where that can be told and there are several.
    fn screen_with(&self, w: &Placed) -> Option<usize> {
        let told = self.screens.len() > 1 && !w.window.minimized && !w.window.lost;
        screen_of(&self.screens, &w.window.frame).filter(|_| told).map(|s| s.number)
    }

    pub fn window(&self, number: u32) -> Option<&Placed> {
        self.windows.iter().find(|w| w.number == number)
    }

    /// The window the user would type into.
    pub fn front(&self) -> Option<&Placed> {
        self.windows.iter().find(|w| w.window.front && !w.own).or_else(|| self.windows.iter().find(|w| !w.own && !w.window.minimized && matches!(w.window.kind, Kind::Normal | Kind::Dialog)))
    }

    /// A window by its number ("w2", "2"), its title or its program.
    pub fn find_window(&self, which: &str) -> Result<&Placed, String> {
        let asked = which.trim().trim_start_matches('[').trim_end_matches(']');
        let digits = asked.strip_prefix(['w', 'W']).unwrap_or(asked);
        if let Ok(number) = digits.trim().parse::<u32>() {
            return self.window(number).ok_or_else(|| format!("There is no window w{number}. {}", self.window_names()));
        }
        let name = plain(asked);
        if name.is_empty() {
            return Err(String::from("Name a window by its number (w1) or its title."));
        }
        if name == "desktop" {
            if let Some(desktop) = self.desktops().next() {
                return Ok(desktop);
            }
        }
        let all = || self.windows.iter().filter(|w| !w.own && w.window.kind != Kind::Back);
        // A whole line of the list: w6 Firefox “News” (in front, screen 1).
        let first = asked.split(|c: char| !c.is_ascii_alphanumeric()).next().and_then(|w| w.strip_prefix(['w', 'W'])).and_then(|n| n.parse::<u32>().ok());
        all()
            .find(|w| plain(&w.window.title) == name || plain(&w.window.app) == name)
            .or_else(|| all().find(|w| Some(w.number) == first))
            .or_else(|| all().find(|w| plain(&w.window.title).contains(&name) || plain(&w.window.app).contains(&name) || plain(&w.window.app_id).contains(&name)))
            .or_else(|| all().find(|w| plain(&w.window.title).len() > 3 && name.contains(&plain(&w.window.title))))
            .or_else(|| all().find(|w| name.contains(&plain(&w.window.app)) && !plain(&w.window.app).is_empty()))
            .ok_or_else(|| format!("No window is called “{}”. {}", one_line(asked, 60), self.window_names()))
    }

    /// Whether an icon on the desktop is in sight.
    pub fn shows_icons(&self) -> bool {
        self.desktops().next().is_some()
    }

    /// The desktops behind the windows of which an icon is in sight.
    fn desktops(&self) -> impl Iterator<Item = &Placed> {
        self.windows.iter().filter(|w| w.window.kind == Kind::Back && !w.own && self.things.iter().any(|t| t.window == w.number && !t.under))
    }

    fn window_names(&self) -> String {
        let names: Vec<String> = self.windows.iter().filter(|w| !w.own && !matches!(w.window.kind, Kind::Back)).map(|w| format!("w{} {}", w.number, called(&w.window))).collect();
        if names.is_empty() {
            String::from("No window is open.")
        } else {
            format!("Open are: {}.", names.join("; "))
        }
    }

    pub fn thing(&self, number: u32) -> Result<&Thing, String> {
        if let Some(under) = self.things.iter().find(|t| t.number == number && t.under) {
            let (x, y) = under.item.at.middle();
            let over = self.window_at(x, y).filter(|w| w.number != under.window).map_or_else(|| String::from("an open menu lies over it: choose from it, or close it with escape"), |w| format!("w{} {} lies over it: finish there, or bring w{} to the front", w.number, called(&w.window), under.window));
            return Err(format!("[{number}] {} cannot be reached now, {over}.", one_line(&under.item.name, 60)));
        }
        self.things.iter().find(|t| t.number == number).ok_or_else(|| {
            if number == 0 || number > self.next {
                format!("There is no [{number}]. Numbers come from the list; use pc_list to see it.")
            } else {
                match self.said.get(&number) {
                    Some(said) => format!("[{number}] ({}) is gone or out of sight. Scroll to it, or use pc_list to see what is there now.", one_line(&said.words, 80)),
                    None => format!("[{number}] is gone or out of sight. Use pc_list to see what is there now."),
                }
            }
        })
    }

    /// The thing at a place, the smallest one that works first.
    pub fn at(&self, x: f64, y: f64) -> Option<&Thing> {
        let window = self.windows.iter().find(|w| !w.window.minimized && w.window.frame.has(x, y))?;
        self.things.iter().filter(|t| !t.under && t.window == window.number && t.item.at.has(x, y)).min_by(|a, b| {
            (!a.item.role.works(), a.item.at.area()).partial_cmp(&(!b.item.role.works(), b.item.at.area())).unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Whether these words are in sight in a window.
    pub fn has(&self, window: u32, words: &str) -> bool {
        self.window(window).is_some_and(|w| holds(&w.window.title, words))
            || self.things.iter().any(|t| t.window == window && !t.under && [&t.item.name, t.item.value.as_deref().unwrap_or(""), &t.item.hint].into_iter().any(|part| holds(part, words)))
            || self.things.iter().any(|t| t.window == window && !t.under && t.item.role == Role::Seen && misread(&t.item.name, words))
    }

    pub fn window_at(&self, x: f64, y: f64) -> Option<&Placed> {
        self.windows.iter().find(|w| !w.window.minimized && w.window.frame.has(x, y))
    }

    /// The thing that has the keyboard, in the front window.
    pub fn keyboard(&self) -> Option<&Thing> {
        let front = self.front()?.number;
        self.things.iter().find(|t| t.window == front && t.item.states.focused).or_else(|| {
            let pid = self.window(front)?.window.pid;
            self.things.iter().find(|t| t.item.states.focused && self.window(t.window).is_some_and(|w| w.window.pid == pid))
        })
    }

    // ---- words ------------------------------------------------------------------------------

    /// All windows, front first, in one line each.
    pub fn windows_text(&self) -> String {
        let mut out = String::new();
        if self.screens.len() > 1 {
            let screens: Vec<String> = self
                .screens
                .iter()
                .map(|s| format!("{} ({}×{}{})", s.number, s.area.w.round(), s.area.h.round(), if s.main { ", main" } else { "" }))
                .collect();
            let _ = writeln!(out, "Screens from left to right: {}", screens.join(", "));
        }
        let told: Vec<&Placed> = self.windows.iter().filter(|w| w.window.kind != Kind::Back).collect();
        if told.is_empty() {
            out.push_str("No window is open.\n");
        }
        for window in told.into_iter().chain(self.desktops()) {
            let _ = writeln!(out, "{}", self.window_line(window));
        }
        out
    }

    fn window_line(&self, w: &Placed) -> String {
        let mut marks: Vec<String> = Vec::new();
        match w.window.kind {
            Kind::Dialog => marks.push("dialog".into()),
            Kind::Panel => marks.push("panel".into()),
            Kind::Popup => marks.push("popup".into()),
            Kind::Notice => marks.push("notice".into()),
            _ => {}
        }
        if w.own {
            marks.push("this program itself: leave it alone".into());
        } else if w.window.minimized {
            marks.push("minimized".into());
        } else {
            if w.window.front {
                marks.push("in front".into());
            }
            if self.focus == Some(w.number) {
                marks.push("your focus".into());
            }
            if self.screens.len() > 1 {
                if let Some(screen) = screen_of(&self.screens, &w.window.frame) {
                    marks.push(format!("screen {}", screen.number));
                }
            }
            if w.covered > 0.97 {
                marks.push("covered".into());
            } else if w.covered > 0.25 {
                marks.push("partly covered".into());
            }
            match w.silent {
                Some(Silent::NoAnswer) => marks.push("does not answer".into()),
                Some(_) => marks.push("tells no list: its text is read from the picture".into()),
                None => {}
            }
        }
        let marks = if marks.is_empty() { String::new() } else { format!(" ({})", marks.join(", ")) };
        format!("w{} {}{}", w.number, called(&w.window), marks)
    }

    /// Everything in one window, as far as it can be seen.
    pub fn window_text(&mut self, number: u32, find: Option<&str>, part: usize) -> String {
        let Some(window) = self.window(number).cloned() else { return format!("There is no window w{number}.") };
        if window.own {
            return String::from("This is Autumn Natter itself. It is not to be used through the computer tools.");
        }
        let mut out = format!("{}:\n", self.window_line(&window));
        if window.window.minimized {
            out.push_str("It is minimized; open it to see what is in it.\n");
            return out;
        }
        let asked = find.filter(|f| !plain(f).is_empty());
        let things: Vec<Thing> = self
            .things
            .iter()
            .filter(|t| t.window == number && !t.under)
            .filter(|t| {
                asked.is_none_or(|asked| {
                    // Each part by itself: "Back" and "Navigation" have no "kn" in them.
                    let all: Vec<&str> = [t.item.role.word(), &t.item.name, t.item.value.as_deref().unwrap_or(""), &t.item.hint].into_iter().chain(t.item.group.iter().map(String::as_str)).collect();
                    let has = |words: &str| all.iter().any(|part| holds(part, words));
                    has(asked) || asked.split_whitespace().filter(|w| !plain(w).is_empty()).all(has)
                })
            })
            .cloned()
            .collect();
        if things.is_empty() {
            match (&asked, window.covered > 0.97) {
                (Some(_), _) => {
                    let _ = writeln!(out, "Nothing in it matches “{}”.", one_line(find.unwrap_or(""), 60));
                }
                (None, true) => out.push_str("Other windows cover it; bring it to the front to see what is in it.\n"),
                (None, false) => out.push_str("Nothing in it could be read. Look at it with pc_look.\n"),
            }
        }
        let refs: Vec<&Thing> = things.iter().collect();
        let (text, parts) = pages(&refs, MOST_LETTERS, part.max(1));
        if parts <= 1 && part > 1 {
            return format!("The list of w{number} has only one part, and you have it.\n");
        }
        out.push_str(&text);
        if parts > 1 {
            let _ = writeln!(out, "(part {} of {parts}; ask for part {} or search with find)", part.max(1).min(parts), if part.max(1) >= parts { 1 } else { part.max(1) + 1 });
        }
        if window.beyond > 0 && asked.is_none() {
            let _ = writeln!(out, "(more is out of sight: scroll)");
        }
        // From now on the model knows this window. After a search it knows only what was found.
        if asked.is_none() {
            self.known.insert(number);
        }
        for thing in things {
            self.said.insert(thing.number, said(&thing, 0));
        }
        if asked.is_none() {
            for t in self.things.iter().filter(|t| t.window == number && !t.under) {
                self.said.entry(t.number).or_insert_with(|| said(t, 0));
            }
        }
        self.say_windows();
        out
    }

    /// The first look: all windows, and what is in the front one or in the one in focus.
    pub fn overview(&mut self) -> String {
        let mut out = self.windows_text();
        let which = self.focus.or_else(|| self.front().map(|w| w.number));
        if let Some(number) = which {
            out.push('\n');
            out.push_str(&self.window_text(number, None, 1));
        }
        let desktops: Vec<u32> = if self.focus.is_none() { self.desktops().map(|w| w.number).filter(|n| Some(*n) != which).collect() } else { Vec::new() };
        for number in desktops {
            out.push('\n');
            out.push_str(&self.window_text(number, None, 1));
        }
        self.say_windows();
        out
    }

    /// How many windows of programs are open.
    pub fn count(&self) -> usize {
        self.windows.iter().filter(|w| w.window.kind == Kind::Normal && !w.own).count()
    }

    fn say_windows(&mut self) {
        self.said_windows = self.windows.iter().filter(|w| w.window.kind != Kind::Back).map(|w| (w.number, called(&w.window))).collect();
        self.said_away = self.windows.iter().filter(|w| w.window.minimized).map(|w| w.number).collect();
        self.said_on = self.windows.iter().filter_map(|w| Some((w.number, self.screen_with(w)?))).collect();
        self.front = self.front().map(|w| w.number);
    }

    /// What changed since the model was told last. Empty: nothing.
    pub fn changes(&mut self) -> String {
        let focus = self.focus;
        let focus_pid = focus.and_then(|f| self.window(f)).map(|w| w.window.pid);
        let here = |w: &Placed| focus.is_none_or(|f| w.number == f || (Some(w.window.pid) == focus_pid && w.window.pid != 0));
        let mut out = String::new();
        let mut open: Vec<u32> = Vec::new();
        let windows = self.windows.clone();
        let front = self.front().map(|w| w.number);
        for w in windows.iter().filter(|w| !matches!(w.window.kind, Kind::Back | Kind::Panel) && !w.own) {
            match self.said_windows.get(&w.number) {
                None if here(w) => {
                    // A new window is what the last step brought: told whole.
                    open.push(w.number);
                }
                Some(before) if here(w) && *before != called(&w.window) => {
                    let _ = writeln!(out, "~ {}", self.window_line(w));
                }
                Some(_) if here(w) && w.window.minimized && !self.said_away.contains(&w.number) => {
                    let _ = writeln!(out, "~ w{} {} is minimized now", w.number, called(&w.window));
                }
                Some(_) if here(w) && self.said_on.get(&w.number).zip(self.screen_with(w)).is_some_and(|(before, now)| *before != now) => {
                    let _ = writeln!(out, "~ w{} {} is on screen {} now", w.number, called(&w.window), self.screen_with(w).unwrap_or_default());
                }
                _ => {}
            }
        }
        for (number, name) in &self.said_windows {
            if !windows.iter().any(|w| w.number == *number) && focus.is_none_or(|f| f == *number || self.known.contains(number)) {
                let _ = writeln!(out, "- window w{number} {name} closed");
            }
        }
        if let Some(w) = windows.iter().find(|w| Some(w.number) == front).filter(|w| !open.contains(&w.number)) {
            if front != self.front {
                let _ = writeln!(out, "~ w{} {} is in front now", w.number, called(&w.window));
            }
            if !self.known.contains(&w.number) && here(w) && !w.own {
                open.push(w.number);
            }
        }
        // Things in windows the model knows.
        // That everything in one is out of sight goes without saying when it was minimized.
        for w in windows.iter().filter(|w| here(w) && self.known.contains(&w.number) && !open.contains(&w.number) && !w.window.minimized) {
            let text = self.changes_in(w);
            if text.is_empty() {
                continue;
            }
            let things: Vec<&Thing> = self.things.iter().filter(|t| t.window == w.number && !t.under).collect();
            let (whole, parts) = pages(&things, MOST_LETTERS, 1);
            // When nearly everything is new, the list itself is shorter than the changes.
            if parts == 1 && text.len() > whole.len() + 60 {
                let _ = writeln!(out, "Much changed in w{}; it shows now:\n{}", w.number, whole.trim_end());
            } else {
                let several = windows.iter().filter(|w| self.known.contains(&w.number)).count() > 1;
                if several {
                    let _ = writeln!(out, "in w{} {}:", w.number, called(&w.window));
                }
                out.push_str(&cut_lines(&text, MOST_LETTERS));
            }
        }
        for number in open {
            out.push_str("+ ");
            out.push_str(&self.window_text(number, None, 1));
        }
        self.remember();
        self.say_windows();
        out
    }

    fn changes_in(&self, w: &Placed) -> String {
        let mut new: Vec<&Thing> = Vec::new();
        let mut changed: Vec<(&Thing, Option<String>)> = Vec::new();
        for thing in self.things.iter().filter(|t| t.window == w.number) {
            match self.said.get(&thing.number) {
                _ if thing.under => {}
                None => new.push(thing),
                Some(before) => {
                    let now = said(thing, 0);
                    if self.half_hidden(thing, before) {
                        continue;
                    }
                    if before.changed(&now) && before.restless < 4 {
                        let part = (now.value != before.value).then(|| changed_part(&before.value, &now.value));
                        changed.push((thing, part));
                    }
                }
            }
        }
        let there: HashSet<u32> = self.things.iter().map(|t| t.number).collect();
        // A window in front cuts through texts in the picture of this one: that is no news of it.
        new.retain(|t| t.item.role != Role::Seen || !self.is_cut(w.number, &t.item.at));
        // What only lies under something for now is not gone.
        let drawn = Role::Seen.word();
        let covered = |s: &Said| self.is_under(w.number, &s.at) || (s.words.starts_with(drawn) && self.is_cut(w.number, &s.at));
        let mut gone: Vec<u32> = self.said.iter().filter(|(n, s)| s.window == w.number && !there.contains(n) && !covered(s)).map(|(n, _)| *n).collect();
        gone.sort_unstable();
        let mut out = String::new();
        // What the model has read a few steps ago and is as it was needs no second telling.
        let same = |t: &&Thing| {
            self.left.get(&t.number).is_some_and(|(before, step)| {
                let now = said(t, 0);
                self.step - step <= REMEMBERED && !before.changed(&now)
            })
        };
        let back: Vec<u32> = new.iter().filter(|t| same(t)).map(|t| t.number).collect();
        if back.len() > 6 {
            new.retain(|t| !back.contains(&t.number));
            let mut back = back;
            back.sort_unstable();
            let _ = writeln!(out, "+ in sight again, as before: {}", ranges(&back));
        }
        if !new.is_empty() {
            for line in lines_of(&new).lines() {
                let _ = writeln!(out, "+ {line}");
            }
        }
        for (thing, part) in changed {
            let _ = writeln!(out, "~ {} {}", thing.item.role.word(), words(thing, part.as_deref()));
        }
        if !gone.is_empty() {
            let _ = writeln!(out, "- gone: {}", ranges(&gone));
        }
        out
    }

    /// A text in the picture of which a menu covers a part has not become shorter.
    fn half_hidden(&self, thing: &Thing, before: &Said) -> bool {
        let over = |r: &Rect| before.at.share_in(r) > 0.03;
        thing.item.role == Role::Seen
            && thing.item.at.w < before.at.w - 4.0
            && (self.popups.iter().any(|(_, r)| over(r)) || self.windows.iter().take_while(|w| w.number != thing.window).any(|w| !w.window.minimized && over(&w.window.frame)))
    }

    /// Whether a window in front lies over a part of this place or ends right beside it.
    fn is_cut(&self, window: u32, at: &Rect) -> bool {
        self.windows.iter().take_while(|w| w.number != window).any(|w| !w.window.minimized && w.window.frame.grow(at.h.max(8.0)).cut(at).is_some())
    }

    /// Whether a place of a window is covered by its own open menu or by a window in front of it.
    fn is_under(&self, window: u32, at: &Rect) -> bool {
        let over = |r: &Rect| !at.is_empty() && at.share_in(r) > 0.6;
        self.popups.iter().any(|(_, r)| over(r)) || self.windows.iter().take_while(|w| w.number != window).any(|w| !w.window.minimized && over(&w.window.frame))
    }

    /// Everything that is there now counts as told, in the windows the model knows.
    fn remember(&mut self) {
        let there: HashSet<u32> = self.things.iter().map(|t| t.number).collect();
        let focus = self.focus;
        let pid = focus.and_then(|f| self.window(f)).map(|w| w.window.pid);
        let reported: HashSet<u32> = self
            .windows
            .iter()
            .filter(|w| self.known.contains(&w.number) && focus.is_none_or(|f| w.number == f || (Some(w.window.pid) == pid && w.window.pid != 0)))
            .map(|w| w.number)
            .collect();
        let open: HashSet<u32> = self.windows.iter().map(|w| w.number).collect();
        let covered: HashSet<u32> = self.said.iter().filter(|(_, s)| self.is_under(s.window, &s.at)).map(|(n, _)| *n).collect();
        self.step += 1;
        let step = self.step;
        let stays = |n: &u32, s: &Said| there.contains(n) || (open.contains(&s.window) && (!reported.contains(&s.window) || covered.contains(n)));
        let left: Vec<(u32, Said)> = self.said.iter().filter(|(n, s)| !stays(n, s) && open.contains(&s.window)).map(|(n, s)| (*n, s.clone())).collect();
        self.said.retain(|n, s| stays(n, s));
        self.left.extend(left.into_iter().map(|(n, s)| (n, (s, step))));
        self.left.retain(|n, (s, at)| step - *at <= REMEMBERED && open.contains(&s.window) && !there.contains(n));
        for thing in self.things.iter().filter(|t| reported.contains(&t.window) && !t.under) {
            if self.said.get(&thing.number).is_some_and(|before| self.half_hidden(thing, before)) {
                continue;
            }
            let now = said(thing, 0);
            let restless = match self.said.get(&thing.number) {
                Some(before) if before.changed(&now) => {
                    if thing.item.role.takes_text() {
                        0
                    } else {
                        before.restless.saturating_add(1)
                    }
                }
                Some(before) if before.restless >= 4 => before.restless,
                _ => 0,
            };
            self.said.insert(thing.number, Said { restless, ..now });
        }
        self.known.retain(|w| open.contains(w));
    }

    /// Everything about one thing.
    pub fn details(&self, number: u32) -> Result<String, String> {
        let thing = self.thing(number)?;
        let item = &thing.item;
        let mut out = format!("{} [{number}] {}\n", item.role.word(), item.name);
        if !item.group.is_empty() {
            let _ = writeln!(out, "in: {}", item.group.join(" › "));
        }
        if let Some(window) = self.window(thing.window) {
            let _ = writeln!(out, "window: w{} {}", window.number, called(&window.window));
        }
        let marks = marks(item);
        if !marks.is_empty() {
            let _ = writeln!(out, "state: {}", marks.join(", "));
        }
        if !item.hint.is_empty() {
            let _ = writeln!(out, "explanation: {}", item.hint);
        }
        if !item.keys.is_empty() {
            let _ = writeln!(out, "keys: {}", item.keys);
        }
        if let Some(value) = &item.value {
            if item.role == Role::Password {
                out.push_str("its content is not told\n");
            } else {
                let _ = writeln!(out, "content:\n{value}");
            }
        }
        Ok(out)
    }
}

/// A thing keeps its number when it only changes how it works: a button that becomes a toggle.
fn same_kind(a: Role, b: Role) -> bool {
    a == b || (a.works() && b.works())
}

/// Where a thing can be pressed, and whether something lies over it. None: it is out of sight.
fn spot(item: &Item, window: &Window, over: &[Rect], popups: &[Rect]) -> Option<((f64, f64), bool)> {
    // What is folded out may stick out of the window; it lies over other windows too.
    let (inside, over) = if item.layer > 0 {
        (item.at.cut(popups.get(item.layer - 1).unwrap_or(&item.at))?, popups[item.layer.min(popups.len())..].to_vec())
    } else {
        (item.at.cut(&window.frame)?, over.iter().chain(popups).copied().collect())
    };
    // A thing of which only a sliver looks in at the edge is out of sight.
    if inside.area() < item.at.area() * 0.2 && inside.area() < 900.0 {
        return None;
    }
    let middle = inside.middle();
    let free = uncovered(inside, &over);
    let seen: f64 = free.iter().map(Rect::area).sum();
    if seen <= 0.0 || (seen < inside.area() * 0.15 && seen < 1200.0) {
        return Some((middle, true));
    }
    if free.iter().any(|r| r.grow(-2.0).has(middle.0, middle.1)) || (over.is_empty() && !free.is_empty()) {
        return Some((middle, false));
    }
    free.iter().max_by(|a, b| a.area().total_cmp(&b.area())).map(|r| (r.middle(), false))
}

/// A window's name for people: program and title, each once.
pub fn called(w: &Window) -> String {
    if w.kind == Kind::Back {
        return String::from("desktop with its icons");
    }
    let app = one_line(if w.app.is_empty() { &w.app_id } else { &w.app }, 40);
    let title = one_line(&w.title, 90);
    let (a, t) = (plain(&app), plain(&title));
    if t.is_empty() || a == t {
        return if app.is_empty() { String::from("(no name)") } else { app };
    }
    if a.is_empty() {
        return format!("“{title}”");
    }
    // "hosts — KWrite" by KWrite: the program is said already.
    let short = [" — ", " – ", " - ", " | "].iter().find_map(|cut| title.rsplit_once(cut).filter(|(front, end)| plain(end) == a && !front.trim().is_empty()).map(|(front, _)| front.trim().to_string()));
    format!("{app} “{}”", short.unwrap_or(title))
}

/// States in words, only those that say something.
fn marks(item: &Item) -> Vec<&'static str> {
    let s = &item.states;
    let mut out = Vec::new();
    match s.tick {
        Some(Tick::On) => out.push("on"),
        Some(Tick::Off) => out.push("off"),
        Some(Tick::Partly) => out.push("partly on"),
        None => {}
    }
    if s.disabled {
        out.push("disabled");
    }
    if s.selected {
        out.push("selected");
    }
    match s.open {
        Some(true) => out.push("open"),
        Some(false) if matches!(item.role, Role::TreeItem | Role::Item | Role::Row) => out.push("folded"),
        _ => {}
    }
    if s.focused {
        out.push("has the keyboard");
    }
    if s.read_only && item.role.takes_text() {
        out.push("read only");
    }
    if s.busy {
        out.push("busy");
    }
    if s.required {
        out.push("required");
    }
    if s.wrong {
        out.push("not valid");
    }
    out
}

fn shortened(value: &str) -> String {
    let value = value.trim_end();
    let count = value.chars().count();
    let flat = one_line(&value.replace('\n', " ⏎ "), LONGEST_VALUE);
    if count > LONGEST_VALUE {
        format!("“{flat}” ({count} letters, pc_read tells all)")
    } else {
        format!("“{flat}”")
    }
}

/// The part of a long text that changed, with a little around it.
fn changed_part(before: &str, now: &str) -> String {
    let (a, b): (Vec<char>, Vec<char>) = (before.chars().collect(), now.chars().collect());
    if b.len() <= LONGEST_VALUE {
        return shortened(now);
    }
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (from, to) = (start.saturating_sub(40), (b.len() - end + 40).min(b.len()));
    let part: String = b[from..to].iter().collect();
    format!("“{}{}{}” ({} letters)", if from > 0 { "…" } else { "" }, one_line(&part.replace('\n', " ⏎ "), LONGEST_VALUE), if to < b.len() { "…" } else { "" }, b.len())
}

/// Number, name, value and states of a thing: `[12] Save (disabled)`.
fn words(thing: &Thing, value: Option<&str>) -> String {
    let item = &thing.item;
    let long = if matches!(item.role, Role::Text | Role::Seen | Role::Row) { 300 } else { 120 };
    let mut out = format!("[{}]", thing.number);
    let name = one_line(&item.name, long);
    if !name.is_empty() {
        out.push(' ');
        out.push_str(&name);
    } else if !item.hint.is_empty() {
        let _ = write!(out, " {}", one_line(&item.hint, 60));
    } else if !item.role.takes_text() && item.value.is_none() {
        out.push_str(" no name");
    }
    if item.role.drawn() {
        let _ = write!(out, " {}×{}", item.at.w.round(), item.at.h.round());
    }
    if !name.is_empty() && item.role.takes_text() && !item.hint.is_empty() && plain(&item.hint) != plain(&item.name) {
        let _ = write!(out, " <{}>", one_line(&item.hint, 60));
    }
    match (&item.value, item.role) {
        (_, Role::Password) => {}
        (Some(v), _) => {
            let _ = write!(out, " = {}", value.map(str::to_string).unwrap_or_else(|| shortened(v)));
        }
        (None, role) if role.takes_text() => out.push_str(" = empty"),
        _ => {}
    }
    let mut marks: Vec<String> = marks(item).into_iter().map(str::to_string).collect();
    // Alt and a letter only opens a menu: not worth the words.
    if !item.keys.is_empty() && !(item.keys.len() <= 5 && item.keys.starts_with("Alt+")) && item.keys.len() < 24 {
        marks.push(item.keys.clone());
    }
    if !marks.is_empty() {
        let _ = write!(out, " ({})", marks.join(", "));
    }
    out
}

fn said(thing: &Thing, restless: u8) -> Said {
    let (name, written) = thing.item.name.split_at(thing.item.name.len() - thing.item.written);
    let own = Thing { item: Item { name: name.into(), ..thing.item.clone() }, ..thing.clone() };
    let value = if thing.item.role == Role::Password { String::new() } else { thing.item.value.clone().unwrap_or_default() };
    Said { window: thing.window, words: format!("{} {}", thing.item.role.word(), words(&own, Some(""))), written: written.into(), value, at: thing.item.at, restless }
}

/// Things under their headings; things of one kind that follow each other share a line.
fn lines_of(things: &[&Thing]) -> String {
    let mut out = String::new();
    let mut group: Option<&[String]> = None;
    let mut role: Option<Role> = None;
    let mut width = 0;
    for thing in things {
        let item = &thing.item;
        if group != Some(item.group.as_slice()) {
            if !out.is_empty() {
                out.push('\n');
            }
            // The heading of the first group is only needed when it has a name.
            if !item.group.is_empty() || item.rows > 0 || group.is_some_and(|g| !g.is_empty()) {
                let _ = write!(out, "#{}{}", if item.group.is_empty() { "" } else { " " }, item.group.join(" › "));
                let _ = if item.rows > 0 { writeln!(out, " ({} rows)", item.rows) } else { writeln!(out) };
            }
            (group, role) = (Some(item.group.as_slice()), None);
        }
        let words = words(thing, None);
        // A row with several cells has a line of its own; on macOS every entry of a list is a row.
        let short = match item.role {
            Role::Heading => false,
            Role::Row => words.chars().count() < 36 && !words.contains(" | "),
            _ => words.chars().count() < 90,
        };
        if role == Some(item.role) && short && width < 220 {
            out.push_str("; ");
            out.push_str(&words);
            width += words.len();
        } else {
            if role.is_some() {
                out.push('\n');
            }
            let _ = write!(out, "{} {words}", item.role.word());
            width = words.len();
            role = short.then_some(item.role).or(Some(Role::Plain));
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// The list cut into parts of a bearable length: the asked part and how many there are.
fn pages(things: &[&Thing], most: usize, part: usize) -> (String, usize) {
    let mut parts: Vec<String> = Vec::new();
    let mut from = 0;
    while from < things.len() {
        // Grow a part until it is long enough; sizes are guessed by the words alone.
        let mut length = 0;
        let mut to = from;
        while to < things.len() && (length < most || to == from) {
            length += words(things[to], None).len() + 4;
            to += 1;
        }
        parts.push(lines_of(&things[from..to]));
        from = to;
    }
    let count = parts.len();
    (parts.into_iter().nth(part.min(count.max(1)) - 1).unwrap_or_default(), count)
}

fn cut_lines(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_string();
    }
    let mut out = String::new();
    let mut left = 0;
    for line in text.lines() {
        if out.len() + line.len() < most {
            out.push_str(line);
            out.push('\n');
        } else {
            left += 1;
        }
    }
    let _ = writeln!(out, "(and {left} lines more; pc_list shows everything)");
    out
}

/// 3, 4, 5, 9 as "3–5, 9".
fn ranges(numbers: &[u32]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < numbers.len() {
        let mut to = at;
        while to + 1 < numbers.len() && numbers[to + 1] == numbers[to] + 1 {
            to += 1;
        }
        out.push(if to > at + 1 { format!("{}–{}", numbers[at], numbers[to]) } else { numbers[at..=to].iter().map(u32::to_string).collect::<Vec<_>>().join(", ") });
        at = to + 1;
    }
    out.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::element::States;

    fn item(key: &str, role: Role, name: &str, at: [f64; 4]) -> Item {
        Item { key: key.into(), role, name: name.into(), at: Rect::new(at[0], at[1], at[2], at[3]), ..Item::default() }
    }
    fn window(key: &str, app: &str, title: &str, at: [f64; 4], front: bool) -> Window {
        let frame = Rect::new(at[0], at[1], at[2], at[3]);
        Window { key: key.into(), app: app.into(), title: title.into(), pid: key.len() as u32 + app.len() as u32, frame, inside: frame, front, ..Window::default() }
    }
    fn shown(window: Window, items: Vec<Item>) -> Shown {
        Shown { window, items, ..Shown::default() }
    }
    fn screen() -> Vec<Screen> {
        vec![Screen { number: 1, name: "a".into(), area: Rect::new(0.0, 0.0, 1920.0, 1080.0), scale: 1.0, main: true }]
    }
    fn editor(text: &str) -> Shown {
        let mut menu = item("m1", Role::MenuItem, "File", [0.0, 0.0, 40.0, 30.0]);
        menu.group = vec!["menu bar".into()];
        menu.keys = "Alt+F".into();
        let mut edit = item("m2", Role::MenuItem, "Edit", [40.0, 0.0, 40.0, 30.0]);
        edit.group = vec!["menu bar".into()];
        let mut undo = item("b1", Role::Button, "Undo", [0.0, 30.0, 40.0, 30.0]);
        undo.states.disabled = text.is_empty();
        let mut page = item("t1", Role::TextBox, "notes", [0.0, 60.0, 800.0, 500.0]);
        page.value = (!text.is_empty()).then(|| text.to_string());
        page.states = States { focused: true, ..States::default() };
        shown(window("w-a", "KWrite", "notes — KWrite", [0.0, 0.0, 800.0, 600.0], true), vec![menu, edit, undo, page])
    }

    #[test]
    fn letters_read_on_a_button_are_told_once_and_are_no_change() {
        let mut scene = Scene::default();
        let nine = |written: &str| {
            let mut one = item("b9", Role::Button, &format!("Nine{written}"), [0.0, 0.0, 40.0, 30.0]);
            one.written = written.len();
            shown(window("w-c", "KCalc", "KCalc", [0.0, 0.0, 400.0, 300.0], true), vec![one])
        };
        scene.update(screen(), vec![nine("")]);
        assert!(scene.overview().contains("button [1] Nine\n"));
        for (written, told) in [(" (9)", ""), ("", ""), (" (9)", ""), (" (3)", "~ button [1] Nine (3)\n")] {
            scene.update(screen(), vec![nine(written)]);
            assert_eq!(scene.changes(), told, "{written}");
        }
    }

    #[test]
    fn the_first_list_is_short_and_says_everything() {
        let mut scene = Scene::default();
        scene.update(screen(), vec![editor("")]);
        assert_eq!(
            scene.overview(),
            "w1 KWrite “notes” (in front)\n\nw1 KWrite “notes” (in front):\n# menu bar\nmenu item [1] File; [2] Edit\n#\nbutton [3] Undo (disabled)\ntext box [4] notes = empty (has the keyboard)\n"
        );
    }

    #[test]
    fn after_a_step_only_changes_are_told() {
        let mut scene = Scene::default();
        scene.update(screen(), vec![editor("")]);
        scene.overview();
        scene.update(screen(), vec![editor("")]);
        assert_eq!(scene.changes(), "");
        scene.update(screen(), vec![editor("Buy milk")]);
        assert_eq!(scene.changes(), "~ button [3] Undo\n~ text box [4] notes = “Buy milk” (has the keyboard)\n");
        scene.update(screen(), vec![editor("Buy milk")]);
        assert_eq!(scene.changes(), "");
        // A dialog opens in front of it and is told whole.
        let ask = shown(window("w-b", "KWrite", "Save as", [100.0, 100.0, 300.0, 200.0], true), vec![item("s", Role::Button, "Save", [110.0, 250.0, 80.0, 30.0]), item("c", Role::Button, "Cancel", [200.0, 250.0, 80.0, 30.0])]);
        let mut behind = editor("Buy milk");
        behind.window.front = false;
        behind.window.pid = ask.window.pid;
        scene.update(screen(), vec![ask, behind]);
        assert_eq!(scene.changes(), "+ w2 KWrite “Save as” (in front):\nbutton [5] Save; [6] Cancel\n");
        // And closes again.
        scene.update(screen(), vec![editor("Buy milk")]);
        assert_eq!(scene.changes(), "- window w2 KWrite “Save as” closed\n~ w1 KWrite “notes” is in front now\n");
        // Minimized, that is told once, and not every thing in it that is gone; then it comes back.
        let mut away = editor("Buy milk");
        (away.window.minimized, away.window.front, away.items) = (true, false, Vec::new());
        scene.update(screen(), vec![away.clone()]);
        assert_eq!(scene.changes(), "~ w1 KWrite “notes” is minimized now\n");
        scene.update(screen(), vec![away]);
        assert_eq!(scene.changes(), "");
        scene.update(screen(), vec![editor("Buy milk")]);
        let back = scene.changes();
        assert!(back.starts_with("~ w1 KWrite “notes” is in front now\n+ ") && back.contains("text box [4] notes = “Buy milk”"), "{back}");
        // Carried to another screen: that is told as well.
        let two = || {
            let mut two = screen();
            two.push(Screen { number: 2, name: "B".into(), area: Rect::new(two[0].area.right(), 0.0, 1920.0, 1080.0), scale: 1.0, main: false });
            two
        };
        scene.update(two(), vec![editor("Buy milk")]);
        assert_eq!(scene.changes(), "");
        let mut there = editor("Buy milk");
        let far = two()[1].area.x;
        there.window.frame = there.window.frame.shift(far, 0.0);
        for item in &mut there.items {
            item.at = item.at.shift(far, 0.0);
        }
        scene.update(two(), vec![there]);
        assert_eq!(scene.changes(), "~ w1 KWrite “notes” is on screen 2 now\n");
    }

    #[test]
    fn things_made_anew_at_the_same_place_keep_their_number() {
        let mut scene = Scene::default();
        let page = |key: &str| shown(window("w", "Firefox", "News", [0.0, 0.0, 800.0, 600.0], true), vec![item(&format!("{key}1"), Role::Link, "Storm", [0.0, 0.0, 90.0, 20.0]), item(&format!("{key}2"), Role::Link, "Tide", [0.0, 30.0, 90.0, 20.0])]);
        scene.update(screen(), vec![page("a")]);
        scene.overview();
        scene.update(screen(), vec![page("b")]);
        assert_eq!(scene.changes(), "");
        assert_eq!(scene.thing(2).unwrap().item.name, "Tide");
    }

    #[test]
    fn covered_things_are_left_out_and_half_covered_ones_are_pressed_where_they_show() {
        let mut scene = Scene::default();
        let below = shown(window("low", "KCalc", "KCalc", [0.0, 0.0, 600.0, 400.0], false), vec![item("1", Role::Button, "One", [10.0, 10.0, 100.0, 40.0]), item("2", Role::Button, "Two", [250.0, 10.0, 100.0, 40.0]), item("3", Role::Button, "Three", [400.0, 10.0, 100.0, 40.0])]);
        let above = shown(window("top", "Form", "Form", [300.0, 0.0, 600.0, 400.0], true), vec![]);
        scene.update(screen(), vec![above, below]);
        let text = scene.window_text(2, None, 1);
        assert!(text.contains("One") && text.contains("Two") && !text.contains("Three"), "{text}");
        assert_eq!(scene.things.iter().find(|t| t.item.name == "Two").unwrap().spot, (275.0, 30.0));
        assert!(text.starts_with("w2 KCalc (partly covered):"), "{text}");
    }

    #[test]
    fn what_a_menu_covers_cannot_be_pressed() {
        let mut scene = Scene::default();
        let mut green = item("g", Role::Item, "green", [10.0, 90.0, 100.0, 30.0]);
        green.layer = 1;
        let all = Shown {
            window: window("w", "Form", "Form", [0.0, 0.0, 300.0, 200.0], true),
            items: vec![item("b", Role::Button, "OK", [20.0, 95.0, 60.0, 20.0]), item("c", Role::Button, "Cancel", [200.0, 95.0, 60.0, 20.0]), green],
            popups: vec![Rect::new(5.0, 80.0, 120.0, 160.0)],
            ..Shown::default()
        };
        scene.update(screen(), vec![all]);
        assert_eq!(scene.things.iter().filter(|t| !t.under).map(|t| t.item.name.as_str()).collect::<Vec<_>>(), ["Cancel", "green"]);
        assert!(scene.thing(1).unwrap_err().contains("menu lies over it"));
        assert_eq!(scene.at(50.0, 100.0).unwrap().item.name, "green");
    }

    #[test]
    fn what_a_menu_covered_for_a_moment_is_no_news() {
        let mut scene = Scene::default();
        let form = |open: bool| {
            let mut items = vec![item("b", Role::Button, "OK", [20.0, 95.0, 60.0, 20.0])];
            let mut seen = item("", Role::Seen, "Tide 3 m", [20.0, 120.0, 60.0, 20.0]);
            seen.key = String::new();
            if open {
                let mut green = item("g", Role::Item, "green", [10.0, 90.0, 100.0, 30.0]);
                green.layer = 1;
                items.insert(0, green);
            } else {
                items.push(seen);
            }
            Shown { window: window("w", "Form", "Form", [0.0, 0.0, 300.0, 200.0], true), items, popups: if open { vec![Rect::new(5.0, 80.0, 120.0, 160.0)] } else { Vec::new() }, ..Shown::default() }
        };
        scene.update(screen(), vec![form(false)]);
        scene.overview();
        scene.update(screen(), vec![form(true)]);
        assert_eq!(scene.changes(), "+ item [3] green\n");
        scene.update(screen(), vec![form(false)]);
        assert_eq!(scene.changes(), "- gone: 3\n");
        assert_eq!(scene.thing(2).unwrap().item.name, "Tide 3 m");
    }

    #[test]
    fn with_a_focus_only_that_program_is_told() {
        let mut scene = Scene::default();
        let other = |n: &str| shown(window("o", "Chat", "Chat", [900.0, 0.0, 600.0, 400.0], false), vec![item("x", Role::Text, n, [910.0, 10.0, 100.0, 40.0])]);
        scene.update(screen(), vec![editor(""), other("one")]);
        scene.overview();
        scene.window_text(2, None, 1);
        scene.set_focus(Some(1));
        scene.update(screen(), vec![editor("a"), other("two")]);
        let text = scene.changes();
        assert!(text.contains("“a”") && !text.contains("two"), "{text}");
        // Without it, what was missed is told.
        scene.set_focus(None);
        assert!(scene.changes().contains("two"));
    }

    #[test]
    fn what_was_scrolled_away_and_back_is_not_told_twice() {
        let rows = |from: u32, word: &str| -> Vec<Item> { (from..from + 10).map(|n| item(&format!("r{n}"), Role::Button, &format!("{word} {n}"), [0.0, f64::from(n - from) * 30.0, 300.0, 28.0])).collect() };
        let page = |items: Vec<Item>| vec![shown(window("w", "Files", "Files", [0.0, 0.0, 800.0, 600.0], true), items)];
        let mut scene = Scene::default();
        scene.update(screen(), page(rows(0, "File")));
        scene.overview();
        scene.update(screen(), page(rows(20, "File")));
        assert!(scene.changes().contains("- gone: 1–10"));
        scene.update(screen(), page(rows(0, "File")));
        let told = scene.changes();
        assert!(told.contains("+ in sight again, as before: 1–10") && !told.contains("File 3"), "{told}");
        // Changed ones are told, of course.
        scene.update(screen(), page(rows(20, "Other")));
        let told = scene.changes();
        assert!(told.contains("Other 22") && !told.contains("as before"), "{told}");
    }

    #[test]
    fn a_clock_is_told_a_few_times_only() {
        let mut scene = Scene::default();
        let clock = |n: u32| shown(window("o", "Clock", "Clock", [0.0, 0.0, 600.0, 400.0], true), vec![item("x", Role::Text, &format!("12:00:{n:02}"), [10.0, 10.0, 100.0, 40.0])]);
        scene.update(screen(), vec![clock(0)]);
        scene.overview();
        let told = (1..20).filter(|n| {
            scene.update(screen(), vec![clock(*n)]);
            !scene.changes().is_empty()
        });
        assert_eq!(told.count(), 4);
    }

    #[test]
    fn numbers_that_are_gone_are_explained() {
        let mut scene = Scene::default();
        scene.update(screen(), vec![editor("")]);
        scene.overview();
        assert!(scene.thing(99).unwrap_err().contains("no [99]"));
        scene.update(screen(), vec![shown(window("w-a", "KWrite", "notes — KWrite", [0.0, 0.0, 800.0, 600.0], true), vec![])]);
        assert!(scene.thing(3).unwrap_err().contains("Undo"));
        assert_eq!(scene.changes(), "- gone: 1–4\n");
    }

    #[test]
    fn long_texts_are_told_by_the_part_that_changed() {
        let long = "word ".repeat(200);
        let part = changed_part(&long, &format!("{}NEW {}", &long[..500], &long[500..]));
        assert!(part.contains("NEW") && part.len() < 160, "{part}");
        assert_eq!(ranges(&[1, 2, 3, 5, 6, 9]), "1–3, 5, 6, 9");
    }

    #[test]
    fn windows_are_found_by_number_title_or_program() {
        let mut scene = Scene::default();
        scene.update(screen(), vec![editor(""), shown(window("o", "Firefox", "News — Firefox", [900.0, 0.0, 600.0, 400.0], false), vec![])]);
        for (which, number) in [("w1", 1), ("2", 2), ("firefox", 2), ("News", 2), ("kwrite", 1), ("[w2]", 2)] {
            assert_eq!(scene.find_window(which).unwrap().number, number, "{which}");
        }
        // As a model copies it from the list, although another window has the word in its title.
        assert_eq!(scene.find_window("w1 KWrite “News of the day” (in front, screen 1)").unwrap().number, 1);
        assert_eq!(scene.find_window("the window News — Firefox").unwrap().number, 2);
        assert!(scene.find_window("GIMP").unwrap_err().contains("w1 KWrite “notes”"));
    }
}

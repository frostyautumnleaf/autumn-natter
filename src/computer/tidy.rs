//! From everything a program tells to what is worth telling: no fillers, nothing twice, every thing
//! under the heading of the part it lies in.

use super::align::plain;
use super::element::{one_line, says, Element, Role, States};
use super::geometry::Rect;

/// One thing the model is told about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub key: String,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub hint: String,
    pub keys: String,
    pub level: u8,
    pub states: States,
    pub at: Rect,
    /// The headings it lies under, outermost first.
    pub group: Vec<String>,
    /// How many rows the list has that it is a row of; 0: all of them are in sight, or nobody says.
    pub rows: usize,
    /// 0: in the window itself; n: in the n-th thing that folds out over it.
    pub layer: usize,
    /// How much of the end of the name was only read from the picture: ` (AC)`.
    pub written: usize,
}

const LONGEST_NAME: usize = 400;
const LONGEST_VALUE: usize = 4000;

/// The things worth telling, and the places that menus and lists folded out over the window cover.
pub fn tidy(title: &str, app: &str, elements: &[Element]) -> (Vec<Item>, Vec<Rect>) {
    let count = elements.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut tops = Vec::new();
    for (at, element) in elements.iter().enumerate() {
        match element.parent {
            Some(parent) if parent < count => children[parent].push(at),
            _ => tops.push(at),
        }
    }
    let mut work = Work { title: plain(title), app: plain(app), elements, children, items: Vec::new(), popups: Vec::new(), layer: 0, rows: 0 };
    let mut group = Vec::new();
    for top in in_reading_order(elements, &tops) {
        work.visit(top, None, &mut group, false, 0);
    }
    let mut items = work.items;
    drop_twice(&mut items);
    drop_backdrops(&mut items);
    one_keyboard(&mut items);
    // What is folded out comes first, the innermost at the top: that is what the user would use.
    items.sort_by_key(|i| std::cmp::Reverse(i.layer));
    (items, work.popups)
}

/// A layer without a name that lies behind everything else is no drawn area.
fn drop_backdrops(items: &mut Vec<Item>) {
    let places: Vec<Rect> = items.iter().map(|i| i.at).collect();
    items.retain(|i| i.role != Role::Canvas || !i.name.is_empty() || places.iter().filter(|p| !p.is_empty() && p.share_in(&i.at) > 0.9).count() < 4);
}

/// Some programs say of a whole row of parts that they have the keyboard. One has it: the box one
/// can type into, else the last, which is the innermost.
fn one_keyboard(items: &mut [Item]) {
    let holders: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.states.focused).map(|(n, _)| n).collect();
    if holders.len() < 2 {
        return;
    }
    let keep = holders.iter().copied().find(|n| items[*n].role.takes_text()).or(holders.last().copied());
    for n in holders {
        items[n].states.focused = Some(n) == keep;
    }
}

/// Parts beside each other from left to right, rows of them from top to bottom: programs often keep
/// them in the order they were made in.
fn in_reading_order(elements: &[Element], all: &[usize]) -> Vec<usize> {
    let mut placed: Vec<usize> = all.iter().copied().filter(|n| !elements[*n].at.is_empty()).collect();
    placed.sort_by(|a, b| elements[*a].at.y.total_cmp(&elements[*b].at.y));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut bottom = f64::MIN;
    for n in placed {
        let at = elements[n].at;
        // It belongs to the row when most of it lies beside the row's first part.
        match rows.last_mut() {
            Some(row) if at.y + at.h * 0.5 < bottom => row.push(n),
            _ => {
                rows.push(vec![n]);
                bottom = at.bottom();
            }
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| elements[*a].at.x.total_cmp(&elements[*b].at.x));
    }
    let mut out: Vec<usize> = rows.into_iter().flatten().collect();
    // Things without a place stay behind the one they followed.
    for (n, one) in all.iter().enumerate().filter(|(_, o)| elements[**o].at.is_empty()) {
        let after = n.checked_sub(1).and_then(|b| out.iter().position(|o| *o == all[b])).map_or(0, |p| p + 1);
        out.insert(after, *one);
    }
    out
}

struct Work<'a> {
    title: String,
    app: String,
    elements: &'a [Element],
    children: Vec<Vec<usize>>,
    items: Vec<Item>,
    popups: Vec<Rect>,
    layer: usize,
    rows: usize,
}

impl Work<'_> {
    /// All words in and below a thing, in order, each once.
    fn words(&self, at: usize, most: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut open = vec![at];
        while let Some(at) = open.pop() {
            let element = &self.elements[at];
            let name = one_line(&element.name, LONGEST_NAME);
            if !name.is_empty() && !out.iter().any(|o| o.contains(&name)) {
                out.retain(|o| !name.contains(o.as_str()));
                out.push(name);
            }
            if out.len() >= most {
                break;
            }
            // Something that works on its own is told on its own.
            open.extend(self.children[at].iter().rev().filter(|c| !self.elements[**c].popup && !matches!(self.elements[**c].role, Role::Button | Role::TextBox | Role::Checkbox | Role::Choice)));
        }
        out
    }

    /// Something in it does more than show text.
    fn has_works(&self, at: usize) -> bool {
        self.children[at].iter().any(|c| (self.elements[*c].role.works() && self.elements[*c].role != Role::Cell) || self.has_works(*c))
    }

    /// Something in it that works says the same words.
    fn is_the_same(&self, at: usize, words: &str, deep: usize) -> bool {
        let one = &self.elements[at];
        let name = plain(&one.name);
        (matches!(one.role, Role::Link | Role::Button) && name.len() >= 2 && name == words) || (deep > 0 && self.children[at].iter().any(|c| self.is_the_same(*c, words, deep - 1)))
    }

    /// Images and empty areas that are large enough to be worth a look.
    fn worth_a_look(&self, element: &Element) -> bool {
        element.at.w >= 48.0 && element.at.h >= 36.0
    }

    fn visit(&mut self, at: usize, owner: Option<usize>, group: &mut Vec<String>, flow: bool, depth: usize) {
        if depth > 80 {
            return;
        }
        let element = &self.elements[at];
        if element.popup && !element.at.is_empty() && !self.popups.contains(&element.at) {
            // What folds out is told as a part of its own, after the thing it belongs to.
            self.popups.push(element.at);
            let before = std::mem::replace(&mut self.layer, self.popups.len());
            let mut of: Vec<String> = Vec::new();
            let owner = owner.map(|o| one_line(&self.elements[o].name, 40)).filter(|n| !n.is_empty());
            // Qt calls its menus like the program.
            let known = |n: &String| n.is_empty() || plain(n) == self.app || self.title.contains(&plain(n));
            let called = owner.or(Some(one_line(&element.name, 40)).filter(|n| !known(n)));
            of.push(called.map_or_else(|| String::from("open menu"), |name| format!("open: {name}")));
            self.visit(at, None, &mut of, false, depth + 1);
            self.layer = before;
            return;
        }
        let name = one_line(&element.name, LONGEST_NAME);
        let role = element.role;
        let mut item = Item {
            key: element.key.clone(),
            role,
            name: name.clone(),
            value: element.value.as_ref().map(|v| v.chars().take(LONGEST_VALUE).collect::<String>()).filter(|v| !v.trim().is_empty()),
            hint: one_line(&element.hint, 120),
            keys: element.keys.trim().to_string(),
            level: element.level,
            states: element.states,
            at: element.at,
            group: group.clone(),
            layer: self.layer,
            rows: if is_row(role) { self.rows } else { 0 },
            written: 0,
        };
        let mut next_owner = owner;
        let mut named_group = false;
        match role {
            Role::Seen => self.items.push(item),
            // The menu itself is its heading.
            Role::Menu if element.popup => {}
            Role::Row => {
                let cells = self.words(at, 24);
                if !cells.is_empty() {
                    item.name = one_line(&cells.join(" | "), LONGEST_NAME);
                    item.role = Role::Row;
                    self.items.push(item);
                }
                // Only what works on its own is told besides the row.
                next_owner = Some(at);
                if !self.has_works(at) {
                    return;
                }
            }
            Role::Text | Role::Heading | Role::Header | Role::Cell if owner.is_some() => {
                // The words of a button, a link, a row belong to it.
            }
            Role::Text | Role::Heading | Role::Header | Role::Tooltip => {
                if !name.is_empty() {
                    self.items.push(item);
                }
            }
            Role::Cell => {
                let words = self.words(at, 6);
                if !words.is_empty() {
                    item.name = one_line(&words.join(" "), LONGEST_NAME);
                    self.items.push(item);
                    next_owner = Some(at);
                }
            }
            _ if role.drawn() => {
                if owner.is_none() && self.worth_a_look(element) {
                    self.items.push(item);
                }
            }
            _ if role.works() || role == Role::Progress => {
                if let Some(over) = owner.map(|o| &self.elements[o]) {
                    // A part that fills the thing it belongs to is that thing: the arrow of a choice, the
                    // field of a number box.
                    let same = plain(&over.name) == plain(&name) || name.is_empty();
                    let fills = over.at.share_in(&element.at.grow(3.0)) > 0.75;
                    let inner = matches!(over.role, Role::Choice | Role::Number | Role::TextBox) && (same || element.at.share_in(&over.at.grow(3.0)) > 0.9);
                    if (same && fills) || inner {
                        if let Some(told) = self.items.iter_mut().rev().find(|i| i.key == over.key) {
                            if told.value.is_none() {
                                told.value = item.value;
                            }
                            told.states.focused |= element.states.focused;
                            if told.role == Role::Choice && role.takes_text() {
                                // An address bar: one types into it, the list is only a help.
                                told.role = role;
                                told.key = item.key;
                                told.states.read_only = element.states.read_only;
                                if told.name.is_empty() {
                                    told.name = item.name;
                                }
                            } else if told.role == Role::Item && !matches!(role, Role::Cell) {
                                told.role = role;
                            }
                        }
                        for child in self.children[at].clone() {
                            self.visit(child, owner, group, flow, depth + 1);
                        }
                        return;
                    }
                }
                let empty = name.is_empty();
                if empty && !role.takes_text() {
                    item.name = one_line(&self.words(at, 6).join(" "), LONGEST_NAME);
                }
                if role == Role::Choice && item.value.is_none() {
                    // What is chosen stands inside it.
                    let inside = self.words(at, 3).into_iter().find(|w| plain(w) != plain(&item.name));
                    item.value = inside.filter(|w| w.chars().count() < 80);
                }
                if matches!(role, Role::Item | Role::TreeItem) && !empty {
                    let more: Vec<String> = self.words(at, 6).into_iter().filter(|w| !plain(&name).contains(&plain(w))).collect();
                    if !more.is_empty() {
                        item.name = one_line(&format!("{} | {}", name, more.join(" | ")), LONGEST_NAME);
                    }
                }
                // A bullet with a link in it is the link.
                let only = matches!(role, Role::Item) && self.children[at].iter().any(|c| self.is_the_same(*c, &plain(&item.name), 3));
                if only {
                } else if item.name.is_empty() && item.hint.is_empty() && !role.takes_text() && element.at.is_empty() {
                    // Nothing to call it and no place to press it.
                } else {
                    self.items.push(item);
                    next_owner = Some(at);
                }
                if matches!(role, Role::Password) {
                    return;
                }
            }
            Role::Document if item.value.is_some() && self.children[at].is_empty() => self.items.push(item),
            _ => {
                // A part with a name is the heading of what lies in it.
                let known = plain(&name);
                let says = !known.is_empty() && known != self.title && known.len() <= 80 && !group.iter().any(|g| plain(g) == known);
                // A message is not the heading of its own words.
                let own_words = self.children[at].iter().any(|c| plain(&self.elements[*c].name) == known);
                if role == Role::Document && !known.is_empty() && self.title.contains(&known) && !self.children[at].is_empty() && owner.is_none() && group.last().is_none_or(|g| g != "page") {
                    group.push(String::from("page"));
                    named_group = true;
                } else if role != Role::Plain && says && !own_words && !self.children[at].is_empty() && owner.is_none() {
                    group.push(one_line(&name, 60));
                    named_group = true;
                } else if matches!(role, Role::MenuBar | Role::TabList | Role::StatusBar) && known.is_empty() && owner.is_none() && group.last().is_none_or(|g| g != role.word()) {
                    group.push(role.word().to_string());
                    named_group = true;
                } else if self.children[at].is_empty() && owner.is_none() {
                    if !name.is_empty() && says {
                        item.role = if role == Role::Notice || role == Role::Alert { role } else { Role::Text };
                        self.items.push(item);
                    } else if self.empty_area(at) {
                        item.role = Role::Canvas;
                        self.items.push(item);
                    }
                } else if role == Role::Plain && !name.is_empty() && owner.is_none() && !self.has_text_below(at) {
                    item.role = Role::Text;
                    self.items.push(item);
                }
            }
        }
        let flow = flow || role == Role::Document;
        let inside = if is_row(role) { self.rows } else { self.rows_in(at) };
        let rows = std::mem::replace(&mut self.rows, inside);
        let below = if flow { self.children[at].clone() } else { in_reading_order(self.elements, &self.children[at]) };
        for child in below {
            self.visit(child, next_owner, group, flow, depth + 1);
        }
        self.rows = rows;
        if named_group {
            group.pop();
        }
    }

    /// A list with a good many rows out of sight says how many there are in all.
    fn rows_in(&self, at: usize) -> usize {
        let away = self.elements[at].away;
        let mut rows: Vec<Rect> = self.children[at].iter().map(|c| &self.elements[*c]).filter(|e| is_row(e.role) && !e.at.is_empty()).map(|e| e.at).collect();
        let count = rows.len();
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        // Cells beside each other are no rows.
        let below = rows.windows(2).all(|two| two[1].y > two[0].y + 2.0);
        if away >= 3 && count >= 2 && below { count + away } else { 0 }
    }

    fn has_text_below(&self, at: usize) -> bool {
        self.children[at].iter().any(|c| !self.elements[*c].name.trim().is_empty() || self.has_text_below(*c))
    }

    /// A large part with nothing in it is most likely drawn by the program itself.
    fn empty_area(&self, at: usize) -> bool {
        let element = &self.elements[at];
        if element.away > 0 {
            return false;
        }
        element.role != Role::Plain && element.at.w >= 160.0 && element.at.h >= 90.0 && element.role != Role::StatusBar && element.role != Role::Toolbar
            || (element.role == Role::Plain && element.at.w >= 220.0 && element.at.h >= 140.0)
    }
}

fn is_row(role: Role) -> bool {
    matches!(role, Role::Item | Role::TreeItem | Role::Row | Role::Cell)
}

/// The label beside a text box has the name of the box; a page tells some texts twice.
fn drop_twice(items: &mut Vec<Item>) {
    let names: Vec<(String, Rect, bool)> = items.iter().map(|i| (plain(&i.name), i.at, i.role.works() || i.role == Role::Row)).collect();
    // "Berth 12" around a choice called "Berth" that shows "12".
    let filled: Vec<(String, Rect)> = items.iter().filter(|i| i.role.works() && !i.name.is_empty()).filter_map(|i| Some((plain(&format!("{}{}", i.name, i.value.as_ref()?)), i.at))).collect();
    let mut at = 0;
    items.retain(|item| {
        let me = at;
        at += 1;
        let (name, place, works) = &names[me];
        if *works || item.role.drawn() || name.is_empty() {
            return true;
        }
        if filled.iter().any(|(all, p)| all == name && place.grow(40.0).cut(p).is_some()) {
            return false;
        }
        !names.iter().enumerate().any(|(other, (n, p, w))| {
            if other == me || n.is_empty() {
                return false;
            }
            let near = place.grow(40.0).cut(&p.grow(4.0)).is_some();
            if *w {
                // A label and the thing it names, or a text inside a thing.
                (n == name && near && place.w < 420.0) || (n.contains(name.as_str()) && name.len() >= 3 && !place.is_empty() && place.share_in(p) > 0.95)
            } else {
                other < me && n == name && (place.share_in(p) > 0.6 || p.share_in(place) > 0.6)
            }
        })
    });
}

/// Things that make up a picture of what is written where: these places need no reading.
pub fn known_places(elements: &[Element]) -> Vec<Rect> {
    elements
        .iter()
        .filter(|e| !e.at.is_empty() && !e.hidden)
        .filter(|e| {
            let written = says(&e.name) || e.value.as_ref().is_some_and(|v| says(v));
            if !written || e.role.drawn() {
                return false;
            }
            match e.role {
                Role::TextBox => e.value.is_some(),
                // A page is made of parts; only a program that hands out its whole text has said it all.
                Role::Document => e.value.as_ref().is_some_and(|v| says(v)),
                role if role.holds() => false,
                // A name of three words does not fill a square of 600: something else is drawn there.
                _ => e.at.h <= 60.0 || e.at.area() <= 1600.0 * (e.name.chars().count() as f64 + 12.0),
            }
        })
        .map(|e| e.at)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(parent: Option<usize>, role: Role, name: &str, at: [f64; 4]) -> Element {
        Element { key: format!("{role:?}{name}{at:?}"), parent, role, name: name.into(), at: Rect::new(at[0], at[1], at[2], at[3]), ..Element::default() }
    }
    fn told(items: &[Item]) -> Vec<String> {
        items.iter().map(|i| format!("{}: {}{}", i.role.word(), i.name, i.value.as_ref().map(|v| format!(" = {v}")).unwrap_or_default())).collect()
    }

    #[test]
    fn a_long_list_says_how_many_rows_it_has() {
        let row = |n: usize| Element { key: format!("r{n}"), parent: Some(0), role: Role::Item, name: format!("Ship {n}"), at: Rect::new(10.0, n as f64 * 20.0, 200.0, 18.0), ..Element::default() };
        let list = Element { key: "l".into(), role: Role::List, name: "Ships".into(), away: 54, at: Rect::new(10.0, 20.0, 200.0, 120.0), ..Element::default() };
        let (items, _) = tidy("Window", "app", &[vec![list.clone()], (1..=6).map(row).collect()].concat());
        assert!(items.len() == 6 && items.iter().all(|i| i.rows == 60 && i.group == ["Ships"]));
        // All in sight, or cells beside each other: nothing is said.
        let (items, _) = tidy("Window", "app", &[vec![Element { away: 0, ..list.clone() }], (1..=6).map(row).collect()].concat());
        assert!(items.iter().all(|i| i.rows == 0));
        let beside = |n: usize| Element { at: Rect::new(n as f64 * 40.0, 20.0, 38.0, 18.0), role: Role::Cell, ..row(n) };
        let (items, _) = tidy("Window", "app", &[vec![list], (1..=6).map(beside).collect()].concat());
        assert!(items.iter().all(|i| i.rows == 0));
    }

    #[test]
    fn a_form_loses_its_fillers_and_double_words() {
        let all = vec![
            element(None, Role::Panel, "", [0.0, 0.0, 300.0, 330.0]),
            element(Some(0), Role::Text, "Harbour form", [20.0, 20.0, 252.0, 25.0]),
            element(Some(0), Role::Text, "Name", [10.0, 90.0, 41.0, 34.0]),
            element(Some(0), Role::TextBox, "Name", [69.0, 90.0, 175.0, 34.0]),
            element(Some(0), Role::Text, "Colour", [10.0, 130.0, 47.0, 34.0]),
            element(Some(0), Role::Choice, "Colour", [69.0, 130.0, 175.0, 34.0]),
            element(Some(5), Role::Toggle, "Colour", [69.0, 130.0, 175.0, 34.0]),
            element(Some(6), Role::Panel, "", [69.0, 130.0, 133.0, 24.0]),
            element(Some(7), Role::Text, "red", [69.0, 130.0, 24.0, 24.0]),
            element(Some(0), Role::Button, "OK", [132.0, 250.0, 120.0, 44.0]),
            element(Some(9), Role::Text, "OK", [152.0, 260.0, 80.0, 24.0]),
        ];
        assert_eq!(told(&tidy("Harbour form", "", &all).0), ["text: Harbour form", "text box: Name", "choice: Colour = red", "button: OK"]);
    }

    #[test]
    fn a_folded_out_list_is_told_as_a_part_of_its_own() {
        let mut all = vec![
            element(None, Role::Choice, "Colour", [69.0, 130.0, 175.0, 34.0]),
            element(Some(0), Role::Text, "red", [69.0, 130.0, 24.0, 24.0]),
            element(Some(0), Role::List, "", [68.0, 166.0, 221.0, 136.0]),
            element(Some(2), Role::Item, "", [97.0, 180.0, 163.0, 36.0]),
            element(Some(3), Role::Text, "red", [97.0, 180.0, 23.0, 18.0]),
            element(Some(2), Role::Item, "", [97.0, 216.0, 163.0, 36.0]),
            element(Some(5), Role::Text, "green", [97.0, 216.0, 41.0, 18.0]),
            element(None, Role::Button, "OK", [100.0, 200.0, 80.0, 30.0]),
        ];
        all[2].popup = true;
        all[3].states.selected = true;
        let (items, popups) = tidy("Form", "zenity", &all);
        assert_eq!(told(&items), ["item: red", "item: green", "choice: Colour = red", "button: OK"]);
        assert_eq!(items.iter().map(|i| i.layer).collect::<Vec<_>>(), [1, 1, 0, 0]);
        assert_eq!(items[1].group, ["open: Colour"]);
        assert_eq!(popups, [Rect::new(68.0, 166.0, 221.0, 136.0)]);
    }

    #[test]
    fn one_thing_has_the_keyboard() {
        let mut items: Vec<Item> = [Role::TextBox, Role::Button, Role::Button].into_iter().map(|role| Item { role, states: States { focused: true, ..States::default() }, ..Item::default() }).collect();
        one_keyboard(&mut items);
        assert_eq!(items.iter().map(|i| i.states.focused).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn parts_with_a_name_are_headings_and_rows_are_one_thing() {
        let all = vec![
            element(None, Role::Toolbar, "Main Toolbar", [0.0, 0.0, 500.0, 40.0]),
            element(Some(0), Role::Button, "New", [0.0, 0.0, 60.0, 30.0]),
            element(None, Role::Table, "Berths", [0.0, 50.0, 500.0, 200.0]),
            element(Some(2), Role::Row, "", [0.0, 50.0, 500.0, 20.0]),
            element(Some(3), Role::Cell, "12", [0.0, 50.0, 100.0, 20.0]),
            element(Some(3), Role::Cell, "Seagull", [100.0, 50.0, 100.0, 20.0]),
            element(None, Role::List, "", [0.0, 300.0, 200.0, 100.0]),
            element(Some(6), Role::Item, "", [0.0, 300.0, 200.0, 20.0]),
            element(Some(7), Role::Text, "Scene 2", [5.0, 300.0, 60.0, 20.0]),
            element(Some(7), Role::Button, "Delete", [150.0, 300.0, 40.0, 20.0]),
        ];
        let items = tidy("Harbour", "", &all).0;
        assert_eq!(told(&items), ["button: New", "row: 12 | Seagull", "item: Scene 2", "button: Delete"]);
        assert_eq!(items[0].group, ["Main Toolbar"]);
        assert_eq!(items[1].group, ["Berths"]);
    }

    #[test]
    fn parts_are_told_from_the_top_left_not_in_the_order_they_were_made() {
        let all = vec![
            element(None, Role::Button, "bottom", [0.0, 500.0, 100.0, 30.0]),
            element(None, Role::Button, "right", [300.0, 4.0, 100.0, 22.0]),
            element(None, Role::Text, "nowhere", [0.0, 0.0, 0.0, 0.0]),
            element(None, Role::Button, "left", [0.0, 0.0, 100.0, 30.0]),
        ];
        assert_eq!(in_reading_order(&all, &[0, 1, 2, 3]), [3, 1, 2, 0]);
    }

    #[test]
    fn labels_bullets_and_address_bars_are_told_once() {
        let mut all = vec![
            element(None, Role::Document, "", [0.0, 40.0, 900.0, 900.0]),
            element(Some(0), Role::Text, "Berth 12", [10.0, 45.0, 160.0, 24.0]),
            element(Some(0), Role::Choice, "Berth", [60.0, 45.0, 80.0, 24.0]),
            element(Some(0), Role::Item, "• Storm at the coast", [10.0, 80.0, 300.0, 24.0]),
            element(Some(3), Role::Link, "Storm at the coast", [30.0, 80.0, 200.0, 24.0]),
            element(None, Role::Choice, "", [10.0, 0.0, 500.0, 30.0]),
            element(Some(5), Role::TextBox, "Search or enter address", [40.0, 2.0, 400.0, 26.0]),
        ];
        all[2].value = Some("12".into());
        all[6].value = Some("https://x.org".into());
        assert_eq!(told(&tidy("", "", &all).0), ["text box: Search or enter address = https://x.org", "choice: Berth = 12", "link: Storm at the coast"]);
    }

    #[test]
    fn a_link_with_a_picture_and_words_is_one_link() {
        let all = vec![
            element(None, Role::Document, "News", [0.0, 0.0, 900.0, 900.0]),
            element(Some(0), Role::Link, "", [10.0, 10.0, 300.0, 200.0]),
            element(Some(1), Role::Image, "", [10.0, 10.0, 300.0, 160.0]),
            element(Some(1), Role::Heading, "Storm at the coast", [10.0, 170.0, 300.0, 30.0]),
            element(Some(0), Role::Image, "", [400.0, 10.0, 300.0, 200.0]),
        ];
        assert_eq!(told(&tidy("Browser", "", &all).0), ["link: Storm at the coast", "image: "]);
    }

    #[test]
    fn places_with_words_need_no_reading_but_drawn_ones_do() {
        let mut all = vec![
            element(None, Role::Button, "New", [0.0, 0.0, 60.0, 30.0]),
            element(None, Role::Canvas, "Chart", [0.0, 50.0, 300.0, 300.0]),
            element(None, Role::Panel, "Scenes", [0.0, 400.0, 300.0, 300.0]),
            element(None, Role::TextBox, "Notes", [400.0, 0.0, 300.0, 300.0]),
        ];
        assert_eq!(known_places(&all).len(), 1);
        all[3].value = Some("Buy milk".into());
        assert_eq!(known_places(&all).len(), 2);
        let mut page = element(None, Role::Document, "Harbour office", [0.0, 0.0, 900.0, 900.0]);
        page.value = Some("\u{fffc}\u{fffc}\n".into());
        assert!(known_places(&[page]).is_empty());
    }
}

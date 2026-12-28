//! Where everything stands on the canvas.
//!
//! The model composes the canvas as the task asks for it: boards in rows, in columns or in a grid, each group under a heading of
//! its own or without one, boards placed one by one beside others or at a point, words between them, and arrows from one to the
//! next. What it does not place stands in its group. The places are worked out here alone, for the canvas of the user, for the
//! boards that are still being written, and for what the model is told.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The room beside a board, over it (where its name stands), and between two groups.
const BESIDE: f64 = 96.0;
const OVER: f64 = 150.0;
const GROUP: f64 = 250.0;
/// The words closest to a board.
const NEAR: f64 = 48.0;

/// Words on the canvas itself: a title over everything, a heading, or a remark beside a board.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: String,
    pub text: String,
    /// title, heading or text.
    #[serde(default)]
    pub size: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Arrow {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Note {
    /// The size of the letters and the height of a line.
    pub fn letters(&self) -> (f64, f64) {
        match self.size.as_str() {
            "title" => (96.0, 1.1),
            "heading" => (54.0, 1.2),
            _ => (30.0, 1.5),
        }
    }

    /// The room the words take, reckoned from the number of letters, for no browser is asked here.
    pub fn room(&self) -> (f64, f64) {
        let (size, line) = self.letters();
        let most = match self.size.as_str() {
            "title" => 1500.0,
            "heading" => 960.0,
            _ => 560.0,
        };
        let wide = |text: &str| text.chars().count() as f64 * size * 0.58;
        let longest = self.text.lines().map(wide).fold(size, f64::max);
        let width = self.width.map_or(longest.min(most), f64::from).ceil();
        let lines: f64 = self.text.lines().map(|text| (wide(text) / width).ceil().max(1.0)).sum();
        (width, (lines.max(1.0) * size * line).ceil())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Right,
    Left,
    Below,
    Above,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Point(f64, f64),
    Beside(Side, String),
}

/// A place in the words of a call: "right of home", "below home", "1400, 0".
pub fn parse(words: &str) -> Option<Place> {
    let words = words.trim().trim_matches(['[', ']', '(', ')', '"', '\'']).trim();
    let numbers: Vec<f64> =
        words.split([',', ' ', ';']).filter(|one| !one.is_empty()).map_while(|one| one.trim_end_matches("px").parse::<f64>().ok()).filter(|one| one.is_finite()).collect();
    if let ([x, y], true) = (numbers.as_slice(), words.split([',', ' ', ';']).filter(|one| !one.is_empty()).count() == 2) {
        return Some(Place::Point(x.clamp(-1.0e6, 1.0e6).round(), y.clamp(-1.0e6, 1.0e6).round()));
    }
    let low = words.to_ascii_lowercase();
    let sides = [
        ("to the right of ", Side::Right),
        ("right of ", Side::Right),
        ("to the left of ", Side::Left),
        ("left of ", Side::Left),
        ("below ", Side::Below),
        ("under ", Side::Below),
        ("beneath ", Side::Below),
        ("above ", Side::Above),
        ("over ", Side::Above),
        ("right ", Side::Right),
        ("left ", Side::Left),
        ("beside ", Side::Right),
    ];
    let (start, side) = sides.into_iter().find(|(start, _)| low.starts_with(start))?;
    let rest = words[start.len()..].trim();
    let rest = if rest.to_ascii_lowercase().starts_with("board ") { rest[6..].trim() } else { rest };
    let id = rest.trim_matches(['"', '\'', '`', '.']);
    (!id.is_empty() && id != "of").then(|| Place::Beside(side, id.to_string()))
}

/// The `at` of a call as it is kept, or None when the call names no place. Empty words mean the place in the group.
pub fn asked(given: &Value) -> Result<Option<String>, String> {
    let words = match given.get("at") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(words)) => words.trim().to_string(),
        Some(Value::Array(list)) => list.iter().map(Value::to_string).collect::<Vec<_>>().join(", "),
        Some(Value::Object(list)) => ["x", "y"].iter().filter_map(|key| list.get(*key)).map(Value::to_string).collect::<Vec<_>>().join(", "),
        Some(other) => other.to_string(),
    };
    if words.is_empty() || ["auto", "none", "group", "null"].iter().any(|one| words.eq_ignore_ascii_case(one)) {
        return Ok(Some(String::new()));
    }
    parse(&words).map(|place| Some(words_of(&place))).ok_or_else(|| {
        format!("`at` \"{words}\" is no place. Write \"right of home\", \"left of home\", \"below home\", \"above home\" with an id that is on the canvas, or a point such as \"1400, 0\".")
    })
}

pub fn words_of(place: &Place) -> String {
    match place {
        Place::Point(x, y) => format!("{x}, {y}"),
        Place::Beside(side, id) => {
            let side = match side {
                Side::Right => "right of",
                Side::Left => "left of",
                Side::Below => "below",
                Side::Above => "above",
            };
            format!("{side} {id}")
        }
    }
}

/// How the groups stand: each a row under the last (the usual), each a column beside the last, or each a grid.
pub const LAYOUTS: [&str; 3] = ["rows", "columns", "grid"];

/// Something with a size that stands on the canvas. Words belong to no group.
pub struct Item<'a> {
    pub id: &'a str,
    pub group: Option<&'a str>,
    pub size: (f64, f64),
    pub place: &'a str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Spot {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn low(&self) -> f64 {
        self.y + self.h
    }
    /// Whether two of them come closer than this.
    fn near(&self, other: &Spot, room: f64) -> bool {
        self.x < other.right() + room && other.x < self.right() + room && self.y < other.low() + room && other.y < self.low() + room
    }
}

/// What holds all of them: left, top, right, bottom.
pub fn around<'a>(spots: impl Iterator<Item = &'a Spot>) -> Option<(f64, f64, f64, f64)> {
    spots.fold(None, |held, one| {
        let (left, top, right, low) = held.unwrap_or((one.x, one.y, one.right(), one.low()));
        Some((left.min(one.x), top.min(one.y), right.max(one.right()), low.max(one.low())))
    })
}

/// The heading of a group. In columns it has the width of its column.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: Option<f64>,
}

impl Head {
    pub fn json(&self) -> Value {
        json!({ "title": self.title, "x": self.x, "y": self.y, "w": self.w })
    }
}

pub struct Laid {
    /// In the order of the items.
    pub spots: Vec<Spot>,
    pub heads: Vec<Head>,
}

// What an item goes by, when what it names is there.
#[derive(Clone, Copy)]
enum Goes {
    InGroup,
    Point(f64, f64),
    By(Side, usize),
}

struct Table<'a> {
    items: &'a [Item<'a>],
    goes: Vec<Goes>,
    spots: Vec<Option<Spot>>,
    beside: f64,
    over: f64,
}

impl Table<'_> {
    // The room between an item and the one it goes by.
    fn room(&self, side: Side, item: usize, by: usize) -> f64 {
        let words = |n: usize| self.items[n].group.is_none();
        match side {
            // The name of a board stands over it.
            Side::Above if !words(by) => self.over,
            Side::Below if !words(item) => self.over,
            Side::Above | Side::Below => NEAR,
            _ if words(item) || words(by) => NEAR.max(self.beside * 0.6),
            _ => self.beside,
        }
    }

    // Place what goes by something that has its place already, and by what is placed so in turn. One that would lie over another
    // moves on: down when it stands at a side, and to the right when it stands over or under.
    fn follow(&mut self) -> Vec<usize> {
        let mut done = Vec::new();
        loop {
            let next = (0..self.items.len()).find_map(|n| match self.goes[n] {
                Goes::By(side, by) if self.spots[n].is_none() => self.spots[by].map(|spot| (n, side, by, spot)),
                _ => None,
            });
            let Some((n, side, by, spot)) = next else { return done };
            let room = self.room(side, n, by);
            let (w, h) = self.items[n].size;
            let mut mine = match side {
                Side::Right => Spot { x: spot.right() + room, y: spot.y, w, h },
                Side::Left => Spot { x: spot.x - room - w, y: spot.y, w, h },
                Side::Below => Spot { x: spot.x, y: spot.low() + room, w, h },
                Side::Above => Spot { x: spot.x, y: spot.y - room - h, w, h },
            };
            // What was put at a point later is no reason to move.
            let counts = |other: usize| other < n || !matches!(self.goes[other], Goes::Point(..));
            while let Some(other) = self.spots.iter().enumerate().filter(|(other, _)| counts(*other)).filter_map(|(_, one)| one.as_ref()).find(|one| mine.near(one, NEAR - 8.0)) {
                match side {
                    Side::Right | Side::Left => mine.y = other.low() + self.over,
                    Side::Below | Side::Above => mine.x = other.right() + self.beside,
                }
            }
            self.spots[n] = Some(mine);
            done.push(n);
        }
    }
}

/// Work out where everything stands.
pub fn lay(items: &[Item], layout: &str, columns: usize, arrows: &[Arrow]) -> Laid {
    let find = |id: &str| items.iter().position(|one| one.id.eq_ignore_ascii_case(id));
    let mut goes: Vec<Goes> = items
        .iter()
        .enumerate()
        .map(|(n, one)| match parse(one.place) {
            Some(Place::Point(x, y)) => Goes::Point(x, y),
            Some(Place::Beside(side, id)) => find(&id).filter(|by| *by != n).map_or(Goes::InGroup, |by| Goes::By(side, by)),
            None => Goes::InGroup,
        })
        .collect();
    // A ring of boards that go by each other has no place: the first of them stands in its group.
    for n in 0..items.len() {
        let mut at = n;
        for _ in 0..=items.len() {
            let Goes::By(_, by) = goes[at] else { break };
            at = by;
        }
        if matches!(goes[at], Goes::By(..)) {
            goes[n] = Goes::InGroup;
        }
    }
    let root = |mut n: usize| {
        while let Goes::By(_, by) = goes[n] {
            n = by;
        }
        n
    };
    // The words of a board belong to its group, so its heading stands over them.
    let group: Vec<Option<&str>> = (0..items.len()).map(|n| items[n].group.or(items[root(n)].group)).collect();
    // An arrow needs room, and its words need more.
    let stretch = if arrows.iter().any(|one| !one.text.is_empty()) { 3.2 } else if arrows.is_empty() { 1.0 } else { 1.9 };
    let mut table = Table { items, spots: vec![None; items.len()], beside: (BESIDE * stretch).round(), over: OVER * if stretch > 1.0 { 1.5 } else { 1.0 }, goes: goes.clone() };

    for (n, one) in goes.iter().enumerate() {
        if let Goes::Point(x, y) = *one {
            table.spots[n] = Some(Spot { x, y, w: items[n].size.0, h: items[n].size.1 });
        }
    }
    table.follow();

    // Words without a place are the head of the canvas.
    let free = |n: &usize| matches!(goes[*n], Goes::InGroup);
    let mut down = 0.0;
    let mut across = 0.0;
    let mut top = 0.0;
    let head: Vec<usize> = (0..items.len()).filter(|n| items[*n].group.is_none()).filter(free).collect();
    for n in &head {
        let (w, h) = items[*n].size;
        table.spots[*n] = Some(Spot { x: 0.0, y: down, w, h });
        down += h + NEAR;
    }
    if !head.is_empty() {
        let more = table.follow();
        let low = around(head.iter().chain(&more).filter_map(|n| table.spots[*n].as_ref())).map_or(0.0, |one| one.3);
        down = low + GROUP;
        top = down;
    }

    let mut titles: Vec<&str> = Vec::new();
    for one in items.iter().filter_map(|one| one.group) {
        if !titles.contains(&one) {
            titles.push(one);
        }
    }
    let in_columns = layout == "columns";
    for title in &titles {
        let mut mine: Vec<usize> = (0..items.len()).filter(|n| items[*n].group == Some(*title)).filter(free).collect();
        if mine.is_empty() {
            continue;
        }
        let across_count = match layout {
            "columns" => 1,
            "grid" if columns > 0 => columns,
            "grid" => ((mine.len() as f64).sqrt().ceil() as usize).max(1),
            _ => mine.len(),
        };
        let mut wide = vec![0.0_f64; across_count];
        for (n, one) in mine.iter().enumerate() {
            wide[n % across_count] = wide[n % across_count].max(items[*one].size.0);
        }
        let mut y = if in_columns { top } else { down };
        for row in mine.chunks(across_count) {
            let mut x = if in_columns { across } else { 0.0 };
            for (one, wide) in row.iter().zip(&wide) {
                let (w, h) = items[*one].size;
                table.spots[*one] = Some(Spot { x, y, w, h });
                x += wide + table.beside;
            }
            y += row.iter().map(|one| items[*one].size.1).fold(0.0, f64::max) + table.over;
        }
        // A board that is put over this group later does not push it away: it is said that the two lie over each other.
        let first = mine[0];
        let others: Vec<Spot> = (0..items.len()).filter(|n| !mine.contains(n) && (*n < first || items[*n].group.is_none())).filter_map(|n| table.spots[n]).collect();
        mine.extend(table.follow());
        let bounds = |table: &Table| around(mine.iter().filter_map(|n| table.spots[*n].as_ref())).unwrap_or_default();
        let beside = table.beside;
        let shift = |table: &mut Table, x: f64, y: f64| {
            for n in &mine {
                if let Some(one) = table.spots[*n].as_mut() {
                    one.x += x;
                    one.y += y;
                }
            }
        };
        // What stands over the group, or at its left, does not reach into the one before.
        let (left, high, ..) = bounds(&table);
        if in_columns { shift(&mut table, across - left, 0.0) } else { shift(&mut table, 0.0, down - high) }
        // Nor does the group lie over what has a place of its own.
        while let Some(other) = others.iter().find(|one| mine.iter().filter_map(|n| table.spots[*n].as_ref()).any(|spot| spot.near(one, NEAR - 8.0))) {
            let (left, high, ..) = bounds(&table);
            if in_columns { shift(&mut table, other.right() + beside - left, 0.0) } else { shift(&mut table, 0.0, other.low() + GROUP - high) }
        }
        let (_, _, right, low) = bounds(&table);
        down = low + GROUP;
        across = right + GROUP;
    }

    let spots: Vec<Spot> = table.spots.into_iter().map(Option::unwrap_or_default).collect();
    let heads = titles
        .iter()
        .filter(|title| !title.is_empty())
        .filter_map(|title| {
            let (x, y, right, _) = around(spots.iter().zip(&group).filter(|(_, group)| **group == Some(*title)).map(|(spot, _)| spot))?;
            Some(Head { title: title.to_string(), x, y, w: in_columns.then_some(right - x) })
        })
        .collect();
    Laid { spots, heads }
}

/// Which of them lie over each other.
pub fn over(spots: &[Spot]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (n, one) in spots.iter().enumerate() {
        found.extend(spots.iter().enumerate().skip(n + 1).filter(|(_, other)| one.near(other, -8.0)).map(|(m, _)| (n, m)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board<'a>(id: &'a str, group: &'a str, place: &'a str) -> Item<'a> {
        Item { id, group: Some(group), size: (1000.0, 800.0), place }
    }
    fn words<'a>(id: &'a str, place: &'a str) -> Item<'a> {
        Item { id, group: None, size: (500.0, 100.0), place }
    }
    fn at(laid: &Laid) -> Vec<(f64, f64)> {
        laid.spots.iter().map(|one| (one.x, one.y)).collect()
    }

    #[test]
    fn a_place_is_read_in_many_words() {
        let beside = |side, id: &str| Some(Place::Beside(side, id.to_string()));
        assert_eq!(parse("right of Home"), beside(Side::Right, "Home"));
        assert_eq!(parse("to the left of board \"A1\""), beside(Side::Left, "A1"));
        assert_eq!(parse("under a-2."), beside(Side::Below, "a-2"));
        assert_eq!(parse("Above x"), beside(Side::Above, "x"));
        for point in ["1400, -20", "1400 -20", "[1400,-20]", "1400px,-20px"] {
            assert_eq!(parse(point), Some(Place::Point(1400.0, -20.0)), "{point}");
        }
        for wrong in ["", "right of", "somewhere", "12", "1,2,3", "NaN, 1", "left"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
        assert_eq!(asked(&json!({ "at": [10, 20] })), Ok(Some(String::from("10, 20"))));
        assert_eq!(asked(&json!({ "at": { "y": 2, "x": 1 } })), Ok(Some(String::from("1, 2"))));
        assert_eq!(asked(&json!({ "at": "auto" })), Ok(Some(String::new())));
        assert_eq!(asked(&json!({})), Ok(None));
        assert!(asked(&json!({ "at": "in the middle" })).unwrap_err().contains("is no place"));
    }

    #[test]
    fn groups_stand_in_rows_in_columns_or_in_grids() {
        let items = [board("a", "One", ""), board("b", "One", ""), board("c", "One", ""), board("d", "Two", "")];
        let rows = lay(&items, "rows", 0, &[]);
        assert_eq!(at(&rows), [(0.0, 0.0), (1096.0, 0.0), (2192.0, 0.0), (0.0, 1050.0)]);
        assert_eq!(rows.heads[1], Head { title: String::from("Two"), x: 0.0, y: 1050.0, w: None });
        let columns = lay(&items, "columns", 0, &[]);
        assert_eq!(at(&columns), [(0.0, 0.0), (0.0, 950.0), (0.0, 1900.0), (1250.0, 0.0)]);
        assert_eq!(columns.heads[1].w, Some(1000.0));
        let grid = lay(&items, "grid", 0, &[]);
        assert_eq!(at(&grid), [(0.0, 0.0), (1096.0, 0.0), (0.0, 950.0), (0.0, 2000.0)]);
        assert_eq!(at(&lay(&items[..3], "grid", 3, &[]))[2], (2192.0, 0.0));
        // Arrows get room, and those with words get more.
        let mut arrow = Arrow { from: String::from("a"), to: String::from("b"), text: String::new() };
        let plain = lay(&items, "rows", 0, std::slice::from_ref(&arrow)).spots[1].x;
        arrow.text = String::from("pays");
        assert!(plain > 1096.0 && lay(&items, "rows", 0, &[arrow]).spots[1].x > plain);
        // Without a heading there is none.
        assert!(lay(&[board("a", "", "")], "rows", 0, &[]).heads.is_empty());
    }

    #[test]
    fn a_board_stands_beside_another_or_at_a_point() {
        // A tree: two go on from the first, and the second of them moves down for the one before it.
        let items = [board("start", "", ""), board("pay", "", "right of start"), board("later", "", "right of start"), board("done", "", "right of PAY"), words("why", "above start")];
        let laid = lay(&items, "rows", 0, &[]);
        let start = laid.spots[0];
        assert_eq!((laid.spots[1].x, laid.spots[1].y), (1096.0, start.y));
        assert_eq!((laid.spots[2].x, laid.spots[2].y), (1096.0, start.y + 950.0));
        assert_eq!((laid.spots[3].x, laid.spots[3].y), (2192.0, start.y));
        assert_eq!((laid.spots[4].x, laid.spots[4].low()), (0.0, start.y - 150.0));
        assert!(over(&laid.spots).is_empty());
        // Points are taken as they are, and what comes after them without a place keeps clear of them.
        let items = [board("a", "", "0, 0"), board("b", "", "500, 300"), board("c", "", "")];
        let laid = lay(&items, "rows", 0, &[]);
        assert_eq!(over(&laid.spots), [(0, 1)]);
        assert_eq!(at(&laid)[2], (0.0, 1350.0));
        // What was there before stays.
        let items = [board("a", "", ""), board("b", "", "500, 300")];
        let laid = lay(&items, "rows", 0, &[]);
        assert_eq!((at(&laid)[0], over(&laid.spots)), ((0.0, 0.0), vec![(0, 1)]));
        // What names nothing that is there, or itself, stands in its group, and so does the first of a ring.
        let items = [board("a", "", "right of a"), board("b", "", "below nobody"), board("c", "", "below d"), board("d", "", "below c")];
        assert_eq!(at(&lay(&items, "rows", 0, &[])), [(0.0, 0.0), (1096.0, 0.0), (2192.0, 0.0), (2192.0, 950.0)]);
    }

    #[test]
    fn words_stand_over_the_canvas_or_beside_a_board_of_a_group() {
        let items = [board("a", "One", ""), board("b", "Two", ""), board("b2", "Two", "below b"), words("title", ""), words("note", "above b"), words("more", "below title")];
        let laid = lay(&items, "rows", 0, &[]);
        assert_eq!(at(&laid)[3], (0.0, 0.0));
        assert_eq!(at(&laid)[5], (0.0, 148.0));
        assert_eq!(at(&laid)[0], (0.0, 498.0));
        // The heading stands over the words of its group, and those do not reach into the group before.
        assert_eq!((laid.heads[1].y, laid.spots[4].y), (1548.0, 1548.0));
        assert_eq!(laid.spots[1].y, 1798.0);
        assert!(over(&laid.spots).is_empty());
        let note = Note { text: "x".repeat(100), ..Note::default() };
        assert_eq!(note.room(), (560.0, 4.0 * 45.0));
        let title = Note { text: String::from("Oranges"), size: String::from("title"), ..Note::default() };
        assert!(title.room().0 < 500.0);
    }
}

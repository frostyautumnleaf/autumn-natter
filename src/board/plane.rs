//! Where the cards stand. The model says which group a card belongs to and what it is joined with, and the
//! place comes from here. A new card never moves one that is there, but for whole groups that have to make
//! room; only tidying up lays everything out again.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use super::{groups_of, Board, Card, How, Kind};

/// The width of a card, and the room between two. The page draws them with the same numbers.
pub const WIDE: f64 = 244.0;
const GAP: f64 = 20.0;
// The room between two columns of a group with threads that carry words, for these stand between the cards.
const WORDS: f64 = 92.0;
// The frame of a group: its edge, and the room its name takes at the top.
const EDGE: f64 = 20.0;
const HEAD: f64 = 46.0;
const APART: f64 = 64.0;
// How wide the rows of groups grow before the next one goes under them.
const ROW: f64 = 1_400.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Every group is a patch of cards.
    #[default]
    Clusters,
    /// Every group is one column, side by side: for and against, or the steps of something.
    Columns,
    /// From left to right along the threads: a chain of causes.
    Flow,
}

impl Layout {
    pub fn read(word: &str) -> Option<Layout> {
        Some(match word.trim().to_lowercase().as_str() {
            "clusters" | "cluster" | "groups" => Layout::Clusters,
            "columns" | "column" | "sides" => Layout::Columns,
            "flow" | "chain" | "timeline" => Layout::Flow,
            _ => return None,
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            Layout::Clusters => "clusters",
            Layout::Columns => "columns",
            Layout::Flow => "flow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn low(&self) -> f64 {
        self.y + self.h
    }
    fn meets(&self, other: &Area, room: f64) -> bool {
        self.x < other.right() + room && other.x < self.right() + room && self.y < other.low() + room && other.y < self.low() + room
    }
    fn with(&self, other: &Area) -> Area {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Area { x, y, w: self.right().max(other.right()) - x, h: self.low().max(other.low()) - y }
    }
}

/// How high the page will draw a card: a little more than it needs, never less.
pub fn height_of(card: &Card) -> f64 {
    const LETTERS: usize = 29;
    const MOST_LINES: usize = 9;
    let lines: usize = card.text.lines().map(|line| line.chars().count().div_ceil(LETTERS).max(1)).sum();
    let mut high = 50.0 + lines.min(MOST_LINES) as f64 * 19.0;
    if !card.source.is_empty() {
        high += 26.0;
    }
    if !card.picture.is_empty() {
        high += 150.0;
    }
    if !card.why.is_empty() {
        high += 14.0 + card.why.chars().count().div_ceil(LETTERS).min(3) as f64 * 17.0;
    }
    high
}

pub fn area_of(card: &Card) -> Area {
    Area { x: card.x, y: card.y, w: WIDE, h: height_of(card) }
}

// The frame around the cards of a group.
fn frame_of<'a>(cards: impl Iterator<Item = &'a Card>) -> Option<Area> {
    let all = cards.map(area_of).reduce(|one, two| one.with(&two))?;
    Some(Area { x: all.x - EDGE, y: all.y - HEAD, w: all.w + 2.0 * EDGE, h: all.h + HEAD + EDGE })
}

// What is moved as one: a group, or a card in none.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Unit {
    Group(String),
    Card(String),
}

// Those in `open` have no place yet.
fn units(board: &Board, open: &HashSet<&str>) -> Vec<(Unit, Area)> {
    let there = |card: &&Card| !open.contains(card.id.as_str());
    let framed = board.layout != Layout::Flow;
    let mut out: Vec<(Unit, Area)> = Vec::new();
    if framed {
        for group in groups_of(board) {
            if let Some(area) = frame_of(board.cards.iter().filter(there).filter(|one| one.group == group)) {
                out.push((Unit::Group(group), area));
            }
        }
    }
    out.extend(board.cards.iter().filter(there).filter(|one| !framed || one.group.is_empty()).map(|one| (Unit::Card(one.id.clone()), area_of(one))));
    out
}

fn shift(board: &mut Board, unit: &Unit, by: f64) {
    for card in &mut board.cards {
        let mine = match unit {
            Unit::Group(name) => card.group == *name,
            Unit::Card(id) => card.id == *id,
        };
        if mine {
            card.y += by;
        }
    }
}

/// Give new cards a place, and those that came into another group.
pub fn place(board: &mut Board, ids: &[String]) {
    let mut open: HashSet<&str> = ids.iter().map(String::as_str).collect();
    for id in ids {
        let Some(card) = board.card(id).cloned() else { continue };
        let high = height_of(&card);
        let placed: Vec<&Card> = board.cards.iter().filter(|one| !open.contains(one.id.as_str())).collect();
        let mates: Vec<Area> = placed.iter().filter(|one| !card.group.is_empty() && one.group == card.group).map(|one| area_of(one)).collect();
        let framed = board.layout != Layout::Flow;
        // What stands in the way: every other card, and the frames of the other groups.
        let mut others: Vec<Area> = placed.iter().filter(|one| !framed || one.group.is_empty()).map(|one| area_of(one)).collect();
        if framed {
            for group in groups_of(board).iter().filter(|one| **one != card.group) {
                others.extend(frame_of(placed.iter().copied().filter(|one| one.group == *group)));
            }
        }
        let friend = board
            .threads
            .iter()
            .filter(|one| one.from == *id || one.to == *id)
            .map(|one| if one.from == *id { &one.to } else { &one.from })
            .find_map(|other| placed.iter().find(|one| one.id == *other).map(|one| (area_of(one), board.threads.iter().any(|one| one.to == *other && one.from == *id && one.how != How::LeadsTo))));
        let (x, y) = if framed && !mates.is_empty() {
            in_group(&mates, board.layout, high, room_in(board, &card.group))
        } else if !card.group.is_empty() && framed {
            // A new group begins beside the others, or in a row under them.
            let all = others.iter().copied().reduce(|one, two| one.with(&two));
            match all {
                None => (EDGE, HEAD),
                Some(all) => beside_all(&others, &all, high),
            }
        } else if let Some((friend, before)) = friend {
            near(&friend, before, high, &others)
        } else {
            let loose: Vec<Area> = placed.iter().filter(|one| one.group.is_empty()).map(|one| area_of(one)).collect();
            match (loose.is_empty(), others.iter().copied().reduce(|one, two| one.with(&two))) {
                (_, None) => (0.0, 0.0),
                (true, Some(all)) => (all.x, all.low() + APART),
                (false, Some(_)) => {
                    let (x, y) = in_group(&loose, Layout::Clusters, high, room_in(board, ""));
                    let spot = Area { x, y, w: WIDE, h: high };
                    if others.iter().any(|one| one.meets(&spot, GAP - 1.0)) { near(&loose[loose.len() - 1], false, high, &others) } else { (x, y) }
                }
            }
        };
        if let Some(slot) = board.cards.iter_mut().find(|one| one.id == *id) {
            (slot.x, slot.y) = (x, y);
        }
        open.remove(id.as_str());
        if framed && !card.group.is_empty() {
            make_room(board, &Unit::Group(card.group.clone()), &open);
        }
    }
}

// How far apart the columns of a group stand.
fn room_in(board: &Board, group: &str) -> f64 {
    let mine = |id: &str| board.card(id).is_some_and(|one| one.group == group);
    let words = board.threads.iter().any(|one| (one.how != How::Relates || !one.label.is_empty()) && mine(&one.from) && mine(&one.to));
    if words { WORDS } else { GAP }
}

// The next place in a patch of cards: the column that ends highest, or a new one while the patch is narrow.
fn in_group(mates: &[Area], layout: Layout, high: f64, room: f64) -> (f64, f64) {
    let left = mates.iter().map(|one| one.x).fold(f64::INFINITY, f64::min);
    let top = mates.iter().map(|one| one.y).fold(f64::INFINITY, f64::min);
    let right = mates.iter().map(Area::right).fold(f64::NEG_INFINITY, f64::max);
    // Columns that are there already keep their distance.
    let second = mates.iter().map(|one| one.x - left).filter(|far| *far > WIDE).fold(f64::INFINITY, f64::min);
    let step = if second <= WIDE + WORDS { second } else { WIDE + room };
    let there = (((right - left + step - WIDE) / step).round() as usize).max(1);
    let wanted = if layout == Layout::Columns { 1 } else { columns_for(mates.len() + 1) };
    (0..there.max(wanted))
        .map(|n| {
            let x = left + n as f64 * step;
            let column = Area { x, y: f64::NEG_INFINITY, w: WIDE, h: f64::INFINITY };
            let y = mates.iter().filter(|one| one.x < column.right() && column.x < one.right()).map(|one| one.low() + GAP).fold(top, f64::max);
            (x, y)
        })
        .min_by(|one, two| (one.1 + high).total_cmp(&(two.1 + high)).then(one.0.total_cmp(&two.0)))
        .unwrap_or((left, top))
}

fn columns_for(cards: usize) -> usize {
    match cards {
        0..=2 => 1,
        3..=6 => 2,
        7..=14 => 3,
        _ => 4,
    }
}

// Beside everything while the row is not too long, else in a new row under it.
fn beside_all(others: &[Area], all: &Area, high: f64) -> (f64, f64) {
    let last_row = others.iter().map(|one| one.y).fold(f64::NEG_INFINITY, f64::max);
    let row: Vec<&Area> = others.iter().filter(|one| one.low() > last_row).collect();
    let end = row.iter().map(|one| one.right()).fold(f64::NEG_INFINITY, f64::max);
    let top = row.iter().map(|one| one.y).fold(f64::INFINITY, f64::min);
    let spot = Area { x: end + APART, y: top, w: WIDE + 2.0 * EDGE, h: high + HEAD + EDGE };
    if spot.right() - all.x <= ROW && !others.iter().any(|one| one.meets(&spot, GAP)) {
        (spot.x + EDGE, spot.y + HEAD)
    } else {
        (all.x + EDGE, all.low() + APART + HEAD)
    }
}

// The nearest free place around a card. A cause or a proof goes to the left of what it speaks for.
fn near(friend: &Area, before: bool, high: f64, others: &[Area]) -> (f64, f64) {
    let away = WIDE + 90.0;
    let side = if before { -1.0 } else { 1.0 };
    for ring in 0..40 {
        let down = f64::from(ring) * 40.0;
        for (x, y) in [
            (friend.x + side * away, friend.y + down),
            (friend.x + side * away, friend.y - down),
            (friend.x, friend.low() + APART + down),
            (friend.x - side * away, friend.y + down),
            (friend.x - side * away, friend.y - down),
            (friend.x, friend.y - APART - high - down),
        ] {
            let spot = Area { x, y, w: WIDE, h: high };
            if !others.iter().any(|one| one.meets(&spot, GAP - 1.0)) {
                return (x, y);
            }
        }
    }
    let low = others.iter().map(Area::low).fold(friend.low(), f64::max);
    (friend.x, low + APART)
}

// A group that grew pushes what it now lies over down, and that pushes on. The highest goes first, so they
// keep their order.
fn make_room(board: &mut Board, grown: &Unit, open: &HashSet<&str>) {
    let mut rest: Vec<(Unit, Area)> = units(board, open);
    let Some(at) = rest.iter().position(|(unit, _)| unit == grown) else { return };
    let mut firm: Vec<Area> = vec![rest.swap_remove(at).1];
    loop {
        let met = rest
            .iter()
            .enumerate()
            .filter(|(_, (_, area))| firm.iter().any(|one| one.meets(area, GAP - 1.0)))
            .min_by(|(_, one), (_, two)| one.1.y.total_cmp(&two.1.y))
            .map(|(n, _)| n);
        let Some(n) = met else { return };
        let (unit, mut area) = rest.swap_remove(n);
        let from = area.y;
        while let Some(one) = firm.iter().find(|one| one.meets(&area, GAP - 1.0)) {
            area.y = one.low() + GAP + 10.0;
        }
        shift(board, &unit, area.y - from);
        firm.push(area);
    }
}

/// Cards the user put down on top of others go to the nearest free place, and the group they came into
/// makes the room it now needs.
pub fn settle(board: &mut Board, ids: &[String]) {
    let (mine, others): (Vec<&Card>, Vec<&Card>) = board.cards.iter().partition(|one| ids.contains(&one.id));
    let mine: Vec<Area> = mine.into_iter().map(area_of).collect();
    let others: Vec<Area> = others.into_iter().map(area_of).collect();
    let free = |x: f64, y: f64| !mine.iter().any(|one| others.iter().any(|two| Area { x: one.x + x, y: one.y + y, ..*one }.meets(two, 8.0)));
    let around = (0..80).flat_map(|ring| {
        let far = f64::from(ring) * 8.0;
        [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)].map(|(x, y)| (x * far, y * far))
    });
    if let Some((x, y)) = around.into_iter().find(|(x, y)| free(*x, *y)) {
        for card in board.cards.iter_mut().filter(|one| ids.contains(&one.id)) {
            (card.x, card.y) = (card.x + x, card.y + y);
        }
    }
    let grown = board.cards.iter().find(|one| ids.contains(&one.id)).map(|one| one.group.clone()).unwrap_or_default();
    if board.layout != Layout::Flow && !grown.is_empty() {
        make_room(board, &Unit::Group(grown), &HashSet::new());
    }
}

/// Lay everything out again. With `all`, also what the user put somewhere by hand; the model leaves that
/// where it is.
pub fn tidy(board: &mut Board, layout: Layout, all: bool) {
    board.layout = layout;
    let kept: Vec<Card> = if all { Vec::new() } else { board.cards.iter().filter(|one| one.held).cloned().collect() };
    if layout == Layout::Flow { flow(board) } else { patches(board, layout) }
    for card in &mut board.cards {
        card.held = false;
    }
    if kept.is_empty() {
        return;
    }
    // Those keep their place, and all the others go beside them when they would lie on one.
    for old in &kept {
        if let Some(card) = board.cards.iter_mut().find(|one| one.id == old.id) {
            (card.x, card.y, card.held) = (old.x, old.y, true);
        }
    }
    let free = Board { cards: board.cards.iter().filter(|one| !one.held).cloned().collect(), layout, ..Board::default() };
    let laid: Vec<Area> = units(&free, &HashSet::new()).into_iter().map(|(_, area)| area).collect();
    let whole = |all: &[Area]| all.iter().copied().reduce(|one, two| one.with(&two));
    let fixed: Vec<Area> = kept.iter().map(area_of).collect();
    if let (Some(mine), Some(theirs)) = (whole(&laid), whole(&fixed)) {
        if laid.iter().any(|one| fixed.iter().any(|two| one.meets(two, GAP - 1.0))) {
            let (x, y) = (theirs.right() + APART - mine.x, theirs.y - mine.y);
            for card in board.cards.iter_mut().filter(|one| !one.held) {
                (card.x, card.y) = (card.x + x, card.y + y);
            }
        }
    }
}

fn patches(board: &mut Board, layout: Layout) {
    let groups = groups_of(board);
    let (mut x, mut y, mut row) = (0.0f64, 0.0f64, 0.0f64);
    for group in groups.iter().map(String::as_str).chain([""]) {
        let mut cards: Vec<usize> = (0..board.cards.len()).filter(|n| board.cards[*n].group == group).collect();
        if cards.is_empty() {
            continue;
        }
        // What is ruled out goes to the end of its group, and what the user likes best to the top.
        cards.sort_by_key(|n| match board.cards[*n].mark {
            super::Mark::Favourite => 0,
            super::Mark::None => 1,
            super::Mark::Later => 2,
            super::Mark::Out => 3,
        });
        let framed = !group.is_empty();
        let columns = if layout == Layout::Columns && framed { 1 } else { columns_for(cards.len()) };
        let room = room_in(board, group);
        let mut ends = vec![0.0f64; columns];
        let mut spots = Vec::new();
        for n in &cards {
            let at = (0..columns).min_by(|one, two| ends[*one].total_cmp(&ends[*two])).unwrap_or(0);
            spots.push((at as f64 * (WIDE + room), ends[at]));
            ends[at] += height_of(&board.cards[*n]) + GAP;
        }
        let used = ends.iter().filter(|end| **end > 0.0).count().max(1);
        let (edge, head) = if framed { (EDGE, HEAD) } else { (0.0, 0.0) };
        let wide = used as f64 * (WIDE + room) - room + 2.0 * edge;
        let high = ends.iter().copied().fold(0.0, f64::max) - GAP + head + edge;
        let new_row = x > 0.0 && (layout != Layout::Columns && x + wide > ROW || !framed);
        if new_row {
            (x, y, row) = (0.0, y + row + APART, 0.0);
        }
        for (n, spot) in cards.iter().zip(spots) {
            (board.cards[*n].x, board.cards[*n].y) = (x + edge + spot.0, y + head + spot.1);
        }
        x += wide + APART;
        row = row.max(high);
    }
}

// Each card stands one step to the right of the last one that points to it.
fn flow(board: &mut Board) {
    let ids: Vec<String> = board.cards.iter().map(|one| one.id.clone()).collect();
    let at: HashMap<&str, usize> = ids.iter().enumerate().map(|(n, id)| (id.as_str(), n)).collect();
    let ends: Vec<(usize, usize)> = board.threads.iter().filter_map(|one| Some((*at.get(one.from.as_str())?, *at.get(one.to.as_str())?))).collect();
    let mut step = vec![0usize; ids.len()];
    // A circle ends after as many rounds as there are cards.
    for _ in 0..ids.len() {
        let mut moved = false;
        for (from, to) in &ends {
            if step[*to] < step[*from] + 1 && step[*from] + 1 < ids.len() {
                step[*to] = step[*from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let joined: HashSet<usize> = ends.iter().flat_map(|(from, to)| [*from, *to]).collect();
    // One that leads into the chain stands right before the card it leads to, not at the very beginning.
    for n in 0..ids.len() {
        if !ends.iter().any(|(_, to)| *to == n) {
            if let Some(next) = ends.iter().filter(|(from, _)| *from == n).map(|(_, to)| step[*to]).min() {
                step[n] = next.saturating_sub(1);
            }
        }
    }
    let mut columns: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for n in (0..ids.len()).filter(|n| joined.contains(n)) {
        columns.entry(step[n]).or_default().push(n);
    }
    // Every column is ordered by where its neighbours in the one before stand.
    let mut middle = vec![0.0f64; ids.len()];
    let mut low = 0.0f64;
    for (nth, (_, mut cards)) in columns.into_iter().enumerate() {
        let wish = |n: usize, middle: &[f64]| {
            let before: Vec<f64> = ends.iter().filter(|(_, to)| *to == n).map(|(from, _)| middle[*from]).collect();
            if before.is_empty() { None } else { Some(before.iter().sum::<f64>() / before.len() as f64) }
        };
        cards.sort_by(|one, two| wish(*one, &middle).unwrap_or(f64::MAX).total_cmp(&wish(*two, &middle).unwrap_or(f64::MAX)));
        let mut y = f64::NEG_INFINITY;
        for n in cards {
            let high = height_of(&board.cards[n]);
            let top = wish(n, &middle).map_or(0.0, |middle| middle - high / 2.0).max(y);
            (board.cards[n].x, board.cards[n].y) = (nth as f64 * (WIDE + 110.0), top);
            middle[n] = top + high / 2.0;
            y = top + high + GAP * 1.5;
            low = low.max(top + high);
        }
    }
    // Those without a thread stand in rows under it, the questions first.
    let mut loose: Vec<usize> = (0..ids.len()).filter(|n| !joined.contains(n)).collect();
    loose.sort_by_key(|n| board.cards[*n].kind != Kind::Question);
    let top = if joined.is_empty() { 0.0 } else { low + APART };
    let mut ends = [top; 5];
    for n in loose {
        let at = (0..ends.len()).min_by(|one, two| ends[*one].total_cmp(&ends[*two])).unwrap_or(0);
        (board.cards[n].x, board.cards[n].y) = (at as f64 * (WIDE + GAP), ends[at]);
        ends[at] += height_of(&board.cards[n]) + GAP;
    }
}

/// How far the cards of another board are moved to stand beside those of this one.
pub fn beside(board: &Board, other: &Board) -> (f64, f64) {
    let whole = |board: &Board| units(board, &HashSet::new()).into_iter().map(|(_, area)| area).reduce(|one, two| one.with(&two));
    match (whole(board), whole(other)) {
        (Some(mine), Some(theirs)) => (mine.right() + APART * 2.0 - theirs.x, mine.y - theirs.y),
        _ => (0.0, 0.0),
    }
}

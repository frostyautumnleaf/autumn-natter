//! Putting the element list and the picture together when the places in the list are off.
//!
//! Two cases need it. GTK 4 adds up the places of its parts without their inner edges, so a button
//! can be told 25 units beside where it is. And GNOME tells no program where a window lies, so all
//! places of a window are off by the same amount. In both, the words of the list are found again in
//! the picture by reading it, and whole groups are moved to where their words are: everything in
//! one group is off by the same amount, because the same edges are missing.

use super::element::{Element, Role};
use super::geometry::Rect;
use super::ocr::Line;

/// How far apart a word of the list and the same word in the picture may be inside one window.
const REACH: f64 = 130.0;

/// Lines are read with a little of what is around them.
const MARGIN: f64 = 10.0;

/// Letters only, small: what stays when one of two readings has a comma more.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether the words stand in the text, whatever their case and what is between them. A number is a
/// whole one: "Ship 31" is not in "Ship 316".
pub fn holds(text: &str, words: &str) -> bool {
    let asked = plain(words);
    let (Some(first), Some(last)) = (asked.chars().next(), asked.chars().next_back()) else { return false };
    if !first.is_ascii_digit() && !last.is_ascii_digit() {
        return plain(text).contains(&asked);
    }
    // Where each letter was, to see what stands beside the place.
    let all: Vec<char> = text.chars().collect();
    let kept: Vec<(usize, char)> = all.iter().enumerate().filter(|(_, c)| c.is_alphanumeric()).flat_map(|(n, c)| c.to_lowercase().map(move |c| (n, c))).collect();
    let asked: Vec<char> = asked.chars().collect();
    let digit = |at: Option<usize>| at.and_then(|at| all.get(at)).is_some_and(char::is_ascii_digit);
    kept.windows(asked.len()).any(|part| {
        part.iter().map(|(_, c)| c).eq(asked.iter())
            && !(first.is_ascii_digit() && digit(part[0].0.checked_sub(1)))
            && !(last.is_ascii_digit() && digit(Some(part[asked.len() - 1].0 + 1)))
    })
}

/// How alike two texts are, 0 to 1: the share of letters that need no change.
pub fn alike(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().take(200).collect(), b.chars().take(200).collect());
    let most = a.len().max(b.len());
    if most == 0 {
        return 1.0;
    }
    if a.len().abs_diff(b.len()) * 2 > most {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let same = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = same.min(before + 1).min(row[j] + 1);
        }
    }
    1.0 - row[b.len()] as f64 / most as f64
}

/// The same words, read a little wrong from a picture: "Snip 42" is "Ship 42", never "Ship 43".
pub fn misread(read: &str, words: &str) -> bool {
    let (read, words) = (plain(read), plain(words));
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    words.chars().count() >= 5 && digits(&read) == digits(&words) && alike(&read, &words) >= 0.8
}

/// A word of the list that was found in the picture: how far it has to be moved.
#[derive(Clone, Copy, Debug)]
struct Find {
    element: usize,
    dx: f64,
    dy: f64,
    /// Where the element is much wider than its words, as the row of a list is, they can stand
    /// anywhere in it: how far it has to be moved at least and at most, so that they are in it.
    loose: Option<(f64, f64)>,
}

/// Every place where the words of the list stand in the picture, for each element that has some.
fn hits(elements: &[Element], lines: &[Line], shortest: usize) -> Vec<Vec<Find>> {
    let read: Vec<(String, &Line)> = lines.iter().map(|l| (plain(&l.text), l)).filter(|(t, _)| t.len() >= shortest).collect();
    let mut found = Vec::new();
    for (at, element) in elements.iter().enumerate() {
        // Containers are named for something else than what is written at their place.
        if element.role.holds() || element.role.drawn() || element.role.takes_text() || element.at.is_empty() || element.hidden {
            continue;
        }
        // The name of these stands beside them, not in them.
        let beside = matches!(element.role, Role::Choice | Role::Checkbox | Role::Radio | Role::Switch | Role::Slider | Role::Progress)
            || (element.role == Role::Toggle && element.parent.is_some_and(|p| elements[p].role == Role::Choice));
        if beside {
            continue;
        }
        let name = plain(&element.name);
        if name.len() < shortest || name.len() > 80 {
            continue;
        }
        let (x, y) = element.at.middle();
        let hits: Vec<Find> = read
            .iter()
            .filter(|(text, _)| *text == name || (name.len() >= 5 && alike(text, &name) >= 0.85))
            .map(|(_, line)| {
                let (lx, ly) = line.at.middle();
                // A label can be wider than its words: then its words start at its left edge.
                let wide = element.at.w > line.at.w * 1.35;
                let dx = if wide && element.role == Role::Text { line.at.x + 3.0 - element.at.x } else { lx - x };
                let loose = (element.at.w > line.at.w * 1.35 && element.at.w > line.at.w + 24.0).then(|| (line.at.right() - element.at.right(), line.at.x - element.at.x));
                Find { element: at, dx, dy: ly - y, loose }
            })
            .collect();
        if !hits.is_empty() {
            found.push(hits);
        }
    }
    found
}

/// Which words of the list are near their place in the picture, and how far off they are.
fn finds(elements: &[Element], lines: &[Line], far: f64) -> Vec<Find> {
    let way = |f: &Find| f.dx.hypot(f.dy);
    hits(elements, lines, 2)
        .into_iter()
        .filter_map(|mut hits| {
            hits.retain(|f| f.dx.abs() <= far && f.dy.abs() <= far);
            hits.sort_by(|a, b| way(a).total_cmp(&way(b)));
            // A word that is there several times says nothing about which one this is, unless one is much nearer.
            (hits.len() == 1 || (hits.len() > 1 && way(&hits[0]) * 2.0 + 4.0 < way(&hits[1]))).then(|| hits[0])
        })
        .collect()
}

/// The way most of them go: (x, y, how many agree).
fn majority(finds: &[Find]) -> Option<(f64, f64, usize)> {
    let near = |a: &Find, b: &Find| (a.dx - b.dx).abs() <= 5.0 && (a.dy - b.dy).abs() <= 5.0;
    let best = finds.iter().max_by_key(|a| finds.iter().filter(|b| near(a, b)).count())?;
    let group: Vec<&Find> = finds.iter().filter(|b| near(best, b)).collect();
    let middle = |mut all: Vec<f64>| {
        all.sort_by(f64::total_cmp);
        all[all.len() / 2]
    };
    Some((middle(group.iter().map(|f| f.dx).collect()), middle(group.iter().map(|f| f.dy).collect()), group.len()))
}

/// Where a window lies whose place nobody tells: how far its elements have to be moved. Every place
/// where one of its words stands is a vote ("File" is in many windows, all of "File, Edit, 7, 8" at
/// their distances only in one). None: too few agree, or another place has nearly as many.
pub fn whereabouts(elements: &[Element], lines: &[Line]) -> Option<(f64, f64)> {
    let mut all = hits(elements, lines, 1);
    // Rare words first: from them come the places that are counted.
    all.sort_by_key(Vec::len);
    let word = |find: &Find| if plain(&elements[find.element].name).chars().count() < 2 { 0.5 } else { 1.0 };
    // The words of a row mostly begin at its left edge. But a guess made from that only counts where
    // nothing better is known; for a place that others found a row speaks as soon as its words are in it.
    for find in all.iter_mut().flatten() {
        find.dx = find.loose.map_or(find.dx, |(_, most)| most);
    }
    let near = |a: &Find, b: &Find| {
        let across = b.loose.map_or((a.dx - b.dx).abs() <= 5.0, |(least, most)| (least - MARGIN..=most + MARGIN).contains(&a.dx));
        across && (a.dy - b.dy).abs() <= 5.0
    };
    let votes = |at: &Find| -> f64 { all.iter().filter_map(|hits| hits.iter().find(|b| near(at, b))).map(word).sum() };
    let places: Vec<(Find, f64)> = all.iter().flatten().take(500).map(|find| (*find, votes(find))).collect();
    let (best, most) = places.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let second = places.iter().filter(|(p, _)| (p.dx - best.dx).abs() > 12.0 || (p.dy - best.dy).abs() > 12.0).map(|p| p.1).fold(0.0, f64::max);
    let enough = most >= 3.0 || (most >= 2.0 && most >= all.len() as f64);
    let mut agree: Vec<Find> = all.iter().filter_map(|hits| hits.iter().find(|b| near(&best, b))).copied().collect();
    if agree.iter().any(|find| find.loose.is_none()) {
        agree.retain(|find| find.loose.is_none());
    }
    let (dx, dy, _) = majority(&agree)?;
    (enough && most >= second * 1.35 + 0.6).then_some((dx, dy))
}

/// Move every group of a window to where its words are. Gives how far each element was moved.
pub fn straighten(elements: &mut [Element], lines: &[Line]) -> Vec<(f64, f64)> {
    let count = elements.len();
    let mut moved = vec![(0.0, 0.0); count];
    if count == 0 {
        return moved;
    }
    let finds = finds(elements, lines, REACH);
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut tops = Vec::new();
    for (at, element) in elements.iter().enumerate() {
        match element.parent {
            Some(parent) if parent < count => children[parent].push(at),
            _ => tops.push(at),
        }
    }
    // The finds of every group, itself not counted: from the leaves up.
    let mut below: Vec<Vec<Find>> = vec![Vec::new(); count];
    for at in (0..count).rev() {
        if let Some(parent) = elements[at].parent.filter(|p| *p < at) {
            let mut up = below[at].clone();
            up.extend(finds.iter().filter(|f| f.element == at));
            below[parent].extend(up);
        }
    }
    let of = |at: usize, below: &[Vec<Find>]| -> Vec<Find> {
        let mut all = below[at].clone();
        all.extend(finds.iter().filter(|f| f.element == at));
        all
    };
    // From the window down: what a whole group agrees on is the edge missing above it.
    let mut open: Vec<(usize, (f64, f64))> = Vec::new();
    let start = {
        let all: Vec<Find> = tops.iter().flat_map(|t| of(*t, &below)).collect();
        agreed(&all, (0.0, 0.0)).unwrap_or((0.0, 0.0))
    };
    open.extend(tops.iter().map(|t| (*t, start)));
    while let Some((at, inherited)) = open.pop() {
        // This one's own words, else what lies in it.
        let own = finds.iter().find(|f| f.element == at);
        let shift = match own {
            Some(f) if below[at].is_empty() || elements[at].role.works() => (f.dx, f.dy),
            _ => inherited,
        };
        moved[at] = shift;
        let inner: Vec<Find> = below[at].clone();
        let next = agreed(&inner, shift).unwrap_or_else(|| inset(&elements[at], &children[at], elements, shift));
        for child in &children[at] {
            open.push((*child, next));
        }
    }
    for (element, (dx, dy)) in elements.iter_mut().zip(&moved) {
        if !element.at.is_empty() {
            element.at = element.at.shift(*dx, *dy);
        }
    }
    moved
}

/// How far down the rows of a list are drawn from where the program says they are: Chromium can leave
/// them where they were just before a scroll came to its end. None: they are in place, or too few of
/// them agree.
pub fn drift(rows: &[(&str, Rect)], lines: &[Line]) -> Option<f64> {
    let read: Vec<(String, &Line)> = lines.iter().map(|l| (plain(&l.text), l)).collect();
    let ways = |(name, at): &(&str, Rect)| -> Vec<f64> {
        let name = plain(name);
        let there = |l: &Line| (at.x - 6.0..=at.right()).contains(&l.at.x);
        read.iter().filter(|(text, l)| text.chars().count() >= 2 && *text == name && there(l)).map(|(_, l)| l.at.middle().1 - at.middle().1).collect()
    };
    let found: Vec<Vec<f64>> = rows.iter().map(ways).filter(|ways| !ways.is_empty()).collect();
    let agree = |way: f64| -> Vec<f64> { found.iter().filter_map(|ways| ways.iter().copied().find(|other| (other - way).abs() <= 4.0)).collect() };
    let mut best = found.iter().flatten().map(|way| agree(*way)).max_by_key(Vec::len)?;
    best.sort_by(f64::total_cmp);
    let way = best[best.len() / 2];
    (best.len() >= 2 && best.len() * 3 >= found.len() * 2 && way.abs() > 4.0).then_some(way)
}

/// Whether the picture shows these words at this place. None: nothing readable is there.
pub fn stands(name: &str, at: &Rect, lines: &[Line]) -> Option<bool> {
    let name = plain(name);
    let here: Vec<String> = lines.iter().filter(|l| at.has(l.at.middle().0.clamp(at.x, at.right()), l.at.middle().1) && l.at.cut(at).is_some()).map(|l| plain(&l.text)).filter(|text| text.chars().count() >= 2).collect();
    if here.is_empty() || name.is_empty() {
        return None;
    }
    Some(here.iter().any(|text| *text == name || text.contains(&name) || name.contains(text.as_str())))
}

/// Most of a group go the same way, and not back: edges only add.
fn agreed(finds: &[Find], least: (f64, f64)) -> Option<(f64, f64)> {
    let (dx, dy, agree) = majority(finds)?;
    let clear = agree * 3 >= finds.len() * 2;
    (clear && dx >= least.0 - 4.0 && dy >= least.1 - 4.0).then_some((dx, dy))
}

/// Nothing of this group was read: when what lies in it is a little smaller and starts at its
/// corner, the missing edge is most likely half of the difference.
fn inset(element: &Element, children: &[usize], all: &[Element], shift: (f64, f64)) -> (f64, f64) {
    let around = children.iter().map(|c| all[*c].at).filter(|r| !r.is_empty()).fold(Rect::default(), |a, b| a.join(&b));
    if around.is_empty() || element.at.is_empty() {
        return shift;
    }
    let half = |outer: f64, start: f64, inner: f64| {
        let free = outer - inner;
        if start.abs() < 1.0 && free > 1.0 && free <= 60.0 {
            free / 2.0
        } else {
            0.0
        }
    };
    (
        shift.0 + half(element.at.w, around.x - element.at.x, around.w),
        shift.1 + half(element.at.h, around.y - element.at.y, around.h),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(parent: Option<usize>, role: Role, name: &str, at: [f64; 4]) -> Element {
        Element { parent, role, name: name.into(), at: Rect::new(at[0], at[1], at[2], at[3]), ..Element::default() }
    }
    fn line(text: &str, at: [f64; 4]) -> Line {
        Line { text: text.into(), sure: 1.0, at: Rect::new(at[0], at[1], at[2], at[3]) }
    }

    #[test]
    fn a_row_stands_where_its_own_words_are_read() {
        let at = Rect::new(381.0, 507.0, 285.0, 18.0);
        // The list says 42 is here, and the picture has gone on by more than a whole list.
        assert_eq!(stands("Ship 42", &at, &[line("Ship 38", [381.0, 508.0, 52.0, 16.0])]), Some(false));
        assert_eq!(stands("Ship 42", &at, &[line("Ship 42", [381.0, 508.0, 52.0, 16.0]), line("Ship 41", [381.0, 491.0, 52.0, 16.0])]), Some(true));
        assert_eq!(stands("Ship 42", &at, &[line("Ship 41", [381.0, 480.0, 52.0, 16.0])]), None);
    }

    #[test]
    fn wide_rows_confirm_a_place_and_do_not_outvote_it() {
        // A window of GTK 3 with a table: every row is as wide as the window.
        let mut all = vec![element(None, Role::Menu, "Tools", [0.0, 0.0, 54.0, 27.0]), element(None, Role::Button, "Book", [106.0, 104.0, 70.0, 34.0]), element(None, Role::Button, "Refund", [184.0, 104.0, 84.0, 34.0])];
        let mut words = vec![line("Tools", [650.0, 5.0, 36.0, 17.0]), line("Book", [763.0, 113.0, 36.0, 16.0]), line("Refund", [841.0, 113.0, 50.0, 16.0])];
        for n in 1..=6 {
            let y = 122.0 + 25.0 * f64::from(n);
            all.push(element(None, Role::Cell, &format!("Ship {n}"), [2.0, y, 636.0, 23.0]));
            words.push(line(&format!("Ship {n}"), [635.0, y + 4.0, 51.0, 15.0]));
        }
        let (x, y) = whereabouts(&all, &words).unwrap();
        assert!((x - 640.0).abs() <= 2.0 && y.abs() <= 2.0, "{x} {y}");
        // Rows alone: their words begin near their left edge.
        let (x, y) = whereabouts(&all[3..], &words[3..]).unwrap();
        assert!((x - 640.0).abs() <= 9.0 && y.abs() <= 2.0, "{x} {y}");
    }

    #[test]
    fn a_letter_read_wrong_is_forgiven_and_a_digit_is_not() {
        assert!(misread("Snip 42", "Ship 42") && misread("Overniqht", "overnight"));
        assert!(!misread("Ship 43", "Ship 42") && !misread("Sent", "Send") && !misread("Open file", "Save file"));
    }

    #[test]
    fn a_list_that_was_scrolled_is_found_where_it_is_drawn() {
        let names: Vec<String> = (38..46).map(|n| format!("Ship {n}")).collect();
        let row = |n: usize, off: f64| Rect::new(397.0, 414.0 + n as f64 * 17.0 + off, 285.0, 18.0);
        let rows: Vec<(&str, Rect)> = names.iter().enumerate().map(|(n, name)| (name.as_str(), row(n, 0.0))).collect();
        let drawn = |off: f64| -> Vec<Line> { names.iter().enumerate().map(|(n, name)| Line { text: name.clone(), sure: 1.0, at: Rect::new(398.0, row(n, off).y + 2.0, 52.0, 14.0) }).collect() };
        assert_eq!(drift(&rows, &drawn(-15.0)), Some(-15.0));
        assert_eq!(drift(&rows, &drawn(1.0)), None);
        // One word that is somewhere else too proves nothing.
        assert_eq!(drift(&rows[..1], &drawn(-15.0)), None);
        assert_eq!(drift(&rows, &[]), None);
    }

    #[test]
    fn words_are_found_with_their_whole_numbers() {
        assert!(holds("• Ship 31", "ship 31") && holds("Ship 31 6 items", "Ship 31") && holds("Zeile 5, Spalte 3", "zeile 5"));
        assert!(!holds("Ship 316", "Ship 31") && !holds("231 ships", "31 ships") && !holds("anything", " ·"));
        assert!(holds("Save as…", "save AS") && holds("Preferences", "refer"));
    }

    #[test]
    fn texts_are_compared_by_their_letters() {
        assert_eq!(plain("Save As…"), "saveas");
        assert!(alike("harbourform", "harbourforn") > 0.85);
        assert!(alike("cancel", "ok") < 0.3);
    }

    /// The dialog of zenity with GTK 4.24, as it tells its places and as it is drawn.
    #[test]
    fn a_gtk4_dialog_is_put_where_it_is_drawn() {
        let mut all = vec![
            element(None, Role::Plain, "", [810.0, 375.0, 300.0, 330.0]),
            element(Some(0), Role::Plain, "", [810.0, 375.0, 300.0, 250.0]),
            element(Some(0), Role::Plain, "", [810.0, 625.0, 300.0, 80.0]),
            element(Some(1), Role::Text, "Harbour form", [810.0, 375.0, 252.0, 25.0]),
            element(Some(1), Role::Plain, "", [822.0, 462.0, 232.0, 114.0]),
            element(Some(4), Role::Text, "Name", [822.0, 462.0, 41.0, 34.0]),
            element(Some(4), Role::TextBox, "Name", [879.0, 462.0, 175.0, 34.0]),
            element(Some(4), Role::Text, "Secret", [822.0, 502.0, 45.0, 34.0]),
            element(Some(2), Role::Button, "Cancel", [810.0, 625.0, 120.0, 44.0]),
            element(Some(2), Role::Button, "OK", [942.0, 625.0, 120.0, 44.0]),
            element(Some(8), Role::Text, "Cancel", [810.0, 625.0, 80.0, 24.0]),
            element(Some(9), Role::Text, "OK", [942.0, 625.0, 80.0, 24.0]),
            element(Some(4), Role::Text, "Colour", [822.0, 542.0, 47.0, 34.0]),
            element(Some(4), Role::Choice, "Colour", [879.0, 542.0, 175.0, 34.0]),
            element(Some(13), Role::Toggle, "Colour", [879.0, 542.0, 175.0, 34.0]),
            element(Some(14), Role::Text, "red", [879.0, 542.0, 24.0, 24.0]),
        ];
        let lines = [
            line("Harbour form", [890.0, 408.0, 138.0, 22.0]),
            line("Name", [845.0, 503.0, 45.0, 18.0]),
            line("Secret", [845.0, 543.0, 49.0, 18.0]),
            line("Cancel", [865.0, 650.0, 56.0, 18.0]),
            line("OK", [1013.0, 650.0, 25.0, 18.0]),
            line("Colour", [845.0, 583.0, 49.0, 18.0]),
            line("red", [912.0, 583.0, 26.0, 18.0]),
        ];
        straighten(&mut all, &lines);
        let near = |at: &Rect, x: f64, y: f64| (at.x - x).abs() <= 4.0 && (at.y - y).abs() <= 4.0;
        assert!(near(&all[8].at, 834.0, 637.0), "Cancel {:?}", all[8].at);
        assert!(near(&all[9].at, 966.0, 637.0), "OK {:?}", all[9].at);
        // The text box has no words in the picture; the labels beside it do.
        assert!(near(&all[6].at, 904.0, 495.0), "box {:?}", all[6].at);
        // A choice is called like the label beside it, which is not its own word.
        assert!((all[13].at.x - 904.0).abs() < 12.0 && (all[13].at.y - 575.0).abs() < 6.0, "choice {:?}", all[13].at);
    }

    #[test]
    fn what_is_right_already_stays() {
        let mut all = vec![
            element(None, Role::Toolbar, "Main", [0.0, 0.0, 400.0, 40.0]),
            element(Some(0), Role::Button, "New", [10.0, 5.0, 60.0, 30.0]),
            element(Some(0), Role::Button, "Open", [80.0, 5.0, 60.0, 30.0]),
        ];
        let before = all.clone();
        straighten(&mut all, &[line("New", [28.0, 12.0, 30.0, 16.0]), line("Open", [98.0, 12.0, 34.0, 16.0])]);
        for (a, b) in all.iter().zip(&before) {
            assert!((a.at.x - b.at.x).abs() <= 6.0 && (a.at.y - b.at.y).abs() <= 3.0, "{a:?}");
        }
    }

    #[test]
    fn a_window_is_found_by_its_words() {
        let all = vec![
            element(None, Role::Button, "File", [0.0, 0.0, 40.0, 30.0]),
            element(None, Role::Button, "Edit", [40.0, 0.0, 40.0, 30.0]),
            element(None, Role::Button, "Help", [80.0, 0.0, 40.0, 30.0]),
            element(None, Role::Button, "Help", [80.0, 200.0, 40.0, 30.0]),
        ];
        let words = [line("File", [1005.0, 206.0, 30.0, 18.0]), line("Edit", [1045.0, 206.0, 30.0, 18.0]), line("Help", [1085.0, 206.0, 30.0, 18.0]), line("Other", [10.0, 6.0, 30.0, 18.0])];
        let (x, y) = whereabouts(&all, &words).unwrap();
        assert!((x - 1000.0).abs() < 6.0 && (y - 200.0).abs() < 6.0, "{x} {y}");
        assert!(whereabouts(&all, &[line("File", [5.0, 5.0, 30.0, 18.0])]).is_none());
    }

    #[test]
    fn a_window_is_found_although_its_words_are_in_other_windows_too() {
        let button = |name: &str, x: f64, y: f64| Element { name: name.into(), role: Role::Button, at: Rect::new(x, y, 40.0, 20.0), ..Element::default() };
        let line = |text: &str, x: f64, y: f64| Line { text: text.into(), sure: 1.0, at: Rect::new(x, y, 40.0, 20.0) };
        let calculator = [button("File", 0.0, 0.0), button("Edit", 50.0, 0.0), button("Help", 100.0, 0.0), button("7", 0.0, 40.0), button("8", 50.0, 40.0), button("9", 100.0, 40.0)];
        let editor = [line("File", 900.0, 10.0), line("Edit", 950.0, 10.0), line("View", 1000.0, 10.0), line("Help", 1050.0, 10.0)];
        let mut lines: Vec<Line> = editor.to_vec();
        for one in &calculator {
            lines.push(line(&one.name, one.at.x + 300.0, one.at.y + 200.0));
        }
        assert_eq!(whereabouts(&calculator, &lines), Some((300.0, 200.0)));
        // Two of the same: nobody can tell which one is meant.
        for one in &calculator {
            lines.push(line(&one.name, one.at.x + 700.0, one.at.y + 500.0));
        }
        assert_eq!(whereabouts(&calculator, &lines), None);
    }
}

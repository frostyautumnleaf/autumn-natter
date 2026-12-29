//! What the element list does not say: text that is only in the picture.
//!
//! Everything the list knows is painted over with the colour around it. What still has contrast
//! after that is worth reading: a chart, a drawn message, a window that tells nothing. The picture
//! is compared with the one before in small tiles, so after a step only what changed is read again.

use super::align::{alike, plain};
use super::geometry::Rect;
use super::ocr::{Line, Reader};
use super::picture::Picture;
use image::{Rgba, RgbaImage};
use std::collections::HashMap;

const TILE: u32 = 16;
/// Two shades this near are the same: a cursor's soft shadow is no news.
const SAME: i32 = 26;

/// What was read in a window, and how it looked.
#[derive(Default)]
pub struct Seen {
    area: Rect,
    marks: Vec<u64>,
    busy: Vec<bool>,
    /// How many looks in a row a tile was different: films and animations.
    moving: Vec<u8>,
    /// Changed, but not read yet: it moved like a film. It is read when it stands still.
    late: Vec<bool>,
    lines: Vec<Line>,
}

/// What is new in a picture, tile by tile.
struct News {
    changed: Vec<bool>,
    moving: Vec<u8>,
    late: Vec<bool>,
    read: Vec<bool>,
}

/// Whether the text at this place has to go, because the place looks different. A place that was busy
/// and is plain now has nothing left to read, but its old text goes. What looks as before keeps its
/// text, even if it is read again with what is around it: a reading depends on where it was cut out.
fn gone(at: &Rect, changed: &[bool], read: &[bool], busy: &[bool], was_busy: &[bool], across: u32, down: u32) -> bool {
    // The edge of a box close above or below a line is not the line.
    let core = Rect { y: at.y + at.h * 0.25, h: at.h * 0.5, ..*at };
    over(&core, across, down).any(|t| read[t] || changed[t] && (busy[t] || was_busy[t]))
}

/// How many tiles with something new in them touch a hidden one.
fn beside(changed: &[bool], busy: &[bool], hidden: &[bool], across: usize) -> usize {
    let is_hidden = |at: usize, x: isize, y: isize| {
        let (column, row) = ((at % across) as isize + x, (at / across) as isize + y);
        column >= 0 && row >= 0 && column < across as isize && hidden.get(row as usize * across + column as usize).copied().unwrap_or(false)
    };
    (0..changed.len()).filter(|at| changed[*at] && busy[*at] && [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(x, y)| is_hidden(*at, *x, *y))).count()
}

/// Compares the tiles with those of the look before. `hidden`: the model's own pointer or notes lie
/// over them, so nothing is known about them now and they count as they were.
fn compare(before: Option<&Seen>, marks: &mut [u64], busy: &mut [bool], hidden: &[bool], films: bool) -> News {
    let count = marks.len();
    let mut news = News { changed: vec![false; count], moving: vec![0; count], late: vec![false; count], read: vec![false; count] };
    for at in 0..count {
        let late = before.is_some_and(|b| b.late[at]);
        if hidden[at] {
            // Without a look before: different from everything that can come.
            (marks[at], busy[at]) = before.map_or((u64::MAX, false), |b| (b.marks[at], b.busy[at]));
            news.moving[at] = before.map_or(0, |b| b.moving[at]);
            news.late[at] = late;
            continue;
        }
        news.changed[at] = before.is_none_or(|b| b.marks[at] != marks[at]);
        news.moving[at] = before.filter(|_| news.changed[at]).map_or(0, |b| b.moving[at].saturating_add(1));
        let wanted = (news.changed[at] || late) && busy[at];
        news.read[at] = wanted && (films || news.moving[at] < FILM);
        news.late[at] = wanted && !news.read[at];
    }
    news
}

/// A place that changed so many looks in a row is a film: it is read only when somebody asks.
const FILM: u8 = 3;

#[derive(Default)]
pub struct Gaps {
    windows: HashMap<String, Seen>,
    /// Where pictures changed since somebody asked last, on the desktop. No films.
    news: Vec<Rect>,
    /// Something new was drawn right beside the model's pointer or notes: it may go on below them.
    veiled: bool,
}

impl Gaps {
    /// The texts in a picture, with their places on the desktop. `skip`: places to leave alone,
    /// because the list knows them or another window lies over them. `blind`: where the model's own
    /// pointer and notes are; what was read there before is still so. `films`: also read what keeps
    /// moving.
    pub fn read(&mut self, reader: &Reader, key: &str, picture: &Picture, skip: &[Rect], blind: &[Rect], films: bool) -> Result<Vec<Line>, String> {
        let mut image = picture.image.clone();
        for place in skip.iter().chain(blind) {
            cover(&mut image, &picture.pixels(place).grow(1.0));
        }
        let (across, down) = (image.width().div_ceil(TILE), image.height().div_ceil(TILE));
        let (mut marks, mut busy) = tiles(&image, across, down);
        let before = self.windows.get(key).filter(|seen| seen.area == picture.area && seen.marks.len() == marks.len());
        let mut hidden = vec![false; marks.len()];
        for place in blind {
            over(&picture.pixels(place).grow(2.0), across, down).for_each(|at| hidden[at] = true);
        }
        let News { changed, moving, late, read } = compare(before, &mut marks, &mut busy, &hidden, films);
        if before.is_some() && self.news.len() < 4000 {
            let place = |at: u32| Rect::new(f64::from(at % across * TILE), f64::from(at / across * TILE), f64::from(TILE), f64::from(TILE));
            self.news.extend((0..marks.len()).filter(|at| changed[*at] && moving[*at] < FILM).map(|at| picture.desktop(&place(at as u32))));
        }
        self.veiled |= beside(&changed, &busy, &hidden, across as usize) >= 2;
        let mut areas = patches(&read, &busy, across, down);
        if let Some(seen) = before {
            areas = with_whole_lines(areas, &seen.lines.iter().map(|l| picture.pixels(&l.at)).collect::<Vec<_>>());
        }
        let mut lines: Vec<Line> = Vec::new();
        let mut partly: Vec<Line> = Vec::new();
        if let Some(seen) = before {
            for line in &seen.lines {
                if !gone(&picture.pixels(&line.at), &changed, &read, &busy, &seen.busy, across, down) {
                    lines.push(line.clone());
                } else if over(&picture.pixels(&line.at), across, down).any(|t| hidden[t]) {
                    partly.push(line.clone());
                }
            }
        }
        if !areas.is_empty() {
            let new = reader.read(&image, &areas, picture.scale())?;
            let new: Vec<Line> = new.into_iter().map(|line| Line { at: picture.desktop(&line.at), ..line }).collect();
            // Of a line under the pointer only a piece can be read, or nothing: what it said before
            // counts, unless what is in sight of it says something else.
            let here = |new: &Line, old: &Line| new.at.share_in(&old.at.grow(4.0)) > 0.7;
            let still = |old: &Line| {
                let under: Vec<usize> = over(&picture.pixels(&old.at), across, down).collect();
                let mut pieces = new.iter().filter(|n| here(n, old)).peekable();
                !under.iter().any(|t| changed[*t]) || if pieces.peek().is_some() { pieces.any(|n| plain(&old.text).contains(&plain(&n.text))) } else { under.iter().filter(|t| hidden[**t]).count() * 3 > under.len() }
            };
            partly.retain(still);
            let new: Vec<Line> = new.iter().filter(|n| !partly.iter().any(|old| here(n, old))).cloned().chain(partly.iter().cloned()).collect();
            lines = together(lines, new);
        }
        lines.sort_by(|a, b| a.at.y.total_cmp(&b.at.y).then(a.at.x.total_cmp(&b.at.x)));
        self.windows.insert(key.to_string(), Seen { area: picture.area, marks, busy, moving, late, lines: lines.clone() });
        Ok(lines)
    }

    /// Whether something new may lie below the model's own pictures, since this was asked last.
    pub fn veiled(&mut self) -> bool {
        std::mem::take(&mut self.veiled)
    }

    /// The places that changed since this was asked last.
    pub fn news(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.news)
    }

    pub fn forget(&mut self, keep: &dyn Fn(&str) -> bool) {
        self.windows.retain(|key, _| keep(key));
    }
}

/// What is left of the texts when everything the list tells is taken away.
pub fn rest(lines: Vec<Line>, known: &[Rect], words: &[String]) -> Vec<Line> {
    let free = lines.into_iter().filter(|line| !known.iter().any(|k| line.at.share_in(k) > 0.7)).collect();
    paragraphs(without_line_numbers(unsaid(free, words)))
}

/// An editor counts its lines at the side: 1, 2, 3 … below each other are no news. Without a text
/// beside them they are something else: the choices of a list, the days of a calendar.
fn without_line_numbers(lines: Vec<Line>) -> Vec<Line> {
    let number = |l: &Line| l.text.trim().parse::<u32>().ok();
    let beside = |place: &Rect| lines.iter().any(|l| number(l).is_none() && l.at.x >= place.right() && l.at.x < place.right() + place.h * 12.0 && l.at.y < place.y + place.h * 0.6 && l.at.bottom() > place.y + place.h * 0.4);
    let numbers: Vec<(usize, u32, Rect)> = lines.iter().enumerate().filter_map(|(at, l)| number(l).map(|n| (at, n, l.at))).collect();
    let mut drop = vec![false; lines.len()];
    for (at, n, place) in &numbers {
        // Two others in the same column count on from it as evenly as it is far from them.
        let along = numbers.iter().filter(|(other, m, p)| {
            let (steps, way) = (f64::from(*m) - f64::from(*n), p.y - place.y);
            other != at && steps != 0.0 && (p.right() - place.right()).abs().min((p.x - place.x).abs()) < 6.0 && way / steps > place.h * 0.7 && way / steps < place.h * 3.0
        });
        let along: Vec<_> = along.collect();
        drop[*at] = along.len() >= 2 && (beside(place) || along.iter().any(|(_, _, p)| beside(p)));
    }
    let mut at = 0;
    lines.into_iter().filter(|_| {
        at += 1;
        !drop[at - 1]
    }).collect()
}

/// Leave out what the list says already, even if it says it for another place.
fn unsaid(lines: Vec<Line>, words: &[String]) -> Vec<Line> {
    let words: Vec<String> = words.iter().map(|w| plain(w)).filter(|w| w.len() >= 2).collect();
    lines
        .into_iter()
        .filter(|line| {
            let text = plain(&line.text);
            text.is_empty() || !words.iter().any(|w| *w == text || (text.len() >= 4 && (w.contains(&text) || (w.len() >= 4 && alike(w, &text) >= 0.86))))
        })
        .collect()
}

/// Paint a place in the colour around it.
fn cover(image: &mut RgbaImage, place: &Rect) {
    let whole = Rect::new(0.0, 0.0, f64::from(image.width()), f64::from(image.height()));
    let Some(at) = place.cut(&whole) else { return };
    let (x0, y0) = (at.x as u32, at.y as u32);
    let (x1, y1) = ((at.right().ceil() as u32).min(image.width()), (at.bottom().ceil() as u32).min(image.height()));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    // The commonest colour of the edge is what the thing lies on.
    let mut edge: HashMap<[u8; 3], u32> = HashMap::new();
    let mut count = |p: &Rgba<u8>| *edge.entry([p[0] & 0xf8, p[1] & 0xf8, p[2] & 0xf8]).or_default() += 1;
    for x in (x0..x1).step_by(2) {
        count(image.get_pixel(x, y0));
        count(image.get_pixel(x, y1 - 1));
    }
    for y in (y0..y1).step_by(2) {
        count(image.get_pixel(x0, y));
        count(image.get_pixel(x1 - 1, y));
    }
    let Some((colour, _)) = edge.into_iter().max_by_key(|(c, n)| (*n, *c)) else { return };
    let fill = Rgba([colour[0], colour[1], colour[2], 255]);
    for y in y0..y1 {
        for x in x0..x1 {
            image.put_pixel(x, y, fill);
        }
    }
}

/// For every tile: a mark that changes when the tile does, and whether something is drawn in it.
fn tiles(image: &RgbaImage, across: u32, down: u32) -> (Vec<u64>, Vec<bool>) {
    let mut marks = Vec::with_capacity((across * down) as usize);
    let mut busy = Vec::with_capacity(marks.capacity());
    let raw = image.as_raw();
    let line = image.width() as usize * 4;
    for ty in 0..down {
        for tx in 0..across {
            let (x0, x1) = ((tx * TILE) as usize, ((tx + 1) * TILE).min(image.width()) as usize);
            let (mut least, mut most, mut mark) = (i32::MAX, i32::MIN, 0xcbf2_9ce4_8422_2325u64);
            for y in ty * TILE..((ty + 1) * TILE).min(image.height()) {
                let row = &raw[y as usize * line + x0 * 4..y as usize * line + x1 * 4];
                for p in row.chunks_exact(4) {
                    let light = (i32::from(p[0]) * 299 + i32::from(p[1]) * 587 + i32::from(p[2]) * 114) / 1000;
                    least = least.min(light);
                    most = most.max(light);
                    mark = (mark ^ (light as u64 / 6)).wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
            marks.push(mark);
            busy.push(most - least > SAME);
        }
    }
    (marks, busy)
}

/// The marks of all tiles, to see whether a picture changed.
pub fn marks(image: &RgbaImage) -> Vec<u64> {
    tiles(image, image.width().div_ceil(TILE), image.height().div_ceil(TILE)).0
}

/// The tiles under a place.
fn over(at: &Rect, across: u32, down: u32) -> impl Iterator<Item = usize> {
    let tile = |v: f64, most: u32| (v.max(0.0) as u32 / TILE).min(most.saturating_sub(1));
    let (x0, x1, y0, y1) = (tile(at.x, across), tile(at.right(), across), tile(at.y, down), tile(at.bottom(), down));
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (y * across + x) as usize))
}

/// An area that cuts through a line that was read before takes all of it.
fn with_whole_lines(areas: Vec<Rect>, lines: &[Rect]) -> Vec<Rect> {
    let whole = |area: Rect| lines.iter().filter(|l| area.cut(l).is_some_and(|c| c.w > 2.0 && c.h > 2.0)).fold(area, |a, l| a.join(l));
    joined(areas.into_iter().map(whole).collect())
}

/// What was read before and what was read now. An area may still cut through a line: a piece of a
/// line never takes its place, but a longer one does.
fn together(mut kept: Vec<Line>, new: Vec<Line>) -> Vec<Line> {
    for line in new {
        if kept.iter().any(|old| line.at.share_in(&old.at) > 0.5 && old.at.share_in(&line.at) < 0.7) {
            continue;
        }
        kept.retain(|old| old.at.share_in(&line.at) < 0.7);
        kept.push(line);
    }
    kept
}

/// Tiles to read, joined to areas: each with the busy tiles beside it, so no word is cut in two.
fn patches(read: &[bool], busy: &[bool], across: u32, down: u32) -> Vec<Rect> {
    let (w, h) = (across as i32, down as i32);
    let mut held = vec![false; read.len()];
    let mut found: Vec<(Rect, u32)> = Vec::new();
    for start in 0..read.len() {
        if held[start] || !read[start] {
            continue;
        }
        let mut open = vec![start];
        held[start] = true;
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut count = 0;
        while let Some(at) = open.pop() {
            let (x, y) = (at as i32 % w, at as i32 / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            count += 1;
            // Two tiles to the side, one up and down: words of a line belong together.
            for (dx, dy) in [(-1, 0), (1, 0), (-2, 0), (2, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let next = (ny * w + nx) as usize;
                // Busy tiles that did not change are taken along sideways only: the rest of a line.
                if !held[next] && (read[next] || (busy[next] && dy == 0)) {
                    held[next] = true;
                    open.push(next);
                }
            }
        }
        let side = f64::from(TILE);
        found.push((Rect::new(f64::from(x0) * side - 6.0, f64::from(y0) * side - 6.0, f64::from(x1 - x0 + 1) * side + 12.0, f64::from(y1 - y0 + 1) * side + 12.0), count));
    }
    joined(found.into_iter().map(|(r, _)| r).collect())
}

/// Areas that touch are one.
fn joined(mut areas: Vec<Rect>) -> Vec<Rect> {
    let mut again = true;
    while again {
        again = false;
        'all: for a in 0..areas.len() {
            for b in a + 1..areas.len() {
                if areas[a].cut(&areas[b]).is_some() {
                    areas[a] = areas[a].join(&areas[b]);
                    areas.remove(b);
                    again = true;
                    break 'all;
                }
            }
        }
    }
    areas
}

/// Lines of one text become one text. Lines of a list stay apart: each can be clicked.
fn paragraphs(lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<(Line, f64, Rect)> = Vec::new();
    for line in lines {
        let place = line.at;
        let joined = out.iter_mut().rev().take(6).find(|(text, height, last)| {
            let gap = place.y - last.bottom();
            let long = last.w > height * 16.0;
            let same = (place.h - *height).abs() < height * 0.35;
            long && same && gap < height * 0.55 && gap > -height * 0.7 && (place.x - text.at.x).abs() < height * 1.2 && place.w <= last.w * 1.15 + 10.0
        });
        match joined {
            Some((text, _, last)) => {
                if text.text.ends_with('-') {
                    text.text.pop();
                } else {
                    text.text.push(' ');
                }
                text.text.push_str(&line.text);
                text.sure = text.sure.min(line.sure);
                text.at = text.at.join(&place);
                *last = place;
            }
            None => out.push((line, place.h, place)),
        }
    }
    out.into_iter().map(|(line, _, _)| line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: f64, y: f64, w: f64) -> Line {
        Line { text: text.into(), sure: 1.0, at: Rect::new(x, y, w, 18.0) }
    }

    #[test]
    fn a_line_is_read_whole_or_not_at_all() {
        let line = |text: &str, x: f64, y: f64, w: f64, h: f64| Line { text: text.into(), sure: 1.0, at: Rect::new(x, y, w, h) };
        // A menu closed below the menu bar: the area begins in the middle of its words.
        let old = [line("View Help", 121.0, 27.0, 79.0, 24.0), line("far away", 0.0, 300.0, 80.0, 20.0)];
        let areas = with_whole_lines(vec![Rect::new(0.0, 42.0, 900.0, 60.0)], &old.iter().map(|l| l.at).collect::<Vec<_>>());
        assert_eq!(areas, [Rect::new(0.0, 27.0, 900.0, 75.0)]);
        let texts = |lines: Vec<Line>| lines.into_iter().map(|l| l.text).collect::<Vec<_>>();
        assert_eq!(texts(together(old[..1].to_vec(), vec![line("10W", 130.0, 42.0, 30.0, 9.0)])), ["View Help"]);
        assert_eq!(texts(together(old[..1].to_vec(), vec![line("View Help Window", 121.0, 27.0, 150.0, 24.0)])), ["View Help Window"]);
        assert_eq!(texts(together(old[..1].to_vec(), vec![line("Undo", 121.0, 60.0, 50.0, 20.0)])), ["View Help", "Undo"]);
    }

    #[test]
    fn a_covered_place_has_no_contrast_left() {
        let mut image = RgbaImage::from_pixel(64, 32, Rgba([240, 240, 240, 255]));
        for x in 10..50 {
            image.put_pixel(x, 15, Rgba([0, 0, 0, 255]));
        }
        assert!(tiles(&image, 4, 2).1.iter().any(|b| *b));
        cover(&mut image, &Rect::new(8.0, 10.0, 46.0, 12.0));
        assert!(!tiles(&image, 4, 2).1.iter().any(|b| *b));
    }

    #[test]
    fn what_the_list_says_is_not_told_again() {
        let words = vec!["Save As…".to_string(), "Wind over the last three hours".to_string()];
        let left = unsaid(vec![line("Save As", 0.0, 0.0, 50.0), line("last three hours", 0.0, 0.0, 50.0), line("Gusts 38 kn", 0.0, 0.0, 50.0), line("42", 0.0, 0.0, 20.0)], &words);
        assert_eq!(left.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Gusts 38 kn", "42"]);
    }

    #[test]
    fn the_line_numbers_of_an_editor_are_left_out() {
        let mut all: Vec<Line> = (1..6).map(|n| line(&n.to_string(), 10.0, f64::from(n) * 20.0, 8.0)).collect();
        all.push(line("17", 300.0, 60.0, 16.0));
        all.push(line("42", 300.0, 80.0, 16.0));
        // One of the lines has a text; the others are empty.
        all.push(line("fn main() {", 40.0, 40.0, 90.0));
        assert_eq!(without_line_numbers(all).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["17", "42", "fn main() {"]);
        // The choices of a list that folded out.
        let choices: Vec<Line> = (12..15).map(|n| line(&n.to_string(), 5.0, f64::from(n) * 24.0, 16.0)).collect();
        assert_eq!(without_line_numbers(choices).len(), 3);
    }

    #[test]
    fn a_text_is_joined_and_a_list_is_not() {
        let text = paragraphs(vec![line("The skippers asked for a warning when a gust", 10.0, 0.0, 420.0), line("of the last three hours is over 34 knots.", 10.0, 21.0, 400.0)]);
        assert_eq!(text.len(), 1);
        assert_eq!(text[0].text, "The skippers asked for a warning when a gust of the last three hours is over 34 knots.");
        assert_eq!(text[0].at, Rect::new(10.0, 0.0, 420.0, 39.0));
        let list = paragraphs(vec![line("Berth 1", 10.0, 0.0, 60.0), line("Berth 2", 10.0, 21.0, 60.0), line("Berth 3", 10.0, 42.0, 60.0)]);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn a_film_is_read_when_it_stands_still_and_what_the_pointer_hides_is_as_it_was() {
        let open = [false; 2];
        let mut seen = Seen::default();
        let mut look = |marks: [u64; 2], hidden: [bool; 2]| {
            let (mut marks, mut busy) = (marks, [true; 2]);
            let before = (!seen.marks.is_empty()).then_some(&seen);
            let news = compare(before, &mut marks, &mut busy, &hidden, false);
            seen = Seen { marks: marks.to_vec(), busy: busy.to_vec(), moving: news.moving, late: news.late, ..Seen::default() };
            (news.read, news.changed)
        };
        assert_eq!(look([1, 9], open).0, [true, true]);
        assert_eq!(look([2, 9], open).0, [true, false]);
        assert_eq!(look([3, 9], open).0, [true, false]);
        assert_eq!(look([4, 9], open).0, [false, false]);
        assert_eq!(look([5, 9], open).0, [false, false]);
        // It stands still: now it is read, and only once.
        assert_eq!(look([5, 9], open).0, [true, false]);
        assert_eq!(look([5, 9], open).0, [false, false]);
        // The pointer comes and goes: nothing is new. Something else under it: that is.
        assert_eq!(look([5, 77], [false, true]).1, [false, false]);
        assert_eq!(look([5, 9], open).1, [false, false]);
        assert_eq!(look([5, 77], [false, true]).1, [false, false]);
        assert_eq!(look([5, 10], open).0, [false, true]);
    }

    #[test]
    fn what_is_new_beside_the_pointer_may_go_on_below_it() {
        // Three rows of four; the pointer hides the two in the middle of the second.
        let on = |at: &[usize]| (0..12).map(|n| at.contains(&n)).collect::<Vec<bool>>();
        assert_eq!(beside(&on(&[1, 2, 9]), &on(&[1, 2, 9]), &on(&[5, 6]), 4), 3);
        assert_eq!(beside(&on(&[0, 3, 8]), &on(&[0, 3, 8]), &on(&[5, 6]), 4), 0);
        // The end of a row is not beside the start of the next.
        assert_eq!(beside(&on(&[3]), &on(&[3]), &on(&[4]), 4), 0);
    }

    #[test]
    fn a_text_that_looks_as_before_stays_although_its_surroundings_are_read_again() {
        // One row of six tiles: a text in the first two, another in the last two, which changed.
        let (busy, on) = ([true, true, false, false, true, true], |at: &[usize]| (0..6).map(|n| at.contains(&n)).collect::<Vec<bool>>());
        let (first, last) = (Rect::new(2.0, 2.0, 26.0, 12.0), Rect::new(66.0, 2.0, 26.0, 12.0));
        let gone = |at: &Rect, changed: &[usize], read: &[usize], now: &[bool; 6]| gone(at, &on(changed), &on(read), now, &busy, 6, 1);
        assert!(!gone(&first, &[4, 5], &[4, 5], &busy));
        assert!(gone(&last, &[4, 5], &[4, 5], &busy));
        // It was wiped away: nothing to read there, but the text is gone.
        assert!(gone(&last, &[4, 5], &[], &[true, true, false, false, false, false]));
        // A film that stands still now is read, although it did not change since the last look.
        assert!(gone(&last, &[], &[4], &busy));
    }

    #[test]
    fn only_changed_tiles_are_read_with_the_rest_of_their_line() {
        // One row of eight busy tiles, the third one changed; another busy row below did not change.
        let busy: Vec<bool> = (0..32).map(|n| n < 8 || (24..32).contains(&n)).collect();
        let mut read = vec![false; 32];
        read[2] = true;
        let areas = patches(&read, &busy, 8, 4);
        assert_eq!(areas.len(), 1);
        assert_eq!((areas[0].w, areas[0].h), (8.0 * 16.0 + 12.0, 28.0));
    }
}

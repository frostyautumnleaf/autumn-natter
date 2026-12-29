//! What the model puts on the screen to show the user something: lines and boxes, and notes.
//! They only lie on top; the desktop below does not notice them. (After Autumn Air, Apache-2.0.)
//!
//! All places are places on the desktop, so a mark stays where it was made, also with several
//! screens. Every mark knows when it was begun: how much of it is there follows from the time.

use super::super::geometry::Rect;
use super::text::Fonts;
use super::P;
use resvg::tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use std::collections::BTreeMap;

pub type Color = [u8; 4];

const NAMED: [(&str, [u8; 3]); 20] = [
    ("red", [0xE0, 0x3A, 0x2F]), ("orange", [0xEE, 0x8A, 0x2F]), ("amber", [0xF2, 0xA3, 0x3A]), ("yellow", [0xF7, 0xC9, 0x48]), ("gold", [0xE8, 0xB4, 0x2C]),
    ("green", [0x4F, 0xA3, 0x4C]), ("blue", [0x3A, 0x7B, 0xD5]), ("purple", [0x8E, 0x5B, 0xC9]), ("pink", [0xE8, 0x7F, 0xA8]), ("white", [0xFF, 0xFF, 0xFF]),
    ("black", [0x14, 0x10, 0x0E]), ("brown", [0x8B, 0x5A, 0x2B]), ("rust", [0xB7, 0x41, 0x0E]), ("crimson", [0xA1, 0x32, 0x24]), ("cream", [0xFF, 0xF1, 0xD6]),
    ("gray", [0x8A, 0x84, 0x7E]), ("grey", [0x8A, 0x84, 0x7E]), ("cyan", [0x2F, 0xB5, 0xC9]), ("teal", [0x2A, 0x9D, 0x8F]), ("moss", [0x78, 0x85, 0x3C]),
];

/// A colour by its name or as "#ff8800".
pub fn color(text: &str) -> Option<Color> {
    let text = text.trim().to_lowercase();
    if let Some((_, c)) = NAMED.iter().find(|(name, _)| *name == text) {
        return Some([c[0], c[1], c[2], 255]);
    }
    let hex = text.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let two = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    let one = |at: usize| u8::from_str_radix(hex.get(at..=at)?, 16).ok().map(|v| v * 17);
    match hex.len() {
        3 => Some([one(0)?, one(1)?, one(2)?, 255]),
        6 => Some([two(0)?, two(2)?, two(4)?, 255]),
        8 => Some([two(0)?, two(2)?, two(4)?, two(6)?]),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub number: u32,
    pub points: Vec<P>,
    pub color: Color,
    pub width: f32,
    pub closed: bool,
    pub fill: Option<Color>,
    /// When the pen begins, in seconds of the stage, and how long it needs.
    pub from: f64,
    pub seconds: f32,
}

impl Line {
    pub fn long(&self) -> f32 {
        self.way().windows(2).map(|w| far(w[0], w[1])).sum()
    }
    /// The points, with the first one again at the end of a closed line.
    pub fn way(&self) -> Vec<P> {
        let mut way = self.points.clone();
        if self.closed {
            way.extend(self.points.first().copied());
        }
        way
    }
    pub fn done(&self, now: f64) -> f32 {
        if self.seconds <= 0.0 { 1.0 } else { ((now - self.from) as f32 / self.seconds).clamp(0.0, 1.0) }
    }
    /// The room it takes: left, top, right, bottom.
    pub fn room(&self) -> (f32, f32, f32, f32) {
        let edge = self.width / 2.0 + 4.0;
        let r = self.points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |r, p| (r.0.min(p.0), r.1.min(p.1), r.2.max(p.0), r.3.max(p.1)));
        (r.0 - edge, r.1 - edge, r.2 + edge, r.3 + edge)
    }
    /// Whether it runs through an area once it is moved by `shift`.
    pub fn crosses(&self, shift: P, area: &Rect) -> bool {
        let edge = f64::from(self.width) / 2.0;
        let area = area.grow(edge);
        let has = |p: P| area.has(f64::from(p.0 + shift.0), f64::from(p.1 + shift.1));
        let way = self.way();
        way.first().is_some_and(|p| has(*p))
            || way.windows(2).any(|w| {
                let steps = (far(w[0], w[1]) / 8.0).ceil().clamp(1.0, 2000.0) as usize;
                (1..=steps).any(|n| {
                    let u = n as f32 / steps as f32;
                    has((w[0].0 + (w[1].0 - w[0].0) * u, w[0].1 + (w[1].1 - w[0].1) * u))
                })
            })
    }
    /// Draws what the pen has done until now.
    pub fn paint(&self, out: &mut Pixmap, now: f64, place: Transform) {
        let done = self.done(now);
        let way = self.way();
        let Some(first) = way.first() else { return };
        let mut left = self.long() * done;
        let mut path = PathBuilder::new();
        path.move_to(first.0, first.1);
        if way.len() == 1 || left <= 0.0 {
            path.line_to(first.0 + 0.01, first.1);
        }
        for w in way.windows(2) {
            let step = far(w[0], w[1]);
            if left <= 0.0 {
                break;
            }
            let u = if step > left { left / step } else { 1.0 };
            path.line_to(w[0].0 + (w[1].0 - w[0].0) * u, w[0].1 + (w[1].1 - w[0].1) * u);
            left -= step;
        }
        if self.closed && done >= 1.0 {
            path.close();
        }
        let Some(path) = path.finish() else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        if let Some([r, g, b, a]) = self.fill.filter(|_| self.closed && done >= 1.0) {
            paint.set_color_rgba8(r, g, b, a);
            out.fill_path(&path, &paint, FillRule::Winding, place, None);
        }
        let stroke = Stroke { width: self.width.max(1.0), line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        paint.set_color_rgba8(20, 12, 8, 70);
        out.stroke_path(&path, &paint, &stroke, place.pre_translate(1.2, 1.6), None);
        paint.set_color_rgba8(self.color[0], self.color[1], self.color[2], self.color[3]);
        out.stroke_path(&path, &paint, &stroke, place, None);
    }
}

fn far(a: P, b: P) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// A place that glides to a new one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub from: P,
    pub to: P,
    pub since: f64,
}

pub const GLIDE: f32 = 0.35;

impl Glide {
    pub fn still(at: P) -> Glide {
        Glide { from: at, to: at, since: -10.0 }
    }
    pub fn at(&self, now: f64) -> P {
        let u = super::ease(((now - self.since) as f32 / GLIDE).clamp(0.0, 1.0));
        (self.from.0 + (self.to.0 - self.from.0) * u, self.from.1 + (self.to.1 - self.from.1) * u)
    }
    pub fn go(&mut self, to: P, now: f64) {
        *self = Glide { from: self.at(now), to, since: now };
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub lines: Vec<Line>,
    /// The whole drawing was moved by this much.
    pub shift: Glide,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub number: u32,
    pub at: Glide,
    pub text: String,
    pub color: Color,
    pub size: f32,
    pub bold: bool,
    /// Lines get at most this wide.
    pub wide: f32,
    /// When the writing began, with how many letters already there, and how many follow in a second.
    pub from: f64,
    pub already: usize,
    pub quick: f32,
    /// What the model says. No pen flies there: a small dot writes it while the work goes on.
    pub spoken: bool,
    /// It stands beside the companion, wherever that is, and not at `at`.
    pub beside: bool,
    /// When it goes by itself.
    pub until: Option<f64>,
}

/// So long words take to fade.
const FADE: f64 = 0.3;

/// A text without the signs of a formatted one, for letters that have only one look.
pub fn bare(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        let start = line.trim_start();
        if start.starts_with("```") {
            continue;
        }
        let hashes = start.chars().take_while(|c| *c == '#').count();
        let line = if (1..=6).contains(&hashes) && start[hashes..].starts_with(' ') {
            start[hashes..].trim_start().to_string()
        } else if let Some(point) = start.strip_prefix("- ").or_else(|| start.strip_prefix("* ")) {
            format!("{}• {}", &line[..line.len() - start.len()], point.trim_start())
        } else {
            line.to_string()
        };
        // Never more than one empty line.
        if !(line.is_empty() && out.last().is_none_or(String::is_empty)) {
            out.push(line);
        }
    }
    let text = out.join("\n").replace("**", "").replace('`', "");
    // Pictures in letters have no shape in the font, and one taken out leaves two blanks.
    let text: String = text.chars().filter(|c| !matches!(*c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F | 0x200D | 0x2B00..=0x2BFF)).collect();
    let mut plain = String::new();
    let mut rest = text.as_str();
    // [words](address): the words.
    while let Some((open, middle, close)) = rest.find('[').and_then(|o| rest[o..].find("](").map(|m| (o, o + m))).and_then(|(o, m)| rest[m..].find(')').map(|c| (o, m, m + c))) {
        plain.push_str(&rest[..open]);
        plain.push_str(&rest[open + 1..middle]);
        rest = &rest[close + 1..];
    }
    plain.push_str(rest);
    let lines = plain.lines().map(|line| {
        let words = line.trim_start();
        format!("{}{}", &line[..line.len() - words.len()], words.replace("  ", " "))
    });
    lines.collect::<Vec<_>>().join("\n").trim_end().to_string()
}

const PAD: f32 = 11.0;

impl Note {
    pub fn letters(&self, now: f64) -> usize {
        let all = self.text.chars().count();
        (self.already + ((now - self.from).max(0.0) * f64::from(self.quick)) as usize).min(all)
    }
    /// How much of it can still be seen: 1 until it goes, then less and less.
    pub fn strength(&self, now: f64) -> f32 {
        self.until.map_or(1.0, |until| ((until - now) / FADE).clamp(0.0, 1.0) as f32)
    }
    /// How long the writing takes.
    pub fn seconds(&self) -> f32 {
        self.text.chars().count().saturating_sub(self.already) as f32 / self.quick.max(1.0)
    }
    fn high(&self) -> f32 {
        self.size * 1.32
    }
    pub fn room(&self, fonts: &Fonts) -> (f32, f32) {
        let lines = fonts.wrap(&self.text, self.size, self.bold, self.wide);
        let wide = lines.iter().map(|(_, l)| fonts.wide(l, self.size, self.bold)).fold(self.size, f32::max);
        (wide + 2.0 * PAD, lines.len() as f32 * self.high() + 2.0 * PAD)
    }
    /// Where the next letter goes, from the corner of the note.
    pub fn caret(&self, now: f64, fonts: &Fonts) -> P {
        let done = self.letters(now);
        let lines = fonts.wrap(&self.text, self.size, self.bold, self.wide);
        let row = lines.iter().rposition(|(start, _)| *start <= done).unwrap_or(0);
        let head: String = lines.get(row).map(|(start, l)| l.chars().take(done - start.min(&done)).collect()).unwrap_or_default();
        (PAD + fonts.wide(&head, self.size, self.bold), PAD + (row as f32 + 0.5) * self.high())
    }
    /// Draws it with its corner at (0, 0) of `place`.
    pub fn paint(&self, out: &mut Pixmap, now: f64, fonts: &Fonts, place: Transform) {
        let done = self.letters(now);
        let (w, h) = self.room(fonts);
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        if let Some(shape) = super::rounded(0.0, 0.0, w, h, 11.0) {
            paint.set_color_rgba8(0x22, 0x17, 0x11, 0xE8);
            out.fill_path(&shape, &paint, FillRule::Winding, place, None);
        }
        for (row, (start, line)) in fonts.wrap(&self.text, self.size, self.bold, self.wide).iter().enumerate() {
            if *start > done {
                break;
            }
            let seen: String = line.chars().take(done - start).collect();
            fonts.draw(out, &seen, PAD, PAD + row as f32 * self.high() + self.size * 0.97, self.size, self.bold, self.color, place);
        }
        if self.spoken && done < self.text.chars().count() {
            let ((x, y), r) = (self.caret(now, fonts), self.size * 0.2);
            if let Some(dot) = PathBuilder::from_circle(x + r + 2.0, y, r) {
                paint.set_color_rgba8(self.color[0], self.color[1], self.color[2], 255);
                out.fill_path(&dot, &paint, FillRule::Winding, place, None);
            }
        }
        let strength = self.strength(now);
        if strength < 1.0 {
            // The colours are stored together with how strong they are, so all four go down alike.
            out.data_mut().iter_mut().for_each(|v| *v = (f32::from(*v) * strength) as u8);
        }
    }
}

/// Everything the model has put on the screens, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub drawings: BTreeMap<String, Drawing>,
    pub notes: BTreeMap<String, Note>,
    next: u32,
}

impl Marks {
    pub fn is_empty(&self) -> bool {
        self.drawings.is_empty() && self.notes.is_empty()
    }

    pub fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub fn add_line(&mut self, drawing: &str, mut line: Line) -> u32 {
        line.number = self.number();
        let number = line.number;
        let one = self.drawings.entry(drawing.to_string()).or_insert_with(|| Drawing { lines: Vec::new(), shift: Glide::still((0.0, 0.0)) });
        // New lines go where the model says, also in a drawing that was moved.
        let shift = one.shift.to;
        line.points.iter_mut().for_each(|p| *p = (p.0 - shift.0, p.1 - shift.1));
        one.lines.push(line);
        number
    }

    /// The names of what is there, for the model.
    pub fn names(&self) -> String {
        let list = |names: Vec<String>| names.join(", ");
        let mut said = Vec::new();
        if !self.notes.is_empty() {
            said.push(format!("notes: {}", list(self.notes.keys().map(|n| format!("“{n}”")).collect())));
        }
        if !self.drawings.is_empty() {
            said.push(format!(
                "drawings: {}",
                list(self.drawings.iter().map(|(n, d)| format!("“{n}” ({} {})", if d.lines.len() == 1 { "line" } else { "lines" }, list(d.lines.iter().map(|l| l.number.to_string()).collect()))).collect())
            ));
        }
        said.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: &[P]) -> Line {
        Line { number: 0, points: points.to_vec(), color: [255, 0, 0, 255], width: 4.0, closed: false, fill: None, from: 10.0, seconds: 1.0 }
    }

    #[test]
    fn a_line_grows_with_the_pen() {
        let one = line(&[(10.0, 10.0), (110.0, 10.0)]);
        let reaches = |now: f64| {
            let mut out = Pixmap::new(130, 20).unwrap();
            one.paint(&mut out, now, Transform::identity());
            (0..130).rev().find(|x| out.pixel(*x, 10).unwrap().red() > 200).unwrap_or(0)
        };
        assert!(reaches(10.5) > 55 && reaches(10.5) < 65 && reaches(12.0) > 108, "{} {}", reaches(10.5), reaches(12.0));
    }

    #[test]
    fn a_moved_drawing_takes_new_lines_where_they_are_wanted() {
        let mut marks = Marks::default();
        assert_eq!(marks.add_line("way", line(&[(0.0, 0.0), (10.0, 0.0)])), 1);
        marks.drawings.get_mut("way").unwrap().shift.go((100.0, 50.0), 1.0);
        assert_eq!(marks.add_line("way", line(&[(200.0, 200.0), (210.0, 200.0)])), 2);
        let way = &marks.drawings["way"];
        assert_eq!((way.lines[1].points[0], way.shift.at(5.0)), ((100.0, 150.0), (100.0, 50.0)));
        assert_eq!(marks.names(), "drawings: “way” (lines 1, 2)");
    }

    #[test]
    fn a_note_is_written_letter_by_letter() {
        let fonts = Fonts::default();
        assert_eq!(bare("## Done\n\n\n- **one**\n  * `two` 🎉 there\n```rust\nlet a = 1;\n```\nSee [the page](https://a.b/c) and a[1](b"), "Done\n\n• one\n  • two there\nlet a = 1;\nSee the page and a[1](b");
        assert_eq!(bare("2 * 3 = 6, #tag"), "2 * 3 = 6, #tag");
        let note = Note { spoken: false, beside: false, until: None, number: 1, at: Glide::still((0.0, 0.0)), text: "Press Save now, then wait".into(), color: [255, 241, 214, 255], size: 20.0, bold: false, wide: 120.0, from: 5.0, already: 0, quick: 10.0 };
        assert_eq!((note.letters(5.0), note.letters(6.05), note.letters(60.0)), (0, 10, 25));
        assert!(note.room(&fonts).0 <= 142.0 && note.room(&fonts).1 > 60.0);
        let (early, late) = (note.caret(5.2, &fonts), note.caret(60.0, &fonts));
        assert!(early.1 < late.1 && late.0 > PAD);
        assert_eq!((color("Rust"), color("#f80"), color("#ff8800cc"), color("nope")), (Some([0xB7, 0x41, 0x0E, 255]), Some([255, 136, 0, 255]), Some([255, 136, 0, 204]), None));
    }
}

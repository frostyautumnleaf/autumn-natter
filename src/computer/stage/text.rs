//! Letters for the notes and the status bar: DM Sans, which comes with the program, and a font of
//! the system for the letters it does not have.

use resvg::tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Transform};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use ttf_parser::{Face, OutlineBuilder};

const REGULAR: &[u8] = include_bytes!("art/DMSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("art/DMSans-Bold.ttf");
/// Tried first for letters DM Sans does not have.
const FAMILIES: [&str; 8] = ["Noto Sans", "Segoe UI", "Helvetica Neue", "Noto Sans CJK SC", "Hiragino Sans", "Yu Gothic", "DejaVu Sans", "Arial Unicode MS"];

/// A letter one unit high: its shape, and how far the next one is.
type Letter = std::rc::Rc<(Option<Path>, f32)>;

pub struct Fonts {
    regular: Face<'static>,
    bold: Face<'static>,
    system: OnceCell<fontdb::Database>,
    known: RefCell<HashMap<(char, bool), Letter>>,
}

struct Pen(PathBuilder);

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn letter_of(face: &Face, c: char) -> Option<(Option<Path>, f32)> {
    let glyph = face.glyph_index(c)?;
    let unit = 1.0 / f32::from(face.units_per_em());
    let mut pen = Pen(PathBuilder::new());
    let drawn = face.outline_glyph(glyph, &mut pen).is_some();
    let path = pen.0.finish().filter(|_| drawn).and_then(|p| p.transform(Transform::from_scale(unit, -unit)));
    Some((path, f32::from(face.glyph_hor_advance(glyph).unwrap_or(500)) * unit))
}

impl Default for Fonts {
    fn default() -> Fonts {
        Fonts {
            regular: Face::parse(REGULAR, 0).expect("the font comes with the program"),
            bold: Face::parse(BOLD, 0).expect("the font comes with the program"),
            system: OnceCell::new(),
            known: RefCell::default(),
        }
    }
}

impl Fonts {
    fn letter(&self, c: char, bold: bool) -> Letter {
        if let Some(known) = self.known.borrow().get(&(c, bold)) {
            return known.clone();
        }
        let found = letter_of(if bold { &self.bold } else { &self.regular }, c).or_else(|| self.elsewhere(c, bold)).unwrap_or_else(|| {
            // Nobody has it: an empty box, as everywhere.
            let mut pen = PathBuilder::new();
            for (x, y, w, h) in [(0.08, -0.7, 0.44, 0.7), (0.13, -0.65, 0.34, 0.6)] {
                pen.move_to(x, y);
                pen.line_to(x + w, y);
                pen.line_to(x + w, y + h);
                pen.line_to(x, y + h);
                pen.close();
            }
            (if c.is_control() { None } else { pen.finish() }, if c.is_control() { 0.0 } else { 0.6 })
        });
        let letter = Letter::new(found);
        self.known.borrow_mut().insert((c, bold), letter.clone());
        letter
    }

    fn elsewhere(&self, c: char, bold: bool) -> Option<(Option<Path>, f32)> {
        let db = self.system.get_or_init(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            db
        });
        let of = |id: fontdb::ID| db.with_face_data(id, |data, index| Face::parse(data, index).ok().and_then(|f| letter_of(&f, c)).filter(|l| l.0.is_some())).flatten();
        let weight = if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL };
        FAMILIES
            .iter()
            .filter_map(|name| db.query(&fontdb::Query { families: &[fontdb::Family::Name(name)], weight, ..Default::default() }))
            .find_map(of)
            .or_else(|| db.faces().filter(|f| f.style == fontdb::Style::Normal).find_map(|f| of(f.id)))
    }

    pub fn wide(&self, text: &str, size: f32, bold: bool) -> f32 {
        text.chars().map(|c| self.letter(c, bold).1).sum::<f32>() * size
    }

    /// One line of text; `x`, `y` is where its first letter stands on the line.
    pub fn draw(&self, out: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, bold: bool, color: [u8; 4], place: Transform) {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
        let mut x = x;
        for c in text.chars() {
            let letter = self.letter(c, bold);
            if let Some(path) = &letter.0 {
                out.fill_path(path, &paint, FillRule::Winding, place.pre_translate(x, y).pre_scale(size, size), None);
            }
            x += letter.1 * size;
        }
    }

    /// The text cut at the end so that it fits, with "…".
    pub fn fit(&self, text: &str, size: f32, bold: bool, wide: f32) -> String {
        if self.wide(text, size, bold) <= wide {
            return text.to_string();
        }
        let mut short: String = text.to_string();
        while short.pop().is_some() {
            let with = format!("{}…", short.trim_end());
            if self.wide(&with, size, bold) <= wide {
                return with;
            }
        }
        String::from("…")
    }

    /// Lines that are at most `wide`, each with the number of its first character in the text.
    pub fn wrap(&self, text: &str, size: f32, bold: bool, wide: f32) -> Vec<(usize, String)> {
        let mut lines = Vec::new();
        let mut start = 0;
        for part in text.split('\n') {
            let chars: Vec<char> = part.chars().collect();
            let (mut from, mut long, mut gap) = (0, 0.0, None);
            let mut at = 0;
            while at < chars.len() {
                let step = self.letter(chars[at], bold).1 * size;
                if chars[at] == ' ' {
                    gap = Some(at);
                } else if long + step > wide && at > from {
                    // At the last space, or inside a word that is longer than a line.
                    let cut = gap.filter(|g| *g > from).map_or(at, |g| g + 1);
                    lines.push((start + from, chars[from..cut].iter().collect::<String>().trim_end().to_string()));
                    (from, gap) = (cut, None);
                    long = chars[from..at].iter().map(|c| self.letter(*c, bold).1 * size).sum();
                }
                long += step;
                at += 1;
            }
            lines.push((start + from, chars[from..].iter().collect()));
            start += chars.len() + 1;
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_broken_at_spaces_and_every_letter_stays() {
        let fonts = Fonts::default();
        let text = "Press Save first.\nThen a very long sentence that has to be broken somewhere";
        let lines = fonts.wrap(text, 20.0, false, 200.0);
        assert!(lines.len() > 3 && lines.iter().all(|(_, l)| fonts.wide(l, 20.0, false) <= 200.5), "{lines:?}");
        assert_eq!(lines[0], (0, String::from("Press Save first.")));
        let chars: Vec<char> = text.chars().collect();
        for (at, line) in &lines {
            assert!(chars[*at..].iter().collect::<String>().starts_with(line.as_str()));
        }
        assert_eq!(fonts.wrap("Donaudampfschifffahrt", 20.0, false, 60.0).iter().map(|(_, l)| l.as_str()).collect::<String>(), "Donaudampfschifffahrt");
        assert!(fonts.fit("Verify the status of the plan", 14.0, true, 100.0).ends_with('…'));
    }
}

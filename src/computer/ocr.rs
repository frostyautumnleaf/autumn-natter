//! Reading text in a picture, on the processor.
//!
//! PP-OCRv5 mobile (Apache-2.0, PaddlePaddle), run by `rten`, a runtime written in Rust: no system
//! library is needed, so it is the same on Linux, Windows and macOS. One small model finds the
//! lines of text, a second one reads each line. A call gets the areas worth reading, not a whole
//! screen: what the element list already says is not read again (see `gaps`).

use super::geometry::Rect;
use image::RgbaImage;
use rten::{Model, RunOptions, ThreadPool};
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// One line of text and where it is, in pixels of the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// How sure the reader is, 0 to 1.
    pub sure: f32,
    pub at: Rect,
}

/// A small part of a picture is made larger before it is searched: letters of a desktop are small.
/// For a whole window it is not worth the time (measured: the same lines were found but for a few).
const ENLARGE: f64 = 1.3;
const SMALL: f64 = 400_000.0;
/// The search works in steps of this many pixels.
const STEP: u32 = 32;
/// The height a line is read at; the model was trained for it.
const READ_HEIGHT: u32 = 48;
const LONGEST: u32 = 2400;
const THRESHOLD: f32 = 0.3;
const BOX_THRESHOLD: f32 = 0.55;
/// The search finds the middle of the letters; the box grows by this share of its size.
const GROW: f64 = 1.6;
const LEAST_SURE: f32 = 0.62;
/// More than this many lines of one call are a wall of text, which is not what a list is for.
const MOST_LINES: usize = 240;
/// Measured, as a part of the height of a line: a space is 0.2 wide, the gap in a menu bar 0.8.
const GAP: f64 = 0.45;

pub struct Reader {
    find: Model,
    read: Model,
    letters: Vec<String>,
    /// The search uses all threads for one picture; the reader gives each thread lines of its own,
    /// which is about three times as fast as sharing every line.
    together: Arc<ThreadPool>,
    alone: Vec<Arc<ThreadPool>>,
}

impl Reader {
    /// `find` and `read` are the two models, `words` the settings file of the second one, which lists its letters.
    pub fn load(find: &Path, read: &Path, words: &Path, threads: usize) -> Result<Reader, String> {
        let model = |path: &Path| Model::load_file(path).map_err(|e| format!("{}: {e}", path.display()));
        let list = std::fs::read_to_string(words).map_err(|e| format!("{}: {e}", words.display()))?;
        let letters = letters_of(&list);
        if letters.is_empty() {
            return Err(format!("{}: no letters in it", words.display()));
        }
        let threads = threads.max(1);
        Ok(Reader {
            find: model(find)?,
            read: model(read)?,
            letters,
            together: Arc::new(ThreadPool::with_num_threads(threads)),
            alone: (0..threads).map(|_| Arc::new(ThreadPool::with_num_threads(1))).collect(),
        })
    }

    /// Read the text in these areas of a picture. `scale` is how many pixels one unit of the desktop
    /// has there: on a screen with a scale of 2 the letters are large already.
    pub fn read(&self, picture: &RgbaImage, areas: &[Rect], scale: f64) -> Result<Vec<Line>, String> {
        let room: f64 = areas.iter().map(Rect::area).sum();
        let enlarge = if room > SMALL { 1.0 } else { (ENLARGE / scale.max(0.5)).clamp(1.0, 2.0) };
        let whole = Rect::new(0.0, 0.0, f64::from(picture.width()), f64::from(picture.height()));
        let mut boxes: Vec<(Rect, RgbPart)> = Vec::new();
        for area in areas {
            let Some(area) = area.cut(&whole) else { continue };
            let area = Rect::new(area.x.floor(), area.y.floor(), area.w.ceil().min(whole.w - area.x.floor()), area.h.ceil().min(whole.h - area.y.floor()));
            if area.w < 6.0 || area.h < 6.0 {
                continue;
            }
            let part = RgbPart::cut(picture, area);
            if !part.has_contrast() {
                continue;
            }
            for found in self.search(&part, enlarge)? {
                boxes.push((found.shift(area.x, area.y), part.part(found)));
            }
        }
        boxes.truncate(MOST_LINES);
        self.recognise(boxes)
    }

    /// Where lines of text are, in pixels of the part.
    fn search(&self, part: &RgbPart, enlarge: f64) -> Result<Vec<Rect>, String> {
        let round = |v: f64| ((v / f64::from(STEP)).ceil() as u32).max(2) * STEP;
        let (w, h) = (round(f64::from(part.w) * enlarge), round(f64::from(part.h) * enlarge));
        // Not stretched: the picture sits at the top left and its edge colour fills the rest.
        let input = part.tensor(w, h, enlarge, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
        let out = self.find.run_one(input.view().into(), on(&self.together)).map_err(|e| e.to_string())?;
        let map: NdTensor<f32, 4> = out.try_into().map_err(|_| String::from("the text search gave something unknown"))?;
        let (mh, mw) = (map.size(2), map.size(3));
        let data = map.to_vec();
        let (kx, ky) = (f64::from(w) / mw as f64 / enlarge, f64::from(h) / mh as f64 / enlarge);
        let limit = Rect::new(0.0, 0.0, f64::from(part.w), f64::from(part.h));
        Ok(islands(&data, mw, mh)
            .into_iter()
            .filter_map(|b| Rect::new(b.x * kx, b.y * ky, b.w * kx, b.h * ky).cut(&limit))
            .filter(|b| b.w >= 4.0 && b.h >= 5.0)
            .collect())
    }

    fn recognise(&self, mut boxes: Vec<(Rect, RgbPart)>) -> Result<Vec<Line>, String> {
        let width = |part: &RgbPart| {
            let w = (f64::from(part.w) * f64::from(READ_HEIGHT) / f64::from(part.h.max(1))).ceil() as u32;
            w.clamp(16, LONGEST)
        };
        // Every thread takes one line after the other (measured: faster than several lines at once,
        // which are padded to the longest). The longest come first, so none is left for the end.
        boxes.sort_by_key(|(_, part)| std::cmp::Reverse(width(part)));
        let next = AtomicUsize::new(0);
        let work = |pool: &Arc<ThreadPool>| -> Result<Vec<Line>, String> {
            let mut lines = Vec::new();
            while let Some((place, part)) = boxes.get(next.fetch_add(1, Ordering::Relaxed)) {
                let w = width(part).div_ceil(8) * 8;
                let mut input = vec![0.0f32; 3 * (READ_HEIGHT * w) as usize];
                part.fill(&mut input, w, READ_HEIGHT);
                let input = NdTensor::from_data([1, 3, READ_HEIGHT as usize, w as usize], input);
                let out = self.read.run_one(input.view().into(), on(pool)).map_err(|e| e.to_string())?;
                let out: NdTensor<f32, 3> = out.try_into().map_err(|_| String::from("the reader gave something unknown"))?;
                let (letters, sure) = self.spell(&out.to_vec(), out.size(2));
                if sure >= LEAST_SURE {
                    for (text, from, to) in pieces(&letters, &part.gaps(), f64::from(part.w)) {
                        if worth_keeping(&text) {
                            lines.push(Line { text, sure, at: Rect::new(place.x + from, place.y, (to - from).min(place.w - from), place.h) });
                        }
                    }
                }
            }
            Ok(lines)
        };
        let hands = self.alone.len().min(boxes.len());
        let done: Vec<Result<Vec<Line>, String>> = if hands <= 1 {
            vec![work(&self.together)]
        } else {
            std::thread::scope(|scope| {
                let all: Vec<_> = self.alone[..hands].iter().map(|pool| scope.spawn(|| work(pool))).collect();
                all.into_iter().map(|one| one.join().unwrap_or_else(|_| Err(String::from("reading the text failed")))).collect()
            })
        };
        let mut lines = Vec::new();
        for one in done {
            lines.extend(one?);
        }
        lines.sort_by(|a, b| a.at.y.total_cmp(&b.at.y).then(a.at.x.total_cmp(&b.at.x)));
        Ok(lines)
    }

    /// The letters with the best marks, one after the other, each with its place from 0 to 1; a
    /// letter that stays the same counts once.
    fn spell(&self, marks: &[f32], classes: usize) -> (Vec<(&str, f64)>, f32) {
        let (mut text, mut last, mut sum, mut count) = (Vec::new(), 0usize, 0.0f32, 0u32);
        let steps = (marks.len() / classes.max(1)).max(1) as f64;
        for (n, step) in marks.chunks_exact(classes).enumerate() {
            let (best, mark) = step.iter().enumerate().fold((0, f32::MIN), |held, (at, m)| if *m > held.1 { (at, *m) } else { held });
            if best != 0 && best != last {
                text.push((self.letters.get(best - 1).map_or(" ", String::as_str), (n as f64 + 0.5) / steps));
                sum += mark;
                count += 1;
            }
            last = best;
        }
        (text, if count == 0 { 0.0 } else { sum / count as f32 })
    }
}

/// The words of a menu bar or a row of a table are often found as one line. Where the gap is far wider
/// than a space, they are things of their own: (text, from, to) in pixels.
fn pieces(letters: &[(&str, f64)], gaps: &[(f64, f64)], wide: f64) -> Vec<(String, f64, f64)> {
    let mut pieces = vec![(String::new(), 0.0, wide)];
    let mut gaps = gaps.iter().peekable();
    for (letter, at) in letters {
        while let Some((from, to)) = gaps.next_if(|(from, to)| (from + to) / 2.0 < at * wide) {
            let last = pieces.last_mut().expect("one is always there");
            // Before the first letter there is nothing to part.
            if last.0.trim().is_empty() {
                continue;
            }
            let edge = (to - from) * 0.25;
            last.2 = from + edge;
            pieces.push((String::new(), to - edge, wide));
        }
        pieces.last_mut().expect("one is always there").0.push_str(letter);
    }
    pieces.into_iter().map(|(text, from, to)| (text.trim().to_string(), from, to)).collect()
}

fn on(threads: &Arc<ThreadPool>) -> Option<RunOptions> {
    Some(RunOptions::default().with_thread_pool(Some(threads.clone())))
}

/// A single mark is nearly always a piece of an icon.
fn worth_keeping(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    letters >= 2 || (letters == 1 && text.chars().all(|c| c.is_numeric()))
}

/// The letters a reading model knows, from its settings file.
fn letters_of(yml: &str) -> Vec<String> {
    let mut letters = Vec::new();
    let mut lines = yml.lines().skip_while(|line| line.trim() != "character_dict:");
    lines.next();
    for line in lines {
        let Some(item) = line.strip_prefix("  - ").or_else(|| line.strip_prefix("  -").filter(|rest| rest.is_empty())) else { break };
        let letter = if let Some(inner) = item.strip_prefix('\'').and_then(|i| i.strip_suffix('\'')) {
            inner.replace("''", "'")
        } else if let Some(inner) = item.strip_prefix('"').and_then(|i| i.strip_suffix('"')) {
            serde_json::from_str::<String>(item).unwrap_or_else(|_| inner.to_string())
        } else {
            item.to_string()
        };
        letters.push(letter);
    }
    letters
}

/// The places where the map says "text": every connected patch as a rectangle, grown to the full letters.
fn islands(map: &[f32], w: usize, h: usize) -> Vec<Rect> {
    let mut seen = vec![false; map.len()];
    let mut found = Vec::new();
    let mut open = Vec::new();
    for start in 0..map.len() {
        if seen[start] || map[start] <= THRESHOLD {
            continue;
        }
        seen[start] = true;
        open.push(start);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        let (mut sum, mut count) = (0.0f32, 0u32);
        while let Some(at) = open.pop() {
            let (x, y) = (at % w, at / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            sum += map[at];
            count += 1;
            let mut look = |next: usize| {
                if !seen[next] && map[next] > THRESHOLD {
                    seen[next] = true;
                    open.push(next);
                }
            };
            if x > 0 {
                look(at - 1);
            }
            if x + 1 < w {
                look(at + 1);
            }
            if y > 0 {
                look(at - w);
            }
            if y + 1 < h {
                look(at + w);
            }
        }
        let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
        if count < 12 || bh < 3.0 || sum / (count as f32) < BOX_THRESHOLD {
            continue;
        }
        // The distance the original grows a box by: its area over its outline.
        let by = bw * bh * GROW / (2.0 * (bw + bh));
        found.push(Rect::new(x0 as f64, y0 as f64, bw, bh).grow(by));
    }
    found
}

/// A piece of a picture without its transparency.
struct RgbPart {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

impl RgbPart {
    fn cut(picture: &RgbaImage, area: Rect) -> RgbPart {
        let (x, y, w, h) = (area.x as u32, area.y as u32, area.w as u32, area.h as u32);
        let raw = picture.as_raw();
        let line = picture.width() as usize * 4;
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for row in y..y + h {
            let from = row as usize * line + x as usize * 4;
            for pixel in raw[from..from + w as usize * 4].chunks_exact(4) {
                data.extend_from_slice(&pixel[..3]);
            }
        }
        RgbPart { w, h, data }
    }

    fn part(&self, area: Rect) -> RgbPart {
        let (x, y) = (area.x.max(0.0) as u32, area.y.max(0.0) as u32);
        let (w, h) = ((area.w.ceil() as u32).min(self.w - x).max(1), (area.h.ceil() as u32).min(self.h - y).max(1));
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for row in y..y + h {
            let from = ((row * self.w + x) * 3) as usize;
            data.extend_from_slice(&self.data[from..from + (w * 3) as usize]);
        }
        RgbPart { w, h, data }
    }

    /// Letters differ from what is behind them. A plain area needs no search.
    fn has_contrast(&self) -> bool {
        let (mut least, mut most) = (255u32, 0u32);
        for pixel in self.data.chunks_exact(3).step_by(2) {
            let light = (u32::from(pixel[0]) * 299 + u32::from(pixel[1]) * 587 + u32::from(pixel[2]) * 114) / 1000;
            least = least.min(light);
            most = most.max(light);
            if most - least > 40 {
                return true;
            }
        }
        false
    }

    /// Runs of columns without any letter that are far wider than a space.
    fn gaps(&self) -> Vec<(f64, f64)> {
        let light = |x: u32, y: u32| {
            let at = ((y * self.w + x) * 3) as usize;
            (i32::from(self.data[at]) * 299 + i32::from(self.data[at + 1]) * 587 + i32::from(self.data[at + 2]) * 114) / 1000
        };
        // The edge may show the frame of a button or a piece of the line above.
        let edge = self.h / 6;
        let plain = |x: u32| {
            let (least, most) = (edge..self.h - edge).fold((i32::MAX, i32::MIN), |(least, most), y| (least.min(light(x, y)), most.max(light(x, y))));
            most - least < 34
        };
        let mut gaps = Vec::new();
        let mut from = None;
        for x in 0..=self.w {
            if x < self.w && plain(x) {
                from.get_or_insert(x);
            } else if let Some(start) = from.take() {
                if f64::from(x - start) >= f64::from(self.h) * GAP {
                    gaps.push((f64::from(start), f64::from(x)));
                }
            }
        }
        gaps
    }

    /// A pixel between four others.
    fn at(&self, x: f64, y: f64) -> [f32; 3] {
        let x = x.clamp(0.0, f64::from(self.w - 1));
        let y = y.clamp(0.0, f64::from(self.h - 1));
        let (x0, y0) = (x as u32, y as u32);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = ((x - f64::from(x0)) as f32, (y - f64::from(y0)) as f32);
        let get = |x: u32, y: u32, c: usize| f32::from(self.data[((y * self.w + x) * 3) as usize + c]);
        std::array::from_fn(|c| {
            let top = get(x0, y0, c) * (1.0 - fx) + get(x1, y0, c) * fx;
            let low = get(x0, y1, c) * (1.0 - fx) + get(x1, y1, c) * fx;
            top * (1.0 - fy) + low * fy
        })
    }

    /// For the search: `w` x `h`, enlarged by `by`; blue first, the way the models were trained.
    fn tensor(&self, w: u32, h: u32, by: f64, mean: [f32; 3], deviation: [f32; 3]) -> NdTensor<f32, 4> {
        let mut data = vec![0.0f32; (3 * w * h) as usize];
        let plane = (w * h) as usize;
        for y in 0..h {
            for x in 0..w {
                let pixel = self.at((f64::from(x) + 0.5) / by - 0.5, (f64::from(y) + 0.5) / by - 0.5);
                let at = (y * w + x) as usize;
                for c in 0..3 {
                    data[c * plane + at] = (pixel[2 - c] / 255.0 - mean[c]) / deviation[c];
                }
            }
        }
        NdTensor::from_data([1, 3, h as usize, w as usize], data)
    }

    /// For the reader: stretched to `w` x `h`.
    fn fill(&self, out: &mut [f32], w: u32, h: u32) {
        let plane = (w * h) as usize;
        let (kx, ky) = (f64::from(self.w) / f64::from(w), f64::from(self.h) / f64::from(h));
        for y in 0..h {
            for x in 0..w {
                let pixel = self.at((f64::from(x) + 0.5) * kx - 0.5, (f64::from(y) + 0.5) * ky - 0.5);
                let at = (y * w + x) as usize;
                for c in 0..3 {
                    out[c * plane + at] = pixel[2 - c] / 127.5 - 1.0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letters_are_read_from_the_settings_file() {
        let yml = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - '0'\n  - A\n  - ''''\n  - '\"'\n  - \"\\u3000\"\n  - \\\n  - ß\nHpi:\n  - no\n";
        assert_eq!(letters_of(yml), ["0", "A", "'", "\"", "\u{3000}", "\\", "ß"]);
        assert!(letters_of("nothing here").is_empty());
    }

    #[test]
    fn patches_of_the_map_become_boxes() {
        let (w, h) = (40, 20);
        let mut map = vec![0.0; w * h];
        for y in 5..11 {
            for x in 4..24 {
                map[y * w + x] = 0.9;
            }
        }
        map[15 * w + 30] = 0.9; // a speck
        let found = islands(&map, w, h);
        assert_eq!(found.len(), 1);
        let (x, y) = found[0].middle();
        assert_eq!((x, y), (14.0, 8.0));
        assert!(found[0].w > 24.0 && found[0].h > 10.0, "{:?}", found[0]);
    }

    #[test]
    fn words_far_apart_are_things_of_their_own() {
        // Letters 6 wide with a gap of 2, a space of 6 and a gap of 24, in a line 20 high.
        let mut picture = RgbaImage::from_pixel(100, 20, image::Rgba([250, 250, 250, 255]));
        for x in [4, 12, 24, 54, 62] {
            for (dx, y) in (0..6).flat_map(|dx| (5..15).map(move |y| (dx, y))) {
                picture.put_pixel(x + dx, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let gaps = RgbPart::cut(&picture, Rect::new(0.0, 0.0, 100.0, 20.0)).gaps();
        assert_eq!(gaps, [(30.0, 54.0), (68.0, 100.0)]);
        let letters = [("o", 0.07), ("f", 0.15), (" ", 0.21), ("a", 0.27), (" ", 0.4), ("g", 0.57), ("o", 0.65)];
        assert_eq!(pieces(&letters, &gaps, 100.0), [("of a".to_string(), 0.0, 36.0), ("go".to_string(), 48.0, 100.0)]);
    }

    #[test]
    fn plain_areas_are_not_searched() {
        let plain = RgbaImage::from_pixel(60, 20, image::Rgba([200, 210, 220, 255]));
        assert!(!RgbPart::cut(&plain, Rect::new(0.0, 0.0, 60.0, 20.0)).has_contrast());
        let mut marked = plain.clone();
        for x in 10..30 {
            marked.put_pixel(x, 10, image::Rgba([20, 20, 20, 255]));
        }
        assert!(RgbPart::cut(&marked, Rect::new(0.0, 0.0, 60.0, 20.0)).has_contrast());
    }

    #[test]
    fn pieces_of_icons_are_no_text() {
        assert!(!worth_keeping("X"));
        assert!(!worth_keeping("•"));
        assert!(worth_keeping("5"));
        assert!(worth_keeping("OK"));
    }
}

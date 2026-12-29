//! The companion in the corner of the screen, and the bar below it that says what the model is
//! doing. The two companions are from Autumn Air (Apache-2.0); their movement, written there as CSS,
//! is worked out here for every picture.

use super::shape::Design;
use super::text::Fonts;
use super::P;
use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use resvg::usvg;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mood {
    #[default]
    Idle,
    Listening,
    Thinking,
    /// It acts on the desktop.
    Working,
}

pub const NAMES: [&str; 2] = ["mistral", "drift"];
const MISTRAL: &str = include_str!("art/mistral.svg");
const DRIFT: &str = include_str!("art/drift.svg");
/// The companion's own size.
pub const BODY: f32 = 92.0;
const BAR: f32 = 32.0;
const GAP: f32 = 4.0;
const LETTERS: f32 = 13.5;
/// The widest the words in the bar get.
const WORDS: f32 = 330.0;
/// Room around it for the shadow of the bar.
const EDGE: f32 = 6.0;
pub const HEAD: f32 = 3.0;
pub const FOOT: f32 = BAR + 2.0 * EDGE;

pub struct Companion {
    name: String,
    base: String,
    /// Red and blue change places for the blue design.
    pub blue: bool,
    pub mood: Mood,
    pub words: String,
    /// With the round button that stops the model.
    pub stop: bool,
    time: f32,
    orbit: f32,
    blobs: f32,
    listen: f32,
    think: f32,
    talk: f32,
    wide: f32,
}

fn about(x: f32, y: f32, sx: f32, sy: f32) -> String {
    format!("translate({x:.2} {y:.2}) scale({sx:.4} {sy:.4}) translate({:.2} {:.2})", -x, -y)
}

fn without_style(svg: &str) -> String {
    match (svg.find("<style>"), svg.find("</style>")) {
        (Some(a), Some(b)) => format!("{}{}", &svg[..a], &svg[b + 8..]),
        _ => svg.to_string(),
    }
}

impl Companion {
    pub fn new(name: &str) -> Companion {
        let name = NAMES.iter().find(|n| n.eq_ignore_ascii_case(name)).unwrap_or(&NAMES[0]).to_string();
        let base = without_style(if name == "drift" { DRIFT } else { MISTRAL });
        Companion { name, base, blue: false, mood: Mood::Idle, words: String::new(), stop: false, time: 0.0, orbit: 0.0, blobs: 0.0, listen: 0.0, think: 0.0, talk: 0.0, wide: 0.0 }
    }

    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// Goes on by `dt` seconds. A change of mood makes it quicker or slower, it never jumps.
    pub fn step(&mut self, dt: f32, fonts: &Fonts) {
        self.time += dt;
        let (orbit, blobs) = match self.mood {
            Mood::Thinking => (2.4, 2.6),
            Mood::Working => (9.0, 5.0),
            _ => (36.0, 11.0),
        };
        self.orbit = (self.orbit + 360.0 * dt / orbit) % 360.0;
        self.blobs = (self.blobs + 360.0 * dt / blobs) % 360.0;
        let near = |now: &mut f32, aim: bool| *now += (f32::from(u8::from(aim)) - *now) * (1.0 - (-dt * 6.0).exp());
        near(&mut self.listen, self.mood == Mood::Listening);
        near(&mut self.think, self.mood == Mood::Thinking);
        near(&mut self.talk, self.mood == Mood::Working);
        let aim = self.bar_wide(fonts);
        if self.wide < 1.0 || (aim - self.wide).abs() < 0.5 {
            self.wide = aim;
        } else {
            self.wide += (aim - self.wide) * (1.0 - (-dt * 14.0).exp());
        }
    }

    /// The bar is still getting wider or narrower.
    pub fn restless(&self, fonts: &Fonts) -> bool {
        (self.bar_wide(fonts) - self.wide).abs() > 0.5
    }

    fn bar_wide(&self, fonts: &Fonts) -> f32 {
        let words = fonts.fit(&self.words, LETTERS, true, WORDS);
        (fonts.wide(&words, LETTERS, true) + if self.stop { 52.0 } else { 28.0 }).max(64.0)
    }

    /// The size of the picture; the companion stands in the middle above its bar.
    pub fn size(&self) -> (f32, f32) {
        // An even width, so the companion does not shake while the bar grows.
        (((self.wide.max(BODY) + 2.0 * EDGE) / 2.0).ceil() * 2.0, BODY + GAP + BAR + 2.0 * EDGE)
    }

    /// Where the stop button is in the picture: its middle and how big it is.
    pub fn button(&self) -> Option<(P, f32)> {
        let (w, h) = self.size();
        self.stop.then_some((((w + self.wide) / 2.0 - 17.0, h - EDGE - BAR / 2.0), 11.0))
    }

    /// Both together, for the settings.
    pub fn picture(&self, scale: f32, fonts: &Fonts) -> Option<Pixmap> {
        let (w, h) = self.size();
        let mut out = Pixmap::new((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32)?;
        let place = Transform::from_scale(scale, scale);
        self.body(&mut out, place.pre_translate((w - BODY) / 2.0, HEAD));
        self.bar(&mut out, (w, h), fonts, place);
        Some(out)
    }

    /// The companion without its bar, `BODY` wide and high. It stands `HEAD` below the upper edge of
    /// the whole, in the middle.
    pub fn body_picture(&self, scale: f32) -> Option<Pixmap> {
        let side = (BODY * scale).round().max(1.0) as u32;
        let mut out = Pixmap::new(side, side)?;
        self.body(&mut out, Transform::from_scale(scale, scale));
        Some(out)
    }

    /// The bar without the companion: the lowest `FOOT` of the whole.
    pub fn bar_picture(&self, scale: f32, fonts: &Fonts) -> Option<Pixmap> {
        let (w, h) = self.size();
        let mut out = Pixmap::new((w * scale).round().max(1.0) as u32, (FOOT * scale).round().max(1.0) as u32)?;
        self.bar(&mut out, (w, h), fonts, Transform::from_scale(scale, scale).pre_translate(0.0, FOOT - h));
        Some(out)
    }

    fn body(&self, out: &mut Pixmap, place: Transform) {
        let Ok(tree) = usvg::Tree::from_str(&self.svg(), &usvg::Options::default()) else { return };
        let fit = BODY / tree.size().width();
        resvg::render(&tree, place.pre_scale(fit, fit), &mut out.as_mut());
        if self.blue {
            for px in out.data_mut().chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
    }

    fn bar(&self, out: &mut Pixmap, (w, h): (f32, f32), fonts: &Fonts, place: Transform) {
        let (left, top) = ((w - self.wide) / 2.0, h - EDGE - BAR);
        let Some(shape) = super::rounded(left, top, self.wide, BAR, BAR / 2.0) else { return };
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        for (wide, alpha) in [(8.0, 10), (5.0, 18), (2.5, 26)] {
            paint.set_color_rgba8(10, 6, 4, alpha);
            out.stroke_path(&shape, &paint, &Stroke { width: wide, ..Stroke::default() }, place.pre_translate(0.0, 1.0), None);
        }
        paint.set_color_rgba8(0x1F, 0x17, 0x13, 0xF2);
        out.fill_path(&shape, &paint, FillRule::Winding, place, None);
        paint.set_color_rgba8(255, 244, 220, 46);
        out.stroke_path(&shape, &paint, &Stroke { width: 1.0, ..Stroke::default() }, place, None);
        let words = fonts.fit(&self.words, LETTERS, true, (self.wide - if self.stop { 52.0 } else { 28.0 } + 1.0).max(10.0));
        fonts.draw(out, &words, left + 15.0, top + BAR / 2.0 + LETTERS * 0.35, LETTERS, true, [0xFF, 0xF4, 0xDC, 0xFF], place);
        if let Some(((x, y), r)) = self.button() {
            let mut circle = PathBuilder::new();
            circle.push_circle(x, y, r);
            paint.set_color_rgba8(0xFF, 0xFB, 0xF2, 0xFF);
            if let Some(circle) = circle.finish() {
                out.fill_path(&circle, &paint, FillRule::Winding, place, None);
            }
            paint.set_color_rgba8(0x1F, 0x17, 0x13, 0xFF);
            if let Some(square) = super::rounded(x - 3.8, y - 3.8, 7.6, 7.6, 1.8) {
                out.fill_path(&square, &paint, FillRule::Winding, place, None);
            }
        }
    }

    fn svg(&self) -> String {
        let t = self.time;
        let wave = |period: f32, late: f32| 0.5 - 0.5 * ((t + late) * TAU / period).cos();
        let up = wave(6.0, 0.0);
        let mut s = self.base.clone();
        let mut sub = |from: &str, to: String| s = s.replacen(from, &to, 1);
        sub("<ellipse class=\"sh\"", format!("<ellipse transform=\"{}\" opacity=\"{:.3}\"", about(120.0, 228.0, 1.0 - 0.2 * up, 1.0 - 0.2 * up), 0.95 - 0.35 * up));
        sub("<g class=\"fl\">", format!("<g transform=\"translate(0 {:.2})\">", -7.0 * up));
        sub("<g class=\"lk\">", format!("<g transform=\"rotate({:.2} 120 120) translate({:.2} 0)\">", -5.0 * self.listen, -2.0 * self.listen));
        if self.name == "drift" {
            for n in 0..5 {
                let breath = 1.0 + 0.04 * wave(4.6, n as f32 * 0.5);
                let (x, y) = [(120.0, 126.0), (80.0, 140.0), (160.0, 140.0), (96.0, 104.0), (142.0, 102.0)][n];
                sub("<circle class=\"bp\"", format!("<circle transform=\"{}\"", about(x, y, breath, breath)));
            }
            // Seeds fly away one after the other; it holds them back while it listens.
            for (late, dx, dy) in [(0.0, 42.0, -58.0), (2.3, 30.0, -52.0), (4.6, 36.0, -44.0), (1.2, -34.0, -52.0)] {
                let u = ((t + 7.0 - late) % 7.0) / 7.0;
                let far = u * u;
                let seen = if u < 0.12 { u / 0.12 } else { 1.0 - (u - 0.12) / 0.88 } * (1.0 - self.listen);
                sub("<use class=\"sd\"", format!("<use opacity=\"{seen:.3}\" transform=\"translate({:.2} {:.2})\"", dx * far, dy * far));
            }
            let blink = (t % 5.4) / 5.4;
            let open = if blink > 0.93 { 1.0 - 0.92 * (1.0 - ((blink - 0.965) / 0.035).abs()) } else { 1.0 };
            sub("<g class=\"ey\">", format!("<g transform=\"translate(0 {:.2})\">", -3.0 * self.think));
            sub("<g class=\"bl\">", format!("<g transform=\"{}\">", about(104.0, 128.0, 1.0, open)));
            sub("<g class=\"bl\">", format!("<g transform=\"{}\">", about(140.0, 128.0, 1.0, open)));
            sub("<path class=\"sm\"", String::from("<path"));
            sub("<ellipse class=\"vo\"", String::from("<ellipse opacity=\"0\""));
            sub("<g class=\"th\">", format!("<g opacity=\"{:.3}\">", self.think));
            for n in 0..3 {
                let hop = wave(1.3, 1.3 - 0.18 * n as f32);
                sub("<circle class=\"td\"", format!("<circle opacity=\"{:.3}\" transform=\"translate(0 {:.2})\"", 0.5 + 0.5 * hop, -5.0 * hop));
            }
            return s;
        }
        let glow = wave(if self.mood == Mood::Listening { 1.9 } else { 4.2 }, 0.0);
        sub("<circle class=\"hl\"", format!("<circle transform=\"{}\" opacity=\"{:.3}\"", about(120.0, 112.0, 1.0 + 0.07 * glow, 1.0 + 0.07 * glow), 0.7 + 0.3 * glow));
        for (class, late) in [("rp", 0.0), ("rp rp2", 0.95)] {
            let u = (t - late).rem_euclid(1.9) / 1.9;
            sub(&format!("<circle class=\"{class}\""), format!("<circle transform=\"{}\" opacity=\"{:.3}\"", about(120.0, 112.0, 1.0 + 0.55 * u, 1.0 + 0.55 * u), 0.7 * (1.0 - u) * self.listen));
        }
        sub("<g class=\"or\">", format!("<g transform=\"rotate({:.2} 120 112)\">", self.orbit));
        let orb = 1.0 + 0.07 * self.listen + 0.05 * self.talk * wave(1.1, 0.0);
        sub("<g class=\"orb\">", format!("<g transform=\"{}\">", about(120.0, 112.0, orb, orb)));
        sub("class=\"b b1\"", format!("transform=\"rotate({:.2} 120 112)\"", self.blobs));
        sub("class=\"b b2\"", format!("transform=\"rotate({:.2} 120 112)\"", -self.blobs / 1.3));
        sub("class=\"b b3\"", format!("transform=\"rotate({:.2} 120 112)\"", self.blobs / 1.7));
        let core = wave(3.6, 0.0);
        sub("<circle class=\"core\"", format!("<circle transform=\"{}\" opacity=\"{:.3}\"", about(112.0, 104.0, 1.0 + 0.07 * core, 1.0 + 0.07 * core), 0.7 + 0.3 * core));
        s
    }

    pub fn wear(&mut self, design: &Design) {
        self.blue = design.name == "blue";
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_companions_stand_above_a_bar_that_grows_with_its_words() {
        let fonts = Fonts::default();
        for name in NAMES {
            let mut one = Companion::new(name);
            (one.words, one.stop, one.mood) = ("Listening".into(), true, Mood::Listening);
            one.step(0.03, &fonts);
            let (narrow, high) = one.size();
            let picture = one.picture(1.0, &fonts).unwrap();
            assert_eq!((picture.width(), picture.height()), (narrow as u32, high as u32));
            assert!(!one.svg().contains("class=\"bp\"") && !one.svg().contains("class=\"or\"") && !one.svg().contains("class=\"th\""));
            // The body, and the white button.
            assert!(picture.pixel(picture.width() / 2, 45).unwrap().alpha() > 200);
            let ((x, y), _) = one.button().unwrap();
            assert!(picture.pixel(x as u32, (y - 7.0) as u32).unwrap().red() > 240);
            one.words = "Verify the status of the plan and tell the harbour master about it today".into();
            for _ in 0..60 {
                one.step(0.03, &fonts);
            }
            assert!(one.size().0 > narrow + 150.0 && one.size().0 < WORDS + 80.0 && !one.restless(&fonts));
        }
    }
}

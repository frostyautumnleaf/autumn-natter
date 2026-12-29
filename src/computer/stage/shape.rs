//! The model's pointer: an arrow that stretches into a drop while it flies, is a dot when it
//! arrives, and becomes the arrow again. The faster it flies, the longer the drop.
//!
//! Arrow and drop are both closed lines of the same number of points, so that one can become the
//! other by moving every point.

use super::P;
use resvg::tiny_skia::{Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Path, Pixmap, Point, SpreadMode, Stroke, Transform};
use std::f32::consts::{PI, TAU};

const POINTS: usize = 144;
/// The dot, on a screen of normal size.
const DOT: f32 = 6.2;
/// How far the drop reaches behind for every pixel it flies in a millisecond.
const REACH: f32 = 24.0;
const LONGEST: f32 = 170.0;

/// The colours of a pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub name: &'static str,
    /// At the tip, and at the other end.
    pub fill: ([u8; 3], [u8; 3]),
    pub rim: [u8; 3],
    /// For lines and boxes the model draws without naming a colour.
    pub accent: [u8; 3],
}

pub const DESIGNS: [Design; 3] = [
    Design { name: "autumn", fill: ([0xF0, 0x93, 0x36], [0xA1, 0x32, 0x24]), rim: [0xFF, 0xF4, 0xDC], accent: [0xE0, 0x79, 0x2C] },
    Design { name: "maple", fill: ([0x8E, 0x2C, 0x2A], [0x35, 0x14, 0x14]), rim: [0xFB, 0xD9, 0xA0], accent: [0xC2, 0x51, 0x2A] },
    Design { name: "blue", fill: ([0x5B, 0xA8, 0xF2], [0x1C, 0x46, 0x8C]), rim: [0xF3, 0xF9, 0xFF], accent: [0x3A, 0x7B, 0xD5] },
];

pub fn design(name: &str) -> Design {
    DESIGNS.iter().find(|d| d.name.eq_ignore_ascii_case(name)).copied().unwrap_or(DESIGNS[0])
}

/// What the pointer looks like at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// 1: the arrow, 0: the drop or the dot.
    pub arrow: f32,
    /// How far the drop reaches behind, in pixels; nothing makes it a dot.
    pub reach: f32,
    /// Where it flies to, as an angle.
    pub heading: f32,
    /// 1 is its normal size; a click makes it smaller for a moment.
    pub size: f32,
}

impl Pose {
    pub const REST: Pose = Pose { arrow: 1.0, reach: 0.0, heading: 0.0, size: 1.0 };
}

/// Something that follows its aim softly, without swinging over it.
#[derive(Clone, Copy, Debug, Default)]
struct Soft {
    now: f32,
    speed: f32,
}

impl Soft {
    fn follow(&mut self, aim: f32, quick: f32, dt: f32) {
        // Critically damped, solved exactly: any length of a step gives the same way.
        let gap = self.now - aim;
        let pull = (self.speed + quick * gap) * dt;
        let fade = (-quick * dt).exp();
        self.now = aim + (gap + pull) * fade;
        self.speed = (self.speed - quick * pull) * fade;
    }
}

/// Turns the way of the pointer into its looks.
#[derive(Clone, Copy, Debug)]
pub struct Morph {
    arrow: Soft,
    size: Soft,
    reach: Soft,
    heading: f32,
    last: Option<P>,
    /// How long it has been a dot since it arrived.
    landed: f32,
}

impl Default for Morph {
    fn default() -> Morph {
        Morph { arrow: Soft { now: 1.0, speed: 0.0 }, size: Soft { now: 1.0, speed: 0.0 }, reach: Soft::default(), heading: 0.0, last: None, landed: ROUND }
    }
}

/// How long it stays a dot where it arrived, in seconds: long enough to be seen.
const ROUND: f32 = 0.05;
/// How long it takes from arriving until it looks like the arrow again.
pub const SETTLE_MS: u64 = 190;

impl Morph {
    /// `flying`: it is on its way; `dot`: it draws or writes and stays a dot; `down`: a button is held.
    pub fn step(&mut self, at: P, flying: bool, dot: bool, down: bool, dt: f32) -> Pose {
        let before = self.last.replace(at).unwrap_or(at);
        let (dx, dy) = (at.0 - before.0, at.1 - before.1);
        let speed = if dt > 0.0 { (dx * dx + dy * dy).sqrt() / (dt * 1000.0) } else { 0.0 };
        if speed > 0.02 {
            let new = dy.atan2(dx);
            // On a bent way it turns softly; from rest it points there at once.
            let turn = (new - self.heading + PI).rem_euclid(TAU) - PI;
            self.heading += if self.reach.now < 3.0 { turn } else { turn * (1.0 - (-dt * 38.0).exp()) };
        }
        // First the tail is drawn in, then it is a dot for a moment, then the arrow comes back.
        if flying {
            self.landed = 0.0;
        } else if self.reach.now < 0.8 {
            self.landed += dt;
        }
        let round = flying || dot || self.landed < ROUND;
        self.arrow.follow(if round { 0.0 } else { 1.0 }, if round { 60.0 } else { 32.0 }, dt);
        self.reach.follow((speed * REACH).min(LONGEST), 150.0, dt);
        self.size.follow(if down { 0.7 } else { 1.0 }, if down { 55.0 } else { 26.0 }, dt);
        Pose { arrow: self.arrow.now.clamp(0.0, 1.0), reach: self.reach.now.max(0.0), heading: self.heading, size: self.size.now }
    }

    pub fn at_rest(&self) -> bool {
        let still = |s: &Soft, aim: f32| (s.now - aim).abs() < 0.004 && s.speed.abs() < 0.02;
        self.landed >= ROUND && still(&self.reach, 0.0) && (still(&self.arrow, 1.0) || still(&self.arrow, 0.0)) && (still(&self.size, 1.0) || still(&self.size, 0.7))
    }
}

/// The arrow with its tip at (0, 0), as points at even distances, starting at the tip.
fn arrow() -> &'static Vec<P> {
    static ARROW: std::sync::OnceLock<Vec<P>> = std::sync::OnceLock::new();
    ARROW.get_or_init(|| {
        // The corners before they are rounded, clockwise from the tip, and how round they are.
        const TIP: f32 = -3.0;
        let corners: [(P, f32); 4] = [((TIP, TIP), 3.6), ((25.0, 5.6), 3.6), ((11.2, 11.2), 3.4), ((5.6, 25.0), 3.6)];
        let mut line: Vec<P> = Vec::new();
        for (n, (corner, round)) in corners.iter().enumerate() {
            let toward = |other: P| {
                let (dx, dy) = (other.0 - corner.0, other.1 - corner.1);
                let long = (dx * dx + dy * dy).sqrt();
                (dx / long, dy / long)
            };
            let (a, b) = (toward(corners[(n + 3) % 4].0), toward(corners[(n + 1) % 4].0));
            let half = ((a.0 * b.0 + a.1 * b.1).clamp(-1.0, 1.0).acos() / 2.0).max(0.1);
            let cut = round / half.tan();
            let (from, to) = ((corner.0 + a.0 * cut, corner.1 + a.1 * cut), (corner.0 + b.0 * cut, corner.1 + b.1 * cut));
            // The arc of a circle that touches both sides.
            let out = ((a.0 + b.0), (a.1 + b.1));
            let long = (out.0 * out.0 + out.1 * out.1).sqrt().max(1e-6);
            let far = round / half.sin();
            let middle = (corner.0 + out.0 / long * far, corner.1 + out.1 / long * far);
            let (start, end) = ((from.1 - middle.1).atan2(from.0 - middle.0), (to.1 - middle.1).atan2(to.0 - middle.0));
            let sweep = (end - start + PI).rem_euclid(TAU) - PI;
            for k in 0..=16 {
                let angle = start + sweep * k as f32 / 16.0;
                line.push((middle.0 + round * angle.cos(), middle.1 + round * angle.sin()));
            }
        }
        let mut line = evenly(&line, POINTS);
        let tip = (0..line.len()).min_by(|a, b| (line[*a].0 + line[*a].1).total_cmp(&(line[*b].0 + line[*b].1))).unwrap_or(0);
        line.rotate_left(tip);
        // The rounded tip is the place that is clicked.
        let at = line[0];
        line.iter().map(|p| (p.0 - at.0, p.1 - at.1)).collect()
    })
}

/// A closed line again, with `count` points at the same distance from each other.
fn evenly(line: &[P], count: usize) -> Vec<P> {
    let long = |a: P, b: P| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let around: f32 = (0..line.len()).map(|n| long(line[n], line[(n + 1) % line.len()])).sum();
    let mut out = Vec::with_capacity(count);
    let (mut side, mut gone) = (0, 0.0);
    for k in 0..count {
        let want = around * k as f32 / count as f32;
        while side < line.len() - 1 && gone + long(line[side], line[side + 1]) < want {
            gone += long(line[side], line[side + 1]);
            side += 1;
        }
        let (a, b) = (line[side], line[(side + 1) % line.len()]);
        let u = ((want - gone) / long(a, b).max(1e-6)).clamp(0.0, 1.0);
        out.push((a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u));
    }
    out
}

/// The drop: a round head where the pointer is, straight sides that meet in a point behind it.
/// Its points begin at the upper left, where the arrow has its tip.
fn drop(reach: f32, heading: f32) -> Vec<P> {
    // The head gets a little slimmer the longer the drop is, as a real one would.
    let head = DOT * (1.0 - 0.32 * (reach / LONGEST).min(1.0));
    let tail = DOT + reach;
    // Where the straight sides leave the head.
    let open = (head / tail.max(head)).clamp(0.0, 1.0).acos();
    let mut line: Vec<P> = Vec::with_capacity(80);
    let blunt = head * (1.0 - (reach / 26.0).clamp(0.0, 1.0));
    if blunt > head * 0.98 {
        line.extend((0..72).map(|k| k as f32 / 72.0 * TAU).map(|a| (head * a.cos(), head * a.sin())));
    } else {
        // Measured from the back: the head from one side around the front to the other.
        for k in 0..=48 {
            let a = open + (TAU - 2.0 * open) * k as f32 / 48.0 + PI;
            line.push((head * a.cos(), head * a.sin()));
        }
        // The tail is round as long as it is short.
        let end = 0.55 + blunt * 0.6;
        for k in 0..=10 {
            let a = PI * 0.5 + PI * k as f32 / 10.0;
            line.push((-(tail - end) + end * a.cos(), end * a.sin()));
        }
    }
    let line = evenly(&line, POINTS);
    let (sin, cos) = heading.sin_cos();
    let mut line: Vec<P> = line.iter().map(|p| (p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos)).collect();
    let first = (0..line.len())
        .min_by(|a, b| {
            let off = |n: usize| ((line[n].1.atan2(line[n].0) + PI * 0.75 + PI).rem_euclid(TAU) - PI).abs();
            off(*a).total_cmp(&off(*b))
        })
        .unwrap_or(0);
    line.rotate_left(first);
    line
}

/// The line around the pointer at one moment, with (0, 0) at the place it points at.
pub fn outline(pose: &Pose) -> Vec<P> {
    let size = pose.size;
    if pose.arrow >= 0.999 {
        return arrow().iter().map(|p| (p.0 * size, p.1 * size)).collect();
    }
    let drop = drop(pose.reach, pose.heading);
    let w = pose.arrow * pose.arrow * (3.0 - 2.0 * pose.arrow);
    drop.iter().zip(arrow()).map(|(d, a)| ((d.0 + (a.0 - d.0) * w) * size, (d.1 + (a.1 - d.1) * w) * size)).collect()
}

/// How much room the pointer needs around its place: left, top, right, bottom.
pub fn room(line: &[P]) -> (f32, f32, f32, f32) {
    let mut r = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for p in line {
        r = (r.0.min(p.0), r.1.min(p.1), r.2.max(p.0), r.3.max(p.1));
    }
    (r.0 - 7.0, r.1 - 7.0, r.2 + 8.0, r.3 + 9.0)
}

fn path(line: &[P]) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(line.first()?.0, line[0].1);
    for p in &line[1..] {
        path.line_to(p.0, p.1);
    }
    path.close();
    path.finish()
}

fn rgb(c: [u8; 3], a: u8) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], a)
}

/// Draws the pointer into a picture. `place` puts (0, 0) where it points at.
pub fn paint(out: &mut Pixmap, line: &[P], design: &Design, place: Transform) {
    let Some(path) = path(line) else { return };
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    let around = |width: f32| Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    // A soft shadow keeps it visible on any ground.
    for (width, alpha) in [(9.0, 12), (6.5, 20), (4.4, 30)] {
        paint.set_color(rgb([20, 10, 6], alpha));
        out.stroke_path(&path, &paint, &around(width), place.pre_translate(0.4, 1.3), None);
    }
    paint.set_color(rgb(design.rim, 255));
    out.stroke_path(&path, &paint, &around(4.0), place, None);
    let far = line.iter().map(|p| (p.0 * p.0 + p.1 * p.1).sqrt()).fold(8.0f32, f32::max);
    let end = line.iter().max_by(|a, b| (a.0 * a.0 + a.1 * a.1).total_cmp(&(b.0 * b.0 + b.1 * b.1))).copied().unwrap_or((far, far));
    // On the arrow the colours run from the tip to the back, on the drop from the head to the tail.
    let end = if far < 30.0 { (far * 0.72, far * 0.72) } else { end };
    let stops = vec![GradientStop::new(0.0, rgb(design.fill.0, 255)), GradientStop::new(1.0, rgb(design.fill.1, 255))];
    if let Some(shader) = LinearGradient::new(Point::from_xy(-2.0, -2.0), Point::from_xy(end.0, end.1), stops, SpreadMode::Pad, Transform::identity()) {
        paint.shader = shader;
    }
    out.fill_path(&path, &paint, FillRule::Winding, place, None);
}

/// A picture of the pointer at rest, for pictures of the private workspace and for the settings.
pub fn picture(design: &Design, scale: f32) -> (Pixmap, P) {
    let line = outline(&Pose::REST);
    let (left, top, right, bottom) = room(&line);
    let mut out = Pixmap::new(((right - left) * scale).ceil() as u32, ((bottom - top) * scale).ceil() as u32).expect("a small picture");
    paint(&mut out, &line, design, Transform::from_translate(-left, -top).post_scale(scale, scale));
    (out, (-left * scale, -top * scale))
}

/// Puts the pointer into a picture of a desktop, its tip at this place.
pub fn onto(picture: &mut image::RgbaImage, at: (f64, f64), name: &str) {
    let (pointer, tip) = self::picture(&design(name), 1.0);
    let (left, top) = (at.0 - f64::from(tip.0), at.1 - f64::from(tip.1));
    for (n, pixel) in pointer.pixels().iter().enumerate() {
        let n = n as u32;
        let (x, y) = (left as i64 + i64::from(n % pointer.width()), top as i64 + i64::from(n / pointer.width()));
        if x < 0 || y < 0 || x >= i64::from(picture.width()) || y >= i64::from(picture.height()) {
            continue;
        }
        let below = picture.get_pixel_mut(x as u32, y as u32);
        let rest = 255 - u32::from(pixel.alpha());
        for (below, over) in below.0.iter_mut().zip([pixel.red(), pixel.green(), pixel.blue()]) {
            *below = (u32::from(over) + u32::from(*below) * rest / 255).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(line: &[P]) -> (f32, f32) {
        let (l, t, r, b) = room(line);
        (r - l - 15.0, b - t - 16.0)
    }

    #[test]
    fn the_arrow_points_at_its_tip() {
        let line = outline(&Pose::REST);
        assert_eq!((line.len(), line[0]), (POINTS, (0.0, 0.0)));
        assert!(line.iter().all(|p| p.0 + p.1 > -0.01));
        let (w, h) = wide(&line);
        assert!((18.0..26.0).contains(&w) && (w - h).abs() < 0.5, "{w} {h}");
        // The notch at the back.
        assert!(!line.iter().any(|p| p.0 > 14.0 && p.1 > 14.0));
    }

    #[test]
    fn it_stretches_the_faster_it_flies_and_arrives_as_a_dot() {
        let long = |reach: f32| wide(&outline(&Pose { arrow: 0.0, reach, heading: 0.0, size: 1.0 }));
        assert!((long(0.0).0 - 2.0 * DOT).abs() < 0.3 && (long(0.0).1 - 2.0 * DOT).abs() < 0.3);
        assert!(long(40.0).0 > 40.0 && long(120.0).0 > long(40.0).0 + 60.0 && long(120.0).1 < 2.0 * DOT);
        // It flies to the lower left: the head is there, the tail points to the upper right.
        let line = outline(&Pose { arrow: 0.0, reach: 100.0, heading: PI * 0.75, size: 1.0 });
        let tail = line.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert!(tail.0 > 60.0 && tail.1 < -60.0);
        assert!(line.iter().all(|p| p.0 > -DOT - 0.1 && p.1 < DOT + 0.1));
    }

    #[test]
    fn a_flight_goes_from_arrow_to_drop_to_dot_to_arrow() {
        let (mut morph, mut poses) = (Morph::default(), Vec::new());
        let (total, dt) = (0.32f32, 1.0 / 120.0);
        let mut t = 0.0;
        while t < total + 0.6 {
            let u = (t / total).min(1.0);
            let eased = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
            poses.push((t, morph.step((900.0 * eased, 300.0 * eased), u < 1.0, false, false, dt)));
            t += dt;
        }
        let at = |when: f32| poses.iter().min_by(|a, b| (a.0 - when).abs().total_cmp(&(b.0 - when).abs())).unwrap().1;
        assert!(at(0.0).arrow > 0.9 && at(0.16).arrow < 0.05 && at(0.16).reach > 80.0);
        assert!(at(0.32).reach < 9.0 && at(0.32).arrow < 0.2, "{:?}", at(0.32));
        // It is seen as a clean dot before the arrow comes back.
        assert!(poses.iter().filter(|(t, p)| *t > 0.32 && p.arrow < 0.03 && p.reach < 1.0).count() >= 5);
        assert!(at(0.32 + SETTLE_MS as f32 / 1000.0).arrow > 0.85 && at(0.9).arrow > 0.999 && morph.at_rest());
        // Never a jump from one picture to the next.
        assert!(poses.windows(2).all(|w| (w[0].1.arrow - w[1].1.arrow).abs() < 0.25 && w[1].1.arrow <= 1.0));
    }

    #[test]
    fn a_click_makes_it_smaller_and_then_its_own_size_again() {
        let mut morph = Morph::default();
        let sizes: Vec<f32> = (0..60).map(|n| morph.step((5.0, 5.0), false, false, n < 9, 1.0 / 120.0).size).collect();
        assert!(sizes[8] < 0.8 && sizes[59] > 0.98 && sizes.iter().all(|s| (0.69..=1.001).contains(s)));
    }
}

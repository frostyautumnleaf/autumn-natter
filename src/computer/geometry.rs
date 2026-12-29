//! Places on the desktop. There is one space for everything: the desktop's own units (what the
//! system calls logical pixels, or points on a Mac), counted over all screens together. A screen
//! on the left of the main one has negative places.

/// A rectangle, or a place when it has no size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn area(&self) -> f64 {
        self.w.max(0.0) * self.h.max(0.0)
    }
    pub fn is_empty(&self) -> bool {
        !(self.w > 0.0 && self.h > 0.0)
    }
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn shift(&self, x: f64, y: f64) -> Rect {
        Rect { x: self.x + x, y: self.y + y, ..*self }
    }
    pub fn grow(&self, by: f64) -> Rect {
        Rect { x: self.x - by, y: self.y - by, w: (self.w + 2.0 * by).max(0.0), h: (self.h + 2.0 * by).max(0.0) }
    }
    pub fn scale(&self, by: f64) -> Rect {
        Rect { x: self.x * by, y: self.y * by, w: self.w * by, h: self.h * by }
    }
    /// What both have in common; nothing when they do not touch.
    pub fn cut(&self, other: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (r, b) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        (r > x && b > y).then_some(Rect { x, y, w: r - x, h: b - y })
    }
    /// The smallest rectangle around both.
    pub fn join(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect { x, y, w: self.right().max(other.right()) - x, h: self.bottom().max(other.bottom()) - y }
    }
    /// How much of this one lies in the other, 0 to 1.
    pub fn share_in(&self, other: &Rect) -> f64 {
        if self.is_empty() {
            return if other.has(self.x, self.y) { 1.0 } else { 0.0 };
        }
        self.cut(other).map_or(0.0, |both| both.area() / self.area())
    }
    /// A place inside it, both numbers from 0 to 1000.
    pub fn inside(&self, x: f64, y: f64) -> (f64, f64) {
        (self.x + x.clamp(0.0, 1000.0) / 1000.0 * self.w, self.y + y.clamp(0.0, 1000.0) / 1000.0 * self.h)
    }
    /// The other way round: where a place is inside it, from 0 to 1000.
    pub fn thousandth(&self, x: f64, y: f64) -> (f64, f64) {
        if self.is_empty() {
            return (0.0, 0.0);
        }
        ((x - self.x) / self.w * 1000.0, (y - self.y) / self.h * 1000.0)
    }
    /// What is left of this one when the other is laid over it: up to four pieces.
    pub fn without(&self, other: &Rect) -> Vec<Rect> {
        let Some(hit) = self.cut(other) else { return vec![*self] };
        [
            Rect::new(self.x, self.y, self.w, hit.y - self.y),
            Rect::new(self.x, hit.bottom(), self.w, self.bottom() - hit.bottom()),
            Rect::new(self.x, hit.y, hit.x - self.x, hit.h),
            Rect::new(hit.right(), hit.y, self.right() - hit.right(), hit.h),
        ]
        .into_iter()
        .filter(|piece| !piece.is_empty())
        .collect()
    }
}

/// The parts of `whole` that none of `covers` hides.
pub fn uncovered(whole: Rect, covers: &[Rect]) -> Vec<Rect> {
    let mut left = vec![whole];
    for cover in covers {
        if left.is_empty() {
            break;
        }
        left = left.iter().flat_map(|piece| piece.without(cover)).collect();
    }
    left
}

/// One screen of the desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Counted from 1, left to right.
    pub number: usize,
    /// As the system calls it ("DP-1"); may be empty.
    pub name: String,
    /// Where it is on the desktop.
    pub area: Rect,
    /// Real pixels to one unit of the desktop.
    pub scale: f64,
    pub main: bool,
}

/// Number the screens from left to right, so that "screen 2" is the one on the right of the first.
pub fn ordered(mut screens: Vec<Screen>) -> Vec<Screen> {
    screens.sort_by(|a, b| {
        a.area.x.total_cmp(&b.area.x).then(a.area.y.total_cmp(&b.area.y)).then(a.name.cmp(&b.name))
    });
    for (at, screen) in screens.iter_mut().enumerate() {
        screen.number = at + 1;
    }
    screens
}

/// The screen a place is on, else the nearest one.
pub fn screen_at(screens: &[Screen], x: f64, y: f64) -> Option<&Screen> {
    screens.iter().find(|s| s.area.has(x, y)).or_else(|| {
        screens.iter().min_by(|a, b| {
            let far = |s: &Screen| {
                let dx = (s.area.x - x).max(x - s.area.right()).max(0.0);
                let dy = (s.area.y - y).max(y - s.area.bottom()).max(0.0);
                dx * dx + dy * dy
            };
            far(a).total_cmp(&far(b))
        })
    })
}

/// The screen most of a rectangle is on.
pub fn screen_of<'a>(screens: &'a [Screen], area: &Rect) -> Option<&'a Screen> {
    screens
        .iter()
        .filter_map(|s| s.area.cut(area).map(|both| (both.area(), s)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s)
        .or_else(|| {
            let (x, y) = area.middle();
            screen_at(screens, x, y)
        })
}

/// The rectangle around all screens.
pub fn desktop(screens: &[Screen]) -> Rect {
    screens.iter().fold(Rect::default(), |all, s| all.join(&s.area))
}

/// A place that is on a screen for certain: a place between two screens goes to the nearest one.
pub fn onto_a_screen(screens: &[Screen], x: f64, y: f64) -> (f64, f64) {
    match screen_at(screens, x, y) {
        Some(s) => (x.clamp(s.area.x, s.area.right() - 1.0), y.clamp(s.area.y, s.area.bottom() - 1.0)),
        None => (x, y),
    }
}

/// A screen as the desktop counts it and in the real pixels Windows counts in.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub screen: Screen,
    pub real: Rect,
}

/// Windows counts every screen in real pixels, whatever its scaling. Here a screen is as large as
/// its programs believe (a button is as large on a sharp screen as on another one), so the screens
/// have to be put beside each other anew: each where it touches one that has its place already.
/// Given are name, real pixels, scale and whether it is the main one.
pub fn arranged(screens: Vec<(String, Rect, f64, bool)>) -> Vec<Placed> {
    let mut open = screens;
    let mut done: Vec<Placed> = Vec::new();
    while !open.is_empty() {
        // Where a screen goes that touches one that is placed.
        let beside = |(_, r, scale, _): &(String, Rect, f64, bool)| -> Option<(f64, f64)> {
            let (w, h) = ((r.w / scale).round(), (r.h / scale).round());
            done.iter().find_map(|p| {
                let (o, a, k) = (&p.real, &p.screen.area, p.screen.scale);
                // What sticks out at the start is counted in its own pixels.
                let along = |from: f64, to: f64, start: f64| (start + (to - from) / if to >= from { k } else { *scale }).round();
                let (level, over) = (r.y < o.bottom() && r.bottom() > o.y, r.x < o.right() && r.right() > o.x);
                let near = |a: f64, b: f64| (a - b).abs() < 2.0;
                match () {
                    _ if level && near(r.x, o.right()) => Some((a.right(), along(o.y, r.y, a.y))),
                    _ if level && near(r.right(), o.x) => Some((a.x - w, along(o.y, r.y, a.y))),
                    _ if over && near(r.y, o.bottom()) => Some((along(o.x, r.x, a.x), a.bottom())),
                    _ if over && near(r.bottom(), o.y) => Some((along(o.x, r.x, a.x), a.y - h)),
                    _ => None,
                }
            })
        };
        // The main one first, then what touches one that is placed.
        let next = open.iter().position(|s| if done.is_empty() { s.3 } else { beside(s).is_some() }).unwrap_or(0);
        let place = beside(&open[next]);
        let (name, real, scale, main) = open.remove(next);
        let (x, y) = place.unwrap_or(((real.x / scale).round(), (real.y / scale).round()));
        let mut area = Rect::new(x, y, (real.w / scale).round(), (real.h / scale).round());
        // Whatever happens, no two lie over each other.
        while let Some(under) = done.iter().find(|p| p.screen.area.cut(&area).is_some()) {
            area.x = under.screen.area.right();
        }
        done.push(Placed { screen: Screen { number: 0, name, area, scale, main }, real });
    }
    let order = ordered(done.iter().map(|p| p.screen.clone()).collect());
    order.into_iter().filter_map(|screen| done.iter().find(|p| p.screen.area == screen.area).map(|p| Placed { real: p.real, screen })).collect()
}

/// From real pixels to the desktop and back.
#[derive(Clone, Debug, Default)]
pub struct Layout(pub Vec<Placed>);

impl Layout {
    /// The screen most of a rectangle of real pixels is on.
    pub fn on(&self, real: &Rect) -> Option<&Placed> {
        let far = |p: &&Placed| {
            let (x, y) = real.middle();
            let (dx, dy) = ((p.real.x - x).max(x - p.real.right()).max(0.0), (p.real.y - y).max(y - p.real.bottom()).max(0.0));
            dx.hypot(dy)
        };
        self.0.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    pub fn units(&self, real: &Rect) -> Rect {
        self.on(real).map_or(*real, |p| p.units(real))
    }

    /// The real pixel of a place on the desktop.
    pub fn real(&self, x: f64, y: f64) -> (f64, f64) {
        let screens: Vec<Screen> = self.0.iter().map(|p| p.screen.clone()).collect();
        let Some(p) = screen_at(&screens, x, y).and_then(|s| self.0.iter().find(|p| p.screen.number == s.number)) else { return (x, y) };
        p.pixel(x, y)
    }
}

impl Placed {
    pub fn units(&self, real: &Rect) -> Rect {
        if real.is_empty() {
            return Rect::default();
        }
        let (k, a) = (self.screen.scale, self.screen.area);
        Rect::new((real.x - self.real.x) / k + a.x, (real.y - self.real.y) / k + a.y, real.w / k, real.h / k)
    }

    pub fn pixel(&self, x: f64, y: f64) -> (f64, f64) {
        let (k, a) = (self.screen.scale, self.screen.area);
        ((x - a.x) * k + self.real.x, (y - a.y) * k + self.real.y)
    }
}

/// The corners a pointer can be pushed into: where the desktop ends on two sides. Where another
/// screen follows, the pointer only passes by. Each is the outermost point of its screen.
pub fn corners(screens: &[Screen]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for screen in screens {
        let a = screen.area;
        for (x, across) in [(a.x, -3.0), (a.right(), 3.0)] {
            for (y, down) in [(a.y, -3.0), (a.bottom(), 3.0)] {
                let next = |x: f64, y: f64| screens.iter().any(|s| s.area.has(x, y));
                // From a little inside, so that the neighbour above is not met by looking aside.
                if !next(x + across, y - down) && !next(x - across, y + down) {
                    out.push((x, y));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, x: f64, y: f64, w: f64, h: f64) -> Screen {
        Screen { number: 0, name: name.into(), area: Rect::new(x, y, w, h), scale: 1.0, main: x == 0.0 }
    }

    #[test]
    fn screens_of_different_sharpness_stand_beside_each_other() {
        let r = Rect::new;
        let all = vec![
            (String::from("left"), r(-1920.0, 200.0, 1920.0, 1080.0), 1.0, false),
            (String::from("main"), r(0.0, 0.0, 3840.0, 2160.0), 2.0, true),
            (String::from("right"), r(3840.0, 0.0, 2560.0, 1440.0), 1.25, false),
            (String::from("above"), r(0.0, -1440.0, 2560.0, 1440.0), 1.25, false),
        ];
        let layout = Layout(arranged(all));
        let area = |name: &str| layout.0.iter().find(|p| p.screen.name == name).unwrap().screen.area;
        assert_eq!(area("main"), r(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(area("left"), r(-1920.0, 100.0, 1920.0, 1080.0));
        assert_eq!(area("right"), r(1920.0, 0.0, 2048.0, 1152.0));
        assert_eq!(area("above"), r(0.0, -1152.0, 2048.0, 1152.0));
        assert_eq!(layout.0.iter().map(|p| p.screen.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
        // A button in the middle of the sharp screen, and back.
        let button = layout.units(&r(2000.0, 1000.0, 200.0, 60.0));
        assert_eq!(button, r(1000.0, 500.0, 100.0, 30.0));
        assert_eq!(layout.real(1000.0, 500.0), (2000.0, 1000.0));
        assert_eq!(layout.real(1920.0, 0.0), (3840.0, 0.0));
        assert_eq!(layout.units(&r(3965.0, 125.0, 125.0, 25.0)), r(2020.0, 100.0, 100.0, 20.0));
        // Corners in the middle are ways through here as well.
        let two = Layout(arranged(vec![(String::from("a"), r(0.0, 0.0, 3840.0, 2160.0), 2.0, true), (String::from("b"), r(3840.0, 0.0, 1920.0, 1080.0), 1.0, false)]));
        let screens: Vec<Screen> = two.0.iter().map(|p| p.screen.clone()).collect();
        assert_eq!(corners(&screens).len(), 4);
        // Nothing touches: they still do not lie over each other.
        let apart = arranged(vec![(String::from("a"), r(0.0, 0.0, 1920.0, 1080.0), 1.0, true), (String::from("b"), r(2500.0, 0.0, 3840.0, 2160.0), 2.0, false)]);
        assert!(apart[0].screen.area.cut(&apart[1].screen.area).is_none());
    }

    #[test]
    fn only_corners_at_the_end_of_the_desktop_stop_a_pointer() {
        let one = screen("a", 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(corners(std::slice::from_ref(&one)).len(), 4);
        // The same height side by side: the four in the middle are ways through.
        let two = [one.clone(), screen("b", 1920.0, 0.0, 1920.0, 1080.0)];
        assert_eq!(corners(&two), [(0.0, 0.0), (0.0, 1080.0), (3840.0, 0.0), (3840.0, 1080.0)]);
        // The second one stands lower and is smaller: its lower corner to the left ends at the first one's side.
        let lower = [one, screen("b", 1920.0, 200.0, 800.0, 600.0)];
        assert_eq!(corners(&lower), [(0.0, 0.0), (0.0, 1080.0), (1920.0, 0.0), (1920.0, 1080.0), (2720.0, 200.0), (2720.0, 800.0)]);
    }

    #[test]
    fn screens_are_counted_from_the_left_also_left_of_the_main_one() {
        let all = ordered(vec![screen("main", 0.0, 0.0, 1920.0, 1080.0), screen("left", -1280.0, 56.0, 1280.0, 1024.0), screen("right", 1920.0, -200.0, 1080.0, 1920.0)]);
        assert_eq!(all.iter().map(|s| (s.number, s.name.as_str())).collect::<Vec<_>>(), [(1, "left"), (2, "main"), (3, "right")]);
        assert_eq!(desktop(&all), Rect::new(-1280.0, -200.0, 4280.0, 1920.0));
        assert_eq!(screen_at(&all, -5.0, 100.0).unwrap().name, "left");
        assert_eq!(screen_at(&all, 2000.0, -100.0).unwrap().name, "right");
        // Above the main screen there is nothing: the nearest one is taken.
        assert_eq!(screen_at(&all, 500.0, -50.0).unwrap().name, "main");
        assert_eq!(onto_a_screen(&all, 500.0, -50.0), (500.0, 0.0));
        // A window over two screens belongs to the one that shows more of it.
        assert_eq!(screen_of(&all, &Rect::new(-100.0, 100.0, 900.0, 500.0)).unwrap().name, "main");
    }

    #[test]
    fn what_a_window_covers_is_taken_away() {
        let whole = Rect::new(0.0, 0.0, 100.0, 100.0);
        let left = uncovered(whole, &[Rect::new(0.0, 0.0, 100.0, 40.0), Rect::new(50.0, 40.0, 100.0, 100.0)]);
        assert_eq!(left.iter().map(Rect::area).sum::<f64>(), 50.0 * 60.0);
        assert!(uncovered(whole, &[Rect::new(-5.0, -5.0, 200.0, 200.0)]).is_empty());
        assert_eq!(uncovered(whole, &[Rect::new(200.0, 0.0, 10.0, 10.0)]), vec![whole]);
    }

    #[test]
    fn places_inside_go_both_ways() {
        let area = Rect::new(-1280.0, 56.0, 1280.0, 1024.0);
        assert_eq!(area.inside(500.0, 250.0), (-640.0, 312.0));
        let (x, y) = area.thousandth(-640.0, 312.0);
        assert!((x - 500.0).abs() < 1e-9 && (y - 250.0).abs() < 1e-9);
    }
}

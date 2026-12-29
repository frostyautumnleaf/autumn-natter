//! Where on the screen there is room for words: near what they are about, and over nothing that is
//! to be seen.

use super::geometry::Rect;

/// Something the words are not to cover, and how much it matters.
pub type Taken = (Rect, f64);

const STEP: f64 = 20.0;
const GAP: f64 = 14.0;

/// How far two areas are apart; 0 when they touch.
fn apart(a: &Rect, b: &Rect) -> f64 {
    let x = (b.x - a.right()).max(a.x - b.right()).max(0.0);
    let y = (b.y - a.bottom()).max(a.y - b.bottom()).max(0.0);
    x.hypot(y)
}

/// The best place for words of this size on a screen.
pub fn place(size: (f64, f64), about: &Rect, screen: &Rect, taken: &[Taken]) -> Rect {
    let (w, h) = (size.0.min(screen.w), size.1.min(screen.h));
    // A panel may lie at every edge.
    let edge = |room: f64, by: f64| if room > 2.0 * by { by } else { 0.0 };
    let (dx, dy) = (edge(screen.w - w, 12.0), edge(screen.h - h, 40.0));
    let (left, right) = (screen.x + dx, screen.right() - w - dx);
    let (top, bottom) = (screen.y + dy, screen.bottom() - h - dy);
    let within = |x: f64, y: f64| Rect::new(x.min(right).max(left).round(), y.min(bottom).max(top).round(), w, h);
    // Right beside it first, so that among equally good places these are taken.
    let mut spots = vec![
        within(about.right() + GAP, about.y),
        within(about.x, about.bottom() + GAP),
        within(about.x - w - GAP, about.y),
        within(about.x, about.y - h - GAP),
    ];
    let mut y = top;
    while y <= bottom {
        let mut x = left;
        while x <= right {
            spots.push(within(x, y));
            x += STEP;
        }
        y += STEP;
    }
    let near: Vec<&Taken> = taken.iter().filter(|(area, _)| area.cut(screen).is_some()).collect();
    let (whole, far) = ((w * h).max(1.0), screen.w.hypot(screen.h).max(1.0));
    let mut best = (f64::MAX, spots[0]);
    for spot in spots {
        let mut cost = 1.5 * (apart(&spot, about) - GAP).max(0.0) / far;
        let wide = spot.grow(4.0);
        for (area, matters) in &near {
            if cost >= best.0 {
                break;
            }
            if let Some(over) = wide.cut(area) {
                // Even a small word that is covered cannot be read any more.
                cost += matters * (4.0 * over.area() / whole + 0.25 * over.area() / area.area().max(1.0));
            }
        }
        if cost < best.0 - 1e-9 {
            best = (cost, spot);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1600.0, h: 900.0 };

    #[test]
    fn words_stand_beside_what_they_are_about() {
        let button = Rect::new(300.0, 300.0, 100.0, 30.0);
        assert_eq!(place((200.0, 50.0), &button, &SCREEN, &[(button, 2.0)]), Rect::new(414.0, 300.0, 200.0, 50.0));
        // Something is there: below it.
        let next = (Rect::new(410.0, 290.0, 300.0, 50.0), 1.0);
        assert_eq!(place((200.0, 50.0), &button, &SCREEN, &[(button, 2.0), next]), Rect::new(300.0, 344.0, 200.0, 50.0));
        // At the edge of the screen it stays whole.
        let last = Rect::new(1500.0, 860.0, 90.0, 30.0);
        let at = place((200.0, 50.0), &last, &SCREEN, &[(last, 2.0)]);
        assert!(at.cut(&last).is_none() && SCREEN.share_in(&at) <= 1.0 && at.right() <= 1600.0 && at.bottom() <= 900.0, "{at:?}");
    }

    #[test]
    fn a_full_window_is_left_alone_when_there_is_room_beside_it() {
        // Rows of text fill the window; the desktop to the right of it is empty.
        let rows: Vec<Taken> = (0..40).map(|n| (Rect::new(20.0, 20.0 + 21.0 * f64::from(n), 960.0, 18.0), 1.0)).collect();
        let at = place((240.0, 80.0), &Rect::new(500.0, 400.0, 24.0, 24.0), &SCREEN, &rows);
        assert!(at.x >= 980.0 && at.x < 1020.0 && (at.y - 400.0).abs() < 120.0, "{at:?}");
    }

    #[test]
    fn it_is_found_at_once_and_on_every_screen() {
        let left = Rect::new(-1920.0, -200.0, 1920.0, 1080.0);
        let many: Vec<Taken> = (0..600).map(|n| (Rect::new(-1900.0 + f64::from(n % 30) * 62.0, -190.0 + f64::from(n / 30) * 52.0, 50.0, 40.0), 1.0)).collect();
        let started = std::time::Instant::now();
        let at = place((300.0, 60.0), &Rect::new(-900.0, 300.0, 50.0, 20.0), &left, &many);
        assert!(at.x >= left.x && at.right() <= left.right() && at.y >= left.y && at.bottom() <= left.bottom(), "{at:?}");
        assert!(started.elapsed() < std::time::Duration::from_millis(700), "{:?}", started.elapsed());
        // More words than screen.
        assert_eq!(place((3000.0, 2000.0), &left, &left, &[]), Rect::new(left.x, left.y, left.w, left.h));
    }
}

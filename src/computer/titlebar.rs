//! The buttons of a title bar the desktop draws. They belong to no program, so no program tells of
//! them; they are found in the picture as the small signs at the end of the bar.

use super::element::{Role, States, Window};
use super::geometry::Rect;
use super::picture::Picture;
use super::tidy::Item;
use image::RgbaImage;

/// Which buttons there are, from the left, as KWin writes them: I smaller, A larger, X close.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub left: String,
    pub right: String,
}

impl Default for Order {
    fn default() -> Order {
        Order { left: String::new(), right: "IAX".into() }
    }
}

impl Order {
    /// As the user has set it in KDE.
    pub fn of_user() -> Order {
        let folder = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")));
        folder.and_then(|f| std::fs::read_to_string(f.join("kwinrc")).ok()).map_or_else(Order::default, |text| Order::read(&text))
    }

    fn read(text: &str) -> Order {
        let mut order = Order::default();
        let mut here = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                here = line == "[org.kde.kdecoration2]";
            } else if let Some((name, value)) = line.split_once('=').filter(|_| here) {
                match name.trim() {
                    "ButtonsOnLeft" => order.left = value.trim().into(),
                    "ButtonsOnRight" => order.right = value.trim().into(),
                    _ => {}
                }
            }
        }
        order
    }
}

/// The strip above the contents of a window, when the desktop has drawn one.
pub fn strip(window: &Window) -> Option<Rect> {
    let high = window.inside.y - window.frame.y;
    ((16.0..=64.0).contains(&high) && window.frame.w > 80.0).then(|| Rect::new(window.frame.x, window.frame.y, window.frame.w, high))
}

fn called(letter: char) -> Option<&'static str> {
    match letter {
        'I' => Some("Minimize window"),
        'A' => Some("Maximize window"),
        'X' => Some("Close window"),
        _ => None,
    }
}

/// Small signs at one end of the strip, the outermost first: their columns.
fn signs(image: &RgbaImage, from_right: bool) -> Vec<(u32, u32)> {
    let (w, h) = image.dimensions();
    let look = w.min(h * 8);
    let column = |n: u32| if from_right { w - 1 - n } else { n };
    let (top, bottom) = (h / 6, h - h / 6);
    // The colour most of this end has.
    let mut counts = std::collections::HashMap::new();
    for n in 0..look {
        for y in (top..bottom).step_by(2) {
            let p = image.get_pixel(column(n), y).0;
            *counts.entry([p[0] >> 3, p[1] >> 3, p[2] >> 3]).or_insert(0u32) += 1;
        }
    }
    let Some(ground) = counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c) else { return Vec::new() };
    let inked = |n: u32| {
        (top..bottom).any(|y| {
            let p = image.get_pixel(column(n), y).0;
            (0..3).map(|c| (i32::from(p[c]) - (i32::from(ground[c]) << 3) - 4).abs()).max().unwrap_or(0) > 60
        })
    };
    let mut found: Vec<(u32, u32)> = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    for n in 0..look {
        if inked(n) {
            run = Some(run.map_or((n, n), |(a, _)| (a, n)));
        }
        let ended = run.filter(|(_, b)| n - b > (h / 6).max(3) || n + 1 == look);
        if let Some((a, b)) = ended {
            let wide = b - a + 1;
            // A long run is the title; a wide gap means that the signs are over.
            let far = found.last().map_or(a > h * 2, |(_, last)| a - last > h * 2);
            if wide > h || far {
                break;
            }
            // The edge of the window is no sign.
            if wide >= h / 5 && !(a == 0 && wide < 4) {
                found.push((a, b));
            }
            run = None;
        }
    }
    found.into_iter().map(|(a, b)| if from_right { (w - 1 - b, w - 1 - a) } else { (a, b) }).collect()
}

/// The buttons that can be told for sure.
pub fn buttons(picture: &Picture, window: &Window, order: &Order) -> Vec<Item> {
    let Some(strip) = strip(window) else { return Vec::new() };
    let Some(part) = picture.cut(&strip) else { return Vec::new() };
    let mut items = Vec::new();
    for from_right in [true, false] {
        let letters: Vec<char> = if from_right { order.right.chars().rev().collect() } else { order.left.chars().collect() };
        let letters: Vec<char> = letters.into_iter().filter(|c| *c != '_').collect();
        if letters.iter().all(|c| called(*c).is_none()) {
            continue;
        }
        let found = signs(&part.image, from_right);
        // A dialog has fewer: then only the outermost is sure.
        let sure = if found.len() == letters.len() { found.len() } else { found.len().min(1) };
        for (letter, (a, b)) in letters.iter().zip(&found).take(sure) {
            let Some(name) = called(*letter) else { continue };
            let middle = part.desktop(&Rect::new(f64::from(a + b) / 2.0, 0.0, 1.0, 1.0)).x;
            let half = strip.h / 2.0 - 3.0;
            items.push(Item { role: Role::Button, name: name.into(), at: Rect::new(middle - half, strip.y + 3.0, half * 2.0, half * 2.0), states: States::default(), group: vec!["title bar".into()], ..Item::default() });
        }
    }
    items.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn bar(signs: &[u32]) -> (Picture, Window) {
        let mut image = RgbaImage::from_pixel(400, 200, Rgba([240, 240, 240, 255]));
        let mut ink = |x: u32, w: u32| (12..24).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgba([40, 40, 40, 255]))));
        ink(150, 90);
        for at in signs {
            ink(*at, 11);
        }
        let area = Rect::new(100.0, 50.0, 400.0, 200.0);
        (Picture { image, area }, Window { frame: area, inside: Rect::new(100.0, 86.0, 400.0, 164.0), ..Window::default() })
    }

    #[test]
    fn the_buttons_are_named_by_their_order() {
        let (picture, window) = bar(&[310, 341, 372]);
        let found = buttons(&picture, &window, &Order::default());
        let names: Vec<(&str, f64)> = found.iter().map(|b| (b.name.as_str(), b.at.middle().0.round())).collect();
        assert_eq!(names, [("Minimize window", 415.0), ("Maximize window", 446.0), ("Close window", 477.0)]);
        // A dialog has only one; the title beside it is none.
        let (picture, window) = bar(&[372]);
        assert_eq!(buttons(&picture, &window, &Order::default()).iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Close window"]);
        // And a program that draws its own bar has none of these.
        assert!(buttons(&picture, &Window { inside: window.frame, ..window }, &Order::default()).is_empty());
    }

    #[test]
    fn the_users_order_is_read() {
        let order = Order::read("[Windows]\nButtonsOnRight=Z\n[org.kde.kdecoration2]\nButtonsOnLeft=XIA\nButtonsOnRight=H\n");
        assert_eq!(order, Order { left: "XIA".into(), right: "H".into() });
        let (picture, window) = bar(&[10, 41, 72]);
        let found = buttons(&picture, &window, &order);
        assert_eq!(found.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Close window", "Minimize window", "Maximize window"]);
    }
}

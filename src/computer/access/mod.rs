//! Reading what is in the windows, as the system's accessibility service tells it.

use super::geometry::Rect;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(test, not(target_os = "linux")))]
pub mod tree;
#[cfg(windows)]
pub mod windows;

/// The part of a thing that is in sight in the part around it, which cuts it off at its edges: only
/// there a click meets it. A sliver at the edge counts as out of sight. `strips`: things that are
/// out of sight are laid as thin strips along the edge, as Chrome does on macOS.
pub(crate) fn visible(at: &Rect, clip: &Rect, strips: bool) -> Option<Rect> {
    const THIN: f64 = 3.5;
    let part = at.cut(clip)?;
    let sliver = |from: f64, to: f64, whole: f64, start: f64, end: f64| (strips || to - from < whole - 0.5) && to - from < THIN && (to <= start + THIN || from >= end - THIN);
    let gone = sliver(part.y, part.bottom(), at.h, clip.y, clip.bottom()) || sliver(part.x, part.right(), at.w, clip.x, clip.right());
    (!gone).then_some(part)
}

/// "3" for 3.0, "0.25" for 0.25.
pub(crate) fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "previewLabel" as "preview label"; names that say nothing give nothing.
pub(crate) fn readable(id: &str) -> String {
    let last = id.rsplit(['.', '/', ':']).next().unwrap_or("");
    let mut words = String::new();
    let mut low = false;
    for c in last.chars() {
        if c == '_' || c == '-' {
            words.push(' ');
            low = false;
        } else {
            if c.is_uppercase() && low {
                words.push(' ');
            }
            low = c.is_lowercase();
            words.extend(c.to_lowercase());
        }
    }
    let words = words.trim().to_string();
    let says_nothing = words.is_empty()
        || words.starts_with('q')
        || words.chars().any(|c| c.is_ascii_digit())
        || ["widget", "frame", "label", "button", "tool button", "push button", "item"].contains(&words.as_str());
    if says_nothing {
        String::new()
    } else {
        words
    }
}

/// How far something is, in the words of the list.
pub(crate) fn amount(role: super::element::Role, now: f64, least: f64, most: f64) -> String {
    use super::element::Role;
    match role {
        Role::Progress if most > least => format!("{}%", ((now - least) / (most - least) * 100.0).round()),
        Role::Slider if most > least => format!("{} of {}", number(now), number(most)),
        _ => number(now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_goes_to_the_part_that_is_in_sight() {
        let list = Rect::new(20.0, 248.0, 300.0, 140.0);
        let part = |y: f64, h: f64, strips| visible(&Rect::new(20.0, y, 283.0, h), &list, strips);
        assert_eq!(part(300.0, 24.0, false), Some(Rect::new(20.0, 300.0, 283.0, 24.0)));
        // The last row, half below the edge.
        assert_eq!(part(378.0, 24.0, false), Some(Rect::new(20.0, 378.0, 283.0, 10.0)));
        assert_eq!(part(386.0, 24.0, false), None);
        assert_eq!(part(500.0, 24.0, false), None);
        // A thin line that is all there, and what Chrome makes of a row out of sight.
        assert!(part(386.0, 2.0, false).is_some() && part(386.0, 2.0, true).is_none() && part(300.0, 2.0, true).is_some());
    }

    #[test]
    fn names_for_programmers_become_readable() {
        assert_eq!(readable("OBSBasic.centralwidget.previewContainer.preview"), "preview");
        assert_eq!(readable("MainWindow.zoomSlider"), "zoom slider");
        assert_eq!(readable("QWidget"), "");
        assert_eq!(readable("widget_12"), "");
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(number(3.0), "3");
        assert_eq!(number(0.25), "0.25");
        assert_eq!(number(100.0), "100");
    }

    #[test]
    fn amounts_say_what_is_the_whole() {
        use super::super::element::Role;
        assert_eq!(amount(Role::Progress, 30.0, 0.0, 120.0), "25%");
        assert_eq!(amount(Role::Slider, 20.0, 0.0, 100.0), "20 of 100");
        assert_eq!(amount(Role::Number, 7.5, 0.0, 10.0), "7.5");
    }
}

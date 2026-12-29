//! Reading what is in the windows, as the system's accessibility service tells it.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(test, not(target_os = "linux")))]
pub mod tree;
#[cfg(windows)]
pub mod windows;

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

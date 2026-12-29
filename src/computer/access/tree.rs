//! Going through what a window tells, level by level, the same way for Windows and macOS: what is
//! out of sight is counted and not gone into, and there is an end to everything.

use super::super::element::{Element, Role, Told};
use super::super::geometry::Rect;
use super::visible;
use std::time::Instant;

/// More things than this in one window are not read; the rest is counted as "beyond".
pub const MOST: usize = 1800;
const DEEPEST: usize = 64;
const ANYWHERE: Rect = Rect::new(-1e6, -1e6, 2e6, 2e6);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Yes,
    /// It is there, further down or further up.
    Scrolled,
    /// It is not there for the user.
    No,
}

/// What one thing says of itself.
#[derive(Clone, Debug, Default)]
pub struct Said {
    pub element: Element,
    pub shown: Shown,
    /// What lies in it is cut off at its edge.
    pub cuts: bool,
    /// Nothing worth reading lies in it.
    pub leaf: bool,
    /// Rows further up or down that were not even asked for.
    pub more: usize,
}

pub trait Tree {
    type Node;
    /// What lies directly in a thing.
    fn below(&self, node: &Self::Node) -> Vec<(Self::Node, Said)>;
}

struct Step<N> {
    node: N,
    index: Option<usize>,
    /// The part of the desktop where something in it can be seen.
    clip: Rect,
    /// The button it hangs below.
    over: Option<Rect>,
}

pub fn walk<T: Tree>(tree: &T, root: T::Node, inside: Rect, until: Instant) -> Told {
    let mut told = Told::default();
    let mut level = vec![Step { node: root, index: None, clip: inside, over: None }];
    for _ in 0..DEEPEST {
        let mut below = Vec::new();
        for step in level {
            if told.elements.len() >= MOST || Instant::now() >= until {
                told.beyond += 1;
                continue;
            }
            for (node, said) in tree.below(&step.node) {
                let mut element = said.element;
                let at = element.at;
                let part = visible(&at, &step.clip, cfg!(target_os = "macos"));
                // A list that is folded out below its button lies over everything.
                element.popup |= matches!(element.role, Role::List | Role::Menu | Role::Tooltip) && step.over.is_some_and(|over| !at.is_empty() && at.share_in(&over.grow(4.0)) < 0.5 && over.share_in(&at) < 0.5);
                let seen = element.popup || at.is_empty() || part.is_some();
                if said.shown == Shown::No {
                    continue;
                }
                if said.shown == Shown::Scrolled || !seen {
                    told.beyond += 1;
                    if let Some(parent) = step.index {
                        told.elements[parent].partly = true;
                    }
                    continue;
                }
                if told.elements.len() >= MOST {
                    told.beyond += 1;
                    continue;
                }
                if let Some(part) = part.filter(|_| !element.popup && !at.is_empty()) {
                    element.at = part;
                }
                element.parent = step.index;
                element.partly |= said.more > 0;
                told.beyond += said.more;
                let index = told.elements.len();
                let clip = if element.popup {
                    if at.is_empty() { ANYWHERE } else { at }
                } else if said.cuts && !at.is_empty() {
                    at.cut(&step.clip).unwrap_or(step.clip)
                } else {
                    step.clip
                };
                let over = matches!(element.role, Role::Choice | Role::Toggle | Role::Button | Role::MenuItem | Role::Menu | Role::TextBox).then_some(at).filter(|r| !r.is_empty());
                told.elements.push(element);
                if !said.leaf {
                    below.push(Step { node, index: Some(index), clip, over });
                }
            }
        }
        if below.is_empty() {
            break;
        }
        level = below;
    }
    told
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// name, role, place, what lies in it
    struct Thing(&'static str, Role, Rect, Shown, Vec<Thing>);

    struct Shelf;

    impl Tree for Shelf {
        type Node = *const Thing;
        fn below(&self, node: &Self::Node) -> Vec<(Self::Node, Said)> {
            let thing = unsafe { &**node };
            thing.4.iter().map(|t| (std::ptr::from_ref(t), Said { element: Element { name: t.0.into(), role: t.1, at: t.2, ..Element::default() }, shown: t.3, cuts: t.1 == Role::List, leaf: t.4.is_empty(), more: 0 })).collect()
        }
    }

    #[test]
    fn only_what_is_in_sight_is_told() {
        let r = Rect::new;
        let rows = (0..100).map(|n| Thing("row", Role::Item, r(10.0, 100.0 + 20.0 * f64::from(n), 200.0, 20.0), Shown::Yes, vec![])).collect();
        let window = Thing(
            "window",
            Role::Window,
            r(0.0, 0.0, 400.0, 400.0),
            Shown::Yes,
            vec![
                Thing("list", Role::List, r(10.0, 100.0, 200.0, 100.0), Shown::Yes, rows),
                Thing("choice", Role::Choice, r(250.0, 100.0, 100.0, 24.0), Shown::Yes, vec![Thing("", Role::List, r(250.0, 124.0, 100.0, 400.0), Shown::Yes, vec![Thing("last", Role::Item, r(250.0, 480.0, 100.0, 20.0), Shown::Yes, vec![])])]),
                Thing("hidden page", Role::Panel, r(0.0, 0.0, 400.0, 400.0), Shown::No, vec![Thing("never", Role::Button, r(0.0, 0.0, 10.0, 10.0), Shown::Yes, vec![])]),
                Thing("further down", Role::Button, r(0.0, 900.0, 40.0, 20.0), Shown::Scrolled, vec![]),
            ],
        );
        let told = walk(&Shelf, std::ptr::from_ref(&window), window.2, Instant::now() + Duration::from_secs(1));
        let names: Vec<&str> = told.elements.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["list", "choice", "row", "row", "row", "row", "row", "", "last"]);
        assert_eq!(told.beyond, 96);
        assert!(told.elements[0].partly && told.elements[7].popup && told.elements[8].parent == Some(7));
        // No time left: nothing is read, and it says so.
        let told = walk(&Shelf, std::ptr::from_ref(&window), window.2, Instant::now());
        assert_eq!((told.elements.len(), told.beyond), (0, 1));
    }
}

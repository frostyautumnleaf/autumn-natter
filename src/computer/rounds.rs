//! Notices when the model goes round in circles: it opens a menu, closes it and opens it again,
//! and each time everything looks as it did. Small models never get out of that by themselves.

use std::collections::VecDeque;

/// The longest round that is recognised, in steps.
const LONGEST: usize = 6;
/// After so many equal rounds the model is told, and after so many its next one is not made.
const TELL: usize = 3;
const REFUSE: usize = 5;
/// Waiting for something is the same step many times, and often right.
const PATIENCE: usize = 10;
/// So many refused steps in a row, and the answer ends.
const ENOUGH: usize = 5;

struct Step {
    act: String,
    /// What the desktop showed after it.
    state: u64,
    waits: bool,
}

#[derive(Default)]
pub struct Rounds {
    past: VecDeque<Step>,
    refused: usize,
}

impl Rounds {
    /// How many steps the round has that was made most often just now, and how often.
    fn latest(&self) -> (usize, usize) {
        let n = self.past.len();
        let same = |a: &Step, b: &Step| a.act == b.act && a.state == b.state;
        let mut best = (0, 1);
        for long in 1..=LONGEST.min(n / 2) {
            let again = (0..n - long).take_while(|i| same(&self.past[n - 1 - i], &self.past[n - 1 - i - long])).count();
            let times = again / long + 1;
            if times > best.1 {
                best = (long, times);
            }
        }
        best
    }

    fn most(&self, long: usize, times: usize) -> usize {
        if self.past.iter().rev().take(long).any(|one| one.waits) { times * PATIENCE } else { times }
    }

    /// Whether this step would only begin the same round once more.
    pub fn refuses(&mut self, act: &str) -> bool {
        let (long, times) = self.latest();
        let refused = long > 0 && times >= self.most(long, REFUSE) && self.past[self.past.len() - long].act == act;
        self.refused = if refused { self.refused + 1 } else { 0 };
        refused
    }

    /// The model does not listen: its answer had better end.
    pub fn hopeless(&self) -> bool {
        self.refused >= ENOUGH
    }

    /// A step was made. How often its round has been made when the model should hear of it.
    pub fn made(&mut self, act: String, state: u64, waits: bool) -> Option<usize> {
        self.past.push_back(Step { act, state, waits });
        if self.past.len() > LONGEST * REFUSE * PATIENCE {
            self.past.pop_front();
        }
        let (long, times) = self.latest();
        (long > 0 && times >= self.most(long, TELL)).then_some(times)
    }

    pub fn clear(&mut self) {
        *self = Rounds::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(rounds: &mut Rounds, steps: &[(&str, u64)]) -> Vec<Option<usize>> {
        steps.iter().map(|(act, state)| rounds.made(act.to_string(), *state, act.starts_with("wait"))).collect()
    }

    #[test]
    fn a_menu_opened_and_closed_again_and_again_is_a_circle() {
        let mut rounds = Rounds::default();
        let turn = [("tools", 1), ("clear", 2)];
        assert_eq!(make(&mut rounds, &[("book", 9), ("tools", 1), ("clear", 2), ("tools", 1), ("clear", 2), ("tools", 1)]), [None; 6]);
        assert_eq!(make(&mut rounds, &[("clear", 2)]), [Some(3)]);
        assert!(!rounds.refuses("tools"));
        make(&mut rounds, &turn);
        make(&mut rounds, &turn);
        assert!(!rounds.refuses("scroll"), "something else is free");
        for _ in 0..5 {
            assert!(!rounds.hopeless());
            assert!(rounds.refuses("tools"));
        }
        assert!(rounds.hopeless());
        // Doing something else is a way out of it.
        assert!(!rounds.refuses("scroll"));
        assert!(!rounds.hopeless());
        make(&mut rounds, &[("scroll", 3)]);
        assert!(!rounds.refuses("tools"));
    }

    #[test]
    fn the_same_step_that_leads_on_is_no_circle() {
        let mut rounds = Rounds::default();
        let next: Vec<(&str, u64)> = (0..30).map(|page| ("next page", page)).collect();
        assert!(make(&mut rounds, &next).iter().all(Option::is_none));
        assert!(!rounds.refuses("next page"));
        // Waiting for something long is patience, not a circle.
        let mut rounds = Rounds::default();
        assert!(make(&mut rounds, &[("wait", 1); 25]).iter().all(Option::is_none));
        assert!(!rounds.refuses("wait"));
        make(&mut rounds, &[("wait", 1); 30]);
        assert!(rounds.refuses("wait"));
    }
}

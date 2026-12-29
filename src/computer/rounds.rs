//! Notices when the model goes round in circles: it opens a menu, closes it and opens it again,
//! and each time everything looks as it did. Small models never get out of that by themselves.

use std::collections::VecDeque;

/// The longest round that is recognised, in steps.
const LONGEST: usize = 6;
/// After so many equal rounds the model is told, and after so many its next one is not made.
const TELL: usize = 3;
const REFUSE: usize = 5;
/// Looking and waiting are the same step many times, and often right: they are told later and
/// never refused.
const PATIENCE: usize = 10;
/// So many refused steps in a row, and the answer ends.
const ENOUGH: usize = 5;

#[derive(Clone, Copy, PartialEq)]
pub enum Does {
    Acts,
    Looks,
    Waits,
}

struct Step {
    act: String,
    /// What the desktop showed after it.
    state: u64,
    does: Does,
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

    fn patient(&self, long: usize) -> bool {
        let mut round = self.past.iter().rev().take(long);
        round.clone().any(|one| one.does == Does::Waits) || round.all(|one| one.does == Does::Looks)
    }

    /// Whether this step would only begin the same round once more. `now`: what the desktop shows;
    /// it is asked only when it matters, and when it is something new the step is no repetition.
    pub fn refuses(&mut self, act: &str, now: impl FnOnce() -> u64) -> bool {
        let (long, times) = self.latest();
        let again = long > 0 && times >= REFUSE && !self.patient(long) && self.past[self.past.len() - long].act == act;
        let refused = again && self.past.back().is_some_and(|last| last.state == now());
        self.refused = if refused { self.refused + 1 } else { 0 };
        refused
    }

    /// The model does not listen: its answer had better end.
    pub fn hopeless(&self) -> bool {
        self.refused >= ENOUGH
    }

    /// A step was made. How often its round has been made when the model should hear of it.
    pub fn made(&mut self, act: String, state: u64, does: Does) -> Option<usize> {
        self.past.push_back(Step { act, state, does });
        if self.past.len() > LONGEST * REFUSE * PATIENCE {
            self.past.pop_front();
        }
        let (long, times) = self.latest();
        let most = if self.patient(long) { TELL * PATIENCE } else { TELL };
        (long > 0 && times >= most).then_some(times)
    }

    pub fn clear(&mut self) {
        *self = Rounds::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(rounds: &mut Rounds, steps: &[(&str, u64)]) -> Vec<Option<usize>> {
        steps.iter().map(|(act, state)| rounds.made(act.to_string(), *state, if *act == "wait" { Does::Waits } else if *act == "list" { Does::Looks } else { Does::Acts })).collect()
    }

    #[test]
    fn a_menu_opened_and_closed_again_and_again_is_a_circle() {
        let mut rounds = Rounds::default();
        let turn = [("tools", 1), ("clear", 2)];
        assert_eq!(make(&mut rounds, &[("book", 9), ("tools", 1), ("clear", 2), ("tools", 1), ("clear", 2), ("tools", 1)]), [None; 6]);
        assert_eq!(make(&mut rounds, &[("clear", 2)]), [Some(3)]);
        assert!(!rounds.refuses("tools", || 2));
        make(&mut rounds, &turn);
        make(&mut rounds, &turn);
        assert!(!rounds.refuses("scroll", || 2), "something else is free");
        assert!(!rounds.refuses("tools", || 7), "something came up by itself");
        for _ in 0..5 {
            assert!(!rounds.hopeless());
            assert!(rounds.refuses("tools", || 2));
        }
        assert!(rounds.hopeless());
        // Doing something else is a way out of it.
        assert!(!rounds.refuses("scroll", || 2));
        assert!(!rounds.hopeless());
        make(&mut rounds, &[("scroll", 3)]);
        assert!(!rounds.refuses("tools", || 3));
    }

    #[test]
    fn the_same_step_that_leads_on_is_no_circle() {
        let mut rounds = Rounds::default();
        let next: Vec<(&str, u64)> = (0..30).map(|page| ("next page", page)).collect();
        assert!(make(&mut rounds, &next).iter().all(Option::is_none));
        assert!(!rounds.refuses("next page", || 29));
        // Waiting for something long is patience, not a circle.
        let mut rounds = Rounds::default();
        assert!(make(&mut rounds, &[("wait", 1); 25]).iter().all(Option::is_none));
        assert!(make(&mut rounds, &[("wait", 1); 30]).iter().any(Option::is_some));
        assert!(!rounds.refuses("wait", || 1));
        // Looking alone is allowed; looking between the same two clicks makes them no better.
        let mut rounds = Rounds::default();
        make(&mut rounds, &[("list", 1); 40]);
        assert!(!rounds.refuses("list", || 1));
        for _ in 0..5 {
            make(&mut rounds, &[("tools", 2), ("list", 2), ("clear", 1), ("list", 1)]);
        }
        assert!(rounds.refuses("tools", || 1));
    }
}

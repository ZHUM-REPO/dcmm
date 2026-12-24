//! "Find a broken mod": which of the mods that are on causes a problem?
//!
//! Each round some of the mods are switched off, the player launches the game
//! and says whether the problem is still there. The search assumes that
//! switching more mods on never makes the problem go away. Then the mods,
//! taken in a fixed order, have a shortest beginning that shows the problem,
//! and binary search finds its end: the last mod of it is needed for the
//! problem. If that mod is not enough by itself, it stays on and its partner
//! is looked for among the mods before it, the same way.
//!
//! What to do next is worked out from the answers so far every time, so
//! taking the last answer back is only forgetting it.

use crate::sessions::ModMark;
use serde::{Deserialize, Serialize};

/// What the answers so far lead to. Mods are numbered in the search's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Try with these on and the others off.
    Test(Vec<usize>),
    /// These cause the problem; several only together.
    Found(Vec<usize>),
    /// The problem is there with every one of the mods off.
    NotMods,
}

/// The next step for `count` mods. An answer is `true` when the problem was
/// still there. Answers beyond the end of the search are ignored.
pub fn step(count: usize, answers: &[bool]) -> Step {
    let mut answers = answers.iter().copied();
    // First without any of them: is it the mods at all?
    match answers.next() {
        None => return Step::Test(Vec::new()),
        Some(true) => return Step::NotMods,
        Some(false) => {}
    }
    // Known to be needed; they stay on. `known` alone works, `known` with
    // all of `open` shows the problem.
    let mut known: Vec<usize> = Vec::new();
    let mut open: Vec<usize> = (0..count).collect();
    while !open.is_empty() {
        let (mut works, mut breaks) = (0, open.len());
        while breaks - works > 1 {
            let middle = works + (breaks - works) / 2;
            match answers.next() {
                None => return Step::Test(sorted(&known, &open[..middle])),
                Some(true) => breaks = middle,
                Some(false) => works = middle,
            }
        }
        known.push(open[breaks - 1]);
        open.truncate(breaks - 1);
        if open.is_empty() {
            break; // `known` is exactly what was seen to break
        }
        match answers.next() {
            None => return Step::Test(sorted(&known, &[])),
            Some(true) => break,
            Some(false) => {}
        }
    }
    Step::Found(sorted(&known, &[]))
}

fn sorted(a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = a.iter().chain(b).copied().collect();
    out.sort_unstable();
    out
}

/// How many launches it takes when one mod of `count` is to blame: at least
/// and at most. The window that starts a search uses the same formula.
pub(crate) fn launches(count: usize) -> (usize, usize) {
    match count {
        0 | 1 => (count, count),
        _ => (count.ilog2() as usize + 1, (count - 1).ilog2() as usize + 3),
    }
}

/// A search that is going on (`store/search.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    /// The profile whose mods are looked at.
    pub profile: String,
    /// The mods in question, all of them on when the search began.
    pub mods: Vec<ModMark>,
    /// `true`: the problem was still there.
    pub answers: Vec<bool>,
}

impl Search {
    pub fn step(&self) -> Step {
        step(self.mods.len(), &self.answers)
    }

    /// The mods that are on in this round, by id; at the end of the search
    /// that is everything, as it was before.
    pub fn on(&self) -> Vec<&str> {
        match self.step() {
            Step::Test(on) => on.into_iter().map(|i| self.mods[i].id.as_str()).collect(),
            Step::Found(_) | Step::NotMods => Vec::new(),
        }
    }

    /// The mods to blame, once they are found.
    pub fn culprits(&self) -> Vec<&ModMark> {
        match self.step() {
            Step::Found(found) => found.into_iter().map(|i| &self.mods[i]).collect(),
            _ => Vec::new(),
        }
    }
}

/// What the window shows of a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchView {
    pub mods: Vec<ModMark>,
    /// The mods that are on in this round.
    pub on: Vec<String>,
    /// Answers given so far; the launch now needed is the next one.
    pub answers: usize,
    /// Launches it takes in all if one mod is to blame.
    pub least: usize,
    pub most: usize,
    /// Set when the search is over: the mods to blame, none if the problem
    /// is there without them.
    pub culprits: Option<Vec<ModMark>>,
}

impl From<&Search> for SearchView {
    fn from(search: &Search) -> Self {
        let (least, most) = launches(search.mods.len());
        SearchView {
            mods: search.mods.clone(),
            on: search.on().into_iter().map(str::to_string).collect(),
            answers: search.answers.len(),
            least,
            most,
            culprits: (!matches!(search.step(), Step::Test(_))).then(|| search.culprits().into_iter().cloned().collect()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a whole search: the problem shows when all `culprits` are on.
    fn play(count: usize, culprits: &[usize]) -> (Step, usize) {
        let mut answers = Vec::new();
        loop {
            match step(count, &answers) {
                Step::Test(on) => answers.push(culprits.iter().all(|c| on.contains(c))),
                end => return (end, answers.len()),
            }
            assert!(answers.len() < 100, "the search does not end");
        }
    }

    #[test]
    fn a_single_culprit_is_found_wherever_it_is() {
        for count in 1..=130 {
            let mut range = (usize::MAX, 0);
            for culprit in 0..count {
                let (end, rounds) = play(count, &[culprit]);
                assert_eq!(end, Step::Found(vec![culprit]), "{count} mods");
                range = (range.0.min(rounds), range.1.max(rounds));
            }
            assert_eq!(launches(count), range, "{count} mods");
        }
        // Growing slowly with the number of mods.
        assert_eq!((launches(1), launches(2), launches(8), launches(12).1, launches(100).1), ((1, 1), (2, 3), (4, 5), 6, 9));
        assert_eq!(launches(0), (0, 0));
    }

    #[test]
    fn mods_that_only_break_together_are_all_found() {
        for count in 2..=9 {
            for a in 0..count {
                for b in a + 1..count {
                    assert_eq!(play(count, &[a, b]).0, Step::Found(vec![a, b]), "{count} mods");
                    for c in b + 1..count {
                        assert_eq!(play(count, &[a, b, c]).0, Step::Found(vec![a, b, c]), "{count} mods");
                    }
                }
            }
        }
    }

    #[test]
    fn a_problem_without_the_mods_is_not_theirs() {
        assert_eq!(step(5, &[]), Step::Test(vec![]));
        assert_eq!(step(5, &[true]), Step::NotMods);
        assert_eq!(play(5, &[]).0, Step::NotMods);
    }

    #[test]
    fn one_answer_at_a_time() {
        // Eight mods, the sixth is broken.
        assert_eq!(step(8, &[false]), Step::Test(vec![0, 1, 2, 3]));
        assert_eq!(step(8, &[false, false]), Step::Test(vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(step(8, &[false, false, true]), Step::Test(vec![0, 1, 2, 3, 4]));
        // Found, but is it enough by itself?
        assert_eq!(step(8, &[false, false, true, false]), Step::Test(vec![5]));
        assert_eq!(step(8, &[false, false, true, false, true]), Step::Found(vec![5]));
        // It is not: it stays on while its partner is looked for.
        assert_eq!(step(8, &[false, false, true, false, false]), Step::Test(vec![0, 1, 5]));
        // More answers than questions do no harm.
        assert_eq!(step(8, &[false, false, true, false, true, true, true]), Step::Found(vec![5]));
        assert_eq!(step(1, &[false]), Step::Found(vec![0]), "it was on when the problem was there");
    }

    #[test]
    fn a_search_names_its_mods() {
        let mark = |id: &str| ModMark { id: id.into(), name: id.to_uppercase(), files: String::new() };
        let mut search = Search { profile: "default".into(), mods: vec![mark("a"), mark("b"), mark("c")], answers: vec![] };
        assert!(search.on().is_empty() && search.culprits().is_empty());
        search.answers = vec![false];
        assert_eq!(search.on(), ["a"]);
        search.answers = vec![false, true];
        assert_eq!(search.culprits().iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["A"]);
        let text = serde_json::to_string(&search).unwrap();
        assert_eq!(serde_json::from_str::<Search>(&text).unwrap(), search);
    }
}

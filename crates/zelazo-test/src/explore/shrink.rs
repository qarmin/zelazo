use zelazo_app::App;

use crate::{
    HarnessError,
    explore::{Action, Explore, Problem, Rule},
    harness::Harness,
};

/// At most this many replays: each builds the application afresh and does every step again.
const REPLAYS: usize = 400;

/// What `shrink` left of a failing run.
#[derive(Clone, Debug, PartialEq)]
pub struct Shrunk {
    pub steps: Vec<Action>,
    /// Whether the steps given did show the failure again; when not, `steps` are them unchanged.
    pub reproduced: bool,
    pub replays: usize,
}

/// The fewest of `steps` that still end in `target` (the same rule on the same node, a framework failure with the
/// same code), each try a replay in a harness `build` makes afresh. Steps after the failure go first, then chunks
/// of halving length while one can be left out; at most 400 replays.
pub fn shrink<A: App>(
    build: impl Fn() -> Harness<A>,
    plan: &Explore,
    steps: &[Action],
    target: &Problem,
) -> Result<Shrunk, HarnessError> {
    shrink_checked(build, plan, steps, target, |_| Vec::new())
}

/// `shrink` with the application's check of `explore_checked`.
pub fn shrink_checked<A: App>(
    build: impl Fn() -> Harness<A>,
    plan: &Explore,
    steps: &[Action],
    target: &Problem,
    check: impl Fn(&A) -> Vec<String>,
) -> Result<Shrunk, HarnessError> {
    let mut plan = plan.clone();
    plan.keep_going = true;
    plan.step_ms = 0;
    let mut replays = 0;
    let mut fails_at = |candidate: &[Action]| -> Result<Option<usize>, HarnessError> {
        replays += 1;
        let report = build().replay_checked(candidate, &plan, &check)?;
        Ok(report
            .errors()
            .find(|found| same(found, target))
            .and_then(|found| found.step))
    };
    let Some(at) = fails_at(steps)? else {
        return Ok(Shrunk {
            steps: steps.to_vec(),
            reproduced: false,
            replays: 1,
        });
    };
    let mut current: Vec<Action> = steps.iter().take(at + 1).cloned().collect();
    let mut chunk = current.len() / 2;
    let mut tries = 1;
    while chunk > 0 && tries < REPLAYS {
        let mut start = 0;
        while start < current.len() && tries < REPLAYS {
            let end = (start + chunk).min(current.len());
            let candidate: Vec<Action> = current
                .iter()
                .take(start)
                .chain(current.iter().skip(end))
                .cloned()
                .collect();
            tries += 1;
            match fails_at(&candidate)? {
                Some(at) => current = candidate.into_iter().take(at + 1).collect(),
                None => start += chunk,
            }
        }
        chunk /= 2;
    }
    Ok(Shrunk {
        steps: current,
        reproduced: true,
        replays: tries,
    })
}

fn same(found: &Problem, target: &Problem) -> bool {
    let code = |problem: &Problem| problem.detail.split_whitespace().next().map(str::to_owned);
    found.rule == target.rule
        && match target.rule {
            Rule::Framework => code(found) == code(target),
            _ => found.node == target.node,
        }
}

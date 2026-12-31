//! An explorer that acts the way a person can: it picks only controls that are shown, enabled, inside the window and
//! not under a modal, leaves destructive ones alone, prefers what it has not tried yet, and after every step checks
//! the framework's invariants, general rules of a usable interface and, when given, the application's own check.

mod action;
mod choose;
mod plan;
mod report;
mod rules;
mod shrink;
mod stuck;
mod suspect;
mod tour;

use std::{
    collections::{HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

use action::Done;
pub use action::{Action, Press};
use choose::{Chooser, Scope};
use plan::PROGRESS_EVERY;
pub use plan::{Explore, ExploreProgress};
pub use report::{Evidence, ExploreReport, Step};
pub use rules::{Problem, Rule};
pub use shrink::{Shrunk, shrink, shrink_checked};
use stuck::StuckValues;
use web_time::Instant;
use zelazo_app::App;
use zelazo_ir::{Code, NodeKey, Role};

use crate::{
    DesignLint, DesignRules, HarnessError, LintGroup, LintLevel, harness::Harness, random::Random, selector::Selector,
    tree::TreeDump,
};

impl<A: App> Harness<A> {
    /// Explores with `plan`; see [`Explore`]. `Err` only when the harness cannot draw a frame at all.
    pub fn explore(&mut self, plan: &Explore) -> Result<ExploreReport, HarnessError> {
        self.explore_checked(plan, |_| Vec::new())
    }

    /// `explore` that also asks `check` after every step what is wrong with the application's state (a service that
    /// answered with an error, a count that disagrees with its list); every line it returns is an error.
    pub fn explore_checked(
        &mut self,
        plan: &Explore,
        check: impl FnMut(&A) -> Vec<String>,
    ) -> Result<ExploreReport, HarnessError> {
        self.run_steps(plan, check, None)
    }

    /// Does `steps` (an exploration's `steps.json`, or what `shrink` left of it) with the checks of `explore`: a
    /// failure found once becomes a test that repeats it.
    pub fn replay(&mut self, steps: &[Action], plan: &Explore) -> Result<ExploreReport, HarnessError> {
        self.replay_checked(steps, plan, |_| Vec::new())
    }

    /// `replay` with the application's check, as `explore_checked`.
    pub fn replay_checked(
        &mut self,
        steps: &[Action],
        plan: &Explore,
        check: impl FnMut(&A) -> Vec<String>,
    ) -> Result<ExploreReport, HarnessError> {
        self.run_steps(plan, check, Some(steps))
    }

    fn run_steps(
        &mut self,
        plan: &Explore,
        check: impl FnMut(&A) -> Vec<String>,
        given: Option<&[Action]>,
    ) -> Result<ExploreReport, HarnessError> {
        if plan.design.is_none() || self.runtime().reduced_motion() {
            return self.take_steps(plan, check, given);
        }
        self.set_reduced_motion(true);
        let report = self.take_steps(plan, check, given);
        self.set_reduced_motion(false);
        report
    }

    /// The steps chosen as `plan` says, or the `given` ones in order.
    fn take_steps(
        &mut self,
        plan: &Explore,
        mut check: impl FnMut(&A) -> Vec<String>,
        given: Option<&[Action]>,
    ) -> Result<ExploreReport, HarnessError> {
        let mut run = Run {
            report: ExploreReport {
                seed: plan.seed,
                ..ExploreReport::default()
            },
            seen: HashSet::new(),
            stop: false,
            keep_going: plan.keep_going,
        };
        let plan = &plan.starting_with(self.runtime.theme());
        let mut random = Random::new(plan.seed);
        let mut chooser = Chooser::default();
        let mut screens = HashSet::new();
        let mut presses: HashMap<NodeKey, Presses> = HashMap::new();
        let mut stuck = StuckValues::default();
        let mut renamed = HashSet::new();
        let mut tree = self.tree()?;
        let mut found = self.judge(None, &tree, &mut check)?;
        found.extend(refusal(plan, &tree));
        found.extend(self.design_problems(None, plan)?);
        run.add(found, || Ok(Evidence::default()))?;
        let started = Instant::now();
        let mut told = started;
        let steps = given.map_or(plan.steps, <[Action]>::len);
        for step in 0..steps {
            if let Some(progress) = plan.progress.filter(|_| told.elapsed() >= PROGRESS_EVERY) {
                told = Instant::now();
                progress(ExploreProgress {
                    step,
                    steps,
                    screens: screens.len(),
                    elapsed: started.elapsed(),
                });
            }
            let out_of_time = plan
                .max_seconds
                .is_some_and(|seconds| started.elapsed() >= Duration::from_secs(seconds));
            if run.stop || out_of_time {
                break;
            }
            let step_started = Instant::now();
            run.add(unmarked(step, &tree), || Ok(Evidence::default()))?;
            let choices = choose::choices(&tree, &self.scope(plan, &tree));
            for (key, _) in &choices {
                run.report.hits.entry(key.clone()).or_insert(0);
            }
            let new_screen = screens.insert(choose::screen_of(&choices));
            if new_screen {
                let unfit = self.fit_problems(step.checked_sub(1), plan)?;
                run.add(unfit, || Ok(Evidence::default()))?;
            }
            let round = tour::tour_length(self.runtime.node(), &tree);
            let action = match given.and_then(|steps| steps.get(step)) {
                Some(action) => action.clone(),
                None if new_screen && round > 0 => Action::TabTour { presses: round },
                None => chooser.next(&mut random, plan, &tree, &choices),
            };
            let outcome = catch_unwind(AssertUnwindSafe(|| match &action {
                Action::TabTour { presses } => (Done::Silent, self.tab_tour(*presses)),
                _ => (self.act(&action, plan), None),
            }));
            let Ok((done, trapped)) = outcome else {
                run.report.steps.push(Step { action, refused: None });
                let panic = Problem::new(
                    Some(step),
                    Rule::Panic,
                    None,
                    "a panic; its message is above".to_owned(),
                );
                run.add(vec![panic], || Ok(Evidence::default()))?;
                break;
            };
            let after = self.tree()?;
            if let Some(key) = action.node().filter(|_| !matches!(done, Done::Refused(_))) {
                *run.report.hits.entry(key.clone()).or_insert(0) += 1;
            }
            let after_choices = choose::choices(&after, &self.scope(plan, &after));
            chooser.learn(!screens.contains(&choose::screen_of(&after_choices)));
            let taken = match &action {
                Action::Click { .. } => matches!(done, Done::Message),
                _ => !matches!(done, Done::Refused(_)),
            };
            if taken {
                stuck.note(&action, &tree, &after);
            }
            if let Action::Click { key } = &action {
                let presses = presses.entry(key.clone()).or_default();
                match &done {
                    Done::Refused(why) => {
                        presses.refused += 1;
                        presses.refusal.clone_from(why);
                    }
                    Done::Silent if holds_items(&tree, key) => {}
                    Done::Message | Done::Silent => {
                        presses.landed += 1;
                        presses.worked |= matches!(done, Done::Message) || !choose::looks_the_same(&tree, &after);
                    }
                }
            }
            let mut found = self.judge(Some(step), &after, &mut check)?;
            found.extend(trapped.map(|key| {
                let detail = "Tab, Shift+Tab and Escape with Tab all left the focus where it was".to_owned();
                Problem::new(Some(step), Rule::KeyboardTrap, Some(key), detail)
            }));
            found.extend(self.changing_key_problems(step, &mut renamed));
            found.extend(self.design_problems(Some(step), plan)?);
            run.report.steps.push(Step {
                action,
                refused: match done {
                    Done::Refused(why) => Some(why),
                    Done::Message | Done::Silent => None,
                },
            });
            run.add(found, || {
                Ok(Evidence {
                    tree_before: Some(serde_json::to_string_pretty(&tree)?),
                    tree_after: Some(serde_json::to_string_pretty(&after)?),
                    png_after: self.png().ok(),
                })
            })?;
            tree = after;
            if let Some(rest) = Duration::from_millis(plan.step_ms).checked_sub(step_started.elapsed())
                && given.is_none()
            {
                std::thread::sleep(rest);
            }
        }
        let hits = &run.report.hits;
        let useless = presses
            .into_iter()
            .filter_map(|(key, presses)| presses.problem(hits.get(&key).is_some_and(|&hits| hits > 0), key))
            .collect();
        run.add(useless, || Ok(Evidence::default()))?;
        run.add(stuck.problems(&tree), || Ok(Evidence::default()))?;
        run.report.screens = screens.len();
        Ok(run.report)
    }

    fn act(&mut self, action: &Action, plan: &Explore) -> Done {
        if let Action::Theme { name } = action {
            if let Some(theme) = plan.themes.iter().flatten().find(|theme| theme.name == *name) {
                self.set_theme(theme.clone());
            }
            return Done::Silent;
        }
        self.perform(action)
    }

    /// Where the plan lets the explorer act in `tree`: not in what it denies nor, when it holds them back, in unmarked
    /// controls that look destructive; only in what `only` names when it names anything.
    fn scope(&self, plan: &Explore, tree: &TreeDump) -> Scope {
        let mut denied = self.paths_of(&plan.deny, tree);
        if plan.holds_back_suspects() {
            denied.extend(
                suspect::suspects(tree)
                    .into_keys()
                    .filter_map(|index| tree.nodes.get(index).map(|node| node.idx.clone())),
            );
        }
        Scope {
            denied,
            only: (!plan.only.is_empty()).then(|| self.paths_of(&plan.only, tree)),
        }
    }

    /// Index paths of the nodes `selectors` name in `tree`.
    fn paths_of(&self, selectors: &[Selector], tree: &TreeDump) -> Vec<Vec<u32>> {
        let keys: HashSet<NodeKey> = selectors
            .iter()
            .filter_map(|selector| match selector {
                Selector::Key(key) => Some(vec![key.clone()]),
                Selector::Find(find) => self.find_all(find).ok(),
                Selector::Idx(_) | Selector::Point(..) | Selector::At(..) => None,
            })
            .flatten()
            .collect();
        let mut paths: Vec<Vec<u32>> = tree
            .nodes
            .iter()
            .filter(|node| keys.contains(&node.key))
            .map(|node| node.idx.clone())
            .collect();
        paths.extend(selectors.iter().filter_map(|selector| match selector {
            Selector::Idx(path) => Some(path.clone()),
            _ => None,
        }));
        paths
    }

    fn design_problems(&mut self, step: Option<usize>, plan: &Explore) -> Result<Vec<Problem>, HarnessError> {
        let Some(rules) = &plan.design else {
            return Ok(Vec::new());
        };
        let mut lints = self.design_lints(rules)?;
        // Told of with or without rules (`changing_key_problems`).
        lints.retain(|lint| !matches!(lint, DesignLint::ChangingKey { .. }));
        let groups = self.group_lints(lints);
        let mut problems: Vec<Problem> = (groups.iter())
            .map(|group| self.design_problem(step, group, group.to_string()))
            .collect();
        let cuts = self.side_cuts()?;
        problems.extend(
            cuts.iter()
                .map(|cut| Problem::new(step, Rule::Design, Some(NodeKey::new(&cut.key)), cut.to_string())),
        );
        Ok(problems)
    }

    /// What fits the screen the step before led to only at its size and in its language.
    fn fit_problems(&mut self, step: Option<usize>, plan: &Explore) -> Result<Vec<Problem>, HarnessError> {
        if !plan.fit {
            return Ok(Vec::new());
        }
        let rules = plan.design.unwrap_or(DesignRules::desktop());
        let unfit = self.unfit(&rules)?;
        Ok(unfit
            .iter()
            .map(|found| self.design_problem(step, &found.group, found.to_string()))
            .collect())
    }

    fn design_problem(&self, step: Option<usize>, group: &LintGroup, detail: String) -> Problem {
        let key = NodeKey::new(group.lint.key());
        let place = self.place_in_row(&key);
        Problem::new(step, Rule::Design, Some(key), detail).in_row(place, group.lint.label())
    }

    /// Each place of the view once: the key of what is there is another one every time.
    fn changing_key_problems(&self, step: usize, told: &mut HashSet<(NodeKey, usize)>) -> Vec<Problem> {
        let mut faults = Vec::new();
        for node in self.renamed_nodes() {
            let place = (node.within.clone(), node.index);
            let lint = DesignLint::from(node);
            if lint.level() == LintLevel::Fault && told.insert(place) {
                faults.push(lint);
            }
        }
        self.group_lints(faults)
            .iter()
            .map(|group| {
                let node = Some(NodeKey::new(group.lint.key()));
                Problem::new(Some(step), Rule::UnstableKey, node, group.to_string())
            })
            .collect()
    }

    fn judge(
        &mut self,
        step: Option<usize>,
        tree: &TreeDump,
        check: &mut impl FnMut(&A) -> Vec<String>,
    ) -> Result<Vec<Problem>, HarnessError> {
        let mut failures = self.failures()?;
        for found in &self.diagnostics()? {
            if matches!(found.code, Code::StaleMemory | Code::RepaintMismatch) && !failures.contains(found) {
                failures.push(found.clone());
            }
        }
        let mut found = rules::framework(step, &failures, |key| self.place_in_row(key));
        found.extend(rules::ui(step, tree));
        found.extend(
            check(self.app())
                .into_iter()
                .map(|detail| Problem::new(step, Rule::App, None, detail)),
        );
        Ok(found)
    }
}

/// Whether a press on the node may well land beside the items in it, where nothing has to happen.
fn holds_items(tree: &TreeDump, key: &NodeKey) -> bool {
    let node = tree.nodes.iter().find(|node| node.key == *key);
    node.is_some_and(|node| matches!(node.role, Role::List | Role::Table | Role::Tree))
}

/// What became of the clicks on one control.
#[derive(Default)]
struct Presses {
    landed: u32,
    /// Whether one of them sent a message or changed what is shown.
    worked: bool,
    refused: u32,
    refusal: String,
}

impl Presses {
    /// How often a control has to fail before it is called useless.
    const ENOUGH: u32 = 2;

    fn problem(self, otherwise_hit: bool, key: NodeKey) -> Option<Problem> {
        let (rule, detail) = if self.landed >= Self::ENOUGH && !self.worked {
            let detail = format!(
                "pressed {} times, never sent a message nor changed what is shown",
                self.landed
            );
            (Rule::DeadControl, detail)
        } else if self.refused >= Self::ENOUGH && !otherwise_hit {
            let detail = format!(
                "tried {} times, no press ever reached it: {}",
                self.refused, self.refusal
            );
            (Rule::UnreachableControl, detail)
        } else {
            return None;
        };
        Some(Problem::new(None, rule, Some(key), detail))
    }
}

struct Run {
    report: ExploreReport,
    seen: HashSet<(Rule, Option<String>, String)>,
    stop: bool,
    keep_going: bool,
}

impl Run {
    /// Adds the problems not reported before; the first error stops the run unless it keeps going, and leaves its
    /// evidence.
    fn add(
        &mut self,
        found: Vec<Problem>,
        evidence: impl FnOnce() -> Result<Evidence, HarnessError>,
    ) -> Result<(), HarnessError> {
        let mut new_error = false;
        for problem in found {
            if self.seen.insert(problem.kind()) {
                new_error |= !problem.rule.is_warning();
                self.report.problems.push(problem);
            }
        }
        if new_error {
            if self.report.evidence == Evidence::default() {
                self.report.evidence = evidence()?;
            }
            self.stop = !self.keep_going;
        }
        Ok(())
    }
}

/// Controls on screen that look destructive and are not marked, each a warning.
fn unmarked(step: usize, tree: &TreeDump) -> Vec<Problem> {
    suspect::suspects(tree)
        .into_iter()
        .filter_map(|(index, why)| {
            let node = tree.nodes.get(index)?;
            let detail = format!("looks destructive ({why}) and is not marked with Element::destructive");
            Some(Problem::new(
                Some(step),
                Rule::UnmarkedDestructive,
                Some(node.key.clone()),
                detail,
            ))
        })
        .collect()
}

/// On live data a first screen with unmarked controls that look destructive stops the run before its first step.
fn refusal(plan: &Explore, tree: &TreeDump) -> Option<Problem> {
    if !plan.holds_back_suspects() {
        return None;
    }
    let keys: Vec<String> = suspect::suspects(tree)
        .into_iter()
        .filter_map(|(index, why)| tree.nodes.get(index).map(|node| format!("{} ({why})", node.key)))
        .collect();
    (!keys.is_empty()).then(|| {
        let detail = format!(
            "on live data, controls that look destructive must be marked (Element::destructive), denied, or allowed \
             with allow_unmarked: {}",
            keys.join(", ")
        );
        Problem::new(None, Rule::Refused, None, detail)
    })
}

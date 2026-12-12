use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;

use crate::HarnessError;
use crate::explore::action::Action;
use crate::explore::rules::Problem;
use crate::explore::shrink::Shrunk;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Action,
    /// Why the harness refused the action (a node covered, a click on nothing); a refusal is not a problem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// What the frame looked like around the first problem that ended the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evidence {
    pub tree_before: Option<String>,
    pub tree_after: Option<String>,
    pub png_after: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExploreReport {
    pub seed: u64,
    pub steps: Vec<Step>,
    /// Errors and warnings, each rule and node once.
    pub problems: Vec<Problem>,
    /// Every usable, interactive node seen, with how many actions landed on it.
    pub hits: BTreeMap<NodeKey, u32>,
    /// How many different screens (sets of usable controls) were reached.
    pub screens: usize,
    pub evidence: Evidence,
    /// The first error shrunk to the steps it needs (`shrink`), when that was asked for.
    pub shrunk: Option<Shrunk>,
}

impl ExploreReport {
    pub fn errors(&self) -> impl Iterator<Item = &Problem> {
        self.problems.iter().filter(|problem| !problem.rule.is_warning())
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Problem> {
        self.problems.iter().filter(|problem| problem.rule.is_warning())
    }

    pub fn passed(&self) -> bool {
        self.errors().next().is_none()
    }

    /// The actions taken, for `Harness::replay` and `shrink`.
    pub fn actions(&self) -> Vec<Action> {
        self.steps.iter().map(|step| step.action.clone()).collect()
    }

    pub fn never_hit(&self) -> Vec<&NodeKey> {
        self.hits
            .iter()
            .filter(|&(_, &count)| count == 0)
            .map(|(key, _)| key)
            .collect()
    }

    /// The report as Markdown: problems with the steps that led to the first error, then coverage.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let hit = self.hits.values().filter(|&&count| count > 0).count();
        let _ = writeln!(
            out,
            "# Exploration, seed {}\n\n{} steps, {} screens, {hit} of {} controls hit\n",
            self.seed,
            self.steps.len(),
            self.screens,
            self.hits.len()
        );
        for (title, problems) in [
            ("Errors", self.errors().collect::<Vec<_>>()),
            ("Warnings", self.warnings().collect()),
        ] {
            if problems.is_empty() {
                continue;
            }
            let _ = writeln!(out, "## {title}\n");
            for problem in problems {
                let step = problem.step.map_or("start".to_owned(), |step| format!("step {step}"));
                let node = problem.node.as_ref().map_or(String::new(), |key| format!(" `{key}`"));
                let _ = writeln!(out, "- {step} {:?}{node}: {}", problem.rule, problem.detail);
            }
            out.push('\n');
        }
        if let Some(step) = self.errors().next().and_then(|problem| problem.step) {
            let _ = writeln!(out, "## Last steps before the first error, newest first\n");
            for (index, done) in self.steps.iter().enumerate().take(step + 1).rev().take(15) {
                let refused = done
                    .refused
                    .as_ref()
                    .map_or(String::new(), |why| format!(" (refused: {why})"));
                let _ = writeln!(
                    out,
                    "- {index}: {}{refused}",
                    serde_json::to_string(&done.action).unwrap_or_default()
                );
            }
            out.push('\n');
        }
        if let Some(shrunk) = self.shrunk.as_ref().filter(|shrunk| shrunk.reproduced) {
            let _ = writeln!(
                out,
                "## The first error in {} steps ({} replays), shrunk.json\n\n```rust\nlet steps: Vec<zelazo_test::Action> = \
                 serde_json::from_str(include_str!(\"shrunk.json\")).unwrap();\nlet report = harness.replay(&steps, \
                 &zelazo_test::Explore::new({}));\nassert!(report.passed(), \"{{}}\", report.summary());\n```\n",
                shrunk.steps.len(),
                shrunk.replays,
                self.seed
            );
        }
        let never = self.never_hit();
        if !never.is_empty() {
            let _ = writeln!(out, "## Never hit ({})\n", never.len());
            for key in never.iter().take(60) {
                let _ = writeln!(out, "- `{key}`");
            }
        }
        out
    }

    /// Writes `report.md`, `steps.jsonl`, `shrunk.json` when the first error was shrunk and, when a problem ended the
    /// run, `before.tree.json`, `after.tree.json` and `after.png` into `directory`.
    pub fn write(&self, directory: &Path) -> Result<(), HarnessError> {
        let failed = |path: &Path, error: std::io::Error| HarnessError::Write {
            path: path.to_owned(),
            reason: error.to_string(),
        };
        fs::create_dir_all(directory).map_err(|error| failed(directory, error))?;
        let mut steps = String::new();
        for step in &self.steps {
            steps.push_str(&serde_json::to_string(step)?);
            steps.push('\n');
        }
        let summary = self.summary();
        let shrunk = match &self.shrunk {
            Some(shrunk) => Some(serde_json::to_string_pretty(&shrunk.steps)?),
            None => None,
        };
        let files: [(&str, Option<&[u8]>); 6] = [
            ("shrunk.json", shrunk.as_ref().map(String::as_bytes)),
            ("report.md", Some(summary.as_bytes())),
            ("steps.jsonl", Some(steps.as_bytes())),
            (
                "before.tree.json",
                self.evidence.tree_before.as_ref().map(String::as_bytes),
            ),
            (
                "after.tree.json",
                self.evidence.tree_after.as_ref().map(String::as_bytes),
            ),
            ("after.png", self.evidence.png_after.as_deref()),
        ];
        for (name, bytes) in files {
            let path = directory.join(name);
            if let Some(bytes) = bytes {
                fs::write(&path, bytes).map_err(|error| failed(&path, error))?;
            }
        }
        Ok(())
    }
}

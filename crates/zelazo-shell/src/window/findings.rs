//! What the framework finds wrong with the application's frames (`Diagnostic`s), told to the log the first time each
//! fault shows: a handler that never runs, content out of its box, a character no font has.

use std::collections::{BTreeMap, HashSet};

use zelazo_app::{App, RenamedNode};
use zelazo_ir::{Code, Diagnostic, DiagnosticGroup, DiagnosticShape, NodeKey, Severity};
use zelazo_test::{DesignLint, LintLevel};

use crate::{options::WindowOptions, session::Session};

/// Different faults of one code told of in one run: a message with a name or a path in it is a new one each time.
const TOLD_OF_A_CODE: usize = 8;

/// Whether every frame is compared with one from scratch (`WindowOptions::check_memory`).
pub(super) fn checks_memory(options: &WindowOptions) -> bool {
    options.check_memory || std::env::var("ZELAZO_CHECK_MEMORY").as_deref() == Ok("1")
}

#[derive(Debug, Default)]
pub(super) struct Findings {
    told: HashSet<DiagnosticShape>,
    lines: BTreeMap<Code, usize>,
    /// The places in the view whose nodes keep changing their keys: the node around and which of its children.
    renamed: HashSet<(NodeKey, usize)>,
}

impl Findings {
    /// The lines for the log about the frame just built; none for most frames, at the cost of a look at an empty list.
    pub(super) fn of_frame<A: App>(&mut self, session: &Session<A>) -> Vec<String> {
        let mut lines = self.new_among(session.harness().known_diagnostics());
        lines.extend(self.new_renamed(session.harness().renamed_nodes()));
        lines
    }

    fn new_renamed(&mut self, renamed: Vec<RenamedNode>) -> Vec<String> {
        let mut lines = Vec::new();
        for node in renamed {
            let place = (node.within.clone(), node.index);
            if self.renamed.len() >= TOLD_OF_A_CODE || self.renamed.contains(&place) {
                continue;
            }
            let lint = DesignLint::from(node);
            if lint.level() == LintLevel::Fault {
                self.renamed.insert(place);
                lines.push(format!("{lint}; {}", lint.hint()));
            }
        }
        lines
    }

    fn new_among<'a>(&mut self, found: impl Iterator<Item = &'a Diagnostic>) -> Vec<String> {
        let mut shapes = HashSet::new();
        let new: Vec<&Diagnostic> = found
            .filter(|found| found.severity >= Severity::Warning)
            .filter(|found| {
                let shape = found.shape();
                let is_new = !self.told.contains(&shape);
                if is_new {
                    shapes.insert(shape);
                }
                is_new
            })
            .collect();
        self.told.extend(shapes);
        DiagnosticGroup::of(new)
            .into_iter()
            .filter_map(|group| {
                let lines = self.lines.entry(group.first.code).or_default();
                *lines += 1;
                match *lines {
                    ..=TOLD_OF_A_CODE => Some(group.to_string()),
                    line if line == TOLD_OF_A_CODE + 1 => Some(format!(
                        "more faults {} follow and are not told of here; the `diagnostics` method lists those of a frame",
                        group.first.code
                    )),
                    _ => None,
                }
            })
            .collect()
    }
}

#[expect(
    clippy::print_stderr,
    reason = "without a logger what the window finds is reported to the terminal the application runs in"
)]
pub(super) fn warn(line: &str) {
    if log::max_level() == log::LevelFilter::Off {
        eprintln!("[zelazo] {line}");
    } else {
        log::warn!(target: "zelazo", "{line}");
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{EventKind, NodePath};

    use super::*;

    fn dead_handler(key: &str) -> Diagnostic {
        Diagnostic::new(Code::EventNeverComes, "never runs").at(&NodePath::root(&NodeKey::new(key)))
    }

    fn told(findings: &mut Findings, found: &[Diagnostic]) -> Vec<String> {
        findings.new_among(found.iter())
    }

    #[test]
    fn a_fault_is_told_the_first_time_it_shows_and_not_for_every_row_and_frame() {
        let mut findings = Findings::default();
        let rows = [dead_handler("row-1"), dead_handler("row-2")];
        assert_eq!(
            told(&mut findings, &rows),
            ["W-APP-002 row-1: never runs (and 1 more like it, up to row-2)"]
        );
        assert!(told(&mut findings, &rows).is_empty());
        assert!(told(&mut findings, &[dead_handler("row-77")]).is_empty(), "scrolled to");
        assert_eq!(told(&mut findings, &[dead_handler("title")]).len(), 1);
    }

    #[test]
    fn a_control_that_changes_its_key_with_every_letter_is_told_of_once() {
        let mut findings = Findings::default();
        let typed = |letters: usize| RenamedNode {
            within: NodeKey::new("form"),
            index: 0,
            was: NodeKey::new(format!("name-{letters}")),
            now: NodeKey::new(format!("name-{}", letters + 1)),
            times: 1,
            message: "Typed".to_owned(),
            used: Some(EventKind::Text),
            focusable: true,
        };
        assert_eq!(findings.new_renamed(vec![typed(0)]).len(), 1);
        assert!(findings.new_renamed(vec![typed(1)]).is_empty());
    }

    #[test]
    fn a_fault_with_other_words_each_time_does_not_fill_the_log() {
        let mut findings = Findings::default();
        let lines: Vec<String> = ('a'..='z')
            .flat_map(|letter| told(&mut findings, &[dead_handler(&letter.to_string())]))
            .collect();
        assert_eq!(lines.len(), TOLD_OF_A_CODE + 1, "{lines:?}");
    }
}

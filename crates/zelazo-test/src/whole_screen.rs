//! One call that looks a screen over the way a user would: the diagnostics, the lints, what a clip cuts at the side
//! (and with [`check_screen_fit`] what only fits at the text size, in the window and in the language of its author),
//! and every combo box list opened in turn, since a list is a popup of its own that is cut off on its own.

use std::ops::DerefMut;

use zelazo_ir::Role;

use crate::{DesignRules, HarnessCore};

/// What [`check_screen`] found.
#[derive(Debug, Default)]
pub struct ScreenCheck {
    /// One line per problem, each starting with what was looked at.
    pub problems: Vec<String>,
    /// How many combo box lists were opened; a test that expects combo boxes asserts a lower bound on it, so a screen
    /// that quietly lost them does not pass for clean.
    pub combos_opened: usize,
}

impl ScreenCheck {
    /// Panics with every problem.
    pub fn assert_whole(&self) {
        assert!(
            self.problems.is_empty(),
            "{} problems:\n{}",
            self.problems.len(),
            self.problems.join("\n")
        );
    }

    pub fn append(&mut self, other: Self) {
        self.problems.extend(other.problems);
        self.combos_opened += other.combos_opened;
    }
}

fn look(h: &mut HarnessCore, rules: &DesignRules, fit: bool, what: &str, into: &mut Vec<String>) {
    match h.failures() {
        Ok(failures) => into.extend(failures.iter().map(|failure| format!("{what}: {failure}"))),
        Err(error) => into.push(format!("{what}: no frame: {error}")),
    }
    match h.design_lints(rules) {
        Ok(lints) => into.extend(lints.iter().map(|lint| format!("{what}: {lint}; {}", lint.hint()))),
        Err(error) => into.push(format!("{what}: no lints: {error}")),
    }
    if fit {
        match h.unfit(rules) {
            Ok(unfit) => into.extend(unfit.iter().map(|found| format!("{what}: {found}"))),
            Err(error) => into.push(format!("{what}: no fit: {error}")),
        }
    }
    match h.side_cuts() {
        Ok(cuts) => into.extend(cuts.iter().map(|cut| format!("{what}: {cut}"))),
        Err(error) => into.push(format!("{what}: no tree: {error}")),
    }
}

/// Looks over the screen `build` makes, then once more for every combo box (a dropdown or an editable box that says it can expand) in it, built anew and opened by a click.
/// `what` names the screen in the lines of the report.
fn check<H: DerefMut<Target = HarnessCore>>(
    what: &str,
    rules: &DesignRules,
    fit: bool,
    build: impl Fn() -> H,
) -> ScreenCheck {
    let mut check = ScreenCheck::default();
    let mut h = build();
    look(&mut h, rules, fit, what, &mut check.problems);
    let combos: Vec<String> = match h.tree() {
        Ok(tree) => tree
            .nodes
            .iter()
            .filter(|node| {
                (node.role == Role::ComboBox || (node.role == Role::TextInput && node.state.expanded == Some(false)))
                    && node.visible
                    && node.on_screen
            })
            .map(|node| node.key.to_string())
            .collect(),
        Err(_) => Vec::new(),
    };
    for key in combos {
        let mut h = build();
        if h.click(key.as_str()).is_ok() {
            check.combos_opened += 1;
            look(&mut h, rules, fit, &format!("{what}, {key} open"), &mut check.problems);
        }
    }
    check
}

pub fn check_screen<H: DerefMut<Target = HarnessCore>>(
    what: &str,
    rules: &DesignRules,
    build: impl Fn() -> H,
) -> ScreenCheck {
    check(what, rules, false, build)
}

/// [`check_screen`] that also lays each screen out with larger text, in a smaller window and with longer texts
/// ([`HarnessCore::unfit`]), the combo box lists too: what a translation or a user's text size breaks.
pub fn check_screen_fit<H: DerefMut<Target = HarnessCore>>(
    what: &str,
    rules: &DesignRules,
    build: impl Fn() -> H,
) -> ScreenCheck {
    check(what, rules, true, build)
}

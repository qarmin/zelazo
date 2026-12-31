//! What fits a screen only as it is: with the text size, the window and the language of the one who made it.

use std::{collections::HashSet, fmt};

use serde::Serialize;
use zelazo_ir::{Code, DiagnosticGroup, NodeKey, Primitive};
use zelazo_theme::TextScale;

use super::{DesignLint, DesignRules, LintGroup};
use crate::{HarnessError, Raster, harness::HarnessCore, slow::log::SlowLog};

/// Steps of the text size a desktop offers.
const LARGER_TEXTS: [f32; 2] = [1.25, 1.5];
const SMALLER_WINDOW: f32 = 0.75;
/// Units a window is not made smaller than: no desktop application is used in less, and phones are about as wide.
pub(crate) const LEAST_WINDOW: (f32, f32) = (320.0, 240.0);

const LINE_BOX: &str = "; a height in units grows with the text as `cx.line_box(height)`";

/// What was changed when something stopped fitting.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum FitCase {
    /// The system's text size, 1.0 for the theme's own.
    TextScale { scale: f32 },
    /// A window of that many units.
    Window { width: f32, height: f32 },
    /// Every text a third longer, as a translation may be ([`zelazo_ir::pseudo_tree`]).
    LongerTexts,
}

impl fmt::Display for FitCase {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TextScale { scale } => write!(out, "with a text scale of {scale}"),
            Self::Window { width, height } => write!(out, "in a window of {width:.0} x {height:.0}"),
            Self::LongerTexts => write!(out, "with texts a third longer"),
        }
    }
}

/// A fault the screen has only in this case, the mildest one that shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unfit {
    pub case: FitCase,
    #[serde(flatten)]
    pub group: LintGroup,
}

impl fmt::Display for Unfit {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}: {}", self.case, self.group)?;
        match (self.case, &self.group.lint) {
            (FitCase::TextScale { .. }, DesignLint::CutText { down, .. }) if *down > 0.0 => write!(out, "{LINE_BOX}"),
            (FitCase::TextScale { .. }, DesignLint::ContentOut { .. }) => write!(out, "{LINE_BOX}"),
            _ => Ok(()),
        }
    }
}

impl DesignRules {
    /// Only what a change of size can bring: colors and pictures are the same in every case.
    const fn of_fit(self) -> Self {
        Self {
            min_touch_target: 0.0,
            min_hidden: usize::MAX,
            min_contrast: 1.0,
            max_picture_waste: usize::MAX,
            advice: self.advice,
        }
    }
}

impl HarnessCore {
    /// What a user with larger text, a smaller window or a longer language cannot read or reach on this screen, and one
    /// with the screen as it is now can. The application is shown each case and then put back: it hears of the window
    /// sizes and of the rows in sight, as it does when a user resizes the window.
    pub fn unfit(&mut self, rules: &DesignRules) -> Result<Vec<Unfit>, HarnessError> {
        let rules = rules.of_fit();
        let mut lints = self.design_lints(&rules)?;
        lints.extend(self.content_out(&[])?);
        let known = lints.iter().map(|lint| self.shape_of(lint)).collect();
        let (size, text_scale, raster) = ((self.width, self.height), self.runtime.text_scale(), self.raster);
        let ui = self.runtime.ui().clone();
        // What the cases cost is no frame of the window.
        let slow = std::mem::replace(&mut self.slow, SlowLog::apart());
        self.set_raster(Raster::OnDemand);
        // A row on its way to its new place is no fault, and the clock stands still.
        let reduced_motion = self.runtime.reduced_motion();
        self.set_reduced_motion(true);

        let found = self.unfit_cases(&rules, known);

        *self.runtime.ui_mut() = ui;
        self.set_text_scale(text_scale);
        self.resize(size.0, size.1);
        self.set_longer_texts(false);
        // Drawn before anything may move again: what comes back would fade in, from a clock that stands still.
        let restored = self.display_list().map(drop);
        self.set_reduced_motion(reduced_motion);
        self.set_raster(raster);
        self.slow = slow;
        let found = found?;
        restored?;
        Ok(found)
    }

    fn unfit_cases(
        &mut self,
        rules: &DesignRules,
        mut known: HashSet<super::lint::Shape>,
    ) -> Result<Vec<Unfit>, HarnessError> {
        let (size, text_scale) = ((self.width, self.height), self.runtime.text_scale());
        let mut found = Vec::new();
        for case in self.fit_cases() {
            match case {
                FitCase::TextScale { scale } => self.set_text_scale(TextScale::new(scale).unwrap_or(text_scale)),
                FitCase::Window { width, height } => self.resize(
                    (width * self.scale).round() as u32,
                    (height * self.scale).round() as u32,
                ),
                FitCase::LongerTexts => self.set_longer_texts(true),
            }
            let mut lints = self.design_lints(rules)?;
            lints.extend(self.content_out(&lints)?);
            lints.retain(|lint| !known.contains(&self.shape_of(lint)));
            known.extend(lints.iter().map(|lint| self.shape_of(lint)));
            let groups = self.group_lints(lints);
            found.extend(groups.into_iter().map(|group| Unfit { case, group }));
            self.set_text_scale(text_scale);
            self.resize(size.0, size.1);
        }
        Ok(found)
    }

    /// The boxes whose content reaches out of them, but for those around what one of `told` is about and for texts in a
    /// box that cuts: of those a line may be higher than the box as long as its letters are whole, which `CutText` tells.
    fn content_out(&mut self, told: &[DesignLint]) -> Result<Vec<DesignLint>, HarnessError> {
        let mut failures = self.failures()?;
        failures.retain(|found| found.code == Code::ContentOverflows);
        let around: HashSet<&NodeKey> = told
            .iter()
            .flat_map(|lint| self.lineage(&NodeKey::new(lint.key())))
            .map(|node| &node.key)
            .collect();
        let groups = DiagnosticGroup::of(&failures);
        let layout = self.hit_layout();
        let is_cut_text = |key: &NodeKey| {
            let clipped = layout.and_then(|layout| layout.get(key)?.clip).is_some();
            clipped && (self.runtime.node().find(key)).is_some_and(|node| matches!(node.kind, Primitive::Text(_)))
        };
        let nodes = groups.iter().filter_map(|group| Some((group.first.key()?, group)));
        Ok(nodes
            .filter(|(key, _)| !around.contains(key) && !is_cut_text(key))
            .map(|(key, group)| DesignLint::ContentOut {
                key: key.to_string(),
                found: group.first.message.clone(),
            })
            .collect())
    }

    /// Tells `unfit` the smallest window the application lets a user make (`WindowOptions::min_size`), so that it does
    /// not look at sizes the window cannot have.
    pub fn set_least_window(&mut self, width: u32, height: u32) {
        self.least_window = (width as f32, height as f32);
    }

    fn fit_cases(&self) -> Vec<FitCase> {
        let now = self.runtime.text_scale().get();
        let (width, height) = (self.width as f32 / self.scale, self.height as f32 / self.scale);
        let narrower = (width * SMALLER_WINDOW).max(self.least_window.0).min(width);
        let lower = (height * SMALLER_WINDOW).max(self.least_window.1).min(height);
        let texts = LARGER_TEXTS
            .iter()
            .map(|by| (now * by).min(TextScale::MAX))
            .filter(|scale| *scale > now)
            .map(|scale| FitCase::TextScale { scale });
        let windows = [(narrower, height), (width, lower)]
            .into_iter()
            .filter(|smaller| *smaller != (width, height))
            .map(|(width, height)| FitCase::Window { width, height });
        texts.chain(windows).chain([FitCase::LongerTexts]).collect()
    }
}

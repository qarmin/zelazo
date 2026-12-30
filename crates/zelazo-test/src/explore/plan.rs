use std::{collections::BTreeMap, time::Duration};

use zelazo_ir::NodeKey;
use zelazo_theme::Theme;

use crate::{DesignRules, selector::Selector};

/// What to explore with: how many steps from which seed, what to leave alone, what to type where, and how careful to
/// be with an application that works on live data.
#[derive(Clone, Debug)]
pub struct Explore {
    pub seed: u64,
    pub steps: usize,
    /// Nodes left alone with everything in them, on top of the ones marked destructive.
    pub deny: Vec<Selector>,
    /// When not empty, only nodes inside these are acted on.
    pub only: Vec<Selector>,
    /// Values typed into the field of a key instead of the stock edge cases.
    pub texts: BTreeMap<NodeKey, Vec<String>>,
    /// Themes a step may switch to, an empty list for none. Without it the stock dark and light one, unless the
    /// application shows a theme of its own: the stock ones lack its tokens.
    pub themes: Option<Vec<Theme>>,
    /// Steps in a hundred that act at a random window point, as `Harness::monkey` does; none on live data.
    pub blind_percent: u32,
    /// Go on after an error, reporting each rule and node once.
    pub keep_going: bool,
    /// The application works on live data: no blind steps, controls that look destructive and are not marked are
    /// left alone, and the run does not start while the first screen has any (unless `allow_unmarked`).
    pub live: bool,
    /// On live data, act on controls that look destructive but are not marked, after the warning.
    pub allow_unmarked: bool,
    /// The least real time a step takes, so services behind the application are not flooded.
    pub step_ms: u64,
    /// The run ends after this much real time, whatever steps are left.
    pub max_seconds: Option<u64>,
    /// Look at the design of every screen the run comes to, with a control under the pointer, pressed or open as the
    /// steps leave it; what it finds are warnings. Motion is reduced meanwhile: a text fading in has no color yet.
    pub design: Option<DesignRules>,
    /// Look at every new screen also with larger text, in a smaller window and with longer texts, by the rules of
    /// `design` or those of a desktop: a dialog that only fits as its author saw it.
    pub fit: bool,
    /// Called once in [`PROGRESS_EVERY`] with how far a long run has come.
    pub progress: Option<fn(ExploreProgress)>,
}

pub(super) const PROGRESS_EVERY: Duration = Duration::from_secs(5);

/// How far a run has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExploreProgress {
    pub step: usize,
    pub steps: usize,
    pub screens: usize,
    pub elapsed: Duration,
}

impl Explore {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            steps: 300,
            deny: Vec::new(),
            only: Vec::new(),
            texts: BTreeMap::new(),
            themes: None,
            blind_percent: 10,
            keep_going: false,
            live: false,
            allow_unmarked: false,
            step_ms: 0,
            max_seconds: None,
            design: None,
            fit: false,
            progress: None,
        }
    }

    #[must_use]
    pub fn steps(mut self, steps: usize) -> Self {
        self.steps = steps;
        self
    }

    #[must_use]
    pub fn deny(mut self, selector: impl Into<Selector>) -> Self {
        self.deny.push(selector.into());
        self
    }

    #[must_use]
    pub fn only(mut self, selector: impl Into<Selector>) -> Self {
        self.only.push(selector.into());
        self
    }

    #[must_use]
    pub fn texts(mut self, key: &str, values: &[&str]) -> Self {
        self.texts.insert(
            NodeKey::from(key),
            values.iter().map(|&value| value.to_owned()).collect(),
        );
        self
    }

    #[must_use]
    pub fn themes(mut self, themes: Vec<Theme>) -> Self {
        self.themes = Some(themes);
        self
    }

    /// This plan for an application that shows `theme`, its `themes` chosen.
    pub(super) fn starting_with(&self, theme: &Theme) -> Self {
        let mut plan = self.clone();
        plan.themes.get_or_insert_with(|| {
            let stock = vec![Theme::dark(), Theme::light()];
            if stock.contains(theme) { stock } else { Vec::new() }
        });
        plan
    }

    #[must_use]
    pub fn blind_percent(mut self, percent: u32) -> Self {
        self.blind_percent = percent.min(100);
        self
    }

    #[must_use]
    pub fn keep_going(mut self) -> Self {
        self.keep_going = true;
        self
    }

    #[must_use]
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    #[must_use]
    pub fn allow_unmarked(mut self) -> Self {
        self.allow_unmarked = true;
        self
    }

    #[must_use]
    pub fn step_ms(mut self, ms: u64) -> Self {
        self.step_ms = ms;
        self
    }

    #[must_use]
    pub fn max_seconds(mut self, seconds: u64) -> Self {
        self.max_seconds = Some(seconds);
        self
    }

    #[must_use]
    pub fn design(mut self, rules: impl Into<DesignRules>) -> Self {
        self.design = Some(rules.into());
        self
    }

    /// See [`Explore::fit`]; about six more layouts for a screen with controls no screen before had.
    #[must_use]
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    pub(crate) fn blind_share(&self) -> u32 {
        if self.live { 0 } else { self.blind_percent }
    }

    /// Whether unmarked controls that look destructive are left alone.
    pub(crate) fn holds_back_suspects(&self) -> bool {
        self.live && !self.allow_unmarked
    }
}

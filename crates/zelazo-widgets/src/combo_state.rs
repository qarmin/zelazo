//! What a text field with a list of options holds: the options, how they are matched to the typed text, and the state
//! that changes while the user types, moves in the list and picks.

use std::sync::Arc;

use crate::option_sections::{OptionSections, Section, section_of};

/// How far Page Up and Page Down move in the list, in options.
const PAGE_STEP: usize = 8;

/// Which options the list shows for the typed text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComboFilter {
    /// Those that hold the text anywhere, in any case: first the ones that start with it, then the ones with a word
    /// that does, then the rest.
    #[default]
    Contains,
    /// Those that start with the text, in any case.
    Prefix,
    /// All of them as they are given: the application matches itself (a server, a fuzzy search) and gives new options
    /// after [`ComboOutcome::Typed`].
    Given,
}

/// The options of a [`combo_box`](fn@crate::combo_box) and what may be entered beside them, shared by the widget that
/// shows them and the state that changes. Cheap to clone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComboOptions {
    labels: Arc<[String]>,
    /// The labels in lower case, so that a key press does not convert a long list again.
    folded: Arc<[String]>,
    sections: Arc<[Section]>,
    filter: ComboFilter,
    only_options: bool,
}

impl ComboOptions {
    pub fn new(labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let labels: Arc<[String]> = labels.into_iter().map(Into::into).collect();
        Self {
            folded: labels.iter().map(|label| label.to_lowercase()).collect(),
            labels,
            sections: Arc::default(),
            filter: ComboFilter::default(),
            only_options: false,
        }
    }

    /// Options in sections, each under a muted title in the list that cannot be picked. While a text filters them the
    /// section with the best match comes first.
    pub fn in_sections(options: OptionSections) -> Self {
        Self {
            sections: options.sections.into(),
            ..Self::new(options.labels)
        }
    }

    pub(crate) fn sections(&self) -> &[Section] {
        &self.sections
    }

    #[must_use]
    pub fn filter(mut self, filter: ComboFilter) -> Self {
        self.filter = filter;
        self
    }

    /// Only an option can be entered: typing just finds it, the best match is marked for Enter and Tab, and a text that
    /// is no option gives way to the last picked one when the field is left. Without it the text is free and the
    /// options are suggestions.
    #[must_use]
    pub fn only_options(mut self) -> Self {
        self.only_options = true;
        self
    }

    pub fn is_only_options(&self) -> bool {
        self.only_options
    }

    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// The indexes of the options for `text`, the best first; all of them for an empty text.
    pub fn matching(&self, text: &str) -> Vec<usize> {
        let wanted = text.trim().to_lowercase();
        if wanted.is_empty() || self.filter == ComboFilter::Given {
            return (0..self.labels.len()).collect();
        }
        let ranked = self
            .folded
            .iter()
            .enumerate()
            .filter_map(|(index, label)| Some((self.rank(label, &wanted)?, index)));
        let mut found: Vec<(Rank, usize)> = ranked.collect();
        found.sort_unstable();
        let mut found: Vec<usize> = found.into_iter().map(|(_, index)| index).collect();
        self.gather_sections(&mut found);
        found
    }

    /// Puts options of the same section together, the sections in the order of their first ones.
    fn gather_sections(&self, found: &mut [usize]) {
        if self.sections.is_empty() {
            return;
        }
        let mut places = vec![usize::MAX; self.sections.len()];
        for (at, &option) in found.iter().enumerate() {
            if let Some(place) = section_of(&self.sections, option).and_then(|section| places.get_mut(section)) {
                *place = at.min(*place);
            }
        }
        found.sort_by_key(|&option| section_of(&self.sections, option).and_then(|section| places.get(section)));
    }

    fn rank(&self, label: &str, wanted: &str) -> Option<Rank> {
        if label.starts_with(wanted) {
            return Some(Rank::Start);
        }
        if self.filter == ComboFilter::Prefix {
            return None;
        }
        let starts_word = |at: usize| {
            label
                .get(..at)
                .and_then(|before| before.chars().next_back())
                .is_none_or(|before| !before.is_alphanumeric())
        };
        let mut places = label.match_indices(wanted).map(|(at, _)| at).peekable();
        places.peek()?;
        Some(if places.any(starts_word) {
            Rank::Word
        } else {
            Rank::Inside
        })
    }

    /// The option that `text` is; in any case where nothing but an option can be meant.
    fn exact(&self, text: &str) -> Option<usize> {
        let same = |label: &String| label == text;
        self.labels.iter().position(same).or_else(|| {
            let wanted = self.only_options.then(|| text.trim().to_lowercase())?;
            self.folded.iter().position(|label| label.trim() == wanted)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Start,
    Word,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboMove {
    Next,
    Previous,
    PageDown,
    PageUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComboInput {
    /// The text of the field after an edit.
    Text(String),
    /// The arrow was pressed: opens the list with every option, or closes it.
    Toggle,
    /// An arrow or page key: marks another option of the open list, or opens it.
    Move(ComboMove),
    /// An option was pressed.
    Pick(usize),
    /// Enter: takes the marked option, else the text.
    Enter,
    /// Escape with the list open, or a press elsewhere: the list closes and the text stays.
    Close,
    /// Escape with the list closed: the text goes back to the last picked option (only with
    /// [`ComboOptions::only_options`]).
    Revert,
    /// The focus went elsewhere.
    Leave,
}

/// What an input meant for the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboOutcome {
    /// The text changed ([`ComboState::text`]); with [`ComboFilter::Given`] it is time for new options.
    Typed,
    /// This option was picked, by hand or by its full name typed.
    Picked(usize),
    /// Enter on a free text that is no marked option.
    Entered,
    /// The text was emptied where only options can be entered: nothing is picked now.
    Cleared,
}

/// The text of a [`combo_box`](fn@crate::combo_box) and its list: whether it is open and which option is marked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComboState {
    text: String,
    picked: Option<String>,
    open: bool,
    /// The text was typed since the list opened, so it filters; a list opened by the arrow shows everything.
    filtering: bool,
    marked: Option<usize>,
    /// Changes when the marked option has to come into view.
    reveals: u64,
    /// The text was put there by a pick just now, so the caret belongs after it.
    replaced: bool,
}

impl ComboState {
    /// A field with `text` in it, which counts as picked.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            picked: (!text.is_empty()).then(|| text.clone()),
            text,
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The label picked last, or the text the state began with; an edit does not change it.
    pub fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The indexes of the options the open list shows; none while it is closed.
    pub fn shown(&self, options: &ComboOptions) -> Vec<usize> {
        if !self.open {
            Vec::new()
        } else if self.filtering {
            options.matching(&self.text)
        } else {
            (0..options.labels.len()).collect()
        }
    }

    /// The option Enter takes: one the arrows moved to, or the best match where only options can be entered. New
    /// options (from a server) may have come since it was marked, so it is looked up in what the list shows.
    pub fn marked(&self, options: &ComboOptions) -> Option<usize> {
        self.marked_in(&self.shown(options), options)
    }

    pub(crate) fn marked_in(&self, shown: &[usize], options: &ComboOptions) -> Option<usize> {
        let first_match = (options.only_options && self.filtering && !self.text.trim().is_empty())
            .then(|| {
                let typed_out = options.exact(&self.text).filter(|index| shown.contains(index));
                typed_out.or_else(|| shown.first().copied())
            })
            .flatten();
        self.marked.filter(|index| shown.contains(index)).or(first_match)
    }

    pub(crate) fn reveals(&self) -> u64 {
        self.reveals
    }

    pub(crate) fn was_replaced(&self) -> bool {
        self.replaced
    }

    /// The text differs from the option it stands for, so Escape has something to go back to.
    pub(crate) fn is_draft(&self) -> bool {
        self.text != self.picked.as_deref().unwrap_or_default()
    }

    pub fn apply(&mut self, input: ComboInput, options: &ComboOptions) -> Option<ComboOutcome> {
        self.replaced = false;
        match input {
            ComboInput::Text(text) => {
                self.text = text;
                self.open = true;
                self.filtering = true;
                self.mark(None);
                Some(ComboOutcome::Typed)
            }
            ComboInput::Toggle if self.open => self.close(),
            ComboInput::Toggle => self.open_all(options),
            ComboInput::Move(_) if !self.open => self.open_all(options),
            ComboInput::Move(step) => {
                let shown = self.shown(options);
                let from = self
                    .marked_in(&shown, options)
                    .and_then(|marked| shown.iter().position(|&index| index == marked));
                self.mark(shown.get(moved(from, step, shown.len())).copied());
                None
            }
            ComboInput::Pick(index) => self.pick(index, options),
            ComboInput::Enter => match self.marked(options) {
                Some(index) => self.pick(index, options),
                None if options.only_options => self.settle(options),
                None => {
                    self.close();
                    Some(ComboOutcome::Entered)
                }
            },
            ComboInput::Close => self.close(),
            ComboInput::Revert => {
                self.revert();
                None
            }
            ComboInput::Leave => match self.marked(options) {
                // A press elsewhere closed the list before; it is still open when Tab left the field.
                Some(index) => self.pick(index, options),
                None if options.only_options => self.settle(options),
                None => self.close(),
            },
        }
    }

    fn mark(&mut self, index: Option<usize>) {
        self.marked = index;
        self.reveals += 1;
    }

    fn close(&mut self) -> Option<ComboOutcome> {
        self.open = false;
        self.filtering = false;
        self.marked = None;
        None
    }

    fn open_all(&mut self, options: &ComboOptions) -> Option<ComboOutcome> {
        self.open = true;
        self.filtering = false;
        self.mark(options.exact(&self.text));
        None
    }

    fn pick(&mut self, index: usize, options: &ComboOptions) -> Option<ComboOutcome> {
        self.close();
        let label = options.labels.get(index)?;
        // Leaving a list that was only looked at picks the option that is there already.
        let news = self.picked.as_ref() != Some(label) || self.text != *label;
        self.text.clone_from(label);
        self.picked = Some(label.clone());
        self.replaced = true;
        news.then_some(ComboOutcome::Picked(index))
    }

    fn revert(&mut self) {
        self.close();
        self.text = self.picked.clone().unwrap_or_default();
        self.replaced = true;
    }

    /// Ends an edit where only options can be entered: an option typed whole is picked, an empty text picks nothing
    /// and any other text goes back to what was picked.
    fn settle(&mut self, options: &ComboOptions) -> Option<ComboOutcome> {
        if self.text.trim().is_empty() {
            self.close();
            self.text.clear();
            return self.picked.take().map(|_| ComboOutcome::Cleared);
        }
        if self.is_draft()
            && let Some(index) = options.exact(&self.text)
        {
            return self.pick(index, options);
        }
        self.revert();
        None
    }
}

/// The place in a list of `count` options after a step from `from`; arrows go round past the ends, pages stop at them.
pub(crate) fn moved(from: Option<usize>, step: ComboMove, count: usize) -> usize {
    let last = count.saturating_sub(1);
    match (from, step) {
        (None, ComboMove::Next | ComboMove::PageDown) => 0,
        (None, ComboMove::Previous | ComboMove::PageUp) => last,
        (Some(at), ComboMove::Next) => (at + 1) % count.max(1),
        (Some(at), ComboMove::Previous) => at.checked_sub(1).unwrap_or(last),
        (Some(at), ComboMove::PageDown) => (at + PAGE_STEP).min(last),
        (Some(at), ComboMove::PageUp) => at.saturating_sub(PAGE_STEP),
    }
}

#[cfg(test)]
#[path = "combo_state_tests.rs"]
mod tests;

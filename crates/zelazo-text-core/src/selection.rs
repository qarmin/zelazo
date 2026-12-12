use std::ops::Range;

/// A caret (`anchor == head`) or a selection; `head` is the end that moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: at, head: at }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }

    pub fn is_caret(&self) -> bool {
        self.anchor == self.head
    }
}

fn overlaps_or_joins(last: &Selection, next: &Selection) -> bool {
    let touching = next.start() == last.end();
    next.start() < last.end() || (touching && (next.is_caret() || last.is_caret()))
}

/// One or more selections, kept sorted and without overlaps; the first is the primary one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selections {
    items: Vec<Selection>,
}

impl Default for Selections {
    fn default() -> Self {
        Self::caret(0)
    }
}

impl Selections {
    pub fn caret(at: usize) -> Self {
        Self {
            items: vec![Selection::caret(at)],
        }
    }

    pub fn single(selection: Selection) -> Self {
        Self { items: vec![selection] }
    }

    /// Sorts and merges overlapping or touching selections; an empty list becomes a caret at 0.
    pub fn from_vec(mut items: Vec<Selection>) -> Self {
        items.sort_by_key(|s| (s.start(), s.end()));
        let mut merged: Vec<Selection> = Vec::with_capacity(items.len());
        for item in items {
            match merged.last_mut() {
                Some(last) if overlaps_or_joins(last, &item) => {
                    if item.end() > last.end() {
                        *last = Selection::new(last.start(), item.end());
                    }
                }
                _ => merged.push(item),
            }
        }
        if merged.is_empty() {
            merged.push(Selection::default());
        }
        Self { items: merged }
    }

    pub fn into_vec(self) -> Vec<Selection> {
        self.items
    }

    pub fn as_slice(&self) -> &[Selection] {
        &self.items
    }

    pub fn primary(&self) -> Selection {
        self.items.first().copied().unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Selection> {
        self.items.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_and_touching_selections_merge() {
        let merged = Selections::from_vec(vec![Selection::new(5, 8), Selection::new(1, 3), Selection::new(2, 6)]);
        assert_eq!(merged.as_slice(), &[Selection::new(1, 8)]);
    }

    #[test]
    fn separate_selections_stay_sorted() {
        let sorted = Selections::from_vec(vec![Selection::caret(9), Selection::caret(2)]);
        assert_eq!(sorted.as_slice(), &[Selection::caret(2), Selection::caret(9)]);
    }

    #[test]
    fn a_caret_inside_a_selection_is_absorbed() {
        let merged = Selections::from_vec(vec![Selection::new(0, 4), Selection::caret(2)]);
        assert_eq!(merged.as_slice(), &[Selection::new(0, 4)]);
    }

    #[test]
    fn the_end_that_moves_is_kept_for_a_single_selection() {
        let backwards = Selection::new(7, 2);
        assert_eq!((backwards.start(), backwards.end()), (2, 7));
        assert_eq!(Selections::single(backwards).primary(), backwards);
    }
}

//! The caret in a text with right-to-left letters: Left and Right move it the way the key points on the screen, where
//! the order of the places is not that of the characters.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;
use zelazo_ir::{WritingDirection, has_right_to_left};

/// Places closer than this are one: neighbours meet but for the error of adding their advances.
const TOUCHING: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sideways {
    Left,
    Right,
}

impl Sideways {
    /// The side `self` names in a text that runs from the left, as the same side along a text of `base`: forward is
    /// left where it runs from the right.
    #[must_use]
    pub fn along(self, base: WritingDirection) -> Self {
        match (base, self) {
            (WritingDirection::Ltr, side) => side,
            (WritingDirection::Rtl, Self::Left) => Self::Right,
            (WritingDirection::Rtl, Self::Right) => Self::Left,
        }
    }
}

/// A text with right-to-left letters and where a caret stands at each char boundary of it.
#[derive(Clone, Debug)]
pub struct TurningText {
    /// `chars + 1` places, each its x and its line.
    places: Vec<(f32, u32)>,
    /// The places a caret may stop at, as `places` are counted: between grapheme clusters.
    stops: Vec<usize>,
    base: WritingDirection,
}

impl TurningText {
    /// `places` are the `chars + 1` carets of `text`, each `(x, line)`, and `base` the direction its lines run in.
    /// `None` for a text without right-to-left letters, whose carets stand in the order of its characters.
    pub fn new(text: &str, places: impl IntoIterator<Item = (f32, u32)>, base: WritingDirection) -> Option<Self> {
        if !has_right_to_left(text) {
            return None;
        }
        let ends = text.graphemes(true).scan(0, |chars, cluster| {
            *chars += cluster.chars().count();
            Some(*chars)
        });
        let stops: Vec<usize> = std::iter::once(0).chain(ends).collect();
        let places: Vec<_> = places.into_iter().collect();
        (stops.last().is_some_and(|last| *last < places.len())).then_some(Self { places, stops, base })
    }

    pub fn base(&self) -> WritingDirection {
        self.base
    }

    /// The caret one step to `side` of the one before char `from`. Every step but two moves it on the screen: at the
    /// end of a line it goes on to the next one, and where two characters meet at that end, far from each other in
    /// the text, first from one to the other. `None` at the end of the text.
    pub fn step(&self, from: usize, side: Sideways) -> Option<usize> {
        let &(x, line) = self.places.get(from)?;
        let ahead = |to: f32| match side {
            Sideways::Left => x - to,
            Sideways::Right => to - x,
        };
        let on_line = || {
            let stops = self.stops.iter().copied();
            stops.filter_map(|stop| {
                let &(x, on) = self.places.get(stop)?;
                (on == line).then_some((stop, ahead(x)))
            })
        };
        let nearest = on_line()
            .map(|(_, distance)| distance)
            .filter(|distance| *distance > TOUCHING)
            .min_by(f32::total_cmp);
        if let Some(nearest) = nearest {
            let there = on_line().filter(|(_, distance)| (distance - nearest).abs() < TOUCHING);
            return there.map(|(stop, _)| stop).min_by_key(|stop| stop.abs_diff(from));
        }
        let forward = side.along(self.base) == Sideways::Right;
        let (edge, distance) = if forward {
            on_line().next_back()
        } else {
            on_line().next()
        }?;
        if edge != from && distance.abs() < TOUCHING {
            return Some(edge);
        }
        let at = self.stops.partition_point(|stop| *stop < edge);
        let beyond = if forward { at + 1 } else { at.checked_sub(1)? };
        self.stops.get(beyond).copied()
    }

    /// The end of a selection that lies further to `side`, where the caret goes when the selection is let go.
    pub fn end_of(&self, selection: &Range<usize>, side: Sideways) -> usize {
        let place = |at: usize| self.places.get(at).copied().unwrap_or_default();
        let (start, end) = (place(selection.start), place(selection.end));
        let end_is_right = if start.1 == end.1 && (start.0 - end.0).abs() > TOUCHING {
            end.0 > start.0
        } else {
            self.base == WritingDirection::Ltr
        };
        if end_is_right == (side == Sideways::Right) {
            selection.end
        } else {
            selection.start
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Sideways = Sideways::Left;
    const RIGHT: Sideways = Sideways::Right;

    fn text(text: &str, rows: &[&[f32]], base: WritingDirection) -> TurningText {
        let places = (0..)
            .zip(rows)
            .flat_map(|(line, row)| row.iter().map(move |x| (*x, line)));
        TurningText::new(text, places, base).unwrap()
    }

    /// The carets a key held down goes through.
    fn walk(text: &TurningText, from: usize, side: Sideways) -> Vec<usize> {
        let steps = std::iter::successors(Some(from), |at| text.step(*at, side));
        let walked: Vec<usize> = steps.skip(1).take(100).collect();
        assert!(walked.len() < 100, "it goes round: {walked:?}");
        walked
    }

    #[test]
    fn a_text_from_the_left_needs_none() {
        assert!(TurningText::new("abc", [(0.0, 0); 4], WritingDirection::Ltr).is_none());
        assert!(TurningText::new("\u{5d0}", [(0.0, 0)], WritingDirection::Rtl).is_none());
    }

    #[test]
    fn a_word_from_the_right_is_read_by_going_left() {
        let word = text("\u{5d0}\u{5d1}\u{5d2}", &[&[3.0, 2.0, 1.0, 0.0]], WritingDirection::Rtl);
        assert_eq!(walk(&word, 0, LEFT), [1, 2, 3]);
        assert_eq!(walk(&word, 3, RIGHT), [2, 1, 0]);
    }

    #[test]
    fn a_word_inside_a_line_from_the_left_is_crossed_on_the_screen() {
        // "ab ABC cd" shown as "ab CBA cd".
        let offsets = [0.0, 1.0, 2.0, 6.0, 5.0, 4.0, 6.0, 7.0, 8.0, 9.0];
        let mixed = text("ab \u{5d0}\u{5d1}\u{5d2} cd", &[&offsets], WritingDirection::Ltr);
        assert_eq!(walk(&mixed, 0, RIGHT), [1, 2, 5, 4, 3, 7, 8, 9]);
        assert_eq!(walk(&mixed, 9, LEFT), [8, 7, 6, 4, 5, 2, 1, 0]);
    }

    #[test]
    fn at_the_end_of_a_line_the_caret_reaches_the_end_of_the_text() {
        // "ab ABC" shown as "ab CBA": the caret before A stands where the one behind C does.
        let offsets = [0.0, 1.0, 2.0, 6.0, 5.0, 4.0, 6.0];
        let mixed = text("ab \u{5d0}\u{5d1}\u{5d2}", &[&offsets], WritingDirection::Ltr);
        assert_eq!(walk(&mixed, 2, RIGHT), [5, 4, 3, 6]);
    }

    #[test]
    fn a_line_is_left_at_the_end_the_text_runs_to() {
        let text = text(
            "\u{5d0}\u{5d1}\n\u{5d2}\u{5d3}",
            &[&[2.0, 1.0, 0.0], &[2.0, 1.0, 0.0]],
            WritingDirection::Rtl,
        );
        assert_eq!(walk(&text, 0, LEFT), [1, 2, 3, 4, 5]);
        assert_eq!(walk(&text, 5, RIGHT), [4, 3, 2, 1, 0]);
    }

    #[test]
    fn a_letter_and_its_points_are_one_step() {
        let pointed = text("\u{5d0}\u{5b8}\u{5d1}", &[&[2.0, 1.5, 1.0, 0.0]], WritingDirection::Rtl);
        assert_eq!(walk(&pointed, 0, LEFT), [2, 3]);
    }

    #[test]
    fn a_selection_is_let_go_at_the_end_the_key_points_to() {
        let offsets = [0.0, 1.0, 2.0, 6.0, 5.0, 4.0, 6.0];
        let mixed = text("ab \u{5d0}\u{5d1}\u{5d2}", &[&offsets], WritingDirection::Ltr);
        assert_eq!((mixed.end_of(&(3..5), LEFT), mixed.end_of(&(3..5), RIGHT)), (5, 3));
        assert_eq!((mixed.end_of(&(0..2), LEFT), mixed.end_of(&(0..2), RIGHT)), (0, 2));
        assert_eq!((mixed.end_of(&(3..6), LEFT), mixed.end_of(&(3..6), RIGHT)), (3, 6));
    }
}

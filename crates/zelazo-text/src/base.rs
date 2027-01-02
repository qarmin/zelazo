//! The base direction a text is set on: it orders the punctuation, the numbers and the runs of a mixed text.

use icu_properties::{CodePointMapData, props::BidiClass};
use parley::BaseDirection;
use zelazo_ir::WritingDirection;

/// What the base direction of a text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Base {
    /// Its first letter.
    Own,
    /// The text it is a paragraph of, or the area it is painted in.
    Given(WritingDirection),
}

impl Base {
    /// The base of a text painted in an area of `direction`: one from the right rules it, one from the left leaves it
    /// to its first letter.
    pub(crate) fn in_area(direction: WritingDirection) -> Self {
        match direction {
            WritingDirection::Ltr => Self::Own,
            WritingDirection::Rtl => Self::Given(direction),
        }
    }

    /// `Own` when `text` comes out the same by its first letter, so one shaping serves both.
    pub(crate) fn needed_by(self, text: &str) -> Self {
        match self {
            Self::Given(direction) if direction == own_direction(text) => Self::Own,
            base => base,
        }
    }

    /// The direction the paragraphs of `text` are set in: that of the whole, whatever their own first letters are.
    pub(crate) fn of_paragraphs(self, text: &str) -> Self {
        match self {
            Self::Own if text.is_ascii() => Self::Own,
            Self::Own => Self::Given(own_direction(text)),
            given @ Self::Given(_) => given,
        }
    }
}

impl From<Base> for BaseDirection {
    fn from(base: Base) -> Self {
        match base {
            Base::Own => Self::Auto,
            Base::Given(WritingDirection::Ltr) => Self::Ltr,
            Base::Given(WritingDirection::Rtl) => Self::Rtl,
        }
    }
}

/// The direction the lines of `text` run in where it is painted in an area of `area`: that of its first letter in one
/// from the left, and always from the right in one from the right.
pub fn base_direction(text: &str, area: WritingDirection) -> WritingDirection {
    match Base::in_area(area) {
        Base::Own => own_direction(text),
        Base::Given(direction) => direction,
    }
}

/// The direction of the first letter outside an isolate, as parley finds it for `BaseDirection::Auto`; left to right
/// without one.
fn own_direction(text: &str) -> WritingDirection {
    if text.is_ascii() {
        return WritingDirection::Ltr;
    }
    let classes = CodePointMapData::<BidiClass>::new();
    let mut isolates = 0_usize;
    for character in text.chars() {
        match classes.get(character) {
            BidiClass::RightToLeftIsolate | BidiClass::LeftToRightIsolate | BidiClass::FirstStrongIsolate => {
                isolates += 1;
            }
            BidiClass::PopDirectionalIsolate => isolates = isolates.saturating_sub(1),
            BidiClass::ParagraphSeparator => isolates = 0,
            BidiClass::LeftToRight if isolates == 0 => return WritingDirection::Ltr,
            BidiClass::RightToLeft | BidiClass::ArabicLetter if isolates == 0 => return WritingDirection::Rtl,
            _ => {}
        }
    }
    WritingDirection::Ltr
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextEngine;

    #[test]
    fn a_text_runs_the_way_parley_finds() {
        let mut engine = TextEngine::new();
        let body = zelazo_theme::Theme::dark()
            .typography(&zelazo_ir::Token::from("type.body"))
            .unwrap();
        for text in [
            "",
            "abc",
            "12 \u{5d0} a",
            "(a) \u{5d0}",
            "\u{645}",
            "\u{661} a",
            "\u{2067}\u{5d0}\u{2069} a",
            "\u{2067}a\n\u{5d0}",
            "\u{2069}\u{5d0}",
            "\u{200f}abc",
            "\u{202e}abc",
            "\u{1F600} \u{5d0}",
        ] {
            let rtl = engine.build(text, &body).is_rtl();
            assert_eq!(own_direction(text) == WritingDirection::Rtl, rtl, "{text:?}");
        }
    }
}

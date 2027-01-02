//! The typography of a text whose parts (`TextSpan`) have faces and sizes of their own.

use serde::{Deserialize, Serialize};
use zelazo_ir::{Diagnostic, TextSpan, Token, tokens::typography::BODY};

use crate::{FontFamily, FontFeature, Theme, Typography};

/// The bytes `start..end` of a text set in another face or size than the rest; a later part wins where two overlap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypePart {
    pub start: u32,
    pub end: u32,
    pub family: FontFamily,
    pub size: f32,
    pub weight: u16,
    /// What its line has to be high at least; 0 leaves the lines as the text sets them.
    pub line_height: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<FontFeature>,
}

impl Typography {
    /// The same `factor` times as large.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        let part = |part: &TypePart| TypePart {
            size: part.size * factor,
            line_height: part.line_height * factor,
            ..part.clone()
        };
        Self {
            size: self.size * factor,
            line_height: self.line_height * factor,
            letter_spacing: self.letter_spacing * factor,
            advances: self.advances.scaled(factor),
            parts: self.parts.iter().map(part).collect(),
            ..self.clone()
        }
    }

    /// The same for a text whose byte `n` is the byte `source(n)` of this one's, as one shortened with an ellipsis is;
    /// `len` is how long it is.
    #[must_use]
    pub fn moved_parts(&self, len: usize, source: impl Fn(usize) -> u32) -> Self {
        let place = |byte: usize| u32::try_from(byte).unwrap_or(u32::MAX);
        let mut parts = Vec::new();
        for part in &self.parts {
            let inside = |at: &usize| (part.start..part.end).contains(&source(*at));
            let mut at = 0;
            while let Some(start) = (at..len).find(inside) {
                at = (start..len).find(|at| !inside(at)).unwrap_or(len);
                parts.push(TypePart {
                    start: place(start),
                    end: place(at),
                    ..part.clone()
                });
            }
        }
        Self { parts, ..self.clone() }
    }
}

impl Typography {
    /// The same for the rest of the text from the byte `start` on.
    #[must_use]
    pub fn rest_from(&self, start: usize) -> Self {
        let by = u32::try_from(start).unwrap_or(u32::MAX);
        let parts = self.parts.iter().filter(|part| part.end > by).map(|part| TypePart {
            start: part.start.saturating_sub(by),
            end: part.end - by,
            ..part.clone()
        });
        Self {
            parts: parts.collect(),
            ..self.clone()
        }
    }

    /// The same without its parts: what a text put beside it, such as an ellipsis, is set in.
    #[must_use]
    pub fn without_parts(&self) -> std::borrow::Cow<'_, Self> {
        if self.parts.is_empty() {
            return std::borrow::Cow::Borrowed(self);
        }
        std::borrow::Cow::Owned(Self {
            parts: Vec::new(),
            ..self.clone()
        })
    }
}

impl Theme {
    /// The typography of a text node that names this one: `type.body` without one, or for one the theme has not.
    pub fn typography_of(&self, token: Option<&Token>) -> Result<Typography, Diagnostic> {
        let body = || self.typography(&Token::new(BODY));
        match token {
            Some(token) => self.typography(token).or_else(|_| body()),
            None => body(),
        }
    }

    /// Gives `whole` the parts that `spans` with a typography make.
    pub fn set_parts(&self, whole: &mut Typography, spans: &[TextSpan], mut unknown: impl FnMut(Diagnostic)) {
        for span in spans.iter().filter(|span| span.start < span.end) {
            let Some(token) = &span.typography else {
                continue;
            };
            match self.typography(token) {
                Ok(part) => whole.parts.push(TypePart {
                    start: span.start,
                    end: span.end,
                    line_height: if part.size <= whole.size { 0.0 } else { part.line_height },
                    family: part.family,
                    size: part.size,
                    weight: part.weight,
                    italic: part.italic,
                    features: part.features,
                }),
                Err(diagnostic) => unknown(diagnostic),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(spans: &[TextSpan]) -> Typography {
        let theme = Theme::dark();
        let mut whole = theme.typography_of(None).unwrap();
        theme.set_parts(&mut whole, spans, |unknown| panic!("{unknown:?}"));
        whole
    }

    #[test]
    fn a_smaller_part_keeps_the_height_of_the_lines_and_a_larger_one_grows_them() {
        let set = with(&[
            TextSpan::new(0..3).typography("type.mono"),
            TextSpan::new(4..6).typography("type.heading"),
            TextSpan::new(6..9).color("color.accent"),
        ]);
        let heights: Vec<f32> = set.parts.iter().map(|part| part.line_height).collect();
        assert_eq!(heights, [0.0, 28.0]);
        let doubled = set.scaled(2.0);
        assert_eq!((doubled.size, doubled.parts[1].size), (set.size * 2.0, 40.0));
        assert_eq!(doubled.parts[1].line_height, 56.0);
    }

    #[test]
    fn a_typography_the_theme_has_not_is_told_and_leaves_the_text_as_it_is() {
        let mut told = 0;
        let spans = [TextSpan::new(0..3).typography("type.nothing")];
        let mut set = Theme::dark().typography_of(None).unwrap();
        Theme::dark().set_parts(&mut set, &spans, |_| told += 1);
        assert_eq!((told, set.parts.len()), (1, 0));
    }

    #[test]
    fn parts_follow_the_bytes_of_a_shortened_text() {
        let set = with(&[TextSpan::new(2..8).typography("type.mono")]);
        // "abcdefghij" shown as "abc\u{2026}hij".
        let none = u32::MAX;
        let sources = [0, 1, 2, none, none, none, 7, 8, 9];
        let moved = set.moved_parts(sources.len(), |at| sources[at]);
        let ranges: Vec<_> = moved.parts.iter().map(|part| (part.start, part.end)).collect();
        assert_eq!(ranges, [(2, 3), (6, 7)]);
    }
}

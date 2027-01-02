//! What parley is asked for: the text with the typography of all of it and of its parts.

use std::borrow::Cow;

use parley::{
    BaseDirection, FontFamily, FontFeatures, FontStyle, FontWeight, Layout, LineHeight, OverflowWrap, StyleProperty,
    setting::{FontFeature, Tag},
};
use zelazo_theme::Typography;

use super::{TextEngine, Words};
use crate::{fonts::family_css, han::has_han, pixel::Spacing};

impl TextEngine {
    pub(crate) fn build(&mut self, text: &str, typography: &Typography) -> Layout<()> {
        self.build_directed(text, typography, BaseDirection::Auto, Words::Whole)
    }

    pub(crate) fn build_directed(
        &mut self,
        text: &str,
        typography: &Typography,
        base: BaseDirection,
        words: Words,
    ) -> Layout<()> {
        // No font has a glyph for a tab: it is set as a space, which keeps every byte offset where it was.
        let spaced = text.contains('\t').then(|| text.replace('\t', " "));
        let text = spaced.as_deref().unwrap_or(text);
        let mut builder = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, true);
        builder.set_base_direction(base);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(family_css(
            &typography.family,
            &self.tried,
        )))));
        builder.push_default(StyleProperty::FontSize(typography.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(typography.weight))));
        builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(typography.line_height)));
        builder.push_default(StyleProperty::LetterSpacing(typography.letter_spacing));
        // `pixel::break_lines` breaks the words of the other texts itself, out of pieces parley must not break.
        if words == Words::Broken && Spacing::of(typography).is_none() {
            builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        }
        if let Some(han) = self.han.filter(|_| has_han(text)) {
            builder.push_default(StyleProperty::Locale(han.language()));
        }
        if typography.italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        if !typography.features.is_empty() {
            builder.push_default(StyleProperty::FontFeatures(features(&typography.features)));
        }
        for part in &typography.parts {
            let end = text.floor_char_boundary(part.end as usize);
            let range = text.floor_char_boundary(part.start as usize)..end;
            if range.is_empty() {
                continue;
            }
            let family = FontFamily::Source(Cow::Owned(family_css(&part.family, &self.tried)));
            let style = if part.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            };
            builder.push(StyleProperty::FontFamily(family), range.clone());
            builder.push(StyleProperty::FontSize(part.size), range.clone());
            builder.push(
                StyleProperty::FontWeight(FontWeight::new(f32::from(part.weight))),
                range.clone(),
            );
            builder.push(StyleProperty::FontStyle(style), range.clone());
            if part.features != typography.features {
                builder.push(StyleProperty::FontFeatures(features(&part.features)), range.clone());
            }
            builder.push(StyleProperty::LineHeight(LineHeight::Absolute(part.line_height)), range);
        }
        builder.build(text)
    }
}

fn features(named: &[zelazo_theme::FontFeature]) -> FontFeatures<'static> {
    let feature = |named: &zelazo_theme::FontFeature| FontFeature::new(Tag::new(&named.tag()), named.value());
    FontFeatures::List(named.iter().map(feature).collect())
}

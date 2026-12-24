//! Which rows of a long text look different after an edit, so that only they are drawn again.

use crate::{
    engine::TextEngine,
    ink::SNAPPED,
    shaped::{GlyphRun, InkExtent, ShapedText},
};

impl TextEngine {
    /// The top and the bottom, from the top of the box both stand in, of what differs between two shaped texts; `None`
    /// when they look the same. `same_color` is asked of the bytes two equal glyphs come from in either text.
    pub fn changed_rows(
        &mut self,
        (before, after): (&ShapedText, &ShapedText),
        same_color: impl Fn(u32, u32) -> bool,
    ) -> Option<(f32, f32)> {
        let same = |(old, new): &(&GlyphRun, &GlyphRun)| same_glyphs(old, new, &same_color);
        let (old, new) = (&before.runs, &after.runs);
        let head = old.iter().zip(new).take_while(same).count();
        let rest = old.len().min(new.len()) - head;
        let tail = (old.iter().rev().zip(new.iter().rev()))
            .take(rest)
            .take_while(same)
            .count();
        let rows = [before, after].into_iter().filter_map(|text| {
            let changed = text.runs.get(head..text.runs.len() - tail)?;
            let baseline = |run: Option<&GlyphRun>| text.lines.get(run?.line).map(|line| line.baseline);
            let (first, last) = (baseline(changed.first())?, baseline(changed.last())?);
            let InkExtent { above, below, .. } = self.extent(text)?;
            Some((first - above - SNAPPED, last + below + SNAPPED))
        });
        rows.reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)))
    }
}

/// Whether two runs draw the same at the same place.
fn same_glyphs(old: &GlyphRun, new: &GlyphRun, same_color: &impl Fn(u32, u32) -> bool) -> bool {
    old.face.id == new.face.id
        && old.face.index == new.face.index
        && old.font_size.to_bits() == new.font_size.to_bits()
        && old.glyphs.len() == new.glyphs.len()
        && old.glyphs.iter().zip(&new.glyphs).all(|(old, new)| {
            old.id == new.id
                && old.x.to_bits() == new.x.to_bits()
                && old.y.to_bits() == new.y.to_bits()
                && same_color(old.text, new.text)
        })
}

#[cfg(test)]
#[path = "changed_rows_tests.rs"]
mod tests;

use std::{
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use parley::{GlyphRun as LaidRun, Layout, PositionedLayoutItem, Run, fontique::Blob};
use rustc_hash::FxHasher;

/// A font file that glyph ids refer to, at one place on the axes of a variable font and with the slant of a synthetic
/// italic. Cheap to clone; equal ids mean the same file, index, place and slant, so whatever keeps glyphs by id keeps
/// the weights of a variable font and its slanted face apart.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFace {
    pub id: u64,
    pub index: u32,
    data: Blob<u8>,
    coords: Arc<[i16]>,
    slant: f32,
}

impl FontFace {
    pub(crate) fn new(data: Blob<u8>, index: u32, coords: &[i16], slant: f32) -> Self {
        let id = if coords.iter().all(|coord| *coord == 0) && slant == 0.0 {
            data.id()
        } else {
            let mut hasher = FxHasher::default();
            (data.id(), coords, slant.to_bits()).hash(&mut hasher);
            hasher.finish()
        };
        Self {
            id,
            index,
            data,
            coords: coords.into(),
            slant,
        }
    }

    /// The face a run of a layout is set in. A font without the italic face a style asks for is slanted by the angle
    /// fontique suggests (14 degrees, the 1/4 skew of Skia's fake italic that Chrome draws).
    pub(crate) fn of_run(run: &Run<'_, ()>) -> Self {
        let font = run.font();
        let coords: Vec<i16> = run.normalized_coords().iter().map(|coord| coord.to_bits()).collect();
        let slant = run.synthesis().skew().map_or(0.0, |degrees| degrees.to_radians().tan());
        Self::new(font.data.clone(), font.index, &coords, slant)
    }

    /// How far right a point of an outline moves per pixel above the baseline; 0 for an upright face.
    pub fn slant(&self) -> f32 {
        self.slant
    }

    /// The normalized coordinates (2.14 fixed point) on the axes of a variable font; empty for any other font.
    pub fn coords(&self) -> &[i16] {
        &self.coords
    }

    #[doc(hidden)]
    pub fn from_bytes_for_tests(bytes: Vec<u8>) -> Self {
        Self::new(Blob::from(bytes), 0, &[], 0.0)
    }

    pub(crate) fn blob(&self) -> &Blob<u8> {
        &self.data
    }

    pub fn bytes(&self) -> &[u8] {
        self.data.as_ref()
    }
}

/// Position of a glyph's origin on its baseline, in pixels from the top-left of the text box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionedGlyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    /// The byte of the text its cluster starts at.
    pub text: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    pub face: FontFace,
    pub font_size: f32,
    pub line: usize,
    pub glyphs: Vec<PositionedGlyph>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapedLine {
    /// Where the line starts across the box, in the same pixels as its glyphs.
    pub x: f32,
    pub baseline: f32,
    pub line_height: f32,
    /// Without the whitespace the line was broken after, which hangs past its end and so does not move it when it is
    /// aligned to the end or the center.
    pub width: f32,
    pub text: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapedText {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<ShapedLine>,
    pub runs: Vec<GlyphRun>,
    /// The bytes of the text an ellipsis stands for, whose glyph has the first of them.
    pub hidden: Range<u32>,
    /// What its glyphs' outlines cover, worked out the first time it is asked for (see `TextEngine::ink`).
    pub glyph_ink: GlyphInk,
}

/// The ink of a shaped text's glyphs, kept with it. A copy starts empty, since a copy is made to be changed, and two
/// texts compare equal whatever is kept.
#[derive(Debug, Default)]
pub struct GlyphInk(std::sync::OnceLock<Option<InkExtent>>);

/// The box the outlines of a text cover (left, top, right, bottom), and how far those of any line reach above and
/// below its baseline and at most those of any glyph before and after its origin.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InkExtent {
    pub corners: [f32; 4],
    pub above: f32,
    pub below: f32,
    pub before: f32,
    pub after: f32,
    /// The furthest a glyph of a run starts left of one that comes before it in the run: marks and kerning, near zero.
    pub back: f32,
}

impl InkExtent {
    pub(crate) fn moved_down(self, by: f32) -> Self {
        let [left, top, right, bottom] = self.corners;
        Self {
            corners: [left, top + by, right, bottom + by],
            ..self
        }
    }

    pub(crate) fn both(one: Option<Self>, other: Option<Self>) -> Option<Self> {
        let (Some(a), Some(b)) = (one, other) else {
            return one.or(other);
        };
        let ([left, top, right, bottom], [x0, y0, x1, y1]) = (a.corners, b.corners);
        Some(Self {
            corners: [left.min(x0), top.min(y0), right.max(x1), bottom.max(y1)],
            above: a.above.max(b.above),
            below: a.below.max(b.below),
            before: a.before.max(b.before),
            after: a.after.max(b.after),
            back: a.back.max(b.back),
        })
    }
}

impl GlyphInk {
    pub(crate) fn known(ink: Option<InkExtent>) -> Self {
        Self(ink.into())
    }

    pub(crate) fn get_or_init(&self, find: impl FnOnce() -> Option<InkExtent>) -> Option<InkExtent> {
        *self.0.get_or_init(find)
    }
}

impl Clone for GlyphInk {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for GlyphInk {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentWidths {
    pub min: f32,
    pub max: f32,
}

pub(crate) fn collect(layout: &Layout<()>) -> ShapedText {
    let mut lines = Vec::new();
    let mut runs = Vec::new();
    for (line_index, line) in layout.lines().enumerate() {
        let metrics = line.metrics();
        lines.push(ShapedLine {
            x: metrics.offset,
            baseline: metrics.baseline,
            line_height: metrics.line_height,
            width: metrics.advance - metrics.hanging_advance,
            text: line.text_range(),
        });
        // A run whose parts differ only in the height of their lines comes in several items, each with the whole of it.
        let mut last = None;
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item
                && last.replace(run.run().index()) != Some(run.run().index())
            {
                runs.push(GlyphRun {
                    face: FontFace::of_run(run.run()),
                    font_size: run.run().font_size(),
                    line: line_index,
                    glyphs: positioned_glyphs(&run),
                });
            }
        }
    }
    ShapedText {
        width: layout.width(),
        height: layout.height(),
        lines,
        runs,
        hidden: 0..0,
        glyph_ink: GlyphInk::default(),
    }
}

/// The glyphs of `run` placed as `LaidRun::positioned_glyphs` places them, each with the byte its cluster starts at,
/// in one walk over the clusters: a run of a single-style layout hands out its glyphs cluster by cluster in visual
/// order.
fn positioned_glyphs(run: &LaidRun<'_, ()>) -> Vec<PositionedGlyph> {
    let (mut offset, baseline) = (run.offset(), run.baseline());
    let mut glyphs = Vec::with_capacity(run.run().len());
    for cluster in run.run().visual_clusters() {
        let text = u32::try_from(cluster.text_range().start).unwrap_or(u32::MAX);
        for glyph in cluster.glyphs() {
            glyphs.push(PositionedGlyph {
                id: glyph.id,
                x: glyph.x + offset,
                y: glyph.y + baseline,
                text,
            });
            offset += glyph.advance;
        }
    }
    glyphs
}

#[cfg(test)]
mod tests {
    use parley::{Alignment, AlignmentOptions};
    use zelazo_theme::{FontFamily, TextAdvances, Typography};

    use super::*;
    use crate::TextEngine;

    /// The glyphs as `positioned_glyphs` places them and the cluster starts as a second walk finds them.
    fn two_walks(run: &LaidRun<'_, ()>) -> Vec<PositionedGlyph> {
        let starts: Vec<u32> = run
            .run()
            .visual_clusters()
            .flat_map(|cluster| std::iter::repeat_n(cluster.text_range().start as u32, cluster.glyphs().count()))
            .collect();
        run.positioned_glyphs()
            .enumerate()
            .map(|(index, glyph)| PositionedGlyph {
                id: glyph.id,
                x: glyph.x,
                y: glyph.y,
                text: starts[index],
            })
            .collect()
    }

    #[test]
    fn one_walk_over_the_clusters_places_every_glyph_as_parley_does() {
        let mut engine = TextEngine::new();
        let texts = [
            "Plain label",
            "office affinity flame",
            "e\u{301}a\u{308}o\u{302} combining",
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} mixed \u{645}\u{631}\u{62d}\u{628}\u{627} text",
            "tabs\tand\nlines\r\nwith a long line that wraps around",
            "\u{1F600} emoji \u{4F60}\u{597D} CJK",
            "",
        ];
        for letter_spacing in [0.0, 1.5, -0.5] {
            for family in [FontFamily::Sans, FontFamily::Mono] {
                let typography = Typography {
                    family,
                    size: 15.0,
                    weight: 400,
                    line_height: 21.0,
                    letter_spacing,
                    italic: false,
                    advances: TextAdvances::Fractional,
                    features: Vec::new(),
                    parts: Vec::new(),
                };
                for text in texts {
                    for width in [None, Some(60.0)] {
                        let mut layout = engine.build(text, &typography);
                        layout.break_all_lines(width);
                        layout.set_alignment(Alignment::Left, AlignmentOptions::default());
                        let mut runs = 0;
                        for line in layout.lines() {
                            for item in line.items() {
                                if let PositionedLayoutItem::GlyphRun(run) = item {
                                    runs += 1;
                                    let (one, two) = (positioned_glyphs(&run), two_walks(&run));
                                    let bits = |glyphs: &[PositionedGlyph]| {
                                        glyphs
                                            .iter()
                                            .map(|g| (g.id, g.x.to_bits(), g.y.to_bits(), g.text))
                                            .collect::<Vec<_>>()
                                    };
                                    assert_eq!(bits(&one), bits(&two), "{text:?} {letter_spacing} {width:?}");
                                }
                            }
                        }
                        assert!(text.is_empty() || runs > 0, "{text:?}");
                    }
                }
            }
        }
    }
}

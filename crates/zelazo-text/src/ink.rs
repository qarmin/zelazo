//! Where the glyphs of a placed text leave ink: the box its damage and its clip must cover.

use rustc_hash::FxHashMap;
use zelazo_ir::{TextDecoration, TextPlacement};
use zelazo_theme::{TextHinting, TextPosition, TextRaster, Typography};

use crate::{
    colored::picture_box,
    decoration::decoration_bars,
    engine::TextEngine,
    outline::{PathCommand, glyph_path},
    shaped::{FontFace, GlyphRun, InkExtent, PositionedGlyph, ShapedText},
};

/// Corners of a box: left, top, right, bottom.
pub type Corners = [f32; 4];

/// How far each glyph of a text of at most so many reaches is not looked at, since no window cuts much off it.
const SHORT_TEXT: usize = 64;

/// The size glyph boxes are measured at; a box at another size is this one scaled.
const MEASURED_AT: f32 = 1000.0;

/// How far hinting, whole-pixel origins and anti-aliasing together take ink from where the outline has it.
pub(crate) const SNAPPED: f32 = 3.0;

/// Faces whose glyph boxes are kept; past this many they start over.
const KEPT_FACES: usize = 64;

/// A glyph's box at `MEASURED_AT` in whole pixels, rounded out: left, top, right, bottom.
type Slot = [i16; 4];
const UNKNOWN: Slot = [i16::MIN; 4];
const EMPTY: Slot = [0, 0, -1, -1];

/// The unhinted box of every outline point of a glyph at `MEASURED_AT`, slanted as its face is, by face and glyph id:
/// a run looks its face up once and each glyph by its index, so a page of text costs no lookup per glyph.
#[derive(Default)]
pub(crate) struct GlyphBoxes(FxHashMap<(u64, u32), Vec<Slot>>);

impl GlyphBoxes {
    fn of_face(&mut self, face: &FontFace) -> &mut Vec<Slot> {
        let key = (face.id, face.index);
        if self.0.len() >= KEPT_FACES && !self.0.contains_key(&key) {
            self.0.clear();
        }
        self.0.entry(key).or_default()
    }
}

/// The box of `glyph` in `slots`, found from its picture or outline the first time.
fn glyph_box(slots: &mut Vec<Slot>, face: &FontFace, glyph: u32) -> Slot {
    let at = glyph as usize;
    if let Some(known) = slots.get(at).filter(|slot| **slot != UNKNOWN) {
        return *known;
    }
    if slots.len() <= at {
        slots.resize(at + 1, UNKNOWN);
    }
    let outlined = || match glyph_path(face, glyph, MEASURED_AT, TextHinting::Off) {
        Ok(path) => points_box(&path.commands),
        // Drawn all the same, or nobody would tell that it cannot be.
        Err(_) => Some([0.0, -MEASURED_AT, MEASURED_AT, 0.0]),
    };
    let found = picture_box(face, glyph, MEASURED_AT).unwrap_or_else(outlined);
    let whole = |value: f32| value.clamp(f32::from(i16::MIN + 1), f32::from(i16::MAX)) as i16;
    let slot = found.map_or(EMPTY, |[left, top, right, bottom]| {
        [
            whole(left.floor()),
            whole(top.floor()),
            whole(right.ceil()),
            whole(bottom.ceil()),
        ]
    });
    if let Some(kept) = slots.get_mut(at) {
        *kept = slot;
    }
    slot
}

/// Control points hold a curve, so their box holds the outline.
pub(crate) fn points_box(commands: &[PathCommand]) -> Option<Corners> {
    let mut found: Option<Corners> = None;
    let mut add = |x: f32, y: f32| grow(&mut found, [x, y, x, y]);
    for command in commands {
        match *command {
            PathCommand::MoveTo(x, y) | PathCommand::LineTo(x, y) => add(x, y),
            PathCommand::QuadTo(x0, y0, x, y) => {
                add(x0, y0);
                add(x, y);
            }
            PathCommand::CurveTo(x0, y0, x1, y1, x, y) => {
                add(x0, y0);
                add(x1, y1);
                add(x, y);
            }
            PathCommand::Close => {}
        }
    }
    found
}

fn grow(found: &mut Option<Corners>, by: Corners) {
    *found = Some(match *found {
        None => by,
        Some([left, top, right, bottom]) => [left.min(by[0]), top.min(by[1]), right.max(by[2]), bottom.max(by[3])],
    });
}

impl TextEngine {
    /// The box the outlines and decoration bars of `text` cover as `shape_placed` sets it in a box `width` by
    /// `height`, relative to the box's top left, before a renderer snaps it to pixels; `None` when it leaves no ink.
    pub fn ink(
        &mut self,
        text: &str,
        typography: &Typography,
        (width, height, wrap): (f32, f32, Option<f32>),
        (placement, decoration, raster): (TextPlacement, TextDecoration, TextRaster),
    ) -> Option<Corners> {
        let shaped = self.shape_placed(text, typography, (width, height, wrap), placement);
        let mut found = self.extent(&shaped).map(|extent| extent.corners);
        // Hinting moves an edge to a pixel boundary, less than a pixel away; whole-pixel origins move a glyph by
        // up to half a pixel across.
        let hinted = if raster.hinting == TextHinting::Off { 0.0 } else { 1.0 };
        let across = hinted
            + if raster.position == TextPosition::Whole {
                0.5
            } else {
                0.0
            };
        if let Some([left, top, right, bottom]) = found.filter(|_| across > 0.0) {
            found = Some([left - across, top - hinted, right + across, bottom + hinted]);
        }
        for bar in decoration_bars(&shaped, (0.0, 0.0), decoration) {
            grow(&mut found, [bar.x, bar.y, bar.x + bar.width, bar.y + bar.height]);
        }
        found
    }

    pub(crate) fn extent(&mut self, shaped: &ShapedText) -> Option<InkExtent> {
        shaped.glyph_ink.get_or_init(|| self.glyphs_ink(shaped))
    }

    /// How wide and high the ink of the glyphs is, unhinted and without decoration.
    pub fn ink_size(&mut self, shaped: &ShapedText) -> (f32, f32) {
        self.extent(shaped).map_or(
            (0.0, 0.0),
            |InkExtent {
                 corners: [left, top, right, bottom],
                 ..
             }| (right - left, bottom - top),
        )
    }

    /// The runs of the lines whose glyphs may leave ink between `top` and `bottom` of the text's box: a renderer that
    /// shows a page of a long text need not look at the others.
    pub fn runs_between<'a>(&mut self, shaped: &'a ShapedText, top: f32, bottom: f32) -> &'a [GlyphRun] {
        let Some(InkExtent { above, below, .. }) = self.extent(shaped) else {
            return &[];
        };
        let baseline = |run: &GlyphRun| shaped.lines.get(run.line).map_or(0.0, |line| line.baseline);
        let first = shaped.runs.partition_point(|run| baseline(run) + below + SNAPPED < top);
        let shown = shaped.runs.get(first..).unwrap_or_default();
        let end = shown.partition_point(|run| baseline(run) - above - SNAPPED <= bottom);
        shown.get(..end).unwrap_or_default()
    }

    /// The runs of `runs_between` for a window (left, top, right, bottom) on the text's box, each with the glyphs that
    /// may leave ink in it: a line of a megabyte costs what the window shows of it.
    pub fn glyphs_within<'a>(
        &mut self,
        shaped: &'a ShapedText,
        [left, top, right, bottom]: Corners,
    ) -> impl Iterator<Item = (&'a GlyphRun, &'a [PositionedGlyph])> + use<'a> {
        let [mut first, mut last] = [f32::NEG_INFINITY, f32::INFINITY];
        if let Some(InkExtent {
            before, after, back, ..
        }) = self.extent(shaped)
        {
            first = left - after - SNAPPED - back;
            last = right + before + SNAPPED + back;
        }
        self.runs_between(shaped, top, bottom).iter().map(move |run| {
            // Not quite in order, which `back` makes up for: every glyph before the one found starts before `first`
            // and `back` more, every glyph from `end` on after `last` and `back` less.
            let start = run.glyphs.partition_point(|glyph| glyph.x < first);
            let shown = run.glyphs.get(start..).unwrap_or_default();
            let end = shown.partition_point(|glyph| glyph.x <= last);
            (run, shown.get(..end).unwrap_or_default())
        })
    }

    pub(crate) fn glyphs_ink(&mut self, shaped: &ShapedText) -> Option<InkExtent> {
        let mut found = None;
        let (mut above, mut below) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let (mut before, mut after, mut back) = (0.0_f32, 0.0_f32, 0.0_f32);
        let long = shaped.runs.iter().map(|run| run.glyphs.len()).sum::<usize>() > SHORT_TEXT;
        for run in &shaped.runs {
            let slots = self.glyph_boxes.of_face(&run.face);
            let scale = run.font_size / MEASURED_AT;
            let [mut left, mut top, mut right, mut bottom] =
                [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            let mut furthest = f32::NEG_INFINITY;
            for glyph in &run.glyphs {
                if long {
                    furthest = furthest.max(glyph.x);
                    back = back.max(furthest - glyph.x);
                }
                let [x0, y0, x1, y1] = glyph_box(slots, &run.face, glyph.id).map(f32::from);
                if x0 > x1 {
                    continue;
                }
                if long {
                    before = before.max(-x0 * scale);
                    after = after.max(x1 * scale);
                }
                left = left.min(x0 * scale + glyph.x);
                top = top.min(y0 * scale + glyph.y);
                right = right.max(x1 * scale + glyph.x);
                bottom = bottom.max(y1 * scale + glyph.y);
            }
            if left <= right {
                grow(&mut found, [left, top, right, bottom]);
                let baseline = shaped.lines.get(run.line).map_or(0.0, |line| line.baseline);
                above = above.max(baseline - top);
                below = below.max(bottom - baseline);
            }
        }
        if let Some([left, _, right, _]) = found.filter(|_| !long) {
            // No glyph reaches further than the text is wide, its own bearings aside.
            let largest = shaped.runs.iter().map(|run| run.font_size).fold(0.0, f32::max);
            let whole = right - left + largest;
            (before, after, back) = (whole, whole, whole);
        }
        found.map(|corners| InkExtent {
            corners,
            above,
            below,
            before,
            after,
            back,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_that_cannot_be_drawn_keeps_a_place_for_who_tries_to() {
        let broken = FontFace::from_bytes_for_tests(vec![0; 8]);
        assert_ne!(glyph_box(&mut Vec::new(), &broken, 3), EMPTY);
    }
}

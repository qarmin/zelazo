//! Where the glyphs of a placed text leave ink: the box its damage and its clip must cover.

use rustc_hash::FxHashMap;
use zelazo_ir::{TextDecoration, TextPlacement};
use zelazo_theme::{TextHinting, TextPosition, TextRaster, Typography};

use crate::decoration::decoration_bars;
use crate::engine::TextEngine;
use crate::outline::{PathCommand, glyph_path};
use crate::shaped::{FontFace, ShapedText};

/// Corners of a box: left, top, right, bottom.
type Corners = [f32; 4];

/// The size glyph boxes are measured at; a box at another size is this one scaled.
const MEASURED_AT: f32 = 1000.0;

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

/// The box of `glyph` in `slots`, found from its outline the first time.
fn glyph_box(slots: &mut Vec<Slot>, face: &FontFace, glyph: u32) -> Slot {
    let at = glyph as usize;
    if let Some(known) = slots.get(at).filter(|slot| **slot != UNKNOWN) {
        return *known;
    }
    if slots.len() <= at {
        slots.resize(at + 1, UNKNOWN);
    }
    let found = glyph_path(face, glyph, MEASURED_AT, TextHinting::Off)
        .ok()
        .and_then(|path| points_box(&path.commands));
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
fn points_box(commands: &[PathCommand]) -> Option<Corners> {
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
        let mut found = shaped.glyph_ink.get_or_init(|| self.glyphs_ink(&shaped));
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

    /// The box the outlines of the glyphs of `shaped` cover.
    fn glyphs_ink(&mut self, shaped: &ShapedText) -> Option<Corners> {
        let mut found = None;
        for run in &shaped.runs {
            let slots = self.glyph_boxes.of_face(&run.face);
            let scale = run.font_size / MEASURED_AT;
            let [mut left, mut top, mut right, mut bottom] =
                [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for glyph in &run.glyphs {
                let [x0, y0, x1, y1] = glyph_box(slots, &run.face, glyph.id).map(f32::from);
                if x0 > x1 {
                    continue;
                }
                left = left.min(x0 * scale + glyph.x);
                top = top.min(y0 * scale + glyph.y);
                right = right.max(x1 * scale + glyph.x);
                bottom = bottom.max(y1 * scale + glyph.y);
            }
            if left <= right {
                grow(&mut found, [left, top, right, bottom]);
            }
        }
        found
    }
}
